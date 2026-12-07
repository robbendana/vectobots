//! Draft cards: email and message drafts with Send / Edit / Discard.
//! Owned by WP7. See megabots-master-spec.md, Part 2.
//!
//! A Bot posts a draft with `botctl draft ...` and waits (up to 9 minutes). The user presses
//! Send, Edit then Send, or Discard on the card. Send also gives a one-time grant so the
//! review hook lets exactly one matching send through. The Bot confirms with `botctl draft sent`.

use super::grants::{self, Grant, Scope};
use super::{from_bot, user_only, AppState, Feature};
use crate::db::{now, Message};
use crate::runner::App;
use crate::{bad, not_found, ApiError, Caller};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};
use std::time::Duration;

pub struct F;

type Res = Result<Json<Value>, ApiError>;

const MAX_BODY: usize = 20_000;
const MAX_FIELD: usize = 1_000;
const WAIT: Duration = Duration::from_secs(9 * 60);
/// How long an approval lets one matching send through.
const GRANT_MS: i64 = 15 * 60_000;

impl Feature for F {
    fn name(&self) -> &'static str {
        "drafts"
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/draft", post(post_draft))
            .route("/draft-sent", post(draft_sent))
            .route("/bots/{id}/drafts/{mid}/send", post(send))
            .route("/bots/{id}/drafts/{mid}/save", post(save))
            .route("/bots/{id}/drafts/{mid}/discard", post(discard))
    }

    fn prompt(&self, _app: &App, _bot: &crate::db::Bot) -> Option<String> {
        Some(
            "## Drafts\n\
             Never send an email or external message without OK. Show a draft card first (`botctl draft email --to \"...\" --subject \"...\" --body \"...\"` or `botctl draft message --channel \"...\" --body \"...\"`), then run `botctl draft sent <card id>` once sent.\n"
                .into(),
        )
    }
}

