//! Duplex WebSocket voice v2 session loop: transport, command dispatch, TTS worker, and billing.

use super::chunker::SentenceChunker;
use super::cues::{caller_name, CuePicker};
use super::gcp::SpeechBackend;
use super::state::{calc_cost_usd, CallState, SttDone, SttOrderer, MAX_PCM_BYTES};
use super::turns;
use crate::db::now;
use crate::runner::App;
use axum::extract::ws::{Message as WsMsg, WebSocket};
use rusqlite::params;
use serde_json::{json, Value};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

pub struct SessionParams {
    pub app: Arc<App>,
    pub bot_id: String,
    pub started_ms: i64,
    pub voice_name: String,
    pub speed: f64,
    pub max_minutes: i64,
    pub backend: SpeechBackend,
}

pub(super) struct OutAudio { pub(super) generation: u64, pub(super) pcm: Vec<u8> }
pub(super) struct TtsReq { generation: u64, text: String, voice: String, speed: f64, lang: String, is_cue: bool }
type ReadyBriefing = (String, String, Vec<String>, bool);

const CUE_TRAIL_SILENCE_BYTES: usize = 24_000 * 2 * 450 / 1000;

pub(super) struct SessionCtx {
    pub(super) app: Arc<App>,
    pub(super) bot_id: String,
    pub(super) call_id: i64,
    pub(super) started_ms: i64,
    pub(super) voice_name: String,
    pub(super) speed: f64,
    pub(super) lang_hint: String,
    pub(super) max_minutes: i64,
    pub(super) backend: SpeechBackend,
    pub(super) pcm_buf: Vec<u8>,
    pub(super) state: CallState,
    pub(super) chunker: SentenceChunker,
    pub(super) gen_tx: watch::Sender<u64>,
    pub(super) tts_tx: mpsc::Sender<TtsReq>,
    pub(super) ctrl_tx: mpsc::Sender<Value>,
    pub(super) stt_tx: mpsc::UnboundedSender<SttDone>,
    pub(super) brief_tx: mpsc::Sender<ReadyBriefing>,
    pub(super) turn_t0: Option<std::time::Instant>,
    pub(super) user_speaking: bool,
    pub(super) stt_order: SttOrderer,
    pub(super) pending_speech: Vec<String>,
    pub(super) flush_at: Option<tokio::time::Instant>,
    pub(super) cue_at: Option<tokio::time::Instant>,
    pub(super) cue_stage: u8,
    pub(super) cues: CuePicker,
    pub(super) stt_hints: Arc<Vec<String>>,
}

struct TrackGuard {
    bot_id: String,
    call_id: i64,
}

impl Drop for TrackGuard {
    fn drop(&mut self) {
        super::untrack_call(&self.bot_id, self.call_id);
        if !super::is_call_live(&self.bot_id) {
            crate::adapters::warm::drop_bot(&self.bot_id);
        }
    }
}

pub async fn run_ws(mut sock: WebSocket, p: SessionParams) {
    let is_local = p.backend.is_local();
    let local_tts = p.backend.local_tts_mode();
    let call_id = super::open_call_row_for(&p.app, &p.bot_id, p.started_ms, is_local);
    super::track_call(&p.bot_id, call_id);
    let _track_guard = TrackGuard { bot_id: p.bot_id.clone(), call_id };
    let (ctrl_tx, mut ctrl_rx) = mpsc::channel::<Value>(64);
    let (audio_tx, mut audio_rx) = mpsc::channel::<OutAudio>(32);
    let (stt_tx, mut stt_rx) = mpsc::unbounded_channel::<SttDone>();
    let (brief_tx, mut brief_rx) = mpsc::channel::<ReadyBriefing>(4);
    let (tts_tx, tts_rx) = mpsc::channel::<TtsReq>(64);
    let (gen_tx, gen_rx) = watch::channel(0u64);
    let worker = tokio::spawn(tts_worker(tts_rx, gen_rx, p.backend.clone(), audio_tx, ctrl_tx.clone()));
    let mut app_rx = p.app.tx.subscribe();
    let is_mock = matches!(p.backend, SpeechBackend::Mock);
    let stt_hints = Arc::new(turns::collect_speech_hints(&p.app));
    let cues = CuePicker::new((call_id as u64).wrapping_mul(6364136223846793005) ^ (p.started_ms as u64), caller_name(&p.app));
    let mut ctx = SessionCtx {
        app: p.app, bot_id: p.bot_id, call_id, started_ms: p.started_ms, voice_name: p.voice_name,
        speed: p.speed, lang_hint: "en-US".into(), max_minutes: p.max_minutes, backend: p.backend, pcm_buf: Vec::new(),
        state: CallState::new(), chunker: SentenceChunker::new(), gen_tx, tts_tx, ctrl_tx, stt_tx, brief_tx,
        turn_t0: None, user_speaking: false, stt_order: SttOrderer::default(), pending_speech: Vec::new(),
        flush_at: None, cue_at: None, cue_stage: 0, cues, stt_hints,
    };
    let ready = json!({
        "type": "ready",
        "callId": ctx.call_id,
        "sampleRate": 24000,
        "mock": is_mock,
        "mode": if is_local { "local" } else { "v2" },
        "localTts": local_tts,
    });
    if send_ws_json(&mut sock, &ready).await.is_err() {
        return cleanup_session(&mut ctx, worker).await;
    }
    let (warm, pre_app, pre_bot) = (ctx.backend.clone(), ctx.app.clone(), ctx.bot_id.clone());
    tokio::spawn(async move {
        warm.warmup().await;
        if !is_mock && !super::gcp::mock_mode() { pre_app.prewarm_voice(&pre_bot).await; }
    });
    event_loop(&mut sock, &mut ctx, &mut app_rx, &mut ctrl_rx, &mut audio_rx, &mut stt_rx, &mut brief_rx).await;
    cleanup_session(&mut ctx, worker).await;
}

