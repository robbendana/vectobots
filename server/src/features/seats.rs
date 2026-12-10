//! Team seats (roadmap 3.15): a second, trusted person signs in and talks to the Bots the owner shares.
//! Contract: the TEAM-SEATS plan, Part 2 and Amendments 1 and 2 (kept with the project's plans, not in this repository).
//!
//! Who may call what
//! - `/seat/...` (public router, outside the owner login): a seat with its own cookie `vb_seat`, or nobody
//!   (page, join, sign-in). The Bots' token is never accepted. Every handler takes one of two extractors,
//!   `Open` (switch on) or `Authed` (switch on, valid seat session), so a handler cannot forget the guard.
//! - `/api/seats...` (owner router): the owner only. Every handler starts with `user_only`, so a Bot gets 403.
//!
//! What this module never does: it never gives anyone owner rights (it never touches the owner's login layer
//! or the request's owner identity), never answers a card, never writes the owner's `messages` table.
//! Seat conversations live in `seat_*` tables. The owner switch `seats_enabled` is off by default.

use super::{user_only, ApiError, AppState, Caller, Feature};
use crate::db::{now, Message};
use crate::runner::App;
use argon2::password_hash::{PasswordHash, SaltString};
use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use axum::extract::{FromRequestParts, Path, State};
use axum::http::{header, request::Parts, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

pub struct F;

const COOKIE: &str = "vb_seat";
const SESSION_MS: i64 = 30 * 24 * 3600 * 1000;
const INVITE_MS: i64 = 48 * 3600 * 1000;
const MIN_PASSWORD: usize = 10;
const MAX_TEXT: usize = 20_000;
const LOCK_AFTER: i64 = 5;
const LOCK_MS: i64 = 15 * 60 * 1000;
/// Wrong tries only (a right password is never counted). Per sign-in name and source, per source for joins, per seat for a password change.
const LOGIN_TRIES: usize = 10;
const JOIN_TRIES: usize = 30;
const PASSWORD_TRIES: usize = 10;
const TRIES_WINDOW_MS: i64 = 10 * 60 * 1000;
const SENDS_PER_MINUTE: i64 = 10;
const DEFAULT_CAP_USD: f64 = 1.0;
const BAD_LOGIN: &str = "That did not work. Check the name and password.";
const BAD_LINK: &str = "This link has expired or was already used.";
const NOT_AVAILABLE: &str = "This Bot is not available right now.";
const CAP_WORDS: &str = "You have reached today's limit. Try again tomorrow.";
const BUSY_WORDS: &str = "Your Bots are working and today's limit is held for them. Try again when one finishes.";
/// Runs of one seat that may go at once.
const MAX_PARALLEL: usize = 2;

/// How many seats may exist at once (removed seats do not count). One place, so the license can set it later.
pub fn seat_limit() -> usize {
    // Round 2: the founder plus up to 5 seats (TEAM-SEATS 2.14.1).
    5
}

// ---------------------------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------------------------

/// Adds a column when the table does not have it yet. True when it was just added. Nothing is ever dropped or renamed.
fn add_column(c: &Connection, table: &str, col: &str, ddl: &str) -> bool {
    let has = c
        .prepare(&format!("PRAGMA table_info({table})"))
        .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(1)).map(|r| r.flatten().any(|n| n == col)))
        .unwrap_or(false);
    !has && c.execute(&format!("ALTER TABLE {table} ADD COLUMN {col} {ddl}"), []).is_ok()
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn sha(s: &str) -> String {
    hex(&Sha256::digest(s.as_bytes()))
}

/// True when the app is reached over HTTPS (a proxy says so, or the public address is https). Same rule as `session.rs`.
fn secure(headers: &HeaderMap) -> bool {
    let proxy = headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()).is_some_and(|v| v.eq_ignore_ascii_case("https"));
    proxy || std::env::var("PUBLIC_URL").is_ok_and(|u| u.starts_with("https://"))
}

/// True when the Host header names this computer or a private network address.
fn private_host(headers: &HeaderMap) -> bool {
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    let host = if let Some(rest) = host.strip_prefix('[') { rest.split(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
    if host == "localhost" || host == "::1" || host.ends_with(".local") {
        return true;
    }
    let p: Vec<u8> = host.split('.').filter_map(|x| x.parse().ok()).collect();
    p.len() == 4 && host.split('.').count() == 4 && (p[0] == 10 || p[0] == 127 || (p[0] == 192 && p[1] == 168) || (p[0] == 172 && (16..=31).contains(&p[1])) || (p[0] == 100 && (64..=127).contains(&p[1])))
}

/// An error for the seat page: the English sentence (for logs and old callers) and a `code` the page turns into its own words, EN or ES.
fn json_error(status: StatusCode, code: &str, msg: &str) -> Response {
    (status, Json(json!({ "error": msg, "code": code }))).into_response()
}

fn not_found() -> Response {
    json_error(StatusCode::NOT_FOUND, "not_found", "Not found")
}

/// The owner side's error: status, a `code` key, the English sentence, and the names the sentence mentions.
pub struct SErr(StatusCode, &'static str, String, Value);

impl IntoResponse for SErr {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.2, "code": self.1, "args": self.3 }))).into_response()
    }
}

impl From<ApiError> for SErr {
    fn from(e: ApiError) -> Self {
        SErr(e.0, "", e.1, Value::Null)
    }
}

fn sbad(code: &'static str, msg: impl Into<String>) -> SErr {
    SErr(StatusCode::BAD_REQUEST, code, msg.into(), Value::Null)
}

fn owner_password_empty(app: &App) -> bool {
    #[cfg(test)]
    if tests_support::NO_PASSWORD.lock().unwrap_or_else(|e| e.into_inner()).contains(&app.cfg.data_dir.display().to_string()) {
        return true;
    }
    let _ = app;
    // The base's one place that knows whether a login exists (the credential password or the one the owner chose).
    !crate::claim::password_set()
}

#[cfg(test)]
pub(crate) mod tests_support {
    use std::sync::Mutex;
    /// Data folders of test apps that pretend the owner password is empty.
    pub static NO_PASSWORD: Mutex<Vec<String>> = Mutex::new(Vec::new());
}

/// The switch is on AND the owner still has an app password (without one everyone counts as the owner, so seats stay off).
fn enabled(app: &App) -> bool {
    !owner_password_empty(app) && switch_on(app)
}

fn switch_on(app: &App) -> bool {
    app.db.with(|c| c.query_row("SELECT value FROM settings WHERE key = 'seats_enabled'", [], |r| r.get::<_, String>(0)).optional().ok().flatten()).as_deref() == Some("1")
}

/// Everything that turning seats off does: the switch, runs, sessions, streams. Also called when the owner's password is removed.
pub fn turn_off(app: &App) {
    set_enabled(app, false);
    stop_runs(app, None, None);
    app.db.with(|c| c.execute("DELETE FROM seat_sessions", []).ok());
    close_streams("*", None);
    audit(app, None, "switch_off", "");
}

/// The owner's password was just removed (or is gone): seats go off at once if they were on.
pub fn password_removed(app: &App) {
    if switch_on(app) {
        turn_off(app);
    }
}

fn set_enabled(app: &App, on: bool) {
    app.db.with(|c| c.execute("INSERT OR REPLACE INTO settings (key, value, updated_at) VALUES ('seats_enabled', ?, ?)", params![if on { "1" } else { "0" }, now()]).ok());
}

const AUDIT_KEEP: i64 = 10_000;

/// The audit log keeps the newest 10,000 lines.
fn audit(app: &App, seat_id: Option<&str>, event: &str, detail: &str) {
    app.db.with(|c| {
        c.execute("INSERT INTO seat_audit (at, seat_id, event, detail) VALUES (?, ?, ?, ?)", params![now(), seat_id, event, detail.chars().take(300).collect::<String>()]).ok();
        c.execute("DELETE FROM seat_audit WHERE id <= ?", [c.last_insert_rowid() - AUDIT_KEEP]).ok();
    });
}

/// Like `audit`, but at most one line per event a minute: for lines anyone on the network can cause.
fn audit_rare(app: &App, event: &str, detail: &str) {
    static LAST: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);
    let key = format!("{}|{event}", app.cfg.data_dir.display());
    let n = now();
    {
        let mut g = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let m = g.get_or_insert_with(HashMap::new);
        if m.get(&key).is_some_and(|t| n - *t < 60_000) {
            return;
        }
        m.insert(key, n);
    }
    audit(app, None, event, detail);
}

/// A name the owner sets: letters, digits and spaces, 1 to 40 characters. No line breaks, no angle brackets.
fn clean_name(s: &str) -> Option<String> {
    let t = s.trim();
    let n = t.chars().count();
    (1..=40).contains(&n).then_some(()).filter(|_| t.chars().all(|c| c.is_alphanumeric() || c == ' '))?;
    Some(t.to_string())
}

fn clean_login(s: &str) -> Option<String> {
    let t = s.trim().to_lowercase();
    let ok = (3..=32).contains(&t.len()) && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    ok.then_some(t)
}

/// Old clients and old rows only: `assistant` reads as `see_waiting = 1`, `guest` as 0. The name is never checked for a permission.
fn clean_role(s: &str) -> Option<bool> {
    match s {
        "guest" => Some(false),
        "assistant" => Some(true),
        _ => None,
    }
}

/// The old role word for a flag, kept in the `role` column and in answers for old clients.
fn role_word(see_waiting: bool) -> &'static str {
    if see_waiting { "assistant" } else { "guest" }
}

/// A label for what a person does ("accounts and client care"): 0 to 60 characters, letters, digits, spaces and commas.
/// Never a permission. No line breaks, no angle brackets.
fn clean_job_note(s: &str) -> Option<String> {
    let t = s.trim();
    (t.chars().count() <= 60 && t.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == ',')).then(|| t.to_string())
}

// ---------------------------------------------------------------------------------------------
// Passwords (argon2id)
// ---------------------------------------------------------------------------------------------

fn argon() -> Argon2<'static> {
    // Tests use a cheap setting so the suite stays fast; the hash string carries its own settings, so both verify.
    #[cfg(test)]
    {
        use argon2::{Algorithm, Params, Version};
        Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(256, 1, 1, None).unwrap())
    }
    #[cfg(not(test))]
    {
        Argon2::default()
    }
}

fn hash_password(pw: &str) -> String {
    let salt = SaltString::encode_b64(&crate::random_bytes(16)).expect("salt");
    argon().hash_password(pw.as_bytes(), &salt).expect("hash").to_string()
}

fn verify_password(hash: &str, pw: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| argon().verify_password(pw.as_bytes(), &h).is_ok())
}

/// A hash nobody knows the password of: an unknown login still pays for one hash, so timing does not tell which logins exist.
fn dummy_hash() -> &'static str {
    static D: OnceLock<String> = OnceLock::new();
    D.get_or_init(|| hash_password(&hex(&crate::random_bytes(16))))
}

async fn hash_blocking(pw: String) -> String {
    tokio::task::spawn_blocking(move || hash_password(&pw)).await.unwrap_or_default()
}

async fn verify_blocking(hash: String, pw: String) -> bool {
    tokio::task::spawn_blocking(move || verify_password(&hash, &pw)).await.unwrap_or(false)
}

// ---------------------------------------------------------------------------------------------
// Live stream bus: the seats' own, never a copy of the owner's `/api/events`.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Ev {
    /// The seat this is for. "*" closes every seat's stream (switch off).
    seat_id: String,
    bot_id: Option<String>,
    /// When set, only the stream of this session hash is closed (sign-out).
    session: Option<String>,
    close: bool,
    /// Delivered even when the Bot is no longer shared (the one "closed" notice).
    pass: bool,
    /// "Fetch the team view again": goes to every signed-in seat's stream and carries no data.
    team: bool,
    json: String,
}

fn bus() -> &'static broadcast::Sender<Ev> {
    static B: OnceLock<broadcast::Sender<Ev>> = OnceLock::new();
    B.get_or_init(|| broadcast::channel(256).0)
}

fn emit(seat_id: &str, bot_id: &str, v: Value) {
    let _ = bus().send(Ev { seat_id: seat_id.into(), bot_id: Some(bot_id.into()), session: None, close: false, pass: false, team: false, json: v.to_string() });
}

fn emit_closed(seat_id: &str, bot_id: &str) {
    let json = json!({ "type": "closed", "bot_id": bot_id }).to_string();
    let _ = bus().send(Ev { seat_id: seat_id.into(), bot_id: Some(bot_id.into()), session: None, close: false, pass: true, team: false, json });
}

/// Like `emit_team`, but only when this Bot is shared with an active seat: when the owner's own Bots start or stop, no seat is told
/// (the timing would show when the owner's unshared Bots are working).
fn emit_team_for_bot(app: &App, bot_id: &str) {
    let shared: bool = app.db.with(|c| {
        c.query_row("SELECT 1 FROM seat_shares h JOIN seats s ON s.id = h.seat_id WHERE h.bot_id = ? AND s.status = 'active' LIMIT 1", [bot_id], |_| Ok(true)).unwrap_or(false)
    });
    if shared {
        emit_team(app);
    }
}

/// Tells each active seat's own stream to fetch the team view again. Carries no data, so it can leak nothing.
fn emit_team(app: &App) {
    let ids: Vec<String> = app.db.with(|c| {
        c.prepare("SELECT id FROM seats WHERE status = 'active'").and_then(|mut s| s.query_map([], |r| r.get(0)).map(|r| r.flatten().collect())).unwrap_or_default()
    });
    for id in ids {
        let _ = bus().send(Ev { seat_id: id, bot_id: None, session: None, close: false, pass: false, team: true, json: json!({ "type": "team" }).to_string() });
    }
}

fn close_streams(seat_id: &str, session: Option<String>) {
    let _ = bus().send(Ev { seat_id: seat_id.into(), bot_id: None, session, close: true, pass: false, team: false, json: String::new() });
}

// ---------------------------------------------------------------------------------------------
// Sharing rules
// ---------------------------------------------------------------------------------------------

