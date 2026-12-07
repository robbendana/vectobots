//! Talks to the server: asks for work, runs it, sends back the result. The laptop dials out; nothing listens here.

use crate::config::Config;
use crate::exec::Exec;
use crate::platform::Platform;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Set when the user presses Stop, until the server has confirmed it. Nothing runs while it is set,
/// a typing run in progress stops at the next character, and a poll answer can't undo it.
pub static STOP: AtomicBool = AtomicBool::new(false);

/// Only https, except for this computer itself (tests). The token and every command travel over this address.
pub fn server_ok(addr: &str) -> bool {
    let a = addr.trim().to_lowercase();
    a.starts_with("https://") || a.starts_with("http://127.0.0.1") || a.starts_with("http://localhost") || a.starts_with("http://[::1]")
}

/// What the banner (UI thread) and the work loop share.
#[derive(Default)]
pub struct Shared {
    /// The Bot that is in control right now, for the banner.
    pub active: Mutex<Option<String>>,
    /// The user stopped everything (server side too). Commands are refused until the server says resume.
    pub paused: AtomicBool,
}

fn http() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder().timeout(Duration::from_secs(45)).build().expect("http client")
}

fn url(cfg: &Config, path: &str) -> String {
    format!("{}{}", cfg.server.trim_end_matches('/'), path)
}

pub fn pair(server: &str, code: &str, name: &str) -> Result<String, String> {
    let r = http()
        .post(format!("{}/laptop/helper/pair", server.trim_end_matches('/')))
        .json(&json!({ "code": code, "name": name }))
        .send()
        .map_err(|e| format!("Can't reach the server: {e}"))?;
    let status = r.status();
    let v: Value = r.json().unwrap_or_default();
    if !status.is_success() {
        return Err(v["error"].as_str().unwrap_or("Pairing failed.").to_string());
    }
    v["token"].as_str().map(String::from).ok_or_else(|| "The server sent no token.".into())
}

/// The Stop button and the keyboard shortcut call this. It tells the server first, then hides the banner.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn send_stop(cfg: &Config, shared: &Shared) {
    STOP.store(true, Ordering::SeqCst);
    shared.paused.store(true, Ordering::SeqCst);
    *shared.active.lock().unwrap() = None;
    confirm_stop(cfg);
}

/// Tells the server about a Stop until it says yes. A failed try is retried by the work loop.
fn confirm_stop(cfg: &Config) {
    let ok = http().post(url(cfg, "/laptop/helper/stop")).bearer_auth(&cfg.token).send().is_ok_and(|r| r.status().is_success());
    if ok {
        STOP.store(false, Ordering::SeqCst);
    }
}

/// The work loop. Never returns.
pub fn run(p: &dyn Platform, cfg: &Config, shared: &Arc<Shared>) -> ! {
    let client = http();
    let exec = Exec::new(p, cfg);
    let (w, h) = p.screen_size();
    let mut failures = 0u32;
    loop {
        // A Stop the server hasn't heard yet: say it again before anything else.
        if STOP.load(Ordering::SeqCst) {
            confirm_stop(cfg);
        }
        let r = client.get(url(cfg, &format!("/laptop/helper/poll?wait=20&w={w}&h={h}&v={}", crate::update::current()))).bearer_auth(&cfg.token).timeout(Duration::from_secs(45)).send();
        let v: Value = match r {
            Ok(r) if r.status().is_success() => {
                failures = 0;
                r.json().unwrap_or_default()
            }
            Ok(r) if r.status().as_u16() == 401 => {
                eprintln!("The server doesn't know this helper any more. Pair it again: laptop-helper pair <server> <code>");
                *shared.active.lock().unwrap() = None;
                std::thread::sleep(Duration::from_secs(30));
                continue;
            }
            _ => {
                failures += 1;
                std::thread::sleep(Duration::from_secs((2 * failures as u64).min(30)));
                continue;
            }
        };
        // The server's word counts, but never while our own Stop is unconfirmed.
        let paused = v["paused"].as_bool().unwrap_or(false) || STOP.load(Ordering::SeqCst);
        shared.paused.store(paused, Ordering::SeqCst);
        *shared.active.lock().unwrap() = if paused { None } else { v["active"].as_str().map(String::from) };
        let Some(cmd) = v["cmd"].as_object() else { continue };
        // The banner shows for every action this helper runs, whatever the server says.
        if !paused {
            *shared.active.lock().unwrap() = cmd.get("bot").and_then(Value::as_str).map(String::from).or_else(|| v["active"].as_str().map(String::from));
        }
        let id = cmd.get("id").and_then(Value::as_u64).unwrap_or(0);
        let action = cmd.get("action").and_then(Value::as_str).unwrap_or("");
        let args = cmd.get("args").cloned().unwrap_or_default();
        let result = if shared.paused.load(Ordering::SeqCst) || STOP.load(Ordering::SeqCst) {
            Err("Laptop control is stopped.".to_string())
        } else {
            exec.run(action, &args)
        };
        let body = match result {
            Ok(mut r) => {
                r["id"] = json!(id);
                r["ok"] = json!(true);
                r
            }
            Err(e) => json!({ "id": id, "ok": false, "text": e }),
        };
        let _ = client.post(url(cfg, "/laptop/helper/result")).bearer_auth(&cfg.token).json(&body).send();
    }
}
