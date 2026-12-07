//! Free and Pro in the app (spec 2.11, ADR 0010): the Plan page's data, the license key, the sleeping Bots,
//! and the daily question to the license server. The decision itself lives in `crate::license`.
//!
//! Free: exactly one Bot is awake (the owner chooses which). A message to any other Bot is saved and waits;
//! nothing is deleted and nothing fails. When the team wakes (a key, the owner's choice of a new awake Bot, or
//! the trial) the waiting messages run, in order. Which feature needs Pro comes from `license::FEATURES`.
//!
//! Who may call: everything that changes anything is the owner only (`user_only`); a Bot's token may only read
//! `GET /api/license`, which holds no secret (the key is never returned, only its last four characters).

use super::{user_only, AppState, Caller, Feature};
use crate::db::{now, Message};
use crate::license::{self as lic};
use crate::runner::App;
use crate::ApiError;
use axum::extract::State;
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::sync::Arc;

pub struct F;

const AWAKE_KEY: &str = "license_awake_bot";
pub const PRICES: (u32, u32, u32) = (12, 129, 99);

impl Feature for F {
    fn name(&self) -> &'static str {
        "membership"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch("CREATE TABLE IF NOT EXISTS license_waiting (message_id INTEGER PRIMARY KEY, bot_id TEXT NOT NULL, at INTEGER NOT NULL);").unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/license", get(status_api))
            .route("/license/key", post(key_api).delete(remove_key_api))
            .route("/license/awake", put(awake_api))
            .route("/license/move", post(move_api))
            .route("/license/invite", post(invite_api))
            .route("/license/redeem", post(redeem_api))
    }

    fn on_start(&self, app: &Arc<App>) {
        let weak = Arc::downgrade(app);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(45)).await;
            loop {
                let Some(app) = weak.upgrade() else { return };
                tick(&app).await;
                drop(app);
                tokio::time::sleep(std::time::Duration::from_secs(600)).await;
            }
        });
    }

    /// On Free, a message to a sleeping Bot waits (saved, never lost) and says so once.
    fn veto_run(&self, app: &App, msg: &Message) -> bool {
        if !asleep(app, &msg.bot_id) {
            return false;
        }
        app.db.set_status(msg.id, "paused");
        let first = app.db.with(|c| {
            let n: i64 = c.query_row("SELECT COUNT(*) FROM license_waiting WHERE bot_id = ?", [&msg.bot_id], |r| r.get(0)).unwrap_or(0);
            c.execute("INSERT OR IGNORE INTO license_waiting (message_id, bot_id, at) VALUES (?, ?, ?)", params![msg.id, msg.bot_id, now()]).ok();
            n == 0
        });
        if first {
            app.say_stopped(&msg.bot_id, "I'm asleep on the free version. Your message is saved, and I'll answer when the team wakes.");
        }
        true
    }
}

// ---- the plain questions other modules ask ----

pub fn status(app: &App) -> lic::Status {
    lic::status(&app.cfg.data_dir, now())
}

pub fn is_pro(app: &App) -> bool {
    status(app).pro
}

/// Ok on Pro; the 402 "part of Pro" refusal on Free. The one call every Pro gate makes.
pub fn require(app: &App, feature: &str) -> Result<(), ApiError> {
    lic::require(&app.cfg.data_dir, feature)
}

/// The Bot that stays awake on Free: the owner's choice if it still exists, else the main Bot.
pub fn awake_bot(app: &App) -> Option<String> {
    let bots = app.db.bots();
    let chosen: Option<String> = app.db.with(|c| c.query_row("SELECT value FROM settings WHERE key = ?", [AWAKE_KEY], |r| r.get(0)).ok());
    chosen.filter(|id| bots.iter().any(|b| &b.id == id)).or_else(|| bots.iter().find(|b| b.primary).or(bots.first()).map(|b| b.id.clone()))
}

/// True when this Bot is asleep: Free, and not the awake Bot.
pub fn asleep(app: &App, bot_id: &str) -> bool {
    !is_pro(app) && awake_bot(app).as_deref() != Some(bot_id)
}

fn set_awake(app: &App, bot_id: &str) {
    app.db.with(|c| c.execute("INSERT OR REPLACE INTO settings (key, value, updated_at) VALUES (?, ?, ?)", params![AWAKE_KEY, bot_id, now()]).ok());
}

