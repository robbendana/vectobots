//! Phone and laptop notifications that arrive when the app is closed (Web Push).
//!
//! The browser gives each installed app a private mailbox address (a "subscription") that belongs to
//! its push service (Google for Chrome and Android). The app tells us that address; when a Bot writes
//! to you we encrypt a short message for that one browser and post it to the address. The browser's
//! service worker (web/sw.js) wakes up and shows it, even if the app is closed.
//!
//! Standards used: Web Push (RFC 8030), message encryption (RFC 8291, "aes128gcm"), and the server's
//! signed introduction (VAPID, RFC 8292). Nothing goes through a service of ours or a third party that
//! can read it: the push service only carries encrypted bytes.
//!
//! The server's VAPID key pair is made on first start and kept in DATA_DIR/vapid.key (owner-only file).
//! Table: `push_subs` (one row per browser that turned notifications on).

use super::{user_only, AppState, Caller, Feature, RunSummary};
use crate::db::{now, Message};
use crate::runner::App;
use crate::{bad, ApiError};
use aes_gcm::aead::Aead;
use aes_gcm::{Aes128Gcm, KeyInit, Nonce};
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use hkdf::Hkdf;
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::PublicKey;
use rand_core::{OsRng, RngCore};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use sha2::Sha256;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub struct F;

/// The running server, for sending from the hooks (which are not async). Set once at start.
static APP: std::sync::OnceLock<Arc<App>> = std::sync::OnceLock::new();

impl Feature for F {
    fn name(&self) -> &'static str {
        "webpush"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS push_subs (
              endpoint TEXT PRIMARY KEY,
              p256dh TEXT NOT NULL,
              auth TEXT NOT NULL,
              muted TEXT NOT NULL DEFAULT '[]',
              created_at INTEGER NOT NULL DEFAULT 0,
              last_ok INTEGER NOT NULL DEFAULT 0,
              last_error TEXT NOT NULL DEFAULT ''
            );",
        )
        .unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/push/key", get(key))
            .route("/push/subscribe", post(subscribe))
            .route("/push/unsubscribe", post(unsubscribe))
            .route("/push/status", post(status))
            .route("/push/test", post(test))
            .route("/push/face/{id}", axum::routing::put(put_face))
    }

    fn on_start(&self, app: &Arc<App>) {
        // Make the key now, so the first "Turn on" never waits for it.
        let _ = vapid_key(&app.cfg.data_dir);
        let _ = APP.set(app.clone());
    }

    // A card that waits on the owner (a question, an approval, a handoff): always a ping.
    fn on_card_posted(&self, app: &App, m: &Message) {
        if m.role != "bot" || m.status.as_deref() == Some("held") {
            return;
        }
        let v = serde_json::to_value(m).unwrap_or_default();
        if let Some(p) = payload_for(app, &v) {
            spawn_send(app, p);
        }
    }

    // The end of a run: the Bot's last message (what you were waiting for), or that it hit a problem.
    // Steps along the way ("On it", tool lines) never ping.
    fn on_run_finished(&self, app: &App, bot_id: &str, s: &RunSummary) {
        // A silent run (the Today feed's own refresh) never pings, a failed one included: its card on Today says so.
        if s.silent || s.nothing || s.stopped.is_some() {
            return;
        }
        // A seat's run is the seat's business: its failure is shown in the seat's thread, not as a ping to the owner's phone.
        if s.role == "seat" {
            return;
        }
        let name = app.db.bot(bot_id).map(|b| b.name).unwrap_or_else(|| "A Bot".into());
        if let Some(err) = s.error.as_deref() {
            // A passing problem (busy, slow, offline) needs nothing from the owner: no "needs you" ping.
            let passing = crate::runner::plain_error_kind(err).1;
            spawn_send(app, json!({ "title": name, "body": if passing { "Hit a snag. Try again in a minute." } else { "Hit a problem and stopped." }, "bot": bot_id, "tag": bot_id, "url": format!("#bot={bot_id}"), "icon": face_url(app, bot_id), "needs": !passing, "at": now() }));
            return;
        }
        if s.replies == 0 {
            return;
        }
        let Some(m) = app.db.last_message(bot_id) else { return };
        if m.role != "bot" || m.status.as_deref() == Some("held") || m.question.is_some() || m.created_at < s.started_at {
            return; // a card was already pinged when it was posted
        }
        let v = serde_json::to_value(&m).unwrap_or_default();
        if let Some(p) = payload_for(app, &v) {
            spawn_send(app, p);
        }
    }
}