async fn wait_flush(at: Option<tokio::time::Instant>) {
    match at { Some(t) => tokio::time::sleep_until(t).await, None => std::future::pending().await }
}

async fn event_loop(
    sock: &mut WebSocket,
    ctx: &mut SessionCtx,
    app_rx: &mut tokio::sync::broadcast::Receiver<String>,
    ctrl_rx: &mut mpsc::Receiver<Value>,
    audio_rx: &mut mpsc::Receiver<OutAudio>,
    stt_rx: &mut mpsc::UnboundedReceiver<SttDone>,
    brief_rx: &mut mpsc::Receiver<ReadyBriefing>,
) {
    let mut beat = tokio::time::interval(Duration::from_secs(20));
    beat.tick().await;
    loop {
        tokio::select! {
            biased;
            ctrl = ctrl_rx.recv() => match ctrl {
                Some(v) => if send_ws_json(sock, &v).await.is_err() { break },
                None => break,
            },
            frame = sock.recv() => match handle_ws_frame(ctx, frame).await {
                ControlFlow::Continue(()) => {}
                ControlFlow::Break(()) => break,
            },
            stt = stt_rx.recv() => match stt {
                Some(done) => for item in ctx.stt_order.push(done) {
                    match item.res {
                        Ok(r) => turns::process_transcript(ctx, r.transcript, Some(r.language_code), item.is_final),
                        Err(e) => { emit_ctrl(&ctx.ctrl_tx, json!({ "type": "error", "message": e })); turns::schedule_or_flush(ctx); }
                    }
                },
                None => break,
            },
            audio = audio_rx.recv() => match audio {
                Some(a) => if write_audio(sock, ctx.state.tts_generation, a).await.is_err() { break },
                None => break,
            },
            Some((bid, script, segs, is_es)) = brief_rx.recv() => {
                ctx.cue_at = None;
                ctx.lang_hint = if is_es { "es-US".into() } else { "en-US".into() };
                let g = ctx.state.on_barge_in();
                let _ = ctx.gen_tx.send(g);
                ctx.chunker.discard_pending();
                emit_ctrl(&ctx.ctrl_tx, json!({ "type": "briefing_started", "briefingId": bid, "script": script, "gen": g }));
                for text in segs { queue_tts(ctx, text); }
            }
            ev = app_rx.recv() => match ev {
                Ok(raw) => turns::handle_app_event(ctx, &raw),
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => ctx.chunker.reset(),
            },
            _ = wait_flush(ctx.flush_at) => turns::flush_pending_speech(ctx),
            _ = wait_flush(ctx.cue_at) => turns::fire_cue(ctx),
            _ = beat.tick() => if !check_beat(ctx) { let _ = send_ws_json(sock, &json!({ "type": "limit_reached" })).await; break; },
        }
    }
}

async fn write_audio(sock: &mut WebSocket, cur_gen: u64, audio: OutAudio) -> Result<(), ()> {
    if audio.generation != cur_gen || audio.pcm.is_empty() { return Ok(()); }
    send_ws_json(sock, &json!({ "type": "tts_chunk", "gen": audio.generation, "bytes": audio.pcm.len() })).await?;
    sock.send(WsMsg::Binary(audio.pcm.into())).await.map_err(|_| ())
}

