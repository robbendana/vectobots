//! HMAC signing, SSRF-guarded callback validation, and DNS-pinned outbound delivery for workflow bridges.

use axum::http::HeaderMap;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::time::Duration;

type HmacSha256 = Hmac<Sha256>;

pub(crate) fn hex_bytes(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() != 64 { return None; }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

pub(crate) fn sign_payload(key: &str, ts: i64, nonce: Option<&str>, body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(key.as_bytes()).expect("hmac");
    let prefix = match nonce { Some(n) => format!("{ts}.{n}."), None => format!("{ts}.") };
    mac.update(prefix.as_bytes());
    mac.update(body);
    format!("sha256={}", hex_bytes(&mac.finalize().into_bytes()))
}

pub(crate) fn verify_sig(key: &str, ts: &str, nonce: &str, body: &[u8], header: &str) -> bool {
    let Some(sig) = header.trim().strip_prefix("sha256=").and_then(unhex) else { return false };
    let mut mac = HmacSha256::new_from_slice(key.as_bytes()).expect("hmac");
    mac.update(format!("{ts}.{nonce}.").as_bytes());
    mac.update(body);
    mac.verify_slice(&sig).is_ok()
}

pub(crate) fn hdr<'a>(h: &'a HeaderMap, k: &str) -> &'a str {
    h.get(k).and_then(|v| v.to_str().ok()).unwrap_or("").trim()
}

pub(crate) fn normalize_allowlist(raw: &str) -> String {
    raw.split(',')
        .filter_map(|part| {
            let s = part.trim().trim_start_matches("https://").trim_start_matches("http://");
            let host = s.split(['/', '?', '#']).next().unwrap_or("").split(':').next().unwrap_or("").trim().trim_end_matches('.').to_ascii_lowercase();
            if host.is_empty() { None } else { Some(host) }
        })
        .take(20)
        .collect::<Vec<_>>()
        .join(", ")
}

fn is_test_loopback(u: &url::Url) -> bool {
    cfg!(test) && u.scheme() == "http" && matches!(u.host_str(), Some("127.0.0.1") | Some("[::1]") | Some("localhost"))
}

pub(crate) fn validate_callback_url(raw: &str, allowlist: &str) -> Result<Option<String>, String> {
    let clean = raw.trim();
    if clean.is_empty() { return Ok(None); }
    let u = url::Url::parse(clean).map_err(|_| "Invalid callback URL.".to_string())?;
    let loopback_ok = is_test_loopback(&u);
    if !loopback_ok && u.scheme() != "https" { return Err("Callback URL must use https.".into()); }
    if !loopback_ok && crate::review::is_blocked_url(clean) {
        return Err("Callback URL points to a blocked local or private address.".into());
    }
    let clean_allow = normalize_allowlist(allowlist);
    let allowed: Vec<&str> = clean_allow.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    if !allowed.is_empty() {
        let host = u.host_str().unwrap_or("").trim_end_matches('.').to_ascii_lowercase();
        if !allowed.iter().any(|a| host == *a || host.ends_with(&format!(".{a}"))) {
            return Err("Callback URL host is not in this bridge's allowlist.".into());
        }
    }
    Ok(Some(clean.to_string()))
}

pub(crate) async fn post_signed_webhook(target: &str, allowlist: &str, hmac_key: &str, body: Vec<u8>) -> Result<u16, String> {
    let clean = validate_callback_url(target, allowlist)?.ok_or_else(|| "Destination URL is required.".to_string())?;
    let (_u, bare_host, addr) = crate::plugins::resolve_public(&clean, cfg!(test)).await?;
    let ts = chrono::Utc::now().timestamp();
    let sig = sign_payload(hmac_key, ts, None, &body);
    let mut b = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10));
    if bare_host.parse::<std::net::IpAddr>().is_err() {
        b = b.resolve(&bare_host, addr);
    }
    let client = b.build().map_err(|e| e.to_string())?;
    let resp = client
        .post(&clean)
        .header("Content-Type", "application/json")
        .header("X-SuperBot-Timestamp", ts.to_string())
        .header("X-SuperBot-Signature", sig)
        .body(body)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    Ok(resp.status().as_u16())
}
