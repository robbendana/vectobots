//! Step B, part 2: one list of every question for the owner (spec 0.17, part 2).
//!
//! `GET /api/cards` returns every open or parked question, whatever made it, in one shape:
//! `{ id, kind, title, detail, options, botId, jobId, projectId, parked, frees, at, answerVia, ... }`.
//! It stores nothing. Answers keep going through the routes that exist; `answerVia` says which:
//!
//! | `answerVia` | Route |
//! |---|---|
//! | `message` | `POST /api/bots/{botId}/messages` with `{ text, answer: { messageId, option } }` |
//! | `login` | `POST /api/bots/{botId}/login-form/{messageId}` |
//! | `draft` | `POST /api/bots/{botId}/drafts/{messageId}/send`, `/save` or `/discard` |
//! | `waiting` | `POST /api/waiting/{waitingId}` with `{ action: "done" or "park" }` (no options to pick) |
//! | `open` | A result waiting for review: open `ref`. The review tools live there, not on the card |
//!
//! Sources: the waiting list (every card with options lands there, and items Bots add by hand) and
//! draft cards (which have no options, so the waiting list does not hold them).

use super::{jobs, requests, rooms, user_only, waiting, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use axum::extract::State;
use axum::routing::get;
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub struct F;

impl Feature for F {
    fn name(&self) -> &'static str {
        "cards"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new().route("/cards", get(list_api))
    }
}

/// The job a card names, for its chip: `{ n, title, project }` (`project` is null for a direct request).
fn job_ref(c: &Connection, job: Option<i64>) -> Value {
    let Some(job) = job else { return Value::Null };
    let row: Option<(i64, String, String, String)> = c
        .query_row("SELECT p.position, p.title, r.name, r.id FROM room_pieces p JOIN rooms r ON r.id = p.room_id WHERE p.id = ?", [job], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .ok();
    match row {
        Some((n, title, name, room)) => json!({ "n": n, "title": title, "project": if requests::is_solo(c, &room) { Value::Null } else { json!(name) } }),
        None => Value::Null,
    }
}

/// What made a card, from its question and its waiting item.
fn kind_of(q: Option<&Value>, item_kind: &str) -> &'static str {
    let Some(q) = q else {
        return match item_kind {
            "alert" => "alert",
            "deadline" => "deadline",
            "question" => "question",
            _ => "decision",
        };
    };
    if q["draft"].is_object() {
        "draft"
    } else if q["loginForm"].is_object() {
        "login"
    } else if q.get("room").is_some_and(|r| !r.is_null()) {
        "needs_you"
    } else if q["approval"] == json!(true) && q["rule"].as_str() == Some(rooms::PROPOSE_RULE) {
        "proposal"
    } else if q["playbook"] == json!(true) {
        "playbook"
    } else if q["approval"] == json!(true) {
        "approval"
    } else if q["handoff"] == json!(true) {
        "handoff"
    } else if q["nudge"] == json!(true) {
        if q["kind"] == "did" { "did" } else { "nudge" }
    } else {
        "question"
    }
}

