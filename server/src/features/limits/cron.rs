//! The scheduler sleeps on Free and resumes as it was on Pro (cron.rs).
use super::*;
use crate::features::limits_world::world;

#[tokio::test]
async fn scheduled_runs_skip_quietly_on_free_and_nothing_is_changed() {
    let w = world();
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    let r = w.app.db.add_routine(&bot.id, "Every minute", "* * * * *", "Do it");
    let now = Local::now();
    w.free();
    assert_eq!(fire_due(&w.app, &now), 0, "skipped on Free");
    let kept = w.app.db.routine(&r.id).unwrap();
    assert!(kept.enabled && kept.cron == "* * * * *" && kept.last_run_at.is_none(), "nothing changed or deleted");
    assert_eq!(w.app.db.messages(&bot.id, 50).len(), 0);
    w.pro();
    assert_eq!(fire_due(&w.app, &now), 1, "the same routine runs again on Pro");
}
