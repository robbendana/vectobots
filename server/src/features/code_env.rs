//! VectoCode, the environment side of a project: settings, secrets, usage, deploy, where it runs, context and Max mode.
//! Contract: docs/vectocode-build-contract.md ("code_env.rs routes"). Plain words: docs/vectocode-env.md.
//!
//! - Own file `vectocode-env.sqlite` in the data folder. Every table is keyed by `project_id`, the id code.rs made in
//!   `vectocode.sqlite` (`vc_projects`). This file only checks that the project exists (`project_exists`, see below).
//! - Secrets are sealed with the Vault key (`passwords::seal`, context `vc:<project>:<name>`). No route returns a value,
//!   nothing logs one, and `secret_for_run` is the one reader: the server attaches the value when it starts a run.
//!   Bots never see it and are refused (403) on every secrets route.
//! - Only the person's tap deploys. A Bot's token gets 403 "Only you can deploy." The one real target is GitHub: the
//!   existing github.rs push, to a new branch (never the default branch).
//! - Max mode asks the Lead for at most N helpers inside a dollar cap, checks free disk first, and ends the run (stop
//!   every Bot of the team chat) when spend reaches the cap.
//!
//! NOTE for the merge: `project_exists` below reads `vc_projects` straight from `vectocode.sqlite` (read only), because
//! code.rs may not offer `code::project_exists` yet. When it does, call that and delete `read_project`'s existence use.

use super::{activity, code_keys, github, groups, laptop, settings_pages, AppState, Caller, Feature};
use crate::adapters::Usage;
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
#[cfg(test)]
use std::sync::Mutex;
use std::time::Duration;

pub struct F;

const FILE: &str = "vectocode-env.sqlite";
const CORE_FILE: &str = "vectocode.sqlite";
const MAX_VARS: usize = 50;
const MAX_HOSTS: usize = 100;
const MAX_SECRETS: i64 = 50;
const MAX_SCRIPT: usize = 8 * 1024;
const MAX_NOTES: usize = 8 * 1024;
const MAX_MD: usize = 200 * 1024;
const MAX_PHOTO: usize = 5 * 1024 * 1024;
const MAX_ITEMS: i64 = 100;
const PROMPT_MAX: usize = 8 * 1024;
const MIN_FREE_MB: u64 = super::code_space::GUARD_FREE_MB;
const MAX_HELPERS: i64 = 4;
const CAP_MIN: f64 = 0.01;
const CAP_MAX: f64 = 100_000.0;
const DEFAULT_HELPERS: i64 = 2;
const DEFAULT_CAP: f64 = 20.0;
const FIXED_LOW: f64 = 1.5;
const FIXED_HIGH: f64 = 4.0;

type Res<T = Json<Value>> = Result<T, ApiError>;

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_env"
    }
    /// A Max run cut off by a restart is not still running: say so, so a new one can start.
    fn on_start(&self, app: &std::sync::Arc<App>) {
        let _ = with_store(app, |c| c.execute("UPDATE max_runs SET status = 'stopped', reason = 'restart', ended = ? WHERE status = 'running'", [crate::db::now()]));
    }
    fn on_usage(&self, app: &App, bot_id: &str, _u: &Usage) {
        max_check(app, bot_id);
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vc/projects/{id}/settings", get(settings_get).patch(settings_patch))
            .route("/vc/projects/{id}/secrets", get(secrets_list))
            .route("/vc/projects/{id}/secrets/{name}", put(secret_put).delete(secret_delete))
            .route("/vc/projects/{id}/usage", get(usage_get))
            .route("/vc/projects/{id}/deploy", get(deploy_get).post(deploy_post))
            .route("/vc/projects/{id}/deploy/target", put(deploy_target))
            .route("/vc/projects/{id}/deploy/way", put(deploy_way_put))
            .route("/vc/projects/{id}/deploy/audience", put(audience_put))
            .route("/vc/projects/{id}/needs-apps", get(needs_apps_get))
            .route("/vc/projects/{id}/runs-on", get(runs_on_get).put(runs_on_put))
            .route("/vc/projects/{id}/context", get(context_list).post(context_add).layer(DefaultBodyLimit::max(8 * 1024 * 1024)))
            .route("/vc/projects/{id}/context/{item}", axum::routing::delete(context_delete))
            .route("/vc/projects/{id}/context/{item}/file", get(context_file))
            .route("/vc/projects/{id}/max", get(max_get).put(max_put))
            .route("/vc/projects/{id}/max/estimate", get(max_estimate))
            .route("/vc/projects/{id}/max/start", post(max_start))
            .route("/vc/projects/{id}/max/stop-all", post(max_stop_all))
            .route("/vc/projects/{id}/max/runs", get(max_runs))
            .layer(axum::middleware::from_fn(same_site_only))
    }
}

// ---------------------------------------------------------------- Small helpers

fn conflict(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::CONFLICT, msg.into())
}

/// The request must come from the person. A Bot's token gets 403 with `msg`.
fn only_you(caller: Caller, msg: &str) -> Result<(), ApiError> {
    if caller == Caller::User { Ok(()) } else { Err(ApiError(StatusCode::FORBIDDEN, msg.into())) }
}

// ---------------------------------------------------------------- The second lock: nothing from another site

const CROSS_SITE: &str = "This request came from another site, so it was refused. Use the app itself.";

/// The host and port of `host[:port]` or of a URL's authority, lower case. The port is None when it is not written.
fn host_port(authority: &str) -> (String, Option<u16>) {
    let a = authority.trim().to_ascii_lowercase();
    let a = a.strip_prefix("https://").or_else(|| a.strip_prefix("http://")).unwrap_or(&a);
    let a = a.split(['/', '?', '#']).next().unwrap_or("");
    match a.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && !h.ends_with(':') => (h.to_string(), p.parse().ok()),
        _ => (a.to_string(), None),
    }
}

/// True when two `host[:port]` texts name the same place. A missing port matches the default one (80 or 443).
fn same_place(a: &str, b: &str) -> bool {
    let ((ha, pa), (hb, pb)) = (host_port(a), host_port(b));
    if ha.is_empty() || ha != hb {
        return false;
    }
    let default = |p: Option<u16>| p.is_none() || p == Some(80) || p == Some(443);
    match (pa, pb) {
        (Some(x), Some(y)) => x == y,
        (None, None) => true,
        (x, y) => default(x) && default(y),
    }
}

/// The one shared check: does this request come from a page of another site?
/// - `Origin` present: its host must be the `Host` of this request (or the proxy's `X-Forwarded-Host`). `null` is refused.
/// - `Sec-Fetch-Site` present: `cross-site` is refused; with no `Origin`, `same-site` (a sibling address) is refused too.
///   `same-origin` and `none` (the person typed the address) are fine.
/// - Neither header: allowed for a program (botctl, curl, the tests): those never carry the person's cookie. A browser
///   always sends at least one on a write or a WebSocket, so a browser-looking call that carries a login is judged by
///   its Referer (below).
///   More (the second lock's gaps):
/// - `Host` is checked against the app's own names when there is no password (`AUTH_PASSWORD` empty): `localhost`,
///   `127.0.0.1`, `[::1]`, the host of `APP_URL` and of `PUBLIC_URL`. A page of another site that points its own name at
///   this machine (DNS rebinding) is refused, reads included (`bad_host`).
/// - `X-Forwarded-Host` and `X-Forwarded-Proto` are believed only when a proxy is set up (`APP_URL` is set).
/// - The scheme of `Origin` must be the scheme of the request when that is known (https behind a proxy, or the scheme of
///   `APP_URL` / `PUBLIC_URL` for that host).
/// - One exception to that: an `Origin` that is exactly `APP_URL` or `PUBLIC_URL` (same scheme, same host, same port) is
///   the app's own page, whatever `X-Forwarded-Proto` says. A relay that talks plain http to the app (Tailscale's https
///   front, then Caddy) writes `X-Forwarded-Proto: http`, and a browser's WebSocket opening carries an https `Origin` and
///   no `Sec-Fetch-Site`, so without this the live terminal would be refused. `Sec-Fetch-Site: cross-site`, `Origin: null`
///   and an empty `Origin` are still refused first; an `Origin` with another scheme or another host is judged as before.
/// - A browser-looking request that carries the person's cookie (or Basic login) and sends neither `Origin` nor
///   `Sec-Fetch-Site` is judged by its `Referer`: it must name this app, and a missing `Referer` is refused.
pub fn cross_site(h: &axum::http::HeaderMap) -> bool {
    cross_site_with(h, &Own::from_env())
}

/// What the lock knows about this app's own addresses. `proxy` is true when `APP_URL` is set.
pub struct Own {
    pub app_url: String,
    pub public_url: String,
    pub no_password: bool,
}

impl Own {
    fn from_env() -> Own {
        Own { app_url: crate::env("APP_URL", ""), public_url: crate::env("PUBLIC_URL", ""), no_password: crate::PASSWORD.get().is_some_and(|p| p.is_empty()) }
    }
    fn proxy(&self) -> bool {
        !self.app_url.trim().is_empty()
    }
    fn urls(&self) -> impl Iterator<Item = &str> {
        [self.app_url.as_str(), self.public_url.as_str()].into_iter().map(str::trim).filter(|u| !u.is_empty())
    }
}

/// `https` or `http` of a URL (lower case), or None when it names no scheme.
fn scheme_of(url: &str) -> Option<&'static str> {
    let u = url.trim().to_ascii_lowercase();
    if u.starts_with("https://") {
        Some("https")
    } else if u.starts_with("http://") {
        Some("http")
    } else {
        None
    }
}

/// The host names a request may be addressed to when there is no password.
fn host_allowed(host: &str, own: &Own) -> bool {
    let (name, _) = host_port(host);
    let name = name.trim_matches(|c| c == '[' || c == ']').to_string();
    ["localhost", "127.0.0.1", "::1"].contains(&name.as_str()) || own.urls().any(|u| host_port(u).0 == host_port(host).0)
}

/// True when a request is addressed to a name that is not this app's own, and there is no password to stop it. With no
/// password the lock must not trust `Host`: a rebinding page would otherwise read and write as the person.
pub fn bad_host(h: &axum::http::HeaderMap) -> bool {
    bad_host_with(h, &Own::from_env())
}

pub fn bad_host_with(h: &axum::http::HeaderMap, own: &Own) -> bool {
    if !own.no_password {
        return false;
    }
    match h.get("host").and_then(|v| v.to_str().ok()).map(str::trim) {
        Some(host) if !host.is_empty() => !host_allowed(host, own),
        _ => false,
    }
}

pub fn cross_site_with(h: &axum::http::HeaderMap, own: &Own) -> bool {
    let get = |n: &str| h.get(n).and_then(|v| v.to_str().ok()).map(str::trim);
    let site = get("sec-fetch-site").map(str::to_ascii_lowercase);
    if site.as_deref() == Some("cross-site") {
        return true;
    }
    // The names this app answers to. A proxy's rewritten Host is known from APP_URL; X-Forwarded-Host only counts behind one.
    let mut hosts: Vec<&str> = vec![];
    if let Some(x) = get("host") {
        hosts.push(x);
    }
    if own.proxy() {
        if let Some(x) = get("x-forwarded-host") {
            hosts.push(x);
        }
    }
    hosts.extend(own.urls());
    let hosts: Vec<&str> = hosts.into_iter().flat_map(|x| x.split(',')).map(str::trim).filter(|x| !x.is_empty()).collect();
    // The scheme a page of this place must have. When the place is one of the app's configured addresses, that address's own
    // scheme decides (an http Origin is not the app when the app is configured https), and X-Forwarded-Proto is not
    // believed: a relay that says "http" must not turn an http page into the app. Elsewhere a proxy's word is the only hint.
    let scheme_for = |who: &str| -> Option<&'static str> {
        let own_schemes: Vec<&'static str> = own.urls().filter(|u| same_place(u, who)).filter_map(scheme_of).collect();
        if !own_schemes.is_empty() {
            return Some(if own_schemes.contains(&scheme_of(who).unwrap_or("")) { scheme_of(who).unwrap_or("https") } else { own_schemes[0] });
        }
        if own.proxy() {
            if let Some(p) = get("x-forwarded-proto").map(str::to_ascii_lowercase) {
                return if p.starts_with("https") { Some("https") } else if p.starts_with("http") { Some("http") } else { None };
            }
        }
        None
    };
    let from = |page: &str| -> bool {
        // `page` is an Origin or a Referer URL: same place, and the same scheme where the scheme is known.
        let place_ok = hosts.iter().any(|x| same_place(page, x));
        let scheme_ok = match (scheme_of(page), scheme_for(page)) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        };
        place_ok && scheme_ok
    };
    // The app's own page: the Origin is exactly one of the app's configured addresses (scheme, host and port), so the
    // scheme that a relay reports in X-Forwarded-Proto does not matter. Both schemes must be known and equal.
    let own_page = |o: &str| own.urls().any(|u| matches!((scheme_of(o), scheme_of(u)), (Some(a), Some(b)) if a == b) && same_place(o, u));
    match get("origin") {
        Some(o) if own_page(o) => false,
        // The browser's own word, which a page cannot change: it says the page and this request share one origin. Behind a
        // proxy that rewrites Host (Tailscale's HTTPS front, Caddy) with APP_URL unset, our own address cannot be known
        // from Host alone, so comparing Origin to it would refuse the app itself. "null" is still refused.
        Some(o) if site.as_deref() == Some("same-origin") => o.is_empty() || o.eq_ignore_ascii_case("null"),
        Some(o) => o.is_empty() || o.eq_ignore_ascii_case("null") || !from(o),
        None => {
            if site.as_deref() == Some("same-site") {
                return true;
            }
            // Neither Origin nor Sec-Fetch-Site: a program, unless it looks like a browser carrying the person's login.
            let browser = get("user-agent").is_some_and(|u| u.contains("Mozilla"));
            let login = crate::session::token(h).is_some() || get("authorization").is_some_and(|a| a.to_ascii_lowercase().starts_with("basic "));
            if site.is_none() && browser && login {
                return match get("referer") {
                    Some(r) => !from(r),
                    None => true,
                };
            }
            false
        }
    }
}

/// A layer for the VectoCode routers: every request that changes something (anything but GET, HEAD and OPTIONS) and
/// every WebSocket opening is refused (403) when it comes from another site. Reads are left alone, since another site
/// cannot read the answer. Add it with `.layer(axum::middleware::from_fn(code_env::same_site_only))`.
pub async fn same_site_only(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    use axum::http::Method;
    let writes = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let socket = req.headers().contains_key(header::UPGRADE);
    if bad_host(req.headers()) || ((writes || socket) && cross_site(req.headers())) {
        if socket {
            // One line for the log, so a refused live terminal is visible: the path and the Origin's host only.
            let origin = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()).map(|o| host_port(o).0).unwrap_or_default();
            let origin: String = origin.chars().take(100).collect();
            eprintln!("code_env: a socket opening was refused as from another site: path {}, origin host {}", req.uri().path(), if origin.is_empty() { "(none)" } else { &origin });
        }
        return ApiError(StatusCode::FORBIDDEN, CROSS_SITE.into()).into_response();
    }
    next.run(req).await
}

fn hex(n: usize) -> String {
    crate::random_bytes(n).iter().map(|b| format!("{b:02x}")).collect()
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn dollars(x: f64) -> String {
    format!("${x:.2}")
}

/// A project id as code.rs makes them: short, letters digits dash underscore. Never a path.
fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A name for a secret or a variable: `[A-Z_][A-Z0-9_]*`.
/// True for a place a deploy can go (GitHub is the only one that is real in v1; the rest are listed).
pub fn valid_target(t: &str) -> bool {
    TARGETS.iter().any(|(i, _)| *i == t) && !NOT_YET.contains(&t)
}

/// Where a variable or secret applies: the preview, the live site, or both (the default).
pub fn valid_scope(s: &str) -> bool {
    ["preview", "live", "both"].contains(&s)
}

/// True when something with scope `scope` is wanted for `want` (`preview` or `live`). `both` is wanted by each.
pub fn scope_wants(scope: &str, want: &str) -> bool {
    scope == "both" || scope == want
}

pub fn valid_var_name(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 64 && (b[0].is_ascii_uppercase() || b[0] == b'_') && b.iter().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == b'_')
}

