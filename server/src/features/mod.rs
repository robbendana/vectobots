//! Feature modules (MegaBots Phase A). Each module lives in its own file and plugs into
//! the core through the `Feature` trait, so modules can be built side by side without
//! touching `main.rs`, `runner.rs` or `db.rs`.
//!
//! To add a module: create `<name>.rs` with `pub struct F;` and `impl Feature for F`,
//! declare it below, and add `&<name>::F` to `ALL`. Every hook has a do-nothing default.

pub mod activity;
pub mod artifacts;
pub mod board_comments;
pub mod botsettings;
pub mod bot_life;
pub mod blueprints;
pub mod cards;
pub mod workflow_bridge;
pub mod code;
pub mod code_board;
pub mod code_brief;
pub mod code_drive;
pub mod code_build;
pub mod code_templates;
pub mod code_heal;
pub mod code_land;
pub mod code_env;
pub mod code_keys;
pub mod code_hood;
pub mod code_ship;
pub mod code_pty;
pub mod code_space;
pub mod code_studio;
pub mod code_studio_audit;
pub mod code_studio_qa;
pub mod code_worktree;
pub mod netwall;
pub mod code_run;
pub mod code_tools;
pub mod all_limits;
pub mod caps;
pub mod drafts;
pub mod dream;
pub mod dream_undo;
pub mod feed;
pub mod feed_pics;
pub mod embed;
pub mod export;
pub mod files;
pub mod github;
pub mod grants;
pub mod groups;
pub mod huddles;
pub mod inherit;
pub mod lanes;
pub mod laptop;
pub mod limits;
pub mod live;
pub mod living_memory;
pub mod looks;
#[cfg(feature = "saas")]
pub mod membership;
#[cfg(not(feature = "saas"))]
pub use crate::saas_off::membership;
#[cfg(all(test, feature = "saas"))]
pub mod limits_world;
pub mod media_keys;
pub mod memory;
pub mod notion_sync;
pub mod plan_pace;
pub mod plan_poll;
pub mod playbooks;
pub mod newbot;
pub mod passwords;
pub mod notes;
pub mod notes_archive;
pub mod notion_import;
pub mod preview;
pub mod proactive;
pub mod recall;
pub mod requests;
pub mod revisions;
pub mod rooms;
pub mod routines;
#[cfg(feature = "saas")]
pub mod seat_gate;
#[cfg(feature = "saas")]
pub mod seats;
#[cfg(not(feature = "saas"))]
pub use crate::saas_off::{seat_gate, seats};
pub mod rules;
pub mod search_keys;
pub mod settings;
pub mod settings_pages;
pub mod skills;
pub mod speech;
pub mod stalls;
pub mod spaces;
pub mod mcp_stdio;
pub mod spinup;
pub mod setup_wizard;
pub mod triggers;
pub mod updates;
pub mod usage;
pub mod voice;
pub mod voice_v2;
pub mod briefing;
pub mod waiting;
pub mod websearch;
pub mod websearch_relay;
pub mod webpush;

/// Jobs (A2) live inside the rooms module; this is their public name.
pub use rooms::jobs;

use crate::adapters::Usage;
use crate::db::{Bot, Message};
use crate::runner::App;
use axum::Router;
use rusqlite::Connection;
use std::sync::Arc;

pub type AppState = Arc<App>;
pub(crate) use crate::{ApiError, Caller};

/// What happened in one Bot task, given to `on_run_finished`.
#[derive(Clone, Debug, Default)]
pub struct RunSummary {
    /// The message that started the task (user, routine, peer or reply message).
    pub message_id: i64,
    /// "user", "routine", "peer" or "reply".
    pub role: String,
    /// Chat bubbles the Bot wrote (NOTHING replies not counted).
    pub replies: usize,
    /// A routine run that found nothing new (the Bot replied exactly NOTHING).
    pub nothing: bool,
    /// Error text when the task failed, timed out or was stopped.
    pub error: Option<String>,
    /// Set when the owner or the sprint's budget ended the run on purpose: "owner" or "budget". A calm
    /// stop, not a failure. `error` still carries the text for the modules that read it.
    pub stopped: Option<&'static str>,
    pub started_at: i64,
    pub finished_at: i64,
    /// The run belongs to a hidden routine (the Today feed): nothing about it may notify or show in a chat.
    pub silent: bool,
    /// Total cost the harness reported for this task, if any.
    pub cost_usd: Option<f64>,
}

