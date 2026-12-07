//! Tests for the Bot settings tool. A child of `botsettings`.

use super::*;
use crate::db::{Bot, Db};
use crate::runner::Config;
use std::sync::Arc;
use std::time::Duration;

fn world() -> (Arc<App>, std::path::PathBuf, Bot) {
    let dir = std::env::temp_dir().join(format!("botsettings-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let app = App::new(
        db,
        Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "T".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
        None,
    );
    let bot = app.db.create_bot("Anchor", "#fff", "bean", "none", None, true);
    (app, dir, bot)
}

#[test]
fn only_the_listed_settings_with_good_values_pass() {
    assert_eq!(clock("00:05"), "12:05 AM");
    assert_eq!(clock("12:00"), "12:00 PM");
    assert_eq!(clock("22:00"), "10:00 PM");
    assert!(check("timezone", "America/Mexico_City").is_ok());
    assert!(check("timezone", "Nowhere/Land").is_err());
    assert!(check("quiet_start", "22:30").is_ok());
    assert!(check("quiet_start", "25:00").is_err());
    assert!(check("proactive_checkins", "OFF").is_ok());
    assert!(check("dial", "act_first").is_ok());
    assert!(check("dial", "loud").is_err());
    for no in ["monthly_limit_usd", "provider", "vault", "api_key", "user_name", ""] {
        assert!(check(no, "1").unwrap_err().contains("cannot change") || no.is_empty(), "{no}");
    }
}

async fn ask(app: &Arc<App>, bot: &Bot, key: &str, value: &str) -> tokio::task::JoinHandle<Result<String, ApiError>> {
    let m = app.db.add_message(&bot.id, "user", "hi", None, false, Some("running"));
    std::mem::forget(app.fake_run(&bot.id, m.id, "user", false));
    let (a, id, k, v) = (app.clone(), bot.id.clone(), key.to_string(), value.to_string());
    tokio::spawn(async move { change_api(State(a), Extension(Caller::Bot), Json(json!({ "from": id, "key": k, "value": v, "why": "you sleep early" }))).await })
}

async fn card_of(app: &Arc<App>, bot: &Bot) -> i64 {
    for _ in 0..100 {
        if let Some(m) = app.db.messages(&bot.id, 20).into_iter().find(|m| m.question.as_ref().is_some_and(|q| q["kind"] == "setting" && q["picked"].is_null())) {
            return m.id;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("no approval card");
}

#[tokio::test]
async fn approve_applies_then_undo_puts_it_back_and_a_denial_changes_nothing() {
    let (app, dir, bot) = world();
    super::super::settings::set(&app, "quiet_start", "22:00");
    // Deny first.
    let h = ask(&app, &bot, "quiet_start", "21:00").await;
    let mid = card_of(&app, &bot).await;
    let q = app.db.message(mid).unwrap().question.unwrap();
    assert_eq!(q["title"], "Anchor wants quiet hours to start at 9:00 PM instead of 10:00 PM.");
    assert_eq!(q["detail"], "Why: you sleep early");
    app.take_waiter(mid).unwrap().send("Deny".into()).unwrap();
    h.await.unwrap().unwrap();
    assert_eq!(super::super::settings::get(&app, "quiet_start").unwrap(), "22:00");
    // Approve.
    app.db.with(|c| c.execute("UPDATE messages SET question = NULL", []).ok());
    let h = ask(&app, &bot, "quiet_start", "21:00").await;
    let mid = card_of(&app, &bot).await;
    app.take_waiter(mid).unwrap().send("Approve".into()).unwrap();
    assert!(h.await.unwrap().unwrap().contains("Done"));
    assert_eq!(super::super::settings::get(&app, "quiet_start").unwrap(), "21:00");
    let id: i64 = app.db.with(|c| c.query_row("SELECT id FROM setting_changes", [], |r| r.get(0)).unwrap());
    // A Bot token cannot undo; the owner can; twice is refused.
    assert_eq!(undo_api(State(app.clone()), Extension(Caller::Bot), Path(id)).await.unwrap_err().0, axum::http::StatusCode::FORBIDDEN);
    undo_api(State(app.clone()), Extension(Caller::User), Path(id)).await.unwrap();
    assert_eq!(super::super::settings::get(&app, "quiet_start").unwrap(), "22:00");
    assert_eq!(undo_api(State(app.clone()), Extension(Caller::User), Path(id)).await.unwrap_err().0, axum::http::StatusCode::CONFLICT);
    let card = app.db.messages(&bot.id, 50).into_iter().find(|m| m.question.as_ref().is_some_and(|q| q["settingChange"].is_object())).unwrap();
    assert_eq!(card.question.unwrap()["settingChange"]["state"], "undone");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn undo_is_refused_when_it_was_changed_again_and_users_and_unlisted_keys_cannot_use_the_door() {
    let (app, dir, bot) = world();
    let h = ask(&app, &bot, "dial", "quiet").await;
    let mid = card_of(&app, &bot).await;
    app.take_waiter(mid).unwrap().send("Approve".into()).unwrap();
    h.await.unwrap().unwrap();
    assert_eq!(super::super::proactive::stored(&app, &bot.id), "quiet");
    let id: i64 = app.db.with(|c| c.query_row("SELECT id FROM setting_changes", [], |r| r.get(0)).unwrap());
    super::super::proactive::set_level(&app, &bot.id, "suggest").unwrap();
    assert_eq!(undo_api(State(app.clone()), Extension(Caller::User), Path(id)).await.unwrap_err().0, axum::http::StatusCode::CONFLICT);
    let e = change_api(State(app.clone()), Extension(Caller::User), Json(json!({ "from": bot.id, "key": "quiet_start", "value": "21:00" }))).await.unwrap_err();
    assert_eq!(e.0, axum::http::StatusCode::FORBIDDEN);
    let m = app.db.add_message(&bot.id, "user", "hi", None, false, Some("running"));
    std::mem::forget(app.fake_run(&bot.id, m.id, "user", false));
    let e = change_api(State(app.clone()), Extension(Caller::Bot), Json(json!({ "from": bot.id, "key": "monthly_limit_usd", "value": "999" }))).await.unwrap_err();
    assert_eq!(e.0, axum::http::StatusCode::BAD_REQUEST);
    assert_eq!(list_api(State(app.clone()), Extension(Caller::Bot)).await.unwrap_err().0, axum::http::StatusCode::FORBIDDEN);
    let _ = std::fs::remove_dir_all(&dir);
}
