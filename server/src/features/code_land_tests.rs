//! Tests for code_land.rs: Deploy to GitHub, straight to the main line.
//! GitHub is pretended exactly as code_heal_tests.rs does it: a local bare git repo is its files and a tiny web server hands out the pass.

use super::super::code_env;
use super::super::code_heal::tests::*;
use super::super::code_heal::tests::pretend;
use super::super::code_hood::tests::*;
use super::*;
use super::super::Caller;
use axum::{Extension, Json};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

/// A project ready to deploy (team confirmed, one change approved) whose copy is cloned from the pretend GitHub.
async fn ready(tag: &str, first: Option<(&str, &str)>) -> (W, String, Pretend) {
    let (w, id, _) = world(tag, false).await;
    let p = pretend(&w, first).await;
    Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("INSERT INTO vc_decisions (id, project_id, status, kind, title, created) VALUES ('dx', 'p1', 'approved', 'change', 'x', 1)", []).unwrap();
    // Every action that needs a commit makes the first one (an empty GitHub gives the one empty start commit).
    hood::ctx_make(&w.app, &id).await.unwrap();
    (w, id, p)
}

/// Saves a file in the copy as a commit on the branch the copy stands on. Returns the new head.
fn save(p: &Pretend, file: &str, text: &str, msg: &str) -> String {
    std::fs::write(p.copy.join(file), text).unwrap();
    sh(&p.copy, &["add", "-A"]);
    sh(&p.copy, &["commit", "--quiet", "-m", msg]);
    git_out(&p.copy, &["rev-parse", "HEAD"])
}

async fn deploy(w: &W, id: &str, extra: Value) -> Result<Value, ApiError> {
    let mut body = json!({ "target": "github", "confirm": "github" });
    for (k, v) in extra.as_object().cloned().unwrap_or_default() {
        body[k] = v;
    }
    code_env::deploy_post(st(w), user(), pid(id), Json(body)).await.map(|j| j.0)
}

/// The name that rides in front of a refusal (what the screen reads as `code`).
fn code_name(e: &ApiError) -> String {
    e.1.strip_prefix('\u{1}').and_then(|r| r.split('\u{2}').next()).unwrap_or("").to_string()
}

fn history(w: &W, id: &str) -> Vec<Value> {
    code_env::history(&w.app, id)
}

/// GitHub's old main line is still part of its history: nothing was ever forced.
fn assert_not_forced(p: &Pretend, old_main: &str) {
    if old_main.is_empty() {
        return;
    }
    assert!(
        std::process::Command::new("git").args(["merge-base", "--is-ancestor", old_main, &p.gh_main()]).current_dir(&p.bare).status().unwrap().success(),
        "GitHub's old main line {old_main} must still be in its history"
    );
}

/// Nothing a person reads holds git's own words.
fn assert_plain(text: &str) {
    let low = text.to_lowercase();
    for word in ["branch", "push", "fast-forward", "commit", "merge conflict", "rejected", "refs/", "hook", "pull request"] {
        assert!(!low.contains(word), "{word:?} in {text:?}");
    }
}

fn seed_key(w: &W, id: &str, name: &str, value: &str) {
    let _ = code_env::secret_names(&w.app, id);
    let sealed = crate::features::passwords::seal(&[7u8; 32], &format!("vc:{id}:{name}"), value.as_bytes());
    Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap().execute("INSERT OR REPLACE INTO secrets (project_id, name, sealed, updated) VALUES (?, ?, ?, 1)", params![id, name, sealed]).unwrap();
}

#[tokio::test]
async fn work_on_top_of_githubs_main_line_lands_with_a_plain_push() {
    let (w, id, p) = ready("landbehind", Some(("a.txt", "one\n"))).await;
    let old = p.gh_main();
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "b.txt", "two\n", "second");
    assert_ne!(git_out(&p.copy, &["rev-parse", "main"]), work);
    let r = deploy(&w, &id, json!({})).await.unwrap();
    assert_eq!((r["status"].clone(), r["landed"].clone(), r["way"].clone(), r["sent"].clone()), (json!("done"), json!(true), json!("main"), json!(true)), "{r}");
    assert!(r.get("branch").is_none() && r.get("proposal_url").is_none(), "no copy to merge: {r}");
    assert_eq!(p.gh_main(), work, "GitHub's main line is the checked commit");
    assert_not_forced(&p, &old);
    // The copy follows: its main line name, what it knows of GitHub, the sent marker; the working branch starts clean.
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), work);
    assert_eq!(git_out(&p.copy, &["rev-parse", "refs/remotes/origin/main"]), work);
    assert_eq!(git_out(&p.copy, &["rev-parse", "refs/vectocode/sent/main"]), work);
    assert_eq!(git_out(&p.copy, &["rev-parse", "--abbrev-ref", "HEAD"]), "vectocode-work");
    assert_eq!(git_out(&p.copy, &["rev-parse", "vectocode-work"]), work);
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
    // The history row links the landed commit, and says so.
    let h = history(&w, &id);
    assert_eq!((h.len(), h[0]["status"].clone(), h[0]["landed"].clone(), h[0]["branch"].clone()), (1, json!("done"), json!(true), json!("")), "{h:?}");
    assert_eq!(h[0]["url"], format!("https://github.com/acme-test/site/commit/{work}"));
    // The pass: asked for to read, asked for to write, handed back each time; nowhere else.
    let log = p.log();
    assert_eq!(log.iter().filter(|l| l.contains("contents=write")).count(), 1, "{log:?}");
    assert_eq!(log.iter().filter(|l| l.starts_with("revoke")).count(), log.iter().filter(|l| l.starts_with("token")).count(), "every pass is handed back: {log:?}");
    assert_no_pass(&p, &[r.to_string(), feed(&w)]);
    // Sending again changes nothing and says so.
    let again = deploy(&w, &id, json!({})).await.unwrap();
    assert_eq!((again["landed"].clone(), again["sent"].clone()), (json!(true), json!(false)), "{again}");
    assert_eq!(p.gh_main(), work);
    cleanup(&w);
}

