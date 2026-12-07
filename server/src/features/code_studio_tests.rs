//! Parallel worktree orchestration, scope/conflict checks, security audit, visual card deploy & rollback tests (R9).

use super::super::code_build;
use super::super::code_heal::tests::pretend;
use super::super::code_hood::tests::*;
use super::super::code_tools;
use super::*;
use rusqlite::Connection;
use serde_json::json;

static ENV_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

const STUB_SCRIPT: &str = "const fs=require('fs'),p=require('path');const a=process.argv;const o=a[a.indexOf('--out-dir')+1];fs.mkdirSync(o,{recursive:true});for(const f of['before-desktop.png','after-desktop.png','before-phone.png','after-phone.png'])fs.writeFileSync(p.join(o,f),Buffer.from([137,80,78,71,13,10,26,10]));console.log(JSON.stringify({ok:true,mode:'playwright',shots:['before-desktop.png','after-desktop.png','before-phone.png','after-phone.png'],axe:{desktop:{critical:0,serious:0,moderate:0,minor:0},phone:{critical:0,serious:0,moderate:0,minor:0},blocking:0,total:0,passed:true}}));";

async fn wt_write(w: &W, id: &str, bot: &str, task: &str, path: &str, text: &str) -> Result<Json<Value>, ApiError> {
    code_build::write(st(w), super::super::code_hood::tests::bot(), pid(id), Json(json!({ "from": bot, "task_id": task, "path": path, "text": text }))).await
}

async fn wt_commit(w: &W, id: &str, bot: &str, task: &str, msg: &str) -> Result<Json<Value>, ApiError> {
    code_build::commit(st(w), super::super::code_hood::tests::bot(), pid(id), Json(json!({ "from": bot, "task_id": task, "message": msg }))).await
}

async fn run_qa_with_stub(w: &W, id: &str, rid: &str, actor: &str) -> Result<Value, ApiError> {
    let _g = ENV_LOCK.lock().await;
    let stub = w.dir.join("stub-visual-qa.js");
    std::fs::write(&stub, STUB_SCRIPT).unwrap();
    let prev = std::env::var_os("STUDIO_QA_SCRIPT");
    unsafe { std::env::set_var("STUDIO_QA_SCRIPT", &stub); }
    let res = qa::qa_api(st(w), super::super::code_hood::tests::bot(), UrlPath((id.to_string(), rid.to_string())), Json(json!({ "from": actor }))).await.map(|j| j.0);
    match prev {
        Some(v) => unsafe { std::env::set_var("STUDIO_QA_SCRIPT", v) },
        None => unsafe { std::env::remove_var("STUDIO_QA_SCRIPT") },
    }
    res
}

#[test]
fn scope_overlap_and_path_validation() {
    assert_eq!(norm_scope_path("./web/app.js").unwrap(), "web/app.js");
    assert!(norm_scope_path("../etc/passwd").is_err());
    assert!(norm_scope_path("/abs/path.js").is_err());
    assert!(norm_scope_path(".git/config").is_err());
    assert!(paths_overlap("web/styles.css", "web/styles.css"));
    assert!(paths_overlap("web", "web/styles.css"));
    assert!(!paths_overlap("web/styles.css", "web/index.html"));
    assert!(code_worktree::validate_user_task_id("studio-run-1234").is_err());
    assert!(code_worktree::validate_user_task_id("STUDIO-x").is_err());
    assert!(code_worktree::validate_user_task_id("hero-html").is_ok());
}

