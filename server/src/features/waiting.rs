//! Waiting on you, waiting on others, parked; and the data for the morning briefing.
//! Owned by WP3. See megabots-master-spec.md, Part 2.
//! The two public functions below are called by other modules (WP1 delegation): keep
//! their signatures.
//!
//! Time zones: deadlines are read in the user's `timezone` setting, but only as a fixed
//! offset (no daylight saving). That is exact for America/Mexico_City (UTC-6 all year since
//! 2022); other zones can be off by an hour in summer. The web page shows times with the
//! browser's full time zone data.

use super::{settings, user_only, AppState, Caller, Feature};
use crate::db::{now, Message};
use crate::runner::App;
use axum::extract::{Path, State};
use axum::routing;
use axum::{Extension, Json, Router};
use chrono::{Datelike, FixedOffset, NaiveDate, NaiveDateTime, TimeZone, Weekday};
use rusqlite::{params, Connection, Row};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

pub struct F;

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
/// A card nobody answered for this long moves to Parked.
const PARK_AFTER: i64 = 24 * HOUR;

impl Feature for F {
    fn name(&self) -> &'static str {
        "waiting"
    }
    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS waiting (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              bot_id TEXT NOT NULL,
              kind TEXT NOT NULL,
              title TEXT NOT NULL,
              detail TEXT NOT NULL DEFAULT '',
              deadline_at INTEGER,
              blocking INTEGER NOT NULL DEFAULT 0,
              money_or_job INTEGER NOT NULL DEFAULT 0,
              status TEXT NOT NULL DEFAULT 'open',
              message_id INTEGER,
              asked_count INTEGER NOT NULL DEFAULT 0,
              created_at INTEGER NOT NULL,
              closed_at INTEGER,
              expires_at INTEGER,
              outcome TEXT,
              who TEXT
            );
            CREATE INDEX IF NOT EXISTS waiting_status ON waiting(status, created_at);
            CREATE INDEX IF NOT EXISTS waiting_msg ON waiting(message_id);",
        )
        .unwrap();
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/waiting", routing::get(list).post(create))
            .route("/waiting/{id}", routing::post(act))
            .route("/briefing-data", routing::get(briefing))
    }
    fn on_start(&self, app: &Arc<App>) {
        let app = app.clone();
        cleanup_stale_once(&app);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(300)).await;
                sweep(&app);
            }
        });
    }
    fn prompt(&self, app: &App, bot: &crate::db::Bot) -> Option<String> {
        let mut s = String::from(
            "## The waiting list\n\
             Only add blockers needing Rob or deadlines via `botctl waiting add \"<title>\" [--deadline \"...\"] [--blocking] [--money]` (or `waiting others \"<who>\" \"<what>\"`; close with `waiting done <id>`, check `waiting list`). Ask once; parked items stay parked.\n",
        );
        // What is open for THIS Bot right now. The app shows "Needs you" for as long as one is open, so a Bot that no longer needs Rob must close it.
        let mine: Vec<Item> = load(app, "status = 'open' AND kind != 'others'").into_iter().filter(|i| i.bot_id == bot.id).take(8).collect();
        if !mine.is_empty() {
            s.push_str("- Open for you now (Rob sees \"Needs you\" next to your name while any of these is open):\n");
            for i in &mine {
                s.push_str(&format!("  #{} [{}] {}\n", i.id, i.kind, clip(&i.title, 120)));
            }
            s.push_str("  If you no longer need Rob for one (he answered in chat, you solved it, or you are only waiting on a fix or on your own work), close it NOW with `botctl waiting done <id>`. If you still need him, say in one plain line what you need. Never tell Rob you need nothing while one of these is open.\n  When you finish a task and one of these is STILL open, end your reply with one line: \"Something's pending: <what>. Do it now or later?\" When Rob says later, run `botctl waiting park <id>` (it stops showing as needing him); when he says now, do it, then `botctl waiting done <id>`.\n");
        }
        if bot.primary {
            s.push_str("- You keep the waiting list tidy and write the morning briefing: run `botctl briefing-data` and use it, and nothing else, as the facts.\n");
        }
        Some(s)
    }
    fn on_card_posted(&self, app: &App, m: &Message) {
        let Some(q) = m.question.as_ref() else { return };
        if q["picked"].is_number() {
            return; // already answered
        }
        let title = q["title"].as_str().unwrap_or("").trim();
        let has_options = q["options"].as_array().is_some_and(|o| !o.is_empty());
        if title.is_empty() || !has_options {
            return;
        }
        let kind = if q["approval"] == json!(true) {
            "approval"
        } else if q["handoff"] == json!(true) {
            "handoff"
        } else if q["loginForm"].is_object() {
            "login"
        } else if q["draft"].is_object() || q["draft"] == json!(true) {
            "decision"
        } else if q["playbook"] == json!(true) {
            "playbook"
        } else if q["nudge"] == json!(true) {
            if q["kind"] == "did" { "did" } else { "nudge" }
        } else {
            "question"
        };
        let detail = q["detail"].as_str().unwrap_or("");
        let expires = q["expiresAt"].as_i64();
        let money = kind == "approval" && (q["credits"].is_string() || looks_like_money(&format!("{title} {detail}")));
        let dup = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM waiting WHERE message_id = ? AND kind != 'others'", [m.id], |r| r.get::<_, i64>(0)).unwrap_or(0));
        if dup > 0 {
            return;
        }
        insert(app, &m.bot_id, kind, title, detail, None, kind == "approval" || kind == "handoff", money, Some(m.id), expires, None);
    }
    fn on_card_answered(&self, app: &App, m: &Message, answer: &str) {
        if answer == "expired" {
            // Expired approvals wait in Parked, with "Ask again".
            let changed = app.db.with(|c| c.execute("UPDATE waiting SET status = 'parked', outcome = 'expired' WHERE message_id = ? AND status = 'open'", [m.id]).unwrap_or(0));
            if changed > 0 {
                app.send(json!({ "type": "waiting" }));
            }
        } else {
            close_for_message(app, m.id, answer);
        }
    }
}

