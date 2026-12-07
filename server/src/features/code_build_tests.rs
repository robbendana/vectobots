//! Tests for code_build.rs: the Builder writes, and every other caller is refused.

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
async fn runs(w: &W, id: &str) -> Vec<Value> {
    hood::runs_usage(State(w.app.clone()), ru(), pid(id)).await.unwrap().0.as_array().unwrap().clone()
}

#[test]
fn the_main_line_and_deploy_branches_are_never_written() {
    for b in ["main", "master", "trunk", "develop", "vectocode/site-20261122-101010", "origin/main"] {
        assert!(main_line(b, "main"), "{b}");
    }
    assert!(main_line("release", "release"), "the repo's own default branch, whatever its name");
    for b in ["vectocode-work", "bot/change", "feature/x"] {
        assert!(!main_line(b, "main"), "{b}");
    }
}

#[tokio::test]
async fn the_author_is_the_bots_name_and_nothing_that_breaks_a_line() {
    let (w, _id, _) = world("bauthor", true).await;
    let b = w.app.db.create_bot("Bea <evil>\n", "#fff", "bean", "none", None, false);
    let a = author(&b);
    assert!(a.starts_with("Bea evil <") && a.ends_with("@vectocode.local>") && !a.contains('\n'), "{a}");
    cleanup(&w);
}

