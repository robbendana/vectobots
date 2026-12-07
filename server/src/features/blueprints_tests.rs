//! Tests for portable Bot blueprint export/import and zero-secret scrubbing (`blueprints.rs`).

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::sync::Arc;
use std::time::Duration;

fn test_world() -> (Arc<App>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("blueprint-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let app = App::new(
        db,
        Config {
            data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(),
            bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24),
            run_timeout: Duration::from_secs(5), default_harness: "claude".into(),
        },
        None,
    );
    (app, dir)
}

#[tokio::test]
async fn blueprint_export_scrubs_secrets_and_roundtrips_with_paused_routines() {
    let (app, dir) = test_world();
    let src = app.db.create_bot_on("Inbox Ops", "#3b82f6", "visor", "claude", None, None, true);
    app.init_bot_files(&src);
    lanes::write_soul(&app, &src.id, "task-manager uses sk-live1234567890abcdef and bearer tok_987654321 and github_pat_secret1234").unwrap();
    lanes::save_profile(&app, &src.id, &lanes::Profile {
        title: "Inbox lead".into(), owns: "Client triage with ghp_secret12345678".into(), ..Default::default()
    });
    let _ = app.db.add_routine(&src.id, "Morning triage", "0 9 * * 1-5", "Check mail cleanly; never send.");
    app.db.add_bot_message(&src.id, "PRIVATE_CHAT_HISTORY_DO_NOT_EXPORT", None, false, None, None);
    app.db.with(|c| {
        c.execute(
            "INSERT INTO workflow_bridges (id, name, platform, bot_id, hmac_key, callback_allowlist, require_approval, enabled, created_at) VALUES ('b1', 'n8n flow', 'n8n', ?, 'whsec_verysecret123456', 'hooks.n8n.example', 1, 1, 1)",
            [&src.id],
        ).unwrap();
    });

    let bp = build_blueprint(&app, &src.id).unwrap();
    let serialized = serde_json::to_string(&bp).unwrap();
    assert!(serialized.contains("task-manager"), "ordinary hyphenated word must not be corrupted");
    assert!(!serialized.contains("sk-live1234567890abcdef"));
    assert!(!serialized.contains("ghp_secret12345678"));
    assert!(!serialized.contains("tok_987654321"));
    assert!(!serialized.contains("github_pat_secret1234"));
    assert!(!serialized.contains("whsec_verysecret123456"));
    assert!(!serialized.contains("hooks.n8n.example"));
    assert!(!serialized.contains("PRIVATE_CHAT_HISTORY_DO_NOT_EXPORT"));
    assert!(serialized.contains("[REDACTED]"));

    // Inject bogus secrets/memory and both valid "block" and legacy alias "deny" rules; "allow" must be skipped.
    let mut poisoned = bp.clone();
    poisoned["secrets"] = json!({ "API_KEY": "sk-injected12345678" });
    poisoned["memory"] = json!("PRIVATE_INJECTED");
    poisoned["rules"] = json!([
        { "kind": "delete", "target": "*", "decision": "block", "note": "Never delete" },
        { "kind": "shell_risky", "target": "rm*", "decision": "deny", "note": "Legacy deny maps to block" },
        { "kind": "send_message", "target": "*", "decision": "allow", "note": "Must be dropped" }
    ]);
    let (code, Json(res)) = import_blueprint(State(app.clone()), Extension(Caller::User), Json(poisoned)).await.unwrap();
    assert_eq!(code, StatusCode::CREATED);
    let cloned_id = res["bot"]["id"].as_str().unwrap();
    let cloned_bot = app.db.bot(cloned_id).unwrap();
    assert_ne!(cloned_id, src.id);
    assert_eq!(res["imported"]["routines"], 1);
    assert_eq!(res["imported"]["rules"], 2);
    let cloned_routines = app.db.routines(Some(cloned_id));
    assert_eq!(cloned_routines.len(), 1);
    assert!(!cloned_routines[0].enabled, "imported routines must start paused");
    assert!(
        super::super::rules::precheck(&app, &cloned_bot, "Bash", &json!({ "command": "rm -rf /tmp/demo" })).is_err(),
        "imported block rule must block destructive shell calls, never auto-allow"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn starter_blueprints_contain_zero_real_secrets() {
    let Json(res) = starter_blueprints(Extension(Caller::User)).await.unwrap();
    let arr = res["starters"].as_array().unwrap();
    assert_eq!(arr.len(), 3);
    let text = res.to_string();
    assert!(text.contains("<YOUR_SUPERBOT_URL>") && text.contains("<BRIDGE_SECRET>"));
    assert!(!text.contains("tail") && !text.contains("ghp_"));
}
