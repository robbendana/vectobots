//! Free vs Pro gates for live Boards (live.rs): a feed that refreshes by itself is Pro; push and costs modes, and turning one off, stay free.
use super::*;
use crate::features::limits_world::{is_402, world};

fn feed_row(w: &crate::features::limits_world::W, bot: &str, mode: &str) -> i64 {
    w.app.db.with(|c| {
        c.execute("INSERT INTO artifacts (bot_id, title, type, status, created_at, updated_at) VALUES (?, 'Board', 'dashboard', 'approved', 1, 1)", [bot]).unwrap();
        let id = c.last_insert_rowid();
        c.execute("INSERT INTO live_feeds (artifact_id, mode, run, every_min, created_at, updated_at) VALUES (?, ?, 'true', 1, 1, 1)", params![id, mode]).unwrap();
        id
    })
}

fn last_run(w: &crate::features::limits_world::W, id: i64) -> Option<i64> {
    w.app.db.with(|c| c.query_row("SELECT last_run_at FROM live_feeds WHERE artifact_id = ?", [id], |r| r.get(0)).unwrap())
}

#[tokio::test]
async fn on_free_the_scheduled_feed_stands_still_and_a_bot_cannot_start_one() {
    let w = world();
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    let id = feed_row(&w, &bot.id, "script");
    w.free();
    // The timer does nothing on Free: a due feed is not run and its stamp stays empty.
    run_due(&w.app).await;
    assert_eq!(last_run(&w, id), None, "no refresh on Free");
    // A Bot cannot start a scheduled feed; push and costs modes and turning one off stay free.
    let call = |mode: &str| bot_feed(State(w.app.clone()), Json(json!({ "from": bot.id, "id": id, "mode": mode, "run": "echo hi", "every": "15m" })));
    assert!(is_402(&call("script").await));
    assert!(is_402(&call("bot").await));
    assert_ne!(call("push").await.err().map(|e| e.0), Some(StatusCode::PAYMENT_REQUIRED));
    assert_ne!(call("off").await.err().map(|e| e.0), Some(StatusCode::PAYMENT_REQUIRED));
    // The owner cannot resume a scheduled feed on Free; a Bot token cannot use the owner's route at all.
    let resume = |caller: Caller| user_feed(State(w.app.clone()), Extension(caller), Path(id), Json(json!({ "paused": false })));
    assert_eq!(resume(Caller::Bot).await.err().map(|e| e.0), Some(StatusCode::FORBIDDEN));
    let id2 = feed_row(&w, &bot.id, "script");
    assert!(is_402(&resume_id(&w, id2).await));
    // Pro again: the same feed runs on the same rows.
    w.pro();
    run_due(&w.app).await;
    assert!(last_run(&w, id2).is_some(), "runs again on Pro, nothing was lost");
}

async fn resume_id(w: &crate::features::limits_world::W, id: i64) -> Result<Json<Value>, ApiError> {
    user_feed(State(w.app.clone()), Extension(Caller::User), Path(id), Json(json!({ "paused": false }))).await
}
