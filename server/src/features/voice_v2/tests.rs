//! Integration tests for duplex voice v2 routes, auth, safety invariants, and billing.

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

struct TestWorld {
    app: Arc<App>,
    dir: PathBuf,
    bot: Bot,
}

impl Drop for TestWorld {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world() -> TestWorld {
    let dir = std::env::temp_dir().join(format!("voice-v2-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let app = App::new(
        db,
        Config {
            data_dir: dir.join("data"),
            workspace: dir.clone(),
            user_name: "Tester".into(),
            bin_dir: dir.clone(),
            api_url: "http://127.0.0.1:1".into(),
            bot_token: "t".repeat(24),
            run_timeout: Duration::from_secs(5),
            default_harness: "claude".into(),
        },
        None,
    );
    let bot = app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    TestWorld { app, dir, bot }
}

fn rt() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap()
}

#[test]
fn settings_and_status_reject_bot_caller() {
    let w = world();
    rt().block_on(async {
        assert!(status(State(w.app.clone()), Extension(Caller::Bot)).await.is_err());
        assert!(
            put_settings(State(w.app.clone()), Extension(Caller::Bot), Json(json!({ "engine": "v2" })))
                .await
                .is_err()
        );
        assert!(
            create_session(State(w.app.clone()), Extension(Caller::Bot), Json(json!({ "botId": w.bot.id })))
                .await
                .is_err()
        );
        for mode in ["auto", "realtime", "local", "v2", "legacy"] {
            let res = put_settings(
                State(w.app.clone()),
                Extension(Caller::User),
                Json(json!({ "engine": mode })),
            )
            .await
            .unwrap();
            assert_eq!(res.0["engine"], mode);
            assert_eq!(engine(&w.app), mode);
        }
        assert!(
            put_settings(
                State(w.app.clone()),
                Extension(Caller::User),
                Json(json!({ "engine": "bad" })),
            )
            .await
            .is_err()
        );
    });
}

#[test]
fn open_approval_card_detected_and_left_untouched() {
    let w = world();
    let card = json!({
        "title": "Approval",
        "options": ["Approve", "Deny"],
        "approval": true
    });
    let m = w.app.db.add_bot_message(&w.bot.id, "Need approval", Some(&card), false, None, None);
    let found = open_approval_card(&w.app, &w.bot.id);
    assert_eq!(found, Some(m.id));
    assert!(state::is_approval_attempt("yes go ahead and approve", found.is_some()));
    // Card remains unpicked on disk.
    let saved = w.app.db.message(m.id).unwrap();
    assert!(saved.question.unwrap()["picked"].is_null());
}

#[test]
fn stop_halts_turn_and_marks_stopped_msg() {
    let w = world();
    let mut st = state::CallState::new();
    st.track_msg(777);
    let (gen_tx, _) = tokio::sync::watch::channel(0u64);
    let cancelled = session::halt_bot_turn(&w.app, &w.bot.id, &mut st, &gen_tx);
    assert_eq!(cancelled, Some(777));
    assert!(st.is_stopped(777));
    assert_eq!(st.active_msg_id, None);
    assert_eq!(st.tts_generation, 1);
}

#[test]
fn billing_closes_call_idempotently() {
    let w = world();
    let started = now() - 60_000;
    let call_id = open_call_row(&w.app, &w.bot.id, started);
    let mut st = state::CallState::new();
    let first = finish_v2_call(&w.app, call_id, &mut st, started);
    assert!(first.is_some());
    let second = finish_v2_call(&w.app, call_id, &mut st, started);
    assert!(second.is_none());
    let usage_rows: i64 = w.app.db.with(|c| {
        c.query_row("SELECT COUNT(*) FROM usage WHERE bot_id = ? AND provider = 'google-voice-v2'", [&w.bot.id], |r| r.get(0)).unwrap()
    });
    assert_eq!(usage_rows, 1);
}

#[test]
fn cap_check_blocks_new_session_when_over_limit() {
    let w = world();
    super::super::all_limits::put_row(&w.app, "voice", "day", Some(0.01));
    w.app.db.with(|c| {
        c.execute(
            "INSERT INTO voice_calls (bot_id, provider, preview, started_at, ended_at, seconds, cost_usd) VALUES (?, 'google-voice-v2', 0, ?, ?, 120, 0.05)",
            params![w.bot.id, now(), now()],
        ).unwrap();
    });
    rt().block_on(async {
        let err = create_session(
            State(w.app.clone()),
            Extension(Caller::User),
            Json(json!({ "botId": w.bot.id })),
        )
        .await;
        assert!(err.is_err());
    });
}

#[test]
fn preview_rejects_bot_and_unknown_voice() {
    rt().block_on(async {
        let bot_err = preview_voice(Extension(Caller::Bot), Json(json!({ "voice": "Sulafat" }))).await;
        assert!(bot_err.is_err());
        let bad_err = preview_voice(Extension(Caller::User), Json(json!({ "voice": "BadVoice" }))).await;
        assert!(bad_err.is_err());
        let ok = preview_with_backend("Sulafat", Some(&gcp::SpeechBackend::Mock))
            .await
            .unwrap();
        assert_eq!(ok["ok"], true);
        assert_eq!(ok["voice"], "Sulafat");
        assert!(!ok["audio"].as_str().unwrap_or("").is_empty());
    });
}

#[test]
fn live_call_prompt_guides_nonblocking_delegation() {
    let w = world();
    assert!(!is_call_live(&w.bot.id));
    assert!(F.prompt(&w.app, &w.bot).is_none());
    track_call(&w.bot.id, 999);
    assert!(is_call_live(&w.bot.id));
    let prompt = F.prompt(&w.app, &w.bot).unwrap();
    assert!(prompt.contains("botctl delegate"));
    assert!(prompt.contains("botctl ask"));
    assert!(prompt.contains("Never wait"));
    assert!(prompt.contains("short spoken sentence"));
    let prefix = live_turn_prefix();
    assert!(prefix.contains("botctl delegate"));
    assert!(prefix.contains("short spoken sentence"));
    assert!(prefix.contains("without waiting"));
    untrack_call(&w.bot.id, 999);
    assert!(!is_call_live(&w.bot.id));
}

#[test]
fn stt_orderer_delivers_burst_completions_without_wedging() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let mut order = state::SttOrderer::default();
    let seqs: Vec<u64> = (0..16).map(|_| order.alloc()).collect();
    assert_eq!(order.in_flight(), 16);
    for &seq in seqs.iter().rev() {
        tx.send(state::SttDone {
            seq,
            res: Ok(gcp::SttResult { transcript: format!("s{seq}"), language_code: "en-US".into() }),
            is_final: seq == 15,
        })
        .unwrap();
    }
    drop(tx);
    let mut delivered = Vec::new();
    while let Ok(item) = rx.try_recv() {
        delivered.extend(order.push(item));
    }
    assert_eq!(delivered.len(), 16);
    assert_eq!(order.in_flight(), 0);
}

