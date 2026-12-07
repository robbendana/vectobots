//! A door on this computer that lets a Bot's tools (the video reader, yt-dlp, curl) go out through the owner's saved proxy
//! WITHOUT the Bot ever holding the proxy's password. The password stays in the server: the door adds it on the way out.
//!
//! - Listens only on 127.0.0.1 (default port 3129, `VECTO_PROXY_PORT` changes it). Nothing outside this computer can reach it.
//! - A Bot asks with its own id and token (`VECTO_PROXY` in its runs is `http://<id>:<token>@127.0.0.1:<port>`); anything else is refused.
//! - Only web ports (80, 443), never a private address or a name like localhost.
//! - Counts one paid slot per Bot per 10 minutes, so the daily limit for paid keys applies.
//! - It is not set as the Bot's general proxy: only tools that are told to use `VECTO_PROXY` go through it, so the AI's own calls never do.

use crate::runner::App;
use base64::Engine;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

static PORT: OnceLock<u16> = OnceLock::new();
static SLOTS: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
const HEAD_MAX: usize = 8192;
const WINDOW: Duration = Duration::from_secs(600);

/// `VECTO_PROXY` for one Bot's run: set only while the door is open and the owner has saved a proxy.
pub fn env_for(bot_id: &str, token: &str) -> Option<(String, String)> {
    let port = *PORT.get()?;
    // The door speaks plain HTTP to the proxy company, so it only opens for an http:// proxy (an https:// one would send the login unencrypted to a port that expects encryption).
    super::websearch::proxy_url().filter(|u| u.starts_with("http://"))?;
    Some(("VECTO_PROXY".into(), format!("http://{bot_id}:{token}@127.0.0.1:{port}")))
}

/// Opens the door. A busy port only means the door stays closed (Bots then have no `VECTO_PROXY`).
pub fn start(app: &Arc<App>) {
    let app = app.clone();
    tokio::spawn(async move {
        let want = std::env::var("VECTO_PROXY_PORT").ok().and_then(|p| p.parse::<u16>().ok()).unwrap_or(3129);
        let Ok(l) = TcpListener::bind(("127.0.0.1", want)).await else {
            eprintln!("Proxy door: port {want} is busy, so Bots' tools can't use the saved proxy.");
            return;
        };
        let _ = PORT.set(l.local_addr().map(|a| a.port()).unwrap_or(want));
        let perms = Arc::new(tokio::sync::Semaphore::new(64));
        loop {
            let Ok((c, _)) = l.accept().await else { tokio::time::sleep(Duration::from_millis(100)).await; continue };
            let (app, permit) = (app.clone(), perms.clone().acquire_owned().await);
            tokio::spawn(async move {
                let _p = permit;
                let _ = tokio::time::timeout(Duration::from_secs(3600), serve(app, c)).await;
            });
        }
    });
}

async fn reply(c: &mut TcpStream, code: u16, text: &str) {
    let _ = c.write_all(format!("HTTP/1.1 {code} {text}\r\ncontent-type: text/plain\r\nconnection: close\r\ncontent-length: {}\r\n\r\n{text}", text.len()).as_bytes()).await;
}

struct Upstream {
    host: String,
    port: u16,
    auth: String,
}

fn upstream() -> Option<Upstream> {
    let u = reqwest::Url::parse(&super::websearch::proxy_url()?).ok()?;
    let (user, pass) = (super::files::percent_decode(u.username()), super::files::percent_decode(u.password().unwrap_or("")));
    Some(Upstream { host: u.host_str()?.to_string(), port: u.port_or_known_default()?, auth: base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}")) })
}

/// Splits "host:port" (or "[v6]:port").
fn host_port(t: &str, default: u16) -> Option<(String, u16)> {
    match t.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() => Some((h.trim_matches(['[', ']']).to_ascii_lowercase(), p.parse().ok()?)),
        _ => Some((t.trim_matches(['[', ']']).to_ascii_lowercase(), default)),
    }
}

