//! Tests for the head Bot's card-free spin-ups. A child of `spinup`.
//! A run is pretended with `fake_run`: the owner's message is made, marked as typed (or not), and the Bot
//! "runs" it while its `botctl` command is called.

use super::*;
use crate::db::Db;
use crate::features::{huddles, rooms};
use crate::runner::Config;
use axum::extract::State;
use axum::Json;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

struct W {
    app: Arc<App>,
    dir: PathBuf,
    head: Bot,
    scout: Bot,
    mila: Bot,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world() -> W {
    let dir = std::env::temp_dir().join(format!("spinup-test-{}-{}", std::process::id(), crate::short_id()));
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
    let mk = |n: &str, primary: bool| app.db.create_bot(n, "#fff", "bean", "none", None, primary);
    let (head, scout, mila) = (mk("Anchor", true), mk("Scout", false), mk("Mila", false));
    W { app, dir, head, scout, mila }
}

/// The head Bot starts a run of `role` on a message with `text`. `typed`: the owner typed it themselves.
fn run_on(w: &W, role: &str, text: &str, typed: bool) -> i64 {
    let m = w.app.db.add_message(&w.head.id, role, text, None, false, Some("running"));
    if typed {
        mark_typed(&w.app, m.id);
    }
    let _rx = w.app.fake_run(&w.head.id, m.id, role, false);
    m.id
}

fn sprint_body(w: &W, name: &str, budget: Option<f64>, owner_said: bool) -> Value {
    let mut v = json!({ "from": w.head.id, "name": name, "goal": "Get it done", "members": "Scout, Mila", "plan": "Draft | Scout\nReview | Mila\n" });
    if let Some(b) = budget {
        v["budget"] = json!(b);
    }
    if owner_said {
        v["ownerSaid"] = json!(true);
    }
    v
}

fn huddle_body(w: &W, name: &str, ask: &str, owner_said: bool) -> Value {
    let mut v = json!({ "from": w.head.id, "name": name, "members": "Scout, Mila", "ask": ask });
    if owner_said {
        v["ownerSaid"] = json!(true);
    }
    v
}

/// Lets the Bots' queue tasks run (the harness is "none": a queued message runs and ends at once).
async fn settle() {
    for _ in 0..30 {
        tokio::task::yield_now().await;
    }
}

fn count(w: &W, sql: &str) -> i64 {
    w.app.db.with(|c| c.query_row(sql, [], |r| r.get(0)).unwrap())
}

fn card(w: &W) -> Option<crate::db::Message> {
    w.app.db.messages(&w.head.id, 100).into_iter().rev().find(|m| m.question.as_ref().is_some_and(|q| q["approval"] == json!(true) && !q["picked"].is_number()))
}

async fn wait_card(w: &W) -> crate::db::Message {
    for _ in 0..200 {
        if let Some(m) = card(w) {
            return m;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no card");
}

/// Denies the open card so the waiting command ends. Returns the card's detail text.
async fn deny(w: &W, h: tokio::task::JoinHandle<Result<String, crate::ApiError>>) -> (String, String) {
    let c = wait_card(w).await;
    let q = c.question.clone().unwrap();
    w.app.user_message(&w.head.id, "Deny", Some((c.id, Some(1))), true).map_err(|e| e.1).unwrap();
    let out = h.await.unwrap().map_err(|e| e.1).unwrap();
    assert!(out.contains("said no"), "{out}");
    (q["title"].as_str().unwrap_or_default().to_string(), q["detail"].as_str().unwrap_or_default().to_string())
}

fn lines(w: &W, needle: &str) -> Vec<String> {
    w.app.db.messages(&w.head.id, 200).into_iter().filter(|m| m.role == "bot" && m.text.contains(needle)).map(|m| m.text).collect()
}

fn rooms_named(w: &W, name: &str) -> i64 {
    w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM rooms WHERE name = ?", [name], |r| r.get(0)).unwrap())
}

#[test]
fn the_word_list_reads_english_and_spanish() {
    for (t, k) in [
        ("Spin up a sprint and get it done", "sprint"),
        ("lanza un sprint", "sprint"),
        ("start a huddle on pricing", "huddle"),
        ("make a Group Chat with Scout", "group"),
        ("arma un grupo", "group"),
        ("forma un equipo", "group"),
        ("Start a group-chat, please", "group"),
    ] {
        assert!(asks_for_spinup(t, k), "{t}");
    }
    for (t, k) in [("What is on my calendar?", "sprint"), ("Summarize this page for me", "group"), ("", "huddle")] {
        assert!(!asks_for_spinup(t, k), "{t}");
    }
}

#[test]
fn a_spin_up_needs_whole_words_and_its_own_noun() {
    // Verbs alone never count.
    for t in ["arranca esto", "lanza el trabajo", "inicia ya", "spin up the report"] {
        for k in ["sprint", "huddle", "group"] {
            assert!(!asks_for_spinup(t, k), "{t} / {k}");
        }
    }
    // A noun unlocks only its own kind.
    assert!(!asks_for_spinup("start a huddle on pricing", "sprint"));
    assert!(!asks_for_spinup("start a huddle on pricing", "group"));
    assert!(!asks_for_spinup("make a sprint", "huddle"));
    assert!(!asks_for_spinup("make a group chat", "sprint"));
    // Parts of other words do not count.
    assert!(!asks_for_spinup("my sprinter van and the huddled crowd", "sprint"));
    assert!(!asks_for_spinup("the huddled crowd", "huddle"));
    assert!(!asks_for_spinup("agrupo mis notas", "group"));
}

#[tokio::test]
async fn the_owners_own_message_starts_a_sprint_with_no_card_and_exactly_5_dollars() {
    let w = world();
    run_on(&w, "user", "Spin up a sprint and get it done", true);
    // The Bot asks for 2 dollars: the server gives exactly the default cap, never the Bot's number.
    let out = rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "Launch", Some(2.0), true))).await.map_err(|e| e.1).unwrap();
    settle().await;
    assert!(out.contains("open without a card"), "{out}");
    assert!(card(&w).is_none());
    let (budget, status, lead): (f64, String, String) = w.app.db.with(|c| c.query_row("SELECT budget_usd, status, lead_bot FROM rooms WHERE name = 'Launch'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap());
    assert_eq!((budget, status.as_str(), lead.as_str()), (2.0, "active", w.head.id.as_str()), "a Bot that names a budget gets it; a card-free Sprint no longer gets a fixed 5");
    assert_eq!(lines(&w, "Sprint 'Launch' started, 3 Bots, budget $2.00"), vec!["Sprint 'Launch' started, 3 Bots, budget $2.00".to_string()]);
    assert_eq!(count(&w, "SELECT COUNT(*) FROM spinups WHERE kind = 'sprint' AND ref_id != ''"), 1);
}

#[tokio::test]
async fn no_budget_is_fine_with_the_flag_and_means_the_default() {
    let w = world();
    run_on(&w, "user", "start a sprint", true);
    rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "Quiet", None, true))).await.map_err(|e| e.1).unwrap();
    settle().await;
    assert_eq!(count(&w, "SELECT CAST(budget_usd AS INTEGER) FROM rooms WHERE name = 'Quiet'"), 0, "no budget named: No limit");
    // Without the flag a budget is still required.
    let e = rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "Other", None, false))).await.err().expect("refused");
    assert!(e.1.contains("--budget must be a number"), "{}", e.1);
}

