//! Activity timeline: one line for everything any Bot did.
//! The foundation (WP0) provides the table and `log()`, which any module may call.
//! WP8 builds the endpoint, filters and page on top. Keep `log()`'s signature.

use super::{AppState, Feature, RunSummary};
use crate::db::{now, Bot, Message};
use crate::runner::App;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Datelike, Duration, FixedOffset, TimeZone};
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};

pub struct F;

impl Feature for F {
    fn name(&self) -> &'static str {
        "activity"
    }
    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS activity (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              bot_id TEXT,
              kind TEXT NOT NULL,
              text TEXT NOT NULL,
              rule TEXT,
              ref TEXT,
              at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS activity_at ON activity(at);
            CREATE INDEX IF NOT EXISTS activity_bot ON activity(bot_id, at);
            -- For Work done: read tasks newest first, find a start's finish, count steps, all without a scan.
            CREATE INDEX IF NOT EXISTS activity_kind ON activity(kind, id);
            CREATE INDEX IF NOT EXISTS activity_kind_bot ON activity(kind, bot_id, id);
            CREATE INDEX IF NOT EXISTS activity_bot_ref ON activity(bot_id, ref, id);
            CREATE INDEX IF NOT EXISTS activity_bot_id ON activity(bot_id, id);",
        )
        .unwrap();
        // Added later, only filled on finish lines. Old rows keep NULL and are read from the text.
        let has = |col: &str| {
            c.prepare("SELECT name FROM pragma_table_info('activity')")
                .and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().any(|n| n == col)))
                .unwrap_or(false)
        };
        // `grp` is the routine a "nothing new" run belongs to, so those runs fold without a scan.
        for (col, ty) in [("cost_usd", "REAL"), ("ms", "INTEGER"), ("grp", "TEXT")] {
            if !has(col) {
                c.execute(&format!("ALTER TABLE activity ADD COLUMN {col} {ty}"), []).unwrap();
            }
        }
        // One line per tool a Bot used in a run (`ref` is the message that started the run). The chat reads these as "Looked at 3 files".
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS tool_steps (
               id INTEGER PRIMARY KEY AUTOINCREMENT, bot_id TEXT NOT NULL, ref TEXT NOT NULL, label TEXT NOT NULL, at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS tool_steps_bot ON tool_steps(bot_id, id);",
        )
        .unwrap();
        c.execute_batch(
            "CREATE INDEX IF NOT EXISTS activity_grp ON activity(grp, at);
             CREATE INDEX IF NOT EXISTS activity_no_grp ON activity(id) WHERE kind = 'task_done' AND grp IS NULL AND text = 'Routine ran: nothing new';",
        )
        .unwrap();
    }
    fn on_start(&self, app: &std::sync::Arc<App>) {
        backfill_groups(app);
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/activity", get(list))
            .route("/activity/away", get(away))
            .route("/tool-steps", get(tool_steps_list))
            .route("/tasks", get(tasks))
            .route("/tasks/{ref}/steps", get(task_steps))
    }
    fn on_run_started(&self, app: &App, bot: &Bot, msg: &Message) {
        let what: String = msg.text.chars().take(140).collect();
        let what = match msg.role.as_str() {
            // A hidden routine is the Today feed refreshing a card: its prompt is not something to read in a log.
            "routine" if msg.hidden => "Today feed refresh".to_string(),
            "routine" => format!("Routine: {what}"),
            "peer" => format!("Asked by another Bot: {what}"),
            "reply" => format!("Got a reply: {what}"),
            // The rooms module opens its message with (Room "Name". Goal: ...
            "room" => match msg.text.strip_prefix("(Room \"").and_then(|t| t.split_once("\". Goal: ")) {
                Some((name, _)) => format!("Room note in {}", name.chars().take(80).collect::<String>()),
                None => "Room note".to_string(),
            },
            "huddle" => "Huddle question".to_string(),
            "group" => "Group chat message".to_string(),
            // A seat's words are labelled with the seat's name, so they are never read as something the owner typed.
            "seat" => format!("Seat {}: {what}", super::seats::name_of(app, msg).unwrap_or_default()),
            _ => format!("Started: {what}"),
        };
        log(app, Some(&bot.id), "task_started", &what, None, Some(&msg.id.to_string()));
    }
    fn on_run_finished(&self, app: &App, bot_id: &str, s: &RunSummary) {
        let (kind, text) = match (s.stopped, &s.error, s.nothing) {
            // The owner or the budget ended the run on purpose: it ends the task and costs money, but it did not fail.
            (Some("budget"), _, _) => ("task_stopped", "Stopped: the sprint reached its budget".to_string()),
            (Some("limit"), _, _) => ("task_stopped", "Paused: the usage limit was reached".to_string()),
            (Some(_), _, _) => ("task_stopped", "Stopped by you".to_string()),
            (None, Some(e), _) => ("task_failed", format!("Stopped: {}", e.chars().take(140).collect::<String>())),
            (None, None, true) => ("task_done", "Routine ran: nothing new".to_string()),
            (None, None, false) => ("task_done", finished_text(app, bot_id, s)),
        };
        let ms = (s.started_at > 0 && s.finished_at >= s.started_at).then(|| s.finished_at - s.started_at);
        let r = s.message_id.to_string();
        // A quiet routine run is written with the key that folds it (its routine, or its Bot and text).
        let grp = (kind == "task_done" && s.nothing).then(|| {
            let start: String = app
                .db
                .with(|c| c.query_row("SELECT text FROM activity WHERE kind = 'task_started' AND bot_id = ? AND ref = ? ORDER BY id DESC LIMIT 1", params![bot_id, r], |x| x.get(0)).ok())
                .unwrap_or_default();
            fold_key(app, bot_id, s.message_id, &start)
        });
        log_run(app, Some(bot_id), kind, &text, None, Some(&r), s.cost_usd, ms, grp.as_deref());
    }
}

fn finished_text(app: &App, bot_id: &str, s: &RunSummary) -> String {
    match cost_label(app, bot_id, s) {
        Some(c) => format!("Finished · {c}"),
        None => "Finished".into(),
    }
}

/// "$0.04" when the harness reported a cost, "plan" when it reported tokens without one
/// (covered by a subscription), nothing when it reported nothing.
fn cost_label(app: &App, bot_id: &str, s: &RunSummary) -> Option<String> {
    match s.cost_usd {
        Some(c) => Some(super::usage::money(c)),
        None if super::usage::tokens_since(app, bot_id, s.started_at) > 0 => Some("plan".into()),
        None => None,
    }
}

pub const KINDS: &[&str] = &[
    "task_started", "task_done", "task_failed", "task_stopped", "approval_asked", "approved", "denied", "auto_allowed", "blocked",
    "routine_ran", "handoff", "delegated", "file", "memory", "control",
];

#[derive(Deserialize, Default)]
struct ListQ {
    bot: Option<String>,
    /// One kind, or several separated by commas.
    kind: Option<String>,
    /// Only rows older than this activity id.
    before: Option<i64>,
    limit: Option<i64>,
}

fn row_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "botId": r.get::<_, Option<String>>(1)?, "kind": r.get::<_, String>(2)?,
        "text": r.get::<_, String>(3)?, "rule": r.get::<_, Option<String>>(4)?, "ref": r.get::<_, Option<String>>(5)?, "at": r.get::<_, i64>(6)?,
    }))
}

/// Newest first. `more` says whether older rows exist.
fn query(app: &App, q: &ListQ) -> Value {
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let mut sql = String::from("SELECT id, bot_id, kind, text, rule, ref, at FROM activity WHERE 1=1");
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(b) = q.bot.as_deref().filter(|b| !b.is_empty()) {
        sql.push_str(" AND bot_id = ?");
        args.push(b.to_string().into());
    }
    let kinds: Vec<&str> = q.kind.as_deref().unwrap_or("").split(',').map(str::trim).filter(|k| KINDS.contains(k)).collect();
    if !kinds.is_empty() {
        sql.push_str(&format!(" AND kind IN ({})", vec!["?"; kinds.len()].join(",")));
        args.extend(kinds.iter().map(|k| rusqlite::types::Value::from(k.to_string())));
    }
    if let Some(b) = q.before {
        sql.push_str(" AND id < ?");
        args.push(b.into());
    }
    sql.push_str(" ORDER BY id DESC LIMIT ?");
    args.push((limit + 1).into());
    let mut items: Vec<Value> = app.db.with(|c| {
        let mut s = c.prepare(&sql).unwrap();
        s.query_map(rusqlite::params_from_iter(args), row_json).unwrap().flatten().collect()
    });
    let more = items.len() as i64 > limit;
    items.truncate(limit as usize);
    json!({ "items": items, "more": more })
}

async fn list(State(app): State<AppState>, axum::Extension(caller): axum::Extension<crate::Caller>, Query(q): Query<ListQ>) -> Result<Json<Value>, super::ApiError> {
    super::user_only(caller)?;
    Ok(Json(query(&app, &q)))
}

#[derive(Deserialize)]
struct AwayQ {
    /// Last visit, ms since epoch.
    since: i64,
}

/// "While you were away": what happened since `since`, per Bot.
async fn away(State(app): State<AppState>, axum::Extension(caller): axum::Extension<crate::Caller>, Query(q): Query<AwayQ>) -> Result<Json<Value>, super::ApiError> {
    super::user_only(caller)?;
    Ok(Json(away_json(&app, q.since)))
}

fn away_json(app: &App, since: i64) -> Value {
    let name = |id: &str| app.db.bot(id).map(|b| b.name).unwrap_or_else(|| "A Bot".into());
    let counts = |sql: &str| -> Vec<Value> {
        let rows: Vec<(String, i64)> = app.db.with(|c| {
            let mut s = c.prepare(sql).unwrap();
            s.query_map([since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))).unwrap().flatten().collect()
        });
        // Names are looked up after the query: the db lock isn't re-entrant.
        rows.into_iter().map(|(id, n)| json!({ "botId": id, "name": name(&id), "count": n })).collect()
    };
    let done = counts("SELECT bot_id, COUNT(*) FROM activity WHERE kind = 'task_done' AND at >= ? AND text NOT LIKE 'Routine ran: nothing new%' AND bot_id IS NOT NULL GROUP BY bot_id ORDER BY 2 DESC");
    let failed_routines = counts("SELECT a.bot_id, COUNT(*) FROM activity a JOIN messages m ON m.id = CAST(a.ref AS INTEGER) WHERE a.kind = 'task_failed' AND m.role = 'routine' AND a.at >= ? AND a.bot_id IS NOT NULL GROUP BY a.bot_id ORDER BY 2 DESC");
    let approvals = app.db.with(|c| {
        c.query_row("SELECT COUNT(*) FROM messages WHERE question LIKE '%\"approval\":true%' AND question NOT LIKE '%\"picked\"%'", [], |r| r.get::<_, i64>(0)).unwrap_or(0)
    });
    json!({ "since": since, "done": done, "failedRoutines": failed_routines, "approvalsWaiting": approvals })
}

/// Records one timeline line and tells the web app. `rule` is "which rule applied", if any.
/// `reference` points at what it's about (a message id, routine id, file id...).
pub fn log(app: &App, bot_id: Option<&str>, kind: &str, text: &str, rule: Option<&str>, reference: Option<&str>) {
    log_run(app, bot_id, kind, text, rule, reference, None, None, None);
}

