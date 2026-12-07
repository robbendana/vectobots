//! The Bot-owned vault (persistent memory, vault slice 1). Plan: plans/2026-11-19-persistent-memory.md, section 13.
//!
//! One folder of Markdown notes, `vault/` in the data folder, written by the Bots through `botctl note ...` and
//! read back by them. It is a normal Obsidian vault, but nobody has to open it in Obsidian: the app has a
//! read-only Vault page and a "Download vault" button. The user writes nothing here.
//!
//! Every write goes through this module: path check (stays inside `vault/`, `.md` only, no hidden files, no
//! symlinks, a Bot only in its own folder and the shared ones), the secrets filter, size and daily limits, one lock,
//! and an atomic write (temporary file, flush, rename). After a write the note is re-indexed into memory cards
//! (origin "vault"), so the same recall that finds memories finds notes. Notes marked `outside` (text taken from
//! the web, a file or a tool) are kept but never turned into cards.
//!
//! Layout: `Home.md`, the shared top folders `Me/ Projects/ Areas/ People/ Ideas/` (older `Shared/` still works), `Bots/<Bot name>/{Journal,Topics,Notes}/...`, `Daily/`, `Archive/`.

use super::{from_bot, user_only, AppState, Caller, Feature};
use crate::db::{now, Bot};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{header, HeaderValue};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct F;

/// One writer at a time for the whole vault.
pub(super) static LOCK: Mutex<()> = Mutex::new(());

/// One note, in bytes. A longer one is refused with a plain reason (Bots start a linked note).
pub(super) const MAX_NOTE: usize = 64 * 1024;
/// One append, in characters.
const MAX_APPEND: usize = 16_000;
const MAX_WRITES_PER_DAY: i64 = 200;
pub(super) const MAX_NOTES: usize = 10_000;
pub(super) const MAX_VAULT_BYTES: u64 = 200 * 1024 * 1024;
pub(super) const MAX_REL: usize = 150;
const MIN_CHUNK: usize = 40;

impl Feature for F {
    fn name(&self) -> &'static str {
        "notes"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS vault_writes (
               bot_id TEXT NOT NULL,
               day TEXT NOT NULL,
               n INTEGER NOT NULL DEFAULT 0,
               PRIMARY KEY (bot_id, day)
             );",
        )
        .unwrap();
    }

    fn on_start(&self, app: &std::sync::Arc<App>) {
        let _ = std::fs::create_dir_all(vault_dir(app));
        reindex_all(app);
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vault/append", post(bot_append))
            .route("/vault/read", post(bot_read))
            .route("/vault/search", post(bot_search))
            .route("/vault/tree", get(tree))
            .route("/vault/note", get(note))
            .route("/vault/download", get(download))
    }
}

pub fn vault_dir(app: &App) -> PathBuf {
    app.cfg.data_dir.join("vault")
}

/// A folder name for a Bot: letters, digits, spaces, dashes and underscores.
pub fn safe_name(s: &str) -> String {
    let t: String = s.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect();
    let t = t.trim().to_string();
    if t.is_empty() { "Bot".into() } else { t.chars().take(40).collect() }
}

/// A Bot's folder name. Two Bots whose names clean up to the same words must not share a folder: the oldest keeps the plain
/// name, the others get a short id after it.
pub fn folder_of(app: &App, bot: &Bot) -> String {
    let base = safe_name(&bot.name);
    let mut same: Vec<Bot> = app.db.bots().into_iter().filter(|b| safe_name(&b.name) == base).collect();
    same.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
    if same.first().is_some_and(|f| f.id == bot.id) || same.is_empty() {
        base
    } else {
        let tail: String = bot.id.chars().filter(|c| c.is_alphanumeric()).take(4).collect();
        format!("{base}-{tail}")
    }
}

#[derive(Debug, PartialEq)]
pub enum Access {
    Read,
    Write,
}

