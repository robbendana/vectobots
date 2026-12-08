//! VectoCode Studio visual snapshot extraction, sandboxed helper runner, and diff security audit (`R9.2`).

use super::{code, code_hood as hood};
use crate::runner::App;
use crate::ApiError;
use serde_json::{json, Value};
use std::{path::{Path, PathBuf}, process::Stdio, time::Duration};
use tokio::process::Command;

pub(super) const ALLOWED_SHOTS: [&str; 4] = ["before-desktop.png", "after-desktop.png", "before-phone.png", "after-phone.png"];

pub(super) fn valid_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(super) fn find_qa_script(app: &App) -> Option<PathBuf> {
    #[cfg(test)]
    if let Ok(p) = std::env::var("STUDIO_QA_SCRIPT") {
        let pb = PathBuf::from(p.trim());
        if pb.is_file() {
            return Some(pb);
        }
    }
    let mut cands = Vec::new();
    if let Ok(w) = std::env::var("WEB_DIR")
        && let Some(parent) = PathBuf::from(w).parent()
    {
        cands.push(parent.join("scripts/studio-visual-qa.js"));
    }
    if let Some(root) = app.cfg.bin_dir.parent().and_then(Path::parent) {
        cands.push(root.join("scripts/studio-visual-qa.js"));
    }
    cands.extend([PathBuf::from("scripts/studio-visual-qa.js"), PathBuf::from("../scripts/studio-visual-qa.js")]);
    cands.into_iter().find(|p| p.is_file())
}

async fn run_git_idx(base_dir: &Path, args: &[&str], idx_s: &str) -> Result<(), ApiError> {
    let mut cmd = hood::git_cmd(base_dir, args, None);
    cmd.env("GIT_INDEX_FILE", idx_s);
    let child = cmd.spawn().map_err(|_| hood::conflict("Git is not available for visual comparison."))?;
    let pid = child.id();
    let out = match tokio::time::timeout(Duration::from_secs(30), child.wait_with_output()).await {
        Ok(res) => res.map_err(|_| hood::conflict("Could not inspect git tree for visual comparison."))?,
        Err(_) => {
            hood::kill_group(pid);
            return Err(hood::conflict("Preparing visual comparison files timed out."));
        }
    };
    if out.status.success() { Ok(()) } else { Err(hood::conflict("Could not materialize snapshot files for visual comparison.")) }
}

pub(super) async fn extract_tree(base_dir: &Path, sha: &str, out_dir: &Path, idx_file: &Path) -> Result<(), ApiError> {
    if !valid_sha(sha) {
        return Err(hood::conflict("Invalid snapshot SHA for visual comparison."));
    }
    let _ = std::fs::remove_dir_all(out_dir);
    let _ = std::fs::remove_file(idx_file);
    std::fs::create_dir_all(out_dir).map_err(|_| hood::conflict("Could not prepare visual QA snapshot directory."))?;
    let mut prefix = out_dir.to_string_lossy().replace('\\', "/");
    if !prefix.ends_with('/') {
        prefix.push('/');
    }
    let idx_s = idx_file.to_string_lossy().to_string();
    let res = match run_git_idx(base_dir, &["-c", "core.symlinks=false", "read-tree", "--", sha], &idx_s).await {
        Ok(()) => run_git_idx(base_dir, &["-c", "core.symlinks=false", "checkout-index", "-a", "-f", &format!("--prefix={prefix}")], &idx_s).await,
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_file(idx_file);
    if res.is_err() {
        let _ = std::fs::remove_dir_all(out_dir);
    }
    res
}

pub(super) async fn run_visual_script(script: &Path, before_dir: &Path, after_dir: &Path, shots_dir: &Path) -> Result<Value, ApiError> {
    let mut cmd = Command::new("node");
    cmd.args([script.as_os_str(), "--before-dir".as_ref(), before_dir.as_os_str(), "--after-dir".as_ref(), after_dir.as_os_str(), "--out-dir".as_ref(), shots_dir.as_os_str()])
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into()))
        .env("HOME", std::env::temp_dir())
        .env("TMPDIR", std::env::temp_dir())
        .env("LC_ALL", std::env::var("LC_ALL").unwrap_or_else(|_| "C.UTF-8".into()))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    for key in ["NODE_PATH", "PLAYWRIGHT_BROWSERS_PATH", "LANG"] {
        if let Ok(val) = std::env::var(key) {
            cmd.env(key, val);
        }
    }
    if std::env::var_os("NODE_PATH").is_none() {
        cmd.env("NODE_PATH", "/opt/node/lib/node_modules:/opt/webtools/lib/node_modules:/usr/local/lib/node_modules");
    }
    if std::env::var_os("PLAYWRIGHT_BROWSERS_PATH").is_none()
        && let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
    {
        let cache = home.join(".cache/ms-playwright");
        if cache.exists() {
            cmd.env("PLAYWRIGHT_BROWSERS_PATH", cache);
        }
    }
    #[cfg(unix)]
    cmd.process_group(0);
    let child = cmd.spawn().map_err(|_| hood::conflict("Could not start visual QA helper."))?;
    let pid = child.id();
    let out = match tokio::time::timeout(Duration::from_secs(45), child.wait_with_output()).await {
        Ok(res) => res.map_err(|_| hood::conflict("Visual QA helper failed to complete."))?,
        Err(_) => {
            hood::kill_group(pid);
            return Err(hood::conflict("Visual screenshot capture timed out."));
        }
    };
    if !out.status.success() {
        return Err(hood::conflict("Visual QA helper failed to capture screenshots."));
    }
    let parsed: Value = serde_json::from_slice(&out.stdout).map_err(|_| hood::conflict("Visual QA helper returned unreadable output."))?;
    for name in ALLOWED_SHOTS {
        if !shots_dir.join(name).is_file() {
            return Err(hood::conflict(format!("Missing visual QA screenshot: {name}")));
        }
    }
    Ok(parsed)
}

