//! Lanes: Bot profile (lane card), soul, house rules, delegation, and Bot creation.
//! Owned by WP1. See megabots-master-spec.md, Part 2.
//!
//! - `bot_profiles`: one lane card per Bot (title, owns, does, doesn't, reports to, hard rules, truth).
//! - `bots/<id>/SOUL.md`: who the Bot is. `DATA_DIR/HOUSE_RULES.md`: rules every Bot reads first.
//! - `botctl delegate`: a structured hand-off through the Bot-to-Bot flow, tracked as "waiting on others".
//! - `botctl bot create` / `botctl bot soul`: the primary Bot proposes; the user approves on a card.

use super::{activity, from_bot, rules, user_only, waiting, AppState, Caller, Feature};
use crate::db::{now, Bot, Message};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path as FsPath, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct F;

/// Each lane field is at most this many characters.
const FIELD_MAX: usize = 600;
/// Soul, house rules and starting memory are at most 20 KB.
const TEXT_MAX: usize = 20 * 1024;
/// Shown on the approval card for a new Bot.
const CREATE_RULE: &str = "Built-in: creating a Bot needs your OK";
const SOUL_RULE: &str = "Built-in: changing a Bot's soul needs your OK";
/// The default house rules (also the "Reset to default" text).
const DEFAULT_RULES: &str = include_str!("../../../deploy/house-rules.md");

/// The lane fields, in card order: (JSON key, label).
const FIELDS: [(&str, &str); 7] = [
    ("title", "Title"),
    ("owns", "Owns"),
    ("does", "Does"),
    ("doesnt", "Doesn't"),
    ("reports_to", "Reports to"),
    ("hard_rules", "Hard rules"),
    ("truth", "Where truth lives"),
];

#[derive(Clone, Default, Serialize, Debug, PartialEq)]
pub struct Profile {
    pub title: String,
    pub owns: String,
    pub does: String,
    pub doesnt: String,
    pub reports_to: String,
    pub hard_rules: String,
    pub truth: String,
    pub updated_at: i64,
}

impl Profile {
    fn field(&self, key: &str) -> &str {
        match key {
            "title" => &self.title,
            "owns" => &self.owns,
            "does" => &self.does,
            "doesnt" => &self.doesnt,
            "reports_to" => &self.reports_to,
            "hard_rules" => &self.hard_rules,
            _ => &self.truth,
        }
    }
    fn field_mut(&mut self, key: &str) -> &mut String {
        match key {
            "title" => &mut self.title,
            "owns" => &mut self.owns,
            "does" => &mut self.does,
            "doesnt" => &mut self.doesnt,
            "reports_to" => &mut self.reports_to,
            "hard_rules" => &mut self.hard_rules,
            _ => &mut self.truth,
        }
    }
    pub fn is_empty(&self) -> bool {
        FIELDS.iter().all(|(k, _)| self.field(k).trim().is_empty())
    }
}

impl Feature for F {
    fn name(&self) -> &'static str {
        "lanes"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS bot_profiles (
              bot_id TEXT PRIMARY KEY,
              title TEXT NOT NULL DEFAULT '',
              owns TEXT NOT NULL DEFAULT '',
              does TEXT NOT NULL DEFAULT '',
              doesnt TEXT NOT NULL DEFAULT '',
              reports_to TEXT NOT NULL DEFAULT '',
              hard_rules TEXT NOT NULL DEFAULT '',
              truth TEXT NOT NULL DEFAULT '',
              updated_at INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS lane_delegations (
              message_id INTEGER PRIMARY KEY,
              from_bot TEXT NOT NULL,
              to_bot TEXT NOT NULL,
              created_at INTEGER NOT NULL,
              closed INTEGER NOT NULL DEFAULT 0
            );
",
        )
        .unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/bots/{id}/profile", get(get_profile_api).put(put_profile_api))
            .route("/bots/{id}/soul", get(get_soul_api).put(put_soul_api))
            .route("/bots/{id}/starting-memory", post(starting_memory_api))
            .route("/house-rules", get(get_rules_api).put(put_rules_api))
            .route("/lanes/delegate", post(delegate))
            .route("/lanes/bot-create", post(bot_create))
            .route("/lanes/bot-soul", post(bot_soul))
            .route("/lanes/bot-team", post(bot_team))
            .route("/lanes/team/{mid}", post(team_answer_api))
            .route("/lanes/bot/{mid}", post(bot_answer_api))
    }

    fn on_start(&self, app: &Arc<App>) {
        ensure_rules(app);
        apply_starters(app);
    }

    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        let others: Vec<(Bot, Profile)> = app.db.bots().into_iter().filter(|b| b.id != bot.id).map(|b| {
            let p = profile(app, &b.id);
            (b, p)
        }).collect();
        let botctl = app.cfg.bin_dir.join("botctl").display().to_string();
        Some(compose_prompt(bot, &read_soul(app, &bot.id), &profile(app, &bot.id), &others, &read_rules(app), &botctl))
    }

    /// A reply that came back after `botctl delegate` stopped waiting closes the "waiting on others" item.
    fn on_run_started(&self, app: &App, bot: &Bot, msg: &Message) {
        if msg.role != "reply" {
            return;
        }
        let Some(peer) = msg.from_bot.as_deref() else { return };
        let open = app.db.with(|c| {
            c.query_row(
                "SELECT message_id FROM lane_delegations WHERE from_bot = ? AND to_bot = ? AND closed = 0 ORDER BY message_id LIMIT 1",
                params![bot.id, peer],
                |r| r.get::<_, i64>(0),
            )
            .optional()
            .ok()
            .flatten()
        });
        if let Some(mid) = open {
            let to = app.db.bot(peer).map(|b| b.name).unwrap_or_else(|| "Another Bot".into());
            close_delegation(app, mid, &bot.id, &to);
        }
    }
}

// ---------------------------------------------------------------------------
// Profile (lane card)
// ---------------------------------------------------------------------------

