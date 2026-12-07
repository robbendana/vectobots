//! A copy with no first commit heals itself, and "Get the latest from GitHub".
//! Plain words: docs/vectocode-hood.md ("The first commit" and "Get the latest").
//!
//! The bug this closes: a project attached to a brand-new EMPTY GitHub repo. The clone has no first commit and no main line,
//! so nothing could be saved, and when the owner added a README on GitHub by hand nothing could bring it in.
//!
//! - `ensure_first_commit` (every action that needs a commit calls it through `code_hood::ctx_make`; also right after a clone):
//!   when HEAD does not resolve, under the one copy lock and behind the disk guard, it reads GitHub's main line with a short-lived
//!   READ-only pass (`github::fetch_main`; the pass never reaches `.git/config`, a log, an answer or a Bot).
//!   - GitHub has the default branch: the copy is put on it (a local branch of that name at GitHub's commit). Files already lying in
//!     the copy are never lost and never overwritten: a file that is the same as GitHub's is simply clean; a file that differs (or
//!     sits where GitHub has a folder, or the other way round) is KEPT as it is and shows as a change not saved yet. The feed says so.
//!   - GitHub is still empty, or the project has no repo: one empty first commit on the default branch name (`main` when unknown),
//!     made locally exactly like the blank-project copy. Nothing is sent to GitHub.
//!   - GitHub cannot be reached: nothing is made and the person gets a plain sentence. (A local first commit made now would later
//!     not line up with a README GitHub may already have.)
//! - `POST /vc/projects/{id}/git/latest` (`git_latest`): "Get the latest". Reads GitHub's main line and moves the copy's main line
//!   forward to it, only forward. Never a forced move, never a merge commit, never loses an unsaved file. On the main line and clean
//!   the files move with it; on a working branch only the main line's name moves (the working branch is touched only by the
//!   existing `code_build::restart_work_if_stale` rule, and only when it is the current one and clean); both sides moved: nothing
//!   changes and the answer says so. The person and a Bot on the team may ask (read-only towards GitHub; Bots never push).

use super::{activity, code, code_build, code_hood as hood, code_space, github};
use super::{AppState, Caller};
use crate::runner::App;
use crate::ApiError;
use axum::extract::{Path as UrlPath, State};
use axum::Json;
use serde_json::{json, Value};
use std::path::Path;

type Res<T = Json<Value>> = Result<T, ApiError>;

/// The message of the one empty commit that starts a copy (the same words the blank-project copy uses).
pub(crate) const FIRST_MESSAGE: &str = "Start of the project";
/// GitHub gets this long to answer before the person is told to try again.

/// What the person is told when GitHub's files would replace a file here that is kept out of the project's saved files.
pub(crate) const IGNORED_IN_WAY: &str = "GitHub has a file that would replace a file here that is kept out of the project's saved files, so nothing was changed. Move that file away, then try again.";

const COULD_NOT: &str = "The working copy could not be started. Nothing was changed.";

/// Git's own words never reach the screen: they go to the server log, and the person gets one plain sentence.
fn git_detail(what: &str, detail: &dyn std::fmt::Display, plain: &str) -> ApiError {
    eprintln!("code_heal: git failed while trying to {what}: {detail}");
    hood::conflict(plain)
}

/// What `ensure_first_commit` did.
#[derive(Debug, PartialEq)]
pub(crate) enum Healed {
    /// The copy already had a commit (or one was made by someone a moment ago): nothing to do.
    Already,
    /// GitHub's main line was put in: `files` files in all, and the files that were already in the copy and differ from GitHub's
    /// (kept as they are, up to five names).
    Landed { files: usize, kept: Vec<String> },
    /// GitHub has nothing yet (or there is no GitHub repo): one empty first commit was made here.
    Empty,
}

/// The name the copy's main line gets: the project's own default branch, `main` when it is unknown or odd.
pub(crate) fn default_name(default: &str) -> String {
    if github::valid_branch(default) && !default.starts_with("refs/") { default.to_string() } else { "main".to_string() }
}

async fn has_commit(dir: &Path) -> bool {
    hood::resolve(dir, "HEAD").await.is_some()
}

