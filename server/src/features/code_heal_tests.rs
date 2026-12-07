//! Tests for code_heal.rs: a copy with no first commit heals itself, and "Get the latest from GitHub".
//! GitHub is pretended: a local bare git repo is its files, and a tiny web server answers for its pass (token) calls.

use super::super::code_hood::tests::*;
use super::*;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{delete, post};
use axum::Router;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

/// The short-lived pass the pretend GitHub hands out. It must never show up anywhere.
pub(crate) const PASS: &str = "ghs_PASSVALUEdoNotLeak0123456789";
const GID: &str = "0123456789ab";

pub(crate) fn git_out(dir: &Path, args: &[&str]) -> String {
    let o = std::process::Command::new("git").args(args).current_dir(dir).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

fn pem() -> &'static str {
    static P: OnceLock<String> = OnceLock::new();
    P.get_or_init(|| {
        use rsa::pkcs1::EncodeRsaPrivateKey;
        let mut rng = rsa::rand_core::OsRng;
        rsa::RsaPrivateKey::new(&mut rng, 2048).unwrap().to_pkcs1_pem(rsa::pkcs8::LineEnding::LF).unwrap().to_string()
    })
}

/// A pretend GitHub for project `p1` of a `world(.., false)`: the repo `acme-test/site` (a bare git folder), its sign-in and
/// install in github.rs's own file, and the project's copy cloned from it the way github.rs clones (so an empty repo gives a
/// copy with no first commit: the live bug). Holds the lock that keeps other pretend-GitHub tests out until it is dropped.
pub(crate) struct Pretend {
    _lock: tokio::sync::MutexGuard<'static, ()>,
    pub(crate) bare: PathBuf,
    pub(crate) seed: PathBuf,
    pub(crate) copy: PathBuf,
    pub(crate) fake: String,
    log: Arc<Mutex<Vec<String>>>,
}

impl Pretend {
    /// What the pretend GitHub was asked (a pass, a pass given back), in order.
    pub(crate) fn log(&self) -> Vec<String> {
        self.log.lock().unwrap().clone()
    }

    /// Someone commits on GitHub (a new file or a new text) and it is now GitHub's main line. Returns its commit.
    pub(crate) fn gh_commit(&self, file: &str, text: &str, msg: &str) -> String {
        if let Some(parent) = self.seed.join(file).parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(self.seed.join(file), text).unwrap();
        sh(&self.seed, &["add", "-A"]);
        sh(&self.seed, &["commit", "--quiet", "-m", msg]);
        sh(&self.seed, &["push", "--quiet", "--force", self.bare.to_str().unwrap(), "HEAD:refs/heads/main"]);
        git_out(&self.seed, &["rev-parse", "HEAD"])
    }

    pub(crate) fn gh_main(&self) -> String {
        git_out(&self.bare, &["rev-parse", "--verify", "--quiet", "refs/heads/main"])
    }
}

pub(crate) async fn pretend(w: &W, first: Option<(&str, &str)>) -> Pretend {
    let lock = github::PRETEND_GITHUB.lock().await;
    let log: Arc<Mutex<Vec<String>>> = Arc::default();
    let (l1, l2) = (log.clone(), log.clone());
    let api = Router::new()
        .route(
            "/app/installations/{id}/access_tokens",
            post(move |headers: HeaderMap, Json(b): Json<Value>| {
                let l = l1.clone();
                async move {
                    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                    if !auth.starts_with("Bearer ey") || b["repositories"] != json!(["site"]) {
                        return (StatusCode::UNAUTHORIZED, Json(json!({ "message": "Bad credentials" })));
                    }
                    l.lock().unwrap().push(format!("token contents={} metadata={}", b["permissions"]["contents"].as_str().unwrap_or("?"), b["permissions"]["metadata"].as_str().unwrap_or("?")));
                    (StatusCode::OK, Json(json!({ "token": PASS })))
                }
            }),
        )
        .route(
            "/installation/token",
            delete(move |headers: HeaderMap| {
                let l = l2.clone();
                async move {
                    l.lock().unwrap().push(format!("revoke {}", headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("")));
                    StatusCode::NO_CONTENT
                }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let fake = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, api).await.unwrap() });
    std::fs::write(w.dir.join("vault_key"), "k".repeat(48)).unwrap();
    let git_root = w.dir.join("git");
    unsafe {
        std::env::set_var("VAULT_KEY_FILE", w.dir.join("vault_key"));
        std::env::set_var("GITHUB_WEB_URL", &fake);
        std::env::set_var("GITHUB_API_URL", &fake);
        std::env::set_var("GITHUB_GIT_URL", format!("file://{}", git_root.display()));
        std::env::remove_var("PUBLIC_URL");
    }
    let bare = git_root.join("acme-test").join("site.git");
    std::fs::create_dir_all(&bare).unwrap();
    sh(&bare, &["init", "--quiet", "--bare", "-b", "main"]);
    let seed = w.dir.join("seed");
    std::fs::create_dir_all(&seed).unwrap();
    sh(&seed, &["init", "--quiet", "-b", "main"]);
    let copy = w.dir.join("data").join("code").join(GID).join("repo");
    let p = Pretend { _lock: lock, bare, seed, copy, fake, log };
    if let Some((file, text)) = first {
        p.gh_commit(file, text, "first");
    }
    Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("UPDATE vc_projects SET repo = 'acme-test/site' WHERE id = 'p1'", []).unwrap();
    github::test_connect(&w.app, "acme-test/site", "main", GID, pem());
    github::clone_repo(&format!("file://{}/acme-test/site.git", git_root.display()), &p.copy, "").await.unwrap();
    p
}

