//! Rooms: a named group of Bots with one goal and one lead Bot.
//! Build spec: docs/rooms-build-spec.md, section 2. Design: docs/ui-redesign-spec.md, Part 8.
//!
//! The server enforces the guardrails. A Bot that ignores its instructions still cannot write a
//! long note, wake the whole room, or spend past the budget:
//!
//! - a note is one typed line of at most 40 words, from one Bot to one Bot (`accept`);
//! - only the reader gets a message and a run (`deliver`);
//! - a thread takes two objections, then the lead decides;
//! - a room has a budget and a note cap; at the limit it pauses and the owner is asked.
//!
//! Tables: `rooms`, `room_members`, `room_pieces`, `room_notes`, `room_decisions`, `room_cards`.

use super::{activity, from_bot, rules, spinup, usage, user_only, waiting, AppState, Caller, Feature, RunSummary};
use crate::adapters::Usage;
use crate::db::{now, Bot, BotPatch, Message};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

pub struct F;

/// Jobs, step A2 (stored statuses, checklist, cost, events, the lead chat): a child module, so it reads these tables.
#[path = "jobs.rs"]
pub mod jobs;

const NAME_MAX: usize = 60;
const GOAL_MAX: usize = 200;
const TITLE_MAX: usize = 80;
const RESULT_MAX: usize = 200;
const FILE_MAX: usize = 200;
const MEMBERS_MAX: usize = 8;
const PIECES_MAX: usize = 20;
const BUDGET_MIN: f64 = 0.01; // a typed budget; 0 or empty is No limit
const BUDGET_MAX: f64 = 100_000.0;
const DEFAULT_CAP: i64 = 150;
/// A Bot's note: at most this many words and characters.
const NOTE_WORDS: usize = 40;
const NOTE_CHARS: usize = 400;
/// The owner is not held to 40 words, but notes stay short.
const OWNER_CHARS: usize = 500;
/// A run still going at this share of the budget is stopped.
const HARD_STOP: f64 = 1.2;
/// Rooms read the plan and one note. Cards in a room show this rule.
pub(crate) const PROPOSE_RULE: &str = "Built-in: starting a sprint needs your OK";

const KICKOFF: &str = "Room opened. Write the plan: add one piece per job with one owner each (botctl room piece), then send each owner one ask. Add --piece <n> to each ask about a piece.";

/// The seven note types. There is no other way for Bots to talk in a room.
const KINDS: [&str; 7] = ["ask", "answer", "proposal", "objection", "decision", "done", "needs_you"];

fn kind_label(k: &str) -> &'static str {
    match k {
        "ask" => "Ask",
        "answer" => "Answer",
        "proposal" => "Proposal",
        "objection" => "Objection",
        "decision" => "Decision",
        "done" => "Done",
        _ => "Needs you",
    }
}

/// "needs-you" and "needs_you" are the same type. Anything else that is not one of the seven is None.
fn parse_kind(s: &str) -> Option<&'static str> {
    let k = s.trim().to_lowercase().replace('-', "_");
    KINDS.iter().find(|x| **x == k).copied()
}

impl Feature for F {
    fn name(&self) -> &'static str {
        "rooms"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS rooms (
              id TEXT PRIMARY KEY,
              name TEXT NOT NULL,
              goal TEXT NOT NULL DEFAULT '',
              lead_bot TEXT NOT NULL,
              budget_usd REAL NOT NULL DEFAULT 5,
              spent_usd REAL NOT NULL DEFAULT 0,
              note_cap INTEGER NOT NULL DEFAULT 150,
              status TEXT NOT NULL DEFAULT 'active',
              stop_reason TEXT NOT NULL DEFAULT '',
              runs INTEGER NOT NULL DEFAULT 0,
              alert_id INTEGER,
              created_at INTEGER NOT NULL DEFAULT 0,
              updated_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS room_members (
              room_id TEXT NOT NULL,
              bot_id TEXT NOT NULL,
              PRIMARY KEY (room_id, bot_id)
            );
            CREATE TABLE IF NOT EXISTS room_pieces (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              room_id TEXT NOT NULL,
              title TEXT NOT NULL,
              owner_bot TEXT NOT NULL,
              state TEXT NOT NULL DEFAULT 'todo',
              waits_on INTEGER,
              result TEXT NOT NULL DEFAULT '',
              position INTEGER NOT NULL DEFAULT 0,
              updated_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS room_pieces_room ON room_pieces(room_id, position);
            CREATE TABLE IF NOT EXISTS room_notes (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              room_id TEXT NOT NULL,
              from_bot TEXT,
              to_bot TEXT,
              kind TEXT NOT NULL,
              text TEXT NOT NULL,
              words INTEGER NOT NULL DEFAULT 0,
              piece_id INTEGER,
              reply_to INTEGER,
              root INTEGER,
              file TEXT,
              message_id INTEGER,
              delivered INTEGER NOT NULL DEFAULT 0,
              created_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS room_notes_room ON room_notes(room_id, id);
            CREATE INDEX IF NOT EXISTS room_notes_message ON room_notes(message_id);
            CREATE TABLE IF NOT EXISTS room_decisions (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              room_id TEXT NOT NULL,
              by_bot TEXT NOT NULL,
              text TEXT NOT NULL,
              how TEXT NOT NULL DEFAULT '',
              piece_id INTEGER,
              note_id INTEGER,
              created_at INTEGER NOT NULL DEFAULT 0,
              reopened_at INTEGER
            );
            CREATE TABLE IF NOT EXISTS room_cards (
              message_id INTEGER PRIMARY KEY,
              room_id TEXT NOT NULL,
              note_id INTEGER
            );",
        )
        .unwrap();
        // The first note of a sprint is the server's own words to the lead. The page shows the owner a plain line in its place.
        let _ = c.execute("ALTER TABLE room_notes ADD COLUMN opening INTEGER NOT NULL DEFAULT 0", []);
        // Huddles: the result the lead handed in when it closed the room (a Library file).
        let _ = c.execute("ALTER TABLE rooms ADD COLUMN result_file INTEGER", []);
        let _ = c.execute("ALTER TABLE rooms ADD COLUMN result_name TEXT NOT NULL DEFAULT ''", []);
        let _ = c.execute("ALTER TABLE rooms ADD COLUMN result_summary TEXT NOT NULL DEFAULT ''", []);
        // A sprint made before the column existed: its first owner note is the kickoff sentence. Marked by an exact match on the text,
        // only the room's first note, so running this at every start changes nothing more.
        let _ = c.execute(
            "UPDATE room_notes SET opening = 1 WHERE opening = 0 AND from_bot IS NULL AND kind = 'ask' AND text = ?
             AND id = (SELECT MIN(n.id) FROM room_notes n WHERE n.room_id = room_notes.room_id)",
            [KICKOFF],
        );
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            // Owner
            .route("/rooms", get(list_api).post(create_api))
            .route("/rooms/cards", get(cards_api))
            .route("/rooms/{id}", get(get_api).patch(patch_api).delete(delete_api))
            .route("/rooms/{id}/tell", post(tell_api))
            .route("/rooms/{id}/decisions/{did}/reopen", post(reopen_api))
            .route("/rooms/{id}/bots", post(sprint_bots_api))
            .route("/bots/{id}/bring-back", post(bring_back_api))
            .route("/jobs", get(jobs_api))
            .route("/jobs/{id}", get(job_api))
            // Bots (`botctl room ...`)
            .route("/rooms/note", post(note_api))
            .route("/rooms/plan", post(plan_api))
            .route("/rooms/piece", post(piece_api))
            .route("/rooms/propose", post(propose_api))
            .route("/rooms/done", post(done_api))
    }

    fn on_start(&self, app: &Arc<App>) {
        remember(app);
    }

    /// A short section, only for Bots in an active sprint (and one line for the primary Bot).
    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        let names = active_room_names(app, &bot.id);
        if names.is_empty() && !bot.primary {
            return None;
        }
        let botctl = app.cfg.bin_dir.join("botctl").display().to_string();
        let mut s = String::from("## Sprints\n");
        if !names.is_empty() {
            s += &format!(
                "You are in a sprint ({}): a few Bots with one goal and one lead. The server enforces these rules.\n\
- Text you write in a sprint run is read by nobody. Act only with `{botctl} room ...` commands.\n\
- A note goes to one Bot and has at most 40 words. Types: ask, answer, proposal, objection, decision (lead only), done, needs-you (owner only, for what cannot be undone). Put long work in a file and send the path with --file.\n\
- Silence is agreement. Never thank or confirm.\n\
- Commands: `room plan \"<sprint>\"`, `room note \"<sprint>\" --to \"<Bot>\" --type <type> --text \"...\"`, `room piece \"<sprint>\" add|set ...`, `room done` (lead).\n",
                names.join(", ")
            );
            let leads = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM rooms WHERE lead_bot = ? AND status = 'active'", [&bot.id], |r| r.get::<_, i64>(0)).unwrap_or(0));
            if leads > 0 {
                s += "- Use the Bots that already exist first (their \"Owns\" lines are in Team lanes). If the Sprint needs a Bot that does not exist, ask the owner's main Bot for one and give ONE line saying why no existing Bot fits. A Bot made for a Sprint is a Sprint Bot: the owner chooses Keep or Let go when it finishes.\n";
                s += "- You lead: close with `room done \"<sprint>\" --result <file> --summary \"...\"`. The result is ONE finished file the owner reads without help (.md document, .html page or dashboard, .pdf, spreadsheet). It goes to the owner's Library. Never tell the owner where files are on the server.\n";
            }
        }
        if bot.primary {
            s += &format!(
                "### When the owner tells you to spin up a team\n\
Propose big multi-Bot work (`{botctl} room propose --name \"<n>\" --goal \"<g>\" --members \"A,B\" --plan-file <p>`); use existing Bots first (Team lanes).\n\
When the owner's own message asks for a team, start with `--owner-said`: `room propose ... --owner-said`, `huddle new --name \"<n>\" --members \"A,B\" [--text \"<q>\"] --owner-said`, or `group new \"<n>\" --members \"A,B\" --lead \"A\" --first \"<line>\" --owner-said` (max 1+1 per turn, 3 active; optional `group burst \"<n>\" --topic \"...\" --owner-said`; never from inside a room/group). Never name a cap; Irreversible steps still need an approval card.\n",
            );
        }
        Some(s)
    }

    /// A card posted during a room run belongs to the room.
    fn on_card_posted(&self, app: &App, m: &Message) {
        if m.question.as_ref().is_some_and(|q| q["nudge"] == serde_json::json!(true)) {
            return; // a nudge is the owner's Today, not part of any job
        }
        tag_card(app, m, app.current_task(&m.bot_id));
    }

    /// The owner answered a Needs you card: the asking Bot gets the answer as a note from the owner.
    fn on_card_answered(&self, app: &App, m: &Message, answer: &str) {
        let Some(card) = app.db.with(|c| card_row(c, m.id)) else { return };
        if answer == "expired" {
            // Today parks the item: the card still waits, parked.
            changed(app, &card.room_id);
            return;
        }
        let Some(note) = card.note_id.and_then(|id| app.db.with(|c| get_note(c, id))) else { return };
        if note.kind != "needs_you" || note.message_id != Some(m.id) {
            return;
        }
        let Some(asker) = note.from_bot.clone() else { return };
        // One answer per card.
        let done: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM room_notes WHERE kind = 'answer' AND reply_to = ? AND from_bot IS NULL", [note.id], |r| r.get(0)).unwrap_or(0));
        if done > 0 {
            return;
        }
        let Some(app) = arc_of(app) else { return };
        let req = NoteReq {
            from: None,
            to: Some(asker),
            kind: "answer",
            text: clip(answer, 200),
            piece: note.piece_id.and_then(|id| app.db.with(|c| piece_by_id(c, id))).map(|p| p.position),
            re: Some(note.id),
            file: None,
            result: String::new(),
            options: vec![],
            capped: false,
        };
        // The piece is working again before the Bot reads the plan.
        if let Some(pid) = note.piece_id {
            app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'working', updated_at = ? WHERE id = ? AND state = 'needs_you'", params![now(), pid]).ok());
        }
        let _ = post_note(&app, &note.room_id, req);
        changed(&app, &note.room_id);
    }

    /// The left column's "working" line follows the room's runs.
    fn on_run_started(&self, app: &App, _bot: &Bot, msg: &Message) {
        if msg.role == "room"
            && let Some(note) = note_by_message(app, msg.id)
        {
            changed(app, &note.room_id);
        }
    }

    /// The owner closed, parked or reopened a card's item on Today: the sprint's jobs and Bots may have changed.
    fn on_waiting_changed(&self, app: &App, message_id: i64) {
        if let Some(card) = app.db.with(|c| card_row(c, message_id)) {
            changed(app, &card.room_id);
        }
    }

    /// The Bot's most urgent open job, for the Bot view.
    fn bot_job(&self, app: &App, bot_id: &str) -> Option<Value> {
        bot_job_of(app, bot_id)
    }

    /// A queued room note does not run once its room is paused or closed, or has spent its budget.
    fn veto_run(&self, app: &App, msg: &Message) -> bool {
        msg.role == "room" && veto(app, msg)
    }

    /// Money: the room's spend is the cost of the runs its notes started.
    fn on_run_finished(&self, app: &App, _bot_id: &str, s: &RunSummary) {
        let key = (app as *const App as usize, s.message_id);
        LIVE.lock().unwrap_or_else(|e| e.into_inner()).retain(|(k, _)| *k != key);
        let Some(note) = note_by_message(app, s.message_id) else { return };
        // Only pay-per-use money counts toward a sprint's limit; a plan run is not money.
        let counted = if !super::all_limits::run_is_plan(app, s.message_id) { s.cost_usd.unwrap_or(0.0).max(0.0) } else { 0.0 };
        app.db.with(|c| {
            c.execute(
                "UPDATE rooms SET spent_usd = spent_usd + ?, runs = runs + 1, updated_at = ? WHERE id = ?",
                params![counted, now(), note.room_id],
            )
            .ok()
        });
        enforce_limits(app, &note.room_id);
        changed(app, &note.room_id);
    }

    /// A run still going at 120% of the budget is stopped.
    fn on_usage(&self, app: &App, bot_id: &str, u: &Usage) {
        let Some((mid, role)) = app.current_task(bot_id) else { return };
        if role == "room" {
            watch_run(app, bot_id, mid, u.cost_usd.unwrap_or(0.0));
        }
    }

    /// Room runs are quiet: the Bot's own text is read by nobody, so it must not mark the chat unread or reach Slack.
    fn hold_replies(&self, _app: &App, msg: &Message) -> bool {
        msg.role == "room"
    }
}

/// Marks a card as the room's when it was posted during a room run (`task` is the Bot's current task).
fn tag_card(app: &App, m: &Message, task: Option<(i64, String)>) {
    let Some((mid, role)) = task else { return };
    if role != "room" {
        return;
    }
    let Some(note) = note_by_message(app, mid) else { return };
    app.db.with(|c| c.execute("INSERT OR IGNORE INTO room_cards (message_id, room_id, note_id) VALUES (?, ?, ?)", params![m.id, note.room_id, note.id]).ok());
    changed(app, &note.room_id);
}

/// Adds what a room run has cost so far. Once this room's runs together are at 120% of its budget, the
/// room is paused and this one run is stopped. Nothing else is stopped: not the owner's messages, not
/// another room's notes. Returns true when it stopped the run.
///
/// This only matters for harnesses that report cost while a run goes. Claude Code reports it at the
/// end, so there the real limit is the check before each run (`veto`).
fn watch_run(app: &App, bot_id: &str, message_id: i64, cost: f64) -> bool {
    let Some(note) = note_by_message(app, message_id) else { return false };
    // A plan run is not money: it never trips the sprint's budget.
    if super::all_limits::run_is_plan(app, message_id) {
        return false;
    }
    let key = (app as *const App as usize, message_id);
    {
        let mut m = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        let add = cost.max(0.0);
        match m.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => *v += add,
            None => m.push((key, add)),
        }
    }
    let Some(room) = app.db.with(|c| get_room(c, &note.room_id)) else { return false };
    if !hard_stop(room.spent, live_cost(app, &room.id), super::all_limits::amount_of(app, "room", &room.id).unwrap_or(0.0)) {
        return false;
    }
    pause_room(app, &room.id, "budget");
    activity::log(app, Some(bot_id), "control", &format!("Stopped a run in the sprint {}: it passed 120% of the budget", room.name), None, Some(&room.id));
    app.stop_run(bot_id, message_id, "room");
    true
}

/// What this room's runs that are going now have cost so far.
fn live_cost(app: &App, room_id: &str) -> f64 {
    let me = app as *const App as usize;
    let mine: Vec<(i64, f64)> = LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|((a, _), _)| *a == me).map(|((_, m), v)| (*m, *v)).collect();
    mine.into_iter().filter(|(m, _)| note_by_message(app, *m).is_some_and(|n| n.room_id == room_id)).map(|(_, v)| v).sum()
}

/// What a sprint may still spend, in words: a number, or "no limit" when its row is at No limit.
fn budget_left(app: &App, room: &Room) -> String {
    match super::all_limits::amount_of(app, "room", &room.id) {
        Some(a) => usage::money((a - room.spent).max(0.0)),
        None => "no limit".into(),
    }
}

/// Run-start check for a room message. A room that is not active, or has used its budget or its note
/// limit, does not run it: the message is parked and its note goes back to undelivered, so it goes out
/// when the room resumes. Runs already going are not touched.
fn veto(app: &App, msg: &Message) -> bool {
    let Some(note) = note_by_message(app, msg.id) else { return false };
    enforce_limits(app, &note.room_id);
    // The app-wide API limit also holds a sprint's notes (automatic work); they run again once it is raised or the month turns.
    if (!usage::over_limit(app) || super::all_limits::bot_is_plan(app, &msg.bot_id)) && app.db.with(|c| get_room(c, &note.room_id)).is_some_and(|r| r.status == "active") {
        return false;
    }
    app.db.set_status(msg.id, "paused");
    app.db.with(|c| c.execute("UPDATE room_notes SET delivered = 0 WHERE id = ?", [note.id]).ok());
    true
}

