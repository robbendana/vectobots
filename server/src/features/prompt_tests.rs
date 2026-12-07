//! Prompt size and contextual injection tests (`R4.2`).

use super::*;
use crate::db::{Bot, Db};
use crate::runner::{App, Config};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

const BASELINE_PRIMARY_BYTES: usize = 17_500;
const BASELINE_STANDARD_BYTES: usize = 13_247;

struct W {
    app: Arc<App>,
    dir: PathBuf,
    primary: Bot,
    standard: Bot,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world() -> W {
    let dir = std::env::temp_dir().join(format!("prompt-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(migrate);
    let app = App::new(
        db,
        Config {
            data_dir: dir.join("data"),
            workspace: dir.clone(),
            user_name: "Rob".into(),
            bin_dir: dir.clone(),
            api_url: "http://127.0.0.1:1".into(),
            bot_token: "t".repeat(24),
            run_timeout: Duration::from_secs(5),
            default_harness: "none".into(),
        },
        None,
    );
    let primary = app.db.create_bot("Chief", "#fff", "visor", "none", None, true);
    let standard = app.db.create_bot("Helper", "#fff", "visor", "none", None, false);
    W { app, dir, primary, standard }
}

#[test]
fn standard_chat_prompt_drops_at_least_40_percent_and_injects_contextually() {
    let w = world();
    let p_primary = prompt(&w.app, &w.primary);
    let p_standard = prompt(&w.app, &w.standard);
    let pct_primary = 100.0 * (1.0 - (p_primary.len() as f64 / BASELINE_PRIMARY_BYTES as f64));
    let pct_standard = 100.0 * (1.0 - (p_standard.len() as f64 / BASELINE_STANDARD_BYTES as f64));
    eprintln!(
        "R4.2 prompt bytes: primary={} (-{pct_primary:.1}% from {BASELINE_PRIMARY_BYTES}), standard={} (-{pct_standard:.1}% from {BASELINE_STANDARD_BYTES})",
        p_primary.len(),
        p_standard.len()
    );
    assert!(p_primary.len() * 100 <= BASELINE_PRIMARY_BYTES * 60, "primary prompt did not drop >=40%: {} bytes", p_primary.len());
    assert!(p_standard.len() * 100 <= BASELINE_STANDARD_BYTES * 60, "standard prompt did not drop >=40%: {} bytes", p_standard.len());

    // Inactive modules stay absent on a standard 1-on-1 chat turn.
    for absent in ["## Live dashboards", "## Comments on your boards", "## Routines", "## Event triggers", "## VectoCode projects", "## Group chat", "## The user's laptop"] {
        assert!(!p_standard.contains(absent), "unexpected inactive prompt section: {absent}");
    }
    assert!(p_standard.contains("## Memory") && p_standard.contains("## Approvals") && p_standard.contains("## When to act on your own"));

    // Contextually injects live & board comments once the Bot has an artifact.
    w.app.db.with(|c| {
        c.execute(
            "INSERT INTO artifacts (bot_id, title, type, status, current_version, created_at, updated_at) VALUES (?, 'Dash', 'dashboard', 'pending', 1, 1, 1)",
            [&w.standard.id],
        )
        .unwrap();
    });
    let with_art = prompt(&w.app, &w.standard);
    assert!(with_art.contains("## Showing your work for review"));
    assert!(with_art.contains("## Live dashboards"));
    assert!(with_art.contains("## Comments on your boards"));

    // Contextually injects routines & event triggers once the Bot has a routine.
    w.app.db.with(|c| {
        c.execute(
            "INSERT INTO routines (id, bot_id, name, cron, instruction, enabled, created_at) VALUES ('r1', ?, 'Check', '0 9 * * *', 'check inbox', 1, 1)",
            [&w.standard.id],
        )
        .unwrap();
    });
    let with_routine = prompt(&w.app, &w.standard);
    assert!(with_routine.contains("## Routines"));
    assert!(with_routine.contains("## Event triggers"));
}