fn all_text(dir: &Path, out: &mut Vec<u8>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                all_text(&path, out);
            } else if let Ok(b) = std::fs::read(&path) {
                out.extend(b);
                out.push(b'\n');
            }
        }
    }
}

/// The pass is nowhere: not in any file of the copy's `.git` (its settings above all), and not in any answer.
pub(crate) fn assert_no_pass(p: &Pretend, answers: &[String]) {
    let mut git_bytes = Vec::new();
    all_text(&p.copy.join(".git"), &mut git_bytes);
    let git_text = String::from_utf8_lossy(&git_bytes).to_string();
    let basic = STANDARD.encode(format!("x-access-token:{PASS}"));
    for (what, text) in std::iter::once(("the copy's .git folder", &git_text)).chain(answers.iter().map(|a| ("an answer", a))) {
        assert!(!text.contains(PASS) && !text.contains(&basic) && !text.contains("x-access-token"), "the pass is in {what}");
    }
    let cfg = std::fs::read_to_string(p.copy.join(".git/config")).unwrap();
    assert!(!cfg.contains("extraheader") && !cfg.contains("Authorization"), "{cfg}");
}

fn ctx_of(w: &W, id: &str) -> hood::Ctx {
    hood::ctx(&w.app, id).unwrap()
}

fn bot_reader(id: &str) -> hood::Reader {
    hood::Reader { caller: Caller::Bot, from: Some(id.to_string()) }
}

async fn latest(w: &W, id: &str) -> Result<Value, ApiError> {
    git_latest(st(w), ru(), pid(id)).await.map(|j| j.0)
}

/// The activity feed as one text.
fn feed(w: &W) -> String {
    w.app.db.with(|c| c.query_row("SELECT COALESCE(group_concat(text, ' | '), '') FROM activity", [], |r| r.get(0)).unwrap())
}

fn refs_of(bare: &Path) -> String {
    git_out(bare, &["for-each-ref"])
}

// ---------------------------------------------------------------- A copy with no first commit heals itself

#[test]
fn the_main_line_name_is_the_projects_own_or_main() {
    assert_eq!(default_name("trunk"), "trunk");
    assert_eq!(default_name("release/1"), "release/1");
    for odd in ["", " ", "bad name", "-x", "../x", "a..b"] {
        assert_eq!(default_name(odd), "main", "{odd:?}");
    }
}

#[tokio::test]
async fn an_empty_github_repo_gives_the_copy_one_empty_first_commit_and_nothing_is_sent() {
    let (w, id, _) = world("healempty", false).await;
    let p = pretend(&w, None).await;
    assert!(hood::resolve(&p.copy, "HEAD").await.is_none(), "the clone of an empty repo has no commit: this is the live bug");
    let c = ctx_of(&w, &id);
    assert_eq!(ensure_first_commit(&w.app, &c).await.unwrap(), Healed::Empty);
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(git_out(&p.copy, &["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%s"]), FIRST_MESSAGE);
    assert_eq!(git_out(&p.copy, &["ls-tree", "-r", "HEAD"]), "", "the first commit holds no files");
    assert_eq!(refs_of(&p.bare), "", "nothing is sent to GitHub");
    // GitHub was asked once for a READ-only pass and the pass was handed back.
    assert_eq!(p.log(), vec!["token contents=read metadata=read".to_string(), format!("revoke Bearer {PASS}")]);
    // Again: nothing to do and GitHub is not asked again.
    assert_eq!(ensure_first_commit(&w.app, &c).await.unwrap(), Healed::Already);
    assert_eq!(p.log().len(), 2);
    assert_no_pass(&p, &[]);
    cleanup(&w);
}