fn looks_like_money(s: &str) -> bool {
    let s = s.to_lowercase();
    ["pay", "invoice", "purchase", "buy ", "checkout", "$", "subscribe", "job application", "apply", "credits", "charged", "price:"].iter().any(|w| s.contains(w))
}

/// Records something a Bot is waiting on someone else for (a delegation to another Bot,
/// a reply from a person). Returns the item id. `deadline_at` is ms since epoch.
pub fn add_waiting_on_others(app: &App, bot_id: &str, who: &str, what: &str, deadline_at: Option<i64>, message_id: Option<i64>) -> Option<i64> {
    let who: String = who.trim().chars().take(120).collect();
    insert(app, bot_id, "others", &clip(what, 300), "", deadline_at, false, false, message_id, None, Some(&who))
}

/// Puts a server alert (low disk, spending limit) on the "Waiting on you" list, under the
/// primary Bot. Returns the item id.
pub fn add_alert(app: &App, title: &str, detail: &str) -> Option<i64> {
    let bot = app.db.bots().into_iter().find(|b| b.primary)?;
    insert(app, &bot.id, "alert", &clip(title, 300), &clip(detail, 600), None, false, false, None, None, None)
}

/// A review item for an artifact (Review page). Returns the item id.
pub fn add_review(app: &App, bot_id: &str, title: &str, detail: &str, message_id: i64) -> Option<i64> {
    insert(app, bot_id, "artifact", title, detail, None, false, false, Some(message_id), None, None)
}

/// A new version of an artifact replaces the card an open (or parked) review item points at.
/// Returns false if there was no such item, so the caller adds a new one.
pub fn move_review(app: &App, old_message_id: i64, new_message_id: i64, title: &str, detail: &str) -> bool {
    let changed = app.db.with(|c| {
        c.execute(
            "UPDATE waiting SET message_id = ?, title = ?, detail = ?, status = 'open', outcome = NULL, created_at = ? WHERE message_id = ? AND kind = 'artifact' AND status IN ('open', 'parked')",
            params![new_message_id, clip(title, 300), clip(detail, 2000), now(), old_message_id],
        )
        .unwrap_or(0)
    });
    if changed > 0 {
        app.send(json!({ "type": "waiting" }));
    }
    changed > 0
}

/// Re-opens an artifact review item that `close_for_message` closed with this outcome (a deleted
/// artifact that was restored). Returns true if an item was re-opened.
pub fn reopen_for_message(app: &App, message_id: i64, outcome: &str) -> bool {
    let changed = app.db.with(|c| {
        c.execute(
            "UPDATE waiting SET status = 'open', closed_at = NULL, outcome = NULL WHERE message_id = ? AND kind = 'artifact' AND status = 'done' AND outcome = ?",
            params![message_id, outcome],
        )
        .unwrap_or(0)
    });
    if changed > 0 {
        app.send(json!({ "type": "waiting" }));
    }
    changed > 0
}

/// Closes the open item linked to this message (a delegation got its reply, a card was answered).
pub fn close_for_message(app: &App, message_id: i64, outcome: &str) {
    let outcome: String = outcome.chars().take(200).collect();
    let changed = app.db.with(|c| {
        c.execute(
            "UPDATE waiting SET status = 'done', closed_at = ?, outcome = ? WHERE message_id = ? AND status IN ('open', 'parked')",
            params![now(), outcome, message_id],
        )
        .unwrap_or(0)
    });
    if changed > 0 {
        app.send(json!({ "type": "waiting" }));
    }
}

fn clip(s: &str, n: usize) -> String {
    s.trim().chars().take(n).collect()
}

#[allow(clippy::too_many_arguments)]
fn insert(app: &App, bot_id: &str, kind: &str, title: &str, detail: &str, deadline: Option<i64>, blocking: bool, money: bool, message_id: Option<i64>, expires: Option<i64>, who: Option<&str>) -> Option<i64> {
    let id = app.db.with(|c| {
        c.execute(
            "INSERT INTO waiting (bot_id, kind, title, detail, deadline_at, blocking, money_or_job, status, message_id, created_at, expires_at, who)
             VALUES (?, ?, ?, ?, ?, ?, ?, 'open', ?, ?, ?, ?)",
            params![bot_id, kind, clip(title, 300), clip(detail, 2000), deadline, blocking, money, message_id, now(), expires, who],
        )
        .ok()
        .map(|_| c.last_insert_rowid())
    });
    if id.is_some() {
        app.send(json!({ "type": "waiting" }));
    }
    id
}

// ---------------------------------------------------------------------------------------
// Items and ordering
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: i64,
    pub bot_id: String,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub deadline_at: Option<i64>,
    pub blocking: bool,
    pub money_or_job: bool,
    pub status: String,
    pub message_id: Option<i64>,
    pub asked_count: i64,
    pub created_at: i64,
    pub closed_at: Option<i64>,
    pub expires_at: Option<i64>,
    pub outcome: Option<String>,
    pub who: Option<String>,
}

