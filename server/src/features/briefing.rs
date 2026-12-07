//! R7.2 Scheduled 90-second spoken Morning Executive Briefing with instant barge-in Q&A.

use super::{activity, settings, user_only, waiting, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path, Query, State};
use axum::middleware::from_fn;
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::Utc;
use chrono_tz::Tz;
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

#[path = "briefing_live.rs"]
mod live;

pub struct F;
const MAX_SEG_CHARS: usize = 500;
const KEEP_BRIEFINGS: i64 = 50;

#[derive(Clone, Debug)]
pub struct BriefingSettings {
    pub enabled: bool,
    pub time_hhmm: String,
    pub timezone: String,
    pub bot_id: String,
    pub last_run_day: String,
}

#[derive(Clone, Debug)]
pub struct BriefingSegment {
    pub label: String,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct BriefingRecord {
    pub id: String,
    pub bot_id: String,
    pub script: String,
    pub segments: Vec<BriefingSegment>,
    pub created_at: i64,
}

#[derive(Deserialize)]
struct AudioQuery {
    segment: Option<usize>,
}

impl Feature for F {
    fn name(&self) -> &'static str { "briefing" }
    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS briefing_settings (
              id INTEGER PRIMARY KEY CHECK (id = 1),
              enabled INTEGER NOT NULL DEFAULT 0,
              time_hhmm TEXT NOT NULL DEFAULT '08:00',
              timezone TEXT NOT NULL DEFAULT 'America/Mexico_City',
              bot_id TEXT NOT NULL DEFAULT '',
              last_run_day TEXT NOT NULL DEFAULT '',
              updated_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS briefings (
              id TEXT PRIMARY KEY,
              bot_id TEXT NOT NULL,
              script TEXT NOT NULL,
              summary_json TEXT NOT NULL DEFAULT '[]',
              created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_briefings_created ON briefings (created_at DESC);",
        ).unwrap();
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/briefing", get(get_state))
            .route("/briefing/settings", put(put_settings))
            .route("/briefing/generate", post(generate_now))
            .route("/briefing/{id}/audio", get(briefing_audio))
            .route("/briefing/dispatch", post(dispatch_followup))
            .layer(from_fn(super::code_env::same_site_only))
    }
    fn on_start(&self, app: &Arc<App>) {
        let weak = Arc::downgrade(app);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let Some(app) = weak.upgrade() else { break };
                maybe_run_scheduled_live(&app).await;
            }
        });
    }
}

pub fn load_settings(app: &App) -> BriefingSettings {
    let default_bot = app.db.bots().into_iter().find(|b| b.primary).or_else(|| app.db.bots().into_iter().next()).map(|b| b.id).unwrap_or_default();
    let row = app.db.with(|c| {
        c.query_row("SELECT enabled, time_hhmm, timezone, bot_id, last_run_day FROM briefing_settings WHERE id = 1", [], |r| {
            Ok(BriefingSettings {
                enabled: r.get::<_, i64>(0)? != 0, time_hhmm: r.get(1)?, timezone: r.get(2)?, bot_id: r.get(3)?, last_run_day: r.get(4)?,
            })
        }).optional().ok().flatten()
    });
    match row {
        Some(mut s) => { if s.bot_id.is_empty() || app.db.bot(&s.bot_id).is_none() { s.bot_id = default_bot; } s }
        None => BriefingSettings { enabled: false, time_hhmm: "08:00".into(), timezone: "America/Mexico_City".into(), bot_id: default_bot, last_run_day: String::new() },
    }
}

fn valid_hhmm(s: &str) -> bool {
    let Some((hh, mm)) = s.trim().split_once(':') else { return false };
    if hh.len() != 2 || mm.len() != 2 || !hh.bytes().chain(mm.bytes()).all(|b| b.is_ascii_digit()) {
        return false;
    }
    let (Ok(h), Ok(m)) = (hh.parse::<u32>(), mm.parse::<u32>()) else { return false };
    h < 24 && m < 60
}

fn local_day_and_hhmm(tz_name: &str) -> (String, String) {
    let tz: Tz = tz_name.parse().unwrap_or(chrono_tz::UTC);
    let dt = Utc::now().with_timezone(&tz);
    (dt.format("%Y-%m-%d").to_string(), dt.format("%H:%M").to_string())
}

