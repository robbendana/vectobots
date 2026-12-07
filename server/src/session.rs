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
}