/// Checks a note path for a Bot and returns the clean relative path (forward slashes, `.md` added).
/// `journal` means today's journal note. Pure (no file access), so it is easy to test.
pub fn clean_rel(bot_name: &str, rel: &str, access: Access, today: &str) -> Result<String, String> {
    let rel = rel.trim();
    if rel == "journal" {
        let year = today.get(..4).unwrap_or("0000");
        return Ok(format!("Bots/{}/Journal/{year}/{today}.md", safe_name(bot_name)));
    }
    if rel.is_empty() || rel.len() > MAX_REL || rel.contains('\\') || rel.contains('\0') || rel.starts_with('/') {
        return Err("That is not a note path inside the vault.".into());
    }
    let with_ext: String;
    let mut parts: Vec<&str> = Vec::new();
    for p in rel.split('/').filter(|p| !p.is_empty()) {
        if p == ".." || p == "." || p.starts_with('.') || p.chars().any(|c| c.is_control()) {
            return Err("That is not a note path inside the vault.".into());
        }
        parts.push(p);
    }
    let Some(last) = parts.last_mut() else { return Err("That is not a note path inside the vault.".into()) };
    if let Some(stem) = last.strip_suffix(".md") {
        if stem.is_empty() {
            return Err("That is not a note path inside the vault.".into());
        }
    } else if last.contains('.') {
        return Err("Only .md notes live in the vault.".into());
    } else {
        with_ext = format!("{last}.md");
        *last = &with_ext;
    }
    if parts.len() < 2 {
        return Err("Put the note in a folder: Projects/..., People/..., Me/..., Areas/..., Ideas/... or Bots/<your name>/...".into());
    }
    let mine = safe_name(bot_name);
    let ok_write = is_shared_top(parts[0]) || (parts[0] == "Bots" && parts.len() >= 3 && parts[1] == mine);
    let ok_read = ok_write || parts[0] == "Daily" || (parts[0] == "Archive" && parts.len() >= 3 && (parts[1] == "Shared" || (parts[1] == "Bots" && parts.len() >= 4 && parts[2] == mine)));
    match access {
        Access::Write if !ok_write => Err(format!("You can write in Me/, Projects/, Areas/, People/, Ideas/ and Bots/{mine}/ only.")),
        Access::Read if !ok_read => Err(format!("You can read Me/, Projects/, Areas/, People/, Ideas/, Daily/ and Bots/{mine}/ only.")),
        _ => Ok(parts.join("/")),
    }
}

/// The top folders every Bot may write in (the owner's brain: about them, their work, their people, their ideas). `Shared` is
/// the older name and stays allowed. A Bot makes subfolders inside these, never new top folders.
pub const SHARED_TOPS: [&str; 6] = ["Me", "Projects", "Areas", "People", "Ideas", "Shared"];

fn is_shared_top(p: &str) -> bool {
    SHARED_TOPS.contains(&p)
}

/// The real path for a clean relative path, refusing any symlink on the way.
pub(super) fn real_path(app: &App, rel: &str) -> Result<PathBuf, ApiError> {
    let root = vault_dir(app);
    let mut p = root.clone();
    for part in rel.split('/') {
        p.push(part);
        if let Ok(m) = std::fs::symlink_metadata(&p)
            && m.file_type().is_symlink()
        {
            return Err(bad("That is not a note path inside the vault."));
        }
    }
    Ok(p)
}

pub(super) fn today(app: &App) -> String {
    chrono::Utc::now().with_timezone(&super::memory::owner_tz(app)).format("%Y-%m-%d").to_string()
}

pub(super) fn iso_now(app: &App) -> String {
    chrono::Utc::now().with_timezone(&super::memory::owner_tz(app)).format("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

// ---------------------------------------------------------------- frontmatter

/// Splits a note into its frontmatter lines (without the dashes) and the body.
pub(super) fn split_front(text: &str) -> (Vec<String>, String) {
    let mut lines = text.lines();
    if lines.next() == Some("---") {
        let mut fm = Vec::new();
        let mut closed = false;
        let mut rest = Vec::new();
        for l in lines.by_ref() {
            if !closed {
                if l == "---" {
                    closed = true;
                } else {
                    fm.push(l.to_string());
                }
            } else {
                rest.push(l);
            }
        }
        if closed {
            return (fm, rest.join("\n"));
        }
    }
    (Vec::new(), text.to_string())
}

pub(super) fn front_get(fm: &[String], key: &str) -> Option<String> {
    fm.iter().find_map(|l| l.strip_prefix(&format!("{key}: ")).map(|v| v.trim().to_string()))
}

pub(super) fn front_set(fm: &mut Vec<String>, key: &str, val: &str) {
    let line = format!("{key}: {val}");
    if let Some(l) = fm.iter_mut().find(|l| l.starts_with(&format!("{key}: "))) {
        *l = line;
    } else {
        fm.push(line);
    }
}

pub(super) fn join_note(fm: &[String], body: &str) -> String {
    format!("---\n{}\n---\n{}", fm.join("\n"), body.trim_start_matches('\n'))
}

/// Imported notes the owner did not share with the Bots (`bots: off`): not in Home.md, and no Bot read or write through botctl.
pub(super) fn hidden_from_bots(text: &str) -> bool {
    front_get(&split_front(text).0, "bots").as_deref() == Some("off")
}

const NOT_SHARED: &str = "That note is one the user has not shared with the Bots, so it is not available to you.";

pub(super) fn kind_of(rel: &str) -> &'static str {
    if rel.contains("/Journal/") {
        "journal"
    } else if rel.contains("/Decisions/") {
        "decision"
    } else if rel.ends_with("/Memories.md") {
        "memories"
    } else if rel.starts_with("Daily/") {
        "digest"
    } else if rel.contains("/Topics/") {
        "topic"
    } else {
        "note"
    }
}

fn scope_of(rel: &str, bot: &Bot) -> String {
    if rel.split('/').next().is_some_and(is_shared_top) { "shared".into() } else { bot.id.clone() }
}

// ---------------------------------------------------------------- the safe write

pub(super) fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    // A hidden temporary file in the same folder: ignored by the indexer and any sync, renamed over the note.
    let tmp = dir.join(format!(".tmp-{}-{}", std::process::id(), now()));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

pub(super) fn dir_stats(root: &Path) -> (usize, u64) {
    let (mut n, mut bytes) = (0usize, 0u64);
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(e.path());
            } else if e.file_name().to_string_lossy().ends_with(".md") {
                n += 1;
                bytes += m.len();
            }
        }
    }
    (n, bytes)
}