/// Takes the room's queued notes out of every Bot's queue and marks them undelivered. Used when the room
/// pauses or closes. Other messages in the queues (the owner's, other rooms') stay where they are.
fn pull_queued(app: &App, room_id: &str) -> usize {
    let rows: Vec<(i64, i64, String)> = app.db.with(|c| {
        let Ok(mut s) = c.prepare(
            "SELECT n.id, n.message_id, n.to_bot FROM room_notes n JOIN messages m ON m.id = n.message_id
             WHERE n.room_id = ? AND n.delivered = 1 AND n.to_bot IS NOT NULL AND m.status = 'queued'",
        ) else {
            return vec![];
        };
        s.query_map([room_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    let mut n = 0;
    for (note, message, bot) in rows {
        if app.take_queued(&bot, message) {
            app.db.set_status(message, "paused");
            app.db.with(|c| c.execute("UPDATE room_notes SET delivered = 0 WHERE id = ?", [note]).ok());
            n += 1;
        }
    }
    n
}

/// Cost so far of each room run still going, by (App, message id).
static LIVE: Mutex<Vec<((usize, i64), f64)>> = Mutex::new(Vec::new());

/// Every App, so a hook (which only has `&App`) can get the `Arc` that `enqueue` needs.
static APPS: Mutex<Vec<(usize, Weak<App>)>> = Mutex::new(Vec::new());

// ---------------------------------------------------------------------------
// Plumbing
// ---------------------------------------------------------------------------

fn remember(app: &Arc<App>) {
    let key = Arc::as_ptr(app) as usize;
    let mut v = APPS.lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|(_, w)| w.strong_count() > 0);
    if !v.iter().any(|(k, _)| *k == key) {
        v.push((key, Arc::downgrade(app)));
    }
}

fn arc_of(app: &App) -> Option<Arc<App>> {
    let key = app as *const App as usize;
    APPS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, _)| *k == key).and_then(|(_, w)| w.upgrade())
}

/// Tells the web app a room changed, and pushes the Bots that may now have another job.
fn changed(app: &App, room_id: &str) {
    jobs::reconcile(app, room_id);
    app.send(json!({ "type": "room", "roomId": room_id }));
    let ids: Vec<String> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT bot_id FROM room_members WHERE room_id = ?1 UNION SELECT owner_bot FROM room_pieces WHERE room_id = ?1") else { return vec![] };
        s.query_map([room_id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for id in ids {
        app.push_bot(&id);
    }
}

fn err(code: StatusCode, msg: impl Into<String>) -> ApiError {
    ApiError(code, msg.into())
}
fn forbidden(msg: impl Into<String>) -> ApiError {
    err(StatusCode::FORBIDDEN, msg)
}
fn conflict(msg: impl Into<String>) -> ApiError {
    err(StatusCode::CONFLICT, msg)
}

/// An error sentence for the owner's own screen: "room" is "project". Bots read the same sentences with
/// "room" (their commands and prompts say room), so this is applied only in the owner's routes. It maps whole
/// sentences (or the fixed start of one), so a sprint's own name is never touched.
fn owner_words(e: ApiError) -> ApiError {
    let m = match e.1.as_str() {
        "Room not found" => "Sprint not found",
        "A room needs a name." => "A sprint needs a name.",
        "A room needs a goal." => "A sprint needs a goal.",
        "A room needs at least one Bot." => "A sprint needs at least one Bot.",
        "A room has 8 Bots at most." => "A sprint has 8 Bots at most.",
        "The lead must be one of the room's Bots." => "The lead must be one of the sprint's Bots.",
        "Write what to tell the room." => "Write what to tell the sprint.",
        "This room has not started yet." => "This sprint has not started yet.",
        "This room is closed." => "This sprint is closed.",
        // Sentences that start with fixed words and then carry a name or a number: only the start changes.
        t => {
            for (old, new) in [("There is already a room named ", "There is already a sprint named "), ("The room has used ", "The sprint has used "), ("The room has ", "The sprint has ")] {
                if let Some(rest) = t.strip_prefix(old) {
                    return ApiError(e.0, format!("{new}{rest}"));
                }
            }
            return e;
        }
    };
    ApiError(e.0, m.into())
}

/// One line: whitespace runs become one space.
pub(super) fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Zero-width and other format characters (U+200B to U+200F, U+2060, U+FEFF, soft hyphen...) look like
/// nothing on screen. They must not glue words together, so they count as spaces.
fn is_blank(c: char) -> bool {
    c.is_whitespace() || matches!(c, '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

pub(super) fn count_words(s: &str) -> usize {
    s.split(is_blank).filter(|w| !w.is_empty()).count()
}

pub(super) fn clip(s: &str, n: usize) -> String {
    let s = one_line(s);
    if s.chars().count() <= n { s } else { format!("{}...", s.chars().take(n.saturating_sub(3)).collect::<String>().trim_end()) }
}

/// A text field of a request: one line, trimmed.
pub(super) fn text_of(v: &Value, key: &str) -> String {
    v[key].as_str().map(one_line).unwrap_or_default()
}

pub(super) fn find_bot(app: &App, key: &str) -> Option<Bot> {
    let key = key.trim();
    let bots = app.db.bots();
    bots.iter().find(|b| b.id == key).or_else(|| bots.iter().find(|b| b.name.eq_ignore_ascii_case(key))).cloned()
}

pub(super) fn bot_name(app: &App, id: &str) -> String {
    app.db.bot(id).map(|b| b.name).unwrap_or_else(|| "A Bot".into())
}

// ---------------------------------------------------------------------------
// Rows
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Room {
    id: String,
    name: String,
    goal: String,
    lead: String,
    budget: f64,
    spent: f64,
    note_cap: i64,
    status: String,
    stop_reason: String,
    runs: i64,
    alert_id: Option<i64>,
    created_at: i64,
    updated_at: i64,
}

const ROOM_COLS: &str = "id, name, goal, lead_bot, budget_usd, spent_usd, note_cap, status, stop_reason, runs, alert_id, created_at, updated_at";

fn room_row(r: &Row) -> rusqlite::Result<Room> {
    Ok(Room {
        id: r.get(0)?,
        name: r.get(1)?,
        goal: r.get(2)?,
        lead: r.get(3)?,
        budget: r.get(4)?,
        spent: r.get(5)?,
        note_cap: r.get(6)?,
        status: r.get(7)?,
        stop_reason: r.get(8)?,
        runs: r.get(9)?,
        alert_id: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

fn get_room(c: &Connection, id: &str) -> Option<Room> {
    c.query_row(&format!("SELECT {ROOM_COLS} FROM rooms WHERE id = ?"), [id], room_row).optional().ok().flatten()
}

fn member_ids(c: &Connection, room_id: &str) -> Vec<String> {
    let Ok(mut s) = c.prepare("SELECT bot_id FROM room_members WHERE room_id = ? ORDER BY rowid") else { return vec![] };
    s.query_map([room_id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
}

fn note_count(c: &Connection, room_id: &str) -> i64 {
    c.query_row("SELECT COUNT(*) FROM room_notes WHERE room_id = ?", [room_id], |r| r.get(0)).unwrap_or(0)
}

#[derive(Clone, Debug)]
struct Piece {
    id: i64,
    title: String,
    owner: String,
    state: String,
    waits_on: Option<i64>,
    result: String,
    position: i64,
    room_id: String,
    updated_at: i64,
}

const PIECE_COLS: &str = "id, title, owner_bot, state, waits_on, result, position, room_id, updated_at";

fn piece_row(r: &Row) -> rusqlite::Result<Piece> {
    Ok(Piece { id: r.get(0)?, title: r.get(1)?, owner: r.get(2)?, state: r.get(3)?, waits_on: r.get(4)?, result: r.get(5)?, position: r.get(6)?, room_id: r.get(7)?, updated_at: r.get(8)? })
}

fn pieces_of(c: &Connection, room_id: &str) -> Vec<Piece> {
    let Ok(mut s) = c.prepare(&format!("SELECT {PIECE_COLS} FROM room_pieces WHERE room_id = ? ORDER BY position, id")) else { return vec![] };
    s.query_map([room_id], piece_row).map(|m| m.flatten().collect()).unwrap_or_default()
}

fn piece_at(c: &Connection, room_id: &str, n: i64) -> Option<Piece> {
    c.query_row(&format!("SELECT {PIECE_COLS} FROM room_pieces WHERE room_id = ? AND position = ?"), params![room_id, n], piece_row).optional().ok().flatten()
}

fn piece_by_id(c: &Connection, id: i64) -> Option<Piece> {
    c.query_row(&format!("SELECT {PIECE_COLS} FROM room_pieces WHERE id = ?"), [id], piece_row).optional().ok().flatten()
}

/// "to do", "working", "waiting on #2", "needs you", "done".
fn state_label(p: &Piece, all: &[Piece]) -> String {
    match p.state.as_str() {
        "todo" => "to do".into(),
        "working" => "working".into(),
        "needs_you" => "needs you".into(),
        "done" => "done".into(),
        "review" => "ready to review".into(),
        "stopped" => "stopped by the owner".into(),
        _ => match p.waits_on.and_then(|w| all.iter().find(|x| x.id == w)) {
            Some(x) => format!("waiting on #{}", x.position),
            None => "waiting".into(),
        },
    }
}

#[derive(Clone, Debug)]
struct Note {
    id: i64,
    room_id: String,
    from_bot: Option<String>,
    to_bot: Option<String>,
    kind: String,
    text: String,
    words: i64,
    piece_id: Option<i64>,
    reply_to: Option<i64>,
    root: Option<i64>,
    file: Option<String>,
    message_id: Option<i64>,
    delivered: bool,
    created_at: i64,
    /// The note a sprint opens with (written by the server for the lead, not by a person or a Bot).
    opening: bool,
}

const NOTE_COLS: &str = "id, room_id, from_bot, to_bot, kind, text, words, piece_id, reply_to, root, file, message_id, delivered, created_at, opening";

fn note_row(r: &Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: r.get(0)?,
        room_id: r.get(1)?,
        from_bot: r.get(2)?,
        to_bot: r.get(3)?,
        kind: r.get(4)?,
        text: r.get(5)?,
        words: r.get(6)?,
        piece_id: r.get(7)?,
        reply_to: r.get(8)?,
        root: r.get(9)?,
        file: r.get(10)?,
        message_id: r.get(11)?,
        delivered: r.get::<_, i64>(12)? != 0,
        created_at: r.get(13)?,
        opening: r.get::<_, i64>(14)? != 0,
    })
}

fn get_note(c: &Connection, id: i64) -> Option<Note> {
    c.query_row(&format!("SELECT {NOTE_COLS} FROM room_notes WHERE id = ?"), [id], note_row).optional().ok().flatten()
}

/// The note whose message started a Bot task (None for any other message).
fn note_by_message(app: &App, message_id: i64) -> Option<Note> {
    app.db.with(|c| c.query_row(&format!("SELECT {NOTE_COLS} FROM room_notes WHERE message_id = ?"), [message_id], note_row).optional().ok().flatten())
}

struct CardRow {
    message_id: i64,
    room_id: String,
    note_id: Option<i64>,
}

fn card_row(c: &Connection, message_id: i64) -> Option<CardRow> {
    c.query_row("SELECT message_id, room_id, note_id FROM room_cards WHERE message_id = ?", [message_id], |r| {
        Ok(CardRow { message_id: r.get(0)?, room_id: r.get(1)?, note_id: r.get(2)? })
    })
    .optional()
    .ok()
    .flatten()
}

/// The names of the active rooms this Bot is in.
fn active_room_names(app: &App, bot_id: &str) -> Vec<String> {
    app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT r.name FROM rooms r JOIN room_members m ON m.room_id = r.id WHERE m.bot_id = ? AND r.status = 'active' AND r.kind != 'solo' ORDER BY r.created_at") else { return vec![] };
        s.query_map([bot_id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
    })
}

/// Finds a room by id or by name. For a Bot, only rooms it is in count; an open room beats a closed one.
fn find_room(app: &App, key: &str, bot_id: Option<&str>) -> Result<Room, ApiError> {
    let key = key.trim();
    if key.is_empty() {
        return Err(bad("Name the room."));
    }
    let rooms: Vec<Room> = app.db.with(|c| {
        let Ok(mut s) = c.prepare(&format!("SELECT {ROOM_COLS} FROM rooms WHERE (id = ?1 OR lower(name) = lower(?1)) AND kind != 'solo' ORDER BY (status != 'done') DESC, created_at DESC")) else { return vec![] };
        s.query_map([key], room_row).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    if rooms.is_empty() {
        return Err(not_found("Room"));
    }
    let Some(bot) = bot_id else { return Ok(rooms.into_iter().next().unwrap()) };
    rooms
        .into_iter()
        .find(|r| app.db.with(|c| member_ids(c, &r.id)).iter().any(|m| m == bot))
        .ok_or_else(|| forbidden("You are not in that room."))
}

// ---------------------------------------------------------------------------
// Limits: the budget and the note cap
// ---------------------------------------------------------------------------

/// True when a run has cost enough to be stopped: past 120% of the budget.
fn hard_stop(spent: f64, running: f64, budget: f64) -> bool {
    budget > 0.0 && spent + running >= budget * HARD_STOP
}

/// Pauses an active room that reached its budget or its note cap.
fn enforce_limits(app: &App, room_id: &str) {
    let Some((room, notes)) = app.db.with(|c| get_room(c, room_id).map(|r| (r, note_count(c, room_id)))) else { return };
    if room.status != "active" {
        return;
    }
    if super::all_limits::over(app, "room", room_id) {
        pause_room(app, room_id, "budget");
    } else if notes >= room.note_cap {
        pause_room(app, room_id, "notes");
    }
}

/// `active` becomes `paused`, once. For the budget and the note cap the owner gets one item on Today.
fn pause_room(app: &App, room_id: &str, reason: &str) -> bool {
    let n = app.db.with(|c| c.execute("UPDATE rooms SET status = 'paused', stop_reason = ?, updated_at = ? WHERE id = ? AND status = 'active'", params![reason, now(), room_id]).unwrap_or(0));
    if n == 0 {
        return false;
    }
    pull_queued(app, room_id);
    let Some(room) = app.db.with(|c| get_room(c, room_id)) else { return true };
    let (title, detail, line) = match reason {
        "budget" => (
            format!("The sprint \"{}\" reached its {} budget", room.name, usage::money(room.budget)),
            "Raise the budget on the sprint page to let it continue, or close the sprint.",
            format!("Sprint {} paused: it reached its {} budget", room.name, usage::money(room.budget)),
        ),
        "notes" => (
            format!("The sprint \"{}\" reached its limit of {} notes", room.name, room.note_cap),
            "Raise the note limit on the sprint page to let it continue, or close the sprint.",
            format!("Sprint {} paused: it reached its limit of {} notes", room.name, room.note_cap),
        ),
        _ => (String::new(), "", format!("Sprint {} paused by the owner", room.name)),
    };
    if !title.is_empty()
        && let Some(id) = waiting::add_alert(app, &title, detail)
    {
        app.db.with(|c| c.execute("UPDATE rooms SET alert_id = ? WHERE id = ?", params![id, room_id]).ok());
    }
    activity::log(app, Some(&room.lead), "control", &line, None, Some(room_id));
    changed(app, room_id);
    true
}

/// Takes the room's alert off Today (the owner resumed or closed the room).
fn close_alert(app: &App, room: &Room) {
    let Some(id) = room.alert_id else { return };
    let n = app.db.with(|c| {
        c.execute("UPDATE waiting SET status = 'done', closed_at = ?, outcome = 'room resumed' WHERE id = ? AND status IN ('open', 'parked')", params![now(), id]).unwrap_or(0)
    });
    app.db.with(|c| c.execute("UPDATE rooms SET alert_id = NULL WHERE id = ?", [&room.id]).ok());
    if n > 0 {
        app.send(json!({ "type": "waiting" }));
    }
}

fn paused_sentence(room: &Room) -> String {
    match room.stop_reason.as_str() {
        "budget" => "This room is paused: it reached its budget. The owner was asked.".into(),
        "notes" => "This room is paused: it reached its note limit. The owner was asked.".into(),
        _ => "This room is paused: the owner paused it.".into(),
    }
}

// ---------------------------------------------------------------------------
// Notes: the guardrails
// ---------------------------------------------------------------------------

/// A note to store. `from` is a Bot id; None is the owner (or the server on the owner's behalf).
struct NoteReq {
    from: Option<String>,
    /// A Bot id.
    to: Option<String>,
    kind: &'static str,
    /// One line.
    text: String,
    /// A piece number (its position in the plan).
    piece: Option<i64>,
    re: Option<i64>,
    file: Option<String>,
    /// For `done`: where the work is.
    result: String,
    /// For `needs_you`: the card's options.
    options: Vec<String>,
    /// Bots are held to 40 words. The owner and the server are not.
    capped: bool,
}

#[derive(Debug)]
struct Stored {
    id: i64,
    /// The one Bot to wake. None: nobody (the owner, a decision, a lead's own `done`).
    reader: Option<String>,
    /// A second objection landed on this thread: the lead is told to decide.
    second_round: Option<i64>,
    decision_id: Option<i64>,
    /// The room was paused: the note is kept and delivered on resume.
    held: bool,
}

/// All the rules for one note, in one database transaction. Nothing is stored unless every rule passes.
fn accept(c: &Connection, room_id: &str, req: &NoteReq) -> Result<Stored, ApiError> {
    let room = get_room(c, room_id).ok_or_else(|| not_found("Room"))?;
    let members = member_ids(c, room_id);
    // 3. The sender must be a member.
    if let Some(f) = &req.from
        && !members.contains(f)
    {
        return Err(forbidden("You are not in this room."));
    }
    // 9. Status gate.
    let held = match room.status.as_str() {
        "active" => false,
        "paused" if req.from.is_none() => true,
        "paused" => return Err(conflict(paused_sentence(&room))),
        "done" => return Err(conflict("This room is closed.")),
        _ => return Err(conflict("This room has not started yet.")),
    };
    if req.text.is_empty() {
        return Err(bad("A note needs text."));
    }
    // 1. 40 words and 400 characters (the lead answering the owner: 120 words, A2).
    if req.capped {
        let (max_words, max_chars) = jobs::note_limits(c, req.kind, req.re, req.from.as_deref(), &room.lead);
        let words = count_words(&req.text);
        if words > max_words {
            return Err(bad(format!("Too long: {words} words. A note is {max_words} words at most. Put long work in a file and send the path with --file.")));
        }
        let chars = req.text.chars().count();
        if chars > max_chars {
            return Err(bad(format!("Too long: {chars} characters. A note is {max_chars} characters at most. Put long work in a file and send the path with --file.")));
        }
    } else if req.text.chars().count() > super::files::CHAT_MAX + super::files::ATTACH_EXTRA {
        return Err(bad(format!("Too long: {} characters. Keep it to {} characters or fewer.", req.text.chars().count(), super::files::CHAT_MAX)));
    }
    let re_note = match req.re {
        Some(id) => Some(get_note(c, id).filter(|n| n.room_id == room_id).ok_or_else(|| bad(format!("Note #{id} is not in this room.")))?),
        None => None,
    };
    let piece = match req.piece {
        Some(n) => Some(piece_at(c, room_id, n).ok_or_else(|| bad(format!("There is no piece #{n} in this room.")))?),
        None => None,
    };
    let is_lead = req.from.as_deref() == Some(room.lead.as_str());
    // A reader must be another member.
    let reader_ok = |to: &str| -> Result<(), ApiError> {
        if req.from.as_deref() == Some(to) {
            return Err(bad("You can't send a note to yourself."));
        }
        if !members.iter().any(|m| m == to) {
            return Err(bad("That Bot is not in this room."));
        }
        // A deleted Bot reads nothing: say so now instead of reporting a note as sent.
        if !c.query_row("SELECT COUNT(*) FROM bots WHERE id = ?", [to], |r| r.get::<_, i64>(0)).is_ok_and(|n| n > 0) {
            return Err(bad("That Bot no longer exists. Tell the owner."));
        }
        Ok(())
    };
    let mut reader: Option<String> = None;
    let mut second_round_of: Option<i64> = None;
    match req.kind {
        "ask" | "proposal" => {
            let to = req.to.clone().ok_or_else(|| bad("Say who it is for with --to."))?;
            reader_ok(&to)?;
            // The same proposal again would open a new thread with two fresh rounds.
            if req.kind == "proposal" {
                let same = c
                    .query_row(
                        "SELECT COUNT(*) FROM room_notes p WHERE p.room_id = ?1 AND p.kind = 'proposal' AND lower(p.text) = lower(?2)
                         AND NOT EXISTS (SELECT 1 FROM room_notes d WHERE d.room_id = p.room_id AND d.kind = 'decision' AND d.root = p.root)",
                        params![room_id, req.text],
                        |r| r.get::<_, i64>(0),
                    )
                    .unwrap_or(0);
                if same > 0 {
                    return Err(bad("That proposal is already open. Wait for an answer, or decide it."));
                }
            }
            reader = Some(to);
        }
        "answer" => {
            let ask = re_note.as_ref().ok_or_else(|| bad("An answer needs --re, the number of an ask sent to you."))?;
            match &req.from {
                Some(f) => {
                    if ask.kind != "ask" || ask.to_bot.as_deref() != Some(f.as_str()) {
                        return Err(bad("An answer needs --re, the number of an ask sent to you."));
                    }
                }
                None => {
                    // The owner answering a Needs you card.
                    if ask.kind != "needs_you" {
                        return Err(bad("The owner answers a Needs you note."));
                    }
                }
            }
            // One answer per ask.
            let answered = c.query_row("SELECT COUNT(*) FROM room_notes WHERE kind = 'answer' AND reply_to = ?", [ask.id], |r| r.get::<_, i64>(0)).unwrap_or(0);
            if answered > 0 {
                return Err(bad(format!("Note #{} already has an answer.", ask.id)));
            }
            // The answer goes to whoever asked. The owner's asks are answered to the owner: nobody is woken.
            if let Some(asker) = ask.from_bot.clone() {
                reader_ok(&asker)?;
                reader = Some(asker);
            }
        }
        "objection" => {
            let target = re_note.as_ref().filter(|n| n.kind == "proposal" || n.kind == "decision").ok_or_else(|| bad("An objection needs --re, the number of a proposal or a decision."))?;
            let root = target.root.unwrap_or(target.id);
            // 5. Two rounds.
            let objections_before = c.query_row("SELECT COUNT(*) FROM room_notes WHERE root = ? AND kind = 'objection'", [root], |r| r.get::<_, i64>(0)).unwrap_or(0);
            if objections_before >= 2 {
                return Err(bad("Two rounds are used. The lead decides now."));
            }
            let to = req.to.clone().or_else(|| target.from_bot.clone()).ok_or_else(|| bad("Say who it is for with --to."))?;
            reader_ok(&to)?;
            reader = Some(to);
            if objections_before + 1 == 2 {
                second_round_of = Some(root);
            }
        }
        "decision" => {
            // 4. Only the lead decides.
            if !is_lead {
                return Err(forbidden("Only the lead can record a decision."));
            }
            if let Some(to) = &req.to {
                reader_ok(to)?;
                reader = Some(to.clone());
            }
        }
        "done" => {
            let p = piece.as_ref().ok_or_else(|| bad("A done note needs --piece, the number of the piece."))?;
            if !is_lead && req.from.as_deref() != Some(p.owner.as_str()) {
                return Err(forbidden("Only the piece's owner or the lead can say it is done."));
            }
            // Done always goes to the lead. The lead's own done wakes nobody.
            if !is_lead {
                reader_ok(&room.lead)?;
                reader = Some(room.lead.clone());
            }
        }
        _ => {
            // needs_you: for the owner. Nobody is woken. A piece, when given, must be the sender's or the lead's.
            if let Some(p) = &piece
                && !is_lead
                && req.from.as_deref() != Some(p.owner.as_str())
            {
                return Err(forbidden("Only the piece's owner or the lead can mark it as needing the owner."));
            }
        }
    }
    let root = match (&re_note, req.kind) {
        (Some(n), _) => Some(n.root.unwrap_or(n.id)),
        _ => None,
    };
    let tx = c.unchecked_transaction().map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save the note."))?;
    let at = now();
    tx.execute(
        "INSERT INTO room_notes (room_id, from_bot, to_bot, kind, text, words, piece_id, reply_to, root, file, message_id, delivered, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, 0, ?)",
        params![room_id, req.from, reader, req.kind, req.text, count_words(&req.text) as i64, piece.as_ref().map(|p| p.id), req.re, root, req.file, at],
    )
    .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save the note."))?;
    let id = tx.last_insert_rowid();
    if root.is_none() && req.kind == "proposal" {
        tx.execute("UPDATE room_notes SET root = id WHERE id = ?", [id]).ok();
    }
    let mut decision_id = None;
    match req.kind {
        "decision" => {
            let objections = root.map(|r| tx.query_row("SELECT COUNT(*) FROM room_notes WHERE root = ? AND kind = 'objection'", [r], |r| r.get::<_, i64>(0)).unwrap_or(0));
            let how = match objections {
                None => "The lead decided.",
                Some(0) => "Nobody objected.",
                Some(1) => "After one objection.",
                Some(_) => "After two rounds.",
            };
            tx.execute(
                "INSERT INTO room_decisions (room_id, by_bot, text, how, piece_id, note_id, created_at, reopened_at) VALUES (?, ?, ?, ?, ?, ?, ?, NULL)",
                params![room_id, req.from, req.text, how, piece.as_ref().map(|p| p.id), id, at],
            )
            .ok();
            decision_id = Some(tx.last_insert_rowid());
        }
        "done" => {
            if let Some(p) = &piece {
                tx.execute("UPDATE room_pieces SET state = 'done', result = ?, waits_on = NULL, updated_at = ? WHERE id = ?", params![req.result, at, p.id]).ok();
                // Pieces that waited on this one can start.
                tx.execute("UPDATE room_pieces SET state = 'todo', waits_on = NULL, updated_at = ? WHERE room_id = ? AND waits_on = ? AND state = 'waiting'", params![at, room_id, p.id]).ok();
            }
        }
        "needs_you" => {
            if let Some(p) = &piece {
                tx.execute("UPDATE room_pieces SET state = 'needs_you', updated_at = ? WHERE id = ?", params![at, p.id]).ok();
            }
        }
        _ => {}
    }
    tx.execute("UPDATE rooms SET updated_at = ? WHERE id = ?", params![at, room_id]).ok();
    tx.commit().map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save the note."))?;
    Ok(Stored { id, reader, second_round: second_round_of, decision_id, held })
}

struct Posted {
    id: i64,
    reader: Option<String>,
    /// The reader got a message and a run.
    sent: bool,
    kind: &'static str,
}

/// Accepts a note, wakes its reader (and only its reader), asks the owner for a Needs you, and keeps the limits.
fn post_note(app: &Arc<App>, room_id: &str, req: NoteReq) -> Result<Posted, ApiError> {
    remember(app);
    enforce_limits(app, room_id);
    let stored = app.db.with(|c| accept(c, room_id, &req))?;
    // A Bot's note about a job is a sign of life on it (spec 0.16.2).
    if let (Some(from), Some(n)) = (req.from.as_deref(), req.piece)
        && let Some(p) = app.db.with(|c| piece_at(c, room_id, n))
        && p.owner == from
    {
        jobs::progress(app, p.id);
    }
    let mut sent = false;
    if stored.reader.is_some() && !stored.held {
        sent = deliver(app, stored.id);
    }
    if let Some(root) = stored.second_round
        && let Some(lead) = app.db.with(|c| get_room(c, room_id)).map(|r| r.lead)
    {
        let ask = NoteReq {
            from: None,
            to: Some(lead),
            kind: "ask",
            text: format!("Two rounds are done on note #{root}. Decide and record it with a decision note."),
            piece: None,
            re: None,
            file: None,
            result: String::new(),
            options: vec![],
            capped: false,
        };
        let _ = post_note(app, room_id, ask);
    }
    if req.kind == "needs_you"
        && let (Some(bot_id), Some(room)) = (req.from.as_deref(), app.db.with(|c| get_room(c, room_id)))
    {
        let options = if req.options.is_empty() { vec!["OK".to_string(), "No".to_string()] } else { req.options.clone() };
        let q = json!({ "title": req.text, "options": options, "room": { "id": room.id, "name": room.name }, "roomNote": stored.id });
        let m = app.post_card(bot_id, &q);
        app.db.with(|c| {
            c.execute("UPDATE room_notes SET message_id = ? WHERE id = ?", params![m.id, stored.id]).ok();
            c.execute("INSERT OR REPLACE INTO room_cards (message_id, room_id, note_id) VALUES (?, ?, ?)", params![m.id, room_id, stored.id]).ok();
        });
    }
    if stored.decision_id.is_some()
        && let Some(room) = app.db.with(|c| get_room(c, room_id))
    {
        activity::log(app, req.from.as_deref(), "control", &format!("Decided in {}: {}", room.name, clip(&req.text, 200)), None, Some(room_id));
    }
    enforce_limits(app, room_id);
    changed(app, room_id);
    Ok(Posted { id: stored.id, reader: stored.reader, sent, kind: req.kind })
}

/// The message the reader gets. Short on purpose: the plan and this one note, never the history.
fn message_text(app: &App, room: &Room, note: &Note) -> String {
    let lead = bot_name(app, &room.lead);
    let from = note.from_bot.as_deref().map(|b| bot_name(app, b)).unwrap_or_else(|| "the owner".into());
    let pieces = app.db.with(|c| pieces_of(c, &room.id));
    let piece = note
        .piece_id
        .and_then(|id| pieces.iter().find(|p| p.id == id))
        .map(|p| format!(", piece #{} \"{}\"", p.position, p.title))
        .unwrap_or_default();
    let mut s = format!(
        "(Room \"{}\". Goal: {}. Lead: {}. Text you write here is read by nobody.\nAnswer only with botctl room commands.)\n",
        room.name, room.goal, lead
    );
    s += &format!("Note #{} from {} to you [{}]{}: {}\n", note.id, from, kind_label(&note.kind), piece, note.text);
    if let Some(f) = note.file.as_deref().filter(|f| !f.is_empty()) {
        s += &format!("File: {f}\n");
    }
    if note.from_bot.is_none() && app.db.with(|c| jobs::is_typed(c, note.id)) {
        s += &jobs::answer_hint(room, note);
    }
    if let Some(p) = note.piece_id.and_then(|id| pieces.iter().find(|p| p.id == id)).filter(|p| note.to_bot.as_deref() == Some(p.owner.as_str())) {
        s += &jobs::piece_hint(room, p.position);
    }
    s += &plan_line(app, &pieces);
    s += &format!("\nBudget left: {}.", budget_left(app, room));
    s
}

fn plan_line(app: &App, pieces: &[Piece]) -> String {
    if pieces.is_empty() {
        return "Plan: none yet.".into();
    }
    let items: Vec<String> = pieces.iter().map(|p| format!("#{} {} ({}, {})", p.position, p.title, bot_name(app, &p.owner), state_label(p, pieces))).collect();
    format!("Plan: {}", items.join(" · "))
}

/// Gives a stored note to its reader as one queued message. Only an active room delivers. Safe to call twice.
fn deliver(app: &Arc<App>, note_id: i64) -> bool {
    remember(app);
    let Some((room, note)) = app.db.with(|c| get_note(c, note_id).and_then(|n| get_room(c, &n.room_id).map(|r| (r, n)))) else { return false };
    if room.status != "active" {
        return false;
    }
    let Some(to) = note.to_bot.clone() else { return false };
    let Some(reader) = app.db.bot(&to) else { return false };
    let claimed = app.db.with(|c| c.execute("UPDATE room_notes SET delivered = 1 WHERE id = ? AND delivered = 0", [note_id]).unwrap_or(0));
    if claimed == 0 {
        return false;
    }
    let text = message_text(app, &room, &note);
    // A note that was pulled back when the room paused keeps its message: the same one is queued again.
    let parked = note.message_id.and_then(|id| app.db.message(id)).filter(|m| m.role == "room" && m.bot_id == reader.id && m.status.as_deref() == Some("paused"));
    let m = match parked {
        Some(m) => {
            app.db.set_message_text(m.id, &text);
            app.db.set_status(m.id, "queued");
            app.db.message(m.id).unwrap_or(m)
        }
        None => {
            let m = app.db.add_message_from(&reader.id, "room", &text, None, false, Some("queued"), note.from_bot.as_deref());
            app.db.with(|c| c.execute("UPDATE room_notes SET message_id = ? WHERE id = ?", params![m.id, note_id]).ok());
            app.push_message(&m);
            m
        }
    };
    app.enqueue(m);
    true
}

/// Notes kept while the room was paused go out now, in order.
/// The app-wide limit was raised or removed: every active sprint sends the notes it held.
pub(crate) fn release_held(app: &Arc<App>) {
    let ids: Vec<String> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id FROM rooms WHERE status = 'active'") else { return vec![] };
        s.query_map([], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for id in ids {
        deliver_held(app, &id);
    }
}

fn deliver_held(app: &Arc<App>, room_id: &str) {
    let ids: Vec<i64> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id FROM room_notes WHERE room_id = ? AND delivered = 0 AND to_bot IS NOT NULL ORDER BY id") else { return vec![] };
        s.query_map([room_id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for id in ids {
        deliver(app, id);
    }
}

/// A note from the owner side (the server or the owner), to one Bot. Not held to 40 words.
fn owner_note(app: &Arc<App>, room_id: &str, to: &str, kind: &'static str, text: &str) -> Result<Posted, ApiError> {
    post_note(
        app,
        room_id,
        NoteReq { from: None, to: Some(to.to_string()), kind, text: clip(text, super::files::CHAT_MAX + super::files::ATTACH_EXTRA), piece: None, re: None, file: None, result: String::new(), options: vec![], capped: false },
    )
}

// ---------------------------------------------------------------------------
// Creating and changing rooms
// ---------------------------------------------------------------------------

struct Fields {
    name: String,
    goal: String,
    /// Bot ids.
    members: Vec<String>,
    lead: String,
    budget: f64,
}

/// A list of Bots: an array of ids or names, or one comma list.
pub(super) fn members_from(app: &App, v: &Value) -> Result<Vec<String>, ApiError> {
    let keys: Vec<String> = match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_str()).map(|s| s.trim().to_string()).collect(),
        Value::String(s) => s.split(',').map(|k| k.trim().to_string()).collect(),
        _ => return Err(bad("Members must be a list of Bots.")),
    };
    let mut out: Vec<String> = Vec::new();
    for k in keys.iter().filter(|k| !k.is_empty()) {
        let b = find_bot(app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?;
        if !out.contains(&b.id) {
            out.push(b.id);
        }
    }
    Ok(out)
}

/// The limits on a room's name, goal, members, lead and budget. `except` is the room being edited.
fn validate(app: &App, f: &Fields, except: Option<&str>) -> Result<(), ApiError> {
    if f.name.is_empty() {
        return Err(bad("A room needs a name."));
    }
    if f.name.chars().count() > NAME_MAX {
        return Err(bad("The name is too long. Keep it to 60 characters or fewer."));
    }
    if f.goal.is_empty() {
        return Err(bad("A room needs a goal."));
    }
    if f.goal.chars().count() > GOAL_MAX {
        return Err(bad("The goal is too long. Keep it to 200 characters or fewer."));
    }
    if f.members.is_empty() {
        return Err(bad("A room needs at least one Bot."));
    }
    if f.members.len() > MEMBERS_MAX {
        return Err(bad("A room has 8 Bots at most."));
    }
    if !f.members.contains(&f.lead) {
        return Err(bad("The lead must be one of the room's Bots."));
    }
    if !f.budget.is_finite() || (f.budget != 0.0 && !(BUDGET_MIN..=BUDGET_MAX).contains(&f.budget)) {
        return Err(bad("The budget must be a number from $0.01 to $100000, or empty for No limit."));
    }
    let same: i64 = app.db.with(|c| {
        c.query_row("SELECT COUNT(*) FROM rooms WHERE lower(name) = lower(?) AND status != 'done' AND id != ? AND kind != 'solo'", params![f.name, except.unwrap_or("")], |r| r.get(0)).unwrap_or(0)
    });
    if same > 0 {
        return Err(bad(format!("There is already a room named {}.", f.name)));
    }
    Ok(())
}

/// "Build my team" (spec 0.22): the sprint part of a team card, checked before anything is made.
pub(super) fn team_project_check(app: &App, name: &str, goal: &str) -> Result<(), ApiError> {
    let f = Fields { name: name.trim().into(), goal: goal.trim().into(), members: vec![String::new()], lead: String::new(), budget: 0.0 };
    validate(app, &f, None).map_err(owner_words)
}

/// Opens the team's project with the default budget. Returns its id.
pub(super) fn team_project_open(app: &Arc<App>, name: &str, goal: &str, members: Vec<String>, lead: String) -> String {
    let f = Fields { name: name.trim().into(), goal: goal.trim().into(), members, lead, budget: 0.0 };
    create_room(app, f, &[]).id
}

/// "Make it a Sprint" (a Huddle's answer becomes a project): checks the limits, then opens it. Returns its id.
pub(super) fn sprint_open(app: &Arc<App>, name: &str, goal: &str, members: Vec<String>, lead: String, budget: f64) -> Result<String, ApiError> {
    let f = Fields { name: one_line(name), goal: one_line(goal), members, lead, budget };
    validate(app, &f, None)?;
    Ok(create_room(app, f, &[]).id)
}

/// Opens an active room and sends its lead the kickoff note. `pieces` are (title, owner Bot id).
fn create_room(app: &Arc<App>, f: Fields, pieces: &[(String, String)]) -> Room {
    remember(app);
    let id = crate::short_id();
    let at = now();
    app.db.with(|c| {
        c.execute(
            "INSERT INTO rooms (id, name, goal, lead_bot, budget_usd, spent_usd, note_cap, status, stop_reason, runs, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, 0, ?, 'active', '', 0, ?, ?)",
            params![id, f.name, f.goal, f.lead, f.budget, DEFAULT_CAP, at, at],
        )
        .unwrap();
        for m in &f.members {
            c.execute("INSERT OR IGNORE INTO room_members (room_id, bot_id) VALUES (?, ?)", params![id, m]).unwrap();
        }
        for (i, (title, owner)) in pieces.iter().enumerate() {
            c.execute(
                "INSERT INTO room_pieces (room_id, title, owner_bot, state, result, position, updated_at) VALUES (?, ?, ?, 'todo', '', ?, ?)",
                params![id, title, owner, i as i64 + 1, at],
            )
            .unwrap();
        }
    });
    activity::log(app, Some(&f.lead), "control", &format!("Sprint started: {}", f.name), None, Some(&id));
    if let Ok(first) = owner_note(app, &id, &f.lead, "ask", KICKOFF) {
        app.db.with(|c| c.execute("UPDATE room_notes SET opening = 1 WHERE id = ?", [first.id]).ok());
    }
    changed(app, &id);
    app.db.with(|c| get_room(c, &id)).unwrap()
}

/// POST /api/rooms: the owner only. Opening a Sprint is Pro (402 on Free); existing Sprints stay readable.
async fn create_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    super::membership::require(&app, "sprints")?;
    let members = members_from(&app, &v["members"])?;
    let lead = match v["lead"].as_str().filter(|s| !s.trim().is_empty()) {
        Some(k) => find_bot(&app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?.id,
        None => app.db.bots().into_iter().map(|b| b.id).find(|id| members.contains(id)).unwrap_or_default(),
    };
    let budget = match v.get("budgetUsd") {
        None | Some(Value::Null) => 0.0,
        Some(x) => x.as_f64().ok_or_else(|| bad("The budget must be a number."))?,
    };
    let f = Fields { name: text_of(&v, "name"), goal: text_of(&v, "goal"), members, lead, budget };
    validate(&app, &f, None).map_err(owner_words)?;
    let room = create_room(&app, f, &[]);
    Ok(Json(room_detail(&app, &room)))
}

async fn patch_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    patch_room(&app, &id, &v).map_err(owner_words)
}

/// Delete a closed sprint for good (the app asks first). A sprint that is still open is closed first.
/// What it made (files and boards in the Library) stays, no longer tied to the sprint. Bot memory
/// and Costs are not touched.
async fn delete_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    remember(&app);
    let room = app.db.with(|c| get_room(c, &id)).ok_or_else(|| owner_words(not_found("Sprint")))?;
    if room.status != "done" {
        return Err(owner_words(conflict("Close this sprint first. Then you can delete it.")));
    }
    let pieces: Vec<i64> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id FROM room_pieces WHERE room_id = ?") else { return vec![] };
        s.query_map([&id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    app.db.with(|c| {
        for p in &pieces {
            for t in ["job_checks", "job_runs", "job_cards"] {
                c.execute(&format!("DELETE FROM {t} WHERE piece_id = ?"), [p]).ok();
            }
        }
        for t in ["room_notes", "room_pieces", "room_decisions", "room_cards", "room_events", "room_ev", "room_seen", "room_members"] {
            c.execute(&format!("DELETE FROM {t} WHERE room_id = ?"), [&id]).ok();
        }
        c.execute("DELETE FROM rooms WHERE id = ?", [&id]).ok();
        c.execute("UPDATE huddle_asks SET sprint_id = NULL WHERE sprint_id = ?", [&id]).ok();
        c.execute("UPDATE bots SET sprint_id = NULL WHERE sprint_id = ?", [&id]).ok();
        // What the sprint made stays in the Library and Boards.
        c.execute("UPDATE artifacts SET project_id = NULL, job_id = NULL WHERE project_id = ?", [&id]).ok();
    });
    app.send(json!({ "type": "room", "roomId": id, "deleted": true }));
    Ok(Json(json!({ "ok": true })))
}

/// The owner changes a room: name, goal, budget, lead, members, or its status (resume, pause, close).
fn patch_room(app: &Arc<App>, id: &str, v: &Value) -> Result<Json<Value>, ApiError> {
    remember(app);
    let room = app.db.with(|c| get_room(c, id)).ok_or_else(|| not_found("Room"))?;
    if room.status == "done" {
        return Err(conflict("This room is closed."));
    }
    let old_members = app.db.with(|c| member_ids(c, id));
    let text = |key: &str, old: &str| -> Result<String, ApiError> {
        match v.get(key) {
            None => Ok(old.to_string()),
            Some(x) => x.as_str().map(one_line).ok_or_else(|| bad(format!("The {key} must be text."))),
        }
    };
    let name = text("name", &room.name)?;
    let goal = text("goal", &room.goal)?;
    let budget = match v.get("budgetUsd") {
        None => room.budget,
        Some(x) => x.as_f64().ok_or_else(|| bad("The budget must be a number."))?,
    };
    let note_cap = match v.get("noteCap") {
        None => room.note_cap,
        Some(x) => x.as_i64().filter(|n| (1..=10_000).contains(n)).ok_or_else(|| bad("The note limit must be a whole number from 1 to 10000."))?,
    };
    let members = match v.get("members") {
        None => old_members.clone(),
        Some(x) => members_from(app, x)?,
    };
    let lead = match v["lead"].as_str() {
        None => room.lead.clone(),
        Some(k) => find_bot(app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?.id,
    };
    let status = v["status"].as_str();
    if !matches!(status, None | Some("active") | Some("paused") | Some("done")) {
        return Err(bad("The status must be active, paused or done."));
    }
    let f = Fields { name: name.clone(), goal: goal.clone(), members: members.clone(), lead: lead.clone(), budget };
    validate(app, &f, Some(id))?;
    // Resuming needs room to run: a higher budget when the stop was the budget, a higher note limit when it was the cap.
    if status == Some("active") && room.status == "paused" {
        if super::all_limits::rule(app, "room", id).is_some() && room.spent >= budget {
            return Err(bad(format!("The room has used {} of its {} budget. Raise the budget to resume it.", usage::money(room.spent), usage::money(budget))));
        }
        let notes = app.db.with(|c| note_count(c, id));
        if notes >= note_cap {
            return Err(bad(format!("The room has {notes} notes, the most it allows. Raise the note limit to resume it.")));
        }
    }
    let at = now();
    app.db.with(|c| {
        c.execute("UPDATE rooms SET name = ?, goal = ?, lead_bot = ?, budget_usd = ?, note_cap = ?, updated_at = ? WHERE id = ?", params![name, goal, lead, budget, note_cap, at, id]).ok();
        if members != old_members {
            c.execute("DELETE FROM room_members WHERE room_id = ?", [id]).ok();
            for m in &members {
                c.execute("INSERT OR IGNORE INTO room_members (room_id, bot_id) VALUES (?, ?)", params![id, m]).ok();
            }
            // A Bot that leaves hands its pieces to the lead.
            for gone in old_members.iter().filter(|m| !members.contains(m)) {
                c.execute("UPDATE room_pieces SET owner_bot = ?, updated_at = ? WHERE room_id = ? AND owner_bot = ?", params![lead, at, id, gone]).ok();
            }
        }
    });
    // One number, two places to type it: the budget typed here is the sprint's Limits row (empty or 0 is No limit).
    if budget != room.budget {
        super::all_limits::put_row(app, "room", id, Some(budget).filter(|b| *b > 0.0));
    }
    if goal != room.goal {
        let _ = owner_note(app, id, &lead, "ask", &format!("The owner changed the goal. New goal: {goal}"));
        activity::log(app, Some(&lead), "control", &format!("Goal changed in {name}: {}", clip(&goal, 200)), None, Some(id));
    }
    match status {
        Some("paused") if room.status == "active" => {
            pause_room(app, id, "owner");
        }
        Some("active") if room.status == "paused" => {
            let n = app.db.with(|c| c.execute("UPDATE rooms SET status = 'active', stop_reason = '', updated_at = ? WHERE id = ? AND status = 'paused'", params![now(), id]).unwrap_or(0));
            if n > 0 {
                close_alert(app, &room);
                activity::log(app, Some(&lead), "control", &format!("Sprint resumed: {name}"), None, Some(id));
                deliver_held(app, id);
            }
        }
        Some("done") => {
            app.db.with(|c| c.execute("UPDATE rooms SET status = 'done', stop_reason = '', updated_at = ? WHERE id = ?", params![now(), id]).ok());
            pull_queued(app, id);
            close_alert(app, &room);
            activity::log(app, Some(&lead), "control", &format!("Sprint closed: {name}"), None, Some(id));
        }
        _ => {}
    }
    enforce_limits(app, id); // a budget lowered below what was spent pauses the room now
    changed(app, id);
    // A Bot that left the room has no job there any more.
    for gone in old_members.iter().filter(|m| !members.contains(m)) {
        app.push_bot(gone);
    }
    let room = app.db.with(|c| get_room(c, id)).ok_or_else(|| not_found("Room"))?;
    Ok(Json(room_detail(app, &room)))
}

/// The lead Bot of a Sprint (the owner of its attached files).
pub fn lead_of(app: &App, id: &str) -> Option<String> {
    app.db.with(|c| get_room(c, id)).map(|r| r.lead)
}

async fn tell_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    remember(&app);
    let room = app.db.with(|c| get_room(c, &id)).ok_or_else(|| not_found("Sprint"))?;
    let text = text_of(&v, "text");
    let attached = super::files::attached_text(&app, "sprint", &id, &v)?;
    if text.is_empty() && attached.is_empty() {
        return Err(owner_words(bad("Write what to tell the room.")));
    }
    if text.chars().count() > super::files::CHAT_MAX {
        return Err(bad(format!("Too long: {} characters. Keep it to {} characters or fewer.", text.chars().count(), super::files::CHAT_MAX)));
    }
    let text = super::files::with_attached(&text, &attached);
    let p = owner_note(&app, &id, &room.lead, "ask", &text).map_err(owner_words)?;
    jobs::mark_typed(&app, p.id);
    changed(&app, &id);
    let held = app.db.with(|c| get_room(c, &id)).is_some_and(|r| r.status == "paused") || usage::over_limit(&app);
    Ok(Json(json!({ "ok": true, "noteId": p.id, "held": held && !p.sent })))
}

async fn reopen_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, did)): Path<(String, i64)>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    remember(&app);
    let room = app.db.with(|c| get_room(c, &id)).ok_or_else(|| not_found("Sprint"))?;
    let text: Option<String> = app.db.with(|c| c.query_row("SELECT text FROM room_decisions WHERE id = ? AND room_id = ?", params![did, id], |r| r.get(0)).optional().ok().flatten());
    let text = text.ok_or_else(|| not_found("Decision"))?;
    let reason = text_of(&v, "reason");
    let note = format!("Reopened by the owner: {}. {}", clip(&text, 300), clip(&reason, 150)).trim().to_string();
    owner_note(&app, &id, &room.lead, "ask", &note)?;
    app.db.with(|c| c.execute("UPDATE room_decisions SET reopened_at = ? WHERE id = ?", params![now(), did]).ok());
    activity::log(&app, Some(&room.lead), "control", &format!("Decision reopened in {}: {}", room.name, clip(&text, 200)), None, Some(&id));
    changed(&app, &id);
    Ok(Json(json!({ "ok": true })))
}

// ---------------------------------------------------------------------------
// What the web app sees
// ---------------------------------------------------------------------------

/// The room's cards that still wait for an answer: (card row, its message).
fn open_cards(app: &App, room_id: Option<&str>) -> Vec<(CardRow, Message)> {
    let rows: Vec<CardRow> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT message_id, room_id, note_id FROM room_cards WHERE (?1 IS NULL OR room_id = ?1) ORDER BY message_id") else { return vec![] };
        s.query_map([room_id], |r| Ok(CardRow { message_id: r.get(0)?, room_id: r.get(1)?, note_id: r.get(2)? })).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    rows.into_iter()
        .filter_map(|r| {
            let m = app.db.message(r.message_id)?;
            let open = m.question.as_ref().is_some_and(|q| !q["picked"].is_number() && q["artifact"]["status"].as_str().is_none_or(|s| s == "pending"));
            // Closed on Today without an answer: the card is gone from the room too.
            (open && card_item_status(app, m.id).as_deref() != Some("done")).then_some((r, m))
        })
        .collect()
}

/// The card's item on Today: open, parked or done. None when it has none.
fn card_item_status(app: &App, message_id: i64) -> Option<String> {
    app.db.with(|c| c.query_row("SELECT status FROM waiting WHERE message_id = ? ORDER BY id DESC LIMIT 1", [message_id], |r| r.get(0)).ok())
}

/// Adds `"parked": true` (only then) to a card or piece that is parked on Today.
fn with_parked(mut v: Value, parked: bool) -> Value {
    if parked {
        v["parked"] = json!(true);
    }
    v
}

/// Parked on Today: it waits, and is not asking right now.
fn is_parked(app: &App, message_id: i64) -> bool {
    card_item_status(app, message_id).as_deref() == Some("parked")
}

/// Pieces a card frees: the card's piece when it needs the owner, and the pieces waiting on it.
fn frees(app: &App, room_id: &str, note_id: Option<i64>) -> i64 {
    let Some(pid) = note_id.and_then(|n| app.db.with(|c| get_note(c, n))).and_then(|n| n.piece_id) else { return 0 };
    app.db.with(|c| {
        let own = piece_by_id(c, pid).is_some_and(|p| p.state == "needs_you") as i64;
        let waiting: i64 = c.query_row("SELECT COUNT(*) FROM room_pieces WHERE room_id = ? AND waits_on = ? AND state = 'waiting'", params![room_id, pid], |r| r.get(0)).unwrap_or(0);
        own + waiting
    })
}

fn working_count(app: &App, room: &Room, members: &[String]) -> usize {
    members
        .iter()
        .filter(|b| {
            app.current_task(b).is_some_and(|(mid, role)| role == "room" && note_by_message(app, mid).is_some_and(|n| n.room_id == room.id))
        })
        .count()
}

fn summary_json(app: &App, r: &Room) -> Value {
    let members: Vec<String> = app.db.with(|c| member_ids(c, &r.id)).into_iter().filter(|b| app.db.bot(b).is_some()).collect();
    let open = open_cards(app, Some(&r.id));
    let pieces = app.db.with(|c| pieces_of(c, &r.id));
    let counts = job_counts(&job_states(app, r, &pieces, &open));
    json!({
        "id": r.id, "name": r.name, "goal": r.goal, "status": r.status, "stopReason": r.stop_reason,
        "lead": r.lead, "leadName": bot_name(app, &r.lead), "members": members,
        "needs": open.iter().filter(|(_, m)| !is_parked(app, m.id)).count(), "working": working_count(app, r, &members),
        "spent": r.spent, "budget": r.budget, "noteCap": r.note_cap, "createdAt": r.created_at, "updatedAt": r.updated_at,
        "unread": app.db.with(|c| jobs::unread(c, &r.id)),
        "jobs": counts,
        "result": app.db.with(|c| result_json(c, &r.id)),
    })
}

// ---------------------------------------------------------------------------
// Jobs: what the owner sees of a piece. docs/jobs-contract.md. Nothing is stored: the status is read
// from the piece, its card on Today and the sprint.
// ---------------------------------------------------------------------------

/// A job's status, worked out from the stored piece (the contract's A1 table).
struct JobState {
    /// The old `state` of the piece as the sprint page shows it (a closed card means "working").
    state: String,
    /// queued, working, needs_you, done or stopped.
    status: &'static str,
    parked: bool,
    /// Why it is stopped: the sprint's stop reason, or "owner" when that is empty.
    stop_reason: Option<String>,
}

/// One place decides a status: `jobs::status_of`, from the stored state (A2 stores review and stopped),
/// the job's card on Today (`jobs::cards_by_piece`) and the sprint.
fn job_states(app: &App, room: &Room, pieces: &[Piece], _open: &[(CardRow, Message)]) -> Vec<(Piece, JobState)> {
    let cards = if pieces.iter().any(|p| p.state == "needs_you") { jobs::cards_by_piece(app, &room.id) } else { Default::default() };
    let reasons: Vec<Option<String>> = app.db.with(|c| pieces.iter().map(|p| jobs::stored(c, p.id).and_then(|j| j.stop_reason)).collect());
    pieces
        .iter()
        .zip(reasons)
        .map(|(p, reason)| {
            let card = cards.get(&p.id).copied().unwrap_or(jobs::Card::None);
            let (status, stop_reason, parked) = jobs::status_of(&p.state, reason.as_deref(), card, &room.status, &room.stop_reason);
            // The old `state` as the sprint page shows it: a needs-you piece whose card was closed is working.
            let state = if p.state == "needs_you" && card == jobs::Card::None { "working" } else { p.state.as_str() };
            (p.clone(), JobState { state: state.to_string(), status, parked, stop_reason })
        })
        .collect()
}

fn counts_from(total: usize, parked: usize, n: impl Fn(&str) -> usize) -> Value {
    json!({ "queued": n("queued"), "working": n("working"), "needsYou": n("needs_you"), "parked": parked, "review": n("review"), "stopped": n("stopped"), "done": n("done"), "total": total })
}

/// Counts for one sprint. A parked job is counted in `parked` and not in `needsYou`, so the buckets add up to `total`.
fn job_counts(jobs: &[(Piece, JobState)]) -> Value {
    counts_from(jobs.len(), jobs.iter().filter(|(_, j)| j.parked).count(), |s| jobs.iter().filter(|(_, j)| j.status == s && !j.parked).count())
}

/// The same counts over jobs already in the contract's shape.
fn counts_of_json(jobs: &[Value]) -> Value {
    let parked = |j: &&Value| j["parked"] == json!(true);
    counts_from(jobs.len(), jobs.iter().filter(parked).count(), |s| jobs.iter().filter(|j| j["status"] == s && !parked(j)).count())
}

/// The file a path names, for a result's title.
fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(path).to_string()
}

/// The distinct files that notes about each job link to, newest first, as results (A1 lists only files).
fn job_results(c: &Connection, room_id: &str) -> Vec<(i64, Value)> {
    let Ok(mut s) = c.prepare(
        "SELECT piece_id, file, MAX(created_at) AS at FROM room_notes
         WHERE room_id = ? AND piece_id IS NOT NULL AND file IS NOT NULL AND file != ''
         GROUP BY piece_id, file ORDER BY at DESC, MAX(id) DESC",
    ) else {
        return vec![];
    };
    let rows: Vec<(i64, String, i64)> = s.query_map([room_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|m| m.flatten().collect()).unwrap_or_default();
    rows.into_iter()
        .map(|(pid, file, at)| {
            let v = json!({
                "id": file, "kind": "file", "title": file_name(&file), "ref": file, "thumb": null, "state": "none", "updatedAt": at,
                "refresh": { "mode": "none", "everyMin": null }, "costUsd": null, "refreshCostUsd": null,
            });
            (pid, v)
        })
        .collect()
}

/// The words under a job's title, in on-screen words.
fn job_line(p: &Piece, j: &JobState, waits: Option<i64>) -> String {
    match j.status {
        "queued" => match (p.state.as_str(), waits) {
            ("waiting", Some(n)) => format!("Waiting on #{n}"),
            ("waiting", None) => "Waiting".into(),
            _ => "Not started".into(),
        },
        "working" => "Working".into(),
        "needs_you" if j.parked => "Parked".into(),
        "needs_you" => "Needs you".into(),
        "stopped" => "Stopped".into(),
        "review" => "Ready to review".into(),
        _ if p.result.is_empty() => "Done".into(),
        _ => format!("Done: {}", p.result),
    }
}

/// One job in the shape of the contract. `results` are the job's files (see `job_results`).
fn job_json(app: &App, room: &Room, all: &[Piece], p: &Piece, j: &JobState, results: &[Value]) -> Value {
    let waits = p.waits_on.and_then(|w| all.iter().find(|x| x.id == w)).map(|x| x.position);
    // Step B: a job in a Bot's hidden project is sent with no project, and says where it came from.
    let (solo, source) = app.db.with(|c| (super::requests::is_solo(c, &room.id), super::requests::source_of(c, p.id)));
    let (project_id, project) = if solo { (None, None) } else { (Some(room.id.as_str()), Some(room.name.as_str())) };
    let mut v = json!({
        "id": p.id, "n": p.position, "projectId": project_id, "project": project, "title": p.title, "ownerId": p.owner, "owner": bot_name(app, &p.owner),
        "status": j.status, "state": j.state, "line": job_line(p, j, waits), "parked": j.parked, "waitsOn": waits, "result": p.result, "updatedAt": p.updated_at,
        "source": source,
        "stopReason": j.stop_reason, "planning": false, "startedAt": null, "progressAt": null, "finishedAt": null, "costUsd": null, "runs": null,
        "checklist": [], "results": results,
    });
    // A2: times, cost, runs, checklist, and the results made by results modules after the files.
    for (k, x) in jobs::a2_fields_for(app, p.id, j.status) {
        match k.as_str() {
            "stopReason" => {}
            "results" => {
                if let (Some(all), Some(more)) = (v["results"].as_array_mut(), x.as_array()) {
                    all.extend(more.iter().cloned());
                }
            }
            _ => {
                v[k] = x;
            }
        }
    }
    v
}

/// Every job of one sprint, as `job_json`.
fn project_jobs(app: &App, room: &Room) -> Vec<Value> {
    let (pieces, results) = app.db.with(|c| (pieces_of(c, &room.id), job_results(c, &room.id)));
    let open = open_cards(app, Some(&room.id));
    job_states(app, room, &pieces, &open)
        .iter()
        .map(|(p, j)| {
            let files: Vec<Value> = results.iter().filter(|(pid, _)| *pid == p.id).map(|(_, v)| v.clone()).collect();
            job_json(app, room, &pieces, p, j, &files)
        })
        .collect()
}

/// A Bot's most urgent open job, for its `job` in the Bot view: needs you (not parked), then stopped by an
/// error, then working, then not started, and last stopped by the budget or the note limit. Jobs that are
/// done, stopped by the owner, parked, or in a closed project never count. Ties go to the one that changed last.
fn bot_job_of(app: &App, bot_id: &str) -> Option<Value> {
    let prefixed = |cols: &str, t: &str| cols.split(", ").map(|c| format!("{t}.{c}")).collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT {}, {} FROM room_pieces p JOIN rooms r ON r.id = p.room_id WHERE p.owner_bot = ? AND p.state != 'done' AND r.status != 'done'",
        prefixed(PIECE_COLS, "p"),
        prefixed(ROOM_COLS, "r")
    );
    let rows: Vec<(Piece, Room)> = app.db.with(|c| {
        let Ok(mut s) = c.prepare(&sql) else { return vec![] };
        let n = PIECE_COLS.split(", ").count();
        s.query_map([bot_id], |r| {
            let p = piece_row(r)?;
            let room = Room {
                id: r.get(n)?,
                name: r.get(n + 1)?,
                goal: r.get(n + 2)?,
                lead: r.get(n + 3)?,
                budget: r.get(n + 4)?,
                spent: r.get(n + 5)?,
                note_cap: r.get(n + 6)?,
                status: r.get(n + 7)?,
                stop_reason: r.get(n + 8)?,
                runs: r.get(n + 9)?,
                alert_id: r.get(n + 10)?,
                created_at: r.get(n + 11)?,
                updated_at: r.get(n + 12)?,
            };
            Ok((p, room))
        })
        .map(|m| m.flatten().collect())
        .unwrap_or_default()
    });
    // A job that stopped on an error is the Bot's failure only until it does something that works: once a later job of its own is done,
    // the old error no longer decides the Bot's face and header (the job itself stays in its list until it is resumed or closed).
    let last_done: i64 = app.db.with(|c| c.query_row("SELECT COALESCE(MAX(COALESCE(finished_at, updated_at)), 0) FROM room_pieces WHERE owner_bot = ? AND state = 'done'", [bot_id], |r| r.get(0)).unwrap_or(0));
    let mut best: Option<(u8, i64, i64, Value)> = None;
    for (p, room) in &rows {
        // Only a card on Today matters, so only a piece that needs the owner looks for one.
        let open = if p.state == "needs_you" { open_cards(app, Some(&room.id)) } else { vec![] };
        let Some((_, j)) = job_states(app, room, std::slice::from_ref(p), &open).pop() else { continue };
        let rank = match (j.status, j.stop_reason.as_deref()) {
            ("needs_you", _) if j.parked => continue,
            ("needs_you", _) => 0,
            ("stopped", Some("owner")) => continue,
            ("stopped", Some("error")) if p.updated_at < last_done => continue,
            ("stopped", Some("error")) => 1,
            ("working", _) if jobs::is_stuck(app, p.id) => 2,
            ("working", _) => 3,
            ("review", _) => 4,
            ("queued", _) => 5,
            // Paused by the budget or the note limit: only when nothing else is open.
            ("stopped", _) => 6,
            _ => continue,
        };
        let (a2, solo) = app.db.with(|c| (jobs::stored(c, p.id), super::requests::is_solo(c, &room.id)));
        let (project_id, project) = if solo { (None, None) } else { (Some(room.id.as_str()), Some(room.name.as_str())) };
        let v = json!({
            "id": p.id, "n": p.position, "title": p.title, "projectId": project_id, "project": project, "status": j.status,
            "stopReason": j.stop_reason, "planning": j.status == "working" && a2.as_ref().is_some_and(|x| !x.stepped),
            "progressAt": a2.as_ref().and_then(|x| x.progress_at), "finishedAt": a2.as_ref().and_then(|x| x.finished_at),
        });
        // Contract v5: `resumesAt` only on a job stopped at a usage limit (absent reads as null).
        let mut v = v;
        if j.stop_reason.as_deref() == Some("limit") {
            v["resumesAt"] = json!(app.db.with(|c| jobs::resumes_at(c, p.id)));
        }
        let key = (rank, -p.updated_at, -p.id);
        if best.as_ref().is_none_or(|(r, a, i, _)| key < (*r, *a, *i)) {
            best = Some((key.0, key.1, key.2, v));
        }
    }
    best.map(|b| b.3)
}

fn name_of(app: &App, id: &Option<String>) -> String {
    id.as_deref().map(|b| bot_name(app, b)).unwrap_or_else(|| "the owner".into())
}

fn note_json(app: &App, n: &Note, pieces: &[Piece]) -> Value {
    let piece = n.piece_id.and_then(|id| pieces.iter().find(|p| p.id == id)).map(|p| p.position);
    json!({
        "id": n.id, "fromId": n.from_bot, "from": name_of(app, &n.from_bot), "toId": n.to_bot,
        "to": n.to_bot.as_deref().map(|b| bot_name(app, b)), "kind": n.kind, "type": kind_label(&n.kind),
        "text": n.text, "words": n.words, "piece": piece, "replyTo": n.reply_to, "root": n.root,
        "file": n.file, "messageId": n.message_id, "delivered": n.delivered, "at": n.created_at, "opening": n.opening,
    })
}

struct Dec {
    id: i64,
    by: String,
    text: String,
    how: String,
    piece_id: Option<i64>,
    note_id: Option<i64>,
    at: i64,
    reopened: Option<i64>,
}

/// The room's decisions, newest first.
fn decisions_of(c: &Connection, room_id: &str) -> Vec<Dec> {
    c.prepare("SELECT id, by_bot, text, how, piece_id, note_id, created_at, reopened_at FROM room_decisions WHERE room_id = ? ORDER BY id DESC")
        .and_then(|mut s| {
            s.query_map([room_id], |x| Ok(Dec { id: x.get(0)?, by: x.get(1)?, text: x.get(2)?, how: x.get(3)?, piece_id: x.get(4)?, note_id: x.get(5)?, at: x.get(6)?, reopened: x.get(7)? })).map(|m| m.flatten().collect())
        })
        .unwrap_or_default()
}

fn decision_json(app: &App, d: &Dec, pieces: &[Piece]) -> Value {
    let piece = d.piece_id.and_then(|id| pieces.iter().find(|p| p.id == id)).map(|p| p.position);
    json!({ "id": d.id, "byId": d.by, "by": bot_name(app, &d.by), "text": d.text, "how": d.how, "piece": piece, "noteId": d.note_id, "at": d.at, "reopenedAt": d.reopened })
}

fn card_json(app: &App, room_id: &str, row: &CardRow, m: &Message) -> Value {
    let q = m.question.clone().unwrap_or_default();
    with_parked(
        json!({
            "messageId": m.id, "title": q["title"], "detail": q["detail"], "options": q["options"], "botId": m.bot_id, "bot": bot_name(app, &m.bot_id),
            "noteId": row.note_id, "frees": frees(app, room_id, row.note_id),
        }),
        is_parked(app, m.id),
    )
}

/// A let-go Sprint Bot can be brought back for this long. After it, bring-back is refused: the Bot stays
/// hidden and nothing deletes it (there is no daily cleanup; the window only limits the button).
const BRING_BACK_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// The Bots made for a Sprint: `[{ id, name, color, shape, state: pending|kept|let_go, letGoAt?, bringBackUntil? }]`.
fn sprint_bots_json(app: &App, sprint_id: &str) -> Vec<Value> {
    app.db
        .sprint_bot_ids(sprint_id)
        .iter()
        .filter_map(|id| {
            let b = app.db.bot(id)?;
            let (_, let_go_at, choice) = app.db.bot_sprint(id);
            let state = match choice.as_deref() {
                Some("kept") => "kept",
                Some("let_go") => "let_go",
                _ => "pending",
            };
            let mut v = json!({ "id": b.id, "name": b.name, "color": b.color, "shape": b.shape, "state": state });
            if state == "let_go" && let Some(at) = let_go_at {
                v["letGoAt"] = json!(at);
                v["bringBackUntil"] = json!(at + BRING_BACK_MS);
            }
            Some(v)
        })
        .collect()
}

/// `POST /api/rooms/{id}/bots { keep: [botId], letGo: [botId] }`. Owner only. The answer to the finish card's
/// one question about each Sprint Bot. Keep: it stays as a normal Bot. Let go: it is hidden (the same
/// `hidden` flag the Bot list uses) and can be brought back for 30 days. Only Bots made for this Sprint,
/// and each only once.
async fn sprint_bots_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    app.db.with(|c| get_room(c, &id).filter(|_| !super::requests::is_solo(c, &id))).ok_or_else(|| not_found("Sprint"))?;
    let ids = |k: &str| -> Result<Vec<String>, ApiError> {
        match v.get(k) {
            None | Some(Value::Null) => Ok(vec![]),
            Some(Value::Array(a)) => Ok(a.iter().filter_map(|x| x.as_str().map(String::from)).collect()),
            Some(_) => Err(bad(format!("\"{k}\" must be a list of Bot ids."))),
        }
    };
    let (keep, let_go) = (ids("keep")?, ids("letGo")?);
    if keep.iter().any(|k| let_go.contains(k)) {
        return Err(bad("A Bot can be kept or let go, not both."));
    }
    for b in keep.iter().chain(let_go.iter()) {
        let (sprint, _, choice) = app.db.bot_sprint(b);
        if app.db.bot(b).is_none() || sprint.as_deref() != Some(id.as_str()) {
            return Err(bad("That Bot was not made for this Sprint."));
        }
        if choice.is_some() {
            return Err(ApiError(StatusCode::CONFLICT, "That Bot was already answered.".into()));
        }
    }
    let at = now();
    for b in &keep {
        app.db.set_sprint_choice(b, Some("kept"), None);
        app.push_bot(b);
    }
    for b in &let_go {
        app.db.set_sprint_choice(b, Some("let_go"), Some(at));
        app.db.update_bot(b, crate::db::BotPatch { hidden: Some(true), ..Default::default() });
        app.push_bot(b);
    }
    changed(&app, &id);
    Ok(Json(json!({ "ok": true, "sprintBots": sprint_bots_json(&app, &id) })))
}

/// `POST /api/bots/{id}/bring-back`. Owner only. A Bot the owner let go comes back (shown again, answered
/// as kept). A let-go Bot is never deleted automatically (auto-delete after 30 days comes after the MVP).
async fn bring_back_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let bot = app.db.bot(&id).ok_or_else(|| not_found("Bot"))?;
    let (sprint, let_go_at, choice) = app.db.bot_sprint(&id);
    let (Some(sprint), Some(_), Some("let_go")) = (sprint, let_go_at, choice.as_deref()) else {
        return Err(ApiError(StatusCode::CONFLICT, format!("{} was not let go.", bot.name)));
    };
    app.db.set_sprint_choice(&id, Some("kept"), None);
    app.db.update_bot(&id, crate::db::BotPatch { hidden: Some(false), ..Default::default() });
    app.push_bot(&id);
    changed(&app, &sprint);
    Ok(Json(json!({ "ok": true, "sprintBots": sprint_bots_json(&app, &sprint) })))
}

/// Everything the room page needs.
fn room_detail(app: &App, r: &Room) -> Value {
    let (member_ids, pieces, decisions, notes, total, words) = app.db.with(|c| {
        let decisions = decisions_of(c, &r.id);
        let mut notes: Vec<Note> = c
            .prepare(&format!("SELECT {NOTE_COLS} FROM room_notes WHERE room_id = ? ORDER BY id DESC LIMIT 50"))
            .and_then(|mut s| s.query_map([&r.id], note_row).map(|m| m.flatten().collect()))
            .unwrap_or_default();
        notes.reverse(); // oldest first: the last four are at the end
        let words: i64 = c.query_row("SELECT COALESCE(SUM(words), 0) FROM room_notes WHERE room_id = ?", [&r.id], |x| x.get(0)).unwrap_or(0);
        (member_ids(c, &r.id), pieces_of(c, &r.id), decisions, notes, note_count(c, &r.id), words)
    });
    let members: Vec<Value> = member_ids
        .iter()
        .filter_map(|id| app.db.bot(id))
        .map(|b| {
            let ai = match &b.model {
                Some(m) if !m.is_empty() => format!("{} · {}", b.harness, m),
                _ => b.harness.clone(),
            };
            json!({ "id": b.id, "name": b.name, "color": b.color, "shape": b.shape, "harness": b.harness, "model": b.model, "temper": b.temper, "ai": ai, "lead": b.id == r.lead })
        })
        .collect();
    // The job fields sit beside the old piece fields (`state` stays).
    let piece_json = project_jobs(app, r);
    let decisions_json: Vec<Value> = decisions.iter().map(|d| decision_json(app, d, &pieces)).collect();
    let cards: Vec<Value> = open_cards(app, Some(&r.id)).iter().map(|(row, m)| card_json(app, &r.id, row, m)).collect();
    let done = pieces.iter().filter(|p| p.state == "done").count();
    let mut v = summary_json(app, r);
    v["members"] = json!(members);
    v["pieces"] = json!(piece_json);
    v["decisions"] = json!(decisions_json);
    v["notes"] = json!(notes.iter().map(|n| note_json(app, n, &pieces)).collect::<Vec<_>>());
    v["cards"] = json!(cards);
    v["sprintBots"] = json!(sprint_bots_json(app, &r.id));
    v["stats"] = json!({ "notes": total, "words": words, "runs": r.runs, "spentUsd": r.spent, "piecesDone": done });
    v
}

async fn list_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let rooms: Vec<Room> = app.db.with(|c| {
        let Ok(mut s) = c.prepare(&format!("SELECT {ROOM_COLS} FROM rooms WHERE kind != 'solo' ORDER BY updated_at DESC, created_at DESC")) else { return vec![] };
        s.query_map([], room_row).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    Ok(Json(json!(rooms.iter().map(|r| summary_json(&app, r)).collect::<Vec<_>>())))
}

async fn get_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    // A Bot's hidden project (step B) is never shown as a sprint.
    let room = app.db.with(|c| get_room(c, &id).filter(|_| !super::requests::is_solo(c, &id))).ok_or_else(|| not_found("Sprint"))?;
    Ok(Json(room_detail(&app, &room)))
}

#[derive(serde::Deserialize, Default)]
struct JobsQ {
    /// A sprint id.
    project: Option<String>,
    /// A Bot id: the job's owner.
    bot: Option<String>,
    /// `a,b`: only jobs with one of these statuses.
    status: Option<String>,
}

/// A job that was done this long ago still shows after its sprint is closed.
const DONE_SHOWN_MS: i64 = 24 * 60 * 60 * 1000;

/// `GET /api/jobs`: every job of a sprint that is not closed, and the jobs of closed projects done in the last 24 hours.
async fn jobs_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<JobsQ>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let rooms: Vec<Room> = app.db.with(|c| {
        let Ok(mut s) = c.prepare(&format!("SELECT {ROOM_COLS} FROM rooms ORDER BY updated_at DESC, created_at DESC")) else { return vec![] };
        s.query_map([], room_row).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    let statuses: Option<Vec<String>> = q.status.as_deref().map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect());
    let since = now() - DONE_SHOWN_MS;
    let mut jobs: Vec<Value> = Vec::new();
    for room in rooms.iter().filter(|r| q.project.as_deref().is_none_or(|p| p == r.id)) {
        // Step B: a Bot's hidden project never closes, so its finished jobs show for 24 hours only.
        let solo = app.db.with(|c| super::requests::is_solo(c, &room.id));
        for j in project_jobs(&app, room) {
            let finished = j["status"] == "done" || j["status"] == "stopped";
            let recent = j["updatedAt"].as_i64().unwrap_or(0) >= since;
            let shown = if solo { !finished || recent } else { room.status != "done" || (j["status"] == "done" && recent) };
            let mine = q.bot.as_deref().is_none_or(|b| j["ownerId"] == b);
            if shown && mine {
                jobs.push(j);
            }
        }
    }
    let counts = counts_of_json(&jobs);
    if let Some(want) = statuses {
        jobs.retain(|j| want.iter().any(|w| j["status"] == w.as_str()));
    }
    Ok(Json(json!({ "jobs": jobs, "counts": counts })))
}

/// `GET /api/jobs/{id}`: one job, with the notes, decisions and cards about it.
async fn job_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let gone = || not_found("Job");
    let id: i64 = id.trim().parse().map_err(|_| gone())?;
    let piece = app.db.with(|c| piece_by_id(c, id)).ok_or_else(gone)?;
    let room = app.db.with(|c| get_room(c, &piece.room_id)).ok_or_else(gone)?;
    let job = project_jobs(&app, &room).into_iter().find(|j| j["id"] == id).ok_or_else(gone)?;
    let (pieces, notes, decisions) = app.db.with(|c| {
        let mut notes: Vec<Note> = c
            .prepare(&format!("SELECT {NOTE_COLS} FROM room_notes WHERE room_id = ? AND piece_id = ? ORDER BY id DESC LIMIT 200"))
            .and_then(|mut s| s.query_map(params![room.id, id], note_row).map(|m| m.flatten().collect()))
            .unwrap_or_default();
        notes.reverse(); // oldest first, like the sprint page
        let decisions: Vec<Dec> = decisions_of(c, &room.id).into_iter().filter(|d| d.piece_id == Some(id)).collect();
        (pieces_of(c, &room.id), notes, decisions)
    });
    let mut cards: Vec<Value> = open_cards(&app, Some(&room.id))
        .iter()
        .filter(|(row, _)| row.note_id.and_then(|n| app.db.with(|c| get_note(c, n))).and_then(|n| n.piece_id) == Some(id))
        .map(|(row, m)| card_json(&app, &room.id, row, m))
        .collect();
    // Step B: the cards asked in a direct request's runs.
    for (pid, mid) in app.db.with(|c| super::requests::cards_of_room(c, &room.id)) {
        let Some(m) = app.db.message(mid).filter(|m| pid == id && m.question.as_ref().is_some_and(|q| !q["picked"].is_number() && q["draft"]["status"].as_str().is_none_or(|s| s == "pending"))) else { continue };
        if card_item_status(&app, mid).as_deref() == Some("done") {
            continue;
        }
        let row = CardRow { message_id: mid, room_id: room.id.clone(), note_id: None };
        cards.push(card_json(&app, &room.id, &row, &m));
    }
    Ok(Json(json!({
        "job": job,
        "notes": notes.iter().map(|n| note_json(&app, n, &pieces)).collect::<Vec<_>>(),
        "decisions": decisions.iter().map(|d| decision_json(&app, d, &pieces)).collect::<Vec<_>>(),
        "cards": cards,
        "projectStatus": room.status,
        "lead": room.lead,
    })))
}

/// `{ "<message id>": { roomId, name, frees } }` for every room card that waits for the owner.
async fn cards_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let mut out = serde_json::Map::new();
    for (row, m) in open_cards(&app, None) {
        let Some(room) = app.db.with(|c| get_room(c, &row.room_id)) else { continue };
        out.insert(m.id.to_string(), with_parked(json!({ "roomId": room.id, "name": room.name, "frees": frees(&app, &room.id, row.note_id) }), is_parked(&app, m.id)));
    }
    Ok(Json(Value::Object(out)))
}

// ---------------------------------------------------------------------------
// What Bots do: `botctl room ...`
// ---------------------------------------------------------------------------

/// The room a Bot names, and the Bot, from a `botctl` request body.
fn bot_and_room(app: &App, v: &Value) -> Result<(Bot, Room), ApiError> {
    let from = from_bot(app, v)?;
    let room = find_room(app, v["room"].as_str().unwrap_or(""), Some(&from.id))?;
    Ok((from, room))
}

/// Whole numbers sent as numbers or as text.
fn number_of(v: &Value, key: &str) -> Result<Option<i64>, ApiError> {
    match &v[key] {
        Value::Null => Ok(None),
        Value::Number(n) => n.as_i64().map(Some).ok_or_else(|| bad(format!("--{key} must be a whole number."))),
        Value::String(s) if s.trim().is_empty() => Ok(None),
        Value::String(s) => s.trim().trim_start_matches('#').parse().map(Some).map_err(|_| bad(format!("--{key} must be a whole number."))),
        _ => Err(bad(format!("--{key} must be a whole number."))),
    }
}

/// `needs-you` options: a list, or "A|B|C".
fn options_of(v: &Value) -> Result<Vec<String>, ApiError> {
    let list: Vec<String> = match &v["options"] {
        Value::Array(a) => a.iter().filter_map(|x| x.as_str()).map(one_line).collect(),
        Value::String(s) => s.split('|').map(one_line).collect(),
        _ => vec![],
    };
    let list: Vec<String> = list.into_iter().filter(|s| !s.is_empty()).collect();
    if list.len() > 4 || list.iter().any(|o| o.chars().count() > 40) {
        return Err(bad("Use up to 4 options, each 40 characters or fewer."));
    }
    Ok(list)
}

/// The Bot token is shared and `from` is only what the request says. So the lead-only and piece-owner
/// actions are accepted only from a Bot that is working right now on a message of this room or on a
/// message from the owner. A Bot that is idle, or busy with something else, cannot speak as the lead.
/// (A Bot that is running such a message can still name another Bot: one token for all Bots is the limit.)
fn acting(app: &App, from: &Bot, room: &Room) -> Result<(), ApiError> {
    let ok = match app.current_task(&from.id) {
        Some((_, role)) if role == "user" => true,
        Some((mid, role)) if role == "room" => note_by_message(app, mid).is_some_and(|n| n.room_id == room.id),
        _ => false,
    };
    if ok { Ok(()) } else { Err(forbidden("Only a Bot that is working on this room, or on a message from the owner, can do this.")) }
}

async fn note_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    bot_note_in(&app, &v, true)
}

#[cfg(test)]
fn bot_note(app: &Arc<App>, v: &Value) -> Result<String, ApiError> {
    bot_note_in(app, v, false)
}

/// `strict`: check that the Bot is really working on this room (`acting`) for the actions that need it.
fn bot_note_in(app: &Arc<App>, v: &Value, strict: bool) -> Result<String, ApiError> {
    let (from, room) = bot_and_room(app, v)?;
    let ty = text_of(v, "type");
    let kind = parse_kind(&ty).ok_or_else(|| bad(format!("Unknown note type {}. Use ask, answer, proposal, objection, decision, done or needs-you.", clip(&ty, 20))))?;
    if strict && (matches!(kind, "decision" | "done") || (kind == "needs_you" && number_of(v, "piece")?.is_some())) {
        acting(app, &from, &room)?;
    }
    let to = match v["to"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        // The lead's answer to the owner (A2): nobody is woken.
        Some(k) if k.eq_ignore_ascii_case("owner") => None,
        Some(k) => Some(find_bot(app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?.id),
        None => None,
    };
    let result = text_of(v, "result");
    if result.chars().count() > RESULT_MAX {
        return Err(bad("The result is too long. Keep it to 200 characters or fewer."));
    }
    if v["file"].as_str().is_some_and(|f| f.trim().contains(['\n', '\r'])) {
        return Err(bad("The file must be one line: a path."));
    }
    let file = Some(text_of(v, "file")).filter(|f| !f.is_empty());
    if file.as_ref().is_some_and(|f| f.chars().count() > FILE_MAX) {
        return Err(bad("The file path is too long. Keep it to 200 characters or fewer."));
    }
    let mut text = text_of(v, "text");
    if text.is_empty() && kind == "done" {
        text = if result.is_empty() { "Done.".into() } else { result.clone() };
    }
    // The owner is never asked twice at once: while a card from this Bot is still open (not answered, not expired), the same words, or a second
    // card on the same piece, are refused. Once the owner has answered or the card is gone, asking again is fine.
    if kind == "needs_you" {
        let open = |c: &rusqlite::Connection| {
            let piece_id = number_of(v, "piece").ok().flatten().and_then(|n| piece_at(c, &room.id, n)).map(|p| p.id);
            let mut st = c
                .prepare("SELECT n.id, n.text, n.piece_id FROM room_notes n JOIN messages m ON m.id = n.message_id WHERE n.room_id = ? AND n.from_bot = ? AND n.kind = 'needs_you' AND json_extract(m.question, '$.picked') IS NULL AND COALESCE(json_extract(m.question, '$.expired'), 0) = 0 ORDER BY n.id DESC LIMIT 20")
                .ok()?;
            let rows: Vec<(i64, String, Option<i64>)> = st.query_map(params![room.id, from.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).ok()?.flatten().collect();
            rows.into_iter().find_map(|(id, t, pid)| {
                if t.trim().eq_ignore_ascii_case(text.trim()) { Some(("same", id)) } else if piece_id.is_some() && pid == piece_id { Some(("piece", id)) } else { None }
            })
        };
        match app.db.with(open) {
            Some(("same", id)) => return Err(conflict(format!("The owner already has this question open (note #{id}). Wait for the answer. Do not ask again."))),
            Some((_, id)) => return Err(conflict(format!("The owner is already being asked about this piece (note #{id}). Wait for the answer before asking again."))),
            None => {}
        }
    }
    let req = NoteReq { from: Some(from.id.clone()), to, kind, text, piece: number_of(v, "piece")?, re: number_of(v, "re")?, file, result, options: options_of(v)?, capped: true };
    let p = post_note(app, &room.id, req)?;
    let paused = app.db.with(|c| get_room(c, &room.id)).is_some_and(|r| r.status == "paused");
    // A reader that was set but got no message and the room is not paused: nobody will read this note.
    if p.reader.is_some() && !p.sent && !paused {
        return Err(conflict(format!("Note #{} was saved but could not be delivered. Tell the owner.", p.id)));
    }
    let mut out = match (p.kind, &p.reader) {
        ("needs_you", _) => format!("Asked the owner (note #{}). The answer will arrive as a note.", p.id),
        ("decision", None) => format!("Recorded the decision (note #{}). Nobody was woken.", p.id),
        (_, Some(r)) => format!("Sent note #{} ({}) to {}.", p.id, p.kind.replace('_', "-"), bot_name(app, r)),
        (_, None) => format!("Saved note #{} ({}). Nobody was woken.", p.id, p.kind.replace('_', "-")),
    };
    if paused {
        out += " The room is now paused: the owner was asked.";
    }
    Ok(out)
}

async fn plan_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let (from, room) = bot_and_room(&app, &v)?;
    Ok(plan_text(&app, &room, &from))
}

/// What a Bot may read of a room: the plan, open proposals, and the last five notes sent to it. Never the history.
fn plan_text(app: &App, room: &Room, bot: &Bot) -> String {
    let (members, pieces, proposals, mine) = app.db.with(|c| {
        let proposals: Vec<Note> = c
            .prepare(&format!(
                "SELECT {NOTE_COLS} FROM room_notes n WHERE room_id = ?1 AND kind = 'proposal'
                 AND NOT EXISTS (SELECT 1 FROM room_notes d WHERE d.room_id = n.room_id AND d.kind = 'decision' AND d.root = n.root)
                 AND NOT EXISTS (SELECT 1 FROM room_notes p WHERE p.room_id = n.room_id AND p.kind = 'proposal' AND p.root = n.root AND p.id > n.id)
                 ORDER BY id"
            ))
            .and_then(|mut s| s.query_map([&room.id], note_row).map(|m| m.flatten().collect()))
            .unwrap_or_default();
        let mut mine: Vec<Note> = c
            .prepare(&format!("SELECT {NOTE_COLS} FROM room_notes WHERE room_id = ? AND to_bot = ? ORDER BY id DESC LIMIT 5"))
            .and_then(|mut s| s.query_map(params![room.id, bot.id], note_row).map(|m| m.flatten().collect()))
            .unwrap_or_default();
        mine.reverse();
        (member_ids(c, &room.id), pieces_of(c, &room.id), proposals, mine)
    });
    let names: Vec<String> = members.iter().map(|m| bot_name(app, m)).collect();
    let status = match room.status.as_str() {
        "paused" if !room.stop_reason.is_empty() => format!("paused ({})", room.stop_reason),
        s => s.to_string(),
    };
    let mut s = format!(
        "Room: {}\nGoal: {}\nStatus: {}\nLead: {}\nMembers: {}\nBudget left: {} of {}\nPlan:\n",
        room.name,
        room.goal,
        status,
        bot_name(app, &room.lead),
        names.join(", "),
        budget_left(app, &room),
        if super::all_limits::rule(app, "room", &room.id).is_some() { usage::money(room.budget) } else { "no limit".into() }
    );
    if pieces.is_empty() {
        s += "  none yet\n";
    }
    for p in &pieces {
        s += &format!("  #{} {} ({}, {})\n", p.position, p.title, bot_name(app, &p.owner), state_label(p, &pieces));
        s += &app.db.with(|c| jobs::plan_checks(c, p.id));
    }
    s += "Open proposals:\n";
    if proposals.is_empty() {
        s += "  none\n";
    }
    for n in &proposals {
        s += &format!("  #{} from {} to {}: {}\n", n.id, name_of(app, &n.from_bot), name_of(app, &n.to_bot), n.text);
    }
    s += "Notes sent to you (last 5):\n";
    if mine.is_empty() {
        s += "  none\n";
    }
    for n in &mine {
        s += &format!("  #{} from {} [{}]: {}\n", n.id, name_of(app, &n.from_bot), kind_label(&n.kind), n.text);
    }
    s.trim_end().to_string()
}

fn need_active(room: &Room) -> Result<(), ApiError> {
    match room.status.as_str() {
        "active" => Ok(()),
        "paused" => Err(conflict(paused_sentence(room))),
        "done" => Err(conflict("This room is closed.")),
        _ => Err(conflict("This room has not started yet.")),
    }
}

async fn piece_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    bot_piece_in(&app, &v, true)
}

#[cfg(test)]
fn bot_piece(app: &Arc<App>, v: &Value) -> Result<String, ApiError> {
    bot_piece_in(app, v, false)
}

/// `botctl room piece <room> add|set`.
fn bot_piece_in(app: &Arc<App>, v: &Value, strict: bool) -> Result<String, ApiError> {
    let (from, room) = bot_and_room(app, v)?;
    if strict {
        acting(app, &from, &room)?;
    }
    enforce_limits(app, &room.id);
    let room = app.db.with(|c| get_room(c, &room.id)).ok_or_else(|| not_found("Room"))?;
    need_active(&room)?;
    let is_lead = from.id == room.lead;
    let out = match v["action"].as_str().unwrap_or("") {
        "add" => {
            if !is_lead {
                return Err(forbidden("Only the lead can add pieces."));
            }
            let title = text_of(v, "title");
            if title.is_empty() {
                return Err(bad("A piece needs a title."));
            }
            if title.chars().count() > TITLE_MAX {
                return Err(bad("The title is too long. Keep it to 80 characters or fewer."));
            }
            let owner = v["owner"].as_str().and_then(|k| find_bot(app, k)).ok_or_else(|| bad("Name the piece's owner with --owner."))?;
            let after = number_of(v, "after")?;
            let at = now();
            let pos = app.db.with(|c| -> Result<i64, ApiError> {
                if !member_ids(c, &room.id).contains(&owner.id) {
                    return Err(bad("The owner of a piece must be in the room."));
                }
                let count = pieces_of(c, &room.id).len() as i64;
                if count >= PIECES_MAX as i64 {
                    return Err(bad("A plan has 20 pieces at most."));
                }
                let after = after.unwrap_or(count);
                if !(0..=count).contains(&after) {
                    return Err(bad(format!("--after must be from 0 to {count}.")));
                }
                let tx = c.unchecked_transaction().map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save the piece."))?;
                tx.execute("UPDATE room_pieces SET position = position + 1 WHERE room_id = ? AND position > ?", params![room.id, after]).ok();
                tx.execute(
                    "INSERT INTO room_pieces (room_id, title, owner_bot, state, result, position, updated_at) VALUES (?, ?, ?, 'todo', '', ?, ?)",
                    params![room.id, title, owner.id, after + 1, at],
                )
                .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save the piece."))?;
                tx.commit().map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save the piece."))?;
                Ok(after + 1)
            })?;
            format!("Added piece #{pos}: {title} ({}).", owner.name)
        }
        "set" => {
            let n = number_of(v, "n")?.ok_or_else(|| bad("Name the piece number."))?;
            let piece = app.db.with(|c| piece_at(c, &room.id, n)).ok_or_else(|| bad(format!("There is no piece #{n} in this room.")))?;
            if !is_lead && piece.owner != from.id {
                return Err(forbidden("Only the piece's owner or the lead can change it."));
            }
            let state = v["state"].as_str().map(|s| s.trim().to_lowercase().replace('-', "_")).filter(|s| !s.is_empty());
            if let Some(s) = &state {
                if s == "needs_you" {
                    return Err(bad("Only a needs-you note can ask the owner."));
                }
                if !matches!(s.as_str(), "todo" | "working" | "waiting" | "done") {
                    return Err(bad("The state must be todo, working, waiting or done."));
                }
            }
            let result = Some(text_of(v, "result")).filter(|r| !r.is_empty());
            if result.as_ref().is_some_and(|r| r.chars().count() > RESULT_MAX) {
                return Err(bad("The result is too long. Keep it to 200 characters or fewer."));
            }
            let waits_n = number_of(v, "waitsOn")?;
            if state.is_none() && result.is_none() && waits_n.is_none() {
                return Err(bad("Nothing to change. Use --state, --waits-on or --result."));
            }
            let at = now();
            app.db.with(|c| -> Result<(), ApiError> {
                let waits = match waits_n {
                    Some(w) => {
                        let p = piece_at(c, &room.id, w).ok_or_else(|| bad(format!("There is no piece #{w} in this room.")))?;
                        if p.id == piece.id {
                            return Err(bad("A piece can't wait on itself."));
                        }
                        // Follow what #w waits on. Coming back to this piece would be a circle: nobody could start.
                        let mut at = p.waits_on;
                        let mut steps = 0;
                        while let Some(id) = at {
                            if id == piece.id {
                                return Err(bad(format!("That would make a circle: #{w} already waits on #{n}.")));
                            }
                            steps += 1;
                            if steps > PIECES_MAX {
                                break;
                            }
                            at = piece_by_id(c, id).and_then(|x| x.waits_on);
                        }
                        Some(p.id)
                    }
                    None => None,
                };
                let tx = c.unchecked_transaction().map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save the piece."))?;
                if let Some(s) = &state {
                    // Only a waiting piece waits on something.
                    let w = if s == "waiting" { waits.or(piece.waits_on) } else { None };
                    tx.execute("UPDATE room_pieces SET state = ?, waits_on = ?, updated_at = ? WHERE id = ?", params![s, w, at, piece.id]).ok();
                    if s == "done" {
                        tx.execute("UPDATE room_pieces SET state = 'todo', waits_on = NULL, updated_at = ? WHERE room_id = ? AND waits_on = ? AND state = 'waiting'", params![at, room.id, piece.id]).ok();
                    }
                } else if waits.is_some() {
                    tx.execute("UPDATE room_pieces SET waits_on = ?, updated_at = ? WHERE id = ?", params![waits, at, piece.id]).ok();
                }
                if let Some(r) = &result {
                    tx.execute("UPDATE room_pieces SET result = ?, updated_at = ? WHERE id = ?", params![r, at, piece.id]).ok();
                }
                tx.commit().map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, "Couldn't save the piece."))?;
                Ok(())
            })?;
            // A Bot changing its own job is a sign of life on it (A2: the same as a tool step in its run).
            if piece.owner == from.id && state.as_deref() != Some("done") {
                jobs::progress(app, piece.id);
            }
            let pieces = app.db.with(|c| pieces_of(c, &room.id));
            let now_piece = pieces.iter().find(|p| p.position == n).map(|p| state_label(p, &pieces)).unwrap_or_default();
            format!("Piece #{n} is now {now_piece}.")
        }
        _ => return Err(bad("Use piece add or piece set.")),
    };
    app.db.with(|c| c.execute("UPDATE rooms SET updated_at = ? WHERE id = ?", params![now(), room.id]).ok());
    changed(app, &room.id);
    Ok(out)
}

async fn done_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    bot_done_in(&app, &v, true)
}