/// Starts, in order, the messages that waited for Bots that are awake now.
pub fn release(app: &Arc<App>) {
    let rows: Vec<(i64, String)> = app.db.with(|c| {
        c.prepare("SELECT message_id, bot_id FROM license_waiting ORDER BY message_id")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()))
            .unwrap_or_default()
    });
    for (mid, bot_id) in rows {
        if asleep(app, &bot_id) {
            continue;
        }
        app.db.with(|c| c.execute("DELETE FROM license_waiting WHERE message_id = ?", [mid]).ok());
        if let Some(m) = app.db.message(mid).filter(|m| m.status.as_deref() == Some("paused")) {
            app.db.set_status(mid, "queued");
            app.enqueue(m);
        }
    }
}

fn changed(app: &Arc<App>) {
    release(app);
    app.send(json!({ "type": "license" }));
}

/// Every ten minutes: move the clock mark, wake what can wake, and ask the license server when it is due.
pub async fn tick(app: &Arc<App>) {
    let dir = app.cfg.data_dir.clone();
    lic::touch(&dir, now());
    // The owner rule is re-derived from the oldest Bot every ten minutes, so a lost install.json heals itself.
    lic::note_oldest_bot(&dir, now(), app.db.bots().iter().map(|b| b.created_at).min());
    release(app);
    let Some(key) = lic::read_key(&dir) else { return };
    let Some(i) = Some(lic::install(&dir)) else { return };
    let wait = if i.last_error.is_some() { 3_600_000 } else { lic::DAY };
    if i.last_check_at <= now() && now() - i.last_check_at < wait {
        return;
    }
    check_now(app, &key).await.ok();
}

/// Asks the license server now. Network trouble keeps the current pass (it simply expires if this goes on).
async fn check_now(app: &Arc<App>, key: &str) -> Result<String, String> {
    let dir = app.cfg.data_dir.clone();
    let i = lic::install(&dir);
    let reply = lic::ask_checkpoint(&lic::checkpoint_url(), key, &i.install_id, i.invited_by.as_deref()).await;
    let out = match reply {
        Ok(r) => lic::apply_reply(&dir, now(), r),
        Err(e) => {
            lic::update_install(&dir, now(), |i| {
                i.last_check_at = now();
                i.last_error = Some(e.clone());
            });
            Err(e)
        }
    };
    changed(app);
    out
}

// ---- routes ----

fn view(app: &App, caller: Caller) -> Value {
    let dir = &app.cfg.data_dir;
    let now_ms = now();
    let s = lic::status(dir, now_ms);
    let sw = lic::switches(dir);
    let i = lic::install(dir);
    let key = lic::read_key(dir);
    let awake = awake_bot(app);
    let asleep_ids: Vec<String> = if s.pro { vec![] } else { app.db.bots().into_iter().filter(|b| Some(&b.id) != awake.as_ref()).map(|b| b.id).collect() };
    json!({
        "pro": s.pro, "why": s.why, "plan": s.plan,
        "trialEndsAt": s.trial_ends_at, "trialDaysLeft": s.trial_days_left, "passExpiresAt": s.pass_expires_at, "clockBehind": s.clock_behind,
        "hasKey": key.is_some(), "keyLast4": key.as_ref().map(|k| k.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<String>()),
        "installId": i.install_id.chars().take(8).collect::<String>(),
        "awakeBot": awake, "asleep": asleep_ids,
        "features": lic::features_json(),
        "prices": { "monthly": PRICES.0, "yearly": PRICES.1, "founding": PRICES.2, "currency": "USD" },
        "switches": { "founding": sw.founding, "invites": sw.invites, "foundingCounter": sw.founding_counter },
        "foundingLeft": if sw.founding_counter { i.founding_left } else { None },
        "checkout": sw.checkout,
        "keySetUp": lic::pubkey_set(),
        "lastCheck": { "at": i.last_check_at, "ok": i.last_check_ok, "error": i.last_error },
        "inviteCode": if sw.invites && caller == Caller::User { i.invite_code } else { None },
        "bonusUntil": if i.bonus_until > now_ms { Some(i.bonus_until) } else { None },
        "rewardsThisYear": i.rewards.iter().filter(|t| now_ms - **t < 365 * lic::DAY).count(),
    })
}

/// GET /api/license: the owner and Bots may read it. It holds no secret.
async fn status_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Json<Value> {
    Json(view(&app, caller))
}

