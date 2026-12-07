//! VectoCode disk space: the server-wide guard, the per-project meter with a soft limit, and freeing a removed project's copy.
//! Plain words for the screen; no paths leave the server.
//!
//! - Guard: under 10 GB free on the data disk, heavy jobs (a new repo copy, a live terminal, Max mode) wait with a plain sentence.
//! - Meter: how much one project holds on the server (repo copy + terminal home), against a soft limit of 5 GB.
//!   Soft = it warns at 80% and a new terminal is refused over the limit. Nothing already saved is deleted.
//! - Remove project: frees the repo copy when the work is safely on GitHub (nothing unsaved, nothing unpushed).

use super::{code, code_env, AppState, Caller, Feature};
use crate::runner::App;
use crate::ApiError;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub struct F;

/// Heavy jobs wait below this much free space (MB).
pub const GUARD_FREE_MB: u64 = 10 * 1024;
/// The soft limit for one project (MB).
pub const PROJECT_LIMIT_MB: u64 = 5 * 1024;
/// The meter turns "near" at this share of the limit.
const NEAR_PERCENT: u64 = 80;
/// A size is read from disk at most this often per project.
const CACHE_SECS: u64 = 60;

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_space"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new().route("/vc/projects/{id}/space", get(space_get)).layer(axum::middleware::from_fn(code_env::same_site_only))
    }
}

/// True when there is room for heavy work.
pub fn guard_ok(free_mb: u64) -> bool {
    free_mb >= GUARD_FREE_MB
}

/// "ok", "near" (80% or more of the limit) or "over".
pub fn meter_state(used_mb: u64, limit_mb: u64) -> &'static str {
    if limit_mb == 0 || used_mb >= limit_mb {
        "over"
    } else if used_mb * 100 >= limit_mb * NEAR_PERCENT {
        "near"
    } else {
        "ok"
    }
}

/// Size in bytes of everything under `dir`. Links are counted as themselves, never followed.
pub fn dir_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(e.path());
            } else {
                total += m.len();
            }
        }
    }
    total
}

static CACHE: Mutex<Vec<(String, Instant, u64)>> = Mutex::new(Vec::new());

fn cached(id: &str) -> Option<u64> {
    let c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c.iter().find(|(k, at, _)| k == id && at.elapsed() < Duration::from_secs(CACHE_SECS)).map(|(_, _, b)| *b)
}

fn remember(id: &str, bytes: u64) {
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c.retain(|(k, _, _)| k != id);
    c.push((id.to_string(), Instant::now(), bytes));
}

/// Forget a stored size (after a copy is removed or made).
pub fn forget(id: &str) {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).retain(|(k, _, _)| k != id);
}

/// The folders one project holds: its repo copy's folder and its terminal home.
fn folders(app: &App, p: &code::Project) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some((repo, _)) = code::copy_for(app, p) {
        // The copy lives in <data>/code/<id>/repo; the folder above it is the project's own.
        v.push(repo.parent().map(Path::to_path_buf).unwrap_or(repo));
    }
    v.push(app.cfg.data_dir.join("vectocode").join(&p.id));
    v
}

/// What the project holds on the server, in bytes (read at most once a minute).
pub async fn used_bytes(app: &App, p: &code::Project) -> u64 {
    if let Some(b) = cached(&p.id) {
        return b;
    }
    let fs = folders(app, p);
    let b = tokio::task::spawn_blocking(move || fs.iter().map(|d| dir_bytes(d)).sum::<u64>()).await.unwrap_or(0);
    remember(&p.id, b);
    b
}

/// Free space, in MB, on the data disk (0 when it cannot be read, so a check fails safe).
pub async fn free_mb(app: &App) -> u64 {
    code_env::free_disk_mb(app).await
}

/// The sentence for a refused heavy job, or None when there is room.
pub async fn guard_message(app: &App) -> Option<String> {
    let free = free_mb(app).await;
    if free == 0 {
        return Some("The free space on the server could not be read, so this waits. Try again in a minute.".into());
    }
    (!guard_ok(free)).then(|| format!("The server is low on space ({} GB free, {} GB needed), so this waits. Free some space, then try again.", free / 1024, GUARD_FREE_MB / 1024))
}

/// The sentence for a project over its limit, or None.
pub async fn limit_message(app: &App, project_id: &str) -> Option<String> {
    let p = code::project(app, project_id).ok()?;
    let used_mb = used_bytes(app, &p).await / (1024 * 1024);
    (meter_state(used_mb, PROJECT_LIMIT_MB) == "over").then(|| format!("This project holds {} GB on the server, over its {} GB limit. Clear build files or remove what you do not need, then try again.", used_mb / 1024, PROJECT_LIMIT_MB / 1024))
}

