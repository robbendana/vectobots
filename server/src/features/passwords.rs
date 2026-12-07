//! Passwords: the Vault as a small password manager (docs/vault-passwords.md).
//!
//! - Every entry (name, site, user name, password, note) is sealed with XChaCha20-Poly1305 and bound to
//!   its own id, so a row copied onto another id does not open. Only the id, the source and the dates
//!   are in the clear. The store is its own file (`passwords.sqlite`), apart from `app.sqlite`.
//! - The key comes only from the systemd credential `vault_key` (or the file named by `VAULT_KEY_FILE`).
//!   There is no fallback and no generated key: without it the Vault stays locked.
//! - The Vault also stays locked until the server has an app password, because showing a password asks
//!   for it again.
//! - Only the user (browser sign-in) may list, show, change, import or export. A Bot's token may add a new
//!   entry (the server makes the password, the Bot never sees it), list names and sites, and sign in with any
//!   entry (`vault-login`: the server copies that one entry into the browser tool's sign-in store by pipe under a
//!   throwaway name, signs in on the Bot's own screen, and removes the copy at once). Rob chose all entries,
//!   automatically (Nov 27).
//! - Secrets never go into a log, the Activity feed, a message, or the main database.
//!
//! Routes under /api: `GET /passwords/status`, `POST /passwords/unlock`, `GET|POST /passwords`,
//! `GET|PUT|DELETE /passwords/{id}`, `GET /passwords/{id}/secret`, `POST /passwords/import`,
//! `GET /passwords/export`, and for Bots `POST /vault-new`, `POST /vault-list`, `POST /vault-login`.

use super::{activity, from_bot, user_only, AppState, Caller, Feature};
use crate::{bad, not_found, ApiError};
use axum::extract::{DefaultBodyLimit, Path as UrlPath, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct F;

const FILE: &str = "passwords.sqlite";
const GRANT_MS: i64 = 5 * 60 * 1000;
const IMPORT_MAX: usize = 10 * 1024 * 1024;
const ROWS_MAX: usize = 20_000;
const FIELD_MAX: usize = 20_000;

type Res<T = Json<Value>> = Result<T, ApiError>;

impl Feature for F {
    fn name(&self) -> &'static str {
        "passwords"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/passwords/status", get(status))
            .route("/passwords/unlock", post(unlock))
            .route("/passwords", get(list).post(add))
            .route("/passwords/import", post(import).layer(DefaultBodyLimit::max(IMPORT_MAX + 64 * 1024)))
            .route("/passwords/export", get(export))
            .route("/passwords/{id}", get(one).put(update).delete(remove))
            .route("/passwords/{id}/secret", get(secret))
            .route("/vault-new", post(bot_new))
            .route("/vault-list", post(bot_list))
            .route("/vault-login", post(bot_login))
    }
}

// ---------------------------------------------------------------- Entries and sealing

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub site: String,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    #[serde(default)]
    pub note: String,
}

/// The key from a raw secret: hashed with a label, so it is never the credential itself.
pub fn key_from(raw: &[u8]) -> Option<[u8; 32]> {
    let raw = raw.trim_ascii();
    (raw.len() >= 32).then(|| {
        let mut h = Sha256::new();
        h.update(b"vectobots-vault-v1\0");
        h.update(raw);
        h.finalize().into()
    })
}

pub(crate) fn load_key() -> Option<[u8; 32]> {
    let from_cred = std::env::var("CREDENTIALS_DIRECTORY").ok().map(|d| PathBuf::from(d).join("vault_key"));
    let from_file = std::env::var("VAULT_KEY_FILE").ok().filter(|s| !s.is_empty()).map(PathBuf::from);
    [from_cred, from_file].into_iter().flatten().find_map(|p| std::fs::read(p).ok()).and_then(|raw| key_from(&raw))
}

pub(crate) fn seal(key: &[u8; 32], id: &str, plain: &[u8]) -> Vec<u8> {
    let nonce = crate::random_bytes(24);
    let c = XChaCha20Poly1305::new(key.into()).encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad: id.as_bytes() }).expect("encrypt");
    [vec![1u8], nonce, c].concat()
}

pub(crate) fn open(key: &[u8; 32], id: &str, data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 25 || data[0] != 1 {
        return None;
    }
    XChaCha20Poly1305::new(key.into()).decrypt(XNonce::from_slice(&data[1..25]), Payload { msg: &data[25..], aad: id.as_bytes() }).ok()
}

/// The site part, lower case, without "www.": the key for finding duplicates.
pub fn host_of(site: &str) -> String {
    let s = site.trim();
    let h = if s.contains("://") { crate::vault::host(s) } else { s.split(['/', '?', '#']).next().unwrap_or("").split('@').next_back().unwrap_or("").to_string() };
    let h = h.to_lowercase();
    h.strip_prefix("www.").map(String::from).unwrap_or(h)
}

fn clean(e: &mut Entry) -> Result<(), ApiError> {
    for f in [&mut e.name, &mut e.site, &mut e.username, &mut e.password, &mut e.note] {
        if f.len() > FIELD_MAX {
            return Err(bad("One of the fields is too long"));
        }
    }
    e.name = e.name.trim().to_string();
    e.site = e.site.trim().to_string();
    e.username = e.username.trim().to_string();
    if e.name.is_empty() {
        e.name = host_of(&e.site);
    }
    if e.name.is_empty() && e.site.is_empty() {
        return Err(bad("Give the password a site or a name"));
    }
    if e.name.is_empty() {
        e.name = e.site.clone();
    }
    Ok(())
}

// ---------------------------------------------------------------- The store

fn init_db(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS entries (
           id TEXT PRIMARY KEY,
           blob BLOB NOT NULL,
           source TEXT NOT NULL DEFAULT 'you',
           reviewed INTEGER NOT NULL DEFAULT 1,
           created INTEGER NOT NULL,
           updated INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS meta (k TEXT PRIMARY KEY, v BLOB NOT NULL);",
    )?;
    Ok(())
}

pub fn open_db(path: &std::path::Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    init_db(&c)?;
    Ok(c)
}

static STORE: std::sync::LazyLock<crate::sqlite_pool::PoolRegistry> =
    std::sync::LazyLock::new(crate::sqlite_pool::PoolRegistry::new);
/// When the server last typed each login (entry id, time in ms, Bot name). One more try is refused for every Bot until
/// the entry is saved again: a wrong password tried again and again can lock a real account.
static TYPED: Mutex<Vec<(String, i64, String)>> = Mutex::new(Vec::new());
/// When the server last typed any login in a Bot's browser (Bot id, time in ms): back, forward and reload are held back there.
static TYPED_IN: Mutex<Vec<(String, i64)>> = Mutex::new(Vec::new());
const HOLD_MS: i64 = 10 * 60 * 1000;

