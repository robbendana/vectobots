//! Saved logins. They live in agent-browser's own encrypted vault (`agent-browser auth`),
//! shared by all Bots. A Bot signs in with `agent-browser auth login <name>`, which types the
//! user name and password only on that login's site. The server is the only thing that
//! writes to the vault: from the private form in the web app, or from the user's 1Password
//! vault for Bots. Passwords pass through memory and a pipe, never the chat, the database,
//! a command line, or a log.

use serde_json::Value;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// The site part of a URL, e.g. "accounts.example.com".
pub fn host(url: &str) -> String {
    url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or("").split('@').next_back().unwrap_or("").to_string()
}

/// Login names are short slugs: letters, digits, `-`, `_` (agent-browser accepts nothing else, so a dot becomes `-`).
pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(60).collect()
}

/// Login pages must be https (or http on this computer itself).
pub fn valid_url(url: &str) -> bool {
    let h = host(url);
    !h.is_empty()
        && !url.contains(char::is_whitespace)
        && (url.starts_with("https://") || (url.starts_with("http://") && (h.starts_with("localhost") || h.starts_with("127.0.0.1"))))
}

/// Saves a login into the browser vault. The password goes in through stdin.
pub async fn save(name: &str, url: &str, username: &str, password: &str) -> Result<(), String> {
    if slug(name) != name || name.is_empty() {
        return Err("Login names use letters, digits, - and _ only".into());
    }
    if !valid_url(url) {
        return Err("The login page must be an https:// address".into());
    }
    if username.is_empty() || password.is_empty() || username.len() > 300 || password.len() > 1000 || username.contains('\n') {
        return Err("Fill in the user name and the password".into());
    }
    let mut child = Command::new("agent-browser")
        .args(["auth", "save", name, "--url", url, "--username", username, "--password-stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|_| "agent-browser isn't installed on the server".to_string())?;
    let mut stdin = child.stdin.take().ok_or("Couldn't open the vault")?;
    stdin.write_all(password.as_bytes()).await.map_err(|_| "Couldn't write to the vault")?;
    drop(stdin);
    match tokio::time::timeout(Duration::from_secs(30), child.wait()).await {
        Ok(Ok(s)) if s.success() => Ok(()),
        Ok(_) => Err("The vault refused to save this login".into()),
        Err(_) => Err("Saving the login timed out".into()),
    }
}

/// The name for a login the user (or a Bot for them) saves. `vl-` is kept for the server's own throwaway copies,
/// which the start-up sweep removes, so a user's login never starts with it.
pub fn user_slug(s: &str) -> String {
    let n = slug(s);
    if n.starts_with("vl-") { format!("my-{n}") } else { n }
}

/// Opens the login page in the Bot's own browser and returns the address it really landed on (after any redirect).
pub async fn open_page(url: &str, env: &std::collections::HashMap<String, String>) -> Result<String, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("That login page isn't a web address".into());
    }
    let run = Command::new("agent-browser").args(["open", url]).envs(env).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).status();
    match tokio::time::timeout(Duration::from_secs(60), run).await {
        Ok(Ok(st)) if st.success() => {}
        Ok(Ok(_)) => return Err("The login page didn't open".into()),
        Ok(Err(_)) => return Err("agent-browser isn't installed on the server".into()),
        Err(_) => return Err("The login page took too long to open".into()),
    }
    let got = Command::new("agent-browser").args(["get", "url"]).envs(env).stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).output();
    match tokio::time::timeout(Duration::from_secs(20), got).await {
        Ok(Ok(o)) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()),
        _ => Err("Couldn't read which page the browser is on".into()),
    }
}

/// Signs in with a saved login in the Bot's own browser (`env` points at its screen and profile). The page is already
/// open: `--no-navigate` makes the tool refuse when the page isn't the login's own site, so the password is never typed elsewhere.
pub async fn sign_in(name: &str, env: &std::collections::HashMap<String, String>) -> Result<(), String> {
    if slug(name) != name || name.is_empty() {
        return Err("That isn't a saved login name".into());
    }
    let run = Command::new("agent-browser").args(["auth", "login", name, "--no-navigate"]).envs(env).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped()).kill_on_drop(true).output();
    match tokio::time::timeout(Duration::from_secs(60), run).await {
        Ok(Ok(o)) if o.status.success() => Ok(()),
        Ok(Ok(o)) => Err(format!("The sign-in didn't work: {}", String::from_utf8_lossy(&o.stderr).trim().chars().take(200).collect::<String>())),
        Ok(Err(_)) => Err("agent-browser isn't installed on the server".into()),
        Err(_) => Err("The sign-in took too long".into()),
    }
}

/// Before the server types: when the browser brings this page back from its cache (back, forward), the page empties its
/// password fields. Nothing runs when the page is left, so a site that sends the sign-in then still gets the full password.
pub async fn arm_clear(env: &std::collections::HashMap<String, String>) {
    let js = "addEventListener('pageshow',function(e){if(e.persisted){document.querySelectorAll('input[type=password]').forEach(function(x){x.value=''})}},true);";
    let a = Command::new("agent-browser").args(["eval", js]).envs(env).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).status();
    let _ = tokio::time::timeout(Duration::from_secs(15), a).await;
}

