//! Self-Improving Playbooks from Repeated Owner Edits (R8.2).
//!
//! Tracks owner corrections from edited drafts, edited Bot memory lines, or direct feedback.
//! After 2 matching corrections on the same topic/style pattern for a Bot, surfaces ONE concise
//! 5-line **Playbook rule proposal** card in Today with one-tap **Promote rule** / **Dismiss**.
//! Active rules inject cleanly into `Feature::prompt`, mirror atomically to `Bots/<folder>/Playbook.md`,
//! and support non-destructive one-tap **Undo** (`status = 'undone'`).

use super::{recall, user_only, waiting, AppState, Caller, Feature};
use crate::db::{now, Bot, Message};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::middleware::from_fn;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;

#[path = "playbooks_classify.rs"]
mod classify;
#[cfg(test)]
#[path = "playbooks_tests.rs"]
mod tests;

use classify::{classify_edit, clip, mirror_playbook_md, summarize_edit, MAX_RULE};

pub struct F;
type Res = Result<Json<Value>, ApiError>;

const MAX_ACTIVE_PROMPT: usize = 20;

impl Feature for F {
    fn name(&self) -> &'static str {
        "playbooks"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS playbook_edits (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               bot_id TEXT NOT NULL,
               source TEXT NOT NULL,
               topic_key TEXT NOT NULL,
               before_text TEXT NOT NULL,
               after_text TEXT NOT NULL,
               summary TEXT NOT NULL,
               proposal_id INTEGER,
               created_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_playbook_edits_bot_topic ON playbook_edits(bot_id, topic_key, proposal_id);
             CREATE TABLE IF NOT EXISTS playbook_rules (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               bot_id TEXT NOT NULL,
               topic_key TEXT NOT NULL,
               title TEXT NOT NULL,
               rule_text TEXT NOT NULL,
               example_1 TEXT NOT NULL DEFAULT '',
               example_2 TEXT NOT NULL DEFAULT '',
               status TEXT NOT NULL DEFAULT 'proposed',
               card_message_id INTEGER,
               created_at INTEGER NOT NULL,
               promoted_at INTEGER,
               undone_at INTEGER
             );
             CREATE INDEX IF NOT EXISTS idx_playbook_rules_bot_status ON playbook_rules(bot_id, status);",
        )
        .expect("playbooks schema");
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/playbooks", get(list_api))
            .route("/playbooks/corrections", post(correction_api))
            .route("/playbooks/rules/{id}/promote", post(promote_api))
            .route("/playbooks/rules/{id}/undo", post(undo_api))
            .route("/playbooks/rules/{id}/dismiss", post(dismiss_api))
            .layer(from_fn(super::code_env::same_site_only))
    }

    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        let rules: Vec<String> = app.db.with(|c| {
            let mut s = match c.prepare("SELECT rule_text FROM playbook_rules WHERE bot_id = ? AND status = 'active' ORDER BY promoted_at ASC, id ASC LIMIT ?") {
                Ok(s) => s,
                Err(_) => return Vec::new(),
            };
            s.query_map(params![bot.id, MAX_ACTIVE_PROMPT as i64], |r| r.get::<_, String>(0)).map(|m| m.flatten().collect()).unwrap_or_default()
        });
        if rules.is_empty() {
            return None;
        }
        let mut out = String::from("## Playbook rules (owner-approved)\nFollow these rules learned from your owner's edits:\n");
        for r in rules {
            out.push_str(&format!("- {}\n", clip(&r, MAX_RULE)));
        }
        Some(out)
    }

    fn on_card_answered(&self, app: &App, m: &Message, answer: &str) {
        let Some((id, status)) = app.db.with(|c| {
            c.query_row("SELECT id, status FROM playbook_rules WHERE card_message_id = ?", [m.id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                .optional().unwrap_or(None)
        }) else { return };
        if status != "proposed" {
            return;
        }
        if answer == "Promote rule" {
            let _ = promote_rule_internal(app, id, None);
        } else {
            let _ = dismiss_rule_internal(app, id);
        }
    }
}

fn rule_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?,
        "botId": r.get::<_, String>(1)?,
        "topicKey": r.get::<_, String>(2)?,
        "title": r.get::<_, String>(3)?,
        "ruleText": r.get::<_, String>(4)?,
        "example1": r.get::<_, String>(5)?,
        "example2": r.get::<_, String>(6)?,
        "status": r.get::<_, String>(7)?,
        "cardMessageId": r.get::<_, Option<i64>>(8)?,
        "createdAt": r.get::<_, i64>(9)?,
        "promotedAt": r.get::<_, Option<i64>>(10)?,
        "undoneAt": r.get::<_, Option<i64>>(11)?,
    }))
}

const RULE_COLS: &str = "id, bot_id, topic_key, title, rule_text, example_1, example_2, status, card_message_id, created_at, promoted_at, undone_at";