const COLS: &str = "id, bot_id, kind, title, detail, deadline_at, blocking, money_or_job, status, message_id, asked_count, created_at, closed_at, expires_at, outcome, who";

fn row(r: &Row) -> rusqlite::Result<Item> {
    Ok(Item {
        id: r.get(0)?,
        bot_id: r.get(1)?,
        kind: r.get(2)?,
        title: r.get(3)?,
        detail: r.get(4)?,
        deadline_at: r.get(5)?,
        blocking: r.get(6)?,
        money_or_job: r.get(7)?,
        status: r.get(8)?,
        message_id: r.get(9)?,
        asked_count: r.get(10)?,
        created_at: r.get(11)?,
        closed_at: r.get(12)?,
        expires_at: r.get(13)?,
        outcome: r.get(14)?,
        who: r.get(15)?,
    })
}

fn load(app: &App, where_: &str) -> Vec<Item> {
    app.db.with(|c| {
        let mut s = c.prepare(&format!("SELECT {COLS} FROM waiting WHERE {where_} ORDER BY id")).unwrap();
        s.query_map([], row).unwrap().flatten().collect()
    })
}

fn get_item(app: &App, id: i64) -> Option<Item> {
    app.db.with(|c| c.query_row(&format!("SELECT {COLS} FROM waiting WHERE id = ?"), [id], row).ok())
}

/// The order of the "needs you" list: 1) deadline within the next 48 hours (overdue first),
/// soonest first; 2) blocking; 3) money or job search; 4) the rest. Within 2 to 4, oldest first.
pub fn order(items: &mut [Item], now: i64) {
    let tier = |i: &Item| match i.deadline_at {
        Some(d) if d <= now + 2 * DAY => 0,
        _ if i.blocking => 1,
        _ if i.money_or_job => 2,
        _ => 3,
    };
    items.sort_by_key(|i| (tier(i), if tier(i) == 0 { i.deadline_at.unwrap_or(0) } else { i.created_at }, i.id));
}

/// Moves items that went stale: expired approvals, cards nobody answered for 24 hours, and
/// items whose card was answered some other way.
pub fn sweep(app: &App) {
    let t = now();
    let mut changed = 0;
    let mut moved = Vec::new();
    // A board (artifact) review that was already decided or deleted no longer waits on anyone, whatever its row still says.
    for it in load(app, "status = 'open' AND kind = 'artifact' AND message_id IS NOT NULL") {
        let aid = it.message_id.and_then(|m| app.db.message(m)).and_then(|m| m.question).and_then(|q| q["artifact"]["id"].as_i64());
        let Some(aid) = aid else { continue };
        let st: Option<String> = app.db.with(|c| c.query_row("SELECT status FROM artifacts WHERE id = ?", [aid], |r| r.get(0)).ok());
        if st.as_deref().is_none_or(|s| s != "pending") {
            let n = app.db.with(|c| c.execute("UPDATE waiting SET status = 'done', closed_at = ?1, outcome = 'answered' WHERE id = ?2", params![t, it.id]).unwrap_or(0));
            changed += n;
            moved.extend(it.message_id.filter(|_| n > 0));
        }
    }
    for it in load(app, "status = 'open' AND message_id IS NOT NULL AND kind NOT IN ('others', 'artifact')") {
        let q = it.message_id.and_then(|m| app.db.message(m)).and_then(|m| m.question);
        let picked = q.as_ref().is_some_and(|q| q["picked"].is_number());
        let expired_card = q.as_ref().is_some_and(|q| q["expired"] == json!(true));
        let sql = if picked && !expired_card {
            "UPDATE waiting SET status = 'done', closed_at = ?1, outcome = 'answered' WHERE id = ?2"
        } else if expired_card || it.expires_at.is_some_and(|e| e < t) {
            "UPDATE waiting SET status = 'parked', outcome = 'expired' WHERE id = ?2 AND ?1 > 0"
        } else if t - it.created_at > PARK_AFTER {
            "UPDATE waiting SET status = 'parked', outcome = 'no answer' WHERE id = ?2 AND ?1 > 0"
        } else {
            continue;
        };
        let n = app.db.with(|c| c.execute(sql, params![t, it.id]).unwrap_or(0));
        changed += n;
        moved.extend(it.message_id.filter(|_| n > 0));
    }
    super::requests::settle_stale(app);
    if changed > 0 {
        app.send(json!({ "type": "waiting" }));
    }
    moved.into_iter().for_each(|m| super::waiting_changed(app, m));
}

/// One time, on upgrade: open items nobody can answer any more (no card, a deleted card, an answered card)
/// move to Parked, so an old row cannot keep a Bot on "Needs you" after a restart. Nothing is deleted.
pub fn cleanup_stale_once(app: &App) {
    if super::settings::get(app, "waiting_cleanup_v1").is_some() {
        return;
    }
    sweep(app);
    let t = now();
    let mut n = 0;
    for it in load(app, "status = 'open' AND kind != 'others'") {
        let q = it.message_id.and_then(|m| app.db.message(m)).and_then(|m| m.question);
        let live = q.as_ref().is_some_and(|q| !q["picked"].is_number() && q["expired"] != json!(true));
        if live {
            continue;
        }
        n += app.db.with(|c| c.execute("UPDATE waiting SET status = 'parked', outcome = 'cleanup' WHERE id = ?2 AND ?1 > 0", params![t, it.id]).unwrap_or(0));
    }
    super::settings::set(app, "waiting_cleanup_v1", "1");
    if n > 0 {
        app.send(json!({ "type": "waiting" }));
    }
}

