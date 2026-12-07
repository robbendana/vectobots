//! Minimal single-owner non-SaaS stubs and preserved SQLite table schemas (`R4.1`).
//!
//! Compiled ONLY when the `saas` Cargo feature is disabled (default personal build).
//! Keeps database migrations strictly additive-only (`seats`, `seat_*`, `license_waiting` tables
//! preserved untouched) and preserves credential-based authentication while stripping parked
//! multi-tenant `seats`, `seat_gate`, `license`, `claim`, `packs`, `slack`, and `openai_bridge`.

#![allow(dead_code)]

use rusqlite::Connection;

/// Preserves all SaaS-feature tables on disk in non-SaaS personal builds so database schemas
/// never drop/lose data if `--features saas` is toggled on later.
pub fn preserve_saas_tables(c: &Connection) {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS seats (
           id TEXT PRIMARY KEY, name TEXT NOT NULL, login TEXT NOT NULL UNIQUE, role TEXT NOT NULL,
           pw_hash TEXT, status TEXT NOT NULL, daily_cap_usd REAL NOT NULL DEFAULT 1,
           created_at INTEGER NOT NULL, last_seen_at INTEGER, fail_count INTEGER NOT NULL DEFAULT 0, locked_until INTEGER NOT NULL DEFAULT 0,
           job_note TEXT NOT NULL DEFAULT '', accepted_at INTEGER, notice_version INTEGER,
           today_seen_at INTEGER, see_waiting INTEGER NOT NULL DEFAULT 0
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
           own INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (seat_id, bot_id)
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
         );
         CREATE TABLE IF NOT EXISTS license_waiting (
           message_id INTEGER PRIMARY KEY, bot_id TEXT NOT NULL, at INTEGER NOT NULL
         );",
    )
    .expect("preserve saas tables");
}

pub mod claim {
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response};
    use serde_json::{Map, Value};
    use std::collections::HashMap;
    use std::net::{IpAddr, SocketAddr};
    use std::path::Path;
    use std::sync::{Mutex, OnceLock};
    use std::time::{SystemTime, UNIX_EPOCH};

    const LOGIN_MAX_FAILS: u32 = 10;
    const LOGIN_WINDOW_SECS: u64 = 900;
    const LOGIN_MAX_KEYS: usize = 4096;

    static LOGIN_LIMITS: OnceLock<Mutex<HashMap<String, (u32, u64)>>> = OnceLock::new();

    fn limits() -> &'static Mutex<HashMap<String, (u32, u64)>> {
        LOGIN_LIMITS.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn unix_secs() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }

    fn normalize_ip(ip: IpAddr) -> IpAddr {
        match ip {
            IpAddr::V6(v) => v.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v)),
            other => other,
        }
    }

    /// Key personal-mode sign-in attempts per client address; honor `X-Forwarded-For` only from loopback proxies.
    fn client_key(headers: &HeaderMap, peer: Option<SocketAddr>) -> String {
        let mut ip = peer.map(|p| normalize_ip(p.ip()));
        if ip.is_some_and(|i| i.is_loopback()) {
            if let Some(last) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit(',').next()) {
                if let Ok(fwd) = last.trim().parse::<IpAddr>() {
                    ip = Some(normalize_ip(fwd));
                }
            }
        }
        match ip {
            Some(IpAddr::V6(v)) => {
                let s = v.segments();
                format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
            }
            Some(v4) => v4.to_string(),
            None => "local".into(),
        }
    }

    pub fn cli() -> Option<i32> { None }
    pub fn init(_data_dir: &Path, _cred: &str) {}
    pub fn wanted(_cred: &str) -> bool { false }
    pub fn password_set() -> bool { crate::PASSWORD.get().is_some_and(|p| !p.is_empty()) }
    pub fn session_secret() -> String { crate::PASSWORD.get().cloned().unwrap_or_default() }
    pub fn blocking() -> bool { false }
    pub fn active() -> bool { false }
    pub fn not_set_up() -> Response { StatusCode::SERVICE_UNAVAILABLE.into_response() }
    pub async fn auth_ok_async(input: Vec<u8>) -> bool { crate::PASSWORD.get().is_some_and(|p| !p.is_empty() && crate::same(&input, p.as_bytes())) }
    pub fn add_flags(_settings: &mut Map<String, Value>) {}
    pub fn basic_refused(_headers: &HeaderMap, _peer: Option<SocketAddr>) {}

    pub fn login_guard(headers: &HeaderMap, peer: Option<SocketAddr>) -> Result<Option<String>, (String, u64)> {
        let key = client_key(headers, peer);
        let now = unix_secs();
        let mut map = limits().lock().unwrap();
        if map.len() >= LOGIN_MAX_KEYS {
            map.retain(|_, (_, start)| now.saturating_sub(*start) < LOGIN_WINDOW_SECS);
            if map.len() >= LOGIN_MAX_KEYS {
                map.clear();
            }
        }
        if let Some((count, start)) = map.get(&key).copied() {
            let elapsed = now.saturating_sub(start);
            if elapsed < LOGIN_WINDOW_SECS && count >= LOGIN_MAX_FAILS {
                return Err((key, LOGIN_WINDOW_SECS.saturating_sub(elapsed).max(1)));
            }
        }
        Ok(Some(key))
    }

    pub fn log_failed_login(key: &str) {
        let now = unix_secs();
        let mut map = limits().lock().unwrap();
        let entry = map.entry(key.to_string()).or_insert((0, now));
        if now.saturating_sub(entry.1) >= LOGIN_WINDOW_SECS {
            *entry = (1, now);
        } else if entry.0 < LOGIN_MAX_FAILS {
            entry.0 += 1;
        }
    }

    pub fn login_ok(key: &str) {
        limits().lock().unwrap().remove(key);
    }

    pub fn login_html(page: &str) -> String {
        let mut out = page.to_string();
        for (open, close) in [("<!--claim-->", "<!--/claim-->"), ("/*claim*/", "/*/claim*/")] {
            while let Some(a) = out.find(open) {
                let Some(rel) = out[a..].find(close) else { break };
                out.replace_range(a..a + rel + close.len(), "");
            }
        }
        out
    }

    #[cfg(test)]
    pub fn use_credential_for_test(_data_dir: &Path, _cred: &str) {}
}

