//! Undo for dreams (brain leftover N2). Plan: plans/2026-11-19-persistent-memory.md, section 5 ("Apply with Undo", `mem_changes`).
//!
//! Every change a dream makes is written down BEFORE it counts: the note it writes (the text that was there, or nothing) and the
//! Today item it replaces. One tap on "Undo" puts the previous text back, exactly. Undo is open for 30 days.
//!
//! Today a dream changes two things: its morning note (a new one, or the same night's note written again) and its Today item. It
//! changes no memory cards. A card edit is still recorded and undone the same way (`record_card`), for the day a dream edits cards.
//!
//! Undo refuses, in plain words, when the note was changed after the dream wrote it (it would lose that change). A note the dream
//! created is not deleted: it moves to the Archive, where it can be restored.

use super::{notes, notes_archive, user_only, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use crate::{bad, ApiError};
use axum::routing::get;
use axum::{Extension, Json, Router};
use axum::extract::State;
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub struct F;

const UNDO_DAYS: i64 = 30;
const KEEP_DAYS: i64 = 90;
const DAY_MS: i64 = 86_400_000;

impl Feature for F {
    fn name(&self) -> &'static str {
        "dream_undo"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS dream_changes (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               dream_id INTEGER NOT NULL,
               kind TEXT NOT NULL,
               target TEXT NOT NULL,
               before TEXT,
               after TEXT,
               status TEXT NOT NULL DEFAULT 'applied',
               at INTEGER NOT NULL,
               undone_at INTEGER
             );
             CREATE INDEX IF NOT EXISTS dream_changes_dream ON dream_changes (dream_id);",
        )
        .unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/dream/undo", get(status_route).post(undo_route))
    }
}

/// Writes one change down. `kind` is `note` (target = path, before and after = the whole text), `feed` (before = the Today item that was
/// replaced, as JSON) or `card` (target = card id, before and after = its text).
pub fn record(app: &App, dream_id: i64, kind: &str, target: &str, before: Option<&str>, after: Option<&str>) -> Option<i64> {
    app.db.with(|c| {
        let _ = c.execute("DELETE FROM dream_changes WHERE at < ?", [now() - KEEP_DAYS * DAY_MS]);
        c.execute("INSERT INTO dream_changes (dream_id, kind, target, before, after, at) VALUES (?, ?, ?, ?, ?, ?)", params![dream_id, kind, target, before, after, now()]).ok().map(|_| c.last_insert_rowid())
    })
}

/// Takes a record back when the change it announced did not happen.
pub fn forget(app: &App, change_id: i64) {
    app.db.with(|c| c.execute("DELETE FROM dream_changes WHERE id = ?", [change_id]).ok());
}

/// A change a dream made to a memory card's text.
#[allow(dead_code)] // a dream edits no cards yet; kept so the day it does, Undo already covers it
pub fn record_card(app: &App, dream_id: i64, card_id: i64, before: &str, after: &str) {
    record(app, dream_id, "card", &card_id.to_string(), Some(before), Some(after));
}

