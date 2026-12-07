//! Memory: four parts (profile, journal, shared profile, shared journal), dated, with a page and search.
//! Owned by WP2. See megabots-master-spec.md, Part 2.
//!
//! Storage is plain files so Bots can read them and backups are easy:
//!   `bots/<id>/PROFILE.md`, `bots/<id>/JOURNAL.md`, `SHARED_PROFILE.md`, `SHARED_JOURNAL.md`.
//! Every entry is one line the server can parse, date and edit:
//!   profile: `- 📌 (learned 2026-11-16, Anchor, msg 12) Rob's time zone is Mexico City.`
//!   journal: `- 2026-11-16 16:20 CST · Anchor · Sent the draft for review.`
//! The old `MEMORY.md` / `USER.md` are migrated (copied, with a `.bak`) and kept in sync, because the core
//! and other modules still write them when a Bot is created.

use super::{from_bot, user_only, AppState, Caller, Feature};
use crate::db::{Bot, Message};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path as UrlPath, Query, State};
use axum::{routing, Extension, Json, Router};
use chrono::{DateTime, Duration, TimeZone, Utc};
use rusqlite::Connection;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub struct F;

const BLOCK_CAP: usize = 12 * 1024;
const PROMPT_JOURNAL_LINES: usize = 20;
const JOURNAL_KEEP: usize = 1500;
const SUPERSEDED_DAYS: i64 = 30;
const PIN: &str = "📌";
const DEFAULT_TZ: &str = "America/Mexico_City";

static FTS_OK: AtomicBool = AtomicBool::new(false);
/// One writer at a time for the memory files.
static LOCK: Mutex<()> = Mutex::new(());
/// The message each Bot is working on right now, so `remember` can record where a fact came from.
static CURRENT: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);

fn set_current(bot: &str, msg: Option<i64>) {
    let mut g = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    match msg {
        Some(id) => m.insert(bot.to_string(), id),
        None => m.remove(bot),
    };
}
fn current(bot: &str) -> Option<i64> {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(bot).copied())
}

impl Feature for F {
    fn name(&self) -> &'static str {
        "memory"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS memory_conflicts (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              old_line TEXT NOT NULL,
              new_line TEXT NOT NULL,
              status TEXT NOT NULL DEFAULT 'open',
              created_at INTEGER NOT NULL
            );",
        )
        .unwrap();
        FTS_OK.store(setup_fts(c), Ordering::Relaxed);
    }

    fn on_start(&self, app: &Arc<App>) {
        for b in app.db.bots() {
            sync_bot(app, &b.id);
        }
        sync_shared(app);
        tidy_superseded(app);
    }

    fn on_bot_created(&self, app: &App, bot: &Bot) {
        sync_bot(app, &bot.id);
    }

    fn on_run_started(&self, _app: &App, bot: &Bot, msg: &Message) {
        set_current(&bot.id, Some(msg.id));
    }
    fn on_run_finished(&self, _app: &App, bot_id: &str, _s: &super::RunSummary) {
        set_current(bot_id, None);
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/memory/scope/{scope}", routing::get(get_scope))
            .route("/memory/scope/{scope}/{part}", routing::put(put_part))
            .route("/memory/conflict/{id}", routing::post(resolve_conflict))
            .route("/memory/saved/{bot}", routing::get(saved_lines))
            .route("/memory/undo", routing::post(undo_saved))
            .route("/memory/remember", routing::post(bot_remember))
            .route("/memory/forget", routing::post(bot_forget))
            .route("/memory/journal", routing::post(bot_journal))
            .route("/memory/recall", routing::post(bot_recall))
            .route("/memory/search-chats", routing::post(bot_search_chats))
            .route("/search", routing::get(user_search))
    }

    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        sync_bot(app, &bot.id);
        sync_shared(app);
        let (pp, jp) = bot_paths(app, &bot.id);
        let (sp, sj) = shared_paths(app);
        let profile = profile_block(&read_lines(&pp));
        let journal = journal_block(&read_lines(&jp));
        // SEATS: in a team member's conversation the Bot sees only its own memory, read-only. The owner's shared
        // memory (what every Bot knows about the owner) is left out, and the memory commands are closed (features/seat_gate.rs).
        if super::seats::in_seat_run(app, &bot.id) {
            return Some(format!(
                "## Memory\nYou are talking with a team member, not the owner. Your own memory is below for reference only. You cannot change memory, notes or past chats in this conversation, so do not try. Never repeat private details about the owner.\n\n<profile>\n{profile}\n</profile>\n<journal>\n{journal}\n</journal>"
            ));
        }
        let sprofile = profile_block(&read_lines(&sp));
        let sjournal = journal_block(&read_lines(&sj));
        Some(format!(
            r#"## Memory
You have four parts of memory. They are plain files you can read, and the commands below keep them tidy.
1. Your profile ({pp}): your job, the user's rules and preferences for you, lasting facts about your work.
2. Your journal ({jp}): a dated log of what you did, what was decided and what is still pending.
3. Shared profile ({sp}): lasting facts about the user that every Bot should know (name, time zone, how they like things).
4. Shared journal ({sj}): a dated log of things every Bot should know happened.

When to write:
- Right away, when you learn a rule, a preference or a decision: `botctl remember "<fact>"` (add `--shared` if every Bot should know it).
- At the end of each task, for outcomes and what is still pending: `botctl journal "<one line>"` (add `--shared` if it matters to other Bots).
- Never store passwords, keys or card numbers. Keep each line to one short sentence. Don't write small talk.
- The server stamps the date, your name and the chat message on every line. Don't edit the files by hand.

Other commands:
- `botctl forget "<words>" [--shared]`: removes the matching lines and prints what it removed.
- `botctl recall "<words>"`: searches your memory and the shared memory.
- `botctl search-chats "<words>"`: searches every past chat message (up to 10 hits, with date and the lines around it).

Lines marked 📌 are pinned by the user: never change or forget them. Lines marked "(superseded ...)" are old: ignore them.

<profile>
{profile}
</profile>
<journal>
{journal}
</journal>
<shared_profile>
{sprofile}
</shared_profile>
<shared_journal>
{sjournal}
</shared_journal>"#,
            pp = pp.display(),
            jp = jp.display(),
            sp = sp.display(),
            sj = sj.display(),
        ))
    }
}

// ---------------------------------------------------------------- time

/// The owner's time zone from Settings (Mexico City until it is set).
pub(super) fn owner_tz(app: &App) -> chrono_tz::Tz {
    super::settings::get(app, "timezone")
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or_else(|| DEFAULT_TZ.parse().unwrap())
}

/// "2026-11-16" in the user's time zone. `ts` is in milliseconds, like `db::now()`.
fn date_at(ts: i64, tz: chrono_tz::Tz) -> String {
    local(ts, tz).format("%Y-%m-%d").to_string()
}
/// "2026-11-16 16:20 CST".
fn stamp_at(ts: i64, tz: chrono_tz::Tz) -> String {
    local(ts, tz).format("%Y-%m-%d %H:%M %Z").to_string()
}
fn local(ts: i64, tz: chrono_tz::Tz) -> DateTime<chrono_tz::Tz> {
    Utc.timestamp_millis_opt(ts).single().unwrap_or_default().with_timezone(&tz)
}

// ---------------------------------------------------------------- files

fn bot_paths(app: &App, id: &str) -> (PathBuf, PathBuf) {
    let d = app.bot_dir(id);
    (d.join("PROFILE.md"), d.join("JOURNAL.md"))
}
pub(crate) fn shared_paths(app: &App) -> (PathBuf, PathBuf) {
    (app.cfg.data_dir.join("SHARED_PROFILE.md"), app.cfg.data_dir.join("SHARED_JOURNAL.md"))
}

