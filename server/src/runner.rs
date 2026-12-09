//! Runs Bots: one task at a time per Bot, in order. Builds the system prompt
//! (identity, rules, memory), streams harness events to the web app, and saves replies.

use crate::providers;
use crate::adapters::{self, AbortReason, AgentEvent, RunInput};
use crate::db::{Bot, BotPatch, Db, Message};
use crate::screen::{self, Screens};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, oneshot, watch};

pub struct Config {
    pub data_dir: PathBuf,
    pub workspace: PathBuf,
    pub user_name: String,
    /// Added to PATH so Bots can run `botctl`.
    pub bin_dir: PathBuf,
    pub api_url: String,
    /// The dev token (tests only, `BOTD_DEV_BOT_TOKEN`). Every Bot's runs get their own token from `Db::bot_token`.
    #[allow(dead_code)]
    pub bot_token: String,
    pub run_timeout: Duration,
    pub default_harness: String,
}

/// An edit or a try-again in flight: the Bot's answer to the message replaces `replies` (its first bubble, the rest are put away).
#[derive(Debug, Clone, Default)]
pub struct Turn {
    pub replies: Vec<i64>,
    /// A line for the Bot, put before the message in its prompt only (never saved, never a task title).
    pub note: String,
    pub swapped: bool,
}