#[cfg(test)]
fn bot_done(app: &Arc<App>, v: &Value) -> Result<String, ApiError> {
    bot_done_in(app, v, false)
}

/// `botctl room done`: the lead closes the room with its result, one finished file that goes into the
/// owner's Library, and tells the owner in one chat message that carries the file. A room cannot close
/// without a result: that left owners with a note about paths on the server.
fn bot_done_in(app: &Arc<App>, v: &Value, strict: bool) -> Result<String, ApiError> {
    let (from, room) = bot_and_room(app, v)?;
    if from.id != room.lead {
        return Err(forbidden("Only the lead can close the room."));
    }
    if strict {
        acting(app, &from, &room)?;
    }
    need_active(&room)?;
    let summary = text_of(v, "summary");
    if summary.is_empty() {
        return Err(bad("--summary is required."));
    }
    let words = count_words(&summary);
    if words > NOTE_WORDS {
        return Err(bad(format!("Too long: {words} words. A summary is 40 words at most. The full work goes in the --result file.")));
    }
    if summary.chars().count() > NOTE_CHARS {
        return Err(bad("Too long. A summary is 400 characters at most."));
    }
    let result = text_of(v, "result");
    if result.is_empty() {
        return Err(bad("--result is required: the one finished file the owner gets (a .md document, a .html page or dashboard, a .pdf, a spreadsheet). Write it first, then close the room."));
    }
    // Check the file before closing, so a bad path leaves the room open.
    super::files::resolve_shareable(&app.cfg.workspace, &app.cfg.data_dir, &result).map_err(|e| bad(format!("--result: {e}.")))?;
    let n = app.db.with(|c| c.execute("UPDATE rooms SET status = 'done', stop_reason = '', result_summary = ?, updated_at = ? WHERE id = ? AND status = 'active'", params![summary, now(), room.id]).unwrap_or(0));
    if n == 0 {
        return Err(conflict("This room is closed."));
    }
    pull_queued(app, &room.id);
    let m = app.db.add_message(&from.id, "bot", &format!("The sprint {} is done. {summary}", room.name), None, false, None);
    match super::files::add_to_library(app, &from.id, &result, "huddle", m.id) {
        Ok((fid, fname)) => {
            app.db.with(|c| c.execute("UPDATE rooms SET result_file = ?, result_name = ? WHERE id = ?", params![fid, fname, room.id]).ok());
        }
        // The file changed between the check and now: the room is closed, the owner still gets the summary.
        Err(e) => activity::log(app, Some(&from.id), "control", &format!("The result of {} could not go to the Library: {e}", room.name), None, Some(&room.id)),
    }
    app.db.update_bot(&from.id, BotPatch { unread: Some(true), ..Default::default() });
    app.push_message(&m);
    activity::log(app, Some(&from.id), "control", &format!("Sprint closed: {}", room.name), None, Some(&room.id));
    changed(app, &room.id);
    Ok(format!("The room {} is closed. The owner has your summary, and the result is in their Library.", room.name))
}

