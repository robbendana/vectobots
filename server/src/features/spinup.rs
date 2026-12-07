//! The head Bot starts Sprints and Huddles on the owner's say-so (group-chats plan, section 3).
//!
//! The server, not the Bot, decides whether a spin-up needs the approval card. It is card-free only when ALL hold:
//! the Bot is the head (primary) Bot; its current run was started by a message the owner typed (not a Bot note,
//! queued job, tag, routine or room run); that message's own words ask for a spin-up; the money and count limits
//! below allow it. The flag `--owner-said` alone is never trusted. The OK is used once: it belongs to that owner
//! message and that run, so it never passes to tagged Bots, queued jobs or later runs.

use super::Feature;
use crate::db::{now, Bot, BotPatch};
use crate::runner::App;
use rusqlite::{params, Connection};

pub struct F;

#[cfg(test)]
#[path = "spinup_tests.rs"]
mod tests;

/// A card-free Sprint always gets exactly this cap. A Bot can never raise it, and a larger cap shows the card.
pub const SPRINT_CAP_USD: f64 = 5.0;
/// What a card-free Huddle counts toward the day's total (a Huddle has no cap of its own).
pub const HUDDLE_DAY_USD: f64 = 1.0;
/// What a card-free Group chat counts toward the day's total: its default daily cap.
pub const GROUP_DAY_USD: f64 = 2.0;
/// Card-free spin-ups total at most this much per UTC day. After that every spin-up shows the card.
pub const DAY_LIMIT_USD: f64 = 15.0;
/// At most this many head-made Sprints and Group chats running at once. The next one shows the card.
pub const MAX_RUNNING: i64 = 3;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// Nouns in the OWNER'S OWN message that count as asking for each kind of spin-up (English and Spanish, lower case,
/// matched as whole words). Verbs such as "lanza" or "inicia" never count on their own, and a noun only unlocks its own kind:
/// "start a huddle" cannot unlock a Sprint.
pub const SPRINT_WORDS: [&str; 2] = ["sprint", "sprints"];
pub const HUDDLE_WORDS: [&str; 3] = ["huddle", "huddles", "junta rapida"];
pub const GROUP_WORDS: [&str; 8] = ["group chat", "group chats", "chat grupal", "chat de grupo", "grupo", "grupos", "equipo", "equipos"];

impl Feature for F {
    fn name(&self) -> &'static str {
        "spinup"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS owner_typed (message_id INTEGER PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS spinups (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               message_id INTEGER NOT NULL,
               kind TEXT NOT NULL,
               ref_id TEXT NOT NULL DEFAULT '',
               usd REAL NOT NULL DEFAULT 0,
               at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS spinups_message ON spinups(message_id, kind);",
        )
        .expect("spinup tables");
    }
}

/// Remembers that the owner typed this message themselves.
pub fn mark_typed(app: &App, message_id: i64) {
    app.db.with(|c| c.execute("INSERT OR IGNORE INTO owner_typed (message_id) VALUES (?)", [message_id]).ok());
}

/// True when the owner typed this message themselves (the mark is written only for the owner's typed words, never for a message a Bot posts).
pub fn owner_typed(app: &App, message_id: i64) -> bool {
    app.db.with(|c| c.query_row("SELECT 1 FROM owner_typed WHERE message_id = ?", [message_id], |_| Ok(true)).unwrap_or(false))
}

/// True when the text asks for this kind of spin-up ("sprint", "huddle" or "group"; a burst counts as "group"):
/// one of the kind's own nouns appears as whole words (accents ignored).
pub fn asks_for_spinup(text: &str, kind: &str) -> bool {
    let text = &super::files::without_reply_quotes(text); // quoted Bot words are not a request
    let words: &[&str] = match kind {
        "sprint" => &SPRINT_WORDS,
        "huddle" | "ask" => &HUDDLE_WORDS,
        "group" => &GROUP_WORDS,
        _ => return false,
    };
    let fold = |c: char| match c {
        'á' | 'à' | 'ä' => 'a',
        'é' | 'è' | 'ë' => 'e',
        'í' | 'ì' | 'ï' => 'i',
        'ó' | 'ò' | 'ö' => 'o',
        'ú' | 'ù' | 'ü' => 'u',
        c => c,
    };
    let t: String = text.to_lowercase().chars().map(|c| if c.is_alphanumeric() { fold(c) } else { ' ' }).collect();
    let padded = format!(" {} ", t.split_whitespace().collect::<Vec<_>>().join(" "));
    words.iter().any(|w| padded.contains(&format!(" {w} ")))
}

