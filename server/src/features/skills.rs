//! Skills cards (master spec 2.6): a Bot may not save or change a skill without the owner's tap, the owner can see every skill
//! a Bot has learned, and Remove puts one away.
//!
//! A skill is a folder with a `SKILL.md` in the Claude folder (`~/.claude/skills`) or the Codex folder (`~/.codex/skills`).
//! Both are shared by every Bot on that sign-in, so the list says which Bot saved a skill when the server saw the OK, and
//! "On this server" for the ones it did not see. The guard is `review::review` (kind `skill_save`, always asks, no rule can allow it).
//! Remove moves the folder to `skills-removed` beside it, with the time, so nothing is lost for good.

use super::{user_only, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path, State};
use axum::routing::{delete, get};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct F;

pub const HARNESSES: [&str; 2] = ["claude", "codex"];

impl Feature for F {
    fn name(&self) -> &'static str {
        "skills"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS skill_saves (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               bot_id TEXT NOT NULL,
               harness TEXT NOT NULL,
               name TEXT NOT NULL,
               at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS skill_saves_bot ON skill_saves(bot_id);
             CREATE TABLE IF NOT EXISTS skill_shadows (
               harness TEXT NOT NULL,
               name TEXT NOT NULL,
               hash TEXT NOT NULL,
               at INTEGER NOT NULL,
               PRIMARY KEY (harness, name)
             );",
        )
        .expect("skills table");
    }

    fn on_run_started(&self, app: &App, bot: &crate::db::Bot, _msg: &crate::db::Message) {
        let _turn = SKILL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // With no other run going, whatever is on disk is the owner's state: keep a copy of it to put back if a run changes it around the card.
        let idle = STARTS.lock().unwrap().as_ref().is_none_or(|m| m.is_empty());
        if idle {
            refresh_all_shadows_locked(app);
        }
        STARTS.lock().unwrap().get_or_insert_with(Default::default).insert(bot.id.clone(), (now(), snapshot()));
    }

    fn on_run_finished(&self, app: &App, bot_id: &str, _s: &super::RunSummary) {
        // The run stays on the list until its check is done, so a run that starts meanwhile does not take a half-checked state as the approved one.
        let start = STARTS.lock().unwrap().as_ref().and_then(|m| m.get(bot_id).cloned());
        if let Some((at, before)) = start {
            check_run(app, bot_id, at, &before);
        }
        STARTS.lock().unwrap().as_mut().and_then(|m| m.remove(bot_id));
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/bots/{id}/skills", get(list_api)).route("/skills/{harness}/{name}", delete(remove_api))
    }
}

/// Skills folders set by a test (a global, but never an environment variable: those are not safe to change with other threads running).
static ROOTS: std::sync::Mutex<Option<(PathBuf, PathBuf)>> = std::sync::Mutex::new(None);

#[cfg(test)]
pub fn set_roots_for_test(claude: PathBuf, codex: PathBuf) {
    *ROOTS.lock().unwrap() = Some((claude, codex));
}

/// The folder that holds skills for a harness. `SKILLS_CLAUDE_DIR` and `SKILLS_CODEX_DIR` override it (other layouts).
pub fn root(harness: &str) -> Option<PathBuf> {
    if let Some((a, b)) = ROOTS.lock().unwrap().clone() {
        return match harness {
            "claude" => Some(a),
            "codex" => Some(b),
            _ => None,
        };
    }
    let (env, rel) = match harness {
        "claude" => ("SKILLS_CLAUDE_DIR", ".claude/skills"),
        "codex" => ("SKILLS_CODEX_DIR", ".codex/skills"),
        _ => return None,
    };
    std::env::var(env).ok().filter(|p| !p.is_empty()).map(PathBuf::from).or_else(|| std::env::var("HOME").ok().map(|h| PathBuf::from(h).join(rel)))
}

fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 120 && !n.starts_with('.') && !n.contains(['/', '\\', '\0'])
}

/// Slashes and `/./` folded away, so `.claude//skills` and `.claude/./skills` read as `.claude/skills`.
fn flat(text: &str) -> String {
    let mut t = text.to_string();
    while t.contains("//") {
        t = t.replace("//", "/");
    }
    while t.contains("/./") {
        t = t.replace("/./", "/");
    }
    t
}