async fn way_put(w: &W, who: Caller, id: &str, body: Value) -> Result<Value, ApiError> {
    code_env::deploy_way_put(st(w), Extension(who), pid(id), Json(body)).await.map(|j| j.0)
}

fn feed(w: &W) -> String {
    w.app.db.with(|c| c.query_row("SELECT COALESCE(group_concat(text, ' | '), '') FROM activity", [], |r| r.get(0)).unwrap())
}

#[tokio::test]
async fn an_empty_github_gets_its_main_line_from_the_deploy_with_the_builders_saved_file() {
    let (w, id, p) = ready("landempty", None).await;
    assert_eq!(p.gh_main(), "", "GitHub has no main line yet");
    let start = git_out(&p.copy, &["rev-parse", "main"]);
    // The Builder's working branch grows from our own empty start commit and holds one saved file.
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "site.html", "<h1>Hello</h1>\n", "The Builder's first save");
    let r = deploy(&w, &id, json!({})).await.unwrap();
    assert_eq!((r["landed"].clone(), r["sent"].clone()), (json!(true), json!(true)), "{r}");
    assert_eq!(p.gh_main(), work, "this send made GitHub's main line");
    assert_eq!(git_out(&p.bare, &["show", "main:site.html"]), "<h1>Hello</h1>", "the saved file is on GitHub");
    assert!(std::process::Command::new("git").args(["merge-base", "--is-ancestor", &start, &work]).current_dir(&p.bare).status().unwrap().success(), "the empty start went along");
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), work, "the copy's main line follows");
    assert_eq!(git_out(&p.copy, &["rev-parse", "refs/vectocode/sent/main"]), work);
    assert_eq!(git_out(&p.copy, &["rev-parse", "vectocode-work"]), work);
    assert_no_pass(&p, &[r.to_string(), feed(&w)]);
    cleanup(&w);
}

#[tokio::test]
async fn when_githubs_main_moved_nothing_is_sent_and_one_choice_is_offered() {
    let (w, id, p) = ready("landmoved", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "b.txt", "mine\n", "mine");
    let theirs = p.gh_commit("c.txt", "theirs\n", "theirs");
    let e = deploy(&w, &id, json!({})).await.unwrap_err();
    assert_eq!((e.0.as_u16(), code_name(&e).as_str()), (409, "main_moved"), "{}", e.1);
    assert_eq!(crate::error_text(&e), "GitHub's main line has changes that your copy does not have yet. Nothing was sent.");
    assert_plain(crate::error_text(&e));
    assert_eq!(p.gh_main(), theirs, "nothing was sent");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), work, "the copy is exactly as before");
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
    assert!(history(&w, &id).is_empty(), "a question leaves nothing in the history");
    assert!(!p.log().iter().any(|l| l.contains("contents=write")), "not even a write pass was asked for: {:?}", p.log());
    cleanup(&w);
}

#[tokio::test]
async fn bring_it_in_and_deploy_joins_githubs_main_once_then_lands() {
    let (w, id, p) = ready("landbring", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "b.txt", "mine\n", "mine");
    let theirs = p.gh_commit("c.txt", "theirs\n", "theirs");
    let r = deploy(&w, &id, json!({ "bring_in": true })).await.unwrap();
    assert_eq!((r["landed"].clone(), r["brought_in"].clone(), r["sent"].clone()), (json!(true), json!(true), json!(true)), "{r}");
    let head = git_out(&p.copy, &["rev-parse", "HEAD"]);
    assert_eq!(p.gh_main(), head);
    assert_not_forced(&p, &theirs);
    // One joining commit with both histories, and every file is there.
    assert_eq!(git_out(&p.copy, &["rev-list", "--parents", "--max-count=1", "HEAD"]).split(' ').collect::<Vec<_>>(), vec![head.as_str(), work.as_str(), theirs.as_str()]);
    for (f, t) in [("a.txt", "one\n"), ("b.txt", "mine\n"), ("c.txt", "theirs\n")] {
        assert_eq!(std::fs::read_to_string(p.copy.join(f)).unwrap(), t);
    }
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), head);
    assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%s"]), MERGE_MESSAGE);
    assert_no_pass(&p, &[r.to_string(), feed(&w)]);
    cleanup(&w);
}

#[tokio::test]
async fn when_the_two_clash_the_copy_is_untouched_and_the_way_out_is_a_copy() {
    let (w, id, p) = ready("landclash", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "a.txt", "mine\n", "mine");
    let theirs = p.gh_commit("a.txt", "theirs\n", "theirs");
    for body in [json!({}), json!({ "bring_in": true })] {
        let e = deploy(&w, &id, body).await.unwrap_err();
        assert_eq!((e.0.as_u16(), code_name(&e).as_str()), (409, "main_clash"), "{}", e.1);
        assert_plain(crate::error_text(&e));
        assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), work, "copy exactly as before");
        assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
        assert!(!p.copy.join(".git/MERGE_HEAD").exists());
        assert_eq!(std::fs::read_to_string(p.copy.join("a.txt")).unwrap(), "mine\n");
        assert_eq!(p.gh_main(), theirs);
    }
    // "Send as a copy instead": the old way, a new branch, GitHub's main line is not touched.
    let r = deploy(&w, &id, json!({ "way": "copy" })).await.unwrap();
    let branch = r["branch"].as_str().unwrap().to_string();
    assert!(branch.starts_with("vectocode/") && r["proposal_url"].as_str().unwrap().contains("/compare/"), "{r}");
    assert_eq!(git_out(&p.bare, &["rev-parse", &format!("refs/heads/{branch}")]), work);
    assert_eq!(p.gh_main(), theirs);
    assert_no_pass(&p, &[r.to_string()]);
    cleanup(&w);
}

