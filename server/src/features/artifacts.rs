//! Artifacts: visual work a Bot shows the user for approval (dashboards, pages, Kanban boards,
//! plans, mockups, logos, documents, presentations), like a small gallery.
//!
//! - `POST /api/artifact/publish` (Bot, `botctl artifact publish`): a new artifact, or a new version of one.
//!   It returns at once. The decision arrives later as a new message.
//! - `GET /api/artifacts`, `GET /api/artifacts/{id}`, `POST /api/artifacts/{id}/decide`, `POST /api/artifacts/{id}/undo` (user only).
//!   Every verdict goes through `review()`, the one review door (a later `POST /api/jobs/{id}/review` calls it too).
//! - `GET /api/artifacts/{id}/v/{n}` (user only): the content, always served under a sandbox.
//! - `GET /api/artifacts/{id}/v/{n}/preview` (user only): the optional preview picture of a version.
//!
//! Security: Bot-made HTML is untrusted. It is served with a Content-Security-Policy that
//! sandboxes the document (no same-origin, so it can't touch the app, its cookies or its API)
//! and blocks network calls. The web app also shows it in an `<iframe sandbox>` without
//! `allow-same-origin`. See docs/artifacts.md.

use super::{activity, from_bot, user_only, waiting, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::{routing, Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path as FsPath;
use std::sync::Arc;

#[path = "artifacts_docs.rs"]
pub mod docs;
#[path = "artifacts_new.rs"]
pub mod newfile;
#[path = "artifacts_sheets.rs"]
pub mod sheets;
#[path = "artifacts_canvas.rs"]
pub mod canvas;
#[path = "artifacts_board.rs"]
pub mod board;

pub struct F;

/// Biggest artifact file for the visual kinds (page, design, dashboard, whiteboard).
pub const MAX_SIZE: u64 = 5 * 1024 * 1024;
/// Biggest file a Bot hands in for review (kind `file`).
pub const MAX_FILE: u64 = 25 * 1024 * 1024;
/// What a result is: `file` is found in the Library; the others live in Boards.
pub const KINDS: &[&str] = &["file", "page", "design", "dashboard", "whiteboard", "canvas"];
/// The Bot's note about a verdict is held this long (ms), so the owner can undo. Setting `artifact_note_delay_ms`.
pub const NOTE_DELAY_MS: u64 = 10_000;
/// A verdict can be undone this long after it was made (ms), if the note has not gone yet. Setting `artifact_undo_ms`.
pub const UNDO_MS: u64 = 15_000;
/// Biggest preview picture.
pub const MAX_PREVIEW: u64 = 2 * 1024 * 1024;
pub const TYPES: &[&str] = &["dashboard", "landing-page", "website", "kanban", "project-plan", "mockup", "logo", "document", "presentation", "whiteboard", "canvas", "other"];

/// The security header for everything served from an artifact. The document is sandboxed
/// (an opaque origin), scripts may only come from a few well-known CDNs, and it can't make
/// network calls of its own (`connect-src 'none'`), so data must be embedded in the file. Images
/// and media come only from the page itself (`data:`, `blob:`, its own files), so a page can't send
/// what it shows out in a picture's address.
pub const CSP: &str = "sandbox allow-scripts allow-popups allow-popups-to-escape-sandbox; default-src 'none'; \
script-src 'self' 'unsafe-inline' https://cdn.tailwindcss.com https://cdn.jsdelivr.net https://cdnjs.cloudflare.com https://unpkg.com; \
style-src 'self' 'unsafe-inline' https://fonts.googleapis.com https://cdn.jsdelivr.net https://cdnjs.cloudflare.com https://unpkg.com; \
font-src 'self' https://fonts.gstatic.com https://cdn.jsdelivr.net data:; img-src 'self' data: blob:; media-src 'self' data: blob:; \
connect-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'self'";

impl Feature for F {
    fn name(&self) -> &'static str {
        "artifacts"
    }

    fn migrate(&self, c: &rusqlite::Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS artifacts (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               bot_id TEXT NOT NULL,
               title TEXT NOT NULL,
               type TEXT NOT NULL,
               status TEXT NOT NULL DEFAULT 'pending',
               current_version INTEGER NOT NULL DEFAULT 0,
               message_id INTEGER,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS artifacts_status ON artifacts (status, updated_at);
             CREATE TABLE IF NOT EXISTS artifact_versions (
               artifact_id INTEGER NOT NULL,
               version INTEGER NOT NULL,
               format TEXT NOT NULL,
               file TEXT NOT NULL,
               size INTEGER NOT NULL,
               note TEXT NOT NULL DEFAULT '',
               created_at INTEGER NOT NULL,
               decision TEXT,
               comment TEXT,
               decided_at INTEGER,
               stage TEXT NOT NULL DEFAULT 'final',
               PRIMARY KEY (artifact_id, version)
             );",
        )
        .unwrap();
        // Tables made before stages existed. Fails harmlessly when the column is already there.
        let _ = c.execute("ALTER TABLE artifact_versions ADD COLUMN stage TEXT NOT NULL DEFAULT 'final'", []);
        // Preview picture file name (`v<n>-preview.<ext>`), if the Bot sent one.
        let _ = c.execute("ALTER TABLE artifact_versions ADD COLUMN preview TEXT", []);
        // The full height of the page at laptop and phone width, from the Bot (`--height`), so the app can
        // draw the frame that tall, with no scrolling inside, and pins stay on their spot.
        let _ = c.execute("ALTER TABLE artifact_versions ADD COLUMN height INTEGER", []);
        let _ = c.execute("ALTER TABLE artifact_versions ADD COLUMN phone_height INTEGER", []);
        // Trash: set when the user deletes an artifact.
        let _ = c.execute("ALTER TABLE artifacts ADD COLUMN deleted_at INTEGER", []);
        let _ = c.execute("ALTER TABLE artifacts ADD COLUMN archived_at INTEGER", []);
        // Review system (A3): what kind of result it is, and which job and sprint it belongs to.
        if c.execute("ALTER TABLE artifacts ADD COLUMN kind TEXT", []).is_ok() {
            // Old rows: the kind follows the old `type` (see `kind_for_type`).
            let _ = c.execute_batch(
                "UPDATE artifacts SET kind = CASE type WHEN 'dashboard' THEN 'dashboard' \
                   WHEN 'mockup' THEN 'design' WHEN 'logo' THEN 'design' WHEN 'landing-page' THEN 'design' WHEN 'website' THEN 'design' \
                   WHEN 'kanban' THEN 'page' WHEN 'project-plan' THEN 'page' ELSE 'file' END;",
            );
        }
        let _ = c.execute("ALTER TABLE artifacts ADD COLUMN job_id TEXT", []);
        let _ = c.execute("ALTER TABLE artifacts ADD COLUMN project_id TEXT", []);
        // Facts the server measured when the version was published (JSON), never text from the file.
        let _ = c.execute("ALTER TABLE artifact_versions ADD COLUMN checked TEXT", []);
        // 1 once the owner's verdict has been delivered to the Bot (it is held for a few seconds so Undo works).
        if c.execute("ALTER TABLE artifact_versions ADD COLUMN note_sent INTEGER NOT NULL DEFAULT 0", []).is_ok() {
            let _ = c.execute("UPDATE artifact_versions SET note_sent = 1 WHERE decision IS NOT NULL", []);
        }
        // A Markdown or text document is a file for the Library, never a design board (it used to be filed by its type).
        // Safe to run on every start: it only moves rows that are currently designs, and never a dashboard.
        let _ = c.execute(
            "UPDATE artifacts SET kind = 'file' WHERE kind = 'design' AND type <> 'dashboard' \
               AND (SELECT format FROM artifact_versions v WHERE v.artifact_id = artifacts.id AND v.version = artifacts.current_version) IN ('md', 'txt')",
            [],
        );
    }

    fn public_routes(&self) -> Router<AppState> {
        // The design kit: open-source static files, no login (a sandboxed page can't send one).
        Router::new().route("/kit/{name}", routing::get(kit_file).options(kit_preflight))
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/artifact/publish", routing::post(publish))
            .route("/artifact/list", routing::post(bot_list))
            .route("/artifacts", routing::get(list))
            .route("/artifacts/new-doc", routing::post(new_doc))
            .route("/artifacts/{id}", routing::get(get_one).delete(delete_one))
            .route("/artifacts/{id}/restore", routing::post(restore_one))
            .route("/artifacts/{id}/archive", routing::post(archive_one))
            .route("/artifacts/{id}/unarchive", routing::post(unarchive_one))
            .route("/artifacts/{id}/decide", routing::post(decide))
            .route("/artifacts/{id}/reopen", routing::post(reopen_route))
            .route("/artifacts/{id}/undo", routing::post(undo))
            .route("/artifacts/{id}/v/{n}", routing::get(raw))
            .route("/artifacts/{id}/v/{n}/preview", routing::get(preview))
            .route("/artifact/replace", routing::post(docs::bot_replace))
            .route("/artifact/insert", routing::post(docs::bot_insert))
            .route("/artifact/doc", routing::post(docs::bot_read))
            .route("/artifacts/{id}/doc", routing::get(docs::doc_state))
            .route("/artifacts/{id}/doc/save", routing::post(docs::doc_save).layer(axum::extract::DefaultBodyLimit::max(6 * 1024 * 1024)))
            .route("/artifacts/{id}/doc/keep", routing::post(docs::doc_keep))
            .route("/artifacts/{id}/doc/putback", routing::post(docs::doc_put_back))
            .route("/artifacts/{id}/doc/change", routing::post(docs::doc_change))
            .route("/artifacts/new-file", routing::post(newfile::new_file))
            .route("/artifacts/{id}/slide-image", routing::post(newfile::slide_image_upload).layer(axum::extract::DefaultBodyLimit::max(9 * 1024 * 1024)))
            .route("/artifacts/{id}/img/{name}", routing::get(newfile::slide_image))
            .route("/artifact/sheet/set", routing::post(sheets::bot_set))
            .route("/artifact/sheet/show", routing::post(sheets::bot_show))
            .route("/artifacts/{id}/sheet", routing::get(sheets::sheet_state))
            .route("/artifacts/{id}/sheet/save", routing::post(sheets::sheet_save).layer(axum::extract::DefaultBodyLimit::max(sheets::SAVE_BODY)))
            .route("/artifacts/{id}/sheet/keep", routing::post(sheets::sheet_keep))
            .route("/artifacts/{id}/sheet/putback", routing::post(sheets::sheet_put_back))
            .route("/artifacts/{id}/sheet/change", routing::post(sheets::sheet_change))
            .route("/artifacts/{id}/sheet/style", routing::post(sheets::sheet_style).layer(axum::extract::DefaultBodyLimit::max(sheets::MAX_STYLE_BYTES + 4096)))
            .route("/artifacts/{id}/sheet.xlsx", routing::get(sheets::sheet_xlsx))
            .route("/artifacts/{id}/whiteboard", routing::get(board::get_scene).post(board::save_scene))
            .route("/artifacts/{id}/canvas", routing::get(canvas::get_scene).post(canvas::save_scene))
            .route("/artifact/scene", routing::post(board::bot_scene))
    }

    fn on_start(&self, app: &Arc<App>) {
        // Verdicts whose note was still held when the server stopped: deliver them now.
        let held: Vec<(i64, i64, i64)> = app.db.with(|c| {
            let mut s = c.prepare("SELECT artifact_id, version, decided_at FROM artifact_versions WHERE decision IS NOT NULL AND note_sent = 0").unwrap();
            s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<i64>>(2)?.unwrap_or(0)))).unwrap().flatten().collect()
        });
        for (id, version, at) in held {
            schedule_note(app, id, version, at);
        }
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(90)).await;
                let data = app.cfg.data_dir.clone();
                let n = app.db.with(|c| purge(c, &data, now()));
                if n > 0 {
                    app.send(json!({ "type": "artifact" }));
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }

    fn prompt(&self, app: &App, bot: &crate::db::Bot) -> Option<String> {
        if !has_for_bot(app, &bot.id) {
            return Some(
                "## Review artifacts & files\n\
                 For visual work (dashboards, pages, designs, decks), publish via `botctl artifact publish --file <path> --title \"<title>\" --type <type>` (see `botctl artifact guide [type]`). For files needing review, use `botctl hand-in <file> --title \"<title>\"`. Don't call work done until approved.\n"
                    .into(),
            );
        }
        Some(
            "## Showing your work for review\n\
             When you make something visual, or something that needs the user's taste or approval (a dashboard, landing page, website, Kanban board, project plan, mockup, logo, document, presentation), don't just describe it. Make it one self-contained file in your working folder and publish it:\n\
             `botctl artifact publish --file <path> --title \"<title>\" --type dashboard --note \"<what is in it>\"`\n\
             Formats: html, svg, md, png, jpg, webp, gif (5 MB at most). For big or new work (landing page, website, dashboard, deck), publish a quick wireframe first with `--stage wireframe`; when it is approved, publish the polished version with `--id <id> --stage final`. Use the offline design kit (`botctl artifact kit`) and the starting templates (`botctl artifact template <name>`). It returns at once. The user reviews it in the Review page, and their decision (approved, changes requested with a comment, or rejected) arrives later as a new message.\n\
             - When they ask for changes, make them and publish again with the same `--id <artifact id>` and a `--note` saying what changed. Never start a new artifact for a revision.\n\
             - Don't call the work done before it is approved.\n\
             - After `page-shot page.html shot`, publish with `--preview shot-1280.png` so the user sees a picture on their Today page.\n\
             - Run `botctl artifact guide [type]` before you design one. It has the design rules, and how to keep a data dashboard fresh (publish a new version).\n\
             - See your artifacts with `botctl artifact list`.\n\
             ## Handing in files for review\n\
             When you make a file that needs the user's taste or a decision (a document, sheet, slide deck, PDF, draft, or picture), hand it in: `botctl hand-in <file> --title \"<title>\" --note \"<what it is>\"` (any file type, 25 MB at most; add `--id <id>` for a new version after changes, `--job <job id>` when it belongs to a job). Do not hand in notes or scratch files; they are not for review.\n"
                .into(),
        )
    }
}

// ---- Pure helpers (unit tested) ----

pub(crate) fn has_for_bot(app: &App, bot_id: &str) -> bool {
    app.db.with(|c| {
        c.query_row("SELECT 1 FROM artifacts WHERE bot_id = ? LIMIT 1", [bot_id], |_| Ok(true))
            .unwrap_or(false)
    })
}

fn clip(s: &str, n: usize) -> String {
    s.trim().chars().take(n).collect()
}

/// The artifact format for a file name, by extension. None if it isn't allowed.
pub fn format_for(name: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase())?;
    Some(match ext.as_str() {
        "html" | "htm" => "html",
        "svg" => "svg",
        "md" | "markdown" => "md",
        "png" => "png",
        "jpg" | "jpeg" => "jpg",
        "webp" => "webp",
        "gif" => "gif",
        _ => return None,
    })
}

pub fn content_type(format: &str) -> &'static str {
    match format {
        "html" => "text/html; charset=utf-8",
        "svg" => "image/svg+xml",
        "md" => "text/markdown; charset=utf-8",
        "png" => "image/png",
        "jpg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        // Plain text is shown as text, never as the type it names.
        "txt" | "log" | "csv" | "tsv" | "json" => "text/plain; charset=utf-8",
        "pdf" => "application/pdf",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "epub" => "application/epub+zip",
        _ => "application/octet-stream",
    }
}

fn is_image(format: &str) -> bool {
    matches!(format, "png" | "jpg" | "webp" | "gif")
}

/// A valid type tag, lower case. Empty means "other".
pub fn check_type(t: &str) -> Result<String, String> {
    let t = t.trim().to_lowercase().replace(['_', ' '], "-");
    if t.is_empty() {
        return Ok("other".into());
    }
    if TYPES.contains(&t.as_str()) {
        Ok(t)
    } else {
        Err(format!("Unknown type \"{t}\". Use one of: {}.", TYPES.join(", ")))
    }
}

/// "wireframe" (a quick grey sketch) or "final" (the polished version).
pub fn check_stage(s: &str) -> Result<&'static str, String> {
    match s.trim().to_lowercase().as_str() {
        "" | "final" => Ok("final"),
        "wireframe" => Ok("wireframe"),
        o => Err(format!("Unknown stage \"{o}\". Use wireframe or final.")),
    }
}

/// Checks the size and that the bytes really are what the extension says.
pub fn check_content(format: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_SIZE && !bytes.is_empty() {
        return Err(format!("That file is over {} MB. Make it smaller (compress images, drop unused parts).", MAX_SIZE / 1024 / 1024));
    }
    check_bytes(format, bytes)
}

/// Not empty, and the bytes really are the shown format (an image starts with the right bytes, text is text).
fn check_bytes(format: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("That file is empty.".into());
    }
    let ok = match format {
        "png" | "jpg" | "gif" | "webp" | "svg" => magic_ok(format, bytes) == Some(true),
        "html" | "md" => std::str::from_utf8(bytes).is_ok(),
        _ => false,
    };
    if ok { Ok(()) } else { Err(format!("That file doesn't look like a real {format} file.")) }
}

/// Checks a file handed in as kind `file`: at most 25 MB. A format that is shown in the page (image, html, svg, md)
/// must really be what it says, as before. Any other format is only measured ("Checked") and never refused for its content.
pub fn check_file(format: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > MAX_FILE {
        return Err(format!("That file is over {} MB. Make it smaller.", MAX_FILE / 1024 / 1024));
    }
    if matches!(format, "html" | "svg" | "md" | "png" | "jpg" | "webp" | "gif") { check_bytes(format, bytes) } else { Ok(()) }
}

/// Checks a preview picture: png, jpg or webp, at most 2 MB, and the bytes really are that image.
/// Returns the format (which is also the file extension).
pub fn check_preview(name: &str, bytes: &[u8]) -> Result<&'static str, String> {
    let format = format_for(name).filter(|f| matches!(*f, "png" | "jpg" | "webp")).ok_or("The preview must be a png, jpg or webp picture.")?;
    if bytes.len() as u64 > MAX_PREVIEW {
        return Err(format!("The preview is over {} MB. Make it smaller.", MAX_PREVIEW / 1024 / 1024));
    }
    check_content(format, bytes).map_err(|e| e.replace("file", "preview"))?;
    Ok(format)
}

// ---- Kinds, states, any-file formats ----

/// The kind a result gets from its old `type` (kept for the old rows and for Bots that only pass `--type`):
/// dashboard -> dashboard; mockup, logo, landing-page, website -> design (a board you look at);
/// kanban, project-plan -> page (a live page); document, presentation, other -> file (found in the Library).
pub fn kind_for_type(typ: &str) -> &'static str {
    match typ {
        "dashboard" => "dashboard",
        "whiteboard" => "whiteboard",
        "canvas" => "canvas",
        "mockup" | "logo" | "landing-page" | "website" => "design",
        "kanban" | "project-plan" => "page",
        _ => "file",
    }
}

/// The kind when the Bot gave none. A bare `--type other` HTML file is a page; a Markdown or plain-text file is a
/// document for the Library, whatever type it was labelled with (it is not a design to look at); everything else follows the type.
pub fn default_kind(typ: &str, format: &str) -> &'static str {
    if matches!(format, "md" | "txt") && typ != "dashboard" { "file" } else if typ == "other" && format == "html" { "page" } else { kind_for_type(typ) }
}

pub fn check_kind(k: &str) -> Result<String, String> {
    let k = k.trim().to_lowercase();
    if KINDS.contains(&k.as_str()) { Ok(k) } else { Err(format!("Unknown kind \"{k}\". Use one of: {}.", KINDS.join(", "))) }
}

/// The state the owner sees for a stored status: the stored `pending` is `review`.
pub fn state_for_status(status: &str) -> &str {
    if status == "pending" { "review" } else { status }
}

/// The stored status for a state word in a list filter. None if it is not a state.
pub fn status_for_state(state: &str) -> Option<&'static str> {
    Some(match state {
        "review" => "pending",
        "approved" => "approved",
        "changes" => "changes",
        "rejected" => "rejected",
        _ => return None,
    })
}

/// A job or sprint reference: 1 to 64 letters, digits, `_ - : .`.
pub fn check_ref(s: &str) -> Result<String, String> {
    let s = s.trim();
    if !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || "_-:.".contains(c)) { Ok(s.to_string()) } else { Err("A job or sprint id is up to 64 letters, digits, _ - : or .".into()) }
}

/// The stored format (the file extension, lower case) of any file handed in. Visual formats keep their usual
/// names (`jpeg` is `jpg`). A file with no extension is `bin`. None if the extension is not plain letters and digits.
pub fn format_for_file(name: &str) -> Option<String> {
    if let Some(f) = format_for(name) {
        return Some(f.to_string());
    }
    match name.rsplit_once('.') {
        None => Some("bin".into()),
        Some((_, e)) => {
            let e = e.to_lowercase();
            (!e.is_empty() && e.len() <= 10 && e.chars().all(|c| c.is_ascii_alphanumeric())).then_some(e)
        }
    }
}

