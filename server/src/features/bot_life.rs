//! A Bot's life: recoverable delete and "give it a new job".
//!
//! - Delete keeps a copy for 30 days: the Bot's settings, routines and memory folder move to
//!   `<data>/trash/bots/<id>/`, and its memory cards stay in the database (nothing else sees them).
//!   Its chat does not come back. After 30 days (or "Delete for good") the copy and the cards are erased.
//!   - `GET  /api/bots/trash`                 deleted Bots that can still come back
//!   - `POST /api/bots/trash/{id}/restore`    brings one back (same id, same memory)
//!   - `DELETE /api/bots/trash/{id}`          erases it for good
//! - `POST /api/bots/{id}/repurpose`: new name, face and colour for an old Bot, its old routines paused, a fresh
//!   conversation, and a request to the main Bot to rework it. Its memory is never erased.
//!
//! Owner only: a Bot's token gets 403.

use super::{user_only, AppState, Caller, Feature};
use crate::db::{now, Bot};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{routing, Extension, Json, Router};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

pub struct F;

/// How long a deleted Bot can be brought back: 30 days (the same as the Library Trash).
const KEEP_MS: i64 = 30 * 24 * 3600 * 1000;

fn trash_root(app: &App) -> PathBuf {
    app.cfg.data_dir.join("trash").join("bots")
}

