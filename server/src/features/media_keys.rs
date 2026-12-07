//! Extra keys for voice, music and media (ElevenLabs, Fish Audio, Lyria, Higgsfield, Seedance).
//! Spec 2.4. The tools themselves are the built-in app `media` (`builtin/media.rs`); this module is the
//! user's side of it: save and remove a key, the day's spend and an optional daily limit.
//!
//! Every route here is for the user only (a Bot's token is refused) and Pro only for saving a key. A key is
//! written once, encrypted (`Plugins::set_service_key`), and is never sent back: the page only learns
//! "a key is saved". Saving the first key adds the `media` app with nobody switched on: the user turns it
//! on for a Bot in Apps.

use super::{user_only, AppState, Caller, Feature};
use crate::builtin::media::{self, PRO_MEDIA};
use crate::builtin::media_prices;
use crate::plugins::Level;
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path, State};
use axum::{routing, Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

pub struct F;

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;

const CAP_KEY: &str = "media_daily_cap_usd";

impl Feature for F {
    fn name(&self) -> &'static str {
        "media_keys"
    }
    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS media_spend (
               day TEXT NOT NULL,
               service TEXT NOT NULL,
               micro INTEGER NOT NULL DEFAULT 0,
               n INTEGER NOT NULL DEFAULT 0,
               PRIMARY KEY (day, service)
             );
             CREATE TABLE IF NOT EXISTS media_jobs (
               id TEXT PRIMARY KEY,
               bot_id TEXT NOT NULL,
               service TEXT NOT NULL,
               kind TEXT NOT NULL,
               remote_id TEXT NOT NULL,
               micro INTEGER NOT NULL DEFAULT 0,
               file TEXT,
               at INTEGER NOT NULL
             );",
        )
        .unwrap();
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/media", routing::get(overview))
            .route("/media/cap", routing::put(set_cap))
            .route("/media/{service}/key", routing::post(save_key).delete(remove_key))
            .route("/media/{service}/check", routing::post(check_key))
    }
}

// ---- The day's spend and the daily limit (used by the tools too) ----

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// Adds to today's count for a service. A negative amount takes back a charge that did not happen
/// (a video that failed); the count never goes below zero.
pub fn add_spend(app: &App, service: &str, usd: f64) {
    let micro = (usd * 1_000_000.0).round() as i64;
    app.db.with(|c| {
        let _ = c.execute(
            "INSERT INTO media_spend (day, service, micro, n) VALUES (?1, ?2, MAX(?3, 0), ?4)
             ON CONFLICT(day, service) DO UPDATE SET micro = MAX(micro + ?3, 0), n = n + ?4",
            params![today(), service, micro, if micro > 0 { 1 } else { 0 }],
        );
    });
}

pub fn spent_today(app: &App) -> f64 {
    let micro: i64 = app.db.with(|c| c.query_row("SELECT coalesce(sum(micro), 0) FROM media_spend WHERE day = ?", [today()], |r| r.get(0)).unwrap_or(0));
    micro as f64 / 1_000_000.0
}

/// Today's spend per service, in dollars.
pub fn spent_today_by_service(app: &App) -> Vec<(String, f64)> {
    app.db.with(|c| {
        let Ok(mut st) = c.prepare("SELECT service, micro FROM media_spend WHERE day = ?") else { return vec![] };
        st.query_map([today()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as f64 / 1_000_000.0))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    })
}

/// The daily limit in dollars, or None when there is none.
pub fn daily_cap(app: &App) -> Option<f64> {
    super::all_limits::amount_of(app, "media", "day")
}

#[allow(dead_code)]
fn legacy_daily_cap(app: &App) -> Option<f64> {
    super::settings::get(app, CAP_KEY).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0)
}

// ---- Jobs (a video takes a while: submit now, check later) ----

pub struct Job {
    pub id: String,
    pub bot_id: String,
    pub service: String,
    pub kind: String,
    pub remote_id: String,
    pub usd: f64,
    pub file: Option<String>,
}

pub fn job_new(app: &App, j: &Job) {
    app.db.with(|c| {
        let _ = c.execute(
            "INSERT INTO media_jobs (id, bot_id, service, kind, remote_id, micro, file, at) VALUES (?, ?, ?, ?, ?, ?, NULL, ?)",
            params![j.id, j.bot_id, j.service, j.kind, j.remote_id, (j.usd * 1_000_000.0).round() as i64, crate::db::now()],
        );
    });
}

pub fn job_get(app: &App, id: &str) -> Option<Job> {
    app.db.with(|c| {
        c.query_row("SELECT id, bot_id, service, kind, remote_id, micro, file FROM media_jobs WHERE id = ?", [id], |r| {
            Ok(Job { id: r.get(0)?, bot_id: r.get(1)?, service: r.get(2)?, kind: r.get(3)?, remote_id: r.get(4)?, usd: r.get::<_, i64>(5)? as f64 / 1_000_000.0, file: r.get(6)? })
        })
        .optional()
        .ok()
        .flatten()
    })
}