/// Formats that are shown in the page (always inside the sandbox): the visual ones and plain text.
/// Everything else (PDF, Office files, unknown types) is only ever sent as a download.
pub fn is_inline(format: &str) -> bool {
    matches!(format, "html" | "svg" | "md" | "png" | "jpg" | "webp" | "gif" | "txt" | "log" | "csv" | "tsv" | "json")
}

fn is_text_format(format: &str) -> bool {
    matches!(format, "html" | "svg" | "md" | "txt" | "log" | "csv" | "tsv" | "json" | "xml")
}

/// The download name: the title with only safe characters, and the stored format.
pub fn download_name(title: &str, format: &str) -> String {
    let base: String = title.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { ' ' }).collect::<String>().split_whitespace().collect::<Vec<_>>().join("-");
    format!("{}.{format}", if base.is_empty() { "file".to_string() } else { base.chars().take(60).collect() })
}

// ---- Checked: facts the server measures ----

fn fact(ok: bool, text: impl Into<String>) -> Value {
    json!({ "ok": ok, "text": text.into() })
}

/// 1280 -> "1,280".
pub fn fmt_num(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn count_of(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", fmt_num(n), if n == 1 { one } else { many })
}

pub fn human_size(n: usize) -> String {
    if n < 1024 {
        count_of(n, "byte", "bytes")
    } else if n < 1024 * 1024 {
        format!("{:.1} KB", n as f64 / 1024.0)
    } else {
        format!("{:.1} MB", n as f64 / 1024.0 / 1024.0)
    }
}

/// Whether the bytes look like the format: Some(true/false) for formats we can tell, None otherwise.
fn magic_ok(format: &str, b: &[u8]) -> Option<bool> {
    Some(match format {
        "png" => b.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" => b.starts_with(&[0xFF, 0xD8, 0xFF]),
        "gif" => b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a"),
        "webp" => b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP",
        "pdf" => b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-"),
        "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" | "epub" | "zip" => b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06"),
        "doc" | "xls" | "ppt" => b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]),
        "svg" => std::str::from_utf8(b).is_ok_and(|s| s.to_lowercase().contains("<svg")),
        _ => return None,
    })
}

/// Pixel size of a png, gif, jpg or webp. None if it can't be read cheaply.
pub fn image_size(format: &str, b: &[u8]) -> Option<(u32, u32)> {
    let be32 = |i: usize| b.get(i..i + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let le16 = |i: usize| b.get(i..i + 2).map(|x| u32::from(u16::from_le_bytes([x[0], x[1]])));
    let (w, h) = match format {
        "png" if b.len() >= 24 => (be32(16)?, be32(20)?),
        "gif" if b.len() >= 10 => (le16(6)?, le16(8)?),
        "webp" if b.len() >= 30 => match b.get(12..16)? {
            b"VP8 " => (le16(26)? & 0x3fff, le16(28)? & 0x3fff),
            b"VP8L" => {
                let x = b.get(21..25)?;
                (1 + (u32::from(x[0]) | (u32::from(x[1]) & 0x3f) << 8), 1 + (u32::from(x[1]) >> 6 | u32::from(x[2]) << 2 | (u32::from(x[3]) & 0xf) << 10))
            }
            b"VP8X" => {
                let x = b.get(24..30)?;
                (1 + (u32::from(x[0]) | u32::from(x[1]) << 8 | u32::from(x[2]) << 16), 1 + (u32::from(x[3]) | u32::from(x[4]) << 8 | u32::from(x[5]) << 16))
            }
            _ => return None,
        },
        "jpg" => {
            let mut i = 2;
            loop {
                while *b.get(i)? == 0xFF && *b.get(i + 1)? == 0xFF {
                    i += 1;
                }
                if *b.get(i)? != 0xFF {
                    return None;
                }
                let m = *b.get(i + 1)?;
                let len = usize::from(u16::from_be_bytes([*b.get(i + 2)?, *b.get(i + 3)?]));
                if (0xC0..=0xCF).contains(&m) && !matches!(m, 0xC4 | 0xC8 | 0xCC) {
                    let h = u32::from(u16::from_be_bytes([*b.get(i + 5)?, *b.get(i + 6)?]));
                    let w = u32::from(u16::from_be_bytes([*b.get(i + 7)?, *b.get(i + 8)?]));
                    break (w, h);
                }
                i += 2 + len;
            }
        }
        _ => return None,
    };
    (w > 0 && h > 0).then_some((w, h))
}

/// Pages of a PDF, counted from the `/Type /Page` objects. Best effort: None when none are found.
pub fn pdf_pages(b: &[u8]) -> Option<usize> {
    let mut n = 0;
    let mut i = 0;
    while let Some(p) = b[i..].windows(5).position(|w| w == b"/Type") {
        let mut j = i + p + 5;
        while b.get(j).is_some_and(u8::is_ascii_whitespace) {
            j += 1;
        }
        if b[j.min(b.len())..].starts_with(b"/Page") && b.get(j + 5) != Some(&b's') {
            n += 1;
        }
        i += p + 5;
    }
    (n > 0).then_some(n)
}

/// How many links a Markdown or HTML text holds (counted, never fetched).
pub fn count_links(format: &str, text: &str) -> usize {
    match format {
        "md" => text.matches("](").count(),
        _ => {
            let l = text.to_lowercase();
            l.matches("href=").count()
        }
    }
}

/// The facts the server measures about a file when it is published, for the "Checked" line:
/// `[{ "ok": bool, "text": "..." }]`. Only measurements (sizes and counts), never text taken from the file or the Bot.
pub fn measure(format: &str, bytes: &[u8]) -> Vec<Value> {
    if bytes.is_empty() {
        return vec![fact(false, "the file is 0 bytes")];
    }
    let size = fact(true, human_size(bytes.len()));
    if magic_ok(format, bytes) == Some(false) {
        return vec![fact(false, format!("the file isn't really a .{format}")), size];
    }
    let mut out = Vec::new();
    if is_text_format(format) {
        match std::str::from_utf8(bytes) {
            Err(_) => return vec![fact(false, "the file can't be read as text"), size],
            Ok(text) => {
                out.push(fact(true, "opens fine"));
                out.push(size);
                out.push(fact(true, count_of(text.lines().count(), "line", "lines")));
                out.push(fact(true, count_of(text.split_whitespace().count(), "word", "words")));
                if matches!(format, "md" | "html") {
                    out.push(fact(true, count_of(count_links(format, text), "link", "links")));
                }
                return out;
            }
        }
    }
    if magic_ok(format, bytes) == Some(true) {
        out.push(fact(true, "opens fine"));
    }
    out.push(size);
    if let Some((w, h)) = image_size(format, bytes) {
        out.push(fact(true, format!("{w} \u{d7} {h}")));
    }
    if format == "pdf"
        && let Some(n) = pdf_pages(bytes)
    {
        out.push(fact(true, count_of(n, "page", "pages")));
    }
    out
}

/// Maps the user's word to the stored status.
pub fn status_for(decision: &str) -> Option<&'static str> {
    Some(match decision {
        "approve" => "approved",
        "reject" => "rejected",
        "changes" => "changes",
        _ => return None,
    })
}

/// What the Bot is told when the user decides. Pure so it can be tested.
pub fn decision_text(user: &str, id: i64, title: &str, version: i64, status: &str, comment: &str, stage: &str) -> String {
    let what = format!("artifact {id} \"{title}\" v{version}");
    match status {
        "approved" if stage == "wireframe" => {
            let extra = if comment.is_empty() { String::new() } else { format!(" Their note: {comment}") };
            format!("{user} approved the wireframe (artifact {id} \"{title}\" v{version}).{extra} Now build the polished version and publish it with --id {id} --stage final.")
        }
        "approved" if comment.is_empty() => format!("{user} approved {what}. It is done; carry on with what's next."),
        "approved" => format!("{user} approved {what}: {comment}"),
        "changes" => format!(
            "{user} requested changes on {what}: {comment}. Make the changes and publish a new version with `botctl artifact publish --id {id} --file <path> --note \"<what changed>\"`."
        ),
        _ if comment.is_empty() => format!("{user} rejected {what}. Don't use it. Ask what they want instead if it's unclear."),
        _ => format!("{user} rejected {what}: {comment}. Don't use it. Ask what they want instead if it's unclear."),
    }
}

/// What the chat shows when the user decides: one plain headline, then their comments, one per line. The Bot gets `decision_text`.
pub fn decision_shown(title: &str, status: &str, stage: &str, comment: &str, pins: &[String]) -> String {
    let q = format!("\u{201c}{title}\u{201d}");
    let head = match status {
        "approved" if stage == "wireframe" => format!("You approved the layout of {q}"),
        "approved" => format!("You approved {q}"),
        "changes" if !pins.is_empty() => format!("You asked for changes on {q}, {}", super::board_comments::count_words(pins.len())),
        "changes" => format!("You asked for changes on {q}"),
        _ => format!("You said no to {q}"),
    };
    let mut out = vec![head];
    // "See the comments below" is only a filler for the Bot when the owner wrote nothing but pins.
    if !comment.trim().is_empty() && !(comment.trim() == "See the comments below" && !pins.is_empty()) {
        out.push(comment.trim().to_string());
    }
    out.extend(pins.iter().cloned());
    out.join("\n")
}

/// What the Bot is told when it publishes. Returns at once; the decision comes later.
/// The in-app link a Bot puts in its reply: `[Title](file:3)` or `[Title](board:7)`. Brackets in the title are dropped.
pub fn link_text(title: &str, scheme: &str, id: i64) -> String {
    let clean: String = title.chars().filter(|c| !matches!(c, '[' | ']' | '(' | ')' | '\n')).collect();
    format!("[{}]({scheme}:{id})", clean.trim())
}