/// Refuses a second sign-in with an entry that was typed less than 10 minutes ago and not saved again since.
fn typed_hold(id: &str, updated: i64, bot: &str) -> Result<(), String> {
    let now = crate::db::now();
    let mut g = TYPED.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(_, t, _)| now - *t < HOLD_MS);
    if let Some((_, t, by)) = g.iter().find(|(k, t, _)| k == id && *t > updated) {
        let mins = ((now - *t) / 60_000).max(0);
        let left = ((HOLD_MS - (now - *t)) / 60_000 + 1).clamp(1, 10);
        return Err(format!(
            "This login was used {mins} minute(s) ago by {by}. If you are signed in, carry on. If the page said the password is wrong, tell the user the saved password seems out of date and do not try again. Otherwise wait {left} minute(s)."
        ));
    }
    // Reserved right here, so two sign-ins started at the same moment cannot both go through.
    g.retain(|(k, _, _)| k != id);
    g.push((id.to_string(), now, bot.to_string()));
    Ok(())
}

/// Gives the reservation back when the sign-in stopped before anything was typed.
fn release_hold(id: &str) {
    let mut g = TYPED.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(k, _, _)| k != id);
}

/// Has the server typed a login in this Bot's browser in the last 10 minutes? Then back, forward and reload are refused there:
/// reload sends the form again (a wrong password tried again), and back brings the page that held the typed password.
pub fn typed_in_browser(bot_id: &str) -> bool {
    let now = crate::db::now();
    let mut g = TYPED_IN.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(_, t)| now - *t < HOLD_MS);
    g.iter().any(|(k, _)| k == bot_id)
}

fn note_typed_in(bot_id: &str) {
    let mut g = TYPED_IN.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(k, _)| k != bot_id);
    g.push((bot_id.to_string(), crate::db::now()));
}

/// Releases the reservation if the sign-in stops before anything was typed (an error return, a cut request).
struct HoldGuard(Option<String>);
impl Drop for HoldGuard {
    fn drop(&mut self) {
        if let Some(id) = self.0.take() {
            release_hold(&id);
        }
    }
}


/// A sealed word kept in the store: if it does not open, this is another key, and nothing is shown or added under it.
pub fn check_key(c: &Connection, key: &[u8; 32]) -> Result<(), String> {
    let sealed: Option<Vec<u8>> = c.query_row("SELECT v FROM meta WHERE k = 'check'", [], |r| r.get(0)).optional().map_err(|e| e.to_string())?;
    match sealed {
        None => {
            c.execute("INSERT OR REPLACE INTO meta (k, v) VALUES ('check', ?)", [seal(key, "check", b"vault-ok")]).map_err(|e| e.to_string())?;
            Ok(())
        }
        Some(b) if open(key, "check", &b).as_deref() == Some(&b"vault-ok"[..]) => Ok(()),
        Some(_) => Err("The Vault key does not match this Vault. Put the original key back, or the entries cannot be opened.".into()),
    }
}

fn store_pool(app: &AppState) -> Res<std::sync::Arc<crate::sqlite_pool::WalPool>> {
    let path = app.cfg.data_dir.join(FILE);
    STORE
        .get_or_open(&path, crate::sqlite_pool::DEFAULT_READERS, true, init_db)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "The Vault could not be opened".into()))
}

fn with_store<T>(app: &AppState, key: &[u8; 32], f: impl FnOnce(&Connection) -> Res<T>) -> Res<T> {
    store_pool(app)?.write(|c| {
        check_key(c, key).map_err(|e| ApiError(StatusCode::CONFLICT, e))?;
        f(c)
    })
}

fn verify_check_blob(key: &[u8; 32], sealed: Option<Vec<u8>>) -> Result<bool, String> {
    match sealed {
        None => Ok(false),
        Some(b) if open(key, "check", &b).as_deref() == Some(&b"vault-ok"[..]) => Ok(true),
        Some(_) => Err("The Vault key does not match this Vault. Put the original key back, or the entries cannot be opened.".into()),
    }
}

fn read_store<T>(app: &AppState, key: &[u8; 32], f: impl FnOnce(&Connection) -> Res<T>) -> Res<T> {
    let pool = store_pool(app)?;
    enum Probe<T, F> {
        NeedSeed(F),
        Done(Res<T>),
    }
    let first = pool.read(|c| {
        let sealed: Option<Vec<u8>> = c
            .query_row("SELECT v FROM meta WHERE k = 'check'", [], |r| r.get(0))
            .optional()
            .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        match verify_check_blob(key, sealed) {
            Err(e) => Ok(Probe::Done(Err(ApiError(StatusCode::CONFLICT, e)))),
            Ok(false) => Ok(Probe::NeedSeed(f)),
            Ok(true) => Ok(Probe::Done(f(c))),
        }
    })?;
    match first {
        Probe::Done(res) => res,
        Probe::NeedSeed(f) => {
            pool.write(|c| check_key(c, key).map_err(|e| ApiError(StatusCode::CONFLICT, e)))?;
            pool.read(f)
        }
    }
}

fn ready() -> Res<[u8; 32]> {
    if !crate::claim::password_set() {
        return Err(ApiError(StatusCode::CONFLICT, "Set an app password first. The Vault asks for it before it shows a password.".into()));
    }
    load_key().ok_or_else(|| ApiError(StatusCode::CONFLICT, "The Vault key is not set up on this server yet.".into()))
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub site: String,
    pub username: String,
    /// "you", "import" or "bot:<name>".
    pub source: String,
    /// False for an entry a Bot added that the user has not opened yet.
    pub reviewed: bool,
    pub updated: i64,
}

pub fn put(c: &Connection, key: &[u8; 32], e: &Entry, source: &str, reviewed: bool) -> rusqlite::Result<String> {
    let id = crate::random_bytes(12).iter().map(|b| format!("{b:02x}")).collect::<String>();
    let now = crate::db::now();
    let blob = seal(key, &id, &serde_json::to_vec(e).unwrap_or_default());
    c.execute("INSERT INTO entries (id, blob, source, reviewed, created, updated) VALUES (?, ?, ?, ?, ?, ?)", params![id, blob, source, reviewed as i64, now, now])?;
    Ok(id)
}