#[tokio::test]
async fn unsaved_files_stop_the_bringing_in_and_nothing_changes() {
    let (w, id, p) = ready("landunsaved", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "b.txt", "mine\n", "mine");
    let theirs = p.gh_commit("c.txt", "theirs\n", "theirs");
    // The deploy's own gate already refuses a copy with unsaved files; the join itself checks again.
    std::fs::write(p.copy.join("loose.txt"), "not saved\n").unwrap();
    let c = hood::ctx(&w.app, &id).unwrap();
    let e = bring_in(&c, &theirs, None).await.err().unwrap();
    assert_eq!(code_name(&e.error), "main_clash");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), work);
    assert_eq!(std::fs::read_to_string(p.copy.join("loose.txt")).unwrap(), "not saved\n");
    let e = deploy(&w, &id, json!({ "bring_in": true })).await.unwrap_err();
    assert!(crate::error_text(&e).contains("not saved yet"), "{}", e.1);
    assert_eq!(p.gh_main(), theirs);
    cleanup(&w);
}

#[tokio::test]
async fn a_main_line_that_is_all_inside_the_work_history_after_a_join_needs_no_second_send() {
    // GitHub already holds all of the work and has more: bringing it in is a plain move forward, and nothing is sent.
    let (w, id, p) = ready("landahead", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let theirs = p.gh_commit("c.txt", "theirs\n", "theirs");
    let e = deploy(&w, &id, json!({})).await.unwrap_err();
    assert_eq!(code_name(&e), "main_moved", "{}", e.1);
    let r = deploy(&w, &id, json!({ "bring_in": true })).await.unwrap();
    assert_eq!((r["landed"].clone(), r["sent"].clone()), (json!(true), json!(false)), "{r}");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), theirs);
    assert_eq!(p.gh_main(), theirs);
    assert!(!p.log().iter().any(|l| l.contains("contents=write")), "{:?}", p.log());
    cleanup(&w);
}

#[tokio::test]
async fn a_push_that_github_refuses_loses_nothing_and_offers_the_copy() {
    let (w, id, p) = ready("landrefused", Some(("a.txt", "one\n"))).await;
    let old = p.gh_main();
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "b.txt", "mine\n", "mine");
    // GitHub's rules on the main line: no update of it is accepted.
    sh(&p.bare, &["config", "receive.hideRefs", "refs/heads/main"]);
    let e = deploy(&w, &id, json!({})).await.unwrap_err();
    assert_eq!((e.0.as_u16(), code_name(&e).as_str()), (409, "main_refused"), "{}", e.1);
    assert_plain(crate::error_text(&e));
    assert_eq!(p.gh_main(), old, "GitHub's main line did not move");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), work);
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), old, "the copy's main line did not follow a send that did not happen");
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "");
    assert!(history(&w, &id).is_empty());
    // The copy way still works against the same GitHub.
    let r = deploy(&w, &id, json!({ "way": "copy" })).await.unwrap();
    assert!(r["branch"].as_str().unwrap().starts_with("vectocode/"), "{r}");
    assert_eq!(p.gh_main(), old);
    assert_no_pass(&p, &[e.1.clone(), r.to_string(), feed(&w)]);
    cleanup(&w);
}

#[tokio::test]
async fn a_plain_send_never_overwrites_what_github_has() {
    let (w, id, p) = ready("landrace", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "b.txt", "mine\n", "mine");
    // A commit that is not on top of GitHub's main line is simply not accepted, and the main line stays what it was.
    let old = p.gh_main();
    sh(&p.copy, &["checkout", "--quiet", "--orphan", "other"]);
    sh(&p.copy, &["commit", "--quiet", "--allow-empty", "-m", "unrelated"]);
    let other = git_out(&p.copy, &["rev-parse", "HEAD"]);
    sh(&p.copy, &["checkout", "--quiet", "vectocode-work"]);
    let r = github::push_main_commit(&w.app, "acme-test/site", &other).await;
    assert!(matches!(r, Err(github::MainPush::Git(_))), "a plain push never overwrites");
    assert_eq!(p.gh_main(), old);
    // The real thing: the work is sent, GitHub's main line is where the work sits, and the old one is in its history.
    let r = deploy(&w, &id, json!({})).await.unwrap();
    assert_eq!(r["landed"], true);
    assert_eq!(p.gh_main(), work);
    assert_not_forced(&p, &old);
    cleanup(&w);
}