pub mod license {
    use crate::ApiError;
    use axum::http::StatusCode;
    use std::path::Path;

    pub fn ensure_install(_dir: &Path, _now: i64, _had_db: bool) {}
    pub fn note_oldest_bot(_dir: &Path, _now: i64, _oldest: Option<i64>) {}
    pub fn is_pro_dir(_dir: &Path) -> bool { true }
    pub fn require(_dir: &Path, _feat: &str) -> Result<(), ApiError> { Ok(()) }
    pub fn refusal(feat: &str) -> ApiError { ApiError(StatusCode::PAYMENT_REQUIRED, format!("{feat} requires Pro.")) }
}

pub mod slack {
    use crate::runner::App;
    use std::sync::Arc;
    pub fn start(_app: Arc<App>) -> String { "off (personal)".into() }
}

pub mod seat_gate {
    use serde_json::Value;

    #[derive(Clone)]
    pub struct OwnBot(pub String);
    #[derive(Clone)]
    pub struct SeatRun(pub String);

    pub fn seat_run_guard(_tool: &str, _input: &Value) -> Option<crate::review::Verdict> {
        None
    }
}

pub mod seats {
    use crate::db::Message;
    use crate::providers::Provider;
    use crate::runner::App;
    use serde_json::Value;

    pub enum KeyRule {
        NotOwn,
        Key(String),
        Missing,
    }

    pub fn key_for_run(_app: &App, _bot: &str, _p: &Provider) -> KeyRule {
        KeyRule::NotOwn
    }

    pub struct RunCtx { pub session_id: Option<String> }
    impl RunCtx {
        pub fn prompt(&self, _t: &str) -> String { String::new() }
        pub fn config_env(&self, _app: &App, _bot: &str) -> Vec<(String, String)> { vec![] }
    }

