//! Jobs, step A2: stored statuses, a checklist, cost per job, the sprint's events, the chat with
//! the lead Bot, and the hooks the results module plugs into.
//! Build spec: docs/ui-redesign-spec.md 0.16. Contract: docs/jobs-contract.md (version 2).
//!
//! This is a child of the rooms module (`rooms.rs` declares it), so it reads the rooms tables and
//! helpers directly. On screen a room is a Project and a piece is a Job; in code they keep their names.
//!
//! One place sees every change: `rooms::changed` calls `reconcile`, which compares each job's stored
//! state with the last state it wrote an event for (`ev_state`), and from that writes the times, the
//! project's event rows and the live `job` event. No model call writes any of it.
//!
//! Tables (additive): columns on `room_pieces` and `room_notes`, and `job_checks`, `job_runs`,
//! `room_events`, `room_ev`, `room_seen`.

use super::*;
use axum::extract::Query;
use std::collections::HashMap;

pub struct F;

/// A checklist has at most this many lines, each at most this many characters.
const CHECKS_MAX: usize = 12;
const CHECK_CHARS: usize = 80;
/// The lead's answer to the owner: at most this many words and characters.
const ANSWER_WORDS: usize = 120;
const ANSWER_CHARS: usize = 1200;
/// Progress is written at most this often per job (ms).
const PROGRESS_EVERY: i64 = 10_000;
/// The chat list: default and largest page.
const CHAT_PAGE: usize = 50;
const CHAT_MAX: usize = 200;

impl Feature for F {
    fn name(&self) -> &'static str {
        "jobs"
    }

    fn migrate(&self, c: &Connection) {
        // Columns on the rooms tables. ADD COLUMN fails when it is already there: that is fine.
        let add = |sql: &str| c.execute(sql, []).is_ok();
        add("ALTER TABLE room_pieces ADD COLUMN started_at INTEGER");
        add("ALTER TABLE room_pieces ADD COLUMN progress_at INTEGER");
        add("ALTER TABLE room_pieces ADD COLUMN finished_at INTEGER");
        add("ALTER TABLE room_pieces ADD COLUMN cost_usd REAL NOT NULL DEFAULT 0");
        add("ALTER TABLE room_pieces ADD COLUMN runs INTEGER NOT NULL DEFAULT 0");
        add("ALTER TABLE room_pieces ADD COLUMN stop_reason TEXT");
        add("ALTER TABLE room_pieces ADD COLUMN stepped INTEGER NOT NULL DEFAULT 0");
        // When a job stopped at an account limit starts again by itself (stopReason "limit").
        add("ALTER TABLE room_pieces ADD COLUMN resumes_at INTEGER");
        // Limit refusals in a row; at two the job waits for the owner's Resume (contract v6).
        add("ALTER TABLE room_pieces ADD COLUMN limit_strikes INTEGER NOT NULL DEFAULT 0");
        if add("ALTER TABLE room_pieces ADD COLUMN ev_state TEXT") {
            // Jobs made before A2: their state now is where events start. No flood of old changes.
            c.execute("UPDATE room_pieces SET ev_state = state", []).ok();
        }
        // An owner's note typed in the sprint box (not one the server wrote for the owner).
        add("ALTER TABLE room_notes ADD COLUMN typed INTEGER NOT NULL DEFAULT 0");
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS job_checks (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              piece_id INTEGER NOT NULL,
              text TEXT NOT NULL,
              done INTEGER NOT NULL DEFAULT 0,
              position INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS job_checks_piece ON job_checks(piece_id, position);
            CREATE TABLE IF NOT EXISTS job_runs (
              message_id INTEGER PRIMARY KEY,
              piece_id INTEGER NOT NULL,
              bot_id TEXT NOT NULL,
              cost_usd REAL NOT NULL DEFAULT 0,
              started_at INTEGER NOT NULL DEFAULT 0,
              finished_at INTEGER,
              error TEXT
            );
            CREATE INDEX IF NOT EXISTS job_runs_piece ON job_runs(piece_id);
            CREATE TABLE IF NOT EXISTS room_events (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              room_id TEXT NOT NULL,
              piece_id INTEGER,
              kind TEXT NOT NULL,
              text TEXT NOT NULL,
              bot_id TEXT,
              by_owner INTEGER NOT NULL DEFAULT 0,
              at INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS room_events_room ON room_events(room_id, at);
            CREATE TABLE IF NOT EXISTS room_ev (
              room_id TEXT PRIMARY KEY,
              status TEXT NOT NULL DEFAULT '',
              decision_id INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS room_seen (
              room_id TEXT PRIMARY KEY,
              seen_at INTEGER NOT NULL DEFAULT 0
            );",
        )
        .unwrap();
        // Projects made before A2 start their event trail where they are now.
        c.execute(
            "INSERT OR IGNORE INTO room_ev (room_id, status, decision_id)
             SELECT id, status, COALESCE((SELECT MAX(id) FROM room_decisions d WHERE d.room_id = rooms.id), 0) FROM rooms",
            [],
        )
        .ok();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            // Owner
            .route("/jobs/{id}/review", post(review_api))
            .route("/jobs/{id}/stop", post(stop_api))
            .route("/jobs/{id}/resume", post(resume_api))
            .route("/jobs/{id}/a2", get(a2_api))
            .route("/rooms/{id}/chat", get(chat_api))
            .route("/rooms/{id}/seen", post(seen_api))
            // Bots (`botctl room check ...`)
            .route("/rooms/check", post(check_api))
    }

    fn on_start(&self, app: &Arc<App>) {
        remember(app);
        // Jobs stopped at an account limit start again by themselves when it resets.
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                restart_due(&app);
            }
        });
    }

    /// A run started by a note that names a job is that job's run.
    fn on_run_started(&self, app: &App, bot: &Bot, msg: &Message) {
        let note = if msg.role == "room" { note_by_message(app, msg.id) } else { None };
        if let Some(n) = &note
            && let Some(pid) = n.piece_id
        {
            app.db.with(|c| tie_run(c, msg.id, pid, &bot.id));
        }
        let Some(pid) = app.db.with(|c| job_of_message(c, msg.id)) else { return };
        let at = now();
        let room = app.db.with(|c| {
            c.execute("UPDATE job_runs SET started_at = ? WHERE message_id = ?", params![at, msg.id]).ok();
            c.execute("UPDATE room_pieces SET started_at = COALESCE(started_at, ?), progress_at = ? WHERE id = ?", params![at, at, pid]).ok();
            // A job that has not started, and whose owner is the one running, is working now.
            c.execute("UPDATE room_pieces SET state = 'working', waits_on = NULL, updated_at = ? WHERE id = ? AND state = 'todo' AND owner_bot = ?", params![at, pid, bot.id]).ok();
            room_of_piece(c, pid)
        });
        if let Some(room) = room {
            changed(app, &room);
        }
    }

    fn on_tool(&self, app: &App, bot_id: &str, _name: &str) {
        if let Some(pid) = current_job(app, bot_id) {
            progress(app, pid);
        }
    }

    fn on_usage(&self, app: &App, bot_id: &str, _u: &Usage) {
        if let Some(pid) = current_job(app, bot_id) {
            progress(app, pid);
        }
    }

    /// Cost and runs per job. A failed run stops its job with reason `error`.
    fn on_run_finished(&self, app: &App, _bot_id: &str, s: &RunSummary) {
        let Some(pid) = app.db.with(|c| job_of_message(c, s.message_id)) else { return };
        let cost = s.cost_usd.unwrap_or(0.0).max(0.0);
        let at = now();
        let room = app.db.with(|c| {
            c.execute("UPDATE job_runs SET cost_usd = cost_usd + ?, finished_at = ?, error = ? WHERE message_id = ?", params![cost, at, s.error, s.message_id]).ok();
            c.execute("UPDATE room_pieces SET cost_usd = cost_usd + ?, runs = runs + 1 WHERE id = ?", params![cost, pid]).ok();
            room_of_piece(c, pid)
        });
        // Refused at the account's limit: stopped calmly, and started again at the reset.
        if let Some(resets) = super::super::limits::refused_run(app, s.message_id) {
            app.db.with(|c| {
                // A second refusal in a row: no restart by itself; it waits for the owner (resumesAt null).
                c.execute("UPDATE room_pieces SET limit_strikes = limit_strikes + 1 WHERE id = ?", [pid]).ok();
                let strikes: i64 = c.query_row("SELECT limit_strikes FROM room_pieces WHERE id = ?", [pid], |r| r.get(0)).unwrap_or(1);
                let resumes = (strikes < 2).then(|| resets.unwrap_or(at + 60 * 60 * 1000));
                c.execute(
                    "UPDATE room_pieces SET state = 'stopped', stop_reason = 'limit', resumes_at = ?, updated_at = ? WHERE id = ? AND state IN ('working', 'todo')",
                    params![resumes, at, pid],
                )
                .ok()
            });
        } else if s.error.is_none() {
            // A run that went through ends the streak.
            app.db.with(|c| c.execute("UPDATE room_pieces SET limit_strikes = 0 WHERE id = ?", [pid]).ok());
        } else if let Some(e) = &s.error {
            // The owner's Stop button and a sprint that paused (budget, note limit) are not run failures:
            // the first is stopped by the owner, the second shows as stopped from the sprint.
            let active = room.as_deref().and_then(|r| app.db.with(|c| get_room(c, r))).is_some_and(|r| r.status == "active");
            let reason = if e == "Stopped" { "owner" } else { "error" };
            if active {
                app.db.with(|c| {
                    c.execute("UPDATE room_pieces SET state = 'stopped', stop_reason = ?, updated_at = ? WHERE id = ? AND state = 'working'", params![reason, at, pid]).ok()
                });
            }
        }
        if let Some(room) = room {
            changed(app, &room);
        }
    }

    /// A queued note about a job the owner stopped does not run. It goes out again on Resume.
    fn veto_run(&self, app: &App, msg: &Message) -> bool {
        if msg.role != "room" {
            return false;
        }
        let Some(note) = note_by_message(app, msg.id) else { return false };
        let Some(pid) = note.piece_id else { return false };
        let stopped = app.db.with(|c| stored(c, pid)).is_some_and(|j| j.state == "stopped" && j.stop_reason.as_deref() == Some("owner"));
        if !stopped {
            return false;
        }
        app.db.set_status(msg.id, "paused");
        app.db.with(|c| c.execute("UPDATE room_notes SET delivered = 0 WHERE id = ?", [note.id]).ok());
        true
    }
}