/// Adds text to a note (creating it with frontmatter if needed). Returns a plain sentence for the Bot.
pub fn append(app: &App, bot: &Bot, rel: &str, text: &str, outside: bool) -> Result<String, ApiError> {
    append_as(app, bot, rel, text, outside, false)
}

/// Same, and `stale` marks the note as old (status: stale): kept and readable, never recalled as a fact. Used for imported old material.
pub fn append_as(app: &App, bot: &Bot, rel: &str, text: &str, outside: bool, stale: bool) -> Result<String, ApiError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(bad("Say what to add."));
    }
    if text.chars().count() > MAX_APPEND {
        return Err(bad("That is too long for one add. Split it into a few notes and link them."));
    }
    if super::recall::looks_secret(text) {
        return Err(bad("That looks like a password, key or card number. Notes never keep those."));
    }
    let day = today(app);
    let rel = clean_rel(&folder_of(app, bot), rel, Access::Write, &day).map_err(bad)?;
    let path = real_path(app, &rel)?;

    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // The daily limit.
    let used: i64 = app.db.with(|c| c.query_row("SELECT n FROM vault_writes WHERE bot_id = ? AND day = ?", params![bot.id, day], |r| r.get(0)).unwrap_or(0));
    if used >= MAX_WRITES_PER_DAY {
        return Err(bad("You have written to the vault 200 times today. Add to an existing note instead."));
    }
    // Only "no such note" means a new note. Any other trouble (not UTF-8, no permission) must not overwrite what is there.
    let existing = match std::fs::read_to_string(&path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err(bad("That note could not be read, so it was left as it is. Use another note.")),
    };
    if existing.is_none() {
        let (n, bytes) = dir_stats(&vault_dir(app));
        if n >= MAX_NOTES || bytes >= MAX_VAULT_BYTES {
            return Err(bad("The vault is full. Add to an existing note instead."));
        }
    }
    if existing.as_deref().is_some_and(hidden_from_bots) {
        return Err(ApiError(axum::http::StatusCode::FORBIDDEN, NOT_SHARED.into()));
    }
    let kind = kind_of(&rel);
    let content = match existing {
        Some(old) => {
            let (mut fm, body) = split_front(&old);
            front_set(&mut fm, "updated", &iso_now(app));
            if outside {
                front_set(&mut fm, "outside", "true");
            }
            if stale {
                front_set(&mut fm, "status", "stale");
            }
            join_note(&fm, &format!("{}\n\n{}\n", body.trim_end(), text))
        }
        None => {
            let stem = rel.rsplit('/').next().unwrap_or("note").trim_end_matches(".md").to_string();
            let mut fm = vec![
                format!("id: {}", &super::recall::hash_of(&rel)[..12]),
                format!("bot: {}", bot.name),
                format!("scope: {}", scope_of(&rel, bot)),
                format!("kind: {kind}"),
                format!("created: {}", iso_now(app)),
                format!("updated: {}", iso_now(app)),
            ];
            if outside {
                fm.push("outside: true".into());
            }
            if stale {
                fm.push("status: stale".into());
            }
            join_note(&fm, &format!("# {stem}\n\n{text}\n"))
        }
    };
    if content.len() > MAX_NOTE {
        return Err(bad("This note is full (64 KB). Start a new note and link to it with [[wikilinks]]."));
    }
    write_atomic(&path, &content).map_err(|e| bad(format!("Could not write the note: {e}")))?;
    app.db.with(|c| c.execute("INSERT INTO vault_writes (bot_id, day, n) VALUES (?, ?, 1) ON CONFLICT(bot_id, day) DO UPDATE SET n = n + 1", params![bot.id, day]).ok());
    index_note(app, &scope_of(&rel, bot), &bot.id, &rel, &content);
    drop(_g);
    app.send(json!({ "type": "notes" }));
    Ok(format!("Added to {rel}."))
}

