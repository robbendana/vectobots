//! VectoCode build: how the Builder Bot changes the files of a project. The one write path a Bot has.
//! Contract: docs/vectocode-build-contract.md ("The Builder writes"). Plain words: docs/vectocode-hood.md ("For Bots").
//!
//! - `GET  /vc/projects/{id}/build/where?from=<bot>`  which working copy a write goes to (never a path on the server).
//! - `POST /vc/projects/{id}/build/write`   `{from, path, text, base_sha?, allow_empty?}`  saves one text file in the copy.
//! - `POST /vc/projects/{id}/build/commit`  `{from, message}`  saves what the Builder wrote as one commit.
//! The rules, all checked here and never on the Bot's word:
//! - Only a Bot that holds the Builder role of THAT project (roles are per project). Reviewer, Red Team, Tester,
//!   Designer, a Lead that is not also Builder, a Bot off the team, and the person's own token are refused.
//! - Only on a working-copy branch. The copy is never changed while it is on the main line (`main`, `master`, the repo's
//!   default branch) or on a deploy branch (`vectocode/...`): the first write moves the copy to `vectocode-work` (if
//!   nothing unsaved would travel along) and a commit is refused anywhere else. When `vectocode-work` is already in
//!   main (merged, also by a squash) or only behind it, it is restarted from the current main first.
//! - The path stays inside the copy: no `..`, no `.git`, no link followed, nothing that may hold keys, and no CI settings
//!   (`.github/workflows`, `.github/actions`, other files that run on a push). At most 512 KB of plain text per file and
//!   200 changed files waiting. Text holding a project secret (8 or more characters) or a real token shape is refused (the
//!   strict test, `hood::redact_strict`: ordinary prose and CSS pass), and no answer ever repeats the text.
//! - Empty text never wipes a file that has text unless the Bot says `allow_empty`.
//! - A commit saves ONLY the files the Builder itself wrote with `write` (their path and content hash are kept), and only
//!   while they still match: a file the person changed, or left lying in the copy, is never swept in. Each saved file is
//!   checked again for keys. The commit carries the Bot's name as author. Nothing is pushed, merged or deployed from
//!   here: those stay the person's tap.
//! - Two projects on one repository share one folder: the Builder is refused while another project holds that folder with
//!   a different team. One lock per folder (`hood::copy_lock`) is shared with every other route that changes git.
//! - Every write and commit is logged (activity feed and the project's runs list) with the Bot's name.

use super::{activity, code, code_hood as hood, AppState, Caller, Feature};
use crate::db::Bot;
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde_json::{json, Value};

pub struct F;

type Res<T = Json<Value>> = Result<T, ApiError>;

/// The working copy a Bot's writes go to when the copy is on the main line.
pub const WORK_BRANCH: &str = "vectocode-work";
const MSG_MAX: usize = 500;
pub(crate) const DIRTY_MAX: usize = 200;
const NOT_BUILDER: &str = "Only this project's Builder can change its files.";
const NOT_A_BOT: &str = "Only the project's Builder Bot uses this. You change files yourself in the Files tab.";

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_build"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vc/projects/{id}/build/where", get(where_get_route))
            .route("/vc/projects/{id}/build/write", post(write))
            .route("/vc/projects/{id}/build/commit", post(commit))
            .route("/vc/projects/{id}/build/job", get(job_get_route).post(job_post))
            .route("/vc/projects/{id}/build/send", post(send_work))
            // Another site cannot make the person's browser write a file (the Bot's token carries no cookie and no Origin).
            .layer(axum::middleware::from_fn(super::code_env::same_site_only))
    }
}

// ---------------------------------------------------------------- Who may

fn forbidden(m: &str) -> ApiError {
    ApiError(StatusCode::FORBIDDEN, m.into())
}

/// True when `bot` holds the Builder role in the project.
fn is_builder(app: &App, project_id: &str, bot: &str) -> bool {
    code::team_roles(app, project_id).iter().any(|(r, bots)| r == "builder" && bots.iter().any(|b| b == bot))
}