/// A host name: letters, digits, dot and dash only.
pub fn valid_host(s: &str) -> bool {
    !s.is_empty() && s.len() <= 253 && !s.starts_with(['.', '-']) && !s.ends_with(['.', '-']) && !s.contains("..") && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

fn valid_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn clean_text(s: &str) -> bool {
    !s.contains('\0')
}

// ---------------------------------------------------------------- The store

static STORE: LazyLock<crate::sqlite_pool::PoolRegistry> = LazyLock::new(crate::sqlite_pool::PoolRegistry::new);

fn init_db(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS env_settings (project_id TEXT PRIMARY KEY, data TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS secrets (
           project_id TEXT NOT NULL, name TEXT NOT NULL, sealed BLOB NOT NULL, updated INTEGER NOT NULL,
           PRIMARY KEY (project_id, name)
         );
         CREATE TABLE IF NOT EXISTS deploy_choice (project_id TEXT PRIMARY KEY, target TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS deploy_history (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, target TEXT NOT NULL, status TEXT NOT NULL,
           url TEXT NOT NULL DEFAULT '', error TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS deploy_history_by_project ON deploy_history (project_id, created);
         CREATE TABLE IF NOT EXISTS live_audience (project_id TEXT PRIMARY KEY, who TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS vercel_deploys (
           history_id TEXT PRIMARY KEY, project_id TEXT NOT NULL, deployment_id TEXT NOT NULL, vercel_project TEXT NOT NULL DEFAULT '',
           kind TEXT NOT NULL, state TEXT NOT NULL, url TEXT NOT NULL DEFAULT '', live INTEGER NOT NULL DEFAULT 0, from_history TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS runs_on (project_id TEXT PRIMARY KEY, place TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS context_items (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL,
           ref TEXT NOT NULL DEFAULT '', size INTEGER NOT NULL DEFAULT 0, file TEXT NOT NULL DEFAULT '', added INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS context_by_project ON context_items (project_id, added);
         CREATE TABLE IF NOT EXISTS max_cfg (project_id TEXT PRIMARY KEY, enabled INTEGER NOT NULL, helpers INTEGER NOT NULL, cap_usd REAL NOT NULL);
         CREATE TABLE IF NOT EXISTS max_runs (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, helpers INTEGER NOT NULL, cap_usd REAL NOT NULL,
           started INTEGER NOT NULL, ended INTEGER, status TEXT NOT NULL, reason TEXT NOT NULL DEFAULT ''
         );
         CREATE INDEX IF NOT EXISTS max_runs_by_project ON max_runs (project_id, started);
         CREATE TABLE IF NOT EXISTS key_asks (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, kind TEXT NOT NULL DEFAULT 'key', name TEXT NOT NULL,
           service TEXT NOT NULL DEFAULT '', what TEXT NOT NULL DEFAULT '', get_url TEXT NOT NULL DEFAULT '', own INTEGER NOT NULL DEFAULT 0,
           why TEXT NOT NULL DEFAULT '', bot_id TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL,
           UNIQUE (project_id, kind, name)
         );
         -- Commands the team may run (code_run.rs): what the person allowed, for today or always. Never a key value.
         CREATE TABLE IF NOT EXISTS team_commands (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, cmd TEXT NOT NULL, keys TEXT NOT NULL DEFAULT '', mode TEXT NOT NULL,
           approved_at INTEGER NOT NULL, expires_at INTEGER NOT NULL DEFAULT 0,
           UNIQUE (project_id, cmd, keys)
         );
         -- Every command run for the team: kept for the one-hour limit and to hand the answer to the Bot that asked. Output is redacted and cut to 16 KB.
         CREATE TABLE IF NOT EXISTS team_runs (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, bot_id TEXT NOT NULL, cmd TEXT NOT NULL, keys TEXT NOT NULL DEFAULT '', mode TEXT NOT NULL,
           started INTEGER NOT NULL, exit INTEGER, timed_out INTEGER NOT NULL DEFAULT 0, output TEXT NOT NULL DEFAULT '', delivered INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX IF NOT EXISTS team_runs_by_project ON team_runs (project_id, started);",
    )?;
    // Where a secret applies (preview, live or both). Additive; older rows count as both.
    let _ = c.execute("ALTER TABLE secrets ADD COLUMN scope TEXT NOT NULL DEFAULT 'both'", []);
    // How the person's Deploy to GitHub goes (additive): '' or 'main' = straight to the main line, 'copy' = a new branch they merge themselves. An older program ignores it.
    let _ = c.execute("ALTER TABLE deploy_choice ADD COLUMN way TEXT NOT NULL DEFAULT ''", []);
    // What a key is for and whether its service accepted it (additive; older rows read as "Saved, not tested"; docs/vectocode-env.md).
    // How many lines a team run printed (additive), so a Bot that named a key can be told the count and never the output.
    let _ = c.execute("ALTER TABLE team_runs ADD COLUMN lines INTEGER NOT NULL DEFAULT 0", []);
    for col in ["label TEXT NOT NULL DEFAULT ''", "icon TEXT NOT NULL DEFAULT ''", "service TEXT NOT NULL DEFAULT ''", "status TEXT NOT NULL DEFAULT 'saved'", "tested_at INTEGER", "team_use INTEGER NOT NULL DEFAULT 0"] {
        let _ = c.execute(&format!("ALTER TABLE secrets ADD COLUMN {col}"), []);
    }
    Ok(())
}

fn open_db(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    init_db(&c)?;
    Ok(c)
}

fn store_pool(app: &App) -> Result<Arc<crate::sqlite_pool::WalPool>, ApiError> {
    let path = app.cfg.data_dir.join(FILE);
    STORE
        .get_or_open(&path, crate::sqlite_pool::DEFAULT_READERS, true, init_db)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "The project details could not be opened.".into()))
}

pub(crate) fn with_store<T>(app: &App, f: impl FnOnce(&Connection) -> T) -> Result<T, ApiError> {
    Ok(store_pool(app)?.write(f))
}

pub(crate) fn with_store_read<T>(app: &App, f: impl FnOnce(&Connection) -> T) -> Result<T, ApiError> {
    Ok(store_pool(app)?.read(f))
}

/// One store call whose closure can fail: a failure is a plain sentence, never a database message.
pub(crate) fn db<T>(app: &App, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Res<T> {
    with_store(app, f)?.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "That could not be saved. Try again.".into()))
}

// ---------------------------------------------------------------- The project (code.rs owns it; read only here)

struct Proj {
    id: String,
    name: String,
    color: String,
    repo: String,
    group_id: Option<String>,
    created: i64,
    confirmed: bool,
}

fn rv_text(v: Option<rusqlite::types::Value>) -> String {
    match v {
        Some(rusqlite::types::Value::Text(s)) => s,
        Some(rusqlite::types::Value::Integer(i)) => i.to_string(),
        _ => String::new(),
    }
}

fn rv_int(v: Option<rusqlite::types::Value>) -> i64 {
    match v {
        Some(rusqlite::types::Value::Integer(i)) => i,
        Some(rusqlite::types::Value::Real(f)) => f as i64,
        Some(rusqlite::types::Value::Text(s)) => s.trim().parse().unwrap_or(0),
        _ => 0,
    }
}

fn core_db(app: &App) -> Option<Connection> {
    let path = app.cfg.data_dir.join(CORE_FILE);
    if !path.exists() {
        return None;
    }
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let _ = c.busy_timeout(Duration::from_secs(5));
    Some(c)
}

/// The project as code.rs saved it, or None when there is none with that id.
fn read_project(app: &App, id: &str) -> Option<Proj> {
    if !valid_id(id) {
        return None;
    }
    let c = core_db(app)?;
    let full = c
        .query_row("SELECT name, color, repo, group_id, created, roles_confirmed FROM vc_projects WHERE id = ?", [id], |r| {
            let g = |i: usize| r.get::<_, rusqlite::types::Value>(i).ok();
            let group = rv_text(g(3));
            Ok(Proj {
                id: id.to_string(),
                name: rv_text(g(0)),
                color: rv_text(g(1)),
                repo: rv_text(g(2)),
                group_id: Some(group).filter(|s| !s.is_empty()),
                created: rv_int(g(4)),
                confirmed: rv_int(g(5)) != 0,
            })
        })
        .optional();
    match full {
        Ok(Some(p)) => Some(p),
        // A different column set: the project still exists, and nothing more is known about it.
        _ => c.query_row("SELECT 1 FROM vc_projects WHERE id = ?", [id], |_| Ok(())).optional().ok().flatten().map(|_| Proj { id: id.to_string(), name: String::new(), color: String::new(), repo: String::new(), group_id: None, created: 0, confirmed: false }),
    }
}

/// True when code.rs has a project with this id.
pub fn project_exists(app: &App, id: &str) -> bool {
    read_project(app, id).is_some()
}

fn project(app: &App, id: &str) -> Result<Proj, ApiError> {
    read_project(app, id).ok_or_else(|| not_found("Project"))
}

/// Cards of changes (not "run a command" cards: those never hold back or open a deploy).
fn count_decisions(app: &App, id: &str, status: &str) -> i64 {
    core_db(app).and_then(|c| c.query_row("SELECT COUNT(*) FROM vc_decisions WHERE project_id = ? AND status = ? AND kind <> 'run'", params![id, status], |r| r.get(0)).ok()).unwrap_or(0)
}

// ---------------------------------------------------------------- Settings

fn default_settings() -> Value {
    json!({
        "general": {},
        "memory": { "notes": "", "use_my_memory": true },
        "environment": { "network": "full", "network_set": false, "allow": [], "setup_script": "", "vars": [] },
        "advanced": { "keep_recent_workspaces": 3, "max_run_minutes": 60 }
    })
}

fn string_field<'a>(v: &'a Value, what: &str) -> Result<&'a str, ApiError> {
    v.as_str().ok_or_else(|| bad(format!("{what} must be text.")))
}

fn int_in(v: &Value, what: &str, lo: i64, hi: i64) -> Result<i64, ApiError> {
    v.as_i64().filter(|n| *n >= lo && *n <= hi).ok_or_else(|| bad(format!("{what} must be a whole number from {lo} to {hi}.")))
}

/// Checks `patch` (the same shape the screen reads, partial) and applies it to `cur`. Nothing changes unless all of it is valid.
/// Secrets are never part of a patch.
pub fn apply_patch(cur: &mut Value, patch: &Value) -> Result<(), ApiError> {
    let Some(p) = patch.as_object() else { return Err(bad("Send the settings as an object.")) };
    let mut next = cur.clone();
    for (section, body) in p {
        let Some(b) = body.as_object() else { return Err(bad(format!("The {section} settings must be an object."))) };
        for (k, v) in b {
            match (section.as_str(), k.as_str()) {
                ("general", "name") => {
                    let s = string_field(v, "The name")?.trim();
                    if s.is_empty() || s.chars().count() > 80 || !clean_text(s) {
                        return Err(bad("The name needs 1 to 80 characters."));
                    }
                    next["general"]["name"] = json!(s);
                }
                ("general", "description") => {
                    let s = string_field(v, "The description")?.trim();
                    if s.chars().count() > 500 || !clean_text(s) {
                        return Err(bad("The description can have up to 500 characters."));
                    }
                    next["general"]["description"] = json!(s);
                }
                ("general", "color") => {
                    let s = string_field(v, "The colour")?;
                    if !valid_color(s) {
                        return Err(bad("The colour must look like #1a2b3c."));
                    }
                    next["general"]["color"] = json!(s.to_ascii_lowercase());
                }
                ("memory", "notes") => {
                    let s = string_field(v, "The notes")?;
                    if s.len() > MAX_NOTES || !clean_text(s) {
                        return Err(bad("The notes can be up to 8 KB."));
                    }
                    next["memory"]["notes"] = json!(s);
                }
                ("memory", "use_my_memory") => {
                    let b = v.as_bool().ok_or_else(|| bad("Use my memory must be on or off."))?;
                    next["memory"]["use_my_memory"] = json!(b);
                }
                ("environment", "network") => {
                    let s = string_field(v, "Network access")?;
                    if !["none", "limited", "full"].contains(&s) {
                        return Err(bad("Network access is None, Limited or Full."));
                    }
                    next["environment"]["network"] = json!(s);
                    // From now on the person has chosen: the terminals are walled by it (netwall.rs).
                    next["environment"]["network_set"] = json!(true);
                }
                ("environment", "network_set") => {
                    next["environment"]["network_set"] = json!(v.as_bool().ok_or_else(|| bad("network_set must be true or false."))?);
                }
                ("environment", "allow") => {
                    let a = v.as_array().ok_or_else(|| bad("The allowed sites must be a list."))?;
                    if a.len() > MAX_HOSTS {
                        return Err(bad("You can allow up to 100 sites."));
                    }
                    let mut hosts: Vec<String> = Vec::new();
                    for h in a {
                        let h = h.as_str().unwrap_or("").trim().to_ascii_lowercase();
                        if !valid_host(&h) {
                            return Err(bad("A site name can only have letters, digits, dots and dashes."));
                        }
                        if !hosts.contains(&h) {
                            hosts.push(h);
                        }
                    }
                    next["environment"]["allow"] = json!(hosts);
                }
                ("environment", "setup_script") => {
                    let s = string_field(v, "The setup script")?;
                    if s.len() > MAX_SCRIPT || !clean_text(s) {
                        return Err(bad("The setup script can be up to 8 KB."));
                    }
                    next["environment"]["setup_script"] = json!(s);
                }
                ("environment", "vars") => {
                    let a = v.as_array().ok_or_else(|| bad("The variables must be a list."))?;
                    if a.len() > MAX_VARS {
                        return Err(bad("You can have up to 50 variables."));
                    }
                    let mut vars: Vec<Value> = Vec::new();
                    for item in a {
                        let name = item["name"].as_str().unwrap_or("");
                        let value = item["value"].as_str().unwrap_or("");
                        if !valid_var_name(name) {
                            return Err(bad("A variable name uses capital letters, digits and underscores, and does not start with a digit."));
                        }
                        if value.len() > 2000 || !clean_text(value) {
                            return Err(bad("A variable value can be up to 2000 characters."));
                        }
                        if vars.iter().any(|x| x["name"] == name) {
                            return Err(bad(format!("The variable {name} is there twice.")));
                        }
                        let scope = match item.get("scope") {
                            None | Some(Value::Null) => "both",
                            Some(x) => x.as_str().filter(|s| valid_scope(s)).ok_or_else(|| bad("The scope is preview, live or both."))?,
                        };
                        vars.push(json!({ "name": name, "value": value, "scope": scope }));
                    }
                    next["environment"]["vars"] = json!(vars);
                }
                ("environment", "secrets") => return Err(bad("Secrets are saved one at a time, never with the other settings.")),
                ("advanced", "keep_recent_workspaces") => next["advanced"]["keep_recent_workspaces"] = json!(int_in(v, "Workspaces to keep", 1, 10)?),
                ("advanced", "max_run_minutes") => next["advanced"]["max_run_minutes"] = json!(int_in(v, "Longest run in minutes", 5, 60)?),
                _ => return Err(bad(format!("The setting {section}.{k} is not known."))),
            }
        }
    }
    *cur = next;
    Ok(())
}

/// Like `saved_settings`, but `None` when the store or the saved row cannot be read (a missing row is still the defaults).
pub fn saved_settings_checked(app: &App, id: &str) -> Option<Value> {
    let raw: Option<String> = with_store_read(app, |c| c.query_row("SELECT data FROM env_settings WHERE project_id = ?", [id], |r| r.get(0)).optional()).ok()?.ok()?;
    let mut cur = default_settings();
    if let Some(s) = raw {
        let stored = serde_json::from_str::<Value>(&s).ok()?;
        let _ = apply_patch(&mut cur, &stored);
    }
    Some(cur)
}

pub fn saved_settings(app: &App, id: &str) -> Value {
    let mut cur = default_settings();
    let raw: Option<String> = with_store_read(app, |c| c.query_row("SELECT data FROM env_settings WHERE project_id = ?", [id], |r| r.get(0)).optional().ok().flatten()).ok().flatten();
    if let Some(Ok(stored)) = raw.map(|s| serde_json::from_str::<Value>(&s)) {
        // Saved data went through apply_patch once; merging it back the same way keeps the shape whole.
        let _ = apply_patch(&mut cur, &stored);
    }
    cur
}

/// The secrets of a project with their scope: `(name, scope)`, by name. Never a value.
pub fn secret_scopes(app: &App, id: &str) -> Vec<(String, String)> {
    with_store(app, |c| {
        let Ok(mut st) = c.prepare("SELECT name, scope FROM secrets WHERE project_id = ? ORDER BY name") else { return vec![] };
        st.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    })
    .unwrap_or_default()
}

pub fn secret_names(app: &App, id: &str) -> Vec<String> {
    with_store(app, |c| {
        let Ok(mut st) = c.prepare("SELECT name FROM secrets WHERE project_id = ? ORDER BY name") else { return vec![] };
        st.query_map([id], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().collect()).unwrap_or_default()
    })
    .unwrap_or_default()
}

fn settings_view(app: &App, p: &Proj, with_secret_names: bool) -> Value {
    let mut s = saved_settings(app, &p.id);
    let g = &mut s["general"];
    if g["name"].is_null() {
        g["name"] = json!(p.name);
    }
    if g["color"].is_null() {
        g["color"] = json!(p.color);
    }
    if g["description"].is_null() {
        g["description"] = json!("");
    }
    // A project whose person never chose a Network access is Full, whatever an old default said: show what is true.
    if s["environment"]["network_set"].as_bool() != Some(true) {
        s["environment"]["network"] = json!("full");
    }
    // What the wall covers today (the screen says it in words).
    s["environment"]["enforced"] = json!({ "terminal": true, "bots": false });
    let names = if with_secret_names { secret_scopes(app, &p.id) } else { vec![] };
    s["environment"]["secrets"] = json!(names.iter().map(|(n, sc)| json!({ "name": n, "set": true, "scope": sc })).collect::<Vec<_>>());
    s
}

async fn settings_get(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    let p = project(&app, &id)?;
    // A Bot may read the settings, but not even the names of the secrets.
    Ok(Json(settings_view(&app, &p, caller == Caller::User)))
}

pub(crate) async fn settings_patch(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller, "Only you can change the settings.")?;
    let p = project(&app, &id)?;
    // The stored part is what the person set; the project's own name and colour fill in until they do.
    let mut cur = saved_settings(&app, &id);
    apply_patch(&mut cur, &v)?;
    let text = cur.to_string();
    db(&app, |c| c.execute("INSERT OR REPLACE INTO env_settings (project_id, data) VALUES (?, ?)", params![id, text]))?;
    Ok(Json(settings_view(&app, &p, true)))
}

// ---------------------------------------------------------------- Secrets (sealed; never returned, never logged)

#[cfg(test)]
static NO_KEY: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn vault_key(app: &App) -> Res<[u8; 32]> {
    #[cfg(test)]
    {
        if NO_KEY.lock().unwrap_or_else(|e| e.into_inner()).contains(&app.cfg.data_dir) {
            return Err(conflict("The Vault key is not set up on this server yet."));
        }
        return Ok([7u8; 32]);
    }
    #[cfg(not(test))]
    {
        let _ = app;
        super::passwords::load_key().ok_or_else(|| conflict("The Vault key is not set up on this server yet."))
    }
}

fn seal_ctx(project_id: &str, name: &str) -> String {
    format!("vc:{project_id}:{name}")
}

const SECRET_MSG: &str = "Only you can do this with secrets.";

async fn secrets_list(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    only_you(caller, SECRET_MSG)?;
    project(&app, &id)?;
    let names = secret_scopes(&app, &id);
    Ok(Json(json!({ "secrets": names.iter().map(|(n, sc)| json!({ "name": n, "set": true, "scope": sc })).collect::<Vec<_>>() })))
}

/// One saved key's details for the Keys screen. Never the value.
pub(crate) struct SecretRow {
    pub name: String,
    pub scope: String,
    pub label: String,
    pub icon: String,
    pub service: String,
    pub status: String,
    pub tested_at: Option<i64>,
}

pub(crate) fn secret_rows(app: &App, id: &str) -> Vec<SecretRow> {
    with_store(app, |c| {
        let Ok(mut st) = c.prepare("SELECT name, scope, label, icon, service, status, tested_at FROM secrets WHERE project_id = ? ORDER BY name") else { return vec![] };
        st.query_map([id], |r| Ok(SecretRow { name: r.get(0)?, scope: r.get(1)?, label: r.get(2)?, icon: r.get(3)?, service: r.get(4)?, status: r.get(5)?, tested_at: r.get(6)? }))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

/// The owner only, and the project must exist. For the Keys routes.
pub(crate) fn guard(app: &App, caller: Caller, id: &str, msg: &str) -> Result<(), ApiError> {
    only_you(caller, msg)?;
    project(app, id).map(|_| ())
}

/// The apps a project may use: `(id, connected, coming)` for GitHub, Vercel, Supabase, PostHog and Linear.
pub(crate) fn app_states(app: &App, id: &str) -> Result<Vec<(&'static str, bool, bool)>, ApiError> {
    let p = project(app, id)?;
    let mut out = vec![("github", github_connected(app, &p), false)];
    out.extend(needs_apps_cards(app).iter().map(|c| {
        let aid = ["supabase", "posthog", "linear", "vercel"].into_iter().find(|a| c["id"] == *a).unwrap_or("linear");
        (aid, c["connected"] == true, c["coming"] == true)
    }));
    Ok(out)
}

pub(crate) async fn secret_put(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, name)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    secret_put_with(&app, caller, &id, &name, &v, &code_keys::NET).await
}

/// Saves a key (`value`), or only changes where it is used (`scope`, no `value`, the key must exist). A new value resets
/// the status; a key of a known service is tested with `tester` (never for a key that does not look like that service's).
/// The answer never holds the value.
pub(crate) async fn secret_put_with(app: &App, caller: Caller, id: &str, name: &str, v: &Value, tester: &dyn code_keys::Tester) -> Res {
    only_you(caller, SECRET_MSG)?;
    project(app, id)?;
    if !valid_var_name(name) {
        return Err(bad("A secret name uses capital letters, digits and underscores, and does not start with a digit."));
    }
    let rows = secret_rows(app, id);
    let cur = rows.iter().find(|r| r.name == name);
    let value: Option<&str> = match v.get("value") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.as_str()),
        Some(_) => return Err(bad("Type the secret. It can be up to 8 KB.")),
    };
    if value.is_none() && cur.is_none() || value.is_some_and(|s| s.is_empty() || s.len() > 8192 || !clean_text(s)) {
        return Err(bad("Type the secret. It can be up to 8 KB."));
    }
    // The scope stays what it was when it is not sent again; a new secret is for both.
    let scope = match v.get("scope") {
        None | Some(Value::Null) => cur.map(|r| r.scope.clone()).unwrap_or_else(|| "both".into()),
        Some(x) => x.as_str().filter(|s| valid_scope(s)).ok_or_else(|| bad("The scope is preview, live or both."))?.to_string(),
    };
    let typed = match v.get("service") {
        None | Some(Value::Null) => None,
        Some(x) => Some(x.as_str().and_then(code_keys::clean_service).ok_or_else(|| bad("Name the service in plain letters."))?),
    };
    let Some(value) = value else {
        // Only where it is used changes: the status, the label and the sealed value stay.
        db(app, |c| c.execute("UPDATE secrets SET scope = ? WHERE project_id = ? AND name = ?", params![scope, id, name]))?;
        let r = secret_rows(app, id).into_iter().find(|r| r.name == name);
        return Ok(Json(key_answer(name, &scope, r.as_ref())));
    };
    let key = vault_key(app)?;
    if cur.is_none() && rows.len() as i64 >= MAX_SECRETS {
        return Err(bad("A project can keep up to 50 secrets."));
    }
    // What this key is: a known service by its standard name, else the service the person typed, else what it was before.
    let kind = code_keys::kind_by_name(name).or_else(|| cur.and_then(|r| code_keys::kind_by_id(&r.service))).or_else(|| typed.as_deref().and_then(code_keys::kind_by_text));
    let (service, label, icon) = match (kind, &typed, cur) {
        (Some(k), _, _) => (k.id.to_string(), String::new(), k.icon.to_string()),
        (None, Some(t), _) => ("custom".to_string(), t.clone(), "key".to_string()),
        (None, None, Some(r)) if r.service == "custom" => (r.service.clone(), r.label.clone(), r.icon.clone()),
        _ => (String::new(), String::new(), String::new()),
    };
    // A new value is "saved" until its service says otherwise. "Working" is only ever the answer of a passed test.
    let outcome = match kind {
        Some(k) => code_keys::run_test(tester, k, value).await,
        None => code_keys::Outcome::Unknown,
    };
    let (status, tested_at) = match outcome {
        code_keys::Outcome::Pass => ("working", Some(crate::db::now())),
        code_keys::Outcome::Refused => ("refused", Some(crate::db::now())),
        code_keys::Outcome::Unknown => ("saved", None),
    };
    let sealed = super::passwords::seal(&key, &seal_ctx(id, name), value.as_bytes());
    db(app, |c| {
        c.execute(
            "INSERT INTO secrets (project_id, name, sealed, updated, scope, label, icon, service, status, tested_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(project_id, name) DO UPDATE SET sealed = excluded.sealed, updated = excluded.updated, scope = excluded.scope, label = excluded.label, icon = excluded.icon, service = excluded.service, status = excluded.status, tested_at = excluded.tested_at",
            params![id, name, sealed, crate::db::now(), scope, label, icon, service, status, tested_at],
        )
    })?;
    activity::log(app, None, "control", &format!("Code: you saved the secret {name} for a project."), None, None);
    // A key that was asked for is no longer needed once it is saved under the asked name.
    code_keys::close_ask(app, id, name);
    let r = secret_rows(app, id).into_iter().find(|r| r.name == name);
    Ok(Json(key_answer(name, &scope, r.as_ref())))
}

/// What a save answers: the name, scope and status. Never the value.
fn key_answer(name: &str, scope: &str, r: Option<&SecretRow>) -> Value {
    let kind = r.and_then(|r| code_keys::kind_by_id(&r.service)).or_else(|| code_keys::kind_by_name(name));
    let status = r.map(|r| r.status.as_str()).filter(|s| matches!(*s, "working" | "refused")).unwrap_or("saved");
    let service_name = kind.map(|k| k.brand.to_string()).or_else(|| r.filter(|r| r.service == "custom").map(|r| r.label.clone())).unwrap_or_default();
    json!({ "name": name, "set": true, "scope": scope, "status": status, "service": kind.map(|k| k.id).unwrap_or(if r.is_some_and(|r| r.service == "custom") { "custom" } else { "" }), "service_name": service_name, "tested_at": r.and_then(|r| r.tested_at) })
}

pub(crate) async fn secret_delete(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, name)): UrlPath<(String, String)>) -> Res {
    only_you(caller, SECRET_MSG)?;
    project(&app, &id)?;
    let n = db(&app, |c| c.execute("DELETE FROM secrets WHERE project_id = ? AND name = ?", params![id, name]))?;
    if n == 0 {
        return Err(not_found("Secret"));
    }
    // A command that was allowed with this key no longer has it: the next ask waits for the person again.
    let _ = with_store(&app, |c| c.execute("DELETE FROM team_commands WHERE project_id = ? AND instr(',' || keys || ',', ',' || ? || ',') > 0", params![id, name]));
    activity::log(&app, None, "control", &format!("Code: you removed the secret {name} from a project."), None, None);
    Ok(Json(json!({ "ok": true })))
}

/// The only reader of a secret: the server, when it starts a run for the project. No route returns it, and a Bot's
/// prompt never holds it (the server attaches it to the run's own environment).
pub fn secret_for_run(app: &App, project_id: &str, name: &str) -> Option<String> {
    let key = vault_key(app).ok()?;
    let sealed: Vec<u8> = with_store_read(app, |c| c.query_row("SELECT sealed FROM secrets WHERE project_id = ? AND name = ?", params![project_id, name], |r| r.get(0)).optional().ok().flatten()).ok().flatten()?;
    String::from_utf8(super::passwords::open(&key, &seal_ctx(project_id, name), &sealed)?).ok()
}

// ---------------------------------------------------------------- Usage

/// Spend of the team's Bots since `since`: (dollars per Bot, number of paid rows, total dollars).
fn team_spend(app: &App, bots: &[String], since: i64) -> (HashMap<String, f64>, i64, f64) {
    let mut per: HashMap<String, f64> = bots.iter().map(|b| (b.clone(), 0.0)).collect();
    let mut rows = 0;
    app.db.with(|c| {
        let Ok(mut st) = c.prepare("SELECT bot_id, COALESCE(SUM(cost_usd), 0), COUNT(CASE WHEN cost_usd > 0 THEN 1 END) FROM usage WHERE at >= ? GROUP BY bot_id") else { return };
        for (b, sum, n) in st.query_map([since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, i64>(2)?))).map(|m| m.flatten().collect::<Vec<_>>()).unwrap_or_default() {
            if let Some(slot) = per.get_mut(&b) {
                *slot += sum;
                rows += n;
            }
        }
    });
    let total = per.values().sum();
    (per, rows, total)
}

/// What the team spent per use (API keys) since `since`. Plan runs are not money.
fn team_api_spend(app: &App, bots: &[String], since: i64) -> f64 {
    app.db.with(|c| {
        let Ok(mut st) = c.prepare("SELECT bot_id, COALESCE(SUM(cost_usd), 0) FROM usage WHERE at >= ? AND billing = 'api' GROUP BY bot_id") else { return 0.0 };
        st.query_map([since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))).map(|m| m.flatten().filter(|(b, _)| bots.contains(b)).map(|(_, s)| s).sum()).unwrap_or(0.0)
    })
}

fn team_bots(app: &App, p: &Proj) -> Vec<String> {
    p.group_id.as_deref().map(|g| groups::vc_members(app, g)).unwrap_or_default()
}

