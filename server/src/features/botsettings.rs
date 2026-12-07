//! The Bot settings tool (master spec 2.6): a Bot asks to change a setting for the owner. Every change shows an approval card
//! that says what changes, from what to what and why, and after it is applied the chat shows a card with Undo.
//!
//! Only the settings below can be asked for. Anything that costs money, signs in, connects an app, deletes or touches keys
//! is not on the list, so no wording of a request reaches it. Bots read settings with `botctl settings`; this is the only write door.

use super::{from_bot, user_only, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub struct F;

const RULE: &str = "A Bot changes a setting";
/// key, what the owner sees.
pub const KEYS: &[(&str, &str)] = &[
    ("timezone", "Your time zone"),
    ("quiet_start", "Quiet hours start"),
    ("quiet_end", "Quiet hours end"),
    ("proactive_checkin_time", "Daily check-in time"),
    ("proactive_checkins", "Daily check-ins"),
    ("dial", "How much a Bot does on its own"),
];

impl Feature for F {
    fn name(&self) -> &'static str {
        "botsettings"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS setting_changes (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               bot_id TEXT NOT NULL,
               key TEXT NOT NULL,
               target_bot TEXT NOT NULL DEFAULT '',
               old TEXT NOT NULL,
               new TEXT NOT NULL,
               at INTEGER NOT NULL,
               state TEXT NOT NULL DEFAULT 'applied',
               message_id INTEGER
             );",
        )
        .expect("setting_changes table");
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/settings/bot-change", post(change_api)).route("/settings/changes", get(list_api)).route("/settings/changes/{id}/undo", post(undo_api))
    }
}

fn label(key: &str) -> &'static str {
    KEYS.iter().find(|k| k.0 == key).map(|k| k.1).unwrap_or("a setting")
}

/// "21:00" as the Settings page shows it: "9:00 PM".
fn clock(v: &str) -> String {
    match super::routines::parse_hhmm(v) {
        Some(m) => format!("{}:{:02} {}", if m / 60 % 12 == 0 { 12 } else { m / 60 % 12 }, m % 60, if m / 60 < 12 { "AM" } else { "PM" }),
        None => v.to_string(),
    }
}

/// The value as the owner reads it.
fn plain(key: &str, v: &str) -> String {
    match key {
        "quiet_start" | "quiet_end" | "proactive_checkin_time" => clock(v),
        "dial" => super::proactive::LEVELS.iter().find(|l| l.0 == v).map(|l| l.1.to_string()).unwrap_or_else(|| v.to_string()),
        "proactive_checkins" => if v == "off" { "Off".into() } else { "On".into() },
        _ => v.to_string(),
    }
}

/// The ask, as one sentence with the change on its face.
fn ask_sentence(bot: &str, key: &str, subject_bot: &str, from: &str, to: &str) -> String {
    let (f, t) = (plain(key, from), plain(key, to));
    match key {
        "quiet_start" => format!("{bot} wants quiet hours to start at {t} instead of {f}."),
        "quiet_end" => format!("{bot} wants quiet hours to end at {t} instead of {f}."),
        "timezone" => format!("{bot} wants your time zone to be {t} instead of {f}."),
        "proactive_checkin_time" => format!("{bot} wants the daily check-in at {t} instead of {f}."),
        "proactive_checkins" => format!("{bot} wants daily check-ins {} instead of {}.", t.to_lowercase(), f.to_lowercase()),
        _ => format!("{bot} wants On its own for {subject_bot} to be {t} instead of {f}."),
    }
}

/// The done card, as one sentence.
fn done_sentence(key: &str, subject_bot: &str, from: &str, to: &str) -> String {
    let (f, t) = (plain(key, from), plain(key, to));
    match key {
        "quiet_start" => format!("Quiet hours now start at {t} (was {f})"),
        "quiet_end" => format!("Quiet hours now end at {t} (was {f})"),
        "timezone" => format!("Your time zone is now {t} (was {f})"),
        "proactive_checkin_time" => format!("The daily check-in is now at {t} (was {f})"),
        "proactive_checkins" => format!("Daily check-ins are now {} (was {})", t.to_lowercase(), f.to_lowercase()),
        _ => format!("On its own for {subject_bot} is now {t} (was {f})"),
    }
}