// ---------------------------------------------------------------------------
// Hooks for the other modules
// ---------------------------------------------------------------------------

/// What a results module (pages, dashboards, designs) gives the jobs module.
#[derive(Clone, Copy)]
pub struct ResultsProvider {
    /// The job's results, each in the contract's Result shape.
    pub list: fn(&App, i64) -> Vec<Value>,
    /// Approve (`"approve"`), ask for changes (`"changes"`) or reject (`"reject"`: state `rejected`,
    /// refreshing stops) one result, through the module's own review calls. An error is the module's
    /// own sentence.
    pub review: fn(&App, i64, &str, &str, &str) -> Result<(), String>,
    /// What refreshing the job's results has cost so far.
    pub refresh_cost: fn(&App, i64) -> f64,
}

static PROVIDERS: Mutex<Vec<ResultsProvider>> = Mutex::new(Vec::new());

/// A results module plugs in here from its `on_start`.
pub fn register_results(p: ResultsProvider) {
    let mut v = PROVIDERS.lock().unwrap_or_else(|e| e.into_inner());
    if !v.iter().any(|x| std::ptr::fn_addr_eq(x.list, p.list)) {
        v.push(p);
    }
}

fn providers() -> Vec<ResultsProvider> {
    PROVIDERS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Every result of a job, from every results module.
pub fn results_of(app: &App, job_id: i64) -> Vec<Value> {
    let mut all: Vec<Value> = providers().iter().flat_map(|p| (p.list)(app, job_id)).collect();
    for r in &mut all {
        if r.get("openComments").is_none_or(Value::is_null) {
            r["openComments"] = json!(0);
        }
    }
    all
}

fn refresh_cost(app: &App, job_id: i64) -> f64 {
    providers().iter().map(|p| (p.refresh_cost)(app, job_id)).sum()
}

/// The job of the Bot's live run, if the run is tied to one.
pub fn current_job(app: &App, bot_id: &str) -> Option<i64> {
    let (mid, _) = app.current_task(bot_id)?;
    app.db.with(|c| job_of_message(c, mid))
}

/// Ties a run (the message that started it) to a job. Any role: a sprint note, or a direct request (B).
pub fn tie_run(c: &Connection, message_id: i64, piece_id: i64, bot_id: &str) {
    c.execute("INSERT OR IGNORE INTO job_runs (message_id, piece_id, bot_id, started_at) VALUES (?, ?, ?, ?)", params![message_id, piece_id, bot_id, now()]).ok();
}

/// The job a run belongs to: its tie, or the job its note names.
pub fn job_of_message(c: &Connection, message_id: i64) -> Option<i64> {
    let tied: Option<i64> = c.query_row("SELECT piece_id FROM job_runs WHERE message_id = ?", [message_id], |r| r.get(0)).optional().ok().flatten();
    tied.or_else(|| c.query_row("SELECT piece_id FROM room_notes WHERE message_id = ? AND piece_id IS NOT NULL", [message_id], |r| r.get(0)).optional().ok().flatten())
}

/// A result was added or changed state: a job with a result waiting is Ready to review; approving
/// the last one makes it Done.
pub fn result_changed(app: &App, job_id: i64) {
    let waiting = results_of(app, job_id).iter().any(|r| r["state"] == "review");
    let at = now();
    let room = app.db.with(|c| {
        if waiting {
            c.execute("UPDATE room_pieces SET state = 'review', stop_reason = NULL, updated_at = ? WHERE id = ? AND state IN ('working', 'done')", params![at, job_id]).ok();
        } else {
            c.execute("UPDATE room_pieces SET state = 'done', updated_at = ? WHERE id = ? AND state = 'review'", params![at, job_id]).ok();
        }
        room_of_piece(c, job_id)
    });
    progress(app, job_id);
    if let Some(room) = room {
        changed(app, &room);
    }
}

// ---------------------------------------------------------------------------
// Rows
// ---------------------------------------------------------------------------

/// What A2 stores on a job, beside the rooms fields.
#[derive(Clone, Debug)]
pub struct Stored {
    pub id: i64,
    pub room_id: String,
    pub n: i64,
    pub title: String,
    pub owner: String,
    pub state: String,
    pub stop_reason: Option<String>,
    pub ev_state: Option<String>,
    pub started_at: Option<i64>,
    pub progress_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub cost_usd: f64,
    pub runs: i64,
    pub stepped: bool,
}

const STORED_COLS: &str = "id, room_id, position, title, owner_bot, state, stop_reason, ev_state, started_at, progress_at, finished_at, cost_usd, runs, stepped";

fn stored_row(r: &Row) -> rusqlite::Result<Stored> {
    Ok(Stored {
        id: r.get(0)?,
        room_id: r.get(1)?,
        n: r.get(2)?,
        title: r.get(3)?,
        owner: r.get(4)?,
        state: r.get(5)?,
        stop_reason: r.get(6)?,
        ev_state: r.get(7)?,
        started_at: r.get(8)?,
        progress_at: r.get(9)?,
        finished_at: r.get(10)?,
        cost_usd: r.get(11)?,
        runs: r.get(12)?,
        stepped: r.get::<_, i64>(13)? != 0,
    })
}

pub fn stored(c: &Connection, piece_id: i64) -> Option<Stored> {
    c.query_row(&format!("SELECT {STORED_COLS} FROM room_pieces WHERE id = ?"), [piece_id], stored_row).optional().ok().flatten()
}

fn stored_of_room(c: &Connection, room_id: &str) -> Vec<Stored> {
    let Ok(mut s) = c.prepare(&format!("SELECT {STORED_COLS} FROM room_pieces WHERE room_id = ? ORDER BY position, id")) else { return vec![] };
    s.query_map([room_id], stored_row).map(|m| m.flatten().collect()).unwrap_or_default()
}

fn room_of_piece(c: &Connection, piece_id: i64) -> Option<String> {
    c.query_row("SELECT room_id FROM room_pieces WHERE id = ?", [piece_id], |r| r.get(0)).optional().ok().flatten()
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Check {
    pub text: String,
    pub done: bool,
}

pub fn checks_of(c: &Connection, piece_id: i64) -> Vec<Check> {
    let Ok(mut s) = c.prepare("SELECT text, done FROM job_checks WHERE piece_id = ? ORDER BY position, id") else { return vec![] };
    s.query_map([piece_id], |r| Ok(Check { text: r.get(0)?, done: r.get::<_, i64>(1)? != 0 })).map(|m| m.flatten().collect()).unwrap_or_default()
}

/// The checklist lines a Bot reads in the plan, under its job.
pub fn plan_checks(c: &Connection, piece_id: i64) -> String {
    checks_of(c, piece_id).iter().enumerate().map(|(i, k)| format!("     {}. [{}] {}\n", i + 1, if k.done { "x" } else { " " }, k.text)).collect()
}

// ---------------------------------------------------------------------------
// Status: the contract's table, with the stored review and stopped of A2
// ---------------------------------------------------------------------------

/// A job's card on Today, as the status needs it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Card {
    None,
    Open,
    Parked,
}

/// (status, stopReason, parked) for a job. `room_status` and `room_reason` are the sprint's.
pub fn status_of(state: &str, stop_reason: Option<&str>, card: Card, room_status: &str, room_reason: &str) -> (&'static str, Option<String>, bool) {
    let active = room_status == "active";
    let project_reason = || Some(if room_reason.is_empty() { "owner".to_string() } else { room_reason.to_string() });
    match state {
        "todo" | "waiting" => ("queued", None, false),
        "done" => ("done", None, false),
        "review" => ("review", None, false),
        "stopped" => ("stopped", Some(stop_reason.unwrap_or("owner").to_string()), false),
        "needs_you" => match card {
            Card::Open => ("needs_you", None, false),
            Card::Parked => ("needs_you", None, true),
            Card::None if active => ("working", None, false),
            Card::None => ("stopped", project_reason(), false),
        },
        // working
        _ if active => ("working", None, false),
        _ => ("stopped", project_reason(), false),
    }
}

/// A card still asks the owner: not answered, no finished draft, and (a board review) not decided, replaced or deleted.
pub fn card_open(q: &serde_json::Value) -> bool {
    !q["picked"].is_number()
        && q["draft"]["status"].as_str().is_none_or(|s| s == "pending")
        && q["artifact"]["status"].as_str().is_none_or(|s| s == "pending")
}

/// Like `card_open`, also verifying against the live `artifacts` row so deleted or decided
/// boards never keep a job stuck in `needs_you` if the card JSON fell behind.
pub fn card_open_for(app: &App, q: &serde_json::Value) -> bool {
    if !card_open(q) {
        return false;
    }
    if let Some(art_id) = q["artifact"]["id"].as_i64() {
        let live: Option<(String, Option<i64>)> = app.db.with(|c| {
            c.query_row("SELECT status, deleted_at FROM artifacts WHERE id = ?", [art_id], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()
                .ok()
                .flatten()
        });
        if let Some((status, deleted_at)) = live {
            return deleted_at.is_none() && status == "pending";
        }
    }
    true
}

/// The card state of every job of a room that has an open card.
pub(crate) fn cards_by_piece(app: &App, room_id: &str) -> HashMap<i64, Card> {
    let mut out = HashMap::new();
    for (row, m) in open_cards(app, Some(room_id)) {
        let Some(pid) = row.note_id.and_then(|n| app.db.with(|c| get_note(c, n))).and_then(|n| n.piece_id) else { continue };
        let card = if is_parked(app, m.id) { Card::Parked } else { Card::Open };
        // An open card wins over a parked one.
        if out.get(&pid) != Some(&Card::Open) {
            out.insert(pid, card);
        }
    }
    // Step B: cards asked in a direct request's run belong to that job.
    for (pid, mid) in app.db.with(|c| super::super::requests::cards_of_room(c, room_id)) {
        let open = app.db.message(mid).and_then(|m| m.question).is_some_and(|q| card_open_for(app, &q));
        let status = card_item_status(app, mid);
        if !open || status.as_deref() == Some("done") {
            continue;
        }
        let card = if status.as_deref() == Some("parked") { Card::Parked } else { Card::Open };
        if out.get(&pid) != Some(&Card::Open) {
            out.insert(pid, card);
        }
    }
    out
}

/// The status of one job, as every reader sees it.
pub fn job_status(app: &App, piece_id: i64) -> Option<(&'static str, Option<String>, bool)> {
    let (j, room) = app.db.with(|c| stored(c, piece_id).and_then(|j| get_room(c, &j.room_id).map(|r| (j, r))))?;
    let card = cards_by_piece(app, &room.id).get(&piece_id).copied().unwrap_or(Card::None);
    Some(status_of(&j.state, j.stop_reason.as_deref(), card, &room.status, &room.stop_reason))
}

/// The A2 fields of a job, to merge into the Job JSON (contract: "A2 fields").
pub fn a2_fields(app: &App, piece_id: i64) -> serde_json::Map<String, Value> {
    let (status, reason, _) = job_status(app, piece_id).unwrap_or(("queued", None, false));
    let mut m = a2_fields_for(app, piece_id, status);
    m.insert("stopReason".into(), json!(reason));
    m
}

/// No progress for this long on a working job: it is stuck (derived, never stored).
const STUCK_AFTER: i64 = 10 * 60 * 1000;

/// A working job with no sign of life for 10 minutes.
pub fn is_stuck(app: &App, piece_id: i64) -> bool {
    app.db.with(|c| stored(c, piece_id)).and_then(|j| j.progress_at.or(j.started_at)).is_some_and(|t| now() - t > STUCK_AFTER)
}

/// The A2 fields when the caller already knows the status (no `stopReason`).
pub fn a2_fields_for(app: &App, piece_id: i64, status: &str) -> serde_json::Map<String, Value> {
    let mut m = serde_json::Map::new();
    let Some((j, checks)) = app.db.with(|c| stored(c, piece_id).map(|j| (j, checks_of(c, piece_id)))) else { return m };
    let results = results_of(app, piece_id);
    let cost = j.cost_usd + refresh_cost(app, piece_id);
    m.insert("planning".into(), json!(status == "working" && !j.stepped));
    m.insert("startedAt".into(), json!(j.started_at));
    m.insert("progressAt".into(), json!(j.progress_at));
    m.insert("finishedAt".into(), json!(j.finished_at));
    m.insert("costUsd".into(), json!(if j.runs > 0 || cost > 0.0 { Some((cost * 10_000.0).round() / 10_000.0) } else { None }));
    m.insert("runs".into(), json!((j.runs > 0 || j.started_at.is_some()).then_some(j.runs)));
    m.insert("checklist".into(), json!(checks));
    // Contract v5: set only for a job stopped at an account limit.
    let limit = status == "stopped" && j.stop_reason.as_deref() == Some("limit");
    let resumes = if limit { app.db.with(|c| resumes_at(c, piece_id)) } else { None };
    // Contract v5: present only on a job stopped at a usage limit; absent reads as null.
    if limit {
        m.insert("resumesAt".into(), json!(resumes));
    }
    if let Some(t) = resumes {
        m.insert("line".into(), json!(format!("Paused until {}", local_time(app, t))));
    } else if limit {
        m.insert("line".into(), json!("Paused at the usage limit"));
    }
    m.insert("results".into(), json!(results));
    m
}

// ---------------------------------------------------------------------------
// Progress, events, reconcile
// ---------------------------------------------------------------------------

/// A sign of life on a job: at most once every 10 seconds. The first one also ends "planning".
pub fn progress(app: &App, piece_id: i64) {
    let at = now();
    let (first, moved) = app.db.with(|c| {
        let first = c.execute("UPDATE room_pieces SET stepped = 1 WHERE id = ? AND stepped = 0", [piece_id]).unwrap_or(0) > 0;
        let moved = c.execute("UPDATE room_pieces SET progress_at = ? WHERE id = ? AND (progress_at IS NULL OR progress_at <= ?)", params![at, piece_id, at - PROGRESS_EVERY]).unwrap_or(0) > 0;
        (first, moved)
    });
    if first || moved {
        send_job(app, piece_id);
    }
}

/// The live `job` event.
fn send_job(app: &App, piece_id: i64) {
    let Some(j) = app.db.with(|c| stored(c, piece_id)) else { return };
    let (status, _, _) = job_status(app, piece_id).unwrap_or(("queued", None, false));
    // A Bot's hidden project (step B) is not a sprint.
    let project = (!app.db.with(|c| super::super::requests::is_solo(c, &j.room_id))).then_some(j.room_id.clone());
    app.send(json!({ "type": "job", "jobId": j.id, "projectId": project, "status": status, "progressAt": j.progress_at, "planning": status == "working" && !j.stepped }));
}

#[allow(clippy::too_many_arguments)]
fn add_event(c: &Connection, room_id: &str, piece_id: Option<i64>, kind: &str, text: &str, bot: Option<&str>, by_owner: bool, at: i64) {
    c.execute(
        "INSERT INTO room_events (room_id, piece_id, kind, text, bot_id, by_owner, at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        params![room_id, piece_id, kind, text, bot, by_owner as i64, at],
    )
    .ok();
}

/// The sentence for a job's new state, in on-screen words. None: no event (not started, waiting).
fn status_sentence(owner: &str, j: &Stored, from: Option<&str>) -> Option<(String, bool)> {
    let job = format!("#{}: {}", j.n, j.title);
    Some(match j.state.as_str() {
        "working" => match from {
            None | Some("todo") | Some("waiting") => (format!("{owner} started {job}"), false),
            _ => (format!("{owner} is working on {job} again"), false),
        },
        "needs_you" => (format!("{owner} needs you on {job}"), false),
        "review" => (format!("{owner} has {job} ready to review"), false),
        "done" => (format!("{owner} finished {job}"), false),
        "stopped" => match j.stop_reason.as_deref() {
            Some("error") => (format!("A run failed on {job}"), false),
            Some("limit") => (format!("{job} waits for the account limit to reset"), false),
            _ => (format!("You stopped {job}"), true),
        },
        _ => return None,
    })
}

/// Brings the stored times, the events and the live events up to date with what changed in a sprint.
/// Called from `rooms::changed`, so every change goes through it. Safe to call any number of times.
pub fn reconcile(app: &App, room_id: &str) {
    let Some(room) = app.db.with(|c| get_room(c, room_id)) else { return };
    let jobs = app.db.with(|c| stored_of_room(c, room_id));
    let names: HashMap<String, String> = app.db.bots().into_iter().map(|b| (b.id, b.name)).collect();
    let name = |id: &str| names.get(id).cloned().unwrap_or_else(|| "A Bot".into());
    // A job said done while one of its results waits for review is Ready to review instead.
    let review_ids: Vec<i64> = jobs.iter().filter(|j| j.state == "done" && j.ev_state.as_deref() != Some("done")).filter(|j| results_of(app, j.id).iter().any(|r| r["state"] == "review")).map(|j| j.id).collect();
    let mut sent: Vec<i64> = Vec::new();
    let at = now();
    app.db.with(|c| {
        for id in &review_ids {
            c.execute("UPDATE room_pieces SET state = 'review' WHERE id = ? AND state = 'done'", [id]).ok();
        }
        for j in stored_of_room(c, room_id) {
            if j.ev_state.as_deref() == Some(j.state.as_str()) {
                continue;
            }
            match j.state.as_str() {
                "working" => {
                    c.execute("UPDATE room_pieces SET started_at = COALESCE(started_at, ?), finished_at = NULL, stop_reason = NULL WHERE id = ?", params![at, j.id]).ok();
                }
                "done" | "stopped" => {
                    c.execute("UPDATE room_pieces SET finished_at = ? WHERE id = ?", params![at, j.id]).ok();
                }
                "review" | "needs_you" => {
                    c.execute("UPDATE room_pieces SET stop_reason = NULL, finished_at = NULL WHERE id = ?", [j.id]).ok();
                }
                _ => {}
            }
            if j.state != "stopped" {
                c.execute("UPDATE room_pieces SET stop_reason = NULL, resumes_at = NULL WHERE id = ?", [j.id]).ok();
            }
            if let Some((text, by_owner)) = status_sentence(&name(&j.owner), &j, j.ev_state.as_deref()) {
                add_event(c, room_id, Some(j.id), "status", &text, Some(&j.owner), by_owner, at);
            }
            // A new job, or one put back to "not started", is not a sign of life.
            if j.ev_state.is_some() && !matches!(j.state.as_str(), "todo" | "waiting") {
                c.execute("UPDATE room_pieces SET progress_at = ? WHERE id = ?", params![at, j.id]).ok();
            }
            c.execute("UPDATE room_pieces SET ev_state = state WHERE id = ?", [j.id]).ok();
            sent.push(j.id);
        }
        // The project: paused, working again, closed.
        let (ev_status, ev_decision): (String, i64) =
            c.query_row("SELECT status, decision_id FROM room_ev WHERE room_id = ?", [room_id], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten().unwrap_or_default();
        if ev_status != room.status {
            let line = match (room.status.as_str(), room.stop_reason.as_str()) {
                ("paused", "budget") => Some((format!("This sprint stopped at its {} budget", usage::money(room.budget)), false)),
                ("paused", "notes") => Some((format!("This sprint stopped at {} notes", room.note_cap), false)),
                ("paused", "owner" | "") => Some(("You paused this sprint".to_string(), true)),
                ("paused", _) => Some(("This sprint paused".to_string(), false)),
                ("active", _) if !ev_status.is_empty() => Some(("The sprint is working again".to_string(), true)),
                ("done", _) => Some(("The sprint is closed".to_string(), false)),
                _ => None,
            };
            if let Some((text, by_owner)) = line {
                add_event(c, room_id, None, "project", &text, Some(&room.lead), by_owner, at);
            }
            // Every open job's derived status moved with the sprint.
            for j in stored_of_room(c, room_id) {
                if !matches!(j.state.as_str(), "done") && !sent.contains(&j.id) {
                    sent.push(j.id);
                }
            }
        }
        // Decisions made without the owner.
        let decisions: Vec<(i64, String, String, Option<i64>)> = c
            .prepare("SELECT id, by_bot, text, piece_id FROM room_decisions WHERE room_id = ? AND id > ? ORDER BY id")
            .and_then(|mut s| s.query_map(params![room_id, ev_decision], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|m| m.flatten().collect()))
            .unwrap_or_default();
        let mut last_decision = ev_decision;
        for (id, by, text, piece) in decisions {
            add_event(c, room_id, piece, "decision", &format!("{} decided: {}", name(&by), clip(&text, 200)), Some(&by), false, at);
            last_decision = id;
        }
        c.execute(
            "INSERT INTO room_ev (room_id, status, decision_id) VALUES (?1, ?2, ?3) ON CONFLICT(room_id) DO UPDATE SET status = ?2, decision_id = ?3",
            params![room_id, room.status, last_decision],
        )
        .ok();
        // Notes about a job are signs of life too.
        c.execute(
            "UPDATE room_pieces SET progress_at = (SELECT MAX(created_at) FROM room_notes n WHERE n.piece_id = room_pieces.id)
             WHERE room_id = ? AND (SELECT MAX(created_at) FROM room_notes n WHERE n.piece_id = room_pieces.id) > COALESCE(progress_at, 0)",
            [room_id],
        )
        .ok();
    });
    for id in sent {
        send_job(app, id);
    }
}

/// When a job stopped at a limit starts again.
pub fn resumes_at(c: &Connection, piece_id: i64) -> Option<i64> {
    c.query_row("SELECT resumes_at FROM room_pieces WHERE id = ? AND state = 'stopped' AND stop_reason = 'limit'", [piece_id], |r| r.get(0)).ok().flatten()
}

/// "3:40 PM" in the owner's time zone (the timezone setting).
pub fn local_time(app: &App, ms: i64) -> String {
    let off = super::super::waiting::tz_offset_secs(&super::super::settings::get(app, "timezone").unwrap_or_default());
    let tz = chrono::FixedOffset::east_opt(off).unwrap_or(chrono::FixedOffset::east_opt(0).unwrap());
    let t = chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&tz);
    t.format("%-I:%M %p").to_string()
}

/// The first job stopped at a limit whose reset time has come starts again, with one note to its owner
/// Bot. One per call (every 30 seconds), so jobs do not all start at the reset second (contract v6).
/// A sprint that is paused (its budget, its note limit, the owner) or closed waits; a job the owner
/// stopped meanwhile has reason "owner"; a held job has resumesAt null. Returns how many started.
pub fn restart_due(app: &Arc<App>) -> usize {
    let due: Vec<i64> = app.db.with(|c| {
        c.prepare(
            "SELECT p.id FROM room_pieces p JOIN rooms r ON r.id = p.room_id
             WHERE p.state = 'stopped' AND p.stop_reason = 'limit' AND p.resumes_at <= ? AND r.status = 'active' ORDER BY p.resumes_at, p.id",
        )
        .and_then(|mut s| s.query_map([now()], |r| r.get(0)).map(|m| m.flatten().collect()))
        .unwrap_or_default()
    });
    let mut n = 0;
    for id in due.into_iter().take(1) {
        let Ok((j, room)) = job_or_404(app, id) else { continue };
        app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'working', stop_reason = NULL, resumes_at = NULL, updated_at = ? WHERE id = ?", params![now(), id]).ok());
        let held: Vec<i64> = app.db.with(|c| {
            c.prepare("SELECT id FROM room_notes WHERE piece_id = ? AND delivered = 0 AND to_bot IS NOT NULL ORDER BY id")
                .and_then(|mut s| s.query_map([id], |r| r.get(0)).map(|m| m.flatten().collect()))
                .unwrap_or_default()
        });
        for h in held {
            deliver(app, h);
        }
        let _ = job_note(app, &room, &j, &format!("The usage limit has reset. Carry on with #{}.", j.n));
        changed(app, &room.id);
        n += 1;
    }
    super::super::limits::clear_done_alerts(app);
    n
}

/// Jobs waiting for a limit to reset, owned by Bots on this harness: (job id, resumesAt).
pub fn limit_waiting(app: &App, harness: &str) -> Vec<(i64, Option<i64>)> {
    let bots: Vec<String> = app.db.bots().into_iter().filter(|b| b.harness == harness).map(|b| b.id).collect();
    app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id, owner_bot, resumes_at FROM room_pieces WHERE state = 'stopped' AND stop_reason = 'limit' ORDER BY id") else { return vec![] };
        s.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<i64>>(2)?)))
            .map(|m| m.flatten().filter(|(_, b, _)| bots.contains(b)).map(|(id, _, t)| (id, t)).collect())
            .unwrap_or_default()
    })
}

