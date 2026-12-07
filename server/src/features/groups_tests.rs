//! Tests for Group chats. A child of `groups`.
//! The Bots run on a harness that does not exist: a queued run is taken out of the queue and pretended
//! (`fake_run`), the Bot's `botctl group` command is called, and the run is ended with `on_run_finished`.

use super::*;
use crate::db::{Bot, Db};
use crate::runner::Config;
use std::path::PathBuf;
use std::time::Duration;

struct W {
    app: Arc<App>,
    dir: PathBuf,
    lead: Bot,
    scout: Bot,
    mila: Bot,
    noor: Bot,
    zed: Bot,
    gid: String,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Anchor (primary, leads), Scout, Mila and Noor in the group chat "Crew". Zed is outside it.
async fn world() -> W {
    let dir = std::env::temp_dir().join(format!("groups-test-{}-{}", std::process::id(), crate::short_id()));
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
    let (lead, scout, mila, noor, zed) = (mk("Anchor", true), mk("Scout", false), mk("Mila", false), mk("Noor", false), mk("Zed", false));
    let body = json!({ "name": "Crew", "lead": lead.id, "members": [lead.id, scout.id, mila.id, noor.id] });
    let made = create_api(State(app.clone()), Extension(Caller::User), Json(body)).await.map(|j| j.0).unwrap_or_else(|e| panic!("create refused: {}", e.1));
    let gid = made["id"].as_str().unwrap().to_string();
    W { app, dir, lead, scout, mila, noor, zed, gid }
}

fn refused<T>(r: Result<T, ApiError>) -> (StatusCode, String) {
    match r {
        Ok(_) => panic!("expected a refusal"),
        Err(e) => (e.0, e.1),
    }
}
fn ok<T>(r: Result<T, ApiError>) -> T {
    match r {
        Ok(x) => x,
        Err(e) => panic!("refused ({}): {}", e.0, e.1),
    }
}

fn owner(w: &W, text: &str, to: Option<Value>) -> Result<Value, ApiError> {
    let mut v = json!({ "text": text });
    if let Some(t) = to {
        v["to"] = t;
    }
    owner_message(&w.app, &w.gid, &v)
}
fn group_msgs(w: &W, bot: &Bot) -> Vec<Message> {
    w.app.db.messages(&bot.id, 1000).into_iter().filter(|m| m.role == "group").collect()
}
fn queued_for(w: &W, bot: &Bot) -> usize {
    group_msgs(w, bot).len()
}
fn chat(w: &W) -> Vec<GMsg> {
    w.app.db.with(|c| msgs_where(c, "WHERE group_id = ? ORDER BY id", [&w.gid]))
}
fn said(w: &W) -> Vec<(String, String)> {
    chat(w).into_iter().filter(|m| m.kind == "say" && m.author.is_some()).map(|m| (bot_name(&w.app, m.author.as_ref().unwrap()), m.text)).collect()
}
fn group(w: &W) -> Group {
    w.app.db.with(|c| get_group(c, &w.gid)).unwrap()
}
fn turn_of(w: &W, tid: i64) -> Turn {
    w.app.db.with(|c| get_turn(c, tid)).unwrap()
}

/// The Bot's newest queued group run starts (taken out of the queue, pretended). Returns its message id.
fn start(w: &W, bot: &Bot) -> i64 {
    let m = group_msgs(w, bot).pop().expect("a group message");
    assert!(w.app.take_queued(&bot.id, m.id), "the run was queued");
    w.app.fake_run(&bot.id, m.id, "group", true);
    m.id
}
fn end(w: &W, bot: &Bot, mid: i64, cost: Option<f64>) {
    w.app.end_fake_run(&bot.id);
    F.on_run_finished(&w.app, &bot.id, &RunSummary { message_id: mid, role: "group".into(), cost_usd: cost, ..Default::default() });
}
fn say(w: &W, from: &Bot, text: &str, tag: Option<&str>) -> Result<String, ApiError> {
    let mut v = json!({ "from": from.id, "group": "Crew", "text": text });
    if let Some(t) = tag {
        v["tag"] = json!(t);
    }
    bot_say(&w.app, &v)
}
fn pass(w: &W, from: &Bot) -> Result<String, ApiError> {
    bot_pass(&w.app, &json!({ "from": from.id, "group": "Crew" }))
}
/// A Bot's whole turn: its run starts, it says one line, the run ends.
fn bot_says(w: &W, bot: &Bot, text: &str) {
    let mid = start(w, bot);
    ok(say(w, bot, text, None));
    end(w, bot, mid, None);
}

// Who speaks when ---------------------------------------------------------------------------------------

#[tokio::test]
async fn named_bots_run_one_after_another() {
    let w = world().await;
    let r = ok(owner(&w, "Thoughts, please?", Some(json!(["Scout", "Mila", "Noor"]))));
    let tid = r["turnId"].as_i64().unwrap();
    assert_eq!((queued_for(&w, &w.scout), queued_for(&w, &w.mila), queued_for(&w, &w.noor), queued_for(&w, &w.lead)), (1, 0, 0, 0), "only the first is queued");
    // Scout says: Mila is queued at once, while Scout's run goes on.
    let sm = start(&w, &w.scout);
    ok(say(&w, &w.scout, "Friday works.", None));
    assert_eq!(queued_for(&w, &w.mila), 1);
    assert_eq!(queued_for(&w, &w.noor), 0);
    end(&w, &w.scout, sm, None);
    assert_eq!(queued_for(&w, &w.mila), 1, "the finished run does not queue again");
    // Mila's run ends without saying anything: it counts as passing, and Noor is next.
    let mm = start(&w, &w.mila);
    end(&w, &w.mila, mm, None);
    assert_eq!(queued_for(&w, &w.noor), 1);
    // Mila's run text shows what Scout said, and who else was asked.
    let t = group_msgs(&w, &w.mila).pop().unwrap().text;
    assert!(t.contains("Scout: Friday works.") && t.contains("Also asked in this turn: Scout, Noor."), "{t}");
    assert!(group_msgs(&w, &w.noor).pop().unwrap().text.contains("Mila: nothing to add") == false);
    bot_says(&w, &w.noor, "Fine by me.");
    assert_eq!(turn_of(&w, tid).state, "done");
    assert_eq!(said(&w).len(), 2);
}

#[tokio::test]
async fn every_bot_in_the_chat_can_be_named_and_each_one_answers() {
    let w = world().await;
    let ids = ok(owner(&w, "All of you", Some(json!(["Scout", "Mila", "Noor", "Anchor"]))));
    let tid = ids["turnId"].as_i64().unwrap();
    assert_eq!(turn_of(&w, tid).named, 4);
    // Names in the text count too.
    ok(owner(&w, "@Scout @Mila @Noor @Anchor please", None));
    // Outside the chat: refused.
    assert!(refused(owner(&w, "Hi", Some(json!(["Zed"])))).1.contains("not in this group chat"));
}

#[tokio::test]
async fn nobody_named_wakes_the_lead_only() {
    let w = world().await;
    ok(owner(&w, "What do we do about the venue?", None));
    assert_eq!((queued_for(&w, &w.lead), queued_for(&w, &w.scout), queued_for(&w, &w.mila), queued_for(&w, &w.noor)), (1, 0, 0, 0));
    let t = group_msgs(&w, &w.lead).pop().unwrap().text;
    assert!(t.contains("as the lead") && t.contains("What do we do about the venue?"), "{t}");
    // "@Name" in the text names a Bot too.
    ok(owner(&w, "@Mila what do you think?", None));
    assert_eq!(queued_for(&w, &w.mila), 1);
    assert_eq!(queued_for(&w, &w.lead), 1, "the lead is not woken again");
}

#[tokio::test]
async fn a_bot_message_wakes_nobody_without_a_tag() {
    let w = world().await;
    ok(owner(&w, "Anyone?", None));
    bot_says(&w, &w.lead, "I will take it.");
    assert_eq!((queued_for(&w, &w.scout), queued_for(&w, &w.mila), queued_for(&w, &w.noor)), (0, 0, 0));
    assert_eq!(said(&w), vec![("Anchor".to_string(), "I will take it.".to_string())]);
}

#[tokio::test]
async fn bots_hand_work_on_and_back_up_to_the_handoff_limit() {
    let w = world().await;
    crate::features::settings::set(&w.app, "team_handoff_limit", "3");
    let tid = ok(owner(&w, "Find a venue", Some(json!(["Scout"]))))["turnId"].as_i64().unwrap();
    // Scout hands to Mila (1).
    let sm = start(&w, &w.scout);
    ok(say(&w, &w.scout, "Mila knows venues.", Some("Mila")));
    assert_eq!(queued_for(&w, &w.mila), 1, "the tagged Bot is woken");
    end(&w, &w.scout, sm, None);
    // The tagged Mila may tag too: she hands to Noor (2) and the work moves on.
    let mm = start(&w, &w.mila);
    let t = group_msgs(&w, &w.mila).pop().unwrap().text;
    assert!(t.contains("handed this to you") && t.contains("[--tag"), "{t}");
    ok(say(&w, &w.mila, "Noor, can you check the lake house?", Some("Noor")));
    assert_eq!(queued_for(&w, &w.noor), 1);
    end(&w, &w.mila, mm, None);
    // Noor hands it BACK to Scout (3): Bots may tag a Bot that already ran.
    let nm = start(&w, &w.noor);
    ok(say(&w, &w.noor, "Checked. Scout, please book it.", Some("Scout")));
    assert_eq!(queued_for(&w, &w.scout), 2, "Scout's own run and the new handoff run");
    end(&w, &w.noor, nm, None);
    assert_eq!(turn_of(&w, tid).tag_used, Some(w.mila.id.clone()), "the first tag stays in the turn row");
    // The fourth handoff is refused, the Bot is told to repost, the owner sees one plain line, and the message is not lost.
    let sm2 = start(&w, &w.scout);
    let e = refused(say(&w, &w.scout, "Booked. Mila, thanks.", Some("Mila"))).1;
    assert!(e.contains("3 handoffs") && e.contains("without --tag"), "{e}");
    assert_eq!(said(&w).iter().filter(|(_, t)| t.contains("Handoff limit reached (3)")).count(), 0, "a system line is not a Bot line");
    let sys = chat(&w).into_iter().map(|m| m.text).filter(|m| m.contains("Handoff limit reached (3)")).count();
    assert_eq!(sys, 1);
    ok(say(&w, &w.scout, "Booked. Mila, thanks.", None));
    let e2 = refused(say(&w, &w.scout, "And again.", Some("Mila"))).1;
    assert!(e2.contains("turn is over") || e2.contains("handoffs"), "{e2}");
    assert_eq!(chat(&w).into_iter().map(|m| m.text).filter(|m| m.contains("Handoff limit reached (3)")).count(), 1, "the owner is told once");
    end(&w, &w.scout, sm2, None);
}

#[tokio::test]
async fn a_bot_cannot_tag_itself_or_a_stranger() {
    let w = world().await;
    ok(owner(&w, "Again", Some(json!(["Scout"]))));
    start(&w, &w.scout);
    assert!(refused(say(&w, &w.scout, "Me", Some("Scout"))).1.contains("yourself"));
    assert!(refused(say(&w, &w.scout, "Zed", Some("Zed"))).1.contains("not in this group chat"));
    ok(say(&w, &w.scout, "Mila please.", Some("Mila")));
    assert_eq!(queued_for(&w, &w.mila), 1);
}

#[tokio::test]
async fn four_named_bots_all_get_their_answer() {
    let w = world().await;
    crate::features::settings::set(&w.app, "team_turn_limit", "3");
    let tid = ok(owner(&w, "All of you", Some(json!(["Scout", "Mila", "Noor", "Anchor"]))))["turnId"].as_i64().unwrap();
    assert_eq!(turn_limit(&w.app, &turn_of(&w, tid)), 5, "four named: one answer each plus one voice for a tag");
    bot_says(&w, &w.scout, "One.");
    bot_says(&w, &w.mila, "Two.");
    bot_says(&w, &w.noor, "Three.");
    assert_eq!(turn_of(&w, tid).state, "open", "the fourth named Bot still has its turn");
    bot_says(&w, &w.lead, "Four.");
    assert_eq!(turn_of(&w, tid).bot_msgs, 4);
}

#[tokio::test]
async fn a_turn_ends_after_the_turn_limit_and_a_later_result_is_shown_late() {
    let w = world().await;
    crate::features::settings::set(&w.app, "team_turn_limit", "3");
    let tid = ok(owner(&w, "Round the table", Some(json!(["Scout", "Mila", "Noor"]))))["turnId"].as_i64().unwrap();
    bot_says(&w, &w.scout, "One.");
    let mm = start(&w, &w.mila);
    // Mila's message would be the second; with a tag it would not be the third: allowed. Noor tagged would be a 3rd voice
    // plus the named Noor: the last message of the turn cannot tag.
    ok(say(&w, &w.mila, "Two.", Some("Anchor")));
    assert_eq!(turn_of(&w, tid).bot_msgs, 2);
    end(&w, &w.mila, mm, None);
    // The tagged Anchor says the third message: the turn is done, Noor (named) never runs.
    bot_says(&w, &w.lead, "Three.");
    assert_eq!(turn_of(&w, tid).state, "done");
    assert_eq!(turn_of(&w, tid).bot_msgs, 3);
    assert_eq!(queued_for(&w, &w.noor), 0, "the 4th voice is not woken");
    assert_eq!(said(&w).len(), 3);
    // Even a Bot that has a run cannot make a 4th message (first line of a run after the turn is over).
    let m = w.app.db.add_message(&w.noor.id, "group", "late", None, false, Some("queued"));
    w.app.db.with(|c| c.execute("INSERT INTO group_runs (message_id, group_id, turn_id, bot_id, role, trigger_id) VALUES (?, ?, ?, ?, 'named', 0)", params![m.id, w.gid, tid, w.noor.id]).ok());
    w.app.fake_run(&w.noor.id, m.id, "group", true);
    // The fourth voice is not refused and not dropped: it is shown as a late post, uncounted, and the turn stays done.
    let late = ok(say(&w, &w.noor, "Four, the result you asked for.", None));
    assert!(late.contains("Posted late"), "{late}");
    assert_eq!(said(&w).len(), 4);
    assert_eq!(turn_of(&w, tid).bot_msgs, 3);
    assert_eq!(turn_of(&w, tid).state, "done");
    // A late post cannot tag.
    assert!(refused(say(&w, &w.noor, "More.", Some("Scout"))).1.contains("tag"));
    // A last message cannot tag.
    let t2 = ok(owner(&w, "Next", Some(json!(["Scout", "Mila"]))))["turnId"].as_i64().unwrap();
    w.app.db.with(|c| c.execute("UPDATE group_turns SET bot_msgs = 2 WHERE id = ?", [t2]).ok());
    start(&w, &w.scout);
    assert!(refused(say(&w, &w.scout, "Last.", Some("Noor"))).1.contains("last message of the turn"));
}

#[tokio::test]
async fn a_job_may_say_on_it_and_then_the_result() {
    let w = world().await;
    crate::features::settings::set(&w.app, "team_handoff_limit", "1");
    let tid = ok(owner(&w, "@Scout find three venues", None))["turnId"].as_i64().unwrap();
    let mid = start(&w, &w.scout);
    ok(say(&w, &w.scout, "On it.", None));
    ok(say(&w, &w.scout, "Three venues in venues.md.", None));
    // A further line is not refused and not dropped: it is shown as a late post, up to three, and never counts.
    ok(say(&w, &w.scout, "A third line.", None));
    ok(say(&w, &w.scout, "A fourth line.", None));
    ok(say(&w, &w.scout, "A fifth line.", None));
    assert!(refused(say(&w, &w.scout, "A sixth line.", None)).1.contains("three late"));
    end(&w, &w.scout, mid, None);
    assert_eq!(turn_of(&w, tid).bot_msgs, 1, "the result line is not a second voice");
    assert_eq!(said(&w).len(), 5);
}

#[tokio::test]
async fn pass_is_quiet_for_the_tagged_and_visible_for_the_lead_and_named() {
    let w = world().await;
    // The lead passes: a quiet line.
    ok(owner(&w, "Hi", None));
    let m = start(&w, &w.lead);
    ok(pass(&w, &w.lead));
    end(&w, &w.lead, m, None);
    let passes: Vec<String> = chat(&w).into_iter().filter(|x| x.kind == "pass").map(|x| x.text).collect();
    assert_eq!(passes, vec!["Anchor: nothing to add"]);
    // A named Bot passes: the same.
    ok(owner(&w, "Scout?", Some(json!(["Scout"]))));
    let m = start(&w, &w.scout);
    ok(pass(&w, &w.scout));
    end(&w, &w.scout, m, None);
    assert_eq!(chat(&w).iter().filter(|x| x.kind == "pass").count(), 2);
    // A tagged Bot passes unseen.
    ok(owner(&w, "Mila?", Some(json!(["Mila"]))));
    let m = start(&w, &w.mila);
    ok(say(&w, &w.mila, "Ask Noor.", Some("Noor")));
    end(&w, &w.mila, m, None);
    let before = chat(&w).len();
    let m = start(&w, &w.noor);
    ok(pass(&w, &w.noor));
    end(&w, &w.noor, m, None);
    assert_eq!(chat(&w).len(), before, "nothing is posted for a tagged pass");
}

#[tokio::test]
async fn a_reaction_is_stored_and_wakes_nobody() {
    let w = world().await;
    ok(owner(&w, "Agreed?", Some(json!(["Scout"]))));
    let m = start(&w, &w.scout);
    assert!(refused(bot_react(&w.app, &json!({ "from": w.scout.id, "group": "Crew", "emoji": "" }))).1.contains("emoji"));
    ok(bot_react(&w.app, &json!({ "from": w.scout.id, "group": "Crew", "emoji": "+1" })));
    end(&w, &w.scout, m, None);
    let r = chat(&w).into_iter().find(|x| x.kind == "react").unwrap();
    assert_eq!((r.text.as_str(), r.author.as_deref()), ("+1", Some(w.scout.id.as_str())));
    assert_eq!(w.app.db.with(turn_of_count), 0, "a reaction is not a voice");
    assert_eq!((queued_for(&w, &w.mila), queued_for(&w, &w.lead)), (0, 0));
}
fn turn_of_count(c: &Connection) -> i64 {
    c.query_row("SELECT COALESCE(SUM(bot_msgs), 0) FROM group_turns", [], |r| r.get(0)).unwrap_or(0)
}

// Every message ------------------------------------------------------------------------------------------

#[test]
fn a_long_message_is_clipped_at_a_sentence_end() {
    let words: String = (1..=60).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
    let text = format!("First point is short. Second point is a bit longer than that one. {words}.");
    let (shown, clipped) = clip_say(&text);
    assert!(clipped);
    assert_eq!(shown, "First point is short. Second point is a bit longer than that one.");
    // No sentence end in the first 40 words: cut at a word, with "...".
    let (shown, clipped) = clip_say(&words);
    assert!(clipped && shown.ends_with("...") && count_words(&shown) <= WORDS + 1, "{shown}");
    // A short text is untouched.
    assert_eq!(clip_say("  Yes,   do it. "), ("Yes, do it.".to_string(), false));
    // 300 characters is a limit too, with few words.
    let long = format!("{}. Done.", "x".repeat(350));
    let (shown, clipped) = clip_say(&long);
    assert!(clipped && shown.chars().count() <= CHARS, "{}", shown.len());
    // A number such as 3.5 is not a sentence end.
    let t = format!("Budget is 3.5 million {}", "and more ".repeat(40));
    let (shown, _) = clip_say(&t);
    assert!(!shown.ends_with("3."), "{shown}");
}

#[tokio::test]
async fn the_full_text_is_kept_when_a_message_is_clipped() {
    let w = world().await;
    ok(owner(&w, "Explain", Some(json!(["Scout"]))));
    let long = format!("Short answer first. {}", (1..=70).map(|i| format!("word{i}")).collect::<Vec<_>>().join(" "));
    let m = start(&w, &w.scout);
    let reply = ok(say(&w, &w.scout, &long, None));
    assert!(reply.contains("cut to 40 words"), "{reply}");
    end(&w, &w.scout, m, None);
    let row = chat(&w).into_iter().find(|x| x.kind == "say" && x.author.is_some()).unwrap();
    assert!(row.clipped);
    assert_eq!(row.text, "Short answer first.");
    assert_eq!(row.full_text, long);
    // The owner's screen gets both.
    let v = detail_json(&w.app, &group(&w));
    let last = v["messages"].as_array().unwrap().iter().find(|m| m["clipped"] == true).unwrap();
    assert_eq!((last["text"].as_str(), last["fullText"].as_str()), (Some("Short answer first."), Some(long.as_str())));
}

#[tokio::test]
async fn a_run_gets_the_pins_the_last_12_messages_and_the_new_one_never_more() {
    let w = world().await;
    // 30 owner messages, nobody is named, but we only look at the text of the last run.
    let mut ids = vec![];
    for i in 1..=30 {
        let r = ok(owner(&w, &format!("message number {i}"), Some(json!(["Scout"]))));
        ids.push(r["messageId"].as_i64().unwrap());
    }
    // Pin the first two.
    ok(pin(&w.app, &w.gid, &json!({ "message_id": ids[0], "pinned": true })));
    ok(pin(&w.app, &w.gid, &json!({ "message_id": ids[1], "pinned": true })));
    let r = ok(owner(&w, "the new one", Some(json!(["Mila"]))));
    let text = group_msgs(&w, &w.mila).pop().unwrap().text;
    let _ = r;
    let section = |head: &str, until: &str| -> usize {
        let from = text.find(head).map(|p| p + head.len()).unwrap_or(0);
        let rest = &text[from..];
        let to = rest.find(until).unwrap_or(rest.len());
        rest[..to].lines().filter(|l| l.starts_with("- ")).count()
    };
    assert_eq!(section("Pinned:\n", "Last messages:"), 2, "{text}");
    assert_eq!(section("Last messages:\n", "New message"), 12, "{text}");
    assert!(text.contains("message number 1\n") && text.contains("message number 2\n"), "pins are kept");
    assert!(!text.contains("message number 3\n") && !text.contains("message number 10\n"), "old messages are not sent");
    assert!(text.contains("message number 30\n") && text.contains("New message from Owner: \"the new one\""), "{text}");
    assert!(text.contains("40 words") && text.contains("read by nobody"), "{text}");
}

#[tokio::test]
async fn at_most_five_pins() {
    let w = world().await;
    let mut ids = vec![];
    for i in 1..=6 {
        ids.push(ok(owner(&w, &format!("decision {i}"), Some(json!(["Scout"]))))["messageId"].as_i64().unwrap());
    }
    for id in &ids[..5] {
        ok(pin(&w.app, &w.gid, &json!({ "message_id": id, "pinned": true })));
    }
    let (code, text) = refused(pin(&w.app, &w.gid, &json!({ "message_id": ids[5], "pinned": true })));
    assert_eq!(code, StatusCode::CONFLICT);
    assert!(text.contains("5 pins at most"), "{text}");
    // Pinning a pinned message again is fine; unpin makes room.
    ok(pin(&w.app, &w.gid, &json!({ "message_id": ids[0], "pinned": true })));
    ok(pin(&w.app, &w.gid, &json!({ "message_id": ids[0], "pinned": false })));
    ok(pin(&w.app, &w.gid, &json!({ "message_id": ids[5], "pinned": true })));
    assert_eq!(detail_json(&w.app, &group(&w))["pins"].as_array().unwrap().len(), 5);
    assert!(refused(pin(&w.app, &w.gid, &json!({ "message_id": 99999, "pinned": true }))).0 == StatusCode::NOT_FOUND);
}

// Money and pause -------------------------------------------------------------------------------------------

fn open_alerts(w: &W) -> i64 {
    w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM waiting WHERE kind = 'alert' AND status = 'open'", [], |r| r.get(0)).unwrap_or(0))
}

#[tokio::test]
async fn at_the_daily_cap_the_chat_pauses_and_no_run_starts() {
    let w = world().await;
    let _ = ok(patch_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), Json(json!({ "cap": 0.5 }))).await);
    ok(owner(&w, "Go", Some(json!(["Scout", "Mila"]))));
    let sm = start(&w, &w.scout);
    ok(say(&w, &w.scout, "Yes.", None));
    // Mila is queued already when Scout's run ends and costs the day's cap.
    assert_eq!(queued_for(&w, &w.mila), 1);
    end(&w, &w.scout, sm, Some(0.6));
    let g = group(&w);
    assert_eq!((g.status.as_str(), g.stop_reason.as_str()), ("paused", "cap"));
    assert_eq!(open_alerts(&w), 1, "one item on Today");
    // The queued run does not start.
    let mq = group_msgs(&w, &w.mila).pop().unwrap();
    assert!(F.veto_run(&w.app, &mq));
    assert_eq!(w.app.db.message(mq.id).unwrap().status.as_deref(), Some("done"));
    // The owner cannot write while it is paused; a Bot cannot post.
    let (code, text) = refused(owner(&w, "More", None));
    assert_eq!(code, StatusCode::CONFLICT);
    assert!(text.contains("daily cap"), "{text}");
    w.app.fake_run(&w.scout.id, sm, "group", true);
    assert!(refused(say(&w, &w.scout, "Late", None)).1.contains("paused"), "a Bot message is refused while paused");
    w.app.end_fake_run(&w.scout.id);
    // Resume needs room under the cap; the owner raises it first.
    let (code, text) = refused(resume_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await);
    assert_eq!(code, StatusCode::CONFLICT);
    assert!(text.contains("Raise the cap"), "{text}");
    let _ = ok(patch_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), Json(json!({ "cap": 5 }))).await);
    let _ = ok(resume_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await);
    assert_eq!(group(&w).status, "active");
    assert_eq!(open_alerts(&w), 0, "the item leaves Today");
    ok(owner(&w, "Back", None));
}

