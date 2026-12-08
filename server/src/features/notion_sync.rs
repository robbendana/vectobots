//! Safe Index-First Two-Way Notion Org Shared Memory Sync (R8.1).
//!
//! Enforces three structural invariants in Rust (never by prompt alone):
//! 1. Index-first write order: `"index"` ops stage with `seq_order = 1`, `"current_state"` with `2`,
//!    `"subpage"` with `3+`. Applying any non-Index op without a synced Index or an applied Index op
//!    in the batch fails closed with `409 Conflict` (`blocked_index_first`).
//! 2. Zero silent overwrites: both inbound pull and outbound apply verify hashes (`base_remote_hash`,
//!    `last_synced_hash`, `local_hash`). Any drift marks `status = 'conflict'`, fails closed with
//!    `409 Conflict`, preserves dirty local edits, and raises a Today card before touching content.
//! 3. Secrets filter + audit log: every payload is checked via `recall::looks_secret`, secret titles
//!    are redacted in `notion_sync_log`, and Vault mirrors use `notes::real_path` + `notes::LOCK`.

use super::{living_memory, notes, recall, user_only, AppState, Caller, Feature};
use crate::db::{now, Message};
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::State;
use axum::middleware::from_fn;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[path = "notion_sync_apply.rs"]
pub(super) mod apply;
#[cfg(test)]
#[path = "notion_sync_tests.rs"]
mod tests;

pub struct F;
type Res = Result<Json<Value>, ApiError>;

const MAX_CONTENT: usize = 65_536;
pub(super) const MAX_TITLE: usize = 160;
pub(super) const OP_COLS: &str = "id, batch_id, direction, page_id, role, local_slug, summary, diff_preview, base_remote_hash, proposed_content, status, card_message_id, seq_order, created_at, resolved_at";

impl Feature for F {
    fn name(&self) -> &'static str {
        "notion_sync"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS notion_sync_pages (
               page_id TEXT PRIMARY KEY,
               role TEXT NOT NULL,
               title TEXT NOT NULL,
               local_slug TEXT,
               remote_hash TEXT NOT NULL DEFAULT '',
               local_hash TEXT NOT NULL DEFAULT '',
               last_synced_hash TEXT NOT NULL DEFAULT '',
               remote_edited_at TEXT NOT NULL DEFAULT '',
               pending_remote_content TEXT NOT NULL DEFAULT '',
               status TEXT NOT NULL DEFAULT 'synced',
               updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS notion_sync_ops (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               batch_id TEXT NOT NULL,
               direction TEXT NOT NULL,
               page_id TEXT NOT NULL,
               role TEXT NOT NULL,
               local_slug TEXT,
               summary TEXT NOT NULL,
               diff_preview TEXT NOT NULL DEFAULT '',
               base_remote_hash TEXT NOT NULL DEFAULT '',
               proposed_content TEXT NOT NULL DEFAULT '',
               status TEXT NOT NULL DEFAULT 'pending',
               card_message_id INTEGER,
               seq_order INTEGER NOT NULL DEFAULT 0,
               created_at INTEGER NOT NULL,
               resolved_at INTEGER
             );
             CREATE INDEX IF NOT EXISTS idx_notion_sync_ops_status ON notion_sync_ops(status, seq_order, id);
             CREATE TABLE IF NOT EXISTS notion_sync_log (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               op_id INTEGER,
               page_id TEXT NOT NULL,
               role TEXT NOT NULL,
               action TEXT NOT NULL,
               outcome TEXT NOT NULL,
               detail TEXT NOT NULL DEFAULT '',
               at INTEGER NOT NULL
             );",
        )
        .expect("notion_sync schema");
        let _ = c.execute("ALTER TABLE notion_sync_pages ADD COLUMN pending_remote_content TEXT NOT NULL DEFAULT ''", []);
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/notion-sync/state", get(state_api))
            .route("/notion-sync/pull", post(pull_api))
            .route("/notion-sync/propose", post(propose_api))
            .route("/notion-sync/ops/{id}/apply", post(apply::apply_op_api))
            .route("/notion-sync/ops/{id}/reject", post(apply::reject_op_api))
            .route("/notion-sync/batches/{batch_id}/approve", post(apply::approve_batch_api))
            .route("/notion-sync/batches/{batch_id}/reject", post(apply::reject_batch_api))
            .layer(from_fn(super::code_env::same_site_only))
    }

    fn on_card_answered(&self, app: &App, m: &Message, answer: &str) {
        let Some(q) = m.question.as_ref() else { return };
        if let Some(batch) = q["notionSyncBatch"].as_str() {
            if answer == "Approve sync" {
                let _ = apply::apply_batch_internal(app, batch);
            } else {
                let _ = apply::reject_batch_internal(app, batch);
            }
            return;
        }
        if let Some(pid) = q["notionConflictPage"].as_str() {
            let _ = apply::resolve_conflict_card(app, pid, answer);
        }
    }
}

