//! Huddles: a group chat where Bots answer the owner, never each other (except one settle round).
//! Contract: the Huddle build contract (tables, API, `botctl huddle`, state machine).
//!
//! The server enforces every cap; the run message only explains it:
//! - a line is 25 words and 250 characters at most, the lead's answer 60 words;
//! - a Bot answers once per round, and only in a run of this ask and phase;
//! - one settle round, then the owner decides;
//! - an ask stuck for 10 minutes is moved to `ready` with what exists.
//!
//! Tables: `huddles`, `huddle_members`, `huddle_asks`, `huddle_asks_bots`, `huddle_answers`, `huddle_decisions`,
//! and `huddle_runs` (which run message belongs to which ask, Bot and phase).
//! Ask states: picking, answering, concluding, ready, settling, decided, sprint, closed (left open, then the owner asked on).

use super::rooms::{bot_name, clip, finish_later, only_primary, count_words, find_bot, members_from, one_line, sprint_open, text_of};
use super::{activity, from_bot, rules, spinup, user_only, AppState, Caller, Feature, RunSummary};
use crate::db::{now, Bot, Message};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

pub struct F;

#[cfg(test)]
#[path = "huddles_tests.rs"]
mod tests;

const NAME_MAX: usize = 60;
const MEMBERS_MAX: usize = 8;
const ASK_MAX: usize = 2000;
const LINE_WORDS: usize = 25;
const LINE_CHARS: usize = 250;
const ANSWER_WORDS: usize = 60;
const ANSWER_CHARS: usize = 600;
const MEMORY: usize = 8;
const SHOWN_ASKS: usize = 30;
/// An ask that has not moved for this long is closed with what exists.
const STUCK_MS: i64 = 10 * 60 * 1000;
const NO_ANSWER: &str = "The lead did not answer. Ask again.";
const NO_PICK: &str = "The lead did not pick the Bots. Ask again.";
/// The lead's answer says nothing to decide on (or there is none yet while the ask is waiting for the owner).
fn is_incomplete(state: &str, answer: &str) -> bool {
    answer == NO_ANSWER || answer == NO_PICK || (state == "ready" && answer.is_empty())
}
const ARCHIVED: &str = "This Huddle is archived. Bring it back to decide.";
const BUSY: &str = "Wait for the answer, or the lead is still working.";

/// Every App, so a hook (which only has `&App`) can get the `Arc` that `enqueue` needs.
static APPS: Mutex<Vec<(usize, Weak<App>)>> = Mutex::new(Vec::new());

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

impl Feature for F {
    fn name(&self) -> &'static str {
        "huddles"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS huddles (
               id TEXT PRIMARY KEY,
               name TEXT NOT NULL,
               lead_bot TEXT NOT NULL,
               status TEXT NOT NULL DEFAULT 'active',
               spent_usd REAL NOT NULL DEFAULT 0,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS huddle_members (
               huddle_id TEXT NOT NULL,
               bot_id TEXT NOT NULL,
               PRIMARY KEY (huddle_id, bot_id)
             );
             CREATE TABLE IF NOT EXISTS huddle_asks (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               huddle_id TEXT NOT NULL,
               text TEXT NOT NULL,
               state TEXT NOT NULL,
               round INTEGER NOT NULL DEFAULT 0,
               lead_answer TEXT NOT NULL DEFAULT '',
               cost_usd REAL NOT NULL DEFAULT 0,
               started_at INTEGER NOT NULL,
               ready_at INTEGER,
               decision_id INTEGER,
               sprint_id TEXT,
               phase_at INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS huddle_asks_by_huddle ON huddle_asks (huddle_id, id);
             CREATE TABLE IF NOT EXISTS huddle_asks_bots (
               ask_id INTEGER NOT NULL,
               bot_id TEXT NOT NULL,
               PRIMARY KEY (ask_id, bot_id)
             );
             CREATE TABLE IF NOT EXISTS huddle_answers (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               ask_id INTEGER NOT NULL,
               bot_id TEXT NOT NULL,
               round INTEGER NOT NULL DEFAULT 0,
               position TEXT NOT NULL,
               line TEXT NOT NULL DEFAULT '',
               message_id INTEGER,
               created_at INTEGER NOT NULL,
               UNIQUE (ask_id, bot_id, round)
             );
             CREATE TABLE IF NOT EXISTS huddle_decisions (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               huddle_id TEXT NOT NULL,
               ask_id INTEGER NOT NULL,
               text TEXT NOT NULL,
               created_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS huddle_decisions_by_huddle ON huddle_decisions (huddle_id, id);
             CREATE TABLE IF NOT EXISTS huddle_runs (
               message_id INTEGER PRIMARY KEY,
               ask_id INTEGER NOT NULL,
               bot_id TEXT NOT NULL,
               phase TEXT NOT NULL,
               round INTEGER NOT NULL DEFAULT 0
             );",
        )
        .expect("huddles tables");
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            // Owner
            .route("/huddles", get(list_api).post(create_api))
            .route("/huddles/{id}", get(get_api).patch(patch_api).delete(delete_api))
            .route("/huddles/{id}/ask", post(ask_api))
            .route("/huddles/{id}/asks/{aid}/go", post(go_api))
            .route("/huddles/{id}/asks/{aid}/settle", post(settle_api))
            .route("/huddles/{id}/asks/{aid}/sprint", post(sprint_api))
            // Bots (`botctl huddle ...`)
            .route("/huddles/pick", post(pick_api))
            .route("/huddles/answer", post(answer_api))
            .route("/huddles/conclude", post(conclude_api))
            .route("/huddles/spin", post(spin_api))
    }

    /// Asks that stop moving (a Bot that never ran, a restart) are closed with what exists.
    fn on_start(&self, app: &Arc<App>) {
        remember(app);
        let weak = Arc::downgrade(app);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(30)).await;
                let Some(app) = weak.upgrade() else { return };
                close_stuck(&app, now());
            }
        });
    }

    /// A run of a Huddle that no longer waits for it (closed, archived, moved on) does not start.
    fn veto_run(&self, app: &App, msg: &Message) -> bool {
        if msg.role != "huddle" {
            return false;
        }
        let Some(run) = run_of(app, msg.id) else { return false };
        let live = app.db.with(|c| get_ask(c, run.ask_id)).is_some_and(|a| run_is_live(&a, &run) && huddle_active(app, &a.huddle_id));
        if !live {
            app.db.set_status(msg.id, "done");
            // A run that does not start must not leave its ask waiting for it (an archived Huddle).
            if let Some(a) = app.db.with(|c| get_ask(c, run.ask_id)).filter(|a| run_is_live(a, &run)) {
                close_with(app, &a, if a.state == "picking" { NO_PICK } else { NO_ANSWER });
                changed(app, &a.huddle_id);
            }
        }
        !live
    }

    /// Money, and what a run that ended without its command means.
    fn on_run_finished(&self, app: &App, _bot_id: &str, s: &RunSummary) {
        let Some(run) = run_of(app, s.message_id) else { return };
        let cost = s.cost_usd.unwrap_or(0.0).max(0.0);
        app.db.with(|c| {
            if let Some(a) = get_ask(c, run.ask_id) {
                c.execute("UPDATE huddle_asks SET cost_usd = cost_usd + ? WHERE id = ?", params![cost, a.id]).ok();
                c.execute("UPDATE huddles SET spent_usd = spent_usd + ?, updated_at = ? WHERE id = ?", params![cost, now(), a.huddle_id]).ok();
            }
        });
        let Some(app) = arc_of(app) else { return };
        let Some(ask) = app.db.with(|c| get_ask(c, run.ask_id)) else { return };
        if run_is_live(&ask, &run) {
            match run.phase.as_str() {
                "pick" => close_with(&app, &ask, NO_PICK),
                "answer" => {
                    // No answer came: "No answer", then the round may be complete.
                    app.db.with(|c| {
                        c.execute(
                            "INSERT OR IGNORE INTO huddle_answers (ask_id, bot_id, round, position, line, message_id, created_at) VALUES (?, ?, ?, 'none', '', ?, ?)",
                            params![run.ask_id, run.bot_id, run.round, s.message_id, now()],
                        )
                        .ok()
                    });
                    round_check(&app, run.ask_id);
                }
                "conclude" => close_with(&app, &ask, NO_ANSWER),
                _ => {}
            }
        }
        changed(&app, &ask.huddle_id);
    }

    /// A Bot's own words in a Huddle run reach nobody.
    fn hold_replies(&self, _app: &App, msg: &Message) -> bool {
        msg.role == "huddle"
    }
}

