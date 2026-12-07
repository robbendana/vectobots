//! Shared sign-ins: when one Bot (or the user, on a Bot's screen) signs in to a site,
//! every Bot is signed in. Each Bot still has its own browser and screen, so they can
//! work in parallel; botd copies sign-in cookies between them.
//!
//! - Push: after a Bot's task, and when the user gives a screen back, botd saves that
//!   browser's cookies (`agent-browser state save`) and merges them into one shared file.
//! - Pull: before a Bot's next browser command, and when the user takes control, botd
//!   loads the shared cookies into that browser (`agent-browser state load`) if the
//!   shared file changed since its last pull.
//!
//! Cookies only, no localStorage: loading storage would make the browser visit every
//! site. Signing out of a site in one Bot doesn't sign the others out.
//! The shared file holds session cookies, like a browser profile does. It is owner-only
//! (0600), and the approval rules keep Bots from reading it.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::process::Command;

/// Name of the shared file inside DATA_DIR. Listed in review.rs as a secret path.
pub const FILE: &str = "shared-logins.json";

pub struct SharedLogins {
    file: PathBuf,
    tmp_dir: PathBuf,
    /// When each Bot last loaded the shared file.
    pulled: Mutex<HashMap<String, SystemTime>>,
    write: tokio::sync::Mutex<()>,
}

fn key(c: &Value) -> (String, String, String) {
    let s = |k: &str| c[k].as_str().unwrap_or("").to_string();
    (s("name"), s("domain").trim_start_matches('.').to_string(), s("path"))
}

fn expired(c: &Value, now: f64) -> bool {
    c["expires"].as_f64().is_some_and(|e| e > 0.0 && e < now)
}

/// Merges `newer` cookies into `shared`: same name, domain and path are replaced;
/// expired ones are dropped. Returns the cookie list to save.
pub fn merge(shared: &[Value], newer: &[Value], now: f64) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut at: HashMap<(String, String, String), usize> = HashMap::new();
    for c in shared.iter().chain(newer) {
        if expired(c, now) || c["name"].as_str().is_none() {
            continue;
        }
        match at.get(&key(c)) {
            Some(&i) => out[i] = c.clone(),
            None => {
                at.insert(key(c), out.len());
                out.push(c.clone());
            }
        }
    }
    out
}

fn now_secs() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn cookies_of(path: &Path) -> Vec<Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v["cookies"].as_array().cloned())
        .unwrap_or_default()
}

fn write_private(path: &Path, body: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(body.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(tmp, path)
}

/// Runs one `agent-browser` command for a Bot, with that Bot's screen and profile.
async fn browser(env: &HashMap<String, String>, args: &[&str]) -> Result<String, String> {
    let run = Command::new("agent-browser").args(args).envs(env).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true).output();
    match tokio::time::timeout(Duration::from_secs(30), run).await {
        Ok(Ok(o)) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
        Ok(Ok(o)) => Err(String::from_utf8_lossy(&o.stderr).trim().chars().take(300).collect()),
        Ok(Err(e)) => Err(e.to_string()),
        Err(_) => Err("timed out".into()),
    }
}

impl SharedLogins {
    /// On unless SHARED_LOGINS=off, and only when agent-browser is installed.
    pub fn from_env(data_dir: &Path) -> Option<SharedLogins> {
        if crate::env("SHARED_LOGINS", "on") == "off" || !crate::screen::on_path("agent-browser") {
            return None;
        }
        let tmp_dir = data_dir.join("screens");
        std::fs::create_dir_all(&tmp_dir).ok()?;
        Some(SharedLogins { file: data_dir.join(FILE), tmp_dir, pulled: Mutex::default(), write: Default::default() })
    }

    /// Is this Bot's browser open right now? Pushing must never start a browser.
    async fn open(env: &HashMap<String, String>, session: &str) -> bool {
        browser(env, &["session", "list"]).await.is_ok_and(|out| out.split_whitespace().any(|w| w == session))
    }

    /// Saves this Bot's cookies into the shared file. Skipped when its browser is closed.
    pub async fn push(&self, bot_id: &str, env: &HashMap<String, String>) {
        let session = crate::screen::browser_session(bot_id);
        if !Self::open(env, &session).await {
            return;
        }
        let tmp = self.tmp_dir.join(format!("logins-{bot_id}.json"));
        let saved = browser(env, &["state", "save", &tmp.display().to_string()]).await;
        let newer = cookies_of(&tmp);
        let _ = std::fs::remove_file(&tmp);
        if let Err(e) = saved {
            eprintln!("Shared logins: couldn't read {bot_id}'s browser: {e}");
            return;
        }
        let _guard = self.write.lock().await;
        let merged = merge(&cookies_of(&self.file), &newer, now_secs());
        match write_private(&self.file, &json!({ "cookies": merged, "origins": [] }).to_string()) {
            // Its own cookies are already in its browser: no need to pull them back.
            Ok(()) => {
                self.pulled.lock().unwrap().insert(bot_id.to_string(), SystemTime::now());
            }
            Err(e) => eprintln!("Shared logins: couldn't save: {e}"),
        }
    }

    /// Loads the shared cookies into this Bot's browser, if they changed since its last pull.
    pub async fn pull(&self, bot_id: &str, env: &HashMap<String, String>) {
        let Ok(changed) = std::fs::metadata(&self.file).and_then(|m| m.modified()) else { return };
        if self.pulled.lock().unwrap().get(bot_id).is_some_and(|t| *t >= changed) {
            return;
        }
        let _guard = self.write.lock().await;
        match browser(env, &["state", "load", &self.file.display().to_string()]).await {
            Ok(_) => {
                self.pulled.lock().unwrap().insert(bot_id.to_string(), SystemTime::now());
            }
            Err(e) => eprintln!("Shared logins: couldn't load into {bot_id}'s browser: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_replaces_and_expired_drops() {
        let c = |name: &str, domain: &str, value: &str, expires: f64| json!({ "name": name, "domain": domain, "path": "/", "value": value, "expires": expires });
        let shared = vec![c("SID", ".google.com", "old", -1.0), c("gone", "a.com", "x", 50.0), c("keep", "b.com", "k", 500.0)];
        let newer = vec![c("SID", "google.com", "new", -1.0), c("fresh", "c.com", "f", 500.0)];
        let out = merge(&shared, &newer, 100.0);
        let names: Vec<(&str, &str)> = out.iter().map(|x| (x["name"].as_str().unwrap(), x["value"].as_str().unwrap())).collect();
        assert_eq!(names, vec![("SID", "new"), ("keep", "k"), ("fresh", "f")]);
    }
}