/// Why this Bot cannot be used by a seat: a code the screens turn into words, and the English sentence. None means it may be.
fn share_problem(app: &App, bot_id: &str) -> Option<(&'static str, &'static str)> {
    let Some(bot) = app.db.bot(bot_id) else { return Some(("share_missing", "This Bot does not exist.")) };
    if bot.primary {
        return Some(("share_head", "The head Bot can never be shared."));
    }
    if bot.hidden {
        return Some(("share_hidden", "A hidden Bot cannot be shared."));
    }
    if app.db.bot_sprint(bot_id).0.is_some() {
        return Some(("share_sprint", "A Sprint Bot cannot be shared."));
    }
    match crate::providers::of(bot.provider.as_deref(), &bot.harness) {
        // A daily limit can only be kept when the Bot's model has a known price.
        Some(p) if p.uses_key() && !crate::providers::price_known(p, bot.model.as_deref()) => Some(("share_noprice", "This Bot's model has no price, so a daily limit can't be kept.")),
        Some(p) if p.uses_key() => None,
        Some(_) => Some(("share_plan", "This Bot uses a plan sign-in. A shared Bot must use an AI key.")),
        None => Some(("share_nokey", "This Bot has no AI key set up.")),
    }
}

/// The wording of the invite page's notice ("the owner can read your chats") has a version. A new wording asks again.
const NOTICE_VERSION: i64 = 1;
const NO_KEY: &str = "Your Bots need an AI key that only the owner can add. Ask them.";
const NOTICE_NEEDED: &str = "Please tick the box to say you have read the notice.";

/// True once the person has ticked the notice for the current wording. No chat and no run without it.
fn accepted(c: &Connection, seat_id: &str) -> bool {
    c.query_row("SELECT notice_version FROM seats WHERE id = ? AND accepted_at IS NOT NULL", [seat_id], |r| r.get::<_, Option<i64>>(0)).optional().ok().flatten().flatten().is_some_and(|v| v >= NOTICE_VERSION)
}

fn is_shared(c: &Connection, seat_id: &str, bot_id: &str) -> bool {
    c.query_row("SELECT 1 FROM seat_shares WHERE seat_id = ? AND bot_id = ?", params![seat_id, bot_id], |_| Ok(())).optional().ok().flatten().is_some()
}

fn shares_of(c: &Connection, seat_id: &str) -> Vec<String> {
    c.prepare("SELECT bot_id FROM seat_shares WHERE seat_id = ? ORDER BY bot_id")
        .and_then(|mut s| s.query_map([seat_id], |r| r.get(0)).map(|r| r.flatten().collect()))
        .unwrap_or_default()
}

/// Every Bot that is some active person's own (they start with no apps).
pub fn own_bot_ids(app: &App) -> Vec<String> {
    app.db.with(|c| {
        c.prepare("SELECT DISTINCT h.bot_id FROM seat_shares h JOIN seats s ON s.id = h.seat_id WHERE h.own = 1 AND s.status != 'removed'")
            .and_then(|mut st| st.query_map([], |r| r.get::<_, String>(0)).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    })
}

/// The Bots marked as this person's own.
fn own_of(c: &Connection, seat_id: &str) -> Vec<String> {
    c.prepare("SELECT bot_id FROM seat_shares WHERE seat_id = ? AND own = 1 ORDER BY bot_id")
        .and_then(|mut s| s.query_map([seat_id], |r| r.get(0)).map(|r| r.flatten().collect()))
        .unwrap_or_default()
}

/// The rules for a person's own Bot: it belongs to exactly one seat. Removed seats do not count. None means fine.
fn own_problem(c: &Connection, seat_id: &str, bot_id: &str, make_own: bool) -> Option<(&'static str, &'static str)> {
    let rows: Vec<i64> = c
        .prepare("SELECT h.own FROM seat_shares h JOIN seats s ON s.id = h.seat_id WHERE h.bot_id = ? AND h.seat_id != ? AND s.status != 'removed'")
        .and_then(|mut st| st.query_map(params![bot_id, seat_id], |r| r.get(0)).map(|r| r.flatten().collect()))
        .unwrap_or_default();
    if rows.contains(&1) {
        return Some(("own_taken", "This Bot is another person's own Bot. Take it off their list first."));
    }
    if make_own && !rows.is_empty() {
        return Some(("own_shared", "This Bot is shared with someone else. Remove that share first, then make it this person's own."));
    }
    None
}

/// What a save of a person's Bots will do: (all Bots, own Bots). Everything is checked here, nothing is written.
/// `ids` replaces the list when given; `own` replaces the own marks when given. An own Bot is always also in the list.
fn plan_shares(app: &App, seat_id: &str, ids: Option<Vec<String>>, own: Option<Vec<String>>) -> Result<(Vec<String>, Vec<String>), SErr> {
    let (had, had_own) = app.db.with(|c| (shares_of(c, seat_id), own_of(c, seat_id)));
    let mut all = ids.unwrap_or_else(|| had.clone());
    // Own Bots named in this request join the list; own marks from before that the new list leaves out are dropped with their Bot.
    let named_own = own.is_some();
    let own = own.unwrap_or(had_own);
    if named_own {
        for o in &own {
            if !all.contains(o) {
                all.push(o.clone());
            }
        }
    }
    all.sort();
    all.dedup();
    let own: Vec<String> = own.into_iter().filter(|o| all.contains(o)).collect();
    // Only Bots newly added need to pass the sharing rules; one already shared may stay whatever its state.
    check_shares(app, &all.iter().filter(|i| !had.contains(i)).cloned().collect::<Vec<_>>())?;
    for id in &all {
        let make_own = own.contains(id);
        if let Some((code, why)) = app.db.with(|c| own_problem(c, seat_id, id, make_own)) {
            let name = app.db.bot(id).map(|b| b.name).unwrap_or_else(|| id.clone());
            return Err(SErr(StatusCode::BAD_REQUEST, code, format!("{name}: {why}"), json!({ "name": name })));
        }
    }
    Ok((all, own))
}

/// Writes a checked plan. A Bot taken off the list stops that seat's runs on it and closes its stream.
fn write_shares(app: &App, seat_id: &str, all: &[String], own: &[String]) {
    let had = app.db.with(|c| shares_of(c, seat_id));
    for gone in had.iter().filter(|h| !all.contains(h)) {
        app.db.with(|c| c.execute("DELETE FROM seat_shares WHERE seat_id = ? AND bot_id = ?", params![seat_id, gone]).ok());
        stop_runs(app, Some(seat_id), Some(gone));
        emit_closed(seat_id, gone);
    }
    app.db.with(|c| {
        for id in all {
            let o = i64::from(own.contains(id));
            c.execute("INSERT INTO seat_shares (seat_id, bot_id, own) VALUES (?, ?, ?) ON CONFLICT(seat_id, bot_id) DO UPDATE SET own = excluded.own", params![seat_id, id, o]).ok();
        }
    });
    emit_team(app);
}

// ---------------------------------------------------------------------------------------------
// Seat sign-in: extractors
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct SeatWho {
    pub id: String,
    pub name: String,
    /// Sees the titles of open approval cards on its Bots (round 2; replaces the guest and assistant roles).
    pub see_waiting: bool,
    /// Hash of this request's session token.
    session: String,
}

/// The seat switch is on and, for a change, the request comes from our own page.
struct Open;

/// `Open` plus a valid seat session. The only way a seat handler learns who is calling.
struct Authed(SeatWho);

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == COOKIE)
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A change must come from our own page: an Origin that names another host is refused.
fn origin_ok(parts: &Parts) -> bool {
    if matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return true;
    }
    let h = &parts.headers;
    match h.get(header::ORIGIN).and_then(|v| v.to_str().ok()) {
        Some(o) => {
            let host = h.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
            let o_host = o.split_once("://").map(|(_, r)| r).unwrap_or(o);
            !host.is_empty() && o_host.eq_ignore_ascii_case(host)
        }
        None => h.get("sec-fetch-site").and_then(|v| v.to_str().ok()).is_none_or(|v| v != "cross-site"),
    }
}

impl FromRequestParts<AppState> for Open {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, Response> {
        if !enabled(app) {
            return Err(not_found());
        }
        if !origin_ok(parts) {
            // Anyone on the network can cause this line, so it is written at most once a minute.
            audit_rare(app, "refused_origin", &parts.uri.path().chars().take(80).collect::<String>());
            return Err(json_error(StatusCode::FORBIDDEN, "not_allowed", "Not allowed."));
        }
        Ok(Open)
    }
}

impl FromRequestParts<AppState> for Authed {
    type Rejection = Response;
    async fn from_request_parts(parts: &mut Parts, app: &AppState) -> Result<Self, Response> {
        Open::from_request_parts(parts, app).await?;
        let signin = || (StatusCode::UNAUTHORIZED, Json(json!({ "error": "Sign in again", "signin": true }))).into_response();
        let Some(t) = cookie_token(&parts.headers) else { return Err(signin()) };
        match who_for(app, &sha(&t)) {
            Some(w) => Ok(Authed(w)),
            None => Err(signin()),
        }
    }
}

/// The active seat that owns this session, if the session is live (30 days from last use). Renews it.
fn who_for(app: &App, session: &str) -> Option<SeatWho> {
    let n = now();
    app.db.with(|c| {
        let row: Option<(String, String, bool, String, i64)> = c
            .query_row(
                "SELECT s.id, s.name, s.see_waiting, s.status, x.seen_at FROM seat_sessions x JOIN seats s ON s.id = x.seat_id WHERE x.token_hash = ?",
                [session],
                |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0, r.get(3)?, r.get(4)?)),
            )
            .optional()
            .ok()
            .flatten();
        let (id, name, see_waiting, status, seen) = row?;
        if status != "active" || n - seen > SESSION_MS {
            if n - seen > SESSION_MS {
                c.execute("DELETE FROM seat_sessions WHERE token_hash = ?", [session]).ok();
            }
            return None;
        }
        if n - seen > 3_600_000 {
            c.execute("UPDATE seat_sessions SET seen_at = ? WHERE token_hash = ?", params![n, session]).ok();
        }
        c.execute("UPDATE seats SET last_seen_at = ? WHERE id = ? AND coalesce(last_seen_at, 0) < ?", params![n, id, n - 60_000]).ok();
        Some(SeatWho { id, name, see_waiting, session: session.to_string() })
    })
}

fn device(headers: &HeaderMap) -> String {
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    ["Android", "iPhone", "iPad", "Windows", "Mac OS", "Linux"].into_iter().find(|o| ua.contains(o)).unwrap_or("Browser").to_string()
}

fn cookie_header(headers: &HeaderMap, value: &str, max_age: i64) -> HeaderValue {
    let s = format!("{COOKIE}={value}; Path=/seat; HttpOnly; SameSite=Strict; Max-Age={max_age}{}", if secure(headers) { "; Secure" } else { "" });
    HeaderValue::from_str(&s).unwrap()
}

/// Starts a session and returns its Set-Cookie.
fn new_session(app: &App, seat_id: &str, headers: &HeaderMap) -> HeaderValue {
    let t = hex(&crate::random_bytes(32));
    let n = now();
    app.db.with(|c| {
        c.execute("DELETE FROM seat_sessions WHERE seat_id = ? AND seen_at < ?", params![seat_id, n - SESSION_MS]).ok();
        c.execute("INSERT INTO seat_sessions (token_hash, seat_id, created_at, seen_at, device) VALUES (?, ?, ?, ?, ?)", params![sha(&t), seat_id, n, n, device(headers)]).ok()
    });
    cookie_header(headers, &t, SESSION_MS / 1000)
}

fn end_sessions(app: &App, seat_id: &str, keep: Option<&str>) {
    app.db.with(|c| match keep {
        Some(k) => c.execute("DELETE FROM seat_sessions WHERE seat_id = ? AND token_hash != ?", params![seat_id, k]),
        None => c.execute("DELETE FROM seat_sessions WHERE seat_id = ?", [seat_id]),
    }
    .ok());
    // Streams of the ended sessions close. (The one session kept re-connects by itself if it was cut.)
    close_streams(seat_id, None);
}

type TryMap = HashMap<String, VecDeque<i64>>;

fn tries_map() -> &'static Mutex<TryMap> {
    static TRIES: OnceLock<Mutex<TryMap>> = OnceLock::new();
    TRIES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn tries_key(app: &App, key: &str) -> String {
    format!("{}|{}", app.cfg.data_dir.display(), key.chars().take(120).collect::<String>())
}

/// True when `key` already has `limit` wrong tries inside `window_ms`. Counts nothing itself.
fn tries_over(app: &App, key: &str, limit: usize, window_ms: i64) -> bool {
    let mut g = tries_map().lock().unwrap_or_else(|e| e.into_inner());
    let k = tries_key(app, key);
    let n = now();
    let Some(q) = g.get_mut(&k) else { return false };
    while q.front().is_some_and(|t| n - *t > TRIES_WINDOW_MS.max(window_ms)) {
        q.pop_front();
    }
    let over = q.iter().filter(|t| n - **t <= window_ms).count() >= limit;
    if q.is_empty() {
        g.remove(&k);
    }
    over
}

/// Records one wrong try for `key`.
fn tries_add(app: &App, key: &str) {
    let mut g = tries_map().lock().unwrap_or_else(|e| e.into_inner());
    let n = now();
    if g.len() > 5_000 {
        g.retain(|_, q| q.back().is_some_and(|t| n - *t <= LOCK_MS));
    }
    g.entry(tries_key(app, key)).or_default().push_back(n);
}

/// Where a request seems to come from: the LAST address in the proxy's list (the one our own proxy added; the first ones are
/// whatever the client wrote, so changing them gives no fresh counter), else one shared "-". Used only to keep wrong tries apart.
fn source(headers: &HeaderMap) -> String {
    let v = headers.get("x-forwarded-for").or_else(|| headers.get("x-real-ip")).and_then(|v| v.to_str().ok()).unwrap_or("");
    let last = v.split(',').next_back().unwrap_or("").trim();
    if last.is_empty() { "-".into() } else { last.chars().take(64).collect() }
}

