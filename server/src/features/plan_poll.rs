//! The 5-minute plan check: keeps each plan's 5-hour and weekly readings fresh between Bot runs.
//!
//! Only sources the CLIs themselves provide, read the way the CLI reports them (policy: the owner's own
//! plan, the unmodified binary, no token proxying, no private endpoints):
//!
//! - Codex (ChatGPT plan): every model call appends a `token_count` event to the CLI's own session log
//!   (`~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`) with the plan's `rate_limits`: `primary` and `secondary`, each
//!   `{ used_percent, window_minutes, resets_at }`. Reading it costs nothing. A window is told by its length
//!   (300 minutes = 5 hours, 10080 = week), never by its slot: a plan with no 5-hour window sends one window only.
//!   Not seen live by us; the shape comes from OpenAI's issue tracker and community readers, so it is read defensively.
//! - Claude (Claude plan): Claude Code reports `rate_limit_event` only while it runs. A run of any Bot already
//!   refreshes it (see `limits`). When no run has refreshed it for 5 minutes, one tiny `claude -p` check asks Claude
//!   Code for a reading (one short message on the small model; the same call a Bot would make). The owner can turn it
//!   off with the setting `plan_check` = "off". It never runs while a Claude Bot is working. Checked live (Nov 23 2026, Claude
//!   Code 2.1.330, plan sign-in): the exact command below prints `init` with `apiKeySource` "none" and a `rate_limit_event`
//!   with both windows, with no tools and no hooks.
//!
//! Readings land in `limits`' `account_limits` table, so every screen and the Bots read one place.
//! Between readings the app says how old a reading is and that a reset window is an estimate.
//!
//! Tables: `plan_checks` (one row per harness: when the check last ran and how it went).

use super::{limits, settings, user_only, AppState, Caller, Feature};
use crate::db::{now, Bot};
use crate::runner::App;
use crate::ApiError;
use axum::extract::State;
use axum::routing::post;
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub struct F;

/// How often the check looks, and how old a reading may be before the check refreshes it.
const EVERY: Duration = Duration::from_secs(300);
const FRESH_MS: i64 = 270_000;
/// How much of the end of a session log to read (the newest events are last).
const TAIL: u64 = 786_432;
/// How many of the most recently written session logs to look into, and how many day folders to search.
const FILES: usize = 6;
const DAYS: usize = 14;

impl Feature for F {
    fn name(&self) -> &'static str {
        "plan_poll"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch("CREATE TABLE IF NOT EXISTS plan_checks (harness TEXT PRIMARY KEY, checked_at INTEGER NOT NULL, ok INTEGER NOT NULL, note TEXT NOT NULL DEFAULT '')").unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/limits/check", post(check_api))
    }

    fn on_start(&self, app: &Arc<App>) {
        let weak = Arc::downgrade(app);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(20)).await;
            loop {
                let Some(app) = weak.upgrade() else { return };
                check_all(&app, Mode::Background).await;
                drop(app);
                tokio::time::sleep(EVERY).await;
            }
        });
    }

    /// Every Bot knows how much of each plan is used, so it can pace big jobs before a limit.
    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        // The owner's plan usage is the owner's: a team seat's run is told nothing about it.
        if app.is_seat_run(&bot.id) {
            return None;
        }
        // A Bot paid by an API key does not draw on a plan: it is told nothing about one.
        if crate::providers::of(bot.provider.as_deref(), &bot.harness).is_some_and(|p| p.uses_key()) {
            return None;
        }
        let accounts = limits::limits(app)["accounts"].as_array().cloned().unwrap_or_default();
        let now_ms = now();
        let mut lines = Vec::new();
        for a in accounts.iter().filter(|a| a["billing"] == "subscription" && a["harness"].as_str() == Some(bot.harness.as_str())) {
            let name = match a["harness"].as_str() {
                Some("codex") => "ChatGPT plan (Codex)",
                Some("agy") => "Gemini / Antigravity plan",
                _ => "Claude plan",
            };
            let mut parts = Vec::new();
            for w in a["windows"].as_array().into_iter().flatten() {
                let label = if w["key"] == "five_hour" { "5-hour window" } else { "weekly window" };
                match (w["used"].as_f64(), w["resetsAt"].as_i64()) {
                    (Some(_), Some(r)) if r < now_ms => parts.push(format!("{label}: has reset since the last reading (about 0% used now, an estimate)")),
                    (Some(u), r) => parts.push(format!("{label}: {}% used{}", (u * 100.0).round(), r.map(|r| format!(", resets in {}", span(r - now_ms))).unwrap_or_default())),
                    _ => {}
                }
            }
            let acct = a["account"].as_str().unwrap_or("");
            for key in ["five_hour", "seven_day"] {
                if let Some(p) = super::plan_pace::pace(app, acct, key) {
                    parts.push(super::plan_pace::pace_words(app, key, &p));
                }
            }
            if a["harness"] == "codex" && !a["windows"].as_array().into_iter().flatten().any(|w| w["key"] == "five_hour" && w["used"].is_number()) && !parts.is_empty() {
                parts.insert(0, "no 5-hour window reported".to_string());
            }
            if parts.is_empty() {
                continue;
            }
            let age = a["readAt"].as_i64().map(|t| format!(" (read {} ago)", span(now_ms - t))).unwrap_or_default();
            lines.push(format!("- {name}{age}: {}", parts.join("; ")));
        }
        if lines.is_empty() {
            return None;
        }
        Some(format!(
            "## Plan usage\nHow much of the owner's AI plans is used right now. A reading is only as new as its age; a figure after a reset is an estimate.\n{}\nIf a window is above 85% used, or is projected to run out before it resets, do the most important work first, avoid long or parallel runs, and when you reply to the owner say plainly when it will run out and what you will finish first. Never try to get around a limit.\n",
            lines.join("\n")
        ))
    }
}

