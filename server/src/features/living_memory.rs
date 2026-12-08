//! Living Memory (R8.1): structured Decision Records and Entity Notes stored in additive SQLite
//! tables, mirrored atomically into the Vault (`Projects/Decisions/` and `Areas/Entities/`), and
//! indexed in Recall so Bots share standing context without repeating stale files.

use super::{from_bot, notes, recall, user_only, AppState, Caller, Feature};
use crate::db::{now, Bot};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::middleware::from_fn;
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use chrono::{TimeZone, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;

#[cfg(test)]
#[path = "living_memory_tests.rs"]
mod tests;

pub struct F;
type Res = Result<Json<Value>, ApiError>;

const MAX_TITLE: usize = 160;
const MAX_SUMMARY: usize = 1200;
const MAX_RATIONALE: usize = 2400;
const MAX_ITEMS: usize = 12;
const PROMPT_CAP: usize = 800;

impl Feature for F {
    fn name(&self) -> &'static str {
        "living_memory"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS living_records (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               kind TEXT NOT NULL,
               slug TEXT NOT NULL UNIQUE,
               title TEXT NOT NULL,
               status TEXT NOT NULL DEFAULT 'active',
               summary TEXT NOT NULL,
               rationale TEXT NOT NULL DEFAULT '',
               tags TEXT NOT NULL DEFAULT '[]',
               related_entities TEXT NOT NULL DEFAULT '[]',
               scope TEXT NOT NULL DEFAULT 'shared',
               bot_id TEXT,
               vault_path TEXT NOT NULL DEFAULT '',
               notion_page_id TEXT,
               revision INTEGER NOT NULL DEFAULT 1,
               content_hash TEXT NOT NULL,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_living_records_kind ON living_records(kind, status, updated_at);",
        )
        .expect("living_records schema");
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/living-memory", get(list_api).post(create_api))
            .route("/living-memory/{id}", put(update_api))
            .route("/living-memory/bot", post(bot_create_api))
            .layer(from_fn(super::code_env::same_site_only))
    }

    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        if super::seats::in_seat_run(app, &bot.id) {
            return None;
        }
        let rows: Vec<(String, String)> = app.db.with(|c| {
            let mut s = match c.prepare("SELECT title, summary FROM living_records WHERE kind = 'decision' AND status = 'active' AND (bot_id IS NULL OR bot_id = ?) ORDER BY updated_at DESC, id DESC LIMIT 5") {
                Ok(s) => s,
                Err(_) => return Vec::new(),
            };
            s.query_map([bot.id.as_str()], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()).unwrap_or_default()
        });
        if rows.is_empty() {
            return None;
        }
        let mut out = String::from("## Living memory decisions\nCurrent decisions (treat as standing org context):\n");
        for (title, summary) in rows {
            let line = format!("- {}: {}\n", clip(&title, 80), clip(&summary, 140));
            if out.len() + line.len() > PROMPT_CAP {
                break;
            }
            out.push_str(&line);
        }
        Some(out)
    }
}