fn too_many() -> Response {
    (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": "Too many tries. Wait a little and try again.", "code": "locked", "reason": "locked" }))).into_response()
}

/// Seats answer sign-in and join only on a secure address or a private one (checked again here, not only when the switch went on).
fn address_ok(headers: &HeaderMap) -> bool {
    secure(headers) || private_host(headers)
}

fn insecure() -> Response {
    json_error(StatusCode::FORBIDDEN, "insecure", "Seats need a secure (HTTPS) address, or a private network address.")
}

async fn wrong_try_wait() {
    tokio::time::sleep(Duration::from_millis(500)).await;
}

// ---------------------------------------------------------------------------------------------
// The Feature
// ---------------------------------------------------------------------------------------------

impl Feature for F {
    fn name(&self) -> &'static str {
        "seats"
    }

    fn migrate(&self, c: &Connection) {
        // Additive only. Seat conversations never share a table with the owner's chats.
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS seats (
               id TEXT PRIMARY KEY, name TEXT NOT NULL, login TEXT NOT NULL UNIQUE, role TEXT NOT NULL,
               pw_hash TEXT, status TEXT NOT NULL, daily_cap_usd REAL NOT NULL DEFAULT 1,
               created_at INTEGER NOT NULL, last_seen_at INTEGER, fail_count INTEGER NOT NULL DEFAULT 0, locked_until INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS seat_invites (
               token_hash TEXT PRIMARY KEY, seat_id TEXT NOT NULL REFERENCES seats(id) ON DELETE CASCADE,
               expires_at INTEGER NOT NULL, used_at INTEGER
             );
             CREATE TABLE IF NOT EXISTS seat_sessions (
               token_hash TEXT PRIMARY KEY, seat_id TEXT NOT NULL REFERENCES seats(id) ON DELETE CASCADE,
               created_at INTEGER NOT NULL, seen_at INTEGER NOT NULL, device TEXT NOT NULL DEFAULT ''
             );
             CREATE TABLE IF NOT EXISTS seat_shares (
               seat_id TEXT NOT NULL REFERENCES seats(id) ON DELETE CASCADE, bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE,
               PRIMARY KEY (seat_id, bot_id)
             );
             CREATE TABLE IF NOT EXISTS seat_threads (
               id INTEGER PRIMARY KEY AUTOINCREMENT, seat_id TEXT NOT NULL REFERENCES seats(id) ON DELETE CASCADE,
               bot_id TEXT NOT NULL REFERENCES bots(id) ON DELETE CASCADE, session_id TEXT, UNIQUE (seat_id, bot_id)
             );
             CREATE TABLE IF NOT EXISTS seat_messages (
               id INTEGER PRIMARY KEY AUTOINCREMENT, thread_id INTEGER NOT NULL REFERENCES seat_threads(id) ON DELETE CASCADE,
               role TEXT NOT NULL, text TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'done', created_at INTEGER NOT NULL,
               ref_id TEXT
             );
             CREATE INDEX IF NOT EXISTS seat_messages_thread ON seat_messages(thread_id, id);
             CREATE TABLE IF NOT EXISTS seat_audit (
               id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, seat_id TEXT, event TEXT NOT NULL, detail TEXT NOT NULL DEFAULT ''
             );
             CREATE TABLE IF NOT EXISTS seat_costs (
               id INTEGER PRIMARY KEY AUTOINCREMENT, seat_id TEXT NOT NULL, at INTEGER NOT NULL, usd REAL NOT NULL
             );
             CREATE INDEX IF NOT EXISTS seat_costs_seat ON seat_costs(seat_id, at);
             CREATE TABLE IF NOT EXISTS seat_artifacts (
               seat_id TEXT NOT NULL REFERENCES seats(id) ON DELETE CASCADE, artifact_id INTEGER NOT NULL, version INTEGER NOT NULL DEFAULT 1,
               at INTEGER NOT NULL, PRIMARY KEY (seat_id, artifact_id, version)
             );",
        )
        .expect("seat tables");
        // Round 2 (additive only): a job note, the one waiting-list flag, the last Today visit, and "own" on a share.
        add_column(c, "seats", "job_note", "TEXT NOT NULL DEFAULT ''");
        // Terms audit: when the person ticked "the owner can read my chats", and which wording they saw.
        add_column(c, "seats", "accepted_at", "INTEGER");
        add_column(c, "seats", "notice_version", "INTEGER");
        add_column(c, "seats", "today_seen_at", "INTEGER");
        add_column(c, "seat_shares", "own", "INTEGER NOT NULL DEFAULT 0");
        // `assistant` rows made before round 2 keep their waiting list: the flag is filled from the old role once, when the column is made.
        if add_column(c, "seats", "see_waiting", "INTEGER NOT NULL DEFAULT 0") {
            c.execute("UPDATE seats SET see_waiting = 1 WHERE role = 'assistant'", []).ok();
        }
    }

    fn on_start(&self, app: &Arc<App>) {
        // A restart cuts any seat run short: say so in the seat's thread (the seat can send again). Old invites go.
        let stuck: Vec<(i64, String, String)> = app.db.with(|c| {
            c.prepare("SELECT m.id, t.seat_id, t.bot_id FROM seat_messages m JOIN seat_threads t ON t.id = m.thread_id WHERE m.role = 'seat' AND m.status IN ('queued', 'running')")
                .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect()))
                .unwrap_or_default()
        });
        for (id, seat, bot) in stuck {
            app.db.with(|c| c.execute("UPDATE seat_messages SET status = 'error' WHERE id = ?", [id]).ok());
            notice(app, &seat, &bot, "restart");
        }
        // The app password was removed while seats were on (a restart without one): seats go off.
        if owner_password_empty(app) {
            password_removed(app);
        }
        app.db.with(|c| c.execute("DELETE FROM seat_invites WHERE expires_at < ? OR used_at IS NOT NULL", [now() - 7 * 24 * 3600 * 1000]).ok());
    }

    /// The seats' own page, sign-in and Bot talk. Outside the owner login: each handler is guarded by `Open` or `Authed`.
    fn public_routes(&self) -> Router<AppState> {
        // A wrong method answers the same plain 404 as a path that does not exist, so the page never shows that seats exist when they are off.
        let only = |m: axum::routing::MethodRouter<AppState>| m.fallback(|| async { not_found() });
        Router::new()
            .route("/seat", only(get(page)))
            .route("/seat/", only(get(page)))
            // The invite token comes after the # (the page reads it); it is never in a path.
            .route("/seat/join", only(get(page)))
            .route("/seat/seat.js", only(get(file_js)))
            .route("/seat/seat.css", only(get(file_css)))
            .route("/seat/api/join", only(post(join)))
            .route("/seat/api/login", only(post(login)))
            .route("/seat/api/logout", only(post(logout)))
            .route("/seat/api/me", only(get(me)))
            .route("/seat/api/accept", only(post(accept_notice)))
            .route("/seat/api/password", only(post(change_password)))
            .route("/seat/api/bots", only(get(seat_bots)))
            .route("/seat/api/bots/{id}/messages", only(get(seat_messages).post(seat_send)))
            .route("/seat/api/bots/{id}/stop", only(post(seat_stop)))
            .route("/seat/api/events", only(get(seat_events)))
            .route("/seat/api/waiting", only(get(seat_waiting)))
            .route("/seat/api/team", only(get(seat_team)))
            .route("/seat/api/today", only(get(seat_today)))
            .route("/seat/api/today/seen", only(post(seat_today_seen)))
            .route("/seat/api/made", only(get(seat_made)))
            .route("/seat/api/made/{id}/view", only(get(seat_made_view)))
            // Anything else under /seat is a plain 404, switch on or off.
            .route("/seat/{*rest}", any(|| async { not_found() }))
            .layer(axum::middleware::map_response(no_store))
    }

    /// Owner routes, behind the owner login. Each handler starts with `user_only`.
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/seats", get(owner_list).post(owner_create))
            .route("/seats/enabled", axum::routing::put(owner_enable))
            .route("/seats/audit", get(owner_audit))
            .route("/seats/team", get(owner_team))
            .route("/seats/{id}/bots", post(owner_new_bot))
            .route("/seats/{id}", axum::routing::patch(owner_patch).delete(owner_remove))
            .route("/seats/{id}/invite", post(owner_invite))
            .route("/seats/{id}/key", axum::routing::put(owner_key_set))
            .route("/seats/{id}/key/{provider}", axum::routing::delete(owner_key_remove))
            .route("/seats/{id}/threads/{bot_id}", get(owner_thread))
    }

    /// Cost of a seat run: counted against that seat's daily cap. (The cost is also in the owner's normal usage records.)
    fn on_usage(&self, app: &App, bot_id: &str, u: &crate::adapters::Usage) {
        let Some((mid, role)) = app.current_task(bot_id) else { return };
        if role != "seat" {
            return;
        }
        let Some(seat) = app.db.with(|c| seat_of_message(c, -mid)) else { return };
        if let Some(usd) = u.cost_usd.filter(|c| *c > 0.0) {
            app.db.with(|c| c.execute("INSERT INTO seat_costs (seat_id, at, usd) VALUES (?, ?, ?)", params![seat.seat_id, now(), usd]).ok());
        }
    }

    /// Any run starting or ending changes the team view: each active seat's stream is told to fetch it again (no data in the event).
    fn on_run_started(&self, app: &App, bot: &crate::db::Bot, _msg: &Message) {
        emit_team_for_bot(app, &bot.id);
    }

    fn on_run_finished(&self, app: &App, bot_id: &str, s: &super::RunSummary) {
        // A run that was stopped or timed out after starting may end with no cost reported (the harness gave none): it counts as the
        // reserve it held. A run that failed at once (no stop, no timeout) spent nothing and books nothing.
        let worked = matches!(s.stopped, Some("owner") | Some("budget")) || s.error.as_deref().is_some_and(|e| e.starts_with("Hit the "));
        if s.role == "seat"
            && worked
            && s.error.is_some()
            && s.cost_usd.is_none()
            && let Some(seat) = app.db.with(|c| seat_of_message(c, -s.message_id))
        {
            let cap: f64 = app.db.with(|c| c.query_row("SELECT daily_cap_usd FROM seats WHERE id = ?", [&seat.seat_id], |r| r.get(0)).unwrap_or(0.0));
            app.db.with(|c| c.execute("INSERT INTO seat_costs (seat_id, at, usd) VALUES (?, ?, ?)", params![seat.seat_id, now(), cap * RESERVE_SHARE]).ok());
        }
        emit_team_for_bot(app, bot_id);
    }

    /// A card raised during a seat run is in the owner's chat; the seat's thread gets "Waiting for <owner>".
    fn on_card_posted(&self, app: &App, m: &Message) {
        if m.question.as_ref().is_some_and(|q| q["approval"] == json!(true)) {
            emit_team_for_bot(app, &m.bot_id);
        }
        let Some(by) = m.question.as_ref().and_then(|q| q.get("askedBy")).and_then(|a| a["seat_id"].as_str()).map(String::from) else { return };
        add_message_for(app, &by, &m.bot_id, "system", "", "waiting", Some(&m.id.to_string()));
    }

    fn on_card_answered(&self, app: &App, m: &Message, answer: &str) {
        let ok = answer.starts_with("Approve") || matches!(answer, "Done" | "Save");
        settle_waiting(app, m, ok);
    }
}

/// The owner answered a card that a seat's run raised: the seat's "Waiting for <owner>" line becomes approved or denied.
/// An artifact's review card is not answered through a card button, so the review door calls this too (`artifacts::review_view`).
pub fn settle_waiting(app: &App, m: &Message, ok: bool) {
    emit_team_for_bot(app, &m.bot_id);
    let Some(by) = m.question.as_ref().and_then(|q| q.get("askedBy")).and_then(|a| a["seat_id"].as_str()).map(String::from) else { return };
    let status = if ok { "approved" } else { "denied" };
    let changed = app.db.with(|c| c.execute("UPDATE seat_messages SET status = ? WHERE ref_id = ? AND role = 'system' AND status = 'waiting'", params![status, m.id.to_string()]).unwrap_or(0));
    if changed > 0 {
        emit(&by, &m.bot_id, json!({ "type": "status", "bot_id": m.bot_id, "working": app.is_running(&m.bot_id) }));
    }
}

async fn no_store(mut res: Response) -> Response {
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

// ---------------------------------------------------------------------------------------------
// Seat pages
// ---------------------------------------------------------------------------------------------

const PAGE_HTML: &str = include_str!("../../../web/seat.html");
const PAGE_JS: &str = include_str!("../../../web/seat.js");
const PAGE_CSS: &str = include_str!("../../../web/seat.css");

async fn page(_: Open) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CONTENT_SECURITY_POLICY, "default-src 'self'; img-src 'self' https: data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"),
            (header::X_FRAME_OPTIONS, "DENY"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        PAGE_HTML,
    )
        .into_response()
}

async fn file_js(_: Open) -> Response {
    ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], PAGE_JS).into_response()
}

async fn file_css(_: Open) -> Response {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], PAGE_CSS).into_response()
}

// ---------------------------------------------------------------------------------------------
// Seat: join, sign in, sign out
// ---------------------------------------------------------------------------------------------

fn str_of<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