/// One feature module. All hooks are optional.
pub trait Feature: Sync {
    fn name(&self) -> &'static str;
    /// Routes under `/api`, behind the login. Check `Caller` for user-only actions.
    fn routes(&self) -> Router<AppState> {
        Router::new()
    }
    /// Routes outside the login (webhooks). Must authenticate themselves.
    fn public_routes(&self) -> Router<AppState> {
        Router::new()
    }
    /// Create this module's tables. Additive only: `CREATE TABLE IF NOT EXISTS`, `ALTER TABLE ADD COLUMN`.
    fn migrate(&self, _c: &Connection) {}
    /// Called once at startup, after migrations and recovery. Spawn background tasks here.
    fn on_start(&self, _app: &Arc<App>) {}
    /// A section of the Bot's system prompt (markdown, starting with a `## ` heading).
    fn prompt(&self, _app: &App, _bot: &Bot) -> Option<String> {
        None
    }
    fn on_bot_created(&self, _app: &App, _bot: &Bot) {}
    /// A card (approval, handoff, login form, choice question, or a module's own card) was posted.
    fn on_card_posted(&self, _app: &App, _m: &Message) {}
    /// A card was answered. `answer` is the option label, "expired", or a module's own word.
    fn on_card_answered(&self, _app: &App, _m: &Message, _answer: &str) {}
    fn on_run_started(&self, _app: &App, _bot: &Bot, _msg: &Message) {}
    fn on_run_finished(&self, _app: &App, _bot_id: &str, _s: &RunSummary) {}
    fn on_usage(&self, _app: &App, _bot_id: &str, _u: &Usage) {}
    /// The harness told us about the sign-in a run uses (`kind` "billing" or "limits", see `AgentEvent::Info`).
    fn on_harness_info(&self, _app: &App, _bot_id: &str, _harness: &str, _kind: &str, _value: &serde_json::Value) {}
    /// The Bot took a tool step in its current task (`name` is the tool).
    fn on_tool(&self, _app: &App, _bot_id: &str, _name: &str) {}
    /// For a routine run: true holds the Bot's replies quietly (no unread, no Slack), e.g. quiet hours.
    fn hold_replies(&self, _app: &App, _msg: &Message) -> bool {
        false
    }
    /// True hides a routine's messages from every chat (the Today feed's routines): its prompt, its replies and any error are kept only for the module.
    fn hides_routine(&self, _app: &App, _r: &crate::db::Routine) -> bool {
        false
    }
    /// True keeps a queued message from running now. The module that says so must park the message
    /// itself (the runner just skips it). Called once per message, right before its run starts.
    fn veto_run(&self, _app: &App, _msg: &Message) -> bool {
        false
    }
    /// An item on Today that belongs to this message (a card) was closed, parked or reopened without an answer.
    fn on_waiting_changed(&self, _app: &App, _message_id: i64) {}
    /// The Bot's most urgent open job as the short object of the Bot view (see docs/jobs-contract.md), or None.
    fn bot_job(&self, _app: &App, _bot_id: &str) -> Option<serde_json::Value> {
        None
    }
}

