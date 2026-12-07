//! Files: upload into chat, Bot files, downloads, Library.
//! Owned by WP10. See megabots-master-spec.md, Part 2.
//!
//! - `POST /api/bots/{id}/files`: the user uploads one file (raw body, `X-Filename` header, URL-encoded).
//! - `POST /api/files/share`: a Bot registers a file it made (`botctl share`).
//! - `GET /api/files`: list (filters `bot`, `kind`, `q`). `GET /api/files/{id}`: download.

use super::{activity, from_bot, user_only, AppState, Caller, Feature};
use crate::db::{now, BotPatch};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::{routing, Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Component, Path as FsPath, PathBuf};

pub struct F;

/// Biggest page (.html) the Library draws.
pub const MAX_UPLOAD: usize = 25 * 1024 * 1024;
/// Biggest upload from the user, any kind of file (a screen recording of a bug, a big zip). It is streamed to disk, never held in memory.
pub const MAX_VIDEO: u64 = 500 * 1024 * 1024;
/// From this size the Bot offers to delete the file after use, so the server's room is not eaten quietly.
pub const BIG_FILE: u64 = 50 * 1024 * 1024;
/// Free space that must stay on the disk after a video is saved.
const DISK_KEEP: u64 = 1024 * 1024 * 1024;
/// Biggest file a Bot can share (it is read into memory when downloaded).
pub const MAX_SHARE: u64 = 100 * 1024 * 1024;

impl Feature for F {
    fn name(&self) -> &'static str {
        "files"
    }
    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS files (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               bot_id TEXT NOT NULL,
               path TEXT NOT NULL,
               name TEXT NOT NULL,
               size INTEGER NOT NULL,
               mime TEXT NOT NULL,
               source TEXT NOT NULL,
               message_id INTEGER,
               at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS files_bot ON files (bot_id, at);",
        )
        .unwrap();
        // Trash: set when the user deletes a file. Fails harmlessly when the column is already there.
        let _ = c.execute("ALTER TABLE files ADD COLUMN deleted_at INTEGER", []);
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/bots/{id}/files", routing::post(upload).layer(DefaultBodyLimit::max(MAX_VIDEO as usize + 64 * 1024)))
            .route("/groups/{id}/files", routing::post(upload_group).layer(DefaultBodyLimit::max(MAX_VIDEO as usize + 64 * 1024)))
            .route("/huddles/{id}/files", routing::post(upload_huddle).layer(DefaultBodyLimit::max(MAX_VIDEO as usize + 64 * 1024)))
            .route("/rooms/{id}/files", routing::post(upload_sprint).layer(DefaultBodyLimit::max(MAX_VIDEO as usize + 64 * 1024)))
            .route("/files/share", routing::post(share))
            .route("/files", routing::get(list))
            .route("/files/links", routing::post(path_links))
            .route("/files/open", routing::get(open_path))
            .route("/files/{id}", routing::get(download).delete(delete_file))
            .route("/files/{id}/page", routing::get(web_page))
            .route("/files/{id}/restore", routing::post(restore_file))
    }
    fn on_start(&self, app: &std::sync::Arc<App>) {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                let (data, ws) = (app.cfg.data_dir.clone(), app.cfg.workspace.clone());
                let n = app.db.with(|c| purge(c, &data, &ws, now()));
                if n > 0 {
                    app.send(json!({ "type": "files" }));
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    fn prompt(&self, _app: &App, _bot: &crate::db::Bot) -> Option<String> {
        Some(
            "## Files\n\
             Attached files live in `inbox/`; read non-text files (audio, PDF, docs, sheets, zip, video) with `botctl look <path>` and share output files with `botctl share <path> \"caption\"`. Never share secrets.\n"
                .into(),
        )
    }
}

// ---- Pure helpers (unit tested) ----

/// A safe file name: no folders, no control characters, no leading dots, at most 100 characters.
pub fn sanitize_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let mut s: String = last
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ' | '(' | ')') { c } else { '_' })
        .collect();
    s = s.trim().trim_start_matches('.').trim().to_string();
    if s.chars().count() > 100 {
        let (stem, ext) = match s.rfind('.') {
            Some(i) if s[i..].chars().count() <= 12 => (s[..i].to_string(), s[i..].to_string()),
            _ => (s.clone(), String::new()),
        };
        let keep = 100usize.saturating_sub(ext.chars().count());
        s = format!("{}{}", stem.chars().take(keep).collect::<String>(), ext);
    }
    if s.is_empty() { "file".into() } else { s }
}

/// Decodes `%XX` escapes (the web app sends the name with `encodeURIComponent`).
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn is_secret_name(n: &str) -> bool {
    let n = n.to_lowercase();
    matches!(
        n.as_str(),
        ".agent-browser" | ".encryption-key" | "credstore" | "shared-logins.json" | ".ssh" | ".claude" | ".claude.json" | ".netrc" | ".git-credentials" | "id_rsa" | "id_ed25519" | ".env"
    ) || n.starts_with(".env.")
        || n.starts_with("app.sqlite")
        || n.starts_with("passwords.sqlite")
        || n.starts_with("github.sqlite")
        || n == "vault_key"
}

fn has_secret(p: &FsPath) -> bool {
    p.components().any(|c| matches!(c, Component::Normal(n) if is_secret_name(&n.to_string_lossy())))
}

/// Checks a path a Bot wants to share. It must exist, be a plain file inside the workspace
/// (after following links), outside the data folder, and not be a secret. Returns the real
/// path and the path relative to the workspace.
pub fn resolve_shareable(workspace: &FsPath, data_dir: &FsPath, input: &str) -> Result<(PathBuf, String), String> {
    let input = input.trim();
    if input.is_empty() || input.len() > 1024 || input.contains('\0') {
        return Err("Give the path of one file".into());
    }
    let raw = FsPath::new(input);
    if has_secret(raw) {
        return Err("That file holds secrets, so it can't be shared".into());
    }
    let full = if raw.is_absolute() { raw.to_path_buf() } else { workspace.join(raw) };
    let real = full.canonicalize().map_err(|_| "File not found".to_string())?;
    let ws = workspace.canonicalize().map_err(|_| "The working folder is missing".to_string())?;
    let rel = real.strip_prefix(&ws).map_err(|_| "That file is outside your working folder, so it can't be shared".to_string())?.to_path_buf();
    if data_dir.canonicalize().is_ok_and(|d| real.starts_with(d)) || has_secret(&rel) {
        return Err("That file holds secrets, so it can't be shared".into());
    }
    if !real.is_file() {
        return Err("That is not a file".into());
    }
    Ok((real, rel.to_string_lossy().into_owned()))
}

/// Content type by extension. Never trusts what the sender claims.
pub fn mime_for(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "md" => "text/markdown",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "json" => "application/json",
        "html" | "htm" => "text/html",
        "xml" => "application/xml",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "zip" => "application/zip",
        "mp3" => "audio/mpeg",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "ogg" => "audio/ogg",
        "aac" => "audio/aac",
        _ => "application/octet-stream",
    }
}

/// Library type: image, pdf, doc, sheet or other.
pub fn kind_for(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => "image",
        "pdf" => "pdf",
        "doc" | "docx" | "txt" | "md" | "rtf" | "odt" | "pages" | "ppt" | "pptx" => "doc",
        "xls" | "xlsx" | "csv" | "tsv" | "ods" | "numbers" => "sheet",
        _ => "other",
    }
}