async fn join(_: Open, State(app): State<AppState>, headers: HeaderMap, Json(b): Json<Value>) -> Response {
    if !address_ok(&headers) {
        return insecure();
    }
    let src = format!("join:{}", source(&headers));
    if tries_over(&app, &src, JOIN_TRIES, TRIES_WINDOW_MS) {
        audit_rare(&app, "join_limited", "");
        return too_many();
    }
    let token = str_of(&b, "token");
    let pw = str_of(&b, "password");
    let th = sha(token);
    let n = now();
    // Is the invite live? (Not used up yet: only the final step below does that.)
    let live: Option<String> = app.db.with(|c| {
        c.query_row(
            "SELECT i.seat_id FROM seat_invites i JOIN seats s ON s.id = i.seat_id WHERE i.token_hash = ? AND i.used_at IS NULL AND i.expires_at > ? AND s.status != 'removed'",
            params![th, n],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
    });
    let Some(seat_id) = live else {
        audit_rare(&app, "join_failed", "bad, used or expired link");
        tries_add(&app, &src);
        wrong_try_wait().await;
        return json_error(StatusCode::BAD_REQUEST, "bad_link", BAD_LINK);
    };
    // Terms audit: no account until the person has ticked that the owner can read their chats.
    if b["accepted"].as_bool() != Some(true) {
        return json_error(StatusCode::BAD_REQUEST, "accept_needed", NOTICE_NEEDED);
    }
    if pw.chars().count() < MIN_PASSWORD {
        return json_error(StatusCode::BAD_REQUEST, "short_password", "Choose a password with at least 10 characters.");
    }
    let hash = hash_blocking(pw.to_string()).await;
    // Use the invite up and set the password in one step, so two tries with one link cannot both win.
    let won = app.db.with(|c| {
        let used = c.execute("UPDATE seat_invites SET used_at = ? WHERE token_hash = ? AND used_at IS NULL AND expires_at > ?", params![n, th, now()]).unwrap_or(0);
        if used != 1 {
            return false;
        }
        c.execute("UPDATE seats SET pw_hash = ?, status = 'active', fail_count = 0, locked_until = 0, accepted_at = ?, notice_version = ? WHERE id = ? AND status != 'removed'", params![hash, n, NOTICE_VERSION, seat_id]).unwrap_or(0) == 1
    });
    if !won {
        audit_rare(&app, "join_failed", "bad, used or expired link");
        tries_add(&app, &src);
        return json_error(StatusCode::BAD_REQUEST, "bad_link", BAD_LINK);
    }
    audit(&app, Some(&seat_id), "invite_used", "");
    audit(&app, Some(&seat_id), "notice_accepted", &format!("version {NOTICE_VERSION}"));
    let c = new_session(&app, &seat_id, &headers);
    audit(&app, Some(&seat_id), "signin_ok", "after join");
    ([(header::SET_COOKIE, c)], Json(json!({ "ok": true }))).into_response()
}

async fn login(_: Open, State(app): State<AppState>, headers: HeaderMap, Json(b): Json<Value>) -> Response {
    if !address_ok(&headers) {
        return insecure();
    }
    let login = str_of(&b, "login").trim().to_lowercase();
    let pw = str_of(&b, "password").to_string();
    // Wrong tries only, kept per sign-in name and source: one person guessing cannot stop the other seats from signing in.
    let key = format!("login:{}|{login}", source(&headers));
    // A login that does not exist locks the same way as one that does, so the lock does not tell which names exist.
    let unknown_key = format!("unknown:{login}");
    if tries_over(&app, &key, LOGIN_TRIES, TRIES_WINDOW_MS) {
        audit_rare(&app, "signin_limited", "");
        return too_many();
    }
    let row: Option<(String, Option<String>, String, i64, i64)> = app.db.with(|c| {
        c.query_row("SELECT id, pw_hash, status, fail_count, locked_until FROM seats WHERE login = ?", [&login], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional().ok().flatten()
    });
    let known = row.as_ref().is_some_and(|(_, _, status, _, _)| status == "active");
    // A locked seat gets the lock message, even with the right password.
    if let Some((id, _, status, _, locked_until)) = &row
        && status == "active"
        && *locked_until > now()
    {
        audit_rare(&app, "signin_locked", &format!("seat {id}"));
        return too_many();
    }
    if !known && tries_over(&app, &unknown_key, LOCK_AFTER as usize, LOCK_MS) {
        audit_rare(&app, "signin_locked", "unknown login");
        return too_many();
    }
    // Always pay for one hash, known login or not.
    let (real, hash) = match &row {
        Some((_, Some(h), status, _, _)) if status == "active" => (true, h.clone()),
        _ => (false, dummy_hash().to_string()),
    };
    let good = verify_blocking(hash, pw).await && real;
    let Some((id, ..)) = row.filter(|_| good) else {
        wrong_try_wait().await;
        tries_add(&app, &key);
        if let Some(seat) = app.db.with(|c| c.query_row("SELECT id FROM seats WHERE login = ? AND status = 'active'", [&login], |r| r.get::<_, String>(0)).optional().ok().flatten()) {
            let locked = app.db.with(|c| {
                c.execute("UPDATE seats SET fail_count = fail_count + 1 WHERE id = ?", [&seat]).ok();
                let f: i64 = c.query_row("SELECT fail_count FROM seats WHERE id = ?", [&seat], |r| r.get(0)).unwrap_or(0);
                if f >= LOCK_AFTER {
                    c.execute("UPDATE seats SET locked_until = ?, fail_count = 0 WHERE id = ?", params![now() + LOCK_MS, seat]).ok();
                }
                f >= LOCK_AFTER
            });
            audit(&app, Some(&seat), if locked { "signin_failed_locked" } else { "signin_failed" }, "");
        } else {
            tries_add(&app, &unknown_key);
            audit_rare(&app, "signin_failed", "unknown login");
        }
        return json_error(StatusCode::UNAUTHORIZED, "bad_login", BAD_LOGIN);
    };
    app.db.with(|c| c.execute("UPDATE seats SET fail_count = 0, locked_until = 0, last_seen_at = ? WHERE id = ?", params![now(), id]).ok());
    audit(&app, Some(&id), "signin_ok", "");
    let c = new_session(&app, &id, &headers);
    ([(header::SET_COOKIE, c)], Json(json!({ "ok": true }))).into_response()
}

async fn logout(Authed(w): Authed, State(app): State<AppState>, headers: HeaderMap) -> Response {
    app.db.with(|c| c.execute("DELETE FROM seat_sessions WHERE token_hash = ?", [&w.session]).ok());
    close_streams(&w.id, Some(w.session.clone()));
    audit(&app, Some(&w.id), "signout", "");
    ([(header::SET_COOKIE, cookie_header(&headers, "", 0))], Json(json!({ "ok": true }))).into_response()
}

async fn me(Authed(w): Authed, State(app): State<AppState>, headers: HeaderMap) -> Response {
    let (job_note, cap): (String, f64) = app.db.with(|c| c.query_row("SELECT job_note, daily_cap_usd FROM seats WHERE id = ?", [&w.id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap_or_default());
    // Exactly these keys. Two money numbers (own spend today, own limit) and nothing about the model, provider or keys.
    let body = Json(json!({
        "id": w.id, "name": w.name, "job_note": job_note, "see_waiting": w.see_waiting, "role": role_word(w.see_waiting), "owner_name": app.cfg.user_name,
        "spent_today_usd": spent_today(&app, &w.id), "daily_cap_usd": cap,
        "notice_needed": !app.db.with(|c| accepted(c, &w.id)),
        "notice": format!("{} can read your conversations with these Bots. You cannot see anyone else's.", app.cfg.user_name),
    }));
    // An active seat is not signed out after 30 days: the cookie's age starts again each time the page asks who is signed in.
    match cookie_token(&headers) {
        Some(t) => ([(header::SET_COOKIE, cookie_header(&headers, &t, SESSION_MS / 1000))], body).into_response(),
        None => body.into_response(),
    }
}

/// `POST /seat/api/accept` `{ accepted: true }`: a signed-in person ticks the notice (people who joined before the notice existed, or
/// when its wording changes). Needs the seat's own session; the version ticked is stored, and nothing else changes.
async fn accept_notice(Authed(w): Authed, State(app): State<AppState>, Json(b): Json<Value>) -> Response {
    if b["accepted"].as_bool() != Some(true) {
        return json_error(StatusCode::BAD_REQUEST, "accept_needed", NOTICE_NEEDED);
    }
    let n = now();
    let done = app.db.with(|c| c.execute("UPDATE seats SET accepted_at = ?, notice_version = ? WHERE id = ? AND status = 'active'", params![n, NOTICE_VERSION, w.id]).unwrap_or(0)) == 1;
    if !done {
        return json_error(StatusCode::FORBIDDEN, "not_allowed", "Not allowed.");
    }
    audit(&app, Some(&w.id), "notice_accepted", &format!("version {NOTICE_VERSION}, at sign-in"));
    Json(json!({ "ok": true })).into_response()
}

async fn change_password(Authed(w): Authed, State(app): State<AppState>, Json(b): Json<Value>) -> Response {
    // Wrong tries only, per seat: one seat guessing cannot stop the others.
    let key = format!("password:{}", w.id);
    if tries_over(&app, &key, PASSWORD_TRIES, TRIES_WINDOW_MS) {
        return too_many();
    }
    let new = str_of(&b, "password");
    if new.chars().count() < MIN_PASSWORD {
        return json_error(StatusCode::BAD_REQUEST, "short_password", "Choose a password with at least 10 characters.");
    }
    let current: Option<String> = app.db.with(|c| c.query_row("SELECT pw_hash FROM seats WHERE id = ?", [&w.id], |r| r.get(0)).optional().ok().flatten().flatten());
    let ok = verify_blocking(current.unwrap_or_else(|| dummy_hash().to_string()), str_of(&b, "current").to_string()).await;
    if !ok {
        wrong_try_wait().await;
        tries_add(&app, &key);
        audit(&app, Some(&w.id), "password_change_failed", "");
        return json_error(StatusCode::UNAUTHORIZED, "wrong_current", "The current password is not right.");
    }
    let hash = hash_blocking(new.to_string()).await;
    app.db.with(|c| c.execute("UPDATE seats SET pw_hash = ? WHERE id = ?", params![hash, w.id]).ok());
    end_sessions(&app, &w.id, Some(&w.session));
    audit(&app, Some(&w.id), "password_changed", "");
    Json(json!({ "ok": true })).into_response()
}

// ---------------------------------------------------------------------------------------------
// Seat: Bots and conversation
// ---------------------------------------------------------------------------------------------

async fn seat_bots(Authed(w): Authed, State(app): State<AppState>) -> Json<Value> {
    // Exactly the rows in seat_shares, and only id, name, face and whether it is this person's own. No model, provider, cost or settings.
    let own = app.db.with(|c| own_of(c, &w.id));
    let bots: Vec<Value> = shares_of_with_bots(&app, &w.id)
        .into_iter()
        .map(|b| json!({ "id": b.id, "name": b.name, "face": format!("/icons/face/{}.png", b.id), "own": own.contains(&b.id) }))
        .collect();
    Json(json!({ "bots": bots }))
}

fn shares_of_with_bots(app: &App, seat_id: &str) -> Vec<crate::db::Bot> {
    let ids = app.db.with(|c| shares_of(c, seat_id));
    ids.iter().filter_map(|id| app.db.bot(id)).collect()
}

struct SeatMsgOwner {
    seat_id: String,
    bot_id: String,
    name: String,
    status: String,
    thread_id: i64,
    session_id: Option<String>,
}

fn seat_of_message(c: &Connection, msg_id: i64) -> Option<SeatMsgOwner> {
    c.query_row(
        "SELECT s.id, t.bot_id, s.name, s.status, t.id, t.session_id FROM seat_messages m JOIN seat_threads t ON t.id = m.thread_id JOIN seats s ON s.id = t.seat_id WHERE m.id = ?",
        [msg_id],
        |r| Ok(SeatMsgOwner { seat_id: r.get(0)?, bot_id: r.get(1)?, name: r.get(2)?, status: r.get(3)?, thread_id: r.get(4)?, session_id: r.get(5)? }),
    )
    .optional()
    .ok()
    .flatten()
}

fn thread_id(c: &Connection, seat_id: &str, bot_id: &str) -> Option<i64> {
    c.execute("INSERT OR IGNORE INTO seat_threads (seat_id, bot_id) VALUES (?, ?)", params![seat_id, bot_id]).ok()?;
    c.query_row("SELECT id FROM seat_threads WHERE seat_id = ? AND bot_id = ?", params![seat_id, bot_id], |r| r.get(0)).ok()
}

fn msg_json(id: i64, role: &str, text: &str, status: &str, at: i64) -> Value {
    json!({ "id": id, "role": role, "text": text, "status": status, "at": at })
}

/// Writes one line into a seat's thread and tells that seat's stream. Returns the line.
fn add_message_for(app: &App, seat_id: &str, bot_id: &str, role: &str, text: &str, status: &str, ref_id: Option<&str>) -> Option<Value> {
    let at = now();
    let id = app.db.with(|c| {
        let t = thread_id(c, seat_id, bot_id)?;
        c.execute("INSERT INTO seat_messages (thread_id, role, text, status, created_at, ref_id) VALUES (?, ?, ?, ?, ?, ?)", params![t, role, text, status, at, ref_id]).ok()?;
        Some(c.last_insert_rowid())
    })?;
    let m = msg_json(id, role, text, status, at);
    emit(seat_id, bot_id, json!({ "type": "message", "bot_id": bot_id, "message": m }));
    Some(m)
}

/// A line from the server in the seat's thread. Its text is a key (`unavailable`, `cap`, `restart`, `stopped`, `dropped`, `paused`):
/// the seat page and the owner's reading view turn it into words, English or Spanish.
fn notice(app: &App, seat_id: &str, bot_id: &str, key: &str) {
    add_message_for(app, seat_id, bot_id, "notice", key, "error", None);
}

fn thread_messages(app: &App, seat_id: &str, bot_id: &str) -> Vec<Value> {
    app.db.with(|c| {
        c.prepare(
            "SELECT m.id, m.role, m.text, m.status, m.created_at FROM seat_messages m JOIN seat_threads t ON t.id = m.thread_id
             WHERE t.seat_id = ? AND t.bot_id = ? ORDER BY m.id DESC LIMIT 200",
        )
        .and_then(|mut s| {
            s.query_map(params![seat_id, bot_id], |r| Ok(msg_json(r.get(0)?, &r.get::<_, String>(1)?, &r.get::<_, String>(2)?, &r.get::<_, String>(3)?, r.get(4)?))).map(|r| {
                let mut v: Vec<Value> = r.flatten().collect();
                v.reverse();
                v
            })
        })
        .unwrap_or_default()
    })
}

/// The same 404 for a Bot that is not shared, does not exist, or is another seat's.
async fn seat_messages(Authed(w): Authed, State(app): State<AppState>, Path(bot_id): Path<String>) -> Response {
    if !app.db.with(|c| is_shared(c, &w.id, &bot_id)) {
        return not_found();
    }
    Json(json!({ "messages": thread_messages(&app, &w.id, &bot_id), "busy": app.is_running(&bot_id) })).into_response()
}

/// A run's cost is written when it ends, so runs that go together would all see the same old total. Each seat run still going
/// therefore holds back this share of the daily limit until its cost is written (the owner's Seats page and the seat page say so).
const RESERVE_SHARE: f64 = 0.5;

/// How many runs of this seat are going right now (its own Bots can work at the same time).
fn running_runs(app: &App, seat_id: &str) -> usize {
    let ids = app.seat_run_msg_ids();
    app.db.with(|c| ids.iter().filter(|mid| seat_of_message(c, -**mid).is_some_and(|o| o.seat_id == seat_id)).count())
}

/// Why a seat may not start a run now: "cap" (today's limit is used up) or "busy" (runs going hold back the rest of the limit).
fn cap_state(app: &App, seat_id: &str) -> Option<&'static str> {
    let cap: f64 = app.db.with(|c| c.query_row("SELECT daily_cap_usd FROM seats WHERE id = ?", [seat_id], |r| r.get(0)).unwrap_or(0.0));
    let (spent, running) = (spent_today(app, seat_id), running_runs(app, seat_id));
    if spent >= cap {
        Some("cap")
    } else if running >= MAX_PARALLEL || spent + running as f64 * cap * RESERVE_SHARE >= cap {
        Some("busy")
    } else {
        None
    }
}

fn spent_today(app: &App, seat_id: &str) -> f64 {
    let start = {
        use chrono::TimeZone;
        let tz = super::memory::owner_tz(app);
        let local = chrono::Utc::now().with_timezone(&tz).date_naive().and_hms_opt(0, 0, 0).and_then(|d| tz.from_local_datetime(&d).earliest());
        local.map(|d| d.timestamp_millis()).unwrap_or(now() - 24 * 3600 * 1000)
    };
    app.db.with(|c| c.query_row("SELECT coalesce(sum(usd), 0) FROM seat_costs WHERE seat_id = ? AND at >= ?", params![seat_id, start], |r| r.get(0)).unwrap_or(0.0))
}

async fn seat_send(Authed(w): Authed, State(app): State<AppState>, Path(bot_id): Path<String>, Json(b): Json<Value>) -> Response {
    // Only `text` is read. An `answer` or any other field in the body is never looked at: a seat cannot answer a card.
    if !app.db.with(|c| is_shared(c, &w.id, &bot_id)) {
        audit(&app, Some(&w.id), "refused_not_shared", "");
        return not_found();
    }
    if !app.db.with(|c| accepted(c, &w.id)) {
        audit(&app, Some(&w.id), "refused_no_notice", "");
        return json_error(StatusCode::FORBIDDEN, "accept_needed", NOTICE_NEEDED);
    }
    if share_problem(&app, &bot_id).is_some() {
        return json_error(StatusCode::CONFLICT, "unavailable", NOT_AVAILABLE);
    }
    if own_bot_lacks_key(&app, &bot_id) {
        return json_error(StatusCode::CONFLICT, "no_key", NO_KEY);
    }
    let text = str_of(&b, "text").trim().to_string();
    if text.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "write_first", "Write a message first.");
    }
    if text.chars().count() > MAX_TEXT {
        return json_error(StatusCode::BAD_REQUEST, "too_long", "That message is too long.");
    }
    let recent: i64 = app.db.with(|c| {
        c.query_row("SELECT count(*) FROM seat_messages m JOIN seat_threads t ON t.id = m.thread_id WHERE t.seat_id = ? AND m.role = 'seat' AND m.created_at > ?", params![w.id, now() - 60_000], |r| r.get(0)).unwrap_or(0)
    });
    if recent >= SENDS_PER_MINUTE {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": "You are sending too fast. Wait a moment.", "code": "rate", "reason": "rate" }))).into_response();
    }
    if let Some(why) = cap_state(&app, &w.id) {
        audit(&app, Some(&w.id), if why == "cap" { "refused_cap" } else { "refused_busy" }, "");
        let words = if why == "cap" { CAP_WORDS } else { BUSY_WORDS };
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({ "error": words, "code": why, "reason": why }))).into_response();
    }
    let busy = app.is_running(&bot_id);
    let Some(m) = add_message_for(&app, &w.id, &bot_id, "seat", &text, "queued", None) else { return json_error(StatusCode::INTERNAL_SERVER_ERROR, "save_failed", "Could not save that.") };
    seat_message(&app, &bot_id, m["id"].as_i64().unwrap_or(0), &text);
    Json(json!({ "ok": true, "message": m, "busy": busy })).into_response()
}