pub static ALL: &[&dyn Feature] = &[
    &settings::F,
    &revisions::F,
    &proactive::F,
    &skills::F,
    &botsettings::F,
    &activity::F,
    &lanes::F,
    &newbot::F,
    &memory::F,
    &living_memory::F,
    &recall::F,
    &notes::F,
    &dream::F,
    &dream_undo::F,
    &notes_archive::F,
    &notion_import::F,
    &notion_sync::F,
    &playbooks::F,
    &waiting::F,
    &rooms::F,
    &huddles::F,
    &spinup::F,
    &groups::F,
    #[cfg(feature = "saas")]
    &membership::F,
    &spaces::F,
    &all_limits::F,
    &caps::F,
    // Before jobs: it makes the job on a tool step, so jobs counts that step as progress.
    &requests::F,
    &jobs::F,
    &limits::F,
    &plan_pace::F,
    &plan_poll::F,
    &webpush::F,
    &cards::F,
    &routines::F,
    &feed::F,
    &triggers::F,
    &rules::F,
    &drafts::F,
    &usage::F,
    &settings_pages::F,
    &passwords::F,
    &files::F,
    &github::F,
    &speech::F,
    &voice::F,
    &voice_v2::F,
    &briefing::F,
    &artifacts::F,
    &preview::F,
    &export::F,
    &bot_life::F,
    &live::F,
    &board_comments::F,
    &laptop::F,
    &code::F,
    &code_env::F,
    &code_keys::F,
    &code_run::F,
    &code_hood::F,
    &code_ship::F,
    &code_tools::F,
    &code_build::F,
    &code_board::F,
    &code_brief::F,
    &code_drive::F,
    &code_templates::F,
    &code_pty::F,
    &code_space::F,
    &code_studio::F,
    &code_worktree::F,
    &stalls::F,
    // Team seats: off until the owner switches it on (setting `seats_enabled`).
    #[cfg(feature = "saas")]
    &seats::F,
    &websearch::F,
    &inherit::F,
    &media_keys::F,
    &search_keys::F,
    &updates::F,
    &mcp_stdio::F,
    &setup_wizard::F,
    &workflow_bridge::F,
    &blueprints::F,
];

pub fn routes() -> Router<AppState> {
    ALL.iter().fold(Router::new(), |r, f| r.merge(f.routes()))
}

pub fn public_routes() -> Router<AppState> {
    ALL.iter().fold(Router::new(), |r, f| r.merge(f.public_routes()))
}

pub fn migrate(c: &Connection) {
    for f in ALL {
        f.migrate(c);
    }
    #[cfg(not(feature = "saas"))]
    crate::saas_off::preserve_saas_tables(c);
    convert_old_stops(c);
}

/// Before a stop was a thing of its own, a stop by the owner or by a budget was saved as a failure and told apart only by its words.
/// This converts those rows once, so that every reader can go by the saved kind alone and a real failure whose text happens to read
/// "Stopped" stays a failure. Guarded by the key `converted_old_stops` in the settings table (set after the first run, also on a new
/// database, so a later failure with those words is never converted).
pub fn convert_old_stops(c: &Connection) {
    const KEY: &str = "converted_old_stops";
    let done: bool = c.query_row("SELECT 1 FROM settings WHERE key = ?", [KEY], |_| Ok(true)).unwrap_or(false);
    if done {
        return;
    }
    const BUDGET: &str = "Stopped: the sprint reached its budget";
    let _ = c.execute_batch("BEGIN");
    // Costs and Today: the owner's stop and the budget stop, saved as task_failed.
    let _ = c.execute("UPDATE activity SET kind = 'task_stopped', text = 'Stopped by you' WHERE kind = 'task_failed' AND text = 'Stopped: Stopped'", []);
    let _ = c.execute(
        "UPDATE activity SET kind = 'task_stopped', text = ? WHERE kind = 'task_failed' AND text IN ('Stopped: Stopped: the project reached its budget', 'Stopped: Stopped: the sprint reached its budget')",
        [BUDGET],
    );
    // Routine runs: outcome failed with the stop's own words as the note (the note may end with the quiet-hours remark).
    let held = " (held during quiet hours)";
    let rows: Vec<(i64, String)> = c
        .prepare("SELECT id, coalesce(note, '') FROM routine_runs WHERE outcome = 'failed'")
        .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    for (id, note) in rows {
        let (core, tail) = match note.strip_suffix(held) { Some(core) => (core.to_string(), held), None => (note.clone(), "") };
        let new = match core.as_str() {
            "Stopped" => Some("Stopped by you"),
            BUDGET | "Stopped: the project reached its budget" => Some(BUDGET),
            _ => None,
        };
        if let Some(n) = new {
            let _ = c.execute("UPDATE routine_runs SET outcome = 'stopped', note = ? WHERE id = ?", rusqlite::params![format!("{n}{tail}"), id]);
        }
    }
    // The chat: the owner's "Stopped." line gets the mark.
    let _ = c.execute("UPDATE messages SET stopped = 1 WHERE role = 'bot' AND error = 1 AND trim(text) IN ('Stopped.', 'Stopped')", []);
    let _ = c.execute("INSERT OR REPLACE INTO settings (key, value, updated_at) VALUES (?, '1', ?)", rusqlite::params![KEY, crate::db::now()]);
    let _ = c.execute_batch("COMMIT");
}

