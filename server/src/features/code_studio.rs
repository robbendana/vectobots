//! VectoCode Studio: parallel Lead -> Builder isolated worktree orchestration (`R9.1`).
//!
//! Creates non-overlapping per-task worktrees in parallel, verifies free checks + declared scope,
//! and cleanly merges task commits onto an isolated `worktree/studio-*` integration branch without
//! touching `repo/`.

use super::{activity, code, code_brief::checks, code_build, code_hood as hood, code_studio_qa as qa, code_worktree, github, AppState, Caller, Feature};
use crate::runner::App;
use crate::sqlite_pool::{PoolRegistry, WalPool, DEFAULT_READERS};
use crate::{bad, not_found, ApiError};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex};
use tokio::task::JoinSet;

pub struct F;
type Res<T = Json<Value>> = Result<T, ApiError>;

const FILE: &str = "vectocode-studio.sqlite";
const RUN_COLS: &str = "id, project_id, title, goal, integration_task_id, integration_branch, base_sha, integration_sha, status, tasks_json, checks_json, visual_json, security_json, decision_id, deploy_history_id, deploy_sha, deploy_verified, rollback_history_id, rollback_sha, rollback_verified, created_by, created, updated";
const MIN_TASKS: usize = 2;
const MAX_TASKS: usize = 8;

static STORE: LazyLock<PoolRegistry> = LazyLock::new(PoolRegistry::new);
static RUN_LOCKS: Mutex<Option<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = Mutex::new(None);

pub(super) async fn run_lock(app: &App, project_id: &str, run_id: &str) -> tokio::sync::OwnedMutexGuard<()> {
    let key = format!("{}|{project_id}|{run_id}", app.cfg.data_dir.display());
    let m = {
        let mut g = RUN_LOCKS.lock().unwrap_or_else(|e| e.into_inner());
        g.get_or_insert_with(HashMap::new).entry(key).or_default().clone()
    };
    m.lock_owned().await
}

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_studio"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vc/projects/{id}/studio/runs", get(list_api).post(create_api))
            .route("/vc/projects/{id}/studio/runs/{run_id}", get(get_api))
            .route("/vc/projects/{id}/studio/runs/{run_id}/integrate", post(integrate_api))
            .route("/vc/projects/{id}/studio/runs/{run_id}/qa", post(qa::qa_api))
            .route("/vc/projects/{id}/studio/runs/{run_id}/review", post(qa::review_api))
            .route("/vc/projects/{id}/studio/runs/{run_id}/shots/{name}", get(qa::shot_api))
            .route("/vc/projects/{id}/studio/runs/{run_id}/deploy", post(qa::deploy_api))
            .route("/vc/projects/{id}/studio/runs/{run_id}/rollback", post(qa::rollback_api))
            .layer(axum::middleware::from_fn(super::code_env::same_site_only))
    }
}

fn init_db(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS vc_studio_runs (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, title TEXT NOT NULL, goal TEXT NOT NULL,
           integration_task_id TEXT NOT NULL, integration_branch TEXT NOT NULL, base_sha TEXT NOT NULL,
           integration_sha TEXT NOT NULL DEFAULT '', status TEXT NOT NULL, tasks_json TEXT NOT NULL DEFAULT '[]',
           checks_json TEXT NOT NULL DEFAULT '{}', visual_json TEXT NOT NULL DEFAULT '{}',
           security_json TEXT NOT NULL DEFAULT '{}', decision_id TEXT NOT NULL DEFAULT '',
           deploy_history_id TEXT NOT NULL DEFAULT '', deploy_sha TEXT NOT NULL DEFAULT '', deploy_verified INTEGER NOT NULL DEFAULT 0,
           rollback_history_id TEXT NOT NULL DEFAULT '', rollback_sha TEXT NOT NULL DEFAULT '', rollback_verified INTEGER NOT NULL DEFAULT 0,
           created_by TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, updated INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_vc_studio_runs_proj ON vc_studio_runs(project_id, updated DESC);",
    )
}

