//! Today feed: a short, finite brief and a few cards about topics the owner chose to follow.
//! Plan: plans/2026-11-19-today-feed.md (research first), approved in ROADMAP 3.2.
//!
//! How it runs: a topic (and the brief) is an ordinary routine, so the scheduler, quiet hours, Run now, the usage
//! limits and the activity log all work as they do for any routine. The routine asks the Bot for one card in a fixed shape.
//! When the run ends, this module reads the Bot's reply, saves it as a card, and the Today page shows it. Replies of
//! feed routines are held (no unread, no Slack): the card is the message. A card lasts about a day, then goes.
//!
//! Free and Pro: the limits (Free: a brief only when tapped and 2 topics; Pro: a schedule, many topics, X posts) arrive
//! with the license check (roadmap 3.x). Until then this behaves like Pro, capped at `TOPICS_MAX`.

use super::feed_pics;
use super::{user_only, AppState, Caller, Feature, RunSummary};
use crate::db::{now, Bot, Message};
use crate::runner::App;
use axum::extract::{Path, State};
use axum::routing::{delete, get, post, put};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::sync::{Arc, OnceLock};

pub struct F;

/// Cards whose links still need their pictures (one worker, one card at a time).
static PICS: OnceLock<tokio::sync::mpsc::UnboundedSender<i64>> = OnceLock::new();

type Res<T = Json<Value>> = Result<T, crate::ApiError>;

/// Most topics at once. Every topic is a paid AI run, so the count is a cost guard.
const TOPICS_MAX: i64 = 8;
/// A card is kept this long (a day and a half, so a 7:00 card is still there at the end of the next morning).
const KEEP_MS: i64 = 36 * 3_600_000;
const BRIEF_CRON: &str = "0 7 * * *";
const PROMPT_MAX: usize = 1000;
/// The default feed prompt: plain, short, no hype.
const DEFAULT_PROMPT: &str = "Keep the tone clear and direct. Skip clickbait and opinion. Prefer primary sources.";