/// Hides keys and tokens in a command line before it is stored. Word by word, no regex.
/// Mirrors `code_hood::redact` on branch claude/project-thread-dkeehs so the two can be unified later.
pub fn redact_command(text: &str) -> String {
    const PREFIXES: [&str; 10] = ["ghp_", "gho_", "ghs_", "github_pat_", "sk-", "AKIA", "xoxb-", "xoxp-", "xoxa-", "eyJ"];
    const SECRET_WORDS: [&str; 7] = ["token", "password", "passwd", "secret", "key", "auth", "pass"];
    let named_secret = |n: &str| { let n = n.to_lowercase(); SECRET_WORDS.iter().any(|w| n.contains(w)) };
    let mut out = String::with_capacity(text.len());
    let mut hide_next = false;
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        let ws = &piece[word.len()..];
        let bare = word.trim_matches(|c| c == '"' || c == '\'');
        let mut new = word.to_string();
        if word.is_empty() {
        } else if hide_next {
            new = "***".into();
            hide_next = false;
        } else if bare.eq_ignore_ascii_case("bearer") {
            hide_next = true;
        } else if let Some(flag) = word.strip_prefix("--").filter(|f| !f.contains('=')) {
            hide_next = named_secret(flag);
        } else if let Some((name, _)) = word.split_once('=').filter(|(n, _)| !n.is_empty() && n.trim_start_matches('-').chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c)) && named_secret(n)) {
            new = format!("{name}=***");
        } else if let Some((scheme, rest)) = word.split_once("://").filter(|(_, r)| r.split('/').next().is_some_and(|h| h.contains('@') && h.split('@').next().is_some_and(|u| u.contains(':')))) {
            let (auth, tail) = rest.split_once('@').unwrap_or((rest, ""));
            new = format!("{scheme}://{}:***@{tail}", auth.split(':').next().unwrap_or(""));
        } else if PREFIXES.iter().any(|p| bare.starts_with(p) && bare.len() >= p.len() + 8) {
            new = "***".into();
        }
        out.push_str(&new);
        out.push_str(ws);
    }
    out
}

/// One tool a Bot used in a run. Kept for 14 days; the chat shows them as one plain line per run.
pub fn tool_step(app: &App, bot_id: &str, run_ref: i64, label: &str) {
    let label: String = redact_command(label).chars().take(300).collect();
    app.db.with(|c| {
        c.execute("INSERT INTO tool_steps (bot_id, ref, label, at) VALUES (?, ?, ?, ?)", params![bot_id, run_ref.to_string(), label, now()]).ok();
        if c.last_insert_rowid() % 50 == 0 {
            c.execute("DELETE FROM tool_steps WHERE at < ?", params![now() - 14 * 86_400_000]).ok();
        }
    });
}

#[derive(Deserialize)]
struct ToolQ {
    bot: String,
    /// A Bot names itself here; it may read only its own steps.
    from: Option<String>,
    limit: Option<i64>,
}

/// A Bot's latest tool lines, oldest first (for the chat's "Looked at 3 files" lines).
async fn tool_steps_list(State(app): State<AppState>, axum::Extension(caller): axum::Extension<crate::Caller>, Query(q): Query<ToolQ>) -> Result<Json<Value>, crate::ApiError> {
    if caller == crate::Caller::Bot && q.from.as_deref() != Some(q.bot.as_str()) {
        return Err(crate::ApiError(axum::http::StatusCode::FORBIDDEN, "A Bot can only read its own tool steps".into()));
    }
    let limit = q.limit.unwrap_or(300).clamp(1, 1000);
    let mut items: Vec<Value> = app.db.with(|c| {
        let mut s = c.prepare("SELECT ref, label, at FROM tool_steps WHERE bot_id = ? ORDER BY id DESC LIMIT ?").unwrap();
        s.query_map(params![q.bot, limit], |r| Ok(json!({ "ref": r.get::<_, String>(0)?, "label": r.get::<_, String>(1)?, "at": r.get::<_, i64>(2)? }))).unwrap().flatten().collect()
    });
    items.reverse();
    Ok(Json(json!({ "items": items })))
}

/// `log()` for a finish line: also keeps what the task cost and how long it took.
#[allow(clippy::too_many_arguments)]
fn log_run(app: &App, bot_id: Option<&str>, kind: &str, text: &str, rule: Option<&str>, reference: Option<&str>, cost_usd: Option<f64>, ms: Option<i64>, grp: Option<&str>) {
    let text: String = text.chars().take(500).collect();
    let id = app.db.with(|c| {
        c.execute(
            "INSERT INTO activity (bot_id, kind, text, rule, ref, at, cost_usd, ms, grp) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![bot_id, kind, text, rule, reference, now(), cost_usd, ms, grp],
        )
        .ok()
        .map(|_| c.last_insert_rowid())
    });
    if let Some(id) = id {
        app.send(json!({ "type": "activity", "id": id, "botId": bot_id, "kind": kind, "text": text, "rule": rule, "ref": reference, "at": now() }));
    }
}

// ---------------------------------------------------------------------------------------------
// Work done: the lines above, read as tasks with their cost (`GET /api/tasks`).
// ---------------------------------------------------------------------------------------------

const TITLE_CHARS: usize = 140;
const NOTHING_NEW: &str = "Routine ran: nothing new";

#[derive(Deserialize, Default)]
struct TasksQ {
    bot: Option<String>,
    /// A room's name or id.
    room: Option<String>,
    /// "1" keeps only failed tasks.
    failed: Option<String>,
    /// The `id` of the last item of the page before.
    before: Option<i64>,
    limit: Option<i64>,
    /// Minutes east of UTC, like the usage route. Day, week and month edges follow it.
    offset: Option<i32>,
    /// Search text: matches a task's title, its Bot's name or its Sprint's name (any case).
    q: Option<String>,
}

struct Finish {
    kind: String,
    text: String,
    at: i64,
    cost: Option<f64>,
    ms: Option<i64>,
    /// Which routine a "nothing new" run belongs to (see `fold_key`). None for any other finish.
    grp: Option<String>,
}

/// A start line and, when there is one, its finish line.
struct Paired {
    /// The start line's id. Orders tasks and is the paging cursor.
    id: i64,
    bot: String,
    r: String,
    text: String,
    at: i64,
    finish: Option<Finish>,
    /// Steps are this Bot's lines with an id between the start and this (exclusive): the finish
    /// line, the next start of the same Bot, or no end for a task that is still open.
    end_id: i64,
}

/// Finds the finish line of a start line, with indexes and no scan. A Bot runs one task at a time, so
/// the finish is the first `task_done`, `task_failed` or `task_stopped` of the same Bot and ref after the start, and only
/// if no other start of that Bot comes first. A start with none of that was abandoned (or is running).
/// A finish line with no start (a sent draft, an old line) is never reached from here: it is not a task.
fn resolve(c: &Connection, id: i64, bot: String, r: String, text: String, at: i64) -> Paired {
    let next: Option<i64> = c.query_row("SELECT MIN(id) FROM activity WHERE kind = 'task_started' AND bot_id = ? AND id > ?", params![bot, id], |x| x.get(0)).ok().flatten();
    let finish = c
        .query_row(
            "SELECT id, kind, text, at, cost_usd, ms, grp FROM activity WHERE bot_id = ? AND ref = ? AND kind IN ('task_done', 'task_failed', 'task_stopped') AND id > ? ORDER BY id LIMIT 1",
            params![bot, r, id],
            |x| Ok((x.get::<_, i64>(0)?, Finish { kind: x.get(1)?, text: x.get(2)?, at: x.get(3)?, cost: x.get(4)?, ms: x.get(5)?, grp: x.get(6)? })),
        )
        .ok()
        .filter(|(fid, _)| next.is_none_or(|n| *fid < n));
    match finish {
        Some((fid, f)) => Paired { id, bot, r, text, at, finish: Some(f), end_id: fid },
        None => Paired { id, bot, r, text, at, finish: None, end_id: next.unwrap_or(i64::MAX) },
    }
}

/// "Finished · $0.48" gives 0.48.
fn cost_from_text(text: &str) -> Option<f64> {
    let rest = text.split_once('$')?.1;
    let n: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    n.parse().ok()
}

/// The start line's text, split into where the task came from, the room's name, and what was asked.
fn split_start(text: &str) -> (&'static str, Option<String>, String) {
    let cut = |t: &str| t.chars().take(TITLE_CHARS).collect::<String>();
    if let Some(r) = text.strip_prefix("Routine: ") {
        ("routine", None, cut(r))
    } else if let Some(r) = text.strip_prefix("Asked by another Bot: ") {
        ("bot", None, cut(r))
    } else if let Some(r) = text.strip_prefix("Got a reply: ") {
        ("reply", None, cut(r))
    } else if let Some(r) = text.strip_prefix("Room note in ") {
        ("room", Some(r.to_string()), "Sprint note".into())
    } else if text == "Huddle question" {
        ("huddle", None, "Huddle question".into())
    } else if text == "Group chat message" {
        ("group", None, "Group chat message".into())
    } else if text == "Room note" {
        ("room", None, "Sprint note".into())
    } else if let Some(r) = text.strip_prefix("Started: ") {
        // Lines written before the room case existed.
        match r.strip_prefix("(Room \"").and_then(|t| t.split_once("\". Goal: ")) {
            Some((name, _)) => ("room", Some(name.to_string()), "Sprint note".into()),
            None => ("you", None, cut(r)),
        }
    } else {
        ("you", None, cut(text))
    }
}

/// One task, ready to show. A folded group of "nothing new" routine runs is one of these too.
struct Item {
    id: i64,
    r: String,
    bot: String,
    title: String,
    source: &'static str,
    room: Option<String>,
    room_id: Option<String>,
    started: i64,
    finished: Option<i64>,
    ms: Option<i64>,
    status: &'static str,
    cost: Option<f64>,
    plan: bool,
    steps: i64,
    error: Option<String>,
    /// Runs folded into this item (1 for a plain task).
    count: i64,
    nothing: bool,
    /// Steps are counted over these ranges: (bot, after id, before id).
    spans: Vec<(String, i64, i64)>,
    /// Folds with the same key become one item. Only "nothing new" routine runs have one.
    fold: Option<(String, i64)>,
}

fn item_of(t: &Paired, running: &dyn Fn(&str, i64) -> bool) -> Item {
    let (source, room, title) = split_start(&t.text);
    let (status, finished, ms, cost, plan, error, nothing) = match &t.finish {
        Some(f) => {
            let stopped = f.kind == "task_stopped";
            let failed = f.kind == "task_failed";
            let cost = f.cost.or_else(|| cost_from_text(&f.text));
            let plan = cost.is_none() && f.text.ends_with("plan");
            let ms = f.ms.or(Some((f.at - t.at).max(0)));
            let error = failed.then(|| f.text.strip_prefix("Stopped: ").unwrap_or(&f.text).to_string());
            (if failed { "failed" } else if stopped { "stopped" } else { "done" }, Some(f.at), ms, cost, plan, error, !failed && f.text.starts_with(NOTHING_NEW))
        }
        None if running(&t.bot, t.r.parse().unwrap_or(-1)) => ("running", None, None, None, false, None, false),
        None => ("failed", None, None, None, false, Some("The run did not finish.".to_string()), false),
    };
    Item {
        id: t.id,
        r: t.r.clone(),
        bot: t.bot.clone(),
        title,
        source,
        room,
        room_id: None,
        started: t.at,
        finished,
        ms,
        status,
        cost,
        plan,
        steps: 0,
        error,
        count: 1,
        nothing,
        spans: vec![(t.bot.clone(), t.id, t.end_id)],
        fold: None,
    }
}

/// Local day number of `at` in a fixed offset (minutes east).
fn day_of(at: i64, offset_min: i32) -> i64 {
    (at + offset_min as i64 * 60_000).div_euclid(86_400_000)
}

fn tz(offset_min: i32) -> FixedOffset {
    FixedOffset::east_opt(offset_min.clamp(-14 * 60, 14 * 60) * 60).unwrap_or_else(|| FixedOffset::east_opt(0).unwrap())
}

/// The key that folds "nothing new" routine runs: the routine's id when the run has one, else the Bot and
/// the start line's text. Written on the finish line, so no scan is needed to fold.
fn fold_key(app: &App, bot_id: &str, message_id: i64, start_text: &str) -> String {
    let rid: Option<String> = app.db.with(|c| c.query_row("SELECT routine_id FROM routine_runs WHERE message_id = ?", [message_id], |r| r.get(0)).ok());
    match rid {
        Some(id) => format!("r:{id}"),
        None => format!("t:{bot_id}:{start_text}"),
    }
}

/// Gives the old "nothing new" finish lines (written before `grp`) their folding key. Cheap when there is
/// nothing to do: a partial index holds only the rows that still need it.
fn backfill_groups(app: &App) {
    app.db.with(|c| {
        c.execute(
            "UPDATE activity INDEXED BY activity_no_grp SET grp = COALESCE(
               (SELECT 'r:' || routine_id FROM routine_runs r WHERE r.message_id = CAST(activity.ref AS INTEGER) LIMIT 1),
               't:' || bot_id || ':' || COALESCE((SELECT text FROM activity s WHERE s.kind = 'task_started' AND s.bot_id = activity.bot_id AND s.ref = activity.ref AND s.id < activity.id ORDER BY s.id DESC LIMIT 1), ''))
             WHERE kind = 'task_done' AND grp IS NULL AND text = 'Routine ran: nothing new'",
            [],
        )
        .ok()
    });
}

