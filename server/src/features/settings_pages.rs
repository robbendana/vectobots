//! Settings pages: General, Computer, Logins.
//! Owned by WP9. See megabots-master-spec.md, Part 2.
//!
//! Routes (all under /api, user only for writes):
//! - `PUT /general`: validates name, time zone and quiet hours, then stores them with `settings::set`.
//! - `GET /computer`, `POST /computer/cleanup`, `POST /computer/screens/{bot}/restart`.
//! - `GET /logins`, `DELETE /logins/{name}`: names and sites only, never a password.

use super::{activity, settings, user_only, AppState, Caller, Feature};
use crate::runner::App;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::{delete, get, post, put};
use axum::{Extension, Json, Router};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::process::Command;

pub struct F;

/// Time zones the General tab offers. The server accepts only these.
pub const ZONES: &[&str] = &[
    "America/Mexico_City", "America/New_York", "America/Chicago", "America/Denver", "America/Los_Angeles", "America/Bogota",
    "America/Sao_Paulo", "America/Argentina/Buenos_Aires", "America/Toronto", "Europe/London", "Europe/Madrid", "Europe/Paris",
    "Europe/Berlin", "Europe/Lisbon", "Africa/Cairo", "Asia/Dubai", "Asia/Kolkata", "Asia/Singapore", "Asia/Tokyo", "Australia/Sydney",
    "Pacific/Auckland", "UTC",
];

const LOW_DISK_PERCENT: f64 = 10.0;
const LOW_DISK_FREE_MB: u64 = 10 * 1024;
const CLEANUP_DAYS: u64 = 7;
const LIST_CAP: usize = 200;
/// "About me" length, and the biggest profile photo the server stores (the web app shrinks it to about 256 px first).
pub const ABOUT_MAX: usize = 500;
const PHOTO_MAX: usize = 400 * 1024;

impl Feature for F {
    fn name(&self) -> &'static str {
        "settings_pages"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/general", put(put_general))
            .route("/profile/photo", get(get_photo).put(put_photo).delete(delete_photo).layer(DefaultBodyLimit::max(PHOTO_MAX + 4096)))
            .route("/computer", get(computer))
            .route("/computer/cleanup", post(cleanup_route))
            .route("/computer/screens/{id}/restart", post(restart_screen))
            .route("/logins", get(list_logins))
            .route("/logins/{name}", delete(remove_login))
    }
    fn on_start(&self, app: &Arc<App>) {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                warn_if_low(&app).await;
                tokio::time::sleep(Duration::from_secs(30 * 60)).await;
            }
        });
    }
}

// ---------------------------------------------------------------- General

/// "HH:MM", 24 hours.
pub fn valid_time(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && [0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit())
        && s[..2].parse::<u8>().is_ok_and(|h| h < 24)
        && s[3..].parse::<u8>().is_ok_and(|m| m < 60)
}

/// Checks the General form. Returns the settings to store, or a plain-words error.
pub fn check_general(v: &Value) -> Result<Vec<(&'static str, String)>, String> {
    let mut out = Vec::new();
    if let Some(n) = v.get("user_name") {
        let n = n.as_str().unwrap_or("").trim();
        if n.is_empty() || n.chars().count() > 60 || n.chars().any(char::is_control) {
            return Err("Enter a name of up to 60 characters".into());
        }
        out.push(("user_name", n.to_string()));
    }
    if let Some(z) = v.get("timezone") {
        let z = z.as_str().unwrap_or("");
        if !ZONES.contains(&z) {
            return Err("Pick a time zone from the list".into());
        }
        out.push(("timezone", z.to_string()));
    }
    if let Some(a) = v.get("user_about") {
        let a = a.as_str().unwrap_or("").trim();
        if a.chars().count() > ABOUT_MAX || a.chars().any(|c| c.is_control() && c != '\n') {
            return Err(format!("Keep \"about me\" to {ABOUT_MAX} characters"));
        }
        out.push(("user_about", a.to_string()));
    }
    for k in ["quiet_start", "quiet_end"] {
        if let Some(t) = v.get(k) {
            let t = t.as_str().unwrap_or("");
            if !valid_time(t) {
                return Err("Quiet hours need a time like 22:00".into());
            }
            out.push((if k == "quiet_start" { "quiet_start" } else { "quiet_end" }, t.to_string()));
        }
    }
    if out.is_empty() {
        return Err("Nothing to save".into());
    }
    Ok(out)
}

