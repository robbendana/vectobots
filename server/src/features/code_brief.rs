//! Structured task briefs and results for VectoCode (`R3.2`).
//!
//! Replaces 40-word group chat handoffs with structured task briefs (`goal`, `scope`,
//! `acceptance_checks`, `risk_tier`, worktree branch) and structured Builder submissions
//! (`diff_summary`, `files_changed`, `test_logs`, `preview_url`), while keeping group chat
//! notifications concise (`<= 40 words`) and readable.

use super::{activity, code, code_build, code_hood as hood, code_worktree, groups, AppState, Caller, Feature};
use crate::runner::App;
use crate::sqlite_pool::{PoolRegistry, WalPool, DEFAULT_READERS};
use crate::{bad, not_found, ApiError};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::sync::{Arc, LazyLock};

#[path = "code_brief_checks.rs"]
pub(crate) mod checks;

pub struct F;
type Res<T = Json<Value>> = Result<T, ApiError>;

const FILE: &str = "vectocode-briefs.sqlite";
static STORE: LazyLock<PoolRegistry> = LazyLock::new(PoolRegistry::new);
const LOG_MAX: usize = 4000;
const RISK_TIERS: [&str; 3] = ["low", "medium", "high"];
const BRIEF_COLS: &str = "project_id, task_id, goal, scope, acceptance_checks, risk_tier, worktree_branch, status, diff_summary, files_changed, commit_sha, test_logs, checks_passed, preview_url, reviewer_bot, escalation_reason, created_by, created, updated";

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_brief"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vc/projects/{id}/briefs", get(list_api).post(open_api))
            .route("/vc/projects/{id}/briefs/{task_id}", get(get_api))
            .route("/vc/projects/{id}/briefs/{task_id}/checks", post(check_api))
            .route("/vc/projects/{id}/briefs/{task_id}/submit", post(submit_api))
            .layer(axum::middleware::from_fn(super::code_env::same_site_only))
    }
}

fn init_db(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS vc_task_briefs (
           project_id TEXT NOT NULL, task_id TEXT NOT NULL, goal TEXT NOT NULL,
           scope TEXT NOT NULL DEFAULT '[]', acceptance_checks TEXT NOT NULL DEFAULT '[]',
           risk_tier TEXT NOT NULL DEFAULT 'low', worktree_branch TEXT NOT NULL DEFAULT '',
           status TEXT NOT NULL DEFAULT 'open', diff_summary TEXT NOT NULL DEFAULT '',
           files_changed TEXT NOT NULL DEFAULT '[]', commit_sha TEXT NOT NULL DEFAULT '',
           test_logs TEXT NOT NULL DEFAULT '', checks_passed INTEGER NOT NULL DEFAULT 0,
           preview_url TEXT NOT NULL DEFAULT '', reviewer_bot TEXT NOT NULL DEFAULT '',
           escalation_reason TEXT NOT NULL DEFAULT '', created_by TEXT NOT NULL DEFAULT '',
           created INTEGER NOT NULL, updated INTEGER NOT NULL,
           PRIMARY KEY (project_id, task_id)
         );
         CREATE INDEX IF NOT EXISTS vc_task_briefs_by_project ON vc_task_briefs (project_id, updated);",
    )
}

fn pool(app: &App) -> Result<Arc<WalPool>, ApiError> {
    STORE
        .get_or_open(&app.cfg.data_dir.join(FILE), DEFAULT_READERS, true, init_db)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Briefs storage could not be opened.".into()))
}