/// The skill a path or command line writes to: `("claude", "pdf-notes")`, or None when it names no skills folder.
/// Finds `.claude/skills[/<name>]` and `.codex/skills[/<name>]` (and the same under a configured root). With several
/// matches (`cp -r ~/.claude/skills/a ~/.codex/skills/b`) the LAST one wins: it is where the file lands.
pub fn skill_in(text: &str) -> Option<(&'static str, String)> {
    let text = flat(text);
    let mut markers: Vec<(&'static str, String)> = vec![("claude", ".claude/skills".into()), ("codex", ".codex/skills".into())];
    for h in HARNESSES {
        if let Some(r) = root(h).map(|r| flat(&r.to_string_lossy())).filter(|r| r.len() > 3) {
            markers.push((if h == "claude" { "claude" } else { "codex" }, r.trim_end_matches('/').to_string()));
        }
    }
    let mut best: Option<(usize, &'static str, String)> = None;
    for (h, marker) in &markers {
        let mut from = 0;
        while let Some(i) = text[from..].find(marker.as_str()) {
            let at = from + i;
            let rest = &text[at + marker.len()..];
            from = at + marker.len();
            // The marker must end the folder name: `skills-removed` and `skillset` are not it.
            if !(rest.is_empty() || rest.starts_with(|c: char| matches!(c, '/' | '"' | '\'' | ' ' | '\n' | ';' | '&' | '|' | ')' | '>' | '<' | '`'))) {
                continue;
            }
            let name: String = rest.strip_prefix('/').unwrap_or("").chars().take_while(|c| !matches!(c, '/' | '"' | '\'' | ' ' | '\n' | ';' | '&' | '|' | ')' | '>' | '<' | '`')).collect();
            if best.as_ref().is_none_or(|b| at >= b.0) {
                best = Some((at, h, if name.is_empty() { "a new skill".into() } else { name }));
            }
        }
    }
    best.map(|(_, h, n)| (h, n))
}

/// Skills the owner took away with the Remove button (harness, name, when): a run that began earlier must not call it a Bot's doing.
static REMOVED: std::sync::Mutex<Vec<(String, String, i64)>> = std::sync::Mutex::new(Vec::new());
/// Checks, refreshes and Remove take turns, so one never sees another half done.
static SKILL_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

type Snapshot = std::collections::HashMap<(String, String), u64>;
/// What each working Bot's run started with, to compare when it ends (the catch for writes the text match cannot see).
static STARTS: std::sync::Mutex<Option<std::collections::HashMap<String, (i64, Snapshot)>>> = std::sync::Mutex::new(None);

const BIG_FILE: u64 = 64 * 1024 * 1024;

fn mix(h: &mut u64, bytes: impl IntoIterator<Item = u8>) {
    for b in bytes {
        *h = (*h ^ b as u64).wrapping_mul(0x100000001b3);
    }
}

/// A fingerprint of a skill's CONTENT: names, links and file bytes (size and times only for a file over 64 MB). File times are left out
/// on purpose: setting a time back must not hide a change, and a put-back copy must read the same as the original.
fn content_hash(dir: &std::path::Path, depth: u32, h: &mut u64, files: &mut u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        *files += 1;
        if *files > 5000 {
            mix(h, *b"toomany");
            return;
        }
        mix(h, e.file_name().to_string_lossy().bytes());
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
        if md.file_type().is_symlink() {
            mix(h, *b"L");
            mix(h, std::fs::read_link(e.path()).map(|t| t.to_string_lossy().to_string()).unwrap_or_default().bytes());
        } else if md.is_dir() {
            mix(h, *b"D");
            if depth < 8 {
                content_hash(&e.path(), depth + 1, h, files);
            }
        } else if !md.is_file() {
            // A pipe, a socket or a device: never opened (reading one could wait forever). Its name is all that counts.
            mix(h, *b"S");
        } else {
            mix(h, *b"F");
            mix(h, md.len().to_le_bytes());
            if md.len() <= BIG_FILE {
                // Never more than the size seen (a file that grows or never ends is cut off).
                let mut buf = Vec::new();
                if let Ok(f) = std::fs::File::open(e.path()) {
                    let _ = std::io::Read::read_to_end(&mut std::io::Read::take(f, md.len() + 1), &mut buf);
                }
                mix(h, buf);
            } else {
                use std::os::unix::fs::MetadataExt;
                let mt = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
                mix(h, mt.to_le_bytes());
                mix(h, md.ctime_nsec().to_le_bytes());
                mix(h, md.ctime().to_le_bytes());
                mix(h, md.ino().to_le_bytes());
            }
        }
    }
}

fn hash_of(dir: &std::path::Path) -> u64 {
    let (mut h, mut files) = (0xcbf29ce484222325u64, 0u32);
    // A skill that is itself a link is never read through (it could point at anything, even a file that never ends): only where it points counts.
    if is_link(dir) {
        mix(&mut h, *b"LINK");
        mix(&mut h, std::fs::read_link(dir).map(|t| t.to_string_lossy().to_string()).unwrap_or_default().bytes());
        return h;
    }
    content_hash(dir, 0, &mut h, &mut files);
    h
}

fn is_link(p: &std::path::Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// Every skill folder with a fingerprint of its content. A skill that is itself a link is left out (its owner keeps it elsewhere).
pub fn snapshot() -> Snapshot {
    let mut out = Snapshot::new();
    for h in HARNESSES {
        let Some(dir) = root(h) else { continue };
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.path().is_dir() {
                continue;
            }
            out.insert((h.to_string(), name), hash_of(&e.path()));
        }
    }
    out
}

/// Where the approved copy of a skill is kept: the app's own data folder, out of the Bots' home. The copy's fingerprint is in the database.
fn shadow_path(app: &App, h: &str, name: &str) -> PathBuf {
    app.cfg.data_dir.join("skills-shadow").join(h).join(name)
}

const SHADOW_MAX_BYTES: u64 = 20 * 1024 * 1024;

/// Copies a folder (links stay links, nothing is followed). Err when it holds more than `budget` bytes.
fn copy_tree(src: &std::path::Path, dst: &std::path::Path, budget: &mut u64) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)?.flatten() {
        let Ok(md) = std::fs::symlink_metadata(e.path()) else { continue };
        if md.file_type().is_symlink() {
            std::os::unix::fs::symlink(std::fs::read_link(e.path())?, dst.join(e.file_name()))?;
        } else if md.is_dir() {
            copy_tree(&e.path(), &dst.join(e.file_name()), budget)?;
        } else if md.is_file() {
            *budget = budget.checked_sub(md.len()).ok_or_else(|| std::io::Error::other("too big"))?;
            std::fs::copy(e.path(), dst.join(e.file_name()))?;
        }
    }
    Ok(())
}