// ---------------------------------------------------------------- indexing into cards

/// Splits a note body into chunks: journal notes by paragraph, Memories notes by line, the rest by heading section.
pub fn chunks(rel: &str, kind: &str, body: &str) -> Vec<(String, String)> {
    let stem = rel.rsplit('/').next().unwrap_or("").trim_end_matches(".md");
    let mut out: Vec<(String, String)> = Vec::new(); // (heading, text)
    match kind {
        "journal" => {
            for para in body.split("\n\n").map(str::trim).filter(|p| !p.is_empty() && !p.starts_with("# ")) {
                out.push((String::new(), para.to_string()));
            }
        }
        "memories" => {
            for l in body.lines().map(|l| l.trim().trim_start_matches(['-', '*']).trim()).filter(|l| !l.is_empty() && !l.starts_with('#')) {
                out.push((String::new(), l.to_string()));
            }
        }
        _ => {
            let (mut head, mut buf) = (String::new(), Vec::<&str>::new());
            for l in body.lines() {
                if l.starts_with('#') {
                    if !buf.is_empty() {
                        out.push((head.clone(), buf.join("\n")));
                    }
                    head = l.trim_start_matches('#').trim().to_string();
                    buf = Vec::new();
                } else if !l.trim().is_empty() {
                    buf.push(l.trim());
                }
            }
            if !buf.is_empty() {
                out.push((head, buf.join("\n")));
            }
        }
    }
    out.into_iter()
        .filter(|(_, t)| t.chars().filter(|c| !c.is_whitespace()).count() >= MIN_CHUNK)
        .filter(|(_, t)| !t.lines().all(|l| l.trim_start().starts_with("- [ ]") || l.trim_start().starts_with("- [x]")))
        .map(|(h, t)| {
            let title = if h.is_empty() { stem.to_string() } else { format!("{stem} › {h}") };
            (title, t)
        })
        .collect()
}

/// Writes `Home.md`: the index of the brain, with the newest notes of each top folder as links. Written by the server only (no model),
/// marked `kind: index` so it never becomes a memory card. Safe to call often: it rewrites only when the text changes.
pub fn rebuild_home(app: &App) {
    let root = vault_dir(app);
    let mut by_top: std::collections::BTreeMap<String, Vec<(i64, String)>> = Default::default();
    for (rel, p) in walk(&root) {
        let Some((top, _)) = rel.split_once('/') else { continue };
        if top == "Archive" {
            continue;
        }
        let t = std::fs::metadata(&p).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
        if rel.starts_with("Areas/Notion/") && std::fs::read_to_string(&p).is_ok_and(|x| hidden_from_bots(&x)) {
            continue;
        }
        by_top.entry(top.to_string()).or_default().push((t, rel));
    }
    let order = ["Me", "Projects", "Areas", "People", "Ideas", "Shared", "Daily", "Bots"];
    let mut body = String::from("# Home\n\nThe index of everything the Bots keep. Written by the server; it changes by itself.\n");
    for top in order.iter().map(|s| s.to_string()).chain(by_top.keys().filter(|k| !order.contains(&k.as_str())).cloned().collect::<Vec<_>>()) {
        let Some(list) = by_top.get_mut(&top) else { continue };
        list.sort_by(|a, b| b.0.cmp(&a.0));
        body.push_str(&format!("\n## {top}\n"));
        for (_, rel) in list.iter().take(15) {
            body.push_str(&format!("- [[{}]]\n", rel.trim_end_matches(".md")));
        }
        if list.len() > 15 {
            body.push_str(&format!("- and {} more\n", list.len() - 15));
        }
    }
    let content = format!("---\nid: home\nkind: index\nscope: shared\nstatus: active\n---\n{body}");
    let Ok(path) = real_path(app, "Home.md") else { return };
    if std::fs::read_to_string(&path).ok().as_deref() == Some(content.as_str()) {
        return;
    }
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _ = write_atomic(&path, &content);
}