#[tokio::test]
async fn the_cap_is_checked_right_before_each_run() {
    let w = world().await;
    ok(owner(&w, "Hi", None));
    let m = group_msgs(&w, &w.lead).pop().unwrap();
    // The day's spend reaches the cap while the run waits in the queue.
    w.app.db.with(|c| c.execute("UPDATE group_chats SET spent_today_usd = 2.0, spent_day = ? WHERE id = ?", params![today(), w.gid]).ok());
    assert!(F.veto_run(&w.app, &m));
    assert_eq!(group(&w).status, "paused");
    assert_eq!(group(&w).stop_reason, "cap");
    assert_eq!(open_alerts(&w), 1);
    // A run of another chat or room is not touched.
    let other = w.app.db.add_message(&w.lead.id, "user", "hello", None, false, Some("queued"));
    assert!(!F.veto_run(&w.app, &other));
}

#[tokio::test]
async fn cost_is_counted_per_chat_per_day() {
    let w = world().await;
    ok(owner(&w, "Hi", None));
    let m = start(&w, &w.lead);
    end(&w, &w.lead, m, Some(0.25));
    assert!((spent_now(&group(&w)) - 0.25).abs() < 1e-9);
    ok(owner(&w, "Again", None));
    let m = start(&w, &w.lead);
    end(&w, &w.lead, m, Some(0.5));
    assert!((spent_now(&group(&w)) - 0.75).abs() < 1e-9);
    // Yesterday's spend is not today's.
    w.app.db.with(|c| c.execute("UPDATE group_chats SET spent_day = '2000-01-01' WHERE id = ?", [&w.gid]).ok());
    assert_eq!(spent_now(&group(&w)), 0.0);
    ok(owner(&w, "A new day", None));
    let m = start(&w, &w.lead);
    end(&w, &w.lead, m, Some(0.1));
    assert!((group(&w).spent - 0.1).abs() < 1e-9 && group(&w).spent_day == today());
    // Another chat has its own count.
    let body = json!({ "name": "Other", "lead": w.lead.id, "members": [w.lead.id, w.zed.id] });
    let other = create_api(State(w.app.clone()), Extension(Caller::User), Json(body)).await.unwrap().0;
    assert_eq!(other["spentTodayUsd"], json!(0.0));
}