fn stored_hash(app: &App, h: &str, name: &str) -> Option<u64> {
    app.db.with(|c| c.query_row("SELECT hash FROM skill_shadows WHERE harness = ? AND name = ?", params![h, name], |r| r.get::<_, String>(0)).ok()).and_then(|t| t.parse().ok())
}

const HOLD: &str = "HOLD";

/// A skill a check could not settle (its saved copy was not trusted): its current state is never taken as the approved one until the owner decides.
fn held(app: &App, h: &str, name: &str) -> bool {
    app.db.with(|c| c.query_row("SELECT hash FROM skill_shadows WHERE harness = ? AND name = ?", params![h, name], |r| r.get::<_, String>(0)).ok()).is_some_and(|t| t == HOLD)
}

fn hold(app: &App, h: &str, name: &str) {
    app.db.with(|c| c.execute("INSERT OR REPLACE INTO skill_shadows (harness, name, hash, at) VALUES (?, ?, ?, ?)", params![h, name, HOLD, now()]).ok());
}

fn release_hold(app: &App, h: &str, name: &str) {
    if held(app, h, name) {
        forget_shadow(app, h, name);
    }
}

fn forget_shadow(app: &App, h: &str, name: &str) {
    let _ = std::fs::remove_dir_all(shadow_path(app, h, name));
    app.db.with(|c| c.execute("DELETE FROM skill_shadows WHERE harness = ? AND name = ?", params![h, name]).ok());
}