/// A random token for one seat run (24 random bytes, hex).
fn new_run_token() -> String {
    use rand_core::{OsRng, RngCore};
    let mut b = [0u8; 24];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

struct Run {
    abort: watch::Sender<AbortReason>,
    status: String,
    draft: String,
    /// The message that started this task, and its role ("user", "routine", ...).
    msg_id: i64,
    role: String,
    /// A routine run whose replies are held quietly (quiet hours): no unread, no Slack.
    held: bool,
    /// A Today feed run: its replies are written but never shown, pushed or counted unread, errors included.
    silent: bool,
    /// A seat run's own token (the shared Bots' token is never given to a seat run). Gone when the run ends.
    token: Option<String>,
    /// The AI provider this run started on. Every AI call of the run goes to it, whatever the Bot is switched to meanwhile.
    provider: String,
    /// Time this run spends waiting for the owner's tap on a card. It does not count toward the run's time limit.
    pause: Arc<Mutex<PauseClock>>,
    /// When this run started, and when it last wrote a line in the chat (a reply or a progress line).
    started: std::time::Instant,
    last_said: std::time::Instant,
}

/// A run that goes this long with no line in the chat says where it is.
const PROGRESS_EVERY: Duration = Duration::from_secs(5 * 60);

tokio::task_local! {
    /// True inside work that goes on after the Bot's command gave up waiting (`finish_later`): its cards outlive the run.
    static DETACHED: bool;
}

/// Wraps work that `finish_later` keeps going on its own: its approval cards are not tied to the run and do not stop its clock.
pub(crate) fn detached<F: std::future::Future>(f: F) -> impl std::future::Future<Output = F::Output> {
    DETACHED.scope(true, f)
}

/// How long the owner may hold a run's clock by leaving cards unanswered, in all.
const PAUSE_MAX: Duration = Duration::from_secs(4 * 3600);

/// The time one run has spent waiting for the owner's tap on a card. A run that asks and waits is not working: its 60 minute
/// limit must not run out while it waits (Nov 28 night: a job was stopped for "taking too long" with two cards open).
#[derive(Default)]
pub(crate) struct PauseClock {
    open: u32,
    since: Option<std::time::Instant>,
    done: Duration,
}

impl PauseClock {
    pub(crate) fn begin(&mut self) {
        if self.open == 0 {
            self.since = Some(std::time::Instant::now());
        }
        self.open += 1;
    }
    pub(crate) fn end(&mut self) {
        self.open = self.open.saturating_sub(1);
        if self.open == 0
            && let Some(s) = self.since.take()
        {
            self.done += s.elapsed();
        }
    }
    /// All the time spent waiting so far, including a wait that is still going on, up to `PAUSE_MAX`.
    pub(crate) fn paused(&self) -> Duration {
        (self.done + self.since.map(|s| s.elapsed()).unwrap_or_default()).min(PAUSE_MAX)
    }
}

/// Ends the run with "timeout" once it has worked for `timeout`: the time it waits for the owner's tap on a card is not counted.
async fn limit_timer(timeout: Duration, pause: Arc<Mutex<PauseClock>>, abort: watch::Sender<AbortReason>) {
    let started = std::time::Instant::now();
    loop {
        let limit = timeout + pause.lock().unwrap_or_else(|e| e.into_inner()).paused();
        let spent = started.elapsed();
        if spent >= limit {
            break;
        }
        tokio::time::sleep((limit - spent).max(Duration::from_millis(20))).await;
    }
    abort.send_if_modified(|r| r.get_or_insert("timeout") == &"timeout");
}

/// Ends one wait when dropped (also when the waiting call is cancelled).
pub(crate) struct PauseGuard(Option<Arc<Mutex<PauseClock>>>);

impl Drop for PauseGuard {
    fn drop(&mut self) {
        if let Some(p) = &self.0 {
            p.lock().unwrap_or_else(|e| e.into_inner()).end();
        }
    }
}

#[derive(Default)]
struct BotState {
    queue: VecDeque<Message>,
    draining: bool,
    run: Option<Run>,
}

/// Where a run is, for the Bot's reaction on the message you sent.
enum RunReaction {
    Started,
    Ended { error: bool, stopped: bool, answered: bool },
}

pub struct App {
    pub db: Db,
    pub cfg: Config,
    /// Every live update for the web app, as JSON text.
    pub tx: broadcast::Sender<String>,
    /// Each Bot's screen. None when this server has no display tools.
    pub screens: Option<Screens>,
    bots: Mutex<HashMap<String, BotState>>,
    /// Bots waiting on `botctl ask` or `botctl handoff`, by the message's id.
    waiters: Mutex<HashMap<i64, oneshot::Sender<String>>>,
    /// Retries in flight: the message that starts the run -> the Bot reply the next answer replaces (see features/revisions.rs).
    pub retries: Mutex<HashMap<i64, Turn>>,
    /// Each Bot's last turn: the message its last run answered and the bubbles that run wrote itself (never a line the server wrote on its own).
    pub turns: Mutex<HashMap<String, (i64, Vec<i64>)>>,
    closing: AtomicBool,
    /// Bots whose replies also go to Slack: the user last wrote to them there,
    /// or a routine started their current work.
    pub slack_routes: Mutex<std::collections::HashSet<String>>,
    /// Whether the user has taken control of a Bot's screen.
    pub controls: crate::control::Controls,
    /// Sign-ins shared by every Bot's browser. None when screens or agent-browser are off.
    pub logins: Option<crate::shared_logins::SharedLogins>,
    /// Plugins (Gmail, Calendar, Notion...) and their encrypted keys.
    pub plugins: crate::plugins::Plugins,
    /// Plugin actions the user just approved, by (Bot, tool). The forwarder lets each through once.
    pub mcp_grants: Mutex<HashMap<(String, String), std::time::Instant>>,
    /// Paid built-in tools: the OK is tied to a hash of the exact arguments the card showed.
    pub paid_grants: Mutex<HashMap<(String, String), (std::time::Instant, String)>>,
}

impl App {
    pub fn new(db: Db, cfg: Config, screens: Option<Screens>) -> Arc<App> {
        let logins = screens.as_ref().and_then(|_| crate::shared_logins::SharedLogins::from_env(&cfg.data_dir));
        let cfg_dir = cfg.data_dir.clone();
        Arc::new(App { db, cfg, tx: broadcast::channel(1024).0, screens, bots: Mutex::default(), waiters: Mutex::default(), closing: AtomicBool::new(false), slack_routes: Mutex::default(), controls: Default::default(), logins, plugins: crate::plugins::Plugins::open(&cfg_dir), retries: Mutex::default(), turns: Mutex::default(), mcp_grants: Mutex::default(), paid_grants: Mutex::default() })
    }

    pub fn is_running(&self, bot_id: &str) -> bool {
        self.state().get(bot_id).is_some_and(|s| s.run.is_some())
    }

    pub fn send(&self, v: Value) {
        let _ = self.tx.send(v.to_string());
    }

    fn state(&self) -> std::sync::MutexGuard<'_, HashMap<String, BotState>> {
        self.bots.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// What the web app sees for a Bot.
    pub fn bot_view(&self, b: &Bot) -> Value {
        let preview = self.db.last_message(&b.id).map(|m| {
            let t: String = crate::plain::plain_line(&m.text).chars().filter(|c| !"#*_`>[]".contains(*c)).collect();
            let t = adapters::short(&t);
            if t.is_empty() { m.question.and_then(|q| q["title"].as_str().map(String::from)).unwrap_or_default() } else { t }
        });
        let effort_view = adapters::supports_effort(&b.harness).then_some(b.effort.as_deref()).flatten();
        let mut v = json!({
            "id": b.id, "name": b.name, "color": b.color, "shape": b.shape, "harness": b.harness, "model": b.model, "effort": effort_view, "temper": b.temper,
            "provider": providers::of(b.provider.as_deref(), &b.harness).map(|p| p.id.as_str()),
            "providerLabel": providers::of(b.provider.as_deref(), &b.harness).map(|p| p.label.as_str()),
            "primary": b.primary, "hidden": b.hidden, "unread": b.unread, "createdAt": b.created_at, "preview": preview.unwrap_or_default(), "working": false,
            "control": self.controls.held(&b.id),
            "job": crate::features::bot_job(self, &b.id),
            "permissionMode": crate::features::settings::bot_permission_mode(self, &b.id).as_str(),
            "permissionOverride": crate::features::settings::bot_permission_override(self, &b.id).map(|m| m.as_str()),
            "defaultPermissionMode": crate::features::settings::permission_mode(self).as_str(),
        });
        // Sprint Bots: sent only for a Bot made for a Sprint, so other Bots' JSON stays as it was.
        let (sprint_id, let_go_at, choice) = self.db.bot_sprint(&b.id);
        if let Some(sid) = sprint_id {
            v["sprintId"] = json!(sid);
            v["sprintChoice"] = json!(choice);
            v["letGoAt"] = json!(let_go_at);
        }
        v["turn"] = self.turns.lock().unwrap().get(&b.id).map_or(Value::Null, |(ask, replies)| json!({ "ask": ask, "replies": replies }));
        if let Some(run) = self.state().get(&b.id).and_then(|s| s.run.as_ref()) {
            v["working"] = json!(true);
            v["status"] = json!(run.status);
            if !run.silent {
                v["draft"] = json!(run.draft);
            }
        }
        v
    }

    pub fn push_bot(&self, id: &str) {
        if let Some(b) = self.db.bot(id) {
            self.send(json!({ "type": "bot", "bot": self.bot_view(&b) }));
        }
    }

    pub fn push_message(&self, m: &Message) {
        let bot = self.db.bot(&m.bot_id).map(|b| self.bot_view(&b));
        self.send(json!({ "type": "message", "message": m, "bot": bot }));
    }

    pub fn push_message_turn(&self, m: &Message, turn_id: i64, turn_role: &str) {
        let bot = self.db.bot(&m.bot_id).map(|b| self.bot_view(&b));
        self.send(json!({ "type": "message", "message": m, "bot": bot, "turnId": turn_id, "turnRole": turn_role }));
    }

    /// Puts an emoji on a message (or takes it off) for `who` ("you" or a Bot id) and tells the app.
    /// Returns false when the message doesn't exist or already holds the most emoji it may.
    pub fn react(&self, message_id: i64, emoji: &str, who: &str, on: bool) -> bool {
        let Some(reactions) = self.db.set_reaction(message_id, emoji, who, on) else { return false };
        if let Some(m) = self.db.message(message_id) {
            self.send(json!({ "type": "reaction", "botId": m.bot_id, "messageId": message_id, "reactions": reactions }));
        }
        true
    }

    /// The Bot's own reactions to what you wrote: 👀 while it works. When it answers in the chat the 👀 just comes off (the answer is the sign)
    /// (⚠️ on an error; nothing when you stopped it or when the Bot answered in the chat: the answer is the sign). Only for messages you typed.
    fn react_to_run(&self, bot_id: &str, msg: &Message, state: RunReaction) {
        if msg.role != "user" {
            return;
        }
        match state {
            RunReaction::Started => {
                self.react(msg.id, "👀", bot_id, true);
            }
            RunReaction::Ended { error, stopped, answered } => {
                self.react(msg.id, "👀", bot_id, false);
                if error {
                    // No ⚠️ under your message: the error line below it already says so, and a mark there reads like a reaction someone added.
                } else if !stopped && !answered {
                    // No answer bubble (it became a job, a routine, or went to another Bot): the ✅ is the only sign it was handled.
                    self.react(msg.id, "✅", bot_id, true);
                }
            }
        }
    }

    pub fn bot_dir(&self, id: &str) -> PathBuf {
        self.cfg.data_dir.join("bots").join(id)
    }
    pub fn memory_file(&self, id: &str) -> PathBuf {
        self.bot_dir(id).join("MEMORY.md")
    }
    pub fn user_file(&self) -> PathBuf {
        self.cfg.data_dir.join("USER.md")
    }

    pub fn init_bot_files(&self, bot: &Bot) {
        let dir = self.bot_dir(&bot.id);
        let _ = std::fs::create_dir_all(&dir);
        crate::worker::share_with_worker(&dir, true);
        let bh = screen::bot_home(&self.cfg.workspace, &bot.name);
        screen::make_home(&bh);
        crate::worker::share_with_worker(&bh, true);
        let mem = self.memory_file(&bot.id);
        if !mem.exists() {
            let _ = std::fs::write(&mem, format!("# {}\n\n## Job\n\nNot set yet. Ask the user.\n\n## Rules\n\n## Work log\n", bot.name));
        }
        let user = self.user_file();
        if !user.exists() {
            let _ = std::fs::write(&user, format!("# About the user\n\n- Name: {}\n", self.cfg.user_name));
        }
    }

    /// A starter Bot's first memory: its job and rules, from the STARTER_BOTS file.
    pub fn write_starter_memory(&self, bot: &Bot, job: &str, rules: Vec<&str>) {
        let dir = self.bot_dir(&bot.id);
        let _ = std::fs::create_dir_all(&dir);
        crate::worker::share_with_worker(&dir, true);
        let rules: String = rules.iter().map(|r| format!("- {r}\n")).collect();
        let job = if job.trim().is_empty() { "Not set yet. Ask the user." } else { job.trim() };
        let _ = std::fs::write(self.memory_file(&bot.id), format!("# {}\n\n## Job\n\n{job}\n\n## Rules\n\n{rules}\n## Work log\n", bot.name));
    }

    pub fn set_turn(&self, bot_id: &str, ask: i64, replies: Vec<i64>) {
        self.turns.lock().unwrap().insert(bot_id.to_string(), (ask, replies));
    }

    pub fn enqueue(self: &Arc<Self>, msg: Message) {
        let bot_id = msg.bot_id.clone();
        let mut st = self.state();
        let s = st.entry(bot_id.clone()).or_default();
        if msg.role == "user" && crate::features::voice_v2::is_call_live(&bot_id) {
            let pos = s.queue.iter().rposition(|m| m.role == "user").map_or(0, |i| i + 1);
            s.queue.insert(pos, msg);
        } else {
            s.queue.push_back(msg);
        }
        if !s.draining {
            s.draining = true;
            tokio::spawn(self.clone().drain(bot_id));
        }
    }

    async fn drain(self: Arc<Self>, bot_id: String) {
        loop {
            if self.closing.load(Ordering::SeqCst) {
                return; // left as is: the next start picks it up
            }
            // Pop and "queue is empty, stop draining" happen under one lock, so nothing is dropped.
            let next = {
                let mut st = self.state();
                let m = st.get_mut(&bot_id).and_then(|s| s.queue.pop_front());
                if m.is_none() {
                    st.remove(&bot_id);
                }
                m
            };
            let Some(msg) = next else { break };
            // A module may keep a message from running (a room that is paused): it parks the message itself.
            if crate::features::veto_run(&self, &msg) {
                self.retries.lock().unwrap().remove(&msg.id); // a try that never starts must not leave its mark
                continue;
            }
            let prior = self.retries.lock().unwrap().get(&msg.id).map(|t| t.replies.clone()).unwrap_or_default();
            self.set_turn(&bot_id, msg.id, prior);
            let before = self.db.last_id();
            // SEATS: a seat's message (role "seat") is only tracked in the seat's own table.
            if msg.role == "seat" {
                crate::features::seats::started(&self, &msg);
            }
            if let Some(bot) = self.db.bot(&bot_id) {
                self.run_one(bot, &msg).await;
            }
            if msg.role == "seat" {
                crate::features::seats::finished(&self, &msg);
            }
            if self.closing.load(Ordering::SeqCst) {
                return; // left "running": the next start reports it
            }
            let swapped = self.retries.lock().unwrap().remove(&msg.id).is_some_and(|t| t.swapped);
            self.db.set_status(msg.id, "done");
            let replies = self.db.replies_after(&bot_id, before);
            self.react_to_run(&bot_id, &msg, RunReaction::Ended {
                error: replies.iter().any(|m| m.error && !m.stopped),
                stopped: replies.iter().any(|m| m.stopped),
                answered: swapped || replies.iter().any(|m| !m.error && !m.text.trim().is_empty() && m.text != "Done." && m.status.as_deref() != Some("held")), // the bare "Done." the app writes when a Bot said nothing is not an answer
            });
            if msg.role == "peer" {
                self.answer_peer(&msg, before);
            }
        }
        self.send(json!({ "type": "status", "botId": bot_id, "working": false }));
    }

    async fn run_one(self: &Arc<Self>, mut bot: Bot, msg: &Message) {
        if adapters::get(&bot.harness).is_none() {
            return self.say_to(msg, &bot.id, "I can't start because my AI tool isn't recognised. Pick another one in my details.", true);
        }
        if !adapters::usable(&bot.harness) {
            let text = "I can't ask you before risky actions with my current AI tool. Switch me to another one in my details.".to_string();
            return self.say_to(msg, &bot.id, &text, true);
        }
        let Some(provider) = providers::of(bot.provider.as_deref(), &bot.harness) else {
            return self.say_to(msg, &bot.id, "My AI provider isn't set up yet. Pick another one in my details.", true);
        };
        if let Some(why) = providers::not_ready(provider) {
            return self.say_to(msg, &bot.id, &format!("I can't run on {}: {why}", provider.label), true);
        }
        // SEATS: for a seat message, who is talking and the seat thread's own AI session. If the seat or the share is gone, the run does not start.
        let mut seat = if msg.role == "seat" { crate::features::seats::run_ctx(self, msg) } else { None };
        if msg.role == "seat" && seat.is_none() {
            return;
        }
        self.init_bot_files(&bot);
        self.db.set_status(msg.id, "running");
        self.react_to_run(&bot.id, msg, RunReaction::Started);
        crate::features::run_started(self, &bot, msg);
        let started_at = crate::db::now();
        let held = (msg.role == "routine" || msg.role == "room" || msg.role == "huddle" || msg.role == "group") && crate::features::hold_replies(self, msg);
        let mut summary = crate::features::RunSummary { message_id: msg.id, role: msg.role.clone(), started_at, silent: msg.hidden, ..Default::default() };
        let from = || msg.from_bot.as_deref().and_then(|id| self.db.bot(id)).map(|b| format!("{} (id {})", b.name, b.id)).unwrap_or("another Bot".into());
        let prompt = match msg.role.as_str() {
            "routine" => format!("(Scheduled routine) {}\n\nIf there is nothing new worth telling the user, reply with exactly NOTHING.", msg.bot_text()),
            "peer" => format!("(Message from {}, another Bot. Your reply goes back to them, not the user.)\n\n{}", from(), msg.bot_text()),
            "reply" => format!("(Reply from {} to what you asked earlier. Tell the user what matters.)\n\n{}", from(), msg.bot_text()),
            "room" | "huddle" | "group" => msg.text.clone(), // the rooms, huddles and groups modules build the whole prompt
            "card" => format!("(The answer to a card you posted came after your command stopped waiting.)\n\n{}", msg.bot_text()),
            // SEATS: the first line says who is talking; it is built from the seat's row, never from the message text.
            "seat" => seat.as_ref().map(|s| s.prompt(&msg.text)).unwrap_or_default(),
            _ => match self.retries.lock().unwrap().get(&msg.id).map(|t| t.note.clone()).filter(|n| !n.is_empty()) {
                Some(note) => format!("{note}\n\n{}", msg.bot_text()),
                None => msg.bot_text().to_string(),
            },
        };
        // Memory: the few notes that fit a user's message (never fails a run; none means no change).
        let prompt = match crate::features::recall::notes_for(self, &bot, msg).await {
            Some(notes) => format!("{prompt}\n\n{notes}"),
            None => prompt,
        };
        // A Huddle run starts a fresh harness session: the Bot's chat history is neither read
        // (no resume) nor written (its session id stays). The prompt carries all a Huddle needs.
        let fresh = msg.role == "huddle" || msg.role == "group" || msg.hidden; // a feed run never reads or writes the Bot's own conversation
        let on_call = crate::features::voice_v2::is_call_live(&bot.id) && !fresh && seat.is_none();
        let use_warm = on_call || (msg.role == "group" && crate::features::voice_v2::is_warm_wanted(&bot.id) && seat.is_none());
        let prompt = if on_call && msg.role == "user" {
            format!("{}\n\n{prompt}", crate::features::voice_v2::live_turn_prefix())
        } else {
            prompt
        };
        let mut run_session: Option<String> = None;

        for attempt in 0..2 {
            let run_token = (msg.role == "seat").then(new_run_token);
            let (abort_tx, abort_rx) = watch::channel(None);
            let pause: Arc<Mutex<PauseClock>> = Default::default();
            self.state().entry(bot.id.clone()).or_default().run =
                Some(Run { abort: abort_tx.clone(), status: "Working".into(), draft: String::new(), msg_id: msg.id, role: msg.role.clone(), held, silent: msg.hidden, token: run_token.clone(), provider: provider.id.clone(), pause: pause.clone(), started: std::time::Instant::now(), last_said: std::time::Instant::now() });
            self.send(json!({ "type": "status", "botId": bot.id, "working": true, "status": "Working" }));
            let timeout = self.cfg.run_timeout;
            let timer = tokio::spawn(limit_timer(timeout, pause.clone(), abort_tx.clone()));

            let session_id = if let Some(s) = &seat {
                s.session_id.clone()
            } else if fresh {
                None
            } else {
                self.session_for_rules(&bot)
            };
            let effort = if adapters::supports_effort(&bot.harness) {
                bot.effort.clone().or_else(|| use_warm.then(|| "low".into()))
            } else {
                None
            };
            let (input, run_model) = self
                .build_run_input(&bot, provider, prompt.clone(), session_id, run_token.as_deref(), seat.as_ref(), effort)
                .await;

            let mut errors: Vec<String> = Vec::new();
            let mut replies = 0;
            let id = bot.id.clone();
            let on_event = |e: AgentEvent| match e {
                AgentEvent::Session(s) if seat.is_some() => {
                    crate::features::seats::save_session(self, msg, &s); // SEATS: saved to the seat thread only
                }
                AgentEvent::Session(s) if fresh => run_session = Some(s),
                AgentEvent::Session(s) => {
                    if self.db.bot(&id).and_then(|b| b.session_id).as_deref() != Some(&s) {
                        self.db.update_bot(&id, BotPatch { session_id: Some(Some(s)), ..Default::default() });
                    }
                }
                AgentEvent::TextDelta(t) => {
                    let draft = self.with_run(&id, |r| { r.draft.push_str(&t); r.draft.clone() });
                    // SEATS: a seat's reply never streams into the owner's live chat.
                    if !msg.hidden && msg.role != "seat" {
                        self.send(json!({ "type": "draft", "botId": id, "turnId": msg.id, "text": draft }));
                    }
                }
                AgentEvent::Text(t) => {
                    self.with_run(&id, |r| { r.draft.clear(); r.last_said = std::time::Instant::now(); });
                    if msg.role == "routine" && is_nothing(&t) {
                        summary.nothing = true;
                    } else {
                        replies += 1;
                        self.say(&id, &t, false);
                    }
                }
                AgentEvent::Usage(mut u) => {
                    // Claude Code reports the resumed session's running total: keep this run's part.
                    if bot.harness == "claude"
                        && let (Some(t), Some(s)) = (u.cost_usd, if fresh { run_session.clone() } else if seat.is_some() { crate::features::seats::session_of(self, msg) } else { self.db.bot(&id).and_then(|b| b.session_id) })
                    {
                        u.cost_usd = Some(self.db.session_cost_delta(&s, t));
                    }
                    // The provider's own prices, not the harness's Claude-priced guess.
                    u.cost_usd = providers::cost(provider, run_model.as_deref(), &u, crate::db::now());
                    u.provider = Some(provider.id.clone());
                    if let Some(c) = u.cost_usd {
                        *summary.cost_usd.get_or_insert(0.0) += c;
                    }
                    crate::features::usage(self, &id, &u);
                }
                AgentEvent::Tool { name, detail } => {
                    crate::features::tool(self, &id, &name);
                    let status = tool_label(&name, &detail);
                    crate::features::activity::tool_step(self, &id, msg.id, &status);
                    self.with_run(&id, |r| r.status = status.clone());
                    self.send(json!({ "type": "status", "botId": id, "working": true, "status": status }));
                    // A long run that has not written a line for a while says where it is, so the owner never has to ask.
                    if let Some(line) = self.progress_line(&id, &status) {
                        self.say(&id, &line, false);
                    }
                }
                AgentEvent::Error(m) => errors.push(m),
                AgentEvent::Info { kind, value } => crate::features::harness_info(self, &id, &bot.harness, kind, &value),
            };
            if use_warm {
                adapters::warm::run_turn(&bot.id, &bot.harness, input, abort_rx.clone(), on_event).await;
            } else {
                adapters::run(adapters::get(&bot.harness).unwrap(), input, abort_rx.clone(), on_event).await;
            }
            timer.abort();
            self.push_logins(&id).await; // sign-ins from this task reach the other Bots
            // Done running. The stream may have ended without a final block: keep what was streamed.
            let draft = self.with_run(&id, |r| std::mem::take(&mut r.draft));
            if msg.role == "routine" && is_nothing(&draft) {
                summary.nothing = true;
            } else if !draft.trim().is_empty() {
                replies += 1;
                if abort_rx.borrow().is_some() {
                    self.end_swap(&id); // stopped or timed out: the cut-off words go below, the old answer stays
                }
                self.say(&id, &draft, false);
            }

            // The harness lost its session (e.g. its files were wiped): start fresh once.
            let lost = errors.iter().any(|m| {
                let m = m.to_lowercase();
                m.contains("no conversation found")
                    || ((m.contains("session") || m.contains("conversation"))
                        && (m.contains("not found") || m.contains("no such") || m.contains("does not exist")))
            });
            if lost && !fresh && seat.as_ref().map_or(bot.session_id.is_some(), |s| s.session_id.is_some()) && replies == 0 && attempt == 0 {
                if let Some(s) = seat.as_mut() {
                    // SEATS: only the seat thread's session is dropped.
                    crate::features::seats::clear_session(self, msg);
                    s.session_id = None;
                } else {
                    self.db.update_bot(&id, BotPatch { session_id: Some(None), ..Default::default() });
                    bot.session_id = None;
                }
                continue;
            }

            let reason = *abort_rx.borrow();
            match reason {
                Some("shutdown") => {}
                Some("stopped") => {
                    summary.error = Some("Stopped".into());
                    summary.stopped = Some("owner");
                    self.say_stopped(&id, "Stopped.")
                }
                // A room hit its budget: the run ends quietly, the room page tells the owner.
                Some("room") => {
                    summary.error = Some("Stopped: the sprint reached its budget".into());
                    summary.stopped = Some("budget");
                }
                // A group chat's burst hit its cost cap (or the owner stopped it): the run ends quietly.
                Some("burst") => {
                    summary.error = Some("Stopped: the burst ended".into());
                    summary.stopped = Some("budget");
                }
                Some("timeout") => {
                    let mins = self.cfg.run_timeout.as_secs() / 60;
                    summary.error = Some(format!("Hit the {mins} minute limit"));
                    self.say(&id, &format!("I hit the {mins} minute limit for one task and stopped."), true)
                }
                _ if !errors.is_empty() => {
                    summary.error = Some(errors.join(" "));
                    // Refused at a usage limit: a calm stop, not a failure (its job restarts at the reset, see `limits`).
                    if crate::features::limits::refused_run(self, msg.id).is_some() {
                        summary.stopped = Some("limit");
                        self.say_stopped(&id, "Paused: the usage limit was reached.")
                    } else {
                        let raw = errors.join("\n\n");
                        let (line, passing) = plain_error_kind(&raw);
                        self.say_as(&id, &line, true, false, Some((raw.as_str(), passing)))
                    }
                }
                // Something you typed that got no answer text: the ✅ on your message is the sign, so no bare "Done." bubble.
                _ if replies == 0 && !summary.nothing && msg.role != "user" && msg.role != "card" => self.say(&id, "Done.", false),
                _ => {}
            }
            self.state().get_mut(&id).and_then(|s| s.run.take());
            // A card this run was waiting on cannot be answered for it any more: it is closed as expired, so a tap later does nothing.
            if reason != Some("shutdown") {
                self.expire_run_cards(&id, started_at);
            }
            summary.replies = replies;
            summary.finished_at = crate::db::now();
            crate::features::grants::end_task(&id);
            if reason != Some("shutdown") {
                crate::features::run_finished(self, &id, &summary);
            }
            return;
        }
    }

    async fn build_run_env(
        &self,
        bot: &Bot,
        provider: &providers::Provider,
        model: Option<&str>,
        run_token: Option<&str>,
        seat: Option<&crate::features::seats::RunCtx>,
        inherit_apps: bool,
    ) -> HashMap<String, String> {
        let bot_token = self.db.bot_token(&bot.id).unwrap_or_default();
        let mut env = HashMap::from([
            ("BOT_ID".to_string(), bot.id.clone()),
            ("BOT_API".to_string(), self.cfg.api_url.clone()),
            ("BOT_TOKEN".to_string(), run_token.map(str::to_string).unwrap_or_else(|| bot_token.clone())),
            ("BOTCTL".to_string(), self.cfg.bin_dir.join("botctl").display().to_string()),
        ]);
        let proxy = format!("{}/api/llm/{}", self.cfg.api_url, bot.id);
        env.extend(providers::run_env(provider, model, &proxy, run_token.unwrap_or(&bot_token)));
        let path = std::env::var("PATH").unwrap_or_default();
        env.insert("PATH".into(), format!("{}:{path}", self.cfg.bin_dir.display()));
        if run_token.is_none()
            && let Some((k, v)) = crate::features::websearch_relay::env_for(&bot.id, &bot_token)
        {
            env.insert(k, v);
        }
        env.insert("PYTHONDONTWRITEBYTECODE".into(), "1".into());
        env.insert("PYTHONPYCACHEPREFIX".into(), self.cfg.data_dir.join("pycache").display().to_string());
        if std::path::Path::new("/usr/local/bin/bot-chrome").is_file() {
            env.insert("PUPPETEER_EXECUTABLE_PATH".into(), "/usr/local/bin/bot-chrome".into());
            env.insert("CHROME_PATH".into(), "/usr/local/bin/bot-chrome".into());
        }
        if let Some(screens) = &self.screens
            && crate::features::membership::is_pro(self)
            && let Some(info) = screens.ensure(&bot.id, &bot.name, |id| self.is_running(id)).await
        {
            env.extend(screen::bot_env(&info, &bot.id, &self.bot_dir(&bot.id)));
        }
        if let Some(sc) = seat {
            env.extend(sc.config_env(self, &bot.id));
        }
        for (k, v) in crate::features::inherit::extra_env(&bot.harness, inherit_apps) {
            env.insert(k.to_string(), v.to_string());
        }
        env
    }

    async fn build_run_input(
        &self,
        bot: &Bot,
        provider: &providers::Provider,
        prompt: String,
        session_id: Option<String>,
        run_token: Option<&str>,
        seat: Option<&crate::features::seats::RunCtx>,
        effort: Option<String>,
    ) -> (RunInput, Option<String>) {
        let model = bot.model.clone().or_else(|| providers::default_model(provider));
        let inherit_apps = crate::features::inherit::enabled(self, bot);
        let mut env = self.build_run_env(bot, provider, model.as_deref(), run_token, seat, inherit_apps).await;
        env.entry("WORKSPACE_DIR".to_string()).or_insert_with(|| self.cfg.workspace.display().to_string());
        let (mcp_config, mcp_ids) = self.write_mcp_config(&bot.id);
        if !mcp_ids.is_empty() {
            env.insert("BOT_MCP_SERVERS".to_string(), mcp_ids.join(","));
        }
        let input = RunInput {
            prompt,
            system: self.system_prompt(bot),
            session_id,
            cwd: self.cfg.workspace.clone(),
            model: model.clone(),
            effort: if adapters::supports_effort(&bot.harness) { effort } else { None },
            env,
            state_dir: self.bot_dir(&bot.id),
            mcp_config,
            inherit_apps,
        };
        (input, model)
    }

    pub async fn prewarm_voice(self: &Arc<Self>, bot_id: &str) {
        if self.closing.load(Ordering::SeqCst)
            || self.is_running(bot_id)
            || !crate::features::voice_v2::is_warm_wanted(bot_id)
        {
            return;
        }
        let Some(bot) = self.db.bot(bot_id) else { return };
        if !adapters::usable(&bot.harness) {
            return;
        }
        let Some(provider) = providers::of(bot.provider.as_deref(), &bot.harness) else { return };
        if providers::not_ready(provider).is_some() {
            return;
        }
        let effort = if adapters::supports_effort(&bot.harness) {
            bot.effort.clone().or_else(|| Some("low".into()))
        } else {
            None
        };
        let session_id = if crate::features::voice_v2::is_call_live(bot_id) {
            self.session_for_rules(&bot)
        } else {
            None
        };
        let (input, _) = self
            .build_run_input(&bot, provider, String::new(), session_id, None, None, effort)
            .await;
        if self.closing.load(Ordering::SeqCst)
            || self.is_running(bot_id)
            || !crate::features::voice_v2::is_warm_wanted(bot_id)
        {
            return;
        }
        adapters::warm::prewarm(&bot.id, &bot.harness, input);
    }

    /// Holds the Bot's current run clock while a command waits (a `finish_later` wait): the run is blocked on the owner's answer then.
    pub(crate) fn hold_clock(&self, bot_id: &str) -> PauseGuard {
        let clock = self.state().get(bot_id).and_then(|s| s.run.as_ref().map(|r| r.pause.clone()));
        if let Some(c) = &clock {
            c.lock().unwrap_or_else(|e| e.into_inner()).begin();
        }
        PauseGuard(clock)
    }

    /// The progress line for a run in an owner's chat that has been silent for `PROGRESS_EVERY` while it works, else None. Marks the run as
    /// having just spoken. Never for a hidden, held or quiet run, a routine, a seat, a Huddle, a group burst or a voice call.
    fn progress_line(&self, bot_id: &str, status: &str) -> Option<String> {
        // Only for something the owner typed (a call's words are not typed), and never while a try-again waits to swap its old answer
        // (a progress line would be taken for the new answer).
        let msg_id = self.with_run(bot_id, |r| r.msg_id);
        if !crate::features::spinup::owner_typed(self, msg_id) || self.retries.lock().unwrap().get(&msg_id).is_some_and(|t| !t.swapped && !t.replies.is_empty()) {
            return None;
        }
        self.with_run(bot_id, |r| {
            if r.held || r.silent || !["user", "card", "room"].contains(&r.role.as_str()) || r.last_said.elapsed() < PROGRESS_EVERY {
                return None;
            }
            r.last_said = std::time::Instant::now();
            let mins = (r.started.elapsed().as_secs() / 60).max(1);
            // Plain words only: the verb of the step, never the command or the path.
            let what = match status.split(':').next().unwrap_or("").trim() {
                "Running" | "Working on it" => "working on it",
                "Reading" => "reading files",
                "Editing" => "editing files",
                "Searching" => "searching",
                "Browsing" => "browsing the web",
                _ => "still going",
            };
            Some(format!("Still working ({mins} min in): {what}."))
        })
    }

    /// Closes as expired the approval cards a run left open when it ended (its harness is gone, so nobody waits for the answer).
    fn expire_run_cards(&self, bot_id: &str, since: i64) {
        let open: Vec<Message> = self.db.cards_since(bot_id, since).into_iter().filter(|m| m.question.as_ref().is_some_and(|q| q["approval"] == json!(true) && q["detached"] != json!(true) && !q["picked"].is_number() && q["expired"] != json!(true))).collect();
        for m in open {
            let Some(mut q) = m.question.clone() else { continue };
            self.waiters.lock().unwrap().remove(&m.id);
            let deny = q["options"].as_array().and_then(|o| o.iter().position(|x| x == "Deny")).unwrap_or(1);
            q["picked"] = json!(deny);
            q["expired"] = json!(true);
            q["runEnded"] = json!(true);
            self.db.set_question(m.id, &q);
            if let Some(m) = self.db.message(m.id) {
                self.push_message(&m);
                crate::features::card_answered(self, &m, "expired");
            }
        }
    }

    /// True while the Bot runs a task or has one waiting.
    pub fn is_working(&self, bot_id: &str) -> bool {
        self.state().get(bot_id).is_some_and(|s| s.run.is_some() || !s.queue.is_empty())
    }

    /// True while this Bot's current task is a team seat's message (what it says goes to that seat, not the owner).
    pub(crate) fn is_seat_run(&self, bot_id: &str) -> bool {
        self.with_run(bot_id, |r| r.role == "seat")
    }

    fn with_run<T: Default>(&self, bot_id: &str, f: impl FnOnce(&mut Run) -> T) -> T {
        self.state().get_mut(bot_id).and_then(|s| s.run.as_mut()).map(f).unwrap_or_default()
    }

    /// Writes this Bot's plugin list for the harness and returns its connected server IDs.
    /// The file holds addresses on botd only, never keys.
    fn write_mcp_config(&self, bot_id: &str) -> (Option<PathBuf>, Vec<String>) {
        let botctl = self.cfg.bin_dir.join("botctl").display().to_string();
        let path = self.bot_dir(bot_id).join("mcp.json");
        match self.plugins.mcp_config(bot_id, &self.cfg.api_url, &botctl) {
            Some(c) => {
                let ids = c["mcpServers"]
                    .as_object()
                    .map(|m| m.keys().cloned().collect())
                    .unwrap_or_default();
                let written = std::fs::write(&path, c.to_string()).ok().map(|_| {
                    crate::worker::chmod_group_readable(&path);
                    path
                });
                (written, ids)
            }
            None => {
                let _ = std::fs::remove_file(&path);
                (None, Vec::new())
            }
        }
    }

    /// The plugins part of a Bot's system prompt.
    fn plugins_prompt(&self, bot_id: &str) -> String {
        let names = self.plugins.names_for(bot_id);
        let list = if names.is_empty() {
            "- None connected yet.".to_string()
        } else {
            names.iter().map(|(id, name)| format!("- {name}: tools named mcp__{id}__...")).collect::<Vec<_>>().join("\n")
        };
        format!(
            "\n## Plugins (connected apps)\n{list}\n- Use a plugin before the browser when one fits. When the user has more than one account of an app (e.g. Gmail (Work) and Gmail (Personal)), use the one they mean; if it isn't clear, ask.\n- If a job needs an app that isn't connected, tell the user to add it in Apps (the plug button at the foot of the left column; on a phone, the menu under their picture). Never ask for passwords or keys in chat.\n- For apps the user added by address: {}\n",
            crate::plugins::CUSTOM_DATA_NOTE
        )
    }

    /// The environment that points browser tools at this Bot's screen and profile.
    pub(crate) async fn browser_env(&self, bot_id: &str) -> Option<HashMap<String, String>> {
        let info = self.screens.as_ref()?.current(bot_id).await?; // never start a screen just for this
        let mut env = screen::bot_env(&info, bot_id, &self.bot_dir(bot_id));
        if let Ok(dir) = std::env::var("AGENT_BROWSER_SKILLS_DIR") {
            env.insert("AGENT_BROWSER_SKILLS_DIR".into(), dir);
        }
        Some(env)
    }

    /// Shares this Bot's sign-ins with the other Bots.
    pub async fn push_logins(&self, bot_id: &str) {
        if let Some(l) = &self.logins
            && let Some(env) = self.browser_env(bot_id).await
        {
            l.push(bot_id, &env).await;
        }
    }

    /// Brings the other Bots' sign-ins into this Bot's browser.
    pub async fn pull_logins(&self, bot_id: &str) {
        if let Some(l) = &self.logins
            && let Some(env) = self.browser_env(bot_id).await
        {
            l.pull(bot_id, &env).await;
        }
    }

    /// Changes the "what it's doing" line under a working Bot.
    pub fn set_status(&self, bot_id: &str, status: &str) {
        if self.with_run(bot_id, |r| { r.status = status.into(); true }) {
            self.send(json!({ "type": "status", "botId": bot_id, "working": true, "status": status }));
        }
    }

    /// The handoff card this Bot is still waiting on, if any.
    pub fn pending_handoff(&self, bot_id: &str) -> Option<i64> {
        let ids: Vec<i64> = self.waiters.lock().unwrap().keys().copied().collect();
        ids.into_iter().filter(|id| {
            self.db.message(*id).is_some_and(|m| m.bot_id == bot_id && m.question.is_some_and(|q| q["handoff"] == json!(true) && !q["picked"].is_number()))
        }).max()
    }

    /// Another Bot asks this one something. Resolves with the reply, or None if it
    /// takes longer than `wait`; then the reply is delivered to the asker later.
    pub async fn ask(self: &Arc<Self>, from: &Bot, to: &Bot, text: &str, wait: Duration) -> Option<String> {
        // The chat shows a short line; the whole brief is one tap away ("Show all"), never cut off.
        let shown = crate::features::lanes::cut_at_word(&text, 140);
        let msg = self.db.add_message_plain_from(&to.id, "peer", &shown, text, None, Some("queued"), Some(&from.id));
        let (tx, rx) = oneshot::channel();
        self.waiters.lock().unwrap().insert(msg.id, tx);
        self.push_message(&msg);
        self.enqueue(msg.clone());
        let reply = tokio::time::timeout(wait, rx).await.ok().and_then(Result::ok);
        if reply.is_none() {
            self.waiters.lock().unwrap().remove(&msg.id);
        }
        reply
    }

    /// The Bot needs the user on its screen (a login, 2FA, a CAPTCHA). Posts a card
    /// with "Done" and waits for the answer, or None after `wait`; then the answer
    /// reaches the Bot later as a normal message.
    pub async fn handoff(&self, bot: &Bot, text: &str, wait: Duration) -> Option<String> {
        let q = json!({ "title": text, "options": ["Done", "I can't right now"], "handoff": true });
        let m = self.post_card(&bot.id, &q);
        let rx = self.add_waiter(m.id);
        let answer = tokio::time::timeout(wait, rx).await.ok().and_then(Result::ok);
        if answer.is_none() {
            self.waiters.lock().unwrap().remove(&m.id);
        }
        answer
    }

    /// The Bot wants to do something that needs the user's OK. Posts an Approve / Deny card
    /// and waits. `extra` is merged into the card (e.g. `rule`, or more `options` for batch
    /// approvals). Returns the picked option's label, or None when nobody answered within
    /// `wait` (counts as Deny, and the card says so).
    pub async fn approve(&self, bot: &Bot, what: &str, detail: &str, extra: Value, wait: Duration) -> Option<String> {
        let expires = crate::db::now() + wait.as_millis() as i64;
        let detached = DETACHED.try_with(|d| *d).unwrap_or(false);
        let mut q = json!({ "title": what, "detail": detail, "options": ["Approve", "Deny"], "approval": true, "expiresAt": expires });
        if let (Some(q), Some(e)) = (q.as_object_mut(), extra.as_object()) {
            for (k, v) in e {
                q.insert(k.clone(), v.clone());
            }
        }
        if detached {
            q["detached"] = json!(true);
        }
        let m = self.post_card(&bot.id, &q);
        let rx = self.add_waiter(m.id);
        let before = if detached { String::new() } else { self.with_run(&bot.id, |r| std::mem::replace(&mut r.status, "Needs you".into())) };
        if !detached {
            self.send(json!({ "type": "status", "botId": bot.id, "working": true, "status": "Needs you" }));
        }
        // While the run waits for the owner its time limit stands still.
        // (Not for a card that goes on after the run stopped waiting: the run is working again then.)
        let clock = if detached { None } else { self.state().get(&bot.id).and_then(|s| s.run.as_ref().map(|r| r.pause.clone())) };
        if let Some(c) = &clock {
            c.lock().unwrap_or_else(|e| e.into_inner()).begin();
        }
        let _held = PauseGuard(clock);
        let answer = tokio::time::timeout(wait, rx).await.ok().and_then(Result::ok);
        if !before.is_empty() {
            self.with_run(&bot.id, |r| r.status = before.clone());
            self.send(json!({ "type": "status", "botId": bot.id, "working": true, "status": before }));
        }
        if answer.is_none() {
            self.waiters.lock().unwrap().remove(&m.id);
            // The card as it is stored now (a seat run's card was changed when it was posted: keep its "asked by" and plain options).
            let mut q = self.db.message(m.id).and_then(|s| s.question).unwrap_or(q);
            let deny = q["options"].as_array().and_then(|o| o.iter().position(|x| x == "Deny")).unwrap_or(1);
            q["picked"] = json!(deny);
            q["expired"] = json!(true);
            self.db.set_question(m.id, &q);
            if let Some(m) = self.db.message(m.id) {
                self.push_message(&m);
                crate::features::card_answered(self, &m, "expired");
            }
        }
        answer
    }

    /// Posts a card (a Bot message with a `question`) and marks the Bot unread. Modules use
    /// this for their own cards; pair it with `add_waiter` to wait for the answer.
    pub fn post_card(&self, bot_id: &str, q: &Value) -> Message {
        // SEATS: a card raised during a seat run goes to the owner, marked "asked by <seat>", with no standing-permission options.
        let tagged = crate::features::seats::tag_card(self, bot_id, q);
        let q = tagged.as_ref().unwrap_or(q);
        let m = self.db.add_message(bot_id, "bot", "", Some(q), false, None);
        self.end_swap(bot_id);
        self.db.update_bot(bot_id, BotPatch { unread: Some(true), ..Default::default() });
        self.push_message(&m);
        crate::features::card_posted(self, &m);
        m
    }

    /// Something (usually a Bot's `botctl` call) waits for the answer to card `message_id`.
    pub fn add_waiter(&self, message_id: i64) -> oneshot::Receiver<String> {
        let (tx, rx) = oneshot::channel();
        self.waiters.lock().unwrap().insert(message_id, tx);
        rx
    }

    /// Takes the waiter for card `message_id`, if one is still waiting. Send the answer on it.
    #[allow(dead_code)] // for modules' own cards
    pub fn take_waiter(&self, message_id: i64) -> Option<oneshot::Sender<String>> {
        self.waiters.lock().unwrap().remove(&message_id)
    }

    /// True while any Bot is working on a seat's message (the seat gate checks this first, so owner runs pay nothing).
    #[cfg(feature = "saas")]
    pub fn any_seat_run(&self) -> bool {
        self.state().values().any(|s| s.run.as_ref().is_some_and(|r| r.role == "seat"))
    }

    /// The (negative) run message ids of every seat run going now, one per Bot.
    #[cfg(feature = "saas")]
    pub fn seat_run_msg_ids(&self) -> Vec<i64> {
        self.state().values().filter_map(|s| s.run.as_ref()).filter(|r| r.role == "seat").map(|r| r.msg_id).collect()
    }

    /// The Bot whose seat run holds this token, if that run is going now.
    pub fn seat_run_bot(&self, token: &str) -> Option<String> {
        self.state().iter().find(|(_, s)| s.run.as_ref().and_then(|r| r.token.as_deref()).is_some_and(|t| crate::same(t.as_bytes(), token.as_bytes()))).map(|(id, _)| id.clone())
    }

    /// The token of the seat run going on this Bot (tests).
    #[cfg(test)]
    pub fn seat_run_token(&self, bot_id: &str) -> Option<String> {
        self.state().get(bot_id).and_then(|s| s.run.as_ref()).and_then(|r| r.token.clone())
    }

    /// The AI provider a Bot's AI calls go to right now: the one its running job started on (a switch applies from the next job),
    /// else the Bot's own setting.
    pub fn call_provider(&self, bot: &Bot) -> Option<&'static providers::Provider> {
        let pinned = self.state().get(&bot.id).and_then(|s| s.run.as_ref()).map(|r| r.provider.clone()).filter(|p| !p.is_empty());
        match pinned.as_deref() {
            // A job whose provider is gone (removed meanwhile) is refused, never billed to the new setting.
            Some(id) => providers::get(id),
            None => providers::of(bot.provider.as_deref(), &bot.harness),
        }
    }

    /// The provider the Bot's running job started on, if it is working and the job pinned one.
    pub fn run_provider(&self, bot_id: &str) -> Option<String> {
        self.state().get(bot_id).and_then(|s| s.run.as_ref()).map(|r| r.provider.clone()).filter(|p| !p.is_empty())
    }

    /// Pins a pretend run to a provider (tests).
    #[cfg(test)]
    pub fn set_run_provider(&self, bot_id: &str, provider: &str) {
        if let Some(r) = self.state().get_mut(bot_id).and_then(|s| s.run.as_mut()) {
            r.provider = provider.into();
        }
    }

    /// The message that started the Bot's current task, if it's working.
    #[allow(dead_code)] // for modules
    pub fn current_task(&self, bot_id: &str) -> Option<(i64, String)> {
        self.state().get(bot_id).and_then(|s| s.run.as_ref()).map(|r| (r.msg_id, r.role.clone()))
    }

    /// A message from the user (web app or Slack), maybe answering a card.
    /// `by_user` is false for callers holding only the Bots' token: they can't answer approvals.
    /// Errors carry an HTTP status code.
    pub fn user_message(self: &Arc<Self>, bot_id: &str, text: &str, answer: Option<(i64, Option<u64>)>, by_user: bool) -> Result<Message, (u16, String)> {
        self.user_message_typed(bot_id, text, answer, by_user, false)
    }

    /// A message from the owner whose chat bubble is plain (`shown`) while the Bot reads `for_bot`: the app uses it when a
    /// button sends the Bot a request that needs commands or numbers the owner should never see.
    pub fn user_message_plain(self: &Arc<Self>, bot_id: &str, shown: &str, for_bot: &str, kind: Option<&str>) -> Result<Message, (u16, String)> {
        let shown: String = shown.trim().chars().take(100_000).collect();
        if shown.is_empty() {
            return Err((400, "Text is required".into()));
        }
        let msg = self.db.add_message_plain(bot_id, "user", &shown, for_bot.trim(), kind, Some("queued"));
        self.push_message(&msg);
        self.enqueue(msg.clone());
        Ok(msg)
    }

    /// Like `user_message`. `typed` is true only when the owner typed these words themselves (the chat box,
    /// Slack): the message is then remembered as the owner's own, which lets the head Bot's run it starts
    /// spin up a Sprint or Huddle without a card (see `features::spinup`). Never set it for a message
    /// the server wrote on the owner's behalf.
    pub fn user_message_typed(self: &Arc<Self>, bot_id: &str, text: &str, answer: Option<(i64, Option<u64>)>, by_user: bool, typed: bool) -> Result<Message, (u16, String)> {
        let text = text.trim();
        if text.is_empty() {
            return Err((400, "Text is required".into()));
        }
        let text: String = text.chars().take(100_000).collect();
        if by_user && answer.is_none() {
            crate::features::waiting::park_for_standdown(self, bot_id, &text);
        }
        let card = answer.and_then(|(mid, _)| self.db.message(mid)).filter(|m| m.bot_id == bot_id);
        // Answering an approval card: only the user can, and only while the Bot still waits.
        if let Some(mut q) = card.as_ref().and_then(|m| m.question.clone()).filter(|q| q["approval"] == json!(true)) {
            let mid = card.as_ref().unwrap().id;
            if !by_user {
                return Err((403, "Only the user can answer an approval card".into()));
            }
            if q["picked"].is_number() {
                return Err((409, "This approval was already answered or expired".into()));
            }
            let options: Vec<String> = q["options"].as_array().map(|o| o.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            let opt = answer.and_then(|a| a.1).filter(|o| (*o as usize) < options.len()).ok_or((400, "Pick one of the card's options".to_string()))?;
            let tx = if q["bridgeRunId"].is_string() || q["notionSyncBatch"].is_string() || q["notionConflictPage"].is_string() {
                None
            } else {
                Some(self.take_approval(mid).ok_or((409, "The Bot stopped waiting for this approval".to_string()))?)
            };
            q["picked"] = json!(opt);
            self.db.set_question(mid, &q);
            let answer = options[opt as usize].clone();
            if let Some(m) = self.db.message(mid) {
                self.push_message(&m);
                crate::features::card_answered(self, &m, &answer);
                if q["bridgeRunId"].is_string() {
                    crate::features::workflow_bridge::on_approval_answered(self, &m, &answer);
                }
            }
            let answer = answer.as_str();
            let msg = self.db.add_message(bot_id, "user", answer, None, false, Some("done"));
            self.push_message(&msg);
            if let Some(tx) = tx {
                let _ = tx.send(answer.into());
            }
            return Ok(msg);
        }
        // A rooms Needs you card: any answer, a pick or typed text, is the room's answer. The rooms module
        // delivers it as a note and closes the card, the piece and the Today item, so the Bot wakes once.
        if let Some(m) = &card
            && let Some(mut q) = m.question.clone().filter(|q| q.get("room").is_some_and(|r| !r.is_null()) && !q["loginForm"].is_object())
        {
            if !by_user {
                return Err((403, "Only the user can answer this card".into()));
            }
            if q["picked"].is_number() {
                return Err((409, "This card was already answered".into()));
            }
            let options = q["options"].as_array().map_or(0, |o| o.len()) as u64;
            let opt = answer.and_then(|a| a.1).filter(|o| *o < options);
            // A typed answer has no option: it is marked as answered with a place past the last option.
            q["picked"] = json!(opt.unwrap_or(options));
            if opt.is_none() {
                q["answer"] = json!(text);
            }
            self.db.set_question(m.id, &q);
            if let Some(m) = self.db.message(m.id) {
                self.push_message(&m);
                crate::features::card_answered(self, &m, &text);
            }
            let msg = self.db.add_message(bot_id, "user", &text, None, false, Some("done"));
            self.push_message(&msg);
            return Ok(msg);
        }
        // A card the server made for the owner (a Bot cap, a plan limit) is the owner's to answer: never a Bot's,
        // only once, and only with one of its own options (the module reads the option's label, not typed text).
        let owner_card = card.as_ref().and_then(|m| m.question.clone()).filter(|q| q["capBot"].is_string() || q["limitAccount"].is_string() || q["limitRaise"].is_number() || q["nudge"] == json!(true) || q["playbook"] == json!(true));
        if let (Some(m), Some(mut q)) = (&card, owner_card) {
            if !by_user {
                return Err((403, "Only the user can answer this card".into()));
            }
            if q["picked"].is_number() {
                return Err((409, "This card was already answered".into()));
            }
            let options = q["options"].as_array().cloned().unwrap_or_default();
            let opt = answer.and_then(|a| a.1).filter(|o| (*o as usize) < options.len()).ok_or((400, "Pick one of the card's options".to_string()))?;
            let label = options[opt as usize].as_str().unwrap_or_default().to_string();
            q["picked"] = json!(opt);
            self.db.set_question(m.id, &q);
            if let Some(m) = self.db.message(m.id) {
                self.push_message(&m);
                crate::features::card_answered(self, &m, &label);
            }
            let msg = self.db.add_message(bot_id, "user", &label, None, false, Some("done"));
            self.push_message(&msg);
            return Ok(msg);
        }
        // The first-chat question of a new Bot sets the Bot up: only the owner answers it.
        if !by_user && card.as_ref().and_then(|m| m.question.as_ref()).is_some_and(|q| q["setup"] == json!(true)) {
            return Err((403, "Only the user can answer this card".into()));
        }
        // Answering a choice card: remember which option was picked.
        if let (Some(m), Some((_, Some(opt)))) = (&card, answer)
            && let Some(mut q) = m.question.clone().filter(|q| !q["loginForm"].is_object()) {
                q["picked"] = json!(opt);
                self.db.set_question(m.id, &q);
                if let Some(m) = self.db.message(m.id) {
                    self.push_message(&m);
                    crate::features::card_answered(self, &m, &text);
                }
            }
        // Answering a handoff card the Bot is still waiting on: hand the answer to it directly.
        if let Some(tx) = card.as_ref().and_then(|m| self.take_handoff(m.id)) {
            if answer.and_then(|a| a.1).is_none() {
                crate::features::card_answered(self, card.as_ref().unwrap(), &text);
            }
            let msg = self.db.add_message(bot_id, "user", &text, None, false, Some("done"));
            self.push_message(&msg);
            let _ = tx.send(text);
            return Ok(msg);
        }
        let msg = self.db.add_message(bot_id, "user", &text, None, false, Some("queued"));
        let mut msg = msg;
        if typed && by_user && answer.is_none() {
            crate::features::spinup::mark_typed(self, msg.id);
            msg.typed = true;
        }
        self.push_message(&msg);
        self.enqueue(msg.clone());
        Ok(msg)
    }

    /// The Bot needs a login it doesn't have. Posts a private form card (user name and
    /// password); the password goes straight into the encrypted browser vault and never
    /// reaches the Bot or the chat. Resolves with "saved" / "cancelled", or None after `wait`.
    pub async fn login_form(&self, bot: &Bot, name: &str, url: &str, wait: Duration) -> Option<String> {
        let q = json!({ "title": format!("Save a login for {}", crate::vault::host(url)), "options": ["Save", "Cancel"], "loginForm": { "name": name, "url": url } });
        let m = self.post_card(&bot.id, &q);
        let rx = self.add_waiter(m.id);
        let answer = tokio::time::timeout(wait, rx).await.ok().and_then(Result::ok);
        if answer.is_none() {
            self.waiters.lock().unwrap().remove(&m.id);
        }
        answer
    }

    /// Takes the waiter for a login form card, if its Bot is still waiting.
    pub fn take_login_form(&self, message_id: i64) -> Option<oneshot::Sender<String>> {
        let is_form = self.db.message(message_id).and_then(|m| m.question).is_some_and(|q| q["loginForm"].is_object());
        if is_form { self.waiters.lock().unwrap().remove(&message_id) } else { None }
    }

    /// Takes the waiter for an approval card, if its Bot is still waiting.
    pub fn take_approval(&self, message_id: i64) -> Option<oneshot::Sender<String>> {
        let is_approval = self.db.message(message_id).and_then(|m| m.question).is_some_and(|q| q["approval"] == json!(true));
        if is_approval { self.waiters.lock().unwrap().remove(&message_id) } else { None }
    }

    /// Takes the waiter for a handoff card, if its Bot is still waiting.
    pub fn take_handoff(&self, message_id: i64) -> Option<oneshot::Sender<String>> {
        let is_handoff = self.db.message(message_id).and_then(|m| m.question).is_some_and(|q| q["handoff"] == json!(true));
        if is_handoff { self.waiters.lock().unwrap().remove(&message_id) } else { None }
    }

    /// Sends the asked Bot's reply to whoever asked: the waiting `botctl ask`,
    /// or, if it gave up waiting, as a new message in the asker's queue.
    fn answer_peer(self: &Arc<Self>, msg: &Message, before: i64) {
        let texts: Vec<String> = self.db.replies_after(&msg.bot_id, before).into_iter().map(|m| m.text).collect();
        let reply = if texts.is_empty() { "(No reply.)".to_string() } else { texts.join("\n\n") };
        let waiter = self.waiters.lock().unwrap().remove(&msg.id);
        let unsent = match waiter {
            Some(tx) => tx.send(reply).err(),
            None => Some(reply),
        };
        if let Some(reply) = unsent {
            let Some(asker) = msg.from_bot.as_deref().filter(|id| self.db.bot(id).is_some()) else { return };
            let m = self.db.add_message_from(asker, "reply", &reply, None, false, Some("queued"), Some(&msg.bot_id));
            self.push_message(&m);
            self.enqueue(m);
        }
    }

    /// Saves one Bot chat bubble. A trailing ```question block becomes a choice card.
    /// During a held routine run (quiet hours) the bubble is saved quietly: no unread, no Slack.
    /// A room run is always quiet, errors too (a timeout, a stop).
    /// Like `say`, for a run that has not started yet: a hidden (feed) run keeps its error out of the chat.
    fn say_to(&self, msg: &Message, bot_id: &str, text: &str, error: bool) {
        if msg.role == "seat" {
            return crate::features::seats::reply(self, msg.id, text, error); // SEATS: never the owner's chat
        }
        if msg.hidden {
            let m = self.db.add_message(bot_id, "bot", text, None, error, Some("held"));
            self.db.set_hidden(m.id);
        } else {
            self.say(bot_id, text, error);
        }
    }

    pub fn say(&self, bot_id: &str, text: &str, error: bool) {
        self.say_as(bot_id, text, error, false, None)
    }

    /// The run's closing line when the owner pressed Stop: an error message that is marked as a stop, so every reader treats it as calm
    /// by the mark and never by its words.
    pub fn say_stopped(&self, bot_id: &str, text: &str) {
        self.say_as(bot_id, text, true, true, None)
    }

    fn say_as(&self, bot_id: &str, text: &str, error: bool, stopped: bool, detail: Option<(&str, bool)>) {
        // The Bot was deleted while its run was ending: there is no chat to write to (the insert would break the foreign key).
        if self.db.bot(bot_id).is_none() {
            return;
        }
        let (text, question) = split_question(text);
        // SEATS: while a seat's message is the Bot's current task, what the Bot says goes to that seat's own thread
        // (plain text, no cards), never into the owner's chat.
        if let Some(run_msg) = self.with_run(bot_id, |r| (r.role == "seat").then_some(r.msg_id)) {
            return crate::features::seats::reply(self, run_msg, text, error);
        }
        if self.with_run(bot_id, |r| r.silent) {
            let m = self.db.add_bot_message(bot_id, text.trim(), question.as_ref(), error, Some("held"), detail);
            self.db.set_hidden(m.id);
            return;
        }
        // An edit or a try-again: the first good answer takes the place of the old answer (its words stay in the versions).
        if !error && question.is_none() && !stopped {
            let run_msg = self.with_run(bot_id, |r| r.msg_id);
            let old = {
                let mut map = self.retries.lock().unwrap();
                match map.get_mut(&run_msg).filter(|t| !t.swapped && !t.replies.is_empty()) {
                    Some(t) => { t.swapped = true; t.replies.clone() }
                    None => Vec::new(),
                }
            };
            if let Some(&first) = old.first() {
                let kept = (old.len() > 1).then(|| old.iter().filter_map(|id| self.db.message(*id)).map(|m| m.text).collect::<Vec<_>>().join("\n\n"));
                if self.db.replace_text(first, text.trim(), kept.as_deref()).is_ok() {
                    self.db.clear_reactions(first, false);
                    for id in &old[1..] {
                        self.db.delete_message(*id); // their words are kept in the version, nowhere else
                    }
                    self.set_turn(bot_id, run_msg, vec![first]);
                    if let Some(m) = self.db.message(first) {
                        self.db.update_bot(bot_id, BotPatch { unread: Some(true), ..Default::default() });
                        let (rm, rr) = self.with_run(bot_id, |r| (r.msg_id, r.role.clone()));
                        if rm > 0 { self.push_message_turn(&m, rm, &rr); } else { self.push_message(&m); }
                        if old.len() > 1 {
                            self.send(json!({ "type": "resync" }));
                        }
                        return;
                    }
                }
            }
        }
        let held = self.with_run(bot_id, |r| r.held && (!error || r.role == "room" || r.role == "huddle" || r.role == "group"));
        let mut m = self.db.add_bot_message(bot_id, text.trim(), question.as_ref(), error, if held { Some("held") } else { None }, detail);
        if stopped {
            self.db.mark_stopped(m.id);
            m.stopped = true;
        }
        // The run's own bubble: part of this turn. Anything it adds ends a try's swap (later text goes below, in order).
        let (run_msg, run_role) = self.with_run(bot_id, |r| (r.msg_id, r.role.clone()));
        if !held {
            if run_msg != 0 && question.is_none() {
                if let Some((_, replies)) = self.turns.lock().unwrap().get_mut(bot_id).filter(|(a, _)| *a == run_msg) {
                    replies.push(m.id);
                }
            }
            self.end_swap(bot_id);
        }
        if held {
            let bot = self.db.bot(bot_id).map(|b| self.bot_view(&b));
            self.send(json!({ "type": "message", "message": m, "bot": bot, "held": true }));
            return;
        }
        self.db.update_bot(bot_id, BotPatch { unread: Some(true), ..Default::default() });
        if run_msg > 0 { self.push_message_turn(&m, run_msg, &run_role); } else { self.push_message(&m); }
        if m.question.is_some() {
            crate::features::card_posted(self, &m);
        }
    }

    /// Stops the current task and drops queued ones.
    pub fn stop(&self, bot_id: &str) {
        let mut dropped = Vec::new();
        let mut dropped_seat: Vec<Message> = vec![];
        {
            let mut st = self.state();
            if let Some(s) = st.get_mut(bot_id) {
                for m in s.queue.drain(..) {
                    self.db.set_status(m.id, "done");
                    dropped.push(m.id);
                    if m.role == "seat" {
                        dropped_seat.push(m); // SEATS: their lines say "stopped" (below, once the lock is free)
                    }
                }
                if let Some(r) = &s.run {
                    r.abort.send_if_modified(|v| v.get_or_insert("stopped") == &"stopped");
                }
            }
        }
        for m in &dropped_seat {
            crate::features::seats::dropped(self, m);
        }
        // Never take `retries` while holding the Bots' state lock (the old `start` took them the other way round).
        let mut marks = self.retries.lock().unwrap();
        for id in dropped {
            marks.remove(&id);
        }
    }

    /// Takes one queued message out of the Bot's queue. False when it is not there (already running, or done).
    pub fn take_queued(&self, bot_id: &str, msg_id: i64) -> bool {
        let taken = {
            let mut st = self.state();
            let Some(s) = st.get_mut(bot_id) else { return false };
            match s.queue.iter().position(|m| m.id == msg_id) {
                Some(i) => s.queue.remove(i).is_some(),
                None => false,
            }
        };
        if taken {
            self.retries.lock().unwrap().remove(&msg_id);
        }
        taken
    }

    /// The run has put something of its own in the chat (a card, a line): a try's new answer now goes below it, in order.
    fn end_swap(&self, bot_id: &str) {
        let run_msg = self.with_run(bot_id, |r| r.msg_id);
        if run_msg != 0 {
            if let Some(t) = self.retries.lock().unwrap().get_mut(&run_msg) {
                t.swapped = true;
            }
        }
    }

    /// Stops the Bot's current run only when it is the run of message `msg_id`. Nothing else is touched:
    /// not the queue, not another message's run. True when the run was told to stop.
    pub fn stop_run(&self, bot_id: &str, msg_id: i64, reason: &'static str) -> bool {
        let st = self.state();
        match st.get(bot_id).and_then(|s| s.run.as_ref()).filter(|r| r.msg_id == msg_id) {
            Some(r) => r.abort.send_if_modified(|v| v.get_or_insert(reason) == &reason),
            None => false,
        }
    }

    /// The ids waiting in the Bot's queue, in order.
    #[cfg(test)]
    pub fn queued_ids(&self, bot_id: &str) -> Vec<i64> {
        self.state().get(bot_id).map(|s| s.queue.iter().map(|m| m.id).collect()).unwrap_or_default()
    }

    /// Ends a pretend run (`fake_run`).
    #[cfg(test)]
    pub fn state_clear_run(&self, bot_id: &str) {
        self.state().get_mut(bot_id).and_then(|s| s.run.take());
    }

    /// Pretends the Bot is running message `msg_id`. Returns what the run would hear if it were stopped.
    #[cfg(test)]
    pub fn fake_run(&self, bot_id: &str, msg_id: i64, role: &str, held: bool) -> watch::Receiver<AbortReason> {
        let (tx, rx) = watch::channel(None);
        self.state().entry(bot_id.to_string()).or_default().run =
            Some(Run { abort: tx, status: "Working".into(), draft: String::new(), msg_id, role: role.to_string(), held, silent: false, token: (role == "seat").then(new_run_token), provider: String::new(), pause: Default::default(), started: std::time::Instant::now(), last_said: std::time::Instant::now() });
        rx
    }

    /// Marks the Bot's queue as being drained, so messages put in stay queued (no worker takes them).
    #[cfg(test)]
    pub fn hold_queue(&self, bot_id: &str) {
        self.state().entry(bot_id.to_string()).or_default().draining = true;
    }

    /// Ends a pretend run started with `fake_run`.
    #[cfg(test)]
    pub fn end_fake_run(&self, bot_id: &str) {
        if let Some(s) = self.state().get_mut(bot_id) {
            s.run = None;
        }
    }

    /// Kills running agents. Queued messages run after the restart.
    pub fn shutdown(&self) {
        self.closing.store(true, Ordering::SeqCst);
        adapters::warm::drop_all();
        for s in self.state().values() {
            if let Some(r) = &s.run {
                r.abort.send_if_modified(|v| v.get_or_insert("shutdown") == &"shutdown");
            }
        }
    }

    /// How many Bots are working on a task right now.
    pub fn running_count(&self) -> usize {
        self.state().values().filter(|s| s.run.is_some()).count()
    }

    pub fn is_idle(&self) -> bool {
        self.state().values().all(|s| s.run.is_none())
    }

    /// After a restart: queued messages run. Interrupted ones are reported, not
    /// re-run, because re-running could repeat actions like sending an email.
    pub fn recover(self: &Arc<Self>) {
        for m in self.db.pending() {
            if self.db.bot(&m.bot_id).is_none() {
                continue;
            }
            if m.status.as_deref() == Some("running") {
                self.db.set_status(m.id, "done");
                self.react_to_run(&m.bot_id, &m, RunReaction::Ended { error: true, stopped: false, answered: false });
                let line = "A server restart interrupted me before I finished. Send it again if you still need it.";
                if m.role == "room" || m.role == "huddle" || m.role == "group" {
                    // The owner never wrote a room note, so there is nothing for them to send again.
                    let held = self.db.add_message(&m.bot_id, "bot", line, None, true, Some("held"));
                    let bot = self.db.bot(&m.bot_id).map(|b| self.bot_view(&b));
                    self.send(json!({ "type": "message", "message": held, "bot": bot, "held": true }));
                } else {
                    self.say(&m.bot_id, line, true);
                }
            } else {
                self.enqueue(m);
            }
        }
    }

    /// The session to resume. Codex fixes its instructions when a session starts, so when BOT.md
    /// has changed since this Bot last ran, a Codex Bot starts a fresh session. Other harnesses
    /// get the new rules with every message.
    fn session_for_rules(&self, bot: &Bot) -> Option<String> {
        let file = self.bot_dir(&bot.id).join("botmd.hash");
        let now = bot_md_hash();
        if std::fs::read_to_string(&file).ok().as_deref() == Some(now.as_str()) {
            return bot.session_id.clone();
        }
        let _ = std::fs::create_dir_all(self.bot_dir(&bot.id));
        let _ = std::fs::write(&file, &now);
        if bot.harness == "codex" && bot.session_id.is_some() {
            self.db.update_bot(&bot.id, BotPatch { session_id: Some(None), ..Default::default() });
            return None;
        }
        bot.session_id.clone()
    }

    pub(crate) fn system_prompt(&self, bot: &Bot) -> String {
        let others: Vec<String> =
            self.db.bots().iter().filter(|b| b.id != bot.id).map(|b| format!("- {} (id {})", b.name, b.id)).collect();
        let primary = if bot.primary {
            " You are their primary Bot: their main point of contact. You help them decide which Bot should own which job."
        } else {
            ""
        };
        format!(
            r#"You are {name}, an AI teammate of {user}, in {product}.{primary}
They talk to you in a chat app, like messaging a coworker. Finish work end to end.

## Your computer
- You run on a Linux computer shared with the user's other Bots. Your working folder is {ws}.
- Files, browser sign-ins, and credentials on it are shared by all Bots.

## Your files
- Your own folder is {home}. The user opens it like a laptop's desktop and file manager, so keep it tidy:
  - `Downloads`: your browser saves files here. When a task is done, move what you keep to `Documents` or a project, and delete the rest.
  - `Documents`: finished files for the user, with clear names (for example "2026-11 Invoice summary.pdf").
  - `Projects/<project name>`: work in progress, one folder per project.
  - `Desktop`: only shortcuts and what the user should look at now. Don't move or delete the folder shortcuts there.
- {ws} is shared by all Bots. Put files there only when other Bots need them, in a clear project folder. Never leave loose files at the top of {ws} or of your folder.
- Scratch files go in /tmp.

## Routines
- For recurring or scheduled work, use `{botctl}`. Run `{botctl} help` to see how.
{plugins}{screen}{toolbox}
{bot_md}{guide}
## Chat
- In chat, use simple one-level lists. No tables and no nested lists. When an answer really needs a table, make it a Sheet (a .csv file, handed in as described below).
- Each separate text block you write is shown as its own chat bubble. Before long work, send a one-line heads-up.
- Ask before anything you can't undo: sending messages, publishing, deleting, paying.
- Some actions pause for the user's approval automatically (sending, posting, deleting, paying, buying, pushing code). If one is denied, don't try another way: tell the user in one line what you wanted to do.
- {language}
- To ask a multiple-choice question, end your reply with this block, and nothing after it:
```question
{{"title": "Your question?", "options": ["First", "Second", "Third"]}}
```

## Other Bots
{others}
- To ask another Bot something or hand it a task, run: {botctl} ask "<Bot name or id>" "<message>". It prints their reply. It can take minutes, so give the command a long timeout (10 minutes). If they take longer, their reply arrives later as a new message.
- Only loop in another Bot when the user asks or it clearly helps. Never ask the Bot that is asking you.

{features}
Current time: {now}."#,
            name = bot.name,
            language = language_rule(&self.db.with(|c| c.query_row("SELECT value FROM settings WHERE key = 'ui_lang'", [], |r| r.get::<_, String>(0)).ok()).unwrap_or_default()),
            product = crate::product::PRODUCT,
            // Full path: some harnesses run commands in a login shell that resets PATH.
            botctl = self.cfg.bin_dir.join("botctl").display(),
            plugins = self.plugins_prompt(&bot.id),
            screen = if self.screens.is_some() { screen_prompt(&self.cfg.bin_dir.join("botctl").display().to_string()) } else { String::new() },
            user = self.cfg.user_name,
            ws = self.cfg.workspace.display(),
            home = screen::bot_home(&self.cfg.workspace, &bot.name).display(),
            toolbox = toolbox_prompt(),
            bot_md = bot_md_prompt(),
            guide = crate::guide::prompt(&guide_about(bot)),
            features = crate::features::prompt(self, bot),
            others = if others.is_empty() { "None yet.".into() } else { others.join("\n") },
            now = chrono::Local::now().format("%A, %B %-d, %Y, %H:%M (UTC%:z)"),
        )
    }
}

/// The language line of the system prompt. `ui` is the language the user's app is set to ("es", "en" or empty).
pub(crate) fn language_rule(ui: &str) -> String {
    let base = "Answer in the language the user writes to you in, unless they ask for another one. Never switch because of a file or a web page you read.";
    if ui.trim().eq_ignore_ascii_case("es") {
        format!("{base} The user's app is set to Spanish (Mexico): when you can't tell, write in natural, plain Mexican Spanish (use \"tú\", everyday words, no anglicisms where a common word exists). Question blocks and file names you make for them follow the same language.")
    } else {
        base.to_string()
    }
}

/// A routine's "nothing new" reply.
fn is_nothing(text: &str) -> bool {
    text.trim().trim_matches(|c: char| c == '.' || c == '*' || c == '`').eq_ignore_ascii_case("nothing")
}

/// Splits off a trailing ```question {json}``` block.
fn split_question(text: &str) -> (&str, Option<Value>) {
    let t = text.trim_end();
    let Some(start) = t.rfind("```question") else { return (text, None) };
    let Some(body) = t[start + 11..].strip_suffix("```") else { return (text, None) };
    let Ok(q) = serde_json::from_str::<Value>(body.trim()) else { return (text, None) };
    let (Some(title), Some(opts)) = (q["title"].as_str(), q["options"].as_array()) else { return (text, None) };
    let options: Vec<String> = opts.iter().take(6).map(|o| o.as_str().map(String::from).unwrap_or(o.to_string())).collect();
    (&t[..start], Some(json!({ "title": title, "options": options })))
}

fn tool_label(name: &str, detail: &str) -> String {
    let n = name.to_lowercase();
    // What shows is a plain line: never the command itself, and a path shows as the file's name.
    let detail = &crate::plain::plain_line(detail);
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&["bash", "shell", "command"]) {
        return "Working on it".into();
    }
    let verb = if false {
        String::new()
    } else if has(&["read", "view"]) {
        "Reading".into()
    } else if has(&["write", "edit", "patch", "file_change"]) {
        "Editing".into()
    } else if has(&["search", "grep", "glob", "find"]) {
        "Searching".into()
    } else if has(&["web", "fetch", "browse"]) {
        "Browsing".into()
    } else {
        format!("Using {}", crate::features::rules::plain_tool(name)) // never the raw connected-tool name
    };
    if detail.is_empty() { verb } else { format!("{verb}: {detail}") }
}

