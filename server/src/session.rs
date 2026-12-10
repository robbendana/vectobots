//! Web sign-in that lasts: one password form, then a long-lived cookie until you sign out.
//!
//! Replaces the browser's Basic auth pop-up, which phones forget whenever the browser is closed.
//! Sessions live in `DATA_DIR/sessions.json` (only SHA-256 hashes of the tokens), so a restart
//! keeps everyone signed in. Changing the password signs every device out.

use axum::extract::{Form, Query};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{AppendHeaders, IntoResponse, Redirect, Response};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

pub const COOKIE: &str = "mb_session";
/// 400 days: the longest a browser keeps a cookie. Renewed on every visit, so it only runs out
/// if a device goes unused for that long.
const MAX_AGE: u64 = 400 * 24 * 3600;
/// Save "last seen" at most this often per session, so the file isn't written on every request.
const SEEN_EVERY: u64 = 12 * 3600;

#[derive(Serialize, Deserialize, Clone)]
struct Entry {
    created: u64,
    seen: u64,
    /// Short hash of the password the session was made with. A new password ends old sessions.
    pw: String,
    #[serde(default)]
    device: String,
}

struct Store {
    path: PathBuf,
    map: Mutex<HashMap<String, Entry>>,
}

static STORE: OnceLock<Store> = OnceLock::new();
/// Wrong passwords in a row; each one waits a little longer (up to 5 s).
static FAILS: Mutex<u32> = Mutex::new(0);

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn hash(s: &str) -> String {
    hex(&Sha256::digest(s.as_bytes()))
}

fn pw_tag(password: &str) -> String {
    hash(&format!("megabots-session:{password}"))[..16].to_string()
}

pub fn init(data_dir: &std::path::Path) {
    let path = data_dir.join("sessions.json");
    let map: HashMap<String, Entry> =
        std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let _ = STORE.set(Store { path, map: Mutex::new(map) });
}

fn save(map: &HashMap<String, Entry>) {
    let Some(store) = STORE.get() else { return };
    let tmp = store.path.with_extension("json.tmp");
    let Ok(body) = serde_json::to_vec(map) else { return };
    let write = || -> std::io::Result<()> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(&body)?;
        std::fs::rename(&tmp, &store.path)
    };
    if let Err(e) = write() {
        eprintln!("Can't save sign-in sessions: {e}");
    }
}

/// The session token in the request's cookie, if any.
pub fn token(headers: &HeaderMap) -> Option<String> {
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

/// True after "Sign out" on this browser. Then a Basic login the browser still remembers is ignored,
/// so signing out sticks.
pub fn signed_out_here(headers: &HeaderMap) -> bool {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .any(|kv| kv.trim() == "mb_out=1")
}

fn out_cookie(headers: &HeaderMap, on: bool) -> HeaderValue {
    let s = format!(
        "mb_out={}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{}",
        if on { "1" } else { "" },
        if on { MAX_AGE } else { 0 },
        if secure(headers) { "; Secure" } else { "" }
    );
    HeaderValue::from_str(&s).unwrap()
}

/// True if the cookie belongs to a live session. Marks it seen.
pub fn valid(headers: &HeaderMap, password: &str) -> bool {
    let (Some(t), Some(store)) = (token(headers), STORE.get()) else { return false };
    let key = hash(&t);
    let mut map = store.map.lock().unwrap();
    let tag = pw_tag(password);
    let n = now();
    let Some(e) = map.get_mut(&key) else { return false };
    if e.pw != tag || n.saturating_sub(e.seen) > MAX_AGE {
        map.remove(&key);
        save(&map);
        return false;
    }
    if n.saturating_sub(e.seen) > SEEN_EVERY {
        e.seen = n;
        save(&map);
    }
    true
}

fn secure(headers: &HeaderMap) -> bool {
    let https_proxy = headers.get("x-forwarded-proto").and_then(|v| v.to_str().ok()).is_some_and(|v| v.eq_ignore_ascii_case("https"));
    https_proxy || std::env::var("PUBLIC_URL").is_ok_and(|u| u.starts_with("https://"))
}

fn cookie(headers: &HeaderMap, value: &str, max_age: u64) -> HeaderValue {
    let s = format!(
        "{COOKIE}={value}; Path=/; Max-Age={max_age}; HttpOnly; SameSite=Lax{}",
        if secure(headers) { "; Secure" } else { "" }
    );
    HeaderValue::from_str(&s).unwrap()
}

/// A fresh Set-Cookie for the current session, so its 400 days start again. None if no session cookie.
pub fn renew(headers: &HeaderMap) -> Option<HeaderValue> {
    token(headers).map(|t| cookie(headers, &t, MAX_AGE))
}

fn device(headers: &HeaderMap) -> String {
    let ua = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    let os = ["Android", "iPhone", "iPad", "Windows", "Mac OS", "Linux"].into_iter().find(|o| ua.contains(o)).unwrap_or("Browser");
    os.to_string()
}

/// Start a session and return its Set-Cookie.
pub fn create(headers: &HeaderMap, password: &str) -> HeaderValue {
    let t = hex(&crate::random_bytes(32));
    if let Some(store) = STORE.get() {
        let mut map = store.map.lock().unwrap();
        let n = now();
        let tag = pw_tag(password);
        // Drop sessions from an old password or unused for 400 days.
        map.retain(|_, e| e.pw == tag && n.saturating_sub(e.seen) <= MAX_AGE);
        map.insert(hash(&t), Entry { created: n, seen: n, pw: tag, device: device(headers) });
        save(&map);
    }
    cookie(headers, &t, MAX_AGE)
}

/// Sign every device out (a password reset). Only the session file changes.
#[cfg(feature = "saas")]
pub fn end_all() {
    let Some(store) = STORE.get() else { return };
    let mut map = store.map.lock().unwrap();
    map.clear();
    save(&map);
}

/// True when a modern browser explicitly flags a cross-site request (`Sec-Fetch-Site: cross-site`).
/// Non-browser clients (CLI, tests, webhooks) omit this header and are unaffected.
pub(crate) fn is_cross_site(headers: &HeaderMap) -> bool {
    headers
        .get("sec-fetch-site")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("cross-site"))
}