#[tokio::test]
async fn files_staged_by_hand_do_not_go_into_the_empty_first_commit_and_stay_staged() {
    let (w, id, _) = world("healstaged", false).await;
    let p = pretend(&w, None).await;
    std::fs::write(p.copy.join("notes.txt"), "mine\n").unwrap();
    sh(&p.copy, &["add", "notes.txt"]);
    assert_eq!(ensure_first_commit(&w.app, &ctx_of(&w, &id)).await.unwrap(), Healed::Empty);
    assert_eq!(git_out(&p.copy, &["ls-tree", "-r", "HEAD"]), "");
    assert_eq!(std::fs::read_to_string(p.copy.join("notes.txt")).unwrap(), "mine\n");
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "A  notes.txt");
    cleanup(&w);
}

#[tokio::test]
async fn a_readme_added_on_github_after_the_clone_lands_on_main_with_its_files() {
    let (w, id, _) = world("healreadme", false).await;
    let p = pretend(&w, None).await;
    let sha = p.gh_commit("README.md", "# Hello\n", "Add a README");
    let c = ctx_of(&w, &id);
    assert_eq!(ensure_first_commit(&w.app, &c).await.unwrap(), Healed::Landed { files: 1, kept: vec![] });
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), sha);
    assert_eq!(std::fs::read_to_string(p.copy.join("README.md")).unwrap(), "# Hello\n");
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "", "the copy is clean");
    assert_eq!(p.gh_main(), sha, "GitHub is as it was");
    assert_no_pass(&p, &[]);
    cleanup(&w);
}

#[tokio::test]
async fn a_file_in_the_way_is_kept_as_it_is_and_the_rest_arrives() {
    let (w, id, _) = world("healinway", false).await;
    let p = pretend(&w, None).await;
    // Lying in the copy before GitHub's files arrive: a different README (the Bot's or the owner's), the very same a.txt, a file of
    // its own, and a plain FILE called docs where GitHub has a folder.
    std::fs::write(p.copy.join("README.md"), "my words\n").unwrap();
    std::fs::write(p.copy.join("a.txt"), "same\n").unwrap();
    std::fs::write(p.copy.join("notes.txt"), "just mine\n").unwrap();
    std::fs::write(p.copy.join("docs"), "a file called docs\n").unwrap();
    std::fs::create_dir_all(p.seed.join("docs")).unwrap();
    std::fs::write(p.seed.join("README.md"), "# theirs\n").unwrap();
    std::fs::write(p.seed.join("a.txt"), "same\n").unwrap();
    std::fs::write(p.seed.join("LICENSE"), "mit\n").unwrap();
    let sha = p.gh_commit("docs/x.md", "x\n", "files");
    let c = ctx_of(&w, &id);
    let healed = ensure_first_commit(&w.app, &c).await.unwrap();
    assert_eq!(healed, Healed::Landed { files: 4, kept: vec!["README.md".to_string(), "docs/x.md".to_string()] });
    // Nothing lost, nothing overwritten.
    let read = |f: &str| std::fs::read_to_string(p.copy.join(f)).unwrap();
    assert_eq!((read("README.md"), read("a.txt"), read("notes.txt"), read("docs")), ("my words\n".into(), "same\n".into(), "just mine\n".into(), "a file called docs\n".into()));
    // What was missing arrived.
    assert_eq!(read("LICENSE"), "mit\n");
    // The copy is on GitHub's main line, and the kept README waits as a change that is not saved yet.
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), sha);
    let status = git_out(&p.copy, &["status", "--porcelain"]);
    assert!(status.contains("M README.md") && status.contains("?? notes.txt") && !status.contains("a.txt") && !status.contains("LICENSE"), "{status}");
    // The feed says so in plain words.
    let feed = feed(&w);
    assert!(feed.contains("files already in the copy of Site differ from GitHub's: README.md, docs/x.md. They were kept as they were"), "{feed}");
    assert!(feed.contains("the files from GitHub came into Site (4 files)"), "{feed}");
    cleanup(&w);
}

