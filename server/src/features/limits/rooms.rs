//! Free vs Pro gates for Sprints (rooms.rs).
use super::*;
use crate::features::limits_world::{is_402, world};

#[tokio::test]
async fn opening_or_proposing_a_sprint_is_pro() {
    let w = world();
    let a = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    let b = w.app.db.create_bot("Mila", "#fff", "visor", "none", None, false);
    let body = || json!({ "name": "Launch", "goal": "Ship it", "members": [a.id, b.id], "lead": a.id });
    let make = || create_api(State(w.app.clone()), Extension(Caller::User), Json(body()));
    let propose = || propose_api(State(w.app.clone()), Json(json!({ "from": a.id, "name": "Launch", "goal": "Ship it", "members": b.id })));
    w.free();
    assert!(is_402(&make().await));
    assert!(is_402(&propose().await));
    assert!(is_402(&owner_propose(&w.app, &a, "Launch", "Ship it", vec![a.id.clone(), b.id.clone()], 5.0)));
    assert_eq!(w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM rooms", [], |r| r.get::<_, i64>(0)).unwrap()), 0, "nothing was made");
    // Reading stays open on Free.
    assert!(list_api(State(w.app.clone()), Extension(Caller::User)).await.is_ok());
    w.pro();
    assert!(!is_402(&make().await));
    assert!(!is_402(&propose().await));
}

#[tokio::test]
async fn a_bot_token_cannot_open_a_sprint_through_the_owner_route() {
    let w = world();
    let r = create_api(State(w.app.clone()), Extension(Caller::Bot), Json(json!({}))).await;
    assert_eq!(r.err().unwrap().0, StatusCode::FORBIDDEN);
}