pub fn record_owner_edit(
    app: &App, bot_id: &str, source: &str, before: &str, after: &str, explicit_topic: Option<&str>, rule_hint: Option<&str>,
) -> Option<(i64, Option<Value>)> {
    let b = before.trim();
    let a = after.trim();
    if b.is_empty() || a.is_empty() || b == a {
        return None;
    }
    if recall::looks_secret(b)
        || recall::looks_secret(a)
        || explicit_topic.is_some_and(recall::looks_secret)
        || rule_hint.is_some_and(recall::looks_secret)
    {
        return None;
    }
    let bot = app.db.bot(bot_id)?;
    let (topic_key, topic_label, rule_text) = classify_edit(b, a, explicit_topic, rule_hint);
    if recall::looks_secret(&rule_text) {
        return None;
    }
    let summary = summarize_edit(b, a);
    let ts = now();

    let edit_id: i64 = app.db.with(|c| {
        c.execute(
            "INSERT INTO playbook_edits (bot_id, source, topic_key, before_text, after_text, summary, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![bot_id, source, topic_key, clip(b, 800), clip(a, 800), summary, ts],
        ).unwrap();
        c.last_insert_rowid()
    });

    let open_rule_exists: bool = app.db.with(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM playbook_rules WHERE bot_id = ? AND topic_key = ? AND status IN ('proposed', 'active')",
            params![bot_id, topic_key],
            |r| r.get::<_, i64>(0),
        ).unwrap_or(0) > 0
    });
    if open_rule_exists {
        return Some((edit_id, None));
    }

    let pairs: Vec<(i64, String)> = app.db.with(|c| {
        let mut s = c.prepare("SELECT id, summary FROM playbook_edits WHERE bot_id = ? AND topic_key = ? AND proposal_id IS NULL ORDER BY id DESC LIMIT 2").unwrap();
        s.query_map(params![bot_id, topic_key], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect()
    });
    if pairs.len() < 2 {
        return Some((edit_id, None));
    }

    let (id2, s2) = &pairs[0];
    let (id1, s1) = &pairs[1];
    let title = format!("Playbook rule proposal for {}", bot.name);
    let rule_id: i64 = app.db.with(|c| {
        c.execute(
            "INSERT INTO playbook_rules (bot_id, topic_key, title, rule_text, example_1, example_2, status, created_at) VALUES (?, ?, ?, ?, ?, ?, 'proposed', ?)",
            params![bot_id, topic_key, title, rule_text, s1, s2, ts],
        ).unwrap();
        let rid = c.last_insert_rowid();
        let _ = c.execute("UPDATE playbook_edits SET proposal_id = ? WHERE id IN (?, ?)", params![rid, id1, id2]);
        rid
    });

    // Concise 5-line Playbook rule proposal card in Today.
    let detail = format!(
        "Pattern: {topic_label}\nEdit 1: {}\nEdit 2: {}\nRule: {rule_text}\nUndo anytime in Memory.",
        clip(s1, 70), clip(s2, 70),
    );
    let q = json!({
        "title": title,
        "detail": detail,
        "options": ["Promote rule", "Dismiss"],
        "playbook": true,
        "playbookRuleId": rule_id,
    });
    let card = app.post_card(bot_id, &q);
    let _ = app.db.with(|c| c.execute("UPDATE playbook_rules SET card_message_id = ? WHERE id = ?", params![card.id, rule_id]));
    let proposal = app.db.with(|c| c.query_row(&format!("SELECT {RULE_COLS} FROM playbook_rules WHERE id = ?"), [rule_id], rule_json).ok());
    Some((edit_id, proposal))
}

fn close_rule_card(app: &App, mid: Option<i64>, label: &str, opt_idx: usize, keep_picked: bool) {
    let Some(id) = mid else { return };
    if let Some(mut q) = app.db.message(id).and_then(|m| m.question) {
        if !(keep_picked && q["picked"].is_number()) {
            q["picked"] = json!(opt_idx);
            app.db.set_question(id, &q);
        }
    }
    waiting::close_for_message(app, id, label);
}