/// Only these are shown inside the browser. Everything else (HTML, SVG, scripts) downloads.
fn inline_ok(mime: &str) -> bool {
    matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "application/pdf")
}

/// The type sent with a download. Anything a browser could run (HTML, SVG, XML) goes out as plain bytes.
fn served_type(mime: &str) -> &str {
    if mime.contains("html") || mime.contains("xml") || mime.contains("javascript") { "application/octet-stream" } else { mime }
}

const HEAD_BYTES: u64 = 2048;

/// "bytes=a-b", "bytes=a-" or "bytes=-n" for a file of `total` bytes. None = send the whole file.
fn parse_range(v: &str, total: u64) -> Option<(u64, u64)> {
    let spec = v.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || total == 0 {
        return None;
    }
    let (a, b) = spec.split_once('-')?;
    let (start, end) = if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        (total.saturating_sub(n.min(total)), total - 1)
    } else {
        let start: u64 = a.parse().ok()?;
        let end = if b.is_empty() { total - 1 } else { b.parse::<u64>().ok()?.min(total - 1) };
        (start, end)
    };
    (start <= end && start < total).then_some((start, end))
}

/// Types whose first lines can be shown as a Library preview.
fn text_like(mime: &str) -> bool {
    mime.starts_with("text/") && !mime.contains("html") || matches!(mime, "application/json")
}

fn disposition(inline: bool, name: &str) -> String {
    let ascii: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') { c } else { '_' }).collect();
    let mut enc = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_') {
            enc.push(b as char);
        } else {
            enc.push_str(&format!("%{b:02X}"));
        }
    }
    format!("{}; filename=\"{ascii}\"; filename*=UTF-8''{enc}", if inline { "inline" } else { "attachment" })
}

fn human_size(n: u64) -> String {
    let n = n as f64;
    if n < 1024.0 {
        format!("{n} B")
    } else if n < 1024.0 * 1024.0 {
        format!("{:.0} KB", n / 1024.0)
    } else {
        format!("{:.1} MB", n / 1024.0 / 1024.0)
    }
}

// ---- Database ----

struct Row {
    id: i64,
    bot_id: String,
    path: String,
    name: String,
    size: i64,
    mime: String,
    source: String,
    message_id: Option<i64>,
    at: i64,
    deleted_at: Option<i64>,
}

impl Row {
    fn json(&self) -> Value {
        let mut j = json!({
            "id": self.id, "botId": self.bot_id, "path": self.path, "name": self.name, "size": self.size, "mime": self.mime,
            "source": self.source, "messageId": self.message_id, "at": self.at, "kind": kind_for(&self.name), "inline": inline_ok(&self.mime),
        });
        if let Some(d) = self.deleted_at {
            j["deletedAt"] = json!(d);
            j["purgeAt"] = json!(d + TRASH_MS);
        }
        j
    }
}

fn row(r: &rusqlite::Row) -> rusqlite::Result<Row> {
    Ok(Row { id: r.get(0)?, bot_id: r.get(1)?, path: r.get(2)?, name: r.get(3)?, size: r.get(4)?, mime: r.get(5)?, source: r.get(6)?, message_id: r.get(7)?, at: r.get(8)?, deleted_at: r.get(9)? })
}

const COLS: &str = "id, bot_id, path, name, size, mime, source, message_id, at, deleted_at";

/// How long a deleted file stays in the Trash: 30 days.
pub const TRASH_MS: i64 = 30 * 24 * 3600 * 1000;

/// Permanently removes files deleted more than 30 days before `now_ms`: the rows, and the bytes only when
/// they live inside the data folder. A Bot's working folder is never touched. Returns how many rows went.
pub fn purge(c: &Connection, data_dir: &FsPath, workspace: &FsPath, now_ms: i64) -> usize {
    let old: Vec<(i64, String)> = {
        let mut st = c.prepare("SELECT id, path FROM files WHERE deleted_at IS NOT NULL AND deleted_at < ?").unwrap();
        st.query_map([now_ms - TRASH_MS], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect()
    };
    let data = data_dir.canonicalize().ok();
    for (id, path) in &old {
        let full = if FsPath::new(path).is_absolute() { PathBuf::from(path) } else { workspace.join(path) };
        // Only a plain file (not a link) whose real location is inside the data folder and outside the workspace.
        let plain = std::fs::symlink_metadata(&full).is_ok_and(|m| m.is_file());
        if plain
            && let (Some(d), Ok(real)) = (&data, full.canonicalize())
            && real.starts_with(d)
        {
            let _ = std::fs::remove_file(real);
        }
        let _ = c.execute("DELETE FROM files WHERE id = ?", [id]);
    }
    old.len()
}

#[allow(clippy::too_many_arguments)]
fn insert(app: &App, bot_id: &str, path: &str, name: &str, size: u64, mime: &str, source: &str, message_id: i64) -> i64 {
    let id = app.db.with(|c| {
        c.execute(
            "INSERT INTO files (bot_id, path, name, size, mime, source, message_id, at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![bot_id, path, name, size as i64, mime, source, message_id, now()],
        )
        .unwrap();
        c.last_insert_rowid()
    });
    app.send(json!({ "type": "files", "botId": bot_id, "id": id }));
    id
}

// ---- Handlers ----

fn put_err(e: impl std::fmt::Display) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("Couldn't save the file: {e}"))
}

/// A video the Bots can be shown (a screen recording).
pub fn is_video(name: &str) -> bool {
    mime_for(name).starts_with("video/")
}

/// The biggest size an upload may have: 500 MB, for every kind of file.
pub fn limit_for(_name: &str) -> u64 {
    MAX_VIDEO
}

fn too_big(name: &str) -> ApiError {
    let msg = if is_video(name) { "That video is over 500 MB. Trim it or record a shorter one." } else { "That file is over 500 MB" };
    ApiError(StatusCode::PAYLOAD_TOO_LARGE, msg.into())
}

/// The sentence a Bot is given for a big file: say how big it is and offer to delete it after use. Empty for a small file.
fn big_note(size: u64) -> String {
    if size < BIG_FILE {
        return String::new();
    }
    format!(" This file takes {} on the server. Tell me that, and offer to delete it with one tap once we are done, to save room.", human_size(size))
}

/// Free bytes on the disk that holds `dir` (None when it can't be told).
fn free_bytes(dir: &FsPath) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let mut d = dir;
    while !d.exists() {
        d = d.parent()?;
    }
    let c = std::ffi::CString::new(d.as_os_str().as_bytes()).ok()?;
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(c.as_ptr(), &mut st) } == 0).then(|| st.f_bavail as u64 * st.f_frsize as u64)
}