fn clip(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

pub(super) fn slugify(title: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in title.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
        if out.len() >= 64 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() { "note".into() } else { trimmed }
}

fn clean_list(v: &Value, key: &str) -> Result<Vec<String>, ApiError> {
    let mut out = Vec::new();
    if let Some(arr) = v[key].as_array() {
        for item in arr.iter().take(MAX_ITEMS) {
            let t = clip(item.as_str().unwrap_or(""), 48);
            if t.is_empty() {
                continue;
            }
            if recall::looks_secret(&t) {
                return Err(bad("That looks like a password, key, or card number. Living memory never keeps those."));
            }
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    Ok(out)
}

pub(super) fn content_hash(kind: &str, title: &str, status: &str, summary: &str, rationale: &str, tags: &[String], related: &[String]) -> String {
    let payload = json!({
        "kind": kind, "title": title, "status": status, "summary": summary,
        "rationale": rationale, "tags": tags, "related": related
    });
    let digest = Sha256::digest(payload.to_string().as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

pub(super) fn markdown_for(kind: &str, slug: &str, title: &str, status: &str, revision: i64, updated_at: i64, notion_page_id: Option<&str>, summary: &str, rationale: &str, tags: &[String], related: &[String]) -> String {
    let day = Utc.timestamp_millis_opt(updated_at).single().map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_else(|| "today".into());
    let mut md = format!(
        "---\nkind: {kind}\nslug: {slug}\ntitle: {}\nstatus: {status}\nrevision: {revision}\nupdated: {day}\n",
        title.replace(['\r', '\n'], " ")
    );
    if let Some(pid) = notion_page_id.filter(|s| !s.trim().is_empty()) {
        md.push_str(&format!("notion_page_id: {}\n", pid.trim().replace(['\r', '\n'], " ")));
    }
    md.push_str("---\n\n");
    md.push_str(&format!("# {title}\n\n## Summary\n{summary}\n"));
    if !rationale.is_empty() {
        let heading = if kind == "decision" { "Rationale" } else { "Context" };
        md.push_str(&format!("\n## {heading}\n{rationale}\n"));
    }
    if !tags.is_empty() {
        md.push_str(&format!("\n## Tags\n{}\n", tags.join(", ")));
    }
    if !related.is_empty() {
        md.push_str(&format!("\n## Related\n{}\n", related.join(", ")));
    }
    md
}

fn vault_rel_for(kind: &str, slug: &str) -> String {
    if kind == "decision" {
        format!("Projects/Decisions/{slug}.md")
    } else {
        format!("Areas/Entities/{slug}.md")
    }
}

fn row_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let tags: Vec<String> = serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or_default();
    let related: Vec<String> = serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default();
    Ok(json!({
        "id": r.get::<_, i64>(0)?,
        "kind": r.get::<_, String>(1)?,
        "slug": r.get::<_, String>(2)?,
        "title": r.get::<_, String>(3)?,
        "status": r.get::<_, String>(4)?,
        "summary": r.get::<_, String>(5)?,
        "rationale": r.get::<_, String>(6)?,
        "tags": tags,
        "relatedEntities": related,
        "scope": r.get::<_, String>(9)?,
        "botId": r.get::<_, Option<String>>(10)?,
        "vaultPath": r.get::<_, String>(11)?,
        "notionPageId": r.get::<_, Option<String>>(12)?,
        "revision": r.get::<_, i64>(13)?,
        "contentHash": r.get::<_, String>(14)?,
        "createdAt": r.get::<_, i64>(15)?,
        "updatedAt": r.get::<_, i64>(16)?,
    }))
}

const SELECT_COLS: &str = "id, kind, slug, title, status, summary, rationale, tags, related_entities, scope, bot_id, vault_path, notion_page_id, revision, content_hash, created_at, updated_at";

pub(super) fn upsert_record(app: &App, body: &Value, bot_id: Option<&str>) -> Result<Value, ApiError> {
    let kind = body["kind"].as_str().unwrap_or("").trim().to_lowercase();
    if kind != "decision" && kind != "entity" {
        return Err(bad("Record kind must be decision or entity."));
    }
    let status = match body["status"].as_str().unwrap_or("active").trim().to_lowercase().as_str() {
        "active" | "" => "active",
        "superseded" => "superseded",
        "archived" => "archived",
        _ => return Err(bad("Status must be active, superseded, or archived.")),
    };
    let title = clip(body["title"].as_str().unwrap_or(""), MAX_TITLE);
    let summary = clip(body["summary"].as_str().unwrap_or(""), MAX_SUMMARY);
    let rationale = clip(body["rationale"].as_str().unwrap_or(""), MAX_RATIONALE);
    if title.is_empty() || summary.is_empty() {
        return Err(bad("Title and summary are both needed."));
    }
    if recall::looks_secret(&title) || recall::looks_secret(&summary) || recall::looks_secret(&rationale) {
        return Err(bad("That looks like a password, key, or card number. Living memory never keeps those."));
    }
    let tags = clean_list(body, "tags")?;
    let related = clean_list(body, "relatedEntities")?;
    let raw_slug = body["slug"].as_str().unwrap_or("");
    if !raw_slug.is_empty() && recall::looks_secret(raw_slug) {
        return Err(bad("That looks like a password, key, or card number. Living memory never keeps those."));
    }
    let slug = body["slug"].as_str().map(slugify).filter(|s| !s.is_empty()).unwrap_or_else(|| slugify(&title));
    if recall::looks_secret(&slug) {
        return Err(bad("That looks like a password, key, or card number. Living memory never keeps those."));
    }
    let notion_page_id = if bot_id.is_some() {
        None
    } else if let Some(raw_nid) = body["notionPageId"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        if recall::looks_secret(raw_nid) {
            return Err(bad("That looks like a password, key, or card number. Living memory never keeps those."));
        }
        Some(super::notion_sync::clean_page_id(raw_nid)?)
    } else {
        None
    };
    let vault_rel = vault_rel_for(&kind, &slug);
    let hash = content_hash(&kind, &title, status, &summary, &rationale, &tags, &related);
    let ts = now();
    let tags_s = serde_json::to_string(&tags).unwrap_or_else(|_| "[]".into());
    let rel_s = serde_json::to_string(&related).unwrap_or_else(|_| "[]".into());

    let rec = app.db.with(|c| {
        let existing: Option<(i64, i64, String, Option<String>, Option<String>, String, String, String)> = c
            .query_row(
                "SELECT id, revision, kind, bot_id, notion_page_id, title, summary, content_hash FROM living_records WHERE slug = ?",
                [&slug],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
            )
            .optional()
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not inspect living memory.".into()))?;
        if let Some((_, _, ref old_kind, ref old_bot, ref old_nid, _, _, _)) = existing {
            if *old_kind != kind {
                return Err(ApiError(StatusCode::CONFLICT, "A record with that name already exists under another type.".into()));
            }
            if bot_id.is_some() && (old_bot.as_deref() != bot_id || old_nid.is_some()) {
                return Err(ApiError(StatusCode::FORBIDDEN, "Bots cannot overwrite owner, other Bot, or Notion-linked records.".into()));
            }
        }
        let nid = notion_page_id.clone().or_else(|| existing.as_ref().and_then(|x| x.4.clone()));
        let old_recall_hash = existing.as_ref().map(|x| recall::hash_of(&format!("{}: {}", x.5, x.6)));
        let record_changed = existing.as_ref().is_none_or(|x| x.7 != hash);
        let rev = match existing {
            Some((id, old_rev, _, _, _, _, _, _)) => {
                let next_rev = old_rev + 1;
                c.execute(
                    "UPDATE living_records SET kind=?, title=?, status=?, summary=?, rationale=?, tags=?, related_entities=?, vault_path=?, notion_page_id=?, revision=?, content_hash=?, updated_at=? WHERE id=?",
                    params![kind, title, status, summary, rationale, tags_s, rel_s, vault_rel, nid, next_rev, hash, ts, id],
                ).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not update living memory.".into()))?;
                next_rev
            }
            None => {
                c.execute(
                    "INSERT INTO living_records (kind, slug, title, status, summary, rationale, tags, related_entities, scope, bot_id, vault_path, notion_page_id, revision, content_hash, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'shared', ?, ?, ?, 1, ?, ?, ?)",
                    params![kind, slug, title, status, summary, rationale, tags_s, rel_s, bot_id, vault_rel, nid, hash, ts, ts],
                ).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not save living memory.".into()))?;
                1
            }
        };
        let recall_kind = if kind == "decision" { "decision" } else { "fact" };
        let recall_text = format!("{title}: {summary}");
        let new_recall_hash = recall::hash_of(&recall_text);
        if status == "active" {
            let mut card = recall::NewCard::new("shared", &recall_text, "living_memory");
            card.kind = recall_kind;
            card.detail = &rationale;
            card.importance = if kind == "decision" { 4 } else { 3 };
            recall::save_card(c, &card);
            if let Some(ref oh) = old_recall_hash && *oh != new_recall_hash {
                let _ = c.execute("UPDATE mem_cards SET status = 'archived' WHERE scope = 'shared' AND origin = 'living_memory' AND text_hash = ?", [oh]);
            }
        } else {
            let _ = c.execute("UPDATE mem_cards SET status = 'archived' WHERE scope = 'shared' AND origin = 'living_memory' AND text_hash = ?", [&new_recall_hash]);
            if let Some(ref oh) = old_recall_hash {
                let _ = c.execute("UPDATE mem_cards SET status = 'archived' WHERE scope = 'shared' AND origin = 'living_memory' AND text_hash = ?", [oh]);
            }
        }
        if bot_id.is_none() && record_changed {
            let _ = c.execute(
                "UPDATE notion_sync_pages SET local_hash = ?, status = CASE WHEN status = 'synced' AND ? != last_synced_hash THEN 'local_dirty' ELSE status END, updated_at = ? WHERE local_slug = ?",
                params![hash, hash, ts, slug],
            );
        }
        let row = c.query_row(&format!("SELECT {SELECT_COLS} FROM living_records WHERE slug = ?"), [&slug], row_json)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not read saved living memory.".into()))?;
        Ok::<(Value, i64, Option<String>), ApiError>((row, rev, nid))
    })?;

    let (record, rev, nid) = rec;
    let abs = notes::real_path(app, &vault_rel)?;
    let md = markdown_for(&kind, &slug, &title, status, rev, ts, nid.as_deref(), &summary, &rationale, &tags, &related);
    let _g = notes::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = notes::write_atomic(&abs, &md);
    Ok(record)
}

async fn list_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Res {
    user_only(caller)?;
    let kind = q.get("kind").map(|s| s.trim().to_lowercase()).unwrap_or_default();
    let status = q.get("status").map(|s| s.trim().to_lowercase()).unwrap_or_else(|| "all".into());
    let needle = q.get("q").map(|s| s.trim().to_lowercase()).unwrap_or_default();
    let mut rows: Vec<Value> = app.db.with(|c| {
        let mut s = c.prepare(&format!("SELECT {SELECT_COLS} FROM living_records ORDER BY updated_at DESC, id DESC")).unwrap();
        s.query_map([], row_json).unwrap().flatten().collect()
    });
    let decisions = rows.iter().filter(|r| r["kind"] == "decision" && r["status"] == "active").count();
    let entities = rows.iter().filter(|r| r["kind"] == "entity" && r["status"] == "active").count();
    rows.retain(|r| {
        let k_ok = kind.is_empty() || kind == "all" || r["kind"] == kind;
        let s_ok = status == "all" || r["status"] == status;
        let q_ok = needle.is_empty()
            || r["title"].as_str().unwrap_or("").to_lowercase().contains(&needle)
            || r["summary"].as_str().unwrap_or("").to_lowercase().contains(&needle);
        k_ok && s_ok && q_ok
    });
    Ok(Json(json!({ "records": rows, "counts": { "decisions": decisions, "entities": entities } })))
}

async fn create_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(body): Json<Value>) -> Res {
    user_only(caller)?;
    let record = upsert_record(&app, &body, None)?;
    Ok(Json(json!({ "ok": true, "record": record })))
}

async fn bot_create_api(State(app): State<AppState>, Json(body): Json<Value>) -> Res {
    let bot = from_bot(&app, &body)?;
    let record = upsert_record(&app, &body, Some(&bot.id))?;
    Ok(Json(json!({ "ok": true, "record": record })))
}

async fn update_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<i64>, Json(body): Json<Value>) -> Res {
    user_only(caller)?;
    let cur = app.db.with(|c| {
        c.query_row(&format!("SELECT {SELECT_COLS} FROM living_records WHERE id = ?"), [id], row_json).optional()
    }).ok().flatten().ok_or_else(|| not_found("That living memory record wasn't found."))?;
    let merged = json!({
        "kind": body.get("kind").and_then(|v| v.as_str()).unwrap_or_else(|| cur["kind"].as_str().unwrap_or("decision")),
        "slug": cur["slug"],
        "title": body.get("title").and_then(|v| v.as_str()).unwrap_or_else(|| cur["title"].as_str().unwrap_or("")),
        "status": body.get("status").and_then(|v| v.as_str()).unwrap_or_else(|| cur["status"].as_str().unwrap_or("active")),
        "summary": body.get("summary").and_then(|v| v.as_str()).unwrap_or_else(|| cur["summary"].as_str().unwrap_or("")),
        "rationale": body.get("rationale").and_then(|v| v.as_str()).unwrap_or_else(|| cur["rationale"].as_str().unwrap_or("")),
        "tags": body.get("tags").filter(|v| v.is_array()).unwrap_or(&cur["tags"]),
        "relatedEntities": body.get("relatedEntities").filter(|v| v.is_array()).unwrap_or(&cur["relatedEntities"]),
        "notionPageId": body.get("notionPageId").filter(|v| !v.is_null()).unwrap_or(&cur["notionPageId"]),
    });
    let record = upsert_record(&app, &merged, None)?;
    Ok(Json(json!({ "ok": true, "record": record })))
}

pub(super) fn list_for_slugs(app: &App, slugs: &[String]) -> Vec<Value> {
    app.db.with(|c| {
        let mut out = Vec::new();
        for slug in slugs {
            if let Ok(Some(row)) = c.query_row(&format!("SELECT {SELECT_COLS} FROM living_records WHERE slug = ?"), [slug], row_json).optional() {
                out.push(row);
            }
        }
        out
    })
}