/// Makes sure the copy of the project has a first commit. Safe to call again and again, and from two requests at once (the copy
/// lock makes the second wait, then see the work is done). The caller must NOT hold the copy lock (it is not re-entrant).
pub(crate) async fn ensure_first_commit(app: &App, c: &hood::Ctx) -> Res<Healed> {
    if has_commit(&c.dir).await {
        return Ok(Healed::Already);
    }
    // Heavy work waits when the server is low on space (code_space.rs).
    if let Some(m) = code_space::guard_message(app).await {
        return Err(hood::conflict(m));
    }
    let who = github::commit_identity(app).await;
    let _one = hood::copy_lock(&c.dir).await;
    if has_commit(&c.dir).await {
        return Ok(Healed::Already);
    }
    let default = default_name(&c.default);
    let remote = if c.p.repo.is_empty() { None } else { read_main(app, c, &default).await? };
    let healed = settle(&c.dir, &default, remote.as_deref(), who.as_ref()).await?;
    if let Healed::Landed { files, kept } = &healed {
        activity::log(app, None, "control", &format!("Code: the files from GitHub came into {} ({} file{}).", c.p.name, files, if *files == 1 { "" } else { "s" }), None, None);
        if !kept.is_empty() {
            activity::log(app, None, "control", &format!("Code: files already in the copy of {} differ from GitHub's: {}. They were kept as they were and wait as changes not saved yet.", c.p.name, kept.join(", ")), None, None);
        }
    }
    Ok(healed)
}

/// GitHub's main line into the copy as `origin/<default>` (the time limit and the pass's return are inside `github::fetch_main`).
/// `None`: GitHub has no main line yet.
pub(crate) async fn read_main(app: &App, c: &hood::Ctx, default: &str) -> Res<Option<String>> {
    github::fetch_main(app, &c.p.repo, &c.dir, default).await
}

/// Right after a clone finished (github.rs `start_copy`): the clone of an empty repo has no commit, so one empty first commit is
/// made on the default branch name now. The clone just read everything GitHub had, so there is nothing to ask GitHub. Best effort:
/// a failure is logged and the first action that needs a commit tries again through `ensure_first_commit`.
pub(crate) async fn first_commit_after_clone(app: &App, dir: &Path, default: &str) {
    if has_commit(dir).await {
        return;
    }
    let who = github::commit_identity(app).await;
    let _one = hood::copy_lock(dir).await;
    if has_commit(dir).await {
        return;
    }
    if let Err(e) = settle(dir, &default_name(default), None, who.as_ref()).await {
        eprintln!("code_heal: the first commit after a clone could not be made: {}", e.1);
    }
}

/// With the copy lock held and no commit in the copy: GitHub's commit (`Some`) or one empty commit (`None`).
async fn settle(dir: &Path, default: &str, remote: Option<&str>, who: Option<&(String, String)>) -> Res<Healed> {
    let head = format!("refs/heads/{default}");
    // HEAD points somewhere that has no commit yet while the main line already exists: just stand on it.
    if hood::resolve(dir, &head).await.is_some() {
        hood::git_text(dir, &["symbolic-ref", "HEAD", &head]).await.map_err(|e| git_detail("stand on the main line", &e, COULD_NOT))?;
        return Ok(Healed::Already);
    }
    match remote {
        Some(sha) => land(dir, default, sha).await,
        None => {
            empty_first_commit(dir, default, who).await?;
            Ok(Healed::Empty)
        }
    }
}

/// One empty commit, made from the empty tree so that nothing lying in the copy (staged by hand, written by a Bot) goes into it.
async fn empty_first_commit(dir: &Path, default: &str, who: Option<&(String, String)>) -> Res<()> {
    let head = format!("refs/heads/{default}");
    let fail = |e: String| git_detail("make the first commit", &e, COULD_NOT);
    let tree = hood::git_text(dir, &["hash-object", "-t", "tree", "-w", "--", "/dev/null"]).await.map_err(fail)?;
    let commit = hood::git_text_as(dir, &["commit-tree", &tree, "-m", FIRST_MESSAGE], who).await.map_err(fail)?;
    // `""` as the old value: the main line is made only when it does not exist, never moved.
    hood::git_text(dir, &["update-ref", &head, &commit, ""]).await.map_err(fail)?;
    hood::git_text(dir, &["symbolic-ref", "HEAD", &head]).await.map_err(fail)?;
    Ok(())
}