/// Start lines are read newest first in chunks this big, until the page is full.
const CHUNK: i64 = 300;

/// `GET /api/tasks`, as a plain function so tests can pick the clock and which Bot is running.
///
/// It reads backwards from `before` and stops when the page is full, so it costs about what a page costs,
/// however long the history is. Each start line is paired with its finish line by index.
///
/// Folding "nothing new" routine runs per routine and day: a group sits where its newest run is. A quiet run
/// is the group's anchor only when no newer run of the same routine and day exists (that check is one indexed
/// query), so a group is the same on every page, and an older run of a group that an earlier page showed is
/// never shown again.
fn tasks_json(app: &App, q: &TasksQ, at: i64, running: &dyn Fn(&str, i64) -> bool) -> Value {
    backfill_groups(app);
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let offset = q.offset.unwrap_or(0);
    let bot = q.bot.as_deref().filter(|b| !b.is_empty());
    let failed_only = matches!(q.failed.as_deref(), Some("1" | "true"));
    let room = q.room.as_deref().filter(|r| !r.is_empty()).map(|want| room_match(app, want));
    let needle = q.q.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());

    // The filters that SQL can apply to the start lines.
    let mut filter = String::new();
    let mut args: Vec<rusqlite::types::Value> = Vec::new();
    if let Some(b) = bot {
        filter.push_str(" AND a.bot_id = ?");
        args.push(b.to_string().into());
    }
    if let Some(r) = &room {
        let (sql, a) = r.sql("a");
        filter.push_str(&format!(" AND {sql}"));
        args.extend(a);
    }
    if failed_only {
        // Not finished well: no `task_done` after the start. A running task is dropped below.
        filter.push_str(" AND NOT EXISTS (SELECT 1 FROM activity f WHERE f.bot_id = a.bot_id AND f.ref = a.ref AND f.kind = 'task_done' AND f.id > a.id)");
    }

    let mut out: Vec<Item> = Vec::new();
    let mut cursor = q.before.unwrap_or(i64::MAX);
    'scan: loop {
        let chunk: Vec<Paired> = app.db.with(|c| {
            let sql = format!("SELECT a.id, a.bot_id, a.ref, a.text, a.at FROM activity a WHERE a.kind = 'task_started' AND a.id < ?{filter} ORDER BY a.id DESC LIMIT {CHUNK}");
            let mut all: Vec<rusqlite::types::Value> = vec![cursor.into()];
            all.extend(args.iter().cloned());
            let Ok(mut st) = c.prepare(&sql) else { return vec![] };
            let rows: Vec<(i64, String, String, String, i64)> =
                st.query_map(rusqlite::params_from_iter(all), |r| Ok((r.get(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default(), r.get::<_, Option<String>>(2)?.unwrap_or_default(), r.get(3)?, r.get(4)?))).map(|m| m.flatten().collect()).unwrap_or_default();
            rows.into_iter().map(|(id, bot, r, text, at)| resolve(c, id, bot, r, text, at)).collect()
        });
        let Some(last) = chunk.last().map(|t| t.id) else { break };
        let full = chunk.len() as i64 == CHUNK;
        for t in chunk {
            let mut item = item_of(&t, running);
            if failed_only && item.status != "failed" {
                continue;
            }
            if let Some(n) = &needle {
                let bot_name = app.db.bot(&item.bot).map(|b| b.name).unwrap_or_default();
                let hit = item.title.to_lowercase().contains(n) || bot_name.to_lowercase().contains(n) || item.room.as_deref().is_some_and(|r| r.to_lowercase().contains(n));
                if !hit {
                    continue;
                }
            }
            if item.nothing && item.source == "routine" {
                match fold_group(app, &t, &item, offset) {
                    Some(g) => item = g,
                    None => continue, // a newer run of the same routine and day is the group's anchor
                }
            }
            out.push(item);
            if out.len() as i64 > limit {
                break 'scan;
            }
        }
        if !full {
            break;
        }
        cursor = last;
    }
    let more = out.len() as i64 > limit;
    out.truncate(limit as usize);

    // Steps, and the room's current name, for the items on this page only.
    app.db.with(|c| {
        let mut steps = c.prepare("SELECT COUNT(*) FROM activity WHERE bot_id = ? AND id > ? AND id < ?").unwrap();
        for i in out.iter_mut() {
            i.steps = i.spans.iter().map(|(b, a, e)| steps.query_row(params![b, a, e], |r| r.get::<_, i64>(0)).unwrap_or(0)).sum();
            if i.source == "room"
                && let Ok((id, name)) = c.query_row("SELECT r.id, r.name FROM room_notes n JOIN rooms r ON r.id = n.room_id WHERE n.message_id = ?", [&i.r], |x| Ok((x.get::<_, String>(0)?, x.get::<_, String>(1)?)))
            {
                i.room_id = Some(id);
                i.room = Some(name);
            }
        }
    });
    let days = day_totals(app, &out, offset, bot, room.as_ref(), failed_only);
    let items: Vec<Value> = out
        .iter()
        .map(|i| {
            let mut v = json!({
                "id": i.id, "ref": i.r, "botId": i.bot, "title": i.title, "source": i.source, "room": i.room, "roomId": i.room_id,
                "startedAt": i.started, "finishedAt": i.finished, "ms": i.ms, "status": i.status,
                "costUsd": i.cost, "plan": i.plan, "steps": i.steps, "error": i.error,
            });
            if i.fold.is_some() {
                v["count"] = json!(i.count);
                v["nothing"] = json!(true);
            }
            v
        })
        .collect();
    json!({ "items": items, "more": more, "days": days, "totals": totals(app, at, offset) })
}

/// What a `room=` value stands for: the rooms with that id or name, and the name the start lines carry.
struct RoomMatch {
    ids: Vec<String>,
    names: Vec<String>,
    /// Asked for by id: a line that a note links to belongs to that note's room, whatever name it says.
    by_id: bool,
}

