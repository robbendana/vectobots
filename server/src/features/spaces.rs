//! Spaces: a Space groups chats (Bot chats and Group chats), Library files and memory cards.
//! (The code and the screen say "Space", never "project": a project is a Sprint here.)
//!
//! Who may call: every route is owner-only (`user_only`); a Bot's token gets 403.
//! - `GET /api/spaces` (`?archived=1`, `?trash=1`) list. `POST /api/spaces {name}` create.
//! - `GET /api/spaces/{id}` one Space with its items. `PUT /api/spaces/{id} {name?, archived?}` rename or archive (hide; memory kept).
//! - `DELETE /api/spaces/{id}` moves it to the Trash. `DELETE /api/spaces/{id}?purge=1` deletes for good (only from the Trash),
//!   and drops the Space's memory cards. `POST /api/spaces/{id}/restore` takes it out of the Trash.
//! - `POST /api/spaces/{id}/items {kind: chat|group|file, refId}` adds (a chat or Group chat lives in one Space: it moves).
//!   `DELETE /api/spaces/{id}/items?kind=&ref=` removes. `GET /api/spaces/of?kind=&ref=` says which Space an item is in.
//! - Memory: cards with scope `space:<id>` in `mem_cards`; the memory routes (`/api/memories`) work on them unchanged.
//!
//! Recall: see `recall::notes_for`: a message in a chat that is in an active Space gets the Space's cards first.
//! Database changes only add tables `spaces` and `space_items`. The feature is left out by removing `&spaces::F` from `ALL`.

use super::{user_only, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;

pub struct F;

/// The memory scope of a Space.
pub fn scope_of(id: &str) -> String {
    format!("space:{id}")
}

impl Feature for F {
    fn name(&self) -> &'static str {
        "spaces"
    }
    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS spaces (
               id TEXT PRIMARY KEY,
               name TEXT NOT NULL,
               created_at INTEGER NOT NULL,
               archived INTEGER NOT NULL DEFAULT 0,
               deleted_at INTEGER
             );
             CREATE TABLE IF NOT EXISTS space_items (
               space_id TEXT NOT NULL,
               kind TEXT NOT NULL,
               ref_id TEXT NOT NULL,
               added_at INTEGER NOT NULL,
               PRIMARY KEY (space_id, kind, ref_id)
             );
             CREATE INDEX IF NOT EXISTS space_items_ref ON space_items (kind, ref_id);",
        )
        .unwrap();
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/spaces", get(list).post(create))
            .route("/spaces/of", get(of))
            .route("/spaces/{id}", get(one).put(update).delete(remove))
            .route("/spaces/{id}/restore", post(restore))
            .route("/spaces/{id}/items", post(add_item).delete(remove_item))
    }
}

/// The active Space (not archived, not in the Trash) a chat is in. `kind` is "chat" (ref = Bot id) or "group" (ref = Group chat id).
pub fn space_of(c: &Connection, kind: &str, ref_id: &str) -> Option<String> {
    c.query_row(
        "SELECT s.id FROM space_items i JOIN spaces s ON s.id = i.space_id
         WHERE i.kind = ? AND i.ref_id = ? AND s.archived = 0 AND s.deleted_at IS NULL ORDER BY i.added_at DESC LIMIT 1",
        params![kind, ref_id],
        |r| r.get(0),
    )
    .optional()
    .ok()
    .flatten()
}

/// Names for the memory scopes of Spaces, added to the Bot names the Memory page and the export use.
pub fn scope_names(c: &Connection) -> HashMap<String, String> {
    c.prepare("SELECT id, name FROM spaces")
        .and_then(|mut s| s.query_map([], |r| Ok((scope_of(&r.get::<_, String>(0)?), format!("Space: {}", r.get::<_, String>(1)?))))?.collect())
        .unwrap_or_default()
}

fn not_found_space() -> ApiError {
    ApiError(axum::http::StatusCode::NOT_FOUND, "That Space is not there any more.".into())
}

pub fn exists(c: &Connection, id: &str) -> bool {
    c.query_row("SELECT 1 FROM spaces WHERE id = ? AND deleted_at IS NULL", [id], |_| Ok(())).is_ok()
}

fn clean_name(v: &Value) -> Result<String, ApiError> {
    let n: String = v.as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    if n.is_empty() { Err(bad("Give the Space a name.")) } else { Ok(n) }
}

