//! Tests for the proactivity dial. A child of `proactive`.

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::path::PathBuf;

struct W {
    app: Arc<App>,
    dir: PathBuf,
    bot: Bot,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world(free: bool) -> W {
    let dir = std::env::temp_dir().join(format!("proactive-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    #[cfg(feature = "saas")]
    if free {
        crate::license::force_free_for_test(&dir.join("data"));
    }
    #[cfg(not(feature = "saas"))]
    let _ = free;
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let app = App::new(
        db,
        Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "T".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
        None,
    );
    let bot = app.db.create_bot("Anchor", "#fff", "bean", "none", None, true);
    // Never quiet hours unless a test asks.
    super::super::settings::set(&app, "quiet_start", "00:00");
    super::super::settings::set(&app, "quiet_end", "00:00");
    W { app, dir, bot }
}

/// The Bot is working on a task, as a real nudge always is.
fn working(w: &W) {
    let m = w.app.db.add_message(&w.bot.id, "user", "hello", None, false, Some("running"));
    let _rx = w.app.fake_run(&w.bot.id, m.id, "user", false);
    std::mem::forget(_rx);
}

async fn nudge(w: &W, text: &str, did: bool) -> Result<String, ApiError> {
    working(w);
    nudge_api(State(w.app.clone()), Extension(Caller::Bot), Json(json!({ "from": w.bot.id, "text": text, "why": "because", "did": did }))).await
}

#[cfg(feature = "saas")]
#[test]
fn the_default_is_suggest_and_a_pro_level_needs_pro() {
    let w = world(true);
    assert_eq!(effective(&w.app, &w.bot.id), "suggest");
    assert!(set_level(&w.app, &w.bot.id, "quiet").is_ok());
    assert!(set_level(&w.app, &w.bot.id, "check_in").unwrap_err().contains("Pro"));
    assert!(set_level(&w.app, &w.bot.id, "act_first").is_err());
    assert!(set_level(&w.app, &w.bot.id, "loud").is_err());
    assert_eq!(effective(&w.app, &w.bot.id), "quiet");
}

#[cfg(feature = "saas")]
#[test]
fn a_pro_level_falls_back_when_the_plan_drops() {
    let w = world(false);
    set_level(&w.app, &w.bot.id, "act_first").unwrap();
    assert_eq!(effective(&w.app, &w.bot.id), "act_first");
    crate::license::force_free_for_test(&w.dir.join("data"));
    assert_eq!(effective(&w.app, &w.bot.id), "suggest");
    assert_eq!(stored(&w.app, &w.bot.id), "act_first"); // the choice is kept for when Pro is back
}

#[tokio::test]
async fn a_nudge_is_refused_below_check_in_and_sent_at_check_in() {
    let w = world(false);
    for level in ["quiet", "suggest"] {
        set_level(&w.app, &w.bot.id, level).unwrap();
        let e = nudge(&w, "Your invoice is due", false).await.unwrap_err();
        assert_eq!(e.0, axum::http::StatusCode::CONFLICT, "{level}");
    }
    set_level(&w.app, &w.bot.id, "check_in").unwrap();
    assert!(nudge(&w, "Your invoice is due", false).await.is_ok());
    let card = w.app.db.messages(&w.bot.id, 10).into_iter().find(|m| m.question.is_some()).unwrap();
    assert_eq!(card.question.unwrap()["options"], json!(["Useful", "Not now", "Less like this"]));
}

#[tokio::test]
async fn one_every_half_hour_and_a_daily_limit() {
    let w = world(false);
    set_level(&w.app, &w.bot.id, "check_in").unwrap();
    assert!(nudge(&w, "one", false).await.is_ok());
    assert!(nudge(&w, "two", false).await.is_err(), "too soon");
    // Move the first one back an hour, then fill the day.
    w.app.db.with(|c| c.execute("UPDATE nudges SET at = at - 3600000", []).ok());
    assert!(nudge(&w, "two", false).await.is_ok());
    w.app.db.with(|c| c.execute("UPDATE nudges SET at = at - 3600000", []).ok());
    let e = nudge(&w, "three", false).await.unwrap_err();
    assert!(e.1.contains("limit"), "{}", e.1);
}

#[tokio::test]
async fn quiet_hours_hold_everything() {
    let w = world(false);
    set_level(&w.app, &w.bot.id, "check_in").unwrap();
    let tz = super::super::memory::owner_tz(&w.app);
    let now_t = Utc::now().with_timezone(&tz);
    let at = |h: i64| (now_t + chrono::Duration::hours(h)).format("%H:%M").to_string();
    super::super::settings::set(&w.app, "quiet_start", &at(-1));
    super::super::settings::set(&w.app, "quiet_end", &at(1));
    let e = nudge(&w, "hello", false).await.unwrap_err();
    assert!(e.1.contains("quiet hours"));
}

#[tokio::test]
async fn did_reports_need_act_first_and_a_user_cannot_nudge() {
    let w = world(false);
    set_level(&w.app, &w.bot.id, "check_in").unwrap();
    assert!(nudge(&w, "I tidied it", true).await.is_err());
    set_level(&w.app, &w.bot.id, "act_first").unwrap();
    assert!(nudge(&w, "I tidied it", true).await.is_ok());
    let e = nudge_api(State(w.app.clone()), Extension(Caller::User), Json(json!({ "from": w.bot.id, "text": "x" }))).await.unwrap_err();
    assert_eq!(e.0, axum::http::StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_bot_cannot_turn_its_own_dial() {
    let w = world(false);
    let e = set_api(State(w.app.clone()), Extension(Caller::Bot), Path(w.bot.id.clone()), Json(json!({ "level": "act_first" }))).await.unwrap_err();
    assert_eq!(e.0, axum::http::StatusCode::FORBIDDEN);
    assert_eq!(stored(&w.app, &w.bot.id), "suggest");
    assert!(set_api(State(w.app.clone()), Extension(Caller::User), Path(w.bot.id.clone()), Json(json!({ "level": "act_first" }))).await.is_ok());
    let l = list_api(State(w.app.clone()), Extension(Caller::Bot)).await.0;
    assert_eq!(l["bots"].as_array().unwrap().len(), 0, "a Bot does not see the others");
}

#[test]
fn the_prompt_follows_the_dial() {
    let w = world(false);
    set_level(&w.app, &w.bot.id, "quiet").unwrap();
    let p = prompt_for(&w.app, &w.bot);
    assert!(p.starts_with("## When to act on your own"));
    assert!(p.contains("Do not add ideas, check in"));
    assert!(!p.contains("nudge"));
    set_level(&w.app, &w.bot.id, "check_in").unwrap();
    assert!(prompt_for(&w.app, &w.bot).contains("nudge \"<one line>\""));
    assert!(!prompt_for(&w.app, &w.bot).contains("Dial: Act first"));
}

#[tokio::test]
async fn answers_make_a_suggestion_the_owner_must_accept() {
    let w = world(false);
    set_level(&w.app, &w.bot.id, "check_in").unwrap();
    for i in 0..6 {
        w.app.db.with(|c| c.execute("INSERT INTO nudges (message_id, bot_id, kind, text, at, answer) VALUES (?, ?, 'nudge', 'x', ?, ?)", params![100 + i, w.bot.id, now(), if i < 3 { "Less like this" } else { "Useful" }]).ok());
    }
    let s = suggestion(&w.app, &w.bot.id).unwrap();
    assert_eq!(s["to"], "suggest");
    assert_eq!(stored(&w.app, &w.bot.id), "check_in", "never applied by itself");
}

#[test]
fn the_check_in_run_is_once_a_day_and_held_quietly() {
    let w = world(false);
    set_level(&w.app, &w.bot.id, "check_in").unwrap();
    super::super::settings::set(&w.app, "proactive_checkin_time", "00:00");
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let _g = rt.enter();
    check_in_tick(&w.app);
    check_in_tick(&w.app);
    let n: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM checkin_runs", [], |r| r.get(0)).unwrap());
    assert_eq!(n, 1);
    let mid: i64 = w.app.db.with(|c| c.query_row("SELECT message_id FROM checkin_runs", [], |r| r.get(0)).unwrap());
    let m = w.app.db.message(mid).unwrap();
    assert!(F.hold_replies(&w.app, &m));
    super::super::settings::set(&w.app, "proactive_checkins", "off");
    w.app.db.with(|c| c.execute("DELETE FROM checkin_runs", []).ok());
    check_in_tick(&w.app);
    assert_eq!(w.app.db.with(|c| c.query_row::<i64, _, _>("SELECT COUNT(*) FROM checkin_runs", [], |r| r.get(0)).unwrap()), 0);
}

#[tokio::test]
async fn a_nudge_needs_a_working_bot_and_a_bot_caller_and_me_is_for_bots() {
    let w = world(false);
    set_level(&w.app, &w.bot.id, "check_in").unwrap();
    // Not working: a Bot cannot send in another Bot's name from nowhere.
    let e = nudge_api(State(w.app.clone()), Extension(Caller::Bot), Json(json!({ "from": w.bot.id, "text": "hi" }))).await.unwrap_err();
    assert_eq!(e.0, axum::http::StatusCode::CONFLICT);
    assert_eq!(me_api(State(w.app.clone()), Extension(Caller::User), Json(json!({ "from": w.bot.id }))).await.unwrap_err().0, axum::http::StatusCode::FORBIDDEN);
    assert!(me_api(State(w.app.clone()), Extension(Caller::Bot), Json(json!({ "from": w.bot.id }))).await.unwrap().contains("Check in"));
}

#[tokio::test]
async fn answering_a_nudge_is_recorded_and_undo_it_tells_the_bot_once() {
    let w = world(false);
    set_level(&w.app, &w.bot.id, "act_first").unwrap();
    nudge(&w, "I tidied the draft", true).await.unwrap();
    let card = w.app.db.messages(&w.bot.id, 10).into_iter().find(|m| m.question.is_some()).unwrap();
    F.on_card_answered(&w.app, &card, "Undo it");
    let a: Option<String> = w.app.db.with(|c| c.query_row("SELECT answer FROM nudges WHERE message_id = ?", [card.id], |r| r.get(0)).ok());
    assert_eq!(a.as_deref(), Some("Undo it"));
    let told = w.app.db.messages(&w.bot.id, 20).into_iter().filter(|m| m.role == "card" && m.text.contains("Undo it now")).count();
    assert_eq!(told, 1);
}

#[test]
fn the_plan_heads_up_follows_the_dial_and_goes_once_per_window() {
    use super::super::{limits, plan_pace};
    let w = world(false);
    let resets = (crate::db::now() / 1000 + 3 * 3600) as f64;
    let reading = json!({ "status": "allowed", "unifiedWindows": { "five_hour": { "utilization": 0.9, "resetsAt": resets, "status": "allowed" } } });
    limits::store_reading(&w.app, "claude", "subscription", &reading, crate::db::now());
    let cards = |w: &W| w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM nudges", [], |r| r.get::<_, i64>(0)).unwrap());
    // The default dial (Suggest) never starts anything by itself.
    plan_pace::heads_up(&w.app);
    assert_eq!(cards(&w), 0);
    // At Check in it goes out, once. The same window does not send it again.
    set_level(&w.app, &w.bot.id, "check_in").unwrap();
    plan_pace::heads_up(&w.app);
    assert_eq!(cards(&w), 1);
    plan_pace::heads_up(&w.app);
    assert_eq!(cards(&w), 1);
    // A plan heads-up is not one of the Bot's own nudges: it uses none of its daily ones and never moves its dial suggestion.
    assert_eq!(sent_today(&w.app, &w.bot.id), (0, None));
}