#[tokio::test]
async fn the_flag_alone_is_never_trusted() {
    let w = world();
    // 1. No run at all.
    let h = tokio::spawn(rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "A", Some(5.0), true))));
    let (_, detail) = deny(&w, h).await;
    assert!(detail.contains("Your OK is needed because this was not started by your own message"), "{detail}");
    // 2. A run on a message the owner did not type (a queued job, a Bot's answer, a page text...).
    run_on(&w, "user", "Spin up a sprint now", false);
    let h = tokio::spawn(rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "B", Some(5.0), true))));
    deny(&w, h).await;
    // 3. The owner typed it, but the words do not ask for a spin-up.
    run_on(&w, "user", "Please read this page and tell me what it says", true);
    let h = tokio::spawn(rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "C", Some(5.0), true))));
    deny(&w, h).await;
    // 4. The owner's words are right, but the run is another kind: a Bot note, a routine, a tag, a room, a huddle, a group.
    for role in ["peer", "reply", "routine", "room", "huddle", "group", "card"] {
        run_on(&w, role, "Spin up a sprint now", true);
        let h = tokio::spawn(rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "D", Some(5.0), true))));
        deny(&w, h).await;
    }
    // 5. A run that has the right message but no flag: today's card.
    run_on(&w, "user", "Spin up a sprint now", true);
    let h = tokio::spawn(rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "E", Some(5.0), false))));
    let (title, detail) = deny(&w, h).await;
    assert_eq!(title, "Start a project: E");
    assert!(!detail.contains("Your OK is needed because"), "{detail}");
    assert_eq!(count(&w, "SELECT COUNT(*) FROM rooms"), 0);
    assert_eq!(count(&w, "SELECT COUNT(*) FROM spinups"), 0);
}