#[tokio::test]
async fn two_heals_at_once_make_one_first_commit_and_ask_github_once() {
    let (w, id, _) = world("healtwice", false).await;
    let p = pretend(&w, None).await;
    let (a, b) = (ctx_of(&w, &id), ctx_of(&w, &id));
    let (x, y) = tokio::join!(ensure_first_commit(&w.app, &a), ensure_first_commit(&w.app, &b));
    let mut got = vec![format!("{:?}", x.unwrap()), format!("{:?}", y.unwrap())];
    got.sort();
    assert_eq!(got, ["Already", "Empty"]);
    assert_eq!(git_out(&p.copy, &["rev-list", "--count", "--all"]), "1");
    assert_eq!(p.log().iter().filter(|l| l.starts_with("token")).count(), 1);
    cleanup(&w);
}

#[tokio::test]
async fn two_heals_at_once_with_a_readme_on_github_land_it_once() {
    let (w, id, _) = world("healtwice2", false).await;
    let p = pretend(&w, None).await;
    let sha = p.gh_commit("README.md", "# Hi\n", "readme");
    let (a, b) = (ctx_of(&w, &id), ctx_of(&w, &id));
    let (x, y) = tokio::join!(ensure_first_commit(&w.app, &a), ensure_first_commit(&w.app, &b));
    let mut got = vec![format!("{:?}", x.unwrap()), format!("{:?}", y.unwrap())];
    got.sort();
    assert_eq!(got, ["Already", "Landed { files: 1, kept: [] }"]);
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), sha);
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
    cleanup(&w);
}

#[tokio::test]
async fn a_copy_that_cannot_ask_github_is_not_given_a_first_commit_and_the_words_are_plain() {
    let (w, id, _) = world("healdown", false).await;
    let p = pretend(&w, None).await;
    unsafe { std::env::set_var("GITHUB_API_URL", "http://127.0.0.1:1") };
    let e = ensure_first_commit(&w.app, &ctx_of(&w, &id)).await.unwrap_err();
    assert_eq!((e.0.as_u16(), e.1.as_str()), (409, "Could not reach GitHub just now, so nothing was changed. Try again in a moment."));
    assert!(hood::resolve(&p.copy, "HEAD").await.is_none(), "no local first commit that would not line up with GitHub's later");
    // Back up again: it heals.
    unsafe { std::env::set_var("GITHUB_API_URL", &p.fake) };
    assert_eq!(ensure_first_commit(&w.app, &ctx_of(&w, &id)).await.unwrap(), Healed::Empty);
    cleanup(&w);
}

#[tokio::test]
async fn a_clone_that_just_finished_gets_its_first_commit_with_no_call_to_github() {
    let (w, _id, _) = world("healclone", false).await;
    let p = pretend(&w, None).await;
    first_commit_after_clone(&w.app, &p.copy, "main").await;
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(git_out(&p.copy, &["rev-list", "--count", "HEAD"]), "1");
    first_commit_after_clone(&w.app, &p.copy, "main").await;
    assert_eq!(git_out(&p.copy, &["rev-list", "--count", "HEAD"]), "1", "a second call changes nothing");
    assert!(p.log().is_empty(), "GitHub was not asked: the clone had just read it");
    assert_eq!(refs_of(&p.bare), "");
    cleanup(&w);
}