pub(crate) async fn audit_unified_diff(app: &App, project_id: &str, base: &hood::Ctx, base_sha: &str, int_sha: &str) -> Value {
    let mut findings: Vec<Value> = Vec::new();
    let mut verdict = "pass";
    let roles = code::team_roles(app, project_id);
    let rev_bot = roles
        .iter()
        .filter(|(r, _)| r == "reviewer" || r == "red_team")
        .flat_map(|(_, b)| b.iter())
        .find(|b| !roles.iter().any(|(r, bs)| r == "builder" && bs.iter().any(|x| x == *b)))
        .cloned()
        .unwrap_or_default();
    if !valid_sha(base_sha) || !valid_sha(int_sha) {
        findings.push(json!({ "severity": "critical", "file": "(diff)", "rule": "audit-error", "message": "Security diff audit could not verify commit SHAs." }));
        return json!({ "verdict": "block", "findings": findings, "diff_sha": int_sha, "reviewer_bot": rev_bot, "audited_at": crate::db::now() });
    }
    if let Err(e) = hood::refuse_keys_in_unpushed(app, project_id, &base.dir, int_sha, &[]).await {
        verdict = "block";
        findings.push(json!({ "severity": "critical", "file": "(diff)", "rule": "project-secret", "message": e.1 }));
    }
    let range = format!("{base_sha}..{int_sha}");
    match hood::git(&base.dir, &["diff", "--name-only", &range], 512_000, 30).await {
        Ok(out) if !out.was_cut() => {
            for file in out.text().lines().map(str::trim).filter(|s| !s.is_empty()) {
                let low = file.to_ascii_lowercase();
                if low.split(['/', '\\']).any(|seg| seg == ".env" || seg.starts_with(".env.")) {
                    verdict = "block";
                    findings.push(json!({ "severity": "high", "file": file, "rule": "env-file", "message": "Environment secret file modified in diff." }));
                } else if ["auth", "password", "sandbox", "worker", "license", "migration", "sqlite"].iter().any(|k| low.contains(k)) {
                    if verdict == "pass" {
                        verdict = "warn";
                    }
                    findings.push(json!({ "severity": "medium", "file": file, "rule": "sensitive-path", "message": "Security-sensitive file touched; reviewer sign-off advised." }));
                }
            }
        }
        _ => {
            verdict = "block";
            findings.push(json!({ "severity": "critical", "file": "(diff)", "rule": "audit-error", "message": "Security diff audit could not inspect the full changed file list." }));
        }
    }
    match hood::git(&base.dir, &["diff", "-U0", "--no-color", &range], 1_000_000, 30).await {
        Ok(out) if !out.was_cut() => {
            let diff = out.text();
            if diff.lines().count() > 5000 {
                verdict = "block";
                findings.push(json!({ "severity": "high", "file": "(diff)", "rule": "audit-truncated", "message": "Diff exceeded 5,000-line security scan limit; split into smaller changes." }));
            } else {
                let mut cur_file = String::new();
                for line in diff.lines() {
                    if let Some(f) = line.strip_prefix("+++ b/") {
                        cur_file = f.trim().to_string();
                        continue;
                    }
                    if line.starts_with("+++ ") {
                        continue;
                    }
                    let Some(added) = line.strip_prefix('+') else { continue };
                    let low = added.to_ascii_lowercase();
                    if ["eval(", "new function", "dangerouslysetinnerhtml", "child_process", "-----begin "].iter().any(|p| low.contains(p))
                        || added.contains("sk-")
                        || added.contains("ghp_")
                        || added.contains("AKIA")
                        || hood::redact_strict(added, &[]) != added
                    {
                        verdict = "block";
                        findings.push(json!({ "severity": "high", "file": cur_file, "rule": "unsafe-pattern", "message": "Blocked unsafe execution or credential pattern in added lines." }));
                    } else if ["innerhtml =", "unsafe {", "document.write("].iter().any(|p| low.contains(p)) {
                        if verdict == "pass" {
                            verdict = "warn";
                        }
                        findings.push(json!({ "severity": "medium", "file": cur_file, "rule": "review-pattern", "message": "Potentially unsafe DOM or memory construct added; review carefully." }));
                    }
                }
            }
        }
        _ => {
            verdict = "block";
            findings.push(json!({ "severity": "critical", "file": "(diff)", "rule": "audit-truncated", "message": "Diff exceeded security scan size limit; split into smaller changes." }));
        }
    }
    json!({ "verdict": verdict, "findings": findings, "diff_sha": int_sha, "reviewer_bot": rev_bot, "audited_at": crate::db::now() })
}