/// The owner message that started this Bot's current run, when a card-free spin-up may rest on it:
/// the Bot is the head Bot, the run is a plain owner run (role "user"), the owner typed the message,
/// and its raw text names the noun of this `kind` ("sprint", "huddle" or "group"). Anything else is None, and the card is shown.
pub fn owner_run(app: &App, bot: &Bot, kind: &str) -> Option<i64> {
    if !bot.primary {
        return None;
    }
    let (mid, role) = app.current_task(&bot.id)?;
    if role != "user" {
        return None;
    }
    let typed: bool = app.db.with(|c| c.query_row("SELECT 1 FROM owner_typed WHERE message_id = ?", [mid], |_| Ok(true)).unwrap_or(false));
    if !typed {
        return None;
    }
    let msg = app.db.message(mid).filter(|m| m.bot_id == bot.id && m.role == "user")?;
    asks_for_spinup(&msg.text, kind).then_some(mid)
}

/// Reserves a card-free spin-up for owner message `message_id`, in one database step so two commands
/// at once cannot both pass. `kind` is "sprint", "huddle", "ask" or "group". Returns the reservation id,
/// or the reason the card is needed instead.
pub fn reserve(app: &App, message_id: i64, kind: &str, usd: f64) -> Result<i64, String> {
    // The Limits page row (No limit unless the owner set one), read before the database step below.
    let day_cap = super::all_limits::rule(app, "spinup", "day").map(|r| (r.amount, super::all_limits::spent_in(app, "spinup", "day", r.mode)));
    app.db.with(|c| {
        let used: i64 = c.query_row("SELECT COUNT(*) FROM spinups WHERE message_id = ? AND kind = ?", params![message_id, kind], |r| r.get(0)).unwrap_or(0);
        if used > 0 {
            return Err(format!("your message already started one {kind}"));
        }
        let t = now();
        let _ = t;
        if let Some((amount, used)) = day_cap {
            if used + usd > amount + 1e-9 {
                return Err(format!("card-free spin-ups reached their ${amount:.0} limit"));
            }
        }
        if kind == "sprint" || kind == "group" {
            let _n: i64 = c
                .query_row(
                    "SELECT COUNT(*) FROM spinups s WHERE s.kind IN ('sprint', 'group') AND (s.ref_id = ''
                       OR EXISTS (SELECT 1 FROM rooms r WHERE s.kind = 'sprint' AND r.id = s.ref_id AND r.status = 'active')
                       OR EXISTS (SELECT 1 FROM group_chats g WHERE s.kind = 'group' AND g.id = s.ref_id AND g.status = 'active'))",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0);
        }
        c.execute("INSERT INTO spinups (message_id, kind, ref_id, usd, at) VALUES (?, ?, '', ?, ?)", params![message_id, kind, usd, t]).map_err(|e| e.to_string())?;
        Ok(c.last_insert_rowid())
    })
}

/// The one head-made burst per spin-up (the exception to "a burst needs the owner's tap"): the Group chat must be one
/// this same owner message spun up card-free, and the message gets one burst only. Reserved before the burst opens.
pub fn reserve_burst(app: &App, message_id: i64, group_id: &str) -> Result<i64, String> {
    let made: bool = app.db.with(|c| c.query_row("SELECT 1 FROM spinups WHERE message_id = ? AND kind = 'group' AND ref_id = ?", params![message_id, group_id], |_| Ok(true)).unwrap_or(false));
    if !made {
        return Err("a burst from your head Bot needs a group chat it just made for your message".into());
    }
    reserve(app, message_id, "burst", 0.0)
}

/// Ties a reservation to the room or huddle that was made.
pub fn attach(app: &App, reservation: i64, ref_id: &str) {
    app.db.with(|c| c.execute("UPDATE spinups SET ref_id = ? WHERE id = ?", params![ref_id, reservation]).ok());
}

/// Gives a reservation back when nothing was made.
pub fn release(app: &App, reservation: i64) {
    app.db.with(|c| c.execute("DELETE FROM spinups WHERE id = ?", [reservation]).ok());
}

/// One line in the owner's chat with the head Bot.
pub fn report(app: &App, head: &Bot, line: &str) {
    let m = app.db.add_message(&head.id, "bot", line, None, false, None);
    app.db.update_bot(&head.id, BotPatch { unread: Some(true), ..Default::default() });
    app.push_message(&m);
}
