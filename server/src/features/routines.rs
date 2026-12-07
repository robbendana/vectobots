//! Routines: page, run history, run now, templates, quiet hours.
//! Owned by WP4. See megabots-master-spec.md, Part 2.
//!
//! Time zone: schedules and quiet hours use the server's local time zone (the `TZ`
//! environment variable). The `timezone` setting is shown to the user but not used to
//! convert, because the server has no time zone database crate.

use super::{settings, user_only, AppState, Caller, Feature, RunSummary};
use crate::cron;
use crate::db::{now, Bot, Message, Routine};
use crate::runner::App;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use chrono::{Local, TimeZone, Timelike};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

pub struct F;

type Res<T = Json<Value>> = Result<T, crate::ApiError>;

const KEEP_RUNS: i64 = 200;

impl Feature for F {
    fn name(&self) -> &'static str {
        "routines"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS routine_runs (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              routine_id TEXT NOT NULL REFERENCES routines(id) ON DELETE CASCADE,
              bot_id TEXT NOT NULL,
              message_id INTEGER,
              started_at INTEGER NOT NULL,
              finished_at INTEGER,
              outcome TEXT NOT NULL DEFAULT 'running',
              note TEXT,
              manual INTEGER NOT NULL DEFAULT 0,
              held INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS routine_runs_routine ON routine_runs(routine_id, id);
            CREATE INDEX IF NOT EXISTS routine_runs_message ON routine_runs(message_id);
            CREATE INDEX IF NOT EXISTS routine_runs_started ON routine_runs(started_at);",
        )
        .unwrap();
        // Additive: fails harmlessly when the column already exists.
        let _ = c.execute("ALTER TABLE routines ADD COLUMN urgent INTEGER NOT NULL DEFAULT 0", []);
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/routines", get(list_all).post(create))
            .route("/routines/{id}/run", post(run_now))
            .route("/routines/{id}/history", get(history))
            .route("/routines/{id}/urgent", put(set_urgent))
            .route("/routine-preview", get(preview))
            .route("/routine-templates", get(templates))
            .route("/routine-templates/{id}/use", post(use_template))
    }

    fn on_start(&self, app: &Arc<App>) {
        // Runs that were in progress when the server stopped never finished.
        let n = app.db.with(|c| {
            c.execute(
                "UPDATE routine_runs SET outcome = 'failed', finished_at = ?, note = 'Interrupted by a restart' WHERE outcome = 'running'",
                [now()],
            )
            .unwrap_or(0)
        });
        if n > 0 {
            app.send(json!({ "type": "routineRun" }));
        }
    }

    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        if !has_for_bot(app, &bot.id) {
            return None;
        }
        Some(
            "## Routines\n\
             When a routine finds nothing new, reply with exactly NOTHING. Quiet hours hold your routine messages until morning. \
             Only if Rob must hear about it at night, mark the routine urgent: `botctl routine urgent <id> on`. \
             See how a routine did with `botctl routine history <id>`."
                .into(),
        )
    }

    fn on_run_finished(&self, app: &App, bot_id: &str, s: &RunSummary) {
        if s.role != "routine" {
            return;
        }
        let (outcome, note) = outcome_of(s);
        let routine_id = app.db.with(|c| {
            let held: bool = c
                .query_row("SELECT held FROM routine_runs WHERE message_id = ?", [s.message_id], |r| r.get(0))
                .unwrap_or(false);
            let note = match (held, note.is_empty()) {
                (true, true) => "Held during quiet hours".to_string(),
                (true, false) => format!("{note} (held during quiet hours)"),
                _ => note,
            };
            let finished = if s.finished_at > 0 { s.finished_at } else { now() };
            let changed = c
                .execute(
                    "UPDATE routine_runs SET outcome = ?, note = ?, finished_at = ? WHERE message_id = ?",
                    params![outcome, if note.is_empty() { None } else { Some(note) }, finished, s.message_id],
                )
                .unwrap_or(0);
            if changed == 0 {
                return None;
            }
            let rid: Option<String> = c.query_row("SELECT routine_id FROM routine_runs WHERE message_id = ?", [s.message_id], |r| r.get(0)).ok();
            if let Some(rid) = &rid {
                let _ = c.execute(
                    "DELETE FROM routine_runs WHERE routine_id = ?1 AND id NOT IN (SELECT id FROM routine_runs WHERE routine_id = ?1 ORDER BY id DESC LIMIT ?2)",
                    params![rid, KEEP_RUNS],
                );
            }
            rid
        });
        if let Some(rid) = routine_id {
            app.send(json!({ "type": "routineRun", "routineId": rid, "botId": bot_id, "outcome": outcome }));
        }
    }

    /// Quiet hours: a routine that fires inside the window is held (silent, no unread, no Slack),
    /// unless it is marked urgent or the user pressed "Run now".
    fn hold_replies(&self, app: &App, msg: &Message) -> bool {
        if msg.role != "routine" {
            return false;
        }
        let row: Option<(String, bool)> = app.db.with(|c| {
            c.query_row("SELECT routine_id, manual FROM routine_runs WHERE message_id = ?", [msg.id], |r| Ok((r.get(0)?, r.get(1)?))).ok()
        });
        let Some((routine_id, manual)) = row else { return false };
        if manual || is_urgent(app, &routine_id) {
            return false;
        }
        let start = settings::get(app, "quiet_start").and_then(|s| parse_hhmm(&s));
        let end = settings::get(app, "quiet_end").and_then(|s| parse_hhmm(&s));
        let (Some(start), Some(end)) = (start, end) else { return false };
        let fired = Local.timestamp_millis_opt(msg.created_at).single().unwrap_or_else(Local::now);
        let held = in_quiet(fired.hour() * 60 + fired.minute(), start, end);
        if held {
            app.db.with(|c| c.execute("UPDATE routine_runs SET held = 1 WHERE message_id = ?", [msg.id]).ok());
        }
        held
    }
}