// ---------------------------------------------------------------------------
// Rows
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Huddle {
    id: String,
    name: String,
    lead: String,
    status: String,
    spent: f64,
    updated: i64,
}

const HUDDLE_COLS: &str = "id, name, lead_bot, status, spent_usd, updated_at";

fn get_huddle(c: &Connection, id: &str) -> Option<Huddle> {
    c.query_row(&format!("SELECT {HUDDLE_COLS} FROM huddles WHERE id = ?"), [id], |r| {
        Ok(Huddle { id: r.get(0)?, name: r.get(1)?, lead: r.get(2)?, status: r.get(3)?, spent: r.get(4)?, updated: r.get(5)? })
    })
    .optional()
    .ok()
    .flatten()
}

fn huddle_active(app: &App, id: &str) -> bool {
    app.db.with(|c| get_huddle(c, id)).is_some_and(|h| h.status == "active")
}

fn member_ids(c: &Connection, id: &str) -> Vec<String> {
    let Ok(mut s) = c.prepare("SELECT bot_id FROM huddle_members WHERE huddle_id = ? ORDER BY rowid") else { return vec![] };
    s.query_map([id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
}

#[derive(Clone, Debug)]
struct Ask {
    id: i64,
    huddle_id: String,
    text: String,
    state: String,
    round: i64,
    lead_answer: String,
    cost: f64,
    started_at: i64,
    ready_at: Option<i64>,
    decision_id: Option<i64>,
    sprint_id: Option<String>,
    phase_at: i64,
}

const ASK_COLS: &str = "id, huddle_id, text, state, round, lead_answer, cost_usd, started_at, ready_at, decision_id, sprint_id, phase_at";

fn get_ask(c: &Connection, id: i64) -> Option<Ask> {
    c.query_row(&format!("SELECT {ASK_COLS} FROM huddle_asks WHERE id = ?"), [id], |r| {
        Ok(Ask {
            id: r.get(0)?,
            huddle_id: r.get(1)?,
            text: r.get(2)?,
            state: r.get(3)?,
            round: r.get(4)?,
            lead_answer: r.get(5)?,
            cost: r.get(6)?,
            started_at: r.get(7)?,
            ready_at: r.get(8)?,
            decision_id: r.get(9)?,
            sprint_id: r.get(10)?,
            phase_at: r.get(11)?,
        })
    })
    .optional()
    .ok()
    .flatten()
}

fn asks_of(c: &Connection, huddle_id: &str) -> Vec<Ask> {
    let Ok(mut s) = c.prepare("SELECT id FROM huddle_asks WHERE huddle_id = ? ORDER BY id") else { return vec![] };
    let ids: Vec<i64> = s.query_map([huddle_id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default();
    ids.into_iter().filter_map(|id| get_ask(c, id)).collect()
}

fn asked_bots(c: &Connection, ask_id: i64) -> Vec<String> {
    let Ok(mut s) = c.prepare("SELECT bot_id FROM huddle_asks_bots WHERE ask_id = ? ORDER BY rowid") else { return vec![] };
    s.query_map([ask_id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
}

#[derive(Clone, Debug)]
struct Answer {
    bot_id: String,
    round: i64,
    position: String,
    line: String,
}

/// The latest round's answer of each asked Bot, in the order they were asked.
fn latest_answers(c: &Connection, ask_id: i64) -> Vec<Answer> {
    let mut out = Vec::new();
    for bot in asked_bots(c, ask_id) {
        let a = c
            .query_row(
                "SELECT bot_id, round, position, line FROM huddle_answers WHERE ask_id = ? AND bot_id = ? ORDER BY round DESC LIMIT 1",
                params![ask_id, bot],
                |r| Ok(Answer { bot_id: r.get(0)?, round: r.get(1)?, position: r.get(2)?, line: r.get(3)? }),
            )
            .optional()
            .ok()
            .flatten();
        out.extend(a);
    }
    out
}

fn answers_of_round(c: &Connection, ask_id: i64, round: i64) -> Vec<Answer> {
    let Ok(mut s) = c.prepare("SELECT bot_id, round, position, line FROM huddle_answers WHERE ask_id = ? AND round = ? ORDER BY id") else { return vec![] };
    s.query_map(params![ask_id, round], |r| Ok(Answer { bot_id: r.get(0)?, round: r.get(1)?, position: r.get(2)?, line: r.get(3)? }))
        .map(|m| m.flatten().collect())
        .unwrap_or_default()
}

/// Who answers in this ask's current round: every asked Bot in round 0, the disagreeing ones in round 1.
fn participants(c: &Connection, ask: &Ask) -> Vec<String> {
    if ask.round == 0 {
        asked_bots(c, ask.id)
    } else {
        answers_of_round(c, ask.id, 0).into_iter().filter(|a| a.position == "disagrees").map(|a| a.bot_id).collect()
    }
}

#[derive(Clone, Debug)]
struct Run {
    ask_id: i64,
    bot_id: String,
    phase: String,
    round: i64,
}

fn run_of(app: &App, message_id: i64) -> Option<Run> {
    app.db.with(|c| {
        c.query_row("SELECT ask_id, bot_id, phase, round FROM huddle_runs WHERE message_id = ?", [message_id], |r| {
            Ok(Run { ask_id: r.get(0)?, bot_id: r.get(1)?, phase: r.get(2)?, round: r.get(3)? })
        })
        .optional()
        .ok()
        .flatten()
    })
}

/// True while the ask still waits for exactly this run.
fn run_is_live(ask: &Ask, run: &Run) -> bool {
    if ask.round != run.round {
        return false;
    }
    match run.phase.as_str() {
        "pick" => ask.state == "picking",
        "answer" => ask.state == if ask.round == 0 { "answering" } else { "settling" },
        "conclude" => ask.state == "concluding",
        _ => false,
    }
}

fn open_state(state: &str) -> bool {
    matches!(state, "picking" | "answering" | "concluding" | "settling")
}

// ---------------------------------------------------------------------------
// Plumbing
// ---------------------------------------------------------------------------

fn err(code: StatusCode, msg: impl Into<String>) -> ApiError {
    ApiError(code, msg.into())
}
fn conflict(msg: impl Into<String>) -> ApiError {
    err(StatusCode::CONFLICT, msg)
}
fn forbidden(msg: impl Into<String>) -> ApiError {
    err(StatusCode::FORBIDDEN, msg)
}

fn changed(app: &App, huddle_id: &str) {
    app.db.with(|c| c.execute("UPDATE huddles SET updated_at = ? WHERE id = ?", params![now(), huddle_id]).ok());
    app.send(json!({ "type": "huddle", "huddleId": huddle_id }));
}

/// The text cut to `n` words, with "..." when it was longer.
fn clip_words(s: &str, n: usize) -> String {
    let s = one_line(s);
    let words: Vec<&str> = s.split(' ').collect();
    if words.len() <= n { s } else { format!("{}...", words[..n].join(" ")) }
}

fn position_label(p: &str) -> &'static str {
    match p {
        "agrees" => "agrees",
        "agrees_if" => "agrees if",
        "disagrees" => "disagrees",
        _ => "no answer",
    }
}

/// The last decisions of a Huddle, oldest first, one line each (decisions are the Huddle's only memory).
fn decisions_block(c: &Connection, huddle_id: &str) -> String {
    let Ok(mut s) = c.prepare("SELECT text FROM huddle_decisions WHERE huddle_id = ? ORDER BY id DESC LIMIT ?") else { return String::new() };
    let mut v: Vec<String> = s.query_map(params![huddle_id, MEMORY as i64], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default();
    v.reverse();
    if v.is_empty() {
        return String::new();
    }
    format!("Decisions so far:\n{}\n", v.iter().map(|t| format!("- {}", clip_words(t, LINE_WORDS))).collect::<Vec<_>>().join("\n"))
}

fn botctl(app: &App) -> String {
    app.cfg.bin_dir.join("botctl").display().to_string()
}

/// Queues a quiet run (role "huddle") for a Bot and remembers which ask, phase and round it belongs to.
fn queue_run(app: &Arc<App>, bot_id: &str, text: &str, ask_id: i64, phase: &str, round: i64) -> Option<i64> {
    app.db.bot(bot_id)?;
    let m = app.db.add_message(bot_id, "huddle", text, None, false, Some("queued"));
    app.db.with(|c| c.execute("INSERT INTO huddle_runs (message_id, ask_id, bot_id, phase, round) VALUES (?, ?, ?, ?, ?)", params![m.id, ask_id, bot_id, phase, round]).ok());
    app.push_message(&m);
    app.enqueue(m.clone());
    Some(m.id)
}

fn intro(h: &Huddle, ask: &Ask, decisions: &str) -> String {
    format!(
        "(Huddle \"{}\". Text you write here is read by nobody. Act only with the botctl command named below, once.)\nThe owner asks: \"{}\"\n{}",
        h.name, ask.text, decisions
    )
}

fn pick_text(app: &App, h: &Huddle, ask: &Ask) -> String {
    let (decisions, ids) = app.db.with(|c| (decisions_block(c, &h.id), member_ids(c, &h.id)));
    let roster: Vec<String> = ids.into_iter().filter(|id| *id != h.lead).map(|id| bot_name(app, &id)).collect();
    format!(
        "{}You lead this Huddle. Choose which of these Bots to ask, only those the question needs: {}.\nRun: {} huddle pick \"{}\" --bots \"A,B\"",
        intro(h, ask, &decisions),
        roster.join(", "),
        botctl(app),
        h.id
    )
}

fn answer_text(app: &App, h: &Huddle, ask: &Ask) -> String {
    let (decisions, others) = app.db.with(|c| (decisions_block(c, &h.id), answers_of_round(c, ask.id, 0)));
    let mut s = intro(h, ask, &decisions);
    if ask.round == 1 {
        s += "Some Bots disagreed. Here is what each one said:\n";
        for a in &others {
            s += &format!("- {}: {}. {}\n", bot_name(app, &a.bot_id), position_label(&a.position), a.line);
        }
        s += "Answer once more, now that you have read the others.\n";
    }
    s + &format!(
        "Give your position and one short line ({LINE_WORDS} words at most). Never thank or confirm.\nRun: {} huddle answer \"{}\" --position agrees|agrees-if|disagrees --line \"...\"",
        botctl(app),
        h.id
    )
}

fn conclude_text(app: &App, h: &Huddle, ask: &Ask) -> String {
    let (decisions, answers) = app.db.with(|c| (decisions_block(c, &h.id), latest_answers(c, ask.id)));
    let mut s = intro(h, ask, &decisions);
    s += "The Bots answered:\n";
    for a in &answers {
        s += &format!("- {}: {}. {}\n", bot_name(app, &a.bot_id), position_label(&a.position), a.line);
    }
    s + &format!(
        "Write the one answer for the owner: two sentences, {ANSWER_WORDS} words at most. Say what to do.\nRun: {} huddle conclude \"{}\" --answer \"...\"",
        botctl(app),
        h.id
    )
}

// ---------------------------------------------------------------------------
// The state machine
// ---------------------------------------------------------------------------

/// Moves the ask from one of `from` to `to`. True only for the caller that made the move.
fn advance(app: &App, ask_id: i64, from: &[&str], to: &str) -> bool {
    app.db.with(|c| {
        let at = now();
        let ready = if to == "ready" { Some(at) } else { None };
        for f in from {
            let n = c
                .execute(
                    "UPDATE huddle_asks SET state = ?, phase_at = ?, ready_at = coalesce(?, ready_at) WHERE id = ? AND state = ?",
                    params![to, at, ready, ask_id, f],
                )
                .unwrap_or(0);
            if n > 0 {
                return true;
            }
        }
        false
    })
}

/// Ends the ask's work with `answer` as what the owner sees (a lead that did not act).
fn close_with(app: &App, ask: &Ask, answer: &str) {
    if close_quiet(app, ask, answer) {
        ping_answer(app, &ask.huddle_id, answer);
    }
}

/// Closes an ask without a ping (the Huddle is being deleted). True when this call closed it with an answer.
fn close_quiet(app: &App, ask: &Ask, answer: &str) -> bool {
    if advance(app, ask.id, &["picking", "answering", "concluding", "settling"], "ready") && !answer.is_empty() {
        app.db.with(|c| c.execute("UPDATE huddle_asks SET lead_answer = ? WHERE id = ?", params![answer, ask.id]).ok());
        return true;
    }
    false
}

/// The answer of a Huddle is ready for the owner: a ping that opens the Huddle. A Huddle that ended without an answer
/// says so in its own words (not "Answer ready"), and one the owner is deleting pings nothing.
fn ping_answer(app: &App, huddle_id: &str, answer: &str) {
    let Some(h) = app.db.with(|c| get_huddle(c, huddle_id)) else { return };
    let text = if answer == NO_ANSWER || answer == NO_PICK { answer.to_string() } else { format!("Answer ready: {answer}") };
    super::webpush::notify(app, &h.name, &text, &format!("huddle:{huddle_id}"), &format!("#view=huddle&id={huddle_id}"), true);
}

/// Asks the given Bots (round 0 asks, or round 1 settles). Queues one run each.
fn start_answers(app: &Arc<App>, h: &Huddle, ask: &Ask, bots: &[String]) {
    let mut missing = false;
    for b in bots {
        if queue_run(app, b, &answer_text(app, h, ask), ask.id, "answer", ask.round).is_none() {
            // The Bot is gone: "No answer" at once, so the ask never waits for the sweeper.
            missing = true;
            app.db.with(|c| {
                c.execute(
                    "INSERT OR IGNORE INTO huddle_answers (ask_id, bot_id, round, position, line, created_at) VALUES (?, ?, ?, 'none', '', ?)",
                    params![ask.id, b, ask.round, now()],
                )
                .ok()
            });
        }
    }
    if missing {
        round_check(app, ask.id);
    }
}

fn start_conclude(app: &Arc<App>, ask_id: i64) {
    if !advance(app, ask_id, &["answering", "settling"], "concluding") {
        return;
    }
    let Some((ask, h)) = app.db.with(|c| get_ask(c, ask_id).and_then(|a| get_huddle(c, &a.huddle_id).map(|h| (a, h)))) else { return };
    if queue_run(app, &h.lead, &conclude_text(app, &h, &ask), ask.id, "conclude", ask.round).is_none() {
        close_with(app, &ask, NO_ANSWER);
    }
}

/// Every Bot of this round has answered (or has "No answer"): the lead writes the answer.
fn round_check(app: &Arc<App>, ask_id: i64) {
    let Some(ask) = app.db.with(|c| get_ask(c, ask_id)) else { return };
    if !matches!(ask.state.as_str(), "answering" | "settling") {
        return;
    }
    let done = app.db.with(|c| {
        let have: Vec<String> = answers_of_round(c, ask.id, ask.round).into_iter().map(|a| a.bot_id).collect();
        participants(c, &ask).iter().all(|b| have.contains(b))
    });
    if done {
        start_conclude(app, ask_id);
    }
}

/// The safety net: an ask that has not moved for 10 minutes becomes `ready` with what exists.
pub(crate) fn close_stuck(app: &Arc<App>, at: i64) -> usize {
    let stuck: Vec<Ask> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id FROM huddle_asks WHERE state IN ('picking','answering','concluding','settling') AND phase_at < ?") else { return vec![] };
        let ids: Vec<i64> = s.query_map([at - STUCK_MS], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default();
        ids.into_iter().filter_map(|id| get_ask(c, id)).collect()
    });
    for ask in &stuck {
        let was = ask.state.as_str();
        if matches!(was, "answering" | "settling") {
            // The Bots that never answered are "No answer".
            app.db.with(|c| {
                for b in participants(c, ask) {
                    c.execute(
                        "INSERT OR IGNORE INTO huddle_answers (ask_id, bot_id, round, position, line, created_at) VALUES (?, ?, ?, 'none', '', ?)",
                        params![ask.id, b, ask.round, now()],
                    )
                    .ok();
                }
            });
        }
        let said = if was == "picking" { NO_PICK } else if ask.lead_answer.is_empty() || was == "concluding" { NO_ANSWER } else { "" };
        close_with(app, ask, said);
        changed(app, &ask.huddle_id);
    }
    stuck.len()
}

// ---------------------------------------------------------------------------
// Owner API
// ---------------------------------------------------------------------------

fn ask_json(app: &App, a: &Ask) -> Value {
    let (asked, answers) = app.db.with(|c| (asked_bots(c, a.id), latest_answers(c, a.id)));
    let can_settle = a.state == "ready" && a.round == 0 && answers.iter().any(|x| x.position == "disagrees");
    json!({
        "id": a.id, "text": a.text, "state": a.state, "round": a.round, "askedIds": asked,
        "answers": answers.iter().map(|x| json!({ "botId": x.bot_id, "name": bot_name(app, &x.bot_id), "position": x.position, "line": x.line, "round": x.round })).collect::<Vec<_>>(),
        "leadAnswer": a.lead_answer, "costUsd": a.cost, "startedAt": a.started_at, "readyAt": a.ready_at,
        "canSettle": can_settle, "incomplete": is_incomplete(&a.state, &a.lead_answer), "decisionId": a.decision_id, "sprintId": a.sprint_id,
    })
}

fn summary_json(app: &App, h: &Huddle) -> Value {
    let (members, asks, decisions) = app.db.with(|c| {
        let n: i64 = c.query_row("SELECT COUNT(*) FROM huddle_decisions WHERE huddle_id = ?", [&h.id], |r| r.get(0)).unwrap_or(0);
        (member_ids(c, &h.id), asks_of(c, &h.id), n)
    });
    json!({
        "id": h.id, "name": h.name, "leadId": h.lead, "leadName": bot_name(app, &h.lead), "members": members, "status": h.status,
        "decisions": decisions, "open": asks.iter().filter(|a| a.state == "ready").count(),
        "working": asks.iter().any(|a| open_state(&a.state)), "spentUsd": h.spent, "updatedAt": h.updated,
    })
}

fn detail_json(app: &App, h: &Huddle) -> Value {
    let mut v = summary_json(app, h);
    let (decisions, asks) = app.db.with(|c| {
        let ds: Vec<Value> = c
            .prepare("SELECT id, text, ask_id, created_at FROM huddle_decisions WHERE huddle_id = ? ORDER BY id")
            .and_then(|mut s| {
                s.query_map([&h.id], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "text": r.get::<_, String>(1)?, "askId": r.get::<_, i64>(2)?, "at": r.get::<_, i64>(3)? })))
                    .map(|m| m.flatten().collect())
            })
            .unwrap_or_default();
        (ds, asks_of(c, &h.id))
    });
    let skip = asks.len().saturating_sub(SHOWN_ASKS);
    v["decisions"] = json!(decisions);
    v["decisionCount"] = v["decisions"].as_array().map(|a| json!(a.len())).unwrap_or(json!(0));
    v["asks"] = json!(asks[skip..].iter().map(|a| ask_json(app, a)).collect::<Vec<_>>());
    v
}

fn load(app: &App, id: &str) -> Result<Huddle, ApiError> {
    app.db.with(|c| get_huddle(c, id)).ok_or_else(|| not_found("Huddle"))
}

fn load_ask(app: &App, h: &Huddle, aid: i64) -> Result<Ask, ApiError> {
    app.db.with(|c| get_ask(c, aid)).filter(|a| a.huddle_id == h.id).ok_or_else(|| not_found("Question"))
}

async fn list_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    // `?archived=1` lists the archived ones (the "Archived" fold).
    let want = if q.get("archived").is_some_and(|v| v == "1") { "archived" } else { "active" };
    let hs: Vec<Huddle> = app.db.with(|c| {
        let Ok(mut s) = c.prepare(&format!("SELECT {HUDDLE_COLS} FROM huddles WHERE status = '{want}' ORDER BY updated_at DESC, rowid DESC")) else { return vec![] };
        let ids: Vec<String> = s.query_map([], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default();
        ids.into_iter().filter_map(|id| get_huddle(c, &id)).collect()
    });
    Ok(Json(json!(hs.iter().map(|h| summary_json(&app, h)).collect::<Vec<_>>())))
}

async fn get_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    Ok(Json(detail_json(&app, &load(&app, &id)?)))
}

/// A list of members that holds the lead and at least one other Bot.
fn checked_members(app: &App, v: &Value, lead: &str) -> Result<Vec<String>, ApiError> {
    let mut m = members_from(app, v)?;
    if !m.iter().any(|x| x == lead) {
        m.insert(0, lead.to_string());
    }
    if m.len() < 2 {
        return Err(bad("A Huddle needs the lead and at least one other Bot."));
    }
    if m.len() > MEMBERS_MAX {
        return Err(bad("A Huddle has 8 Bots at most."));
    }
    Ok(m)
}

/// POST /api/huddles: the owner only. Opening a Huddle is Pro (402 on Free); existing Huddles stay readable.
async fn create_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    super::membership::require(&app, "huddles")?;
    remember(&app);
    let name = text_of(&v, "name");
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(bad("A Huddle needs a name of 1 to 60 characters."));
    }
    let lead = match v["lead"].as_str().filter(|s| !s.trim().is_empty()) {
        Some(k) => find_bot(&app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?.id,
        None => return Err(bad("A Huddle needs a lead.")),
    };
    let members = checked_members(&app, &v["members"], &lead)?;
    let id = insert_huddle(&app, &name, &lead, &members);
    Ok(Json(detail_json(&app, &load(&app, &id)?)))
}

