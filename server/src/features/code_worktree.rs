//! Per-task git worktrees for VectoCode (`R3.1`).
//!
//! Keeps parallel Builder work inside `data/code/<copy>/worktrees/<task-id>` on branch
//! `worktree/<task-id>`, branched from clean main, with independent per-worktree `copy_lock`s so
//! concurrent tasks never pollute `repo/` or trigger dirty-working-tree deploy refusals.

use super::{activity, code, code_build, code_hood as hood, AppState, Caller, Feature};
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::{delete, get};
use axum::{Extension, Json, Router};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub struct F;
type Res<T = Json<Value>> = Result<T, ApiError>;

const WORKTREE_PREFIX: &str = "worktree/";

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_worktree"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vc/projects/{id}/worktrees", get(list_api).post(create_api))
            .route("/vc/projects/{id}/worktrees/{task_id}", delete(delete_api))
            .layer(axum::middleware::from_fn(super::code_env::same_site_only))
    }
}

/// Checks whether `id` is a safe single-segment task identifier.
pub(crate) fn valid_task_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && !id.starts_with('-')
        && !id.contains("..")
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(crate) fn task_branch(task_id: &str) -> String {
    format!("{WORKTREE_PREFIX}{task_id}")
}

/// Parent `worktrees/` folder alongside `repo/` inside `data/code/<copy>/`.
pub(crate) fn worktrees_root(base_repo: &Path) -> PathBuf {
    base_repo.parent().unwrap_or(base_repo).join("worktrees")
}

pub(crate) fn worktree_dir(base_repo: &Path, task_id: &str) -> PathBuf {
    worktrees_root(base_repo).join(task_id)
}

pub(crate) fn is_studio_task(task_id: &str) -> bool {
    task_id.trim().to_ascii_lowercase().starts_with("studio-")
}

pub(crate) fn validate_task_id(task_id: &str) -> Result<String, ApiError> {
    let tid = task_id.trim();
    if !valid_task_id(tid) {
        return Err(bad("Use a plain task id (letters, digits, dashes, underscores, up to 48 characters)."));
    }
    Ok(tid.to_string())
}

pub(crate) fn validate_user_task_id(task_id: &str) -> Result<String, ApiError> {
    let tid = validate_task_id(task_id)?;
    if is_studio_task(&tid) {
        return Err(bad("Task ids starting with studio- are reserved for Autonomous Studio."));
    }
    Ok(tid)
}

fn ensure_worktrees_dir(base_dir: &Path) -> Result<PathBuf, ApiError> {
    let root = worktrees_root(base_dir);
    std::fs::create_dir_all(&root).map_err(|_| hood::conflict("The worktrees folder could not be created."))?;
    crate::worker::share_with_worker(&root, true);
    Ok(root)
}

fn share_tree_rw(dir: &Path) {
    crate::worker::share_with_worker(dir, true);
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if p.is_dir() {
                share_tree_rw(&p);
            } else if p.is_file() {
                crate::worker::share_with_worker(&p, false);
            }
        }
    }
}

/// Resolves an existing task worktree without creating it.
pub(crate) fn open_worktree(base: &hood::Ctx, task_id: &str) -> Result<(hood::Ctx, String), ApiError> {
    let tid = validate_task_id(task_id)?;
    let wt_dir = worktree_dir(&base.dir, &tid);
    if !wt_dir.join(".git").exists() {
        return Err(hood::conflict(format!("Worktree for task {tid} does not exist yet.")));
    }
    hood::plain_config(&wt_dir)?;
    Ok((hood::Ctx { p: base.p.clone(), dir: wt_dir, default: base.default.clone() }, task_branch(&tid)))
}

async fn clean_base_sha(base: &hood::Ctx) -> Result<String, ApiError> {
    if let Some(base_ref) = hood::base_ref(base).await
        && let Some(sha) = hood::resolve(&base.dir, &base_ref).await
    {
        return Ok(sha);
    }
    hood::resolve(&base.dir, "HEAD")
        .await
        .ok_or_else(|| hood::conflict("The working copy has no commits yet."))
}

/// Creates or reopens an isolated git worktree under `worktrees/<task_id>` branched from clean main.
/// Locks only `base.dir` during worktree metadata setup; subsequent task IO uses `copy_lock(&wt_dir)`.
pub(crate) async fn ensure_worktree(_app: &App, base: &hood::Ctx, task_id: &str) -> Result<(hood::Ctx, String), ApiError> {
    let tid = validate_task_id(task_id)?;
    let branch = task_branch(&tid);
    let wt_dir = worktree_dir(&base.dir, &tid);
    let _one = hood::copy_lock(&base.dir).await;
    if wt_dir.join(".git").exists() && hood::working_branch(&wt_dir).await == branch {
        hood::plain_config(&wt_dir)?;
        return Ok((hood::Ctx { p: base.p.clone(), dir: wt_dir, default: base.default.clone() }, branch));
    }
    if wt_dir.exists() {
        return Err(hood::conflict("That task folder exists already without a valid worktree."));
    }
    let root = ensure_worktrees_dir(&base.dir)?;
    let _ = hood::git_text(&base.dir, &["worktree", "prune"]).await;
    let base_sha = clean_base_sha(base).await?;
    let wt_str = wt_dir.to_string_lossy().to_string();
    let has_branch = hood::resolve(&base.dir, &format!("refs/heads/{branch}")).await.is_some();
    let res = if has_branch {
        hood::git_text(&base.dir, &["worktree", "add", "--quiet", &wt_str, &branch]).await
    } else {
        hood::git_text(&base.dir, &["worktree", "add", "--quiet", "-b", &branch, &wt_str, &base_sha]).await
    };
    if let Err(e) = res {
        let _ = std::fs::remove_dir_all(&wt_dir);
        let _ = hood::git_text(&base.dir, &["worktree", "prune"]).await;
        return Err(hood::conflict(format!("Could not prepare task workspace: {e}")));
    }
    let _ = root;
    share_tree_rw(&wt_dir);
    hood::plain_config(&wt_dir)?;
    Ok((hood::Ctx { p: base.p.clone(), dir: wt_dir, default: base.default.clone() }, branch))
}