#[tokio::test]
async fn only_the_person_may_send_and_a_bot_is_refused() {
    let (w, id, p) = ready("landbot", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    save(&p, "b.txt", "mine\n", "mine");
    let old = p.gh_main();
    let refs = git_out(&p.bare, &["for-each-ref"]);
    for body in [json!({ "target": "github", "confirm": "github" }), json!({ "target": "github", "confirm": "github", "way": "main", "bring_in": true })] {
        assert_eq!(code_of(code_env::deploy_post(st(&w), bot(), pid(&id), Json(body)).await), 403);
    }
    assert_eq!(code_of(way_put(&w, Caller::Bot, &id, json!({ "way": "copy" })).await), 403);
    assert_eq!(git_out(&p.bare, &["for-each-ref"]), refs, "nothing reached GitHub");
    assert_eq!(p.gh_main(), old);
    assert!(p.log().is_empty(), "GitHub was not even asked for a pass: {:?}", p.log());
    assert!(history(&w, &id).is_empty());
    cleanup(&w);
}

#[tokio::test]
async fn a_key_in_the_work_is_refused_until_the_owner_sends_anyway() {
    let secret = "fish-secret-value-1";
    let (w, id, p) = ready("landkey", Some(("a.txt", "one\n"))).await;
    seed_key(&w, &id, "FISH_AUDIO_API_KEY", secret);
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "config.txt", &format!("key={secret}\n"), "oops");
    let old = p.gh_main();
    let e = deploy(&w, &id, json!({})).await.unwrap_err();
    assert_eq!((e.0.as_u16(), code_name(&e).as_str()), (409, "keys_found"), "{}", e.1);
    assert!(!e.1.contains(secret));
    assert_eq!(p.gh_main(), old, "nothing was sent");
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), old);
    assert!(!p.log().iter().any(|l| l.contains("contents=write")), "no write pass for a refused send: {:?}", p.log());
    // A different key name does not unlock it; the exact one does, this once.
    assert_eq!(code_of(deploy(&w, &id, json!({ "allow_keys": ["OTHER"] })).await), 409);
    let r = deploy(&w, &id, json!({ "allow_keys": ["FISH_AUDIO_API_KEY"] })).await.unwrap();
    assert_eq!(r["landed"], true);
    assert_eq!(p.gh_main(), work);
    assert_not_forced(&p, &old);
    let lines = feed(&w);
    assert!(lines.contains("you chose to send") && !lines.contains(secret), "{lines}");
    assert_no_pass(&p, &[r.to_string(), lines]);
    cleanup(&w);
}

#[tokio::test]
async fn the_key_check_runs_again_on_the_joined_commit() {
    let secret = "fish-secret-value-2";
    let (w, id, p) = ready("landkeybring", Some(("a.txt", "one\n"))).await;
    seed_key(&w, &id, "FISH_AUDIO_API_KEY", secret);
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    save(&p, "config.txt", &format!("key={secret}\n"), "oops");
    let theirs = p.gh_commit("c.txt", "theirs\n", "theirs");
    // Bringing it in is joined, then the check refuses the joined commit: nothing is sent.
    let e = deploy(&w, &id, json!({ "bring_in": true })).await.unwrap_err();
    assert_eq!(code_name(&e), "keys_found", "{}", e.1);
    assert_eq!(p.gh_main(), theirs);
    // "Send anyway" (the screen sends the same body again): the copy already holds GitHub's main line, so it lands straight.
    let r = deploy(&w, &id, json!({ "bring_in": true, "allow_keys": ["FISH_AUDIO_API_KEY"] })).await.unwrap();
    assert_eq!(r["landed"], true, "{r}");
    assert_eq!(p.gh_main(), git_out(&p.copy, &["rev-parse", "HEAD"]));
    assert_not_forced(&p, &theirs);
    cleanup(&w);
}

#[tokio::test]
async fn the_choice_is_kept_per_project_and_the_old_way_still_works() {
    let (w, id, p) = ready("landchoice", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "b.txt", "mine\n", "mine");
    let old = p.gh_main();
    let get = || async { code_env::deploy_get(st(&w), user(), pid(&id)).await.unwrap().0 };
    assert_eq!(get().await["way"], "main", "the main line is the default");
    // The person chooses the copy way for this project.
    assert_eq!(way_put(&w, Caller::User, &id, json!({ "way": "copy" })).await.unwrap()["way"], "copy");
    assert_eq!(get().await["way"], "copy");
    assert_eq!(code_env::way_of(&w.app, &id), Way::Copy);
    assert_eq!(code_of(way_put(&w, Caller::User, &id, json!({ "way": "sideways" })).await), 400);
    // Choosing where it goes keeps the other choice.
    code_env::deploy_target(st(&w), user(), pid(&id), Json(json!({ "target": "github" }))).await.unwrap();
    assert_eq!(get().await["way"], "copy");
    // Now a plain Deploy goes the old way: a new branch, nothing on the main line.
    let r = deploy(&w, &id, json!({})).await.unwrap();
    assert!(r["branch"].as_str().unwrap().starts_with("vectocode/") && r["proposal_url"].is_string(), "{r}");
    assert_eq!(p.gh_main(), old);
    assert_eq!(git_out(&p.bare, &["rev-parse", &format!("refs/heads/{}", r["branch"].as_str().unwrap())]), work);
    // A card the person approves goes the way the person chose; with the main line chosen it lands.
    way_put(&w, Caller::User, &id, json!({ "way": "main" })).await.unwrap();
    let card = code_env::do_deploy(&w.app, &id, "github").await.unwrap().0;
    assert_eq!(card["landed"], true, "{card}");
    assert_eq!(p.gh_main(), work);
    assert_not_forced(&p, &old);
    // The rows tell which is which. With the copy way chosen, Go back stays the old way (a new branch, merged by the person).
    let h = history(&w, &id);
    assert_eq!((h[0]["landed"].clone(), h[1]["landed"].clone()), (json!(true), Value::Null), "{h:?}");
    way_put(&w, Caller::User, &id, json!({ "way": "copy" })).await.unwrap();
    let back = hood::do_rollback(&w.app, &id, h[0]["id"].as_str().unwrap()).await.unwrap().0;
    assert!(back["branch"].as_str().unwrap().starts_with("vectocode/go-back-"), "{back}");
    assert_eq!(p.gh_main(), work, "going back the copy way never touches the main line");
    cleanup(&w);
}

