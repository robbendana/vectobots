//! SQLite storage: Bots, messages, routines. One connection behind a mutex;
//! every call is short.

use crate::sqlite_pool::{WalPool, DEFAULT_READERS};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::Value;
use std::sync::MutexGuard;

#[derive(Clone, Serialize)]
pub struct Bot {
    pub id: String,
    pub name: String,
    pub color: String,
    pub shape: String,
    pub harness: String,
    /// AI provider id (see providers.rs). None = the server default for the harness.
    pub provider: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// One of the allowed tempers, or none. The web picks a default from the shape.
    pub temper: Option<String>,
    #[serde(skip)]
    pub session_id: Option<String>,
    pub primary: bool,
    pub hidden: bool,
    pub unread: bool,
    pub created_at: i64,
}

fn not_held(s: &Option<String>) -> bool {
    s.as_deref() != Some("held")
}

fn ser_held<S: serde::Serializer>(_: &Option<String>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_bool(true)
}

#[derive(Clone, Serialize, Debug)]
pub struct Message {
    pub id: i64,
    #[serde(rename = "botId")]
    pub bot_id: String,
    /// "user", "bot", or "routine"
    pub role: String,
    pub text: String,
    /// { title, options, picked? }
    pub question: Option<Value>,
    pub error: bool,
    /// The owner pressed Stop and this is the run's "Stopped." line: a calm end, not a failure. Sent only when true.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// "queued" | "running" | "done" for user and routine messages, "held" for a quiet reply.
    /// Only the last is sent, as `"held": true`; the status itself stays on the server.
    #[serde(rename = "held", serialize_with = "ser_held", skip_serializing_if = "not_held")]
    pub status: Option<String>,
    /// For "peer" and "reply" messages: the other Bot's id.
    #[serde(rename = "fromBot")]
    pub from_bot: Option<String>,
    #[serde(rename = "at")]
    pub created_at: i64,
    /// Emoji reactions, in the order they first appeared. Sent only when there are some.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<Reaction>,
    /// A message no chat shows (a Today feed run). Never sent to the app.
    #[serde(skip)]
    pub hidden: bool,
    /// How many earlier versions the message has (edits of yours, retries of a Bot reply). Sent only when there are some.
    #[serde(skip_serializing_if = "is_zero")]
    pub versions: i64,
    /// Your own typed message (not a card answer or a note the app wrote for you). Sent only when true.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub typed: bool,
    /// What the Bot reads when it differs from `text`, the plain line the chat shows. Never sent to the app.
    #[serde(skip)]
    pub for_bot: Option<String>,
    /// For a failed run: the tool's own error text, behind the plain sentence ("Details" in the app). Sent only when there is some.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// What kind of plain note this is ("review", "change"): the app draws it as a small card. Sent only when set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// True for call-transcript rows saved with status = "voice", so live voice never mistakes
    /// its own prior call chatter for a real Bot chat answer. Sent only when true.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub voice: bool,
}

impl Message {
    /// The text the Bot is given: the machine version when there is one, else what the chat shows.
    pub fn bot_text(&self) -> &str {
        self.for_bot.as_deref().unwrap_or(&self.text)
    }
}