async fn send_ws_json(sock: &mut WebSocket, v: &Value) -> Result<(), ()> {
    sock.send(WsMsg::Text(v.to_string().into())).await.map_err(|_| ())
}

async fn handle_ws_frame(ctx: &mut SessionCtx, frame: Option<Result<WsMsg, axum::Error>>) -> ControlFlow<()> {
    match frame {
        None | Some(Err(_)) | Some(Ok(WsMsg::Close(_))) => ControlFlow::Break(()),
        Some(Ok(WsMsg::Binary(b))) => {
            if ctx.pcm_buf.len() + b.len() <= MAX_PCM_BYTES { ctx.pcm_buf.extend_from_slice(&b); }
            ControlFlow::Continue(())
        }
        Some(Ok(WsMsg::Text(t))) => handle_text_cmd(ctx, &t).await,
        Some(Ok(_)) => ControlFlow::Continue(()),
    }
}

async fn handle_text_cmd(ctx: &mut SessionCtx, raw: &str) -> ControlFlow<()> {
    let v: Value = serde_json::from_str(raw).unwrap_or_default();
    match v["type"].as_str() {
        Some("barge_in") => {
            ctx.cue_at = None;
            let g = ctx.state.on_barge_in();
            let _ = ctx.gen_tx.send(g); ctx.chunker.discard_pending();
            emit_ctrl(&ctx.ctrl_tx, json!({ "type": "barge_in_ack", "gen": g }));
        }
        Some("stop") => {
            ctx.pending_speech.clear(); ctx.flush_at = None; ctx.cue_at = None; ctx.stt_order.discard_pending();
            let cancelled = halt_bot_turn(&ctx.app, &ctx.bot_id, &mut ctx.state, &ctx.gen_tx);
            ctx.chunker.reset();
            emit_ctrl(&ctx.ctrl_tx, json!({ "type": "stopped", "msgId": cancelled, "gen": ctx.state.tts_generation }));
        }
        Some("speech_start") => { ctx.user_speaking = true; ctx.flush_at = None; ctx.cue_at = None; }
        Some("stt_chunk") => turns::spawn_recognize(ctx, false),
        Some("end_utterance") => { ctx.user_speaking = false; turns::spawn_recognize(ctx, true); }
        Some("clear_pcm") => { ctx.user_speaking = false; ctx.pcm_buf.clear(); turns::schedule_or_flush(ctx); }
        Some("utterance") => turns::handle_mock_utterance(ctx, &v),
        Some("local_utterance") => turns::handle_local_utterance(ctx, &v),
        Some("play_briefing") => {
            if ctx.state.active_msg_id.is_some() {
                let _ = halt_bot_turn(&ctx.app, &ctx.bot_id, &mut ctx.state, &ctx.gen_tx);
            }
            let (app, bot_id, btx, ctx_ctrl) = (ctx.app.clone(), ctx.bot_id.clone(), ctx.brief_tx.clone(), ctx.ctrl_tx.clone());
            tokio::spawn(async move {
                match super::super::briefing::latest_or_generate_live(&app, Some(&bot_id)).await {
                    Some(b) => {
                        let is_es = super::super::briefing::is_spanish(&app);
                        let segs: Vec<String> = b.segments.into_iter().map(|s| s.text).collect();
                        let _ = btx.send((b.id, b.script, segs, is_es)).await;
                    }
                    None => emit_ctrl(&ctx_ctrl, json!({ "type": "error", "message": "No morning briefing is ready yet." })),
                }
            });
        }
        Some("set_voice") => if let Some(name) = v["voice"].as_str().and_then(|s| super::gcp::SUPPORTED_VOICES.iter().copied().find(|v| *v == s)) {
            ctx.voice_name = name.to_string();
        },
        Some("ping") => { touch_beat(&ctx.app, ctx.call_id); emit_ctrl(&ctx.ctrl_tx, json!({ "type": "pong" })); }
        Some("hangup") => return ControlFlow::Break(()),
        _ => {}
    }
    ControlFlow::Continue(())
}

pub fn halt_bot_turn(app: &App, bot_id: &str, state: &mut CallState, gen_tx: &watch::Sender<u64>) -> Option<i64> {
    let cancelled = state.on_stop();
    let _ = gen_tx.send(state.tts_generation);
    if let Some(id) = cancelled { let _ = app.stop_run(bot_id, id, "stopped"); }
    app.stop(bot_id);
    cancelled
}