impl Feature for F {
    fn name(&self) -> &'static str {
        "feed"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS feed_topics (
              id TEXT PRIMARY KEY,
              title TEXT NOT NULL,
              source TEXT NOT NULL,
              bot_id TEXT NOT NULL,
              per_day INTEGER NOT NULL DEFAULT 1,
              routine_id TEXT NOT NULL,
              created_at INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS feed_items (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              topic_id TEXT,
              kind TEXT NOT NULL,
              bot_id TEXT NOT NULL,
              body TEXT NOT NULL,
              sources TEXT NOT NULL DEFAULT '[]',
              message_id INTEGER,
              created_at INTEGER NOT NULL,
              expires_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS feed_items_created ON feed_items(created_at);
            CREATE TABLE IF NOT EXISTS feed_prefs (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        // A brief is real only when the Make-the-brief run stored it with this mark. Older rows (made before the mark, some of them a Bot's one-line
        // acknowledgement picked up as a brief) keep their data but are never shown as the brief.
        let _ = c.execute("ALTER TABLE feed_items ADD COLUMN made_as_brief INTEGER NOT NULL DEFAULT 0", []);
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/feed", get(list))
            .route("/feed/topics", post(add_topic))
            .route("/feed/topics/{id}", delete(remove_topic).put(set_topic))
            .route("/feed/topics/{id}/run", post(run_topic))
            .route("/feed/prompt", put(set_prompt))
            .route("/feed/brief", put(set_brief))
            .route("/feed/brief/run", post(run_brief))
            .route("/feed/items/{id}", delete(remove_item))
            .route("/feed/pic/{name}", get(get_pic))
    }

    fn on_start(&self, app: &Arc<App>) {
        if std::env::var("BOTD_FEED_PICS").map(|v| v == "0").unwrap_or(false) {
            return; // tests and offline runs: cards are made without pictures
        }
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<i64>();
        if PICS.set(tx).is_err() {
            return;
        }
        let app = app.clone();
        tokio::spawn(async move {
            feed_pics::sweep(&app.cfg.data_dir).await;
            while let Some(id) = rx.recv().await {
                add_pictures(&app, id).await;
            }
        });
    }

    fn hides_routine(&self, app: &App, r: &crate::db::Routine) -> bool {
        is_feed_routine(app, &r.id)
    }

    fn hold_replies(&self, app: &App, msg: &Message) -> bool {
        msg.role == "routine" && owner_of(app, msg.id).is_some()
    }

    fn on_run_finished(&self, app: &App, bot_id: &str, s: &RunSummary) {
        if s.role != "routine" {
            return;
        }
        let Some(owner) = owner_of(app, s.message_id) else { return };
        if s.error.is_some() {
            app.send(json!({ "type": "feed" })); // the page can clear its "Working on it" mark
            return;
        }
        let nothing_made = s.nothing || s.replies == 0;
        // Routines of one Bot are queued together and run one after another, so the reply is the first one written after THIS run began (not after its message).
        let replies: Vec<_> = if nothing_made { vec![] } else { app.db.replies_after(bot_id, s.message_id).into_iter().filter(|m| !m.error && !m.text.trim().is_empty() && m.created_at >= s.started_at).collect() };
        // A brief is the LAST reply in the brief's shape: a Bot that says "I'll check the feed" first and writes the lines after must not have the first line taken for the brief.
        let found = match &owner {
            Owner::Brief => replies.iter().rev().find(|m| !parse_brief(&m.text).0.is_null()),
            Owner::Topic(_) => replies.iter().find(|m| !parse_card(&m.text).0.is_null()),
        };
        let (body, sources) = match (&owner, found) {
            (Owner::Brief, Some(m)) => parse_brief(&m.text),
            (Owner::Topic(_), Some(m)) => parse_card(&m.text),
            // The owner asked for a brief and the Bot had nothing in its shape: the brief is still made, from what there is, so the button always gives something.
            // A reply that is not in the shape: its own words are the brief. Only no reply at all gets the ready-made text.
            (Owner::Brief, None) => match best_loose_brief(replies.iter().map(|m| m.text.as_str())) {
                Some(b) => (b, json!([])),
                None => brief_fallback(app),
            },
            (Owner::Topic(_), None) => (Value::Null, json!([])),
        };
        if body.is_null() {
            app.send(json!({ "type": "feed" }));
            return;
        }
        let (topic_id, kind) = match &owner {
            Owner::Brief => (None, "brief"),
            Owner::Topic(id) => (Some(id.clone()), "topic"),
        };
        let at = now();
        let new_id = app.db.with(|c| {
            // One card per topic, and one brief: the newest replaces the one before it.
            let _ = c.execute("DELETE FROM feed_items WHERE kind = ?1 AND coalesce(topic_id, '') = coalesce(?2, '')", params![kind, topic_id]);
            let ok = c.execute(
                "INSERT INTO feed_items (topic_id, kind, bot_id, body, sources, message_id, created_at, expires_at, made_as_brief) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![topic_id, kind, bot_id, body.to_string(), sources.to_string(), s.message_id, at, at + KEEP_MS, (kind == "brief") as i64],
            );
            ok.ok().map(|_| c.last_insert_rowid())
        });
        app.send(json!({ "type": "feed" }));
        // The card shows at once; its pictures follow when the server has fetched them.
        if let (Some(id), Some(tx)) = (new_id, PICS.get()) {
            if kind == "topic" && body["rows"].as_array().map(|r| !r.is_empty()).unwrap_or(false) {
                let _ = tx.send(id);
            }
        }
    }
}

/// Takes off a leading bullet (- * • – — >) or heading (#) only when a space follows it, so a minus sign or "#1" is never lost. Repeats while that holds.
fn strip_marks(mut t: &str) -> &str {
    loop {
        t = t.trim_start();
        if let Some(r) = t.strip_prefix(['-', '*', '•', '–', '—', '>']) {
            if r.starts_with(' ') {
                t = r;
                continue;
            }
        }
        if t.starts_with('#') {
            let r = t.trim_start_matches('#');
            if r.starts_with(' ') {
                t = r;
                continue;
            }
        }
        return t;
    }
}

/// A brief the Bot wrote in a slightly wrong shape (no label, a dash list, "Line 1:"): the lines are its own words, cleaned, never thrown away.
fn loose_brief(text: &str) -> Value {
    let mut lines = vec![];
    for l in text.lines() {
        let l = l.trim();
        if l.is_empty() || field(l, "sources").is_some() || l.eq_ignore_ascii_case("nothing") {
            continue;
        }
        let mut t = strip_marks(l).trim();
        // "Line 3:" or "Line3:" in front of the sentence (not "Lineup tonight:"), or a list number "1. " / "2) " (not "17.42" or "3.5%").
        if let Some(rest) = t.get(..4).filter(|h| h.eq_ignore_ascii_case("line")).map(|_| t[4..].trim_start()) {
            let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0 && rest[digits..].starts_with(':') {
                t = rest[digits + 1..].trim();
            }
        } else {
            let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
            if digits > 0 && digits <= 2 && t[digits..].starts_with(['.', ')']) && t[digits + 1..].starts_with(' ') {
                t = t[digits + 1..].trim();
            }
        }
        let t = t.trim_matches('*').trim();
        if !t.is_empty() && lines.len() < 3 {
            lines.push(json!({ "label": "", "text": clip(t, 240) }));
        }
    }
    if lines.is_empty() { Value::Null } else { json!({ "lines": lines }) }
}

/// Of several replies, the one with the most usable lines (the later one on a tie): a closing "Want more detail?" never replaces the real lines.
fn best_loose_brief<'a>(texts: impl Iterator<Item = &'a str>) -> Option<Value> {
    let n = |b: &Value| b["lines"].as_array().map_or(0, |l| l.len());
    texts.map(loose_brief).filter(|b| !b.is_null()).reduce(|best, b| if n(&b) >= n(&best) { b } else { best })
}

/// A brief made when the Bot said nothing or wrote no reply: it says only what is true, and points to what would fill the brief.
/// The words are English here; the page shows them through the Spanish dictionary.
fn brief_fallback(app: &App) -> (Value, Value) {
    let n: i64 = app.db.with(|c| c.query_row("SELECT count(*) FROM feed_topics", [], |r| r.get(0)).unwrap_or(0));
    let mut lines = vec![json!({ "label": "", "text": BRIEF_NOTHING })];
    if n == 0 {
        lines.push(json!({ "label": "", "text": BRIEF_FOLLOW }));
    }
    (json!({ "lines": lines }), json!([]))
}

const BRIEF_NOTHING: &str = "Nothing new for today's brief.";
const BRIEF_FOLLOW: &str = "Follow a topic below to fill it with what is new.";

enum Owner {
    Brief,
    Topic(String),
}

/// True for the routine of a followed topic or the brief.
fn is_feed_routine(app: &App, rid: &str) -> bool {
    app.db.with(|c| {
        pref(c, "brief_routine").as_deref() == Some(rid) || c.query_row("SELECT 1 FROM feed_topics WHERE routine_id = ?", [rid], |_| Ok(())).is_ok()
    })
}

/// True when the last run of this routine ended in an error (the card then says so, calmly).
fn last_run_failed(app: &App, rid: &str) -> bool {
    app.db.with(|c| c.query_row("SELECT outcome FROM routine_runs WHERE routine_id = ? ORDER BY id DESC LIMIT 1", [rid], |r| r.get::<_, String>(0)).ok()).as_deref() == Some("failed")
}

/// After the prompt or the list of topics changes, the brief routine (if it exists) is told the new words, so a scheduled morning brief never runs on old ones.
fn refresh_brief(app: &App) {
    let Some(rid) = app.db.with(|c| pref(c, "brief_routine")) else { return };
    if app.db.routine(&rid).is_none() {
        return;
    }
    let (topics, prompt): (Vec<String>, String) = app.db.with(|c| {
        let t = c.prepare("SELECT title FROM feed_topics ORDER BY created_at").and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0)).map(|r| r.flatten().collect())).unwrap_or_default();
        (t, feed_prompt(c))
    });
    app.db.update_routine(&rid, None, None, Some(&brief_instruction(&topics, &prompt)), None);
}