/// "2h 10m" or "35m".
fn span(ms: i64) -> String {
    let m = (ms.max(0) / 60_000) as u64;
    if m >= 60 { format!("{}h {:02}m", m / 60, m % 60) } else { format!("{m}m") }
}

/// Why a check is being made. A page opening asks for more than the background loop, but never for a Claude check
/// more often than every 15 minutes: a check starts a 5-hour window of its own.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Background,
    Page,
}
/// A page may ask for a Claude check once the reading is older than this.
const PAGE_MS: i64 = 15 * 60_000;

/// Asking by hand (a page opening, a button) at most this often.
const MANUAL_MS: i64 = 60_000;
static LAST_MANUAL: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// True for exactly one caller per `gap_ms`: two pages asking at once cannot both go.
fn claim(last: &std::sync::atomic::AtomicI64, gap_ms: i64) -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    let t = now();
    let prev = last.load(SeqCst);
    t - prev >= gap_ms && last.compare_exchange(prev, t, SeqCst, SeqCst).is_ok()
}

/// `POST /api/limits/check`: a page asks for a fresh reading. The check runs in the background and tells the page when it is
/// done (the `limits` event); the answer is what is stored now. Asked again within a minute, it does nothing new.
async fn check_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    if claim(&LAST_MANUAL, MANUAL_MS) {
        let a = app.clone();
        tokio::spawn(async move { check_all(&a, Mode::Page).await });
    }
    Ok(Json(limits::limits(&app)))
}

fn record(app: &App, harness: &str, ok: bool, note: &str) {
    app.db.with(|c| {
        c.execute(
            "INSERT INTO plan_checks (harness, checked_at, ok, note) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(harness) DO UPDATE SET checked_at = ?2, ok = ?3, note = ?4",
            params![harness, now(), ok as i64, note],
        )
        .ok()
    });
}

/// When each harness was last checked and how it went, for `GET /api/limits`.
pub fn checks(app: &App) -> Value {
    app.db.with(|c| {
        let rows: Vec<Value> = c
            .prepare("SELECT harness, checked_at, ok, note FROM plan_checks ORDER BY harness")
            .and_then(|mut s| s.query_map([], |r| Ok(json!({ "harness": r.get::<_, String>(0)?, "checkedAt": r.get::<_, i64>(1)?, "ok": r.get::<_, i64>(2)? == 1, "note": r.get::<_, String>(3)? }))).map(|m| m.flatten().collect()))
            .unwrap_or_default();
        Value::Array(rows)
    })
}

async fn check_all(app: &Arc<App>, mode: Mode) {
    codex_check(app).await;
    agy_check(app).await;
    claude_check(app, mode).await;
    // After fresh readings: the point-person Bot may give one heads-up (the dial decides).
    let a = app.clone();
    let _ = tokio::task::spawn_blocking(move || super::plan_pace::heads_up(&a)).await;
}

/// ChatGPT: ask Codex itself for the account's limits (live, covers use on every device), else read its session logs.
static LAST_CODEX: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
/// After a failed live ChatGPT check (signed out, on a key), look again only this often; the session log still answers meanwhile.
const CODEX_BACKOFF_MS: i64 = 30 * 60_000;

async fn codex_check(app: &Arc<App>) {
    // Pages asking while a reading is old must not start Codex over and over.
    if !claim(&LAST_CODEX, 90_000) {
        return;
    }
    let failed_at: Option<i64> = app.db.with(|c| c.query_row("SELECT checked_at FROM plan_checks WHERE harness = 'codex' AND ok = 0", [], |r| r.get(0)).ok());
    let backing_off = failed_at.is_some_and(|t| now() - t < CODEX_BACKOFF_MS);
    let live = if backing_off {
        Err(String::new())
    } else if have_bin("codex") {
        codex_live().await
    } else {
        Err("Codex is not installed here".to_string())
    };
    match live {
        Ok(info) => {
            limits::store_reading(app, "codex", "subscription", &info, now());
            app.send(json!({ "type": "limits" }));
            record(app, "codex", true, "live");
        }
        Err(why) => {
            let a = app.clone();
            match tokio::task::spawn_blocking(move || codex_reading(&codex_sessions_dir())).await {
                Ok(Some((info, at))) => {
                    if limits::read_at(&a, "codex", "subscription").is_none_or(|t| at > t) {
                        limits::store_reading(&a, "codex", "subscription", &info, at);
                        a.send(json!({ "type": "limits" }));
                    }
                    // The log answered; the live check's failure stays on record so the backoff holds.
                    if !backing_off {
                        record(&a, "codex", false, &why);
                    }
                }
                _ if !backing_off => record(&a, "codex", false, &why),
                _ => {}
            }
        }
    }
}