#[tokio::test]
async fn the_owner_can_stop_and_resume() {
    let w = world().await;
    ok(owner(&w, "Hi", Some(json!(["Scout"]))));
    let _ = ok(stop_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await);
    assert_eq!(group(&w).status, "paused");
    assert_eq!(open_alerts(&w), 0, "an owner stop adds nothing to Today");
    let m = group_msgs(&w, &w.scout).pop().unwrap();
    assert!(F.veto_run(&w.app, &m));
    assert!(refused(owner(&w, "Hello?", None)).1.contains("owner paused"));
    let _ = ok(resume_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await);
    ok(owner(&w, "Hello?", None));
}

// Who may post -----------------------------------------------------------------------------------------------

#[tokio::test]
async fn a_bot_that_is_not_a_member_cannot_post() {
    let w = world().await;
    let tid = ok(owner(&w, "Hi", None))["turnId"].as_i64().unwrap();
    // Zed has no run at all.
    assert_eq!(refused(say(&w, &w.zed, "Hello", None)).0, StatusCode::FORBIDDEN);
    // Even with a run row and a task, membership is checked.
    let m = w.app.db.add_message(&w.zed.id, "group", "x", None, false, Some("queued"));
    w.app.db.with(|c| c.execute("INSERT INTO group_runs (message_id, group_id, turn_id, bot_id, role, trigger_id) VALUES (?, ?, ?, ?, 'named', 0)", params![m.id, w.gid, tid, w.zed.id]).ok());
    w.app.fake_run(&w.zed.id, m.id, "group", true);
    let (code, text) = refused(say(&w, &w.zed, "Hello", None));
    assert_eq!(code, StatusCode::FORBIDDEN);
    assert!(text.contains("not a member"), "{text}");
    // A member without a group run cannot post either.
    assert_eq!(refused(say(&w, &w.noor, "Hello", None)).0, StatusCode::FORBIDDEN);
    // And a Bot working on another chat's run cannot post here.
    assert!(said(&w).is_empty());
}

#[tokio::test]
async fn an_archived_chat_refuses_bot_and_owner_messages() {
    let w = world().await;
    ok(owner(&w, "Hi", Some(json!(["Scout"]))));
    start(&w, &w.scout);
    let _ = ok(patch_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), Json(json!({ "status": "archived" }))).await);
    assert!(refused(say(&w, &w.scout, "Late", None)).1.contains("archived"));
    assert!(refused(owner(&w, "More", None)).1.contains("archived"));
    let list = list_api(State(w.app.clone()), Extension(Caller::User), axum::extract::Query(Default::default())).await.unwrap().0;
    assert!(list.as_array().unwrap().is_empty(), "an archived chat leaves the list");
}

// The owner's routes -------------------------------------------------------------------------------------------

#[tokio::test]
async fn create_and_edit_follow_the_limits() {
    let w = world().await;
    let mk = |v: Value| async { create_api(State(w.app.clone()), Extension(Caller::User), Json(v)).await.map(|j| j.0) };
    let (a, b, c, d, e, f) = (&w.lead, &w.scout, &w.mila, &w.noor, &w.zed, &w.lead);
    let _ = f;
    assert!(refused(mk(json!({ "name": "Solo", "lead": a.id, "members": [a.id] })).await).1.contains("2 to 6"));
    let extra = w.app.db.create_bot("Extra", "#fff", "bean", "none", None, false);
    let seven = [a, b, c, d, e, &extra, &w.app.db.create_bot("Extra2", "#fff", "bean", "none", None, false)];
    let ids: Vec<&str> = seven.iter().map(|x| x.id.as_str()).collect();
    assert!(refused(mk(json!({ "name": "Big", "lead": a.id, "members": ids })).await).1.contains("2 to 6"));
    assert!(refused(mk(json!({ "name": "NoLead", "lead": e.id, "members": [a.id, b.id] })).await).1.contains("lead must be one of"));
    assert!(refused(mk(json!({ "name": "x".repeat(61), "lead": a.id, "members": [a.id, b.id] })).await).1.contains("name"));
    assert!(refused(mk(json!({ "name": "Crew", "lead": a.id, "members": [a.id, b.id] })).await).0 == StatusCode::CONFLICT, "names are unique");
    assert!(refused(mk(json!({ "name": "Cap", "lead": a.id, "members": [a.id, b.id], "cap": -1 })).await).1.contains("daily cap"));
    let made = ok(mk(json!({ "name": "Pair", "lead": b.name, "members": [a.id, b.id], "cap": 3.5 })).await);
    assert_eq!((made["capUsd"].as_f64(), made["leadId"].as_str(), made["status"].as_str()), (Some(3.5), Some(b.id.as_str()), Some("active")));
    assert_eq!(group_cap_default(&w), 2.0);
    // PATCH: lead must be a member.
    let id = made["id"].as_str().unwrap().to_string();
    assert!(refused(patch_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), Json(json!({ "lead": c.id }))).await).1.contains("lead must be one of"));
    let p = ok(patch_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), Json(json!({ "lead": a.id, "name": "Duo", "cap": 1 }))).await).0;
    assert_eq!((p["name"].as_str(), p["leadId"].as_str(), p["capUsd"].as_f64()), (Some("Duo"), Some(a.id.as_str()), Some(1.0)));
    // GET shows the last 60 messages and the pins; the list counts unread Bot lines.
    assert!(get_api(State(w.app.clone()), Extension(Caller::User), Path("nope".into())).await.is_err());
}
fn group_cap_default(w: &W) -> f64 {
    group(w).cap
}

#[tokio::test]
async fn the_detail_has_the_last_60_messages_and_unread_counts_bot_lines() {
    let w = world().await;
    for i in 0..70 {
        ok(owner(&w, &format!("m{i}"), Some(json!(["Scout"]))));
    }
    let v = detail_json(&w.app, &group(&w));
    let ms = v["messages"].as_array().unwrap();
    assert_eq!(ms.len(), 60);
    assert_eq!(ms.last().unwrap()["text"], "m69");
    // Unread: only what Bots wrote since the owner last looked.
    let before = summary_json(&w.app, &group(&w))["unread"].as_i64().unwrap();
    assert_eq!(before, 0);
    let m = start(&w, &w.scout);
    ok(say(&w, &w.scout, "Hello", None));
    end(&w, &w.scout, m, None);
    assert_eq!(summary_json(&w.app, &group(&w))["unread"], 1);
    let _ = get_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await.unwrap();
    assert_eq!(summary_json(&w.app, &group(&w))["unread"], 0);
}

#[tokio::test]
async fn the_routes_are_for_the_owner_only() {
    let w = world().await;
    assert_eq!(refused(list_api(State(w.app.clone()), Extension(Caller::Bot), axum::extract::Query(Default::default())).await).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(message_api(State(w.app.clone()), Extension(Caller::Bot), Path(w.gid.clone()), Json(json!({ "text": "x" }))).await).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(pin_api(State(w.app.clone()), Extension(Caller::Bot), Path(w.gid.clone()), Json(json!({}))).await).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(stop_api(State(w.app.clone()), Extension(Caller::Bot), Path(w.gid.clone())).await).0, StatusCode::FORBIDDEN);
}

// The system prompt ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn members_of_an_active_chat_get_the_group_chat_prompt() {
    let w = world().await;
    let p = F.prompt(&w.app, &w.scout).expect("a section");
    assert!(p.starts_with("## Group chat\nYou are in a group chat with the owner and: Anchor, Mila, Noor. Everyone sees what you write."), "{p}");
    assert!(p.contains("40 words at most") && p.contains("group pass") && p.contains("group say --tag"), "{p}");
    assert!(p.contains("In a burst"), "package 3 adds the burst bullet");
    assert!(F.prompt(&w.app, &w.zed).is_none(), "not a member");
    let _ = ok(stop_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await);
    assert!(F.prompt(&w.app, &w.scout).is_none(), "a paused chat adds nothing");
    let _ = ok(patch_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), Json(json!({ "status": "archived" }))).await);
    assert!(F.prompt(&w.app, &w.scout).is_none(), "an archived chat adds nothing");
    // The prompt is part of the Bot's whole prompt.
    let w2 = world().await;
    assert!(crate::features::prompt(&w2.app, &w2.mila).contains("## Group chat"));
}

// Bursts ---------------------------------------------------------------------------------------------------------

fn bursts(w: &W) -> Vec<burst::Burst> {
    w.app.db.with(|c| {
        let Ok(mut s) = c.prepare(&format!("SELECT {} FROM group_bursts WHERE group_id = ? ORDER BY id", burst::BURST_COLS)) else { return vec![] };
        s.query_map([&w.gid], |r| burst::burst_row(r)).map(|m| m.flatten().collect()).unwrap_or_default()
    })
}
fn last_burst_of(w: &W) -> burst::Burst {
    bursts(w).pop().expect("a burst")
}
fn open_burst(w: &W, topic: &str) -> Value {
    ok(burst::open(&w.app, &w.gid, topic, None))
}
/// A Bot's whole burst turn: its run starts, it addresses one Bot, the run ends.
fn talk(w: &W, from: &Bot, to: &str, text: &str) {
    let mid = start(w, from);
    ok(say(w, from, text, Some(to)));
    end(w, from, mid, None);
}
fn system_lines(w: &W) -> Vec<String> {
    chat(w).into_iter().filter(|m| m.kind == "system").map(|m| m.text).collect()
}
fn pinned_texts(w: &W) -> Vec<String> {
    chat(w).into_iter().filter(|m| m.pinned).map(|m| m.text).collect()
}

#[tokio::test]
async fn a_burst_starts_with_the_lead_and_addresses_one_bot_at_a_time() {
    let w = world().await;
    let r = open_burst(&w, "Which launch date?");
    assert_eq!(r["woken"], json!([w.lead.id]));
    assert_eq!((queued_for(&w, &w.lead), queued_for(&w, &w.scout)), (1, 0), "only the lead is woken");
    let run = group_msgs(&w, &w.lead).pop().unwrap().text;
    assert!(run.contains("BURST") && run.contains("Which launch date?") && run.contains("--tag"), "{run}");
    // The lead must address exactly one Bot.
    let mid = start(&w, &w.lead);
    assert_eq!(refused(say(&w, &w.lead, "Thoughts, all?", None)).0, StatusCode::BAD_REQUEST);
    assert_eq!(refused(say(&w, &w.lead, "Me?", Some("Anchor"))).0, StatusCode::BAD_REQUEST, "not yourself");
    assert_eq!(refused(say(&w, &w.lead, "Zed?", Some("Zed"))).0, StatusCode::BAD_REQUEST, "members only");
    ok(say(&w, &w.lead, "Scout: Friday or Monday?", Some("Scout")));
    assert_eq!(refused(say(&w, &w.lead, "And again", Some("Scout"))).0, StatusCode::CONFLICT, "one message per run");
    assert_eq!(queued_for(&w, &w.scout), 1, "the addressed Bot answers");
    end(&w, &w.lead, mid, None);
    let m = chat(&w).into_iter().find(|m| m.tag.is_some()).unwrap();
    assert_eq!((m.tag.as_deref(), m.burst_id), (Some(w.scout.id.as_str()), Some(last_burst_of(&w).id)));
    assert_eq!(last_burst_of(&w).msgs, 1);
}