/// Which feed routine (if any) a routine message belongs to.
fn owner_of(app: &App, message_id: i64) -> Option<Owner> {
    app.db.with(|c| {
        let rid: String = c.query_row("SELECT routine_id FROM routine_runs WHERE message_id = ?", [message_id], |r| r.get(0)).ok()?;
        if pref(c, "brief_routine").as_deref() == Some(rid.as_str()) {
            return Some(Owner::Brief);
        }
        c.query_row("SELECT id FROM feed_topics WHERE routine_id = ?", [&rid], |r| r.get::<_, String>(0)).ok().map(Owner::Topic)
    })
}

/// What a hidden feed run is about: the brief (all followed topics) or one topic, as (title, source).
pub struct Target {
    pub brief: bool,
    pub topics: Vec<(String, String)>,
}

/// The feed run a queued message belongs to, if it is one. Used by the search keys module to prepare the run.
pub fn run_target(app: &App, message_id: i64) -> Option<Target> {
    let owner = owner_of(app, message_id)?;
    app.db.with(|c| match owner {
        Owner::Brief => {
            let topics = c
                .prepare("SELECT title, source FROM feed_topics ORDER BY created_at")
                .and_then(|mut s| s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map(|r| r.flatten().collect()))
                .unwrap_or_default();
            Some(Target { brief: true, topics })
        }
        Owner::Topic(id) => c.query_row("SELECT title, source FROM feed_topics WHERE id = ?", [id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).ok().map(|t| Target { brief: false, topics: vec![t] }),
    })
}

fn pref(c: &Connection, key: &str) -> Option<String> {
    c.query_row("SELECT value FROM feed_prefs WHERE key = ?", [key], |r| r.get(0)).optional().ok().flatten()
}

fn set_pref(c: &Connection, key: &str, value: &str) {
    let _ = c.execute("INSERT OR REPLACE INTO feed_prefs (key, value) VALUES (?, ?)", params![key, value]);
}

// ---- reading the Bot's reply -------------------------------------------------------------

fn clip(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
    t.push('…');
    t
}

/// The value after `KEY:` on a line, ignoring case and any markdown stars.
fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let l = line.trim().trim_start_matches(['*', '-', ' ']);
    let (k, v) = l.split_once(':')?;
    if k.trim().trim_matches('*').eq_ignore_ascii_case(key) {
        Some(v.trim().trim_start_matches("**").trim())
    } else {
        None
    }
}

/// Only plain web addresses, at most three. These end up as links, so nothing else gets through.
fn clean_sources(raw: &str) -> Value {
    let list: Vec<String> = raw
        .split(|c: char| c == '|' || c.is_whitespace() || c == ',')
        .map(|s| s.trim().trim_matches(|c| c == '<' || c == '>' || c == '(' || c == ')'))
        .filter(|s| (s.starts_with("https://") || s.starts_with("http://")) && s.len() < 300 && !s.contains('"') && !s.contains('\''))
        .take(3)
        .map(str::to_string)
        .collect();
    json!(list)
}

const ROWS_MAX: usize = 6;

/// A brand colour as the Bot wrote it. Only a strict six-digit hex gets through, so a colour can never carry anything else into a style.
fn clean_color(raw: &str) -> Option<String> {
    let t = raw.trim().trim_matches(|c| c == '`' || c == '*' || c == '"' || c == '\'');
    let h = t.strip_prefix('#')?;
    (h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| format!("#{}", h.to_ascii_lowercase()))
}

/// `2026-11-21` (a real calendar day) or nothing: the page writes "Yesterday" or "Friday" in the owner's own time zone.
fn clean_day(raw: &str) -> String {
    let t = raw.trim();
    if t.len() == 10 && chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d").is_ok() { t.to_string() } else { String::new() }
}

fn one_web_address(raw: &str) -> Option<String> {
    let t = raw.trim().trim_matches(|c| c == '<' || c == '>' || c == '(' || c == ')');
    ((t.starts_with("https://") || t.starts_with("http://")) && t.len() < 300 && !t.contains(char::is_whitespace) && !t.contains('"') && !t.contains('\'')).then(|| t.to_string())
}

/// ITEM lines: `ITEM: kind | title | source | date | extra`, each followed by `LINK: address` (and for a post, `TEXT: the post`).
/// An item with no good web address is dropped: a title the owner cannot check is worse than a missing row.
fn parse_items(text: &str) -> Vec<Value> {
    let mut rows: Vec<Value> = vec![];
    let mut cur: Option<serde_json::Map<String, Value>> = None;
    let push = |cur: &mut Option<serde_json::Map<String, Value>>, rows: &mut Vec<Value>| {
        if let Some(m) = cur.take() {
            let ok = m.get("url").and_then(|u| u.as_str()).is_some() && rows.len() < ROWS_MAX;
            let is_post = m.get("kind").and_then(|k| k.as_str()) == Some("post");
            if ok && (!is_post || m.get("text").and_then(|t| t.as_str()).map(|t| !t.is_empty()).unwrap_or(false)) {
                rows.push(Value::Object(m));
            }
        }
    };
    for line in text.lines() {
        if let Some(v) = field(line, "item") {
            push(&mut cur, &mut rows);
            let parts: Vec<&str> = v.split('|').map(str::trim).collect();
            let kind = match parts.first().map(|k| k.to_ascii_lowercase()).as_deref() {
                Some("video") => "video",
                Some("post") => "post",
                _ => "link",
            };
            let title = clip(parts.get(1).copied().unwrap_or(""), 90);
            if title.is_empty() {
                continue;
            }
            let mut m = serde_json::Map::new();
            m.insert("kind".into(), json!(kind));
            m.insert("title".into(), json!(title));
            m.insert("source".into(), json!(clip(parts.get(2).copied().unwrap_or(""), 40)));
            m.insert("day".into(), json!(clean_day(parts.get(3).copied().unwrap_or(""))));
            m.insert("extra".into(), json!(clip(parts.get(4).copied().unwrap_or(""), 30)));
            cur = Some(m);
        } else if let Some(m) = cur.as_mut() {
            if let Some(v) = field(line, "link") {
                if let Some(u) = one_web_address(v) {
                    m.insert("url".into(), json!(u));
                }
            } else if let Some(v) = field(line, "text") {
                m.insert("text".into(), json!(clip(v, 160)));
            }
        }
    }
    push(&mut cur, &mut rows);
    rows
}

