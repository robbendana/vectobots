//! Guided plan sign-in: the owner signs a Claude or ChatGPT plan in from the app,
//! with no terminal. The login command runs in a pseudo-terminal (via `script`);
//! the app shows the link, takes the pasted code, and polls until it works.

use std::sync::{Mutex, OnceLock};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};

struct Session {
    harness: String,
    child: Child,
    stdin: ChildStdin,
    /// When the credentials file was last changed before this login began.
    baseline: Option<std::time::SystemTime>,
    started: std::time::Instant,
    last: std::sync::Arc<Mutex<String>>,
}

const DEADLINE: std::time::Duration = std::time::Duration::from_secs(15 * 60);

static CUR: OnceLock<tokio::sync::Mutex<Option<Session>>> = OnceLock::new();
fn cur() -> &'static tokio::sync::Mutex<Option<Session>> {
    CUR.get_or_init(|| tokio::sync::Mutex::new(None))
}

fn home() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME").map(Into::into)
}

fn cred_file(harness: &str) -> Option<std::path::PathBuf> {
    match harness {
        "claude" => {
            let dir = std::env::var_os("CLAUDE_CONFIG_DIR").map(std::path::PathBuf::from).or_else(|| home().map(|h| h.join(".claude")))?;
            Some(dir.join(".credentials.json"))
        }
        "codex" => {
            let dir = std::env::var_os("CODEX_HOME").map(std::path::PathBuf::from).or_else(|| home().map(|h| h.join(".codex")))?;
            Some(dir.join("auth.json"))
        }
        _ => None,
    }
}

fn mtime(harness: &str) -> Option<std::time::SystemTime> {
    std::fs::metadata(cred_file(harness)?).ok()?.modified().ok()
}

/// True when the plan account for this harness is signed in on the server.
pub fn signed_in(harness: &str) -> bool {
    if std::env::var_os("BOTD_ASSUME_SIGNED_IN").is_some() {
        return true; // dev servers run a fake Claude Code and have no real sign-in
    }
    if harness == "claude" && std::env::var("CLAUDE_CODE_OAUTH_TOKEN").is_ok_and(|v| !v.trim().is_empty()) {
        return true;
    }
    let Some(f) = cred_file(harness) else { return true };
    let Ok(text) = std::fs::read_to_string(f) else { return false };
    match harness {
        "claude" => text.contains("claudeAiOauth"),
        "codex" => text.contains("tokens") || text.contains("OPENAI_API_KEY"),
        _ => true,
    }
}

fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            match it.peek() {
                Some('[') => {
                    it.next();
                    for d in it.by_ref() {
                        if d.is_ascii_alphabetic() {
                            break;
                        }
                    }
                }
                Some(']') => {
                    it.next();
                    // OSC: ends at BEL or ESC \
                    while let Some(d) = it.next() {
                        if d == '\u{7}' {
                            break;
                        }
                        if d == '\u{1b}' {
                            it.next();
                            break;
                        }
                    }
                }
                _ => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn find_url(line: &str) -> Option<String> {
    let i = line.find("https://")?;
    let u: String = line[i..].chars().take_while(|c| !c.is_whitespace() && *c != '\u{7}').collect();
    Some(u)
}

fn find_device_code(line: &str) -> Option<String> {
    // Codex prints a code like ABCD-EFGH on its own line.
    let t = line.trim();
    let ok = t.len() >= 7 && t.len() <= 12 && t.contains('-') && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && t.chars().any(|c| c.is_ascii_uppercase());
    ok.then(|| t.to_string())
}

/// Starts (or restarts) a sign-in. Returns the link the owner opens.
pub async fn start(harness: &str) -> Result<serde_json::Value, String> {
    let cmd = match harness {
        "claude" => "claude auth login",
        "codex" => "codex login --device-auth",
        _ => return Err("This AI doesn't use a plan sign-in.".into()),
    };
    if !crate::adapters::installed().contains(&harness) {
        return Err(format!("{} isn't installed on the server.", crate::providers::harness_name(harness)));
    }
    let mut g = cur().lock().await;
    if let Some(mut old) = g.take() {
        kill_group(&mut old.child).await;
    }
    let mut child = Command::new("script")
        .args(["-qfec", &format!("stty cols 4000 2>/dev/null; {cmd}"), "/dev/null"])
        .process_group(0)
        .env_remove("CREDENTIALS_DIRECTORY")
        .env_remove("AUTH_PASSWORD")
        .env_remove("OP_SERVICE_ACCOUNT_TOKEN")
        .env_remove("SLACK_BOT_TOKEN")
        .env_remove("SLACK_APP_TOKEN")
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("ANTHROPIC_AUTH_TOKEN")
        .env_remove("ANTHROPIC_BASE_URL")
        .env_remove("OPENAI_API_KEY")
        .env_remove("CODEX_API_KEY")
        .env_remove("OPENROUTER_API_KEY")
        .env_remove("DEEPSEEK_API_KEY")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Couldn't start the sign-in: {e}"))?;
    let stdin = child.stdin.take().ok_or("Couldn't start the sign-in.")?;
    let out = child.stdout.take().ok_or("Couldn't start the sign-in.")?;
    let url = std::sync::Arc::new(Mutex::new(None));
    let dev = std::sync::Arc::new(Mutex::new(None));
    let last = std::sync::Arc::new(Mutex::new(String::new()));
    let (u2, d2, l2) = (url.clone(), dev.clone(), last.clone());
    tokio::spawn(async move {
        let mut lines = BufReader::new(out).split(b'\n');
        while let Ok(Some(raw)) = lines.next_segment().await {
            let line = strip_ansi(&String::from_utf8_lossy(&raw));
            if let Some(u) = find_url(&line) {
                let mut g = u2.lock().unwrap();
                let ok = ["https://claude.com/", "https://claude.ai/", "https://console.anthropic.com/", "https://auth.openai.com/", "https://platform.claude.com/"].iter().any(|h| u.starts_with(h));
                if g.is_none() && ok {
                    *g = Some(u);
                }
            }
            if let Some(c) = find_device_code(&line) {
                let mut g = d2.lock().unwrap();
                if g.is_none() {
                    *g = Some(c);
                }
            }
            let t = line.trim();
            if !t.is_empty() && !t.starts_with("https://") {
                *l2.lock().unwrap() = t.chars().take(200).collect();
            }
        }
    });
    let s = Session { harness: harness.into(), child, stdin, baseline: mtime(harness), started: std::time::Instant::now(), last };
    *g = Some(s);
    drop(g);
    for _ in 0..40 {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        let u = url.lock().unwrap().clone();
        let code = dev.lock().unwrap().clone();
        if let Some(u) = u.filter(|_| harness == "claude" || code.is_some()) {
            return Ok(serde_json::json!({ "url": u, "deviceCode": code, "needsCode": harness == "claude" }));
        }
    }
    if let Some(mut old) = cur().lock().await.take() {
        kill_group(&mut old.child).await;
    }
    Err("The sign-in link didn't appear. Try again.".into())
}

/// Passes the pasted code to the waiting login.
pub async fn code(harness: &str, code: &str) -> Result<(), String> {
    let code: String = code.trim().chars().filter(|c| !c.is_control()).collect();
    if code.len() < 8 || code.len() > 400 {
        return Err("That code doesn't look right. Copy the whole code from the page.".into());
    }
    let mut g = cur().lock().await;
    let s = g.as_mut().filter(|s| s.harness == harness).ok_or("No sign-in is waiting. Start again.")?;
    s.stdin.write_all(format!("{code}\r").as_bytes()).await.map_err(|_| "The sign-in ended. Start again.".to_string())?;
    let _ = s.stdin.flush().await;
    Ok(())
}

/// Poll: {status: "waiting" | "done" | "ended", note}. "done" only when the sign-in file changed after this login began.
pub async fn status(harness: &str) -> serde_json::Value {
    let mut g = cur().lock().await;
    let Some(s) = g.as_mut().filter(|s| s.harness == harness) else {
        return serde_json::json!({ "status": if signed_in(harness) { "done" } else { "ended" } });
    };
    let changed = mtime(harness).is_some_and(|m| s.baseline.is_none_or(|b| m > b)) && signed_in(harness);
    if changed {
        let mut s = g.take().unwrap();
        drop(g);
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), s.child.wait()).await;
        kill_group(&mut s.child).await;
        return serde_json::json!({ "status": "done" });
    }
    if s.started.elapsed() > DEADLINE {
        let mut s = g.take().unwrap();
        kill_group(&mut s.child).await;
        return serde_json::json!({ "status": "ended", "note": "The sign-in timed out." });
    }
    let note = s.last.lock().unwrap().clone();
    match s.child.try_wait() {
        Ok(Some(_)) => {
            *g = None;
            serde_json::json!({ "status": "ended", "note": note })
        }
        _ => serde_json::json!({ "status": "waiting", "note": note }),
    }
}

/// Stops a waiting login (Back or Close in the app).
pub async fn cancel(harness: &str) {
    let mut g = cur().lock().await;
    if g.as_ref().is_some_and(|s| s.harness == harness) {
        if let Some(mut s) = g.take() {
            kill_group(&mut s.child).await;
        }
    }
}

async fn kill_group(child: &mut Child) {
    if let Some(pid) = child.id() {
        // negative pid = the whole process group (script and the CLI it runs)
        let _ = Command::new("kill").args(["-TERM", &format!("-{pid}")]).status().await;
    }
    let _ = child.kill().await;
}