#[tokio::test]
async fn a_blank_project_copy_has_its_first_commit_and_asks_no_one() {
    let (w, id, _) = blank_world("healblank").await;
    let c = hood::ctx_make(&w.app, &id).await.unwrap();
    assert_eq!(git_out(&c.dir, &["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(ensure_first_commit(&w.app, &c).await.unwrap(), Healed::Already);
    // A local copy whose first commit is gone (no GitHub repo behind it) gets one again, on main, with no call to anyone.
    let sha = git_out(&c.dir, &["rev-parse", "HEAD"]);
    sh(&c.dir, &["update-ref", "-d", "refs/heads/main", &sha]);
    assert!(hood::resolve(&c.dir, "HEAD").await.is_none());
    assert_eq!(ensure_first_commit(&w.app, &c).await.unwrap(), Healed::Empty);
    assert_eq!(git_out(&c.dir, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    cleanup(&w);
}

// ---------------------------------------------------------------- Get the latest

#[tokio::test]
async fn get_the_latest_moves_the_main_line_forward_and_the_files_with_it() {
    let (w, id, _) = world("lateston", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    assert_eq!(latest(&w, &id).await.unwrap()["message"], "Already up to date.");
    p.gh_commit("b.txt", "two\n", "two");
    let g2 = p.gh_commit("c.txt", "three\n", "three");
    let r = latest(&w, &id).await.unwrap();
    assert_eq!((r["state"].clone(), r["changes"].clone(), r["message"].clone()), (json!("updated"), json!(2), json!("2 new changes arrived.")), "{r}");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), g2);
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), g2);
    assert_eq!(std::fs::read_to_string(p.copy.join("c.txt")).unwrap(), "three\n");
    assert_eq!(std::fs::read_to_string(p.copy.join("b.txt")).unwrap(), "two\n");
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
    assert_eq!(git_out(&p.copy, &["rev-list", "--merges", "--count", "HEAD"]), "0", "never a merge commit");
    // Right now there is nothing new; then one change.
    assert_eq!(latest(&w, &id).await.unwrap()["message"], "Already up to date.");
    p.gh_commit("d.txt", "four\n", "four");
    assert_eq!(latest(&w, &id).await.unwrap()["message"], "1 new change arrived.");
    // Only reading: GitHub's files are as they were, and every pass was read-only and handed back.
    assert_eq!(refs_of(&p.bare).lines().count(), 1);
    let log = p.log();
    assert!(log.iter().filter(|l| l.starts_with("token")).all(|l| l == "token contents=read metadata=read"), "{log:?}");
    assert_eq!(log.iter().filter(|l| l.starts_with("token")).count(), log.iter().filter(|l| l.starts_with("revoke")).count());
    assert_no_pass(&p, &[r.to_string()]);
    cleanup(&w);
}

#[tokio::test]
async fn get_the_latest_on_a_working_branch_moves_main_only_and_leaves_the_work_alone() {
    let (w, id, _) = world("latestwork", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    std::fs::write(p.copy.join("mine.txt"), "my work\n").unwrap();
    sh(&p.copy, &["add", "mine.txt"]);
    sh(&p.copy, &["commit", "--quiet", "-m", "my work"]);
    std::fs::write(p.copy.join("unsaved.txt"), "not saved\n").unwrap();
    std::fs::write(p.copy.join("a.txt"), "changed here\n").unwrap();
    let work = git_out(&p.copy, &["rev-parse", "vectocode-work"]);
    let g = p.gh_commit("b.txt", "two\n", "two");
    let r = latest(&w, &id).await.unwrap();
    assert_eq!(r["state"], "updated", "{r}");
    assert!(r["message"].as_str().unwrap().starts_with("1 new change arrived.") && r["message"].as_str().unwrap().contains("not changed"), "{r}");
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), g, "the main line moved");
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "vectocode-work");
    assert_eq!(git_out(&p.copy, &["rev-parse", "vectocode-work"]), work, "the working branch did not move: it has work of its own");
    assert!(!p.copy.join("b.txt").exists(), "no file of GitHub's was put into the working copy");
    let read = |f: &str| std::fs::read_to_string(p.copy.join(f)).unwrap();
    assert_eq!((read("mine.txt"), read("unsaved.txt"), read("a.txt")), ("my work\n".into(), "not saved\n".into(), "changed here\n".into()));
    cleanup(&w);
}

#[tokio::test]
async fn a_working_branch_with_nothing_of_its_own_follows_main_by_the_existing_rule() {
    let (w, id, _) = world("latestfollow", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let g = p.gh_commit("b.txt", "two\n", "two");
    let r = latest(&w, &id).await.unwrap();
    assert_eq!(r["state"], "updated", "{r}");
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), g);
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "vectocode-work");
    assert_eq!(git_out(&p.copy, &["rev-parse", "vectocode-work"]), g, "restart_work_if_stale: all of it is in main, so it starts again from main");
    assert_eq!(std::fs::read_to_string(p.copy.join("b.txt")).unwrap(), "two\n");
    // Get the latest reads with a read pass only: the restart rule does not fetch again with a write pass.
    assert!(p.log().iter().any(|l| l.contains("contents=read")) && p.log().iter().all(|l| !l.contains("contents=write")), "{:?}", p.log());
    cleanup(&w);
}

