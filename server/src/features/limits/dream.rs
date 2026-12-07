//! Free vs Pro gates for nightly dreaming (dream.rs): the nightly run is Pro, the manual run stays free.
use super::*;
use crate::features::limits_world::{is_402, world};

#[tokio::test]
async fn nightly_dreaming_is_pro_but_the_manual_run_and_switching_off_are_free() {
    let w = world();
    w.free();
    let put = |v: Value| set(State(w.app.clone()), Extension(Caller::User), Json(v));
    assert!(is_402(&put(json!({ "on": true })).await), "switching the nightly run on is Pro");
    assert!(put(json!({ "on": false, "cap": 0.5 })).await.is_ok(), "off and settings stay open");
    // The switch as the owner left it (on, from the trial): the nightly loop skips on Free and runs again on Pro.
    w.app.db.with(|c| set_pref(c, "on", "1"));
    assert!(is_on(&w.app) && !nightly_allowed(&w.app));
    // Housekeeping by hand stays free, and so does reading.
    assert!(run_now(State(w.app.clone()), Extension(Caller::User)).await.is_ok());
    assert!(status(State(w.app.clone()), Extension(Caller::User)).await.is_ok());
    w.pro();
    assert!(nightly_allowed(&w.app));
    assert!(put(json!({ "on": true })).await.is_ok());
}