/// Makes the Huddle and its members. The caller has checked the name, lead and members.
fn insert_huddle(app: &Arc<App>, name: &str, lead: &str, members: &[String]) -> String {
    let id = crate::short_id();
    let at = now();
    app.db.with(|c| {
        c.execute("INSERT INTO huddles (id, name, lead_bot, status, spent_usd, created_at, updated_at) VALUES (?, ?, ?, 'active', 0, ?, ?)", params![id, name, lead, at, at]).ok();
        for m in members {
            c.execute("INSERT OR IGNORE INTO huddle_members (huddle_id, bot_id) VALUES (?, ?)", params![id, m]).ok();
        }
    });
    changed(app, &id);
    id
}

async fn patch_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let h = load(&app, &id)?;
    let name = match v.get("name") {
        Some(_) => {
            let n = text_of(&v, "name");
            if n.is_empty() || n.chars().count() > NAME_MAX {
                return Err(bad("A Huddle needs a name of 1 to 60 characters."));
            }
            Some(n)
        }
        None => None,
    };
    let members = match v.get("members") {
        Some(m) => {
            let list = checked_members(&app, m, &h.lead)?;
            // The lead cannot be removed: it is always kept, and a list without it is refused.
            let named = members_from(&app, m)?;
            if !named.contains(&h.lead) {
                return Err(bad("The lead cannot be removed."));
            }
            Some(list)
        }
        None => None,
    };
    let status = match v["status"].as_str() {
        None => None,
        Some(s @ ("archived" | "active")) => Some(s),
        Some(_) => return Err(bad("The status is archived or active.")),
    };
    app.db.with(|c| {
        if let Some(n) = &name {
            c.execute("UPDATE huddles SET name = ? WHERE id = ?", params![n, id]).ok();
        }
        if let Some(ms) = &members {
            c.execute("DELETE FROM huddle_members WHERE huddle_id = ?", [&id]).ok();
            for m in ms {
                c.execute("INSERT OR IGNORE INTO huddle_members (huddle_id, bot_id) VALUES (?, ?)", params![id, m]).ok();
            }
        }
        if let Some(s) = status {
            c.execute("UPDATE huddles SET status = ? WHERE id = ?", params![s, id]).ok();
        }
    });
    if status == Some("archived") {
        // Nothing keeps working in an archived Huddle: every open ask is closed with what exists.
        let open: Vec<Ask> = app.db.with(|c| asks_of(c, &id)).into_iter().filter(|a| open_state(&a.state)).collect();
        for a in &open {
            close_with(&app, a, if a.state == "picking" { NO_PICK } else { NO_ANSWER });
        }
    }
    changed(&app, &id);
    Ok(Json(detail_json(&app, &load(&app, &id)?)))
}