/// The Bot named in `from`, when it is the Builder of this project and the call is a Bot's.
fn builder_of(app: &App, caller: Caller, project_id: &str, v: &Value) -> Res<Bot> {
    if caller != Caller::Bot {
        return Err(forbidden(NOT_A_BOT));
    }
    code::project(app, project_id)?;
    let bot = super::from_bot(app, v)?;
    if !is_builder(app, project_id, &bot.id) {
        return Err(forbidden(NOT_BUILDER));
    }
    Ok(bot)
}

// ---------------------------------------------------------------- Branch and tree rules

/// The main line or a deploy branch: never written to from here.
pub fn main_line(branch: &str, default: &str) -> bool {
    branch == default || ["main", "master", "trunk", "develop"].contains(&branch) || branch.starts_with("vectocode/") || branch.starts_with("origin/")
}

/// Restarts `vectocode-work` from the current main when everything on it is already in main (merged, also by a squash)
/// or it is only behind. A copy with its own unmerged work is left as it is. Best effort: it never stops a write.
pub(crate) async fn restart_work_if_stale(app: &App, c: &hood::Ctx) {
    // The newest main first, when the copy has a remote (the token stays in github.rs). It must not hold a write up for long.
    if hood::git_text(&c.dir, &["remote"]).await.is_ok_and(|r| !r.is_empty()) {
        let _ = super::github::fetch_default(app, &c.p.repo).await;
    }
    restart_work_branch(c).await;
}

/// The restart part alone, with no fetch (so no pass): for a caller that has just read GitHub itself (code_heal.rs).
pub(crate) async fn restart_work_branch(c: &hood::Ctx) {
    let (Some(base), Some(work)) = (hood::base_ref(c).await, hood::resolve(&c.dir, &format!("refs/heads/{WORK_BRANCH}")).await) else { return };
    let Some(base_sha) = hood::resolve(&c.dir, &base).await else { return };
    let behind = hood::git_text(&c.dir, &["merge-base", "--is-ancestor", &work, &base_sha]).await.is_ok();
    // A squash merge leaves the work's commits out of main's history, but merging them would change nothing.
    let absorbed = !behind && {
        let tree = format!("{base_sha}^{{tree}}");
        match (hood::git_text(&c.dir, &["merge-tree", "--write-tree", &base_sha, &work]).await, hood::git_text(&c.dir, &["rev-parse", &tree]).await) {
            (Ok(merged), Ok(own)) => merged.lines().next() == Some(own.as_str()),
            _ => false,
        }
    };
    if behind || absorbed {
        let _ = hood::git_text(&c.dir, &["checkout", "--quiet", "--no-overwrite-ignore", "-B", WORK_BRANCH, &base_sha]).await;
    }
}

/// The branch a write goes to: the one the copy is on, or the working branch the copy is moved to first.
/// `github_main`: what `code_heal::read_for_first_save` read BEFORE the copy lock was taken (GitHub is never asked from in here).
pub(crate) async fn working_ground(app: &App, c: &hood::Ctx, github_main: Option<&str>) -> Res<String> {
    let cur = hood::working_branch(&c.dir).await;
    if cur == "HEAD" {
        return Err(hood::conflict("The working copy is not on a branch, so there is nowhere to save. Ask the person to pick a working copy."));
    }
    if !main_line(&cur, &c.default) {
        return Ok(cur);
    }
    let dirty = hood::git_text(&c.dir, &["status", "--porcelain", "--untracked-files=normal"]).await.map_err(hood::conflict)?;
    if !dirty.is_empty() {
        return Err(hood::conflict(format!("The copy is on {cur} and has changes that are not saved yet. Ask the person to move them to a working copy first.")));
    }
    let exists = hood::resolve(&c.dir, &format!("refs/heads/{WORK_BRANCH}")).await.is_some();
    if exists {
        restart_work_if_stale(app, c).await;
    } else {
        // A first work branch must not start on our own empty start commit when GitHub has files by now (the lock is held).
        super::code_heal::catch_up_empty_start(c, github_main).await;
    }
    let args: Vec<&str> = if exists { vec!["checkout", "--quiet", "--no-overwrite-ignore", WORK_BRANCH] } else { vec!["checkout", "--quiet", "-b", WORK_BRANCH] };
    hood::git_text(&c.dir, &args).await.map_err(hood::conflict)?;
    if hood::working_branch(&c.dir).await != WORK_BRANCH {
        return Err(hood::conflict("The working copy could not be started. Nothing was changed."));
    }
    Ok(WORK_BRANCH.to_string())
}

