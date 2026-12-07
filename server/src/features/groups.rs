//! Group chats: the owner and 2 to 6 Bots in one chat, everyone sees everything. Words on screen: "Group chat".
//! Contract: docs/groups-build-spec.md. Plan: Group chats v2, packages 1, 3 and 4 (core, bursts, flow, head-made chats).
//! Bursts live in `groups_burst.rs` (child `burst`); the flow buttons and the head Bot's spin-up in `groups_flow.rs` (child `flow`).
//!
//! The server decides who runs; the run message only explains it:
//! - the owner names every Bot in the chat (they run one after another), or nobody (the lead runs);
//! - a Bot message wakes no one, except one `--tag` per turn (the tagged Bot may not tag);
//! - a turn ends after 12 real Bot messages (the setting `team_turn_limit`, 3 to 60), or, when more Bots are named, one from each plus one tag; a short acknowledgement ("On it") and a late post never count, and a result that would be refused is shown as a late post;
//! - a message is 40 words and 300 characters at most, clipped at a sentence end, the full text kept;
//! - a run gets the pinned messages (5 at most), the last 12 messages and the new one;
//! - a daily cap pauses the chat (one item on Today); paused means no run starts.
//!
//! Tables: `group_chats`, `group_members`, `group_messages`, `group_turns`, `group_runs`.

use super::rooms::{bot_name, count_words, find_bot, members_from, one_line, text_of};
use super::{activity, usage, user_only, waiting, AppState, Caller, Feature, RunSummary};
use crate::adapters::Usage;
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

pub struct F;

#[path = "groups_burst.rs"]
mod burst;
#[path = "groups_flow.rs"]
mod flow;
#[path = "groups_voice.rs"]
mod voice;

#[cfg(test)]
#[path = "groups_tests.rs"]
mod tests;

const NAME_MAX: usize = 60;
const MEMBERS_MIN: usize = 2;
const MEMBERS_MAX: usize = 6;
const NAMED_MAX: usize = MEMBERS_MAX;
/// The turn limit when the `team_turn_limit` setting is not set: 12 real Bot messages (Claude Code has no per-turn message count; this is only a runaway guard).
const TURN_DEFAULT: i64 = 12;
/// The setting's allowed range.
const TURN_RANGE: (i64, i64) = (3, 60);
/// A turn ends after this many real Bot messages (the setting `team_turn_limit`, starts at 12). When the owner named more Bots than that,
/// every named Bot answers, plus one more voice for a tag. Acknowledgements ("On it") and late results never count.
fn turn_limit(app: &App, t: &Turn) -> i64 {
    let base = super::settings::get(app, "team_turn_limit").and_then(|v| v.trim().parse::<i64>().ok()).map(|n| n.clamp(TURN_RANGE.0, TURN_RANGE.1)).unwrap_or(TURN_DEFAULT);
    if t.named > base { t.named + 1 } else { base }
}

/// How many tags (handoffs between Bots) one turn may have: the setting `team_handoff_limit` (1 to 30), starting at 6.
/// Claude Code's teammates message each other freely; this is only the guard against two Bots tagging each other for ever.
fn handoff_limit(app: &App) -> i64 {
    super::settings::get(app, "team_handoff_limit").and_then(|v| v.trim().parse::<i64>().ok()).map(|n| n.clamp(1, 30)).unwrap_or(6)
}

/// A short acknowledgement ("On it", "Got it", "Working on it"). It is shown but costs no message of the turn and no one of the Bot's own posts,
/// so the result that follows is never refused because the "On it" used the slot.
pub(crate) fn is_ack(text: &str) -> bool {
    let t: String = text.chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect::<String>().to_lowercase();
    let t = t.trim().to_string();
    let words = t.split_whitespace().count();
    if words == 0 || words > 4 {
        return false;
    }
    const PHRASES: &[&str] = &["on it", "got it", "ok", "okay", "will do", "noted", "sure", "understood", "copy that", "roger", "working on it", "looking now", "checking now", "en eso", "entendido", "enterado", "de acuerdo"];
    const FILLER: &[&str] = &["thanks", "thank you", "will do", "now", "gracias"];
    let clean: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    PHRASES.iter().any(|p| clean == *p || clean.strip_prefix(p).is_some_and(|rest| rest.starts_with(' ') && FILLER.contains(&rest.trim())))
}
const WORDS: usize = 40;
const CHARS: usize = 300;
const OWNER_TEXT_MAX: usize = super::files::CHAT_MAX;
const CONTEXT: i64 = 12;
const PINS_MAX: i64 = 5;
const SHOWN: i64 = 60;
const DEFAULT_CAP: f64 = 2.0;
const CAP_MAX: f64 = 1000.0;
const DAY_MS: i64 = 86_400_000;