/// After the server typed a login: empties every password field on the page and clears the browser's request log,
/// so a Bot that runs its own commands afterwards cannot read the password back from the page or from the log
/// (`get value`, `network request`). The sign-in has already been sent. Best effort: a failure here changes nothing.
pub async fn clear_traces(env: &std::collections::HashMap<String, String>) {
    let js = "document.querySelectorAll('input[type=password]').forEach(function(e){e.value=''});";
    let a = Command::new("agent-browser").args(["eval", js]).envs(env).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).status();
    let _ = tokio::time::timeout(Duration::from_secs(15), a).await;
    let b = Command::new("agent-browser").args(["network", "requests", "--clear"]).envs(env).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).status();
    let _ = tokio::time::timeout(Duration::from_secs(15), b).await;
}

/// Removes a login's copy from the browser vault, if there is one. Tries a few times and checks that it is gone.
pub async fn forget(name: &str) {
    if slug(name) != name || name.is_empty() {
        return;
    }
    for _ in 0..3 {
        let child = Command::new("agent-browser").args(["auth", "delete", name]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).spawn();
        if let Ok(mut c) = child {
            let _ = tokio::time::timeout(Duration::from_secs(20), c.wait()).await;
        } else {
            return;
        }
        let left = Command::new("agent-browser").args(["auth", "list"]).stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).output();
        match tokio::time::timeout(Duration::from_secs(20), left).await {
            Ok(Ok(o)) if !String::from_utf8_lossy(&o.stdout).lines().any(|l| l.split_whitespace().next() == Some(name)) => return,
            _ => {}
        }
    }
}

/// Removes every throwaway copy (`vl-...`) a stopped server left behind. Runs once when the server starts.
pub async fn sweep() {
    let Ok(Ok(o)) = tokio::time::timeout(Duration::from_secs(20), Command::new("agent-browser").args(["auth", "list"]).stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true).output()).await else { return };
    for name in String::from_utf8_lossy(&o.stdout).lines().filter_map(|l| l.split_whitespace().next()).filter(|n| n.starts_with("vl-")).map(String::from).collect::<Vec<_>>() {
        forget(&name).await;
    }
}

/// Copies one login from the user's 1Password vault for Bots into the browser vault.
/// The service account token is a systemd credential (`onepassword_token`) that only the
/// server reads; it is handed to `op` alone and never to a Bot. Returns the login's name.
pub async fn from_1password(item: &str) -> Result<(String, String), String> {
    let item = item.trim();
    if item.is_empty() || item.len() > 200 || item.starts_with('-') {
        return Err("Give the 1Password item's name".into());
    }
    let token = std::env::var("CREDENTIALS_DIRECTORY")
        .ok()
        .and_then(|d| std::fs::read_to_string(std::path::Path::new(&d).join("onepassword_token")).ok())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .ok_or("1Password isn't set up on this server yet")?;
    let vault = crate::env("OP_VAULT", "PersonalBots");
    let out = Command::new("op")
        .args(["item", "get", item, "--vault", &vault, "--format", "json", "--reveal"])
        .env("OP_SERVICE_ACCOUNT_TOKEN", token)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_secs(30), out)
        .await
        .map_err(|_| "1Password didn't answer in time".to_string())?
        .map_err(|_| "The 1Password CLI (op) isn't installed on the server".to_string())?;
    if !out.status.success() {
        return Err(format!("No item named \"{item}\" in the 1Password vault \"{vault}\""));
    }
    let v: Value = serde_json::from_slice(&out.stdout).map_err(|_| "1Password gave an unreadable answer".to_string())?;
    let (username, password, url) = parse_op_item(&v).ok_or("That 1Password item needs a user name, a password and a website")?;
    let name = user_slug(v["title"].as_str().unwrap_or(item));
    save(&name, &url, &username, &password).await?;
    Ok((name, url))
}

/// User name, password, and website from `op item get --format json`.
fn parse_op_item(v: &Value) -> Option<(String, String, String)> {
    let fields = v["fields"].as_array()?;
    let field = |purpose: &str| {
        fields.iter().find(|f| f["purpose"] == purpose).and_then(|f| f["value"].as_str()).map(String::from).filter(|s| !s.is_empty())
    };
    let urls = v["urls"].as_array()?;
    let url = urls.iter().find(|u| u["primary"] == true).or(urls.first()).and_then(|u| u["href"].as_str())?;
    let url = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    Some((field("USERNAME")?, field("PASSWORD")?, url))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_and_urls() {
        assert_eq!(slug("My Bank (personal)"), "my-bank-personal");
        assert_eq!(slug("accounts.google.com"), "accounts-google-com");
        assert_eq!(host("https://user@accounts.example.com/login?x=1"), "accounts.example.com");
        assert!(valid_url("https://example.com/login"));
        assert!(!valid_url("http://example.com/login"));
        assert!(!valid_url("javascript:alert(1)"));
    }

    #[test]
    fn reads_a_1password_item() {
        let v = json!({ "title": "LinkedIn", "fields": [
            { "purpose": "USERNAME", "value": "rob@example.com" },
            { "purpose": "PASSWORD", "value": "s3cret" },
            { "label": "notes", "value": "x" }
        ], "urls": [{ "primary": true, "href": "www.linkedin.com/login" }] });
        assert_eq!(parse_op_item(&v), Some(("rob@example.com".into(), "s3cret".into(), "https://www.linkedin.com/login".into())));
        assert_eq!(parse_op_item(&json!({ "fields": [], "urls": [] })), None);
    }
}