/// True for a short message that tells a Bot to drop it for now ("stand down", "later", "never mind").
pub fn is_stand_down(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    if t.is_empty() || t.split_whitespace().count() > 8 {
        return false;
    }
    ["stand down", "never mind", "nevermind", "not now", "later", "forget it", "leave it", "drop it", "déjalo", "dejalo", "olvídalo", "olvidalo", "después", "despues", "ahorita no", "no por ahora"]
        .iter()
        .any(|p| t.contains(p))
}

/// The owner told this Bot to stand down: whatever it had open for them moves to Parked, so nothing keeps showing "Needs you".
pub fn park_for_standdown(app: &App, bot_id: &str, text: &str) {
    if !is_stand_down(text) {
        return;
    }
    let n = app.db.with(|c| c.execute("UPDATE waiting SET status = 'parked', outcome = 'later' WHERE bot_id = ? AND status = 'open' AND kind != 'others'", [bot_id]).unwrap_or(0));
    if n > 0 {
        app.send(json!({ "type": "waiting" }));
    }
}

// ---------------------------------------------------------------------------------------
// Deadlines
// ---------------------------------------------------------------------------------------

/// Standard offset east of UTC, in seconds, for a few common zones; UTC-6 otherwise.
/// Fixed: daylight saving is ignored (see the module note).
pub fn tz_offset_secs(name: &str) -> i32 {
    let n = name.trim();
    let table: &[(&str, i32)] = &[
        ("America/Mexico_City", -6 * 3600), ("America/Monterrey", -6 * 3600), ("America/Chicago", -6 * 3600),
        ("America/New_York", -5 * 3600), ("America/Bogota", -5 * 3600), ("America/Lima", -5 * 3600), ("America/Toronto", -5 * 3600),
        ("America/Denver", -7 * 3600), ("America/Phoenix", -7 * 3600), ("America/Los_Angeles", -8 * 3600), ("America/Tijuana", -8 * 3600),
        ("America/Sao_Paulo", -3 * 3600), ("America/Argentina/Buenos_Aires", -3 * 3600), ("America/Santiago", -4 * 3600),
        ("UTC", 0), ("GMT", 0), ("Europe/London", 0), ("Europe/Madrid", 3600), ("Europe/Paris", 3600), ("Europe/Berlin", 3600),
        ("Asia/Dubai", 4 * 3600), ("Asia/Kolkata", 19_800), ("Asia/Tokyo", 9 * 3600), ("Australia/Sydney", 10 * 3600),
    ];
    if let Some((_, s)) = table.iter().find(|(z, _)| z.eq_ignore_ascii_case(n)) {
        return *s;
    }
    // "UTC+5", "GMT-3", "UTC-06:00"
    let up = n.to_uppercase();
    for p in ["UTC", "GMT"] {
        if let Some(rest) = up.strip_prefix(p)
            && let Some(sign) = rest.chars().next().filter(|c| *c == '+' || *c == '-')
        {
            let body = &rest[1..];
            let (h, m) = body.split_once(':').unwrap_or((body, "0"));
            if let (Ok(h), Ok(m)) = (h.parse::<i32>(), m.parse::<i32>())
                && h <= 14
                && m < 60
            {
                let s = h * 3600 + m * 60;
                return if sign == '-' { -s } else { s };
            }
        }
    }
    -6 * 3600
}

fn user_offset(app: &App) -> i32 {
    tz_offset_secs(&settings::get(app, "timezone").unwrap_or_default())
}

pub const DEADLINE_HELP: &str = "Try 'tomorrow 5pm', 'Fri 9am', 'in 3 hours' or '2026-11-20'.";

fn weekday(s: &str) -> Option<Weekday> {
    Some(match s {
        "mon" | "monday" => Weekday::Mon,
        "tue" | "tues" | "tuesday" => Weekday::Tue,
        "wed" | "weds" | "wednesday" => Weekday::Wed,
        "thu" | "thur" | "thurs" | "thursday" => Weekday::Thu,
        "fri" | "friday" => Weekday::Fri,
        "sat" | "saturday" => Weekday::Sat,
        "sun" | "sunday" => Weekday::Sun,
        _ => return None,
    })
}

fn month(s: &str) -> Option<u32> {
    const SHORT: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    const FULL: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    SHORT.iter().position(|x| *x == s).or_else(|| FULL.iter().position(|x| *x == s)).or((s == "sept").then_some(8)).map(|i| i as u32 + 1)
}

/// "5pm", "5:30pm", "17:00" -> (hour, minute). A bare number is not a time.
fn time_token(t: &str) -> Option<(u32, u32)> {
    let (body, ampm) = if let Some(b) = t.strip_suffix("am") {
        (b, Some(false))
    } else if let Some(b) = t.strip_suffix("pm") {
        (b, Some(true))
    } else {
        (t, None)
    };
    let (h, m) = match body.split_once(':') {
        Some((h, m)) => (h, m),
        None if ampm.is_some() => (body, "0"),
        None => return None,
    };
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    if m > 59 {
        return None;
    }
    match ampm {
        Some(pm) if (1..=12).contains(&h) => Some(((h % 12) + if pm { 12 } else { 0 }, m)),
        Some(_) => None,
        None if h < 24 => Some((h, m)),
        None => None,
    }
}

