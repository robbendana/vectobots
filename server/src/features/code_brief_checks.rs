//! Automated free checks and adaptive fresh-session Reviewer escalation (`R3.3`).

use crate::features::code_hood as hood;
use crate::runner::App;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

pub(crate) struct CheckReport {
    pub(crate) passed: bool,
    pub(crate) logs: String,
    pub(crate) diff_summary: String,
    pub(crate) files: Vec<Value>,
    pub(crate) total_lines: i64,
    pub(crate) head: String,
}

pub(crate) fn team_mode_for(risk: &str) -> &'static str {
    if risk == "high" { "escalated" } else { "lean" }
}

fn parse_numstat(numstat: &str) -> (String, Vec<Value>, i64) {
    let mut files = Vec::new();
    let (mut sum_add, mut sum_del) = (0i64, 0i64);
    for line in numstat.lines().filter(|l| !l.trim().is_empty()) {
        let mut p = line.splitn(3, '\t');
        let add = p.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        let del = p.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        if let Some(path) = p.next().map(str::trim).filter(|s| !s.is_empty()) {
            sum_add += add;
            sum_del += del;
            files.push(json!({ "path": path, "added": add, "removed": del }));
        }
    }
    let summary = if files.is_empty() {
        "No committed file changes yet.".to_string()
    } else {
        format!("{} file{} (+{sum_add} -{sum_del})", files.len(), if files.len() == 1 { "" } else { "s" })
    };
    (summary, files, sum_add + sum_del)
}

pub(crate) async fn summarize_diff(base: &hood::Ctx, wt_dir: &Path) -> (String, Vec<Value>, i64, String) {
    let head = hood::resolve(wt_dir, "HEAD").await.unwrap_or_default();
    let base_sha = match hood::base_ref(base).await {
        Some(r) => hood::resolve(&base.dir, &r).await,
        None => None,
    };
    let numstat = match base_sha.as_deref() {
        Some(b) if !head.is_empty() && b != head => hood::git_text(wt_dir, &["diff", "--numstat", &format!("{b}..{head}")]).await.unwrap_or_default(),
        _ => hood::git_text(wt_dir, &["show", "--numstat", "--format=", "HEAD"]).await.unwrap_or_default(),
    };
    let (summary, files, total) = parse_numstat(&numstat);
    (summary, files, total, head)
}

/// Summarizes committed changes strictly relative to a pinned `base_sha` (returns empty if `HEAD == base_sha`).
pub(crate) async fn summarize_diff_from(wt_dir: &Path, base_sha: &str) -> (String, Vec<Value>, i64, String) {
    let head = hood::resolve(wt_dir, "HEAD").await.unwrap_or_default();
    if head.is_empty() || base_sha.is_empty() || head == base_sha {
        return ("No committed file changes yet.".to_string(), Vec::new(), 0, head);
    }
    let numstat = hood::git_text(wt_dir, &["diff", "--numstat", &format!("{base_sha}..{head}")]).await.unwrap_or_default();
    let (summary, files, total) = parse_numstat(&numstat);
    (summary, files, total, head)
}