/// A ping from another feature (a Huddle answer, a group chat message). `tag` groups a place's pings
/// (the app takes them off the screen when that place is open), `url` is the address a tap opens.
pub(crate) fn notify(app: &App, title: &str, text: &str, tag: &str, url: &str, needs: bool) {
    let body = body_text(&json!({ "text": text }));
    spawn_send(app, json!({ "title": title, "body": body, "bot": "", "tag": tag, "url": url, "needs": needs, "at": now() }));
}

/// True at most once per `secs` for one key: a chatty place never buzzes all through its talk.
pub(crate) fn once_per(key: &str, secs: i64) -> bool {
    static LAST: std::sync::Mutex<Vec<(String, i64)>> = std::sync::Mutex::new(Vec::new());
    let t = now();
    let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = l.iter_mut().find(|(k, _)| k == key) {
        if secs > 0 && t - e.1 < secs * 1000 {
            return false;
        }
        e.1 = t;
        return true;
    }
    l.push((key.to_string(), t));
    true
}

/// A ping for one group chat, with the chat's own tag and address. `always` skips the once-a-minute limit (a burst's summary).
pub(crate) fn notify_group(app: &App, group_id: &str, group_name: &str, who: &str, text: &str, always: bool) {
    let key = format!("group:{group_id}");
    if !once_per(&key, if always { 0 } else { 60 }) {
        return;
    }
    notify(app, group_name, &format!("{who}: {text}"), &key, &format!("#view=group&id={group_id}"), false);
}

/// Sends in the background (the hooks are not async).
fn spawn_send(_app: &App, payload: Value) {
    let Some(app) = APP.get().cloned() else { return };
    let Ok(h) = tokio::runtime::Handle::try_current() else { return };
    h.spawn(async move {
        let bot = payload["bot"].as_str().unwrap_or("").to_string();
        send_all(&app, &payload, Some(&bot), None).await;
    });
}

// ---------------------------------------------------------------------------
// What to send
// ---------------------------------------------------------------------------

/// The same short text the in-page notification used: no markdown, one line, at most 140 characters.
fn body_text(m: &Value) -> String {
    let q = &m["question"];
    let mut text = if q.is_object() { q["title"].as_str().or(m["text"].as_str()).unwrap_or("") } else { m["text"].as_str().unwrap_or("") }.to_string();
    // [label](url) -> label
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' {
            if let Some(close) = chars[i..].iter().position(|c| *c == ']') {
                let j = i + close;
                if chars.get(j + 1) == Some(&'(') {
                    if let Some(end) = chars[j..].iter().position(|c| *c == ')') {
                        out.extend(&chars[i + 1..j]);
                        i = j + end + 1;
                        continue;
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    text = crate::plain::plain_line(&out).chars().filter(|c| !"*_`#>~".contains(*c)).collect::<String>();
    let mut text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if q["approval"].as_bool() == Some(true) {
        text = format!("Needs your approval: {text}");
    }
    if text.is_empty() {
        text = "Sent you a new message.".into();
    }
    if text.chars().count() > 140 {
        text = text.chars().take(139).collect::<String>() + "…";
    }
    text
}

/// The address of a Bot's saved face (with its save time, so a changed face shows at once), if it has one.
fn face_url(app: &App, bot_id: &str) -> Option<String> {
    let t = face_path(app, bot_id)?.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("/icons/face/{bot_id}.png?v={t}"))
}

/// The notification for one Bot message (as JSON), or None when it is not a Bot writing to the owner.
pub(crate) fn payload_for(app: &App, m: &Value) -> Option<Value> {
    if m["role"] != "bot" || m["held"] == true {
        return None;
    }
    let bot = m["botId"].as_str()?;
    let name = app.db.bot(bot).map(|b| b.name).unwrap_or_else(|| "A Bot".into());
    // A card a seat's conversation raised says who asked (a name, so it needs no translation), wherever it can be answered from.
    let body = match m["question"]["askedBy"]["name"].as_str() {
        Some(by) => format!("{by} · {}", body_text(m)),
        None => body_text(m),
    };
    Some(json!({
        "title": name,
        "body": body,
        "bot": bot,
        "tag": bot,
        "url": format!("#bot={bot}"),
        "icon": face_url(app, bot),
        // A card (question, approval) waits on the owner: the notification stays until it is answered.
        "needs": m["question"].is_object(),
        "at": m["at"],
    }))
}

// ---------------------------------------------------------------------------
// The server's key (VAPID)
// ---------------------------------------------------------------------------

/// The server's signing key. Made once and kept in DATA_DIR/vapid.key, readable by the owner only.
fn vapid_key(data_dir: &Path) -> Option<SigningKey> {
    let path = data_dir.join("vapid.key");
    if let Ok(s) = std::fs::read_to_string(&path) {
        if let Some(k) = B64.decode(s.trim()).ok().and_then(|b| SigningKey::from_slice(&b).ok()) {
            return Some(k);
        }
    }
    let k = SigningKey::random(&mut OsRng);
    let _ = std::fs::create_dir_all(data_dir);
    let text = B64.encode(k.to_bytes());
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let ok = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path).and_then(|mut f| f.write_all(text.as_bytes()));
        if ok.is_err() {
            return None;
        }
    }
    #[cfg(not(unix))]
    if std::fs::write(&path, &text).is_err() {
        return None;
    }
    Some(k)
}