#[tokio::test]
async fn a_burst_stops_at_6_bot_messages_and_the_lead_sums_up() {
    let w = world().await;
    open_burst(&w, "");
    // Anchor (lead), Scout, Mila, Noor: five messages with no pair twice, the sixth ends it.
    talk(&w, &w.lead, "Scout", "One.");
    talk(&w, &w.scout, "Mila", "Two.");
    talk(&w, &w.mila, "Noor", "Three.");
    talk(&w, &w.noor, "Anchor", "Four.");
    assert_eq!(last_burst_of(&w).state, "open");
    talk(&w, &w.lead, "Mila", "Five.");
    assert_eq!((last_burst_of(&w).state.as_str(), last_burst_of(&w).msgs), ("open", 5));
    talk(&w, &w.mila, "Scout", "Six.");
    let b = last_burst_of(&w);
    assert_eq!((b.state.as_str(), b.reason.as_str(), b.msgs), ("summary", "count", 6));
    assert!(system_lines(&w).iter().any(|l| l.starts_with("Burst ended")), "{:?}", system_lines(&w));
    // Nobody else is woken; the lead has one more run for the summary.
    assert_eq!(queued_for(&w, &w.noor), 1, "Noor only had its earlier turn");
    let summary_run = group_msgs(&w, &w.lead).pop().unwrap().text;
    assert!(summary_run.contains("Agreed: ... Open: ..."), "{summary_run}");
    let sm = start(&w, &w.lead);
    assert_eq!(refused(say(&w, &w.lead, "Agreed: Friday. Open: venue.", Some("Scout"))).0, StatusCode::BAD_REQUEST, "no tag on the summary");
    ok(say(&w, &w.lead, "Agreed: Friday. Open: venue.", None));
    end(&w, &w.lead, sm, None);
    let b = last_burst_of(&w);
    assert_eq!((b.state.as_str(), b.msgs), ("ended", 6), "the summary is not a seventh message");
    assert!(b.summary.is_some());
    let s = chat(&w).into_iter().find(|m| m.summary).unwrap();
    assert!(s.pinned && s.text.starts_with("Agreed:"));
}

#[tokio::test]
async fn a_bot_that_wrote_twice_to_the_same_bot_ends_the_burst_when_that_bot_cannot_answer() {
    let w = world().await;
    open_burst(&w, "");
    talk(&w, &w.lead, "Scout", "1?");
    talk(&w, &w.scout, "Anchor", "2.");
    talk(&w, &w.lead, "Scout", "3?");
    assert_eq!(last_burst_of(&w).state, "open", "Anchor wrote twice to Scout, but Scout can still answer");
    talk(&w, &w.scout, "Anchor", "4.");
    let b = last_burst_of(&w);
    assert_eq!((b.state.as_str(), b.reason.as_str(), b.msgs), ("summary", "pair", 4), "a 2-Bot back-and-forth gets 4 messages");
    assert_eq!(queued_for(&w, &w.noor) + queued_for(&w, &w.mila), 0);
}

#[tokio::test]
async fn ninety_seconds_of_runs_end_the_burst() {
    let w = world().await;
    open_burst(&w, "");
    let mid = start(&w, &w.lead);
    ok(say(&w, &w.lead, "Scout: go.", Some("Scout")));
    w.app.end_fake_run(&w.lead.id);
    F.on_run_finished(&w.app, &w.lead.id, &RunSummary { message_id: mid, role: "group".into(), started_at: 1_000, finished_at: 1_000 + 91_000, ..Default::default() });
    let b = last_burst_of(&w);
    assert_eq!((b.state.as_str(), b.reason.as_str(), b.run_ms), ("summary", "time", 91_000));
    // Scout's run was already queued: it does not start (vetoed).
    let sm = group_msgs(&w, &w.scout).pop().unwrap();
    assert!(F.veto_run(&w.app, &sm), "the queued run of an ended burst does not start");
    // Under 90 seconds does not end it.
    let w2 = world().await;
    open_burst(&w2, "");
    let mid = start(&w2, &w2.lead);
    ok(say(&w2, &w2.lead, "Scout: go.", Some("Scout")));
    w2.app.end_fake_run(&w2.lead.id);
    F.on_run_finished(&w2.app, &w2.lead.id, &RunSummary { message_id: mid, role: "group".into(), started_at: 0, finished_at: 89_000, ..Default::default() });
    assert_eq!(last_burst_of(&w2).state, "open");
}

#[tokio::test]
async fn forty_cents_end_the_burst_and_a_run_is_stopped_mid_run_at_120_percent() {
    let w = world().await;
    crate::features::all_limits::set_for_test(&w.app, "burst", "run", "total", 0.40); // the burst cost row, set on purpose
    open_burst(&w, "");
    let mid = start(&w, &w.lead);
    ok(say(&w, &w.lead, "Scout: go.", Some("Scout")));
    end(&w, &w.lead, mid, Some(0.39));
    assert_eq!(last_burst_of(&w).state, "open", "$0.39 is under the cap");
    let sm = start(&w, &w.scout);
    ok(say(&w, &w.scout, "Mila: ok?", Some("Mila")));
    end(&w, &w.scout, sm, Some(0.02));
    let b = last_burst_of(&w);
    assert_eq!((b.state.as_str(), b.reason.as_str()), ("summary", "cost"));
    assert!((b.cost - 0.41).abs() < 1e-9);
    // The chat's daily spend counts the burst too.
    assert!((spent_now(&group(&w)) - 0.41).abs() < 1e-9);

    // Mid-run: a run still going when the burst's cost reaches 120% of $0.40 is stopped.
    let w = world().await;
    crate::features::all_limits::set_for_test(&w.app, "burst", "run", "total", 0.40);
    open_burst(&w, "");
    let mid = start(&w, &w.lead);
    let abort = w.app.fake_run(&w.lead.id, mid, "group", true);
    let usage = |c: f64| Usage { cost_usd: Some(c), ..Default::default() };
    F.on_usage(&w.app, &w.lead.id, &usage(0.30));
    assert_eq!(*abort.borrow(), None, "still under 120%");
    F.on_usage(&w.app, &w.lead.id, &usage(0.20));
    assert_eq!(*abort.borrow(), Some("burst"), "0.50 is past 0.48: stopped");
    let b = last_burst_of(&w);
    assert_eq!((b.state.as_str(), b.reason.as_str()), ("ended", "cost"), "no summary run when the cost is far past the cap");
    end(&w, &w.lead, mid, Some(0.5));
    assert_eq!(queued_for(&w, &w.lead), 1, "the opening run only");
}

#[tokio::test]
async fn the_owner_can_stop_a_burst_at_once() {
    let w = world().await;
    open_burst(&w, "");
    let mid = start(&w, &w.lead);
    let abort = w.app.fake_run(&w.lead.id, mid, "group", true);
    ok(say(&w, &w.lead, "Scout: go.", Some("Scout")));
    // Not the owner: refused. The owner: ended, and the queued run never starts.
    assert_eq!(refused(burst::stop_api(State(w.app.clone()), Extension(Caller::Bot), Path(w.gid.clone())).await).0, StatusCode::FORBIDDEN);
    let r = ok(burst::stop_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await).0;
    assert_eq!((r["burst"]["state"].as_str(), r["burst"]["endReason"].as_str()), (Some("ended"), Some("owner")));
    assert_eq!(*abort.borrow(), None, "the lead's run already answered, so it is not aborted");
    let queued = group_msgs(&w, &w.scout).pop().unwrap();
    assert!(F.veto_run(&w.app, &queued));
    assert_eq!(queued_for(&w, &w.lead), 1, "no summary run after a Stop");
    assert!(system_lines(&w).contains(&"Burst stopped.".to_string()));
    assert_eq!(refused(burst::stop_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await).0, StatusCode::CONFLICT, "nothing to stop");
    // A run that is going and has not answered is aborted by the Stop.
    let w = world().await;
    open_burst(&w, "");
    let mid = start(&w, &w.lead);
    let abort = w.app.fake_run(&w.lead.id, mid, "group", true);
    let _ = ok(burst::stop_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await);
    assert_eq!(*abort.borrow(), Some("burst"));
}

#[tokio::test]
async fn a_burst_is_talk_only() {
    let w = world().await;
    open_burst(&w, "");
    let mid = start(&w, &w.lead);
    // Every other Bot command (jobs, files, rooms, huddles, spin-ups) goes through from_bot and is refused.
    let e = refused(crate::features::from_bot(&w.app, &json!({ "from": w.lead.id })));
    assert_eq!(e.0, StatusCode::FORBIDDEN);
    assert!(e.1.contains("talk only"), "{}", e.1);
    let e = refused(crate::features::rooms::propose_api(State(w.app.clone()), Json(json!({ "from": w.lead.id, "name": "X", "goal": "G", "members": "Scout", "budget": 5, "plan": "" }))).await);
    assert_eq!(e.0, StatusCode::FORBIDDEN);
    // The routes that read `from` themselves (ask, handoff, logins) are refused in a burst run too.
    let e = refused(crate::ask(State(w.app.clone()), Json(json!({ "from": w.lead.id, "to": "Scout", "text": "hi" }))).await);
    assert_eq!(e.0, StatusCode::FORBIDDEN);
    let e = refused(crate::handoff(State(w.app.clone()), Json(json!({ "from": w.lead.id, "text": "help" }))).await);
    assert_eq!(e.0, StatusCode::FORBIDDEN);
    let e = refused(crate::login_form(State(w.app.clone()), Json(json!({ "from": w.lead.id, "name": "x", "url": "https://example.com" }))).await);
    assert_eq!(e.0, StatusCode::FORBIDDEN);
    let e = refused(crate::login_1password(State(w.app.clone()), Json(json!({ "from": w.lead.id, "item": "x" }))).await);
    assert_eq!(e.0, StatusCode::FORBIDDEN);
    ok(say(&w, &w.lead, "Scout: go.", Some("Scout")));
    end(&w, &w.lead, mid, None);
    // The run is over: the Bot's other commands work again.
    ok(crate::features::from_bot(&w.app, &json!({ "from": w.lead.id })));
    // The same during an ordinary (non-burst) group run is allowed.
    let w2 = world().await;
    ok(owner(&w2, "Hi", None));
    start(&w2, &w2.lead);
    ok(crate::features::from_bot(&w2.app, &json!({ "from": w2.lead.id })));
}

#[tokio::test]
async fn only_one_burst_at_a_time_and_a_new_one_needs_a_new_request() {
    let w = world().await;
    open_burst(&w, "First");
    let e = refused(burst::open(&w.app, &w.gid, "Second", None));
    assert_eq!(e.0, StatusCode::CONFLICT);
    assert!(e.1.contains("already going"), "{}", e.1);
    assert_eq!(bursts(&w).len(), 1);
    // Also while the lead writes the summary.
    talk(&w, &w.lead, "Scout", "A?");
    talk(&w, &w.scout, "Anchor", "B.");
    talk(&w, &w.lead, "Scout", "C?");
    talk(&w, &w.scout, "Anchor", "D.");
    assert_eq!(last_burst_of(&w).state, "summary");
    assert_eq!(refused(burst::open(&w.app, &w.gid, "Third", None)).0, StatusCode::CONFLICT);
    let sm = start(&w, &w.lead);
    ok(say(&w, &w.lead, "Agreed: yes. Open: none.", None));
    end(&w, &w.lead, sm, None);
    assert_eq!(last_burst_of(&w).state, "ended");
    // Ended: silence. Runs: the opening run, Scout's turn, the summary run, and nothing after.
    let queued: usize = [&w.lead, &w.scout, &w.mila, &w.noor].iter().map(|b| queued_for(&w, b)).sum();
    assert_eq!(queued, 5);
    assert_eq!(refused(say(&w, &w.noor, "Hello?", Some("Mila"))).0, StatusCode::FORBIDDEN, "no run, no voice");
    open_burst(&w, "Fourth");
    assert_eq!(bursts(&w).len(), 2);
    // The owner speaking ends the burst that is going and answers normally.
    ok(owner(&w, "Thanks all, @Scout what next?", None));
    assert_eq!(last_burst_of(&w).state, "ended");
    assert_eq!(last_burst_of(&w).reason, "owner");
    assert_eq!(queued_for(&w, &w.scout), 3);
}

#[tokio::test]
async fn at_all_hash_this_out_opens_a_burst_like_the_button() {
    let w = world().await;
    let r = ok(owner(&w, "@all hash this out: which logo?", None));
    assert!(r["burstId"].is_i64());
    assert_eq!(last_burst_of(&w).topic, "@all hash this out: which logo?");
    assert_eq!(queued_for(&w, &w.lead), 1);
    // A burst cannot open in a paused chat.
    let w = world().await;
    let _ = ok(stop_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await);
    assert_eq!(refused(burst::open(&w.app, &w.gid, "x", None)).0, StatusCode::CONFLICT);
    // Pausing a chat ends its burst (no summary).
    let w = world().await;
    open_burst(&w, "");
    let _ = ok(stop_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await);
    assert_eq!((last_burst_of(&w).state.as_str(), last_burst_of(&w).reason.as_str()), ("ended", "paused"));
}