async fn put_general(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    let items = check_general(&v).map_err(crate::bad)?;
    for (k, val) in &items {
        settings::set(&app, k, val);
    }
    app.send(json!({ "type": "settings" }));
    Ok(Json(Value::Object(settings::all(&app))))
}

// ---------------------------------------------------------------- Profile photo

fn photo_path(app: &App) -> PathBuf {
    app.cfg.data_dir.join("profile").join("photo")
}

/// The image type from its first bytes, or None when it is not a picture the browser can show.
pub fn photo_type(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("image/png")
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Who the owner is, for the web app: name, "about me", and the photo's version (None without a photo).
pub fn me_view(app: &App) -> Value {
    let name = settings::get(app, "user_name").filter(|n| !n.is_empty()).unwrap_or_else(|| std::env::var("USER_NAME").unwrap_or_else(|_| "You".into()));
    let photo = if photo_path(app).exists() { settings::get(app, "user_photo_v").filter(|v| !v.is_empty()) } else { None };
    json!({ "name": name, "about": settings::get(app, "user_about").unwrap_or_default(), "photo": photo })
}

async fn get_photo(State(app): State<AppState>) -> Result<Response, crate::ApiError> {
    let bytes = std::fs::read(photo_path(&app)).map_err(|_| crate::not_found("Photo"))?;
    let ty = photo_type(&bytes).unwrap_or("application/octet-stream");
    Ok(Response::builder().status(StatusCode::OK).header(header::CONTENT_TYPE, ty).header(header::CACHE_CONTROL, "private, max-age=86400")
        .body(axum::body::Body::from(bytes)).unwrap())
}

async fn put_photo(State(app): State<AppState>, Extension(caller): Extension<Caller>, body: Bytes) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    if body.is_empty() || body.len() > PHOTO_MAX {
        return Err(crate::bad("Pick a smaller picture"));
    }
    if photo_type(&body).is_none() {
        return Err(crate::bad("Pick a JPG, PNG or WebP picture"));
    }
    let path = photo_path(&app);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|_| crate::bad("Could not save the picture"))?;
    std::fs::write(&path, &body).map_err(|_| crate::bad("Could not save the picture"))?;
    settings::set(&app, "user_photo_v", &crate::db::now().to_string());
    app.send(json!({ "type": "settings" }));
    Ok(Json(me_view(&app)))
}

async fn delete_photo(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    let _ = std::fs::remove_file(photo_path(&app));
    settings::set(&app, "user_photo_v", "");
    app.send(json!({ "type": "settings" }));
    Ok(Json(me_view(&app)))
}

// ---------------------------------------------------------------- Computer

#[derive(Debug, PartialEq)]
pub struct Df {
    pub total_kb: u64,
    pub avail_kb: u64,
}

/// Reads the last line of `df -P -k` output.
pub fn parse_df(out: &str) -> Option<Df> {
    let line = out.lines().rfind(|l| !l.trim().is_empty())?;
    let f: Vec<&str> = line.split_whitespace().collect();
    if f.len() < 6 {
        return None;
    }
    let total_kb = f[1].parse().ok()?;
    let avail_kb = f[3].parse().ok()?;
    (total_kb > 0).then_some(Df { total_kb, avail_kb })
}

async fn run_out(cmd: &mut Command, secs: u64) -> Option<String> {
    let out = tokio::time::timeout(Duration::from_secs(secs), cmd.stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).output()).await.ok()?.ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