#[tokio::test]
async fn an_approved_card_follows_the_one_card_setting_each_way() {
    // The setting itself: one place, one line.
    assert!(card_lands_on_main(), "the shipped setting");
    assert!(card_how(true).way.is_none() && !card_how(true).bring_in, "on: the project's own way");
    assert_eq!(card_how(false).way, Some(Way::Copy), "off: always the copy way");
    let (w, id, p) = ready("landcard", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "b.txt", "mine\n", "mine");
    let old = p.gh_main();
    // Off: the project's way is the main line, and the card still sends a copy.
    assert_eq!(code_env::way_of(&w.app, &id), Way::Main);
    let off = code_env::do_deploy_with(&w.app, &id, "github", false).await.unwrap().0;
    assert!(off["branch"].as_str().unwrap().starts_with("vectocode/") && off.get("landed").is_none(), "{off}");
    assert_eq!(p.gh_main(), old, "the main line is untouched");
    // On: it lands, like the person's own Deploy.
    let on = code_env::do_deploy_with(&w.app, &id, "github", true).await.unwrap().0;
    assert_eq!(on["landed"], true, "{on}");
    assert!(on.get("live").is_none(), "no made-up live flag: {on}");
    assert_eq!(p.gh_main(), work);
    // The screen reads the setting from the deploy answer.
    let g = code_env::deploy_get(st(&w), user(), pid(&id)).await.unwrap().0;
    assert_eq!((g["way"].clone(), g["card_way"].clone()), (json!("main"), json!("main")), "{g}");
    cleanup(&w);
}

#[tokio::test]
async fn a_failed_send_is_read_again_and_an_answer_that_got_lost_counts_as_landed() {
    let (w, id, p) = ready("landlost", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let work = save(&p, "b.txt", "mine\n", "mine");
    let c = hood::ctx(&w.app, &id).unwrap();
    let kind = |f: Failed| match f {
        Failed::Landed => "landed".to_string(),
        Failed::Stop(s) => code_name(&s.error),
    };
    // GitHub's main line is still the old one, and the work sits on top of it: GitHub said no.
    assert_eq!(kind(after_failed_push(&w.app, &c, "main", &work).await), "main_refused");
    // GitHub took it and only the answer was lost: its main line IS the commit.
    sh(&p.copy, &["push", "--quiet", p.bare.to_str().unwrap(), "HEAD:refs/heads/main"]);
    assert_eq!(p.gh_main(), work);
    assert_eq!(kind(after_failed_push(&w.app, &c, "main", &work).await), "landed");
    // Someone else's commit is GitHub's main line now: the "moved on" choice.
    p.gh_commit("c.txt", "theirs\n", "theirs");
    assert_eq!(kind(after_failed_push(&w.app, &c, "main", &work).await), "main_moved");
    cleanup(&w);
}

#[tokio::test]
async fn bringing_in_never_overwrites_a_file_the_copy_keeps_out_of_the_project() {
    let (w, id, p) = ready("landignored", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    save(&p, ".gitignore", ".env\n", "keep .env out");
    let work = save(&p, "b.txt", "mine\n", "mine");
    // A local file the copy ignores, which differs from the one GitHub has.
    std::fs::write(p.copy.join(".env"), "LOCAL=mine\n").unwrap();
    assert_eq!(git_out(&p.copy, &["status", "--porcelain"]), "", "the copy is clean: git does not see the ignored file");
    let theirs = p.gh_commit(".env", "FROM_GITHUB=1\n", "theirs has an .env");
    // Bringing it in (a joined commit) leaves everything as it was and answers plainly.
    let e = deploy(&w, &id, json!({ "bring_in": true })).await.unwrap_err();
    assert_eq!((e.0.as_u16(), code_name(&e).as_str()), (409, "main_clash"), "{}", e.1);
    assert_eq!(crate::error_text(&e), NOT_BROUGHT);
    assert_plain(crate::error_text(&e));
    assert_eq!(std::fs::read_to_string(p.copy.join(".env")).unwrap(), "LOCAL=mine\n", "the file is intact");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), work, "the copy did not move");
    assert_eq!(p.gh_main(), theirs, "nothing was sent");
    assert!(history(&w, &id).is_empty());
    cleanup(&w);
}

#[tokio::test]
async fn a_plain_move_forward_never_overwrites_an_ignored_file_either() {
    let (w, id, p) = ready("landignoredff", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    save(&p, ".gitignore", ".env\n", "keep .env out");
    let work = save(&p, "b.txt", "mine\n", "mine");
    std::fs::write(p.copy.join(".env"), "LOCAL=mine\n").unwrap();
    // GitHub holds all of the work and one more commit that has an .env.
    sh(&p.seed, &["fetch", "--quiet", p.copy.to_str().unwrap(), "vectocode-work"]);
    sh(&p.seed, &["reset", "--quiet", "--hard", "FETCH_HEAD"]);
    // (GitHub's copy has the file tracked even though the ignore rule names it, so it is added by force.)
    std::fs::write(p.seed.join(".env"), "FROM_GITHUB=1\n").unwrap();
    sh(&p.seed, &["add", "-f", ".env"]);
    sh(&p.seed, &["commit", "--quiet", "-m", "theirs has an .env"]);
    sh(&p.seed, &["push", "--quiet", "--force", p.bare.to_str().unwrap(), "HEAD:refs/heads/main"]);
    let theirs = git_out(&p.seed, &["rev-parse", "HEAD"]);
    let e = deploy(&w, &id, json!({ "bring_in": true })).await.unwrap_err();
    assert_eq!((e.0.as_u16(), code_name(&e).as_str()), (409, "main_clash"), "{}", e.1);
    assert_plain(crate::error_text(&e));
    assert_eq!(std::fs::read_to_string(p.copy.join(".env")).unwrap(), "LOCAL=mine\n");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), work);
    assert_eq!(p.gh_main(), theirs);
    cleanup(&w);
}