pub fn get_entry(c: &Connection, key: &[u8; 32], id: &str) -> Option<(Entry, String, bool, i64)> {
    let (blob, source, reviewed, updated): (Vec<u8>, String, i64, i64) =
        c.query_row("SELECT blob, source, reviewed, updated FROM entries WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional().ok()??;
    let e: Entry = serde_json::from_slice(&open(key, id, &blob)?).ok()?;
    Some((e, source, reviewed != 0, updated))
}

pub fn all(c: &Connection, key: &[u8; 32]) -> Vec<(String, Entry, String, bool, i64)> {
    let Ok(mut st) = c.prepare("SELECT id, blob, source, reviewed, updated FROM entries") else { return vec![] };
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?, r.get::<_, i64>(4)?)));
    let mut out: Vec<_> = rows
        .map(|rows| {
            rows.flatten()
                .filter_map(|(id, blob, src, rev, upd)| {
                    let e: Entry = serde_json::from_slice(&open(key, &id, &blob)?).ok()?;
                    Some((id, e, src, rev != 0, upd))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|(_, e, ..)| e.name.to_lowercase());
    out
}

fn item(t: &(String, Entry, String, bool, i64)) -> Item {
    Item { id: t.0.clone(), name: t.1.name.clone(), site: t.1.site.clone(), username: t.1.username.clone(), source: t.2.clone(), reviewed: t.3, updated: t.4 }
}

// ---------------------------------------------------------------- Step-up: the app password again

static GRANTS: Mutex<Vec<(String, i64)>> = Mutex::new(Vec::new());
static FAILS: Mutex<u32> = Mutex::new(0);

fn grant_ok(h: &HeaderMap) -> bool {
    let Some(t) = h.get("x-vault-grant").and_then(|v| v.to_str().ok()) else { return false };
    let now = crate::db::now();
    let mut g = GRANTS.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(_, until)| *until > now);
    g.iter().any(|(tok, _)| crate::same(tok.as_bytes(), t.as_bytes()))
}

fn need_grant(h: &HeaderMap) -> Res<()> {
    if grant_ok(h) {
        Ok(())
    } else {
        Err(ApiError(StatusCode::FORBIDDEN, "Type your app password to do this".into()))
    }
}

fn no_store(v: Value) -> Response {
    ([(header::CACHE_CONTROL, "no-store")], Json(v)).into_response()
}

static UNLOCK_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static BLOCKED_UNTIL: Mutex<i64> = Mutex::new(0);

async fn unlock(Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Response, ApiError> {
    user_only(caller)?;
    ready()?;
    // One guess at a time, so parallel requests cannot beat the delay; ten misses in a row block for a minute.
    let _one_at_a_time = UNLOCK_LOCK.lock().await;
    if *BLOCKED_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) > crate::db::now() {
        return Err(ApiError(StatusCode::TOO_MANY_REQUESTS, "Too many tries. Wait a minute and try again.".into()));
    }
    let given = v["password"].as_str().unwrap_or("");
    // The one password check is in claim.rs: the systemd credential, or the password the owner chose on the claim screen.
    if crate::claim::password_set() && crate::claim::auth_ok_async(given.as_bytes().to_vec()).await {
        *FAILS.lock().unwrap_or_else(|e| e.into_inner()) = 0;
        let token: String = crate::random_bytes(32).iter().map(|b| format!("{b:02x}")).collect();
        let mut g = GRANTS.lock().unwrap_or_else(|e| e.into_inner());
        let now = crate::db::now();
        g.retain(|(_, until)| *until > now);
        g.push((token.clone(), now + GRANT_MS));
        return Ok(no_store(json!({ "grant": token, "seconds": GRANT_MS / 1000 })));
    }
    let wait = {
        let mut f = FAILS.lock().unwrap_or_else(|e| e.into_inner());
        *f = f.saturating_add(1);
        if *f >= 10 {
            *BLOCKED_UNTIL.lock().unwrap_or_else(|e| e.into_inner()) = crate::db::now() + 60_000;
            *f = 0;
        }
        (*f as u64 * 500).max(500).min(5000)
    };
    tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
    Err(ApiError(StatusCode::FORBIDDEN, "That is not the app password".into()))
}

// ---------------------------------------------------------------- User routes

async fn status(Extension(caller): Extension<Caller>) -> Res {
    user_only(caller)?;
    let no_password = !crate::claim::password_set();
    Ok(Json(match ready() {
        Ok(_) => json!({ "ready": true }),
        Err(ApiError(_, why)) => json!({ "ready": false, "why": why, "reason": if no_password { "no_password" } else { "no_key" } }),
    }))
}

async fn list(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Res {
    user_only(caller)?;
    let key = ready()?;
    read_store(&app, &key, |c| Ok(Json(json!({ "items": all(c, &key).iter().map(item).collect::<Vec<_>>() }))))
}

async fn add(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(e): Json<Entry>) -> Res {
    user_only(caller)?;
    let key = ready()?;
    let mut e = e;
    clean(&mut e)?;
    if e.password.is_empty() {
        return Err(bad("Fill in the password"));
    }
    let id = with_store(&app, &key, |c| put(c, &key, &e, "you", true).map_err(|_| bad("The Vault could not save this")))?;
    activity::log(&app, None, "control", &format!("Vault: you added a password for {}.", host_or_name(&e)), None, None);
    Ok(Json(json!({ "id": id })))
}

fn host_or_name(e: &Entry) -> String {
    let h = host_of(&e.site);
    if h.is_empty() { e.name.clone() } else { h }
}

/// One entry without its password or note. Opening a Bot's new entry marks it as seen.
async fn one(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    let key = ready()?;
    with_store(&app, &key, |c| {
        let (e, source, reviewed, updated) = get_entry(c, &key, &id).ok_or_else(|| not_found("Password"))?;
        if !reviewed {
            let _ = c.execute("UPDATE entries SET reviewed = 1 WHERE id = ?", [&id]);
        }
        let it = Item { id: id.clone(), name: e.name, site: e.site, username: e.username, source, reviewed, updated };
        Ok(Json(json!(it)))
    })
}

/// The password and the note, after the app password was typed.
async fn secret(State(app): State<AppState>, Extension(caller): Extension<Caller>, headers: HeaderMap, UrlPath(id): UrlPath<String>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let key = ready()?;
    need_grant(&headers)?;
    let e = read_store(&app, &key, |c| get_entry(c, &key, &id).map(|t| t.0).ok_or_else(|| not_found("Password")))?;
    activity::log(&app, None, "control", &format!("Vault: you showed the password for {}.", host_or_name(&e)), None, None);
    Ok(no_store(json!({ "password": e.password, "note": e.note })))
}

async fn update(State(app): State<AppState>, Extension(caller): Extension<Caller>, headers: HeaderMap, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let key = ready()?;
    // Any change needs the app password, the same as showing a password.
    need_grant(&headers)?;
    let updated = with_store(&app, &key, |c| {
        let (mut e, ..) = get_entry(c, &key, &id).ok_or_else(|| not_found("Password"))?;
        for (field, slot) in [("name", &mut e.name), ("site", &mut e.site), ("username", &mut e.username), ("password", &mut e.password), ("note", &mut e.note)] {
            if let Some(s) = v[field].as_str() {
                *slot = s.to_string();
            }
        }
        clean(&mut e)?;
        if e.password.is_empty() {
            return Err(bad("Fill in the password"));
        }
        let blob = seal(&key, &id, &serde_json::to_vec(&e).unwrap_or_default());
        // A user's edit always counts as seen.
        c.execute("UPDATE entries SET blob = ?, updated = ?, reviewed = 1 WHERE id = ?", params![blob, crate::db::now(), id]).map_err(|_| bad("The Vault could not save this"))?;
        Ok(e)
    })?;
    activity::log(&app, None, "control", &format!("Vault: you changed the password entry for {}.", host_or_name(&updated)), None, None);
    Ok(Json(json!({ "ok": true })))
}

async fn remove(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    let key = ready()?;
    let gone = with_store(&app, &key, |c| {
        let e = get_entry(c, &key, &id).map(|t| t.0).ok_or_else(|| not_found("Password"))?;
        c.execute("DELETE FROM entries WHERE id = ?", [&id]).map_err(|_| bad("The Vault could not delete this"))?;
        Ok(e)
    })?;
    let name = host_or_name(&gone);
    activity::log(&app, None, "control", &format!("Vault: you deleted the password for {name}."), None, None);
    Ok(Json(json!({ "removed": id })))
}

// ---------------------------------------------------------------- Bots: add and list names only

const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789-_.!#$%*+=?";

/// A strong random password. Rejection sampling keeps every character equally likely.
pub fn generate(len: usize) -> String {
    let limit = 256 - (256 % ALPHABET.len());
    let mut out = String::new();
    while out.len() < len {
        for b in crate::random_bytes(32) {
            if (b as usize) < limit && out.len() < len {
                out.push(ALPHABET[b as usize % ALPHABET.len()] as char);
            }
        }
    }
    out
}

async fn bot_new(State(app): State<AppState>, Json(v): Json<Value>) -> Res<String> {
    let bot = from_bot(&app, &v)?;
    let key = ready()?;
    let mut e = Entry {
        name: v["name"].as_str().unwrap_or("").to_string(),
        site: v["site"].as_str().unwrap_or("").to_string(),
        username: v["username"].as_str().unwrap_or("").to_string(),
        password: generate(24),
        note: String::new(),
    };
    clean(&mut e)?;
    if e.site.is_empty() {
        return Err(bad("Give the site, like https://example.com"));
    }
    let name = e.name.clone();
    let source = format!("bot:{}", bot.name);
    with_store(&app, &key, |c| put(c, &key, &e, &source, false).map_err(|_| bad("The Vault could not save this")))?;
    activity::log(&app, Some(&bot.id), "control", &format!("Vault: {} added a new password for {}.", bot.name, host_or_name(&e)), None, None);
    Ok(format!("Saved in the Vault as \"{name}\". The Vault made the password. You can't read it and you don't need to: the user will check it and can show it from the Vault page."))
}

async fn bot_list(State(app): State<AppState>, Json(v): Json<Value>) -> Res<String> {
    from_bot(&app, &v)?;
    let key = ready()?;
    let items = read_store(&app, &key, |c| Ok(all(c, &key)))?;
    if items.is_empty() {
        return Ok("The Vault is empty.".into());
    }
    // Names and sites only: never a user name or a password.
    Ok(items.iter().map(|(_, e, ..)| format!("{} ({})", e.name, host_of(&e.site))).collect::<Vec<_>>().join("\n"))
}

/// Picks the one entry a Bot means by a name or a site: an exact name first, then the same site.
/// A user name narrows it when two entries share a name or a site (every Chrome import does).
/// More than one match is an error that lists the entries, so the Bot can say which.
pub fn find_login<'a>(items: &'a [(String, Entry, String, bool, i64)], query: &str, user: Option<&str>) -> Result<&'a Entry, String> {
    let mut q = query.trim().to_lowercase();
    if q.is_empty() {
        return Err("Give the name or the site of the login".into());
    }
    // `vault-list` prints "name (site)". A Bot often hands that whole line back, so take the name part.
    if !items.iter().any(|t| t.1.name.to_lowercase() == q) {
        if let Some(cut) = q.rfind(" (").filter(|_| q.ends_with(')')) {
            q.truncate(cut);
        }
    }
    let u = user.map(|u| u.trim().to_lowercase()).filter(|u| !u.is_empty());
    let usable = |e: &&Entry| !e.username.is_empty() && !e.password.is_empty() && u.as_ref().is_none_or(|u| e.username.to_lowercase() == *u);
    let by_name: Vec<&Entry> = items.iter().map(|t| &t.1).filter(|e| e.name.to_lowercase() == q).filter(usable).collect();
    let hits = if by_name.is_empty() {
        let host = host_of(&q);
        items.iter().map(|t| &t.1).filter(|e| !host.is_empty() && host_of(&e.site) == host).filter(usable).collect()
    } else {
        by_name
    };
    match hits.as_slice() {
        [] => Err(format!("No login with a user name and password for '{query}' in the Vault. Use `vault-list` to see the names, or ask the user to add it.")),
        [one] => Ok(one),
        many => Err(format!(
            "More than one login matches '{query}': {}. Run again with the user name as a second argument, like `vault-login '{query}' '<user name>'`.",
            many.iter().map(|e| format!("{} ({})", e.name, e.username)).collect::<Vec<_>>().join(", ")
        )),
    }
}