/// The owner held the restart: these jobs wait for Resume (resumesAt null).
pub fn hold_limit_jobs(app: &App, ids: &[i64]) {
    let rooms: Vec<String> = app.db.with(|c| {
        ids.iter()
            .filter_map(|id| {
                c.execute("UPDATE room_pieces SET resumes_at = NULL WHERE id = ? AND state = 'stopped' AND stop_reason = 'limit'", [id]).ok();
                room_of_piece(c, *id)
            })
            .collect()
    });
    for r in rooms {
        changed(app, &r);
    }
}

// ---------------------------------------------------------------------------
// Owner routes: review, stop, resume
// ---------------------------------------------------------------------------

fn job_or_404(app: &App, id: i64) -> Result<(Stored, Room), ApiError> {
    app.db.with(|c| stored(c, id).and_then(|j| get_room(c, &j.room_id).map(|r| (j, r)))).ok_or_else(|| not_found("Job"))
}

/// One note from the owner to the job's owner Bot, about the job (so its run is the job's).
fn job_note(app: &Arc<App>, room: &Room, j: &Stored, text: &str) -> Result<Posted, ApiError> {
    post_note(
        app,
        &room.id,
        NoteReq { from: None, to: Some(j.owner.clone()), kind: "ask", text: clip(text, OWNER_CHARS), piece: Some(j.n), re: None, file: None, result: String::new(), options: vec![], capped: false },
    )
}