/// Keeps the approved copy of one skill up to date. A skill too big to copy, or a link, has none (then a bad change is reported, not undone).
fn refresh_shadow(app: &App, h: &str, name: &str) {
    let Some(r) = root(h) else { return };
    let live = r.join(name);
    if is_link(&live) && stored_hash(app, h, name).is_some() {
        // A skill that was a real folder and is now a link: not adopted. The owner decides.
        return hold(app, h, name);
    }
    if !live.is_dir() || is_link(&live) {
        return forget_shadow(app, h, name);
    }
    if held(app, h, name) {
        return;
    }
    let hash = hash_of(&live);
    // The copy must still read as it was saved: a spoiled or deleted one is made again from the live skill when that still matches.
    if stored_hash(app, h, name) == Some(hash) && shadow_path(app, h, name).is_dir() && hash_of(&shadow_path(app, h, name)) == hash {
        return;
    }
    forget_shadow(app, h, name);
    let (copy, tmp) = (shadow_path(app, h, name), shadow_path(app, h, &format!(".{name}.tmp")));
    let _ = std::fs::remove_dir_all(&tmp);
    let mut budget = SHADOW_MAX_BYTES;
    // The copy must read the same as the folder did when it was looked at, or a write landed mid-copy and nothing is kept.
    let ok = std::fs::create_dir_all(copy.parent().unwrap_or(&copy)).is_ok() && copy_tree(&live, &tmp, &mut budget).is_ok() && hash_of(&tmp) == hash && std::fs::rename(&tmp, &copy).is_ok();
    if ok {
        app.db.with(|c| c.execute("INSERT OR REPLACE INTO skill_shadows (harness, name, hash, at) VALUES (?, ?, ?, ?)", params![h, name, hash.to_string(), now()]).ok());
    } else {
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

/// Copies every skill as it stands now, and forgets copies of skills that are gone. Says so when a skill changed while no Bot was working.
pub fn refresh_all_shadows(app: &App) {
    let _turn = SKILL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    refresh_all_shadows_locked(app);
}

fn refresh_all_shadows_locked(app: &App) {
    for h in HARNESSES {
        let Some(dir) = root(h) else { continue };
        let mut live = Vec::new();
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.path().is_dir() {
                continue;
            }
            if held(app, h, &name) {
                live.push(name);
                continue;
            }
            if let Some(old) = stored_hash(app, h, &name)
                && old != hash_of(&e.path())
            {
                super::activity::log(app, None, "skill_changed", &format!("The skill {name} changed outside a checked run. That version is now the one kept."), None, None);
            }
            refresh_shadow(app, h, &name);
            live.push(name);
        }
        let known: Vec<String> = app.db.with(|c| {
            c.prepare("SELECT name FROM skill_shadows WHERE harness = ?").and_then(|mut q| q.query_map(params![h], |r| r.get(0)).map(|rows| rows.flatten().collect())).unwrap_or_default()
        });
        for n in known.into_iter().filter(|n| !live.contains(n)) {
            forget_shadow(app, h, &n);
        }
    }
}

enum Restore {
    Done,
    /// No copy, or the live skill is a link: nothing was changed.
    NoCopy,
    /// The copy no longer matches what was saved with it: not trusted, nothing was changed.
    Tampered,
}

/// Puts the approved copy of a skill back. The changed folder is kept aside (like Remove), so nothing is lost.
fn restore_from_shadow(app: &App, h: &str, name: &str) -> Restore {
    let Some(r) = root(h) else { return Restore::NoCopy };
    let copy = shadow_path(app, h, name);
    let live = r.join(name);
    let Some(want) = stored_hash(app, h, name) else { return Restore::NoCopy };
    if is_link(&live) {
        return Restore::NoCopy;
    }
    if !copy.is_dir() || hash_of(&copy) != want {
        return Restore::Tampered;
    }
    if live.exists() {
        let away = r.parent().unwrap_or(&r).join("skills-removed");
        if std::fs::create_dir_all(&away).is_err() || std::fs::rename(&live, away.join(format!("{name}-{}-unapproved", now()))).is_err() {
            return Restore::NoCopy;
        }
    }
    let mut budget = u64::MAX;
    if copy_tree(&copy, &live, &mut budget).is_ok() { Restore::Done } else { Restore::NoCopy }
}

/// Compares a run's start and end. A skill that is new, changed or gone with no OK recorded since the run began was changed around the
/// card: a new folder is put aside (like Remove), a changed or deleted one is put back from the approved copy (the changed one is kept
/// aside), and where there is no copy it is reported in Activity. Returns what it found, for tests.
pub fn check_run(app: &App, bot_id: &str, started: i64, before: &Snapshot) -> Vec<String> {
    let _turn = SKILL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut found = Vec::new();
    let now_snap = snapshot();
    let mut keys: Vec<(String, String)> = now_snap.keys().cloned().collect();
    keys.extend(before.keys().filter(|k| !now_snap.contains_key(*k)).cloned());
    keys.sort();
    for (h, name) in keys {
        let fp = now_snap.get(&(h.clone(), name.clone()));
        let was = before.get(&(h.clone(), name.clone()));
        if was == fp {
            continue;
        }
        // It already reads the same as the approved copy (an earlier check put it back, or another Bot's OK covered it): nothing to do.
        if fp.is_some() && fp.copied() == stored_hash(app, &h, &name) {
            continue;
        }
        if fp.is_none() && REMOVED.lock().unwrap().iter().any(|(rh, rn, at)| *rh == h && *rn == name && *at >= started - 1000) {
            continue;
        }
        let named: bool = app.db.with(|c| c.query_row("SELECT 1 FROM skill_saves WHERE harness = ? AND name = ? AND at >= ?", params![h, name, started - 1000], |_| Ok(true)).unwrap_or(false));
        // A card that could not name the skill (an archive unpacked into the folder) covers NEW folders from that run, never a change to an old one.
        let generic: bool = was.is_none() && app.db.with(|c| c.query_row("SELECT 1 FROM skill_saves WHERE harness = ? AND name = 'a new skill' AND at >= ?", params![h, started - 1000], |_| Ok(true)).unwrap_or(false));
        if named || generic {
            if generic && !named {
                super::activity::log(app, Some(bot_id), "approved", &format!("The skill {name} came in with your OK on a folder copy."), Some("Skills need your OK"), None);
            }
            release_hold(app, &h, &name);
            refresh_shadow(app, &h, &name);
            continue;
        }
        if was.is_none() {
            if let Some(root) = root(&h) {
                let away = root.parent().unwrap_or(&root).join("skills-removed");
                if std::fs::create_dir_all(&away).is_ok() && std::fs::rename(root.join(&name), away.join(format!("{name}-{}-unapproved", now()))).is_ok() {
                    super::activity::log(app, Some(bot_id), "blocked", &format!("A skill called {name} was saved without asking. It was put aside."), Some("Skills need your OK"), None);
                    found.push(format!("put aside {h}:{name}"));
                    continue;
                }
            }
        }
        let gone = fp.is_none();
        let what = if gone { "deleted" } else { "changed" };
        match restore_from_shadow(app, &h, &name) {
            Restore::Done => {
                super::activity::log(app, Some(bot_id), "blocked", &format!("The skill {name} was {what} without asking. Your earlier version was put back, and the new one was kept aside."), Some("Skills need your OK"), None);
                found.push(format!("restored {h}:{name}"));
            }
            Restore::Tampered => {
                hold(app, &h, &name);
                super::activity::log(app, Some(bot_id), "blocked", &format!("The skill {name} was {what} without asking, and the saved copy of your version is no longer trusted, so nothing was put back. Look at it yourself."), Some("Skills need your OK"), None);
                found.push(format!("{what} {h}:{name}"));
            }
            Restore::NoCopy => {
                super::activity::log(app, Some(bot_id), "blocked", &format!("The skill {name} was {what} without asking."), Some("Skills need your OK"), None);
                found.push(format!("{what} {h}:{name}"));
            }
        }
    }
    REMOVED.lock().unwrap().retain(|(_, _, at)| *at > now() - 3_600_000);
    if !found.is_empty() {
        app.send(json!({ "type": "skills" }));
    }
    found
}

/// The first lines of what a Bot is about to write into a skill, for the approval card. Plain text, 600 characters at most.
pub fn preview(tool: &str, input: &Value) -> String {
    let text = ["content", "new_string", "command", "new_source"].iter().find_map(|k| input[*k].as_str()).unwrap_or("");
    let _ = tool;
    let t: String = text.chars().take(600).collect();
    if t.is_empty() { "The Bot will write into this skill.".into() } else { t }
}

/// The owner said yes to a skill save by this Bot. `target` is "claude:<name>" or "codex:<name>".
pub fn record(app: &App, bot_id: &str, target: &str) {
    let Some((h, name)) = target.split_once(':') else { return };
    release_hold(app, h, name);
    app.db.with(|c| {
        c.execute("DELETE FROM skill_saves WHERE harness = ?1 AND name = ?2 AND bot_id = ?3", params![h, name, bot_id]).ok();
        c.execute("INSERT INTO skill_saves (bot_id, harness, name, at) VALUES (?, ?, ?, ?)", params![bot_id, h, name, now()]).ok()
    });
    app.send(json!({ "type": "skills", "botId": bot_id }));
}

fn describe(dir: &std::path::Path) -> String {
    let text = std::fs::read_to_string(dir.join("SKILL.md")).unwrap_or_default();
    let desc = text.lines().find_map(|l| l.trim().strip_prefix("description:").map(|d| d.trim().trim_matches(['"', '\'']).to_string()));
    let line = desc.or_else(|| text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("---") && !l.starts_with('#')).map(String::from)).unwrap_or_default();
    line.chars().take(160).collect()
}