fn read_lines(p: &Path) -> Vec<String> {
    std::fs::read_to_string(p).unwrap_or_default().lines().map(|l| l.trim_end().to_string()).collect()
}

fn write_lines(p: &Path, lines: &[String]) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let mut text = lines.join("\n");
    if !text.ends_with('\n') {
        text.push('\n');
    }
    let tmp = p.with_extension("md.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, p);
    }
}

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Copies a legacy file into its new home the first time, keeping a `.bak`. Later changes to the
/// legacy file (the core and other modules still write it for new Bots) are merged in: replaced when
/// the new file was never edited, otherwise new lines are appended.
fn sync_legacy(legacy: &Path, target: &Path) {
    let Ok(old) = std::fs::read_to_string(legacy) else { return };
    let mut bak = legacy.as_os_str().to_owned();
    bak.push(".bak");
    let bak = PathBuf::from(bak);
    let _g = lock();
    if !target.exists() {
        let _ = std::fs::write(&bak, &old);
        write_lines(target, &old.lines().map(|l| l.trim_end().to_string()).collect::<Vec<_>>());
        return;
    }
    let Ok(prev) = std::fs::read_to_string(&bak) else {
        // Both exist, no record of a migration: leave the new file alone, record the legacy one.
        let _ = std::fs::write(&bak, &old);
        return;
    };
    if prev == old {
        return;
    }
    let cur = std::fs::read_to_string(target).unwrap_or_default();
    if cur.trim() == prev.trim() {
        write_lines(target, &old.lines().map(|l| l.trim_end().to_string()).collect::<Vec<_>>());
    } else {
        let mut lines = read_lines(target);
        for l in old.lines().map(str::trim_end) {
            if !l.trim().is_empty() && !lines.iter().any(|x| x == l) {
                lines.push(l.to_string());
            }
        }
        write_lines(target, &lines);
    }
    let _ = std::fs::write(&bak, &old);
}

fn sync_bot(app: &App, id: &str) {
    let (pp, _) = bot_paths(app, id);
    sync_legacy(&app.memory_file(id), &pp);
}
fn sync_shared(app: &App) {
    let (sp, _) = shared_paths(app);
    sync_legacy(&app.user_file(), &sp);
}

// ---------------------------------------------------------------- line format

#[derive(Debug, Default, Clone, PartialEq)]
struct Entry {
    raw: String,
    /// "entry" (a `- ` line), "heading" (`#`), "text" (anything else)
    kind: &'static str,
    pinned: bool,
    date: String,
    who: String,
    msg: Option<i64>,
    text: String,
    superseded: Option<String>,
}

fn parse_profile_line(raw: &str) -> Entry {
    let mut e = Entry { raw: raw.to_string(), kind: "text", ..Default::default() };
    let t = raw.trim();
    if t.starts_with('#') {
        e.kind = "heading";
        e.text = t.trim_start_matches('#').trim().to_string();
        return e;
    }
    let Some(mut rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) else {
        e.text = t.to_string();
        return e;
    };
    e.kind = "entry";
    rest = rest.trim();
    if let Some(r) = rest.strip_prefix(PIN) {
        e.pinned = true;
        rest = r.trim_start();
    }
    if let Some(r) = rest.strip_prefix("(learned ")
        && let Some(end) = r.find(')')
    {
        let mut parts = r[..end].split(',').map(str::trim);
        e.date = parts.next().unwrap_or("").to_string();
        e.who = parts.next().unwrap_or("").to_string();
        e.msg = parts.next().and_then(|p| p.strip_prefix("msg ")).and_then(|n| n.trim().parse().ok());
        rest = r[end + 1..].trim_start();
    }
    if let Some(i) = rest.rfind("(superseded ")
        && rest.ends_with(')')
    {
        e.superseded = Some(rest[i + 12..rest.len() - 1].trim().to_string());
        rest = rest[..i].trim_end();
    }
    e.text = rest.to_string();
    e
}

fn build_profile_line(pinned: bool, date: &str, who: &str, msg: Option<i64>, text: &str, superseded: Option<&str>) -> String {
    let mut meta = format!("learned {date}, {who}");
    if let Some(m) = msg {
        meta.push_str(&format!(", msg {m}"));
    }
    let mut s = format!("- {}({meta}) {text}", if pinned { format!("{PIN} ") } else { String::new() });
    if let Some(d) = superseded {
        s.push_str(&format!(" (superseded {d})"));
    }
    s
}

/// Rebuilds a line with new text, keeping its pin, date, author and source.
fn rebuild_entry(e: &Entry, text: &str) -> String {
    if e.kind != "entry" {
        return text.to_string();
    }
    if e.date.is_empty() {
        let mut s = format!("- {}{text}", if e.pinned { format!("{PIN} ") } else { String::new() });
        if let Some(d) = &e.superseded {
            s.push_str(&format!(" (superseded {d})"));
        }
        return s;
    }
    build_profile_line(e.pinned, &e.date, &e.who, e.msg, text, e.superseded.as_deref())
}

fn with_pin(e: &Entry, pinned: bool) -> String {
    if e.kind != "entry" {
        return e.raw.clone();
    }
    if e.date.is_empty() {
        return format!("- {}{}{}", if pinned { format!("{PIN} ") } else { String::new() }, e.text, e.superseded.as_ref().map(|d| format!(" (superseded {d})")).unwrap_or_default());
    }
    build_profile_line(pinned, &e.date, &e.who, e.msg, &e.text, e.superseded.as_deref())
}

#[derive(Debug, Default, Clone, PartialEq)]
struct JEntry {
    raw: String,
    time: String,
    date: String,
    who: String,
    text: String,
}

fn parse_journal_line(raw: &str) -> JEntry {
    let mut e = JEntry { raw: raw.to_string(), ..Default::default() };
    let t = raw.trim();
    let Some(rest) = t.strip_prefix("- ") else {
        e.text = t.to_string();
        return e;
    };
    let mut p = rest.splitn(3, " · ");
    match (p.next(), p.next(), p.next()) {
        (Some(time), Some(who), Some(text)) => {
            e.time = time.to_string();
            e.date = time.chars().take(10).collect();
            e.who = who.to_string();
            e.text = text.to_string();
        }
        _ => e.text = rest.to_string(),
    }
    e
}

fn build_journal_line(time: &str, who: &str, text: &str) -> String {
    format!("- {time} · {who} · {text}")
}

fn clean_who(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, ',' | '(' | ')' | '·' | '\n' | '\r')).collect::<String>().trim().to_string()
}

/// One line of plain text: whitespace collapsed, bullet removed, capped.
fn clean_text(s: &str, max: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let one = one.trim_start_matches(['-', '*']).trim().replace(PIN, "");
    one.trim().chars().take(max).collect()
}

// ---------------------------------------------------------------- conflicts

const STOP: &[&str] = &["a", "an", "the", "of", "to", "in", "on", "at", "and", "for", "my", "his", "her", "their", "its", "that", "this", "now", "currently"];
const COPULA: &[&str] = &["is", "are", "was", "were", "=", "->", ":"];

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .replace(['\'', '’'], "")
        .split(|c: char| !c.is_alphanumeric() && c != '=' && c != ':')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// What a fact is about: the words before "is"/":" when they come early, else the first 4 significant words.
fn subject(text: &str) -> String {
    let raw = text.to_lowercase().replace(['\'', '’'], "");
    let toks: Vec<String> = raw
        .split_whitespace()
        .flat_map(|t| {
            // split a trailing ":" or "=" into its own token
            if t.len() > 1 && (t.ends_with(':') || t.ends_with('=')) {
                vec![t[..t.len() - 1].to_string(), t[t.len() - 1..].to_string()]
            } else {
                vec![t.to_string()]
            }
        })
        .collect();
    let sig = |t: &String| !STOP.contains(&t.as_str());
    let norm = |t: &String| t.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    if let Some(i) = toks.iter().take(6).position(|t| COPULA.contains(&t.as_str()))
        && i >= 1
    {
        let s: Vec<String> = toks[..i].iter().filter(|t| sig(t)).map(norm).filter(|t| !t.is_empty()).collect();
        if !s.is_empty() {
            return s.join(" ");
        }
    }
    toks.iter().filter(|t| sig(t)).map(norm).filter(|t| !t.is_empty()).take(4).collect::<Vec<_>>().join(" ")
}