/// True while the Bot works on a burst run (talk only: other Bot commands are refused).
pub fn in_burst_run(app: &App, bot_id: &str) -> bool {
    burst::in_burst_run(app, bot_id)
}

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
        "groups"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS group_chats (
               id TEXT PRIMARY KEY,
               name TEXT NOT NULL,
               lead_bot TEXT NOT NULL,
               daily_cap_usd REAL NOT NULL DEFAULT 2.0,
               spent_today_usd REAL NOT NULL DEFAULT 0,
               spent_day TEXT NOT NULL DEFAULT '',
               status TEXT NOT NULL DEFAULT 'active',
               stop_reason TEXT NOT NULL DEFAULT '',
               alert_id INTEGER,
               read_upto INTEGER NOT NULL DEFAULT 0,
               created_at INTEGER NOT NULL,
               updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS group_members (
               group_id TEXT NOT NULL,
               bot_id TEXT NOT NULL,
               PRIMARY KEY (group_id, bot_id)
             );
             CREATE TABLE IF NOT EXISTS group_messages (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               group_id TEXT NOT NULL,
               author_bot TEXT,
               text TEXT NOT NULL,
               full_text TEXT NOT NULL,
               clipped INTEGER NOT NULL DEFAULT 0,
               kind TEXT NOT NULL DEFAULT 'say',
               tag_bot TEXT,
               turn_id INTEGER,
               pinned INTEGER NOT NULL DEFAULT 0,
               created_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS group_messages_by_group ON group_messages (group_id, id);
             CREATE TABLE IF NOT EXISTS group_reactions (
               message_id INTEGER NOT NULL,
               emoji TEXT NOT NULL,
               who TEXT NOT NULL,
               created_at INTEGER NOT NULL,
               PRIMARY KEY (message_id, emoji, who)
             );
             CREATE TABLE IF NOT EXISTS group_turns (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               group_id TEXT NOT NULL,
               owner_message_id INTEGER NOT NULL,
               woken TEXT NOT NULL DEFAULT '[]',
               named INTEGER NOT NULL DEFAULT 0,
               bot_msgs INTEGER NOT NULL DEFAULT 0,
               tag_used TEXT,
               tag_message_id INTEGER,
               state TEXT NOT NULL DEFAULT 'open'
             );
             CREATE TABLE IF NOT EXISTS group_runs (
               message_id INTEGER PRIMARY KEY,
               group_id TEXT NOT NULL,
               turn_id INTEGER NOT NULL,
               bot_id TEXT NOT NULL,
               role TEXT NOT NULL,
               trigger_id INTEGER NOT NULL DEFAULT 0,
               done INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS group_bursts (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               group_id TEXT NOT NULL,
               topic TEXT NOT NULL DEFAULT '',
               state TEXT NOT NULL DEFAULT 'open',
               end_reason TEXT NOT NULL DEFAULT '',
               bot_msgs INTEGER NOT NULL DEFAULT 0,
               run_ms INTEGER NOT NULL DEFAULT 0,
               cost_usd REAL NOT NULL DEFAULT 0,
               started_at INTEGER NOT NULL,
               ended_at INTEGER,
               summary_msg INTEGER,
               head_made INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS group_bursts_by_group ON group_bursts (group_id, id);",
        )
        .expect("groups tables");
        // Every tag of a turn (a Bot handing work to a teammate). `started` is 1 once the tagged Bot's run was queued.
        c.execute_batch("CREATE TABLE IF NOT EXISTS group_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, turn_id INTEGER NOT NULL, bot_id TEXT NOT NULL, message_id INTEGER NOT NULL, started INTEGER NOT NULL DEFAULT 0); CREATE INDEX IF NOT EXISTS group_tags_by_turn ON group_tags (turn_id, id);").expect("group_tags");
        // Columns added for bursts. ADD COLUMN fails when it is already there: that is fine.
        for sql in [
            "ALTER TABLE group_messages ADD COLUMN burst_id INTEGER",
            "ALTER TABLE group_messages ADD COLUMN summary INTEGER NOT NULL DEFAULT 0",
            // 0 a real post, 1 an acknowledgement ("On it"), 2 a late post (shown after the turn ended). Only 0 counts toward a turn.
            "ALTER TABLE group_messages ADD COLUMN slot INTEGER NOT NULL DEFAULT 0",
            "ALTER TABLE group_runs ADD COLUMN burst_id INTEGER NOT NULL DEFAULT 0",
        ] {
            c.execute(sql, []).ok();
        }
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            // Owner
            .route("/groups", get(list_api).post(create_api))
            .route("/groups/{id}", get(get_api).patch(patch_api).delete(delete_api))
            .route("/groups/{id}/messages", post(message_api))
            .route("/groups/{id}/pin", post(pin_api))
            .route("/groups/{id}/messages/{mid}/reactions", axum::routing::put(owner_react_api))
            .route("/groups/{id}/stop", post(stop_api))
            .route("/groups/{id}/resume", post(resume_api))
            .route("/groups/{id}/burst", post(burst::open_api))
            .route("/groups/{id}/burst/stop", post(burst::stop_api))
            .route("/groups/{id}/to-huddle", post(flow::to_huddle_api))
            .route("/groups/{id}/to-sprint", post(flow::to_sprint_api))
            // Bots (`botctl group ...`)
            .route("/groups/new", post(flow::new_api))
            .route("/groups/burst", post(flow::burst_api))
            .route("/groups/say", post(say_api))
            .route("/groups/pass", post(pass_api))
            .route("/groups/react", post(react_api))
    }

    fn on_start(&self, app: &Arc<App>) {
        remember(app);
        voice::sweep(app);
    }

    /// The built-in "Group chat" section for Bots in an active group chat. The owner cannot switch it off.
    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        let groups: Vec<Group> = app.db.with(|c| {
            let Ok(mut s) = c.prepare("SELECT g.id FROM group_chats g JOIN group_members m ON m.group_id = g.id WHERE m.bot_id = ? AND g.status = 'active' ORDER BY g.created_at, g.rowid") else { return vec![] };
            let ids: Vec<String> = s.query_map([&bot.id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default();
            ids.into_iter().filter_map(|id| get_group(c, &id)).collect()
        });
        if groups.is_empty() {
            return None;
        }
        let botctl = botctl(app);
        let others = |g: &Group| -> String {
            let ids = app.db.with(|c| member_ids(c, &g.id));
            ids.into_iter().filter(|id| *id != bot.id).map(|id| bot_name(app, &id)).collect::<Vec<_>>().join(", ")
        };
        let mut s = String::from("## Group chat\n");
        if groups.len() == 1 {
            s += &format!("You are in a group chat with the owner and: {}. Everyone sees what you write.\n", others(&groups[0]));
        } else {
            let list: Vec<String> = groups.iter().map(|g| format!("\"{}\" (with the owner and: {})", g.name, others(g))).collect();
            s += &format!("You are in these group chats: {}. Everyone in a chat sees what you write there.\n", list.join("; "));
        }
        s += &format!(
            "- Write like a text message. One or two short sentences, 40 words at most; the server cuts the rest.\n\
- Speak only if you were named, or you are the lead and nobody was named, or the owner opened a burst. Otherwise run `{botctl} group pass`. Silence is fine.\n\
- Answer first. No greetings, thanks, praise, recaps or \"great question\". Ask back only if you cannot go on without the answer.\n\
- Do not post only to agree, unless the owner asked you. Silence or `group react` means agreed.\n"
        );
        s += &format!(
            "- In a burst: speak to one Bot at a time, move the problem forward, never restate. Agree, or disagree with one reason. The lead ends with one line: \"Agreed: ... Open: ...\".\n\
- Directions from the owner are jobs: say \"On it\" once, do the work, post one line with the result and file name.\n\
- If another Bot's skill is needed, tag it once: `group say --tag \"<Bot>\"`.\n\
- Long work is a file: one line plus the file name.\n\
- Money, sending, posting, deleting, going live: the usual approval, never chat.\n\
- Say it once. Never repeat what is in the chat.\n"
        );
        Some(s)
    }

    /// A run of a chat that no longer waits for it (paused, archived, a newer message from the owner) does not
    /// start. The daily cap is checked here, right before each run.
    fn veto_run(&self, app: &App, msg: &Message) -> bool {
        if msg.role != "group" {
            return false;
        }
        let Some(run) = run_of(app, msg.id) else { return false };
        if let Some(g) = app.db.with(|c| get_group(c, &run.group_id)) {
            if g.status == "active" && capped(app, &g) {
                pause_group(app, &g.id, "cap");
            }
        }
        if let Some(bid) = burst::burst_of_run(app, msg.id) {
            return burst::veto(app, msg.id, bid, &run);
        }
        let live = app.db.with(|c| get_group(c, &run.group_id).is_some_and(|g| g.status == "active") && get_turn(c, run.turn_id).is_some_and(|t| t.state == "open" || voice::promised(msg.id)));
        if !live {
            app.db.set_status(msg.id, "done");
            app.db.with(|c| c.execute("UPDATE group_runs SET done = 1 WHERE message_id = ?", [msg.id]).ok());
        }
        !live
    }

    /// Money (counted per chat per day), the cap, and what a run that ended without its command means.
    fn on_run_finished(&self, app: &App, _bot_id: &str, s: &RunSummary) {
        let Some(run) = run_of(app, s.message_id) else { return };
        if let Some(bid) = burst::burst_of_run(app, s.message_id) {
            return burst::run_finished(app, bid, &run, s);
        }
        let cost = s.cost_usd.unwrap_or(0.0).max(0.0);
        let counted = if !super::all_limits::run_is_plan(app, s.message_id) { cost } else { 0.0 };
        app.db.with(|c| {
            let day = today();
            c.execute("UPDATE group_chats SET spent_today_usd = 0, spent_day = ? WHERE id = ? AND spent_day != ?", params![day, run.group_id, day]).ok();
            c.execute("UPDATE group_chats SET spent_today_usd = spent_today_usd + ?, updated_at = ? WHERE id = ?", params![counted, now(), run.group_id]).ok();
            c.execute("INSERT INTO limit_ledger (kind, id, at, usd) SELECT 'group', ?, ?, ? WHERE ? > 0", params![run.group_id, now(), counted, counted]).ok();
        });
        if let Some(g) = app.db.with(|c| get_group(c, &run.group_id))
            && g.status == "active"
            && capped(app, &g)
        {
            pause_group(app, &g.id, "cap");
        }
        let Some(app) = arc_of(app) else { return };
        // The Bot ended its run without saying, passing or reacting: the lead and named Bots never pass silently.
        if !run.done && mark_done(&app, s.message_id) {
            let spoke: bool = app.db.with(|c| c.query_row("SELECT 1 FROM group_messages WHERE turn_id = ? AND author_bot = ? AND kind = 'say'", params![run.turn_id, run.bot_id], |_| Ok(true)).unwrap_or(false));
            if run.role != "tagged" && !spoke {
                let name = bot_name(&app, &run.bot_id);
                let (kind, text) = match &s.error {
                    Some(_) if s.stopped.is_none() => ("system", format!("{name} could not answer.")),
                    _ => ("pass", format!("{name}: nothing to add")),
                };
                insert_message(&app, &run.group_id, Some(&run.bot_id), &text, &text, false, kind, None, Some(run.turn_id));
            }
            advance(&app, run.turn_id);
        }
        changed(&app, &run.group_id);
    }

    /// A burst run still going when the burst's cost reaches 120% of its cap is stopped.
    fn on_usage(&self, app: &App, bot_id: &str, u: &Usage) {
        if let Some((mid, role)) = app.current_task(bot_id)
            && role == "group"
        {
            burst::watch_run(app, bot_id, mid, u.cost_usd.unwrap_or(0.0));
        }
    }

    /// A Bot's own words in a group run reach nobody except through the commands.
    fn hold_replies(&self, _app: &App, msg: &Message) -> bool {
        msg.role == "group"
    }
}

// ---------------------------------------------------------------------------
// Rows
// ---------------------------------------------------------------------------

/// Has the chat used up its daily cap? Auto mode has no daily pauses: the monthly hard stop is the only one.
fn capped(app: &App, g: &Group) -> bool {
    // The Limits page: the app-wide API limit stops every chat; a chat's own row stops that chat when the owner set one.
    if super::settings::auto_mode(app) {
        // The API limit counts pay-per-use money: a chat whose Bots are all on plans is never stopped by it.
        let has_api_bot = app.db.with(|c| member_ids(c, &g.id)).iter().any(|b| !super::all_limits::bot_is_plan(app, b));
        return (has_api_bot && super::usage::over_limit(app)) || super::all_limits::over(app, "group", &g.id);
    }
    spent_now(g) >= g.cap
}

#[derive(Clone, Debug)]
struct Group {
    id: String,
    name: String,
    lead: String,
    cap: f64,
    spent: f64,
    spent_day: String,
    status: String,
    stop_reason: String,
    alert_id: Option<i64>,
    read_upto: i64,
    updated: i64,
}

const GROUP_COLS: &str = "id, name, lead_bot, daily_cap_usd, spent_today_usd, spent_day, status, stop_reason, alert_id, read_upto, updated_at";

fn get_group(c: &Connection, id: &str) -> Option<Group> {
    c.query_row(&format!("SELECT {GROUP_COLS} FROM group_chats WHERE id = ?"), [id], |r| {
        Ok(Group {
            id: r.get(0)?,
            name: r.get(1)?,
            lead: r.get(2)?,
            cap: r.get(3)?,
            spent: r.get(4)?,
            spent_day: r.get(5)?,
            status: r.get(6)?,
            stop_reason: r.get(7)?,
            alert_id: r.get(8)?,
            read_upto: r.get(9)?,
            updated: r.get(10)?,
        })
    })
    .optional()
    .ok()
    .flatten()
}

fn member_ids(c: &Connection, id: &str) -> Vec<String> {
    let Ok(mut s) = c.prepare("SELECT bot_id FROM group_members WHERE group_id = ? ORDER BY rowid") else { return vec![] };
    s.query_map([id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
}

/// The UTC day as text, e.g. "2026-11-19". The daily cap counts per chat per day.
fn today() -> String {
    chrono::DateTime::from_timestamp_millis(now()).map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_else(|| (now() / DAY_MS).to_string())
}

/// What the chat has spent today (a new day starts at zero).
fn spent_now(g: &Group) -> f64 {
    if g.spent_day == today() { g.spent } else { 0.0 }
}

#[derive(Clone, Debug)]
struct Turn {
    id: i64,
    group_id: String,
    owner_message_id: i64,
    woken: Vec<String>,
    named: i64,
    bot_msgs: i64,
    tag_used: Option<String>,
    tag_message_id: Option<i64>,
    state: String,
}

fn get_turn(c: &Connection, id: i64) -> Option<Turn> {
    c.query_row("SELECT id, group_id, owner_message_id, woken, named, bot_msgs, tag_used, tag_message_id, state FROM group_turns WHERE id = ?", [id], |r| {
        let woken: String = r.get(3)?;
        Ok(Turn {
            id: r.get(0)?,
            group_id: r.get(1)?,
            owner_message_id: r.get(2)?,
            woken: serde_json::from_str(&woken).unwrap_or_default(),
            named: r.get(4)?,
            bot_msgs: r.get(5)?,
            tag_used: r.get(6)?,
            tag_message_id: r.get(7)?,
            state: r.get(8)?,
        })
    })
    .optional()
    .ok()
    .flatten()
}

#[derive(Clone, Debug)]
struct GRun {
    group_id: String,
    turn_id: i64,
    bot_id: String,
    role: String,
    trigger_id: i64,
    done: bool,
}

fn run_of(app: &App, message_id: i64) -> Option<GRun> {
    app.db.with(|c| {
        c.query_row("SELECT group_id, turn_id, bot_id, role, trigger_id, done FROM group_runs WHERE message_id = ?", [message_id], |r| {
            Ok(GRun { group_id: r.get(0)?, turn_id: r.get(1)?, bot_id: r.get(2)?, role: r.get(3)?, trigger_id: r.get(4)?, done: r.get::<_, i64>(5)? != 0 })
        })
        .optional()
        .ok()
        .flatten()
    })
}

#[derive(Clone, Debug)]
struct GMsg {
    id: i64,
    author: Option<String>,
    text: String,
    full_text: String,
    clipped: bool,
    kind: String,
    tag: Option<String>,
    turn_id: Option<i64>,
    pinned: bool,
    at: i64,
    burst_id: Option<i64>,
    summary: bool,
}

const MSG_COLS: &str = "id, author_bot, text, full_text, clipped, kind, tag_bot, turn_id, pinned, created_at, burst_id, summary";

fn msg_row(r: &rusqlite::Row) -> rusqlite::Result<GMsg> {
    Ok(GMsg {
        id: r.get(0)?,
        author: r.get(1)?,
        text: r.get(2)?,
        full_text: r.get(3)?,
        clipped: r.get::<_, i64>(4)? != 0,
        kind: r.get(5)?,
        tag: r.get(6)?,
        turn_id: r.get(7)?,
        pinned: r.get::<_, i64>(8)? != 0,
        at: r.get(9)?,
        burst_id: r.get(10)?,
        summary: r.get::<_, i64>(11)? != 0,
    })
}

fn get_msg(c: &Connection, id: i64) -> Option<GMsg> {
    c.query_row(&format!("SELECT {MSG_COLS} FROM group_messages WHERE id = ?"), [id], msg_row).optional().ok().flatten()
}

fn msgs_where(c: &Connection, sql_tail: &str, p: impl rusqlite::Params) -> Vec<GMsg> {
    let Ok(mut s) = c.prepare(&format!("SELECT {MSG_COLS} FROM group_messages {sql_tail}")) else { return vec![] };
    s.query_map(p, msg_row).map(|m| m.flatten().collect()).unwrap_or_default()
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

fn changed(app: &App, group_id: &str) {
    app.db.with(|c| c.execute("UPDATE group_chats SET updated_at = ? WHERE id = ?", params![now(), group_id]).ok());
    app.send(json!({ "type": "group", "groupId": group_id }));
}

fn botctl(app: &App) -> String {
    app.cfg.bin_dir.join("botctl").display().to_string()
}

/// The text cut to at most 40 words and 300 characters, at a sentence end when there is one.
/// Returns the text to show and whether it was cut. No rewrite loop: the full text is kept by the caller.
fn clip_say(text: &str) -> (String, bool) {
    let s = one_line(text);
    if count_words(&s) <= WORDS && s.chars().count() <= CHARS {
        return (s, false);
    }
    let mut cand: String = s.split(' ').take(WORDS).collect::<Vec<_>>().join(" ");
    if cand.chars().count() > CHARS {
        cand = cand.chars().take(CHARS).collect();
    }
    // The last sentence end inside the cut: . ! ? followed by a space (or the real end of the text).
    let end = cand
        .char_indices()
        .filter(|(i, ch)| matches!(ch, '.' | '!' | '?') && s[i + ch.len_utf8()..].chars().next().is_none_or(char::is_whitespace))
        .map(|(i, ch)| i + ch.len_utf8())
        .next_back();
    if let Some(e) = end {
        return (cand[..e].to_string(), true);
    }
    // No sentence end: the last whole word, with "..." (still within 300 characters).
    let room: String = cand.chars().take(CHARS - 3).collect();
    let whole = match s[room.len()..].chars().next() {
        Some(ch) if !ch.is_whitespace() => room.rsplit_once(' ').map(|(a, _)| a.to_string()).unwrap_or(room.clone()),
        _ => room.clone(),
    };
    (format!("{}...", whole.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ':'))), true)
}

#[allow(clippy::too_many_arguments)]
fn insert_message(app: &App, group_id: &str, author: Option<&str>, text: &str, full: &str, clipped: bool, kind: &str, tag: Option<&str>, turn_id: Option<i64>) -> i64 {
    let id = app.db.with(|c| {
        c.execute(
            "INSERT INTO group_messages (group_id, author_bot, text, full_text, clipped, kind, tag_bot, turn_id, pinned, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 0, ?)",
            params![group_id, author, text, full, clipped as i64, kind, tag, turn_id, now()],
        )
        .ok();
        c.last_insert_rowid()
    });
    changed(app, group_id);
    id
}

// ---------------------------------------------------------------------------
// Turns and runs
// ---------------------------------------------------------------------------

/// Marks a run as answered (it said, passed or reacted, or ended). True only for the call that made the change.
fn mark_done(app: &App, message_id: i64) -> bool {
    app.db.with(|c| c.execute("UPDATE group_runs SET done = 1 WHERE message_id = ? AND done = 0", [message_id]).unwrap_or(0)) > 0
}

fn owner_label() -> &'static str {
    "Owner"
}

fn author_label(app: &App, author: &Option<String>) -> String {
    match author {
        Some(b) => bot_name(app, b),
        None => owner_label().into(),
    }
}

/// The whole run message: what this Bot is asked, the short memory (pins, last 12, the new message) and the commands.
fn run_text(app: &App, g: &Group, turn: &Turn, bot_id: &str, role: &str, trigger_id: i64) -> String {
    let (pins, recent, trigger, members) = app.db.with(|c| {
        let pins = msgs_where(c, "WHERE group_id = ? AND pinned = 1 AND kind != 'react' ORDER BY id LIMIT 5", [&g.id]);
        let mut recent = msgs_where(c, "WHERE group_id = ? AND kind IN ('say', 'system') AND id != ? ORDER BY id DESC LIMIT ?", params![g.id, trigger_id, CONTEXT]);
        recent.reverse();
        (pins, recent, get_msg(c, trigger_id), member_ids(c, &g.id))
    });
    let line = |m: &GMsg| format!("- {}: {}", author_label(app, &m.author), clip_chars(&m.text, 500));
    let me = bot_name(app, bot_id);
    let mut asked: Vec<String> = turn.woken.iter().filter(|b| *b != bot_id).map(|b| bot_name(app, b)).collect();
    if let Some(t) = &turn.tag_used
        && t != bot_id
    {
        asked.push(bot_name(app, t));
    }
    // "@all": the owner wrote to everyone, so each Bot gives a short take (it does not change the message limit).
    let to_all = role == "named" && app.db.with(|c| get_msg(c, turn.owner_message_id)).is_some_and(|m| m.author.is_none() && mentions_all(&super::files::without_reply_quotes(&m.full_text)));
    let who = match role {
        "named" if to_all => "The owner wrote to everyone (@all). Give a short take: two or three lines, your view and why. Not a full answer. If the owner wants more, they will ask you by name.".to_string(),
        "named" => "The owner named you: answer.".to_string(),
        "lead" => "The owner named nobody, so you answer as the lead. If another Bot's skill is needed you may tag one.".to_string(),
        _ => "A teammate handed this to you. Answer. If your part leaves something for another Bot, tag that Bot (the turn has a limited number of handoffs). If you have nothing to add, pass: nothing is shown.".to_string(),
    };
    let mut s = format!(
        "(Group chat \"{}\". Text you write here outside these commands is read by nobody. Act only with the botctl commands named below.)\nYou are {me}. Members: {}.\n{who}\n",
        g.name,
        members.iter().map(|m| bot_name(app, m)).collect::<Vec<_>>().join(", "),
    );
    // In a VectoCode project's team chat the Builder builds with `botctl code` and the Lead hands the work to the Builder.
    if let Some(note) = super::code::team_chat_note(app, &g.id, bot_id) {
        s += &format!("{note}\n");
    }
    s += &if asked.is_empty() { "Nobody else was asked in this turn.\n".to_string() } else { format!("Also asked in this turn: {}.\n", asked.join(", ")) };
    if !pins.is_empty() {
        s += "Pinned:\n";
        for m in &pins {
            s += &(line(m) + "\n");
        }
    }
    let recent: Vec<&GMsg> = recent.iter().filter(|m| !m.pinned).collect();
    if !recent.is_empty() {
        s += "Last messages:\n";
        for m in recent {
            s += &(line(m) + "\n");
        }
    }
    if let Some(t) = trigger {
        s += &format!("New message from {}: \"{}\"\n", author_label(app, &t.author), clip_chars(&t.full_text, 1000));
    }
    let bin = botctl(app);
    s + &format!(
        "Write like a text message: {WORDS} words and {CHARS} characters at most; the server cuts the rest (the full text stays behind \"Read more\"). Put long work in a file.\n\
If the owner gave you a job, post \"On it\" once with say, do the work, then post one line with the result and the file name.\n\
Commands (run exactly one of these first; a job may add one more say):\n\
  {bin} group say \"{}\" --text \"...\"{}\n\
  {bin} group pass \"{}\"{}\n\
  {bin} group react \"{}\" --emoji \"...\"",
        g.name,
        " [--tag \"<Bot>\"]  (hands the work to that Bot and wakes it; a turn has a limited number of handoffs)",
        g.name,
        if role == "tagged" { "  (nothing is shown)" } else { "  (a quiet \"nothing to add\" line is shown)" },
        g.name,
    )
}

fn clip_chars(s: &str, n: usize) -> String {
    let s = one_line(s);
    if s.chars().count() <= n { s } else { format!("{}...", s.chars().take(n.saturating_sub(3)).collect::<String>().trim_end()) }
}

/// Queues a quiet run (role "group") for a Bot and remembers which chat, turn and role it belongs to.
fn queue_run(app: &Arc<App>, g: &Group, turn: &Turn, bot_id: &str, role: &str, trigger_id: i64) -> Option<i64> {
    app.db.bot(bot_id)?;
    // A spoken turn: the Bot answers from a short card first; its run message is recorded but not started (see groups_voice.rs).
    if voice::applies(app, turn, bot_id) {
        let m = app.db.add_message(bot_id, "group", "(a spoken turn)", None, false, Some("done"));
        app.db.with(|c| {
            c.execute("INSERT INTO group_runs (message_id, group_id, turn_id, bot_id, role, trigger_id, done) VALUES (?, ?, ?, ?, ?, ?, 0)", params![m.id, g.id, turn.id, bot_id, role, trigger_id]).ok()
        });
        voice::start(app, g.clone(), turn.clone(), bot_id.to_string(), role.to_string(), trigger_id, m.id);
        return Some(m.id);
    }
    let text = run_text(app, g, turn, bot_id, role, trigger_id);
    let m = app.db.add_message(bot_id, "group", &text, None, false, Some("queued"));
    app.db.with(|c| {
        c.execute("INSERT INTO group_runs (message_id, group_id, turn_id, bot_id, role, trigger_id, done) VALUES (?, ?, ?, ?, ?, ?, 0)", params![m.id, g.id, turn.id, bot_id, role, trigger_id]).ok()
    });
    app.push_message(&m);
    app.enqueue(m.clone());
    Some(m.id)
}

/// The turn's next run: the tagged Bot first, then the next named Bot (or the lead). Nothing more after the turn's limit (see turn_limit).
fn advance(app: &Arc<App>, turn_id: i64) {
    loop {
        let Some((turn, g)) = app.db.with(|c| get_turn(c, turn_id).and_then(|t| get_group(c, &t.group_id).map(|g| (t, g)))) else { return };
        if turn.state != "open" || g.status != "active" {
            return;
        }
        if turn.bot_msgs >= turn_limit(app, &turn) {
            end_turn(app, &turn, "done");
            return;
        }
        let ran: Vec<(String, String)> = app.db.with(|c| {
            let Ok(mut s) = c.prepare("SELECT bot_id, role FROM group_runs WHERE turn_id = ?") else { return vec![] };
            s.query_map([turn.id], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()).unwrap_or_default()
        });
        // A pending handoff (a tag whose Bot has not started) comes first, then the next named Bot (or the lead).
        let pending: Option<(i64, String, i64)> = app.db.with(|c| c.query_row("SELECT id, bot_id, message_id FROM group_tags WHERE turn_id = ? AND started = 0 ORDER BY id LIMIT 1", [turn.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().ok().flatten());
        let tag_row = pending.as_ref().map(|p| p.0);
        let next: Option<(String, &str, i64)> = match pending {
            Some((_, b, m)) => Some((b, "tagged", m)),
            None => turn
                .woken
                .iter()
                .find(|b| !ran.iter().any(|(rb, rr)| rb == *b && rr != "tagged"))
                .map(|b| (b.clone(), if turn.named == 0 { "lead" } else { "named" }, turn.owner_message_id)),
        };
        let Some((bot, role, trigger)) = next else {
            // Nothing left to start: the turn is over once every run has answered.
            let open: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM group_runs WHERE turn_id = ? AND done = 0", [turn.id], |r| r.get(0)).unwrap_or(0));
            if open == 0 {
                end_turn(app, &turn, "done");
            }
            return;
        };
        if let Some(id) = tag_row {
            // Claim the handoff in one step, so two advances at once cannot start the same Bot twice.
            let won = app.db.with(|c| c.execute("UPDATE group_tags SET started = 1 WHERE id = ? AND started = 0", [id]).unwrap_or(0));
            if won == 0 {
                return advance(app, turn.id);
            }
        }
        if queue_run(app, &g, &turn, &bot, role, trigger).is_some() {
            return;
        }
        // The Bot is gone: it counts as having run, and the turn goes on.
        app.db.with(|c| c.execute("INSERT OR IGNORE INTO group_runs (message_id, group_id, turn_id, bot_id, role, trigger_id, done) VALUES (-?, ?, ?, ?, ?, ?, 1)", params![now(), g.id, turn.id, bot, role, trigger]).ok());
    }
}

fn end_turn(app: &App, turn: &Turn, state: &str) {
    app.db.with(|c| c.execute("UPDATE group_turns SET state = ? WHERE id = ? AND state = 'open'", params![state, turn.id]).ok());
}

/// `active` becomes `paused`, once. For the cap the owner gets one item on Today.
fn pause_group(app: &App, group_id: &str, reason: &str) -> bool {
    // In auto mode the stop is a limit from the Limits page, not the old daily cap.
    let reason = if reason == "cap" && super::settings::auto_mode(app) { "limit" } else { reason };
    let n = app.db.with(|c| c.execute("UPDATE group_chats SET status = 'paused', stop_reason = ?, updated_at = ? WHERE id = ? AND status = 'active'", params![reason, now(), group_id]).unwrap_or(0));
    if n == 0 {
        return false;
    }
    app.db.with(|c| c.execute("UPDATE group_turns SET state = 'stopped' WHERE group_id = ? AND state = 'open'", [group_id]).ok());
    burst::abort_group(app, group_id, "paused");
    let Some(g) = app.db.with(|c| get_group(c, group_id)) else { return true };
    let line = if reason == "limit" {
        let title = format!("The group chat \"{}\" paused: a limit was reached", g.name);
        if let Some(id) = waiting::add_alert(app, &title, "Raise the limit on the Limits page (Costs). The chat starts again by itself.") {
            app.db.with(|c| c.execute("UPDATE group_chats SET alert_id = ? WHERE id = ?", params![id, group_id]).ok());
        }
        format!("Group chat {} paused: a limit was reached", g.name)
    } else if reason == "cap" {
        let title = format!("The group chat \"{}\" reached its {} daily cap", g.name, usage::money(g.cap));
        if let Some(id) = waiting::add_alert(app, &title, "Raise the daily cap on the group chat, or resume it tomorrow.") {
            app.db.with(|c| c.execute("UPDATE group_chats SET alert_id = ? WHERE id = ?", params![id, group_id]).ok());
        }
        format!("Group chat {} paused: it reached its {} daily cap", g.name, usage::money(g.cap))
    } else {
        format!("Group chat {} paused by the owner", g.name)
    };
    let said = match reason {
        "limit" => "Paused: a limit was reached. Raise it on the Limits page (Costs).",
        "cap" => "Paused: the daily cap was reached.",
        _ => "Paused.",
    };
    insert_message(app, group_id, None, said, said, false, "system", None, None);
    activity::log(app, Some(&g.lead), "control", &line, None, Some(group_id));
    true
}

/// A limit was raised or removed: chats it paused start again when nothing holds them now.
pub(crate) fn release_limited(app: &App) {
    let ids: Vec<String> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id FROM group_chats WHERE status = 'paused' AND stop_reason = 'limit'") else { return vec![] };
        s.query_map([], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for id in ids {
        let Some(g) = app.db.with(|c| get_group(c, &id)) else { continue };
        if capped(app, &g) {
            continue;
        }
        app.db.with(|c| c.execute("UPDATE group_chats SET status = 'active', stop_reason = '', updated_at = ? WHERE id = ? AND status = 'paused'", params![now(), id]).ok());
        close_alert(app, &g);
        changed(app, &id);
    }
}

/// Takes the chat's alert off Today (the owner resumed or archived the chat).
fn close_alert(app: &App, g: &Group) {
    let Some(id) = g.alert_id else { return };
    let n = app.db.with(|c| c.execute("UPDATE waiting SET status = 'done', closed_at = ?, outcome = 'group resumed' WHERE id = ? AND status IN ('open', 'parked')", params![now(), id]).unwrap_or(0));
    app.db.with(|c| c.execute("UPDATE group_chats SET alert_id = NULL WHERE id = ?", [&g.id]).ok());
    if n > 0 {
        app.send(json!({ "type": "waiting" }));
    }
}

fn paused_sentence(g: &Group) -> String {
    match g.stop_reason.as_str() {
        "cap" => "This group chat is paused: it reached its daily cap. The owner was asked.".into(),
        "limit" => "This group chat is paused: a limit was reached. Raise it on the Limits page (Costs).".into(),
        _ => "This group chat is paused: the owner paused it.".into(),
    }
}

// ---------------------------------------------------------------------------
// Owner API
// ---------------------------------------------------------------------------

fn load(app: &App, id: &str) -> Result<Group, ApiError> {
    app.db.with(|c| get_group(c, id)).ok_or_else(|| not_found("Group chat"))
}

fn unread_of(c: &Connection, g: &Group) -> i64 {
    c.query_row("SELECT COUNT(*) FROM group_messages WHERE group_id = ? AND id > ? AND author_bot IS NOT NULL AND kind IN ('say', 'pass')", params![g.id, g.read_upto], |r| r.get(0)).unwrap_or(0)
}

fn summary_json(app: &App, g: &Group) -> Value {
    let (members, unread) = app.db.with(|c| (member_ids(c, &g.id), unread_of(c, g)));
    let last: String = app.db.with(|c| c.query_row("SELECT text FROM group_messages WHERE group_id = ? AND kind IN ('say', 'pass') ORDER BY id DESC LIMIT 1", [&g.id], |r| r.get(0)).unwrap_or_default());
    json!({
        "id": g.id, "name": g.name, "leadId": g.lead, "leadName": bot_name(app, &g.lead), "members": members,
        "status": g.status, "stopReason": g.stop_reason, "spentTodayUsd": spent_now(g), "capUsd": g.cap,
        "unread": unread, "updatedAt": g.updated, "lastText": last,
        "burstActive": app.db.with(|c| burst::active_burst(c, &g.id).is_some()),
    })
}

/// A summary that a newer summary has replaced is not offered for pinning again.
fn newest_summary(app: &App, m: &GMsg) -> bool {
    app.db.with(|c| c.query_row("SELECT NOT EXISTS (SELECT 1 FROM group_messages WHERE group_id = (SELECT group_id FROM group_messages WHERE id = ?1) AND summary = 1 AND id > ?1)", [m.id], |r| r.get(0)).unwrap_or(true))
}

/// An emoji on a group chat message, the same shape as a 1:1 message's reactions: `[{ emoji, by: ["you" | botId] }]`, in the
/// order the emoji first appeared. Sent only when there are some.
fn reactions_of(app: &App, mid: i64) -> Vec<Value> {
    let rows: Vec<(String, String)> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT emoji, who FROM group_reactions WHERE message_id = ? ORDER BY rowid") else { return vec![] };
        s.query_map([mid], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for (e, w) in rows {
        match out.iter_mut().find(|(x, _)| *x == e) {
            Some((_, by)) => by.push(w),
            None => out.push((e, vec![w])),
        }
    }
    out.into_iter().map(|(emoji, by)| json!({ "emoji": emoji, "by": by })).collect()
}

/// `PUT /api/groups/{id}/messages/{mid}/reactions { emoji }`: you react (a second press takes it back). Same emoji rules as 1:1.
async fn owner_react_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((id, mid)): Path<(String, i64)>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    load(&app, &id)?;
    let emoji = v["emoji"].as_str().map(str::trim).unwrap_or("");
    if emoji.is_empty() || emoji.chars().count() > 8 || emoji.is_ascii() || emoji.chars().any(|c| c.is_alphanumeric() || c.is_whitespace()) {
        return Err(bad("Pick an emoji"));
    }
    let in_group: bool = app.db.with(|c| c.query_row("SELECT 1 FROM group_messages WHERE id = ? AND group_id = ? AND kind IN ('say', 'pass')", params![mid, id], |_| Ok(true)).unwrap_or(false));
    if !in_group {
        return Err(not_found("Message"));
    }
    let on = !app.db.with(|c| c.query_row("SELECT 1 FROM group_reactions WHERE message_id = ? AND emoji = ? AND who = 'you'", params![mid, emoji], |_| Ok(true)).unwrap_or(false));
    let ok = app.db.with(|c| {
        if on {
            let kinds: i64 = c.query_row("SELECT COUNT(DISTINCT emoji) FROM group_reactions WHERE message_id = ? AND emoji != ?", params![mid, emoji], |r| r.get(0)).unwrap_or(0);
            if kinds >= 8 {
                return false;
            }
            c.execute("INSERT OR IGNORE INTO group_reactions (message_id, emoji, who, created_at) VALUES (?, ?, 'you', ?)", params![mid, emoji, now()]).ok();
        } else {
            c.execute("DELETE FROM group_reactions WHERE message_id = ? AND emoji = ? AND who = 'you'", params![mid, emoji]).ok();
        }
        true
    });
    if !ok {
        return Err(bad("That message already has plenty of emoji"));
    }
    changed(&app, &id);
    Ok(Json(json!({ "ok": true, "messageId": mid, "reactions": reactions_of(&app, mid) })))
}

fn msg_json(app: &App, m: &GMsg) -> Value {
    let mut v = json!({
        "id": m.id, "authorId": m.author, "authorName": m.author.as_ref().map(|b| bot_name(app, b)),
        "text": m.text, "fullText": m.full_text, "clipped": m.clipped, "kind": m.kind,
        "tagId": m.tag, "tagName": m.tag.as_ref().map(|b| bot_name(app, b)), "turnId": m.turn_id, "pinned": m.pinned, "createdAt": m.at,
        "burstId": m.burst_id, "summary": m.summary, "pinProposed": m.summary && !m.pinned && newest_summary(app, m),
    });
    if m.kind == "say" || m.kind == "pass" {
        let r = reactions_of(app, m.id);
        if !r.is_empty() {
            v["reactions"] = json!(r);
        }
    }
    v
}

fn detail_json(app: &App, g: &Group) -> Value {
    let (messages, pins, members) = app.db.with(|c| {
        let mut ms = msgs_where(c, "WHERE group_id = ? ORDER BY id DESC LIMIT ?", params![g.id, SHOWN]);
        ms.reverse();
        (ms, msgs_where(c, "WHERE group_id = ? AND pinned = 1 ORDER BY id", [&g.id]), member_ids(c, &g.id))
    });
    let mut v = summary_json(app, g);
    v["memberList"] = json!(members.iter().map(|id| json!({ "id": id, "name": bot_name(app, id) })).collect::<Vec<_>>());
    v["messages"] = json!(messages.iter().map(|m| msg_json(app, m)).collect::<Vec<_>>());
    v["pins"] = json!(pins.iter().map(|m| msg_json(app, m)).collect::<Vec<_>>());
    v["burst"] = burst::latest_json(app, &g.id);
    v
}

async fn list_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    // `?archived=1` lists the archived ones (the "Archived" fold), so they can be brought back or deleted.
    let want = if q.get("archived").is_some_and(|v| v == "1") { "archived" } else { "active" };
    let gs: Vec<Group> = app.db.with(|c| {
        let Ok(mut s) = c.prepare(&format!("SELECT id FROM group_chats WHERE {} ORDER BY updated_at DESC, rowid DESC", if want == "archived" { "status = 'archived'" } else { "status != 'archived'" })) else { return vec![] };
        let ids: Vec<String> = s.query_map([], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default();
        ids.into_iter().filter_map(|id| get_group(c, &id)).collect()
    });
    Ok(Json(json!(gs.iter().map(|g| summary_json(&app, g)).collect::<Vec<_>>())))
}

async fn get_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let g = load(&app, &id)?;
    let v = detail_json(&app, &g);
    // The owner has now seen everything.
    app.db.with(|c| c.execute("UPDATE group_chats SET read_upto = (SELECT coalesce(max(id), 0) FROM group_messages WHERE group_id = ?1) WHERE id = ?1", [&id]).ok());
    Ok(Json(v))
}

fn name_taken(c: &Connection, name: &str, except: Option<&str>) -> bool {
    c.query_row("SELECT 1 FROM group_chats WHERE lower(name) = lower(?) AND status != 'archived' AND id != ?", params![name, except.unwrap_or("")], |_| Ok(())).optional().ok().flatten().is_some()
}

fn cap_of(v: &Value) -> Result<f64, ApiError> {
    let x = v.as_f64().ok_or_else(|| bad("The daily cap must be a number."))?;
    if !x.is_finite() || x <= 0.0 || x > CAP_MAX {
        return Err(bad("The daily cap must be more than 0 and at most 1000 dollars."));
    }
    Ok(x)
}

async fn create_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    remember(&app);
    let name = text_of(&v, "name");
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(bad("A group chat needs a name of 1 to 60 characters."));
    }
    let members = members_from(&app, &v["members"])?;
    if members.len() < MEMBERS_MIN || members.len() > MEMBERS_MAX {
        return Err(bad("A group chat has 2 to 6 Bots."));
    }
    let lead = match v["lead"].as_str().filter(|s| !s.trim().is_empty()) {
        Some(k) => find_bot(&app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?.id,
        None => return Err(bad("A group chat needs a lead.")),
    };
    if !members.contains(&lead) {
        return Err(bad("The lead must be one of the group chat's Bots."));
    }
    let cap = match v.get("cap") {
        None | Some(Value::Null) => DEFAULT_CAP,
        Some(x) => cap_of(x)?,
    };
    let id = create_chat(&app, &name, &members, &lead, cap)?;
    Ok(Json(detail_json(&app, &load(&app, &id)?)))
}

/// Makes a group chat with the same rules as the create route (2 to 6 Bots, the lead is one of them, a name nobody uses).
/// For modules that make a team chat for the person (VectoCode). Returns the new chat's id.
pub fn create_chat(app: &App, name: &str, members: &[String], lead: &str, cap: f64) -> Result<String, ApiError> {
    if members.len() < MEMBERS_MIN || members.len() > MEMBERS_MAX {
        return Err(bad("A group chat has 2 to 6 Bots."));
    }
    if !members.iter().any(|m| m == lead) {
        return Err(bad("The lead must be one of the group chat's Bots."));
    }
    let id = crate::short_id();
    let at = now();
    app.db.with(|c| {
        if name_taken(c, name, None) {
            return Err(conflict(format!("There is already a group chat named {name}.")));
        }
        c.execute(
            "INSERT INTO group_chats (id, name, lead_bot, daily_cap_usd, spent_today_usd, spent_day, status, stop_reason, created_at, updated_at) VALUES (?, ?, ?, ?, 0, '', 'active', '', ?, ?)",
            params![id, name, lead, cap, at, at],
        )
        .ok();
        for m in members {
            c.execute("INSERT OR IGNORE INTO group_members (group_id, bot_id) VALUES (?, ?)", params![id, m]).ok();
        }
        Ok(())
    })?;
    changed(app, &id);
    Ok(id)
}

async fn patch_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let g = load(&app, &id)?;
    let name = match v.get("name") {
        Some(_) => {
            let n = text_of(&v, "name");
            if n.is_empty() || n.chars().count() > NAME_MAX {
                return Err(bad("A group chat needs a name of 1 to 60 characters."));
            }
            Some(n)
        }
        None => None,
    };
    let lead = match v.get("lead").filter(|l| !l.is_null()) {
        Some(l) => {
            let k = l.as_str().unwrap_or("");
            let b = find_bot(&app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?;
            if !app.db.with(|c| member_ids(c, &g.id)).contains(&b.id) {
                return Err(bad("The lead must be one of the group chat's Bots."));
            }
            Some(b.id)
        }
        None => None,
    };
    let cap = match v.get("cap") {
        None | Some(Value::Null) => None,
        Some(x) => Some(cap_of(x)?),
    };
    let status = match v["status"].as_str() {
        None => None,
        Some("archived") => Some("archived"),
        Some("active") if g.status == "archived" => Some("active"),
        Some("active") => None,
        Some(_) => return Err(bad("The status is archived or active.")),
    };
    let taken = name.as_ref().is_some_and(|n| app.db.with(|c| name_taken(c, n, Some(&id))));
    if taken {
        return Err(conflict(format!("There is already a group chat named {}.", name.unwrap_or_default())));
    }
    // Bringing one back must not give two group chats the same name.
    if status == Some("active") && app.db.with(|c| name_taken(c, &g.name, Some(&id))) {
        return Err(conflict(format!("There is already a group chat named {}. Rename or delete the other one first.", g.name)));
    }
    app.db.with(|c| {
        if let Some(n) = &name {
            c.execute("UPDATE group_chats SET name = ? WHERE id = ?", params![n, id]).ok();
        }
        if let Some(l) = &lead {
            c.execute("UPDATE group_chats SET lead_bot = ? WHERE id = ?", params![l, id]).ok();
        }
        if let Some(x) = cap {
            c.execute("UPDATE group_chats SET daily_cap_usd = ? WHERE id = ?", params![x, id]).ok();
            c.execute("UPDATE limit_rows SET amount = ? WHERE kind = 'group' AND id = ?", params![x, id]).ok(); // one number, two places to type it
        }
        if let Some(s) = status {
            c.execute("UPDATE group_chats SET status = ?, stop_reason = '' WHERE id = ?", params![s, id]).ok();
            if s == "archived" {
                c.execute("UPDATE group_turns SET state = 'stopped' WHERE group_id = ? AND state = 'open'", [&id]).ok();
            }
        }
    });
    if status == Some("archived") {
        burst::abort_group(&app, &id, "archived");
        close_alert(&app, &g);
    }
    changed(&app, &id);
    Ok(Json(detail_json(&app, &load(&app, &id)?)))
}

/// Delete a group chat for good (the app asks first). Its messages go with it; what the Bots saved
/// in memory, the Library and Costs are not touched.
async fn delete_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let g = load(&app, &id)?;
    burst::abort_group(&app, &id, "deleted");
    close_alert(&app, &g);
    app.db.with(|c| {
        for t in ["group_messages", "group_turns", "group_runs", "group_bursts", "group_members"] {
            c.execute(&format!("DELETE FROM {t} WHERE group_id = ?"), [&id]).ok();
        }
        c.execute("DELETE FROM group_chats WHERE id = ?", [&id]).ok();
    });
    app.send(json!({ "type": "group", "groupId": id, "deleted": true }));
    Ok(Json(json!({ "ok": true })))
}

/// The members the owner named: the tapped faces (`to`) and "@Name" in the text, in that order, no repeats.
fn named_bots(app: &App, g: &Group, v: &Value, text: &str) -> Result<Vec<String>, ApiError> {
    let members = app.db.with(|c| member_ids(c, &g.id));
    let mut out: Vec<String> = Vec::new();
    if let Some(list) = v.get("to").filter(|t| !t.is_null()) {
        let keys: Vec<Value> = match list {
            Value::Array(a) => a.clone(),
            other => vec![other.clone()],
        };
        for k in keys.iter().filter_map(|k| k.as_str()) {
            let b = find_bot(app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?;
            if !members.contains(&b.id) {
                return Err(bad(format!("{} is not in this group chat.", b.name)));
            }
            if !out.contains(&b.id) {
                out.push(b.id);
            }
        }
    }
    // "@Scout" in the text, for members only.
    let lower = text.to_lowercase();
    let mut found: Vec<(usize, String)> = Vec::new();
    for id in &members {
        let name = bot_name(app, id).to_lowercase();
        let needle = format!("@{name}");
        let mut from = 0;
        while let Some(p) = lower[from..].find(&needle) {
            let at = from + p;
            let after = lower[at + needle.len()..].chars().next();
            if after.is_none_or(|c| !c.is_alphanumeric()) {
                found.push((at, id.clone()));
                break;
            }
            from = at + needle.len();
        }
    }
    found.sort();
    for (_, id) in found {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    if out.len() > NAMED_MAX {
        return Err(bad(&format!("Name {NAMED_MAX} Bots at most.")));
    }
    Ok(out)
}

/// "@all" as a word in the owner's own text: the message is for every member, and each is asked for a short take.
fn mentions_all(text: &str) -> bool {
    let lower = text.to_lowercase();
    let mut from = 0;
    while let Some(p) = lower[from..].find("@all") {
        let at = from + p;
        let before = lower[..at].chars().next_back();
        let after = lower[at + 4..].chars().next();
        if before.is_none_or(|c| !c.is_alphanumeric()) && after.is_none_or(|c| !c.is_alphanumeric() && c != '-' && c != '_') {
            return true;
        }
        from = at + 4;
    }
    false
}

/// The lead Bot of a group chat (the owner of its attached files).
pub fn lead_of(app: &App, id: &str) -> Option<String> {
    app.db.with(|c| get_group(c, id)).map(|g| g.lead)
}

/// For VectoCode (code_env): the person's message into a project's team chat, as if typed there.
pub fn vc_say(app: &Arc<App>, group_id: &str, text: &str) -> Result<(), ApiError> {
    owner_message(app, group_id, &json!({ "text": text })).map(|_| ())
}

/// Posts a concise plain-English summary card into a group chat without waking every Bot on turn loop.
pub fn post_system_note(app: &App, group_id: &str, text: &str) {
    let (short, clipped) = clip_say(text);
    insert_message(app, group_id, None, &short, text, clipped, "system", None, None);
}

/// For VectoCode (code_env): stops every Bot of the group chat and pauses the chat.
pub fn vc_stop_all(app: &App, group_id: &str) {
    for b in app.db.with(|c| member_ids(c, group_id)) {
        app.stop(&b);
    }
    pause_group(app, group_id, "owner");
}

/// For VectoCode (code_env): the Bots of a group chat.
pub fn vc_members(app: &App, group_id: &str) -> Vec<String> {
    app.db.with(|c| member_ids(c, group_id))
}

async fn message_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    owner_message(&app, &id, &v).map(Json)
}

fn owner_message(app: &Arc<App>, id: &str, v: &Value) -> Result<Value, ApiError> {
    remember(app);
    let mut g = load(app, id)?;
    // The cap is checked before the owner's message starts anything.
    if g.status == "active" && capped(app, &g) {
        pause_group(app, &g.id, "cap");
        g = load(app, id)?;
    }
    match g.status.as_str() {
        "active" => {}
        "paused" => return Err(conflict(paused_sentence(&g))),
        _ => return Err(conflict("This group chat is archived.")),
    }
    let text = v["text"].as_str().map(|s| s.trim().to_string()).unwrap_or_default();
    let attached = super::files::attached_text(app, "group", id, v)?;
    if text.is_empty() && attached.is_empty() {
        return Err(bad("Write your message."));
    }
    if text.chars().count() > OWNER_TEXT_MAX {
        return Err(bad("The message is too long. Keep it to 2000 characters or fewer."));
    }
    // "@all hash this out" opens a burst, like the button (the typed words decide; a burst takes no files).
    let own = super::files::without_reply_quotes(&text); // the owner's own words: a quoted Bot sentence never names a Bot or opens a burst
    if burst::wants_burst(&own) && named_bots(app, &g, v, &own).is_ok_and(|n| n.is_empty()) {
        if !attached.is_empty() {
            return Err(bad("Send the files in a normal message first, then start the discussion."));
        }
        return burst::open(app, &g.id, &text, None);
    }
    let text = super::files::with_attached(&text, &attached);
    // The owner speaking ends a burst that is still going (no summary): the owner directs now.
    burst::end_for_owner(app, &g.id);
    let mut named = named_bots(app, &g, v, &own)?;
    // A spoken turn calls a Bot by name instead of typing "@": it counts the same, and never approves open cards.
    if v["voice"].as_bool() == Some(true) {
        let mems = app.db.with(|c| member_ids(c, &g.id));
        let has_open = mems.iter().any(|mid| super::voice_v2::open_approval_card(app, mid).is_some());
        if super::voice_v2::state::is_approval_attempt(&own, has_open) {
            return Err(bad("Approvals only work on the card in chat. Please tap Approve or Deny on screen."));
        }
    }
    if named.is_empty() && v["voice"].as_bool() == Some(true) && attached.is_empty() {
        named = voice::spoken_names(app, &g, &own);
    }
    // "@all" names every member (a typed "@Name" or a tapped face adds nothing more). Nobody tagged: the lead answers, as before.
    if mentions_all(&own) {
        named = app.db.with(|c| member_ids(c, &g.id));
    }
    let woken = if named.is_empty() { vec![g.lead.clone()] } else { named.clone() };
    // A new message from the owner ends the turn before it: nothing of the old turn starts any more.
    app.db.with(|c| c.execute("UPDATE group_turns SET state = 'stopped' WHERE group_id = ? AND state = 'open'", [&g.id]).ok());
    let mid = insert_message(app, &g.id, None, &text, &text, false, "say", None, None);
    let turn_id = app.db.with(|c| {
        c.execute(
            "INSERT INTO group_turns (group_id, owner_message_id, woken, named, bot_msgs, state) VALUES (?, ?, ?, ?, 0, 'open')",
            params![g.id, mid, serde_json::to_string(&woken).unwrap_or_else(|_| "[]".into()), named.len() as i64],
        )
        .ok();
        let tid = c.last_insert_rowid();
        c.execute("UPDATE group_messages SET turn_id = ? WHERE id = ?", params![tid, mid]).ok();
        tid
    });
    // A turn the owner spoke is answered by the quick voice reply (see groups_voice.rs); the page says so, and only then.
    if v["voice"].as_bool() == Some(true) && attached.is_empty() {
        voice::mark_turn(turn_id);
    }
    advance(app, turn_id);
    Ok(json!({ "messageId": mid, "turnId": turn_id, "woken": woken }))
}

async fn pin_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    pin(&app, &id, &v).map(Json)
}

fn pin(app: &App, id: &str, v: &Value) -> Result<Value, ApiError> {
    let g = load(app, id)?;
    let mid = v["message_id"].as_i64().or_else(|| v["messageId"].as_i64()).ok_or_else(|| bad("message_id is required."))?;
    let on = v["pinned"].as_bool().ok_or_else(|| bad("pinned must be true or false."))?;
    let res = app.db.with(|c| {
        let Some(m) = get_msg(c, mid) else { return Err(not_found("Message")) };
        if c.query_row("SELECT 1 FROM group_messages WHERE id = ? AND group_id = ?", params![mid, g.id], |_| Ok(())).optional().ok().flatten().is_none() {
            return Err(not_found("Message"));
        }
        if m.kind == "react" {
            return Err(bad("A reaction cannot be pinned."));
        }
        if on && !m.pinned {
            let n: i64 = c.query_row("SELECT COUNT(*) FROM group_messages WHERE group_id = ? AND pinned = 1", [&g.id], |r| r.get(0)).unwrap_or(0);
            if n >= PINS_MAX {
                return Err(conflict("5 pins at most. Unpin one first."));
            }
        }
        c.execute("UPDATE group_messages SET pinned = ? WHERE id = ?", params![on as i64, mid]).ok();
        Ok(c.query_row("SELECT COUNT(*) FROM group_messages WHERE group_id = ? AND pinned = 1", [&g.id], |r| r.get::<_, i64>(0)).unwrap_or(0))
    });
    let pins = res?;
    changed(app, &g.id);
    Ok(json!({ "messageId": mid, "pinned": on, "pins": pins }))
}

async fn stop_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let g = load(&app, &id)?;
    if g.status != "active" {
        return Err(conflict("This group chat is not running."));
    }
    pause_group(&app, &id, "owner");
    Ok(Json(detail_json(&app, &load(&app, &id)?)))
}

async fn resume_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let g = load(&app, &id)?;
    if g.status != "paused" {
        return Err(conflict("This group chat is not paused."));
    }
    if capped(&app, &g) {
        return Err(conflict("The daily cap is used up. Raise the cap to continue."));
    }
    app.db.with(|c| c.execute("UPDATE group_chats SET status = 'active', stop_reason = '', updated_at = ? WHERE id = ? AND status = 'paused'", params![now(), id]).ok());
    close_alert(&app, &g);
    insert_message(&app, &id, None, "Resumed.", "Resumed.", false, "system", None, None);
    Ok(Json(detail_json(&app, &load(&app, &id)?)))
}

