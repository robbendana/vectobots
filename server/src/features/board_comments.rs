//! Comments on a board (a dashboard, design page or whiteboard the Bots made).
//!
//! The owner presses Comment, taps a spot on the preview (or comments on the whole board) and
//! types. Comments wait as drafts in the page and go to the maker Bot together as ONE note (one
//! run), either alone ("Send 3 comments") or with Ask for changes. Each is kept with the version
//! and the view it was made on (desktop or phone, the spot as a share of width and height). The
//! Bot answers under each pin (`botctl artifact reply <comment> "..."`, 60 words at most). Pins
//! are drawn by the web app over the sandboxed page, never by the page's own code. Comments work
//! on every version, also on a live dashboard that is already approved.

use super::artifacts::{get_art, get_ver, user_name};
use super::{activity, user_only, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path, State};
use axum::{routing, Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::sync::Arc;

pub struct F;

pub const MAX_TEXT: usize = 500;
/// A Bot's answer under a pin, in words.
pub const MAX_REPLY_WORDS: usize = 60;
/// Comments sent in one note.
pub const MAX_BATCH: usize = 20;

impl Feature for F {
    fn name(&self) -> &'static str {
        "board_comments"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS board_comments (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               artifact_id INTEGER NOT NULL,
               version INTEGER NOT NULL,
               view TEXT NOT NULL DEFAULT 'desktop',
               x REAL,
               y REAL,
               text TEXT NOT NULL,
               message_id INTEGER,
               created_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS board_comments_art ON board_comments (artifact_id, version);",
        )
        .unwrap();
        let _ = c.execute("ALTER TABLE board_comments ADD COLUMN reply TEXT", []);
        let _ = c.execute("ALTER TABLE board_comments ADD COLUMN replied_at INTEGER", []);
        let _ = c.execute("ALTER TABLE board_comments ADD COLUMN closed INTEGER NOT NULL DEFAULT 0", []);
        // Set on comments that came with a verdict (its decided_at): they reach the Bot in the verdict's
        // held note, and an undo of the verdict drops them.
        let _ = c.execute("ALTER TABLE board_comments ADD COLUMN verdict_at INTEGER", []);
    }

    fn on_start(&self, _app: &std::sync::Arc<App>) {
        super::jobs::register_comments(store_for_job);
    }

    fn prompt(&self, app: &App, bot: &crate::db::Bot) -> Option<String> {
        let since = now() - REJECT_MEMORY_MS;
        let rejected = app.db.with(|c| recent_rejections(c, &bot.id, since));
        if rejected.is_empty() && !super::artifacts::has_for_bot(app, &bot.id) {
            return None;
        }
        let mut t = String::from(
            "## Comments on your boards\n\
             The user can pin comments on a dashboard, page, design or whiteboard you made. They reach you as one note, each with its number. \
             Answer each under its pin with `botctl artifact reply <comment> \"...\"` (60 words at most). Write each answer to the user in plain words: say what you changed or will do, with no ids, commands or file names. If one asks for a change, publish a new version.\n",
        );
        if !rejected.is_empty() {
            t.push_str("Recently rejected by the user (don't use them, don't refresh them, and ask before you remake one):\n");
            for (id, title, version, why) in rejected {
                let why = why.filter(|w| !w.trim().is_empty()).map(|w| format!(": {w}")).unwrap_or_default();
                t.push_str(&format!("- artifact {id} \"{title}\" v{version}{why}\n"));
            }
        }
        Some(t)
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/artifacts/{id}/comments", routing::get(list).post(add))
            .route("/artifact/comment-reply", routing::post(bot_reply))
            .route("/artifact-comments/{cid}/close", routing::post(close))
    }
}

// ---- Pure helpers (unit tested) ----