/// The meter as the screen reads it: what the project holds, its limit and whether it is ok, near or over.
pub async fn meter(app: &App, project_id: &str) -> Value {
    let Ok(p) = code::project(app, project_id) else { return Value::Null };
    let used_mb = used_bytes(app, &p).await / (1024 * 1024);
    json!({ "used_mb": used_mb, "limit_mb": PROJECT_LIMIT_MB, "state": meter_state(used_mb, PROJECT_LIMIT_MB) })
}

async fn space_get(State(app): State<AppState>, super::code_hood::Reader { caller, .. }: super::code_hood::Reader, UrlPath(id): UrlPath<String>) -> Result<Json<Value>, ApiError> {
    if !matches!(caller, Caller::User) {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only you can see this.".into()));
    }
    let p = code::project(&app, &id)?;
    let used_mb = used_bytes(&app, &p).await / (1024 * 1024);
    let free = free_mb(&app).await;
    Ok(Json(json!({
        "used_mb": used_mb, "limit_mb": PROJECT_LIMIT_MB, "state": meter_state(used_mb, PROJECT_LIMIT_MB),
        "free_disk_mb": free, "guard_mb": GUARD_FREE_MB, "guard_ok": guard_ok(free),
    })))
}

// ---------------------------------------------------------------- Removing a project's copy

/// Why a copy may not be freed yet, in plain words; None when everything in it is on GitHub.
/// Careful on purpose: anything it cannot be sure about counts as "not saved".
pub async fn unsaved_reason(repo_dir: &Path) -> Option<String> {
    const CANT: &str = "The copy could not be checked.";
    // Without its own .git, git would walk up to some other folder's repo and could look clean.
    if !repo_dir.join(".git").exists() {
        return Some(CANT.into());
    }
    if repo_dir.join(".gitmodules").exists() {
        return Some("It uses linked sub-projects, so it is kept.".into());
    }
    let run = |args: &'static [&'static str]| {
        let dir = repo_dir.to_path_buf();
        async move {
            let out = tokio::time::timeout(
                Duration::from_secs(20),
                tokio::process::Command::new("git")
                    .args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "status.showUntrackedFiles=all", "-c", "protocol.allow=never"])
                    .args(args)
                    .current_dir(dir)
                    .env_clear()
                    .env("PATH", std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into()))
                    .env("HOME", std::env::temp_dir())
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .stdin(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .kill_on_drop(true)
                    .output(),
            )
            .await
            .ok()?
            .ok()?;
            out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
        }
    };
    // Changes not saved, including new files and private files that git ignores.
    let Some(st) = run(&["status", "--porcelain", "--untracked-files=all", "--ignore-submodules=none", "--ignored"]).await else { return Some(CANT.into()) };
    for l in st.lines() {
        if let Some(f) = l.strip_prefix("!! ") {
            let name = f.trim_end_matches('/').rsplit('/').next().unwrap_or("");
            if name == ".env" || name.starts_with(".env.") {
                return Some("It holds a private settings file (.env) that is not on GitHub.".into());
            }
        } else if !l.is_empty() {
            return Some("It holds changes that are not saved yet.".into());
        }
    }
    // Saved work that GitHub does not have: every branch, a detached head, and the stash.
    match run(&["stash", "list"]).await {
        None => return Some(CANT.into()),
        Some(s) if !s.is_empty() => return Some("It holds work set aside that is not on GitHub.".into()),
        _ => {}
    }
    // The copy must have its GitHub remote.
    match run(&["remote"]).await {
        Some(r) if r.lines().any(|l| l == "origin") => {}
        _ => return Some("It is not linked to GitHub, so it is kept.".into()),
    }
    match run(&["log", "--all", "--not", "--remotes=origin", "--oneline", "-n", "1"]).await {
        None => Some(CANT.into()),
        Some(s) if !s.is_empty() => Some("It holds work that is not on GitHub yet.".into()),
        _ => None,
    }
}