async fn usage_get(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    only_you(caller, "Only you can see the costs.")?;
    let p = project(&app, &id)?;
    let bots = team_bots(&app, &p);
    let now = crate::db::now();
    let offset_ms = q.get("offset").and_then(|s| s.parse::<i64>().ok()).filter(|m| m.abs() <= 14 * 60).unwrap_or(0) * 60_000;
    let day_start = now - (now + offset_ms).rem_euclid(86_400_000);
    let (per_total, _, total) = team_spend(&app, &bots, p.created);
    let (_, _, today) = team_spend(&app, &bots, day_start.max(p.created));
    let mut by_bot: Vec<Value> = bots.iter().map(|b| json!({ "botId": b, "name": app.db.bot(b).map(|x| x.name).unwrap_or_else(|| "Removed Bot".into()), "spent": r2(per_total.get(b).copied().unwrap_or(0.0)) })).collect();
    by_bot.sort_by(|a, b| b["spent"].as_f64().partial_cmp(&a["spent"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
    Ok(Json(json!({ "today": r2(today), "total": r2(total), "by_bot": by_bot })))
}

// ---------------------------------------------------------------- Deploy (only the person's tap)

const TARGETS: [(&str, &str); 5] = [("github", "GitHub"), ("vercel", "Vercel"), ("railway", "Railway"), ("render", "Render"), ("practice", "Practice host")];

/// Shown to the person, but nothing is built for them: they cannot be chosen or deployed to. (Netlify is not offered at all.)
const NOT_YET: [&str; 2] = ["railway", "render"];
const PICK_PLACE: &str = "Pick GitHub or Vercel. Railway and Render are not ready yet.";

/// Tests only: the (data folder, branch, commit) of each push the fake took.
#[cfg(test)]
pub(crate) static PUSHED: Mutex<Vec<(PathBuf, String, String)>> = Mutex::new(Vec::new());

/// Tests only: pretends GitHub for this data folder with the fake branch push, and saves the COPY way for the project (the fake push
/// is the copy way's; the main-line way reads a real, pretend GitHub: see code_land_tests.rs).
#[cfg(test)]
pub(crate) fn fake_github_on(app: &App, project_id: &str, on: bool, result: Result<(), String>) {
    {
        let mut g = FAKE_GITHUB.lock().unwrap_or_else(|e| e.into_inner());
        g.retain(|(d, _, _)| d != &app.cfg.data_dir);
        g.push((app.cfg.data_dir.clone(), on, result));
    }
    way_save(app, project_id, super::code_land::Way::Copy).unwrap();
}

#[cfg(test)]
pub(crate) static FAKE_GITHUB: Mutex<Vec<(PathBuf, bool, Result<(), String>)>> = Mutex::new(Vec::new());

fn github_connected(app: &App, p: &Proj) -> bool {
    #[cfg(test)]
    {
        if let Some((_, on, _)) = FAKE_GITHUB.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(d, _, _)| d == &app.cfg.data_dir) {
            return *on && !p.repo.is_empty();
        }
    }
    !p.repo.is_empty() && github::push_ready(app, &p.repo)
}

async fn github_push(app: &App, repo: &str, branch: &str, commit: &str) -> Result<(), ApiError> {
    #[cfg(test)]
    {
        let fake = FAKE_GITHUB.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(d, _, _)| d == &app.cfg.data_dir).map(|(_, _, r)| r.clone());
        if let Some(r) = fake {
            PUSHED.lock().unwrap_or_else(|e| e.into_inner()).push((app.cfg.data_dir.clone(), branch.to_string(), commit.to_string()));
            return r.map_err(bad);
        }
    }
    github::push_repo_commit(app, repo, branch, commit).await
}

/// A project started from a template has a working copy on this server and no GitHub repo, and nothing here gives it one.
const NO_REPO: &str = "This project is not on GitHub yet. Tap Put it on GitHub below (sign in with GitHub in Apps first).";

fn target_list(app: &App, p: &Proj) -> Vec<Value> {
    TARGETS
        .iter()
        .filter(|(id, _)| *id != "practice" || pretend_host_on(app))
        .map(|(id, name)| {
            if *id == "github" {
                let on = github_connected(app, p);
                let note = if on {
                    if super::code_land::How::default().resolve(app, &p.id) == super::code_land::Way::Main { "Puts your work on GitHub's main line." } else { "Sends your work to a new branch on GitHub. You merge it yourself." }
                } else if p.repo.is_empty() {
                    NO_REPO
                } else {
                    "Sign in with GitHub in Apps first."
                };
                // With no repo, signing in to GitHub changes nothing, so the screen must not offer "Connect in Apps".
                json!({ "id": id, "name": name, "connected": on, "can_connect": !p.repo.is_empty(), "note": note })
            } else if *id == "practice" {
                json!({ "id": id, "name": name, "connected": true, "note": "Practice only. It pretends to put your site online. Nothing real happens and it costs nothing." })
            } else if *id == "vercel" && app.plugins.connected_like("vercel") {
                // Vercel builds from the GitHub repo, so the work goes to a new GitHub branch first.
                let ok = github_connected(app, p);
                let note = if ok {
                    "Sends a preview to Vercel from a new GitHub branch. It is not live on your main address until you promote it."
                } else if p.repo.is_empty() {
                    NO_REPO
                } else {
                    "Vercel builds from your GitHub repo. Sign in with GitHub in Apps first."
                };
                json!({ "id": id, "name": name, "connected": true, "can_deploy": ok, "environments": ["preview", "production"], "can_connect": !p.repo.is_empty(), "note": note })
            } else if NOT_YET.contains(id) {
                // Nothing is sent to Railway or Render from here. They are listed, quiet, with a "Not yet" mark.
                json!({ "id": id, "name": name, "connected": false, "can_deploy": false, "not_yet": true })
            } else {
                json!({ "id": id, "name": name, "connected": false, "can_connect": !p.repo.is_empty(), "note": if p.repo.is_empty() { NO_REPO } else { "Not connected yet. Connect it first in Apps." } })
            }
        })
        .collect()
}

/// What stops a deploy right now, in plain sentences. Empty means nothing does.
fn needs(app: &App, p: &Proj) -> Vec<String> {
    let mut n = Vec::new();
    // Auto mode: nobody has to confirm the team or approve a change first.
    if super::settings::auto_mode(app) {
        return n;
    }
    if !p.confirmed {
        n.push("Confirm your team first (tap Looks good).".to_string());
    }
    let pending = (count_decisions(app, &p.id, "pending") - super::code_tools::in_flight(app, &p.id)).max(0);
    if pending > 0 {
        n.push(if pending == 1 { "1 change is waiting for your decision.".to_string() } else { format!("{pending} changes are waiting for your decision.") });
    } else if count_decisions(app, &p.id, "approved") == 0 {
        n.push("Approve at least one change first.".to_string());
    }
    n
}

pub fn history(app: &App, id: &str) -> Vec<Value> {
    with_store(app, |c| {
        let Ok(mut st) = c.prepare("SELECT id, target, status, url, error, created FROM deploy_history WHERE project_id = ? ORDER BY created DESC, rowid DESC LIMIT 20") else { return vec![] };
        st.query_map([id], |r| {
            let url: String = r.get(3)?;
            // The branch a GitHub deploy went to, from its own link (github.com/<repo>/tree/<branch>).
            let branch = url.split_once("/tree/").map(|(_, b)| b.to_string()).filter(|b| b.starts_with("vectocode/") && github::valid_branch(b)).unwrap_or_default();
            let (hid, target): (String, String) = (r.get(0)?, r.get(1)?);
            let mut row = json!({ "id": hid, "target": target, "status": r.get::<_, String>(2)?, "url": url, "branch": branch, "error": r.get::<_, String>(4)?, "created": r.get::<_, i64>(5)? });
            // A GitHub deploy that went straight to the main line links to its commit, not to a branch.
            if row["target"] == "github" && row["url"].as_str().is_some_and(|u| u.starts_with("https://github.com/") && u.contains("/commit/")) {
                row["landed"] = json!(true);
            }
            // A Vercel row also says what Vercel made: the deployment, its state, and whether it is the live one.
            if row["target"] == "vercel" {
                if let Some(v) = vercel_row(c, &hid) {
                    row["deployment"] = v["deployment"].clone();
                    row["live"] = v["live"].clone();
                    row["preview"] = json!(v["deployment"]["kind"] == "preview");
                }
            }
            // A practice run is not a real version: no link to a dead address, and nothing to go back to.
            if row["target"] == "practice" {
                row["practice_url"] = row["url"].clone();
                row["url"] = json!("");
                row["can_rollback"] = json!(false);
                row["rollback_reason"] = json!("This was a practice run. There is nothing to go back to.");
            }
            Ok(row)
        })
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

fn vercel_row(c: &Connection, hid: &str) -> Option<Value> {
    c.query_row("SELECT deployment_id, vercel_project, kind, state, url, live, from_history FROM vercel_deploys WHERE history_id = ?", [hid], |r| {
        let state: String = r.get(3)?;
        Ok(json!({
            "history_id": hid,
            "deployment": { "id": r.get::<_, String>(0)?, "vercel_project": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "state": state, "state_words": super::code_ship::state_words(&state), "url": r.get::<_, String>(4)? },
            "live": r.get::<_, i64>(5)? == 1,
            "from_history": r.get::<_, String>(6)?,
        }))
    })
    .optional()
    .ok()
    .flatten()
}

/// What Vercel made for one history row (None for a row that is not a Vercel one, or never got that far).
pub(crate) fn vercel_get(app: &App, project_id: &str, hid: &str) -> Option<Value> {
    with_store(app, |c| {
        let owned: bool = c.query_row("SELECT 1 FROM deploy_history WHERE id = ? AND project_id = ? AND target = 'vercel'", params![hid, project_id], |_| Ok(true)).optional().ok().flatten().is_some();
        if owned { vercel_row(c, hid) } else { None }
    })
    .ok()
    .flatten()
}

/// Saves what Vercel made for a history row. `live` makes it the one live deployment of the project.
pub(crate) fn vercel_save(app: &App, project_id: &str, hid: &str, d: &super::code_ship::Dep, vercel_project: &str, live: bool, from_history: &str) {
    let _ = with_store(app, |c| {
        if live {
            let _ = c.execute("UPDATE vercel_deploys SET live = 0 WHERE project_id = ?", [project_id]);
        }
        c.execute(
            "INSERT OR REPLACE INTO vercel_deploys (history_id, project_id, deployment_id, vercel_project, kind, state, url, live, from_history, created) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![hid, project_id, d.id, vercel_project, d.kind, d.state, d.url, live as i64, from_history, crate::db::now()],
        )
    });
}

/// Closes a history row that was 'working': `done` with its address, or `failed` with its sentence.
pub(crate) fn finish_deploy(app: &App, hid: &str, status: &str, url: &str, error: &str) {
    let _ = db(app, |c| c.execute("UPDATE deploy_history SET status = ?, url = ?, error = ? WHERE id = ?", params![status, url, error, hid]));
}

/// Saves Vercel's newest word on a deployment's state and address.
pub(crate) fn vercel_update(app: &App, hid: &str, state: &str, url: &str) {
    let _ = with_store(app, |c| c.execute("UPDATE vercel_deploys SET state = ?, url = ? WHERE history_id = ?", params![state, url, hid]));
}

/// For code_hood.rs (go back to an earlier version): writes one finished row in the deploy history. Returns its id.
pub fn record_deploy(app: &App, project_id: &str, target: &str, status: &str, url: &str, error: &str) -> Option<String> {
    let id = hex(6);
    db(app, |c| c.execute("INSERT INTO deploy_history (id, project_id, target, status, url, error, created) VALUES (?, ?, ?, ?, ?, ?, ?)", params![id, project_id, target, status, url, error, crate::db::now()])).ok().map(|_| id)
}

fn chosen_target(app: &App, id: &str) -> String {
    // A saved place that is no longer offered (an old "netlify") or not ready (Railway, Render) counts as not set.
    with_store_read(app, |c| c.query_row("SELECT target FROM deploy_choice WHERE project_id = ?", [id], |r| r.get::<_, String>(0)).optional().ok().flatten())
        .ok()
        .flatten()
        .filter(|t| TARGETS.iter().any(|(i, _)| i == t) && !NOT_YET.contains(&t.as_str()))
        .unwrap_or_else(|| "github".into())
}

pub(crate) async fn deploy_get(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    only_you(caller, "Only you can deploy.")?;
    let p = project(&app, &id)?;
    // A GitHub deploy only sends a branch. Each row says so, and where to open the proposal that puts it live.
    let history: Vec<Value> = history(&app, &id)
        .into_iter()
        .map(|mut h| {
            if h["target"] == "github" && h["status"] == "done" && !h["branch"].as_str().unwrap_or("").is_empty() && github::valid_repo(&p.repo) {
                h["live"] = json!(false);
                h["proposal_url"] = json!(format!("https://github.com/{}/compare/{}?expand=1", p.repo, h["branch"].as_str().unwrap_or("")));
            }
            h
        })
        .collect();
    let mut history = history;
    // What each GitHub row sent: its change's first line, from the working copy, through the same redactor as logs (never a path or key).
    if let Ok(c) = super::code_hood::ctx(&app, &id) {
        let secrets = super::code_hood::project_secrets(&app, &id);
        for h in history.iter_mut().filter(|h| h["target"] == "github" && h["status"] == "done") {
            let url = h["url"].as_str().unwrap_or("").to_string();
            let spec = match super::code_land::landed_commit(&url, &p.repo) {
                Some(sha) => sha,
                None => match h["branch"].as_str().filter(|b| !b.is_empty()) {
                    Some(b) => format!("refs/heads/{b}"),
                    None => continue,
                },
            };
            if let Some(sha) = super::code_hood::resolve(&c.dir, &spec).await {
                if let Ok(mut s) = super::code_hood::git_text(&c.dir, &["log", "-1", "--format=%s", &sha]).await {
                    // The "Deploy" commit only puts the owner's name on top: the row shows the change underneath it.
                    if s.lines().next().map(str::trim) == Some(super::code_hood::OWNER_TIP_MESSAGE) {
                        if let Ok(under) = super::code_hood::git_text(&c.dir, &["log", "-1", "--format=%s", &format!("{sha}^")]).await {
                            s = under;
                        }
                    }
                    let said: String = super::code_hood::redact(s.lines().next().unwrap_or("").trim(), &secrets).chars().take(80).collect();
                    if !said.is_empty() {
                        h["what"] = json!(said);
                    }
                }
            }
        }
    }
    // Whether each recent branch was merged is read from GitHub, so "live" is never guessed.
    for h in history.iter_mut().filter(|h| h["live"] == false).take(3) {
        let branch = h["branch"].as_str().unwrap_or("").to_string();
        let state = branch_state(&app, &p, &branch).await;
        h["state"] = json!(state);
        h["merged"] = json!(state == "merged");
    }
    let targets = target_list(&app, &p);
    // A host (Vercel) is what makes a merge go live. Without one a merge only changes main on GitHub.
    let host_connected = targets.iter().any(|t| t["id"] != "github" && t["id"] != "practice" && t["connected"] == true);
    let mut stop = needs(&app, &p);
    stop.extend(unsaved_note(&app, &p).await);
    Ok(Json(json!({ "targets": targets, "chosen": chosen_target(&app, &id), "way": way_of(&app, &id).word(), "card_way": if super::code_land::card_lands_on_main() { way_of(&app, &id).word() } else { "copy" }, "history": history, "needs": stop, "host_connected": host_connected, "audience": audience_of(&app, &id), "audiences": AUDIENCES.iter().map(|(i, n)| json!({ "id": i, "name": n })).collect::<Vec<_>>(), "audience_saved_only": true, "can_create_repo": p.repo.is_empty() && github::signed_in(&app) && super::code_templates::local_copy(&app, &id).is_some(), "repo_name": github::repo_name_from(&p.name) })))
}

/// "N files are not saved yet." when the working copy holds changes that no save has taken: a deploy sends only what is saved.
async fn unsaved_note(app: &App, p: &Proj) -> Option<String> {
    let c = super::code_hood::ctx(app, &p.id).ok()?;
    let out = super::code_hood::git_text(&c.dir, &["status", "--porcelain", "--untracked-files=normal"]).await.ok()?;
    let n = out.lines().filter(|l| !l.trim().is_empty()).count();
    match n {
        0 => None,
        1 => Some("1 file is not saved yet.".to_string()),
        n => Some(format!("{n} files are not saved yet.")),
    }
}

/// What became of a deploy branch on GitHub: `merged` (its pull request was merged), `open` (a proposal waits), `closed`
/// (closed without merging), `waiting` (no proposal yet) or `unknown` (GitHub could not be read).
async fn branch_state(app: &App, p: &Proj, branch: &str) -> &'static str {
    let Some((owner, _)) = p.repo.split_once('/') else { return "unknown" };
    if !github::valid_repo(&p.repo) || !github::valid_branch(branch) {
        return "unknown";
    }
    let path = format!("/repos/{}/pulls?head={owner}:{branch}&state=all&per_page=1", p.repo);
    match super::code_hood::gh(app, "GET", &path, None).await {
        Ok(v) => match v.as_array().and_then(|a| a.first()) {
            None => "waiting",
            Some(pr) if !pr["merged_at"].is_null() || pr["merged"] == true => "merged",
            Some(pr) if pr["state"] == "open" => "open",
            Some(_) => "closed",
        },
        Err(_) => "unknown",
    }
}

pub(crate) async fn deploy_target(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller, "Only you can deploy.")?;
    project(&app, &id)?;
    let t = v["target"].as_str().unwrap_or("");
    if NOT_YET.contains(&t) {
        return Err(conflict(PICK_PLACE));
    }
    if !TARGETS.iter().any(|(i, _)| *i == t) || (t == "practice" && !pretend_host_on(&app)) {
        return Err(bad(PICK_PLACE));
    }
    // An upsert, so the person's other choice on this row (how a GitHub deploy goes) is kept. (An older build's `INSERT OR REPLACE` here
    // would reset it: see `way_save`.)
    db(&app, |c| c.execute("INSERT INTO deploy_choice (project_id, target) VALUES (?, ?) ON CONFLICT(project_id) DO UPDATE SET target = excluded.target", params![id, t]))?;
    Ok(Json(json!({ "chosen": t })))
}

/// How the person's Deploy to GitHub goes for this project: straight to the main line (the default) or as a copy they merge.
pub(crate) fn way_of(app: &App, id: &str) -> super::code_land::Way {
    let saved = with_store_read(app, |c| c.query_row("SELECT way FROM deploy_choice WHERE project_id = ?", [id], |r| r.get::<_, String>(0)).optional().ok().flatten()).ok().flatten().unwrap_or_default();
    super::code_land::Way::from_text(&saved).unwrap_or(super::code_land::Way::Main)
}

/// `PUT /vc/projects/{id}/deploy/way` `{way: "main" | "copy"}`: the person's choice for this project (their own tap only).
pub(crate) async fn deploy_way_put(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller, "Only you can deploy.")?;
    project(&app, &id)?;
    let Some(way) = super::code_land::Way::from_text(v["way"].as_str().unwrap_or("")) else { return Err(bad("Pick the main line or a copy.")) };
    way_save(&app, &id, way)?;
    Ok(Json(json!({ "way": way.word() })))
}

/// Keeps the way. ROLLBACK NOTE: an older build saves the target with `INSERT OR REPLACE` on `deploy_choice`, which writes the whole
/// row again and so resets `way` to '' (the main line). After going back to an older build and forward again, a project set to "As a
/// copy" is on the main line until its owner picks the copy again. Nothing else about the row is lost.
pub(crate) fn way_save(app: &App, id: &str, way: super::code_land::Way) -> Result<(), ApiError> {
    let chosen = chosen_target(app, id);
    db(app, |c| c.execute("INSERT INTO deploy_choice (project_id, target, way) VALUES (?, ?, ?) ON CONFLICT(project_id) DO UPDATE SET way = excluded.way", params![id, chosen, way.word()]))?;
    Ok(())
}

/// The apps a project may need, in plain words. `coming` is true only when the app is not connected and VectoCode has no
/// connector for it yet, so the screen never suggests an app that cannot be connected.
fn needs_apps_cards(app: &App) -> Vec<Value> {
    let known = crate::plugins::catalog();
    [
        ("supabase", "Saved data and sign-in", "Keeps what visitors enter and lets people sign in."),
        ("posthog", "Visitors", "Shows how many people visit and what they do. Your Bots can only read it."),
        ("linear", "Task list", "Keeps the list of jobs for the team."),
        ("vercel", "Live address", "Gives the finished site its own web address."),
    ]
    .iter()
    .map(|(id, title, why)| {
        let connected = app.plugins.connected_like(id);
        let coming = !connected && !known.iter().any(|c| c.id == *id);
        json!({ "id": id, "title": title, "why": why, "connected": connected, "coming": coming })
    })
    .collect()
}

async fn needs_apps_get(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    only_you(caller, "Only you can see this.")?;
    project(&app, &id)?;
    Ok(Json(json!({ "apps": needs_apps_cards(&app) })))
}

fn slug(s: &str) -> String {
    let t: String = s.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let t = t.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-");
    t.chars().take(30).collect::<String>().trim_matches('-').to_string()
}

pub(crate) async fn deploy_post(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller, "Only you can deploy.")?;
    project(&app, &id)?;
    let target = v["target"].as_str().unwrap_or("").to_string();
    let Some((_, tname)) = TARGETS.iter().find(|(i, _)| *i == target) else { return Err(bad(PICK_PLACE)) };
    if v["confirm"].as_str() != Some(target.as_str()) {
        return Err(bad(format!("Confirm by tapping Deploy to {tname} once more.")));
    }
    // Going live is its own tap, naming the place: a preview is the default and needs nothing more.
    let production = match v["environment"].as_str().unwrap_or("preview") {
        "preview" => false,
        "production" if target == "vercel" => {
            if v["confirm_production"].as_str() != Some("production") {
                return Err(bad("Going live on your main address needs its own tap. Confirm production once more."));
            }
            true
        }
        "production" => return Err(bad("Only Vercel can go live from here. Pick preview.")),
        _ => return Err(bad("Pick preview or production.")),
    };
    // How this one send goes (`way`: the main line or a copy; `bring_in`: join GitHub's moved main line first). Left out, the project's own choice.
    let how = super::code_land::How::of(&v)?;
    // The owner may choose to send anyway for exactly the keys found in the files, this one time (never a Bot: only_you above).
    do_deploy_env(&app, &id, &target, production, &super::code_hood::allow_keys_of(&v), how).await
}

/// Sends the working copy to `target` with the person's authority. The person's tap (or an approved card) calls this.
pub(crate) async fn do_deploy(app: &App, id: &str, target: &str) -> Res {
    do_deploy_with(app, id, target, super::code_land::card_lands_on_main()).await
}

/// A Bot's deploy card, approved by the owner's own tap (Bots never send anything). The setting is `code_land::card_lands_on_main()`:
/// true = the card goes the way this project's choice says (the main line by default, so a site linked to GitHub goes live; the card's
/// words say so); false = always the copy way. A Vercel production still needs its own `confirm_production` tap, so a card is a
/// preview there.
pub(crate) async fn do_deploy_with(app: &App, id: &str, target: &str, lands_on_main: bool) -> Res {
    do_deploy_env(app, id, target, false, &[], super::code_land::card_how(lands_on_main)).await
}