/// Reads a deadline written in plain words, as ms since epoch, in the given fixed offset.
/// Understands "tomorrow 5pm", "today", "Fri 9am", "next monday", "in 3 hours", "nov 20 2pm",
/// "2026-11-20", "2026-11-20 14:30", and full ISO times with an offset.
/// A day without a time means 5 PM; an ISO date alone means the end of that day.
pub fn parse_deadline(input: &str, now_ms: i64, offset_secs: i32) -> Option<i64> {
    let raw = input.trim();
    if raw.is_empty() || raw.len() > 80 {
        return None;
    }
    if let Ok(d) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Some(d.timestamp_millis());
    }
    let off = FixedOffset::east_opt(offset_secs)?;
    let now_local = off.timestamp_millis_opt(now_ms).single()?.naive_local();
    let lower = raw.to_lowercase().replace(',', " ");
    let mut toks: Vec<String> = lower.split_whitespace().map(String::from).collect();
    // Glue "5 pm" into "5pm".
    let mut i = 0;
    while i + 1 < toks.len() {
        if (toks[i + 1] == "am" || toks[i + 1] == "pm") && toks[i].chars().all(|c| c.is_ascii_digit() || c == ':') {
            let n = toks.remove(i + 1);
            toks[i].push_str(&n);
        }
        i += 1;
    }
    let next = toks.iter().any(|t| t == "next");
    toks.retain(|t| !matches!(t.as_str(), "by" | "on" | "at" | "next" | "this" | "the" | "due" | "before"));
    if toks.is_empty() {
        return None;
    }
    let to_ms = |ndt: NaiveDateTime| off.from_local_datetime(&ndt).single().map(|d| d.timestamp_millis());

    // Relative: "in 3 hours", "in 2d"
    if toks[0] == "in" && toks.len() >= 2 {
        let (num, unit) = if toks.len() == 3 {
            (toks[1].clone(), toks[2].clone())
        } else if toks.len() == 2 {
            let t = &toks[1];
            let k = t.find(|c: char| !c.is_ascii_digit())?;
            (t[..k].to_string(), t[k..].to_string())
        } else {
            return None;
        };
        let n: i64 = num.parse().ok().filter(|n| (0..=3650).contains(n))?;
        let unit_ms = match unit.trim_end_matches('s') {
            "m" | "min" | "minute" => 60_000,
            "h" | "hr" | "hour" => HOUR,
            "d" | "day" => DAY,
            "w" | "week" => 7 * DAY,
            _ => return None,
        };
        return Some(now_ms + n * unit_ms);
    }

    let today = now_local.date();
    let mut date: Option<NaiveDate> = None;
    let mut time: Option<(u32, u32)> = None;
    let mut iso_only = false;
    let mut wday: Option<Weekday> = None;
    let mut mon: Option<u32> = None;
    let mut day_num: Option<u32> = None;
    for t in &toks {
        let t = t.as_str();
        if t == "today" || t == "tonight" {
            date = Some(today);
            if t == "tonight" {
                time.get_or_insert((20, 0));
            }
        } else if t == "tomorrow" || t == "tmrw" {
            date = Some(today + chrono::Duration::days(1));
        } else if t == "eod" {
            date = Some(today);
            time = Some((17, 0));
        } else if t == "noon" {
            time = Some((12, 0));
        } else if t == "midnight" {
            time = Some((23, 59));
        } else if let Some(w) = weekday(t) {
            wday = Some(w);
        } else if let Some(m) = month(t) {
            mon = Some(m);
        } else if let Some((d, rest)) = t.split_once('t').filter(|(d, _)| d.len() == 10 && d.contains('-')) {
            // 2026-11-20t14:30 (the T was lowercased)
            date = Some(NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?);
            time = Some(time_token(rest)?);
        } else if t.len() == 10 && t.matches('-').count() == 2 {
            date = Some(NaiveDate::parse_from_str(t, "%Y-%m-%d").ok()?);
            iso_only = true;
        } else if let Some(tm) = time_token(t) {
            time = Some(tm);
        } else {
            // A day of the month: "20", "20th".
            let digits = t.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            let suffix = &t[digits.len()..];
            let n: u32 = digits.parse().ok().filter(|n| (1..=31).contains(n))?;
            if !matches!(suffix, "" | "st" | "nd" | "rd" | "th") || day_num.is_some() {
                return None;
            }
            day_num = Some(n);
        }
    }
    if let Some(m) = mon {
        let d = day_num.take()?;
        let mut dt = NaiveDate::from_ymd_opt(today.year(), m, d)?;
        if dt < today {
            dt = NaiveDate::from_ymd_opt(today.year() + 1, m, d)?;
        }
        date = Some(dt);
    }
    if day_num.is_some() {
        return None;
    }
    if let Some(w) = wday {
        if date.is_some() {
            return None;
        }
        let (h, m) = time.unwrap_or((17, 0));
        let mut d = today;
        for _ in 0..8 {
            if d.weekday() == w && !(next && d == today) {
                let at = d.and_hms_opt(h, m, 0)?;
                if at > now_local {
                    return to_ms(at);
                }
            }
            d += chrono::Duration::days(1);
        }
        return None;
    }
    match (date, time) {
        (Some(d), Some((h, m))) => to_ms(d.and_hms_opt(h, m, 0)?),
        (Some(d), None) => {
            let (h, m) = if iso_only { (23, 59) } else { (17, 0) };
            to_ms(d.and_hms_opt(h, m, 0)?)
        }
        (None, Some((h, m))) => {
            let at = today.and_hms_opt(h, m, 0)?;
            to_ms(if at > now_local { at } else { at + chrono::Duration::days(1) })
        }
        (None, None) => None,
    }
}

// ---------------------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------------------