/// Brings the cards of one note in step with its text. Notes marked `outside`, archived, stale or thinking (a dream's own note) get no cards.
pub fn index_note(app: &App, scope: &str, bot_id: &str, rel: &str, content: &str) {
    let (fm, body) = split_front(content);
    let kind = front_get(&fm, "kind").unwrap_or_else(|| kind_of(rel).to_string());
    let outside = front_get(&fm, "outside").as_deref() == Some("true");
    // Old material never comes back as a fact: notes under Archive/ and notes marked stale or archived stay readable and searchable
    // by name, but make no memory cards, so recall never offers them.
    let status = front_get(&fm, "status").unwrap_or_default().to_lowercase();
    let old = rel.starts_with("Archive/") || kind == "index" || matches!(status.as_str(), "archived" | "stale" | "thinking");
    let list = if outside || old { Vec::new() } else { chunks(rel, &kind, &body) };
    app.db.with(|c| {
        let _ = c.execute_batch("BEGIN IMMEDIATE");
        // Only what changed: cards whose text is no longer in the note go; new chunks get a card. A card that stays keeps its
        // vector, use count and dates.
        let wanted: Vec<(String, String, String)> = list
            .iter()
            .enumerate()
            .map(|(i, (title, text))| {
                let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let card_text: String = format!("{title}: {flat}").chars().take(400).collect();
                let detail: String = flat.chars().skip(400).take(1200).collect();
                (card_text, detail, format!("vault:{rel}#{i}"))
            })
            .collect();
        let want_hashes: HashSet<String> = wanted.iter().map(|(t, _, _)| super::recall::hash_of(t)).collect();
        let have = note_cards(c, rel);
        for (id, h) in &have {
            if !want_hashes.contains(h) {
                let _ = c.execute("DELETE FROM mem_cards WHERE id = ?", [id]);
            }
        }
        let have_hashes: HashSet<&String> = have.iter().map(|(_, h)| h).collect();
        for (card_text, detail, quote) in &wanted {
            if have_hashes.contains(&super::recall::hash_of(card_text)) {
                continue;
            }
            let mut n = super::recall::NewCard::new(scope, card_text, "vault");
            n.kind = match kind.as_str() {
                "journal" => "event",
                "decision" => "decision",
                _ => "fact",
            };
            n.detail = detail;
            n.importance = if kind == "journal" { 2 } else { 3 };
            n.source = Some((None, bot_id, "vault", quote));
            super::recall::save_card(c, &n);
        }
        let _ = c.execute_batch("COMMIT");
    });
    super::embed::wake(app);
}

/// The cards that came from one note: (id, text hash). Uses the index on (place, quote) with a range, not a scan.
pub(super) fn note_cards(c: &Connection, rel: &str) -> Vec<(i64, String)> {
    let lo = format!("vault:{rel}#");
    let hi = format!("vault:{rel}$"); // '$' follows '#'
    c.prepare("SELECT c.id, c.text_hash FROM mem_cards c JOIN mem_sources s ON s.card_id = c.id WHERE s.place = 'vault' AND s.quote >= ?1 AND s.quote < ?2")
        .and_then(|mut st| st.query_map(params![lo, hi], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
        .unwrap_or_default()
}

/// Removes the cards that came from one note (no "forgotten" mark: the note decides).
pub(super) fn drop_cards(c: &Connection, rel: &str) {
    for (id, _) in note_cards(c, rel) {
        let _ = c.execute("DELETE FROM mem_cards WHERE id = ?", [id]);
    }
}

/// Brings the cards of one note in step after it was written or moved by the server (the owner's tools: archive, restore, import).
/// A note outside the shared folders and the Bots' own folders gets no cards.
pub(super) fn index_rel(app: &App, rel: &str, content: &str) {
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        [top, ..] if is_shared_top(top) => index_note(app, "shared", "", rel, content),
        ["Bots", name, ..] => {
            if let Some(b) = app.db.bots().into_iter().find(|b| folder_of(app, b) == *name) {
                index_note(app, &b.id, &b.id, rel, content);
            }
        }
        _ => {}
    }
}

/// At start: every note is read again, so cards follow the files (a note edited or removed outside the server too).
fn reindex_all(app: &App) {
    let root = vault_dir(app);
    let names: HashMap<String, Bot> = app.db.bots().into_iter().map(|b| (folder_of(app, &b), b)).collect();
    let mut seen: HashSet<String> = HashSet::new();
    for (rel, path) in walk(&root) {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let parts: Vec<&str> = rel.split('/').collect();
        let (scope, bot_id) = match parts.as_slice() {
            [top, ..] if is_shared_top(top) => ("shared".to_string(), String::new()),
            ["Bots", name, ..] => match names.get(*name) {
                Some(b) => (b.id.clone(), b.id.clone()),
                None => continue,
            },
            _ => continue,
        };
        seen.insert(rel.clone());
        index_note(app, &scope, &bot_id, &rel, &text);
    }
    // Cards whose note is gone.
    app.db.with(|c| {
        let rels: Vec<String> = c
            .prepare("SELECT DISTINCT quote FROM mem_sources WHERE place = 'vault'")
            .and_then(|mut s| s.query_map([], |r| r.get::<_, String>(0))?.collect())
            .unwrap_or_default();
        for q in rels {
            if let Some(rel) = q.strip_prefix("vault:").and_then(|r| r.rsplit_once('#')).map(|(r, _)| r.to_string())
                && !seen.contains(&rel)
            {
                drop_cards(c, &rel);
            }
        }
    });
}

/// Every note under the vault as (relative path, real path). No hidden files, no symlinks.
pub(super) fn walk(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((d, rel)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let Ok(ft) = e.file_type() else { continue };
            let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push((e.path(), r));
            } else if name.ends_with(".md") {
                out.push((r, e.path()));
            }
        }
    }
    out.sort();
    out
}