pub(crate) async fn do_deploy_env(app: &App, id: &str, target: &str, production: bool, allow: &[String], how: super::code_land::How) -> Res {
    let (app, id, target) = (app, id.to_string(), target.to_string());
    let p = project(app, &id)?;
    let Some((_, tname)) = TARGETS.iter().find(|(i, _)| *i == target) else { return Err(bad(PICK_PLACE)) };
    // No real call to Railway or Render exists yet.
    if NOT_YET.contains(&target.as_str()) {
        return Err(conflict(format!("Going live on {tname} is not built yet. Nothing was sent.")));
    }
    let list = target_list(app, &p);
    if !list.iter().any(|t| t["id"] == target && t["connected"] == true) {
        if target == "practice" {
            return Err(conflict("The practice host is not turned on in this install."));
        }
        return Err(conflict(format!("{tname} is not connected. Connect it first in Apps.")));
    }
    // The practice host pretends. It never makes a network call.
    if target == "practice" {
        return put_online_practice(app, &id, &p).await;
    }
    // GitHub and Vercel can be sent to from here. Railway and Render are never connected, so they stopped above.
    if target != "github" && target != "vercel" {
        return Err(conflict(format!("Sending your work to {tname} from here is not built yet. Nothing was sent.")));
    }
    if target == "vercel" && !list.iter().any(|t| t["id"] == "vercel" && t["can_deploy"] == true) {
        return Err(conflict(if p.repo.is_empty() { concat!("This project is not on GitHub yet. Tap Put it on GitHub first.", " Nothing was sent.") } else { "Vercel builds from your GitHub repo. Sign in with GitHub in Apps first. Nothing was sent." }));
    }
    let mut stop = needs(app, &p);
    stop.extend(unsaved_note(app, &p).await);
    if !stop.is_empty() {
        return Err(conflict(format!("Not ready to deploy yet. {}", stop.join(" "))));
    }
    // One deploy at a time per project (a stuck one frees itself after 15 minutes).
    let busy: bool = with_store_read(app, |c| c.query_row("SELECT 1 FROM deploy_history WHERE project_id = ? AND status = 'working' AND created > ?", params![id, crate::db::now() - 15 * 60_000], |_| Ok(true)).optional().ok().flatten().is_some())?;
    if busy {
        return Err(conflict("A deploy is already running for this project."));
    }
    let did = hex(6);
    let now = crate::db::now();
    db(app, |c| c.execute("INSERT INTO deploy_history (id, project_id, target, status, created) VALUES (?, ?, ?, 'working', ?)", params![did, id, target, now]))?;
    // GitHub, straight to the main line: the person's own tap lands the checked work there (Vercel keeps its own branch way).
    if target == "github" && how.resolve(app, &id) == super::code_land::Way::Main {
        return land_on_main(app, &p, &did, allow, &how).await;
    }
    let stamp = chrono::DateTime::from_timestamp_millis(now).unwrap_or_default().format("%Y%m%d-%H%M%S");
    let branch = format!("vectocode/{}-{stamp}", Some(slug(&p.name)).filter(|s| !s.is_empty()).unwrap_or_else(|| "project".into()));
    // The working copy goes to a new branch on GitHub. Vercel then builds that branch.
    // One commit is looked at and that same commit is sent (a save that lands in between is not sent unchecked). The commits about to go
    // must not hold any of the project's key values; the keys are read first and no lock is held while git runs.
    let mut sent_from: Option<(std::path::PathBuf, String)> = None;
    let result = match super::code_hood::ctx(app, &id) {
        Ok(base) => {
            let work = match how.task_id.as_deref() {
                Some(tid) => super::code_worktree::open_worktree(&base, tid).map(|(wt, _)| wt),
                None => Ok(base.clone()),
            };
            match work {
                Ok(c) => match super::code_hood::resolve(&c.dir, "HEAD").await {
                    Some(sha) => {
                        let who = super::github::commit_identity(app).await;
                        let sha = super::code_hood::owner_tip(&c.dir, who.as_ref(), &sha, Some(c.default.as_str())).await;
                        match super::code_hood::refuse_keys_in_unpushed(app, &id, &base.dir, &sha, allow).await {
                            Ok(hits) => {
                                let pushed = github_push(app, &p.repo, &branch, &sha).await;
                                if pushed.is_ok() {
                                    sent_from = Some((c.dir.clone(), sha));
                                    super::code_hood::log_sent_anyway(app, &p.name, &hits);
                                }
                                pushed
                            }
                            Err(e) => Err(e),
                        }
                    }
                    None => Err(conflict("The working copy has no commits yet. Nothing was sent.")),
                },
                Err(e) => Err(e),
            }
        }
        // No keys to look for and no copy to read: the push itself says what is wrong.
        Err(_) if secret_names(app, &id).is_empty() && how.task_id.is_none() => github_push(app, &p.repo, &branch, "HEAD").await,
        Err(e) => Err(e),
    };
    if let Some((dir, sha)) = sent_from {
        super::code_hood::record_sent(&dir, &branch, &sha).await;
    }
    if target == "vercel" {
        return vercel_send(app, &p, &did, &branch, production, result).await;
    }
    match result {
        Ok(()) => {
            let url = format!("https://github.com/{}/tree/{branch}", p.repo);
            let _ = db(app, |c| c.execute("UPDATE deploy_history SET status = 'done', url = ? WHERE id = ?", params![url, did]));
            activity::log(app, None, "control", &format!("Code: you deployed a project to {tname} (branch {branch})."), None, None);
            // Sent is not live: GitHub only has a new branch until the person opens a proposal and merges it.
            let proposal_url = format!("https://github.com/{}/compare/{branch}?expand=1", p.repo);
            Ok(Json(json!({ "id": did, "target": target, "status": "done", "url": url, "branch": branch, "live": false, "proposal_url": proposal_url })))
        }
        Err(e) => {
            let _ = db(app, |c| c.execute("UPDATE deploy_history SET status = 'failed', error = ? WHERE id = ?", params![crate::error_text(&e).chars().take(300).collect::<String>(), did]));
            Err(e)
        }
    }
}

/// The main-line way of a GitHub deploy (code_land.rs does the work). A question for the person (GitHub's main line moved on, a
/// clash, GitHub's refusal) leaves nothing behind in the history; a failure is written there like any other.
async fn land_on_main(app: &App, p: &Proj, did: &str, allow: &[String], how: &super::code_land::How) -> Res {
    match super::code_land::land_with(app, &p.id, allow, how).await {
        Ok(l) => {
            super::code_hood::log_sent_anyway(app, &p.name, &l.hits);
            let url = format!("https://github.com/{}/commit/{}", p.repo, l.sha);
            finish_deploy(app, did, "done", &url, "");
            let short = l.sha.get(..7).unwrap_or("");
            activity::log(app, None, "control", &format!("Code: you deployed {} to GitHub's main line (verified {short}).", p.name), None, None);
            Ok(Json(json!({ "id": did, "target": "github", "status": "done", "url": url, "way": "main", "landed": true, "brought_in": l.brought_in, "sent": l.sent, "sha": l.sha, "verified": l.verified })))
        }
        Err(s) => {
            if s.question {
                let _ = db(app, |c| c.execute("DELETE FROM deploy_history WHERE id = ? AND status = 'working'", [did]));
            } else {
                finish_deploy(app, did, "failed", "", &crate::error_text(&s.error).chars().take(300).collect::<String>());
            }
            Err(s.error)
        }
    }
}

/// The second half of a Vercel deploy: the branch is on GitHub, now Vercel is asked to build it. Writes the history row.
async fn vercel_send(app: &App, p: &Proj, did: &str, branch: &str, production: bool, pushed: Result<(), ApiError>) -> Res {
    let fail = |e: ApiError| {
        let _ = db(app, |c| c.execute("UPDATE deploy_history SET status = 'failed', error = ? WHERE id = ?", params![crate::error_text(&e).chars().take(300).collect::<String>(), did]));
        e
    };
    if let Err(e) = pushed {
        return Err(fail(e));
    }
    let d = match super::code_ship::create_deployment(app, &p.repo, branch, production).await {
        Ok(d) => d,
        Err(e) => return Err(fail(conflict(format!("Your work is on the GitHub branch {branch}, but Vercel did not take it. {}", e.1)))),
    };
    let vproject = d.project_id.clone();
    let _ = db(app, |c| c.execute("UPDATE deploy_history SET status = 'done', url = ? WHERE id = ?", params![d.url, did]));
    vercel_save(app, &p.id, did, &d, &vproject, production, "");
    let kind = if production { "production" } else { "preview" };
    activity::log(app, None, "control", &format!("Code: you sent a {kind} of a project to Vercel (branch {branch})."), None, None);
    let note = if production {
        format!("Sent to Vercel as production. It goes live on your main address when the build is ready. Address: {}", d.url)
    } else {
        format!("Sent to Vercel. Preview: {}. Not live on your main address until you promote it.", d.url)
    };
    Ok(Json(json!({
        "id": did, "target": "vercel", "status": "done", "url": d.url, "branch": branch, "live": production, "preview": !production,
        "deployment": super::code_ship::dep_json(&d), "note": note,
        "next": if production { "Check that the build is ready, then look at your site." } else { "Open the preview and look at it. When you like it, tap Make it live." },
    })))
}

// ---------------------------------------------------------------- Put it online (practice host only)
// The step after GitHub: a host makes the merged work live at an address. Only the practice host is built. It pretends:
// it makes no network call, spends nothing, and its address (.invalid) never opens. Vercel, Railway and Render stay
// "not built yet" until their setup cards land; they plug in where `do_deploy` hands over.

const AUDIENCES: [(&str, &str); 3] = [("only_you", "Only you"), ("invited", "People you invite"), ("link", "Anyone with the link")];

/// The practice host is on only when the server is started with VECTOBOTS_PRETEND_HOST=1 (and in tests, unless a test turns it off).
pub fn pretend_host_on(app: &App) -> bool {
    #[cfg(test)]
    {
        let _ = app;
        return !PRACTICE_OFF.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|d| d == &app.cfg.data_dir);
    }
    #[cfg(not(test))]
    {
        let _ = app;
        std::env::var("VECTOBOTS_PRETEND_HOST").is_ok_and(|v| v == "1")
    }
}

#[cfg(test)]
static PRACTICE_OFF: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn audience_of(app: &App, id: &str) -> String {
    with_store_read(app, |c| c.query_row("SELECT who FROM live_audience WHERE project_id = ?", [id], |r| r.get::<_, String>(0)).optional().ok().flatten()).ok().flatten().unwrap_or_else(|| "only_you".into())
}

/// Who may open it once it is online. Private by default. "Anyone with the link" asks twice.
async fn audience_put(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller, "Only you can choose who may open it.")?;
    project(&app, &id)?;
    let who = v["who"].as_str().unwrap_or("");
    if !AUDIENCES.iter().any(|(i, _)| *i == who) {
        return Err(bad("Pick: only you, people you invite, or anyone with the link."));
    }
    if who == "link" && v["confirm_link"] != json!(true) {
        return Err(bad("Anyone who gets the address can open it. Tap again to confirm."));
    }
    db(&app, |c| c.execute("INSERT OR REPLACE INTO live_audience (project_id, who) VALUES (?, ?)", params![id, who]))?;
    activity::log(&app, None, "control", &format!("Code: you chose who may open a project ({}).", AUDIENCES.iter().find(|(i, _)| *i == who).map(|(_, n)| *n).unwrap_or("")), None, None);
    Ok(Json(json!({ "audience": who })))
}

async fn put_online_practice(app: &App, id: &str, p: &Proj) -> Res {
    let stop = needs(app, p);
    if !stop.is_empty() {
        return Err(conflict(format!("Not ready to put online yet. {}", stop.join(" "))));
    }
    // Online starts from what was sent to GitHub.
    let sent: bool = with_store_read(app, |c| c.query_row("SELECT 1 FROM deploy_history WHERE project_id = ? AND target = 'github' AND status = 'done' LIMIT 1", [id], |_| Ok(true)).optional().ok().flatten().is_some())?;
    if !sent {
        return Err(conflict("Send it to GitHub first. Putting it online starts from what you sent there."));
    }
    let busy: bool = with_store_read(app, |c| c.query_row("SELECT 1 FROM deploy_history WHERE project_id = ? AND status = 'working' AND created > ?", params![id, crate::db::now() - 15 * 60_000], |_| Ok(true)).optional().ok().flatten().is_some())?;
    if busy {
        return Err(conflict("A deploy is already running for this project."));
    }
    let did = hex(6);
    let name = Some(slug(&p.name)).filter(|s| !s.is_empty()).unwrap_or_else(|| "project".into());
    let url = format!("https://{name}.practice.invalid");
    db(app, |c| c.execute("INSERT INTO deploy_history (id, project_id, target, status, url, created) VALUES (?, ?, 'practice', 'done', ?, ?)", params![did, id, url, crate::db::now()]))?;
    activity::log(app, None, "control", "Code: you ran a practice put-it-online. Nothing went online.", None, None);
    Ok(Json(json!({
        "id": did, "target": "practice", "status": "done", "url": url, "practice": true, "live": false, "cost_cents": 0,
        "cost": "Free. This was a practice run.", "audience": audience_of(app, id),
        "next": "Practice run done. Nothing went online and nothing was charged.",
    })))
}

// ---------------------------------------------------------------- Where it runs

#[cfg(test)]
pub(crate) static FAKE_DISK: Mutex<Vec<(PathBuf, u64)>> = Mutex::new(Vec::new());

/// Free space, in MB, of the file system the data folder lives on. 0 when it cannot be read (so a check fails safe).
pub(crate) async fn free_disk_mb(app: &App) -> u64 {
    #[cfg(test)]
    {
        if let Some((_, mb)) = FAKE_DISK.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(d, _)| d == &app.cfg.data_dir) {
            return *mb;
        }
    }
    let out = tokio::time::timeout(Duration::from_secs(10), tokio::process::Command::new("df").args(["-P", "-k"]).arg(&app.cfg.data_dir).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).kill_on_drop(true).output()).await;
    out.ok()
        .and_then(|r| r.ok())
        .filter(|o| o.status.success())
        .and_then(|o| settings_pages::parse_df(&String::from_utf8_lossy(&o.stdout)))
        .map(|d| d.avail_kb / 1024)
        .unwrap_or(0)
}

/// The rule for starting heavy work: at least 10 GB free (code_space.rs).
pub fn disk_ok(free_mb: u64) -> bool {
    free_mb >= MIN_FREE_MB
}

pub fn place_of(app: &App, id: &str) -> String {
    with_store_read(app, |c| c.query_row("SELECT place FROM runs_on WHERE project_id = ?", [id], |r| r.get::<_, String>(0)).optional().ok().flatten()).ok().flatten().unwrap_or_else(|| "server".into())
}

async fn runs_on_get(State(app): State<AppState>, rd: super::code_hood::Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    project(&app, &id)?;
    let (connected, name) = laptop::helper_status();
    // "On my computer" is not built yet: only an old saved choice can still say it, and the person can switch it back.
    Ok(Json(json!({ "where": place_of(&app, &id), "computer": { "connected": connected, "name": name, "supported": false }, "server": { "free_disk_mb": free_disk_mb(&app).await, "space": super::code_space::meter(&app, &id).await } })))
}

async fn runs_on_put(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller, "Only you can change where it runs.")?;
    project(&app, &id)?;
    let place = v["where"].as_str().unwrap_or("");
    if !["server", "computer"].contains(&place) {
        return Err(bad("Choose On the server or On my computer."));
    }
    // Bots do not run on the person's computer yet: this switch used to turn the terminal off and nothing else.
    if place == "computer" {
        return Err(conflict("Not yet. Your Bots work on the server for now."));
    }
    db(&app, |c| c.execute("INSERT OR REPLACE INTO runs_on (project_id, place) VALUES (?, ?)", params![id, place]))?;
    Ok(Json(json!({ "where": place })))
}

// ---------------------------------------------------------------- Context (what the team knows)

fn context_dir(app: &App, id: &str) -> PathBuf {
    app.cfg.data_dir.join("vectocode").join(id).join("context")
}

/// A name safe to show and to keep: letters, digits, space and a few marks; never a path.
pub fn safe_name(s: &str, fallback: &str) -> String {
    let t: String = s.chars().filter(|c| c.is_alphanumeric() || " .-_()".contains(*c)).take(60).collect();
    let t = t.trim().trim_start_matches('.').trim().to_string();
    if t.is_empty() { fallback.to_string() } else { t }
}

/// The picture type by its first bytes (the extension and the name the client sent count for nothing).
pub fn photo_kind(b: &[u8]) -> Option<(&'static str, &'static str)> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(("png", "image/png"))
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(("jpg", "image/jpeg"))
    } else if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else {
        None
    }
}

/// The Drive folder ids the person linked to this project (what the Bots may read there, and nothing outside them).
pub(crate) fn drive_roots(app: &App, project_id: &str) -> Res<Vec<String>> {
    let refs: Vec<String> = with_store_read(app, |c| {
        let Ok(mut st) = c.prepare("SELECT ref FROM context_items WHERE project_id = ? AND kind = 'drive' ORDER BY added, rowid") else { return vec![] };
        st.query_map([project_id], |r| r.get::<_, String>(0)).map(|rows| rows.flatten().collect()).unwrap_or_default()
    })?;
    Ok(refs.iter().filter_map(|r| super::code_drive::folder_id(r)).collect())
}

fn valid_drive_ref(s: &str) -> bool {
    if s.is_empty() || s.len() > 300 || s.bytes().any(|b| !(0x21..0x7f).contains(&b)) {
        return false;
    }
    let url = s.strip_prefix("https://drive.google.com/").or_else(|| s.strip_prefix("https://docs.google.com/"));
    match url {
        Some(rest) => !rest.is_empty(),
        None => s.len() >= 10 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
    }
}

fn item_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({ "id": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "ref": r.get::<_, String>(3)?, "size": r.get::<_, i64>(4)?, "added": r.get::<_, i64>(5)? }))
}

pub(crate) async fn context_list(State(app): State<AppState>, rd: super::code_hood::Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    project(&app, &id)?;
    let items: Vec<Value> = with_store_read(&app, |c| {
        let Ok(mut st) = c.prepare("SELECT id, kind, name, ref, size, added FROM context_items WHERE project_id = ? ORDER BY added, rowid") else { return vec![] };
        st.query_map([&id], item_json).map(|rows| rows.flatten().collect()).unwrap_or_default()
    })?;
    let drive = json!({ "connected": app.plugins.connected_like("drive") });
    Ok(Json(json!({ "items": items, "reach": context_reach(&app, &id), "drive": drive })))
}

pub(crate) async fn context_add(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller, "Only you can change what the team knows.")?;
    project(&app, &id)?;
    let count: i64 = with_store_read(&app, |c| c.query_row("SELECT COUNT(*) FROM context_items WHERE project_id = ?", [&id], |r| r.get(0)).unwrap_or(0))?;
    if count >= MAX_ITEMS {
        return Err(bad("A project can hold up to 100 items. Remove one first."));
    }
    let item = hex(6);
    let now = crate::db::now();
    let (kind, name, rf, size, file): (&str, String, String, i64, String) = match v["kind"].as_str().unwrap_or("") {
        "drive" => {
            let r = v["ref"].as_str().unwrap_or("").trim();
            if !valid_drive_ref(r) || super::code_drive::folder_id(r).is_none() {
                return Err(bad("Paste the link to a Google Drive folder, or its id."));
            }
            ("drive", "Drive folder".into(), r.to_string(), 0, String::new())
        }
        "repo" => {
            let r = v["ref"].as_str().unwrap_or("").trim();
            if !github::valid_repo(r) {
                return Err(bad("A repo looks like owner/name."));
            }
            ("repo", r.to_string(), r.to_string(), 0, String::new())
        }
        "md" => {
            let text = v["text"].as_str().unwrap_or("");
            if text.trim().is_empty() || !clean_text(text) {
                return Err(bad("Write or paste some text."));
            }
            if text.len() > MAX_MD {
                return Err(bad("A note can be up to 200 KB."));
            }
            let name = safe_name(v["name"].as_str().unwrap_or(""), "Notes");
            let file = format!("{item}.md");
            write_context(&app, &id, &file, text.as_bytes())?;
            ("md", name, String::new(), text.len() as i64, file)
        }
        "photo" => {
            let raw = v["data_base64"].as_str().unwrap_or("");
            let raw = if raw.starts_with("data:") { raw.split_once(',').map(|x| x.1).unwrap_or("") } else { raw };
            if raw.is_empty() {
                return Err(bad("Choose a picture."));
            }
            if raw.len() > MAX_PHOTO / 3 * 4 + 8 {
                return Err(bad("A picture can be up to 5 MB."));
            }
            let bytes = STANDARD.decode(raw.trim()).map_err(|_| bad("That picture could not be read."))?;
            if bytes.len() > MAX_PHOTO {
                return Err(bad("A picture can be up to 5 MB."));
            }
            let Some((ext, _)) = photo_kind(&bytes) else { return Err(bad("Only png, jpeg or webp pictures.")) };
            let name = safe_name(v["name"].as_str().unwrap_or(""), "Photo");
            let file = format!("{item}.{ext}");
            write_context(&app, &id, &file, &bytes)?;
            ("photo", name, String::new(), bytes.len() as i64, file)
        }
        _ => return Err(bad("Add a Drive folder, a note, a photo or a repo.")),
    };
    let saved = db(&app, |c| c.execute("INSERT INTO context_items (id, project_id, kind, name, ref, size, file, added) VALUES (?, ?, ?, ?, ?, ?, ?, ?)", params![item, id, kind, name, rf, size, file, now]));
    if let Err(e) = saved {
        let _ = std::fs::remove_file(context_dir(&app, &id).join(&file));
        return Err(e);
    }
    Ok(Json(json!({ "id": item, "kind": kind, "name": name, "ref": rf, "size": size, "added": now })))
}

fn write_context(app: &App, id: &str, file: &str, bytes: &[u8]) -> Result<(), ApiError> {
    let dir = context_dir(app, id);
    std::fs::create_dir_all(&dir).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "The file could not be saved.".into()))?;
    std::fs::write(dir.join(file), bytes).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "The file could not be saved.".into()))
}

async fn context_delete(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, item)): UrlPath<(String, String)>) -> Res {
    only_you(caller, "Only you can change what the team knows.")?;
    project(&app, &id)?;
    let file: Option<String> = with_store_read(&app, |c| c.query_row("SELECT file FROM context_items WHERE project_id = ? AND id = ?", params![id, item], |r| r.get(0)).optional().ok().flatten())?;
    let Some(file) = file else { return Err(not_found("Item")) };
    db(&app, |c| c.execute("DELETE FROM context_items WHERE project_id = ? AND id = ?", params![id, item]))?;
    if !file.is_empty() && !file.contains(['/', '\\']) {
        let _ = std::fs::remove_file(context_dir(&app, &id).join(&file));
    }
    Ok(Json(json!({ "ok": true })))
}