/// A Bot's lane card (empty fields when it has none yet).
pub fn profile(app: &App, bot_id: &str) -> Profile {
    app.db.with(|c| {
        c.query_row(
            "SELECT title, owns, does, doesnt, reports_to, hard_rules, truth, updated_at FROM bot_profiles WHERE bot_id = ?",
            [bot_id],
            |r| {
                Ok(Profile {
                    title: r.get(0)?,
                    owns: r.get(1)?,
                    does: r.get(2)?,
                    doesnt: r.get(3)?,
                    reports_to: r.get(4)?,
                    hard_rules: r.get(5)?,
                    truth: r.get(6)?,
                    updated_at: r.get(7)?,
                })
            },
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or_default()
    })
}

pub(crate) fn save_profile(app: &App, bot_id: &str, p: &Profile) {
    app.db.with(|c| {
        c.execute(
            "INSERT INTO bot_profiles (bot_id, title, owns, does, doesnt, reports_to, hard_rules, truth, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(bot_id) DO UPDATE SET title = ?2, owns = ?3, does = ?4, doesnt = ?5, reports_to = ?6, hard_rules = ?7, truth = ?8, updated_at = ?9",
            params![bot_id, p.title, p.owns, p.does, p.doesnt, p.reports_to, p.hard_rules, p.truth, now()],
        )
        .unwrap();
    });
}

/// Applies the fields present in `v` (strings, trimmed, each at most 600 characters) on top of `old`.
/// Fields that are missing stay as they were.
fn merge_profile(old: &Profile, v: &Value) -> Result<Profile, String> {
    let obj = v.as_object().ok_or("Send an object with the lane fields")?;
    let mut p = old.clone();
    for (key, label) in FIELDS {
        match obj.get(key) {
            None => {}
            Some(Value::String(s)) => {
                let s = s.trim();
                if s.chars().count() > FIELD_MAX {
                    return Err(format!("\"{label}\" is too long. Keep it under {FIELD_MAX} characters."));
                }
                *p.field_mut(key) = s.to_string();
            }
            Some(Value::Null) => p.field_mut(key).clear(),
            Some(_) => return Err(format!("\"{label}\" must be text")),
        }
    }
    Ok(p)
}

fn need_bot(app: &App, id: &str) -> Result<Bot, ApiError> {
    app.db.bot(id).ok_or_else(|| not_found("Bot"))
}

async fn get_profile_api(State(app): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    need_bot(&app, &id)?;
    Ok(Json(profile_json(&app, &id)))
}

fn profile_json(app: &App, id: &str) -> Value {
    let mut v = serde_json::to_value(profile(app, id)).unwrap();
    v["bot_id"] = json!(id);
    v
}

async fn put_profile_api(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(v): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    need_bot(&app, &id)?;
    let p = merge_profile(&profile(&app, &id), &v).map_err(bad)?;
    save_profile(&app, &id, &p);
    app.send(json!({ "type": "lanes", "botId": id }));
    Ok(Json(profile_json(&app, &id)))
}

// ---------------------------------------------------------------------------
// Soul
// ---------------------------------------------------------------------------

fn soul_file(app: &App, id: &str) -> PathBuf {
    app.bot_dir(id).join("SOUL.md")
}

pub fn read_soul(app: &App, id: &str) -> String {
    std::fs::read_to_string(soul_file(app, id)).unwrap_or_default().replace("\r\n", "\n").trim().to_string()
}

pub(crate) fn write_soul(app: &App, id: &str, text: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(app.bot_dir(id))?;
    write_atomic(&soul_file(app, id), &format!("{}\n", text.replace("\r\n", "\n").trim()))
}

/// Writes through a temp file so a crash never leaves half a file.
fn write_atomic(path: &FsPath, text: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("md.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

async fn get_soul_api(State(app): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    need_bot(&app, &id)?;
    Ok(Json(json!({ "bot_id": id, "soul": read_soul(&app, &id) })))
}

async fn put_soul_api(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(v): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    need_bot(&app, &id)?;
    let text = v["soul"].as_str().ok_or_else(|| bad("Send the soul as text"))?;
    if text.len() > TEXT_MAX {
        return Err(bad("The soul is too long. Keep it under 20 KB."));
    }
    write_soul(&app, &id, text).map_err(|_| bad("Couldn't save the soul"))?;
    app.send(json!({ "type": "lanes", "botId": id }));
    Ok(Json(json!({ "bot_id": id, "soul": read_soul(&app, &id) })))
}

/// The New Bot form's "Starting memory". Only for a Bot with no messages yet, so it can't overwrite a Bot's real memory.
async fn starting_memory_api(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
    Json(v): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let bot = need_bot(&app, &id)?;
    let text = v["memory"].as_str().unwrap_or("").trim();
    if text.len() > TEXT_MAX {
        return Err(bad("The starting memory is too long. Keep it under 20 KB."));
    }
    if !app.db.messages(&id, 1).is_empty() {
        return Err(bad("This Bot has already started working. Tell it what to remember in chat."));
    }
    write_memory(&app, &bot, text, &profile(&app, &id));
    Ok(Json(json!({ "ok": true })))
}

/// A new Bot's first memory file (`MEMORY.md`; WP2 migrates it into the profile).
fn write_memory(app: &App, bot: &Bot, memory: &str, p: &Profile) {
    if memory.trim().is_empty() {
        let job = [p.title.as_str(), p.owns.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(": ");
        app.write_starter_memory(bot, &job, vec![]);
    } else {
        let m = memory.replace("\r\n", "\n");
        let body = if m.trim_start().starts_with('#') { m.trim().to_string() } else { format!("# {}\n\n{}", bot.name, m.trim()) };
        let _ = std::fs::create_dir_all(app.bot_dir(&bot.id));
        let _ = write_atomic(&app.memory_file(&bot.id), &format!("{body}\n"));
    }
}

// ---------------------------------------------------------------------------
// House rules
// ---------------------------------------------------------------------------

fn rules_file(app: &App) -> PathBuf {
    app.cfg.data_dir.join("HOUSE_RULES.md")
}

/// Creates `HOUSE_RULES.md` from the default text if it is missing.
fn ensure_rules(app: &App) {
    let f = rules_file(app);
    if !f.exists() {
        let _ = write_atomic(&f, DEFAULT_RULES);
    }
}

pub fn read_rules(app: &App) -> String {
    ensure_rules(app);
    match std::fs::read_to_string(rules_file(app)) {
        Ok(t) if !t.trim().is_empty() => t.replace("\r\n", "\n"),
        _ => DEFAULT_RULES.to_string(),
    }
}

fn rules_json(app: &App) -> Value {
    let text = read_rules(app);
    json!({ "text": text, "is_default": text.trim() == DEFAULT_RULES.trim() })
}

async fn get_rules_api(State(app): State<AppState>) -> Json<Value> {
    Json(rules_json(&app))
}

/// `PUT /api/house-rules` with `{ "text": "..." }`, or `{ "reset": true }` for the default. User only.
async fn put_rules_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let text = if v["reset"].as_bool() == Some(true) {
        DEFAULT_RULES.to_string()
    } else {
        let t = v["text"].as_str().ok_or_else(|| bad("Send the rules as text"))?;
        if t.len() > TEXT_MAX {
            return Err(bad("The house rules are too long. Keep them under 20 KB."));
        }
        if t.trim().is_empty() {
            return Err(bad("The house rules can't be empty. Use Reset to default to start over."));
        }
        format!("{}\n", t.replace("\r\n", "\n").trim_end())
    };
    write_atomic(&rules_file(&app), &text).map_err(|_| bad("Couldn't save the house rules"))?;
    app.send(json!({ "type": "houseRules" }));
    Ok(Json(rules_json(&app)))
}

// ---------------------------------------------------------------------------
// The prompt
// ---------------------------------------------------------------------------

fn compose_prompt(bot: &Bot, soul: &str, p: &Profile, others: &[(Bot, Profile)], rules: &str, botctl: &str) -> String {
    let mut out = String::new();
    if !soul.trim().is_empty() {
        out += &format!("## Who you are\n{}\n\n", soul.trim());
    }
    out += "## Your lane\n";
    if p.is_empty() {
        out += "Not set yet: ask the user for your lane in one line when it matters.\n";
    } else {
        for (key, label) in FIELDS {
            let v = p.field(key).trim();
            if !v.is_empty() {
                out += &format!("- {label}: {v}\n");
            }
        }
    }
    out += "\n## Team lanes\n";
    if others.is_empty() {
        out += "None yet. You are the only Bot.\n";
    }
    for (b, op) in others {
        let title = if op.title.trim().is_empty() { String::new() } else { format!(" ({})", op.title.trim()) };
        let owns = if op.owns.trim().is_empty() { "lane not set yet" } else { op.owns.trim() };
        out += &format!("- {}{title}: {owns}\n", b.name);
    }
    // The rules file may start with its own "# House rules" heading: ours replaces it.
    let rules = rules.trim();
    let rules = if rules.starts_with("# ") { rules.split_once('\n').map(|x| x.1).unwrap_or("").trim() } else { rules };
    out += &format!("\n## House rules\n{rules}\n");
    out += &format!(
        "\n## Handing off work\n\
- If a job matches another Bot's \"Owns\" line above, don't do it yourself. Hand it off: `{botctl} delegate \"<Bot>\" --ask \"<what you need>\" --deliver \"<where to put the result>\" [--inputs \"<files, links, facts>\"] [--deadline \"<when>\"] [--done \"<what others already did>\"]`.\n\
- It sends a full brief (objective, inputs, deliver to, deadline, boundaries, already done) and waits for the reply, so use a 10 minute timeout. If they take longer, their reply arrives later as a new message.\n\
- Before you hand something off, say what has already been done so two Bots never do the same work.\n\
- If someone hands you work, do it, put the result where they asked and tell them where it is. When the reader is a Bot, a path is fine. When you then tell the user, follow the reply style above (no file paths). If it isn't your lane, say so in one line and name the Bot that owns it.\n\
- The Bot that needs the user's approval asks the user itself.\n"
    );
    if bot.primary {
        out += &format!(
            "\n### Creating Bots (you are the primary Bot)\n\
- Use the Bots the owner already has. Suggest a new Bot only when no existing Bot fits, and say in one line why.\n\
- When the user needs a new teammate, write its soul (who it is, personality, voice, focus) to a file, and optionally its starting memory to another. Then run: `{botctl} bot create \"<name>\" --title \"<title>\" --owns \"<its lane>\" --soul-file <path> [--memory-file <path>] [--reports-to \"<Bot>\"]`.\n\
- The user gets an approval card. Nothing is created until they approve, so use a 10 minute timeout and wait for the answer.\n\
- {SPRINT_RULE}\n\
- When the user asks you to build a team (\"Build my team\"), ask at most three short questions, one at a time, as question cards, or none. Then write the team to a JSON file and run `{botctl} bot team --file <path>`: {{\"for\": \"<one line>\", \"project\": {{\"name\", \"goal\", \"lead\": \"<an existing Bot's name, a new Bot's name or yours>\"}} (only when it is for a Sprint), \"bots\": [{{\"name\", \"role\" (60 characters), \"lane\", \"soul\", \"why_new\" (one line, 120 characters: why no existing Bot fits; needed for every new Bot in a Sprint), \"ai\" (a provider id, optional), \"temper\" (optional)}}]}}. 1 to 4 new Bots. One card; nothing is made until the user approves it.\n\
- To change a Bot's personality: `{botctl} bot soul \"<Bot>\" --file <path>`. The user approves a short diff first.\n"
        );
    }
    out
}

// ---------------------------------------------------------------------------
// Starter Bots
// ---------------------------------------------------------------------------

/// Gives the starter Bots their lane and soul (from the STARTER_BOTS file) when they have neither yet.
fn apply_starters(app: &App) {
    let Some(text) = std::env::var("STARTER_BOTS").ok().and_then(|p| std::fs::read_to_string(p).ok()) else { return };
    let Ok(Value::Array(starters)) = serde_json::from_str::<Value>(&text) else { return };
    for s in &starters {
        let Some(name) = s["name"].as_str() else { continue };
        let Some(bot) = find_bot(app, name) else { continue };
        apply_starter(app, &bot, s);
    }
}

fn apply_starter(app: &App, bot: &Bot, s: &Value) {
    if profile(app, &bot.id).is_empty() && let Ok(p) = merge_profile(&Profile::default(), s) {
        save_profile(app, &bot.id, &p);
    }
    if read_soul(app, &bot.id).is_empty() && let Some(soul) = s["soul"].as_str().filter(|t| !t.trim().is_empty() && t.len() <= TEXT_MAX) {
        let _ = write_soul(app, &bot.id, soul);
    }
}

// ---------------------------------------------------------------------------
// Delegation
// ---------------------------------------------------------------------------

fn find_bot(app: &App, key: &str) -> Option<Bot> {
    let key = key.trim();
    let bots = app.db.bots();
    bots.iter().find(|b| b.id == key).or_else(|| bots.iter().find(|b| b.name.eq_ignore_ascii_case(key))).cloned()
}

/// A required or optional text field of a request, trimmed and bounded.
fn text_field(v: &Value, key: &str, max: usize, required: bool) -> Result<String, ApiError> {
    let s = v[key].as_str().map(str::trim).unwrap_or("");
    if required && s.is_empty() {
        return Err(bad(format!("--{key} is required")));
    }
    if s.chars().count() > max {
        return Err(bad(format!("--{key} is too long (at most {max} characters)")));
    }
    Ok(s.to_string())
}

/// The message the other Bot gets. Always the same parts, so nobody guesses.
fn delegation_brief(from: &str, ask: &str, inputs: &str, deliver: &str, deadline: &str, boundaries: &str, done: &str) -> String {
    let or = |s: &str, d: &str| if s.trim().is_empty() { d.to_string() } else { s.trim().to_string() };
    format!(
        "Handed to you by {from}.\n\n\
Objective: {ask}\n\
Inputs: {}\n\
Deliver to: {deliver}\n\
Deadline: {}\n\
Boundaries: {}\n\
Already done by others: {}\n\n\
When you finish, reply with the result and where you put it. If this isn't your lane, say so in one line and name the Bot that owns it.",
        or(inputs, "None given."),
        or(deadline, "None given."),
        or(boundaries, "Stay in your lane. Don't send, post, pay or delete anything without a yes."),
        or(done, "Nothing reported. Check the chat and files before you redo anything."),
    )
}

/// "2026-11-20" or "2026-11-20 15:30" (server local time) as ms since epoch. Other text has no timestamp.
fn parse_deadline(s: &str) -> Option<i64> {
    use chrono::TimeZone;
    let s = s.trim();
    let dt = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M"))
        .ok()
        .or_else(|| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(17, 0, 0)))?;
    chrono::Local.from_local_datetime(&dt).single().map(|t| t.timestamp_millis())
}

fn clip(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n { s } else { format!("{}...", s.chars().take(n).collect::<String>().trim_end()) }
}

/// `botctl delegate`. Waits for the reply like `botctl ask`.
async fn delegate(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let from = from_bot(&app, &v)?;
    let key = v["to"].as_str().map(str::trim).unwrap_or("");
    let to = find_bot(&app, key).ok_or_else(|| bad(format!("No Bot named {key}. Run `botctl bots` to list them.")))?;
    if to.id == from.id {
        return Err(bad("You can't hand work to yourself"));
    }
    let ask = text_field(&v, "ask", 2000, true)?;
    let deliver = text_field(&v, "deliver", 500, true)?;
    let inputs = text_field(&v, "inputs", 1500, false)?;
    let deadline = text_field(&v, "deadline", 200, false)?;
    let done = text_field(&v, "done", 1500, false)?;
    let text = delegation_brief(&from.name, &ask, &inputs, &deliver, &deadline, &profile(&app, &to.id).doesnt, &done);

    let msg = app.db.add_message_plain_from(&to.id, "peer", &cut_at_word(&ask, 140), &text, None, Some("queued"), Some(&from.id));
    let on_call = super::voice_v2::is_call_live(&from.id);
    let rx = (!on_call).then(|| app.add_waiter(msg.id));
    app.db.with(|c| {
        c.execute(
            "INSERT OR REPLACE INTO lane_delegations (message_id, from_bot, to_bot, created_at, closed) VALUES (?, ?, ?, ?, 0)",
            params![msg.id, from.id, to.id, now()],
        )
        .ok()
    });
    let what = if deadline.is_empty() { clip(&ask, 200) } else { format!("{} (by {})", clip(&ask, 180), clip(&deadline, 40)) };
    waiting::add_waiting_on_others(&app, &from.id, &to.name, &what, parse_deadline(&deadline), Some(msg.id));
    activity::log(&app, Some(&from.id), "delegation", &format!("Handed work to {}: {}", to.name, clip(&ask, 200)), None, Some(&msg.id.to_string()));
    app.push_message(&msg);
    app.enqueue(msg.clone());
    if on_call {
        return Ok(format!(
            "{} is working on it in the background and will send their reply as a new message when ready. You are on a live voice call — reply to the user now and do not wait or poll.",
            to.name
        ));
    }

    let rx = rx.expect("waiter added when not on call");
    let wait = Duration::from_secs(9 * 60); // under the 10 minute max most harnesses allow a command
    match tokio::time::timeout(wait, rx).await {
        Ok(Ok(reply)) => {
            close_delegation(&app, msg.id, &from.id, &to.name);
            Ok(reply)
        }
        _ => {
            app.take_waiter(msg.id);
            Ok(format!("{} is still working on it. Their reply will arrive later as a new message.", to.name))
        }
    }
}

/// The reply came back: close the "waiting on others" item and log it. Safe to call twice.
fn close_delegation(app: &App, message_id: i64, from_id: &str, to_name: &str) {
    let changed = app.db.with(|c| c.execute("UPDATE lane_delegations SET closed = 1 WHERE message_id = ? AND closed = 0", [message_id]).unwrap_or(0));
    if changed == 0 {
        return;
    }
    waiting::close_for_message(app, message_id, "replied");
    activity::log(app, Some(from_id), "delegation_done", &format!("{to_name} replied to the work you handed over"), None, Some(&message_id.to_string()));
}

// ---------------------------------------------------------------------------
// The chief of staff creates Bots and proposes soul changes
// ---------------------------------------------------------------------------

struct NewBot {
    name: String,
    title: String,
    owns: String,
    soul: String,
    memory: String,
    reports_to: String,
}

fn only_primary(app: &App, from: &Bot) -> Result<(), ApiError> {
    if from.primary {
        return Ok(());
    }
    let who = app.db.bots().into_iter().find(|b| b.primary).map(|b| b.name).unwrap_or_else(|| "the primary Bot".into());
    Err(ApiError(StatusCode::FORBIDDEN, format!("Only the primary Bot can do this. Ask {who} to do it.")))
}

fn first_lines(text: &str, lines: usize, chars: usize) -> String {
    let joined = text.lines().map(str::trim).filter(|l| !l.is_empty()).take(lines).collect::<Vec<_>>().join("\n");
    if joined.chars().count() > chars { format!("{}...", joined.chars().take(chars).collect::<String>().trim_end()) } else { joined }
}

/// A short line diff for the soul-change card: what goes (-) and what comes (+).
fn short_diff(old: &str, new: &str) -> String {
    let clean = |s: &str| s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect::<Vec<_>>();
    let (o, n) = (clean(old), clean(new));
    let mut lines: Vec<String> = o.iter().filter(|l| !n.contains(l)).map(|l| format!("- {}", clip(l, 140))).collect();
    lines.extend(n.iter().filter(|l| !o.contains(l)).map(|l| format!("+ {}", clip(l, 140))));
    if lines.is_empty() {
        return "No visible change.".into();
    }
    let extra = lines.len().saturating_sub(12);
    lines.truncate(12);
    if extra > 0 {
        lines.push(format!("... and {extra} more lines"));
    }
    lines.join("\n")
}

/// Runs `fut` to the end even if the Bot's command gives up waiting, and hands the answer to the
/// command if it is still there. If not, the Bot gets the answer as a new message.
async fn finish_later(app: Arc<App>, bot_id: String, fut: impl std::future::Future<Output = String> + Send + 'static) -> String {
    let (tx, rx) = tokio::sync::oneshot::channel::<String>();
    let app2 = app.clone();
    let bot_id2 = bot_id.clone();
    tokio::spawn(async move {
        let bot_id = bot_id2;
        let answer = crate::runner::detached(fut).await;
        if let Err(answer) = tx.send(answer) {
            // Its own role: the chat shows a quiet line, not a bubble the owner seems to have typed.
            let m = app2.db.add_message_plain(&bot_id, "card", "Your answer reached the Bot", &answer, None, Some("queued"));
            app2.push_message(&m);
            app2.enqueue(m);
        }
    });
    let on_call = super::voice_v2::is_call_live(&bot_id);
    let wait = if on_call { Duration::from_millis(50) } else { Duration::from_secs(9 * 60) };
    let _held = app.hold_clock(&bot_id);
    match tokio::time::timeout(wait, rx).await {
        Ok(Ok(answer)) => answer,
        _ if on_call => "The approval card is in chat. You are on a live voice call — tell the user to check the screen when ready and keep talking; their answer will arrive as a new message.".into(),
        _ => "Still waiting for the user's OK. Stop here and tell them in one line. You'll get a message with their answer.".into(),
    }
}

/// `botctl bot create`. Only the primary Bot. Posts an approval card; creates the Bot on Approve.
async fn bot_create(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let from = from_bot(&app, &v)?;
    only_primary(&app, &from)?;
    let name: String = text_field(&v, "name", 60, true)?.chars().filter(|c| !c.is_control()).collect();
    if name.trim().is_empty() {
        return Err(bad("--name is required"));
    }
    if find_bot(&app, &name).is_some() {
        return Err(bad(format!("There is already a Bot named {name}")));
    }
    let nb = NewBot {
        name: name.trim().to_string(),
        title: text_field(&v, "title", FIELD_MAX, false)?,
        owns: text_field(&v, "owns", FIELD_MAX, false)?,
        soul: text_field(&v, "soul", TEXT_MAX, false)?,
        memory: text_field(&v, "memory", TEXT_MAX, false)?,
        reports_to: text_field(&v, "reports_to", FIELD_MAX, false)?,
    };
    if nb.soul.is_empty() {
        return Err(bad("The soul is empty. Write who the new Bot is, its personality and its focus."));
    }
    Ok(finish_later(app.clone(), from.id.clone(), create_flow(app, from, nb)).await)
}

async fn create_flow(app: Arc<App>, from: Bot, nb: NewBot) -> String {
    let title = if nb.title.is_empty() { String::new() } else { format!(", {}", nb.title) };
    let what = format!("{} wants to create a new Bot: {}{title}", from.name, nb.name);
    let token = crate::short_id();
    // The card carries every field, so the owner can edit them in place (answered at /api/lanes/bot/{mid}).
    let card = json!({ "id": token, "name": nb.name, "title": nb.title, "owns": nb.owns, "soul": nb.soul, "memory": nb.memory, "reportsTo": nb.reports_to, "main": { "name": from.name } });
    let mut detail = String::new();
    if !nb.owns.is_empty() {
        detail += &format!("Lane: {}\n", clip(&nb.owns, 200));
    }
    detail += &format!("Soul starts:\n{}", first_lines(&nb.soul, 4, 400));
    activity::log(&app, Some(&from.id), "approval_asked", &format!("Asked: {what}"), Some(CREATE_RULE), None);
    match app.approve(&from, &what, &detail, json!({ "rule": CREATE_RULE, "kind": "bot", "bot": card }), rules::APPROVAL_WAIT).await {
        Some(label) if label.starts_with("Approve") => {
            // The owner's edits were checked when they pressed Approve and are stored on the card.
            let stored = app.db.messages(&from.id, 500).into_iter().rev().find(|m| m.question.as_ref().is_some_and(|q| q["bot"]["id"] == json!(token)));
            let fin = stored.and_then(|m| m.question).and_then(|q| q["bot"].get("final").filter(|f| !f.is_null()).cloned());
            let nb = match fin {
                Some(f) => NewBot { name: f["name"].as_str().unwrap_or(&nb.name).into(), title: f["title"].as_str().unwrap_or("").into(), owns: f["owns"].as_str().unwrap_or("").into(), soul: f["soul"].as_str().unwrap_or("").into(), memory: f["memory"].as_str().unwrap_or("").into(), reports_to: nb.reports_to.clone() },
                None => nb,
            };
            let title = if nb.title.is_empty() { String::new() } else { format!(", {}", nb.title) };
            if find_bot(&app, &nb.name).is_some() {
                return format!("A Bot named \"{}\" exists now, so nothing was created. Pick another name.", nb.name);
            }
            let bot = make_bot(&app, &from, &nb);
            activity::log(&app, Some(&from.id), "bot_created", &format!("Created a new Bot: {}{title}", bot.name), Some(CREATE_RULE), Some(&bot.id));
            format!("Created {} (id {}). It has its own soul, lane and memory. Hand it work with: delegate \"{}\" ...", bot.name, bot.id, bot.name)
        }
        Some(_) => {
            activity::log(&app, Some(&from.id), "denied", &format!("You denied: {what}"), Some(CREATE_RULE), None);
            "The user said no, so nothing was created. Don't try again unless they ask.".into()
        }
        None => {
            activity::log(&app, Some(&from.id), "denied", &format!("Expired, not done: {what}"), Some(CREATE_RULE), None);
            "The user didn't answer in time, so nothing was created. Tell them in one line; they can ask again.".into()
        }
    }
}

/// The single Bot as the owner edited it, checked again: `{ name?, title?, owns?, soul?, memory? }`. Fields left out keep
/// the card's text. Text only: it is stored and written as text, never run.
fn final_bot(app: &App, bot: &Value, edits: &Value) -> Result<Value, String> {
    let pick = |key: &str, max: usize, label: &str| -> Result<String, String> {
        let s = edits.get(key).and_then(Value::as_str).unwrap_or_else(|| bot[key].as_str().unwrap_or("")).trim().to_string();
        if s.chars().count() > max {
            return Err(format!("\"{label}\" is too long. Keep it under {max} characters."));
        }
        Ok(s)
    };
    let name = check_name(app, &pick("name", NAME_MAX, "Name")?, &[])?;
    let soul = pick("soul", TEXT_MAX, "Personality")?;
    if soul.is_empty() {
        return Err("Write a Personality, or press Not now.".into());
    }
    Ok(json!({ "name": name, "title": pick("title", FIELD_MAX, "Title")?, "owns": pick("owns", FIELD_MAX, "What it owns")?, "soul": soul, "memory": pick("memory", TEXT_MAX, "What it should know")? }))
}

/// `POST /api/lanes/bot/{mid} { approve: true|false, name?, title?, owns?, soul?, memory? }`: the owner answers a drafted-Bot card.
async fn bot_answer_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(mid): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    bot_answer(&app, mid, &v)
}

fn bot_answer(app: &Arc<App>, mid: i64, v: &Value) -> Result<Json<Value>, ApiError> {
    let m = app.db.message(mid).ok_or_else(|| not_found("Card"))?;
    let mut q = m.question.clone().filter(|q| q["kind"] == "bot").ok_or_else(|| not_found("Card"))?;
    if q["picked"].is_number() {
        return Err(ApiError(StatusCode::CONFLICT, "This card was already answered or expired.".into()));
    }
    let approve = v["approve"].as_bool() == Some(true);
    if approve {
        let fin = final_bot(app, &q["bot"], v).map_err(bad)?;
        q["bot"]["final"] = fin;
        app.db.set_question(mid, &q);
    }
    let (label, opt) = if approve { ("Approve", 0) } else { ("Deny", 1) };
    app.user_message(&m.bot_id, label, Some((mid, Some(opt))), true).map_err(|(code, e)| ApiError(StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST), e))?;
    Ok(Json(json!({ "ok": true })))
}