fn db<T>(app: &App, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, ApiError> {
    pool(app)?.write(f).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not save task brief.".into()))
}

fn db_read<T>(app: &App, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, ApiError> {
    pool(app)?.read(f).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not read task brief.".into()))
}

fn brief_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let parse = |s: String| serde_json::from_str::<Value>(&s).unwrap_or_else(|_| json!([]));
    Ok(json!({
        "project_id": r.get::<_, String>(0)?,
        "task_id": r.get::<_, String>(1)?,
        "goal": r.get::<_, String>(2)?,
        "scope": parse(r.get(3)?),
        "acceptance_checks": parse(r.get(4)?),
        "risk_tier": r.get::<_, String>(5)?,
        "worktree_branch": r.get::<_, String>(6)?,
        "status": r.get::<_, String>(7)?,
        "diff_summary": r.get::<_, String>(8)?,
        "files_changed": parse(r.get(9)?),
        "commit_sha": r.get::<_, String>(10)?,
        "test_logs": r.get::<_, String>(11)?,
        "checks_passed": r.get::<_, i64>(12)? != 0,
        "preview_url": r.get::<_, String>(13)?,
        "reviewer_bot": r.get::<_, String>(14)?,
        "escalation_reason": r.get::<_, String>(15)?,
        "created_by": r.get::<_, String>(16)?,
        "created": r.get::<_, i64>(17)?,
        "updated": r.get::<_, i64>(18)?,
    }))
}

pub(crate) fn load_brief(app: &App, project_id: &str, task_id: &str) -> Result<Value, ApiError> {
    let row = db_read(app, |c| {
        c.query_row(&format!("SELECT {BRIEF_COLS} FROM vc_task_briefs WHERE project_id = ? AND task_id = ?"), params![project_id, task_id], brief_json).optional()
    })?;
    row.ok_or_else(|| not_found("Task brief was not found."))
}

fn may_edit(app: &App, caller: Caller, id: &str, from: Option<&str>, allow_roles: &[&str]) -> Result<String, ApiError> {
    if caller == Caller::User {
        return Ok("owner".into());
    }
    let Some(bot) = from.and_then(|b| app.db.bot(b)) else {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only you or a VectoCode team Bot can update task briefs.".into()));
    };
    let ok = code::team_roles(app, id).iter().any(|(r, bots)| allow_roles.contains(&r.as_str()) && bots.iter().any(|b| b == &bot.id));
    if ok { Ok(bot.id) } else { Err(ApiError(StatusCode::FORBIDDEN, "Your role on this team cannot edit this task brief.".into())) }
}

fn list_strings(v: &Value, max_items: usize, item_max: usize) -> Vec<String> {
    v.as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|x| x.as_str().map(|s| hood::clip(s.trim(), item_max)))
        .filter(|s| !s.is_empty())
        .take(max_items)
        .collect()
}

fn valid_preview(url: &str) -> Result<String, ApiError> {
    let u = url.trim();
    if u.is_empty() {
        return Ok(String::new());
    }
    let parsed = reqwest::Url::parse(u).map_err(|_| bad("Use a plain http or https link for preview_url."))?;
    let ok = matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some() && !u.chars().any(char::is_control);
    if ok { Ok(hood::clip(u, 300)) } else { Err(bad("Use a plain http or https link for preview_url.")) }
}

fn redact_logs(app: &App, id: &str, raw: &str) -> String {
    let secrets = hood::project_secrets(app, id);
    let clean = hood::redact(raw.trim(), &secrets);
    let mut out: String = clean.chars().take(LOG_MAX).collect();
    if clean.chars().count() > LOG_MAX {
        out.push_str("\n(logs clipped)");
    }
    out
}

/// Evaluates whether a submission needs a fresh non-Builder Reviewer session (`R3.3` ready hook).
pub(crate) fn evaluate_escalation(app: &App, id: &str, risk: &str, checks_passed: bool, files: &[Value], total_lines: i64) -> (String, String, String) {
    let sensitive = ["auth", "passwords", "review", "db", "sqlite", "migration", ".env", "license", "sandbox", "worker"];
    let mut reasons = Vec::new();
    if risk == "high" {
        reasons.push("high-risk brief");
    }
    if !checks_passed {
        reasons.push("checks failed");
    }
    if total_lines >= 400 {
        reasons.push("large diff");
    }
    if files.iter().filter_map(|f| f["path"].as_str()).any(|p| {
        let low = p.to_ascii_lowercase();
        sensitive.iter().any(|k| low.contains(k))
    }) {
        reasons.push("sensitive files");
    }
    if reasons.is_empty() {
        return ("ready".into(), String::new(), String::new());
    }
    let roles = code::team_roles(app, id);
    let builders: Vec<&str> = roles.iter().filter(|(r, _)| r == "builder").flat_map(|(_, b)| b.iter().map(String::as_str)).collect();
    let rev = roles
        .iter()
        .filter(|(r, _)| r == "reviewer" || r == "red_team")
        .flat_map(|(_, b)| b.iter())
        .find(|b| !builders.contains(&b.as_str()))
        .cloned()
        .unwrap_or_default();
    let status = if checks_passed { "needs_review" } else { "needs_fixes" };
    (status.into(), rev, reasons.join(", "))
}