fn pool(app: &App) -> Result<Arc<WalPool>, ApiError> {
    STORE.get_or_open(&app.cfg.data_dir.join(FILE), DEFAULT_READERS, true, init_db).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not open VectoCode Studio storage.".into()))
}
pub(super) fn db<T>(app: &App, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, ApiError> {
    pool(app)?.write(f).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not save Studio run.".into()))
}
pub(super) fn db_read<T>(app: &App, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, ApiError> {
    pool(app)?.read(f).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not read Studio run.".into()))
}

fn run_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let pj = |s: String, fallback: Value| serde_json::from_str::<Value>(&s).unwrap_or(fallback);
    Ok(json!({
        "id": r.get::<_, String>(0)?, "project_id": r.get::<_, String>(1)?, "title": r.get::<_, String>(2)?, "goal": r.get::<_, String>(3)?,
        "integration_task_id": r.get::<_, String>(4)?, "integration_branch": r.get::<_, String>(5)?, "base_sha": r.get::<_, String>(6)?,
        "integration_sha": r.get::<_, String>(7)?, "status": r.get::<_, String>(8)?,
        "tasks": pj(r.get(9)?, json!([])), "checks": pj(r.get(10)?, json!({})), "visual": pj(r.get(11)?, json!({})), "security": pj(r.get(12)?, json!({})),
        "decision_id": r.get::<_, String>(13)?, "deploy_history_id": r.get::<_, String>(14)?, "deploy_sha": r.get::<_, String>(15)?,
        "deploy_verified": r.get::<_, i64>(16)? != 0, "rollback_history_id": r.get::<_, String>(17)?, "rollback_sha": r.get::<_, String>(18)?,
        "rollback_verified": r.get::<_, i64>(19)? != 0, "created_by": r.get::<_, String>(20)?, "created": r.get::<_, i64>(21)?, "updated": r.get::<_, i64>(22)?,
    }))
}

pub(crate) fn load_run(app: &App, project_id: &str, run_id: &str) -> Result<Value, ApiError> {
    let rid = code_worktree::validate_task_id(run_id)?;
    let row = db_read(app, |c| c.query_row(&format!("SELECT {RUN_COLS} FROM vc_studio_runs WHERE project_id = ? AND id = ?"), params![project_id, rid], run_json).optional())?;
    row.ok_or_else(|| not_found("Studio run was not found."))
}

pub(crate) fn is_studio_task_id(app: &App, project_id: &str, task_id: &str) -> bool {
    if code_worktree::is_studio_task(task_id) {
        return true;
    }
    db_read(app, |c| {
        let mut st = c.prepare("SELECT integration_task_id, tasks_json FROM vc_studio_runs WHERE project_id = ?")?;
        let hit = st.query_map([project_id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?.flatten().any(|(it, tj)| {
            it == task_id || serde_json::from_str::<Vec<Value>>(&tj).ok().is_some_and(|arr| arr.iter().any(|x| x["task_id"] == task_id))
        });
        Ok(hit)
    }).unwrap_or(false)
}

pub(crate) fn delete_for_project(app: &App, project_id: &str) {
    let _ = db(app, |c| c.execute("DELETE FROM vc_studio_runs WHERE project_id = ?", [project_id]));
}

pub(super) fn may_work(app: &App, caller: Caller, id: &str, v: &Value) -> Result<(String, Option<String>), ApiError> {
    if caller == Caller::User {
        return Ok(("owner".into(), None));
    }
    let bot = super::from_bot(app, v).map_err(|e| if e.0 == StatusCode::BAD_REQUEST { ApiError(StatusCode::FORBIDDEN, "Only you or a project Lead or Builder Bot can run Studio builds.".into()) } else { e })?;
    let ok = code::team_roles(app, id).iter().any(|(r, bots)| ["lead", "builder"].contains(&r.as_str()) && bots.iter().any(|b| b == &bot.id));
    if ok { Ok((bot.id.clone(), Some(bot.id))) } else { Err(ApiError(StatusCode::FORBIDDEN, "Only the project Lead or Builder can orchestrate Studio builds.".into())) }
}

fn norm_scope_path(raw: &str) -> Result<String, ApiError> {
    let cleaned = raw.trim().replace('\\', "/");
    let stripped = cleaned.trim_start_matches("./").trim_end_matches('/');
    if stripped.is_empty() || stripped.starts_with('/') || stripped.len() > 160 || stripped.chars().any(char::is_control) {
        return Err(bad("Each task scope entry must be a clean relative path."));
    }
    for seg in stripped.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg == ".git" {
            return Err(bad("Task scope paths cannot contain '.', '..', empty segments, or '.git'."));
        }
    }
    Ok(stripped.to_string())
}

fn paths_overlap(a: &str, b: &str) -> bool {
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}

pub(super) fn file_in_scope(file: &str, scope: &[String]) -> bool {
    let Ok(nf) = norm_scope_path(file) else { return false };
    scope.iter().any(|s| nf == *s || nf.starts_with(&format!("{s}/")))
}

async fn current_base_sha(base: &hood::Ctx) -> Result<String, ApiError> {
    if let Some(r) = hood::base_ref(base).await
        && let Some(sha) = hood::resolve(&base.dir, &r).await
    {
        return Ok(sha);
    }
    hood::resolve(&base.dir, "HEAD").await.ok_or_else(|| hood::conflict("The repository has no commits yet."))
}

pub(super) async fn commit_as(dir: &Path, args: &[&str], who: Option<&(String, String)>) -> Result<String, String> {
    let fallback = ("VectoCode Studio".to_string(), "studio@local".to_string());
    hood::git_text_as(dir, args, Some(who.unwrap_or(&fallback))).await
}

async fn list_api(State(app): State<AppState>, rd: hood::Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    let runs = db_read(&app, |c| {
        let mut st = c.prepare(&format!("SELECT {RUN_COLS} FROM vc_studio_runs WHERE project_id = ? ORDER BY updated DESC LIMIT 50"))?;
        Ok(st.query_map([&id], run_json)?.flatten().collect::<Vec<_>>())
    })?;
    Ok(Json(json!({ "runs": runs })))
}

async fn get_api(State(app): State<AppState>, rd: hood::Reader, UrlPath((id, run_id)): UrlPath<(String, String)>) -> Res {
    rd.check(&app, &id)?;
    Ok(Json(json!({ "run": load_run(&app, &id, &run_id)? })))
}

async fn create_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    let p = code::project(&app, &id)?;
    let (actor, actor_opt) = may_work(&app, caller, &id, &v)?;
    let title = v["title"].as_str().unwrap_or("").trim();
    let goal = v["goal"].as_str().unwrap_or("").trim();
    if title.is_empty() || title.chars().count() > 120 {
        return Err(bad("Say the Studio run title in 1 to 120 characters."));
    }
    if goal.is_empty() || goal.chars().count() > 800 {
        return Err(bad("Say the Studio run goal in 1 to 800 characters."));
    }
    code_build::secret_free(&app, &id, title)?;
    code_build::secret_free(&app, &id, goal)?;
    let raw_tasks = v["tasks"].as_array().ok_or_else(|| bad("Provide 2 to 8 non-overlapping sub-tasks."))?;
    if !(MIN_TASKS..=MAX_TASKS).contains(&raw_tasks.len()) {
        return Err(bad("Studio parallel orchestration requires 2 to 8 sub-tasks."));
    }
    let base = hood::ctx(&app, &id)?;
    code_build::own_copy(&app, &base)?;
    let run_id = format!("run-{}", hood::hex(4));
    let mut seen_ids = HashSet::new();
    let mut claimed_paths: Vec<(String, String)> = Vec::new();
    let mut specs = Vec::new();
    for (i, item) in raw_tasks.iter().enumerate() {
        let tid = match item["task_id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => code_worktree::validate_user_task_id(raw)?,
            None => format!("{run_id}-t{}", i + 1),
        };
        if !seen_ids.insert(tid.clone()) {
            return Err(hood::conflict(format!("Duplicate sub-task id {tid}.")));
        }
        if code_worktree::worktree_dir(&base.dir, &tid).exists() || hood::resolve(&base.dir, &format!("refs/heads/{}", code_worktree::task_branch(&tid))).await.is_some() {
            return Err(hood::conflict(format!("Sub-task id {tid} already exists; choose a fresh task id.")));
        }
        let tgoal = item["goal"].as_str().unwrap_or("").trim();
        if tgoal.is_empty() || tgoal.chars().count() > 400 {
            return Err(bad(format!("Sub-task {tid} needs a goal of 1 to 400 characters.")));
        }
        code_build::secret_free(&app, &id, tgoal)?;
        let raw_scope = item["scope"].as_array().ok_or_else(|| bad(format!("Sub-task {tid} must declare its file scope.")))?;
        let mut scope = Vec::new();
        for sp in raw_scope.iter().filter_map(Value::as_str).take(20) {
            let ns = norm_scope_path(sp)?;
            code_build::secret_free(&app, &id, &ns)?;
            if let Some((other_tid, other_path)) = claimed_paths.iter().find(|(_, op)| paths_overlap(&ns, op)) {
                return Err(hood::conflict(format!("Overlapping scope blocked: task {tid} ({ns}) conflicts with {other_tid} ({other_path}).")));
            }
            claimed_paths.push((tid.clone(), ns.clone()));
            scope.push(ns);
        }
        if scope.is_empty() {
            return Err(bad(format!("Sub-task {tid} needs at least one relative file or folder in scope.")));
        }
        specs.push((tid, tgoal.to_string(), scope));
    }
    let base_sha = current_base_sha(&base).await?;
    let mut join = JoinSet::new();
    for (idx, (tid, tgoal, scope)) in specs.into_iter().enumerate() {
        let (app_c, base_c) = (app.clone(), base.clone());
        join.spawn(async move {
            let (wt, branch) = code_worktree::ensure_worktree(&app_c, &base_c, &tid).await?;
            let head = hood::resolve(&wt.dir, "HEAD").await.unwrap_or_default();
            Ok::<_, ApiError>((idx, tid, json!({ "task_id": wt.dir.file_name().and_then(|n| n.to_str()).unwrap_or(""), "branch": branch, "goal": tgoal, "scope": scope, "head": head, "status": "open" })))
        });
    }
    let mut built = Vec::new();
    let mut created_tids = Vec::new();
    while let Some(res) = join.join_next().await {
        match res.map_err(|_| hood::conflict("Parallel worktree preparation failed.")).and_then(|r| r) {
            Ok((idx, tid, obj)) => {
                created_tids.push(tid);
                built.push((idx, obj));
            }
            Err(e) => {
                for tid in created_tids {
                    let _ = code_worktree::remove_worktree(&base.dir, &tid, true, true).await;
                }
                return Err(e);
            }
        }
    }
    built.sort_by_key(|(idx, _)| *idx);
    let tasks_json: Vec<Value> = built.into_iter().map(|(_, v)| v).collect();
    let int_tid = format!("studio-{run_id}");
    let int_branch = code_worktree::task_branch(&int_tid);
    let now = crate::db::now();
    let tasks_str = serde_json::to_string(&tasks_json).unwrap_or_else(|_| "[]".into());
    db(&app, |c| {
        c.execute(
            "INSERT INTO vc_studio_runs (id, project_id, title, goal, integration_task_id, integration_branch, base_sha, status, tasks_json, created_by, created, updated) VALUES (?, ?, ?, ?, ?, ?, ?, 'worktrees_ready', ?, ?, ?, ?)",
            params![run_id, id, title, goal, int_tid, int_branch, base_sha, tasks_str, actor, now, now],
        )
    })?;
    if !p.group_id.is_empty() {
        super::groups::post_system_note(&app, &p.group_id, &format!("Studio run {run_id} opened with {} parallel worktrees.", tasks_json.len()));
    }
    activity::log(&app, actor_opt.as_deref(), "control", &format!("Code: opened Studio run {run_id} ({} parallel worktrees) in {}.", tasks_json.len(), p.name), None, None);
    Ok(Json(json!({ "ok": true, "run": load_run(&app, &id, &run_id)? })))
}

async fn integrate_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, run_id)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    let p = code::project(&app, &id)?;
    let (_, actor_opt) = may_work(&app, caller, &id, &v)?;
    let _rl = run_lock(&app, &id, &run_id).await;
    let run = load_run(&app, &id, &run_id)?;
    let rid = run["id"].as_str().unwrap_or("").to_string();
    let prev_status = run["status"].as_str().unwrap_or("").to_string();
    if !["worktrees_ready", "checks_failed", "merge_conflict", "integrated"].contains(&prev_status.as_str()) {
        return Err(hood::conflict("This Studio run can no longer be re-integrated in its current state."));
    }
    let base_sha = run["base_sha"].as_str().unwrap_or("").to_string();
    let int_tid = run["integration_task_id"].as_str().unwrap_or("").to_string();
    let tasks = run["tasks"].as_array().cloned().unwrap_or_default();
    let base = hood::ctx(&app, &id)?;
    code_build::own_copy(&app, &base)?;

    let mut join = JoinSet::new();
    for (idx, t) in tasks.iter().enumerate() {
        let (app_c, pid_c, base_c, bsha_c, t_c) = (app.clone(), id.clone(), base.clone(), base_sha.clone(), t.clone());
        join.spawn(async move {
            let tid = t_c["task_id"].as_str().unwrap_or("").to_string();
            let scope: Vec<String> = t_c["scope"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect()).unwrap_or_default();
            let (wt, _) = code_worktree::open_worktree(&base_c, &tid)?;
            let report = checks::run_free_checks_from(&app_c, &pid_c, &base_c, &bsha_c, &wt).await;
            let oos: Vec<String> = report.files.iter().filter_map(|f| f["path"].as_str()).filter(|fp| !file_in_scope(fp, &scope)).map(String::from).collect();
            let passed = report.passed && !report.files.is_empty() && oos.is_empty();
            let logs = if report.files.is_empty() {
                format!("{}\nFAIL empty: no committed files in worktree.", report.logs)
            } else if !oos.is_empty() {
                format!("{}\nFAIL scope: out-of-scope file(s): {}", report.logs, oos.join(", "))
            } else {
                report.logs
            };
            let secrets = hood::bot_hidden_values(&app_c, &pid_c);
            Ok::<_, ApiError>((idx, tid, report.head, passed, hood::redact(&logs, &secrets), report.diff_summary, report.files))
        });
    }
    let mut results = Vec::new();
    while let Some(res) = join.join_next().await {
        results.push(res.map_err(|_| hood::conflict("Parallel worktree verification failed."))??);
    }
    results.sort_by_key(|r| r.0);

    let all_passed = results.iter().all(|r| r.3);
    let task_reports: Vec<Value> = results.iter().map(|(_, tid, head, passed, logs, diff, _)| json!({ "task_id": tid, "head": head, "passed": passed, "diff_summary": diff, "logs": logs })).collect();
    let mut updated_tasks = tasks;
    for (idx, _, head, passed, _, diff, files) in &results {
        if let Some(obj) = updated_tasks.get_mut(*idx).and_then(Value::as_object_mut) {
            obj.insert("head".into(), json!(head));
            obj.insert("passed".into(), json!(passed));
            obj.insert("diff_summary".into(), json!(diff));
            obj.insert("files".into(), json!(files));
            obj.insert("status".into(), json!(if *passed { "checked" } else { "failed" }));
        }
    }
    let checks_obj = json!({ "passed": all_passed, "total_tasks": task_reports.len(), "passed_count": task_reports.iter().filter(|x| x["passed"] == true).count(), "tasks": task_reports });
    if !all_passed {
        let now = crate::db::now();
        let (ts, cs) = (json!(updated_tasks).to_string(), checks_obj.to_string());
        db(&app, |c| c.execute("UPDATE vc_studio_runs SET status = 'checks_failed', tasks_json = ?, checks_json = ?, updated = ? WHERE project_id = ? AND id = ? AND status = ?", params![ts, cs, now, id, rid, prev_status]))?;
        return Err(hood::conflict("One or more parallel worktree checks failed before integration."));
    }

    let (int_wt, _) = code_worktree::ensure_worktree(&app, &base, &int_tid).await?;
    let who = github::commit_identity(&app).await;
    {
        let _lock = hood::copy_lock(&int_wt.dir).await;
        hood::git_text(&int_wt.dir, &["reset", "--hard", &base_sha]).await.map_err(hood::conflict)?;
    }
    let mut cur_sha = base_sha.clone();
    for (_, tid, head, _, _, _, _) in &results {
        let mt = hood::git_text(&int_wt.dir, &["merge-tree", "--write-tree", &cur_sha, head]).await;
        let tree = mt.ok().and_then(|s| s.lines().next().map(|l| l.trim().to_string())).filter(|t| qa::valid_sha(t));
        let Some(tree_sha) = tree else {
            let now = crate::db::now();
            let (ts, cs) = (json!(updated_tasks).to_string(), json!({ "passed": false, "conflict_task": tid, "tasks": checks_obj["tasks"] }).to_string());
            db(&app, |c| c.execute("UPDATE vc_studio_runs SET status = 'merge_conflict', tasks_json = ?, checks_json = ?, updated = ? WHERE project_id = ? AND id = ? AND status = ?", params![ts, cs, now, id, rid, prev_status]))?;
            return Err(hood::conflict(format!("Sub-task {tid} clashed while assembling the preview merge. Nothing on main was touched.")));
        };
        cur_sha = commit_as(&int_wt.dir, &["commit-tree", &tree_sha, "-p", &cur_sha, "-p", head, "-m", &format!("Studio merge {tid}")], who.as_ref()).await.map_err(hood::conflict)?;
        if !qa::valid_sha(&cur_sha) {
            return Err(hood::conflict("Could not create a valid Studio preview commit."));
        }
    }
    {
        let _lock = hood::copy_lock(&int_wt.dir).await;
        hood::git_text(&int_wt.dir, &["reset", "--hard", &cur_sha]).await.map_err(hood::conflict)?;
    }
    let _ = hood::refuse_keys_in_unpushed(&app, &id, &base.dir, &cur_sha, &[]).await?;
    let (diff_summary, files, total_lines, head) = checks::summarize_diff_from(&int_wt.dir, &base_sha).await;
    let final_checks = json!({ "passed": true, "total_tasks": updated_tasks.len(), "passed_count": updated_tasks.len(), "diff_summary": diff_summary, "files": files, "total_lines": total_lines, "tasks": checks_obj["tasks"] });
    let now = crate::db::now();
    let (ts, cs) = (json!(updated_tasks).to_string(), final_checks.to_string());
    let rows = db(&app, |c| {
        c.execute(
            "UPDATE vc_studio_runs SET integration_sha = ?, status = 'integrated', tasks_json = ?, checks_json = ?, updated = ? WHERE project_id = ? AND id = ? AND status = ?",
            params![head, ts, cs, now, id, rid, prev_status],
        )
    })?;
    if rows == 0 {
        return Err(hood::conflict("Studio run state changed while integrating."));
    }
    activity::log(&app, actor_opt.as_deref(), "control", &format!("Code: merged {} parallel worktrees onto Studio preview for {}.", updated_tasks.len(), p.name), None, None);
    Ok(Json(json!({ "ok": true, "run": load_run(&app, &id, &rid)? })))
}

#[cfg(test)]
#[path = "code_studio_tests.rs"]
mod tests;
