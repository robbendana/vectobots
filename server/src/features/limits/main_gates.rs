//! Free vs Pro gates in main.rs: routines by Bot or owner, the screen, plan sign-in and the second API key.
use super::*;
use crate::features::limits_world::{is_402, world};

#[tokio::test]
async fn bot_routine_routes_refuse_a_schedule_on_free_and_keep_what_exists() {
    let w = world();
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    let mk = |cron: &str| create_routine(State(w.app.clone()), Path(bot.id.clone()), Json(json!({ "name": "N", "cron": cron, "instruction": "x" })));
    let kept = mk("0 8 * * *").await.unwrap().1 .0;
    let rid = kept["id"].as_str().unwrap().to_string();
    w.free();
    assert!(is_402(&mk("0 8 * * *").await));
    assert!(mk("@never").await.is_ok());
    let upd = |v: Value| update_routine(State(w.app.clone()), axum::Extension(crate::Caller::User), Path(rid.clone()), Json(v));
    assert!(upd(json!({ "enabled": false })).await.is_ok(), "pausing is free");
    assert!(is_402(&upd(json!({ "enabled": true })).await), "switching a schedule on is Pro");
    assert!(upd(json!({ "name": "Renamed" })).await.is_ok());
    assert!(list_routines(State(w.app.clone()), Path(bot.id.clone())).await.is_ok());
    w.pro();
    assert!(upd(json!({ "enabled": true })).await.is_ok());
}

#[tokio::test]
async fn the_screen_is_pro_but_giving_control_back_is_free() {
    let w = world();
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    w.free();
    assert!(is_402(&screen_info(State(w.app.clone()), Path(bot.id.clone()), axum::extract::Query(ScreenQuery::default())).await));
    let take = |on: bool, c: Caller| set_control(State(w.app.clone()), axum::Extension(c), Path(bot.id.clone()), Json(json!({ "take": on })));
    assert!(is_402(&take(true, Caller::User).await));
    assert_eq!(take(true, Caller::Bot).await.err().unwrap().0, StatusCode::FORBIDDEN);
    assert!(!is_402(&take(false, Caller::User).await), "giving back is never blocked");
    w.pro();
    assert!(!is_402(&screen_info(State(w.app.clone()), Path(bot.id.clone()), axum::extract::Query(ScreenQuery::default())).await));
    assert!(!is_402(&take(true, Caller::User).await));
}

#[test]
fn plan_sign_in_and_a_second_api_key_are_pro_and_replacing_the_one_key_is_free() {
    let w = world();
    let dir = w.dir.join("data");
    w.free();
    assert!(is_402(&signin_gate(Some(&dir))));
    // No key yet: the first key is free. A replacement of the same provider is free (see keys_gate).
    let deepseek = providers::get("deepseek").unwrap();
    assert!(keys_gate(Some(&dir), deepseek).is_ok());
    // One key is held (DeepSeek): replacing it is free, a key for another provider is Pro.
    let held = |q: &providers::Provider| q.id == "deepseek";
    assert!(keys_gate_with(Some(&dir), deepseek, held).is_ok(), "replace the one key");
    let openrouter = providers::get("openrouter").unwrap();
    assert!(is_402(&keys_gate_with(Some(&dir), openrouter, held)), "a second key");
    w.pro();
    assert!(keys_gate_with(Some(&dir), openrouter, held).is_ok());
    assert!(signin_gate(Some(&dir)).is_ok());
    // Before startup (no data folder known) nothing is held back.
    assert!(signin_gate(None).is_ok() && keys_gate(None, deepseek).is_ok());
}

#[tokio::test]
async fn adding_a_second_custom_app_error_is_a_402() {
    let w = world();
    w.free();
    let r = add_plugin(State(w.app.clone()), axum::Extension(Caller::User), Json(json!({ "catalog": "higgsfield" }))).await;
    assert!(is_402(&r));
    let r = add_plugin(State(w.app.clone()), axum::Extension(Caller::Bot), Json(json!({ "catalog": "gmail" }))).await;
    assert_eq!(r.err().unwrap().0, StatusCode::FORBIDDEN);
}
