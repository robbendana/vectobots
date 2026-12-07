//! Tests for R8.1 Structured Living Memory (`living_memory.rs`).

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::path::PathBuf;
use std::time::Duration;

fn test_world() -> (std::sync::Arc<App>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("living-mem-test-{}-{}", std::process::id(), crate::short_id()));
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
async fn creates_mirrors_updates_deactivates_recall_and_blocks_bot_tampering() {
    let (app, dir) = test_world();
    let bot_a = app.db.create_bot_on("Chief", "#3b82f6", "visor", "claude", None, None, true);
    let bot_b = app.db.create_bot_on("Scout", "#10b981", "visor", "claude", None, None, false);

    // 1. Reject secrets in summary and notionPageId.
    assert!(create_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "kind": "decision", "title": "API Auth", "summary": "Use token: sk-abcdefghijklmnopqrstuvwxyz1234" })),
    ).await.is_err());
    assert!(create_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "kind": "decision", "title": "Clean", "summary": "Ok", "notionPageId": "sk-abcdefghijklmnopqrstuvwxyz1234" })),
    ).await.is_err());

    // 2. Owner creates active Decision Record -> mirrored to Vault + active in Recall.
    let Json(created) = create_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({
            "kind": "decision",
            "title": "PostgreSQL Over SQLite For SaaS",
            "summary": "Keep SQLite for single-owner mode and isolate SaaS tenants separately.",
            "rationale": "Preserves backup simplicity while keeping multi-tenant isolation clean.",
            "tags": ["architecture", "db"],
            "relatedEntities": ["SuperBot"]
        })),
    ).await.unwrap();
    assert_eq!(created["ok"], true);
    let rec = &created["record"];
    assert_eq!(rec["revision"], 1);
    assert_eq!(rec["vaultPath"], "Projects/Decisions/postgresql-over-sqlite-for-saas.md");
    let md_path = notes::vault_dir(&app).join("Projects/Decisions/postgresql-over-sqlite-for-saas.md");
    let md = std::fs::read_to_string(&md_path).unwrap();
    assert!(md.contains("status: active") && md.contains("## Rationale"));

    let active_cards: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM mem_cards WHERE origin = 'living_memory' AND status = 'active'", [], |r| r.get(0)).unwrap());
    assert_eq!(active_cards, 1);

    // 3. Cross-kind slug collision rejected with 409 Conflict.
    let cross_kind = create_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "kind": "entity", "title": "PostgreSQL Over SQLite For SaaS", "summary": "Same slug, wrong kind." })),
    ).await.unwrap_err();
    assert_eq!(cross_kind.0, StatusCode::CONFLICT);

    // 4. Bot cannot overwrite owner records (403 Forbidden), and Bot A decisions do not inject into Bot B's prompt.
    let bot_overwrite = bot_create_api(
        State(app.clone()),
        Json(json!({ "from": bot_a.id, "kind": "decision", "title": "PostgreSQL Over SQLite For SaaS", "summary": "Hijack!" })),
    ).await.unwrap_err();
    assert_eq!(bot_overwrite.0, StatusCode::FORBIDDEN);

    let _ = bot_create_api(
        State(app.clone()),
        Json(json!({ "from": bot_a.id, "kind": "decision", "title": "Bot A Private Rule", "summary": "Scoped to Bot A." })),
    ).await.unwrap();
    let cross_bot = bot_create_api(
        State(app.clone()),
        Json(json!({ "from": bot_b.id, "kind": "decision", "title": "Bot A Private Rule", "summary": "Hijack from Bot B!" })),
    ).await.unwrap_err();
    assert_eq!(cross_bot.0, StatusCode::FORBIDDEN);
    assert!(F.prompt(&app, &bot_a).unwrap().contains("Bot A Private Rule"));
    assert!(!F.prompt(&app, &bot_b).unwrap().contains("Bot A Private Rule"));

    // 5. Archiving/superseding deactivates the corresponding Recall card so it drops out of active Recall & prompts.
    let id = rec["id"].as_i64().unwrap();
    let Json(updated) = update_api(
        State(app.clone()), Extension(Caller::User), UrlPath(id),
        Json(json!({ "status": "superseded", "summary": "Superseded after R8 review." })),
    ).await.unwrap();
    assert_eq!(updated["record"]["revision"], 2);
    assert_eq!(updated["record"]["status"], "superseded");
    let remaining_cards: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM mem_cards WHERE origin = 'living_memory' AND status = 'active'", [], |r| r.get(0)).unwrap());
    assert_eq!(remaining_cards, 1, "Only Bot A's active record should remain active in Recall");

    let _ = std::fs::remove_dir_all(&dir);
}
