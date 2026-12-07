//! Direct duplex voice v2 feature: Rust STT/LLM/TTS pipeline over same-site WebSocket.

pub mod boardroom;
pub mod chunker;
pub mod cues;
pub mod gcp;
pub mod session;
pub mod state;
pub mod turns;

#[cfg(test)]
mod tests;

use super::{user_only, AppState, Caller, Feature};
use crate::db::{now, Bot};
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use gcp::{mock_mode, resolve_credentials, SpeechBackend};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

pub struct F;

const MAX_WS_BYTES: usize = 256 * 1024;

static ACTIVE_CALLS: LazyLock<Mutex<HashMap<String, HashSet<i64>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static WARM_HINTS: LazyLock<Mutex<HashMap<String, (i64, u64)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static WARM_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub fn mark_warm_interest(bot_id: &str, ttl_ms: i64) {
    let ttl = ttl_ms.max(10_000);
    let g = WARM_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut map) = WARM_HINTS.lock() {
        let now_ms = now();
        map.retain(|_, (exp, _)| *exp > now_ms);
        map.insert(bot_id.to_string(), (now_ms + ttl, g));
    }
    let bid = bot_id.to_string();
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(ttl as u64 + 50)).await;
            let expired = WARM_HINTS.lock().is_ok_and(|mut m| {
                let drop_it = m.get(&bid).is_some_and(|(exp, sg)| *sg == g && *exp <= now());
                if drop_it { m.remove(&bid); }
                drop_it
            });
            if expired && !is_call_live(&bid) {
                crate::adapters::warm::drop_bot(&bid);
            }
        });
    }
}

pub fn is_warm_wanted(bot_id: &str) -> bool {
    if is_call_live(bot_id) {
        return true;
    }
    WARM_HINTS
        .lock()
        .map(|m| m.get(bot_id).is_some_and(|(exp, _)| *exp > now()))
        .unwrap_or(false)
}

pub fn track_call(bot_id: &str, call_id: i64) {
    if let Ok(mut map) = ACTIVE_CALLS.lock() {
        map.entry(bot_id.to_string()).or_default().insert(call_id);
    }
}

pub fn untrack_call(bot_id: &str, call_id: i64) {
    if let Ok(mut map) = ACTIVE_CALLS.lock()
        && let Some(set) = map.get_mut(bot_id)
    {
        set.remove(&call_id);
        if set.is_empty() {
            map.remove(bot_id);
        }
    }
}

pub fn is_call_live(bot_id: &str) -> bool {
    ACTIVE_CALLS.lock().ok().is_some_and(|m| m.contains_key(bot_id))
}

pub fn active_call_count() -> usize {
    ACTIVE_CALLS.lock().ok().map_or(0, |m| m.values().map(HashSet::len).sum())
}

pub fn engine(app: &App) -> &'static str {
    if super::settings::get(app, "voice_engine").as_deref() == Some("v2") { "v2" } else { "legacy" }
}

pub fn live_turn_prefix() -> &'static str {
    "[Live voice call: reply briefly in plain spoken words without markdown or raw URLs. Before calling any tool or delegating with botctl delegate/ask, first say one short spoken sentence to acknowledge, then run the tool directly (never in the background) and reply right away without waiting.]"
}

impl Feature for F {
    fn name(&self) -> &'static str {
        "voice_v2"
    }

    fn prompt(&self, _app: &App, bot: &Bot) -> Option<String> {
        if is_call_live(&bot.id) {
            return Some("\n## Voice v2 channel\n- Speak naturally in short sentences without code blocks or raw URLs.\n- Before using any tool or handing off work, say one short spoken sentence so the caller knows right away.\n- Never wait, sleep, or poll for another Bot, and never run `botctl` in a background shell: run `botctl delegate` or `botctl ask` directly and reply to the user right away; the other Bot's result will arrive automatically when ready.\n".into());
        }
        None
    }

    fn migrate(&self, c: &Connection) {
        c.execute("ALTER TABLE voice_calls ADD COLUMN engine TEXT", []).ok();
        c.execute("ALTER TABLE voice_calls ADD COLUMN tts_chars INTEGER NOT NULL DEFAULT 0", []).ok();
        c.execute("ALTER TABLE voice_calls ADD COLUMN stt_seconds REAL NOT NULL DEFAULT 0", []).ok();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/voice/v2/status", get(status))
            .route("/voice/v2/settings", put(put_settings))
            .route("/voice/v2/preview", post(preview_voice))
            .route("/voice/v2/session", post(create_session))
            .route("/voice/v2/ws/{bot_id}", get(ws_upgrade))
            .merge(boardroom::routes())
            .layer(axum::middleware::from_fn(super::code_env::same_site_only))
    }
}

