//! Edit and try again on messages, and the one list of earlier versions both share.
//!
//! - Edit: only the last message you typed yourself, and only while nothing but its answer follows it. The old words are kept as
//!   an earlier version; the Bot answers the new words and its answer takes the place of the old one.
//! - Try again: the last answer to a message you typed. The new answer takes its place; the old one is kept as an earlier version.
//! - Earlier versions: `GET /api/messages/{id}/versions`. You can remove one for good (`DELETE .../versions/{version}`).
//! All of it is for the owner only: a Bot's token gets 403.

use super::{user_only, AppState, Feature};
use crate::db::Message;
use crate::runner::{App, Turn};
use crate::{not_found, ApiError, Caller};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::sync::Arc;

pub struct F;

type Res = Result<Json<Value>, ApiError>;

const MAX_TEXT: usize = 100_000;

impl Feature for F {
    fn name(&self) -> &'static str {
        "revisions"
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/messages/{id}/edit", post(edit))
            .route("/messages/{id}/retry", post(retry))
            .route("/messages/{id}/versions", get(versions))
            .route("/messages/{id}/versions/{version}", delete(remove_version))
    }
}

fn fail((code, e): (u16, String)) -> ApiError {
    ApiError(StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST), e)
}

/// The last turn of a Bot's chat: the message you typed, the bubbles that message's own run wrote (none yet is fine), and
/// nothing after them but plain lines of the Bot (a spending note, a sprint summary). The server keeps the list; lines it wrote
/// on its own never count as part of the answer. None after a restart, or when a routine, a card or another message came since.
fn last_turn(app: &App, bot_id: &str) -> Option<(Message, Vec<i64>)> {
    let (ask_id, replies) = app.turns.lock().unwrap().get(bot_id).cloned()?;
    let ask = app.db.message(ask_id).filter(|m| !m.hidden && m.bot_id == bot_id && m.role == "user" && m.typed && m.question.is_none())?;
    let chat = app.db.messages(bot_id, 200);
    let pos = |id: i64| chat.iter().position(|m| m.id == id);
    let ask_pos = pos(ask_id)?;
    let mut at = ask_pos;
    for id in &replies {
        let p = pos(*id).filter(|p| *p > at)?;
        if chat[p].role != "bot" || chat[p].question.is_some() {
            return None;
        }
        at = p;
    }
    // Nothing you wrote, and no card, may sit between your message and the end of its answer.
    if chat[ask_pos + 1..=at].iter().any(|m| m.role == "user" || m.question.is_some()) {
        return None;
    }
    if chat[at + 1..].iter().any(|m| m.role != "bot" || m.question.is_some()) {
        return None;
    }
    Some((ask, replies))
}

fn busy() -> (u16, String) {
    (409, "Wait until the Bot is done".into())
}

/// Starts the Bot on `ask` again. A second tap finds the mark and is refused. Never hold the Bots' state lock and `retries` together.
fn start(app: &Arc<App>, ask: &Message, turn: Turn, before: impl FnOnce() -> Result<(), String>) -> Result<(), (u16, String)> {
    // Ask the Bots' state first and let it go before taking `retries` (see `stop`).
    if app.is_working(&ask.bot_id) {
        return Err(busy());
    }
    {
        let mut map = app.retries.lock().unwrap();
        if map.contains_key(&ask.id) {
            return Err(busy());
        }
        map.insert(ask.id, turn);
    }
    if let Err(e) = before() {
        app.retries.lock().unwrap().remove(&ask.id);
        return Err((500, e));
    }
    let now = app.db.message(ask.id).unwrap_or_else(|| ask.clone());
    app.push_message(&now);
    app.enqueue(now);
    Ok(())
}

/// The old words must not live on in the Activity line or the job title made from the message: they follow the new words.
/// The earlier run's tool lines ("Searching: ...") are filed under the message and can hold its old words: the new run starts with none.
fn clear_tool_lines(app: &App, bot_id: &str, id: i64) {
    app.db.with(|c| c.execute("DELETE FROM tool_steps WHERE bot_id = ? AND ref = ?", rusqlite::params![bot_id, id.to_string()]).ok());
}