fn host_ok(h: &str) -> bool {
    let h = h.trim_end_matches('.');
    // Odd spellings of an address (a number, hex, user@host) are refused outright.
    if h.contains('@') || h.contains('%') || (!h.contains(':') && h.split('.').all(|p| !p.is_empty() && (p.chars().all(|c| c.is_ascii_digit()) || p.starts_with("0x")))) && h.parse::<IpAddr>().is_err() {
        return false;
    }
    if h.is_empty() || h == "localhost" || h.ends_with(".localhost") || h.ends_with(".local") || h.ends_with(".internal") {
        return false;
    }
    match h.parse::<IpAddr>() {
        Ok(ip) => super::netwall::is_public(ip),
        Err(_) => true,
    }
}

async fn serve(app: Arc<App>, mut c: TcpStream) {
    let mut buf: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 2048];
    let deadline = Instant::now() + Duration::from_secs(10);
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > HEAD_MAX {
            return reply(&mut c, 400, "That request is too big.").await;
        }
        match tokio::time::timeout(deadline.saturating_duration_since(Instant::now()), c.read(&mut tmp)).await {
            Ok(Ok(n)) if n > 0 => buf.extend_from_slice(&tmp[..n]),
            _ => return,
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let rest = buf[head_end..].to_vec();
    let mut lines = head.split("\r\n");
    let first = lines.next().unwrap_or("").to_string();
    let mut w = first.split_whitespace();
    let (method, target, _version) = (w.next().unwrap_or(""), w.next().unwrap_or(""), w.next().unwrap_or("HTTP/1.1"));
    // Who is asking: the Bot's own id and token.
    let creds = head
        .lines()
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("proxy-authorization")).map(|(_, v)| v.trim().to_string()))
        .and_then(|v| v.strip_prefix("Basic ").map(str::to_string))
        .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b.trim()).ok())
        .and_then(|b| String::from_utf8(b).ok());
    let bot = creds.and_then(|c| c.split_once(':').map(|(i, t)| (i.to_string(), t.to_string()))).filter(|(id, t)| app.db.bot_for_token(t).as_deref() == Some(id.as_str()) || (crate::DEV_BOT_TOKEN.get().is_some_and(|d| crate::same(d.as_bytes(), t.as_bytes())) && app.db.bot(id).is_some()));
    let Some((bot_id, _)) = bot else { return reply(&mut c, 407, "This door is for Bots only.").await };
    let Some(up) = upstream() else { return reply(&mut c, 503, "The owner has not saved a proxy.").await };
    let connect = method.eq_ignore_ascii_case("CONNECT");
    // Only tunnels (CONNECT): that is all yt-dlp and https curl need, and a tunnel is checked once for its one site.
    if !connect {
        return reply(&mut c, 400, "Only secure web addresses can go through here.").await;
    }
    let Some((host, port)) = host_port(target, 443) else { return reply(&mut c, 400, "Say which site and port.").await };
    if first.contains('\n') || first.chars().any(|ch| ch.is_control()) {
        return reply(&mut c, 400, "Bad request.").await;
    }
    if !host_ok(&host) || !matches!(port, 80 | 443) {
        return reply(&mut c, 403, "Blocked: only public sites on the web ports can go through the proxy.").await;
    }
    // One paid slot per Bot per 10 minutes of use.
    let fresh = {
        let mut m = SLOTS.get_or_init(Default::default).lock().unwrap();
        let fresh = m.get(&bot_id).is_none_or(|t| t.elapsed() > WINDOW);
        if fresh {
            m.insert(bot_id.clone(), Instant::now());
        }
        fresh
    };
    if fresh && !super::websearch::reserve_paid(&app, &bot_id, "relay", "proxy") {
        SLOTS.get_or_init(Default::default).lock().unwrap().remove(&bot_id);
        return reply(&mut c, 429, "The daily limit for paid keys is reached.").await;
    }
    let Ok(Ok(mut s)) = tokio::time::timeout(Duration::from_secs(15), TcpStream::connect((up.host.as_str(), up.port))).await else {
        return reply(&mut c, 502, "Could not reach the proxy.").await;
    };
    {
        let req = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\nProxy-Authorization: Basic {}\r\n\r\n", up.auth);
        if s.write_all(req.as_bytes()).await.is_err() {
            return reply(&mut c, 502, "Could not reach the proxy.").await;
        }
        let mut rb: Vec<u8> = Vec::new();
        let end = loop {
            if let Some(i) = rb.windows(4).position(|w| w == b"\r\n\r\n") {
                break i + 4;
            }
            if rb.len() > HEAD_MAX {
                return reply(&mut c, 502, "The proxy answered badly.").await;
            }
            match tokio::time::timeout(Duration::from_secs(20), s.read(&mut tmp)).await {
                Ok(Ok(n)) if n > 0 => rb.extend_from_slice(&tmp[..n]),
                _ => return reply(&mut c, 502, "The proxy did not answer.").await,
            }
        };
        let status = String::from_utf8_lossy(&rb[..end]).lines().next().unwrap_or("").to_string();
        if !status.split_whitespace().nth(1).is_some_and(|c| c == "200") {
            let why = if status.contains("407") { "The proxy refused the saved username or password." } else { "The proxy refused this connection." };
            return reply(&mut c, 502, why).await;
        }
        if c.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.is_err() || (end < rb.len() && c.write_all(&rb[end..]).await.is_err()) {
            return;
        }
        // Bytes the client sent right behind its CONNECT go on to the site.
        if !rest.is_empty() && s.write_all(&rest).await.is_err() {
            return;
        }
    }
    // Bytes are paid by the GB: each Bot has a daily cap through the door, and the tunnel is cut when it is reached.
    let (mut cr, mut cw) = c.split();
    let (mut sr, mut sw) = s.split();
    let up_ = pipe(&mut cr, &mut sw, &bot_id);
    let down = pipe(&mut sr, &mut cw, &bot_id);
    let _ = tokio::select! { r = up_ => r, r = down => r };
}