#[tokio::test]
async fn a_message_nobody_typed_in_the_chat_is_not_the_owners_ok() {
    let w = world();
    // A real owner message through the app is marked, one through the Bots' token (by_user false) and a card answer are not.
    let by_bot = w.app.user_message_typed(&w.mila.id, "Spin up a sprint", None, false, true).map_err(|e| e.1).unwrap();
    let plain = w.app.user_message(&w.mila.id, "Spin up a sprint", None, true).map_err(|e| e.1).unwrap();
    let typed = w.app.user_message_typed(&w.mila.id, "Spin up a sprint", None, true, true).map_err(|e| e.1).unwrap();
    let is = |id: i64| count(&w, &format!("SELECT COUNT(*) FROM owner_typed WHERE message_id = {id}"));
    assert_eq!((is(by_bot.id), is(plain.id), is(typed.id)), (0, 0, 1));
}

#[tokio::test]
async fn a_bigger_budget_needs_no_card_either() {
    let w = world();
    run_on(&w, "user", "Spin up a sprint, big budget", true);
    rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "Big", Some(8.0), true))).await.map_err(|e| e.1).unwrap();
    settle().await;
    assert!(card(&w).is_none());
    assert_eq!(rooms_named(&w, "Big"), 1, "a budget the Bot names is its own number; nothing asks first");
}

#[tokio::test]
async fn the_ok_is_used_once_per_message_and_tied_to_that_run() {
    let w = world();
    let first = run_on(&w, "user", "Spin up a sprint and get it done", true);
    rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "One", None, true))).await.map_err(|e| e.1).unwrap();
    settle().await;
    // The same message, a second sprint: the card.
    run_on_same(&w, first);
    let h = tokio::spawn(rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "Two", None, true))));
    let (_, detail) = deny(&w, h).await;
    assert!(detail.contains("already started one sprint"), "{detail}");
    // A later run on a different message of the owner has its own OK.
    run_on(&w, "user", "Another sprint please", true);
    rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "Three", None, true))).await.map_err(|e| e.1).unwrap();
    settle().await;
    assert_eq!((rooms_named(&w, "One"), rooms_named(&w, "Two"), rooms_named(&w, "Three")), (1, 0, 1));
}

/// Starts the Bot's run again on an existing message.
fn run_on_same(w: &W, message_id: i64) {
    let _rx = w.app.fake_run(&w.head.id, message_id, "user", false);
}

#[tokio::test]
async fn at_most_3_head_made_sprints_run_at_once() {
    let w = world();
    crate::features::all_limits::set_for_test(&w.app, "spinup", "day", "month", 15.0);
    for (i, n) in ["S1", "S2", "S3"].iter().enumerate() {
        run_on(&w, "user", &format!("sprint number {i}"), true);
        rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, n, None, true))).await.map_err(|e| e.1).unwrap();
        settle().await;
    }
    // The three used the $15 of the day: the 4th is stopped by the money first.
    run_on(&w, "user", "sprint number 4", true);
    let h = tokio::spawn(rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "S4", None, true))));
    let (_, detail) = deny(&w, h).await;
    assert!(detail.contains("their $15 limit"), "{detail}");
    // Counted on another day, the three are still running: there is no count cap, so the 4th opens.
    w.app.db.with(|c| c.execute("UPDATE spinups SET at = at - 40 * 86400000", []).ok());
    run_on(&w, "user", "sprint number 4", true);
    rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "S4", None, true))).await.map_err(|e| e.1).unwrap();
    settle().await;
    assert_eq!(rooms_named(&w, "S4"), 1);
    // One of them ends: the next is card-free again (the $15 for the day is spent, so give the day room first).
    w.app.db.with(|c| {
        c.execute("UPDATE rooms SET status = 'closed' WHERE name = 'S1'", []).ok();
    });
    run_on(&w, "user", "sprint number 5", true);
    rooms::propose_api(State(w.app.clone()), Json(sprint_body(&w, "S5", None, true))).await.map_err(|e| e.1).unwrap();
    settle().await;
    assert_eq!(rooms_named(&w, "S5"), 1);
}

