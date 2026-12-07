//! Deploy to GitHub, straight to the main line. Plain words: docs/vectocode-hood.md ("Deploy to the main line").
//!
//! The person's own tap on Deploy sends the exact commit the key check passed to GitHub's main line, so there is no pull request
//! to merge by hand (the person links the repo to a host on the host's side, so a landing on the main line puts the site live).
//! Bots never come here: `code_env::deploy_post` refuses a Bot's token, and a card's Approve is the person's own tap.
//!
//! - GitHub's main line is read first (read-only, `code_heal::read_main`), then one of:
//!   a. it is part of the work's history, or GitHub has no main line yet (an empty repo, which this send then starts): the commit is
//!      sent with a plain push (`github::push_main_commit`: no `+`, no force, ever). Then the copy's own main line name, the
//!      "already sent" marker and the working branch follow (`settle_local`).
//!   b. it moved on: NOTHING is sent. The answer (`main_moved`) offers "Bring it in and deploy": GitHub's main line is merged into
//!      the copy as one commit, only when it merges cleanly and nothing waits to be saved; then the key check runs again on the new
//!      commit and the send goes as in a. When it clashes (`main_clash`) nothing is touched and the way out is a copy.
//!   c. GitHub refuses the push (rules on the main line, no permission): `main_refused`. Nothing else changed.
//! - The way a project's Deploy goes is the person's choice, kept per project (`deploy_choice.way`, additive). The default is the main
//!   line. "As a copy" is the old way (a new branch the person merges) and stays reachable.
//! - Git's own words go to the server log; the person gets one plain sentence. The pass never leaves `github.rs`.

use super::{code_build, code_heal, code_hood as hood, github};
use crate::runner::App;
use crate::ApiError;
use axum::http::StatusCode;
use serde_json::json;
use std::path::Path;

/// How a Deploy to GitHub goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Way {
    /// Straight to GitHub's main line (the default).
    Main,
    /// To a new branch the person merges themselves (the old way).
    Copy,
}

impl Way {
    pub(crate) fn from_text(s: &str) -> Option<Way> {
        match s.trim() {
            "main" | "" => Some(Way::Main),
            "copy" => Some(Way::Copy),
            _ => None,
        }
    }
    pub(crate) fn word(self) -> &'static str {
        match self {
            Way::Main => "main",
            Way::Copy => "copy",
        }
    }
}

/// What the person's request says about this one send.
#[derive(Clone, Default)]
pub(crate) struct How {
    /// This send only; `None` takes the project's own choice.
    pub(crate) way: Option<Way>,
    /// "Bring it in and deploy": join GitHub's main line into the copy first when it moved on.
    pub(crate) bring_in: bool,
    /// Optional isolated per-task worktree id (`R3.1`) whose committed `HEAD` lands instead of `repo/`.
    pub(crate) task_id: Option<String>,
}

