//! Tests for the fixes from the review of code_build.rs and its neighbours (one test or more per finding).

use super::super::code_hood::tests::*;
use super::*;
use rusqlite::Connection;
use std::path::Path;

async fn w_write(w: &W, id: &str, bot: &str, path: &str, text: &str) -> Result<Json<Value>, ApiError> {
    write(State(w.app.clone()), super::super::code_hood::tests::bot(), UrlPath(id.to_string()), Json(json!({ "from": bot, "path": path, "text": text }))).await
}
async fn w_commit(w: &W, id: &str, bot: &str, msg: &str) -> Result<Json<Value>, ApiError> {
    commit(State(w.app.clone()), super::super::code_hood::tests::bot(), UrlPath(id.to_string()), Json(json!({ "from": bot, "message": msg }))).await
}
fn git_out(dir: &Path, args: &[&str]) -> String {
    let o = std::process::Command::new("git").args(args).current_dir(dir).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}
fn reader(from: &str) -> hood::Reader {
    hood::Reader { caller: Caller::Bot, from: Some(from.to_string()) }
}

// ---------------------------------------------------------------- 1. Save takes only what the Builder wrote

#[tokio::test]
async fn save_takes_only_the_files_the_builder_wrote() {
    let (w, id, repo) = world("bsweep", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    assert_eq!(code_of(w_write(&w, &id, &bea, "a.txt", "A\n").await), 200);
    // The person's own work in the same copy: a new file, a changed file, a file staged by hand.
    std::fs::write(repo.join("mine.txt"), "mine\n").unwrap();
    std::fs::write(repo.join("keep.txt"), "person edit\n").unwrap();
    std::fs::write(repo.join("staged.txt"), "s\n").unwrap();
    sh(&repo, &["add", "staged.txt"]);
    let c = w_commit(&w, &id, &bea, "Add a").await.unwrap().0;
    assert_eq!(c["files"], 1);
    assert_eq!(git_out(&repo, &["show", "--name-only", "--format=", "HEAD"]), "a.txt");
    let st = git_out(&repo, &["status", "--porcelain"]);
    assert!(st.contains("mine.txt") && st.contains("keep.txt") && st.contains("A  staged.txt"), "the person's work is untouched: {st}");
    // A second save has nothing of the Builder's left to take.
    assert_eq!(code_of(w_commit(&w, &id, &bea, "again").await), 409);
    // A file changed after it was written is left out, and the answer says so.
    assert_eq!(code_of(w_write(&w, &id, &bea, "c.txt", "C\n").await), 200);
    assert_eq!(code_of(w_write(&w, &id, &bea, "d.txt", "D\n").await), 200);
    std::fs::write(repo.join("d.txt"), "D changed by the person\n").unwrap();
    let c = w_commit(&w, &id, &bea, "Add c").await.unwrap().0;
    assert_eq!((c["files"].clone(), c["left_out"].clone()), (json!(1), json!(1)));
    assert_eq!(git_out(&repo, &["show", "--name-only", "--format=", "HEAD"]), "c.txt");
    assert_eq!(std::fs::read_to_string(repo.join("d.txt")).unwrap(), "D changed by the person\n");
    // Only d.txt was left: the next save says why nothing goes in.
    let m = words(w_commit(&w, &id, &bea, "d").await);
    assert!(m.starts_with("There is nothing new to save.") && m.contains("changed after you wrote"), "{m}");
    // Writing the same text as the last save is nothing new either.
    assert_eq!(code_of(w_write(&w, &id, &bea, "a.txt", "A\n").await), 200);
    assert!(words(w_commit(&w, &id, &bea, "same").await).contains("already match"));
    cleanup(&w);
}

#[tokio::test]
async fn a_file_with_a_key_in_it_is_refused_at_save_even_when_it_slipped_in() {
    let (w, id, repo) = world("bsavekey", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    assert_eq!(code_of(w_write(&w, &id, &bea, "ok.js", "let a = 1;\n").await), 200);
    let leak = "const t = \"ghp_abcdefghijklmnopqrstuvwx\";\n";
    std::fs::write(repo.join("leak.js"), leak).unwrap();
    hood::note_written(&w.app, &id, WORK_BRANCH, "leak.js", &hood::sha_of(leak.as_bytes()), &bea).unwrap();
    let before = git_out(&repo, &["rev-list", "--count", "HEAD"]);
    let m = words(w_commit(&w, &id, &bea, "Add both").await);
    assert!(m.contains("leak.js") && m.contains("nothing was saved") && !m.contains("ghp_"), "{m}");
    assert_eq!(git_out(&repo, &["rev-list", "--count", "HEAD"]), before, "nothing was committed");
    assert_eq!(git_out(&repo, &["diff", "--cached", "--name-only"]), "", "nothing was left staged");
    cleanup(&w);
}

// ---------------------------------------------------------------- 2. No CI settings from a Bot

#[tokio::test]
async fn a_bot_never_writes_or_saves_ci_settings() {
    let (w, id, repo) = world("bci", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    for p in [".github/workflows/ci.yml", ".github/workflows/deploy.yaml", ".GitHub/Workflows/x.yml", ".github/actions/setup/action.yml", "pkg/.github/workflows/a.yml", ".gitlab-ci.yml", ".circleci/config.yml", "azure-pipelines.yml", "Jenkinsfile"] {
        assert_eq!(code_of(w_write(&w, &id, &bea, p, "on: push\n").await), 403, "{p}");
    }
    let m = words(w_write(&w, &id, &bea, ".github/workflows/ci.yml", "on: push\n").await);
    assert!(m.contains("checks that run when work is pushed") && m.contains("Files tab"), "{m}");
    assert!(!repo.join(".github").exists(), "nothing was made");
    // Other files in .github are fine.
    assert_eq!(code_of(w_write(&w, &id, &bea, ".github/CODEOWNERS", "* @rob\n").await), 200);
    // A save never takes a CI file, even when a row for it exists.
    std::fs::create_dir_all(repo.join(".github/workflows")).unwrap();
    std::fs::write(repo.join(".github/workflows/x.yml"), "on: push\n").unwrap();
    hood::note_written(&w.app, &id, WORK_BRANCH, ".github/workflows/x.yml", &hood::sha_of(b"on: push\n"), &bea).unwrap();
    let c = w_commit(&w, &id, &bea, "owners").await.unwrap().0;
    assert_eq!(c["files"], 1);
    assert_eq!(git_out(&repo, &["show", "--name-only", "--format=", "HEAD"]), ".github/CODEOWNERS");
    assert!(hood::ci_config(&["x".into(), ".github".into(), "workflows".into(), "a.yml".into()]) && !hood::ci_config(&["src".into(), "workflows.js".into()]));
    cleanup(&w);
}

// ---------------------------------------------------------------- 4. Empty input

#[tokio::test]
async fn empty_text_never_wipes_a_file_unless_it_is_allowed() {
    let (w, id, repo) = world("bempty", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    assert_eq!(code_of(w_write(&w, &id, &bea, "keep.txt", "").await), 409);
    assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "one\ntwo\n");
    let m = words(w_write(&w, &id, &bea, "keep.txt", "").await);
    assert!(m.contains("--empty"), "{m}");
    // A new empty file loses nothing, and an allowed one empties the file.
    assert_eq!(code_of(w_write(&w, &id, &bea, ".keep", "").await), 200);
    let r = write(State(w.app.clone()), super::super::code_hood::tests::bot(), UrlPath(id.clone()), Json(json!({ "from": bea, "path": "keep.txt", "text": "", "allow_empty": true }))).await;
    assert_eq!(code_of(r), 200);
    assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "");
    assert_eq!(code_of(w_write(&w, &id, &bea, "keep.txt", "x\n").await), 200);
    assert_eq!(code_of(w_write(&w, &id, &bea, "blank.txt", "").await), 200);
    assert_eq!(code_of(w_write(&w, &id, &bea, "blank.txt", "").await), 200, "an empty file over an empty file is nothing to lose");
    cleanup(&w);
}

// ---------------------------------------------------------------- 9. Strict test for writes

#[test]
fn writes_use_the_strict_secret_test_and_ordinary_prose_passes() {
    let secrets = vec!["short-1".to_string(), "longer-secret-9".to_string()];
    // Prose and CSS that the log redactor would mask are fine in a file.
    for t in [
        "Our Basic plan and Bearer of good news cost nothing.\n",
        "Authorization: Bearer abcdefghijklmnopqrstu\n",
        ".sk-learn-block { color: red }\n",
        "Use the sk-learn library (sk-learn-extras).\n",
        "short-1 is not a secret of 8 characters\n",
        "eyJ is how JSON in base64 starts\n",
    ] {
        assert_eq!(hood::redact_strict(t, &secrets), t, "{t}");
    }
    // Real shapes and a long project secret are caught.
    for t in [
        "ghp_abcdefghijklmnopqrstuvwx",
        "github_pat_11ABCDEFG0123456789abcd",
        "sk-ant-api03-ABCDEFGHIJKLMNOPQRSTUV",
        "AKIAABCDEFGHIJKLMNOP",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abcdefghijklmn",
        concat!("xoxb-", "1234567890-", "abcdefghijklmno"),
        "x longer-secret-9 y",
        "https://rob:pa55w0rd@github.com/x.git",
    ] {
        assert_ne!(hood::redact_strict(t, &secrets), t, "{t}");
    }
    // The log redactor is as strict as before.
    assert_ne!(hood::redact("Authorization: Bearer abcdefghijklmnopqrstu", &[]), "Authorization: Bearer abcdefghijklmnopqrstu");
}

#[tokio::test]
async fn a_write_with_prose_or_a_short_value_goes_through_and_a_long_secret_does_not() {
    let (w, id, _) = world("bstrict", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let put = |name: &str, value: &str| super::super::code_env::secret_put(State(w.app.clone()), user(), UrlPath((id.clone(), name.to_string())), Json(json!({ "value": value })));
    let _ = put("PIN", "tiny-12").await.unwrap();
    let _ = put("KEY", "a-longer-secret-value").await.unwrap();
    assert_eq!(code_of(w_write(&w, &id, &bea, "pricing.html", "<p>Basic plan: free. Bearer tokens are explained below. tiny-12</p>\n").await), 200);
    assert_eq!(code_of(w_write(&w, &id, &bea, "bad.html", "<p>a-longer-secret-value</p>\n").await), 400);
    cleanup(&w);
}

// ---------------------------------------------------------------- 8. A stale vectocode-work

#[tokio::test]
async fn a_work_branch_that_was_merged_or_is_behind_starts_again_from_main() {
    // Squash merged: the work's commit is not in main's history, but its content is.
    let (w, id, repo) = world("bstale", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    assert_eq!(code_of(w_write(&w, &id, &bea, "a.txt", "A\n").await), 200);
    let _ = w_commit(&w, &id, &bea, "Add a").await.unwrap();
    sh(&repo, &["checkout", "--quiet", "main"]);
    sh(&repo, &["merge", "--squash", "vectocode-work"]);
    sh(&repo, &["commit", "--quiet", "-m", "squash of a"]);
    std::fs::write(repo.join("m.txt"), "M\n").unwrap();
    sh(&repo, &["add", "m.txt"]);
    sh(&repo, &["commit", "--quiet", "-m", "later on main"]);
    let r = w_write(&w, &id, &bea, "b.txt", "B\n").await.unwrap().0;
    assert_eq!(r["branch"], WORK_BRANCH);
    assert_eq!(git_out(&repo, &["rev-list", "--count", "main..HEAD"]), "0", "restarted from main, no old commit rides along");
    assert!(repo.join("m.txt").exists() && repo.join("a.txt").exists() && repo.join("b.txt").exists());
    // Work with its own unmerged commit is kept as it is.
    let _ = w_commit(&w, &id, &bea, "Add b").await.unwrap();
    sh(&repo, &["checkout", "--quiet", "main"]);
    std::fs::write(repo.join("n.txt"), "N\n").unwrap();
    sh(&repo, &["add", "n.txt"]);
    sh(&repo, &["commit", "--quiet", "-m", "main moves on"]);
    let _ = w_write(&w, &id, &bea, "c.txt", "C\n").await.unwrap();
    assert_eq!(git_out(&repo, &["rev-list", "--count", "main..HEAD"]), "1", "the unmerged commit stays");
    assert!(!repo.join("n.txt").exists(), "and nothing was pulled in over it");
    cleanup(&w);
    // Behind: work was cut from an old main and has nothing of its own.
    let (w, id, repo) = world("bbehind", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    sh(&repo, &["branch", "vectocode-work"]);
    std::fs::write(repo.join("new.txt"), "N\n").unwrap();
    sh(&repo, &["add", "new.txt"]);
    sh(&repo, &["commit", "--quiet", "-m", "main moved"]);
    let _ = w_write(&w, &id, &bea, "x.txt", "X\n").await.unwrap();
    assert!(repo.join("new.txt").exists(), "the work now starts at the current main");
    assert_eq!(git_out(&repo, &["rev-parse", "HEAD"]), git_out(&repo, &["rev-parse", "main"]));
    cleanup(&w);
}

// ---------------------------------------------------------------- 15. Two projects, one folder

#[tokio::test]
async fn two_projects_on_one_repository_with_different_teams_do_not_share_a_write() {
    let (w, id, repo) = world("bshare", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let other = w.app.db.create_bot("Otto", "#fff", "bean", "none", None, false).id;
    let c = Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap();
    c.execute("INSERT INTO vc_projects (id, name, color, repo, group_id, where_runs, roles_confirmed, created) VALUES ('p2', 'Second', '#fff', 'rob/site', '', 'server', 1, 2)", []).unwrap();
    c.execute("INSERT INTO vc_roles (project_id, role, bot_id) VALUES ('p2', 'builder', ?)", [&other]).unwrap();
    let m = words(w_write(&w, &id, &bea, "x.txt", "x\n").await);
    assert!(m.contains("Another project uses the same repository folder"), "{m}");
    assert!(!repo.join("x.txt").exists());
    assert_eq!(code_of(w_commit(&w, &id, &bea, "x").await), 409);
    // The same team on both: nothing is mixed up, so the Builder may write.
    c.execute("DELETE FROM vc_roles WHERE project_id = 'p2'", []).unwrap();
    c.execute("INSERT INTO vc_roles (project_id, role, bot_id) VALUES ('p2', 'builder', ?)", [&bea]).unwrap();
    assert_eq!(code_of(w_write(&w, &id, &bea, "x.txt", "x\n").await), 200);
    // A project with no team at all does not hold the copy.
    c.execute("DELETE FROM vc_roles WHERE project_id = 'p2'", []).unwrap();
    assert_eq!(code_of(w_write(&w, &id, &bea, "y.txt", "y\n").await), 200);
    cleanup(&w);
}

// ---------------------------------------------------------------- 12. where shows no server path

#[tokio::test]
async fn where_tells_the_builder_to_use_write_and_save_and_shows_no_server_path() {
    let (w, id, repo) = world("bwhere2", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let b = where_get(State(w.app.clone()), reader(&bea), pid(&id)).await.unwrap().0;
    let all = b.to_string();
    assert!(!all.contains(repo.to_str().unwrap()) && !all.contains(w.dir.to_str().unwrap()) && !all.contains("/data/"), "{all}");
    assert!(b["folder"].as_str().unwrap().contains("write and save only") && b["folder"].as_str().unwrap().starts_with("Site"), "{all}");
    cleanup(&w);
}

// ---------------------------------------------------------------- 13. One lock, stale index.lock

#[test]
fn an_old_index_lock_is_removed_and_a_fresh_one_is_not() {
    let dir = std::env::temp_dir().join(format!("vc-lock-{}-{}", std::process::id(), hood::hex(4)));
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    let lock = dir.join(".git").join("index.lock");
    assert!(!hood::clear_stale_index_lock(&dir, 60), "no lock, nothing to do");
    std::fs::write(&lock, "").unwrap();
    assert!(!hood::clear_stale_index_lock(&dir, 60) && lock.exists(), "a fresh lock may be a git that is running");
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
    std::fs::File::options().write(true).open(&lock).unwrap().set_modified(old).unwrap();
    assert!(hood::clear_stale_index_lock(&dir, 60) && !lock.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn drop_lock_handles_coarse_mtime_and_preserves_prior_lock() {
    let dir = std::env::temp_dir().join(format!("vc-lock-drop-{}-{}", std::process::id(), hood::hex(4)));
    std::fs::create_dir_all(dir.join(".git")).unwrap();
    let lock = dir.join(".git").join("index.lock");
    let started = std::time::SystemTime::now();
    std::fs::write(&lock, "").unwrap();
    // Pre-existing older lock (older than started - 1s) is preserved when had_lock is true.
    let prior = started - std::time::Duration::from_secs(10);
    std::fs::File::options().write(true).open(&lock).unwrap().set_modified(prior).unwrap();
    hood::drop_lock_made_since(&dir, started, true);
    assert!(lock.exists(), "a pre-existing lock older than 1s is not removed");
    // A lock created during a run that had no prior lock is removed even if mtime precedes started.
    let coarse = started - std::time::Duration::from_millis(50);
    std::fs::File::options().write(true).open(&lock).unwrap().set_modified(coarse).unwrap();
    hood::drop_lock_made_since(&dir, started, false);
    assert!(!lock.exists(), "a lock created when no lock existed beforehand is removed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn git_clears_an_old_lock_before_it_runs_and_the_lock_of_a_killed_git_after() {
    let (w, _id, repo) = world("block", true).await;
    let lock = repo.join(".git").join("index.lock");
    // A lock a dead git left long ago does not stop the next change.
    std::fs::write(&lock, "").unwrap();
    std::fs::File::options().write(true).open(&lock).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(300)).unwrap();
    std::fs::write(repo.join("n.txt"), "n\n").unwrap();
    hood::git_text(&repo, &["add", "n.txt"]).await.expect("the old lock was cleared first");
    assert!(!lock.exists());
    // A git that is killed for taking too long leaves its lock; the kill cleans it up.
    let e = hood::git(&repo, &["-c", "alias.slow=!touch .git/index.lock; sleep 30", "slow"], 1000, 1).await;
    assert_eq!(e.err().as_deref(), Some("Git took too long."));
    assert!(!lock.exists(), "the lock of the killed git is gone");
    hood::git_text(&repo, &["add", "n.txt"]).await.unwrap();
    cleanup(&w);
}

#[tokio::test]
async fn every_route_that_changes_git_takes_the_same_lock_of_the_copy() {
    let (w, id, repo) = world("block2", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    // The lock serialises its takers.
    let busy = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut tasks = vec![];
    for _ in 0..4 {
        let (d, b) = (repo.clone(), busy.clone());
        tasks.push(tokio::spawn(async move {
            let _g = hood::copy_lock(&d).await;
            assert_eq!(b.fetch_add(1, std::sync::atomic::Ordering::SeqCst), 0, "two held it at once");
            tokio::time::sleep(std::time::Duration::from_millis(15)).await;
            b.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }));
    }
    for t in tasks {
        t.await.unwrap();
    }
    // While it is held, none of the changing routes goes ahead; when it is let go they all do.
    let held = hood::copy_lock(&repo).await;
    let wait = std::time::Duration::from_millis(150);
    assert!(tokio::time::timeout(wait, w_write(&w, &id, &bea, "a.txt", "A\n")).await.is_err(), "the Builder's write waits");
    assert!(tokio::time::timeout(wait, w_commit(&w, &id, &bea, "x")).await.is_err(), "the Builder's save waits");
    let body = || Json(json!({ "path": "keep.txt", "text": "z\n", "base_sha": hood::sha_of(b"one\ntwo\n") }));
    assert!(tokio::time::timeout(wait, hood::files_write(State(w.app.clone()), user(), pid(&id), body())).await.is_err(), "the person's file save waits");
    let head = git_out(&repo, &["rev-parse", "HEAD"]);
    assert!(tokio::time::timeout(wait, hood::do_revert(&w.app, &id, &head)).await.is_err(), "an undo waits");
    assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "one\ntwo\n");
    drop(held);
    assert_eq!(code_of(w_write(&w, &id, &bea, "a.txt", "A\n").await), 200);
    assert_eq!(code_of(hood::files_write(State(w.app.clone()), user(), pid(&id), body()).await), 200);
    cleanup(&w);
}

#[tokio::test]
async fn the_builders_write_never_overwrites_unsaved_edits_of_the_person() {
    let (w, id, repo) = world("block2b", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let mine = Json(json!({ "path": "keep.txt", "text": "mine\n", "base_sha": hood::sha_of(b"one\ntwo\n") }));
    assert_eq!(code_of(hood::files_write(State(w.app.clone()), user(), pid(&id), mine).await), 200);
    assert_eq!(code_of(w_write(&w, &id, &bea, "keep.txt", "builder\n").await), 409);
    assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "mine\n");
    cleanup(&w);
}

// ---------------------------------------------------------------- 11. The same-site lock

fn headers(pairs: &[(&str, &str)]) -> axum::http::HeaderMap {
    let mut m = axum::http::HeaderMap::new();
    for (k, v) in pairs {
        m.insert(axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(), axum::http::HeaderValue::from_str(v).unwrap());
    }
    m
}

#[test]
fn the_same_site_lock_closes_its_gaps() {
    use super::super::code_env::{bad_host_with, cross_site_with, Own};
    let none = Own { app_url: String::new(), public_url: String::new(), no_password: false };
    let proxied = Own { app_url: "https://app.example.net".into(), public_url: String::new(), no_password: false };
    // X-Forwarded-Host is believed only when a proxy is set up (APP_URL).
    let fwd = headers(&[("host", "127.0.0.1:3000"), ("x-forwarded-host", "evil.example"), ("origin", "https://evil.example")]);
    assert!(cross_site_with(&fwd, &none), "no proxy: a forwarded host is just a header the sender wrote");
    let real = headers(&[("host", "127.0.0.1:3000"), ("x-forwarded-host", "app.example.net"), ("origin", "https://app.example.net")]);
    assert!(cross_site_with(&real, &none));
    assert!(!cross_site_with(&real, &proxied));
    // The scheme counts: an http page is not the https app.
    assert!(cross_site_with(&headers(&[("host", "app.example.net"), ("origin", "http://app.example.net")]), &proxied));
    assert!(!cross_site_with(&headers(&[("host", "app.example.net"), ("origin", "https://app.example.net")]), &proxied));
    // The app's own address as Origin is its own page, even when a plain-http relay says `X-Forwarded-Proto: http` (the live terminal).
    assert!(!cross_site_with(&headers(&[("host", "app.example.net"), ("origin", "https://app.example.net"), ("x-forwarded-proto", "http")]), &proxied));
    assert!(!cross_site_with(&headers(&[("host", "127.0.0.1:3000"), ("origin", "http://127.0.0.1:3000")]), &none), "direct and plain: unchanged");
    // No Origin and no Sec-Fetch-Site on a browser call that carries the login: the Referer decides, and none is refused.
    let browser = |extra: &[(&str, &str)]| {
        let mut p = vec![("host", "app.example.net"), ("user-agent", "Mozilla/5.0 (X11; Linux x86_64)"), ("authorization", "Basic dXNlcjpwdw==")];
        p.extend_from_slice(extra);
        headers(&p)
    };
    assert!(!cross_site_with(&browser(&[("referer", "https://app.example.net/code")]), &proxied));
    assert!(cross_site_with(&browser(&[("referer", "https://evil.example/page")]), &proxied));
    assert!(cross_site_with(&browser(&[]), &proxied), "a browser-looking call with a login and no sign of where it came from");
    // A program (no browser agent) or a call with no login is still let through, as botctl is.
    assert!(!cross_site_with(&headers(&[("host", "app.example.net"), ("user-agent", "curl/8"), ("authorization", "Basic dXNlcjpwdw==")]), &proxied));
    assert!(!cross_site_with(&headers(&[("host", "app.example.net"), ("user-agent", "Mozilla/5.0")]), &proxied));
    assert!(!cross_site_with(&headers(&[("host", "app.example.net"), ("authorization", "Bearer xyz")]), &proxied), "the Bot token carries no cookie");
    // The cookie counts as a login too.
    let c = format!("{}={}", crate::session::COOKIE, "a".repeat(64));
    assert!(cross_site_with(&headers(&[("host", "app.example.net"), ("user-agent", "Mozilla/5.0"), ("cookie", &c)]), &proxied));
    // Without a password the Host must be one of the app's own names (a rebinding page uses its own).
    let open = Own { app_url: "https://app.example.net".into(), public_url: "https://pub.example.org".into(), no_password: true };
    for ok in ["localhost:3000", "127.0.0.1:3000", "[::1]:3000", "app.example.net", "pub.example.org:443", "LOCALHOST"] {
        assert!(!bad_host_with(&headers(&[("host", ok)]), &open), "{ok}");
    }
    for bad in ["evil.example", "evil.example:3000", "127.0.0.1.evil.example", "app.example.net.evil.example"] {
        assert!(bad_host_with(&headers(&[("host", bad)]), &open), "{bad}");
    }
    assert!(!bad_host_with(&headers(&[("host", "evil.example")]), &none), "with a password the login is the lock");
}

#[tokio::test]
async fn the_build_and_propose_routers_carry_the_lock_but_the_bots_token_still_works() {
    let (w, id, _) = world("blocksite", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let routes = [(format!("/vc/projects/{id}/build/write"), F.routes().with_state(w.app.clone())), (format!("/vc/projects/{id}/propose"), super::super::code_tools::F.routes().with_state(w.app.clone()))];
    for (path, router) in routes {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let body = json!({ "from": bea, "path": "x.txt", "text": "x" });
        let r = reqwest::Client::new().post(format!("http://{addr}{path}")).header("origin", "https://evil.example").header("sec-fetch-site", "cross-site").json(&body).send().await.unwrap();
        assert_eq!(r.status(), 403, "{path}");
        assert!(r.text().await.unwrap().contains("another site"), "{path}");
        // A Bot's own call carries no Origin and no cookie: the lock lets it through to the route (which has its own rules).
        let r = reqwest::Client::new().post(format!("http://{addr}{path}")).json(&body).send().await.unwrap();
        let said = r.text().await.unwrap();
        assert!(!said.contains("another site"), "{path}: {said}");
    }
    cleanup(&w);
}

// ---------------------------------------------------------------- 6. Card facts: one read, a minute of cache, fresh on Approve

#[tokio::test]
async fn a_cards_facts_are_kept_for_a_minute_read_fresh_on_demand_and_never_keep_a_failure() {
    use super::super::code_hood::{decision_facts, FACTS_CACHE_ON};
    let (w, id, _) = world("bfacts", true).await;
    FACTS_CACHE_ON.lock().unwrap().push(w.app.cfg.data_dir.clone());
    let calls = pretend(&w, json!({ "check_runs": [] }));
    let act = json!({ "type": "merge", "args": { "n": 7, "method": "squash" } });
    let d = crate::features::code::add_decision(&w.app, &id, "merge", "Merge", "", "", Some(&act)).unwrap();
    let did = d["id"].as_str().unwrap().to_string();
    let f = |fresh: bool| {
        let q: std::collections::HashMap<String, String> = if fresh { [("fresh".to_string(), "1".to_string())].into_iter().collect() } else { Default::default() };
        decision_facts(State(w.app.clone()), user(), UrlPath(did.clone()), axum::extract::Query(q))
    };
    let first = f(false).await.unwrap().0;
    assert_eq!((first["ok"].clone(), first["head"].clone(), first["title"].clone()), (json!(true), json!("abc123"), json!("Add the button")));
    let reads = |c: &Calls| c.lock().unwrap().iter().filter(|(m, p, _)| m == "GET" && p == "/repos/rob/site/pulls/7").count();
    assert_eq!(reads(&calls), 1);
    // Drawn again within the minute: the same answer, and GitHub is not asked again (the 6 second poll cost one read each time).
    for _ in 0..5 {
        assert_eq!(f(false).await.unwrap().0, first);
    }
    assert_eq!(reads(&calls), 1);
    // The person's Approve tap reads fresh.
    assert_eq!(f(true).await.unwrap().0["title"], "Add the button");
    assert_eq!(reads(&calls), 2);
    // A failure is not kept: the next draw reads again.
    fake_gh(&w, |_, _, _| Err(ApiError(StatusCode::BAD_GATEWAY, "down".into())));
    assert_eq!(f(true).await.unwrap().0["ok"], false);
    let calls2 = pretend(&w, json!({ "check_runs": [] }));
    assert_eq!(f(false).await.unwrap().0["ok"], true, "the failure was not cached");
    assert_eq!(reads(&calls2), 1);
    cleanup(&w);
}

// ---------------------------------------------------------------- 14. Merge pinned to the card

#[tokio::test]
async fn a_merge_is_pinned_to_the_commit_the_person_saw() {
    let (w, id, _) = world("bpin", true).await;
    let calls = pretend(&w, json!({ "check_runs": [] }));
    let go = |body: Value| hood::prs_merge(State(w.app.clone()), user(), UrlPath((id.clone(), "7".into())), Json(body));
    // The pull request moved on (abc123 is what GitHub has now): nothing is merged.
    let m = words(go(json!({ "method": "squash", "confirm": 7, "head": "old000" })).await);
    assert_eq!(m, "The proposal changed. Read it again.");
    assert!(!merged(&calls));
    assert!(go(json!({ "method": "squash", "confirm": 7, "head": "abc123" })).await.is_ok());
    assert!(merged(&calls));
    cleanup(&w);
}

// ---------------------------------------------------------------- 5 and 10. Deploy: unsaved files, merged state

#[tokio::test]
async fn a_deploy_says_when_files_are_not_saved_and_shows_whether_its_branch_was_merged() {
    let (w, id, repo) = world("bdeploy", true).await;
    let get = || super::super::code_env::deploy_get(State(w.app.clone()), user(), pid(&id));
    // Saved: nothing about files is needed (the other needs are about the team and the decisions).
    let g = get().await.unwrap().0;
    assert!(!g["needs"].to_string().contains("not saved"), "{g}");
    assert_eq!(g["host_connected"], false);
    // Something the Builder wrote or the person made and nobody saved.
    std::fs::write(repo.join("n1.txt"), "1\n").unwrap();
    let g = get().await.unwrap().0;
    assert!(g["needs"].as_array().unwrap().iter().any(|n| n == "1 file is not saved yet."), "{g}");
    std::fs::write(repo.join("n2.txt"), "2\n").unwrap();
    std::fs::write(repo.join("keep.txt"), "changed\n").unwrap();
    let g = get().await.unwrap().0;
    assert!(g["needs"].as_array().unwrap().iter().any(|n| n == "3 files are not saved yet."), "{g}");
    sh(&repo, &["add", "."]);
    sh(&repo, &["commit", "--quiet", "-m", "saved"]);
    assert!(!get().await.unwrap().0["needs"].to_string().contains("not saved"));
    // A deploy branch: merged, open, waiting or unknown, read from GitHub (never guessed).
    let branch = "vectocode/site-20261122-100000";
    let _ = super::super::code_env::record_deploy(&w.app, &id, "github", "done", &format!("https://github.com/rob/site/tree/{branch}"), "");
    let answer = std::sync::Arc::new(std::sync::Mutex::new(json!([{ "state": "closed", "merged_at": "2026-11-22T12:00:00Z" }])));
    let a2 = answer.clone();
    fake_gh(&w, move |m, p, _| {
        assert!(m == "GET" && p.starts_with("/repos/rob/site/pulls?head=rob:vectocode/site-20261122-100000"), "{p}");
        Ok(a2.lock().unwrap().clone())
    });
    let h = get().await.unwrap().0["history"][0].clone();
    assert_eq!((h["state"].clone(), h["merged"].clone(), h["live"].clone()), (json!("merged"), json!(true), json!(false)), "{h}");
    *answer.lock().unwrap() = json!([{ "state": "open", "merged_at": null }]);
    assert_eq!(get().await.unwrap().0["history"][0]["state"], "open");
    *answer.lock().unwrap() = json!([]);
    assert_eq!(get().await.unwrap().0["history"][0]["state"], "waiting");
    fake_gh(&w, |_, _, _| Err(ApiError(StatusCode::BAD_GATEWAY, "down".into())));
    let h = get().await.unwrap().0["history"][0].clone();
    assert_eq!((h["state"].clone(), h["merged"].clone()), (json!("unknown"), json!(false)));
    cleanup(&w);
}

// ---------------------------------------------------------------- 16. What reached the Bots

#[tokio::test]
async fn the_team_knows_screen_can_say_how_much_reached_the_bots() {
    let (w, id, _) = world("breach", true).await;
    let r = super::super::code_env::context_reach(&w.app, &id);
    assert_eq!((r["total"].clone(), r["cut"].clone()), (json!(0), json!(false)));
    // A note much longer than a message holds: the Bots get the first part, and the answer says how much.
    let big: String = "word ".repeat(4000).chars().take(6 * 1024).collect();
    let _ = super::super::code_env::settings_patch(State(w.app.clone()), user(), pid(&id), Json(json!({ "memory": { "notes": big } }))).await.unwrap();
    let r = super::super::code_env::context_reach(&w.app, &id);
    assert_eq!(r["cut"], false, "6 KB of notes alone still fits with the heading: {r}");
    let put = |kind: &str, name: &str, text: &str| super::super::code_env::context_add(State(w.app.clone()), user(), pid(&id), Json(json!({ "kind": kind, "name": name, "text": text })));
    let _ = put("md", "long.md", &"line of text\n".repeat(900)).await.unwrap();
    let r = super::super::code_env::context_reach(&w.app, &id);
    assert_eq!(r["cut"], true, "{r}");
    assert!(r["sent"].as_u64().unwrap() < r["total"].as_u64().unwrap() && r["sent"].as_u64().unwrap() <= 8 * 1024, "{r}");
    let list = super::super::code_env::context_list(State(w.app.clone()), hood::Reader { caller: Caller::User, from: None }, pid(&id)).await.unwrap().0;
    assert_eq!(list["reach"], r);
    cleanup(&w);
}
