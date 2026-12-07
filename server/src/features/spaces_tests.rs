//! Tests for Spaces: owner-only routes (a Bot's token is refused), recall order, archive and delete rules.

use super::*;
use crate::db::Db;
use crate::features::recall::{self, NewCard, Saved};
use crate::runner::{App, Config};
use axum::http::StatusCode;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

struct W {
    app: Arc<App>,
    dir: PathBuf,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world() -> W {
    let dir = std::env::temp_dir().join(format!("spaces-test-{}-{}", std::process::id(), crate::short_id()));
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
    W { app, dir }
}

fn refused<T>(r: Result<T, ApiError>) -> StatusCode {
    match r {
        Ok(_) => panic!("a Bot's token must be refused"),
        Err(e) => e.0,
    }
}

fn mem(c: &Connection, scope: &str, text: &str) {
    assert!(matches!(recall::save_card(c, &NewCard::new(scope, text, "user")), Saved::New(_)), "{text}");
}

fn cards_in(c: &Connection, scope: &str) -> i64 {
    c.query_row("SELECT COUNT(*) FROM mem_cards WHERE scope = ?", [scope], |r| r.get(0)).unwrap()
}

async fn make(w: &W, name: &str) -> String {
    let Json(v) = create(State(w.app.clone()), Extension(Caller::User), Json(json!({ "name": name }))).await.unwrap();
    v["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn a_bots_token_reaches_none_of_the_routes() {
    let w = world();
    let id = make(&w, "Launch").await;
    let b = Extension(Caller::Bot);
    let s = || State(w.app.clone());
    let q = || Query(HashMap::new());
    assert_eq!(refused(list(s(), b.clone(), q()).await), StatusCode::FORBIDDEN);
    assert_eq!(refused(create(s(), b.clone(), Json(json!({ "name": "x" }))).await), StatusCode::FORBIDDEN);
    assert_eq!(refused(one(s(), b.clone(), Path(id.clone())).await), StatusCode::FORBIDDEN);
    assert_eq!(refused(update(s(), b.clone(), Path(id.clone()), Json(json!({ "archived": true }))).await), StatusCode::FORBIDDEN);
    assert_eq!(refused(remove(s(), b.clone(), Path(id.clone()), q()).await), StatusCode::FORBIDDEN);
    assert_eq!(refused(restore(s(), b.clone(), Path(id.clone())).await), StatusCode::FORBIDDEN);
    assert_eq!(refused(add_item(s(), b.clone(), Path(id.clone()), Json(json!({ "kind": "chat", "refId": "x" }))).await), StatusCode::FORBIDDEN);
    assert_eq!(refused(remove_item(s(), b.clone(), Path(id.clone()), q()).await), StatusCode::FORBIDDEN);
    assert_eq!(refused(of(s(), b, q()).await), StatusCode::FORBIDDEN);
    // nothing changed
    assert!(w.app.db.with(|c| exists(c, &id)));
}

#[test]
fn space_cards_come_first_and_never_reach_a_chat_outside_the_space() {
    let w = world();
    w.app.db.with(|c| {
        let space = scope_of("abc");
        for t in [
            "Launch budget review is every Monday morning.",
            "Launch budget review needs the finance sheet first.",
            "Launch budget review owner is Ana.",
            "Launch budget review slipped one week in May.",
        ] {
            mem(c, &space, t);
        }
        for t in [
            "Rob likes the launch budget review short.",
            "Launch budget review notes live in the shared folder.",
            "Mila handles the launch budget review slides.",
            "Anchor reminds Rob about the launch budget review.",
            "The launch budget review room is booked at ten.",
        ] {
            mem(c, if t.starts_with("Rob") || t.starts_with("Launch") { "shared" } else { "bot1" }, t);
        }
        let none = HashSet::new();
        let found = recall::find_in_space(c, &space, &["bot1", "shared"], "launch budget review", None, &none, recall::MAX_CARDS, recall::MAX_TOKENS);
        assert_eq!(found.len(), 6, "the cap holds: {:?}", found.iter().map(|f| &f.text).collect::<Vec<_>>());
        // The first three are the Space's, and only three of them: the slots are reserved, not taken over.
        assert!(found[..3].iter().all(|f| f.scope == space), "{found:?}");
        assert_eq!(found.iter().filter(|f| f.scope == space).count(), 3);
        // A chat outside the Space reads only its own and shared scopes: no card of the Space.
        let outside = recall::find(c, &["bot1", "shared"], "launch budget review", None, &none, recall::MAX_CARDS, recall::MAX_TOKENS);
        assert!(!outside.is_empty());
        assert!(outside.iter().all(|f| f.scope != space), "{outside:?}");
        // With nothing from the Space the cap is filled by the Bot's own and shared ones, as before.
        let other = recall::find_in_space(c, &scope_of("zzz"), &["bot1", "shared"], "launch budget review", None, &none, recall::MAX_CARDS, recall::MAX_TOKENS);
        assert_eq!(other.len(), outside.len());
    });
}

#[test]
fn a_chat_is_in_one_space_and_archive_hides_it_from_recall_but_keeps_the_memory() {
    let w = world();
    w.app.db.with(|c| {
        c.execute("INSERT INTO spaces (id, name, created_at, archived) VALUES ('s1', 'One', 1, 0), ('s2', 'Two', 2, 0)", []).unwrap();
        c.execute("INSERT INTO space_items (space_id, kind, ref_id, added_at) VALUES ('s1', 'chat', 'b1', 1), ('s1', 'group', 'g1', 1)", []).unwrap();
        assert_eq!(space_of(c, "chat", "b1").as_deref(), Some("s1"));
        assert_eq!(space_of(c, "group", "g1").as_deref(), Some("s1"));
        assert_eq!(space_of(c, "chat", "other"), None);
        mem(c, &scope_of("s1"), "Keep this card when the Space is archived.");
        c.execute("UPDATE spaces SET archived = 1 WHERE id = 's1'", []).unwrap();
        assert_eq!(space_of(c, "chat", "b1"), None, "an archived Space gives no memory to its chats");
        assert_eq!(cards_in(c, &scope_of("s1")), 1, "memory is kept");
    });
}

#[tokio::test]
async fn adding_moves_a_chat_and_delete_goes_through_the_trash_before_the_memory_is_dropped() {
    let w = world();
    let bot = w.app.db.create_bot("Mila", "#fff", "visor", "none", None, false);
    let (a, b) = (make(&w, "Alpha").await, make(&w, "Beta").await);
    let user = || Extension(Caller::User);
    let st = || State(w.app.clone());
    add_item(st(), user(), Path(a.clone()), Json(json!({ "kind": "chat", "refId": bot.id }))).await.unwrap();
    add_item(st(), user(), Path(b.clone()), Json(json!({ "kind": "chat", "refId": bot.id }))).await.unwrap();
    assert_eq!(w.app.db.with(|c| space_of(c, "chat", &bot.id)), Some(b.clone()), "a chat moves");
    let Json(v) = one(st(), user(), Path(a.clone())).await.unwrap();
    assert_eq!(v["items"].as_array().unwrap().len(), 0);
    assert_eq!(refused(add_item(st(), user(), Path(a.clone()), Json(json!({ "kind": "chat", "refId": "nobody" }))).await), StatusCode::BAD_REQUEST);

    // Space memory: add, export, forget by the ordinary memory routes' functions.
    w.app.db.with(|c| mem(c, &scope_of(&a), "Alpha holds the plan for the autumn launch."));
    let names = w.app.db.with(scope_names);
    let j = w.app.db.with(|c| recall::export_json(c, &names));
    assert_eq!(j["memories"][0]["scopeName"], json!("Space: Alpha"), "the export names the Space");
    assert!(recall::export_md(&j).contains("Space: Alpha"));
    let removed = w.app.db.with(|c| recall::forget_where(c, "scope = ?", &[&scope_of(&a)]));
    assert_eq!(removed.len(), 1, "forget reaches Space cards");
    w.app.db.with(|c| mem(c, &scope_of(&a), "Alpha holds the plan for the autumn launch."));
    w.app.db.with(|c| c.execute("DELETE FROM mem_forgotten", []).ok());

    // Archive keeps everything; a first delete only moves to the Trash; purge needs the Trash.
    update(st(), user(), Path(a.clone()), Json(json!({ "archived": true }))).await.unwrap();
    assert_eq!(w.app.db.with(|c| cards_in(c, &scope_of(&a))), 1);
    assert_eq!(refused(remove(st(), user(), Path(a.clone()), Query([("purge".to_string(), "1".to_string())].into())).await), StatusCode::BAD_REQUEST);
    remove(st(), user(), Path(a.clone()), Query(HashMap::new())).await.unwrap();
    assert_eq!(w.app.db.with(|c| cards_in(c, &scope_of(&a))), 1, "the Trash keeps the memory");
    restore(st(), user(), Path(a.clone())).await.unwrap();
    remove(st(), user(), Path(a.clone()), Query(HashMap::new())).await.unwrap();
    remove(st(), user(), Path(a.clone()), Query([("purge".to_string(), "1".to_string())].into())).await.unwrap();
    assert_eq!(w.app.db.with(|c| cards_in(c, &scope_of(&a))), 0, "deleting for good drops the memory");
    assert!(!w.app.db.with(|c| c.query_row("SELECT 1 FROM spaces WHERE id = ?", [&a], |_| Ok(())).is_ok()));
}

#[test]
fn the_export_can_be_one_scope_and_a_bot_cannot_copy_a_space_card() {
    let w = world();
    w.app.db.with(|c| {
        mem(c, &scope_of("s1"), "Space one keeps the vendor list.");
        mem(c, "shared", "Everyone knows the office opens at nine.");
        let j = recall::export_json_scope(c, &HashMap::new(), Some(&scope_of("s1")));
        assert_eq!(j["memories"].as_array().unwrap().len(), 1, "only that Space");
        assert_eq!(recall::export_json_scope(c, &HashMap::new(), None)["memories"].as_array().unwrap().len(), 2);
    });
    assert!(recall::copies_space_card(&w.app, "Space one keeps the vendor list."));
    assert!(!recall::copies_space_card(&w.app, "Everyone knows the office opens at nine."));
}

#[tokio::test]
async fn a_group_run_gets_space_cards_only_and_labelled_and_a_group_outside_gets_none() {
    let w = world();
    let bot = w.app.db.create_bot("Mila", "#fff", "visor", "none", None, false);
    w.app.db.with(|c| {
        c.execute("INSERT INTO spaces (id, name, created_at, archived) VALUES ('s1', 'Launch', 1, 0)", []).unwrap();
        c.execute("INSERT INTO space_items (space_id, kind, ref_id, added_at) VALUES ('s1', 'group', 'g-in', 1)", []).unwrap();
        mem(c, &scope_of("s1"), "The vendor budget review happens every Friday.");
        mem(c, &bot.id, "The vendor budget review is Mila's private habit.");
        for (gid, mid) in [("g-in", 1_i64), ("g-out", 2)] {
            c.execute("INSERT INTO group_messages (id, group_id, text, full_text, created_at) VALUES (?, ?, 'vendor budget review when', 'x', 1)", params![mid, gid]).unwrap();
        }
    });
    let mk = |gid: &str, trig: i64| {
        let m = w.app.db.add_message(&bot.id, "group", "whole prompt", None, false, Some("queued"));
        w.app.db.with(|c| c.execute("INSERT INTO group_runs (message_id, group_id, turn_id, bot_id, role, trigger_id, done) VALUES (?, ?, 1, ?, 'answer', ?, 0)", params![m.id, gid, bot.id, trig]).unwrap());
        m
    };
    let inside = recall::notes_for(&w.app, &bot, &mk("g-in", 1)).await.expect("a group in the Space gets notes");
    assert!(inside.contains("Notes from the Space \"Launch\""), "{inside}");
    assert!(inside.contains("every Friday"));
    assert!(!inside.contains("private habit"), "a Group run never gets the Bot's own cards");
    assert!(recall::notes_for(&w.app, &bot, &mk("g-out", 2)).await.is_none(), "a group outside the Space gets nothing");
}

#[tokio::test]
async fn the_owners_own_remember_is_saved_even_when_it_matches_a_space_card_but_a_bots_own_save_is_not() {
    let w = world();
    let bot = w.app.db.create_bot("Echo", "#888888", "circle", "claude", None, false);
    let line = "Space one keeps the vendor list.";
    w.app.db.with(|c| mem(c, &scope_of("s1"), line));
    assert!(recall::copies_space_card(&w.app, line));
    let saw = |r: Result<String, ApiError>| r.ok().unwrap_or_default();
    // A Bot saving it on its own (no owner message behind it): refused.
    assert!(saw(crate::features::memory::remember_for_test(&w.app, &bot, false, "Echo", line, None)).contains("already kept in a Space"));
    // A Bot working on a message from another Bot: still its own doing.
    let other = w.app.db.add_message_from(&bot.id, "user", &format!("Remember {line}"), None, false, None, Some("some-bot"));
    assert!(saw(crate::features::memory::remember_for_test(&w.app, &bot, false, "Echo", line, Some(other.id))).contains("already kept in a Space"));
    // The owner typed a message that is not a "remember": the Bot saving that line on its own is still refused.
    let chat = w.app.db.add_message(&bot.id, "user", "What do we know about vendors?", None, false, None);
    assert!(saw(crate::features::memory::remember_for_test(&w.app, &bot, false, "Echo", line, Some(chat.id))).contains("already kept in a Space"));
    // The route a Bot's token uses posts with by_user = false, typed = false: no owner mark, so no pass.
    let posted = w.app.user_message_typed(&bot.id, &format!("Remember {line}"), None, false, false).unwrap();
    assert!(!crate::features::spinup::owner_typed(&w.app, posted.id));
    // The owner typed "remember X": always saved, even though X is a Space card.
    // The same words posted by a Bot (POST /api/bots/{id}/messages: never marked as typed by the owner): still refused.
    let faked = w.app.db.add_message(&bot.id, "user", &format!("Remember {line}"), None, false, None);
    assert!(saw(crate::features::memory::remember_for_test(&w.app, &bot, false, "Echo", line, Some(faked.id))).contains("already kept in a Space"), "a Bot cannot pass as the owner");
    assert!(saw(crate::features::memory::journal_for_test(&w.app, &bot, false, "Echo", line, Some(faked.id))).contains("already kept in a Space"));
    let ask = w.app.db.add_message(&bot.id, "user", &format!("Remember {line}"), None, false, None);
    crate::features::spinup::mark_typed(&w.app, ask.id); // what the owner's typed message gets
    assert!(saw(crate::features::memory::remember_for_test(&w.app, &bot, false, "Echo", line, Some(ask.id))).starts_with("Remembered"));
    assert!(saw(crate::features::memory::journal_for_test(&w.app, &bot, false, "Echo", line, None)).contains("already kept in a Space"));
    let j = saw(crate::features::memory::journal_for_test(&w.app, &bot, false, "Echo", line, Some(ask.id)));
    assert!(!j.is_empty() && !j.contains("already kept in a Space"), "the owner's own journal line is saved: {j}");
    // A Bot saving the owner's marked "remember X" with --shared (memory not its own) is saved too; its own copy to the shared memory is refused.
    assert!(!saw(crate::features::memory::remember_for_test(&w.app, &bot, true, "Echo", line, Some(ask.id))).contains("already kept in a Space"), "shared save of the owner's remember");
    assert!(!saw(crate::features::memory::journal_for_test(&w.app, &bot, true, "Echo", line, Some(ask.id))).contains("already kept in a Space"));
    assert!(saw(crate::features::memory::remember_for_test(&w.app, &bot, true, "Echo", line, None)).contains("already kept in a Space"), "shared copy on its own is refused");
    assert!(saw(crate::features::memory::remember_for_test(&w.app, &bot, true, "Echo", line, Some(faked.id))).contains("already kept in a Space"));
    // Another Bot cannot use this Bot's owner message.
    let other_bot = w.app.db.create_bot("Other", "#777777", "circle", "claude", None, false);
    assert!(saw(crate::features::memory::remember_for_test(&w.app, &other_bot, false, "Other", line, Some(ask.id))).contains("already kept in a Space"), "another Bot's message id");
}