impl How {
    pub(crate) fn of(v: &serde_json::Value) -> Result<How, ApiError> {
        let way = match v.get("way") {
            None | Some(serde_json::Value::Null) => None,
            Some(w) => Some(w.as_str().and_then(Way::from_text).ok_or_else(|| crate::bad("Pick the main line or a copy."))?),
        };
        let task_id = v.get("task_id").and_then(|t| t.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(super::code_worktree::validate_task_id).transpose()?;
        Ok(How { way, bring_in: v["bring_in"] == json!(true), task_id })
    }
    /// The way this send goes: the request's own, else the project's saved choice.
    pub(crate) fn resolve(&self, app: &App, id: &str) -> Way {
        if let Some(w) = self.way {
            return w;
        }
        super::code_env::way_of(app, id)
    }
}

/// THE ONE SWITCH for a Deploy card (or a go-back card) that a Bot proposed and the OWNER approves with their own tap: true = it goes the
/// way the project's own choice says (the main line by default, so a site linked to GitHub goes live); false = a card always goes the
/// copy way (a new branch the owner finishes on GitHub). Flip this one line to change it. The card's own words follow it
/// (`GET deploy` carries `card_lands_on_main`, code.js reads it). Bots never send anything either way: only the owner's tap does.
pub(crate) const fn card_lands_on_main() -> bool {
    true
}

/// How an approved card is sent, for the given setting of `card_lands_on_main()`.
pub(crate) fn card_how(lands_on_main: bool) -> How {
    if lands_on_main { How::default() } else { How { way: Some(Way::Copy), bring_in: false, task_id: None } }
}

/// What a landing did.
pub(crate) struct Landed {
    pub(crate) sha: String,
    pub(crate) default: String,
    /// The keys the person chose to send anyway (for the activity line).
    pub(crate) hits: Vec<hood::KeyHit>,
    /// GitHub's main line was joined into the copy first.
    pub(crate) brought_in: bool,
    /// False when GitHub already had this commit (nothing needed sending).
    pub(crate) sent: bool,
    /// Confirmed by re-reading GitHub's main line ref after sending (`remote == sha`).
    pub(crate) verified: bool,
}

/// Why nothing landed. `question` is true when it is a choice for the person (not a failure): the screen shows it as one.
pub(crate) struct Stopped {
    pub(crate) error: ApiError,
    pub(crate) question: bool,
}

impl From<ApiError> for Stopped {
    fn from(error: ApiError) -> Self {
        Stopped { error, question: false }
    }
}

const MOVED: &str = "GitHub's main line has changes that your copy does not have yet. Nothing was sent.";
const CLASH: &str = "GitHub's main line and your work changed the same places, so they cannot be joined here. Nothing was sent.";
const NOT_SAVED: &str = "Your copy has changes that are not saved yet, so GitHub's changes cannot be joined in. Nothing was sent.";
const REFUSED: &str = "GitHub did not accept it on the main line. Nothing was sent.";
/// Going back on the main line: GitHub's main line could not be read, moved while it was being sent, or did not take it.
pub(crate) const GO_BACK_STOPPED: &str = "GitHub's main line could not take the earlier version right now. Nothing was changed.";
const NOT_BROUGHT: &str = "GitHub's changes could not be brought in. Nothing was changed.";
const MERGE_MESSAGE: &str = "Bring in the latest from GitHub";

fn answer(code: &str, msg: &str) -> Stopped {
    Stopped { error: crate::coded_with(StatusCode::CONFLICT, code, &json!({}), msg), question: true }
}

/// True when `commit` already has `remote` in its history (or is it): GitHub's main line is behind or at the work, so a plain
/// push can only go forward.
async fn comes_on_top(dir: &Path, remote: &str, commit: &str) -> bool {
    remote == commit || hood::git_text(dir, &["merge-base", "--is-ancestor", remote, commit]).await.is_ok()
}

async fn clean(dir: &Path) -> bool {
    hood::git_text(dir, &["status", "--porcelain", "--untracked-files=normal"]).await.is_ok_and(|s| s.is_empty())
}

/// A dry run of the join: git writes the merged files as loose objects (nothing in the copy moves). The merged tree, or None when it clashes.
async fn merged_tree(dir: &Path, ours: &str, theirs: &str) -> Option<String> {
    let out = hood::git_text(dir, &["merge-tree", "--write-tree", "--allow-unrelated-histories", ours, theirs]).await.ok()?;
    let tree = out.lines().next()?.trim().to_string();
    (tree.len() == 40 && tree.bytes().all(|b| b.is_ascii_hexdigit())).then_some(tree)
}

/// GitHub's main line moved on (`remote`): nothing is sent. One choice for the screen.
async fn moved(dir: &Path, remote: &str, commit: &str) -> Stopped {
    if !clean(dir).await {
        return answer("main_clash", NOT_SAVED);
    }
    // GitHub already holds all of the work (it only has more): bringing it in is a plain move forward.
    let behind = hood::git_text(dir, &["merge-base", "--is-ancestor", commit, remote]).await.is_ok();
    if behind || merged_tree(dir, commit, remote).await.is_some() {
        answer("main_moved", MOVED)
    } else {
        answer("main_clash", CLASH)
    }
}

/// With GitHub's main line (`remote`, already fetched) joined into the copy as one commit. Returns the copy's new head.
/// Under the copy lock, no network, and the copy is exactly as before when it cannot be done.
async fn bring_in(c: &hood::Ctx, remote: &str, who: Option<&(String, String)>) -> Result<String, Stopped> {
    let _one = hood::copy_lock(&c.dir).await;
    if !clean(&c.dir).await {
        return Err(answer("main_clash", NOT_SAVED));
    }
    let head = hood::resolve(&c.dir, "HEAD").await.ok_or_else(|| Stopped::from(hood::conflict("The working copy has no commits yet. Nothing was sent.")))?;
    let fail = |what: &str, e: &dyn std::fmt::Display| {
        eprintln!("code_land: could not {what}: {e}");
        Stopped::from(hood::conflict(NOT_BROUGHT))
    };
    // GitHub already holds all of the work: just move forward to it.
    let target = if hood::git_text(&c.dir, &["merge-base", "--is-ancestor", &head, remote]).await.is_ok() {
        remote.to_string()
    } else {
        let Some(tree) = merged_tree(&c.dir, &head, remote).await else { return Err(answer("main_clash", CLASH)) };
        hood::git_text_as(&c.dir, &["commit-tree", &tree, "-p", &head, "-p", remote, "-m", MERGE_MESSAGE], who).await.map_err(|e| fail("make the joined commit", &e))?
    };
    // `--ff-only` refuses (and changes nothing) rather than ever touching a file that is not clean.
    // `--no-overwrite-ignore`: a file the copy keeps out of the project (a local .env, say) is never replaced by GitHub's. Git refuses instead,
    // and the person gets the copy way out.
    if let Err(e) = hood::git_text(&c.dir, &["merge", "--ff-only", "--no-overwrite-ignore", "--quiet", &target]).await {
        eprintln!("code_land: could not move the copy to the joined commit: {e}");
        return Err(answer("main_clash", NOT_BROUGHT));
    }
    if hood::resolve(&c.dir, "HEAD").await.as_deref() != Some(target.as_str()) {
        return Err(Stopped::from(hood::conflict(NOT_BROUGHT)));
    }
    Ok(target)
}

/// After the push worked (copy lock, no network): what the copy knows about GitHub, the main line's own name, the "already sent"
/// note and the working branch. Best effort: a failure only means the next look at the copy sees a little more.
async fn settle_local(c: &hood::Ctx, default: &str, sha: &str) {
    let _one = hood::copy_lock(&c.dir).await;
    let dir = &c.dir;
    // What GitHub has now (the same note the branch push leaves).
    let _ = hood::git_text(dir, &["update-ref", &format!("refs/remotes/origin/{default}"), sha]).await;
    // The copy's own main line name follows, only forward (never over work that is not in the commit).
    let head = format!("refs/heads/{default}");
    match hood::resolve(dir, &head).await {
        None => {
            let _ = hood::git_text(dir, &["update-ref", &head, sha, ""]).await;
        }
        Some(local) if local == sha => {}
        Some(local) if hood::git_text(dir, &["merge-base", "--is-ancestor", &local, sha]).await.is_ok() => {
            if let Err(e) = hood::git_text(dir, &["update-ref", &head, sha, &local]).await {
                eprintln!("code_land: the main line of the copy could not follow: {e}");
            }
        }
        Some(_) => eprintln!("code_land: the copy's main line has work that this send does not have, so it was left as it is"),
    }
    hood::record_sent(dir, default, sha).await;
    // The existing "already in main" rule: the working branch starts clean next time (only when the copy stands on it and nothing waits).
    if hood::working_branch(dir).await == code_build::WORK_BRANCH && clean(dir).await {
        code_build::restart_work_branch(c).await;
    }
}

/// Lands the copy's current commit on GitHub's main line. The caller has checked that it is the person's own tap, that GitHub is
/// connected and that nothing blocks a deploy (roles, open decisions, unsaved files).
pub(crate) async fn land(app: &App, id: &str, allow: &[String], join: bool) -> Result<Landed, Stopped> {
    land_with(app, id, allow, &How { way: Some(Way::Main), bring_in: join, task_id: None }).await
}

/// Lands either `repo/` HEAD or an isolated per-task worktree's committed HEAD onto GitHub's main line.
pub(crate) async fn land_with(app: &App, id: &str, allow: &[String], how: &How) -> Result<Landed, Stopped> {
    let c = hood::ctx(app, id)?;
    let work = match how.task_id.as_deref() {
        Some(tid) => {
            let (wt, _) = super::code_worktree::open_worktree(&c, tid)?;
            if !clean(&wt.dir).await {
                return Err(hood::conflict(format!("Task {tid} still has unsaved changes. Commit them first.")).into());
            }
            wt
        }
        None => c.clone(),
    };
    let Some(mut sha) = hood::resolve(&work.dir, "HEAD").await else { return Err(hood::conflict("The working copy has no commits yet. Nothing was sent.").into()) };
    let default = code_heal::default_name(&c.default);
    // GitHub's main line, read-only. `None`: GitHub has none yet, and this send starts it.
    let remote = code_heal::read_main(app, &c, &default).await?;
    let mut brought_in = false;
    if let Some(r) = &remote {
        if !comes_on_top(&c.dir, r, &sha).await {
            if !how.bring_in {
                return Err(moved(&work.dir, r, &sha).await);
            }
            let who = github::commit_identity(app).await;
            sha = bring_in(&work, r, who.as_ref()).await?;
            brought_in = true;
        }
    }
    // The head that goes is the owner's (Vercel refuses a head by someone else): when it is not, one child commit with the same files.
    // This runs before the "already there" check: a head by someone else that GitHub already has still gets its owner commit and is sent.
    let who = github::commit_identity(app).await;
    sha = hood::owner_tip(&work.dir, who.as_ref(), &sha, None).await;
    // GitHub already has this very commit: nothing to send.
    if remote.as_deref() == Some(sha.as_str()) {
        settle_local(&c, &default, &sha).await;
        return Ok(Landed { sha, default, hits: vec![], brought_in, sent: false, verified: true });
    }
    let hits = hits_for(app, id, &c, &sha, allow).await?;
    land_commit(app, &c, &default, sha, hits, brought_in).await
}

/// Re-reads GitHub's main line after push and fails closed if `main` does not point at `expected`.
pub(crate) async fn verify_main_sha(app: &App, c: &hood::Ctx, default: &str, expected: &str) -> Result<bool, Stopped> {
    match code_heal::read_main(app, c, default).await {
        Ok(Some(r)) if r == expected => Ok(true),
        Ok(Some(r)) => {
            eprintln!("code_land: verify mismatch for {}: expected {expected}, saw {r}", c.p.repo);
            let want = expected.get(..7).unwrap_or(expected);
            let got = r.get(..7).unwrap_or(&r);
            Err(hood::conflict(format!("Sent commit {want}, but GitHub's main line shows {got}. Deploy was not marked finished.")).into())
        }
        Ok(None) => Err(hood::conflict("Could not read GitHub's main line after sending, so deploy was not marked finished.").into()),
        Err(e) => Err(e.into()),
    }
}

pub(crate) async fn hits_for(app: &App, id: &str, c: &hood::Ctx, sha: &str, allow: &[String]) -> Result<Vec<hood::KeyHit>, Stopped> {
    // The exact commit that goes is the one looked at (after a join, the joined one).
    Ok(hood::refuse_keys_in_unpushed(app, id, &c.dir, sha, allow).await?)
}

/// What to do when the push said no (or never answered): read GitHub's main line again.
pub(crate) enum Failed {
    /// GitHub's main line IS this commit: the push went through and only the answer was lost.
    Landed,
    Stop(Stopped),
}

pub(crate) async fn after_failed_push(app: &App, c: &hood::Ctx, default: &str, sha: &str) -> Failed {
    match code_heal::read_main(app, c, default).await {
        Ok(Some(r)) if r == sha => Failed::Landed,
        // Someone may have added to the main line while this was being sent: then it is the "moved on" choice, else GitHub said no.
        Ok(Some(r)) if !comes_on_top(&c.dir, &r, sha).await => Failed::Stop(moved(&c.dir, &r, sha).await),
        Ok(_) => Failed::Stop(Stopped { error: crate::coded_with(StatusCode::CONFLICT, "main_refused", &json!({}), REFUSED), question: true }),
        Err(e) => Failed::Stop(e.into()),
    }
}

/// Sends `sha` (already checked for keys: `hits`) to GitHub's main line with a plain push and settles the copy. `sha` must come on top of
/// GitHub's main line (or GitHub has none yet): the caller made sure.
pub(crate) async fn land_commit(app: &App, c: &hood::Ctx, default: &str, sha: String, hits: Vec<hood::KeyHit>, brought_in: bool) -> Result<Landed, Stopped> {
    match github::push_main_commit(app, &c.p.repo, &sha).await {
        Ok(()) => {}
        Err(github::MainPush::Pass(e)) => return Err(e.into()),
        Err(github::MainPush::Git(why)) => {
            eprintln!("code_land: GitHub did not take the send for {}: {why}", c.p.repo);
            if let Failed::Stop(s) = after_failed_push(app, c, default, &sha).await {
                return Err(s);
            }
        }
    }
    let verified = verify_main_sha(app, c, default, &sha).await?;
    settle_local(c, default, &sha).await;
    Ok(Landed { sha, default: default.to_string(), hits, brought_in, sent: true, verified })
}

/// The commit a deploy row landed on the main line, from its own link (`github.com/<repo>/commit/<sha>`).
pub(crate) fn landed_commit(url: &str, repo: &str) -> Option<String> {
    let sha = url.strip_prefix(&format!("https://github.com/{repo}/commit/"))?;
    (sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit())).then(|| sha.to_string())
}

#[cfg(test)]
#[path = "code_land_tests.rs"]
mod tests;