/// Streams an uploaded body into `dir` (under the workspace) as `<date>-<name>`, never over another file. The body is written
/// to disk piece by piece (memory stays small for any size), stops at the limit for this kind of file, and leaves nothing
/// behind when it fails. Returns the saved name and the size.
async fn save_stream(app: &App, dir: &FsPath, name: &str, headers: &axum::http::HeaderMap, body: Body) -> Result<(String, u64), ApiError> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    let limit = limit_for(name);
    let declared = headers.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > limit + 64 * 1024) {
        return Err(too_big(name));
    }
    let abs_dir = app.cfg.workspace.join(dir);
    tokio::fs::create_dir_all(&abs_dir).await.map_err(put_err)?;
    if let Some(free) = free_bytes(&abs_dir) {
        let need = declared.unwrap_or(0);
        if free < need + DISK_KEEP {
            return Err(ApiError(StatusCode::INSUFFICIENT_STORAGE, "There is not enough room on the server for that file.".into()));
        }
    }
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let (mut n, mut file_name) = (1, format!("{date}-{name}"));
    let (mut f, path) = loop {
        let path = abs_dir.join(&file_name);
        match tokio::fs::OpenOptions::new().write(true).create_new(true).open(&path).await {
            Ok(f) => break (f, path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 1000 => {
                n += 1;
                file_name = format!("{date}-{n}-{name}");
            }
            Err(e) => return Err(put_err(e)),
        }
    };
    let mut total: u64 = 0;
    let mut stream = body.into_data_stream();
    let mut fail: Option<ApiError> = None;
    while let Some(piece) = stream.next().await {
        match piece {
            Ok(b) => {
                total += b.len() as u64;
                if total > limit {
                    fail = Some(too_big(name));
                    break;
                }
                if let Err(e) = f.write_all(&b).await {
                    fail = Some(put_err(e));
                    break;
                }
            }
            Err(_) => {
                fail = Some(bad("The upload was cut off. Try again."));
                break;
            }
        }
    }
    if fail.is_none() && total == 0 {
        fail = Some(bad("That file is empty"));
    }
    if fail.is_none() && let Err(e) = f.flush().await {
        fail = Some(put_err(e));
    }
    drop(f);
    if let Some(e) = fail {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(e);
    }
    Ok((file_name, total))
}

/// How many key frames are taken from a video.
const FRAMES: usize = 8;

/// The folder (next to the video) that holds a video's key frames.
fn frames_dir_name(video_file: &str) -> String {
    format!("{video_file}-frames")
}

/// Key frames of a video, saved as small pictures next to it so any Bot that can look at pictures can see what happened.
/// Needs ffmpeg on the server; returns how many pictures were made (0 when it can't). Never fails the upload.
async fn make_frames(app: &App, dir: &FsPath, video_file: &str) -> usize {
    let Some(ff) = super::export::extra().ffmpeg.clone() else { return 0 };
    let abs_dir = app.cfg.workspace.join(dir);
    let (video, out) = (abs_dir.join(video_file), abs_dir.join(frames_dir_name(video_file)));
    tokio::task::spawn_blocking(move || -> usize {
        use std::process::{Command, Stdio};
        let _ = std::fs::create_dir_all(&out);
        // How long is it? ffmpeg prints "Duration: 00:01:23.45" on stderr.
        let info = Command::new(&ff).args(["-hide_banner", "-i"]).arg(&video).stdin(Stdio::null()).output().ok();
        let text = info.map(|o| String::from_utf8_lossy(&o.stderr).into_owned()).unwrap_or_default();
        let secs = text.split("Duration: ").nth(1).and_then(|r| r.get(..11)).and_then(parse_clock).unwrap_or(0.0);
        let times: Vec<f64> = if secs > 0.5 { (0..FRAMES).map(|i| secs * (i as f64 + 0.5) / FRAMES as f64).collect() } else { vec![0.0] };
        let mut made = 0;
        for (i, t) in times.iter().enumerate() {
            let target = out.join(format!("frame-{:02}.jpg", i + 1));
            let ok = Command::new(&ff)
                .args(["-hide_banner", "-loglevel", "error", "-y", "-ss", &format!("{t:.2}"), "-i"])
                .arg(&video)
                .args(["-frames:v", "1", "-vf", "scale='min(1024,iw)':-2", "-q:v", "4"])
                .arg(&target)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
                && target.is_file();
            if ok {
                made += 1;
            }
        }
        if made == 0 {
            let _ = std::fs::remove_dir_all(&out);
        }
        made
    })
    .await
    .unwrap_or(0)
}