/// `POST /api/jobs/{id}/review { resultId, action: "approve" | "changes" | "reject" | "comment", text?, comments? }`
async fn review_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    review_job(&app, id, &v)
}

pub(super) fn review_job(app: &Arc<App>, id: i64, v: &Value) -> Result<Json<Value>, ApiError> {
    remember(app);
    let (j, room) = job_or_404(app, id)?;
    let result_id = v["resultId"].as_str().map(str::trim).unwrap_or("").to_string();
    if result_id.is_empty() {
        return Err(bad("Say which result with resultId."));
    }
    let action = v["action"].as_str().unwrap_or("");
    if !matches!(action, "approve" | "changes" | "reject" | "comment") {
        return Err(bad("The action must be approve, changes, reject or comment."));
    }
    let text = text_of(v, "text");
    let comments = owner_comments(v)?;
    if action == "changes" && text.is_empty() && comments.is_empty() {
        return Err(bad("Say what to change."));
    }
    if action == "comment" && comments.is_empty() && text.is_empty() {
        return Err(bad("Write a comment first."));
    }
    if text.chars().count() > OWNER_CHARS {
        return Err(bad(format!("Too long: {} characters. Keep it to 500 characters or fewer.", text.chars().count())));
    }
    if room.status == "done" {
        return Err(conflict("This sprint is closed."));
    }
    let results = results_of(app, id);
    let result = results.iter().find(|r| r["id"].as_str() == Some(result_id.as_str()) || r["id"].as_i64().is_some_and(|n| n.to_string() == result_id)).ok_or_else(|| not_found("Result"))?;
    if result["state"] == "rejected" {
        return Err(conflict("This result was rejected."));
    }
    let provider = providers().into_iter().find(|p| (p.list)(app, id).iter().any(|r| r["id"] == result["id"])).ok_or_else(|| not_found("Result"))?;
    // The owner's draft comments are kept by the module that keeps the board (contract v8).
    if !comments.is_empty()
        && let Some(store) = comment_store()
    {
        store(app, id, &result_id, &comments).map_err(bad)?;
    }
    if action != "comment" {
        (provider.review)(app, id, &result_id, action, &text).map_err(bad)?;
    }
    let title = clip(result["title"].as_str().unwrap_or("the result"), 80);
    let head = match action {
        "approve" => format!("The owner approved \"{title}\" (#{})", j.n),
        "changes" => format!("The owner asked for changes to \"{title}\" (#{})", j.n),
                _ => format!("The owner commented on \"{title}\" (#{})", j.n),
    };
    // Approve with nothing to say needs no note; every other action is one note, so one run.
    let say = !(action == "approve" && text.is_empty() && comments.is_empty());
    let note = review_note(&head, &text, &comments);
    match action {
        "changes" => {
            app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'working', stop_reason = NULL, updated_at = ? WHERE id = ? AND state IN ('review', 'done', 'stopped')", params![now(), id]).ok());
            job_note(app, &room, &j, &note)?;
        }
        "reject" => {
            // A reject starts no Bot run (contract v8). Refreshing stopped in the board's module; the
            // last open result rejected stops the job calmly. Comments sent with it stay on the board.
            if !results_of(app, id).iter().any(|r| matches!(r["state"].as_str(), Some("review" | "changes"))) {
                stop_rejected(app, &j);
            }
        }
        _ if say => {
            job_note(app, &room, &j, &note)?;
        }
        _ => {}
    }
    result_changed(app, id);
    Ok(Json(json!({ "ok": true, "status": job_status(app, id).map(|s| s.0) })))
}

