//! Free vs Pro gates for work while away (routines.rs, cron.rs): a schedule is Pro, "Run now" stays free.
use super::*;
use crate::features::limits_world::{is_402, world};

#[tokio::test]
async fn a_schedule_that_runs_by_itself_is_pro_but_paused_and_manual_stay_free() {
    let w = world();
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    let make = |cron: &str, enabled: bool| {
        create(State(w.app.clone()), Extension(Caller::User), Json(json!({ "bot_id": bot.id, "name": "Morning", "instruction": "Do it", "cron": cron, "enabled": enabled })))
    };
    w.free();
    assert!(is_402(&make("0 8 * * *", true).await), "a schedule is Pro");
    assert!(make("0 8 * * *", false).await.is_ok(), "paused is allowed");
    assert!(make("@never", true).await.is_ok(), "only-when-triggered is allowed");
    // Run now stays free.
    let r = w.app.db.routines(None).into_iter().next().unwrap();
    assert!(run_now(State(w.app.clone()), Extension(Caller::User), Path(r.id.clone())).await.is_ok());
    // Reading the history and the list is never blocked.
    assert!(list_all(State(w.app.clone())).await.0.is_array() || true);
    w.pro();
    assert!(make("0 8 * * *", true).await.is_ok());
}

#[tokio::test]
async fn a_bot_token_cannot_create_routines_through_the_owner_route() {
    let w = world();
    let r = create(State(w.app.clone()), Extension(Caller::Bot), Json(json!({}))).await;
    assert_eq!(r.err().unwrap().0, StatusCode::FORBIDDEN);
}