/// An id that is safe to use as a folder name.
fn clean_id(id: &str) -> Option<&str> {
    (!id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then_some(id)
}

/// Keeps a copy of the Bot before it is deleted: settings and routines in one file, memory folder moved beside it.
/// Call it before the Bot's rows go. Failure to write is not fatal to the delete, but then nothing can be brought back.
pub fn stash(app: &App, bot: &Bot) {
    if !stash_files(app, bot) {
        // Nothing could be kept: the memory cards go now, as before, so none are left behind.
        app.db.with(|c| super::recall::drop_scope(c, &bot.id));
        return;
    }
    // The cards stay, but nothing lists, counts, embeds or caps them while they are "trashed".
    app.db.with(|c| {
        let _ = c.execute("UPDATE mem_cards SET status = 'trashed' WHERE scope = ?1 AND status = 'active'", [&bot.id]);
        let _ = c.execute("UPDATE mem_cards SET status = 'trashed_archived' WHERE scope = ?1 AND status = 'archived'", [&bot.id]);
    });
}

fn stash_files(app: &App, bot: &Bot) -> bool {
    let dir = trash_root(app).join(&bot.id);
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(&dir).is_err() {
        return false;
    }
    let routines: Vec<Value> = app
        .db
        .routines(Some(&bot.id))
        .into_iter()
        .map(|r| json!({ "name": r.name, "cron": r.cron, "instruction": r.instruction, "enabled": r.enabled }))
        .collect();
    let file = json!({
        "id": bot.id, "name": bot.name, "color": bot.color, "shape": bot.shape, "harness": bot.harness,
        "provider": bot.provider, "model": bot.model, "effort": bot.effort, "temper": bot.temper,
        "createdAt": bot.created_at, "deletedAt": now(), "hidden": bot.hidden, "routines": routines,
    });
    // Written beside, then renamed in place, so a reader never sees half a file.
    if std::fs::write(dir.join("bot.json.tmp"), serde_json::to_string_pretty(&file).unwrap_or_default()).is_err() || std::fs::rename(dir.join("bot.json.tmp"), dir.join("bot.json")).is_err() {
        return false;
    }
    let from = app.bot_dir(&bot.id);
    if from.exists() {
        let _ = std::fs::rename(&from, dir.join("files"));
    }
    true
}

fn read(app: &App, id: &str) -> Option<Value> {
    let id = clean_id(id)?;
    let text = std::fs::read_to_string(trash_root(app).join(id).join("bot.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// Erases one copy for good: its folder and its memory cards.
fn erase(app: &App, id: &str) {
    let Some(id) = clean_id(id) else { return };
    let _ = std::fs::remove_dir_all(trash_root(app).join(id));
    if app.db.bot(id).is_none() {
        app.db.with(|c| super::recall::drop_scope(c, id));
    }
}

/// Erases every copy older than 30 days. Returns how many went.
pub fn purge(app: &App, now_ms: i64) -> usize {
    let mut n = 0;
    let Ok(rd) = std::fs::read_dir(trash_root(app)) else { return 0 };
    for e in rd.flatten() {
        let id = e.file_name().to_string_lossy().to_string();
        // An entry that can't be read yet is judged by its folder's age, never treated as old.
        let at = read(app, &id).and_then(|v| v["deletedAt"].as_i64()).or_else(|| {
            e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64)
        }).unwrap_or(now_ms);
        if now_ms - at > KEEP_MS {
            erase(app, &id);
            n += 1;
        }
    }
    n
}

async fn list(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let t = now();
    purge(&app, t);
    let mut out: Vec<Value> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(trash_root(&app)) {
        for e in rd.flatten() {
            let id = e.file_name().to_string_lossy().to_string();
            if let Some(v) = read(&app, &id) {
                let at = v["deletedAt"].as_i64().unwrap_or(0);
                let left = ((KEEP_MS - (t - at)).max(0) + 24 * 3600 * 1000 - 1) / (24 * 3600 * 1000);
                out.push(json!({ "id": id, "name": v["name"], "color": v["color"], "shape": v["shape"], "deletedAt": at, "daysLeft": left }));
            }
        }
    }
    out.sort_by_key(|v| std::cmp::Reverse(v["deletedAt"].as_i64().unwrap_or(0)));
    Ok(Json(json!(out)))
}

async fn restore(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<(StatusCode, Json<Value>), ApiError> {
    user_only(caller)?;
    let v = read(&app, &id).ok_or_else(|| not_found("Deleted Bot"))?;
    if app.db.bot(&id).is_some() {
        return Err(bad("That Bot is already back."));
    }
    let s = |k: &str| v[k].as_str().map(String::from);
    let harness = s("harness").unwrap_or_default();
    let effort = if crate::adapters::supports_effort(&harness) { s("effort") } else { None };
    let ok = app.db.with(|c| {
        c.execute(
            "INSERT INTO bots (id, name, color, shape, harness, provider, model, effort, temper, primary_bot, hidden, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?)",
            rusqlite::params![id, s("name").unwrap_or_else(|| "Bot".into()), s("color").unwrap_or_else(|| "#7a7a7a".into()), s("shape").unwrap_or_else(|| "visor".into()), harness, s("provider"), s("model"), effort, s("temper"), v["hidden"].as_bool().unwrap_or(false), v["createdAt"].as_i64().unwrap_or_else(now)],
        )
        .is_ok()
    });
    if !ok {
        return Err(bad("Couldn't bring that Bot back."));
    }
    let dir = trash_root(&app).join(&id);
    let files = dir.join("files");
    if files.exists() {
        let _ = std::fs::remove_dir_all(app.bot_dir(&id));
        if let Some(parent) = app.bot_dir(&id).parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::rename(&files, app.bot_dir(&id)).is_err() {
            // The copy stays where it is; the Bot row just made goes again.
            app.db.with(|c| c.execute("DELETE FROM bots WHERE id = ?", [&id]).ok());
            return Err(bad("Couldn't bring that Bot back. Its copy is still kept."));
        }
    }
    app.db.with(|c| {
        let _ = c.execute("UPDATE mem_cards SET status = 'active' WHERE scope = ?1 AND status = 'trashed'", [&id]);
        let _ = c.execute("UPDATE mem_cards SET status = 'archived' WHERE scope = ?1 AND status = 'trashed_archived'", [&id]);
    });
    // Routines come back paused: the owner decides which ones run again.
    for r in v["routines"].as_array().cloned().unwrap_or_default() {
        let made = app.db.add_routine(&id, r["name"].as_str().unwrap_or("Routine"), r["cron"].as_str().unwrap_or("@never"), r["instruction"].as_str().unwrap_or(""));
        app.db.update_routine(&made.id, None, None, None, Some(false));
    }
    // Its own list of direct jobs opens again.
    app.db.with(|c| c.execute("UPDATE rooms SET status = 'active', updated_at = ?1 WHERE lead_bot = ?2 AND kind = 'solo'", rusqlite::params![now(), id]).ok());
    let bot = app.db.bot(&id).ok_or_else(|| bad("Couldn't bring that Bot back."))?;
    app.init_bot_files(&bot);
    super::bot_created(&app, &bot);
    let _ = std::fs::remove_dir_all(&dir);
    app.push_bot(&id);
    Ok((StatusCode::CREATED, Json(app.bot_view(&bot))))
}

async fn forever(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    read(&app, &id).ok_or_else(|| not_found("Deleted Bot"))?;
    erase(&app, &id);
    Ok(Json(json!({ "ok": true })))
}

/// `POST /api/bots/{id}/repurpose` `{ name?, color?, shape?, job }`.
async fn repurpose(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let bot = app.db.bot(&id).ok_or_else(|| not_found("Bot"))?;
    let job: String = v["job"].as_str().unwrap_or("").trim().chars().take(2000).collect();
    if job.is_empty() {
        return Err(bad("Say what its new job is."));
    }
    if bot.primary {
        return Err(bad("Your main Bot leads this change. Pick another Bot, or choose a new main Bot first."));
    }
    let lead = app.db.bots().into_iter().find(|b| b.primary).ok_or_else(|| bad("There is no main Bot to do the rework."))?;
    if app.bot_view(&bot)["working"].as_bool().unwrap_or(false) {
        return Err(bad(format!("{} is working. Stop it first.", bot.name)));
    }
    let mut p = crate::bot_patch(&v)?;
    p.hidden = None;
    p.harness = None;
    p.provider = None;
    p.model = None;
    p.effort = None;
    if p.color.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&bot.color)) {
        p.color = None;
    }
    crate::check_color(p.color.as_deref())?;
    p.session_id = Some(None); // a fresh conversation; what it knows stays
    let new_name = p.name.clone().unwrap_or_else(|| bot.name.clone());
    // Old-job routines stop; the owner or the main Bot turns on the ones that still fit.
    let to_pause: Vec<_> = app.db.routines(Some(&id)).into_iter().filter(|r| r.enabled).collect();
    let names: Vec<String> = to_pause.iter().map(|r| r.name.clone()).collect();
    let routines = if names.is_empty() { String::new() } else { format!(" Its old routines are paused: {}.", names.join(", ")) };
    let text = format!(
        "Please rework {old} for a new job. It is now called {new}. The new job: {job}\n\nAsk {new} (botctl ask) to rewrite its own instructions for this job. Its memory stays: tell it to keep what it learned and file the old job's notes under a \"Past jobs\" heading, never delete them.{routines} Turn on only the routines that still fit. Tell me when it is ready.",
        old = bot.name, new = new_name, job = job, routines = routines
    );
    // The request goes to the main Bot first: if it can't be sent, nothing about this Bot has changed.
    app.user_message_typed(&lead.id, &text, None, true, false).map_err(|(code, e)| ApiError(StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST), e))?;
    for r in to_pause {
        app.db.update_routine(&r.id, None, None, None, Some(false));
    }
    app.db.update_bot(&id, p);
    app.push_bot(&id);
    Ok(Json(app.bot_view(&app.db.bot(&id).ok_or_else(|| not_found("Bot"))?)))
}

impl Feature for F {
    fn name(&self) -> &'static str {
        "bot_life"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/bots/trash", routing::get(list))
            .route("/bots/trash/{id}/restore", routing::post(restore))
            .route("/bots/trash/{id}", routing::delete(forever))
            .route("/bots/{id}/repurpose", routing::post(repurpose))
    }
    fn on_start(&self, app: &Arc<App>) {
        purge(app, now());
    }
}

#[cfg(test)]
pub async fn list_for_test(app: &AppState) -> Json<Value> {
    list(State(app.clone()), Extension(Caller::User)).await.unwrap()
}
#[cfg(test)]
pub async fn restore_for_test(app: &AppState, id: &str) -> Result<(), ApiError> {
    restore(State(app.clone()), Extension(Caller::User), Path(id.into())).await.map(|_| ())
}