#[tokio::test]
async fn when_github_has_no_main_line_but_the_copy_has_saved_work_the_answer_does_not_say_up_to_date() {
    let (w, id, _) = world("latestnomain", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    // GitHub's main line goes away (a renamed default branch): the copy still holds its saved work.
    sh(&p.bare, &["update-ref", "-d", "refs/heads/main"]);
    let r = latest(&w, &id).await.unwrap();
    let m = r["message"].as_str().unwrap();
    assert_eq!(r["state"], "same", "{r}");
    assert!(!m.contains("Already up to date") && m.contains("GitHub has no main line yet") && m.contains("not on GitHub"), "{m}");
    assert!(!m.to_lowercase().contains("branch") && !m.to_lowercase().contains("ref"), "no git words: {m}");
    cleanup(&w);
}

#[tokio::test]
async fn an_empty_github_and_a_copy_with_only_the_empty_start_says_there_are_no_files_yet() {
    let (w, id, _) = world("latestnofiles", false).await;
    let _p = pretend(&w, None).await;
    // The first tap makes the empty start; the second finds the copy holding nothing saved.
    for _ in 0..2 {
        let r = latest(&w, &id).await.unwrap();
        assert_eq!((r["state"].clone(), r["message"].clone()), (json!("same"), json!("GitHub has no files yet, so there is nothing to get.")), "{r}");
    }
    cleanup(&w);
}

#[tokio::test]
async fn when_both_sides_moved_nothing_changes_and_the_answer_says_so() {
    let (w, id, _) = world("latestdiverged", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    std::fs::write(p.copy.join("local.txt"), "local\n").unwrap();
    sh(&p.copy, &["add", "local.txt"]);
    sh(&p.copy, &["commit", "--quiet", "-m", "local"]);
    let mine = git_out(&p.copy, &["rev-parse", "main"]);
    let theirs = p.gh_commit("b.txt", "two\n", "two");
    let e = latest(&w, &id).await.unwrap_err();
    assert_eq!(e.0.as_u16(), 409);
    assert!(e.1.contains("have each moved on") && e.1.contains("nothing was changed"), "{}", e.1);
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), mine);
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), mine);
    assert!(!p.copy.join("b.txt").exists());
    assert_eq!(p.gh_main(), theirs);
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
    cleanup(&w);
}

#[tokio::test]
async fn a_main_line_that_is_only_ahead_of_github_is_up_to_date() {
    let (w, id, _) = world("latestahead", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    std::fs::write(p.copy.join("local.txt"), "local\n").unwrap();
    sh(&p.copy, &["add", "local.txt"]);
    sh(&p.copy, &["commit", "--quiet", "-m", "local"]);
    let mine = git_out(&p.copy, &["rev-parse", "main"]);
    assert_eq!(latest(&w, &id).await.unwrap()["message"], "Already up to date.");
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), mine, "never moved back");
    cleanup(&w);
}

#[tokio::test]
async fn on_the_main_line_with_unsaved_files_nothing_moves() {
    let (w, id, _) = world("latestdirty", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    let before = git_out(&p.copy, &["rev-parse", "main"]);
    std::fs::write(p.copy.join("wip.txt"), "unsaved\n").unwrap();
    p.gh_commit("b.txt", "two\n", "two");
    let e = latest(&w, &id).await.unwrap_err();
    assert_eq!(e.0.as_u16(), 409);
    assert!(e.1.contains("not saved yet") && e.1.contains("nothing was changed"), "{}", e.1);
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), before);
    assert_eq!(std::fs::read_to_string(p.copy.join("wip.txt")).unwrap(), "unsaved\n");
    // A changed file that is already tracked is unsaved work too.
    std::fs::remove_file(p.copy.join("wip.txt")).unwrap();
    std::fs::write(p.copy.join("a.txt"), "edited\n").unwrap();
    assert_eq!(latest(&w, &id).await.unwrap_err().0.as_u16(), 409);
    assert_eq!(std::fs::read_to_string(p.copy.join("a.txt")).unwrap(), "edited\n");
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), before);
    cleanup(&w);
}