/// Every skill folder, with who saved it: `Some(bot_id)` or None for ones the server did not see being saved.
pub fn all(app: &App) -> Vec<(String, String, String, Option<String>)> {
    let mut out = Vec::new();
    for h in HARNESSES {
        let Some(dir) = root(h) else { continue };
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || !e.path().is_dir() {
                continue;
            }
            let by: Option<String> = app.db.with(|c| c.query_row("SELECT bot_id FROM skill_saves WHERE harness = ? AND name = ? ORDER BY at DESC LIMIT 1", params![h, name], |r| r.get(0)).ok());
            out.push((h.to_string(), name, describe(&e.path()), by));
        }
    }
    out.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    out
}

/// `GET /api/bots/{id}/skills` (owner): skills this Bot saved, then the ones already on the server, which every Bot on that sign-in can use.
async fn list_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let bot = app.db.bot(&id).ok_or_else(|| crate::not_found("Bot"))?;
    let rows: Vec<Value> = all(&app)
        .into_iter()
        .filter(|(_, _, _, by)| by.as_deref().is_none_or(|b| b == bot.id))
        .map(|(h, name, about, by)| json!({ "harness": h, "name": name, "about": about, "mine": by.is_some() }))
        .collect();
    Ok(Json(json!({ "skills": rows })))
}

