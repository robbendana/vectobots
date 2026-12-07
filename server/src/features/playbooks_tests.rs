//! Integration tests for R8.2 Self-Improving Playbooks (`playbooks.rs`).

use super::*;
use crate::db::Db;
use crate::features::notes;
use crate::runner::Config;
use std::time::Duration;

fn test_world() -> (std::sync::Arc<App>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("playbooks-test-{}-{}", std::process::id(), crate::short_id()));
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
async fn repeated_owner_edits_propose_5_line_card_enforce_owner_only_and_promote_or_undo() {
    let (app, dir) = test_world();
    let bot = app.db.create_bot_on("Writer", "#3b82f6", "visor", "claude", None, None, false);

    // 1. Secret edit and secret topic rejected.
    assert!(correction_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "botId": bot.id, "before": "hello", "after": "password: secretvalue123" })),
    ).await.is_err());
    assert!(correction_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({ "botId": bot.id, "before": "hello", "after": "hi", "topic": "token: sk-secretvalue1234567890" })),
    ).await.is_err());

    // 2. First edit does NOT surface a Playbook proposal yet.
    let Json(r1) = correction_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({
            "botId": bot.id,
            "before": "Dear Sir or Madam, I hope this email finds you well and I wanted to follow up at length on everything.",
            "after": "Hi, quick follow-up."
        })),
    ).await.unwrap();
    assert!(r1["proposal"].is_null());

    // 3. Second matching edit surfaces concise 5-line Playbook proposal card in Today.
    let Json(r2) = correction_api(
        State(app.clone()), Extension(Caller::User),
        Json(json!({
            "botId": bot.id,
            "before": "I am writing to reach out regarding our upcoming meeting and provide extensive background context here.",
            "after": "Quick note on Friday."
        })),
    ).await.unwrap();
    let prop = &r2["proposal"];
    assert_eq!(prop["status"], "proposed");
    let rule_id = prop["id"].as_i64().unwrap();
    let mid = prop["cardMessageId"].as_i64().unwrap();

    let msg = app.db.message(mid).unwrap();
    let q = msg.question.as_ref().unwrap();
    assert_eq!(q["playbook"], true);
    let lines: Vec<_> = q["detail"].as_str().unwrap().lines().collect();
    assert_eq!(lines.len(), 5, "Playbook proposal card detail must be concisely 5 lines");
    assert!(F.prompt(&app, &bot).is_none(), "Rule must not inject before owner promotion");

    // 4. Bot CANNOT self-promote via user_message (403); User answer promotes cleanly without queueing an LLM run!
    let bot_err = app.user_message(&bot.id, "Promote rule", Some((mid, Some(0))), false).unwrap_err();
    assert_eq!(bot_err.0, 403);

    let reply = app.user_message(&bot.id, "Promote rule", Some((mid, Some(0))), true).unwrap();
    assert_eq!(reply.status.as_deref(), Some("done"), "Promoting via Today card must not queue a paid LLM run");
    // Double-answer is rejected cleanly (409 Conflict).
    assert_eq!(app.user_message(&bot.id, "Promote rule", Some((mid, Some(0))), true).unwrap_err().0, 409);

    let prompt = F.prompt(&app, &bot).expect("Promoted Playbook rule must inject into Bot prompt");
    assert!(prompt.contains("concise") || prompt.contains("Keep drafts"));
    let md_path = notes::vault_dir(&app).join(format!("Bots/{}/Playbook.md", notes::folder_of(&app, &bot)));
    assert!(md_path.exists());

    // 5. Undo removes rule cleanly from prompt, updates Playbook.md, and keeps historical q["picked"] == 0.
    let Json(undone) = undo_api(State(app.clone()), Extension(Caller::User), UrlPath(rule_id)).await.unwrap();
    assert_eq!(undone["rule"]["status"], "undone");
    assert!(F.prompt(&app, &bot).is_none());
    let q_after = app.db.message(mid).unwrap().question.unwrap();
    assert_eq!(q_after["picked"], 0, "Undo must preserve historical Promote pick on Today card");
    let md_after = std::fs::read_to_string(&md_path).unwrap();
    assert!(md_after.contains("No active Playbook rules yet."));

    let _ = std::fs::remove_dir_all(&dir);
}