/// Antigravity / Gemini: ask `agy usage --json` for the account's live 5h and weekly limits.
static LAST_AGY: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
const AGY_BACKOFF_MS: i64 = 30 * 60_000;

async fn agy_check(app: &Arc<App>) {
    if !claim(&LAST_AGY, 90_000) {
        return;
    }
    let failed_at: Option<i64> = app.db.with(|c| c.query_row("SELECT checked_at FROM plan_checks WHERE harness = 'agy' AND ok = 0", [], |r| r.get(0)).ok());
    if failed_at.is_some_and(|t| now() - t < AGY_BACKOFF_MS) {
        return;
    }
    if !have_bin("agy") {
        return;
    }
    match agy_live().await {
        Ok(info) => {
            limits::store_reading(app, "agy", "subscription", &info, now());
            app.send(json!({ "type": "limits" }));
            record(app, "agy", true, "live");
        }
        Err(why) => record(app, "agy", false, &why),
    }
}

async fn agy_live() -> Result<Value, String> {
    let mut cmd = tokio::process::Command::new("agy");
    crate::adapters::strip_env(&mut cmd);
    let fut = cmd.args(["usage", "--json"]).stdin(std::process::Stdio::null()).output();
    let out = tokio::time::timeout(Duration::from_secs(20), fut)
        .await
        .map_err(|_| "Antigravity quota check timed out".to_string())?
        .map_err(|e| format!("Couldn't start agy: {e}"))?;
    if !out.status.success() {
        return Err("Antigravity is not signed in".to_string());
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let v: Value = serde_json::from_str(raw.trim()).map_err(|_| "Antigravity sent unreadable quota data".to_string())?;
    parse_agy_limits(&v).ok_or_else(|| "Antigravity sent no Gemini plan limits".to_string())
}

pub fn parse_agy_limits(v: &Value) -> Option<Value> {
    let groups = v["command"]["data"]["groups"].as_array()?;
    let gemini = groups
        .iter()
        .find(|g| g["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case("Gemini Models")))
        .or_else(|| groups.iter().find(|g| g["buckets"].as_array().is_some_and(|bs| bs.iter().any(|b| b["id"].as_str().is_some_and(|id| id.starts_with("gemini-"))))));
    let buckets = gemini?["buckets"].as_array()?;
    let mut windows = serde_json::Map::new();
    for b in buckets {
        let Some(rem) = b["remaining_fraction"].as_f64().filter(|x| x.is_finite()) else { continue };
        let key = match b["window"].as_str() {
            Some("5h") => "five_hour",
            Some("weekly") => "seven_day",
            _ => continue,
        };
        let used = (1.0 - rem).clamp(0.0, 1.0);
        let resets = b["reset_time"]
            .as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.timestamp());
        let status = if used >= 1.0 { "rejected" } else { "allowed" };
        windows.entry(key).or_insert_with(|| json!({ "utilization": used, "resetsAt": resets, "status": status }));
    }
    if windows.is_empty() {
        return None;
    }
    let status = if windows.values().any(|w| w["status"] == "rejected") { "rejected" } else { "allowed" };
    Some(json!({ "status": status, "unifiedWindows": windows, "source": "agy" }))
}

/// Is this program on the PATH? Asked once per 10 minutes at most (a shell is started to ask).
fn have_bin(name: &str) -> bool {
    use std::sync::Mutex;
    static CACHE: Mutex<Vec<(String, i64, bool)>> = Mutex::new(Vec::new());
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, at, yes)) = c.iter().find(|(n, ..)| n == name)
        && now() - at < 600_000
    {
        return *yes;
    }
    let yes = std::process::Command::new("sh").args(["-c", &format!("command -v {name}")]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    c.retain(|(n, ..)| n != name);
    c.push((name.to_string(), now(), yes));
    yes
}

// ---- Codex: the CLI's own session logs ----------------------------------------------------------------

fn codex_sessions_dir() -> PathBuf {
    let home = std::env::var("CODEX_HOME").ok().filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".codex"));
    home.join("sessions")
}

/// The most recently written session logs, newest first: sessions/YYYY/MM/DD/rollout-*.jsonl. A resumed session keeps writing to
/// its first file, in its first day's folder, so the newest folders are searched and the files are ordered by when they were written.
fn newest_rollouts(dir: &Path, n: usize) -> Vec<PathBuf> {
    fn sorted(p: &Path) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        v.sort();
        v.reverse();
        v
    }
    let mut days: Vec<PathBuf> = Vec::new();
    'all: for y in sorted(dir) {
        for m in sorted(&y) {
            for d in sorted(&m) {
                days.push(d);
                if days.len() >= DAYS {
                    break 'all;
                }
            }
        }
    }
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for d in days {
        for f in sorted(&d) {
            if f.file_name().and_then(|s| s.to_str()).is_some_and(|s| s.starts_with("rollout-") && s.ends_with(".jsonl"))
                && let Ok(t) = std::fs::metadata(&f).and_then(|m| m.modified())
            {
                files.push((t, f));
            }
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().take(n).map(|x| x.1).collect()
}

/// The end of a file as text, from a line boundary.
fn tail(p: &Path, bytes: u64) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(p).ok()?;
    let len = f.metadata().ok()?.len();
    let start = len.saturating_sub(bytes);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let s = String::from_utf8_lossy(&buf).into_owned();
    Some(if start > 0 { s.split_once('\n').map(|x| x.1.to_string()).unwrap_or_default() } else { s })
}

