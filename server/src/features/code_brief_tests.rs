//! Structured task briefs, redacted test log submission, and concise chat summaries (R3.2 + R3.3).

use super::super::{code, code_build, code_env, code_heal::tests::pretend, code_hood::tests::*, code_tools};
use super::*;
use rusqlite::Connection;
use serde_json::json;

#[tokio::test]
async fn structured_brief_replaces_long_chat_handoff_and_captures_worktree_diff_with_redaction() {
    let (w, id, repo) = world("brief_flow", true).await;
    let lia = team_bot(&w, "Lia", &["lead"]);
    let bea = team_bot(&w, "Bea", &["builder"]);
    let rex = team_bot(&w, "Rex", &["reviewer"]);
    let gid = groups::create_chat(&w.app, "Site team", &[bea.clone(), lia.clone(), rex.clone()], &lia, 5.0).unwrap();
    Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("UPDATE vc_projects SET group_id = ? WHERE id = 'p1'", [&gid]).unwrap();
    // Seed a remote origin ref so base_ref computes exact committed worktree diff.
    let up = w.dir.join("up.git");
    sh(&w.dir, &["init", "--quiet", "--bare", "-b", "main", "up.git"]);
    sh(&repo, &["remote", "add", "origin", up.to_str().unwrap()]);
    sh(&repo, &["push", "--quiet", "origin", "main"]);

    let long_goal = "Build responsive pricing matrix with monthly and annual billing toggle plus accessible keyboard navigation across cards and clean mobile stacking.";
    let opened = open_api(
        st(&w),
        bot(),
        pid(&id),
        Json(json!({
            "from": lia,
            "task_id": "pricing-ui",
            "goal": long_goal,
            "scope": ["index.html", "styles.css"],
            "acceptance_checks": ["No horizontal overflow at 390px", "Keyboard toggle works"],
            "risk_tier": "medium",
        })),
    )
    .await
    .unwrap()
    .0;
    let brief = &opened["brief"];
    assert_eq!(brief["task_id"], "pricing-ui");
    assert_eq!(brief["worktree_branch"], "worktree/pricing-ui");
    assert_eq!(brief["goal"], long_goal);
    assert_eq!(brief["scope"].as_array().unwrap().len(), 2);
    assert_eq!(brief["acceptance_checks"].as_array().unwrap().len(), 2);

    // Builder edits & commits inside isolated worktree for this brief.
    code_build::write(st(&w), bot(), pid(&id), Json(json!({ "from": bea, "task_id": "pricing-ui", "path": "index.html", "text": "<main><h1>Pricing</h1></main>\n" })))
        .await
        .unwrap();
    let cm = code_build::commit(st(&w), bot(), pid(&id), Json(json!({ "from": bea, "task_id": "pricing-ui", "message": "Add pricing page" }))).await.unwrap().0;
    let sha = cm["sha"].as_str().unwrap().to_string();

    // Builder submits result with logs containing a token secret + preview URL.
    let sub = submit_api(
        st(&w),
        bot(),
        axum::extract::Path((id.clone(), "pricing-ui".into())),
        Json(json!({
            "from": bea,
            "checks_passed": true,
            "preview_url": "https://preview.example.com/pricing-ui",
            "test_logs": "PASS 14 tests\nleaked token: ghp_1234567890abcdefghijklmnop",
        })),
    )
    .await
    .unwrap()
    .0;
    let b = &sub["brief"];
    assert_eq!(b["status"], "ready");
    assert_eq!(b["commit_sha"], sha);
    assert_eq!(b["preview_url"], "https://preview.example.com/pricing-ui");
    assert_eq!(b["reviewer_bot"], "", "medium risk + passing checks stays lean without AI reviewer");
    assert!(b["diff_summary"].as_str().unwrap().contains("1 file"), "{b}");
    assert_eq!(b["files_changed"][0]["path"], "index.html");
    assert!(!b["test_logs"].as_str().unwrap().contains("ghp_1234567890"), "{b}");
    assert!(b["test_logs"].as_str().unwrap().contains("***"), "{b}");

    // Group chat stayed concise & readable (<= 40 words per system summary card) while full detail stayed in vc_task_briefs.
    let msgs: Vec<String> = w.app.db.with(|c| {
        let mut st = c.prepare("SELECT text FROM group_messages WHERE group_id = ? AND kind = 'system' ORDER BY id").unwrap();
        st.query_map([&gid], |r| r.get::<_, String>(0)).unwrap().flatten().collect()
    });
    assert_eq!(msgs.len(), 2);
    for m in &msgs {
        assert!(m.split_whitespace().count() <= 40, "chat message must stay concise: {m}");
    }
    cleanup(&w);
}