/// Creates the Bot with a random color and shape, and writes its soul, lane and starting memory.
fn make_bot(app: &Arc<App>, from: &Bot, nb: &NewBot) -> Bot {
    let bot = app.db.create_bot(&nb.name, crate::pick(&crate::features::looks::BLOCKS_COLORS), crate::pick(&crate::SHAPES), &app.cfg.default_harness, None, false);
    app.init_bot_files(&bot);
    let reports_to = if nb.reports_to.is_empty() { from.name.clone() } else { find_bot(app, &nb.reports_to).map(|b| b.name).unwrap_or_else(|| nb.reports_to.clone()) };
    let p = Profile { title: nb.title.clone(), owns: nb.owns.clone(), reports_to, ..Default::default() };
    save_profile(app, &bot.id, &p);
    if !nb.soul.is_empty() {
        let _ = write_soul(app, &bot.id, &nb.soul);
    }
    write_memory(app, &bot, &nb.memory, &p);
    crate::features::bot_created(app, &bot);
    app.push_bot(&bot.id);
    app.send(json!({ "type": "lanes", "botId": bot.id }));
    bot
}

// ---------------------------------------------------------------------------
// "Build my team" (spec 0.22): one card for a whole team, one Approve makes all
// ---------------------------------------------------------------------------