/// Stores the owner's comments on one board: `(app, job, resultId, [{ x, y, text }])`.
pub type CommentStore = fn(&App, i64, &str, &[Value]) -> Result<(), String>;
static COMMENTS: Mutex<Option<CommentStore>> = Mutex::new(None);

/// The module that keeps boards plugs its comment store in here from its `on_start`.
pub fn register_comments(f: CommentStore) {
    *COMMENTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
}

fn comment_store() -> Option<CommentStore> {
    *COMMENTS.lock().unwrap_or_else(|e| e.into_inner())
}

const MAX_COMMENTS: usize = 20;
const COMMENT_CHARS: usize = 500;
/// A comment in the owner Bot's note is cut to this; the whole comment stays on the board.
const NOTE_COMMENT_CHARS: usize = 140;

/// The owner's draft comments, checked: `[{ x, y, text }]`, x and y numbers or null.
fn owner_comments(v: &Value) -> Result<Vec<Value>, ApiError> {
    let Some(list) = v.get("comments").filter(|c| !c.is_null()) else { return Ok(vec![]) };
    let list = list.as_array().ok_or_else(|| bad("comments must be a list."))?;
    if list.len() > MAX_COMMENTS {
        return Err(bad(format!("Too many comments: {}. Send {MAX_COMMENTS} at most.", list.len())));
    }
    let mut out = vec![];
    for c in list {
        let text = c["text"].as_str().map(str::trim).unwrap_or("");
        if text.is_empty() {
            return Err(bad("A comment has no text."));
        }
        if text.chars().count() > COMMENT_CHARS {
            return Err(bad(format!("A comment is too long: {} characters. Keep each to {COMMENT_CHARS}.", text.chars().count())));
        }
        let pos = |k: &str| -> Result<Value, ApiError> {
            match &c[k] {
                Value::Null => Ok(Value::Null),
                Value::Number(n) if n.as_f64().is_some_and(f64::is_finite) => Ok(Value::Number(n.clone())),
                _ => Err(bad(format!("A comment's {k} must be a number or null."))),
            }
        };
        out.push(json!({ "x": pos("x")?, "y": pos("y")?, "text": text }));
    }
    Ok(out)
}

