//! Archive notes by score (brain leftover N3). Plan: plans/2026-11-19-persistent-memory.md, sections 6 and 13.4.
//!
//! A note that no Bot has used for a long time is OFFERED for the Archive: the server works out a usefulness score from the
//! memory cards the note made (importance, how often a Bot was handed them, how long ago) and shows the low ones as a
//! suggestion. Nothing moves until the owner accepts, and nothing is ever deleted: the note moves to `Archive/<same path>`,
//! stays readable, searchable by name and in the download, makes no cards (so recall never offers it), and can be put back
//! from the Archive list.
//!
//! Score of one card: `(importance + 2 * ln(1 + times used)) * 0.5 ^ (idle days / 60)`. This is the plan's "importance plus
//! use, minus age since last use (half-life 60 days)". The score of a note is its best card (a note is useful if any part of
//! it is). A note with no cards counts as importance 2. A note is suggested only when its score is under 1.0 AND it has been idle
//! 90 days (idle = days since the note was written or one of its cards was last handed to a Bot). Never suggested: pinned
//! notes, Home, Daily notes, a dream's note, notes another note links to, notes already in the Archive, and notes the owner
//! chose to keep (they are not suggested again for 180 days).

use super::{notes, user_only, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashSet;

pub struct F;

const LOW_SCORE: f64 = 1.0;
const MIN_IDLE_DAYS: i64 = 90;
const HALF_LIFE_DAYS: f64 = 60.0;
const KEEP_DAYS: i64 = 180;
const MAX_SUGGESTIONS: usize = 200;
const DAY_MS: i64 = 86_400_000;

impl Feature for F {
    fn name(&self) -> &'static str {
        "notes_archive"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch("CREATE TABLE IF NOT EXISTS archive_kept (path TEXT PRIMARY KEY, at INTEGER NOT NULL);").unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vault/archive/suggestions", get(suggestions_route))
            .route("/vault/archive", post(archive_route))
            .route("/vault/archive/keep", post(keep_route))
            .route("/vault/archived", get(archived_route))
            .route("/vault/restore", post(restore_route))
    }
}

// ---------------------------------------------------------------- the score

/// One card of a note: (importance 1 to 5, times handed to a Bot, last handed at in ms).
pub type CardUse = (i64, i64, Option<i64>);

/// The usefulness score of a note and how many days it has been idle. Pure, so it is easy to test.
pub fn note_score(cards: &[CardUse], written_ms: i64, now_ms: i64) -> (f64, i64) {
    let last_used = cards.iter().filter_map(|c| c.2).max().unwrap_or(0);
    let idle_days = ((now_ms - written_ms.max(last_used)).max(0)) / DAY_MS;
    let decay = 0.5f64.powf(idle_days as f64 / HALF_LIFE_DAYS);
    let best = if cards.is_empty() {
        2.0
    } else {
        cards.iter().map(|(imp, uses, _)| *imp as f64 + 2.0 * ((1 + *uses).max(1) as f64).ln()).fold(0.0, f64::max)
    };
    (best * decay, idle_days)
}

/// When the note was last written: its `updated` line, else the file's own time.
fn written_at(fm: &[String], file_ms: i64) -> i64 {
    notes::front_get(fm, "updated")
        .and_then(|u| chrono::DateTime::parse_from_rfc3339(&u).ok())
        .map(|d| d.timestamp_millis())
        .unwrap_or(file_ms)
}

/// The names other notes link to, in the forms a link can take (`[[A/B/C]]`, `[[C]]`, `[[B/C|label]]`).
fn link_targets(texts: impl Iterator<Item = String>) -> HashSet<String> {
    let mut out = HashSet::new();
    for t in texts {
        let mut rest = t.as_str();
        while let Some(i) = rest.find("[[") {
            rest = &rest[i + 2..];
            let Some(j) = rest.find("]]") else { break };
            let inner = &rest[..j];
            if inner.len() < 200 && !inner.contains('\n') {
                let name = inner.split('|').next().unwrap_or("").trim().trim_end_matches(".md").to_lowercase();
                if !name.is_empty() {
                    out.insert(name);
                }
            }
            rest = &rest[j + 2..];
        }
    }
    out
}

