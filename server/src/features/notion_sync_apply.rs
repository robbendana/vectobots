//! Outbound staging, apply, batch approval, and conflict resolution for `notion_sync.rs`.

use super::{
    clip, log_event, mirror_notion_note, mirror_rel, primary_bot_id, sha256_hex, MAX_TITLE, OP_COLS,
};
use crate::db::now;
use crate::features::{living_memory, notes, recall, user_only, waiting, AppState, Caller};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

type Res = Result<Json<Value>, ApiError>;

pub(super) struct StagedOp {
    pub page_id: String,
    pub role: &'static str,
    pub local_slug: Option<String>,
    pub summary: String,
    pub diff_preview: String,
    pub base_remote_hash: String,
    pub proposed_content: String,
    pub seq_order: i64,
}

pub(super) fn stage_batch(app: &App, mut staged: Vec<StagedOp>) -> Result<(String, Vec<i64>), ApiError> {
    if staged.is_empty() {
        return Err(bad("Add at least one page change to propose."));
    }
    staged.sort_by_key(|s| s.seq_order);
    let batch_id = crate::short_id();
    let ts = now();
    let mut op_ids = Vec::new();
    app.db.with(|c| {
        for op in &staged {
            c.execute(
                "INSERT INTO notion_sync_ops (batch_id, direction, page_id, role, local_slug, summary, diff_preview, base_remote_hash, proposed_content, status, seq_order, created_at) VALUES (?, 'push', ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?)",
                params![batch_id, op.page_id, op.role, op.local_slug, op.summary, op.diff_preview, op.base_remote_hash, op.proposed_content, op.seq_order, ts],
            ).unwrap();
            op_ids.push(c.last_insert_rowid());
        }
    });

    let ordered_lines: Vec<String> = staged.iter().enumerate().map(|(i, s)| format!("{}. {}", i + 1, s.summary)).collect();
    if let Some(bot_id) = primary_bot_id(app) {
        let q = json!({
            "approval": true,
            "detached": true,
            "title": format!("Approve Notion Index-first sync ({} pages)", staged.len()),
            "detail": ordered_lines.join("\n"),
            "options": ["Approve sync", "Reject"],
            "notionSyncBatch": batch_id,
        });
        let m = app.post_card(&bot_id, &q);
        let _ = app.db.with(|c| c.execute("UPDATE notion_sync_ops SET card_message_id = ? WHERE batch_id = ?", params![m.id, batch_id]));
    }
    let first_pid = staged.first().map(|s| s.page_id.as_str()).unwrap_or("");
    log_event(app, op_ids.first().copied(), first_pid, "index", "propose", "pending", &format!("batch {batch_id} ({} ops)", staged.len()));
    Ok((batch_id, op_ids))
}

fn close_batch_card(app: &App, batch_id: &str, outcome: &str, opt_idx: usize) {
    let mid: Option<i64> = app.db.with(|c| {
        c.query_row("SELECT card_message_id FROM notion_sync_ops WHERE batch_id = ? AND card_message_id IS NOT NULL LIMIT 1", [batch_id], |r| r.get(0)).ok().flatten()
    });
    if let Some(id) = mid {
        if let Some(mut q) = app.db.message(id).and_then(|m| m.question) {
            if !q["picked"].is_number() {
                q["picked"] = json!(opt_idx);
                app.db.set_question(id, &q);
            }
        }
        waiting::close_for_message(app, id, outcome);
    }
}