/// One note for the owner Bot: what the owner did, what they wrote, and their comments, inside the
/// owner's 500 characters. Comments that do not fit stay on the board.
fn review_note(head: &str, text: &str, comments: &[Value]) -> String {
    let mut s = head.to_string();
    if text.is_empty() {
        s.push('.');
    } else {
        s.push_str(&format!(": {text}"));
    }
    for (i, c) in comments.iter().enumerate() {
        let at = match (c["x"].as_f64(), c["y"].as_f64()) {
            (Some(x), Some(y)) => format!(" at {}, {}", trim_num(x), trim_num(y)),
            _ => String::new(),
        };
        let line = format!(" Comment{at}: {}", clip(c["text"].as_str().unwrap_or(""), NOTE_COMMENT_CHARS));
        let left = comments.len() - i;
        let tail = format!(" {left} more comment{} on the board.", if left == 1 { "" } else { "s" });
        if s.chars().count() + line.chars().count() + tail.chars().count() > OWNER_CHARS {
            s.push_str(&tail);
            break;
        }
        s.push_str(&line);
    }
    s
}

fn trim_num(n: f64) -> String {
    let s = format!("{n:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The owner rejected the last open result: the job stops with reason owner, its live run stops and
/// its queued notes wait for Resume.
fn stop_rejected(app: &App, j: &Stored) {
    app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'stopped', stop_reason = 'owner', resumes_at = NULL, updated_at = ? WHERE id = ? AND state != 'done'", params![now(), j.id]).ok());
    if let Some((mid, _)) = app.current_task(&j.owner)
        && app.db.with(|c| job_of_message(c, mid)) == Some(j.id)
    {
        app.stop_run(&j.owner, mid, "stopped");
    }
    pull_job_notes(app, j);
}

/// `POST /api/jobs/{id}/stop`: stops the job's live run and keeps its notes until Resume.
async fn stop_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    stop_job(&app, id)
}

pub(super) fn stop_job(app: &Arc<App>, id: i64) -> Result<Json<Value>, ApiError> {
    remember(app);
    let (j, room) = job_or_404(app, id)?;
    if room.status == "done" {
        return Err(conflict("This sprint is closed."));
    }
    let limit_stopped = j.state == "stopped" && j.stop_reason.as_deref() == Some("limit");
    if matches!(j.state.as_str(), "done" | "stopped") && !limit_stopped {
        return Err(conflict(if j.state == "done" { "This job is done." } else { "This job is already stopped." }));
    }
    let at = now();
    app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'stopped', stop_reason = 'owner', resumes_at = NULL, updated_at = ? WHERE id = ?", params![at, id]).ok());
    if limit_stopped {
        // Same state, new reason: the event trail says the owner stopped it.
        app.db.with(|c| c.execute("UPDATE room_pieces SET ev_state = 'stopped_limit' WHERE id = ?", [id]).ok());
    }
    // Its live run stops. Queued notes about it wait for Resume.
    if let Some((mid, _)) = app.current_task(&j.owner)
        && app.db.with(|c| job_of_message(c, mid)) == Some(id)
    {
        app.stop_run(&j.owner, mid, "stopped");
    }
    pull_job_notes(app, &j);
    activity::log(app, Some(&j.owner), "control", &format!("Job stopped in {}: #{} {}", room.name, j.n, j.title), None, Some(&room.id));
    changed(app, &room.id);
    Ok(Json(json!({ "ok": true, "status": "stopped" })))
}

/// Takes the job's queued notes out of its owner's queue; they go out again on Resume.
fn pull_job_notes(app: &App, j: &Stored) {
    let rows: Vec<(i64, i64)> = app.db.with(|c| {
        let Ok(mut s) = c.prepare(
            "SELECT n.id, n.message_id FROM room_notes n JOIN messages m ON m.id = n.message_id
             WHERE n.piece_id = ? AND n.delivered = 1 AND n.to_bot = ? AND m.status = 'queued'",
        ) else {
            return vec![];
        };
        s.query_map(params![j.id, j.owner], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for (note, message) in rows {
        if app.take_queued(&j.owner, message) {
            app.db.set_status(message, "paused");
            app.db.with(|c| c.execute("UPDATE room_notes SET delivered = 0 WHERE id = ?", [note]).ok());
        }
    }
}

/// `POST /api/jobs/{id}/resume`: the job is working again and its owner Bot hears "Carry on with #n."
async fn resume_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    resume_job(&app, id)
}

pub(super) fn resume_job(app: &Arc<App>, id: i64) -> Result<Json<Value>, ApiError> {
    remember(app);
    let (j, room) = job_or_404(app, id)?;
    match room.status.as_str() {
        "active" => {}
        "paused" => return Err(conflict("This sprint is paused. Resume the sprint first.")),
        _ => return Err(conflict("This sprint is closed.")),
    }
    if j.state != "stopped" {
        return Err(conflict("This job is not stopped."));
    }
    app.db.with(|c| c.execute("UPDATE room_pieces SET state = 'working', stop_reason = NULL, resumes_at = NULL, limit_strikes = 0, updated_at = ? WHERE id = ?", params![now(), id]).ok());
    // Notes that were held for the job go out first, in order, then the owner's word.
    let held: Vec<i64> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id FROM room_notes WHERE piece_id = ? AND delivered = 0 AND to_bot IS NOT NULL ORDER BY id") else { return vec![] };
        s.query_map([id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for n in held {
        deliver(app, n);
    }
    job_note(app, &room, &j, &format!("Carry on with #{}.", j.n))?;
    activity::log(app, Some(&j.owner), "control", &format!("Job resumed in {}: #{} {}", room.name, j.n, j.title), None, Some(&room.id));
    changed(app, &room.id);
    Ok(Json(json!({ "ok": true, "status": "working" })))
}

/// `GET /api/jobs/{id}/a2`: the A2 fields and the job's events, for the job page until the A1 job
/// route carries them.
async fn a2_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let (j, _) = job_or_404(&app, id)?;
    let (status, _, parked) = job_status(&app, id).unwrap_or(("queued", None, false));
    let mut m = a2_fields(&app, id);
    m.insert("id".into(), json!(j.id));
    m.insert("status".into(), json!(status));
    m.insert("parked".into(), json!(parked));
    let events: Vec<Value> = app.db.with(|c| {
        c.prepare("SELECT id, kind, text, bot_id, at FROM room_events WHERE piece_id = ? ORDER BY at, id")
            .and_then(|mut s| s.query_map([id], |r| Ok(json!({ "id": format!("e{}", r.get::<_, i64>(0)?), "kind": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)?, "botId": r.get::<_, Option<String>>(3)?, "at": r.get::<_, i64>(4)? }))).map(|m| m.flatten().collect()))
            .unwrap_or_default()
    });
    m.insert("events".into(), json!(events));
    Ok(Json(Value::Object(m)))
}

// ---------------------------------------------------------------------------
// The chat with the lead Bot
// ---------------------------------------------------------------------------

/// True when `note_id` is a note the owner typed in the sprint box.
pub fn is_typed(c: &Connection, note_id: i64) -> bool {
    c.query_row("SELECT typed FROM room_notes WHERE id = ?", [note_id], |r| r.get::<_, i64>(0)).is_ok_and(|t| t != 0)
}

/// Marks a note as typed by the owner in the sprint box, and rewrites the lead's message so it says
/// how to answer (the message was written when the note was stored).
pub(super) fn mark_typed(app: &App, note_id: i64) {
    app.db.with(|c| c.execute("UPDATE room_notes SET typed = 1 WHERE id = ?", [note_id]).ok());
    let Some((room, note)) = app.db.with(|c| get_note(c, note_id).and_then(|n| get_room(c, &n.room_id).map(|r| (r, n)))) else { return };
    if let Some(m) = note.message_id.and_then(|id| app.db.message(id)) {
        app.db.set_message_text(m.id, &message_text(app, &room, &note));
    }
}

/// The words and characters a note may have: the lead answering the owner gets 120 words.
pub fn note_limits(c: &Connection, kind: &str, re: Option<i64>, from: Option<&str>, lead: &str) -> (usize, usize) {
    if kind == "answer" && from == Some(lead) && re.is_some_and(|r| is_typed(c, r)) { (ANSWER_WORDS, ANSWER_CHARS) } else { (NOTE_WORDS, NOTE_CHARS) }
}

/// The line under an owner's typed note in the lead's message: how to answer.
pub(super) fn answer_hint(room: &Room, note: &Note) -> String {
    format!(
        "The owner wrote this to you. Answer them once: botctl room note \"{}\" --to owner --type answer --re {} --text \"<120 words at most>\". Do the work with the other room commands.\n",
        room.name, note.id
    )
}

/// The line under a note about the reader's own piece: name it, and keep its checklist.
pub(super) fn piece_hint(room: &Room, n: i64) -> String {
    format!("Piece #{n} is yours: add --piece {n} to notes about it. Keep its checklist: botctl room check \"{}\" --job {n} add \"<step>\", then done <line>.\n", room.name)
}

#[derive(serde::Deserialize)]
struct ChatQ {
    before: Option<String>,
    limit: Option<usize>,
}

/// One row of the sprint chat, before it becomes JSON. Sorted by (at, order, n).
struct Row2 {
    at: i64,
    order: u8,
    n: i64,
    v: Value,
}

fn chat_rows(app: &App, room: &Room) -> Vec<Row2> {
    let mut rows: Vec<Row2> = Vec::new();
    struct N {
        id: i64,
        from: Option<String>,
        kind: String,
        text: String,
        piece: Option<i64>,
        re: Option<i64>,
        file: Option<String>,
        typed: bool,
        at: i64,
    }
    type Event = (i64, Option<i64>, String, String, Option<String>, i64);
    type CardRef = (i64, Option<i64>);
    let (notes, events, cards): (Vec<N>, Vec<Event>, Vec<CardRef>) = app.db.with(|c| {
        let notes = c
            .prepare(
                "SELECT n.id, n.from_bot, n.kind, n.text, n.piece_id, n.reply_to, n.file, n.typed, n.created_at FROM room_notes n
                 WHERE n.room_id = ?1 AND (n.typed = 1 OR (n.kind = 'answer' AND n.from_bot IS NOT NULL AND n.to_bot IS NULL
                   AND EXISTS (SELECT 1 FROM room_notes o WHERE o.id = n.reply_to AND o.typed = 1)))",
            )
            .and_then(|mut s| {
                s.query_map([&room.id], |r| {
                    Ok(N { id: r.get(0)?, from: r.get(1)?, kind: r.get(2)?, text: r.get(3)?, piece: r.get(4)?, re: r.get(5)?, file: r.get(6)?, typed: r.get::<_, i64>(7)? != 0, at: r.get(8)? })
                })
                .map(|m| m.flatten().collect())
            })
            .unwrap_or_default();
        let events = c
            .prepare("SELECT id, piece_id, kind, text, bot_id, at FROM room_events WHERE room_id = ?")
            .and_then(|mut s| s.query_map([&room.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map(|m| m.flatten().collect()))
            .unwrap_or_default();
        let cards = c
            .prepare("SELECT k.message_id, n.piece_id FROM room_cards k LEFT JOIN room_notes n ON n.id = k.note_id WHERE k.room_id = ?")
            .and_then(|mut s| s.query_map([&room.id], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()))
            .unwrap_or_default();
        (notes, events, cards)
    });
    for n in notes {
        let (kind, order) = if n.typed { ("you", 0) } else { ("lead", 1) };
        let _ = &n.kind;
        rows.push(Row2 {
            at: n.at,
            order,
            n: n.id,
            v: json!({ "id": format!("n{}", n.id), "kind": kind, "at": n.at, "text": n.text, "noteId": n.id, "botId": n.from, "jobId": n.piece, "replyTo": n.re.map(|r| format!("n{r}")), "file": n.file }),
        });
    }
    for (id, piece, kind, text, bot, at) in events {
        rows.push(Row2 { at, order: 2, n: id, v: json!({ "id": format!("e{id}"), "kind": "event", "event": kind, "at": at, "text": text, "botId": bot, "jobId": piece }) });
    }
    let open: Vec<i64> = open_cards(app, Some(&room.id)).iter().map(|(_, m)| m.id).collect();
    for (mid, piece) in cards {
        let Some(m) = app.db.message(mid) else { continue };
        let q = m.question.clone().unwrap_or_default();
        let parked = is_parked(app, m.id);
        rows.push(Row2 {
            at: m.created_at,
            order: 3,
            n: mid,
            v: json!({
                "id": format!("c{mid}"), "kind": "card", "at": m.created_at, "text": q["title"], "botId": m.bot_id, "jobId": piece,
                "card": { "messageId": m.id, "title": q["title"], "detail": q["detail"], "options": q["options"], "picked": q["picked"], "answer": q["answer"], "open": open.contains(&m.id), "parked": parked },
            }),
        });
    }
    rows.sort_by_key(|r| (r.at, r.order, r.n));
    rows
}

/// What the owner has not seen in a project: the lead's answers and events the owner did not cause.
pub fn unread(c: &Connection, room_id: &str) -> i64 {
    let seen: i64 = c.query_row("SELECT seen_at FROM room_seen WHERE room_id = ?", [room_id], |r| r.get(0)).unwrap_or(0);
    let answers: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM room_notes n WHERE n.room_id = ?1 AND n.kind = 'answer' AND n.from_bot IS NOT NULL AND n.to_bot IS NULL AND n.created_at > ?2
             AND EXISTS (SELECT 1 FROM room_notes o WHERE o.id = n.reply_to AND o.typed = 1)",
            params![room_id, seen],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let events: i64 = c.query_row("SELECT COUNT(*) FROM room_events WHERE room_id = ? AND by_owner = 0 AND at > ?", params![room_id, seen], |r| r.get(0)).unwrap_or(0);
    answers + events
}

/// The owner's typed note the lead is running on right now, if any (the chat shows a thinking bubble).
fn lead_busy_on(app: &App, room: &Room) -> Option<i64> {
    let (mid, role) = app.current_task(&room.lead)?;
    if role != "room" {
        return None;
    }
    let note = note_by_message(app, mid).filter(|n| n.room_id == room.id)?;
    app.db.with(|c| is_typed(c, note.id)).then_some(note.id)
}

/// `GET /api/rooms/{id}/chat?before=<id>&limit=50`: the sprint chat, oldest first.
async fn chat_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Query(q): Query<ChatQ>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    chat_page(&app, &id, q.before.as_deref(), q.limit)
}

pub(super) fn chat_page(app: &App, room_id: &str, before: Option<&str>, limit: Option<usize>) -> Result<Json<Value>, ApiError> {
    let room = app.db.with(|c| get_room(c, room_id)).ok_or_else(|| not_found("Sprint"))?;
    let limit = limit.unwrap_or(CHAT_PAGE).clamp(1, CHAT_MAX);
    let mut rows = chat_rows(app, &room);
    if let Some(b) = before.map(str::trim).filter(|b| !b.is_empty()) {
        let i = rows.iter().position(|r| r.v["id"].as_str() == Some(b)).ok_or_else(|| bad("No such chat row to page from."))?;
        rows.truncate(i);
    }
    let more = rows.len() > limit;
    let items: Vec<Value> = rows.split_off(rows.len().saturating_sub(limit)).into_iter().map(|r| r.v).collect();
    let unread = app.db.with(|c| unread(c, &room.id));
    Ok(Json(json!({ "items": items, "more": more, "unread": unread, "leadBusyOn": lead_busy_on(app, &room).map(|n| format!("n{n}")), "lead": room.lead })))
}

/// `POST /api/rooms/{id}/seen`: the owner opened the sprint.
async fn seen_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    mark_seen(&app, &id)?;
    Ok(Json(json!({ "ok": true })))
}

pub(super) fn mark_seen(app: &App, room_id: &str) -> Result<(), ApiError> {
    app.db.with(|c| get_room(c, room_id)).ok_or_else(|| not_found("Sprint"))?;
    let had = app.db.with(|c| unread(c, room_id)) > 0;
    app.db.with(|c| {
        c.execute("INSERT INTO room_seen (room_id, seen_at) VALUES (?1, ?2) ON CONFLICT(room_id) DO UPDATE SET seen_at = ?2", params![room_id, now()]).ok()
    });
    if had {
        app.send(json!({ "type": "room", "roomId": room_id }));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The checklist: `botctl room check "<room>" --job N add "<text>" | done K | undo K`
// ---------------------------------------------------------------------------

async fn check_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    bot_check(&app, &v)
}

pub(super) fn bot_check(app: &Arc<App>, v: &Value) -> Result<String, ApiError> {
    let (from, room) = bot_and_room(app, v)?;
    need_active(&room)?;
    let n = number_of(v, "job")?.ok_or_else(|| bad("Name the job with --job."))?;
    let piece = app.db.with(|c| piece_at(c, &room.id, n)).ok_or_else(|| bad(format!("There is no job #{n} in this room.")))?;
    if piece.owner != from.id {
        return Err(forbidden("Only the job's owner can change its checklist."));
    }
    let action = v["action"].as_str().unwrap_or("");
    let out = match action {
        "add" => {
            let text = text_of(v, "text");
            if text.is_empty() {
                return Err(bad("A checklist line needs text."));
            }
            if text.chars().count() > CHECK_CHARS {
                return Err(bad("Too long. A checklist line is 80 characters at most."));
            }
            app.db.with(|c| -> Result<(), ApiError> {
                let count: i64 = c.query_row("SELECT COUNT(*) FROM job_checks WHERE piece_id = ?", [piece.id], |r| r.get(0)).unwrap_or(0);
                if count as usize >= CHECKS_MAX {
                    return Err(bad("A checklist has 12 lines at most."));
                }
                c.execute("INSERT INTO job_checks (piece_id, text, done, position) VALUES (?, ?, 0, ?)", params![piece.id, text, count + 1]).ok();
                Ok(())
            })?;
            format!("Added to #{n}'s checklist.")
        }
        "done" | "undo" => {
            let k = number_of(v, "line")?.ok_or_else(|| bad("Name the checklist line number."))?;
            let ids: Vec<i64> = app.db.with(|c| {
                c.prepare("SELECT id FROM job_checks WHERE piece_id = ? ORDER BY position, id")
                    .and_then(|mut s| s.query_map([piece.id], |r| r.get(0)).map(|m| m.flatten().collect()))
                    .unwrap_or_default()
            });
            let id = usize::try_from(k).ok().and_then(|k| k.checked_sub(1)).and_then(|i| ids.get(i)).ok_or_else(|| bad(format!("There is no line {k} on #{n}'s checklist.")))?;
            app.db.with(|c| c.execute("UPDATE job_checks SET done = ? WHERE id = ?", params![(action == "done") as i64, id]).ok());
            format!("Line {k} on #{n} is {}.", if action == "done" { "ticked" } else { "open again" })
        }
        _ => return Err(bad("Use check add, done or undo.")),
    };
    progress(app, piece.id);
    changed(app, &room.id);
    let (done, total) = app.db.with(|c| {
        let k = checks_of(c, piece.id);
        (k.iter().filter(|x| x.done).count(), k.len())
    });
    Ok(format!("{out} {done} of {total} done."))
}

#[cfg(test)]
#[path = "jobs_tests.rs"]
mod tests;