pub fn published_text(user: &str, id: i64, title: &str, version: i64) -> String {
    format!(
        "Published artifact {id} \"{title}\" v{version}. {user} will review it in the Review page. Their decision will arrive as a new message. \
         Don't wait for it and don't call this done before it is approved. To revise it later, publish again with --id {id}. \
         If you mention it in your reply, use this link and no file path: {}",
        link_text(title, "board", id)
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

const PAGE_CSS: &str = "html,body{height:100%;margin:0}body{display:grid;place-items:center;background:#f4f4f2;font:16px system-ui,sans-serif}\
@media (prefers-color-scheme:dark){body{background:#141414}}img{max-width:100%;max-height:100vh;display:block;box-sizing:border-box;padding:16px}";

/// An image or SVG inside a small centered page. The picture is embedded as a data URI, so it
/// can't run scripts or load anything else.
pub fn wrap_image(format: &str, bytes: &[u8], title: &str) -> String {
    let mime = content_type(format);
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{}</title><style>{PAGE_CSS}</style></head><body><img alt=\"{}\" src=\"data:{mime};base64,{}\"></body></html>",
        html_escape(title),
        html_escape(title),
        base64(bytes)
    )
}

/// A Markdown document in a styled page. The text is embedded as JSON (with `<` escaped) and
/// drawn by a pinned `marked` script; if that script can't load, the plain text shows instead.
pub fn wrap_markdown(md: &str, title: &str) -> String {
    let json = serde_json::to_string(md).unwrap_or_else(|_| "\"\"".into()).replace('<', "\\u003c").replace('>', "\\u003e").replace('&', "\\u0026");
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{t}</title>\
<style>:root{{color-scheme:light dark}}body{{margin:0;background:#fff;color:#1d1d1f;font:17px/1.65 system-ui,-apple-system,Segoe UI,sans-serif}}\
@media (prefers-color-scheme:dark){{body{{background:#161616;color:#e8e8e8}}}}\
main{{max-width:760px;margin:0 auto;padding:40px 20px 80px}}h1,h2,h3{{line-height:1.25;margin:1.6em 0 .5em}}h1{{font-size:2rem;margin-top:0}}h2{{font-size:1.5rem}}h3{{font-size:1.2rem}}\
a{{color:#2f72e4}}code{{background:rgba(127,127,127,.15);padding:.1em .35em;border-radius:5px;font-size:.92em}}pre{{background:rgba(127,127,127,.12);padding:14px 16px;border-radius:10px;overflow:auto}}pre code{{background:none;padding:0}}\
blockquote{{margin:1em 0;padding:.1em 1em;border-left:3px solid rgba(127,127,127,.5);color:inherit;opacity:.85}}table{{border-collapse:collapse;width:100%;margin:1em 0;display:block;overflow:auto}}th,td{{border:1px solid rgba(127,127,127,.35);padding:8px 12px;text-align:left}}th{{background:rgba(127,127,127,.12)}}img{{max-width:100%}}hr{{border:0;border-top:1px solid rgba(127,127,127,.35);margin:2em 0}}\
#plain{{white-space:pre-wrap;font:15px/1.6 ui-monospace,Menlo,monospace}}</style></head>\
<body><main id=\"out\"><div id=\"plain\">{p}</div></main>\
<script id=\"md\" type=\"application/json\">{json}</script>\
<script src=\"https://cdn.jsdelivr.net/npm/marked@12.0.2/marked.min.js\"></script>\
<script>(function(){{try{{if(!window.marked)return;var t=JSON.parse(document.getElementById('md').textContent);document.getElementById('out').innerHTML=window.marked.parse(t);}}catch(e){{}}}})();</script>\
</body></html>",
        t = html_escape(title),
        p = html_escape(md),
    )
}

/// What to send for a version: (content type, bytes). `raw` gives the file itself (still sandboxed).
pub fn render(format: &str, bytes: Vec<u8>, title: &str, raw: bool) -> (&'static str, Vec<u8>) {
    if raw && format != "md" {
        return (content_type(format), bytes);
    }
    match format {
        "html" => (content_type("html"), bytes),
        "md" if raw => (content_type("md"), bytes),
        "md" => (content_type("html"), wrap_markdown(&String::from_utf8_lossy(&bytes), title).into_bytes()),
        f if f == "svg" || is_image(f) => (content_type("html"), wrap_image(f, &bytes, title).into_bytes()),
        f => (content_type(f), bytes),
    }
}

/// The page tells the app how far it is scrolled and how big its content is, so a comment pin can stay on its spot in the content
/// while the board scrolls or pans (the page is in a sandboxed frame; the app cannot read it). The app can also ask the page to scroll
/// (while the pin button is on, a wheel or a drag lands on the app's pin layer, not on the page). Added only to the frame's copy.
const VIEW_REPORT: &str = "<script data-mb=\"view-report\">(function(){var P=window.parent;if(P===window)return;var de=document.documentElement,sc=null,raf=0,last='';\
function el(){return sc&&sc.isConnected?sc:(document.scrollingElement||de)}\
function m(){raf=0;var s=el(),o={mb:'view',sx:s.scrollLeft,sy:s.scrollTop,sw:s.scrollWidth,sh:s.scrollHeight,iw:innerWidth,ih:innerHeight},k=o.sx+','+o.sy+','+o.sw+','+o.sh+','+o.iw+','+o.ih;if(k!==last){last=k;try{P.postMessage(o,'*')}catch(e){}}}\
function q(){if(!raf)raf=requestAnimationFrame(m)}\
addEventListener('scroll',function(e){var t=e.target;if(t&&t.nodeType===1&&t!==de&&t!==document.body){var r=t.getBoundingClientRect();if(r.width*r.height>=.5*innerWidth*innerHeight&&(t.scrollHeight>t.clientHeight+2||t.scrollWidth>t.clientWidth+2))sc=t}q()},true);\
addEventListener('resize',q);addEventListener('load',q);document.addEventListener('DOMContentLoaded',q);\
try{new ResizeObserver(q).observe(de);document.body&&new ResizeObserver(q).observe(document.body)}catch(e){}\
addEventListener('message',function(e){if(e.source!==P)return;var d=e.data;if(d&&d.mb==='scrollBy'){var s=el();if(s===(document.scrollingElement||de))scrollBy(+d.x||0,+d.y||0);else{s.scrollLeft+=+d.x||0;s.scrollTop+=+d.y||0}}});\
q();setTimeout(q,400);setTimeout(q,1500)})();</script>";

/// A board shown in the review frame gets one extra rule: no backdrop blur. On some Windows graphics setups a blurred
/// glass panel inside a frame is drawn twice, slightly offset (seen on Rob's screen, Desktop view of a game board).
/// The file itself is untouched; Download and `?raw=1` give the original.
pub fn safe_paint(html: Vec<u8>) -> Vec<u8> {
    const RULE: &str = "<style data-mb=\"safe-paint\">*,*::before,*::after{-webkit-backdrop-filter:none!important;backdrop-filter:none!important}</style>";
    put_in_head(html, &format!("{RULE}{VIEW_REPORT}"))
}

/// Every framed copy of a page gets the scroll report (a pin can only follow the page if the page says where it is), with or without the no-blur rule.
pub fn with_view_report(html: Vec<u8>) -> Vec<u8> {
    put_in_head(html, VIEW_REPORT)
}

fn put_in_head(html: Vec<u8>, rule: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(&html).into_owned();
    let lower = text.to_ascii_lowercase();
    match lower.find("</head>") {
        Some(i) => format!("{}{}{}", &text[..i], rule, &text[i..]).into_bytes(),
        None => format!("{rule}{text}").into_bytes(),
    }
}

// ---- Database ----

#[derive(Clone, Debug)]
pub struct Art {
    pub id: i64,
    pub bot_id: String,
    pub title: String,
    pub typ: String,
    pub status: String,
    pub current_version: i64,
    pub message_id: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub kind: String,
    pub job_id: Option<String>,
    pub project_id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Ver {
    pub artifact_id: i64,
    pub version: i64,
    pub format: String,
    pub file: String,
    pub size: i64,
    pub note: String,
    pub created_at: i64,
    pub decision: Option<String>,
    pub comment: Option<String>,
    pub decided_at: Option<i64>,
    pub stage: String,
    pub preview: Option<String>,
    /// JSON `[{ "ok": bool, "text": "..." }]`, measured by the server when the version was published.
    pub checked: Option<String>,
}

const ART_COLS: &str = "id, bot_id, title, type, status, current_version, message_id, created_at, updated_at, deleted_at, COALESCE(kind, 'file'), job_id, project_id";
const VER_COLS: &str = "artifact_id, version, format, file, size, note, created_at, decision, comment, decided_at, stage, preview, checked";

fn art_row(r: &rusqlite::Row) -> rusqlite::Result<Art> {
    Ok(Art { id: r.get(0)?, bot_id: r.get(1)?, title: r.get(2)?, typ: r.get(3)?, status: r.get(4)?, current_version: r.get(5)?, message_id: r.get(6)?, created_at: r.get(7)?, updated_at: r.get(8)?, deleted_at: r.get(9)?, kind: r.get(10)?, job_id: r.get(11)?, project_id: r.get(12)? })
}

fn ver_row(r: &rusqlite::Row) -> rusqlite::Result<Ver> {
    Ok(Ver { artifact_id: r.get(0)?, version: r.get(1)?, format: r.get(2)?, file: r.get(3)?, size: r.get(4)?, note: r.get(5)?, created_at: r.get(6)?, decision: r.get(7)?, comment: r.get(8)?, decided_at: r.get(9)?, stage: r.get(10)?, preview: r.get(11)?, checked: r.get(12)? })
}

pub fn get_art(c: &Connection, id: i64) -> Option<Art> {
    c.query_row(&format!("SELECT {ART_COLS} FROM artifacts WHERE id = ?"), [id], art_row).optional().ok().flatten()
}

pub fn get_ver(c: &Connection, id: i64, version: i64) -> Option<Ver> {
    c.query_row(&format!("SELECT {VER_COLS} FROM artifact_versions WHERE artifact_id = ? AND version = ?"), params![id, version], ver_row).optional().ok().flatten()
}

fn versions(c: &Connection, id: i64) -> Vec<Ver> {
    let mut s = c.prepare(&format!("SELECT {VER_COLS} FROM artifact_versions WHERE artifact_id = ? ORDER BY version")).unwrap();
    s.query_map([id], ver_row).unwrap().flatten().collect()
}

/// What `publish_version` needs. `id` is None for a new artifact.
pub struct NewVersion<'a> {
    pub bot_id: &'a str,
    pub id: Option<i64>,
    pub title: Option<&'a str>,
    pub typ: Option<&'a str>,
    /// `file`, `page`, `design`, `dashboard` or `whiteboard`. None: a new artifact gets it from its type; a new version keeps it.
    pub kind: Option<&'a str>,
    /// The job and sprint it belongs to, stored as given (a job is checked only when a jobs table exists).
    pub job_id: Option<&'a str>,
    pub project_id: Option<&'a str>,
    pub note: &'a str,
    pub stage: &'a str,
    /// The stored format: the file extension, lower case (letters and digits only).
    pub format: &'a str,
    pub bytes: &'a [u8],
    /// An optional preview picture: (format from `check_preview`, bytes).
    pub preview: Option<(&'static str, &'a [u8])>,
}

pub struct Published {
    pub art: Art,
    pub version: i64,
    /// The card of the version before this one, if there was one.
    pub old_message_id: Option<i64>,
}

fn io_err(e: impl std::fmt::Display) -> ApiError {
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("Couldn't save the artifact: {e}"))
}

/// Saves a new artifact or a new version, and the file under `<data_dir>/artifacts/<id>/v<n>.<ext>`.
/// A new version always resets the status to pending. Only the Bot that made an artifact can add to it.
pub fn publish_version(c: &Connection, data_dir: &FsPath, n: &NewVersion) -> Result<Published, ApiError> {
    if n.format.is_empty() || n.format.len() > 10 || !n.format.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(bad("That file type can't be used."));
    }
    let old = n.id.and_then(|i| get_art(c, i)).filter(|a| a.bot_id == n.bot_id);
    let kind = match n.kind {
        Some(k) => check_kind(k).map_err(bad)?,
        None => old.as_ref().map(|a| a.kind.clone()).unwrap_or_else(|| default_kind(n.typ.unwrap_or("other"), n.format).to_string()),
    };
    // A Markdown or text document is a file for the Library even when a Bot asks for a design board.
    let kind = if matches!(n.format, "md" | "txt") && kind == "design" { "file".to_string() } else { kind };
    let checked = if kind == "file" { check_file(n.format, n.bytes) } else { check_content(n.format, n.bytes) };
    checked.map_err(|e| ApiError(if e.contains("over") { StatusCode::PAYLOAD_TOO_LARGE } else { StatusCode::BAD_REQUEST }, e))?;
    if !matches!(n.stage, "wireframe" | "final") {
        return Err(bad("Stage must be wireframe or final."));
    }
    if let Some(j) = n.job_id
        && !job_exists(c, j)
    {
        return Err(bad("There is no job with that id."));
    }
    let facts = json!(measure(n.format, n.bytes)).to_string();
    let tx = c.unchecked_transaction().map_err(io_err)?;
    let t = now();
    let title_in = n.title.map(|t| clip(t, 120)).filter(|t| !t.is_empty());
    let (id, version, old_mid) = match n.id {
        Some(id) => {
            let a = get_art(c, id).filter(|a| a.bot_id == n.bot_id).ok_or_else(|| not_found("Artifact"))?;
            if a.deleted_at.is_some() {
                return Err(conflict(&deleted_msg("The user")));
            }
            let title = title_in.unwrap_or_else(|| a.title.clone());
            let typ = n.typ.map(String::from).unwrap_or_else(|| a.typ.clone());
            c.execute(
                "UPDATE artifacts SET title = ?, type = ?, kind = ?, job_id = COALESCE(?, job_id), project_id = COALESCE(?, project_id), updated_at = ? WHERE id = ?",
                params![title, typ, kind, n.job_id, n.project_id, t, id],
            )
            .map_err(io_err)?;
            (id, a.current_version + 1, a.message_id)
        }
        None => {
            let title = title_in.ok_or_else(|| bad("Add --title \"<title>\"."))?;
            c.execute(
                "INSERT INTO artifacts (bot_id, title, type, kind, job_id, project_id, status, current_version, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, 'pending', 0, ?, ?)",
                params![n.bot_id, title, n.typ.unwrap_or("other"), kind, n.job_id, n.project_id, t, t],
            )
            .map_err(io_err)?;
            (c.last_insert_rowid(), 1, None)
        }
    };
    let file = format!("v{version}.{}", n.format);
    let preview_file = n.preview.map(|(f, _)| format!("v{version}-preview.{f}"));
    let dir = data_dir.join("artifacts").join(id.to_string());
    std::fs::create_dir_all(&dir).map_err(io_err)?;
    std::fs::write(dir.join(&file), n.bytes).map_err(io_err)?;
    if let (Some(pf), Some((_, pb))) = (&preview_file, n.preview) {
        std::fs::write(dir.join(pf), pb).map_err(io_err)?;
    }
    c.execute(
        "INSERT INTO artifact_versions (artifact_id, version, format, file, size, note, created_at, stage, preview, checked) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        params![id, version, n.format, file, n.bytes.len() as i64, clip(n.note, 1000), t, n.stage, preview_file, facts],
    )
    .map_err(io_err)?;
    c.execute("UPDATE artifacts SET current_version = ?, status = 'pending', archived_at = NULL, updated_at = ? WHERE id = ?", params![version, t, id]).map_err(io_err)?;
    tx.commit().map_err(io_err)?;
    Ok(Published { art: get_art(c, id).ok_or_else(|| not_found("Artifact"))?, version, old_message_id: old_mid })
}

/// True when `job` is a real job. With no jobs table yet, any well-formed id passes.
fn job_exists(c: &Connection, job: &str) -> bool {
    let has_table = c.query_row("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'jobs'", [], |_| Ok(())).optional().ok().flatten().is_some();
    !has_table || c.query_row("SELECT 1 FROM jobs WHERE id = ?", [job], |_| Ok(())).optional().ok().flatten().is_some()
}

/// What a Bot hears when it tries to add to an artifact the user deleted.
pub fn deleted_msg(user: &str) -> String {
    format!("{user} deleted that artifact; publish a new one.")
}

/// How long a deleted artifact stays in the Trash: 30 days.
pub const TRASH_MS: i64 = 30 * 24 * 3600 * 1000;

/// Permanently removes artifacts deleted more than 30 days before `now_ms`: rows and stored files
/// (all under `<data_dir>/artifacts/<id>`). Returns how many went.
pub fn purge(c: &Connection, data_dir: &FsPath, now_ms: i64) -> usize {
    let ids: Vec<i64> = {
        let mut st = c.prepare("SELECT id FROM artifacts WHERE deleted_at IS NOT NULL AND deleted_at < ?").unwrap();
        st.query_map([now_ms - TRASH_MS], |r| r.get(0)).unwrap().flatten().collect()
    };
    for id in &ids {
        let _ = std::fs::remove_dir_all(data_dir.join("artifacts").join(id.to_string()));
        super::preview::drop_artifact(data_dir, *id);
        let _ = c.execute("DELETE FROM artifact_versions WHERE artifact_id = ?", [id]);
        let _ = c.execute("DELETE FROM artifacts WHERE id = ?", [id]);
    }
    ids.len()
}

fn conflict(msg: &str) -> ApiError {
    ApiError(StatusCode::CONFLICT, msg.into())
}

/// Records the user's decision on the current version. Returns the updated artifact and its
/// new status. Errors are plain words.
pub fn decide_version(c: &Connection, id: i64, version: i64, decision: &str, comment: &str) -> Result<(Art, &'static str, String), ApiError> {
    let status = status_for(decision).ok_or_else(|| bad("Decision must be approve, changes or reject."))?;
    let comment = clip(comment, 2000);
    if status == "changes" && comment.is_empty() {
        return Err(bad("Say what to change: a comment is required when you request changes."));
    }
    let a = get_art(c, id).ok_or_else(|| not_found("Artifact"))?;
    let v = get_ver(c, id, version).ok_or_else(|| not_found("Version"))?;
    if a.deleted_at.is_some() {
        return Err(conflict("That artifact is in the Trash. Restore it first."));
    }
    if version != a.current_version {
        return Err(conflict("A newer version exists. Review the latest one."));
    }
    // An approved version (a live dashboard, say) can still get changes asked or be rejected later.
    if let Some(d) = &v.decision
        && !(d == "approved" && status != "approved")
    {
        return Err(conflict("You already decided on this version."));
    }
    let t = now();
    c.execute("UPDATE artifact_versions SET decision = ?, comment = ?, decided_at = ? WHERE artifact_id = ? AND version = ?", params![status, comment, t, id, version]).map_err(io_err)?;
    c.execute("UPDATE artifacts SET status = ?, updated_at = ? WHERE id = ?", params![status, t, id]).map_err(io_err)?;
    Ok((get_art(c, id).ok_or_else(|| not_found("Artifact"))?, status, comment))
}

/// Undoes a reject: the latest version is ready to review again. Its refresh stays paused until the
/// owner resumes it.
pub fn reopen(c: &Connection, id: i64) -> Result<Art, ApiError> {
    let a = get_art(c, id).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("Artifact"))?;
    if a.status != "rejected" {
        return Err(conflict("Only a rejected board can be restored."));
    }
    let t = now();
    c.execute("UPDATE artifact_versions SET decision = NULL, comment = NULL, decided_at = NULL WHERE artifact_id = ? AND version = ?", params![id, a.current_version]).map_err(io_err)?;
    c.execute("UPDATE artifacts SET status = 'pending', archived_at = NULL, updated_at = ? WHERE id = ?", params![t, id]).map_err(io_err)?;
    c.execute(&format!("UPDATE live_feeds SET {} WHERE artifact_id = ? AND stop_reason = 'rejected'", super::live::RESTORE_SET), [id]).ok();
    get_art(c, id).ok_or_else(|| not_found("Artifact"))
}

// ---- JSON ----

/// A page height from the Bot, in px: a number only, clamped to 200..=20000.
pub fn clamp_height(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str().and_then(|s| s.trim().trim_end_matches("px").parse().ok())).map(|h| h.clamp(200, 20000))
}

fn heights(c: &Connection, id: i64, version: i64) -> (Option<i64>, Option<i64>) {
    c.query_row("SELECT height, phone_height FROM artifact_versions WHERE artifact_id = ? AND version = ?", params![id, version], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or((None, None))
}

fn ver_json(v: &Ver) -> Value {
    json!({
        "version": v.version, "format": v.format, "size": v.size, "note": v.note, "createdAt": v.created_at,
        "decision": v.decision, "comment": v.comment, "decidedAt": v.decided_at, "stage": v.stage,
        "preview": v.preview.is_some(), "thumb": thumb_url(v), "checked": checked_json(v),
    })
}

/// The measured facts of a version, `[]` for versions made before facts existed.
fn checked_json(v: &Ver) -> Value {
    v.checked.as_deref().and_then(|c| serde_json::from_str::<Value>(c).ok()).filter(Value::is_array).unwrap_or_else(|| json!([]))
}

/// The URL of a version's preview picture, if it has one.
fn thumb_url(v: &Ver) -> Option<String> {
    v.preview.as_ref().map(|_| format!("/api/artifacts/{}/v/{}/preview", v.artifact_id, v.version))
}

fn art_json(app: &App, a: &Art, vs: Option<&[Ver]>) -> Value {
    let bot = app.db.bot(&a.bot_id);
    let cur = app.db.with(|c| get_ver(c, a.id, a.current_version));
    let stage = cur.as_ref().map(|v| v.stage.clone()).unwrap_or_else(|| "final".into());
    let mut j = json!({
        "format": cur.as_ref().map(|v| v.format.clone()), "preview": cur.as_ref().is_some_and(|v| v.preview.is_some()), "thumb": cur.as_ref().and_then(thumb_url),
        "stage": stage, "id": a.id, "botId": a.bot_id, "bot": bot.map(|b| b.name).unwrap_or_default(), "title": a.title, "type": a.typ,
        "status": a.status, "currentVersion": a.current_version, "messageId": a.message_id, "createdAt": a.created_at, "updatedAt": a.updated_at,
        // The review contract: `state` is review | approved | changes | rejected (the stored `pending` is `review`).
        "state": state_for_status(&a.status), "kind": a.kind, "version": a.current_version, "versions": a.current_version, "openComments": app.db.with(|c| super::board_comments::open_count(c, a.id)),
        "jobId": a.job_id, "projectId": a.project_id, "checked": cur.as_ref().map(checked_json).unwrap_or_else(|| json!([])),
    });
    // Live dashboards: when the data last changed and how it refreshes (null when not live).
    j["live"] = app.db.with(|c| super::live::live_json(c, a.id));
    if let Some(d) = a.deleted_at {
        j["deletedAt"] = json!(d);
        j["purgeAt"] = json!(d + TRASH_MS);
    }
    if let Some(vs) = vs {
        // One artifact: `versions` is the full history (the web app reads it); `versionCount` is the number.
        j["versions"] = json!(vs
            .iter()
            .map(|v| {
                let mut x = ver_json(v);
                let (h, ph) = app.db.with(|c| heights(c, v.artifact_id, v.version));
                x["height"] = json!(h);
                x["phoneHeight"] = json!(ph);
                x
            })
            .collect::<Vec<_>>());
        j["versionCount"] = json!(a.current_version);
    }
    j
}

fn card_json(a: &Art, version: i64, status: &str, stage: &str) -> Value {
    json!({ "title": format!("Review: {}", a.title), "artifact": { "id": a.id, "version": version, "type": a.typ, "kind": a.kind, "status": status, "title": a.title, "stage": stage } })
}

pub fn user_name(app: &App) -> String {
    super::settings::get(app, "user_name").filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "Rob".into())
}

fn changed(app: &App, a: &Art) {
    app.send(json!({ "type": "artifact", "id": a.id, "botId": a.bot_id, "status": a.status, "version": a.current_version }));
}

// ---- Handlers ----

/// Bot: `botctl artifact publish`. Body `{ from, path, title?, type?, note?, id? }`. Returns at once.
async fn publish(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = from_bot(&app, &v)?;
    let path = v["path"].as_str().unwrap_or("");
    let (real, _) = super::files::resolve_shareable(&app.cfg.workspace, &app.cfg.data_dir, path).map_err(bad)?;
    let name = real.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let kind_in = match v["kind"].as_str().map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => Some(check_kind(k).map_err(bad)?),
        None => None,
    };
    let ref_in = |key: &str| -> Result<Option<String>, ApiError> {
        match &v[key] {
            Value::Null => Ok(None),
            x => {
                let t = x.as_str().map(String::from).or_else(|| x.as_i64().map(|n| n.to_string())).unwrap_or_default();
                if t.trim().is_empty() { Ok(None) } else { check_ref(&t).map(Some).map_err(bad) }
            }
        }
    };
    let (job_id, project_id) = (ref_in("job")?, ref_in("project")?);
    // A file in any format is only for kind `file` (new, or a new version of a file).
    let id_in = match &v["id"] {
        Value::Null => None,
        x => x.as_i64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())),
    };
    let old_kind = id_in.and_then(|i| app.db.with(|c| get_art(c, i))).filter(|a| a.bot_id == bot.id).map(|a| a.kind);
    // A new version never turns a board into a whiteboard (or a design canvas), nor one of them into anything else: publish a new board instead.
    let is_scene = |k: &str| k == "whiteboard" || k == "canvas";
    let noun = |k: &str| if k == "canvas" { "design" } else { "whiteboard" };
    if let (Some(k), Some(o)) = (kind_in.as_deref(), old_kind.as_deref())
        && k != o
        && (is_scene(k) || is_scene(o))
    {
        return Err(bad(&if is_scene(o) {
            format!("That board is a {n}, and a {n} stays one. Publish the other kind as a new board (leave out --id).", n = noun(o))
        } else {
            format!("That board is not a {n}, and it cannot become one. Publish the {n} as a new board (leave out --id).", n = noun(k))
        }));
    }
    let want_file = kind_in.as_deref().or(old_kind.as_deref()) == Some("file");
    // A whiteboard or design canvas is a .json scene (see `board`, `canvas`): checked here, then stored as a small page the kit draws.
    let type_scene: Option<&'static str> = v["type"].as_str().map(|t| t.trim().to_lowercase()).and_then(|t| ["whiteboard", "canvas"].into_iter().find(|k| *k == t));
    let scene_kind: Option<&'static str> = if want_file {
        None
    } else {
        match kind_in.as_deref() {
            Some(k) => ["whiteboard", "canvas"].into_iter().find(|x| *x == k),
            None => old_kind.as_deref().and_then(|o| ["whiteboard", "canvas"].into_iter().find(|x| *x == o)).or(type_scene),
        }
    };
    let want_board = scene_kind.is_some();
    // A scene board is known by its kind only. A type that says one thing and a kind that says another is refused (never guessed).
    let typ_in = v["type"].as_str().map(str::trim).filter(|t| !t.is_empty());
    let eff_kind = kind_in.as_deref().or(old_kind.as_deref());
    if type_scene.is_some_and(|t| eff_kind.is_some_and(|k| k != t)) || scene_kind.is_some_and(|sk| typ_in.is_some_and(|t| !t.eq_ignore_ascii_case(sk))) {
        let sk = scene_kind.or(type_scene).unwrap_or("whiteboard");
        return Err(bad(&format!("A {} has the kind and the type `{sk}`. Use `--kind {sk}` alone (or `--type {sk}` alone); do not mix it with another kind or type.", noun(sk))));
    }
    if let Some(sk) = scene_kind
        && !name.to_lowercase().ends_with(".json")
    {
        return Err(bad(&format!("A {} is a .json scene file. Read `botctl artifact guide {sk}`.", noun(sk))));
    }
    let format = match format_for(&name) {
        _ if want_board => "html".to_string(),
        Some(f) => f.to_string(),
        None if want_file => format_for_file(&name).ok_or_else(|| bad("That file's extension can't be used. Rename it with a plain extension like .docx."))?,
        None => return Err(bad("Artifacts can be html, svg, md, png, jpg, webp or gif files. For any other file use `botctl hand-in <file>` (or `--kind file`).")),
    };
    let limit = if want_file { MAX_FILE } else if scene_kind == Some("canvas") { canvas::MAX_SCENE as u64 } else if want_board { board::MAX_SCENE as u64 } else { MAX_SIZE };
    let size = std::fs::metadata(&real).map_err(io_err)?.len();
    if size > limit && want_board {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, format!("That scene is over {} KB. Split it into two {}.", limit / 1024, if scene_kind == Some("canvas") { "designs" } else { "boards" })));
    }
    if size > limit {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, format!("That file is over {} MB. Make it smaller.", limit / 1024 / 1024)));
    }
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(real)).await.ok().and_then(|r| r.ok()).ok_or_else(|| bad("Can't read that file."))?;
    let bytes = if let Some(sk) = scene_kind {
        let guide = format!("Read `botctl artifact guide {sk}`.");
        let scene: Value = serde_json::from_slice(&bytes).map_err(|_| bad(&format!("That file is not valid JSON. {guide}")))?;
        let fallback = if sk == "canvas" { "Design" } else { "Whiteboard" };
        let shown = v["title"].as_str().map(|t| clip(t, 120)).filter(|t| !t.is_empty()).or_else(|| id_in.and_then(|i| app.db.with(|c| get_art(c, i))).filter(|a| a.bot_id == bot.id).map(|a| a.title)).unwrap_or_else(|| fallback.into());
        if sk == "canvas" {
            let scene = canvas::validate_scene(&scene).map_err(bad)?;
            canvas::scene_page(&shown, &scene).into_bytes()
        } else {
            let scene = board::validate_scene(&scene).map_err(bad)?;
            board::scene_page(&shown, &scene).into_bytes()
        }
    } else {
        bytes
    };
    let id = match &v["id"] {
        Value::Null => None,
        x => Some(x.as_i64().or_else(|| x.as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| bad("--id must be an artifact number."))?),
    };
    if let Some(i) = id
        && !super::seats::may_publish_over(&app, &bot.id, i)
    {
        return Err(bad("Publish it as a new page."));
    }
    if let Some(i) = id
        && app.db.with(|c| get_art(c, i)).is_some_and(|a| a.bot_id == bot.id && a.deleted_at.is_some())
    {
        return Err(conflict(&deleted_msg(&user_name(&app))));
    }
    let typ = match v["type"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => Some(check_type(t).map_err(bad)?),
        None => None,
    };
    // A new artifact with no type is "other"; a new version keeps the old type.
    let typ_new = if id.is_none() { Some(typ.clone().unwrap_or_else(|| scene_kind.unwrap_or("other").to_string())) } else { typ };
    let stage = match v["stage"].as_str().map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()) {
        Some(x) => check_stage(&x).map_err(bad)?,
        None => "final",
    };
    // The optional preview picture: same safe path rules, at most 2 MB, an image.
    let preview = match v["preview"].as_str().map(str::trim).filter(|p| !p.is_empty()) {
        None => None,
        Some(pp) => {
            let (preal, _) = super::files::resolve_shareable(&app.cfg.workspace, &app.cfg.data_dir, pp).map_err(bad)?;
            let pname = preal.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if std::fs::metadata(&preal).map_err(io_err)?.len() > MAX_PREVIEW {
                return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, format!("The preview is over {} MB. Make it smaller.", MAX_PREVIEW / 1024 / 1024)));
            }
            let pbytes = tokio::task::spawn_blocking(move || std::fs::read(preal)).await.ok().and_then(|r| r.ok()).ok_or_else(|| bad("Can't read the preview file."))?;
            let pf = check_preview(&pname, &pbytes).map_err(bad)?;
            Some((pf, pbytes))
        }
    };
    // A whiteboard whose newest version is the owner's own edit: the reply will tell the Bot to read it (see `board::edited_first_note`).
    let edited_before = id.and_then(|i| app.db.with(|c| board::newest_is_owner_edit(c, &app.cfg.data_dir, i, &bot.id)));
    let p = app
        .db
        .with(|c| {
            publish_version(
                c,
                &app.cfg.data_dir,
                &NewVersion { bot_id: &bot.id, id, title: v["title"].as_str(), typ: typ_new.as_deref(), kind: kind_in.as_deref(), job_id: job_id.as_deref(), project_id: project_id.as_deref(), note: v["note"].as_str().unwrap_or(""), stage, format: &format, bytes: &bytes, preview: preview.as_ref().map(|(f, b)| (*f, b.as_slice())) },
            )
        })?;
    let a = p.art;
    super::seats::artifact_made(&app, &bot.id, a.id, p.version); // SEATS: a seat's run that published this gets a read-only note
    // The job (and sprint) this belongs to, when the Bot names one. A new version keeps the old ones.
    for (key, col) in [("job", "job_id"), ("project", "project_id")] {
        if let Some(x) = v[key].as_str().map(str::trim).filter(|x| !x.is_empty() && x.len() <= 64) {
            app.db.with(|c| c.execute(&format!("UPDATE artifacts SET {col} = ? WHERE id = ?"), params![x, a.id])).ok();
        }
    }
    // How tall the page is, so the app draws the frame without scrolling inside (pins stay put).
    let (h, ph) = (clamp_height(&v["height"]), clamp_height(&v["phoneHeight"]));
    if h.is_some() || ph.is_some() {
        app.db.with(|c| c.execute("UPDATE artifact_versions SET height = ?, phone_height = ? WHERE artifact_id = ? AND version = ?", params![h, ph, a.id, p.version])).ok();
    }
    // One card per version in the chat. The older card says it was replaced.
    let m = app.post_card(&bot.id, &card_json(&a, p.version, "pending", stage));
    app.db.with(|c| c.execute("UPDATE artifacts SET message_id = ? WHERE id = ?", params![m.id, a.id])).ok();
    if let Some(old) = p.old_message_id
        && let Some(om) = app.db.message(old)
        && let Some(mut q) = om.question.clone()
        && q["artifact"]["status"] == "pending"
    {
        q["artifact"]["status"] = json!("superseded");
        app.db.set_question(old, &q);
        app.push_message(&app.db.message(old).unwrap_or(om));
    }
    // One "Waiting on you" item per artifact: a new version moves the open one to the new card.
    let detail = format!("{} v{}{}", a.typ, p.version, if v["note"].as_str().is_some_and(|n| !n.trim().is_empty()) { format!(": {}", clip(v["note"].as_str().unwrap_or(""), 300)) } else { String::new() });
    let title = format!("Review: {}", a.title);
    // AUTO MODE: the version shows in chat as a quiet notice. It never lands on "Waiting on you", and an older open item is closed.
    if super::settings::auto_mode(&app) {
        if let Some(old) = p.old_message_id {
            waiting::close_for_message(&app, old, "auto");
        }
    } else {
        let moved = p.old_message_id.is_some_and(|old| waiting::move_review(&app, old, m.id, &title, &detail));
        if !moved {
            waiting::add_review(&app, &bot.id, &title, &detail, m.id);
        }
    }
    activity::log(&app, Some(&bot.id), "artifact", &format!("{} published \"{}\" v{} for your review", bot.name, a.title, p.version), None, Some(&a.id.to_string()));
    changed(&app, &a);
    let mut text = published_text(&user_name(&app), a.id, &a.title, p.version);
    if super::settings::auto_mode(&app) {
        // Auto mode: the version is out and nothing waits on a review. The owner can still comment or ask for changes.
        text = format!(
            "Published artifact {} \"{}\" v{}. It is in the chat as a notice; nobody has to approve it, so carry on. To revise it later, publish again with --id {}. If you mention it in your reply, use this link and no file path: {}",
            a.id, a.title, p.version, a.id, link_text(&a.title, "board", a.id)
        );
    }
    if let Some(n) = edited_before {
        text += &if a.kind == "canvas" { canvas::edited_first_note(&user_name(&app), a.id, n) } else { board::edited_first_note(&user_name(&app), a.id, n) };
    }
    if stage == "wireframe" {
        if super::settings::auto_mode(&app) {
            text += &format!(" This is a wireframe. Don't wait: build the polished version now and publish it with --id {} --stage final.", a.id);
        } else {
            text += &format!(" This is a wireframe. Once it is approved, build the polished version and publish it with --id {} --stage final.", a.id);
        }
    }
    Ok(text)
}