// ---------------------------------------------------------------- Bot routes

fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}

async fn bot_append(State(app): State<AppState>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    let bot = from_bot(&app, &body)?;
    let text = append_as(&app, &bot, &s(&body, "path"), &s(&body, "text"), body["outside"].as_bool().unwrap_or(false), body["stale"].as_bool().unwrap_or(false))?;
    Ok(Json(json!({ "text": text })))
}

async fn bot_read(State(app): State<AppState>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    let bot = from_bot(&app, &body)?;
    Ok(Json(json!({ "text": read_for_bot(&app, &bot, &s(&body, "path"))? })))
}

fn read_for_bot(app: &App, bot: &Bot, rel: &str) -> Result<String, ApiError> {
    let rel = clean_rel(&folder_of(app, bot), rel, Access::Read, &today(app)).map_err(bad)?;
    let path = real_path(app, &rel)?;
    let text = std::fs::read_to_string(&path).map_err(|_| not_found("Note"))?;
    if hidden_from_bots(&text) {
        return Err(ApiError(axum::http::StatusCode::FORBIDDEN, NOT_SHARED.into()));
    }
    Ok(text)
}

#[cfg(test)]
pub(super) fn bot_read_for_test(app: &App, bot: &Bot, rel: &str) -> Result<String, ApiError> {
    read_for_bot(app, bot, rel)
}

async fn bot_search(State(app): State<AppState>, Json(body): Json<Value>) -> Result<Json<Value>, ApiError> {
    let bot = from_bot(&app, &body)?;
    let q = s(&body, "text");
    if super::recall::keywords(&q).is_empty() {
        return Err(bad("Give a few words to look for."));
    }
    let qvec = super::embed::embed_query(&q).await;
    let lines: Vec<String> = app.db.with(|c| {
        super::recall::find(c, &[bot.id.as_str(), "shared"], &q, qvec.as_deref(), &HashSet::new(), 10, 1500)
            .into_iter()
            .map(|f| {
                let src: Option<String> = c.query_row("SELECT quote FROM mem_sources WHERE card_id = ? AND place = 'vault'", [f.id], |r| r.get(0)).ok();
                match src.and_then(|q| q.strip_prefix("vault:").and_then(|r| r.rsplit_once('#')).map(|(p, _)| p.to_string())) {
                    Some(p) => format!("[{p}] {}", f.text),
                    None => format!("[memory] {}", f.text),
                }
            })
            .collect()
    });
    let text = if lines.is_empty() { "Nothing matches.".to_string() } else { lines.join("\n") };
    Ok(Json(json!({ "text": text })))
}

// ---------------------------------------------------------------- user routes (read only)

/// The path of a note the owner asked to read. The owner reads every note the list shows, so this takes any `.md` path that
/// stays inside the vault: `Home.md` at the top, every Bot's folder, `Daily/` and all of `Archive/`. A Bot's own rules
/// (`clean_rel`) are narrower and are not used here. Pure, so it is easy to test; `real_path` still refuses symlinks.
pub(super) fn owner_rel(rel: &str) -> Option<String> {
    let t = rel.trim();
    let ok = !t.is_empty()
        && t.len() <= MAX_REL * 2
        && t.ends_with(".md")
        && !t.starts_with('/')
        && !t.contains('\\')
        && t.split('/').all(|p| !p.is_empty() && !p.starts_with('.') && !p.chars().any(|c| c.is_control()));
    ok.then(|| t.to_string())
}