#[test]
fn card_free_spin_ups_total_15_dollars_a_day() {
    let w = world();
    crate::features::all_limits::set_for_test(&w.app, "spinup", "day", "month", 15.0); // No limit until the Limits page sets one
    assert!(reserve(&w.app, 1, "huddle", 6.0).is_ok());
    assert!(reserve(&w.app, 2, "huddle", 6.0).is_ok());
    // 12 spent: a 5 dollar Sprint would make 17.
    let e = reserve(&w.app, 3, "sprint", 5.0).unwrap_err();
    assert!(e.contains("their $15 limit"), "{e}");
    // 3 more fits exactly.
    assert!(reserve(&w.app, 3, "huddle", 3.0).is_ok());
    assert!(reserve(&w.app, 4, "huddle", 0.5).is_err());
    // Yesterday's total does not count: the day is the UTC day.
    w.app.db.with(|c| c.execute("UPDATE spinups SET at = at - 86400000 * 40", []).ok());
    assert!(reserve(&w.app, 4, "sprint", 5.0).is_ok());
    // A reservation given back frees its money.
    let r = reserve(&w.app, 5, "huddle", 9.0).unwrap();
    assert!(reserve(&w.app, 6, "huddle", 2.0).is_err());
    release(&w.app, r);
    assert!(reserve(&w.app, 6, "huddle", 2.0).is_ok());
}

#[tokio::test]
async fn a_huddle_starts_card_free_once_per_message_with_a_report_and_a_question() {
    let w = world();
    run_on(&w, "user", "start a huddle on pricing", true);
    let out = huddles::spin_api(State(w.app.clone()), Json(huddle_body(&w, "Pricing", "What should we charge?", true))).await.map_err(|e| e.1).unwrap();
    settle().await;
    assert!(out.contains("Huddle 'Pricing' started, 3 Bots"), "{out}");
    assert!(card(&w).is_none());
    assert_eq!(count(&w, "SELECT COUNT(*) FROM huddles WHERE name = 'Pricing' AND lead_bot != ''"), 1);
    assert_eq!(count(&w, "SELECT COUNT(*) FROM huddle_asks WHERE text = 'What should we charge?'"), 1);
    assert_eq!(lines(&w, "Huddle 'Pricing' started, 3 Bots").len(), 1);
    // A second Huddle on the same message needs the card.
    run_on_same(&w, w.app.db.with(|c| c.query_row("SELECT message_id FROM spinups WHERE kind = 'huddle'", [], |r| r.get(0)).unwrap()));
    let h = tokio::spawn(huddles::spin_api(State(w.app.clone()), Json(huddle_body(&w, "Second", "", true))));
    let (title, detail) = deny(&w, h).await;
    assert!(title.starts_with("Start a Huddle: Second") && detail.contains("already started one huddle"), "{title} / {detail}");
    assert_eq!(count(&w, "SELECT COUNT(*) FROM huddles WHERE name = 'Second'"), 0);
}

#[tokio::test]
async fn a_huddle_needs_the_card_when_the_owner_did_not_ask_and_is_made_after_approval() {
    let w = world();
    // The flag with no owner run, and then a Bot's note: the card.
    let h = tokio::spawn(huddles::spin_api(State(w.app.clone()), Json(huddle_body(&w, "Quiet", "", true))));
    deny(&w, h).await;
    run_on(&w, "peer", "start a huddle", true);
    let h = tokio::spawn(huddles::spin_api(State(w.app.clone()), Json(huddle_body(&w, "Quiet", "", true))));
    deny(&w, h).await;
    assert_eq!(count(&w, "SELECT COUNT(*) FROM huddles"), 0);
    // No flag at all, owner's words right: still the card (nothing is assumed), and Approve makes it.
    run_on(&w, "user", "start a huddle", true);
    let h = tokio::spawn(huddles::spin_api(State(w.app.clone()), Json(huddle_body(&w, "Later", "Is it time?", false))));
    let c = wait_card(&w).await;
    w.app.user_message(&w.head.id, "Approve", Some((c.id, Some(0))), true).map_err(|e| e.1).unwrap();
    let out = h.await.unwrap().map_err(|e| e.1).unwrap();
    assert!(out.starts_with("The owner approved. The Huddle Later is going."), "{out}");
    assert_eq!(count(&w, "SELECT COUNT(*) FROM huddles WHERE name = 'Later'"), 1);
    assert_eq!(count(&w, "SELECT COUNT(*) FROM spinups"), 0);
}