/// The public half the browser needs to subscribe (uncompressed point, URL-safe base64).
fn public_key_text(k: &SigningKey) -> String {
    B64.encode(k.verifying_key().to_encoded_point(false).as_bytes())
}

/// Who the server says it is in its introduction: its public address, or a placeholder for a private one.
fn contact() -> String {
    match std::env::var("PUBLIC_URL") {
        Ok(u) if u.starts_with("https://") => u.trim_end_matches('/').to_string(),
        _ => "https://localhost".into(),
    }
}

/// The signed introduction for one push service ("Authorization: vapid t=..., k=...").
fn vapid_header(k: &SigningKey, endpoint: &str) -> Option<String> {
    let url = reqwest::Url::parse(endpoint).ok()?;
    let aud = format!("{}://{}", url.scheme(), url.host_str()? .to_string() + &url.port().map(|p| format!(":{p}")).unwrap_or_default());
    let exp = chrono::Utc::now().timestamp() + 12 * 3600;
    let head = B64.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = B64.encode(json!({ "aud": aud, "exp": exp, "sub": contact() }).to_string());
    let signing_input = format!("{head}.{claims}");
    let sig: Signature = k.sign(signing_input.as_bytes());
    Some(format!("vapid t={signing_input}.{}, k={}", B64.encode(sig.to_bytes()), public_key_text(k)))
}

// ---------------------------------------------------------------------------
// Encryption (RFC 8291, aes128gcm)
// ---------------------------------------------------------------------------

/// Encrypts `payload` for one browser. `ua_public` and `auth` are the subscription's `p256dh` and `auth`
/// keys. The ephemeral key and salt are passed in so a test can check the standard's published example.
fn encrypt_with(payload: &[u8], ua_public: &[u8], auth: &[u8], as_secret: &p256::SecretKey, salt: &[u8; 16]) -> Option<Vec<u8>> {
    let ua_key = PublicKey::from_sec1_bytes(ua_public).ok()?;
    let as_public = as_secret.public_key().to_encoded_point(false);
    let shared = p256::ecdh::diffie_hellman(as_secret.to_nonzero_scalar(), ua_key.as_affine());
    // Mix the browser's secret and ours into one key.
    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(ua_public);
    key_info.extend_from_slice(as_public.as_bytes());
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes()).expand(&key_info, &mut ikm).ok()?;
    let prk = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    prk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).ok()?;
    prk.expand(b"Content-Encoding: nonce\0", &mut nonce).ok()?;
    let mut plain = payload.to_vec();
    plain.push(2); // the end-of-message marker of the last (only) record
    let cipher = Aes128Gcm::new_from_slice(&cek).ok()?.encrypt(Nonce::from_slice(&nonce), plain.as_ref()).ok()?;
    let mut body = salt.to_vec();
    body.extend_from_slice(&4096u32.to_be_bytes());
    body.push(as_public.as_bytes().len() as u8);
    body.extend_from_slice(as_public.as_bytes());
    body.extend_from_slice(&cipher);
    Some(body)
}

