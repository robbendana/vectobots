//! "Make something new": a blank Slides deck or Sheet started by the person, with no Bot needed.
//! It is an ordinary artifact (a Markdown deck of type "presentation", or a CSV sheet) owned by the lead Bot unless one is named,
//! so everything a Bot can do with an artifact it made (edit it, add a version) works the same.
use super::*;

const DECK: &str = "# Untitled deck\n\n---\n\n# First slide\n\n- Say the main point here\n- Add a second point\n";
const SHEET: &str = ",,\n,,\n,,\n";
/// A small table with numbers in it, so the Chart view has something to draw the first time.
const DATA: &str = "Month,Sales,Costs\nJan,12,8\nFeb,15,9\nMar,14,10\nApr,19,11\nMay,23,12\n";

/// `POST /api/artifacts/new-file { type: "slides" | "sheet" | "data" | "whiteboard", title?, botId? }`
pub async fn new_file(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let which = v["type"].as_str().unwrap_or("");
    let title_in: String = v["title"].as_str().map(str::trim).unwrap_or("").chars().take(120).collect();
    let board;
    let (typ, kind, format, bytes, default_title, note): (&str, &str, &str, &[u8], &str, &str) = match which {
        "slides" => ("presentation", "file", "md", DECK.as_bytes(), "Untitled deck", "Started by you"),
        "sheet" => ("other", "file", "csv", SHEET.as_bytes(), "Untitled sheet", "Started by you"),
        "data" => ("other", "file", "csv", DATA.as_bytes(), "Untitled data", "Started by you"),
        "whiteboard" => {
            let scene = board::validate_scene(&json!({ "nodes": [{ "id": "start", "type": "note", "text": "Start here", "x": 120, "y": 100 }], "edges": [] })).map_err(bad)?;
            board = board::scene_page(if title_in.is_empty() { "Untitled whiteboard" } else { &title_in }, &scene).into_bytes();
            ("whiteboard", "whiteboard", "html", board.as_slice(), "Untitled whiteboard", "Started by you")
        }
        _ => return Err(bad("Choose slides, a sheet, data or a whiteboard.")),
    };
    let bot = match v["botId"].as_str().filter(|s| !s.is_empty()) {
        Some(id) => app.db.bot(id).ok_or_else(|| not_found("Bot"))?,
        None => app.db.main_bot().ok_or_else(|| bad("There is no Bot yet to own this."))?,
    };
    let title: String = if title_in.is_empty() { default_title.to_string() } else { title_in };
    let p = app.db.with(|c| publish_version(c, &app.cfg.data_dir, &NewVersion { bot_id: &bot.id, id: None, title: Some(&title), typ: Some(typ), kind: Some(kind), job_id: None, project_id: None, note, stage: "final", format, bytes, preview: None }))?;
    // The person made it and is looking at it: it is not waiting for a review.
    app.db.with(|c| c.execute("UPDATE artifacts SET status = 'approved' WHERE id = ?", [p.art.id])).ok();
    Ok(Json(json!({ "id": p.art.id, "version": p.version, "botId": bot.id })))
}

// ---- Pictures on slides: a picture you add from your computer is kept beside the deck ----

const MAX_PIC: usize = 8 * 1024 * 1024;

/// The kind of picture these bytes are, by what they start with (never by the name they came with).
fn pic_ext(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if b.starts_with(b"GIF8") {
        Some("gif")
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// `POST /api/artifacts/{id}/slide-image` (user only, the picture's bytes as the body). Answers `{ url }` for the deck's Markdown.
pub async fn slide_image_upload(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, body: axum::body::Bytes) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    if body.len() > MAX_PIC {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "That picture is over 8 MB. Use a smaller one.".into()));
    }
    let ext = pic_ext(&body).ok_or_else(|| bad("That is not a picture the app can use. Use a PNG, JPG, GIF or WebP."))?;
    app.db.with(|c| get_art(c, id)).filter(|a| a.deleted_at.is_none() && a.typ == "presentation").ok_or_else(|| not_found("Deck"))?;
    let dir = docs::dir(&app.cfg.data_dir, id).join("img");
    let name = format!("{:x}.{ext}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    let bytes = body.to_vec();
    let d2 = dir.clone();
    let n2 = name.clone();
    tokio::task::spawn_blocking(move || std::fs::create_dir_all(&d2).and_then(|_| std::fs::write(d2.join(n2), bytes))).await.ok().and_then(|r| r.ok()).ok_or_else(|| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save the picture.".into()))?;
    Ok(Json(json!({ "url": format!("/api/artifacts/{id}/img/{name}") })))
}

/// A stored slide picture's file name: letters, digits and one dot, nothing that walks out of the folder.
pub fn pic_name_ok(n: &str) -> bool {
    let Some((stem, ext)) = n.rsplit_once('.') else { return false };
    !stem.is_empty() && stem.len() <= 40 && stem.chars().all(|c| c.is_ascii_alphanumeric()) && matches!(ext, "png" | "jpg" | "gif" | "webp")
}

pub fn pic_path(data_dir: &FsPath, id: i64, name: &str) -> Option<std::path::PathBuf> {
    pic_name_ok(name).then(|| docs::dir(data_dir, id).join("img").join(name)).filter(|p| p.is_file())
}

/// `GET /api/artifacts/{id}/img/{name}` (user only).
pub async fn slide_image(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, name)): Path<(i64, String)>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let p = pic_path(&app.cfg.data_dir, id, &name).ok_or_else(|| not_found("Picture"))?;
    let ct = match name.rsplit('.').next() { Some("png") => "image/png", Some("jpg") => "image/jpeg", Some("gif") => "image/gif", _ => "image/webp" };
    let bytes = tokio::task::spawn_blocking(move || std::fs::read(p)).await.ok().and_then(|r| r.ok()).ok_or_else(|| not_found("Picture"))?;
    let mut res = Response::new(axum::body::Body::from(bytes));
    let h = res.headers_mut();
    h.insert(axum::http::header::CONTENT_TYPE, axum::http::HeaderValue::from_static(ct));
    h.insert("x-content-type-options", axum::http::HeaderValue::from_static("nosniff"));
    h.insert(axum::http::header::CACHE_CONTROL, axum::http::HeaderValue::from_static("private, max-age=3600"));
    Ok(res)
}