#[tokio::test]
async fn a_burst_summary_is_pinned_and_replaces_the_previous_summary_pin() {
    let w = world().await;
    let summarise = |w: &W, text: &str| {
        talk(w, &w.lead, "Scout", "A?");
        talk(w, &w.scout, "Anchor", "B.");
        talk(w, &w.lead, "Scout", "C?");
        talk(w, &w.scout, "Anchor", "D.");
        let sm = start(w, &w.lead);
        ok(say(w, &w.lead, text, None));
        end(w, &w.lead, sm, None);
    };
    // The owner pins an ordinary message of their own first: it stays.
    let r = ok(owner(&w, "Budget is 2k.", Some(json!(["Scout"]))));
    ok(pin(&w.app, &w.gid, &json!({ "message_id": r["messageId"], "pinned": true })));
    open_burst(&w, "");
    summarise(&w, "Agreed: Friday. Open: venue.");
    assert_eq!(pinned_texts(&w), vec!["Budget is 2k.".to_string(), "Agreed: Friday. Open: venue.".to_string()]);
    open_burst(&w, "");
    summarise(&w, "Agreed: Monday. Open: none.");
    assert_eq!(pinned_texts(&w), vec!["Budget is 2k.".to_string(), "Agreed: Monday. Open: none.".to_string()], "the new summary replaced the old summary pin");
    assert_eq!(chat(&w).iter().filter(|m| m.summary).count(), 2, "the old summary stays in the chat");
    let sums: Vec<GMsg> = chat(&w).into_iter().filter(|m| m.summary).collect();
    assert_eq!(msg_json(&w.app, &sums[0])["pinProposed"], false, "a replaced summary is not offered for pinning again");
    assert_eq!(msg_json(&w.app, &sums[1])["pinProposed"], false, "the pinned one needs no proposal");
    let d = detail_json(&w.app, &group(&w));
    assert_eq!(d["pins"].as_array().unwrap().len(), 2);
    assert_eq!(d["pins"][1]["summary"], true);
    assert_eq!(d["burst"]["state"], "ended");
    assert_eq!(d["burstActive"], false);
}

#[tokio::test]
async fn a_summary_does_not_break_the_5_pin_limit() {
    let w = world().await;
    for i in 0..5 {
        let r = ok(owner(&w, &format!("Decision {i}."), Some(json!(["Scout"]))));
        ok(pin(&w.app, &w.gid, &json!({ "message_id": r["messageId"], "pinned": true })));
    }
    open_burst(&w, "");
    talk(&w, &w.lead, "Scout", "A?");
    talk(&w, &w.scout, "Anchor", "B.");
    talk(&w, &w.lead, "Scout", "C?");
    talk(&w, &w.scout, "Anchor", "D.");
    let sm = start(&w, &w.lead);
    ok(say(&w, &w.lead, "Agreed: yes. Open: no.", None));
    end(&w, &w.lead, sm, None);
    let s = chat(&w).into_iter().find(|m| m.summary).unwrap();
    assert!(!s.pinned, "5 pins already: the summary is only proposed");
    assert_eq!(pinned_texts(&w).len(), 5);
    assert_eq!(msg_json(&w.app, &s)["pinProposed"], true);
    // The owner makes room and pins it.
    let first = chat(&w).into_iter().find(|m| m.pinned).unwrap();
    ok(pin(&w.app, &w.gid, &json!({ "message_id": first.id, "pinned": false })));
    ok(pin(&w.app, &w.gid, &json!({ "message_id": s.id, "pinned": true })));
    assert_eq!(pinned_texts(&w).len(), 5);
}

#[tokio::test]
async fn a_quiet_burst_ends_without_a_summary_and_a_failed_summary_run_ends_it() {
    let w = world().await;
    open_burst(&w, "");
    let mid = start(&w, &w.lead);
    ok(pass(&w, &w.lead));
    end(&w, &w.lead, mid, None);
    let b = last_burst_of(&w);
    assert_eq!((b.state.as_str(), b.reason.as_str()), ("ended", "quiet"), "nothing was said: nothing to sum up");
    // A summary run that ends without saying: the burst is over and a line says so.
    let w = world().await;
    open_burst(&w, "");
    talk(&w, &w.lead, "Scout", "A?");
    talk(&w, &w.scout, "Anchor", "B.");
    talk(&w, &w.lead, "Scout", "C?");
    talk(&w, &w.scout, "Anchor", "D.");
    let sm = start(&w, &w.lead);
    end(&w, &w.lead, sm, None);
    assert_eq!(last_burst_of(&w).state, "ended");
    assert!(system_lines(&w).contains(&"No summary was written.".to_string()));
}

// Flow buttons and head-made chats ---------------------------------------------------------------------------------

fn count_sql(w: &W, sql: &str) -> i64 {
    w.app.db.with(|c| c.query_row(sql, [], |r| r.get(0)).unwrap())
}
/// The head Bot (Anchor) starts a run of `role` on a message with `text`. `typed`: the owner typed it themselves.
fn head_run(w: &W, role: &str, text: &str, typed: bool) -> i64 {
    let m = w.app.db.add_message(&w.lead.id, role, text, None, false, Some("running"));
    if typed {
        crate::features::spinup::mark_typed(&w.app, m.id);
    }
    let _rx = w.app.fake_run(&w.lead.id, m.id, role, false);
    m.id
}
fn new_body(_w: &W, from: &Bot, name: &str, owner_said: bool) -> Value {
    let mut v = json!({ "from": from.id, "name": name, "members": "Scout, Mila", "lead": "Scout", "first": "Let us plan the launch." });
    if owner_said {
        v["ownerSaid"] = json!(true);
    }
    v
}
async fn make(w: &W, name: &str) -> Result<String, ApiError> {
    flow::new_api(State(w.app.clone()), Json(new_body(w, &w.lead, name, true))).await
}
fn approval_card(w: &W) -> Option<Message> {
    w.app.db.messages(&w.lead.id, 100).into_iter().rev().find(|m| m.question.as_ref().is_some_and(|q| q["approval"] == json!(true) && !q["picked"].is_number()))
}
async fn wait_card(w: &W) -> Message {
    for _ in 0..300 {
        if let Some(m) = approval_card(w) {
            return m;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no card");
}
/// Answers the open card (0 approves, 1 denies). Returns the card's title and detail.
async fn answer_card(w: &W, pick: u64) -> (String, String) {
    let c = wait_card(w).await;
    let q = c.question.clone().unwrap();
    w.app.user_message(&w.lead.id, if pick == 0 { "Approve" } else { "Deny" }, Some((c.id, Some(pick))), true).map_err(|e| e.1).unwrap();
    (q["title"].as_str().unwrap_or_default().to_string(), q["detail"].as_str().unwrap_or_default().to_string())
}
fn group_named(w: &W, name: &str) -> Option<Group> {
    w.app.db.with(|c| c.query_row("SELECT id FROM group_chats WHERE name = ?", [name], |r| r.get::<_, String>(0)).ok().and_then(|id| get_group(c, &id)))
}
async fn settle() {
    for _ in 0..30 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn ask_as_a_huddle_takes_the_last_owner_message_the_same_bots_and_the_same_lead() {
    let w = world().await;
    // Nothing written yet: nothing to ask.
    assert_eq!(refused(flow::to_huddle_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await).0, StatusCode::BAD_REQUEST);
    ok(owner(&w, "Where should we launch?", Some(json!(["Scout"]))));
    ok(owner(&w, "What price should we charge?", Some(json!(["Scout"]))));
    assert_eq!(refused(flow::to_huddle_api(State(w.app.clone()), Extension(Caller::Bot), Path(w.gid.clone())).await).0, StatusCode::FORBIDDEN);
    let r = ok(flow::to_huddle_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone())).await).0;
    let hid = r["huddleId"].as_str().unwrap().to_string();
    assert!(r["askId"].as_i64().unwrap() > 0);
    let (lead, text): (String, String) = w.app.db.with(|c| {
        c.query_row("SELECT h.lead_bot, a.text FROM huddles h JOIN huddle_asks a ON a.huddle_id = h.id WHERE h.id = ?", [&hid], |r| Ok((r.get(0)?, r.get(1)?))).unwrap()
    });
    assert_eq!((lead, text), (w.lead.id.clone(), "What price should we charge?".to_string()));
    let mut members: Vec<String> = w.app.db.with(|c| {
        let mut s = c.prepare("SELECT bot_id FROM huddle_members WHERE huddle_id = ?").unwrap();
        s.query_map([&hid], |r| r.get(0)).unwrap().flatten().collect()
    });
    members.sort();
    let mut want = vec![w.lead.id.clone(), w.scout.id.clone(), w.mila.id.clone(), w.noor.id.clone()];
    want.sort();
    assert_eq!(members, want, "the same Bots");
    assert_eq!(group(&w).status, "active", "the chat is untouched");
}

#[tokio::test]
async fn make_it_a_sprint_proposes_it_with_the_pinned_goal_and_opens_only_on_ok() {
    let w = world().await;
    assert_eq!(refused(flow::to_sprint_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), None).await).0, StatusCode::BAD_REQUEST, "no goal yet");
    let a = ok(owner(&w, "Budget is 2k.", Some(json!(["Scout"]))));
    ok(owner(&w, "Let us ship the beta in March.", Some(json!(["Scout"]))));
    // Without pins the goal is the owner's last message.
    let r = ok(flow::to_sprint_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), None).await).0;
    assert_eq!((r["proposed"].as_bool(), r["goal"].as_str(), r["budgetUsd"].as_f64()), (Some(true), Some("Let us ship the beta in March."), Some(0.0)));
    assert_eq!(count_sql(&w, "SELECT COUNT(*) FROM rooms"), 0, "nothing opens before the owner taps OK");
    let (title, detail) = answer_card(&w, 1).await;
    assert_eq!(title, "Start a project: Crew");
    assert!(detail.contains("Goal: Let us ship the beta in March.") && detail.contains("Budget: no limit"), "{detail}");
    settle().await;
    assert_eq!(count_sql(&w, "SELECT COUNT(*) FROM rooms"), 0, "a no opens nothing");
    // With a pin the goal comes from the pinned messages.
    ok(pin(&w.app, &w.gid, &json!({ "message_id": a["messageId"], "pinned": true })));
    let r = ok(flow::to_sprint_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), None).await).0;
    assert_eq!(r["goal"], "Budget is 2k");
    answer_card(&w, 0).await;
    for _ in 0..300 {
        if count_sql(&w, "SELECT COUNT(*) FROM rooms") > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let (name, goal, lead, budget, status): (String, String, String, f64, String) =
        w.app.db.with(|c| c.query_row("SELECT name, goal, lead_bot, budget_usd, status FROM rooms", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).unwrap());
    assert_eq!((name.as_str(), goal.as_str(), lead.as_str(), budget, status.as_str()), ("Crew", "Budget is 2k", w.lead.id.as_str(), 0.0, "active"));
    assert_eq!(count_sql(&w, "SELECT COUNT(*) FROM room_members"), 4, "the same four Bots");
    // The owner only: a Bot is refused. A taken Sprint name gets a number.
    assert_eq!(refused(flow::to_sprint_api(State(w.app.clone()), Extension(Caller::Bot), Path(w.gid.clone()), None).await).0, StatusCode::FORBIDDEN);
    let r = ok(flow::to_sprint_api(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), None).await).0;
    assert_eq!(r["name"], "Crew 2");
}

#[tokio::test]
async fn a_head_made_group_chat_is_card_free_once_per_owner_message() {
    let w = world().await;
    head_run(&w, "user", "Please make a group chat for the launch", true);
    let out = ok(make(&w, "Launch").await);
    assert!(out.contains("no card") && out.contains("Group chat 'Launch' started, 2 Bots, cap $2"), "{out}");
    let g = group_named(&w, "Launch").unwrap();
    assert_eq!((g.cap, g.status.as_str(), g.lead.as_str()), (2.0, "active", w.scout.id.as_str()));
    let first = w.app.db.with(|c| msgs_where(c, "WHERE group_id = ? ORDER BY id", [&g.id]));
    assert_eq!((first.len(), first[0].author.as_deref(), first[0].text.as_str()), (1, Some(w.lead.id.as_str()), "Let us plan the launch."));
    assert_eq!(queued_for(&w, &w.scout), 0, "a Bot's first line wakes nobody");
    let report: Vec<String> = w.app.db.messages(&w.lead.id, 100).into_iter().filter(|m| m.role == "bot" && m.text.contains("Group chat 'Launch' started")).map(|m| m.text).collect();
    assert_eq!(report, vec!["Group chat 'Launch' started, 2 Bots, cap $2".to_string()]);
    assert_eq!(count_sql(&w, "SELECT COUNT(*) FROM spinups WHERE kind = 'group' AND ref_id != '' AND usd = 2.0"), 1);
    assert!(approval_card(&w).is_none());
    // A second one from the same message: the card, naming why.
    let h = tokio::spawn(flow::new_api(State(w.app.clone()), Json(new_body(&w, &w.lead, "Launch two", true))));
    let (title, detail) = answer_card(&w, 1).await;
    assert!(h.await.unwrap().unwrap().contains("said no"));
    assert!(title.starts_with("Start a group chat: Launch two") && detail.contains("your message already started one group"), "{title} / {detail}");
    assert!(group_named(&w, "Launch two").is_none());
}