pub fn start(app: &Arc<App>) {
    for f in ALL {
        f.on_start(app);
    }
}

/// All modules' prompt sections, in `ALL` order.
pub fn prompt(app: &App, bot: &Bot) -> String {
    ALL.iter().filter_map(|f| f.prompt(app, bot)).map(|s| format!("{}\n", s.trim_end())).collect::<Vec<_>>().join("\n")
}

pub fn bot_created(app: &App, bot: &Bot) {
    ALL.iter().for_each(|f| f.on_bot_created(app, bot));
}
pub fn card_posted(app: &App, m: &Message) {
    ALL.iter().for_each(|f| f.on_card_posted(app, m));
}
pub fn card_answered(app: &App, m: &Message, answer: &str) {
    ALL.iter().for_each(|f| f.on_card_answered(app, m, answer));
}
pub fn run_started(app: &App, bot: &Bot, msg: &Message) {
    ALL.iter().for_each(|f| f.on_run_started(app, bot, msg));
}
pub fn run_finished(app: &App, bot_id: &str, s: &RunSummary) {
    ALL.iter().for_each(|f| f.on_run_finished(app, bot_id, s));
}
pub fn usage(app: &App, bot_id: &str, u: &Usage) {
    ALL.iter().for_each(|f| f.on_usage(app, bot_id, u));
}
pub fn harness_info(app: &App, bot_id: &str, harness: &str, kind: &str, value: &serde_json::Value) {
    ALL.iter().for_each(|f| f.on_harness_info(app, bot_id, harness, kind, value));
}
pub fn tool(app: &App, bot_id: &str, name: &str) {
    ALL.iter().for_each(|f| f.on_tool(app, bot_id, name));
}
pub fn hold_replies(app: &App, msg: &Message) -> bool {
    ALL.iter().any(|f| f.hold_replies(app, msg))
}
pub fn hides_routine(app: &App, r: &crate::db::Routine) -> bool {
    ALL.iter().any(|f| f.hides_routine(app, r))
}
/// The routines a list may show: the Today feed's own are managed on Today only.
pub fn visible_routines(app: &App, list: Vec<crate::db::Routine>) -> Vec<crate::db::Routine> {
    list.into_iter().filter(|r| !hides_routine(app, r)).collect()
}
pub fn veto_run(app: &App, msg: &Message) -> bool {
    ALL.iter().any(|f| f.veto_run(app, msg))
}
pub fn waiting_changed(app: &App, message_id: i64) {
    ALL.iter().for_each(|f| f.on_waiting_changed(app, message_id));
}
/// The `job` of a Bot in the Bot view: the first module that has one for it.
pub fn bot_job(app: &App, bot_id: &str) -> Option<serde_json::Value> {
    ALL.iter().find_map(|f| f.bot_job(app, bot_id))
}

/// Errors out unless the user (browser login) made the request. Bots hold a different token.
pub fn user_only(caller: Caller) -> Result<(), ApiError> {
    if caller == Caller::User { Ok(()) } else { Err(ApiError(axum::http::StatusCode::FORBIDDEN, "Only the user can do this".into())) }
}

/// The Bot named by `from` in a `botctl` request body.
pub fn from_bot(app: &App, v: &serde_json::Value) -> Result<Bot, ApiError> {
    let bot = v["from"].as_str().and_then(|id| app.db.bot(id)).ok_or_else(|| crate::bad("Unknown Bot (BOT_ID)"))?;
    // A burst in a group chat is talk only: no jobs, files, rooms or spin-ups from inside its runs.
    if groups::in_burst_run(app, &bot.id) {
        return Err(ApiError(axum::http::StatusCode::FORBIDDEN, "A burst is talk only: no jobs, no files, no tags. Use group say, pass or react.".into()));
    }
    Ok(bot)
}

#[cfg(test)]
mod prompt_tests;