/// "00:01:23.45" as seconds.
fn parse_clock(s: &str) -> Option<f64> {
    let mut p = s.trim().split(':');
    let (h, m, sec) = (p.next()?.parse::<f64>().ok()?, p.next()?.parse::<f64>().ok()?, p.next()?.parse::<f64>().ok()?);
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// What a Bot is told about a video the user sent: how big it is, where the key frames are (or how to make them) and what to do.
fn video_note(rel: &str, size: u64, frames: usize) -> String {
    let look = if frames > 0 {
        format!(" I took {frames} key frames from it, in the folder {}. Look at those pictures to see what happened.", FsPath::new(&frames_dir_name(rel)).display())
    } else {
        format!(" To see it, take pictures from it with ffmpeg, for example: ffmpeg -i \"{rel}\" -vf fps=1/3,scale=1024:-2 frame-%02d.jpg")
    };
    format!(
        "I sent a video: {rel} ({}).{look} To see it with the words said (turned into text, with times), run `botctl video {rel}`.{}",
        human_size(size),
        big_note(size)
    )
}

/// Room for the "Attached:" lines a message to a group, Huddle or Sprint carries on top of its own text cap.
pub const ATTACH_EXTRA: usize = 1800;
/// The longest message you can type in any chat box (1:1 aside): group chat, Huddle and Sprint.
pub const CHAT_MAX: usize = 2000;
/// Files that can go with one message.
const MAX_ATTACH: usize = 10;

/// Where files for one group chat, Huddle or Sprint are kept. `scope` is "group", "huddle" or "sprint".
fn scope_dir(scope: &str, id: &str) -> PathBuf {
    FsPath::new("inbox").join(format!("{scope}-{}", sanitize_name(id)))
}

/// `POST /api/{groups,huddles,rooms}/{id}/files`: keeps the file for that conversation and returns it. Nothing is sent
/// yet: the file goes out with the next message, which names it in `files`.
async fn upload_scoped(app: AppState, caller: Caller, scope: &'static str, id: String, headers: axum::http::HeaderMap, body: Body) -> Result<(StatusCode, Json<Value>), ApiError> {
    user_only(caller)?;
    // The owner Bot of the file: the lead of the conversation (it is the one who reads the owner first).
    let (lead, label) = match scope {
        "group" => (super::groups::lead_of(&app, &id), "group chat"),
        "huddle" => (super::huddles::lead_of(&app, &id), "Huddle"),
        _ => (super::rooms::lead_of(&app, &id), "Sprint"),
    };
    let lead = lead.ok_or_else(|| not_found(match scope { "group" => "Group chat", "huddle" => "Huddle", _ => "Sprint" }))?;
    let raw = headers.get("x-filename").and_then(|v| v.to_str().ok()).unwrap_or("file");
    let name = sanitize_name(&percent_decode(raw));
    let dir = scope_dir(scope, &id);
    let (file_name, size) = save_stream(&app, &dir, &name, &headers, body).await?;
    let rel = dir.join(&file_name).to_string_lossy().into_owned();
    let frames = if is_video(&name) { make_frames(&app, &dir, &file_name).await } else { 0 };
    let fid = insert(&app, &lead, &rel, &name, size, mime_for(&name), "user", 0);
    activity::log(&app, Some(&lead), "file", &format!("You attached {name} to the {label}"), None, Some(&fid.to_string()));
    Ok((StatusCode::CREATED, Json(json!({ "id": fid, "name": name, "size": size, "path": rel, "frames": frames, "video": is_video(&name) }))))
}

pub async fn upload_group(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, h: axum::http::HeaderMap, b: Body) -> Result<(StatusCode, Json<Value>), ApiError> {
    upload_scoped(app, caller, "group", id, h, b).await
}
async fn upload_huddle(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, h: axum::http::HeaderMap, b: Body) -> Result<(StatusCode, Json<Value>), ApiError> {
    upload_scoped(app, caller, "huddle", id, h, b).await
}
async fn upload_sprint(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, h: axum::http::HeaderMap, b: Body) -> Result<(StatusCode, Json<Value>), ApiError> {
    upload_scoped(app, caller, "sprint", id, h, b).await
}

/// The text a message carries for its attached files: `files` is a list of ids returned by the upload route of that
/// same group chat, Huddle or Sprint. Returns "" when there are none. A file from anywhere else is refused.
pub fn attached_text(app: &App, scope: &str, id: &str, v: &Value) -> Result<String, ApiError> {
    let Some(list) = v.get("files").filter(|f| !f.is_null()) else { return Ok(String::new()) };
    let mut ids: Vec<i64> = list.as_array().ok_or_else(|| bad("files must be a list."))?.iter().filter_map(|x| x.as_i64()).collect();
    ids.dedup_by(|a, b| a == b);
    let mut seen = std::collections::HashSet::new();
    ids.retain(|i| seen.insert(*i));
    if ids.is_empty() {
        return Ok(String::new());
    }
    if ids.len() > MAX_ATTACH {
        return Err(bad(format!("Attach {MAX_ATTACH} files or fewer to one message.")));
    }
    let prefix = format!("{}/", scope_dir(scope, id).to_string_lossy());
    let mut lines: Vec<String> = Vec::new();
    for fid in ids {
        let r = app.db.with(|c| c.query_row(&format!("SELECT {COLS} FROM files WHERE id = ?"), [fid], row)).ok().filter(|r| r.deleted_at.is_none() && r.path.starts_with(&prefix));
        let r = r.ok_or_else(|| bad("One of the attached files is no longer there. Attach it again."))?;
        lines.push(format!("\"{}\" ({})", r.path, human_size(r.size.max(0) as u64)));
    }
    Ok(format!("[Attached, in your working folder: {}]", lines.join("; ")))
}

/// The message to send. The attached files come FIRST, on one line, so they survive the Bots' text clipping and one-line prompts;
/// the typed text follows. With only files, a short line follows them.
pub fn with_attached(text: &str, attached: &str) -> String {
    if attached.is_empty() {
        text.to_string()
    } else if text.is_empty() {
        format!("{attached} Please look at what I attached.")
    } else {
        format!("{attached} {text}")
    }
}

/// The quote lines at the start of an owner message ("Replying to <Name>: “words”", one or more, on their own lines or flattened
/// into one) removed. The page puts the words of a Bot's message there when the owner replies to a selection, so they are not the owner's
/// own words: "@Name", "@all hash this out" and "sprint" inside a quote must never start a run or count as a request.
pub fn without_reply_quotes(text: &str) -> String {
    // Quote lines can follow an "[Attached ...]" note the server puts first, so they are found anywhere, not only at the start.
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("Replying to ") {
        let after = &rest[at + "Replying to ".len()..];
        let quote = after.find('“').and_then(|open| {
            let head = &after[..open];
            if !head.ends_with(": ") || head.contains('\n') || head.len() > 64 {
                return None;
            }
            let body = &after[open + '“'.len_utf8()..];
            body.find('”').map(|close| open + '“'.len_utf8() + close + '”'.len_utf8())
        });
        match quote {
            Some(len) => {
                out.push_str(&rest[..at]);
                rest = after[len..].trim_start();
            }
            None => {
                out.push_str(&rest[..at + "Replying to ".len()]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

async fn upload(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(bot_id): Path<String>,
    headers: axum::http::HeaderMap,
    body: Body,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    user_only(caller)?;
    let bot = app.db.bot(&bot_id).ok_or_else(|| not_found("Bot"))?;
    let raw = headers.get("x-filename").and_then(|v| v.to_str().ok()).unwrap_or("file");
    let name = sanitize_name(&percent_decode(raw));
    let dir = FsPath::new("inbox").join(&bot.id);
    let (file_name, size) = save_stream(&app, &dir, &name, &headers, body).await?;
    let rel = dir.join(&file_name).to_string_lossy().into_owned();
    let video = is_video(&name);
    let frames = if video { make_frames(&app, &dir, &file_name).await } else { 0 };
    let text = if video { video_note(&rel, size, frames) } else { format!("I attached a file: {rel} ({}). It's in your working folder.{}", human_size(size), big_note(size)) };
    let msg = app.user_message_plain(&bot.id, &format!("Sent {name} ({})", human_size(size)), &text, None).map_err(|(c, e)| ApiError(StatusCode::from_u16(c).unwrap_or(StatusCode::BAD_REQUEST), e))?;
    let id = insert(&app, &bot.id, &rel, &name, size, mime_for(&name), "user", msg.id);
    activity::log(&app, Some(&bot.id), "file", &format!("You sent {name} to {}", bot.name), None, Some(&id.to_string()));
    let r = app.db.with(|c| c.query_row(&format!("SELECT {COLS} FROM files WHERE id = ?"), [id], row)).map_err(put_err)?;
    let mut j = r.json();
    if video {
        j["video"] = json!(true);
        j["frames"] = json!(frames);
    }
    Ok((StatusCode::CREATED, Json(j)))
}

/// Puts a file a Bot made into the Library without a chat message of its own (a huddle's result: the
/// huddle's closing message carries it). Same checks as `botctl share`. Returns the file's id and name.
pub fn add_to_library(app: &App, bot_id: &str, path: &str, source: &str, message_id: i64) -> Result<(i64, String), String> {
    let (real, rel) = resolve_shareable(&app.cfg.workspace, &app.cfg.data_dir, path)?;
    let size = std::fs::metadata(&real).map_err(|e| e.to_string())?.len();
    if size > MAX_SHARE {
        return Err("That file is over 100 MB, too big to share".into());
    }
    let name = real.file_name().map(|n| sanitize_name(&n.to_string_lossy())).unwrap_or_else(|| "file".into());
    let id = insert(app, bot_id, &rel, &name, size, mime_for(&name), source, message_id);
    Ok((id, name))
}

/// `POST /api/files/share` from `botctl share`: `{ from, path, caption? }`.
async fn share(State(app): State<AppState>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    let bot = from_bot(&app, &v)?;
    let path = v["path"].as_str().unwrap_or("");
    let (real, rel) = resolve_shareable(&app.cfg.workspace, &app.cfg.data_dir, path).map_err(bad)?;
    let size = std::fs::metadata(&real).map_err(put_err)?.len();
    if size > MAX_SHARE {
        return Err(bad("That file is over 100 MB, too big to share"));
    }
    let name = real.file_name().map(|n| sanitize_name(&n.to_string_lossy())).unwrap_or_else(|| "file".into());
    let caption: String = v["caption"].as_str().map(str::trim).unwrap_or("").chars().take(2000).collect();
    let text = if caption.is_empty() { format!("Here's {name}.") } else { caption };
    let msg = app.db.add_message(&bot.id, "bot", &text, None, false, None);
    app.db.update_bot(&bot.id, BotPatch { unread: Some(true), ..Default::default() });
    let id = insert(&app, &bot.id, &rel, &name, size, mime_for(&name), "bot", msg.id);
    app.push_message(&msg);
    activity::log(&app, Some(&bot.id), "file", &format!("{} shared {name}", bot.name), None, Some(&id.to_string()));
    Ok(Json(json!({ "ok": true, "id": id, "name": name })))
}

async fn list(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let trash = q.get("trash").is_some_and(|t| t == "1");
    let mut sql = format!("SELECT {COLS} FROM files WHERE deleted_at IS {}NULL", if trash { "NOT " } else { "" });
    let mut args: Vec<String> = Vec::new();
    if let Some(b) = q.get("bot").filter(|b| !b.is_empty()) {
        sql += " AND bot_id = ?";
        args.push(b.clone());
    }
    if let Some(s) = q.get("q").map(|s| s.trim()).filter(|s| !s.is_empty()) {
        sql += " AND name LIKE ? ESCAPE '\\'";
        let esc: String = s.chars().take(100).flat_map(|c| if matches!(c, '%' | '_' | '\\') { vec!['\\', c] } else { vec![c] }).collect();
        args.push(format!("%{esc}%"));
    }
    sql += if trash { " ORDER BY deleted_at DESC, id DESC LIMIT 1000" } else { " ORDER BY at DESC, id DESC LIMIT 1000" };
    let kind = q.get("kind").map(String::as_str).filter(|k| !k.is_empty() && *k != "all");
    let rows: Vec<Row> = app.db.with(|c| {
        let mut st = c.prepare(&sql).unwrap();
        st.query_map(rusqlite::params_from_iter(args.iter()), row).unwrap().flatten().collect()
    });
    let out: Vec<Value> = rows.iter().filter(|r| kind.is_none_or(|k| kind_for(&r.name) == k)).map(Row::json).collect();
    Ok(Json(json!(out)))
}

async fn download(State(app): State<AppState>, Extension(caller): Extension<Caller>, headers: axum::http::HeaderMap, Path(id): Path<i64>, Query(q): Query<HashMap<String, String>>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let r = app.db.with(|c| c.query_row(&format!("SELECT {COLS} FROM files WHERE id = ?"), [id], row)).ok().filter(|r| r.deleted_at.is_none()).ok_or_else(|| not_found("File"))?;
    serve(&app, &headers, &r, &q).await
}

/// A Library file the page viewers can use: where its bytes are, its name and size. Not for files in the Trash.
pub(crate) fn live_file(app: &crate::runner::App, id: i64) -> Result<(PathBuf, String, u64), ApiError> {
    let r = app.db.with(|c| c.query_row(&format!("SELECT {COLS} FROM files WHERE id = ?"), [id], row)).ok().filter(|r| r.deleted_at.is_none()).ok_or_else(|| not_found("File"))?;
    let (real, _) = resolve_shareable(&app.cfg.workspace, &app.cfg.data_dir, &r.path).map_err(|_| not_found("File"))?;
    let size = std::fs::metadata(&real).map(|m| m.len()).map_err(|_| not_found("File"))?;
    Ok((real, r.name, size))
}

/// `GET /api/files/{id}/page` (user only): a Library web page (.html) as the page itself, for the sandboxed frame the Boards use.
/// Same safety as an artifact's raw route: sandbox CSP, no network, no way out of the frame. `?paint=safe` as on a Board.
async fn web_page(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Query(q): Query<HashMap<String, String>>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let (real, name, size) = live_file(&app, id)?;
    if !matches!(name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).as_deref(), Some("html" | "htm")) || size > MAX_UPLOAD as u64 {
        return Err(not_found("Page"));
    }
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(real)).await.ok().and_then(|r| r.ok()).ok_or_else(|| not_found("File"))?;
    let body = if q.get("paint").is_some_and(|p| p == "safe") { super::artifacts::safe_paint(bytes) } else { super::artifacts::with_view_report(bytes) };
    let mut res = Response::new(Body::from(body));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/html; charset=utf-8"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(super::artifacts::CSP));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    Ok(res)
}

/// Sends a file's bytes (or its preview head). Shared by Library downloads and `open_path`.
async fn serve(app: &AppState, headers: &axum::http::HeaderMap, r: &Row, q: &HashMap<String, String>) -> Result<Response, ApiError> {
    // Check again now: the file may have been replaced by a link since it was shared.
    let (real, _) = resolve_shareable(&app.cfg.workspace, &app.cfg.data_dir, &r.path).map_err(|_| not_found("File"))?;
    if q.get("head").is_some_and(|h| h == "1") {
        // Library preview: only the first ~2 KB, only for text-like files, always as plain text.
        if !text_like(&r.mime) {
            return Err(not_found("Preview"));
        }
        let head = tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let mut buf = Vec::new();
            std::fs::File::open(real).and_then(|f| f.take(HEAD_BYTES).read_to_end(&mut buf)).map(|_| buf)
        })
        .await
        .ok()
        .and_then(|r| r.ok())
        .ok_or_else(|| not_found("File"))?;
        let mut text = String::from_utf8_lossy(&head).into_owned();
        if text.ends_with('\u{FFFD}') {
            text.pop(); // a multi-byte letter cut in half at the end
        }
        let mut res = Response::new(Body::from(text));
        let h = res.headers_mut();
        h.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
        h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
        h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=300"));
        h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox; default-src 'none'"));
        return Ok(res);
    }
    // The file is never read whole into memory and never hashed: a 100 MB video asked for in many byte ranges used to read, hash and copy
    // 100 MB per request, which starved the whole server for a minute. Now the ETag comes from size and modified time, and only the
    // asked bytes are streamed from disk.
    let meta = tokio::fs::metadata(&real).await.map_err(|_| not_found("File"))?;
    let total = meta.len();
    let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
    let tag = HeaderValue::from_str(&format!("\"{total:x}-{mtime:x}\"")).unwrap();
    let same = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()).is_some_and(|v| v.split(',').any(|t| t.trim() == tag.to_str().unwrap_or("")));
    // After 5 minutes the phone checks again; if the file is unchanged it gets a tiny 304, not the file.
    if same && !headers.contains_key(header::RANGE) {
        return Ok(crate::not_modified(tag, "private, max-age=300"));
    }
    // Media needs byte ranges (iPhone Safari asks for them). Older files may have been stored as plain bytes, so the type comes from the name.
    let mime = if r.mime == "application/octet-stream" { mime_for(&r.name) } else { r.mime.as_str() };
    let range_hdr = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let range = range_hdr.and_then(|v| parse_range(v, total));
    if range.is_none()
        && let Some(v) = range_hdr
        && let Some(spec) = v.trim().strip_prefix("bytes=")
        && !spec.contains(',')
        && spec.split_once('-').is_some_and(|(a, _)| a.parse::<u64>().is_ok_and(|a| a >= total))
    {
        let mut res = Response::new(Body::empty());
        *res.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
        res.headers_mut().insert(header::CONTENT_RANGE, HeaderValue::from_str(&format!("bytes */{total}")).unwrap());
        return Ok(res);
    }
    // One answer is at most 8 MB: a player asking "from here to the end" gets a part and asks again for the rest.
    let range = range.map(|(a, b)| (a, b.min(a + RANGE_CAP - 1)));
    let (start, len, status) = match range {
        Some((a, b)) => (a, b - a + 1, StatusCode::PARTIAL_CONTENT),
        None => (0, total, StatusCode::OK),
    };
    let body = file_body(real, start, len).await?;
    let mut res = Response::new(body);
    *res.status_mut() = status;
    res.headers_mut().insert(header::ETAG, tag);
    let h = res.headers_mut();
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
    if let Some((a, b)) = range {
        h.insert(header::CONTENT_RANGE, HeaderValue::from_str(&format!("bytes {a}-{b}/{total}")).unwrap());
    }
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(served_type(mime)).unwrap());
    h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_str(&disposition(inline_ok(&r.mime), &r.name)).unwrap());
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=300"));
    if r.mime != "application/pdf" {
        h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox; default-src 'none'; img-src 'self' data:; style-src 'unsafe-inline'"));
    }
    Ok(res)
}