fn encrypt(payload: &[u8], p256dh: &str, auth: &str) -> Option<Vec<u8>> {
    let ua = B64.decode(p256dh).ok()?;
    let auth = B64.decode(auth).ok()?;
    let secret = p256::SecretKey::random(&mut OsRng);
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    encrypt_with(payload, &ua, &auth, &secret, &salt)
}

// ---------------------------------------------------------------------------
// Sending
// ---------------------------------------------------------------------------

struct Sub {
    endpoint: String,
    p256dh: String,
    auth: String,
    muted: Vec<String>,
}

fn subs(app: &App) -> Vec<Sub> {
    app.db.with(|c| {
        let mut st = c.prepare("SELECT endpoint, p256dh, auth, muted FROM push_subs ORDER BY created_at").unwrap();
        st.query_map([], |r| {
            let muted: String = r.get(3)?;
            Ok(Sub { endpoint: r.get(0)?, p256dh: r.get(1)?, auth: r.get(2)?, muted: serde_json::from_str(&muted).unwrap_or_default() })
        })
        .unwrap()
        .flatten()
        .collect()
    })
}

/// Only a push service's https address is accepted. (A test run may allow plain http to a local fake.)
fn endpoint_ok(endpoint: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(endpoint) else { return false };
    if u.scheme() == "https" {
        // Only the real push services: a saved address must never make the server call an inside address.
        let h = u.host_str().unwrap_or("");
        return ["fcm.googleapis.com", "updates.push.services.mozilla.com", "web.push.apple.com"].contains(&h)
            || h.ends_with(".push.apple.com")
            || h.ends_with(".notify.windows.com")
            || h.ends_with(".push.services.mozilla.com");
    }
    std::env::var("MB_PUSH_ALLOW_HTTP").is_ok_and(|v| v == "1") && u.scheme() == "http"
}

/// What happened to one send: Ok(status) or Err(text). 404 and 410 mean the browser dropped the address.
async fn send_one(client: &reqwest::Client, key: &SigningKey, sub: &Sub, payload: &Value, urgent: bool) -> Result<u16, String> {
    let body = encrypt(payload.to_string().as_bytes(), &sub.p256dh, &sub.auth).ok_or("The saved keys of this browser are not valid")?;
    let auth = vapid_header(key, &sub.endpoint).ok_or("The address of this browser is not valid")?;
    let r = client
        .post(&sub.endpoint)
        .header("Authorization", auth)
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("TTL", "86400")
        .header("Urgency", if urgent { "high" } else { "normal" })
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Could not reach the push service ({})", e.without_url()))?;
    Ok(r.status().as_u16())
}

/// Sends `payload` to every browser that has not muted `bot`. Returns (sent, results) for the test button.
async fn send_all(app: &Arc<App>, payload: &Value, bot: Option<&str>, only: Option<&str>) -> Vec<Value> {
    let Some(key) = vapid_key(&app.cfg.data_dir) else { return vec![] };
    let client = match reqwest::Client::builder().timeout(Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).build() {
        Ok(c) => c,
        Err(_) => return vec![],
    };
    let urgent = payload["needs"].as_bool() == Some(true);
    let mut out = vec![];
    for s in subs(app) {
        if only.is_some_and(|o| o != s.endpoint) {
            continue;
        }
        if bot.is_some_and(|b| !b.is_empty() && s.muted.iter().any(|m| m == b)) {
            continue;
        }
        let r = send_one(&client, &key, &s, payload, urgent).await;
        let (ok, status, err) = match &r {
            Ok(st) if (200..300).contains(st) => (true, *st, String::new()),
            Ok(st) => (false, *st, format!("The push service answered {st}")),
            Err(e) => (false, 0, e.clone()),
        };
        app.db.with(|c| {
            if matches!(status, 404 | 410) {
                let _ = c.execute("DELETE FROM push_subs WHERE endpoint = ?", [&s.endpoint]);
            } else if ok {
                let _ = c.execute("UPDATE push_subs SET last_ok = ?, last_error = '' WHERE endpoint = ?", params![now(), s.endpoint]);
            } else {
                let _ = c.execute("UPDATE push_subs SET last_error = ? WHERE endpoint = ?", params![err, s.endpoint]);
            }
        });
        out.push(json!({ "endpoint": s.endpoint, "ok": ok, "status": status, "error": err, "gone": matches!(status, 404 | 410) }));
    }
    out
}