/// The lead Bot of a Huddle (the owner of its attached files).
pub fn lead_of(app: &App, id: &str) -> Option<String> {
    app.db.with(|c| get_huddle(c, id)).map(|h| h.lead)
}

/// Delete a Huddle for good (the app asks first): its questions, answers and decisions go with it.
/// Bot memory, the Library and Costs are not touched.
async fn delete_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let h = load(&app, &id)?;
    // Nothing keeps working in a Huddle that is going away: every open ask is closed with what exists.
    let open: Vec<Ask> = app.db.with(|c| asks_of(c, &h.id)).into_iter().filter(|a| open_state(&a.state)).collect();
    for a in &open {
        close_quiet(&app, a, if a.state == "picking" { NO_PICK } else { NO_ANSWER });
    }
    app.db.with(|c| {
        c.execute("DELETE FROM huddle_answers WHERE ask_id IN (SELECT id FROM huddle_asks WHERE huddle_id = ?1)", [&id]).ok();
        c.execute("DELETE FROM huddle_asks_bots WHERE ask_id IN (SELECT id FROM huddle_asks WHERE huddle_id = ?1)", [&id]).ok();
        c.execute("DELETE FROM huddle_runs WHERE ask_id IN (SELECT id FROM huddle_asks WHERE huddle_id = ?1)", [&id]).ok();
        for t in ["huddle_decisions", "huddle_asks", "huddle_members"] {
            c.execute(&format!("DELETE FROM {t} WHERE huddle_id = ?"), [&id]).ok();
        }
        c.execute("DELETE FROM huddles WHERE id = ?", [&id]).ok();
    });
    app.send(json!({ "type": "huddle", "huddleId": id, "deleted": true }));
    Ok(Json(json!({ "ok": true })))
}