/// Puts the copy on `default` at `sha` (GitHub's commit, already fetched). The files already in the copy stay as they are.
async fn land(dir: &Path, default: &str, sha: &str) -> Res<Healed> {
    let fail = |e: String| git_detail("put GitHub's files in the copy", &e, COULD_NOT);
    let listing = hood::git(dir, &["ls-tree", "-r", "-z", "--full-tree", sha], 8_000_000, 60).await.map_err(fail)?;
    if listing.was_cut() {
        return Err(hood::conflict("GitHub's project is too big to bring in here. Nothing was changed."));
    }
    let text = listing.text();
    let (mut restore, mut kept, mut files): (Vec<String>, Vec<String>, usize) = (Vec::new(), Vec::new(), 0);
    for entry in text.split('\0').filter(|e| !e.is_empty()) {
        // `<mode> <type> <sha>\t<path>`
        let Some((meta, path)) = entry.split_once('\t') else { continue };
        let mut m = meta.split_whitespace();
        let (mode, kind, blob) = (m.next().unwrap_or(""), m.next().unwrap_or(""), m.next().unwrap_or(""));
        if kind != "blob" || path.is_empty() || path.split('/').any(|p| p == ".." || p == ".git") {
            continue;
        }
        files += 1;
        match std::fs::symlink_metadata(dir.join(path)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => restore.push(path.to_string()),
            Ok(meta) if meta.is_file() && mode != "120000" => {
                // Raw bytes, no filters: the same bytes as GitHub's file are simply clean; anything else is somebody's work.
                let same = hood::git_text(dir, &["hash-object", "--no-filters", "--", path]).await.is_ok_and(|h| h == blob);
                if !same {
                    kept.push(path.to_string());
                }
            }
            _ => kept.push(path.to_string()),
        }
    }
    let head = format!("refs/heads/{default}");
    hood::git_text(dir, &["update-ref", &head, sha, ""]).await.map_err(fail)?;
    hood::git_text(dir, &["symbolic-ref", "HEAD", &head]).await.map_err(fail)?;
    // The index takes GitHub's tree; the files in the folder are not touched by this.
    hood::git_text(dir, &["reset", "--quiet"]).await.map_err(fail)?;
    // Only files that are missing are made (checkout-index never overwrites a file that is there).
    for chunk in restore.chunks(100) {
        let mut args: Vec<&str> = vec!["checkout-index", "--quiet", "--"];
        args.extend(chunk.iter().map(String::as_str));
        if let Err(e) = hood::git_text(dir, &args).await {
            eprintln!("code_heal: some of GitHub's files could not be put in the copy: {e}");
        }
    }
    kept.truncate(5);
    Ok(Healed::Landed { files, kept })
}

// ---------------------------------------------------------------- Get the latest

fn changes_word(n: u64) -> String {
    if n == 1 { "1 new change arrived.".to_string() } else { format!("{n} new changes arrived.") }
}