fn same_text(a: &str, b: &str) -> bool {
    words(a) == words(b)
}

enum Added {
    Duplicate,
    /// The new line was added; `superseded` is (old raw line, old line as marked).
    Done { line: String, superseded: Option<(String, String)> },
}

/// Adds a profile fact to `lines`. With `detect`, an older, unpinned fact with the same subject is marked superseded.
fn add_fact(lines: &mut Vec<String>, text: &str, who: &str, date: &str, msg: Option<i64>, detect: bool) -> Added {
    let entries: Vec<Entry> = lines.iter().map(|l| parse_profile_line(l)).collect();
    if entries.iter().any(|e| e.kind == "entry" && e.superseded.is_none() && same_text(&e.text, text)) {
        return Added::Duplicate;
    }
    let mut superseded = None;
    if detect {
        let subj = subject(text);
        if !subj.is_empty()
            && let Some(i) = entries.iter().position(|e| e.kind == "entry" && !e.pinned && e.superseded.is_none() && subject(&e.text) == subj)
        {
            let old = entries[i].raw.clone();
            let marked = format!("{} (superseded {date})", old.trim_end());
            lines[i] = marked.clone();
            superseded = Some((old, marked));
        }
    }
    let line = build_profile_line(false, date, who, msg, text, None);
    // Keep a trailing blank line out of the way: drop empty lines at the end, then append.
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    lines.push(line.clone());
    Added::Done { line, superseded }
}

// ---------------------------------------------------------------- blocks for the prompt

/// The profile lines the prompt carries: superseded lines are out, and over the cap the oldest ordinary
/// entries drop first (headings, notes and pinned lines stay).
fn profile_kept(lines: &[String]) -> Vec<&String> {
    let mut keep: Vec<(bool, &String)> = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| (parse_profile_line(l), l))
        .filter(|(e, _)| e.superseded.is_none())
        .map(|(e, l)| (e.pinned || e.kind != "entry", l))
        .collect();
    let size = |k: &[(bool, &String)]| k.iter().map(|(_, l)| l.len() + 1).sum::<usize>();
    while size(&keep) > BLOCK_CAP {
        match keep.iter().position(|(sticky, _)| !sticky) {
            Some(i) => {
                keep.remove(i);
            }
            None => break,
        }
    }
    keep.into_iter().map(|(_, l)| l).collect()
}

fn profile_block(lines: &[String]) -> String {
    let mut out = profile_kept(lines).iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n");
    if out.len() > BLOCK_CAP {
        out = out.chars().take(BLOCK_CAP).collect();
    }
    if out.is_empty() { "(empty)".into() } else { out }
}

fn journal_block(lines: &[String]) -> String {
    let entries: Vec<&String> = lines.iter().filter(|l| l.trim_start().starts_with("- ")).collect();
    let mut last: Vec<&String> = entries.iter().rev().take(PROMPT_JOURNAL_LINES).rev().copied().collect();
    while last.iter().map(|l| l.len() + 1).sum::<usize>() > BLOCK_CAP && last.len() > 1 {
        last.remove(0);
    }
    if last.is_empty() { "(empty)".into() } else { last.iter().map(|l| l.as_str()).collect::<Vec<_>>().join("\n") }
}

// ---------------------------------------------------------------- cards (see recall.rs)

fn file_paths(app: &App, scope: &str) -> (PathBuf, PathBuf) {
    if scope == "shared" { shared_paths(app) } else { bot_paths(app, scope) }
}

fn day_millis(date: &str) -> Option<i64> {
    chrono::NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok().and_then(|d| d.and_hms_opt(12, 0, 0)).map(|d| d.and_utc().timestamp_millis())
}

/// Brings one scope's memory cards in step with its two files.
pub(crate) fn mirror_scope(app: &App, scope: &str) {
    let (pp, jp) = file_paths(app, scope);
    let profile: Vec<super::recall::Line> = read_lines(&pp)
        .iter()
        .map(|l| parse_profile_line(l))
        .filter(|e| e.kind == "entry" && e.superseded.is_none() && !e.text.is_empty())
        .map(|e| super::recall::Line { created_at: day_millis(&e.date), text: e.text, pinned: e.pinned, msg: e.msg, who: e.who })
        .collect();
    let journal: Vec<super::recall::Line> = read_lines(&jp)
        .iter()
        .filter(|l| l.trim_start().starts_with("- "))
        .map(|l| parse_journal_line(l))
        .filter(|e| !e.text.is_empty())
        .map(|e| super::recall::Line { created_at: day_millis(&e.date), text: e.text, pinned: false, msg: None, who: e.who })
        .collect();
    app.db.with(|c| {
        // One transaction: a 1,500-line journal is one commit, not thousands.
        let _ = c.execute_batch("BEGIN IMMEDIATE");
        super::recall::mirror_lines(c, scope, "profile", &profile);
        super::recall::mirror_lines(c, scope, "journal", &journal);
        let _ = c.execute_batch("COMMIT");
    });
    super::embed::wake(app);
}

pub(crate) fn mirror_all(app: &App) {
    for b in app.db.bots() {
        mirror_scope(app, &b.id);
    }
    mirror_scope(app, "shared");
}

/// Hashes of the lines this Bot's prompt already carries (its profile and the shared one, and the last journal
/// lines), so recall never sends them twice.
pub(crate) fn in_prompt(app: &App, bot_id: &str) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    for scope in [bot_id, "shared"] {
        let (pp, jp) = file_paths(app, scope);
        for l in profile_kept(&read_lines(&pp)) {
            let e = parse_profile_line(l);
            if e.kind == "entry" {
                out.insert(super::recall::hash_of(&e.text));
            }
        }
        let entries: Vec<String> = read_lines(&jp).into_iter().filter(|l| l.trim_start().starts_with("- ")).collect();
        for l in entries.iter().rev().take(PROMPT_JOURNAL_LINES) {
            out.insert(super::recall::hash_of(&parse_journal_line(l).text));
        }
    }
    out
}

/// The user forgot a memory that mirrors a file line: take the line out of the file as well.
pub(crate) fn forget_line(app: &App, scope: &str, _origin: &str, text: &str) {
    let _g = lock();
    let (pp, jp) = file_paths(app, scope);
    let want = super::recall::hash_of(text);
    // The same text can sit in both files; the memory goes out of both so it cannot come back.
    for (path, profile) in [(pp, true), (jp, false)] {
        let lines = read_lines(&path);
        let keep: Vec<String> = lines
            .iter()
            .filter(|l| {
                if !l.trim_start().starts_with("- ") {
                    return true;
                }
                let t = if profile { parse_profile_line(l).text } else { parse_journal_line(l).text };
                super::recall::hash_of(&t) != want
            })
            .cloned()
            .collect();
        if keep.len() != lines.len() {
            write_lines(&path, &keep);
        }
    }
}

// ---------------------------------------------------------------- writes

struct Ctx<'a> {
    app: &'a App,
    /// None = shared.
    bot: Option<Bot>,
    /// The Bot that is calling (its id), whichever memory it writes to: the owner's own "remember" is looked up through it.
    caller: Option<String>,
}