fn stamp_scheduled(app: &App, cfg: &BriefingSettings, today: &str) {
    app.db.with(|c| {
        c.execute(
            "INSERT INTO briefing_settings (id, enabled, time_hhmm, timezone, bot_id, last_run_day, updated_at) VALUES (1, 1, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET last_run_day = excluded.last_run_day, updated_at = excluded.updated_at",
            params![cfg.time_hhmm, cfg.timezone, cfg.bot_id, today, now()],
        ).ok();
    });
}

pub fn maybe_run_scheduled(app: &App) -> Option<BriefingRecord> {
    let cfg = load_settings(app);
    if !cfg.enabled || cfg.bot_id.is_empty() { return None; }
    let (today, hhmm) = local_day_and_hhmm(&cfg.timezone);
    if cfg.last_run_day == today || hhmm < cfg.time_hhmm { return None; }
    let rec = generate_and_store(app, Some(&cfg.bot_id))?;
    stamp_scheduled(app, &cfg, &today);
    Some(rec)
}

pub async fn maybe_run_scheduled_live(app: &App) -> Option<BriefingRecord> {
    let cfg = load_settings(app);
    if !cfg.enabled || cfg.bot_id.is_empty() { return None; }
    let (today, hhmm) = local_day_and_hhmm(&cfg.timezone);
    if cfg.last_run_day == today || hhmm < cfg.time_hhmm { return None; }
    let rec = generate_and_store_live(app, Some(&cfg.bot_id)).await?;
    stamp_scheduled(app, &cfg, &today);
    Some(rec)
}

pub fn is_spanish(app: &App) -> bool {
    settings::get(app, "ui_lang").is_some_and(|l| l.to_ascii_lowercase().starts_with("es"))
}

pub fn build_segments(app: &App) -> Vec<BriefingSegment> {
    build_segments_with(app, &[], &[])
}

