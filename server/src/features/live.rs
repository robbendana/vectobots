//! Live artifacts: dashboards and pages that change while you look at them.
//!
//! A Bot publishes the page once (`botctl artifact publish`, see artifacts.rs). The numbers live
//! apart from the page, as one JSON value per artifact (`live_data`). When they change, the server
//! sends a `liveData` event; the web app passes the new value into the sandboxed page with
//! `postMessage`. The page reads it with the kit script `/kit/live.js` (`MB.live(fn)`). The page's
//! sandbox, `connect-src 'none'` and self-only images and media stay as they are, so a page can't
//! send its data anywhere. Script and paid feeds a Bot sets wait for the user's OK (`ask_ok`).
//!
//! Where new data comes from (`live_feeds.mode`):
//! - `push`: the Bot sends it while it works (`botctl artifact data <id> ...`). No extra cost.
//! - `script`: botd runs a small command every N minutes, in the Bot's working folder, with the same
//!   rights as the Bot. Its output (JSON) becomes the data. No AI cost.
//! - `bot`: botd asks the Bot to refresh it every N minutes. That costs AI money: each run's cost is
//!   added to the feed, and the feed stops by itself when it reaches its budget.
//! - `costs`: the app's own spending (the Costs page numbers), refreshed after every task. No cost.
//!
//! Every artifact can carry the job and sprint it belongs to (`job_id`, `project_id`), so a result
//! shows under its job and a refresh's cost can be counted there.

use super::artifacts::{get_art, Art};
use super::{activity, from_bot, user_only, AppState, Caller, Feature, RunSummary};
use crate::db::now;
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{routing, Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::sync::Arc;

pub struct F;

/// Biggest live value, as JSON text.
pub const MAX_DATA: usize = 256 * 1024;
/// A refresh script may run this long.
pub const SCRIPT_SECS: u64 = 60;
pub const MODES: &[&str] = &["push", "script", "bot", "costs"];
/// How often the feed loop looks for work.
const TICK_SECS: u64 = 15;

impl Feature for F {
    fn name(&self) -> &'static str {
        "live"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS live_data (
               artifact_id INTEGER PRIMARY KEY,
               data TEXT NOT NULL,
               seq INTEGER NOT NULL DEFAULT 0,
               source TEXT NOT NULL DEFAULT 'push',
               updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS live_feeds (
               artifact_id INTEGER PRIMARY KEY,
               mode TEXT NOT NULL,
               run TEXT NOT NULL DEFAULT '',
               every_min INTEGER NOT NULL DEFAULT 0,
               budget_usd REAL NOT NULL DEFAULT 0,
               spent_usd REAL NOT NULL DEFAULT 0,
               runs INTEGER NOT NULL DEFAULT 0,
               paused INTEGER NOT NULL DEFAULT 0,
               stop_reason TEXT NOT NULL DEFAULT '',
               last_run_at INTEGER,
               last_error TEXT NOT NULL DEFAULT '',
               pending_message INTEGER,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             );",
        )
        .unwrap();
        // Which job and sprint a result belongs to. Fail harmlessly when already there.
        let _ = c.execute("ALTER TABLE artifacts ADD COLUMN job_id TEXT", []);
        let _ = c.execute("ALTER TABLE artifacts ADD COLUMN project_id TEXT", []);
        // Refresh runs are tagged with their job, so Costs can group them under it.
        let _ = c.execute("ALTER TABLE usage ADD COLUMN job_id TEXT", []);
        // When the pending Bot refresh was asked, so a refresh that never finishes can't freeze a feed.
        let _ = c.execute("ALTER TABLE live_feeds ADD COLUMN pending_at INTEGER", []);
        // While a change waits for the user's OK: the settings it had before (JSON), and the OK card.
        let _ = c.execute("ALTER TABLE live_feeds ADD COLUMN held_json TEXT", []);
        let _ = c.execute("ALTER TABLE live_feeds ADD COLUMN ok_card INTEGER", []);
        // Why the feed was stopped before a reject, so Restore puts that back (never a fresh "owner").
        let _ = c.execute("ALTER TABLE live_feeds ADD COLUMN before_reject TEXT", []);
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/artifact/data", routing::post(bot_data))
            .route("/artifact/feed", routing::post(bot_feed))
            .route("/live", routing::get(list_live))
            .route("/artifacts/{id}/data", routing::get(get_data))
            .route("/artifacts/{id}/feed", routing::post(user_feed))
    }

    fn on_start(&self, app: &Arc<App>) {
        let app = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(TICK_SECS)).await;
                run_due(&app).await;
            }
        });
    }

    fn on_run_finished(&self, app: &App, _bot_id: &str, s: &RunSummary) {
        bot_run_done(app, s);
        refresh_costs(app);
    }

    fn prompt(&self, app: &App, bot: &crate::db::Bot) -> Option<String> {
        if !super::artifacts::has_for_bot(app, &bot.id) {
            return None;
        }
        Some(
            "## Live dashboards and pages\n\
             A published dashboard or page can stay live: its numbers change on the user's screen without a new version.\n\
             - In the page, load `<script src=\"/kit/live.js\"></script>` and draw from `MB.live(function (data) { ... })`. It runs at once with the latest data and again on every change. Keep the first numbers in the file too, so the page never opens empty.\n\
             - Send new data while you work: `botctl artifact data <id> --json '{...}'`, `--file data.json`, or `--set key=value` (merges into what is there).\n\
             - Or let it refresh by itself: `botctl artifact feed <id> --script \"python3 fetch.py\" --every 15m` (a script that prints JSON; no AI cost, preferred), or `--costs` (this app's own spending), or `--bot \"<what to update>\" --every 1h --budget 1.00` (you are asked to refresh it; it costs money and stops at the budget). A script or a paid refresh starts only after the user OKs it, and a higher budget asks again. Stop with `--off`.\n\
             - Use live data only for numbers that really change. A page that only presents something stays a normal artifact.\n"
                .into(),
        )
    }
}

// ---- Pure helpers (unit tested) ----

/// Checks a live value: JSON, an object or a list, at most `MAX_DATA` bytes.
pub fn check_data(text: &str) -> Result<Value, String> {
    if text.len() > MAX_DATA {
        return Err(format!("That data is {} KB. Live data is {} KB at most; send only what the page shows.", text.len() / 1024, MAX_DATA / 1024));
    }
    let v: Value = serde_json::from_str(text.trim()).map_err(|e| format!("That isn't valid JSON: {e}"))?;
    if !(v.is_object() || v.is_array()) {
        return Err("Live data must be a JSON object or list, like {\"total\": 12}.".into());
    }
    Ok(v)
}

/// Merges `new` into `old`: keys of two objects are combined (new wins); anything else is replaced.
pub fn merge(old: Option<&Value>, new: Value) -> Value {
    match (old, new) {
        (Some(Value::Object(o)), Value::Object(n)) => {
            let mut m = o.clone();
            for (k, v) in n {
                m.insert(k, v);
            }
            Value::Object(m)
        }
        (_, n) => n,
    }
}