/// True when `task_id` has a passing non-escalated brief (so lean 1 Lead + 1 Builder + automated checks can propose deploy).
pub(crate) fn brief_cleared_for_deploy(app: &App, project_id: &str, task_id: &str) -> bool {
    let Ok(b) = load_brief(app, project_id, task_id) else { return false };
    b["status"] == "ready" && b["checks_passed"] == true && b["risk_tier"] != "high"
}

fn post_chat_card(app: &App, p: &code::Project, card: &str) {
    if !p.group_id.is_empty() {
        groups::post_system_note(app, &p.group_id, card);
    }
}

async fn list_api(State(app): State<AppState>, rd: hood::Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    let rows = db_read(&app, |c| {
        let mut st = c.prepare(&format!("SELECT {BRIEF_COLS} FROM vc_task_briefs WHERE project_id = ? ORDER BY updated DESC LIMIT 100"))?;
        let r = st.query_map([&id], brief_json)?.flatten().collect::<Vec<_>>();
        Ok(r)
    })?;
    Ok(Json(json!({ "briefs": rows })))
}

async fn get_api(State(app): State<AppState>, rd: hood::Reader, UrlPath((id, tid)): UrlPath<(String, String)>) -> Res {
    rd.check(&app, &id)?;
    let tid = code_worktree::validate_task_id(&tid)?;
    Ok(Json(json!({ "brief": load_brief(&app, &id, &tid)? })))
}

async fn open_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    let p = code::project(&app, &id)?;
    let actor = may_edit(&app, caller, &id, v["from"].as_str(), &["lead", "builder"])?;
    let goal = v["goal"].as_str().unwrap_or("").trim();
    if goal.is_empty() || goal.chars().count() > 800 {
        return Err(bad("Say the task goal in 1 to 800 characters."));
    }
    code_build::secret_free(&app, &id, goal)?;
    let risk = v["risk_tier"].as_str().unwrap_or("low").trim().to_ascii_lowercase();
    if !RISK_TIERS.contains(&risk.as_str()) {
        return Err(bad("Risk tier must be low, medium, or high."));
    }
    let scope = list_strings(&v["scope"], 20, 160);
    let checks_list = list_strings(&v["acceptance_checks"], 20, 160);
    for item in scope.iter().chain(checks_list.iter()) {
        code_build::secret_free(&app, &id, item)?;
    }
    let tid = match v["task_id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        Some(t) => code_worktree::validate_task_id(t)?,
        None => format!("task-{}", hood::hex(4)),
    };
    let branch = match hood::ctx(&app, &id) {
        Ok(base) => code_worktree::ensure_worktree(&app, &base, &tid).await?.1,
        Err(_) => code_worktree::task_branch(&tid),
    };
    let now = crate::db::now();
    let (sc_json, ck_json) = (serde_json::to_string(&scope).unwrap_or_default(), serde_json::to_string(&checks_list).unwrap_or_default());
    db(&app, |c| {
        c.execute(
            "INSERT OR REPLACE INTO vc_task_briefs (project_id, task_id, goal, scope, acceptance_checks, risk_tier, worktree_branch, status, created_by, created, updated) VALUES (?, ?, ?, ?, ?, ?, ?, 'open', ?, ?, ?)",
            params![id, tid, goal, sc_json, ck_json, risk, branch, actor, now, now],
        )
    })?;
    let brief = load_brief(&app, &id, &tid)?;
    let short_goal = hood::clip(goal.split_whitespace().collect::<Vec<_>>().join(" ").as_str(), 100);
    post_chat_card(&app, &p, &format!("Brief {tid} ({risk} risk) opened on {branch}: {short_goal}"));
    activity::log(&app, v["from"].as_str(), "control", &format!("Code: opened task brief {tid} in {}.", p.name), None, None);
    Ok(Json(json!({ "ok": true, "team_mode": checks::team_mode_for(&risk), "brief": brief })))
}