async fn status(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let configured = resolve_credentials().is_some();
    let mock = mock_mode();
    Ok(Json(json!({
        "engine": engine(&app),
        "configured": configured,
        "mockMode": mock,
        "ready": configured || mock,
        "activeCallCount": active_call_count(),
        "ratePerMinUsd": state::RATE_PER_MIN_USD,
    })))
}

async fn put_settings(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Json(v): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let eng = v["engine"].as_str().unwrap_or("");
    if eng != "legacy" && eng != "v2" {
        return Err(bad("Voice engine must be legacy or v2."));
    }
    super::settings::set(&app, "voice_engine", eng);
    Ok(Json(json!({ "ok": true, "engine": eng })))
}

async fn preview_with_backend(voice: &str, backend: Option<&SpeechBackend>) -> Result<Value, ApiError> {
    if !gcp::SUPPORTED_VOICES.contains(&voice) {
        return Err(bad("Unknown voice."));
    }
    let own;
    let b = match backend {
        Some(b) => b,
        None => {
            own = SpeechBackend::from_env().map_err(bad)?;
            &own
        }
    };
    let pcm = b
        .synthesize("Hi, I'm your Bot. This is how I sound.", voice, 1.0, "en-US")
        .await
        .map_err(bad)?;
    Ok(json!({ "ok": true, "voice": voice, "audio": STANDARD.encode(&pcm) }))
}

async fn preview_voice(
    Extension(caller): Extension<Caller>,
    Json(v): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    preview_with_backend(v["voice"].as_str().unwrap_or("").trim(), None)
        .await
        .map(Json)
}

async fn create_session(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Json(v): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let bot_id = v["botId"].as_str().unwrap_or("").trim();
    let bot = app.db.bot(bot_id).ok_or_else(|| bad("Unknown Bot."))?;
    check_cap(&app)?;
    let backend = SpeechBackend::from_env().map_err(bad)?;
    let p = super::voice::prefs(&app);
    let voice = super::voice::bot_voice(&app, &bot.id);
    Ok(Json(json!({
        "ok": true,
        "engine": "v2",
        "botId": bot.id,
        "botName": bot.name,
        "voice": voice,
        "speed": p.speed,
        "maxMinutes": p.max_minutes,
        "wsPath": format!("/api/voice/v2/ws/{}", bot.id),
        "mock": matches!(backend, SpeechBackend::Mock),
    })))
}

async fn ws_upgrade(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(bot_id): Path<String>,
    ws: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    user_only(caller)?;
    let bot = app.db.bot(&bot_id).ok_or_else(|| bad("Unknown Bot."))?;
    check_cap(&app)?;
    let backend = SpeechBackend::from_env().map_err(bad)?;
    let p = super::voice::prefs(&app);
    let voice_name = super::voice::bot_voice(&app, &bot.id);
    let started_ms = now();
    let params = session::SessionParams {
        app,
        bot_id: bot.id,
        started_ms,
        voice_name,
        speed: p.speed,
        max_minutes: p.max_minutes,
        backend,
    };
    Ok(ws.max_message_size(MAX_WS_BYTES).on_upgrade(move |sock| session::run_ws(sock, params)))
}

pub(crate) fn check_cap(app: &App) -> Result<(), ApiError> {
    super::voice::close_stale(app);
    if super::all_limits::over(app, "voice", "day") {
        let cap = super::voice::prefs(app).daily_cap_usd;
        return Err(bad(format!(
            "You reached the voice limit of ${:.2}. Raise it on the Limits page (Costs), or switch it to No limit.",
            cap
        )));
    }
    Ok(())
}