async fn tree(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let root = vault_dir(&app);
    let notes: Vec<Value> = walk(&root)
        .into_iter()
        .take(MAX_NOTES + 100)
        .map(|(rel, p)| {
            let m = std::fs::metadata(&p).ok();
            let size = m.as_ref().map(|m| m.len()).unwrap_or(0);
            let t = m.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
            json!({ "path": rel, "size": size, "modified": t })
        })
        .collect();
    Ok(Json(json!({ "notes": notes })))
}

async fn note(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let rel = q.get("path").cloned().unwrap_or_default();
    // The user may read any note; the same path rules apply (inside the vault, .md only, no symlinks).
    let clean = owner_rel(&rel).ok_or_else(|| bad("That is not a note path inside the vault."))?;
    let path = real_path(&app, &clean)?;
    let text = std::fs::read_to_string(&path).map_err(|_| not_found("Note"))?;
    Ok(Json(json!({ "path": clean, "text": text })))
}

/// The whole vault as one zip (stored, no compression: notes are small text and a zip needs no new dependency).
async fn download(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let files: Vec<(String, Vec<u8>)> = walk(&vault_dir(&app)).into_iter().filter_map(|(rel, p)| std::fs::read(&p).ok().map(|b| (format!("vault/{rel}"), b))).collect();
    let zip = zip_stored(&files);
    let mut res = Response::new(Body::from(zip));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/zip"));
    h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static("attachment; filename=\"vectobots-vault.zip\""));
    Ok(res)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// A zip with every file stored as it is. UTF-8 names (flag bit 11).
