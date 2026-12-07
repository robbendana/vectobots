//! Free vs Pro gates for the laptop (screen control, laptop.rs).
use super::*;
use crate::features::limits_world::{is_402, world};

#[tokio::test]
async fn pairing_and_using_the_laptop_is_pro_and_switching_off_is_free() {
    let w = world();
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    w.free();
    assert!(is_402(&pair_code(State(w.app.clone()), Extension(Caller::User)).await));
    assert!(is_402(&set_bot(State(w.app.clone()), Extension(Caller::User), Path(bot.id.clone()), Json(json!({ "enabled": true }))).await));
    assert!(is_402(&do_action(State(w.app.clone()), Json(json!({ "from": bot.id, "action": "status" }))).await));
    assert!(set_bot(State(w.app.clone()), Extension(Caller::User), Path(bot.id.clone()), Json(json!({ "enabled": false }))).await.is_ok());
    assert!(overview(State(w.app.clone()), Extension(Caller::User)).await.is_ok(), "reading stays open");
    w.pro();
    assert!(pair_code(State(w.app.clone()), Extension(Caller::User)).await.is_ok());
    assert!(!is_402(&do_action(State(w.app.clone()), Json(json!({ "from": bot.id, "action": "status" }))).await));
}

#[tokio::test]
async fn a_new_laptop_inherits_no_switches_and_pairing_lifts_an_old_stop() {
    let w = world();
    w.pro();
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    let st = || State(w.app.clone());
    let pair = || {
        let code = new_code();
        let app = w.app.clone();
        async move { helper_pair(State(app), Json(json!({ "code": code, "name": "PC" }))).await }
    };
    // Laptop A pairs; a Bot is switched on; Stop is pressed.
    assert!(pair().await.is_ok());
    assert!(set_bot(st(), Extension(Caller::User), Path(bot.id.clone()), Json(json!({ "enabled": true }))).await.is_ok());
    assert!(bot_enabled(&w.app, &bot.id));
    assert!(stop(st(), Extension(Caller::User)).await.is_ok());
    assert!(paused(&w.app));
    // Unpair: the switch goes off. Making the setup code does not lift the Stop; pairing does.
    assert!(unpair(st(), Extension(Caller::User)).await.is_ok());
    assert!(!bot_enabled(&w.app, &bot.id), "a new laptop must not inherit the old one's switches");
    let _ = new_code();
    assert!(paused(&w.app), "a Stop is not lifted before a laptop pairs");
    assert!(pair().await.is_ok());
    assert!(!paused(&w.app), "pairing lifts the Stop");
    // After Unpair a Stop may still be on: a Bot that asks hears the laptop is not set up, not that the user pressed Stop.
    assert!(set_bot(st(), Extension(Caller::User), Path(bot.id.clone()), Json(json!({ "enabled": true }))).await.is_ok());
    assert!(stop(st(), Extension(Caller::User)).await.is_ok());
    assert!(unpair(st(), Extension(Caller::User)).await.is_ok());
    assert!(paused(&w.app));
    assert!(set_bot(st(), Extension(Caller::User), Path(bot.id.clone()), Json(json!({ "enabled": true }))).await.is_ok());
    let err = do_action(st(), Json(json!({ "from": bot.id, "action": "status" }))).await.unwrap_err();
    assert!(err.1.contains("isn't set up yet") && !err.1.contains("pressed Stop"), "got: {}", err.1);
    assert!(pair().await.is_ok());
    // First pairing after a switch was turned on keeps it (the switch is what asked for the setup).
    assert!(unpair(st(), Extension(Caller::User)).await.is_ok());
    assert!(set_bot(st(), Extension(Caller::User), Path(bot.id.clone()), Json(json!({ "enabled": true }))).await.is_ok());
    assert!(pair().await.is_ok());
    assert!(bot_enabled(&w.app, &bot.id));
    // Pairing again on top of a paired laptop starts safe.
    assert!(pair().await.is_ok());
    assert!(!bot_enabled(&w.app, &bot.id));
}