// ---------------------------------------------------------------------------
// Bot API (`botctl group ...`)
// ---------------------------------------------------------------------------

fn from_id(v: &Value) -> Result<String, ApiError> {
    v["from"].as_str().map(String::from).ok_or_else(|| bad("Unknown Bot (BOT_ID)"))
}

/// The one check every Bot command makes: the caller is working right now on a group run, of the chat named, and is
/// a member of an active chat. Returns the chat, the turn and the run (with its message id).
fn acting(app: &App, bot_id: &str, key: &str) -> Result<(Group, Turn, GRun, i64), ApiError> {
    let denied = || forbidden("Only a Bot that is working on a group chat message can do this.");
    let Some((mid, role)) = app.current_task(bot_id) else { return Err(denied()) };
    if role != "group" {
        return Err(denied());
    }
    acting_at(app, bot_id, mid, key)
}

/// The same check for a run named by its message id (a spoken turn answered by the quick voice reply has no harness task).
fn acting_at(app: &App, bot_id: &str, mid: i64, key: &str) -> Result<(Group, Turn, GRun, i64), ApiError> {
    let denied = || forbidden("Only a Bot that is working on a group chat message can do this.");
    let run = run_of(app, mid).filter(|r| r.bot_id == bot_id).ok_or_else(denied)?;
    let (g, turn) = app.db.with(|c| get_group(c, &run.group_id).and_then(|g| get_turn(c, run.turn_id).map(|t| (g, t)))).ok_or_else(denied)?;
    let key = key.trim();
    if !(g.id == key || g.name.eq_ignore_ascii_case(key)) {
        return Err(forbidden(format!("You are working on the group chat \"{}\", not \"{key}\".", g.name)));
    }
    if !app.db.with(|c| member_ids(c, &g.id)).iter().any(|m| m == bot_id) {
        return Err(forbidden("You are not a member of this group chat."));
    }
    match g.status.as_str() {
        "active" => {}
        "paused" => return Err(conflict(paused_sentence(&g))),
        _ => return Err(conflict("This group chat is archived.")),
    }
    Ok((g, turn, run, mid))
}

