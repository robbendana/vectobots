//! Voice v2 turn handling, event synchronization, and dynamic speech hints.

use super::cues::{THINK_CUE_DELAY, WORKING_CUE_DELAY};
use super::gcp::{mock_mode, SttResult};
use super::session::{emit_ctrl, halt_bot_turn, queue_cue, queue_tts, SessionCtx};
use super::state::{
    is_approval_attempt, is_checkin_phrase, is_handoff_command, is_stop_command, looks_incomplete, SttDone,
};
use crate::runner::App;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::time::Duration;

const MAX_HINTS: usize = 80;
const MAX_IN_FLIGHT_STT: usize = 4;

pub(super) fn spawn_recognize(ctx: &mut SessionCtx, is_final: bool) {
    let pcm = std::mem::take(&mut ctx.pcm_buf);
    if pcm.is_empty() {
        if is_final && ctx.stt_order.in_flight() > 0 {
            let seq = ctx.stt_order.alloc();
            let res = Ok(SttResult { transcript: String::new(), language_code: ctx.lang_hint.clone() });
            let _ = ctx.stt_tx.send(SttDone { seq, res, is_final: true });
        } else {
            schedule_or_flush(ctx);
        }
        return;
    }
    if !is_final && ctx.stt_order.in_flight() >= MAX_IN_FLIGHT_STT {
        ctx.pcm_buf = pcm;
        return;
    }
    let seq = ctx.stt_order.alloc();
    let (backend, hints, tx) = (ctx.backend.clone(), ctx.stt_hints.clone(), ctx.stt_tx.clone());
    tokio::spawn(async move {
        let t0 = std::time::Instant::now();
        let res = backend.recognize(&pcm, &hints).await;
        eprintln!("[voice_v2] stt={}ms pcm_bytes={} ok={} final={}", t0.elapsed().as_millis(), pcm.len(), res.is_ok(), is_final);
        let _ = tx.send(SttDone { seq, res, is_final });
    });
}

pub(super) fn handle_mock_utterance(ctx: &mut SessionCtx, v: &Value) {
    if !mock_mode() {
        emit_ctrl(&ctx.ctrl_tx, json!({ "type": "error", "message": "Text input is disabled outside test mode." }));
        return;
    }
    let text = v["text"].as_str().unwrap_or("").trim().to_string();
    let lang = v["lang"].as_str().map(str::to_string);
    process_transcript(ctx, text, lang, true);
}

pub(super) fn handle_local_utterance(ctx: &mut SessionCtx, v: &Value) {
    if !ctx.backend.is_local() {
        emit_ctrl(&ctx.ctrl_tx, json!({ "type": "error", "message": "Browser transcript input is only allowed in local voice mode." }));
        return;
    }
    let text = v["text"].as_str().unwrap_or("").trim().to_string();
    let lang = v["lang"].as_str().map(str::to_string);
    process_transcript(ctx, text, lang, true);
}

fn reject_verbal_approval(ctx: &mut SessionCtx, text: &str) -> bool {
    let pending = super::open_approval_card(&ctx.app, &ctx.bot_id);
    if !is_approval_attempt(text, pending.is_some()) {
        return false;
    }
    ctx.pending_speech.clear();
    ctx.flush_at = None;
    let msg = "Approvals only work on the card in chat. Please tap Approve or Deny on screen.";
    emit_ctrl(&ctx.ctrl_tx, json!({ "type": "approval_blocked", "message": msg, "cardId": pending }));
    queue_tts(ctx, msg.to_string());
    true
}