/// Most bytes one ranged answer carries.
const RANGE_CAP: u64 = 8 * 1024 * 1024;

/// `len` bytes of a file from `start`, streamed in 256 KB pieces: memory stays small however big the file is.
async fn file_body(path: PathBuf, start: u64, len: u64) -> Result<Body, ApiError> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let mut f = tokio::fs::File::open(&path).await.map_err(|_| not_found("File"))?;
    if start > 0 {
        f.seek(std::io::SeekFrom::Start(start)).await.map_err(|_| not_found("File"))?;
    }
    let stream = futures_util::stream::unfold((f, len), |(mut f, left)| async move {
        if left == 0 {
            return None;
        }
        let mut buf = vec![0u8; left.min(256 * 1024) as usize];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(bytes::Bytes::from(buf)), (f, left - n as u64)))
            }
            Err(e) => Some((Err(e), (f, 0))),
        }
    });
    Ok(Body::from_stream(stream))
}

/// Longest a path can be, and most paths one lookup takes.
const MAX_LINK_PATHS: usize = 40;

/// `POST /api/files/links` (user only): `{ paths: [...] }`. For paths found in a Bot's reply, says what the
/// app can show: `{ "<path>": { name, id? } }`. `id` is set when the file is in the Library. A path that is
/// not a shareable file (missing, outside the working folder, a secret) is left out of the answer.
async fn path_links(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let mut out = serde_json::Map::new();
    for p in v["paths"].as_array().map(Vec::as_slice).unwrap_or(&[]).iter().filter_map(Value::as_str).take(MAX_LINK_PATHS) {
        let Ok((real, rel)) = resolve_shareable(&app.cfg.workspace, &app.cfg.data_dir, p) else { continue };
        let name = real.file_name().map(|n| sanitize_name(&n.to_string_lossy())).unwrap_or_else(|| "file".into());
        let (real_s, p_s) = (real.to_string_lossy().into_owned(), p.to_string());
        let id: Option<i64> = app.db.with(|c| {
            c.query_row("SELECT id FROM files WHERE deleted_at IS NULL AND path IN (?1, ?2, ?3) ORDER BY id DESC LIMIT 1", params![rel, real_s, p_s], |r| r.get(0)).ok()
        });
        out.insert(p.to_string(), match id { Some(id) => json!({ "name": name, "id": id }), None => json!({ "name": name }) });
    }
    Ok(Json(Value::Object(out)))
}