/// The built-in reply rules, compiled in so a missing file never leaves Bots without them.
const DEFAULT_BOT_MD: &str = include_str!("../../deploy/computer/BOT.md");

/// The text of BOT.md: the file named by `BOT_FILE` when it is set and readable, else the built-in rules.
pub(crate) fn bot_md() -> String {
    let file = std::env::var("BOT_FILE").ok().filter(|p| !p.is_empty()).and_then(|p| std::fs::read_to_string(p).ok());
    match file {
        Some(t) if !t.trim().is_empty() => t,
        _ => DEFAULT_BOT_MD.to_string(),
    }
}

/// What the chat shows when a run fails: plain words for the cause, never the tool's own error text.
/// The raw text stays in Activity (`summary.error`) for anyone who needs the detail.
/// The plain sentence, and whether the problem is passing (busy, slow, offline: it needs nothing from the user, so the app does not paint it red).
pub(crate) fn plain_error_kind(raw: &str) -> (String, bool) {
    let r = raw.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| r.contains(w));
    // Numbers count only as whole words, so "208403 tokens" is never read as a 403.
    let code = |codes: &[&str]| r.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| codes.contains(&t));
    let mut passing = false;
    let line = if has(&["prompt is too long", "context window", "context length", "context_length", "maximum context", "too many tokens"]) {
        "This chat has grown too long for me. Clear the chat and I'll start fresh."
    } else if has(&["quota", "billing", "credit balance", "insufficient funds", "payment required", "usage limit"]) || code(&["402"]) {
        "My AI account has run out of credit or allowance. Check my plan or billing, then try again."
    } else if has(&["rate limit", "rate_limit", "overloaded", "too many requests", "temporarily unavailable", "server is busy"]) || code(&["429", "529", "503"]) {
        passing = true;
        "My AI service is busy right now. Try again in a minute."
    } else if has(&["unauthorized", "unauthorised", "invalid api key", "api key", "not logged in", "please log in", "authentication", "invalid credentials", "token has expired", "session expired", "oauth", "/login"]) || code(&["401", "403"]) {
        "I can't sign in to my AI service. Check my connection in my details, then try again."
    } else if has(&["timed out", "timeout", "deadline exceeded"]) {
        passing = true;
        "That took too long, so I stopped. Try again, or ask for a smaller step."
    } else if has(&["no space left", "enospc", "disk is full", "disk full"]) {
        "This computer is out of space, so I can't finish. Free some space, then try again."
    } else if has(&["couldn't start", "failed to spawn", "no such file or directory", "enoent", "permission denied"]) {
        "My AI tool can't start on this computer. It needs to be set up again."
    } else if has(&["network", "connection refused", "connection reset", "unreachable", "reset by peer"]) || code(&["dns"]) {
        passing = true;
        "I lost my connection. Try again in a moment."
    } else {
        "Something went wrong and I couldn't finish. Try again. If it keeps happening, the details are in Activity."
    };
    (line.to_string(), passing)
}