pub(super) fn sha256_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) fn clip(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

pub(super) fn clean_role(r: &str) -> Result<&'static str, ApiError> {
    match r.trim().to_lowercase().as_str() {
        "index" => Ok("index"),
        "current_state" => Ok("current_state"),
        "subpage" | "" => Ok("subpage"),
        _ => Err(bad("Page role must be index, current_state, or subpage.")),
    }
}

pub(super) fn clean_page_id(raw: &str) -> Result<String, ApiError> {
    let cleaned: String = raw.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(80).collect();
    if cleaned.is_empty() {
        Err(bad("Give a valid Notion page id."))
    } else {
        Ok(cleaned)
    }
}

pub(super) fn primary_bot_id(app: &App) -> Option<String> {
    let mut bots: Vec<_> = app.db.bots().into_iter().filter(|b| !b.hidden).collect();
    bots.sort_by_key(|b| (!b.primary, b.created_at));
    bots.into_iter().next().map(|b| b.id)
}

pub(super) fn mirror_rel(title: &str, pid: &str) -> String {
    let slug = living_memory::slugify(title);
    let suffix: String = pid.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    if suffix.is_empty() { format!("Areas/Notion/{slug}.md") } else { format!("Areas/Notion/{slug}-{suffix}.md") }
}

pub(super) fn mirror_notion_note(app: &App, pid: &str, role: &str, title: &str, content: &str) {
    let rel = mirror_rel(title, pid);
    if let Ok(path) = notes::real_path(app, &rel) {
        let _g = notes::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _ = notes::write_atomic(&path, &format!("---\nsource: notion\npage_id: {pid}\nrole: {role}\n---\n\n{content}\n"));
    }
}

pub(super) fn log_event(app: &App, op_id: Option<i64>, page_id: &str, role: &str, action: &str, outcome: &str, detail: &str) {
    let ts = now();
    let _ = app.db.with(|c| {
        c.execute(
            "INSERT INTO notion_sync_log (op_id, page_id, role, action, outcome, detail, at) VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![op_id, page_id, role, action, outcome, clip(detail, 240), ts],
        )
    });
}

fn page_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "pageId": r.get::<_, String>(0)?, "role": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?,
        "localSlug": r.get::<_, Option<String>>(3)?, "remoteHash": r.get::<_, String>(4)?,
        "localHash": r.get::<_, String>(5)?, "lastSyncedHash": r.get::<_, String>(6)?,
        "remoteEditedAt": r.get::<_, String>(7)?, "status": r.get::<_, String>(8)?, "updatedAt": r.get::<_, i64>(9)?,
    }))
}