pub(crate) fn has_for_bot(app: &App, bot_id: &str) -> bool {
    app.db.with(|c| {
        c.query_row("SELECT 1 FROM routines WHERE bot_id = ? LIMIT 1", [bot_id], |_| Ok(true))
            .unwrap_or(false)
    })
}

// ---------------------------------------------------------------------------
// Quiet hours

/// "22:00" to minutes after midnight. None for anything else.
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Whether `minute` (minutes after midnight) is inside the quiet window `start`..`end`.
/// The window may cross midnight (22:00 to 07:30). The start is inside, the end is outside.
/// Equal start and end mean no quiet hours.
pub fn in_quiet(minute: u32, start: u32, end: u32) -> bool {
    use std::cmp::Ordering::*;
    match start.cmp(&end) {
        Equal => false,
        Less => minute >= start && minute < end,
        Greater => minute >= start || minute < end,
    }
}

// ---------------------------------------------------------------------------
// Run history

/// How a finished routine run is recorded. A run the owner stopped, or that the sprint's budget stopped, is "stopped" and it never counts as
/// failed: it is not an error and nothing that reacts to failed runs (the morning briefing's list of failures) must see it.
fn outcome_of(s: &RunSummary) -> (&'static str, String) {
    match (s.stopped, &s.error, s.nothing) {
        (Some("budget"), _, _) => ("stopped", "Stopped: the sprint reached its budget".to_string()),
        (Some("limit"), _, _) => ("stopped", "Paused: the usage limit was reached".to_string()),
        (Some(_), _, _) => ("stopped", "Stopped by you".to_string()),
        (None, Some(e), _) => ("failed", e.chars().take(300).collect::<String>()),
        (None, None, true) => ("nothing", String::new()),
        (None, None, false) => ("ok", String::new()),
    }
}