pub(super) fn process_transcript(ctx: &mut SessionCtx, text: String, lang_opt: Option<String>, is_final: bool) {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        if is_final && ctx.pending_speech.is_empty() {
            emit_ctrl(&ctx.ctrl_tx, json!({ "type": "no_speech" }));
        }
        schedule_or_flush(ctx);
        return;
    }
    let first_seg = ctx.pending_speech.is_empty();
    if let Some(lc) = lang_opt {
        ctx.lang_hint = lc;
    }
    if is_final && first_seg && ctx.app.is_working(&ctx.bot_id) && ctx.state.active_msg_id.is_some() && is_checkin_phrase(trimmed) {
        emit_ctrl(&ctx.ctrl_tx, json!({ "type": "transcript", "text": trimmed, "role": "user", "gen": ctx.state.tts_generation }));
        let reply = ctx.cues.next_checkin(&ctx.lang_hint);
        ctx.cue_stage = ctx.cue_stage.max(1);
        ctx.cue_at = (!mock_mode()).then(|| tokio::time::Instant::now() + WORKING_CUE_DELAY);
        queue_cue(ctx, reply);
        return;
    }
    let g = ctx.state.on_barge_in();
    ctx.cue_at = None;
    let _ = ctx.gen_tx.send(g);
    ctx.chunker.discard_pending();
    emit_ctrl(&ctx.ctrl_tx, json!({ "type": "transcript", "text": trimmed, "role": "user", "gen": g }));
    if is_final && first_seg && is_handoff_command(trimmed) {
        ctx.pending_speech.clear();
        ctx.flush_at = None;
        emit_ctrl(&ctx.ctrl_tx, json!({ "type": "handoff", "target": "chat" }));
        return;
    }
    if is_final && first_seg && is_stop_command(trimmed) {
        ctx.pending_speech.clear();
        ctx.flush_at = None;
        ctx.cue_at = None;
        let cancelled = halt_bot_turn(&ctx.app, &ctx.bot_id, &mut ctx.state, &ctx.gen_tx);
        ctx.chunker.reset();
        emit_ctrl(&ctx.ctrl_tx, json!({ "type": "stopped", "msgId": cancelled, "gen": ctx.state.tts_generation }));
        queue_tts(ctx, "Stopped.".to_string());
        return;
    }
    if is_final && first_seg && reject_verbal_approval(ctx, trimmed) {
        return;
    }
    ctx.state.active_msg_id = None;
    ctx.pending_speech.push(trimmed.to_string());
    schedule_or_flush(ctx);
}

pub(super) fn schedule_or_flush(ctx: &mut SessionCtx) {
    if ctx.pending_speech.is_empty() || ctx.user_speaking || ctx.stt_order.in_flight() > 0 {
        ctx.flush_at = None;
        return;
    }
    if !mock_mode() && ctx.app.is_working(&ctx.bot_id) {
        ctx.flush_at = Some(tokio::time::Instant::now() + Duration::from_millis(1200));
    } else if !mock_mode() && looks_incomplete(&ctx.pending_speech.join(" ")) {
        ctx.flush_at = Some(tokio::time::Instant::now() + Duration::from_millis(850));
    } else {
        flush_pending_speech(ctx);
    }
}

pub(super) fn flush_pending_speech(ctx: &mut SessionCtx) {
    ctx.flush_at = None;
    let joined = std::mem::take(&mut ctx.pending_speech).join(" ");
    if joined.trim().is_empty() || reject_verbal_approval(ctx, &joined) {
        return;
    }
    let g = ctx.state.on_barge_in();
    let _ = ctx.gen_tx.send(g);
    ctx.chunker.discard_pending();
    match ctx.app.user_message_typed(&ctx.bot_id, &joined, None, true, false) {
        Ok(msg) => {
            ctx.chunker.reset();
            ctx.state.track_msg(msg.id);
            ctx.turn_t0 = Some(std::time::Instant::now());
            ctx.cue_stage = 0;
            ctx.cue_at = (!mock_mode()).then(|| tokio::time::Instant::now() + THINK_CUE_DELAY);
            emit_ctrl(&ctx.ctrl_tx, json!({ "type": "turn_started", "msgId": msg.id, "gen": g }));
        }
        Err((_, err)) => emit_ctrl(&ctx.ctrl_tx, json!({ "type": "error", "message": err })),
    }
}