/// The result a closed room handed in: `{ fileId, name, summary }`, or null.
fn result_json(c: &Connection, room_id: &str) -> Value {
    c.query_row("SELECT result_file, result_name, result_summary FROM rooms WHERE id = ?", [room_id], |r| {
        let (f, n, s): (Option<i64>, String, String) = (r.get(0)?, r.get(1)?, r.get(2)?);
        Ok(if f.is_none() && s.is_empty() { Value::Null } else { json!({ "fileId": f, "name": n, "summary": s }) })
    })
    .unwrap_or(Value::Null)
}

// ---------------------------------------------------------------------------
// The primary Bot proposes a room; the owner approves it
// ---------------------------------------------------------------------------

pub(super) fn only_primary(app: &App, from: &Bot) -> Result<(), ApiError> {
    if from.primary {
        return Ok(());
    }
    let who = app.db.bots().into_iter().find(|b| b.primary).map(|b| b.name).unwrap_or_else(|| "the primary Bot".into());
    Err(forbidden(format!("Only the primary Bot can do this. Ask {who} to do it.")))
}

/// Runs `fut` to the end even if the Bot's command gives up waiting, and hands the answer to the
/// command if it is still there. If not, the Bot gets the answer as a new message.
pub(super) async fn finish_later(app: Arc<App>, bot_id: String, fut: impl std::future::Future<Output = String> + Send + 'static) -> String {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let app2 = app.clone();
    let bot_id2 = bot_id.clone();
    tokio::spawn(async move {
        let bot_id = bot_id2;
        let answer = crate::runner::detached(fut).await;
        if let Err(answer) = tx.send(answer) {
            let m = app2.db.add_message_plain(&bot_id, "card", "Your answer reached the Bot", &answer, None, Some("queued"));
            app2.push_message(&m);
            app2.enqueue(m);
        }
    });
    // While the command waits, the run waits too: its time limit stands still.
    let _held = app.hold_clock(&bot_id);
    let on_call = super::voice_v2::is_call_live(&bot_id);
    let wait = if on_call { Duration::from_millis(50) } else { Duration::from_secs(9 * 60) };
    match tokio::time::timeout(wait, rx).await {
        Ok(Ok(answer)) => answer,
        _ if on_call => "The approval card is in chat. You are on a live voice call — tell the user to check the screen when ready and keep talking; their answer will arrive as a new message.".into(),
        _ => "Still waiting for the owner's OK. Stop here and tell them in one line. You'll get a message with their answer.".into(),
    }
}

/// The owner asked for a Sprint (from a group chat): checked now, then shown as the usual approval card in the
/// lead's chat. Nothing opens until the owner taps OK. Returns the Sprint's name.
pub(super) fn owner_propose(app: &Arc<App>, lead: &Bot, name: &str, goal: &str, members: Vec<String>, budget: f64) -> Result<String, ApiError> {
    super::membership::require(app, "sprints")?;
    remember(app);
    let f = Fields { name: one_line(name), goal: one_line(goal), members, lead: lead.id.clone(), budget };
    validate(app, &f, None).map_err(owner_words)?;
    let name = f.name.clone();
    let (app2, from) = (app.clone(), lead.clone());
    tokio::spawn(async move {
        crate::runner::detached(propose_flow(app2, from, Proposal { f, pieces: vec![] }, String::new())).await;
    });
    Ok(name)
}

struct Proposal {
    f: Fields,
    /// (title, owner Bot id)
    pieces: Vec<(String, String)>,
}

/// Plan file lines: `<title> | <owner>`. A line without an owner goes to the lead.
fn parse_plan(app: &App, plan: &str, members: &[String], lead: &str) -> Result<Vec<(String, String)>, ApiError> {
    let mut out = Vec::new();
    for (i, line) in plan.lines().enumerate() {
        let line = one_line(line);
        let line = line.trim_start_matches(['-', '*']).trim().to_string();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (title, owner) = match line.rsplit_once('|') {
            Some((t, o)) => (t.trim().to_string(), o.trim().to_string()),
            None => (line.clone(), String::new()),
        };
        if title.is_empty() || title.chars().count() > TITLE_MAX {
            return Err(bad(format!("Plan line {}: the title must be 1 to 80 characters.", i + 1)));
        }
        let owner = if owner.is_empty() {
            lead.to_string()
        } else {
            let b = find_bot(app, &owner).filter(|b| members.contains(&b.id)).ok_or_else(|| bad(format!("Plan line {}: {owner} is not one of the room's Bots.", i + 1)))?;
            b.id
        };
        out.push((title, owner));
    }
    if out.len() > PIECES_MAX {
        return Err(bad("A plan has 20 pieces at most."));
    }
    Ok(out)
}

/// POST /api/rooms/propose: the main Bot (Bot token) proposes a Sprint for the owner to approve. Pro only (402 on Free).
pub(super) async fn propose_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    super::membership::require(&app, "sprints")?;
    remember(&app);
    let from = from_bot(&app, &v)?;
    only_primary(&app, &from)?;
    let mut members = members_from(&app, &v["members"])?;
    if !members.contains(&from.id) {
        members.insert(0, from.id.clone());
    }
    let owner_said = v["ownerSaid"] == json!(true);
    let given = match &v["budget"] {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_start_matches('$').parse().ok(),
        _ => None,
    };
    // `--owner-said` may leave the budget out: the default cap is used.
    let asked = match given {
        Some(b) => b,
        None if owner_said && v["budget"].is_null() => 0.0,
        None => return Err(bad("--budget must be a number of US dollars.")),
    };
    // Card-free only when the server itself sees the owner's own message asking for it. The flag is just a request.
    let mut why = String::new();
    let mut free = None;
    if owner_said {
        match spinup::owner_run(&app, &from, "sprint") {
            None => why = "this was not started by your own message asking for it".to_string(),
            Some(mid) => free = Some(mid),
        }
    }
    // A card-free Sprint has No limit of its own unless the Bot or the owner named a budget; the spin-up row counts what it starts.
    let budget = asked;
    let f = Fields { name: text_of(&v, "name"), goal: text_of(&v, "goal"), members, lead: from.id.clone(), budget };
    validate(&app, &f, None)?;
    let pieces = parse_plan(&app, v["plan"].as_str().unwrap_or(""), &f.members, &from.id)?;
    let mut f = f;
    if let Some(mid) = free {
        match spinup::reserve(&app, mid, "sprint", spinup::SPRINT_CAP_USD) {
            Ok(rid) => {
                let bots = f.members.len();
                let budget_text = if f.budget > 0.0 { format!("budget {}", usage::money(f.budget)) } else { "no money limit".to_string() };
                let room = create_room(&app, f, &pieces);
                spinup::attach(&app, rid, &room.id);
                spinup::report(&app, &from, &format!("Sprint '{}' started, {} Bots, {}", room.name, bots, budget_text));
                return Ok(format!("You asked for it, so the room {} is open without a card and you lead it. Your first note is on its way. The owner has a one-line report.", room.name));
            }
            Err(e) => why = e,
        }
        // The card shows the cap the Bot asked for, not the card-free one.
        f.budget = asked;
        validate(&app, &f, None)?;
    }
    Ok(finish_later(app.clone(), from.id.clone(), propose_flow(app, from, Proposal { f, pieces }, why)).await)
}