/// Bots on one team card.
const TEAM_MAX: usize = 4;
/// Visible Bots on the wall, in all.
const VISIBLE_MAX: usize = 12;
const ROLE_MAX: usize = 60;
const NAME_MAX: usize = 60;
/// A new Bot's "why" line, in characters.
const WHY_MAX: usize = 120;

/// The rule for every lead Bot (Rob's Sprint Bots rule). Used in the primary Bot's prompt.
pub(crate) const SPRINT_RULE: &str = "Use the Bots that already exist first: see Team lanes above and give the work to the Bot whose Owns line fits. Suggest a new Bot only when no existing Bot fits, with ONE line saying why (\"why_new\"). A Bot made for a Sprint is a Sprint Bot: when the Sprint finishes, the user chooses Keep or Let go for each one, so don't make Bots for jobs an existing Bot can do.";

/// Lowercase letters and digits only, for comparing roles and lanes.
fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// The Bots that exist now (not let go), as "- Name (title): owns" lines for a refusal.
fn existing_list(app: &App) -> String {
    let lines: Vec<String> = app
        .db
        .bots()
        .iter()
        .filter(|b| !b.hidden)
        .map(|b| {
            let p = profile(app, &b.id);
            let title = if p.title.trim().is_empty() { String::new() } else { format!(" ({})", p.title.trim()) };
            let owns = if p.owns.trim().is_empty() { "lane not set yet" } else { p.owns.trim() };
            format!("{}{title}: {}", b.name, clip(owns, 80))
        })
        .collect();
    // One line with no quote marks: botctl shows a refusal by cutting the reply at the first quote mark.
    lines.join("; ")
}

/// An existing Bot whose title or lane is the same as a new Bot's role or lane (same letters and digits, any case).
/// Simple on purpose: the same words, not a guess about meaning.
fn overlapping_bot(app: &App, role: &str, lane: &str) -> Option<Bot> {
    let (r, l) = (norm(role), norm(lane));
    app.db.bots().into_iter().filter(|b| !b.hidden).find(|b| {
        let p = profile(app, &b.id);
        (!r.is_empty() && (norm(&p.title) == r || norm(&b.name) == r)) || (!l.is_empty() && norm(&p.owns) == l)
    })
}

/// The "why_new" line of a team row. Required for a Sprint's Bots; when given, at most WHY_MAX characters.
fn check_why(app: &App, r: &Value, name: &str, role: &str, lane: &str, for_sprint: bool) -> Result<Option<String>, String> {
    let why = r["why_new"].as_str().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|s| !s.is_empty());
    if for_sprint && why.is_none() {
        return Err(format!(
            "{name} needs a why_new line: one sentence on why no existing Bot fits. Use an existing Bot instead if one fits. Existing Bots: {}",
            existing_list(app)
        ));
    }
    if let Some(w) = &why
        && w.chars().count() > WHY_MAX
    {
        return Err(format!("The why_new line for {name} is too long. Keep it to {WHY_MAX} characters."));
    }
    if for_sprint && let Some(b) = overlapping_bot(app, role, lane) {
        return Err(format!(
            "{name} would do the same job as {}. Use {} instead of a new Bot. Existing Bots: {}",
            b.name,
            b.name,
            existing_list(app)
        ));
    }
    Ok(why)
}

/// One app's open team card, if any: (app, card token). One at a time.
static OPEN_TEAMS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// The app's own key (its data folder), so a test app never sees another's card.
fn app_key(app: &App) -> String {
    app.cfg.data_dir.display().to_string()
}

fn team_open(app: &App) -> bool {
    OPEN_TEAMS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(a, _)| *a == app_key(app))
}

fn visible_bots(app: &App) -> usize {
    app.db.bots().iter().filter(|b| !b.hidden).count()
}

/// A Bot's name as typed: no control characters, trimmed, within length, not taken.
fn check_name(app: &App, raw: &str, taken: &[String]) -> Result<String, String> {
    let name: String = raw.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
    if name.is_empty() {
        return Err("Every Bot needs a name.".into());
    }
    if name.chars().count() > NAME_MAX {
        return Err(format!("The name \"{}\" is too long. Keep it to {NAME_MAX} characters.", clip(&name, 30)));
    }
    if find_bot(app, &name).is_some() {
        return Err(format!("There is already a Bot named {name}."));
    }
    if taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
        return Err(format!("Two Bots on the card are named {name}. Give each its own name."));
    }
    Ok(name)
}

/// Faces by the faces work's rule (spec 0.22.5, `looks.rs`): computed once for the card, stored on
/// it, and used as they are when the Bots are made.
fn team_faces(app: &App, from: &Bot, n: usize) -> Vec<(String, String)> {
    let wall: Vec<(String, String)> = app.db.bots().iter().map(|b| (b.color.clone(), b.shape.clone())).collect();
    let team = vec![(from.color.clone(), from.shape.clone())];
    super::looks::next_looks(&wall, &team, n).into_iter().map(|(c, s)| (c.to_string(), s.to_string())).collect()
}

/// `botctl bot team --file <path>`. Only the primary Bot. Posts ONE approval card for 1 to 4 Bots and
/// an optional project; makes all of it on Approve, none of it on Deny or expiry.
async fn bot_team(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let from = from_bot(&app, &v)?;
    only_primary(&app, &from)?;
    let card = team_card(&app, &from, &v).map_err(bad)?;
    Ok(finish_later(app.clone(), from.id.clone(), team_flow(app, from, card)).await)
}