#[test]
fn local_voice_mode_starts_without_gcp_or_cap_and_charges_zero() {
    let w = world();
    super::super::all_limits::put_row(&w.app, "voice", "day", Some(0.01));
    w.app.db.with(|c| {
        c.execute(
            "INSERT INTO voice_calls (bot_id, provider, preview, started_at, ended_at, seconds, cost_usd) VALUES (?, 'google-voice-v2', 0, ?, ?, 120, 0.05)",
            params![w.bot.id, now(), now()],
        ).unwrap();
    });
    rt().block_on(async {
        let st = status(State(w.app.clone()), Extension(Caller::User)).await.unwrap().0;
        assert_eq!(st["localReady"], true);
        let r = create_session(
            State(w.app.clone()),
            Extension(Caller::User),
            Json(json!({ "botId": w.bot.id, "mode": "local" })),
        )
        .await
        .unwrap()
        .0;
        assert_eq!(r["mode"], "local");
        assert!(r["wsPath"].as_str().unwrap().contains("?mode=local"));
    });
    let started = now() - 60_000;
    let call_id = open_call_row_for(&w.app, &w.bot.id, started, true);
    let mut call_state = state::CallState::new();
    let cost = finish_v2_call(&w.app, call_id, &mut call_state, started).unwrap();
    assert_eq!(cost, 0.0);
    let local_usage: i64 = w.app.db.with(|c| {
        c.query_row("SELECT COUNT(*) FROM usage WHERE bot_id = ? AND provider = 'local-voice'", [&w.bot.id], |r| r.get(0)).unwrap()
    });
    assert_eq!(local_usage, 0);
}