/// Called by `cron::fire` right before the routine message is queued.
pub fn record_start(app: &App, r: &Routine, message_id: i64, manual: bool) {
    let id = app.db.with(|c| {
        c.execute(
            "INSERT INTO routine_runs (routine_id, bot_id, message_id, started_at, outcome, manual) VALUES (?, ?, ?, ?, 'running', ?)",
            params![r.id, r.bot_id, message_id, now(), manual],
        )
        .ok()
        .map(|_| c.last_insert_rowid())
    });
    if id.is_some() {
        app.send(json!({ "type": "routineRun", "routineId": r.id, "botId": r.bot_id, "outcome": "running" }));
    }
}

/// The server's wall-clock time without a zone ("2026-11-17T09:15:00"). Next runs are shown this
/// way so "Weekdays at 8:00 AM" and "Next: Tomorrow 8:00 AM" always agree, whatever the browser's zone.
fn local_wall(t: chrono::DateTime<Local>) -> String {
    t.naive_local().format("%Y-%m-%dT%H:%M:%S").to_string()
}

fn is_urgent(app: &App, routine_id: &str) -> bool {
    app.db.with(|c| c.query_row("SELECT urgent FROM routines WHERE id = ?", [routine_id], |r| r.get(0)).unwrap_or(false))
}

fn run_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let outcome: String = r.get("outcome")?;
    let note: Option<String> = r.get("note")?;
    Ok(json!({
        "id": r.get::<_, i64>("id")?,
        "routine_id": r.get::<_, String>("routine_id")?,
        "bot_id": r.get::<_, String>("bot_id")?,
        "started_at": r.get::<_, i64>("started_at")?,
        "finished_at": r.get::<_, Option<i64>>("finished_at")?,
        "outcome": outcome,
        "note": note,
        "manual": r.get::<_, bool>("manual")?,
        "held": r.get::<_, bool>("held")?,
    }))
}

fn runs_of(app: &App, routine_id: &str, limit: i64) -> Vec<Value> {
    app.db.with(|c| {
        let mut s = c.prepare("SELECT * FROM routine_runs WHERE routine_id = ? ORDER BY id DESC LIMIT ?").unwrap();
        s.query_map(params![routine_id, limit], run_json).unwrap().flatten().collect()
    })
}

/// A routine as the page needs it: the stored fields plus plain-words schedule, next run, last run.
fn view(app: &App, r: &Routine) -> Value {
    let next = if r.enabled { cron::next_run(&r.cron, &Local::now()) } else { None };
    let last = runs_of(app, &r.id, 1).into_iter().next();
    let mut v = json!(r);
    v["urgent"] = json!(is_urgent(app, &r.id));
    v["schedule"] = json!(cron::describe(&r.cron));
    v["next_run"] = json!(next.map(|t| t.timestamp_millis()));
    v["next_run_local"] = json!(next.map(local_wall));
    v["last_run"] = json!(last);
    v
}

// ---------------------------------------------------------------------------
// Endpoints

async fn list_all(State(app): State<AppState>) -> Json<Value> {
    let list: Vec<Value> = super::visible_routines(&app, app.db.routines(None)).iter().map(|r| view(&app, r)).collect();
    Json(json!(list))
}

fn bounded<'a>(v: &'a Value, key: &str, max: usize, what: &str) -> Res<&'a str> {
    let s = v[key].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| crate::bad(format!("{what} is required")))?;
    if s.chars().count() > max {
        return Err(crate::bad(format!("{what} is too long (most {max} characters)")));
    }
    Ok(s)
}

fn make_routine(app: &AppState, bot_id: &str, name: &str, cron_expr: &str, instruction: &str, enabled: bool, urgent: bool) -> Res<Value> {
    if app.db.bot(bot_id).is_none() {
        return Err(crate::not_found("Bot"));
    }
    cron::parse(cron_expr).map_err(crate::bad)?;
    if enabled && cron_expr != "@never" {
        super::membership::require(app, "away")?; // a schedule that runs by itself is Pro; a paused one or "only when triggered" is not
    }
    let r = app.db.add_routine(bot_id, name, cron_expr, instruction);
    if !enabled {
        app.db.update_routine(&r.id, None, None, None, Some(false));
    }
    if urgent {
        app.db.with(|c| c.execute("UPDATE routines SET urgent = 1 WHERE id = ?", [&r.id]).ok());
    }
    app.send(json!({ "type": "routines" }));
    Ok(view(app, &app.db.routine(&r.id).unwrap()))
}

