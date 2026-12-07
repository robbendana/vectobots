//! Bots that act on their own (master spec 2.6): a dial per Bot, a built-in prompt, and the one door a Bot uses to speak first.
//!
//! The dial has four settings. `quiet` and `suggest` only ever answer what the owner wrote, so they are free. `check_in` and
//! `act_first` start things themselves, so they are Pro (see `plugins::is_pro`). The server enforces the dial, not the prompt:
//! `botctl nudge` is refused below `check_in`, in quiet hours, past the daily limit and too soon after the last one.
//! A nudge is a card in Today with three answers (Useful, Not now, Less like this). The answers feed a suggestion for the dial,
//! which is shown to the owner and never applied by itself. At `check_in` and up the server also starts one short check-in run a day.
//! Nothing here spends money past that one run, sends, posts or deletes: those keep their own approval cards.

use super::{from_bot, user_only, AppState, Caller, Feature};
use crate::db::{now, Bot, BotPatch, Message};
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use chrono::{Timelike, Utc};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

pub struct F;

/// The running app, for the one hook that must queue a message (`on_card_answered` only gets `&App`).
static NUDGE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static ARC: std::sync::OnceLock<Arc<App>> = std::sync::OnceLock::new();

/// id, label, one plain line, needs Pro. In dial order.
pub const LEVELS: &[(&str, &str, &str, bool)] = &[
    ("quiet", "Only when I ask", "Answers what you write. Never starts anything.", false),
    ("suggest", "Suggest", "Adds one idea after finishing, only inside a reply you asked for.", false),
    ("check_in", "Check in", "Messages you once or twice a day when something is worth knowing. Never in quiet hours. Uses one short run a day.", true),
    ("act_first", "Act first", "Also starts safe work that can be undone, then tells you. Spending, sending and deleting still wait for your tap.", true),
];
pub const DEFAULT_LEVEL: &str = "suggest";
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// Nudges a Bot may send per day, by level.
const CHECK_IN_DAILY: i64 = 2;
const ACT_FIRST_DAILY: i64 = 4;
/// At least this long between two nudges from one Bot.
const GAP_MS: i64 = 30 * 60 * 1000;
const TEXT_MAX: usize = 280;
const WHY_MAX: usize = 400;
pub const ANSWERS: &[&str] = &["Useful", "Not now", "Less like this"];
const DID_ANSWERS: &[&str] = &["Keep it", "Undo it"];
/// Answered nudges needed before the dial gets a suggestion.
const SUGGEST_MIN: i64 = 5;
pub const PROMPT_MD: &str = include_str!("../../../deploy/computer/PROACTIVE.md");

impl Feature for F {
    fn name(&self) -> &'static str {
        "proactive"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS proactivity (bot_id TEXT PRIMARY KEY, level TEXT NOT NULL, updated_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS nudges (
               message_id INTEGER PRIMARY KEY,
               bot_id TEXT NOT NULL,
               kind TEXT NOT NULL,
               text TEXT NOT NULL,
               at INTEGER NOT NULL,
               answer TEXT
             );
             CREATE INDEX IF NOT EXISTS nudges_bot ON nudges(bot_id, at);
             CREATE TABLE IF NOT EXISTS checkin_runs (message_id INTEGER PRIMARY KEY, bot_id TEXT NOT NULL, day TEXT NOT NULL);",
        )
        .expect("proactive tables");
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/proactivity", get(list_api))
            .route("/bots/{id}/proactivity", put(set_api))
            .route("/proactivity/nudge", post(nudge_api))
            .route("/proactivity/me", post(me_api))
    }

    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        Some(prompt_for(app, bot))
    }

    fn on_start(&self, app: &Arc<App>) {
        let _ = ARC.set(app.clone());
        let app = app.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(10 * 60));
            loop {
                tick.tick().await;
                check_in_tick(&app);
            }
        });
    }

    fn on_card_answered(&self, app: &App, m: &Message, answer: &str) {
        let Some(kind) = app.db.with(|c| c.query_row("SELECT kind FROM nudges WHERE message_id = ?", [m.id], |r| r.get::<_, String>(0)).ok()) else { return };
        app.db.with(|c| c.execute("UPDATE nudges SET answer = ? WHERE message_id = ?", params![answer, m.id]).ok());
        if kind == "did" && answer == "Undo it" {
            // The Bot is told once, like any answer to a card it waits on.
            let text = format!("The owner tapped Undo it on what you did on your own: {}. Undo it now, then say in one line that it is undone.", m.question.as_ref().and_then(|q| q["title"].as_str()).unwrap_or(""));
            let msg = app.db.add_message(&m.bot_id, "card", &text, None, false, Some("queued"));
            app.push_message(&msg);
            if let Some(a) = ARC.get() {
                a.enqueue(msg);
            }
        }
    }

    /// A check-in run speaks only through `botctl nudge`: its chat reply is held quietly.
    fn hold_replies(&self, app: &App, msg: &Message) -> bool {
        msg.role == "routine" && is_check_in(app, msg.id)
    }
}