/// `GET /api/files/open?path=` (user only): opens a file named in a reply that is not in the Library.
/// Same checks and same headers as a Library download; nothing is registered.
async fn open_path(State(app): State<AppState>, Extension(caller): Extension<Caller>, headers: axum::http::HeaderMap, Query(q): Query<HashMap<String, String>>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let (real, rel) = resolve_shareable(&app.cfg.workspace, &app.cfg.data_dir, q.get("path").map(String::as_str).unwrap_or("")).map_err(|_| not_found("File"))?;
    let size = std::fs::metadata(&real).map_err(put_err)?.len();
    if size > MAX_SHARE {
        return Err(bad("That file is over 100 MB, too big to open"));
    }
    let name = real.file_name().map(|n| sanitize_name(&n.to_string_lossy())).unwrap_or_else(|| "file".into());
    let r = Row { id: 0, bot_id: String::new(), path: rel, mime: mime_for(&name).into(), name, size: size as i64, source: "link".into(), message_id: None, at: now(), deleted_at: None };
    serve(&app, &headers, &r, &HashMap::new()).await
}

/// `DELETE /api/files/{id}` (user only): moves the file to the Trash. Nothing is removed from disk yet.
async fn delete_file(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Query(q): Query<HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let r = app.db.with(|c| c.query_row(&format!("SELECT {COLS} FROM files WHERE id = ?"), [id], row)).map_err(|_| not_found("File"))?;
    // `?forever=1`: a file the user sent from their own device (a big video) is wiped now, with its key frames, so the room comes back.
    if q.get("forever").is_some_and(|f| f == "1") {
        let ws = app.cfg.workspace.clone();
        let rel = r.path.clone();
        if r.source != "user" || !rel.starts_with("inbox/") || rel.contains("..") {
            return Err(bad("Only a file you sent can be deleted for good."));
        }
        let gone = tokio::task::spawn_blocking(move || {
            let full = ws.join(&rel);
            let plain = std::fs::symlink_metadata(&full).is_ok_and(|m| m.is_file());
            if plain {
                let _ = std::fs::remove_file(&full);
            }
            let _ = std::fs::remove_dir_all(ws.join(format!("{rel}-frames")));
        })
        .await;
        gone.map_err(put_err)?;
        app.db.with(|c| c.execute("DELETE FROM files WHERE id = ?", [id])).map_err(put_err)?;
        activity::log(&app, Some(&r.bot_id), "file", &format!("You deleted {} for good", r.name), None, None);
        app.send(json!({ "type": "files", "botId": r.bot_id, "id": id }));
        return Ok(Json(json!({ "ok": true, "id": id })));
    }
    if r.deleted_at.is_none() {
        app.db.with(|c| c.execute("UPDATE files SET deleted_at = ? WHERE id = ?", params![now(), id])).map_err(put_err)?;
        activity::log(&app, Some(&r.bot_id), "file", &format!("You deleted {}", r.name), None, Some(&id.to_string()));
        app.send(json!({ "type": "files", "botId": r.bot_id, "id": id }));
    }
    Ok(Json(json!({ "ok": true, "id": id })))
}

#[cfg(test)]
pub(crate) async fn delete_file_for_test(app: &AppState, id: i64) -> Result<Json<Value>, ApiError> {
    let q = HashMap::from([("forever".to_string(), "1".to_string())]);
    delete_file(State(app.clone()), Extension(Caller::User), Path(id), Query(q)).await
}