fn end(headers: &HeaderMap) {
    let (Some(t), Some(store)) = (token(headers), STORE.get()) else { return };
    let mut map = store.map.lock().unwrap();
    if map.remove(&hash(&t)).is_some() {
        save(&map);
    }
}

/// Only same-site paths, so the login page can't be used to bounce someone elsewhere.
fn safe_next(next: Option<&str>) -> String {
    match next {
        Some(n) if n.starts_with('/') && !n.starts_with("//") && !n.contains('\\') && !n.chars().any(|c| c.is_control()) && !n.starts_with("/login") => n.to_string(),
        _ => "/".to_string(),
    }
}

#[derive(Deserialize)]
pub struct LoginForm {
    #[serde(default)]
    password: String,
    #[serde(default)]
    next: Option<String>,
}

#[derive(Deserialize)]
pub struct NextQuery {
    #[serde(default)]
    next: Option<String>,
}

fn no_store() -> [(header::HeaderName, &'static str); 1] {
    [(header::CACHE_CONTROL, "no-store")]
}

/// GET /login: the sign-in page. Already signed in? Go straight to the app.
pub async fn login_page(headers: HeaderMap, Query(q): Query<NextQuery>) -> Response {
    if !crate::claim::password_set() || valid(&headers, &crate::claim::session_secret()) {
        return Redirect::to(&safe_next(q.next.as_deref())).into_response();
    }
    (no_store(), [(header::CONTENT_TYPE, "text/html; charset=utf-8")], crate::claim::login_html(&crate::web_text("login.html"))).into_response()
}

/// POST /login: check the password, set the cookie, go to the app.
pub async fn login(headers: HeaderMap, peer: Option<axum::Extension<axum::extract::ConnectInfo<std::net::SocketAddr>>>, Form(f): Form<LoginForm>) -> Response {
    if is_cross_site(&headers) {
        return (StatusCode::FORBIDDEN, no_store(), "Not allowed.").into_response();
    }
    let next = safe_next(f.next.as_deref());
    // Claim mode locks per address via claim.rs; personal mode enforces per-address fixed-window throttling via saas_off::claim.
    let attempt = match crate::claim::login_guard(&headers, peer.map(|e| e.0 .0)) {
        Ok(a) => a,
        Err((t, secs)) => {
            crate::claim::log_failed_login(&t);
            return (StatusCode::TOO_MANY_REQUESTS, no_store(), [(header::RETRY_AFTER, secs.to_string())], "Too many tries. Wait a while and try again.").into_response();
        }
    };
    // The one password check is in claim.rs (the systemd credential, or the password the owner chose).
    if crate::claim::password_set() && crate::claim::auth_ok_async(f.password.into_bytes()).await {
        *FAILS.lock().unwrap() = 0;
        if let Some(t) = &attempt {
            crate::claim::login_ok(t);
        }
        let c = create(&headers, &crate::claim::session_secret());
        let out = out_cookie(&headers, false);
        return (no_store(), AppendHeaders([(header::SET_COOKIE, c), (header::SET_COOKIE, out)]), Redirect::to(&next)).into_response();
    }
    if let Some(t) = &attempt {
        crate::claim::log_failed_login(t);
    }
    let wait = {
        let mut fails = FAILS.lock().unwrap();
        *fails = fails.saturating_add(1);
        (*fails as u64 * 500).min(5000)
    };
    tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
    let back = format!("/login?e=1&next={}", encode(&next));
    (no_store(), Redirect::to(&back)).into_response()
}

/// POST /logout (and /api/logout): end this device's session.
pub async fn logout(headers: HeaderMap) -> Response {
    if is_cross_site(&headers) {
        return (StatusCode::FORBIDDEN, no_store(), "Not allowed.").into_response();
    }
    end(&headers);
    let c = cookie(&headers, "", 0);
    let out = out_cookie(&headers, true);
    (no_store(), AppendHeaders([(header::SET_COOKIE, c), (header::SET_COOKIE, out)]), Redirect::to("/login")).into_response()
}

/// Where a signed-out browser goes: pages get the sign-in page, API calls get a plain 401
/// (no Basic pop-up).
pub fn signed_out(path_and_query: &str, is_api: bool) -> Response {
    if is_api {
        return (StatusCode::UNAUTHORIZED, no_store(), axum::Json(serde_json::json!({ "error": "Sign in again", "signin": true })))
            .into_response();
    }
    Redirect::to(&format!("/login?next={}", encode(path_and_query))).into_response()
}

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

fn host_allowed(host: &str, own: &Own) -> bool {
    let (name, _) = host_port(host);
    let name = name.trim_matches(|c| c == '[' || c == ']').to_string();
    ["localhost", "127.0.0.1", "::1"].contains(&name.as_str()) || own.urls().any(|u| host_port(u).0 == host_port(host).0)
}

/// True when a request is addressed to a name that is not this app's own, and there is no password to stop it.
pub fn bad_host(h: &HeaderMap) -> bool {
    bad_host_with(h, &Own::from_env())
}

pub fn bad_host_with(h: &HeaderMap, own: &Own) -> bool {
    if !own.no_password {
        return false;
    }
    match h.get("host").and_then(|v| v.to_str().ok()).map(str::trim) {
        Some(host) if !host.is_empty() => !host_allowed(host, own),
        _ => false,
    }
}

/// True when a request comes from a page of another site.
pub fn cross_site(h: &HeaderMap) -> bool {
    cross_site_with(h, &Own::from_env())
}

pub fn cross_site_with(h: &HeaderMap, own: &Own) -> bool {
    let get = |n: &str| h.get(n).and_then(|v| v.to_str().ok()).map(str::trim);
    let site = get("sec-fetch-site").map(str::to_ascii_lowercase);
    if site.as_deref() == Some("cross-site") {
        return true;
    }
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
        let place_ok = hosts.iter().any(|x| same_place(page, x));
        let scheme_ok = match (scheme_of(page), scheme_for(page)) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        };
        place_ok && scheme_ok
    };
    let own_page = |o: &str| own.urls().any(|u| matches!((scheme_of(o), scheme_of(u)), (Some(a), Some(b)) if a == b) && same_place(o, u));
    match get("origin") {
        Some(o) if own_page(o) => false,
        Some(o) if site.as_deref() == Some("same-origin") => o.is_empty() || o.eq_ignore_ascii_case("null"),
        Some(o) => o.is_empty() || o.eq_ignore_ascii_case("null") || !from(o),
        None => {
            if site.as_deref() == Some("same-site") {
                return true;
            }
            let browser = get("user-agent").is_some_and(|u| u.contains("Mozilla"));
            let login = token(h).is_some() || get("authorization").is_some_and(|a| a.to_ascii_lowercase().starts_with("basic "));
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

/// Every request that changes something (anything except GET, HEAD and OPTIONS) and every WebSocket
/// upgrade is refused (403) when it comes from another site.
pub async fn same_site_only(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    use axum::http::Method;
    let writes = !matches!(*req.method(), Method::GET | Method::HEAD | Method::OPTIONS);
    let socket = req.headers().contains_key(header::UPGRADE);
    if bad_host(req.headers()) || ((writes || socket) && cross_site(req.headers())) {
        if socket {
            let origin = req.headers().get(header::ORIGIN).and_then(|v| v.to_str().ok()).map(|o| host_port(o).0).unwrap_or_default();
            let origin: String = origin.chars().take(100).collect();
            eprintln!("session: a socket opening was refused as from another site: path {}, origin host {}", req.uri().path(), if origin.is_empty() { "(none)" } else { &origin });
        }
        return crate::ApiError(StatusCode::FORBIDDEN, CROSS_SITE.into()).into_response();
    }
    next.run(req).await
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_stays_on_site() {
        assert_eq!(safe_next(Some("/#bot=abc")), "/#bot=abc");
        assert_eq!(safe_next(Some("//evil.example")), "/");
        assert_eq!(safe_next(Some("https://evil.example")), "/");
        assert_eq!(safe_next(Some("/\\evil")), "/");
        assert_eq!(safe_next(Some("/login?next=/")), "/");
        assert_eq!(safe_next(None), "/");
    }

    #[test]
    fn session_round_trip() {
        let dir = std::env::temp_dir().join(format!("mb-sess-{}", crate::short_id()));
        std::fs::create_dir_all(&dir).unwrap();
        init(&dir);
        let c = create(&HeaderMap::new(), "pw");
        let v = c.to_str().unwrap();
        let tok = v.split(';').next().unwrap().split_once('=').unwrap().1.to_string();
        let mut h = HeaderMap::new();
        h.insert(header::COOKIE, HeaderValue::from_str(&format!("a=b; {COOKIE}={tok}")).unwrap());
        assert!(valid(&h, "pw"));
        assert!(!valid(&h, "new password"), "a new password ends old sessions");
        assert!(!valid(&h, "pw"), "and it stays ended");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn cross_site_header_detection() {
        let mut h = HeaderMap::new();
        assert!(!is_cross_site(&h));
        for ok in ["same-origin", "same-site", "none", "Same-Origin"] {
            h.insert("sec-fetch-site", HeaderValue::from_static(ok));
            assert!(!is_cross_site(&h), "should allow {ok}");
        }
        for bad in ["cross-site", "Cross-Site", " cross-site "] {
            h.insert("sec-fetch-site", HeaderValue::from_static(bad));
            assert!(is_cross_site(&h), "should reject {bad}");
        }
    }

    #[tokio::test]
    async fn login_and_logout_refuse_cross_site() {
        let mut h = HeaderMap::new();
        h.insert("sec-fetch-site", HeaderValue::from_static("cross-site"));
        let res_login = login(h.clone(), None, Form(LoginForm { password: "x".into(), next: None })).await;
        assert_eq!(res_login.status(), StatusCode::FORBIDDEN);
        let res_logout = logout(h).await;
        assert_eq!(res_logout.status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn a_request_from_another_site_is_told_apart_from_the_apps_own() {
        let h = |pairs: &[(&str, &str)]| {
            let mut m = HeaderMap::new();
            for (k, v) in pairs {
                m.insert(axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(), HeaderValue::from_str(v).unwrap());
            }
            m
        };
        assert!(!cross_site(&h(&[("host", "app.example.net"), ("origin", "https://app.example.net")])));
        assert!(!cross_site(&h(&[("host", "app.example.net:443"), ("origin", "https://app.example.net")])));
        assert!(!cross_site(&h(&[("host", "127.0.0.1:3112"), ("origin", "http://127.0.0.1:3112"), ("sec-fetch-site", "same-origin")])));
        assert!(!cross_site(&h(&[("host", "x"), ("sec-fetch-site", "same-origin")])));
        assert!(!cross_site(&h(&[("host", "100.64.0.5:8080"), ("origin", "https://megabots.example.ts.net"), ("sec-fetch-site", "same-origin")])));
        assert!(cross_site(&h(&[("host", "100.64.0.5:8080"), ("origin", "https://megabots.example.ts.net"), ("sec-fetch-site", "cross-site")])), "a real other site is still refused");
        assert!(cross_site(&h(&[("host", "100.64.0.5:8080"), ("origin", "https://megabots.example.ts.net")])), "no browser word and a mismatch: still refused");
        assert!(cross_site(&h(&[("host", "x"), ("origin", "null"), ("sec-fetch-site", "same-origin")])));
        assert!(!cross_site(&h(&[("host", "x"), ("sec-fetch-site", "none")])));
        let behind_proxy = Own { app_url: "https://app.example.net".into(), public_url: String::new(), no_password: false };
        assert!(!cross_site_with(&h(&[("host", "127.0.0.1:3000"), ("x-forwarded-host", "app.example.net"), ("origin", "https://app.example.net")]), &behind_proxy));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("origin", "https://evil.example")])));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("origin", "https://app.example.net.evil.example")])));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("origin", "https://other.example.net")])));
        assert!(cross_site(&h(&[("host", "127.0.0.1:3112"), ("origin", "http://127.0.0.1:9999")])));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("origin", "null")])));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("sec-fetch-site", "cross-site")])));
        assert!(cross_site(&h(&[("host", "app.example.net"), ("origin", "https://app.example.net"), ("sec-fetch-site", "cross-site")])), "the browser's own word wins");
        assert!(cross_site(&h(&[("host", "app.example.net"), ("sec-fetch-site", "same-site")])));
        assert!(!cross_site(&h(&[("host", "app.example.net")])));
        assert!(!cross_site(&HeaderMap::new()));
    }

    #[test]
    fn the_apps_own_page_may_open_the_socket_behind_an_http_relay() {
        let h = |pairs: &[(&str, &str)]| {
            let mut m = HeaderMap::new();
            for (k, v) in pairs {
                m.insert(axum::http::HeaderName::from_bytes(k.as_bytes()).unwrap(), HeaderValue::from_str(v).unwrap());
            }
            m
        };
        let own = Own { app_url: "https://megabots.example.ts.net".into(), public_url: "https://megabots.example.ts.net".into(), no_password: false };
        let socket = |origin: &str, extra: &[(&str, &str)]| {
            let mut p = vec![("host", "megabots.example.ts.net"), ("x-forwarded-proto", "http"), ("origin", origin)];
            p.extend_from_slice(extra);
            h(&p)
        };
        assert!(!cross_site_with(&socket("https://megabots.example.ts.net", &[]), &own));
        assert!(!cross_site_with(&socket("https://megabots.example.ts.net:443", &[]), &own), "a default port may be written");
        assert!(cross_site_with(&socket("https://evil.example", &[]), &own));
        assert!(cross_site_with(&socket("https://megabots.example.ts.net.evil.example", &[]), &own));
        assert!(cross_site_with(&socket("http://megabots.example.ts.net", &[]), &own), "refused although the relay said http");
        assert!(cross_site_with(&h(&[("host", "megabots.example.ts.net"), ("origin", "http://megabots.example.ts.net")]), &own), "refused when the relay says nothing");
        assert!(cross_site_with(&socket("null", &[]), &own));
        assert!(cross_site_with(&socket("", &[]), &own));
        assert!(cross_site_with(&socket("https://megabots.example.ts.net", &[("sec-fetch-site", "cross-site")]), &own));
        let none = Own { app_url: String::new(), public_url: String::new(), no_password: false };
        assert!(!cross_site_with(&socket("https://megabots.example.ts.net", &[]), &none));
        assert!(cross_site_with(&socket("https://evil.example", &[]), &none));
    }

    #[test]
    fn the_18_origin_cases_behind_an_https_app_with_an_http_relay() {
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
            ("no origin, browser with cookie, own https referer", base(None, &[("user-agent", "Mozilla/5.0"), ("authorization", "Basic eDp5"), ("referer", "https://app.example.ts.net/x")]), false),
            ("ipv6 origin", base(Some("https://[::1]"), &[]), true),
        ];
        assert_eq!(cases.len(), 18);
        assert!(cross_site_with(&base(None, &[("user-agent", "Mozilla/5.0"), ("authorization", "Basic eDp5"), ("referer", "http://app.example.ts.net/x")]), &own));
        for (label, hm, refused) in &cases {
            assert_eq!(cross_site_with(hm, &own), *refused, "{label}");
        }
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
    async fn the_layer_refuses_writes_and_sockets_from_another_site_but_not_reads_or_the_apps_own() {
        use axum::routing::{get, post};
        use axum::Router;
        let app = Router::new().route("/w", post(|| async { "done" }).get(|| async { "read" })).route("/ws", get(|| async { "socket" })).layer(axum::middleware::from_fn(same_site_only));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let c = reqwest::Client::new();
        let own = format!("http://{addr}");
        let url = |p: &str| format!("http://{addr}{p}");
        assert_eq!(c.post(url("/w")).header("origin", &own).header("sec-fetch-site", "same-origin").send().await.unwrap().status(), 200);
        assert_eq!(c.post(url("/w")).send().await.unwrap().status(), 200);
        let r = c.post(url("/w")).header("origin", "https://evil.example").send().await.unwrap();
        assert_eq!(r.status(), 403);
        assert!(r.text().await.unwrap().contains("another site"));
        assert_eq!(c.post(url("/w")).header("sec-fetch-site", "cross-site").send().await.unwrap().status(), 403);
        assert_eq!(c.get(url("/ws")).header("upgrade", "websocket").header("origin", "https://evil.example").send().await.unwrap().status(), 403);
        assert_eq!(c.get(url("/w")).header("origin", "https://evil.example").send().await.unwrap().status(), 200);
    }
}