fn host_of(u: &str) -> String {
    u.split("://").nth(1).unwrap_or(u).split(['/', '?', '#']).next().unwrap_or("").trim_start_matches("www.").to_string()
}

/// A topic card: HEADLINE, SUMMARY, COLOR, ITEM/LINK lines, and SOURCES (older shape). A reply in another shape still gives a card (first line, then the rest).
fn parse_card(text: &str) -> (Value, Value) {
    let (mut head, mut sum, mut src, mut color) = (String::new(), String::new(), String::new(), None);
    for line in text.lines() {
        if let Some(v) = field(line, "headline") {
            head = v.to_string();
        } else if let Some(v) = field(line, "summary") {
            sum = v.to_string();
        } else if let Some(v) = field(line, "sources") {
            src = v.to_string();
        } else if let Some(v) = field(line, "color") {
            color = clean_color(v);
        }
    }
    if head.is_empty() {
        let mut it = text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.to_ascii_lowercase().starts_with("sources") && field(l, "item").is_none() && field(l, "link").is_none() && field(l, "color").is_none() && field(l, "text").is_none());
        head = it.next().unwrap_or("").trim_start_matches('#').trim().to_string();
        if sum.is_empty() {
            sum = it.collect::<Vec<_>>().join(" ");
        }
    }
    if head.is_empty() {
        return (Value::Null, json!([]));
    }
    let mut rows = parse_items(text);
    let mut sources = clean_sources(&src);
    let marked = text.lines().any(|l| field(l, "headline").is_some());
    if !marked && rows.is_empty() && sources.as_array().map(|a| a.is_empty()).unwrap_or(true) && text.lines().filter(|l| !l.trim().is_empty()).count() < 2 {
        // One loose line with no links is the Bot talking to itself ("Need real URLs"), not a card.
        return (Value::Null, json!([]));
    }
    if rows.is_empty() {
        // The older shape (or a Bot that skipped ITEM): the sources become plain link rows, so the card still has rows.
        rows = sources.as_array().cloned().unwrap_or_default().iter().filter_map(|u| u.as_str()).map(|u| json!({ "kind": "link", "title": host_of(u), "source": host_of(u), "day": "", "extra": "", "url": u })).collect();
    }
    if sources.as_array().map(|a| a.is_empty()).unwrap_or(true) {
        sources = json!(rows.iter().filter_map(|r| r["url"].as_str()).take(3).collect::<Vec<_>>());
    }
    let mut body = json!({ "headline": clip(&head, 200), "summary": clip(&sum, 600), "rows": rows });
    if let Some(c) = color {
        body["color"] = json!(c);
    }
    (body, sources)
}

/// The brief: up to three `LINE: Label: sentence` lines. A reply without them (a Bot's "I'll check the feed") is NOT a brief.
fn parse_brief(text: &str) -> (Value, Value) {
    let mut lines = vec![];
    let mut src = String::new();
    for l in text.lines() {
        if let Some(v) = field(l, "sources") {
            src = v.to_string();
        } else if let Some(v) = field(l, "line") {
            if let Some((label, t)) = v.split_once(':') {
                if !t.trim().is_empty() && lines.len() < 3 {
                    lines.push(json!({ "label": clip(label.trim_matches('*'), 24), "text": clip(t, 240) }));
                }
            }
        }
    }
    if lines.is_empty() {
        return (Value::Null, json!([]));
    }
    (json!({ "lines": lines }), clean_sources(&src))
}

// ---- what a routine asks the Bot ---------------------------------------------------------

fn where_to_look(source: &str) -> &'static str {
    match source {
        "markets" => "public market data for the stocks, funds or indexes named in the topic",
        "rates" => "public exchange rate data for the currencies named in the topic",
        "x" => "posts on X (pick the five most useful posts, never more)",
        _ => "news sites",
    }
}

fn feed_prompt(c: &Connection) -> String {
    pref(c, "prompt").filter(|p| !p.trim().is_empty()).unwrap_or_else(|| DEFAULT_PROMPT.to_string())
}

fn topic_instruction(source: &str, title: &str, prompt: &str) -> String {
    format!(
        "Today feed. Write ONE card for the owner about this topic: {title}. Where to look: {}. {prompt} \
         Use web search if you have it. If you cannot reach the web, cannot find real links, or nothing new has happened since your last card, reply with exactly NOTHING: never write notes to yourself. \
         Reply in exactly this shape and nothing else:\nHEADLINE: one plain sentence about what happened, no hype, and do not repeat the topic name\nSUMMARY: one short plain sentence that continues the headline\nCOLOR: always give one six-digit hex colour that you pick from the context of this topic: the brand's own colour if it is about a brand, otherwise a colour that fits the subject (deep blue for space, green for plants, warm for food), for example #e41e2b for Coca-Cola or McDonald's, #111111 for X or AI in general, #d97757 for Claude\n\
         Then three to six items, newest first, each exactly two or three lines:\nITEM: kind | title (at most 90 characters) | source name | date as YYYY-MM-DD | extra (optional)\nLINK: the web address of that exact item\n\
         kind is link, video or post. For a video, extra is its length like 12:04. For a post, title is the author's handle, extra is the view count, and add a line TEXT: the post in one sentence. \
         Every item must have a real LINK you opened; leave out any item you cannot link to.",
        where_to_look(source)
    )
}

fn brief_instruction(topics: &[String], prompt: &str) -> String {
    let followed = if topics.is_empty() { "none yet".to_string() } else { topics.join("; ") };
    format!(
        "Today's brief. Write the owner's brief for today in at most three short lines, from what you know about them and the topics they follow: {followed}. {prompt} \
         Open the owner's email or calendar only if the owner's own words above ask for it (for example \"include my calendar\"); otherwise never open them. \
         If you have no web access, use only what you know. If you have little to go on, still write the brief: one short, honest line from what you know about the owner is enough. Never reply with NOTHING. \
         Reply in exactly this shape and nothing else:\nLINE: Label: one plain sentence\nLINE: Label: one plain sentence\nSOURCES: up to three web addresses, separated by \" | \" (optional)\nLabels are short plain words, for example AI news, Calendar, Exchange rate."
    )
}