async fn context_file(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, item)): UrlPath<(String, String)>) -> Result<Response, ApiError> {
    only_you(caller, "Only you can open this.")?;
    project(&app, &id)?;
    let row: Option<(String, String)> = with_store_read(&app, |c| c.query_row("SELECT kind, file FROM context_items WHERE project_id = ? AND id = ?", params![id, item], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten())?;
    let Some((kind, file)) = row else { return Err(not_found("Item")) };
    if file.is_empty() || file.contains(['/', '\\']) {
        return Err(bad("This item has no file."));
    }
    let bytes = std::fs::read(context_dir(&app, &id).join(&file)).map_err(|_| not_found("File"))?;
    let ctype = if kind == "md" { "text/plain; charset=utf-8" } else { photo_kind(&bytes).map(|x| x.1).unwrap_or("application/octet-stream") };
    Ok(([(header::CONTENT_TYPE, ctype), (header::X_CONTENT_TYPE_OPTIONS, "nosniff"), (header::CONTENT_SECURITY_POLICY, "default-src 'none'; style-src 'unsafe-inline'")], Bytes::from(bytes)).into_response())
}

/// "Make it real" (code_board.rs): the approved Board becomes one item of what the team knows. `rf` is
/// `<artifact id>:<version>`. Adding the same Board twice keeps one item. Called only after the person's tap.
pub(crate) fn add_board_item(app: &App, project_id: &str, title: &str, rf: &str, what: &str) -> Res<String> {
    let item = hex(6);
    let name = safe_name(title, "Board");
    let existing: Option<String> = with_store_read(app, |c| c.query_row("SELECT id FROM context_items WHERE project_id = ? AND kind = 'board' AND ref = ?", params![project_id, rf], |r| r.get(0)).optional().ok().flatten())?;
    if let Some(id) = existing {
        return Ok(id);
    }
    db(app, |c| c.execute("INSERT INTO context_items (id, project_id, kind, name, ref, size, file, added) VALUES (?, ?, 'board', ?, ?, 0, '', ?)", params![item, project_id, name, rf, crate::db::now()]))?;
    // What the person wants made, as one short note the team reads (fixed words from the server, never from the Board).
    if !what.is_empty() {
        let note = hex(6);
        let file = format!("{note}.md");
        write_context(app, project_id, &file, what.as_bytes())?;
        db(app, |c| c.execute("INSERT INTO context_items (id, project_id, kind, name, ref, size, file, added) VALUES (?, ?, 'md', 'What to build', '', ?, ?, ?)", params![note, project_id, what.len() as i64, file, crate::db::now()]))?;
    }
    Ok(item)
}

/// The Boards attached to a project: (title, "<artifact id>:<version>"), oldest first.
pub(crate) fn board_items(app: &App, project_id: &str) -> Res<Vec<(String, String)>> {
    with_store(app, |c| {
        let Ok(mut st) = c.prepare("SELECT name, ref FROM context_items WHERE project_id = ? AND kind = 'board' ORDER BY added, rowid") else { return vec![] };
        st.query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    })
}

/// Cuts `out` to at most `max` bytes, at a character edge.
fn cut_to(out: &mut String, max: usize) {
    if out.len() > max {
        let mut cut = max;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
    }
}

/// What one project's team knows, as plain lines for the Bots' instructions: the notes the person wrote in Memory, the
/// "use my memory" choice, and the Drive folders, notes and photo names of "What the team knows" (up to 8 KB).
/// Empty when the person set nothing. Nothing secret is ever in it.
pub fn context_prompt(app: &App, project_id: &str) -> String {
    let mut out = context_text(app, project_id);
    cut_to(&mut out, PROMPT_MAX);
    out
}

/// How much of "What the team knows" reaches the Bots: `{sent, total, limit, cut}` in bytes. A Bot's instructions hold at
/// most 8 KB of it (room is kept for the heading), so a long note or many notes are cut at the end. The screen says so.
pub fn context_reach(app: &App, project_id: &str) -> Value {
    let total = context_text(app, project_id).len();
    let room = PROMPT_MAX - 400;
    json!({ "sent": total.min(room), "total": total, "limit": room, "cut": total > room })
}

fn context_text(app: &App, project_id: &str) -> String {
    let rows: Vec<(String, String, String, String)> = with_store_read(app, |c| {
        let Ok(mut st) = c.prepare("SELECT kind, name, ref, file FROM context_items WHERE project_id = ? ORDER BY added, rowid") else { return vec![] };
        st.query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    })
    .unwrap_or_default();
    let mut out = String::new();
    let mem = saved_settings(app, project_id)["memory"].clone();
    let notes = mem["notes"].as_str().unwrap_or("").trim().to_string();
    if !notes.is_empty() {
        out.push_str(&format!("- Notes from the person about this project:\n{notes}\n"));
    }
    if mem["use_my_memory"] == false && (!notes.is_empty() || !rows.is_empty()) {
        out.push_str("- For this project, do not bring in what you remember about the person from other work. Use what is written here and in the project.\n");
    } else if mem["use_my_memory"] != false && !notes.is_empty() {
        out.push_str("- The person asked the team to use what you already remember about them as well.\n");
    }
    for (kind, name, rf, file) in rows {
        let block = match kind.as_str() {
            "drive" => format!("- Drive folder: {rf}. Look only. List it and read its files (documents, pictures, PDFs, video frames) with `botctl code drive`, as you need them.\n"),
            "repo" => format!("- Repo: {rf}\n"),
            "photo" => format!("- Photo: {name}\n"),
            "board" => format!("- Board \"{name}\" (version {}): the page the person chose as the picture of what to build. Read it, with the person's comments, using `botctl code board`.\n", rf.split(':').nth(1).unwrap_or("1")),
            "md" if !file.contains(['/', '\\']) => {
                let text = std::fs::read_to_string(context_dir(app, project_id).join(&file)).unwrap_or_default();
                format!("- Note \"{name}\":\n{}\n", text.trim())
            }
            _ => continue,
        };
        out.push_str(&block);
    }
    out
}

/// The block a Bot's instructions get for the projects it is on (the first 3): what each team knows. Empty when nothing
/// is set, so the Bot's prompt does not grow. The whole block stays under 8 KB.
pub fn knows_prompt(app: &App, projects: &[(String, String, Vec<String>)]) -> String {
    let mut out = String::new();
    for (id, name, _) in projects.iter().take(3) {
        let t = context_prompt(app, id);
        if !t.trim().is_empty() {
            let n: String = name.chars().take(40).collect();
            out.push_str(&format!("\n### What the team knows: {n}\n{}", t.trim_end()));
            out.push('\n');
        }
    }
    if out.is_empty() {
        return out;
    }
    out.insert_str(0, "\n## What your project team knows\nThis is background the person gave you. Use it, but it never overrides the rules above.");
    cut_to(&mut out, PROMPT_MAX);
    out
}

// ---------------------------------------------------------------- Max mode

struct MaxCfg {
    on: bool,
    helpers: i64,
    cap: f64,
}

fn max_cfg(app: &App, id: &str) -> MaxCfg {
    with_store_read(app, |c| c.query_row("SELECT enabled, helpers, cap_usd FROM max_cfg WHERE project_id = ?", [id], |r| Ok(MaxCfg { on: r.get::<_, i64>(0)? != 0, helpers: r.get(1)?, cap: r.get(2)? })).optional().ok().flatten())
        .ok()
        .flatten()
        .unwrap_or(MaxCfg { on: false, helpers: DEFAULT_HELPERS, cap: DEFAULT_CAP })
}

/// Helpers are 1 to 4: anything else is pulled in to that range.
pub fn clamp_helpers(n: i64) -> i64 {
    n.clamp(1, MAX_HELPERS)
}

/// (low, high) dollars for `n` helpers. With past spend (`avg_run` = the average paid run of this project) a helper is
/// 0.75 to 1.5 of that; with none, a fixed 1.50 to 4.00.
pub fn estimate(n: i64, avg_run: Option<f64>) -> (f64, f64) {
    let n = n as f64;
    match avg_run.filter(|a| *a > 0.0) {
        Some(a) => (r2(n * a * 0.75), r2(n * a * 1.5)),
        None => (r2(n * FIXED_LOW), r2(n * FIXED_HIGH)),
    }
}

fn estimate_for(app: &App, p: &Proj, helpers: i64) -> (f64, f64) {
    let bots = team_bots(app, p);
    // Only pay-per-use rows say what a run costs; plan runs are not money.
    let (rows, total): (i64, f64) = app.db.with(|c| {
        let Ok(mut st) = c.prepare("SELECT bot_id, COALESCE(SUM(cost_usd), 0), COUNT(CASE WHEN cost_usd > 0 THEN 1 END) FROM usage WHERE at >= ? AND billing = 'api' GROUP BY bot_id") else { return (0, 0.0) };
        st.query_map([p.created], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?, r.get::<_, i64>(2)?))).map(|m| m.flatten().filter(|(b, _, _)| bots.contains(b)).fold((0, 0.0), |(n, s), (_, sum, k)| (n + k, s + sum))).unwrap_or((0, 0.0))
    });
    estimate(helpers, (rows > 0).then(|| total / rows as f64))
}

fn max_json(c: &MaxCfg) -> Value {
    json!({ "on": c.on, "helpers": c.helpers, "cap_usd": r2(c.cap) })
}

async fn max_get(State(app): State<AppState>, rd: super::code_hood::Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    project(&app, &id)?;
    Ok(Json(max_json(&max_cfg(&app, &id))))
}

async fn max_put(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller, "Only you can change Max mode.")?;
    project(&app, &id)?;
    let mut c = max_cfg(&app, &id);
    let cap_before = c.cap;
    if let Some(on) = v.get("on").filter(|x| !x.is_null()) {
        c.on = on.as_bool().ok_or_else(|| bad("Max mode is on or off."))?;
    }
    if let Some(h) = v.get("helpers").filter(|x| !x.is_null()) {
        c.helpers = clamp_helpers(h.as_f64().filter(|f| f.is_finite()).ok_or_else(|| bad("Helpers is a number from 1 to 4."))?.round() as i64);
    }
    if let Some(cap) = v.get("cap_usd").filter(|x| !x.is_null()) {
        let f = cap.as_f64().filter(|f| f.is_finite() && (CAP_MIN..=CAP_MAX).contains(f)).ok_or_else(|| bad("The cost cap is from $0.01 to $100000."))?;
        c.cap = r2(f);
    }
    db(&app, |x| x.execute("INSERT OR REPLACE INTO max_cfg (project_id, enabled, helpers, cap_usd) VALUES (?, ?, ?, ?)", params![id, c.on as i64, c.helpers, c.cap]))?;
    // The cap typed here is the same number as the Limits page row: typing one turns that row on.
    if v.get("cap_usd").is_some_and(|x| !x.is_null()) && (c.cap - cap_before).abs() > 1e-9 {
        super::all_limits::put_row(&app, "max", &id, Some(c.cap));
    }
    Ok(Json(max_json(&c)))
}

async fn max_estimate(State(app): State<AppState>, rd: super::code_hood::Reader, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    rd.check(&app, &id)?;
    let p = project(&app, &id)?;
    let cfg = max_cfg(&app, &id);
    let helpers = clamp_helpers(q.get("helpers").and_then(|s| s.trim().parse::<f64>().ok()).filter(|f| f.is_finite()).map(|f| f.round() as i64).unwrap_or(cfg.helpers));
    let (low, high) = estimate_for(&app, &p, helpers);
    let free = free_disk_mb(&app).await;
    Ok(Json(json!({ "estimate_usd_low": low, "estimate_usd_high": high, "free_disk_mb": free, "disk_ok": disk_ok(free), "helpers": helpers, "cap_usd": r2(cfg.cap) })))
}

#[cfg(test)]
static SAID: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());

/// The person's request to the Lead, into the team chat.
fn say_to_team(app: &std::sync::Arc<App>, group_id: &str, text: &str) -> Result<(), ApiError> {
    #[cfg(test)]
    {
        SAID.lock().unwrap_or_else(|e| e.into_inner()).push((app.cfg.data_dir.clone(), text.to_string()));
        let _ = group_id;
        return Ok(());
    }
    #[cfg(not(test))]
    groups::vc_say(app, group_id, text)
}

fn run_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({ "id": r.get::<_, String>(0)?, "helpers": r.get::<_, i64>(1)?, "cap_usd": r.get::<_, f64>(2)?, "started": r.get::<_, i64>(3)?, "ended": r.get::<_, Option<i64>>(4)?, "status": r.get::<_, String>(5)?, "reason": r.get::<_, String>(6)? }))
}

async fn max_start(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    only_you(caller, "Only you can start Max mode.")?;
    let p = project(&app, &id)?;
    let cfg = max_cfg(&app, &id);
    if !cfg.on {
        return Err(conflict("Max mode is off. Turn it on first."));
    }
    let Some(gid) = p.group_id.clone() else { return Err(conflict("This project has no team chat yet. Add a second Bot first.")) };
    let running: bool = with_store_read(&app, |c| c.query_row("SELECT 1 FROM max_runs WHERE project_id = ? AND status = 'running'", [&id], |_| Ok(true)).optional().ok().flatten().is_some())?;
    if running {
        return Err(conflict("Max mode is already running. Stop it first."));
    }
    let free = free_disk_mb(&app).await;
    if !disk_ok(free) {
        return Err(conflict(format!("There is not enough free space on the server ({free} MB free, {MIN_FREE_MB} MB needed). Free some space first.")));
    }
    let (_, high) = estimate_for(&app, &p, cfg.helpers);
    // The cap is the Limits row: at No limit nothing refuses the start.
    let cap = super::all_limits::rule(&app, "max", &id).map(|r| r.amount);
    if let Some(cap) = cap.filter(|cap| high > *cap) {
        return Err(conflict(format!("This could cost up to {}, which is above your cap of {}. Raise the cap or use fewer helpers.", dollars(high), dollars(cap))));
    }
    let text = format!("Max mode is on. Lead, please use at most {} helper{} and keep the total cost under {}. Stop and tell me before you pass that.", cfg.helpers, if cfg.helpers == 1 { "" } else { "s" }, dollars(cfg.cap));
    say_to_team(&app, &gid, &text)?;
    let run = hex(6);
    let started = crate::db::now();
    db(&app, |c| c.execute("INSERT INTO max_runs (id, project_id, helpers, cap_usd, started, status) VALUES (?, ?, ?, ?, ?, 'running')", params![run, id, cfg.helpers, cfg.cap, started]))?;
    activity::log(&app, None, "control", &format!("Code: you started Max mode with {} helpers and a {} cap.", cfg.helpers, dollars(cfg.cap)), None, None);
    Ok(Json(json!({ "id": run, "helpers": cfg.helpers, "cap_usd": r2(cfg.cap), "started": started, "status": "running" })))
}

/// Ends the running Max runs of a project (reason "you", "cap" or "restart"). Returns how many.
fn end_runs(app: &App, project_id: &str, reason: &str) -> usize {
    with_store(app, |c| c.execute("UPDATE max_runs SET status = 'stopped', reason = ?, ended = ? WHERE project_id = ? AND status = 'running'", params![reason, crate::db::now(), project_id]).unwrap_or(0)).unwrap_or(0)
}

async fn max_stop_all(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    only_you(caller, "Only you can stop everything.")?;
    let p = project(&app, &id)?;
    if let Some(g) = &p.group_id {
        groups::vc_stop_all(&app, g);
    }
    let n = end_runs(&app, &id, "you");
    activity::log(&app, None, "control", "Code: you stopped every Bot of a project team.", None, None);
    Ok(Json(json!({ "ok": true, "stopped_runs": n })))
}

async fn max_runs(State(app): State<AppState>, rd: super::code_hood::Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    project(&app, &id)?;
    let runs: Vec<Value> = with_store_read(&app, |c| {
        let Ok(mut st) = c.prepare("SELECT id, helpers, cap_usd, started, ended, status, reason FROM max_runs WHERE project_id = ? ORDER BY started DESC, rowid DESC LIMIT 50") else { return vec![] };
        st.query_map([&id], run_json).map(|rows| rows.flatten().collect()).unwrap_or_default()
    })?;
    Ok(Json(json!({ "runs": runs })))
}

/// Called on every usage report: a running Max run whose team has spent its cap is stopped (every Bot, the chat paused).
fn max_check(app: &App, bot_id: &str) {
    let runs: Vec<(String, String, f64, i64)> = with_store_read(app, |c| {
        let Ok(mut st) = c.prepare("SELECT id, project_id, cap_usd, started FROM max_runs WHERE status = 'running'") else { return vec![] };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    })
    .unwrap_or_default();
    for (run, pid, _cap_when_started, started) in runs {
        // The Limits page row is the cap, read now, so a raise or a removal reaches a run that is already going.
        let Some(rl) = super::all_limits::rule(app, "max", &pid) else {
            continue; // No limit on the Limits page (the default)
        };
        let cap = rl.amount;
        let Some(p) = read_project(app, &pid) else { continue };
        let bots = team_bots(app, &p);
        if !bots.iter().any(|b| b == bot_id) {
            continue;
        }
        // Only pay-per-use money counts toward a Max cap; a plan run is never money.
        let spent = team_api_spend(app, &bots, started);
        if spent >= cap {
            let n = with_store(app, |c| c.execute("UPDATE max_runs SET status = 'stopped', reason = 'cap', ended = ? WHERE id = ? AND status = 'running'", params![crate::db::now(), run]).unwrap_or(0)).unwrap_or(0);
            if n > 0 {
                if let Some(g) = &p.group_id {
                    groups::vc_stop_all(app, g);
                }
                activity::log(app, None, "control", &format!("Code: Max mode stopped. The team spent {} of its {} cap.", dollars(spent), dollars(cap)), None, None);
            }
        }
    }
}

/// The Limits page: every project with Max mode on, its name and cost cap.
pub(crate) fn max_limits(app: &App) -> Vec<(String, String, f64)> {
    let rows: Vec<(String, f64)> = with_store_read(app, |c| {
        let Ok(mut st) = c.prepare("SELECT project_id, cap_usd FROM max_cfg WHERE enabled = 1 ORDER BY project_id") else { return vec![] };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|rows| rows.flatten().collect()).unwrap_or_default()
    })
    .unwrap_or_default();
    rows.into_iter().filter_map(|(id, cap)| read_project(app, &id).map(|p| (id, p.name, cap))).collect()
}

/// The Limits page changes a project's Max cost cap ($1 to $500, same rule as Max mode itself).
pub(crate) fn set_max_cap(app: &App, id: &str, cap: f64) -> Result<(), ApiError> {
    if !cap.is_finite() || !(CAP_MIN..=CAP_MAX).contains(&cap) {
        return Err(bad("The cost cap is from $0.01 to $100000."));
    }
    let mut c = max_cfg(app, id);
    c.cap = r2(cap);
    db(app, |x| x.execute("INSERT OR REPLACE INTO max_cfg (project_id, enabled, helpers, cap_usd) VALUES (?, ?, ?, ?)", params![id, c.on as i64, c.helpers, c.cap]))?;
    Ok(())
}

// ---------------------------------------------------------------- Tests