impl Ctx<'_> {
    fn paths(&self) -> (PathBuf, PathBuf) {
        match &self.bot {
            Some(b) => bot_paths(self.app, &b.id),
            None => shared_paths(self.app),
        }
    }
    fn scope(&self) -> String {
        self.bot.as_ref().map(|b| b.id.clone()).unwrap_or_else(|| "shared".into())
    }
    fn header(&self, part: &str) -> String {
        match (self.bot.as_ref(), part) {
            (Some(b), "profile") => format!("# {} profile\n", b.name),
            (Some(b), _) => format!("# {} journal\n", b.name),
            (None, "profile") => "# About the user\n".into(),
            (None, _) => "# Shared journal\n".into(),
        }
    }
    fn load(&self, part: &str) -> (PathBuf, Vec<String>) {
        let (p, j) = self.paths();
        let path = if part == "profile" { p } else { j };
        let mut lines = read_lines(&path);
        if lines.is_empty() {
            lines = self.header(part).lines().map(str::to_string).collect();
            lines.push(String::new());
        }
        (path, lines)
    }
    fn changed(&self) {
        mirror_scope(self.app, &self.scope());
        self.app.send(json!({ "type": "memory", "scope": self.scope() }));
    }
}

/// True when the Bot is answering a message the owner typed that starts with "remember" (or "recuerda") and holds this very text:
/// the save is the owner's own, so the refuse-copy guard for Space cards does not apply to it. A line a Bot starts on its own never passes.
fn asked_to_remember(app: &App, bot_id: &str, m: &Message, text: &str) -> bool {
    // Only words the owner typed count: the `owner_typed` mark is never written for a message a Bot posts (POST /api/bots/{id}/messages).
    if m.role != "user" || m.from_bot.is_some() || m.bot_id != bot_id || !super::spinup::owner_typed(app, m.id) {
        return false;
    }
    let said = super::recall::norm(&m.text);
    let starts = ["remember", "please remember", "recuerda", "por favor recuerda", "acuérdate"].iter().any(|p| said.starts_with(p));
    let want = super::recall::norm(text);
    let want = want.trim_end_matches(['.', '!', '?']);
    starts && !want.is_empty() && said.contains(want)
}
fn owner_asked(app: &App, bot_id: &str, msg: Option<i64>, text: &str) -> bool {
    msg.and_then(|id| app.db.message(id)).is_some_and(|m| asked_to_remember(app, bot_id, &m, text))
}
/// Refuse a copy of a Space card, but only for a save a Bot starts on its own (never the owner's own "remember X").
fn refuse_space_copy(ctx: &Ctx, who: &str, text: &str, msg: Option<i64>) -> bool {
    who != ctx.app.cfg.user_name && super::recall::copies_space_card(ctx.app, text) && !ctx.caller.as_ref().is_some_and(|id| owner_asked(ctx.app, id, msg, text))
}

#[cfg(test)]
pub(crate) fn remember_for_test(app: &App, bot: &Bot, shared: bool, who: &str, text: &str, msg: Option<i64>) -> Result<String, ApiError> {
    do_remember(&Ctx { app, bot: if shared { None } else { Some(bot.clone()) }, caller: Some(bot.id.clone()) }, who, text, msg)
}
#[cfg(test)]
pub(crate) fn journal_for_test(app: &App, bot: &Bot, shared: bool, who: &str, text: &str, msg: Option<i64>) -> Result<String, ApiError> {
    do_journal(&Ctx { app, bot: if shared { None } else { Some(bot.clone()) }, caller: Some(bot.id.clone()) }, who, text, msg)
}

/// Adds a fact. Returns a plain sentence for the Bot or user.
fn do_remember(ctx: &Ctx, who: &str, fact: &str, msg: Option<i64>) -> Result<String, ApiError> {
    let text = clean_text(fact, 400);
    if text.is_empty() {
        return Err(bad("Say what to remember."));
    }
    if super::recall::looks_secret(&text) {
        return Err(bad("That looks like a password, key or card number. Memory never keeps those."));
    }
    if who != ctx.app.cfg.user_name && super::recall::is_forgotten(ctx.app, &text) {
        return Ok("The user asked to forget this, so it was not saved.".into());
    }
    if refuse_space_copy(ctx, who, &text, msg) {
        return Ok("That is already kept in a Space, so it was not saved here. Space notes stay in the Space.".into());
    }
    let tz = owner_tz(ctx.app);
    let date = date_at(crate::db::now(), tz);
    let _g = lock();
    let (path, mut lines) = ctx.load("profile");
    let shared = ctx.bot.is_none();
    match add_fact(&mut lines, &text, &clean_who(who), &date, msg, shared) {
        Added::Duplicate => Ok("Already remembered.".into()),
        Added::Done { line, superseded } => {
            write_lines(&path, &lines);
            let mut note = String::new();
            if let Some((old, marked)) = superseded {
                ctx.app.db.with(|c| {
                    c.execute(
                        "INSERT INTO memory_conflicts (old_line, new_line, created_at) VALUES (?, ?, ?)",
                        rusqlite::params![marked, line, crate::db::now()],
                    )
                    .ok()
                });
                note = format!(" It replaces an older fact ({}); the user can confirm on the Memory page.", clean_text(&parse_profile_line(&old).text, 80));
            }
            ctx.changed();
            Ok(format!("Remembered.{note}"))
        }
    }
}

fn do_journal(ctx: &Ctx, who: &str, text: &str, msg: Option<i64>) -> Result<String, ApiError> {
    let text = clean_text(text, 600);
    if text.is_empty() {
        return Err(bad("Say what to journal."));
    }
    if super::recall::looks_secret(&text) {
        return Err(bad("That looks like a password, key or card number. Memory never keeps those."));
    }
    if refuse_space_copy(ctx, who, &text, msg) {
        return Ok("That is already kept in a Space, so it was not saved here. Space notes stay in the Space.".into());
    }
    let stamp = stamp_at(crate::db::now(), owner_tz(ctx.app));
    let _g = lock();
    let (path, mut lines) = ctx.load("journal");
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    lines.push(build_journal_line(&stamp, &clean_who(who), &text));
    // Keep the file from growing forever: drop the oldest entries past the limit.
    let n = lines.iter().filter(|l| l.starts_with("- ")).count();
    if n > JOURNAL_KEEP {
        let mut drop = n - JOURNAL_KEEP;
        lines.retain(|l| {
            if drop > 0 && l.starts_with("- ") {
                drop -= 1;
                false
            } else {
                true
            }
        });
    }
    write_lines(&path, &lines);
    ctx.changed();
    Ok("Journaled.".into())
}

fn matches_all(line: &str, ws: &[String]) -> bool {
    let l = line.to_lowercase();
    ws.iter().all(|w| l.contains(w.as_str()))
}

fn do_forget(ctx: &Ctx, query: &str) -> Result<String, ApiError> {
    let ws: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
    if ws.is_empty() || query.trim().chars().count() < 3 {
        return Err(bad("Give at least a few words to forget."));
    }
    let _g = lock();
    let mut found: Vec<(&str, PathBuf, Vec<String>, Vec<usize>)> = Vec::new();
    let mut pinned = 0;
    for part in ["profile", "journal"] {
        let (path, lines) = ctx.load(part);
        let mut idx = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            if l.trim_start().starts_with("- ") && matches_all(l, &ws) {
                if part == "profile" && parse_profile_line(l).pinned {
                    pinned += 1;
                } else {
                    idx.push(i);
                }
            }
        }
        found.push((part, path, lines, idx));
    }
    let total: usize = found.iter().map(|f| f.3.len()).sum();
    if total == 0 {
        return Ok(if pinned > 0 { format!("Nothing removed: {pinned} matching line(s) are pinned by the user.") } else { "Nothing matched.".into() });
    }
    if total > 5 {
        return Err(bad(format!("That matches {total} lines. Use more specific words.")));
    }
    let mut removed = Vec::new();
    for (_, path, lines, idx) in &found {
        if idx.is_empty() {
            continue;
        }
        removed.extend(idx.iter().map(|i| lines[*i].clone()));
        let keep: Vec<String> = lines.iter().enumerate().filter(|(i, _)| !idx.contains(i)).map(|(_, l)| l.clone()).collect();
        write_lines(path, &keep);
    }
    ctx.changed();
    Ok(format!("Removed {} line(s):\n{}", removed.len(), removed.join("\n")))
}

