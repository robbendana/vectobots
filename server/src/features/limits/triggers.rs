//! Free vs Pro gates for watchers: webhooks, GitHub and Slack events (triggers.rs).
use super::*;
use crate::features::limits_world::{is_402, world};

#[tokio::test]
async fn watchers_cannot_be_added_or_switched_on_free_and_events_do_not_start_runs() {
    let w = world();
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    let routine = w.app.db.add_routine(&bot.id, "Check hook", "@never", "Look");
    let mk = || create(State(w.app.clone()), Extension(Caller::User), Json(json!({ "routine_id": routine.id, "kind": "webhook" })));
    // Pro: one watcher exists.
    let made = mk().await.unwrap().0;
    let id = made["id"].as_str().unwrap().to_string();
    w.free();
    assert!(is_402(&mk().await), "adding a watcher is Pro");
    // Pausing is always allowed; switching on again is Pro.
    assert!(update(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), Json(json!({ "enabled": false }))).await.is_ok());
    assert!(is_402(&update(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), Json(json!({ "enabled": true }))).await));
    // An incoming event does not start a run, and the trigger is kept.
    let t = load(&w.app, &id).unwrap();
    assert!(fire(&w.app, &t, "a webhook", "{}").is_none());
    assert_eq!(outcome(&w.app, &Trig { enabled: true, ..t.clone() }, "a webhook", "{}").0, StatusCode::PAYMENT_REQUIRED);
    assert_eq!(w.app.db.messages(&bot.id, 50).len(), 0, "no run was started");
    assert!(load(&w.app, &id).is_some(), "not deleted");
    // Listing stays open.
    assert!(list_all(State(w.app.clone()), Query(ListQuery { routine_id: None, from: None })).await.is_ok());
    // Pro again: it fires.
    w.pro();
    assert!(fire(&w.app, &t, "a webhook", "{}").is_some());
}