static USED: OnceLock<Mutex<HashMap<String, (u64, u64)>>> = OnceLock::new();
/// Most bytes one Bot may move through the door in a day (the owner pays by the GB).
const DAILY_CAP: u64 = 300 * 1024 * 1024;

fn add_bytes(bot: &str, n: u64) -> bool {
    let day = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0);
    let mut m = USED.get_or_init(Default::default).lock().unwrap();
    let e = m.entry(bot.to_string()).or_insert((day, 0));
    if e.0 != day {
        *e = (day, 0);
    }
    e.1 += n;
    e.1 <= DAILY_CAP
}

async fn pipe<R: tokio::io::AsyncRead + Unpin, W: tokio::io::AsyncWrite + Unpin>(r: &mut R, w: &mut W, bot: &str) -> std::io::Result<()> {
    let mut b = vec![0u8; 16 * 1024];
    loop {
        let n = r.read(&mut b).await?;
        if n == 0 || !add_bytes(bot, n as u64) {
            let _ = w.shutdown().await;
            return Ok(());
        }
        w.write_all(&b[..n]).await?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_and_ports() {
        assert_eq!(host_port("www.youtube.com:443", 443), Some(("www.youtube.com".into(), 443)));
        assert_eq!(host_port("Example.com", 80), Some(("example.com".into(), 80)));
        assert!(host_ok("www.youtube.com") && host_ok("8.8.8.8"));
        assert!(!host_ok("localhost.") && !host_ok("2130706433") && !host_ok("0x7f.1") && !host_ok("a@127.0.0.1"));
        assert!(!host_ok("localhost") && !host_ok("127.0.0.1") && !host_ok("10.0.0.5") && !host_ok("100.64.1.1") && !host_ok("printer.local"));
    }
}