/// `POST /api/routines`: create a routine with the extras the page has (urgent, paused). User only.
/// A schedule that runs by itself is Pro (402 on Free); a paused routine is allowed.
async fn create(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Res<(StatusCode, Json<Value>)> {
    user_only(caller)?;
    let bot_id = bounded(&v, "bot_id", 64, "Pick a Bot")?;
    let name = bounded(&v, "name", 80, "Name")?;
    let instruction = bounded(&v, "instruction", 4000, "What to do")?;
    let cron_expr = bounded(&v, "cron", 100, "Schedule")?;
    let out = make_routine(&app, bot_id, name, cron_expr, instruction, v["enabled"].as_bool().unwrap_or(true), v["urgent"].as_bool().unwrap_or(false))?;
    Ok((StatusCode::CREATED, Json(out)))
}

/// `POST /api/routines/{id}/run`: does what the schedule does when the routine fires. User only. Stays free ("Run now").
async fn run_now(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Res {
    user_only(caller)?;
    let r = app.db.routine(&id).ok_or_else(|| crate::not_found("Routine"))?;
    let msg = cron::fire(&app, &r, true);
    Ok(Json(json!({ "ok": true, "message_id": msg.id, "bot_id": r.bot_id })))
}

async fn history(State(app): State<AppState>, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    app.db.routine(&id).ok_or_else(|| crate::not_found("Routine"))?;
    let limit = q.get("limit").and_then(|l| l.parse::<i64>().ok()).unwrap_or(50).clamp(1, KEEP_RUNS);
    Ok(Json(json!({ "runs": runs_of(&app, &id, limit) })))
}

/// `PUT /api/routines/{id}/urgent` with `{ "urgent": true }`. The user, or the Bot that owns the routine.
async fn set_urgent(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Res {
    let r = app.db.routine(&id).ok_or_else(|| crate::not_found("Routine"))?;
    if caller == Caller::Bot && v["from"].as_str() != Some(r.bot_id.as_str()) {
        return Err(crate::ApiError(StatusCode::FORBIDDEN, "A Bot can only change its own routines".into()));
    }
    let urgent = v["urgent"].as_bool().ok_or_else(|| crate::bad("Say urgent: true or false"))?;
    app.db.with(|c| c.execute("UPDATE routines SET urgent = ? WHERE id = ?", params![urgent, id]).ok());
    app.send(json!({ "type": "routines" }));
    Ok(Json(view(&app, &app.db.routine(&id).unwrap())))
}

/// `GET /api/routine-preview?cron=...`: plain words and next run for a schedule, for the form.
/// A bad schedule answers 200 with `ok: false` and a plain message, so the form can show it live.
async fn preview(Query(q): Query<HashMap<String, String>>) -> Json<Value> {
    let expr = q.get("cron").map(|s| s.trim().to_string()).unwrap_or_default();
    if expr.is_empty() || expr.len() > 100 {
        return Json(json!({ "ok": false, "error": "Enter a schedule" }));
    }
    if let Err(e) = cron::parse(&expr) {
        return Json(json!({ "ok": false, "error": e }));
    }
    let next = cron::next_run(&expr, &Local::now());
    Json(json!({ "ok": true, "cron": expr, "schedule": cron::describe(&expr), "next_run": next.map(|t| t.timestamp_millis()), "next_run_local": next.map(local_wall) }))
}

// ---------------------------------------------------------------------------
// Templates

struct Template {
    id: &'static str,
    category: &'static str,
    safety: &'static str,
    name: &'static str,
    about: &'static str,
    cron: &'static str,
    instruction: &'static str,
}

const TEMPLATES: &[Template] = &[
    Template {
        id: "email-triage-drafts",
        category: "starter-org",
        safety: "draft_approval",
        name: "Email triage & smart drafts",
        about: "Sorts urgent inbox messages, summarizes requests, and prepares replies for your approval.",
        cron: "0 9 * * 1-5",
        instruction: "Triage incoming inbox messages safely. Check connected mail tools read-only, group messages into Urgent, Needs reply, and FYI, \
            and prepare concise draft replies for owner review. NEVER send emails, delete messages, or post externally on your own — always stop and \
            create an approval card for your owner first. If nothing new arrived, reply NOTHING.",
    },
    Template {
        id: "outreach-follow-up",
        category: "starter-org",
        safety: "draft_approval",
        name: "Smart outreach & follow-up",
        about: "Tracks active leads and partner threads waiting on replies and drafts follow-ups safely.",
        cron: "0 11 * * 1-5",
        instruction: "Review active prospect, client, and partner threads for overdue follow-ups. Summarize who is waiting, last contact date, and \
            one suggested next step, plus a clean draft follow-up per stalled thread. NEVER send messages or mutate external CRM records on your own — \
            pause behind a Today approval card before any external send or write. If no follow-up is due, reply NOTHING.",
    },
    Template {
        id: "meeting-notes-actions",
        category: "starter-org",
        safety: "draft_approval",
        name: "Meeting notes to actions",
        about: "Turns call notes into owners, deadlines, and draft follow-up emails for review.",
        cron: "0 16 * * 1-5",
        instruction: "Read today's meeting notes, transcripts, or calendar recaps. Extract decisions, owners, and due dates into one clear action list, \
            and prepare a draft follow-up note for owner review. NEVER send emails or overwrite canonical workspace records on your own — ask via a \
            Today approval card before any external action. If there are no new meeting notes, reply NOTHING.",
    },
    Template {
        id: "morning-briefing",
        category: "core",
        safety: "standard",
        name: "Morning briefing",
        about: "What needs you first, in a few short lines.",
        cron: "0 8 * * 1-5",
        instruction: "Write my morning briefing. Run `botctl briefing-data` to get what is waiting on me, what is waiting on others, \
            the routines that ran or failed in the last 24 hours, and what each Bot did. Lead with what needs me first, then a few short lines. \
            Ask at most one question. If it would run long, put it in a file and give me the link.",
    },
    Template {
        id: "weekly-digest",
        category: "core",
        safety: "standard",
        name: "Weekly digest",
        about: "What got done this week, what is still open, what to decide.",
        cron: "0 17 * * 5",
        instruction: "Write my weekly digest. Use `botctl briefing-data` and the activity timeline. Say what each Bot got done this week, \
            what is still open, what failed and why, and what I should decide next week. Keep it short; if it runs long, put it in a file.",
    },
    Template {
        id: "deadline-watch",
        category: "core",
        safety: "standard",
        name: "Deadline watch",
        about: "Speaks up only when something is due today or tomorrow.",
        cron: "0 9 * * *",
        instruction: "Check my open items and the waiting list for deadlines that are today, tomorrow or already past. \
            Tell me only about those, most urgent first, with one line each on what to do. If there are none, reply NOTHING.",
    },
    Template {
        id: "did-they-reply",
        category: "core",
        safety: "standard",
        name: "Did they reply?",
        about: "Finds people who have gone quiet on something you are waiting for.",
        cron: "0 12 * * *",
        instruction: "Check the items that are waiting on other people or Bots. For each one with no reply for two days or more, \
            tell me who, what, and one suggested next step. Do not send anything yourself. If every one has an answer, reply NOTHING.",
    },
    Template {
        id: "waiting-tidy-up",
        category: "core",
        safety: "standard",
        name: "Waiting list tidy-up",
        about: "Parks stale items so the list stays short.",
        cron: "0 18 * * *",
        instruction: "Tidy the waiting list with the `botctl waiting` commands. Park items I was asked about once and have not answered, \
            and close the ones that are already done. Tell me in one short line what you parked. If you changed nothing, reply NOTHING.",
    },
];

async fn templates(State(app): State<AppState>) -> Json<Value> {
    let primary = app.db.bots().into_iter().find(|b| b.primary).map(|b| b.id);
    let list: Vec<Value> = TEMPLATES
        .iter()
        .map(|t| {
            json!({
                "id": t.id, "category": t.category, "safety": t.safety, "approval_gated": t.safety == "draft_approval",
                "name": t.name, "about": t.about, "cron": t.cron, "instruction": t.instruction,
                "schedule": cron::describe(t.cron), "default_bot_id": primary,
            })
        })
        .collect();
    Json(json!(list))
}

/// `POST /api/routine-templates/{id}/use` with `{ "bot_id": "..." }` (default: the primary Bot).
/// The new routine is paused. User only.
async fn use_template(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Res<(StatusCode, Json<Value>)> {
    user_only(caller)?;
    let t = TEMPLATES.iter().find(|t| t.id == id).ok_or_else(|| crate::not_found("Template"))?;
    let bot_id = match v["bot_id"].as_str().map(str::trim).filter(|b| !b.is_empty()) {
        Some(b) => b.to_string(),
        None => app.db.bots().into_iter().find(|b| b.primary).map(|b| b.id).ok_or_else(|| crate::bad("Pick a Bot"))?,
    };
    let out = make_routine(&app, &bot_id, t.name, t.cron, t.instruction, false, false)?;
    Ok((StatusCode::CREATED, Json(out)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hhmm() {
        assert_eq!(parse_hhmm("22:00"), Some(1320));
        assert_eq!(parse_hhmm("07:30"), Some(450));
        assert_eq!(parse_hhmm("7:05"), Some(425));
        assert_eq!(parse_hhmm("24:00"), None);
        assert_eq!(parse_hhmm("12:60"), None);
        assert_eq!(parse_hhmm("noon"), None);
        assert_eq!(parse_hhmm(""), None);
    }

    #[test]
    fn quiet_window_crossing_midnight() {
        let (s, e) = (parse_hhmm("22:00").unwrap(), parse_hhmm("07:30").unwrap());
        assert!(in_quiet(parse_hhmm("22:00").unwrap(), s, e)); // start is inside
        assert!(in_quiet(parse_hhmm("23:59").unwrap(), s, e));
        assert!(in_quiet(0, s, e));
        assert!(in_quiet(parse_hhmm("07:29").unwrap(), s, e));
        assert!(!in_quiet(parse_hhmm("07:30").unwrap(), s, e)); // end is outside
        assert!(!in_quiet(parse_hhmm("12:00").unwrap(), s, e));
        assert!(!in_quiet(parse_hhmm("21:59").unwrap(), s, e));
    }

    #[test]
    fn quiet_window_same_day_and_empty() {
        let (s, e) = (parse_hhmm("13:00").unwrap(), parse_hhmm("15:00").unwrap());
        assert!(in_quiet(13 * 60, s, e));
        assert!(in_quiet(14 * 60 + 59, s, e));
        assert!(!in_quiet(15 * 60, s, e));
        assert!(!in_quiet(12 * 60, s, e));
        assert!(!in_quiet(0, s, e));
        // Same start and end: no quiet hours.
        assert!(!in_quiet(600, 600, 600));
        assert!(!in_quiet(0, 0, 0));
    }

    fn app_db() -> rusqlite::Connection {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE routines (id TEXT PRIMARY KEY);").unwrap();
        F.migrate(&c);
        F.migrate(&c); // migrating twice is harmless
        c
    }

    #[test]
    fn migration_creates_tables() {
        let c = app_db();
        c.execute("INSERT INTO routines (id) VALUES ('r1')", []).unwrap();
        c.execute("INSERT INTO routine_runs (routine_id, bot_id, started_at) VALUES ('r1', 'b', 1)", []).unwrap();
        let outcome: String = c.query_row("SELECT outcome FROM routine_runs", [], |r| r.get(0)).unwrap();
        assert_eq!(outcome, "running");
        let urgent: i64 = c.query_row("SELECT urgent FROM routines WHERE id = 'r1'", [], |r| r.get(0)).unwrap();
        assert_eq!(urgent, 0);
    }

    fn summary(error: Option<&str>, stopped: Option<&'static str>) -> RunSummary {
        RunSummary { message_id: 1, role: "routine".into(), error: error.map(String::from), stopped, ..Default::default() }
    }

    #[test]
    fn a_stopped_routine_run_is_stopped_and_a_real_error_is_failed() {
        assert_eq!(outcome_of(&summary(Some("Stopped"), Some("owner"))), ("stopped", "Stopped by you".to_string()));
        assert_eq!(outcome_of(&summary(Some("Stopped: the sprint reached its budget"), Some("budget"))), ("stopped", "Stopped: the sprint reached its budget".to_string()));
        assert_eq!(outcome_of(&summary(Some("Hit the 5 minute limit"), None)), ("failed", "Hit the 5 minute limit".to_string()));
        assert_eq!(outcome_of(&summary(None, None)).0, "ok");
        let nothing = RunSummary { nothing: true, ..summary(None, None) };
        assert_eq!(outcome_of(&nothing).0, "nothing");
    }

    #[test]
    fn a_routine_run_refused_at_a_usage_limit_is_stopped_not_failed() {
        assert_eq!(outcome_of(&summary(Some("Claude AI usage limit reached"), Some("limit"))), ("stopped", "Paused: the usage limit was reached".to_string()));
    }

    #[test]
    fn an_old_stopped_run_saved_as_failed_is_converted_once_and_a_later_failure_with_those_words_is_not() {
        use crate::db::Db;
        let dir = std::env::temp_dir().join(format!("routines-conv-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let outcomes = |db: &Db| -> Vec<(i64, String, String)> {
            db.with(|c| c.prepare("SELECT id, outcome, coalesce(note, '') FROM routine_runs ORDER BY id").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().flatten().collect())
        };
        db.with(|c| {
            c.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
            // The shapes an old database holds.
            for (id, outcome, note) in [(1, "failed", "Stopped"), (2, "failed", "Stopped: the sprint reached its budget (held during quiet hours)"), (3, "failed", "Stopped working on the file"), (4, "failed", "Interrupted by a restart"), (5, "ok", "Stopped")] {
                c.execute("INSERT INTO routine_runs (id, routine_id, bot_id, message_id, started_at, outcome, note, manual) VALUES (?, 'r', 'b', 1, 1, ?, ?, 0)", rusqlite::params![id, outcome, note]).unwrap();
            }
            c.execute("DELETE FROM settings WHERE key = 'converted_old_stops'", []).unwrap();
        });
        db.with(crate::features::migrate);
        assert_eq!(
            outcomes(&db),
            vec![
                (1, "stopped".to_string(), "Stopped by you".to_string()),
                (2, "stopped".to_string(), "Stopped: the sprint reached its budget (held during quiet hours)".to_string()),
                (3, "failed".to_string(), "Stopped working on the file".to_string()),
                (4, "failed".to_string(), "Interrupted by a restart".to_string()),
                (5, "ok".to_string(), "Stopped".to_string()),
            ]
        );
        // A real failure whose error is exactly "Stopped" is saved as failed with that note, and the next start leaves it alone.
        db.with(|c| c.execute("INSERT INTO routine_runs (id, routine_id, bot_id, message_id, started_at, outcome, note, manual) VALUES (6, 'r', 'b', 1, 1, 'failed', 'Stopped', 0)", []).unwrap());
        db.with(crate::features::migrate);
        assert_eq!(outcomes(&db)[5], (6, "failed".to_string(), "Stopped".to_string()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stopped_routine_run_is_saved_as_stopped_and_stays_out_of_the_briefing_failures() {
        use crate::db::Db;
        use crate::runner::Config;
        let dir = std::env::temp_dir().join(format!("routines-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config {
                data_dir: dir.join("data"),
                workspace: dir.clone(),
                user_name: "Tester".into(),
                bin_dir: dir,
                api_url: "http://127.0.0.1:1".into(),
                bot_token: "t".repeat(24),
                run_timeout: std::time::Duration::from_secs(5),
                default_harness: "claude".into(),
            },
            None,
        );
        app.db.with(|c| {
            c.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
            for id in [1, 2] {
                c.execute("INSERT INTO routine_runs (routine_id, bot_id, message_id, started_at, outcome, manual) VALUES ('r', 'b', ?, ?, 'running', 0)", params![id, now()]).unwrap();
            }
        });
        F.on_run_finished(&app, "b", &RunSummary { message_id: 1, ..summary(Some("Stopped"), Some("owner")) });
        F.on_run_finished(&app, "b", &RunSummary { message_id: 2, ..summary(Some("Boom"), None) });
        let seen: Vec<(i64, String, String)> = app.db.with(|c| {
            let mut s = c.prepare("SELECT message_id, outcome, coalesce(note, '') FROM routine_runs ORDER BY message_id").unwrap();
            s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().flatten().collect()
        });
        assert_eq!(seen, vec![(1, "stopped".to_string(), "Stopped by you".to_string()), (2, "failed".to_string(), "Boom".to_string())]);
        let brief = crate::features::waiting::briefing_data(&app);
        let failed: Vec<&str> = brief["routines"]["failed"].as_array().unwrap().iter().map(|x| x["note"].as_str().unwrap()).collect();
        assert_eq!(failed, vec!["Boom"], "a stopped run is not listed as a failure");
    }

    #[test]
    fn wall_clock_string_has_no_zone() {
        let t = Local.with_ymd_and_hms(2026, 11, 17, 9, 15, 0).unwrap();
        assert_eq!(local_wall(t), "2026-11-17T09:15:00");
    }

    #[test]
    fn templates_are_valid() {
        let mut ids = std::collections::HashSet::new();
        let mut starter = 0;
        let mut core = 0;
        for t in TEMPLATES {
            assert!(ids.insert(t.id), "duplicate id {}", t.id);
            assert!(cron::parse(t.cron).is_ok(), "{}", t.id);
            assert!(t.instruction.len() < 4000 && t.name.len() < 80);
            assert!(!cron::describe(t.cron).starts_with("Custom"), "{}", t.id);
            match t.category {
                "starter-org" => {
                    starter += 1;
                    assert_eq!(t.safety, "draft_approval", "{}", t.id);
                    assert!(
                        t.instruction.contains("NEVER send") && t.instruction.contains("approval card"),
                        "{} must keep explicit draft-first approval boundary",
                        t.id
                    );
                }
                "core" => core += 1,
                other => panic!("unexpected template category {other}"),
            }
        }
        assert_eq!(starter, 3);
        assert_eq!(core, 5);
        assert_eq!(TEMPLATES.len(), 8);
    }

    #[tokio::test]
    async fn starter_org_templates_use_adds_paused_draft_routines() {
        use crate::db::Db;
        use crate::runner::Config;
        use std::time::Duration;

        let dir = std::env::temp_dir().join(format!("routines-tpl-test-{}-{}", std::process::id(), crate::short_id()));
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
        let primary = app.db.create_bot_on("Lead", "#3b82f6", "visor", "claude", None, None, true);
        let tpl_res = templates(State(app.clone())).await;
        let arr = tpl_res.0.as_array().expect("template array");
        assert_eq!(arr.len(), 8);
        let starter_ids: Vec<&str> = arr
            .iter()
            .filter(|x| x["category"] == "starter-org")
            .map(|x| x["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            starter_ids,
            vec!["email-triage-drafts", "outreach-follow-up", "meeting-notes-actions"]
        );
        for sid in starter_ids {
            let (code, Json(created)) = use_template(
                State(app.clone()),
                Extension(Caller::User),
                Path(sid.to_string()),
                Json(json!({ "bot_id": primary.id })),
            )
            .await
            .expect("use_template ok");
            assert_eq!(code, StatusCode::CREATED);
            assert_eq!(created["bot_id"], primary.id);
            assert_eq!(created["enabled"], false);
            assert!(created["instruction"].as_str().unwrap().contains("NEVER send"));
        }
        assert_eq!(app.db.routines(Some(&primary.id)).len(), 3);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(all(test, feature = "saas"))]
#[path = "limits/routines.rs"]
mod limits_tests;