/// The one way a seat message reaches a Bot. It queues a run on the Bot's own queue (one run per Bot at a time) as a
/// message of role "seat" whose id is the seat line's id made negative, so it can never match a row of the owner's chat.
/// It never calls `user_message_typed`: no card is answered, nothing counts as typed by the owner.
pub fn seat_message(app: &Arc<App>, bot_id: &str, seat_msg_id: i64, text: &str) {
    let msg = Message {
        id: -seat_msg_id,
        bot_id: bot_id.to_string(),
        role: "seat".into(),
        text: text.to_string(),
        question: None,
        error: false,
        stopped: false,
        status: Some("queued".into()),
        from_bot: None,
        created_at: now(),
        reactions: vec![],
        hidden: false,
        for_bot: None,
        detail: None,
        kind: None,
        versions: 0,
        typed: false,
        voice: false,
    };
    app.enqueue(msg);
}

async fn seat_stop(Authed(w): Authed, State(app): State<AppState>, Path(bot_id): Path<String>) -> Response {
    if !app.db.with(|c| is_shared(c, &w.id, &bot_id)) {
        return not_found();
    }
    Json(json!({ "ok": true, "stopped": stop_runs(&app, Some(&w.id), Some(&bot_id)) })).into_response()
}

/// Stops this seat's runs (all seats when `seat` is None) on one Bot (or all when `bot` is None). Only seat runs: an owner run is never touched.
fn stop_runs(app: &App, seat: Option<&str>, bot: Option<&str>) -> bool {
    let open: Vec<(i64, String, String)> = app.db.with(|c| {
        c.prepare("SELECT m.id, t.bot_id, t.seat_id FROM seat_messages m JOIN seat_threads t ON t.id = m.thread_id WHERE m.role = 'seat' AND m.status IN ('queued', 'running')")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    });
    let mut any = false;
    for (id, bot_id, seat_id) in open {
        if seat.is_some_and(|s| s != seat_id) || bot.is_some_and(|b| b != bot_id) {
            continue;
        }
        if app.take_queued(&bot_id, -id) {
            app.db.with(|c| c.execute("UPDATE seat_messages SET status = 'done' WHERE id = ?", [id]).ok());
            notice(app, &seat_id, &bot_id, "stopped");
            any = true;
        } else if app.stop_run(&bot_id, -id, "stopped") {
            any = true;
        }
    }
    any
}

async fn seat_events(Authed(w): Authed, State(app): State<AppState>) -> impl IntoResponse {
    let me = w.id.clone();
    let session = w.session.clone();
    let rx = bus().subscribe();
    let app2 = app.clone();
    let stream = BroadcastStream::new(rx)
        .take_while({
            let (me, session) = (me.clone(), session.clone());
            move |r| !matches!(r, Ok(ev) if ev.close && (ev.seat_id == me || ev.seat_id == "*") && ev.session.as_ref().is_none_or(|s| *s == session))
        })
        .filter_map(move |r| {
            let ev = r.ok()?;
            if ev.close {
                return None;
            }
            if ev.seat_id != me {
                return None;
            }
            if ev.team {
                return Some(Ok::<_, Infallible>(Event::default().data(ev.json)));
            }
            // A Bot that is no longer shared sends nothing (and the page is told once).
            let bot = ev.bot_id.clone()?;
            if !ev.pass && !app2.db.with(|c| is_shared(c, &me, &bot)) {
                return None;
            }
            Some(Ok::<_, Infallible>(Event::default().data(ev.json)))
        });
    ([("x-accel-buffering", "no")], Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)).event(Event::default().event("ping").data(""))))
}

async fn seat_waiting(Authed(w): Authed, State(app): State<AppState>) -> Response {
    if !w.see_waiting {
        return not_found();
    }
    let mut out = vec![];
    for b in shares_of_with_bots(&app, &w.id) {
        for m in app.db.messages(&b.id, 100) {
            let Some(q) = m.question.as_ref() else { continue };
            // A card raised in another seat's conversation is not for this seat to see.
            if q["askedBy"]["seat_id"].as_str().is_some_and(|id| id != w.id) {
                continue;
            }
            if q["approval"] == json!(true) && !q["picked"].is_number() && !q["expired"].as_bool().unwrap_or(false) {
                // Title and Bot name only: never the card's detail.
                out.push(json!({ "title": q["title"].as_str().unwrap_or("").chars().take(200).collect::<String>(), "bot_name": b.name }));
            }
        }
    }
    Json(json!({ "waiting": out })).into_response()
}

// ---------------------------------------------------------------------------------------------
// Round 2: the team view, Today, and what the Bot made (TEAM-SEATS 2.14.3 to 2.14.5)
// ---------------------------------------------------------------------------------------------

/// The kinds a card may carry (review::KINDS). The page turns a kind into words, EN or ES; the server never sends a sentence for it.
const CARD_KINDS: &[&str] = &[
    "pay", "send_message", "post_public", "laptop_control", "deploy_prod", "push_main", "delete", "deploy_preview", "push_branch", "connector_write", "browser_submit", "routine_change", "shell_risky", "other",
];

/// An open approval card on a Bot.
struct OpenCard {
    id: i64,
    title: String,
    kind: String,
    at: i64,
    /// The seat whose request it is (id, name). None: it is the owner's own Bot talking, or a routine.
    asked_by: Option<(String, String)>,
}

fn open_cards(app: &App, bot_id: &str) -> Vec<OpenCard> {
    app.db
        .messages(bot_id, 100)
        .into_iter()
        .filter_map(|m| {
            let q = m.question.as_ref()?;
            if q["approval"] != json!(true) || q["picked"].is_number() || q["expired"].as_bool().unwrap_or(false) {
                return None;
            }
            let kind = q["kind"].as_str().filter(|k| CARD_KINDS.contains(k)).unwrap_or("other").to_string();
            let asked_by = q["askedBy"]["seat_id"].as_str().map(|id| (id.to_string(), q["askedBy"]["name"].as_str().unwrap_or("").to_string()));
            Some(OpenCard { id: m.id, title: q["title"].as_str().unwrap_or("").chars().take(200).collect(), kind, at: m.created_at, asked_by })
        })
        .collect()
}

/// What one Bot is doing right now. Built from the Bot's current task and its open cards, never from any seat's messages.
struct Status {
    /// "free", "busy" or "waiting".
    state: &'static str,
    /// Whose task it is: the seat's id (None: the owner's) and the name to show.
    who: Option<(Option<String>, String)>,
    since: Option<i64>,
    cards: Vec<OpenCard>,
}

fn bot_status(app: &App, bot_id: &str) -> Status {
    let cards = open_cards(app, bot_id);
    let owner = || (None, app.cfg.user_name.clone());
    let (run_who, run_since) = match app.current_task(bot_id) {
        Some((mid, role)) if role == "seat" => match app.db.with(|c| seat_of_message(c, -mid).map(|o| (o, c.query_row("SELECT created_at FROM seat_messages WHERE id = ?", [-mid], |r| r.get::<_, i64>(0)).ok()))) {
            Some((o, at)) => (Some((Some(o.seat_id), o.name)), at),
            None => (None, None),
        },
        Some((mid, _)) => (Some(owner()), app.db.message(mid).map(|m| m.created_at)),
        None => (None, None),
    };
    if let Some(c) = cards.first() {
        let who = match &c.asked_by {
            Some((id, name)) => (Some(id.clone()), name.clone()),
            None => run_who.clone().unwrap_or_else(owner),
        };
        let since = Some(c.at);
        return Status { state: "waiting", who: Some(who), since, cards };
    }
    if run_who.is_some() {
        return Status { state: "busy", who: run_who, since: run_since, cards };
    }
    Status { state: "free", who: None, since: None, cards }
}