/// The view a comment was made on: "desktop" or "phone" for a board, "p<n>" (page n) for a file
/// in the Library. Anything else is refused.
pub fn check_view(v: Option<&str>) -> Result<String, String> {
    match v.unwrap_or("desktop") {
        "desktop" | "phone" => Ok(v.unwrap_or("desktop").to_string()),
        p if p.len() > 1 && p.len() <= 5 && p.starts_with('p') && p[1..].bytes().all(|b| b.is_ascii_digit()) && &p[1..] != "0" && !p[1..].starts_with('0') => Ok(p.to_string()),
        _ => Err("The view is \"desktop\", \"phone\" or a page like \"p3\".".into()),
    }
}
/// The review door's view words: "" means the default (desktop), "page 3" means "p3".
pub fn view_arg(v: &str) -> Option<String> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    Some(match v.strip_prefix("page ") {
        Some(n) => format!("p{}", n.trim()),
        None => v.to_string(),
    })
}

fn view_words(view: &str) -> String {
    match view.strip_prefix('p') {
        Some(n) if view != "phone" => format!("page {n}"),
        _ => format!("{view} view"),
    }
}

/// A spot on the preview, as a share of its width and height (0 to 1). None means "the whole board".
pub fn check_spot(x: Option<f64>, y: Option<f64>) -> Result<Option<(f64, f64)>, String> {
    match (x, y) {
        (None, None) => Ok(None),
        (Some(x), Some(y)) if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) => Ok(Some((x, y))),
        _ => Err("That spot is outside the board.".into()),
    }
}

pub fn check_text(t: &str) -> Result<String, String> {
    let t = t.trim();
    if t.is_empty() {
        return Err("Write the comment first.".into());
    }
    if t.chars().count() > MAX_TEXT {
        return Err(format!("Keep a comment under {MAX_TEXT} characters."));
    }
    Ok(t.to_string())
}

/// Where on the board, in words a Bot can use: "top left", "middle", "bottom right".
pub fn spot_words(x: f64, y: f64) -> String {
    let row = if y < 1.0 / 3.0 { "top" } else if y < 2.0 / 3.0 { "middle" } else { "bottom" };
    let col = if x < 1.0 / 3.0 { "left" } else if x < 2.0 / 3.0 { "" } else { "right" };
    match (row, col) {
        ("middle", "") => "middle".into(),
        (r, "") => format!("{r} middle"),
        (r, c) => format!("{r} {c}"),
    }
}

/// A spot on the board as shares of width and height, or None for the whole board.
pub type Spot = Option<(f64, f64)>;
/// One comment, ready to send: (id, spot, text).
pub type Item = (i64, Spot, String);

