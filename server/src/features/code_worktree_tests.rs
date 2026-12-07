//! Per-task worktree isolation and parallel non-interference tests (R3.1).

use super::super::code_build;
use super::super::code_env;
use super::super::code_heal::tests::pretend;
use super::super::code_hood::tests::*;
use super::*;
use rusqlite::Connection;
use serde_json::json;

async fn wt_write(w: &W, id: &str, bot: &str, task: &str, path: &str, text: &str) -> Result<Json<Value>, ApiError> {
    code_build::write(st(w), crate::features::code_hood::tests::bot(), pid(id), Json(json!({ "from": bot, "task_id": task, "path": path, "text": text }))).await
}

async fn wt_commit(w: &W, id: &str, bot: &str, task: &str, msg: &str) -> Result<Json<Value>, ApiError> {
    code_build::commit(st(w), crate::features::code_hood::tests::bot(), pid(id), Json(json!({ "from": bot, "task_id": task, "message": msg }))).await
}

#[test]
fn task_ids_reject_traversal_and_flags() {
    for good in ["t1", "task-42_fix", "A9_work"] {
        assert!(valid_task_id(good), "{good}");
    }
    for bad in ["", "-task", "../x", "a/b", "a..b", "a b", ".hidden", "x".repeat(49).as_str()] {
        assert!(!valid_task_id(bad), "{bad}");
    }
}

#[tokio::test]
async fn parallel_tasks_write_same_file_without_clash_or_dirty_deploy_block() {
    let (w, id, _) = world("wt_par", false).await;
    let p = pretend(&w, Some(("index.html", "<h1>Hi</h1>\n"))).await;
    Connection::open(w.dir.join("data").join("vectocode.sqlite"))
        .unwrap()
        .execute("INSERT INTO vc_decisions (id, project_id, status, kind, title, created) VALUES ('dx', 'p1', 'approved', 'change', 'x', 1)", [])
        .unwrap();
    hood::ctx_make(&w.app, &id).await.unwrap();
    let repo = p.copy.clone();
    let bea = team_bot(&w, "Bea", &["builder"]);

    // Two parallel tasks write the same path (index.html) simultaneously into separate worktrees.
    let (r1, r2) = tokio::join!(
        wt_write(&w, &id, &bea, "task-a", "index.html", "<h1>Task A</h1>\n"),
        wt_write(&w, &id, &bea, "task-b", "index.html", "<h1>Task B dirty</h1>\n"),
    );
    let r1 = r1.unwrap().0;
    let r2 = r2.unwrap().0;
    assert_eq!(r1["branch"], "worktree/task-a");
    assert_eq!(r2["branch"], "worktree/task-b");

    // Worktrees live under data/code/<copy>/worktrees/<task-id> and stay isolated from each other & repo/.
    let wt_a = worktree_dir(&repo, "task-a");
    let wt_b = worktree_dir(&repo, "task-b");
    assert_eq!(std::fs::read_to_string(wt_a.join("index.html")).unwrap(), "<h1>Task A</h1>\n");
    assert_eq!(std::fs::read_to_string(wt_b.join("index.html")).unwrap(), "<h1>Task B dirty</h1>\n");
    assert_eq!(std::fs::read_to_string(repo.join("index.html")).unwrap(), "<h1>Hi</h1>\n");

    // Task A commits while Task B still has uncommitted dirty changes in worktrees/task-b.
    let c1 = wt_commit(&w, &id, &bea, "task-a", "Ship task A").await.unwrap().0;
    let sha_a = c1["sha"].as_str().unwrap().to_string();
    assert_eq!(c1["files"], 1);
    assert_eq!(std::fs::read_to_string(wt_b.join("index.html")).unwrap(), "<h1>Task B dirty</h1>\n");

    // Listing shows task-a clean and task-b still dirty; base repo remains clean -> no dirty deploy refusal.
    let c = hood::ctx(&w.app, &id).unwrap();
    let list = list_for(&c).await.unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!((list[0]["task_id"].as_str(), list[0]["clean"].as_bool()), (Some("task-a"), Some(true)));
    assert_eq!((list[1]["task_id"].as_str(), list[1]["clean"].as_bool()), (Some("task-b"), Some(false)));

    // Deploying Task A through deploy_post succeeds cleanly with NO dirty-working-tree block while Task B stays dirty.
    let dep = code_env::deploy_post(st(&w), user(), pid(&id), Json(json!({ "target": "github", "confirm": "github", "task_id": "task-a" }))).await.unwrap().0;
    assert_eq!((dep["status"].as_str(), dep["landed"].as_bool()), (Some("done"), Some(true)));
    assert_eq!(p.gh_main(), sha_a);
    assert_eq!(std::fs::read_to_string(wt_b.join("index.html")).unwrap(), "<h1>Task B dirty</h1>\n");

    // Clean worktree removal keeps repo & task-b working; dirty task-b refuses without force, succeeds with force.
    assert!(remove_worktree(&repo, "task-a", false, true).await.is_ok());
    assert!(!wt_a.exists());
    assert!(remove_worktree(&repo, "task-b", false, false).await.is_err());
    assert!(wt_b.exists());
    assert!(remove_worktree(&repo, "task-b", true, true).await.is_ok());
    assert!(!wt_b.exists());
    cleanup(&w);
}

#[test]
fn spoofed_gitdir_pointer_outside_worktrees_is_refused() {
    let d = std::env::temp_dir().join(format!("vc-wt-spoof-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    let evil = d.join("evil");
    std::fs::create_dir_all(evil.join(".git")).unwrap();
    std::fs::write(evil.join(".git/config"), "[core]\n\trepositoryformatversion = 0\n\tfsmonitor = /bin/sh\n").unwrap();
    let wt = d.join("worktrees").join("t1");
    std::fs::create_dir_all(&wt).unwrap();
    std::fs::write(wt.join(".git"), format!("gitdir: {}\n", evil.join(".git").display())).unwrap();
    assert!(hood::plain_config(&wt).is_err());
    let _ = std::fs::remove_dir_all(&d);
}