fn space_json(c: &Connection, id: &str) -> Option<Value> {
    c.query_row("SELECT id, name, created_at, archived, deleted_at FROM spaces WHERE id = ?", [id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)? != 0, r.get::<_, Option<i64>>(4)?))
    })
    .ok()
    .map(|(id, name, created, archived, deleted)| {
        // Only items that still exist (a deleted Bot, Group chat or file is not counted).
        let count = |k: &str| -> i64 {
            let refs: Vec<String> = c
                .prepare("SELECT ref_id FROM space_items WHERE space_id = ? AND kind = ?")
                .and_then(|mut s| s.query_map(params![id, k], |r| r.get(0))?.collect())
                .unwrap_or_default();
            refs.iter().filter(|r| item_name_c(c, k, r).is_some()).count() as i64
        };
        let memories: i64 = c.query_row("SELECT COUNT(*) FROM mem_cards WHERE scope = ? AND status = 'active'", [scope_of(&id)], |r| r.get(0)).unwrap_or(0);
        json!({
            "id": id, "name": name, "createdAt": created, "archived": archived, "deleted": deleted.is_some(), "scope": scope_of(&id),
            "counts": { "chats": count("chat") + count("group"), "files": count("file"), "memories": memories },
        })
    })
}

fn item_name_c(c: &Connection, kind: &str, ref_id: &str) -> Option<String> {
    let q = match kind {
        "chat" => "SELECT name FROM bots WHERE id = ?",
        "group" => "SELECT name FROM group_chats WHERE id = ?",
        "file" => "SELECT name FROM files WHERE id = ? AND deleted_at IS NULL",
        _ => return None,
    };
    c.query_row(q, [ref_id], |r| r.get(0)).ok()
}

fn item_name(app: &App, kind: &str, ref_id: &str) -> Option<String> {
    app.db.with(|c| item_name_c(c, kind, ref_id))
}

async fn list(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let (archived, trash) = (q.get("archived").is_some_and(|v| v == "1"), q.get("trash").is_some_and(|v| v == "1"));
    let rows: Vec<Value> = app.db.with(|c| {
        let ids: Vec<String> = c
            .prepare(if trash {
                "SELECT id FROM spaces WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC"
            } else if archived {
                "SELECT id FROM spaces WHERE archived = 1 AND deleted_at IS NULL ORDER BY created_at DESC"
            } else {
                "SELECT id FROM spaces WHERE archived = 0 AND deleted_at IS NULL ORDER BY created_at DESC"
            })
            .and_then(|mut s| s.query_map([], |r| r.get(0))?.collect())
            .unwrap_or_default();
        ids.iter().filter_map(|id| space_json(c, id)).collect()
    });
    Ok(Json(json!({ "spaces": rows })))
}

async fn create(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let name = clean_name(&body["name"])?;
    let id = crate::short_id();
    app.db.with(|c| c.execute("INSERT INTO spaces (id, name, created_at, archived) VALUES (?, ?, ?, 0)", params![id, name, now()]).ok());
    app.send(json!({ "type": "spaces" }));
    Ok(Json(app.db.with(|c| space_json(c, &id)).unwrap_or(json!({}))))
}