/// The newest reading in the Codex session logs: (a reading in the same shape Claude's comes in, when it was written in ms).
pub fn codex_reading(dir: &Path) -> Option<(Value, i64)> {
    let mut best: Option<(Value, i64)> = None;
    for f in newest_rollouts(dir, FILES) {
        let Some(text) = tail(&f, TAIL) else { continue };
        if let Some(found) = last_reading_in(&text)
            && best.as_ref().is_none_or(|b| found.1 > b.1)
        {
            best = Some(found);
        }
    }
    best
}

/// The last `token_count` event with rate limits in a piece of a session log.
pub fn last_reading_in(text: &str) -> Option<(Value, i64)> {
    for line in text.lines().rev() {
        if !line.contains("rate_limits") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let p = &v["payload"];
        if p["type"].as_str() != Some("token_count") {
            continue;
        }
        let Some(info) = parse_codex_limits(&p["rate_limits"]) else { continue };
        // No usable time: skip the line, never stamp an old reading as new.
        let Some(at) = v["timestamp"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.timestamp_millis()) else { continue };
        return Some((info, at));
    }
    None
}

/// Codex's `rate_limits` object as a reading in Claude's shape: `unifiedWindows.five_hour` / `seven_day` with
/// `utilization` 0..1. A window is told by its length. Anything else is dropped; null when no window is understood
/// (an API-key login sends none).
pub fn parse_codex_limits(rl: &Value) -> Option<Value> {
    if !rl.is_object() {
        return None;
    }
    // Codex also has separate limits for some models (their own `limit_id`): only the main one is the plan's.
    if rl["limit_id"].as_str().or(rl["limitId"].as_str()).is_some_and(|id| id != "codex") {
        return None;
    }
    let num = |w: &Value, a: &str, b: &str| w[a].as_f64().or(w[b].as_f64()).filter(|x| x.is_finite());
    let mut windows = serde_json::Map::new();
    for slot in ["primary", "secondary"] {
        let w = &rl[slot];
        let Some(used) = num(w, "used_percent", "usedPercent").filter(|u| *u >= 0.0 && *u <= 1000.0) else { continue };
        let Some(mins) = num(w, "window_minutes", "windowDurationMins").filter(|m| *m > 0.0) else { continue };
        let key = if (295.0..=305.0).contains(&mins) {
            "five_hour"
        } else if (10_070.0..=10_090.0).contains(&mins) {
            "seven_day"
        } else {
            continue;
        };
        let resets = num(w, "resets_at", "resetsAt").filter(|r| *r > 0.0);
        let status = if used >= 100.0 { "rejected" } else { "allowed" };
        windows.entry(key).or_insert_with(|| json!({ "utilization": used / 100.0, "resetsAt": resets, "status": status }));
    }
    if windows.is_empty() {
        return None;
    }
    let status = if windows.values().any(|w| w["status"] == "rejected") { "rejected" } else { "allowed" };
    Some(json!({ "status": status, "unifiedWindows": windows, "planType": rl["plan_type"].as_str().or(rl["planType"].as_str()), "source": "codex" }))
}

/// Codex's own account-wide limits, asked the way its app interface allows (`codex app-server`, the unmodified binary,
/// the owner's own sign-in): one `account/rateLimits/read`. Unlike the session logs it also counts use on other devices.
/// Shape from OpenAI's issue tracker (verified there on CLI 0.164); not seen live by us, so read defensively.
async fn codex_live() -> Result<Value, String> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let mut cmd = tokio::process::Command::new("codex");
    crate::adapters::strip_env(&mut cmd);
    let mut child = cmd
        .arg("app-server")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Couldn't start codex: {e}"))?;
    let pid = child.id();
    let mut stdin = child.stdin.take().ok_or("no input")?;
    let out = child.stdout.take().ok_or("no output")?;
    let talk = async {
        let mut lines = BufReader::new(out).lines();
        let send = |v: Value| format!("{v}\n");
        stdin.write_all(send(json!({ "id": 1, "method": "initialize", "params": { "clientInfo": { "name": "plan-check", "version": "1" } } })).as_bytes()).await.map_err(|e| e.to_string())?;
        let mut sent_read = false;
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            // Only answers (no `method`): Codex's own requests and notifications carry one.
            if v.get("method").is_some() {
                continue;
            }
            match v["id"].as_i64() {
                Some(1) if v.get("error").is_some() => return Err("Codex could not start its interface".to_string()),
                Some(1) if !sent_read => {
                    sent_read = true;
                    stdin.write_all(send(json!({ "method": "initialized" })).as_bytes()).await.map_err(|e| e.to_string())?;
                    stdin.write_all(send(json!({ "id": 2, "method": "account/rateLimits/read" })).as_bytes()).await.map_err(|e| e.to_string())?;
                }
                Some(2) => {
                    if v.get("error").is_some() {
                        return Err("Codex is not signed in to a ChatGPT plan".to_string());
                    }
                    let r = &v["result"];
                    // The main limit, whether it comes alone or among the per-model ones.
                    let main = r["rateLimitsByLimitId"]["codex"].clone();
                    let rl = if main.is_object() { main } else { r["rateLimits"].clone() };
                    return parse_codex_limits(&rl).ok_or_else(|| "Codex sent no plan limits".to_string());
                }
                _ => {}
            }
        }
        Err("Codex sent no answer".to_string())
    };
    let result = match tokio::time::timeout(Duration::from_secs(25), talk).await {
        Ok(r) => r,
        Err(_) => Err("Codex took too long".to_string()),
    };
    // Let Codex finish on its own first (it may be saving a refreshed sign-in), then make sure nothing is left.
    drop(stdin);
    let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
    if let Some(pid) = pid {
        crate::adapters::kill_group(pid, "KILL");
    }
    result
}