pub fn build_segments_with(app: &App, cal_events: &[String], inbox_items: &[String]) -> Vec<BriefingSegment> {
    let es = is_spanish(app);
    let bdata = waiting::briefing_data(app);
    let cutoff = now() - 18 * 3600 * 1000;
    let (acts, rt_enabled) = app.db.with(|c| {
        let act_t: Vec<String> = c
            .prepare("SELECT text FROM activity WHERE at >= ? AND kind != 'briefing' ORDER BY at DESC LIMIT 4")
            .ok()
            .and_then(|mut s| s.query_map([cutoff], |r| r.get(0)).ok().map(|m| m.flatten().collect()))
            .unwrap_or_default();
        let rt_n: i64 = c.query_row("SELECT COUNT(*) FROM routines WHERE enabled = 1", [], |r| r.get(0)).unwrap_or(0);
        (act_t, rt_n)
    });
    let approvals: Vec<String> = bdata["open"].as_array().into_iter().flatten()
        .filter(|x| matches!(x["kind"].as_str(), Some("approval" | "handoff" | "login")))
        .filter_map(|x| x["title"].as_str().map(str::to_string)).take(3).collect();
    let mut flagged: Vec<String> = bdata["others"].as_array().into_iter().flatten()
        .chain(bdata["open"].as_array().into_iter().flatten().filter(|x| matches!(x["kind"].as_str(), Some("alert" | "decision" | "draft" | "others"))))
        .filter_map(|x| x["title"].as_str().map(str::to_string)).take(3).collect();
    for mail in inbox_items.iter().take(2) {
        if !flagged.contains(mail) { flagged.push(mail.clone()); }
    }
    let ran_n = bdata["routines"]["ran"].as_array().map_or(0, |a| a.len());
    let fail_n = bdata["routines"]["failed"].as_array().map_or(0, |a| a.len());
    let has_plug = |k: &str| app.plugins.view()["plugins"].as_array().is_some_and(|a| a.iter().any(|p| p["id"].as_str().is_some_and(|i| i.contains(k)) && p["connected"] == json!(true)));
    let cal_conn = has_plug("calendar") || has_plug("outlook");
    let mail_conn = has_plug("gmail") || has_plug("mail") || has_plug("outlook");
    if es {
        let overnight = if acts.is_empty() { "Sin novedades recientes de Bots en las últimas 18 horas.".into() } else { format!("Avances recientes: {}.", acts.join("; ")) };
        let cal_note = if !cal_events.is_empty() { format!("Agenda próxima: {}.", cal_events.join("; ")) } else if cal_conn { "Calendario conectado.".into() } else { "Calendario aún sin conectar.".into() };
        let rt_note = if ran_n + fail_n > 0 { format!("{rt_enabled} rutinas activas ({ran_n} exitosas, {fail_n} fallidas).") } else { format!("{rt_enabled} rutinas activas.") };
        let mail_note = if mail_conn && flagged.is_empty() { " Correo conectado." } else { "" };
        vec![
            BriefingSegment { label: "Resumen".into(), text: "Buenos días. Aquí tienes tu resumen ejecutivo de hoy.".into() },
            BriefingSegment { label: "Aprobaciones".into(), text: if approvals.is_empty() { "No tienes tarjetas pendientes de aprobación.".into() } else { format!("Tienes {} aprobaciones esperando en Hoy: {}.", approvals.len(), approvals.join("; ")) } },
            BriefingSegment { label: "Seguimiento".into(), text: if flagged.is_empty() { format!("Sin alertas ni pendientes externos urgentes.{mail_note}") } else { format!("Pendientes y alertas activas: {}.", flagged.join("; ")) } },
            BriefingSegment { label: "Trabajo nocturno".into(), text: format!("{overnight} {cal_note} {rt_note}") },
            BriefingSegment { label: "Siguiente paso".into(), text: "¿Quieres abrir algún pendiente o darme una instrucción?".into() },
        ]
    } else {
        let overnight = if acts.is_empty() { "No automated Bot work logged over the last 18 hours.".into() } else { format!("Recent Bot activity: {}.", acts.join("; ")) };
        let cal_note = if !cal_events.is_empty() { format!("Upcoming calendar: {}.", cal_events.join("; ")) } else if cal_conn { "Calendar connected.".into() } else { "Calendar not connected yet.".into() };
        let rt_note = if ran_n + fail_n > 0 { format!("{rt_enabled} active routines ({ran_n} ran, {fail_n} failed).") } else { format!("{rt_enabled} active routines enabled.") };
        let mail_note = if mail_conn && flagged.is_empty() { " Mail connected." } else { "" };
        vec![
            BriefingSegment { label: "Headline".into(), text: "Good morning. Here is your executive briefing for today.".into() },
            BriefingSegment { label: "Approvals".into(), text: if approvals.is_empty() { "You have zero pending approval cards in Today.".into() } else { format!("You have {} approval items waiting for your tap: {}.", approvals.len(), approvals.join("; ")) } },
            BriefingSegment { label: "Alerts & inbox".into(), text: if flagged.is_empty() { format!("No urgent alerts or flagged items waiting.{mail_note}") } else { format!("Flagged items and follow-ups: {}.", flagged.join("; ")) } },
            BriefingSegment { label: "Overnight & schedule".into(), text: format!("{overnight} {cal_note} {rt_note}") },
            BriefingSegment { label: "Q&A".into(), text: "Interrupt anytime with a question, or tap any card on Today to approve.".into() },
        ]
    }
}

fn row_to_record(r: &Row<'_>) -> rusqlite::Result<BriefingRecord> {
    let arr: Vec<Value> = serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or_default();
    let segments = arr.into_iter().map(|x| BriefingSegment { label: x["label"].as_str().unwrap_or("").into(), text: x["text"].as_str().unwrap_or("").into() }).collect();
    Ok(BriefingRecord { id: r.get(0)?, bot_id: r.get(1)?, script: r.get(2)?, segments, created_at: r.get(4)? })
}