fn is_linked(rel: &str, targets: &HashSet<String>) -> bool {
    let low = rel.trim_end_matches(".md").to_lowercase();
    let parts: Vec<&str> = low.split('/').collect();
    (0..parts.len()).any(|i| targets.contains(&parts[i..].join("/")))
}

pub struct Suggestion {
    pub path: String,
    pub score: f64,
    pub idle_days: i64,
}

/// The notes to offer for the Archive, lowest score first.
pub fn suggestions(app: &App) -> Vec<Suggestion> {
    let now_ms = now();
    let root = notes::vault_dir(app);
    let kept: HashSet<String> = app.db.with(|c| {
        c.prepare("SELECT path FROM archive_kept WHERE at > ?")
            .and_then(|mut s| s.query_map([now_ms - KEEP_DAYS * DAY_MS], |r| r.get::<_, String>(0))?.collect())
            .unwrap_or_default()
    });
    struct N {
        rel: String,
        fm: Vec<String>,
        file_ms: i64,
    }
    let mut all: Vec<N> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for (rel, p) in notes::walk(&root) {
        if rel.starts_with("Archive/") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&p) else { continue };
        let (fm, _) = notes::split_front(&text);
        let file_ms = std::fs::metadata(&p).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
        if notes::front_get(&fm, "kind").as_deref() != Some("index") {
            texts.push(text);
        }
        all.push(N { rel, fm, file_ms });
    }
    let targets = link_targets(texts.into_iter());
    let mut out = Vec::new();
    for n in all {
        if !n.rel.contains('/') || n.rel.starts_with("Daily/") || kept.contains(&n.rel) {
            continue;
        }
        let kind = notes::front_get(&n.fm, "kind").unwrap_or_default();
        let status = notes::front_get(&n.fm, "status").unwrap_or_default().to_lowercase();
        if kind == "index" || kind == "digest" || status == "thinking" || status == "archived" || notes::front_get(&n.fm, "pinned").as_deref() == Some("true") || is_linked(&n.rel, &targets) {
            continue;
        }
        let cards: Vec<CardUse> = app.db.with(|c| {
            let ids = notes::note_cards(c, &n.rel);
            ids.iter()
                .filter_map(|(id, _)| c.query_row("SELECT importance, use_count, last_used_at FROM mem_cards WHERE id = ?", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<i64>>(2)?))).ok())
                .collect()
        });
        let (score, idle_days) = note_score(&cards, written_at(&n.fm, n.file_ms), now_ms);
        if score < LOW_SCORE && idle_days >= MIN_IDLE_DAYS {
            out.push(Suggestion { path: n.rel, score, idle_days });
        }
    }
    out.sort_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal).then(b.idle_days.cmp(&a.idle_days)).then(a.path.cmp(&b.path)));
    out.truncate(MAX_SUGGESTIONS);
    out
}

// ---------------------------------------------------------------- move and restore

fn drop_lines(fm: &mut Vec<String>, keys: &[&str]) {
    fm.retain(|l| !keys.iter().any(|k| l.starts_with(&format!("{k}: "))));
}