fn cron_for(per_day: i64) -> &'static str {
    if per_day >= 2 { "5 7,17 * * *" } else { "5 7 * * *" }
}

// ---- routes ------------------------------------------------------------------------------

fn item_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let body: String = r.get("body")?;
    let src: String = r.get("sources")?;
    let b: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    Ok(json!({
        "id": r.get::<_, i64>("id")?,
        "kind": r.get::<_, String>("kind")?,
        "topicId": r.get::<_, Option<String>>("topic_id")?,
        "botId": r.get::<_, String>("bot_id")?,
        "headline": b["headline"],
        "summary": b["summary"],
        "lines": b["lines"],
        "color": b["color"],
        "rows": b["rows"],
        "path": b["path"],
        "dream": b["dream"],
        "sources": serde_json::from_str::<Value>(&src).unwrap_or(json!([])),
        "messageId": r.get::<_, Option<i64>>("message_id")?,
        "at": r.get::<_, i64>("created_at")?,
    }))
}

fn running(app: &App, routine_id: &str) -> bool {
    app.db.with(|c| c.query_row("SELECT 1 FROM routine_runs WHERE routine_id = ? AND outcome = 'running'", [routine_id], |_| Ok(())).is_ok())
}

/// One topic as the page sees it. The routine lookups take the database lock themselves, so they run after the row is read, never inside it.
fn topic_by_id(app: &App, id: &str) -> Option<Value> {
    let (title, source, bot_id, per_day, rid): (String, String, String, i64, String) = app
        .db
        .with(|c| c.query_row("SELECT title, source, bot_id, per_day, routine_id FROM feed_topics WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).ok())?;
    let routine = app.db.routine(&rid);
    Some(json!({
        "id": id,
        "title": title,
        "source": source,
        "botId": bot_id,
        "perDay": per_day,
        "enabled": routine.as_ref().map(|x| x.enabled).unwrap_or(false),
        "lastRunAt": routine.as_ref().and_then(|x| x.last_run_at),
        "running": running(app, &rid),
        "failed": last_run_failed(app, &rid),
    }))
}

async fn list(State(app): State<AppState>) -> Res {
    let t = now();
    app.db.with(|c| {
        let _ = c.execute("DELETE FROM feed_items WHERE expires_at < ?", [t]);
        // A topic whose routine or Bot was deleted somewhere else is gone, with its card.
        let _ = c.execute("DELETE FROM feed_topics WHERE routine_id NOT IN (SELECT id FROM routines) OR bot_id NOT IN (SELECT id FROM bots)", []);
        let _ = c.execute("DELETE FROM feed_items WHERE (topic_id IS NOT NULL AND topic_id NOT IN (SELECT id FROM feed_topics)) OR bot_id NOT IN (SELECT id FROM bots)", []);
    });
    let (items, prompt, brief_rid) = app.db.with(|c| {
        let items: Vec<Value> = c
            .prepare("SELECT * FROM feed_items WHERE kind != 'brief' OR made_as_brief = 1 ORDER BY (kind = 'brief') DESC, created_at DESC LIMIT 20")
            .and_then(|mut s| s.query_map([], item_json).map(|r| r.flatten().collect()))
            .unwrap_or_default();
        (items, feed_prompt(c), pref(c, "brief_routine"))
    });
    let topics: Vec<Value> = {
        let rows: Vec<String> = app.db.with(|c| {
            c.prepare("SELECT id FROM feed_topics ORDER BY created_at").and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0)).map(|r| r.flatten().collect())).unwrap_or_default()
        });
        rows.iter().filter_map(|id| topic_by_id(&app, id)).collect()
    };
    let brief = brief_rid.and_then(|rid| app.db.routine(&rid).map(|r| json!({ "on": r.enabled, "botId": r.bot_id, "lastRunAt": r.last_run_at, "running": running(&app, &rid), "failed": last_run_failed(&app, &rid) })));
    Ok(Json(json!({
        "prompt": prompt,
        "defaultPrompt": DEFAULT_PROMPT,
        "topicsMax": TOPICS_MAX,
        "search": super::search_keys::feed_info(&app),
        "brief": brief.unwrap_or(json!({ "on": false, "botId": null, "lastRunAt": null, "running": false })),
        "topics": topics,
        "items": items,
    })))
}

fn lead_bot(app: &App, wanted: Option<&str>) -> Res<Bot> {
    match wanted {
        Some(id) => app.db.bot(id).ok_or_else(|| crate::not_found("Bot")),
        None => {
            let bots = app.db.bots();
            bots.iter().find(|b| b.primary).or(bots.first()).cloned().ok_or_else(|| crate::bad("There is no Bot yet"))
        }
    }
}

async fn add_topic(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Res<(axum::http::StatusCode, Json<Value>)> {
    user_only(caller)?;
    let title = v["title"].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| crate::bad("Say what to follow"))?;
    if title.chars().count() > 120 {
        return Err(crate::bad("The topic is too long (most 120 characters)"));
    }
    let source = match v["source"].as_str().unwrap_or("news") {
        s @ ("news" | "markets" | "rates" | "x") => s,
        _ => return Err(crate::bad("Pick a source")),
    };
    let n: i64 = app.db.with(|c| c.query_row("SELECT count(*) FROM feed_topics", [], |r| r.get(0)).unwrap_or(0));
    if n >= TOPICS_MAX {
        return Err(crate::bad(format!("You follow {TOPICS_MAX} topics already. Stop one first.")));
    }
    let bot = lead_bot(&app, v["bot_id"].as_str())?;
    // Posts on X are paid per post read, so they refresh once a day.
    let per_day = if source == "x" { 1 } else { v["per_day"].as_i64().unwrap_or(1).clamp(1, 2) };
    let prompt = app.db.with(|c| feed_prompt(c));
    let r = app.db.add_routine(&bot.id, &format!("Feed: {title}"), cron_for(per_day), &topic_instruction(source, title, &prompt));
    let id = crate::short_id();
    app.db.with(|c| c.execute("INSERT INTO feed_topics (id, title, source, bot_id, per_day, routine_id, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)", params![id, title, source, bot.id, per_day, r.id, now()]).ok());
    refresh_brief(&app);
    app.send(json!({ "type": "routines" }));
    app.send(json!({ "type": "feed" }));
    let out = topic_by_id(&app, &id).unwrap_or(Value::Null);
    // The first card should not wait until the next morning.
    crate::cron::fire(&app, &r, true);
    Ok((axum::http::StatusCode::CREATED, Json(out)))
}