/// Records per-turn Voice v2 synthesis/STT usage against daily voice limits without adding chat call bubbles.
pub(crate) fn record_synth_usage(app: &App, bot_id: &str, kind: &str, est_seconds: i64, chars: usize) {
    let secs = est_seconds.max(1);
    let cost = state::calc_cost_usd(secs);
    let ts = now();
    app.db.with(|c| {
        c.execute(
            "INSERT INTO voice_calls (bot_id, provider, preview, started_at, last_beat, ended_at, seconds, cost_usd, tts_chars, kind, engine)
             VALUES (?, 'google-voice-v2', 0, ?, ?, ?, ?, ?, ?, ?, 'v2')",
            params![bot_id, ts, ts, ts, secs as f64, cost, chars as i64, kind],
        ).ok();
        c.execute(
            "INSERT INTO usage (bot_id, provider, model, input_tokens, output_tokens, cost_usd, at, billing)
             VALUES (?, 'google-voice-v2', 'chirp3-stt-tts', 0, ?, ?, ?, 'api')",
            params![bot_id, chars as i64, cost, ts],
        ).ok();
    });
    super::usage::check_limits(app);
}

pub(super) fn open_call_row(app: &App, bot_id: &str, started_ms: i64) -> i64 {
    let call_id = app.db.with(|c| {
        c.execute(
            "INSERT INTO voice_calls (bot_id, provider, preview, started_at, last_beat, kind, engine) VALUES (?, 'google-voice-v2', 0, ?, ?, 'v2', 'v2')",
            params![bot_id, started_ms, started_ms],
        ).ok();
        c.last_insert_rowid()
    });
    let m = app.db.add_message(bot_id, "routine", "Call", None, false, Some("voice-call"));
    app.db.with(|c| c.execute("UPDATE voice_calls SET marker_id = ? WHERE id = ?", params![m.id, call_id]).ok());
    app.push_message(&m);
    call_id
}

pub fn open_approval_card(app: &App, bot_id: &str) -> Option<i64> {
    app.db
        .cards_since(bot_id, 0)
        .into_iter()
        .rev()
        .find(|m| {
            m.question.as_ref().is_some_and(|q| {
                q["approval"] == json!(true)
                    && !q["picked"].is_number()
                    && q["expired"] != json!(true)
            })
        })
        .map(|m| m.id)
}

pub fn finish_v2_call(app: &App, call_id: i64, st: &mut state::CallState, started_ms: i64) -> Option<f64> {
    let ended = now();
    let secs = st.finish(ended, started_ms)?;
    let cost = state::calc_cost_usd(secs);
    let (changed, marker) = app.db.with(|c| {
        let n = c.execute(
            "UPDATE voice_calls SET ended_at = ?, seconds = ?, cost_usd = ? WHERE id = ? AND ended_at IS NULL",
            params![ended, secs as f64, cost, call_id],
        ).unwrap_or(0);
        if n != 1 {
            return (false, None);
        }
        let (bot, marker): (Option<String>, Option<i64>) = c
            .query_row("SELECT bot_id, marker_id FROM voice_calls WHERE id = ?", [call_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap_or((None, None));
        if let Some(ref b) = bot {
            c.execute(
                "INSERT INTO usage (bot_id, provider, model, input_tokens, output_tokens, cost_usd, at, billing) VALUES (?, 'google-voice-v2', 'chirp3-stt-tts', 0, 0, ?, ?, 'api')",
                params![b, cost, ended],
            ).ok();
        }
        (true, marker)
    });
    if !changed {
        return None;
    }
    if let Some(mid) = marker {
        let mins = ((secs as f64 / 60.0).round() as i64).max(1);
        app.db.with(|c| c.execute("UPDATE messages SET text = ? WHERE id = ?", params![format!("Call · {mins} min"), mid]).ok());
        if let Some(m) = app.db.message(mid) {
            app.push_message(&m);
        }
    }
    super::usage::check_limits(app);
    Some(cost)
}