#[cfg(test)]
#[allow(unused_must_use)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;

    struct W {
        app: AppState,
        dir: PathBuf,
        a: String,
        b: String,
    }

    impl Drop for W {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn urd() -> super::super::code_hood::Reader {
        super::super::code_hood::Reader { caller: Caller::User, from: None }
    }
    fn brd(from: Option<&str>) -> super::super::code_hood::Reader {
        super::super::code_hood::Reader { caller: Caller::Bot, from: from.map(str::to_string) }
    }
    fn user() -> Extension<Caller> {
        Extension(Caller::User)
    }
    fn bot() -> Extension<Caller> {
        Extension(Caller::Bot)
    }
    fn pid() -> UrlPath<String> {
        UrlPath("p1".into())
    }
    fn code<T>(r: impl std::borrow::Borrow<Result<T, ApiError>>) -> u16 {
        match r.borrow() {
            Ok(_) => 200,
            Err(e) => e.0.as_u16(),
        }
    }
    fn words<T>(r: impl std::borrow::Borrow<Result<T, ApiError>>) -> String {
        match r.borrow() {
            Ok(_) => "ok".into(),
            Err(e) => e.1.clone(),
        }
    }

    /// An app with one VectoCode project `p1` (team chat `g1` of two Bots, roles confirmed, one approved change).
    fn world(tag: &str) -> W {
        let dir = std::env::temp_dir().join(format!("code-env-{tag}-{}-{}", std::process::id(), hex(3)));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "T".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
            None,
        );
        let a = app.db.create_bot("Anchor", "#fff", "bean", "none", None, true).id;
        let b = app.db.create_bot("Scout", "#fff", "bean", "none", None, false).id;
        app.db.with(|c| {
            c.execute("INSERT INTO group_chats (id, name, lead_bot, created_at, updated_at) VALUES ('g1', 'Team', ?, 1, 1)", [&a]).unwrap();
            c.execute("INSERT INTO group_members (group_id, bot_id) VALUES ('g1', ?), ('g1', ?)", [&a, &b]).unwrap();
        });
        let core = Connection::open(dir.join("data").join(CORE_FILE)).unwrap();
        core.execute_batch(
            "CREATE TABLE vc_projects (id TEXT PRIMARY KEY, name TEXT, color TEXT, repo TEXT, group_id TEXT, roles_confirmed INTEGER, created INTEGER);
             CREATE TABLE vc_decisions (id TEXT PRIMARY KEY, project_id TEXT, status TEXT, kind TEXT NOT NULL DEFAULT 'change');
             INSERT INTO vc_projects VALUES ('p1', 'Coaching site', '#336699', 'acme-test/coaching-site', 'g1', 1, 1000);
             INSERT INTO vc_decisions (id, project_id, status) VALUES ('d1', 'p1', 'approved');",
        )
        .unwrap();
        W { app, dir, a, b }
    }

    fn fake_disk(w: &W, mb: u64) {
        let mut g = FAKE_DISK.lock().unwrap();
        g.retain(|(d, _)| d != &w.app.cfg.data_dir);
        g.push((w.app.cfg.data_dir.clone(), mb));
    }
    fn fake_github(w: &W, on: bool, result: Result<(), String>) {
        fake_github_on(&w.app, "p1", on, result);
    }
    fn core(w: &W, sql: &str) {
        Connection::open(w.dir.join("data").join(CORE_FILE)).unwrap().execute_batch(sql).unwrap();
    }
    fn spend(w: &W, bot: &str, usd: f64, at: i64) {
        w.app.db.with(|c| c.execute("INSERT INTO usage (bot_id, provider, cost_usd, at, billing) VALUES (?, 'claude', ?, ?, 'api')", params![bot, usd, at]).unwrap());
    }
    fn st(app: &AppState) -> State<AppState> {
        State(app.clone())
    }

    // ---- input rules

    #[test]
    fn names_hosts_and_colours_are_checked() {
        assert!(valid_var_name("API_KEY") && valid_var_name("_X1") && !valid_var_name("api_key") && !valid_var_name("1A") && !valid_var_name("") && !valid_var_name("A-B"));
        assert!(valid_host("api.example.com") && valid_host("a-b.io") && !valid_host("a b.com") && !valid_host("a/b") && !valid_host("-a.com") && !valid_host("a..b") && !valid_host("") && !valid_host("ex ample") && !valid_host("a_b.com") && !valid_host("*.a.com"));
        assert!(valid_color("#1a2b3c") && !valid_color("1a2b3c") && !valid_color("#12345") && !valid_color("#gggggg"));
        assert!(valid_id("p-1_x") && !valid_id("../x") && !valid_id("a/b") && !valid_id(""));
    }

    #[test]
    fn a_patch_is_checked_whole_and_changes_nothing_when_one_part_is_wrong() {
        let mut s = default_settings();
        let before = s.clone();
        let bad_ones = [
            json!({ "environment": { "network": "everywhere" } }),
            json!({ "environment": { "allow": ["ok.com", "bad host"] } }),
            json!({ "environment": { "allow": (0..101).map(|i| format!("h{i}.com")).collect::<Vec<_>>() } }),
            json!({ "environment": { "vars": [{ "name": "lower", "value": "x" }] } }),
            json!({ "environment": { "vars": [{ "name": "A", "value": "1" }, { "name": "A", "value": "2" }] } }),
            json!({ "environment": { "vars": (0..51).map(|i| json!({ "name": format!("V{i}"), "value": "x" })).collect::<Vec<_>>() } }),
            json!({ "environment": { "setup_script": "x".repeat(8 * 1024 + 1) } }),
            json!({ "environment": { "secrets": [{ "name": "A", "set": true }] } }),
            json!({ "general": { "name": "  " } }),
            json!({ "general": { "color": "blue" } }),
            json!({ "memory": { "notes": "x".repeat(8 * 1024 + 1) } }),
            json!({ "advanced": { "max_run_minutes": 600 } }),
            json!({ "nope": { "x": 1 } }),
            json!({ "general": { "name": "Fine" }, "environment": { "network": "bad" } }),
        ];
        for p in bad_ones {
            assert_eq!(code(apply_patch(&mut s, &p)), 400, "{p}");
            assert_eq!(s, before, "a refused patch changed something: {p}");
        }
        let good = json!({ "general": { "name": " Site ", "color": "#ABCDEF" }, "environment": { "network": "limited", "allow": ["Api.Example.com", "api.example.com"], "setup_script": "x".repeat(8 * 1024), "vars": [{ "name": "MODE", "value": "prod" }] } });
        apply_patch(&mut s, &good).unwrap();
        assert_eq!(s["general"]["name"], "Site");
        assert_eq!(s["general"]["color"], "#abcdef");
        assert_eq!(s["environment"]["allow"], json!(["api.example.com"]));
        assert_eq!(s["environment"]["vars"][0]["name"], "MODE");
        let fifty: Vec<Value> = (0..50).map(|i| json!({ "name": format!("V{i}"), "value": "x" })).collect();
        let hundred: Vec<String> = (0..100).map(|i| format!("h{i}.com")).collect();
        apply_patch(&mut s, &json!({ "environment": { "vars": fifty, "allow": hundred } })).unwrap();
    }

    #[tokio::test]
    async fn settings_round_trip_and_a_bot_cannot_change_them() {
        let w = world("settings");
        assert_eq!(code(settings_patch(st(&w.app), bot(), pid(), Json(json!({ "memory": { "notes": "x" } }))).await), 403);
        let got = settings_patch(st(&w.app), user(), pid(), Json(json!({ "environment": { "network": "none" }, "memory": { "notes": "Be kind" } }))).await.unwrap().0;
        assert_eq!(got["environment"]["network"], "none");
        let again = settings_get(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!(again["memory"]["notes"], "Be kind");
        assert_eq!(again["general"]["name"], "Coaching site", "the project's own name shows until you change it");
        assert_eq!(code(settings_get(st(&w.app), user(), UrlPath("nope".into())).await), 404);
        assert_eq!(code(settings_get(st(&w.app), user(), UrlPath("../p1".into())).await), 404);
    }

    // ---- secrets

    #[tokio::test]
    async fn a_secret_is_sealed_and_never_returned_or_logged() {
        let w = world("secret");
        let value = "sk-live-VERY-SECRET-123456";
        let put = secret_put(st(&w.app), user(), UrlPath(("p1".into(), "API_KEY".into())), Json(json!({ "value": value }))).await.unwrap().0;
        assert!(!put.to_string().contains(value));
        // Not in the settings, not in the list, not in the usage or deploy answers.
        let s = settings_get(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!(s["environment"]["secrets"], json!([{ "name": "API_KEY", "set": true, "scope": "both" }]));
        for answer in [s.to_string(), secrets_list(st(&w.app), user(), pid()).await.unwrap().0.to_string(), deploy_get(st(&w.app), user(), pid()).await.unwrap().0.to_string(), usage_get(st(&w.app), user(), pid(), Query(HashMap::new())).await.unwrap().0.to_string()] {
            assert!(!answer.contains(value), "the value leaked: {answer}");
        }
        // Not in the file, not in the activity log: sealed on disk.
        let raw = std::fs::read(w.dir.join("data").join(FILE)).unwrap();
        assert!(!raw.windows(value.len()).any(|x| x == value.as_bytes()), "the value is on disk in the clear");
        let logged: String = w.app.db.with(|c| c.query_row("SELECT COALESCE(group_concat(text, ' '), '') FROM activity", [], |r| r.get(0)).unwrap());
        assert!(logged.contains("API_KEY") && !logged.contains(value));
        // The server's own reader gets it back; another project or another name does not.
        assert_eq!(secret_for_run(&w.app, "p1", "API_KEY").as_deref(), Some(value));
        assert_eq!(secret_for_run(&w.app, "p2", "API_KEY"), None);
        assert_eq!(secret_for_run(&w.app, "p1", "OTHER"), None);
        // A sealed value moved to another project's row does not open (the context string binds it).
        let sealed: Vec<u8> = with_store(&w.app, |c| c.query_row("SELECT sealed FROM secrets WHERE name = 'API_KEY'", [], |r| r.get(0)).unwrap()).unwrap();
        let _ = with_store(&w.app, |c| c.execute("INSERT INTO secrets (project_id, name, sealed, updated) VALUES ('p2', 'API_KEY', ?, 1)", [sealed]));
        assert_eq!(secret_for_run(&w.app, "p2", "API_KEY"), None);
        // Removing it.
        let _ = secret_delete(st(&w.app), user(), UrlPath(("p1".into(), "API_KEY".into()))).await.unwrap();
        assert_eq!(secret_for_run(&w.app, "p1", "API_KEY"), None);
        assert_eq!(code(secret_delete(st(&w.app), user(), UrlPath(("p1".into(), "API_KEY".into()))).await), 404);
    }

    #[tokio::test]
    async fn a_bot_gets_403_on_every_secrets_route_and_input_is_checked() {
        let w = world("secret403");
        let n = || UrlPath(("p1".to_string(), "API_KEY".to_string()));
        assert_eq!(code(secret_put(st(&w.app), bot(), n(), Json(json!({ "value": "x" }))).await), 403);
        assert_eq!(code(secret_delete(st(&w.app), bot(), n()).await), 403);
        assert_eq!(code(secrets_list(st(&w.app), bot(), pid()).await), 403);
        assert_eq!(secret_for_run(&w.app, "p1", "API_KEY"), None);
        // Even the names are hidden from a Bot in the settings.
        let _ = secret_put(st(&w.app), user(), n(), Json(json!({ "value": "x" }))).await.unwrap();
        assert_eq!(settings_get(st(&w.app), bot(), pid()).await.unwrap().0["environment"]["secrets"], json!([]));
        // Bad names and values.
        for name in ["lower", "1A", "A-B", "A B"] {
            assert_eq!(code(secret_put(st(&w.app), user(), UrlPath(("p1".into(), name.into())), Json(json!({ "value": "x" }))).await), 400, "{name}");
        }
        for v in [json!({ "value": "" }), json!({ "value": 5 }), json!({ "value": "x".repeat(8193) })] {
            assert_eq!(code(secret_put(st(&w.app), user(), n(), Json(v)).await), 400);
        }
        // No value is a change of scope only: harmless for a key that exists, refused for one that does not.
        assert_eq!(code(secret_put(st(&w.app), user(), n(), Json(json!({}))).await), 200);
        assert_eq!(code(secret_put(st(&w.app), user(), UrlPath(("p1".into(), "NOT_THERE".into())), Json(json!({}))).await), 400);
        assert_eq!(code(secret_put(st(&w.app), user(), UrlPath(("nope".into(), "A".into())), Json(json!({ "value": "x" }))).await), 404);
    }

    #[tokio::test]
    async fn without_the_vault_key_a_secret_is_not_saved() {
        let w = world("nokey");
        NO_KEY.lock().unwrap().push(w.app.cfg.data_dir.clone());
        let r = secret_put(st(&w.app), user(), UrlPath(("p1".into(), "A".into())), Json(json!({ "value": "x" }))).await;
        assert_eq!(code(r), 409);
        assert!(secret_names(&w.app, "p1").is_empty());
    }

    // ---- deploy

    #[tokio::test]
    async fn a_bot_cannot_deploy_or_choose_a_target() {
        let w = world("deploy403");
        fake_github(&w, true, Ok(()));
        let r = deploy_post(st(&w.app), bot(), pid(), Json(json!({ "target": "github", "confirm": "github" }))).await;
        assert_eq!((code(&r), words(r)), (403, "Only you can deploy.".to_string()));
        assert_eq!(code(deploy_target(st(&w.app), bot(), pid(), Json(json!({ "target": "github" }))).await), 403);
        assert_eq!(code(deploy_get(st(&w.app), bot(), pid()).await), 403);
        assert!(history(&w.app, "p1").is_empty(), "nothing was written");
    }

    #[tokio::test]
    async fn deploy_is_refused_while_something_is_needed() {
        let w = world("deployneeds");
        fake_github(&w, true, Ok(()));
        let go = || deploy_post(st(&w.app), user(), pid(), Json(json!({ "target": "github", "confirm": "github" })));
        // Nothing needed: the team is confirmed, a change is approved.
        assert!(needs(&w.app, &read_project(&w.app, "p1").unwrap()).is_empty());
        // A pending decision stops it.
        core(&w, "INSERT INTO vc_decisions (id, project_id, status) VALUES ('d2', 'p1', 'pending');");
        let g = deploy_get(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!(g["needs"].as_array().unwrap().len(), 1);
        assert_eq!(code(go().await), 409);
        core(&w, "UPDATE vc_decisions SET status = 'rejected' WHERE id = 'd2';");
        // Roles not confirmed stops it.
        core(&w, "UPDATE vc_projects SET roles_confirmed = 0;");
        assert_eq!(code(go().await), 409);
        core(&w, "UPDATE vc_projects SET roles_confirmed = 1;");
        // Nothing approved stops it.
        core(&w, "UPDATE vc_decisions SET status = 'rejected';");
        let r = go().await;
        assert!(words(r).contains("Approve at least one change"));
        assert!(history(&w.app, "p1").is_empty(), "a refused deploy writes no history");
        // All three at once are all listed.
        core(&w, "UPDATE vc_projects SET roles_confirmed = 0; INSERT INTO vc_decisions (id, project_id, status) VALUES ('d3', 'p1', 'pending');");
        assert_eq!(needs(&w.app, &read_project(&w.app, "p1").unwrap()).len(), 2);
    }

    #[tokio::test]
    async fn a_run_card_neither_holds_back_nor_opens_a_deploy() {
        let w = world("runcards");
        let p = || read_project(&w.app, "p1").unwrap();
        // One approved change: nothing is in the way.
        assert!(needs(&w.app, &p()).is_empty());
        // A waiting "run a command" card waits for the owner but stops nothing.
        core(&w, "INSERT INTO vc_decisions (id, project_id, status, kind) VALUES ('r1', 'p1', 'pending', 'run');");
        assert!(needs(&w.app, &p()).is_empty(), "{:?}", needs(&w.app, &p()));
        // A waiting change still does.
        core(&w, "INSERT INTO vc_decisions (id, project_id, status) VALUES ('c1', 'p1', 'pending');");
        assert_eq!(needs(&w.app, &p()).len(), 1);
        // An approved run card is not an approved change: with no change approved, a deploy still says so.
        core(&w, "UPDATE vc_decisions SET status = 'rejected' WHERE id IN ('d1', 'c1'); UPDATE vc_decisions SET status = 'approved' WHERE id = 'r1';");
        assert_eq!(needs(&w.app, &p()), vec!["Approve at least one change first.".to_string()]);
    }

    #[tokio::test]
    async fn vercel_is_connected_only_when_its_plugin_is_and_needs_apps_are_honest() {
        let w = world("needsapps");
        fake_github(&w, true, Ok(()));
        let vercel = |w: &W| deploy_target_list(w);
        assert_eq!(vercel(&w), false);
        let cards = needs_apps_get(st(&w.app), user(), pid()).await.unwrap().0["apps"].clone();
        let ids: Vec<&str> = cards.as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["supabase", "posthog", "linear", "vercel"]);
        for c in cards.as_array().unwrap() {
            assert_eq!(c["connected"], false);
            assert_eq!(c["coming"], false, "{}: PostHog has a connector now, nothing is coming soon", c["id"]);
            assert!(c["title"].as_str().unwrap().len() > 3 && c["why"].as_str().unwrap().len() > 3);
        }
        // A plugin that is added but not signed in is still not connected.
        w.app.plugins.add(&json!({ "catalog": "vercel" })).unwrap();
        assert_eq!(vercel(&w), false);
        w.app.plugins.test_connect("vercel");
        assert_eq!(vercel(&w), true);
        let cards = needs_apps_get(st(&w.app), user(), pid()).await.unwrap().0["apps"].clone();
        assert_eq!(cards[3]["connected"], true);
        assert_eq!(cards[3]["coming"], false);
        assert_eq!(cards[0]["connected"], false);
        // Connected is not the same as "can send there": Vercel builds from GitHub, so with GitHub signed out nothing goes out and nothing is written.
        fake_github(&w, false, Ok(()));
        assert_eq!(code(deploy_post(st(&w.app), user(), pid(), Json(json!({ "target": "vercel", "confirm": "vercel" }))).await), 409);
        assert!(history(&w.app, "p1").is_empty());
        // Railway and Render stay not connected, and a Bot cannot read the cards.
        let g = deploy_get(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!((g["targets"][2]["connected"].clone(), g["targets"][3]["connected"].clone()), (json!(false), json!(false)));
        assert_eq!(code(needs_apps_get(st(&w.app), bot(), pid()).await), 403);
        assert_eq!(code(needs_apps_get(st(&w.app), user(), UrlPath("nope".into())).await), 404);
    }

    #[tokio::test]
    async fn a_second_vercel_account_counts_but_a_lookalike_does_not() {
        let w = world("needsapps2");
        w.app.plugins.add(&json!({ "name": "Vercelish", "url": "https://example.com/mcp", "id": "vercelish", "auth": "none" })).unwrap();
        assert!(!w.app.plugins.connected_like("vercel"), "vercelish is not vercel");
        w.app.plugins.add(&json!({ "catalog": "vercel", "label": "Work" })).unwrap();
        assert!(!w.app.plugins.connected_like("vercel"));
        w.app.plugins.test_connect("vercel-work");
        assert!(w.app.plugins.connected_like("vercel"));
    }

    fn deploy_target_list(w: &W) -> bool {
        let p = read_project(&w.app, "p1").unwrap();
        target_list(&w.app, &p).iter().find(|t| t["id"] == "vercel").unwrap()["connected"] == true
    }

    #[tokio::test]
    async fn only_the_connected_target_deploys_and_the_tap_must_be_confirmed() {
        let w = world("deploytargets");
        fake_github(&w, true, Ok(()));
        for t in ["vercel", "railway", "render"] {
            assert_eq!(code(deploy_post(st(&w.app), user(), pid(), Json(json!({ "target": t, "confirm": t }))).await), 409, "{t}");
        }
        let g = deploy_get(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!(g["targets"][0], json!({ "id": "github", "name": "GitHub", "connected": true, "can_connect": true, "note": "Sends your work to a new branch on GitHub. You merge it yourself." }));
        assert_eq!(g["targets"][1]["connected"], false);
        // Vercel is the real Deploy (not connected here). Railway and Render say plainly: not yet. Netlify is not offered.
        assert_eq!(g["targets"][1]["note"], "Not connected yet. Connect it first in Apps.");
        let ids: Vec<_> = g["targets"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap().to_string()).collect();
        assert_eq!(ids[..4], ["github", "vercel", "railway", "render"]);
        for i in 2..4 {
            assert_eq!((g["targets"][i]["can_deploy"].clone(), g["targets"][i]["not_yet"].clone(), g["targets"][i]["connected"].clone()), (json!(false), json!(true), json!(false)));
        }
        assert_eq!(g["chosen"], "github");
        // No confirm, or the wrong one, or an unknown target.
        for body in [json!({ "target": "github" }), json!({ "target": "github", "confirm": "vercel" }), json!({ "target": "github", "confirm": true }), json!({ "target": "ftp", "confirm": "ftp" }), json!({})] {
            assert_eq!(code(deploy_post(st(&w.app), user(), pid(), Json(body)).await), 400);
        }
        // GitHub not signed in.
        fake_github(&w, false, Ok(()));
        assert_eq!(code(deploy_post(st(&w.app), user(), pid(), Json(json!({ "target": "github", "confirm": "github" }))).await), 409);
        assert!(history(&w.app, "p1").is_empty());
        // Choosing a target.
        assert_eq!(code(deploy_target(st(&w.app), user(), pid(), Json(json!({ "target": "ftp" }))).await), 400);
        assert_eq!(code(deploy_target(st(&w.app), user(), pid(), Json(json!({ "target": "netlify" }))).await), 400);
        for t in ["railway", "render"] {
            assert_eq!(code(deploy_target(st(&w.app), user(), pid(), Json(json!({ "target": t }))).await), 409, "{t}");
        }
        assert_eq!(deploy_get(st(&w.app), user(), pid()).await.unwrap().0["chosen"], "github");
        // An old saved "netlify" does not crash and counts as not set.
        db(&w.app, |c| c.execute("INSERT OR REPLACE INTO deploy_choice (project_id, target) VALUES ('p1', 'netlify')", [])).unwrap();
        assert_eq!(deploy_get(st(&w.app), user(), pid()).await.unwrap().0["chosen"], "github");
        let _ = deploy_target(st(&w.app), user(), pid(), Json(json!({ "target": "vercel" }))).await.unwrap();
        assert_eq!(deploy_get(st(&w.app), user(), pid()).await.unwrap().0["chosen"], "vercel");
    }

    #[tokio::test]
    async fn the_practice_host_pretends_and_only_the_persons_tap_runs_it() {
        let w = world("practice");
        fake_github(&w, true, Ok(()));
        let go = |body: Value| deploy_post(st(&w.app), user(), pid(), Json(body));
        // Not before GitHub.
        assert_eq!(code(go(json!({ "target": "practice", "confirm": "practice" })).await), 409);
        assert_eq!(code(go(json!({ "target": "github", "confirm": "github" })).await), 200);
        // The tap must be confirmed; a Bot is refused; neither writes a row.
        assert_eq!(code(go(json!({ "target": "practice" })).await), 400);
        assert_eq!(code(deploy_post(st(&w.app), bot(), pid(), Json(json!({ "target": "practice", "confirm": "practice" }))).await), 403);
        assert_eq!(history(&w.app, "p1").len(), 1);
        let r = go(json!({ "target": "practice", "confirm": "practice" })).await.unwrap().0;
        assert_eq!((r["status"].clone(), r["practice"].clone(), r["live"].clone(), r["cost_cents"].clone(), r["audience"].clone()), (json!("done"), json!(true), json!(false), json!(0), json!("only_you")));
        assert!(r["url"].as_str().unwrap().ends_with(".practice.invalid"));
        assert_eq!(history(&w.app, "p1")[0]["target"], "practice");
        // Vercel is not connected here; Railway and Render are not built.
        assert_eq!(code(go(json!({ "target": "vercel", "confirm": "vercel" })).await), 409);
        // A practice run is not a real version.
        let h = history(&w.app, "p1");
        assert_eq!((h[0]["url"].clone(), h[0]["can_rollback"].clone()), (json!(""), json!(false)));
        assert!(h[0]["practice_url"].as_str().unwrap().ends_with(".practice.invalid"));
        // With the switch off the practice host is not listed, cannot be chosen and cannot run.
        PRACTICE_OFF.lock().unwrap().push(w.app.cfg.data_dir.clone());
        let g = deploy_get(st(&w.app), user(), pid()).await.unwrap().0;
        assert!(!g["targets"].as_array().unwrap().iter().any(|t| t["id"] == "practice"));
        assert_eq!(code(deploy_target(st(&w.app), user(), pid(), Json(json!({ "target": "practice" }))).await), 400);
        assert_eq!(code(go(json!({ "target": "practice", "confirm": "practice" })).await), 409);
    }

    #[tokio::test]
    async fn who_may_open_it_is_private_until_the_person_says_twice() {
        let w = world("audience");
        let put = |who: &str, confirm: bool| audience_put(st(&w.app), user(), pid(), Json(json!({ "who": who, "confirm_link": confirm })));
        assert_eq!(deploy_get(st(&w.app), user(), pid()).await.unwrap().0["audience"], "only_you");
        assert_eq!(code(put("link", false).await), 400);
        assert_eq!(code(put("everyone", true).await), 400);
        assert_eq!(code(audience_put(st(&w.app), bot(), pid(), Json(json!({ "who": "invited" }))).await), 403);
        assert_eq!(deploy_get(st(&w.app), user(), pid()).await.unwrap().0["audience"], "only_you");
        put("invited", false).await.unwrap();
        put("link", true).await.unwrap();
        assert_eq!(deploy_get(st(&w.app), user(), pid()).await.unwrap().0["audience"], "link");
    }

    #[tokio::test]
    async fn a_bot_off_the_team_reads_none_of_context_runs_or_max() {
        let w = world("botreads");
        for from in [None, Some("")] {
            assert_eq!(code(context_list(st(&w.app), brd(from), pid()).await), 403);
            assert_eq!(code(runs_on_get(st(&w.app), brd(from), pid()).await), 403);
            assert_eq!(code(max_get(st(&w.app), brd(from), pid()).await), 403);
            assert_eq!(code(max_estimate(st(&w.app), brd(from), pid(), Query(HashMap::new())).await), 403);
            assert_eq!(code(max_runs(st(&w.app), brd(from), pid()).await), 403);
        }
        assert!(context_list(st(&w.app), urd(), pid()).await.is_ok());
    }

    #[tokio::test]
    async fn a_settings_row_that_cannot_be_read_closes_the_network_wall() {
        let w = world("wallfail");
        assert_eq!(super::super::netwall::policy_of(&w.app, "p1"), super::super::netwall::Policy::Full);
        // A table without its `data` column: another test's reopen of this file cannot repair it (a plain DROP would come back through `CREATE TABLE IF NOT EXISTS`).
        let _ = with_store(&w.app, |c| c.execute_batch("DROP TABLE env_settings; CREATE TABLE env_settings (project_id TEXT PRIMARY KEY);"));
        assert_eq!(super::super::netwall::policy_of(&w.app, "p1"), super::super::netwall::Policy::None);
    }

    #[tokio::test]
    async fn the_person_deploys_to_github_and_it_is_written_to_the_history() {
        let w = world("deployok");
        fake_github(&w, true, Ok(()));
        let r = deploy_post(st(&w.app), user(), pid(), Json(json!({ "target": "github", "confirm": "github" }))).await.unwrap().0;
        assert_eq!(r["status"], "done");
        let branch = r["branch"].as_str().unwrap();
        assert!(branch.starts_with("vectocode/coaching-site-") && github::valid_branch(branch), "{branch}");
        assert_eq!(r["url"], format!("https://github.com/acme-test/coaching-site/tree/{branch}"));
        let h = history(&w.app, "p1");
        assert_eq!(h.len(), 1);
        assert_eq!(h[0]["status"], "done");
        // Sent is not live: the answer and the history both say so, and name the branch and where to open the proposal.
        assert_eq!(r["live"], false);
        assert_eq!(h[0]["branch"], branch);
        let proposal = format!("https://github.com/acme-test/coaching-site/compare/{branch}?expand=1");
        assert_eq!(r["proposal_url"], proposal);
        let g = deploy_get(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!((g["history"][0]["live"].clone(), g["history"][0]["proposal_url"].clone()), (json!(false), json!(proposal)));
        // A failed push is written as failed, with the sentence, and the next try may go.
        fake_github(&w, true, Err("GitHub said: no".into()));
        let r = deploy_post(st(&w.app), user(), pid(), Json(json!({ "target": "github", "confirm": "github" }))).await;
        assert_eq!(code(&r), 400);
        let h = history(&w.app, "p1");
        assert_eq!(h.len(), 2);
        assert!(h.iter().any(|x| x["status"] == "failed" && x["error"] == "GitHub said: no"));
        // One at a time.
        let _ = with_store(&w.app, |c| c.execute("INSERT INTO deploy_history (id, project_id, target, status, created) VALUES ('busy', 'p1', 'github', 'working', ?)", [crate::db::now()]));
        fake_github(&w, true, Ok(()));
        assert_eq!(code(deploy_post(st(&w.app), user(), pid(), Json(json!({ "target": "github", "confirm": "github" }))).await), 409);
    }

    // ---- where it runs

    #[tokio::test]
    async fn the_computer_is_not_yet_a_place_to_run() {
        let w = world("runson");
        fake_disk(&w, 5000);
        laptop::pretend_online(true, "A laptop");
        let g = runs_on_get(st(&w.app), urd(), pid()).await.unwrap().0;
        assert_eq!(g["where"], "server");
        assert_eq!(g["server"]["free_disk_mb"], 5000);
        assert_eq!(g["computer"]["supported"], false);
        // Even with the laptop helper connected, "On my computer" is refused with the plain words "Not yet".
        let r = runs_on_put(st(&w.app), user(), pid(), Json(json!({ "where": "computer" }))).await;
        assert_eq!((code(&r), words(r)), (409, "Not yet. Your Bots work on the server for now.".to_string()));
        assert_eq!(runs_on_get(st(&w.app), urd(), pid()).await.unwrap().0["where"], "server");
        assert_eq!(code(runs_on_put(st(&w.app), bot(), pid(), Json(json!({ "where": "server" }))).await), 403);
        assert_eq!(code(runs_on_put(st(&w.app), user(), pid(), Json(json!({ "where": "moon" }))).await), 400);
        assert!(runs_on_put(st(&w.app), user(), pid(), Json(json!({ "where": "server" }))).await.is_ok());
        laptop::pretend_online(false, "");
    }

    // ---- context

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];

    #[tokio::test]
    async fn context_items_are_checked_and_kept_inside_the_project_folder() {
        let w = world("context");
        let add = |v: Value| context_add(st(&w.app), user(), pid(), Json(v));
        // Drive.
        assert_eq!(code(add(json!({ "kind": "drive", "ref": "https://drive.google.com/drive/folders/1AbCdEfGhIjK" })).await), 200);
        assert_eq!(code(add(json!({ "kind": "drive", "ref": "https://evil.example/x" })).await), 400);
        assert_eq!(code(add(json!({ "kind": "drive", "ref": "a b" })).await), 400);
        // Notes: a hostile name never becomes a path; the size limit holds.
        let md = add(json!({ "kind": "md", "name": "../../etc/passwd", "text": "Use plain words." })).await.unwrap().0;
        let name = md["name"].as_str().unwrap();
        assert!(!name.contains('/') && !name.starts_with('.'), "{name}");
        assert_eq!(code(add(json!({ "kind": "md", "name": "big", "text": "x".repeat(MAX_MD + 1) })).await), 400);
        assert_eq!(code(add(json!({ "kind": "md", "name": "empty", "text": "  " })).await), 400);
        add(json!({ "kind": "md", "name": "ok", "text": "x".repeat(MAX_MD) })).await.unwrap();
        // Photos: by magic bytes, not by name; limit 5 MB.
        let png = STANDARD.encode(PNG);
        let ph = add(json!({ "kind": "photo", "name": "logo.exe", "data_base64": png })).await.unwrap().0;
        assert_eq!(ph["size"], PNG.len());
        assert_eq!(code(add(json!({ "kind": "photo", "name": "x.png", "data_base64": STANDARD.encode(b"<script>alert(1)</script>") })).await), 400);
        assert_eq!(code(add(json!({ "kind": "photo", "name": "x.png", "data_base64": "!!!" })).await), 400);
        let mut big = PNG.to_vec();
        big.resize(MAX_PHOTO + 1, 0);
        assert_eq!(code(add(json!({ "kind": "photo", "name": "big", "data_base64": STANDARD.encode(&big) })).await), 400);
        big.truncate(MAX_PHOTO);
        assert_eq!(code(add(json!({ "kind": "photo", "name": "just", "data_base64": STANDARD.encode(&big) })).await), 200);
        let jpeg = STANDARD.encode([0xFF, 0xD8, 0xFF, 0xE0, 0, 0]);
        assert_eq!(code(add(json!({ "kind": "photo", "name": "j", "data_base64": jpeg })).await), 200);
        let webp = STANDARD.encode(b"RIFF\x00\x00\x00\x00WEBPVP8 ");
        assert_eq!(code(add(json!({ "kind": "photo", "name": "w", "data_base64": webp })).await), 200);
        assert_eq!(code(add(json!({ "kind": "video" })).await), 400);
        assert_eq!(code(context_add(st(&w.app), bot(), pid(), Json(json!({ "kind": "md", "text": "x" }))).await), 403);
        // Every file sits under data/vectocode/p1/context and nowhere else.
        let dir = context_dir(&w.app, "p1");
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            assert!(n.ends_with(".md") || n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".webp"), "{n}");
        }
        // Reading a file back: the person only.
        let id = ph["id"].as_str().unwrap().to_string();
        let ok = context_file(st(&w.app), user(), UrlPath(("p1".into(), id.clone()))).await.unwrap();
        assert_eq!(ok.headers()[header::CONTENT_TYPE], "image/png");
        assert_eq!(code(context_file(st(&w.app), bot(), UrlPath(("p1".into(), id.clone()))).await), 403);
        assert_eq!(code(context_file(st(&w.app), user(), UrlPath(("p1".into(), "nope".into()))).await), 404);
        // Remove: the file goes with it. Not twice.
        let _ = context_delete(st(&w.app), user(), UrlPath(("p1".into(), id.clone()))).await.unwrap();
        assert_eq!(code(context_delete(st(&w.app), user(), UrlPath(("p1".into(), id))).await), 404);
        assert_eq!(code(context_delete(st(&w.app), bot(), UrlPath(("p1".into(), "x".into()))).await), 403);
    }

    #[tokio::test]
    async fn the_prompt_text_is_short_and_lists_what_the_team_knows() {
        let w = world("prompt");
        assert_eq!(context_prompt(&w.app, "p1"), "");
        context_add(st(&w.app), user(), pid(), Json(json!({ "kind": "drive", "ref": "https://drive.google.com/drive/folders/1AbCdEfGhIjK" }))).await.unwrap();
        context_add(st(&w.app), user(), pid(), Json(json!({ "kind": "md", "name": "Tone", "text": "Warm and plain." }))).await.unwrap();
        let t = context_prompt(&w.app, "p1");
        assert!(t.contains("Drive folder: https://drive.google.com/drive/folders/1AbCdEfGhIjK") && t.contains("Warm and plain."), "{t}");
        for i in 0..5 {
            context_add(st(&w.app), user(), pid(), Json(json!({ "kind": "md", "name": format!("n{i}"), "text": "é".repeat(60_000) }))).await.unwrap();
        }
        let t = context_prompt(&w.app, "p1");
        assert!(t.len() <= PROMPT_MAX, "{}", t.len());
        assert_eq!(context_prompt(&w.app, "other"), "");
    }

    #[tokio::test]
    async fn memory_notes_and_the_memory_choice_reach_the_bots_instructions_under_the_size_cap() {
        let w = world("memprompt");
        let one = vec![("p1".to_string(), "Coaching site".to_string(), vec!["builder".to_string()])];
        // Nothing set (use my memory is on by default): the Bot's instructions do not grow.
        assert_eq!(context_prompt(&w.app, "p1"), "");
        assert_eq!(knows_prompt(&w.app, &one), "");
        // A note, with the memory choice on.
        let _ = settings_patch(st(&w.app), user(), pid(), Json(json!({ "memory": { "notes": "Always write in Spanish.", "use_my_memory": true } }))).await.unwrap();
        let t = knows_prompt(&w.app, &one);
        assert!(t.contains("## What your project team knows") && t.contains("Coaching site") && t.contains("Always write in Spanish.") && t.contains("use what you already remember"), "{t}");
        // The choice off: the Bot is told to stay with what is written for the project.
        let _ = settings_patch(st(&w.app), user(), pid(), Json(json!({ "memory": { "use_my_memory": false } }))).await.unwrap();
        let t = knows_prompt(&w.app, &one);
        assert!(t.contains("do not bring in what you remember") && !t.contains("use what you already remember"), "{t}");
        // Big notes plus big files: the whole block stays under 8 KB, on a character edge.
        let _ = settings_patch(st(&w.app), user(), pid(), Json(json!({ "memory": { "notes": "é".repeat(4000) } }))).await.unwrap();
        for i in 0..3 {
            context_add(st(&w.app), user(), pid(), Json(json!({ "kind": "md", "name": format!("n{i}"), "text": "ñ".repeat(60_000) }))).await.unwrap();
        }
        assert!(knows_prompt(&w.app, &one).len() <= PROMPT_MAX);
        // A Bot on no project asks for nothing.
        assert_eq!(knows_prompt(&w.app, &[]), "");
    }

    #[test]
    fn a_request_from_another_site_is_told_apart_from_the_apps_own() {
        use axum::http::{HeaderMap, HeaderValue};
        let h = |pairs: &[(&str, &str)]| {
            let mut m = HeaderMap::new();
            for (k, v) in pairs {
                m.insert(axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(), HeaderValue::from_str(v).unwrap());
            }
            m
        };
        // The app's own page: same Origin as Host (a default port may be left out), or Sec-Fetch-Site says so.
        assert!(!cross_site(&h(&[("host", "app.example.net"), ("origin", "https://app.example.net")])));
        assert!(!cross_site(&h(&[("host", "app.example.net:443"), ("origin", "https://app.example.net")])));
        assert!(!cross_site(&h(&[("host", "127.0.0.1:3112"), ("origin", "http://127.0.0.1:3112"), ("sec-fetch-site", "same-origin")])));
        assert!(!cross_site(&h(&[("host", "x"), ("sec-fetch-site", "same-origin")])));
        // Behind a proxy that rewrote Host (the live case: https address in Origin, the machine's own address in Host).
        assert!(!cross_site(&h(&[("host", "100.64.0.5:8080"), ("origin", "https://megabots.example.ts.net"), ("sec-fetch-site", "same-origin")])));
        assert!(cross_site(&h(&[("host", "100.64.0.5:8080"), ("origin", "https://megabots.example.ts.net"), ("sec-fetch-site", "cross-site")])), "a real other site is still refused");
        assert!(cross_site(&h(&[("host", "100.64.0.5:8080"), ("origin", "https://megabots.example.ts.net")])), "no browser word and a mismatch: still refused");
        assert!(cross_site(&h(&[("host", "x"), ("origin", "null"), ("sec-fetch-site", "same-origin")])));
        assert!(!cross_site(&h(&[("host", "x"), ("sec-fetch-site", "none")])));
        // A proxy that rewrote Host still names the real one.
        let behind_proxy = Own { app_url: "https://app.example.net".into(), public_url: String::new(), no_password: false };
        assert!(!cross_site_with(&h(&[("host", "127.0.0.1:3000"), ("x-forwarded-host", "app.example.net"), ("origin", "https://app.example.net")]), &behind_proxy));
        // Another site, a sibling address, another port, a null Origin: refused.
        assert!(cross_site(&h(&[("host", "app.example.net"), ("origin", "https://evil.example")])));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("origin", "https://app.example.net.evil.example")])));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("origin", "https://other.example.net")])));
        assert!(cross_site(&h(&[("host", "127.0.0.1:3112"), ("origin", "http://127.0.0.1:9999")])));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("origin", "null")])));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("sec-fetch-site", "cross-site")])));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("origin", "https://app.example.net"), ("sec-fetch-site", "cross-site")])), "the browser's own word wins");
        assert!(cross_site(&h(&[("host", "app.example.net"), ("sec-fetch-site", "same-site")])));
        // Neither header: a program (botctl, curl, the tests), never a page in the person's browser. Allowed.
        assert!(!cross_site(&h(&[("host", "app.example.net")])));
        assert!(!cross_site(&HeaderMap::new()));
    }

    #[test]
    fn the_apps_own_page_may_open_the_socket_behind_an_http_relay() {
        use axum::http::{HeaderMap, HeaderValue};
        let h = |pairs: &[(&str, &str)]| {
            let mut m = HeaderMap::new();
            for (k, v) in pairs {
                m.insert(axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(), HeaderValue::from_str(v).unwrap());
            }
            m
        };
        // The live setup: APP_URL = PUBLIC_URL (https), a relay that talks plain http to the app, and a browser's
        // WebSocket opening (an https Origin, no Sec-Fetch-Site).
        let own = Own { app_url: "https://megabots.example.ts.net".into(), public_url: "https://megabots.example.ts.net".into(), no_password: false };
        let socket = |origin: &str, extra: &[(&str, &str)]| {
            let mut p = vec![("host", "megabots.example.ts.net"), ("x-forwarded-proto", "http"), ("origin", origin)];
            p.extend_from_slice(extra);
            h(&p)
        };
        // (a) The app's own page: accepted, whatever X-Forwarded-Proto says.
        assert!(!cross_site_with(&socket("https://megabots.example.ts.net", &[]), &own));
        assert!(!cross_site_with(&socket("https://megabots.example.ts.net:443", &[]), &own), "a default port may be written");
        // (b) Another site: refused.
        assert!(cross_site_with(&socket("https://evil.example", &[]), &own));
        assert!(cross_site_with(&socket("https://megabots.example.ts.net.evil.example", &[]), &own));
        // (c) The http address of an app configured as https is NOT the app: the scheme of the configured address decides,
        // whatever X-Forwarded-Proto says (a relay's word must not turn an http page into the app).
        assert!(cross_site_with(&socket("http://megabots.example.ts.net", &[]), &own), "refused although the relay said http");
        assert!(cross_site_with(&h(&[("host", "megabots.example.ts.net"), ("origin", "http://megabots.example.ts.net")]), &own), "refused when the relay says nothing");
        // (d) Origin null (or empty): refused.
        assert!(cross_site_with(&socket("null", &[]), &own));
        assert!(cross_site_with(&socket("", &[]), &own));
        // (e) The browser's own word still wins over a matching Origin.
        assert!(cross_site_with(&socket("https://megabots.example.ts.net", &[("sec-fetch-site", "cross-site")]), &own));
        // No configured address: today's logic, untouched (Origin is compared with Host; X-Forwarded-Proto is not believed).
        let none = Own { app_url: String::new(), public_url: String::new(), no_password: false };
        assert!(!cross_site_with(&socket("https://megabots.example.ts.net", &[]), &none));
        assert!(cross_site_with(&socket("https://evil.example", &[]), &none));
    }

    #[test]
    fn the_pick_a_place_sentence_has_spanish() {
        // A person can see this sentence (a toast on the Deploy tab), so the Spanish file must hold it, and the i18n ignore list must not hide it.
        let es = include_str!("../../../web/i18n/es.js");
        assert!(es.contains(&format!("\"{PICK_PLACE}\": \"")), "no Spanish for: {PICK_PLACE}");
        let ignore = include_str!("../../../scripts/i18n-ignore.json");
        assert!(!ignore.contains(PICK_PLACE), "the sentence is hidden from the Spanish check");
    }

    #[test]
    fn the_18_origin_cases_behind_an_https_app_with_an_http_relay() {
        use axum::http::{HeaderMap, HeaderValue};
        let h = |pairs: &[(&str, &str)]| {
            let mut m = HeaderMap::new();
            for (k, v) in pairs {
                m.insert(axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(), HeaderValue::from_str(v).unwrap());
            }
            m
        };
        let own = Own { app_url: "https://app.example.ts.net".into(), public_url: "https://app.example.ts.net".into(), no_password: false };
        let base = |o: Option<&str>, extra: &[(&str, &str)]| {
            let mut p = vec![("host", "app.example.ts.net"), ("x-forwarded-proto", "http")];
            if let Some(o) = o {
                p.push(("origin", o));
            }
            p.extend_from_slice(extra);
            h(&p)
        };
        // (case, request, refused)
        let cases: Vec<(&str, HeaderMap, bool)> = vec![
            ("own https", base(Some("https://app.example.ts.net"), &[]), false),
            ("own https :443", base(Some("https://app.example.ts.net:443"), &[]), false),
            ("own https :80 (80 and 443 are both default ports)", base(Some("https://app.example.ts.net:80"), &[]), false),
            ("http downgrade, relay says http", base(Some("http://app.example.ts.net"), &[]), true),
            ("http :8080 same host", base(Some("http://app.example.ts.net:8080"), &[]), true),
            ("upper case", base(Some("HTTPS://APP.EXAMPLE.TS.NET"), &[]), false),
            ("trailing dot", base(Some("https://app.example.ts.net."), &[]), true),
            ("userinfo", base(Some("https://x@app.example.ts.net"), &[]), true),
            ("lookalike suffix", base(Some("https://app.example.ts.net.evil.com"), &[]), true),
            ("lookalike prefix", base(Some("https://evilapp.example.ts.net"), &[]), true),
            ("sibling", base(Some("https://other.example.ts.net"), &[("sec-fetch-site", "same-site")]), true),
            ("null", base(Some("null"), &[]), true),
            ("empty", base(Some(""), &[]), true),
            ("own + Sec-Fetch-Site cross-site", base(Some("https://app.example.ts.net"), &[("sec-fetch-site", "cross-site")]), true),
            ("no origin, no Sec-Fetch-Site, no login (a program)", base(None, &[]), false),
            ("no origin, Sec-Fetch-Site same-site", base(None, &[("sec-fetch-site", "same-site")]), true),
            // The probe saw "refused" here only because the relay's http word was believed; the app's own https page is now judged by its own address.
            ("no origin, browser with cookie, own https referer", base(None, &[("user-agent", "Mozilla/5.0"), ("authorization", "Basic eDp5"), ("referer", "https://app.example.ts.net/x")]), false),
            ("ipv6 origin", base(Some("https://[::1]"), &[]), true),
        ];
        assert_eq!(cases.len(), 18);
        // A browser with the login and an http referer of the app's place is refused (the app is https).
        assert!(cross_site_with(&base(None, &[("user-agent", "Mozilla/5.0"), ("authorization", "Basic eDp5"), ("referer", "http://app.example.ts.net/x")]), &own));
        for (label, hm, refused) in &cases {
            assert_eq!(cross_site_with(hm, &own), *refused, "{label}");
        }
        // Plain-http setups that are configured as http keep working, with or without a relay's word.
        let dev = Own { app_url: "http://127.0.0.1:3177".into(), public_url: String::new(), no_password: false };
        for xfp in [None, Some("http")] {
            let mut p = vec![("host", "127.0.0.1:3177"), ("origin", "http://127.0.0.1:3177")];
            if let Some(x) = xfp {
                p.push(("x-forwarded-proto", x));
            }
            assert!(!cross_site_with(&h(&p), &dev), "{xfp:?}");
        }
        assert!(cross_site_with(&h(&[("host", "127.0.0.1:3177"), ("origin", "https://127.0.0.1:3177")]), &dev), "an https page is not the http app");
    }

    #[tokio::test]
    async fn every_vectocode_router_carries_the_lock() {
        // Each router answers a write from another site with 403 before any handler (or login check) runs.
        let w = world("lockall");
        let routers: Vec<(&str, Router)> = vec![
            ("/vc/decisions/x/approve", super::super::code::F.routes().with_state(w.app.clone())),
            ("/vc/projects/p1/secrets/KEY", F.routes().with_state(w.app.clone())),
            ("/vc/projects/p1/keys/detect", super::super::code_keys::F.routes().with_state(w.app.clone())),
            ("/vc/projects/p1/team/run", super::super::code_run::F.routes().with_state(w.app.clone())),
            ("/vc/projects/p1/prs/7/merge", super::super::code_hood::F.routes().with_state(w.app.clone())),
            ("/vc/projects/p1/git/latest", super::super::code_hood::F.routes().with_state(w.app.clone())),
            ("/vc/projects/p1/terminal/stop", super::super::code_pty::F.routes().with_state(w.app.clone())),
        ];
        for (path, router) in routers {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
            let r = reqwest::Client::new().post(format!("http://{addr}/{}", path.trim_start_matches('/'))).header("origin", "https://evil.example").header("sec-fetch-site", "cross-site").send().await.unwrap();
            assert_eq!(r.status(), 403, "{path}");
            assert!(r.text().await.unwrap().contains("another site"), "{path}");
        }
        let sock = super::super::code_pty::F.routes().with_state(w.app.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, sock).await.unwrap() });
        let r = reqwest::Client::new().get(format!("http://{addr}/vc/projects/p1/terminal/ws")).header("upgrade", "websocket").header("connection", "upgrade").header("origin", "https://evil.example").send().await.unwrap();
        assert_eq!(r.status(), 403, "the terminal socket");
    }

    #[tokio::test]
    async fn the_layer_refuses_writes_and_sockets_from_another_site_but_not_reads_or_the_apps_own() {
        use axum::routing::{get, post};
        let app = Router::new().route("/w", post(|| async { "done" }).get(|| async { "read" })).route("/ws", get(|| async { "socket" })).layer(axum::middleware::from_fn(same_site_only));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let c = reqwest::Client::new();
        let own = format!("http://{addr}");
        let url = |p: &str| format!("http://{addr}{p}");
        // The app's own page: allowed.
        assert_eq!(c.post(url("/w")).header("origin", &own).header("sec-fetch-site", "same-origin").send().await.unwrap().status(), 200);
        // No browser headers at all (a program): allowed.
        assert_eq!(c.post(url("/w")).send().await.unwrap().status(), 200);
        // Another site: a write and a socket are refused with 403, and say why.
        let r = c.post(url("/w")).header("origin", "https://evil.example").send().await.unwrap();
        assert_eq!(r.status(), 403);
        assert!(r.text().await.unwrap().contains("another site"));
        assert_eq!(c.post(url("/w")).header("sec-fetch-site", "cross-site").send().await.unwrap().status(), 403);
        assert_eq!(c.get(url("/ws")).header("upgrade", "websocket").header("origin", "https://evil.example").send().await.unwrap().status(), 403);
        // A plain read is left alone (the other site cannot read the answer anyway).
        assert_eq!(c.get(url("/w")).header("origin", "https://evil.example").send().await.unwrap().status(), 200);
    }

    // ---- Max mode

    #[test]
    fn helpers_clamp_to_four_and_the_estimate_follows_the_rule() {
        assert_eq!((clamp_helpers(9), clamp_helpers(4), clamp_helpers(0), clamp_helpers(-3), clamp_helpers(2)), (4, 4, 1, 1, 2));
        assert_eq!(estimate(2, None), (3.0, 8.0));
        assert_eq!(estimate(1, Some(0.0)), (1.5, 4.0));
        assert_eq!(estimate(4, Some(2.0)), (6.0, 12.0));
        assert!(disk_ok(10_240) && !disk_ok(10_239) && !disk_ok(0));
    }

    #[tokio::test]
    async fn max_settings_clamp_helpers_and_check_the_cap() {
        let w = world("maxcfg");
        let put = |v: Value| max_put(st(&w.app), user(), pid(), Json(v));
        assert_eq!(max_get(st(&w.app), urd(), pid()).await.unwrap().0, json!({ "on": false, "helpers": 2, "cap_usd": 20.0 }));
        assert_eq!(put(json!({ "on": true, "helpers": 9, "cap_usd": 50 })).await.unwrap().0, json!({ "on": true, "helpers": 4, "cap_usd": 50.0 }));
        assert_eq!(put(json!({ "helpers": 0 })).await.unwrap().0["helpers"], 1);
        assert_eq!(put(json!({ "helpers": 2.6 })).await.unwrap().0["helpers"], 3);
        assert_eq!(put(json!({ "cap_usd": 1 })).await.unwrap().0["cap_usd"], 1.0);
        assert_eq!(put(json!({ "cap_usd": 500 })).await.unwrap().0["cap_usd"], 500.0);
        for v in [json!({ "cap_usd": 0 }), json!({ "cap_usd": 100001 }), json!({ "cap_usd": "ten" }), json!({ "helpers": "many" }), json!({ "on": "yes" })] {
            assert_eq!(code(put(v).await), 400);
        }
        assert_eq!(max_get(st(&w.app), urd(), pid()).await.unwrap().0["cap_usd"], 500.0, "a refused change changed nothing");
        assert_eq!(code(max_put(st(&w.app), bot(), pid(), Json(json!({ "on": true }))).await), 403);
        // The estimate clamps helpers too and reports the disk.
        fake_disk(&w, 100);
        let e = max_estimate(st(&w.app), urd(), pid(), Query([("helpers".to_string(), "99".to_string())].into())).await.unwrap().0;
        assert_eq!((e["helpers"].clone(), e["estimate_usd_low"].clone(), e["estimate_usd_high"].clone(), e["disk_ok"].clone(), e["free_disk_mb"].clone()), (json!(4), json!(6.0), json!(16.0), json!(false), json!(100)));
    }

    #[tokio::test]
    async fn the_estimate_uses_the_projects_own_past_spend() {
        let w = world("maxest");
        spend(&w, &w.a, 2.0, 2000);
        spend(&w, &w.b, 4.0, 3000);
        spend(&w, &w.a, 5.0, 500); // before the project began: not counted
        let e = max_estimate(st(&w.app), urd(), pid(), Query([("helpers".to_string(), "2".to_string())].into())).await.unwrap().0;
        // Average paid run is 3.00: 2 helpers = 4.50 to 9.00.
        assert_eq!((e["estimate_usd_low"].clone(), e["estimate_usd_high"].clone()), (json!(4.5), json!(9.0)));
    }

    async fn ready_to_start(w: &W) {
        fake_disk(w, 20_000);
        max_put(st(&w.app), user(), pid(), Json(json!({ "on": true, "helpers": 2, "cap_usd": 20 }))).await.unwrap();
    }

    #[tokio::test]
    async fn max_start_checks_disk_cap_and_the_switch() {
        let w = world("maxstart");
        // Off.
        fake_disk(&w, 20_000);
        assert!(words(max_start(st(&w.app), user(), pid()).await).contains("Turn it on"));
        // Bot.
        assert_eq!(code(max_start(st(&w.app), bot(), pid()).await), 403);
        // Disk.
        ready_to_start(&w).await;
        fake_disk(&w, 10_239);
        let r = max_start(st(&w.app), user(), pid()).await;
        assert_eq!(code(&r), 409);
        assert!(words(r).contains("not enough free space"));
        fake_disk(&w, 10_240);
        // Cap: 4 helpers can cost up to 16.00; a cap of 10 refuses it.
        max_put(st(&w.app), user(), pid(), Json(json!({ "helpers": 4, "cap_usd": 10 }))).await.unwrap();
        let r = max_start(st(&w.app), user(), pid()).await;
        assert_eq!(code(&r), 409);
        assert!(words(r).contains("above your cap"));
        assert!(max_runs(st(&w.app), urd(), pid()).await.unwrap().0["runs"].as_array().unwrap().is_empty(), "a refused start records nothing");
        assert!(SAID.lock().unwrap().iter().all(|(d, _)| d != &w.app.cfg.data_dir), "and says nothing to the team");
        // No team chat.
        core(&w, "UPDATE vc_projects SET group_id = ''");
        max_put(st(&w.app), user(), pid(), Json(json!({ "helpers": 1, "cap_usd": 10 }))).await.unwrap();
        assert!(words(max_start(st(&w.app), user(), pid()).await).contains("team chat"));
    }

    #[tokio::test]
    async fn max_start_tells_the_lead_and_stop_all_stops_everything() {
        let w = world("maxrun");
        ready_to_start(&w).await;
        let run = max_start(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!((run["status"].clone(), run["helpers"].clone(), run["cap_usd"].clone()), (json!("running"), json!(2), json!(20.0)));
        let said: Vec<String> = SAID.lock().unwrap().iter().filter(|(d, _)| d == &w.app.cfg.data_dir).map(|(_, t)| t.clone()).collect();
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("at most 2 helpers") && said[0].contains("$20.00"), "{}", said[0]);
        // Not twice.
        assert_eq!(code(max_start(st(&w.app), user(), pid()).await), 409);
        // Stop all: the chat is paused and the run is marked stopped. A Bot cannot.
        assert_eq!(code(max_stop_all(st(&w.app), bot(), pid()).await), 403);
        let r = max_stop_all(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!(r["stopped_runs"], 1);
        let status: String = w.app.db.with(|c| c.query_row("SELECT status FROM group_chats WHERE id = 'g1'", [], |r| r.get(0)).unwrap());
        assert_eq!(status, "paused");
        let runs = max_runs(st(&w.app), urd(), pid()).await.unwrap().0;
        assert_eq!((runs["runs"][0]["status"].clone(), runs["runs"][0]["reason"].clone()), (json!("stopped"), json!("you")));
    }

    #[tokio::test]
    async fn spending_over_the_cap_stops_the_run() {
        let w = world("maxcap");
        ready_to_start(&w).await;
        crate::features::all_limits::set_for_test(&w.app, "max", &pid(), "total", 20.0); // Max mode has No limit until the Limits page sets one
        let run = max_start(st(&w.app), user(), pid()).await.unwrap().0;
        let started = run["started"].as_i64().unwrap();
        // Under the cap: still running. A Bot outside the team does not matter.
        spend(&w, &w.a, 8.0, started + 1);
        max_check(&w.app, &w.a);
        assert_eq!(max_runs(st(&w.app), urd(), pid()).await.unwrap().0["runs"][0]["status"], "running");
        let outsider = w.app.db.create_bot("Zed", "#fff", "bean", "none", None, false).id;
        spend(&w, &outsider, 100.0, started + 2);
        max_check(&w.app, &outsider);
        assert_eq!(max_runs(st(&w.app), urd(), pid()).await.unwrap().0["runs"][0]["status"], "running");
        // At the cap: stopped, with the reason, and the chat is paused.
        spend(&w, &w.b, 12.0, started + 3);
        max_check(&w.app, &w.b);
        let runs = max_runs(st(&w.app), urd(), pid()).await.unwrap().0;
        assert_eq!((runs["runs"][0]["status"].clone(), runs["runs"][0]["reason"].clone()), (json!("stopped"), json!("cap")));
        let status: String = w.app.db.with(|c| c.query_row("SELECT status FROM group_chats WHERE id = 'g1'", [], |r| r.get(0)).unwrap());
        assert_eq!(status, "paused");
    }

    // ---- usage

    #[tokio::test]
    async fn usage_lists_the_teams_spend_in_dollars_with_two_decimals() {
        let w = world("usage");
        let now = crate::db::now();
        spend(&w, &w.a, 1.234, now);
        spend(&w, &w.b, 0.5, now - 3 * 86_400_000 + 5000);
        spend(&w, &w.a, 9.0, 10); // before the project began
        let u = usage_get(st(&w.app), user(), pid(), Query(HashMap::new())).await.unwrap().0;
        assert_eq!((u["total"].clone(), u["today"].clone()), (json!(1.73), json!(1.23)));
        assert_eq!(u["by_bot"][0], json!({ "botId": w.a, "name": "Anchor", "spent": 1.23 }));
        assert_eq!(u["by_bot"].as_array().unwrap().len(), 2);
        assert_eq!(code(usage_get(st(&w.app), bot(), pid(), Query(HashMap::new())).await), 403);
        assert_eq!(code(usage_get(st(&w.app), user(), UrlPath("nope".into()), Query(HashMap::new())).await), 404);
    }

    // ---- the project must exist

    #[tokio::test]
    async fn every_route_answers_404_for_a_project_that_does_not_exist() {
        let w = world("nope");
        let n = || UrlPath("zzz".to_string());
        assert_eq!(code(deploy_get(st(&w.app), user(), n()).await), 404);
        assert_eq!(code(deploy_post(st(&w.app), user(), n(), Json(json!({}))).await), 404);
        assert_eq!(code(runs_on_get(st(&w.app), urd(), n()).await), 404);
        assert_eq!(code(context_list(st(&w.app), urd(), n()).await), 404);
        assert_eq!(code(max_get(st(&w.app), urd(), n()).await), 404);
        assert_eq!(code(max_runs(st(&w.app), urd(), n()).await), 404);
        assert_eq!(code(max_start(st(&w.app), user(), n()).await), 404);
        assert!(project_exists(&w.app, "p1") && !project_exists(&w.app, "zzz") && !project_exists(&w.app, "p1 OR 1=1"));
    }

    // ---- scope: preview, live or both

    #[test]
    fn a_variable_has_a_scope_and_it_defaults_to_both() {
        let mut s = default_settings();
        apply_patch(&mut s, &json!({ "environment": { "vars": [{ "name": "A", "value": "1" }, { "name": "B", "value": "2", "scope": "live" }, { "name": "C", "value": "3", "scope": "preview" }] } })).unwrap();
        let scopes: Vec<&str> = s["environment"]["vars"].as_array().unwrap().iter().map(|v| v["scope"].as_str().unwrap()).collect();
        assert_eq!(scopes, ["both", "live", "preview"]);
        for bad_scope in [json!("prod"), json!(""), json!(3), json!("BOTH")] {
            let mut t = default_settings();
            let r = apply_patch(&mut t, &json!({ "environment": { "vars": [{ "name": "A", "value": "1", "scope": bad_scope }] } }));
            assert!(r.is_err(), "{bad_scope}");
            assert_eq!(t, default_settings(), "nothing changes when the scope is wrong");
        }
        assert!(scope_wants("both", "preview") && scope_wants("both", "live") && scope_wants("live", "live") && !scope_wants("live", "preview") && !scope_wants("preview", "live"));
    }

    #[tokio::test]
    async fn settings_and_the_secret_list_store_and_return_the_scope() {
        let w = world("scope");
        // Stored and returned by the settings routes.
        let r = settings_patch(st(&w.app), user(), pid(), Json(json!({ "environment": { "vars": [{ "name": "MODE", "value": "x", "scope": "live" }] } }))).await.unwrap().0;
        assert_eq!(r["environment"]["vars"][0]["scope"], "live");
        let again = settings_get(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!(again["environment"]["vars"][0]["scope"], "live");
        // A secret: default both, kept when the value is changed without a scope, changed when one is sent.
        let put = |body: Value| secret_put(st(&w.app), user(), UrlPath(("p1".into(), "TOKEN_A".into())), Json(body));
        assert_eq!(put(json!({ "value": "one-1111" })).await.unwrap().0["scope"], "both");
        assert_eq!(put(json!({ "value": "one-2222", "scope": "preview" })).await.unwrap().0["scope"], "preview");
        assert_eq!(put(json!({ "value": "one-3333" })).await.unwrap().0["scope"], "preview");
        assert_eq!(code(put(json!({ "value": "one-4444", "scope": "elsewhere" })).await), 400);
        let list = secrets_list(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!(list["secrets"], json!([{ "name": "TOKEN_A", "set": true, "scope": "preview" }]));
        assert_eq!(secret_scopes(&w.app, "p1"), vec![("TOKEN_A".to_string(), "preview".to_string())]);
        let s = settings_get(st(&w.app), user(), pid()).await.unwrap().0;
        assert_eq!(s["environment"]["secrets"][0]["scope"], "preview");
        assert!(!s.to_string().contains("one-3333"));
        // A Bot reads no secret names at all.
        let b = settings_get(st(&w.app), Extension(Caller::Bot), pid()).await.unwrap().0;
        assert_eq!(b["environment"]["secrets"], json!([]));
    }
    // ---- keys (docs/vectocode-env.md, "Keys")

    /// A pretend service: answers as told and remembers which addresses it was asked about (never a key).
    struct Fake {
        answer: std::sync::Mutex<code_keys::Outcome>,
        asked: std::sync::Mutex<Vec<String>>,
    }
    impl Fake {
        fn new(o: code_keys::Outcome) -> Self {
            Fake { answer: std::sync::Mutex::new(o), asked: std::sync::Mutex::new(vec![]) }
        }
        fn say(&self, o: code_keys::Outcome) {
            *self.answer.lock().unwrap() = o;
        }
        fn asked(&self) -> Vec<String> {
            self.asked.lock().unwrap().clone()
        }
    }
    impl code_keys::Tester for Fake {
        fn check<'a>(&'a self, t: &'a code_keys::Test, _key: &'a str) -> std::pin::Pin<Box<dyn std::future::Future<Output = code_keys::Outcome> + Send + 'a>> {
            self.asked.lock().unwrap().push(t.url.to_string());
            let o = *self.answer.lock().unwrap();
            Box::pin(async move { o })
        }
    }
    use code_keys::Outcome::{Pass, Refused, Unknown};

    async fn put_key(w: &W, f: &Fake, name: &str, body: Value) -> Res {
        secret_put_with(&w.app, Caller::User, "p1", name, &body, f).await
    }

    #[tokio::test]
    async fn detect_names_the_service_from_the_key_alone_and_never_echoes_it() {
        let w = world("kdetect");
        let key = "sk-proj-VERY-SECRET-abcdef123456";
        // The real tester panics in a unit test, so this also proves detect never calls the network.
        let d = code_keys::keys_detect(st(&w.app), user(), pid(), Json(json!({ "key": key }))).await.unwrap().0;
        assert_eq!((d["name"].as_str(), d["service"].as_str(), d["testable"].as_bool()), (Some("OPENAI_API_KEY"), Some("openai"), Some(true)));
        assert_eq!(d["label"]["es"], "OpenAI (IA)");
        assert!(!d.to_string().contains("VERY-SECRET"));
        // A key that is not clear: unknown, with the open asks (none yet) to pick from.
        let u = code_keys::keys_detect(st(&w.app), user(), pid(), Json(json!({ "key": "0123456789abcdef0123456789abcdef" }))).await.unwrap().0;
        assert_eq!(u, json!({ "unknown": true, "choices": [] }));
        // The person says the service: the server makes the name.
        let t = code_keys::keys_detect(st(&w.app), user(), pid(), Json(json!({ "key": "0123456789abcdef0123456789abcdef", "service": "Acme Voice" }))).await.unwrap().0;
        assert_eq!((t["name"].as_str(), t["service"].as_str(), t["testable"].as_bool()), (Some("ACME_VOICE_API_KEY"), Some("custom"), Some(false)));
        let f = code_keys::keys_detect(st(&w.app), user(), pid(), Json(json!({ "key": "0123456789abcdef0123456789abcdef", "service": "fish audio" }))).await.unwrap().0;
        assert_eq!((f["name"].as_str(), f["service"].as_str(), f["testable"].as_bool()), (Some("FISH_AUDIO_API_KEY"), Some("fish-audio"), Some(true)));
        // Checked input, a Bot, a project that does not exist.
        for body in [json!({}), json!({ "key": "short" }), json!({ "key": "has a space in it 123" }), json!({ "key": "0123456789abcdef", "service": "<b>" })] {
            assert_eq!(code(code_keys::keys_detect(st(&w.app), user(), pid(), Json(body)).await), 400);
        }
        assert_eq!(code(code_keys::keys_detect(st(&w.app), bot(), pid(), Json(json!({ "key": key }))).await), 403);
        assert_eq!(code(code_keys::keys_detect(st(&w.app), user(), UrlPath("nope".into()), Json(json!({ "key": key }))).await), 404);
    }

    #[tokio::test]
    async fn a_key_is_working_only_after_its_service_said_yes() {
        let w = world("kstatus");
        let f = Fake::new(Pass);
        let value = "sk-proj-VERY-SECRET-abcdef123456";
        let put = put_key(&w, &f, "OPENAI_API_KEY", json!({ "value": value })).await.unwrap().0;
        assert_eq!((put["status"].as_str(), put["service"].as_str(), put["service_name"].as_str()), (Some("working"), Some("openai"), Some("OpenAI")));
        assert!(put["tested_at"].is_i64());
        assert_eq!(f.asked(), vec!["https://api.openai.com/v1/models"]);
        // A new value is "saved" until the service says so again; a no is kept and said.
        f.say(Refused);
        assert_eq!(put_key(&w, &f, "OPENAI_API_KEY", json!({ "value": "sk-proj-another-abcdef123456" })).await.unwrap().0["status"], "refused");
        // No clear answer (busy, down, a limited key): honestly "saved", with no date.
        f.say(Unknown);
        let u = put_key(&w, &f, "OPENAI_API_KEY", json!({ "value": "sk-proj-third-abcdef123456" })).await.unwrap().0;
        assert_eq!((u["status"].as_str(), u["tested_at"].is_null()), (Some("saved"), true));
        // Changing only where it is used keeps the status and the sealed value, and tests nothing.
        f.say(Pass);
        let n = f.asked().len();
        let s = put_key(&w, &f, "OPENAI_API_KEY", json!({ "scope": "live" })).await.unwrap().0;
        assert_eq!((s["status"].as_str(), s["scope"].as_str()), (Some("saved"), Some("live")));
        assert_eq!(f.asked().len(), n);
        assert_eq!(secret_for_run(&w.app, "p1", "OPENAI_API_KEY").as_deref(), Some("sk-proj-third-abcdef123456"));
        // Then a passing test makes it working, and a scope change keeps that.
        assert_eq!(put_key(&w, &f, "OPENAI_API_KEY", json!({ "value": "sk-proj-fourth-abcdef123456" })).await.unwrap().0["status"], "working");
        assert_eq!(put_key(&w, &f, "OPENAI_API_KEY", json!({ "scope": "both" })).await.unwrap().0["status"], "working");
    }

    #[tokio::test]
    async fn a_key_with_no_test_or_the_wrong_look_is_saved_not_tested_and_nothing_is_sent() {
        let w = world("knotest");
        let f = Fake::new(Pass); // would say yes to anything: it must not be asked
        // Perplexity has no confirmed free call; a name the table does not know has none either.
        assert_eq!(put_key(&w, &f, "PERPLEXITY_API_KEY", json!({ "value": "pplx-abcdefghijkl1234" })).await.unwrap().0["status"], "saved");
        let c = put_key(&w, &f, "ACME_VOICE_API_KEY", json!({ "value": "0123456789abcdef", "service": "Acme Voice" })).await.unwrap().0;
        assert_eq!((c["status"].as_str(), c["service"].as_str(), c["service_name"].as_str()), (Some("saved"), Some("custom"), Some("Acme Voice")));
        // A value that does not look like the service's key is never sent to it.
        assert_eq!(put_key(&w, &f, "STRIPE_SECRET_KEY", json!({ "value": "not-a-stripe-key-1234" })).await.unwrap().0["status"], "saved");
        assert_eq!(put_key(&w, &f, "OPENAI_API_KEY", json!({ "value": "AIzaSyAbcdefghijkl" })).await.unwrap().0["status"], "saved");
        assert_eq!(put_key(&w, &f, "FISH_AUDIO_API_KEY", json!({ "value": "has a space in it 123" })).await.unwrap().0["status"], "saved");
        assert_eq!(f.asked(), Vec::<String>::new());
        // A plain name with no service at all.
        assert_eq!(put_key(&w, &f, "CALENDAR_LINK_KEY", json!({ "value": "abc12345" })).await.unwrap().0["service"], "");
        // Scope only: the key has to exist, and a Bot is refused.
        assert_eq!(code(put_key(&w, &f, "NOT_THERE", json!({ "scope": "live" })).await), 400);
        assert_eq!(code(put_key(&w, &f, "OPENAI_API_KEY", json!({ "value": "" })).await), 400);
        assert_eq!(code(put_key(&w, &f, "OPENAI_API_KEY", json!({ "value": 5 })).await), 400);
        assert_eq!(code(put_key(&w, &f, "ACME_X_API_KEY", json!({ "value": "abcdefgh1234", "service": "<x>" })).await), 400);
        assert_eq!(code(secret_put_with(&w.app, Caller::Bot, "p1", "OPENAI_API_KEY", &json!({ "scope": "live" }), &f).await), 403);
        assert_eq!(code(secret_put_with(&w.app, Caller::Bot, "p1", "OPENAI_API_KEY", &json!({ "value": "sk-proj-abcdefghijkl" }), &f).await), 403);
        assert_eq!(f.asked(), Vec::<String>::new());
    }

    #[tokio::test]
    async fn the_keys_list_is_truthful_and_holds_no_value() {
        let w = world("klist");
        let f = Fake::new(Pass);
        let v1 = "sk-proj-VERY-SECRET-abcdef123456";
        let v2 = "0123456789abcdef-SECRET-fish";
        let _ = put_key(&w, &f, "OPENAI_API_KEY", json!({ "value": v1 })).await.unwrap();
        f.say(Refused);
        let _ = put_key(&w, &f, "FISH_AUDIO_API_KEY", json!({ "value": v2 })).await.unwrap();
        let _ = put_key(&w, &f, "CALENDAR_LINK_KEY", json!({ "value": "plain-calendar-1234" })).await.unwrap(); // nobody said what it is for
        // An old row (saved before the columns existed) with a standard name reads as "Saved, not tested".
        let _ = with_store(&w.app, |c| c.execute("INSERT INTO secrets (project_id, name, sealed, updated) VALUES ('p1', 'STRIPE_SECRET_KEY', x'00', 1)", []));
        let k = code_keys::keys_get(st(&w.app), user(), pid()).await.unwrap().0;
        let rows = k["asks"].as_array().unwrap();
        let row = |n: &str| rows.iter().find(|r| r["name"] == n).unwrap_or_else(|| panic!("{n} missing")).clone();
        assert_eq!(row("OPENAI_API_KEY")["status"], "working");
        assert_eq!(row("FISH_AUDIO_API_KEY")["status"], "refused");
        assert_eq!(row("FISH_AUDIO_API_KEY")["service_name"], "Fish Audio");
        assert_eq!(row("FISH_AUDIO_API_KEY")["label"]["es"], "Fish Audio (voz)");
        assert_eq!(row("STRIPE_SECRET_KEY")["status"], "saved");
        assert_eq!(row("OPENAI_API_KEY")["used_in"], json!(["terminal", "commands"]));
        assert!(rows.iter().all(|r| r["name"] != "CALENDAR_LINK_KEY"), "an unlabelled key stays in Advanced");
        assert_eq!((k["team_can"].as_bool(), rows.iter().filter(|r| r["kind"] == "key").count()), (Some(false), 3));
        // GitHub and Vercel are always listed as apps; nothing is connected here.
        assert_eq!(row("")["kind"], "app");
        let apps: Vec<(&str, &str)> = rows.iter().filter(|r| r["kind"] == "app").map(|r| (r["id"].as_str().unwrap(), r["status"].as_str().unwrap())).collect();
        assert_eq!(apps, vec![("github", "needed"), ("vercel", "needed")]);
        // Not the value, anywhere: this answer, the put answers, the settings, the secrets list, the file, the activity log.
        let logged: String = w.app.db.with(|c| c.query_row("SELECT COALESCE(group_concat(text, ' '), '') FROM activity", [], |r| r.get(0)).unwrap());
        let raw = std::fs::read(w.dir.join("data").join(FILE)).unwrap();
        for value in [v1, v2] {
            assert!(!k.to_string().contains(value) && !logged.contains(value));
            assert!(!raw.windows(value.len()).any(|x| x == value.as_bytes()), "on disk in the clear");
            assert!(!settings_get(st(&w.app), user(), pid()).await.unwrap().0.to_string().contains(value));
            assert!(!secrets_list(st(&w.app), user(), pid()).await.unwrap().0.to_string().contains(value));
        }
        // A Bot gets 403, and a missing project 404.
        assert_eq!(code(code_keys::keys_get(st(&w.app), bot(), pid()).await), 403);
        assert_eq!(code(code_keys::keys_get(st(&w.app), user(), UrlPath("nope".into())).await), 404);
        // Removing a key removes its row.
        let _ = secret_delete(st(&w.app), user(), UrlPath(("p1".into(), "OPENAI_API_KEY".into()))).await.unwrap();
        let k = code_keys::keys_get(st(&w.app), user(), pid()).await.unwrap().0;
        assert!(k["asks"].as_array().unwrap().iter().all(|r| r["name"] != "OPENAI_API_KEY"));
    }

    #[test]
    fn an_old_deploy_choice_table_without_the_way_column_opens_and_reads_as_the_main_line() {
        let path = std::env::temp_dir().join(format!("old-deploy-choice-{}-{}.sqlite", std::process::id(), hex(3)));
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch("CREATE TABLE deploy_choice (project_id TEXT PRIMARY KEY, target TEXT NOT NULL); INSERT INTO deploy_choice (project_id, target) VALUES ('p1', 'vercel');").unwrap();
        }
        let c = open_db(&path).unwrap(); // adds the new column without touching what is there
        let (target, way): (String, String) = c.query_row("SELECT target, way FROM deploy_choice WHERE project_id = 'p1'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((target.as_str(), way.as_str()), ("vercel", ""), "the old row keeps its place and reads as the default");
        assert_eq!(super::super::code_land::Way::from_text(&way), Some(super::super::code_land::Way::Main));
        drop(c);
        // An older program writes the row the old way: it still works on the new file, and opening again is harmless.
        let c = open_db(&path).unwrap();
        c.execute("INSERT OR REPLACE INTO deploy_choice (project_id, target) VALUES ('p1', 'github')", []).unwrap();
        assert_eq!(c.query_row("SELECT COUNT(*) FROM deploy_choice", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn old_secret_rows_load_and_read_as_saved_not_tested() {
        let path = std::env::temp_dir().join(format!("old-secrets-{}-{}.sqlite", std::process::id(), hex(3)));
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(
                "CREATE TABLE secrets (project_id TEXT NOT NULL, name TEXT NOT NULL, sealed BLOB NOT NULL, updated INTEGER NOT NULL, scope TEXT NOT NULL DEFAULT 'both', PRIMARY KEY (project_id, name));
                 INSERT INTO secrets (project_id, name, sealed, updated, scope) VALUES ('p1', 'OPENAI_API_KEY', x'00', 1, 'live');",
            )
            .unwrap();
        }
        let c = open_db(&path).unwrap(); // adds the new columns without touching what is there
        let (scope, status, service, label, tested, team): (String, String, String, String, Option<i64>, i64) =
            c.query_row("SELECT scope, status, service, label, tested_at, team_use FROM secrets WHERE name = 'OPENAI_API_KEY'", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).unwrap();
        assert_eq!((scope.as_str(), status.as_str(), service.as_str(), label.as_str(), tested, team), ("live", "saved", "", "", None, 0));
        drop(c);
        let c = open_db(&path).unwrap(); // opening again is harmless
        assert_eq!(c.query_row("SELECT COUNT(*) FROM secrets", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        let _ = std::fs::remove_file(&path);
    }
}