fn topic_routine(app: &App, id: &str) -> Res<(String, String, String, String)> {
    app.db
        .with(|c| c.query_row("SELECT routine_id, title, source, bot_id FROM feed_topics WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).ok())
        .ok_or_else(|| crate::not_found("Topic"))
}

async fn remove_topic(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Res {
    user_only(caller)?;
    let (rid, ..) = topic_routine(&app, &id)?;
    app.db.with(|c| {
        let _ = c.execute("DELETE FROM feed_items WHERE topic_id = ?", [&id]);
        let _ = c.execute("DELETE FROM feed_topics WHERE id = ?", [&id]);
        let _ = c.execute("DELETE FROM routine_runs WHERE routine_id = ?", [&rid]);
    });
    app.db.delete_routine(&rid);
    refresh_brief(&app);
    app.send(json!({ "type": "routines" }));
    app.send(json!({ "type": "feed" }));
    Ok(Json(json!({ "ok": true })))
}

async fn set_topic(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let (rid, ..) = topic_routine(&app, &id)?;
    if v["enabled"].as_bool() == Some(true) && !app.db.routine(&rid).is_some_and(|r| r.enabled) {
        super::membership::require(&app, "board_refresh")?; // the schedule is Pro; refreshing by hand and pausing are free
    }
    if let Some(on) = v["enabled"].as_bool() {
        app.db.update_routine(&rid, None, None, None, Some(on));
    }
    app.send(json!({ "type": "routines" }));
    app.send(json!({ "type": "feed" }));
    Ok(Json(json!({ "ok": true })))
}

async fn run_topic(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Res {
    user_only(caller)?;
    let (rid, ..) = topic_routine(&app, &id)?;
    if running(&app, &rid) {
        return Ok(Json(json!({ "ok": true, "running": true })));
    }
    let r = app.db.routine(&rid).ok_or_else(|| crate::not_found("Topic"))?;
    crate::cron::fire(&app, &r, true);
    app.send(json!({ "type": "feed" }));
    Ok(Json(json!({ "ok": true })))
}

async fn set_prompt(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let p = v["prompt"].as_str().unwrap_or("").trim();
    if p.chars().count() > PROMPT_MAX {
        return Err(crate::bad(format!("The prompt is too long (most {PROMPT_MAX} characters)")));
    }
    app.db.with(|c| set_pref(c, "prompt", p));
    // New cards follow the new prompt: refresh the instruction of every topic routine.
    let rows: Vec<(String, String, String)> = app.db.with(|c| {
        c.prepare("SELECT routine_id, title, source FROM feed_topics").and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect())).unwrap_or_default()
    });
    let eff = if p.is_empty() { DEFAULT_PROMPT } else { p };
    for (rid, title, source) in rows {
        app.db.update_routine(&rid, None, None, Some(&topic_instruction(&source, &title, eff)), None);
    }
    refresh_brief(&app);
    app.send(json!({ "type": "feed" }));
    Ok(Json(json!({ "ok": true, "prompt": if p.is_empty() { DEFAULT_PROMPT } else { p } })))
}

/// The brief's routine: created the first time it is needed, switched on (every morning) or off (only when tapped).
fn brief_routine(app: &App, bot_id: Option<&str>) -> Res<crate::db::Routine> {
    let existing = app.db.with(|c| pref(c, "brief_routine")).and_then(|rid| app.db.routine(&rid));
    let (topics, prompt): (Vec<String>, String) = app.db.with(|c| {
        let t = c.prepare("SELECT title FROM feed_topics ORDER BY created_at").and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0)).map(|r| r.flatten().collect())).unwrap_or_default();
        (t, feed_prompt(c))
    });
    let instruction = brief_instruction(&topics, &prompt);
    if let Some(r) = existing {
        app.db.update_routine(&r.id, None, None, Some(&instruction), None);
        if let Some(b) = bot_id {
            if b != r.bot_id {
                lead_bot(app, Some(b))?;
                app.db.with(|c| c.execute("UPDATE routines SET bot_id = ? WHERE id = ?", params![b, r.id]).ok());
            }
        }
        return Ok(app.db.routine(&r.id).unwrap());
    }
    let bot = lead_bot(app, bot_id)?;
    let r = app.db.add_routine(&bot.id, "Feed: Today's brief", BRIEF_CRON, &instruction);
    app.db.update_routine(&r.id, None, None, None, Some(false)); // only when tapped, until the owner asks for mornings
    app.db.with(|c| set_pref(c, "brief_routine", &r.id));
    Ok(app.db.routine(&r.id).unwrap())
}

async fn set_brief(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    if v["on"].as_bool() == Some(true) && !app.db.with(|c| pref(c, "brief_routine")).and_then(|rid| app.db.routine(&rid)).is_some_and(|r| r.enabled) {
        super::membership::require(&app, "board_refresh")?; // mornings by schedule are Pro; "Run now" and off stay free
    }
    let r = brief_routine(&app, v["bot_id"].as_str())?;
    if let Some(on) = v["on"].as_bool() {
        app.db.update_routine(&r.id, None, None, None, Some(on));
    }
    app.send(json!({ "type": "routines" }));
    app.send(json!({ "type": "feed" }));
    Ok(Json(json!({ "ok": true })))
}