/// Safely removes a single task worktree under `worktrees/<task_id>`.
pub(crate) async fn remove_worktree(base_dir: &Path, task_id: &str, force: bool, delete_branch: bool) -> Result<(), ApiError> {
    let tid = validate_task_id(task_id)?;
    let wt_dir = worktree_dir(base_dir, &tid);
    let _one = hood::copy_lock(base_dir).await;
    if !wt_dir.exists() {
        let _ = hood::git_text(base_dir, &["worktree", "prune"]).await;
        return Ok(());
    }
    let dirty = hood::git_text(&wt_dir, &["status", "--porcelain", "--untracked-files=normal"]).await.unwrap_or_default();
    if !force && !dirty.trim().is_empty() {
        return Err(hood::conflict("This task workspace has unsaved changes. Commit or discard them before cleanup."));
    }
    let wt_str = wt_dir.to_string_lossy().to_string();
    let args: Vec<&str> = if force { vec!["worktree", "remove", "--force", &wt_str] } else { vec!["worktree", "remove", &wt_str] };
    if let Err(e) = hood::git_text(base_dir, &args).await {
        if !force {
            return Err(hood::conflict(format!("Could not remove task workspace: {e}")));
        }
        let _ = std::fs::remove_dir_all(&wt_dir);
    }
    let _ = hood::git_text(base_dir, &["worktree", "prune"]).await;
    if delete_branch {
        let branch = task_branch(&tid);
        if !code_build::main_line(&branch, "main") {
            let _ = hood::git_text(base_dir, &["branch", "-D", &branch]).await;
        }
    }
    Ok(())
}

/// Lists active per-task worktrees for a project repository.
pub(crate) async fn list_for(base: &hood::Ctx) -> Result<Vec<Value>, ApiError> {
    let root = worktrees_root(&base.dir);
    let Ok(rd) = std::fs::read_dir(&root) else { return Ok(vec![]) };
    let mut entries = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if !valid_task_id(&name) || hood::plain_config(&p).is_err() {
            continue;
        }
        let branch = hood::working_branch(&p).await;
        let head = hood::resolve(&p, "HEAD").await.unwrap_or_default();
        let dirty = hood::git_text(&p, &["status", "--porcelain", "--untracked-files=normal"]).await.map(|s| !s.trim().is_empty()).unwrap_or(true);
        entries.push(json!({ "task_id": name, "branch": branch, "head": head, "short": head.get(..7).unwrap_or(""), "clean": !dirty }));
    }
    entries.sort_by(|a, b| a["task_id"].as_str().cmp(&b["task_id"].as_str()));
    Ok(entries)
}

fn may_manage(app: &App, caller: Caller, id: &str, bot_id: Option<&str>) -> Result<(), ApiError> {
    if caller == Caller::User {
        return Ok(());
    }
    let Some(bot) = bot_id.and_then(|b| app.db.bot(b)) else {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only you or a Lead/Builder Bot on this team can manage task workspaces.".into()));
    };
    let ok = code::team_roles(app, id).iter().any(|(r, bots)| ["lead", "builder"].contains(&r.as_str()) && bots.iter().any(|x| x == &bot.id));
    if ok { Ok(()) } else { Err(ApiError(StatusCode::FORBIDDEN, "Only the project Lead or Builder can manage task workspaces.".into())) }
}

async fn list_api(State(app): State<AppState>, rd: hood::Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    let Ok(c) = hood::ctx(&app, &id) else { return Ok(Json(json!({ "worktrees": [] }))) };
    Ok(Json(json!({ "worktrees": list_for(&c).await? })))
}

async fn create_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    may_manage(&app, caller, &id, v["from"].as_str())?;
    let tid = validate_user_task_id(v["task_id"].as_str().unwrap_or(""))?;
    let c = hood::ctx_make(&app, &id).await?;
    let (wt, branch) = ensure_worktree(&app, &c, &tid).await?;
    let head = hood::resolve(&wt.dir, "HEAD").await.unwrap_or_default();
    activity::log(&app, v["from"].as_str(), "control", &format!("Code: prepared isolated workspace for task {tid} in {}.", c.p.name), None, None);
    Ok(Json(json!({ "ok": true, "task_id": tid, "branch": branch, "head": head, "short": head.get(..7).unwrap_or("") })))
}

async fn delete_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, tid)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    may_manage(&app, caller, &id, v["from"].as_str())?;
    let tid = validate_user_task_id(&tid)?;
    let c = hood::ctx(&app, &id)?;
    let force = v["force"] == true;
    let drop_branch = v["delete_branch"] == true;
    remove_worktree(&c.dir, &tid, force, drop_branch).await?;
    Ok(Json(json!({ "ok": true, "task_id": tid })))
}

#[cfg(test)]
#[path = "code_worktree_tests.rs"]
mod tests;