async fn ask_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    ask_in(&app, &id, &v).map(Json)
}

fn ask_in(app: &Arc<App>, id: &str, v: &Value) -> Result<Value, ApiError> {
    super::membership::require(app, "huddles")?;
    remember(app);
    let h = load(app, id)?;
    if h.status != "active" {
        return Err(conflict(ARCHIVED));
    }
    let text = text_of(v, "text");
    let attached = super::files::attached_text(app, "huddle", id, v)?;
    if text.is_empty() && attached.is_empty() {
        return Err(bad("Write your question."));
    }
    if text.chars().count() > ASK_MAX {
        return Err(bad("The question is too long. Keep it to 2000 characters or fewer."));
    }
    let text = super::files::with_attached(&text, &attached);
    let members = app.db.with(|c| member_ids(c, &h.id));
    if v["voice"].as_bool() == Some(true) {
        let has_open = members.iter().any(|mid| super::voice_v2::open_approval_card(app, mid).is_some());
        if super::voice_v2::state::is_approval_attempt(&text, has_open) {
            return Err(bad("Approvals only work on the card in chat. Please tap Approve or Deny on screen."));
        }
    }
    let others: Vec<String> = members.iter().filter(|m| **m != h.lead).cloned().collect();
    // The faces the owner tapped: members other than the lead (the lead always concludes).
    let mut chosen: Vec<String> = Vec::new();
    if let Some(list) = v.get("bots").filter(|b| !b.is_null()) {
        let keys: Vec<Value> = match list {
            Value::Array(a) => a.clone(),
            other => vec![other.clone()],
        };
        for k in keys.iter().filter_map(|k| k.as_str()) {
            let b = find_bot(app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?;
            if !members.contains(&b.id) {
                return Err(bad(format!("{} is not in this Huddle.", b.name)));
            }
            if b.id != h.lead && !chosen.contains(&b.id) {
                chosen.push(b.id);
            }
        }
    }
    // One open ask at a time. A card left at `ready` is closed by the next question. Checked and inserted in ONE
    // db step, so two simultaneous questions cannot both open.
    let skip_pick = !chosen.is_empty() || others.len() == 1;
    let bots = if chosen.is_empty() { others.clone() } else { chosen };
    let at = now();
    let state = if skip_pick { "answering" } else { "picking" };
    let opened = app.db.with(|c| {
        if get_huddle(c, &h.id).is_none_or(|x| x.status != "active") {
            return Err(conflict(ARCHIVED));
        }
        if asks_of(c, &h.id).iter().any(|a| open_state(&a.state)) {
            return Err(conflict(BUSY));
        }
        c.execute("UPDATE huddle_asks SET state = 'closed', phase_at = ? WHERE huddle_id = ? AND state = 'ready'", params![at, h.id]).ok();
        c.execute("INSERT INTO huddle_asks (huddle_id, text, state, round, lead_answer, cost_usd, started_at, phase_at) VALUES (?, ?, ?, 0, '', 0, ?, ?)", params![h.id, text, state, at, at]).ok();
        let aid = c.last_insert_rowid();
        if skip_pick {
            for b in &bots {
                c.execute("INSERT OR IGNORE INTO huddle_asks_bots (ask_id, bot_id) VALUES (?, ?)", params![aid, b]).ok();
            }
        }
        Ok(aid)
    });
    let aid = opened?;
    let ask = app.db.with(|c| get_ask(c, aid)).expect("ask");
    if skip_pick {
        start_answers(app, &h, &ask, &bots);
    } else if queue_run(app, &h.lead, &pick_text(app, &h, &ask), aid, "pick", 0).is_none() {
        close_with(app, &ask, NO_PICK);
    }
    changed(app, &h.id);
    Ok(json!({ "askId": aid }))
}

async fn go_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, aid)): Path<(String, i64)>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    go(&app, &id, aid).map(Json)
}