/// The job and sprint a card belongs to, and how many jobs answering it frees.
/// A card asked in a sprint note belongs to the note's job; one asked in a direct request's run, to
/// that job. A Bot's hidden project is not a project: its `projectId` is null.
fn place(c: &Connection, message_id: i64) -> (Option<i64>, Option<String>, i64) {
    let room: Option<(String, Option<i64>)> = c
        .query_row(
            "SELECT rc.room_id, n.piece_id FROM room_cards rc LEFT JOIN room_notes n ON n.id = rc.note_id WHERE rc.message_id = ?",
            [message_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok();
    let (job, room) = match room {
        Some((room, job)) => (job, Some(room)),
        None => match requests::card_job(c, message_id) {
            Some(job) => (Some(job), c.query_row("SELECT room_id FROM room_pieces WHERE id = ?", [job], |r| r.get(0)).ok()),
            None => (None, None),
        },
    };
    let project = room.filter(|r| !requests::is_solo(c, r));
    let frees = match (job, &project) {
        (Some(j), Some(p)) => {
            let own: i64 = c.query_row("SELECT COUNT(*) FROM room_pieces WHERE id = ? AND state = 'needs_you'", [j], |r| r.get(0)).unwrap_or(0);
            let waiting: i64 = c
                .query_row("SELECT COUNT(*) FROM room_pieces WHERE room_id = ? AND waits_on = ? AND state = 'waiting'", params![p, j], |r| r.get(0))
                .unwrap_or(0);
            own + waiting
        }
        _ => 0,
    };
    (job, project, frees)
}

fn options_of(q: Option<&Value>, kind: &str) -> Vec<Value> {
    if kind == "draft" {
        return vec![json!("Send"), json!("Edit"), json!("Discard")];
    }
    q.and_then(|q| q["options"].as_array().cloned()).unwrap_or_default()
}

fn answer_via(kind: &str, has_message: bool) -> &'static str {
    match kind {
        _ if !has_message => "waiting",
        "login" => "login",
        "draft" => "draft",
        _ => "message",
    }
}

struct Row {
    waiting_id: Option<i64>,
    message_id: Option<i64>,
    bot_id: String,
    kind: String,
    title: String,
    detail: String,
    status: String,
    deadline_at: Option<i64>,
    blocking: bool,
    money: bool,
    created_at: i64,
    expires_at: Option<i64>,
}

fn card_json(app: &App, r: &Row) -> Value {
    let q = r.message_id.and_then(|m| app.db.message(m)).and_then(|m| m.question);
    let kind = kind_of(q.as_ref(), &r.kind);
    let (job, project, frees) = r.message_id.map(|m| app.db.with(|c| place(c, m))).unwrap_or((None, None, 0));
    let id = match (r.waiting_id, r.message_id) {
        (Some(w), _) => format!("w{w}"),
        (None, Some(m)) => format!("m{m}"),
        _ => String::new(),
    };
    json!({
        "id": id, "kind": kind, "title": r.title, "detail": r.detail, "options": options_of(q.as_ref(), kind),
        "botId": r.bot_id, "jobId": job, "job": app.db.with(|c| job_ref(c, job)), "projectId": project, "parked": r.status == "parked", "frees": frees, "at": r.created_at,
        "answerVia": answer_via(kind, r.message_id.is_some()), "messageId": r.message_id, "waitingId": r.waiting_id,
        "rule": q.as_ref().and_then(|q| q["rule"].as_str()), "deadlineAt": r.deadline_at, "expiresAt": r.expires_at,
        "blocking": r.blocking, "money": r.money, "ref": null,
    })
}

fn waiting_rows(app: &App) -> Vec<Row> {
    app.db.with(|c| {
        let mut s = c
            .prepare(
                "SELECT id, message_id, bot_id, kind, title, detail, status, deadline_at, blocking, money_or_job, created_at, expires_at
                 FROM waiting WHERE status IN ('open', 'parked') AND kind != 'others' ORDER BY id",
            )
            .unwrap();
        s.query_map([], |r| {
            Ok(Row {
                waiting_id: Some(r.get(0)?),
                message_id: r.get(1)?,
                bot_id: r.get(2)?,
                kind: r.get(3)?,
                title: r.get(4)?,
                detail: r.get(5)?,
                status: r.get(6)?,
                deadline_at: r.get(7)?,
                blocking: r.get(8)?,
                money: r.get(9)?,
                created_at: r.get(10)?,
                expires_at: r.get(11)?,
            })
        })
        .unwrap()
        .flatten()
        .collect()
    })
}

/// Draft cards still waiting for Send, Edit or Discard.
fn draft_rows(app: &App) -> Vec<Row> {
    let ids: Vec<i64> = app.db.with(|c| {
        let mut s = c.prepare("SELECT id FROM messages WHERE role = 'bot' AND question LIKE '%\"draft\":{%' ORDER BY id").unwrap();
        s.query_map([], |r| r.get(0)).unwrap().flatten().collect()
    });
    ids.into_iter()
        .filter_map(|id| app.db.message(id))
        .filter(|m| m.question.as_ref().is_some_and(|q| q["draft"]["status"] == json!("pending")))
        .map(|m| Row {
            waiting_id: None,
            message_id: Some(m.id),
            bot_id: m.bot_id.clone(),
            kind: "decision".into(),
            title: m.question.as_ref().and_then(|q| q["title"].as_str()).unwrap_or("A draft for you").to_string(),
            detail: String::new(),
            status: "open".into(),
            deadline_at: None,
            blocking: true,
            money: false,
            created_at: m.created_at,
            expires_at: None,
        })
        .collect()
}

/// Every open question, then every parked one. Open ones in the waiting list's order (deadline soon,
/// blocking, money, the rest; oldest first). Cards of deleted Bots are left out.
pub fn list(app: &App) -> Value {
    waiting::sweep(app);
    let rows: Vec<Row> = waiting_rows(app).into_iter().chain(draft_rows(app)).filter(|r| app.db.bot(&r.bot_id).is_some()).collect();
    let as_item = |i: usize, r: &Row| waiting::Item {
        id: i as i64,
        bot_id: r.bot_id.clone(),
        kind: r.kind.clone(),
        title: String::new(),
        detail: String::new(),
        deadline_at: r.deadline_at,
        blocking: r.blocking,
        money_or_job: r.money,
        status: r.status.clone(),
        message_id: r.message_id,
        asked_count: 0,
        created_at: r.created_at,
        closed_at: None,
        expires_at: r.expires_at,
        outcome: None,
        who: None,
    };
    let mut open: Vec<waiting::Item> = rows.iter().enumerate().filter(|(_, r)| r.status == "open").map(|(i, r)| as_item(i, r)).collect();
    waiting::order(&mut open, now());
    let mut parked: Vec<&Row> = rows.iter().filter(|r| r.status == "parked").collect();
    parked.sort_by_key(|r| std::cmp::Reverse(r.created_at));
    let cards: Vec<Value> = open
        .iter()
        .map(|i| card_json(app, &rows[i.id as usize]))
        .chain(review_cards(app))
        .chain(parked.iter().map(|r| card_json(app, r)))
        .collect();
    let parked_n = parked.len();
    json!({ "cards": cards, "counts": { "open": cards.len() - parked_n, "parked": parked_n } })
}

/// One card per result waiting for review, oldest first. It only opens the result: the review tools
/// (Comment, Approve, Ask for changes, Reject) stay on the board or the file, never on the card.
fn review_cards(app: &App) -> Vec<Value> {
    review_cards_from(app, jobs::results_of)
}

/// `review_cards` with the results read by `results` (the results modules, or a test's own).
fn review_cards_from(app: &App, results: impl Fn(&App, i64) -> Vec<Value>) -> Vec<Value> {
    let jobs: Vec<(i64, String, String)> = app.db.with(|c| {
        let mut s = c.prepare("SELECT id, owner_bot, room_id FROM room_pieces WHERE state IN ('review', 'done', 'working') ORDER BY id").unwrap();
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().flatten().collect()
    });
    let mut out: Vec<(i64, Value)> = Vec::new();
    for (job, bot, room) in jobs {
        if app.db.bot(&bot).is_none() {
            continue;
        }
        let project = (!app.db.with(|c| requests::is_solo(c, &room))).then_some(room);
        for res in results(app, job).into_iter().filter(|x| x["state"] == "review") {
            let at = res["updatedAt"].as_i64().unwrap_or(0);
            out.push((
                at,
                json!({
                    "id": format!("r{}", res["id"].as_str().map(String::from).unwrap_or_else(|| res["id"].to_string())), "kind": "review",
                    "title": res["title"], "detail": "", "options": [], "botId": bot, "jobId": job, "job": app.db.with(|c| job_ref(c, Some(job))), "projectId": project,
                    "parked": false, "frees": 0, "at": at, "answerVia": "open", "messageId": null, "waitingId": null, "rule": null,
                    "deadlineAt": null, "expiresAt": null, "blocking": false, "money": false, "ref": res["ref"],
                }),
            ));
        }
    }
    out.sort_by_key(|(at, _)| *at);
    out.into_iter().map(|(_, v)| v).collect()
}

async fn list_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    Ok(Json(list(&app)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Bot, Db};
    use crate::runner::Config;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    struct W {
        app: Arc<App>,
        dir: PathBuf,
        anchor: Bot,
        mila: Bot,
    }
    impl Drop for W {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn world() -> W {
        let dir = std::env::temp_dir().join(format!("cards-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config {
                data_dir: dir.join("data"),
                workspace: dir.clone(),
                user_name: "Tester".into(),
                bin_dir: dir.clone(),
                api_url: "http://127.0.0.1:1".into(),
                bot_token: "t".repeat(24),
                run_timeout: Duration::from_secs(5),
                default_harness: "claude".into(),
            },
            None,
        );
        let anchor = app.db.create_bot("Anchor", "#fff", "bean", "none", None, true);
        let mila = app.db.create_bot("Mila", "#fff", "bean", "none", None, false);
        W { app, dir, anchor, mila }
    }

    fn cards(w: &W) -> Vec<Value> {
        list(&w.app)["cards"].as_array().cloned().unwrap()
    }

    fn by_title(w: &W, t: &str) -> Value {
        cards(w).into_iter().find(|c| c["title"] == t).unwrap_or_else(|| panic!("no card {t}"))
    }

    #[tokio::test]
    async fn every_kind_has_one_shape() {
        let w = world();
        let post = |b: &Bot, q: Value| w.app.post_card(&b.id, &q);
        post(&w.mila, json!({ "title": "Push to main?", "detail": "git push origin main", "options": ["Approve", "Deny"], "approval": true, "rule": "Ask before pushing" }));
        post(&w.anchor, json!({ "title": "Open a project: Fair", "options": ["Approve", "Deny"], "approval": true, "rule": rooms::PROPOSE_RULE }));
        post(&w.mila, json!({ "title": "Over to you: solve the captcha", "options": ["Done"], "handoff": true }));
        post(&w.mila, json!({ "title": "Save a login for example.com", "options": ["Save", "Cancel"], "loginForm": { "name": "x", "url": "https://example.com" } }));
        post(&w.mila, json!({ "title": "Which venue?", "options": ["A", "B"] }));
        post(&w.mila, json!({ "title": "Email to Ana", "draft": { "kind": "email", "status": "pending", "to": ["ana@example.com"] } }));
        post(&w.mila, json!({ "title": "Old draft", "draft": { "kind": "email", "status": "sent" } }));
        waiting::add_alert(&w.app, "Disk almost full", "");

        let all = cards(&w);
        let keys: std::collections::BTreeSet<String> = all[0].as_object().unwrap().keys().cloned().collect();
        for k in ["id", "kind", "title", "detail", "options", "botId", "jobId", "projectId", "parked", "frees", "at", "answerVia"] {
            assert!(keys.contains(k), "missing {k}");
        }
        assert!(all.iter().all(|c| c.as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>() == keys), "one shape");
        let kv = |t: &str| {
            let c = by_title(&w, t);
            (c["kind"].as_str().unwrap().to_string(), c["answerVia"].as_str().unwrap().to_string())
        };
        assert_eq!(kv("Push to main?"), ("approval".into(), "message".into()));
        assert_eq!(by_title(&w, "Push to main?")["rule"], "Ask before pushing");
        assert_eq!(kv("Open a project: Fair"), ("proposal".into(), "message".into()));
        assert_eq!(kv("Over to you: solve the captcha"), ("handoff".into(), "message".into()));
        assert_eq!(kv("Save a login for example.com"), ("login".into(), "login".into()));
        assert_eq!(kv("Which venue?"), ("question".into(), "message".into()));
        assert_eq!(kv("Email to Ana"), ("draft".into(), "draft".into()));
        assert_eq!(by_title(&w, "Email to Ana")["options"], json!(["Send", "Edit", "Discard"]));
        assert_eq!(kv("Disk almost full"), ("alert".into(), "waiting".into()));
        assert!(all.iter().all(|c| c["title"] != "Old draft"), "a sent draft asks nothing");
        assert_eq!(list(&w.app)["counts"]["open"], all.len());
        // Answered cards leave the list.
        let q = by_title(&w, "Which venue?");
        w.app.user_message(&w.mila.id, "A", Some((q["messageId"].as_i64().unwrap(), Some(0))), true).ok();
        assert!(cards(&w).iter().all(|c| c["title"] != "Which venue?"));
    }

    #[test]
    fn a_needs_you_note_names_its_job_and_project_and_what_it_frees() {
        let w = world();
        let room = "r_fair";
        w.app.db.with(|c| {
            c.execute("INSERT INTO rooms (id, name, lead_bot) VALUES (?, 'Fair', ?)", params![room, w.anchor.id]).unwrap();
            c.execute("INSERT INTO room_pieces (room_id, title, owner_bot, state, position) VALUES (?, 'Venue', ?, 'needs_you', 1)", params![room, w.mila.id]).unwrap();
            let p = c.last_insert_rowid();
            c.execute("INSERT INTO room_pieces (room_id, title, owner_bot, state, waits_on, position) VALUES (?, 'Posters', ?, 'waiting', ?, 2)", params![room, w.mila.id, p]).unwrap();
            c.execute("INSERT INTO room_notes (room_id, from_bot, kind, text, piece_id) VALUES (?, ?, 'needs_you', 'Pay the deposit?', ?)", params![room, w.mila.id, p]).unwrap();
        });
        let (p, note): (i64, i64) = w.app.db.with(|c| c.query_row("SELECT piece_id, id FROM room_notes", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap());
        let m = w.app.post_card(&w.mila.id, &json!({ "title": "Pay the deposit?", "options": ["OK", "No"], "room": { "id": room, "name": "Fair" }, "roomNote": note }));
        w.app.db.with(|c| c.execute("INSERT INTO room_cards (message_id, room_id, note_id) VALUES (?, ?, ?)", params![m.id, room, note]).unwrap());
        let c = by_title(&w, "Pay the deposit?");
        assert_eq!((c["kind"].as_str(), c["jobId"].as_i64(), c["projectId"].as_str(), c["frees"].as_i64()), (Some("needs_you"), Some(p), Some(room), Some(2)));
        assert_eq!(c["job"], json!({ "n": 1, "title": "Venue", "project": "Fair" }));
    }

    #[test]
    fn a_card_in_a_direct_request_names_its_job_but_no_project() {
        let w = world();
        let job = requests::make_job(&w.app, &w.mila.id, "Book the venue", "you");
        let m = w.app.post_card(&w.mila.id, &json!({ "title": "Pay $200?", "options": ["Approve", "Deny"], "approval": true }));
        w.app.db.with(|c| c.execute("INSERT INTO job_cards (message_id, piece_id) VALUES (?, ?)", params![m.id, job]).unwrap());
        let c = by_title(&w, "Pay $200?");
        assert_eq!((c["jobId"].as_i64(), c["projectId"].is_null(), c["money"].as_bool()), (Some(job), true, Some(true)));
        assert_eq!(c["job"], json!({ "n": 1, "title": "Book the venue", "project": null }), "the chip says For you");
    }

    #[test]
    fn parked_cards_come_last_and_say_so() {
        let w = world();
        let a = w.app.post_card(&w.mila.id, &json!({ "title": "First", "options": ["Yes", "No"] }));
        w.app.post_card(&w.mila.id, &json!({ "title": "Second", "options": ["Yes", "No"] }));
        w.app.db.with(|c| c.execute("UPDATE waiting SET status = 'parked' WHERE message_id = ?", [a.id]).unwrap());
        let all = cards(&w);
        assert_eq!((all[0]["title"].as_str(), all[1]["title"].as_str(), all[1]["parked"].as_bool()), (Some("Second"), Some("First"), Some(true)));
        assert_eq!(list(&w.app)["counts"], json!({ "open": 1, "parked": 1 }));
    }

    fn fake_results(_app: &App, job: i64) -> Vec<Value> {
        vec![
            json!({ "id": format!("a_{job}"), "kind": "dashboard", "title": "Pipeline this week", "ref": format!("/api/artifacts/a_{job}"), "state": "review", "updatedAt": 5 }),
            json!({ "id": "a_old", "kind": "page", "title": "Approved page", "ref": "/x", "state": "approved", "updatedAt": 1 }),
        ]
    }
    #[test]
    fn a_result_in_review_is_one_card_that_only_opens() {
        let w = world();
        let job = requests::make_job(&w.app, &w.mila.id, "Build the pipeline board", "you");
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'review' WHERE id = ?", [job]).unwrap());
        // The results modules are global; the test reads its own results instead of registering one.
        let mine: Vec<Value> = review_cards_from(&w.app, fake_results).into_iter().filter(|c| c["jobId"] == job).collect();
        assert_eq!(mine.len(), 1, "only the result in review");
        let c = &mine[0];
        assert_eq!((c["answerVia"].as_str(), c["options"].as_array().map(Vec::len), c["ref"].as_str()), (Some("open"), Some(0), Some(format!("/api/artifacts/a_{job}").as_str())));
        assert!(c["projectId"].is_null());
        let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>();
        w.app.post_card(&w.mila.id, &json!({ "title": "Which venue?", "options": ["A", "B"] }));
        assert_eq!(keys(c), keys(&by_title(&w, "Which venue?")), "same shape as every other card");
    }

    #[tokio::test]
    async fn only_the_owner_reads_the_list() {
        let w = world();
        assert!(list_api(State(w.app.clone()), Extension(Caller::Bot)).await.is_err());
        assert!(list_api(State(w.app.clone()), Extension(Caller::User)).await.is_ok());
    }
}