// ---------------------------------------------------------------------------
// Routes
// ---------------------------------------------------------------------------

async fn key(State(app): State<AppState>, Extension(c): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(c)?;
    let k = vapid_key(&app.cfg.data_dir).ok_or_else(|| bad("The server could not make its notification key"))?;
    Ok(Json(json!({ "key": public_key_text(&k) })))
}

fn clean_muted(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str()).filter(|s| s.len() < 80).take(200).map(String::from).collect()).unwrap_or_default()
}

/// Saves (or refreshes) one browser's address and its muted Bots. Body: { subscription, muted: [botId] }.
async fn subscribe(State(app): State<AppState>, Extension(c): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(c)?;
    let sub = &v["subscription"];
    let endpoint = sub["endpoint"].as_str().unwrap_or("");
    let p256dh = sub["keys"]["p256dh"].as_str().unwrap_or("");
    let auth = sub["keys"]["auth"].as_str().unwrap_or("");
    if !endpoint_ok(endpoint) || endpoint.len() > 2000 {
        return Err(bad("That notification address is not valid"));
    }
    let valid = B64.decode(p256dh).ok().and_then(|b| PublicKey::from_sec1_bytes(&b).ok()).is_some() && B64.decode(auth).is_ok_and(|b| b.len() == 16);
    if !valid {
        return Err(bad("The keys of this browser are not valid"));
    }
    let muted = serde_json::to_string(&clean_muted(&v["muted"])).unwrap_or_else(|_| "[]".into());
    app.db.with(|c| {
        c.execute(
            "INSERT INTO push_subs (endpoint, p256dh, auth, muted, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(endpoint) DO UPDATE SET p256dh = ?2, auth = ?3, muted = ?4",
            params![endpoint, p256dh, auth, muted, now()],
        )
        .unwrap();
    });
    Ok(Json(json!({ "ok": true })))
}

async fn unsubscribe(State(app): State<AppState>, Extension(c): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(c)?;
    let endpoint = v["endpoint"].as_str().unwrap_or("");
    app.db.with(|c| c.execute("DELETE FROM push_subs WHERE endpoint = ?", [endpoint]).unwrap());
    Ok(Json(json!({ "ok": true })))
}

/// Does the server know this browser, and did its last send work? Body: { endpoint }.
async fn status(State(app): State<AppState>, Extension(c): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(c)?;
    let endpoint = v["endpoint"].as_str().unwrap_or("");
    let row: Option<(i64, String)> = app.db.with(|c| c.query_row("SELECT last_ok, last_error FROM push_subs WHERE endpoint = ?", [endpoint], |r| Ok((r.get(0)?, r.get(1)?))).ok());
    Ok(Json(match row {
        Some((last_ok, last_error)) => json!({ "saved": true, "lastOk": last_ok, "lastError": last_error }),
        None => json!({ "saved": false }),
    }))
}