/// The login page and the entry for what a Bot asked for.
pub fn login_for(items: &[(String, Entry, String, bool, i64)], query: &str, user: Option<&str>) -> Result<(String, Entry), String> {
    let e = find_login(items, query, user)?.clone();
    let site = e.site.trim().to_string();
    let url = if site.contains("://") { site } else { format!("https://{site}") };
    Ok((url, e))
}

/// Signs the Bot in with a Vault entry. The server does the whole thing, so the Bot never runs the sign-in
/// itself: it copies the one entry into the browser tool's sign-in store under a throwaway name (password by
/// pipe), runs `agent-browser auth login` in the Bot's own browser, and removes the copy again, whatever the
/// outcome. The copy exists for seconds, not for good.
async fn bot_login(State(app): State<AppState>, Json(v): Json<Value>) -> Res<String> {
    let bot = from_bot(&app, &v)?;
    let key = ready()?;
    let query = v["login"].as_str().unwrap_or("").to_string();
    let user = v["user"].as_str().map(String::from);
    let (url, e, entry_id) = with_store(&app, &key, |c| {
        let items = all(c, &key);
        let (url, e) = login_for(&items, &query, user.as_deref()).map_err(|m| bad(m))?;
        let (id, updated) = items.iter().find(|t| t.1.name == e.name && t.1.site == e.site && t.1.username == e.username).map(|t| (t.0.clone(), t.4)).unwrap_or_default();
        typed_hold(&id, updated, &bot.name).map_err(|m| bad(m))?;
        Ok((url, e, id))
    })?;
    let mut hold = HoldGuard(Some(entry_id.clone()));
    // Banks, brokers and payment apps are look-only for a Bot, so a Bot never signs in to one on its own.
    if crate::review::is_financial(&host_of(&url)) || crate::review::is_financial(&host_of(&e.site)) {
        return Err(bad("This is a financial app. Bots only look at those, so the user signs in there. Tell the user in one line."));
    }
    // With screens off, Bots use the tool's default browser, which is what an empty environment reaches.
    let env = match app.browser_env(&bot.id).await {
        Some(env) => env,
        None if app.screens.is_none() => Default::default(),
        None => return Err(bad("Your browser isn't open yet. Open the site's page with `agent-browser open <address>` first, then run this again.")),
    };
    // The page first: where the browser really lands decides, not the address in the entry.
    let landed = crate::vault::open_page(&url, &env).await.map_err(|m| bad(m))?;
    if crate::review::is_financial(&host_of(&landed)) {
        return Err(bad("This is a financial app. Bots only look at those, so the user signs in there. Tell the user in one line."));
    }
    let name = format!("vl-{}", crate::random_bytes(5).iter().map(|b| format!("{b:02x}")).collect::<String>());
    // Its own task: if the Bot's request is cut half way, the copy of the password is still removed.
    let (n2, u2, user2, pw2, id2, bot2) = (name.clone(), url.clone(), e.username.clone(), e.password.clone(), entry_id.clone(), bot.id.clone());
    hold.0 = None; // from here the spawned task owns the hold: it stays once the typing has been tried
    let result = tokio::spawn(async move {
        let r = match crate::vault::save(&n2, &u2, &user2, &pw2).await {
            Ok(()) => {
                note_typed_in(&bot2);
                crate::vault::arm_clear(&env).await;
                crate::vault::sign_in(&n2, &env).await
            }
            Err(m) => {
                release_hold(&id2);
                Err(m)
            }
        };
        crate::vault::forget(&n2).await;
        crate::vault::clear_traces(&env).await;
        r
    })
    .await
    .unwrap_or_else(|_| Err("The sign-in was cut short".into()));
    result.map_err(|m| bad(m))?;
    activity::log(&app, Some(&bot.id), "control", &format!("Vault: {} typed the login for {} on its screen.", bot.name, host_or_name(&e)), None, None);
    Ok(format!(
        "Typed the user name and password for {} and pressed sign in. Take a snapshot to see if it worked. If the page says the password is wrong or still shows the form, do not try again. Tell the user what you see. If it asks for a code, a CAPTCHA or a passkey, run `handoff`.",
        crate::vault::host(&url)
    ))
}