/// The lines for some comments, one per pin, numbered as on the board.
pub fn comment_lines(view: &str, items: &[Item]) -> String {
    items
        .iter()
        .enumerate()
        .map(|(n, (cid, spot, text))| {
            let at = match spot {
                Some((x, y)) => format!("{}, {} ({}% across, {}% down)", view_words(view), spot_words(*x, *y), (x * 100.0).round() as i64, (y * 100.0).round() as i64),
                None => "the whole board".into(),
            };
            format!("{}. [comment {cid}] {at}: {text}", n + 1)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The same comments as the user sees them in the chat: where they pinned it in words, then what they wrote. No numbers.
pub fn plain_comment_lines(view: &str, items: &[Item]) -> Vec<String> {
    items
        .iter()
        .map(|(_, spot, text)| match spot {
            Some((x, y)) => format!("{}, {}: {text}", cap_first(&view_words(view)), spot_words(*x, *y)),
            None => text.clone(),
        })
        .collect()
}

fn cap_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// How many comments, in words: "1 comment", "3 comments".
pub fn count_words(n: usize) -> String {
    if n == 1 { "1 comment".into() } else { format!("{n} comments") }
}

/// The plain card the chat shows when the user sends comments alone: a headline, then one line per comment.
pub fn comments_shown(title: &str, view: &str, items: &[Item]) -> String {
    let head = format!("You left {} on \u{201c}{title}\u{201d}", count_words(items.len()));
    std::iter::once(head).chain(plain_comment_lines(view, items)).collect::<Vec<_>>().join("\n")
}

/// How the Bot answers, added to any note that carries comments.
pub fn reply_hint() -> String {
    format!("Answer each one under its pin with `botctl artifact reply <comment> \"...\"` ({MAX_REPLY_WORDS} words at most), in plain words for the user: what you changed or will do, no ids or commands.")
}

/// The note the Bot gets when comments are sent alone.
pub fn comments_text(who: &str, id: i64, title: &str, version: i64, view: &str, items: &[Item]) -> String {
    let n = items.len();
    let what = if n == 1 { "a comment".to_string() } else { format!("{n} comments") };
    format!(
        "{who} left {what} on \"{title}\" (artifact {id}, v{version}):\n{}\n{} If one asks for a change, publish a new version with `botctl artifact publish --id {id} ...` (for a live dashboard, new data is enough: `botctl artifact data {id} ...`).",
        comment_lines(view, items),
        reply_hint()
    )
}

/// A Bot's answer: at most `MAX_REPLY_WORDS` words, not empty.
pub fn check_reply(t: &str) -> Result<String, String> {
    let t = t.trim();
    if t.is_empty() {
        return Err("Write the answer.".into());
    }
    if t.split_whitespace().count() > MAX_REPLY_WORDS {
        return Err(format!("Keep the answer to {MAX_REPLY_WORDS} words. Put more into a new version."));
    }
    Ok(t.to_string())
}

/// Checks a batch of comments from the owner: a list of 1 to `MAX_BATCH` `{ x?, y?, text }`.
pub fn check_batch(raw: &Value) -> Result<Vec<(Spot, String)>, String> {
    let list = raw.as_array().ok_or("Send the comments as a list.")?;
    if list.is_empty() {
        return Err("Add a comment first.".into());
    }
    if list.len() > MAX_BATCH {
        return Err(format!("Send at most {MAX_BATCH} comments at a time."));
    }
    list.iter().map(|x| Ok((check_spot(x["x"].as_f64(), x["y"].as_f64())?, check_text(x["text"].as_str().unwrap_or(""))?))).collect()
}

/// Checks and stores a batch of comments. Returns them with their new ids; a bad batch stores nothing.
pub fn store_batch(c: &Connection, id: i64, version: i64, view: &str, raw: &Value, at: i64) -> Result<Vec<Item>, String> {
    let checked = check_batch(raw)?;
    Ok(checked.into_iter().map(|(spot, text)| (store(c, id, version, view, spot, &text, at), spot, text)).collect())
}

fn row_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "version": r.get::<_, i64>(1)?, "view": r.get::<_, String>(2)?,
        "x": r.get::<_, Option<f64>>(3)?, "y": r.get::<_, Option<f64>>(4)?, "text": r.get::<_, String>(5)?,
        "createdAt": r.get::<_, i64>(6)?, "reply": r.get::<_, Option<String>>(7)?, "repliedAt": r.get::<_, Option<i64>>(8)?,
        "closed": r.get::<_, i64>(9)? != 0,
    }))
}

pub fn comments_of(c: &Connection, id: i64) -> Vec<Value> {
    let mut s = c.prepare("SELECT id, version, view, x, y, text, created_at, reply, replied_at, closed FROM board_comments WHERE artifact_id = ? ORDER BY id").unwrap();
    s.query_map([id], row_json).unwrap().flatten().collect()
}

/// How long a reject stays in the Bot's prompt.
pub const REJECT_MEMORY_MS: i64 = 3 * 24 * 60 * 60 * 1000;