async fn disk(label: &str, dir: &Path) -> Value {
    let df = run_out(Command::new("df").args(["-P", "-k"]).arg(dir), 10).await.and_then(|s| parse_df(&s));
    let du = run_out(Command::new("du").args(["-s", "-k", "-P"]).arg(dir), 20)
        .await
        .and_then(|s| s.split_whitespace().next().and_then(|n| n.parse::<u64>().ok()));
    let free_percent = df.as_ref().map(|d| (d.avail_kb as f64 * 1000.0 / d.total_kb as f64).round() / 10.0);
    json!({
        "label": label, "path": dir.display().to_string(),
        "used_bytes": du.map(|k| k * 1024),
        "total_bytes": df.as_ref().map(|d| d.total_kb * 1024),
        "free_bytes": df.as_ref().map(|d| d.avail_kb * 1024),
        "free_percent": free_percent,
        "low": free_percent.is_some_and(|p| p < LOW_DISK_PERCENT) || df.as_ref().is_some_and(|d| d.avail_kb / 1024 < LOW_DISK_FREE_MB),
    })
}

async fn screens_view(app: &App) -> Value {
    let Some(screens) = &app.screens else { return json!({ "on": false, "bots": [] }) };
    let mut bots = Vec::new();
    for b in app.db.bots().into_iter().filter(|b| !b.hidden) {
        let running = screens.current(&b.id).await.is_some();
        bots.push(json!({ "id": b.id, "name": b.name, "status": if running { "running" } else { "stopped" }, "working": app.is_running(&b.id) }));
    }
    json!({ "on": true, "bots": bots })
}

async fn computer(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    let (data, work) = tokio::join!(disk("App data", &app.cfg.data_dir), disk("Workspace", &app.cfg.workspace));
    Ok(Json(json!({ "disks": [data, work], "low_percent": LOW_DISK_PERCENT, "screens": screens_view(&app).await })))
}

/// Posts one activity line a day while a disk is low.
async fn warn_if_low(app: &Arc<App>) {
    let (data, work) = tokio::join!(disk("App data", &app.cfg.data_dir), disk("Workspace", &app.cfg.workspace));
    let Some(low) = [data, work].into_iter().find(|d| d["low"] == true) else { return };
    let today = crate::db::now() / 86_400_000;
    if settings::get(app, "disk_warned_day").and_then(|d| d.parse::<i64>().ok()) == Some(today) {
        return;
    }
    settings::set(app, "disk_warned_day", &today.to_string());
    let text = format!("Disk space is low: {}% free ({}). Clean up temp files in Settings, Computer.", low["free_percent"], low["label"].as_str().unwrap_or("disk"));
    activity::log(app, None, "control", &text, None, None);
    super::waiting::add_alert(app, "Disk space is low", &text);
}

#[derive(Default, Debug)]
pub struct Cleanup {
    pub removed: Vec<(String, u64)>,
    pub refused: Vec<String>,
    pub freed: u64,
}

/// Finds (and unless `dry_run` deletes) files older than `max_age` under `workspace/tmp` and
/// every `Downloads` folder in the workspace. Symlinks are never followed; a link whose target
/// leaves the workspace is refused and left alone.
pub fn cleanup(workspace: &Path, max_age: Duration, dry_run: bool) -> Cleanup {
    let mut out = Cleanup::default();
    let Ok(root) = workspace.canonicalize() else { return out };
    let now = SystemTime::now();
    let mut roots: Vec<PathBuf> = Vec::new();
    let tmp = root.join("tmp");
    if tmp.symlink_metadata().is_ok_and(|m| m.file_type().is_symlink()) {
        out.refused.push("tmp (a link, skipped)".into());
    } else if tmp.is_dir() {
        roots.push(tmp);
    }
    find_downloads(&root, &root, 0, &mut roots);
    for r in roots {
        sweep(&root, &r, now, max_age, dry_run, &mut out);
    }
    out
}