// ---------------------------------------------------------------- CSV

/// A CSV file as rows of fields: quoted fields, doubled quotes, line breaks inside quotes, a byte-order mark.
pub fn parse_csv(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // Some programs in some countries write ; or tabs. Pick the most common one on the first line.
    let first = text.lines().next().unwrap_or("");
    let delim = [',', ';', '\t'].into_iter().max_by_key(|d| first.matches(*d).count()).filter(|d| first.contains(*d)).unwrap_or(',');
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            c if c == delim => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            c => field.push(c),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| !(r.len() == 1 && r[0].trim().is_empty()));
    rows
}

fn norm(h: &str) -> String {
    h.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Mapping {
    pub site: Option<usize>,
    pub name: Option<usize>,
    pub username: Option<usize>,
    pub password: Option<usize>,
    pub note: Option<usize>,
    pub kind: Option<usize>,
}

/// Finds the columns by the header words the common password managers use.
pub fn guess_mapping(headers: &[String]) -> Mapping {
    let h: Vec<String> = headers.iter().map(|x| norm(x)).collect();
    let find = |names: &[&str]| h.iter().position(|x| names.contains(&x.as_str()));
    // KeePass 2 writes "Account" for the title and "Login Name" for the user name.
    Mapping {
        site: find(&["url", "website", "loginuri", "uri", "link", "address", "websiteurl", "loginurl"]),
        name: find(&["name", "title", "account", "accountname"]),
        username: find(&["username", "loginusername", "loginname", "user", "login", "email", "userid"]),
        password: find(&["password", "loginpassword", "pass", "pwd"]),
        note: find(&["note", "notes", "extra", "comments", "comment"]),
        kind: find(&["type"]),
    }
}

/// A label for the screen: which program the file seems to come from. Only a hint; the import goes by columns.
pub fn guess_format(headers: &[String]) -> &'static str {
    let h: HashSet<String> = headers.iter().map(|x| norm(x)).collect();
    let has = |k: &str| h.contains(k);
    if has("loginuri") && has("loginpassword") {
        "Bitwarden"
    } else if has("grouping") {
        "LastPass"
    } else if has("httprealm") || has("formactionorigin") {
        "Firefox"
    } else if has("otpauth") && has("title") && has("notes") {
        "Apple Passwords or 1Password"
    } else if has("otpsecret") || has("otpurl") {
        "Dashlane"
    } else if has("loginname") && has("website") {
        "KeePass"
    } else if has("name") && has("url") && has("username") && has("password") {
        "Google, Chrome or Edge"
    } else {
        "A CSV file"
    }
}

#[derive(Debug, PartialEq)]
pub struct Analysis {
    pub format: &'static str,
    pub headers: Vec<String>,
    pub mapping: Mapping,
    pub rows: Vec<Entry>,
    /// Rows left out: no password, or not a login (a Bitwarden card or note).
    pub unreadable: usize,
    pub needs_mapping: bool,
}

