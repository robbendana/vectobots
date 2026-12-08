//! Step B, part 1: a direct request to a Bot becomes a job.
//! Build spec: docs/ui-redesign-spec.md 0.17. Contract: docs/jobs-contract.md version 2.
//!
//! Each Bot gets one hidden project of its own: a `rooms` row with `kind = 'solo'`, the Bot as
//! lead and only member, no note limit and no budget. It is never listed and never named on
//! screen. A run started by the owner's message, or by a routine, becomes a job in it when it takes
//! its first tool step. A plain answer with no tool step is not a job.
//!
//! Tables: adds `rooms.kind`, `room_pieces.source` and `job_cards` (which card a job asked). Which run
//! works on which job is step A2's `job_runs` (`jobs::tie_run`). Cost, progress, stop reasons, events
//! and Ready to review come from step A2, as for any job.

use super::{from_bot, jobs, AppState, Feature, RunSummary};
use crate::db::{now, Bot, Message};
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::sync::Arc;

pub struct F;

/// The `rooms.kind` of a Bot's hidden project.
pub const SOLO: &str = "solo";
const TITLE_MAX: usize = 80;
const RESULT_MAX: usize = 200;
/// `botctl job give`: the text is a short note, like a sprint note.
const GIVE_WORDS: usize = 40;
const GIVE_CHARS: usize = 400;
/// Open job states: a new message from the owner continues the job instead of starting one.
const OPEN: &str = "('todo', 'working', 'needs_you', 'review')";

impl Feature for F {
    fn name(&self) -> &'static str {
        "requests"
    }

    /// Runs after the rooms module, whose tables it extends.
    fn migrate(&self, c: &Connection) {
        add_column(c, "rooms", "kind", "TEXT NOT NULL DEFAULT 'project'");
        add_column(c, "room_pieces", "source", "TEXT NOT NULL DEFAULT 'project'");
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS job_cards (
              message_id INTEGER PRIMARY KEY,
              piece_id INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS job_cards_piece ON job_cards(piece_id);",
        )
        .unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/jobs/title", post(title_api)).route("/jobs/give", post(give_api))
    }

    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        let botctl = app.cfg.bin_dir.join("botctl").display().to_string();
        let mut s = format!("## Jobs\nTool steps create a tracked job; rename unclear titles once with `{botctl} job title \"<name>\"`.\n");
        if bot.primary {
            s += &format!("- Hand one task to another Bot: `{botctl} job give --to \"<Bot>\" --title \"<t>\" --text \"<=40w\" [--file <p>]`.\n");
        }
        Some(s)
    }

    fn on_start(&self, app: &Arc<App>) {
        settle_stale(app);
    }

    /// A message from the owner continues the Bot's open job, if it has one. A message tied to a job
    /// (a hand-over) marks it working.
    fn on_run_started(&self, app: &App, bot: &Bot, msg: &Message) {
        let piece = match tied(app, msg.id) {
            Some(p) => Some(p),
            None if msg.role == "user" => open_job(app, &bot.id).inspect(|p| tie(app, msg.id, *p, &bot.id)),
            None => None,
        };
        if let Some(p) = piece {
            settle(app, p);
        }
    }

    /// The first tool step of a run from the owner or a routine makes the job.
    fn on_tool(&self, app: &App, bot_id: &str, _name: &str) {
        let Some((mid, role)) = app.current_task(bot_id) else { return };
        if (role != "user" && role != "routine") || tied(app, mid).is_some() || super::proactive::is_check_in(app, mid) {
            return;
        }
        let Some(msg) = app.db.message(mid) else { return };
        let source = if role == "routine" { "routine" } else { "you" };
        let p = make_job(app, bot_id, &title_of(&msg.text), source);
        tie(app, mid, p, bot_id);
        settle(app, p);
    }

    /// A card asked during a job's run belongs to the job, and the job needs the owner.
    fn on_card_posted(&self, app: &App, m: &Message) {
        if m.question.as_ref().is_some_and(|q| q["nudge"] == serde_json::json!(true)) {
            return; // a nudge is the owner's Today, not part of any job
        }
        let Some((mid, _)) = app.current_task(&m.bot_id) else { return };
        let Some(p) = tied(app, mid) else { return };
        app.db.with(|c| c.execute("INSERT OR IGNORE INTO job_cards (message_id, piece_id) VALUES (?, ?)", params![m.id, p]).ok());
        settle(app, p);
    }

    fn on_card_answered(&self, app: &App, m: &Message, _answer: &str) {
        if let Some(p) = app.db.with(|c| c.query_row("SELECT piece_id FROM job_cards WHERE message_id = ?", [m.id], |r| r.get::<_, i64>(0)).ok()) {
            settle(app, p);
        }
    }

    /// The run ended: done when it went well and nothing waits on the owner. A failed run is stopped
    /// by the jobs module (A2), with its reason.
    fn on_run_finished(&self, app: &App, bot_id: &str, s: &RunSummary) {
        let Some(p) = tied(app, s.message_id) else { return };
        if !is_solo_job(app, p) {
            return;
        }
        // Another run of the same job is queued or going: it decides.
        if app.current_task(bot_id).is_some_and(|(mid, _)| mid != s.message_id && tied(app, mid) == Some(p)) {
            return;
        }
        if s.error.is_some() {
            return;
        }
        if open_cards(app, p) > 0 {
            set_state(app, p, "needs_you", None);
        } else {
            let result = last_reply(app, bot_id, s.message_id);
            set_state(app, p, "done", Some(&result));
            let meta: Option<(String, String)> = app.db.with(|c| {
                c.query_row("SELECT room_id, title FROM room_pieces WHERE id = ?", [p], |r| Ok((r.get(0)?, r.get(1)?)))
                    .ok()
            });
            if let Some((room_id, title)) = meta {
                settle_superseded_for(app, &room_id, bot_id, &title, p);
            }
        }
    }
}