/// Sends a real test notification to this browser and says what the push service answered.
async fn test(State(app): State<AppState>, Extension(c): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(c)?;
    let endpoint = v["endpoint"].as_str().unwrap_or("").to_string();
    let payload = json!({ "title": crate::product::PRODUCT, "body": "Notifications work on this device.", "bot": "", "tag": "test", "url": "", "needs": false, "test": true, "at": now() });
    let all = send_all(&app, &payload, None, Some(&endpoint)).await;
    let mine = all.into_iter().find(|r| r["endpoint"] == endpoint.as_str());
    Ok(Json(match mine {
        Some(r) => json!({ "saved": true, "ok": r["ok"], "status": r["status"], "error": r["error"] }),
        None => json!({ "saved": false, "ok": false, "error": "The server does not have this browser saved yet" }),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_published_example_of_the_standard() {
        // RFC 8291, appendix A.
        let d = |s: &str| B64.decode(s).unwrap();
        let as_private = d("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw");
        let secret = p256::SecretKey::from_slice(&as_private).unwrap();
        let ua_public = d("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4");
        let auth = d("BTBZMqHH6r4Tts7J_aSIgg");
        let salt: [u8; 16] = d("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap();
        let body = encrypt_with(b"When I grow up, I want to be a watermelon", &ua_public, &auth, &secret, &salt).unwrap();
        assert_eq!(
            B64.encode(body),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
        );
    }

    #[test]
    fn only_real_push_services_are_accepted() {
        assert!(endpoint_ok("https://fcm.googleapis.com/fcm/send/abc"));
        assert!(endpoint_ok("https://updates.push.services.mozilla.com/wpush/v2/x"));
        assert!(endpoint_ok("https://web.push.apple.com/x"));
        assert!(endpoint_ok("https://wns2-par02p.notify.windows.com/w/?token=x"));
        assert!(!endpoint_ok("https://169.254.169.254/latest"));
        assert!(!endpoint_ok("https://evil.example/x"));
        assert!(!endpoint_ok("http://fcm.googleapis.com/x"));
    }

    #[test]
    fn the_text_is_short_and_plain() {
        let m = json!({ "role": "bot", "text": "See **this** [page](https://x.y/z) now" });
        assert_eq!(body_text(&m), "See this page now");
        let q = json!({ "role": "bot", "text": "x", "question": { "title": "Push to main?", "approval": true } });
        assert_eq!(body_text(&q), "Needs your approval: Push to main?");
    }

    #[test]
    fn the_server_key_is_made_once_and_kept() {
        let dir = std::env::temp_dir().join(format!("mb-vapid-{}", std::process::id()));
        let a = public_key_text(&vapid_key(&dir).unwrap());
        let b = public_key_text(&vapid_key(&dir).unwrap());
        assert_eq!(a, b);
        assert_eq!(B64.decode(&a).unwrap().len(), 65);
        let h = vapid_header(&vapid_key(&dir).unwrap(), "https://fcm.googleapis.com/fcm/send/abc").unwrap();
        assert!(h.starts_with("vapid t=") && h.contains(", k="));
        let _ = std::fs::remove_dir_all(dir);
    }
}

// ---------------------------------------------------------------------------
// The Bot's face as the big picture of a ping
// ---------------------------------------------------------------------------
// The faces are drawn by the web app (web/faces.js). The app draws each Bot's still face to a small PNG
// and saves it here, so a ping can show the real face while the app is closed. The picture is public like
// the app's other icons (the phone fetches it without signing in); it holds only the drawn face.

fn face_path(app: &App, id: &str) -> Option<std::path::PathBuf> {
    (!id.is_empty() && id.len() < 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then(|| app.cfg.data_dir.join("faces").join(format!("{id}.png")))
}

async fn put_face(State(app): State<AppState>, Extension(c): Extension<Caller>, axum::extract::Path(id): axum::extract::Path<String>, body: axum::body::Bytes) -> Result<Json<Value>, ApiError> {
    user_only(c)?;
    let path = face_path(&app, &id).ok_or_else(|| bad("Unknown Bot"))?;
    if app.db.bot(&id).is_none() {
        return Err(bad("Unknown Bot"));
    }
    if body.len() > 96 * 1024 || !body.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        return Err(bad("The face must be a PNG of at most 96 KB"));
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&path, &body).map_err(|_| bad("Could not save the face"))?;
    Ok(Json(json!({ "ok": true })))
}

/// `/icons/face/<Bot id>.png`: the saved face, or the app's own icon when there is none yet.
pub(crate) async fn face_file(State(app): State<AppState>, axum::extract::Path(name): axum::extract::Path<String>) -> axum::response::Response {
    use axum::response::IntoResponse;
    let id = name.strip_suffix(".png").unwrap_or("");
    let bytes = face_path(&app, id).and_then(|p| std::fs::read(p).ok());
    let bytes = bytes.unwrap_or_else(|| include_bytes!("../../../web/icons/icon-192.png").to_vec());
    ([(axum::http::header::CONTENT_TYPE, "image/png"), (axum::http::header::CACHE_CONTROL, "public, max-age=3600")], bytes).into_response()
}