/// The Bot's real posts in the turn (acknowledgements and late posts do not count here).
fn says_by(c: &Connection, turn_id: i64, bot: &str) -> i64 {
    c.query_row("SELECT COUNT(*) FROM group_messages WHERE turn_id = ? AND author_bot = ? AND kind = 'say' AND slot = 0", params![turn_id, bot], |r| r.get(0)).unwrap_or(0)
}

/// (real posts, acknowledgements, late posts) of one Bot in one turn.
fn says_split(c: &Connection, turn_id: i64, bot: &str) -> (i64, i64, i64) {
    let n = |slot: i64| c.query_row("SELECT COUNT(*) FROM group_messages WHERE turn_id = ? AND author_bot = ? AND kind = 'say' AND slot = ?", params![turn_id, bot, slot], |r| r.get(0)).unwrap_or(0);
    (n(0), n(1), n(2))
}

async fn say_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    bot_say(&app, &v)
}

fn bot_say(app: &Arc<App>, v: &Value) -> Result<String, ApiError> {
    bot_say_at(app, v, None, true)
}

/// `at`: the run's message id when the words come from the quick voice reply instead of a Bot's own command; `finish`: false keeps the run open
/// (a job's "On it", the result still to come).
fn bot_say_at(app: &Arc<App>, v: &Value, at: Option<i64>, finish: bool) -> Result<String, ApiError> {
    remember(app);
    let from = from_id(v)?;
    if at.is_none() && burst::in_burst_run(app, &from) {
        return burst::say(app, &from, v);
    }
    let key = v["group"].as_str().unwrap_or("");
    let (g, turn, run, mid) = match at {
        Some(m) => acting_at(app, &from, m, key)?,
        None => acting(app, &from, key)?,
    };
    let full = text_of(v, "text");
    if full.is_empty() {
        return Err(bad("--text is required."));
    }
    let (shown, clipped) = clip_say(&full);
    let tag_key = v["tag"].as_str().map(str::trim).filter(|t| !t.is_empty());
    let tag = match tag_key {
        None => None,
        Some(k) => {
            let b = find_bot(app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?;
            if b.id == from {
                return Err(bad("You cannot tag yourself."));
            }
            if !app.db.with(|c| member_ids(c, &g.id)).contains(&b.id) {
                return Err(bad(format!("{} is not in this group chat.", b.name)));
            }
            Some(b.id)
        }
    };
    // Every check and write in one db step, so two simultaneous commands cannot both pass.
    // A short acknowledgement ("On it") is free: it is not counted toward the turn and does not use the Bot's own posts.
    // A result that would have been refused (the turn is over, or the Bot already posted) is never dropped: it is shown as a late post
    // (not counted, no tag, at most 3 per Bot per turn) and the Bot is told so.
    let ack = tag.is_none() && is_ack(&full);
    let limit_now = turn_limit(app, &turn);
    let handoff_limit_now = handoff_limit(app);
    let res: Result<(i64, i64, bool), ApiError> = app.db.with(|c| {
        let Some(t) = get_turn(c, turn.id) else { return Err(conflict("This turn is over.")) };
        let (real, acks, lates) = says_split(c, t.id, &from);
        if ack && acks >= 2 {
            return Err(conflict("You already acknowledged twice in this turn. Post your result."));
        }
        let own_cap = 1;
        let turn_closed = t.state != "open" || t.bot_msgs >= limit_now;
        let late = !ack && (real >= own_cap || (real == 0 && turn_closed));
        if late && lates >= 3.max(handoff_limit_now) {
            return Err(conflict("You already posted three late messages in this turn."));
        }
        // An extra line while the turn is still open keeps the usual tag rules (below); once the turn is over a tag cannot start anyone.
        if late && tag.is_some() && turn_closed {
            return Err(conflict("This turn is over, so a tag cannot start anyone. Post the same message again without --tag; it will be shown."));
        }
        let counted = !ack && !late && real == 0;
        let after = t.bot_msgs + counted as i64;
        if let Some(b) = &tag {
            if t.state != "open" || after >= limit_now {
                return Err(conflict("This is the last message of the turn. Post it without a tag."));
            }
            let used: i64 = c.query_row("SELECT COUNT(*) FROM group_tags WHERE turn_id = ?", [t.id], |r| r.get(0)).unwrap_or(0);
            if used >= handoff_limit_now {
                let marker = format!("Handoff limit reached ({handoff_limit_now}).");
                let seen: bool = c.query_row("SELECT 1 FROM group_messages WHERE turn_id = ? AND kind = 'system' AND text LIKE ?", params![t.id, format!("{marker}%")], |_| Ok(true)).unwrap_or(false);
                if !seen {
                    c.execute("INSERT INTO group_messages (group_id, author_bot, text, full_text, clipped, kind, tag_bot, turn_id, pinned, created_at) VALUES (?, NULL, ?, ?, 0, 'system', NULL, ?, 0, ?)", params![g.id, format!("{marker} The Bots stopped handing work on in this turn. Say what to do next to continue."), format!("{marker} The Bots stopped handing work on in this turn. Say what to do next to continue."), t.id, now()]).ok();
                }
                return Err(conflict(format!("This turn already used its {handoff_limit_now} handoffs. Post the same message again without --tag; it will be shown, and the owner is told the handoffs stopped.")));
            }
            let pending: bool = c.query_row("SELECT 1 FROM group_tags WHERE turn_id = ? AND bot_id = ? AND started = 0", params![t.id, b], |_| Ok(true)).unwrap_or(false);
            if pending {
                return Err(conflict("That Bot was already asked in this turn and has not started yet."));
            }
        }
        let slot = if ack { 1 } else if late { 2 } else { 0 };
        c.execute(
            "INSERT INTO group_messages (group_id, author_bot, text, full_text, clipped, kind, tag_bot, turn_id, pinned, created_at, slot) VALUES (?, ?, ?, ?, ?, 'say', ?, ?, 0, ?, ?)",
            params![g.id, from, shown, full, clipped as i64, tag, t.id, now(), slot],
        )
        .ok();
        let msg_id = c.last_insert_rowid();
        if let Some(b) = &tag {
            c.execute("INSERT INTO group_tags (turn_id, bot_id, message_id, started) VALUES (?, ?, ?, 0)", params![t.id, b, msg_id]).ok();
            // The first tag also stays in the turn row (the run message lists who was asked).
            c.execute("UPDATE group_turns SET tag_used = ?, tag_message_id = ? WHERE id = ? AND tag_used IS NULL", params![b, msg_id, t.id]).ok();
        }
        if counted {
            c.execute("UPDATE group_turns SET bot_msgs = ? WHERE id = ?", params![after, t.id]).ok();
        }
        Ok((msg_id, after, late && turn_closed))
    });
    let (_, after, late) = res?;
    if !late && !ack && after >= limit_now {
        // The last voice: nobody else starts in this turn (the Bot may still add its job's result line).
        end_turn(app, &turn, "done");
    }
    changed(app, &g.id);
    // A Bot answering the owner (not tagging another Bot): one ping a minute per chat, so a busy chat never buzzes all through.
    if tag.is_none() {
        super::webpush::notify_group(app, &g.id, &g.name, &bot_name(app, &from), &shown, false);
    }
    if finish && (!ack || at.is_some()) && mark_done(app, mid) {
        advance(app, turn.id);
    }
    // A tag on an extra line after the Bot's run was already marked done: nothing else would start the tagged Bot.
    if tag.is_some() && !late && run.done {
        advance(app, turn.id);
    }
    if late {
        return Ok("Posted late: the turn was already over, but your message is shown in the chat. Done. Write nothing else.".into());
    }
    Ok(if clipped { "Posted, cut to 40 words (the full text is kept behind Read more). Done. Write nothing else.".into() } else { "Posted. Done. Write nothing else.".into() })
}

async fn pass_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    bot_pass(&app, &v)
}