/// Adds a column unless it is there (migrations are additive and run on every start).
fn add_column(c: &Connection, table: &str, col: &str, def: &str) {
    let has: i64 = c.query_row(&format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name = ?"), [col], |r| r.get(0)).unwrap_or(0);
    if has == 0 {
        c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {col} {def}")).unwrap();
    }
}

fn clip(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let cut: String = s.chars().take(n.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

/// The job title the server writes: the request's first line that has words, at most 80 characters.
pub fn title_of(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    // A connected tool's raw name (mcp__calendar__respond_to_event) reads in plain words, as on every card.
    let line = line.split_whitespace().map(|w| if w.starts_with("mcp__") { crate::features::rules::plain_tool(w) } else { w.to_string() }).collect::<Vec<_>>().join(" ");
    if line.is_empty() { "Your request".into() } else { clip(&line, TITLE_MAX) }
}

/// The id of a Bot's hidden project, made the first time it is needed.
pub fn solo_room(app: &App, bot_id: &str) -> String {
    let id = format!("solo_{bot_id}");
    let t = now();
    app.db.with(|c| {
        c.execute(
            "INSERT OR IGNORE INTO rooms (id, name, goal, lead_bot, budget_usd, spent_usd, note_cap, status, stop_reason, runs, created_at, updated_at, kind)
             VALUES (?1, '', '', ?2, 0, 0, 0, 'active', '', 0, ?3, ?3, ?4)",
            params![id, bot_id, t, SOLO],
        )
        .ok();
        c.execute("INSERT OR IGNORE INTO room_members (room_id, bot_id) VALUES (?, ?)", params![id, bot_id]).ok();
    });
    id
}

/// True for a Bot's hidden project.
pub fn is_solo(c: &Connection, room_id: &str) -> bool {
    c.query_row("SELECT kind FROM rooms WHERE id = ?", [room_id], |r| r.get::<_, String>(0)).optional().ok().flatten().as_deref() == Some(SOLO)
}

fn is_solo_job(app: &App, piece: i64) -> bool {
    app.db.with(|c| {
        c.query_row("SELECT r.kind FROM room_pieces p JOIN rooms r ON r.id = p.room_id WHERE p.id = ?", [piece], |r| r.get::<_, String>(0)).ok()
    })
    .as_deref()
        == Some(SOLO)
}

/// Makes a job in the Bot's hidden project. Returns its id.
pub fn make_job(app: &App, bot_id: &str, title: &str, source: &str) -> i64 {
    let room = solo_room(app, bot_id);
    let t = now();
    let id = app.db.with(|c| {
        let n: i64 = c.query_row("SELECT coalesce(max(position), 0) + 1 FROM room_pieces WHERE room_id = ?", [&room], |r| r.get(0)).unwrap_or(1);
        c.execute(
            "INSERT INTO room_pieces (room_id, title, owner_bot, state, position, updated_at, source) VALUES (?, ?, ?, 'todo', ?, ?, ?)",
            params![room, clip(title, TITLE_MAX), bot_id, n, t, source],
        )
        .unwrap();
        c.last_insert_rowid()
    });
    changed(app, &room);
    id
}

/// Records that run `message_id` works on job `piece` (step A2's table).
pub fn tie(app: &App, message_id: i64, piece: i64, bot_id: &str) {
    app.db.with(|c| jobs::tie_run(c, message_id, piece, bot_id));
}

/// The job a run or message works on.
pub fn tied(app: &App, message_id: i64) -> Option<i64> {
    app.db.with(|c| jobs::job_of_message(c, message_id))
}

/// Where a job came from: `project`, `you` or `routine` (contract version 2).
pub fn source_of(c: &Connection, piece: i64) -> String {
    c.query_row("SELECT source FROM room_pieces WHERE id = ?", [piece], |r| r.get(0)).unwrap_or_else(|_| "project".into())
}

/// (job, card message) for every card asked in the runs of a hidden project's jobs.
pub fn cards_of_room(c: &Connection, room_id: &str) -> Vec<(i64, i64)> {
    let Ok(mut s) = c.prepare("SELECT jc.piece_id, jc.message_id FROM job_cards jc JOIN room_pieces p ON p.id = jc.piece_id WHERE p.room_id = ? ORDER BY jc.message_id") else { return vec![] };
    s.query_map([room_id], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()).unwrap_or_default()
}

/// The job a card belongs to, when it was asked in a direct request's run.
pub fn card_job(c: &Connection, message_id: i64) -> Option<i64> {
    c.query_row("SELECT piece_id FROM job_cards WHERE message_id = ?", [message_id], |r| r.get(0)).ok()
}

/// The Bot's open job from the owner, newest first.
fn open_job(app: &App, bot_id: &str) -> Option<i64> {
    let room = format!("solo_{bot_id}");
    app.db.with(|c| {
        c.query_row(
            &format!("SELECT id FROM room_pieces WHERE room_id = ? AND source = 'you' AND state IN {OPEN} ORDER BY updated_at DESC, id DESC LIMIT 1"),
            [room],
            |r| r.get(0),
        )
        .ok()
    })
}

/// Cards of the job still waiting on the owner.
fn open_cards(app: &App, piece: i64) -> usize {
    let mids: Vec<i64> = app.db.with(|c| {
        let mut s = c.prepare("SELECT message_id FROM job_cards WHERE piece_id = ?").unwrap();
        s.query_map([piece], |r| r.get(0)).unwrap().flatten().collect()
    });
    mids.into_iter()
        .filter(|mid| {
            let open = app.db.message(*mid).and_then(|m| m.question).is_some_and(|q| super::jobs::card_open_for(app, &q));
            let closed_on_today: bool = app.db.with(|c| {
                c.query_row("SELECT status FROM waiting WHERE message_id = ? ORDER BY id DESC LIMIT 1", [mid], |r| r.get::<_, String>(0)).ok()
            })
            .as_deref()
                == Some("done");
            open && !closed_on_today
        })
        .count()
}

fn has_open_approval_card(app: &App, piece: i64) -> bool {
    let mids: Vec<i64> = app.db.with(|c| {
        let mut s = c.prepare("SELECT message_id FROM job_cards WHERE piece_id = ?").unwrap();
        s.query_map([piece], |r| r.get(0)).unwrap().flatten().collect()
    });
    mids.into_iter().any(|mid| {
        let is_open_approval = app.db.message(mid).and_then(|m| m.question).is_some_and(|q| {
            q["approval"] == json!(true) && super::jobs::card_open_for(app, &q)
        });
        if !is_open_approval {
            return false;
        }
        let closed: bool = app
            .db
            .with(|c| c.query_row("SELECT status FROM waiting WHERE message_id = ? ORDER BY id DESC LIMIT 1", [mid], |r| r.get::<_, String>(0)).ok())
            .as_deref()
            == Some("done");
        !closed
    })
}

fn close_superseded_piece(app: &App, piece: i64, owner: &str, room_id: &str) {
    let mids: Vec<i64> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT message_id FROM job_cards WHERE piece_id = ?") else { return vec![] };
        s.query_map([piece], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for mid in mids {
        super::waiting::close_for_message(app, mid, "Superseded");
    }
    let at = now();
    app.db.with(|c| {
        c.execute(
            "UPDATE room_pieces SET state = 'done', ev_state = 'done', finished_at = COALESCE(finished_at, ?), stop_reason = NULL, resumes_at = NULL, updated_at = ? WHERE id = ?",
            params![at, at, piece],
        )
        .ok();
    });
    changed(app, room_id);
    app.push_bot(owner);
}

fn settle_superseded_for(app: &App, room_id: &str, owner: &str, title: &str, newer_id: i64) {
    if title.trim().is_empty() || room_id != format!("solo_{owner}") {
        return;
    }
    let older: Vec<i64> = app.db.with(|c| {
        let Ok(mut s) = c.prepare(
            "SELECT id FROM room_pieces WHERE room_id = ? AND owner_bot = ? AND title = ? AND id < ? AND state IN ('needs_you', 'stopped')",
        ) else {
            return vec![];
        };
        s.query_map(params![room_id, owner, title, newer_id], |r| r.get(0))
            .map(|m| m.flatten().collect())
            .unwrap_or_default()
    });
    for old_id in older {
        let running = app.current_task(owner).is_some_and(|(mid, _)| tied(app, mid) == Some(old_id));
        if !running && !has_open_approval_card(app, old_id) {
            close_superseded_piece(app, old_id, owner, room_id);
        }
    }
}

/// Jobs that still say "needs you" although none of their cards ask anyone any more (decided, replaced or deleted
/// board cards, answered cards), or older routine runs already superseded by a newer completed run of the same
/// routine, are finished: nobody waits on them. Runs now and then and on every start.
pub fn settle_stale(app: &App) {
    let rows: Vec<(i64, String)> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id, owner_bot FROM room_pieces WHERE room_id LIKE 'solo\\_%' ESCAPE '\\' AND state = 'needs_you'") else { return vec![] };
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for (p, owner) in rows {
        let running = app.current_task(&owner).is_some_and(|(mid, _)| tied(app, mid) == Some(p));
        if !running && open_cards(app, p) == 0 {
            set_state(app, p, "done", None);
            app.push_bot(&owner);
        }
    }
    let done_rows: Vec<(i64, String, String, String)> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id, room_id, owner_bot, title FROM room_pieces WHERE room_id LIKE 'solo\\_%' ESCAPE '\\' AND state = 'done' ORDER BY id DESC") else { return vec![] };
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for (p, room_id, owner, title) in done_rows {
        settle_superseded_for(app, &room_id, &owner, &title, p);
    }
}

/// Puts the job in the state its cards and runs say: needs you while a card is open, working while
/// a run of it goes. A finished job is left as it is.
fn settle(app: &App, piece: i64) {
    let state: Option<String> = app.db.with(|c| c.query_row("SELECT state FROM room_pieces WHERE id = ?", [piece], |r| r.get(0)).ok());
    let Some(state) = state else { return };
    let owner: String = app.db.with(|c| c.query_row("SELECT owner_bot FROM room_pieces WHERE id = ?", [piece], |r| r.get(0)).unwrap_or_default());
    let running = app.current_task(&owner).is_some_and(|(mid, _)| tied(app, mid) == Some(piece));
    let next = if open_cards(app, piece) > 0 {
        "needs_you"
    } else if running {
        "working"
    } else {
        return;
    };
    if next != state {
        set_state(app, piece, next, None);
    }
}

fn set_state(app: &App, piece: i64, state: &str, result: Option<&str>) {
    let room: Option<String> = app.db.with(|c| {
        match result {
            Some(r) => c.execute("UPDATE room_pieces SET state = ?, result = ?, updated_at = ? WHERE id = ?", params![state, clip(r, RESULT_MAX), now(), piece]),
            None => c.execute("UPDATE room_pieces SET state = ?, updated_at = ? WHERE id = ?", params![state, now(), piece]),
        }
        .ok();
        c.query_row("SELECT room_id FROM room_pieces WHERE id = ?", [piece], |r| r.get(0)).ok()
    });
    if let Some(room) = room {
        changed(app, &room);
    }
}

/// What the rooms module does on every change: times, events and the live `job` event (A2), then
/// the `room` event readers reload on.
fn changed(app: &App, room_id: &str) {
    jobs::reconcile(app, room_id);
    app.send(json!({ "type": "room", "roomId": room_id }));
}

/// The Bot's last plain reply in this run, first line, as the job's result line.
fn last_reply(app: &App, bot_id: &str, after: i64) -> String {
    let text: String = app.db.with(|c| {
        c.query_row(
            "SELECT text FROM messages WHERE bot_id = ? AND role = 'bot' AND id > ? AND error = 0 AND question IS NULL AND text != '' ORDER BY id DESC LIMIT 1",
            params![bot_id, after],
            |r| r.get(0),
        )
        .unwrap_or_default()
    });
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    clip(line, RESULT_MAX)
}

fn err(code: StatusCode, msg: impl Into<String>) -> ApiError {
    ApiError(code, msg.into())
}

fn text_of(v: &Value, key: &str) -> String {
    v[key].as_str().map(str::trim).unwrap_or("").to_string()
}

/// `botctl job title "<text>"`: renames the job of the Bot's current run.
async fn title_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = from_bot(&app, &v)?;
    let title = text_of(&v, "title");
    if title.is_empty() {
        return Err(bad("Say the title: botctl job title \"<text>\""));
    }
    if title.chars().count() > TITLE_MAX {
        return Err(bad(format!("The title is too long ({TITLE_MAX} characters at most).")));
    }
    let (mid, role) = app.current_task(&bot.id).ok_or_else(|| err(StatusCode::CONFLICT, "You are not working on a job right now."))?;
    let piece = match tied(&app, mid) {
        Some(p) => p,
        None if role == "user" || role == "routine" => {
            let p = make_job(&app, &bot.id, &title, if role == "routine" { "routine" } else { "you" });
            tie(&app, mid, p, &bot.id);
            settle(&app, p);
            p
        }
        None => return Err(err(StatusCode::CONFLICT, "This run is a sprint note. Rename sprint jobs with botctl room piece.")),
    };
    let room: String = app.db.with(|c| {
        c.execute("UPDATE room_pieces SET title = ?, updated_at = ? WHERE id = ?", params![title, now(), piece]).ok();
        c.query_row("SELECT room_id FROM room_pieces WHERE id = ?", [piece], |r| r.get(0)).unwrap_or_default()
    });
    changed(&app, &room);
    Ok(format!("The job is now called \"{title}\"."))
}

/// `botctl job give --to "<Bot>" --title "..." --text "..." [--file <path>]`: the primary Bot hands one
/// piece of the owner's work to another Bot. It becomes a job in that Bot's hidden project, and the
/// Bot is woken once, with one message. Its reply comes back to the giver.
async fn give_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    give(&app, &v).map(|(_, s)| s)
}

fn give(app: &Arc<App>, v: &Value) -> Result<(i64, String), ApiError> {
    let from = from_bot(app, v)?;
    if !from.primary {
        let who = app.db.bots().into_iter().find(|b| b.primary).map(|b| b.name).unwrap_or_else(|| "the primary Bot".into());
        return Err(err(StatusCode::FORBIDDEN, format!("Only the primary Bot hands out jobs. Ask {who}.")));
    }
    let key = text_of(v, "to");
    let bots = app.db.bots();
    let to = bots
        .iter()
        .find(|b| b.id == key)
        .or_else(|| bots.iter().find(|b| b.name.eq_ignore_ascii_case(&key)))
        .ok_or_else(|| bad(format!("No Bot named \"{key}\". Run `botctl bots` to list them.")))?;
    if to.id == from.id {
        return Err(bad("You can't give a job to yourself. Just do it."));
    }
    let title = text_of(v, "title");
    if title.is_empty() || title.chars().count() > TITLE_MAX {
        return Err(bad(format!("--title is required, {TITLE_MAX} characters at most.")));
    }
    let text = text_of(v, "text");
    let words = text.split_whitespace().count();
    if text.is_empty() {
        return Err(bad("--text is required: what to do, in at most 40 words."));
    }
    if words > GIVE_WORDS || text.chars().count() > GIVE_CHARS {
        return Err(bad(format!("The text has {words} words. Keep it to {GIVE_WORDS}; put the rest in a file and pass --file.")));
    }
    let file = text_of(v, "file");
    if file.chars().count() > 200 {
        return Err(bad("The file path is too long."));
    }
    let p = make_job(app, &to.id, &title, "you");
    let n: i64 = app.db.with(|c| c.query_row("SELECT position FROM room_pieces WHERE id = ?", [p], |r| r.get(0)).unwrap_or(0));
    let mut body = format!("Job #{n} for the owner, from {}: {title}\n\n{text}", from.name);
    if !file.is_empty() {
        body += &format!("\n\nFile: {file}");
    }
    body += "\n\nDo it, then reply with the outcome in one or two lines. Your reply goes back to them.";
    let msg = app.db.add_message_plain_from(&to.id, "peer", &format!("Job from {}: {title}", from.name), &body, None, Some("queued"), Some(&from.id));
    tie(app, msg.id, p, &to.id);
    app.push_message(&msg);
    app.enqueue(msg);
    Ok((p, format!("{} has it as job #{n}. Their reply comes back to you as a new message.", to.name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;
    use std::path::PathBuf;
    use std::time::Duration;

    struct W {
        app: Arc<App>,
        dir: PathBuf,
        anchor: Bot,
        mila: Bot,
    }
    impl Drop for W {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn world() -> W {
        let dir = std::env::temp_dir().join(format!("requests-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config {
                data_dir: dir.join("data"),
                workspace: dir.clone(),
                user_name: "Tester".into(),
                bin_dir: dir.clone(),
                api_url: "http://127.0.0.1:1".into(),
                bot_token: "t".repeat(24),
                run_timeout: Duration::from_secs(5),
                default_harness: "claude".into(),
            },
            None,
        );
        let anchor = app.db.create_bot("Anchor", "#fff", "bean", "none", None, true);
        let mila = app.db.create_bot("Mila", "#fff", "bean", "none", None, false);
        W { app, dir, anchor, mila }
    }

    /// Pretends a run of `msg` is going on (the test harness starts no process).
    fn running(w: &W, msg: &Message) {
        let _ = w.app.fake_run(&msg.bot_id, msg.id, &msg.role, false);
        crate::features::run_started(&w.app, &w.app.db.bot(&msg.bot_id).unwrap(), msg);
    }

    fn finish(w: &W, msg: &Message, error: Option<&str>) {
        w.app.end_fake_run(&msg.bot_id);
        crate::features::run_finished(&w.app, &msg.bot_id, &RunSummary { message_id: msg.id, role: msg.role.clone(), error: error.map(String::from), cost_usd: Some(0.25), ..Default::default() });
    }

    fn job(w: &W, id: i64) -> (String, String, String, String, String) {
        w.app.db.with(|c| {
            c.query_row("SELECT room_id, title, state, source, result FROM room_pieces WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).unwrap()
        })
    }

    fn jobs(w: &W) -> i64 {
        w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM room_pieces", [], |r| r.get(0)).unwrap())
    }

    fn user(w: &W, bot: &Bot, text: &str) -> Message {
        w.app.db.add_message(&bot.id, "user", text, None, false, Some("running"))
    }

    #[test]
    fn a_title_names_a_connected_tool_in_plain_words() {
        let t = title_of("Use mcp__calendar__respond_to_event now");
        assert!(!t.contains("__"), "{t}");
        assert!(t.contains("Calendar"), "{t}");
    }

    #[test]
    fn a_tool_step_makes_a_job_and_a_plain_answer_does_not() {
        let w = world();
        let plain = user(&w, &w.mila, "What time is it in Lima?");
        running(&w, &plain);
        w.app.db.add_message(&w.mila.id, "bot", "It is 9 am.", None, false, None);
        finish(&w, &plain, None);
        assert_eq!(jobs(&w), 0, "no tool step, no job");

        let ask = user(&w, &w.mila, "  \n Find three venues in Roma Norte for 40 people\nunder $500, with a projector");
        running(&w, &ask);
        crate::features::tool(&w.app, &w.mila.id, "WebSearch");
        crate::features::tool(&w.app, &w.mila.id, "Bash");
        assert_eq!(jobs(&w), 1, "one job per run, made on the first step");
        let id = tied(&w.app, ask.id).unwrap();
        let (room, title, state, source, _) = job(&w, id);
        assert_eq!((room.as_str(), title.as_str(), state.as_str(), source.as_str()), (format!("solo_{}", w.mila.id).as_str(), "Find three venues in Roma Norte for 40 people", "working", "you"));
        w.app.db.add_message(&w.mila.id, "bot", "Found three venues.\nDetails in venues.md", None, false, None);
        finish(&w, &ask, None);
        let (_, _, state, _, result) = job(&w, id);
        assert_eq!((state.as_str(), result.as_str()), ("done", "Found three venues."));
        let (runs, stepped, started): (i64, i64, Option<i64>) = w.app.db.with(|c| c.query_row("SELECT runs, stepped, started_at FROM room_pieces WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap());
        assert_eq!((runs, stepped, started.is_some()), (1, 1, true), "cost, progress and times work as for any job");
        assert_eq!(jobs::a2_fields(&w.app, id)["costUsd"], json!(0.25));
    }

    #[test]
    fn a_job_whose_board_card_is_decided_or_replaced_does_not_need_the_owner() {
        let w = world();
        let ask = user(&w, &w.mila, "About \u{201c}Rail Dash: City Sprint\u{201d}\nmake the trains faster");
        running(&w, &ask);
        crate::features::tool(&w.app, &w.mila.id, "Bash");
        let id = tied(&w.app, ask.id).unwrap();
        // Two board cards were raised in this job's run: an old one (replaced) and the newest one (approved).
        let card = |status: &str| {
            let m = w.app.db.add_message(&w.mila.id, "bot", "Review: Rail Dash", None, false, None);
            w.app.db.set_question(m.id, &json!({ "title": "Review: Rail Dash", "artifact": { "id": 1, "status": status } }));
            w.app.db.with(|c| c.execute("INSERT INTO job_cards (message_id, piece_id) VALUES (?, ?)", params![m.id, id]).unwrap());
            m.id
        };
        let (old, new) = (card("superseded"), card("approved"));
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'needs_you' WHERE id = ?", [id]).unwrap());
        let room = format!("solo_{}", w.mila.id);
        assert!(jobs::cards_by_piece(&w.app, &room).is_empty(), "old and approved board cards ask nobody");
        assert_ne!(jobs::job_status(&w.app, id).unwrap().0, "needs_you");
        // A card still waiting does ask.
        let live = card("pending");
        assert_eq!(jobs::cards_by_piece(&w.app, &room).get(&id), Some(&jobs::Card::Open));
        let _ = (old, new, live);
        // With only the dead cards left, the stale job is finished and the Bot has no job at all.
        w.app.db.with(|c| c.execute("UPDATE job_cards SET piece_id = -1 WHERE message_id = ?", [live]).unwrap());
        finish(&w, &ask, None);
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'needs_you' WHERE id = ?", [id]).unwrap());
        settle_stale(&w.app);
        assert_eq!(job(&w, id).2, "done");
    }

    #[test]
    fn a_long_first_line_is_clipped_to_80() {
        let t = title_of(&"word ".repeat(40));
        assert!(t.chars().count() <= 80 && t.ends_with('…'));
        assert_eq!(title_of("\n\n"), "Your request");
    }

    #[tokio::test]
    async fn a_follow_up_continues_the_open_job() {
        let w = world();
        let first = user(&w, &w.mila, "Draft the invite");
        running(&w, &first);
        crate::features::tool(&w.app, &w.mila.id, "Write");
        let id = tied(&w.app, first.id).unwrap();
        let card = w.app.post_card(&w.mila.id, &json!({ "title": "Send it to the list?", "options": ["Yes", "No"] }));
        assert_eq!(job(&w, id).2, "needs_you", "an open card: the job needs you");
        assert_eq!(jobs::job_status(&w.app, id).map(|s| s.0), Some("needs_you"), "A2's status sees the card too");
        finish(&w, &first, None);
        assert_eq!(job(&w, id).2, "needs_you", "the run ended but the card is still open");

        // The owner writes again: same job, no new one.
        let more = user(&w, &w.mila, "Make it shorter first");
        running(&w, &more);
        assert_eq!(tied(&w.app, more.id), Some(id));
        crate::features::tool(&w.app, &w.mila.id, "Edit");
        assert_eq!(jobs(&w), 1);
        w.app.user_message(&w.mila.id, "Yes", Some((card.id, Some(0))), true).unwrap();
        assert_eq!(job(&w, id).2, "working", "answered, and a run of it goes");
        finish(&w, &more, None);
        assert_eq!(job(&w, id).2, "done");

        // Done: the next request that takes a step is a new job.
        let next = user(&w, &w.mila, "Book the venue");
        running(&w, &next);
        crate::features::tool(&w.app, &w.mila.id, "Bash");
        assert_ne!(tied(&w.app, next.id), Some(id));
        assert_eq!(jobs(&w), 2);
    }

    #[test]
    fn the_owner_pressing_stop_stops_the_job_calmly() {
        let w = world();
        let m = user(&w, &w.mila, "Scrape the venue list");
        running(&w, &m);
        crate::features::tool(&w.app, &w.mila.id, "Bash");
        let id = tied(&w.app, m.id).unwrap();
        finish(&w, &m, Some("Stopped"));
        assert_eq!(jobs::job_status(&w.app, id).map(|s| (s.0, s.1)), Some(("stopped", Some("owner".to_string()))));
    }

    #[test]
    fn a_routine_run_makes_a_routine_job_and_a_failed_run_stops_it() {
        let w = world();
        let r = w.app.db.add_message(&w.mila.id, "routine", "Check the inbox for invoices", None, false, Some("running"));
        running(&w, &r);
        crate::features::tool(&w.app, &w.mila.id, "mcp__gmail__search");
        let id = tied(&w.app, r.id).unwrap();
        assert_eq!(job(&w, id).3, "routine");
        finish(&w, &r, Some("Hit the 30 minute limit"));
        assert_eq!(job(&w, id).2, "stopped");
        let (reason, runs, cost): (Option<String>, i64, f64) = w.app.db.with(|c| c.query_row("SELECT stop_reason, runs, cost_usd FROM room_pieces WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap());
        assert_eq!((reason.as_deref(), runs, cost), (Some("error"), 1, 0.25), "A2 stops it with the reason and counts the run");
        assert_eq!(jobs::job_status(&w.app, id).map(|s| (s.0, s.1)), Some(("stopped", Some("error".to_string()))));
        // A routine job is not continued by the owner's next message.
        let m = user(&w, &w.mila, "Thanks");
        running(&w, &m);
        assert_eq!(tied(&w.app, m.id), None);
    }

    #[test]
    fn peer_and_project_runs_make_no_job() {
        let w = world();
        let peer = w.app.db.add_message_from(&w.mila.id, "peer", "Quick question", None, false, Some("running"), Some(&w.anchor.id));
        running(&w, &peer);
        crate::features::tool(&w.app, &w.mila.id, "Read");
        let room = w.app.db.add_message(&w.mila.id, "room", "Room note", None, false, Some("running"));
        w.app.end_fake_run(&w.mila.id);
        running(&w, &room);
        crate::features::tool(&w.app, &w.mila.id, "Read");
        assert_eq!(jobs(&w), 0);
    }

    #[tokio::test]
    async fn job_give_makes_a_job_for_the_other_bot_and_wakes_it_once() {
        let w = world();
        let body = json!({ "from": w.anchor.id, "to": "mila", "title": "Compare venue prices", "text": "Compare the three venues in venues.md by price per head.", "file": "venues.md" });
        let (id, said) = give(&w.app, &body).map_err(|e| e.1).unwrap();
        assert!(said.contains("Mila has it as job #1"), "{said}");
        let (room, title, state, source, _) = job(&w, id);
        assert_eq!((room, title.as_str(), state.as_str(), source.as_str()), (format!("solo_{}", w.mila.id), "Compare venue prices", "todo", "you"));
        let woke: Vec<Message> = w.app.db.with(|c| {
            let mut s = c.prepare("SELECT id FROM messages WHERE bot_id = ? AND role = 'peer'").unwrap();
            s.query_map([&w.mila.id], |r| r.get::<_, i64>(0)).unwrap().flatten().collect::<Vec<_>>()
        })
        .into_iter()
        .filter_map(|i| w.app.db.message(i))
        .collect();
        assert_eq!(woke.len(), 1, "one message wakes it");
        assert!(woke[0].bot_text().contains("venues.md") && woke[0].from_bot.as_deref() == Some(w.anchor.id.as_str()));
        assert_eq!(tied(&w.app, woke[0].id), Some(id));
        // Its run is the job's run.
        w.app.end_fake_run(&w.mila.id);
        running(&w, &woke[0]);
        assert_eq!(job(&w, id).2, "working");

        // Only the primary Bot, never to itself, 40 words at most, a Bot that exists.
        let no = |b: Value| give(&w.app, &b).err().unwrap().1;
        assert!(no(json!({ "from": w.mila.id, "to": "Anchor", "title": "x", "text": "y" })).contains("Only the primary Bot"));
        assert!(no(json!({ "from": w.anchor.id, "to": "Anchor", "title": "x", "text": "y" })).contains("yourself"));
        assert!(no(json!({ "from": w.anchor.id, "to": "Mila", "title": "x", "text": "w ".repeat(41) })).contains("41 words"));
        assert!(no(json!({ "from": w.anchor.id, "to": "Nobody", "title": "x", "text": "y" })).contains("No Bot named"));
        assert!(no(json!({ "from": w.anchor.id, "to": "Mila", "title": "", "text": "y" })).contains("--title"));
    }

    #[test]
    fn the_hidden_project_is_made_once_and_is_solo() {
        let w = world();
        let a = solo_room(&w.app, &w.mila.id);
        let b = solo_room(&w.app, &w.mila.id);
        assert_eq!(a, b);
        assert!(w.app.db.with(|c| is_solo(c, &a)));
        let (lead, cap, budget): (String, i64, f64) = w.app.db.with(|c| c.query_row("SELECT lead_bot, note_cap, budget_usd FROM rooms WHERE id = ?", [&a], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap());
        assert_eq!((lead, cap, budget), (w.mila.id.clone(), 0, 0.0));
        let members: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM room_members WHERE room_id = ?", [&a], |r| r.get(0)).unwrap());
        assert_eq!(members, 1);
    }

    #[test]
    fn newer_done_routine_settles_superseded_needs_you_unless_approval_is_open() {
        let w = world();
        let old_run = w.app.db.add_message(&w.mila.id, "routine", "Anthropic watch", None, false, Some("running"));
        running(&w, &old_run);
        crate::features::tool(&w.app, &w.mila.id, "Bash");
        let old_id = tied(&w.app, old_run.id).unwrap();

        let review_msg = w.app.db.add_message(&w.mila.id, "bot", "Report draft", None, false, None);
        w.app.db.set_question(review_msg.id, &json!({ "title": "Report draft", "artifact": { "id": 37, "status": "pending" } }));
        w.app.db.with(|c| c.execute("INSERT INTO job_cards (message_id, piece_id) VALUES (?, ?)", params![review_msg.id, old_id]).unwrap());
        finish(&w, &old_run, None);
        assert_eq!(job(&w, old_id).2, "needs_you");

        let newer_run = w.app.db.add_message(&w.mila.id, "routine", "Anthropic watch", None, false, Some("running"));
        running(&w, &newer_run);
        crate::features::tool(&w.app, &w.mila.id, "Bash");
        let new_id = tied(&w.app, newer_run.id).unwrap();
        assert_ne!(new_id, old_id);
        finish(&w, &newer_run, None);

        assert_eq!(job(&w, new_id).2, "done");
        assert_eq!(job(&w, old_id).2, "done", "superseded routine run with only an artifact card settles to done");

        // An active approval card on an older piece still keeps it in needs_you.
        let blocked_run = w.app.db.add_message(&w.mila.id, "routine", "Deploy watch", None, false, Some("running"));
        running(&w, &blocked_run);
        crate::features::tool(&w.app, &w.mila.id, "Bash");
        let blocked_id = tied(&w.app, blocked_run.id).unwrap();
        let approval_card = w.app.post_card(&w.mila.id, &json!({ "title": "Approve push?", "approval": true, "options": ["Allow", "Deny"] }));
        w.app.db.with(|c| c.execute("INSERT OR IGNORE INTO job_cards (message_id, piece_id) VALUES (?, ?)", params![approval_card.id, blocked_id]).unwrap());
        finish(&w, &blocked_run, None);
        assert_eq!(job(&w, blocked_id).2, "needs_you");

        let newer_deploy = w.app.db.add_message(&w.mila.id, "routine", "Deploy watch", None, false, Some("running"));
        running(&w, &newer_deploy);
        crate::features::tool(&w.app, &w.mila.id, "Bash");
        finish(&w, &newer_deploy, None);
        assert_eq!(job(&w, blocked_id).2, "needs_you", "real open approval card stays needs_you");
    }

    #[test]
    fn on_start_settles_superseded_jobs_immediately() {
        let w = world();
        let piece_id = make_job(&w.app, &w.mila.id, "Anthropic watch", "routine");
        set_state(&w.app, piece_id, "needs_you", None);
        let newer_id = make_job(&w.app, &w.mila.id, "Anthropic watch", "routine");
        set_state(&w.app, newer_id, "done", None);
        assert_eq!(job(&w, piece_id).2, "needs_you");

        F.on_start(&w.app);
        assert_eq!(job(&w, piece_id).2, "done");
    }
}