/// True when this message is a daily check-in run.
pub fn is_check_in(app: &App, message_id: i64) -> bool {
    app.db.with(|c| c.query_row("SELECT 1 FROM checkin_runs WHERE message_id = ?", [message_id], |_| Ok(true)).unwrap_or(false))
}

pub fn level_ok(level: &str) -> bool {
    LEVELS.iter().any(|l| l.0 == level)
}

fn rank(level: &str) -> usize {
    LEVELS.iter().position(|l| l.0 == level).unwrap_or(1)
}

fn is_pro(app: &App) -> bool {
    crate::plugins::is_pro(&app.cfg.data_dir)
}

/// What the owner chose, or the default.
pub fn stored(app: &App, bot_id: &str) -> String {
    app.db.with(|c| c.query_row("SELECT level FROM proactivity WHERE bot_id = ?", [bot_id], |r| r.get::<_, String>(0)).ok()).filter(|l| level_ok(l)).unwrap_or_else(|| DEFAULT_LEVEL.into())
}

/// What the Bot may do now: a Pro level on a Free plan falls back to `suggest`.
pub fn effective(app: &App, bot_id: &str) -> String {
    let l = stored(app, bot_id);
    if LEVELS.iter().any(|x| x.0 == l && x.3) && !is_pro(app) { DEFAULT_LEVEL.into() } else { l }
}

/// Whether this level may be chosen now (the plan allows it).
pub fn can_set(app: &App, level: &str) -> Result<(), String> {
    let Some(l) = LEVELS.iter().find(|l| l.0 == level) else { return Err("Pick one of: Only when I ask, Suggest, Check in, Act first.".into()) };
    if l.3 && !is_pro(app) {
        return Err("Acting on its own is part of Pro.".into());
    }
    Ok(())
}

pub fn set_level(app: &App, bot_id: &str, level: &str) -> Result<(), String> {
    can_set(app, level)?;
    let l = LEVELS.iter().find(|l| l.0 == level).expect("checked");
    let old = stored(app, bot_id);
    app.db.with(|c| c.execute("INSERT INTO proactivity (bot_id, level, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT(bot_id) DO UPDATE SET level = ?2, updated_at = ?3", params![bot_id, level, now()]).ok());
    if old != level {
        // Codex fixes its instructions when a session starts, so a new dial means a fresh session. Memory stays.
        if app.db.bot(bot_id).is_some_and(|b| b.harness == "codex") {
            app.db.update_bot(bot_id, BotPatch { session_id: Some(None), ..Default::default() });
        }
        crate::features::activity::log(app, Some(bot_id), "proactivity", &format!("Dial set to {}", l.1), None, None);
    }
    app.send(json!({ "type": "proactivity", "botId": bot_id }));
    Ok(())
}