fn generate_and_store_with(app: &App, want_bot: Option<&str>, cal: &[String], mail: &[String]) -> Option<BriefingRecord> {
    let cfg = load_settings(app);
    let bot_id = want_bot.map(str::trim).filter(|s| !s.is_empty() && app.db.bot(s).is_some()).map(str::to_string).unwrap_or(cfg.bot_id);
    if bot_id.is_empty() { return None; }
    let segments = build_segments_with(app, cal, mail);
    let script = segments.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
    let summary_json = serde_json::to_string(&segments.iter().map(|s| json!({ "label": s.label, "text": s.text })).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into());
    let id = format!("brf_{}_{}", crate::short_id(), crate::short_id());
    let t = now();
    let ok = app.db.with(|c| {
        let res = c.execute("INSERT INTO briefings (id, bot_id, script, summary_json, created_at) VALUES (?, ?, ?, ?, ?)", params![id, bot_id, script, summary_json, t]).is_ok();
        if res {
            c.execute("DELETE FROM briefings WHERE id NOT IN (SELECT id FROM briefings ORDER BY created_at DESC LIMIT ?)", [KEEP_BRIEFINGS]).ok();
        }
        res
    });
    if !ok { return None; }
    activity::log(app, Some(&bot_id), "briefing", "Morning executive briefing prepared.", None, None);
    app.send(json!({ "type": "briefing", "id": id, "botId": bot_id }));
    Some(BriefingRecord { id, bot_id, script, segments, created_at: t })
}

pub fn generate_and_store(app: &App, want_bot: Option<&str>) -> Option<BriefingRecord> {
    generate_and_store_with(app, want_bot, &[], &[])
}

pub async fn generate_and_store_live(app: &App, want_bot: Option<&str>) -> Option<BriefingRecord> {
    let (cal, mail) = live::fetch_connected_calendar_mail(app).await;
    generate_and_store_with(app, want_bot, &cal, &mail)
}

fn find_fresh_briefing(app: &App, want_bot: Option<&str>) -> Option<BriefingRecord> {
    let cutoff = now() - 6 * 3600 * 1000;
    let want_es = is_spanish(app);
    app.db.with(|c| {
        c.query_row("SELECT id, bot_id, script, summary_json, created_at FROM briefings WHERE created_at >= ? ORDER BY created_at DESC LIMIT 1", [cutoff], row_to_record)
            .optional().ok().flatten()
    }).filter(|b| {
        want_bot.is_none_or(|id| b.bot_id == id.trim())
            && super::voice_v2::gcp::detect_lang(&b.script, None).starts_with("es") == want_es
    })
}

pub fn latest_or_generate(app: &App, want_bot: Option<&str>) -> Option<BriefingRecord> {
    find_fresh_briefing(app, want_bot).or_else(|| generate_and_store(app, want_bot))
}

pub async fn latest_or_generate_live(app: &App, want_bot: Option<&str>) -> Option<BriefingRecord> {
    if let Some(b) = find_fresh_briefing(app, want_bot) { return Some(b); }
    generate_and_store_live(app, want_bot).await
}

fn briefing_view(b: &BriefingRecord) -> Value {
    json!({
        "id": b.id, "botId": b.bot_id, "script": b.script, "createdAt": b.created_at,
        "segments": b.segments.iter().map(|s| json!({ "label": s.label, "text": s.text })).collect::<Vec<_>>(),
    })
}

async fn get_state(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let s = load_settings(&app);
    let latest = app.db.with(|c| {
        c.query_row("SELECT id, bot_id, script, summary_json, created_at FROM briefings ORDER BY created_at DESC LIMIT 1", [], row_to_record)
            .optional().ok().flatten()
    });
    Ok(Json(json!({
        "settings": { "enabled": s.enabled, "timeHhmm": s.time_hhmm, "timezone": s.timezone, "botId": s.bot_id },
        "latest": latest.as_ref().map(briefing_view),
    })))
}