pub(super) fn queue_tts(ctx: &mut SessionCtx, text: String) {
    ctx.cue_at = None;
    if let Some(t0) = ctx.turn_t0.take() {
        eprintln!("[voice_v2] first_chunk={}ms chars={}", t0.elapsed().as_millis(), text.chars().count());
    }
    send_tts_req(ctx, text, false);
}

pub(super) fn queue_cue(ctx: &mut SessionCtx, text: String) {
    send_tts_req(ctx, text, true);
}

fn send_tts_req(ctx: &SessionCtx, text: String, is_cue: bool) {
    let _ = ctx.tts_tx.try_send(TtsReq {
        generation: ctx.state.tts_generation, text, voice: ctx.voice_name.clone(), speed: ctx.speed, lang: ctx.lang_hint.clone(), is_cue,
    });
}

pub(super) fn emit_ctrl(tx: &mpsc::Sender<Value>, v: Value) { let _ = tx.try_send(v); }

async fn tts_worker(
    mut rx: mpsc::Receiver<TtsReq>,
    mut gen_rx: watch::Receiver<u64>,
    backend: SpeechBackend,
    audio_tx: mpsc::Sender<OutAudio>,
    ctrl_tx: mpsc::Sender<Value>,
) {
    while let Some(req) = rx.recv().await {
        if *gen_rx.borrow() != req.generation { continue; }
        let t0 = std::time::Instant::now();
        let res = tokio::select! {
            r = backend.synthesize_or_browser(&req.text, &req.voice, req.speed, &req.lang) => Some(r),
            _ = wait_gen_change(&mut gen_rx, req.generation) => None,
        };
        match res {
            Some(Ok(Some(mut pcm))) if *gen_rx.borrow() == req.generation && !pcm.is_empty() => {
                eprintln!("[voice_v2] tts_synth={}ms chars={} audio_bytes={}", t0.elapsed().as_millis(), req.text.chars().count(), pcm.len());
                if req.is_cue {
                    pcm.resize(pcm.len() + CUE_TRAIL_SILENCE_BYTES, 0);
                }
                let _ = audio_tx.send(OutAudio { generation: req.generation, pcm }).await;
            }
            Some(Ok(None)) if *gen_rx.borrow() == req.generation && !req.text.trim().is_empty() => {
                emit_ctrl(&ctrl_tx, json!({
                    "type": "local_tts",
                    "gen": req.generation,
                    "text": req.text,
                    "lang": super::gcp::detect_lang(&req.text, Some(&req.lang)),
                    "speed": req.speed,
                    "cue": req.is_cue,
                }));
            }
            Some(Err(e)) if *gen_rx.borrow() == req.generation => {
                emit_ctrl(&ctrl_tx, json!({ "type": "error", "message": e }));
            }
            _ => {}
        }
    }
}

async fn wait_gen_change(gen_rx: &mut watch::Receiver<u64>, expected: u64) {
    while *gen_rx.borrow() == expected { if gen_rx.changed().await.is_err() { return; } }
}

fn touch_beat(app: &App, call_id: i64) {
    app.db.with(|c| c.execute("UPDATE voice_calls SET last_beat = ? WHERE id = ? AND ended_at IS NULL", params![now(), call_id]).ok());
}

fn check_beat(ctx: &SessionCtx) -> bool {
    touch_beat(&ctx.app, ctx.call_id);
    let elapsed_secs = ((now() - ctx.started_ms).max(0)) / 1000;
    if elapsed_secs / 60 >= ctx.max_minutes {
        return false;
    }
    if ctx.backend.is_local() {
        return true;
    }
    if super::super::all_limits::over(&ctx.app, "voice", "day") { return false; }
    if let Some(cap) = super::super::all_limits::rule(&ctx.app, "voice", "day").map(|r| r.amount).filter(|&c| c > 0.0) {
        if super::super::all_limits::spent(&ctx.app, "voice", "day") + calc_cost_usd(elapsed_secs) >= cap { return false; }
    }
    true
}

async fn cleanup_session(ctx: &mut SessionCtx, worker: tokio::task::JoinHandle<()>) {
    let g = ctx.state.on_barge_in(); let _ = ctx.gen_tx.send(g); worker.abort();
    super::finish_v2_call(&ctx.app, ctx.call_id, &mut ctx.state, ctx.started_ms);
    super::untrack_call(&ctx.bot_id, ctx.call_id);
    if !super::is_call_live(&ctx.bot_id) { crate::adapters::warm::drop_bot(&ctx.bot_id); }
}