fn find_downloads(root: &Path, dir: &Path, depth: u8, found: &mut Vec<PathBuf>) {
    if depth > 5 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let Ok(t) = e.file_type() else { continue };
        if !t.is_dir() {
            continue; // symlinked folders are not followed
        }
        let p = e.path();
        if e.file_name() == "Downloads" {
            found.push(p);
        } else if p != root.join("tmp") {
            find_downloads(root, &p, depth + 1, found);
        }
    }
}

fn rel(root: &Path, p: &Path) -> String {
    p.strip_prefix(root).unwrap_or(p).display().to_string()
}

fn sweep(root: &Path, dir: &Path, now: SystemTime, max_age: Duration, dry_run: bool, out: &mut Cleanup) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(meta) = p.symlink_metadata() else { continue };
        let ft = meta.file_type();
        if ft.is_symlink() {
            // Only ever remove the link itself, and only if it stays inside the workspace.
            match p.canonicalize() {
                Ok(t) if t.starts_with(root) => {}
                _ => {
                    out.refused.push(format!("{} (link leaves the workspace)", rel(root, &p)));
                    continue;
                }
            }
        } else if ft.is_dir() {
            sweep(root, &p, now, max_age, dry_run, out);
            if !dry_run {
                let _ = std::fs::remove_dir(&p); // only succeeds when empty
            }
            continue;
        }
        let old = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).is_some_and(|age| age >= max_age);
        if !old {
            continue;
        }
        let size = if ft.is_symlink() { 0 } else { meta.len() };
        if dry_run || std::fs::remove_file(&p).is_ok() {
            out.freed += size;
            out.removed.push((rel(root, &p), size));
        }
    }
}

async fn cleanup_route(State(app): State<AppState>, Extension(caller): Extension<Caller>, body: Option<Json<Value>>) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    let dry = body.is_some_and(|b| b.0["dry_run"] == true);
    let ws = app.cfg.workspace.clone();
    let r = tokio::task::spawn_blocking(move || cleanup(&ws, Duration::from_secs(CLEANUP_DAYS * 86_400), dry)).await.map_err(|_| crate::bad("Cleanup failed"))?;
    if !dry && !r.removed.is_empty() {
        activity::log(&app, None, "control", &format!("Cleaned up {} old temp files ({}).", r.removed.len(), human(r.freed)), None, None);
    }
    Ok(Json(json!({
        "dry_run": dry, "count": r.removed.len(), "freed_bytes": r.freed, "refused": r.refused,
        "removed": r.removed.iter().take(LIST_CAP).map(|(p, s)| json!({ "path": p, "bytes": s })).collect::<Vec<_>>(),
    })))
}

fn human(b: u64) -> String {
    match b {
        0..=1023 => format!("{b} B"),
        1024..=1_048_575 => format!("{:.1} KB", b as f64 / 1024.0),
        1_048_576..=1_073_741_823 => format!("{:.1} MB", b as f64 / 1_048_576.0),
        _ => format!("{:.1} GB", b as f64 / 1_073_741_824.0),
    }
}

async fn restart_screen(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    super::membership::require(&app, "screen")?; // a restarted screen is a Pro screen
    let screens = app.screens.as_ref().ok_or_else(|| crate::bad("Screens are off on this server"))?;
    let bot = app.db.bot(&id).ok_or_else(|| crate::bad("Unknown Bot"))?;
    screens.remove(&id).await;
    let started = screens.ensure(&id, &bot.name, |b| app.is_running(b)).await.is_some();
    activity::log(&app, Some(&id), "control", &format!("The screen for {} was restarted.", bot.name), None, None);
    if !started {
        return Err(crate::bad("The screen was stopped but couldn't start again"));
    }
    Ok(Json(screens_view(&app).await))
}

// ---------------------------------------------------------------- Logins