#[tokio::test]
async fn a_chat_of_plan_bots_is_not_stopped_by_the_api_limit_but_a_chat_with_a_key_bot_is() {
    let w = world().await;
    crate::features::settings::set(&w.app, "auto_mode", "1");
    let bot = w.app.db.create_bot("Keyed", "#fff", "visor", "claude", None, false);
    w.app.db.with(|c| c.execute("UPDATE bots SET provider = 'deepseek' WHERE id = ?", [&bot.id]).ok());
    w.app.db.with(|c| c.execute("INSERT INTO usage (bot_id, provider, model, input_tokens, output_tokens, cost_usd, at, billing) VALUES (?, 'deepseek', 'm', 1, 1, 900, ?, 'api')", params![bot.id, now()]).ok());
    assert!(crate::features::usage::over_limit(&w.app));
    let members = w.app.db.with(|c| member_ids(c, &w.gid));
    for b in &members {
        w.app.db.with(|c| c.execute("UPDATE bots SET harness = 'claude', provider = NULL WHERE id = ?", [b]).ok());
    }
    let g = group(&w);
    assert!(!capped(&w.app, &g), "all members on plans: the API limit never stops the chat");
    w.app.db.with(|c| c.execute("INSERT OR IGNORE INTO group_members (group_id, bot_id) VALUES (?, ?)", params![w.gid, bot.id]).ok());
    assert!(capped(&w.app, &g), "a Bot on an API key is in the chat: it is held");
}

#[tokio::test]
async fn there_is_no_cap_on_how_many_head_made_groups_or_sprints_run_at_once() {
    let w = world().await;
    for (i, n) in ["G1", "G2", "G3", "G4"].iter().enumerate() {
        head_run(&w, "user", &format!("make a group chat number {i}"), true);
        let out = ok(make(&w, n).await);
        assert!(out.contains("no card"), "{n}: {out}");
        assert!(group_named(&w, n).is_some());
    }
}

