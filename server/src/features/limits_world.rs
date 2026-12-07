//! Test helper for the Free / Pro gates: a real App on a temp folder, and a switch between Free and Pro.
//! Every gate test uses the same data folder for both halves, so "refused on Free" and "passes on Pro" are the same call.

use crate::db::Db;
use crate::runner::{App, Config};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub struct W {
    pub app: Arc<App>,
    pub dir: PathBuf,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl W {
    /// Forces Free (`plan.json`). The trial, the pass and the owner mode are all out of the way.
    pub fn free(&self) {
        crate::license::force_free_for_test(&self.dir.join("data"));
        assert!(!crate::features::membership::is_pro(&self.app));
    }
    /// Pro again, with every setting exactly as it was.
    pub fn pro(&self) {
        std::fs::write(self.dir.join("data").join("plan.json"), br#"{"plan":"pro"}"#).unwrap();
        assert!(crate::features::membership::is_pro(&self.app));
    }
}

/// A fresh data folder: a trial, so Pro. Bots use the harness "none", so no process ever starts.
pub fn world() -> W {
    let dir = std::env::temp_dir().join(format!("limits-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    // A new server (a trial), as a real start makes it, before the database exists.
    crate::license::ensure_install(&dir.join("data"), crate::db::now(), false);
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let app = App::new(
        db,
        Config {
            data_dir: dir.join("data"),
            workspace: dir.clone(),
            user_name: "Tester".into(),
            bin_dir: dir.clone(),
            api_url: "http://127.0.0.1:1".into(),
            bot_token: "t".repeat(24),
            run_timeout: Duration::from_secs(5),
            default_harness: "none".into(),
        },
        None,
    );
    W { app, dir }
}

/// True when this result is the 402 "part of Pro" refusal.
pub fn is_402<T>(r: &Result<T, crate::ApiError>) -> bool {
    matches!(r, Err(e) if e.0 == axum::http::StatusCode::PAYMENT_REQUIRED)
}

/// Every gate id used in the code must be a real Pro feature in the one capability table.
pub const GATE_IDS: &[&str] = &["huddles", "sprints", "away", "watchers", "dreaming", "board_refresh", "screen", "keys", "more_mail", "media"];

#[test]
fn every_gate_id_is_a_known_pro_feature() {
    for id in GATE_IDS {
        assert_eq!(crate::license::needs_pro(id), Some(true), "{id}");
    }
}