async fn one(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let mut s = app.db.with(|c| space_json(c, &id)).ok_or_else(|| not_found_space())?;
    let rows: Vec<(String, String)> = app.db.with(|c| {
        c.prepare("SELECT kind, ref_id FROM space_items WHERE space_id = ? ORDER BY added_at")
            .and_then(|mut st| st.query_map([&id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
            .unwrap_or_default()
    });
    let items: Vec<Value> = rows.into_iter().filter_map(|(k, r)| item_name(&app, &k, &r).map(|n| json!({ "kind": k, "refId": r, "name": n }))).collect();
    s["items"] = json!(items);
    Ok(Json(s))
}

async fn update(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    if !app.db.with(|c| exists(c, &id)) {
        return Err(not_found_space());
    }
    if body.get("name").is_some() {
        let n = clean_name(&body["name"])?;
        app.db.with(|c| c.execute("UPDATE spaces SET name = ? WHERE id = ?", params![n, id]).ok());
    }
    // Archive hides the Space and keeps everything, memory included. Chats in it stop getting its memory until it is back.
    if let Some(a) = body["archived"].as_bool() {
        app.db.with(|c| c.execute("UPDATE spaces SET archived = ? WHERE id = ?", params![a as i64, id]).ok());
    }
    app.send(json!({ "type": "spaces" }));
    Ok(Json(app.db.with(|c| space_json(c, &id)).unwrap_or(json!({}))))
}

/// Trash first; from the Trash with `?purge=1` it is gone, with its memory cards.
async fn remove(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let in_trash = app
        .db
        .with(|c| c.query_row("SELECT deleted_at IS NOT NULL FROM spaces WHERE id = ?", [&id], |r| r.get::<_, bool>(0)).optional().ok().flatten())
        .ok_or_else(|| not_found_space())?;
    if q.get("purge").is_some_and(|v| v == "1") {
        if !in_trash {
            return Err(bad("Move the Space to the Trash first."));
        }
        app.db.with(|c| {
            super::recall::drop_scope(c, &scope_of(&id));
            let _ = c.execute("DELETE FROM space_items WHERE space_id = ?", [&id]);
            let _ = c.execute("DELETE FROM spaces WHERE id = ?", [&id]);
        });
    } else if !in_trash {
        app.db.with(|c| c.execute("UPDATE spaces SET deleted_at = ? WHERE id = ?", params![now(), id]).ok());
    }
    app.send(json!({ "type": "spaces" }));
    Ok(Json(json!({ "ok": true })))
}

async fn restore(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let n = app.db.with(|c| c.execute("UPDATE spaces SET deleted_at = NULL WHERE id = ?", [&id]).unwrap_or(0));
    if n == 0 {
        return Err(not_found_space());
    }
    app.send(json!({ "type": "spaces" }));
    Ok(Json(app.db.with(|c| space_json(c, &id)).unwrap_or(json!({}))))
}

async fn add_item(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    if !app.db.with(|c| exists(c, &id)) {
        return Err(not_found_space());
    }
    let kind = body["kind"].as_str().unwrap_or("");
    let ref_id = match &body["refId"] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    if !["chat", "group", "file"].contains(&kind) || ref_id.is_empty() {
        return Err(bad("Pick a chat, a Group chat or a file."));
    }
    if item_name(&app, kind, &ref_id).is_none() {
        return Err(bad("That chat, Group chat or file is not there any more."));
    }
    app.db.with(|c| {
        // A chat or a Group chat is in one Space at a time: adding it here moves it.
        if kind != "file" {
            let _ = c.execute("DELETE FROM space_items WHERE kind = ? AND ref_id = ?", params![kind, ref_id]);
        }
        let _ = c.execute("INSERT OR IGNORE INTO space_items (space_id, kind, ref_id, added_at) VALUES (?, ?, ?, ?)", params![id, kind, ref_id, now()]);
    });
    app.send(json!({ "type": "spaces" }));
    Ok(Json(json!({ "ok": true })))
}

async fn remove_item(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let (kind, r) = (q.get("kind").cloned().unwrap_or_default(), q.get("ref").cloned().unwrap_or_default());
    app.db.with(|c| c.execute("DELETE FROM space_items WHERE space_id = ? AND kind = ? AND ref_id = ?", params![id, kind, r]).ok());
    app.send(json!({ "type": "spaces" }));
    Ok(Json(json!({ "ok": true })))
}

/// Which Space an item is in (for "Add to Space" on a chat): `{ space: {id, name} | null }`.
async fn of(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let (kind, r) = (q.get("kind").cloned().unwrap_or_default(), q.get("ref").cloned().unwrap_or_default());
    // The Space the chat sits in, also when it is archived or in the Trash (adding it elsewhere takes it out of that one).
    let s = app.db.with(|c| {
        c.query_row("SELECT s.id FROM space_items i JOIN spaces s ON s.id = i.space_id WHERE i.kind = ? AND i.ref_id = ? ORDER BY i.added_at DESC LIMIT 1", params![kind, r], |x| x.get::<_, String>(0))
            .optional()
            .ok()
            .flatten()
            .and_then(|id| space_json(c, &id))
    });
    Ok(Json(json!({ "space": s.map(|s| json!({ "id": s["id"], "name": s["name"], "archived": s["archived"], "deleted": s["deleted"] })) })))
}

#[cfg(test)]
#[path = "spaces_tests.rs"]
mod tests;