pub(super) fn fire_cue(ctx: &mut SessionCtx) {
    ctx.cue_at = None;
    if ctx.user_speaking || !ctx.pending_speech.is_empty() || ctx.state.active_msg_id.is_none() || !ctx.app.is_working(&ctx.bot_id) {
        return;
    }
    let text = match ctx.cue_stage {
        0 => {
            ctx.cue_stage = 1;
            ctx.cue_at = Some(tokio::time::Instant::now() + WORKING_CUE_DELAY);
            ctx.cues.next_thinking(&ctx.lang_hint)
        }
        1 => {
            ctx.cue_stage = 2;
            ctx.cues.next_working(&ctx.lang_hint)
        }
        _ => return,
    };
    eprintln!("[voice_v2] cue stage={} chars={}", ctx.cue_stage, text.chars().count());
    queue_cue(ctx, text);
}

pub(super) fn handle_app_event(ctx: &mut SessionCtx, raw: &str) {
    let Ok(v) = serde_json::from_str::<Value>(raw) else { return };
    match v["type"].as_str() {
        Some("draft") if v["botId"].as_str() == Some(&ctx.bot_id) => {
            if ctx.state.active_msg_id.is_none() {
                return;
            }
            if let Some(tid) = v["turnId"].as_i64() && ctx.state.active_msg_id != Some(tid) {
                return;
            }
            if let Some(txt) = v["text"].as_str() {
                if !txt.trim().is_empty() {
                    ctx.cue_at = None;
                }
                for sentence in ctx.chunker.push_draft(txt) {
                    queue_tts(ctx, sentence);
                }
            }
        }
        Some("message") => handle_bot_message(ctx, &v["message"], v["turnId"].as_i64(), v["turnRole"].as_str().unwrap_or("")),
        Some("status") if v["botId"].as_str() == Some(&ctx.bot_id) && v["working"].as_bool() == Some(false) => {
            ctx.cue_at = None;
            schedule_or_flush(ctx);
        }
        _ => {}
    }
}

pub(super) fn handle_bot_message(ctx: &mut SessionCtx, m: &Value, turn_id: Option<i64>, turn_role: &str) {
    if m["botId"].as_str() != Some(&ctx.bot_id) || m["role"].as_str() != Some("bot") {
        return;
    }
    let msg_id = m["id"].as_i64().unwrap_or(0);
    if msg_id > 0 && ctx.state.active_msg_id.is_some_and(|aid| msg_id < aid) {
        return;
    }
    if m["stopped"].as_bool() == Some(true) || ctx.state.is_stopped(msg_id) {
        ctx.cue_at = None;
        ctx.state.on_stop();
        ctx.chunker.reset();
        return;
    }
    if m["question"].is_object() && m["question"]["approval"] == json!(true) {
        if ctx.state.mark_card_announced(msg_id) {
            emit_ctrl(&ctx.ctrl_tx, json!({ "type": "card_pending", "msgId": msg_id }));
            queue_tts(ctx, "I put an approval card in chat. Check the screen when you can.".into());
        }
        return;
    }
    if let Some(tid) = turn_id {
        let match_active = ctx.state.active_msg_id == Some(tid);
        let idle_reply = ctx.state.active_msg_id.is_none()
            && turn_role == "reply"
            && !ctx.user_speaking
            && ctx.pending_speech.is_empty();
        if !match_active && !idle_reply {
            return;
        }
        if match_active {
            ctx.cue_at = None;
        }
    } else if ctx.state.active_msg_id.is_none() {
        return;
    } else {
        ctx.cue_at = None;
    }
    let text = m["text"].as_str().unwrap_or("");
    for sentence in ctx.chunker.flush(text) {
        queue_tts(ctx, sentence);
    }
    if !text.trim().is_empty() {
        emit_ctrl(&ctx.ctrl_tx, json!({ "type": "bot_text", "msgId": msg_id, "text": text }));
    }
}