async fn run_brief(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Res {
    user_only(caller)?;
    let r = brief_routine(&app, None)?;
    if running(&app, &r.id) {
        return Ok(Json(json!({ "ok": true, "running": true })));
    }
    crate::cron::fire(&app, &r, true);
    app.send(json!({ "type": "feed" }));
    Ok(Json(json!({ "ok": true })))
}

/// A picture the server kept. Only names we made are served, from our own folder, as the kind of picture they are.
async fn get_pic(State(app): State<AppState>, Path(name): Path<String>) -> Result<axum::response::Response, crate::ApiError> {
    use axum::response::IntoResponse;
    if !feed_pics::valid_name(&name) {
        return Err(crate::ApiError(axum::http::StatusCode::NOT_FOUND, "Not found".into()));
    }
    let bytes = tokio::fs::read(feed_pics::dir(&app.cfg.data_dir).join(&name)).await.map_err(|_| crate::ApiError(axum::http::StatusCode::NOT_FOUND, "Not found".into()))?;
    let ctype = if name.ends_with(".png") { "image/png" } else { "image/jpeg" };
    Ok(([(axum::http::header::CONTENT_TYPE, ctype), (axum::http::header::CACHE_CONTROL, "private, max-age=86400"), (axum::http::header::X_CONTENT_TYPE_OPTIONS, "nosniff")], bytes).into_response())
}

/// Fetch the pictures for the links on one card, a few at a time, and add them to the card as each one arrives.
async fn add_pictures(app: &Arc<App>, id: i64) {
    let rows: Vec<Value> = app.db.with(|c| {
        let b: Option<String> = c.query_row("SELECT body FROM feed_items WHERE id = ?", [id], |r| r.get(0)).ok();
        b.and_then(|b| serde_json::from_str::<Value>(&b).ok()).and_then(|v| v["rows"].as_array().cloned())
    }).unwrap_or_default();
    // At most two links at a time, and one time budget per card: after it the card keeps what it has.
    let gate = Arc::new(tokio::sync::Semaphore::new(2));
    let mut set = tokio::task::JoinSet::new();
    for (i, r) in rows.iter().enumerate() {
        if let Some(u) = r["url"].as_str() {
            let (u, dir, gate) = (u.to_string(), app.cfg.data_dir.clone(), gate.clone());
            set.spawn(async move {
                let _turn = gate.acquire().await;
                (i, u.clone(), feed_pics::for_link(&dir, &u).await)
            });
        }
    }
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(45);
    loop {
        let Ok(Some(done)) = tokio::time::timeout_at(deadline, set.join_next()).await else { break };
        let Ok((i, url, (img, fav))) = done else { continue };
        if img.is_none() && fav.is_none() {
            continue;
        }
        let changed = app.db.with(|c| {
            let b: Option<String> = c.query_row("SELECT body FROM feed_items WHERE id = ?", [id], |r| r.get(0)).ok()?;
            let mut v: Value = serde_json::from_str(&b?).ok()?;
            let row = v["rows"].get_mut(i)?;
            if row["url"].as_str() != Some(url.as_str()) {
                return None; // the card was replaced meanwhile
            }
            if let Some(n) = &img {
                row["img"] = json!(n);
            }
            if let Some(n) = &fav {
                row["fav"] = json!(n);
            }
            c.execute("UPDATE feed_items SET body = ? WHERE id = ?", params![v.to_string(), id]).ok().map(|_| ())
        });
        if changed.is_some() {
            app.send(json!({ "type": "feed" }));
        }
    }
}

async fn remove_item(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<i64>) -> Res {
    user_only(caller)?;
    app.db.with(|c| c.execute("DELETE FROM feed_items WHERE id = ?", [id]).ok());
    app.send(json!({ "type": "feed" }));
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_need_a_link_and_a_colour_must_be_a_strict_hex() {
        let t = "HEADLINE: A\nSUMMARY: B\nCOLOR: #E41E2B\nITEM: link | Plant opens | coca-cola.com | 2026-11-21 | \nLINK: https://www.coca-cola.com/x\nITEM: video | No link here | NASA | 2026-11-20 | 12:04\nITEM: post | @leanprover | X | 2026-11-19 | 2M\nTEXT: Checks out.\nLINK: https://x.com/leanprover/status/1\nITEM: link | Bad link | x | nope |\nLINK: javascript:alert(1)";
        let (b, _) = parse_card(t);
        assert_eq!(b["color"], "#e41e2b");
        let rows = b["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["day"], "2026-11-21");
        assert_eq!(rows[1]["kind"], "post");
        assert_eq!(rows[1]["text"], "Checks out.");
        for bad in ["red", "#12345", "#12345g", "#1234567", "url(x)", "#fff; background:url(//evil)", "expression(1)"] {
            assert!(clean_color(bad).is_none(), "{bad}");
        }
        assert_eq!(clean_day("2026-02-30"), "");
        assert_eq!(clean_day("yesterday"), "");
    }

    // Email and calendar are used only when asked: the brief never opens them on its own.
    #[test]
    fn the_brief_opens_email_and_calendar_only_when_the_owner_asks() {
        let s = brief_instruction(&["AI".into()], "Keep it short.");
        assert!(s.contains("only if the owner's own words above ask for it") && s.contains("otherwise never open them"), "{s}");
        assert!(!s.contains("calendar and email if connected"), "{s}");
        // The owner's own words are passed through, so "include my calendar" is how a brief opts in.
        assert!(brief_instruction(&[], "Include my calendar.").contains("Include my calendar."));
    }

    #[test]
    fn the_older_shape_becomes_link_rows() {
        let (b, s) = parse_card("HEADLINE: A\nSUMMARY: B\nSOURCES: https://www.a.com/x | https://b.org");
        let rows = b["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["title"], "a.com");
        assert_eq!(s.as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_card_in_the_asked_shape() {
        let (b, s) = parse_card("HEADLINE: A new open model matches last year's best\nSUMMARY: It is free to run. Testers say it is slower on long files.\nSOURCES: https://example.com/a | https://example.org/b | javascript:alert(1)");
        assert_eq!(b["headline"], "A new open model matches last year's best");
        assert!(b["summary"].as_str().unwrap().starts_with("It is free"));
        assert_eq!(s, json!(["https://example.com/a", "https://example.org/b"]));
    }

    #[test]
    fn a_card_in_another_shape_still_gives_a_card_and_markdown_stars_are_ignored() {
        let (b, _) = parse_card("**Headline:** Dollar to peso is 17.42\n**Summary:** Down 0.3%.");
        assert_eq!(b["headline"], "Dollar to peso is 17.42");
        let (b, _) = parse_card("Prices fell today\nThe main index closed lower.");
        assert_eq!(b["headline"], "Prices fell today");
        assert_eq!(b["summary"], "The main index closed lower.");
        assert!(parse_card("   \n ").0.is_null());
        // A Bot's note to itself is not a card.
        assert!(parse_card("Need real URLs; fetch the page's links.").0.is_null());
    }

    #[test]
    fn sources_keep_only_web_addresses_and_at_most_three() {
        let s = clean_sources("https://a.com/1 | http://b.com/2 | https://c.com/3 | https://d.com/4 | ftp://x | file:///etc/passwd | https://e.com/\"onmouseover");
        assert_eq!(s.as_array().unwrap().len(), 3);
        assert!(clean_sources("not a link").as_array().unwrap().is_empty());
    }

    #[test]
    fn a_brief_has_at_most_three_lines() {
        let (b, _) = parse_brief("LINE: AI news: A new open model.\nLINE: Calendar: The 4 pm call moved.\nLINE: Exchange rate: 17.42.\nLINE: Extra: dropped");
        assert_eq!(b["lines"].as_array().unwrap().len(), 3);
        assert_eq!(b["lines"][1]["label"], "Calendar");
        assert!(parse_brief("").0.is_null());
    }

    #[test]
    fn a_brief_in_a_wrong_shape_keeps_the_bots_words() {
        let b = loose_brief("- Rain at 4 pm\n* The 5 pm call moved\nLine 3: Rate is 17.42\nSOURCES: https://a.b");
        let t: Vec<&str> = b["lines"].as_array().unwrap().iter().map(|l| l["text"].as_str().unwrap()).collect();
        assert_eq!(t, vec!["Rain at 4 pm", "The 5 pm call moved", "Rate is 17.42"]);
        assert_eq!(loose_brief("1. First\n2) Second")["lines"][1]["text"], "Second");
        assert!(loose_brief("NOTHING").is_null());
        assert!(loose_brief("  \n").is_null());
    }

    #[test]
    fn loose_brief_keeps_numbers_and_words_it_must_not_strip() {
        let first = |t: &str| loose_brief(t)["lines"][0]["text"].as_str().unwrap().to_string();
        assert_eq!(first("- 17.42 MXN per USD this morning"), "17.42 MXN per USD this morning");
        assert_eq!(first("3.5% inflation in October"), "3.5% inflation in October");
        assert_eq!(first("1. First"), "First");
        assert_eq!(first("2) Second"), "Second");
        assert_eq!(first("Line 3: Rate is 17.42"), "Rate is 17.42");
        assert_eq!(first("Lineup tonight: Arsenal at home"), "Lineup tonight: Arsenal at home");
    }

    #[test]
    fn the_reply_with_the_most_lines_is_the_brief() {
        let best = best_loose_brief(["- A\n- B\n- C", "Want more detail?"].into_iter()).unwrap();
        assert_eq!(best["lines"].as_array().unwrap().len(), 3);
        assert!(best_loose_brief(["NOTHING"].into_iter()).is_none());
    }

    #[test]
    fn loose_brief_never_loses_a_minus_sign_or_a_hash_number() {
        let first = |t: &str| loose_brief(t)["lines"][0]["text"].as_str().unwrap().to_string();
        assert_eq!(first("-0.8% S&P 500 yesterday"), "-0.8% S&P 500 yesterday");
        assert_eq!(first("- -2.1% peso overnight"), "-2.1% peso overnight");
        assert_eq!(first("#1 seed lost"), "#1 seed lost");
        assert_eq!(first("## Today is quiet"), "Today is quiet");
        assert_eq!(first("* The 5 pm call moved"), "The 5 pm call moved");
        assert_eq!(first("> quoted line"), "quoted line");
        assert_eq!(first("> - text"), "text");
        assert_eq!(first("–3 °C tonight"), "–3 °C tonight");
        assert_eq!(first("Line"), "Line");
        assert_eq!(first("Línea 3: lluvia"), "Línea 3: lluvia");
        assert_eq!(first("🌧 Rain at 4 pm"), "🌧 Rain at 4 pm");
    }

    #[test]
    fn a_bots_one_line_acknowledgement_is_not_a_brief() {
        assert!(parse_brief("I'll check the briefing feed for anything worth flagging.").0.is_null());
        assert!(parse_brief("Calendar: Nothing today\nOne plain line").0.is_null());
        assert!(parse_brief("Sure: I will look now.").0.is_null());
    }

    #[test]
    fn only_marked_briefs_are_listed() {
        let c = Connection::open_in_memory().unwrap();
        F.migrate(&c);
        let ins = |mark: i64, text: &str| c.execute("INSERT INTO feed_items (kind, bot_id, body, created_at, expires_at, made_as_brief) VALUES ('brief', 'b', ?, 1, 2, ?)", params![text, mark]).unwrap();
        ins(0, "{\"lines\":[{\"label\":\"\",\"text\":\"I'll check the briefing feed.\"}]}");
        let n = |c: &Connection| c.query_row("SELECT count(*) FROM feed_items WHERE kind != 'brief' OR made_as_brief = 1", [], |r| r.get::<_, i64>(0)).unwrap();
        assert_eq!(n(&c), 0);
        ins(1, "{\"lines\":[{\"label\":\"AI\",\"text\":\"x\"}]}");
        assert_eq!(n(&c), 1);
    }

    #[test]
    fn topics_refresh_once_or_twice_a_day() {
        assert_eq!(cron_for(1), "5 7 * * *");
        assert_eq!(cron_for(2), "5 7,17 * * *");
        assert!(crate::cron::parse(cron_for(2)).is_ok());
        assert!(crate::cron::parse(BRIEF_CRON).is_ok());
    }
}

#[cfg(all(test, feature = "saas"))]
#[path = "limits/feed.rs"]
mod limits_tests;