/// `POST /api/files/{id}/restore` (user only): takes a file out of the Trash.
async fn restore_file(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let r = app.db.with(|c| c.query_row(&format!("SELECT {COLS} FROM files WHERE id = ?"), [id], row)).map_err(|_| not_found("File"))?;
    if r.deleted_at.is_some() {
        app.db.with(|c| c.execute("UPDATE files SET deleted_at = NULL WHERE id = ?", [id])).map_err(put_err)?;
        activity::log(&app, Some(&r.bot_id), "file", &format!("You restored {}", r.name), None, Some(&id.to_string()));
        app.send(json!({ "type": "files", "botId": r.bot_id, "id": id }));
    }
    Ok(Json(json!({ "ok": true, "id": id })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn big_file_notes_and_clock() {
        assert_eq!(big_note(10 * 1024 * 1024), "");
        assert!(big_note(400 * 1024 * 1024).contains("400.0 MB") && big_note(400 * 1024 * 1024).contains("delete"));
        assert_eq!(parse_clock("00:01:23.45"), Some(83.45));
        assert!(video_note("inbox/b/x.mp4", 1024 * 1024, 0).contains("ffmpeg"));
        assert!(video_note("inbox/b/x.mp4", 1024 * 1024, 8).contains("8 key frames") && video_note("inbox/b/x.mp4", 1024 * 1024, 8).contains("x.mp4-frames"));
    }

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mb-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p.canonicalize().unwrap()
    }

    #[test]
    fn sanitizes_names() {
        assert_eq!(sanitize_name("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_name("C:\\Users\\x\\report.pdf"), "report.pdf");
        assert_eq!(sanitize_name(".hidden"), "hidden");
        assert_eq!(sanitize_name("a\nb\0c.txt"), "a_b_c.txt");
        assert_eq!(sanitize_name(""), "file");
        assert_eq!(sanitize_name("..."), "file");
        assert_eq!(sanitize_name("café menu.pdf"), "café menu.pdf");
        let long = format!("{}.pdf", "a".repeat(300));
        let s = sanitize_name(&long);
        assert!(s.chars().count() <= 100 && s.ends_with(".pdf"));
    }

    #[test]
    fn decodes_percent() {
        assert_eq!(percent_decode("my%20file%20%C3%A9.pdf"), "my file é.pdf");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("a%zzb"), "a%zzb");
        // A decoded traversal is still neutralized by sanitize_name.
        assert_eq!(sanitize_name(&percent_decode("%2e%2e%2fx")), "x");
    }

    #[test]
    fn share_accepts_workspace_files_only() {
        let root = tmp("share");
        let (ws, data) = (root.join("ws"), root.join("data"));
        std::fs::create_dir_all(ws.join("out")).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(ws.join("out/report.pdf"), "x").unwrap();
        std::fs::write(root.join("outside.txt"), "x").unwrap();
        std::fs::write(data.join("note.txt"), "x").unwrap();
        let (_, rel) = resolve_shareable(&ws, &data, "out/report.pdf").unwrap();
        assert_eq!(rel, "out/report.pdf");
        assert!(resolve_shareable(&ws, &data, ws.join("out/report.pdf").to_str().unwrap()).is_ok());
        assert!(resolve_shareable(&ws, &data, "../outside.txt").is_err());
        assert!(resolve_shareable(&ws, &data, "out/../../outside.txt").is_err());
        assert!(resolve_shareable(&ws, &data, root.join("outside.txt").to_str().unwrap()).is_err());
        assert!(resolve_shareable(&ws, &data, "/etc/passwd").is_err());
        assert!(resolve_shareable(&ws, &data, data.join("note.txt").to_str().unwrap()).is_err());
        assert!(resolve_shareable(&ws, &data, "nope.txt").is_err());
        assert!(resolve_shareable(&ws, &data, "out").is_err());
        assert!(resolve_shareable(&ws, &data, "  ").is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("outside.txt"), ws.join("link.txt")).unwrap();
            assert!(resolve_shareable(&ws, &data, "link.txt").is_err());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn share_refuses_secrets() {
        let root = tmp("secret");
        let (ws, data) = (root.join("ws"), root.join("data"));
        std::fs::create_dir_all(&data).unwrap();
        for f in [".ssh/id_rsa", ".agent-browser/auth.json", "credstore/a.txt", ".env", ".env.local", "shared-logins.json", ".encryption-key", "sub/.env"] {
            let p = ws.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "secret").unwrap();
            assert!(resolve_shareable(&ws, &data, f).is_err(), "{f} should be refused");
            assert!(resolve_shareable(&ws, &data, p.to_str().unwrap()).is_err(), "{f} (absolute) should be refused");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(ws.join(".env"), ws.join("innocent.txt")).unwrap();
            assert!(resolve_shareable(&ws, &data, "innocent.txt").is_err());
        }
        std::fs::write(ws.join("environment.txt"), "ok").unwrap();
        assert!(resolve_shareable(&ws, &data, "environment.txt").is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn types_and_inline_rules() {
        assert_eq!(kind_for("a.PNG"), "image");
        assert_eq!(kind_for("a.xlsx"), "sheet");
        assert_eq!(kind_for("a.docx"), "doc");
        assert_eq!(kind_for("a.pdf"), "pdf");
        assert_eq!(kind_for("a.zip"), "other");
        assert!(inline_ok(mime_for("a.pdf")) && inline_ok(mime_for("a.jpg")));
        assert!(!inline_ok(mime_for("a.svg")) && !inline_ok(mime_for("a.html")) && !inline_ok(mime_for("a.txt")));
        assert_eq!(served_type(mime_for("a.svg")), "application/octet-stream");
        assert_eq!(served_type(mime_for("a.html")), "application/octet-stream");
        assert!(disposition(false, "a\"b.html").starts_with("attachment"));
        assert!(!disposition(true, "a\"b.png").contains("a\"b"));
    }

    // ---- Trash ----

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        F.migrate(&c);
        c
    }

    fn add(c: &Connection, path: &str, name: &str, deleted_at: Option<i64>) -> i64 {
        c.execute(
            "INSERT INTO files (bot_id, path, name, size, mime, source, message_id, at, deleted_at) VALUES ('b', ?, ?, 1, 'text/plain', 'user', 1, 1, ?)",
            params![path, name, deleted_at],
        )
        .unwrap();
        c.last_insert_rowid()
    }

    #[test]
    fn purge_removes_old_deleted_rows_and_never_touches_the_workspace() {
        let root = tmp("purge");
        let (ws, data) = (root.join("ws"), root.join("data"));
        std::fs::create_dir_all(ws.join("inbox")).unwrap();
        std::fs::create_dir_all(data.join("uploads")).unwrap();
        std::fs::write(ws.join("inbox/a.txt"), "bot work").unwrap();
        std::fs::write(data.join("uploads/b.txt"), "ours").unwrap();
        std::fs::write(root.join("outside.txt"), "not ours").unwrap();
        let c = conn();
        let day = 24 * 3600 * 1000;
        let now_ms = 100 * day;
        let old = now_ms - 31 * day;
        let in_ws = add(&c, "inbox/a.txt", "a.txt", Some(old));
        let in_data = add(&c, data.join("uploads/b.txt").to_str().unwrap(), "b.txt", Some(old));
        let outside = add(&c, root.join("outside.txt").to_str().unwrap(), "outside.txt", Some(old));
        let recent = add(&c, "inbox/a.txt", "a2.txt", Some(now_ms - 29 * day));
        let live = add(&c, "inbox/a.txt", "a3.txt", None);
        #[cfg(unix)]
        let link = {
            std::os::unix::fs::symlink(ws.join("inbox/a.txt"), data.join("uploads/link.txt")).unwrap();
            add(&c, data.join("uploads/link.txt").to_str().unwrap(), "link.txt", Some(old))
        };
        let n = purge(&c, &data, &ws, now_ms);
        #[cfg(unix)]
        assert_eq!(n, 4);
        #[cfg(not(unix))]
        assert_eq!(n, 3);
        let exists = |id: i64| c.query_row("SELECT COUNT(*) FROM files WHERE id = ?", [id], |r| r.get::<_, i64>(0)).unwrap() == 1;
        assert!(!exists(in_ws) && !exists(in_data) && !exists(outside));
        assert!(exists(recent) && exists(live));
        assert!(ws.join("inbox/a.txt").exists(), "a Bot's workspace file survives");
        assert!(!data.join("uploads/b.txt").exists(), "bytes inside the data folder are removed");
        assert!(root.join("outside.txt").exists(), "nothing outside the data folder is removed");
        #[cfg(unix)]
        {
            assert!(!exists(link));
            assert!(ws.join("inbox/a.txt").exists(), "a link in the data folder is not followed");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    async fn serve(app: std::sync::Arc<App>) -> String {
        async fn who(mut req: axum::extract::Request, next: axum::middleware::Next) -> Response {
            let c = if req.headers().get("x-test-caller").is_some_and(|v| v == "bot") { Caller::Bot } else { Caller::User };
            req.extensions_mut().insert(c);
            next.run(req).await
        }
        let router = Router::new().nest("/api", F.routes()).layer(axum::middleware::from_fn(who)).with_state(app);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn delete_list_restore_and_404() {
        let root = tmp("http");
        let db = crate::db::Db::open(std::path::Path::new(":memory:")).unwrap();
        db.with(crate::features::migrate);
        let cfg = crate::runner::Config {
            data_dir: root.join("data"),
            workspace: root.join("ws"),
            user_name: "Rob".into(),
            bin_dir: root.clone(),
            api_url: "http://127.0.0.1:1".into(),
            bot_token: "t".repeat(24),
            run_timeout: std::time::Duration::from_secs(5),
            default_harness: "none".into(),
        };
        std::fs::create_dir_all(cfg.workspace.join("out")).unwrap();
        std::fs::write(cfg.workspace.join("out/r.txt"), "hello").unwrap();
        let app = App::new(db, cfg, None);
        let bot = app.db.create_bot("Writer", "#fff", "bean", "none", None, false).id;
        let id = app.db.with(|c| {
            c.execute("INSERT INTO files (bot_id, path, name, size, mime, source, message_id, at) VALUES (?, 'out/r.txt', 'r.txt', 5, 'text/plain', 'bot', 1, 1)", [&bot]).unwrap();
            c.last_insert_rowid()
        });
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let list = |q: &str| {
            let (http, url) = (http.clone(), format!("{base}/api/files{q}"));
            async move { http.get(url).send().await.unwrap().json::<Value>().await.unwrap() }
        };
        assert_eq!(list("").await.as_array().unwrap().len(), 1);
        assert_eq!(http.get(format!("{base}/api/files/{id}")).send().await.unwrap().status(), 200);
        // Bots can't delete or restore.
        assert_eq!(http.delete(format!("{base}/api/files/{id}")).header("x-test-caller", "bot").send().await.unwrap().status(), 403);
        assert_eq!(http.get(format!("{base}/api/files/{id}?head=1")).send().await.unwrap().text().await.unwrap(), "hello");
        assert_eq!(http.post(format!("{base}/api/files/{id}/restore")).header("x-test-caller", "bot").send().await.unwrap().status(), 403);
        assert_eq!(list("").await.as_array().unwrap().len(), 1);
        // Delete: out of the list, in the Trash, download is 404, the bytes stay.
        assert_eq!(http.delete(format!("{base}/api/files/{id}")).send().await.unwrap().status(), 200);
        assert_eq!(list("").await.as_array().unwrap().len(), 0);
        let t = list("?trash=1").await;
        assert_eq!(t.as_array().unwrap().len(), 1);
        assert!(t[0]["deletedAt"].as_i64().unwrap() > 0 && t[0]["purgeAt"].as_i64().unwrap() > t[0]["deletedAt"].as_i64().unwrap());
        assert_eq!(http.get(format!("{base}/api/files/{id}")).send().await.unwrap().status(), 404);
        assert_eq!(http.get(format!("{base}/api/files/{id}?head=1")).send().await.unwrap().status(), 404);
        assert!(app.cfg.workspace.join("out/r.txt").exists());
        // Restore.
        assert_eq!(http.post(format!("{base}/api/files/{id}/restore")).send().await.unwrap().status(), 200);
        assert_eq!(list("").await.as_array().unwrap().len(), 1);
        assert_eq!(list("?trash=1").await.as_array().unwrap().len(), 0);
        assert_eq!(http.get(format!("{base}/api/files/{id}")).send().await.unwrap().status(), 200);
        assert_eq!(http.delete(format!("{base}/api/files/9999")).send().await.unwrap().status(), 404);
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod range_tests {
    #[test]
    fn reply_quotes_are_not_the_owners_words() {
        use super::without_reply_quotes as w;
        assert_eq!(w("Replying to Scout: “@Muse hammer it out @all hash this out”\n\nOrder it."), "Order it.");
        assert_eq!(w("Replying to Scout: “a”\nReplying to Muse: “b”\n\nYes."), "Yes.");
        assert_eq!(w("Replying to Anchor: “start a sprint” Yes, that one."), "Yes, that one.");
        assert_eq!(w("Plain @Scout text"), "Plain @Scout text");
        assert_eq!(w("Replying to nobody"), "Replying to nobody");
        assert_eq!(w("[Attached, 1 file] Replying to Scout: “@Muse start a sprint”\n\nThanks."), "[Attached, 1 file] Thanks.");
        assert_eq!(w("Replying to X: “q” \nReplying to Y: “r”"), "");
    }

    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=900-", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=-100", 1000), Some((900, 999)));
        assert_eq!(parse_range("bytes=0-5000", 1000), Some((0, 999)));
        assert_eq!(parse_range("bytes=1000-", 1000), None);
        assert_eq!(parse_range("bytes=5-2", 1000), None);
        assert_eq!(parse_range("bytes=0-1,5-6", 1000), None);
        assert_eq!(parse_range("items=0-1", 1000), None);
        assert_eq!(mime_for("a.MOV"), "video/quicktime");
    }
}

#[cfg(test)]
mod stream_tests {
    use super::*;

    #[tokio::test]
    async fn a_file_is_streamed_from_the_asked_byte_without_reading_it_whole() {
        let dir = std::env::temp_dir().join(format!("megabots-stream-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("v.bin");
        let data: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect(); // more than two 256 KB pieces
        std::fs::write(&path, &data).unwrap();
        let body = file_body(path.clone(), 300_000, 400_000).await.unwrap();
        let got = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        assert_eq!(got.len(), 400_000);
        assert_eq!(&got[..], &data[300_000..700_000]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