/// Deletes superseded lines older than 30 days, unless the user still has to confirm them.
fn tidy_superseded(app: &App) {
    let tz = owner_tz(app);
    let cutoff = date_at((Utc::now() - Duration::days(SUPERSEDED_DAYS)).timestamp_millis(), tz);
    let open: Vec<String> = app.db.with(|c| {
        c.prepare("SELECT old_line FROM memory_conflicts WHERE status = 'open'")
            .and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0)).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    });
    let _g = lock();
    let (sp, _) = shared_paths(app);
    let lines = read_lines(&sp);
    let keep: Vec<String> = lines
        .iter()
        .filter(|l| {
            let e = parse_profile_line(l);
            !(e.superseded.as_deref().is_some_and(|d| d < cutoff.as_str()) && !open.contains(l))
        })
        .cloned()
        .collect();
    if keep.len() != lines.len() {
        write_lines(&sp, &keep);
    }
}

// ---------------------------------------------------------------- search

/// Turns FTS5 on for `messages`. Returns false when this SQLite has no FTS5 (search then uses LIKE).
fn setup_fts(c: &Connection) -> bool {
    let existed: bool = c
        .query_row("SELECT 1 FROM sqlite_master WHERE name = 'messages_fts'", [], |_| Ok(true))
        .unwrap_or(false);
    if c.execute_batch("CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(text, content='messages', content_rowid='id');").is_err() {
        return false;
    }
    // Deleted words leave the index pages at once (an earlier version removed by the owner must really be gone).
    let _ = c.execute("INSERT INTO messages_fts(messages_fts, rank) VALUES ('secure-delete', 1)", []);
    let ok = c
        .execute_batch(
            "CREATE TRIGGER IF NOT EXISTS messages_fts_ai AFTER INSERT ON messages BEGIN
               INSERT INTO messages_fts(rowid, text) VALUES (new.id, new.text);
             END;
             CREATE TRIGGER IF NOT EXISTS messages_fts_ad AFTER DELETE ON messages BEGIN
               INSERT INTO messages_fts(messages_fts, rowid, text) VALUES ('delete', old.id, old.text);
             END;
             CREATE TRIGGER IF NOT EXISTS messages_fts_au AFTER UPDATE OF text ON messages BEGIN
               INSERT INTO messages_fts(messages_fts, rowid, text) VALUES ('delete', old.id, old.text);
               INSERT INTO messages_fts(rowid, text) VALUES (new.id, new.text);
             END;",
        )
        .is_ok();
    if ok && !existed {
        let _ = c.execute_batch("INSERT INTO messages_fts(messages_fts) VALUES ('rebuild');");
    }
    ok
}

#[derive(Debug, Clone)]
struct Hit {
    id: i64,
    bot_id: String,
    bot_name: String,
    who: String,
    at: i64,
    snippet: String,
    before: String,
    after: String,
}

fn query_words(q: &str) -> Vec<String> {
    q.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(8).map(|w| w.to_lowercase()).collect()
}

fn snippet_of(text: &str, ws: &[String]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let low: Vec<char> = chars.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let mut at = None;
    for w in ws {
        let wc: Vec<char> = w.chars().collect();
        if let Some(p) = low.windows(wc.len().max(1)).position(|win| win == wc.as_slice()) {
            at = Some(at.map_or(p, |a: usize| a.min(p)));
        }
    }
    let start = at.unwrap_or(0).saturating_sub(60);
    let end = (start + 180).min(chars.len());
    let mut s: String = chars[start..end].iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 {
        s = format!("…{s}");
    }
    if end < chars.len() {
        s.push('…');
    }
    s
}

fn like_escape(w: &str) -> String {
    w.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
}

fn search_chats(app: &App, q: &str, limit: usize) -> Vec<Hit> {
    let ws = query_words(q);
    if ws.is_empty() {
        return vec![];
    }
    let ids: Vec<i64> = app.db.with(|c| {
        let mut ids = Vec::new();
        if FTS_OK.load(Ordering::Relaxed) {
            let m = ws.iter().map(|w| format!("\"{w}\"*")).collect::<Vec<_>>().join(" ");
            if let Ok(mut s) = c.prepare("SELECT rowid FROM messages_fts WHERE messages_fts MATCH ?1 ORDER BY rank LIMIT ?2")
                && let Ok(rows) = s.query_map(rusqlite::params![m, limit as i64], |r| r.get::<_, i64>(0))
            {
                ids = rows.flatten().collect();
            }
            return ids;
        }
        let cond = ws.iter().map(|_| "text LIKE ? ESCAPE '\\'").collect::<Vec<_>>().join(" AND ");
        let sql = format!("SELECT id FROM messages WHERE {cond} ORDER BY id DESC LIMIT {limit}");
        let pats: Vec<String> = ws.iter().map(|w| format!("%{}%", like_escape(w))).collect();
        if let Ok(mut s) = c.prepare(&sql)
            && let Ok(rows) = s.query_map(rusqlite::params_from_iter(pats.iter()), |r| r.get::<_, i64>(0))
        {
            ids = rows.flatten().collect();
        }
        ids
    });
    let names: HashMap<String, String> = app.db.bots().into_iter().map(|b| (b.id, b.name)).collect();
    ids.into_iter()
        .filter_map(|id| app.db.message(id))
        .filter(|m| !m.hidden)
        .map(|m| {
            let around = |dir: &str| -> String {
                let sql = if dir == "<" {
                    "SELECT text FROM messages WHERE bot_id = ?1 AND id < ?2 ORDER BY id DESC LIMIT 1"
                } else {
                    "SELECT text FROM messages WHERE bot_id = ?1 AND id > ?2 ORDER BY id LIMIT 1"
                };
                let t: String = app.db.with(|c| c.query_row(sql, rusqlite::params![m.bot_id, m.id], |r| r.get(0)).unwrap_or_default());
                snippet_of(&t, &[])
            };
            let who = match m.role.as_str() {
                "user" => app.cfg.user_name.clone(),
                "bot" => names.get(&m.bot_id).cloned().unwrap_or_default(),
                "routine" => "Routine".into(),
                "card" => "Card answer".into(),
                _ => m.from_bot.as_ref().and_then(|b| names.get(b).cloned()).unwrap_or_else(|| "Another Bot".into()),
            };
            Hit {
                id: m.id,
                bot_name: names.get(&m.bot_id).cloned().unwrap_or_default(),
                snippet: snippet_of(&m.text, &ws),
                before: around("<"),
                after: around(">"),
                bot_id: m.bot_id,
                who,
                at: m.created_at,
            }
        })
        .collect()
}

fn hit_json(app: &App, h: &Hit) -> Value {
    json!({ "id": h.id, "botId": h.bot_id, "botName": h.bot_name, "who": h.who, "at": h.at,
        "date": date_at(h.at, owner_tz(app)), "snippet": h.snippet, "before": h.before, "after": h.after })
}