/// The boards of this Bot the user rejected since `since`: (id, title, version, why).
pub fn recent_rejections(c: &Connection, bot_id: &str, since: i64) -> Vec<(i64, String, i64, Option<String>)> {
    let mut s = c
        .prepare(
            "SELECT a.id, a.title, v.version, v.comment FROM artifacts a JOIN artifact_versions v ON v.artifact_id = a.id
             WHERE a.bot_id = ? AND a.status = 'rejected' AND a.deleted_at IS NULL AND v.decision = 'rejected' AND v.decided_at >= ?
             ORDER BY v.decided_at DESC LIMIT 10",
        )
        .unwrap();
    s.query_map(params![bot_id, since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).unwrap().flatten().collect()
}

/// Comments the Bot hasn't answered yet (the contract's `openComments`).
pub fn open_count(c: &Connection, id: i64) -> i64 {
    c.query_row("SELECT COUNT(*) FROM board_comments WHERE artifact_id = ? AND reply IS NULL AND closed = 0", [id], |r| r.get(0)).unwrap_or(0)
}

pub fn store(c: &Connection, id: i64, version: i64, view: &str, spot: Option<(f64, f64)>, text: &str, at: i64) -> i64 {
    c.execute(
        "INSERT INTO board_comments (artifact_id, version, view, x, y, text, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        params![id, version, view, spot.map(|s| s.0), spot.map(|s| s.1), text, at],
    )
    .ok();
    c.last_insert_rowid()
}

/// Stores the comments that come with a verdict made at `at` (they reach the Bot in its held note).
pub fn store_held(c: &Connection, id: i64, version: i64, view: &str, raw: &Value, at: i64) -> Result<Vec<Item>, String> {
    let items = store_batch(c, id, version, view, raw, at)?;
    for (cid, _, _) in &items {
        c.execute("UPDATE board_comments SET verdict_at = ? WHERE id = ?", params![at, cid]).ok();
    }
    Ok(items)
}

/// The comments that came with the verdict made at `at`, and the view they were made on.
pub fn held_items(c: &Connection, id: i64, version: i64, at: i64) -> (String, Vec<Item>) {
    let mut s = c.prepare("SELECT id, view, x, y, text FROM board_comments WHERE artifact_id = ? AND version = ? AND verdict_at = ? ORDER BY id").unwrap();
    let rows: Vec<(String, Item)> = s
        .query_map(params![id, version, at], |r| Ok((r.get::<_, String>(1)?, (r.get(0)?, r.get::<_, Option<f64>>(2)?.zip(r.get::<_, Option<f64>>(3)?), r.get(4)?))))
        .unwrap()
        .flatten()
        .collect();
    let view = rows.first().map(|r| r.0.clone()).unwrap_or_else(|| "desktop".into());
    (view, rows.into_iter().map(|r| r.1).collect())
}

/// Drops the comments that came with an undone verdict. Returns how many.
pub fn drop_held(c: &Connection, id: i64, version: i64, at: i64) -> usize {
    c.execute("DELETE FROM board_comments WHERE artifact_id = ? AND version = ? AND verdict_at = ?", params![id, version, at]).unwrap_or(0)
}

/// Comments alone (the review door's `comment`): stores them and sends them to the maker Bot as one
/// note, at once. A rejected board takes none.
pub fn add_comments(app: &Arc<App>, id: i64, version: i64, view: &str, comments: &[Value]) -> Result<Value, ApiError> {
    let a = app.db.with(|c| get_art(c, id)).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("No board with that number"))?;
    if a.status == "rejected" {
        return Err(ApiError(axum::http::StatusCode::CONFLICT, "You rejected this board. Restore it first.".into()));
    }
    app.db.with(|c| get_ver(c, id, version)).ok_or_else(|| bad("That version doesn't exist."))?;
    let items = app.db.with(|c| store_batch(c, id, version, view, &Value::Array(comments.to_vec()), now())).map_err(bad)?;
    let msg = app.db.add_message_plain(&a.bot_id, "user", &comments_shown(&a.title, view, &items), &comments_text(&user_name(app), id, &a.title, version, view, &items), Some("review"), Some("queued"));
    app.push_message(&msg);
    app.enqueue(msg);
    let n = items.len();
    activity::log(app, Some(&a.bot_id), "artifact", &format!("You left {n} comment{} on \"{}\" v{version}", if n == 1 { "" } else { "s" }, a.title), None, Some(&id.to_string()));
    app.send(json!({ "type": "boardComment", "id": id }));
    Ok(json!({ "ok": true, "sent": n, "comments": app.db.with(|c| comments_of(c, id)) }))
}

// ---- Handlers ----

/// User: every comment on a board, oldest first.
async fn list(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    app.db.with(|c| get_art(c, id)).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("No board with that number"))?;
    Ok(Json(json!(app.db.with(|c| comments_of(c, id)))))
}