#[tokio::test]
async fn bringing_in_over_unrelated_histories_never_overwrites_an_ignored_file_either() {
    // The copy started empty (its own first commit) and GitHub got its own first commit: two histories with nothing in common.
    let (w, id, p) = ready("landunrelated", None).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    save(&p, ".gitignore", ".env\n", "keep .env out");
    let work = save(&p, "site.html", "<h1>Mine</h1>\n", "mine");
    std::fs::write(p.copy.join(".env"), "LOCAL=mine\n").unwrap();
    let theirs = p.gh_commit(".env", "FROM_GITHUB=1\n", "GitHub's own first commit");
    let e = deploy(&w, &id, json!({ "bring_in": true })).await.unwrap_err();
    assert_eq!((e.0.as_u16(), code_name(&e).as_str()), (409, "main_clash"), "{}", e.1);
    assert_plain(crate::error_text(&e));
    assert_eq!(std::fs::read_to_string(p.copy.join(".env")).unwrap(), "LOCAL=mine\n", "the file is intact");
    assert_eq!(git_out(&p.copy, &["rev-parse", "HEAD"]), work);
    assert_eq!(p.gh_main(), theirs);
    // Without the ignored file the same join works: the two histories become one and everything is there.
    std::fs::remove_file(p.copy.join(".env")).unwrap();
    let r = deploy(&w, &id, json!({ "bring_in": true })).await.unwrap();
    assert_eq!((r["landed"].clone(), r["brought_in"].clone()), (json!(true), json!(true)), "{r}");
    assert_not_forced(&p, &theirs);
    assert_eq!(git_out(&p.bare, &["show", "main:site.html"]), "<h1>Mine</h1>");
    cleanup(&w);
}

/// A project with two landings on the main line and a commit that someone else made on GitHub after them. Returns the first landing's
/// history id, its commit, and the third-party commit.
async fn two_landings_and_a_stranger(w: &W, id: &str, p: &Pretend) -> (String, String, String) {
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let v1 = save(p, "b.txt", "two\n", "second");
    deploy(w, id, json!({})).await.unwrap();
    save(p, "b.txt", "three\n", "third");
    deploy(w, id, json!({})).await.unwrap();
    let theirs = p.gh_commit("c.txt", "theirs\n", "theirs");
    let first = history(w, id).into_iter().find(|h| h["url"].as_str().unwrap_or("").ends_with(&v1)).expect("the first landing is in the history");
    (first["id"].as_str().unwrap().to_string(), v1, theirs)
}

#[tokio::test]
async fn going_back_on_the_main_line_lands_a_new_change_on_top_of_githubs_main() {
    let (w, id, p) = ready("landgoback", Some(("a.txt", "one\n"))).await;
    let (hid, _v1, theirs) = two_landings_and_a_stranger(&w, &id, &p).await;
    let before = history(&w, &id).len();
    let r = hood::rollback(st(&w), user(), pid(&id), Json(json!({ "history_id": hid }))).await.unwrap().0;
    assert_eq!((r["ok"].clone(), r["landed"].clone(), r["way"].clone()), (json!(true), json!(true), json!("main")), "{r}");
    assert!(r.get("branch").is_none(), "no branch to merge: {r}");
    assert_plain(r["note"].as_str().unwrap());
    let now = p.gh_main();
    assert_ne!(now, theirs);
    // On top of GitHub's main line as it was, not of the copy's own work: the stranger's commit is the parent and is still in the history.
    assert_eq!(git_out(&p.bare, &["rev-parse", &format!("{now}^")]), theirs);
    assert_not_forced(&p, &theirs);
    // The files are the earlier version's.
    assert_eq!(git_out(&p.bare, &["show", "main:b.txt"]), "two");
    assert_eq!(git_out(&p.bare, &["show", "main:a.txt"]), "one");
    assert!(!std::process::Command::new("git").args(["cat-file", "-e", "main:c.txt"]).current_dir(&p.bare).status().unwrap().success(), "the later file is gone from the files, kept in the history");
    // The copy follows, and a new landed row says so.
    assert_eq!(git_out(&p.copy, &["rev-parse", "refs/remotes/origin/main"]), now);
    let h = history(&w, &id);
    assert_eq!((h.len(), h[0]["landed"].clone(), h[0]["status"].clone()), (before + 1, json!(true), json!("done")), "{h:?}");
    assert_eq!(h[0]["url"], format!("https://github.com/acme-test/site/commit/{now}"));
    assert_no_pass(&p, &[r.to_string(), feed(&w)]);
    cleanup(&w);
}

#[tokio::test]
async fn going_back_is_refused_for_a_bot_and_when_github_does_not_take_it_nothing_changes() {
    let (w, id, p) = ready("landgobackno", Some(("a.txt", "one\n"))).await;
    let (hid, _v1, theirs) = two_landings_and_a_stranger(&w, &id, &p).await;
    let before = history(&w, &id).len();
    let asked = p.log().len();
    assert_eq!(code_of(hood::rollback(st(&w), bot(), pid(&id), Json(json!({ "history_id": hid }))).await), 403);
    assert_eq!(p.log().len(), asked, "a Bot's try did not even ask GitHub for a pass");
    // GitHub's rules do not accept it: one plain sentence, nothing changed anywhere.
    sh(&p.bare, &["config", "receive.hideRefs", "refs/heads/main"]);
    let e = hood::rollback(st(&w), user(), pid(&id), Json(json!({ "history_id": hid }))).await.unwrap_err();
    assert_eq!(e.0.as_u16(), 409);
    assert_eq!(crate::error_text(&e), GO_BACK_STOPPED);
    assert_plain(crate::error_text(&e));
    assert_eq!(p.gh_main(), theirs);
    assert_eq!(history(&w, &id).len(), before, "no row for a go back that did not happen");
    assert_no_pass(&p, &[e.1.clone(), feed(&w)]);
    cleanup(&w);
}