fn block(text: &str, name: &str) -> String {
    let mark = format!("=== {name}\n");
    let Some(i) = text.find(&mark) else { return String::new() };
    let rest = &text[i + mark.len()..];
    rest[..rest.find("\n=== ").unwrap_or(rest.len())].trim().to_string()
}

/// The built-in prompt section for this Bot at its dial setting.
pub fn prompt_for(app: &App, bot: &Bot) -> String {
    let botctl = app.cfg.bin_dir.join("botctl").display().to_string();
    let level = effective(app, &bot.id);
    format!("## When to act on your own\n{}\n{}\n", block(PROMPT_MD, "common"), block(PROMPT_MD, &level)).replace("{botctl}", &botctl)
}

fn limit_of(level: &str) -> i64 {
    match level {
        "check_in" => CHECK_IN_DAILY,
        "act_first" => ACT_FIRST_DAILY,
        _ => 0,
    }
}

fn sent_today(app: &App, bot_id: &str) -> (i64, Option<i64>) {
    let since = now() - DAY_MS;
    app.db.with(|c| {
        let n = c.query_row("SELECT COUNT(*) FROM nudges WHERE bot_id = ? AND at > ? AND kind != 'plan'", params![bot_id, since], |r| r.get(0)).unwrap_or(0);
        let last = c.query_row("SELECT MAX(at) FROM nudges WHERE bot_id = ? AND kind != 'plan'", [bot_id], |r| r.get::<_, Option<i64>>(0)).ok().flatten();
        (n, last)
    })
}

/// True when the owner's local time is inside quiet hours.
pub fn in_quiet_now(app: &App) -> bool {
    let tz = super::memory::owner_tz(app);
    let t = Utc::now().with_timezone(&tz);
    let min = t.hour() * 60 + t.minute();
    let get = |k: &str| super::settings::get(app, k).and_then(|s| super::routines::parse_hhmm(&s));
    match (get("quiet_start"), get("quiet_end")) {
        (Some(s), Some(e)) => super::routines::in_quiet(min, s, e),
        _ => false,
    }
}

/// Why a Bot may not send a nudge now, or None.
pub fn refusal(app: &App, bot: &Bot, did: bool) -> Option<String> {
    let level = effective(app, &bot.id);
    if rank(&level) < rank("check_in") {
        return Some("Your dial is set to answer only when the owner writes. Do not send this. Put it in your reply when the owner next writes, if it is still useful.".into());
    }
    if did && level != "act_first" {
        return Some("You may only report work you started on your own when your dial is Act first. Do not start work on your own.".into());
    }
    if in_quiet_now(app) {
        return Some("It is quiet hours for the owner. Do not send it now.".into());
    }
    let (n, last) = sent_today(app, &bot.id);
    if n >= limit_of(&level) {
        return Some(format!("You already sent {n} today, which is your limit. Do not send more."));
    }
    if !did && last.is_some_and(|t| now() - t < GAP_MS) {
        return Some("You sent one a moment ago. Wait.".into());
    }
    None
}

fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control() || *c == '\n').collect::<String>().trim().chars().take(max).collect()
}

/// `POST /api/proactivity/nudge { from, text, why?, did? }` (Bot). Posts a card in Today, or says why not.
async fn nudge_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<String, ApiError> {
    if caller != Caller::Bot {
        return Err(ApiError(axum::http::StatusCode::FORBIDDEN, "Only a Bot sends a nudge".into()));
    }
    let bot = from_bot(&app, &v)?;
    let did = v["did"] == json!(true);
    let text = clean(v["text"].as_str().unwrap_or(""), TEXT_MAX + 1);
    if text.is_empty() || text.chars().count() > TEXT_MAX {
        return Err(bad(format!("Say it in one line, {TEXT_MAX} characters at most.")));
    }
    // Bots share one token, so `from` is only a claim: a nudge must come from a Bot that is working right now.
    if app.current_task(&bot.id).is_none() {
        return Err(ApiError(axum::http::StatusCode::CONFLICT, "A nudge can only be sent while you are working on a task.".into()));
    }
    let detail = clean(v["why"].as_str().unwrap_or(""), WHY_MAX);
    post_nudge(&app, &bot, &text, &detail, did, false).map_err(|why| ApiError(axum::http::StatusCode::CONFLICT, why))?;
    Ok("Sent. It is on the owner's Today. Say nothing more about it in chat.".into())
}