fn item_json(app: &App, it: &Item) -> Value {
    let bot = app.db.bot(&it.bot_id);
    let q = it.message_id.and_then(|m| app.db.message(m)).and_then(|m| m.question);
    let options = q.as_ref().and_then(|q| q["options"].as_array().cloned()).unwrap_or_default();
    let answerable = it.status == "open" && q.as_ref().is_some_and(|q| !q["picked"].is_number()) && !options.is_empty() && it.kind != "login";
    json!({
        "id": it.id, "botId": it.bot_id, "bot": bot.as_ref().map(|b| b.name.clone()).unwrap_or_default(),
        "kind": it.kind, "title": it.title, "detail": it.detail, "deadlineAt": it.deadline_at,
        "blocking": it.blocking, "moneyOrJob": it.money_or_job, "status": it.status, "messageId": it.message_id,
        "askedCount": it.asked_count, "createdAt": it.created_at, "closedAt": it.closed_at, "expiresAt": it.expires_at,
        "outcome": it.outcome, "who": it.who, "options": options, "answerable": answerable,
        "approvalKind": q.as_ref().and_then(|q| q["kind"].as_str()),
        "artifactId": q.as_ref().and_then(|q| q["artifact"]["id"].as_i64()),
    })
}

fn grouped(app: &App) -> Value {
    sweep(app);
    let alive = |it: &Item| app.db.bot(&it.bot_id).is_some();
    let mut open: Vec<Item> = load(app, "status = 'open' AND kind != 'others'").into_iter().filter(alive).collect();
    order(&mut open, now());
    let mut others: Vec<Item> = load(app, "status = 'open' AND kind = 'others'").into_iter().filter(alive).collect();
    others.sort_by_key(|i| (i.deadline_at.unwrap_or(i64::MAX), i.created_at));
    let mut parked: Vec<Item> = load(app, "status = 'parked'").into_iter().filter(alive).collect();
    parked.reverse();
    let j = |v: &[Item]| v.iter().map(|i| item_json(app, i)).collect::<Vec<_>>();
    json!({
        "open": j(&open), "others": j(&others), "parked": j(&parked),
        "counts": { "open": open.len(), "others": others.len(), "parked": parked.len() },
    })
}

async fn list(State(app): State<AppState>) -> Json<Value> {
    Json(grouped(&app))
}

/// `POST /api/waiting`: a Bot adds something. Body: `{ from, kind?: "decision"|"deadline"|"others", title, detail?,
/// deadline?: "tomorrow 5pm", deadlineAt?: ms, blocking?, money?, who? }`.
async fn create(State(app): State<AppState>, Json(v): Json<Value>) -> Result<Json<Value>, crate::ApiError> {
    let bot = super::from_bot(&app, &v)?;
    let title = v["title"].as_str().or_else(|| v["what"].as_str()).map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| crate::bad("A title is required"))?;
    if title.chars().count() > 300 {
        return Err(crate::bad("The title is too long (300 characters at most)"));
    }
    let detail = v["detail"].as_str().unwrap_or("");
    if detail.chars().count() > 2000 {
        return Err(crate::bad("The detail is too long (2000 characters at most)"));
    }
    let deadline = match (v["deadline"].as_str().map(str::trim).filter(|s| !s.is_empty()), v["deadlineAt"].as_i64()) {
        (Some(text), _) => Some(parse_deadline(text, now(), user_offset(&app)).ok_or_else(|| crate::bad(format!("I couldn't read the deadline '{}'. {DEADLINE_HELP}", clip(text, 40))))?),
        (None, Some(ms)) => Some(ms),
        _ => None,
    };
    let kind = v["kind"].as_str().unwrap_or("decision");
    let id = if kind == "others" {
        let who = v["who"].as_str().map(str::trim).filter(|w| !w.is_empty()).ok_or_else(|| crate::bad("Say who you are waiting on"))?;
        add_waiting_on_others(&app, &bot.id, who, title, deadline, None)
    } else {
        let kind = if matches!(kind, "decision" | "deadline" | "question") { kind } else { "decision" };
        insert(&app, &bot.id, kind, title, detail, deadline, v["blocking"] == json!(true), v["money"] == json!(true), None, None, None)
    };
    Ok(Json(json!({ "id": id, "deadlineAt": deadline })))
}

/// `POST /api/waiting/{id}` with `{ action: "park" | "done" | "reopen" | "ask_again", from? }`.
/// The user can do all of them; a Bot can only close or park its own item.
pub(super) async fn act(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>, Json(v): Json<Value>) -> Result<Json<Value>, crate::ApiError> {
    let it = get_item(&app, id).ok_or_else(|| crate::not_found("Item"))?;
    let action = v["action"].as_str().unwrap_or("");
    if caller == Caller::Bot {
        let bot = super::from_bot(&app, &v)?;
        if !matches!(action, "done" | "park") || bot.id != it.bot_id {
            return Err(crate::ApiError(axum::http::StatusCode::FORBIDDEN, "A Bot can only close or park its own items".into()));
        }
    } else {
        user_only(caller)?;
    }
    let t = now();
    match action {
        "park" => app.db.with(|c| c.execute("UPDATE waiting SET status = 'parked', outcome = 'parked' WHERE id = ? AND status = 'open'", [id]).ok()),
        "done" => app.db.with(|c| c.execute("UPDATE waiting SET status = 'done', closed_at = ?, outcome = coalesce(outcome, 'done') WHERE id = ? AND status != 'done'", params![t, id]).ok()),
        "reopen" => app.db.with(|c| c.execute("UPDATE waiting SET status = 'open', closed_at = NULL, outcome = NULL WHERE id = ? AND status != 'open'", [id]).ok()),
        "ask_again" => {
            let text = format!("{} would like you to try that again: {}", app.cfg.user_name, it.title);
            app.user_message(&it.bot_id, &text, None, true).map_err(|(c, e)| crate::ApiError(axum::http::StatusCode::from_u16(c).unwrap_or(axum::http::StatusCode::BAD_REQUEST), e))?;
            app.db.with(|c| c.execute("UPDATE waiting SET status = 'done', closed_at = ?, outcome = 'asked again', asked_count = asked_count + 1 WHERE id = ?", params![t, id]).ok())
        }
        _ => return Err(crate::bad("Unknown action")),
    };
    app.send(json!({ "type": "waiting" }));
    if let Some(m) = it.message_id {
        super::waiting_changed(&app, m);
    }
    Ok(Json(json!({ "ok": true })))
}