#[tokio::test]
async fn studio_parallel_worktrees_integrate_audit_deploy_and_rollback() {
    let (w, id, _) = world("studio_flow", false).await;
    let p = pretend(&w, Some(("index.html", "<!doctype html><html><body><h1>Before</h1></body></html>\n"))).await;
    hood::ctx_make(&w.app, &id).await.unwrap();
    let repo = p.copy.clone();
    let lead = team_bot(&w, "Lea", &["lead"]);
    let builder = team_bot(&w, "Bea", &["builder"]);
    let _rev = team_bot(&w, "Rex", &["reviewer"]);
    let orig_main = p.gh_main();

    // 1. Overlapping scopes and reserved studio-* task IDs are refused.
    let overlap = create_api(
        st(&w), super::super::code_hood::tests::bot(), pid(&id),
        Json(json!({
            "from": lead, "title": "Bad overlap", "goal": "Test conflict",
            "tasks": [
                { "task_id": "t-a", "goal": "Update web", "scope": ["web"] },
                { "task_id": "t-b", "goal": "Update css", "scope": ["web/styles.css"] }
            ]
        })),
    ).await.unwrap_err();
    assert_eq!(overlap.0, StatusCode::CONFLICT);
    let reserved = create_api(
        st(&w), super::super::code_hood::tests::bot(), pid(&id),
        Json(json!({
            "from": lead, "title": "Reserved id", "goal": "Reject studio-*",
            "tasks": [
                { "task_id": "studio-hijack", "goal": "A", "scope": ["a.js"] },
                { "task_id": "ok-b", "goal": "B", "scope": ["b.js"] }
            ]
        })),
    ).await.unwrap_err();
    assert_eq!(reserved.0, StatusCode::BAD_REQUEST);
    assert_eq!(wt_write(&w, &id, &builder, "studio-hijack", "x.js", "hi").await.unwrap_err().0, StatusCode::FORBIDDEN);
    assert_eq!(wt_commit(&w, &id, &builder, "studio-hijack", "msg").await.unwrap_err().0, StatusCode::FORBIDDEN);

    // 2. Parallel non-overlapping tasks spawn concurrently with zero repo/ pollution.
    let Json(created) = create_api(
        st(&w), super::super::code_hood::tests::bot(), pid(&id),
        Json(json!({
            "from": lead, "title": "Hero refresh", "goal": "Update markup and add style asset cleanly.",
            "tasks": [
                { "task_id": "hero-html", "goal": "Update index markup", "scope": ["index.html"] },
                { "task_id": "hero-css", "goal": "Add theme stylesheet", "scope": ["styles.css"] }
            ]
        })),
    ).await.unwrap();
    let rid = created["run"]["id"].as_str().unwrap().to_string();
    assert_eq!(created["run"]["status"], "worktrees_ready");

    // /propose must refuse active Studio sub-task IDs as well as studio-* IDs.
    let prop_err = code_tools::propose(
        st(&w), super::super::code_hood::tests::bot(), pid(&id),
        Json(json!({ "from": builder, "kind": "deploy", "title": "Bypass", "action": { "type": "deploy", "args": { "target": "github", "task_id": "hero-html" } } })),
    ).await.unwrap_err();
    assert_eq!(prop_err.0, StatusCode::BAD_REQUEST);

    // Uncommitted worktree triggers FAIL empty before writes.
    let empty_err = integrate_api(st(&w), super::super::code_hood::tests::bot(), UrlPath((id.clone(), rid.clone())), Json(json!({ "from": lead }))).await.unwrap_err();
    assert_eq!(empty_err.0, StatusCode::CONFLICT);
    assert_eq!(load_run(&w.app, &id, &rid).unwrap()["status"], "checks_failed");

    let (w1, w2) = tokio::join!(
        wt_write(&w, &id, &builder, "hero-html", "index.html", "<!doctype html><html lang=\"en\"><head><title>After</title></head><body><main><h1>After</h1></main></body></html>\n"),
        wt_write(&w, &id, &builder, "hero-css", "styles.css", "body { color: #111; background: #fff; }\n"),
    );
    w1.unwrap();
    w2.unwrap();
    let (c1, c2) = tokio::join!(
        wt_commit(&w, &id, &builder, "hero-html", "Update landing page"),
        wt_commit(&w, &id, &builder, "hero-css", "Add clean CSS"),
    );
    c1.unwrap();
    c2.unwrap();
    assert!(std::fs::read_to_string(repo.join("index.html")).unwrap().contains("Before"));

    let Json(merged) = integrate_api(st(&w), super::super::code_hood::tests::bot(), UrlPath((id.clone(), rid.clone())), Json(json!({ "from": lead }))).await.unwrap();
    assert_eq!(merged["run"]["status"], "integrated");
    let int_sha = merged["run"]["integration_sha"].as_str().unwrap().to_string();
    assert_eq!(int_sha.len(), 40);

    // 3. Visual QA + Security audit -> single decision card.
    let qa_res = run_qa_with_stub(&w, &id, &rid, &lead).await.unwrap();
    assert_eq!(qa_res["ready"], true);
    assert_eq!(qa_res["run"]["status"], "qa_ready");
    assert_eq!(qa_res["run"]["security"]["verdict"], "pass");
    assert_eq!(qa_res["run"]["security"]["diff_sha"], int_sha);
    let did = qa_res["run"]["decision_id"].as_str().unwrap().to_string();
    assert!(!did.is_empty());

    // Confirm team + Bot 403 on deploy/rollback.
    Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("UPDATE vc_projects SET roles_confirmed = 1 WHERE id = ?", [&id]).unwrap();
    assert_eq!(qa::deploy_api(st(&w), super::super::code_hood::tests::bot(), UrlPath((id.clone(), rid.clone())), Json(json!({ "confirm": "main" }))).await.unwrap_err().0, StatusCode::FORBIDDEN);
    assert_eq!(qa::rollback_api(st(&w), super::super::code_hood::tests::bot(), UrlPath((id.clone(), rid.clone())), Json(json!({ "confirm": "rollback" }))).await.unwrap_err().0, StatusCode::FORBIDDEN);

    // Simulated post-QA tampering on integration worktree must block deploy (409).
    let base = hood::ctx(&w.app, &id).unwrap();
    let int_wt = code_worktree::open_worktree(&base, &format!("studio-{rid}")).unwrap().0;
    std::fs::write(int_wt.dir.join("tamper.txt"), "evil").unwrap();
    assert_eq!(qa::deploy_api(st(&w), user(), UrlPath((id.clone(), rid.clone())), Json(json!({ "confirm": "main" }))).await.unwrap_err().0, StatusCode::CONFLICT);
    std::fs::remove_file(int_wt.dir.join("tamper.txt")).unwrap();

    // Owner deploys -> verifies main SHA -> refuses post-deploy integrate -> rolls back cleanly.
    let Json(dep) = qa::deploy_api(st(&w), user(), UrlPath((id.clone(), rid.clone())), Json(json!({ "confirm": "main" }))).await.unwrap();
    assert_eq!(dep["verified"], true);
    assert_eq!(dep["sha"].as_str().unwrap(), p.gh_main());
    assert_ne!(p.gh_main(), orig_main);
    assert_eq!(integrate_api(st(&w), super::super::code_hood::tests::bot(), UrlPath((id.clone(), rid.clone())), Json(json!({ "from": lead }))).await.unwrap_err().0, StatusCode::CONFLICT);

    let Json(rb) = qa::rollback_api(st(&w), user(), UrlPath((id.clone(), rid.clone())), Json(json!({ "confirm": "rollback" }))).await.unwrap();
    assert_eq!(rb["verified"], true);
    assert_eq!(rb["target_sha"], orig_main);
    assert_eq!(rb["sha"].as_str().unwrap(), p.gh_main());
    let tree_diff = hood::git_text(&repo, &["diff", "--name-only", &orig_main, &p.gh_main()]).await.unwrap();
    assert!(tree_diff.trim().is_empty(), "Rollback should restore original tree cleanly, saw: {tree_diff}");

    // Security audit blocks root .env.local, gho_ token, and eval(.
    wt_write(&w, &id, &builder, "hero-css", "styles.css", "/* eval('bad') gho_1234567890abcdef */\n").await.unwrap();
    let bad_sha = wt_commit(&w, &id, &builder, "hero-css", "Unsafe + token").await.unwrap().0["sha"].as_str().unwrap().to_string();
    assert_eq!(qa::audit_unified_diff(&w.app, &id, &base, &orig_main, &bad_sha).await["verdict"], "block");
    let hero_wt = code_worktree::open_worktree(&base, "hero-html").unwrap().0;
    std::fs::write(hero_wt.dir.join(".env.local"), "SECRET=x\n").unwrap();
    hood::git_text(&hero_wt.dir, &["add", ".env.local"]).await.unwrap();
    hood::git_text(&hero_wt.dir, &["commit", "-m", "Add .env.local"]).await.unwrap();
    let env_sha = hood::resolve(&hero_wt.dir, "HEAD").await.unwrap();
    assert_eq!(qa::audit_unified_diff(&w.app, &id, &base, &orig_main, &env_sha).await["verdict"], "block");

    cleanup(&w);
}