/// User: `{ version, view: "desktop" | "phone", comments: [{ x?, y?, text }] }`. Stores them and sends
/// them to the maker Bot as one note.
async fn add(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let a = app.db.with(|c| get_art(c, id)).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("No board with that number"))?;
    let version = v["version"].as_i64().unwrap_or(a.current_version);
    let view = &check_view(v["view"].as_str()).map_err(bad)?;
    let comments = v["comments"].as_array().cloned().ok_or_else(|| bad("Send the comments as a list."))?;
    Ok(Json(add_comments(&app, id, version, view, &comments)?))
}

/// The artifact a result id names: "12", "artifact:12" or "a12" all mean artifact 12.
pub fn artifact_of_result(result_id: &str) -> Option<i64> {
    let digits: String = result_id.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<Vec<_>>().into_iter().rev().collect();
    digits.parse().ok()
}

/// The jobs module's comment store (contract v8): the owner's comments sent from a job page. Only
/// stores them, on the board's current version; the jobs module sends the one note itself.
fn store_for_job(app: &App, job_id: i64, result_id: &str, comments: &[Value]) -> Result<(), String> {
    let id = artifact_of_result(result_id).ok_or("No board with that number.")?;
    let a = app.db.with(|c| get_art(c, id)).filter(|a| a.deleted_at.is_none()).ok_or("No board with that number.")?;
    let job: Option<String> = app.db.with(|c| c.query_row("SELECT job_id FROM artifacts WHERE id = ?", [id], |r| r.get(0)).ok().flatten());
    if job.as_deref() != Some(job_id.to_string().as_str()) {
        return Err("That board belongs to another job.".into());
    }
    if a.status == "rejected" {
        return Err("You rejected this board. Restore it first.".into());
    }
    app.db.with(|c| store_batch(c, id, a.current_version, "desktop", &Value::Array(comments.to_vec()), now()))?;
    app.send(json!({ "type": "boardComment", "id": id }));
    Ok(())
}

/// User: close a comment (it is done) or open it again with `{ "closed": false }`. Closed pins fold away.
async fn close(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(cid): Path<i64>, body: Option<Json<Value>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let closed = body.map(|Json(v)| v["closed"].as_bool().unwrap_or(true)).unwrap_or(true);
    let art_id: i64 = app
        .db
        .with(|c| c.query_row("SELECT artifact_id FROM board_comments WHERE id = ?", [cid], |r| r.get(0)).ok())
        .ok_or_else(|| not_found("No comment with that number"))?;
    app.db.with(|c| c.execute("UPDATE board_comments SET closed = ? WHERE id = ?", params![closed as i64, cid]).ok());
    app.send(json!({ "type": "boardComment", "id": art_id }));
    Ok(Json(json!({ "id": cid, "closed": closed })))
}