/// Memory lines matching all `ws`, as (scope id, scope name, part, line text).
fn search_memory(app: &App, ws: &[String], only: Option<&str>) -> Vec<(String, String, &'static str, String)> {
    let mut out = Vec::new();
    let mut scopes: Vec<(String, String, PathBuf, PathBuf)> = Vec::new();
    let (sp, sj) = shared_paths(app);
    scopes.push(("shared".into(), "Shared".into(), sp, sj));
    for b in app.db.bots() {
        if only.is_none_or(|o| o == b.id) {
            let (p, j) = bot_paths(app, &b.id);
            scopes.push((b.id, b.name, p, j));
        }
    }
    for (id, name, p, j) in scopes {
        for (part, path) in [("profile", p), ("journal", j)] {
            for l in read_lines(&path) {
                if l.trim_start().starts_with("- ") && matches_all(&l, ws) {
                    let text = if part == "profile" { parse_profile_line(&l).text } else { parse_journal_line(&l).text };
                    out.push((id.clone(), name.clone(), part, text));
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------- handlers

fn scope_ctx<'a>(app: &'a App, scope: &str) -> Result<Ctx<'a>, ApiError> {
    if scope == "shared" {
        return Ok(Ctx { app, bot: None, caller: None });
    }
    Ok(Ctx { app, bot: Some(app.db.bot(scope).ok_or_else(|| not_found("Bot"))?), caller: None })
}

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

fn entry_json(app: &App, e: &Entry) -> Value {
    let msg_bot = e.msg.and_then(|m| app.db.message(m)).map(|m| m.bot_id);
    json!({ "raw": e.raw, "kind": e.kind, "pinned": e.pinned, "date": e.date, "who": e.who,
        "msg": e.msg, "msgBot": msg_bot, "text": e.text, "superseded": e.superseded })
}

async fn get_scope(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(scope): UrlPath<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let ctx = scope_ctx(&app, &scope)?;
    if ctx.bot.is_some() {
        sync_bot(&app, &scope);
    } else {
        sync_shared(&app);
    }
    let (pp, jp) = ctx.paths();
    let profile: Vec<Value> = read_lines(&pp).iter().filter(|l| !l.trim().is_empty()).map(|l| entry_json(&app, &parse_profile_line(l))).collect();
    let mut journal: Vec<Value> = read_lines(&jp)
        .iter()
        .filter(|l| l.trim_start().starts_with("- "))
        .map(|l| {
            let j = parse_journal_line(l);
            json!({ "raw": j.raw, "time": j.time, "date": j.date, "who": j.who, "text": j.text })
        })
        .collect();
    journal.reverse();
    journal.truncate(300);
    let conflicts: Vec<Value> = if ctx.bot.is_none() {
        app.db.with(|c| {
            c.prepare("SELECT id, old_line, new_line, created_at FROM memory_conflicts WHERE status = 'open' ORDER BY id")
                .and_then(|mut s| {
                    s.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?)))
                        .map(|r| r.flatten().collect::<Vec<_>>())
                })
                .unwrap_or_default()
                .into_iter()
                .map(|(id, old, new, at)| {
                    json!({ "id": id, "old": parse_profile_line(&old).text, "oldDate": parse_profile_line(&old).date,
                        "new": parse_profile_line(&new).text, "newDate": parse_profile_line(&new).date, "at": at })
                })
                .collect()
        })
    } else {
        vec![]
    };
    Ok(Json(json!({ "scope": scope, "name": ctx.bot.as_ref().map(|b| b.name.clone()).unwrap_or_else(|| "Shared".into()),
        "profile": profile, "journal": journal, "conflicts": conflicts, "fts": FTS_OK.load(Ordering::Relaxed) })))
}

async fn put_part(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    UrlPath((scope, part)): UrlPath<(String, String)>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    if part != "profile" && part != "journal" {
        return Err(not_found("Part"));
    }
    let ctx = scope_ctx(&app, &scope)?;
    let op = s(&body, "op");
    let raw = s(&body, "raw");
    let user = app.cfg.user_name.clone();
    let max = if part == "profile" { 400 } else { 600 };
    let text = clean_text(&s(&body, "text"), max);
    match (op.as_str(), part.as_str()) {
        ("add", "profile") => {
            do_remember(&ctx, &user, &text, None)?;
        }
        ("add", _) => {
            do_journal(&ctx, &user, &text, None)?;
        }
        ("edit" | "delete" | "pin", _) => {
            let mut playbook_edit: Option<(String, String)> = None;
            {
                let _g = lock();
                let (path, mut lines) = ctx.load(&part);
                let i = lines.iter().position(|l| *l == raw).ok_or_else(|| bad("That line changed. Reload and try again."))?;
                match op.as_str() {
                    "delete" => {
                        lines.remove(i);
                    }
                    "pin" if part == "profile" => {
                        let e = parse_profile_line(&lines[i]);
                        lines[i] = with_pin(&e, body["pinned"].as_bool().unwrap_or(!e.pinned));
                    }
                    "edit" => {
                        if text.is_empty() {
                            return Err(bad("The line can't be empty. Use Delete instead."));
                        }
                        if super::recall::looks_secret(&text) {
                            return Err(bad("That looks like a password, key or card number. Memory never keeps those."));
                        }
                        let prev_text = if part == "profile" { parse_profile_line(&lines[i]).text } else { parse_journal_line(&lines[i]).text };
                        lines[i] = if part == "profile" {
                            rebuild_entry(&parse_profile_line(&lines[i]), &text)
                        } else {
                            let j = parse_journal_line(&lines[i]);
                            if j.time.is_empty() { format!("- {text}") } else { build_journal_line(&j.time, &j.who, &text) }
                        };
                        if scope != "shared" && !prev_text.is_empty() && prev_text != text {
                            playbook_edit = Some((prev_text, text.clone()));
                        }
                    }
                    _ => return Err(bad("Unknown action.")),
                }
                write_lines(&path, &lines);
                ctx.changed();
            }
            if let Some((prev_text, next_text)) = playbook_edit {
                super::playbooks::record_owner_edit(&app, &scope, "memory", &prev_text, &next_text, None, None);
            }
        }
        _ => return Err(bad("Unknown action.")),
    }
    Ok(Json(json!({ "ok": true })))
}

async fn resolve_conflict(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    UrlPath(id): UrlPath<i64>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let keep_new = match body["keep"].as_str() {
        Some("new") => true,
        Some("old") => false,
        _ => return Err(bad("Choose keep new or keep old.")),
    };
    let row: Option<(String, String)> = app.db.with(|c| {
        c.query_row("SELECT old_line, new_line FROM memory_conflicts WHERE id = ? AND status = 'open'", [id], |r| Ok((r.get(0)?, r.get(1)?))).ok()
    });
    let (old, new) = row.ok_or_else(|| not_found("Conflict"))?;
    {
        let _g = lock();
        let (sp, _) = shared_paths(&app);
        let mut lines = read_lines(&sp);
        if keep_new {
            lines.retain(|l| *l != old);
        } else {
            lines.retain(|l| *l != new);
            if let Some(i) = lines.iter().position(|l| *l == old) {
                let e = parse_profile_line(&old);
                let plain = rebuild_entry(&Entry { superseded: None, ..e }, &parse_profile_line(&old).text);
                lines[i] = plain;
            }
        }
        write_lines(&sp, &lines);
        mirror_scope(&app, "shared");
    }
    app.db.with(|c| c.execute("UPDATE memory_conflicts SET status = ? WHERE id = ?", rusqlite::params![if keep_new { "keep_new" } else { "keep_old" }, id]).ok());
    app.send(json!({ "type": "memory", "scope": "shared" }));
    Ok(Json(json!({ "ok": true })))
}