/// `key=value` pairs to an object. Numbers, true, false and null keep their type; the rest are text.
pub fn parse_sets(pairs: &[&str]) -> Result<Value, String> {
    let mut m = serde_json::Map::new();
    for p in pairs {
        let (k, v) = p.split_once('=').ok_or_else(|| format!("\"{p}\" should look like key=value."))?;
        let k = k.trim();
        if k.is_empty() {
            return Err(format!("\"{p}\" has no key."));
        }
        let v = v.trim();
        let val = match serde_json::from_str::<Value>(v) {
            Ok(x @ (Value::Number(_) | Value::Bool(_) | Value::Null)) => x,
            _ => Value::String(v.to_string()),
        };
        m.insert(k.to_string(), val);
    }
    if m.is_empty() {
        return Err("Add at least one --set key=value.".into());
    }
    Ok(Value::Object(m))
}

/// "15m", "2h", "1d" or a plain number of minutes.
pub fn parse_every(s: &str) -> Result<i64, String> {
    let s = s.trim().to_lowercase();
    let (num, mult) = match s.chars().last() {
        Some('m') => (&s[..s.len() - 1], 1),
        Some('h') => (&s[..s.len() - 1], 60),
        Some('d') => (&s[..s.len() - 1], 1440),
        _ => (s.as_str(), 1),
    };
    let n: i64 = num.trim().parse().map_err(|_| format!("\"{s}\" isn't a time. Use 15m, 2h or 1d."))?;
    if n <= 0 {
        return Err("The time must be more than zero.".into());
    }
    Ok(n * mult)
}

/// Checks a feed's settings. Bot refreshes cost money, so they need a budget and can't be frequent.
pub fn check_feed(mode: &str, run: &str, every_min: i64, budget: f64) -> Result<(), String> {
    match mode {
        "push" | "costs" => Ok(()),
        "script" => {
            if run.trim().is_empty() {
                return Err("Add the command to run: --script \"python3 fetch.py\".".into());
            }
            if run.len() > 1000 {
                return Err("That command is too long. Put it in a script file and run the file.".into());
            }
            if !(1..=1440).contains(&every_min) {
                return Err("A script can run from every 1 minute to once a day (--every 1m to 1d).".into());
            }
            Ok(())
        }
        "bot" => {
            if run.trim().is_empty() {
                return Err("Say what to update: --bot \"refresh the job counts\".".into());
            }
            if !(15..=1440).contains(&every_min) {
                return Err("A Bot refresh costs money, so it runs from every 15 minutes to once a day (--every 15m to 1d).".into());
            }
            if !(0.05..=50.0).contains(&budget) {
                return Err("Add a budget from $0.05 to $50 with --budget 1.00. The refresh stops when it is spent.".into());
            }
            Ok(())
        }
        _ => Err(format!("Unknown feed \"{mode}\". Use --script, --bot, --costs or --off.")),
    }
}

/// True when a feed that last ran at `last` (ms) should run again at `now` (ms).
pub fn is_due(last: Option<i64>, every_min: i64, now_ms: i64) -> bool {
    every_min > 0 && last.is_none_or(|l| now_ms - l >= every_min * 60_000)
}

/// The JSON a refresh script printed: all of it, or else its last line that is JSON.
pub fn script_output(stdout: &str) -> Result<Value, String> {
    let all = stdout.trim();
    if all.is_empty() {
        return Err("The script printed nothing. It must print the data as JSON.".into());
    }
    if let Ok(v) = check_data(all) {
        return Ok(v);
    }
    match all.lines().rev().map(str::trim).find(|l| l.starts_with('{') || l.starts_with('[')) {
        Some(l) => check_data(l),
        None => Err("The script's output isn't JSON. Print the data as one JSON object.".into()),
    }
}

/// What the Bot is asked on each `bot` refresh.
pub fn refresh_text(id: i64, title: &str, ask: &str) -> String {
    format!("Live refresh of \"{title}\" (artifact {id}): {ask}. Send only the new data with `botctl artifact data {id} --json '...'`. Don't publish a new version and don't write a reply unless something is wrong.")
}

/// A Bot's new feed settings need the user's OK: a script command or a paid refresh that is new,
/// changed, or (for a paid refresh) has a higher budget. Push and costs feeds cost nothing and run
/// nothing, so they never need it. `old` is the current (mode, run, budget).
pub fn needs_ok(old: Option<(&str, &str, f64)>, mode: &str, run: &str, budget: f64) -> bool {
    if !matches!(mode, "script" | "bot") {
        return false;
    }
    match old {
        None => true,
        Some((m, r, b)) => m != mode || r != run || (mode == "bot" && budget > b + 1e-9),
    }
}

/// A Bot refresh asked this long ago that never finished is let go, so the feed goes on.
pub const STUCK_MS: i64 = 2 * 60 * 60 * 1000;

/// A pending refresh asked at `asked` (ms) has waited too long. One with no time (from before
/// the time was kept) counts as stuck.
pub fn is_stuck(asked: Option<i64>, now_ms: i64) -> bool {
    asked.is_none_or(|t| now_ms - t >= STUCK_MS)
}

/// How long an OK card for a feed waits for an answer.
const OK_WAIT: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// The budget is used up.
pub fn spent_out(spent: f64, budget: f64) -> bool {
    budget > 0.0 && spent >= budget - 1e-9
}

// ---- Store ----

pub struct Feed {
    pub artifact_id: i64,
    pub mode: String,
    pub run: String,
    pub every_min: i64,
    pub budget_usd: f64,
    pub spent_usd: f64,
    pub runs: i64,
    pub paused: bool,
    pub stop_reason: String,
    pub last_run_at: Option<i64>,
    pub last_error: String,
    pub pending_message: Option<i64>,
}

const FEED_COLS: &str = "artifact_id, mode, run, every_min, budget_usd, spent_usd, runs, paused, stop_reason, last_run_at, last_error, pending_message";

fn feed_row(r: &rusqlite::Row) -> rusqlite::Result<Feed> {
    Ok(Feed {
        artifact_id: r.get(0)?,
        mode: r.get(1)?,
        run: r.get(2)?,
        every_min: r.get(3)?,
        budget_usd: r.get(4)?,
        spent_usd: r.get(5)?,
        runs: r.get(6)?,
        paused: r.get::<_, i64>(7)? != 0,
        stop_reason: r.get(8)?,
        last_run_at: r.get(9)?,
        last_error: r.get(10)?,
        pending_message: r.get(11)?,
    })
}

pub fn get_feed(c: &Connection, id: i64) -> Option<Feed> {
    c.query_row(&format!("SELECT {FEED_COLS} FROM live_feeds WHERE artifact_id = ?"), [id], feed_row).optional().ok().flatten()
}

fn feeds(c: &Connection, where_: &str) -> Vec<Feed> {
    let mut s = c.prepare(&format!("SELECT {FEED_COLS} FROM live_feeds {where_}")).unwrap();
    s.query_map([], feed_row).unwrap().flatten().collect()
}

/// (data, seq, source, updated_at)
pub fn get_data_row(c: &Connection, id: i64) -> Option<(Value, i64, String, i64)> {
    c.query_row("SELECT data, seq, source, updated_at FROM live_data WHERE artifact_id = ?", [id], |r| {
        Ok((serde_json::from_str(&r.get::<_, String>(0)?).unwrap_or(Value::Null), r.get(1)?, r.get(2)?, r.get(3)?))
    })
    .optional()
    .ok()
    .flatten()
}

/// Stores a new live value and returns its sequence number.
pub fn store_data(c: &Connection, id: i64, data: &Value, source: &str, at: i64) -> i64 {
    c.execute(
        "INSERT INTO live_data (artifact_id, data, seq, source, updated_at) VALUES (?1, ?2, 1, ?3, ?4)
         ON CONFLICT(artifact_id) DO UPDATE SET data = ?2, seq = seq + 1, source = ?3, updated_at = ?4",
        params![id, data.to_string(), source, at],
    )
    .ok();
    c.query_row("SELECT seq FROM live_data WHERE artifact_id = ?", [id], |r| r.get(0)).unwrap_or(1)
}