/// Moves one note to `Archive/<same path>`. Nothing is deleted: the text is written to the new place first, then the old file goes.
/// The note's memory cards go (an archived note is never recalled). Returns the new path.
pub fn archive_one(app: &App, rel: &str) -> Result<String, String> {
    let rel = notes::owner_rel(rel).ok_or("That is not a note path inside the vault.")?;
    if rel.starts_with("Archive/") {
        return Err("That note is already in the Archive.".into());
    }
    if !rel.contains('/') {
        return Err("Home is written by the server and stays where it is.".into());
    }
    let from = notes::real_path(app, &rel).map_err(|_| "That is not a note path inside the vault.".to_string())?;
    let g = notes::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let text = std::fs::read_to_string(&from).map_err(|_| "That note could not be read, so it was left where it is.".to_string())?;
    let (mut fm, body) = notes::split_front(&text);
    if let Some(prev) = notes::front_get(&fm, "status") {
        notes::front_set(&mut fm, "archived_from_status", &prev);
    }
    notes::front_set(&mut fm, "status", "archived");
    notes::front_set(&mut fm, "archived_at", &notes::iso_now(app));
    // What the cards had earned (importance, how often a Bot was handed them) goes with the note, so a restore does not start from zero.
    let earned: Vec<String> = app.db.with(|c| {
        notes::note_cards(c, &rel)
            .into_iter()
            .filter_map(|(id, h)| c.query_row("SELECT importance, use_count, COALESCE(last_used_at, 0) FROM mem_cards WHERE id = ?", [id], |r| Ok(format!("{}:{}:{}:{}", &h[..h.len().min(16)], r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?))).ok())
            .collect()
    });
    if !earned.is_empty() {
        notes::front_set(&mut fm, "archived_cards", &earned.join(","));
    }
    let mut dest = format!("Archive/{rel}");
    let mut n = 1;
    while notes::real_path(app, &dest).map(|p| p.exists()).unwrap_or(true) {
        n += 1;
        if n > 50 {
            return Err("The Archive already holds too many notes with that name.".into());
        }
        let stem = rel.trim_end_matches(".md");
        dest = format!("Archive/{stem} ({n}).md");
    }
    let to = notes::real_path(app, &dest).map_err(|_| "That is not a note path inside the vault.".to_string())?;
    notes::write_atomic(&to, &notes::join_note(&fm, &body)).map_err(|e| format!("Could not write the archived note: {e}"))?;
    std::fs::remove_file(&from).map_err(|e| format!("The note was copied to the Archive but the old one could not be removed: {e}"))?;
    app.db.with(|c| notes::drop_cards(c, &rel));
    drop(g);
    Ok(dest)
}

/// Puts an archived note back where it came from. Never overwrites: if a note is already there, the restore is refused.
pub fn restore_one(app: &App, rel: &str) -> Result<String, String> {
    let rel = notes::owner_rel(rel).ok_or("That is not a note path inside the vault.")?;
    let Some(dest) = rel.strip_prefix("Archive/").map(str::to_string) else { return Err("That note is not in the Archive.".into()) };
    if !dest.contains('/') {
        return Err("This note has no folder to go back to. Open it and copy what you need.".into());
    }
    let from = notes::real_path(app, &rel).map_err(|_| "That is not a note path inside the vault.".to_string())?;
    let to = notes::real_path(app, &dest).map_err(|_| "That is not a note path inside the vault.".to_string())?;
    let g = notes::LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if to.exists() {
        return Err(format!("There is already a note at {dest}. Open it or rename it first, then restore this one."));
    }
    let text = std::fs::read_to_string(&from).map_err(|_| "That note could not be read.".to_string())?;
    let (mut fm, body) = notes::split_front(&text);
    match notes::front_get(&fm, "archived_from_status") {
        Some(prev) => notes::front_set(&mut fm, "status", &prev),
        None => drop_lines(&mut fm, &["status"]),
    }
    let earned = notes::front_get(&fm, "archived_cards").unwrap_or_default();
    drop_lines(&mut fm, &["archived_from_status", "archived_at", "archived_cards"]);
    let content = if fm.is_empty() { body.trim_start_matches('\n').to_string() } else { notes::join_note(&fm, &body) };
    notes::write_atomic(&to, &content).map_err(|e| format!("Could not write the note: {e}"))?;
    std::fs::remove_file(&from).map_err(|e| format!("The note was restored but the Archive copy could not be removed: {e}"))?;
    drop(g);
    notes::index_rel(app, &dest, &content);
    app.db.with(|c| {
        for line in earned.split(',').filter(|l| !l.is_empty()) {
            let f: Vec<&str> = line.split(':').collect();
            let [h, imp, uses, last] = f[..] else { continue };
            let (Ok(imp), Ok(uses), Ok(last)) = (imp.parse::<i64>(), uses.parse::<i64>(), last.parse::<i64>()) else { continue };
            for (id, hash) in notes::note_cards(c, &dest) {
                if hash.starts_with(h) {
                    let _ = c.execute("UPDATE mem_cards SET importance = ?, use_count = ?, last_used_at = ? WHERE id = ?", params![imp, uses, if last > 0 { Some(last) } else { None }, id]);
                }
            }
        }
    });
    Ok(dest)
}