/// BOT.md as a prompt section, read fresh for every task. House rules come after it and win on style.
fn bot_md_prompt() -> String {
    let text = bot_md();
    let text = text.trim();
    // The file starts with its own "# " heading: ours replaces it, one level down.
    let (title, body) = match text.strip_prefix("# ").and_then(|t| t.split_once('\n')) {
        Some((t, b)) => (t.trim(), b.trim()),
        None => ("How you write to the user", text),
    };
    format!("\n## {title}\n{body}\nIf the House rules below say something different about style, follow the House rules.\n")
}

/// What the server knows about this Bot, for the guide's "About you" lines.
fn guide_about(bot: &Bot) -> String {
    let p = crate::providers::of(bot.provider.as_deref(), &bot.harness);
    about_lines(&bot.name, bot.primary, p.map(|p| p.label.as_str()).unwrap_or(crate::providers::harness_name(&bot.harness)), bot.model.as_deref())
}

fn about_lines(name: &str, primary: bool, ai: &str, model: Option<&str>) -> String {
    let ai = match model {
        Some(m) if !m.is_empty() => format!("{ai}, model {m}"),
        _ => ai.to_string(),
    };
    format!(
        "- Your name is {name}. {}\n- Your AI: {ai}.",
        if primary { "You are the user's main Bot." } else { "You are not the main Bot." }
    )
}