/// Names and sites from `agent-browser auth list`. Anything else in the output is dropped,
/// so a password could never get through even if the tool printed one.
pub fn parse_logins(out: &str) -> Vec<(String, String)> {
    fn site(s: &str) -> String {
        if s.contains("://") { crate::vault::host(s) } else { s.to_string() }
    }
    if let Ok(v) = serde_json::from_str::<Value>(out) {
        let list = [&v, &v["data"], &v["data"]["profiles"], &v["profiles"], &v["logins"]].into_iter().find_map(|x| x.as_array());
        return list
            .map(|a| {
                a.iter()
                    .filter_map(|i| {
                        let name = i["name"].as_str()?.to_string();
                        let url = ["url", "site", "domain", "host"].iter().find_map(|k| i[*k].as_str()).unwrap_or("");
                        Some((name, site(url)))
                    })
                    .collect()
            })
            .unwrap_or_default();
    }
    out.lines()
        .filter_map(|l| {
            let t: Vec<&str> = l.split_whitespace().collect();
            let name = *t.first()?;
            let url = t.iter().skip(1).find(|w| w.contains("://") || w.contains('.'))?;
            (name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))).then(|| (name.to_string(), site(url.trim_matches(['(', ')', ',']))))
        })
        .collect()
}

pub fn logins_json(list: &[(String, String)], available: bool) -> Value {
    json!({ "available": available, "logins": list.iter().map(|(n, s)| json!({ "name": n, "site": s })).collect::<Vec<_>>() })
}

async fn auth_cmd(args: &[&str]) -> Option<String> {
    if !crate::screen::on_path("agent-browser") {
        return None;
    }
    run_out(Command::new("agent-browser").args(args), 20).await
}

async fn list_logins(Extension(caller): Extension<Caller>) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    if !crate::screen::on_path("agent-browser") {
        return Ok(Json(logins_json(&[], false)));
    }
    let out = match auth_cmd(&["auth", "list", "--json"]).await {
        Some(o) => o,
        None => auth_cmd(&["auth", "list"]).await.unwrap_or_default(),
    };
    Ok(Json(logins_json(&parse_logins(&out), true)))
}