#[tokio::test]
async fn the_joined_commit_is_the_owners_when_signed_in_and_the_old_default_when_not() {
    for (tag, signed) in [("landwho1", true), ("landwho2", false)] {
        let (w, id, p) = ready(tag, Some(("a.txt", "one\n"))).await;
        if signed {
            super::super::github::test_sign_in(&w.app, "acme-test", Some(4242));
        }
        sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
        save(&p, "b.txt", "mine\n", "mine");
        p.gh_commit("c.txt", "theirs\n", "theirs");
        let r = deploy(&w, &id, json!({ "bring_in": true })).await.unwrap();
        assert_eq!(r["brought_in"], json!(true), "{r}");
        assert_eq!(git_out(&p.copy, &["log", "-1", "--format=%s"]), MERGE_MESSAGE);
        let who = git_out(&p.copy, &["log", "-1", "--format=%an|%ae|%cn|%ce"]);
        if signed {
            assert_eq!(who, "acme-test|4242+acme-test@users.noreply.github.com|acme-test|4242+acme-test@users.noreply.github.com");
        } else {
            assert_eq!(who, "VectoCode|vectocode@localhost|VectoCode|vectocode@localhost");
        }
        cleanup(&w);
    }
}

const OWNER_EMAIL: &str = "4242+acme-test@users.noreply.github.com";

/// A save in the copy made by a Bot (its name as author), the way a save from before the owner signed in looks.
fn bot_save(p: &Pretend, file: &str, text: &str, msg: &str) -> String {
    std::fs::write(p.copy.join(file), text).unwrap();
    sh(&p.copy, &["add", "-A"]);
    sh(&p.copy, &["commit", "--quiet", "--author", "Bea <bea@vectocode.local>", "-m", msg]);
    git_out(&p.copy, &["rev-parse", "HEAD"])
}

#[tokio::test]
async fn a_bot_authored_head_goes_to_github_as_one_owner_commit_on_top_of_it() {
    for (tag, way) in [("tipmain", "main"), ("tipcopy", "copy")] {
        let (w, id, p) = ready(tag, Some(("a.txt", "one\n"))).await;
        sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
        let old = bot_save(&p, "b.txt", "two\n", "Bea: second");
        let old_main = p.gh_main();
        // The owner signs in after the Bot saved: the save is still the Bot's.
        super::super::github::test_sign_in(&w.app, "acme-test", Some(4242));
        let r = deploy(&w, &id, json!({ "way": way })).await.unwrap();
        let sent = if way == "main" { p.gh_main() } else { git_out(&p.bare, &["rev-parse", &format!("refs/heads/{}", r["branch"].as_str().unwrap())]) };
        assert_ne!(sent, old, "{r}");
        assert_eq!(git_out(&p.bare, &["log", "-1", "--format=%an|%ae|%cn|%ce|%s", &sent]), format!("acme-test|{OWNER_EMAIL}|acme-test|{OWNER_EMAIL}|Deploy"));
        assert_eq!(git_out(&p.bare, &["rev-parse", &format!("{sent}^")]), old, "the Bot's save is the parent, nothing rewritten");
        assert_eq!(git_out(&p.bare, &["rev-parse", &format!("{sent}^{{tree}}")]), git_out(&p.bare, &["rev-parse", &format!("{old}^{{tree}}")]), "same files");
        // The copy's own branch moved to it with compare-and-set (or follows GitHub's main line on the main way).
        if way == "copy" {
            assert_eq!(git_out(&p.copy, &["rev-parse", "vectocode-work"]), sent);
        } else {
            assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), sent);
            assert_not_forced(&p, &old_main);
        }
        assert_no_pass(&p, &[r.to_string(), feed(&w)]);
        cleanup(&w);
    }
}

#[tokio::test]
async fn an_owner_authored_head_and_a_signed_out_owner_leave_the_head_as_it_is() {
    // Already the owner's: sent as it is.
    let (w, id, p) = ready("tipowner", Some(("a.txt", "one\n"))).await;
    super::super::github::test_sign_in(&w.app, "acme-test", Some(4242));
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    std::fs::write(p.copy.join("b.txt"), "two\n").unwrap();
    sh(&p.copy, &["add", "-A"]);
    sh(&p.copy, &["commit", "--quiet", "--author", &format!("acme-test <{OWNER_EMAIL}>"), "-m", "mine"]);
    let head = git_out(&p.copy, &["rev-parse", "HEAD"]);
    deploy(&w, &id, json!({})).await.unwrap();
    assert_eq!(p.gh_main(), head);
    cleanup(&w);
    drop(p);
    // Signed out: nothing changes, the Bot's save goes as it is.
    let (w, id, p) = ready("tipout", Some(("a.txt", "one\n"))).await;
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let head = bot_save(&p, "b.txt", "two\n", "Bea: second");
    deploy(&w, &id, json!({})).await.unwrap();
    assert_eq!(p.gh_main(), head);
    assert_eq!(git_out(&p.copy, &["rev-parse", "vectocode-work"]), head);
    cleanup(&w);
}

#[tokio::test]
async fn the_owner_commit_is_not_made_on_the_empty_tree_or_a_detached_head_and_the_key_check_looks_at_what_is_sent() {
    let (w, _id, p) = ready("tipedge", Some(("a.txt", "one\n"))).await;
    let who = ("acme-test".to_string(), OWNER_EMAIL.to_string());
    // The empty start commit (empty tree) is never wrapped.
    let empty_tree = git_out(&p.copy, &["hash-object", "-t", "tree", "-w", "--", "/dev/null"]);
    let start = git_out(&p.copy, &["-c", "user.name=t", "-c", "user.email=t@t", "commit-tree", &empty_tree, "-m", "empty"]);
    assert_eq!(hood::owner_tip(&p.copy, Some(&who), &start, None).await, start);
    // A detached head cannot move a branch, so it goes as it is.
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    let bot = bot_save(&p, "b.txt", "two\n", "Bea: second");
    sh(&p.copy, &["checkout", "--quiet", "--detach"]);
    assert_eq!(hood::owner_tip(&p.copy, Some(&who), &bot, None).await, bot);
    sh(&p.copy, &["checkout", "--quiet", "vectocode-work"]);
    // Not signed in: unchanged.
    assert_eq!(hood::owner_tip(&p.copy, None, &bot, None).await, bot);
    // A branch that moved on since the head was read is not moved (compare-and-set), and the old head is returned.
    let other = save(&p, "c.txt", "three\n", "moved on");
    assert_eq!(hood::owner_tip_locked(&p.copy, Some(&who), &bot, Some("vectocode-work")).await, bot);
    assert_eq!(git_out(&p.copy, &["rev-parse", "vectocode-work"]), other);
    cleanup(&w);
}