/// `POST /vc/projects/{id}/git/latest` (`?from=<bot id>` for a Bot on the team). Answers plain facts: how many new changes arrived,
/// "Already up to date.", or a plain refusal (409). Nothing is ever sent to GitHub from here.
pub(crate) async fn git_latest(State(app): State<AppState>, rd: hood::Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    let p = code::project(&app, &id)?;
    if p.repo.is_empty() {
        return Err(hood::conflict("This project is not on GitHub, so there is nothing to get."));
    }
    let c = hood::ctx(&app, &id)?;
    let who = (rd.caller == Caller::Bot).then(|| rd.from.clone()).flatten();
    // A copy with no first commit heals first (this reads GitHub itself); what it did is the answer.
    match ensure_first_commit(&app, &c).await? {
        Healed::Already => {}
        Healed::Empty => return Ok(Json(json!({ "ok": true, "state": "same", "changes": 0, "message": "GitHub has no files yet, so there is nothing to get." }))),
        Healed::Landed { files, kept } => {
            // Plain facts: GitHub's files came in; any that differ from the ones already here were kept as they were (their names are in `kept`).
            return Ok(Json(json!({ "ok": true, "state": "updated", "landed": true, "files": files, "changes": 0, "kept": kept, "message": "The latest from GitHub came in." })));
        }
    }
    if let Some(m) = code_space::guard_message(&app).await {
        return Err(hood::conflict(m));
    }
    let default = default_name(&c.default);
    let Some(remote) = read_main(&app, &c, &default).await? else {
        // GitHub has no main line: nothing to get. "Already up to date" would be wrong when the copy holds saved work that GitHub
        // has never had (a renamed default branch, or a first Deploy to an empty repo), so that case says so plainly.
        let saved_work = match hood::resolve(&c.dir, "HEAD").await {
            Some(h) => !is_placeholder(&c.dir, &h).await,
            None => false,
        };
        let message = if saved_work {
            "GitHub has no main line yet, so there is nothing to get. The work saved here is not on GitHub's main line."
        } else {
            "GitHub has no files yet, so there is nothing to get."
        };
        return Ok(Json(json!({ "ok": true, "state": "same", "changes": 0, "message": message })));
    };
    let _one = hood::copy_lock(&c.dir).await;
    let answer = move_forward(&c, &default, &remote).await?;
    if answer["state"] == "updated" {
        let n = answer["changes"].as_u64().unwrap_or(0);
        activity::log(&app, who.as_deref(), "control", &format!("Code: the latest from GitHub came into {} ({} new change{}).", c.p.name, n, if n == 1 { "" } else { "s" }), None, None);
    }
    Ok(Json(answer))
}

/// For the Builder's first save, BEFORE the copy lock is taken: when the copy stands on the main line, that is only our empty start
/// commit and there is no work branch yet, GitHub is read now (the network never runs under the lock). `Some(commit)` is GitHub's
/// main line when it has files of its own by now. GitHub out of reach (or empty): `None`, and the save carries on as before.
pub(crate) async fn read_for_first_save(app: &App, c: &hood::Ctx) -> Option<String> {
    if !empty_start_without_work(c).await {
        return None;
    }
    read_main(app, c, &default_name(&c.default)).await.ok().flatten()
}

async fn empty_start_without_work(c: &hood::Ctx) -> bool {
    if c.p.repo.is_empty() || hood::resolve(&c.dir, &format!("refs/heads/{}", code_build::WORK_BRANCH)).await.is_some() {
        return false;
    }
    let default = default_name(&c.default);
    let Some(local) = hood::resolve(&c.dir, &format!("refs/heads/{default}")).await else { return false };
    hood::working_branch(&c.dir).await == default && is_placeholder(&c.dir, &local).await
}

/// For the Builder's first save (code_build.rs `working_ground`, the copy lock held, the tree clean, no work branch yet): the main
/// line steps onto GitHub's commit (`remote`, read by `read_for_first_save` before the lock), so the work branch grows from history
/// GitHub accepts. It is checked again here, and nothing here touches the network or the store.
pub(crate) async fn catch_up_empty_start(c: &hood::Ctx, remote: Option<&str>) {
    let Some(remote) = remote else { return };
    if !empty_start_without_work(c).await {
        return;
    }
    if let Err(e) = move_forward(c, &default_name(&c.default), remote).await {
        eprintln!("code_heal: the main line could not step onto GitHub's before the first save: {}", e.1);
    }
}

/// True when `sha` is exactly the empty first commit this module makes: the only commit, no parent, no files, our own message.
async fn is_placeholder(dir: &Path, sha: &str) -> bool {
    let (Ok(parents), Ok(subject), Ok(tree), Ok(empty)) = (
        hood::git_text(dir, &["rev-list", "--parents", "--max-count=1", sha]).await,
        hood::git_text(dir, &["log", "-1", "--format=%s", sha]).await,
        hood::git_text(dir, &["rev-parse", &format!("{sha}^{{tree}}")]).await,
        hood::git_text(dir, &["hash-object", "-t", "tree", "--", "/dev/null"]).await,
    ) else {
        return false;
    };
    parents == sha && subject == FIRST_MESSAGE && tree == empty
}