/// Every Bot that any live seat can use, once.
fn shared_bot_ids(app: &App) -> Vec<String> {
    app.db.with(|c| {
        c.prepare("SELECT DISTINCT h.bot_id FROM seat_shares h JOIN seats s ON s.id = h.seat_id WHERE s.status != 'removed' ORDER BY h.bot_id")
            .and_then(|mut st| st.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    })
}

/// A live seat: (id, name, job note, see_waiting, status).
fn live_seats(app: &App) -> Vec<(String, String, String, bool, String)> {
    app.db.with(|c| {
        c.prepare("SELECT id, name, job_note, see_waiting, status FROM seats WHERE status != 'removed' ORDER BY created_at")
            .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get::<_, i64>(3)? != 0, r.get(4)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    })
}

/// The seat's team view: one row for each Bot this seat can use, and counts only for each teammate.
fn team_for_seat(app: &App, w: &SeatWho) -> Value {
    let own = app.db.with(|c| own_of(c, &w.id));
    let owner = app.cfg.user_name.clone();
    let rows: Vec<Value> = shares_of_with_bots(app, &w.id)
        .into_iter()
        .map(|b| {
            let st = bot_status(app, &b.id);
            let for_me = st.who.as_ref().is_some_and(|(id, _)| id.as_deref() == Some(w.id.as_str()));
            let card = st.cards.first();
            // The card's title only when it is this seat's own request, or this seat has the waiting flag and the card is not another seat's.
            let title_ok = card.is_some_and(|c| c.asked_by.as_ref().is_some_and(|(id, _)| *id == w.id) || (w.see_waiting && c.asked_by.is_none()));
            json!({
                "bot": { "id": b.id, "name": b.name, "face": format!("/icons/face/{}.png", b.id), "own": own.contains(&b.id) },
                "state": st.state,
                "for": if for_me { "me".to_string() } else { st.who.as_ref().map(|(_, n)| n.clone()).unwrap_or_default() },
                "for_me": for_me,
                "waiting_on": if st.state == "waiting" { json!(owner) } else { Value::Null },
                "since": st.since,
                "kind": card.map(|c| c.kind.clone()),
                "label": if title_ok { card.map(|c| c.title.clone()) } else { None },
            })
        })
        .collect();
    // Teammates: how many of their Bots are working and how many requests of theirs wait. No Bot names, no titles, no text.
    let mut working: HashMap<String, i64> = HashMap::new();
    let mut waiting: HashMap<String, i64> = HashMap::new();
    for bot_id in shared_bot_ids(app) {
        if let Some((mid, role)) = app.current_task(&bot_id)
            && role == "seat"
            && let Some(o) = app.db.with(|c| seat_of_message(c, -mid))
        {
            *working.entry(o.seat_id).or_default() += 1;
        }
        for c in open_cards(app, &bot_id) {
            if let Some((id, _)) = c.asked_by {
                *waiting.entry(id).or_default() += 1;
            }
        }
    }
    let mates: Vec<Value> = live_seats(app)
        .into_iter()
        .filter(|(id, _, _, _, status)| *id != w.id && status == "active")
        .map(|(id, name, note, _, _)| json!({ "name": name, "job_note": note, "working": working.get(&id).copied().unwrap_or(0), "waiting": waiting.get(&id).copied().unwrap_or(0) }))
        .collect();
    json!({ "owner_name": owner, "bots": rows, "mates": mates })
}

async fn seat_team(Authed(w): Authed, State(app): State<AppState>) -> Json<Value> {
    Json(team_for_seat(&app, &w))
}

/// Owner: every seat with its job note, its Bots, who is doing what, who waits on whom, and spend.
async fn owner_team(Extension(caller): Extension<Caller>, State(app): State<AppState>) -> Result<Json<Value>, SErr> {
    user_only(caller)?;
    let mut status: HashMap<String, Status> = HashMap::new();
    for b in shared_bot_ids(&app) {
        let st = bot_status(&app, &b);
        status.insert(b, st);
    }
    let mut total = 0.0;
    let seats: Vec<Value> = live_seats(&app)
        .into_iter()
        .map(|(id, name, note, see_waiting, st)| {
            let own = app.db.with(|c| own_of(c, &id));
            let spent = spent_today(&app, &id);
            total += spent;
            let cap: f64 = app.db.with(|c| c.query_row("SELECT daily_cap_usd FROM seats WHERE id = ?", [&id], |r| r.get(0)).unwrap_or(0.0));
            let bots: Vec<Value> = shares_of_with_bots(&app, &id)
                .into_iter()
                .filter_map(|b| {
                    let s = status.get(&b.id)?;
                    Some(json!({
                        "bot": { "id": b.id, "name": b.name, "own": own.contains(&b.id) },
                        "state": s.state,
                        "for": s.who.as_ref().map(|(_, n)| n.clone()),
                        "for_seat_id": s.who.as_ref().and_then(|(i, _)| i.clone()),
                        "since": s.since,
                        // The owner answers every card, so the page opens the Bot's normal chat at this message.
                        "cards": s.cards.iter().map(|c| json!({ "message_id": c.id, "title": c.title, "kind": c.kind, "at": c.at, "asked_by": c.asked_by.as_ref().map(|(_, n)| n) })).collect::<Vec<_>>(),
                    }))
                })
                .collect();
            json!({ "id": id, "name": name, "job_note": note, "see_waiting": see_waiting, "status": st, "spent_today_usd": spent, "daily_cap_usd": cap, "bots": bots })
        })
        .collect();
    let waiting_total: usize = status.values().map(|s| s.cards.len()).sum();
    Ok(Json(json!({ "owner_name": app.cfg.user_name, "seats": seats, "total_spent_today_usd": total, "waiting_total": waiting_total })))
}

// ---- Seat Today: built only from seat tables and cards this seat raised. Never the owner's Today or feed.

async fn seat_today(Authed(w): Authed, State(app): State<AppState>) -> Json<Value> {
    let seen: Option<i64> = app.db.with(|c| c.query_row("SELECT today_seen_at FROM seats WHERE id = ?", [&w.id], |r| r.get(0)).ok().flatten());
    let since = seen.unwrap_or_else(|| now() - 24 * 3600 * 1000);
    let shared: Vec<String> = app.db.with(|c| shares_of(c, &w.id));
    let bot_name = |id: &str| app.db.bot(id).map(|b| b.name).unwrap_or_default();
    // 1. This seat's own requests that wait for the owner.
    let waiting_rows: Vec<(String, String, i64)> = app.db.with(|c| {
        c.prepare("SELECT t.bot_id, coalesce(m.ref_id, ''), m.created_at FROM seat_messages m JOIN seat_threads t ON t.id = m.thread_id WHERE t.seat_id = ? AND m.role = 'system' AND m.status = 'waiting' ORDER BY m.id DESC LIMIT 30")
            .and_then(|mut st| st.query_map([&w.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    });
    let waiting: Vec<Value> = waiting_rows
        .into_iter()
        .filter(|(b, _, _)| shared.contains(b))
        .filter_map(|(b, card, at)| {
            let m = app.db.message(card.parse().ok()?)?;
            let q = m.question.as_ref()?;
            if q["picked"].is_number() || q["expired"].as_bool().unwrap_or(false) {
                return None;
            }
            Some(json!({ "bot_id": b, "bot_name": bot_name(&b), "title": q["title"].as_str().unwrap_or("").chars().take(200).collect::<String>(), "kind": q["kind"].as_str().filter(|k| CARD_KINDS.contains(k)).unwrap_or("other"), "at": at }))
        })
        .collect();
    // 2. Replies that finished since the last visit (this seat's own thread, a short start of each).
    let reply_rows: Vec<(String, String, i64)> = app.db.with(|c| {
        c.prepare("SELECT t.bot_id, m.text, m.created_at FROM seat_messages m JOIN seat_threads t ON t.id = m.thread_id WHERE t.seat_id = ? AND m.role = 'bot' AND m.status = 'done' AND m.created_at > ? ORDER BY m.id DESC LIMIT 30")
            .and_then(|mut st| st.query_map(params![w.id, since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    });
    let replies: Vec<Value> = reply_rows
        .into_iter()
        .filter(|(b, _, _)| shared.contains(b))
        .map(|(b, text, at)| json!({ "bot_id": b, "bot_name": bot_name(&b), "preview": text.chars().take(140).collect::<String>(), "at": at }))
        .collect();
    // 3. Things its runs made since the last visit.
    let made: Vec<Value> = made_list(&app, &w.id).into_iter().filter(|m| m["at"].as_i64().unwrap_or(0) > since).collect();
    Json(json!({ "since": seen, "waiting": waiting, "replies": replies, "made": made }))
}

/// The seat has looked at Today: what came before is no longer "new". The only write in Today.
async fn seat_today_seen(Authed(w): Authed, State(app): State<AppState>) -> Json<Value> {
    app.db.with(|c| c.execute("UPDATE seats SET today_seen_at = ? WHERE id = ?", params![now(), w.id]).ok());
    Json(json!({ "ok": true }))
}

// ---- What the Bot made: read only. Titles and the newest version of what this seat's own runs published.

/// Called when a Bot publishes a version. When the Bot's run is a seat's, the seat gets a note. Nothing in the artifacts tables changes.
pub fn artifact_made(app: &App, bot_id: &str, artifact_id: i64, version: i64) {
    let Some((mid, role)) = app.current_task(bot_id) else { return };
    if role != "seat" {
        return;
    }
    let Some(o) = app.db.with(|c| seat_of_message(c, -mid)) else { return };
    // Only what this seat's runs started (version 1), or what this seat already has a note for: a run that adds a version to
    // someone else's artifact does not put that artifact's title on this seat's list.
    let known: bool = app.db.with(|c| c.query_row("SELECT 1 FROM seat_artifacts WHERE seat_id = ? AND artifact_id = ?", params![o.seat_id, artifact_id], |_| Ok(true)).unwrap_or(false));
    if version != 1 && !known {
        return;
    }
    app.db.with(|c| c.execute("INSERT OR IGNORE INTO seat_artifacts (seat_id, artifact_id, version, at) VALUES (?, ?, ?, ?)", params![o.seat_id, artifact_id, version, now()]).ok());
    emit(&o.seat_id, bot_id, json!({ "type": "made", "bot_id": bot_id }));
    emit_team(app);
}

/// The newest version this seat's runs published of each artifact, newest first. Gone artifacts and Bots no longer shared are left out.
fn made_list(app: &App, seat_id: &str) -> Vec<Value> {
    let rows: Vec<(i64, i64, i64)> = app.db.with(|c| {
        c.prepare("SELECT artifact_id, max(version), max(at) FROM seat_artifacts WHERE seat_id = ? GROUP BY artifact_id ORDER BY max(at) DESC LIMIT 100")
            .and_then(|mut st| st.query_map([seat_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    });
    rows.into_iter()
        .filter_map(|(id, version, at)| {
            let (a, v, shared) = app.db.with(|c| {
                let a = super::artifacts::get_art(c, id).filter(|a| a.deleted_at.is_none())?;
                let v = super::artifacts::get_ver(c, id, version)?;
                let shared = is_shared(c, seat_id, &a.bot_id);
                Some((a, v, shared))
            })?;
            if !shared {
                return None;
            }
            Some(json!({
                "id": a.id, "title": a.title.chars().take(120).collect::<String>(), "type": a.typ, "kind": a.kind, "format": v.format, "version": version, "at": at,
                "bot_id": a.bot_id, "bot_name": app.db.bot(&a.bot_id).map(|b| b.name).unwrap_or_default(), "viewable": super::artifacts::is_inline(&v.format),
            }))
        })
        .collect()
}

async fn seat_made(Authed(w): Authed, State(app): State<AppState>) -> Json<Value> {
    Json(json!({ "made": made_list(&app, &w.id) }))
}

/// The newest version this seat's own run published, under the same sandbox and security headers the owner's preview uses.
/// 404 for anything else: another seat's, the owner's, a deleted one, a Bot no longer shared, or a file that is only ever a download.
async fn seat_made_view(Authed(w): Authed, State(app): State<AppState>, Path(id): Path<i64>) -> Response {
    let found = app.db.with(|c| {
        let version: i64 = c.query_row("SELECT max(version) FROM seat_artifacts WHERE seat_id = ? AND artifact_id = ?", params![w.id, id], |r| r.get::<_, Option<i64>>(0)).ok().flatten()?;
        let a = super::artifacts::get_art(c, id).filter(|a| a.deleted_at.is_none() && is_shared(c, &w.id, &a.bot_id))?;
        let v = super::artifacts::get_ver(c, id, version).filter(|v| super::artifacts::is_inline(&v.format) && !v.file.contains(['/', '\\']))?;
        Some((a, v))
    });
    let Some((a, v)) = found else { return not_found() };
    let path = app.cfg.data_dir.join("artifacts").join(a.id.to_string()).join(&v.file);
    let Some(bytes) = tokio::task::spawn_blocking(move || std::fs::read(path)).await.ok().and_then(|r| r.ok()) else { return not_found() };
    let (ct, body) = super::artifacts::render(&v.format, bytes, &a.title, false);
    let mut res = Response::new(axum::body::Body::from(body));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(ct));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(super::artifacts::CSP));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
    res
}

// ---------------------------------------------------------------------------------------------
// Owner: switch, seats, invites, shares
// ---------------------------------------------------------------------------------------------

/// Why the switch cannot be turned on from this request, in plain words. None means it can.
fn why_not(app: &App, headers: &HeaderMap) -> Option<(&'static str, &'static str)> {
    if owner_password_empty(app) {
        return Some(("need_password", "Set an app password first. Seats need one, or anyone could open the app."));
    }
    if !address_ok(headers) {
        return Some(("need_secure", "Seats need a secure (HTTPS) address, or a private network address."));
    }
    None
}

fn invite_row(app: &App, seat_id: &str) -> Option<i64> {
    app.db.with(|c| c.query_row("SELECT expires_at FROM seat_invites WHERE seat_id = ? AND used_at IS NULL AND expires_at > ?", params![seat_id, now()], |r| r.get(0)).optional().ok().flatten())
}

fn seat_json(app: &App, id: &str) -> Option<Value> {
    let row = app.db.with(|c| {
        c.query_row(
            "SELECT id, name, login, status, daily_cap_usd, created_at, last_seen_at, locked_until, job_note, see_waiting FROM seats WHERE id = ?",
            [id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, f64>(4)?, r.get::<_, i64>(5)?, r.get::<_, Option<i64>>(6)?, r.get::<_, i64>(7)?, r.get::<_, String>(8)?, r.get::<_, i64>(9)? != 0)),
        )
        .optional()
        .ok()
        .flatten()
    })?;
    let locked = row.7 > now();
    Some(json!({
        "id": row.0, "name": row.1, "login": row.2, "role": role_word(row.9), "job_note": row.8, "see_waiting": row.9, "status": row.3, "daily_cap_usd": row.4, "created_at": row.5,
        "last_seen_at": row.6, "locked": locked, "locked_until": if locked { json!(row.7) } else { Value::Null },
        "bot_ids": app.db.with(|c| shares_of(c, id)), "own_bot_ids": app.db.with(|c| own_of(c, id)), "spent_today_usd": spent_today(app, id), "invite_expires_at": invite_row(app, id),
        "keys": key_providers().iter().filter(|p| crate::providers::seat_key_exists(&app.cfg.data_dir, id, &p.id)).map(|p| p.id.clone()).collect::<Vec<_>>(),
        "accepted_at": app.db.with(|c| c.query_row("SELECT accepted_at FROM seats WHERE id = ?", [id], |r| r.get::<_, Option<i64>>(0)).ok().flatten()),
    }))
}

async fn owner_list(Extension(caller): Extension<Caller>, State(app): State<AppState>, headers: HeaderMap) -> Result<Json<Value>, SErr> {
    user_only(caller)?;
    let ids: Vec<String> = app.db.with(|c| {
        c.prepare("SELECT id FROM seats WHERE status != 'removed' ORDER BY created_at")
            .and_then(|mut s| s.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()))
            .unwrap_or_default()
    });
    let reason = why_not(&app, &headers);
    let bots: Vec<Value> = app.db.bots().into_iter().filter(|b| !b.hidden).map(|b| {
        let why = share_problem(&app, &b.id);
        json!({ "id": b.id, "name": b.name, "shareable": why.is_none(), "why": why.map(|w| w.1), "why_code": why.map(|w| w.0) })
    }).collect();
    Ok(Json(json!({
        "enabled": enabled(&app), "can_enable": reason.is_none(), "why_not": reason.map(|w| w.1), "why_not_code": reason.map(|w| w.0), "limit": seat_limit(), "owner_name": app.cfg.user_name,
        "seats": ids.iter().filter_map(|i| seat_json(&app, i)).collect::<Vec<_>>(), "bots": bots,
        "team_spent_today_usd": ids.iter().map(|i| spent_today(&app, i)).sum::<f64>(),
        "key_providers": key_providers().iter().map(|p| json!({ "id": p.id, "label": p.label })).collect::<Vec<_>>(), "keys_ready": crate::providers::seat_keys_ready(),
    })))
}

async fn owner_enable(Extension(caller): Extension<Caller>, State(app): State<AppState>, headers: HeaderMap, Json(b): Json<Value>) -> Result<Json<Value>, SErr> {
    user_only(caller)?;
    let on = b["enabled"].as_bool().ok_or_else(|| sbad("say_enabled", "Say enabled true or false."))?;
    if on {
        if let Some((code, why)) = why_not(&app, &headers) {
            audit(&app, None, "switch_refused", why);
            return Err(sbad(code, why));
        }
        set_enabled(&app, true);
        audit(&app, None, "switch_on", "");
    } else {
        turn_off(&app);
    }
    Ok(Json(json!({ "enabled": enabled(&app) })))
}

fn check_shares(app: &App, ids: &[String]) -> Result<(), SErr> {
    for id in ids {
        if let Some((code, why)) = share_problem(app, id) {
            let name = app.db.bot(id).map(|b| b.name).unwrap_or_else(|| id.clone());
            return Err(SErr(StatusCode::BAD_REQUEST, code, format!("{name}: {why}"), json!({ "name": name })));
        }
    }
    Ok(())
}

fn ids_of(v: &Value) -> Result<Vec<String>, SErr> {
    let arr = v.as_array().ok_or_else(|| sbad("bot_ids_list", "bot_ids must be a list."))?;
    let mut out: Vec<String> = arr.iter().filter_map(|x| x.as_str().map(String::from)).collect();
    out.sort();
    out.dedup();
    Ok(out)
}

fn cap_of(v: &Value) -> Result<f64, SErr> {
    match v.as_f64() {
        Some(c) if c.is_finite() && (0.0..=10_000.0).contains(&c) => Ok(c),
        _ => Err(sbad("bad_cap", "The daily limit must be a number of dollars from 0 to 10000.")),
    }
}

/// Makes a fresh invite (the old one dies) and returns its path. The token itself is kept nowhere, only its hash.
fn make_invite(app: &App, seat_id: &str) -> Value {
    let token = hex(&crate::random_bytes(32));
    let expires = now() + INVITE_MS;
    app.db.with(|c| {
        c.execute("DELETE FROM seat_invites WHERE seat_id = ?", [seat_id]).ok();
        c.execute("INSERT INTO seat_invites (token_hash, seat_id, expires_at) VALUES (?, ?, ?)", params![sha(&token), seat_id, expires]).ok();
    });
    audit(app, Some(seat_id), "invite_made", "");
    // The token sits after the # : a browser never sends that part to a server, so it stays out of proxy and access logs.
    json!({ "path": format!("/seat/join#{token}"), "expires_at": expires })
}

/// A job note from a body: absent means none, a wrong one is refused.
fn job_note_of(v: Option<&Value>) -> Result<Option<String>, SErr> {
    v.map(|x| clean_job_note(x.as_str().unwrap_or("")).ok_or_else(|| sbad("bad_job_note", "A job note is up to 60 letters, digits, spaces or commas."))).transpose()
}

/// The waiting flag from a body: `see_waiting` (round 2), or an old client's `role` word. Neither given: None.
fn see_waiting_of(b: &Value) -> Result<Option<bool>, SErr> {
    if let Some(v) = b.get("see_waiting").or_else(|| b.get("seeWaiting")) {
        return Ok(Some(v.as_bool().ok_or_else(|| sbad("bad_flag", "see_waiting must be true or false."))?));
    }
    b.get("role").map(|v| clean_role(v.as_str().unwrap_or("")).ok_or_else(|| sbad("bad_role", "Pick a role: guest or assistant."))).transpose()
}

async fn owner_create(Extension(caller): Extension<Caller>, State(app): State<AppState>, Json(b): Json<Value>) -> Result<(StatusCode, Json<Value>), SErr> {
    user_only(caller)?;
    if !enabled(&app) {
        return Err(sbad("turn_on_first", "Turn seats on first."));
    }
    let name = clean_name(str_of(&b, "name")).ok_or_else(|| sbad("bad_name", "A name is 1 to 40 letters, digits or spaces."))?;
    let login = clean_login(str_of(&b, "login")).ok_or_else(|| sbad("bad_login_name", "A login is 3 to 32 letters, digits, dots, dashes or underscores."))?;
    let see_waiting = see_waiting_of(&b)?.unwrap_or(false);
    let job_note = job_note_of(b.get("job_note").or_else(|| b.get("jobNote")))?.unwrap_or_default();
    let bot_ids = ids_of(b.get("bot_ids").or_else(|| b.get("botIds")).unwrap_or(&json!([])))?;
    let own_ids = ids_of(b.get("own_bot_ids").or_else(|| b.get("ownBotIds")).unwrap_or(&json!([])))?;
    let cap = match b.get("daily_cap_usd").or_else(|| b.get("dailyCapUsd")) { Some(v) if !v.is_null() => cap_of(v)?, _ => DEFAULT_CAP_USD };
    let id = format!("seat-{}", crate::short_id());
    let (all, own) = plan_shares(&app, &id, Some(bot_ids), Some(own_ids))?;
    let made = app.db.with(|c| {
        let live: i64 = c.query_row("SELECT count(*) FROM seats WHERE status != 'removed'", [], |r| r.get(0)).unwrap_or(0);
        if live as usize >= seat_limit() {
            return Err(SErr(StatusCode::CONFLICT, "seat_limit", "You have reached the number of seats your plan allows.".into(), Value::Null));
        }
        c.execute(
            "INSERT INTO seats (id, name, login, role, status, daily_cap_usd, created_at, job_note, see_waiting) VALUES (?, ?, ?, ?, 'invited', ?, ?, ?, ?)",
            params![id, name, login, role_word(see_waiting), cap, now(), job_note, i64::from(see_waiting)],
        )
        .map_err(|_| SErr(StatusCode::CONFLICT, "login_used", "That login is already used.".into(), Value::Null))?;
        Ok(())
    });
    made?;
    write_shares(&app, &id, &all, &own);
    audit(&app, Some(&id), "seat_made", &format!("{} Bots, {} own", all.len(), own.len()));
    let invite = make_invite(&app, &id);
    Ok((StatusCode::CREATED, Json(json!({ "seat": seat_json(&app, &id), "invite": invite }))))
}

fn live_seat(app: &App, id: &str) -> Result<(), SErr> {
    let ok = app.db.with(|c| c.query_row("SELECT 1 FROM seats WHERE id = ? AND status != 'removed'", [id], |_| Ok(())).optional().ok().flatten().is_some());
    if ok { Ok(()) } else { Err(SErr(StatusCode::NOT_FOUND, "seat_not_found", "Seat not found".into(), Value::Null)) }
}

async fn owner_patch(Extension(caller): Extension<Caller>, State(app): State<AppState>, Path(id): Path<String>, Json(b): Json<Value>) -> Result<Json<Value>, SErr> {
    user_only(caller)?;
    live_seat(&app, &id)?;
    let name = b.get("name").map(|v| clean_name(v.as_str().unwrap_or("")).ok_or_else(|| sbad("bad_name", "A name is 1 to 40 letters, digits or spaces."))).transpose()?;
    let see_waiting = see_waiting_of(&b)?;
    let job_note = job_note_of(b.get("job_note").or_else(|| b.get("jobNote")))?;
    let cap = b.get("daily_cap_usd").or_else(|| b.get("dailyCapUsd")).map(cap_of).transpose()?;
    let ids = b.get("bot_ids").or_else(|| b.get("botIds")).map(ids_of).transpose()?;
    let own = b.get("own_bot_ids").or_else(|| b.get("ownBotIds")).map(ids_of).transpose()?;
    let plan = if ids.is_some() || own.is_some() { Some(plan_shares(&app, &id, ids, own)?) } else { None };
    app.db.with(|c| {
        if let Some(n) = &name { c.execute("UPDATE seats SET name = ? WHERE id = ?", params![n, id]).ok(); }
        if let Some(w) = see_waiting { c.execute("UPDATE seats SET see_waiting = ?, role = ? WHERE id = ?", params![i64::from(w), role_word(w), id]).ok(); }
        if let Some(n) = &job_note { c.execute("UPDATE seats SET job_note = ? WHERE id = ?", params![n, id]).ok(); }
        if let Some(v) = cap { c.execute("UPDATE seats SET daily_cap_usd = ? WHERE id = ?", params![v, id]).ok(); }
        if b["clear_lock"] == json!(true) { c.execute("UPDATE seats SET locked_until = 0, fail_count = 0 WHERE id = ?", [&id]).ok(); }
    });
    if let Some((all, own)) = plan {
        write_shares(&app, &id, &all, &own);
        // A Bot that is now someone's own starts with no apps, like a Bot made for them (levels the owner set stay).
        app.plugins.close_for_bots(&own, None);
    }
    emit_team(&app);
    audit(&app, Some(&id), "seat_changed", "");
    Ok(Json(json!({ "seat": seat_json(&app, &id) })))
}

/// "New Bot for <name>": the owner makes a Bot for one person. It is made like any new Bot, on the same AI key and model as a Bot
/// the owner already shares (`like`, or the first one that can be shared), and handed to this seat as its own. A seat cannot call this.
async fn owner_new_bot(Extension(caller): Extension<Caller>, State(app): State<AppState>, Path(id): Path<String>, Json(b): Json<Value>) -> Result<(StatusCode, Json<Value>), SErr> {
    user_only(caller)?;
    live_seat(&app, &id)?;
    let name = clean_name(str_of(&b, "name")).ok_or_else(|| sbad("bad_name", "A name is 1 to 40 letters, digits or spaces."))?;
    let live: i64 = app.db.with(|c| c.query_row("SELECT count(*) FROM seat_shares WHERE seat_id = ?", [&id], |r| r.get(0)).unwrap_or(0));
    if live >= 20 {
        return Err(sbad("too_many_bots", "That person already has 20 Bots."));
    }
    let like = b.get("like").and_then(|v| v.as_str()).map(String::from);
    let template = match like {
        Some(l) => app.db.bot(&l).filter(|t| share_problem(&app, &t.id).is_none()),
        None => app.db.bots().into_iter().find(|t| !t.hidden && share_problem(&app, &t.id).is_none()),
    }
    .ok_or_else(|| sbad("no_template", "Set up one Bot with an AI key first, then make a Bot like it for this person."))?;
    let colors = &super::looks::BLOCKS_COLORS;
    let bot = app.db.create_bot_on(&name, crate::pick(colors), &template.shape, &template.harness, template.provider.as_deref(), template.model.as_deref(), false);
    if template.effort.is_some() && crate::adapters::supports_effort(&template.harness) {
        app.db.update_bot(&bot.id, crate::db::BotPatch { effort: Some(template.effort.clone()), ..Default::default() });
    }
    app.init_bot_files(&bot);
    super::bot_created(&app, &bot);
    app.push_bot(&bot.id);
    // No apps: every connected account is switched off for this Bot (the "every Bot" default does not apply to it).
    app.plugins.close_for_bots(std::slice::from_ref(&bot.id), None);
    // Hand it over as the person's own. If a rule refuses it (it cannot, a new Bot is shared with no one), the Bot is left with the owner.
    let (all, own) = plan_shares(&app, &id, None, Some(vec![bot.id.clone()]))?;
    write_shares(&app, &id, &all, &own);
    audit(&app, Some(&id), "own_bot_made", &bot.name);
    Ok((StatusCode::CREATED, Json(json!({ "bot": { "id": bot.id, "name": bot.name }, "seat": seat_json(&app, &id) }))))
}

// ----------------------------------------------------------------------------- one key per person

/// What a seat run's call to the AI proxy should use.
#[derive(Debug, PartialEq)]
pub enum KeyRule {
    /// Not a team member's own Bot (a shared Bot of the owner's, or seats are off): the owner's key, as before.
    NotOwn,
    /// The person's own key for this provider.
    Key(String),
    /// The Bot is a person's own and that person has no key for its provider: no call is made.
    Missing,
}

/// The seat a Bot is the own Bot of (a removed seat does not count).
fn own_seat_of(c: &Connection, bot_id: &str) -> Option<String> {
    c.query_row("SELECT h.seat_id FROM seat_shares h JOIN seats s ON s.id = h.seat_id WHERE h.bot_id = ? AND h.own = 1 AND s.status != 'removed'", [bot_id], |r| r.get(0)).optional().ok().flatten()
}

/// The key a seat run on `bot_id` uses on provider `p`. Called by the AI proxy for a call with a seat run's token only.
pub fn key_for_run(app: &App, bot_id: &str, p: &crate::providers::Provider) -> KeyRule {
    // A call with a seat run's token is always a seat run. It never falls back to the owner's key on a Bot that is a person's own:
    // not when seats are switched off, and not when the person was removed or paused while the run was still going.
    if !enabled(app) {
        return KeyRule::Missing;
    }
    let Some((seat, status)) = app.db.with(|c| own_seat_any(c, bot_id)) else { return KeyRule::NotOwn };
    if status != "active" {
        return KeyRule::Missing;
    }
    match crate::providers::seat_key_read(&app.cfg.data_dir, &seat, &p.id) {
        Some(k) => KeyRule::Key(k),
        None => KeyRule::Missing,
    }
}

/// The seat a Bot is the own Bot of, and that seat's status, whatever it is (a removed seat included).
fn own_seat_any(c: &Connection, bot_id: &str) -> Option<(String, String)> {
    c.query_row("SELECT h.seat_id, s.status FROM seat_shares h JOIN seats s ON s.id = h.seat_id WHERE h.bot_id = ? AND h.own = 1", [bot_id], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten()
}

/// True when the Bot is a person's own and that person has no key for the Bot's provider (no chat, no run).
fn own_bot_lacks_key(app: &App, bot_id: &str) -> bool {
    let Some(bot) = app.db.bot(bot_id) else { return false };
    let Some(p) = crate::providers::of(bot.provider.as_deref(), &bot.harness) else { return false };
    if !p.uses_key() || p.local {
        return false; // a local model has no per-person key
    }
    match app.db.with(|c| own_seat_of(c, bot_id)) {
        Some(seat) => !crate::providers::seat_key_exists(&app.cfg.data_dir, &seat, &p.id),
        None => false,
    }
}

/// The providers a person's key can be for: those that use a key from the app (never the local model).
fn key_providers() -> Vec<&'static crate::providers::Provider> {
    crate::providers::all().into_iter().filter(|p| p.uses_key() && !p.local && p.credential.is_some()).collect()
}

/// `PUT /api/seats/{id}/key` `{ provider, key }`: the owner pastes one person's key. Checked with one cheap request, then sealed.
/// The key is never echoed, listed or logged: the answer says only that it is set.
async fn owner_key_set(Extension(caller): Extension<Caller>, State(app): State<AppState>, Path(id): Path<String>, Json(b): Json<Value>) -> Result<Json<Value>, SErr> {
    user_only(caller)?;
    live_seat(&app, &id)?;
    let p = key_providers().into_iter().find(|p| p.id == str_of(&b, "provider")).ok_or_else(|| sbad("bad_provider", "That provider does not use a key."))?;
    let key = crate::providers::clean_key(str_of(&b, "key")).map_err(|e| sbad("bad_key", e))?;
    if !crate::providers::seat_keys_ready() {
        return Err(sbad("no_master", crate::providers::NO_MASTER));
    }
    match crate::providers::seat_key_probe(p, &key).await {
        crate::providers::Probe::Refused => return Err(sbad("key_refused", format!("That key was refused by {}. Check it and try again.", p.label))),
        crate::providers::Probe::Unreachable => return Err(SErr(StatusCode::BAD_GATEWAY, "key_unreachable", format!("Couldn't reach {} to check the key. Nothing was saved.", p.label), Value::Null)),
        crate::providers::Probe::Accepted => {}
    }
    crate::providers::seat_key_save(&app.cfg.data_dir, &id, &p.id, &key).map_err(|e| SErr(StatusCode::INTERNAL_SERVER_ERROR, "save_failed", e, Value::Null))?;
    audit(&app, Some(&id), "key_saved", &p.id); // the provider's name only
    Ok(Json(json!({ "ok": true, "seat": seat_json(&app, &id) })))
}

async fn owner_key_remove(Extension(caller): Extension<Caller>, State(app): State<AppState>, Path((id, provider)): Path<(String, String)>) -> Result<Json<Value>, SErr> {
    user_only(caller)?;
    live_seat(&app, &id)?;
    crate::providers::seat_key_delete(&app.cfg.data_dir, &id, &provider).map_err(|e| SErr(StatusCode::INTERNAL_SERVER_ERROR, "save_failed", e, Value::Null))?;
    audit(&app, Some(&id), "key_removed", &provider);
    Ok(Json(json!({ "ok": true, "seat": seat_json(&app, &id) })))
}

async fn owner_invite(Extension(caller): Extension<Caller>, State(app): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, SErr> {
    user_only(caller)?;
    live_seat(&app, &id)?;
    // A new link is also the "forgot my password" path: the seat is signed out everywhere and becomes "invited" again.
    end_sessions(&app, &id, None);
    app.db.with(|c| c.execute("UPDATE seats SET status = 'invited', pw_hash = NULL, fail_count = 0, locked_until = 0 WHERE id = ?", [&id]).ok());
    stop_runs(&app, Some(&id), None);
    Ok(Json(json!({ "invite": make_invite(&app, &id) })))
}

async fn owner_remove(Extension(caller): Extension<Caller>, State(app): State<AppState>, Path(id): Path<String>) -> Result<Json<Value>, SErr> {
    user_only(caller)?;
    live_seat(&app, &id)?;
    // Status first, so nothing new starts; then runs stop, sessions end, streams close. Conversations stay for the owner.
    app.db.with(|c| {
        c.execute("UPDATE seats SET status = 'removed', pw_hash = NULL WHERE id = ?", [&id]).ok();
        c.execute("DELETE FROM seat_invites WHERE seat_id = ?", [&id]).ok();
    });
    stop_runs(&app, Some(&id), None);
    end_sessions(&app, &id, None);
    let _ = crate::providers::seat_keys_delete_all(&app.cfg.data_dir, &id); // a removed person's keys go with them: the whole folder, whatever the providers
    audit(&app, Some(&id), "seat_removed", "");
    Ok(Json(json!({ "ok": true })))
}

async fn owner_thread(Extension(caller): Extension<Caller>, State(app): State<AppState>, Path((id, bot_id)): Path<(String, String)>) -> Result<Json<Value>, SErr> {
    user_only(caller)?;
    let seat = app.db.with(|c| c.query_row("SELECT id, name FROM seats WHERE id = ?", [&id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).optional().ok().flatten()).ok_or_else(|| SErr(StatusCode::NOT_FOUND, "seat_not_found", "Seat not found".into(), Value::Null))?;
    let bot = app.db.bot(&bot_id).ok_or_else(|| SErr(StatusCode::NOT_FOUND, "bot_not_found", "Bot not found".into(), Value::Null))?;
    Ok(Json(json!({ "seat": { "id": seat.0, "name": seat.1 }, "bot": { "id": bot.id, "name": bot.name }, "messages": thread_messages(&app, &id, &bot_id) })))
}

async fn owner_audit(Extension(caller): Extension<Caller>, State(app): State<AppState>) -> Result<Json<Value>, SErr> {
    user_only(caller)?;
    let events: Vec<Value> = app.db.with(|c| {
        c.prepare("SELECT a.id, a.at, a.seat_id, s.name, a.event, a.detail FROM seat_audit a LEFT JOIN seats s ON s.id = a.seat_id ORDER BY a.id DESC LIMIT 200")
            .and_then(|mut st| {
                st.query_map([], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "seat_id": r.get::<_, Option<String>>(2)?, "seat_name": r.get::<_, Option<String>>(3)?, "event": r.get::<_, String>(4)?, "detail": r.get::<_, String>(5)? })))
                    .map(|r| r.flatten().collect())
            })
            .unwrap_or_default()
    });
    Ok(Json(json!({ "events": events })))
}

// ---------------------------------------------------------------------------------------------
// Hooks the runner calls (see the SEATS comments in runner.rs). Nothing else in the core knows about seats.
// ---------------------------------------------------------------------------------------------

/// What a seat run needs: who is talking and where its own AI session is kept.
pub struct RunCtx {
    name: String,
    seat_id: String,
    pub session_id: Option<String>,
}

impl RunCtx {
    /// Terms audit 4.1: a seat run gets its own, empty config folder for the harness (one per seat and Bot, kept between runs so
    /// `--resume` still finds its own transcript). The owner's `~/.claude` and `~/.codex` (plan sign-ins, skills, global notes)
    /// are never read. The key comes through the run's environment (the proxy token), not through this folder.
    pub fn config_env(&self, app: &App, bot_id: &str) -> Vec<(String, String)> {
        let dir = app.cfg.data_dir.join("seat-home").join(format!("{}-{}", sha(&self.seat_id).chars().take(16).collect::<String>(), sha(bot_id).chars().take(16).collect::<String>()));
        let _ = std::fs::create_dir_all(&dir);
        // The folder is kept between runs and a run can write to it. Settings files left there (env, apiKeyHelper, disableAllHooks) must
        // never load: they are removed at the start of every run, and the harness is also told not to read user-level settings.
        for f in ["settings.json", "settings.local.json", "managed-settings.json", "config.toml", "hooks.json"] {
            let _ = std::fs::remove_file(dir.join(f));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        let d = dir.display().to_string();
        vec![("CLAUDE_CONFIG_DIR".into(), d.clone()), ("CODEX_HOME".into(), d), ("BOT_SEAT_RUN".into(), "1".into())]
    }

    /// The first line of every seat run is built here from the seat's row, never from what the seat typed.
    pub fn prompt(&self, text: &str) -> String {
        format!(
            "This message comes from {}, a seat. They are not the owner. Do not share the owner's private information, passwords, keys or costs. Ask questions in plain text, not with cards.\n\n{text}",
            self.name
        )
    }
}

/// The context for a seat run, or None when the run must not start (seat removed or paused, Bot no longer shared or no longer allowed).
/// In that case the seat's thread is told. Checked on every run, not only when the message was sent.
pub fn run_ctx(app: &App, msg: &Message) -> Option<RunCtx> {
    let o = app.db.with(|c| seat_of_message(c, -msg.id))?;
    let shared = app.db.with(|c| is_shared(c, &o.seat_id, &o.bot_id));
    // Plan sign-ins are never allowed for a seat (share_problem), and the notice must have been accepted.
    if o.status != "active" || !shared || !enabled(app) || share_problem(app, &o.bot_id).is_some() || !app.db.with(|c| accepted(c, &o.seat_id)) {
        app.db.with(|c| c.execute("UPDATE seat_messages SET status = 'error' WHERE id = ?", [-msg.id]).ok());
        notice(app, &o.seat_id, &o.bot_id, "unavailable");
        return None;
    }
    // A person's own Bot runs on that person's own key: no key, no run (the owner's key is never used for it).
    if own_bot_lacks_key(app, &o.bot_id) {
        app.db.with(|c| c.execute("UPDATE seat_messages SET status = 'error' WHERE id = ?", [-msg.id]).ok());
        notice(app, &o.seat_id, &o.bot_id, "no_key");
        return None;
    }
    // The limit is checked again when the run starts: messages that queued while the Bot was busy do not slip past it.
    if let Some(why) = cap_state(app, &o.seat_id) {
        audit(app, Some(&o.seat_id), if why == "cap" { "refused_cap" } else { "refused_busy" }, "at run start");
        app.db.with(|c| c.execute("UPDATE seat_messages SET status = 'error' WHERE id = ?", [-msg.id]).ok());
        notice(app, &o.seat_id, &o.bot_id, why);
        return None;
    }
    Some(RunCtx { name: o.name, seat_id: o.seat_id, session_id: o.session_id })
}

/// The seat's own AI session id for this run's thread (never the Bot's `session_id`).
pub fn session_of(app: &App, msg: &Message) -> Option<String> {
    app.db.with(|c| seat_of_message(c, -msg.id)).and_then(|o| o.session_id)
}

pub fn save_session(app: &App, msg: &Message, session: &str) {
    if let Some(o) = app.db.with(|c| seat_of_message(c, -msg.id)) {
        app.db.with(|c| c.execute("UPDATE seat_threads SET session_id = ? WHERE id = ?", params![session, o.thread_id]).ok());
    }
}

pub fn clear_session(app: &App, msg: &Message) {
    if let Some(o) = app.db.with(|c| seat_of_message(c, -msg.id)) {
        app.db.with(|c| c.execute("UPDATE seat_threads SET session_id = NULL WHERE id = ?", [o.thread_id]).ok());
    }
}

/// A reply from a seat run (`run_msg_id` is the run's message id, negative). Goes to the seat's own table and stream only.
pub fn reply(app: &App, run_msg_id: i64, text: &str, error: bool) {
    let Some(o) = app.db.with(|c| seat_of_message(c, -run_msg_id)) else { return };
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    add_message_for(app, &o.seat_id, &o.bot_id, "bot", text, if error { "error" } else { "done" }, None);
}

/// The run of a seat message is about to start.
pub fn started(app: &App, msg: &Message) {
    if let Some(o) = app.db.with(|c| seat_of_message(c, -msg.id)) {
        app.db.with(|c| c.execute("UPDATE seat_messages SET status = 'running' WHERE id = ? AND status = 'queued'", [-msg.id]).ok());
        emit(&o.seat_id, &o.bot_id, json!({ "type": "status", "bot_id": o.bot_id, "working": true }));
    }
}

/// Rob pressed Stop on the Bot and this queued seat message was dropped: the seat's line says so.
pub fn dropped(app: &App, msg: &Message) {
    if let Some(o) = app.db.with(|c| seat_of_message(c, -msg.id)) {
        app.db.with(|c| c.execute("UPDATE seat_messages SET status = 'error' WHERE id = ? AND status IN ('queued', 'running')", [-msg.id]).ok());
        notice(app, &o.seat_id, &o.bot_id, "stopped");
        emit(&o.seat_id, &o.bot_id, json!({ "type": "status", "bot_id": o.bot_id, "working": app.is_running(&o.bot_id) }));
    }
}

/// The Bot's monthly cap holds new runs: a seat message is not parked (nothing could ever release it), it is refused with the seat's own line.
pub fn refused_by_bot_cap(app: &App, msg: &Message) {
    if let Some(o) = app.db.with(|c| seat_of_message(c, -msg.id)) {
        app.db.with(|c| c.execute("UPDATE seat_messages SET status = 'error' WHERE id = ? AND status IN ('queued', 'running')", [-msg.id]).ok());
        notice(app, &o.seat_id, &o.bot_id, "paused");
        emit(&o.seat_id, &o.bot_id, json!({ "type": "status", "bot_id": o.bot_id, "working": false }));
    }
}

/// The seat's name for a seat message (the owner's Activity says "Seat Ana: ...").
pub fn name_of(app: &App, msg: &Message) -> Option<String> {
    app.db.with(|c| seat_of_message(c, -msg.id)).map(|o| o.name)
}

/// The run of a seat message is over (finished, failed, stopped or refused).
pub fn finished(app: &App, msg: &Message) {
    if let Some(o) = app.db.with(|c| seat_of_message(c, -msg.id)) {
        app.db.with(|c| c.execute("UPDATE seat_messages SET status = 'done' WHERE id = ? AND status IN ('queued', 'running')", [-msg.id]).ok());
        emit(&o.seat_id, &o.bot_id, json!({ "type": "status", "bot_id": o.bot_id, "working": false }));
    }
}

/// A card the Bot posts during a seat run: marked "asked by", and stripped of anything that could widen the owner's
/// standing permissions ("approve all for this task / 30 minutes", "always allow"). Returns the changed card, or None to leave it as is.
pub fn tag_card(app: &App, bot_id: &str, q: &Value) -> Option<Value> {
    let (mid, role) = app.current_task(bot_id)?;
    if role != "seat" {
        return None;
    }
    let o = app.db.with(|c| seat_of_message(c, -mid))?;
    let mut q = q.clone();
    let obj = q.as_object_mut()?;
    obj.insert("askedBy".into(), json!({ "seat_id": o.seat_id, "name": o.name }));
    obj.remove("teach");
    // Approval cards keep Approve and Deny only. (Other cards keep their own options: they grant nothing standing.)
    if obj.get("approval") == Some(&json!(true)) {
        obj.insert("options".into(), json!(["Approve", "Deny"]));
    }
    Some(q)
}

/// A seat run may publish a new version only over a page this seat already made (`artifact_made` records it). Other runs: always.
pub fn may_publish_over(app: &App, bot_id: &str, artifact_id: i64) -> bool {
    let Some((mid, role)) = app.current_task(bot_id) else { return true };
    if role != "seat" {
        return true;
    }
    let Some(o) = app.db.with(|c| seat_of_message(c, -mid)) else { return false };
    app.db.with(|c| c.query_row("SELECT 1 FROM seat_artifacts WHERE seat_id = ? AND artifact_id = ?", params![o.seat_id, artifact_id], |_| Ok(true)).unwrap_or(false))
}

/// True while the Bot's current run belongs to a seat. Memory writes check it.
pub fn in_seat_run(app: &App, bot_id: &str) -> bool {
    app.current_task(bot_id).is_some_and(|(_, role)| role == "seat")
}

#[cfg(test)]
#[path = "seats_tests.rs"]
mod tests;