#[tokio::test]
async fn a_key_in_a_bot_authored_head_still_stops_the_send_after_the_owner_commit() {
    let (w, id, p) = ready("tipkey", Some(("a.txt", "one\n"))).await;
    seed_key(&w, &id, "API_KEY", "sk_live_abcdef123456");
    super::super::github::test_sign_in(&w.app, "acme-test", Some(4242));
    sh(&p.copy, &["checkout", "--quiet", "-b", "vectocode-work"]);
    bot_save(&p, "b.txt", "token sk_live_abcdef123456\n", "Bea: oops");
    let old_main = p.gh_main();
    let e = deploy(&w, &id, json!({})).await.unwrap_err();
    assert_eq!((e.0.as_u16(), code_name(&e).as_str()), (409, "keys_found"), "{}", e.1);
    assert!(e.1.contains("API_KEY") && !e.1.contains("sk_live_abcdef123456"), "the name is said, the value never: {}", e.1);
    assert_eq!(p.gh_main(), old_main, "nothing was sent");
    cleanup(&w);
}

/// The copy stands on main, its head is exactly GitHub's main and is not the owner's (made on GitHub with another email).
async fn on_main_with_a_github_head(tag: &str) -> (W, String, Pretend, String) {
    let (w, id, p) = ready(tag, Some(("a.txt", "one\n"))).await;
    super::super::github::test_sign_in(&w.app, "acme-test", Some(4242));
    let g = p.gh_commit("b.txt", "two\n", "made on github");
    sh(&p.copy, &["fetch", "--quiet", p.bare.to_str().unwrap(), "main"]);
    sh(&p.copy, &["merge", "--quiet", "--ff-only", "FETCH_HEAD"]);
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), g);
    assert_ne!(git_out(&p.copy, &["log", "-1", "--format=%ae"]), OWNER_EMAIL);
    (w, id, p, g)
}

#[tokio::test]
async fn the_copy_way_never_moves_the_copys_main_line_and_get_the_latest_still_works() {
    let (w, id, p, g) = on_main_with_a_github_head("tipkeepmain").await;
    let r = deploy(&w, &id, json!({ "way": "copy" })).await.unwrap();
    let sent = git_out(&p.bare, &["rev-parse", &format!("refs/heads/{}", r["branch"].as_str().unwrap())]);
    assert_ne!(sent, g, "{r}");
    assert_eq!(git_out(&p.bare, &["log", "-1", "--format=%ae|%s", &sent]), format!("{OWNER_EMAIL}|Deploy"));
    assert_eq!(git_out(&p.bare, &["rev-parse", &format!("{sent}^")]), g);
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), g, "the copy's own main line stays where it was");
    assert_eq!(p.gh_main(), g, "GitHub's main line is not touched by a copy-way send");
    // GitHub's main moves on: Get the latest still moves the copy's main line forward.
    let g2 = p.gh_commit("c.txt", "three\n", "three");
    let l = super::super::code_heal::git_latest(st(&w), ru(), pid(&id)).await.unwrap().0;
    assert_eq!(l["state"], json!("updated"), "{l}");
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), g2);
    cleanup(&w);
}

#[tokio::test]
async fn a_head_by_someone_else_that_github_already_has_still_gets_its_owner_commit_once() {
    let (w, id, p, g) = on_main_with_a_github_head("tipalready").await;
    let r = deploy(&w, &id, json!({ "way": "main" })).await.unwrap();
    let now = p.gh_main();
    assert_ne!(now, g, "{r}");
    assert_eq!(git_out(&p.bare, &["log", "-1", "--format=%ae|%s", &now]), format!("{OWNER_EMAIL}|Deploy"));
    assert_eq!(git_out(&p.bare, &["rev-parse", &format!("{now}^")]), g);
    assert_not_forced(&p, &g);
    // A second tap adds nothing.
    let r2 = deploy(&w, &id, json!({ "way": "main" })).await.unwrap();
    assert_eq!(p.gh_main(), now, "{r2}");
    assert_eq!(git_out(&p.copy, &["rev-parse", "main"]), now);
    assert_eq!(git_out(&p.bare, &["rev-list", "--count", "main"]), git_out(&p.copy, &["rev-list", "--count", "main"]));
    cleanup(&w);
}

#[tokio::test]
async fn verify_main_sha_fails_closed_when_github_main_does_not_match_pushed_commit() {
    let (w, id, _p) = ready("verifymismatch", Some(("a.txt", "one\n"))).await;
    let c = hood::ctx(&w.app, &id).unwrap();
    let real = hood::resolve(&c.dir, "HEAD").await.unwrap();
    assert_eq!(verify_main_sha(&w.app, &c, "main", &real).await.ok(), Some(true));
    let bogus = "0".repeat(40);
    let err = verify_main_sha(&w.app, &c, "main", &bogus).await.err().expect("mismatched remote SHA must fail closed");
    assert!(err.error.1.contains("did not match") || err.error.1.contains("shows"), "{}", err.error.1);
    cleanup(&w);
}