/// Two projects on one repository share one folder. The Builder writes there only while no other project holds that
/// folder with a different team (otherwise one team's files would land in the other's working copy).
pub(crate) fn own_copy(app: &App, c: &hood::Ctx) -> Res<()> {
    let team = |id: &str| -> Vec<String> {
        let mut v: Vec<String> = code::team_roles(app, id).into_iter().flat_map(|(_, bots)| bots).collect();
        v.sort();
        v.dedup();
        v
    };
    let mine = team(&c.p.id);
    let clash = code::projects_on_repo(app, &c.p.repo).into_iter().filter(|o| o != &c.p.id).any(|o| {
        let theirs = team(&o);
        !theirs.is_empty() && theirs != mine
    });
    if clash {
        return Err(hood::conflict("Another project uses the same repository folder with a different team, so the Builder does not write here. Give each project its own repository."));
    }
    Ok(())
}

/// The paths git sees as changed (new, changed, removed), as plain strings.
pub(crate) async fn changed_paths(c: &hood::Ctx) -> Res<Vec<String>> {
    let raw = hood::git(&c.dir, &["status", "--porcelain", "-z", "--no-renames", "--untracked-files=all"], 2_000_000, 60).await.map_err(hood::conflict)?;
    Ok(raw.text().split('\0').filter(|e| e.len() > 3).map(|e| e[3..].to_string()).collect())
}

/// Text that holds a project secret (8 or more characters) or a strict token shape is never written. Ordinary prose and
/// CSS pass: the Basic/Bearer wording rule is for logs and answers, not for files.
pub(crate) fn secret_free(app: &App, project_id: &str, text: &str) -> Res<()> {
    let secrets = hood::project_secrets(app, project_id);
    if hood::redact_strict(text, &secrets) != text {
        return Err(bad("That text holds a key, a token or a password. Take it out. Secrets are used by the server and never go into files."));
    }
    Ok(())
}

fn author(bot: &Bot) -> String {
    let name: String = bot.name.chars().filter(|c| !c.is_control() && !"<>\"".contains(*c)).take(60).collect();
    let name = name.trim();
    format!("{} <{}@vectocode.local>", if name.is_empty() { "Builder" } else { name }, bot.id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(40).collect::<String>())
}

// ---------------------------------------------------------------- where

fn task_of(v: &Value) -> Option<&str> {
    v["task_id"].as_str().map(str::trim).filter(|s| !s.is_empty())
}

async fn resolve_target(app: &App, base: &hood::Ctx, task_id: Option<&str>, create: bool) -> Res<hood::Ctx> {
    match task_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(tid) if create => Ok(super::code_worktree::ensure_worktree(app, base, tid).await?.0),
        Some(tid) => Ok(super::code_worktree::open_worktree(base, tid)?.0),
        None => Ok(base.clone()),
    }
}

#[allow(dead_code)]
async fn where_get(State(app): State<AppState>, rd: hood::Reader, UrlPath(id): UrlPath<String>) -> Res {
    where_for(&app, rd, &id, None).await
}