/// Checks a requested value. Returns the cleaned value.
fn check(key: &str, value: &str) -> Result<String, String> {
    let v = value.trim();
    match key {
        "timezone" => v.parse::<chrono_tz::Tz>().map(|_| v.to_string()).map_err(|_| "That is not a time zone name, like America/Mexico_City.".into()),
        "quiet_start" | "quiet_end" | "proactive_checkin_time" => super::routines::parse_hhmm(v).map(|_| v.to_string()).ok_or_else(|| "Give a time like 22:00.".into()),
        "proactive_checkins" => match v.to_lowercase().as_str() {
            "on" | "off" => Ok(v.to_lowercase()),
            _ => Err("Say on or off.".into()),
        },
        "dial" if super::proactive::level_ok(v) => Ok(v.to_string()),
        "dial" => Err("Pick one of: quiet, suggest, check_in, act_first.".into()),
        _ => Err(format!("You cannot change \"{key}\". Settings you can ask for: {}.", KEYS.iter().map(|k| k.0).collect::<Vec<_>>().join(", "))),
    }
}

fn current(app: &App, key: &str, target: &str) -> String {
    match key {
        "dial" => super::proactive::stored(app, target),
        "proactive_checkin_time" => super::settings::get(app, key).unwrap_or_else(|| "09:00".into()),
        "proactive_checkins" => super::settings::get(app, key).unwrap_or_else(|| "on".into()),
        _ => super::settings::get(app, key).unwrap_or_default(),
    }
}

fn apply(app: &App, key: &str, target: &str, value: &str) -> Result<(), String> {
    if key == "dial" {
        return super::proactive::set_level(app, target, value);
    }
    super::settings::set(app, key, value);
    app.send(json!({ "type": "settings" }));
    Ok(())
}