fn room_match(app: &App, want: &str) -> RoomMatch {
    let rows: Vec<(String, String)> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id, name FROM rooms WHERE id = ?1 OR lower(name) = lower(?1)") else { return vec![] };
        s.query_map([want], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    // An id picks exactly that room (through its notes). A name picks every room that has it, and the
    // lines that say that name (a link made before the room was renamed or closed).
    if let Some(r) = rows.iter().find(|r| r.0 == want) {
        // Lines that no note links to (written before notes were linked) are matched by the room's name.
        return RoomMatch { ids: vec![r.0.clone()], names: vec![r.1.clone()], by_id: true };
    }
    let mut names: Vec<String> = rows.iter().map(|r| r.1.clone()).collect();
    if names.is_empty() {
        names.push(want.to_string());
    }
    RoomMatch { ids: rows.into_iter().map(|r| r.0).collect(), names, by_id: false }
}

impl RoomMatch {
    /// A condition on start lines (table alias `t`): the task's message is a note of the room, or the line
    /// is the room's own wording (lines written before notes were linked, and renamed rooms' old names).
    fn sql(&self, t: &str) -> (String, Vec<rusqlite::types::Value>) {
        let mut parts: Vec<String> = Vec::new();
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        if !self.ids.is_empty() {
            parts.push(format!("CAST({t}.ref AS INTEGER) IN (SELECT message_id FROM room_notes WHERE message_id IS NOT NULL AND room_id IN ({}))", vec!["?"; self.ids.len()].join(",")));
            args.extend(self.ids.iter().map(|i| rusqlite::types::Value::from(i.clone())));
        }
        let unlinked = if self.by_id { format!("NOT EXISTS (SELECT 1 FROM room_notes x WHERE x.message_id = CAST({t}.ref AS INTEGER)) AND ") } else { String::new() };
        for n in &self.names {
            parts.push(format!("({unlinked}({t}.text = ? OR {t}.text LIKE ? ESCAPE '\\'))"));
            args.push(format!("Room note in {n}").into());
            args.push(format!("Started: (Room \"{}\". Goal:%", n.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")).into());
        }
        (format!("({})", parts.join(" OR ")), args)
    }
}

/// A quiet routine run as the anchor of its group (the newest run of that routine on that day), with all
/// the group's runs summed. None when a newer run exists: that run is the anchor.
fn fold_group(app: &App, t: &Paired, item: &Item, offset: i32) -> Option<Item> {
    let f = t.finish.as_ref()?;
    // Group by the finish time's day: a run is never split from its group by a start just before midnight.
    let grp = f.grp.clone()?;
    let day = day_of(f.at, offset);
    let (from, to) = (day * 86_400_000 - offset as i64 * 60_000, (day + 1) * 86_400_000 - offset as i64 * 60_000);
    app.db.with(|c| {
        struct Member {
            id: i64,
            bot: String,
            r: String,
            cost: Option<f64>,
            ms: Option<i64>,
        }
        let members: Vec<Member> = c
            .prepare("SELECT id, bot_id, ref, cost_usd, ms FROM activity WHERE kind = 'task_done' AND grp = ? AND at >= ? AND at < ? ORDER BY id DESC")
            .and_then(|mut s| s.query_map(params![grp, from, to], |r| Ok(Member { id: r.get(0)?, bot: r.get(1)?, r: r.get(2)?, cost: r.get(3)?, ms: r.get(4)? })).map(|m| m.flatten().collect()))
            .ok()?;
        if members.first().is_none_or(|m| m.r != t.r || m.bot != t.bot) {
            return None;
        }
        let mut g = Item { count: members.len() as i64, spans: vec![], fold: Some((grp.clone(), day)), ..clone_item(item) };
        g.cost = members.iter().filter_map(|m| m.cost).reduce(|a, b| a + b);
        g.ms = members.iter().filter_map(|m| m.ms).reduce(|a, b| a + b);
        for m in &members {
            let start: Option<i64> = c.query_row("SELECT id FROM activity WHERE kind = 'task_started' AND bot_id = ? AND ref = ? AND id < ? ORDER BY id DESC LIMIT 1", params![m.bot, m.r, m.id], |x| x.get(0)).ok();
            if let Some(sid) = start {
                g.spans.push((m.bot.clone(), sid, m.id));
            }
        }
        Some(g)
    })
}

fn clone_item(i: &Item) -> Item {
    Item {
        id: i.id, r: i.r.clone(), bot: i.bot.clone(), title: i.title.clone(), source: i.source, room: i.room.clone(), room_id: i.room_id.clone(),
        started: i.started, finished: i.finished, ms: i.ms, status: i.status, cost: i.cost, plan: i.plan, steps: i.steps, error: i.error.clone(),
        count: i.count, nothing: i.nothing, spans: i.spans.clone(), fold: i.fold.clone(),
    }
}

/// What each day on the page cost, over all of the day's finished tasks (not only the rows loaded), under the
/// same Bot, room and failed filters. Days are the user's days (`offset`). Newest first.
fn day_totals(app: &App, items: &[Item], offset: i32, bot: Option<&str>, room: Option<&RoomMatch>, failed_only: bool) -> Vec<Value> {
    let mut days: Vec<i64> = items.iter().map(|i| day_of(i.finished.unwrap_or(i.started), offset)).collect();
    days.sort_unstable_by(|a, b| b.cmp(a));
    days.dedup();
    app.db.with(|c| {
        days.into_iter()
            .map(|d| {
                let (from, to) = (d * 86_400_000 - offset as i64 * 60_000, (d + 1) * 86_400_000 - offset as i64 * 60_000);
                let mut sql = String::from(
                    "SELECT COALESCE(SUM(COALESCE(cost_usd, CASE WHEN kind = 'task_done' AND text LIKE 'Finished · $%' THEN CAST(substr(text, instr(text, '$') + 1) AS REAL) END, 0)), 0)
                     FROM activity a INDEXED BY activity_at WHERE at >= ? AND at < ? AND kind IN ('task_done', 'task_failed', 'task_stopped')",
                );
                let mut args: Vec<rusqlite::types::Value> = vec![from.into(), to.into()];
                if let Some(b) = bot {
                    sql.push_str(" AND bot_id = ?");
                    args.push(b.to_string().into());
                }
                if let Some(r) = room {
                    let (cond, a) = r.sql("t");
                    sql.push_str(&format!(" AND EXISTS (SELECT 1 FROM activity t WHERE t.kind = 'task_started' AND t.bot_id = a.bot_id AND t.ref = a.ref AND {cond})"));
                    args.extend(a);
                }
                if failed_only {
                    sql.push_str(" AND kind = 'task_failed'");
                }
                let usd: f64 = c.query_row(&sql, rusqlite::params_from_iter(args), |r| r.get(0)).unwrap_or(0.0);
                let day = DateTime::from_timestamp_millis(from + offset as i64 * 60_000).unwrap_or_default().date_naive();
                json!({ "day": day.to_string(), "usd": usd })
            })
            .collect()
    })
}

/// What was spent today, this week (from Monday) and this month in the user's day, from the
/// usage table; per Bot this month; per room over the room's life (the rooms tables keep only that).
pub(crate) fn totals(app: &App, at: i64, offset_min: i32) -> Value {
    // A call whose page went away without hanging up is charged now, so Costs never lags behind a finished call.
    super::voice::close_stale(app);
    let tz = tz(offset_min);
    let local = DateTime::from_timestamp_millis(at).unwrap_or_default().with_timezone(&tz);
    let midnight = |d: chrono::NaiveDate| tz.from_local_datetime(&d.and_hms_opt(0, 0, 0).unwrap()).unwrap().timestamp_millis();
    let today = local.date_naive();
    let day_start = midnight(today);
    let day_end = midnight(today + Duration::days(1));
    let monday = today - Duration::days(today.weekday().num_days_from_monday() as i64);
    let (week_start, week_end) = (midnight(monday), midnight(monday + Duration::days(7)));
    let (month_start, month_end, _) = super::usage::month_window(at, offset_min);
    let spent = |c: &Connection, from: i64, to: i64| c.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM usage WHERE at >= ? AND at < ?", [from, to], |r| r.get::<_, f64>(0)).unwrap_or(0.0);
    let (today_usd, week_usd, month_usd, by_bot, by_room) = app.db.with(|c| {
        let by_bot: Vec<Value> = c
            .prepare("SELECT bot_id, SUM(cost_usd) AS s FROM usage WHERE at >= ? AND at < ? AND cost_usd IS NOT NULL GROUP BY bot_id HAVING s > 0 ORDER BY s DESC")
            .and_then(|mut s| s.query_map([month_start, month_end], |r| Ok(json!({ "botId": r.get::<_, String>(0)?, "usd": r.get::<_, f64>(1)? }))).map(|rows| rows.flatten().collect()))
            .unwrap_or_default();
        let by_room: Vec<Value> = c
            .prepare("SELECT id, name, spent_usd FROM rooms WHERE spent_usd > 0 ORDER BY spent_usd DESC, name")
            .and_then(|mut s| s.query_map([], |r| Ok(json!({ "roomId": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "usd": r.get::<_, f64>(2)? }))).map(|rows| rows.flatten().collect()))
            .unwrap_or_default();
        (spent(c, day_start, day_end), spent(c, week_start, week_end), spent(c, month_start, month_end), by_bot, by_room)
    });
    // This month by how it was paid: real money on API keys, and plan use as its API-price estimate (not charged).
    let part = |kind: &str| app.db.with(|c| {
        c.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM usage WHERE at >= ? AND at < ? AND billing = ?", params![month_start, month_end, kind], |r| r.get::<_, f64>(0)).unwrap_or(0.0)
    });
    let (month_api, month_plan) = (part("api"), part("subscription"));
    // Today and this week, the same split (the Costs tiles show paid dollars, with "+ ≈$ on plans" beside them).
    let split = |from: i64, to: i64| app.db.with(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(CASE WHEN billing = 'api' THEN cost_usd END), 0), COALESCE(SUM(CASE WHEN billing = 'subscription' THEN cost_usd END), 0) FROM usage WHERE at >= ? AND at < ?",
            [from, to],
            |r| Ok((r.get::<_, f64>(0)?, r.get::<_, f64>(1)?)),
        )
        .unwrap_or((0.0, 0.0))
    });
    let ((today_api, today_plan), (week_api, week_plan)) = (split(day_start, day_end), split(week_start, week_end));
    // By Bot today, the same split: [{ botId, apiUsd, planUsd }], biggest first.
    let today_by_bot: Vec<Value> = app.db.with(|c| {
        c.prepare(
            "SELECT bot_id, COALESCE(SUM(CASE WHEN billing = 'api' THEN cost_usd END), 0) AS a, COALESCE(SUM(CASE WHEN billing = 'subscription' THEN cost_usd END), 0) AS p
             FROM usage WHERE at >= ? AND at < ? AND cost_usd IS NOT NULL GROUP BY bot_id HAVING a + p > 0 ORDER BY a + p DESC",
        )
        .and_then(|mut s| s.query_map([day_start, day_end], |r| Ok(json!({ "botId": r.get::<_, String>(0)?, "apiUsd": r.get::<_, f64>(1)?, "planUsd": r.get::<_, f64>(2)? }))).map(|rows| rows.flatten().collect()))
        .unwrap_or_default()
    });
    // Rows from before billing was recorded (or a Pi run): no guess, so in the total but in neither part.
    let month_unknown = (month_usd - month_api - month_plan).max(0.0);
    // Per Bot this month, the same split: { botId: { apiUsd, planUsd } } (a run of unknown billing, e.g. Pi, is in neither).
    let paid: serde_json::Map<String, Value> = app.db.with(|c| {
        c.prepare(
            "SELECT bot_id, SUM(CASE WHEN billing = 'api' THEN cost_usd ELSE 0 END), SUM(CASE WHEN billing = 'subscription' THEN cost_usd ELSE 0 END)
             FROM usage WHERE at >= ? AND at < ? AND cost_usd IS NOT NULL GROUP BY bot_id",
        )
        .and_then(|mut s| {
            s.query_map([month_start, month_end], |r| Ok((r.get::<_, String>(0)?, json!({ "apiUsd": r.get::<_, f64>(1)?, "planUsd": r.get::<_, f64>(2)? }))))
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default()
    });
    // Live voice (provider gemini-live) apart from the Bots' own AI: today, this week, this month, and per Bot today and this month.
    let voice_sum = |from: i64, to: i64| app.db.with(|c| c.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM usage WHERE provider IN ('gemini-live', 'openai-realtime', 'xai-realtime', 'google-voice-v2') AND at >= ? AND at < ?", [from, to], |r| r.get::<_, f64>(0)).unwrap_or(0.0));
    let voice_by_bot = |from: i64, to: i64| -> serde_json::Map<String, Value> {
        app.db.with(|c| {
            c.prepare("SELECT bot_id, SUM(cost_usd) FROM usage WHERE provider IN ('gemini-live', 'openai-realtime', 'xai-realtime', 'google-voice-v2') AND at >= ? AND at < ? GROUP BY bot_id")
                .and_then(|mut s| s.query_map([from, to], |r| Ok((r.get::<_, String>(0)?, json!(r.get::<_, f64>(1)?)))).map(|rows| rows.flatten().collect()))
                .unwrap_or_default()
        })
    };
    let voice = json!({
        "todayUsd": voice_sum(day_start, day_end), "weekUsd": voice_sum(week_start, week_end), "monthUsd": voice_sum(month_start, month_end),
        "todayByBot": voice_by_bot(day_start, day_end), "monthByBot": voice_by_bot(month_start, month_end),
    });
    json!({ "voice": voice, "todayUsd": today_usd, "weekUsd": week_usd, "monthUsd": month_usd, "monthApiUsd": month_api, "monthPlanUsd": month_plan, "monthUnsplitUsd": (month_unknown * 1e6).round() / 1e6, "todayApiUsd": today_api, "todayPlanUsd": today_plan, "weekApiUsd": week_api, "weekPlanUsd": week_plan, "todayByBot": today_by_bot, "byBot": by_bot, "paidByBot": paid, "byRoom": by_room })
}

async fn tasks(State(app): State<AppState>, axum::Extension(caller): axum::Extension<crate::Caller>, Query(q): Query<TasksQ>) -> Result<Json<Value>, super::ApiError> {
    super::user_only(caller)?;
    let running = |bot: &str, msg: i64| app.current_task(bot).is_some_and(|(m, _)| m == msg);
    Ok(Json(tasks_json(&app, &q, now(), &running)))
}

#[derive(Deserialize, Default)]
struct StepsQ {
    /// The Bot that ran the task. Left out, it is found from the ref.
    bot: Option<String>,
}

/// The lines of one task, oldest first, without its start and finish lines. A message id is
/// the ref and belongs to one Bot, so `?bot=` is optional: without it the Bot comes from the
/// ref's start line.
fn steps_json(app: &App, reference: &str, bot: Option<&str>) -> Option<Value> {
    let bot = bot.filter(|b| !b.is_empty());
    // The latest start of that ref (and Bot), if it was run more than once.
    let task = app.db.with(|c| {
        let (id, b, text, at): (i64, String, String, i64) = match bot {
            Some(b) => c.query_row("SELECT id, bot_id, text, at FROM activity WHERE kind = 'task_started' AND ref = ? AND bot_id = ? ORDER BY id DESC LIMIT 1", params![reference, b], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))),
            None => c.query_row("SELECT id, bot_id, text, at FROM activity WHERE kind = 'task_started' AND ref = ? ORDER BY id DESC LIMIT 1", [reference], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))),
        }
        .ok()?;
        Some(resolve(c, id, b, reference.to_string(), text, at))
    })?;
    let rows: Vec<Value> = app.db.with(|c| {
        let mut s = c.prepare("SELECT id, bot_id, kind, text, rule, ref, at FROM activity WHERE bot_id = ? AND id > ? AND id < ? ORDER BY id").unwrap();
        s.query_map(params![task.bot, task.id, task.end_id], row_json).unwrap().flatten().collect()
    });
    Some(json!({ "ref": reference, "botId": task.bot, "items": rows }))
}

