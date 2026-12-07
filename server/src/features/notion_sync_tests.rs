//! Integration tests for R8.1 Safe Index-First Two-Way Notion Sync (`notion_sync.rs`).

use super::*;
use crate::db::Db;
use crate::runner::Config;
use axum::extract::Path as UrlPath;
use axum::http::StatusCode;
use std::time::Duration;

fn test_world() -> (std::sync::Arc<App>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("notion-sync-test-{}-{}", std::process::id(), crate::short_id()));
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
async fn enforces_index_first_and_atomic_batch_conflict_gates_plus_real_today_card_flow() {
    let (app, dir) = test_world();
    let bot = app.db.create_bot_on("Chief", "#3b82f6", "visor", "claude", None, None, true);

    // 1. Proposing without any Index page fails closed; zero-Index manual subpage apply fails 409.
    assert!(propose_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "pages": [{ "pageId": "sub1", "role": "subpage", "title": "Decision A", "content": "Hello" }] })),
    ).await.is_err());

    let Json(zero_idx) = propose_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "pages": [
            { "pageId": "idx-1", "role": "index", "title": "Org Shared Memory Index", "content": "# Index v1" },
            { "pageId": "sub-1", "role": "subpage", "title": "Decision Alpha", "content": "# Decision Alpha\nv1", "localSlug": "decision-alpha" }
        ] })),
    ).await.unwrap();
    let z_ops: Vec<i64> = zero_idx["opIds"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();

    // Rejecting Index step must keep blocking subpage step (409 Conflict).
    let _ = apply::reject_op_api(State(app.clone()), Extension(Caller::User), UrlPath(z_ops[0])).await.unwrap();
    let blocked_after_reject = apply::apply_op_api(State(app.clone()), Extension(Caller::User), UrlPath(z_ops[1]), None).await.unwrap_err();
    assert_eq!(blocked_after_reject.0, StatusCode::CONFLICT);
    let _ = apply::reject_op_api(State(app.clone()), Extension(Caller::User), UrlPath(z_ops[1])).await.unwrap();

    // 2. Pull Index + subpage snapshots, create Living Memory record, propose batch, and answer via real Today user_message.
    let _ = pull_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "pages": [
            { "pageId": "idx-1", "role": "index", "title": "Org Shared Memory Index", "content": "# Index\n- Sub 1" },
            { "pageId": "sub-1", "role": "subpage", "title": "Decision Alpha", "content": "# Decision Alpha\nv1", "localSlug": "decision-alpha" }
        ] })),
    ).await.unwrap();
    let _ = living_memory::upsert_record(&app, &json!({
        "kind": "decision", "title": "Decision Alpha", "summary": "Approved v2 design.", "notionPageId": "sub-1"
    }), None).unwrap();

    let Json(proposed) = propose_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "indexPageId": "idx-1", "recordSlugs": ["decision-alpha"], "indexSummary": "Index with Decision Alpha v2" })),
    ).await.unwrap();
    let batch_id = proposed["batchId"].as_str().unwrap().to_string();
    let op_ids: Vec<i64> = proposed["opIds"].as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect();

    // Bot cannot answer its own approval card (403); User answering via app.user_message succeeds cleanly (Index then subpage).
    let card_mid: i64 = app.db.with(|c| c.query_row("SELECT card_message_id FROM notion_sync_ops WHERE batch_id = ? LIMIT 1", [&batch_id], |r| r.get(0)).unwrap());
    assert_eq!(app.user_message(&bot.id, "Approve sync", Some((card_mid, Some(0))), false).unwrap_err().0, 403);
    assert!(app.user_message(&bot.id, "Approve sync", Some((card_mid, Some(0))), true).is_ok());

    let log_roles: Vec<String> = app.db.with(|c| {
        let mut s = c.prepare("SELECT role FROM notion_sync_log WHERE action = 'apply' AND outcome = 'ok' ORDER BY id ASC").unwrap();
        s.query_map([], |r| r.get(0)).unwrap().flatten().collect()
    });
    assert_eq!(log_roles, vec!["index", "subpage"]);
    let _ = op_ids;

    // 3. Batch pre-flight conflict gate + empty base_hash overwrite guard: remote drift on sub-1 prevents Index from half-applying!
    let idx_hash_before: String = app.db.with(|c| c.query_row("SELECT remote_hash FROM notion_sync_pages WHERE page_id = 'idx-1'", [], |r| r.get(0)).unwrap());
    let Json(b2) = propose_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "indexPageId": "idx-1", "pages": [{ "pageId": "sub-1", "role": "subpage", "title": "Decision Alpha", "content": "# Decision Alpha\nLocal v3" }] })),
    ).await.unwrap();
    let drifted_hash = sha256_hex("External Notion Edit");
    app.db.with(|c| c.execute("UPDATE notion_sync_pages SET remote_hash = ? WHERE page_id = 'sub-1'", [&drifted_hash]).unwrap());

    let conflict_err = apply::approve_batch_api(State(app.clone()), Extension(Caller::User), UrlPath(b2["batchId"].as_str().unwrap().to_string())).await.unwrap_err();
    assert_eq!(conflict_err.0, StatusCode::CONFLICT);
    let idx_hash_after: String = app.db.with(|c| c.query_row("SELECT remote_hash FROM notion_sync_pages WHERE page_id = 'idx-1'", [], |r| r.get(0)).unwrap());
    assert_eq!(idx_hash_before, idx_hash_after, "Batch pre-flight must prevent partial Index mutation on subpage conflict");
    let sub_hash_after: String = app.db.with(|c| c.query_row("SELECT remote_hash FROM notion_sync_pages WHERE page_id = 'sub-1'", [], |r| r.get(0)).unwrap());
    assert_eq!(sub_hash_after, drifted_hash);

    // 4. Empty base_hash overwrite guard: stage new page ID, then pull same ID before apply -> 409 Conflict!
    let Json(b3) = propose_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "indexPageId": "idx-1", "pages": [{ "pageId": "brand-new", "role": "subpage", "title": "New", "content": "Local content" }] })),
    ).await.unwrap();
    let _ = pull_api(State(app.clone()), Extension(Caller::User), Json(json!({ "pages": [{ "pageId": "brand-new", "role": "subpage", "title": "New", "content": "Existing remote" }] }))).await.unwrap();
    let empty_base_err = apply::approve_batch_api(State(app.clone()), Extension(Caller::User), UrlPath(b3["batchId"].as_str().unwrap().to_string())).await.unwrap_err();
    assert_eq!(empty_base_err.0, StatusCode::CONFLICT);

    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn pull_preserves_dirty_local_redacts_secret_titles_and_resolves_conflicts_both_ways() {
    let (app, dir) = test_world();
    let bot = app.db.create_bot_on("Chief", "#3b82f6", "visor", "claude", None, None, true);

    // Secret title MUST be redacted from notion_sync_log.detail!
    let Json(sec_res) = pull_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "pages": [
            { "pageId": "idx-1", "role": "index", "title": "Index", "content": "Base Index" },
            { "pageId": "sub-1", "role": "subpage", "title": "Sub 1", "content": "Base Sub" },
            { "pageId": "sec-1", "role": "subpage", "title": "token: sk-secretvalue1234567890", "content": "harmless body" }
        ] })),
    ).await.unwrap();
    assert_eq!(sec_res["skippedSecrets"], 1);
    let sec_log: String = app.db.with(|c| c.query_row("SELECT detail FROM notion_sync_log WHERE page_id = 'sec-1'", [], |r| r.get(0)).unwrap());
    assert!(!sec_log.contains("sk-secretvalue"), "Secret title must never appear in audit log");

    // Local dirty preserved on unchanged remote pull, then conflict triggers on changed remote pull.
    app.db.with(|c| c.execute("UPDATE notion_sync_pages SET local_hash = 'dirty-v2' WHERE page_id = 'sub-1'", []).unwrap());
    let _ = pull_api(State(app.clone()), Extension(Caller::User), Json(json!({ "pages": [{ "pageId": "sub-1", "role": "subpage", "title": "Sub 1", "content": "Base Sub" }] }))).await.unwrap();
    let (lhash, status): (String, String) = app.db.with(|c| c.query_row("SELECT local_hash, status FROM notion_sync_pages WHERE page_id = 'sub-1'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap());
    assert_eq!((lhash.as_str(), status.as_str()), ("dirty-v2", "local_dirty"));

    let Json(c_res) = pull_api(State(app.clone()), Extension(Caller::User), Json(json!({ "pages": [{ "pageId": "sub-1", "role": "subpage", "title": "Sub 1", "content": "Remote Modified v2" }] }))).await.unwrap();
    assert_eq!(c_res["conflicts"], json!(["sub-1"]));

    // Answer conflict card option 0 ("Keep local (queue sync)") via app.user_message -> stages pending Index-first batch!
    let mid1: i64 = app.db.with(|c| c.query_row("SELECT MAX(id) FROM messages WHERE bot_id = ? AND question LIKE '%notionConflictPage%'", [&bot.id], |r| r.get(0)).unwrap());
    assert!(app.user_message(&bot.id, "Keep local (queue sync)", Some((mid1, Some(0))), true).is_ok());
    let queued_ops: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM notion_sync_ops WHERE status = 'pending'", [], |r| r.get(0)).unwrap());
    assert!(queued_ops >= 2, "Keep local must queue Index + page sync batch");

    // Trigger conflict on idx-1 and answer option 1 ("Keep Notion") via app.user_message -> writes Vault mirror & marks synced.
    app.db.with(|c| c.execute("UPDATE notion_sync_pages SET local_hash = 'dirty-idx' WHERE page_id = 'idx-1'", []).unwrap());
    let _ = pull_api(State(app.clone()), Extension(Caller::User), Json(json!({ "pages": [{ "pageId": "idx-1", "role": "index", "title": "Index", "content": "Remote Index Winners" }] }))).await.unwrap();
    let mid2: i64 = app.db.with(|c| c.query_row("SELECT MAX(id) FROM messages WHERE bot_id = ? AND question LIKE '%idx-1%'", [&bot.id], |r| r.get(0)).unwrap());
    assert!(app.user_message(&bot.id, "Keep Notion", Some((mid2, Some(1))), true).is_ok());
    let idx_status: String = app.db.with(|c| c.query_row("SELECT status FROM notion_sync_pages WHERE page_id = 'idx-1'", [], |r| r.get(0)).unwrap());
    assert_eq!(idx_status, "synced");

    let _ = std::fs::remove_dir_all(&dir);
}