async fn where_get_route(
    State(app): State<AppState>,
    rd: hood::Reader,
    UrlPath(id): UrlPath<String>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Res {
    where_for(&app, rd, &id, q.get("task").or_else(|| q.get("task_id")).map(String::as_str)).await
}

async fn where_for(app: &App, rd: hood::Reader, id: &str, task_id: Option<&str>) -> Res {
    rd.check(app, id)?;
    // The Builder's first question before it writes: a blank project gets its empty working copy now. The owner's own look does not make one.
    let asks_to_write = rd.from.as_deref().is_some_and(|b| is_builder(app, id, b));
    let c = if asks_to_write { hood::ctx_make(app, id).await? } else { hood::ctx(app, id)? };
    let can_create_wt = asks_to_write && !task_id.is_some_and(super::code_worktree::is_studio_task);
    let work = if task_id.is_some_and(|t| !t.trim().is_empty()) { resolve_target(app, &c, task_id, can_create_wt).await? } else { c.clone() };
    let cur = hood::working_branch(&work.dir).await;
    let writes_to = if cur == "HEAD" { Value::Null } else if main_line(&cur, &work.default) { json!(WORK_BRANCH) } else { json!(cur) };
    let can = asks_to_write;
    let mut out = json!({
        "project_id": id, "name": c.p.name, "main": c.default, "copy_is_on": cur, "writes_go_to": writes_to, "can_write": can,
        "shows_in": "Changes and Preview", "limits": { "file_bytes": hood::READ_MAX, "changed_files": DIRTY_MAX },
    });
    // The Builder is told the project's own name, never a path on the server. Files change only through `botctl code write`
    // and are saved with `botctl code save`.
    if can {
        out["folder"] = json!(format!("{} (the project's working copy; use write and save only)", c.p.name));
    }
    Ok(Json(out))
}

// ---------------------------------------------------------------- write

pub(crate) async fn write(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    let bot = builder_of(&app, caller, &id, &v)?;
    let parts = hood::clean_rel(v["path"].as_str().unwrap_or(""))?;
    if parts.is_empty() {
        return Err(bad("Say which file."));
    }
    if hood::protected(&parts) {
        return Err(forbidden(hood::PROTECTED_MSG));
    }
    if hood::ci_config(&parts) {
        return Err(forbidden(hood::CI_MSG));
    }
    // A file this server's own saving would leave behind is not a file to write.
    if parts.last().is_some_and(|l| l.starts_with(".vc-") && l.ends_with(".tmp")) {
        return Err(bad("That file name is not allowed."));
    }
    let text = v["text"].as_str().ok_or_else(|| bad("Send the text of the file."))?;
    if text.len() as u64 > hood::READ_MAX || text.contains('\0') {
        return Err(bad("The text is too long (512 KB at most) or not plain text."));
    }
    secret_free(&app, &id, text)?;
    let base = v["base_sha"].as_str().unwrap_or("");
    let allow_empty = v["allow_empty"] == true;
    let task_id = task_of(&v);
    if task_id.is_some_and(super::code_worktree::is_studio_task) {
        return Err(forbidden("Studio integration worktrees are managed automatically and cannot be edited directly."));
    }
    let c = hood::ctx_make(&app, &id).await?;
    own_copy(&app, &c)?;
    let work = resolve_target(&app, &c, task_id, true).await?;
    // GitHub is read before the lock (only on a project's first save), never under it.
    let github_main = if task_id.is_none() { super::code_heal::read_for_first_save(&app, &c).await } else { None };
    let _one = hood::copy_lock(&work.dir).await;
    let branch = working_ground(&app, &work, github_main.as_deref()).await?;
    let file = hood::walk(&work.dir, &parts, hood::Last::Maybe)?;
    match std::fs::symlink_metadata(&file) {
        Ok(m) if m.is_file() => {
            if m.len() > hood::READ_MAX {
                return Err(hood::conflict("This file is bigger than 512 KB, so it is not changed here."));
            }
            let cur = std::fs::read(&file).map_err(|_| hood::conflict("That file could not be read."))?;
            if !base.is_empty() && hood::sha_of(&cur) != base {
                return Err(hood::conflict("This file changed since you read it. Read it again."));
            }
            // A file with unsaved changes that are not the Builder's own last write is the person's work: never overwritten blind.
            let rel = parts.join("/");
            let cur_sha = hood::sha_of(&cur);
            if base != cur_sha && changed_paths(&work).await?.iter().any(|p| *p == rel) && !hood::written_of(&app, &id, &branch).iter().any(|(p, s)| *p == rel && *s == cur_sha) {
                return Err(hood::conflict("This file has changes that are not saved yet and that you did not write. Tell the person and wait; do not overwrite it."));
            }
            // An empty text over a file that has text in it is most often a pipe that gave nothing, not a wish.
            if text.is_empty() && !cur.is_empty() && !allow_empty {
                return Err(hood::conflict("That would empty a file that has text in it, so nothing was changed. If you mean to empty it, say so with --empty."));
            }
        }
        Ok(_) => return Err(bad("That is not a file.")),
        Err(_) => {
            if changed_paths(&work).await?.len() >= DIRTY_MAX {
                return Err(hood::conflict("200 files are already waiting to be saved. Run `botctl code save` first."));
            }
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).map_err(|_| hood::conflict("The folder could not be made."))?;
            }
        }
    }
    // Written beside the file and moved over it, so nobody sees half a file.
    let tmp = file.with_file_name(format!(".vc-{}.tmp", hood::hex(4)));
    let old_mode = std::fs::metadata(&file).ok().map(|m| m.permissions());
    std::fs::write(&tmp, text.as_bytes()).map_err(|_| hood::conflict("That file could not be saved."))?;
    if let Some(mode) = old_mode {
        let _ = std::fs::set_permissions(&tmp, mode);
    }
    if std::fs::rename(&tmp, &file).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err(hood::conflict("That file could not be saved."));
    }
    let path = parts.join("/");
    let sha = hood::sha_of(text.as_bytes());
    // Remembered, so the next save takes this file (and only the files written this way).
    hood::note_written(&app, &id, &branch, &path, &sha, &bot.id)?;
    let what = format!("wrote {}", hood::clip(&path, 120));
    hood::record_change(&app, &id, &bot.id, "write", &what, &branch, "");
    activity::log(&app, Some(&bot.id), "control", &format!("Code: {} {} in {} (working copy {branch}).", bot.name, what, c.p.name), None, None);
    Ok(Json(json!({ "ok": true, "path": path, "branch": branch, "size": text.len(), "sha": sha, "shows_in": "Changes and Preview" })))
}

