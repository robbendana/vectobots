//! Free vs Pro gates for Huddles and Sprints (huddles.rs).
use super::*;
use crate::features::limits_world::{is_402, world};

#[tokio::test]
async fn opening_and_asking_a_huddle_is_pro_and_existing_huddles_stay_readable() {
    let w = world();
    let a = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    let b = w.app.db.create_bot("Mila", "#fff", "visor", "none", None, false);
    let body = || json!({ "name": "Plans", "lead": a.id, "members": [a.id, b.id] });
    // Pro: it opens.
    let made = create_api(State(w.app.clone()), Extension(Caller::User), Json(body())).await;
    assert!(!is_402(&made), "{:?}", made.as_ref().err().map(|e| &e.1));
    // Free: a second Huddle, a question, and the Bot's own spin are all refused with 402.
    w.free();
    assert!(is_402(&create_api(State(w.app.clone()), Extension(Caller::User), Json(body())).await));
    assert!(is_402(&ask_in(&w.app, "any", &json!({ "text": "Hi" }))));
    assert!(is_402(&spin_api(State(w.app.clone()), Json(json!({ "from": a.id, "ask": "x" }))).await));
    // Reading is never blocked.
    assert!(list_api(State(w.app.clone()), Extension(Caller::User), axum::extract::Query(Default::default())).await.is_ok());
    // Back on Pro the same question passes the gate (it may fail later for other reasons, never 402).
    w.pro();
    assert!(!is_402(&ask_in(&w.app, "any", &json!({ "text": "Hi" }))));
}

#[tokio::test]
async fn turning_an_answer_into_a_sprint_is_pro() {
    let w = world();
    let go = || sprint_api(State(w.app.clone()), Extension(Caller::User), Path(("h".to_string(), 1)), Json(json!({})));
    w.free();
    assert!(is_402(&go().await));
    w.pro();
    assert!(!is_402(&go().await));
}

#[tokio::test]
async fn a_bot_token_still_cannot_use_owner_only_huddle_routes() {
    let w = world();
    w.pro();
    let r = create_api(State(w.app.clone()), Extension(Caller::Bot), Json(json!({}))).await;
    assert_eq!(r.err().unwrap().0, StatusCode::FORBIDDEN);
}