/// Deletes a Bot's messages (directly or through the Bot). The search index keeps deleted words out of its pages ("secure-delete"),
/// which costs about 1 ms a message. For a big chat that would hold the database for many seconds, so a big delete turns the option
/// off, deletes, rebuilds the index from what is left, and turns it back on, all in one transaction (measured: 0.6 s for 19,600 of 20,000).
fn scrubbed_bulk_delete(c: &Connection, bot_id: &str, delete: impl FnOnce(&Connection)) {
    let n: i64 = c.query_row("SELECT COUNT(*) FROM messages WHERE bot_id = ?", [bot_id], |r| r.get(0)).unwrap_or(0);
    let has_fts = c.query_row("SELECT 1 FROM sqlite_master WHERE name = 'messages_fts'", [], |_| Ok(())).is_ok();
    if n <= 100 || !has_fts {
        return delete(c);
    }
    let Ok(tx) = c.unchecked_transaction() else { return delete(c) };
    let _ = tx.execute("INSERT INTO messages_fts(messages_fts, rank) VALUES ('secure-delete', 0)", []);
    delete(&tx);
    let _ = tx.execute("INSERT INTO messages_fts(messages_fts) VALUES ('rebuild')", []);
    let _ = tx.execute("INSERT INTO messages_fts(messages_fts, rank) VALUES ('secure-delete', 1)", []);
    let _ = tx.commit();
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// One emoji on a message and who put it there: "you" and/or Bot ids.
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Reaction {
    pub emoji: String,
    pub by: Vec<String>,
}

fn load_reactions(c: &Connection, ms: &mut [Message]) {
    // Not only reactions: how many earlier versions a message has, and whether you typed it yourself.
    if let Ok(mut s) = c.prepare("SELECT COUNT(*) FROM message_versions WHERE message_id = ?") {
        for m in ms.iter_mut() {
            m.versions = s.query_row([m.id], |r| r.get(0)).unwrap_or(0);
        }
    }
    if let Ok(mut s) = c.prepare("SELECT 1 FROM owner_typed WHERE message_id = ?") {
        for m in ms.iter_mut().filter(|m| m.role == "user") {
            m.typed = s.exists([m.id]).unwrap_or(false);
        }
    }
    let Ok(mut s) = c.prepare("SELECT emoji, who FROM reactions WHERE message_id = ? ORDER BY rowid") else { return };
    for m in ms.iter_mut() {
        let rows: Vec<(String, String)> = s.query_map([m.id], |r| Ok((r.get(0)?, r.get(1)?))).map(|it| it.filter_map(Result::ok).collect()).unwrap_or_default();
        for (e, who) in rows {
            match m.reactions.iter_mut().find(|r| r.emoji == e) {
                Some(r) => r.by.push(who),
                None => m.reactions.push(Reaction { emoji: e, by: vec![who] }),
            }
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Routine {
    pub id: String,
    pub bot_id: String,
    pub name: String,
    pub cron: String,
    pub instruction: String,
    pub enabled: bool,
    pub last_run_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Default)]
pub struct BotPatch {
    pub name: Option<String>,
    pub color: Option<String>,
    pub shape: Option<String>,
    pub harness: Option<String>,
    pub provider: Option<Option<String>>,
    pub model: Option<Option<String>>,
    pub effort: Option<Option<String>>,
    pub temper: Option<Option<String>>,
    pub session_id: Option<Option<String>>,
    pub hidden: Option<bool>,
    pub unread: Option<bool>,
}

pub struct Db(WalPool);

pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn bot_row(r: &Row) -> rusqlite::Result<Bot> {
    Ok(Bot {
        id: r.get("id")?,
        name: r.get("name")?,
        color: r.get("color")?,
        shape: r.get("shape")?,
        harness: r.get("harness")?,
        provider: r.get("provider")?,
        model: r.get("model")?,
        effort: r.get("effort")?,
        temper: r.get("temper")?,
        session_id: r.get("session_id")?,
        primary: r.get("primary_bot")?,
        hidden: r.get("hidden")?,
        unread: r.get("unread")?,
        created_at: r.get("created_at")?,
    })
}

/// Error text can echo a key or token back. Anything that looks like one is replaced before the text is kept for "Details".
fn hide_base64_runs(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut String| {
        if run.len() >= 32 && run.chars().any(|c| c.is_ascii_digit()) && run.chars().any(|c| c == '+' || c == '/') {
            out.push_str("[hidden]");
        } else {
            out.push_str(run);
        }
        run.clear();
    };
    for c in t.chars() {
        if c.is_ascii_alphanumeric() || "+/_-=".contains(c) {
            run.push(c);
        } else {
            flush(&mut run, &mut out);
            out.push(c);
        }
    }
    flush(&mut run, &mut out);
    out
}

pub(crate) fn hide_secrets(t: &str) -> String {
    let secretish = |w: &str| {
        let long = w.len() >= 32 && w.chars().any(|c| c.is_ascii_digit());
        long || ["sk-", "sk_", "ghp_", "gho_", "ghs_", "github_pat_", "xox", "AIza", "eyJ"].iter().any(|p| w.starts_with(p) && w.len() >= 12)
    };
    // Words are runs of letters, digits, "_", "-" and ".": quotes, "=", ":", "?", "&", commas and any whitespace end one.
    let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.';
    // A key in base64 can hold "+" and "/": any such run of 32 or more with a digit is hidden too.
    let t = &hide_base64_runs(t);
    let mut out = String::with_capacity(t.len());
    let (mut word, mut after_bearer) = (String::new(), false);
    let flush = |word: &mut String, out: &mut String, after_bearer: &mut bool| {
        if word.is_empty() {
            return;
        }
        out.push_str(if *after_bearer || secretish(word) { "[hidden]" } else { word.as_str() });
        *after_bearer = word.eq_ignore_ascii_case("bearer");
        word.clear();
    };
    for c in t.chars() {
        if is_word(c) {
            word.push(c);
        } else {
            flush(&mut word, &mut out, &mut after_bearer);
            out.push(c);
        }
    }
    flush(&mut word, &mut out, &mut after_bearer);
    out
}

fn message_row(r: &Row) -> rusqlite::Result<Message> {
    let q: Option<String> = r.get("question")?;
    let for_bot: Option<String> = r.get("for_bot").unwrap_or(None);
    let (role, error): (String, bool) = (r.get("role")?, r.get("error")?);
    // The owner can open the tool's error text behind a failed run, and the whole brief one Bot sent another.
    let detail: Option<String> = if role == "bot" && error { r.get("detail").unwrap_or(None) } else if role == "peer" { for_bot.clone() } else { None };
    let status: Option<String> = r.get("status")?;
    let voice = status.as_deref() == Some("voice");
    Ok(Message {
        id: r.get("id")?,
        bot_id: r.get("bot_id")?,
        role,
        text: r.get("text")?,
        question: q.and_then(|s| serde_json::from_str(&s).ok()),
        error,
        stopped: r.get("stopped")?,
        status,
        from_bot: r.get("from_bot")?,
        created_at: r.get("created_at")?,
        reactions: Vec::new(),
        hidden: r.get("hidden").unwrap_or(false),
        versions: 0,
        typed: false,
        for_bot,
        kind: r.get("kind").unwrap_or(None),
        detail,
        voice,
    })
}

fn routine_row(r: &Row) -> rusqlite::Result<Routine> {
    Ok(Routine {
        id: r.get("id")?,
        bot_id: r.get("bot_id")?,
        name: r.get("name")?,
        cron: r.get("cron")?,
        instruction: r.get("instruction")?,
        enabled: r.get("enabled")?,
        last_run_at: r.get("last_run_at")?,
        created_at: r.get("created_at")?,
    })
}

fn new_token() -> String {
    crate::random_bytes(24).iter().map(|x| format!("{x:02x}")).collect()
}

impl Db {
    pub fn open(path: &std::path::Path) -> rusqlite::Result<Db> {
        let pool = WalPool::open(path, DEFAULT_READERS, false, Self::init_schema)?;
        Ok(Db(pool))
    }

    fn init_schema(c: &Connection) -> rusqlite::Result<()> {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS bots (
              id TEXT PRIMARY KEY,
              name TEXT NOT NULL,
              color TEXT NOT NULL,
              shape TEXT NOT NULL,
              harness TEXT NOT NULL,
              model TEXT,
              session_id TEXT,
              primary_bot INTEGER NOT NULL DEFAULT 0,
              hidden INTEGER NOT NULL DEFAULT 0,
              unread INTEGER NOT NULL DEFAULT 0,
              created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS messages (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
              role TEXT NOT NULL,
              text TEXT NOT NULL,
              question TEXT,
              error INTEGER NOT NULL DEFAULT 0,
              status TEXT,
              created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS messages_bot ON messages(bot_id, id);
            CREATE TABLE IF NOT EXISTS routines (
              id TEXT PRIMARY KEY,
              bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
              name TEXT NOT NULL,
              cron TEXT NOT NULL,
              instruction TEXT NOT NULL,
              enabled INTEGER NOT NULL DEFAULT 1,
              last_run_at INTEGER,
              created_at INTEGER NOT NULL
            );",
        )?;
        // Added after the first release; fails harmlessly if it already exists.
        let _ = c.execute("ALTER TABLE messages ADD COLUMN from_bot TEXT", []);
        let _ = c.execute("ALTER TABLE bots ADD COLUMN effort TEXT", []);
        let _ = c.execute("ALTER TABLE bots ADD COLUMN temper TEXT", []);
        let _ = c.execute("ALTER TABLE bots ADD COLUMN provider TEXT", []);
        let _ = c.execute("ALTER TABLE bots ADD COLUMN api_token TEXT", []);
        let _ = c.execute("ALTER TABLE messages ADD COLUMN stopped INTEGER NOT NULL DEFAULT 0", []);
        // A message no chat shows (the Today feed's own runs): kept for the run, never listed, previewed, searched or pushed.
        let _ = c.execute("ALTER TABLE messages ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0", []);
        // Earlier texts of a message: the old words of an edited message of yours, the old answers of a retried Bot reply.
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS message_versions (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
              text TEXT NOT NULL,
              created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS message_versions_msg ON message_versions(message_id, id);",
        )?;
        let _ = c.execute("ALTER TABLE messages ADD COLUMN edited_at INTEGER", []);
        // A plain line for the chat, with the Bot's own machine version kept apart (`for_bot`); `kind` says how the app draws the line.
        let _ = c.execute("ALTER TABLE messages ADD COLUMN for_bot TEXT", []);
        let _ = c.execute("ALTER TABLE messages ADD COLUMN kind TEXT", []);
        // The tool's own error text behind a plain failure line (the app's "Show details"), kept apart from what the Bot reads.
        let _ = c.execute("ALTER TABLE messages ADD COLUMN detail TEXT", []);
        // Emoji reactions on messages: one row per emoji and person ("you" or a Bot id).
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS reactions (
              message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
              emoji TEXT NOT NULL,
              who TEXT NOT NULL,
              created_at INTEGER NOT NULL,
              PRIMARY KEY (message_id, emoji, who)
            );",
        )?;
        // Sprint Bots: made for one Sprint. `sprint_choice` is 'kept' or 'let_go' once the owner answered.
        let _ = c.execute("ALTER TABLE bots ADD COLUMN sprint_id TEXT", []);
        let _ = c.execute("ALTER TABLE bots ADD COLUMN let_go_at INTEGER", []);
        let _ = c.execute("ALTER TABLE bots ADD COLUMN sprint_choice TEXT", []);
        Ok(())
    }

    /// Runs `f` with the database connection. For feature modules' own tables.
    /// Keep it short: the connection is shared and locked while `f` runs.
    /// Claude Code's `total_cost_usd` counts the whole resumed session, not one run.
    /// Stores the session's latest total and returns what this run added. With no earlier
    /// total on record (a new session, or the first run after this was added) the whole
    /// figure counts.
    pub fn session_cost_delta(&self, session_id: &str, total: f64) -> f64 {
        let c = self.c();
        let _ = c.execute("CREATE TABLE IF NOT EXISTS session_costs (session_id TEXT PRIMARY KEY, total REAL NOT NULL)", []);
        let prev: Option<f64> = c.query_row("SELECT total FROM session_costs WHERE session_id = ?", [session_id], |r| r.get(0)).optional().ok().flatten();
        let _ = c.execute("INSERT INTO session_costs (session_id, total) VALUES (?1, ?2) ON CONFLICT(session_id) DO UPDATE SET total = ?2", params![session_id, total]);
        match prev {
            Some(p) if total >= p => total - p,
            _ => total, // first run, or the harness started counting again
        }
    }

    pub fn with<T>(&self, f: impl FnOnce(&Connection) -> T) -> T {
        self.0.write(f)
    }

    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> T) -> T {
        self.0.read(f)
    }

    #[allow(dead_code)]
    pub fn write<T>(&self, f: impl FnOnce(&Connection) -> T) -> T {
        self.0.write(f)
    }

    fn c(&self) -> MutexGuard<'_, Connection> {
        self.0.lock_writer()
    }

    // Bots

    /// The main (lead, point-person) Bot: the one marked primary, else the first Bot by creation. Hidden Bots do not count.
    pub fn main_bot(&self) -> Option<Bot> {
        self.bots().into_iter().find(|b| !b.hidden)
    }

    pub fn bots(&self) -> Vec<Bot> {
        self.read(|c| {
            let mut s = c.prepare("SELECT * FROM bots ORDER BY primary_bot DESC, created_at").unwrap();
            s.query_map([], bot_row).unwrap().filter_map(Result::ok).collect()
        })
    }

    pub fn bot(&self, id: &str) -> Option<Bot> {
        self.read(|c| c.query_row("SELECT * FROM bots WHERE id = ?", [id], bot_row).optional().ok().flatten())
    }

    /// This Bot's own server token (`BOT_TOKEN` in its runs). Made on first use; `rotate_bot_token` replaces it.
    pub fn bot_token(&self, id: &str) -> Option<String> {
        let c = self.c();
        let cur: Option<String> = c.query_row("SELECT api_token FROM bots WHERE id = ?", [id], |r| r.get(0)).optional().ok()??;
        if let Some(t) = cur.filter(|t| t.len() >= 32) {
            return Some(t);
        }
        let t = new_token();
        c.execute("UPDATE bots SET api_token = ? WHERE id = ?", rusqlite::params![t, id]).ok()?;
        Some(t)
    }

    /// Every Bot's stored server token, read only (makes none).
    pub fn all_bot_tokens(&self) -> Vec<String> {
        self.read(|c| {
            let Ok(mut s) = c.prepare("SELECT api_token FROM bots WHERE api_token IS NOT NULL") else { return Vec::new() };
            s.query_map([], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().collect()).unwrap_or_default()
        })
    }

    /// Gives the Bot a fresh token. Runs already going keep the old one and stop working until the next run.
    pub fn rotate_bot_token(&self, id: &str) -> bool {
        self.c().execute("UPDATE bots SET api_token = ? WHERE id = ?", rusqlite::params![new_token(), id]).is_ok_and(|n| n > 0)
    }

    /// The Bot a token belongs to. Compares every stored token in constant time.
    pub fn bot_for_token(&self, token: &str) -> Option<String> {
        let rows: Vec<(String, String)> = self.read(|c| {
            let mut s = c.prepare("SELECT id, api_token FROM bots WHERE api_token IS NOT NULL").ok()?;
            Some(s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).ok()?.filter_map(Result::ok).collect())
        })?;
        let mut found = None;
        for (id, t) in rows {
            if crate::same(t.as_bytes(), token.as_bytes()) {
                found = Some(id);
            }
        }
        found
    }

    pub fn create_bot(&self, name: &str, color: &str, shape: &str, harness: &str, model: Option<&str>, primary: bool) -> Bot {
        self.create_bot_on(name, color, shape, harness, None, model, primary)
    }

    /// A new Bot on an AI provider (see providers.rs). None = the server default for the harness.
    #[allow(clippy::too_many_arguments)]
    pub fn create_bot_on(&self, name: &str, color: &str, shape: &str, harness: &str, provider: Option<&str>, model: Option<&str>, primary: bool) -> Bot {
        let id = crate::short_id();
        self.c()
            .execute(
                "INSERT INTO bots (id, name, color, shape, harness, provider, model, primary_bot, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![id, name, color, shape, harness, provider, model, primary, now()],
            )
            .unwrap();
        self.bot(&id).unwrap()
    }

    pub fn update_bot(&self, id: &str, p: BotPatch) {
        let c = self.c();
        let set = |col: &str, v: &dyn rusqlite::ToSql| {
            c.execute(&format!("UPDATE bots SET {col} = ? WHERE id = ?"), params![v, id]).unwrap();
        };
        if let Some(v) = p.name { set("name", &v) }
        if let Some(v) = p.color { set("color", &v) }
        if let Some(v) = p.shape { set("shape", &v) }
        if let Some(v) = p.harness { set("harness", &v) }
        if let Some(v) = p.provider { set("provider", &v) }
        if let Some(v) = p.model { set("model", &v) }
        if let Some(v) = p.effort { set("effort", &v) }
        if let Some(v) = p.temper { set("temper", &v) }
        if let Some(v) = p.session_id { set("session_id", &v) }
        if let Some(v) = p.hidden { set("hidden", &v) }
        if let Some(v) = p.unread { set("unread", &v) }
    }

    /// Makes one Bot the main (primary) Bot and clears the flag on the others, in one step. Returns the ids whose flag changed.
    pub fn set_primary(&self, id: &str) -> Vec<String> {
        let c = self.c();
        let changed: Vec<String> = c
            .prepare("SELECT id FROM bots WHERE (id = ?1 AND primary_bot = 0) OR (id != ?1 AND primary_bot = 1)")
            .and_then(|mut s| s.query_map([id], |r| r.get::<_, String>(0)).map(|r| r.flatten().collect()))
            .unwrap_or_default();
        let _ = c.execute("UPDATE bots SET primary_bot = CASE WHEN id = ? THEN 1 ELSE 0 END", [id]);
        changed
    }

    /// A Bot's Sprint fields: (sprint id, let-go time, choice). Kept out of `Bot` on purpose.
    pub fn bot_sprint(&self, id: &str) -> (Option<String>, Option<i64>, Option<String>) {
        self.read(|c| {
            c.query_row("SELECT sprint_id, let_go_at, sprint_choice FROM bots WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()
                .ok()
                .flatten()
                .unwrap_or((None, None, None))
        })
    }

    /// Marks a Bot as made for a Sprint (no choice yet).
    pub fn set_bot_sprint(&self, id: &str, sprint_id: Option<&str>) {
        let _ = self.c().execute("UPDATE bots SET sprint_id = ?, sprint_choice = NULL, let_go_at = NULL WHERE id = ?", params![sprint_id, id]);
    }

    /// Records the owner's answer for a Sprint Bot: 'kept', 'let_go' (with the time), or None to undo.
    pub fn set_sprint_choice(&self, id: &str, choice: Option<&str>, let_go_at: Option<i64>) {
        let _ = self.c().execute("UPDATE bots SET sprint_choice = ?, let_go_at = ? WHERE id = ?", params![choice, let_go_at, id]);
    }

    /// Ids of the Bots made for a Sprint, oldest first.
    pub fn sprint_bot_ids(&self, sprint_id: &str) -> Vec<String> {
        self.read(|c| {
            let Ok(mut s) = c.prepare("SELECT id FROM bots WHERE sprint_id = ? ORDER BY created_at, rowid") else { return vec![] };
            s.query_map([sprint_id], |r| r.get::<_, String>(0)).map(|m| m.filter_map(Result::ok).collect()).unwrap_or_default()
        })
    }

    pub fn delete_bot(&self, id: &str) {
        let c = self.c();
        scrubbed_bulk_delete(&c, id, |c| { c.execute("DELETE FROM bots WHERE id = ?", [id]).unwrap(); });
    }

    // Messages

    /// Removes every message in a Bot's chat (reactions go with them).
    pub fn clear_messages(&self, bot_id: &str) {
        let c = self.c();
        c.execute("DELETE FROM reactions WHERE message_id IN (SELECT id FROM messages WHERE bot_id = ?)", [bot_id]).ok();
        scrubbed_bulk_delete(&c, bot_id, |c| { c.execute("DELETE FROM messages WHERE bot_id = ?", [bot_id]).ok(); });
    }

    pub fn messages(&self, bot_id: &str, limit: i64) -> Vec<Message> {
        self.read(|c| {
            let mut s = c
                .prepare("SELECT * FROM (SELECT * FROM messages WHERE bot_id = ? AND hidden = 0 ORDER BY id DESC LIMIT ?) ORDER BY id")
                .unwrap();
            let mut out: Vec<Message> = s.query_map(params![bot_id, limit], message_row).unwrap().filter_map(Result::ok).collect();
            load_reactions(c, &mut out);
            out
        })
    }

    /// The Bot's own messages that hold a card (a question) and were made at or after `since` (milliseconds).
    pub fn cards_since(&self, bot_id: &str, since: i64) -> Vec<Message> {
        self.read(|c| {
            let Ok(mut s) = c.prepare("SELECT * FROM messages WHERE bot_id = ? AND role = 'bot' AND question IS NOT NULL AND created_at >= ? ORDER BY id") else { return vec![] };
            s.query_map(params![bot_id, since], message_row).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default()
        })
    }

    pub fn last_message(&self, bot_id: &str) -> Option<Message> {
        self.read(|c| {
            c.query_row(
                "SELECT * FROM messages WHERE bot_id = ? AND role != 'routine' AND hidden = 0 ORDER BY id DESC LIMIT 1",
                [bot_id],
                message_row,
            )
            .optional()
            .ok()
            .flatten()
        })
    }

    pub fn message(&self, id: i64) -> Option<Message> {
        self.read(|c| {
            let mut m = c.query_row("SELECT * FROM messages WHERE id = ?", [id], message_row).optional().ok().flatten()?;
            load_reactions(c, std::slice::from_mut(&mut m));
            Some(m)
        })
    }

    /// Puts an emoji on a message (`on`) or takes it off. `who` is "you" or a Bot id.
    /// Returns the message's reactions after the change, or None when there is no such message
    /// or the message already has the most emoji it may hold.
    pub fn set_reaction(&self, id: i64, emoji: &str, who: &str, on: bool) -> Option<Vec<Reaction>> {
        let c = self.c();
        let bot_id: String = c.query_row("SELECT bot_id FROM messages WHERE id = ?", [id], |r| r.get(0)).optional().ok().flatten()?;
        let _ = bot_id;
        if on {
            let kinds: i64 = c.query_row("SELECT COUNT(DISTINCT emoji) FROM reactions WHERE message_id = ? AND emoji != ?", params![id, emoji], |r| r.get(0)).unwrap_or(0);
            if kinds >= 12 {
                return None;
            }
            let _ = c.execute("INSERT OR IGNORE INTO reactions (message_id, emoji, who, created_at) VALUES (?, ?, ?, ?)", params![id, emoji, who, now()]);
        } else {
            let _ = c.execute("DELETE FROM reactions WHERE message_id = ? AND emoji = ? AND who = ?", params![id, emoji, who]);
        }
        let mut m = Message { id, bot_id: String::new(), role: String::new(), text: String::new(), question: None, error: false, stopped: false, status: None, from_bot: None, created_at: 0, reactions: Vec::new(), hidden: false, for_bot: None, kind: None, detail: None, versions: 0, typed: false, voice: false };
        load_reactions(&c, std::slice::from_mut(&mut m));
        Some(m.reactions)
    }

    pub fn has_reaction(&self, id: i64, emoji: &str, who: &str) -> bool {
        self.read(|c| c.query_row("SELECT 1 FROM reactions WHERE message_id = ? AND emoji = ? AND who = ?", params![id, emoji, who], |_| Ok(())).optional().ok().flatten().is_some())
    }

    pub fn add_message(&self, bot_id: &str, role: &str, text: &str, question: Option<&Value>, error: bool, status: Option<&str>) -> Message {
        self.add_message_from(bot_id, role, text, question, error, status, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_message_from(&self, bot_id: &str, role: &str, text: &str, question: Option<&Value>, error: bool, status: Option<&str>, from_bot: Option<&str>) -> Message {
        let c = self.c();
        c.execute(
            "INSERT INTO messages (bot_id, role, text, question, error, status, from_bot, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![bot_id, role, text, question.map(|q| q.to_string()), error, status, from_bot, now()],
        )
        .unwrap();
        let id = c.last_insert_rowid();
        drop(c);
        self.message(id).unwrap()
    }

    /// A message from the user's side that shows a plain line in the chat (`shown`, drawn as a `kind` card) while the Bot
    /// reads `for_bot`, which may carry commands and numbers the user should never see.
    pub fn add_message_plain(&self, bot_id: &str, role: &str, shown: &str, for_bot: &str, kind: Option<&str>, status: Option<&str>) -> Message {
        self.add_message_plain_from(bot_id, role, shown, for_bot, kind, status, None)
    }

    /// Like `add_message_plain`, for a message from another Bot. One write, so a crash never leaves the Bot only the plain line.
    /// With no `kind` the app still learns that this line stands for something longer ("note"), so "Try again" never resends it.
    #[allow(clippy::too_many_arguments)]
    pub fn add_message_plain_from(&self, bot_id: &str, role: &str, shown: &str, for_bot: &str, kind: Option<&str>, status: Option<&str>, from_bot: Option<&str>) -> Message {
        let for_bot: String = for_bot.chars().take(100_000).collect();
        let c = self.c();
        c.execute(
            "INSERT INTO messages (bot_id, role, text, for_bot, kind, status, from_bot, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![bot_id, role, shown, for_bot, kind.unwrap_or("note"), status, from_bot, now()],
        )
        .unwrap();
        let id = c.last_insert_rowid();
        drop(c);
        self.message(id).unwrap()
    }

    /// A Bot's chat bubble, in one write. A failed run passes the tool's own error text (keys hidden) and whether the problem is passing.
    pub fn add_bot_message(&self, bot_id: &str, text: &str, question: Option<&Value>, error: bool, status: Option<&str>, detail: Option<(&str, bool)>) -> Message {
        let (detail_text, kind) = match detail {
            Some((raw, passing)) => (Some(hide_secrets(&raw.chars().take(4_000).collect::<String>())), if passing { Some("passing") } else { None }),
            None => (None, None),
        };
        let c = self.c();
        c.execute(
            "INSERT INTO messages (bot_id, role, text, question, error, status, detail, kind, created_at) VALUES (?, 'bot', ?, ?, ?, ?, ?, ?, ?)",
            params![bot_id, text, question.map(|q| q.to_string()), error, status, detail_text, kind, now()],
        )
        .unwrap();
        let id = c.last_insert_rowid();
        drop(c);
        self.message(id).unwrap()
    }

    /// Puts a finished message back in the queue. False when it was not finished (or another tap got there first).
    pub fn requeue_if_done(&self, id: i64) -> bool {
        self.c().execute("UPDATE messages SET status = 'queued' WHERE id = ? AND status = 'done'", [id]).unwrap_or(0) == 1
    }

    pub fn last_id(&self) -> i64 {
        self.read(|c| c.query_row("SELECT COALESCE(MAX(id), 0) FROM messages", [], |r| r.get(0)).unwrap_or(0))
    }

    /// The Bot's chat bubbles written after message `after`.
    pub fn replies_after(&self, bot_id: &str, after: i64) -> Vec<Message> {
        self.read(|c| {
            let mut s = c.prepare("SELECT * FROM messages WHERE bot_id = ? AND id > ? AND role = 'bot' ORDER BY id").unwrap();
            let mut out: Vec<Message> = s.query_map(params![bot_id, after], message_row).unwrap().filter_map(Result::ok).collect();
            load_reactions(c, &mut out);
            out
        })
    }

    /// Keeps the message's current words as an earlier version, then puts `text` in its place: both or neither (one transaction).
    /// `kept` is what to keep when it is more than the message's own text (a reply that had several parts).
    pub fn replace_text(&self, id: i64, text: &str, kept: Option<&str>) -> Result<(), String> {
        let c = self.c();
        let tx = c.unchecked_transaction().map_err(|e| e.to_string())?;
        let (old, made): (String, i64) = tx
            .query_row("SELECT text, COALESCE(edited_at, created_at) FROM messages WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|e| e.to_string())?;
        let n = tx
            .execute("INSERT INTO message_versions (message_id, text, created_at) VALUES (?, ?, ?)", params![id, kept.unwrap_or(&old), made])
            .map_err(|e| e.to_string())?;
        if n != 1 {
            return Err("The earlier words were not saved".into());
        }
        tx.execute("UPDATE messages SET text = ?, error = 0, stopped = 0, detail = NULL, kind = NULL, for_bot = NULL, edited_at = ? WHERE id = ?", params![text, now(), id]).map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    /// The earlier texts of a message, oldest first, as (version id, text, when that text was written).
    pub fn earlier_versions(&self, id: i64) -> Vec<(i64, String, i64)> {
        self.read(|c| {
            let mut s = c.prepare("SELECT id, text, created_at FROM message_versions WHERE message_id = ? ORDER BY id").unwrap();
            s.query_map([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().filter_map(Result::ok).collect()
        })
    }

    /// When the message's current words were written.
    pub fn written_at(&self, id: i64) -> i64 {
        self.read(|c| c.query_row("SELECT COALESCE(edited_at, created_at) FROM messages WHERE id = ?", [id], |r| r.get(0)).unwrap_or(0))
    }

    /// Removes one earlier version for good. True when it existed.
    pub fn delete_version(&self, id: i64, version: i64) -> bool {
        self.c().execute("DELETE FROM message_versions WHERE id = ? AND message_id = ?", params![version, id]).map(|n| n == 1).unwrap_or(false)
    }

    /// Takes the emoji off a message: all of them, or only the Bots' (yours stay).
    pub fn clear_reactions(&self, id: i64, only_bots: bool) {
        let c = self.c();
        let _ = if only_bots { c.execute("DELETE FROM reactions WHERE message_id = ? AND who != 'you'", [id]) } else { c.execute("DELETE FROM reactions WHERE message_id = ?", [id]) };
    }

    /// Deletes one message row for good (its versions and marks go with it).
    pub fn delete_message(&self, id: i64) {
        let _ = self.c().execute("DELETE FROM messages WHERE id = ?", [id]);
    }

    pub fn set_hidden(&self, id: i64) {
        let _ = self.c().execute("UPDATE messages SET hidden = 1 WHERE id = ?", [id]);
    }

    pub fn set_message_text(&self, id: i64, text: &str) {
        self.c().execute("UPDATE messages SET text = ? WHERE id = ?", params![text, id]).unwrap();
    }

    /// Marks a bot message as the owner's stop (the run's "Stopped." line).
    pub fn mark_stopped(&self, id: i64) {
        self.c().execute("UPDATE messages SET stopped = 1 WHERE id = ?", params![id]).unwrap();
    }

    pub fn set_status(&self, id: i64, status: &str) {
        self.c().execute("UPDATE messages SET status = ? WHERE id = ?", params![status, id]).unwrap();
    }

    pub fn set_question(&self, id: i64, q: &Value) {
        self.c().execute("UPDATE messages SET question = ? WHERE id = ?", params![q.to_string(), id]).unwrap();
    }

    pub fn pending(&self) -> Vec<Message> {
        self.read(|c| {
            let mut s = c.prepare("SELECT * FROM messages WHERE status IN ('queued', 'running') ORDER BY id").unwrap();
            s.query_map([], message_row).unwrap().filter_map(Result::ok).collect()
        })
    }

    // Routines

    pub fn routines(&self, bot_id: Option<&str>) -> Vec<Routine> {
        self.read(|c| {
            let mut s = c
                .prepare("SELECT * FROM routines WHERE ?1 IS NULL OR bot_id = ?1 ORDER BY created_at")
                .unwrap();
            s.query_map([bot_id], routine_row).unwrap().filter_map(Result::ok).collect()
        })
    }

    pub fn routine(&self, id: &str) -> Option<Routine> {
        self.read(|c| c.query_row("SELECT * FROM routines WHERE id = ?", [id], routine_row).optional().ok().flatten())
    }

    pub fn add_routine(&self, bot_id: &str, name: &str, cron: &str, instruction: &str) -> Routine {
        let id = crate::short_id();
        self.c()
            .execute(
                "INSERT INTO routines (id, bot_id, name, cron, instruction, created_at) VALUES (?, ?, ?, ?, ?, ?)",
                params![id, bot_id, name, cron, instruction, now()],
            )
            .unwrap();
        self.routine(&id).unwrap()
    }

    pub fn update_routine(&self, id: &str, name: Option<&str>, cron: Option<&str>, instruction: Option<&str>, enabled: Option<bool>) {
        let c = self.c();
        let set = |col: &str, v: &dyn rusqlite::ToSql| {
            c.execute(&format!("UPDATE routines SET {col} = ? WHERE id = ?"), params![v, id]).unwrap();
        };
        if let Some(v) = name { set("name", &v) }
        if let Some(v) = cron { set("cron", &v) }
        if let Some(v) = instruction { set("instruction", &v) }
        if let Some(v) = enabled { set("enabled", &v) }
    }

    pub fn routine_ran(&self, id: &str, at: i64) {
        self.c().execute("UPDATE routines SET last_run_at = ? WHERE id = ?", params![at, id]).unwrap();
    }

    pub fn delete_routine(&self, id: &str) {
        self.c().execute("DELETE FROM routines WHERE id = ?", [id]).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stop_is_marked_on_the_message_and_old_stop_lines_are_marked_once() {
        let dir = std::env::temp_dir().join(format!("db-stopmark-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let bot = db.create_bot("Stopper", "#000000", "x", "claude", None, false);
        // Old lines: the owner's Stop, a real failure, and an ordinary reply.
        let old = db.add_message(&bot.id, "bot", "Stopped.", None, true, None);
        let real = db.add_message(&bot.id, "bot", "Hit the 30 minute limit", None, true, None);
        let plain = db.add_message(&bot.id, "bot", "Done.", None, false, None);
        db.with(|c| c.execute("DELETE FROM settings WHERE key = 'converted_old_stops'", []).unwrap());
        db.with(crate::features::migrate);
        let json = |id: i64| serde_json::to_value(db.message(id).unwrap()).unwrap();
        assert_eq!(json(old.id)["stopped"], true);
        assert!(json(real.id).get("stopped").is_none() && json(plain.id).get("stopped").is_none());
        // A real failure that says "Stopped." later is not marked by the next start.
        let later = db.add_message(&bot.id, "bot", "Stopped.", None, true, None);
        db.with(crate::features::migrate);
        assert!(json(later.id).get("stopped").is_none());
        db.mark_stopped(later.id);
        assert_eq!(json(later.id)["stopped"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_held_message_says_so_and_never_shows_its_status() {
        let dir = std::env::temp_dir().join(format!("db-held-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = Db::open(&dir.join("app.sqlite")).unwrap();
        let bot = db.create_bot("Anchor", "#fff", "bean", "none", None, true);
        let held = db.add_message(&bot.id, "bot", "A quiet reply", None, false, Some("held"));
        let quiet_routine = db.add_message(&bot.id, "routine", "Check", None, false, Some("held"));
        let others: Vec<Message> = [Some("queued"), Some("running"), Some("done"), None].iter().map(|s| db.add_message(&bot.id, "user", "Hi", None, false, *s)).collect();
        // The message as returned by the write, and as read back for the chat list.
        for m in [&held, &quiet_routine] {
            let v = serde_json::to_value(m).unwrap();
            assert_eq!(v["held"], true);
            assert!(v.get("status").is_none());
        }
        for m in &others {
            let v = serde_json::to_value(m).unwrap();
            assert!(v.get("held").is_none() && v.get("status").is_none(), "{v}");
        }
        let listed: Vec<Value> = db.messages(&bot.id, 100).iter().map(|m| serde_json::to_value(m).unwrap()).collect();
        assert_eq!(listed.iter().filter(|v| v["held"] == true).count(), 2);
        assert_eq!(listed.len(), 6);
        // Nothing else changed: the same keys as before, plus held.
        let keys: std::collections::BTreeSet<String> = serde_json::to_value(&held).unwrap().as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys, ["at", "botId", "error", "fromBot", "held", "id", "question", "role", "text"].iter().map(|s| s.to_string()).collect());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_database_from_before_temper_still_opens_and_gains_the_column() {
        let dir = std::env::temp_dir().join(format!("db-temper-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.sqlite");
        {
            // The bots table as it was before temper (and effort) existed, with a stored Bot.
            let c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE bots (id TEXT PRIMARY KEY, name TEXT NOT NULL, color TEXT NOT NULL, shape TEXT NOT NULL, harness TEXT NOT NULL,
                   model TEXT, session_id TEXT, primary_bot INTEGER NOT NULL DEFAULT 0, hidden INTEGER NOT NULL DEFAULT 0,
                   unread INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL);
                 INSERT INTO bots (id, name, color, shape, harness, primary_bot, created_at) VALUES ('old', 'Old', '#fff', 'gem', 'claude', 1, 1);",
            )
            .unwrap();
        }
        let db = Db::open(&path).unwrap();
        let old = db.bot("old").unwrap();
        assert_eq!((old.shape.as_str(), old.temper.as_deref()), ("gem", None));
        assert!(serde_json::to_value(&old).unwrap()["temper"].is_null());
        db.update_bot("old", BotPatch { temper: Some(Some("sleepy".into())), ..Default::default() });
        assert_eq!(db.bot("old").unwrap().temper.as_deref(), Some("sleepy"));
        drop(db);
        // Opening it again (the column now exists) is fine and keeps the value.
        assert_eq!(Db::open(&path).unwrap().bot("old").unwrap().temper.as_deref(), Some("sleepy"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_reads_and_writes_without_deadlock() {
        let dir = std::env::temp_dir().join(format!("db-pool-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = std::sync::Arc::new(Db::open(&dir.join("app.sqlite")).unwrap());
        let bot = db.create_bot("Pool", "#000000", "gem", "claude", None, true);

        let mut writers = Vec::new();
        for w in 0..4 {
            let db = std::sync::Arc::clone(&db);
            let bid = bot.id.clone();
            writers.push(std::thread::spawn(move || {
                for i in 0..25 {
                    db.add_message(&bid, "user", &format!("msg-{w}-{i}"), None, false, None);
                }
            }));
        }
        let mut readers = Vec::new();
        for _ in 0..6 {
            let db = std::sync::Arc::clone(&db);
            let bid = bot.id.clone();
            readers.push(std::thread::spawn(move || {
                for _ in 0..40 {
                    let _ = db.bots();
                    let _ = db.messages(&bid, 20);
                    let _ = db.last_id();
                }
            }));
        }
        for h in writers {
            h.join().unwrap();
        }
        for h in readers {
            h.join().unwrap();
        }
        assert_eq!(db.messages(&bot.id, 200).len(), 100);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod session_cost_tests {
    #[test]
    fn a_resumed_session_counts_only_what_the_run_added() {
        let db = super::Db::open(std::path::Path::new(":memory:")).unwrap();
        assert!((db.session_cost_delta("s1", 1.453094) - 1.453094).abs() < 1e-9);
        assert!((db.session_cost_delta("s1", 1.517006) - 0.063912).abs() < 1e-9);
        assert!((db.session_cost_delta("s2", 0.2) - 0.2).abs() < 1e-9);
        assert!((db.session_cost_delta("s1", 0.01) - 0.01).abs() < 1e-9);
    }
}