fn bot_pass(app: &Arc<App>, v: &Value) -> Result<String, ApiError> {
    bot_pass_at(app, v, None)
}

fn bot_pass_at(app: &Arc<App>, v: &Value, at: Option<i64>) -> Result<String, ApiError> {
    remember(app);
    let from = from_id(v)?;
    if at.is_none() && burst::in_burst_run(app, &from) {
        return burst::pass(app, &from, v);
    }
    let key = v["group"].as_str().unwrap_or("");
    let (g, turn, run, mid) = match at {
        Some(m) => acting_at(app, &from, m, key)?,
        None => acting(app, &from, key)?,
    };
    let said = app.db.with(|c| says_by(c, turn.id, &from));
    // The lead and named Bots never pass silently; a tagged Bot passes unseen.
    if run.role != "tagged" && said == 0 && !run.done {
        let text = format!("{}: nothing to add", bot_name(app, &from));
        insert_message(app, &g.id, Some(&from), &text, &text, false, "pass", None, Some(turn.id));
    }
    if mark_done(app, mid) {
        advance(app, turn.id);
    }
    Ok("Passed. Done. Write nothing else.".into())
}

async fn react_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    bot_react(&app, &v)
}

fn bot_react(app: &Arc<App>, v: &Value) -> Result<String, ApiError> {
    remember(app);
    let from = from_id(v)?;
    if burst::in_burst_run(app, &from) {
        return burst::react(app, &from, v);
    }
    let (g, turn, _, mid) = acting(app, &from, v["group"].as_str().unwrap_or(""))?;
    let emoji = text_of(v, "emoji");
    if emoji.is_empty() || emoji.chars().count() > 16 {
        return Err(bad("--emoji is one emoji."));
    }
    // A reaction is a message of kind react: it shows as a mark on the chat, wakes nobody and does not count as a voice.
    insert_message(app, &g.id, Some(&from), &emoji, &emoji, false, "react", None, Some(turn.id));
    if mark_done(app, mid) {
        advance(app, turn.id);
    }
    Ok("Reacted. Done. Write nothing else.".into())
}