#[tokio::test]
async fn the_owners_story_empty_repo_then_a_readme_by_hand_then_get_the_latest() {
    let (w, id, _) = world("latestheal", false).await;
    let p = pretend(&w, None).await;
    // 1. The team starts to work: the empty copy heals with one empty first commit.
    let r = latest(&w, &id).await.unwrap();
    assert!(r["message"].as_str().unwrap().contains("no files yet"), "{r}");
    assert_eq!(git_out(&p.copy, &["rev-list", "--count", "HEAD"]), "1");
    // 2. The owner adds a README on GitHub by hand. 3. "Get the latest": the empty start steps onto GitHub's line.
    let g = p.gh_commit("README.md", "# Hi\n", "readme");
    let r = latest(&w, &id).await.unwrap();
    assert_eq!((r["state"].clone(), r["message"].clone()), (json!("updated"), json!("1 new change arrived.")), "{r}");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), g);
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(std::fs::read_to_string(p.copy.join("README.md")).unwrap(), "# Hi\n");
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
    cleanup(&w);
}

#[tokio::test]
async fn once_main_has_files_of_its_own_the_empty_start_rule_no_longer_applies() {
    let (w, id, _) = world("latestheal2", false).await;
    let p = pretend(&w, None).await;
    latest(&w, &id).await.unwrap();
    std::fs::write(p.copy.join("mine.txt"), "mine\n").unwrap();
    sh(&p.copy, &["add", "mine.txt"]);
    sh(&p.copy, &["commit", "--quiet", "-m", "mine"]);
    let mine = git_out(&p.copy, &["rev-parse", "main"]);
    p.gh_commit("README.md", "# Hi\n", "readme");
    let e = latest(&w, &id).await.unwrap_err();
    assert!(e.1.contains("have each moved on"), "{}", e.1);
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), mine);
    assert_eq!(std::fs::read_to_string(p.copy.join("mine.txt")).unwrap(), "mine\n");
    cleanup(&w);
}

#[tokio::test]
async fn the_empty_start_steps_aside_on_a_working_branch_without_touching_it() {
    let (w, id, _) = world("latestheal3", false).await;
    let p = pretend(&w, None).await;
    latest(&w, &id).await.unwrap();
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    std::fs::write(p.copy.join("mine.txt"), "mine\n").unwrap();
    sh(&p.copy, &["add", "mine.txt"]);
    sh(&p.copy, &["commit", "--quiet", "-m", "mine"]);
    let work = git_out(&p.copy, &["rev-parse", "vectocode-work"]);
    let g = p.gh_commit("README.md", "# Hi\n", "readme");
    let r = latest(&w, &id).await.unwrap();
    assert_eq!(r["state"], "updated", "{r}");
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), g);
    assert_eq!(git_out(&p.copy, &["rev-parse", "vectocode-work"]), work);
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "vectocode-work");
    assert!(!p.copy.join("README.md").exists());
    cleanup(&w);
}

#[tokio::test]
async fn a_readme_on_github_comes_in_through_get_the_latest_on_an_empty_copy() {
    let (w, id, _) = world("latestreadme", false).await;
    let p = pretend(&w, None).await;
    let g = p.gh_commit("README.md", "# Hi\n", "readme");
    let r = latest(&w, &id).await.unwrap();
    assert_eq!(r["state"], "updated", "{r}");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), g);
    assert_eq!(std::fs::read_to_string(p.copy.join("README.md")).unwrap(), "# Hi\n");
    assert_eq!((r["landed"].clone(), r["files"].clone(), r["kept"].clone()), (json!(true), json!(1), json!([])), "{r}");
    cleanup(&w);
}

#[tokio::test]
async fn get_the_latest_on_an_empty_copy_says_which_files_were_kept() {
    let (w, id, _) = world("latestkept", false).await;
    let p = pretend(&w, None).await;
    std::fs::write(p.copy.join("README.md"), "the Bot's own\n").unwrap();
    p.gh_commit("README.md", "# theirs\n", "readme");
    let r = latest(&w, &id).await.unwrap();
    assert_eq!((r["landed"].clone(), r["kept"].clone()), (json!(true), json!(["README.md"])), "{r}");
    assert_eq!(std::fs::read_to_string(p.copy.join("README.md")).unwrap(), "the Bot's own\n");
    cleanup(&w);
}