pub fn collect_speech_hints(app: &App) -> Vec<String> {
    let mut raw = Vec::new();
    for b in app.db.bots() {
        raw.push(b.name);
    }
    app.db.with(|c| {
        for sql in [
            "SELECT name FROM rooms WHERE TRIM(name) != '' LIMIT 30",
            "SELECT title FROM artifacts WHERE TRIM(title) != '' ORDER BY updated_at DESC LIMIT 30",
            "SELECT text FROM mem_cards WHERE status = 'active' ORDER BY importance DESC, updated_at DESC LIMIT 40",
        ] {
            if let Ok(mut stmt) = c.prepare(sql)
                && let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0))
            {
                for line in rows.flatten() {
                    extract_hint_terms(&line, &mut raw);
                }
            }
        }
    });
    for f in ["USER.md", "SHARED_PROFILE.md"] {
        if let Ok(txt) = std::fs::read_to_string(app.cfg.data_dir.join(f)) {
            extract_hint_terms(&txt, &mut raw);
        }
    }
    for d in ["SuperBot", "Claude", "Codex", "Antigravity"] {
        raw.push(d.into());
    }
    dedup_hints(raw)
}

pub fn extract_hint_terms(text: &str, out: &mut Vec<String>) {
    let trimmed = text.trim();
    if trimmed.len() >= 2 && trimmed.len() <= 40 && !trimmed.contains(['/', '\\', '@', '=', '\n']) {
        out.push(trimmed.to_string());
    }
    let words: Vec<&str> = text
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .map(|w| w.trim_matches('-'))
        .filter(|w| w.len() >= 2 && w.len() <= 36)
        .collect();
    for (i, w) in words.iter().enumerate() {
        let upper = w.chars().filter(|c| c.is_uppercase()).count();
        let lower = w.chars().filter(|c| c.is_lowercase()).count();
        if (upper >= 2 && lower >= 1) || (w.contains('-') && upper >= 1) {
            out.push((*w).to_string());
        }
        if i + 1 < words.len() && is_cap(w) && is_cap(words[i + 1]) {
            let pair = format!("{w} {}", words[i + 1]);
            if pair.len() <= 40 {
                out.push(pair);
            }
        }
    }
}

fn is_cap(w: &str) -> bool {
    w.chars().next().is_some_and(|c| c.is_uppercase()) && w.chars().skip(1).any(|c| c.is_lowercase())
}