// ---------------------------------------------------------------- commit

pub(crate) async fn commit(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    let bot = builder_of(&app, caller, &id, &v)?;
    let msg = v["message"].as_str().unwrap_or("").trim().to_string();
    if msg.is_empty() || msg.chars().count() > MSG_MAX || msg.contains('\0') {
        return Err(bad("Say what you changed, in 1 to 500 characters."));
    }
    secret_free(&app, &id, &msg)?;
    let task_id = task_of(&v);
    if task_id.is_some_and(super::code_worktree::is_studio_task) {
        return Err(forbidden("Studio integration worktrees are managed automatically and cannot be edited directly."));
    }
    let c = hood::ctx_make(&app, &id).await?;
    own_copy(&app, &c)?;
    let work = resolve_target(&app, &c, task_id, false).await?;
    // Read before the copy lock is taken (it may ask GitHub once, and it reads the store).
    let owner = super::github::commit_identity(&app).await;
    let _one = hood::copy_lock(&work.dir).await;
    let branch = hood::working_branch(&work.dir).await;
    if branch == "HEAD" || main_line(&branch, &work.default) {
        return Err(hood::conflict(format!("Nothing is saved on {branch}. Write a file first: that starts the working copy.")));
    }
    // Only the files this Builder wrote and that still hold what it wrote: never a link, never a key file, never CI settings,
    // never a file the person changed or left in the copy.
    let mut add: Vec<String> = Vec::new();
    let mut left_out = 0usize;
    for (p, sha) in hood::written_of(&app, &id, &branch) {
        let Ok(parts) = hood::clean_rel(&p) else { left_out += 1; continue };
        if parts.is_empty() || hood::protected_bot(&parts) || p.contains(".vc-") {
            left_out += 1;
            continue;
        }
        let Ok(full) = hood::walk(&work.dir, &parts, hood::Last::File) else { left_out += 1; continue };
        let Ok(bytes) = std::fs::read(&full) else { left_out += 1; continue };
        if hood::sha_of(&bytes) != sha {
            left_out += 1;
            continue;
        }
        // Looked at again, file by file, just before it goes in.
        if secret_free(&app, &id, &String::from_utf8_lossy(&bytes)).is_err() {
            return Err(hood::conflict(format!("{p} holds a key, a token or a password, so nothing was saved. Take it out and write the file again.")));
        }
        add.push(p);
    }
    if add.is_empty() {
        let more = if left_out > 0 { format!(" {left_out} file{} changed after you wrote {}, so {} left out. Write {} again.", if left_out == 1 { "" } else { "s" }, if left_out == 1 { "it" } else { "them" }, if left_out == 1 { "it was" } else { "they were" }, if left_out == 1 { "it" } else { "them" }) } else { String::new() };
        return Err(hood::conflict(format!("There is nothing new to save.{more}")));
    }
    let mut args: Vec<&str> = vec!["--literal-pathspecs", "add", "--"];
    args.extend(add.iter().map(String::as_str));
    hood::git_text(&work.dir, &args).await.map_err(hood::conflict)?;
    let mut diff: Vec<&str> = vec!["--literal-pathspecs", "diff", "--cached", "--name-only", "-z", "--"];
    diff.extend(add.iter().map(String::as_str));
    let staged = hood::git_text(&work.dir, &diff).await.map_err(hood::conflict)?;
    let files = staged.split('\0').filter(|s| !s.is_empty()).count();
    if files == 0 {
        hood::forget_written(&app, &id, &branch, &add);
        return Err(hood::conflict("There is nothing new to save: those files already match the last save."));
    }
    let who = author(&bot);
    let first = format!("{}: {}", bot.name.chars().take(40).collect::<String>(), msg);
    // `--only` with the paths: anything the person had staged by hand stays out of this commit.
    // Signed in with GitHub: the owner is author and committer (the Bot's name stays at the start of the message). Otherwise the Bot is the author.
    let mut cm: Vec<&str> = vec!["--literal-pathspecs", "commit", "--quiet", "--no-verify", "--only"];
    if owner.is_none() {
        cm.extend(["--author", &who]);
    }
    cm.extend(["-m", &first, "--"]);
    cm.extend(add.iter().map(String::as_str));
    hood::git_text_as(&work.dir, &cm, owner.as_ref()).await.map_err(|e| hood::conflict(format!("Nothing was saved. Git said: {e}")))?;
    hood::forget_written(&app, &id, &branch, &add);
    let head = hood::git_text(&work.dir, &["rev-parse", "HEAD"]).await.unwrap_or_default();
    let short = head.get(..7).unwrap_or("").to_string();
    let what = format!("saved {} file{}: {}", files, if files == 1 { "" } else { "s" }, hood::clip(&msg, 120));
    hood::record_change(&app, &id, &bot.id, "commit", &what, &branch, &head);
    activity::log(&app, Some(&bot.id), "control", &format!("Code: {} {} in {} (working copy {branch}, commit {short}).", bot.name, what, c.p.name), None, None);
    let names: Vec<String> = add.clone();
    let job = code::job_note_save(&app, &id, &short, &names, &bot.id);
    let receipt = receipt_of(&work.dir, &head).await;
    Ok(Json(json!({ "ok": true, "branch": branch, "sha": head, "short": short, "files": files, "left_out": left_out, "shows_in": "Changes and Preview", "job": job, "receipt": receipt })))
}