/// Checks the Bot's proposal and builds the card's `team` part. Every refusal is a plain sentence.
fn team_card(app: &App, from: &Bot, v: &Value) -> Result<Value, String> {
    let rows = v["bots"].as_array().ok_or("Put the Bots in a \"bots\" list.")?;
    if rows.is_empty() || rows.len() > TEAM_MAX {
        return Err(format!("A team card has 1 to {TEAM_MAX} Bots. This one has {}.", rows.len()));
    }
    if team_open(app) {
        return Err("A team card is already waiting for the user. Wait for their answer first.".into());
    }
    let room = VISIBLE_MAX.saturating_sub(visible_bots(app));
    if rows.len() > room {
        return Err(format!("There is room for {room} more Bots ({VISIBLE_MAX} at most). Propose {room} or fewer."));
    }
    let field = |r: &Value, k: &str, max: usize, what: &str| -> Result<String, String> {
        let s = r[k].as_str().map(str::trim).unwrap_or("");
        if s.is_empty() {
            return Err(format!("Every Bot needs a {what}."));
        }
        if s.chars().count() > max {
            return Err(format!("A {what} is too long. Keep it to {max} characters."));
        }
        Ok(s.to_string())
    };
    let faces = team_faces(app, from, rows.len());
    let for_sprint = v.get("project").is_some_and(|p| !p.is_null());
    let mut names: Vec<String> = vec![];
    let mut bots = vec![];
    for (i, r) in rows.iter().enumerate() {
        let name = check_name(app, r["name"].as_str().unwrap_or(""), &names)?;
        let role = field(r, "role", ROLE_MAX, "role")?;
        let lane = field(r, "lane", FIELD_MAX, "lane")?;
        let soul = field(r, "soul", TEXT_MAX, "soul")?;
        let ai = match r["ai"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            None => crate::providers::of(None, &app.cfg.default_harness),
            Some(id) => Some(crate::providers::get(id).ok_or_else(|| format!("There is no AI called \"{}\" on this server.", clip(id, 30)))?),
        };
        if let Some(p) = ai
            && !crate::adapters::usable(&p.harness)
        {
            return Err(format!("{} can't ask before risky actions while approvals are on. Pick another AI.", p.label));
        }
        let temper = match r["temper"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            None => None,
            Some(t) if crate::TEMPERS.contains(&t) => Some(t.to_string()),
            Some(t) => return Err(format!("\"{}\" is not a temper. Use one of: {}.", clip(t, 20), crate::TEMPERS.join(", "))),
        };
        let why = check_why(app, r, &name, &role, &lane, for_sprint)?;
        names.push(name.clone());
        let (color, shape) = faces[i].clone();
        bots.push(json!({
            "key": format!("b{}", i + 1), "name": name, "role": role, "lane": lane, "soul": soul, "whyNew": why,
            "ai": ai.map(|p| p.id.clone()), "aiLabel": ai.map(|p| p.label.clone()), "temper": temper,
            "color": color, "shape": shape,
        }));
    }
    let project = match v.get("project").filter(|p| !p.is_null()) {
        None => Value::Null,
        Some(p) => {
            let name = p["name"].as_str().unwrap_or("").trim().to_string();
            let goal = p["goal"].as_str().unwrap_or("").trim().to_string();
            super::rooms::team_project_check(app, &name, &goal).map_err(|e| e.1)?;
            let lead = p["lead"].as_str().map(str::trim).unwrap_or("");
            let lead_key = if lead.is_empty() || lead.eq_ignore_ascii_case(&from.name) {
                "main".to_string()
            } else {
                match names.iter().position(|n| n.eq_ignore_ascii_case(lead)) {
                    Some(i) => format!("b{}", i + 1),
                    // An existing Bot can lead too: the rule is to use the Bots that already exist first.
                    None => match find_bot(app, lead).filter(|b| !b.hidden) {
                        Some(b) => format!("bot:{}", b.id),
                        None => return Err(format!("The lead must be an existing Bot, a new Bot on the card, or you. No Bot is named {}.", clip(lead, 30))),
                    },
                }
            };
            json!({ "name": name, "goal": goal, "lead": lead_key, "leadName": lead })
        }
    };
    let what = v["for"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(|s| clip(s, 200)).unwrap_or_default();
    Ok(json!({ "id": crate::short_id(), "for": what, "project": project, "bots": bots, "main": { "id": from.id, "name": from.name } }))
}

/// The team as the owner edited it, checked again on the server: renamed Bots, removed rows, the
/// project's name and lead. `edits` is `{ project?: { name?, lead? }, bots?: [{ key, name? }] }`; a row left out
/// of `bots` is removed. No `bots` keeps every row.
fn final_team(app: &App, team: &Value, edits: &Value) -> Result<Value, String> {
    let rows = team["bots"].as_array().cloned().unwrap_or_default();
    let kept: Vec<Value> = match edits.get("bots").filter(|b| !b.is_null()) {
        None => rows,
        Some(list) => {
            let list = list.as_array().ok_or("bots must be a list.")?;
            let mut out = vec![];
            for e in list {
                let key = e["key"].as_str().unwrap_or("");
                let mut row = rows.iter().find(|r| r["key"] == key).cloned().ok_or("That Bot is not on the card.")?;
                if out.iter().any(|r: &Value| r["key"] == key) {
                    return Err("A Bot is on the list twice.".into());
                }
                if let Some(n) = e["name"].as_str() {
                    row["name"] = json!(n);
                }
                // The AI chip: another of this server's AIs.
                if let Some(id) = e["ai"].as_str() {
                    let p = crate::providers::get(id).ok_or_else(|| format!("There is no AI called \"{}\" on this server.", clip(id, 30)))?;
                    if !crate::adapters::usable(&p.harness) {
                        return Err(format!("{} can't ask before risky actions while approvals are on. Pick another AI.", p.label));
                    }
                    row["ai"] = json!(p.id);
                    row["aiLabel"] = json!(p.label);
                }
                out.push(row);
            }
            out
        }
    };
    if kept.is_empty() {
        return Err("Keep at least one Bot, or press Deny.".into());
    }
    let room = VISIBLE_MAX.saturating_sub(visible_bots(app));
    if kept.len() > room {
        return Err(format!("There is room for {room} more Bots ({VISIBLE_MAX} at most). Remove a row."));
    }
    let mut names: Vec<String> = vec![];
    let mut bots = vec![];
    for mut r in kept {
        let name = check_name(app, r["name"].as_str().unwrap_or(""), &names)?;
        names.push(name.clone());
        r["name"] = json!(name);
        bots.push(r);
    }
    let project = if team["project"].is_null() {
        Value::Null
    } else {
        let p = &team["project"];
        let e = &edits["project"];
        let name = e["name"].as_str().unwrap_or(p["name"].as_str().unwrap_or("")).trim().to_string();
        let goal = p["goal"].as_str().unwrap_or("").to_string();
        super::rooms::team_project_check(app, &name, &goal).map_err(|e| e.1)?;
        let lead = e["lead"].as_str().unwrap_or(p["lead"].as_str().unwrap_or("main"));
        // A removed lead falls back to the main Bot.
        let lead = if lead == "main" || lead.starts_with("bot:") || bots.iter().any(|b| b["key"] == lead) { lead } else { "main" };
        json!({ "name": name, "goal": goal, "lead": lead, "leadName": p["leadName"] })
    };
    Ok(json!({ "project": project, "bots": bots }))
}

async fn team_flow(app: Arc<App>, from: Bot, team: Value) -> String {
    let n = team["bots"].as_array().map_or(0, Vec::len);
    let names: Vec<&str> = team["bots"].as_array().map(|b| b.iter().filter_map(|x| x["name"].as_str()).collect()).unwrap_or_default();
    let what = "Build this team?".to_string();
    let detail = if team["for"].as_str().unwrap_or("").is_empty() { names.join(", ") } else { team["for"].as_str().unwrap_or("").to_string() };
    let token = team["id"].as_str().unwrap_or("").to_string();
    OPEN_TEAMS.lock().unwrap_or_else(|e| e.into_inner()).push((app_key(&app), token.clone()));
    let log = format!("{} proposed a team of {n}: {}", from.name, names.join(", "));
    activity::log(&app, Some(&from.id), "approval_asked", &format!("Asked: {log}"), Some(CREATE_RULE), None);
    let answer = app.approve(&from, &what, &detail, json!({ "rule": CREATE_RULE, "kind": "team", "team": team }), rules::APPROVAL_WAIT).await;
    OPEN_TEAMS.lock().unwrap_or_else(|e| e.into_inner()).retain(|(a, t)| !(*a == app_key(&app) && *t == token));
    match answer {
        Some(label) if label.starts_with("Approve") => {
            // The owner's edits were checked when they pressed Approve and are on the card; check again now.
            let card = app.db.messages(&from.id, 500).into_iter().rev().find(|m| m.question.as_ref().is_some_and(|q| q["team"]["id"] == json!(token)));
            let q = card.and_then(|m| m.question).unwrap_or_default();
            let fin = match q["team"].get("final").filter(|f| !f.is_null()) {
                Some(f) => f.clone(),
                None => match final_team(&app, &q["team"], &json!({})) {
                    Ok(f) => f,
                    Err(e) => return format!("Nothing was created: {e} Tell the user in one line."),
                },
            };
            match make_team(&app, &from, &fin) {
                Ok(out) => {
                    activity::log(&app, Some(&from.id), "bot_created", &format!("Created a team: {}", out.0), Some(CREATE_RULE), None);
                    format!("Created {}. Now tell the user in one short message who does what. Each Bot has its own soul, lane and memory; hand work with: delegate \"<name>\" ...", out.1)
                }
                Err(e) => format!("Nothing was created: {e} Tell the user in one line."),
            }
        }
        Some(_) => {
            activity::log(&app, Some(&from.id), "denied", &format!("You denied: {log}"), Some(CREATE_RULE), None);
            "The user said no, so nothing was created. Don't propose again unless they ask.".into()
        }
        None => {
            activity::log(&app, Some(&from.id), "denied", &format!("Expired, not done: {log}"), Some(CREATE_RULE), None);
            "The user didn't answer in time, so nothing was created. Tell them in one line; they can ask again.".into()
        }
    }
}

/// Makes the checked team: all of it or none. Everything is checked before the first Bot is made.
/// Returns (names for the log, the sentence for the main Bot).
fn make_team(app: &Arc<App>, from: &Bot, fin: &Value) -> Result<(String, String), String> {
    let rows = fin["bots"].as_array().cloned().unwrap_or_default();
    // Last check under the same rules: names still free, room on the wall, the sprint name free.
    let mut names = vec![];
    for r in &rows {
        names.push(check_name(app, r["name"].as_str().unwrap_or(""), &names)?);
    }
    if rows.len() > VISIBLE_MAX.saturating_sub(visible_bots(app)) {
        return Err(format!("There is no room for {} more Bots.", rows.len()));
    }
    let p = &fin["project"];
    if !p.is_null() {
        super::rooms::team_project_check(app, p["name"].as_str().unwrap_or(""), p["goal"].as_str().unwrap_or("")).map_err(|e| e.1)?;
    }
    let mut made: Vec<(String, Bot)> = vec![];
    for r in &rows {
        let ai = r["ai"].as_str();
        let harness = ai.and_then(crate::providers::get).map(|p| p.harness.clone()).unwrap_or_else(|| app.cfg.default_harness.clone());
        let bot = app.db.create_bot_on(r["name"].as_str().unwrap_or(""), r["color"].as_str().unwrap_or("#f5f5f5"), r["shape"].as_str().unwrap_or("visor"), &harness, ai, None, false);
        if let Some(t) = r["temper"].as_str() {
            app.db.update_bot(&bot.id, crate::db::BotPatch { temper: Some(Some(t.into())), ..Default::default() });
        }
        app.init_bot_files(&bot);
        let prof = Profile { title: r["role"].as_str().unwrap_or("").into(), owns: r["lane"].as_str().unwrap_or("").into(), reports_to: from.name.clone(), ..Default::default() };
        save_profile(app, &bot.id, &prof);
        let _ = write_soul(app, &bot.id, r["soul"].as_str().unwrap_or(""));
        write_memory(app, &bot, "", &prof);
        crate::features::bot_created(app, &bot);
        app.push_bot(&bot.id);
        made.push((r["key"].as_str().unwrap_or("").to_string(), bot));
    }
    for (_, b) in &made {
        app.send(json!({ "type": "lanes", "botId": b.id })); // each new Bot's job and soul, for its details
    }
    let list = made.iter().map(|(_, b)| format!("{} (id {})", b.name, b.id)).collect::<Vec<_>>().join(", ");
    let mut say = list.clone();
    if !p.is_null() {
        let lead = match p["lead"].as_str() {
            Some("main") | None => from.clone(),
            Some(k) if k.starts_with("bot:") => app.db.bot(&k[4..]).unwrap_or_else(|| from.clone()),
            Some(k) => made.iter().find(|(key, _)| key == k).map(|(_, b)| b.clone()).unwrap_or_else(|| from.clone()),
        };
        let mut members: Vec<String> = made.iter().map(|(_, b)| b.id.clone()).collect();
        if !members.contains(&lead.id) {
            members.insert(0, lead.id.clone());
        }
        let id = super::rooms::team_project_open(app, p["name"].as_str().unwrap_or(""), p["goal"].as_str().unwrap_or(""), members, lead.id.clone());
        // The new Bots are Sprint Bots of this Sprint until the owner answers Keep or Let go.
        for (_, b) in &made {
            app.db.set_bot_sprint(&b.id, Some(&id));
            app.push_bot(&b.id);
        }
        app.send(json!({ "type": "team", "projectId": id }));
        say += &format!(", and the sprint \"{}\" led by {}", p["name"].as_str().unwrap_or(""), lead.name);
    }
    Ok((made.iter().map(|(_, b)| b.name.clone()).collect::<Vec<_>>().join(", "), say))
}

/// `POST /api/lanes/team/{mid} { approve: true|false, project?: { name?, lead? }, bots?: [{ key, name?, ai? }] }`.
/// The owner answers a team card with their edits. Edits are checked now, so a bad one is refused in a
/// plain sentence and the card stays open; then the card is answered like any approval card.
async fn team_answer_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(mid): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    team_answer(&app, mid, &v)
}

fn team_answer(app: &Arc<App>, mid: i64, v: &Value) -> Result<Json<Value>, ApiError> {
    let m = app.db.message(mid).ok_or_else(|| not_found("Card"))?;
    let mut q = m.question.clone().filter(|q| q["kind"] == "team").ok_or_else(|| not_found("Card"))?;
    if q["picked"].is_number() {
        return Err(ApiError(StatusCode::CONFLICT, "This card was already answered or expired.".into()));
    }
    let approve = v["approve"].as_bool() == Some(true);
    if approve {
        let fin = final_team(app, &q["team"], v).map_err(bad)?;
        q["team"]["final"] = fin;
        app.db.set_question(mid, &q);
    }
    let (label, opt) = if approve { ("Approve", 0) } else { ("Deny", 1) };
    app.user_message(&m.bot_id, label, Some((mid, Some(opt))), true).map_err(|(code, e)| ApiError(StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST), e))?;
    Ok(Json(json!({ "ok": true })))
}