pub fn analyze(text: &str, forced: Option<Mapping>) -> Result<Analysis, String> {
    let mut rows = parse_csv(text);
    if rows.len() < 2 {
        return Err("This file has no passwords in it".into());
    }
    if rows.len() - 1 > ROWS_MAX {
        return Err(format!("This file has more than {ROWS_MAX} rows. Split it and import it in parts."));
    }
    let headers = rows.remove(0);
    let mapping = forced.unwrap_or_else(|| guess_mapping(&headers));
    let usable = mapping.password.is_some() && (mapping.site.is_some() || mapping.name.is_some());
    let format = guess_format(&headers);
    if !usable {
        return Ok(Analysis { format, headers, mapping, rows: vec![], unreadable: 0, needs_mapping: true });
    }
    let cell = |r: &Vec<String>, i: Option<usize>| i.and_then(|i| r.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
    let (mut out, mut unreadable) = (Vec::new(), 0);
    for r in &rows {
        let kind = cell(r, mapping.kind);
        let mut e = Entry { name: cell(r, mapping.name), site: cell(r, mapping.site), username: cell(r, mapping.username), password: r.get(mapping.password.unwrap()).cloned().unwrap_or_default(), note: cell(r, mapping.note) };
        if ["note", "securenote", "secure note", "card", "identity"].contains(&kind.to_lowercase().as_str()) || e.password.is_empty() || clean(&mut e).is_err() {
            unreadable += 1;
            continue;
        }
        out.push(e);
    }
    Ok(Analysis { format, headers, mapping, rows: out, unreadable, needs_mapping: false })
}

/// Splits the file's rows into new ones and ones already in the Vault (or repeated in the file): same site and user name.
pub fn split_new(existing: &[(String, Entry, String, bool, i64)], rows: Vec<Entry>) -> (Vec<Entry>, usize) {
    let k = |e: &Entry| {
        let h = host_of(&e.site);
        (if h.is_empty() { e.name.to_lowercase() } else { h }, e.username.to_lowercase())
    };
    let mut seen: HashSet<(String, String)> = existing.iter().map(|t| k(&t.1)).collect();
    let (mut fresh, mut dup) = (Vec::new(), 0);
    for e in rows {
        if seen.insert(k(&e)) {
            fresh.push(e);
        } else {
            dup += 1;
        }
    }
    (fresh, dup)
}

pub fn to_csv(items: &[Entry]) -> String {
    fn q(s: &str) -> String {
        if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
    }
    let mut out = String::from("name,url,username,password,note\r\n");
    for e in items {
        out.push_str(&[&e.name, &e.site, &e.username, &e.password, &e.note].map(|s| q(s)).join(","));
        out.push_str("\r\n");
    }
    out
}

async fn import(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let key = ready()?;
    let text = v["text"].as_str().unwrap_or("");
    if text.len() > IMPORT_MAX {
        return Err(bad("This file is bigger than 10 MB"));
    }
    let forced: Option<Mapping> = serde_json::from_value(v["mapping"].clone()).ok().filter(|m: &Mapping| m.password.is_some());
    let a = analyze(text, forced).map_err(bad)?;
    if a.needs_mapping {
        return Ok(Json(json!({ "needsMapping": true, "format": a.format, "headers": a.headers, "mapping": a.mapping })));
    }
    let commit = v["commit"].as_bool() == Some(true);
    let total = a.rows.len() + a.unreadable;
    let unreadable = a.unreadable;
    let (format, headers, mapping) = (a.format, a.headers.clone(), a.mapping);
    // One lock for the check and the insert, so two imports at once cannot both add the same rows.
    let rows = a.rows;
    let (samples, n, dup) = with_store(&app, &key, |c| {
        let (fresh, dup) = split_new(&all(c, &key), rows);
        let samples: Vec<Value> = fresh.iter().take(3).map(|e| json!({ "site": host_or_name(e), "username": e.username })).collect();
        if commit {
            c.execute_batch("BEGIN").map_err(|_| bad("The Vault could not save the import. Nothing was added."))?;
            for e in &fresh {
                if put(c, &key, e, "import", true).is_err() {
                    let _ = c.execute_batch("ROLLBACK");
                    return Err(bad("The Vault could not save the import. Nothing was added."));
                }
            }
            if c.execute_batch("COMMIT").is_err() {
                let _ = c.execute_batch("ROLLBACK");
                return Err(bad("The Vault could not save the import. Nothing was added."));
            }
        }
        Ok((samples, fresh.len(), dup))
    })?;
    if commit {
        activity::log(&app, None, "control", &format!("Vault: you imported {n} passwords from a file."), None, None);
    }
    Ok(Json(json!({ "format": format, "headers": headers, "mapping": mapping, "total": total, "new": n, "duplicates": dup, "unreadable": unreadable, "samples": samples, "imported": commit })))
}

async fn export(State(app): State<AppState>, Extension(caller): Extension<Caller>, headers: HeaderMap) -> Result<Response, ApiError> {
    user_only(caller)?;
    let key = ready()?;
    need_grant(&headers)?;
    let rows: Vec<Entry> = read_store(&app, &key, |c| Ok(all(c, &key).into_iter().map(|t| t.1).collect()))?;
    activity::log(&app, None, "control", &format!("Vault: you exported {} passwords.", rows.len()), None, None);
    Ok(no_store(json!({ "csv": to_csv(&rows), "count": rows.len() })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> [u8; 32] {
        key_from(b"0123456789abcdef0123456789abcdef-test").unwrap()
    }
    fn tmp() -> Connection {
        Connection::open_in_memory().and_then(|c| {
            c.execute_batch("CREATE TABLE entries (id TEXT PRIMARY KEY, blob BLOB NOT NULL, source TEXT NOT NULL DEFAULT 'you', reviewed INTEGER NOT NULL DEFAULT 1, created INTEGER NOT NULL, updated INTEGER NOT NULL);").map(|_| c)
        })
        .unwrap()
    }
    fn e(site: &str, user: &str, pass: &str) -> Entry {
        Entry { name: String::new(), site: site.into(), username: user.into(), password: pass.into(), note: String::new() }
    }

    #[test]
    fn a_bot_finds_the_login_it_means() {
        let item = |name: &str, site: &str, user: &str, pass: &str| ("id".to_string(), Entry { name: name.into(), site: site.into(), username: user.into(), password: pass.into(), note: String::new() }, "you".to_string(), true, 0i64);
        let items = vec![
            item("LinkedIn", "https://www.linkedin.com/login", "rob", "pw1"),
            item("Gmail work", "https://mail.google.com", "a", "pw2"),
            item("Gmail home", "https://mail.google.com", "b", "pw3"),
            item("Note only", "https://notes.example.com", "", ""),
        ];
        assert_eq!(find_login(&items, "linkedin", None).unwrap().username, "rob");
        assert_eq!(find_login(&items, "linkedin.com", None).unwrap().name, "LinkedIn");
        assert_eq!(find_login(&items, "Gmail home", None).unwrap().username, "b");
        assert_eq!(find_login(&items, "LinkedIn (www.linkedin.com)", None).unwrap().name, "LinkedIn");
        assert!(find_login(&items, "mail.google.com", None).unwrap_err().contains("More than one"));
        assert_eq!(find_login(&items, "mail.google.com", Some("B")).unwrap().name, "Gmail home");
        assert!(find_login(&items, "mail.google.com", Some("c")).is_err());
        assert!(find_login(&items, "notes.example.com", None).unwrap_err().contains("No login"));
        assert!(find_login(&items, "nothing", None).is_err());
        assert!(find_login(&items, " ", None).is_err());
    }

    #[test]
    fn a_bank_login_is_look_only_for_a_bot() {
        for site in ["https://www.bbva.mx/login", "https://online.banorte.com", "paypal.com", "https://secure.bankofamerica.com/login"] {
            assert!(crate::review::is_financial(&host_of(site)), "{site}");
        }
        for site in ["https://www.linkedin.com/login", "https://accounts.google.com", "http://127.0.0.1:4311/login"] {
            assert!(!crate::review::is_financial(&host_of(site)), "{site}");
        }
    }

    #[test]
    fn two_entries_with_one_name_are_told_apart_by_user_name() {
        let mk = |u: &str| ("id".to_string(), Entry { name: "accounts.google.com".into(), site: "https://accounts.google.com".into(), username: u.into(), password: "pw".into(), note: String::new() }, "import".to_string(), true, 0i64);
        let items = vec![mk("one@example.com"), mk("two@example.com")];
        assert!(login_for(&items, "accounts.google.com", None).unwrap_err().contains("More than one"));
        assert_eq!(login_for(&items, "accounts.google.com", Some("TWO@example.com")).unwrap().1.username, "two@example.com");
        assert_eq!(login_for(&items, "accounts.google.com", Some("one@example.com")).unwrap().0, "https://accounts.google.com");
    }

    #[tokio::test]
    async fn vault_login_hands_the_password_to_the_sign_in_store_by_pipe_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("vl-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("log.txt");
        let script = dir.join("agent-browser");
        std::fs::write(&script, format!("#!/bin/sh\necho \"ARGS: $@\" >> {l}\nif [ \"$1 $2\" = \"auth save\" ]; then read pw; echo \"STDIN: $pw\" >> {l}; fi\nif [ \"$1 $2\" = \"get url\" ]; then echo https://www.example.com/login; fi\n", l = log.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        unsafe { std::env::set_var("PATH", format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default())) };
        let c = tmp();
        let k = key();
        let mut entry = e("www.example.com/login", "rob@example.com", "s3cret-pw");
        entry.name = "My Example".into();
        put(&c, &k, &entry, "you", true).unwrap();
        let (url, found) = login_for(&all(&c, &k), "example.com", None).unwrap();
        assert_eq!(url, "https://www.example.com/login");
        let landed = crate::vault::open_page(&url, &std::collections::HashMap::new()).await.unwrap();
        assert_eq!(landed, "https://www.example.com/login");
        crate::vault::save("vl-test", &url, &found.username, &found.password).await.unwrap();
        crate::vault::sign_in("vl-test", &std::collections::HashMap::new()).await.unwrap();
        crate::vault::forget("vl-test").await;
        let out = std::fs::read_to_string(&log).unwrap();
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "ARGS: open https://www.example.com/login", "{out}");
        assert_eq!(lines[1], "ARGS: get url", "{out}");
        assert_eq!(lines[2], "ARGS: auth save vl-test --url https://www.example.com/login --username rob@example.com --password-stdin", "{out}");
        assert_eq!(lines[3], "STDIN: s3cret-pw", "{out}");
        assert_eq!(lines[4], "ARGS: auth login vl-test --no-navigate", "{out}");
        assert_eq!(lines[5], "ARGS: auth delete vl-test", "{out}");
        assert!(!lines.iter().any(|l| l.starts_with("ARGS") && l.contains("s3cret-pw")), "the password must never be on a command line: {out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_login_the_server_just_typed_is_held_until_the_entry_is_saved_again() {
        assert!(typed_hold("e-hold-test", 100, "Bot").is_ok());
        // A second sign-in started right away is refused (the first reserved the entry).
        assert!(typed_hold("e-hold-test", 100, "Bot").unwrap_err().contains("do not try again"));
        assert!(typed_hold("e-hold-test", 100, "Bot").unwrap_err().contains("If you are signed in, carry on"));
        // Given back when nothing was typed: a new try goes through.
        release_hold("e-hold-test");
        assert!(typed_hold("e-hold-test", 100, "Bot").is_ok());
        assert!(typed_hold("e-hold-test", 100, "Bot").is_err());
        // Another entry is not held.
        assert!(typed_hold("e-other", 100, "Bot").is_ok());
        // Saving the password again (the entry's updated time moves past the typing) clears the hold.
        assert!(typed_hold("e-hold-test", crate::db::now() + 1000, "Bot").is_ok());
    }

    #[test]
    fn a_users_login_never_gets_the_server_copy_prefix() {
        assert_eq!(crate::vault::user_slug("VL Netflix"), "my-vl-netflix");
        assert_eq!(crate::vault::user_slug("Netflix"), "netflix");
        assert_eq!(crate::vault::slug(&crate::vault::user_slug("vl-x")), crate::vault::user_slug("vl-x"));
    }

    #[test]
    fn short_keys_are_refused() {
        assert!(key_from(b"too short").is_none());
        assert!(key().len() == 32);
    }

    #[test]
    fn seal_round_trip_and_tamper() {
        let k = key();
        let sealed = seal(&k, "abc", b"secret");
        assert_eq!(open(&k, "abc", &sealed).as_deref(), Some(&b"secret"[..]));
        // Another id, another key, or a changed byte: nothing opens.
        assert!(open(&k, "abd", &sealed).is_none());
        assert!(open(&key_from(b"another key another key another key").unwrap(), "abc", &sealed).is_none());
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(open(&k, "abc", &bad).is_none());
    }

    #[test]
    fn a_row_copied_to_another_id_does_not_open() {
        let (c, k) = (tmp(), key());
        let a = put(&c, &k, &e("https://a.com", "u", "pw-a"), "you", true).unwrap();
        let b = put(&c, &k, &e("https://b.com", "u", "pw-b"), "you", true).unwrap();
        let blob: Vec<u8> = c.query_row("SELECT blob FROM entries WHERE id = ?", [&a], |r| r.get(0)).unwrap();
        c.execute("UPDATE entries SET blob = ? WHERE id = ?", params![blob, b]).unwrap();
        assert!(get_entry(&c, &k, &b).is_none());
        assert!(get_entry(&c, &k, &a).is_some());
    }

    #[test]
    fn nothing_readable_is_stored() {
        let (c, k) = (tmp(), key());
        put(&c, &k, &e("https://canary.example", "canary-user", "CANARY-PASSWORD-123"), "you", true).unwrap();
        let blob: Vec<u8> = c.query_row("SELECT blob FROM entries", [], |r| r.get(0)).unwrap();
        for needle in ["CANARY-PASSWORD-123", "canary-user", "canary.example"] {
            assert!(!blob.windows(needle.len()).any(|w| w == needle.as_bytes()), "{needle} found in the stored bytes");
        }
    }

    #[test]
    fn generated_passwords_are_strong_and_different() {
        let (a, b) = (generate(24), generate(24));
        assert_eq!(a.len(), 24);
        assert_ne!(a, b);
        assert!(a.bytes().all(|c| ALPHABET.contains(&c)));
    }

    #[test]
    fn csv_quotes_newlines_and_bom() {
        let t = "\u{feff}name,url,username,password,note\r\n\"A, Inc\",https://a.com,me,\"pa\"\"ss\",\"line 1\nline 2\"\r\n\r\nb,https://b.com,you,x,\r\n";
        let r = parse_csv(t);
        assert_eq!(r.len(), 3);
        assert_eq!(r[1], vec!["A, Inc", "https://a.com", "me", "pa\"ss", "line 1\nline 2"]);
        assert_eq!(r[2][4], "");
    }

    fn headers(s: &str) -> Vec<String> {
        s.split(',').map(String::from).collect()
    }

    #[test]
    fn each_format_is_recognized_by_its_columns() {
        let cases = [
            ("name,url,username,password,note", "Google, Chrome or Edge"),
            ("folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp", "Bitwarden"),
            ("url,username,password,totp,extra,name,grouping,fav", "LastPass"),
            ("Title,URL,Username,Password,Notes,OTPAuth", "Apple Passwords or 1Password"),
            ("Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes", "Apple Passwords or 1Password"),
            ("url,username,password,httpRealm,formActionOrigin,guid,timeCreated,timeLastUsed,timePasswordChanged", "Firefox"),
            ("username,username2,username3,title,password,note,url,category,otpSecret", "Dashlane"),
        ];
        for (h, want) in cases {
            assert_eq!(guess_format(&headers(h)), want, "{h}");
            let m = guess_mapping(&headers(h));
            assert!(m.password.is_some(), "password column in {h}");
            assert!(m.site.is_some() || m.name.is_some(), "site or name in {h}");
        }
    }

    #[test]
    fn keepass_two_maps_account_and_login_name() {
        let m = guess_mapping(&headers("Account,Login Name,Password,Web Site,Comments"));
        assert_eq!((m.name, m.username, m.password, m.site, m.note), (Some(0), Some(1), Some(2), Some(3), Some(4)));
    }

    #[test]
    fn bitwarden_cards_and_notes_are_left_out() {
        let t = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n,,login,Stripe,,,0,https://stripe.com,me,pw1,\n,,note,A note,hello,,0,,,,\n,,login,Empty,,,0,https://e.com,me,,\n";
        let a = analyze(t, None).unwrap();
        assert_eq!(a.rows.len(), 1);
        assert_eq!(a.unreadable, 2);
        assert_eq!(a.rows[0].name, "Stripe");
    }

    #[test]
    fn unknown_columns_ask_for_a_mapping() {
        let a = analyze("a,b,c\n1,2,3\n", None).unwrap();
        assert!(a.needs_mapping);
        let m = Mapping { site: Some(0), username: Some(1), password: Some(2), ..Default::default() };
        let a = analyze("a,b,c\nhttps://x.com,me,pw\n", Some(m)).unwrap();
        assert_eq!(a.rows.len(), 1);
        assert_eq!(a.rows[0].password, "pw");
    }

    #[test]
    fn duplicates_are_found_in_the_vault_and_in_the_file() {
        let existing = vec![("1".to_string(), e("https://www.Stripe.com/login", "Me@x.com", "p"), "you".to_string(), true, 0)];
        let rows = vec![e("https://stripe.com", "me@x.com", "p2"), e("https://new.com", "a", "p"), e("https://new.com", "A", "p")];
        let (fresh, dup) = split_new(&existing, rows);
        assert_eq!((fresh.len(), dup), (1, 2));
    }

    #[test]
    fn passwords_that_look_like_formulas_stay_exact_on_export() {
        let rows = vec![Entry { name: "n".into(), site: "https://a.com".into(), username: "u".into(), password: "=cmd|' /C calc'!A0,\"x\"".into(), note: "a\nb".into() }];
        let csv = to_csv(&rows);
        let back = parse_csv(&csv);
        assert_eq!(back[1][3], rows[0].password);
        assert_eq!(back[1][4], "a\nb");
    }

    #[test]
    fn empty_and_huge_files() {
        assert!(analyze("", None).is_err());
        assert!(analyze("name,url,username,password\n", None).is_err());
        let mut big = String::from("name,url,username,password\n");
        for i in 0..(ROWS_MAX + 1) {
            big.push_str(&format!("n{i},https://a{i}.com,u,p\n"));
        }
        assert!(analyze(&big, None).is_err());
    }

    #[test]
    fn host_rules() {
        assert_eq!(host_of("https://www.Example.com/login?x=1"), "example.com");
        assert_eq!(host_of("example.com/path"), "example.com");
    }

    #[test]
    fn clean_fills_the_name() {
        let mut x = e("https://www.stripe.com", "me", "p");
        clean(&mut x).unwrap();
        assert_eq!(x.name, "stripe.com");
        assert!(clean(&mut e("", "me", "p")).is_err());
    }

    #[test]
    fn a_different_key_is_refused_not_shown_as_empty() {
        let c = tmp();
        c.execute_batch("CREATE TABLE meta (k TEXT PRIMARY KEY, v BLOB NOT NULL);").unwrap();
        assert!(check_key(&c, &key()).is_ok());
        assert!(check_key(&c, &key()).is_ok());
        assert!(check_key(&c, &key_from(b"another key another key another key").unwrap()).is_err());
    }

    #[test]
    fn semicolon_and_tab_files_are_read() {
        let r = parse_csv("name;url;username;password\nA;https://a.com;me;p1\n");
        assert_eq!(r[1], vec!["A", "https://a.com", "me", "p1"]);
        let r = parse_csv("name\turl\tusername\tpassword\nA\thttps://a.com\tme\tp1\n");
        assert_eq!(r[1].len(), 4);
        // A comma inside a quoted field of a comma file stays a comma.
        assert_eq!(parse_csv("a,b\n\"x;y\",z\n")[1], vec!["x;y", "z"]);
    }

    #[test]
    fn entries_without_a_site_are_told_apart_by_name() {
        let mut a = e("", "me", "p");
        a.name = "Wi-Fi".into();
        let mut b = e("", "me", "p");
        b.name = "Router".into();
        let (fresh, dup) = split_new(&[], vec![a, b]);
        assert_eq!((fresh.len(), dup), (2, 0));
    }

    #[test]
    fn password_manager_type_column_is_not_a_filter() {
        let t = "type,name,url,username,password\npassword,A,https://a.com,me,p1\nnote,B,,,x\n";
        let a = analyze(t, None).unwrap();
        assert_eq!(a.rows.len(), 1);
    }

    #[test]
    fn user_info_is_not_kept_in_the_host() {
        assert_eq!(host_of("user:pass@example.com/x"), "example.com");
    }

    #[test]
    fn read_store_seeds_check_row_once_on_brand_new_vault_without_readonly_error() {
        let dir = std::env::temp_dir().join(format!("vault-new-{}", crate::short_id()));
        let data_dir = dir.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let db = crate::db::Db::open(&data_dir.join("app.sqlite")).unwrap();
        let cfg = crate::runner::Config {
            data_dir,
            workspace: dir.join("workspace"),
            user_name: "Test".into(),
            bin_dir: dir.join("bin"),
            api_url: "http://127.0.0.1:1".into(),
            bot_token: "t".repeat(24),
            run_timeout: std::time::Duration::from_secs(5),
            default_harness: "claude".into(),
        };
        let app = crate::runner::App::new(db, cfg, None);
        let k = key();
        let items = read_store(&app, &k, |c| Ok(all(c, &k))).unwrap();
        assert!(items.is_empty());
        let bad_k = [0x22u8; 32];
        assert_eq!(read_store(&app, &bad_k, |c| Ok(all(c, &bad_k))).unwrap_err().0, StatusCode::CONFLICT);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