/// A short, stable fingerprint of the built-in reply rules and the guide (FNV-1a).
fn bot_md_hash() -> String {
    let h = bot_md().bytes().chain(crate::features::proactive::PROMPT_MD.bytes()).fold(crate::guide::hash(), |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{h:016x}")
}

/// The shared tools guide (deploy/computer/toolbox.md), read fresh for every task so every Bot,
/// including new ones, sees what is installed. Empty when the toolkit isn't installed.
fn toolbox_prompt() -> String {
    let path = crate::env("TOOLBOX_FILE", "/opt/computer/share/toolbox.md");
    match std::fs::read_to_string(&path) {
        Ok(text) if !text.trim().is_empty() => format!("\n## Your toolbox\n{}\n", text.trim()),
        _ => String::new(),
    }
}

/// How to use the Bot's screen. Tools are plain CLIs, so this works on every harness.
fn screen_prompt(botctl: &str) -> String {
    format!(
        r#"
## Your screen
- You have your own screen with a browser. The user can watch it live and take control at any time. While they have control, your screen commands are turned away: keep doing work that doesn't need the screen, and run `{botctl} wait-screen` when you need it again. When they give it back, take a fresh snapshot before you act, because the page may have changed. If you were filling in a form, check it and redo that step.
- Prefer APIs and command-line tools. Use the browser for sites that have no API.
- Websites: `agent-browser`. Before your first use in a task, run `agent-browser skills get core` and follow it, with one exception: your session and browser profile are already set for you, so never pass `--session`, `--profile`, or `--headed`, and never create other sessions. Your sign-ins persist between tasks.
- Desktop apps: `agent-desktop`. Before your first use, run `agent-desktop skills get desktop`.
- Signing in: the user's passwords live in their Vault. When a site needs a login, first open its page with `agent-browser open <address>`, run `{botctl} vault-list` (names and sites only), then `{botctl} vault-login "<name or site>"` (add the user name as a second argument if it says more than one matches). It types the user name and password on your screen and presses sign in; you never see the password. Do this yourself, without asking the user. Then take a snapshot to check. Try it once: if the page still shows the form or an error, do not run it again (a wrong password tried twice can lock the account), tell the user what you see. Never read a password field's value. If the Vault has no entry, use the steps below.
- Saved logins: `agent-browser auth list` shows them (names and sites only). To sign in, run `agent-browser auth login <name>`: it types the user name and password for you, only on that login's own site. You never see the password, and you never try to read it.
- Missing a login: if it is in the user's 1Password vault for Bots, run `{botctl} login-1password "<item name>"`. Otherwise run `{botctl} login-form "<short-name>" "<https login page URL>"`: the user gets a private form and the password goes straight into the vault. It waits, so use a 10 minute timeout.
- Only when those can't work (a CAPTCHA you can't solve, a passkey, a 2FA code, a QR code, a payment check), hand the user your screen: run `{botctl} handoff "<what you need, in one line>"`. It waits until they finish, so give the command a 10 minute timeout. When it returns, take a fresh snapshot and continue. Never ask for passwords in chat.
- The user's Vault (their password manager): `{botctl} vault-list` shows names and sites only. To keep a new password for the user, run `{botctl} vault-new "<https site>" "<user name>"`: the Vault makes a strong password and keeps it, and you never see it. Tell the user it is in the Vault, so they can show it and use it when they create that account. You cannot read, change or delete Vault entries, and you never see a Vault password. To use one on a site, sign in with `vault-login` as described above.
"#
    )
}