/// `GET /api/memory/saved/{bot}`: the profile lines this Bot saved while working on a message (its own and the shared ones),
/// newest 60, each with the message it came from. The chat shows them as "I'll remember: ..." under the answer.
async fn saved_lines(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(bot): UrlPath<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    // A Bot that was just deleted has nothing saved: an empty list, not an error the page would log.
    let Ok(ctx) = scope_ctx(&app, &bot) else { return Ok(Json(json!([]))) };
    let name = ctx.bot.as_ref().map(|b| b.name.clone()).unwrap_or_default();
    let mut out: Vec<Value> = vec![];
    for (scope, c) in [(bot.clone(), &ctx), ("shared".to_string(), &Ctx { app: &app, bot: None, caller: None })] {
        let (pp, _) = c.paths();
        for l in read_lines(&pp) {
            let e = parse_profile_line(&l);
            if e.kind == "entry" && e.superseded.is_none() && e.msg.is_some() && (scope == bot || e.who == name) {
                out.push(json!({ "scope": scope, "raw": e.raw, "text": e.text, "msg": e.msg, "date": e.date }));
            }
        }
    }
    let skip = out.len().saturating_sub(60);
    Ok(Json(Value::Array(out.into_iter().skip(skip).collect())))
}

/// `POST /api/memory/undo { scope, raw }`: takes back a line a Bot saved. If it replaced an older fact, the older one comes back.
async fn undo_saved(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let scope = s(&body, "scope");
    let raw = s(&body, "raw");
    let ctx = scope_ctx(&app, &scope)?;
    {
        let _g = lock();
        let (path, mut lines) = ctx.load("profile");
        let i = lines.iter().position(|l| *l == raw).ok_or_else(|| bad("That line has already changed."))?;
        lines.remove(i);
        let row: Option<(i64, String)> = app.db.with(|c| c.query_row("SELECT id, old_line FROM memory_conflicts WHERE new_line = ? AND status = 'open'", [&raw], |r| Ok((r.get(0)?, r.get(1)?))).ok());
        if let Some((id, old)) = row {
            // The older fact was marked superseded when this one came in: it is plain again.
            if let Some(j) = lines.iter().position(|l| *l == old) {
                let e = parse_profile_line(&old);
                lines[j] = rebuild_entry(&Entry { superseded: None, ..e.clone() }, &e.text);
            }
            app.db.with(|c| c.execute("UPDATE memory_conflicts SET status = 'undone' WHERE id = ?", [id]).ok());
        }
        write_lines(&path, &lines);
    }
    ctx.changed();
    Ok(Json(json!({ "ok": true })))
}

/// The calling Bot and the memory it writes to (its own, or the shared one).
fn bot_ctx_body<'a>(app: &'a App, body: &Value) -> Result<(Bot, Ctx<'a>), ApiError> {
    let me = from_bot(app, body)?;
    let shared = body["shared"].as_bool().unwrap_or(false);
    let ctx = Ctx { app, bot: if shared { None } else { Some(me.clone()) }, caller: Some(me.id.clone()) };
    Ok((me, ctx))
}

async fn bot_remember(State(app): State<AppState>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    let (me, ctx) = bot_ctx_body(&app, &body)?;
    let text = do_remember(&ctx, &me.name, &s(&body, "text"), current(&me.id))?;
    Ok(Json(json!({ "text": text })))
}

async fn bot_forget(State(app): State<AppState>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    let (_, ctx) = bot_ctx_body(&app, &body)?;
    Ok(Json(json!({ "text": do_forget(&ctx, &s(&body, "text"))? })))
}

async fn bot_journal(State(app): State<AppState>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    let (me, ctx) = bot_ctx_body(&app, &body)?;
    Ok(Json(json!({ "text": do_journal(&ctx, &me.name, &s(&body, "text"), current(&me.id))? })))
}

async fn bot_recall(State(app): State<AppState>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    let bot = from_bot(&app, &body)?;
    let ws = query_words(&s(&body, "text"));
    if ws.is_empty() {
        return Err(bad("Give a few words to look for."));
    }
    let hits: Vec<String> = search_memory(&app, &ws, Some(&bot.id))
        .into_iter()
        .filter(|(id, ..)| *id == "shared" || *id == bot.id)
        .take(20)
        .map(|(id, _, part, text)| format!("[{}{}] {}", if id == "shared" { "shared " } else { "" }, part, text))
        .collect();
    let mut hits = hits;
    for h in super::recall::search_for_bot(&app, &bot, &s(&body, "text")).await {
        if !hits.iter().any(|x| x.ends_with(h.split("] ").nth(1).unwrap_or(&h))) {
            hits.push(h);
        }
    }
    let text = if hits.is_empty() { "Nothing in memory matches.".to_string() } else { hits.join("\n") };
    Ok(Json(json!({ "text": text })))
}