async fn remove_login(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(name): UrlPath<String>) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    if name.is_empty() || crate::vault::slug(&name) != name {
        return Err(crate::bad("That isn't a saved login name"));
    }
    if auth_cmd(&["auth", "delete", &name]).await.is_none() {
        return Err(crate::bad("Couldn't remove that login"));
    }
    activity::log(&app, None, "control", &format!("Removed the saved login \"{name}\"."), None, None);
    Ok(Json(json!({ "removed": name })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_validation() {
        assert!(check_general(&json!({ "user_name": "Rob", "timezone": "Europe/Madrid", "quiet_start": "22:00", "quiet_end": "07:30" })).is_ok());
        assert!(check_general(&json!({ "user_name": "  " })).is_err());
        assert!(check_general(&json!({ "timezone": "Mars/Base" })).is_err());
        assert!(check_general(&json!({ "quiet_start": "25:00" })).is_err());
        assert!(check_general(&json!({ "quiet_end": "7:30" })).is_err());
        assert!(check_general(&json!({})).is_err());
        assert!(check_general(&json!({ "user_about": "Coach in Mexico City" })).is_ok());
        assert!(check_general(&json!({ "user_about": "x".repeat(ABOUT_MAX + 1) })).is_err());
    }

    #[test]
    fn photo_types() {
        assert_eq!(photo_type(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(photo_type(&[0x89, b'P', b'N', b'G', 1]), Some("image/png"));
        assert_eq!(photo_type(b"RIFF1234WEBPxx"), Some("image/webp"));
        assert_eq!(photo_type(b"<svg onload=alert(1)>"), None);
        assert!(valid_time("00:00") && valid_time("23:59") && !valid_time("23:60") && !valid_time("ab:cd"));
    }

    #[test]
    fn df_parse() {
        let out = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/vda1 1000000 400000 600000 40% /\n";
        assert_eq!(parse_df(out), Some(Df { total_kb: 1_000_000, avail_kb: 600_000 }));
        assert_eq!(parse_df("garbage"), None);
        assert_eq!(parse_df(""), None);
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mb-wp9-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn old(p: &Path) {
        let f = std::fs::File::options().write(true).open(p).unwrap();
        f.set_modified(SystemTime::now() - Duration::from_secs(10 * 86_400)).unwrap();
    }

    #[test]
    fn cleanup_removes_old_files_only() {
        let ws = scratch("clean");
        std::fs::create_dir_all(ws.join("tmp/sub")).unwrap();
        std::fs::create_dir_all(ws.join("bot/Downloads")).unwrap();
        std::fs::create_dir_all(ws.join("bot/docs")).unwrap();
        for (p, is_old) in [("tmp/a.txt", true), ("tmp/sub/b.txt", true), ("tmp/new.txt", false), ("bot/Downloads/c.zip", true), ("bot/docs/keep.txt", true)] {
            std::fs::write(ws.join(p), "hello").unwrap();
            if is_old {
                old(&ws.join(p));
            }
        }
        let dry = cleanup(&ws, Duration::from_secs(7 * 86_400), true);
        assert_eq!(dry.removed.len(), 3);
        assert!(ws.join("tmp/a.txt").exists());
        let r = cleanup(&ws, Duration::from_secs(7 * 86_400), false);
        let mut names: Vec<_> = r.removed.iter().map(|(p, _)| p.clone()).collect();
        names.sort();
        assert_eq!(names, ["bot/Downloads/c.zip", "tmp/a.txt", "tmp/sub/b.txt"]);
        assert_eq!(r.freed, 15);
        assert!(ws.join("tmp/new.txt").exists() && ws.join("bot/docs/keep.txt").exists());
        assert!(!ws.join("tmp/sub").exists());
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn cleanup_refuses_links_that_leave_the_workspace() {
        let ws = scratch("links");
        let outside = scratch("outside");
        std::fs::create_dir_all(ws.join("tmp")).unwrap();
        std::fs::write(outside.join("secret.txt"), "x").unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), ws.join("tmp/link.txt")).unwrap();
        std::os::unix::fs::symlink(&outside, ws.join("tmp/dirlink")).unwrap();
        let r = cleanup(&ws, Duration::ZERO, false);
        assert!(r.removed.is_empty());
        assert_eq!(r.refused.len(), 2);
        assert!(outside.join("secret.txt").exists());
        // A whole tmp folder that is a link out is refused too.
        let ws2 = scratch("links2");
        std::os::unix::fs::symlink(&outside, ws2.join("tmp")).unwrap();
        let r = cleanup(&ws2, Duration::ZERO, false);
        assert!(r.removed.is_empty() && !r.refused.is_empty());
        assert!(outside.join("secret.txt").exists());
        for d in [ws, ws2, outside] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn logins_never_carry_a_password() {
        let json_out = r#"{"success":true,"data":{"profiles":[{"name":"bank","url":"https://login.example.com/x","username":"rob","password":"hunter2","createdAt":"now"}]}}"#;
        let list = parse_logins(json_out);
        assert_eq!(list, vec![("bank".to_string(), "login.example.com".to_string())]);
        let body = logins_json(&list, true).to_string();
        assert!(!body.contains("password") && !body.contains("hunter2") && !body.contains("rob"));
        let text = parse_logins("Saved logins:\nbank  https://login.example.com/x  (rob)\n");
        assert_eq!(text, vec![("bank".to_string(), "login.example.com".to_string())]);
        assert!(parse_logins("").is_empty());
        assert!(parse_logins("No saved logins").is_empty());
    }
}

#[cfg(all(test, feature = "saas"))]
#[path = "limits/screen_restart.rs"]
mod limits_tests;