fn retitle(app: &App, id: i64, text: &str) {
    let line: String = text.chars().take(140).collect();
    app.db.with(|c| c.execute("UPDATE activity SET text = ? WHERE kind = 'task_started' AND ref = ?", rusqlite::params![format!("Started: {line}"), id.to_string()]).ok());
    if let Some(piece) = super::requests::tied(app, id) {
        let title = super::requests::title_of(text);
        app.db.with(|c| c.execute("UPDATE room_pieces SET title = ? WHERE id = ? AND source = 'you'", rusqlite::params![title, piece]).ok());
    }
}

/// Edit your last typed message. Returns the message as it now reads.
pub fn edit_message(app: &Arc<App>, id: i64, text: &str) -> Result<Message, (u16, String)> {
    let m = app.db.message(id).filter(|m| !m.hidden).ok_or((404, "I can't find that message".to_string()))?;
    let (ask, replies) = last_turn(app, &m.bot_id).filter(|(a, _)| a.id == id).ok_or((400, "You can only edit the last message you typed".to_string()))?;
    let text = text.trim();
    if text.is_empty() {
        return Err((400, "Text is required".into()));
    }
    let text: String = text.chars().take(MAX_TEXT).collect();
    if text == ask.text {
        return Err((400, "Nothing changed".into()));
    }
    let turn = Turn { replies, note: "(I changed my last message. Answer the new words below and do not mention the change.)".into(), swapped: false };
    start(app, &ask, turn, || {
        app.db.replace_text(id, &text, None)?;
        app.db.clear_reactions(id, true); // an old warning or tick from the earlier run
        clear_tool_lines(app, &ask.bot_id, id);
        retitle(app, id, &text);
        Ok(())
    })?;
    app.db.message(id).ok_or((404, "I can't find that message".to_string()))
}

/// Ask for a fresh answer to the last reply. Only an answer to a message you typed, and only the last one.
pub fn retry_message(app: &Arc<App>, id: i64) -> Result<Message, (u16, String)> {
    let m = app.db.message(id).filter(|m| !m.hidden).ok_or((404, "I can't find that message".to_string()))?;
    if m.role != "bot" || m.question.is_some() || m.text.trim().is_empty() {
        return Err((400, "You can only try again on a Bot's written reply".into()));
    }
    let (ask, replies) = last_turn(app, &m.bot_id).filter(|(_, r)| r.last() == Some(&id)).ok_or((409, "Try again is only for the last answer to a message you typed".to_string()))?;
    let turn = Turn { replies, note: "(The user asked for a fresh answer to the message below. Answer it again, in a different way if you can. Do not redo steps that already ran.)".into(), swapped: false };
    start(app, &ask, turn, || {
        app.db.clear_reactions(ask.id, true);
        clear_tool_lines(app, &ask.bot_id, ask.id);
        Ok(())
    })?;
    Ok(m)
}

/// Earlier texts, then the current one (last). Each carries the time that text was written.
pub fn version_list(app: &App, id: i64) -> Option<Value> {
    let m = app.db.message(id).filter(|m| !m.hidden)?;
    let mut rows: Vec<Value> = app.db.earlier_versions(id).into_iter().enumerate().map(|(i, (vid, t, at))| json!({ "n": i + 1, "id": vid, "text": t, "at": at, "current": false })).collect();
    rows.push(json!({ "n": rows.len() + 1, "text": m.text, "at": app.db.written_at(id), "current": true }));
    Some(json!({ "messageId": id, "role": m.role, "versions": rows }))
}

async fn edit(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    edit_message(&app, id, v["text"].as_str().unwrap_or("")).map(|m| Json(json!(m))).map_err(fail)
}

async fn retry(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<i64>) -> Res {
    user_only(caller)?;
    retry_message(&app, id).map(|m| Json(json!(m))).map_err(fail)
}