#[tokio::test]
async fn high_risk_or_sensitive_diff_escalates_and_validation_rejects_bad_inputs() {
    let (w, id, _) = world("brief_esc", true).await;
    let lia = team_bot(&w, "Lia", &["lead"]);
    let bea = team_bot(&w, "Bea", &["builder"]);
    let rex = team_bot(&w, "Rex", &["reviewer"]);
    let other = team_bot(&w, "Out", &[]);

    // Non-team Bot cannot open a brief; invalid risk tier and bad preview URL are rejected.
    assert!(open_api(st(&w), bot(), pid(&id), Json(json!({ "from": other, "goal": "x" }))).await.is_err());
    assert!(open_api(st(&w), bot(), pid(&id), Json(json!({ "from": lia, "goal": "x", "risk_tier": "extreme" }))).await.is_err());

    open_api(st(&w), bot(), pid(&id), Json(json!({ "from": lia, "task_id": "auth-fix", "goal": "Tighten auth check", "risk_tier": "high" }))).await.unwrap();
    assert!(submit_api(st(&w), bot(), axum::extract::Path((id.clone(), "auth-fix".into())), Json(json!({ "from": bea, "checks_passed": true, "preview_url": "javascript:alert(1)" }))).await.is_err());

    let res = submit_api(st(&w), bot(), axum::extract::Path((id.clone(), "auth-fix".into())), Json(json!({ "from": bea, "checks_passed": true, "test_logs": "ok" }))).await.unwrap().0;
    assert_eq!(res["brief"]["status"], "needs_review");
    assert_eq!(res["brief"]["reviewer_bot"], rex);
    assert!(res["brief"]["escalation_reason"].as_str().unwrap().contains("high-risk"));
    // Fresh isolated Reviewer session (role=huddle, kind=code_review) is recorded without group chat history.
    let rev_msgs: Vec<(String, Option<String>, String)> = w.app.db.with(|c| {
        let mut st = c.prepare("SELECT role, kind, for_bot FROM messages WHERE bot_id = ?").unwrap();
        st.query_map([&rex], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().flatten().collect()
    });
    assert_eq!(rev_msgs.len(), 1);
    assert_eq!((rev_msgs[0].0.as_str(), rev_msgs[0].1.as_deref()), ("huddle", Some("code_review")));
    assert!(rev_msgs[0].2.contains("Isolated VectoCode review") && rev_msgs[0].2.contains("auth-fix"));
    cleanup(&w);
}

#[tokio::test]
async fn r3_end_to_end_worktree_brief_checks_preview_approve_and_verified_main_sha() {
    let (w, id, _) = world("r3_e2e", false).await;
    let p = pretend(&w, Some(("index.html", "<h1>Old</h1>\n"))).await;
    hood::ctx_make(&w.app, &id).await.unwrap();
    // Lean default team: 1 Lead + 1 Builder (no separate Reviewer Bot on roster).
    let lia = team_bot(&w, "Lia", &["lead"]);
    let bea = team_bot(&w, "Bea", &["builder"]);

    // 1) Lead opens structured medium-risk brief -> lean team mode, creates isolated worktree.
    let opened = open_api(
        st(&w),
        bot(),
        pid(&id),
        Json(json!({
            "from": lia,
            "task_id": "r3-flow",
            "goal": "Update landing headline cleanly",
            "scope": ["index.html"],
            "acceptance_checks": ["Clean git diff --check", "No secrets"],
            "risk_tier": "medium",
        })),
    )
    .await
    .unwrap()
    .0;
    assert_eq!(opened["team_mode"], "lean");

    // 2) Builder writes & commits inside isolated worktree (repo/ remains clean on main).
    code_build::write(st(&w), bot(), pid(&id), Json(json!({ "from": bea, "task_id": "r3-flow", "path": "index.html", "text": "<h1>New R3 Live</h1>\n" }))).await.unwrap();
    let cm = code_build::commit(st(&w), bot(), pid(&id), Json(json!({ "from": bea, "task_id": "r3-flow", "message": "Ship headline" }))).await.unwrap().0;
    let sha = cm["sha"].as_str().unwrap().to_string();

    // 3) Free automated checks run & pass without waking any AI Reviewer.
    let chk = check_api(st(&w), bot(), axum::extract::Path((id.clone(), "r3-flow".into())), Json(json!({ "from": bea }))).await.unwrap().0;
    assert_eq!((chk["checks_passed"].as_bool(), chk["team_mode"].as_str(), chk["brief"]["status"].as_str()), (Some(true), Some("lean"), Some("ready")));

    // 4) Preview endpoint renders static bundle cleanly.
    let prev = code::preview_get(st(&w), user(), pid(&id)).await.unwrap().0;
    assert_eq!(prev["kind"], "static");
    assert!(prev["url"].as_str().unwrap().ends_with("/preview/files/index.html"), "{prev}");

    // 5) Owner approves the change card, then Builder proposes the deploy card (lean brief passes without separate Reviewer Bot) and Owner taps Approve.
    let change_card = code_tools::propose(
        st(&w),
        bot(),
        pid(&id),
        Json(json!({ "from": bea, "kind": "change", "title": "Approve r3-flow headline update", "summary": chk["brief"]["diff_summary"] })),
    )
    .await
    .unwrap()
    .0;
    code::approve(st(&w), user(), axum::extract::Path(change_card["id"].as_str().unwrap().into()), axum::body::Bytes::from_static(b"{}")).await.unwrap();

    let card = code_tools::propose(
        st(&w),
        bot(),
        pid(&id),
        Json(json!({
            "from": bea,
            "kind": "deploy",
            "title": "Deploy r3-flow to GitHub",
            "action": { "type": "deploy", "args": { "target": "github", "task_id": "r3-flow" } },
        })),
    )
    .await
    .unwrap()
    .0;
    let did = card["id"].as_str().unwrap().to_string();
    let approved = code::approve(st(&w), user(), axum::extract::Path(did), axum::body::Bytes::from_static(b"{}")).await.unwrap().0;
    assert_eq!(approved["status"], "approved");

    // 6) Exact commit verified on GitHub main with receipt matching pushed SHA.
    assert_eq!(p.gh_main(), sha);
    let hist = code_env::history(&w.app, &id);
    assert_eq!(hist[0]["status"], "done");
    assert!(hist[0]["url"].as_str().unwrap().ends_with(&sha), "{hist:?}");
    cleanup(&w);
}