#[cfg(test)]
mod tool_label_tests {
    use super::tool_label;

    #[test]
    fn a_connected_tool_in_the_status_line_is_never_its_raw_name() {
        assert_eq!(tool_label("mcp__calendar__respond_to_event", ""), "Using Calendar: respond to event");
        assert_eq!(tool_label("mcp__calendar__respond_to_event", "yes"), "Using Calendar: respond to event: yes");
        assert_eq!(tool_label("Bash", "ls"), "Working on it");
        assert_eq!(tool_label("Frobnicate", ""), "Using Frobnicate");
    }
}

#[cfg(test)]
mod bot_md_tests {
    use super::*;

    #[test]
    fn the_language_rule_follows_the_apps_language() {
        let en = language_rule("");
        assert!(en.contains("Answer in the language the user writes"));
        assert!(!en.contains("Spanish"));
        assert_eq!(en, language_rule("en"));
        let es = language_rule("es");
        assert!(es.contains("Spanish (Mexico)") && es.contains("Answer in the language the user writes"));
    }

    #[test]
    fn errors_read_plain_and_numbers_are_whole_words() {
        assert!(plain_error_kind("prompt is too long: 208403 tokens").0.contains("too long for me"));
        assert!(plain_error_kind("API Error: 429 exceeded your current quota").0.contains("credit or allowance"));
        assert!(plain_error_kind("API Error: 429 Too Many Requests").0.contains("busy"));
        assert!(plain_error_kind("HTTP 401 Unauthorized").0.contains("sign in"));
        assert!(plain_error_kind("Execution context was destroyed").0.contains("Something went wrong"));
        assert!(plain_error_kind("model not found: x").0.contains("Something went wrong"));
        assert!(!plain_error_kind("boom").0.contains("boom"));
        assert!(plain_error_kind("API Error: 429 Too Many Requests").1);
        let h = crate::db::hide_secrets("401 Invalid key sk-ant-api03-abcdefghijklmnop1234 and Bearer abc123 ok");
        let aws = crate::db::hide_secrets("AWS_SECRET wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY1 end");
        assert!(aws.contains("[hidden]") && !aws.contains("wJalr"), "{aws}");
        for raw in ["line one\nsk-ant-api03-abcdefghijklmnop1234", "{\"api_key\":\"sk-proj-abcdefghijklmnop1234\"}", "GET /v1?key=AIzaSyabcdefghijklmnop1234&x=1", "Authorization: Bearer\tabcSECRETtoken9"] {
            let h = crate::db::hide_secrets(raw);
            assert!(h.contains("[hidden]") && !h.contains("abcdefghijklmnop1234") && !h.contains("abcSECRETtoken9"), "{raw} -> {h}");
        }
        assert!(!h.contains("sk-ant") && !h.contains("abc123") && h.contains("Invalid key"), "{h}");
        assert!(!plain_error_kind("HTTP 401 Unauthorized").1);
    }