pub(super) fn promote_rule_internal(app: &App, rule_id: i64, edited_text: Option<&str>) -> Result<Value, ApiError> {
    let (bot_id, cur_text, mid): (String, String, Option<i64>) = app.db.with(|c| {
        c.query_row("SELECT bot_id, rule_text, card_message_id FROM playbook_rules WHERE id = ?", [rule_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional().unwrap_or(None)
    }).ok_or_else(|| not_found("Playbook rule not found."))?;
    let next_text = match edited_text.map(|t| clip(t, MAX_RULE)).filter(|t| !t.is_empty()) {
        Some(t) => {
            if recall::looks_secret(&t) {
                return Err(bad("That looks like a password, key, or card number. Playbooks never keep those."));
            }
            t
        }
        None => cur_text,
    };
    let ts = now();
    app.db.with(|c| {
        c.execute("UPDATE playbook_rules SET rule_text = ?, status = 'active', promoted_at = ?, undone_at = NULL WHERE id = ?", params![next_text, ts, rule_id])
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not promote Playbook rule.".into()))
    })?;
    mirror_playbook_md(app, &bot_id);
    close_rule_card(app, mid, "Promote rule", 0, false);
    if let Some(bot) = app.db.bot(&bot_id) {
        super::activity::log(app, Some(&bot_id), "playbook", &format!("Promoted Playbook rule for {}", bot.name), None, Some(&rule_id.to_string()));
    }
    let row = app.db.with(|c| c.query_row(&format!("SELECT {RULE_COLS} FROM playbook_rules WHERE id = ?"), [rule_id], rule_json).unwrap());
    Ok(row)
}

pub(super) fn undo_rule_internal(app: &App, rule_id: i64) -> Result<Value, ApiError> {
    let (bot_id, mid): (String, Option<i64>) = app.db.with(|c| {
        c.query_row("SELECT bot_id, card_message_id FROM playbook_rules WHERE id = ?", [rule_id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional().unwrap_or(None)
    }).ok_or_else(|| not_found("Playbook rule not found."))?;
    let ts = now();
    app.db.with(|c| {
        c.execute("UPDATE playbook_rules SET status = 'undone', undone_at = ? WHERE id = ?", params![ts, rule_id])
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not undo Playbook rule.".into()))
    })?;
    mirror_playbook_md(app, &bot_id);
    close_rule_card(app, mid, "Dismiss", 1, true);
    if let Some(bot) = app.db.bot(&bot_id) {
        super::activity::log(app, Some(&bot_id), "playbook", &format!("Undid Playbook rule for {}", bot.name), None, Some(&rule_id.to_string()));
    }
    let row = app.db.with(|c| c.query_row(&format!("SELECT {RULE_COLS} FROM playbook_rules WHERE id = ?"), [rule_id], rule_json).unwrap());
    Ok(row)
}

fn dismiss_rule_internal(app: &App, rule_id: i64) -> Result<Value, ApiError> {
    let mid: Option<i64> = app.db.with(|c| c.query_row("SELECT card_message_id FROM playbook_rules WHERE id = ?", [rule_id], |r| r.get(0)).optional().unwrap_or(None));
    let n = app.db.with(|c| c.execute("UPDATE playbook_rules SET status = 'dismissed' WHERE id = ?", [rule_id]).unwrap_or(0));
    if n == 0 {
        return Err(not_found("Playbook rule not found."));
    }
    close_rule_card(app, mid, "Dismiss", 1, false);
    Ok(json!({ "ok": true, "id": rule_id }))
}

async fn list_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Res {
    user_only(caller)?;
    let bot_id = q.get("botId").map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let (rules, edits_count) = app.db.with(|c| {
        let mut out = Vec::new();
        match bot_id {
            Some(ref bid) => {
                let mut s = c.prepare(&format!("SELECT {RULE_COLS} FROM playbook_rules WHERE bot_id = ? ORDER BY id DESC")).unwrap();
                out.extend(s.query_map([bid], rule_json).unwrap().flatten());
                let cnt: i64 = c.query_row("SELECT COUNT(*) FROM playbook_edits WHERE bot_id = ?", [bid], |r| r.get(0)).unwrap_or(0);
                (out, cnt)
            }
            None => {
                let mut s = c.prepare(&format!("SELECT {RULE_COLS} FROM playbook_rules ORDER BY id DESC LIMIT 100")).unwrap();
                out.extend(s.query_map([], rule_json).unwrap().flatten());
                let cnt: i64 = c.query_row("SELECT COUNT(*) FROM playbook_edits", [], |r| r.get(0)).unwrap_or(0);
                (out, cnt)
            }
        }
    });
    Ok(Json(json!({ "rules": rules, "editsCount": edits_count })))
}

async fn correction_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(body): Json<Value>) -> Res {
    user_only(caller)?;
    let bot_id = body["botId"].as_str().unwrap_or("").trim();
    if bot_id.is_empty() || app.db.bot(bot_id).is_none() {
        return Err(bad("Choose a valid Bot."));
    }
    let before = body["before"].as_str().unwrap_or("");
    let after = body["after"].as_str().unwrap_or("");
    let source = body["source"].as_str().unwrap_or("owner");
    if recall::looks_secret(before)
        || recall::looks_secret(after)
        || body["topic"].as_str().is_some_and(recall::looks_secret)
        || body["ruleHint"].as_str().is_some_and(recall::looks_secret)
    {
        return Err(bad("That looks like a password, key, or card number. Playbooks never keep those."));
    }
    let Some((edit_id, proposal)) = record_owner_edit(&app, bot_id, source, before, after, body["topic"].as_str(), body["ruleHint"].as_str()) else {
        return Err(bad("Give both before and after text with an actual change."));
    };
    Ok(Json(json!({ "ok": true, "editId": edit_id, "proposal": proposal })))
}

async fn promote_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<i64>, body: Option<Json<Value>>) -> Res {
    user_only(caller)?;
    let rule = promote_rule_internal(&app, id, body.and_then(|Json(v)| v["ruleText"].as_str().map(String::from)).as_deref())?;
    Ok(Json(json!({ "ok": true, "rule": rule })))
}

async fn undo_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<i64>) -> Res {
    user_only(caller)?;
    let rule = undo_rule_internal(&app, id)?;
    Ok(Json(json!({ "ok": true, "rule": rule })))
}

async fn dismiss_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<i64>) -> Res {
    user_only(caller)?;
    Ok(Json(dismiss_rule_internal(&app, id)?))
}