/// Called by Remove project after its rows are gone. Frees the project's own folder when it is only on the server because of this
/// project (nobody else uses the repo) and everything in it is on GitHub. Returns what happened for the screen.
pub async fn free_copy(app: &App, p: &code::Project) -> Value {
    forget(&p.id);
    // Others still use this repo's one folder: leave it.
    if !p.repo.is_empty() && !code::projects_on_repo(app, &p.repo).is_empty() {
        return json!({ "copy": "kept", "why": "Another project uses the same copy." });
    }
    // A starter project has no GitHub copy to fall back on, so its folder is never deleted here.
    let Some((repo_dir, _)) = (if p.repo.is_empty() { None } else { code::repo_copy(app, &p.repo) }) else {
        return json!({ "copy": "kept", "why": if p.repo.is_empty() { "It has no copy on GitHub, so it stays on the server." } else { "There was no copy to free." } });
    };
    let folder = repo_dir.parent().map(Path::to_path_buf).unwrap_or_else(|| repo_dir.clone());
    // One at a time on this copy; look again right before deleting (a project may have been added meanwhile).
    let _one = super::code_hood::copy_lock(&repo_dir).await;
    if !code::projects_on_repo(app, &p.repo).is_empty() {
        return json!({ "copy": "kept", "why": "Another project uses the same copy." });
    }
    if let Some(why) = unsaved_reason(&repo_dir).await {
        return json!({ "copy": "kept", "why": why });
    }
    // Move it aside first, then delete off the async runtime; if anything fails the copy is put back / kept.
    let trash = folder.with_file_name(format!(".gone-{}", folder.file_name().and_then(|n| n.to_str()).unwrap_or("x")));
    let _ = std::fs::remove_dir_all(&trash);
    if std::fs::rename(&folder, &trash).is_err() {
        return json!({ "copy": "kept", "why": "The copy could not be freed." });
    }
    let freed = tokio::task::spawn_blocking(move || {
        let n = dir_bytes(&trash);
        let ok = std::fs::remove_dir_all(&trash).is_ok();
        (n, ok)
    })
    .await
    .unwrap_or((0, false));
    super::github::drop_copy_rows(app, &p.repo, repo_dir.parent().and_then(|d| d.file_name()).and_then(|n| n.to_str()).unwrap_or(""));
    if !freed.1 {
        return json!({ "copy": "kept", "why": "Part of the copy could not be removed." });
    }
    json!({ "copy": "freed", "freed_mb": freed.0 / (1024 * 1024) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guard_needs_ten_gigabytes() {
        assert!(guard_ok(10_240) && !guard_ok(10_239) && !guard_ok(0));
    }

    #[test]
    fn the_meter_is_ok_near_then_over() {
        assert_eq!(meter_state(0, 5120), "ok");
        assert_eq!(meter_state(4095, 5120), "ok");
        assert_eq!(meter_state(4096, 5120), "near");
        assert_eq!(meter_state(5119, 5120), "near");
        assert_eq!(meter_state(5120, 5120), "over");
        assert_eq!(meter_state(1, 0), "over");
    }

    #[test]
    fn a_folder_is_counted_without_following_links() {
        let d = std::env::temp_dir().join(format!("vc-space-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("a/one"), vec![0u8; 1000]).unwrap();
        std::fs::write(d.join("a/b/two"), vec![0u8; 500]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/", d.join("loop")).unwrap();
        let n = dir_bytes(&d);
        assert!((1500..1500 + 4096).contains(&n), "{n}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[tokio::test]
    async fn only_saved_work_may_be_freed() {
        let d = std::env::temp_dir().join(format!("vc-space-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (up, work) = (d.join("up.git"), d.join("work"));
        std::fs::create_dir_all(&work).unwrap();
        let sh = |dir: &Path, a: &[&str]| assert!(std::process::Command::new("git").args(a).current_dir(dir).env("GIT_CONFIG_GLOBAL", "/dev/null").status().unwrap().success(), "{a:?}");
        sh(&d, &["init", "-q", "--bare", "up.git"]);
        let _ = up;
        sh(&work, &["init", "-q", "-b", "main"]);
        sh(&work, &["config", "user.email", "t@t"]);
        sh(&work, &["config", "user.name", "t"]);
        std::fs::write(work.join("f"), "x").unwrap();
        sh(&work, &["add", "."]);
        sh(&work, &["commit", "-q", "-m", "one"]);
        sh(&work, &["remote", "add", "origin", d.join("up.git").to_str().unwrap()]);
        // Committed but not pushed.
        assert!(unsaved_reason(&work).await.unwrap().contains("not on GitHub"));
        sh(&work, &["push", "-q", "origin", "main"]);
        assert_eq!(unsaved_reason(&work).await, None);
        // Work set aside, a private file, a detached commit.
        std::fs::write(work.join("f"), "z").unwrap();
        sh(&work, &["stash", "-q"]);
        assert!(unsaved_reason(&work).await.unwrap().contains("set aside"));
        sh(&work, &["stash", "drop", "-q"]);
        assert_eq!(unsaved_reason(&work).await, None);
        std::fs::write(work.join(".gitignore"), ".env\n").unwrap();
        sh(&work, &["add", "."]);
        sh(&work, &["commit", "-q", "-m", "ignore"]);
        sh(&work, &["push", "-q", "origin", "main"]);
        std::fs::write(work.join(".env"), "KEY=1").unwrap();
        assert!(unsaved_reason(&work).await.unwrap().contains(".env"));
        std::fs::remove_file(work.join(".env")).unwrap();
        sh(&work, &["checkout", "-q", "--detach"]);
        std::fs::write(work.join("g"), "g").unwrap();
        sh(&work, &["add", "."]);
        sh(&work, &["commit", "-q", "-m", "loose"]);
        assert!(unsaved_reason(&work).await.unwrap().contains("not on GitHub"));
        sh(&work, &["checkout", "-q", "main"]);
        // Changed but not committed.
        std::fs::write(work.join("f"), "y").unwrap();
        assert!(unsaved_reason(&work).await.unwrap().contains("not saved"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