/// Owner: a new, empty Markdown Doc, with no Bot work needed. Body `{ botId?, title? }`. The Doc belongs to that Bot (the main Bot when none).
/// Returns `{ id }`; the app opens it in Edit.
async fn new_doc(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let bot_id = match v["botId"].as_str().map(str::trim).filter(|b| !b.is_empty()) {
        Some(b) => app.db.bots().into_iter().find(|x| x.id == b).map(|x| x.id).ok_or_else(|| not_found("Bot"))?,
        None => app.db.main_bot().map(|b| b.id).ok_or_else(|| bad("There is no Bot yet."))?,
    };
    let title = v["title"].as_str().map(|t| clip(t, 120)).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "Untitled".into());
    let body = format!("# {title}\n\n");
    let p = app
        .db
        .with(|c| {
            publish_version(
                c,
                &app.cfg.data_dir,
                &NewVersion { bot_id: &bot_id, id: None, title: Some(&title), typ: Some("other"), kind: Some("file"), job_id: None, project_id: None, note: "", stage: "final", format: "md", bytes: body.as_bytes(), preview: None },
            )
        })?;
    // A Doc you start yourself is not waiting on your review.
    app.db.with(|c| c.execute("UPDATE artifacts SET status = 'approved' WHERE id = ? AND status = 'pending'", params![p.art.id])).ok();
    changed(&app, &p.art);
    Ok(Json(json!({ "id": p.art.id })))
}

/// The design kit: pinned open-source files served at `/kit/<name>` without a login. Only these names exist.
pub(crate) const KIT: &[(&str, &[u8], &str)] = &[
    ("tailwind-3.4.17.js", include_bytes!("../../../web/kit/tailwind-3.4.17.js"), "text/javascript; charset=utf-8"),
    ("chart-4.4.1.umd.min.js", include_bytes!("../../../web/kit/chart-4.4.1.umd.min.js"), "text/javascript; charset=utf-8"),
    ("lucide-0.468.0.min.js", include_bytes!("../../../web/kit/lucide-0.468.0.min.js"), "text/javascript; charset=utf-8"),
    ("inter-latin-variable.woff2", include_bytes!("../../../web/kit/inter-latin-variable.woff2"), "font/woff2"),
    ("inter.css", include_bytes!("../../../web/kit/inter.css"), "text/css; charset=utf-8"),
    ("components.html", include_bytes!("../../../web/kit/components.html"), "text/html; charset=utf-8"),
    ("live.js", include_bytes!("../../../web/kit/live.js"), "text/javascript; charset=utf-8"),
    ("whiteboard-1.js", include_bytes!("../../../web/kit/whiteboard-1.js"), "text/javascript; charset=utf-8"),
    ("design-1.js", include_bytes!("../../../web/kit/design-1.js"), "text/javascript; charset=utf-8"),
    ("LICENSES.md", include_bytes!("../../../web/kit/LICENSES.md"), "text/markdown; charset=utf-8"),
];

pub fn kit_names() -> Vec<&'static str> {
    KIT.iter().map(|(n, _, _)| *n).collect()
}

async fn kit_file(Path(name): Path<String>) -> Result<Response, ApiError> {
    let (_, bytes, ct) = KIT.iter().find(|(n, _, _)| *n == name).ok_or_else(|| not_found("File"))?;
    let mut res = Response::new(Body::from(*bytes));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ct));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    // Sandboxed pages have an empty origin, so fonts need CORS to load.
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static("cross-origin"));
    if ct.starts_with("text/html") {
        h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    }
    Ok(res)
}

/// A browser asks first (a preflight) when a page adds its own header to a request for a kit file, for example a login header set
/// for every request. The kit is open to all, so the answer is always yes for a plain GET.
async fn kit_preflight() -> Response {
    let mut res = Response::new(Body::empty());
    *res.status_mut() = axum::http::StatusCode::NO_CONTENT;
    let h = res.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET"));
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("authorization"));
    h.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("86400"));
    res
}

/// Bot: `botctl artifact list`. Plain text, its own artifacts.
async fn bot_list(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = from_bot(&app, &v)?;
    let rows: Vec<Art> = app.db.with(|c| {
        let mut s = c.prepare(&format!("SELECT {ART_COLS} FROM artifacts WHERE bot_id = ? AND deleted_at IS NULL ORDER BY updated_at DESC, id DESC LIMIT 100")).unwrap();
        s.query_map([&bot.id], art_row).unwrap().flatten().collect()
    });
    if rows.is_empty() {
        return Ok("You have no artifacts yet. Publish one with `botctl artifact publish --file <path> --title \"<title>\"`.".into());
    }
    fn label(s: &str) -> &str {
        match s {
            "pending" => "waiting for review",
            "changes" => "changes requested",
            o => o,
        }
    }
    Ok(rows.iter().map(|a| format!("{}  v{}  {}  {}  \"{}\"", a.id, a.current_version, a.typ, label(&a.status), a.title)).collect::<Vec<_>>().join("\n"))
}

async fn list(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let trash = q.get("trash").is_some_and(|t| t == "1");
    let mut sql = format!("SELECT {ART_COLS} FROM artifacts WHERE deleted_at IS {}NULL", if trash { "NOT " } else { "" });
    if !trash {
        sql += if q.get("archived").is_some_and(|t| t == "1") { " AND archived_at IS NOT NULL" } else { " AND archived_at IS NULL" };
    }
    let mut args: Vec<String> = Vec::new();
    if let Some(st) = q.get("state").map(String::as_str).filter(|s| !s.is_empty() && *s != "all") {
        let s = status_for_state(st).ok_or_else(|| bad("state must be review, approved, changes or rejected."))?;
        sql += " AND status = ?";
        args.push(s.to_string());
    }
    if let Some(k) = q.get("kind").filter(|k| !k.is_empty()) {
        sql += " AND COALESCE(kind, 'file') = ?";
        args.push(check_kind(k).map_err(bad)?);
    }
    if let Some(j) = q.get("job").filter(|j| !j.is_empty()) {
        sql += " AND job_id = ?";
        args.push(j.clone());
    }
    if let Some(pj) = q.get("project").filter(|p| !p.is_empty()) {
        sql += " AND project_id = ?";
        args.push(pj.clone());
    }
    if let Some(s) = q.get("status").map(String::as_str).filter(|s| !s.is_empty() && *s != "all") {
        let s = if s == "waiting" { "pending" } else { s };
        sql += " AND status = ?";
        args.push(s.to_string());
    }
    if let Some(b) = q.get("bot").filter(|b| !b.is_empty()) {
        sql += " AND bot_id = ?";
        args.push(b.clone());
    }
    // A job's results, in the job contract's Result shape (docs/jobs-contract.md).
    let job = q.get("job").filter(|j| !j.is_empty());
    if let Some(j) = job {
        sql += " AND job_id = ?";
        args.push(j.clone());
    }
    // `order=oldest` is the "To review" row: what has waited longest comes first.
    let oldest = q.get("order").is_some_and(|o| o == "oldest");
    sql += if trash {
        " ORDER BY deleted_at DESC, id DESC LIMIT 500"
    } else if oldest {
        " ORDER BY updated_at ASC, id ASC LIMIT 500"
    } else {
        " ORDER BY updated_at DESC, id DESC LIMIT 500"
    };
    let rows: Vec<Art> = app.db.with(|c| {
        let mut s = c.prepare(&sql).unwrap();
        s.query_map(rusqlite::params_from_iter(args.iter()), art_row).unwrap().flatten().collect()
    });
    if job.is_some() {
        return Ok(Json(json!(rows.iter().map(|a| result_json(&app, a)).collect::<Vec<_>>())));
    }
    Ok(Json(json!(rows.iter().map(|a| with_archived(&app, a, art_json(&app, a, None))).collect::<Vec<_>>())))
}

/// Adds `"archived": bool` to an artifact's json (read with its own small query).
fn with_archived(app: &App, a: &Art, mut j: Value) -> Value {
    let archived = app.db.with(|c| c.query_row("SELECT archived_at IS NOT NULL FROM artifacts WHERE id = ?", [a.id], |r| r.get::<_, bool>(0))).unwrap_or(false);
    j["archived"] = json!(archived);
    j
}

/// An artifact as a job's Result (docs/jobs-contract.md, "Result (A2)").
pub fn result_json(app: &App, a: &Art) -> Value {
    let j = art_json(app, a, None);
    let feed = app.db.with(|c| super::live::get_feed(c, a.id));
    let (mode, every, cost, per) = match &feed {
        Some(f) => (f.mode.as_str(), if f.every_min > 0 { json!(f.every_min) } else { Value::Null }, f.spent_usd, if f.runs > 0 { f.spent_usd / f.runs as f64 } else { 0.0 }),
        None => ("none", Value::Null, 0.0, 0.0),
    };
    let mode = if mode == "costs" { "script" } else { mode };
    json!({
        "id": a.id, "kind": result_kind(&a.typ), "title": a.title, "ref": format!("/api/artifacts/{}", a.id), "thumb": j["thumb"],
        "state": result_state(&a.status, feed.as_ref().is_some_and(|f| !f.paused)), "updatedAt": j["live"]["updatedAt"].as_i64().unwrap_or(a.updated_at).max(a.updated_at),
        "refresh": { "mode": mode, "everyMin": every }, "costUsd": cost, "refreshCostUsd": per, "jobId": j["jobId"], "projectId": j["projectId"],
        "openComments": app.db.with(|c| super::board_comments::open_count(c, a.id)),
    })
}

/// The contract's result kind for an artifact type.
pub fn result_kind(typ: &str) -> &'static str {
    match typ {
        "dashboard" => "dashboard",
        "whiteboard" => "whiteboard",
        "canvas" => "canvas",
        "document" | "other" => "page",
        _ => "design",
    }
}

/// The contract's result state for an artifact status.
pub fn result_state(status: &str, live: bool) -> &'static str {
    match status {
        "pending" => "review",
        "changes" => "changes",
        "approved" if live => "live",
        "approved" => "approved",
        "rejected" => "rejected",
        _ => "none",
    }
}

async fn get_one(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let (a, vs) = app.db.with(|c| get_art(c, id).filter(|a| a.deleted_at.is_none()).map(|a| (a, versions(c, id)))).ok_or_else(|| not_found("Artifact"))?;
    Ok(Json(with_archived(&app, &a, art_json(&app, &a, Some(&vs)))))
}

/// User: `{ version, decision: "approve" | "changes" | "reject", comment? }`. Goes through `review_version`.
async fn decide(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let version = v["version"].as_i64().ok_or_else(|| bad("Say which version."))?;
    let comments: Vec<Value> = v["comments"].as_array().cloned().unwrap_or_default();
    Ok(Json(review_view(&app, id, Some(version), v["decision"].as_str().unwrap_or(""), v["comment"].as_str().unwrap_or(""), &comments, v["view"].as_str().unwrap_or(""))?))
}

fn setting_ms(app: &App, key: &str, default: u64) -> u64 {
    super::settings::get(app, key).and_then(|s| s.trim().parse().ok()).unwrap_or(default)
}

/// The one review door. The owner's verdict on the newest version of result `result_id`
/// (an artifact today, any kind of result): `action` is `approve`, `changes`, `reject` or `comment`.
/// Records it, stores any pinned comments (`board_comments`), updates the chat card, the "Waiting on
/// you" item and the activity, and holds the Bot's note for a few seconds so it can be undone
/// (`undo_verdict`); an undo drops the comments that came with the verdict too. `comment` sends the
/// comments alone, at once, as one note. A reject starts no run and stops any live refresh.
pub fn review(app: &Arc<App>, result_id: i64, action: &str, text: &str, comments: &[Value]) -> Result<Value, ApiError> {
    review_version(app, result_id, None, action, text, comments)
}

/// Like `review`, for a named version (the decide route says which version the owner was looking at).
pub fn review_version(app: &Arc<App>, id: i64, version: Option<i64>, action: &str, text: &str, comments: &[Value]) -> Result<Value, ApiError> {
    review_view(app, id, version, action, text, comments, "")
}

/// Like `review_version`, with the `view` the comments were made on: "desktop" (the default), "phone",
/// or a page ("p3", or "page 3").
pub fn review_view(app: &Arc<App>, id: i64, version: Option<i64>, action: &str, text: &str, comments: &[Value], view: &str) -> Result<Value, ApiError> {
    if !matches!(action, "approve" | "changes" | "reject" | "comment") {
        return Err(bad("Action must be approve, changes, reject or comment."));
    }
    let view = &super::board_comments::check_view(super::board_comments::view_arg(view).as_deref()).map_err(bad)?;
    let version = match version {
        Some(v) => v,
        None => app.db.with(|c| get_art(c, id)).ok_or_else(|| not_found("Artifact"))?.current_version,
    };
    if action == "comment" {
        return super::board_comments::add_comments(app, id, version, view, comments);
    }
    // Pinned comments are checked first: a bad one refuses the whole verdict before anything changes.
    let raw = Value::Array(comments.to_vec());
    if !comments.is_empty() {
        super::board_comments::check_batch(&raw).map_err(bad)?;
    }
    let mut text = text.trim().to_string();
    if !comments.is_empty() && text.is_empty() && action == "changes" {
        text = "See the comments below".into();
    }
    let (a, status, _) = app.db.with(|c| decide_version(c, id, version, action, &text))?;
    let at = app.db.with(|c| get_ver(c, a.id, version)).and_then(|v| v.decided_at).unwrap_or(0);
    if !comments.is_empty() {
        // Stored now, so the pins show at once; tied to this verdict, so an undo takes them back.
        app.db.with(|c| super::board_comments::store_held(c, id, version, view, &raw, at)).map_err(bad)?;
        app.send(json!({ "type": "boardComment", "id": a.id }));
    }
    if status == "rejected" {
        // Any refresh and its cost stop at once.
        super::live::stop_rejected(app, id);
    }
    // Update the card in the chat, close the waiting item, tell the web app.
    set_card_status(app, &a, status);
    if let Some(mid) = a.message_id {
        waiting::close_for_message(app, mid, outcome_label(status));
        // SEATS: a review card raised in a seat run is settled here (there is no card button), so the seat's line moves on.
        if let Some(card) = app.db.message(mid) {
            super::seats::settle_waiting(app, &card, status == "approved");
        }
    }
    super::requests::settle_stale(app);
    app.push_bot(&a.bot_id);
    let kind = if status == "approved" { "approved" } else { "artifact" };
    let verb = match status {
        "approved" => "approved",
        "changes" => "asked for changes on",
        _ => "rejected",
    };
    activity::log(app, Some(&a.bot_id), kind, &format!("You {verb} \"{}\" v{version}", a.title), None, Some(&a.id.to_string()));
    changed(app, &a);
    // The decision reaches the Bot as a new message, but only after the undo hold.
    schedule_note(app, a.id, version, at);
    Ok(json!({ "ok": true, "status": status, "state": state_for_status(status), "version": version, "undoUntil": at + setting_ms(app, "artifact_undo_ms", UNDO_MS) as i64 }))
}

/// The verdict text plus the owner's comments, each as "- <text>" (500 characters at most), and the view.
pub fn with_comments(text: &str, comments: &[Value], view: &str) -> String {
    let mut out = text.trim().to_string();
    let view = clip(view, 40);
    let lines: Vec<String> = comments.iter().filter_map(|c| c["text"].as_str().or_else(|| c.as_str())).map(|t| clip(t, 500)).filter(|t| !t.is_empty()).map(|t| format!("- {t}")).collect();
    if !lines.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        if !view.is_empty() {
            out += &format!("(on the {view} view)\n");
        }
        out += &lines.join("\n");
    }
    out
}

fn outcome_label(status: &str) -> &'static str {
    match status {
        "approved" => "Approved",
        "changes" => "Changes requested",
        _ => "Rejected",
    }
}

/// Delivers the verdict's note to the Bot after the hold (setting `artifact_note_delay_ms`, 10 s).
fn schedule_note(app: &Arc<App>, id: i64, version: i64, decided_at: i64) {
    let delay = setting_ms(app, "artifact_note_delay_ms", NOTE_DELAY_MS);
    let app = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
        send_note(&app, id, version, decided_at);
    });
}