fn check_op_conflict(c: &Connection, page_id: &str, base_hash: &str, force_resolve: bool) -> bool {
    if force_resolve {
        return false;
    }
    let cur: Option<(String, String)> = c
        .query_row("SELECT remote_hash, status FROM notion_sync_pages WHERE page_id = ?", [page_id], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional().unwrap_or(None);
    let Some((cur_remote, cur_status)) = cur else { return false };
    cur_status == "conflict"
        || (base_hash.is_empty() && !cur_remote.is_empty())
        || (!base_hash.is_empty() && cur_remote != base_hash)
}

fn apply_op_in_tx(c: &Connection, op_id: i64, force_resolve: bool) -> Result<Value, ApiError> {
    let op = c.query_row(&format!("SELECT {OP_COLS} FROM notion_sync_ops WHERE id = ?"), [op_id], |r| {
        Ok((
            r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?,
            r.get::<_, Option<String>>(5)?, r.get::<_, String>(8)?, r.get::<_, String>(9)?, r.get::<_, String>(10)?,
        ))
    }).optional().unwrap_or(None).ok_or_else(|| not_found("Notion sync operation not found."))?;
    let (id, batch_id, page_id, role, local_slug, base_hash, content, status) = op;
    if status != "pending" && !(force_resolve && status == "conflict") {
        return Err(ApiError(StatusCode::CONFLICT, format!("This sync step is already {status}.")));
    }
    if recall::looks_secret(&content) {
        return Err(bad("That looks like a password, key, or card number. Notion sync never sends those."));
    }
    let ts = now();
    if role != "index" {
        let has_synced_index: i64 = c.query_row("SELECT COUNT(*) FROM notion_sync_pages WHERE role = 'index' AND status = 'synced'", [], |r| r.get(0)).unwrap_or(0);
        let bad_index: i64 = c.query_row("SELECT COUNT(*) FROM notion_sync_pages WHERE role = 'index' AND status != 'synced'", [], |r| r.get(0)).unwrap_or(0);
        let non_applied_idx: i64 = c.query_row("SELECT COUNT(*) FROM notion_sync_ops WHERE batch_id = ? AND role = 'index' AND status != 'applied'", [&batch_id], |r| r.get(0)).unwrap_or(0);
        if has_synced_index == 0 || bad_index > 0 || non_applied_idx > 0 {
            let _ = c.execute(
                "INSERT INTO notion_sync_log (op_id, page_id, role, action, outcome, detail, at) VALUES (?, ?, ?, 'apply', 'blocked_index_first', 'Index page must be synced before writing sub-pages.', ?)",
                params![id, page_id, role, ts],
            );
            return Err(ApiError(StatusCode::CONFLICT, "Index page must be synced before writing sub-pages.".into()));
        }
    }
    if check_op_conflict(c, &page_id, &base_hash, force_resolve) {
        let _ = c.execute("UPDATE notion_sync_ops SET status = 'conflict' WHERE id = ?", [id]);
        let _ = c.execute("UPDATE notion_sync_pages SET status = 'conflict', updated_at = ? WHERE page_id = ?", params![ts, page_id]);
        let _ = c.execute(
            "INSERT INTO notion_sync_log (op_id, page_id, role, action, outcome, detail, at) VALUES (?, ?, ?, 'apply', 'conflict_blocked', 'Notion page changed since sync was proposed.', ?)",
            params![id, page_id, role, ts],
        );
        return Err(ApiError(StatusCode::CONFLICT, "Notion page changed since sync was proposed. Resolve conflict before applying.".into()));
    }

    let new_hash = sha256_hex(&content);
    let lr_hash: Option<String> = local_slug.as_deref().and_then(|slug| {
        c.query_row("SELECT content_hash FROM living_records WHERE slug = ?", [slug], |r| r.get(0)).optional().unwrap_or(None)
    });
    let sync_local_hash = lr_hash.unwrap_or_else(|| new_hash.clone());
    let title = content.lines().next().unwrap_or(&page_id).trim_start_matches('#').trim().chars().take(MAX_TITLE).collect::<String>();
    let _ = c.execute(
        "INSERT INTO notion_sync_pages (page_id, role, title, local_slug, remote_hash, local_hash, last_synced_hash, pending_remote_content, status, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, '', 'synced', ?) ON CONFLICT(page_id) DO UPDATE SET role=excluded.role, local_slug=COALESCE(excluded.local_slug, notion_sync_pages.local_slug), remote_hash=excluded.remote_hash, local_hash=excluded.local_hash, last_synced_hash=excluded.last_synced_hash, pending_remote_content='', status='synced', updated_at=excluded.updated_at",
        params![page_id, role, if title.is_empty() { page_id.clone() } else { title }, local_slug, new_hash, sync_local_hash, sync_local_hash, ts],
    );
    if let Some(ref slug) = local_slug {
        let _ = c.execute("UPDATE living_records SET notion_page_id = ? WHERE slug = ?", params![page_id, slug]);
    }
    let _ = c.execute("UPDATE notion_sync_ops SET status = 'applied', resolved_at = ? WHERE id = ?", params![ts, id]);
    let _ = c.execute(
        "INSERT INTO notion_sync_log (op_id, page_id, role, action, outcome, detail, at) VALUES (?, ?, ?, 'apply', 'ok', ?, ?)",
        params![id, page_id, role, format!("Synced in Index-first order ({role})"), ts],
    );
    Ok(json!({ "ok": true, "opId": id, "pageId": page_id, "role": role, "remoteHash": new_hash }))
}

pub(super) fn apply_op_internal(app: &App, op_id: i64, force_resolve: bool) -> Result<Value, ApiError> {
    app.db.with(|c| apply_op_in_tx(c, op_id, force_resolve))
}

pub(super) fn apply_batch_internal(app: &App, batch_id: &str) -> Result<Value, ApiError> {
    let applied = app.db.with(|c| {
        let mut s = c.prepare("SELECT id, page_id, role, base_remote_hash FROM notion_sync_ops WHERE batch_id = ? AND status = 'pending' ORDER BY seq_order ASC, id ASC").unwrap();
        let ops: Vec<(i64, String, String, String)> = s.query_map([batch_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().flatten().collect();
        if ops.is_empty() {
            return Err(not_found("No pending Notion sync steps in that batch."));
        }
        // Pre-flight every step in the batch before mutating any page so a subpage conflict never half-applies Index.
        for (id, page_id, role, base_hash) in &ops {
            if check_op_conflict(c, page_id, base_hash, false) {
                let ts = now();
                let _ = c.execute("UPDATE notion_sync_ops SET status = 'conflict' WHERE id = ?", [id]);
                let _ = c.execute("UPDATE notion_sync_pages SET status = 'conflict', updated_at = ? WHERE page_id = ?", params![ts, page_id]);
                let _ = c.execute(
                    "INSERT INTO notion_sync_log (op_id, page_id, role, action, outcome, detail, at) VALUES (?, ?, ?, 'apply', 'conflict_blocked', 'Notion page changed since sync was proposed.', ?)",
                    params![id, page_id, role, ts],
                );
                return Err(ApiError(StatusCode::CONFLICT, "Notion page changed since sync was proposed. Resolve conflict before applying.".into()));
            }
        }
        let tx = c.unchecked_transaction().map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not start Notion sync transaction.".into()))?;
        let mut applied = Vec::with_capacity(ops.len());
        for (id, _, _, _) in ops {
            applied.push(apply_op_in_tx(&tx, id, false)?);
        }
        tx.commit().map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not commit Notion sync transaction.".into()))?;
        Ok(applied)
    })?;
    close_batch_card(app, batch_id, "Approve sync", 0);
    Ok(json!({ "ok": true, "applied": applied }))
}

pub(super) fn reject_batch_internal(app: &App, batch_id: &str) -> Result<Value, ApiError> {
    let ts = now();
    let n = app.db.with(|c| c.execute("UPDATE notion_sync_ops SET status = 'rejected', resolved_at = ? WHERE batch_id = ? AND status IN ('pending','conflict')", params![ts, batch_id]).unwrap_or(0));
    if n == 0 {
        return Err(not_found("No pending Notion sync steps in that batch."));
    }
    close_batch_card(app, batch_id, "Reject", 1);
    log_event(app, None, batch_id, "index", "reject", "rejected", "Owner rejected proposed sync.");
    Ok(json!({ "ok": true, "rejected": n }))
}

pub(super) fn resolve_conflict_card(app: &App, pid: &str, answer: &str) -> Result<(), ApiError> {
    let row: Option<(String, String, Option<String>, String, String)> = app.db.with(|c| {
        c.query_row(
            "SELECT role, title, local_slug, remote_hash, pending_remote_content FROM notion_sync_pages WHERE page_id = ?",
            [pid],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        ).optional().unwrap_or(None)
    });
    let Some((role, title, local_slug, remote_hash, pending)) = row else { return Ok(()) };
    if answer == "Keep Notion" {
        if !pending.is_empty() {
            mirror_notion_note(app, pid, &role, &title, &pending);
        }
        let _ = app.db.with(|c| {
            c.execute(
                "UPDATE notion_sync_pages SET local_hash = remote_hash, last_synced_hash = remote_hash, pending_remote_content = '', status = 'synced', updated_at = ? WHERE page_id = ?",
                params![now(), pid],
            )
        });
        log_event(app, None, pid, &role, "resolve", "kept_notion", "Owner kept Notion version.");
        return Ok(());
    }
    if answer == "Keep local (queue sync)" {
        let local_content = local_slug.as_deref().and_then(|slug| {
            living_memory::list_for_slugs(app, &[slug.to_string()]).into_iter().next().map(|rec| {
                format!("# {}\n\n{}\n\n{}", rec["title"].as_str().unwrap_or(&title), rec["summary"].as_str().unwrap_or(""), rec["rationale"].as_str().unwrap_or("")).trim().to_string()
            })
        }).or_else(|| {
            notes::real_path(app, &mirror_rel(&title, pid)).ok().and_then(|p| std::fs::read_to_string(p).ok())
        }).unwrap_or_else(|| format!("# {title}\n\nLocal resolution snapshot."));
        let _ = app.db.with(|c| {
            c.execute("UPDATE notion_sync_pages SET pending_remote_content = '', status = 'local_dirty', updated_at = ? WHERE page_id = ?", params![now(), pid])
        });
        let mut staged = Vec::new();
        if role != "index" {
            let idx: Option<(String, String)> = app.db.with(|c| c.query_row("SELECT page_id, remote_hash FROM notion_sync_pages WHERE role = 'index' ORDER BY updated_at DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?))).optional().unwrap_or(None));
            if let Some((idx_pid, idx_hash)) = idx {
                staged.push(StagedOp {
                    page_id: idx_pid, role: "index", local_slug: None,
                    summary: "[index] Confirm Index before local conflict sync".into(),
                    diff_preview: clip(&title, 200), base_remote_hash: idx_hash,
                    proposed_content: format!("# Org Shared Memory Index\n\nSynced update for {title}"), seq_order: 1,
                });
            }
        }
        let seq = if role == "index" { 1 } else if role == "current_state" { 2 } else { 3 };
        let static_role = if role == "index" { "index" } else if role == "current_state" { "current_state" } else { "subpage" };
        staged.push(StagedOp {
            page_id: pid.to_string(), role: static_role, local_slug,
            summary: format!("[{static_role}] {title}"), diff_preview: clip(&local_content, 200),
            base_remote_hash: remote_hash, proposed_content: local_content, seq_order: seq,
        });
        let _ = stage_batch(app, staged);
        log_event(app, None, pid, &role, "resolve", "queued_local", "Queued Index-first sync for local version.");
    }
    Ok(())
}

pub(super) async fn apply_op_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<i64>, body: Option<Json<Value>>) -> Res {
    user_only(caller)?;
    let force = body.and_then(|Json(v)| v["forceResolve"].as_bool()).unwrap_or(false);
    Ok(Json(apply_op_internal(&app, id, force)?))
}

pub(super) async fn reject_op_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<i64>) -> Res {
    user_only(caller)?;
    let row: Option<(String, String, String)> = app.db.with(|c| {
        c.query_row("SELECT batch_id, page_id, role FROM notion_sync_ops WHERE id = ? AND status IN ('pending','conflict')", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().unwrap_or(None)
    });
    let Some((batch_id, page_id, role)) = row else { return Err(not_found("Pending Notion sync step not found.")) };
    let remaining: i64 = app.db.with(|c| {
        let _ = c.execute("UPDATE notion_sync_ops SET status = 'rejected', resolved_at = ? WHERE id = ?", params![now(), id]);
        c.query_row("SELECT COUNT(*) FROM notion_sync_ops WHERE batch_id = ? AND status IN ('pending','conflict')", [&batch_id], |r| r.get(0)).unwrap_or(0)
    });
    if remaining == 0 {
        close_batch_card(&app, &batch_id, "Reject", 1);
    }
    log_event(&app, Some(id), &page_id, &role, "reject", "rejected", "Rejected by owner.");
    Ok(Json(json!({ "ok": true })))
}

pub(super) async fn approve_batch_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(batch_id): UrlPath<String>) -> Res {
    user_only(caller)?;
    Ok(Json(apply_batch_internal(&app, &batch_id)?))
}

pub(super) async fn reject_batch_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(batch_id): UrlPath<String>) -> Res {
    user_only(caller)?;
    Ok(Json(reject_batch_internal(&app, &batch_id)?))
}