/// What a save really did, read from the copy: the Preview shows the working files of the copy (so it shows this version only when
/// nothing else is changed there), and whether the version is on GitHub (only then can a hosted Preview exist).
async fn receipt_of(dir: &std::path::Path, head: &str) -> Value {
    // A git failure is "not known", never "clean".
    let unsaved: Option<usize> = hood::git_text(dir, &["status", "--porcelain", "--untracked-files=all"]).await.ok().map(|t| t.lines().filter(|l| !l.trim().is_empty()).count());
    let on_github = hood::git_text(dir, &["branch", "-r", "--contains", head]).await.map(|t| !t.trim().is_empty()).unwrap_or(false)
        || hood::git_text(dir, &["for-each-ref", "--contains", head, hood::SENT_REFS]).await.map(|t| !t.trim().is_empty()).unwrap_or(false);
    json!({
        "preview_shows": head.get(..7).unwrap_or(""), "preview_matches_save": unsaved == Some(0), "unsaved_files": unsaved,
        "on_github": on_github, "on_github_note": "last known: the server records it when it sent this version",
        "hosted_preview": if on_github { "unknown: ask `botctl code deploys`" } else { "none yet: this version is not on GitHub. Pushing it is the owner's tap (botctl code propose)." },
    })
}

// ---------------------------------------------------------------- send the work branch