    #[test]
    fn built_in_rules_reach_the_prompt_without_the_path_rule() {
        let p = bot_md_prompt();
        assert!(p.contains("## How you write to the user"));
        assert!(p.contains("Never show file paths"));
        assert!(p.contains("House rules below"));
        assert!(!p.contains("\n# "));
        assert!(!p.contains("full path of any file"));
    }

    #[test]
    fn the_guide_says_who_the_bot_is_in_plain_words() {
        let a = about_lines("Anchor", true, "ChatGPT subscription", Some("gpt-5"));
        assert!(a.contains("Your name is Anchor. You are the user's main Bot."));
        assert!(a.contains("Your AI: ChatGPT subscription, model gpt-5."));
        assert!(!a.contains("chatgpt-sub"));
        assert!(about_lines("Muse", false, "Claude", None).contains("not the main Bot"));
    }

    #[test]
    fn the_guide_changes_the_fingerprint() {
        let without = bot_md().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
        assert_ne!(format!("{without:016x}"), bot_md_hash());
    }

    #[test]
    fn the_fingerprint_is_stable_and_changes_with_the_text() {
        assert_eq!(bot_md_hash(), bot_md_hash());
        assert_eq!(bot_md_hash().len(), 16);
    }
}

#[cfg(test)]
mod pause_tests {
    use super::*;