async fn finish_checks(app: &App, id: &str, base: &hood::Ctx, wt: &hood::Ctx, diff_summary: String, files: Vec<Value>, total_lines: i64, head: String, diff_range: Option<String>) -> CheckReport {
    let mut log_lines = Vec::new();
    let mut ok = !head.is_empty();
    if head.is_empty() {
        log_lines.push("FAIL commit: worktree has no commits yet.".to_string());
    } else {
        log_lines.push(format!("PASS commit: {}", &head[..7.min(head.len())]));
    }
    let dirty = hood::git_text(&wt.dir, &["status", "--porcelain", "--untracked-files=normal"]).await.unwrap_or_else(|e| e);
    if !dirty.trim().is_empty() {
        ok = false;
        log_lines.push("FAIL clean: worktree has uncommitted files.".to_string());
    } else {
        log_lines.push("PASS clean: worktree is clean.".to_string());
    }
    let check_res = match diff_range.as_deref() {
        Some(rng) => hood::git_text(&wt.dir, &["diff", "--check", rng]).await,
        None => hood::git_text(&wt.dir, &["diff", "--check"]).await,
    };
    match check_res {
        Ok(_) => log_lines.push("PASS diff-check: no whitespace or conflict markers.".to_string()),
        Err(e) => {
            ok = false;
            log_lines.push(format!("FAIL diff-check: {e}"));
        }
    }
    if !head.is_empty() {
        match hood::refuse_keys_in_unpushed(app, id, &base.dir, &head, &[]).await {
            Ok(_) => log_lines.push("PASS secrets: no exposed project keys or tokens.".to_string()),
            Err(e) => {
                ok = false;
                log_lines.push(format!("FAIL secrets: {}", e.1));
            }
        }
    }
    CheckReport { passed: ok, logs: log_lines.join("\n"), diff_summary, files, total_lines, head }
}

/// Runs free automated checks in the task worktree before any AI Reviewer is woken.
pub(crate) async fn run_free_checks(app: &App, id: &str, base: &hood::Ctx, wt: &hood::Ctx) -> CheckReport {
    let (diff_summary, files, total_lines, head) = summarize_diff(base, &wt.dir).await;
    let diff_range = match hood::base_ref(base).await {
        Some(r) => match hood::resolve(&base.dir, &r).await {
            Some(b) if !head.is_empty() && b != head => Some(format!("{b}..{head}")),
            _ => None,
        },
        None => None,
    };
    finish_checks(app, id, base, wt, diff_summary, files, total_lines, head, diff_range).await
}

/// Runs free automated checks in a Studio task worktree pinned to `base_sha`.
pub(crate) async fn run_free_checks_from(app: &App, id: &str, base: &hood::Ctx, base_sha: &str, wt: &hood::Ctx) -> CheckReport {
    let (diff_summary, files, total_lines, head) = summarize_diff_from(&wt.dir, base_sha).await;
    let diff_range = (!head.is_empty() && !base_sha.is_empty() && head != base_sha).then(|| format!("{base_sha}..{head}"));
    finish_checks(app, id, base, wt, diff_summary, files, total_lines, head, diff_range).await
}

/// Triggers an isolated fresh Reviewer session containing ONLY the structured brief, diff, and redacted logs.
pub(crate) fn wake_fresh_reviewer(app: &Arc<App>, project_name: &str, brief: &Value, reviewer_bot: &str) -> Option<i64> {
    if reviewer_bot.is_empty() {
        return None;
    }
    let bot = app.db.bot(reviewer_bot)?;
    let tid = brief["task_id"].as_str().unwrap_or("");
    let reason = brief["escalation_reason"].as_str().unwrap_or("high-risk review");
    let shown = format!("Fresh review needed for {project_name} ({tid}): {reason}.");
    let prompt = format!(
        "Isolated VectoCode review for \"{project_name}\" task {tid} (branch {}).\nGoal: {}\nEscalation reason: {reason}\nDiff: {}\nCommit: {}\nLogs:\n{}\nRun `botctl code brief show {tid}` and report findings plainly.",
        brief["worktree_branch"].as_str().unwrap_or(""),
        brief["goal"].as_str().unwrap_or(""),
        brief["diff_summary"].as_str().unwrap_or(""),
        brief["commit_sha"].as_str().unwrap_or(""),
        brief["test_logs"].as_str().unwrap_or(""),
    );
    let msg = app.db.add_message_plain(reviewer_bot, "huddle", &shown, &prompt, Some("code_review"), Some("queued"));
    if crate::adapters::get(&bot.harness).is_some() {
        app.push_message(&msg);
        app.enqueue(msg.clone());
    }
    Some(msg.id)
}