/// POST /api/license/key `{ key }`: the owner only. Saves the key and asks the license server at once.
async fn key_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let key = v["key"].as_str().unwrap_or("").trim().to_string();
    if !lic::valid_key_shape(&key) {
        return Err(crate::bad("That does not look like a license key. Copy it from your email."));
    }
    let dir = app.cfg.data_dir.clone();
    let old = lic::read_key(&dir);
    let i = lic::install(&dir);
    // Ask first and keep the old key (and its pass) until the new one is proven.
    let note = match lic::ask_checkpoint(&lic::checkpoint_url(), &key, &i.install_id, i.invited_by.as_deref()).await {
        Err(e) if e.starts_with("Could not reach") => {
            if old.is_some() {
                return Err(crate::bad("I could not reach the license server. Your current key is still in place. Try again in a minute."));
            }
            lic::save_key(&dir, &key).map_err(|_| crate::bad("The key could not be saved on this server."))?;
            "Saved. I could not reach the license server, so I will try again soon.".to_string()
        }
        Err(e) => return Err(crate::bad(e)),
        Ok(r) if r.status != "paid" => return Err(crate::bad("That key is not an active membership.")),
        Ok(r) => {
            lic::save_key(&dir, &key).map_err(|_| crate::bad("The key could not be saved on this server."))?;
            match lic::apply_reply(&dir, now(), r) {
                Ok(m) => m,
                Err(e) => {
                    match old {
                        Some(o) => lic::save_key(&dir, &o).ok(),
                        None => {
                            lic::remove_key(&dir);
                            Some(())
                        }
                    };
                    return Err(crate::bad(e));
                }
            }
        }
    };
    changed(&app);
    let mut out = view(&app, caller);
    out["note"] = json!(note);
    Ok(Json(out))
}

/// DELETE /api/license/key: the owner only. Back to the trial or Free; nothing is deleted.
async fn remove_key_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    lic::remove_key(&app.cfg.data_dir);
    changed(&app);
    Ok(Json(view(&app, caller)))
}

/// PUT /api/license/awake `{ botId }`: the owner only. Which Bot stays awake on Free.
async fn awake_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let id = v["botId"].as_str().unwrap_or("");
    app.db.bot(id).ok_or_else(|| crate::bad("No such Bot"))?;
    set_awake(&app, id);
    changed(&app);
    Ok(Json(view(&app, caller)))
}

/// POST /api/license/move: the owner only. "Move to a new server": frees this key's slot, then forgets the key here.
async fn move_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let dir = app.cfg.data_dir.clone();
    let key = lic::read_key(&dir).ok_or_else(|| crate::bad("There is no key on this server."))?;
    let i = lic::install(&dir);
    let url = lic::checkpoint_url().replace("/v1/pass", "/v1/release");
    let r = lic::ask_checkpoint(&url, &key, &i.install_id, None).await.map_err(crate::bad)?;
    if r.status != "released" {
        return Err(crate::bad("The license server did not free the slot. Try again."));
    }
    lic::remove_key(&dir);
    changed(&app);
    Ok(Json(view(&app, caller)))
}

/// POST /api/license/invite: the owner only, and only while the invite switch is on. Makes (or returns) this owner's invite code.
async fn invite_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    if !lic::switches(&app.cfg.data_dir).invites {
        return Err(ApiError(axum::http::StatusCode::NOT_FOUND, "Invites are not open yet.".into()));
    }
    let code = lic::update_install(&app.cfg.data_dir, now(), |i| i.invite_code.get_or_insert_with(lic::new_invite_code).clone());
    Ok(Json(json!({ "code": code })))
}

/// POST /api/license/redeem `{ code }`: the owner only, switch on, once, in the first days. A friend's trial becomes 30 days.
async fn redeem_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let dir = app.cfg.data_dir.clone();
    if !lic::switches(&dir).invites {
        return Err(ApiError(axum::http::StatusCode::NOT_FOUND, "Invites are not open yet.".into()));
    }
    let code = v["code"].as_str().unwrap_or("").trim().to_uppercase();
    if !lic::valid_invite_shape(&code) {
        return Err(crate::bad("That is not an invite code."));
    }
    let done = lic::update_install(&dir, now(), |i| {
        if i.owner || i.invited_by.is_some() || i.invite_code.as_deref() == Some(code.as_str()) || now() - i.first_seen > 3 * lic::DAY {
            return false;
        }
        i.invited_by = Some(code.clone());
        i.trial_days = lic::INVITE_TRIAL_DAYS;
        true
    });
    if !done {
        return Err(crate::bad("An invite works once, in the first days of a new server."));
    }
    changed(&app);
    Ok(Json(view(&app, caller)))
}

#[cfg(test)]
#[path = "membership_tests.rs"]
mod tests;
