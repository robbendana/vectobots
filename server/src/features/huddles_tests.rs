//! Tests for Huddles. A child of `huddles`.
//! The Bots run on a harness that does not exist: a queued run is taken out of the queue and pretended
//! (`fake_run`), the Bot's `botctl huddle` command is called, and the run is ended with `on_run_finished`.

use super::*;
use crate::db::{Bot, Db};
use crate::runner::Config;
use std::path::PathBuf;

struct W {
    app: Arc<App>,
    dir: PathBuf,
    lead: Bot,
    scout: Bot,
    mila: Bot,
    noor: Bot,
    zed: Bot,
    hid: String,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Anchor (primary, leads), Scout, Mila and Noor in the Huddle "Crew". Zed is outside it.
async fn world() -> W {
    let dir = std::env::temp_dir().join(format!("huddles-test-{}-{}", std::process::id(), crate::short_id()));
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
    let hid = made["id"].as_str().unwrap().to_string();
    W { app, dir, lead, scout, mila, noor, zed, hid }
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

fn ask(w: &W, text: &str, bots: Option<Value>) -> Result<Value, ApiError> {
    let mut v = json!({ "text": text });
    if let Some(b) = bots {
        v["bots"] = b;
    }
    ask_in(&w.app, &w.hid, &v)
}
fn ask_id(w: &W, text: &str, bots: Option<Value>) -> i64 {
    ok(ask(w, text, bots))["askId"].as_i64().unwrap()
}
fn ask_row(w: &W, aid: i64) -> Ask {
    w.app.db.with(|c| get_ask(c, aid)).unwrap()
}
fn state(w: &W, aid: i64) -> String {
    ask_row(w, aid).state
}
fn huddle_msgs(w: &W, bot: &Bot) -> Vec<Message> {
    w.app.db.messages(&bot.id, 1000).into_iter().filter(|m| m.role == "huddle").collect()
}
fn last_text(w: &W, bot: &Bot) -> String {
    huddle_msgs(w, bot).pop().map(|m| m.text).unwrap_or_default()
}

/// The Bot's newest queued Huddle run starts (taken out of the queue, pretended). Returns its message id.
fn start(w: &W, bot: &Bot) -> i64 {
    let m = huddle_msgs(w, bot).pop().expect("a huddle message");
    assert!(w.app.take_queued(&bot.id, m.id), "the run was queued");
    w.app.fake_run(&bot.id, m.id, "huddle", true);
    m.id
}
fn end(w: &W, bot: &Bot, mid: i64, cost: Option<f64>) {
    w.app.end_fake_run(&bot.id);
    F.on_run_finished(&w.app, &bot.id, &RunSummary { message_id: mid, role: "huddle".into(), cost_usd: cost, ..Default::default() });
}
fn pick(w: &W, from: &Bot, bots: &str) -> Result<String, ApiError> {
    bot_pick(&w.app, &json!({ "from": from.id, "huddle": "Crew", "bots": bots }))
}
fn answer(w: &W, from: &Bot, position: &str, line: &str) -> Result<String, ApiError> {
    bot_answer(&w.app, &json!({ "from": from.id, "huddle": "Crew", "position": position, "line": line }))
}
fn conclude(w: &W, from: &Bot, text: &str) -> Result<String, ApiError> {
    bot_conclude(&w.app, &json!({ "from": from.id, "huddle": "Crew", "answer": text }))
}

/// A Bot's whole turn: its run starts, it answers, the run ends.
fn bot_answers(w: &W, bot: &Bot, position: &str, line: &str) {
    let mid = start(w, bot);
    ok(answer(w, bot, position, line));
    end(w, bot, mid, None);
}
fn lead_concludes(w: &W, text: &str) {
    let mid = start(w, &w.lead);
    ok(conclude(w, &w.lead, text));
    end(w, &w.lead, mid, None);
}

/// An ask answered by Scout (agrees) and Mila (`mila`) and concluded: it waits at `ready`.
fn ready_ask(w: &W, mila: &str) -> i64 {
    let aid = ask_id(w, "Should we launch on Friday?", Some(json!(["Scout", "Mila"])));
    bot_answers(w, &w.scout, "agrees", "Friday works for me.");
    bot_answers(w, &w.mila, mila, "Only if the venue is booked.");
    lead_concludes(w, "Launch on Friday once the venue is booked. Mila owns the booking.");
    assert_eq!(state(w, aid), "ready");
    aid
}

fn rooms_of(w: &W) -> Vec<(String, String, String, f64)> {
    w.app.db.with(|c| {
        let mut s = c.prepare("SELECT name, goal, lead_bot, budget_usd FROM rooms ORDER BY created_at, rowid").unwrap();
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().flatten().collect()
    })
}

// The flow ----------------------------------------------------------------------------------------------

#[tokio::test]
async fn asking_with_bots_given_skips_the_pick() {
    let w = world().await;
    let aid = ask_id(&w, "Is the price right?", Some(json!(["Scout", "Mila"])));
    assert_eq!(state(&w, aid), "answering");
    assert_eq!(huddle_msgs(&w, &w.lead).len(), 0, "the lead is not asked to pick");
    for b in [&w.scout, &w.mila] {
        let t = last_text(&w, b);
        assert!(t.contains("Is the price right?") && t.contains(&format!("huddle answer \"{}\"", w.hid)), "{t}");
    }
    assert!(huddle_msgs(&w, &w.noor).is_empty());
    assert_eq!(w.app.db.with(|c| asked_bots(c, aid)), vec![w.scout.id.clone(), w.mila.id.clone()]);
    // The lead tapped as a face is left out: it writes the answer.
    w.app.db.with(|c| c.execute("UPDATE huddle_asks SET state = 'decided'", []).ok());
    let b = ask_id(&w, "Again?", Some(json!(["Anchor", "Noor"])));
    assert_eq!(w.app.db.with(|c| asked_bots(c, b)), vec![w.noor.id.clone()]);
    // A Bot that is not in the Huddle is refused.
    w.app.db.with(|c| c.execute("UPDATE huddle_asks SET state = 'decided'", []).ok());
    assert!(refused(ask(&w, "Hi", Some(json!(["Zed"])))).1.contains("not in this Huddle"));
}

#[tokio::test]
async fn a_huddle_with_one_other_bot_never_needs_a_pick() {
    let w = world().await;
    let body = json!({ "name": "Pair", "lead": w.lead.id, "members": [w.lead.id, w.zed.id] });
    let made = create_api(State(w.app.clone()), Extension(Caller::User), Json(body)).await.unwrap().0;
    let id = made["id"].as_str().unwrap();
    let aid = ok(ask_in(&w.app, id, &json!({ "text": "Quick one?" })))["askId"].as_i64().unwrap();
    assert_eq!(state(&w, aid), "answering");
    assert_eq!(huddle_msgs(&w, &w.zed).len(), 1);
}

#[tokio::test]
async fn pick_then_answers_then_conclude_then_go() {
    let w = world().await;
    let aid = ask_id(&w, "Which city first?", None);
    assert_eq!(state(&w, aid), "picking");
    // The lead gets the question, the roster (not itself) and the command.
    let t = last_text(&w, &w.lead);
    assert!(t.contains("Which city first?") && t.contains("Scout, Mila, Noor") && !t.contains("Anchor,") && t.contains(&format!("huddle pick \"{}\"", w.hid)) && !t.contains("huddle pick \"Crew\""), "{t}");
    let lead_run = start(&w, &w.lead);
    assert!(pick(&w, &w.lead, "Scout, mila").unwrap().contains("Asked 2 Bots"));
    end(&w, &w.lead, lead_run, Some(0.01));
    assert_eq!(state(&w, aid), "answering");
    assert!(huddle_msgs(&w, &w.noor).is_empty());
    // Answers: the round completes when both have answered, and the lead is asked once.
    bot_answers(&w, &w.scout, "agrees", "Lisbon has the best crowd.");
    assert_eq!(state(&w, aid), "answering");
    bot_answers(&w, &w.mila, "agrees-if", "Lisbon if flights are cheap.");
    assert_eq!(state(&w, aid), "concluding");
    assert_eq!(huddle_msgs(&w, &w.lead).len(), 2);
    let t = last_text(&w, &w.lead);
    assert!(t.contains("Scout: agrees. Lisbon has the best crowd.") && t.contains("Mila: agrees if. Lisbon if flights are cheap.") && t.contains("60 words"), "{t}");
    lead_concludes(&w, "Start in Lisbon. Book flights early.");
    let a = ask_row(&w, aid);
    assert_eq!((a.state.as_str(), a.lead_answer.as_str()), ("ready", "Start in Lisbon. Book flights early."));
    assert!(a.ready_at.is_some());
    // The card.
    let v = ask_json(&w.app, &a);
    assert_eq!(v["answers"].as_array().unwrap().len(), 2);
    assert_eq!((v["canSettle"].clone(), v["askedIds"].as_array().unwrap().len()), (json!(false), 2));
    let s = summary_json(&w.app, &load(&w.app, &w.hid).unwrap());
    assert_eq!((s["open"].as_i64(), s["working"].as_bool(), s["decisions"].as_i64()), (Some(1), Some(false), Some(0)));
    // Use this answer.
    let d = ok(go(&w.app, &w.hid, aid));
    let a = ask_row(&w, aid);
    assert_eq!((a.state.as_str(), a.decision_id), ("decided", d["decisionId"].as_i64()));
    assert_eq!(refused(go(&w.app, &w.hid, aid)).0, StatusCode::CONFLICT);
    let s = summary_json(&w.app, &load(&w.app, &w.hid).unwrap());
    assert_eq!((s["open"].as_i64(), s["decisions"].as_i64()), (Some(0), Some(1)));
    // Huddle runs are quiet.
    assert!(F.hold_replies(&w.app, &huddle_msgs(&w, &w.scout)[0]));
}

#[tokio::test]
async fn the_working_flag_follows_the_ask() {
    let w = world().await;
    let working = |w: &W| summary_json(&w.app, &load(&w.app, &w.hid).unwrap())["working"].as_bool().unwrap();
    assert!(!working(&w));
    ask_id(&w, "Quick?", Some(json!(["Scout"])));
    assert!(working(&w));
}

// The caps ----------------------------------------------------------------------------------------------

#[tokio::test]
async fn only_the_lead_in_its_picking_run_can_pick_and_only_it_can_conclude() {
    let w = world().await;
    let aid = ask_id(&w, "Which city first?", None);
    // A Bot that is not working on the Huddle.
    assert_eq!(refused(pick(&w, &w.scout, "Mila")).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(pick(&w, &w.lead, "Mila")).0, StatusCode::FORBIDDEN, "the lead is not running yet");
    // A Bot busy with an owner message.
    let um = w.app.db.add_message(&w.scout.id, "user", "Hi", None, false, Some("running"));
    w.app.fake_run(&w.scout.id, um.id, "user", false);
    assert_eq!(refused(pick(&w, &w.scout, "Mila")).0, StatusCode::FORBIDDEN);
    w.app.end_fake_run(&w.scout.id);
    // Only the lead was asked to pick. After the pick, the Bots answer: they cannot pick or conclude.
    let lead_run = start(&w, &w.lead);
    assert!(refused(pick(&w, &w.lead, "Anchor")).1.contains("other than yourself"));
    assert!(refused(pick(&w, &w.lead, "Zed")).1.contains("not in this Huddle"));
    assert!(refused(pick(&w, &w.lead, "")).1.contains("at least one"));
    assert_eq!(refused(conclude(&w, &w.lead, "Go.")).0, StatusCode::FORBIDDEN, "not the writing step");
    ok(pick(&w, &w.lead, "Scout,Mila"));
    assert_eq!(refused(pick(&w, &w.lead, "Noor")).0, StatusCode::CONFLICT, "one pick only");
    end(&w, &w.lead, lead_run, None);
    let scout_run = start(&w, &w.scout);
    assert_eq!(refused(pick(&w, &w.scout, "Noor")).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(conclude(&w, &w.scout, "I decide.")).0, StatusCode::FORBIDDEN);
    // A Bot that was not asked cannot answer.
    let noor_msg = w.app.db.add_message(&w.noor.id, "user", "Hi", None, false, Some("running"));
    w.app.fake_run(&w.noor.id, noor_msg.id, "user", false);
    assert_eq!(refused(answer(&w, &w.noor, "agrees", "Me too.")).0, StatusCode::FORBIDDEN);
    w.app.end_fake_run(&w.noor.id);
    end(&w, &w.scout, scout_run, None);
    assert_eq!(state(&w, aid), "answering");
}

#[tokio::test]
async fn a_name_that_is_not_the_huddle_you_work_on_is_refused() {
    let w = world().await;
    ask_id(&w, "Quick?", Some(json!(["Scout"])));
    start(&w, &w.scout);
    let e = refused(bot_answer(&w.app, &json!({ "from": w.scout.id, "huddle": "Other", "position": "agrees", "line": "Yes." })));
    assert_eq!(e.0, StatusCode::FORBIDDEN);
    // The id works as well as the name.
    ok(bot_answer(&w.app, &json!({ "from": w.scout.id, "huddle": w.hid, "position": "agrees", "line": "Yes." })));
}

#[tokio::test]
async fn a_line_of_26_words_or_251_characters_is_refused_and_the_bot_can_retry() {
    let w = world().await;
    let aid = ask_id(&w, "Quick?", Some(json!(["Scout"])));
    start(&w, &w.scout);
    let long = vec!["word"; 26].join(" ");
    let e = refused(answer(&w, &w.scout, "agrees", &long));
    assert_eq!((e.0, e.1.as_str()), (StatusCode::BAD_REQUEST, "Too long: 26 words. 25 at most."));
    // Zero-width characters do not hide words.
    let sneaky = vec!["word"; 26].join("\u{200B}");
    assert!(refused(answer(&w, &w.scout, "agrees", &sneaky)).1.starts_with("Too long: 26 words"));
    let wide = vec!["abcdefghij"; 25].join(" ");
    assert!(refused(answer(&w, &w.scout, "agrees", &wide)).1.starts_with("Too long: 274 characters. 250 at most"));
    assert!(refused(answer(&w, &w.scout, "maybe", "Fine.")).1.contains("--position"));
    assert!(refused(answer(&w, &w.scout, "agrees", "  ")).1.contains("--line"));
    assert_eq!(state(&w, aid), "answering", "nothing was recorded");
    ok(answer(&w, &w.scout, "agrees", &vec!["word"; 25].join(" ")));
    assert_eq!(state(&w, aid), "concluding");
}

#[tokio::test]
async fn the_leads_answer_is_sixty_words_at_most() {
    let w = world().await;
    let aid = ask_id(&w, "Quick?", Some(json!(["Scout"])));
    bot_answers(&w, &w.scout, "agrees", "Yes.");
    start(&w, &w.lead);
    let e = refused(conclude(&w, &w.lead, &vec!["word"; 61].join(" ")));
    assert_eq!((e.0, e.1.as_str()), (StatusCode::BAD_REQUEST, "Too long: 61 words. 60 at most."));
    assert!(refused(conclude(&w, &w.lead, " ")).1.contains("--answer"));
    ok(conclude(&w, &w.lead, &vec!["word"; 60].join(" ")));
    assert_eq!(state(&w, aid), "ready");
    assert_eq!(refused(conclude(&w, &w.lead, "Again.")).0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_second_answer_in_a_round_is_refused() {
    let w = world().await;
    let aid = ask_id(&w, "Quick?", Some(json!(["Scout", "Mila"])));
    start(&w, &w.scout);
    ok(answer(&w, &w.scout, "agrees", "Yes."));
    let e = refused(answer(&w, &w.scout, "disagrees", "No, wait."));
    assert_eq!(e.0, StatusCode::CONFLICT);
    let latest = w.app.db.with(|c| latest_answers(c, aid));
    assert_eq!((latest.len(), latest[0].position.as_str()), (1, "agrees"));
}

#[tokio::test]
async fn one_open_ask_at_a_time_and_a_ready_card_is_closed_by_the_next_question() {
    let w = world().await;
    let a1 = ask_id(&w, "First?", Some(json!(["Scout"])));
    let e = refused(ask(&w, "Second?", Some(json!(["Scout"]))));
    assert_eq!((e.0, e.1.as_str()), (StatusCode::CONFLICT, "Wait for the answer, or the lead is still working."));
    bot_answers(&w, &w.scout, "agrees", "Yes.");
    assert_eq!(refused(ask(&w, "Second?", Some(json!(["Scout"])))).0, StatusCode::CONFLICT, "the lead is still writing");
    lead_concludes(&w, "Do the first.");
    let a2 = ask_id(&w, "Second?", Some(json!(["Scout"])));
    assert_eq!(state(&w, a1), "closed");
    assert_eq!(state(&w, a2), "answering");
    // Text limits.
    w.app.db.with(|c| c.execute("UPDATE huddle_asks SET state = 'decided'", []).ok());
    assert!(refused(ask(&w, "", None)).1.contains("Write your question"));
    assert!(refused(ask(&w, &"x".repeat(2001), None)).1.contains("2000"));
    ok(ask(&w, &"x".repeat(500), Some(json!(["Scout"]))));
}

// Settling ----------------------------------------------------------------------------------------------

#[tokio::test]
async fn there_is_one_settle_round_and_the_disagreeing_bots_read_the_others() {
    let w = world().await;
    let aid = ready_ask(&w, "disagrees");
    let v = ask_json(&w.app, &ask_row(&w, aid));
    assert_eq!(v["canSettle"], json!(true));
    ok(settle(&w.app, &w.hid, aid));
    let a = ask_row(&w, aid);
    assert_eq!((a.state.as_str(), a.round), ("settling", 1));
    // Only Mila (who disagreed) is asked, and she reads Scout's position and line.
    assert_eq!(huddle_msgs(&w, &w.scout).len(), 1);
    assert_eq!(huddle_msgs(&w, &w.mila).len(), 2);
    let t = last_text(&w, &w.mila);
    assert!(t.contains("Scout: agrees. Friday works for me.") && t.contains("Mila: disagrees. Only if the venue is booked."), "{t}");
    assert_eq!(refused(settle(&w.app, &w.hid, aid)).0, StatusCode::CONFLICT, "not while settling");
    // Mila answers again (a new round, so one more answer is allowed), then the lead concludes again.
    let mid = start(&w, &w.mila);
    ok(answer(&w, &w.mila, "agrees-if", "Fine if Noor books it."));
    assert_eq!(refused(answer(&w, &w.mila, "agrees", "Again.")).0, StatusCode::CONFLICT);
    end(&w, &w.mila, mid, None);
    assert_eq!(state(&w, aid), "concluding");
    let t = last_text(&w, &w.lead);
    assert!(t.contains("Mila: agrees if. Fine if Noor books it."), "{t}");
    lead_concludes(&w, "Launch on Friday. Noor books the venue.");
    let a = ask_row(&w, aid);
    assert_eq!((a.state.as_str(), a.round, a.lead_answer.as_str()), ("ready", 1, "Launch on Friday. Noor books the venue."));
    let v = ask_json(&w.app, &a);
    assert_eq!(v["canSettle"], json!(false));
    let mila = v["answers"].as_array().unwrap().iter().find(|x| x["name"] == "Mila").unwrap();
    assert_eq!((mila["position"].as_str(), mila["round"].as_i64()), (Some("agrees_if"), Some(1)));
    // One round only.
    let e = refused(settle(&w.app, &w.hid, aid));
    assert_eq!(e.0, StatusCode::CONFLICT);
    // Still decidable.
    ok(go(&w.app, &w.hid, aid));
}

#[tokio::test]
async fn nobody_disagrees_means_nothing_to_settle() {
    let w = world().await;
    let aid = ready_ask(&w, "agrees");
    let e = refused(settle(&w.app, &w.hid, aid));
    assert_eq!((e.0, e.1.as_str()), (StatusCode::BAD_REQUEST, "Nobody disagrees."));
    assert_eq!(state(&w, aid), "ready");
}

// Runs that end without their command --------------------------------------------------------------------

#[tokio::test]
async fn a_run_that_ends_without_answering_is_no_answer_and_the_round_still_completes() {
    let w = world().await;
    let aid = ask_id(&w, "Quick?", Some(json!(["Scout", "Mila"])));
    // Scout's run fails (an error, a stop, a limit: all the same).
    let mid = start(&w, &w.scout);
    w.app.end_fake_run(&w.scout.id);
    F.on_run_finished(&w.app, &w.scout.id, &RunSummary { message_id: mid, role: "huddle".into(), error: Some("Hit the 5 minute limit".into()), ..Default::default() });
    assert_eq!(state(&w, aid), "answering");
    bot_answers(&w, &w.mila, "agrees", "Yes.");
    assert_eq!(state(&w, aid), "concluding");
    let a = ask_row(&w, aid);
    let v = ask_json(&w.app, &a);
    let scout = v["answers"].as_array().unwrap().iter().find(|x| x["name"] == "Scout").unwrap().clone();
    assert_eq!((scout["position"].as_str(), scout["line"].as_str()), (Some("none"), Some("")));
    assert!(last_text(&w, &w.lead).contains("Scout: no answer."));
    // A "none" never counts as a disagreement.
    lead_concludes(&w, "Go.");
    assert_eq!(ask_json(&w.app, &ask_row(&w, aid))["canSettle"], json!(false));
}

#[tokio::test]
async fn a_lead_that_ends_without_concluding_or_picking_leaves_nothing_hanging() {
    let w = world().await;
    // Writing step.
    let a1 = ask_id(&w, "Quick?", Some(json!(["Scout"])));
    bot_answers(&w, &w.scout, "agrees", "Yes.");
    let mid = start(&w, &w.lead);
    end(&w, &w.lead, mid, None);
    let a = ask_row(&w, a1);
    assert_eq!((a.state.as_str(), a.lead_answer.as_str()), ("ready", "The lead did not answer. Ask again."));
    // The owner cannot decide on that.
    assert_eq!(refused(go(&w.app, &w.hid, a1)).0, StatusCode::BAD_REQUEST);
    assert_eq!(refused(sprint(&w.app, &w.hid, a1, &json!({}))).0, StatusCode::BAD_REQUEST);
    // Picking step.
    let a2 = ask_id(&w, "Which?", None);
    let mid = start(&w, &w.lead);
    end(&w, &w.lead, mid, None);
    assert_eq!(state(&w, a2), "ready");
    assert!(ask_row(&w, a2).lead_answer.contains("did not pick"));
    // And the owner can ask again.
    ask_id(&w, "Again?", Some(json!(["Scout"])));
}

#[tokio::test]
async fn a_stuck_ask_is_closed_after_ten_minutes_with_what_exists() {
    let w = world().await;
    // Answering: Scout answered, Mila never did.
    let a1 = ask_id(&w, "Quick?", Some(json!(["Scout", "Mila"])));
    bot_answers(&w, &w.scout, "agrees", "Yes.");
    assert_eq!(close_stuck(&w.app, now()), 0, "not stuck yet");
    w.app.db.with(|c| c.execute("UPDATE huddle_asks SET phase_at = ? WHERE id = ?", params![now() - 11 * 60 * 1000, a1]).ok());
    assert_eq!(close_stuck(&w.app, now()), 1);
    let a = ask_row(&w, a1);
    assert_eq!((a.state.as_str(), a.lead_answer.as_str()), ("ready", "The lead did not answer. Ask again."));
    let answers = w.app.db.with(|c| latest_answers(c, a1));
    assert_eq!(answers.iter().map(|x| (x.bot_id.clone(), x.position.clone())).collect::<Vec<_>>(), vec![(w.scout.id.clone(), "agrees".to_string()), (w.mila.id.clone(), "none".to_string())]);
    // The late run of Mila is vetoed and cannot answer.
    let late = huddle_msgs(&w, &w.mila).pop().unwrap();
    assert!(F.veto_run(&w.app, &late));
    assert_eq!(w.app.db.message(late.id).unwrap().status.as_deref(), Some("done"));
    // Picking.
    let a2 = ask_id(&w, "Which?", None);
    w.app.db.with(|c| c.execute("UPDATE huddle_asks SET phase_at = ? WHERE id = ?", params![now() - 11 * 60 * 1000, a2]).ok());
    close_stuck(&w.app, now());
    assert_eq!(state(&w, a2), "ready");
    // Settling keeps the earlier answer.
    let a3 = ready_ask(&w, "disagrees");
    ok(settle(&w.app, &w.hid, a3));
    w.app.db.with(|c| c.execute("UPDATE huddle_asks SET phase_at = ? WHERE id = ?", params![now() - 11 * 60 * 1000, a3]).ok());
    close_stuck(&w.app, now());
    let a = ask_row(&w, a3);
    assert_eq!(a.state, "ready");
    assert!(a.lead_answer.starts_with("Launch on Friday"));
}

#[tokio::test]
async fn a_live_run_is_not_vetoed() {
    let w = world().await;
    ask_id(&w, "Quick?", Some(json!(["Scout"])));
    let m = huddle_msgs(&w, &w.scout).pop().unwrap();
    assert!(!F.veto_run(&w.app, &m));
    let user = w.app.db.add_message(&w.scout.id, "user", "Hi", None, false, Some("queued"));
    assert!(!F.veto_run(&w.app, &user));
}

// Sprint, decisions, money -------------------------------------------------------------------------------

#[tokio::test]
async fn make_it_a_sprint_opens_a_project_with_the_right_members_and_goal() {
    let w = world().await;
    let aid = ready_ask(&w, "agrees-if");
    let before = rooms_of(&w).len();
    let out = ok(sprint(&w.app, &w.hid, aid, &json!({})));
    let rooms = rooms_of(&w);
    assert_eq!(rooms.len(), before + 1);
    let (name, goal, lead, budget) = rooms.last().unwrap().clone();
    let answer = "Launch on Friday once the venue is booked. Mila owns the booking.";
    assert!(name.chars().count() <= 60 && name.starts_with("Launch on Friday once the venue is booked."), "{name}");
    assert_eq!((goal.as_str(), lead.as_str(), budget), (answer, w.lead.id.as_str(), 0.0));
    let sprint_id = out["sprintId"].as_str().unwrap();
    let mut members: Vec<String> = w.app.db.with(|c| {
        let mut s = c.prepare("SELECT bot_id FROM room_members WHERE room_id = ?").unwrap();
        s.query_map([sprint_id], |r| r.get(0)).unwrap().flatten().collect()
    });
    members.sort();
    let mut want = vec![w.lead.id.clone(), w.scout.id.clone(), w.mila.id.clone()];
    want.sort();
    assert_eq!(members, want, "the lead and the asked Bots, not Noor");
    let a = ask_row(&w, aid);
    assert_eq!((a.state.as_str(), a.sprint_id.as_deref()), ("sprint", Some(sprint_id)));
    assert!(a.decision_id.is_some());
    assert_eq!(w.app.db.with(|c| c.query_row::<i64, _, _>("SELECT COUNT(*) FROM huddle_decisions", [], |r| r.get(0)).unwrap()), 1);
    // The lead got the kickoff note of the new project.
    assert!(w.app.db.messages(&w.lead.id, 1000).iter().any(|m| m.role == "room"));
    // Not twice.
    assert_eq!(refused(sprint(&w.app, &w.hid, aid, &json!({}))).0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_long_answer_is_clipped_for_the_sprint_name_and_goal_and_the_budget_is_checked() {
    let w = world().await;
    let aid = ask_id(&w, "Quick?", Some(json!(["Scout"])));
    bot_answers(&w, &w.scout, "agrees", "Yes.");
    let long = vec!["wordy"; 55].join(" ");
    lead_concludes(&w, &long);
    assert!(refused(sprint(&w.app, &w.hid, aid, &json!({ "budget": 0.001 }))).1.contains("budget"));
    assert_eq!(state(&w, aid), "ready", "a refused Sprint changes nothing");
    ok(sprint(&w.app, &w.hid, aid, &json!({ "budget": 12 })));
    let (name, goal, _, budget) = rooms_of(&w).pop().unwrap();
    assert!(name.chars().count() <= 60 && goal.chars().count() <= 200, "{} {}", name.len(), goal.len());
    assert_eq!(budget, 12.0);
}

#[tokio::test]
async fn two_sprints_from_the_same_answer_get_two_names() {
    let w = world().await;
    let a1 = ask_id(&w, "One?", Some(json!(["Scout"])));
    bot_answers(&w, &w.scout, "agrees", "Yes.");
    lead_concludes(&w, "Same answer.");
    ok(sprint(&w.app, &w.hid, a1, &json!({})));
    let a2 = ask_id(&w, "Two?", Some(json!(["Scout"])));
    bot_answers(&w, &w.scout, "agrees", "Yes.");
    lead_concludes(&w, "Same answer.");
    ok(sprint(&w.app, &w.hid, a2, &json!({})));
    let names: Vec<String> = rooms_of(&w).into_iter().map(|r| r.0).collect();
    assert_eq!(names, vec!["Same answer.".to_string(), "Same answer. 2".to_string()]);
}

#[tokio::test]
async fn decisions_appear_in_the_next_message_the_last_eight_clipped_to_25_words() {
    let w = world().await;
    let aid = ready_ask(&w, "agrees");
    ok(go(&w.app, &w.hid, aid));
    // Ten more decisions, one of them very long.
    w.app.db.with(|c| {
        for i in 1..=9 {
            c.execute("INSERT INTO huddle_decisions (huddle_id, ask_id, text, created_at) VALUES (?, ?, ?, ?)", params![w.hid, aid, format!("Decision number {i}."), now() + i]).unwrap();
        }
        let long = (1..=40).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
        c.execute("INSERT INTO huddle_decisions (huddle_id, ask_id, text, created_at) VALUES (?, ?, ?, ?)", params![w.hid, aid, long, now() + 99]).unwrap();
    });
    ask_id(&w, "What next?", Some(json!(["Noor"])));
    let t = last_text(&w, &w.noor);
    assert!(t.contains("Decisions so far:"), "{t}");
    let lines: Vec<&str> = t.lines().filter(|l| l.starts_with("- ")).collect();
    assert_eq!(lines.len(), 8, "{t}");
    assert!(!t.contains("Launch on Friday once"), "the oldest decisions fall off");
    assert!(t.contains("Decision number 9.") && !t.contains("Decision number 1."), "{t}");
    let last = lines.last().unwrap();
    assert!(last.ends_with("w25...") && !last.contains("w26"), "{last}");
    // Nothing else from history is sent: not the earlier question or answers.
    assert!(!t.contains("Should we launch"));
    // A Huddle without decisions has no such block.
    let w2 = world().await;
    ask_id(&w2, "First ever?", Some(json!(["Noor"])));
    assert!(!last_text(&w2, &w2.noor).contains("Decisions so far"));
}

#[tokio::test]
async fn every_huddle_run_adds_its_cost_to_the_ask_and_the_huddle() {
    let w = world().await;
    let aid = ask_id(&w, "Quick?", Some(json!(["Scout"])));
    let m = start(&w, &w.scout);
    ok(answer(&w, &w.scout, "agrees", "Yes."));
    end(&w, &w.scout, m, Some(0.02));
    let m = start(&w, &w.lead);
    ok(conclude(&w, &w.lead, "Do it."));
    end(&w, &w.lead, m, Some(0.03));
    let a = ask_row(&w, aid);
    assert!((a.cost - 0.05).abs() < 1e-9, "{}", a.cost);
    let h = load(&w.app, &w.hid).unwrap();
    assert!((h.spent - 0.05).abs() < 1e-9);
    let v = detail_json(&w.app, &h);
    assert!((v["asks"][0]["costUsd"].as_f64().unwrap() - 0.05).abs() < 1e-9);
    // A run that is not a Huddle run adds nothing.
    F.on_run_finished(&w.app, &w.scout.id, &RunSummary { message_id: 99999, role: "user".into(), cost_usd: Some(5.0), ..Default::default() });
    assert!((load(&w.app, &w.hid).unwrap().spent - 0.05).abs() < 1e-9);
}

// The owner's API -------------------------------------------------------------------------------------

#[tokio::test]
async fn the_owner_creates_lists_and_archives_huddles() {
    let w = world().await;
    let make = |body: Value| create_api(State(w.app.clone()), Extension(Caller::User), Json(body));
    assert!(refused(make(json!({ "name": "", "lead": w.lead.id, "members": [w.zed.id] })).await.map(|j| j.0)).1.contains("name"));
    assert!(refused(make(json!({ "name": "x".repeat(61), "lead": w.lead.id, "members": [w.zed.id] })).await.map(|j| j.0)).1.contains("name"));
    assert!(refused(make(json!({ "name": "Solo", "lead": w.lead.id, "members": [w.lead.id] })).await.map(|j| j.0)).1.contains("at least one other"));
    assert!(refused(make(json!({ "name": "NoLead", "members": [w.zed.id, w.lead.id] })).await.map(|j| j.0)).1.contains("lead"));
    assert!(refused(make(json!({ "name": "Ghost", "lead": w.lead.id, "members": ["Nobody"] })).await.map(|j| j.0)).1.contains("No Bot"));
    // The lead is always a member, even when the list leaves it out.
    let made = make(json!({ "name": "Two", "lead": "Anchor", "members": ["Zed"] })).await.unwrap().0;
    assert_eq!((made["leadName"].as_str(), made["members"].as_array().unwrap().len()), (Some("Anchor"), 2));
    let list = list_api(State(w.app.clone()), Extension(Caller::User), axum::extract::Query(Default::default())).await.unwrap().0;
    assert_eq!(list.as_array().unwrap().len(), 2);
    let two = list.as_array().unwrap().iter().find(|h| h["name"] == "Two").unwrap();
    assert_eq!((two["status"].as_str(), two["open"].as_i64(), two["working"].as_bool(), two["decisions"].as_i64()), (Some("active"), Some(0), Some(false), Some(0)));
    // Rename, change members, archive.
    let id = made["id"].as_str().unwrap().to_string();
    let patched = patch_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), Json(json!({ "name": "Duo", "members": ["Anchor", "Zed", "Noor"] }))).await.unwrap().0;
    assert_eq!((patched["name"].as_str(), patched["members"].as_array().unwrap().len()), (Some("Duo"), 3));
    let e = refused(patch_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), Json(json!({ "members": ["Zed", "Noor"] }))).await.map(|j| j.0));
    assert!(e.1.contains("lead cannot be removed"), "{}", e.1);
    let _ = patch_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), Json(json!({ "status": "archived" }))).await.unwrap();
    let list = list_api(State(w.app.clone()), Extension(Caller::User), axum::extract::Query(Default::default())).await.unwrap().0;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(refused(ask_in(&w.app, &id, &json!({ "text": "Hi" }))).0, StatusCode::CONFLICT);
    assert_eq!(refused(get_api(State(w.app.clone()), Extension(Caller::User), Path("nope".into())).await.map(|j| j.0)).0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_owner_routes_are_for_the_owner_only() {
    let w = world().await;
    let st = || State(w.app.clone());
    assert_eq!(refused(list_api(st(), Extension(Caller::Bot), axum::extract::Query(Default::default())).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(get_api(st(), Extension(Caller::Bot), Path(w.hid.clone())).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(create_api(st(), Extension(Caller::Bot), Json(json!({}))).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(patch_api(st(), Extension(Caller::Bot), Path(w.hid.clone()), Json(json!({}))).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(ask_api(st(), Extension(Caller::Bot), Path(w.hid.clone()), Json(json!({ "text": "x" }))).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(go_api(st(), Extension(Caller::Bot), Path((w.hid.clone(), 1))).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(settle_api(st(), Extension(Caller::Bot), Path((w.hid.clone(), 1))).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(sprint_api(st(), Extension(Caller::Bot), Path((w.hid.clone(), 1)), Json(json!({}))).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn the_detail_has_the_ask_shape_of_the_contract() {
    let w = world().await;
    let aid = ready_ask(&w, "disagrees");
    let v = get_api(State(w.app.clone()), Extension(Caller::User), Path(w.hid.clone())).await.unwrap().0;
    for k in ["id", "name", "leadId", "leadName", "members", "status", "decisions", "open", "working", "updatedAt", "asks"] {
        assert!(v.get(k).is_some(), "missing {k}");
    }
    let a = &v["asks"][0];
    for k in ["id", "text", "state", "round", "askedIds", "answers", "leadAnswer", "costUsd", "startedAt", "readyAt", "canSettle", "decisionId", "sprintId"] {
        assert!(a.get(k).is_some(), "missing {k}");
    }
    assert_eq!((a["id"].as_i64(), a["state"].as_str(), a["canSettle"].clone(), v["open"].as_i64()), (Some(aid), Some("ready"), json!(true), Some(1)));
    let x = &a["answers"][1];
    assert_eq!((x["botId"].as_str(), x["name"].as_str(), x["position"].as_str(), x["round"].as_i64()), (Some(w.mila.id.as_str()), Some("Mila"), Some("disagrees"), Some(0)));
    ok(go(&w.app, &w.hid, aid));
    let v = get_api(State(w.app.clone()), Extension(Caller::User), Path(w.hid.clone())).await.unwrap().0;
    assert_eq!(v["decisions"][0]["askId"].as_i64(), Some(aid));
    assert!(v["decisions"][0]["text"].as_str().unwrap().starts_with("Launch on Friday"));
}

#[tokio::test]
async fn only_the_last_30_asks_are_shown_oldest_first() {
    let w = world().await;
    w.app.db.with(|c| {
        for i in 1..=35 {
            c.execute("INSERT INTO huddle_asks (huddle_id, text, state, started_at, phase_at) VALUES (?, ?, 'decided', ?, ?)", params![w.hid, format!("Q{i}"), i, i]).unwrap();
        }
    });
    let v = detail_json(&w.app, &load(&w.app, &w.hid).unwrap());
    let asks = v["asks"].as_array().unwrap();
    assert_eq!((asks.len(), asks[0]["text"].as_str(), asks[29]["text"].as_str()), (30, Some("Q6"), Some("Q35")));
}

#[tokio::test]
async fn every_state_change_tells_the_web_app() {
    let w = world().await;
    let mut rx = w.app.tx.subscribe();
    ask_id(&w, "Quick?", Some(json!(["Scout"])));
    let mut got = false;
    while let Ok(m) = rx.try_recv() {
        let v: Value = serde_json::from_str(&m).unwrap();
        if v["type"] == "huddle" && v["huddleId"] == json!(w.hid) {
            got = true;
        }
    }
    assert!(got);
}

// Fixes after review ---------------------------------------------------------------------------------

#[tokio::test]
async fn commands_in_run_prompts_carry_the_id_not_the_name() {
    let w = world().await;
    let _ = patch_api(State(w.app.clone()), Extension(Caller::User), Path(w.hid.clone()), Json(json!({ "name": "Say \"hi\" $(rm -rf /)" }))).await.unwrap();
    ask_id(&w, "Which city?", None);
    let t = last_text(&w, &w.lead);
    let cmd = t.lines().find(|l| l.starts_with("Run: ")).unwrap();
    assert!(cmd.contains(&format!("huddle pick \"{}\"", w.hid)) && !cmd.contains("$("), "{cmd}");
    // The id is accepted by the Bot command.
    let mid = start(&w, &w.lead);
    ok(bot_pick(&w.app, &json!({ "from": w.lead.id, "huddle": w.hid, "bots": "Scout" })));
    end(&w, &w.lead, mid, None);
}

#[tokio::test]
async fn a_second_sprint_or_go_after_the_first_makes_nothing_more() {
    let w = world().await;
    let aid = ready_ask(&w, "agrees");
    ok(sprint(&w.app, &w.hid, aid, &json!({})));
    assert_eq!(refused(sprint(&w.app, &w.hid, aid, &json!({}))).0, StatusCode::CONFLICT);
    assert_eq!(refused(go(&w.app, &w.hid, aid)).0, StatusCode::CONFLICT);
    assert_eq!(rooms_of(&w).len(), 1);
}

#[tokio::test]
async fn a_failed_sprint_gives_the_ask_back_in_owner_words() {
    let w = world().await;
    let aid = ready_ask(&w, "agrees");
    let (_, msg) = refused(sprint(&w.app, &w.hid, aid, &json!({ "budget": 0.001 })));
    assert!(!msg.to_lowercase().contains("room") && !msg.to_lowercase().contains("project"), "{msg}");
    assert_eq!(state(&w, aid), "ready");
    assert!(rooms_of(&w).is_empty());
    ok(sprint(&w.app, &w.hid, aid, &json!({})));
    assert_eq!(rooms_of(&w).len(), 1);
}

#[test]
fn sprint_errors_never_say_room_or_project() {
    for (from, want) in [
        ("A room needs a name.", "A Sprint needs a name."),
        ("The lead must be one of the room's Bots.", "The lead must be one of the Sprint's Bots."),
        ("There is already a room named X.", "There is already a Sprint named X."),
        ("The room has used $1.", "The Sprint could not be started. Try again."),
    ] {
        assert_eq!(sprint_words(bad(from)).1, want);
    }
}

#[tokio::test]
async fn two_asks_at_once_open_only_one() {
    let w = world().await;
    ok(ask(&w, "First?", Some(json!(["Scout"]))));
    assert_eq!(refused(ask(&w, "Second?", Some(json!(["Scout"])))).1, BUSY);
    let n: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM huddle_asks", [], |r| r.get(0)).unwrap());
    assert_eq!(n, 1);
}

#[tokio::test]
async fn a_deleted_bot_answers_none_at_once() {
    let w = world().await;
    let body = json!({ "name": "Pair", "lead": w.lead.id, "members": [w.lead.id, w.zed.id] });
    let made = create_api(State(w.app.clone()), Extension(Caller::User), Json(body)).await.unwrap().0;
    let id = made["id"].as_str().unwrap();
    w.app.db.with(|c| c.execute("DELETE FROM bots WHERE id = ?", [&w.zed.id]).ok());
    let aid = ok(ask_in(&w.app, id, &json!({ "text": "Still there?" })))["askId"].as_i64().unwrap();
    // No wait for the sweeper: the missing Bot is "No answer" and the lead is asked to conclude.
    assert_eq!(state(&w, aid), "concluding");
    assert_eq!(w.app.db.with(|c| latest_answers(c, aid)).iter().map(|a| a.position.clone()).collect::<Vec<_>>(), vec!["none"]);
}

#[tokio::test]
async fn archiving_closes_open_asks_and_refuses_decisions() {
    let w = world().await;
    let open = ask_id(&w, "Another one?", Some(json!(["Scout"])));
    let mid = start(&w, &w.scout);
    let _ = patch_api(State(w.app.clone()), Extension(Caller::User), Path(w.hid.clone()), Json(json!({ "status": "archived" }))).await.unwrap();
    assert_eq!(state(&w, open), "ready");
    assert!(ask_row(&w, open).lead_answer.contains("did not answer"));
    // The late run does not start and leaves nothing stuck; a late answer is refused.
    assert!(refused(answer(&w, &w.scout, "agrees", "Late.")).0.is_client_error());
    end(&w, &w.scout, mid, None);
    assert_eq!(refused(ask(&w, "Hi", None)).0, StatusCode::CONFLICT);
    assert!(refused(go(&w.app, &w.hid, open)).1.contains("archived"));
    assert!(refused(settle(&w.app, &w.hid, open)).1.contains("archived"));
    assert!(refused(sprint(&w.app, &w.hid, open, &json!({}))).1.contains("archived"));
}

#[tokio::test]
async fn a_vetoed_run_of_an_archived_huddle_leaves_no_stuck_ask() {
    let w = world().await;
    let aid = ask_id(&w, "Q?", Some(json!(["Scout"])));
    let m = huddle_msgs(&w, &w.scout).pop().unwrap();
    w.app.db.with(|c| c.execute("UPDATE huddles SET status = 'archived'", []).ok());
    assert!(F.veto_run(&w.app, &m));
    assert_eq!(state(&w, aid), "ready");
}

#[tokio::test]
async fn an_incomplete_ask_says_so() {
    let w = world().await;
    let aid = ask_id(&w, "Q?", None);
    assert_eq!(ask_json(&w.app, &ask_row(&w, aid))["incomplete"], false);
    let mid = start(&w, &w.lead);
    end(&w, &w.lead, mid, None); // the lead never picked
    let j = ask_json(&w.app, &ask_row(&w, aid));
    assert_eq!(j["incomplete"], true);
    let done = ready_ask(&w, "agrees");
    assert_eq!(ask_json(&w.app, &ask_row(&w, done))["incomplete"], false);
}

#[tokio::test]
async fn an_archived_huddle_is_listed_brought_back_and_deleted_for_good() {
    let w = world().await;
    let st = || State(w.app.clone());
    let q = |v: &str| axum::extract::Query(std::collections::HashMap::from([("archived".to_string(), v.to_string())]));
    let n = |v: Value| v.as_array().unwrap().len();
    assert_eq!((n(list_api(st(), Extension(Caller::User), q("1")).await.unwrap().0), n(list_api(st(), Extension(Caller::User), q("0")).await.unwrap().0)), (0, 1));
    let _ = patch_api(st(), Extension(Caller::User), Path(w.hid.clone()), Json(json!({ "status": "archived" }))).await.unwrap();
    assert_eq!((n(list_api(st(), Extension(Caller::User), q("1")).await.unwrap().0), n(list_api(st(), Extension(Caller::User), q("0")).await.unwrap().0)), (1, 0));
    let _ = patch_api(st(), Extension(Caller::User), Path(w.hid.clone()), Json(json!({ "status": "active" }))).await.unwrap();
    assert_eq!(n(list_api(st(), Extension(Caller::User), q("0")).await.unwrap().0), 1);
    // A Bot cannot delete a Huddle; the owner can, and every row of it goes.
    assert_eq!(refused(delete_api(st(), Extension(Caller::Bot), Path(w.hid.clone())).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
    let _ = delete_api(st(), Extension(Caller::User), Path(w.hid.clone())).await.unwrap();
    assert_eq!(refused(get_api(st(), Extension(Caller::User), Path(w.hid.clone())).await.map(|j| j.0)).0, StatusCode::NOT_FOUND);
    assert_eq!(refused(delete_api(st(), Extension(Caller::User), Path(w.hid.clone())).await.map(|j| j.0)).0, StatusCode::NOT_FOUND);
    let left: i64 = w.app.db.with(|c| c.query_row("SELECT (SELECT COUNT(*) FROM huddle_members WHERE huddle_id = ?1) + (SELECT COUNT(*) FROM huddle_asks WHERE huddle_id = ?1)", [&w.hid], |r| r.get(0)).unwrap());
    assert_eq!(left, 0);
}

#[tokio::test]
async fn deleting_a_bot_hands_its_huddle_to_another_member_or_archives_it() {
    let w = world().await;
    let members = w.app.db.with(|c| member_ids(c, &w.hid));
    assert!(members.contains(&w.lead.id) && members.len() >= 2);
    crate::erase_bot_traces(&w.app, &w.lead.id);
    let h = w.app.db.with(|c| get_huddle(c, &w.hid)).unwrap();
    assert_ne!(h.lead, w.lead.id, "the lead moves to a Bot that is still there");
    assert!(!w.app.db.with(|c| member_ids(c, &w.hid)).contains(&w.lead.id));
    assert_eq!(h.status, "active");
}