    fn clock() -> Arc<Mutex<PauseClock>> {
        Arc::new(Mutex::new(PauseClock::default()))
    }

    /// A run with a 300 ms limit that waits 700 ms on a card is stopped 300 ms of WORK after it started, not at 300 ms.
    #[tokio::test]
    async fn the_limit_does_not_run_while_a_card_waits() {
        let pause = clock();
        let (tx, rx) = watch::channel(None);
        let t0 = std::time::Instant::now();
        let h = tokio::spawn(limit_timer(Duration::from_millis(300), pause.clone(), tx));
        tokio::time::sleep(Duration::from_millis(100)).await;
        pause.lock().unwrap().begin(); // a card is asked
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert!(rx.borrow().is_none(), "still waiting for the owner at 800 ms: not stopped (the old clock stopped it at 300 ms)");
        pause.lock().unwrap().end(); // the owner tapped
        h.await.unwrap();
        let took = t0.elapsed();
        assert_eq!(*rx.borrow(), Some("timeout"));
        assert!(took >= Duration::from_millis(1000) && took < Duration::from_millis(1400), "100 ms work + 700 ms waiting + 200 ms more work, was {took:?}");
    }

    #[tokio::test]
    async fn a_run_that_never_waits_is_stopped_at_its_limit_as_before() {
        let (tx, rx) = watch::channel(None);
        let t0 = std::time::Instant::now();
        limit_timer(Duration::from_millis(250), clock(), tx).await;
        assert_eq!(*rx.borrow(), Some("timeout"));
        assert!(t0.elapsed() >= Duration::from_millis(250) && t0.elapsed() < Duration::from_millis(500), "{:?}", t0.elapsed());
    }

    #[test]
    fn two_cards_open_at_once_count_their_overlap_once_and_the_total_is_capped() {
        let mut c = PauseClock::default();
        c.begin();
        std::thread::sleep(Duration::from_millis(60));
        c.begin(); // a second card while the first still waits
        std::thread::sleep(Duration::from_millis(60));
        c.end();
        std::thread::sleep(Duration::from_millis(60));
        c.end();
        let p = c.paused();
        assert!(p >= Duration::from_millis(170) && p < Duration::from_millis(400), "one stretch of about 180 ms, was {p:?}");
        c.end(); // an extra end changes nothing
        assert_eq!(c.paused(), p);
        c.done = Duration::from_secs(99 * 3600);
        assert_eq!(c.paused(), PAUSE_MAX, "never more than the cap");
    }

    #[tokio::test]
    async fn work_kept_going_after_the_bot_stopped_waiting_marks_its_card_and_leaves_the_clock_alone() {
        let ok = DETACHED.scope(true, async { DETACHED.try_with(|d| *d).unwrap_or(false) }).await;
        assert!(ok);
        assert!(!DETACHED.try_with(|d| *d).unwrap_or(false), "outside it, a card is tied to its run");
    }

    #[tokio::test]
    async fn a_long_silent_run_says_where_it_is_once_per_five_minutes_in_plain_words() {
        let dir = std::env::temp_dir().join(format!("progress-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = crate::db::Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "T".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
            None,
        );
        let a = app.db.create_bot("Anchor", "#fff", "bean", "none", None, true);
        let typed = app.db.add_message(&a.id, "user", "build it", None, false, None);
        crate::features::spinup::mark_typed(&app, typed.id);
        let spoken = app.db.add_message(&a.id, "user", "from a call", None, false, None);
        let _rx = app.fake_run(&a.id, typed.id, "user", false);
        assert_eq!(app.progress_line(&a.id, "Reading: notes.md"), None, "a run that just started says nothing");
        let back = |mins: u64| app.state().get_mut(&a.id).unwrap().run.as_mut().unwrap().last_said = std::time::Instant::now() - Duration::from_secs(mins * 60);
        back(6);
        let line = app.progress_line(&a.id, "Reading: notes.md").unwrap();
        assert_eq!(line, "Still working (1 min in): reading files.", "{line}");
        assert_eq!(app.progress_line(&a.id, "Reading: notes.md"), None, "once, then silent for another five minutes");
        // A try-again waiting to swap its old answer says nothing (the line would be taken for the new answer).
        app.retries.lock().unwrap().insert(typed.id, Turn { replies: vec![5], note: String::new(), swapped: false });
        back(10);
        assert_eq!(app.progress_line(&a.id, "Working on it"), None, "retry pending");
        app.retries.lock().unwrap().remove(&typed.id);
        back(10);
        assert!(app.progress_line(&a.id, "Working on it").is_some(), "after the retry is gone it speaks again");
        // Words that came from a call are not typed: no line.
        let _rx = app.fake_run(&a.id, spoken.id, "user", false);
        back(10);
        assert_eq!(app.progress_line(&a.id, "Working on it"), None, "voice");
        // Not for a Huddle, a group burst or a seat, nor a held run.
        for role in ["huddle", "group", "seat", "routine"] {
            let _rx = app.fake_run(&a.id, 2, role, false);
            back(10);
            assert_eq!(app.progress_line(&a.id, "Working on it"), None, "{role}");
        }
        let _rx = app.fake_run(&a.id, 3, "user", true);
        back(10);
        assert_eq!(app.progress_line(&a.id, "Working on it"), None, "held");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_run_that_ends_with_a_card_open_closes_that_card_and_leaves_answered_ones_and_other_bots() {
        let dir = std::env::temp_dir().join(format!("pause-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = crate::db::Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "T".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
            None,
        );
        let a = app.db.create_bot("Anchor", "#fff", "bean", "none", None, true);
        let b = app.db.create_bot("Mila", "#fff", "bean", "none", None, false);
        let since = crate::db::now() - 1;
        let card = |bot: &str, q: Value| app.db.add_message(bot, "bot", "", Some(&q), false, None);
        let open = card(&a.id, json!({ "title": "x", "options": ["Approve", "Deny"], "approval": true }));
        let answered = card(&a.id, json!({ "title": "y", "options": ["Approve", "Deny"], "approval": true, "picked": 0 }));
        let not_approval = card(&a.id, json!({ "title": "z", "options": ["A", "B"] }));
        let other_bot = card(&b.id, json!({ "title": "w", "options": ["Approve", "Deny"], "approval": true }));
        let later = card(&a.id, json!({ "title": "v", "options": ["Approve", "Deny"], "approval": true, "detached": true }));
        app.expire_run_cards(&a.id, since);
        let q = |id: i64| app.db.message(id).unwrap().question.unwrap();
        assert_eq!((q(open.id)["expired"].clone(), q(open.id)["picked"].clone()), (json!(true), json!(1)), "the open approval is closed as not done");
        assert!(q(answered.id)["expired"].is_null() && q(answered.id)["picked"] == json!(0), "an answered card is left alone");
        assert!(q(not_approval.id)["picked"].is_null(), "a card that is not an approval is left alone");
        assert!(q(other_bot.id)["picked"].is_null(), "another Bot's card is left alone");
        assert!(q(later.id)["picked"].is_null() && q(later.id)["expired"].is_null(), "a card kept going after the Bot stopped waiting outlives the run");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