async fn versions(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<i64>) -> Res {
    user_only(caller)?;
    version_list(&app, id).map(Json).ok_or_else(|| not_found("Message"))
}

async fn remove_version(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path((id, version)): Path<(i64, i64)>) -> Res {
    user_only(caller)?;
    if !app.db.delete_version(id, version) {
        return Err(not_found("Version"));
    }
    if let Some(m) = app.db.message(id) {
        app.push_message(&m);
    }
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;
    use std::time::Duration;

    fn test_app() -> Arc<App> {
        let dir = std::env::temp_dir().join(format!("rev-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(super::super::migrate);
        let cfg = Config {
            data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(), bin_dir: dir.clone(),
            api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "none".into(),
        };
        App::new(db, cfg, None)
    }

    fn bot(app: &Arc<App>) -> String {
        app.db.create_bot("Ana", "#3b82f6", "visor", "none", None, false).id
    }

    /// A message you typed yourself.
    fn typed(app: &Arc<App>, b: &str, text: &str) -> Message {
        let m = app.db.add_message(b, "user", text, None, false, Some("done"));
        super::super::spinup::mark_typed(app, m.id);
        app.db.message(m.id).unwrap()
    }

    fn code<T: std::fmt::Debug>(r: Result<T, (u16, String)>) -> u16 {
        r.unwrap_err().0
    }

    /// The Bot is not running; clears what a test run left behind.
    fn settle(app: &Arc<App>, b: &str) {
        let _ = app.stop(b);
        app.retries.lock().unwrap().clear();
    }

    #[tokio::test]
    async fn edit_keeps_both_texts_with_their_own_times_and_refuses_the_rest() {
        let app = test_app();
        let b = bot(&app);
        let m = typed(&app, &b, "first words");
        app.db.with(|c| c.execute("UPDATE messages SET created_at = 1000 WHERE id = ?", [m.id]).unwrap());
        let ans = app.db.add_message(&b, "bot", "an answer", None, false, None);
        app.set_turn(&b, m.id, vec![ans.id]);
        let e = edit_message(&app, m.id, "  better words ").unwrap();
        assert_eq!(e.text, "better words");
        assert_eq!(e.versions, 1);
        let v = version_list(&app, m.id).unwrap();
        let rows = v["versions"].as_array().unwrap();
        assert_eq!(rows[0]["text"], "first words");
        assert_eq!(rows[0]["at"], 1000);
        assert_eq!(rows[1]["text"], "better words");
        assert!(rows[1]["at"].as_i64().unwrap() > 1000, "the current words carry the time of the edit");
        // A second tap while it is on it: refused, and no second version.
        assert_eq!(code(edit_message(&app, m.id, "again")), 409);
        assert_eq!(app.db.earlier_versions(m.id).len(), 1);
        settle(&app, &b);
        assert_eq!(code(edit_message(&app, m.id, "   ")), 400);
        assert_eq!(code(edit_message(&app, m.id, "better words")), 400);
        assert_eq!(code(edit_message(&app, 99_999, "x")), 404);
    }

    #[tokio::test]
    async fn only_the_last_message_you_typed_can_be_edited() {
        let app = test_app();
        let b = bot(&app);
        // Words the app wrote for you (a card answer) are not yours to edit.
        let approve = app.db.add_message(&b, "user", "Approve", None, false, Some("done"));
        assert_eq!(code(edit_message(&app, approve.id, "Deny")), 400);
        let one = typed(&app, &b, "one");
        let two = typed(&app, &b, "two");
        app.set_turn(&b, two.id, vec![]);
        assert_eq!(code(edit_message(&app, one.id, "uno")), 400, "not the last");
        // A card after the answer: the chat no longer ends with your message and its answer.
        app.db.add_message(&b, "bot", "choose", Some(&json!({ "title": "t", "options": ["a"] })), false, None);
        assert_eq!(code(edit_message(&app, two.id, "dos")), 400);
        // While the Bot works nothing is offered.
        let b2 = app.db.create_bot("Bo", "#3b82f6", "visor", "none", None, false).id;
        let m = typed(&app, &b2, "hi");
        app.set_turn(&b2, m.id, vec![]);
        let _rx = app.fake_run(&b2, m.id, "user", false);
        assert_eq!(code(edit_message(&app, m.id, "hello")), 409);
        app.end_fake_run(&b2);
        assert!(edit_message(&app, m.id, "hello").is_ok());
    }

    #[tokio::test]
    async fn try_again_replaces_the_whole_last_answer_and_keeps_it_as_a_version() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "what is 2+2");
        let one = app.db.add_message(&b, "bot", "Let me check.", None, false, None);
        let two = app.db.add_message(&b, "bot", "five", None, false, None);
        app.react(two.id, "👍", "you", true);
        app.set_turn(&b, q.id, vec![one.id, two.id]);
        retry_message(&app, two.id).unwrap();
        assert_eq!(code(retry_message(&app, two.id)), 409, "a second tap does not start a second run");
        assert_eq!(app.retries.lock().unwrap().get(&q.id).unwrap().replies, vec![one.id, two.id]);
        let _rx = app.fake_run(&b, q.id, "user", false);
        app.say(&b, "four", false);
        let now = app.db.message(one.id).unwrap();
        assert_eq!(now.text, "four");
        assert!(now.reactions.is_empty());
        assert_eq!(app.db.earlier_versions(one.id)[0].1, "Let me check.\n\nfive");
        let shown: Vec<String> = app.db.messages(&b, 50).into_iter().map(|m| m.text).collect();
        assert_eq!(shown, vec!["what is 2+2", "four"], "the old second part is gone, no extra bubble");
        assert!(app.db.message(two.id).is_none(), "its words live only in the version");
        assert!(app.retries.lock().unwrap().get(&q.id).unwrap().swapped);
        app.say(&b, "and more", false);
        assert_eq!(app.db.messages(&b, 50).len(), 3, "a second part of the new answer is a normal bubble");
        app.end_fake_run(&b);
    }

    #[tokio::test]
    async fn a_failed_try_leaves_the_old_answer() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "q");
        let a = app.db.add_message(&b, "bot", "old", None, false, None);
        app.set_turn(&b, q.id, vec![a.id]);
        retry_message(&app, a.id).unwrap();
        let _rx = app.fake_run(&b, q.id, "user", false);
        app.say(&b, "It broke", true);
        assert_eq!(app.db.message(a.id).unwrap().text, "old");
        assert_eq!(app.db.message(a.id).unwrap().versions, 0);
        app.end_fake_run(&b);
    }

    #[tokio::test]
    async fn try_again_never_re_asks_something_you_did_not_just_ask() {
        let app = test_app();
        let b = bot(&app);
        let book = typed(&app, &b, "book a table");
        let booked = app.db.add_message(&b, "bot", "booked", None, false, None);
        app.set_turn(&b, book.id, vec![booked.id]);
        // A routine report is the last reply.
        app.db.add_message(&b, "routine", "Morning report", None, false, Some("done"));
        let report = app.db.add_message(&b, "bot", "Nothing new", None, false, None);
        assert_eq!(code(retry_message(&app, report.id)), 409);
        // A reply to another Bot, and a reply after a card.
        let b2 = app.db.create_bot("Bo", "#3b82f6", "visor", "none", None, false).id;
        typed(&app, &b2, "hi");
        app.db.add_message_from(&b2, "peer", "from Ana", None, false, Some("done"), Some(&b));
        let r = app.db.add_message(&b2, "bot", "hello Ana", None, false, None);
        assert_eq!(code(retry_message(&app, r.id)), 409);
        let b3 = app.db.create_bot("Cy", "#3b82f6", "visor", "none", None, false).id;
        app.db.add_message(&b3, "user", "Approve", None, false, Some("done"));
        let r = app.db.add_message(&b3, "bot", "done it", None, false, None);
        assert_eq!(code(retry_message(&app, r.id)), 409);
        // A user message is not a reply.
        let u = typed(&app, &b3, "x");
        assert_eq!(code(retry_message(&app, u.id)), 400);
    }

    #[tokio::test]
    async fn a_bot_token_cannot_use_any_of_it() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "q");
        let a = app.db.add_message(&b, "bot", "a", None, false, None);
        let c = || axum::Extension(Caller::Bot);
        let s = || State(app.clone());
        assert_eq!(edit(s(), c(), Path(q.id), Json(json!({ "text": "x" }))).await.unwrap_err().0, StatusCode::FORBIDDEN);
        assert_eq!(retry(s(), c(), Path(a.id)).await.unwrap_err().0, StatusCode::FORBIDDEN);
        assert_eq!(versions(s(), c(), Path(q.id)).await.unwrap_err().0, StatusCode::FORBIDDEN);
        assert_eq!(remove_version(s(), c(), Path((q.id, 1))).await.unwrap_err().0, StatusCode::FORBIDDEN);
        assert_eq!(app.db.message(q.id).unwrap().text, "q", "nothing changed");
        assert!(versions(s(), axum::Extension(Caller::User), Path(q.id)).await.is_ok());
    }

    #[tokio::test]
    async fn an_earlier_version_can_be_removed_and_clearing_the_chat_removes_them() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "one");
        app.db.replace_text(q.id, "two", None).unwrap();
        app.db.replace_text(q.id, "three", None).unwrap();
        let vs = app.db.earlier_versions(q.id);
        assert_eq!(vs.len(), 2);
        let user = || axum::Extension(Caller::User);
        let _ = remove_version(State(app.clone()), user(), Path((q.id, vs[0].0))).await.unwrap();
        assert_eq!(app.db.earlier_versions(q.id).len(), 1);
        assert_eq!(remove_version(State(app.clone()), user(), Path((q.id, vs[0].0))).await.unwrap_err().0, StatusCode::NOT_FOUND);
        assert_eq!(app.db.message(q.id).unwrap().versions, 1);
        app.db.clear_messages(&b);
        let left: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM message_versions", [], |r| r.get(0)).unwrap());
        assert_eq!(left, 0);
    }

    #[tokio::test]
    async fn saving_a_version_is_all_or_nothing() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "keep me");
        // The version table cannot be written: the words must not change.
        app.db.with(|c| c.execute_batch("DROP TABLE message_versions; CREATE TABLE message_versions (id INTEGER PRIMARY KEY, message_id INTEGER, text TEXT, created_at INTEGER CHECK (created_at < 0));").unwrap());
        assert!(app.db.replace_text(q.id, "lost", None).is_err());
        assert_eq!(app.db.message(q.id).unwrap().text, "keep me");
    }

    #[tokio::test]
    async fn lines_the_server_wrote_are_not_part_of_the_answer() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "book a table");
        let ans = app.db.add_message(&b, "bot", "Booked for 8 pm", None, false, None);
        app.set_turn(&b, q.id, vec![ans.id]);
        // A spending warning and a sprint summary land later, written by the server.
        let warn = app.db.add_message(&b, "bot", "Spending check: we've used $144 of $180 (80%).", None, false, None);
        let done = app.db.add_message(&b, "bot", "The sprint Garden is done. Summary.", None, false, None);
        assert_eq!(code(retry_message(&app, warn.id)), 409);
        assert_eq!(code(retry_message(&app, done.id)), 409);
        // Try again on the real answer swaps only that bubble; the server's lines stay.
        retry_message(&app, ans.id).unwrap();
        let _rx = app.fake_run(&b, q.id, "user", false);
        app.say(&b, "Booked for 9 pm", false);
        app.end_fake_run(&b);
        let shown: Vec<String> = app.db.messages(&b, 50).into_iter().map(|m| m.text).collect();
        assert_eq!(shown.len(), 4, "{shown:?}");
        assert_eq!(shown[1], "Booked for 9 pm");
        assert!(shown[2].starts_with("Spending check") && shown[3].starts_with("The sprint Garden"));
        // Edit is allowed with them there and does not touch them either.
        app.stop(&b);
        app.retries.lock().unwrap().clear();
        assert!(edit_message(&app, q.id, "book two tables").is_ok());
    }

    #[tokio::test]
    async fn a_try_that_never_starts_leaves_no_mark_and_a_routine_ends_the_turn() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "q");
        let a = app.db.add_message(&b, "bot", "a", None, false, None);
        app.set_turn(&b, q.id, vec![a.id]);
        retry_message(&app, a.id).unwrap();
        assert!(app.retries.lock().unwrap().contains_key(&q.id));
        app.stop(&b);
        assert!(app.retries.lock().unwrap().is_empty(), "stop clears the mark");
        retry_message(&app, a.id).unwrap();
        assert!(app.take_queued(&b, q.id), "it was waiting in the queue");
        assert!(app.retries.lock().unwrap().is_empty(), "taking it out clears the mark");
        // A routine row after the answer: no more edit or try again.
        app.db.add_message(&b, "routine", "report", None, false, Some("done"));
        assert_eq!(code(retry_message(&app, a.id)), 409);
        assert_eq!(code(edit_message(&app, q.id, "z")), 400);
    }

    #[tokio::test]
    async fn removing_the_version_leaves_the_old_words_in_no_table() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "my password is hunter2");
        let ans = app.db.add_message(&b, "bot", "ok", None, false, None);
        app.set_turn(&b, q.id, vec![ans.id]);
        super::super::activity::log(&app, Some(&b), "task_started", "Started: my password is hunter2", None, Some(&q.id.to_string()));
        let piece = super::super::requests::make_job(&app, &b, &super::super::requests::title_of("my password is hunter2"), "you");
        super::super::requests::tie(&app, q.id, piece, &b);
        super::super::activity::tool_step(&app, &b, q.id, "Searching: hunter2");
        edit_message(&app, q.id, "no secrets here").unwrap();
        let vid = app.db.earlier_versions(q.id)[0].0;
        let scan = || -> Vec<String> { app.db.with(|c| {
            let tables: Vec<String> = c.prepare("SELECT name FROM sqlite_master WHERE type = 'table'").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
            let mut hits = Vec::new();
            for t in tables {
                let cols: Vec<String> = c.prepare(&format!("SELECT name FROM pragma_table_info('{t}')")).unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
                for col in cols {
                    let n: i64 = c.query_row(&format!("SELECT COUNT(*) FROM \"{t}\" WHERE instr(CAST(\"{col}\" AS BLOB), CAST('hunter2' AS BLOB)) > 0"), [], |r| r.get(0)).unwrap_or(0);
                    if n > 0 { hits.push(format!("{t}.{col}")); }
                }
            }
            hits
        }) };
        let before = scan();
        assert!(before.iter().any(|h| h.starts_with("message_versions")), "the check can see the old words before Remove: {before:?}");
        let _ = remove_version(State(app.clone()), axum::Extension(Caller::User), Path((q.id, vid))).await.unwrap();
        let found = scan();
        assert!(found.is_empty(), "old words still in: {found:?}");
    }

    #[tokio::test]
    async fn an_answer_after_a_card_goes_below_the_card() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "send the mail");
        let a = app.db.add_message(&b, "bot", "I drafted the email", None, false, None);
        app.set_turn(&b, q.id, vec![a.id]);
        retry_message(&app, a.id).unwrap();
        let _rx = app.fake_run(&b, q.id, "user", false);
        app.post_card(&b, &json!({ "title": "Send it?", "options": ["Send", "Don't"] }));
        app.say(&b, "Sent.", false);
        app.end_fake_run(&b);
        let shown: Vec<String> = app.db.messages(&b, 50).into_iter().map(|m| if m.question.is_some() { "<card>".into() } else { m.text }).collect();
        assert_eq!(shown, vec!["send the mail", "I drafted the email", "<card>", "Sent."]);
    }

    /// `stop` must never hold the Bots' state lock while it waits for `retries`: a thread that holds `retries` and then asks the state
    /// (the order `start` once had) would freeze the server. Forced here: fails on the old `stop`, passes on the new one.
    #[tokio::test]
    async fn stop_does_not_wait_for_the_marks_while_holding_the_state() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "q");
        app.enqueue(q.clone()); // nothing drives the runtime in this test, so it stays queued
        let (tx, rx) = std::sync::mpsc::channel();
        let (a1, b1, tx1) = (app.clone(), b.clone(), tx.clone());
        let holder = std::thread::spawn(move || {
            let marks = a1.retries.lock().unwrap();
            std::thread::sleep(Duration::from_millis(300));
            let _ = a1.is_working(&b1);
            drop(marks);
            tx1.send("holder").unwrap();
        });
        let (a2, b2) = (app.clone(), b.clone());
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            a2.stop(&b2);
            tx.send("stop").unwrap();
        });
        for _ in 0..2 {
            rx.recv_timeout(Duration::from_secs(3)).expect("the server froze: two locks taken in opposite orders");
        }
        holder.join().unwrap();
        stopper.join().unwrap();
    }

    #[tokio::test]
    async fn clearing_a_big_chat_is_quick_and_leaves_its_words_in_no_index_page() {
        let app = test_app();
        let b = bot(&app);
        let other = app.db.create_bot("Bo", "#3b82f6", "visor", "none", None, false).id;
        for i in 0..650 {
            app.db.add_message(&b, "user", &format!("zebrafish number {i}"), None, false, Some("done"));
        }
        app.db.add_message(&other, "user", "keepme words", None, false, Some("done"));
        let before: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM messages_fts_data WHERE instr(CAST(block AS BLOB), CAST('zebrafish' AS BLOB)) > 0", [], |r| r.get(0)).unwrap());
        assert!(before > 0, "the check can see the words before they are cleared");
        let t = std::time::Instant::now();
        app.db.clear_messages(&b);
        assert!(t.elapsed() < Duration::from_secs(5));
        let (left, blocks, secure, found): (i64, i64, String, i64) = app.db.with(|c| (
            c.query_row("SELECT COUNT(*) FROM messages WHERE bot_id = ?", [&b], |r| r.get(0)).unwrap(),
            c.query_row("SELECT COUNT(*) FROM messages_fts_data WHERE instr(CAST(block AS BLOB), CAST('zebrafish' AS BLOB)) > 0", [], |r| r.get(0)).unwrap(),
            c.query_row("SELECT CAST(v AS TEXT) FROM messages_fts_config WHERE k = 'secure-delete'", [], |r| r.get(0)).unwrap_or_default(),
            c.query_row("SELECT COUNT(*) FROM messages_fts WHERE messages_fts MATCH 'keepme'", [], |r| r.get(0)).unwrap_or(0),
        ));
        assert_eq!(left, 0);
        assert_eq!(blocks, 0, "the cleared words are in no index page");
        assert_eq!(secure, "1", "the option is back on");
        assert_eq!(found, 1, "the other chat is still searchable");
    }

    #[tokio::test]
    async fn a_card_inside_the_turn_ends_edit_and_try_again() {
        let app = test_app();
        let b = bot(&app);
        let q = typed(&app, &b, "make the doc");
        let one = app.db.add_message(&b, "bot", "Here is the doc", None, false, None);
        app.db.add_message(&b, "bot", "", Some(&json!({ "title": "Doc", "options": ["Open"] })), false, None);
        let two = app.db.add_message(&b, "bot", "Tell me if it works", None, false, None);
        app.set_turn(&b, q.id, vec![one.id, two.id]);
        assert_eq!(code(retry_message(&app, two.id)), 409);
        assert_eq!(code(edit_message(&app, q.id, "make two docs")), 400);
    }
}