/// Saves a feed. What it has spent and how often it ran are kept across saves, so a new save
/// never gives a budget back. `hold` pauses it until the user says OK (stop reason "approval");
/// otherwise a paused feed stays paused. A paid feed whose spending already reaches the (lower)
/// budget is paused for its budget.
#[allow(clippy::too_many_arguments)]
pub fn save_feed(c: &Connection, id: i64, mode: &str, run: &str, every_min: i64, budget: f64, at: i64, hold: bool) {
    c.execute(
        "INSERT INTO live_feeds (artifact_id, mode, run, every_min, budget_usd, spent_usd, runs, paused, stop_reason, last_run_at, last_error, pending_message, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 0, 0, ?7, CASE WHEN ?7 THEN 'approval' ELSE '' END, NULL, '', NULL, ?6, ?6)
         ON CONFLICT(artifact_id) DO UPDATE SET mode = ?2, run = ?3, every_min = ?4, budget_usd = ?5,
           held_json = CASE WHEN ?7 AND stop_reason <> 'approval'
             THEN json_object('mode', mode, 'run', run, 'budget', budget_usd, 'paused', paused, 'reason', stop_reason) ELSE held_json END,
           paused = CASE WHEN ?7 THEN 1 ELSE paused END, stop_reason = CASE WHEN ?7 THEN 'approval' ELSE stop_reason END,
           last_error = '', updated_at = ?6",
        params![id, mode, run, every_min, budget, at, hold],
    )
    .ok();
    if mode == "bot"
        && let Some(f) = get_feed(c, id)
        && spent_out(f.spent_usd, f.budget_usd)
    {
        c.execute("UPDATE live_feeds SET paused = 1, stop_reason = 'budget' WHERE artifact_id = ? AND stop_reason <> 'approval'", [id]).ok();
    }
}

/// The settings a feed had before the change that waits for an OK: (mode, run, budget, paused, reason).
/// None for a feed that is new.
pub fn held_of(c: &Connection, id: i64) -> Option<(String, String, f64, bool, String)> {
    let j: String = c.query_row("SELECT held_json FROM live_feeds WHERE artifact_id = ?", [id], |r| r.get(0)).optional().ok().flatten()?;
    let v: Value = serde_json::from_str(&j).ok()?;
    Some((
        v["mode"].as_str()?.to_string(),
        v["run"].as_str().unwrap_or("").to_string(),
        v["budget"].as_f64().unwrap_or(0.0),
        v["paused"].as_i64().unwrap_or(0) != 0,
        v["reason"].as_str().unwrap_or("").to_string(),
    ))
}

/// The Bot went back to settings that need no OK while a change waited for one: the feed returns
/// to the state it had (a new feed stays stopped as not approved). Returns the open OK card to close.
pub fn restore_held(c: &Connection, id: i64) -> Option<i64> {
    let (paused, reason) = held_of(c, id).map_or((true, "denied".to_string()), |h| (h.3, h.4));
    let card: Option<i64> = c.query_row("SELECT ok_card FROM live_feeds WHERE artifact_id = ?", [id], |r| r.get(0)).optional().ok().flatten().flatten();
    c.execute("UPDATE live_feeds SET paused = ?, stop_reason = ?, held_json = NULL, ok_card = NULL WHERE artifact_id = ?", params![paused, reason, id]).ok();
    if let Some(f) = get_feed(c, id)
        && f.mode == "bot"
        && spent_out(f.spent_usd, f.budget_usd)
    {
        c.execute("UPDATE live_feeds SET paused = 1, stop_reason = 'budget' WHERE artifact_id = ?", [id]).ok();
    }
    card
}

fn feed_json(f: &Feed) -> Value {
    json!({
        "mode": f.mode, "everyMin": f.every_min, "budgetUsd": f.budget_usd, "spentUsd": f.spent_usd, "runs": f.runs,
        "paused": f.paused, "stopReason": f.stop_reason, "lastRunAt": f.last_run_at, "lastError": f.last_error,
        "costPerRunUsd": if f.mode == "bot" && f.runs > 0 { f.spent_usd / f.runs as f64 } else { 0.0 },
    })
}

/// The live part of an artifact for the web app: null when it has no data and no feed.
pub fn live_json(c: &Connection, id: i64) -> Value {
    let d = get_data_row(c, id);
    let f = get_feed(c, id);
    if d.is_none() && f.is_none() {
        return Value::Null;
    }
    json!({
        "updatedAt": d.as_ref().map(|x| x.3), "seq": d.as_ref().map(|x| x.1), "source": d.as_ref().map(|x| x.2.clone()),
        "feed": f.as_ref().map(feed_json),
    })
}

// ---- Sending new data ----

/// Stores a new value and tells the web app. Small values ride along in the event.
pub fn publish(app: &App, id: i64, data: &Value, source: &str) -> i64 {
    let at = now();
    let seq = app.db.with(|c| store_data(c, id, data, source, at));
    let text = data.to_string();
    let mut e = json!({ "type": "liveData", "id": id, "seq": seq, "at": at, "source": source });
    if text.len() <= 64 * 1024 {
        e["data"] = data.clone();
    }
    app.send(e);
    seq
}

fn feed_changed(app: &App, id: i64) {
    let live = app.db.with(|c| live_json(c, id));
    app.send(json!({ "type": "liveFeed", "id": id, "live": live }));
}

/// The artifact, if it exists, isn't deleted, and (for a Bot) is that Bot's own.
fn own_art(app: &App, id: i64, bot_id: Option<&str>) -> Result<Art, ApiError> {
    let a = app.db.with(|c| get_art(c, id)).filter(|a| a.deleted_at.is_none()).ok_or_else(|| not_found("No artifact with that number"))?;
    if let Some(b) = bot_id
        && a.bot_id != b
    {
        return Err(ApiError(StatusCode::FORBIDDEN, "That artifact belongs to another Bot.".into()));
    }
    Ok(a)
}

fn id_of(v: &Value) -> Result<i64, ApiError> {
    v["id"].as_i64().or_else(|| v["id"].as_str().and_then(|s| s.trim().parse().ok())).ok_or_else(|| bad("Give the artifact number, like `botctl artifact data 12 ...`."))
}

// ---- Feed runs ----

async fn run_due(app: &Arc<App>) {
    // Scheduled refresh is Pro. On Free the feeds stay as they are and carry on when Pro is back.
    if !super::membership::is_pro(app) {
        return;
    }
    let t = now();
    let due: Vec<Feed> = app.db.with(|c| feeds(c, "WHERE paused = 0 AND mode IN ('script', 'bot')")).into_iter().filter(|f| is_due(f.last_run_at, f.every_min, t)).collect();
    for f in due {
        let Some(a) = app.db.with(|c| get_art(c, f.artifact_id)) else { continue };
        if a.deleted_at.is_some() || a.status == "rejected" {
            continue;
        }
        app.db.with(|c| c.execute("UPDATE live_feeds SET last_run_at = ? WHERE artifact_id = ?", params![t, f.artifact_id]).ok());
        match f.mode.as_str() {
            "script" => {
                let app = app.clone();
                tokio::spawn(async move { run_script(&app, &a, &f.run).await });
            }
            "bot" => ask_bot(app, &a, &f),
            _ => {}
        }
    }
}