async fn task_steps(State(app): State<AppState>, axum::Extension(caller): axum::Extension<crate::Caller>, axum::extract::Path(reference): axum::extract::Path<String>, Query(q): Query<StepsQ>) -> Result<Json<Value>, (axum::http::StatusCode, Json<Value>)> {
    if caller != crate::Caller::User {
        return Err((axum::http::StatusCode::FORBIDDEN, Json(json!({ "error": "Only the user can do this" }))));
    }
    steps_json(&app, &reference, q.bot.as_deref()).map(Json).ok_or((axum::http::StatusCode::NOT_FOUND, Json(json!({ "error": "That task was not found." }))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;
    use chrono::Utc;
    use std::sync::Arc;
    use std::time::Duration as Wait;

    fn test_app() -> Arc<App> {
        let dir = std::env::temp_dir().join(format!("activity-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        App::new(
            db,
            Config {
                data_dir: dir.join("data"),
                workspace: dir.clone(),
                user_name: "Tester".into(),
                bin_dir: dir,
                api_url: "http://127.0.0.1:1".into(),
                bot_token: "t".repeat(24),
                run_timeout: Wait::from_secs(5),
                default_harness: "claude".into(),
            },
            None,
        )
    }

    #[test]
    fn tool_steps_are_kept_per_bot_and_read_oldest_first() {
        let app = test_app();
        tool_step(&app, "a", 7, "Reading: src/main.rs");
        tool_step(&app, "a", 7, "Searching: todo");
        tool_step(&app, "b", 9, "Running: ls");
        let rows: Vec<(String, String)> = app.db.with(|c| {
            let mut s = c.prepare("SELECT ref, label FROM tool_steps WHERE bot_id = 'a' ORDER BY id").unwrap();
            s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect()
        });
        assert_eq!(rows, vec![("7".to_string(), "Reading: src/main.rs".to_string()), ("7".to_string(), "Searching: todo".to_string())]);
    }

    #[test]
    fn a_command_is_stored_without_keys_or_tokens() {
        let app = test_app();
        let cmd = "Running: curl -H \"Authorization: Bearer abc123SECRETvalue\" https://u:hunter2@h.io/x --token=tok_live_999 --password hush OPENAI_API_KEY=sk-FAKEKEY1234567890 -k sk-FAKEKEY1234567890 ls";
        tool_step(&app, "a", 1, cmd);
        let got: String = app.db.with(|c| c.query_row("SELECT label FROM tool_steps WHERE bot_id = 'a'", [], |r| r.get(0)).unwrap());
        for secret in ["abc123SECRETvalue", "hunter2", "tok_live_999", "hush", "sk-FAKEKEY1234567890"] {
            assert!(!got.contains(secret), "{secret} stored in {got}");
        }
        assert!(got.contains("--token=***") && got.contains("curl") && got.ends_with(" ls"), "{got}");
    }

    #[tokio::test]
    async fn a_bot_reads_only_its_own_tool_steps() {
        let app = test_app();
        tool_step(&app, "a", 7, "Reading: a.rs");
        tool_step(&app, "b", 9, "Running: ls");
        let get = |c: crate::Caller, bot: &str, from: Option<&str>| {
            let q = ToolQ { bot: bot.into(), from: from.map(String::from), limit: None };
            tool_steps_list(State(app.clone()), axum::Extension(c), Query(q))
        };
        let st = |r: Result<Json<Value>, crate::ApiError>| r.err().map(|e| e.0);
        assert_eq!(st(get(crate::Caller::Bot, "a", None).await), Some(axum::http::StatusCode::FORBIDDEN));
        assert_eq!(st(get(crate::Caller::Bot, "b", Some("a")).await), Some(axum::http::StatusCode::FORBIDDEN));
        let own = get(crate::Caller::Bot, "a", Some("a")).await.unwrap().0;
        assert_eq!(own["items"].as_array().unwrap().len(), 1);
        assert_eq!(own["items"][0]["label"], "Reading: a.rs");
        // The owner reads every Bot's steps, with no `from`.
        assert_eq!(get(crate::Caller::User, "a", None).await.unwrap().0["items"].as_array().unwrap().len(), 1);
        assert_eq!(get(crate::Caller::User, "b", None).await.unwrap().0["items"][0]["label"], "Running: ls");
    }

    /// Writes one activity line at a chosen time. Returns its id.
    #[allow(clippy::too_many_arguments)]
    fn put(app: &App, bot: &str, kind: &str, text: &str, r: &str, at: i64, cost: Option<f64>, ms: Option<i64>) -> i64 {
        app.db.with(|c| {
            c.execute("INSERT INTO activity (bot_id, kind, text, ref, at, cost_usd, ms) VALUES (?, ?, ?, ?, ?, ?, ?)", params![bot, kind, text, r, at, cost, ms]).unwrap();
            c.last_insert_rowid()
        })
    }
    /// A started and a finished line, written the way the old code wrote them (no cost column).
    fn task(app: &App, bot: &str, r: &str, start: &str, finish: &str, at: i64, secs: i64) {
        put(app, bot, "task_started", start, r, at, None, None);
        let kind = if finish.starts_with("Stopped") { "task_failed" } else { "task_done" };
        put(app, bot, kind, finish, r, at + secs * 1000, None, None);
    }
    fn usage(app: &App, bot: &str, cost: Option<f64>, at: i64) {
        app.db.with(|c| c.execute("INSERT INTO usage (bot_id, provider, input_tokens, output_tokens, cost_usd, at) VALUES (?, 'claude', 10, 10, ?, ?)", params![bot, cost, at]).unwrap());
    }
    fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
        Utc.with_ymd_and_hms(y, m, d, h, min, 0).unwrap().timestamp_millis()
    }
    fn none(_: &str, _: i64) -> bool {
        false
    }
    fn get(app: &App, q: TasksQ) -> Value {
        tasks_json(app, &q, utc(2026, 11, 18, 12, 0), &none)
    }
    fn q() -> TasksQ {
        TasksQ::default()
    }
    #[test]
    fn search_matches_title_bot_and_sprint_text() {
        let app = test_app();
        task(&app, "a", "1", "Started: Plan the Trip", "Finished · $0.10", T0, 60);
        task(&app, "a", "2", "Started: Fix the printer", "Finished · $0.20", T0 + 100_000, 60);
        let hit = |s: &str| ids(&get(&app, TasksQ { q: Some(s.into()), ..q() })).len();
        assert_eq!(hit("trip"), 1);
        assert_eq!(hit("  PRINTER "), 1);
        assert_eq!(hit("the"), 2);
        assert_eq!(hit("nothing-like-this"), 0);
        assert_eq!(hit(""), 2);
    }
    fn ids(v: &Value) -> Vec<i64> {
        v["items"].as_array().unwrap().iter().map(|i| i["id"].as_i64().unwrap()).collect()
    }

    const T0: i64 = 1_700_000_000_000;

    #[test]
    fn a_start_and_a_finish_make_one_task_with_what_it_cost() {
        let app = test_app();
        // An old finish line: no cost column, the cost is in the text.
        task(&app, "a", "5", "Started: Plan the trip", "Finished · $0.48", T0, 60);
        put(&app, "a", "approval_asked", "Asked about the hotel", "9", T0 + 1000, None, None);
        // Put the step lines inside the first task, then a second task with the new columns.
        let s = put(&app, "b", "task_started", "Started: Write the post", "6", T0 + 5000, None, None);
        put(&app, "b", "file", "Saved post.md", "", T0 + 6000, None, None);
        put(&app, "b", "task_done", "Finished · $0.01", "6", T0 + 9000, Some(0.0123), Some(4000));
        let v = get(&app, q());
        let items = v["items"].as_array().unwrap();
        assert_eq!(items.len(), 2);
        // Newest start first.
        let b = &items[0];
        assert_eq!((b["ref"].as_str(), b["botId"].as_str(), b["title"].as_str(), b["source"].as_str(), b["status"].as_str()), (Some("6"), Some("b"), Some("Write the post"), Some("you"), Some("done")));
        // The columns win over the text.
        assert_eq!((b["costUsd"].as_f64(), b["ms"].as_i64(), b["steps"].as_i64(), b["plan"].as_bool()), (Some(0.0123), Some(4000), Some(1), Some(false)));
        assert_eq!((b["id"].as_i64(), b["startedAt"].as_i64(), b["finishedAt"].as_i64()), (Some(s), Some(T0 + 5000), Some(T0 + 9000)));
        let a = &items[1];
        assert_eq!((a["title"].as_str(), a["costUsd"].as_f64(), a["ms"].as_i64(), a["steps"].as_i64(), a["room"].clone()), (Some("Plan the trip"), Some(0.48), Some(60_000), Some(0), Value::Null));
        // The finish lines themselves never count as steps, and neither does another Bot's line.
        assert!(a.get("count").is_none() && a.get("nothing").is_none());
    }

    #[test]
    fn a_finish_line_with_no_start_is_not_a_task() {
        let app = test_app();
        // A sent draft logs a task_done that has no start.
        put(&app, "a", "task_done", "Sent the draft to Sam", "77", T0, None, None);
        assert!(ids(&get(&app, q())).is_empty());
    }

    #[test]
    fn running_only_while_that_bot_runs_that_message() {
        let app = test_app();
        put(&app, "a", "task_started", "Started: Research prices", "7", T0, None, None);
        let at = utc(2026, 11, 18, 12, 0);
        let live = tasks_json(&app, &q(), at, &|bot, msg| bot == "a" && msg == 7);
        let t = &live["items"][0];
        assert_eq!((t["status"].as_str(), t["costUsd"].clone(), t["finishedAt"].clone(), t["ms"].clone(), t["error"].clone()), (Some("running"), Value::Null, Value::Null, Value::Null, Value::Null));
        // The Bot runs something else, or nothing: the line was abandoned.
        for run in [&|_: &str, _: i64| false, &|bot: &str, msg: i64| bot == "a" && msg == 8, &|bot: &str, msg: i64| bot == "z" && msg == 7] as [&dyn Fn(&str, i64) -> bool; 3] {
            let v = tasks_json(&app, &q(), at, run);
            let t = &v["items"][0];
            assert_eq!((t["status"].as_str(), t["costUsd"].clone(), t["finishedAt"].clone(), t["error"].as_str()), (Some("failed"), Value::Null, Value::Null, Some("The run did not finish.")));
        }
        // An abandoned task is a failed one for the filter, a running one is not.
        assert_eq!(ids(&tasks_json(&app, &TasksQ { failed: Some("1".into()), ..q() }, at, &|_, _| true)).len(), 0);
        assert_eq!(ids(&tasks_json(&app, &TasksQ { failed: Some("1".into()), ..q() }, at, &none)).len(), 1);
    }

    #[test]
    fn an_abandoned_task_ends_at_the_bots_next_start() {
        let app = test_app();
        put(&app, "a", "task_started", "Started: First", "1", T0, None, None);
        put(&app, "a", "file", "Saved a.md", "", T0 + 100, None, None);
        put(&app, "a", "task_started", "Started: Second", "2", T0 + 1000, None, None);
        put(&app, "a", "file", "Saved b.md", "", T0 + 1100, None, None);
        put(&app, "a", "file", "Saved c.md", "", T0 + 1200, None, None);
        put(&app, "a", "task_done", "Finished", "2", T0 + 2000, None, None);
        let v = get(&app, q());
        let by = |r: &str| v["items"].as_array().unwrap().iter().find(|i| i["ref"] == r).unwrap().clone();
        assert_eq!((by("1")["status"].as_str(), by("1")["steps"].as_i64()), (Some("failed"), Some(1)));
        assert_eq!((by("2")["status"].as_str(), by("2")["steps"].as_i64()), (Some("done"), Some(2)));
        // The steps route agrees with the count.
        let s = steps_json(&app, "1", None).unwrap();
        assert_eq!(s["items"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_failed_task_keeps_its_reason_and_cost() {
        let app = test_app();
        task(&app, "a", "1", "Started: Good", "Finished · $0.10", T0, 10);
        put(&app, "a", "task_started", "Started: Bad", "2", T0 + 20_000, None, None);
        put(&app, "a", "task_failed", "Stopped: Timed out after 30 minutes", "2", T0 + 50_000, Some(0.2), Some(30_000));
        let v = get(&app, TasksQ { failed: Some("1".into()), ..q() });
        let items = v["items"].as_array().unwrap();
        assert_eq!(items.len(), 1);
        let t = &items[0];
        assert_eq!((t["status"].as_str(), t["error"].as_str(), t["costUsd"].as_f64(), t["ms"].as_i64()), (Some("failed"), Some("Timed out after 30 minutes"), Some(0.2), Some(30_000)));
        assert_eq!(get(&app, q())["items"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn plan_means_tokens_without_a_cost() {
        let app = test_app();
        task(&app, "a", "1", "Started: Covered", "Finished · plan", T0, 5);
        task(&app, "a", "2", "Started: Unreported", "Finished", T0 + 10_000, 5);
        let v = get(&app, q());
        let by = |r: &str| v["items"].as_array().unwrap().iter().find(|i| i["ref"] == r).unwrap().clone();
        assert_eq!((by("1")["plan"].as_bool(), by("1")["costUsd"].clone()), (Some(true), Value::Null));
        assert_eq!((by("2")["plan"].as_bool(), by("2")["costUsd"].clone()), (Some(false), Value::Null));
    }

    #[test]
    fn prefixes_are_removed_and_the_source_is_set() {
        let app = test_app();
        let long = "x".repeat(300);
        let starts = [
            ("Started: Do a thing", "you"),
            ("Routine: Morning: check the inbox", "routine"),
            ("Asked by another Bot: Find a venue", "bot"),
            ("Got a reply: Venue A is free", "reply"),
            ("Room note in Workshop launch", "room"),
            ("Started: (Room \"Old room\". Goal: Run it. Lead: A. Text you write here is read by nobody.", "room"),
            ("Huddle question", "huddle"),
            ("Group chat message", "group"),
        ];
        for (n, (s, _)) in starts.iter().enumerate() {
            task(&app, "a", &n.to_string(), s, "Finished", T0 + n as i64 * 10_000, 1);
        }
        task(&app, "a", "9", &format!("Started: {long}"), "Finished", T0 + 99_000, 1);
        let v = get(&app, q());
        let items = v["items"].as_array().unwrap();
        let by = |r: &str| items.iter().find(|i| i["ref"] == r).unwrap().clone();
        let want = [("Do a thing", "you", None), ("Morning: check the inbox", "routine", None), ("Find a venue", "bot", None), ("Venue A is free", "reply", None), ("Sprint note", "room", Some("Workshop launch")), ("Sprint note", "room", Some("Old room")), ("Huddle question", "huddle", None), ("Group chat message", "group", None)];
        for (n, (title, source, room)) in want.iter().enumerate() {
            let i = by(&n.to_string());
            assert_eq!((i["title"].as_str(), i["source"].as_str(), i["room"].as_str()), (Some(*title), Some(*source), *room));
        }
        assert_eq!(by("9")["title"].as_str().unwrap().chars().count(), 140);
    }

    #[test]
    fn nothing_new_routine_runs_fold_per_routine_and_day() {
        let app = test_app();
        let day = utc(2026, 11, 17, 6, 0);
        let nothing = "Routine ran: nothing new";
        // Three quiet runs of one routine, one cost reported, two with the plan only.
        for (n, cost) in [(1, Some(0.02)), (2, None), (3, Some(0.01))] {
            put(&app, "a", "task_started", "Routine: Inbox: check it", &n.to_string(), day + n * 3_600_000, None, None);
            put(&app, "a", "task_done", nothing, &n.to_string(), day + n * 3_600_000 + 2000, cost, Some(2000));
        }
        // A quiet run of the same routine the next day, another routine the same day, and a run that found something.
        task(&app, "a", "4", "Routine: Inbox: check it", nothing, day + 86_400_000, 2);
        task(&app, "a", "5", "Routine: Rates: look", nothing, day + 3_600_000, 2);
        task(&app, "a", "6", "Routine: Inbox: check it", "Finished · $0.30", day + 5 * 3_600_000, 9);
        let v = get(&app, q());
        let items = v["items"].as_array().unwrap();
        // Day 1 group + day 2 single (folded too: it is a group of one) + Rates + the real run = 4 items.
        assert_eq!(items.len(), 4, "{items:?}");
        let group = items.iter().find(|i| i["title"] == "Inbox: check it" && i["count"] == 3).unwrap();
        assert_eq!((group["nothing"].as_bool(), group["source"].as_str(), group["status"].as_str(), group["ms"].as_i64()), (Some(true), Some("routine"), Some("done"), Some(6000)));
        assert!((group["costUsd"].as_f64().unwrap() - 0.03).abs() < 1e-9);
        // The anchor is the newest member, so the group sorts where its newest run happened.
        assert_eq!(group["ref"], "3");
        let one = items.iter().find(|i| i["ref"] == "4").unwrap();
        assert_eq!((one["count"].as_i64(), one["nothing"].as_bool()), (Some(1), Some(true)));
        let real = items.iter().find(|i| i["ref"] == "6").unwrap();
        assert!(real.get("count").is_none());
        // Failed runs of a routine are never folded.
        assert_eq!(get(&app, TasksQ { failed: Some("1".into()), ..q() })["items"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn folding_follows_the_users_day() {
        let app = test_app();
        // 23:30 and 00:30 UTC: two days in UTC, one day in UTC+1.
        task(&app, "a", "1", "Routine: Check", "Routine ran: nothing new", utc(2026, 11, 17, 23, 30), 1);
        task(&app, "a", "2", "Routine: Check", "Routine ran: nothing new", utc(2026, 11, 18, 0, 30), 1);
        assert_eq!(get(&app, q())["items"].as_array().unwrap().len(), 2);
        let v = get(&app, TasksQ { offset: Some(60), ..q() });
        assert_eq!(v["items"].as_array().unwrap().len(), 1);
        assert_eq!(v["items"][0]["count"], 2);
    }

    #[test]
    fn a_routine_folds_by_its_id_when_the_text_differs() {
        let app = test_app();
        app.db.with(|c| {
            c.execute_batch("PRAGMA foreign_keys = OFF; INSERT INTO routine_runs (routine_id, bot_id, message_id, started_at) VALUES ('rt', 'a', 1, 1), ('rt', 'a', 2, 2);").unwrap();
        });
        task(&app, "a", "1", "Routine: Hook: event 1", "Routine ran: nothing new", T0, 1);
        task(&app, "a", "2", "Routine: Hook: event 2", "Routine ran: nothing new", T0 + 1000, 1);
        let v = get(&app, q());
        assert_eq!(v["items"].as_array().unwrap().len(), 1);
        assert_eq!(v["items"][0]["count"], 2);
    }

    #[test]
    fn paging_never_splits_or_drops_a_task_or_a_group() {
        let app = test_app();
        let day = utc(2026, 11, 17, 6, 0);
        let mut n = 0;
        // Ten plain tasks, with quiet runs of two routines between them on the same day.
        for i in 0..10 {
            n += 1;
            task(&app, "a", &n.to_string(), &format!("Started: Job {i}"), "Finished · $0.05", day + i * 60_000, 5);
            for (routine, k) in [("One", 0), ("Two", 1)] {
                if i % 3 == k {
                    n += 1;
                    task(&app, "a", &n.to_string(), &format!("Routine: {routine}: look"), "Routine ran: nothing new", day + i * 60_000 + 20_000, 2);
                }
            }
        }
        let all = get(&app, TasksQ { limit: Some(200), ..q() });
        let whole = ids(&all);
        assert!(whole.len() < n as usize, "folding should have joined some runs");
        for limit in [1, 2, 3, 5] {
            let mut seen: Vec<Value> = Vec::new();
            let mut before = None;
            loop {
                let page = get(&app, TasksQ { limit: Some(limit), before, ..q() });
                let items = page["items"].as_array().unwrap().clone();
                assert!(items.len() as i64 <= limit);
                before = items.last().map(|i| i["id"].as_i64().unwrap());
                seen.extend(items);
                if !page["more"].as_bool().unwrap() {
                    break;
                }
            }
            // The same items, in the same order, each exactly as in the one big page (counts and sums included).
            assert_eq!(seen, all["items"].as_array().unwrap().clone(), "limit {limit}");
        }
        // A page can end in the middle of a day's quiet runs and the next one still holds the whole group.
        let first = get(&app, TasksQ { limit: Some(1), ..q() });
        assert_eq!(first["more"], true);
        let totals_same = get(&app, TasksQ { limit: Some(1), before: Some(1), ..q() })["totals"].clone();
        assert_eq!(totals_same, first["totals"]);
    }

    #[test]
    fn filters_by_bot_and_room() {
        let app = test_app();
        task(&app, "a", "1", "Started: Mine", "Finished", T0, 1);
        task(&app, "b", "2", "Started: Theirs", "Finished", T0 + 10_000, 1);
        task(&app, "a", "3", "Room note in Workshop launch", "Finished · $0.02", T0 + 20_000, 1);
        task(&app, "b", "4", "Room note in Other", "Finished", T0 + 30_000, 1);
        app.db.with(|c| c.execute("INSERT INTO rooms (id, name, lead_bot) VALUES ('r1', 'Workshop launch', 'a')", []).unwrap());
        let refs = |v: Value| -> Vec<String> { v["items"].as_array().unwrap().iter().map(|i| i["ref"].as_str().unwrap().to_string()).collect() };
        assert_eq!(refs(get(&app, TasksQ { bot: Some("a".into()), ..q() })), ["3", "1"]);
        assert_eq!(refs(get(&app, TasksQ { room: Some("Workshop launch".into()), ..q() })), ["3"]);
        assert_eq!(refs(get(&app, TasksQ { room: Some("r1".into()), ..q() })), ["3"]);
        assert_eq!(refs(get(&app, TasksQ { room: Some("Other".into()), bot: Some("a".into()), ..q() })), Vec::<String>::new());
        assert_eq!(refs(get(&app, TasksQ { bot: Some("".into()), room: Some("".into()), ..q() })).len(), 4);
    }

    #[test]
    fn old_tables_gain_the_columns_once() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE activity (id INTEGER PRIMARY KEY AUTOINCREMENT, bot_id TEXT, kind TEXT NOT NULL, text TEXT NOT NULL, rule TEXT, ref TEXT, at INTEGER NOT NULL); INSERT INTO activity (bot_id, kind, text, ref, at) VALUES ('a', 'task_done', 'Finished · $0.48', '1', 5);").unwrap();
        F.migrate(&c);
        F.migrate(&c);
        let row: (Option<f64>, Option<i64>) = c.query_row("SELECT cost_usd, ms FROM activity", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!(row, (None, None));
        assert_eq!(cost_from_text("Finished · $0.48"), Some(0.48));
        assert_eq!(cost_from_text("Finished · $0.001"), Some(0.001));
        assert_eq!(cost_from_text("Finished · plan"), None);
        assert_eq!(cost_from_text("Finished"), None);
    }

    #[test]
    fn the_finish_line_stores_cost_and_time() {
        let app = test_app();
        let s = RunSummary { message_id: 12, role: "user".into(), started_at: T0, finished_at: T0 + 90_000, cost_usd: Some(0.0456), ..Default::default() };
        F.on_run_finished(&app, "a", &s);
        let row: (Option<f64>, Option<i64>, String) = app.db.with(|c| c.query_row("SELECT cost_usd, ms, text FROM activity WHERE kind = 'task_done'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap());
        assert_eq!(row, (Some(0.0456), Some(90_000), "Finished · $0.05".to_string()));
        // A failure and a quiet routine keep them too; no clock means no duration.
        F.on_run_finished(&app, "a", &RunSummary { message_id: 13, error: Some("boom".into()), cost_usd: Some(0.5), ..Default::default() });
        let row: (Option<f64>, Option<i64>) = app.db.with(|c| c.query_row("SELECT cost_usd, ms FROM activity WHERE kind = 'task_failed'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap());
        assert_eq!(row, (Some(0.5), None));
    }

    #[test]
    fn totals_follow_the_users_day_week_and_month() {
        let app = test_app();
        usage(&app, "a", Some(1.0), utc(2026, 10, 31, 23, 59)); // last month
        usage(&app, "a", Some(2.0), utc(2026, 11, 8, 23, 59)); // Sunday, the week before
        usage(&app, "a", Some(4.0), utc(2026, 11, 15, 23, 59)); // Sunday night, same week as Mon the 9th
        usage(&app, "b", Some(8.0), utc(2026, 11, 17, 23, 59)); // Tuesday night
        usage(&app, "b", Some(16.0), utc(2026, 11, 18, 0, 10)); // Wednesday just after midnight
        usage(&app, "b", None, utc(2026, 11, 18, 0, 20)); // plan: no cost
        let t = |at: i64, off: i32| -> (f64, f64, f64) {
            let v = totals(&app, at, off);
            (v["todayUsd"].as_f64().unwrap(), v["weekUsd"].as_f64().unwrap(), v["monthUsd"].as_f64().unwrap())
        };
        // Wed 18th 00:30 UTC. The day starts at midnight, the week on Monday the 16th, the month on the 1st.
        assert_eq!(t(utc(2026, 11, 18, 0, 30), 0), (16.0, 24.0, 30.0));
        // In UTC+1 it is 01:30, the day began at 23:00 UTC the evening before, and the month began
        // on 31 Oct at 23:00 UTC, so that last minute of October UTC counts for November.
        assert_eq!(t(utc(2026, 11, 18, 0, 30), 60), (24.0, 28.0, 31.0));
        // Monday 16th 00:30 UTC: the week starts that day, so Sunday night (4.0) is not in it.
        // (This test has rows later than "now", and they count: the window is the whole week.)
        assert_eq!(t(utc(2026, 11, 16, 0, 30), 0).1, 24.0);
        // The same instant in UTC-1 is still Sunday 23:30: that week started Monday the 9th.
        assert_eq!(t(utc(2026, 11, 16, 0, 30), -60).1, 4.0);
        // Month edge: Dec 1st 00:30 UTC is December, but still the 30th of November in UTC-1.
        usage(&app, "a", Some(32.0), utc(2026, 12, 1, 0, 10));
        assert_eq!(t(utc(2026, 12, 1, 0, 30), 0).2, 32.0);
        assert_eq!(t(utc(2026, 12, 1, 0, 30), -60).2, 62.0);
        // By Bot, this month, biggest first, plan-only rows left out.
        let by = totals(&app, utc(2026, 11, 18, 0, 30), 0)["byBot"].clone();
        assert_eq!(by, json!([{ "botId": "b", "usd": 24.0 }, { "botId": "a", "usd": 6.0 }]));
    }

    /// Rob, Nov 17: one clear view of real API money versus plan use (an API-price estimate). Rows carry how they were paid.
    #[test]
    fn totals_split_this_month_into_api_money_and_plan_estimate() {
        let app = test_app();
        let at = utc(2026, 11, 17, 12, 0);
        usage(&app, "a", Some(1.25), at);
        usage(&app, "a", Some(0.5), at);
        usage(&app, "b", Some(3.0), at);
        usage(&app, "c", Some(9.0), at); // billing unknown (Pi): in the total, in neither part
        app.db.with(|c| c.execute("UPDATE usage SET billing = CASE bot_id WHEN 'a' THEN 'api' WHEN 'b' THEN 'subscription' END", []).unwrap());
        usage(&app, "b", Some(0.25), at);
        app.db.with(|c| c.execute("UPDATE usage SET billing = 'api' WHERE id = (SELECT MAX(id) FROM usage)", []).unwrap());
        let v = totals(&app, at, 0);
        assert_eq!((v["monthUsd"].as_f64(), v["monthApiUsd"].as_f64(), v["monthPlanUsd"].as_f64()), (Some(14.0), Some(2.0), Some(3.0)));
        assert_eq!(v["paidByBot"]["a"], json!({ "apiUsd": 1.75, "planUsd": 0.0 }));
        assert_eq!(v["paidByBot"]["b"], json!({ "apiUsd": 0.25, "planUsd": 3.0 }), "a Bot that switched mid-month shows both");
        assert_eq!(v["paidByBot"]["c"], json!({ "apiUsd": 0.0, "planUsd": 0.0 }));
        assert_eq!(v["monthUnsplitUsd"].as_f64(), Some(9.0), "a row of unknown billing is named, not guessed");
    }

    /// Design strategy decision 1: the tiles show paid dollars with plan use beside them; By Bot today carries the split.
    #[test]
    fn today_and_week_split_paid_from_plan_and_by_bot_today() {
        let app = test_app();
        let now = utc(2026, 11, 18, 12, 0);
        usage(&app, "a", Some(1.0), utc(2026, 11, 18, 9, 0)); // today, key
        usage(&app, "b", Some(2.0), utc(2026, 11, 18, 10, 0)); // today, plan
        usage(&app, "a", Some(4.0), utc(2026, 11, 16, 10, 0)); // Monday, key
        usage(&app, "c", Some(8.0), utc(2026, 11, 18, 11, 0)); // today, unknown: in neither
        app.db.with(|c| c.execute("UPDATE usage SET billing = CASE bot_id WHEN 'a' THEN 'api' WHEN 'b' THEN 'subscription' END", []).unwrap());
        let v = totals(&app, now, 0);
        assert_eq!((v["todayApiUsd"].as_f64(), v["todayPlanUsd"].as_f64()), (Some(1.0), Some(2.0)));
        assert_eq!((v["weekApiUsd"].as_f64(), v["weekPlanUsd"].as_f64()), (Some(5.0), Some(2.0)));
        assert_eq!(v["todayByBot"], json!([{ "botId": "b", "apiUsd": 0.0, "planUsd": 2.0 }, { "botId": "a", "apiUsd": 1.0, "planUsd": 0.0 }]));
    }

    /// Rob, Nov 18 1:02 AM: "wipe those metrics, they are wrong, and start me from scratch". Once, kept aside, not counted.
    #[test]
    fn the_fresh_start_sets_old_cost_rows_aside_once() {
        let app = test_app();
        let at = utc(2026, 11, 17, 12, 0);
        usage(&app, "a", Some(10.63), at);
        app.db.with(|c| c.execute("INSERT INTO rooms (id, name, lead_bot, spent_usd) VALUES ('r1', 'GTM', 'a', 3.96)", []).unwrap());
        crate::features::usage::fresh_start(&app);
        let v = totals(&app, at, 0);
        assert_eq!(v["monthUsd"].as_f64(), Some(0.0));
        assert_eq!(v["byRoom"], json!([]));
        let kept: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM usage_before_reset", [], |r| r.get(0)).unwrap());
        assert_eq!(kept, 1, "the old rows are kept aside, not destroyed");
        // A second start does nothing: new runs after the reset stay.
        usage(&app, "a", Some(0.29), at);
        crate::features::usage::fresh_start(&app);
        assert_eq!(totals(&app, at, 0)["monthUsd"].as_f64(), Some(0.29));
    }

    #[test]
    fn totals_by_room_leave_out_rooms_that_spent_nothing() {
        let app = test_app();
        app.db.with(|c| {
            c.execute("INSERT INTO rooms (id, name, lead_bot, spent_usd) VALUES ('r1', 'Workshop launch', 'a', 1.5), ('r2', 'Idle', 'a', 0), ('r3', 'Big', 'a', 4)", []).unwrap();
        });
        let v = get(&app, q());
        assert_eq!(v["totals"]["byRoom"], json!([{ "roomId": "r3", "name": "Big", "usd": 4.0 }, { "roomId": "r1", "name": "Workshop launch", "usd": 1.5 }]));
        assert_eq!((v["totals"]["todayUsd"].as_f64(), v["totals"]["byBot"].clone()), (Some(0.0), json!([])));
    }

    #[test]
    fn steps_are_the_lines_between_start_and_finish() {
        let app = test_app();
        put(&app, "a", "file", "Before", "", T0 - 1000, None, None);
        put(&app, "a", "task_started", "Started: Work", "5", T0, None, None);
        put(&app, "b", "file", "Another Bot's line", "", T0 + 100, None, None);
        put(&app, "a", "approval_asked", "Asked", "", T0 + 200, None, None);
        put(&app, "a", "file", "Saved x.md", "", T0 + 300, None, None);
        put(&app, "a", "task_done", "Finished · $0.10", "5", T0 + 400, None, None);
        put(&app, "a", "file", "After", "", T0 + 500, None, None);
        // The Bot is found from the ref, or given.
        for bot in [None, Some("a")] {
            let v = steps_json(&app, "5", bot).unwrap();
            let texts: Vec<&str> = v["items"].as_array().unwrap().iter().map(|i| i["text"].as_str().unwrap()).collect();
            assert_eq!(texts, ["Asked", "Saved x.md"]);
            assert_eq!(v["botId"], "a");
        }
        // The wrong Bot has no such task, and neither has an unknown ref.
        assert!(steps_json(&app, "5", Some("b")).is_none());
        assert!(steps_json(&app, "404", None).is_none());
        // An open task shows everything since its start.
        put(&app, "c", "task_started", "Started: Open", "6", T0 + 600, None, None);
        put(&app, "c", "file", "Saved y.md", "", T0 + 700, None, None);
        assert_eq!(steps_json(&app, "6", None).unwrap()["items"].as_array().unwrap().len(), 1);
        // The count in the list is the same number.
        let list = get(&app, q());
        let five = list["items"].as_array().unwrap().iter().find(|i| i["ref"] == "5").unwrap().clone();
        assert_eq!(five["steps"], 2);
    }

    #[test]
    fn the_old_activity_routes_are_unchanged() {
        let app = test_app();
        task(&app, "a", "1", "Started: Mine", "Finished · $0.10", T0, 1);
        let v = query(&app, &ListQ::default());
        assert_eq!(v["more"], false);
        let first = &v["items"][0];
        assert_eq!(first.as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>(), ["at", "botId", "id", "kind", "ref", "rule", "text"].iter().map(|s| s.to_string()).collect());
    }

    #[test]
    fn a_days_total_covers_all_its_tasks_not_only_the_rows_loaded() {
        let app = test_app();
        let day = utc(2026, 11, 17, 8, 0);
        task(&app, "a", "99", "Started: Yesterday", "Finished · $1.00", day - 86_400_000, 5);
        for n in 0..10 {
            task(&app, "a", &n.to_string(), "Started: Work", "Finished · $0.10", day + n * 60_000, 5);
        }
        let v = get(&app, TasksQ { limit: Some(3), ..q() });
        assert_eq!(v["items"].as_array().unwrap().len(), 3);
        let days = v["days"].as_array().unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(days[0]["day"], "2026-11-17");
        assert!((days[0]["usd"].as_f64().unwrap() - 1.0).abs() < 1e-9);
        // Both days when the page reaches back; the day edge follows the user's offset (+9h pushes 8:00 UTC into the 17th still, 20:00 into the 18th).
        let all = get(&app, TasksQ { limit: Some(50), ..q() });
        assert_eq!(all["days"].as_array().unwrap().len(), 2);
        assert_eq!(all["days"][1]["day"], "2026-11-16");
        assert!((all["days"][1]["usd"].as_f64().unwrap() - 1.0).abs() < 1e-9);
        // The Bot filter applies to the totals as well.
        task(&app, "b", "100", "Started: Other", "Finished · $5.00", day, 5);
        let a_only = get(&app, TasksQ { bot: Some("a".into()), limit: Some(2), ..q() });
        assert!((a_only["days"][0]["usd"].as_f64().unwrap() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn a_room_is_found_by_id_even_after_a_rename_and_shows_its_current_name() {
        let app = test_app();
        app.db.with(|c| {
            c.execute_batch(
                "INSERT INTO rooms (id, name, lead_bot) VALUES ('r1', 'Renamed room', 'a'), ('r2', 'Renamed room', 'a');
                 INSERT INTO room_notes (room_id, from_bot, to_bot, kind, text, words, message_id, delivered, created_at) VALUES ('r1', 'a', 'b', 'ask', 'x', 1, 11, 1, 1), ('r2', 'a', 'b', 'ask', 'x', 1, 12, 1, 1);",
            )
            .unwrap();
        });
        // The start lines carry the name the room had then. Two rooms have the same name now.
        task(&app, "b", "11", "Room note in Old name", "Finished · $0.10", T0, 5);
        task(&app, "b", "12", "Room note in Renamed room", "Finished · $0.20", T0 + 10_000, 5);
        let by = |room: &str| -> Vec<(String, Option<String>, Option<String>)> {
            get(&app, TasksQ { room: Some(room.into()), ..q() })["items"].as_array().unwrap().iter().map(|i| (i["ref"].as_str().unwrap().to_string(), i["room"].as_str().map(String::from), i["roomId"].as_str().map(String::from))).collect()
        };
        // By id: exactly that room's tasks, under the room's current name.
        assert_eq!(by("r1"), [("11".to_string(), Some("Renamed room".to_string()), Some("r1".to_string()))]);
        assert_eq!(by("r2"), [("12".to_string(), Some("Renamed room".to_string()), Some("r2".to_string()))]);
        // By name (an old link) still works, and finds every room that has the name.
        let both = by("Renamed room");
        assert_eq!(both.len(), 2);
        assert!(by("nothing").is_empty());
        // The day total follows the filter.
        let v = get(&app, TasksQ { room: Some("r2".into()), ..q() });
        assert!((v["days"][0]["usd"].as_f64().unwrap() - 0.2).abs() < 1e-9);
    }

    #[test]
    fn old_quiet_runs_get_their_folding_key_and_new_ones_are_written_with_it() {
        let app = test_app();
        // Written before the column existed: no key.
        task(&app, "a", "1", "Routine: Check", "Routine ran: nothing new", T0, 1);
        let before: Option<String> = app.db.with(|c| c.query_row("SELECT grp FROM activity WHERE kind = 'task_done'", [], |r| r.get(0)).unwrap());
        assert_eq!(before, None);
        backfill_groups(&app);
        let after: Option<String> = app.db.with(|c| c.query_row("SELECT grp FROM activity WHERE kind = 'task_done'", [], |r| r.get(0)).unwrap());
        assert_eq!(after.as_deref(), Some("t:a:Routine: Check"));
        // A new run writes it itself.
        put(&app, "a", "task_started", "Routine: Check", "2", T0 + 60_000, None, None);
        F.on_run_finished(&app, "a", &RunSummary { message_id: 2, role: "routine".into(), nothing: true, started_at: T0, finished_at: T0 + 1000, ..Default::default() });
        let grp: Option<String> = app.db.with(|c| c.query_row("SELECT grp FROM activity WHERE kind = 'task_done' AND ref = '2'", [], |r| r.get(0)).unwrap());
        assert_eq!(grp.as_deref(), Some("t:a:Routine: Check"));
        // Any other finish has none.
        F.on_run_finished(&app, "a", &RunSummary { message_id: 3, role: "user".into(), ..Default::default() });
        let none: Option<String> = app.db.with(|c| c.query_row("SELECT grp FROM activity WHERE ref = '3'", [], |r| r.get(0)).unwrap());
        assert_eq!(none, None);
    }

    #[test]
    fn the_task_queries_use_indexes() {
        let app = test_app();
        let plan = |sql: &str| -> String {
            app.db.with(|c| {
                let mut s = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
                s.query_map([], |r| r.get::<_, String>(3)).unwrap().flatten().collect::<Vec<_>>().join(" | ")
            })
        };
        let starts = plan("SELECT a.id FROM activity a WHERE a.kind = 'task_started' AND a.id < 100 ORDER BY a.id DESC LIMIT 300");
        assert!(starts.contains("activity_kind") && !starts.contains("TEMP B-TREE"), "{starts}");
        let finish = plan("SELECT id FROM activity WHERE bot_id = 'a' AND ref = '1' AND kind IN ('task_done', 'task_failed') AND id > 5 ORDER BY id LIMIT 1");
        assert!(finish.contains("activity_bot_ref"), "{finish}");
        let next = plan("SELECT MIN(id) FROM activity WHERE kind = 'task_started' AND bot_id = 'a' AND id > 5");
        assert!(next.contains("activity_kind_bot"), "{next}");
        let steps = plan("SELECT COUNT(*) FROM activity WHERE bot_id = 'a' AND id > 1 AND id < 9");
        assert!(steps.contains("activity_bot_id"), "{steps}");
        let group = plan("SELECT id FROM activity WHERE kind = 'task_done' AND grp = 'x' AND at >= 1 AND at < 2 ORDER BY id DESC");
        assert!(group.contains("activity_grp"), "{group}");
    }

    /// Timing at volume. Run by hand: cargo test volume_50k -- --ignored --nocapture
    #[test]
    #[ignore]
    fn volume_50k() {
        let app = test_app();
        let day = utc(2026, 11, 1, 0, 0);
        app.db.with(|c| {
            let tx = c.unchecked_transaction().unwrap();
            let mut at = day;
            let mut r = 0;
            // 4 Bots, tasks of 4 lines (start, 2 steps, finish); every third task is a quiet routine run.
            for n in 0..12_500 {
                let bot = format!("bot{}", n % 4);
                r += 1;
                at += 40_000;
                let quiet = n % 3 == 0;
                let start = if quiet { "Routine: Inbox: check" } else { "Started: Do some work" };
                tx.execute("INSERT INTO activity (bot_id, kind, text, ref, at) VALUES (?, 'task_started', ?, ?, ?)", params![bot, start, r.to_string(), at]).unwrap();
                for k in 0..2 {
                    tx.execute("INSERT INTO activity (bot_id, kind, text, ref, at) VALUES (?, 'file', 'Saved x', '', ?)", params![bot, at + k + 1]).unwrap();
                }
                let (text, cost) = if quiet { ("Routine ran: nothing new", Some(0.004)) } else { ("Finished · $0.05", Some(0.05)) };
                tx.execute("INSERT INTO activity (bot_id, kind, text, ref, at, cost_usd, ms) VALUES (?, 'task_done', ?, ?, ?, ?, 20000)", params![bot, text, r.to_string(), at + 20_000, cost]).unwrap();
            }
            tx.commit().unwrap();
        });
        let rows: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM activity", [], |r| r.get(0)).unwrap());
        let at = utc(2026, 12, 1, 0, 0);
        let time = |label: &str, q: TasksQ| {
            let t = std::time::Instant::now();
            let v = tasks_json(&app, &q, at, &none);
            println!("{label}: {} items in {:?}", v["items"].as_array().unwrap().len(), t.elapsed());
            v
        };
        println!("rows: {rows}");
        let first = time("limit 50", TasksQ { limit: Some(50), ..q() });
        time("limit 200", TasksQ { limit: Some(200), ..q() });
        let last = first["items"].as_array().unwrap().last().unwrap()["id"].as_i64();
        time("page 2 (before the 50th)", TasksQ { limit: Some(50), before: last, ..q() });
        time("deep page (before id 1000)", TasksQ { limit: Some(50), before: Some(1000), ..q() });
        time("bot filter", TasksQ { limit: Some(50), bot: Some("bot1".into()), ..q() });
        time("failed only", TasksQ { limit: Some(50), failed: Some("1".into()), ..q() });
        let t = std::time::Instant::now();
        backfill_groups(&app);
        println!("backfill (nothing to do): {:?}", t.elapsed());
        let t = std::time::Instant::now();
        totals(&app, at, 0);
        println!("totals: {:?}", t.elapsed());
        time("limit 1", TasksQ { limit: Some(1), ..q() });
    }

    // A run the owner or the budget stopped is a calm stop: it ends its task and costs money, and it is not a failure.
    fn stop_run(app: &App, r: &str, stopped: &'static str, cost: f64) {
        put(app, "a", "task_started", "Started: Write the summary", r, now() - 5000, None, None);
        let error = if stopped == "budget" { "Stopped: the sprint reached its budget" } else { "Stopped" };
        F.on_run_finished(app, "a", &RunSummary { message_id: r.parse().unwrap(), role: "user".into(), error: Some(error.into()), stopped: Some(stopped), cost_usd: Some(cost), started_at: now() - 5000, finished_at: now(), ..Default::default() });
    }

    #[test]
    fn a_run_the_owner_stopped_logs_task_stopped_and_still_counts_its_cost() {
        let app = test_app();
        stop_run(&app, "1", "owner", 0.25);
        let line: (String, String) = app.db.with(|c| c.query_row("SELECT kind, text FROM activity WHERE ref = '1' AND kind != 'task_started'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap());
        assert_eq!(line, ("task_stopped".to_string(), "Stopped by you".to_string()));
        let v = tasks_json(&app, &q(), now(), &none);
        let i = &v["items"][0];
        assert_eq!(i["status"], "stopped");
        assert!(i["error"].is_null());
        assert_eq!(i["costUsd"].as_f64(), Some(0.25));
        // The finish line is found, so the task has an end and a length.
        assert!(i["finishedAt"].is_i64());
        // The cost is in the day's sum.
        assert!((v["days"][0]["usd"].as_f64().unwrap() - 0.25).abs() < 1e-9);
        // It is not in "Only failed": not as an item and not in the day sum.
        let f = tasks_json(&app, &TasksQ { failed: Some("1".into()), ..q() }, now(), &none);
        assert!(f["items"].as_array().unwrap().is_empty());
        assert!(f["days"].as_array().unwrap().iter().all(|d| d["usd"].as_f64().unwrap() == 0.0));
    }

    #[test]
    fn a_usage_limit_stop_is_calm_with_its_own_words() {
        let app = test_app();
        stop_run(&app, "3", "limit", 0.2);
        let text: String = app.db.with(|c| c.query_row("SELECT text FROM activity WHERE kind = 'task_stopped'", [], |r| r.get(0)).unwrap());
        assert_eq!(text, "Paused: the usage limit was reached");
        assert_eq!(tasks_json(&app, &q(), now(), &none)["items"][0]["status"], "stopped");
    }

    #[test]
    fn a_budget_stop_reads_as_stopped_with_its_own_words() {
        let app = test_app();
        stop_run(&app, "2", "budget", 0.5);
        let text: String = app.db.with(|c| c.query_row("SELECT text FROM activity WHERE kind = 'task_stopped'", [], |r| r.get(0)).unwrap());
        assert_eq!(text, "Stopped: the sprint reached its budget");
        assert_eq!(tasks_json(&app, &q(), now(), &none)["items"][0]["status"], "stopped");
    }

    #[test]
    fn a_real_error_still_logs_task_failed_and_is_listed_as_failed() {
        let app = test_app();
        put(&app, "a", "task_started", "Started: Write the summary", "3", now() - 5000, None, None);
        F.on_run_finished(&app, "a", &RunSummary { message_id: 3, role: "user".into(), error: Some("Hit the 30 minute limit".into()), cost_usd: Some(0.4), started_at: now() - 5000, finished_at: now(), ..Default::default() });
        let kind: String = app.db.with(|c| c.query_row("SELECT kind FROM activity WHERE ref = '3' AND kind != 'task_started'", [], |r| r.get(0)).unwrap());
        assert_eq!(kind, "task_failed");
        let f = tasks_json(&app, &TasksQ { failed: Some("1".into()), ..q() }, now(), &none);
        assert_eq!(f["items"][0]["status"], "failed");
        assert_eq!(f["items"][0]["error"], "Hit the 30 minute limit");
        assert!((f["days"][0]["usd"].as_f64().unwrap() - 0.4).abs() < 1e-9);
    }

    #[test]
    fn old_stop_lines_written_as_failures_are_converted_once_and_a_later_failure_with_those_words_is_not() {
        let app = test_app();
        // A database from before task_stopped: the owner's Stop, the budget stop, and one real failure. It has not been converted yet.
        task(&app, "a", "1", "Started: One", "Stopped: Stopped", T0, 5);
        task(&app, "a", "2", "Started: Two", "Stopped: Stopped: the sprint reached its budget", T0 + 10_000, 5);
        task(&app, "a", "3", "Started: Three", "Stopped: Timed out after 30 minutes", T0 + 20_000, 5);
        app.db.with(|c| c.execute("DELETE FROM settings WHERE key = 'converted_old_stops'", []).unwrap());
        // Nothing reads the words: until the conversion runs, all three are failures.
        let before = get(&app, q());
        assert!(before["items"].as_array().unwrap().iter().all(|i| i["status"] == "failed"));
        app.db.with(crate::features::migrate); // the start of the server
        let v = get(&app, q());
        let status = |r: &str| v["items"].as_array().unwrap().iter().find(|i| i["ref"] == r).unwrap()["status"].as_str().unwrap().to_string();
        assert_eq!((status("1"), status("2"), status("3")), ("stopped".to_string(), "stopped".to_string(), "failed".to_string()));
        let one = v["items"].as_array().unwrap().iter().find(|i| i["ref"] == "1").unwrap();
        assert!(one["error"].is_null());
        // Only failed lists the real failure alone.
        let f = get(&app, TasksQ { failed: Some("1".into()), ..q() });
        assert_eq!(f["items"].as_array().unwrap().len(), 1);
        assert_eq!(f["items"][0]["ref"], "3");
        let texts: Vec<(String, String)> = app.db.with(|c| c.prepare("SELECT ref, text FROM activity WHERE kind = 'task_stopped' ORDER BY ref").unwrap().query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect());
        assert_eq!(texts, vec![("1".to_string(), "Stopped by you".to_string()), ("2".to_string(), "Stopped: the sprint reached its budget".to_string())]);
        // A real failure whose error is "Stopped" is saved with the same words. The next start must not convert it: it ran once already.
        task(&app, "a", "4", "Started: Four", "Stopped: Stopped", T0 + 30_000, 5);
        app.db.with(crate::features::migrate);
        let after = get(&app, q());
        let four = after["items"].as_array().unwrap().iter().find(|i| i["ref"] == "4").unwrap();
        assert_eq!(four["status"], "failed");
        assert_eq!(four["error"], "Stopped");
        assert_eq!(get(&app, TasksQ { failed: Some("1".into()), ..q() })["items"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn while_you_were_away_does_not_count_a_stopped_routine_as_failed() {
        let app = test_app();
        app.db.with(|c| c.execute_batch("INSERT INTO bots (id, name, color, shape, harness, created_at) VALUES ('a', 'A', '#000000', 'x', 'claude', 1); INSERT INTO messages (id, bot_id, role, text, created_at) VALUES (11, 'a', 'routine', 'x', 1), (12, 'a', 'routine', 'x', 1), (13, 'a', 'routine', 'x', 1);").unwrap());
        put(&app, "a", "task_failed", "Stopped: Stopped", "11", now(), None, None);
        app.db.with(|c| c.execute("DELETE FROM settings WHERE key = 'converted_old_stops'", []).unwrap());
        app.db.with(crate::features::migrate); // an old stop is converted at the start
        put(&app, "a", "task_stopped", "Stopped by you", "12", now(), None, None);
        assert!(away_json(&app, 0)["failedRoutines"].as_array().unwrap().is_empty());
        put(&app, "a", "task_failed", "Stopped: Hit the 30 minute limit", "13", now(), None, None);
        assert_eq!(away_json(&app, 0)["failedRoutines"][0]["count"], 1);
    }
}
