//! Tests for jobs, step A2 (spec 0.16 part 5). A child of `rooms::jobs`.

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::path::PathBuf;

fn test_app() -> (Arc<App>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("jobs-test-{}-{}", std::process::id(), crate::short_id()));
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
    (app, dir)
}

struct W {
    app: Arc<App>,
    dir: PathBuf,
    lead: Bot,
    mila: Bot,
    noor: Bot,
    room: Room,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Anchor leads; Mila owns #1 Venue, Noor owns #2 Slides. Budget $3.
fn world() -> W {
    let (app, dir) = test_app();
    let mk = |n: &str, primary: bool| app.db.create_bot(n, "#fff", "visor", "none", None, primary);
    let (lead, mila, noor) = (mk("Anchor", true), mk("Mila", false), mk("Noor", false));
    let f = Fields { name: "Workshop launch".into(), goal: "Run the workshop".into(), members: vec![lead.id.clone(), mila.id.clone(), noor.id.clone()], lead: lead.id.clone(), budget: 3.0 };
    let room = create_room(&app, f, &[("Venue".into(), mila.id.clone()), ("Slides".into(), noor.id.clone())]);
    W { app, dir, lead, mila, noor, room }
}

fn ok<T>(r: Result<T, ApiError>) -> T {
    match r {
        Ok(x) => x,
        Err(e) => panic!("refused ({}): {}", e.0, e.1),
    }
}
fn refused<T>(r: Result<T, ApiError>) -> (StatusCode, String) {
    match r {
        Ok(_) => panic!("expected a refusal"),
        Err(e) => (e.0, e.1),
    }
}

fn job(w: &W, n: i64) -> Stored {
    let id = w.app.db.with(|c| piece_at(c, &w.room.id, n)).unwrap().id;
    w.app.db.with(|c| stored(c, id)).unwrap()
}
fn status(w: &W, n: i64) -> (&'static str, Option<String>) {
    let (s, r, _) = job_status(&w.app, job(w, n).id).unwrap();
    (s, r)
}
fn note(w: &W, from: &Bot, v: Value) -> Result<String, ApiError> {
    let mut b = json!({ "from": from.id, "room": w.room.id });
    for (k, x) in v.as_object().unwrap() {
        b[k] = x.clone();
    }
    bot_note(&w.app, &b)
}
fn last_note(w: &W) -> Note {
    w.app.db.with(|c| c.query_row(&format!("SELECT {NOTE_COLS} FROM room_notes WHERE room_id = ? ORDER BY id DESC LIMIT 1"), [&w.room.id], note_row).unwrap())
}
fn events(w: &W) -> Vec<String> {
    w.app.db.with(|c| {
        let mut s = c.prepare("SELECT text FROM room_events WHERE room_id = ? ORDER BY id").unwrap();
        s.query_map([&w.room.id], |r| r.get(0)).unwrap().flatten().collect()
    })
}
/// The lead asks Mila about #1: the message that would start Mila's run on job #1.
fn ask_about(w: &W, n: i64, to: &Bot) -> i64 {
    ok(note(w, &w.lead, json!({ "type": "ask", "to": to.name, "text": "Go ahead", "piece": n })));
    last_note(w).message_id.unwrap()
}
/// Mila's run on message `mid` starts (the runner's hooks, without a harness).
fn start(w: &W, bot: &Bot, mid: i64) {
    w.app.fake_run(&bot.id, mid, "room", true);
    let m = w.app.db.message(mid).unwrap();
    F.on_run_started(&w.app, bot, &m);
}
fn finish(w: &W, bot: &Bot, mid: i64, cost: f64, error: Option<&str>) {
    let s = RunSummary { message_id: mid, role: "room".into(), cost_usd: Some(cost), error: error.map(String::from), ..Default::default() };
    super::super::F.on_run_finished(&w.app, &bot.id, &s);
    F.on_run_finished(&w.app, &bot.id, &s);
}

/// A test app's own key. Not its address: a freed app's address is reused by the next test.
fn app_id(app: &App) -> String {
    app.cfg.data_dir.display().to_string()
}

// A fake results module: (app, job) -> [(result id, state)].
static FAKE: Mutex<Vec<(String, i64, String, String)>> = Mutex::new(Vec::new());
fn fake_list(app: &App, job: i64) -> Vec<Value> {
    let me = app_id(app);
    FAKE.lock().unwrap().iter().filter(|(a, j, _, _)| *a == me && *j == job).map(|(_, _, id, st)| json!({ "id": id, "kind": "page", "title": "Invite page", "state": st })).collect()
}
fn fake_review(app: &App, job: i64, id: &str, action: &str, _text: &str) -> Result<(), String> {
    let me = app_id(app);
    let mut f = FAKE.lock().unwrap();
    let r = f.iter_mut().find(|(a, j, i, _)| *a == me && *j == job && i == id).ok_or("No such version.")?;
    r.3 = match action {
        "approve" => "approved".into(),
        "reject" => "rejected".into(),
        _ => "changes".into(),
    };
    Ok(())
}
fn fake_cost(app: &App, job: i64) -> f64 {
    if fake_list(app, job).is_empty() { 0.0 } else { 0.03 }
}
fn add_result(w: &W, job: i64, id: &str, state: &str) {
    register_results(ResultsProvider { list: fake_list, review: fake_review, refresh_cost: fake_cost });
    FAKE.lock().unwrap().push((app_id(&w.app), job, id.into(), state.into()));
    result_changed(&w.app, job);
}

// 1. The status table ------------------------------------------------------------------------------

#[test]
fn the_status_table_row_by_row() {
    use Card::{Open, Parked};
    let none = Card::None;
    let s = |state: &str, reason: Option<&str>, card: Card, room: &str, rr: &str| status_of(state, reason, card, room, rr);
    assert_eq!(s("todo", None, none, "active", ""), ("queued", None, false));
    assert_eq!(s("waiting", None, none, "paused", "budget"), ("queued", None, false));
    assert_eq!(s("working", None, none, "active", ""), ("working", None, false));
    assert_eq!(s("working", None, none, "paused", "budget"), ("stopped", Some("budget".into()), false));
    assert_eq!(s("working", None, none, "paused", ""), ("stopped", Some("owner".into()), false));
    assert_eq!(s("needs_you", None, Open, "active", ""), ("needs_you", None, false));
    assert_eq!(s("needs_you", None, Parked, "paused", "notes"), ("needs_you", None, true));
    assert_eq!(s("needs_you", None, none, "active", ""), ("working", None, false));
    assert_eq!(s("needs_you", None, none, "paused", "notes"), ("stopped", Some("notes".into()), false));
    assert_eq!(s("done", None, none, "paused", "owner"), ("done", None, false));
    // A2's stored states.
    assert_eq!(s("review", None, none, "active", ""), ("review", None, false));
    assert_eq!(s("stopped", Some("error"), none, "active", ""), ("stopped", Some("error".into()), false));
    assert_eq!(s("stopped", Some("owner"), none, "paused", "budget"), ("stopped", Some("owner".into()), false));
}

// 2. Status changes enforced by the server ------------------------------------------------------------

#[tokio::test]
async fn a_tied_run_starts_the_job_plans_then_progresses_and_counts_cost() {
    let w = world();
    assert_eq!(status(&w, 1).0, "queued");
    let mid = ask_about(&w, 1, &w.mila);
    start(&w, &w.mila, mid);
    let j = job(&w, 1);
    assert_eq!((j.state.as_str(), j.started_at.is_some(), j.stepped), ("working", true, false));
    // Planning until the first tool step.
    assert_eq!(a2_fields(&w.app, j.id)["planning"], json!(true));
    assert_eq!(current_job(&w.app, &w.mila.id), Some(j.id));
    F.on_tool(&w.app, &w.mila.id, "Bash");
    assert_eq!(a2_fields(&w.app, j.id)["planning"], json!(false));
    assert!(events(&w).contains(&"Mila started #1: Venue".to_string()), "{:?}", events(&w));
    // A run ends: cost and runs add up, over two runs.
    finish(&w, &w.mila, mid, 0.25, None);
    let mid2 = ask_about(&w, 1, &w.mila);
    start(&w, &w.mila, mid2);
    finish(&w, &w.mila, mid2, 0.17, None);
    let f = a2_fields(&w.app, j.id);
    assert_eq!((f["costUsd"].as_f64(), f["runs"].as_i64()), (Some(0.42), Some(2)));
    // A run that is not tied to a job counts for no job.
    let other = w.app.db.add_message(&w.noor.id, "user", "hi", None, false, Some("queued"));
    start(&w, &w.noor, other.id);
    finish(&w, &w.noor, other.id, 1.0, None);
    assert_eq!(a2_fields(&w.app, job(&w, 2).id)["runs"], Value::Null);
    assert_eq!(status(&w, 2).0, "queued");
}

#[tokio::test]
async fn another_bots_run_does_not_start_a_job_it_does_not_own() {
    let w = world();
    let mid = ask_about(&w, 1, &w.noor);
    start(&w, &w.noor, mid);
    assert_eq!(job(&w, 1).state, "todo");
    // But its cost is the job's: the note named it.
    finish(&w, &w.noor, mid, 0.1, None);
    assert_eq!(job(&w, 1).runs, 1);
}

#[tokio::test]
async fn progress_is_written_at_most_every_ten_seconds() {
    let w = world();
    let mid = ask_about(&w, 1, &w.mila);
    start(&w, &w.mila, mid);
    let id = job(&w, 1).id;
    w.app.db.with(|c| c.execute("UPDATE room_pieces SET progress_at = 5 WHERE id = ?", [id]).unwrap());
    let mut rx = w.app.tx.subscribe();
    progress(&w.app, id);
    let first = job(&w, 1).progress_at.unwrap();
    assert!(first > 5);
    progress(&w.app, id);
    assert_eq!(job(&w, 1).progress_at, Some(first));
    // One job event per move (the first step also ends planning).
    let mut n = 0;
    while let Ok(m) = rx.try_recv() {
        if m.contains("\"type\":\"job\"") {
            n += 1;
        }
    }
    assert_eq!(n, 1);
}

#[tokio::test]
async fn a_failed_run_stops_the_job_with_error_and_the_stop_button_with_owner() {
    let w = world();
    let mid = ask_about(&w, 1, &w.mila);
    start(&w, &w.mila, mid);
    finish(&w, &w.mila, mid, 0.05, Some("The harness crashed"));
    assert_eq!(status(&w, 1), ("stopped", Some("error".into())));
    assert!(job(&w, 1).finished_at.is_some());
    assert!(events(&w).contains(&"A run failed on #1: Venue".to_string()), "{:?}", events(&w));
    // The owner's Stop button in the Bot's chat.
    let mid = ask_about(&w, 2, &w.noor);
    start(&w, &w.noor, mid);
    finish(&w, &w.noor, mid, 0.0, Some("Stopped"));
    assert_eq!(status(&w, 2), ("stopped", Some("owner".into())));
}

#[tokio::test]
async fn a_run_cut_by_the_project_budget_does_not_store_an_error() {
    let w = world();
    let mid = ask_about(&w, 1, &w.mila);
    start(&w, &w.mila, mid);
    finish(&w, &w.mila, mid, 3.5, Some("Stopped: the room reached its budget"));
    assert_eq!(job(&w, 1).state, "working");
    assert_eq!(status(&w, 1), ("stopped", Some("budget".into())));
    assert!(events(&w).contains(&"This sprint stopped at its $3.00 budget".to_string()), "{:?}", events(&w));
}

#[tokio::test]
async fn done_with_a_result_in_review_is_ready_to_review_then_approve_makes_it_done() {
    let w = world();
    let mid = ask_about(&w, 1, &w.mila);
    start(&w, &w.mila, mid);
    let id = job(&w, 1).id;
    add_result(&w, id, "a_1", "review");
    // A result waiting while the Bot works: Ready to review (contract).
    assert_eq!(status(&w, 1).0, "review");
    // The Bot also says done: it stays Ready to review.
    ok(note(&w, &w.mila, json!({ "type": "done", "piece": 1, "result": "invite page" })));
    assert_eq!(status(&w, 1).0, "review");
    assert!(events(&w).contains(&"Mila has #1: Venue ready to review".to_string()), "{:?}", events(&w));
    // The refresh cost is part of the job's cost.
    finish(&w, &w.mila, mid, 0.2, None);
    assert_eq!(a2_fields(&w.app, id)["costUsd"].as_f64(), Some(0.23));
    // Approving the last result in review makes it Done.
    let out = ok(review_job(&w.app, id, &json!({ "resultId": "a_1", "action": "approve" })));
    assert_eq!(out.0["status"], "done");
    assert!(job(&w, 1).finished_at.is_some());
    assert!(events(&w).contains(&"Mila finished #1: Venue".to_string()));
}

#[tokio::test]
async fn request_changes_sends_it_back_to_working_with_one_note() {
    let w = world();
    let id = job(&w, 1).id;
    add_result(&w, id, "a_2", "review");
    ok(note(&w, &w.mila, json!({ "type": "done", "piece": 1 })));
    let before = w.app.db.messages(&w.mila.id, 1000).iter().filter(|m| m.role == "room").count();
    // Changes need words.
    assert_eq!(refused(review_job(&w.app, id, &json!({ "resultId": "a_2", "action": "changes" }))).1, "Say what to change.");
    // An unknown result, the provider's own sentence is not reached.
    assert_eq!(refused(review_job(&w.app, id, &json!({ "resultId": "nope", "action": "approve" }))).0, StatusCode::NOT_FOUND);
    let _ = ok(review_job(&w.app, id, &json!({ "resultId": "a_2", "action": "changes", "text": "Bigger title" })));
    assert_eq!(status(&w, 1).0, "working");
    let msgs: Vec<Message> = w.app.db.messages(&w.mila.id, 1000).into_iter().filter(|m| m.role == "room").collect();
    assert_eq!(msgs.len(), before + 1);
    assert!(msgs.last().unwrap().text.contains("The owner asked for changes to \"Invite page\" (#1): Bigger title"), "{}", msgs.last().unwrap().text);
    // The note names the job, so the next run is the job's.
    assert_eq!(w.app.db.with(|c| job_of_message(c, msgs.last().unwrap().id)), Some(id));
}

#[tokio::test]
async fn stop_and_resume_one_job() {
    let w = world();
    let running = ask_about(&w, 1, &w.mila);
    assert!(w.app.take_queued(&w.mila.id, running));
    let mut rx = w.app.fake_run(&w.mila.id, running, "room", true);
    let m = w.app.db.message(running).unwrap();
    F.on_run_started(&w.app, &w.mila, &m);
    let queued = ask_about(&w, 1, &w.mila);
    let other = ask_about(&w, 2, &w.mila);
    let id = job(&w, 1).id;
    let _ = ok(stop_job(&w.app, id));
    assert_eq!(status(&w, 1), ("stopped", Some("owner".into())));
    // Its live run was told to stop; its queued note waits; another job's note stays queued.
    assert_eq!(*rx.borrow_and_update(), Some("stopped"));
    assert_eq!(w.app.queued_ids(&w.mila.id), [other]);
    assert_eq!(w.app.db.message(queued).unwrap().status.as_deref(), Some("paused"));
    assert!(events(&w).contains(&"You stopped #1: Venue".to_string()));
    // Stopping twice, or a done job, is refused.
    assert_eq!(refused(stop_job(&w.app, id)).1, "This job is already stopped.");
    // The run ends with "Stopped": it stays stopped by the owner, not an error.
    w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'stopped' WHERE id = ?", [id]).unwrap());
    // Resume: working again, the held note goes out, then "Carry on with #1."
    let _ = ok(resume_job(&w.app, id));
    assert_eq!(status(&w, 1).0, "working");
    let q = w.app.queued_ids(&w.mila.id);
    assert_eq!(q[..2], [other, queued]);
    assert_eq!(q.len(), 3);
    assert!(w.app.db.message(q[2]).unwrap().text.contains("Carry on with #1."));
    assert_eq!(refused(resume_job(&w.app, id)).1, "This job is not stopped.");
    // A paused project: resume the sprint first.
    let _ = ok(stop_job(&w.app, id));
    let _ = ok(patch_room(&w.app, &w.room.id, &json!({ "status": "paused" })));
    assert_eq!(refused(resume_job(&w.app, id)).1, "This sprint is paused. Resume the sprint first.");
    assert_eq!(refused(stop_job(&w.app, 999_999)).0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_queued_note_about_a_stopped_job_does_not_run() {
    let w = world();
    let mid = ask_about(&w, 1, &w.mila);
    w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'stopped', stop_reason = 'owner' WHERE position = 1 AND room_id = ?", [&w.room.id]).unwrap());
    let m = w.app.db.message(mid).unwrap();
    assert!(F.veto_run(&w.app, &m));
    assert_eq!(w.app.db.message(mid).unwrap().status.as_deref(), Some("paused"));
}

// 3. The chat with the lead ------------------------------------------------------------------------

fn tell(w: &W, text: &str) -> i64 {
    let room = w.room.id.clone();
    let p = ok(owner_note(&w.app, &room, &w.lead.id, "ask", text));
    mark_typed(&w.app, p.id);
    changed(&w.app, &room);
    p.id
}

#[tokio::test]
async fn the_lead_answers_the_owner_once_in_120_words_at_most() {
    let w = world();
    let asked = tell(&w, "How is it going?");
    // The lead's message tells it how to answer.
    let mid = w.app.db.with(|c| get_note(c, asked)).unwrap().message_id.unwrap();
    assert!(w.app.db.message(mid).unwrap().text.contains(&format!("--to owner --type answer --re {asked}")));
    // 121 words: refused. 120: fine, and nobody is woken.
    let long = vec!["word"; 121].join(" ");
    let (code, msg) = refused(note(&w, &w.lead, json!({ "type": "answer", "to": "owner", "re": asked, "text": long })));
    assert_eq!((code, msg.as_str()), (StatusCode::BAD_REQUEST, "Too long: 121 words. A note is 120 words at most. Put long work in a file and send the path with --file."));
    let out = ok(note(&w, &w.lead, json!({ "type": "answer", "to": "owner", "re": asked, "text": vec!["word"; 120].join(" ") })));
    assert!(out.contains("Nobody was woken"), "{out}");
    // One answer per owner note.
    assert!(refused(note(&w, &w.lead, json!({ "type": "answer", "to": "owner", "re": asked, "text": "Again" }))).1.contains("already has an answer"));
    // Only the lead answers the owner: another Bot is not who the note was for.
    let asked2 = tell(&w, "And the slides?");
    assert!(refused(note(&w, &w.mila, json!({ "type": "answer", "to": "owner", "re": asked2, "text": "Fine" }))).1.contains("An answer needs --re"));
    // A note the server wrote (the kickoff) keeps the 40-word limit.
    let kickoff = w.app.db.with(|c| c.query_row("SELECT id FROM room_notes WHERE room_id = ? ORDER BY id LIMIT 1", [&w.room.id], |r| r.get::<_, i64>(0)).unwrap());
    assert!(refused(note(&w, &w.lead, json!({ "type": "answer", "to": "owner", "re": kickoff, "text": vec!["word"; 41].join(" ") }))).1.contains("40 words at most"));
}

#[tokio::test]
async fn the_chat_lists_you_lead_cards_and_events_oldest_first_and_pages() {
    let w = world();
    let asked = tell(&w, "Status?");
    ok(note(&w, &w.lead, json!({ "type": "answer", "to": "owner", "re": asked, "text": "Venue is booked." })));
    ok(note(&w, &w.mila, json!({ "type": "needs_you", "piece": 1, "text": "Pay the $50 deposit?", "options": "Pay|Wait" })));
    let mid = ask_about(&w, 2, &w.noor);
    start(&w, &w.noor, mid);
    let page = ok(chat_page(&w.app, &w.room.id, None, None)).0;
    let items = page["items"].as_array().unwrap();
    let kinds: Vec<&str> = items.iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds[..2], ["you", "lead"]);
    assert!(kinds.contains(&"card") && kinds.contains(&"event"), "{kinds:?}");
    let ats: Vec<i64> = items.iter().map(|i| i["at"].as_i64().unwrap()).collect();
    assert!(ats.windows(2).all(|p| p[0] <= p[1]));
    assert_eq!(items[1]["replyTo"], json!(format!("n{asked}")));
    let card = items.iter().find(|i| i["kind"] == "card").unwrap();
    assert_eq!((card["card"]["open"].as_bool(), card["jobId"].as_i64()), (Some(true), Some(job(&w, 1).id)));
    // The server's own notes (the kickoff) are not in the chat.
    assert!(!items.iter().any(|i| i["text"].as_str().unwrap_or("").starts_with("Room opened")));
    // Paging: the last two, then what came before them.
    let n = items.len();
    let last2 = ok(chat_page(&w.app, &w.room.id, None, Some(2))).0;
    assert_eq!(last2["items"].as_array().unwrap().len(), 2);
    assert_eq!(last2["more"], json!(true));
    let first = last2["items"][0]["id"].as_str().unwrap().to_string();
    let rest = ok(chat_page(&w.app, &w.room.id, Some(&first), Some(100))).0;
    assert_eq!(rest["items"].as_array().unwrap().len(), n - 2);
    assert_eq!(rest["more"], json!(false));
    assert!(refused(chat_page(&w.app, &w.room.id, Some("n999999"), None)).1.contains("No such chat row"));
    assert_eq!(refused(chat_page(&w.app, "nope", None, None)).0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn unread_counts_answers_and_bot_events_and_seen_clears_it() {
    let w = world();
    let unread = |w: &W| w.app.db.with(|c| unread(c, &w.room.id));
    // Opening a sprint marks it seen.
    ok(mark_seen(&w.app, &w.room.id));
    assert_eq!(unread(&w), 0);
    std::thread::sleep(Duration::from_millis(3));
    let asked = tell(&w, "Status?");
    assert_eq!(unread(&w), 0, "the owner's own note is not unread");
    ok(note(&w, &w.lead, json!({ "type": "answer", "to": "owner", "re": asked, "text": "Booked." })));
    let mid = ask_about(&w, 1, &w.mila);
    start(&w, &w.mila, mid);
    assert_eq!(unread(&w), 2);
    // The owner's own stop is not unread.
    let _ = ok(stop_job(&w.app, job(&w, 1).id));
    assert_eq!(unread(&w), 2);
    assert_eq!(summary_json(&w.app, &w.room)["unread"], json!(2));
    std::thread::sleep(Duration::from_millis(3));
    ok(mark_seen(&w.app, &w.room.id));
    assert_eq!(unread(&w), 0);
}

#[tokio::test]
async fn decisions_and_pause_and_resume_are_events() {
    let w = world();
    ok(note(&w, &w.lead, json!({ "type": "decision", "text": "We use the small room." })));
    let _ = ok(patch_room(&w.app, &w.room.id, &json!({ "status": "paused" })));
    let _ = ok(patch_room(&w.app, &w.room.id, &json!({ "status": "active" })));
    let e = events(&w);
    assert!(e.contains(&"Anchor decided: We use the small room.".to_string()), "{e:?}");
    assert!(e.contains(&"You paused this sprint".to_string()));
    assert!(e.contains(&"The sprint is working again".to_string()));
    // Calling reconcile again writes nothing new.
    let n = e.len();
    reconcile(&w.app, &w.room.id);
    assert_eq!(events(&w).len(), n);
}

// 4. The checklist ---------------------------------------------------------------------------------

fn check(w: &W, from: &Bot, v: Value) -> Result<String, ApiError> {
    let mut b = json!({ "from": from.id, "room": w.room.id, "job": 1 });
    for (k, x) in v.as_object().unwrap() {
        b[k] = x.clone();
    }
    bot_check(&w.app, &b)
}

#[tokio::test]
async fn the_checklist_is_twelve_short_lines_kept_by_the_jobs_owner() {
    let w = world();
    assert_eq!(ok(check(&w, &w.mila, json!({ "action": "add", "text": "Call three venues" }))), "Added to #1's checklist. 0 of 1 done.");
    assert_eq!(refused(check(&w, &w.noor, json!({ "action": "add", "text": "x" }))).1, "Only the job's owner can change its checklist.");
    assert_eq!(refused(check(&w, &w.lead, json!({ "action": "add", "text": "x" }))).0, StatusCode::FORBIDDEN);
    assert_eq!(refused(check(&w, &w.mila, json!({ "action": "add", "text": "x".repeat(81) }))).1, "Too long. A checklist line is 80 characters at most.");
    for i in 2..=12 {
        ok(check(&w, &w.mila, json!({ "action": "add", "text": format!("Step {i}") })));
    }
    assert_eq!(refused(check(&w, &w.mila, json!({ "action": "add", "text": "Step 13" }))).1, "A checklist has 12 lines at most.");
    assert_eq!(ok(check(&w, &w.mila, json!({ "action": "done", "line": 1 }))), "Line 1 on #1 is ticked. 1 of 12 done.");
    assert_eq!(ok(check(&w, &w.mila, json!({ "action": "undo", "line": 1 }))), "Line 1 on #1 is open again. 0 of 12 done.");
    ok(check(&w, &w.mila, json!({ "action": "done", "line": 2 })));
    assert_eq!(refused(check(&w, &w.mila, json!({ "action": "done", "line": 13 }))).1, "There is no line 13 on #1's checklist.");
    assert_eq!(refused(check(&w, &w.mila, json!({ "action": "done", "line": 0 }))).1, "There is no line 0 on #1's checklist.");
    let f = a2_fields(&w.app, job(&w, 1).id);
    assert_eq!(f["checklist"][1], json!({ "text": "Step 2", "done": true }));
    // The plan a Bot reads shows it under the job; a tick is a sign of life.
    let plan = plan_text(&w.app, &w.room, &w.mila);
    assert!(plan.contains("     2. [x] Step 2"), "{plan}");
    assert!(job(&w, 1).progress_at.is_some());
    // A paused project refuses it.
    let _ = ok(patch_room(&w.app, &w.room.id, &json!({ "status": "paused" })));
    assert_eq!(refused(check(&w, &w.mila, json!({ "action": "done", "line": 3 }))).0, StatusCode::CONFLICT);
}

// 5. The A1 Job shape carries the A2 fields -----------------------------------------------------------

#[tokio::test]
async fn the_project_page_and_bot_job_read_the_stored_statuses() {
    let w = world();
    let mid = ask_about(&w, 1, &w.mila);
    start(&w, &w.mila, mid);
    ok(check(&w, &w.mila, json!({ "action": "add", "text": "Call venues" })));
    finish(&w, &w.mila, mid, 0.3, None);
    let id = job(&w, 1).id;
    add_result(&w, id, "a_9", "review");
    let jobs = project_jobs(&w.app, &w.room);
    let j = jobs.iter().find(|j| j["id"] == json!(id)).unwrap();
    assert_eq!((j["status"].as_str(), j["line"].as_str(), j["runs"].as_i64()), (Some("review"), Some("Ready to review"), Some(1)));
    assert_eq!(j["checklist"][0]["text"], "Call venues");
    assert_eq!(j["results"][0]["id"], "a_9");
    assert!(j["startedAt"].is_number() && j["progressAt"].is_number());
    assert_eq!(summary_json(&w.app, &w.room)["jobs"]["review"], json!(1));
    // Mila's most urgent job is the one in review; stopped by the owner never counts.
    assert_eq!(bot_job_of(&w.app, &w.mila.id).unwrap()["status"], "review");
    let _ = ok(stop_job(&w.app, job(&w, 2).id));
    assert_eq!(bot_job_of(&w.app, &w.noor.id), None);
}

// 6. Usage limits (contract v5 and v6) -------------------------------------------------------------

use super::super::super::limits;

/// NOT SEEN LIVE: a refused run, written by hand from the allowed shape Claude Code 2.1.326 sent.
fn refused_info(resets_secs: i64) -> Value {
    json!({ "status": "rejected", "resetsAt": resets_secs, "rateLimitType": "five_hour", "unifiedWindows": { "five_hour": { "utilization": 1.0, "resetsAt": resets_secs, "status": "rejected" } } })
}

/// A run of job `n` that the account refuses at its limit.
fn refused_run(w: &W, n: i64, bot: &Bot, resets_secs: i64) {
    let mid = ask_about(w, n, bot);
    assert!(w.app.take_queued(&bot.id, mid));
    start(w, bot, mid);
    limits::F.on_harness_info(&w.app, &bot.id, "claude", "billing", &json!({ "source": "none" }));
    limits::F.on_harness_info(&w.app, &bot.id, "claude", "limits", &refused_info(resets_secs));
    let s = RunSummary { message_id: mid, role: "room".into(), error: Some("Claude AI usage limit reached".into()), stopped: Some("limit"), ..Default::default() }; // as the runner sends it
    super::super::F.on_run_finished(&w.app, &bot.id, &s);
    F.on_run_finished(&w.app, &bot.id, &s);
    limits::F.on_run_finished(&w.app, &bot.id, &s);
    w.app.state_clear_run(&bot.id);
}

// A reset time in the future, counted from now, so the tests never expire (seconds).
fn reset_in(secs: i64) -> i64 {
    crate::db::now() / 1000 + secs
}

fn limit_card(w: &W) -> Option<Message> {
    w.app.db.messages(&w.lead.id, 1000).into_iter().rev().find(|m| m.question.as_ref().is_some_and(|q| q["limitAccount"].is_string()))
}

fn make_due(w: &W) {
    w.app.db.with(|c| c.execute("UPDATE room_pieces SET resumes_at = 1 WHERE resumes_at IS NOT NULL", []).unwrap());
}

#[tokio::test]
async fn a_limit_stops_the_job_calmly_then_it_restarts_one_at_a_time_and_the_card_clears() {
    let w = world();
    for b in [&w.mila, &w.noor] {
        w.app.db.update_bot(&b.id, crate::db::BotPatch { harness: Some("claude".into()), ..Default::default() });
    }
    let (mila, noor) = (w.app.db.bot(&w.mila.id).unwrap(), w.app.db.bot(&w.noor.id).unwrap());
    let reset = reset_in(3_600);
    refused_run(&w, 1, &mila, reset);
    let id = job(&w, 1).id;
    assert_eq!(status(&w, 1), ("stopped", Some("limit".into())));
    let f = a2_fields(&w.app, id);
    assert_eq!(f["resumesAt"], json!(reset * 1000));
    assert!(f["line"].as_str().unwrap().starts_with("Paused until "), "{}", f["line"]);
    // Calm: a limit is not a failure, and the run's billing and the account reading are kept.
    assert!(!events(&w).iter().any(|e| e.contains("failed")));
    let l = limits::limits(&w.app);
    assert_eq!((l["bots"][&w.mila.id].as_str(), l["accounts"][0]["account"].as_str(), l["accounts"][0]["refused"].as_bool()), (Some("subscription"), Some("claude:subscription"), Some(true)));
    // One card per account, updated (not duplicated) when a second job stops.
    refused_run(&w, 2, &noor, reset);
    let cards: Vec<Message> = w.app.db.messages(&w.lead.id, 1000).into_iter().filter(|m| m.question.as_ref().is_some_and(|q| q["limitAccount"].is_string())).collect();
    assert_eq!(cards.len(), 1);
    let q = cards[0].question.clone().unwrap();
    assert_eq!(q["title"], "Claude usage limit reached");
    assert!(q["detail"].as_str().unwrap().starts_with("2 jobs start again at "), "{}", q["detail"]);
    assert_eq!(q["options"], json!(["Hold them", "OK"]));
    // Nothing restarts before the reset.
    assert_eq!(restart_due(&w.app), 0);
    // At the reset: one job per call, each told to carry on; then the card clears itself.
    make_due(&w);
    assert_eq!(restart_due(&w.app), 1);
    assert_eq!(status(&w, 1).0, "working");
    assert_eq!(status(&w, 2), ("stopped", Some("limit".into())));
    assert!(w.app.db.messages(&w.mila.id, 1000).last().unwrap().text.contains("The usage limit has reset. Carry on with #1."));
    assert!(limit_card(&w).unwrap().question.unwrap()["picked"].is_null());
    assert_eq!(restart_due(&w.app), 1);
    assert_eq!(status(&w, 2).0, "working");
    assert_eq!(limit_card(&w).unwrap().question.unwrap()["picked"], json!(1));
}

#[tokio::test]
async fn a_second_limit_in_a_row_waits_for_resume_and_hold_and_owner_stop_never_restart() {
    let w = world();
    w.app.db.update_bot(&w.mila.id, crate::db::BotPatch { harness: Some("claude".into()), ..Default::default() });
    let mila = w.app.db.bot(&w.mila.id).unwrap();
    refused_run(&w, 1, &mila, reset_in(3_600));
    make_due(&w);
    assert_eq!(restart_due(&w.app), 1);
    // Refused again right after the restart: no time, waits for the owner.
    refused_run(&w, 1, &mila, reset_in(13_400));
    let id = job(&w, 1).id;
    assert_eq!(a2_fields(&w.app, id)["resumesAt"], Value::Null);
    assert_eq!(a2_fields(&w.app, id)["line"], "Paused at the usage limit");
    assert!(limit_card(&w).unwrap().question.unwrap()["detail"].as_str().unwrap().contains("wait for you to press Resume"));
    make_due(&w);
    assert_eq!(restart_due(&w.app), 0);
    let _ = ok(resume_job(&w.app, id));
    assert_eq!(status(&w, 1).0, "working");
    // A clean run ends the streak; the next refusal has a time again.
    refused_run(&w, 1, &mila, reset_in(23_400));
    assert!(a2_fields(&w.app, id)["resumesAt"].is_number());
    // Hold them: the jobs wait for Resume.
    let card = limit_card(&w).unwrap();
    limits::F.on_card_answered(&w.app, &card, "Hold them");
    assert_eq!(a2_fields(&w.app, id)["resumesAt"], Value::Null);
    make_due(&w);
    assert_eq!(restart_due(&w.app), 0);
    // The owner stops a limit-stopped job: its reason becomes owner and it never restarts.
    let _ = ok(resume_job(&w.app, id));
    refused_run(&w, 1, &mila, reset_in(33_400));
    let _ = ok(stop_job(&w.app, id));
    assert_eq!(status(&w, 1), ("stopped", Some("owner".into())));
    make_due(&w);
    assert_eq!(restart_due(&w.app), 0);
    // A sprint paused at its budget does not restart its limit-stopped jobs.
    let _ = ok(resume_job(&w.app, id));
    refused_run(&w, 1, &mila, reset_in(43_400));
    w.app.db.with(|c| c.execute("UPDATE rooms SET status = 'paused', stop_reason = 'budget' WHERE id = ?", [&w.room.id]).unwrap());
    make_due(&w);
    assert_eq!(restart_due(&w.app), 0);
}

// Contract v8: the same owner tools on every board ---------------------------------------------------

// A fake comment store, kept by the board's module in the real server: (app, job, result, text).
static COMMENTS_SEEN: Mutex<Vec<(String, i64, String, String)>> = Mutex::new(Vec::new());
fn fake_comments(app: &App, job: i64, result: &str, list: &[Value]) -> Result<(), String> {
    let me = app_id(app);
    let mut seen = COMMENTS_SEEN.lock().unwrap();
    for c in list {
        seen.push((me.clone(), job, result.into(), c["text"].as_str().unwrap_or("").into()));
    }
    Ok(())
}
fn room_msgs(w: &W, bot: &Bot) -> Vec<Message> {
    w.app.db.messages(&bot.id, 1000).into_iter().filter(|m| m.role == "room").collect()
}

#[tokio::test]
async fn comments_go_to_the_board_and_reach_the_bot_as_one_note() {
    let w = world();
    register_comments(fake_comments);
    let id = job(&w, 1).id;
    add_result(&w, id, "c_1", "review");
    ok(note(&w, &w.mila, json!({ "type": "done", "piece": 1 })));
    // A result reads openComments 0 when its module says nothing.
    assert_eq!(results_of(&w.app, id)[0]["openComments"], 0);
    let before = room_msgs(&w, &w.mila).len();
    let body = json!({ "resultId": "c_1", "action": "comment", "comments": [
        { "x": 0.25, "y": 0.5, "text": "Logo is too small" },
        { "x": null, "y": null, "text": "Use the warm colours" }
    ] });
    let _ = ok(review_job(&w.app, id, &body));
    // Stored by the board's module, one note to the owner Bot, tied to the job, status unchanged.
    let me = app_id(&w.app);
    let stored: Vec<String> = COMMENTS_SEEN.lock().unwrap().iter().filter(|c| c.0 == me).map(|c| c.3.clone()).collect();
    assert_eq!(stored, ["Logo is too small", "Use the warm colours"]);
    let msgs = room_msgs(&w, &w.mila);
    assert_eq!(msgs.len(), before + 1);
    let last = msgs.last().unwrap();
    assert!(last.text.contains("The owner commented on \"Invite page\" (#1). Comment at 0.25, 0.5: Logo is too small Comment: Use the warm colours"), "{}", last.text);
    assert_eq!(w.app.db.with(|c| job_of_message(c, last.id)), Some(id));
    assert_eq!(status(&w, 1).0, "review");
    // Ask for changes with comments only, no words: still one note, back to working.
    let _ = ok(review_job(&w.app, id, &json!({ "resultId": "c_1", "action": "changes", "comments": [{ "x": 1, "y": 2, "text": "Move it up" }] })));
    assert_eq!(status(&w, 1).0, "working");
    assert_eq!(room_msgs(&w, &w.mila).len(), before + 2);
    // Approve with nothing to say sends no note.
    add_result(&w, id, "c_2", "review");
    let _ = ok(review_job(&w.app, id, &json!({ "resultId": "c_2", "action": "approve" })));
    assert_eq!(room_msgs(&w, &w.mila).len(), before + 2);
}

#[tokio::test]
async fn bad_comments_are_refused_in_plain_words() {
    let w = world();
    let id = job(&w, 1).id;
    add_result(&w, id, "c_3", "review");
    let r = |v: Value| refused(review_job(&w.app, id, &v)).1;
    assert_eq!(r(json!({ "resultId": "c_3", "action": "comment" })), "Write a comment first.");
    assert_eq!(r(json!({ "resultId": "c_3", "action": "comment", "comments": [{ "text": "  " }] })), "A comment has no text.");
    assert_eq!(r(json!({ "resultId": "c_3", "action": "comment", "comments": [{ "x": "left", "text": "Hi" }] })), "A comment's x must be a number or null.");
    assert_eq!(r(json!({ "resultId": "c_3", "action": "comment", "comments": "Hi" })), "comments must be a list.");
    let many: Vec<Value> = (0..21).map(|i| json!({ "text": format!("c{i}") })).collect();
    assert_eq!(r(json!({ "resultId": "c_3", "action": "comment", "comments": many })), "Too many comments: 21. Send 20 at most.");
    assert_eq!(r(json!({ "resultId": "c_3", "action": "comment", "comments": [{ "text": "x".repeat(501) }] })), "A comment is too long: 501 characters. Keep each to 500.");
    assert_eq!(r(json!({ "resultId": "c_3", "action": "delete" })), "The action must be approve, changes, reject or comment.");
}

#[test]
fn a_long_comment_note_stays_inside_the_owners_limit() {
    let list: Vec<Value> = (0..10).map(|i| json!({ "x": null, "y": null, "text": format!("{i} {}", "word ".repeat(18)) })).collect();
    let n = review_note("The owner commented on \"Invite page\" (#1)", "", &list);
    assert!(n.chars().count() <= 500, "{}", n.chars().count());
    assert!(n.ends_with("more comments on the board."), "{n}");
    // One comment at the full 500 characters still reaches the Bot, cut short.
    let one = review_note("The owner commented on \"Invite page\" (#1)", "", &[json!({ "x": null, "y": null, "text": "y".repeat(500) })]);
    assert!(one.chars().count() <= 500 && one.contains("Comment: yyy"), "{one}");
}

#[tokio::test]
async fn rejecting_the_last_open_result_stops_the_job_with_no_run() {
    let w = world();
    let id = job(&w, 1).id;
    add_result(&w, id, "r_1", "review");
    add_result(&w, id, "r_2", "review");
    ok(note(&w, &w.mila, json!({ "type": "done", "piece": 1 })));
    let before = room_msgs(&w, &w.mila).len();
    // One of two: the job still waits on the other, no Bot run.
    let _ = ok(review_job(&w.app, id, &json!({ "resultId": "r_1", "action": "reject" })));
    assert_eq!(status(&w, 1).0, "review");
    assert_eq!(room_msgs(&w, &w.mila).len(), before);
    // A rejected result takes no more actions.
    assert_eq!(refused(review_job(&w.app, id, &json!({ "resultId": "r_1", "action": "approve" }))).1, "This result was rejected.");
    // The last one: stopped by the owner, calm, still no Bot run.
    let out = ok(review_job(&w.app, id, &json!({ "resultId": "r_2", "action": "reject" })));
    assert_eq!(out.0["status"], "stopped");
    assert_eq!(status(&w, 1), ("stopped", Some("owner".into())));
    assert_eq!(room_msgs(&w, &w.mila).len(), before);
    assert!(events(&w).contains(&"You stopped #1: Venue".to_string()), "{:?}", events(&w));
}

#[tokio::test]
async fn a_bot_with_no_run_yet_shows_its_providers_billing() {
    let w = world();
    let api = w.app.db.create_bot_on("Keyed", "#fff", "visor", "claude", Some("anthropic-api"), None, false);
    let sub = w.app.db.create_bot_on("Signed", "#fff", "visor", "claude", Some("claude-sub"), None, false);
    let pi = w.app.db.create_bot_on("Pi", "#fff", "visor", "pi", Some("pi"), None, false);
    let l = limits::limits(&w.app);
    assert_eq!(l["bots"][&api.id], "api");
    assert_eq!(l["bots"][&sub.id], "subscription");
    // Pi's billing is its own business: not reported.
    assert!(l["bots"].get(&pi.id).is_none());
}