    pub fn started(_app: &App, _msg: &Message) {}
    pub fn finished(_app: &App, _msg: &Message) {}
    pub fn dropped(_app: &App, _msg: &Message) {}
    pub fn run_ctx(_app: &App, _msg: &Message) -> Option<RunCtx> { None }
    pub fn save_session(_app: &App, _msg: &Message, _s: &str) {}
    pub fn session_of(_app: &App, _msg: &Message) -> Option<String> { None }
    pub fn clear_session(_app: &App, _msg: &Message) {}
    pub fn tag_card(_app: &App, _bot: &str, _q: &Value) -> Option<Value> { None }
    pub fn reply(_app: &App, _msg_id: i64, _text: &str, _error: bool) {}
    pub fn in_seat_run(_app: &App, _bot: &str) -> bool { false }
    pub fn own_bot_ids(_app: &App) -> Vec<String> { vec![] }
    pub fn may_publish_over(_app: &App, _bot: &str, _artifact: i64) -> bool { true }
    pub fn artifact_made(_app: &App, _bot: &str, _artifact: i64, _ver: i64) {}
    pub fn settle_waiting(_app: &App, _card: &Message, _approved: bool) {}
    pub fn refused_by_bot_cap(_app: &App, _msg: &Message) {}
    pub fn name_of(_app: &App, _msg: &Message) -> Option<String> { None }
}

pub mod membership {
    use crate::runner::App;
    use crate::ApiError;
    use serde_json::{json, Value};

    pub fn is_pro(_app: &App) -> bool { true }
    pub fn require(_app: &App, _feat: &str) -> Result<(), ApiError> { Ok(()) }
    pub fn state(_app: &App) -> Value { json!({ "pro": true, "plan": "personal" }) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn preserve_saas_tables_keeps_all_saas_tables_in_default_build() {
        let dir = std::env::temp_dir().join(format!("saas-off-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::db::Db::open(&dir.join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        for tbl in ["seats", "seat_invites", "seat_sessions", "seat_shares", "seat_threads", "seat_messages", "seat_audit", "seat_costs", "seat_artifacts", "license_waiting"] {
            let exists: bool = db.with(|c| c.query_row("SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", [tbl], |_| Ok(true)).unwrap_or(false));
            assert!(exists, "missing preserved table {tbl}");
        }
        assert!(!super::claim::login_html("x\n<!--claim-->hidden<!--/claim-->\ny").contains("hidden"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn personal_login_allows_six_failures_locks_after_ten_and_resets_on_ok() {
        use axum::http::{HeaderMap, HeaderValue};
        use std::net::SocketAddr;

        let attacker: SocketAddr = "198.51.100.41:4444".parse().unwrap();
        let bystander: SocketAddr = "198.51.100.42:5555".parse().unwrap();
        let loopback: SocketAddr = "127.0.0.1:8080".parse().unwrap();
        let h_empty = HeaderMap::new();
        let mut h_xff = HeaderMap::new();
        h_xff.insert("x-forwarded-for", HeaderValue::from_static("203.0.113.9, 198.51.100.43"));
        let mut h_spoof = HeaderMap::new();
        h_spoof.insert("x-forwarded-for", HeaderValue::from_static("198.51.100.99"));

        // Non-loopback peer ignores spoofed X-Forwarded-For; clean start even with 10 failures allowed (covers 6+ scripts).
        for _ in 0..10 {
            let key = super::claim::login_guard(&h_spoof, Some(attacker)).unwrap().unwrap();
            assert_eq!(key, "198.51.100.41");
            super::claim::log_failed_login(&key);
        }
        let locked = super::claim::login_guard(&h_empty, Some(attacker)).err().unwrap();
        assert_eq!(locked.0, "198.51.100.41");
        assert!(locked.1 >= 1 && locked.1 <= 900);

        // Bystander and loopback X-Forwarded-For client remain completely unaffected.
        assert!(super::claim::login_guard(&h_empty, Some(bystander)).is_ok());
        let xff_key = super::claim::login_guard(&h_xff, Some(loopback)).unwrap().unwrap();
        assert_eq!(xff_key, "198.51.100.43");
        super::claim::log_failed_login(&xff_key);
        super::claim::login_ok(&xff_key);
        super::claim::login_ok(&locked.0);
        assert!(super::claim::login_guard(&h_empty, Some(attacker)).is_ok());
    }
}