fn ready_ask(app: &App, id: &str, aid: i64) -> Result<(Huddle, Ask), ApiError> {
    let h = load(app, id)?;
    if h.status != "active" {
        return Err(conflict(ARCHIVED));
    }
    let a = load_ask(app, &h, aid)?;
    if a.state != "ready" {
        return Err(conflict("This question is not waiting for your decision."));
    }
    if is_incomplete(&a.state, &a.lead_answer) {
        return Err(bad("There is no answer to decide on. Ask again."));
    }
    Ok((h, a))
}

/// Stamps the lead's answer as a decision. Returns its id.
fn stamp_decision(app: &App, h: &Huddle, a: &Ask) -> i64 {
    app.db.with(|c| {
        c.execute("INSERT INTO huddle_decisions (huddle_id, ask_id, text, created_at) VALUES (?, ?, ?, ?)", params![h.id, a.id, a.lead_answer, now()]).ok();
        c.last_insert_rowid()
    })
}

fn go(app: &App, id: &str, aid: i64) -> Result<Value, ApiError> {
    let (h, a) = ready_ask(app, id, aid)?;
    if !advance(app, a.id, &["ready"], "decided") {
        return Err(conflict("This question is not waiting for your decision."));
    }
    let did = stamp_decision(app, &h, &a);
    app.db.with(|c| c.execute("UPDATE huddle_asks SET decision_id = ? WHERE id = ?", params![did, a.id]).ok());
    changed(app, &h.id);
    Ok(json!({ "decisionId": did }))
}

async fn settle_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, aid)): Path<(String, i64)>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    settle(&app, &id, aid).map(Json)
}

fn settle(app: &Arc<App>, id: &str, aid: i64) -> Result<Value, ApiError> {
    remember(app);
    let h = load(app, id)?;
    if h.status != "active" {
        return Err(conflict(ARCHIVED));
    }
    let a = load_ask(app, &h, aid)?;
    if a.state != "ready" {
        return Err(conflict("This question is not waiting for your decision."));
    }
    if a.round >= 1 {
        return Err(conflict("They have already settled it once."));
    }
    let disagree: Vec<String> = app.db.with(|c| answers_of_round(c, a.id, 0)).into_iter().filter(|x| x.position == "disagrees").map(|x| x.bot_id).collect();
    if disagree.is_empty() {
        return Err(bad("Nobody disagrees."));
    }
    let moved = app.db.with(|c| {
        c.execute("UPDATE huddle_asks SET state = 'settling', round = 1, phase_at = ? WHERE id = ? AND state = 'ready' AND round = 0", params![now(), a.id]).unwrap_or(0)
    });
    if moved == 0 {
        return Err(conflict("This question is not waiting for your decision."));
    }
    let a = app.db.with(|c| get_ask(c, a.id)).expect("ask");
    start_answers(app, &h, &a, &disagree);
    changed(app, &h.id);
    Ok(json!({ "askId": a.id }))
}

/// POST /api/huddles/{id}/asks/{aid}/sprint: the owner only. Turning an answer into a Sprint is Pro (402 on Free).
async fn sprint_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, aid)): Path<(String, i64)>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    super::membership::require(&app, "sprints")?;
    sprint(&app, &id, aid, &v).map(Json)
}

/// The Sprint path shares code with rooms and projects; the owner reads "Sprint" only.
fn sprint_words(e: ApiError) -> ApiError {
    let m = match e.1.as_str() {
        "A room needs a name." => "A Sprint needs a name.",
        "A room needs a goal." => "A Sprint needs a goal.",
        "A room needs at least one Bot." => "A Sprint needs at least one Bot.",
        "A room has 8 Bots at most." => "A Sprint has 8 Bots at most.",
        "The lead must be one of the room's Bots." => "The lead must be one of the Sprint's Bots.",
        "Room not found" | "Project not found" => "Sprint not found",
        t => {
            for (old, new) in [("There is already a room named ", "There is already a Sprint named "), ("There is already a project named ", "There is already a Sprint named ")] {
                if let Some(rest) = t.strip_prefix(old) {
                    return ApiError(e.0, format!("{new}{rest}"));
                }
            }
            if t.contains("room") || t.contains("project") || t.contains("Project") {
                return ApiError(e.0, "The Sprint could not be started. Try again.".into());
            }
            return e;
        }
    };
    ApiError(e.0, m.into())
}