/// Bot: `botctl artifact reply <comment> "..."`. Body `{ from, comment, text }`. Only the Bot that made the board.
async fn bot_reply(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = super::from_bot(&app, &v)?;
    let cid = v["comment"].as_i64().or_else(|| v["comment"].as_str().and_then(|s| s.trim().trim_start_matches('#').parse().ok())).ok_or_else(|| bad("Give the comment number."))?;
    let art_id: i64 = app
        .db
        .with(|c| c.query_row("SELECT artifact_id FROM board_comments WHERE id = ?", [cid], |r| r.get(0)).ok())
        .ok_or_else(|| not_found("No comment with that number"))?;
    let a = app.db.with(|c| get_art(c, art_id)).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("That board is gone"))?;
    if a.bot_id != bot.id {
        return Err(ApiError(axum::http::StatusCode::FORBIDDEN, "That board belongs to another Bot.".into()));
    }
    let text = check_reply(v["text"].as_str().unwrap_or("")).map_err(bad)?;
    app.db.with(|c| c.execute("UPDATE board_comments SET reply = ?, replied_at = ? WHERE id = ?", params![text, now(), cid]).ok());
    app.send(json!({ "type": "boardComment", "id": art_id }));
    Ok(format!("Your answer shows under comment {cid} on \"{}\".", a.title))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_ids_name_an_artifact() {
        assert_eq!(artifact_of_result("12"), Some(12));
        assert_eq!(artifact_of_result("artifact:12"), Some(12));
        assert_eq!(artifact_of_result("a7"), Some(7));
        assert_eq!(artifact_of_result("x"), None);
    }

    #[test]
    fn views_are_boards_or_pages() {
        assert_eq!(check_view(None).unwrap(), "desktop");
        assert_eq!(check_view(Some("phone")).unwrap(), "phone");
        assert_eq!(check_view(Some("p3")).unwrap(), "p3");
        assert_eq!(check_view(Some("p1200")).unwrap(), "p1200");
        for bad in ["p", "p0", "p03", "p12345", "tablet", "p3x", ""] {
            assert!(check_view(Some(bad)).is_err(), "{bad}");
        }
        let items = vec![(9, Some((0.1, 0.1)), "Typo here".to_string())];
        assert!(comment_lines("p3", &items).contains("page 3, top left"));
    }

    #[test]
    fn spots_and_text_are_checked() {
        assert_eq!(check_spot(None, None), Ok(None));
        assert_eq!(check_spot(Some(0.2), Some(0.9)), Ok(Some((0.2, 0.9))));
        assert!(check_spot(Some(1.2), Some(0.5)).is_err());
        assert!(check_spot(Some(0.2), None).is_err());
        assert_eq!(check_text("  Bigger title  ").unwrap(), "Bigger title");
        assert!(check_text("   ").is_err());
        assert!(check_text(&"x".repeat(MAX_TEXT + 1)).is_err());
    }

    #[test]
    fn the_bot_gets_one_note_with_every_pin() {
        assert_eq!(spot_words(0.1, 0.1), "top left");
        assert_eq!(spot_words(0.5, 0.5), "middle");
        assert_eq!(spot_words(0.5, 0.9), "bottom middle");
        assert_eq!(spot_words(0.9, 0.5), "middle right");
        let items = vec![(14, Some((0.25, 0.6)), "Make this number bigger".to_string()), (15, None, "Love the colors".to_string())];
        let t = comments_text("Rob", 12, "Job hunt", 2, "phone", &items);
        assert!(t.starts_with("Rob left 2 comments on \"Job hunt\" (artifact 12, v2):\n1. [comment 14] phone view, middle left (25% across, 60% down): Make this number bigger\n2. [comment 15] the whole board: Love the colors\n"));
        assert!(t.contains("botctl artifact reply <comment>"));
        assert!(comments_text("Rob", 3, "Logo", 1, "desktop", &items[1..]).starts_with("Rob left a comment on"));
    }

    #[test]
    fn replies_are_short_and_batches_are_checked() {
        assert!(check_reply("Done, the number is bigger now.").is_ok());
        assert!(check_reply(" ").is_err());
        assert!(check_reply(&"word ".repeat(MAX_REPLY_WORDS + 1)).is_err());
        let c = Connection::open_in_memory().unwrap();
        F.migrate(&c);
        assert!(store_batch(&c, 1, 1, "desktop", &json!([]), 1).is_err());
        assert!(store_batch(&c, 1, 1, "desktop", &json!([{ "text": "ok" }, { "x": 2.0, "y": 0.1, "text": "out" }]), 1).is_err());
        assert_eq!(comments_of(&c, 1).len(), 0, "a bad batch stores nothing");
        let items = store_batch(&c, 1, 1, "desktop", &json!([{ "x": 0.5, "y": 0.5, "text": "a" }, { "text": "b" }]), 1).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(open_count(&c, 1), 2);
        c.execute("UPDATE board_comments SET reply = 'ok' WHERE id = ?", [items[0].0]).unwrap();
        assert_eq!(open_count(&c, 1), 1);
    }

    #[test]
    fn comments_are_kept_per_board() {
        let c = Connection::open_in_memory().unwrap();
        F.migrate(&c);
        store(&c, 5, 1, "desktop", Some((0.1, 0.2)), "One", 10);
        store(&c, 5, 2, "phone", None, "Two", 20);
        store(&c, 6, 1, "desktop", None, "Other board", 30);
        let all = comments_of(&c, 5);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0]["x"], json!(0.1));
        assert_eq!(all[1]["view"], "phone");
        assert!(all[1]["x"].is_null());
    }
}