// ---- Claude: one tiny check when nothing has refreshed the reading ---------------------------------------

/// Only one check at a time. The guard lets go even when the check is cancelled.
struct Checking;
impl Drop for Checking {
    fn drop(&mut self) {
        CHECKING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}
static CHECKING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// After a failed check, wait this long before the next one, so a signed-out or odd Claude Code is not asked all day.
const BACKOFF_MS: i64 = 30 * 60_000;
/// With no Bot run since the last check, a check would only open a new window of its own: look at most this often.
const IDLE_MS: i64 = 60 * 60_000;
/// Claude Code said it was signed in with a key: leave it alone this long (it will not change by itself).
const KEY_MS: i64 = 12 * 3_600_000;

/// True when Claude Code is on this computer and the owner has not turned the check off. No Bot has to use the plan:
/// the owner's other devices and sessions draw on it too, and that is what the meter is for.
fn wanted(app: &App) -> bool {
    !settings::get(app, "plan_check").is_some_and(|v| v == "off") && (cfg!(test) || have_bin("claude"))
}

/// Why the check should not run now, or None. Pure over what is stored, so it can be tested.
fn skip_reason(app: &App, mode: Mode, now_ms: i64) -> Option<&'static str> {
    if !wanted(app) {
        return Some("off, or Claude Code is not on this computer");
    }
    // A run is working: it refreshes the reading by itself, and the check should not take part of its turn.
    if app.db.bots().iter().any(|b| b.harness == "claude" && app.is_running(&b.id)) {
        return Some("a Bot is working");
    }
    // A failed check backs off; "signed in with a key" stays off for a long time, since nothing changes by itself.
    let failed: Option<(i64, String)> = app.db.with(|c| c.query_row("SELECT checked_at, note FROM plan_checks WHERE harness = 'claude' AND ok = 0", [], |r| Ok((r.get(0)?, r.get(1)?))).ok());
    if let Some((t, note)) = &failed {
        let wait = if note.contains("with a key") { KEY_MS } else { BACKOFF_MS };
        if now_ms - t < wait {
            return Some("a recent check failed");
        }
    }
    let read = limits::read_at(app, "claude", "subscription");
    if read.is_some_and(|t| now_ms - t < if mode == Mode::Page { PAGE_MS } else { FRESH_MS }) {
        return Some("the reading is fresh");
    }
    let info: Option<Value> = app.db.with(|c| c.query_row("SELECT info FROM account_limits WHERE account = 'claude:subscription'", [], |r| r.get::<_, String>(0)).ok()).and_then(|s| serde_json::from_str(&s).ok());
    if let Some(info) = &info {
        // Past the plan's own limit (extra usage is on): never add to it.
        if info["isUsingOverage"] == true {
            return Some("the plan is in extra usage");
        }
        // At the limit: the reset time is known, and a check would only be refused.
        let ends = [info["resetsAt"].as_f64().map(|s| (s * 1000.0) as i64), limits::window(info, "five_hour").and_then(|w| w["resetsAt"].as_i64())];
        if info["status"] == "rejected" && ends.iter().flatten().any(|r| *r > now_ms) {
            return Some("at the limit until the reset");
        }
    }
    // The window has ended and nothing has run since the last check: a check would start a window of its own. Look about hourly.
    let last_check: Option<i64> = app.db.with(|c| c.query_row("SELECT checked_at FROM plan_checks WHERE harness = 'claude'", [], |r| r.get(0)).ok());
    let last_run: Option<i64> = app.db.with(|c| c.query_row("SELECT MAX(at) FROM run_billing WHERE harness = 'claude'", [], |r| r.get::<_, Option<i64>>(0)).ok().flatten());
    // While the 5-hour window is still running, a check only reads it (even when you use the plan elsewhere), so it goes every 5 minutes.
    let window_live = info.as_ref().and_then(|i| limits::window(i, "five_hour")).and_then(|w| w["resetsAt"].as_i64()).is_some_and(|r| r > now_ms);
    if mode == Mode::Background && !window_live && last_check.is_some_and(|c| now_ms - c < IDLE_MS && last_run.is_none_or(|r| r < c)) {
        return Some("idle since the last check");
    }
    None
}

async fn claude_check(app: &Arc<App>, mode: Mode) {
    if skip_reason(app, mode, now()).is_some() {
        return;
    }
    if CHECKING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let _only_one = Checking;
    let started = now();
    let dir = app.cfg.data_dir.join("plan-check");
    let _ = std::fs::create_dir_all(&dir);
    let result = ask_claude(&dir).await;
    match result {
        Ok(info) => {
            // A Bot's run may have stored a newer reading while this one was out: never overwrite it.
            if limits::read_at(app, "claude", "subscription").is_none_or(|t| t <= started) {
                limits::store_reading(app, "claude", "subscription", &info, now());
            }
            record(app, "claude", true, "");
            app.send(json!({ "type": "limits" }));
        }
        Err(why) => record(app, "claude", false, &why),
    }
}