fn clip(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

fn text(v: &Value, k: &str, max: usize) -> String {
    v[k].as_str().map(|s| clip(s, max)).unwrap_or_default()
}

/// Splits "a@x.com, b@y.com" into clean addresses.
pub fn split_list(s: &str) -> Vec<String> {
    s.split([',', ';', '\n']).map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect()
}

fn looks_like_email(a: &str) -> bool {
    // "Name <a@x.com>" or "a@x.com"
    let a = a.rsplit_once('<').map(|(_, r)| r.trim_end_matches('>')).unwrap_or(a).trim();
    match a.split_once('@') {
        Some((l, d)) => !l.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.') && !a.contains(char::is_whitespace),
        None => false,
    }
}

/// Checks and cleans the fields of a draft. Errors are plain words for the user or the Bot.
pub fn clean(kind: &str, v: &Value) -> Result<Value, String> {
    let body = text(v, "body", MAX_BODY);
    if body.is_empty() {
        return Err("The draft has no text. Write the body first.".into());
    }
    match kind {
        "email" => {
            let to = split_list(&text(v, "to", MAX_FIELD));
            let cc = split_list(&text(v, "cc", MAX_FIELD));
            if to.is_empty() {
                return Err("Add at least one recipient in To.".into());
            }
            if let Some(a) = to.iter().chain(cc.iter()).find(|a| !looks_like_email(a)) {
                return Err(format!("\"{a}\" doesn't look like an email address."));
            }
            Ok(json!({ "kind": "email", "to": to.join(", "), "cc": cc.join(", "), "subject": text(v, "subject", 300), "body": body }))
        }
        "message" => {
            let to = text(v, "to", 300);
            if to.is_empty() {
                return Err("Say where this message goes (a channel or a person).".into());
            }
            Ok(json!({ "kind": "message", "to": to, "cc": "", "subject": "", "body": body }))
        }
        _ => Err("Draft kind must be email or message.".into()),
    }
}

fn recipients(d: &Value) -> String {
    let (to, cc) = (d["to"].as_str().unwrap_or(""), d["cc"].as_str().unwrap_or(""));
    if cc.is_empty() { to.to_string() } else { format!("{to}, {cc}") }
}

fn title(d: &Value) -> String {
    let list = split_list(d["to"].as_str().unwrap_or(""));
    let first = list.first().cloned().unwrap_or_default();
    let who = if list.len() > 1 { format!("{first} and {} more", list.len() - 1) } else { first };
    if d["kind"] == "email" { format!("Draft email to {who}") } else { format!("Draft message to {who}") }
}

/// What the Bot is told when the user approves. Pure so it can be tested.
pub fn approval_text(user: &str, d: &Value, id: i64) -> String {
    let mut fields = json!({ "kind": d["kind"], "to": d["to"], "body": d["body"] });
    if d["kind"] == "email" {
        fields["cc"] = d["cc"].clone();
        fields["subject"] = d["subject"].clone();
    }
    format!("{user} approved this exact draft. Send it now exactly as written: {fields}. Then run `botctl draft sent {id}`.")
}

fn user_name(app: &App) -> String {
    super::settings::get(app, "user_name").filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Rob".into())
}

/// Loads a draft card that belongs to `bot_id`.
fn card(app: &App, bot_id: &str, mid: i64) -> Result<(Message, Value), ApiError> {
    let m = app.db.message(mid).filter(|m| m.bot_id == bot_id).ok_or_else(|| not_found("Draft"))?;
    let q = m.question.clone().filter(|q| q["draft"].is_object()).ok_or_else(|| not_found("Draft"))?;
    Ok((m, q))
}

fn store(app: &App, mid: i64, q: &Value) -> Option<Message> {
    app.db.set_question(mid, q);
    let m = app.db.message(mid)?;
    app.push_message(&m);
    Some(m)
}

fn conflict(status: &str) -> ApiError {
    let what = match status {
        "approved" => "You already approved this draft",
        "sent" => "This draft was already sent",
        "discarded" => "This draft was discarded",
        _ => "This draft can't be changed now",
    };
    ApiError(StatusCode::CONFLICT, what.into())
}

/// Bot: `botctl draft email|message ...`. Waits for the user.
async fn post_draft(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = from_bot(&app, &v)?;
    let kind = v["kind"].as_str().unwrap_or("");
    let mut d = clean(kind, &v).map_err(bad)?;
    d["origBody"] = d["body"].clone();
    d["origSubject"] = d["subject"].clone();
    d["status"] = json!("pending");
    let q = json!({ "title": title(&d), "draft": d });
    let m = app.post_card(&bot.id, &q);
    let rx = app.add_waiter(m.id);
    match tokio::time::timeout(WAIT, rx).await {
        Ok(Ok(answer)) => Ok(answer),
        _ => {
            app.take_waiter(m.id);
            Ok(format!(
                "The user hasn't answered yet. Stop here and tell them in one line that the draft is waiting on their card (id {}). You'll get their answer as a new message. Do not send it yourself.",
                m.id
            ))
        }
    }
}

/// Gives the answer to the Bot: to the waiting `botctl draft`, or as a new message if it stopped waiting.
fn deliver(app: &AppState, bot_id: &str, mid: i64, answer: String) {
    let undelivered = match app.take_waiter(mid) {
        Some(tx) => tx.send(answer).err(),
        None => Some(answer),
    };
    if let Some(text) = undelivered {
        let msg = app.db.add_message_plain(bot_id, "card", "Your answer reached the Bot", &text, None, Some("queued"));
        app.push_message(&msg);
        app.enqueue(msg);
    }
}

fn pending_status(q: &Value) -> Result<(), ApiError> {
    match q["draft"]["status"].as_str().unwrap_or("") {
        "pending" => Ok(()),
        other => Err(conflict(other)),
    }
}

/// Saves edits without sending.
async fn save(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path((id, mid)): Path<(String, i64)>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let (_, mut q) = card(&app, &id, mid)?;
    pending_status(&q)?;
    let kind = q["draft"]["kind"].as_str().unwrap_or("").to_string();
    let c = clean(&kind, &v).map_err(bad)?;
    let prev_body = q["draft"]["origBody"].as_str().or_else(|| q["draft"]["body"].as_str()).unwrap_or("").to_string();
    let new_body = c["body"].as_str().unwrap_or("").to_string();
    let prev_sub = q["draft"]["origSubject"].as_str().or_else(|| q["draft"]["subject"].as_str()).unwrap_or("").to_string();
    let new_sub = c["subject"].as_str().unwrap_or("").to_string();
    let (prev_cmp, next_cmp) = if prev_body != new_body { (prev_body, new_body) } else { (prev_sub, new_sub) };
    let tracked = q["draft"]["editTracked"] == json!(true);
    let record_edit = !tracked && !prev_cmp.is_empty() && prev_cmp != next_cmp;
    for k in ["to", "cc", "subject", "body"] {
        q["draft"][k] = c[k].clone();
    }
    if record_edit {
        q["draft"]["editTracked"] = json!(true);
    }
    q["title"] = json!(title(&q["draft"]));
    store(&app, mid, &q);
    if record_edit {
        super::playbooks::record_owner_edit(&app, &id, "draft", &prev_cmp, &next_cmp, None, None);
    }
    Ok(Json(json!({ "ok": true })))
}

async fn send(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path((id, mid)): Path<(String, i64)>, body: Option<Json<Value>>) -> Res {
    user_only(caller)?;
    let (_, mut q) = card(&app, &id, mid)?;
    pending_status(&q)?;
    // Edited fields, if the user changed any; otherwise the draft as posted.
    let kind = q["draft"]["kind"].as_str().unwrap_or("").to_string();
    let edits = body.map(|Json(b)| b).filter(|b| b.as_object().is_some_and(|o| !o.is_empty()));
    let c = clean(&kind, edits.as_ref().unwrap_or(&q["draft"])).map_err(bad)?;
    let prev_body = q["draft"]["origBody"].as_str().or_else(|| q["draft"]["body"].as_str()).unwrap_or("").to_string();
    let new_body = c["body"].as_str().unwrap_or("").to_string();
    let prev_sub = q["draft"]["origSubject"].as_str().or_else(|| q["draft"]["subject"].as_str()).unwrap_or("").to_string();
    let new_sub = c["subject"].as_str().unwrap_or("").to_string();
    let (prev_cmp, next_cmp) = if prev_body != new_body { (prev_body, new_body) } else { (prev_sub, new_sub) };
    let tracked = q["draft"]["editTracked"] == json!(true);
    let record_edit = !tracked && !prev_cmp.is_empty() && prev_cmp != next_cmp;
    for k in ["to", "cc", "subject", "body"] {
        q["draft"][k] = c[k].clone();
    }
    if record_edit {
        q["draft"]["editTracked"] = json!(true);
    }
    let t = now();
    q["draft"]["status"] = json!("approved");
    q["draft"]["approvedAt"] = json!(t);
    q["title"] = json!(title(&q["draft"]));
    grants::grant(Grant {
        bot_id: id.clone(),
        kind: "send_message".into(),
        target: String::new(),
        scope: Scope::Until(t + GRANT_MS),
        once: true,
        label: "Your OK on the draft".into(),
    });
    if let Some(m) = store(&app, mid, &q) {
        super::card_answered(&app, &m, "Send");
        super::activity::log(&app, Some(&id), "approved", &format!("You approved a draft to {}", recipients(&q["draft"])), Some("Your OK on the draft"), Some(&mid.to_string()));
    }
    if record_edit {
        super::playbooks::record_owner_edit(&app, &id, "draft", &prev_cmp, &next_cmp, None, None);
    }
    let text = approval_text(&user_name(&app), &q["draft"], mid);
    deliver(&app, &id, mid, text);
    Ok(Json(json!({ "ok": true, "draft": q["draft"] })))
}

async fn discard(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path((id, mid)): Path<(String, i64)>) -> Res {
    user_only(caller)?;
    let (_, mut q) = card(&app, &id, mid)?;
    pending_status(&q)?;
    q["draft"]["status"] = json!("discarded");
    if let Some(m) = store(&app, mid, &q) {
        super::card_answered(&app, &m, "Discard");
    }
    deliver(&app, &id, mid, "The user discarded this draft. Do not send it. Ask what they want changed if it's unclear.".into());
    Ok(Json(json!({ "ok": true })))
}

/// Bot: `botctl draft sent <id>`.
async fn draft_sent(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = from_bot(&app, &v)?;
    let mid = v["id"].as_i64().or_else(|| v["id"].as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| bad("Give the draft card id"))?;
    let (_, mut q) = card(&app, &bot.id, mid)?;
    match q["draft"]["status"].as_str().unwrap_or("") {
        "approved" => {}
        "sent" => return Ok("Already marked as sent.".into()),
        "discarded" => return Err(ApiError(StatusCode::CONFLICT, "The user discarded this draft. Don't send it.".into())),
        _ => return Err(ApiError(StatusCode::CONFLICT, "The user hasn't approved this draft yet. Don't send it.".into())),
    }
    q["draft"]["status"] = json!("sent");
    q["draft"]["sentAt"] = json!(now());
    store(&app, mid, &q);
    super::activity::log(&app, Some(&bot.id), "task_done", &format!("Sent the draft to {}", recipients(&q["draft"])), None, Some(&mid.to_string()));
    Ok("Marked as sent.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_email_checks_addresses() {
        let ok = clean("email", &json!({ "to": "lena@example.com; Bo <bo@x.io>", "cc": "", "subject": " Hi ", "body": " Hello " })).unwrap();
        assert_eq!(ok["to"], "lena@example.com, Bo <bo@x.io>");
        assert_eq!(ok["subject"], "Hi");
        assert_eq!(ok["body"], "Hello");
        assert!(clean("email", &json!({ "to": "lena", "body": "x" })).unwrap_err().contains("doesn't look like"));
        assert!(clean("email", &json!({ "to": "", "body": "x" })).unwrap_err().contains("recipient"));
        assert!(clean("email", &json!({ "to": "a@b.co", "body": "  " })).unwrap_err().contains("no text"));
        assert!(clean("email", &json!({ "to": "a@b.co", "cc": "nope", "body": "x" })).is_err());
    }

    #[test]
    fn clean_message_and_kind() {
        let ok = clean("message", &json!({ "to": "Slack #team", "body": "hi", "subject": "ignored" })).unwrap();
        assert_eq!(ok["subject"], "");
        assert!(clean("message", &json!({ "to": "", "body": "hi" })).is_err());
        assert!(clean("fax", &json!({ "to": "a", "body": "hi" })).is_err());
    }

    #[test]
    fn bounds_input() {
        let long = "x".repeat(MAX_BODY + 500);
        let c = clean("message", &json!({ "to": "Slack #a", "body": long })).unwrap();
        assert_eq!(c["body"].as_str().unwrap().chars().count(), MAX_BODY);
    }

    #[test]
    fn approval_text_has_final_fields() {
        let d = json!({ "kind": "email", "to": "a@b.co", "cc": "", "subject": "S", "body": "B \"q\"" });
        let t = approval_text("Rob", &d, 42);
        assert!(t.starts_with("Rob approved this exact draft. Send it now exactly as written: {"));
        assert!(t.contains("\"subject\":\"S\""));
        assert!(t.ends_with("Then run `botctl draft sent 42`."));
    }

    #[test]
    fn titles() {
        assert_eq!(title(&json!({ "kind": "email", "to": "a@b.co, c@d.co" })), "Draft email to a@b.co and 1 more");
        assert_eq!(title(&json!({ "kind": "message", "to": "Slack #team" })), "Draft message to Slack #team");
    }

    #[test]
    fn the_grant_lets_one_send_through() {
        let g = |bot: &str| Grant { bot_id: bot.into(), kind: "send_message".into(), target: String::new(), scope: Scope::Until(now() + GRANT_MS), once: true, label: "Your OK on the draft".into() };
        grants::grant(g("dt1"));
        assert!(grants::take("dt1", "send_message", "a@b.co", now()).is_some());
        assert!(grants::take("dt1", "send_message", "a@b.co", now()).is_none());
        grants::grant(g("dt2"));
        assert!(grants::take("dt2", "send_message", "a@b.co", now() + GRANT_MS + 1).is_none(), "expires after 15 minutes");
    }

    #[tokio::test]
    async fn draft_save_then_send_counts_owner_edit_once() {
        let dir = std::env::temp_dir().join(format!("draft-edit-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = crate::db::Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = crate::runner::App::new(
            db,
            crate::runner::Config {
                data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(),
                bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24),
                run_timeout: Duration::from_secs(5), default_harness: "claude".into(),
            },
            None,
        );
        let bot = app.db.create_bot_on("DraftBot", "#3b82f6", "visor", "claude", None, None, false);
        let orig = "Hello there, this is a very long opening draft email paragraph with lots of extra context.";
        let q = json!({ "title": "Draft email to a@b.co", "draft": { "kind": "email", "to": "a@b.co", "cc": "", "subject": "Hi", "body": orig, "origBody": orig, "status": "pending" } });
        let m = app.post_card(&bot.id, &q);
        let edited = "Hi, quick note.";
        let _ = save(State(app.clone()), axum::Extension(Caller::User), Path((bot.id.clone(), m.id)), Json(json!({ "to": "a@b.co", "subject": "Hi", "body": edited }))).await.unwrap();
        let _ = send(State(app.clone()), axum::Extension(Caller::User), Path((bot.id.clone(), m.id)), None).await.unwrap();
        let count: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM playbook_edits WHERE bot_id = ?", [&bot.id], |r| r.get(0)).unwrap());
        assert_eq!(count, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