/// The last dream that can still be undone: (dream id, day, note path, when).
pub fn latest(app: &App) -> Option<Value> {
    app.db.with(|c| {
        let id: i64 = c.query_row("SELECT dream_id FROM dream_changes WHERE status = 'applied' AND at > ? ORDER BY id DESC LIMIT 1", [now() - UNDO_DAYS * DAY_MS], |r| r.get(0)).ok()?;
        let (day, path, at): (String, Option<String>, Option<i64>) = c.query_row("SELECT day, path, finished_at FROM dream_runs WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok()?;
        Some(json!({ "dreamId": id, "day": day, "path": path, "at": at }))
    })
}

struct Change {
    id: i64,
    kind: String,
    target: String,
    before: Option<String>,
    after: Option<String>,
}

fn feed_row_json(app: &App) -> Option<String> {
    app.db.with(|c| {
        c.query_row("SELECT bot_id, body, sources, created_at, expires_at FROM feed_items WHERE kind = 'dream' ORDER BY id DESC LIMIT 1", [], |r| {
            Ok(json!({ "bot_id": r.get::<_, String>(0)?, "body": r.get::<_, String>(1)?, "sources": r.get::<_, String>(2)?, "created_at": r.get::<_, i64>(3)?, "expires_at": r.get::<_, i64>(4)? }).to_string())
        })
        .ok()
    })
}

/// What the dream is about to replace in Today, written down before the replacement.
pub fn record_feed_before(app: &App, dream_id: i64) {
    let before = feed_row_json(app);
    record(app, dream_id, "feed", "dream", before.as_deref(), None);
}

/// Puts everything one dream changed back. All or nothing: if any note changed after the dream wrote it, nothing is touched.
pub fn undo(app: &App, dream_id: i64) -> Result<String, String> {
    let rows: Vec<Change> = app.db.with(|c| {
        c.prepare("SELECT id, kind, target, before, after, at FROM dream_changes WHERE dream_id = ? AND status = 'applied' ORDER BY id DESC")
            .and_then(|mut s| s.query_map([dream_id], |r| Ok((Change { id: r.get(0)?, kind: r.get(1)?, target: r.get(2)?, before: r.get(3)?, after: r.get(4)? }, r.get::<_, i64>(5)?)))?.collect::<Result<Vec<_>, _>>())
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, at)| *at > now() - UNDO_DAYS * DAY_MS)
            .map(|(c, _)| c)
            .collect()
    });
    if rows.is_empty() {
        return Err("There is nothing to undo for this one. It was already undone, or it is more than 30 days old.".into());
    }
    // First look at everything, then change anything.
    for ch in &rows {
        match ch.kind.as_str() {
            "note" => {
                let path = notes::real_path(app, &ch.target).map_err(|_| "That is not a note path inside the vault.".to_string())?;
                if let Ok(cur) = std::fs::read_to_string(&path)
                    && Some(cur.as_str()) != ch.after.as_deref()
                {
                    return Err("This note was changed after the dream wrote it, so Undo would lose that change. Nothing was touched.".into());
                }
            }
            "card" => {
                let cur: Option<String> = app.db.with(|c| c.query_row("SELECT text FROM mem_cards WHERE id = ?", [&ch.target], |r| r.get(0)).ok());
                if cur.is_some() && cur != ch.after {
                    return Err("A memory was changed after the dream edited it, so Undo would lose that change. Nothing was touched.".into());
                }
            }
            _ => {}
        }
    }
    let mut restored = 0;
    let mut archived = 0;
    for ch in &rows {
        match ch.kind.as_str() {
            "note" => match &ch.before {
                Some(text) => {
                    let path = notes::real_path(app, &ch.target).map_err(|_| "That is not a note path inside the vault.".to_string())?;
                    let _g = notes::LOCK.lock().unwrap_or_else(|e| e.into_inner());
                    notes::write_atomic(&path, text).map_err(|e| format!("Could not put the note back: {e}"))?;
                    drop(_g);
                    notes::index_rel(app, &ch.target, text);
                    restored += 1;
                }
                None => {
                    // The dream made this note. It is not deleted: it moves to the Archive, where it can be restored.
                    if notes::real_path(app, &ch.target).map(|p| p.exists()).unwrap_or(false) {
                        notes_archive::archive_one(app, &ch.target)?;
                        archived += 1;
                    }
                }
            },
            "feed" => {
                app.db.with(|c| {
                    let _ = c.execute("DELETE FROM feed_items WHERE kind = 'dream'", []);
                    if let Some(prev) = ch.before.as_deref().and_then(|b| serde_json::from_str::<Value>(b).ok()) {
                        let _ = c.execute(
                            "INSERT INTO feed_items (topic_id, kind, bot_id, body, sources, message_id, created_at, expires_at) VALUES (NULL, 'dream', ?, ?, ?, NULL, ?, ?)",
                            params![prev["bot_id"].as_str().unwrap_or(""), prev["body"].as_str().unwrap_or("{}"), prev["sources"].as_str().unwrap_or("[]"), prev["created_at"].as_i64().unwrap_or_else(now), prev["expires_at"].as_i64().unwrap_or_else(now)],
                        );
                    }
                });
            }
            "card" => {
                if let Some(text) = &ch.before {
                    let h = super::recall::hash_of(text);
                    app.db.with(|c| c.execute("UPDATE mem_cards SET text = ?, text_hash = ?, updated_at = ? WHERE id = ?", params![text, h, now(), ch.target]).ok());
                    restored += 1;
                }
            }
            _ => {}
        }
        app.db.with(|c| c.execute("UPDATE dream_changes SET status = 'undone', undone_at = ? WHERE id = ?", params![now(), ch.id]).ok());
    }
    notes::rebuild_home(app);
    app.send(json!({ "type": "notes" }));
    app.send(json!({ "type": "feedData" }));
    Ok(if restored > 0 {
        "Undone. The earlier text is back.".to_string()
    } else if archived > 0 {
        "Undone. The morning note moved to the Archive, where you can restore it.".to_string()
    } else {
        "Undone.".to_string()
    })
}

async fn status_route(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let l = latest(&app);
    Ok(Json(json!({ "available": l.is_some(), "last": l })))
}

async fn undo_route(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    // Only the latest dream can be undone: an older one would take away the newest Today item.
    let newest = latest(&app).and_then(|l| l["dreamId"].as_i64()).ok_or_else(|| bad("There is nothing to undo."))?;
    let id = v["id"].as_i64().unwrap_or(newest);
    if id != newest {
        return Err(bad("Only the latest dream can be undone. This one is older."));
    }
    let a = app.clone();
    let r = tokio::task::spawn_blocking(move || undo(&a, id)).await.map_err(|_| bad("That did not work."))?;
    match r {
        Ok(msg) => Ok(Json(json!({ "ok": true, "message": msg }))),
        Err(e) => Err(bad(e)),
    }
}

#[cfg(test)]
#[path = "dream_undo_tests.rs"]
mod dream_undo_tests;