async fn check_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, tid)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    let p = code::project(&app, &id)?;
    let _ = may_edit(&app, caller, &id, v["from"].as_str(), &["lead", "builder"])?;
    let tid = code_worktree::validate_task_id(&tid)?;
    let existing = load_brief(&app, &id, &tid)?;
    let base = hood::ctx(&app, &id)?;
    let (wt, _) = code_worktree::open_worktree(&base, &tid)?;
    let report = checks::run_free_checks(&app, &id, &base, &wt).await;
    let risk = existing["risk_tier"].as_str().unwrap_or("low");
    let (status, reviewer, reason) = evaluate_escalation(&app, &id, risk, report.passed, &report.files, report.total_lines);
    let logs = redact_logs(&app, &id, &report.logs);
    let files_json = serde_json::to_string(&report.files).unwrap_or_else(|_| "[]".into());
    let now = crate::db::now();
    db(&app, |c| {
        c.execute(
            "UPDATE vc_task_briefs SET status = ?, diff_summary = ?, files_changed = ?, commit_sha = ?, test_logs = ?, checks_passed = ?, reviewer_bot = ?, escalation_reason = ?, updated = ? WHERE project_id = ? AND task_id = ?",
            params![status, report.diff_summary, files_json, report.head, logs, report.passed as i64, reviewer, reason, now, id, tid],
        )
    })?;
    let brief = load_brief(&app, &id, &tid)?;
    if status == "needs_review" && !reviewer.is_empty() {
        checks::wake_fresh_reviewer(&app, &p.name, &brief, &reviewer);
    }
    let mode = if status == "needs_review" { "escalated" } else { "lean" };
    Ok(Json(json!({ "ok": true, "team_mode": mode, "checks_passed": report.passed, "brief": brief })))
}

async fn submit_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, tid)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    let p = code::project(&app, &id)?;
    let _ = may_edit(&app, caller, &id, v["from"].as_str(), &["builder", "lead"])?;
    let tid = code_worktree::validate_task_id(&tid)?;
    let existing = load_brief(&app, &id, &tid)?;
    let preview = valid_preview(v["preview_url"].as_str().unwrap_or(""))?;
    let logs = redact_logs(&app, &id, v["test_logs"].as_str().unwrap_or(""));
    let passed = v["checks_passed"].as_bool().unwrap_or(false);
    let (diff_summary, files, lines, mut sha) = match hood::ctx(&app, &id) {
        Ok(base) => {
            let wt = code_worktree::open_worktree(&base, &tid).map(|(w, _)| w).unwrap_or_else(|_| base.clone());
            checks::summarize_diff(&base, &wt.dir).await
        }
        Err(_) => (hood::clip(v["diff_summary"].as_str().unwrap_or("").trim(), 200), vec![], 0, String::new()),
    };
    if let Some(s) = v["commit_sha"].as_str().map(str::trim).filter(|s| s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())) {
        sha = s.to_string();
    }
    let risk = existing["risk_tier"].as_str().unwrap_or("low");
    let (status, reviewer, reason) = evaluate_escalation(&app, &id, risk, passed, &files, lines);
    let files_json = serde_json::to_string(&files).unwrap_or_else(|_| "[]".into());
    let now = crate::db::now();
    db(&app, |c| {
        c.execute(
            "UPDATE vc_task_briefs SET status = ?, diff_summary = ?, files_changed = ?, commit_sha = ?, test_logs = ?, checks_passed = ?, preview_url = ?, reviewer_bot = ?, escalation_reason = ?, updated = ? WHERE project_id = ? AND task_id = ?",
            params![status, diff_summary, files_json, sha, logs, passed as i64, preview, reviewer, reason, now, id, tid],
        )
    })?;
    let brief = load_brief(&app, &id, &tid)?;
    if status == "needs_review" && !reviewer.is_empty() {
        checks::wake_fresh_reviewer(&app, &p.name, &brief, &reviewer);
    }
    let ck_word = if passed { "checks pass" } else { "checks failed" };
    let rev_note = if reviewer.is_empty() { String::new() } else { format!(" Needs review ({reason}).") };
    post_chat_card(&app, &p, &format!("Task {tid} submitted: {diff_summary}, {ck_word}.{rev_note}"));
    Ok(Json(json!({ "ok": true, "team_mode": if status == "needs_review" { "escalated" } else { "lean" }, "brief": brief })))
}

#[cfg(test)]
#[path = "code_brief_tests.rs"]
mod tests;