/// The Builder sends its saved work to GitHub on the work branch ONLY (never main, never another branch), so that the host the
/// project is connected to (Vercel) builds a Preview by itself. What goes is the exact saved commit; it is first checked for the
/// project's keys (no "send anyway" here). Changing main, merging and deploying stay the owner's tap.
async fn send_work(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    let bot = builder_of(&app, caller, &id, &v)?;
    let repo = hood::repo_of_project(&app, &id)?;
    let c = hood::ctx_make(&app, &id).await?;
    own_copy(&app, &c)?;
    let (work, target_branch) = match task_of(&v) {
        Some(tid) if super::code_worktree::is_studio_task(tid) => return Err(forbidden("Studio integration worktrees are managed automatically and cannot be pushed directly.")),
        Some(tid) => super::code_worktree::open_worktree(&c, tid)?,
        None => (c.clone(), WORK_BRANCH.to_string()),
    };
    let sha = {
        let _one = hood::copy_lock(&work.dir).await;
        if hood::working_branch(&work.dir).await != target_branch {
            return Err(hood::conflict("Nothing is saved on the work branch yet. Write and save first."));
        }
        hood::resolve(&work.dir, &format!("refs/heads/{target_branch}")).await.ok_or_else(|| hood::conflict("Nothing is saved on the work branch yet."))?
    };
    // The commits about to go must not hold any of the project's key values (nothing is sent, and the Builder is told which key by label).
    for vc in code::projects_on_repo(&app, &repo) {
        hood::refuse_keys_in_unpushed(&app, &vc, &c.dir, &sha, &[]).await?;
    }
    hood::send_work_commit(&app, &repo, &target_branch, &sha).await?;
    hood::record_sent(&c.dir, &target_branch, &sha).await;
    let short = sha.get(..7).unwrap_or("").to_string();
    activity::log(&app, Some(&bot.id), "control", &format!("Code: {} sent the work branch of {} to GitHub (commit {short}).", bot.name, c.p.name), None, None);
    Ok(Json(json!({ "ok": true, "branch": target_branch, "short": short, "next": "The host builds a Preview by itself. Read `botctl code job` in a minute: it shows whether the host built it and whether the page answers." })))
}

/// How far the exact saved version got: sent to GitHub, built by the host (Vercel), and whether the page answers. Read from GitHub's
/// deployment records for that commit and one plain request to the Preview address; nothing here changes anything.
/// The host's own preview address and nothing else: https, a name ending in .vercel.app, no port, no login part. Parsed, not cut by hand.
fn host_url(u: &str) -> Option<String> {
    let url = reqwest::Url::parse(u).ok()?;
    let ok = url.scheme() == "https" && url.port().is_none() && url.username().is_empty() && url.password().is_none() && url.host_str().is_some_and(|h| h.ends_with(".vercel.app") && h.len() > ".vercel.app".len());
    ok.then(|| url.to_string())
}

static STAGES: std::sync::Mutex<Vec<(String, i64, Value)>> = std::sync::Mutex::new(Vec::new());

/// The same answer for one version for a minute: a Bot that asks often does not use up the owner's GitHub allowance.
async fn stages_of(app: &App, id: &str, sha: &str) -> Value {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let key = format!("{}/{id}/{sha}", app.cfg.data_dir.display());
    if let Some(v) = STAGES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, at, _)| k == &key && now - at < 60).map(|(_, _, v)| v.clone()) {
        return v;
    }
    let v = stages_fresh(app, id, sha).await;
    let mut g = STAGES.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(k, at, _)| k != &key && now - at < 60);
    g.push((key, now, v.clone()));
    v
}

