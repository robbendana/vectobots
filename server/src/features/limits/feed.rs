//! Free vs Pro gates for the scheduled Board refresh (feed.rs): by hand is free, the schedule is Pro.
use super::*;
use crate::features::limits_world::{is_402, world};

#[tokio::test]
async fn the_feed_schedule_is_pro_but_refresh_by_hand_is_free() {
    let w = world();
    w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    w.free();
    // A topic can be followed on Free and refreshed by hand.
    let added = add_topic(State(w.app.clone()), Extension(Caller::User), Json(json!({ "title": "Rates", "source": "news" }))).await;
    assert!(added.is_ok(), "{:?}", added.err().map(|e| e.1));
    let tid = w.app.db.with(|c| c.query_row("SELECT id FROM feed_topics", [], |r| r.get::<_, String>(0)).unwrap());
    let set = |on: bool| set_topic(State(w.app.clone()), Extension(Caller::User), Path(tid.clone()), Json(json!({ "enabled": on })));
    assert!(run_topic(State(w.app.clone()), Extension(Caller::User), Path(tid.clone())).await.is_ok());
    assert!(run_brief(State(w.app.clone()), Extension(Caller::User)).await.is_ok());
    // Pausing is free; switching the schedule back on is Pro.
    assert!(set(false).await.is_ok());
    assert!(is_402(&set(true).await));
    assert!(is_402(&set_brief(State(w.app.clone()), Extension(Caller::User), Json(json!({ "on": true }))).await));
    assert!(set_brief(State(w.app.clone()), Extension(Caller::User), Json(json!({ "on": false }))).await.is_ok());
    // Reading is never blocked.
    assert!(list(State(w.app.clone())).await.is_ok());
    w.pro();
    assert!(set(true).await.is_ok());
    assert!(set_brief(State(w.app.clone()), Extension(Caller::User), Json(json!({ "on": true }))).await.is_ok());
}