// ---------------------------------------------------------------- routes

fn paths_of(v: &Value) -> Result<Vec<String>, ApiError> {
    let list: Vec<String> = v["paths"].as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(str::to_string)).collect()).unwrap_or_default();
    if list.is_empty() {
        return Err(bad("Pick at least one note."));
    }
    if list.len() > 500 {
        return Err(bad("That is too many at once. Do 500 at a time."));
    }
    Ok(list)
}

async fn suggestions_route(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let list = tokio::task::spawn_blocking(move || suggestions(&app)).await.unwrap_or_default();
    let notes: Vec<Value> = list.iter().map(|s| json!({ "path": s.path, "score": (s.score * 100.0).round() / 100.0, "idleDays": s.idle_days })).collect();
    Ok(Json(json!({ "notes": notes })))
}

async fn archive_route(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let paths = paths_of(&v)?;
    let a = app.clone();
    let (moved, failed): (Vec<String>, Vec<Value>) = tokio::task::spawn_blocking(move || {
        let (mut moved, mut failed) = (Vec::new(), Vec::new());
        for p in paths {
            match archive_one(&a, &p) {
                Ok(d) => moved.push(d),
                Err(e) => failed.push(json!({ "path": p, "why": e })),
            }
        }
        (moved, failed)
    })
    .await
    .unwrap_or_default();
    if !moved.is_empty() {
        notes::rebuild_home(&app);
        app.send(json!({ "type": "notes" }));
    }
    Ok(Json(json!({ "moved": moved.len(), "to": moved, "failed": failed })))
}

async fn keep_route(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let paths = paths_of(&v)?;
    app.db.with(|c| {
        for p in &paths {
            if let Some(p) = notes::owner_rel(p) {
                let _ = c.execute("INSERT INTO archive_kept (path, at) VALUES (?, ?) ON CONFLICT(path) DO UPDATE SET at = excluded.at", params![p, now()]);
            }
        }
    });
    Ok(Json(json!({ "kept": paths.len() })))
}

async fn archived_route(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let root = notes::vault_dir(&app).join("Archive");
    let mut out: Vec<Value> = Vec::new();
    for (rel, p) in notes::walk(&root) {
        let full = format!("Archive/{rel}");
        let text = std::fs::read_to_string(&p).unwrap_or_default();
        let (fm, _) = notes::split_front(&text);
        let at = notes::front_get(&fm, "archived_at");
        out.push(json!({ "path": full, "from": rel, "archivedAt": at, "size": text.len() }));
    }
    out.sort_by(|a, b| b["archivedAt"].as_str().unwrap_or("").cmp(a["archivedAt"].as_str().unwrap_or("")).then(a["path"].as_str().cmp(&b["path"].as_str())));
    out.truncate(1000);
    Ok(Json(json!({ "notes": out })))
}

async fn restore_route(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let path = v["path"].as_str().unwrap_or("").to_string();
    let a = app.clone();
    let r = tokio::task::spawn_blocking(move || restore_one(&a, &path)).await.map_err(|_| bad("That did not work."))?;
    match r {
        Ok(to) => {
            notes::rebuild_home(&app);
            app.send(json!({ "type": "notes" }));
            Ok(Json(json!({ "restored": to })))
        }
        Err(e) => Err(bad(e)),
    }
}

#[cfg(test)]
#[path = "notes_archive_tests.rs"]
mod notes_archive_tests;