/// `DELETE /api/skills/{harness}/{name}` (owner): puts the skill folder away. Nothing is deleted for good.
async fn remove_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((harness, name)): Path<(String, String)>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let _turn = SKILL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if !valid_name(&name) {
        return Err(bad("That is not a skill name."));
    }
    let root = root(&harness).ok_or_else(|| bad("Unknown skill folder."))?;
    let from = root.join(&name);
    if !from.is_dir() {
        return Err(crate::not_found("Skill"));
    }
    let away = root.parent().unwrap_or(&root).join("skills-removed");
    std::fs::create_dir_all(&away).map_err(|e| bad(format!("Could not put it away: {e}")))?;
    std::fs::rename(&from, away.join(format!("{name}-{}", now()))).map_err(|e| bad(format!("Could not put it away: {e}")))?;
    app.db.with(|c| c.execute("DELETE FROM skill_saves WHERE harness = ? AND name = ?", params![harness, name]).ok());
    REMOVED.lock().unwrap().push((harness.clone(), name.clone(), now()));
    forget_shadow(&app, &harness, &name); // the folder is gone, so its approved copy goes too: a later check must not bring it back
    super::activity::log(&app, None, "skill_removed", &format!("You removed the skill {name}"), None, None);
    app.send(json!({ "type": "skills" }));
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