/// The one door that puts a nudge on Today: the dial, quiet hours, the daily limit and the gap all apply (`refusal`).
/// `botctl nudge` uses it for a Bot's own idea; the plan pace heads-up (`plan`) uses it for the server's: those are kept apart, so
/// they never use up the Bot's own daily nudges and never move its dial suggestion. Err is the plain reason why not.
pub fn post_nudge(app: &App, bot: &Bot, text: &str, detail: &str, did: bool, plan: bool) -> Result<i64, String> {
    let options = if did { DID_ANSWERS } else { ANSWERS };
    let q = json!({ "title": text, "detail": detail, "options": options, "nudge": true, "kind": if did { "did" } else { "nudge" }, "botName": bot.name });
    // The check and the record happen under one lock, so two nudges at once cannot both pass the limit.
    let _one_at_a_time = NUDGE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(why) = refusal(app, bot, did) {
        return Err(why);
    }
    let m = app.post_card(&bot.id, &q);
    app.db.with(|c| c.execute("INSERT INTO nudges (message_id, bot_id, kind, text, at) VALUES (?, ?, ?, ?, ?)", params![m.id, bot.id, if plan { "plan" } else if did { "did" } else { "nudge" }, text, now()]).ok());
    Ok(m.id)
}

/// `POST /api/proactivity/me { from }` (a Bot; the owner has the list route): its own dial and what is left today.
/// A user caller is refused.
async fn me_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<String, ApiError> {
    if caller != Caller::Bot {
        return Err(ApiError(axum::http::StatusCode::FORBIDDEN, "Only a Bot asks this".into()));
    }
    let bot = from_bot(&app, &v)?;
    let level = effective(&app, &bot.id);
    let label = LEVELS.iter().find(|l| l.0 == level).map(|l| l.1).unwrap_or("");
    let left = (limit_of(&level) - sent_today(&app, &bot.id).0).max(0);
    Ok(format!("Dial: {label}.{}", if limit_of(&level) > 0 { format!(" Nudges left today: {left}.{}", if in_quiet_now(&app) { " It is quiet hours now." } else { "" }) } else { " You may not start anything on your own.".into() }))
}

/// What answers say about this Bot's dial: a suggestion for the owner, never applied.
pub fn suggestion(app: &App, bot_id: &str) -> Option<Value> {
    let since = now() - 14 * DAY_MS;
    let (answered, useful, less): (i64, i64, i64) = app.db.with(|c| {
        c.query_row(
            "SELECT COUNT(answer), COALESCE(SUM(answer = 'Useful' OR answer = 'Keep it' OR answer = 'Fine'), 0), COALESCE(SUM(answer = 'Less like this'), 0) FROM nudges WHERE bot_id = ? AND at > ? AND answer IS NOT NULL AND kind != 'plan'",
            params![bot_id, since],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap_or((0, 0, 0))
    });
    if answered < SUGGEST_MIN {
        return None;
    }
    let level = stored(app, bot_id);
    if less * 10 >= answered * 4 && rank(&level) > rank("suggest") {
        let to = LEVELS[rank(&level) - 1].0;
        return Some(json!({ "to": to, "why": format!("You tapped Less like this on {less} of the last {answered}.") }));
    }
    if useful * 10 >= answered * 8 && rank(&level) < rank("act_first") && (!LEVELS[rank(&level) + 1].3 || is_pro(app)) {
        let to = LEVELS[rank(&level) + 1].0;
        return Some(json!({ "to": to, "why": format!("{useful} of the last {answered} were useful.") }));
    }
    None
}

/// `GET /api/proactivity`: the levels and each Bot's setting. A Bot sees only itself.
async fn list_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Json<Value> {
    let levels: Vec<Value> = LEVELS.iter().map(|l| json!({ "id": l.0, "label": l.1, "about": l.2, "pro": l.3 })).collect();
    let bots: Vec<Value> = if caller == Caller::User {
        app.db.bots().into_iter().map(|b| bot_row(&app, &b)).collect()
    } else {
        Vec::new()
    };
    Json(json!({ "pro": is_pro(&app), "levels": levels, "bots": bots }))
}

fn bot_row(app: &App, b: &Bot) -> Value {
    let level = stored(app, &b.id);
    let eff = effective(app, &b.id);
    let (n, _) = sent_today(app, &b.id);
    json!({ "botId": b.id, "level": level, "effective": eff, "sentToday": n, "limit": limit_of(&eff), "suggestion": suggestion(app, &b.id) })
}

/// `PUT /api/bots/{id}/proactivity { level }`. Only the owner turns the dial.
async fn set_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let bot = app.db.bot(&id).ok_or_else(|| crate::not_found("Bot"))?;
    set_level(&app, &bot.id, v["level"].as_str().unwrap_or("")).map_err(bad)?;
    Ok(Json(bot_row(&app, &bot)))
}