/// Runs a refresh script like the Bot would: in the shared working folder, with the Bot's id and
/// none of the server's own secrets, for at most `SCRIPT_SECS`.
async fn run_script(app: &App, a: &Art, cmd: &str) {
    use tokio::process::Command;
    let worker = match crate::worker::configured() {
        Ok(w) => w,
        Err(e) => {
            app.db.with(|c| c.execute("UPDATE live_feeds SET last_error = ? WHERE artifact_id = ?", rusqlite::params![e, a.id]).ok());
            return;
        }
    };
    let mut command = Command::new("sh");
    crate::adapters::strip_env(&mut command);
    command
        .arg("-c")
        .arg(cmd)
        .current_dir(&app.cfg.workspace)
        .env("BOT_ID", &a.bot_id)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .process_group(0)
        .kill_on_drop(true);
    if let Some(spec) = &worker {
        crate::worker::apply_tokio(&mut command, spec, true);
    }
    let child = command.spawn();
    let result = match child {
        Err(e) => Err(format!("Couldn't start the script: {e}")),
        Ok(ch) => match tokio::time::timeout(std::time::Duration::from_secs(SCRIPT_SECS), ch.wait_with_output()).await {
            Err(_) => Err(format!("The script took over {SCRIPT_SECS} seconds and was stopped.")),
            Ok(Err(e)) => Err(format!("The script failed: {e}")),
            Ok(Ok(out)) if !out.status.success() => {
                let err = String::from_utf8_lossy(&out.stderr);
                Err(format!("The script exited with {}: {}", out.status.code().unwrap_or(-1), err.trim().chars().take(300).collect::<String>()))
            }
            Ok(Ok(out)) if out.stdout.len() > MAX_DATA => Err(format!("The script printed over {} KB.", MAX_DATA / 1024)),
            Ok(Ok(out)) => script_output(&String::from_utf8_lossy(&out.stdout)),
        },
    };
    match result {
        Ok(data) => {
            app.db.with(|c| c.execute("UPDATE live_feeds SET runs = runs + 1, last_error = '' WHERE artifact_id = ?", [a.id]).ok());
            publish(app, a.id, &data, "script");
        }
        Err(e) => {
            app.db.with(|c| c.execute("UPDATE live_feeds SET last_error = ? WHERE artifact_id = ?", params![e, a.id]).ok());
            feed_changed(app, a.id);
        }
    }
}

/// Queues a refresh message for the Bot, unless the last one hasn't finished.
fn ask_bot(app: &Arc<App>, a: &Art, f: &Feed) {
    if f.pending_message.is_some() {
        let asked: Option<i64> = app.db.with(|c| c.query_row("SELECT pending_at FROM live_feeds WHERE artifact_id = ?", [a.id], |r| r.get(0)).optional().ok().flatten().flatten());
        if !is_stuck(asked, now()) {
            return;
        }
        // The last refresh never finished: let it go, so the feed doesn't stop forever.
        app.db.with(|c| c.execute("UPDATE live_feeds SET pending_message = NULL, last_error = 'The last refresh never finished.' WHERE artifact_id = ?", [a.id]).ok());
    }
    if spent_out(f.spent_usd, f.budget_usd) {
        stop_for_budget(app, a.id);
        return;
    }
    let text = refresh_text(a.id, &a.title, &f.run);
    let msg = app.db.add_message_plain(&a.bot_id, "routine", &format!("Refreshing \u{201c}{}\u{201d}", a.title), &text, None, Some("queued"));
    app.db.with(|c| c.execute("UPDATE live_feeds SET pending_message = ?, pending_at = ? WHERE artifact_id = ?", params![msg.id, now(), a.id]).ok());
    app.push_message(&msg);
    app.enqueue(msg);
}

/// Counts a finished Bot refresh against its feed. Returns the artifact id and whether its budget
/// is now spent (then the feed is paused with stop reason "budget"). None if the run wasn't a refresh.
pub fn count_refresh(c: &Connection, message_id: i64, cost: f64, err: &str) -> Option<(i64, bool)> {
    let id: i64 = c.query_row("SELECT artifact_id FROM live_feeds WHERE pending_message = ?", [message_id], |r| r.get(0)).optional().ok().flatten()?;
    c.execute(
        "UPDATE live_feeds SET spent_usd = spent_usd + ?, runs = runs + 1, pending_message = NULL, last_error = ? WHERE artifact_id = ?",
        params![cost.max(0.0), err, id],
    )
    .ok();
    let f = get_feed(c, id)?;
    let out = spent_out(f.spent_usd, f.budget_usd);
    if out {
        c.execute("UPDATE live_feeds SET paused = 1, stop_reason = 'budget' WHERE artifact_id = ?", [id]).ok();
    }
    Some((id, out))
}

/// A Bot refresh finished: count its cost, and stop the feed when the budget is spent.
fn bot_run_done(app: &App, s: &RunSummary) {
    let err = s.error.clone().unwrap_or_default();
    let Some((id, out)) = app.db.with(|c| count_refresh(c, s.message_id, s.cost_usd.unwrap_or(0.0), &err)) else { return };
    // Tag this run's usage rows with the artifact's job (when it has one).
    let job: Option<String> = app.db.with(|c| c.query_row("SELECT job_id FROM artifacts WHERE id = ?", [id], |r| r.get(0)).optional().ok().flatten().flatten());
    if let Some(job) = job {
        let end = if s.finished_at > 0 { s.finished_at } else { now() } + 5_000;
        app.db.with(|c| {
            c.execute(
                "UPDATE usage SET job_id = ? WHERE job_id IS NULL AND bot_id = (SELECT bot_id FROM artifacts WHERE id = ?) AND at >= ? AND at <= ?",
                params![job, id, s.started_at, end],
            )
            .ok()
        });
    }
    if out {
        stop_for_budget(app, id);
    } else {
        feed_changed(app, id);
    }
}

/// The owner rejected the board: any refresh and its cost stop at once.
/// What a reject does to a feed: it stops, and the reason it had (approval, denied, budget, or the
/// owner's pause; a running feed counts as "owner") is kept for Restore.
pub const REJECT_SET: &str = "before_reject = CASE WHEN stop_reason = 'rejected' THEN before_reject
       WHEN paused = 1 AND stop_reason IN ('approval', 'denied', 'budget') THEN stop_reason ELSE 'owner' END,
     paused = 1, stop_reason = 'rejected', pending_message = NULL";
/// What Restore does: the reason from before the reject comes back. Only a feed that was running or
/// paused by the owner comes back as "owner" (which Resume accepts).
pub const RESTORE_SET: &str = "stop_reason = COALESCE(before_reject, 'owner'), before_reject = NULL";