#[tokio::test]
async fn the_person_and_a_bot_on_the_team_may_ask_but_a_bot_off_the_team_is_refused() {
    let (w, id, _) = world("latestbots", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    let bea = team_bot(&w, "Bea", &["builder"]);
    let zed = team_bot(&w, "Zed", &[]);
    let refs = refs_of(&p.bare);
    for r in [bot_reader(&zed), hood::Reader { caller: Caller::Bot, from: None }] {
        let e = git_latest(st(&w), r, pid(&id)).await.unwrap_err();
        assert_eq!(e.0.as_u16(), 403, "{}", e.1);
    }
    assert!(p.log().is_empty(), "a refused Bot made GitHub no call");
    let g = p.gh_commit("b.txt", "two\n", "two");
    let r = git_latest(st(&w), bot_reader(&bea), pid(&id)).await.unwrap().0;
    assert_eq!(r["state"], "updated", "{r}");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), g);
    // The feed names the Bot.
    let feed = feed(&w);
    assert!(feed.contains("the latest from GitHub came into Site"), "{feed}");
    // Nothing went to GitHub, and no answer carries the pass.
    assert_eq!(refs_of(&p.bare).lines().count(), refs.lines().count());
    assert_eq!(p.gh_main(), g);
    assert_no_pass(&p, &[r.to_string()]);
    cleanup(&w);
}

#[tokio::test]
async fn a_project_that_is_not_on_github_has_nothing_to_get() {
    let (w, id, _) = blank_world("latestblank").await;
    let e = git_latest(st(&w), ru(), pid(&id)).await.unwrap_err();
    assert_eq!((e.0.as_u16(), e.1.as_str()), (409, "This project is not on GitHub, so there is nothing to get."));
    assert_eq!(code_of(git_latest(st(&w), ru(), pid("nope")).await), 404);
    cleanup(&w);
}

#[tokio::test]
async fn the_first_commit_is_the_owners_when_signed_in_and_the_old_default_when_not() {
    let (w, id, _) = world("healwho", false).await;
    let p = pretend(&w, None).await;
    ensure_first_commit(&w.app, &ctx_of(&w, &id)).await.unwrap();
    assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%an|%ae|%cn|%ce"]), "VectoCode|vectocode@localhost|VectoCode|vectocode@localhost");
    sh(&p.copy, &["update-ref", "-d", "refs/heads/main"]);
    super::super::github::test_sign_in(&w.app, "acme-test", Some(4242));
    first_commit_after_clone(&w.app, &p.copy, "main").await;
    assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%an|%ae|%cn|%ce"]), "acme-test|4242+acme-test@users.noreply.github.com|acme-test|4242+acme-test@users.noreply.github.com");
}

/// A file the copy keeps out of the saved files on its own side only (never in the project's `.gitignore`).
fn keep_out_locally(dir: &Path, name: &str, text: &str) {
    let ex = dir.join(".git").join("info").join("exclude");
    std::fs::create_dir_all(ex.parent().unwrap()).unwrap();
    std::fs::write(&ex, format!("{name}\n")).unwrap();
    std::fs::write(dir.join(name), text).unwrap();
}

#[tokio::test]
async fn get_the_latest_never_replaces_a_locally_ignored_file_on_the_main_line() {
    let (w, id, _) = world("latestignored", false).await;
    let p = pretend(&w, Some(("a.txt", "one\n"))).await;
    let before = git_out(&p.copy, &["rev-parse", "HEAD"]);
    keep_out_locally(&p.copy, ".env", "my local value\n");
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "", "git calls the copy clean");
    p.gh_commit(".env", "github's file\n", "env");
    let e = latest(&w, &id).await.unwrap_err();
    assert_eq!((e.0.as_u16(), e.1.as_str()), (409, IGNORED_IN_WAY), "{}", e.1);
    assert_eq!(std::fs::read_to_string(p.copy.join(".env")).unwrap(), "my local value\n");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), before, "nothing moved");
    cleanup(&w);
}

#[tokio::test]
async fn stepping_off_the_empty_start_never_replaces_a_locally_ignored_file() {
    let (w, id, _) = world("startignored", false).await;
    let p = pretend(&w, None).await;
    ensure_first_commit(&w.app, &ctx_of(&w, &id)).await.unwrap();
    let start = git_out(&p.copy, &["rev-parse", "HEAD"]);
    keep_out_locally(&p.copy, ".env", "my local value\n");
    p.gh_commit(".env", "github's file\n", "env");
    let e = latest(&w, &id).await.unwrap_err();
    assert_eq!((e.0.as_u16(), e.1.as_str()), (409, IGNORED_IN_WAY), "{}", e.1);
    assert_eq!(std::fs::read_to_string(p.copy.join(".env")).unwrap(), "my local value\n");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), start);
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    cleanup(&w);
}