async fn bot_search_chats(State(app): State<AppState>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    from_bot(&app, &body)?;
    let q = s(&body, "text");
    if query_words(&q).is_empty() {
        return Err(bad("Give a few words to look for."));
    }
    let hits = search_chats(&app, &q, 10);
    let tz = owner_tz(&app);
    let text = if hits.is_empty() {
        "No past messages match.".to_string()
    } else {
        hits.iter()
            .enumerate()
            .map(|(i, h)| {
                let mut s = format!("{}. [{} chat, {}, {}] {}", i + 1, h.bot_name, date_at(h.at, tz), h.who, h.snippet);
                if !h.before.is_empty() {
                    s.push_str(&format!("\n   before: {}", h.before));
                }
                if !h.after.is_empty() {
                    s.push_str(&format!("\n   after: {}", h.after));
                }
                s
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    Ok(Json(json!({ "text": text })))
}

async fn user_search(State(app): State<AppState>, axum::Extension(caller): axum::Extension<super::Caller>, Query(q): Query<HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    super::user_only(caller)?;
    let q = q.get("q").cloned().unwrap_or_default();
    let q: String = q.chars().take(200).collect();
    let ws = query_words(&q);
    if ws.is_empty() {
        return Ok(Json(json!({ "q": q, "chats": [], "memory": [], "fts": FTS_OK.load(Ordering::Relaxed) })));
    }
    let chats: Vec<Value> = search_chats(&app, &q, 30).iter().map(|h| hit_json(&app, h)).collect();
    let memory: Vec<Value> = search_memory(&app, &ws, None)
        .into_iter()
        .take(30)
        .map(|(id, name, part, text)| json!({ "scope": id, "name": name, "part": part, "text": text }))
        .collect();
    Ok(Json(json!({ "q": q, "words": ws, "chats": chats, "memory": memory, "fts": FTS_OK.load(Ordering::Relaxed) })))
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mb-mem-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn profile_line_round_trip() {
        let l = build_profile_line(true, "2026-11-16", "Anchor", Some(12), "Rob's time zone is Mexico City.", None);
        assert_eq!(l, "- 📌 (learned 2026-11-16, Anchor, msg 12) Rob's time zone is Mexico City.");
        let e = parse_profile_line(&l);
        assert!(e.pinned);
        assert_eq!((e.date.as_str(), e.who.as_str(), e.msg), ("2026-11-16", "Anchor", Some(12)));
        assert_eq!(e.text, "Rob's time zone is Mexico City.");
        let sup = format!("{l} (superseded 2026-12-01)");
        let e = parse_profile_line(&sup);
        assert_eq!(e.superseded.as_deref(), Some("2026-12-01"));
        assert_eq!(e.text, "Rob's time zone is Mexico City.");
        assert_eq!(parse_profile_line("## Job").kind, "heading");
        assert_eq!(parse_profile_line("- Name: Rob").text, "Name: Rob");
        assert_eq!(parse_profile_line("plain").kind, "text");
    }

    #[test]
    fn undo_removes_a_saved_line_and_brings_back_what_it_replaced() {
        let dir = tmp("undo");
        let mut lines = vec![build_profile_line(false, "2026-11-10", "Anchor", Some(3), "Rob's time zone is Cancun.", None)];
        let added = add_fact(&mut lines, "Rob's time zone is Mexico City.", "Anchor", "2026-11-18", Some(12), true);
        let Added::Done { line, superseded: Some((_, marked)) } = added else { panic!("expected a replacement") };
        // The saved-lines view: only the new line, with its message.
        let live: Vec<Entry> = lines.iter().map(|l| parse_profile_line(l)).filter(|e| e.kind == "entry" && e.superseded.is_none() && e.msg.is_some()).collect();
        assert_eq!((live.len(), live[0].msg, live[0].text.as_str()), (1, Some(12), "Rob's time zone is Mexico City."));
        // Undo: the new line goes, the old one is plain again.
        lines.retain(|l| *l != line);
        let j = lines.iter().position(|l| *l == marked).unwrap();
        let e = parse_profile_line(&marked);
        lines[j] = rebuild_entry(&Entry { superseded: None, ..e.clone() }, &e.text);
        assert_eq!(lines, vec![build_profile_line(false, "2026-11-10", "Anchor", Some(3), "Rob's time zone is Cancun.", None)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn journal_line_round_trip() {
        let l = build_journal_line("2026-11-16 16:20 CST", "Anchor", "Sent the draft. Pending: Rob's OK.");
        let j = parse_journal_line(&l);
        assert_eq!((j.date.as_str(), j.who.as_str()), ("2026-11-16", "Anchor"));
        assert_eq!(j.text, "Sent the draft. Pending: Rob's OK.");
    }

    #[test]
    fn stamp_uses_time_zone() {
        let tz: chrono_tz::Tz = "America/Mexico_City".parse().unwrap();
        // 2026-11-16 22:20 UTC is 16:20 in Mexico City (UTC-6, no daylight saving).
        let ts = Utc.with_ymd_and_hms(2026, 11, 16, 22, 20, 0).unwrap().timestamp_millis();
        assert_eq!(stamp_at(ts, tz), "2026-11-16 16:20 CST");
        assert_eq!(date_at(Utc.with_ymd_and_hms(2026, 11, 17, 3, 0, 0).unwrap().timestamp_millis(), tz), "2026-11-16");
    }

    #[test]
    fn subjects() {
        assert_eq!(subject("Rob's time zone is Mexico City."), subject("Rob's time zone is now Madrid"));
        assert_ne!(subject("Rob's time zone is Mexico City"), subject("Rob's favorite color is blue"));
        assert_eq!(subject("Name: Rob"), subject("Name: Roberto"));
        assert_eq!(subject("Prefers short answers always please"), "prefers short answers always");
    }

    #[test]
    fn newer_fact_supersedes_older_but_never_pinned() {
        let mut lines = vec!["# About".to_string(), String::new(), "- (learned 2026-11-01, Rob) Rob's time zone is Mexico City.".to_string()];
        let Added::Done { superseded, .. } = add_fact(&mut lines, "Rob's time zone is Madrid.", "Anchor", "2026-11-16", None, true) else { panic!() };
        assert!(superseded.is_some());
        assert!(lines[2].ends_with("(superseded 2026-11-16)"));
        assert_eq!(lines.len(), 4);
        // pinned facts stay
        let mut lines = vec!["- 📌 (learned 2026-11-01, Rob) Rob's time zone is Mexico City.".to_string()];
        let Added::Done { superseded, .. } = add_fact(&mut lines, "Rob's time zone is Madrid.", "Anchor", "2026-11-16", None, true) else { panic!() };
        assert!(superseded.is_none());
        assert!(!lines[0].contains("superseded"));
        // duplicates are ignored
        assert!(matches!(add_fact(&mut lines, "rob's time zone is mexico city", "Anchor", "2026-11-16", None, true), Added::Duplicate));
    }

    #[test]
    fn migration_keeps_every_line_and_a_backup() {
        let d = tmp("mig");
        let (old, new) = (d.join("MEMORY.md"), d.join("PROFILE.md"));
        std::fs::write(&old, "# Muse\n\n## Job\n\nWrite posts.\n\n## Rules\n\n- Short sentences\n- No emoji\n").unwrap();
        sync_legacy(&old, &new);
        let text = std::fs::read_to_string(&new).unwrap();
        for l in ["# Muse", "## Job", "Write posts.", "- Short sentences", "- No emoji"] {
            assert!(text.contains(l), "{l}");
        }
        assert!(d.join("MEMORY.md.bak").exists());
        // The core rewrites MEMORY.md for a new Bot after the first sync: unedited profile is replaced.
        std::fs::write(&old, "# Muse\n\n## Job\n\nEdit posts.\n").unwrap();
        sync_legacy(&old, &new);
        assert!(std::fs::read_to_string(&new).unwrap().contains("Edit posts."));
        // An edited profile only gains new lines.
        write_lines(&new, &["- (learned 2026-11-16, Muse) Keep it short".to_string()]);
        std::fs::write(&old, "# Muse\n\n## Job\n\nEdit posts. Plus more.\n").unwrap();
        sync_legacy(&old, &new);
        let text = std::fs::read_to_string(&new).unwrap();
        assert!(text.contains("Keep it short") && text.contains("Plus more."));
    }

    #[test]
    fn prompt_blocks_respect_caps() {
        let mut lines = vec!["# Profile".to_string(), "- 📌 (learned 2026-11-01, Rob) Never email clients.".to_string()];
        for i in 0..2000 {
            lines.push(format!("- (learned 2026-11-02, Anchor) Fact number {i} with some padding text to take space"));
        }
        lines.push("- (learned 2026-11-02, Anchor) Old fact (superseded 2026-11-03)".to_string());
        let b = profile_block(&lines);
        assert!(b.len() <= BLOCK_CAP);
        assert!(b.contains("# Profile") && b.contains("Never email clients."));
        assert!(!b.contains("superseded"));
        assert!(b.contains("Fact number 1999"));
        assert!(!b.contains("Fact number 0 "));
        let j: Vec<String> = (0..100).map(|i| format!("- 2026-11-16 10:00 CST · Anchor · line {i}")).collect();
        let b = journal_block(&j);
        assert_eq!(b.lines().count(), 20);
        assert!(b.contains("line 99") && !b.contains("line 79"));
        let big: Vec<String> = (0..20).map(|i| format!("- 2026-11-16 10:00 CST · Anchor · {i} {}", "x".repeat(900))).collect();
        assert!(journal_block(&big).len() <= BLOCK_CAP);
    }

    #[test]
    fn fts_finds_old_messages_and_stays_in_sync() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE messages (id INTEGER PRIMARY KEY AUTOINCREMENT, bot_id TEXT, text TEXT);").unwrap();
        c.execute("INSERT INTO messages (bot_id, text) VALUES ('a', 'We agreed on the Lisbon offsite budget')", []).unwrap();
        assert!(setup_fts(&c)); // backfills the existing row
        c.execute("INSERT INTO messages (bot_id, text) VALUES ('a', 'Unrelated note')", []).unwrap();
        let find = |q: &str| -> Vec<i64> {
            c.prepare("SELECT rowid FROM messages_fts WHERE messages_fts MATCH ?").unwrap().query_map([q], |r| r.get(0)).unwrap().flatten().collect()
        };
        assert_eq!(find("\"lisbon\"* \"budget\"*"), vec![1]);
        c.execute("UPDATE messages SET text = 'Moved to Porto' WHERE id = 1", []).unwrap();
        assert!(find("\"lisbon\"*").is_empty());
        assert_eq!(find("\"porto\"*"), vec![1]);
        c.execute("DELETE FROM messages WHERE id = 1", []).unwrap();
        assert!(find("\"porto\"*").is_empty());
    }

    #[test]
    fn snippet_and_words() {
        assert_eq!(query_words("Lisbon, budget!"), vec!["lisbon", "budget"]);
        let t = "x".repeat(200) + " Lisbon trip " + &"y".repeat(200);
        let s = snippet_of(&t, &["lisbon".into()]);
        assert!(s.contains("Lisbon") && s.starts_with('…') && s.ends_with('…'));
    }
}