fn dedup_hints(raw: Vec<String>) -> Vec<String> {
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    for s in raw {
        let t = s.trim();
        if t.len() < 2 || t.len() > 40 || t.contains(['/', '\\', '@', '=']) {
            continue;
        }
        if seen.insert(t.to_lowercase()) {
            out.push(t.to_string());
            if out.len() >= MAX_HINTS {
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::voice_v2::{chunker::SentenceChunker, gcp::SpeechBackend, state::{CallState, SttOrderer}};
    use crate::runner::Config;
    use std::sync::Arc;
    use tokio::sync::{mpsc, watch};

    fn test_ctx() -> (SessionCtx, mpsc::Receiver<Value>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("turns-test-{}", crate::db::now()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = crate::db::Db::open(&dir.join("data/app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(db, Config {
            data_dir: dir.join("data"), workspace: dir.clone(), user_name: "U".into(), bin_dir: dir.clone(),
            api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into(),
        }, None);
        let bot = app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
        let (ctrl_tx, ctrl_rx) = mpsc::channel(16);
        let (tts_tx, _tts_rx) = mpsc::channel(16);
        let (stt_tx, _stt_rx) = mpsc::unbounded_channel();
        let (brief_tx, _brief_rx) = mpsc::channel(4);
        let (gen_tx, _gen_rx) = watch::channel(0);
        let ctx = SessionCtx {
            app, bot_id: bot.id, call_id: 1, started_ms: 0, voice_name: "Kore".into(), speed: 1.0,
            lang_hint: "en-US".into(), max_minutes: 30, backend: SpeechBackend::Mock, pcm_buf: Vec::new(),
            state: CallState::new(), chunker: SentenceChunker::new(), gen_tx, tts_tx, ctrl_tx, stt_tx, brief_tx,
            turn_t0: None, user_speaking: false, stt_order: SttOrderer::default(), pending_speech: Vec::new(),
            flush_at: None, cue_at: None, cue_stage: 0,
            cues: super::super::cues::CuePicker::new(7, Some("Alex".into())), stt_hints: Arc::new(Vec::new()),
        };
        (ctx, ctrl_rx, dir)
    }

    #[test]
    fn draft_and_guards_control_cue_timer() {
        let (mut ctx, _ctrl_rx, dir) = test_ctx();
        let bid = ctx.bot_id.clone();
        ctx.state.track_msg(100);
        ctx.cue_at = Some(tokio::time::Instant::now() + THINK_CUE_DELAY);
        handle_app_event(&mut ctx, &json!({ "type": "draft", "botId": bid, "turnId": 100, "text": "Good question" }).to_string());
        assert!(ctx.cue_at.is_none());
        ctx.user_speaking = true;
        fire_cue(&mut ctx);
        assert_eq!(ctx.cue_stage, 0);
        ctx.user_speaking = false;
        ctx.state.active_msg_id = None;
        fire_cue(&mut ctx);
        assert_eq!(ctx.cue_stage, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn extract_hint_terms_picks_camel_hyphen_and_pairs() {
        let mut out = Vec::new();
        extract_hint_terms("Built VectoBots, VectoCode, AcmeApp, and Do-it-all plus NorthStar.", &mut out);
        let hints = dedup_hints(out);
        for k in ["VectoBots", "VectoCode", "AcmeApp", "Do-it-all", "NorthStar"] {
            assert!(hints.iter().any(|h| h == k), "missing {k} in {hints:?}");
        }
    }

    #[test]
    fn handle_bot_message_filters_by_turn_id() {
        let (mut ctx, mut ctrl_rx, dir) = test_ctx();
        let bid = ctx.bot_id.clone();
        ctx.state.track_msg(100);
        handle_bot_message(&mut ctx, &json!({ "id": 500, "botId": bid, "role": "bot", "text": "Stale reply." }), Some(99), "reply");
        assert!(ctrl_rx.try_recv().is_err());
        handle_bot_message(&mut ctx, &json!({ "id": 501, "botId": bid, "role": "bot", "text": "Right answer." }), Some(100), "user");
        assert_eq!(ctrl_rx.try_recv().unwrap()["text"], "Right answer.");
        ctx.state.active_msg_id = None;
        handle_bot_message(&mut ctx, &json!({ "id": 502, "botId": bid, "role": "bot", "text": "Peer update." }), Some(101), "reply");
        assert_eq!(ctrl_rx.try_recv().unwrap()["text"], "Peer update.");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn voice_stop_preserves_active_msg_id_until_halt() {
        let (mut ctx, mut ctrl_rx, dir) = test_ctx();
        ctx.state.track_msg(777);
        process_transcript(&mut ctx, "stop".into(), Some("en-US".into()), true);
        assert!(ctx.state.is_stopped(777), "spoken stop must mark active turn stopped");
        let events: Vec<Value> = std::iter::from_fn(|| ctrl_rx.try_recv().ok()).collect();
        assert!(events.iter().any(|e| e["type"] == "stopped" && e["msgId"] == 777), "got {events:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn local_utterance_requires_local_backend_and_streams_bot_turn() {
        let (mut ctx, mut ctrl_rx, dir) = test_ctx();
        // Default Mock backend rejects local_utterance when non-local.
        handle_local_utterance(&mut ctx, &json!({ "text": "check status" }));
        assert_eq!(ctrl_rx.try_recv().unwrap()["type"], "error");
        // Local backend accepts local_utterance and starts a real Bot turn.
        ctx.backend = SpeechBackend::Local(crate::features::voice_v2::local::LocalSpeech::browser_only());
        handle_local_utterance(&mut ctx, &json!({ "text": "check status", "lang": "en-US" }));
        let events: Vec<Value> = std::iter::from_fn(|| ctrl_rx.try_recv().ok()).collect();
        assert!(events.iter().any(|e| e["type"] == "transcript" && e["text"] == "check status"));
        assert!(events.iter().any(|e| e["type"] == "turn_started"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