// ---------------------------------------------------------------------------
// The daily check-in run

fn today_key(app: &App) -> String {
    Utc::now().with_timezone(&super::memory::owner_tz(app)).format("%Y-%m-%d").to_string()
}

/// Once a day, after the check-in time, each Bot at Check in or Act first gets one short run that may end in one nudge.
pub fn check_in_tick(app: &Arc<App>) {
    if super::settings::get(app, "proactive_checkins").as_deref() == Some("off") {
        return;
    }
    let tz = super::memory::owner_tz(app);
    let t = Utc::now().with_timezone(&tz);
    let due = super::settings::get(app, "proactive_checkin_time").and_then(|s| super::routines::parse_hhmm(&s)).unwrap_or(9 * 60);
    if t.hour() * 60 + t.minute() < due || in_quiet_now(app) {
        return;
    }
    let day = today_key(app);
    for bot in app.db.bots().into_iter().filter(|b| !b.hidden) {
        if rank(&effective(app, &bot.id)) < rank("check_in") {
            continue;
        }
        let done = app.db.with(|c| c.query_row("SELECT 1 FROM checkin_runs WHERE bot_id = ? AND day = ?", params![bot.id, day], |_| Ok(true)).unwrap_or(false));
        let ready = crate::providers::of(bot.provider.as_deref(), &bot.harness).is_none_or(|p| crate::providers::not_ready(p).is_none());
        // The run is a cost nobody asked for that day: it counts toward the limits and is skipped once one is reached.
        let capped = super::caps::cap_of(app, &bot.id).is_some_and(|c| super::caps::spent_this_month(app, &bot.id) >= c) || super::usage::over_limit(app);
        if done || !ready || capped || refusal(app, &bot, false).is_some() {
            continue;
        }
        let botctl = app.cfg.bin_dir.join("botctl").display().to_string();
        let text = format!("Check-in time. Look at what is open for the owner: your jobs, what waits on them, and any note from last night's thinking. If there is ONE thing worth their time now, send it with `{botctl} nudge \"<one line>\" --why \"<why now>\"`. If not, send nothing and do not reply in chat.");
        let m = app.db.add_message(&bot.id, "routine", &text, None, false, Some("queued"));
        app.db.with(|c| c.execute("INSERT INTO checkin_runs (message_id, bot_id, day) VALUES (?, ?, ?)", params![m.id, bot.id, day]).ok());
        app.db.set_hidden(m.id); // an error from this run stays out of the chat
        let m = app.db.message(m.id).unwrap_or(m);
        app.enqueue(m);
    }
}

#[cfg(test)]
#[path = "proactive_tests.rs"]
mod tests;