pub fn zip_stored(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data) in files {
        let crc = crc32(data);
        let off = out.len() as u32;
        let nb = name.as_bytes();
        let mut local = Vec::new();
        local.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        local.extend_from_slice(&20u16.to_le_bytes()); // version needed
        local.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 names
        local.extend_from_slice(&0u16.to_le_bytes()); // stored
        local.extend_from_slice(&0u16.to_le_bytes()); // time
        local.extend_from_slice(&0x0021u16.to_le_bytes()); // date 1980-01-01
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&(data.len() as u32).to_le_bytes());
        local.extend_from_slice(&(data.len() as u32).to_le_bytes());
        local.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(nb);
        out.extend_from_slice(&local);
        out.extend_from_slice(data);

        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // made by
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0x0800u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0x0021u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        central.extend_from_slice(&[0u8; 8]); // extra, comment, disk, internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&off.to_le_bytes());
        central.extend_from_slice(nb);
    }
    let cd_off = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0u8; 4]); // disk numbers
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    const D: &str = "2026-11-19";

    #[test]
    fn the_owner_opens_every_note_the_list_shows_and_nothing_outside_the_vault() {
        for ok in ["Home.md", "Me/How I work.md", "Bots/Scout/Journal/2026/2026-11-21.md", "Daily/2026-11-21 What I thought about overnight.md", "Archive/Shared/Old plan.md", "Archive/Bots/Scout/Notes/x.md"] {
            assert_eq!(owner_rel(ok).as_deref(), Some(ok), "{ok}");
        }
        for bad in ["", "Home", "notes.txt", "/etc/passwd.md", "../x.md", "Me/../../x.md", "Me/./x.md", ".obsidian/x.md", "Me/.hidden.md", "Me//x.md", "Me\\x.md", "Me/.md", "Me/a\nb.md"] {
            assert_eq!(owner_rel(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn paths_stay_inside_the_bots_own_folders() {
        let w = |p: &str| clean_rel("Anchor", p, Access::Write, D);
        assert_eq!(w("journal").unwrap(), "Bots/Anchor/Journal/2026/2026-11-19.md");
        assert_eq!(w("Bots/Anchor/Topics/Pricing").unwrap(), "Bots/Anchor/Topics/Pricing.md");
        assert_eq!(w("Shared/Topics/Rob.md").unwrap(), "Shared/Topics/Rob.md");
        for top in ["Me", "Projects", "Areas", "People", "Ideas"] {
            assert_eq!(w(&format!("{top}/Sub/x")).unwrap(), format!("{top}/Sub/x.md"));
        }
        for bad in [
            "../etc/passwd.md",
            "Bots/Anchor/../Scout/x.md",
            "/etc/x.md",
            "Bots/Scout/Notes/x.md",
            "Bots/Anchor",
            "Daily/2026/x.md",
            "Brain/x.md",
            "Home/x.md",
            "Shared/.hidden.md",
            "Shared/x.txt",
            "Shared/a\\b.md",
            "x.md",
            "",
            "Shared/./x.md",
        ] {
            assert!(w(bad).is_err(), "{bad} should be refused");
        }
        // reading: own folder, Shared, Daily; never another Bot
        let r = |p: &str| clean_rel("Anchor", p, Access::Read, D);
        assert!(r("Daily/2026-11-19.md").is_ok() || r("Daily/2026/2026-11-19.md").is_ok());
        assert!(r("Bots/Scout/Notes/x.md").is_err());
        assert!(r("Archive/Bots/Anchor/Notes/x.md").is_ok());
        assert!(r("Archive/Bots/Scout/Notes/x.md").is_err());
    }

    #[test]
    fn chunks_follow_the_kind() {
        let body = "# Pricing\n\n## Tiers\nThree tiers: Free, Member at twelve dollars, and a yearly plan.\n\n## Tiny\nok\n";
        let c = chunks("Bots/A/Topics/Pricing.md", "topic", body);
        assert_eq!(c.len(), 1);
        assert!(c[0].0.starts_with("Pricing › Tiers"));
        let j = chunks("Bots/A/Journal/2026/2026-11-19.md", "journal", "# 2026-11-19\n\nSent the weekly report to Lena and waited for her reply.\n\nShort.\n\nDecided to move the launch to Friday after the call with Ana.\n");
        assert_eq!(j.len(), 2);
        let m = chunks("Shared/Memories.md", "memories", "- Rob prefers short answers before nine in the morning.\n- ok\n");
        assert_eq!(m.len(), 1);
    }

    #[test]
    fn frontmatter_roundtrip() {
        let (mut fm, body) = split_front("---\nid: a\nupdated: 1\n---\n# T\n\nhello\n");
        assert_eq!(front_get(&fm, "id").as_deref(), Some("a"));
        front_set(&mut fm, "updated", "2");
        front_set(&mut fm, "outside", "true");
        let out = join_note(&fm, &body);
        assert!(out.starts_with("---\nid: a\nupdated: 2\noutside: true\n---\n# T"));
        assert_eq!(split_front("no front matter\nhere").0.len(), 0);
    }

    #[test]
    fn atomic_write_leaves_no_temp_file_and_walk_ignores_hidden() {
        let d = std::env::temp_dir().join(format!("vault-test-{}", now()));
        let p = d.join("Shared/Topics/x.md");
        write_atomic(&p, "hello").unwrap();
        write_atomic(&p, "hello again").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "hello again");
        std::fs::write(d.join("Shared/Topics/.tmp-leftover"), "x").unwrap();
        let names: Vec<String> = walk(&d).into_iter().map(|(r, _)| r).collect();
        assert_eq!(names, vec!["Shared/Topics/x.md"]);
        let left: Vec<_> = std::fs::read_dir(d.join("Shared/Topics")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(left.iter().all(|n| !n.starts_with(".tmp-") || n == ".tmp-leftover"), "{left:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn symlinks_are_refused() {
        // real_path needs an App; check the same rule on the raw filesystem.
        let d = std::env::temp_dir().join(format!("vault-link-{}", now()));
        std::fs::create_dir_all(d.join("Shared")).unwrap();
        std::fs::create_dir_all(d.join("outside")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(d.join("outside"), d.join("Shared/evil")).unwrap();
            std::fs::write(d.join("outside/secret.md"), "s").unwrap();
            let names: Vec<String> = walk(&d).into_iter().map(|(r, _)| r).collect();
            assert!(!names.iter().any(|n| n.contains("evil")), "{names:?}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn zip_is_a_valid_archive() {
        let z = zip_stored(&[("vault/a.md".into(), b"hello".to_vec()), ("vault/b/ñ.md".into(), "héllo".as_bytes().to_vec())]);
        assert_eq!(&z[..4], &0x0403_4b50u32.to_le_bytes());
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        let p = std::env::temp_dir().join(format!("vault-zip-{}.zip", now()));
        std::fs::write(&p, &z).unwrap();
        if let Ok(o) = std::process::Command::new("python3").args(["-c", "import sys,zipfile;z=zipfile.ZipFile(sys.argv[1]);assert z.testzip() is None;print(sorted(z.namelist()))", p.to_str().unwrap()]).output() {
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            assert!(String::from_utf8_lossy(&o.stdout).contains("vault/b/ñ.md"));
        }
        let _ = std::fs::remove_file(&p);
    }
}