#[tokio::test]
async fn studio_security_gates_oos_conflict_review_and_moved_rollback() {
    let (w, id, _) = world("studio_gates", false).await;
    let p = pretend(&w, Some(("app.js", "export const ok = 1;\n"))).await;
    hood::ctx_make(&w.app, &id).await.unwrap();
    let lead = team_bot(&w, "Lea", &["lead"]);
    let builder = team_bot(&w, "Bea", &["builder"]);
    let rev = team_bot(&w, "Rex", &["reviewer"]);
    Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("UPDATE vc_projects SET roles_confirmed = 1 WHERE id = ?", [&id]).unwrap();

    // 1. Out-of-scope edit fails integrate (checks_failed).
    let rid_oos = create_api(st(&w), super::super::code_hood::tests::bot(), pid(&id), Json(json!({
        "from": lead, "title": "OOS check", "goal": "Verify scope boundary",
        "tasks": [{ "task_id": "oos-a", "goal": "A", "scope": ["a.js"] }, { "task_id": "oos-b", "goal": "B", "scope": ["b.js"] }]
    }))).await.unwrap().0["run"]["id"].as_str().unwrap().to_string();
    wt_write(&w, &id, &builder, "oos-a", "wrong.js", "export const x = 1;\n").await.unwrap();
    wt_write(&w, &id, &builder, "oos-b", "b.js", "export const y = 2;\n").await.unwrap();
    wt_commit(&w, &id, &builder, "oos-a", "Write outside scope").await.unwrap();
    wt_commit(&w, &id, &builder, "oos-b", "In scope").await.unwrap();
    assert_eq!(integrate_api(st(&w), super::super::code_hood::tests::bot(), UrlPath((id.clone(), rid_oos.clone())), Json(json!({ "from": lead }))).await.unwrap_err().0, StatusCode::CONFLICT);
    assert_eq!(load_run(&w.app, &id, &rid_oos).unwrap()["status"], "checks_failed");

    // 2. Sensitive file ("auth.js") enters review_needed (deploy blocked), then Reviewer signs off -> code_tools::perform deploys, and moved main blocks rollback.
    let rid_rev = create_api(st(&w), super::super::code_hood::tests::bot(), pid(&id), Json(json!({
        "from": lead, "title": "Auth helper", "goal": "Add auth helper and note",
        "tasks": [{ "task_id": "rev-a", "goal": "Auth", "scope": ["auth.js"] }, { "task_id": "rev-b", "goal": "Note", "scope": ["note.txt"] }]
    }))).await.unwrap().0["run"]["id"].as_str().unwrap().to_string();
    wt_write(&w, &id, &builder, "rev-a", "auth.js", "export function authCheck() { return true; }\n").await.unwrap();
    wt_write(&w, &id, &builder, "rev-b", "note.txt", "Ready\n").await.unwrap();
    wt_commit(&w, &id, &builder, "rev-a", "Add auth helper").await.unwrap();
    wt_commit(&w, &id, &builder, "rev-b", "Add note").await.unwrap();
    integrate_api(st(&w), super::super::code_hood::tests::bot(), UrlPath((id.clone(), rid_rev.clone())), Json(json!({ "from": lead }))).await.unwrap();
    let qa_warn = run_qa_with_stub(&w, &id, &rid_rev, &lead).await.unwrap();
    assert_eq!(qa_warn["ready"], false);
    assert_eq!(qa_warn["run"]["status"], "review_needed");
    assert_eq!(qa::deploy_api(st(&w), user(), UrlPath((id.clone(), rid_rev.clone())), Json(json!({ "confirm": "main" }))).await.unwrap_err().0, StatusCode::CONFLICT);

    // Builder cannot sign off own warning (403); distinct Reviewer can -> qa_ready -> perform() deploys.
    assert_eq!(qa::review_api(st(&w), super::super::code_hood::tests::bot(), UrlPath((id.clone(), rid_rev.clone())), Json(json!({ "from": builder, "approved": true }))).await.unwrap_err().0, StatusCode::FORBIDDEN);
    let Json(signed) = qa::review_api(st(&w), super::super::code_hood::tests::bot(), UrlPath((id.clone(), rid_rev.clone())), Json(json!({ "from": rev, "approved": true }))).await.unwrap();
    assert_eq!(signed["run"]["status"], "qa_ready");
    let did = signed["run"]["decision_id"].as_str().unwrap().to_string();
    let card = code::decision(&w.app, &did).unwrap();
    let _g = code_tools::perform(&w.app, &card, None).await.unwrap();
    let dep_run = load_run(&w.app, &id, &rid_rev).unwrap();
    assert_eq!(dep_run["status"], "deployed");

    // Advance remote main independently -> rollback must fail closed with 409 Conflict.
    let cur = p.gh_main();
    let extra = hood::git_text(&p.bare, &["commit-tree", &format!("{cur}^{{tree}}"), "-p", &cur, "-m", "Other work"]).await.unwrap();
    hood::git_text(&p.bare, &["update-ref", "refs/heads/main", &extra]).await.unwrap();
    assert_eq!(qa::rollback_api(st(&w), user(), UrlPath((id.clone(), rid_rev.clone())), Json(json!({ "confirm": "rollback" }))).await.unwrap_err().0, StatusCode::CONFLICT);

    // 3. Merge conflict branch sets merge_conflict and refuses deploy.
    let rid_mc = create_api(st(&w), super::super::code_hood::tests::bot(), pid(&id), Json(json!({
        "from": lead, "title": "MC test", "goal": "Force merge conflict",
        "tasks": [{ "task_id": "mc-a", "goal": "A", "scope": ["app.js"] }, { "task_id": "mc-b", "goal": "B", "scope": ["other.js"] }]
    }))).await.unwrap().0["run"]["id"].as_str().unwrap().to_string();
    wt_write(&w, &id, &builder, "mc-a", "app.js", "export const ok = 2;\n").await.unwrap();
    wt_write(&w, &id, &builder, "mc-b", "app.js", "export const ok = 3;\n").await.unwrap();
    wt_commit(&w, &id, &builder, "mc-a", "Side A").await.unwrap();
    wt_commit(&w, &id, &builder, "mc-b", "Side B").await.unwrap();
    db(&w.app, |c| c.execute("UPDATE vc_studio_runs SET tasks_json = ? WHERE id = ?", params![json!([{"task_id":"mc-a","scope":["app.js"]},{"task_id":"mc-b","scope":["app.js"]}]).to_string(), rid_mc])).unwrap();
    assert_eq!(integrate_api(st(&w), super::super::code_hood::tests::bot(), UrlPath((id.clone(), rid_mc.clone())), Json(json!({ "from": lead }))).await.unwrap_err().0, StatusCode::CONFLICT);
    assert_eq!(load_run(&w.app, &id, &rid_mc).unwrap()["status"], "merge_conflict");

    cleanup(&w);
}