/// `botctl bot soul`. Only the primary Bot. Posts an approval card with a short diff.
async fn bot_soul(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let from = from_bot(&app, &v)?;
    only_primary(&app, &from)?;
    let key = v["bot"].as_str().map(str::trim).unwrap_or("");
    let target = find_bot(&app, key).ok_or_else(|| bad(format!("No Bot named {key}. Run `botctl bots` to list them.")))?;
    let soul = text_field(&v, "soul", TEXT_MAX, true)?;
    Ok(finish_later(app.clone(), from.id.clone(), soul_flow(app, from, target, soul)).await)
}

async fn soul_flow(app: Arc<App>, from: Bot, target: Bot, soul: String) -> String {
    let what = format!("{} wants to change {}'s soul", from.name, target.name);
    let detail = short_diff(&read_soul(&app, &target.id), &soul);
    activity::log(&app, Some(&from.id), "approval_asked", &format!("Asked: {what}"), Some(SOUL_RULE), None);
    match app.approve(&from, &what, &detail, json!({ "rule": SOUL_RULE }), rules::APPROVAL_WAIT).await {
        Some(label) if label.starts_with("Approve") => match write_soul(&app, &target.id, &soul) {
            Ok(()) => {
                app.send(json!({ "type": "lanes", "botId": target.id }));
                activity::log(&app, Some(&from.id), "soul_changed", &format!("Changed {}'s soul", target.name), Some(SOUL_RULE), Some(&target.id));
                format!("Updated {}'s soul. It takes effect on its next task.", target.name)
            }
            Err(_) => "Couldn't save the soul. Nothing changed.".into(),
        },
        Some(_) => "The user said no, so the soul is unchanged.".into(),
        None => "The user didn't answer in time, so the soul is unchanged.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;

    fn bot(name: &str, primary: bool) -> Bot {
        Bot {
            id: name.to_lowercase(),
            name: name.into(),
            color: "#fff".into(),
            shape: "split".into(),
            harness: "claude".into(),
            provider: None,
            model: None,
            effort: None,
            temper: None,
            session_id: None,
            primary,
            hidden: false,
            unread: false,
            created_at: 0,
        }
    }

    /// A real App on a temp folder, no harness.
    fn test_app() -> (Arc<App>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("lanes-test-{}-{}", std::process::id(), crate::short_id()));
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

    #[test]
    fn merge_keeps_missing_fields_and_trims() {
        let old = Profile { owns: "Inbox".into(), does: "Triage".into(), ..Default::default() };
        let p = merge_profile(&old, &json!({ "owns": "  Calendar  ", "title": "Chief of staff" })).unwrap();
        assert_eq!(p.owns, "Calendar");
        assert_eq!(p.does, "Triage");
        assert_eq!(p.title, "Chief of staff");
    }

    #[test]
    fn merge_clears_on_null_and_rejects_bad_input() {
        let old = Profile { owns: "Inbox".into(), ..Default::default() };
        assert_eq!(merge_profile(&old, &json!({ "owns": null })).unwrap().owns, "");
        assert!(merge_profile(&old, &json!({ "owns": "x".repeat(601) })).unwrap_err().contains("too long"));
        assert!(merge_profile(&old, &json!({ "owns": "x".repeat(600) })).is_ok());
        assert!(merge_profile(&old, &json!({ "owns": 5 })).is_err());
        assert!(merge_profile(&old, &json!("text")).is_err());
    }

    #[test]
    fn prompt_has_sections_in_order() {
        let anchor = bot("Anchor", true);
        let muse = bot("Muse", false);
        let mp = Profile { title: "Writer".into(), owns: "Drafts and posts".into(), ..Default::default() };
        let p = Profile { owns: "Coordination".into(), ..Default::default() };
        let out = compose_prompt(&anchor, "I am calm.", &p, &[(muse, mp)], "# House rules\n1. Be brief.", "/bin/botctl");
        let at = |s: &str| out.find(s).unwrap_or_else(|| panic!("missing {s}"));
        assert!(at("## Who you are") < at("## Your lane"));
        assert!(at("## Your lane") < at("## Team lanes"));
        assert!(at("## Team lanes") < at("## House rules"));
        assert!(at("## House rules") < at("## Handing off work"));
        assert!(out.contains("I am calm."));
        assert!(out.contains("- Owns: Coordination"));
        assert!(out.contains("- Muse (Writer): Drafts and posts"));
        assert!(out.contains("1. Be brief."));
        assert!(!out.contains("## House rules\n# House rules"), "the files own heading is dropped");
        assert!(out.contains("bot create"), "the primary Bot learns to create Bots");
    }

    #[test]
    fn prompt_without_lane_or_soul() {
        let out = compose_prompt(&bot("Muse", false), "", &Profile::default(), &[], "Rules.", "botctl");
        assert!(!out.contains("## Who you are"));
        assert!(out.contains("Not set yet: ask the user for your lane in one line when it matters."));
        assert!(!out.contains("bot create"), "only the primary Bot creates Bots");
    }

    #[test]
    fn brief_has_every_part() {
        let t = delegation_brief("Anchor", "Find 3 venues", "", "A Doc", "Friday", "No payments", "");
        for part in ["Objective: Find 3 venues", "Inputs: None given.", "Deliver to: A Doc", "Deadline: Friday", "Boundaries: No payments", "Already done by others: Nothing reported"] {
            assert!(t.contains(part), "missing {part}");
        }
        let t = delegation_brief("Anchor", "x", "the folder", "y", "", "", "Did the first pass");
        assert!(t.contains("Inputs: the folder") && t.contains("Already done by others: Did the first pass"));
        assert!(t.contains("Boundaries: Stay in your lane"));
    }

    #[test]
    fn deadlines() {
        assert!(parse_deadline("2026-11-20").is_some());
        assert!(parse_deadline("2026-11-20 15:30").is_some());
        assert!(parse_deadline("by Friday").is_none());
    }

    #[test]
    fn diff_is_short() {
        assert_eq!(short_diff("a\nb", "a\nb"), "No visible change.");
        let d = short_diff("calm\nbrief", "calm\nwarm");
        assert_eq!(d, "- brief\n+ warm");
        let long = (0..30).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
        let d = short_diff("", &long);
        assert!(d.lines().count() == 13 && d.ends_with("... and 18 more lines"));
    }

    #[tokio::test]
    async fn non_user_cannot_write() {
        let (app, dir) = test_app();
        let b = app.db.create_bot("Anchor", "#fff", "bean", "claude", None, true);
        let denied = |r: Result<Json<Value>, ApiError>| r.err().map(|e| e.0);
        let r = put_profile_api(State(app.clone()), Extension(Caller::Bot), Path(b.id.clone()), Json(json!({ "owns": "x" }))).await;
        assert_eq!(denied(r), Some(StatusCode::FORBIDDEN));
        let r = put_soul_api(State(app.clone()), Extension(Caller::Bot), Path(b.id.clone()), Json(json!({ "soul": "x" }))).await;
        assert_eq!(denied(r), Some(StatusCode::FORBIDDEN));
        let r = put_rules_api(State(app.clone()), Extension(Caller::Bot), Json(json!({ "text": "x" }))).await;
        assert_eq!(denied(r), Some(StatusCode::FORBIDDEN));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn profile_soul_and_rules_round_trip() {
        let (app, dir) = test_app();
        let b = app.db.create_bot("Anchor", "#fff", "bean", "claude", None, true);
        let put = put_profile_api(State(app.clone()), Extension(Caller::User), Path(b.id.clone()), Json(json!({ "title": "Chief of staff", "owns": "Briefings" }))).await.map_err(|e| e.1).unwrap();
        assert_eq!(put.0["owns"], "Briefings");
        let got = get_profile_api(State(app.clone()), Path(b.id.clone())).await.map_err(|e| e.1).unwrap();
        assert_eq!(got.0["title"], "Chief of staff");
        let too_long = put_profile_api(State(app.clone()), Extension(Caller::User), Path(b.id.clone()), Json(json!({ "owns": "x".repeat(601) }))).await;
        assert_eq!(too_long.err().map(|e| e.0), Some(StatusCode::BAD_REQUEST));

        let _ = put_soul_api(State(app.clone()), Extension(Caller::User), Path(b.id.clone()), Json(json!({ "soul": "I am calm." }))).await.map_err(|e| e.1).unwrap();
        assert_eq!(get_soul_api(State(app.clone()), Path(b.id.clone())).await.map_err(|e| e.1).unwrap().0["soul"], "I am calm.");
        assert!(F.prompt(&app, &b).unwrap().contains("## Who you are\nI am calm."));

        let first = get_rules_api(State(app.clone())).await.0;
        assert_eq!(first["is_default"], true);
        let _ = put_rules_api(State(app.clone()), Extension(Caller::User), Json(json!({ "text": "1. Only rule." }))).await.map_err(|e| e.1).unwrap();
        assert!(std::fs::read_to_string(dir.join("data").join("HOUSE_RULES.md")).unwrap().contains("Only rule"));
        assert!(F.prompt(&app, &b).unwrap().contains("1. Only rule."));
        // A restart (on_start) keeps the user's text.
        ensure_rules(&app);
        assert!(read_rules(&app).contains("Only rule"));
        let reset = put_rules_api(State(app.clone()), Extension(Caller::User), Json(json!({ "reset": true }))).await.map_err(|e| e.1).unwrap();
        assert_eq!(reset.0["is_default"], true);
        let empty = put_rules_api(State(app.clone()), Extension(Caller::User), Json(json!({ "text": "  " }))).await;
        assert!(empty.is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn only_primary_creates_bots_and_nothing_is_made_on_refusal() {
        let (app, dir) = test_app();
        let _anchor = app.db.create_bot("Anchor", "#fff", "bean", "claude", None, true);
        let helper = app.db.create_bot("Helper", "#fff", "bean", "claude", None, false);
        let body = json!({ "from": helper.id, "name": "Muse", "owns": "Writing", "soul": "I write." });
        let r = bot_create(State(app.clone()), Json(body)).await;
        assert_eq!(r.err().map(|e| e.0), Some(StatusCode::FORBIDDEN));
        assert!(find_bot(&app, "Muse").is_none());
        // Name taken, and a missing soul, are refused before any card is posted.
        let anchor = app.db.bots().into_iter().find(|b| b.primary).unwrap();
        let r = bot_create(State(app.clone()), Json(json!({ "from": anchor.id, "name": "helper", "soul": "x" }))).await;
        assert_eq!(r.err().map(|e| e.0), Some(StatusCode::BAD_REQUEST));
        let r = bot_create(State(app.clone()), Json(json!({ "from": anchor.id, "name": "Muse" }))).await;
        assert_eq!(r.err().map(|e| e.0), Some(StatusCode::BAD_REQUEST));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn make_bot_writes_soul_lane_and_memory() {
        let (app, dir) = test_app();
        let anchor = app.db.create_bot("Anchor", "#fff", "bean", "claude", None, true);
        let nb = NewBot {
            name: "Muse".into(),
            title: "Writer".into(),
            owns: "Drafts".into(),
            soul: "I write warmly.".into(),
            memory: "- (learned 2026-11-16) The user likes short posts.".into(),
            reports_to: String::new(),
        };
        let bot = make_bot(&app, &anchor, &nb);
        assert!(!bot.primary);
        assert_eq!(read_soul(&app, &bot.id), "I write warmly.");
        let p = profile(&app, &bot.id);
        assert_eq!((p.title.as_str(), p.owns.as_str(), p.reports_to.as_str()), ("Writer", "Drafts", "Anchor"));
        let mem = std::fs::read_to_string(app.memory_file(&bot.id)).unwrap();
        assert!(mem.starts_with("# Muse") && mem.contains("short posts"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn starters_apply_only_to_empty_profiles() {
        let (app, dir) = test_app();
        let b = app.db.create_bot("Anchor", "#fff", "bean", "claude", None, true);
        let s = json!({ "name": "Anchor", "title": "Chief of staff", "owns": "Coordination", "soul": "I am Anchor." });
        apply_starter(&app, &b, &s);
        assert_eq!(profile(&app, &b.id).owns, "Coordination");
        assert_eq!(read_soul(&app, &b.id), "I am Anchor.");
        // The user's own edits are kept.
        save_profile(&app, &b.id, &Profile { owns: "Mine".into(), ..Default::default() });
        write_soul(&app, &b.id, "My soul").unwrap();
        apply_starter(&app, &b, &s);
        assert_eq!(profile(&app, &b.id).owns, "Mine");
        assert_eq!(read_soul(&app, &b.id), "My soul");
        let _ = std::fs::remove_dir_all(dir);
    }

    // "Build my team" (spec 0.22) ------------------------------------------------------------------

    fn row(name: &str) -> Value {
        json!({ "name": name, "role": "Writer", "lane": "Posts and newsletters", "soul": format!("I am {name}."), "why_new": "No existing Bot writes posts." })
    }

    #[test]
    fn a_team_card_is_checked_before_it_is_posted() {
        let (app, dir) = test_app();
        let anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let _taken = app.db.create_bot("Helper", "#4cc06a", "ring", "none", None, false);
        let card = |v: Value| team_card(&app, &anchor, &v);
        // A fifth Bot, a name taken, a name twice, no soul, a bad temper and a lead not on the card.
        let five: Vec<Value> = (0..5).map(|i| row(&format!("B{i}"))).collect();
        assert_eq!(card(json!({ "bots": five })).unwrap_err(), "A team card has 1 to 4 Bots. This one has 5.");
        assert_eq!(card(json!({ "bots": [row("helper")] })).unwrap_err(), "There is already a Bot named helper.");
        assert_eq!(card(json!({ "bots": [row("Ada"), row("ada")] })).unwrap_err(), "Two Bots on the card are named ada. Give each its own name.");
        assert_eq!(card(json!({ "bots": [{ "name": "Ada", "role": "x", "lane": "y" }] })).unwrap_err(), "Every Bot needs a soul.");
        assert_eq!(card(json!({ "bots": [{ "name": "Ada", "role": "r".repeat(61), "lane": "y", "soul": "s" }] })).unwrap_err(), "A role is too long. Keep it to 60 characters.");
        let mut t = row("Ada");
        t["temper"] = json!("grumpy");
        assert!(card(json!({ "bots": [t] })).unwrap_err().starts_with("\"grumpy\" is not a temper."));
        let p = json!({ "name": "Launch", "goal": "Ship the course", "lead": "Zed" });
        assert!(card(json!({ "project": p, "bots": [row("Ada")] })).unwrap_err().starts_with("The lead must be an existing Bot, a new Bot on the card, or you."));
        // Markup is kept as text (the web shows it as text), cut to its limits.
        let ok = card(json!({ "for": "<b>Launch</b>", "project": { "name": "Launch", "goal": "Ship", "lead": "<i>Ada</i>" }, "bots": [row("<i>Ada</i>"), row("Bo")] })).unwrap();
        assert_eq!(ok["bots"][0]["name"], "<i>Ada</i>");
        assert_eq!(ok["for"], "<b>Launch</b>");
        assert_eq!(ok["project"]["lead"], "b1");
        // Faces by the faces rule: colours not on the wall first, shapes differ in the team.
        assert_eq!((ok["bots"][0]["color"].as_str(), ok["bots"][1]["color"].as_str()), (Some("#8b5cf6"), Some("#e64a9c")));
        assert_ne!(ok["bots"][0]["shape"], ok["bots"][1]["shape"]);
        assert_ne!(ok["bots"][0]["shape"], "visor");
        // The wall holds 12 visible Bots at most.
        for i in 0..9 {
            app.db.create_bot(&format!("Extra{i}"), "#fff", "bars", "none", None, false);
        }
        assert_eq!(card(json!({ "bots": [row("Ada"), row("Bo")] })).unwrap_err(), "There is room for 1 more Bots (12 at most). Propose 1 or fewer.");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_owners_edits_are_checked_again() {
        let (app, dir) = test_app();
        let anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let team = team_card(&app, &anchor, &json!({ "project": { "name": "Launch", "goal": "Ship it", "lead": "Bo" }, "bots": [row("Ada"), row("Bo"), row("Cy")] })).unwrap();
        // Rename one, remove one (the lead): the lead falls back to the main Bot.
        let fin = final_team(&app, &team, &json!({ "project": { "name": "Big launch" }, "bots": [{ "key": "b1", "name": "Ada Prime" }, { "key": "b3" }] })).unwrap();
        let names: Vec<&str> = fin["bots"].as_array().unwrap().iter().map(|b| b["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["Ada Prime", "Cy"]);
        assert_eq!((fin["project"]["name"].as_str(), fin["project"]["lead"].as_str()), (Some("Big launch"), Some("main")));
        // No rows, a taken name, a long name, a row not on the card.
        assert_eq!(final_team(&app, &team, &json!({ "bots": [] })).unwrap_err(), "Keep at least one Bot, or press Deny.");
        assert_eq!(final_team(&app, &team, &json!({ "bots": [{ "key": "b1", "name": "anchor" }] })).unwrap_err(), "There is already a Bot named anchor.");
        assert!(final_team(&app, &team, &json!({ "bots": [{ "key": "b1", "name": "n".repeat(61) }] })).unwrap_err().contains("too long"));
        assert_eq!(final_team(&app, &team, &json!({ "bots": [{ "key": "b9" }] })).unwrap_err(), "That Bot is not on the card.");
        // The AI chip: a known AI is kept with its label; an unknown one is refused.
        let fin = final_team(&app, &team, &json!({ "bots": [{ "key": "b1", "ai": "deepseek" }] })).unwrap();
        assert_eq!((fin["bots"][0]["ai"].as_str(), fin["bots"][0]["aiLabel"].as_str()), (Some("deepseek"), Some("DeepSeek API")));
        assert_eq!(final_team(&app, &team, &json!({ "bots": [{ "key": "b1", "ai": "<b>x</b>" }] })).unwrap_err(), "There is no AI called \"<b>x</b>\" on this server.");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_drafted_bots_edits_are_checked() {
        let (app, dir) = test_app();
        let _anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let card = json!({ "name": "Muse", "title": "Writer", "owns": "Posts", "soul": "I write.", "memory": "Likes tea" });
        // No edits keep the draft; edits replace fields, trimmed, markup kept as text.
        let fin = final_bot(&app, &card, &json!({})).unwrap();
        assert_eq!((fin["name"].as_str(), fin["memory"].as_str()), (Some("Muse"), Some("Likes tea")));
        let fin = final_bot(&app, &card, &json!({ "name": "  Ada ", "soul": "<b>Calm</b>", "memory": "" })).unwrap();
        assert_eq!((fin["name"].as_str(), fin["soul"].as_str(), fin["memory"].as_str()), (Some("Ada"), Some("<b>Calm</b>"), Some("")));
        // A taken name, no name, no personality, and long fields are refused in plain words.
        assert_eq!(final_bot(&app, &card, &json!({ "name": "anchor" })).unwrap_err(), "There is already a Bot named anchor.");
        assert_eq!(final_bot(&app, &card, &json!({ "name": " " })).unwrap_err(), "Every Bot needs a name.");
        assert!(final_bot(&app, &card, &json!({ "soul": " " })).unwrap_err().contains("Personality"));
        assert!(final_bot(&app, &card, &json!({ "title": "t".repeat(601) })).unwrap_err().contains("too long"));
        assert!(final_bot(&app, &card, &json!({ "owns": "t".repeat(601) })).unwrap_err().contains("too long"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn approving_a_drafted_bot_makes_it_with_the_owners_edits() {
        let (app, dir) = test_app();
        let anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let nb = NewBot { name: "Muse".into(), title: "Writer".into(), owns: "Posts".into(), soul: "I write.".into(), memory: "Likes tea".into(), reports_to: String::new() };
        let flow = tokio::spawn(create_flow(app.clone(), anchor.clone(), nb));
        let mut card = None;
        for _ in 0..200 {
            card = app.db.messages(&anchor.id, 50).into_iter().rev().find(|m| m.question.as_ref().is_some_and(|q| q["kind"] == "bot"));
            if card.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let card = card.expect("a bot card");
        assert_eq!(card.question.as_ref().unwrap()["bot"]["soul"], "I write.");
        // A bad edit is refused and the card stays open.
        assert!(bot_answer(&app, card.id, &json!({ "approve": true, "name": "x".repeat(61) })).is_err());
        let _ = bot_answer(&app, card.id, &json!({ "approve": true, "name": "Ada", "owns": "Newsletters", "soul": "Warm and brief." })).map_err(|e| e.1).unwrap();
        let said = flow.await.unwrap();
        assert!(said.starts_with("Created Ada (id "), "{said}");
        let ada = find_bot(&app, "Ada").unwrap();
        assert!(find_bot(&app, "Muse").is_none());
        assert_eq!(read_soul(&app, &ada.id), "Warm and brief.");
        assert_eq!((profile(&app, &ada.id).title.as_str(), profile(&app, &ada.id).owns.as_str()), ("Writer", "Newsletters"));
        // Answered once.
        assert!(bot_answer(&app, card.id, &json!({ "approve": true })).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    async fn card_of(app: &App, bot: &str) -> Message {
        for _ in 0..200 {
            if let Some(m) = app.db.messages(bot, 50).into_iter().rev().find(|m| m.question.as_ref().is_some_and(|q| q["kind"] == "team")) {
                return m;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("no team card");
    }

    #[tokio::test]
    async fn one_approve_makes_the_edited_team_and_its_project() {
        let (app, dir) = test_app();
        let anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let team = team_card(&app, &anchor, &json!({ "for": "The course launch", "project": { "name": "Launch", "goal": "Ship the course", "lead": "Bo" }, "bots": [row("Ada"), row("Bo"), row("Cy")] })).unwrap();
        let flow = tokio::spawn(team_flow(app.clone(), anchor.clone(), team));
        let card = card_of(&app, &anchor.id).await;
        let q = card.question.clone().unwrap();
        assert_eq!((q["title"].as_str(), q["approval"].as_bool(), q["rule"].as_str()), (Some("Build this team?"), Some(true), Some(CREATE_RULE)));
        // A second card while this one is open is refused in a plain sentence.
        assert_eq!(team_card(&app, &anchor, &json!({ "bots": [row("Dee")] })).unwrap_err(), "A team card is already waiting for the user. Wait for their answer first.");
        // A bad edit is refused and the card stays open.
        assert!(team_answer(&app, card.id, &json!({ "approve": true, "bots": [] })).is_err());
        // Remove Cy, rename Ada, keep Bo as lead.
        let _ = team_answer(&app, card.id, &json!({ "approve": true, "bots": [{ "key": "b1", "name": "Ada Prime" }, { "key": "b2" }] })).map_err(|e| e.1).unwrap();
        let said = flow.await.unwrap();
        assert!(said.starts_with("Created Ada Prime (id "), "{said}");
        assert!(said.contains("the sprint \"Launch\" led by Bo"), "{said}");
        assert!(find_bot(&app, "Cy").is_none());
        let (ada, bo) = (find_bot(&app, "Ada Prime").unwrap(), find_bot(&app, "Bo").unwrap());
        // The made Bots have exactly the faces the card showed.
        assert_eq!((ada.color.as_str(), ada.shape.as_str()), (q["team"]["bots"][0]["color"].as_str().unwrap(), q["team"]["bots"][0]["shape"].as_str().unwrap()));
        assert_eq!((bo.color.as_str(), bo.shape.as_str()), (q["team"]["bots"][1]["color"].as_str().unwrap(), q["team"]["bots"][1]["shape"].as_str().unwrap()));
        assert_eq!(read_soul(&app, &ada.id), "I am Ada.");
        assert_eq!(profile(&app, &bo.id).reports_to, "Anchor");
        let lead: Option<String> = app.db.with(|c| c.query_row("SELECT lead_bot FROM rooms WHERE name = 'Launch'", [], |r| r.get(0)).ok());
        assert_eq!(lead, Some(bo.id.clone()));
        // The card is answered and closed; a new card may come now.
        assert!(team_answer(&app, card.id, &json!({ "approve": true })).is_err());
        assert!(team_card(&app, &anchor, &json!({ "bots": [row("Dee")] })).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn deny_makes_nothing() {
        let (app, dir) = test_app();
        let anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let team = team_card(&app, &anchor, &json!({ "project": { "name": "Launch", "goal": "Ship" }, "bots": [row("Ada"), row("Bo")] })).unwrap();
        let flow = tokio::spawn(team_flow(app.clone(), anchor.clone(), team));
        let card = card_of(&app, &anchor.id).await;
        let _ = team_answer(&app, card.id, &json!({ "approve": false })).map_err(|e| e.1).unwrap();
        assert!(flow.await.unwrap().starts_with("The user said no"));
        assert_eq!(app.db.bots().len(), 1);
        let rooms: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM rooms", [], |r| r.get(0)).unwrap());
        assert_eq!(rooms, 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_primary_prompt_says_to_use_existing_bots_first() {
        let anchor = bot("Anchor", true);
        let muse = bot("Muse", false);
        let mp = Profile { title: "Writer".into(), owns: "Drafts and posts".into(), ..Default::default() };
        let out = compose_prompt(&anchor, "", &Profile::default(), &[(muse, mp)], "", "/bin/botctl");
        assert!(out.contains("Use the Bots that already exist first"));
        assert!(out.contains("no existing Bot fits"));
        assert!(out.contains("why_new"));
        assert!(out.contains("Sprint Bot"));
        // Not the primary Bot: it creates nothing, so it has no such section.
        let out = compose_prompt(&bot("Muse", false), "", &Profile::default(), &[], "", "/bin/botctl");
        assert!(!out.contains("why_new"));
    }

    #[test]
    fn a_sprint_team_needs_a_why_and_refuses_a_bot_that_overlaps() {
        let (app, dir) = test_app();
        let anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let muse = app.db.create_bot("Muse", "#4cc06a", "ring", "none", None, false);
        save_profile(&app, &muse.id, &Profile { title: "Writer".into(), owns: "Posts and newsletters".into(), ..Default::default() });
        let sprint = json!({ "name": "Launch", "goal": "Ship it" });
        let card = |bots: Value| team_card(&app, &anchor, &json!({ "project": sprint, "bots": bots }));
        // No why_new: refused, and the refusal lists the existing Bots.
        let no_why = json!([{ "name": "Ada", "role": "Designer", "lane": "Logos", "soul": "I design." }]);
        let e = card(no_why).unwrap_err();
        assert!(e.contains("needs a why_new line") && e.contains("Use an existing Bot instead") && e.contains("Muse (Writer): Posts and newsletters"), "{e}");
        // Too long.
        let long = json!([{ "name": "Ada", "role": "Designer", "lane": "Logos", "soul": "s", "why_new": "w".repeat(121) }]);
        assert!(card(long).unwrap_err().contains("too long"));
        // Same title as Muse (any case, any spacing): use Muse instead.
        let same = json!([{ "name": "Ada", "role": "  writer ", "lane": "Logos", "soul": "s", "why_new": "I want one." }]);
        let e = card(same).unwrap_err();
        assert!(e.contains("would do the same job as Muse") && e.contains("Use Muse instead"), "{e}");
        // Same lane.
        let same = json!([{ "name": "Ada", "role": "Scribe", "lane": "posts and Newsletters.", "soul": "s", "why_new": "I want one." }]);
        assert!(card(same).unwrap_err().contains("same job as Muse"));
        // A different job with a why is fine, and the card carries the line.
        let ok = card(json!([{ "name": "Ada", "role": "Designer", "lane": "Logos", "soul": "s", "why_new": "  Nobody here draws.  " }])).unwrap();
        assert_eq!(ok["bots"][0]["whyNew"], "Nobody here draws.");
        // Without a Sprint the line is optional.
        assert!(team_card(&app, &anchor, &json!({ "bots": [{ "name": "Ada", "role": "Designer", "lane": "Logos", "soul": "s" }] })).is_ok());
        // An existing Bot may lead the Sprint.
        let lead = team_card(&app, &anchor, &json!({ "project": { "name": "Launch", "goal": "Ship it", "lead": "muse" }, "bots": [{ "name": "Ada", "role": "Designer", "lane": "Logos", "soul": "s", "why_new": "Nobody here draws." }] })).unwrap();
        assert_eq!(lead["project"]["lead"], format!("bot:{}", muse.id));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn the_sprints_new_bots_are_marked_as_sprint_bots() {
        let (app, dir) = test_app();
        let anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let team = team_card(&app, &anchor, &json!({ "project": { "name": "Launch", "goal": "Ship it" }, "bots": [row("Ada")] })).unwrap();
        let flow = tokio::spawn(team_flow(app.clone(), anchor.clone(), team));
        let card = card_of(&app, &anchor.id).await;
        assert_eq!(card.question.clone().unwrap()["team"]["bots"][0]["whyNew"], "No existing Bot writes posts.");
        let _ = team_answer(&app, card.id, &json!({ "approve": true })).map_err(|e| e.1).unwrap();
        assert!(flow.await.unwrap().starts_with("Created Ada"));
        let ada = find_bot(&app, "Ada").unwrap();
        let room: String = app.db.with(|c| c.query_row("SELECT id FROM rooms WHERE name = 'Launch'", [], |r| r.get(0)).unwrap());
        assert_eq!(app.db.bot_sprint(&ada.id), (Some(room.clone()), None, None));
        assert_eq!(app.bot_view(&ada)["sprintId"], json!(room));
        // A Bot with no Sprint carries none of the fields.
        assert!(app.bot_view(&anchor).get("sprintId").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_name_taken_while_the_card_waited_makes_nothing() {
        let (app, dir) = test_app();
        let anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let team = team_card(&app, &anchor, &json!({ "bots": [row("Ada"), row("Bo")] })).unwrap();
        let flow = tokio::spawn(team_flow(app.clone(), anchor.clone(), team));
        let card = card_of(&app, &anchor.id).await;
        let _ = team_answer(&app, card.id, &json!({ "approve": true })).map_err(|e| e.1).unwrap();
        // (Approve with no edits keeps every row.) Here nothing races, so both are made.
        assert!(flow.await.unwrap().starts_with("Created Ada"));
        // make_team itself is all or nothing: a second Bo is refused before any Bot is made.
        let fin = json!({ "project": null, "bots": [row("Eve"), row("Bo")] });
        assert_eq!(make_team(&app, &anchor, &fin).unwrap_err(), "There is already a Bot named Bo.");
        assert!(find_bot(&app, "Eve").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_lead_is_told_to_use_existing_bots_first() {
        let anchor = bot("Anchor", true);
        let t = compose_prompt(&anchor, "", &Profile::default(), &[], "", "botctl");
        assert!(t.contains("Use the Bots the owner already has"), "{t}");
    }

    #[test]
    fn only_the_main_bot_may_propose_a_team() {
        let (app, dir) = test_app();
        let _anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let helper = app.db.create_bot("Helper", "#4cc06a", "ring", "none", None, false);
        assert_eq!(only_primary(&app, &helper).unwrap_err().1, "Only the primary Bot can do this. Ask Anchor to do it.");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn delegate_returns_immediately_during_live_voice_call() {
        let (app, dir) = test_app();
        app.shutdown();
        let anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        let helper = app.db.create_bot("Helper", "#4cc06a", "ring", "none", None, false);
        crate::features::voice_v2::track_call(&anchor.id, 7771);
        let res = tokio::time::timeout(
            Duration::from_secs(2),
            delegate(
                State(app.clone()),
                Json(json!({ "from": anchor.id, "to": "Helper", "ask": "Check pay", "deliver": "Summary" })),
            ),
        )
        .await;
        crate::features::voice_v2::untrack_call(&anchor.id, 7771);
        let reply = res.expect("delegate should not block during live call").map_err(|e| e.1).unwrap();
        assert!(reply.contains("live voice call") && reply.contains("background"), "{reply}");
        let (mid, closed): (i64, i64) = app.db.with(|c| {
            c.query_row(
                "SELECT message_id, closed FROM lane_delegations WHERE from_bot = ? AND to_bot = ?",
                params![anchor.id, helper.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap()
        });
        assert_eq!(closed, 0);
        assert!(app.take_waiter(mid).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn finish_later_returns_immediately_during_live_voice_call() {
        let (app, dir) = test_app();
        let anchor = app.db.create_bot("Anchor", "#3b82f6", "visor", "none", None, true);
        crate::features::voice_v2::track_call(&anchor.id, 7772);
        let res = tokio::time::timeout(
            Duration::from_secs(2),
            finish_later(app.clone(), anchor.id.clone(), std::future::pending::<String>()),
        )
        .await;
        crate::features::voice_v2::untrack_call(&anchor.id, 7772);
        let reply = res.expect("finish_later should not block during live call");
        assert!(reply.contains("approval card is in chat") && reply.contains("live voice call"), "{reply}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A short line from a long ask: cut at a word, no stray dots, one "…" at the end.
pub(crate) fn cut_at_word(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let head: String = s.chars().take(n).collect();
    let cut = match head.rfind(' ') {
        Some(i) if i > n / 2 => &head[..i],
        _ => head.as_str(),
    };
    format!("{}\u{2026}", cut.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':')))
}