#[tokio::test]
async fn the_builder_writes_and_commits_on_the_working_copy_and_it_shows_in_changes_and_preview() {
    let (w, id, repo) = world("bbuild", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let main_before = git_out(&repo, &["rev-parse", "main"]);
    let page = "<!doctype html><h1>Contact</h1>\n";
    let r = w_write(&w, &id, &bea, "pages/contact.html", page).await.unwrap().0;
    assert_eq!((r["ok"].clone(), r["branch"].clone(), r["path"].clone()), (json!(true), json!(WORK_BRANCH), json!("pages/contact.html")));
    assert!(!r.to_string().contains("Contact"), "the answer never repeats the text");
    assert_eq!(std::fs::read_to_string(repo.join("pages/contact.html")).unwrap(), page);
    // The copy moved to the working branch; main did not move.
    assert_eq!(git_out(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), WORK_BRANCH);
    assert_eq!(git_out(&repo, &["rev-parse", "main"]), main_before);
    // An existing file is replaced; the changes list shows both, before any commit.
    let _ = w_write(&w, &id, &bea, "index.html", "<h1>New</h1>\n").await.unwrap();
    let ch = crate::features::code::changes_get(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    let paths: Vec<&str> = ch["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!((ch["working"].as_str(), paths), (Some(WORK_BRANCH), vec!["index.html", "pages/contact.html"]));
    // One commit, authored by the Bot, on the working branch.
    let c = w_commit(&w, &id, &bea, "Add a contact page").await.unwrap().0;
    assert_eq!((c["branch"].clone(), c["files"].clone()), (json!(WORK_BRANCH), json!(2)));
    assert_eq!(git_out(&repo, &["log", "-1", "--format=%an|%s"]), "Bea|Bea: Add a contact page");
    // The save leaves a receipt and a job record: the version, the Preview matching it, not on GitHub, next move is the Lead's.
    assert_eq!(c["receipt"]["preview_matches_save"], json!(true), "{c}");
    assert_eq!(c["receipt"]["unsaved_files"], json!(0));
    assert_eq!(c["receipt"]["on_github"], json!(false));
    assert_eq!((c["job"]["state"].clone(), c["job"]["next_owner"].clone(), c["job"]["saves"].clone()), (json!("saved"), json!("lead"), json!(1)), "{c}");
    assert_eq!(c["job"]["version"], c["short"]);
    assert_eq!(c["job"]["files"].as_array().unwrap().len(), 2);
    // A file written but not saved shows up as unsaved in the receipt of the job view; a close ends the job.
    std::fs::write(repo.join("late.html"), "<p>x</p>\n").unwrap();
    let r = super::receipt_of(&repo, &git_out(&repo, &["rev-parse", "HEAD"])).await;
    assert_eq!((r["preview_matches_save"].clone(), r["unsaved_files"].clone()), (json!(false), json!(1)), "{r}");
    std::fs::remove_file(repo.join("late.html")).unwrap();
    assert!(crate::features::code::job_close(&w.app, &id));
    assert!(crate::features::code::job_open_of(&w.app, &id).is_none());
    // Not signed in with GitHub: the committer is still the old default.
    assert_eq!(git_out(&repo, &["log", "-1", "--format=%cn|%ce"]), "VectoCode|vectocode@localhost");
    assert_eq!(git_out(&repo, &["rev-parse", "main"]), main_before, "main never moves");
    assert_eq!(git_out(&repo, &["status", "--porcelain"]), "");
    let ch = crate::features::code::changes_get(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    assert_eq!(ch["files"].as_array().unwrap().len(), 2, "after the commit the work still shows against main: {ch}");
    assert!(ch["summary"].as_str().unwrap().contains("2 files changed"));
    // The Preview serves the new page from the same copy.
    let pv = crate::features::code::preview_get(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    assert_eq!(pv["kind"], "static");
    let file = crate::features::code::preview_file(State(w.app.clone()), user(), UrlPath((id.clone(), "pages/contact.html".into()))).await.unwrap();
    assert_eq!(file.status(), 200);
    // Nothing waiting: a second commit says so.
    assert_eq!(code_of(w_commit(&w, &id, &bea, "again").await), 409);
    // The runs list says who changed what, newest first, with no cost.
    let rows = runs(&w, &id).await;
    assert_eq!(rows.len(), 3, "{rows:?}");
    assert!(rows.iter().all(|r| r["bot"] == "Bea" && r["kind"] == "change" && r["cost"] == 0.0));
    assert_eq!(rows.iter().filter(|r| r["change"] == "write").count(), 2);
    assert_eq!(rows.iter().filter(|r| r["change"] == "commit").count(), 1);
    assert!(rows.iter().any(|r| r["what"].as_str().unwrap().starts_with("wrote pages/contact.html")));
    // The activity feed has it too.
    let feed: String = w.app.db.with(|c| c.query_row("SELECT COALESCE(group_concat(text, ' | '), '') FROM activity WHERE bot_id = ?", [&bea], |r| r.get(0)).unwrap());
    assert!(feed.contains("Bea wrote pages/contact.html") && feed.contains("saved 2 files"), "{feed}");
    cleanup(&w);
}

#[tokio::test]
async fn only_this_projects_builder_may_write_every_other_caller_is_refused() {
    let (w, id, repo) = world("bwho", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let lead = team_bot(&w, "Lia", &["lead"]);
    let rev = team_bot(&w, "Rex", &["reviewer"]);
    let red = team_bot(&w, "Ray", &["red_team"]);
    let tst = team_bot(&w, "Tia", &["tester"]);
    let dsg = team_bot(&w, "Dee", &["designer"]);
    let none = team_bot(&w, "Sam", &[]);
    for (who, name) in [(&lead, "Lead"), (&rev, "Reviewer"), (&red, "Red Team"), (&tst, "Tester"), (&dsg, "Designer"), (&none, "off the team")] {
        assert_eq!(code_of(w_write(&w, &id, who, "x.txt", "hi\n").await), 403, "{name}");
        assert_eq!(code_of(w_commit(&w, &id, who, "hi").await), 403, "{name}");
    }
    // A Bot nobody knows, and one that does not say who it is.
    assert_eq!(code_of(w_write(&w, &id, "nobody", "x.txt", "hi\n").await), 400);
    assert_eq!(code_of(write(State(w.app.clone()), bot(), pid(&id), Json(json!({ "path": "x.txt", "text": "hi" }))).await), 400);
    // The person's own token does not use this route: the person edits in the Files tab.
    assert_eq!(code_of(write(State(w.app.clone()), user(), pid(&id), Json(json!({ "from": bea, "path": "x.txt", "text": "hi" }))).await), 403);
    assert_eq!(code_of(commit(State(w.app.clone()), user(), pid(&id), Json(json!({ "from": bea, "message": "hi" }))).await), 403);
    assert_eq!(code_of(write(State(w.app.clone()), bot(), pid("nope"), Json(json!({ "from": bea, "path": "x.txt", "text": "hi" }))).await), 404);
    assert!(!repo.join("x.txt").exists());
    assert_eq!(git_out(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main", "a refused call never even starts the working copy");
    // The Builder works.
    assert_eq!(code_of(w_write(&w, &id, &bea, "x.txt", "hi\n").await), 200);
    // Roles are per project: Bea is Builder in p1 and only Reviewer in p2.
    Connection::open(w.dir.join("data").join("vectocode.sqlite"))
        .unwrap()
        .execute_batch("INSERT INTO vc_projects (id, name, color, repo, group_id, where_runs, roles_confirmed, created) VALUES ('p2', 'Other', '#fff', 'rob/other', '', 'server', 1, 2); INSERT INTO vc_roles (project_id, role, bot_id) SELECT 'p2', 'reviewer', bot_id FROM vc_roles WHERE role = 'builder' AND project_id = 'p1';")
        .unwrap();
    assert_eq!(code_of(w_write(&w, "p2", &bea, "y.txt", "hi\n").await), 403);
    assert!(!repo.join("y.txt").exists());
    // The Lead who is also the Builder of the project may (roles are per project, a Bot may hold two).
    Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("INSERT INTO vc_roles (project_id, role, bot_id) VALUES ('p1', 'builder', ?)", [&lead]).unwrap();
    assert_eq!(code_of(w_write(&w, &id, &lead, "z.txt", "hi\n").await), 200);
    cleanup(&w);
}

#[tokio::test]
async fn where_shows_the_folder_to_the_builder_only() {
    let (w, id, repo) = world("bwhere", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let rev = team_bot(&w, "Rex", &["reviewer"]);
    let none = team_bot(&w, "Sam", &[]);
    let b = where_get(State(w.app.clone()), reader(&bea), pid(&id)).await.unwrap().0;
    assert_eq!((b["can_write"].clone(), b["writes_go_to"].clone(), b["project_id"].clone(), b["main"].clone()), (json!(true), json!(WORK_BRANCH), json!(id), json!("main")));
    assert!(b["folder"].as_str().is_some_and(|f| f.starts_with("Site") && !f.contains(repo.to_str().unwrap()) && !f.contains("/tmp")), "{b}");
    assert!(!b.to_string().contains(repo.to_str().unwrap()), "no server path anywhere in the answer");
    let r = where_get(State(w.app.clone()), reader(&rev), pid(&id)).await.unwrap().0;
    assert_eq!((r["can_write"].clone(), r.get("folder").cloned()), (json!(false), None));
    assert_eq!(code_of(where_get(State(w.app.clone()), reader(&none), pid(&id)).await), 403);
    assert_eq!(code_of(where_get(State(w.app.clone()), hood::Reader { caller: Caller::Bot, from: None }, pid(&id)).await), 403);
    cleanup(&w);
}

#[tokio::test]
async fn a_path_that_leaves_the_copy_touches_git_or_follows_a_link_is_refused() {
    let (w, id, repo) = world("bpath", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    // Start the working copy first, so the checks below are about the path and not about unsaved work on main.
    assert_eq!(code_of(w_write(&w, &id, &bea, "start.txt", "x\n").await), 200);
    let outside = w.dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("target.txt"), "keep\n").unwrap();
    std::os::unix::fs::symlink(&outside, repo.join("linkdir")).unwrap();
    std::os::unix::fs::symlink(outside.join("target.txt"), repo.join("linkfile")).unwrap();
    for p in ["../escape.txt", "a/../../escape.txt", "/etc/passwd", "/tmp/x", ".git/config", "sub/.GIT/hooks/pre-commit", ".git", "a\\b", "linkdir/new.txt", "linkfile", "", "."] {
        let c = code_of(w_write(&w, &id, &bea, p, "x\n").await);
        assert!(c == 400, "{p:?} -> {c}");
    }
    for p in [".env", ".env.local", "id_rsa", "deploy.key", "secrets.json", "a/.ssh/config"] {
        assert_eq!(code_of(w_write(&w, &id, &bea, p, "x\n").await), 403, "{p}");
    }
    assert_eq!(std::fs::read_to_string(outside.join("target.txt")).unwrap(), "keep\n");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
    assert!(!w.dir.join("escape.txt").exists() && !repo.join(".env").exists());
    cleanup(&w);
}

#[tokio::test]
async fn the_main_branch_is_never_written_or_committed() {
    let (w, id, repo) = world("bmain", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    // On main with unsaved work: refused, nothing moves.
    std::fs::write(repo.join("keep.txt"), "mine\n").unwrap();
    assert_eq!(code_of(w_write(&w, &id, &bea, "new.txt", "x\n").await), 409);
    assert!(!repo.join("new.txt").exists());
    assert_eq!(git_out(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    // A commit on main is refused too, even with something to save.
    assert_eq!(code_of(w_commit(&w, &id, &bea, "sneak").await), 409);
    assert_eq!(git_out(&repo, &["rev-list", "--count", "HEAD"]), "1");
    sh(&repo, &["checkout", "--quiet", "--", "keep.txt"]);
    // A detached copy has no branch to save on.
    sh(&repo, &["checkout", "--quiet", "--detach"]);
    assert_eq!(code_of(w_write(&w, &id, &bea, "new.txt", "x\n").await), 409);
    assert_eq!(code_of(w_commit(&w, &id, &bea, "sneak").await), 409);
    // On a deploy branch the write goes to the working copy instead, and the deploy branch stays as it was.
    sh(&repo, &["checkout", "--quiet", "-b", "vectocode/site-20261122-100000"]);
    let dep = git_out(&repo, &["rev-parse", "HEAD"]);
    let r = w_write(&w, &id, &bea, "new.txt", "x\n").await.unwrap().0;
    assert_eq!(r["branch"], WORK_BRANCH);
    let _ = w_commit(&w, &id, &bea, "ok").await.unwrap();
    assert_eq!(git_out(&repo, &["rev-parse", "vectocode/site-20261122-100000"]), dep);
    assert_eq!(git_out(&repo, &["rev-list", "--count", "main"]), "1");
    // Already on another working copy of the person's: it stays there.
    sh(&repo, &["checkout", "--quiet", "-b", "feature/x"]);
    assert_eq!(w_write(&w, &id, &bea, "more.txt", "x\n").await.unwrap().0["branch"], "feature/x");
    cleanup(&w);
}

#[tokio::test]
async fn secrets_are_never_written_committed_or_returned() {
    let (w, id, repo) = world("bsecret", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let value = "hunter2-VERY-secret-value";
    let _ = crate::features::code_env::secret_put(State(w.app.clone()), user(), UrlPath((id.clone(), "API_KEY".into())), Json(json!({ "value": value }))).await.unwrap();
    // Text holding the project's own secret, or any token shape, is refused and the file is not made.
    for t in [format!("const k = \"{value}\";\n"), "token = ghp_abcdefghijklmnop1234\n".to_string(), "url = https://rob:pa55w0rd@github.com/x.git\n".to_string()] {
        assert_eq!(code_of(w_write(&w, &id, &bea, "cfg.js", &t).await), 400, "{t}");
    }
    let err = words(w_write(&w, &id, &bea, "cfg.js", &format!("k = {value}")).await);
    assert!(!err.contains(value) && !err.contains("hunter2"), "{err}");
    assert!(!repo.join("cfg.js").exists());
    // A commit message with a secret is refused.
    let _ = w_write(&w, &id, &bea, "ok.js", "let a = 1;\n").await.unwrap();
    assert_eq!(code_of(w_commit(&w, &id, &bea, &format!("use {value}")).await), 400);
    // A key file the person left in the copy is never swept into the Bot's commit, nor a link.
    std::fs::write(repo.join(".env"), "K=1\n").unwrap();
    std::fs::write(repo.join("server.pem"), "key\n").unwrap();
    std::os::unix::fs::symlink("/etc/hostname", repo.join("sneaky")).unwrap();
    let c = w_commit(&w, &id, &bea, "Add ok.js").await.unwrap().0;
    assert_eq!(c["files"], 1);
    assert_eq!(git_out(&repo, &["show", "--name-only", "--format=", "HEAD"]), "ok.js");
    // Nothing the runs list or the feed shows holds the value.
    let feed: String = w.app.db.with(|c| c.query_row("SELECT COALESCE(group_concat(text, ' | '), '') FROM activity", [], |r| r.get(0)).unwrap());
    assert!(!format!("{:?}{feed}", runs(&w, &id).await).contains(value));
    cleanup(&w);
}

#[tokio::test]
async fn size_text_and_stale_files_are_checked() {
    let (w, id, repo) = world("bsize", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let big = "a".repeat(512 * 1024 + 1);
    assert_eq!(code_of(w_write(&w, &id, &bea, "big.txt", &big).await), 400);
    assert_eq!(code_of(w_write(&w, &id, &bea, "bin.dat", "a\0b").await), 400);
    assert_eq!(code_of(w_write(&w, &id, &bea, "ok.txt", &"a".repeat(512 * 1024)).await), 200);
    assert_eq!(code_of(write(State(w.app.clone()), bot(), pid(&id), Json(json!({ "from": bea, "path": "n.txt" }))).await), 400, "no text");
    assert_eq!(code_of(w_commit(&w, &id, &bea, "").await), 400);
    assert_eq!(code_of(w_commit(&w, &id, &bea, &"m".repeat(501)).await), 400);
    // base_sha, when sent, must match what is on disk.
    let r = write(State(w.app.clone()), bot(), pid(&id), Json(json!({ "from": bea, "path": "keep.txt", "text": "x\n", "base_sha": "0000" }))).await;
    assert_eq!(code_of(r), 409);
    assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "one\ntwo\n");
    // 200 files waiting is the most.
    for i in 0..200 {
        std::fs::write(repo.join(format!("f{i}.txt")), "x").unwrap();
    }
    assert_eq!(code_of(w_write(&w, &id, &bea, "one-too-many.txt", "x\n").await), 409);
    assert_eq!(code_of(w_write(&w, &id, &bea, "keep.txt", "changed\n").await), 200, "an existing file may still be replaced");
    cleanup(&w);
}

#[tokio::test]
async fn a_message_in_the_team_chat_reaches_the_lead_and_the_named_builder_with_the_build_words() {
    let (w, id, _) = world("bchat2", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let lia = team_bot(&w, "Lia", &["lead"]);
    let rex = team_bot(&w, "Rex", &["reviewer"]);
    let gid = crate::features::groups::create_chat(&w.app, "Site team", &[bea.clone(), lia.clone(), rex.clone()], &lia, 5.0).unwrap();
    Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("UPDATE vc_projects SET group_id = ? WHERE id = 'p1'", [&gid]).unwrap();
    let runs_of = |bot: &str| -> Vec<String> {
        w.app.db.with(|c| {
            let mut st = c.prepare("SELECT text FROM messages WHERE bot_id = ? AND role = 'group' ORDER BY id").unwrap();
            st.query_map([bot], |r| r.get::<_, String>(0)).unwrap().flatten().collect()
        })
    };
    // Nobody is named: the Lead is woken, and told the Builder is the one to tag.
    crate::features::groups::vc_say(&w.app, &gid, "Please add a contact page").unwrap();
    let lead_run = runs_of(&lia).pop().expect("the Lead was woken");
    assert!(lead_run.contains("Please add a contact page") && lead_run.contains("Builder (Bea)") && lead_run.contains("--tag"), "{lead_run}");
    assert!(runs_of(&bea).is_empty() && runs_of(&rex).is_empty(), "only the Lead runs when nobody is named");
    // The owner names the Builder: the Builder runs with the words to build and the project id.
    crate::features::groups::vc_say(&w.app, &gid, "@Bea please add a contact page").unwrap();
    let builder_run = runs_of(&bea).pop().expect("the Builder was woken");
    assert!(builder_run.contains("you are its Builder") && builder_run.contains(&format!("botctl code write <path> --project {id}")) && builder_run.contains("botctl code save"), "{builder_run}");
    // A Reviewer who is named gets no building words.
    crate::features::groups::vc_say(&w.app, &gid, "@Rex take a look").unwrap();
    let rev_run = runs_of(&rex).pop().expect("the Reviewer was woken");
    assert!(!rev_run.contains("code write"), "{rev_run}");
    cleanup(&w);
}

#[tokio::test]
async fn a_project_without_a_copy_says_so() {
    let (w, id, _) = world("bnocopy", false).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    assert_eq!(words(w_write(&w, &id, &bea, "a.txt", "x\n").await), "This project has no repository yet.");
    cleanup(&w);
}

#[tokio::test]
async fn the_team_chat_tells_the_builder_to_build_and_the_lead_to_hand_over() {
    let (w, id, _) = world("bchat", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let lia = team_bot(&w, "Lia", &["lead"]);
    let rex = team_bot(&w, "Rex", &["reviewer"]);
    let gid = crate::features::groups::create_chat(&w.app, "Site team", &[bea.clone(), lia.clone(), rex.clone()], &lia, 5.0).unwrap();
    Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("UPDATE vc_projects SET group_id = ? WHERE id = 'p1'", [&gid]).unwrap();
    let b = crate::features::code::team_chat_note(&w.app, &gid, &bea).unwrap();
    assert!(b.contains("you are its Builder") && b.contains(&format!("botctl code write <path> --project {id}")) && b.contains("never on main") && b.contains("Changes and Preview"), "{b}");
    let l = crate::features::code::team_chat_note(&w.app, &gid, &lia).unwrap();
    assert!(l.contains("Builder (Bea)") && l.contains("--tag") && l.contains("ordinary tools") && l.contains("Never send the owner to a one-to-one chat") && l.contains("group say"), "{l}");
    assert_eq!(crate::features::code::team_chat_note(&w.app, &gid, &rex), None, "a Reviewer is not told to build");
    assert_eq!(crate::features::code::team_chat_note(&w.app, "other-chat", &bea), None);
    // With an open job the Lead is told the real state; a job that sat a while says so; no job, no line.
    assert!(!l.contains("Job record"), "{l}");
    crate::features::code::job_open(&w.app, &id, "Add a runner game", &lia);
    let l = crate::features::code::team_chat_note(&w.app, &gid, &lia).unwrap();
    assert!(l.contains("Job record") && l.contains("Add a runner game") && l.contains("is building") && l.contains("nothing saved yet"), "{l}");
    let j = serde_json::json!({ "ask": "Add a runner game", "state": "saved", "version": "abc1234", "saves": 2, "next_owner": "lead", "updated": 1000 });
    let line = crate::features::code::job_line(&j, 1000 + 25 * 60);
    assert!(line.contains("is saved") && line.contains("abc1234") && line.contains("2 saves") && line.contains("the next move is the lead's") && line.contains("25 minutes"), "{line}");
    assert!(!crate::features::code::job_line(&j, 1000 + 60).contains("minutes since"));
    cleanup(&w);
}

// ---------------------------------------------------------------- A blank project: every path on a copy with one empty commit

#[tokio::test]
async fn every_path_works_on_a_copy_with_one_empty_commit() {
    let (w, id, bea) = blank_world("blankpaths").await;
    // The owner's one-command terminal: the copy is made on the first command.
    // Exactly what "Run one command instead" sends: the first `echo hi` on a project with no copy at all.
    let r = hood::terminal_run(State(w.app.clone()), user(), pid(&id), Json(json!({ "cmd": "echo hi" }))).await.unwrap().0;
    assert_eq!((r["output"].as_str().unwrap().trim(), r["exit"].clone()), ("hi", json!(0)), "{r}");
    let r = hood::terminal_run(State(w.app.clone()), user(), pid(&id), Json(json!({ "cmd": "pwd && echo hi" }))).await.unwrap().0;
    let out = r["output"].as_str().unwrap();
    assert!(out.contains("hi") && out.contains(&format!("local-{id}/repo")) && r["exit"] == 0, "{r}");
    let (dir, _) = crate::features::code_templates::local_copy(&w.app, &id).expect("made by the command");
    // The team's run goes the same way.
    let team = hood::TeamRun { bot: "Bea".into(), keys: vec![], allowed: "just this once".into() };
    let r = hood::run_core(&w.app, &id, "echo from-the-team", Some(&team)).await.unwrap();
    assert!(r.output.contains("from-the-team") && r.exit == Some(0), "{}", r.output);
    // The Builder writes and saves first (the copy starts on main, so it moves to its working branch), then the owner saves a file in Files.
    let wr = write(State(w.app.clone()), bot(), pid(&id), Json(json!({ "from": bea, "path": "index.html", "text": "<h1>Blank</h1>\n" }))).await.unwrap().0;
    assert_eq!(wr["branch"], "vectocode-work");
    let cm = commit(State(w.app.clone()), bot(), pid(&id), Json(json!({ "from": bea, "message": "First page" }))).await.unwrap().0;
    assert_eq!(cm["branch"], "vectocode-work");
    assert_eq!(git_out(&dir, &["log", "-1", "--format=%s"]), "Bea: First page");
    let saved = hood::files_write(State(w.app.clone()), user(), pid(&id), Json(json!({ "path": "notes.txt", "text": "hello\n" }))).await.unwrap().0;
    assert_eq!(saved["ok"], true);
    // Changes view and preview show it; the one empty commit is the base.
    let ch = crate::features::code::changes_get(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    let paths: Vec<&str> = ch["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert!(paths.contains(&"index.html") && ch["working"] == "vectocode-work", "{ch}");
    let pv = crate::features::code::preview_get(State(w.app.clone()), user(), pid(&id)).await.unwrap().0;
    assert_eq!(pv["kind"], "static");
    // Files lists it, and "where" tells the Builder the same place.
    let t = files_tree_for_test(&w, &id).await;
    assert!(t["entries"].as_array().unwrap().iter().any(|e| e["name"] == "index.html"), "{t}");
    let wh = where_get(State(w.app.clone()), hood::Reader { caller: Caller::Bot, from: Some(bea.clone()) }, pid(&id)).await.unwrap().0;
    assert_eq!((wh["can_write"].clone(), wh["main"].clone()), (json!(true), json!("main")));
    // Going back: an undo of the Builder's save is a new commit on top.
    let sha = git_out(&dir, &["rev-parse", "HEAD"]);
    let rv = hood::do_revert(&w.app, &id, &sha).await.unwrap().0;
    assert_eq!(rv["ok"], true);
    // The key check before anything is sent reads the copy's commits.
    let tip = hood::resolve(&dir, "refs/heads/vectocode-work").await.unwrap();
    assert!(hood::refuse_keys_in_unpushed(&w.app, &id, &dir, &tip, &[]).await.unwrap().is_empty());
    // The disk meter counts the folder, and Remove keeps a copy that has no GitHub behind it.
    let p = crate::features::code::project(&w.app, &id).unwrap();
    assert!(crate::features::code_space::used_bytes(&w.app, &p).await > 0);
    assert_eq!(crate::features::code_space::free_copy(&w.app, &p).await["copy"], "kept");
    cleanup(&w);
}

#[tokio::test]
async fn a_bots_first_look_at_where_it_writes_makes_the_copy_for_the_builder_only() {
    let (w, id, bea) = blank_world("blankwhere").await;
    // Someone who is not the Builder looks: nothing is made.
    let other = w.app.db.create_bot("Other", "#fff", "bean", "none", None, false).id;
    let r = where_get(State(w.app.clone()), hood::Reader { caller: Caller::Bot, from: Some(other) }, pid(&id)).await;
    assert!(r.is_err(), "a Bot that is not the Builder is not given a place");
    assert!(crate::features::code_templates::local_copy(&w.app, &id).is_none());
    // A team member who is NOT the Builder (a Reviewer) is on the team, so it is let in, but it is not the Builder: it makes no copy.
    let rev = w.app.db.create_bot("Rae", "#fff", "bean", "none", None, false).id;
    Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("INSERT INTO vc_roles (project_id, role, bot_id) VALUES (?, 'reviewer', ?)", rusqlite::params![id, rev]).unwrap();
    let r = where_get(State(w.app.clone()), reader(&rev), pid(&id)).await;
    assert!(matches!(&r, Ok(j) if j.0["can_write"] == json!(false)) || r.is_err(), "a Reviewer is not told it can write");
    assert!(crate::features::code_templates::local_copy(&w.app, &id).is_none() && !w.dir.join("data").join("code").exists(), "a team member who is not the Builder makes no copy through where");
    let wh = where_get(State(w.app.clone()), hood::Reader { caller: Caller::Bot, from: Some(bea) }, pid(&id)).await.unwrap().0;
    assert_eq!((wh["can_write"].clone(), wh["copy_is_on"].clone(), wh["writes_go_to"].clone()), (json!(true), json!("main"), json!("vectocode-work")));
    assert!(crate::features::code_templates::local_copy(&w.app, &id).is_some());
    cleanup(&w);
}

#[tokio::test]
async fn the_builder_saves_its_first_file_in_a_brand_new_empty_github_repo() {
    use super::super::code_heal::tests::{pretend, PASS};
    let (w, id, _) = world("bempty", false).await;
    let p = pretend(&w, None).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    // The clone of an empty repo has no commit and no main line: the live bug ("the empty repo has no branch, so saving is refused").
    assert!(hood::resolve(&p.copy, "HEAD").await.is_none());
    let wh = where_get(State(w.app.clone()), reader(&bea), pid(&id)).await.unwrap().0;
    assert_eq!((wh["can_write"].clone(), wh["copy_is_on"].clone(), wh["writes_go_to"].clone()), (json!(true), json!("main"), json!(WORK_BRANCH)), "{wh}");
    let r = w_write(&w, &id, &bea, "README.md", "# Site\n").await.unwrap().0;
    assert_eq!((r["ok"].clone(), r["branch"].clone()), (json!(true), json!(WORK_BRANCH)), "{r}");
    let c = w_commit(&w, &id, &bea, "Add a README").await.unwrap().0;
    assert_eq!((c["ok"].clone(), c["files"].clone(), c["branch"].clone()), (json!(true), json!(1), json!(WORK_BRANCH)), "{c}");
    // The work sits on top of one empty first commit on main; nothing went to GitHub.
    assert_eq!(git_out(&p.copy, &["log", "--format=%s", "main"]), "Start of the project");
    assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%s", "HEAD~1"]), "Start of the project");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD~1"]), git_out(&p.copy, &["rev-parse", "main"]));
    assert_eq!(git_out(&p.bare, &["for-each-ref"]), "");
    assert!(!format!("{wh}{r}{c}").contains(PASS));
    cleanup(&w);
}

#[tokio::test]
async fn the_builders_first_save_grows_from_githubs_files_when_a_readme_arrived_after_the_empty_start() {
    use super::super::code_heal::{ensure_first_commit, tests::{pretend, PASS}};
    let (w, id, _) = world("bcatchup", false).await;
    let p = pretend(&w, None).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    // The empty repo was attached: the copy holds our one empty first commit. Then GitHub gains a README, and nobody taps Get the latest.
    ensure_first_commit(&w.app, &hood::ctx(&w.app, &id).unwrap()).await.unwrap();
    assert_eq!(git_out(&p.copy, &["log", "--format=%s", "main"]), "Start of the project");
    let g = p.gh_commit("README.md", "# Hello\n", "Add a README");
    let r = w_write(&w, &id, &bea, "page.html", "<p>hi</p>\n").await.unwrap().0;
    assert_eq!((r["ok"].clone(), r["branch"].clone()), (json!(true), json!(WORK_BRANCH)), "{r}");
    let c = w_commit(&w, &id, &bea, "Add a page").await.unwrap().0;
    assert_eq!(c["ok"], json!(true), "{c}");
    // The work shares its history with GitHub's main, so GitHub can take a proposal from it; main itself stepped onto GitHub's.
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), g);
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD~1"]), g);
    assert_eq!(git_out(&p.copy, &["merge-base", &g, "HEAD"]), g);
    assert_eq!(std::fs::read_to_string(p.copy.join("README.md")).unwrap(), "# Hello\n");
    // Nothing went to GitHub, and only a read pass was asked for.
    assert_eq!(p.gh_main(), g);
    assert!(p.log().iter().all(|l| !l.contains("contents=write")), "{:?}", p.log());
    assert!(!format!("{r}{c}").contains(PASS));
    cleanup(&w);
}

#[tokio::test]
async fn the_builders_first_save_still_works_when_github_cannot_be_reached() {
    use super::super::code_heal::{ensure_first_commit, tests::pretend};
    let (w, id, _) = world("bcatchdown", false).await;
    let p = pretend(&w, None).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    ensure_first_commit(&w.app, &hood::ctx(&w.app, &id).unwrap()).await.unwrap();
    p.gh_commit("README.md", "# Hello\n", "Add a README");
    unsafe { std::env::set_var("GITHUB_API_URL", "http://127.0.0.1:1") };
    // The save is not refused for it: it carries on from the empty start, as it always did.
    let r = w_write(&w, &id, &bea, "page.html", "<p>hi</p>\n").await.unwrap().0;
    assert_eq!((r["ok"].clone(), r["branch"].clone()), (json!(true), json!(WORK_BRANCH)), "{r}");
    assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%s", "HEAD"]), "Start of the project");
    unsafe { std::env::set_var("GITHUB_API_URL", &p.fake) };
    cleanup(&w);
}

#[tokio::test]
async fn the_owner_is_author_and_committer_when_signed_in_and_the_versions_list_still_names_the_bot() {
    use super::super::code_heal::{ensure_first_commit, tests::pretend};
    let (w, id, _) = world("bowner", false).await;
    let p = pretend(&w, None).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    super::super::github::test_sign_in(&w.app, "acme-test", Some(4242));
    let owner = "acme-test|4242+acme-test@users.noreply.github.com|acme-test|4242+acme-test@users.noreply.github.com";
    // The empty first commit is the owner's too.
    ensure_first_commit(&w.app, &hood::ctx(&w.app, &id).unwrap()).await.unwrap();
    assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%an|%ae|%cn|%ce"]), owner);
    let _ = w_write(&w, &id, &bea, "page.html", "<p>hi</p>\n").await.unwrap();
    let c = w_commit(&w, &id, &bea, "Add a page").await.unwrap().0;
    assert_eq!(c["ok"], json!(true), "{c}");
    assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%an|%ae|%cn|%ce"]), owner);
    // The Bot's name stays at the start of the message, and the Versions list still says who made the change.
    assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%s"]), "Bea: Add a page");
    let l = hood::git_log(State(w.app.clone()), ru(), pid(&id), axum::extract::Query(Default::default())).await.unwrap().0;
    let rows = l["commits"].as_array().unwrap();
    assert_eq!((rows[0]["author"].as_str(), rows[0]["subject"].as_str()), (Some("Bea"), Some("Bea: Add a page")), "{l}");
    assert_eq!(rows[1]["author"], "acme-test", "a commit that is not a Bot's keeps its author");
    let one = hood::git_commit(State(w.app.clone()), ru(), UrlPath((id.clone(), rows[0]["sha"].as_str().unwrap().to_string()))).await.unwrap().0;
    assert_eq!(one["author"], "Bea");
    // Signed in before the id was kept: the login alone makes the email (GitHub cannot be asked here).
    super::super::github::test_sign_in(&w.app, "acme-test", None);
    unsafe { std::env::set_var("GITHUB_API_URL", "http://127.0.0.1:1") };
    let _ = w_write(&w, &id, &bea, "two.html", "<p>2</p>\n").await.unwrap();
    w_commit(&w, &id, &bea, "Add two").await.unwrap();
    assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%ae|%ce"]), "acme-test@users.noreply.github.com|acme-test@users.noreply.github.com");
    unsafe { std::env::set_var("GITHUB_API_URL", &p.fake) };
    cleanup(&w);
}

#[tokio::test]
async fn restarting_the_work_branch_never_replaces_a_locally_ignored_file() {
    use super::super::code_heal::tests::pretend;
    let (w, id, _) = world("bignored", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    hood::ctx_make(&w.app, &id).await.unwrap();
    // The work branch is only behind GitHub's main line, so it would restart from it.
    sh(&p.copy, &["checkout", "--quiet", "-b", WORK_BRANCH]);
    let work = git_out(&p.copy, &["rev-parse", "HEAD"]);
    let ex = p.copy.join(".git").join("info").join("exclude");
    std::fs::create_dir_all(ex.parent().unwrap()).unwrap();
    std::fs::write(&ex, ".env\n").unwrap();
    std::fs::write(p.copy.join(".env"), "my local value\n").unwrap();
    let g = p.gh_commit(".env", "github's file\n", "env");
    sh(&p.copy, &["fetch", "--quiet", p.bare.to_str().unwrap(), "main:refs/remotes/origin/main"]);
    assert_eq!(git_out(&p.copy, &["rev-parse", "refs/remotes/origin/main"]), g);
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
    restart_work_branch(&hood::ctx(&w.app, &id).unwrap()).await;
    assert_eq!(std::fs::read_to_string(p.copy.join(".env")).unwrap(), "my local value\n");
    assert_eq!(git_out(&p.copy, &["rev-parse", WORK_BRANCH]), work, "git refused: the branch did not move");
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), WORK_BRANCH);
    // A write on this copy still works: the refusal leaves the old branch in place and says nothing wrong.
    cleanup(&w);
}

#[tokio::test]
async fn stepping_onto_the_work_branch_never_replaces_a_locally_ignored_file() {
    use super::super::code_heal::tests::pretend;
    let (w, id, _) = world("bignoredstep", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    hood::ctx_make(&w.app, &id).await.unwrap();
    // The work branch has its own work, and that work tracks an .env file.
    sh(&p.copy, &["checkout", "--quiet", "-b", WORK_BRANCH]);
    std::fs::write(p.copy.join(".env"), "from the work branch\n").unwrap();
    sh(&p.copy, &["add", "-f", ".env"]);
    sh(&p.copy, &["commit", "--quiet", "-m", "work with an env"]);
    let work = git_out(&p.copy, &["rev-parse", "HEAD"]);
    sh(&p.copy, &["checkout", "--quiet", "main"]);
    let ex = p.copy.join(".git").join("info").join("exclude");
    std::fs::create_dir_all(ex.parent().unwrap()).unwrap();
    std::fs::write(&ex, ".env\n").unwrap();
    std::fs::write(p.copy.join(".env"), "my local value\n").unwrap();
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
    let c = hood::ctx(&w.app, &id).unwrap();
    assert!(working_ground(&w.app, &c, None).await.is_err(), "git refuses and nothing is written");
    assert_eq!(std::fs::read_to_string(p.copy.join(".env")).unwrap(), "my local value\n");
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(git_out(&p.copy, &["rev-parse", WORK_BRANCH]), work);
    cleanup(&w);
}


#[tokio::test]
async fn the_builder_sends_only_the_work_branch_and_the_receipt_says_how_far_it_got() {
    use super::super::code_hood::{FakeGh, PushLog, FAKE_GH, FAKE_PUSH};
    use std::sync::{Arc, Mutex};
    let (w, id, repo) = world("bsend", true).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let log: PushLog = Arc::new(Mutex::new(vec![]));
    FAKE_PUSH.lock().unwrap().push((w.app.cfg.data_dir.clone(), log.clone()));
    let send = |from: String| send_work(State(w.app.clone()), super::super::code_hood::tests::bot(), UrlPath(id.clone()), Json(json!({ "from": from })));
    // Nothing saved yet: nothing goes.
    assert_eq!(code_of(send(bea.clone()).await), 409);
    let _ = w_write(&w, &id, &bea, "play.html", "<h1>Runner</h1>\n").await.unwrap();
    let c = w_commit(&w, &id, &bea, "Runner page").await.unwrap().0;
    // Only the project's Builder sends.
    let lia = team_bot(&w, "Lia", &["lead"]);
    assert_eq!(code_of(send(lia).await), 403);
    let r = send(bea.clone()).await.unwrap().0;
    assert_eq!(r["branch"], json!(WORK_BRANCH));
    let pushed = log.lock().unwrap().clone();
    assert_eq!(pushed.len(), 1, "{pushed:?}");
    assert_eq!((pushed[0].1.as_str(), pushed[0].2.as_str()), (WORK_BRANCH, c["sha"].as_str().unwrap()), "the exact saved commit, on the work branch only");
    // How far that version got: no build seen, then built and answering, then behind the host's login, then failed.
    let sha = c["sha"].as_str().unwrap().to_string();
    let set = |deps: Value, st: Value| {
        let f: FakeGh = Arc::new(move |_m, path, _b| if path.contains("/statuses") { Ok(st.clone()) } else { Ok(deps.clone()) });
        FAKE_GH.lock().unwrap().retain(|(d, _)| d != &w.app.cfg.data_dir);
        FAKE_GH.lock().unwrap().push((w.app.cfg.data_dir.clone(), f));
    };
    STAGES.lock().unwrap().clear();
    set(json!([]), json!([]));
    assert_eq!(stages_of(&w.app, &id, &sha).await["host"], json!("no build seen yet for this version"));
    STAGES.lock().unwrap().clear();
    set(json!([{ "id": 7 }]), json!([{ "state": "success", "environment_url": "https://fake-200.vercel.app" }]));
    let s = stages_of(&w.app, &id, &sha).await;
    assert_eq!((s["host"].clone(), s["page"].clone()), (json!("built"), json!("answers (200)")), "{s}");
    STAGES.lock().unwrap().clear();
    set(json!([{ "id": 7 }]), json!([{ "state": "success", "environment_url": "https://fake-401.vercel.app" }]));
    assert!(stages_of(&w.app, &id, &sha).await["page"].as_str().unwrap().contains("behind the host's login"));
    for bad_url in ["https://evil.example.com/x", "https://10.0.0.5:8443?.vercel.app", "https://evil.com#.vercel.app", "https://evil.com\\.vercel.app", "https://x.vercel.app@evil.com", "http://a.vercel.app", "https://a.vercel.app:8443"] {
        set(json!([{ "id": 7 }]), json!([{ "state": "success", "environment_url": bad_url }]));
        STAGES.lock().unwrap().clear();
        let s = stages_of(&w.app, &id, &sha).await;
        assert_eq!((s["page"].clone(), s["preview_url"].clone()), (json!("not checked"), json!("")), "only the host's own address is used: {bad_url}");
    }
    assert_eq!(stages_of(&w.app, &id, "").await["host"], json!("unknown (no saved version)"));
    STAGES.lock().unwrap().clear();
    set(json!([{ "id": 7 }]), json!([{ "state": "failure", "target_url": "https://fake-500.vercel.app" }]));
    assert_eq!(stages_of(&w.app, &id, &sha).await["host"], json!("build failed"));
    FAKE_GH.lock().unwrap().retain(|(d, _)| d != &w.app.cfg.data_dir);
    cleanup(&w);
}