/// With the copy lock held: moves the copy's main line forward to `remote` (GitHub's commit, already fetched). Never backward,
/// never forced, never a merge commit.
async fn move_forward(c: &hood::Ctx, default: &str, remote: &str) -> Res<Value> {
    let head = format!("refs/heads/{default}");
    let fail = |e: String| git_detail("bring in the latest from GitHub", &e, "The latest could not be brought in. Nothing was changed.");
    let current = hood::working_branch(&c.dir).await;
    let Some(local) = hood::resolve(&c.dir, &head).await else {
        // There is no main line here yet (the copy stands on another branch): make it, at GitHub's commit.
        hood::git_text(&c.dir, &["update-ref", &head, remote, ""]).await.map_err(fail)?;
        let n: u64 = hood::git_text(&c.dir, &["rev-list", "--count", remote]).await.ok().and_then(|s| s.parse().ok()).unwrap_or(0);
        return Ok(json!({ "ok": true, "state": "updated", "changes": n, "moved_files": false, "message": changes_word(n) }));
    };
    if local == remote || hood::git_text(&c.dir, &["merge-base", "--is-ancestor", remote, &local]).await.is_ok() {
        // The same, or this copy's main line is already ahead of GitHub's.
        return Ok(json!({ "ok": true, "state": "same", "changes": 0, "message": "Already up to date." }));
    }
    let forward = hood::git_text(&c.dir, &["merge-base", "--is-ancestor", &local, remote]).await.is_ok();
    // The one empty commit that `ensure_first_commit` made while GitHub was still empty holds nothing: when GitHub has since got
    // files of its own, the main line steps onto GitHub's (nothing is lost: there is nothing on it).
    let placeholder = !forward && is_placeholder(&c.dir, &local).await;
    if !forward && !placeholder {
        return Err(hood::conflict("GitHub's main line and this copy's main line have each moved on, so nothing was changed. Someone has to join them first."));
    }
    let range = if forward { format!("{local}..{remote}") } else { remote.to_string() };
    let n: u64 = hood::git_text(&c.dir, &["rev-list", "--count", &range]).await.ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let clean = || async { hood::git_text(&c.dir, &["status", "--porcelain", "--untracked-files=normal"]).await.map(|s| s.is_empty()) };
    if current == default {
        // On the main line the files move with it, and only when nothing waits to be saved (so nothing can be lost).
        if !clean().await.map_err(fail)? {
            return Err(hood::conflict("The working copy has changes that are not saved yet, so nothing was changed. Save or undo them, then try again."));
        }
        // `--ff-only` goes forward only. Off the empty start (nothing on it), `checkout -B` moves the name and the files. Both refuse,
        // changing nothing, to replace a file that is kept out of the saved files (ignored) on this side but that GitHub has.
        let args: Vec<&str> = if forward { vec!["merge", "--ff-only", "--no-overwrite-ignore", "--quiet", remote] } else { vec!["checkout", "--quiet", "--no-overwrite-ignore", "-B", default, remote] };
        if let Err(e) = hood::git_text(&c.dir, &args).await {
            return Err(if e.contains("ignored") || e.contains("overwritten") { hood::conflict(IGNORED_IN_WAY) } else { fail(e) });
        }
        return Ok(json!({ "ok": true, "state": "updated", "changes": n, "moved_files": true, "message": changes_word(n) }));
    }
    // On a working branch (or no branch): only the main line's own name moves, from exactly where it is now.
    hood::git_text(&c.dir, &["update-ref", &head, remote, &local]).await.map_err(fail)?;
    // The one existing rule that may restart the working branch (when everything on it is already in main). Only when it is the
    // branch the copy stands on and nothing waits to be saved.
    if current == code_build::WORK_BRANCH && clean().await.unwrap_or(false) {
        code_build::restart_work_branch(c).await;
    }
    Ok(json!({ "ok": true, "state": "updated", "changes": n, "moved_files": false, "message": format!("{} The working copy you are on was not changed.", changes_word(n)) }))
}

#[cfg(test)]
#[path = "code_heal_tests.rs"]
pub(crate) mod tests;