/// Sends the Bot its note for a verdict, once, unless the verdict was undone (or replaced) meanwhile.
/// The comments that came with the verdict go in the same note, numbered as on the board. A reject of
/// a board starts no run: it is marked delivered and the Bot reads it in its prompt at its next run.
/// Returns whether a note went out.
pub fn send_note(app: &Arc<App>, id: i64, version: i64, decided_at: i64) -> bool {
    let claimed = app
        .db
        .with(|c| {
            c.execute(
                "UPDATE artifact_versions SET note_sent = 1 WHERE artifact_id = ? AND version = ? AND decision IS NOT NULL AND decided_at = ? AND note_sent = 0",
                params![id, version, decided_at],
            )
        })
        .unwrap_or(0);
    if claimed != 1 {
        return false;
    }
    let Some((a, v)) = app.db.with(|c| get_art(c, id).zip(get_ver(c, id, version))) else { return false };
    if a.deleted_at.is_some() {
        return false;
    }
    // A rejected board (design, dashboard, whiteboard) starts no run: the Bot reads it in its prompt at its next run.
    if v.decision.as_deref() == Some("rejected") && matches!(a.kind.as_str(), "design" | "dashboard" | "whiteboard" | "canvas") {
        return false;
    }
    let mut text = decision_text(&user_name(app), a.id, &a.title, version, v.decision.as_deref().unwrap_or(""), v.comment.as_deref().unwrap_or(""), &v.stage);
    let (view, pins) = app.db.with(|c| super::board_comments::held_items(c, id, version, decided_at));
    let shown = decision_shown(&a.title, v.decision.as_deref().unwrap_or(""), &v.stage, v.comment.as_deref().unwrap_or(""), &super::board_comments::plain_comment_lines(&view, &pins));
    if !pins.is_empty() {
        text = format!("{text}\nThe comments, numbered as on the board:\n{}\n{}", super::board_comments::comment_lines(&view, &pins), super::board_comments::reply_hint());
    }
    let msg = app.db.add_message_plain(&a.bot_id, "user", &shown, &text, Some("review"), Some("queued"));
    app.push_message(&msg);
    app.enqueue(msg);
    true
}

/// Takes back the owner's last verdict on the newest version, if it was made less than 15 s ago
/// (setting `artifact_undo_ms`) and the Bot has not been told yet. The artifact is "waiting for you" again;
/// the comments that came with the verdict are dropped, and an undone reject lets a live refresh go back
/// to how it was.
pub fn undo_verdict(app: &Arc<App>, id: i64) -> Result<Value, ApiError> {
    let a = app.db.with(|c| get_art(c, id)).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("Artifact"))?;
    let v = app.db.with(|c| get_ver(c, id, a.current_version)).ok_or_else(|| not_found("Version"))?;
    let Some(old) = v.decision.clone() else { return Err(conflict("There is nothing to undo.")) };
    let since = now() - setting_ms(app, "artifact_undo_ms", UNDO_MS) as i64;
    let n = app
        .db
        .with(|c| {
            c.execute(
                "UPDATE artifact_versions SET decision = NULL, comment = NULL, decided_at = NULL WHERE artifact_id = ? AND version = ? AND decision IS NOT NULL AND note_sent = 0 AND decided_at >= ?",
                params![id, a.current_version, since],
            )
        })
        .map_err(io_err)?;
    if n != 1 {
        let sent = app.db.with(|c| c.query_row("SELECT note_sent FROM artifact_versions WHERE artifact_id = ? AND version = ?", params![id, a.current_version], |r| r.get::<_, i64>(0))).unwrap_or(0);
        return Err(conflict(if sent == 1 { "The Bot already has your answer, so it can't be undone." } else { "It is too late to undo." }));
    }
    let dropped = v.decided_at.map(|at| app.db.with(|c| super::board_comments::drop_held(c, id, a.current_version, at))).unwrap_or(0);
    app.db.with(|c| c.execute("UPDATE artifacts SET status = 'pending', archived_at = NULL, updated_at = ? WHERE id = ?", params![now(), id])).map_err(io_err)?;
    if old == "rejected" {
        app.db.with(|c| c.execute(&format!("UPDATE live_feeds SET {} WHERE artifact_id = ? AND stop_reason = 'rejected'", super::live::RESTORE_SET), [id])).ok();
        app.send(json!({ "type": "liveFeed", "id": id, "live": app.db.with(|c| super::live::live_json(c, id)) }));
    }
    if dropped > 0 {
        app.send(json!({ "type": "boardComment", "id": id }));
    }
    let a = app.db.with(|c| get_art(c, id)).ok_or_else(|| not_found("Artifact"))?;
    set_card_status(app, &a, "pending");
    if let Some(mid) = a.message_id {
        waiting::reopen_for_message(app, mid, outcome_label(&old));
    }
    activity::log(app, Some(&a.bot_id), "artifact", &format!("You took back your answer on \"{}\" v{}", a.title, a.current_version), None, Some(&a.id.to_string()));
    changed(app, &a);
    Ok(json!({ "ok": true, "state": "review", "version": a.current_version }))
}

/// `POST /api/artifacts/{id}/undo` (user only).
async fn undo(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    Ok(Json(undo_verdict(&app, id)?))
}

/// User: undo a reject. The board is ready to review again; the Bot is not woken.
async fn reopen_route(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let a = app.db.with(|c| reopen(c, id))?;
    set_card_status(&app, &a, "pending");
    activity::log(&app, Some(&a.bot_id), "artifact", &format!("You restored \"{}\"", a.title), None, Some(&a.id.to_string()));
    changed(&app, &a);
    app.send(json!({ "type": "liveFeed", "id": a.id, "live": app.db.with(|c| super::live::live_json(c, a.id)) }));
    Ok(Json(json!({ "ok": true, "status": "pending" })))
}

/// Sets the status shown on an artifact's chat card (pending, approved, deleted, ...).
fn set_card_status(app: &App, a: &Art, status: &str) {
    if let Some(mid) = a.message_id
        && let Some(m) = app.db.message(mid)
        && let Some(mut q) = m.question.clone()
    {
        q["artifact"]["status"] = json!(status);
        app.db.set_question(mid, &q);
        app.push_message(&app.db.message(mid).unwrap_or(m));
    }
}

/// `DELETE /api/artifacts/{id}` (user only): moves it to the Trash. Closes its "Waiting on you" item and marks
/// its chat card. The Bot is not told.
async fn delete_one(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let a = app.db.with(|c| get_art(c, id)).ok_or_else(|| not_found("Artifact"))?;
    if a.deleted_at.is_none() {
        app.db.with(|c| c.execute("UPDATE artifacts SET deleted_at = ? WHERE id = ?", params![now(), id])).map_err(io_err)?;
        set_card_status(&app, &a, "deleted");
        if let Some(mid) = a.message_id {
            waiting::close_for_message(&app, mid, "Deleted");
        }
        super::requests::settle_stale(&app);
        app.push_bot(&a.bot_id);
        activity::log(&app, Some(&a.bot_id), "artifact", &format!("You deleted \"{}\"", a.title), None, Some(&a.id.to_string()));
        // `deleted` tells a page that has it open (another tab or device) not to ask for it again: it is a 404 now.
        app.send(json!({ "type": "artifact", "id": a.id, "botId": a.bot_id, "status": a.status, "version": a.current_version, "deleted": true }));
    }
    Ok(Json(json!({ "ok": true, "id": id })))
}

/// `POST /api/artifacts/{id}/archive` (user only): puts a decided board away, out of the default list. Still opens by id.
async fn archive_one(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let a = app.db.with(|c| get_art(c, id)).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("Artifact"))?;
    if a.status == "pending" {
        return Err(conflict("Decide this board first, or delete it."));
    }
    app.db.with(|c| c.execute("UPDATE artifacts SET archived_at = ? WHERE id = ? AND archived_at IS NULL", params![now(), id])).map_err(io_err)?;
    activity::log(&app, Some(&a.bot_id), "artifact", &format!("You archived \"{}\"", a.title), None, Some(&a.id.to_string()));
    changed(&app, &a);
    Ok(Json(json!({ "ok": true, "id": id })))
}

/// `POST /api/artifacts/{id}/unarchive` (user only): brings an archived board back to the list.
async fn unarchive_one(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let a = app.db.with(|c| get_art(c, id)).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("Artifact"))?;
    app.db.with(|c| c.execute("UPDATE artifacts SET archived_at = NULL WHERE id = ?", [id])).map_err(io_err)?;
    activity::log(&app, Some(&a.bot_id), "artifact", &format!("You brought back \"{}\"", a.title), None, Some(&a.id.to_string()));
    changed(&app, &a);
    Ok(Json(json!({ "ok": true, "id": id })))
}

/// `POST /api/artifacts/{id}/restore` (user only): takes it out of the Trash. The "Waiting on you" item comes
/// back only if the current version is still waiting for a decision.
async fn restore_one(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let a = app.db.with(|c| get_art(c, id)).ok_or_else(|| not_found("Artifact"))?;
    if a.deleted_at.is_some() {
        app.db.with(|c| c.execute("UPDATE artifacts SET deleted_at = NULL WHERE id = ?", [id])).map_err(io_err)?;
        set_card_status(&app, &a, &a.status);
        if a.status == "pending"
            && let Some(mid) = a.message_id
        {
            waiting::reopen_for_message(&app, mid, "Deleted");
        }
        activity::log(&app, Some(&a.bot_id), "artifact", &format!("You restored \"{}\"", a.title), None, Some(&a.id.to_string()));
        changed(&app, &a);
    }
    Ok(Json(json!({ "ok": true, "id": id })))
}

/// The content of one version, safe to show in a sandboxed frame. `?raw=1` is the file itself.
async fn raw(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, n)): Path<(i64, i64)>, Query(q): Query<HashMap<String, String>>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let (a, v) = app.db.with(|c| get_art(c, id).filter(|a| a.deleted_at.is_none()).zip(get_ver(c, id, n))).ok_or_else(|| not_found("Artifact"))?;
    let path = app.cfg.data_dir.join("artifacts").join(a.id.to_string()).join(&v.file);
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(path)).await.ok().and_then(|r| r.ok()).ok_or_else(|| not_found("Artifact file"))?;
    let (ct, mut body) = render(&v.format, bytes, &a.title, q.get("raw").is_some_and(|r| r == "1"));
    if v.format == "html" && !q.get("raw").is_some_and(|r| r == "1") {
        body = if q.get("paint").is_some_and(|p| p == "safe") { safe_paint(body) } else { with_view_report(body) };
    }
    let mut res = Response::new(Body::from(body));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ct));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    if !is_inline(&v.format) {
        // PDF, Office files and unknown types are never shown by the browser itself: they download.
        if let Ok(d) = HeaderValue::from_str(&format!("attachment; filename=\"{}\"", download_name(&a.title, &v.format))) {
            h.insert(header::CONTENT_DISPOSITION, d);
        }
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    Ok(res)
}

