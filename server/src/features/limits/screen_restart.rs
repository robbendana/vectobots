//! Free vs Pro gate for restarting a Bot's screen (settings_pages.rs).
use super::*;
use crate::features::limits_world::{is_402, world};

#[tokio::test]
async fn restarting_a_screen_is_pro() {
    let w = world();
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    w.free();
    assert!(is_402(&restart_screen(State(w.app.clone()), Extension(Caller::User), UrlPath(bot.id.clone())).await));
    w.pro();
    assert!(!is_402(&restart_screen(State(w.app.clone()), Extension(Caller::User), UrlPath(bot.id.clone())).await), "Pro gets past the gate (screens are off in a test)");
    let r = restart_screen(State(w.app.clone()), Extension(Caller::Bot), UrlPath(bot.id)).await;
    assert_eq!(r.err().unwrap().0, StatusCode::FORBIDDEN);
}