fn op_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "batchId": r.get::<_, String>(1)?, "direction": r.get::<_, String>(2)?,
        "pageId": r.get::<_, String>(3)?, "role": r.get::<_, String>(4)?, "localSlug": r.get::<_, Option<String>>(5)?,
        "summary": r.get::<_, String>(6)?, "diffPreview": r.get::<_, String>(7)?,
        "baseRemoteHash": r.get::<_, String>(8)?, "status": r.get::<_, String>(10)?,
        "cardMessageId": r.get::<_, Option<i64>>(11)?, "seqOrder": r.get::<_, i64>(12)?,
        "createdAt": r.get::<_, i64>(13)?, "resolvedAt": r.get::<_, Option<i64>>(14)?,
    }))
}

async fn state_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Res {
    user_only(caller)?;
    let connected = app.plugins.connected_like("notion");
    let out = app.db.with(|c| {
        let mut ps = c.prepare("SELECT page_id, role, title, local_slug, remote_hash, local_hash, last_synced_hash, remote_edited_at, status, updated_at FROM notion_sync_pages ORDER BY CASE role WHEN 'index' THEN 0 WHEN 'current_state' THEN 1 ELSE 2 END, title").unwrap();
        let pages: Vec<Value> = ps.query_map([], page_json).unwrap().flatten().collect();
        let mut os = c.prepare(&format!("SELECT {OP_COLS} FROM notion_sync_ops WHERE status IN ('pending','conflict') ORDER BY seq_order ASC, id ASC LIMIT 50")).unwrap();
        let pending: Vec<Value> = os.query_map([], op_json).unwrap().flatten().collect();
        let mut ls = c.prepare("SELECT id, op_id, page_id, role, action, outcome, detail, at FROM notion_sync_log ORDER BY id DESC LIMIT 30").unwrap();
        let logs: Vec<Value> = ls.query_map([], |r| Ok(json!({
            "id": r.get::<_, i64>(0)?, "opId": r.get::<_, Option<i64>>(1)?, "pageId": r.get::<_, String>(2)?,
            "role": r.get::<_, String>(3)?, "action": r.get::<_, String>(4)?, "outcome": r.get::<_, String>(5)?,
            "detail": r.get::<_, String>(6)?, "at": r.get::<_, i64>(7)?,
        }))).unwrap().flatten().collect();
        let index_ready = pages.iter().any(|p| p["role"] == "index" && p["status"] == "synced");
        let conflicts = pages.iter().filter(|p| p["status"] == "conflict").count();
        json!({ "connected": connected, "indexReady": index_ready, "conflicts": conflicts, "pages": pages, "pendingOps": pending, "recentLog": logs })
    });
    Ok(Json(out))
}