/// The preview picture of one version: an image with the same security headers. 404 when there is none.
async fn preview(State(app): State<AppState>, Extension(caller): Extension<Caller>, headers: axum::http::HeaderMap, Path((id, n)): Path<(i64, i64)>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let v = app.db.with(|c| get_art(c, id).filter(|a| a.deleted_at.is_none()).and(get_ver(c, id, n))).ok_or_else(|| not_found("Artifact"))?;
    let file = v.preview.filter(|f| !f.contains(['/', '\\'])).ok_or_else(|| not_found("Preview"))?;
    let ct = content_type(format_for(&file).unwrap_or(""));
    let path = app.cfg.data_dir.join("artifacts").join(id.to_string()).join(file);
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(path)).await.ok().and_then(|r| r.ok()).ok_or_else(|| not_found("Preview"))?;
    // A version's picture never changes: the phone keeps it a day, then checks with a tiny 304.
    let (tag, same) = crate::etag_for(&headers, &bytes);
    if same {
        return Ok(crate::not_modified(tag, "private, max-age=86400"));
    }
    let mut res = Response::new(Body::from(bytes));
    res.headers_mut().insert(header::ETAG, tag);
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ct));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=86400"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_paint_adds_the_rule_before_head_ends_and_keeps_the_rest() {
        let out = String::from_utf8(safe_paint(b"<html><head><title>x</title></head><body>hi</body></html>".to_vec())).unwrap();
        assert!(out.contains("backdrop-filter:none!important"));
        assert!(out.find("safe-paint").unwrap() < out.find("</head>").unwrap());
        assert!(out.ends_with("<body>hi</body></html>"));
        let bare = String::from_utf8(safe_paint(b"<p>no head</p>".to_vec())).unwrap();
        assert!(bare.starts_with("<style data-mb=\"safe-paint\">") && bare.ends_with("<p>no head</p>"));
    }
    use crate::db::Db;
    use crate::runner::Config;
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::Duration;

    fn tmp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mb-art-{name}-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(&p).unwrap();
        p.canonicalize().unwrap()
    }

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        F.migrate(&c);
        c
    }

    fn nv<'a>(bot: &'a str, id: Option<i64>, title: Option<&'a str>, bytes: &'a [u8]) -> NewVersion<'a> {
        NewVersion { bot_id: bot, id, title, typ: Some("dashboard"), kind: None, job_id: None, project_id: None, note: "first", stage: "final", format: "html", bytes, preview: None }
    }

    #[test]
    fn formats_by_extension() {
        assert_eq!(format_for("a.HTML"), Some("html"));
        assert_eq!(format_for("a.jpeg"), Some("jpg"));
        assert_eq!(format_for("a.markdown"), Some("md"));
        for ok in ["x.svg", "x.png", "x.webp", "x.gif", "x.md"] {
            assert!(format_for(ok).is_some(), "{ok}");
        }
        for no in ["x.js", "x.pdf", "x.exe", "x", "x.html.sh", "x.zip"] {
            assert_eq!(format_for(no), None, "{no}");
        }
    }

    #[test]
    fn types_are_checked() {
        assert_eq!(check_type("Dashboard").unwrap(), "dashboard");
        assert_eq!(check_type("landing page").unwrap(), "landing-page");
        assert_eq!(check_type("").unwrap(), "other");
        let e = check_type("spaceship").unwrap_err();
        assert!(e.contains("Unknown type") && e.contains("kanban"));
    }

    #[test]
    fn content_is_checked() {
        assert!(check_content("html", b"<h1>Hi</h1>").is_ok());
        assert!(check_content("html", b"").unwrap_err().contains("empty"));
        assert!(check_content("html", &[0xff, 0xfe, 0x00]).is_err(), "not text");
        assert!(check_content("svg", b"<svg xmlns='x'></svg>").is_ok());
        assert!(check_content("svg", b"<html></html>").is_err());
        assert!(check_content("png", b"\x89PNG\r\n\x1a\nrest").is_ok());
        assert!(check_content("png", b"<html>not a png</html>").is_err());
        assert!(check_content("jpg", &[0xFF, 0xD8, 0xFF, 0xE0]).is_ok());
        assert!(check_content("gif", b"GIF89a....").is_ok());
        assert!(check_content("webp", b"RIFF\0\0\0\0WEBPVP8 ").is_ok());
        assert!(check_content("exe", b"MZ").is_err());
    }

    #[test]
    fn size_limit() {
        let big = vec![b'a'; MAX_SIZE as usize + 1];
        assert!(check_content("html", &big).unwrap_err().contains("over 5 MB"));
        let ok = vec![b'a'; MAX_SIZE as usize];
        assert!(check_content("html", &ok).is_ok());
        let c = conn();
        let dir = tmp("size");
        let e = publish_version(&c, &dir, &nv("b1", None, Some("Big"), &big)).err().unwrap();
        assert_eq!(e.0, StatusCode::PAYLOAD_TOO_LARGE);
        let n: i64 = c.query_row("SELECT COUNT(*) FROM artifacts", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "nothing saved");
    }

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";

    #[test]
    fn previews_are_checked() {
        assert_eq!(check_preview("shot-1280.png", PNG), Ok("png"));
        assert_eq!(check_preview("a.JPG", &[0xFF, 0xD8, 0xFF, 0xE0]), Ok("jpg"));
        assert_eq!(check_preview("a.webp", b"RIFF\0\0\0\0WEBPVP8 "), Ok("webp"));
        // Wrong format: not an image type we take, or the bytes lie.
        for no in ["a.html", "a.svg", "a.md", "a.gif", "a", "a.exe"] {
            assert!(check_preview(no, PNG).is_err(), "{no}");
        }
        assert!(check_preview("a.png", b"<html>not a png</html>").is_err());
        assert!(check_preview("a.png", b"").is_err());
        // Size limit: 2 MB.
        let mut big = PNG.to_vec();
        big.resize(MAX_PREVIEW as usize + 1, 0);
        assert!(check_preview("a.png", &big).unwrap_err().contains("over 2 MB"));
        big.truncate(MAX_PREVIEW as usize);
        assert!(check_preview("a.png", &big).is_ok());
    }

    #[test]
    fn a_preview_is_stored_beside_the_version() {
        let c = conn();
        let dir = tmp("pv");
        let mut n = nv("b1", None, Some("Dash"), b"<p>one</p>");
        n.preview = Some(("png", PNG));
        let p = publish_version(&c, &dir, &n).unwrap();
        let v = get_ver(&c, p.art.id, 1).unwrap();
        assert_eq!(v.preview.as_deref(), Some("v1-preview.png"));
        assert_eq!(std::fs::read(dir.join("artifacts").join(p.art.id.to_string()).join("v1-preview.png")).unwrap(), PNG);
        assert_eq!(thumb_url(&v), Some(format!("/api/artifacts/{}/v/1/preview", p.art.id)));
        // A version without one has none (the old one keeps its own).
        let p2 = publish_version(&c, &dir, &nv("b1", Some(p.art.id), None, b"<p>two</p>")).unwrap();
        assert_eq!(get_ver(&c, p2.art.id, 2).unwrap().preview, None);
        assert!(get_ver(&c, p2.art.id, 1).unwrap().preview.is_some());
    }

    #[test]
    fn versions_count_up_and_reset_the_status() {
        let c = conn();
        let dir = tmp("ver");
        let p1 = publish_version(&c, &dir, &nv("b1", None, Some("Q4 dashboard"), b"<p>one</p>")).unwrap();
        assert_eq!((p1.version, p1.art.status.as_str(), p1.art.current_version), (1, "pending", 1));
        assert_eq!(std::fs::read(dir.join("artifacts").join(p1.art.id.to_string()).join("v1.html")).unwrap(), b"<p>one</p>");
        let (_, st, _) = decide_version(&c, p1.art.id, 1, "changes", "Bigger numbers").unwrap();
        assert_eq!(st, "changes");
        let p2 = publish_version(&c, &dir, &nv("b1", Some(p1.art.id), None, b"<p>two</p>")).unwrap();
        assert_eq!((p2.version, p2.art.status.as_str(), p2.art.title.as_str()), (2, "pending", "Q4 dashboard"));
        assert!(dir.join("artifacts").join(p1.art.id.to_string()).join("v2.html").is_file());
        assert!(get_ver(&c, p1.art.id, 1).unwrap().decision.is_some(), "v1 keeps its decision");
        assert!(get_ver(&c, p1.art.id, 2).unwrap().decision.is_none());
        // Approved artifacts can get a refreshed version, which is pending again.
        decide_version(&c, p1.art.id, 2, "approve", "").unwrap();
        let p3 = publish_version(&c, &dir, &nv("b1", Some(p1.art.id), Some("Q4 dashboard (Nov)"), b"<p>three</p>")).unwrap();
        assert_eq!((p3.version, p3.art.status.as_str(), p3.art.title.as_str()), (3, "pending", "Q4 dashboard (Nov)"));
        // Ids are separate per artifact.
        let other = publish_version(&c, &dir, &nv("b1", None, Some("Logo"), b"<svg></svg>")).unwrap();
        assert_eq!((other.version, other.art.id != p1.art.id), (1, true));
        // Another Bot can't add to it.
        assert!(publish_version(&c, &dir, &nv("b2", Some(p1.art.id), None, b"<p>x</p>")).is_err());
        assert!(publish_version(&c, &dir, &nv("b1", Some(999), None, b"<p>x</p>")).is_err());
        assert!(publish_version(&c, &dir, &nv("b1", None, None, b"<p>x</p>")).is_err(), "a new artifact needs a title");
    }

    #[test]
    fn wireframes_are_a_stage_of_a_version() {
        assert_eq!(check_stage("").unwrap(), "final");
        assert_eq!(check_stage("Wireframe").unwrap(), "wireframe");
        assert!(check_stage("draft").unwrap_err().contains("wireframe or final"));
        let c = conn();
        let dir = tmp("wf");
        let mut n = nv("b1", None, Some("New site"), b"<p>boxes</p>");
        n.stage = "wireframe";
        let p1 = publish_version(&c, &dir, &n).unwrap();
        assert_eq!(get_ver(&c, p1.art.id, 1).unwrap().stage, "wireframe");
        decide_version(&c, p1.art.id, 1, "approve", "").unwrap();
        // The polished version is a new version of the same artifact, with stage final.
        let p2 = publish_version(&c, &dir, &nv("b1", Some(p1.art.id), None, b"<p>polished</p>")).unwrap();
        assert_eq!((p2.version, p2.art.id), (2, p1.art.id));
        assert_eq!(get_ver(&c, p1.art.id, 2).unwrap().stage, "final");
        assert_eq!(get_ver(&c, p1.art.id, 1).unwrap().stage, "wireframe");
        let mut bad = nv("b1", None, Some("X"), b"<p>x</p>");
        bad.stage = "sketchy";
        assert!(publish_version(&c, &dir, &bad).is_err());
    }

    #[test]
    fn the_kit_has_a_fixed_list() {
        let names = kit_names();
        for n in ["tailwind-3.4.17.js", "chart-4.4.1.umd.min.js", "lucide-0.468.0.min.js", "inter-latin-variable.woff2", "inter.css", "components.html", "LICENSES.md"] {
            assert!(names.contains(&n), "{n}");
        }
        assert!(KIT.iter().all(|(_, b, _)| !b.is_empty()));
        assert!(CSP.contains("script-src 'self'") && CSP.contains("font-src 'self'") && CSP.contains("style-src 'self'"));
    }

    #[test]
    fn status_transitions() {
        let c = conn();
        let dir = tmp("st");
        let id = publish_version(&c, &dir, &nv("b1", None, Some("Plan"), b"<p>x</p>")).unwrap().art.id;
        assert_eq!(decide_version(&c, id, 1, "approve", "").unwrap().1, "approved");
        assert!(decide_version(&c, id, 1, "approve", "").is_err(), "already approved");
        // An approved board can still be rejected or sent back (the board tools stay on).
        assert_eq!(decide_version(&c, id, 1, "reject", "").unwrap().1, "rejected");
        assert!(decide_version(&c, id, 1, "reject", "").is_err(), "already rejected");
        let id2 = publish_version(&c, &dir, &nv("b1", None, Some("Plan 2"), b"<p>x</p>")).unwrap().art.id;
        assert_eq!(decide_version(&c, id2, 1, "reject", "not for us").unwrap().1, "rejected");
        let id3 = publish_version(&c, &dir, &nv("b1", None, Some("Plan 3"), b"<p>x</p>")).unwrap().art.id;
        publish_version(&c, &dir, &nv("b1", Some(id3), None, b"<p>y</p>")).unwrap();
        let e = decide_version(&c, id3, 1, "approve", "").err().unwrap();
        assert_eq!(e.0, StatusCode::CONFLICT, "only the latest version can be decided");
        assert_eq!(get_art(&c, id3).unwrap().status, "pending");
        assert!(decide_version(&c, id3, 2, "maybe", "").is_err());
        assert!(decide_version(&c, 999, 1, "approve", "").is_err());
        assert!(decide_version(&c, id3, 7, "approve", "").is_err());
    }

    #[test]
    fn changes_need_a_comment() {
        let c = conn();
        let dir = tmp("cm");
        let id = publish_version(&c, &dir, &nv("b1", None, Some("Page"), b"<p>x</p>")).unwrap().art.id;
        let e = decide_version(&c, id, 1, "changes", "   ").err().unwrap();
        assert_eq!(e.0, StatusCode::BAD_REQUEST);
        assert!(e.1.contains("comment is required"));
        assert_eq!(get_art(&c, id).unwrap().status, "pending", "a failed decision changes nothing");
        let (_, st, comment) = decide_version(&c, id, 1, "changes", "  Make the hero shorter  ").unwrap();
        assert_eq!((st, comment.as_str()), ("changes", "Make the hero shorter"));
        let v = get_ver(&c, id, 1).unwrap();
        assert_eq!((v.decision.as_deref(), v.comment.as_deref()), (Some("changes"), Some("Make the hero shorter")));
        assert!(v.decided_at.is_some());
    }

    #[test]
    fn decision_text_tells_the_bot_what_to_do() {
        let t = decision_text("Rob", 12, "Q4 dashboard", 2, "changes", "Show revenue per client", "final");
        assert_eq!(
            t,
            "Rob requested changes on artifact 12 \"Q4 dashboard\" v2: Show revenue per client. Make the changes and publish a new version with `botctl artifact publish --id 12 --file <path> --note \"<what changed>\"`."
        );
        assert!(decision_text("Rob", 3, "Logo", 1, "approved", "", "final").starts_with("Rob approved artifact 3 \"Logo\" v1."));
        assert!(decision_text("Rob", 3, "Logo", 1, "approved", "love it", "final").ends_with(": love it"));
        assert!(decision_text("Rob", 3, "Logo", 1, "rejected", "", "final").contains("rejected artifact 3"));
        assert!(decision_text("Rob", 3, "Logo", 1, "rejected", "too busy", "final").contains("too busy"));
        let w = decision_text("Rob", 7, "Site", 1, "approved", "", "wireframe");
        assert!(w.starts_with("Rob approved the wireframe"));
        assert!(w.ends_with("Now build the polished version and publish it with --id 7 --stage final."));
        assert!(decision_text("Rob", 7, "Site", 2, "changes", "More air", "wireframe").contains("requested changes"));
        let p = published_text("Rob", 5, "Logo", 2);
        assert!(p.contains("Published artifact 5") && p.contains("--id 5") && p.contains("new message"));
        assert!(p.contains("[Logo](board:5)"));
        assert_eq!(link_text("A [odd] (title)", "file", 3), "[A odd title](file:3)");
    }

    #[test]
    fn the_csp_sandboxes_and_blocks_the_network() {
        assert!(CSP.starts_with("sandbox allow-scripts allow-popups allow-popups-to-escape-sandbox;"));
        assert!(!CSP.contains("allow-same-origin"), "never give bot HTML our origin");
        for must in ["default-src 'none'", "connect-src 'none'", "form-action 'none'", "base-uri 'none'", "frame-ancestors 'self'", "https://cdn.tailwindcss.com", "https://cdn.jsdelivr.net"] {
            assert!(CSP.contains(must), "{must}");
        }
        assert!(HeaderValue::from_str(CSP).is_ok());
    }

    #[test]
    fn wrapping_is_safe() {
        let page = wrap_markdown("# Hi </script><script>alert(1)</script>", "A \"title\" <b>");
        assert!(!page.contains("</script><script>alert"), "script end can't be injected");
        assert!(!page.contains("<b>"), "title is escaped");
        assert!(page.contains("marked@12.0.2"));
        let img = wrap_image("svg", b"<svg onload=alert(1)></svg>", "x\"><script>");
        assert!(!img.contains("<script>") && img.contains("data:image/svg+xml;base64,"));
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
        let (ct, body) = render("html", b"<p>x</p>".to_vec(), "t", false);
        assert_eq!((ct, body.as_slice()), ("text/html; charset=utf-8", b"<p>x</p>".as_slice()));
        assert_eq!(render("png", vec![1], "t", false).0, "text/html; charset=utf-8");
        assert_eq!(render("png", vec![1], "t", true).0, "image/png");
        assert_eq!(render("md", b"# a".to_vec(), "t", false).0, "text/html; charset=utf-8");
    }

    #[test]
    fn bot_paths_follow_the_share_rules() {
        use super::super::files::resolve_shareable;
        let root = tmp("path");
        let (ws, data) = (root.join("ws"), root.join("data"));
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(ws.join("page.html"), "<p>x</p>").unwrap();
        std::fs::write(ws.join(".env"), "KEY=1").unwrap();
        std::fs::write(root.join("outside.html"), "<p>x</p>").unwrap();
        assert!(resolve_shareable(&ws, &data, "page.html").is_ok());
        assert!(resolve_shareable(&ws, &data, ".env").is_err());
        assert!(resolve_shareable(&ws, &data, "../outside.html").is_err());
        assert!(resolve_shareable(&ws, &data, "/etc/passwd").is_err());
    }

    #[test]
    fn preview_paths_follow_the_share_rules() {
        use super::super::files::resolve_shareable;
        let root = tmp("pvpath");
        let (ws, data) = (root.join("ws"), root.join("data"));
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(ws.join("shot.png"), PNG).unwrap();
        std::fs::write(root.join("outside.png"), PNG).unwrap();
        std::fs::write(ws.join(".env"), "KEY=1").unwrap();
        assert!(resolve_shareable(&ws, &data, "shot.png").is_ok());
        assert!(resolve_shareable(&ws, &data, "../outside.png").is_err());
        assert!(resolve_shareable(&ws, &data, ".env").is_err());
        assert!(resolve_shareable(&ws, &data, "/etc/passwd").is_err());
    }

    // ---- HTTP: who may call what ----

    fn test_app() -> (Arc<App>, PathBuf) {
        let dir = tmp("app");
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config {
                data_dir: dir.join("data"),
                workspace: dir.join("ws"),
                user_name: "Rob".into(),
                bin_dir: dir.clone(),
                api_url: "http://127.0.0.1:1".into(),
                bot_token: "t".repeat(24),
                run_timeout: Duration::from_secs(5),
                default_harness: "none".into(),
            },
            None,
        );
        (app, dir)
    }

    /// Serves the routes. The `x-test-caller: bot` header makes the request a Bot's; otherwise it's the user's.
    async fn serve(app: Arc<App>) -> String {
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
    async fn decide_and_raw_are_for_the_user_only() {
        let (app, dir) = test_app();
        let bot_id = app.db.create_bot("Designer", "#fff", "bean", "none", None, false).id;
        let p = app.db.with(|c| publish_version(c, &app.cfg.data_dir, &nv(&bot_id, None, Some("Dash"), b"<h1>secret plan</h1>"))).unwrap();
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let id = p.art.id;
        // A Bot is refused everywhere the user decides or looks.
        let r = http.post(format!("{base}/api/artifacts/{id}/decide")).header("x-test-caller", "bot").json(&json!({ "version": 1, "decision": "approve" })).send().await.unwrap();
        assert_eq!(r.status(), 403);
        let r = http.get(format!("{base}/api/artifacts/{id}/v/1")).header("x-test-caller", "bot").send().await.unwrap();
        assert_eq!(r.status(), 403);
        assert_eq!(http.get(format!("{base}/api/artifacts")).header("x-test-caller", "bot").send().await.unwrap().status(), 403);
        assert_eq!(http.get(format!("{base}/api/artifacts/{id}")).header("x-test-caller", "bot").send().await.unwrap().status(), 403);
        assert_eq!(app.db.with(|c| get_art(c, id)).unwrap().status, "pending", "the Bot's call decided nothing");
        // The user gets the content with the security headers.
        let r = http.get(format!("{base}/api/artifacts/{id}/v/1")).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()["content-security-policy"], CSP);
        assert_eq!(r.headers()["x-content-type-options"], "nosniff");
        assert!(r.headers()["cache-control"].to_str().unwrap().contains("no-store"));
        assert!(r.headers()["content-type"].to_str().unwrap().starts_with("text/html"));
        let shown = r.text().await.unwrap(); // the page as made, plus the scroll report every framed page carries
        assert!(shown.ends_with("<h1>secret plan</h1>") && shown.contains("view-report"), "{shown}");
        // Changes without a comment are refused; with one they work.
        let r = http.post(format!("{base}/api/artifacts/{id}/decide")).json(&json!({ "version": 1, "decision": "changes" })).send().await.unwrap();
        assert_eq!(r.status(), 400);
        let r = http.post(format!("{base}/api/artifacts/{id}/decide")).json(&json!({ "version": 1, "decision": "changes", "comment": "Bolder" })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(app.db.with(|c| get_art(c, id)).unwrap().status, "changes");
        let q: Value = http.get(format!("{base}/api/artifacts?status=changes")).send().await.unwrap().json().await.unwrap();
        assert_eq!(q.as_array().map(Vec::len), Some(1));
        let q: Value = http.get(format!("{base}/api/artifacts?status=pending")).send().await.unwrap().json().await.unwrap();
        assert_eq!(q.as_array().map(Vec::len), Some(0));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn doc_routes_are_the_users_and_a_bot_only_touches_its_own_doc() {
        let (app, dir) = test_app();
        let mine = app.db.create_bot("Writer", "#fff", "bean", "none", None, false).id;
        let other = app.db.create_bot("Other", "#fff", "bean", "none", None, false).id;
        let p = app.db.with(|c| publish_version(c, &app.cfg.data_dir, &NewVersion { bot_id: &mine, id: None, title: Some("Plan"), typ: Some("document"), kind: Some("file"), job_id: None, project_id: None, note: "n", stage: "final", format: "md", bytes: b"# Plan\n\nFirst paragraph.\n", preview: None })).unwrap();
        let id = p.art.id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        // The page's routes refuse a Bot, whatever it sends.
        for (m, path) in [("GET", format!("/artifacts/{id}/doc")), ("POST", format!("/artifacts/{id}/doc/save")), ("POST", format!("/artifacts/{id}/doc/keep")), ("POST", format!("/artifacts/{id}/doc/putback")), ("POST", format!("/artifacts/{id}/doc/change"))] {
            let r = http.request(m.parse().unwrap(), format!("{base}/api{path}")).header("x-test-caller", "bot").json(&json!({ "text": "x", "base": 1, "instruction": "y" })).send().await.unwrap();
            assert_eq!(r.status(), 403, "{path}");
        }
        // A Bot reads and adds to its own Doc, and not to another Bot's.
        let r = http.post(format!("{base}/api/artifact/doc")).header("x-test-caller", "bot").json(&json!({ "from": mine, "id": id })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        let r = http.post(format!("{base}/api/artifact/doc")).header("x-test-caller", "bot").json(&json!({ "from": other, "id": id })).send().await.unwrap();
        assert_eq!(r.status(), 404);
        let r = http.post(format!("{base}/api/artifact/insert")).header("x-test-caller", "bot").json(&json!({ "from": other, "id": id, "after": "First", "text": "Hijack" })).send().await.unwrap();
        assert_eq!(r.status(), 404);
        let r = http.post(format!("{base}/api/artifact/insert")).header("x-test-caller", "bot").json(&json!({ "from": mine, "id": id, "after": "First", "text": "Added." })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        let s: Value = http.get(format!("{base}/api/artifacts/{id}/doc")).send().await.unwrap().json().await.unwrap();
        assert!(s["text"].as_str().unwrap().contains("First paragraph.\n\nAdded."), "{s}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn new_doc_is_the_owners_and_makes_an_empty_markdown_doc() {
        let (app, dir) = test_app();
        let main = app.db.create_bot("Lead", "#fff", "bean", "none", None, true).id;
        let other = app.db.create_bot("Other", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let r = http.post(format!("{base}/api/artifacts/new-doc")).header("x-test-caller", "bot").json(&json!({})).send().await.unwrap();
        assert_eq!(r.status(), 403);
        let r: Value = http.post(format!("{base}/api/artifacts/new-doc")).json(&json!({})).send().await.unwrap().json().await.unwrap();
        let a = app.db.with(|c| get_art(c, r["id"].as_i64().unwrap())).unwrap();
        assert_eq!((a.bot_id.as_str(), a.kind.as_str(), a.typ.as_str(), a.title.as_str(), a.status.as_str()), (main.as_str(), "file", "other", "Untitled", "approved"));
        let s: Value = http.get(format!("{base}/api/artifacts/{}/doc", a.id)).send().await.unwrap().json().await.unwrap();
        assert_eq!(s["text"], "# Untitled\n\n");
        let r: Value = http.post(format!("{base}/api/artifacts/new-doc")).json(&json!({ "botId": other, "title": "Plan" })).send().await.unwrap().json().await.unwrap();
        let b = app.db.with(|c| get_art(c, r["id"].as_i64().unwrap())).unwrap();
        assert_eq!((b.bot_id.as_str(), b.title.as_str()), (other.as_str(), "Plan"));
        let r = http.post(format!("{base}/api/artifacts/new-doc")).json(&json!({ "botId": "nope" })).send().await.unwrap();
        assert_eq!(r.status(), 404);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_preview_route_is_user_only_and_404_when_missing() {
        let (app, dir) = test_app();
        let bot_id = app.db.create_bot("Designer", "#fff", "bean", "none", None, false).id;
        let mut with = nv(&bot_id, None, Some("With"), b"<h1>a</h1>");
        with.preview = Some(("png", PNG));
        let a = app.db.with(|c| publish_version(c, &app.cfg.data_dir, &with)).unwrap().art.id;
        let b = app.db.with(|c| publish_version(c, &app.cfg.data_dir, &nv(&bot_id, None, Some("Without"), b"<h1>b</h1>"))).unwrap().art.id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let url = |id: i64, n: i64| format!("{base}/api/artifacts/{id}/v/{n}/preview");
        assert_eq!(http.get(url(a, 1)).header("x-test-caller", "bot").send().await.unwrap().status(), 403);
        let r = http.get(url(a, 1)).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.headers()["content-type"], "image/png");
        assert_eq!(r.headers()["x-content-type-options"], "nosniff");
        assert_eq!(r.headers()["content-security-policy"], CSP);
        assert_eq!(r.headers()["cache-control"], "private, max-age=86400");
        assert_eq!(r.bytes().await.unwrap().as_ref(), PNG);
        assert_eq!(http.get(url(b, 1)).send().await.unwrap().status(), 404, "no preview");
        assert_eq!(http.get(url(a, 9)).send().await.unwrap().status(), 404, "no such version");
        assert_eq!(http.get(url(999, 1)).send().await.unwrap().status(), 404);
        // The JSON says whether there is one.
        let l: Value = http.get(format!("{base}/api/artifacts")).send().await.unwrap().json().await.unwrap();
        let find = |t: &str| l.as_array().unwrap().iter().find(|x| x["title"] == t).unwrap().clone();
        assert_eq!((find("With")["preview"].clone(), find("With")["thumb"].clone()), (json!(true), json!(format!("/api/artifacts/{a}/v/1/preview"))));
        assert_eq!((find("Without")["preview"].clone(), find("Without")["thumb"].clone()), (json!(false), Value::Null));
        let one: Value = http.get(format!("{base}/api/artifacts/{a}")).send().await.unwrap().json().await.unwrap();
        assert_eq!(one["versions"][0]["preview"], json!(true));
        let _ = std::fs::remove_dir_all(dir);
    }

    // ---- Trash ----

    fn open_reviews(app: &App) -> i64 {
        app.db.with(|c| c.query_row("SELECT COUNT(*) FROM waiting WHERE kind = 'artifact' AND status = 'open'", [], |r| r.get(0)).unwrap())
    }

    /// The Bot publishes through the real route (card + waiting item). Returns the artifact id.
    async fn bot_publish(http: &reqwest::Client, base: &str, dir: &FsPath, bot: &str, title: &str, id: Option<i64>) -> reqwest::Response {
        let f = dir.join("ws").join(format!("{}.html", title.replace(' ', "-")));
        std::fs::create_dir_all(dir.join("ws")).unwrap();
        std::fs::write(&f, "<h1>hi</h1>").unwrap();
        let mut body = json!({ "from": bot, "path": f.to_str().unwrap(), "title": title, "type": "dashboard" });
        if let Some(i) = id {
            body["id"] = json!(i);
        }
        http.post(format!("{base}/api/artifact/publish")).header("x-test-caller", "bot").json(&body).send().await.unwrap()
    }

    #[tokio::test]
    async fn archive_and_unarchive_an_artifact() {
        let (app, dir) = test_app();
        let bot = app.db.create_bot("Designer", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        assert_eq!(bot_publish(&http, &base, &dir, &bot, "Plan", None).await.status(), 200);
        let id = app.db.with(|c| c.query_row("SELECT id FROM artifacts", [], |r| r.get::<_, i64>(0))).unwrap();
        let url = |p: &str| format!("{base}/api/artifacts/{id}/{p}");
        // Pending is refused; a Bot can't archive.
        assert_eq!(http.post(url("archive")).send().await.unwrap().status(), 409);
        assert_eq!(http.post(url("archive")).header("x-test-caller", "bot").send().await.unwrap().status(), 403);
        let r = http.post(url("decide")).json(&json!({ "version": 1, "decision": "approve" })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(http.post(url("archive")).send().await.unwrap().status(), 200);
        let live: Value = http.get(format!("{base}/api/artifacts")).send().await.unwrap().json().await.unwrap();
        assert_eq!(live.as_array().unwrap().len(), 0);
        let arch: Value = http.get(format!("{base}/api/artifacts?archived=1")).send().await.unwrap().json().await.unwrap();
        assert_eq!(arch.as_array().unwrap().len(), 1);
        assert_eq!(arch[0]["archived"], true);
        let one: Value = http.get(format!("{base}/api/artifacts/{id}")).send().await.unwrap().json().await.unwrap();
        assert_eq!(one["archived"], true);
        assert_eq!(http.post(url("unarchive")).send().await.unwrap().status(), 200);
        let live: Value = http.get(format!("{base}/api/artifacts")).send().await.unwrap().json().await.unwrap();
        assert_eq!(live.as_array().unwrap().len(), 1);
        assert_eq!(live[0]["archived"], false);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn delete_and_restore_an_artifact() {
        let (app, dir) = test_app();
        let bot = app.db.create_bot("Designer", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        assert_eq!(bot_publish(&http, &base, &dir, &bot, "Plan", None).await.status(), 200);
        let id = app.db.with(|c| c.query_row("SELECT id FROM artifacts", [], |r| r.get::<_, i64>(0))).unwrap();
        let mid = app.db.with(|c| get_art(c, id)).unwrap().message_id.unwrap();
        assert_eq!(open_reviews(&app), 1);
        let msgs_before = app.db.messages(&bot, 100).len();
        // A Bot can't delete or restore.
        for (m, p) in [("DELETE", format!("/api/artifacts/{id}")), ("POST", format!("/api/artifacts/{id}/restore"))] {
            let r = http.request(m.parse().unwrap(), format!("{base}{p}")).header("x-test-caller", "bot").send().await.unwrap();
            assert_eq!(r.status(), 403, "{m} {p}");
        }
        assert!(app.db.with(|c| get_art(c, id)).unwrap().deleted_at.is_none());
        // The user deletes it. The live event says so, so an open page does not ask for it again.
        let mut rx = app.tx.subscribe();
        assert_eq!(http.delete(format!("{base}/api/artifacts/{id}")).send().await.unwrap().status(), 200);
        let ev = std::iter::from_fn(|| rx.try_recv().ok()).map(|t| serde_json::from_str::<Value>(&t).unwrap()).find(|e| e["type"] == "artifact").expect("an artifact event");
        assert_eq!((ev["id"].as_i64(), ev["deleted"].as_bool()), (Some(id), Some(true)));
        let live: Value = http.get(format!("{base}/api/artifacts")).send().await.unwrap().json().await.unwrap();
        assert_eq!(live.as_array().unwrap().len(), 0, "not in the list");
        let trash: Value = http.get(format!("{base}/api/artifacts?trash=1")).send().await.unwrap().json().await.unwrap();
        assert_eq!(trash.as_array().unwrap().len(), 1);
        assert!(trash[0]["deletedAt"].as_i64().unwrap() > 0 && trash[0]["purgeAt"].as_i64().unwrap() > trash[0]["deletedAt"].as_i64().unwrap());
        // Gone for reading: 404.
        for p in [format!("/api/artifacts/{id}"), format!("/api/artifacts/{id}/v/1"), format!("/api/artifacts/{id}/v/1/preview")] {
            assert_eq!(http.get(format!("{base}{p}")).send().await.unwrap().status(), 404, "{p}");
        }
        // The waiting item is closed, the card says deleted, the Bot heard nothing.
        assert_eq!(open_reviews(&app), 0);
        assert_eq!(app.db.message(mid).unwrap().question.unwrap()["artifact"]["status"], "deleted");
        assert_eq!(app.db.messages(&bot, 100).len(), msgs_before, "the Bot is not messaged");
        // Deciding is refused; the Bot can't add to it, and it's not in its list.
        let r = http.post(format!("{base}/api/artifacts/{id}/decide")).json(&json!({ "version": 1, "decision": "approve" })).send().await.unwrap();
        assert_eq!(r.status(), 409);
        let r = bot_publish(&http, &base, &dir, &bot, "Plan", Some(id)).await;
        assert_eq!(r.status(), 409);
        assert!(r.text().await.unwrap().contains("Rob deleted that artifact; publish a new one"));
        assert_eq!(app.db.with(|c| get_art(c, id)).unwrap().current_version, 1);
        // Restore: back in the list, waiting item re-opened, card pending again.
        assert_eq!(http.post(format!("{base}/api/artifacts/{id}/restore")).send().await.unwrap().status(), 200);
        let live: Value = http.get(format!("{base}/api/artifacts")).send().await.unwrap().json().await.unwrap();
        assert_eq!(live.as_array().unwrap().len(), 1);
        assert_eq!(open_reviews(&app), 1);
        assert_eq!(app.db.message(mid).unwrap().question.unwrap()["artifact"]["status"], "pending");
        assert_eq!(http.get(format!("{base}/api/artifacts/{id}/v/1")).send().await.unwrap().status(), 200);
        // An approved artifact comes back without a waiting item.
        let r = http.post(format!("{base}/api/artifacts/{id}/decide")).json(&json!({ "version": 1, "decision": "approve" })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(open_reviews(&app), 0);
        http.delete(format!("{base}/api/artifacts/{id}")).send().await.unwrap();
        http.post(format!("{base}/api/artifacts/{id}/restore")).send().await.unwrap();
        assert_eq!(open_reviews(&app), 0, "approved stays closed");
        assert_eq!(app.db.message(mid).unwrap().question.unwrap()["artifact"]["status"], "approved");
        // Unknown ids are 404.
        assert_eq!(http.delete(format!("{base}/api/artifacts/9999")).send().await.unwrap().status(), 404);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn publishing_to_a_deleted_artifact_is_refused() {
        let c = conn();
        let dir = tmp("delpub");
        let p = publish_version(&c, &dir, &nv("b1", None, Some("Dash"), b"<p>one</p>")).unwrap();
        c.execute("UPDATE artifacts SET deleted_at = 5 WHERE id = ?", [p.art.id]).unwrap();
        let e = publish_version(&c, &dir, &nv("b1", Some(p.art.id), None, b"<p>two</p>")).err().unwrap();
        assert_eq!(e.0, StatusCode::CONFLICT);
        assert!(e.1.contains("deleted that artifact"));
        assert_eq!(decide_version(&c, p.art.id, 1, "approve", "").err().unwrap().0, StatusCode::CONFLICT);
    }

    #[test]
    fn purge_removes_only_artifacts_deleted_over_30_days_ago() {
        let c = conn();
        let dir = tmp("purge");
        let a = publish_version(&c, &dir, &nv("b1", None, Some("Old"), b"<p>old</p>")).unwrap().art.id;
        let b = publish_version(&c, &dir, &nv("b1", None, Some("Recent"), b"<p>recent</p>")).unwrap().art.id;
        let k = publish_version(&c, &dir, &nv("b1", None, Some("Kept"), b"<p>kept</p>")).unwrap().art.id;
        let day = 24 * 3600 * 1000;
        let now_ms = 100 * day;
        c.execute("UPDATE artifacts SET deleted_at = ? WHERE id = ?", params![now_ms - 31 * day, a]).unwrap();
        c.execute("UPDATE artifacts SET deleted_at = ? WHERE id = ?", params![now_ms - 29 * day, b]).unwrap();
        assert_eq!(purge(&c, &dir, now_ms), 1);
        assert!(get_art(&c, a).is_none() && versions(&c, a).is_empty());
        assert!(!dir.join("artifacts").join(a.to_string()).exists(), "its files are gone");
        assert!(get_art(&c, b).is_some() && dir.join("artifacts").join(b.to_string()).join("v1.html").exists());
        assert!(get_art(&c, k).is_some());
        assert_eq!(purge(&c, &dir, now_ms), 0);
        assert_eq!(purge(&c, &dir, now_ms + 2 * day), 1, "29 days becomes 31");
    }

    // ---- Review system (A3): kinds, states, any file, checked, review door, undo ----

    const DOCX: &[u8] = b"PK\x03\x04 pretend this is a zip";

    fn file_nv<'a>(bot: &'a str, id: Option<i64>, title: Option<&'a str>, format: &'a str, bytes: &'a [u8]) -> NewVersion<'a> {
        NewVersion { bot_id: bot, id, title, typ: None, kind: Some("file"), job_id: None, project_id: None, note: "n", stage: "final", format, bytes, preview: None }
    }

    #[test]
    fn kinds_and_states_map() {
        for (t, k) in [("dashboard", "dashboard"), ("mockup", "design"), ("logo", "design"), ("landing-page", "design"), ("website", "design"), ("kanban", "page"), ("project-plan", "page"), ("document", "file"), ("presentation", "file"), ("other", "file")] {
            assert_eq!(kind_for_type(t), k, "{t}");
        }
        assert_eq!(default_kind("other", "html"), "page");
        assert_eq!(default_kind("other", "md"), "file");
        assert_eq!(default_kind("mockup", "md"), "file");
        assert_eq!(default_kind("landing-page", "txt"), "file");
        assert_eq!(default_kind("mockup", "html"), "design");
        assert_eq!(check_kind(" File ").unwrap(), "file");
        assert!(check_kind("whiteboard").is_ok() && check_kind("movie").unwrap_err().contains("Unknown kind"));
        assert_eq!(state_for_status("pending"), "review");
        for s in ["approved", "changes", "rejected"] {
            assert_eq!(state_for_status(s), s);
            assert_eq!(status_for_state(s), Some(s));
        }
        assert_eq!(status_for_state("review"), Some("pending"));
        assert_eq!(status_for_state("pending"), None);
        assert!(check_ref("j_7:a.b").is_ok() && check_ref("a b").is_err() && check_ref("").is_err() && check_ref(&"x".repeat(65)).is_err());
    }

    #[test]
    fn old_rows_get_a_kind_from_their_type() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE artifacts (id INTEGER PRIMARY KEY AUTOINCREMENT, bot_id TEXT NOT NULL, title TEXT NOT NULL, type TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending', current_version INTEGER NOT NULL DEFAULT 0, message_id INTEGER, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
            INSERT INTO artifacts (bot_id, title, type, created_at, updated_at) VALUES ('b','a','mockup',1,1),('b','b','dashboard',1,1),('b','c','document',1,1),('b','d','kanban',1,1);").unwrap();
        F.migrate(&c);
        F.migrate(&c); // running it twice changes nothing
        let kinds: Vec<String> = c.prepare("SELECT kind FROM artifacts ORDER BY id").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect();
        assert_eq!(kinds, ["design", "dashboard", "file", "page"]);
    }

    #[test]
    fn markdown_saved_as_a_design_moves_to_files() {
        let c = Connection::open_in_memory().unwrap();
        F.migrate(&c);
        let dir = tmp("mdkind");
        let nv = |t: &'static str, fmt: &'static str, bytes: &'static [u8]| NewVersion { bot_id: "b1", id: None, title: Some(t), typ: Some("mockup"), kind: Some("design"), job_id: None, project_id: None, note: "n", stage: "final", format: fmt, bytes, preview: None };
        let md = publish_version(&c, &dir, &nv("Notes", "md", b"# a")).unwrap().art.id;
        let html = publish_version(&c, &dir, &nv("Page", "html", b"<p>a</p>")).unwrap().art.id;
        // A new .md asked to be a design is filed as a file at once; an html design stays a design.
        assert_eq!(get_art(&c, md).unwrap().kind, "file");
        assert_eq!(get_art(&c, html).unwrap().kind, "design");
        c.execute("UPDATE artifacts SET kind = 'design' WHERE id = ?", [md]).unwrap(); // an old row, saved before the rule
        F.migrate(&c);
        F.migrate(&c); // twice changes nothing more
        assert_eq!(get_art(&c, md).unwrap().kind, "file");
        assert_eq!(get_art(&c, html).unwrap().kind, "design");
    }

    #[test]
    fn any_file_up_to_25_mb_for_kind_file_only() {
        assert_eq!(format_for_file("Plan.DOCX").as_deref(), Some("docx"));
        assert_eq!(format_for_file("a.jpeg").as_deref(), Some("jpg"));
        assert_eq!(format_for_file("README").as_deref(), Some("bin"));
        assert_eq!(format_for_file("x.t-x"), None);
        let c = conn();
        let dir = tmp("anyfile");
        let six = vec![b'a'; 6 * 1024 * 1024];
        // 6 MB docx as a file: fine. As a design: refused (not a visual format).
        let p = publish_version(&c, &dir, &file_nv("b1", None, Some("Big doc"), "docx", &six)).unwrap();
        assert_eq!(p.art.kind, "file");
        assert!(dir.join("artifacts").join(p.art.id.to_string()).join("v1.docx").is_file());
        let mut d = file_nv("b1", None, Some("Not a design"), "docx", DOCX);
        d.kind = Some("design");
        assert_eq!(publish_version(&c, &dir, &d).err().unwrap().0, StatusCode::BAD_REQUEST);
        // A 6 MB html is over the 5 MB cap for a page, fine as a file.
        let mut h = nv("b1", None, Some("Page"), &six);
        assert_eq!(publish_version(&c, &dir, &h).err().unwrap().0, StatusCode::PAYLOAD_TOO_LARGE);
        h.kind = Some("file");
        assert!(publish_version(&c, &dir, &h).is_ok());
        // The 25 MB cap.
        assert!(check_file("docx", &vec![0u8; MAX_FILE as usize]).is_ok());
        let e = check_file("docx", &vec![0u8; MAX_FILE as usize + 1]).unwrap_err();
        assert!(e.contains("over 25 MB"));
        assert_eq!(publish_version(&c, &dir, &file_nv("b1", None, Some("Huge"), "docx", &vec![0u8; MAX_FILE as usize + 1])).err().unwrap().0, StatusCode::PAYLOAD_TOO_LARGE);
        // Pictures handed in as files must still be real pictures (they are shown in the page).
        assert!(publish_version(&c, &dir, &file_nv("b1", None, Some("Fake"), "png", b"<html>no</html>")).is_err());
        // A 0-byte docx is stored, and the checked line says so.
        let z = publish_version(&c, &dir, &file_nv("b1", None, Some("Empty"), "docx", b"")).unwrap();
        let v = get_ver(&c, z.art.id, 1).unwrap();
        assert!(v.checked.unwrap().contains("the file is 0 bytes"));
        // A bad job id is refused only when a jobs table exists.
        let mut j = file_nv("b1", None, Some("Job"), "docx", DOCX);
        j.job_id = Some("j1");
        assert!(publish_version(&c, &dir, &j).is_ok(), "no jobs table: stored as given");
        c.execute_batch("CREATE TABLE jobs (id TEXT PRIMARY KEY); INSERT INTO jobs VALUES ('j1');").unwrap();
        assert!(publish_version(&c, &dir, &j).is_ok());
        j.job_id = Some("nope");
        assert_eq!(publish_version(&c, &dir, &j).err().unwrap().0, StatusCode::BAD_REQUEST);
        // A new version keeps the kind, the job and the sprint.
        let mut pr = file_nv("b1", None, Some("Keeps"), "docx", DOCX);
        pr.kind = Some("file");
        pr.job_id = Some("j1");
        pr.project_id = Some("p9");
        let first = publish_version(&c, &dir, &pr).unwrap().art.id;
        let mut again = file_nv("b1", Some(first), None, "docx", DOCX);
        again.kind = None;
        let a = publish_version(&c, &dir, &again).unwrap().art;
        assert_eq!((a.kind.as_str(), a.job_id.as_deref(), a.project_id.as_deref(), a.current_version), ("file", Some("j1"), Some("p9"), 2));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn texts(facts: &[Value]) -> Vec<String> {
        facts.iter().map(|f| f["text"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn checked_facts_are_measured() {
        // 0 bytes.
        let z = measure("docx", b"");
        assert_eq!(z, vec![json!({ "ok": false, "text": "the file is 0 bytes" })]);
        // Format matches the extension.
        let bad = measure("docx", b"%PDF-1.4 not a zip");
        assert_eq!(bad[0], json!({ "ok": false, "text": "the file isn't really a .docx" }));
        let ok = measure("docx", DOCX);
        assert!(ok[0]["ok"] == json!(true) && texts(&ok).contains(&"opens fine".to_string()));
        assert!(measure("pdf", b"hello")[0]["ok"] == json!(false));
        assert!(measure("xls", b"PK\x03\x04")[0]["ok"] == json!(false), "old xls is not a zip");
        assert!(measure("xls", &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0])[0]["ok"] == json!(true));
        assert!(measure("png", b"GIF89a...")[0]["ok"] == json!(false));
        // Text: lines and words, with a thousands separator.
        let words = "alpha ".repeat(1280);
        let t = texts(&measure("txt", words.as_bytes()));
        assert!(t.contains(&"1,280 words".to_string()) && t.contains(&"1 line".to_string()), "{t:?}");
        assert!(texts(&measure("csv", b"a,b\n1,2\n3,4\n")).contains(&"3 lines".to_string()));
        assert!(measure("txt", &[0xff, 0xfe, 0xfd])[0]["ok"] == json!(false));
        // Links, counted for md and html only.
        let md = texts(&measure("md", b"# T\nsee [a](http://x.test) and [b](https://y.test)\n"));
        assert!(md.contains(&"2 links".to_string()), "{md:?}");
        let html = texts(&measure("html", b"<a href=\"/a\">a</a>"));
        assert!(html.contains(&"1 link".to_string()), "{html:?}");
        assert!(!texts(&measure("txt", b"http://x.test")).iter().any(|x| x.contains("link")));
        // Images.
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&1600u32.to_be_bytes());
        png.extend_from_slice(&900u32.to_be_bytes());
        assert!(texts(&measure("png", &png)).contains(&"1600 \u{d7} 900".to_string()));
        let mut gif = b"GIF89a".to_vec();
        gif.extend_from_slice(&[0x40, 0x01, 0xC8, 0x00]);
        assert_eq!(image_size("gif", &gif), Some((320, 200)));
        let jpg = [0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0, 0, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x02, 0x58, 0x03, 0x20, 0x03];
        assert_eq!(image_size("jpg", &jpg), Some((800, 600)));
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0\0\0\0\0".to_vec();
        webp.extend_from_slice(&[0x1f, 0x03, 0x00, 0x57, 0x02, 0x00]);
        assert_eq!(image_size("webp", &webp), Some((800, 600)));
        // PDF pages: /Pages is not a page.
        let pdf = b"%PDF-1.4\n1 0 obj<</Type /Pages /Count 2>>endobj 2 0 obj<</Type /Page>>endobj 3 0 obj<</Type/Page>>endobj";
        assert_eq!(pdf_pages(pdf), Some(2));
        assert!(texts(&measure("pdf", pdf)).contains(&"2 pages".to_string()));
        assert_eq!(pdf_pages(b"%PDF-1.4 nothing"), None);
        assert!(!texts(&measure("pdf", b"%PDF-1.4 nothing")).iter().any(|x| x.contains("page")));
        // Sizes.
        assert_eq!(human_size(1), "1 byte");
        assert_eq!(human_size(2048), "2.0 KB");
        assert_eq!(fmt_num(1234567), "1,234,567");
    }

    #[test]
    fn checked_never_holds_text_from_the_file() {
        let secret = "ZEBRA-SECRET-PHRASE";
        let body = format!("# {secret}\n{secret} [link](http://{secret}.test)\n");
        for fmt in ["md", "txt", "html", "csv", "json", "svg"] {
            let j = json!(measure(fmt, body.as_bytes())).to_string();
            assert!(!j.contains(secret) && !j.contains("ZEBRA"), "{fmt}: {j}");
        }
        let mut pdf = b"%PDF-1.4 ".to_vec();
        pdf.extend_from_slice(secret.as_bytes());
        assert!(!json!(measure("pdf", &pdf)).to_string().contains("ZEBRA"));
        // Nor does the Bot's note or title reach it (through publish).
        let c = conn();
        let dir = tmp("nosecret");
        let mut n = file_nv("b1", None, Some(secret), "md", body.as_bytes());
        n.note = secret;
        let p = publish_version(&c, &dir, &n).unwrap();
        assert!(!get_ver(&c, p.art.id, 1).unwrap().checked.unwrap().contains("ZEBRA"));
        let _ = std::fs::remove_dir_all(dir);
    }

    async fn hand_in(http: &reqwest::Client, base: &str, dir: &FsPath, bot: &str, name: &str, bytes: &[u8], extra: Value) -> reqwest::Response {
        std::fs::create_dir_all(dir.join("ws")).unwrap();
        let f = dir.join("ws").join(name);
        std::fs::write(&f, bytes).unwrap();
        let mut body = json!({ "from": bot, "path": f.to_str().unwrap(), "kind": "file", "title": name });
        for (k, v) in extra.as_object().cloned().unwrap_or_default() {
            body[k] = v;
        }
        http.post(format!("{base}/api/artifact/publish")).header("x-test-caller", "bot").json(&body).send().await.unwrap()
    }

    #[tokio::test]
    async fn office_and_unknown_files_only_download_and_text_is_shown_safely() {
        let (app, dir) = test_app();
        let bot = app.db.create_bot("Writer", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        // A bot publishing a docx without --kind file is told how.
        std::fs::create_dir_all(dir.join("ws")).unwrap();
        std::fs::write(dir.join("ws/x.docx"), DOCX).unwrap();
        let r = http.post(format!("{base}/api/artifact/publish")).header("x-test-caller", "bot").json(&json!({ "from": bot, "path": dir.join("ws/x.docx").to_str().unwrap(), "title": "X" })).send().await.unwrap();
        assert_eq!(r.status(), 400);
        assert!(r.text().await.unwrap().contains("hand-in"));
        let mut ids = HashMap::new();
        for (name, bytes) in [("plan.docx", DOCX.to_vec()), ("sheet.xlsx", DOCX.to_vec()), ("doc.pdf", b"%PDF-1.4 <script>".to_vec()), ("blob.weird", b"<script>alert(1)</script>".to_vec()), ("notes.txt", b"hello <b>world</b>".to_vec()), ("t.csv", b"a,b\n1,2".to_vec()), ("d.json", b"{}".to_vec())] {
            let r = hand_in(&http, &base, &dir, &bot, name, &bytes, json!({})).await;
            assert_eq!(r.status(), 200, "{name}");
            ids.insert(name, app.db.with(|c| c.query_row("SELECT MAX(id) FROM artifacts", [], |r| r.get::<_, i64>(0))).unwrap());
        }
        for name in ["plan.docx", "sheet.xlsx", "doc.pdf", "blob.weird"] {
            let r = http.get(format!("{base}/api/artifacts/{}/v/1", ids[name])).send().await.unwrap();
            assert_eq!(r.status(), 200);
            let cd = r.headers()["content-disposition"].to_str().unwrap().to_string();
            assert!(cd.starts_with("attachment; filename=\"") && cd.contains(name.rsplit('.').next().unwrap()), "{name}: {cd}");
            assert_eq!(r.headers()["x-content-type-options"], "nosniff", "{name}");
            assert_eq!(r.headers()["content-security-policy"], CSP, "{name}");
            let ct = r.headers()["content-type"].to_str().unwrap().to_string();
            assert!(!ct.contains("html"), "{name}: {ct}");
            // The raw route is the same.
            let r = http.get(format!("{base}/api/artifacts/{}/v/1?raw=1", ids[name])).send().await.unwrap();
            assert!(r.headers().contains_key("content-disposition"), "{name} raw");
        }
        assert_eq!(http.get(format!("{base}/api/artifacts/{}/v/1", ids["blob.weird"])).send().await.unwrap().headers()["content-type"], "application/octet-stream");
        for name in ["notes.txt", "t.csv", "d.json"] {
            for raw in ["", "?raw=1"] {
                let r = http.get(format!("{base}/api/artifacts/{}/v/1{raw}", ids[name])).send().await.unwrap();
                assert!(!r.headers().contains_key("content-disposition"), "{name}");
                assert_eq!(r.headers()["content-type"], "text/plain; charset=utf-8", "{name}");
                assert_eq!(r.headers()["content-security-policy"], CSP);
                assert_eq!(r.headers()["x-content-type-options"], "nosniff");
            }
        }
        // The file is stored byte for byte.
        assert_eq!(http.get(format!("{base}/api/artifacts/{}/v/1", ids["notes.txt"])).send().await.unwrap().text().await.unwrap(), "hello <b>world</b>");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_list_has_state_kind_checked_and_filters() {
        let (app, dir) = test_app();
        let bot = app.db.create_bot("Writer", "#fff", "bean", "none", None, false).id;
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        hand_in(&http, &base, &dir, &bot, "one.md", b"# One\nsome words [x](http://x.test)\n", json!({ "job": "j1", "project": "p1" })).await;
        hand_in(&http, &base, &dir, &bot, "two.docx", DOCX, json!({ "project": "p2" })).await;
        let r = bot_publish(&http, &base, &dir, &bot, "A dash", None).await;
        assert_eq!(r.status(), 200);
        let get = |q: &str| {
            let http = http.clone();
            let url = format!("{base}/api/artifacts{q}");
            async move { http.get(url).send().await.unwrap().json::<Value>().await.unwrap() }
        };
        let all = get("").await;
        let one = all.as_array().unwrap().iter().find(|a| a["title"] == "one.md").unwrap().clone();
        assert_eq!((one["state"].clone(), one["status"].clone(), one["kind"].clone()), (json!("review"), json!("pending"), json!("file")));
        assert_eq!((one["version"].clone(), one["versions"].clone(), one["openComments"].clone()), (json!(1), json!(1), json!(0)));
        assert_eq!((one["jobId"].clone(), one["projectId"].clone()), (json!("j1"), json!("p1")));
        assert_eq!(one["checked"], json!([{ "ok": true, "text": "opens fine" }, { "ok": true, "text": "36 bytes" }, { "ok": true, "text": "2 lines" }, { "ok": true, "text": "5 words" }, { "ok": true, "text": "1 link" }]));
        let two = all.as_array().unwrap().iter().find(|a| a["title"] == "two.docx").unwrap();
        assert_eq!(two["jobId"], Value::Null);
        // Filters.
        let n = |v: Value| v.as_array().unwrap().len();
        assert_eq!(n(get("?kind=file").await), 2);
        assert_eq!(n(get("?kind=dashboard").await), 1);
        assert_eq!(n(get("?kind=movie").await.as_array().map(|_| json!([])).unwrap_or(json!([]))), 0);
        assert_eq!(http.get(format!("{base}/api/artifacts?kind=movie")).send().await.unwrap().status(), 400);
        assert_eq!(http.get(format!("{base}/api/artifacts?state=pending")).send().await.unwrap().status(), 400);
        assert_eq!(n(get("?state=review").await), 3);
        assert_eq!(n(get("?state=approved").await), 0);
        assert_eq!(n(get("?project=p1").await), 1);
        assert_eq!(n(get("?job=j1").await), 1);
        assert_eq!(n(get("?project=p2&kind=file&state=review").await), 1);
        // Oldest first for the "To review" row; newest first otherwise.
        app.db.with(|c| c.execute("UPDATE artifacts SET updated_at = id * 1000", [])).unwrap();
        let ids = |v: Value| v.as_array().unwrap().iter().map(|a| a["id"].as_i64().unwrap()).collect::<Vec<_>>();
        assert_eq!(ids(get("?state=review&order=oldest").await), [1, 2, 3]);
        assert_eq!(ids(get("").await), [3, 2, 1]);
        // One artifact: `versions` stays the full history.
        let g: Value = http.get(format!("{base}/api/artifacts/{}", one["id"])).send().await.unwrap().json().await.unwrap();
        assert_eq!(g["versions"].as_array().unwrap().len(), 1);
        assert_eq!(g["versionCount"], 1);
        assert_eq!(g["versions"][0]["checked"], one["checked"]);
        // Decide shows up as the new state.
        let id = one["id"].as_i64().unwrap();
        let r = http.post(format!("{base}/api/artifacts/{id}/decide")).json(&json!({ "version": 1, "decision": "changes", "comment": "shorter" })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(n(get("?state=changes").await), 1);
        assert_eq!(get("").await.as_array().unwrap().iter().find(|a| a["id"] == id).unwrap()["state"], "changes");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn set_delays(app: &App, note: u64, undo: u64) {
        super::super::settings::set(app, "artifact_note_delay_ms", &note.to_string());
        super::super::settings::set(app, "artifact_undo_ms", &undo.to_string());
    }

    /// How many verdict notes the Bot has received.
    fn notes(app: &App, bot: &str) -> usize {
        app.db.messages(bot, 100).iter().filter(|m| m.role == "user" && (m.bot_text().contains("approved") || m.bot_text().contains("requested changes") || m.bot_text().contains("rejected"))).count()
    }

    fn one_file(app: &App) -> (String, i64) {
        let bot = app.db.create_bot("Writer", "#fff", "bean", "none", None, false).id;
        let p = app.db.with(|c| publish_version(c, &app.cfg.data_dir, &file_nv(&bot, None, Some("Draft"), "md", b"# hi"))).unwrap();
        (bot, p.art.id)
    }

    #[tokio::test]
    async fn the_review_door_takes_every_verdict() {
        let (app, dir) = test_app();
        set_delays(&app, 0, 15_000);
        for (action, state, text) in [("approve", "approved", ""), ("changes", "changes", "Shorter"), ("reject", "rejected", "")] {
            let (bot, id) = one_file(&app);
            let r = review(&app, id, action, text, &[]).unwrap();
            assert_eq!((r["state"].clone(), r["status"].clone(), r["ok"].clone()), (json!(state), json!(if state == "approved" { "approved" } else { state }), json!(true)), "{action}");
            assert_eq!(app.db.with(|c| get_art(c, id)).unwrap().status, state);
            let g = app.db.with(|c| get_ver(c, id, 1)).unwrap();
            assert_eq!((g.decision.as_deref(), g.comment.as_deref().unwrap_or("")), (Some(state), text));
            tokio::time::sleep(Duration::from_millis(80)).await;
            assert_eq!(notes(&app, &bot), 1, "{action}: the Bot got one note");
        }
        let (_, id) = one_file(&app);
        assert_eq!(review(&app, id, "changes", "  ", &[]).err().unwrap().0, StatusCode::BAD_REQUEST, "changes need words");
        assert_eq!(review(&app, id, "dance", "", &[]).err().unwrap().0, StatusCode::BAD_REQUEST);
        assert_eq!(review(&app, id, "comment", "hi", &[]).err().unwrap().0, StatusCode::BAD_REQUEST, "a comment needs a comment");
        assert_eq!(app.db.with(|c| get_art(c, id)).unwrap().status, "pending", "nothing was decided by the refused calls");
        // Ask for changes with draft comments: they go into the note as "- <text>" lines, with the view.
        let cs = [json!({ "x": 0.1, "y": 0.2, "text": "Logo too small" }), json!({ "text": "Fix the date" })];
        assert_eq!(with_comments("", &cs, ""), "- Logo too small\n- Fix the date");
        assert_eq!(with_comments("Redo it", &cs, "phone"), "Redo it\n(on the phone view)\n- Logo too small\n- Fix the date");
        assert_eq!(with_comments(" Plain ", &[], "phone"), "Plain");
        let r = review_view(&app, id, None, "changes", "", &cs, "phone").unwrap();
        assert_eq!(r["state"], "changes", "comments alone are enough for a change request");
        tokio::time::sleep(Duration::from_millis(80)).await;
        let m = app.db.messages(&app.db.with(|c| get_art(c, id)).unwrap().bot_id, 20).into_iter().find(|m| m.bot_text().contains("requested changes")).unwrap();
        // They are stored as pins, and the Bot's note numbers them as on the board.
        let t = m.bot_text();
        assert!(t.contains("1. [comment ") && t.contains("phone view") && t.contains(": Logo too small") && t.contains("2. [comment ") && t.contains("the whole board: Fix the date"), "{}", t);
        // The chat shows a plain card: no commands, no numbers.
        assert!(m.text.starts_with("You asked for changes on") && m.text.contains("2 comments") && m.text.contains("Phone view") && !m.text.contains("botctl") && !m.text.contains("[comment") && !m.text.contains('%'), "{}", m.text);
        assert_eq!(m.kind.as_deref(), Some("review"));
        assert_eq!(app.db.with(|c| super::super::board_comments::open_count(c, id)), 2);
        let (_, id) = one_file(&app);
        assert_eq!(review(&app, 999, "approve", "", &[]).err().unwrap().0, StatusCode::NOT_FOUND);
        review(&app, id, "approve", "", &[]).unwrap();
        assert_eq!(review(&app, id, "approve", "", &[]).err().unwrap().0, StatusCode::CONFLICT, "one verdict per version");
        // An approved version (a live dashboard, say) can still be rejected later.
        review(&app, id, "reject", "", &[]).unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn undo_inside_the_window_holds_the_bot_note() {
        let (app, dir) = test_app();
        set_delays(&app, 150, 15_000);
        let (bot, id) = one_file(&app);
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        // A Bot may not undo.
        review(&app, id, "changes", "Bolder", &[]).unwrap();
        assert_eq!(http.post(format!("{base}/api/artifacts/{id}/undo")).header("x-test-caller", "bot").send().await.unwrap().status(), 403);
        assert_eq!(notes(&app, &bot), 0, "held");
        let r = http.post(format!("{base}/api/artifacts/{id}/undo")).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(r.json::<Value>().await.unwrap()["state"], "review");
        let a = app.db.with(|c| get_art(c, id)).unwrap();
        assert_eq!(a.status, "pending");
        let v = app.db.with(|c| get_ver(c, id, 1)).unwrap();
        assert!(v.decision.is_none() && v.comment.is_none() && v.decided_at.is_none());
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(notes(&app, &bot), 0, "the Bot was never told");
        assert_eq!(http.post(format!("{base}/api/artifacts/{id}/undo")).send().await.unwrap().status(), 409, "nothing left to undo");
        // Decide again after the undo: only the new verdict is delivered, once.
        review(&app, id, "approve", "", &[]).unwrap();
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(notes(&app, &bot), 1);
        let m = app.db.messages(&bot, 10).into_iter().find(|m| m.text.contains("approved")).unwrap();
        assert!(!m.text.contains("Bolder"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn board_comments_ride_the_verdict_and_an_undo_drops_them() {
        use super::super::board_comments::{comments_of, open_count};
        let (app, dir) = test_app();
        set_delays(&app, 150, 15_000);
        let bot = app.db.create_bot("Maker", "#fff", "bean", "none", None, false).id;
        let board = |app: &App| {
            let nv = NewVersion { kind: Some("dashboard"), format: "html", bytes: b"<p>hi</p>", ..file_nv(&bot, None, Some("Sales"), "html", b"") };
            app.db.with(|c| publish_version(c, &app.cfg.data_dir, &nv)).unwrap().art.id
        };
        let id = board(&app);
        let pins = [json!({ "x": 0.5, "y": 0.25, "text": "Bigger total" })];
        // A bad pin refuses the whole verdict.
        assert_eq!(review_view(&app, id, None, "changes", "", &[json!({ "x": 2, "y": 0.1, "text": "x" })], "").err().unwrap().0, StatusCode::BAD_REQUEST);
        assert_eq!(app.db.with(|c| get_art(c, id)).unwrap().status, "pending");
        // Ask for changes with a pin on page 2: stored at once (the pin shows), the note is held.
        review_view(&app, id, None, "changes", "", &pins, "page 2").unwrap();
        let cs = app.db.with(|c| comments_of(c, id));
        assert_eq!((cs.len(), cs[0]["view"].as_str()), (1, Some("p2")));
        assert_eq!(notes(&app, &bot), 0, "held");
        // Undo drops the pin with the verdict.
        undo_verdict(&app, id).unwrap();
        assert!(app.db.with(|c| comments_of(c, id)).is_empty(), "the undone verdict's comments are gone");
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(notes(&app, &bot), 0);
        // Comments alone go at once, as one note; then the count of open comments shows on the list.
        let r = review(&app, id, "comment", "", &pins).unwrap();
        assert_eq!(r["sent"], 1);
        assert!(app.db.messages(&bot, 10).iter().any(|m| m.bot_text().contains("left a comment") && m.bot_text().contains("Bigger total") && m.text.starts_with("You left 1 comment") && !m.text.contains("botctl")));
        assert_eq!(app.db.with(|c| open_count(c, id)), 1);
        // A rejected board: no run, and no more comments until it is restored.
        set_delays(&app, 0, 15_000);
        let users = |app: &App| app.db.messages(&bot, 50).into_iter().filter(|m| m.role == "user").count();
        let before = users(&app);
        review(&app, id, "reject", "Not this", &[]).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(users(&app), before, "a rejected board starts no run");
        assert_eq!(review(&app, id, "comment", "", &pins).err().unwrap().0, StatusCode::CONFLICT);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn undo_is_refused_after_the_window_or_after_the_note() {
        let (app, dir) = test_app();
        // Window over (0 ms): refused, verdict stays, the note still goes out.
        set_delays(&app, 120, 0);
        let (bot, id) = one_file(&app);
        review(&app, id, "approve", "", &[]).unwrap();
        tokio::time::sleep(Duration::from_millis(5)).await;
        let e = undo_verdict(&app, id).err().unwrap();
        assert_eq!((e.0, e.1.as_str()), (StatusCode::CONFLICT, "It is too late to undo."));
        assert_eq!(app.db.with(|c| get_art(c, id)).unwrap().status, "approved");
        tokio::time::sleep(Duration::from_millis(350)).await;
        assert_eq!(notes(&app, &bot), 1);
        // Inside the window, but the note already went: refused.
        set_delays(&app, 0, 15_000);
        let (bot2, id2) = one_file(&app);
        review(&app, id2, "reject", "no", &[]).unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(notes(&app, &bot2), 1);
        let e = undo_verdict(&app, id2).err().unwrap();
        assert_eq!(e.0, StatusCode::CONFLICT);
        assert!(e.1.contains("already has"));
        assert_eq!(app.db.with(|c| get_art(c, id2)).unwrap().status, "rejected");
        // Nothing decided yet: nothing to undo. Unknown artifact: 404.
        let (_, id3) = one_file(&app);
        assert_eq!(undo_verdict(&app, id3).err().unwrap().0, StatusCode::CONFLICT);
        assert_eq!(undo_verdict(&app, 999).err().unwrap().0, StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn undo_brings_back_the_waiting_item() {
        let (app, dir) = test_app();
        set_delays(&app, 60_000, 15_000);
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let bot = app.db.create_bot("Writer", "#fff", "bean", "none", None, false).id;
        let r = hand_in(&http, &base, &dir, &bot, "memo.md", b"# memo", json!({})).await;
        assert_eq!(r.status(), 200);
        assert_eq!(open_reviews(&app), 1);
        let r = http.post(format!("{base}/api/artifacts/1/decide")).json(&json!({ "version": 1, "decision": "approve" })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(open_reviews(&app), 0);
        assert_eq!(http.post(format!("{base}/api/artifacts/1/undo")).send().await.unwrap().status(), 200);
        assert_eq!(open_reviews(&app), 1, "waiting on you again");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_stale_open_row_of_a_decided_board_is_closed_by_the_sweep() {
        let (app, dir) = test_app();
        set_delays(&app, 60_000, 15_000);
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let bot = app.db.create_bot("Writer", "#fff", "bean", "none", None, false).id;
        assert_eq!(hand_in(&http, &base, &dir, &bot, "memo.md", b"# memo", json!({})).await.status(), 200);
        let r = http.post(format!("{base}/api/artifacts/1/decide")).json(&json!({ "version": 1, "decision": "approve" })).send().await.unwrap();
        assert_eq!(r.status(), 200);
        // An old row that never closed: still "open" although the board is approved.
        app.db.with(|c| c.execute("UPDATE waiting SET status = 'open', closed_at = NULL, outcome = NULL WHERE kind = 'artifact'", []).unwrap());
        assert_eq!(open_reviews(&app), 1);
        waiting::sweep(&app);
        assert_eq!(open_reviews(&app), 0, "a decided board no longer waits on anyone");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn opening_a_doc_closes_its_review_item_and_tells_the_bot_without_a_run() {
        let (app, dir) = test_app();
        let base = serve(app.clone()).await;
        let http = reqwest::Client::new();
        let bot = app.db.create_bot("Writer", "#fff", "bean", "none", None, false).id;
        assert_eq!(hand_in(&http, &base, &dir, &bot, "memo.md", b"# memo", json!({})).await.status(), 200);
        assert_eq!(open_reviews(&app), 1);
        let before = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM messages", [], |r| r.get::<_, i64>(0))).unwrap();
        assert_eq!(http.get(format!("{base}/api/artifacts/1/doc")).send().await.unwrap().status(), 200);
        let status: String = app.db.with(|c| c.query_row("SELECT status FROM artifacts WHERE id = 1", [], |r| r.get(0))).unwrap();
        assert_eq!(status, "approved", "opening a Doc takes it out of review");
        assert_eq!(open_reviews(&app), 0, "and its item on Today is closed, so the Bot no longer says Needs you");
        let after = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM messages", [], |r| r.get::<_, i64>(0))).unwrap();
        assert_eq!(after, before + 1, "the Bot is told once, in a quiet note");
        let queued: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM messages WHERE bot_id = ? AND status = 'queued'", [&bot], |r| r.get(0))).unwrap();
        let (shown, told): (String, String) = app.db.with(|c| c.query_row("SELECT text, for_bot FROM messages ORDER BY id DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))).unwrap();
        assert!(told.contains("out of review") && told.contains("No reply is needed"), "{told}");
        assert!(shown.starts_with("You opened") && !shown.contains("artifact"), "{shown}");
        assert_eq!(queued, 0, "and no run is started");
        assert_eq!(http.get(format!("{base}/api/artifacts/1/doc")).send().await.unwrap().status(), 200);
        let again = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM messages", [], |r| r.get::<_, i64>(0))).unwrap();
        assert_eq!(again, after, "opening it again says nothing more");
        let _ = std::fs::remove_dir_all(dir);
    }
}