async fn propose_flow(app: Arc<App>, from: Bot, p: Proposal, why: String) -> String {
    let what = format!("Start a project: {}", p.f.name);
    let names: Vec<String> = p.f.members.iter().map(|m| bot_name(&app, m)).collect();
    let mut detail = format!("Goal: {}\nBots: {} (lead: {})\nBudget: {}\nJobs:", p.f.goal, names.join(", "), from.name, if p.f.budget > 0.0 { usage::money(p.f.budget) } else { "no limit".to_string() });
    if p.pieces.is_empty() {
        detail += "\n  The lead plans them.";
    }
    for (i, (title, owner)) in p.pieces.iter().enumerate() {
        detail += &format!("\n  {}. {} ({})", i + 1, title, bot_name(&app, owner));
    }
    if !why.is_empty() {
        detail += &format!("\nYour OK is needed because {why}.");
    }
    activity::log(&app, Some(&from.id), "approval_asked", &format!("Asked: {what}"), Some(PROPOSE_RULE), None);
    match app.approve(&from, &what, &detail, json!({ "rule": PROPOSE_RULE }), rules::APPROVAL_WAIT).await {
        Some(label) if label.starts_with("Approve") => {
            // Things can change while the owner thinks.
            if let Err(e) = validate(&app, &p.f, None) {
                return format!("The room was not opened: {} Fix it and propose again.", e.1);
            }
            let room = create_room(&app, p.f, &p.pieces);
            format!("The owner approved. The room {} is open and you lead it. Your first note is on its way.", room.name)
        }
        Some(_) => {
            activity::log(&app, Some(&from.id), "denied", &format!("You denied: {what}"), Some(PROPOSE_RULE), None);
            "The owner said no, so no room was opened. Don't propose it again unless they ask.".into()
        }
        None => "The owner didn't answer in time, so no room was opened. Tell them in one line; they can ask again.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;
    use std::path::PathBuf;

    /// A real App on a temp folder. The Bots run on a harness that does not exist, so no process starts.
    fn test_app() -> (Arc<App>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("rooms-test-{}-{}", std::process::id(), crate::short_id()));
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
        (app, dir)
    }

    struct World {
        app: Arc<App>,
        dir: PathBuf,
        lead: Bot,
        mila: Bot,
        noor: Bot,
        zed: Bot,
        room: Room,
    }

    impl Drop for World {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Anchor (primary, leads), Mila and Noor in the room "Workshop launch" with a $3.00 budget; Zed is outside it.
    /// Pieces: #1 Venue (Mila), #2 Slides (Noor).
    fn world() -> World {
        let (app, dir) = test_app();
        let mk = |n: &str, primary: bool| app.db.create_bot(n, "#fff", "bean", "none", None, primary);
        let (lead, mila, noor, zed) = (mk("Anchor", true), mk("Mila", false), mk("Noor", false), mk("Zed", false));
        let f = Fields { name: "Workshop launch".into(), goal: "Run the workshop".into(), members: vec![lead.id.clone(), mila.id.clone(), noor.id.clone()], lead: lead.id.clone(), budget: 3.0 };
        let room = create_room(&app, f, &[("Venue".into(), mila.id.clone()), ("Slides".into(), noor.id.clone())]);
        World { app, dir, lead, mila, noor, zed, room }
    }

    fn ok<T>(r: Result<T, ApiError>) -> T {
        match r {
            Ok(x) => x,
            Err(e) => panic!("refused ({}): {}", e.0, e.1),
        }
    }
    fn refused<T>(r: Result<T, ApiError>) -> (StatusCode, String) {
        match r {
            Ok(_) => panic!("expected a refusal"),
            Err(e) => (e.0, e.1),
        }
    }

    /// A Bot's `botctl room note`.
    fn note(w: &World, from: &Bot, ty: &str, to: Option<&Bot>, text: &str, extra: Value) -> Result<String, ApiError> {
        let mut v = json!({ "from": from.id, "room": w.room.id, "type": ty, "text": text });
        if let Some(t) = to {
            v["to"] = json!(t.name);
        }
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        bot_note(&w.app, &v)
    }

    fn room_msgs(app: &App, bot: &Bot) -> Vec<Message> {
        app.db.messages(&bot.id, 1000).into_iter().filter(|m| m.role == "room").collect()
    }
    fn notes(app: &App, room_id: &str) -> Vec<Note> {
        app.db.with(|c| {
            let mut s = c.prepare(&format!("SELECT {NOTE_COLS} FROM room_notes WHERE room_id = ? ORDER BY id")).unwrap();
            s.query_map([room_id], note_row).unwrap().flatten().collect()
        })
    }
    fn last_note(app: &App, room_id: &str) -> Note {
        notes(app, room_id).pop().unwrap()
    }
    fn reload(w: &World) -> Room {
        w.app.db.with(|c| get_room(c, &w.room.id)).unwrap()
    }
    fn alerts(app: &App) -> Vec<(String, String, String)> {
        app.db.with(|c| {
            let mut s = c.prepare("SELECT title, detail, status FROM waiting WHERE kind = 'alert' ORDER BY id").unwrap();
            s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().flatten().collect()
        })
    }
    fn piece(w: &World, n: i64) -> Piece {
        w.app.db.with(|c| piece_at(c, &w.room.id, n)).unwrap()
    }
    /// The message that started the note (what `on_run_finished` is told about).
    fn run_of(w: &World, note_id: i64) -> i64 {
        w.app.db.with(|c| get_note(c, note_id)).unwrap().message_id.unwrap()
    }
    fn finish(w: &World, bot: &Bot, message_id: i64, cost: Option<f64>) {
        F.on_run_finished(&w.app, &bot.id, &RunSummary { message_id, role: "room".into(), cost_usd: cost, ..Default::default() });
    }
    fn patch(w: &World, v: Value) -> Result<Json<Value>, ApiError> {
        patch_room(&w.app, &w.room.id, &v)
    }

    // 1. Forty words ---------------------------------------------------------------------------------------

    #[tokio::test]
    async fn a_note_is_forty_words_at_most() {
        let w = world();
        let before = (notes(&w.app, &w.room.id).len(), room_msgs(&w.app, &w.mila).len());
        let long = vec!["word"; 41].join(" ");
        let (code, msg) = refused(note(&w, &w.lead, "ask", Some(&w.mila), &long, json!({})));
        assert_eq!(code, StatusCode::BAD_REQUEST);
        assert_eq!(msg, "Too long: 41 words. A note is 40 words at most. Put long work in a file and send the path with --file.");
        // Nothing stored, nobody woken. Tabs and line breaks do not hide words.
        let sneaky = format!("{}\n\n{}", vec!["word"; 20].join("\t"), vec!["word"; 21].join(" "));
        assert!(refused(note(&w, &w.lead, "ask", Some(&w.mila), &sneaky, json!({}))).1.starts_with("Too long: 41 words."));
        assert_eq!((notes(&w.app, &w.room.id).len(), room_msgs(&w.app, &w.mila).len()), before);
        // Forty words pass. So does a long file path, because it is not part of the text.
        ok(note(&w, &w.lead, "ask", Some(&w.mila), &vec!["word"; 40].join(" "), json!({ "file": "reports/venues.md" })));
        assert_eq!(room_msgs(&w.app, &w.mila).len(), before.1 + 1);
        // The other limit: 400 characters, even with few words.
        let wide = "x".repeat(401);
        assert!(refused(note(&w, &w.lead, "ask", Some(&w.mila), &wide, json!({}))).1.starts_with("Too long: 401 characters."));
        // The owner is not held to 40 words.
        let r = tell_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "text": vec!["word"; 100].join(" ") }))).await;
        assert!(r.is_ok());
        let e = tell_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "text": "x".repeat(2001) }))).await;
        assert_eq!(e.err().map(|e| e.0), Some(StatusCode::BAD_REQUEST));
    }

    // 2. Seven types ---------------------------------------------------------------------------------------

    #[tokio::test]
    async fn only_the_seven_types_exist() {
        let w = world();
        let before = notes(&w.app, &w.room.id).len();
        for ty in ["chat", "thanks", "agree", "message", "", "ask;", "needs"] {
            let (code, msg) = refused(note(&w, &w.lead, ty, Some(&w.mila), "hello", json!({})));
            assert_eq!(code, StatusCode::BAD_REQUEST, "{ty}");
            assert!(msg.starts_with("Unknown note type"), "{msg}");
        }
        assert_eq!(notes(&w.app, &w.room.id).len(), before);
        // "needs-you", "Needs_You" and "ASK" are the seven, spelled loosely.
        assert_eq!(parse_kind("needs-you"), Some("needs_you"));
        assert_eq!(parse_kind(" ASK "), Some("ask"));
        assert_eq!(parse_kind("Needs_You"), Some("needs_you"));
    }

    // 3. One reader ----------------------------------------------------------------------------------------

    #[tokio::test]
    async fn a_note_wakes_only_its_reader_and_the_reader_sees_only_that_note() {
        let w = world();
        // The kickoff woke the lead and nobody else.
        assert_eq!((room_msgs(&w.app, &w.lead).len(), room_msgs(&w.app, &w.mila).len(), room_msgs(&w.app, &w.noor).len()), (1, 0, 0));
        ok(note(&w, &w.lead, "ask", Some(&w.noor), "Noor, are the slides on track?", json!({ "piece": 2 })));
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Mila, which venue is booked?", json!({ "piece": 1, "file": "plans/venue.md" })));
        assert_eq!((room_msgs(&w.app, &w.lead).len(), room_msgs(&w.app, &w.mila).len(), room_msgs(&w.app, &w.noor).len(), room_msgs(&w.app, &w.zed).len()), (1, 1, 1, 0));
        let m = &room_msgs(&w.app, &w.mila)[0];
        assert_eq!(m.status.as_deref(), Some("queued"));
        assert_eq!(m.from_bot.as_deref(), Some(w.lead.id.as_str()));
        assert!(m.text.starts_with("(Room \"Workshop launch\". Goal: Run the workshop. Lead: Anchor. Text you write here is read by nobody.\nAnswer only with botctl room commands.)\n"), "{}", m.text);
        assert!(m.text.contains("from Anchor to you [Ask], piece #1 \"Venue\": Mila, which venue is booked?"), "{}", m.text);
        assert!(m.text.contains("File: plans/venue.md"));
        assert!(m.text.contains("Plan: #1 Venue (Mila, to do) · #2 Slides (Noor, to do)"), "{}", m.text);
        assert!(m.text.trim_end().ends_with("Budget left: $3.00."), "{}", m.text);
        // Short memory: Mila's message does not hold the note that went to Noor.
        assert!(!m.text.contains("slides on track"));
        // The messages are in the Bot's chat as role `room`, and the reader's note row points at its message.
        let n = last_note(&w.app, &w.room.id);
        assert!(n.delivered && n.message_id == Some(m.id));
    }

    #[tokio::test]
    async fn sender_and_reader_must_be_members_and_differ() {
        let w = world();
        let before = notes(&w.app, &w.room.id).len();
        // An outsider cannot send.
        let (code, msg) = refused(note(&w, &w.zed, "ask", Some(&w.mila), "Hi", json!({})));
        assert_eq!((code, msg.as_str()), (StatusCode::FORBIDDEN, "You are not in that room."));
        // A member cannot reach an outsider.
        let (code, msg) = refused(note(&w, &w.lead, "ask", Some(&w.zed), "Hi", json!({})));
        assert_eq!((code, msg.as_str()), (StatusCode::BAD_REQUEST, "That Bot is not in this room."));
        // Not to yourself, and a reader is required.
        assert_eq!(refused(note(&w, &w.lead, "ask", Some(&w.lead), "Hi", json!({}))).1, "You can't send a note to yourself.");
        assert_eq!(refused(note(&w, &w.lead, "ask", None, "Hi", json!({}))).1, "Say who it is for with --to.");
        // Not to a Bot that does not exist.
        assert!(refused(note(&w, &w.lead, "ask", None, "Hi", json!({ "to": "Nobody" }))).1.starts_with("No Bot named Nobody"));
        // The room itself is private to its Bots: a stranger cannot read the plan either.
        let (code, _) = refused(plan_api(State(w.app.clone()), Json(json!({ "from": w.zed.id, "room": w.room.id }))).await);
        assert_eq!(code, StatusCode::FORBIDDEN);
        assert_eq!(notes(&w.app, &w.room.id).len(), before);
        assert_eq!(room_msgs(&w.app, &w.zed).len() + room_msgs(&w.app, &w.mila).len(), 0);
        // A Bot cannot name a room it is not in even by name.
        let by_name = json!({ "from": w.zed.id, "room": "workshop LAUNCH", "type": "ask", "to": "Mila", "text": "Hi" });
        assert_eq!(refused(bot_note(&w.app, &by_name)).0, StatusCode::FORBIDDEN);
    }

    // 4. Type rules ----------------------------------------------------------------------------------------

    #[tokio::test]
    async fn an_answer_goes_to_the_asker_and_needs_its_ask() {
        let w = world();
        assert!(refused(note(&w, &w.mila, "answer", Some(&w.lead), "Venue A", json!({}))).1.starts_with("An answer needs --re"));
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Which venue?", json!({})));
        let ask = last_note(&w.app, &w.room.id);
        // An ask sent to Mila cannot be answered by Noor.
        assert!(refused(note(&w, &w.noor, "answer", Some(&w.lead), "Venue B", json!({ "re": ask.id }))).1.starts_with("An answer needs --re"));
        // Not an ask at all.
        assert!(refused(note(&w, &w.mila, "answer", Some(&w.lead), "x", json!({ "re": 9999 }))).1.contains("not in this room"));
        let leads_before = room_msgs(&w.app, &w.lead).len();
        // --to is ignored: the answer goes to whoever asked.
        ok(note(&w, &w.mila, "answer", Some(&w.noor), "Venue A", json!({ "re": ask.id })));
        assert_eq!(room_msgs(&w.app, &w.lead).len(), leads_before + 1);
        assert_eq!(room_msgs(&w.app, &w.noor).len(), 0);
        let a = last_note(&w.app, &w.room.id);
        assert_eq!((a.kind.as_str(), a.to_bot.as_deref(), a.reply_to, a.root), ("answer", Some(w.lead.id.as_str()), Some(ask.id), Some(ask.id)));
    }

    #[tokio::test]
    async fn the_owners_asks_are_answered_to_the_owner_and_nobody_is_woken() {
        let w = world();
        let r = tell_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "text": "Please keep it under three hours." }))).await.map_err(|e| e.1).unwrap();
        let asked = r.0["noteId"].as_i64().unwrap();
        let ask = w.app.db.with(|c| get_note(c, asked)).unwrap();
        assert_eq!((ask.from_bot.clone(), ask.to_bot.as_deref(), ask.kind.as_str()), (None, Some(w.lead.id.as_str()), "ask"));
        assert!(room_msgs(&w.app, &w.lead).iter().any(|m| m.text.contains("from the owner to you [Ask]: Please keep it under three hours.")));
        let before = (0..1).map(|_| room_msgs(&w.app, &w.lead).len() + room_msgs(&w.app, &w.mila).len() + room_msgs(&w.app, &w.noor).len()).sum::<usize>();
        ok(note(&w, &w.lead, "answer", None, "Two and a half hours.", json!({ "re": asked })));
        let a = last_note(&w.app, &w.room.id);
        assert_eq!((a.kind.as_str(), a.to_bot, a.from_bot), ("answer", None, Some(w.lead.id.clone())));
        let after = room_msgs(&w.app, &w.lead).len() + room_msgs(&w.app, &w.mila).len() + room_msgs(&w.app, &w.noor).len();
        assert_eq!(before, after, "an answer to the owner wakes nobody");
        // It is on the room page.
        let page = room_detail(&w.app, &reload(&w));
        assert!(page["notes"].as_array().unwrap().iter().any(|n| n["kind"] == "answer" && n["to"].is_null() && n["text"] == "Two and a half hours."));
    }

    #[tokio::test]
    async fn an_objection_needs_a_proposal_or_a_decision() {
        let w = world();
        assert!(refused(note(&w, &w.noor, "objection", Some(&w.mila), "No.", json!({}))).1.starts_with("An objection needs --re"));
        ok(note(&w, &w.lead, "ask", Some(&w.noor), "Ready?", json!({})));
        let ask = last_note(&w.app, &w.room.id).id;
        assert!(refused(note(&w, &w.noor, "objection", Some(&w.lead), "No.", json!({ "re": ask }))).1.starts_with("An objection needs --re"));
        // A proposal can be objected to, and the objection goes back to its sender without --to.
        ok(note(&w, &w.mila, "proposal", Some(&w.noor), "Use venue A.", json!({})));
        let p = last_note(&w.app, &w.room.id);
        assert_eq!(p.root, Some(p.id));
        let noor_before = room_msgs(&w.app, &w.noor).len();
        ok(note(&w, &w.noor, "objection", None, "Venue A is too small.", json!({ "re": p.id })));
        let o = last_note(&w.app, &w.room.id);
        assert_eq!((o.to_bot.as_deref(), o.root), (Some(w.mila.id.as_str()), Some(p.id)));
        assert_eq!(room_msgs(&w.app, &w.noor).len(), noor_before);
        assert_eq!(room_msgs(&w.app, &w.mila).len(), 1);
    }

    #[tokio::test]
    async fn only_the_lead_records_a_decision() {
        let w = world();
        ok(note(&w, &w.mila, "proposal", Some(&w.noor), "Use venue A.", json!({})));
        let p = last_note(&w.app, &w.room.id);
        let (code, msg) = refused(note(&w, &w.mila, "decision", None, "Venue A.", json!({ "re": p.id })));
        assert_eq!((code, msg.as_str()), (StatusCode::FORBIDDEN, "Only the lead can record a decision."));
        assert_eq!(refused(note(&w, &w.noor, "decision", Some(&w.mila), "Venue B.", json!({}))).0, StatusCode::FORBIDDEN);
        assert_eq!(w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM room_decisions", [], |r| r.get::<_, i64>(0)).unwrap()), 0);
        // The lead can. With --re it closes the thread. It wakes nobody unless --to is given.
        let before = (room_msgs(&w.app, &w.mila).len(), room_msgs(&w.app, &w.noor).len());
        let out = ok(note(&w, &w.lead, "decision", None, "Venue A, with a second room.", json!({ "re": p.id, "piece": 1 })));
        assert!(out.contains("Nobody was woken"), "{out}");
        assert_eq!((room_msgs(&w.app, &w.mila).len(), room_msgs(&w.app, &w.noor).len()), before);
        let page = room_detail(&w.app, &reload(&w));
        let d = &page["decisions"][0];
        assert_eq!((d["text"].as_str(), d["how"].as_str(), d["by"].as_str(), d["piece"].as_i64()), (Some("Venue A, with a second room."), Some("Nobody objected."), Some("Anchor"), Some(1)));
        ok(note(&w, &w.lead, "decision", Some(&w.mila), "Book it.", json!({})));
        assert_eq!(room_msgs(&w.app, &w.mila).len(), before.0 + 1);
        assert_eq!(room_detail(&w.app, &reload(&w))["decisions"].as_array().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn done_needs_a_piece_and_its_owner_or_the_lead() {
        let w = world();
        assert!(refused(note(&w, &w.mila, "done", None, "Finished.", json!({}))).1.starts_with("A done note needs --piece"));
        assert!(refused(note(&w, &w.mila, "done", None, "Finished.", json!({ "piece": 7 }))).1.contains("no piece #7"));
        // Noor cannot finish Mila's piece.
        let (code, _) = refused(note(&w, &w.noor, "done", None, "Finished.", json!({ "piece": 1 })));
        assert_eq!(code, StatusCode::FORBIDDEN);
        assert_eq!(piece(&w, 1).state, "todo");
        // Slides waits on the venue.
        ok(bot_piece(&w.app, &json!({ "from": w.noor.id, "room": w.room.id, "action": "set", "n": 2, "state": "waiting", "waitsOn": 1 })));
        assert_eq!(piece(&w, 2).state, "waiting");
        let lead_before = room_msgs(&w.app, &w.lead).len();
        // The owner finishes it: done goes to the lead, sets the piece, stores the result, frees the waiting piece.
        ok(note(&w, &w.mila, "done", Some(&w.noor), "Venue booked.", json!({ "piece": 1, "result": "files/venue.md" })));
        assert_eq!(room_msgs(&w.app, &w.lead).len(), lead_before + 1);
        assert_eq!(room_msgs(&w.app, &w.noor).len(), 0, "done always goes to the lead");
        let p = piece(&w, 1);
        assert_eq!((p.state.as_str(), p.result.as_str()), ("done", "files/venue.md"));
        assert_eq!((piece(&w, 2).state.as_str(), piece(&w, 2).waits_on), ("todo", None));
        // The lead can finish a piece too, and has no one to tell.
        let lead_before = room_msgs(&w.app, &w.lead).len();
        let out = ok(note(&w, &w.lead, "done", None, "Slides done.", json!({ "piece": 2 })));
        assert!(out.contains("Nobody was woken"), "{out}");
        assert_eq!((piece(&w, 2).state.as_str(), room_msgs(&w.app, &w.lead).len()), ("done", lead_before));
        assert_eq!(room_detail(&w.app, &reload(&w))["stats"]["piecesDone"], 2);
    }

    // 5. Two rounds ----------------------------------------------------------------------------------------

    #[tokio::test]
    async fn a_thread_takes_two_objections_then_the_lead_decides() {
        let w = world();
        ok(note(&w, &w.mila, "proposal", Some(&w.noor), "Use venue A.", json!({})));
        let p = last_note(&w.app, &w.room.id);
        ok(note(&w, &w.noor, "objection", None, "Venue A is too small.", json!({ "re": p.id })));
        let o1 = last_note(&w.app, &w.room.id);
        assert_eq!(room_msgs(&w.app, &w.lead).len(), 1, "one objection does not reach the lead");
        // Round two: a revised proposal replies to the objection and stays in the same thread.
        ok(note(&w, &w.mila, "proposal", Some(&w.noor), "Use venue A with a tent.", json!({ "re": o1.id })));
        let p2 = last_note(&w.app, &w.room.id);
        assert_eq!(p2.root, Some(p.id));
        ok(note(&w, &w.noor, "objection", None, "A tent is too costly.", json!({ "re": p2.id })));
        // The second objection: the server asks the lead, from the owner side, in one note.
        let lead_msgs = room_msgs(&w.app, &w.lead);
        assert_eq!(lead_msgs.len(), 2);
        assert!(lead_msgs[1].text.contains(&format!("from the owner to you [Ask]: Two rounds are done on note #{}. Decide and record it with a decision note.", p.id)), "{}", lead_msgs[1].text);
        let server = last_note(&w.app, &w.room.id);
        assert_eq!((server.kind.as_str(), server.from_bot, server.to_bot.as_deref()), ("ask", None, Some(w.lead.id.as_str())));
        // A third is refused, from anyone, on either note of the thread.
        let before = notes(&w.app, &w.room.id).len();
        for (who, re) in [(&w.noor, p2.id), (&w.noor, p.id), (&w.lead, p2.id), (&w.mila, p.id)] {
            let (code, msg) = refused(note(&w, who, "objection", Some(&w.mila), "Still no.", json!({ "re": re })));
            assert_eq!((code, msg.as_str()), (StatusCode::BAD_REQUEST, "Two rounds are used. The lead decides now."));
        }
        assert_eq!(notes(&w.app, &w.room.id).len(), before);
        // The lead decides: it is recorded with how it was reached.
        ok(note(&w, &w.lead, "decision", None, "Venue A, no tent.", json!({ "re": p2.id })));
        assert_eq!(room_detail(&w.app, &reload(&w))["decisions"][0]["how"], "After two rounds.");
        // A different thread has its own two rounds.
        ok(note(&w, &w.noor, "proposal", Some(&w.mila), "Start at ten.", json!({})));
        let q = last_note(&w.app, &w.room.id);
        ok(note(&w, &w.mila, "objection", None, "Nine is better.", json!({ "re": q.id })));
    }

    // 6. Short memory --------------------------------------------------------------------------------------

    #[tokio::test]
    async fn plan_shows_the_plan_and_only_notes_sent_to_the_caller() {
        let w = world();
        for i in 0..7 {
            ok(note(&w, &w.lead, "ask", Some(&w.mila), &format!("Question number {i}?"), json!({})));
        }
        ok(note(&w, &w.lead, "ask", Some(&w.noor), "Secret for Noor only.", json!({})));
        ok(note(&w, &w.noor, "proposal", Some(&w.mila), "Start at ten.", json!({})));
        let out = plan_api(State(w.app.clone()), Json(json!({ "from": w.mila.id, "room": "Workshop launch" }))).await.map_err(|e| e.1).unwrap();
        for part in ["Room: Workshop launch", "Goal: Run the workshop", "Lead: Anchor", "Members: Anchor, Mila, Noor", "Budget left: $3.00 of $3.00", "#1 Venue (Mila, to do)", "#2 Slides (Noor, to do)", "Open proposals:", "Start at ten."] {
            assert!(out.contains(part), "missing {part}: {out}");
        }
        let seen: Vec<usize> = (0..7).filter(|i| out.contains(&format!("Question number {i}?"))).collect();
        assert_eq!(seen, vec![3, 4, 5, 6], "only the last five notes sent to Mila (one is the proposal): {out}");
        assert!(!out.contains("Secret for Noor only."));
        // A decided proposal is no longer open.
        let p = notes(&w.app, &w.room.id).into_iter().find(|n| n.kind == "proposal").unwrap();
        ok(note(&w, &w.lead, "decision", None, "Ten it is.", json!({ "re": p.id })));
        let out = plan_text(&w.app, &reload(&w), &w.mila);
        assert!(out.contains("Open proposals:\n  none"), "{out}");
    }

    // 7. Budget, note cap, status gate ---------------------------------------------------------------------

    #[tokio::test]
    async fn a_room_at_its_budget_pauses_asks_the_owner_once_and_resumes_with_more() {
        let w = world();
        let kickoff = run_of(&w, last_note(&w.app, &w.room.id).id);
        // Under budget: the run is counted, nothing pauses.
        finish(&w, &w.lead, kickoff, Some(1.25));
        let r = reload(&w);
        assert_eq!((r.status.as_str(), r.spent, r.runs), ("active", 1.25, 1));
        // A run that reports no cost adds nothing but is still a run.
        finish(&w, &w.lead, kickoff, None);
        assert_eq!((reload(&w).spent, reload(&w).runs), (1.25, 2));
        // A message that is not a room note is not the room's business.
        finish(&w, &w.lead, 123_456, Some(50.0));
        assert_eq!(reload(&w).spent, 1.25);
        // Reaching the budget pauses the room, once, with one item on Today.
        finish(&w, &w.lead, kickoff, Some(1.75));
        finish(&w, &w.lead, kickoff, Some(0.5));
        let r = reload(&w);
        assert_eq!((r.status.as_str(), r.stop_reason.as_str(), r.spent), ("paused", "budget", 3.5));
        let a = alerts(&w.app);
        assert_eq!(a.len(), 1, "{a:?}");
        assert_eq!(a[0].0, "The sprint \"Workshop launch\" reached its $3.00 budget");
        assert_eq!((a[0].1.as_str(), a[0].2.as_str()), ("Raise the budget on the sprint page to let it continue, or close the sprint.", "open"));
        // A paused room refuses Bot notes, piece changes and a done, and stores nothing.
        let before = notes(&w.app, &w.room.id).len();
        let (code, msg) = refused(note(&w, &w.lead, "ask", Some(&w.mila), "Next?", json!({})));
        assert_eq!((code, msg.as_str()), (StatusCode::CONFLICT, "This room is paused: it reached its budget. The owner was asked."));
        assert_eq!(refused(note(&w, &w.mila, "needs_you", None, "Pay?", json!({}))).1, msg);
        assert_eq!(refused(bot_piece(&w.app, &json!({ "from": w.mila.id, "room": w.room.id, "action": "set", "n": 1, "state": "working" }))).1, msg);
        assert_eq!(refused(bot_done(&w.app, &json!({ "from": w.lead.id, "room": w.room.id, "summary": "Done." }))).1, msg);
        assert_eq!(notes(&w.app, &w.room.id).len(), before);
        // The owner can still tell the room. It is kept, and delivered on resume.
        let lead_before = room_msgs(&w.app, &w.lead).len();
        let r = tell_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "text": "Keep going with the cheaper venue." }))).await.map_err(|e| e.1).unwrap();
        assert_eq!(r.0["held"], true);
        assert_eq!(room_msgs(&w.app, &w.lead).len(), lead_before);
        assert!(!last_note(&w.app, &w.room.id).delivered);
        // Resuming at the same budget does not work: the owner must raise it.
        let (code, msg) = refused(patch(&w, json!({ "status": "active" })));
        assert_eq!(code, StatusCode::BAD_REQUEST);
        assert_eq!(msg, "The room has used $3.50 of its $3.00 budget. Raise the budget to resume it.");
        assert_eq!(reload(&w).status, "paused");
        let page = ok(patch(&w, json!({ "status": "active", "budgetUsd": 10 }))).0;
        assert_eq!((page["status"].as_str(), page["stopReason"].as_str(), page["budget"].as_f64()), (Some("active"), Some(""), Some(10.0)));
        // The held note went out, the alert is closed, and notes work again.
        assert_eq!(room_msgs(&w.app, &w.lead).len(), lead_before + 1);
        assert!(room_msgs(&w.app, &w.lead).last().unwrap().text.contains("Keep going with the cheaper venue."));
        assert_eq!(alerts(&w.app)[0].2, "done");
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Next?", json!({})));
        // Lowering the budget below the spend pauses it again, at once.
        let page = ok(patch(&w, json!({ "budgetUsd": 3 }))).0;
        assert_eq!((page["status"].as_str(), page["stopReason"].as_str()), (Some("paused"), Some("budget")));
        assert_eq!(alerts(&w.app).len(), 2);
    }

    #[tokio::test]
    async fn a_room_at_its_note_cap_pauses_the_same_way() {
        let w = world();
        // The kickoff is note 1. A cap of 4 allows three more.
        let _ = ok(patch(&w, json!({ "noteCap": 4 })));
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "One?", json!({})));
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Two?", json!({})));
        assert_eq!(reload(&w).status, "active");
        let out = ok(note(&w, &w.lead, "ask", Some(&w.mila), "Three?", json!({})));
        assert!(out.contains("The room is now paused"), "{out}");
        let r = reload(&w);
        assert_eq!((r.status.as_str(), r.stop_reason.as_str()), ("paused", "notes"));
        assert_eq!(room_msgs(&w.app, &w.mila).len(), 3, "the last allowed note was delivered");
        let (_, msg) = refused(note(&w, &w.lead, "ask", Some(&w.mila), "Four?", json!({})));
        assert_eq!(msg, "This room is paused: it reached its note limit. The owner was asked.");
        let a = alerts(&w.app);
        assert_eq!(a.len(), 1);
        assert_eq!((a[0].0.as_str(), a[0].1.as_str()), ("The sprint \"Workshop launch\" reached its limit of 4 notes", "Raise the note limit on the sprint page to let it continue, or close the sprint."));
        // Resuming without a higher limit is refused; with one it works.
        assert!(refused(patch(&w, json!({ "status": "active" }))).1.starts_with("The room has 4 notes"));
        let _ = ok(patch(&w, json!({ "status": "active", "noteCap": 50 })));
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Four?", json!({})));
    }

    #[tokio::test]
    async fn a_run_that_passes_120_percent_is_stopped_and_the_room_pauses() {
        let w = world();
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Which venue?", json!({})));
        let run = run_of(&w, last_note(&w.app, &w.room.id).id);
        assert!(!watch_run(&w.app, &w.mila.id, run, 3.0), "at 100% the run goes on until it finishes");
        assert_eq!(reload(&w).status, "active");
        assert!(!watch_run(&w.app, &w.mila.id, 987_654, 99.0), "a message that is not a room note is ignored");
        assert!(watch_run(&w.app, &w.mila.id, run, 0.7), "3.70 is past 120% of 3.00");
        let r = reload(&w);
        assert_eq!((r.status.as_str(), r.stop_reason.as_str()), ("paused", "budget"));
        assert_eq!(alerts(&w.app).len(), 1);
        // The run ends: its cost is added once, and the room stays paused with its one alert.
        finish(&w, &w.mila, run, Some(3.7));
        assert_eq!((reload(&w).spent, alerts(&w.app).len()), (3.7, 1));
    }

    fn bill(w: &World, run: i64, how: &str) {
        w.app.db.with(|c| c.execute("INSERT OR REPLACE INTO run_billing (message_id, bot_id, harness, billing, at) VALUES (?, ?, 'claude', ?, ?)", params![run, w.mila.id, how, now()]).ok());
    }

    #[tokio::test]
    async fn a_plan_run_costing_7_dollars_never_pauses_a_3_dollar_sprint_but_an_api_run_does() {
        let w = world();
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Which venue?", json!({})));
        let run = run_of(&w, last_note(&w.app, &w.room.id).id);
        bill(&w, run, "subscription");
        assert!(!watch_run(&w.app, &w.mila.id, run, 7.0), "a plan run's cost is not money");
        assert_eq!(reload(&w).status, "active");
        finish(&w, &w.mila, run, Some(7.0));
        let r = reload(&w);
        assert_eq!((r.status.as_str(), r.spent), ("active", 0.0), "it adds nothing to what the sprint spent");
        // The same cost on an API key does stop it (this fails if plan runs are counted or if API runs are not).
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "And the date?", json!({})));
        let run2 = run_of(&w, last_note(&w.app, &w.room.id).id);
        bill(&w, run2, "api");
        assert!(watch_run(&w.app, &w.mila.id, run2, 7.0));
        assert_eq!(reload(&w).stop_reason, "budget");
        finish(&w, &w.mila, run2, Some(7.0)); // clears the live figure, which is kept per app address
    }

    #[tokio::test]
    async fn a_sprint_with_no_budget_is_never_stopped_by_money() {
        let w = world();
        let _ = ok(patch(&w, json!({ "budgetUsd": 0 })));
        assert!(super::super::all_limits::rule(&w.app, "room", &w.room.id).is_none());
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Which venue?", json!({})));
        let run = run_of(&w, last_note(&w.app, &w.room.id).id);
        bill(&w, run, "api");
        assert!(!watch_run(&w.app, &w.mila.id, run, 9999.0));
        assert_eq!(reload(&w).status, "active");
        finish(&w, &w.mila, run, Some(9999.0)); // clears the live figure, which is kept per app address
    }

    #[test]
    fn a_run_past_120_percent_of_the_budget_is_stopped() {
        assert!(!hard_stop(0.0, 3.59, 3.0));
        assert!(hard_stop(0.0, 3.6, 3.0));
        assert!(hard_stop(1.0, 2.6, 3.0));
        assert!(!hard_stop(1.0, 2.5, 3.0));
        assert!(!hard_stop(5.0, 5.0, 0.0), "no budget set means no stop from this rule");
    }

    #[tokio::test]
    async fn the_status_gate() {
        let w = world();
        // The owner pauses: Bots are refused with the owner's reason, no alert (the owner knows).
        let _ = ok(patch(&w, json!({ "status": "paused" })));
        assert_eq!(refused(note(&w, &w.lead, "ask", Some(&w.mila), "Hi", json!({}))).1, "This room is paused: the owner paused it.");
        assert!(alerts(&w.app).is_empty());
        // Pausing a paused room, or resuming an active one, is harmless.
        let _ = ok(patch(&w, json!({ "status": "paused" })));
        let _ = ok(patch(&w, json!({ "status": "active" })));
        let _ = ok(patch(&w, json!({ "status": "active" })));
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Hi", json!({})));
        // A closed room takes nothing, from Bots or the owner, and cannot be edited.
        let _ = ok(patch(&w, json!({ "status": "done" })));
        assert_eq!(refused(note(&w, &w.lead, "ask", Some(&w.mila), "Hi", json!({}))).1, "This room is closed.");
        let e = tell_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "text": "Hello" }))).await;
        assert_eq!(e.err().map(|e| e.0), Some(StatusCode::CONFLICT));
        assert_eq!(refused(patch(&w, json!({ "status": "active" }))).1, "This room is closed.");
        assert!(refused(plan_api(State(w.app.clone()), Json(json!({ "from": w.zed.id, "room": "Nope" }))).await).1.contains("not found"));
    }

    #[tokio::test]
    async fn the_lead_closes_the_room_with_one_chat_message() {
        let w = world();
        assert_eq!(refused(bot_done(&w.app, &json!({ "from": w.mila.id, "room": w.room.id, "summary": "Done." }))).0, StatusCode::FORBIDDEN);
        let long = vec!["word"; 41].join(" ");
        assert!(refused(bot_done(&w.app, &json!({ "from": w.lead.id, "room": w.room.id, "summary": long }))).1.starts_with("Too long: 41 words."));
        assert_eq!(reload(&w).status, "active");
        std::fs::create_dir_all(w.dir.join("out")).unwrap();
        std::fs::write(w.dir.join("out/workshop-plan.md"), "# Workshop plan\n\nBooked.").unwrap();
        let done = |result: &str| bot_done(&w.app, &json!({ "from": w.lead.id, "room": w.room.id, "summary": "The workshop is booked and the slides are ready.", "result": result }));
        ok(done("out/workshop-plan.md"));
        assert_eq!(reload(&w).status, "done");
        let chat = w.app.db.messages(&w.lead.id, 100);
        let m = chat.last().unwrap();
        assert_eq!(m.role, "bot");
        assert_eq!(m.text, "The sprint Workshop launch is done. The workshop is booked and the slides are ready.");
        assert!(w.app.db.bot(&w.lead.id).unwrap().unread);
        // The result is in the Library, tied to that message, and on the sprint.
        let (name, source, mid): (String, String, i64) = w.app.db.with(|c| c.query_row("SELECT name, source, message_id FROM files", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))).unwrap();
        assert_eq!((name.as_str(), source.as_str(), mid), ("workshop-plan.md", "huddle", m.id));
        let v = summary_json(&w.app, &reload(&w));
        assert_eq!((v["result"]["name"].as_str(), v["result"]["summary"].as_str()), (Some("workshop-plan.md"), Some("The workshop is booked and the slides are ready.")));
    }

    #[tokio::test]
    async fn a_room_does_not_close_without_a_result_the_owner_can_open() {
        let w = world();
        let base = json!({ "from": w.lead.id, "room": w.room.id, "summary": "All done." });
        assert!(refused(bot_done(&w.app, &base)).1.starts_with("--result is required"));
        let with = |r: &str| {
            let mut v = base.clone();
            v["result"] = json!(r);
            bot_done(&w.app, &v)
        };
        // A missing file, a file outside the working folder and a file with secrets are refused, and the room stays open.
        assert!(refused(with("nope.md")).1.starts_with("--result:"));
        assert!(refused(with("/etc/passwd")).1.starts_with("--result:"));
        std::fs::write(w.dir.join(".env"), "KEY=1").unwrap();
        assert!(refused(with(".env")).1.starts_with("--result:"));
        assert_eq!(reload(&w).status, "active");
        assert!(summary_json(&w.app, &reload(&w))["result"].is_null());
        assert_eq!(w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM files", [], |r| r.get::<_, i64>(0))).unwrap(), 0);
    }

    // 8. Needs you -----------------------------------------------------------------------------------------

    #[tokio::test]
    async fn a_needs_you_note_posts_a_card_and_the_answer_comes_back_as_a_note() {
        let w = world();
        let out = ok(note(&w, &w.mila, "needs-you", None, "Pay the $200 venue deposit?", json!({ "piece": 1, "options": "Pay|Wait" })));
        assert!(out.starts_with("Asked the owner (note #"), "{out}");
        let n = last_note(&w.app, &w.room.id);
        assert_eq!((n.kind.as_str(), n.to_bot, n.delivered), ("needs_you", None, false));
        // The card is in Mila's chat with the options and the room's name.
        let card = w.app.db.message(n.message_id.unwrap()).unwrap();
        assert_eq!(card.bot_id, w.mila.id);
        let q = card.question.clone().unwrap();
        assert_eq!((q["title"].as_str(), q["options"].clone(), q["room"]["name"].as_str()), (Some("Pay the $200 venue deposit?"), json!(["Pay", "Wait"]), Some("Workshop launch")));
        assert_eq!(piece(&w, 1).state, "needs_you");
        // The waiting list has it, and the room's card list too.
        let waiting: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM waiting WHERE message_id = ? AND status = 'open'", [card.id], |r| r.get(0)).unwrap());
        assert_eq!(waiting, 1);
        let cards = cards_api(State(w.app.clone()), Extension(Caller::User)).await.map_err(|e| e.1).unwrap().0;
        assert_eq!(cards[card.id.to_string()], json!({ "roomId": w.room.id, "name": "Workshop launch", "frees": 1 }));
        let page = room_detail(&w.app, &reload(&w));
        assert_eq!((page["needs"].as_i64(), page["cards"][0]["messageId"].as_i64(), page["cards"][0]["bot"].as_str()), (Some(1), Some(card.id), Some("Mila")));
        // Nobody else was woken by it, and Mila has nothing new either until the owner answers.
        assert_eq!((room_msgs(&w.app, &w.mila).len(), room_msgs(&w.app, &w.noor).len(), room_msgs(&w.app, &w.lead).len()), (0, 0, 1));
        // Slides waits on the venue, so the card frees two pieces.
        ok(bot_piece(&w.app, &json!({ "from": w.noor.id, "room": w.room.id, "action": "set", "n": 2, "state": "waiting", "waitsOn": 1 })));
        let cards = cards_api(State(w.app.clone()), Extension(Caller::User)).await.map_err(|e| e.1).unwrap().0;
        assert_eq!(cards[card.id.to_string()]["frees"], 2);

        // The owner answers the card the way the app does.
        w.app.user_message(&w.mila.id, "Pay", Some((card.id, Some(0))), true).map_err(|e| e.1).unwrap();
        let mila = room_msgs(&w.app, &w.mila);
        assert_eq!(mila.len(), 1);
        assert!(mila[0].text.contains("from the owner to you [Answer], piece #1 \"Venue\": Pay"), "{}", mila[0].text);
        let a = last_note(&w.app, &w.room.id);
        assert_eq!((a.kind.as_str(), a.from_bot, a.to_bot.as_deref(), a.reply_to), ("answer", None, Some(w.mila.id.as_str()), Some(n.id)));
        assert_eq!(piece(&w, 1).state, "working");
        // The card is no longer open, and the answer is not sent twice.
        let cards = cards_api(State(w.app.clone()), Extension(Caller::User)).await.map_err(|e| e.1).unwrap().0;
        assert!(cards.as_object().unwrap().is_empty());
        F.on_card_answered(&w.app, &w.app.db.message(card.id).unwrap(), "Pay");
        assert_eq!(room_msgs(&w.app, &w.mila).len(), 1);
    }

    #[tokio::test]
    async fn the_owner_is_not_asked_the_same_thing_twice() {
        let w = world();
        ok(note(&w, &w.mila, "needs-you", None, "Pay the $200 venue deposit?", json!({ "piece": 1, "options": "Pay|Wait" })));
        // The same words again, and a different question on a piece that still has an open card: both refused.
        assert!(note(&w, &w.mila, "needs-you", None, "pay the $200 venue deposit?", json!({ "piece": 1, "options": "Pay|Wait" })).is_err());
        assert!(note(&w, &w.mila, "needs-you", None, "How many chairs?", json!({ "piece": 1, "options": "10|20" })).is_err());
        // After the owner answers, the same piece and the same words may be asked again.
        let card = w.app.db.message(last_note(&w.app, &w.room.id).message_id.unwrap()).unwrap();
        w.app.user_message(&w.mila.id, "Pay", Some((card.id, Some(0))), true).map_err(|e| e.1).unwrap();
        ok(note(&w, &w.mila, "needs-you", None, "Pay the $200 venue deposit?", json!({ "piece": 1, "options": "Pay|Wait" })));
    }

    #[tokio::test]
    async fn answering_a_needs_you_card_wakes_the_asker_once() {
        let w = world();
        ok(note(&w, &w.mila, "needs-you", None, "Pay the $200 venue deposit?", json!({ "piece": 1, "options": "Pay|Wait" })));
        let card = w.app.db.message(last_note(&w.app, &w.room.id).message_id.unwrap()).unwrap();
        let waking = |w: &World, after: i64| -> (i64, i64) {
            w.app.db.with(|c| {
                let one = |sql: &str| c.query_row(sql, rusqlite::params![w.mila.id, after], |r| r.get::<_, i64>(0)).unwrap();
                (
                    one("SELECT COUNT(*) FROM messages WHERE bot_id = ?1 AND id > ?2 AND role = 'room'"),
                    one("SELECT COUNT(*) FROM messages WHERE bot_id = ?1 AND id > ?2 AND role = 'user' AND status IS NOT 'done'"),
                )
            })
        };
        w.app.user_message(&w.mila.id, "Pay", Some((card.id, Some(0))), true).map_err(|e| e.1).unwrap();
        // One room note wakes the Bot. The option label is only kept in the chat, never queued.
        assert_eq!(waking(&w, card.id), (1, 0));
        let m = w.app.db.message(card.id).unwrap();
        assert_eq!(m.question.unwrap()["picked"], 0);
        // Every other choice card still queues the answer as a plain message.
        let plain = w.app.post_card(&w.mila.id, &json!({ "title": "Pick one", "options": ["Yes", "No"] }));
        w.app.user_message(&w.mila.id, "Yes", Some((plain.id, Some(0))), true).map_err(|e| e.1).unwrap();
        let (rooms, users) = w.app.db.with(|c| {
            let one = |sql: &str| c.query_row(sql, rusqlite::params![w.mila.id, plain.id], |r| r.get::<_, i64>(0)).unwrap();
            (one("SELECT COUNT(*) FROM messages WHERE bot_id = ?1 AND id > ?2 AND role = 'room'"), one("SELECT COUNT(*) FROM messages WHERE bot_id = ?1 AND id > ?2 AND role = 'user' AND text = 'Yes'"))
        });
        assert_eq!((rooms, users), (0, 1));
    }

    #[tokio::test]
    async fn a_room_run_reads_plainly_in_activity() {
        let w = world();
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Which venue is booked?", json!({})));
        let m = room_msgs(&w.app, &w.mila).remove(0);
        crate::features::activity::F.on_run_started(&w.app, &w.mila, &m);
        let line: String = w.app.db.with(|c| c.query_row("SELECT text FROM activity WHERE kind = 'task_started' AND ref = ?", [m.id.to_string()], |r| r.get(0)).unwrap());
        assert_eq!(line, "Room note in Workshop launch");
    }

    #[tokio::test]
    async fn needs_you_has_limits_too() {
        let w = world();
        let long = vec!["word"; 41].join(" ");
        assert!(refused(note(&w, &w.mila, "needs_you", None, &long, json!({}))).1.starts_with("Too long"));
        assert!(refused(note(&w, &w.mila, "needs_you", None, "Pay?", json!({ "options": "A|B|C|D|E" }))).1.starts_with("Use up to 4 options"));
        // Only the piece's owner or the lead marks a piece as needing the owner.
        assert_eq!(refused(note(&w, &w.noor, "needs_you", None, "Pay?", json!({ "piece": 1 }))).0, StatusCode::FORBIDDEN);
        assert_eq!(piece(&w, 1).state, "todo");
        // No card was posted by any refusal. Default options are OK and No.
        assert_eq!(w.app.db.messages(&w.mila.id, 10).len(), 0);
        ok(note(&w, &w.mila, "needs_you", None, "Book it?", json!({})));
        let q = w.app.db.messages(&w.mila.id, 10).pop().unwrap().question.unwrap();
        assert_eq!(q["options"], json!(["OK", "No"]));
    }

    #[tokio::test]
    async fn a_card_posted_during_a_room_run_belongs_to_the_room() {
        let w = world();
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Which venue?", json!({ "piece": 1 })));
        let n = last_note(&w.app, &w.room.id);
        let run = n.message_id.unwrap();
        let card = w.app.post_card(&w.mila.id, &json!({ "title": "Run git push?", "options": ["Approve", "Deny"], "approval": true }));
        assert!(w.app.db.with(|c| card_row(c, card.id)).is_none(), "Mila is not running, so this card is not tagged");
        tag_card(&w.app, &card, Some((run, "user".into())));
        assert!(w.app.db.with(|c| card_row(c, card.id)).is_none(), "only a room run tags it");
        tag_card(&w.app, &card, Some((run, "room".into())));
        let row = w.app.db.with(|c| card_row(c, card.id)).unwrap();
        assert_eq!((row.room_id, row.note_id, row.message_id), (w.room.id.clone(), Some(n.id), card.id));
        let cards = cards_api(State(w.app.clone()), Extension(Caller::User)).await.map_err(|e| e.1).unwrap().0;
        assert_eq!(cards[card.id.to_string()]["name"], "Workshop launch");
        // Answering an approval card is not a Needs you answer: nothing is delivered.
        let before = room_msgs(&w.app, &w.mila).len();
        F.on_card_answered(&w.app, &card, "Approve");
        assert_eq!(room_msgs(&w.app, &w.mila).len(), before);
    }

    // Plan -------------------------------------------------------------------------------------------------

    #[tokio::test]
    async fn pieces_follow_the_rules() {
        let w = world();
        let piece_call = |from: &Bot, v: Value| {
            let mut v = v;
            v["from"] = json!(from.id);
            v["room"] = json!(w.room.id);
            bot_piece(&w.app, &v)
        };
        // Only the lead adds, and only a member can own.
        assert_eq!(refused(piece_call(&w.mila, json!({ "action": "add", "title": "Poster", "owner": "Mila" }))).0, StatusCode::FORBIDDEN);
        assert!(refused(piece_call(&w.lead, json!({ "action": "add", "title": "Poster", "owner": "Zed" }))).1.contains("must be in the room"));
        assert!(refused(piece_call(&w.lead, json!({ "action": "add", "title": "x".repeat(81), "owner": "Mila" }))).1.contains("too long"));
        assert!(refused(piece_call(&w.lead, json!({ "action": "add", "title": "Poster" }))).1.contains("--owner"));
        assert!(refused(piece_call(&w.lead, json!({ "action": "add", "title": "Poster", "owner": "Mila", "after": 9 }))).1.contains("--after"));
        // --after puts it in the middle and the numbers follow the order.
        let out = ok(piece_call(&w.lead, json!({ "action": "add", "title": "Poster", "owner": "Mila", "after": 1 })));
        assert_eq!(out, "Added piece #2: Poster (Mila).");
        let titles: Vec<String> = w.app.db.with(|c| pieces_of(c, &w.room.id)).into_iter().map(|p| format!("{}:{}", p.position, p.title)).collect();
        assert_eq!(titles, vec!["1:Venue", "2:Poster", "3:Slides"]);
        // Mila changes her own pieces, not Noor's.
        assert_eq!(ok(piece_call(&w.mila, json!({ "action": "set", "n": 2, "state": "working" }))), "Piece #2 is now working.");
        assert_eq!(refused(piece_call(&w.mila, json!({ "action": "set", "n": 3, "state": "working" }))).0, StatusCode::FORBIDDEN);
        assert_eq!(ok(piece_call(&w.lead, json!({ "action": "set", "n": 3, "state": "waiting", "waitsOn": 1 }))), "Piece #3 is now waiting on #1.");
        assert!(refused(piece_call(&w.lead, json!({ "action": "set", "n": 3, "state": "waiting", "waitsOn": 3 }))).1.contains("itself"));
        assert!(refused(piece_call(&w.mila, json!({ "action": "set", "n": 1, "state": "needs_you" }))).1.contains("needs-you note"));
        assert!(refused(piece_call(&w.mila, json!({ "action": "set", "n": 1, "state": "stuck" }))).1.contains("must be todo"));
        assert!(refused(piece_call(&w.mila, json!({ "action": "set", "n": 1 }))).1.contains("Nothing to change"));
        // Done through `set` frees what waited on it, and the result is kept.
        ok(piece_call(&w.mila, json!({ "action": "set", "n": 1, "state": "done", "result": "files/venue.md" })));
        assert_eq!((piece(&w, 1).result.as_str(), piece(&w, 3).state.as_str()), ("files/venue.md", "todo"));
        // At most 20 pieces.
        for i in 4..=20 {
            ok(piece_call(&w.lead, json!({ "action": "add", "title": format!("Piece {i}"), "owner": "Noor" })));
        }
        assert_eq!(refused(piece_call(&w.lead, json!({ "action": "add", "title": "One more", "owner": "Noor" }))).1, "A plan has 20 pieces at most.");
        let page = room_detail(&w.app, &reload(&w));
        assert_eq!(page["pieces"].as_array().unwrap().len(), 20);
        assert_eq!(page["pieces"][0]["line"], "Done: files/venue.md");
        assert_eq!(page["stats"]["piecesDone"], 1);
    }

    // Sprint Bots --------------------------------------------------------------------------------------------

    #[tokio::test]
    async fn the_sprint_lead_prompt_says_to_use_existing_bots_first() {
        let w = world();
        let s = F.prompt(&w.app, &w.lead).unwrap();
        assert!(s.contains("Use the Bots that already exist first"), "{s}");
        assert!(s.contains("ONE line saying why no existing Bot fits"), "{s}");
        assert!(s.contains("Sprint Bot"), "{s}");
    }

    #[tokio::test]
    async fn the_owner_keeps_or_lets_go_of_each_sprint_bot() {
        let w = world();
        let id = w.room.id.clone();
        let (mila, noor) = (w.mila.id.clone(), w.noor.id.clone());
        w.app.db.set_bot_sprint(&mila, Some(&id));
        w.app.db.set_bot_sprint(&noor, Some(&id));
        let body = |v: Value| Json(v);
        // Everyone starts pending, and the Sprint page lists them.
        let page = ok(get_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone())).await);
        let states: Vec<(&str, &str)> = page.0["sprintBots"].as_array().unwrap().iter().map(|b| (b["name"].as_str().unwrap(), b["state"].as_str().unwrap())).collect();
        assert_eq!(states, [("Mila", "pending"), ("Noor", "pending")]);
        // Only the owner answers.
        let r = sprint_bots_api(State(w.app.clone()), Extension(Caller::Bot), Path(id.clone()), body(json!({ "keep": [mila] }))).await;
        assert_eq!(r.err().map(|e| e.0), Some(StatusCode::FORBIDDEN));
        let r = bring_back_api(State(w.app.clone()), Extension(Caller::Bot), Path(noor.clone())).await;
        assert_eq!(r.err().map(|e| e.0), Some(StatusCode::FORBIDDEN));
        // A Bot from outside this Sprint, a Bot named twice, and an unknown Sprint are refused; nothing changes.
        let r = sprint_bots_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), body(json!({ "keep": [w.zed.id.clone()] }))).await;
        assert_eq!(r.err().map(|e| e.0), Some(StatusCode::BAD_REQUEST));
        let r = sprint_bots_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), body(json!({ "keep": [mila.clone()], "letGo": [mila.clone()] }))).await;
        assert_eq!(r.err().map(|e| e.0), Some(StatusCode::BAD_REQUEST));
        let r = sprint_bots_api(State(w.app.clone()), Extension(Caller::User), Path("nope".into()), body(json!({}))).await;
        assert_eq!(r.err().map(|e| e.0), Some(StatusCode::NOT_FOUND));
        assert_eq!(w.app.db.bot_sprint(&mila).2, None);
        // Keep Mila, let go of Noor.
        let r = ok(sprint_bots_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), body(json!({ "keep": [mila.clone()], "letGo": [noor.clone()] }))).await);
        let list = r.0["sprintBots"].as_array().unwrap().clone();
        assert_eq!((list[0]["state"].as_str(), list[1]["state"].as_str()), (Some("kept"), Some("let_go")));
        assert!(list[1]["letGoAt"].is_number() && list[1]["bringBackUntil"].is_number());
        assert!(!w.app.db.bot(&mila).unwrap().hidden);
        assert!(w.app.db.bot(&noor).unwrap().hidden, "letting go hides the Bot like the Bot list does");
        let view = w.app.bot_view(&w.app.db.bot(&noor).unwrap());
        assert!(view["letGoAt"].is_number() && view["sprintId"] == json!(id));
        // Each Bot is answered once.
        let r = sprint_bots_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), body(json!({ "letGo": [mila.clone()] }))).await;
        assert_eq!(r.err().map(|e| e.0), Some(StatusCode::CONFLICT));
        // Bring Noor back: shown again, no longer let go.
        let r = ok(bring_back_api(State(w.app.clone()), Extension(Caller::User), Path(noor.clone())).await);
        assert_eq!(r.0["sprintBots"][1]["state"], "kept");
        let b = w.app.db.bot(&noor).unwrap();
        assert!(!b.hidden);
        assert_eq!(w.app.db.bot_sprint(&noor).1, None);
        // A Bot that is not let go can't be brought back.
        let r = bring_back_api(State(w.app.clone()), Extension(Caller::User), Path(noor.clone())).await;
        assert_eq!(r.err().map(|e| e.0), Some(StatusCode::CONFLICT));
    }

    #[tokio::test]
    async fn a_let_go_bot_can_always_be_brought_back() {
        let w = world();
        let id = w.room.id.clone();
        let noor = w.noor.id.clone();
        w.app.db.set_bot_sprint(&noor, Some(&id));
        ok(sprint_bots_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone()), Json(json!({ "letGo": [noor.clone()] }))).await);
        // Let go long ago: still restorable.
        w.app.db.set_sprint_choice(&noor, Some("let_go"), Some(now() - 90 * 24 * 60 * 60 * 1000));
        ok(bring_back_api(State(w.app.clone()), Extension(Caller::User), Path(noor.clone())).await);
        assert!(!w.app.db.bot(&noor).unwrap().hidden);
    }

    // The owner --------------------------------------------------------------------------------------------

    #[tokio::test]
    async fn owner_routes_are_for_the_owner_only() {
        let w = world();
        let denied = |r: Result<Json<Value>, ApiError>| r.err().map(|e| e.0);
        let id = w.room.id.clone();
        assert_eq!(denied(list_api(State(w.app.clone()), Extension(Caller::Bot)).await), Some(StatusCode::FORBIDDEN));
        assert_eq!(denied(get_api(State(w.app.clone()), Extension(Caller::Bot), Path(id.clone())).await), Some(StatusCode::FORBIDDEN));
        assert_eq!(denied(cards_api(State(w.app.clone()), Extension(Caller::Bot)).await), Some(StatusCode::FORBIDDEN));
        assert_eq!(denied(create_api(State(w.app.clone()), Extension(Caller::Bot), Json(json!({}))).await), Some(StatusCode::FORBIDDEN));
        assert_eq!(denied(patch_api(State(w.app.clone()), Extension(Caller::Bot), Path(id.clone()), Json(json!({ "goal": "New" }))).await), Some(StatusCode::FORBIDDEN));
        assert_eq!(denied(tell_api(State(w.app.clone()), Extension(Caller::Bot), Path(id.clone()), Json(json!({ "text": "Hi" }))).await), Some(StatusCode::FORBIDDEN));
        assert_eq!(denied(reopen_api(State(w.app.clone()), Extension(Caller::Bot), Path((id.clone(), 1)), Json(json!({}))).await), Some(StatusCode::FORBIDDEN));
        // Nothing changed: only the owner can edit the goal.
        assert_eq!(reload(&w).goal, "Run the workshop");
        // The list and the page.
        let list = list_api(State(w.app.clone()), Extension(Caller::User)).await.map_err(|e| e.1).unwrap().0;
        let r = &list[0];
        assert_eq!((r["id"].as_str(), r["name"].as_str(), r["status"].as_str(), r["lead"].as_str(), r["needs"].as_i64(), r["working"].as_i64()), (Some(id.as_str()), Some("Workshop launch"), Some("active"), Some(w.lead.id.as_str()), Some(0), Some(0)));
        assert_eq!((r["spent"].as_f64(), r["budget"].as_f64(), r["members"].as_array().unwrap().len()), (Some(0.0), Some(3.0), 3));
        let page = get_api(State(w.app.clone()), Extension(Caller::User), Path(id.clone())).await.map_err(|e| e.1).unwrap().0;
        assert_eq!(page["members"][0]["name"], "Anchor");
        assert_eq!(page["members"][0]["lead"], true);
        assert_eq!(page["members"][1]["ai"], "none");
        assert_eq!(page["pieces"][0]["owner"], "Mila");
        assert_eq!(page["stats"]["notes"], 1);
        assert_eq!(page["notes"][0]["from"], "the owner");
        assert_eq!(page["notes"][0]["to"], "Anchor");
        assert_eq!(get_api(State(w.app.clone()), Extension(Caller::User), Path("nope".into())).await.err().map(|e| e.0), Some(StatusCode::NOT_FOUND));
    }

    #[tokio::test]
    async fn a_project_made_before_the_opening_mark_gets_its_first_note_marked_at_the_next_start() {
        let w = world();
        let id = reload(&w).id.clone();
        // An old-shaped table: the kickoff note exists and carries no mark. A later note with the same words is not the opening.
        w.app.db.with(|c| c.execute("UPDATE room_notes SET opening = 0", []).unwrap());
        assert!(notes(&w.app, &id).iter().all(|n| !n.opening));
        let again = owner_note(&w.app, &id, &w.lead.id, "ask", KICKOFF).ok().map(|p| p.id);
        w.app.db.with(|c| c.execute("UPDATE room_notes SET opening = 0", []).unwrap());
        w.app.db.with(|c| F.migrate(c));
        let marked: Vec<(bool, String)> = notes(&w.app, &id).iter().map(|n| (n.opening, n.text.clone())).collect();
        assert_eq!(marked.iter().filter(|(o, _)| *o).count(), 1, "{marked:?}");
        assert!(marked[0].0 && marked[0].1 == KICKOFF, "the first note is the opening: {marked:?}");
        let _ = again;
        // Running it again changes nothing.
        w.app.db.with(|c| F.migrate(c));
        assert_eq!(notes(&w.app, &id).iter().filter(|n| n.opening).count(), 1);
        // A note the owner wrote in their own words is never marked.
        w.app.db.with(|c| c.execute("UPDATE room_notes SET opening = 0, text = 'Please start with the invitations' WHERE id = (SELECT MIN(id) FROM room_notes)", []).unwrap());
        w.app.db.with(|c| F.migrate(c));
        assert_eq!(notes(&w.app, &id).iter().filter(|n| n.opening).count(), 0);
    }

    #[tokio::test]
    async fn creating_and_editing_a_room_checks_the_limits() {
        let w = world();
        let ids = |names: &[&str]| json!(names.iter().map(|n| w.app.db.bots().into_iter().find(|b| b.name == *n).unwrap().id).collect::<Vec<_>>());
        let create = |v: Value| async { create_api(State(w.app.clone()), Extension(Caller::User), Json(v)).await.map_err(|e| e.1) };
        let base = || json!({ "name": "Launch two", "goal": "Do it again", "members": ids(&["Anchor", "Mila"]), "lead": w.lead.id, "budgetUsd": 5 });
        let with = |k: &str, x: Value| {
            let mut b = base();
            b[k] = x;
            b
        };
        assert!(create(with("budgetUsd", json!(0.005))).await.unwrap_err().contains("$0.01 to $100000"));
        assert!(create(with("budgetUsd", json!(100000.5))).await.unwrap_err().contains("$0.01 to $100000"));
        assert!(create(with("name", json!("n".repeat(61)))).await.unwrap_err().contains("60 characters"));
        assert!(create(with("name", json!(" "))).await.unwrap_err().contains("needs a name"));
        assert!(create(with("goal", json!("g".repeat(201)))).await.unwrap_err().contains("200 characters"));
        assert!(create(with("members", json!([]))).await.unwrap_err().contains("at least one Bot"));
        assert!(create(with("members", json!(["Ghost"]))).await.unwrap_err().contains("No Bot named Ghost"));
        assert!(create(with("lead", json!(w.noor.id))).await.unwrap_err().contains("lead must be one of"));
        assert!(create(with("name", json!("workshop LAUNCH"))).await.unwrap_err().contains("already a sprint named"));
        let nine: Vec<String> = (0..9).map(|i| w.app.db.create_bot(&format!("Extra{i}"), "#fff", "bean", "none", None, false).id).collect();
        assert!(create(with("members", json!(nine))).await.unwrap_err().contains("8 Bots at most"));
        // A good one opens active and the lead gets the kickoff note.
        let page = create(base()).await.unwrap().0;
        assert_eq!((page["status"].as_str(), page["name"].as_str(), page["budget"].as_f64()), (Some("active"), Some("Launch two"), Some(5.0)));
        let kick = room_msgs(&w.app, &w.lead).into_iter().find(|m| m.text.contains("Launch two")).unwrap();
        assert!(kick.text.contains("Room opened. Write the plan: add one piece per job with one owner each (botctl room piece), then send each owner one ask."), "{}", kick.text);
        assert!(kick.text.contains("Plan: none yet."));
        // The first note is marked as the opening, in the note's own data (the page shows the owner a plain line in its place, never this text).
        let opened = notes(&w.app, page["id"].as_str().unwrap());
        assert_eq!(opened.iter().map(|n| n.opening).collect::<Vec<_>>(), vec![true], "only the opening note is marked");
        assert_eq!(page["notes"][0]["opening"], json!(true));
        // The budget defaults to No limit (0), and the lead to the first Bot of the room.
        let page = create(json!({ "name": "Launch three", "goal": "More", "members": ids(&["Mila", "Noor"]) })).await.unwrap().0;
        assert_eq!((page["budget"].as_f64(), page["lead"].as_str()), (Some(0.0), Some(w.mila.id.as_str())));
        // Editing: the same limits.
        assert!(refused(patch(&w, json!({ "budgetUsd": 0.001 }))).1.contains("$0.01 to $100000"));
        assert!(refused(patch(&w, json!({ "lead": "Zed" }))).1.contains("lead must be one of"));
        assert!(refused(patch(&w, json!({ "status": "gone" }))).1.contains("active, paused or done"));
        assert!(refused(patch(&w, json!({ "noteCap": 0 }))).1.contains("note limit"));
        assert!(refused(patch(&w, json!({ "name": "Launch two" }))).1.contains("already a room named"));
        assert_eq!(reload(&w).name, "Workshop launch");
    }

    #[tokio::test]
    async fn changing_the_goal_tells_the_lead_and_removing_a_bot_hands_its_pieces_to_the_lead() {
        let w = world();
        let lead_before = room_msgs(&w.app, &w.lead).len();
        let page = ok(patch(&w, json!({ "goal": "Run two workshops", "name": "Workshops" }))).0;
        assert_eq!((page["goal"].as_str(), page["name"].as_str()), (Some("Run two workshops"), Some("Workshops")));
        let msgs = room_msgs(&w.app, &w.lead);
        assert_eq!(msgs.len(), lead_before + 1);
        assert!(msgs.last().unwrap().text.contains("from the owner to you [Ask]: The owner changed the goal. New goal: Run two workshops"), "{}", msgs.last().unwrap().text);
        // A change that is not the goal sends nothing.
        let _ = ok(patch(&w, json!({ "name": "Workshops 2" })));
        assert_eq!(room_msgs(&w.app, &w.lead).len(), lead_before + 1);
        // Noor leaves: her piece goes to the lead. She is out of the room for good.
        let ids = json!([w.lead.id, w.mila.id]);
        let page = ok(patch(&w, json!({ "members": ids }))).0;
        assert_eq!(page["members"].as_array().unwrap().len(), 2);
        assert_eq!(page["pieces"][1]["owner"], "Anchor");
        assert_eq!(refused(note(&w, &w.noor, "ask", Some(&w.mila), "Hi", json!({}))).0, StatusCode::FORBIDDEN);
        assert_eq!(refused(note(&w, &w.lead, "ask", Some(&w.noor), "Hi", json!({}))).1, "That Bot is not in this room.");
    }

    #[tokio::test]
    async fn the_owner_can_reopen_a_decision() {
        let w = world();
        ok(note(&w, &w.lead, "decision", None, "Venue A.", json!({})));
        let d: i64 = w.app.db.with(|c| c.query_row("SELECT id FROM room_decisions", [], |r| r.get(0)).unwrap());
        let before = room_msgs(&w.app, &w.lead).len();
        let r = reopen_api(State(w.app.clone()), Extension(Caller::User), Path((w.room.id.clone(), d)), Json(json!({ "reason": "It is too far from the station." }))).await;
        assert!(r.is_ok());
        let msgs = room_msgs(&w.app, &w.lead);
        assert_eq!(msgs.len(), before + 1);
        assert!(msgs.last().unwrap().text.contains("from the owner to you [Ask]: Reopened by the owner: Venue A.. It is too far from the station."), "{}", msgs.last().unwrap().text);
        assert!(room_detail(&w.app, &reload(&w))["decisions"][0]["reopenedAt"].is_number());
        assert_eq!(reopen_api(State(w.app.clone()), Extension(Caller::User), Path((w.room.id.clone(), 999)), Json(json!({}))).await.err().map(|e| e.0), Some(StatusCode::NOT_FOUND));
    }

    // Hooks ------------------------------------------------------------------------------------------------

    #[tokio::test]
    async fn room_runs_are_quiet_and_the_prompt_section_is_short() {
        let w = world();
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Which venue?", json!({})));
        let room_msg = room_msgs(&w.app, &w.mila).pop().unwrap();
        assert!(F.hold_replies(&w.app, &room_msg));
        let user = w.app.db.add_message(&w.mila.id, "user", "Hi", None, false, Some("queued"));
        assert!(!F.hold_replies(&w.app, &user));
        // Members of an active room get the section. Others do not.
        let section = F.prompt(&w.app, &w.mila).unwrap();
        assert!(section.starts_with("## Sprints\n") && section.contains("Workshop launch"));
        for word in ["ask", "answer", "proposal", "objection", "decision", "done", "needs-you", "40 words", "Silence is agreement", "room plan", "room note", "room piece", "room done"] {
            assert!(section.contains(word), "missing {word}");
        }
        assert!(section.split_whitespace().count() < 120, "{} words", section.split_whitespace().count());
        assert!(!section.contains("room propose"), "only the primary Bot proposes rooms");
        assert!(F.prompt(&w.app, &w.zed).is_none());
        // The primary Bot also learns to propose a room, in or out of one.
        let lead = F.prompt(&w.app, &w.lead).unwrap();
        assert!(lead.contains("room propose") && lead.contains("Workshop launch") && lead.contains("--result"));
        assert!(!section.contains("--result"), "only the lead learns how to close");
        // A paused room has no section. The primary Bot keeps its one line.
        let _ = ok(patch(&w, json!({ "status": "paused" })));
        assert!(F.prompt(&w.app, &w.mila).is_none());
        let lead = F.prompt(&w.app, &w.lead).unwrap();
        assert!(lead.contains("room propose") && !lead.contains("Workshop launch"));
    }

    // Proposing a room -------------------------------------------------------------------------------------

    fn proposal_body(w: &World, from: &Bot) -> Value {
        json!({
            "from": from.id, "name": "Autumn fair", "goal": "Run the autumn fair stall", "members": "Mila, Noor", "budget": 4,
            "plan": "# the plan\nBook the stall | Mila\n- Print the posters | Noor\nCount the cash\n",
        })
        .as_object()
        .map(|o| {
            let _ = w;
            Value::Object(o.clone())
        })
        .unwrap()
    }

    async fn latest_card(app: &Arc<App>, bot: &Bot) -> Message {
        for _ in 0..200 {
            if let Some(m) = app.db.messages(&bot.id, 50).into_iter().rev().find(|m| m.question.is_some() && !m.question.as_ref().unwrap()["picked"].is_number()) {
                return m;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("no card");
    }

    #[tokio::test]
    async fn propose_opens_the_room_when_the_owner_approves() {
        let w = world();
        let app = w.app.clone();
        let body = proposal_body(&w, &w.lead);
        let handle = tokio::spawn(propose_api(State(app.clone()), Json(body)));
        let card = latest_card(&app, &w.lead).await;
        let q = card.question.clone().unwrap();
        assert_eq!(q["title"], "Start a project: Autumn fair");
        assert_eq!(q["approval"], true);
        let detail = q["detail"].as_str().unwrap();
        for part in ["Goal: Run the autumn fair stall", "Bots: Anchor, Mila, Noor (lead: Anchor)", "Budget: $4.00", "1. Book the stall (Mila)", "2. Print the posters (Noor)", "3. Count the cash (Anchor)"] {
            assert!(detail.contains(part), "missing {part}: {detail}");
        }
        // Nothing exists until the owner says yes.
        assert!(app.db.with(|c| c.query_row::<i64, _, _>("SELECT COUNT(*) FROM rooms WHERE name = 'Autumn fair'", [], |r| r.get(0)).unwrap()) == 0);
        app.user_message(&w.lead.id, "Approve", Some((card.id, Some(0))), true).map_err(|e| e.1).unwrap();
        let out = handle.await.unwrap().map_err(|e| e.1).unwrap();
        assert!(out.starts_with("The owner approved. The room Autumn fair is open and you lead it."), "{out}");
        let room = find_room(&app, "autumn fair", Some(&w.lead.id)).map_err(|e| e.1).unwrap();
        assert_eq!((room.status.as_str(), room.lead.as_str(), room.budget, room.note_cap), ("active", w.lead.id.as_str(), 4.0, 150));
        let pieces = app.db.with(|c| pieces_of(c, &room.id));
        assert_eq!(pieces.iter().map(|p| (p.title.as_str(), bot_name(&app, &p.owner))).collect::<Vec<_>>(), vec![("Book the stall", "Mila".to_string()), ("Print the posters", "Noor".to_string()), ("Count the cash", "Anchor".to_string())]);
        // The proposing Bot got the kickoff note, and nobody else was woken.
        let kick: Vec<Message> = room_msgs(&app, &w.lead).into_iter().filter(|m| m.text.contains("Autumn fair")).collect();
        assert_eq!(kick.len(), 1);
        assert!(kick[0].text.contains("Room opened. Write the plan"), "{}", kick[0].text);
        assert_eq!((room_msgs(&app, &w.mila).len(), room_msgs(&app, &w.noor).len()), (0, 0));
        // The first room is untouched.
        assert_eq!(app.db.with(|c| member_ids(c, &w.room.id)).len(), 3);
    }

    #[tokio::test]
    async fn propose_creates_nothing_when_the_owner_says_no() {
        let w = world();
        let app = w.app.clone();
        let handle = tokio::spawn(propose_api(State(app.clone()), Json(proposal_body(&w, &w.lead))));
        let card = latest_card(&app, &w.lead).await;
        app.user_message(&w.lead.id, "Deny", Some((card.id, Some(1))), true).map_err(|e| e.1).unwrap();
        let out = handle.await.unwrap().map_err(|e| e.1).unwrap();
        assert!(out.starts_with("The owner said no, so no room was opened."), "{out}");
        assert_eq!(app.db.with(|c| c.query_row::<i64, _, _>("SELECT COUNT(*) FROM rooms", [], |r| r.get(0)).unwrap()), 1, "only the first room exists");
        assert_eq!(app.db.with(|c| c.query_row::<i64, _, _>("SELECT COUNT(*) FROM room_pieces WHERE room_id != ?", [&w.room.id], |r| r.get(0)).unwrap()), 0);
    }

    #[tokio::test]
    async fn only_the_primary_bot_proposes_and_a_bad_proposal_posts_no_card() {
        let w = world();
        let app = w.app.clone();
        let denied = propose_api(State(app.clone()), Json(proposal_body(&w, &w.mila))).await;
        assert_eq!(denied.err().map(|e| e.0), Some(StatusCode::FORBIDDEN));
        let bad_ones = [
            ("budget", json!(0.005), "$0.01 to $100000"),
            ("budget", json!("lots"), "must be a number"),
            ("members", json!("Mila, Ghost"), "No Bot named Ghost"),
            ("name", json!("Workshop launch"), "already a room named"),
            ("plan", json!("Book | Ghost"), "not one of the room's Bots"),
            ("plan", json!("Book | Zed"), "not one of the room's Bots"),
        ];
        for (k, x, want) in bad_ones {
            let mut b = proposal_body(&w, &w.lead);
            b[k] = x;
            let e = propose_api(State(app.clone()), Json(b)).await;
            let msg = e.err().map(|e| e.1).unwrap_or_default();
            assert!(msg.contains(want), "{k}: {msg}");
        }
        assert!(app.db.messages(&w.lead.id, 50).iter().all(|m| m.question.is_none()), "no approval card for a proposal that is refused");
        let long_plan = (1..=21).map(|i| format!("Piece {i} | Mila")).collect::<Vec<_>>().join("\n");
        let mut b = proposal_body(&w, &w.lead);
        b["plan"] = json!(long_plan);
        assert!(propose_api(State(app.clone()), Json(b)).await.err().map(|e| e.1).unwrap_or_default().contains("20 pieces at most"));
    }

    // Run and queue side --------------------------------------------------------------------------------

    /// Lets the Bots' queue tasks run (the harness is "none": a message that runs says so in a bubble).
    async fn settle() {
        for _ in 0..30 {
            tokio::task::yield_now().await;
        }
    }
    fn owner_message(w: &World, bot: &Bot, text: &str) -> Message {
        let m = w.app.db.add_message(&bot.id, "user", text, None, false, Some("queued"));
        w.app.enqueue(m.clone());
        m
    }
    fn second_room(w: &World) -> Room {
        let f = Fields { name: "Other room".into(), goal: "Another goal".into(), members: vec![w.lead.id.clone(), w.mila.id.clone()], lead: w.lead.id.clone(), budget: 3.0 };
        let room = create_room(&w.app, f, &[]);
        w.app.take_queued(&w.lead.id, run_of_kickoff(&w.app, &room, &w.lead));
        room
    }
    /// The kickoff message of a room (it waits in the lead's queue).
    fn run_of_kickoff(app: &App, room: &Room, lead: &Bot) -> i64 {
        app.db.with(|c| c.query_row("SELECT message_id FROM room_notes WHERE room_id = ? AND to_bot = ? ORDER BY id LIMIT 1", params![room.id, lead.id], |r| r.get(0)).unwrap())
    }
    fn ask_in(w: &World, room: &Room, text: &str) -> i64 {
        ok(bot_note(&w.app, &json!({ "from": w.lead.id, "room": room.id, "type": "ask", "to": "Mila", "text": text })));
        run_of(w, last_note(&w.app, &room.id).id)
    }
    fn bot_texts(app: &App, bot: &Bot) -> Vec<String> {
        app.db.messages(&bot.id, 1000).into_iter().filter(|m| m.role == "bot").map(|m| m.text).collect()
    }

    #[tokio::test]
    async fn pausing_takes_out_only_that_rooms_queued_notes_and_resume_sends_them_once() {
        let w = world();
        let other = second_room(&w);
        let owner = owner_message(&w, &w.mila, "what is 2+2?");
        let a = ask_in(&w, &w.room, "Which venue is booked?");
        let b = ask_in(&w, &other, "Any news?");
        assert_eq!(w.app.queued_ids(&w.mila.id), [owner.id, a, b]);
        let _ = ok(patch(&w, json!({ "status": "paused" })));
        // The owner's message and the other room's note stay. This room's note is out of the queue and not delivered.
        assert_eq!(w.app.queued_ids(&w.mila.id), [owner.id, b]);
        let n = notes(&w.app, &w.room.id).into_iter().find(|n| n.message_id == Some(a)).unwrap();
        assert!(!n.delivered);
        assert_eq!(w.app.db.message(a).unwrap().status.as_deref(), Some("paused"));
        assert!(notes(&w.app, &other.id).iter().filter(|n| n.to_bot.is_some()).all(|n| n.delivered));
        // Nothing was said in Mila's chat: no "Stopped." line, no unread mark.
        assert!(bot_texts(&w.app, &w.mila).is_empty());
        assert!(!w.app.db.bot(&w.mila.id).unwrap().unread);
        // Resuming sends the same message once.
        let _ = ok(patch(&w, json!({ "status": "active" })));
        assert_eq!(w.app.queued_ids(&w.mila.id), [owner.id, b, a]);
        assert_eq!(room_msgs(&w.app, &w.mila).iter().filter(|m| m.id == a).count(), 1);
        let _ = ok(patch(&w, json!({ "status": "paused" })));
        let _ = ok(patch(&w, json!({ "status": "active" })));
        assert_eq!(w.app.queued_ids(&w.mila.id), [owner.id, b, a]);
        assert_eq!(room_msgs(&w.app, &w.mila).len(), 2);
    }

    #[tokio::test]
    async fn closing_a_room_takes_its_queued_notes_out_too() {
        let w = world();
        let owner = owner_message(&w, &w.mila, "hello");
        let a = ask_in(&w, &w.room, "Which venue?");
        assert_eq!(w.app.queued_ids(&w.mila.id), [owner.id, a]);
        let _ = ok(patch(&w, json!({ "status": "done" })));
        assert_eq!(w.app.queued_ids(&w.mila.id), [owner.id]);
        settle().await;
        // The closed room's note never runs: the owner's message did (the harness is "none", so it says so).
        assert_eq!(bot_texts(&w.app, &w.mila).len(), 1);
    }

    #[tokio::test]
    async fn a_note_queued_before_the_pause_does_not_run_after_it() {
        let w = world();
        let a = ask_in(&w, &w.room, "Which venue?");
        // The pause lands without the queue being touched: the run-start check must still stop it.
        w.app.db.with(|c| c.execute("UPDATE rooms SET status = 'paused', stop_reason = 'owner' WHERE id = ?", [&w.room.id]).unwrap());
        settle().await;
        assert!(bot_texts(&w.app, &w.mila).is_empty(), "the note ran");
        assert_eq!(w.app.db.message(a).unwrap().status.as_deref(), Some("paused"));
        assert!(!notes(&w.app, &w.room.id).into_iter().find(|n| n.message_id == Some(a)).unwrap().delivered);
        // Control: an active room's note does run.
        w.app.db.with(|c| c.execute("UPDATE rooms SET status = 'active', stop_reason = '' WHERE id = ?", [&w.room.id]).unwrap());
        deliver_held(&w.app, &w.room.id);
        settle().await;
        assert_eq!(bot_texts(&w.app, &w.mila).len(), 1, "an active room's note should run");
        assert_eq!(w.app.db.message(a).unwrap().status.as_deref(), Some("done"));
    }

    #[tokio::test]
    async fn a_room_that_spent_its_budget_pauses_before_the_next_run_with_one_alert() {
        let w = world();
        let a = ask_in(&w, &w.room, "One");
        let b = ask_in(&w, &w.room, "Two");
        w.app.db.with(|c| c.execute("UPDATE rooms SET spent_usd = 3.0 WHERE id = ?", [&w.room.id]).unwrap());
        settle().await;
        assert!(bot_texts(&w.app, &w.mila).is_empty(), "a run started over budget");
        let room = reload(&w);
        assert_eq!((room.status.as_str(), room.stop_reason.as_str()), ("paused", "budget"));
        assert_eq!(alerts(&w.app).len(), 1);
        for id in [a, b] {
            assert_eq!(w.app.db.message(id).unwrap().status.as_deref(), Some("paused"));
        }
        // More work that arrives is refused or kept, and no second alert is made.
        assert!(refused(note(&w, &w.lead, "ask", Some(&w.mila), "Three", json!({}))).1.contains("paused"));
        assert_eq!(alerts(&w.app).len(), 1);
    }

    #[tokio::test]
    async fn the_120_percent_stop_stops_only_that_run_and_only_counts_this_room() {
        let w = world();
        let other = second_room(&w);
        let a = ask_in(&w, &w.room, "Which venue?");
        w.app.take_queued(&w.mila.id, a);
        let owner = owner_message(&w, &w.mila, "what is 2+2?");
        let b = ask_in(&w, &other, "Any news?");
        let rx = w.app.fake_run(&w.mila.id, a, "room", true);
        // A big live run of another room does not count against this one.
        let noor_run = ask_in(&w, &other, "Noor?");
        w.app.take_queued(&w.mila.id, noor_run);
        assert!(!watch_run(&w.app, &w.mila.id, a, 1.0));
        assert!(!hard_stop(0.0, live_cost(&w.app, &other.id), 3.0));
        w.app.db.with(|c| c.execute("UPDATE rooms SET spent_usd = 3.0 WHERE id = ?", [&w.room.id]).unwrap());
        // 3.0 spent + 1.0 live + 0.7 more is over 120% of 3.0.
        assert!(watch_run(&w.app, &w.mila.id, a, 0.7));
        assert_eq!(*rx.borrow(), Some("room"));
        assert_eq!(reload(&w).status, "paused");
        // The owner's message and the other room's note are still queued, and nothing was said in the chat.
        assert_eq!(w.app.queued_ids(&w.mila.id), [owner.id, b]);
        assert!(bot_texts(&w.app, &w.mila).is_empty());
        assert!(!w.app.db.bot(&w.mila.id).unwrap().unread);
        assert_eq!(reload_room(&w, &other).status, "active");
        // A run of another message is not stopped by the room's budget.
        let rx2 = w.app.fake_run(&w.mila.id, owner.id, "user", false);
        assert!(!w.app.stop_run(&w.mila.id, a, "room"));
        assert_eq!(*rx2.borrow(), None);
    }
    fn reload_room(w: &World, r: &Room) -> Room {
        w.app.db.with(|c| get_room(c, &r.id)).unwrap()
    }

    #[tokio::test]
    async fn live_costs_of_all_this_rooms_runs_add_up() {
        let w = world();
        let a = ask_in(&w, &w.room, "One");
        let b = ask_in(&w, &w.room, "Two");
        w.app.take_queued(&w.mila.id, a);
        let _ = w.app.fake_run(&w.mila.id, a, "room", true);
        assert!(!watch_run(&w.app, &w.mila.id, a, 1.7));
        // The second Bot's run adds its own: together they pass 120% of 3.0.
        let ask = ok(bot_note(&w.app, &json!({ "from": w.lead.id, "room": w.room.id, "type": "ask", "to": "Noor", "text": "Slides?" })));
        assert!(ask.starts_with("Sent note"));
        let c = run_of(&w, last_note(&w.app, &w.room.id).id);
        let _ = w.app.fake_run(&w.noor.id, c, "room", true);
        assert!(watch_run(&w.app, &w.noor.id, c, 1.9));
        let _ = b;
    }

    #[tokio::test]
    async fn a_stopped_run_is_not_a_bubble_and_an_error_of_a_room_run_is_held() {
        let w = world();
        let before = w.app.db.messages(&w.mila.id, 100).len();
        // A room run: its error is held (not a bubble, no unread).
        let _rx = w.app.fake_run(&w.mila.id, 1, "room", true);
        w.app.say(&w.mila.id, "I hit the 30 minute limit for one task and stopped.", true);
        let m = w.app.db.messages(&w.mila.id, 100).pop().unwrap();
        assert_eq!(serde_json::to_value(&m).unwrap()["held"], true);
        assert!(!w.app.db.bot(&w.mila.id).unwrap().unread);
        // The owner's own run: its error still shows and marks the chat unread.
        let _rx = w.app.fake_run(&w.noor.id, 2, "user", false);
        w.app.say(&w.noor.id, "I hit the 30 minute limit for one task and stopped.", true);
        let m = w.app.db.messages(&w.noor.id, 100).pop().unwrap();
        assert!(serde_json::to_value(&m).unwrap().get("held").is_none());
        assert!(w.app.db.bot(&w.noor.id).unwrap().unread);
        // A quiet-hours routine keeps showing its errors (only room runs changed).
        let _rx = w.app.fake_run(&w.lead.id, 3, "routine", true);
        w.app.say(&w.lead.id, "Stopped.", true);
        assert!(w.app.db.bot(&w.lead.id).unwrap().unread);
        assert_eq!(w.app.db.messages(&w.mila.id, 100).len(), before + 1);
    }

    #[tokio::test]
    async fn after_a_restart_a_cut_off_room_run_is_reported_quietly() {
        let w = world();
        let m = w.app.db.add_message(&w.mila.id, "room", "(Room)", None, false, Some("running"));
        let u = w.app.db.add_message(&w.noor.id, "user", "hi", None, false, Some("running"));
        w.app.recover();
        assert!(!w.app.db.bot(&w.mila.id).unwrap().unread);
        let last = w.app.db.messages(&w.mila.id, 100).pop().unwrap();
        assert_eq!((last.role.as_str(), serde_json::to_value(&last).unwrap()["held"].clone()), ("bot", json!(true)));
        // The owner's own cut-off message is still reported as before.
        assert!(w.app.db.bot(&w.noor.id).unwrap().unread);
        let _ = (m, u);
    }

    #[tokio::test]
    async fn lead_only_actions_need_a_bot_that_is_working_on_this_room() {
        let w = world();
        let strict = |v: Value| bot_note_in(&w.app, &v, true);
        let decision = json!({ "from": w.lead.id, "room": w.room.id, "type": "decision", "text": "Venue A." });
        let idle = refused(strict(decision.clone()));
        assert_eq!(idle.0, StatusCode::FORBIDDEN);
        assert_eq!(idle.1, "Only a Bot that is working on this room, or on a message from the owner, can do this.");
        assert!(refused(bot_piece_in(&w.app, &json!({ "from": w.lead.id, "room": w.room.id, "action": "add", "title": "X", "owner": "Mila" }), true)).1.starts_with("Only a Bot that is working"));
        assert!(refused(bot_done_in(&w.app, &json!({ "from": w.lead.id, "room": w.room.id, "summary": "Done." }), true)).1.starts_with("Only a Bot that is working"));
        // Another Bot cannot speak as the lead either: Mila works on her own message, the lead is idle.
        let _ = w.app.fake_run(&w.mila.id, 77, "user", false);
        assert!(refused(strict(decision.clone())).1.starts_with("Only a Bot that is working"));
        // Plain notes are not blocked when idle.
        ok(strict(json!({ "from": w.lead.id, "room": w.room.id, "type": "ask", "to": "Mila", "text": "Hi" })));
        // The lead is working on a message from the owner.
        let _ = w.app.fake_run(&w.lead.id, 5, "user", false);
        ok(strict(decision.clone()));
        // ... or on a note of this room, but not on a note of another room, or on a routine.
        let kickoff = run_of_kickoff(&w.app, &w.room, &w.lead);
        let _ = w.app.fake_run(&w.lead.id, kickoff, "room", true);
        ok(strict(decision.clone()));
        let other = second_room(&w);
        let other_msg = ask_in(&w, &other, "x");
        let _ = w.app.fake_run(&w.lead.id, other_msg, "room", true);
        assert!(refused(strict(decision.clone())).1.starts_with("Only a Bot that is working"));
        let _ = w.app.fake_run(&w.lead.id, 6, "routine", false);
        assert!(refused(strict(decision)).1.starts_with("Only a Bot that is working"));
    }

    #[tokio::test]
    async fn a_typed_answer_to_a_needs_you_card_is_the_rooms_answer() {
        let w = world();
        ok(note(&w, &w.mila, "needs-you", None, "Which date for the venue?", json!({ "piece": 1, "options": "Friday|Saturday" })));
        let n = last_note(&w.app, &w.room.id);
        let card = w.app.db.message(n.message_id.unwrap()).unwrap();
        // A Bot with the Bot token cannot answer for the owner.
        assert_eq!(w.app.user_message(&w.mila.id, "Friday", Some((card.id, None)), false).err().unwrap().0, 403);
        let m = w.app.user_message(&w.mila.id, "Friday the 4th please", Some((card.id, None)), true).map_err(|e| e.1).unwrap();
        assert_eq!(m.text, "Friday the 4th please");
        // The card is answered, the piece works again, the Today item is closed, the room list is empty.
        let q = w.app.db.message(card.id).unwrap().question.unwrap();
        assert!(q["picked"].is_number());
        assert_eq!(q["answer"], "Friday the 4th please");
        assert_eq!(piece(&w, 1).state, "working");
        let open: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM waiting WHERE message_id = ? AND status = 'open'", [card.id], |r| r.get(0)).unwrap());
        assert_eq!(open, 0);
        assert!(cards_api(State(w.app.clone()), Extension(Caller::User)).await.map_err(|e| e.1).unwrap().0.as_object().unwrap().is_empty());
        // One wake: one room note to Mila, from the owner, and no plain message queued.
        let msgs = room_msgs(&w.app, &w.mila);
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].text.contains("[Answer]") && msgs[0].text.contains("Friday the 4th please"), "{}", msgs[0].text);
        let queued_plain = w.app.db.messages(&w.mila.id, 100).into_iter().filter(|m| m.role == "user" && m.status.as_deref() != Some("done")).count();
        assert_eq!(queued_plain, 0);
        // A second answer is refused.
        assert_eq!(w.app.user_message(&w.mila.id, "Saturday", Some((card.id, Some(1))), true).err().unwrap().0, 409);
        assert_eq!(room_msgs(&w.app, &w.mila).len(), 1);
    }

    #[tokio::test]
    async fn zero_width_characters_do_not_join_words() {
        for z in ['\u{200B}', '\u{200C}', '\u{200D}', '\u{2060}', '\u{FEFF}', '\u{00AD}', '\u{200E}'] {
            assert_eq!(count_words(&format!("a{z}b")), 2, "U+{:04X}", z as u32);
            let long = vec!["word"; 41].join(&z.to_string());
            assert_eq!(count_words(&long), 41);
        }
        assert_eq!(count_words("one  two\u{00A0}three\u{3000}four\nfive"), 5);
        let w = world();
        let long = vec!["word"; 41].join("\u{2060}");
        assert!(refused(note(&w, &w.lead, "ask", Some(&w.mila), &long, json!({}))).1.starts_with("Too long: 41 words."));
        let ok40 = vec!["word"; 40].join("\u{200B}");
        ok(note(&w, &w.lead, "ask", Some(&w.mila), &ok40, json!({})));
    }

    #[tokio::test]
    async fn one_answer_per_ask_no_repeated_proposals_and_a_file_is_one_short_line() {
        let w = world();
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Which venue?", json!({})));
        let ask = last_note(&w.app, &w.room.id).id;
        ok(note(&w, &w.mila, "answer", None, "Venue A.", json!({ "re": ask })));
        let again = refused(note(&w, &w.mila, "answer", None, "Venue B.", json!({ "re": ask })));
        assert_eq!(again.1, format!("Note #{ask} already has an answer."));
        // The same proposal again, while the first is open, is refused. After a decision it is allowed.
        ok(note(&w, &w.mila, "proposal", Some(&w.noor), "Use venue A.", json!({})));
        assert_eq!(refused(note(&w, &w.mila, "proposal", Some(&w.noor), "use venue a.", json!({}))).1, "That proposal is already open. Wait for an answer, or decide it.");
        let prop = last_note(&w.app, &w.room.id).id;
        ok(note(&w, &w.lead, "decision", None, "Venue A.", json!({ "re": prop })));
        ok(note(&w, &w.mila, "proposal", Some(&w.noor), "Use venue A.", json!({})));
        // --file: one line, at most 200 characters.
        let ok200 = "f".repeat(200);
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "See the file.", json!({ "file": ok200 })));
        assert!(refused(note(&w, &w.lead, "ask", Some(&w.mila), "See the file.", json!({ "file": "f".repeat(201) }))).1.contains("too long"));
        assert_eq!(refused(note(&w, &w.lead, "ask", Some(&w.mila), "See the file.", json!({ "file": "notes.md\nPay the venue now" }))).1, "The file must be one line: a path.");
    }

    #[tokio::test]
    async fn a_card_closed_or_parked_on_today_shows_so_in_the_room() {
        let w = world();
        ok(note(&w, &w.mila, "needs-you", None, "Pay the deposit?", json!({ "piece": 1 })));
        let card = w.app.db.message(last_note(&w.app, &w.room.id).message_id.unwrap()).unwrap();
        let page = room_detail(&w.app, &reload(&w));
        assert_eq!((page["needs"].as_i64(), page["pieces"][0]["line"].as_str(), page["cards"].as_array().unwrap().len()), (Some(1), Some("Needs you"), 1));
        // Parked on Today.
        w.app.db.with(|c| c.execute("UPDATE waiting SET status = 'parked' WHERE message_id = ?", [card.id]).unwrap());
        let page = room_detail(&w.app, &reload(&w));
        assert_eq!((page["needs"].as_i64(), page["pieces"][0]["line"].as_str(), page["cards"][0]["parked"].as_bool(), page["pieces"][0]["parked"].as_bool()), (Some(0), Some("Parked"), Some(true), Some(true)));
        let cards = cards_api(State(w.app.clone()), Extension(Caller::User)).await.map_err(|e| e.1).unwrap().0;
        assert_eq!(cards[card.id.to_string()]["parked"], true);
        // Closed on Today without an answer.
        w.app.db.with(|c| c.execute("UPDATE waiting SET status = 'done' WHERE message_id = ?", [card.id]).unwrap());
        let page = room_detail(&w.app, &reload(&w));
        assert_eq!((page["needs"].as_i64(), page["pieces"][0]["line"].as_str(), page["cards"].as_array().unwrap().len()), (Some(0), Some("Working"), 0));
        assert!(cards_api(State(w.app.clone()), Extension(Caller::User)).await.map_err(|e| e.1).unwrap().0.as_object().unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_plan_refuses_circular_waits() {
        let w = world();
        ok(bot_piece(&w.app, &json!({ "from": w.lead.id, "room": w.room.id, "action": "add", "title": "Catering", "owner": "Mila" })));
        let set = |n: i64, on: i64| bot_piece(&w.app, &json!({ "from": w.lead.id, "room": w.room.id, "action": "set", "n": n, "state": "waiting", "waitsOn": on }));
        ok(set(1, 2));
        ok(set(2, 3));
        assert_eq!(refused(set(3, 1)).1, "That would make a circle: #1 already waits on #3.");
        assert!(refused(set(2, 1)).1.starts_with("That would make a circle"));
        // A chain that is not a circle is fine.
        ok(set(1, 3));
    }

    #[tokio::test]
    async fn a_note_to_a_deleted_bot_is_refused_instead_of_reported_as_sent() {
        let w = world();
        w.app.db.delete_bot(&w.noor.id);
        assert_eq!(refused(note(&w, &w.lead, "ask", Some(&w.noor), "Slides?", json!({}))).1, "No Bot named Noor.");
        let by_id = bot_note(&w.app, &json!({ "from": w.lead.id, "room": w.room.id, "type": "ask", "to": w.noor.id, "text": "Slides?" }));
        assert!(by_id.is_err());
        // A piece owner's done goes to the lead: a deleted lead is told plainly.
        w.app.db.delete_bot(&w.lead.id);
        let r = refused(note(&w, &w.mila, "done", None, "Venue is booked.", json!({ "piece": 1 })));
        assert_eq!(r.1, "That Bot no longer exists. Tell the owner.");
        assert_eq!(notes(&w.app, &w.room.id).iter().filter(|n| n.kind == "done").count(), 0);
    }

    #[tokio::test]
    async fn a_room_run_sends_the_room_event_when_it_starts() {
        let w = world();
        let a = ask_in_sync(&w);
        let mut rx = w.app.tx.subscribe();
        let m = w.app.db.message(a).unwrap();
        F.on_run_started(&w.app, &w.mila, &m);
        let ev: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!((ev["type"].as_str(), ev["roomId"].as_str()), (Some("room"), Some(w.room.id.as_str())));
    }
    fn ask_in_sync(w: &World) -> i64 {
        ok(bot_note(&w.app, &json!({ "from": w.lead.id, "room": w.room.id, "type": "ask", "to": "Mila", "text": "Hi" })));
        run_of(w, last_note(&w.app, &w.room.id).id)
    }

    // Jobs (docs/jobs-contract.md, A1) ------------------------------------------------------------------------

    fn set_piece(w: &World, n: i64, state: &str, waits: Option<i64>, result: &str) {
        let waits_id = waits.map(|x| piece(w, x).id);
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = ?, waits_on = ?, result = ? WHERE room_id = ? AND position = ?", params![state, waits_id, result, w.room.id, n]).unwrap());
    }
    fn job_of(w: &World, n: i64) -> Value {
        room_detail(&w.app, &reload(w))["pieces"][(n - 1) as usize].clone()
    }
    /// (status, line, parked, stopReason) of job #n.
    fn row(w: &World, n: i64) -> (String, String, bool, Option<String>) {
        let j = job_of(w, n);
        (j["status"].as_str().unwrap().into(), j["line"].as_str().unwrap().into(), j["parked"].as_bool().unwrap(), j["stopReason"].as_str().map(String::from))
    }
    fn is(r: (String, String, bool, Option<String>), status: &str, line: &str, parked: bool, reason: Option<&str>) {
        assert_eq!(r, (status.to_string(), line.to_string(), parked, reason.map(String::from)));
    }
    fn card_of(w: &World, from: &Bot, piece_n: i64, text: &str) -> Message {
        ok(note(w, from, "needs-you", None, text, json!({ "piece": piece_n })));
        w.app.db.message(last_note(&w.app, &w.room.id).message_id.unwrap()).unwrap()
    }
    fn waiting_is(w: &World, card: &Message, status: &str) {
        w.app.db.with(|c| c.execute("UPDATE waiting SET status = ? WHERE message_id = ?", params![status, card.id]).unwrap());
    }
    async fn jobs_get(w: &World, project: Option<&str>, bot: Option<&str>, status: Option<&str>) -> Value {
        let q = JobsQ { project: project.map(String::from), bot: bot.map(String::from), status: status.map(String::from) };
        jobs_api(State(w.app.clone()), Extension(Caller::User), Query(q)).await.map_err(|e| e.1).unwrap().0
    }
    async fn job_get(w: &World, id: &str) -> Result<Value, ApiError> {
        job_api(State(w.app.clone()), Extension(Caller::User), Path(id.to_string())).await.map(|j| j.0)
    }
    fn ids_of(v: &Value) -> Vec<i64> {
        v["jobs"].as_array().unwrap().iter().map(|j| j["id"].as_i64().unwrap()).collect()
    }

    #[tokio::test]
    async fn a_job_has_every_field_of_the_contract() {
        let w = world();
        let j = job_of(&w, 1);
        let p = piece(&w, 1);
        for (k, want) in [
            ("id", json!(p.id)), ("n", json!(1)), ("projectId", json!(w.room.id)), ("project", json!("Workshop launch")), ("title", json!("Venue")),
            ("ownerId", json!(w.mila.id)), ("owner", json!("Mila")), ("status", json!("queued")), ("state", json!("todo")), ("line", json!("Not started")),
            ("parked", json!(false)), ("waitsOn", Value::Null), ("result", json!("")), ("updatedAt", json!(p.updated_at)), ("source", json!("project")),
            ("stopReason", Value::Null), ("planning", json!(false)), ("startedAt", Value::Null), ("progressAt", Value::Null), ("finishedAt", Value::Null),
            ("costUsd", Value::Null), ("runs", Value::Null), ("checklist", json!([])), ("results", json!([])),
        ] {
            assert_eq!(j[k], want, "{k}");
        }
        assert!(p.updated_at > 0);
        assert_eq!(j.as_object().unwrap().len(), 24);
    }

    #[tokio::test]
    async fn job_status_in_an_active_project() {
        let w = world();
        // todo and waiting are queued.
        is(row(&w, 1), "queued", "Not started", false, None);
        set_piece(&w, 2, "waiting", Some(1), "");
        is(row(&w, 2), "queued", "Waiting on #1", false, None);
        assert_eq!((job_of(&w, 2)["waitsOn"].as_i64(), job_of(&w, 2)["state"].as_str()), (Some(1), Some("waiting")));
        // working
        set_piece(&w, 1, "working", None, "");
        is(row(&w, 1), "working", "Working", false, None);
        // needs_you with an open card
        let card = card_of(&w, &w.mila, 1, "Pay the deposit?");
        is(row(&w, 1), "needs_you", "Needs you", false, None);
        // parked on Today: still needs_you, shown as parked
        waiting_is(&w, &card, "parked");
        is(row(&w, 1), "needs_you", "Parked", true, None);
        // card closed on Today without an answer: working
        waiting_is(&w, &card, "done");
        is(row(&w, 1), "working", "Working", false, None);
        // done, with and without a result
        set_piece(&w, 1, "done", None, "");
        is(row(&w, 1), "done", "Done", false, None);
        set_piece(&w, 1, "done", None, "Hall booked");
        is(row(&w, 1), "done", "Done: Hall booked", false, None);
        // the old fields stay
        assert_eq!((job_of(&w, 1)["state"].as_str(), job_of(&w, 1)["result"].as_str()), (Some("done"), Some("Hall booked")));
    }

    #[tokio::test]
    async fn job_status_in_a_paused_project() {
        let w = world();
        set_piece(&w, 2, "waiting", Some(1), "");
        let card = card_of(&w, &w.mila, 1, "Pay the deposit?");
        assert!(pause_room(&w.app, &w.room.id, "budget"));
        // queued stays queued; needs_you with an open card stays needs_you
        is(row(&w, 2), "queued", "Waiting on #1", false, None);
        is(row(&w, 1), "needs_you", "Needs you", false, None);
        waiting_is(&w, &card, "parked");
        is(row(&w, 1), "needs_you", "Parked", true, None);
        // card closed on Today: stopped, with the sprint's reason
        waiting_is(&w, &card, "done");
        is(row(&w, 1), "stopped", "Stopped", false, Some("budget"));
        set_piece(&w, 1, "todo", None, "");
        is(row(&w, 1), "queued", "Not started", false, None);
        // working: stopped, reason from the sprint
        set_piece(&w, 1, "working", None, "");
        is(row(&w, 1), "stopped", "Stopped", false, Some("budget"));
        w.app.db.with(|c| c.execute("UPDATE rooms SET stop_reason = 'notes' WHERE id = ?", [&w.room.id]).unwrap());
        is(row(&w, 1), "stopped", "Stopped", false, Some("notes"));
        // done stays done
        set_piece(&w, 1, "done", None, "Booked");
        is(row(&w, 1), "done", "Done: Booked", false, None);
    }

    #[tokio::test]
    async fn a_job_stopped_by_a_paused_project_says_owner_when_the_owner_paused_it() {
        let w = world();
        set_piece(&w, 1, "working", None, "");
        let _ = ok(patch(&w, json!({ "status": "paused" })));
        assert_eq!(reload(&w).stop_reason, "owner");
        is(row(&w, 1), "stopped", "Stopped", false, Some("owner"));
        // A sprint with no stored reason (closed) says owner too.
        let _ = ok(patch(&w, json!({ "status": "active" })));
        is(row(&w, 1), "working", "Working", false, None);
    }

    #[tokio::test]
    async fn counts_skip_parked_jobs_in_needs_you() {
        let w = world();
        set_piece(&w, 2, "working", None, "");
        let card = card_of(&w, &w.mila, 1, "Pay the deposit?");
        let want = |q: i64, wk: i64, n: i64, pk: i64, d: i64| json!({ "queued": q, "working": wk, "needsYou": n, "parked": pk, "review": 0, "stopped": 0, "done": d, "total": 2 });
        // The buckets add up to the total.
        let sums = |c: &Value| ["queued", "working", "needsYou", "parked", "review", "stopped", "done"].iter().map(|k| c[*k].as_i64().unwrap()).sum::<i64>() == c["total"].as_i64().unwrap();
        let page = room_detail(&w.app, &reload(&w));
        assert_eq!(page["jobs"], want(0, 1, 1, 0, 0));
        assert!(sums(&page["jobs"]));
        let list = list_api(State(w.app.clone()), Extension(Caller::User)).await.map_err(|e| e.1).unwrap().0;
        assert_eq!(list[0]["jobs"], want(0, 1, 1, 0, 0));
        assert!(sums(&list[0]["jobs"]));
        // Parked: not counted as needs you (the old `needs` agrees), still in the total.
        waiting_is(&w, &card, "parked");
        let page = room_detail(&w.app, &reload(&w));
        assert_eq!((page["jobs"].clone(), page["needs"].as_i64()), (want(0, 1, 0, 1, 0), Some(0)));
        assert!(sums(&page["jobs"]));
        set_piece(&w, 2, "done", None, "x");
        let page = room_detail(&w.app, &reload(&w));
        assert_eq!(page["jobs"], want(0, 0, 0, 1, 1));
        assert!(sums(&page["jobs"]));
    }

    #[tokio::test]
    async fn the_jobs_list_filters_by_project_bot_and_status() {
        let w = world();
        let other = second_room(&w);
        ok(bot_piece(&w.app, &json!({ "from": w.lead.id, "room": other.id, "action": "add", "title": "Flyers", "owner": "Mila" })));
        let flyers = w.app.db.with(|c| piece_at(c, &other.id, 1)).unwrap();
        set_piece(&w, 2, "working", None, "");
        set_piece(&w, 1, "done", None, "Booked");
        let all = jobs_get(&w, None, None, None).await;
        assert_eq!(ids_of(&all).len(), 3);
        assert_eq!(all["counts"], json!({ "queued": 1, "working": 1, "needsYou": 0, "parked": 0, "review": 0, "stopped": 0, "done": 1, "total": 3 }));
        assert!(all["jobs"].as_array().unwrap().iter().all(|j| j["source"] == "project"));
        let c = &all["counts"];
        assert_eq!(["queued", "working", "needsYou", "parked", "review", "stopped", "done"].iter().map(|k| c[*k].as_i64().unwrap()).sum::<i64>(), c["total"].as_i64().unwrap());
        // project
        let one = jobs_get(&w, Some(&other.id), None, None).await;
        assert_eq!(ids_of(&one), vec![flyers.id]);
        assert_eq!(one["jobs"][0]["project"], "Other room");
        assert_eq!(one["counts"]["total"], 1);
        // bot (the owner of the job)
        let mila = jobs_get(&w, None, Some(&w.mila.id), None).await;
        let mut got = ids_of(&mila);
        got.sort();
        let mut want = vec![piece(&w, 1).id, flyers.id];
        want.sort();
        assert_eq!(got, want);
        assert_eq!(ids_of(&jobs_get(&w, None, Some(&w.zed.id), None).await), Vec::<i64>::new());
        // status, one and several; counts are for the sprint and bot filters, not the status filter
        let working = jobs_get(&w, None, None, Some("working")).await;
        assert_eq!(ids_of(&working), vec![piece(&w, 2).id]);
        assert_eq!(working["counts"]["total"], 3);
        let two = jobs_get(&w, None, None, Some("working, done")).await;
        let mut got = ids_of(&two);
        got.sort();
        let mut want = vec![piece(&w, 1).id, piece(&w, 2).id];
        want.sort();
        assert_eq!(got, want);
        assert_eq!(ids_of(&jobs_get(&w, None, None, Some("stopped")).await), Vec::<i64>::new());
        // filters combine
        assert_eq!(ids_of(&jobs_get(&w, Some(&other.id), Some(&w.mila.id), Some("queued")).await), vec![flyers.id]);
        assert_eq!(ids_of(&jobs_get(&w, Some(&other.id), Some(&w.mila.id), Some("done")).await), Vec::<i64>::new());
        // Bots cannot read it.
        let denied = jobs_api(State(w.app.clone()), Extension(Caller::Bot), Query(JobsQ::default())).await.err().map(|e| e.0);
        assert_eq!(denied, Some(StatusCode::FORBIDDEN));
        let denied = job_api(State(w.app.clone()), Extension(Caller::Bot), Path("1".into())).await.err().map(|e| e.0);
        assert_eq!(denied, Some(StatusCode::FORBIDDEN));
    }

    #[tokio::test]
    async fn a_closed_projects_jobs_are_left_out_of_the_list_unless_done_in_the_last_day() {
        let w = world();
        let day = 24 * 60 * 60 * 1000;
        w.app.db.with(|c| {
            c.execute("UPDATE room_pieces SET state = 'done', updated_at = ? WHERE room_id = ? AND position = 1", params![now(), w.room.id]).unwrap();
            c.execute("UPDATE room_pieces SET state = 'done', updated_at = ? WHERE room_id = ? AND position = 2", params![now() - 2 * day, w.room.id]).unwrap();
        });
        let (p1, p2) = (piece(&w, 1).id, piece(&w, 2).id);
        // An open project lists everything, even old done jobs.
        assert_eq!(ids_of(&jobs_get(&w, None, None, None).await), vec![p1, p2]);
        let _ = ok(patch(&w, json!({ "status": "done" })));
        let v = jobs_get(&w, None, None, None).await;
        assert_eq!(ids_of(&v), vec![p1]);
        assert_eq!(v["counts"]["total"], 1);
        assert_eq!(ids_of(&jobs_get(&w, Some(&w.room.id), None, None).await), vec![p1]);
        // A job that is not done in a closed project is left out too.
        set_piece(&w, 2, "todo", None, "");
        assert_eq!(ids_of(&jobs_get(&w, None, None, None).await), vec![p1]);
        // The job page works for any job.
        let page = job_get(&w, &p2.to_string()).await.map_err(|e| e.1).unwrap();
        assert_eq!((page["projectStatus"].as_str(), page["job"]["id"].as_i64()), (Some("done"), Some(p2)));
    }

    #[tokio::test]
    async fn the_job_page_has_the_notes_decisions_cards_and_files_about_the_job() {
        let w = world();
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Which venue is booked?", json!({ "piece": 1, "file": "plans/venue.md" })));
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Any other options?", json!({ "piece": 1, "file": "reports/options.txt" })));
        ok(note(&w, &w.lead, "ask", Some(&w.mila), "Update the venue file.", json!({ "piece": 1, "file": "plans/venue.md" })));
        ok(note(&w, &w.lead, "decision", None, "Use the hall.", json!({ "piece": 1 })));
        // About another job, and about none: not on this page.
        ok(note(&w, &w.lead, "ask", Some(&w.noor), "How are the slides?", json!({ "piece": 2, "file": "slides/deck.md" })));
        ok(note(&w, &w.lead, "ask", Some(&w.noor), "Anything else?", json!({})));
        let card = card_of(&w, &w.mila, 1, "Pay the deposit?");
        let id = piece(&w, 1).id;
        let page = job_get(&w, &id.to_string()).await.map_err(|e| e.1).unwrap();
        assert_eq!(page["job"]["id"], id);
        assert_eq!((page["job"]["status"].as_str(), page["job"]["line"].as_str()), (Some("needs_you"), Some("Needs you")));
        assert_eq!((page["projectStatus"].as_str(), page["lead"].as_str()), (Some("active"), Some(w.lead.id.as_str())));
        // notes: oldest first, only this job's (3 asks, the decision, the needs-you note)
        let texts: Vec<&str> = page["notes"].as_array().unwrap().iter().map(|n| n["text"].as_str().unwrap()).collect();
        assert_eq!(texts, vec!["Which venue is booked?", "Any other options?", "Update the venue file.", "Use the hall.", "Pay the deposit?"]);
        assert_eq!(page["notes"][0]["piece"], 1);
        // decisions
        assert_eq!(page["decisions"].as_array().unwrap().len(), 1);
        assert_eq!((page["decisions"][0]["text"].as_str(), page["decisions"][0]["piece"].as_i64()), (Some("Use the hall."), Some(1)));
        // cards
        assert_eq!(page["cards"].as_array().unwrap().len(), 1);
        assert_eq!((page["cards"][0]["messageId"].as_i64(), page["cards"][0]["title"].as_str(), page["cards"][0]["bot"].as_str()), (Some(card.id), Some("Pay the deposit?"), Some("Mila")));
        // results: distinct files, newest first
        let r = page["job"]["results"].as_array().unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[0], json!({
            "id": "plans/venue.md", "kind": "file", "title": "venue.md", "ref": "plans/venue.md", "thumb": null, "state": "none",
            "updatedAt": r[0]["updatedAt"], "refresh": { "mode": "none", "everyMin": null }, "costUsd": null, "refreshCostUsd": null,
        }));
        assert!(r[0]["updatedAt"].as_i64().unwrap() > 0);
        assert_eq!((r[1]["title"].as_str(), r[1]["ref"].as_str()), (Some("options.txt"), Some("reports/options.txt")));
        // The same job inside the sprint page carries the same results.
        assert_eq!(job_of(&w, 1)["results"], page["job"]["results"]);
        // The other job has its own file, and no card.
        let other = job_get(&w, &piece(&w, 2).id.to_string()).await.map_err(|e| e.1).unwrap();
        assert_eq!(other["job"]["results"][0]["title"], "deck.md");
        assert_eq!(other["cards"].as_array().unwrap().len(), 0);
        // A card closed on Today is gone from the page.
        waiting_is(&w, &card, "done");
        assert_eq!(job_get(&w, &id.to_string()).await.map_err(|e| e.1).unwrap()["cards"].as_array().unwrap().len(), 0);
    }

    #[tokio::test]
    async fn an_unknown_job_is_not_found() {
        let w = world();
        for id in ["99999", "nope", "-1", ""] {
            let e = job_get(&w, id).await.err().unwrap_or_else(|| panic!("{id} was found"));
            assert_eq!((e.0, e.1.as_str()), (StatusCode::NOT_FOUND, "Job not found"), "{id}");
        }
    }

    #[tokio::test]
    async fn a_bot_gets_its_most_urgent_job_and_a_bot_with_none_gets_null() {
        let w = world();
        let other = second_room(&w);
        ok(bot_piece(&w.app, &json!({ "from": w.lead.id, "room": other.id, "action": "add", "title": "Flyers", "owner": "Mila" })));
        let job = |b: &Bot| w.app.bot_view(b)["job"].clone();
        let title = |b: &Bot| job(b)["title"].as_str().map(String::from);
        // Venue is not started; Flyers is not started and changed later: the later one wins the tie.
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET updated_at = 1 WHERE room_id = ?", [&w.room.id]).unwrap());
        assert_eq!(title(&w.mila).as_deref(), Some("Flyers"));
        let j = job(&w.mila);
        // The short shape, and nothing else.
        let mut keys: Vec<&str> = j.as_object().unwrap().keys().map(|k| k.as_str()).collect();
        keys.sort();
        assert_eq!(keys, vec!["finishedAt", "id", "n", "planning", "progressAt", "project", "projectId", "status", "stopReason", "title"]);
        assert_eq!((j["status"].as_str(), j["project"].as_str(), j["projectId"].as_str(), j["n"].as_i64(), j["planning"].as_bool()), (Some("queued"), Some("Other room"), Some(other.id.as_str()), Some(1), Some(false)));
        // Working beats not started.
        set_piece(&w, 1, "working", None, "");
        assert_eq!(title(&w.mila).as_deref(), Some("Venue"));
        // Needs you beats working.
        let card = card_of(&w, &w.mila, 1, "Pay the deposit?");
        assert_eq!((title(&w.mila).as_deref(), job(&w.mila)["status"].as_str()), (Some("Venue"), Some("needs_you")));
        // A parked job is not asking: the other job shows.
        waiting_is(&w, &card, "parked");
        assert_eq!(title(&w.mila).as_deref(), Some("Flyers"));
        // Stopped for the budget is the only open job here, so it shows; stopped by the owner never counts.
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'working' WHERE room_id = ?", [&other.id]).unwrap());
        assert!(pause_room(&w.app, &other.id, "budget"));
        let j = job(&w.mila);
        assert_eq!((j["title"].as_str(), j["status"].as_str(), j["stopReason"].as_str()), (Some("Flyers"), Some("stopped"), Some("budget")));
        w.app.db.with(|c| c.execute("UPDATE rooms SET stop_reason = '' WHERE id = ?", [&other.id]).unwrap());
        assert_eq!(job(&w.mila), Value::Null);
        // The card closes on Today: Venue is working again.
        waiting_is(&w, &card, "done");
        assert_eq!((title(&w.mila).as_deref(), job(&w.mila)["status"].as_str()), (Some("Venue"), Some("working")));
        // Done never counts.
        set_piece(&w, 1, "done", None, "ok");
        assert_eq!(job(&w.mila), Value::Null);
        set_piece(&w, 1, "todo", None, "");
        assert_eq!(title(&w.mila).as_deref(), Some("Venue"));
        // The `message` event carries the Bot with its job.
        let mut rx = w.app.tx.subscribe();
        let m = w.app.db.add_message(&w.mila.id, "bot", "hi", None, false, None);
        w.app.push_message(&m);
        let ev: Value = serde_json::from_str(&rx.try_recv().unwrap()).unwrap();
        assert_eq!((ev["type"].as_str(), ev["bot"]["job"]["title"].as_str()), (Some("message"), Some("Venue")));
        // A closed project gives no job either.
        let _ = ok(patch(&w, json!({ "status": "done" })));
        assert_eq!(job(&w.mila), Value::Null);
        // Bots with no job: null, present in the view.
        assert_eq!(job(&w.zed), Value::Null);
        assert!(w.app.bot_view(&w.zed).as_object().unwrap().contains_key("job"));
    }

    #[tokio::test]
    async fn a_job_change_pushes_the_bot_with_its_new_job() {
        let w = world();
        let mut rx = w.app.tx.subscribe();
        card_of(&w, &w.mila, 1, "Pay the deposit?");
        let mut seen = None;
        while let Ok(s) = rx.try_recv() {
            let ev: Value = serde_json::from_str(&s).unwrap();
            if ev["type"] == "bot" && ev["bot"]["id"] == w.mila.id.as_str() {
                seen = Some(ev["bot"]["job"].clone());
            }
        }
        assert_eq!(seen.map(|j| j["status"].as_str().map(String::from)), Some(Some("needs_you".into())));
    }

    #[tokio::test]
    async fn owner_error_sentences_say_project_and_bot_sentences_say_room() {
        let w = world();
        let e = tell_api(State(w.app.clone()), Extension(Caller::User), Path("nope".into()), Json(json!({ "text": "hi" }))).await.err().unwrap();
        assert_eq!((e.0, e.1.as_str()), (StatusCode::NOT_FOUND, "Sprint not found"));
        let e = tell_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "text": " " }))).await.err().unwrap();
        assert_eq!(e.1, "Write what to tell the sprint.");
        let e = patch_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "lead": "Zed" }))).await.err().unwrap();
        assert_eq!(e.1, "The lead must be one of the sprint's Bots.");
        // Sentences with a name or a number in them change only at the start.
        let body = json!({ "name": "workshop LAUNCH", "goal": "x", "members": [w.lead.id, w.mila.id], "lead": w.lead.id, "budgetUsd": 5 });
        let e = create_api(State(w.app.clone()), Extension(Caller::User), Json(body)).await.err().unwrap();
        assert_eq!(e.1, "There is already a sprint named workshop LAUNCH.");
        assert!(pause_room(&w.app, &w.room.id, "budget"));
        w.app.db.with(|c| c.execute("UPDATE rooms SET spent_usd = 3.5 WHERE id = ?", [&w.room.id]).unwrap());
        let e = patch_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "status": "active" }))).await.err().unwrap();
        assert_eq!(e.1, "The sprint has used $3.50 of its $3.00 budget. Raise the budget to resume it.");
        assert_eq!(refused(patch(&w, json!({ "status": "active" }))).1, "The room has used $3.50 of its $3.00 budget. Raise the budget to resume it.");
        w.app.db.with(|c| c.execute("UPDATE rooms SET spent_usd = 0, note_cap = 1 WHERE id = ?", [&w.room.id]).unwrap());
        let e = patch_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "status": "active", "noteCap": 1 }))).await.err().unwrap();
        assert!(e.1.starts_with("The sprint has ") && e.1.ends_with("notes, the most it allows. Raise the note limit to resume it."), "{}", e.1);
        // The sentences that tests pin down for Bots (patch_room, `note`) keep "room"; the owner routes say project.
        let _ = ok(patch(&w, json!({ "status": "done" })));
        assert_eq!(refused(patch(&w, json!({ "status": "active" }))).1, "This room is closed.");
        let e = patch_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "status": "active" }))).await.err().unwrap();
        assert_eq!(e.1, "This sprint is closed.");
        let e = tell_api(State(w.app.clone()), Extension(Caller::User), Path(w.room.id.clone()), Json(json!({ "text": "hi" }))).await.err().unwrap();
        assert_eq!(e.1, "This sprint is closed.");
        // A Bot reads the same sentence with "room".
        let e = refused(plan_api(State(w.app.clone()), Json(json!({ "from": w.lead.id, "room": "Nope" }))).await);
        assert_eq!(e.1, "Room not found");
        // The proposal card and its rule.
        assert_eq!(PROPOSE_RULE, "Built-in: starting a sprint needs your OK");
    }

    /// The `job` of the last `bot` event for this Bot since `rx` was last drained (None: no event).
    fn pushed_job(rx: &mut tokio::sync::broadcast::Receiver<String>, bot_id: &str) -> Option<Value> {
        let mut out = None;
        while let Ok(s) = rx.try_recv() {
            let ev: Value = serde_json::from_str(&s).unwrap();
            if ev["type"] == "bot" && ev["bot"]["id"] == bot_id {
                out = Some(ev["bot"]["job"].clone());
            }
        }
        out
    }
    fn item_of(w: &World, card: &Message) -> i64 {
        w.app.db.with(|c| c.query_row("SELECT id FROM waiting WHERE message_id = ?", [card.id], |r| r.get(0)).unwrap())
    }

    #[tokio::test]
    async fn closing_parking_or_reopening_a_card_on_today_pushes_the_bot_with_its_new_job() {
        let w = world();
        let card = card_of(&w, &w.mila, 1, "Pay the deposit?");
        let item = item_of(&w, &card);
        let mut rx = w.app.tx.subscribe();
        let act = |action: &'static str| {
            let app = w.app.clone();
            async move { waiting::act(State(app), Extension(Caller::User), Path(item), Json(json!({ "action": action }))).await.map_err(|e| e.1).unwrap() }
        };
        while rx.try_recv().is_ok() {}
        // Parked: the card is not asking, so the job is not Mila's urgent one.
        let _ = act("park").await;
        assert_eq!(pushed_job(&mut rx, &w.mila.id), Some(Value::Null));
        // Closed without an answer: the job is working again.
        let _ = act("done").await;
        assert_eq!(pushed_job(&mut rx, &w.mila.id).map(|j| j["status"].clone()), Some(json!("working")));
        // Reopened: it needs the owner again.
        let _ = act("reopen").await;
        assert_eq!(pushed_job(&mut rx, &w.mila.id).map(|j| j["status"].clone()), Some(json!("needs_you")));
        // A Today item that is not a sprint card pushes nothing.
        let plain = w.app.post_card(&w.mila.id, &json!({ "title": "Pick one", "options": ["Yes", "No"] }));
        while rx.try_recv().is_ok() {}
        let plain_item = item_of(&w, &plain);
        let _ = waiting::act(State(w.app.clone()), Extension(Caller::User), Path(plain_item), Json(json!({ "action": "park" }))).await.map_err(|e| e.1).unwrap();
        assert_eq!(pushed_job(&mut rx, &w.mila.id), None);
    }

    #[tokio::test]
    async fn a_card_that_goes_stale_on_today_pushes_the_bot_with_its_new_job() {
        let w = world();
        let card = card_of(&w, &w.mila, 1, "Pay the deposit?");
        let mut rx = w.app.tx.subscribe();
        w.app.db.with(|c| c.execute("UPDATE waiting SET created_at = ? WHERE message_id = ?", params![now() - 25 * 60 * 60 * 1000, card.id]).unwrap());
        waiting::sweep(&w.app);
        assert_eq!(pushed_job(&mut rx, &w.mila.id), Some(Value::Null));
        assert!(is_parked(&w.app, card.id));
        // An expired card is parked by Today too, and the sprint is told.
        let w = world();
        let card = card_of(&w, &w.mila, 1, "Pay the deposit?");
        let mut rx = w.app.tx.subscribe();
        crate::features::card_answered(&w.app, &card, "expired");
        assert_eq!(pushed_job(&mut rx, &w.mila.id), Some(Value::Null));
    }

    #[tokio::test]
    async fn a_paused_project_comes_last_in_a_bots_urgency_and_needs_you_comes_first() {
        let w = world();
        let other = second_room(&w);
        ok(bot_piece(&w.app, &json!({ "from": w.lead.id, "room": other.id, "action": "add", "title": "Flyers", "owner": "Mila" })));
        let job = || w.app.bot_view(&w.mila)["job"].clone();
        let shape = |j: &Value| (j["title"].as_str().map(String::from), j["status"].as_str().map(String::from), j["stopReason"].as_str().map(String::from));
        let is = |j: &Value, t: &str, s: &str, r: Option<&str>| assert_eq!(shape(j), (Some(t.to_string()), Some(s.to_string()), r.map(String::from)));
        set_piece_in(&w, &other.id, 1, "working");
        assert!(pause_room(&w.app, &other.id, "budget"));
        // Not started in an active project beats a job stopped by the budget.
        is(&job(), "Venue", "queued", None);
        // (a) Working in an active project beats it too.
        set_piece(&w, 1, "working", None, "");
        is(&job(), "Venue", "working", None);
        // (b) With nothing else open, the budget stop shows.
        set_piece(&w, 1, "done", None, "ok");
        is(&job(), "Flyers", "stopped", Some("budget"));
        // (c) The same for the note limit.
        w.app.db.with(|c| c.execute("UPDATE rooms SET stop_reason = 'notes' WHERE id = ?", [&other.id]).unwrap());
        is(&job(), "Flyers", "stopped", Some("notes"));
        // (d) Paused by the owner: no job.
        w.app.db.with(|c| c.execute("UPDATE rooms SET stop_reason = '' WHERE id = ?", [&other.id]).unwrap());
        assert_eq!(job(), Value::Null);
        // A stop by an error (A2 will produce it) beats working and not started, and loses only to needs you.
        w.app.db.with(|c| c.execute("UPDATE rooms SET stop_reason = 'error' WHERE id = ?", [&other.id]).unwrap());
        set_piece(&w, 1, "working", None, "");
        is(&job(), "Flyers", "stopped", Some("error"));
        // (e) Needs you beats everything.
        card_of(&w, &w.mila, 1, "Pay the deposit?");
        is(&job(), "Venue", "needs_you", None);
    }
    fn set_piece_in(w: &World, room_id: &str, n: i64, state: &str) {
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = ? WHERE room_id = ? AND position = ?", params![state, room_id, n]).unwrap());
    }

    /// Step B: a Bot's hidden project is never listed, opened, named by a Bot or put in its prompt.
    #[tokio::test]
    async fn a_hidden_project_never_shows() {
        let w = world();
        let solo = super::super::requests::solo_room(&w.app, &w.mila.id);
        let list = list_api(State(w.app.clone()), Extension(Caller::User)).await.map_err(|e| e.1).unwrap().0;
        assert!(list.to_string().contains(&w.room.id) && !list.to_string().contains(&solo));
        assert_eq!(get_api(State(w.app.clone()), Extension(Caller::User), Path(solo.clone())).await.err().map(|e| e.0), Some(StatusCode::NOT_FOUND));
        assert!(find_room(&w.app, &solo, Some(&w.mila.id)).is_err());
        assert_eq!(active_room_names(&w.app, &w.mila.id), vec![w.room.name.clone()]);
        let zed_solo = super::super::requests::solo_room(&w.app, &w.zed.id);
        assert!(active_room_names(&w.app, &w.zed.id).is_empty(), "{zed_solo} is not a room Zed is in");
    }

    /// An old job stopped by an error stops being the Bot's failure once a later job of the Bot is done.
    #[tokio::test]
    async fn an_old_error_stop_is_cleared_by_a_later_finished_job() {
        let w = world();
        let old = super::super::requests::make_job(&w.app, &w.zed.id, "Improve the sky", "you");
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'stopped', stop_reason = 'error', updated_at = 1000 WHERE id = ?", [old]).unwrap());
        let b = bot_job_of(&w.app, &w.zed.id).unwrap();
        assert_eq!((b["id"].as_i64(), b["status"].as_str(), b["stopReason"].as_str()), (Some(old), Some("stopped"), Some("error")), "no later work: it still shows");
        let newer = super::super::requests::make_job(&w.app, &w.zed.id, "Add a tracker line", "you");
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'done', updated_at = 2000, finished_at = 2000 WHERE id = ?", [newer]).unwrap());
        assert_eq!(bot_job_of(&w.app, &w.zed.id), None, "a later finished job clears the old error");
        // A newer error is not cleared by an older finish.
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET updated_at = 3000 WHERE id = ?", [old]).unwrap());
        assert_eq!(bot_job_of(&w.app, &w.zed.id).unwrap()["id"].as_i64(), Some(old));
    }

    /// Step B: a direct request's job is in the job list, the Bot's job and the job page, with no project.
    #[tokio::test]
    async fn a_direct_request_job_has_no_project() {
        let w = world();
        let id = super::super::requests::make_job(&w.app, &w.zed.id, "Find a venue", "you");
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'needs_you' WHERE id = ?", [id]).unwrap());
        let card = w.app.post_card(&w.zed.id, &json!({ "title": "Pay $50?", "options": ["Approve", "Deny"], "approval": true }));
        w.app.db.with(|c| c.execute("INSERT INTO job_cards (message_id, piece_id) VALUES (?, ?)", params![card.id, id]).unwrap());
        let q = JobsQ { project: None, bot: Some(w.zed.id.clone()), status: None };
        let list = jobs_api(State(w.app.clone()), Extension(Caller::User), Query(q)).await.map_err(|e| e.1).unwrap().0;
        let j = &list["jobs"][0];
        assert_eq!((j["id"].as_i64(), j["projectId"].is_null(), j["project"].is_null(), j["source"].as_str(), j["status"].as_str()), (Some(id), true, true, Some("you"), Some("needs_you")));
        let b = bot_job_of(&w.app, &w.zed.id).unwrap();
        assert_eq!((b["id"].as_i64(), b["projectId"].is_null(), b["status"].as_str()), (Some(id), true, Some("needs_you")));
        let page = job_api(State(w.app.clone()), Extension(Caller::User), Path(id.to_string())).await.map_err(|e| e.1).unwrap().0;
        assert_eq!((page["job"]["project"].is_null(), page["cards"][0]["messageId"].as_i64()), (true, Some(card.id)));
        // A sprint's job still says its sprint and source.
        let p = &project_jobs(&w.app, &w.room)[0];
        assert_eq!((p["projectId"].as_str(), p["source"].as_str()), (Some(w.room.id.as_str()), Some("project")));
        // Done more than a day ago: no longer listed.
        w.app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'done', updated_at = 1 WHERE id = ?", [id]).unwrap());
        let q = JobsQ { project: None, bot: Some(w.zed.id.clone()), status: None };
        let list = jobs_api(State(w.app.clone()), Extension(Caller::User), Query(q)).await.map_err(|e| e.1).unwrap().0;
        assert!(list["jobs"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn a_sprint_is_deleted_only_once_closed_and_what_it_made_stays() {
        let w = world();
        let st = || State(w.app.clone());
        // Still open: refused, nothing removed.
        assert_eq!(refused(delete_api(st(), Extension(Caller::User), Path(w.room.id.clone())).await.map(|j| j.0)).0, StatusCode::CONFLICT);
        assert!(w.app.db.with(|c| get_room(c, &w.room.id)).is_some());
        // A board made in the sprint.
        w.app.db.with(|c| {
            c.execute("INSERT INTO artifacts (id, bot_id, title, type, status, current_version, message_id, created_at, updated_at, project_id) VALUES (900, ?, 'Plan', 'html', 'pending', 1, NULL, 1, 1, ?)", params![w.mila.id, w.room.id]).unwrap();
        });
        let _ = ok(patch_room(&w.app, &w.room.id, &json!({ "status": "done" })));
        assert_eq!(refused(delete_api(st(), Extension(Caller::Bot), Path(w.room.id.clone())).await.map(|j| j.0)).0, StatusCode::FORBIDDEN);
        ok(delete_api(st(), Extension(Caller::User), Path(w.room.id.clone())).await);
        assert!(w.app.db.with(|c| get_room(c, &w.room.id)).is_none());
        let left: i64 = w.app.db.with(|c| c.query_row("SELECT (SELECT COUNT(*) FROM room_pieces WHERE room_id = ?1) + (SELECT COUNT(*) FROM room_members WHERE room_id = ?1) + (SELECT COUNT(*) FROM room_notes WHERE room_id = ?1)", [&w.room.id], |r| r.get(0)).unwrap());
        assert_eq!(left, 0);
        // The board is still there, no longer tied to the sprint.
        let (n, project): (i64, Option<String>) = w.app.db.with(|c| c.query_row("SELECT COUNT(*), MAX(project_id) FROM artifacts WHERE id = 900", [], |r| Ok((r.get(0)?, r.get(1)?)))).unwrap();
        assert_eq!((n, project), (1, None));
        assert_eq!(refused(delete_api(st(), Extension(Caller::User), Path(w.room.id.clone())).await.map(|j| j.0)).0, StatusCode::NOT_FOUND);
    }
}

#[cfg(all(test, feature = "saas"))]
#[path = "limits/rooms.rs"]
mod limits_tests;