fn sprint(app: &Arc<App>, id: &str, aid: i64, v: &Value) -> Result<Value, ApiError> {
    remember(app);
    let (h, a) = ready_ask(app, id, aid)?;
    let budget = match v.get("budget") {
        None | Some(Value::Null) => 0.0,
        Some(x) => x.as_f64().ok_or_else(|| bad("The budget must be a number."))?,
    };
    let mut members = vec![h.lead.clone()];
    for b in app.db.with(|c| asked_bots(c, a.id)) {
        if !members.contains(&b) && app.db.bot(&b).is_some() {
            members.push(b);
        }
    }
    // Claim the ask first: a double tap, or a race with "Go", opens at most one Sprint.
    if !advance(app, a.id, &["ready"], "sprint") {
        return Err(conflict("This question is not waiting for your decision."));
    }
    let goal = clip(&a.lead_answer, 200);
    let base = clip(&a.lead_answer, NAME_MAX);
    // A name must be new among the Sprints: "name", then "name 2"...
    let mut made: Result<String, ApiError> = Err(conflict("Could not name the Sprint."));
    for n in 1..=20 {
        let name = if n == 1 { base.clone() } else { format!("{} {n}", clip(&a.lead_answer, NAME_MAX - 3)) };
        match sprint_open(app, &name, &goal, members.clone(), h.lead.clone(), budget) {
            Ok(id) => {
                made = Ok(id);
                break;
            }
            Err(e) if e.1.starts_with("There is already a room named") => continue,
            Err(e) => {
                made = Err(e);
                break;
            }
        }
    }
    let sprint_id = match made {
        Ok(id) => id,
        Err(e) => {
            // Roll back: the owner can try again.
            app.db.with(|c| c.execute("UPDATE huddle_asks SET state = 'ready', phase_at = ? WHERE id = ? AND state = 'sprint' AND sprint_id IS NULL", params![now(), a.id]).ok());
            return Err(sprint_words(e));
        }
    };
    let did = stamp_decision(app, &h, &a);
    app.db.with(|c| c.execute("UPDATE huddle_asks SET decision_id = ?, sprint_id = ? WHERE id = ?", params![did, sprint_id, a.id]).ok());
    changed(app, &h.id);
    Ok(json!({ "sprintId": sprint_id }))
}

// ---------------------------------------------------------------------------
// Bot API (`botctl huddle ...`)
// ---------------------------------------------------------------------------

/// The one check every Bot command makes: the caller is working right now on a Huddle run, of the Huddle named,
/// and it is the phase `phase`. Returns the Huddle, the ask and the run.
fn acting(app: &App, bot_id: &str, key: &str, phase: &str) -> Result<(Huddle, Ask, Run), ApiError> {
    let denied = || forbidden("Only a Bot that is working on a Huddle question can do this.");
    let Some((mid, role)) = app.current_task(bot_id) else { return Err(denied()) };
    if role != "huddle" {
        return Err(denied());
    }
    let run = run_of(app, mid).filter(|r| r.bot_id == bot_id).ok_or_else(denied)?;
    let (ask, h) = app.db.with(|c| get_ask(c, run.ask_id).and_then(|a| get_huddle(c, &a.huddle_id).map(|h| (a, h)))).ok_or_else(denied)?;
    let key = key.trim();
    if !(h.id == key || h.name.eq_ignore_ascii_case(key)) {
        return Err(forbidden(format!("You are working on the Huddle \"{}\", not \"{key}\".", h.name)));
    }
    if run.phase != phase {
        return Err(forbidden(match phase {
            "pick" => "Only the lead, in the pick step, can pick the Bots.",
            "answer" => "This run is not asking you for an answer.",
            _ => "Only the lead, in the writing step, can conclude.",
        }));
    }
    if !run_is_live(&ask, &run) {
        return Err(conflict("This question is not waiting for that any more."));
    }
    Ok((h, ask, run))
}

fn from_id(v: &Value) -> Result<String, ApiError> {
    v["from"].as_str().map(String::from).ok_or_else(|| bad("Unknown Bot (BOT_ID)"))
}

async fn pick_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    bot_pick(&app, &v)
}

fn bot_pick(app: &Arc<App>, v: &Value) -> Result<String, ApiError> {
    remember(app);
    let from = from_id(v)?;
    let (h, ask, _) = acting(app, &from, v["huddle"].as_str().unwrap_or(""), "pick")?;
    let members = app.db.with(|c| member_ids(c, &h.id));
    let mut picked: Vec<String> = Vec::new();
    for k in v["bots"].as_str().unwrap_or("").split(',').map(str::trim).filter(|k| !k.is_empty()) {
        let b = find_bot(app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?;
        if b.id == h.lead {
            return Err(bad("Pick Bots other than yourself. You write the answer."));
        }
        if !members.contains(&b.id) {
            return Err(bad(format!("{} is not in this Huddle.", b.name)));
        }
        if !picked.contains(&b.id) {
            picked.push(b.id);
        }
    }
    if picked.is_empty() {
        return Err(bad("--bots needs at least one Bot."));
    }
    if !advance(app, ask.id, &["picking"], "answering") {
        return Err(conflict("The Bots are already picked."));
    }
    app.db.with(|c| {
        for b in &picked {
            c.execute("INSERT OR IGNORE INTO huddle_asks_bots (ask_id, bot_id) VALUES (?, ?)", params![ask.id, b]).ok();
        }
    });
    start_answers(app, &h, &ask, &picked);
    changed(app, &h.id);
    Ok(format!("Asked {} Bot{}. Done. Write nothing else.", picked.len(), if picked.len() == 1 { "" } else { "s" }))
}

async fn answer_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    bot_answer(&app, &v)
}

fn bot_answer(app: &Arc<App>, v: &Value) -> Result<String, ApiError> {
    remember(app);
    let from = from_id(v)?;
    let (h, ask, run) = acting(app, &from, v["huddle"].as_str().unwrap_or(""), "answer")?;
    let position = match v["position"].as_str().map(|p| p.trim().to_lowercase().replace('-', "_")).as_deref() {
        Some("agrees") => "agrees",
        Some("agrees_if") => "agrees_if",
        Some("disagrees") => "disagrees",
        _ => return Err(bad("--position is agrees, agrees-if or disagrees.")),
    };
    let line = text_of(v, "line");
    if line.is_empty() {
        return Err(bad("--line is required."));
    }
    let words = count_words(&line);
    if words > LINE_WORDS {
        return Err(bad(format!("Too long: {words} words. {LINE_WORDS} at most.")));
    }
    let chars = line.chars().count();
    if chars > LINE_CHARS {
        return Err(bad(format!("Too long: {chars} characters. {LINE_CHARS} at most.")));
    }
    let mid = app.current_task(&from).map(|t| t.0);
    let inserted = app.db.with(|c| {
        c.execute(
            "INSERT INTO huddle_answers (ask_id, bot_id, round, position, line, message_id, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
            params![ask.id, from, run.round, position, line, mid, now()],
        )
        .is_ok()
    });
    if !inserted {
        return Err(conflict("You already answered this round."));
    }
    round_check(app, ask.id);
    changed(app, &h.id);
    Ok("Answered. Done. Write nothing else.".into())
}

async fn conclude_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    bot_conclude(&app, &v)
}

fn bot_conclude(app: &Arc<App>, v: &Value) -> Result<String, ApiError> {
    remember(app);
    let from = from_id(v)?;
    let (h, ask, _) = acting(app, &from, v["huddle"].as_str().unwrap_or(""), "conclude")?;
    if h.lead != from {
        return Err(forbidden("Only the lead can conclude."));
    }
    let answer = text_of(v, "answer");
    if answer.is_empty() {
        return Err(bad("--answer is required."));
    }
    let words = count_words(&answer);
    if words > ANSWER_WORDS {
        return Err(bad(format!("Too long: {words} words. {ANSWER_WORDS} at most.")));
    }
    let chars = answer.chars().count();
    if chars > ANSWER_CHARS {
        return Err(bad(format!("Too long: {chars} characters. {ANSWER_CHARS} at most.")));
    }
    if !advance(app, ask.id, &["concluding"], "ready") {
        return Err(conflict("The answer is already written."));
    }
    app.db.with(|c| c.execute("UPDATE huddle_asks SET lead_answer = ? WHERE id = ?", params![answer, ask.id]).ok());
    ping_answer(app, &h.id, &answer);
    changed(app, &h.id);
    Ok("Answer sent to the owner. Done. Write nothing else.".into())
}