async fn pull_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(body): Json<Value>) -> Res {
    user_only(caller)?;
    let arr = body["pages"].as_array().ok_or_else(|| bad("Give a pages array to inspect."))?;
    let (mut synced, mut skipped_secrets, mut conflicts) = (0usize, 0usize, Vec::<String>::new());
    for item in arr.iter().take(100) {
        let pid = clean_page_id(item["pageId"].as_str().unwrap_or(""))?;
        let role = clean_role(item["role"].as_str().unwrap_or("subpage"))?;
        let title = clip(item["title"].as_str().unwrap_or("Notion Page"), MAX_TITLE);
        let content = clip(item["content"].as_str().unwrap_or(""), MAX_CONTENT);
        let edited = clip(item["remoteEditedAt"].as_str().unwrap_or(""), 40);
        let slug = item["localSlug"].as_str().map(living_memory::slugify);
        if recall::looks_secret(&title) || recall::looks_secret(&content) {
            skipped_secrets += 1;
            log_event(&app, None, &pid, role, "pull", "blocked_secret", "Blocked page containing secret-like content.");
            continue;
        }
        let rhash = sha256_hex(&content);
        let ts = now();
        let outcome = app.db.with(|c| {
            let cur: Option<(String, String, String)> = c
                .query_row("SELECT local_hash, last_synced_hash, remote_hash FROM notion_sync_pages WHERE page_id = ?", [&pid], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional().unwrap_or(None);
            match cur {
                Some((lhash, synced_h, old_rhash)) if lhash != synced_h && rhash != old_rhash && lhash != rhash => {
                    let _ = c.execute(
                        "UPDATE notion_sync_pages SET title = ?, remote_hash = ?, remote_edited_at = ?, pending_remote_content = ?, status = 'conflict', updated_at = ? WHERE page_id = ?",
                        params![title, rhash, edited, content, ts, pid],
                    );
                    "conflict"
                }
                Some((lhash, synced_h, _)) if lhash != synced_h && rhash == synced_h => {
                    // Keep dirty local state intact so a subsequent remote change triggers conflict detection.
                    let _ = c.execute(
                        "UPDATE notion_sync_pages SET role = ?, title = ?, remote_edited_at = ?, status = 'local_dirty', updated_at = ? WHERE page_id = ?",
                        params![role, title, edited, ts, pid],
                    );
                    "local_dirty"
                }
                Some((lhash, synced_h, old_rhash)) if lhash != synced_h && rhash == old_rhash => {
                    let _ = c.execute(
                        "UPDATE notion_sync_pages SET role = ?, title = ?, remote_edited_at = ?, status = 'local_dirty', updated_at = ? WHERE page_id = ?",
                        params![role, title, edited, ts, pid],
                    );
                    "local_dirty"
                }
                Some(_) => {
                    let _ = c.execute(
                        "UPDATE notion_sync_pages SET role = ?, title = ?, local_slug = COALESCE(?, local_slug), remote_hash = ?, local_hash = ?, last_synced_hash = ?, remote_edited_at = ?, pending_remote_content = '', status = 'synced', updated_at = ? WHERE page_id = ?",
                        params![role, title, slug, rhash, rhash, rhash, edited, ts, pid],
                    );
                    "synced"
                }
                None => {
                    let _ = c.execute(
                        "INSERT INTO notion_sync_pages (page_id, role, title, local_slug, remote_hash, local_hash, last_synced_hash, remote_edited_at, pending_remote_content, status, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, '', 'synced', ?)",
                        params![pid, role, title, slug, rhash, rhash, rhash, edited, ts],
                    );
                    "synced"
                }
            }
        });
        match outcome {
            "conflict" => {
                log_event(&app, None, &pid, role, "pull", "conflict_blocked", "Both local and Notion changed since last sync.");
                conflicts.push(pid.clone());
                if let Some(bot_id) = primary_bot_id(&app) {
                    let q = json!({
                        "approval": true,
                        "detached": true,
                        "title": format!("Notion sync conflict: {title}"),
                        "detail": "Both local living memory and the Notion page changed since your last sync. Choose which copy wins before overwriting.",
                        "options": ["Keep local (queue sync)", "Keep Notion"],
                        "notionConflictPage": pid,
                    });
                    let _ = app.post_card(&bot_id, &q);
                }
            }
            "local_dirty" => {
                log_event(&app, None, &pid, role, "pull", "preserved_local", &title);
            }
            _ => {
                mirror_notion_note(&app, &pid, role, &title, &content);
                synced += 1;
                log_event(&app, None, &pid, role, "pull", "ok", &title);
            }
        }
    }
    Ok(Json(json!({ "ok": true, "synced": synced, "skippedSecrets": skipped_secrets, "conflicts": conflicts })))
}

async fn propose_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(body): Json<Value>) -> Res {
    user_only(caller)?;
    let explicit = body["pages"].as_array().cloned().unwrap_or_default();
    let slugs: Vec<String> = body["recordSlugs"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(living_memory::slugify)).collect()).unwrap_or_default();
    let records = living_memory::list_for_slugs(&app, &slugs);

    let known_index: Option<String> = app.db.with(|c| {
        c.query_row("SELECT page_id FROM notion_sync_pages WHERE role = 'index' ORDER BY updated_at DESC LIMIT 1", [], |r| r.get(0)).optional().unwrap_or(None)
    });
    let index_pid = body["indexPageId"].as_str().and_then(|s| clean_page_id(s).ok()).or(known_index);
    let has_explicit_index = explicit.iter().any(|p| p["role"].as_str().and_then(|r| clean_role(r).ok()) == Some("index"));
    if index_pid.is_none() && !has_explicit_index {
        return Err(bad("Register or include the Notion Index page first."));
    }

    let mut staged = Vec::new();
    let mut sub_seq = 3i64;
    for item in &explicit {
        let pid = clean_page_id(item["pageId"].as_str().unwrap_or(""))?;
        let role = clean_role(item["role"].as_str().unwrap_or("subpage"))?;
        let title = clip(item["title"].as_str().unwrap_or("Notion update"), MAX_TITLE);
        let content = clip(item["content"].as_str().unwrap_or(""), MAX_CONTENT);
        if content.is_empty() {
            return Err(bad("Proposed page content cannot be empty."));
        }
        if recall::looks_secret(&title) || recall::looks_secret(&content) {
            return Err(bad("That looks like a password, key, or card number. Notion sync never sends those."));
        }
        let base_hash = app.db.with(|c| c.query_row("SELECT remote_hash FROM notion_sync_pages WHERE page_id = ?", [&pid], |r| r.get::<_, String>(0)).unwrap_or_default());
        let seq = match role { "index" => 1, "current_state" => 2, _ => { let n = sub_seq; sub_seq += 1; n } };
        staged.push(apply::StagedOp {
            page_id: pid, role, local_slug: item["localSlug"].as_str().map(living_memory::slugify),
            summary: format!("[{role}] {title}"), diff_preview: clip(&content, 200),
            base_remote_hash: base_hash, proposed_content: content, seq_order: seq,
        });
    }

    if !staged.iter().any(|s| s.role == "index") {
        let pid = index_pid.clone().ok_or_else(|| bad("Register or include the Notion Index page first."))?;
        let base_hash = app.db.with(|c| c.query_row("SELECT remote_hash FROM notion_sync_pages WHERE page_id = ?", [&pid], |r| r.get::<_, String>(0)).unwrap_or_default());
        let titles: Vec<String> = records.iter().filter_map(|r| r["title"].as_str().map(String::from)).collect();
        let idx_note = clip(body["indexSummary"].as_str().unwrap_or(&format!("Index update ({} items): {}", titles.len(), titles.join(", "))), 1200);
        if recall::looks_secret(&idx_note) {
            return Err(bad("That looks like a password, key, or card number. Notion sync never sends those."));
        }
        staged.push(apply::StagedOp {
            page_id: pid, role: "index", local_slug: None,
            summary: "[index] Update Org Shared Memory Index".into(), diff_preview: clip(&idx_note, 200),
            base_remote_hash: base_hash, proposed_content: idx_note, seq_order: 1,
        });
    }

    for rec in &records {
        let slug = rec["slug"].as_str().unwrap_or("record");
        let title = rec["title"].as_str().unwrap_or("Record");
        let pid = rec["notionPageId"].as_str().and_then(|s| clean_page_id(s).ok()).unwrap_or_else(|| format!("local-rec-{slug}"));
        let base_hash = app.db.with(|c| c.query_row("SELECT remote_hash FROM notion_sync_pages WHERE page_id = ?", [&pid], |r| r.get::<_, String>(0)).unwrap_or_default());
        let content = format!("# {title}\n\n{}\n\n{}", rec["summary"].as_str().unwrap_or(""), rec["rationale"].as_str().unwrap_or("")).trim().to_string();
        staged.push(apply::StagedOp {
            page_id: pid, role: "subpage", local_slug: Some(slug.to_string()),
            summary: format!("[subpage] {title}"), diff_preview: clip(&content, 200),
            base_remote_hash: base_hash, proposed_content: content, seq_order: sub_seq,
        });
        sub_seq += 1;
    }

    let (batch_id, op_ids) = apply::stage_batch(&app, staged)?;
    Ok(Json(json!({ "ok": true, "batchId": batch_id, "opIds": op_ids })))
}