async fn put_settings(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let cur = load_settings(&app);
    let enabled = v["enabled"].as_bool().unwrap_or(cur.enabled);
    let hhmm = v["timeHhmm"].as_str().map(str::trim).unwrap_or(&cur.time_hhmm).to_string();
    if !valid_hhmm(&hhmm) { return Err(bad("Use a 24-hour time like 08:00.")); }
    let tz = v["timezone"].as_str().map(str::trim).unwrap_or(&cur.timezone).to_string();
    if tz.parse::<Tz>().is_err() { return Err(bad("Unknown timezone.")); }
    let bot_id = v["botId"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cur.bot_id).to_string();
    if !bot_id.is_empty() && app.db.bot(&bot_id).is_none() { return Err(not_found("Bot")); }
    app.db.with(|c| {
        c.execute(
            "INSERT INTO briefing_settings (id, enabled, time_hhmm, timezone, bot_id, last_run_day, updated_at) VALUES (1, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET enabled = excluded.enabled, time_hhmm = excluded.time_hhmm, timezone = excluded.timezone, bot_id = excluded.bot_id, updated_at = excluded.updated_at",
            params![enabled, hhmm, tz, bot_id, cur.last_run_day, now()],
        )
    }).map_err(|_| bad("Could not save briefing settings."))?;
    Ok(Json(json!({ "ok": true, "settings": { "enabled": enabled, "timeHhmm": hhmm, "timezone": tz, "botId": bot_id } })))
}

async fn generate_now(State(app): State<AppState>, Extension(caller): Extension<Caller>, v: Option<Json<Value>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let want = v.as_ref().and_then(|j| j["botId"].as_str());
    let rec = generate_and_store_live(&app, want).await.ok_or_else(|| bad("Create a Bot first."))?;
    Ok(Json(json!({ "ok": true, "briefing": briefing_view(&rec) })))
}

async fn briefing_audio(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Query(q): Query<AudioQuery>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    super::voice_v2::check_cap(&app)?;
    let rec = app.db.with(|c| c.query_row("SELECT id, bot_id, script, summary_json, created_at FROM briefings WHERE id = ?", [&id], row_to_record).optional().ok().flatten())
        .ok_or_else(|| not_found("Briefing"))?;
    let range = match q.segment {
        Some(idx) if idx < rec.segments.len() => idx..idx + 1,
        Some(_) => return Err(not_found("Briefing")),
        None => 0..rec.segments.len(),
    };
    let backend = super::voice_v2::gcp::SpeechBackend::from_env().map_err(bad)?;
    let prefs = super::voice::prefs(&app);
    let voice = super::voice::bot_voice(&app, &rec.bot_id);
    let hint = if is_spanish(&app) || super::voice_v2::gcp::detect_lang(&rec.script, None).starts_with("es") { Some("es-US") } else { Some("en-US") };
    let mut chunks = Vec::with_capacity(range.len());
    let mut total_chars = 0usize;
    for seg in &rec.segments[range] {
        let clipped: String = seg.text.chars().take(MAX_SEG_CHARS).collect();
        total_chars += clipped.chars().count();
        let lang = super::voice_v2::gcp::detect_lang(&clipped, hint);
        let pcm = backend.synthesize(&clipped, &voice, prefs.speed, lang).await.map_err(bad)?;
        chunks.push(json!({ "label": seg.label, "text": clipped, "audio": STANDARD.encode(&pcm) }));
    }
    let est_secs = ((total_chars as f64 / 15.0).ceil() as i64).max(1);
    super::voice_v2::record_synth_usage(&app, &rec.bot_id, "briefing-tts", est_secs, total_chars);
    Ok(Json(json!({ "ok": true, "id": rec.id, "botId": rec.bot_id, "voice": voice, "sampleRate": 24000, "total": rec.segments.len(), "chunks": chunks })))
}

async fn dispatch_followup(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let text = v["text"].as_str().unwrap_or("").trim();
    if text.is_empty() { return Err(bad("Text is required.")); }
    let cfg = load_settings(&app);
    let bot_id = v["botId"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(&cfg.bot_id);
    if app.db.bot(bot_id).is_none() { return Err(not_found("Bot")); }
    let has_card = super::voice_v2::open_approval_card(&app, bot_id).is_some();
    if super::voice_v2::state::is_approval_attempt(text, has_card) {
        return Err(bad("Approvals only work on the card in chat. Please tap Approve or Deny on screen."));
    }
    let msg = app.user_message_typed(bot_id, text, None, true, false).map_err(|(_, e)| bad(&e))?;
    Ok(Json(json!({ "ok": true, "botId": bot_id, "messageId": msg.id })))
}

#[cfg(test)]
#[path = "briefing_tests.rs"]
mod tests;