// ---------------------------------------------------------------------------
// The head Bot starts a Huddle, or asks one, on the owner's say-so (`botctl huddle new|ask`)
// ---------------------------------------------------------------------------

/// Cards for a Huddle the head Bot starts or asks without the owner's own message behind it.
pub(crate) const SPIN_RULE: &str = "Built-in: starting a huddle needs your OK";

/// A Huddle by id or by name (case does not matter).
fn find_huddle(app: &App, key: &str) -> Result<Huddle, ApiError> {
    let key = key.trim();
    app.db
        .with(|c| {
            let id: Option<String> = c
                .query_row("SELECT id FROM huddles WHERE id = ?1 OR lower(name) = lower(?1) ORDER BY (status = 'active') DESC, created_at DESC LIMIT 1", [key], |r| r.get(0))
                .optional()
                .ok()
                .flatten();
            id.and_then(|id| get_huddle(c, &id))
        })
        .ok_or_else(|| not_found("Huddle"))
}

/// What the head Bot wants: a new Huddle (`name`, `members`) and/or a question (`ask`, in the new Huddle or in `huddle`).
struct Spin {
    name: String,
    members: Vec<String>,
    existing: Option<Huddle>,
    ask: String,
}

fn spin_text(app: &App, s: &Spin) -> String {
    let names: Vec<String> = s.members.iter().map(|m| bot_name(app, m)).collect();
    match &s.existing {
        Some(h) => format!("Ask the Huddle {}: {}", h.name, s.ask),
        None if s.ask.is_empty() => format!("Start a Huddle: {} ({})", s.name, names.join(", ")),
        None => format!("Start a Huddle: {} ({}) and ask: {}", s.name, names.join(", "), s.ask),
    }
}

/// "Ask as a Huddle" from a group chat: a new Huddle with the chat's Bots and lead, asked the owner's last message.
/// Returns the Huddle's id and the ask's id.
pub(super) fn open_from_group(app: &Arc<App>, name: &str, lead: &str, members: &[String], question: &str) -> Result<(String, i64), ApiError> {
    super::membership::require(app, "huddles")?;
    remember(app);
    let name = clip(&one_line(name), NAME_MAX);
    if name.is_empty() {
        return Err(bad("A Huddle needs a name of 1 to 60 characters."));
    }
    if members.len() < 2 || members.len() > MEMBERS_MAX || !members.iter().any(|m| m == lead) {
        return Err(bad("A Huddle needs the lead and at least one other Bot."));
    }
    let question = clip(&one_line(question), ASK_MAX);
    if question.is_empty() {
        return Err(bad("Write your question."));
    }
    let id = insert_huddle(app, &name, lead, members);
    let made = ask_in(app, &id, &json!({ "text": question }))?;
    Ok((id, made["askId"].as_i64().unwrap_or(0)))
}

/// Makes the Huddle (when new) and asks the question (when there is one). Returns what the Bot is told.
fn spin_open(app: &Arc<App>, from: &Bot, s: &Spin) -> Result<(String, String, usize), ApiError> {
    let (id, name, bots) = match &s.existing {
        Some(h) => (h.id.clone(), h.name.clone(), app.db.with(|c| member_ids(c, &h.id)).len()),
        None => (insert_huddle(app, &s.name, &from.id, &s.members), s.name.clone(), s.members.len()),
    };
    if !s.ask.is_empty() {
        ask_in(app, &id, &json!({ "text": s.ask }))?;
    }
    Ok((id, name, bots))
}

/// POST /api/huddles/spin: the main Bot (Bot token) opens or asks a Huddle for the owner. Pro only (402 on Free).
pub(super) async fn spin_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    super::membership::require(&app, "huddles")?;
    remember(&app);
    let from = from_bot(&app, &v)?;
    only_primary(&app, &from)?;
    let ask = text_of(&v, "ask");
    if ask.chars().count() > ASK_MAX {
        return Err(bad("The question is too long. Keep it to 2000 characters or fewer."));
    }
    let spin = match v["huddle"].as_str().filter(|k| !k.trim().is_empty()) {
        Some(key) => {
            if ask.is_empty() {
                return Err(bad("Write the question with --text."));
            }
            let h = find_huddle(&app, key)?;
            if h.status != "active" {
                return Err(conflict(ARCHIVED));
            }
            Spin { name: h.name.clone(), members: vec![], existing: Some(h), ask }
        }
        None => {
            let name = text_of(&v, "name");
            if name.is_empty() || name.chars().count() > NAME_MAX {
                return Err(bad("A Huddle needs a name of 1 to 60 characters."));
            }
            let members = checked_members(&app, &v["members"], &from.id)?;
            Spin { name, members, existing: None, ask }
        }
    };
    // Card-free only when the server sees the owner's own message asking for it. The flag is just a request.
    let kind = if spin.existing.is_some() { "ask" } else { "huddle" };
    let usd = if spin.existing.is_some() { 0.0 } else { spinup::HUDDLE_DAY_USD };
    let mut why = String::new();
    if v["ownerSaid"] == json!(true) {
        match spinup::owner_run(&app, &from, "huddle") {
            None => why = "this was not started by your own message asking for it".to_string(),
            Some(mid) => match spinup::reserve(&app, mid, kind, usd) {
                Ok(rid) => {
                    return match spin_open(&app, &from, &spin) {
                        Ok((id, name, bots)) => {
                            spinup::attach(&app, rid, &id);
                            let line = if spin.existing.is_some() { format!("Asked the Huddle '{name}', {bots} Bots") } else { format!("Huddle '{name}' started, {bots} Bots") };
                            spinup::report(&app, &from, &line);
                            Ok(format!("Done, with no card because you asked for it. {line}. The owner has a one-line report."))
                        }
                        Err(e) => {
                            spinup::release(&app, rid);
                            Err(e)
                        }
                    };
                }
                Err(e) => why = e,
            },
        }
    }
    let app2 = app.clone();
    Ok(finish_later(app.clone(), from.id.clone(), async move {
        let what = spin_text(&app2, &spin);
        let mut detail = String::from("The Huddle's Bots answer once each; the lead gives you one answer.");
        if !why.is_empty() {
            detail += &format!("\nYour OK is needed because {why}.");
        }
        activity::log(&app2, Some(&from.id), "approval_asked", &format!("Asked: {what}"), Some(SPIN_RULE), None);
        match app2.approve(&from, &what, &detail, json!({ "rule": SPIN_RULE }), rules::APPROVAL_WAIT).await {
            Some(label) if label.starts_with("Approve") => match spin_open(&app2, &from, &spin) {
                Ok((_, name, _)) => format!("The owner approved. The Huddle {name} is going."),
                Err(e) => format!("Nothing was started: {} Fix it and try again.", e.1),
            },
            Some(_) => {
                activity::log(&app2, Some(&from.id), "denied", &format!("You denied: {what}"), Some(SPIN_RULE), None);
                "The owner said no, so nothing was started. Don't ask again unless they ask.".into()
            }
            None => "The owner didn't answer in time, so nothing was started. Tell them in one line; they can ask again.".into(),
        }
    })
    .await)
}

#[cfg(all(test, feature = "saas"))]
#[path = "limits/huddles.rs"]
mod limits_tests;