/// `GET /api/briefing-data`: everything the morning briefing needs, from real data.
async fn briefing(State(app): State<AppState>) -> Json<Value> {
    Json(briefing_data(&app))
}

type RunRow = (String, String, String, i64, String, String);

pub fn briefing_data(app: &App) -> Value {
    let g = grouped(app);
    let since = now() - DAY;
    let name = |id: &str| app.db.bot(id).map(|b| b.name).unwrap_or_else(|| "?".into());
    // Routine runs: WP4's table may not exist yet.
    let rows: Option<Vec<RunRow>> = app.db.with(|c| {
        let has: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'routine_runs'", [], |r| r.get(0)).unwrap_or(0);
        if has == 0 {
            return None;
        }
        let sql = "SELECT r.bot_id, coalesce((SELECT name FROM routines WHERE id = r.routine_id), r.routine_id), r.outcome, r.started_at, coalesce(r.note, ''), r.routine_id
                   FROM routine_runs r WHERE r.started_at >= ? ORDER BY r.started_at DESC LIMIT 100";
        let mut s = c.prepare(sql).ok()?;
        let rows = s.query_map([since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).ok()?.flatten().collect();
        Some(rows)
    });
    // The Today feed's own routines are not part of the summary: their cards on Today say how they went.
    let rows: Option<Vec<RunRow>> = rows.map(|rows| rows.into_iter().filter(|r| !app.db.routine(&r.5).is_some_and(|x| super::hides_routine(app, &x))).collect());
    let routines = match rows {
        Some(rows) => {
            let one = |r: &RunRow| json!({ "botId": r.0, "bot": name(&r.0), "routine": r.1, "outcome": r.2, "at": r.3, "note": clip(&r.4, 200) });
            // A stopped run is not a failure: the saved outcome decides.
            let failed: Vec<Value> = rows.iter().filter(|r| r.2 == "failed").map(one).collect();
            let ran: Vec<Value> = rows.iter().filter(|r| r.2 != "failed").map(one).collect();
            json!({ "available": true, "ran": ran, "failed": failed })
        }
        None => json!({ "available": false, "ran": [], "failed": [] }),
    };
    // What each Bot did in the last 24 hours, by kind.
    let counts: Vec<(String, String, i64)> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT bot_id, kind, COUNT(*) FROM activity WHERE at >= ? AND bot_id IS NOT NULL GROUP BY bot_id, kind") else { return vec![] };
        s.query_map([since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    let mut per: Vec<Value> = Vec::new();
    for b in app.db.bots() {
        let mine: Vec<&(String, String, i64)> = counts.iter().filter(|c| c.0 == b.id).collect();
        if mine.is_empty() {
            continue;
        }
        let kinds: serde_json::Map<String, Value> = mine.iter().map(|c| (c.1.clone(), json!(c.2))).collect();
        per.push(json!({ "botId": b.id, "bot": b.name, "total": mine.iter().map(|c| c.2).sum::<i64>(), "kinds": kinds }));
    }
    json!({
        "generatedAt": now(), "open": g["open"], "others": g["others"], "parkedCount": g["counts"]["parked"],
        "routines": routines, "activity": per,
    })
}

// ---------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const OFF: i32 = -6 * 3600;

    fn local(s: &str) -> i64 {
        let off = FixedOffset::east_opt(OFF).unwrap();
        let n = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        off.from_local_datetime(&n).single().unwrap().timestamp_millis()
    }

    /// Monday 2026-11-16, 10:00 local.
    fn now() -> i64 {
        local("2026-11-16 10:00")
    }

    #[test]
    fn parses_words() {
        let n = now();
        assert_eq!(parse_deadline("tomorrow 5pm", n, OFF), Some(local("2026-11-17 17:00")));
        assert_eq!(parse_deadline("Tomorrow 5:30 PM", n, OFF), Some(local("2026-11-17 17:30")));
        assert_eq!(parse_deadline("today", n, OFF), Some(local("2026-11-16 17:00")));
        assert_eq!(parse_deadline("Fri 9am", n, OFF), Some(local("2026-11-20 09:00")));
        assert_eq!(parse_deadline("next monday", n, OFF), Some(local("2026-11-23 17:00")));
        assert_eq!(parse_deadline("monday 11am", n, OFF), Some(local("2026-11-16 11:00")));
        assert_eq!(parse_deadline("monday 9am", n, OFF), Some(local("2026-11-23 09:00")));
        assert_eq!(parse_deadline("5pm", n, OFF), Some(local("2026-11-16 17:00")));
        assert_eq!(parse_deadline("9am", n, OFF), Some(local("2026-11-17 09:00")));
        assert_eq!(parse_deadline("in 3 hours", n, OFF), Some(n + 3 * HOUR));
        assert_eq!(parse_deadline("in 2d", n, OFF), Some(n + 2 * DAY));
        assert_eq!(parse_deadline("nov 20 2pm", n, OFF), Some(local("2026-11-20 14:00")));
        assert_eq!(parse_deadline("Jan 5", n, OFF), Some(local("2027-01-05 17:00")));
        assert_eq!(parse_deadline("eod", n, OFF), Some(local("2026-11-16 17:00")));
    }

    #[test]
    fn parses_iso() {
        let n = now();
        assert_eq!(parse_deadline("2026-11-20", n, OFF), Some(local("2026-11-20 23:59")));
        assert_eq!(parse_deadline("2026-11-20 14:30", n, OFF), Some(local("2026-11-20 14:30")));
        assert_eq!(parse_deadline("2026-11-20T14:30", n, OFF), Some(local("2026-11-20 14:30")));
        assert_eq!(parse_deadline("2026-11-20T14:30:00Z", n, OFF), Some(local("2026-11-20 08:30")));
    }

    #[test]
    fn rejects_nonsense() {
        for bad in ["", "soonish", "tomorrow banana", "25:00", "13pm", "2026-13-40", "in 5 parsecs", "fri tomorrow", "20 21"] {
            assert_eq!(parse_deadline(bad, now(), OFF), None, "{bad}");
        }
    }

    #[test]
    fn zones() {
        assert_eq!(tz_offset_secs("America/Mexico_City"), -6 * 3600);
        assert_eq!(tz_offset_secs("UTC+5"), 5 * 3600);
        assert_eq!(tz_offset_secs("GMT-03:30"), -(3 * 3600 + 1800));
        assert_eq!(tz_offset_secs("Nowhere/Land"), -6 * 3600);
    }

    fn item(id: i64, created: i64, deadline: Option<i64>, blocking: bool, money: bool) -> Item {
        Item {
            id, bot_id: "b".into(), kind: "question".into(), title: format!("i{id}"), detail: String::new(), deadline_at: deadline,
            blocking, money_or_job: money, status: "open".into(), message_id: None, asked_count: 0, created_at: created,
            closed_at: None, expires_at: None, outcome: None, who: None,
        }
    }

    #[test]
    fn ordering_rules() {
        let n = 1_000 * DAY;
        let mut v = vec![
            item(1, n - 5 * DAY, None, false, false),                // plain, oldest
            item(2, n - DAY, None, false, true),                     // money
            item(3, n - 2 * DAY, None, true, false),                 // blocking
            item(4, n - DAY, Some(n + 40 * HOUR), false, false),     // deadline in 40h
            item(5, n - DAY, Some(n + 5 * HOUR), false, false),      // deadline in 5h
            item(6, n - 3 * DAY, Some(n + 3 * DAY), false, false),   // deadline too far away: plain
            item(7, n - 4 * DAY, Some(n - 2 * HOUR), false, false),  // overdue: first
            item(8, n - 6 * DAY, None, true, false),                 // older blocking
        ];
        order(&mut v, n);
        let ids: Vec<i64> = v.iter().map(|i| i.id).collect();
        assert_eq!(ids, vec![7, 5, 4, 8, 3, 2, 1, 6]);
    }

    fn test_app(tag: &str) -> (std::path::PathBuf, Arc<App>) {
        use std::time::Duration;
        let dir = std::env::temp_dir().join(format!("waiting-{tag}-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = crate::db::Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let a = App::new(
            db,
            crate::runner::Config {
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
        (dir, a)
    }

    #[test]
    fn item_json_includes_approval_kind_and_null_when_absent() {
        let (dir, a) = test_app("kind");
        let b = a.db.create_bot("Bot", "#fff", "visor", "claude", None, false);
        let q = json!({ "approval": true, "kind": "pay", "target": "$50", "options": ["Approve", "Deny"] });
        let m = a.db.add_message(&b.id, "bot", "Needs OK", Some(&q), false, None);
        let mut it = item(1, now(), None, false, true);
        it.bot_id = b.id.clone();
        it.kind = "approval".into();
        it.message_id = Some(m.id);
        let j1 = item_json(&a, &it);
        assert_eq!(j1["approvalKind"], "pay");

        it.message_id = None;
        let j2 = item_json(&a, &it);
        assert!(j2.as_object().unwrap().contains_key("approvalKind"));
        assert!(j2["approvalKind"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn money_detection_catches_credits_and_price_fallbacks() {
        assert!(looks_like_money("Generate clip. This uses your ElevenLabs credits."));
        assert!(looks_like_money("Price: not known"));
        assert!(looks_like_money("Your card will be charged $5"));

        let (dir, a) = test_app("credits");
        let b = a.db.create_bot("Bot", "#fff", "visor", "claude", None, false);
        let q = json!({
            "approval": true,
            "kind": "connector_write",
            "title": "Run external tool",
            "credits": "elevenlabs",
            "options": ["Approve", "Deny"]
        });
        let m = a.db.add_message(&b.id, "bot", "Needs OK", Some(&q), false, None);
        F.on_card_posted(&a, &m);
        let items = load(&a, "message_id IS NOT NULL");
        assert_eq!(items.len(), 1);
        assert!(items[0].money_or_job, "q.credits must mark waiting row money_or_job = true");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod standdown_tests {
    use super::*;
    #[test]
    fn stand_down_phrases() {
        assert!(is_stand_down("Stand down, we'll do this later"));
        assert!(is_stand_down("déjalo"));
        assert!(!is_stand_down("please do this later today when the report from finance arrives and then email everyone"));
        assert!(!is_stand_down("go ahead"));
    }
}