/// `POST /api/settings/bot-change { from, key, value, bot?, why? }` (a Bot). Asks the owner; applies on Approve.
async fn change_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<String, ApiError> {
    if caller != Caller::Bot {
        return Err(ApiError(axum::http::StatusCode::FORBIDDEN, "Only a Bot asks this way. You change settings on the settings page.".into()));
    }
    let from = from_bot(&app, &v)?;
    if app.current_task(&from.id).is_none() {
        return Err(ApiError(axum::http::StatusCode::CONFLICT, "Ask while you are working on a task.".into()));
    }
    let key = v["key"].as_str().unwrap_or("").trim().to_string();
    let value = check(&key, v["value"].as_str().unwrap_or("")).map_err(bad)?;
    let why: String = v["why"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(300).collect();
    let target = if key == "dial" {
        let name = v["bot"].as_str().unwrap_or("");
        let bots = app.db.bots();
        let b = if name.trim().is_empty() { Some(&from) } else { bots.iter().find(|b| b.id == name || b.name.eq_ignore_ascii_case(name.trim())) };
        b.ok_or_else(|| bad(format!("No Bot named {name}.")))?.id.clone()
    } else {
        String::new()
    };
    if key == "dial" {
        super::proactive::can_set(&app, &value).map_err(bad)?; // a Free plan is told now, not after the owner taps
    }
    let old = current(&app, &key, &target);
    if old == value {
        return Ok("It is already set that way. Nothing to change.".into());
    }
    let subject = if key == "dial" { app.db.bot(&target).map(|b| b.name).unwrap_or_default() } else { label(&key).to_string() };
    let subject_bot = app.db.bot(&target).map(|b| b.name).unwrap_or_default();
    let what = ask_sentence(&from.name, &key, &subject_bot, &old, &value);
    // The change is on the card's face; the detail holds only the Bot's reason.
    let detail = if why.is_empty() { String::new() } else { format!("Why: {why}") };
    let app2 = app.clone();
    Ok(super::rooms::finish_later(app.clone(), from.id.clone(), async move {
        super::activity::log(&app2, Some(&from.id), "approval_asked", &format!("Asked: {what}"), Some(RULE), None);
        match app2.approve(&from, &what, &detail, json!({ "rule": RULE, "kind": "setting" }), super::rules::APPROVAL_WAIT).await {
            Some(l) if l.starts_with("Approve") => {
                // Read again now: the owner may have changed it while the card waited, and Undo must restore what was really there.
                let old = current(&app2, &key, &target);
                if let Err(e) = apply(&app2, &key, &target, &value) {
                    return format!("It was not changed: {e} Tell the owner in one line.");
                }
                let id = app2.db.with(|c| {
                    c.execute("INSERT INTO setting_changes (bot_id, key, target_bot, old, new, at) VALUES (?, ?, ?, ?, ?, ?)", params![from.id, key, target, old, value, now()]).ok();
                    c.last_insert_rowid()
                });
                let q = json!({ "settingChange": { "id": id, "key": key, "label": subject, "from": if key == "dial" || key == "proactive_checkins" { old.clone() } else { plain(&key, &old) }, "to": if key == "dial" || key == "proactive_checkins" { value.clone() } else { plain(&key, &value) }, "text": done_sentence(&key, &subject_bot, &old, &value), "state": "applied" } });
                let m = app2.post_card(&from.id, &q);
                app2.db.with(|c| c.execute("UPDATE setting_changes SET message_id = ? WHERE id = ?", params![m.id, id]).ok());
                super::activity::log(&app2, Some(&from.id), "approved", &format!("You approved: {what}"), Some(RULE), None);
                format!("Done. {} is now {}. The owner can undo it. Say it in one line.", if key == "dial" { format!("On its own for {subject}") } else { subject.clone() }, plain(&key, &value))
            }
            Some(_) => {
                super::activity::log(&app2, Some(&from.id), "denied", &format!("You denied: {what}"), Some(RULE), None);
                "The owner said no, so nothing changed. Do not ask again unless they ask.".into()
            }
            None => "The owner did not answer in time, so nothing changed. They can ask again.".into(),
        }
    })
    .await)
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({ "id": r.get::<_, i64>(0)?, "botId": r.get::<_, String>(1)?, "key": r.get::<_, String>(2)?, "from": r.get::<_, String>(3)?, "to": r.get::<_, String>(4)?, "at": r.get::<_, i64>(5)?, "state": r.get::<_, String>(6)? }))
}

/// `GET /api/settings/changes` (owner): the last 30 changes a Bot made.
async fn list_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let rows: Vec<Value> = app.db.with(|c| {
        let mut s = c.prepare("SELECT id, bot_id, key, old, new, at, state FROM setting_changes ORDER BY id DESC LIMIT 30").unwrap();
        s.query_map([], row).unwrap().flatten().collect()
    });
    Ok(Json(json!({ "changes": rows })))
}

/// `POST /api/settings/changes/{id}/undo` (owner): puts the old value back, if nothing changed it since.
async fn undo_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let r: Option<(String, String, String, String, String, Option<i64>)> = app.db.with(|c| {
        c.query_row("SELECT key, target_bot, old, new, state, message_id FROM setting_changes WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).ok()
    });
    let (key, target, old, new, state, mid) = r.ok_or_else(|| crate::not_found("Change"))?;
    if state != "applied" {
        return Err(ApiError(axum::http::StatusCode::CONFLICT, "That was already undone.".into()));
    }
    if current(&app, &key, &target) != new {
        return Err(ApiError(axum::http::StatusCode::CONFLICT, "It was changed again since, so it cannot be undone from here. Change it on the settings page.".into()));
    }
    apply(&app, &key, &target, &old).map_err(bad)?;
    app.db.with(|c| c.execute("UPDATE setting_changes SET state = 'undone' WHERE id = ?", [id]).ok());
    if let Some(m) = mid.and_then(|m| app.db.message(m)) {
        if let Some(mut q) = m.question.clone() {
            q["settingChange"]["state"] = json!("undone");
            app.db.set_question(m.id, &q);
            if let Some(m) = app.db.message(m.id) {
                app.push_message(&m);
            }
        }
    }
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
#[path = "botsettings_tests.rs"]
mod tests;