pub fn job_set_file(app: &App, id: &str, file: &str) {
    app.db.with(|c| {
        let _ = c.execute("UPDATE media_jobs SET file = ? WHERE id = ?", params![file, id]);
    });
}

// ---- Routes (user only) ----

fn view(app: &App) -> Value {
    let services: Vec<Value> = media::services()
        .iter()
        .map(|s| json!({ "id": s.id, "name": s.name, "makes": s.makes, "keyHelp": s.key_help, "hasKey": media::has_key(&app.plugins, s.id), "checkable": matches!(s.id, "elevenlabs" | "lyria"), "tried": media_prices::is_tried(s.id) }))
        .collect();
    let p = app.plugins.get("media");
    json!({
        "pro": app.plugins.is_pro(),
        "proNote": PRO_MEDIA,
        "proCode": "pro_media",
        "services": services,
        "todayUsd": (spent_today(app) * 100.0).round() / 100.0,
        // True when any part of today's total is an estimate: the page says "about".
        "estimate": media::today_is_estimate(app),
        "capUsd": daily_cap(app),
        "pricesWritten": media_prices::WRITTEN,
        "added": p.is_some(),
        // How many Bots may use it (the app starts with nobody).
        "bots": p.map(|p| p.access.iter().filter(|(_, l)| **l != Level::None).count()).unwrap_or(0),
    })
}

/// `GET /api/media`: which services have a key (never the key), today's spend, the limit. User only.
async fn overview(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    Ok(Json(view(&app)))
}

fn need_service(service: &str) -> Result<(), ApiError> {
    if media::is_service(service) { Ok(()) } else { Err(crate::not_found("Service")) }
}

/// Adds the `media` app the first time a key is saved, with nobody switched on.
fn ensure_app(app: &App) {
    if app.plugins.get("media").is_some() {
        return;
    }
    if app.plugins.add(&json!({ "catalog": "media" })).is_ok() {
        let _ = app.plugins.set_access("media", [("*".to_string(), Level::None)].into());
        app.send(json!({ "type": "plugins" }));
    }
}

/// `POST /api/media/{service}/key { key }`: saves the key, encrypted. Pro only. User only.
async fn save_key(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(service): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    need_service(&service)?;
    if !app.plugins.is_pro() {
        return Err(crate::coded(axum::http::StatusCode::FORBIDDEN, "pro_media", PRO_MEDIA));
    }
    let key = v["key"].as_str().unwrap_or("").trim();
    if service == "higgsfield" && !key.contains(':') {
        return Err(bad("Write the Higgsfield key as ID:SECRET (the key ID, a colon, then the secret)"));
    }
    app.plugins.set_service_key(&service, key).map_err(bad)?;
    ensure_app(&app);
    app.send(json!({ "type": "plugins" }));
    Ok(Json(view(&app)))
}

/// `DELETE /api/media/{service}/key`: removes the key. User only. (Allowed on Free too.)
async fn remove_key(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(service): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    need_service(&service)?;
    app.plugins.clear_service_key(&service).map_err(bad)?;
    app.send(json!({ "type": "plugins" }));
    Ok(Json(view(&app)))
}

/// `POST /api/media/{service}/check`: asks the service if the saved key is accepted, with a request that costs
/// nothing. Only some services have one. User only.
async fn check_key(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(service): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    need_service(&service)?;
    if !app.plugins.has_service_key(&service) {
        return Err(bad("Save the key first"));
    }
    let msg = |ok: Option<bool>, text: &str| Json(json!({ "ok": ok, "message": text }));
    Ok(match media::check_key(&app, &service).await {
        Ok(Some(true)) => msg(Some(true), "The key works."),
        Ok(Some(false)) => msg(Some(false), "The service did not accept this key."),
        Ok(None) => msg(None, "This service has no free check. The first thing a Bot makes will show if the key works."),
        Err(e) => msg(None, &media::scrub(&app, &e)),
    })
}

/// `PUT /api/media/cap { usd }`: the daily limit in dollars, or null for none. User only.
async fn set_cap(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let cap = match &v["usd"] {
        Value::Null => None,
        Value::String(s) if s.trim().is_empty() => None,
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().replace(',', ".").parse::<f64>().ok(),
        _ => None,
    };
    let value = match cap {
        None if v["usd"].is_null() || v["usd"].as_str().is_some_and(|s| s.trim().is_empty()) => String::new(),
        Some(c) if c.is_finite() && c > 0.0 && c <= 100_000.0 => format!("{c:.2}"),
        _ => return Err(bad("Write the limit as a number of dollars, like 5 or 20")),
    };
    super::settings::set(&app, CAP_KEY, &value);
    super::all_limits::put_row(&app, "media", "day", value.parse::<f64>().ok()); // one number: the Limits page row
    Ok(Json(view(&app)))
}