async fn stages_fresh(app: &App, id: &str, sha: &str) -> Value {
    if !(sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit())) {
        return json!({ "host": "unknown (no saved version)", "page": "not checked" });
    }
    let Ok(repo) = hood::repo_of_project(app, id) else { return json!({ "on_github": false, "host": "no repo", "page": "unknown" }) };
    let deps = hood::gh(app, "GET", &format!("/repos/{repo}/deployments?sha={sha}&per_page=5"), None).await;
    let Some(dep) = deps.ok().and_then(|d| d.as_array().and_then(|a| a.first().cloned())) else {
        return json!({ "host": "no build seen yet for this version", "page": "not checked" });
    };
    let did = dep["id"].as_i64().unwrap_or(0);
    let sts = hood::gh(app, "GET", &format!("/repos/{repo}/deployments/{did}/statuses?per_page=5"), None).await.unwrap_or(Value::Null);
    let last = sts.as_array().and_then(|a| a.first().cloned()).unwrap_or(Value::Null);
    let state = last["state"].as_str().unwrap_or("unknown");
    // The address comes from GitHub's record (a workflow can write one): it is used and shown only when it is the host's own.
    let url = last["environment_url"].as_str().or(last["target_url"].as_str()).and_then(host_url).unwrap_or_default();
    let host = match state {
        "success" => "built",
        "failure" | "error" => "build failed",
        "pending" | "queued" | "in_progress" => "building",
        _ => "unknown",
    };
    // One plain request, https on the host's own domain only; a Preview behind the host's login answers 401 and is said so.
    let page = if host == "built" && !url.is_empty() {
        match page_status(&url).await {
            Some(s) if (200..300).contains(&s) => format!("answers ({s})"),
            Some(s @ (401 | 403)) => format!("answers {s}: the Preview is behind the host's login, so it could not be opened by the server"),
            Some(s) => format!("does not answer well ({s})"),
            None => "did not answer".to_string(),
        }
    } else {
        "not checked".to_string()
    };
    json!({ "host": host, "preview_url": url, "page": page })
}

async fn page_status(url: &str) -> Option<u16> {
    #[cfg(test)]
    {
        if let Some(s) = url.strip_prefix("https://fake-").and_then(|r| r.split('.').next()).and_then(|n| n.parse::<u16>().ok()) {
            return Some(s);
        }
    }
    let cl = reqwest::Client::builder().timeout(std::time::Duration::from_secs(8)).redirect(reqwest::redirect::Policy::none()).build().ok()?;
    cl.get(url).send().await.ok().map(|r| r.status().as_u16())
}

/// The job and the state of the copy, for the Lead (and the Builder and the owner).
#[allow(dead_code)]
async fn job_get(State(app): State<AppState>, rd: hood::Reader, UrlPath(id): UrlPath<String>) -> Res {
    job_for(&app, rd, &id, None).await
}

async fn job_get_route(
    State(app): State<AppState>,
    rd: hood::Reader,
    UrlPath(id): UrlPath<String>,
    axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Res {
    job_for(&app, rd, &id, q.get("task").or_else(|| q.get("task_id")).map(String::as_str)).await
}

async fn job_for(app: &App, rd: hood::Reader, id: &str, task_id: Option<&str>) -> Res {
    rd.check(app, id)?;
    let c = hood::ctx(app, id)?;
    let work = resolve_target(app, &c, task_id, false).await?;
    let head = hood::git_text(&work.dir, &["rev-parse", "HEAD"]).await.unwrap_or_default();
    let branch = hood::working_branch(&work.dir).await;
    let mut receipt = receipt_of(&work.dir, &head).await;
    receipt["stages"] = stages_of(app, id, head.trim()).await;
    Ok(Json(json!({ "job": code::job_open_of(app, id), "branch": branch, "head": head.get(..7).unwrap_or(""), "receipt": receipt })))
}

/// The Lead opens (says what was asked) or closes the job.
async fn job_post(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    if caller != Caller::Bot {
        return Err(forbidden(NOT_A_BOT));
    }
    code::project(&app, &id)?;
    let bot = super::from_bot(&app, &v)?;
    let lead = code::team_roles(&app, &id).iter().any(|(r, bots)| r == "lead" && bots.iter().any(|b| b == &bot.id));
    if !lead && !is_builder(&app, &id, &bot.id) {
        return Err(forbidden("Only this project's Lead or Builder keeps its job record."));
    }
    match v["action"].as_str().unwrap_or("") {
        "open" => {
            let ask = v["ask"].as_str().unwrap_or("").trim();
            if ask.is_empty() {
                return Err(bad("Say what was asked, in one or two lines."));
            }
            secret_free(&app, &id, ask)?;
            Ok(Json(json!({ "ok": true, "job": code::job_open(&app, &id, ask, &bot.id) })))
        }
        "close" if lead => Ok(Json(json!({ "ok": code::job_close(&app, &id) }))),
        "close" => Err(forbidden("Only the Lead closes a job.")),
        _ => Err(bad("Use open or close.")),
    }
}

#[cfg(test)]
#[path = "code_build_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "code_fixes_tests.rs"]
mod fixes;