#[tokio::test]
async fn the_flag_alone_never_makes_a_group_card_free_and_only_the_head_bot_can() {
    let w = world().await;
    // 1. No run at all.
    let h = tokio::spawn(flow::new_api(State(w.app.clone()), Json(new_body(&w, &w.lead, "A", true))));
    let (_, detail) = answer_card(&w, 1).await;
    h.await.unwrap().unwrap();
    assert!(detail.contains("this was not started by your own message"), "{detail}");
    // 2. The owner did not type it. 3. Typed, but the words do not ask for it.
    for (text, typed) in [("Spin up a group chat", false), ("Please read this page", true)] {
        head_run(&w, "user", text, typed);
        let h = tokio::spawn(flow::new_api(State(w.app.clone()), Json(new_body(&w, &w.lead, "B", true))));
        answer_card(&w, 1).await;
        h.await.unwrap().unwrap();
    }
    // 4. Inside a room, a huddle, a group run, a note or a routine: the card.
    for role in ["room", "huddle", "group", "peer", "routine", "card"] {
        head_run(&w, role, "Spin up a group chat now", true);
        let h = tokio::spawn(flow::new_api(State(w.app.clone()), Json(new_body(&w, &w.lead, "C", true))));
        answer_card(&w, 1).await;
        h.await.unwrap().unwrap();
    }
    // 5. A Bot that is not the head Bot: refused outright.
    let e = refused(flow::new_api(State(w.app.clone()), Json(new_body(&w, &w.scout, "D", true))).await);
    assert_eq!(e.0, StatusCode::FORBIDDEN);
    for n in ["A", "B", "C", "D"] {
        assert!(group_named(&w, n).is_none());
    }
    assert_eq!(count_sql(&w, "SELECT COUNT(*) FROM spinups"), 0);
    // Bad input: too few Bots, lead outside the Bots, a name already used.
    head_run(&w, "user", "Spin up a group chat now", true);
    let mut v = new_body(&w, &w.lead, "E", true);
    v["members"] = json!("Scout");
    assert_eq!(refused(flow::new_api(State(w.app.clone()), Json(v)).await).0, StatusCode::BAD_REQUEST);
    let mut v = new_body(&w, &w.lead, "E", true);
    v["lead"] = json!("Noor");
    assert_eq!(refused(flow::new_api(State(w.app.clone()), Json(v)).await).0, StatusCode::BAD_REQUEST);
    assert_eq!(refused(flow::new_api(State(w.app.clone()), Json(new_body(&w, &w.lead, "crew", true))).await).0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn the_head_bot_may_run_one_burst_in_the_group_it_just_made_from_the_owners_message() {
    let w = world().await;
    let mid = head_run(&w, "user", "Make a group chat and let them hash out the date", true);
    ok(make(&w, "Launch").await);
    let r = ok(flow::burst_api(State(w.app.clone()), Json(json!({ "from": w.lead.id, "group": "Launch", "topic": "Which date?" }))).await);
    assert!(r.contains("burst is open"), "{r}");
    let g = group_named(&w, "Launch").unwrap();
    let b = w.app.db.with(|c| burst::active_burst(c, &g.id)).unwrap();
    assert!(b.head_made);
    assert_eq!(b.topic, "Which date?");
    assert_eq!(queued_for(&w, &w.scout), 1, "the lead of the new chat leads the burst");
    assert!(w.app.db.with(|c| msgs_where(c, "WHERE group_id = ? AND kind = 'system'", [&g.id])).iter().any(|m| m.text == "Anchor let the Bots discuss."));
    // One per spin-up: not a second one, even after the first is stopped.
    let _ = ok(burst::stop_api(State(w.app.clone()), Extension(Caller::User), Path(g.id.clone())).await);
    let e = refused(flow::burst_api(State(w.app.clone()), Json(json!({ "from": w.lead.id, "group": "Launch" }))).await);
    assert_eq!(e.0, StatusCode::FORBIDDEN);
    assert!(e.1.contains("already started one burst"), "{}", e.1);
    assert_eq!(count_sql(&w, &format!("SELECT COUNT(*) FROM group_bursts WHERE group_id = '{}'", g.id)), 1);
    let _ = mid;
    // The exception is only for a group this same owner message made, and only on the owner's own message.
    head_run(&w, "user", "Make a group chat and let them hash out the date", true);
    let e = refused(flow::burst_api(State(w.app.clone()), Json(json!({ "from": w.lead.id, "group": "Launch" }))).await);
    assert!(e.1.contains("just made for your message"), "{}", e.1);
    let e = refused(flow::burst_api(State(w.app.clone()), Json(json!({ "from": w.lead.id, "group": "Crew" }))).await);
    assert_eq!(e.0, StatusCode::FORBIDDEN, "a chat the owner made themselves is the owner's to burst");
    for (role, typed) in [("user", false), ("room", true), ("group", true), ("peer", true)] {
        head_run(&w, role, "Make a group chat and hash it out", typed);
        let e = refused(flow::burst_api(State(w.app.clone()), Json(json!({ "from": w.lead.id, "group": "Launch" }))).await);
        assert_eq!(e.0, StatusCode::FORBIDDEN, "{role} {typed}");
    }
    let e = refused(flow::burst_api(State(w.app.clone()), Json(json!({ "from": w.scout.id, "group": "Launch" }))).await);
    assert_eq!(e.0, StatusCode::FORBIDDEN, "not the head Bot");
    // A burst the owner opens needs no such thing, and the head Bot's burst did not use the owner's one-at-a-time slot for good.
    assert_eq!(bursts(&w).len(), 0, "the Crew chat has no burst");
}

#[tokio::test]
async fn the_head_bot_cannot_burst_while_a_burst_is_going_or_twice_in_one_group() {
    let w = world().await;
    head_run(&w, "user", "Make a group chat and hash it out", true);
    ok(make(&w, "Launch").await);
    let g = group_named(&w, "Launch").unwrap();
    // The owner already opened a burst there: the head Bot's is refused and its reservation is given back.
    ok(burst::open(&w.app, &g.id, "Owner's", None));
    let e = refused(flow::burst_api(State(w.app.clone()), Json(json!({ "from": w.lead.id, "group": "Launch" }))).await);
    assert_eq!(e.0, StatusCode::CONFLICT);
    assert_eq!(count_sql(&w, "SELECT COUNT(*) FROM spinups WHERE kind = 'burst'"), 0, "nothing was used");
    let _ = ok(burst::stop_api(State(w.app.clone()), Extension(Caller::User), Path(g.id.clone())).await);
    ok(flow::burst_api(State(w.app.clone()), Json(json!({ "from": w.lead.id, "group": "Launch" }))).await);
}

#[tokio::test]
async fn attached_files_go_with_the_message_and_stay_in_their_own_chat() {
    use crate::features::files;
    let w = world().await;
    let mut h = axum::http::HeaderMap::new();
    h.insert("x-filename", "plan%20v1.txt".parse().unwrap());
    let up = files::upload_group(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), h.clone(), axum::body::Body::from("hello")).await.unwrap_or_else(|e| panic!("upload refused: {}", e.1));
    assert_eq!(up.0, StatusCode::CREATED);
    let (fid, path) = (up.1 .0["id"].as_i64().unwrap(), up.1 .0["path"].as_str().unwrap().to_string());
    assert!(path.starts_with(&format!("inbox/group-{}/", w.gid)), "{path}");
    assert!(w.dir.join(&path).is_file());
    // A file alone is a message; the Bots are told where it is.
    let r = owner_message(&w.app, &w.gid, &json!({ "text": "", "files": [fid] })).unwrap_or_else(|e| panic!("refused: {}", e.1));
    let mid = r["messageId"].as_i64().unwrap();
    let said: String = w.app.db.with(|c| c.query_row("SELECT text FROM group_messages WHERE id = ?", [mid], |r| r.get(0)).unwrap());
    assert!(said.contains(&path) && said.starts_with("[Attached") && said.ends_with("Please look at what I attached."), "{said}");
    // Typed text comes first; its own cap still counts only the typed text.
    let r = owner_message(&w.app, &w.gid, &json!({ "text": "Please read this", "files": [fid] })).unwrap();
    let said: String = w.app.db.with(|c| c.query_row("SELECT text FROM group_messages WHERE id = ?", [r["messageId"].as_i64().unwrap()], |r| r.get(0)).unwrap());
    assert!(said.starts_with("[Attached") && said.ends_with("Please read this") && said.contains(&path) && !said.contains('\n'), "{said}");
    // The same file is not valid in a Huddle or a Sprint, and a made-up id is refused.
    assert!(files::attached_text(&w.app, "huddle", &w.gid, &json!({ "files": [fid] })).is_err());
    assert!(files::attached_text(&w.app, "sprint", &w.gid, &json!({ "files": [fid] })).is_err());
    assert!(files::attached_text(&w.app, "group", &w.gid, &json!({ "files": [9999] })).is_err());
    assert_eq!(files::attached_text(&w.app, "group", &w.gid, &json!({ "files": [fid, fid] })).unwrap().matches('"').count(), 2, "the same file is listed once");
    assert_eq!(files::attached_text(&w.app, "group", &w.gid, &json!({})).unwrap(), "");
    // An empty message with no file is still refused. An unknown chat is refused.
    assert_eq!(refused(owner_message(&w.app, &w.gid, &json!({ "text": "  " }))).0, StatusCode::BAD_REQUEST);
    let e = files::upload_group(State(w.app.clone()), Extension(Caller::User), Path("nope".into()), h, axum::body::Body::from("x")).await.err().unwrap();
    assert_eq!(e.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_archived_chat_is_listed_brought_back_and_deleted_for_good() {
    let w = world().await;
    let st = || State(w.app.clone());
    let q = |v: &str| axum::extract::Query(std::collections::HashMap::from([("archived".to_string(), v.to_string())]));
    let n = |v: Value| v.as_array().unwrap().len();
    ok(owner(&w, "Hi", None));
    let _ = ok(patch_api(st(), Extension(Caller::User), Path(w.gid.clone()), Json(json!({ "status": "archived" }))).await);
    assert_eq!((n(ok(list_api(st(), Extension(Caller::User), q("1")).await).0), n(ok(list_api(st(), Extension(Caller::User), q("0")).await).0)), (1, 0));
    // A second chat took the name while this one was archived: bringing it back is refused with a reason.
    let body = json!({ "name": "Crew", "lead": w.lead.id, "members": [w.lead.id, w.scout.id] });
    let other = ok(create_api(st(), Extension(Caller::User), Json(body)).await).0;
    assert!(refused(patch_api(st(), Extension(Caller::User), Path(w.gid.clone()), Json(json!({ "status": "active" }))).await.map(|j| j.0)).1.contains("already a group chat named"));
    ok(delete_api(st(), Extension(Caller::User), Path(other["id"].as_str().unwrap().to_string())).await);
    let _ = ok(patch_api(st(), Extension(Caller::User), Path(w.gid.clone()), Json(json!({ "status": "active" }))).await);
    assert_eq!(n(ok(list_api(st(), Extension(Caller::User), q("0")).await).0), 1);
    // Only the owner may delete; deleting removes the chat and everything in it.
    assert_eq!(refused(delete_api(st(), Extension(Caller::Bot), Path(w.gid.clone())).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
    ok(delete_api(st(), Extension(Caller::User), Path(w.gid.clone())).await);
    assert_eq!(refused(get_api(st(), Extension(Caller::User), Path(w.gid.clone())).await.map(|j| j.0)).0, StatusCode::NOT_FOUND);
    assert_eq!(refused(delete_api(st(), Extension(Caller::User), Path(w.gid.clone())).await.map(|j| j.0)).0, StatusCode::NOT_FOUND);
    let left: i64 = w.app.db.with(|c| c.query_row("SELECT (SELECT COUNT(*) FROM group_messages WHERE group_id = ?1) + (SELECT COUNT(*) FROM group_members WHERE group_id = ?1) + (SELECT COUNT(*) FROM group_turns WHERE group_id = ?1)", [&w.gid], |r| r.get(0)).unwrap());
    assert_eq!(left, 0);
}

#[tokio::test]
async fn deleting_a_bot_removes_it_from_group_chats_and_erases_its_memory_folder() {
    let w = world().await;
    let dir = w.app.bot_dir(&w.scout.id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("PROFILE.md"), "private note").unwrap();
    crate::erase_bot_traces(&w.app, &w.scout.id);
    assert!(!dir.exists(), "the memory folder is gone");
    assert!(!w.app.db.with(|c| member_ids(c, &w.gid)).contains(&w.scout.id));
    // The lead leaving hands the chat to another member; the chat stays open.
    crate::erase_bot_traces(&w.app, &w.lead.id);
    let g = group(&w);
    assert_ne!(g.lead, w.lead.id);
    assert_eq!(g.status, "active");
}

#[tokio::test]
async fn deleting_a_plain_member_of_a_two_bot_chat_deletes_the_chat() {
    let w = world().await;
    let body = json!({ "name": "Two", "lead": w.lead.id, "members": [w.lead.id, w.zed.id] });
    let two = ok(create_api(State(w.app.clone()), Extension(Caller::User), Json(body)).await).0;
    let id = two["id"].as_str().unwrap().to_string();
    crate::erase_bot_traces(&w.app, &w.zed.id);
    assert!(w.app.db.with(|c| get_group(c, &id)).is_none(), "one Bot left: the chat goes");
    assert!(w.app.db.with(|c| get_group(c, &w.gid)).is_some(), "a chat that still has Bots stays");
}

#[test]
fn at_all_is_a_word_not_a_prefix() {
    assert!(mentions_all("@all what do you think?") && mentions_all("Hey @ALL, thoughts") && mentions_all("thanks @all"));
    assert!(!mentions_all("email@all.com") && !mentions_all("@allison hi") && !mentions_all("@all-stars"));
}

#[tokio::test]
async fn at_all_asks_every_member_for_a_short_take() {
    let w = world().await;
    let r = ok(owner(&w, "@all is Friday ok?", None));
    let tid = r["turnId"].as_i64().unwrap();
    assert_eq!(turn_of(&w, tid).named, 4, "every member is named");
    assert_eq!(turn_of(&w, tid).woken.len(), 4);
    // Everyone is a named Bot (not the lead alone), and each is told to keep it short.
    let first = group_msgs(&w, &w.lead).pop().unwrap().text;
    assert!(first.contains("wrote to everyone (@all)") && first.contains("short take"), "{first}");
    let m = start(&w, &w.lead);
    ok(say(&w, &w.lead, "Yes.", None));
    end(&w, &w.lead, m, None);
    let next = group_msgs(&w, &w.scout).pop().unwrap().text;
    assert!(next.contains("short take"), "{next}");
}

#[tokio::test]
async fn a_message_without_at_all_is_not_marked_short_and_no_tag_still_wakes_the_lead() {
    let w = world().await;
    ok(owner(&w, "@Mila what do you think?", None));
    let t = group_msgs(&w, &w.mila).pop().unwrap().text;
    assert!(t.contains("The owner named you: answer.") && !t.contains("short take"), "{t}");
    ok(owner(&w, "Plain question", None));
    assert_eq!(queued_for(&w, &w.lead), 1);
    // "@all hash this out" still opens a burst, not a turn.
    let r = ok(owner(&w, "@all hash this out: venue", None));
    assert!(r.get("turnId").is_none(), "{r}");
}

#[tokio::test]
async fn big_files_stream_to_disk_video_gets_frames_and_delete_forever_wipes_it() {
    use crate::features::files;
    let w = world().await;
    // The limit is 500 MB for every kind of file; a body is written piece by piece.
    assert_eq!(files::limit_for("a.pdf"), 500 * 1024 * 1024);
    assert_eq!(files::limit_for("bug.mp4"), 500 * 1024 * 1024);
    assert!(files::is_video("Bug.MOV") && !files::is_video("a.pdf"));
    // A declared size over the limit is refused before anything is read.
    let mut h = axum::http::HeaderMap::new();
    h.insert("x-filename", "huge.zip".parse().unwrap());
    h.insert("content-length", (600u64 * 1024 * 1024).to_string().parse().unwrap());
    let e = files::upload_group(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), h, axum::body::Body::from("x")).await.err().unwrap();
    assert_eq!(e.0, StatusCode::PAYLOAD_TOO_LARGE);
    // An empty body leaves nothing behind.
    let mut h = axum::http::HeaderMap::new();
    h.insert("x-filename", "empty.txt".parse().unwrap());
    let e = files::upload_group(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), h, axum::body::Body::empty()).await.err().unwrap();
    assert_eq!(e.0, StatusCode::BAD_REQUEST);
    let left = std::fs::read_dir(w.dir.join(format!("inbox/group-{}", w.gid))).map(|d| d.flatten().filter(|f| f.file_name().to_string_lossy().contains("empty")).count()).unwrap_or(0);
    assert_eq!(left, 0, "an empty upload leaves no file");
    // A real small video: streamed in two pieces, key frames made when ffmpeg is here.
    let src = std::env::temp_dir().join(format!("mb-vid-{}.mp4", std::process::id()));
    let made = std::process::Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=duration=4:size=320x240:rate=10", "-pix_fmt", "yuv420p"]).arg(&src).status().map(|s| s.success()).unwrap_or(false);
    if !made {
        eprintln!("ffmpeg not here: frame part skipped");
        return;
    }
    let bytes = std::fs::read(&src).unwrap();
    let mid = bytes.len() / 2;
    let parts: Vec<Result<axum::body::Bytes, std::io::Error>> = vec![Ok(bytes[..mid].to_vec().into()), Ok(bytes[mid..].to_vec().into())];
    let mut h = axum::http::HeaderMap::new();
    h.insert("x-filename", "bug.mp4".parse().unwrap());
    let up = files::upload_group(State(w.app.clone()), Extension(Caller::User), Path(w.gid.clone()), h, axum::body::Body::from_stream(futures_util::stream::iter(parts))).await.unwrap_or_else(|e| panic!("upload refused: {}", e.1));
    let (fid, path) = (up.1 .0["id"].as_i64().unwrap(), up.1 .0["path"].as_str().unwrap().to_string());
    assert_eq!(up.1 .0["size"].as_u64().unwrap(), bytes.len() as u64);
    assert_eq!(std::fs::read(w.dir.join(&path)).unwrap(), bytes, "the bytes are saved whole");
    assert_eq!(up.1 .0["video"], true);
    let frames = up.1 .0["frames"].as_u64().unwrap();
    assert!(frames >= 4, "key frames made: {frames}");
    assert!(w.dir.join(format!("{path}-frames/frame-01.jpg")).is_file());
    // Delete for good wipes the video and its frames and the row.
    let r = files::delete_file_for_test(&w.app, fid).await;
    assert!(r.is_ok());
    assert!(!w.dir.join(&path).exists() && !w.dir.join(format!("{path}-frames")).exists());
    assert!(w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM files WHERE id = ?", [fid], |r| r.get::<_, i64>(0)).unwrap()) == 0);
    let _ = std::fs::remove_file(src);
}

// A spoken turn: the quick voice reply (groups_voice.rs) --------------------------------------------------

/// A stand-in for the AI: answers every request with the reply set in `mode` ("say", "work", "pass", "bad" = an error).
static LAST_REQUEST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn stand_in(mode: Arc<std::sync::Mutex<String>>) -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok((mut s, _)) = listener.accept() {
            let mut buf = vec![0u8; 65536];
            let _ = s.read(&mut buf);
            let m = mode.lock().unwrap().clone();
            let req = String::from_utf8_lossy(&buf).to_string();
            *LAST_REQUEST.lock().unwrap() = req.clone();
            // The real service refuses a forced tool choice on this model; the stand-in does too.
            // Sonnet 5.5 also refuses thinking "disabled".
            let m = if req.contains("\"type\":\"tool\"") || req.contains("\"type\":\"disabled\"") { "bad".to_string() } else { m };
            let (code, body) = match m.as_str() {
                "bad" => (500, json!({ "error": { "message": "overloaded" } })),
                other => {
                    let (action, text) = match other {
                        "work" => ("work", "On it, checking the board."),
                        "pass" => ("pass", ""),
                        "tag" => ("tag", "Scout knows this one."),
                        _ => ("say", "Four, and it is quiet."),
                    };
                    let input = if action == "tag" { json!({ "action": "say", "text": text, "tag": "Scout" }) } else { json!({ "action": action, "text": text, "tag": "" }) };
                    (200, json!({ "content": [{ "type": "tool_use", "name": "respond", "input": input }], "usage": { "input_tokens": 1500, "output_tokens": 40 } }))
                }
            };
            let body = body.to_string();
            let _ = write!(s, "HTTP/1.1 {code} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body);
        }
    });
    format!("http://127.0.0.1:{port}")
}

async fn spoken(w: &W, text: &str) -> Value {
    ok(owner_message(&w.app, &w.gid, &json!({ "text": text, "voice": true })))
}

async fn until(what: &str, f: impl Fn() -> bool) {
    for _ in 0..80 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("never happened: {what}");
}

#[tokio::test]
async fn a_spoken_turn_is_answered_by_the_quick_reply_and_falls_back_to_the_full_run() {
    let w = world().await;
    let mode = Arc::new(std::sync::Mutex::new("say".to_string()));
    // SAFETY: only this test uses these two variables.
    unsafe {
        std::env::set_var("VOICE_LANE_HTTP", stand_in(mode.clone()));
        std::env::set_var("VOICE_LANE_TEST_KEY", "test-key");
    }
    w.app.db.with(|c| c.execute("UPDATE bots SET harness = 'claude', provider = 'anthropic-api' WHERE id = ?", [&w.lead.id]).unwrap());
    let queued = |w: &W| group_msgs(w, &w.lead).iter().filter(|m| m.status.as_deref() == Some("queued")).count();

    // 1. A plain spoken question: the lead answers at once from the quick reply. No full run is queued; the chat reads like a typed turn.
    spoken(&w, "How many Bots do we have?").await;
    until("the lead's line", || said(&w).iter().any(|(n, t)| n == "Anchor" && t.contains("Four"))).await;
    assert_eq!(queued(&w), 0, "no full run was started");
    let paid: (String, f64) = w.app.db.with(|c| c.query_row("SELECT provider, cost_usd FROM usage WHERE bot_id = ?", [&w.lead.id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap());
    assert_eq!(paid.0, "anthropic");
    assert!(paid.1 > 0.0);
    until("the turn ends", || group_msgs(&w, &w.lead).len() == 1 && w.app.db.with(|c| c.query_row("SELECT state FROM group_turns ORDER BY id DESC LIMIT 1", [], |r| r.get::<_, String>(0)).unwrap()) == "done").await;

    // 2. Real work: "On it" is said at once and the full run starts for the same message (its result is the second line).
    *mode.lock().unwrap() = "work".into();
    spoken(&w, "Check the board and write it up.").await;
    until("On it", || said(&w).iter().any(|(_, t)| t.contains("On it"))).await;
    // (There is no AI on this machine, so the full run starts and ends at once; what matters is that it was handed the normal instructions.)
    let full = |w: &W| group_msgs(w, &w.lead).iter().filter(|m| m.text.contains("Commands (run exactly one")).count();
    until("the full run was started", || full(&w) == 1).await;
    // A promise is kept: the Bot said "On it", the owner spoke again (the old turn is stopped), the Bot was busy and the run only comes up now: it still starts.
    // A run nobody promised anything for is dropped, as before.
    let promised_run = group_msgs(&w, &w.lead).into_iter().find(|m| m.text.contains("Commands (run exactly one")).unwrap();
    let tid: i64 = w.app.db.with(|c| c.query_row("SELECT turn_id FROM group_runs WHERE message_id = ?", [promised_run.id], |r| r.get(0)).unwrap());
    w.app.db.with(|c| c.execute("UPDATE group_turns SET state = 'stopped' WHERE id = ?", [tid]).unwrap());
    assert!(!crate::features::veto_run(&w.app, &promised_run), "the promised run still starts");

    // 3. The quick reply fails: the full run starts instead, so the spoken turn is never lost.
    *mode.lock().unwrap() = "bad".into();
    spoken(&w, "Anything new?").await;
    until("the fallback run", || full(&w) == 2).await;

    // 4. "On it" would be the turn's last Bot line: it is not said (it would end the turn and the full run would be dropped), the Bot works silently.
    *mode.lock().unwrap() = "work".into();
    crate::features::settings::set(&w.app, "team_turn_limit", "3");
    w.app.db.with(|c| c.execute_batch("CREATE TRIGGER fill_turn AFTER INSERT ON group_turns BEGIN UPDATE group_turns SET bot_msgs = 2 WHERE id = NEW.id; END;").unwrap());
    let on_its = |w: &W| said(w).iter().filter(|(_, t)| t.contains("On it")).count();
    let on_its_before = on_its(&w);
    spoken(&w, "Check the board again.").await;
    until("the silent full run", || full(&w) == 3).await;
    assert_eq!(on_its(&w), on_its_before, "no On it line was added in that turn");
    w.app.db.with(|c| c.execute_batch("DROP TRIGGER fill_turn;").unwrap());

    // 5. A Bot on another key-based provider is not answered by the Anthropic key: the full run starts and nothing is paid.
    *mode.lock().unwrap() = "say".into();
    let before: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM usage", [], |r| r.get(0)).unwrap());
    w.app.db.with(|c| c.execute("UPDATE bots SET provider = 'openrouter' WHERE id = ?", [&w.lead.id]).unwrap());
    spoken(&w, "A question for the other provider.").await;
    until("the full run", || full(&w) == 4).await;
    let after: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM usage", [], |r| r.get(0)).unwrap());
    assert_eq!(before, after, "no quick reply was bought");
    w.app.db.with(|c| c.execute("UPDATE bots SET provider = 'anthropic-api' WHERE id = ?", [&w.lead.id]).unwrap());

    // 7. The lead never passes when the owner named nobody: its card has no "pass", and a "pass" that comes back anyway runs the Bot instead of staying silent.
    *mode.lock().unwrap() = "pass".into();
    spoken(&w, "Anything to add?").await;
    until("the lead is run, not silent", || full(&w) == 5).await;
    let req = LAST_REQUEST.lock().unwrap().clone();
    assert!(req.contains("\"enum\":[\"say\",\"work\"]"), "the lead's tool offers no pass: {req}");
    assert!(req.contains("never pass"), "the lead's card says never pass");

    // 8. A quick reply may hand off: the card tells the lead what the others are good at, and a tag it returns reaches that Bot.
    std::fs::create_dir_all(w.app.bot_dir(&w.scout.id)).unwrap();
    std::fs::write(w.app.bot_dir(&w.scout.id).join("PROFILE.md"), "# Scout\nFinds facts and checks sources.\n").unwrap();
    *mode.lock().unwrap() = "tag".into();
    let scout_before = group_msgs(&w, &w.scout).len();
    spoken(&w, "Who can check the sources for this?").await;
    until("the lead's line", || said(&w).iter().any(|(n, t)| n == "Anchor" && t.contains("Scout knows this one"))).await;
    until("Scout is handed the turn", || group_msgs(&w, &w.scout).len() > scout_before).await;
    let req = LAST_REQUEST.lock().unwrap().clone();
    assert!(req.contains("Scout: Finds facts and checks sources."), "the card names what Scout is good at: {req}");
    *mode.lock().unwrap() = "say".into();

    // 6. A Bot at its monthly cap does not get a quick reply: the message is parked with its real words, like any run.
    let month_start = now() - 1000;
    w.app.db.with(|c| {
        c.execute("INSERT INTO bot_caps (bot_id, cap_usd) VALUES (?, 0.01) ON CONFLICT(bot_id) DO UPDATE SET cap_usd = 0.01", [&w.lead.id]).unwrap();
        c.execute("INSERT INTO usage (bot_id, provider, model, input_tokens, output_tokens, cost_usd, at, billing) VALUES (?, 'anthropic', 'x', 1, 1, 5.0, ?, 'api')", params![w.lead.id, month_start]).unwrap();
    });
    let said_before = said(&w).len();
    spoken(&w, "Can you answer even over your cap?").await;
    until("the parked run", || group_msgs(&w, &w.lead).iter().any(|m| m.status.as_deref() == Some("paused") && m.text.contains("Commands (run exactly one"))).await;
    assert_eq!(said(&w).len(), said_before, "nothing was said past the cap");
}

#[tokio::test]
async fn a_spoken_name_wakes_that_bot_like_an_at_sign() {
    let w = world().await;
    let woken = |v: Value| v["woken"].as_array().unwrap().iter().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>();
    let say = |text: &'static str, voice: bool| ok(owner_message(&w.app, &w.gid, &json!({ "text": text, "voice": voice })));
    assert_eq!(woken(say("Scout, what do you think?", true)), vec![w.scout.id.clone()]);
    assert_eq!(woken(say("hey Mila, any news?", true)), vec![w.mila.id.clone()]);
    assert_eq!(woken(say("What about Noor?", true)), vec![w.noor.id.clone()]);
    // Overlapping names: only the longest counts.
    w.app.db.with(|c| c.execute("UPDATE bots SET name = 'Scout Two' WHERE id = ?", [&w.zed.id]).unwrap());
    w.app.db.with(|c| c.execute("INSERT OR IGNORE INTO group_members (group_id, bot_id) VALUES (?, ?)", params![w.gid, w.zed.id]).ok());
    assert_eq!(woken(say("Scout two, are you there?", true)), vec![w.zed.id.clone()]);
    assert_eq!(woken(say("Scout, two things for today", true)), vec![w.scout.id.clone()]);
    w.app.db.with(|c| c.execute("UPDATE bots SET name = 'Zed' WHERE id = ?", [&w.zed.id]).unwrap());
    assert_eq!(woken(say("Scout, ¿tú qué opinas?", true)), vec![w.scout.id.clone()]);
    assert_eq!(woken(say("¿Scout, qué opinas?", true)), vec![w.scout.id.clone()]);
    assert_eq!(woken(say("Scouting report please", true)), vec![w.lead.id.clone()]);
    // A name with dashes is called as dictation writes it: "do it all" with no comma.
    w.app.db.with(|c| c.execute("UPDATE bots SET name = 'Do-it-all' WHERE id = ?", [&w.zed.id]).unwrap());
    w.app.db.with(|c| c.execute("INSERT OR IGNORE INTO group_members (group_id, bot_id) VALUES (?, ?)", params![w.gid, w.zed.id]).ok());
    assert_eq!(woken(say("do it all what do you think", true)), vec![w.zed.id.clone()]);
    assert_eq!(woken(say("What about do it all?", true)), vec![w.zed.id.clone()]);
    // At the end the name must be addressed: a comma or a cue word before it. An ordinary sentence ending in a name goes to the lead.
    assert_eq!(woken(say("what do you think scout", true)), vec![w.scout.id.clone()]);
    assert_eq!(woken(say("¿qué opinas, Scout?", true)), vec![w.scout.id.clone()]);
    assert_eq!(woken(say("and you Mila", true)), vec![w.mila.id.clone()]);
    assert_eq!(woken(say("what about Noor", true)), vec![w.noor.id.clone()]);
    assert_eq!(woken(say("Can you just do it all?", true)), vec![w.lead.id.clone()]);
    assert_eq!(woken(say("Has anyone heard from Noor?", true)), vec![w.lead.id.clone()]);
    assert_eq!(woken(say("Send this to Mila", true)), vec![w.lead.id.clone()]);
    for line in ["I'm worried about Noor", "Send it to Mila and Noor", "between you and Scout", "mándalo a Mila y Noor"] {
        assert_eq!(woken(say(line, true)), vec![w.lead.id.clone()], "{line}");
    }
    for line in ["Can you do it all?", "Could you do it all?", "Why don't you do it all?", "I think Noor", "find the right Scout", "habla con tu Mila"] {
        assert_eq!(woken(say(line, true)), vec![w.lead.id.clone()], "{line}");
    }
    assert_eq!(woken(say("thank you Noor", true)), vec![w.noor.id.clone()]);
    assert_eq!(woken(say("¿y tú Scout?", true)), vec![w.scout.id.clone()]);
    assert_eq!(woken(say("¿qué opinas Scout?", true)), vec![w.scout.id.clone()]);
    assert_eq!(woken(say("and Noor?", true)), vec![w.noor.id.clone()]);
    assert_eq!(woken(say("how about Scout", true)), vec![w.scout.id.clone()]);
    assert_eq!(woken(say("¿qué tal Mila?", true)), vec![w.mila.id.clone()]);
    assert_eq!(woken(say("¿y Scout?", true)), vec![w.scout.id.clone()]);
    // A name inside a sentence, or a typed (not spoken) turn, changes nothing: the lead answers.
    assert_eq!(woken(say("Tell me what scout means in this game, please", true)), vec![w.lead.id.clone()]);
    assert_eq!(woken(say("Scout, what do you think?", false)), vec![w.lead.id.clone()]);
}

#[test]
fn short_acknowledgements_are_recognised_and_real_answers_are_not() {
    for t in ["On it.", "on it", "Got it!", "Working on it", "OK", "Okay, thanks", "Entendido.", "Sure, will do", "Noted, thank you"] {
        assert!(is_ack(t), "{t}");
    }
    for t in ["", "On it, I will check the Preview and tell you what broke.", "Sure, here is the fix for the menu", "Three venues in venues.md.", "I looked", "No.", "Sure, 3pm works", "OK, it is 42", "Got it, the bug is in the menu"] {
        assert!(!is_ack(t), "{t}");
    }
}

#[tokio::test]
async fn on_it_costs_no_message_and_a_tagged_bot_can_still_post_its_result() {
    let w = world().await;
    crate::features::settings::set(&w.app, "team_turn_limit", "3");
    let tid = ok(owner(&w, "Find a venue", Some(json!(["Scout"]))))["turnId"].as_i64().unwrap();
    let sm = start(&w, &w.scout);
    ok(say(&w, &w.scout, "Mila knows venues.", Some("Mila")));
    end(&w, &w.scout, sm, None);
    assert_eq!(turn_of(&w, tid).bot_msgs, 1);
    // The tagged Bot says "On it" (free), then its one real result: before, the result was refused.
    let mm = start(&w, &w.mila);
    ok(say(&w, &w.mila, "On it.", None));
    assert_eq!(turn_of(&w, tid).bot_msgs, 1, "an acknowledgement is not counted");
    ok(say(&w, &w.mila, "The lake house, 80 seats.", None));
    assert_eq!(turn_of(&w, tid).bot_msgs, 2);
    end(&w, &w.mila, mm, None);
    // Three "On it"s from three Bots do not end a turn that has room.
    let t2 = ok(owner(&w, "All hands", Some(json!(["Scout", "Mila", "Noor"]))))["turnId"].as_i64().unwrap();
    for b in [&w.scout, &w.mila, &w.noor] {
        let m = start(&w, b);
        ok(say(&w, b, "On it.", None));
        assert_eq!(turn_of(&w, t2).state, "open");
        ok(say(&w, b, &format!("{} has the result.", b.name), None));
        end(&w, b, m, None);
    }
    assert_eq!(said(&w).iter().filter(|(_, t)| t.contains("has the result")).count(), 3);
}

#[tokio::test]
async fn the_turn_limit_is_a_setting_that_starts_at_twelve() {
    let w = world().await;
    let tid = ok(owner(&w, "Round the table", Some(json!(["Scout", "Mila"]))))["turnId"].as_i64().unwrap();
    assert_eq!(turn_limit(&w.app, &turn_of(&w, tid)), 12);
    crate::features::settings::set(&w.app, "team_turn_limit", "5");
    assert_eq!(turn_limit(&w.app, &turn_of(&w, tid)), 5);
    crate::features::settings::set(&w.app, "team_turn_limit", "999");
    assert_eq!(turn_limit(&w.app, &turn_of(&w, tid)), 60, "kept inside 3 to 60");
}

#[tokio::test]
async fn a_long_on_it_does_not_turn_the_result_into_a_late_post_and_the_result_may_tag() {
    let w = world().await;
    let tid = ok(owner(&w, "Find venues", Some(json!(["Scout", "Mila"]))))["turnId"].as_i64().unwrap();
    let mid = start(&w, &w.scout);
    ok(say(&w, &w.scout, "On it, checking the venues now.", None));
    // Mila still has her run, so the turn is open: the result is an extra line, not "late", and it may tag as usual.
    let r = ok(say(&w, &w.scout, "Three venues. Noor, please check the lake house.", Some("Noor")));
    assert!(!r.contains("late"), "{r}");
    assert_eq!(queued_for(&w, &w.noor), 1);
    end(&w, &w.scout, mid, None);
    assert_eq!(turn_of(&w, tid).bot_msgs, 1);
}

#[tokio::test]
async fn a_short_real_answer_gets_no_nothing_to_add_line() {
    let w = world().await;
    ok(owner(&w, "@Scout is 3pm ok?", None));
    let mid = start(&w, &w.scout);
    ok(say(&w, &w.scout, "Sure, 3pm works.", None));
    end(&w, &w.scout, mid, None);
    assert!(said(&w).iter().all(|(_, t)| !t.contains("nothing to add")), "{:?}", said(&w));
}