/// One short message to Claude Code on the small model, only to receive its rate-limit report. Run like a Bot's run
/// (same stripped environment, its own process group), with no tools, no MCP servers, no hooks and no saved session. If Claude
/// Code says it is using a key, not a plan sign-in, the check stops at once: it must never spend money.
async fn ask_claude(dir: &Path) -> Result<Value, String> {
    use tokio::io::{AsyncBufReadExt, BufReader};
    let mut cmd = tokio::process::Command::new("claude");
    crate::adapters::strip_env(&mut cmd);
    let mut child = cmd
        .args(["-p", "--output-format", "stream-json", "--verbose", "--no-session-persistence", "--strict-mcp-config", "--setting-sources", "project,local", "--tools", "", "--settings", r#"{"disableAllHooks":true}"#, "--model", "haiku", "--", "Reply with the single word ok."])
        .current_dir(dir)
        .env("ENABLE_CLAUDEAI_MCP_SERVERS", "false")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Couldn't start claude: {e}"))?;
    let pid = child.id();
    let out = child.stdout.take().ok_or("no output")?;
    let read = async {
        let mut lines = BufReader::new(out).lines();
        let mut info = None;
        while let Ok(Some(line)) = lines.next_line().await {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            match v["type"].as_str() {
                Some("system") if v["subtype"] == "init" && v.get("apiKeySource").is_some() => {
                    if limits::billing_of(&json!({ "source": v["apiKeySource"] })) != "subscription" {
                        return Err("Claude Code is signed in with a key, not your plan".to_string());
                    }
                }
                Some("rate_limit_event") if v["rate_limit_info"].is_object() => info = Some(v["rate_limit_info"].clone()),
                _ => {}
            }
        }
        info.ok_or_else(|| "Claude Code sent no limit reading".to_string())
    };
    let result = match tokio::time::timeout(Duration::from_secs(90), read).await {
        Ok(r) => r,
        Err(_) => Err("The check took too long".into()),
    };
    // Whatever happened, nothing of the check is left running.
    if let Some(pid) = pid {
        crate::adapters::kill_group(pid, "KILL");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = r#"{"timestamp":"2026-11-23T17:00:00.000Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":{"plan_type":"pro","primary":{"used_percent":41.0,"window_minutes":300,"resets_at":1795500000},"secondary":{"used_percent":12.5,"window_minutes":10080,"resets_at":1795900000}}}}"#;
    const WEEK_ONLY: &str = r#"{"timestamp":"2026-11-23T17:05:00.000Z","type":"event_msg","payload":{"type":"token_count","rate_limits":{"plan_type":"prolite","primary":{"used_percent":7.0,"window_minutes":10079,"resets_at":1795900000},"secondary":null}}}"#;

    #[test]
    fn a_window_is_told_by_its_length_not_its_slot() {
        let (info, at) = last_reading_in(LINE).unwrap();
        assert_eq!(at, 1_795_453_200_000);
        let r = limits::reading_json("codex:subscription", "codex", "subscription", &info.to_string(), at);
        assert_eq!((r["windows"][0]["used"].as_f64(), r["windows"][1]["used"].as_f64()), (Some(0.41), Some(0.125)));
        // A plan that sends the weekly window alone has no 5-hour reading: null, never a guess.
        let (info, _) = last_reading_in(WEEK_ONLY).unwrap();
        let r = limits::reading_json("codex:subscription", "codex", "subscription", &info.to_string(), 1);
        assert_eq!((r["windows"][0]["used"].clone(), r["windows"][1]["used"].as_f64()), (Value::Null, Some(0.07)));
        assert_eq!(info["planType"], "prolite");
    }

    #[test]
    fn odd_or_missing_limits_are_not_a_reading() {
        assert!(parse_codex_limits(&Value::Null).is_none());
        assert!(parse_codex_limits(&json!({ "primary": null, "secondary": null })).is_none());
        assert!(parse_codex_limits(&json!({ "primary": { "used_percent": "lots", "window_minutes": 300 } })).is_none());
        assert!(parse_codex_limits(&json!({ "primary": { "used_percent": 5.0, "window_minutes": 60 } })).is_none());
        assert!(last_reading_in("not json\n{\"payload\":{\"type\":\"token_count\"}}\n").is_none());
    }

    #[test]
    fn the_newest_reading_wins_and_a_full_window_is_refused() {
        let text = format!("{LINE}\n{{\"timestamp\":\"2026-11-23T18:00:00.000Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"rate_limits\":{{\"primary\":{{\"used_percent\":100.0,\"window_minutes\":300,\"resets_at\":1795510000}}}}}}}}\n");
        let (info, at) = last_reading_in(&text).unwrap();
        assert_eq!((at, info["status"].as_str()), (1_795_456_800_000, Some("rejected")));
    }

    #[test]
    fn reads_the_most_recently_written_logs_not_the_latest_names() {
        let d = std::env::temp_dir().join(format!("planpoll-{}", std::process::id()));
        let day = d.join("2026/11/23");
        std::fs::create_dir_all(&day).unwrap();
        // A resumed session keeps writing to its first file, whose name is the oldest.
        std::fs::write(day.join("rollout-2026-11-23T01-00-00-active.jsonl"), format!("{LINE}\n")).unwrap();
        // Seven sessions with later names, written an hour ago and holding no reading: by name they would crowd it out.
        for i in 0..7 {
            let f = day.join(format!("rollout-2026-11-23T1{i}-00-00-x.jsonl"));
            std::fs::write(&f, "{}\n").unwrap();
            std::fs::OpenOptions::new().write(true).open(&f).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(3600)).unwrap();
        }
        let (info, _) = codex_reading(&d).unwrap();
        assert_eq!(info["unifiedWindows"].as_object().unwrap().len(), 2);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn spans_read_plainly() {
        assert_eq!((span(35 * 60_000).as_str(), span(130 * 60_000).as_str(), span(-5).as_str()), ("35m", "2h 10m", "0m"));
    }

    // ---- the check's safety rules, on a real database ----

    struct W {
        app: Arc<App>,
        dir: PathBuf,
        bot: Bot,
    }
    impl Drop for W {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
    fn world() -> W {
        let dir = std::env::temp_dir().join(format!("planpoll-w-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = crate::db::Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            crate::Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "T".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
            None,
        );
        let bot = app.db.create_bot("Anchor", "#fff", "bean", "claude", None, true);
        W { app, dir, bot }
    }
    fn reading(h5: f64, resets_in_s: i64) -> Value {
        let r = (now() / 1000 + resets_in_s) as f64;
        json!({ "status": "allowed", "unifiedWindows": { "five_hour": { "utilization": h5, "resetsAt": r, "status": "allowed" } } })
    }

    #[test]
    fn the_claude_check_keeps_to_its_rules() {
        let w = world();
        let n = now();
        // No reading yet: it runs.
        assert_eq!(skip_reason(&w.app, Mode::Background, n), None);
        // The owner turned it off.
        settings::set(&w.app, "plan_check", "off");
        assert!(skip_reason(&w.app, Mode::Background, n).is_some());
        settings::set(&w.app, "plan_check", "on");
        // A fresh reading: it waits. Asking for one by hand still goes.
        limits::store_reading(&w.app, "claude", "subscription", &reading(0.3, 3600), n);
        assert_eq!(skip_reason(&w.app, Mode::Background, n), Some("the reading is fresh"));
        // A page opening waits for a reading to be 15 minutes old, and then goes even in the idle hour.
        assert_eq!(skip_reason(&w.app, Mode::Page, n + 10 * 60_000), Some("the reading is fresh"));
        assert_eq!(skip_reason(&w.app, Mode::Page, n + 16 * 60_000), None);
        // After a failure it backs off, even when asked by hand.
        record(&w.app, "claude", false, "no reading");
        assert_eq!(skip_reason(&w.app, Mode::Page, n), Some("a recent check failed"));
        record(&w.app, "claude", true, "");
        // Past the 5-hour reset with nothing since: it waits for the hour instead of opening a new window.
        limits::store_reading(&w.app, "claude", "subscription", &reading(0.3, -3600), n - 20 * 60_000);
        assert_eq!(skip_reason(&w.app, Mode::Background, n), Some("idle since the last check"));
        // A window still running is read every 5 minutes, with no Bot working.
        limits::store_reading(&w.app, "claude", "subscription", &reading(0.3, 3600), n - 20 * 60_000);
        assert_eq!(skip_reason(&w.app, Mode::Background, n), None);
        // At the limit until the reset: no check.
        limits::store_reading(&w.app, "claude", "subscription", &json!({ "status": "rejected", "unifiedWindows": { "five_hour": { "utilization": 1.0, "resetsAt": (n / 1000 + 3600) as f64, "status": "rejected" } } }), n - 20 * 60_000);
        assert_eq!(skip_reason(&w.app, Mode::Background, n), Some("at the limit until the reset"));
        // Extra usage on: never add to it.
        let mut over = reading(0.9, 3600);
        over["isUsingOverage"] = json!(true);
        limits::store_reading(&w.app, "claude", "subscription", &over, n - 20 * 60_000);
        assert_eq!(skip_reason(&w.app, Mode::Page, n), Some("the plan is in extra usage"));
        // Signed in with a key: left alone for a long time, not retried every half hour.
        limits::store_reading(&w.app, "claude", "subscription", &reading(0.3, 3600), n - 20 * 60_000);
        record(&w.app, "claude", false, "Claude Code is signed in with a key, not your plan");
        assert_eq!(skip_reason(&w.app, Mode::Page, n + 2 * 3_600_000), Some("a recent check failed"));
        assert_eq!(skip_reason(&w.app, Mode::Page, n + 13 * 3_600_000).is_some_and(|r| r == "a recent check failed"), false);
    }

    #[test]
    fn a_bot_that_is_working_or_paid_by_key_is_left_alone() {
        let w = world();
        let m = w.app.db.add_message(&w.bot.id, "user", "hello", None, false, Some("running"));
        let _rx = w.app.fake_run(&w.bot.id, m.id, "user", false);
        assert_eq!(skip_reason(&w.app, Mode::Page, now()), Some("a Bot is working"));
        // A Bot on a key provider is not on the plan: no plan text in its instructions. The check does not depend on Bots at all.
        let w = world();
        w.app.db.update_bot(&w.bot.id, crate::db::BotPatch { provider: Some(Some("anthropic-api".into())), ..Default::default() });
        let bot = w.app.db.bot(&w.bot.id).unwrap();
        limits::store_reading(&w.app, "claude", "subscription", &reading(0.9, 3600), now());
        assert!(F.prompt(&w.app, &bot).is_none());
    }

    #[test]
    fn a_bot_is_told_only_its_own_plan() {
        let w = world();
        limits::store_reading(&w.app, "claude", "subscription", &reading(0.9, 3600), now());
        limits::store_reading(&w.app, "codex", "subscription", &parse_codex_limits(&json!({ "secondary": { "used_percent": 12.0, "window_minutes": 10080, "resets_at": now() / 1000 + 86400 } })).unwrap(), now());
        let p = F.prompt(&w.app, &w.app.db.bot(&w.bot.id).unwrap()).unwrap();
        assert!(p.contains("Claude plan") && p.contains("90% used") && !p.contains("ChatGPT"));
    }

    #[test]
    fn a_team_seat_run_is_told_nothing_about_the_owners_plan() {
        let w = world();
        limits::store_reading(&w.app, "claude", "subscription", &reading(0.9, 3600), now());
        let bot = w.app.db.bot(&w.bot.id).unwrap();
        assert!(F.prompt(&w.app, &bot).is_some());
        let m = w.app.db.add_message(&w.bot.id, "seat", "hello", None, false, Some("running"));
        let _rx = w.app.fake_run(&w.bot.id, m.id, "seat", false);
        assert!(F.prompt(&w.app, &bot).is_none());
    }

    #[test]
    fn the_claude_check_does_not_need_a_bot_on_the_plan() {
        let w = world();
        w.app.db.update_bot(&w.bot.id, crate::db::BotPatch { provider: Some(Some("anthropic-api".into())), ..Default::default() });
        assert_eq!(skip_reason(&w.app, Mode::Background, now()), None);
        w.app.db.with(|c| c.execute("DELETE FROM bots", []).ok());
        assert_eq!(skip_reason(&w.app, Mode::Background, now()), None);
    }

    #[test]
    fn codex_limits_come_in_both_spellings_and_only_the_main_limit_counts() {
        // The app interface's spelling (camelCase), as OpenAI's issue tracker shows it.
        let live = json!({ "planType": "pro", "primary": { "usedPercent": 2.0, "windowDurationMins": 300, "resetsAt": 1795500000 }, "secondary": { "usedPercent": 6.0, "windowDurationMins": 10080, "resetsAt": 1795900000 } });
        let info = parse_codex_limits(&live).unwrap();
        let r = limits::reading_json("codex:subscription", "codex", "subscription", &info.to_string(), 1);
        assert_eq!((r["windows"][0]["used"].as_f64(), r["windows"][1]["used"].as_f64(), r["planType"].as_str()), (Some(0.02), Some(0.06), Some("pro")));
        // A limit that belongs to one model (its own id) is not the plan's.
        assert!(parse_codex_limits(&json!({ "limit_id": "codex_spark", "primary": { "used_percent": 90.0, "window_minutes": 300, "resets_at": 1795500000 } })).is_none());
        assert!(parse_codex_limits(&json!({ "limitId": "codex", "primary": { "usedPercent": 5.0, "windowDurationMins": 300, "resetsAt": 1795500000 } })).is_some());
    }

    #[test]
    fn two_pages_asking_at_once_start_one_check() {
        let last = std::sync::atomic::AtomicI64::new(0);
        assert!(claim(&last, 60_000));
        assert!(!claim(&last, 60_000));
    }

    #[test]
    fn parses_agy_usage_json_windows() {
        let sample = json!({
            "status": "SUCCESS",
            "command": {
                "name": "usage",
                "data": {
                    "groups": [{
                        "name": "Gemini Models",
                        "buckets": [
                            { "id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.88, "reset_time": "2026-12-13T02:20:29Z" },
                            { "id": "gemini-5h", "window": "5h", "remaining_fraction": 0.95, "reset_time": "2026-12-09T17:19:54Z" }
                        ]
                    }]
                }
            }
        });
        let info = parse_agy_limits(&sample).unwrap();
        let r = limits::reading_json("agy:subscription", "agy", "subscription", &info.to_string(), 1);
        let five = r["windows"][0]["used"].as_f64().unwrap();
        let week = r["windows"][1]["used"].as_f64().unwrap();
        assert!((five - 0.05).abs() < 1e-6 && (week - 0.12).abs() < 1e-6);
        assert!(r["windows"][0]["resetsAt"].is_i64() && r["windows"][1]["resetsAt"].is_i64());

        let w = world();
        let agy_bot = w.app.db.create_bot_on("Anchor", "#fff", "bean", "agy", Some("antigravity-sub"), None, false);
        limits::store_reading(&w.app, "agy", "subscription", &info, now());
        let p = F.prompt(&w.app, &agy_bot).unwrap();
        assert!(p.contains("Gemini / Antigravity plan") && p.contains("5% used"));
    }
}