/// What refreshing a job's boards has cost so far (usage rows a refresh tagged with the job).
pub fn job_refresh_cost(app: &App, job_id: i64) -> f64 {
    app.db.with(|c| c.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM usage WHERE job_id = ?", [job_id.to_string()], |r| r.get(0)).unwrap_or(0.0))
}

pub fn stop_rejected(app: &App, id: i64) {
    let had = app.db.with(|c| c.execute(&format!("UPDATE live_feeds SET {REJECT_SET} WHERE artifact_id = ?"), [id]).unwrap_or(0));
    if had > 0 {
        feed_changed(app, id);
    }
}

fn stop_for_budget(app: &App, id: i64) {
    app.db.with(|c| c.execute("UPDATE live_feeds SET paused = 1, stop_reason = 'budget', pending_message = NULL WHERE artifact_id = ?", [id]).ok());
    if let Some(a) = app.db.with(|c| get_art(c, id)) {
        activity::log(app, Some(&a.bot_id), "artifact", &format!("Stopped refreshing \"{}\": its budget is spent", a.title), None, Some(&id.to_string()));
    }
    feed_changed(app, id);
}

/// the app's own spending, for `costs` feeds: the Costs page summary plus the time.
pub fn costs_data(app: &App) -> Value {
    let offset = chrono::Local::now().offset().local_minus_utc() / 60;
    let mut v = super::usage::build_summary(app, now(), offset);
    let days: Vec<f64> = v["days"].as_array().map(|d| d.iter().map(|x| x["costUsd"].as_f64().unwrap_or(0.0)).collect()).unwrap_or_default();
    let today = days.last().copied().unwrap_or(0.0);
    v["headline"] = json!({ "value": format!("${today:.2}"), "label": "spent today" });
    v["trend"] = json!(days.iter().rev().take(14).rev().map(|x| (x * 100.0).round() / 100.0).collect::<Vec<_>>());
    v["at"] = json!(now());
    v
}

fn refresh_costs(app: &App) {
    let ids: Vec<i64> = app.db.with(|c| feeds(c, "WHERE paused = 0 AND mode = 'costs'")).into_iter().map(|f| f.artifact_id).collect();
    if ids.is_empty() {
        return;
    }
    let data = costs_data(app);
    for id in ids {
        if app.db.with(|c| get_art(c, id)).is_some_and(|a| a.deleted_at.is_none()) {
            publish(app, id, &data, "costs");
        }
    }
}

// ---- Handlers ----

/// Bot: `botctl artifact data`. Body `{ from, id, data | json, merge? }`.
async fn bot_data(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = from_bot(&app, &v)?;
    let id = id_of(&v)?;
    let a = own_art(&app, id, Some(&bot.id))?;
    let new = match (&v["data"], v["json"].as_str()) {
        (Value::Null, Some(t)) => check_data(t).map_err(bad)?,
        (Value::Null, None) => return Err(bad("Send the data: --json '{...}', --file data.json or --set key=value.")),
        (d, _) => check_data(&d.to_string()).map_err(bad)?,
    };
    let data = if v["merge"].as_bool().unwrap_or(false) { merge(app.db.with(|c| get_data_row(c, id)).map(|x| x.0).as_ref(), new) } else { new };
    if data.to_string().len() > MAX_DATA {
        return Err(bad(format!("Together that is over {} KB. Send only what the page shows.", MAX_DATA / 1024)));
    }
    let seq = publish(&app, id, &data, "push");
    // The first push makes the artifact live, even with no feed.
    if app.db.with(|c| get_feed(c, id)).is_none() {
        app.db.with(|c| save_feed(c, id, "push", "", 0, 0.0, now(), false));
        feed_changed(&app, id);
    }
    Ok(format!("Updated the live data of artifact {id} \"{}\" (update {seq}). It shows on the user's screen now.", a.title))
}

/// Bot: `botctl artifact feed`. Body `{ from, id, mode, run?, every?, budget? }`; mode "off" removes it.
async fn bot_feed(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = from_bot(&app, &v)?;
    let id = id_of(&v)?;
    let mode = v["mode"].as_str().unwrap_or("").trim().to_lowercase();
    // A refresh that runs by itself is Pro (turning one off always works).
    if mode == "script" || mode == "bot" {
        super::membership::require(&app, "board_refresh")?;
    }
    let a = own_art(&app, id, Some(&bot.id))?;
    if a.status == "rejected" && mode != "off" {
        return Err(bad(format!("The user rejected \"{}\", so it doesn't refresh. Ask them before you try again.", a.title)));
    }
    if mode == "off" {
        app.db.with(|c| c.execute("DELETE FROM live_feeds WHERE artifact_id = ?", [id]).ok());
        feed_changed(&app, id);
        return Ok(format!("Artifact {id} \"{}\" no longer refreshes by itself. Its last data stays.", a.title));
    }
    let run = v["run"].as_str().unwrap_or("").trim().to_string();
    let every = match v["every"].as_str() {
        Some(s) if !s.trim().is_empty() => parse_every(s).map_err(bad)?,
        _ => v["every"].as_i64().unwrap_or(if mode == "script" { 15 } else if mode == "bot" { 60 } else { 0 }),
    };
    let budget = v["budget"].as_f64().or_else(|| v["budget"].as_str().and_then(|s| s.trim().trim_start_matches('$').parse().ok())).unwrap_or(0.0);
    check_feed(&mode, &run, every, budget).map_err(bad)?;
    if mode == "script" {
        // The same safety check and rules as the Bot's own commands: what they block can't be scheduled.
        super::rules::precheck(&app, &bot, "Bash", &json!({ "command": run })).map_err(|why| bad(format!("That command can't be a refresh script: {why}")))?;
    }
    let old = app.db.with(|c| get_feed(c, id));
    let pending = old.as_ref().filter(|f| f.stop_reason == "approval");
    if let Some(p) = pending
        && (p.mode.as_str(), p.run.as_str(), p.budget_usd) == (mode.as_str(), run.as_str(), budget)
    {
        app.db.with(|c| c.execute("UPDATE live_feeds SET every_min = ?, updated_at = ? WHERE artifact_id = ?", params![every, now(), id]).ok());
        feed_changed(&app, id);
        return Ok(format!("Artifact {id} \"{}\" still waits for the user's OK on the card. Nothing runs until then.", a.title));
    }
    // While a change waits, compare with the settings the user last said yes to, not the waiting ones.
    let held = if pending.is_some() { app.db.with(|c| held_of(c, id)) } else { None };
    let base = match (pending, &held) {
        (Some(_), Some(h)) => Some((h.0.as_str(), h.1.as_str(), h.2)),
        (Some(_), None) => None,
        (None, _) => old.as_ref().map(|f| (f.mode.as_str(), f.run.as_str(), f.budget_usd)),
    };
    let hold = needs_ok(base, &mode, &run, budget);
    app.db.with(|c| save_feed(c, id, &mode, &run, every, budget, now(), hold));
    if !hold && pending.is_some() {
        // Back to settings that need no OK: undo the hold and close the card.
        if let Some(card) = app.db.with(|c| restore_held(c, id))
            && let Some(tx) = app.take_approval(card)
        {
            let _ = tx.send("Withdrawn".into());
        }
    }
    feed_changed(&app, id);
    if hold {
        let (title, detail) = if mode == "script" {
            (format!("Run a refresh script for \"{}\" every {}", a.title, every_words(every)), format!("{run}\n\nIt runs by itself, with {}'s rights, and its output becomes the page's data. No AI cost. If it runs a file, {} can still change that file later.", bot.name, bot.name))
        } else {
            let spent = old.as_ref().map_or(0.0, |f| f.spent_usd);
            (
                format!("Let {} refresh \"{}\" every {}, up to ${budget:.2} in total", bot.name, a.title, every_words(every)),
                format!("{run}\n\nEach refresh costs AI money. It stops by itself at ${budget:.2} (${spent:.2} spent so far)."),
            )
        };
        // On a No, a paid feed keeps the budget it had before.
        let prev_budget = old.as_ref().filter(|f| f.mode == "bot" && mode == "bot").map(|f| f.budget_usd);
        let app2 = app.clone();
        tokio::spawn(async move { ask_ok(&app2, &bot, id, &title, &detail, prev_budget).await });
        let what = if mode == "script" { format!("`{run}`") } else { format!("the paid refresh (up to ${budget:.2})") };
        return Ok(format!("Artifact {id} \"{}\": the user was asked to OK {what}. It starts when they approve; nothing runs until then.", a.title));
    }
    let what = match mode.as_str() {
        "script" => {
            // Run it right away, so the Bot learns at once if the script works.
            let app2 = app.clone();
            let a2 = a.clone();
            let run2 = run.clone();
            app.db.with(|c| c.execute("UPDATE live_feeds SET last_run_at = ? WHERE artifact_id = ?", params![now(), id]).ok());
            tokio::spawn(async move { run_script(&app2, &a2, &run2).await });
            format!("runs `{run}` every {every} min (no AI cost). The first run starts now; if it fails, the error shows in `botctl artifact list`.")
        }
        "bot" => format!("asks you to refresh it every {every} min, up to ${budget:.2} in total, then stops. A higher budget needs the user's OK."),
        "costs" => {
            publish(&app, id, &costs_data(&app), "costs");
            "shows this app's own spending and refreshes after every task (no cost).".into()
        }
        _ => "updates when you send data.".into(),
    };
    Ok(format!("Artifact {id} \"{}\" {what}", a.title))
}

fn every_words(min: i64) -> String {
    match min {
        1440 => "day".into(),
        m if m % 60 == 0 && m >= 60 => if m == 60 { "hour".into() } else { format!("{} hours", m / 60) },
        1 => "minute".into(),
        m => format!("{m} minutes"),
    }
}

/// Asks the user to OK a feed on an approval card in the Bot's chat. On Approve the feed starts
/// (if it is still the one asked about); on Deny or no answer it stays stopped.
async fn ask_ok(app: &Arc<App>, bot: &crate::db::Bot, id: i64, title: &str, detail: &str, prev_budget: Option<f64>) {
    let asked = app.db.with(|c| get_feed(c, id)).map(|f| (f.mode, f.run, f.budget_usd));
    let expires = now() + OK_WAIT.as_millis() as i64;
    let q = json!({ "title": title, "detail": detail, "options": ["Approve", "Deny"], "approval": true, "expiresAt": expires,
                    "rule": "Refresh scripts and paid refreshes need your OK", "kind": "live_feed", "detached": true, "liveFeed": id });
    let m = app.post_card(&bot.id, &q);
    let rx = app.add_waiter(m.id);
    app.db.with(|c| c.execute("UPDATE live_feeds SET ok_card = ? WHERE artifact_id = ? AND stop_reason = 'approval'", params![m.id, id]).ok());
    let answer = tokio::time::timeout(OK_WAIT, rx).await.ok().and_then(Result::ok);
    if answer.is_none() {
        app.take_approval(m.id);
        let mut q = q.clone();
        q["picked"] = json!(1);
        q["expired"] = json!(true);
        app.db.set_question(m.id, &q);
        if let Some(m) = app.db.message(m.id) {
            app.push_message(&m);
            super::card_answered(app, &m, "expired");
        }
    }
    if answer.as_deref() == Some("Withdrawn") {
        let mut q = q;
        q["picked"] = json!(1);
        q["withdrawn"] = json!(true);
        q["expired"] = json!(true);
        app.db.set_question(m.id, &q);
        if let Some(m) = app.db.message(m.id) {
            app.push_message(&m);
            super::card_answered(app, &m, "expired");
        }
        return;
    }
    let ok = answer.as_deref() == Some("Approve");
    let Some(f) = app.db.with(|c| get_feed(c, id)) else { return };
    // Only the settings that were asked about, and only while they still wait.
    if f.stop_reason != "approval" || asked != Some((f.mode.clone(), f.run.clone(), f.budget_usd)) {
        return;
    }
    if ok {
        app.db.with(|c| c.execute("UPDATE live_feeds SET paused = 0, stop_reason = '', last_run_at = NULL, held_json = NULL, ok_card = NULL WHERE artifact_id = ?", [id]).ok());
        activity::log(app, Some(&bot.id), "approved", &format!("You approved: {title}"), None, Some(&id.to_string()));
        if spent_out(f.spent_usd, f.budget_usd) && f.mode == "bot" {
            stop_for_budget(app, id);
            return;
        }
        if f.mode == "script"
            && let Some(a) = app.db.with(|c| get_art(c, id))
        {
            app.db.with(|c| c.execute("UPDATE live_feeds SET last_run_at = ? WHERE artifact_id = ?", params![now(), id]).ok());
            run_script(app, &a, &f.run).await;
        }
    } else {
        app.db.with(|c| c.execute("UPDATE live_feeds SET stop_reason = 'denied', budget_usd = COALESCE(?, budget_usd), held_json = NULL, ok_card = NULL WHERE artifact_id = ?", params![prev_budget, id]).ok());
        let how = if answer.is_some() { "You denied" } else { "Expired, not done" };
        activity::log(app, Some(&bot.id), "denied", &format!("{how}: {title}"), None, Some(&id.to_string()));
    }
    feed_changed(app, id);
}

/// User: the current live value of one artifact.
async fn get_data(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    own_art(&app, id, None)?;
    let d = app.db.with(|c| get_data_row(c, id));
    let live = app.db.with(|c| live_json(c, id));
    Ok(Json(match d {
        Some((data, seq, source, at)) => json!({ "id": id, "data": data, "seq": seq, "source": source, "at": at, "live": live }),
        None => json!({ "id": id, "data": null, "seq": 0, "live": live }),
    }))
}

/// User: every live artifact, newest change first, with its feed (for the Today strip and Make).
async fn list_live(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let ids: Vec<i64> = app.db.with(|c| {
        let mut s = c
            .prepare(
                "SELECT a.id FROM artifacts a WHERE a.deleted_at IS NULL AND (a.id IN (SELECT artifact_id FROM live_data) OR a.id IN (SELECT artifact_id FROM live_feeds))
                 ORDER BY COALESCE((SELECT updated_at FROM live_data d WHERE d.artifact_id = a.id), a.updated_at) DESC LIMIT 100",
            )
            .unwrap();
        s.query_map([], |r| r.get(0)).unwrap().flatten().collect()
    });
    let out: Vec<Value> = ids
        .into_iter()
        .filter_map(|id| {
            let a = app.db.with(|c| get_art(c, id))?;
            let bot = app.db.bot(&a.bot_id);
            let (job, project): (Option<String>, Option<String>) =
                app.db.with(|c| c.query_row("SELECT job_id, project_id FROM artifacts WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or((None, None)));
            Some(json!({
                "id": a.id, "title": a.title, "type": a.typ, "status": a.status, "botId": a.bot_id, "bot": bot.map(|b| b.name).unwrap_or_default(),
                "currentVersion": a.current_version, "jobId": job, "projectId": project, "live": app.db.with(|c| live_json(c, id)),
            }))
        })
        .collect();
    Ok(Json(json!(out)))
}

/// User: pause or resume a feed, or change how often it runs. Body `{ paused?, every? }`.
async fn user_feed(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    own_art(&app, id, None)?;
    let f = app.db.with(|c| get_feed(c, id)).ok_or_else(|| not_found("That artifact doesn't refresh by itself"))?;
    if let Some(every) = v["every"].as_str().map(parse_every).transpose().map_err(bad)?.or(v["every"].as_i64()) {
        check_feed(&f.mode, &f.run, every, f.budget_usd.max(0.05)).map_err(bad)?;
        app.db.with(|c| c.execute("UPDATE live_feeds SET every_min = ?, updated_at = ? WHERE artifact_id = ?", params![every, now(), id]).ok());
    }
    if v["paused"].as_bool() == Some(false) && matches!(f.mode.as_str(), "script" | "bot") {
        super::membership::require(&app, "board_refresh")?;
    }
    if let Some(p) = v["paused"].as_bool() {
        // Resume is not a way around the OK card that shows the command or the amount.
        if !p && f.stop_reason == "approval" {
            return Err(ApiError(StatusCode::CONFLICT, "Answer the card first: it shows what would run and what it costs.".into()));
        }
        if !p && f.stop_reason == "rejected" {
            return Err(ApiError(StatusCode::CONFLICT, "You rejected this board. Restore it first.".into()));
        }
        if !p && f.stop_reason == "denied" {
            return Err(ApiError(StatusCode::CONFLICT, "You didn't approve this. The Bot must ask again.".into()));
        }
        // Resuming a feed whose budget is spent needs a new budget from the Bot.
        if !p && f.mode == "bot" && spent_out(f.spent_usd, f.budget_usd) {
            return Err(ApiError(StatusCode::CONFLICT, "Its budget is spent. Ask the Bot to set a new budget.".into()));
        }
        // Pausing keeps a stop that needs an answer (approval, denied, budget), so a later Resume
        // can't skip it.
        let keep = p && f.paused && matches!(f.stop_reason.as_str(), "approval" | "denied" | "budget" | "rejected");
        if !keep {
            let reason = if p { "owner" } else { "" };
            app.db.with(|c| c.execute("UPDATE live_feeds SET paused = ?, stop_reason = ?, updated_at = ? WHERE artifact_id = ?", params![p as i64, reason, now(), id]).ok());
        }
    }
    feed_changed(&app, id);
    Ok(Json(app.db.with(|c| live_json(c, id))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_puts_back_the_reason_from_before_the_reject() {
        let c = Connection::open_in_memory().unwrap();
        F.migrate(&c);
        let ins = |id: i64, paused: i64, reason: &str| {
            c.execute("INSERT INTO live_feeds (artifact_id, mode, run, every_min, paused, stop_reason, created_at, updated_at) VALUES (?, 'script', 'x', 15, ?, ?, 0, 0)", params![id, paused, reason]).unwrap();
        };
        ins(1, 1, "approval");
        ins(2, 1, "denied");
        ins(3, 1, "budget");
        ins(4, 0, "");
        ins(5, 1, "owner");
        for id in 1..=5 {
            c.execute(&format!("UPDATE live_feeds SET {REJECT_SET} WHERE artifact_id = ?"), [id]).unwrap();
            // A second reject keeps the first reason.
            c.execute(&format!("UPDATE live_feeds SET {REJECT_SET} WHERE artifact_id = ?"), [id]).unwrap();
            c.execute(&format!("UPDATE live_feeds SET {RESTORE_SET} WHERE artifact_id = ? AND stop_reason = 'rejected'"), [id]).unwrap();
        }
        let got = |id: i64| -> (i64, String) { c.query_row("SELECT paused, stop_reason FROM live_feeds WHERE artifact_id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap() };
        assert_eq!(got(1), (1, "approval".into()));
        assert_eq!(got(2), (1, "denied".into()));
        assert_eq!(got(3), (1, "budget".into()));
        assert_eq!(got(4), (1, "owner".into()));
        assert_eq!(got(5), (1, "owner".into()));
    }

    #[test]
    fn data_must_be_small_json_objects_or_lists() {
        assert!(check_data("{\"a\":1}").is_ok());
        assert!(check_data("[1,2]").is_ok());
        assert!(check_data("12").is_err());
        assert!(check_data("\"x\"").is_err());
        assert!(check_data("{oops").is_err());
        let big = format!("{{\"a\":\"{}\"}}", "x".repeat(MAX_DATA));
        assert!(check_data(&big).unwrap_err().contains("KB"));
    }

    #[test]
    fn merging_combines_objects_and_replaces_the_rest() {
        let old = json!({"a": 1, "b": 2});
        assert_eq!(merge(Some(&old), json!({"b": 3, "c": 4})), json!({"a": 1, "b": 3, "c": 4}));
        assert_eq!(merge(Some(&old), json!([1])), json!([1]));
        assert_eq!(merge(None, json!({"x": 1})), json!({"x": 1}));
        assert_eq!(merge(Some(&json!([1])), json!({"x": 1})), json!({"x": 1}));
    }

    #[test]
    fn sets_keep_number_types() {
        let v = parse_sets(&["found=13", "rate=18.21", "ok=true", "name=Scout bot", "none=null"]).unwrap();
        assert_eq!(v, json!({"found": 13, "rate": 18.21, "ok": true, "name": "Scout bot", "none": null}));
        assert!(parse_sets(&["oops"]).is_err());
        assert!(parse_sets(&["=1"]).is_err());
        assert!(parse_sets(&[]).is_err());
    }

    #[test]
    fn every_parses_units() {
        assert_eq!(parse_every("15m"), Ok(15));
        assert_eq!(parse_every("2h"), Ok(120));
        assert_eq!(parse_every("1d"), Ok(1440));
        assert_eq!(parse_every("30"), Ok(30));
        assert!(parse_every("0m").is_err());
        assert!(parse_every("soon").is_err());
    }

    #[test]
    fn bot_refreshes_need_a_budget_and_a_slow_pace() {
        assert!(check_feed("bot", "update counts", 60, 1.0).is_ok());
        assert!(check_feed("bot", "update counts", 5, 1.0).is_err());
        assert!(check_feed("bot", "update counts", 60, 0.0).is_err());
        assert!(check_feed("bot", "update counts", 60, 500.0).is_err());
        assert!(check_feed("bot", "", 60, 1.0).is_err());
        assert!(check_feed("script", "python3 f.py", 1, 0.0).is_ok());
        assert!(check_feed("script", "", 5, 0.0).is_err());
        assert!(check_feed("script", "x", 0, 0.0).is_err());
        assert!(check_feed("script", "x", 2000, 0.0).is_err());
        assert!(check_feed("costs", "", 0, 0.0).is_ok());
        assert!(check_feed("weird", "", 0, 0.0).is_err());
    }

    #[test]
    fn due_after_the_interval() {
        assert!(is_due(None, 5, 1_000));
        assert!(!is_due(Some(0), 5, 299_999));
        assert!(is_due(Some(0), 5, 300_000));
        assert!(!is_due(None, 0, 1_000));
    }

    #[test]
    fn script_output_takes_all_or_the_last_json_line() {
        assert_eq!(script_output("{\"a\":1}\n").unwrap(), json!({"a": 1}));
        assert_eq!(script_output("fetching...\nok\n{\"rate\":18.2}\n").unwrap(), json!({"rate": 18.2}));
        assert!(script_output("").is_err());
        assert!(script_output("hello").is_err());
        assert!(script_output("42").is_err());
    }

    #[test]
    fn budget_is_spent_at_or_over_it() {
        assert!(!spent_out(0.99, 1.0));
        assert!(spent_out(1.0, 1.0));
        assert!(spent_out(1.2, 1.0));
        assert!(!spent_out(5.0, 0.0));
    }

    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        super::super::artifacts::F.migrate(&c);
        F.migrate(&c);
        c
    }

    #[test]
    fn store_counts_up_and_a_new_save_never_gives_budget_back() {
        let c = db();
        assert_eq!(store_data(&c, 7, &json!({"a": 1}), "push", 10), 1);
        assert_eq!(store_data(&c, 7, &json!({"a": 2}), "script", 20), 2);
        let (d, seq, src, at) = get_data_row(&c, 7).unwrap();
        assert_eq!((d, seq, src.as_str(), at), (json!({"a": 2}), 2, "script", 20));
        // A new paid feed waits for the user's OK.
        save_feed(&c, 7, "bot", "refresh", 60, 1.0, 5, true);
        let f = get_feed(&c, 7).unwrap();
        assert_eq!((f.paused, f.stop_reason.as_str()), (true, "approval"));
        c.execute("UPDATE live_feeds SET spent_usd = 1.0, runs = 4, paused = 1, stop_reason = 'budget' WHERE artifact_id = 7", []).unwrap();
        // Saving the same budget again (no OK needed) keeps what was spent and stays stopped.
        save_feed(&c, 7, "bot", "refresh", 30, 1.0, 6, false);
        let f = get_feed(&c, 7).unwrap();
        assert_eq!((f.spent_usd, f.runs, f.paused, f.stop_reason.as_str(), f.every_min), (1.0, 4, true, "budget", 30));
        // A higher budget is held for the user's OK; spending is still kept.
        save_feed(&c, 7, "bot", "refresh", 60, 50.0, 7, true);
        let f = get_feed(&c, 7).unwrap();
        assert_eq!((f.spent_usd, f.paused, f.budget_usd, f.stop_reason.as_str()), (1.0, true, 50.0, "approval"));
        assert!(live_json(&c, 8).is_null());
        assert_eq!(live_json(&c, 7)["feed"]["mode"], "bot");
        // Lowering a running feed's budget under what it spent stops it.
        save_feed(&c, 9, "bot", "r", 60, 1.0, 1, false);
        c.execute("UPDATE live_feeds SET spent_usd = 0.5 WHERE artifact_id = 9", []).unwrap();
        save_feed(&c, 9, "bot", "r", 60, 0.4, 2, false);
        let f = get_feed(&c, 9).unwrap();
        assert_eq!((f.paused, f.stop_reason.as_str()), (true, "budget"));
    }

    #[test]
    fn going_back_while_an_ok_waits_restores_the_feed() {
        let c = db();
        save_feed(&c, 5, "bot", "refresh", 60, 0.5, 1, false);
        c.execute("UPDATE live_feeds SET spent_usd = 0.1 WHERE artifact_id = 5", []).unwrap();
        save_feed(&c, 5, "bot", "refresh", 60, 50.0, 2, true);
        assert_eq!(held_of(&c, 5), Some(("bot".into(), "refresh".into(), 0.5, false, "".into())));
        // A second change while waiting keeps what it was before the first.
        save_feed(&c, 5, "bot", "refresh", 60, 40.0, 3, true);
        assert_eq!(held_of(&c, 5).unwrap().2, 0.5);
        c.execute("UPDATE live_feeds SET ok_card = 77 WHERE artifact_id = 5", []).unwrap();
        save_feed(&c, 5, "bot", "refresh", 60, 0.5, 4, false);
        assert_eq!(restore_held(&c, 5), Some(77));
        let f = get_feed(&c, 5).unwrap();
        assert_eq!((f.paused, f.stop_reason.as_str(), f.budget_usd, f.spent_usd), (false, "", 0.5, 0.1));
        assert_eq!(held_of(&c, 5), None);
        // A new feed that waited stays stopped as not approved.
        save_feed(&c, 6, "script", "x", 5, 0.0, 1, true);
        assert_eq!(restore_held(&c, 6), None);
        assert_eq!(get_feed(&c, 6).unwrap().stop_reason, "denied");
    }

    #[test]
    fn a_refresh_that_never_finishes_is_let_go() {
        assert!(!is_stuck(Some(1_000), 1_000 + STUCK_MS - 1));
        assert!(is_stuck(Some(1_000), 1_000 + STUCK_MS));
        assert!(is_stuck(None, 5));
    }

    #[test]
    fn scripts_and_paid_refreshes_need_an_ok() {
        assert!(needs_ok(None, "script", "python3 f.py", 0.0));
        assert!(needs_ok(None, "bot", "refresh", 1.0));
        assert!(!needs_ok(None, "push", "", 0.0));
        assert!(!needs_ok(None, "costs", "", 0.0));
        assert!(!needs_ok(Some(("script", "python3 f.py", 0.0)), "script", "python3 f.py", 0.0), "same command, only how often");
        assert!(needs_ok(Some(("script", "python3 f.py", 0.0)), "script", "python3 g.py", 0.0), "a changed command");
        assert!(needs_ok(Some(("push", "", 0.0)), "script", "x", 0.0));
        assert!(needs_ok(Some(("bot", "refresh", 0.05)), "bot", "refresh", 50.0), "a higher budget");
        assert!(!needs_ok(Some(("bot", "refresh", 1.0)), "bot", "refresh", 0.5), "a lower budget is fine");
        assert!(needs_ok(Some(("bot", "refresh", 1.0)), "bot", "refresh more", 1.0), "a changed ask");
        assert!(needs_ok(Some(("script", "x", 0.0)), "bot", "x", 1.0), "script to paid");
    }

    #[test]
    fn bot_refreshes_stop_at_the_budget() {
        let c = db();
        save_feed(&c, 3, "bot", "refresh", 60, 0.05, 1, false);
        c.execute("UPDATE live_feeds SET pending_message = 41 WHERE artifact_id = 3", []).unwrap();
        assert_eq!(count_refresh(&c, 99, 1.0, ""), None, "another message is not a refresh");
        assert_eq!(count_refresh(&c, 41, 0.03, ""), Some((3, false)));
        let f = get_feed(&c, 3).unwrap();
        assert_eq!((f.runs, f.pending_message, f.paused), (1, None, false));
        assert!((f.spent_usd - 0.03).abs() < 1e-9);
        c.execute("UPDATE live_feeds SET pending_message = 42 WHERE artifact_id = 3", []).unwrap();
        assert_eq!(count_refresh(&c, 42, 0.03, "boom"), Some((3, true)));
        let f = get_feed(&c, 3).unwrap();
        assert_eq!((f.paused, f.stop_reason.as_str(), f.last_error.as_str(), f.runs), (true, "budget", "boom", 2));
        // A negative cost never adds money back.
        save_feed(&c, 4, "bot", "r", 60, 1.0, 1, false);
        c.execute("UPDATE live_feeds SET pending_message = 50 WHERE artifact_id = 4", []).unwrap();
        count_refresh(&c, 50, -5.0, "");
        assert_eq!(get_feed(&c, 4).unwrap().spent_usd, 0.0);
    }

    #[test]
    fn refresh_text_names_the_command() {
        let t = refresh_text(12, "Job hunt", "update the counts");
        assert!(t.contains("botctl artifact data 12"));
        assert!(t.contains("Job hunt"));
    }
}

#[cfg(all(test, feature = "saas"))]
#[path = "limits/live.rs"]
mod limits_tests;