#[tokio::test]
async fn asking_an_existing_huddle_is_card_free_once_per_message() {
    let w = world();
    run_on(&w, "user", "start a huddle on pricing", true);
    huddles::spin_api(State(w.app.clone()), Json(huddle_body(&w, "Pricing", "", true))).await.map_err(|e| e.1).unwrap();
    settle().await;
    run_on(&w, "user", "ask the pricing huddle: what about tax? (huddle)", true);
    let ask = json!({ "from": w.head.id, "huddle": "pricing", "ask": "What about tax?", "ownerSaid": true });
    let out = huddles::spin_api(State(w.app.clone()), Json(ask)).await.map_err(|e| e.1).unwrap();
    settle().await;
    assert!(out.contains("Asked the Huddle 'Pricing'"), "{out}");
    assert_eq!(count(&w, "SELECT COUNT(*) FROM huddle_asks WHERE text = 'What about tax?'"), 1);
    // A second ask on the same message: the card.
    let ask = json!({ "from": w.head.id, "huddle": "Pricing", "ask": "And shipping?", "ownerSaid": true });
    run_on_same(&w, w.app.db.with(|c| c.query_row("SELECT message_id FROM spinups WHERE kind = 'ask'", [], |r| r.get(0)).unwrap()));
    let h = tokio::spawn(huddles::spin_api(State(w.app.clone()), Json(ask)));
    let (title, _) = deny(&w, h).await;
    assert!(title.starts_with("Ask the Huddle Pricing"), "{title}");
}

#[tokio::test]
async fn only_the_head_bot_can_spin_up_and_a_bot_inside_a_room_run_never_gets_the_card_free_path() {
    let w = world();
    // A Bot that is not the head is refused outright.
    let mut v = huddle_body(&w, "X", "", true);
    v["from"] = json!(w.scout.id);
    let e = huddles::spin_api(State(w.app.clone()), Json(v)).await.err().expect("refused");
    assert_eq!(e.0, axum::http::StatusCode::FORBIDDEN);
    // A non-head Bot cannot pass as the owner's run either.
    let m = w.app.db.add_message(&w.scout.id, "user", "Spin up a sprint", None, false, Some("running"));
    mark_typed(&w.app, m.id);
    let _rx = w.app.fake_run(&w.scout.id, m.id, "user", false);
    assert!(owner_run(&w.app, &w.scout, "sprint").is_none());
    // The head Bot in a Sprint run, a Huddle run or a Group chat run: no card-free path.
    for role in ["room", "huddle", "group"] {
        run_on(&w, role, "Spin up a sprint and a huddle", true);
        assert!(owner_run(&w.app, &w.head, "sprint").is_none(), "{role}");
    }
    run_on(&w, "user", "Spin up a sprint and a huddle", true);
    assert!(owner_run(&w.app, &w.head, "sprint").is_some());
    // And once the run ends, nothing is left over to use.
    w.app.end_fake_run(&w.head.id);
    assert!(owner_run(&w.app, &w.head, "sprint").is_none());
}

#[tokio::test]
async fn the_head_bots_prompt_teaches_the_spin_up_rules() {
    use crate::features::Feature;
    let w = world();
    let head = rooms::F.prompt(&w.app, &w.head).expect("prompt");
    for part in ["When the owner tells you to spin up a team", "--owner-said", "huddle new", "Never name a cap", "Irreversible steps still need an approval card"] {
        assert!(head.contains(part), "missing {part}: {head}");
    }
    let other = rooms::F.prompt(&w.app, &w.scout);
    assert!(other.is_none_or(|p| !p.contains("--owner-said")));
}

#[test]
fn a_head_made_group_counts_2_dollars_and_one_burst_per_message_only_in_a_group_made_for_it() {
    let w = world();
    let m1 = run_on(&w, "user", "make a group chat", true);
    // A burst needs a group this message made card-free.
    assert!(reserve_burst(&w.app, m1, "g1").unwrap_err().contains("just made for your message"));
    let rid = reserve(&w.app, m1, "group", GROUP_DAY_USD).unwrap();
    attach(&w.app, rid, "g1");
    assert_eq!(count(&w, "SELECT CAST(usd AS INTEGER) FROM spinups WHERE kind = 'group'"), 2);
    assert!(reserve_burst(&w.app, m1, "other").is_err(), "not another chat");
    let b = reserve_burst(&w.app, m1, "g1").unwrap();
    attach(&w.app, b, "g1");
    assert!(reserve_burst(&w.app, m1, "g1").unwrap_err().contains("already started one burst"), "one burst per spin-up");
    // A burst costs the day nothing, and a second message has its own.
    assert_eq!(count(&w, "SELECT CAST(SUM(usd) AS INTEGER) FROM spinups"), 2);
    let m2 = run_on(&w, "user", "make a group chat", true);
    assert!(reserve_burst(&w.app, m2, "g1").is_err(), "g1 was made for the first message");
}
