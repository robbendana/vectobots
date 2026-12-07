//! GitHub sign-in for VectoCode: a VectoBots GitHub App, a repo picker, and one workspace per project.
//!
//! - One-time setup (the owner's hands): the server hands the browser a GitHub App *manifest*; GitHub shows
//!   one "Create" button and sends the App's id, key and secrets back here. No copy and paste.
//! - Sign in: the owner signs in with GitHub and chooses all repos or some (the App install page). Refresh lists
//!   what is newly allowed. "Choose more on GitHub" is a plain link.
//! - Every secret (App key, client secret, the owner's token) is sealed with the Vault key (`vault_key`
//!   credential) in its own file, `github.sqlite`. No route, log, message or phone screen shows one, and Bots are
//!   kept from the file by the review rules. LIMIT, today: Bots share the server's Linux user, so a Bot that goes
//!   looking could still read the Vault key, or the git process's settings while it runs. Until each Bot runs as
//!   its own Linux user this is a guardrail, not a wall: choose "Only select repositories" on GitHub and protect
//!   `main` on repos that matter.
//! - Cloning and pushing use a short-lived installation token limited to one repo. It is handed to the `git`
//!   process only (an environment setting, never the command line, never saved in the clone's config).
//! - Each project has its own folder under `<data>/code/<id>/repo`. GitHub stays the source of truth: a push goes
//!   to a branch, never to the default branch, and only the owner can ask for it.
//!
//! Routes under /api (owner only): `GET /github/status`, `POST /github/setup`, `POST /github/sign-in`,
//! `POST /github/refresh`, `GET /github/repos`, `POST /github/disconnect`, `GET|POST /code/projects`,
//! `DELETE /code/projects/{id}`, `POST /code/projects/{id}/push`. GitHub sends the browser back to
//! `GET /github/created` and `GET /github/callback` (behind the owner's login cookie).

use super::{activity, user_only, AppState, Caller, Feature};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct F;

const FILE: &str = "github.sqlite";
const STATE_LIFE_MS: i64 = 15 * 60 * 1000;
const MAX_PAGES: u32 = 10;

type Res<T = Json<Value>> = Result<T, ApiError>;

impl Feature for F {
    fn name(&self) -> &'static str {
        "github"
    }
    /// A copy cut off by a restart is not still copying: say so, so the screen offers Try again.
    fn on_start(&self, app: &Arc<App>) {
        let _ = with_store(app, |c| c.execute("UPDATE projects SET status = 'failed', error = 'The server restarted while copying' WHERE status = 'copying'", []));
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/github/status", get(status))
            .route("/github/setup", post(setup))
            .route("/github/created", get(created))
            .route("/github/sign-in", post(sign_in))
            .route("/github/callback", get(callback))
            .route("/github/refresh", post(refresh))
            .route("/github/repos", get(repos))
            .route("/github/disconnect", post(disconnect))
            .route("/code/projects", get(projects).post(add_project))
            .route("/code/projects/{id}", axum::routing::delete(remove_project))
            .route("/code/projects/{id}/push", post(push_project))
            .route("/code/projects/{id}/retry", post(retry_project))
    }
}

// ---------------------------------------------------------------- Where GitHub lives (a test can point these elsewhere)

fn web_base() -> String {
    std::env::var("GITHUB_WEB_URL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "https://github.com".into()).trim_end_matches('/').to_string()
}
/// Where `git` copies from and pushes to: GitHub's own address unless a test says otherwise.
fn git_base() -> String {
    std::env::var("GITHUB_GIT_URL").ok().filter(|s| !s.is_empty()).map(|s| s.trim_end_matches('/').to_string()).unwrap_or_else(web_base)
}
fn api_base() -> String {
    std::env::var("GITHUB_API_URL").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "https://api.github.com".into()).trim_end_matches('/').to_string()
}

// ---------------------------------------------------------------- Small helpers

fn enc(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

fn hex(n: usize) -> String {
    crate::random_bytes(n).iter().map(|b| format!("{b:02x}")).collect()
}

/// `owner/name`: letters, digits, `-`, `_`, `.` only, so it can never reach a path or a command as anything else.
pub fn valid_repo(s: &str) -> bool {
    let mut parts = s.split('/');
    let ok = |p: &str| !p.is_empty() && p.len() <= 100 && p != "." && p != ".." && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None) if ok(a) && ok(b))
}

/// A branch the Bots may push: no leading `-` or `/`, no `..`, no spaces or odd marks.
pub fn valid_branch(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with(['-', '/', '.'])
        && !s.ends_with(['/', '.'])
        && !s.contains("..")
        && !s.contains("//")
        && !s.ends_with(".lock")
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
}

fn origin(v: &Value) -> Result<String, ApiError> {
    if let Ok(u) = std::env::var("PUBLIC_URL") {
        if !u.is_empty() {
            return Ok(u.trim_end_matches('/').to_string());
        }
    }
    let o = v["origin"].as_str().unwrap_or("").trim_end_matches('/');
    let ok = (o.starts_with("https://") || o.starts_with("http://localhost") || o.starts_with("http://127.0.0.1")) && !o.contains(char::is_whitespace) && !o.split("://").nth(1).unwrap_or("").contains('/');
    if ok { Ok(o.to_string()) } else { Err(bad("Open the app at its https address to connect GitHub")) }
}

// ---------------------------------------------------------------- The App's key: a signed pass for GitHub (RS256)

/// The short pass (10 minutes) that proves we are the App. `pem` is the key GitHub gave (PKCS#1 or PKCS#8).
pub fn app_jwt(pem: &str, app_id: &str, now_secs: i64) -> Result<String, String> {
    let key = rsa::RsaPrivateKey::from_pkcs1_pem(pem).or_else(|_| rsa::RsaPrivateKey::from_pkcs8_pem(pem)).map_err(|_| "The App key could not be read".to_string())?;
    let head = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
    let claims = URL_SAFE_NO_PAD.encode(json!({ "iat": now_secs - 60, "exp": now_secs + 9 * 60, "iss": app_id }).to_string());
    let msg = format!("{head}.{claims}");
    let signer = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(key);
    let sig = signer.sign(msg.as_bytes());
    Ok(format!("{msg}.{}", URL_SAFE_NO_PAD.encode(sig.to_bytes())))
}

/// What GitHub is shown when the owner creates the App. Webhooks are off: this server only calls out.
pub fn manifest(origin: &str, suffix: &str) -> Value {
    json!({
        "name": format!("VectoBots Code {suffix}"),
        "url": origin,
        "hook_attributes": { "url": format!("{origin}/api/github/hook"), "active": false },
        "redirect_url": format!("{origin}/api/github/created"),
        "callback_urls": [format!("{origin}/api/github/callback")],
        "request_oauth_on_install": true,
        "public": false,
        "default_permissions": { "administration": "write", "contents": "write", "metadata": "read", "pull_requests": "write" },
        "default_events": []
    })
}

// ---------------------------------------------------------------- The store: one file, secrets sealed with the Vault key

static STORE: std::sync::LazyLock<crate::sqlite_pool::PoolRegistry> =
    std::sync::LazyLock::new(crate::sqlite_pool::PoolRegistry::new);

fn init_db(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS meta (k TEXT PRIMARY KEY, v BLOB NOT NULL);
         CREATE TABLE IF NOT EXISTS repos (
           full_name TEXT PRIMARY KEY, id INTEGER NOT NULL, private INTEGER NOT NULL DEFAULT 0,
           default_branch TEXT NOT NULL DEFAULT 'main', pushed_at TEXT NOT NULL DEFAULT '',
           installation_id INTEGER NOT NULL, seen INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS work_sent (repo TEXT NOT NULL, branch TEXT NOT NULL, sha TEXT NOT NULL, PRIMARY KEY (repo, branch));
         CREATE TABLE IF NOT EXISTS pending_links (vc_id TEXT PRIMARY KEY, full_name TEXT NOT NULL, login TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS projects (
           id TEXT PRIMARY KEY, name TEXT NOT NULL, repo TEXT NOT NULL, branch TEXT NOT NULL,
           status TEXT NOT NULL, error TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL
         );",
    )?;
    Ok(())
}

fn store_pool(app: &App) -> Result<std::sync::Arc<crate::sqlite_pool::WalPool>, ApiError> {
    let path = app.cfg.data_dir.join(FILE);
    STORE
        .get_or_open(&path, crate::sqlite_pool::DEFAULT_READERS, true, init_db)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "GitHub details could not be opened".into()))
}

fn with_store<T>(app: &App, f: impl FnOnce(&Connection) -> T) -> Result<T, ApiError> {
    Ok(store_pool(app)?.write(f))
}

fn with_store_read<T>(app: &App, f: impl FnOnce(&Connection) -> T) -> Result<T, ApiError> {
    Ok(store_pool(app)?.read(f))
}

fn key() -> Res<[u8; 32]> {
    super::passwords::load_key().ok_or_else(|| ApiError(StatusCode::CONFLICT, "The Vault key is not set up on this server yet.".into()))
}

fn put_meta(c: &Connection, k: &[u8; 32], name: &str, v: &Value) -> bool {
    let blob = super::passwords::seal(k, &format!("github:{name}"), v.to_string().as_bytes());
    c.execute("INSERT OR REPLACE INTO meta (k, v) VALUES (?, ?)", params![name, blob]).is_ok()
}

fn get_meta(c: &Connection, k: &[u8; 32], name: &str) -> Option<Value> {
    let blob: Vec<u8> = c.query_row("SELECT v FROM meta WHERE k = ?", [name], |r| r.get(0)).optional().ok()??;
    serde_json::from_slice(&super::passwords::open(k, &format!("github:{name}"), &blob)?).ok()
}

fn app_info(app: &App) -> Res<Option<Value>> {
    let k = key()?;
    with_store_read(app, |c| get_meta(c, &k, "app"))
}

fn user_info(app: &App) -> Res<Option<Value>> {
    let k = key()?;
    with_store_read(app, |c| get_meta(c, &k, "user"))
}

// ---------------------------------------------------------------- Who the app's commits are by

/// Letters, digits and dashes only (a GitHub login); anything else gives None.
fn clean_login(s: &str) -> Option<String> {
    let l: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(39).collect();
    (!l.is_empty() && l == s).then_some(l)
}

/// Digits only (GitHub's numeric id); anything else gives None.
fn clean_id(v: &Value) -> Option<String> {
    let s = v.as_u64().map(|n| n.to_string()).or_else(|| v.as_str().map(String::from))?;
    (!s.is_empty() && s.len() <= 20 && s.bytes().all(|b| b.is_ascii_digit())).then_some(s)
}

/// The name and email a commit gets: the login, and `<id>+<login>@users.noreply.github.com` (without the id when it is not known).
fn identity_of(login: &str, id: Option<&str>) -> Option<(String, String)> {
    let login = clean_login(login)?;
    let email = match id.and_then(|i| clean_id(&json!(i))) {
        Some(i) => format!("{i}+{login}@users.noreply.github.com"),
        None => format!("{login}@users.noreply.github.com"),
    };
    Some((login, email))
}

static ID_TRIED: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// The owner's GitHub identity for commits, or None when they are not signed in. Someone signed in before the id was kept gets it once
/// from GitHub (tried at most every ten minutes); when that fails the email is `<login>@users.noreply.github.com`. Take no lock before calling this.
pub(crate) async fn commit_identity(app: &App) -> Option<(String, String)> {
    let user = user_info(app).ok().flatten()?;
    let login = clean_login(user["login"].as_str()?)?;
    let mut id = clean_id(&user["id"]);
    let now = crate::db::now();
    if id.is_none() && now - ID_TRIED.load(std::sync::atomic::Ordering::Relaxed) > 600_000 {
        ID_TRIED.store(now, std::sync::atomic::Ordering::Relaxed);
        // Only the `/user` call gets 5 seconds (a save is never held up long for a name). A token that has run out is NOT
        // refreshed here: a refresh cut in half would lose the single-use refresh token. It is tried again in ten minutes.
        let expired = user["expires_at"].as_i64().is_some_and(|t| t <= now);
        let token = user["access_token"].as_str().filter(|t| !t.is_empty() && !expired).map(String::from);
        let asked = match token {
            Some(t) => tokio::time::timeout(std::time::Duration::from_secs(5), call(reqwest::Method::GET, &format!("{}/user", api_base()), Some(&t), None))
                .await
                .ok()
                .and_then(|r| r.ok()),
            None => None,
        };
        if let (Some(me), Ok(k)) = (asked, key()) {
            if me["login"].as_str() == Some(login.as_str()) {
                id = clean_id(&me["id"]);
                if let Some(i) = id.as_ref().and_then(|i| i.parse::<u64>().ok()) {
                    // Read, check the login and write in ONE store call: a token row that was renewed a moment ago is never
                    // written over with old tokens, and a sign-out in between is not undone. Only the id field is written.
                    let _ = with_store(app, |c| {
                        if let Some(mut u) = get_meta(c, &k, "user") {
                            if u["login"].as_str() == Some(login.as_str()) {
                                u["id"] = json!(i);
                                put_meta(c, &k, "user", &u);
                            }
                        }
                    });
                }
            }
        }
    }
    identity_of(&login, id.as_deref())
}

// ---------------------------------------------------------------- Short-lived "state" words for the round trips to GitHub

static STATES: Mutex<Vec<(String, String, i64)>> = Mutex::new(Vec::new());

fn new_state(kind: &str) -> String {
    let s = hex(16);
    let now = crate::db::now();
    let mut g = STATES.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(_, _, until)| *until > now);
    g.push((s.clone(), kind.to_string(), now + STATE_LIFE_MS));
    s
}

/// True once, only for a word we gave out for this kind of trip.
fn take_state(kind: &str, s: &str) -> bool {
    let now = crate::db::now();
    let mut g = STATES.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(_, _, until)| *until > now);
    match g.iter().position(|(w, k, _)| k == kind && crate::same(w.as_bytes(), s.as_bytes())) {
        Some(i) => {
            g.remove(i);
            true
        }
        None => false,
    }
}

// ---------------------------------------------------------------- Talking to GitHub

fn client() -> reqwest::Client {
    reqwest::Client::builder().user_agent("VectoBots").timeout(Duration::from_secs(30)).build().unwrap_or_default()
}

/// One call. `bearer` is a token; the body, if any, is JSON. A failure says GitHub's own words, never a token.
async fn call(method: reqwest::Method, url: &str, bearer: Option<&str>, body: Option<Value>) -> Result<Value, String> {
    let mut r = client().request(method, url).header("Accept", "application/vnd.github+json").header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(t) = bearer {
        r = r.bearer_auth(t);
    }
    if let Some(b) = body {
        r = r.json(&b);
    }
    let resp = r.send().await.map_err(|_| "Could not reach GitHub. Try again in a moment.".to_string())?;
    let status = resp.status();
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        Ok(v)
    } else {
        let why = v["message"].as_str().unwrap_or("GitHub said no");
        // GitHub often keeps the real reason in errors[0].message ("name already exists on this account").
        let more = v["errors"][0]["message"].as_str().filter(|m| !m.is_empty()).map(|m| format!(" ({m})")).unwrap_or_default();
        Err(format!("GitHub said: {}", format!("{why}{more}").chars().take(200).collect::<String>()))
    }
}

/// The login-page side: exchanging a code or a refresh token. GitHub answers 200 even for a refusal.
async fn oauth_token(form: &[(&str, &str)]) -> Result<Value, String> {
    let resp = client().post(format!("{}/login/oauth/access_token", web_base())).header("Accept", "application/json").form(form).send().await.map_err(|_| "Could not reach GitHub. Try again in a moment.".to_string())?;
    let v: Value = resp.json().await.map_err(|_| "GitHub gave an unreadable answer".to_string())?;
    if v["access_token"].as_str().is_some() {
        Ok(v)
    } else {
        Err(format!("GitHub refused the sign-in ({})", v["error"].as_str().unwrap_or("no reason").chars().take(60).collect::<String>()))
    }
}

/// Stores a token answer (access token, optional refresh token) under the user entry.
fn token_fields(t: &Value) -> Value {
    let now = crate::db::now();
    let mut o = json!({ "access_token": t["access_token"] });
    if let Some(s) = t["expires_in"].as_i64() {
        o["expires_at"] = json!(now + s * 1000 - 60_000);
    }
    if t["refresh_token"].as_str().is_some() {
        o["refresh_token"] = t["refresh_token"].clone();
    }
    o
}

/// The owner's token, renewed if it has run out. None: they must sign in again.
async fn user_token(app: &App) -> Result<String, ApiError> {
    let k = key()?;
    let (appv, user) = (app_info(app)?, user_info(app)?);
    let (Some(appv), Some(mut user)) = (appv, user) else { return Err(ApiError(StatusCode::CONFLICT, "Sign in with GitHub first.".into())) };
    let expired = user["expires_at"].as_i64().is_some_and(|t| t <= crate::db::now());
    if !expired {
        return Ok(user["access_token"].as_str().unwrap_or("").to_string());
    }
    let Some(rt) = user["refresh_token"].as_str().map(String::from) else { return Err(ApiError(StatusCode::CONFLICT, "Your GitHub sign-in ran out. Sign in again.".into())) };
    let t = oauth_token(&[("client_id", appv["client_id"].as_str().unwrap_or("")), ("client_secret", appv["client_secret"].as_str().unwrap_or("")), ("grant_type", "refresh_token"), ("refresh_token", &rt)])
        .await
        .map_err(|_| ApiError(StatusCode::CONFLICT, "Your GitHub sign-in ran out. Sign in again.".into()))?;
    for (f, v) in token_fields(&t).as_object().cloned().unwrap_or_default() {
        user[f] = v;
    }
    with_store(app, |c| put_meta(c, &k, "user", &user))?;
    Ok(user["access_token"].as_str().unwrap_or("").to_string())
}

/// A pass for one repo, good for an hour: read and write that repo's files, nothing else.
async fn repo_token(app: &App, full_name: &str, installation: i64) -> Result<String, ApiError> {
    repo_token_with(app, full_name, installation, true).await
}

/// The same pass, but `write: false` asks GitHub for a READ-only one (the files of that one repo, nothing else).
async fn repo_token_with(app: &App, full_name: &str, installation: i64, write: bool) -> Result<String, ApiError> {
    let appv = app_info(app)?.ok_or_else(|| ApiError(StatusCode::CONFLICT, "GitHub is not set up yet.".into()))?;
    let jwt = app_jwt(appv["pem"].as_str().unwrap_or(""), &appv["id"].to_string().replace('"', ""), crate::db::now() / 1000).map_err(bad)?;
    let name = full_name.split('/').nth(1).unwrap_or("");
    let v = call(reqwest::Method::POST, &format!("{}/app/installations/{installation}/access_tokens", api_base()), Some(&jwt), Some(json!({ "repositories": [name], "permissions": { "contents": if write { "write" } else { "read" }, "metadata": "read" } }))).await.map_err(bad)?;
    v["token"].as_str().map(String::from).ok_or_else(|| bad("GitHub gave no pass for this repo"))
}

// ---------------------------------------------------------------- git: the token goes to the process in its environment only

fn clean(text: &str, token: &str) -> String {
    let t = if token.is_empty() { text.to_string() } else { text.replace(token, "***").replace(&STANDARD.encode(format!("x-access-token:{token}")), "***") };
    t.lines().filter(|l| !l.trim().is_empty()).take(4).collect::<Vec<_>>().join(" ").chars().take(300).collect()
}

/// The settings handed to `git` for one call. The header is scoped to GitHub's own address, so a copy's own
/// `.git/config` (a Bot can write it) cannot send the token to another address with an `insteadOf` line.
/// Hooks are switched off: a hook a Bot planted in the folder would run with the token.
fn git_config(base: &str, token: &str) -> Vec<(String, String)> {
    let mut c = vec![("core.hooksPath".to_string(), "/dev/null".to_string()), ("credential.helper".to_string(), String::new())];
    // Set here, they win over anything in the copy's own .git/config: no proxy a Bot planted, checking stays on, nothing signs or watches files, no ssh program.
    for (k, v) in [("http.proxy", ""), ("http.sslVerify", "true"), ("push.gpgSign", "false"), ("core.fsmonitor", "false"), ("core.sshCommand", "/bin/false")] {
        c.push((k.to_string(), v.to_string()));
    }
    if !token.is_empty() {
        let basic = STANDARD.encode(format!("x-access-token:{token}"));
        c.push((format!("http.{}/.extraheader", base.trim_end_matches('/')), format!("Authorization: Basic {basic}")));
    }
    c
}

async fn git(dir: Option<&Path>, args: &[&str], token: &str) -> Result<String, String> {
    let mut cmd = tokio::process::Command::new("git");
    // A clean environment: nothing of the server's own settings (the app password, keys) goes to git or to anything it runs.
    cmd.args(args)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into()))
        .env("HOME", std::env::temp_dir())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_ASKPASS", "true")
        // Only web and local-file addresses: a planted rewrite to an "ext::" command cannot run anything with the token in its environment.
        .env("GIT_ALLOW_PROTOCOL", "https:file")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true);
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let conf = git_config(&git_base(), token);
    cmd.env("GIT_CONFIG_COUNT", conf.len().to_string());
    for (i, (k, v)) in conf.iter().enumerate() {
        cmd.env(format!("GIT_CONFIG_KEY_{i}"), k).env(format!("GIT_CONFIG_VALUE_{i}"), v);
    }
    let out = tokio::time::timeout(Duration::from_secs(600), cmd.output()).await.map_err(|_| "Git took too long".to_string())?.map_err(|_| "Git is not installed on the server".to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(clean(&String::from_utf8_lossy(&out.stderr), token))
    }
}

/// Copies a repo into `dest` (which must not exist yet).
pub async fn clone_repo(url: &str, dest: &Path, token: &str) -> Result<(), String> {
    if dest.exists() {
        return Err("This project's folder already exists".into());
    }
    if let Some(p) = dest.parent() {
        std::fs::create_dir_all(p).map_err(|_| "Could not make the project folder".to_string())?;
    }
    let d = dest.to_string_lossy();
    git(None, &["clone", "--quiet", "--", url, &d], token).await.map(|_| ())
}

/// Sends one branch to GitHub. The default branch is never pushed from here.
pub async fn push_branch(dir: &Path, url: &str, branch: &str, default_branch: &str, token: &str) -> Result<(), String> {
    if !valid_branch(branch) {
        return Err("That branch name is not allowed".into());
    }
    if branch == default_branch {
        return Err(format!("Work goes to a copy (a branch), not to {default_branch}. Only you merge it."));
    }
    push_src(dir, url, &format!("refs/heads/{branch}"), branch, default_branch, token).await
}

/// Like `push_branch`, but what goes is `src` (a full commit id, or a ref): the caller checked that exact commit.
pub async fn push_src(dir: &Path, url: &str, src: &str, branch: &str, default_branch: &str, token: &str) -> Result<(), String> {
    if !valid_branch(branch) {
        return Err("That branch name is not allowed".into());
    }
    if branch == default_branch {
        return Err(format!("Work goes to a copy (a branch), not to {default_branch}. Only you merge it."));
    }
    let plain_src = (src.len() == 40 && src.bytes().all(|b| b.is_ascii_hexdigit())) || src.strip_prefix("refs/heads/").is_some_and(valid_branch);
    if !plain_src {
        return Err("That version is not allowed".into());
    }
    let spec = format!("{src}:refs/heads/{branch}");
    git(Some(dir), &["push", "--quiet", "--", url, &spec], token).await?;
    // The push went by address, so remember here that GitHub has this branch (code_space.rs checks it before freeing a copy).
    let _ = git(Some(dir), &["update-ref", &format!("refs/remotes/origin/{branch}"), src], "").await;
    Ok(())
}

fn workspace(app: &App, id: &str) -> PathBuf {
    app.cfg.data_dir.join("code").join(id)
}

// ---------------------------------------------------------------- Routes

async fn status(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Res {
    user_only(caller)?;
    if super::passwords::load_key().is_none() {
        return Ok(Json(json!({ "state": "locked", "why": "The Vault key is not set up on this server yet." })));
    }
    let a = app_info(&app)?;
    let u = user_info(&app)?;
    let n: i64 = with_store_read(&app, |c| c.query_row("SELECT count(*) FROM repos", [], |r| r.get(0)).unwrap_or(0))?;
    let last: i64 = with_store_read(&app, |c| c.query_row("SELECT coalesce(max(seen), 0) FROM repos", [], |r| r.get(0)).unwrap_or(0))?;
    Ok(Json(match (a, u) {
        (None, _) => json!({ "state": "not_set_up" }),
        (Some(a), None) => json!({ "state": "needs_sign_in", "app": a["slug"] }),
        (Some(a), Some(u)) => json!({
            "state": "connected", "app": a["slug"], "login": u["login"], "avatar": u["avatar"], "repos": n, "refreshed": last,
            "choose_more": format!("{}/apps/{}/installations/select_target", web_base(), a["slug"].as_str().unwrap_or("")),
        }),
    }))
}

/// Step 1, once: the form the browser sends to GitHub to create the App.
async fn setup(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    key()?;
    if app_info(&app)?.is_some() {
        return Err(bad("GitHub is already set up"));
    }
    let o = origin(&v)?;
    let m = manifest(&o, &hex(2));
    let st = new_state("manifest");
    Ok(Json(json!({ "action": format!("{}/settings/apps/new?state={st}", web_base()), "manifest": m.to_string() })))
}

/// GitHub sends the browser here with a one-time code after the owner taps Create. We trade it for the App's secrets.
async fn created(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Response {
    let r: Result<String, String> = async {
        if caller != Caller::User {
            return Err("Only you can finish this".to_string());
        }
        let k = key().map_err(|e| e.1)?;
        if !take_state("manifest", q.get("state").map(String::as_str).unwrap_or("")) {
            return Err("That GitHub page expired. Start again.".into());
        }
        if app_info(&app).map_err(|e| e.1)?.is_some() {
            return Err("GitHub is already set up".into());
        }
        let code = q.get("code").filter(|c| c.len() < 200 && c.bytes().all(|b| b.is_ascii_alphanumeric())).ok_or("GitHub sent no code")?;
        let v = call(reqwest::Method::POST, &format!("{}/app-manifests/{code}/conversions", api_base()), None, Some(json!({}))).await?;
        let slug = v["slug"].as_str().ok_or("GitHub sent an unreadable answer")?.to_string();
        let doc = json!({ "id": v["id"], "slug": slug, "client_id": v["client_id"], "client_secret": v["client_secret"], "pem": v["pem"], "name": v["name"] });
        if doc["pem"].as_str().is_none() || doc["client_id"].as_str().is_none() {
            return Err("GitHub sent an unreadable answer".into());
        }
        if !with_store(&app, |c| put_meta(c, &k, "app", &doc)).map_err(|e| e.1)? {
            return Err("The App could not be saved. Start again.".into());
        }
        activity::log(&app, None, "control", "GitHub: the VectoBots App was created.", None, None);
        // On to choosing repos: the install page, which also signs the owner in.
        Ok(format!("{}/apps/{}/installations/new?state={}", web_base(), slug, new_state("signin")))
    }
    .await;
    match r {
        Ok(url) => Redirect::to(&url).into_response(),
        Err(e) => Redirect::to(&format!("/?github=error&why={}", enc(&e))).into_response(),
    }
}

/// Sign in again (or the first time, once the App exists): the address of GitHub's sign-in page.
async fn sign_in(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let a = app_info(&app)?.ok_or_else(|| bad("Set up GitHub first"))?;
    let o = origin(&v)?;
    let st = new_state("signin");
    let url = format!("{}/login/oauth/authorize?client_id={}&redirect_uri={}&state={}", web_base(), enc(a["client_id"].as_str().unwrap_or("")), enc(&format!("{o}/api/github/callback")), st);
    // The install page is for choosing repos; it comes back to the same callback.
    let install = format!("{}/apps/{}/installations/new?state={}", web_base(), a["slug"].as_str().unwrap_or(""), new_state("signin"));
    Ok(Json(json!({ "url": url, "install": install })))
}

async fn callback(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Response {
    let r: Result<(), String> = async {
        if caller != Caller::User {
            return Err("Only you can finish a sign-in".to_string());
        }
        if let Some(e) = q.get("error") {
            return Err(format!("The sign-in was cancelled ({})", e.chars().take(60).collect::<String>()));
        }
        let k = key().map_err(|e| e.1)?;
        if !take_state("signin", q.get("state").map(String::as_str).unwrap_or("")) {
            return Err("That GitHub page expired. Start again.".into());
        }
        let code = q.get("code").filter(|c| c.len() < 200 && c.bytes().all(|b| b.is_ascii_alphanumeric())).ok_or("GitHub sent no code")?;
        let a = app_info(&app).map_err(|e| e.1)?.ok_or("Set up GitHub first")?;
        let t = oauth_token(&[("client_id", a["client_id"].as_str().unwrap_or("")), ("client_secret", a["client_secret"].as_str().unwrap_or("")), ("code", code)]).await?;
        let me = call(reqwest::Method::GET, &format!("{}/user", api_base()), t["access_token"].as_str(), None).await?;
        let mut user = token_fields(&t);
        user["login"] = me["login"].clone();
        user["avatar"] = me["avatar_url"].clone();
        user["id"] = me["id"].clone();
        with_store(&app, |c| put_meta(c, &k, "user", &user)).map_err(|e| e.1)?;
        activity::log(&app, None, "control", &format!("GitHub: you signed in as {}.", me["login"].as_str().unwrap_or("?")), None, None);
        let _ = list_repos(&app).await;
        Ok(())
    }
    .await;
    match r {
        Ok(()) => Redirect::to("/?github=connected").into_response(),
        Err(e) => Redirect::to(&format!("/?github=error&why={}", enc(&e))).into_response(),
    }
}

/// Asks GitHub which repos this person has allowed, and keeps the list. Returns how many.
async fn list_repos(app: &App) -> Result<usize, ApiError> {
    let tok = user_token(app).await?;
    let installs = call(reqwest::Method::GET, &format!("{}/user/installations?per_page=100", api_base()), Some(&tok), None).await.map_err(bad)?;
    let mut all: Vec<(String, i64, bool, String, String, i64)> = Vec::new();
    for inst in installs["installations"].as_array().cloned().unwrap_or_default() {
        let Some(iid) = inst["id"].as_i64() else { continue };
        for page in 1..=MAX_PAGES {
            let v = call(reqwest::Method::GET, &format!("{}/user/installations/{iid}/repositories?per_page=100&page={page}", api_base()), Some(&tok), None).await.map_err(bad)?;
            let list = v["repositories"].as_array().cloned().unwrap_or_default();
            for r in &list {
                if let Some(full) = r["full_name"].as_str().filter(|f| valid_repo(f)) {
                    all.push((full.to_string(), r["id"].as_i64().unwrap_or(0), r["private"].as_bool().unwrap_or(false), r["default_branch"].as_str().unwrap_or("main").to_string(), r["pushed_at"].as_str().unwrap_or("").to_string(), iid));
                }
            }
            if list.len() < 100 {
                break;
            }
        }
    }
    let now = crate::db::now();
    let n = all.len();
    with_store(app, |c| {
        let _ = c.execute_batch("BEGIN");
        let _ = c.execute("DELETE FROM repos", []);
        for (full, id, private, branch, pushed, iid) in &all {
            let _ = c.execute("INSERT OR REPLACE INTO repos (full_name, id, private, default_branch, pushed_at, installation_id, seen) VALUES (?, ?, ?, ?, ?, ?, ?)", params![full, id, *private as i64, branch, pushed, iid, now]);
        }
        let _ = c.execute_batch("COMMIT");
    })?;
    Ok(n)
}

async fn refresh(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Res {
    user_only(caller)?;
    let n = list_repos(&app).await?;
    Ok(Json(json!({ "count": n, "repos": repo_rows(&app, "")? })))
}

fn repo_rows(app: &App, q: &str) -> Result<Vec<Value>, ApiError> {
    let q = q.trim().to_lowercase();
    with_store_read(app, |c| {
        let Ok(mut st) = c.prepare("SELECT full_name, private, default_branch, pushed_at FROM repos ORDER BY pushed_at DESC, full_name") else { return vec![] };
        st.query_map([], |r| Ok(json!({ "full_name": r.get::<_, String>(0)?, "private": r.get::<_, i64>(1)? != 0, "default_branch": r.get::<_, String>(2)?, "pushed_at": r.get::<_, String>(3)? })))
            .map(|rows| rows.flatten().filter(|v| q.is_empty() || v["full_name"].as_str().unwrap_or("").to_lowercase().contains(&q)).collect())
            .unwrap_or_default()
    })
}

async fn repos(State(app): State<AppState>, Extension(caller): Extension<Caller>, Query(q): Query<HashMap<String, String>>) -> Res {
    user_only(caller)?;
    Ok(Json(json!({ "repos": repo_rows(&app, q.get("q").map(String::as_str).unwrap_or(""))? })))
}

/// Forgets the owner's sign-in and the repo list. The App stays, so signing in again is one tap.
async fn disconnect(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Res {
    user_only(caller)?;
    with_store(&app, |c| {
        let _ = c.execute("DELETE FROM meta WHERE k = 'user'", []);
        let _ = c.execute("DELETE FROM repos", []);
        let _ = c.execute("DELETE FROM pending_links", []);
    })?;
    activity::log(&app, None, "control", "GitHub: you signed out.", None, None);
    Ok(Json(json!({ "ok": true })))
}

// ---------------------------------------------------------------- Projects: one folder each

fn project_rows(app: &App) -> Result<Vec<Value>, ApiError> {
    with_store_read(app, |c| {
        let Ok(mut st) = c.prepare("SELECT id, name, repo, branch, status, error, created FROM projects ORDER BY created DESC") else { return vec![] };
        st.query_map([], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "repo": r.get::<_, String>(2)?, "branch": r.get::<_, String>(3)?, "status": r.get::<_, String>(4)?, "error": r.get::<_, String>(5)?, "created": r.get::<_, i64>(6)? })))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    })
}

async fn projects(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Res {
    user_only(caller)?;
    Ok(Json(json!({ "projects": project_rows(&app)? })))
}

/// Forgets the saved copies of `repo` (after code_space.rs freed their folder), so the list does not show a copy that is gone.
pub fn drop_copy_rows(app: &App, repo: &str, copy_id: &str) {
    let _ = with_store(app, |c| c.execute("DELETE FROM projects WHERE repo = ? AND id = ?", params![repo, copy_id]));
}

fn set_status(app: &App, id: &str, status: &str, error: &str) {
    let _ = with_store(app, |c| c.execute("UPDATE projects SET status = ?, error = ? WHERE id = ?", params![status, error, id]));
}

async fn add_project(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let repo = v["repo"].as_str().unwrap_or("").trim().to_string();
    if !valid_repo(&repo) {
        return Err(bad("Pick a project from your GitHub list"));
    }
    let row: Option<(String, i64)> = with_store_read(&app, |c| c.query_row("SELECT default_branch, installation_id FROM repos WHERE full_name = ?", [&repo], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten())?;
    let (branch, install) = row.ok_or_else(|| bad("GitHub has not allowed this project yet. Choose it on GitHub, then tap Refresh."))?;
    let name = v["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).map(|n| n.chars().take(80).collect::<String>()).unwrap_or_else(|| repo.split('/').nth(1).unwrap_or(&repo).to_string());
    let id = hex(6);
    with_store(&app, |c| c.execute("INSERT INTO projects (id, name, repo, branch, status, created) VALUES (?, ?, ?, ?, 'copying', ?)", params![id, name, repo, branch, crate::db::now()]))?
        .map_err(|_| bad("The project could not be saved"))?;
    activity::log(&app, None, "control", &format!("Code: you started {name} from {repo}."), None, None);
    start_copy(&app, &id, &repo, install);
    Ok(Json(json!({ "id": id, "status": "copying" })))
}

/// Copies the repo into the project's folder in the background, then marks the project ready or failed.
fn start_copy(app: &AppState, id: &str, repo: &str, install: i64) {
    let (a2, id2, repo2) = (Arc::clone(app), id.to_string(), repo.to_string());
    tokio::spawn(async move {
        let result = async {
            // Heavy work waits when the server is low on space (code_space.rs).
            if let Some(m) = super::code_space::guard_message(&a2).await {
                return Err(m);
            }
            let tok = repo_token(&a2, &repo2, install).await.map_err(|e| e.1)?;
            let dest = workspace(&a2, &id2).join("repo");
            let r = clone_repo(&format!("{}/{repo2}.git", git_base()), &dest, &tok).await;
            revoke(&tok).await;
            // A brand-new EMPTY repo comes down with no first commit: give the copy one now (nothing is sent), so the project never starts broken.
            if r.is_ok() {
                let default: String = with_store_read(&a2, |c| c.query_row("SELECT branch FROM projects WHERE id = ?", [&id2], |r| r.get(0)).optional().ok().flatten()).ok().flatten().unwrap_or_default();
                super::code_heal::first_commit_after_clone(&a2, &dest, &default).await;
            }
            r
        }
        .await;
        match result {
            Ok(()) => set_status(&a2, &id2, "ready", ""),
            Err(e) => {
                let _ = std::fs::remove_dir_all(workspace(&a2, &id2));
                set_status(&a2, &id2, "failed", &e);
            }
        }
        a2.send(json!({ "type": "code_project", "id": id2 }));
    });
}

/// Hands the short-lived pass back to GitHub as soon as the work is done, so it is good for seconds, not an hour.
async fn revoke(token: &str) {
    let _ = call(reqwest::Method::DELETE, &format!("{}/installation/token", api_base()), Some(token), None).await;
}

/// Tries a failed copy again.
async fn retry_project(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    let row: Option<(String, String)> = with_store_read(&app, |c| c.query_row("SELECT repo, status FROM projects WHERE id = ?", [&id], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten())?;
    let (repo, status) = row.ok_or_else(|| not_found("project"))?;
    if status != "failed" {
        return Err(bad("Only a copy that failed can be tried again"));
    }
    let install: i64 = with_store_read(&app, |c| c.query_row("SELECT installation_id FROM repos WHERE full_name = ?", [&repo], |r| r.get(0)).optional().ok().flatten().unwrap_or(0))?;
    if install == 0 {
        return Err(bad("GitHub no longer allows this one. Choose it on GitHub, then tap Refresh."));
    }
    set_status(&app, &id, "copying", "");
    let _ = std::fs::remove_dir_all(workspace(&app, &id));
    start_copy(&app, &id, &repo, install);
    Ok(Json(json!({ "status": "copying" })))
}

async fn remove_project(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    if id.len() != 12 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(not_found("project"));
    }
    let n = with_store(&app, |c| c.execute("DELETE FROM projects WHERE id = ?", [&id]).unwrap_or(0))?;
    if n == 0 {
        return Err(not_found("project"));
    }
    // The folder only: GitHub keeps the work.
    let _ = std::fs::remove_dir_all(workspace(&app, &id));
    Ok(Json(json!({ "ok": true })))
}

async fn push_project(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let branch = v["branch"].as_str().unwrap_or("").trim().to_string();
    let row: Option<(String, String, String)> = with_store_read(&app, |c| c.query_row("SELECT repo, branch, status FROM projects WHERE id = ?", [&id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional().ok().flatten())?;
    let (repo, default, status) = row.ok_or_else(|| not_found("project"))?;
    if status != "ready" {
        return Err(bad("This project is not ready yet"));
    }
    let install: i64 = with_store_read(&app, |c| c.query_row("SELECT installation_id FROM repos WHERE full_name = ?", [&repo], |r| r.get(0)).optional().ok().flatten().unwrap_or(0))?;
    if install == 0 {
        return Err(bad("GitHub no longer allows this project. Choose it on GitHub, then tap Refresh."));
    }
    // The commits about to go must not hold any key value of a VectoCode project that uses this repo. One commit is looked at and
    // that same commit is sent.
    let dir = workspace(&app, &id).join("repo");
    let allow = super::code_hood::allow_keys_of(&v);
    let mut sha: Option<String> = None;
    let mut allowed_hits = Vec::new();
    if valid_branch(&branch) {
        sha = super::code_hood::resolve(&dir, &format!("refs/heads/{branch}")).await;
        let projects = super::code::projects_on_repo(&app, &repo);
        if let Some(sha) = &sha {
            for vc in &projects {
                allowed_hits.push((vc.clone(), super::code_hood::refuse_keys_in_unpushed(&app, vc, &dir, sha, &allow).await?));
            }
        } else if !projects.is_empty() && projects.iter().any(|vc| !super::code_env::secret_names(&app, vc).is_empty()) {
            return Err(ApiError(StatusCode::CONFLICT, "The work could not be checked for keys, so nothing was sent.".into()));
        }
    }
    let tok = repo_token(&app, &repo, install).await?;
    let url = format!("{}/{repo}.git", git_base());
    let pushed = match &sha {
        Some(sha) => push_src(&dir, &url, sha, &branch, &default, &tok).await,
        None => push_branch(&dir, &url, &branch, &default, &tok).await,
    };
    revoke(&tok).await;
    pushed.map_err(bad)?;
    if let Some(sha) = &sha {
        super::code_hood::record_sent(&dir, &branch, sha).await;
    }
    for (vc, hits) in &allowed_hits {
        let name = super::code::project(&app, vc).map(|p| p.name).unwrap_or_default();
        super::code_hood::log_sent_anyway(&app, &name, hits);
    }
    activity::log(&app, None, "control", &format!("Code: you sent the branch {branch} of {repo} to GitHub."), None, None);
    Ok(Json(json!({ "ok": true, "branch": branch })))
}

// ---------------------------------------------------------------- Give a template project a GitHub repo

/// True when the App is set up and the person has signed in (so a starter project can be given a repo).
pub fn signed_in(app: &App) -> bool {
    matches!(app_info(app), Ok(Some(_))) && matches!(user_info(app), Ok(Some(_)))
}

/// A repo name GitHub accepts, kept strict.
pub fn valid_new_repo_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && !s.starts_with('.') && !s.ends_with(".git") && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
}

/// Turns a project name into a repo name: "My coaching site" becomes "my-coaching-site".
pub fn repo_name_from(name: &str) -> String {
    let mut o = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            o.push(c.to_ascii_lowercase());
        } else if !o.ends_with('-') && !o.is_empty() {
            o.push('-');
        }
    }
    let o: String = o.trim_matches('-').chars().take(60).collect();
    if o.is_empty() { "my-project".into() } else { o }
}

/// Sends a brand-new repo its first commit: the one time the default branch is pushed from here, because the repo is
/// empty and was just made by the person's own tap. Fails if GitHub says the repo has any content already.
async fn push_first(dir: &Path, url: &str, from: &str, default_branch: &str, token: &str) -> Result<(), String> {
    if !valid_branch(default_branch) || !valid_branch(from) {
        return Err("That branch name is not allowed".into());
    }
    // `from` is a branch of the copy, or the full id of the one commit that was checked.
    let src = if from.len() == 40 && from.bytes().all(|b| b.is_ascii_hexdigit()) { from.to_string() } else { format!("refs/heads/{from}") };
    let spec = format!("{src}:refs/heads/{default_branch}");
    git(Some(dir), &["push", "--quiet", "--", url, &spec], token).await.map(|_| ())
}

/// For a template project (the person's tap is checked by the caller): makes a new PRIVATE repo named `name` in the
/// person's own account, sends the project's local copy to it, and starts the GitHub copy of the project.
/// Safe to call again after "allow it on GitHub": it picks up the repo it already made.
/// Returns `{ "repo", "state": "copying" | "needs_allow", "allow_url" }`.
pub async fn create_repo_for(app: &AppState, vc_id: &str, name: &str, local_dir: &Path, from: &str) -> Res {
    if !valid_new_repo_name(name) {
        return Err(bad("Use letters, numbers, dashes and dots for the name."));
    }
    let login = user_info(app)?.and_then(|u| u["login"].as_str().map(String::from)).ok_or_else(|| ApiError(StatusCode::CONFLICT, "Sign in with GitHub first.".into()))?;
    let tok = user_token(app).await?;
    // A repo made on an earlier tap is picked up, unless it is gone or belongs to another account.
    let mut pending: Option<String> = with_store_read(app, |c| c.query_row("SELECT full_name FROM pending_links WHERE vc_id = ? AND login = ?", params![vc_id, login], |r| r.get(0)).optional().ok().flatten())?;
    if let Some(f) = pending.clone() {
        let still = call(reqwest::Method::GET, &format!("{}/repos/{f}", api_base()), Some(&tok), None).await;
        if matches!(&still, Err(e) if e.contains("Not Found")) {
            pending = None;
        }
    }
    if pending.is_none() {
        let _ = with_store(app, |c| c.execute("DELETE FROM pending_links WHERE vc_id = ?", [vc_id]));
    }
    let full = match pending {
        Some(f) => f,
        None => {
            // A taken name gets -2, -3 ... so the person is never stuck on a name.
            let mut made: Option<Value> = None;
            for n in 1..=6 {
                let candidate = if n == 1 { name.to_string() } else { format!("{name}-{n}") };
                match call(reqwest::Method::POST, &format!("{}/user/repos", api_base()), Some(&tok), Some(json!({ "name": candidate, "private": true, "description": "Made with VectoBots", "auto_init": false }))).await {
                    Ok(v) => {
                        made = Some(v);
                        break;
                    }
                    Err(e) if e.to_lowercase().contains("already exists") => continue,
                    Err(e) if e.contains("Resource not accessible") || e.contains("403") => return Err(bad("GitHub did not let VectoBots make a GitHub project. In your GitHub App settings, allow it to manage repositories, then try again.")),
                    Err(e) => return Err(bad(e)),
                }
            }
            let v = made.ok_or_else(|| bad("Those names are all taken on your GitHub. Pick another name."))?;
            let full = v["full_name"].as_str().filter(|f| valid_repo(f)).map(String::from).ok_or_else(|| bad("GitHub gave no name for the new project"))?;
            let now = crate::db::now();
            with_store(app, |c| c.execute("INSERT OR REPLACE INTO pending_links (vc_id, full_name, login, created) VALUES (?, ?, ?, ?)", params![vc_id, full, login, now]))?.map_err(|_| bad("Could not save the new GitHub project"))?;
            full
        }
    };
    // The new repo only works for VectoBots once the person's install covers it. "All repositories" does that by itself.
    list_repos(app).await?;
    let row: Option<(String, i64)> = with_store_read(app, |c| c.query_row("SELECT default_branch, installation_id FROM repos WHERE full_name = ?", [&full], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten())?;
    let Some((branch, install)) = row else {
        let allow = format!("{}/settings/installations", web_base());
        return Ok(Json(json!({ "repo": full, "state": "needs_allow", "allow_url": allow })));
    };
    let tok = repo_token(app, &full, install).await?;
    let sent_sha = if from.len() == 40 && from.bytes().all(|b| b.is_ascii_hexdigit()) { Some(from.to_string()) } else { super::code_hood::resolve(local_dir, &format!("refs/heads/{from}")).await };
    let pushed = push_first(local_dir, &format!("{}/{full}.git", git_base()), from, &branch, &tok).await;
    revoke(&tok).await;
    pushed.map_err(|e| bad(format!("The GitHub project was made but the files could not be sent: {e}. Try again.")))?;
    if let Some(sha) = sent_sha {
        super::code_hood::record_sent(local_dir, &branch, &sha).await;
    }
    let id = hex(6);
    let short = full.split('/').nth(1).unwrap_or(&full).to_string();
    with_store(app, |c| c.execute("INSERT INTO projects (id, name, repo, branch, status, created) VALUES (?, ?, ?, ?, 'copying', ?)", params![id, short, full, branch, crate::db::now()]))?.map_err(|_| bad("The project could not be saved"))?;
    let _ = with_store(app, |c| c.execute("DELETE FROM pending_links WHERE vc_id = ?", [vc_id]));
    activity::log(app, None, "control", &format!("Code: you put {short} on GitHub as {full}."), None, None);
    start_copy(app, &id, &full, install);
    Ok(Json(json!({ "repo": full, "state": "copying" })))
}

/// The ready copy of `repo` that VectoCode's Deploy sends from: its folder id, default branch and installation.
fn deploy_source(app: &App, repo: &str) -> Option<(String, String, i64)> {
    with_store_read(app, |c| {
        c.query_row(
            "SELECT p.id, p.branch, r.installation_id FROM projects p JOIN repos r ON r.full_name = p.repo WHERE p.repo = ? AND p.status = 'ready' ORDER BY p.created DESC LIMIT 1",
            [repo],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
        )
        .optional()
        .ok()
        .flatten()
    })
    .ok()
    .flatten()
}

/// True when GitHub is set up and signed in and `repo` has a ready copy that may be pushed (VectoCode's Deploy).
pub fn push_ready(app: &App, repo: &str) -> bool {
    valid_repo(repo) && matches!(app_info(app), Ok(Some(_))) && matches!(user_info(app), Ok(Some(_))) && deploy_source(app, repo).is_some_and(|(_, _, i)| i != 0)
}

/// For VectoCode's Deploy and Go back (the person's tap is checked by the caller): puts `commit` of the copy on a new
/// branch `branch` of `repo` on GitHub. Never the default branch. The token goes to `git` only and is revoked after.
pub async fn push_repo_commit(app: &App, repo: &str, branch: &str, commit: &str) -> Result<(), ApiError> {
    if commit != "HEAD" && !(commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err(bad("That version is not allowed"));
    }
    if !valid_repo(repo) {
        return Err(bad("This project has no GitHub repo to send to."));
    }
    let (id, default, install) = deploy_source(app, repo).ok_or_else(|| bad("The copy of this repo is not ready. Open the project in Code first."))?;
    if install == 0 {
        return Err(bad("GitHub no longer allows this project. Choose it on GitHub, then tap Refresh."));
    }
    if !valid_branch(branch) || branch == default {
        return Err(bad("That branch name is not allowed"));
    }
    let dir = workspace(app, &id).join("repo");
    // The one lock of this copy (shared with the Builder's saves and the person's edits) while the branch is moved.
    {
        let _one = super::code_hood::copy_lock(&dir).await;
        git(Some(&dir), &["branch", "-f", "--", branch, commit], "").await.map_err(bad)?;
    }
    let tok = repo_token(app, repo, install).await?;
    let pushed = push_branch(&dir, &format!("{}/{repo}.git", git_base()), branch, &default, &tok).await;
    revoke(&tok).await;
    pushed.map_err(bad)
}

/// For the Builder's own "send the work": puts the exact commit `sha` on the branch `branch` (never the default branch) of `repo`.
/// A plain push: a branch that has moved on GitHub is refused, never overwritten. The token goes to `git` only and is revoked after.
pub async fn push_work_branch(app: &App, repo: &str, branch: &str, sha: &str) -> Result<(), ApiError> {
    if !(sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err(bad("That version is not allowed"));
    }
    if !valid_repo(repo) {
        return Err(bad("This project has no GitHub repo to send to."));
    }
    let (id, default, install) = deploy_source(app, repo).ok_or_else(|| bad("The copy of this repo is not ready. Open the project in Code first."))?;
    if install == 0 {
        return Err(bad("GitHub no longer allows this project. Choose it on GitHub, then tap Refresh."));
    }
    if !valid_branch(branch) || branch == default {
        return Err(bad("That branch name is not allowed"));
    }
    let dir = workspace(app, &id).join("repo");
    let tok = repo_token(app, repo, install).await?;
    // What this app last sent is kept in its own store, never in the copy's .git (a command run in the copy could rewrite a ref there).
    let last: Option<String> = with_store_read(app, |c| c.query_row("SELECT sha FROM work_sent WHERE repo = ? AND branch = ?", params![repo, branch], |r| r.get(0)).optional().ok().flatten())?;
    let pushed = push_work_src(&dir, &format!("{}/{repo}.git", git_base()), sha, branch, &default, &tok, last.as_deref()).await;
    revoke(&tok).await;
    pushed.map_err(bad)?;
    with_store(app, |c| c.execute("INSERT OR REPLACE INTO work_sent (repo, branch, sha) VALUES (?, ?, ?)", params![repo, branch, sha]).ok())?;
    Ok(())
}

/// A plain push first. When the work branch was restarted after a merge (so it no longer follows on from what GitHub has), the old
/// work branch on GitHub is replaced only if it is still exactly the commit this app last sent there (a lease on that commit):
/// anything somebody else put on it since is never overwritten. Otherwise one plain sentence says what to do.
pub async fn push_work_src(dir: &Path, url: &str, sha: &str, branch: &str, default_branch: &str, token: &str, last_sent: Option<&str>) -> Result<(), String> {
    let first = push_src(dir, url, sha, branch, default_branch, token).await;
    let Err(e) = first else { return Ok(()) };
    let last = last_sent.unwrap_or("").trim();
    let refused = e.contains("rejected") || e.contains("non-fast-forward") || e.contains("fetch first") || e.contains("stale");
    if !refused || !(last.len() == 40 && last.bytes().all(|b| b.is_ascii_hexdigit())) || last == sha {
        return Err(if refused { "GitHub already has a different work branch that this app did not send last, so nothing was changed. Delete that branch on GitHub or ask the owner.".into() } else { e });
    }
    let lease = format!("--force-with-lease=refs/heads/{branch}:{last}");
    let spec = format!("{sha}:refs/heads/{branch}");
    match git(Some(dir), &["push", "--quiet", &lease, "--", url, &spec], token).await {
        Ok(_) => {
            let _ = git(Some(dir), &["update-ref", &format!("refs/remotes/origin/{branch}"), sha], "").await;
            Ok(())
        }
        Err(_) => Err("The work branch on GitHub could not be replaced: it is not what this app sent last (or GitHub did not answer), so nothing was changed. Delete that branch on GitHub or try again.".into()),
    }
}

/// Why a send to the main line did not happen: the pass could not be had (`Pass`, a plain sentence for the person), or git and
/// GitHub said no (`Git`, their own words: for the server log only, never for the screen).
pub enum MainPush {
    Pass(ApiError),
    Git(String),
}

/// How long a send to the main line may take before it is given up (the pass is handed back either way).
const PUSH_MAIN_SECS: u64 = 120;

/// For VectoCode's Deploy (the person's own tap, checked by the caller, `code_land.rs`): puts the exact commit `commit` of the
/// copy on GitHub's main line (the project's default branch). A plain push: the refspec has no `+` and no force option, so GitHub
/// can only take it when the commit comes on top of what GitHub's main line already is (or when GitHub has no main line yet, which
/// then starts at this commit). The pass is short-lived, goes to `git` through its environment only (never the command line, never
/// the copy's `.git/config`) and is handed back to GitHub straight after. Nothing local moves here.
pub async fn push_main_commit(app: &App, repo: &str, commit: &str) -> Result<(), MainPush> {
    let pass = |m: &str| MainPush::Pass(bad(m));
    if !(commit.len() == 40 && commit.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err(pass("That version is not allowed"));
    }
    if !valid_repo(repo) {
        return Err(pass("This project has no GitHub repo to send to."));
    }
    let (id, default, install) = deploy_source(app, repo).ok_or_else(|| pass("The copy of this repo is not ready. Open the project in Code first."))?;
    if install == 0 {
        return Err(pass("GitHub no longer allows this project. Choose it on GitHub, then tap Refresh."));
    }
    if !valid_branch(&default) || default.starts_with("refs/") {
        return Err(pass("That branch name is not allowed"));
    }
    let dir = workspace(app, &id).join("repo");
    let tok = repo_token(app, repo, install).await.map_err(MainPush::Pass)?;
    // No "+": the main line only ever moves forward.
    let spec = format!("{commit}:refs/heads/{default}");
    let url = format!("{}/{repo}.git", git_base());
    let got = tokio::time::timeout(std::time::Duration::from_secs(PUSH_MAIN_SECS), git(Some(&dir), &["push", "--quiet", "--", &url, &spec], &tok)).await;
    revoke(&tok).await;
    match got {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(e)) => Err(MainPush::Git(e)),
        Err(_) => Err(MainPush::Git("GitHub did not answer in time".into())),
    }
}

/// For VectoCode's Builder: brings GitHub's newest default branch into the copy as `origin/<default>` (nothing local moves,
/// nothing is pushed). The token goes to `git` only and is revoked after. A plain sentence on failure.
pub async fn fetch_default(app: &App, repo: &str) -> Result<(), ApiError> {
    if !valid_repo(repo) {
        return Err(bad("This project has no GitHub repo to read from."));
    }
    let (id, default, install) = deploy_source(app, repo).ok_or_else(|| bad("The copy of this repo is not ready."))?;
    if install == 0 || !valid_branch(&default) {
        return Err(bad("GitHub does not allow this project right now."));
    }
    let dir = workspace(app, &id).join("repo");
    // A read pass is enough to fetch. The time limit sits inside, around the git work only, so the pass is always given back.
    let tok = repo_token_with(app, repo, install, false).await?;
    let spec = format!("+refs/heads/{default}:refs/remotes/origin/{default}");
    let url = format!("{}/{repo}.git", git_base());
    let got = tokio::time::timeout(std::time::Duration::from_secs(30), git(Some(&dir), &["fetch", "--quiet", "--no-tags", "--", &url, &spec], &tok)).await;
    revoke(&tok).await;
    match got {
        Ok(r) => r.map(|_| ()).map_err(bad),
        Err(_) => Err(bad("GitHub did not answer in time.")),
    }
}

/// For VectoCode's "Get the latest" and for a copy that has no first commit: reads GitHub's main line (`default`) into the
/// copy at `dir` as `origin/<default>`. Nothing local moves and nothing is sent. `Some(commit)` is what GitHub holds now;
/// `None` means GitHub has no such branch (an empty repo). The pass is READ-only, short-lived, handed to `git` through its
/// environment only (never the command line, never the copy's `.git/config`) and given back to GitHub straight after.
/// GitHub's and git's own words go to the server log; the person gets one plain sentence.
pub async fn fetch_main(app: &App, repo: &str, dir: &Path, default: &str) -> Result<Option<String>, ApiError> {
    let plain = |what: &str, detail: &dyn std::fmt::Display| {
        eprintln!("github: could not {what} for {repo}: {detail}");
        ApiError(StatusCode::CONFLICT, "Could not reach GitHub just now, so nothing was changed. Try again in a moment.".into())
    };
    if !valid_repo(repo) || !valid_branch(default) {
        return Err(ApiError(StatusCode::CONFLICT, "This project has no GitHub repo to read from.".into()));
    }
    let install: i64 = with_store_read(app, |c| c.query_row("SELECT installation_id FROM repos WHERE full_name = ?", [repo], |r| r.get(0)).optional().ok().flatten().unwrap_or(0))?;
    if install == 0 {
        return Err(ApiError(StatusCode::CONFLICT, "GitHub does not allow this project right now. Choose it on GitHub, then tap Refresh.".into()));
    }
    let tok = repo_token_with(app, repo, install, false).await.map_err(|e| plain("get a read pass", &e.1))?;
    // The time limit sits INSIDE, around the git work only, so the pass is given back even when GitHub is slow.
    let got = tokio::time::timeout(std::time::Duration::from_secs(FETCH_MAIN_SECS), fetch_main_with(dir, repo, default, &tok)).await;
    revoke(&tok).await;
    match got {
        Ok(r) => r.map_err(|e| plain("read the main line", &e)),
        Err(_) => Err(ApiError(StatusCode::CONFLICT, "GitHub did not answer in time, so nothing was changed. Try again in a moment.".into())),
    }
}

/// How long `fetch_main` waits for GitHub before it gives up.
const FETCH_MAIN_SECS: u64 = 60;

async fn fetch_main_with(dir: &Path, repo: &str, default: &str, tok: &str) -> Result<Option<String>, String> {
    let url = format!("{}/{repo}.git", git_base());
    let head = format!("refs/heads/{default}");
    let listed = git(Some(dir), &["ls-remote", "--", &url, &head], tok).await?;
    // The exact name only: a pattern also matches the tail of longer names.
    if !listed.lines().any(|l| l.split('\t').nth(1).is_some_and(|r| r.trim() == head)) {
        return Ok(None);
    }
    let spec = format!("+{head}:refs/remotes/origin/{default}");
    git(Some(dir), &["fetch", "--quiet", "--no-tags", "--", &url, &spec], tok).await?;
    match super::code_hood::resolve(dir, &format!("refs/remotes/origin/{default}")).await {
        Some(sha) => Ok(Some(sha)),
        None => Err("the fetched main line could not be read".into()),
    }
}

/// Tests only: gives the copy at `data/code/<gid>/repo` a GitHub the app knows (the App, the sign-in, the repo's install and a
/// ready project row), so the real pass-and-git code runs against a pretend GitHub (`GITHUB_API_URL`, `GITHUB_GIT_URL`).
#[cfg(test)]
pub(crate) fn test_connect(app: &App, repo: &str, default: &str, gid: &str, pem: &str) {
    let k = key().unwrap();
    with_store(app, |c| {
        put_meta(c, &k, "app", &json!({ "id": 42, "client_id": "Iv1.abc", "client_secret": "sec", "pem": pem }));
        put_meta(c, &k, "user", &json!({ "access_token": "ghu_user_pass_value" }));
        let _ = c.execute("DELETE FROM repos WHERE full_name = ?", [repo]);
        let _ = c.execute("INSERT INTO repos (full_name, id, private, default_branch, pushed_at, installation_id, seen) VALUES (?, 1, 1, ?, '', 7, 1)", params![repo, default]);
        let _ = c.execute("DELETE FROM projects WHERE id = ?", [gid]);
        let _ = c.execute("INSERT INTO projects (id, name, repo, branch, status, created) VALUES (?, 'x', ?, ?, 'ready', 1)", params![gid, repo, default]);
    })
    .unwrap();
}

/// Tests only: the owner is signed in as `login` (with GitHub's numeric `id`, or without one, as before the id was kept).
#[cfg(test)]
pub(crate) fn test_sign_in(app: &App, login: &str, id: Option<u64>) {
    let k = key().unwrap();
    let mut u = json!({ "access_token": "ghu_user_pass_value", "login": login });
    if let Some(i) = id {
        u["id"] = json!(i);
    }
    with_store(app, |c| put_meta(c, &k, "user", &u)).unwrap();
}

/// Tests only: one lock for every test that points the process at a pretend GitHub (the settings are the process's own).
#[cfg(test)]
pub(crate) static PRETEND_GITHUB: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// For VectoCode's pull-request screens (the person's tap is checked by the caller): one call to GitHub's API about a
/// repo, made with the owner's sign-in. `path` starts with `/repos/owner/name/`. The token stays in here: only GitHub's
/// answer comes back, and a refusal says GitHub's own words.
pub async fn repo_api(app: &App, method: &str, path: &str, body: Option<Value>) -> Result<Value, ApiError> {
    let ok_path = path.starts_with("/repos/") && !path.contains("..") && !path.contains(char::is_whitespace) && !path.contains('#') && path.len() < 600;
    let m = match method {
        "GET" => reqwest::Method::GET,
        "POST" => reqwest::Method::POST,
        "PUT" => reqwest::Method::PUT,
        "PATCH" => reqwest::Method::PATCH,
        _ => return Err(bad("That GitHub call is not allowed")),
    };
    if !ok_path {
        return Err(bad("That GitHub address is not allowed"));
    }
    let tok = user_token(app).await?;
    let mut r = client().request(m, format!("{}{path}", api_base())).header("Accept", "application/vnd.github+json").header("X-GitHub-Api-Version", "2022-11-28").bearer_auth(&tok);
    if let Some(b) = body {
        r = r.json(&b);
    }
    let resp = r.send().await.map_err(|_| ApiError(StatusCode::BAD_GATEWAY, "Could not reach GitHub. Try again in a moment.".into()))?;
    let status = resp.status();
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    if status.is_success() {
        return Ok(v);
    }
    let why: String = v["message"].as_str().unwrap_or("GitHub said no").chars().take(160).collect();
    // GitHub's 401 and 403 are about the sign-in or the App's permissions, not about this app's own login: say 409.
    let code = if status.as_u16() == 404 { StatusCode::NOT_FOUND } else if status.as_u16() == 422 { StatusCode::UNPROCESSABLE_ENTITY } else { StatusCode::CONFLICT };
    Err(ApiError(code, format!("GitHub said: {why}")))
}

// ---------------------------------------------------------------- Tests

#[cfg(test)]
mod tests {
    #[test]
    fn the_commit_identity_is_cleaned_strictly() {
        assert_eq!(identity_of("acme-test", Some("4242")), Some(("acme-test".into(), "4242+acme-test@users.noreply.github.com".into())));
        assert_eq!(identity_of("acme-test", None), Some(("acme-test".into(), "acme-test@users.noreply.github.com".into())));
        // An id that is not only digits is left out, never passed on.
        assert_eq!(identity_of("acme", Some("12a")).unwrap().1, "acme@users.noreply.github.com");
        assert_eq!(identity_of("acme", Some("")).unwrap().1, "acme@users.noreply.github.com");
        for bad in ["", "a b", "a<b>", "a\nb", "a@b", "a_b", "é", "a/b"] {
            assert_eq!(identity_of(bad, Some("1")), None, "{bad:?}");
            assert_eq!(clean_login(bad), None, "{bad:?}");
        }
        assert_eq!(clean_id(&json!(77)), Some("77".into()));
        assert_eq!(clean_id(&json!("77")), Some("77".into()));
        for bad in [json!("7 7"), json!("-7"), json!(1.5), json!(null), json!("")] {
            assert_eq!(clean_id(&bad), None, "{bad}");
        }
    }

    use super::*;
    use rsa::pkcs1::EncodeRsaPrivateKey;
    use rsa::signature::Verifier;

    #[test]
    fn new_repo_names_are_made_safe() {
        assert_eq!(repo_name_from("My coaching site!"), "my-coaching-site");
        assert_eq!(repo_name_from("  ***  "), "my-project");
        assert!(valid_new_repo_name("my-site.v2") && !valid_new_repo_name("a b") && !valid_new_repo_name("x.git") && !valid_new_repo_name(".x") && !valid_new_repo_name(""));
    }

    #[test]
    fn repo_and_branch_names() {
        assert!(valid_repo("acme-test/coaching-site"));
        assert!(valid_repo("a/b.c_d"));
        for bad in ["", "a", "a/b/c", "../x", "a/..", "a/b c", "a/b;rm", "a/b\n", "/b"] {
            assert!(!valid_repo(bad), "{bad:?} should not pass");
        }
        assert!(valid_branch("bot/book-a-call-button"));
        for bad in ["", "-f", "/x", "a..b", "a b", "x.lock", "a//b", ".hidden", "a;b", "a/"] {
            assert!(!valid_branch(bad), "{bad:?} should not pass");
        }
    }

    #[test]
    fn manifest_has_what_github_needs_and_nothing_extra() {
        let m = manifest("https://box.example.net", "ab12");
        assert_eq!(m["redirect_url"], "https://box.example.net/api/github/created");
        assert_eq!(m["callback_urls"][0], "https://box.example.net/api/github/callback");
        assert_eq!(m["hook_attributes"]["active"], false);
        assert_eq!(m["request_oauth_on_install"], true);
        assert_eq!(m["default_permissions"], json!({ "administration": "write", "contents": "write", "metadata": "read", "pull_requests": "write" }));
    }

    #[test]
    fn the_app_pass_is_a_valid_rs256_token() {
        let mut rng = rsa::rand_core::OsRng;
        let key = rsa::RsaPrivateKey::new(&mut rng, 2048).unwrap();
        let pem = key.to_pkcs1_pem(rsa::pkcs8::LineEnding::LF).unwrap().to_string();
        let jwt = app_jwt(&pem, "12345", 1_000_000).unwrap();
        let parts: Vec<&str> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3);
        let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(claims["iss"], "12345");
        assert_eq!(claims["exp"], 1_000_000 + 540);
        assert_eq!(claims["iat"], 1_000_000 - 60);
        let ver = rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(key.to_public_key());
        let sig = rsa::pkcs1v15::Signature::try_from(URL_SAFE_NO_PAD.decode(parts[2]).unwrap().as_slice()).unwrap();
        assert!(ver.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig).is_ok());
        assert!(app_jwt("not a key", "1", 0).is_err());
    }

    #[test]
    fn states_work_once_and_only_for_their_trip() {
        let s = new_state("signin");
        assert!(!take_state("manifest", &s));
        assert!(!take_state("signin", "wrong"));
        assert!(take_state("signin", &s));
        assert!(!take_state("signin", &s));
    }

    #[test]
    fn the_token_never_shows_in_an_error() {
        let t = "ghs_secret123";
        let b64 = STANDARD.encode(format!("x-access-token:{t}"));
        let msg = clean(&format!("fatal: unable to access with {t}\nheader {b64}\n\n"), t);
        assert!(!msg.contains(t) && !msg.contains(&b64), "{msg}");
    }

    #[test]
    fn the_token_header_is_scoped_to_github_and_hooks_are_off() {
        let c = git_config("https://github.com/", "tok");
        assert!(c.contains(&("core.hooksPath".into(), "/dev/null".into())));
        let h = c.iter().find(|(k, _)| k.ends_with(".extraheader")).unwrap();
        assert_eq!(h.0, "http.https://github.com/.extraheader", "never the bare http.extraheader, which goes to any address");
        assert!(git_config("https://github.com", "").iter().all(|(k, _)| !k.ends_with(".extraheader")));
    }

    fn sh(dir: &Path, args: &[&str]) {
        let o = std::process::Command::new("git").args(args).current_dir(dir).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
        assert!(o.status.success(), "{args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }

    #[tokio::test]
    async fn clone_then_push_a_branch_but_never_the_default() {
        let tmp = std::env::temp_dir().join(format!("gh-test-{}", hex(4)));
        let bare = tmp.join("origin.git");
        std::fs::create_dir_all(&tmp).unwrap();
        sh(&tmp, &["init", "--quiet", "--bare", "-b", "main", bare.to_str().unwrap()]);
        let seed = tmp.join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        sh(&seed, &["init", "--quiet", "-b", "main"]);
        std::fs::write(seed.join("a.txt"), "one").unwrap();
        sh(&seed, &["add", "."]);
        sh(&seed, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "first"]);
        sh(&seed, &["push", "--quiet", bare.to_str().unwrap(), "main"]);

        let url = format!("file://{}", bare.display());
        let dest = tmp.join("code").join("p1").join("repo");
        clone_repo(&url, &dest, "tok").await.unwrap();
        assert!(dest.join("a.txt").exists());
        // The token is not kept in the clone.
        let cfg = std::fs::read_to_string(dest.join(".git/config")).unwrap();
        assert!(!cfg.contains("tok") && !cfg.contains("extraheader"));
        assert!(clone_repo(&url, &dest, "tok").await.is_err(), "a second copy into the same folder is refused");

        sh(&dest, &["checkout", "--quiet", "-b", "bot/change"]);
        std::fs::write(dest.join("b.txt"), "two").unwrap();
        sh(&dest, &["add", "."]);
        sh(&dest, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "second"]);
        assert!(push_branch(&dest, &url, "main", "main", "tok").await.is_err());
        assert!(push_branch(&dest, &url, "-f", "main", "tok").await.is_err());
        // A hook a Bot planted in the folder does not run on the push.
        let hook = dest.join(".git/hooks/pre-push");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, format!("#!/bin/sh\nenv > {}/leak.txt\n", tmp.display())).unwrap();
        { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap(); }
        push_branch(&dest, &url, "bot/change", "main", "tok").await.unwrap();
        assert!(!tmp.join("leak.txt").exists(), "the planted hook ran");
        let o = std::process::Command::new("git").args(["branch", "--list"]).current_dir(&bare).output().unwrap();
        assert!(String::from_utf8_lossy(&o.stdout).contains("bot/change"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[tokio::test]
    async fn the_work_branch_is_replaced_only_when_it_is_what_this_app_last_sent() {
        let tmp = std::env::temp_dir().join(format!("gh-test-{}", hex(4)));
        let bare = tmp.join("origin.git");
        std::fs::create_dir_all(&tmp).unwrap();
        sh(&tmp, &["init", "--quiet", "--bare", "-b", "main", bare.to_str().unwrap()]);
        let seed = tmp.join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        sh(&seed, &["init", "--quiet", "-b", "main"]);
        let commit = |name: &str, text: &str| {
            std::fs::write(seed.join(name), text).unwrap();
            sh(&seed, &["add", "."]);
            sh(&seed, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", text]);
            String::from_utf8_lossy(&std::process::Command::new("git").args(["rev-parse", "HEAD"]).current_dir(&seed).output().unwrap().stdout).trim().to_string()
        };
        let url = format!("file://{}", bare.display());
        let m = commit("a.txt", "one");
        sh(&seed, &["push", "--quiet", &url, "main"]);
        // Round one: the work branch goes up and the app notes what it sent.
        sh(&seed, &["checkout", "--quiet", "-b", "vectocode-work"]);
        let w1 = commit("b.txt", "round one");
        push_work_src(&seed, &url, &w1, "vectocode-work", "main", "tok", None).await.unwrap();
        // After a squash merge the work branch restarts from main: it does not follow on from round one any more.
        sh(&seed, &["checkout", "--quiet", "-B", "vectocode-work", &m]);
        let w2 = commit("c.txt", "round two");
        push_work_src(&seed, &url, &w2, "vectocode-work", "main", "tok", Some(&w1)).await.expect("the app replaces what it sent itself");
        // A ref planted in the copy changes nothing: only the store's value counts.
        sh(&seed, &["update-ref", "refs/vectocode/sent/vectocode-work", &w2]);
        // Someone else put a commit on the branch on GitHub: it is never overwritten.
        let other = tmp.join("other");
        sh(&tmp, &["clone", "--quiet", &url, other.to_str().unwrap()]);
        sh(&other, &["checkout", "--quiet", "vectocode-work"]);
        std::fs::write(other.join("theirs.txt"), "theirs").unwrap();
        sh(&other, &["add", "."]);
        sh(&other, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "theirs"]);
        sh(&other, &["push", "--quiet", "origin", "vectocode-work"]);
        sh(&seed, &["checkout", "--quiet", "-B", "vectocode-work", &m]);
        let w3 = commit("d.txt", "round three");
        let e = push_work_src(&seed, &url, &w3, "vectocode-work", "main", "tok", Some(&w2)).await.unwrap_err();
        assert!(e.contains("could not be replaced"), "{e}");
        assert!(push_work_src(&seed, &url, &w3, "main", "main", "tok", Some(&w2)).await.is_err(), "never the default branch");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // ------------------------------------------------------------ The whole round trip against a pretend GitHub

    use axum::extract::Path as P;
    use axum::http::header::LOCATION;

    static MADE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static ALLOWED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    async fn fake_github(pem: String) -> String {
        use std::sync::atomic::Ordering::SeqCst;
        let r = Router::new()
            .route("/repos/acme-test/new-site", get(|| async { Json(json!({ "full_name": "acme-test/new-site" })) }))
            .route("/user/repos", post(|Json(b): Json<Value>| async move {
                if b["name"] == "old-blog" {
                    return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({ "message": "Repository creation failed.", "errors": [{ "resource": "Repository", "code": "custom", "field": "name", "message": "name already exists on this account" }] }))).into_response();
                }
                if b["private"] != true {
                    return (StatusCode::BAD_REQUEST, Json(json!({ "message": "must be private" }))).into_response();
                }
                MADE.store(true, SeqCst);
                (StatusCode::CREATED, Json(json!({ "full_name": format!("acme-test/{}", b["name"].as_str().unwrap_or("x")), "default_branch": "main" }))).into_response()
            }))
            .route("/app-manifests/{code}/conversions", post(move |P(code): P<String>| {
                let pem = pem.clone();
                async move { if code == "good" { Json(json!({ "id": 42, "slug": "vectobots-code-x", "client_id": "Iv1.abc", "client_secret": "sec", "pem": pem, "name": "VectoBots Code x" })).into_response() } else { (StatusCode::NOT_FOUND, Json(json!({ "message": "Not Found" }))).into_response() } }
            }))
            .route("/login/oauth/access_token", post(|| async { Json(json!({ "access_token": "ghu_user", "expires_in": 28800, "refresh_token": "ghr_x" })) }))
            .route("/user", get(|| async { Json(json!({ "login": "acme-test", "avatar_url": "https://a/x.png" })) }))
            .route("/user/installations", get(|| async { Json(json!({ "installations": [{ "id": 7 }] })) }))
            .route("/user/installations/{id}/repositories", get(|| async {
                let mut list = vec![
                    json!({ "full_name": "acme-test/coaching-site", "id": 1, "private": true, "default_branch": "main", "pushed_at": "2026-11-20T10:00:00Z" }),
                    json!({ "full_name": "acme-test/old-blog", "id": 2, "private": false, "default_branch": "main", "pushed_at": "2024-01-01T10:00:00Z" }),
                    json!({ "full_name": "bad name/x", "id": 3, "private": false, "default_branch": "main", "pushed_at": "" }),
                ];
                if MADE.load(SeqCst) && ALLOWED.load(SeqCst) {
                    list.push(json!({ "full_name": "acme-test/new-site", "id": 4, "private": true, "default_branch": "main", "pushed_at": "" }));
                }
                Json(json!({ "repositories": list }))
            }))
            .route("/app/installations/{id}/access_tokens", post(|headers: axum::http::HeaderMap, Json(b): Json<Value>| async move {
                let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
                if !auth.starts_with("Bearer ey") || (b["repositories"] != json!(["coaching-site"]) && b["repositories"] != json!(["new-site"])) {
                    return (StatusCode::UNAUTHORIZED, Json(json!({ "message": "Bad credentials" }))).into_response();
                }
                Json(json!({ "token": "ghs_repo_only" })).into_response()
            }));
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
        url
    }

    fn location(r: &Response) -> String {
        r.headers().get(LOCATION).and_then(|v| v.to_str().ok()).unwrap_or("").to_string()
    }

    #[tokio::test]
    async fn sign_in_refresh_and_start_a_project() {
        use crate::db::Db;
        use crate::runner::Config;
        // This test points the whole process at its own pretend GitHub, so no other such test runs beside it.
        let _pretend = PRETEND_GITHUB.lock().await;
        let tmp = std::env::temp_dir().join(format!("gh-flow-{}", hex(4)));
        std::fs::create_dir_all(tmp.join("data")).unwrap();
        // A pretend GitHub and a pretend repo to copy.
        let mut rng = rsa::rand_core::OsRng;
        let pem = rsa::RsaPrivateKey::new(&mut rng, 2048).unwrap().to_pkcs1_pem(rsa::pkcs8::LineEnding::LF).unwrap().to_string();
        let fake = fake_github(pem).await;
        let bare = tmp.join("git").join("acme-test").join("coaching-site.git");
        std::fs::create_dir_all(&bare).unwrap();
        sh(&bare, &["init", "--quiet", "--bare", "-b", "main"]);
        let seed = tmp.join("seed");
        std::fs::create_dir_all(&seed).unwrap();
        sh(&seed, &["init", "--quiet", "-b", "main"]);
        std::fs::write(seed.join("index.html"), "hi").unwrap();
        sh(&seed, &["add", "."]);
        sh(&seed, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "first"]);
        sh(&seed, &["push", "--quiet", bare.to_str().unwrap(), "main"]);
        std::fs::write(tmp.join("vault_key"), "k".repeat(48)).unwrap();
        unsafe {
            std::env::set_var("VAULT_KEY_FILE", tmp.join("vault_key"));
            std::env::set_var("GITHUB_WEB_URL", &fake);
            std::env::set_var("GITHUB_API_URL", &fake);
            std::env::set_var("GITHUB_GIT_URL", format!("file://{}", tmp.join("git").display()));
            std::env::remove_var("PUBLIC_URL");
        }
        let db = Db::open(&tmp.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app: AppState = App::new(db, Config { data_dir: tmp.join("data"), workspace: tmp.clone(), user_name: "T".into(), bin_dir: tmp.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() }, None);
        let user = || Extension(Caller::User);
        let q = |kv: &[(&str, &str)]| Query(kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<HashMap<_, _>>());

        // Nothing is set up yet.
        assert_eq!(status(State(app.clone()), user()).await.unwrap().0["state"], "not_set_up");
        // Step 1: the form for GitHub. A Bot cannot ask for it.
        assert!(setup(State(app.clone()), Extension(Caller::Bot), Json(json!({ "origin": "https://box.example.net" }))).await.is_err());
        assert!(setup(State(app.clone()), user(), Json(json!({ "origin": "http://evil.example/x" }))).await.is_err());
        let s = setup(State(app.clone()), user(), Json(json!({ "origin": "https://box.example.net" }))).await.unwrap().0;
        let action = s["action"].as_str().unwrap().to_string();
        let state_word = action.split("state=").nth(1).unwrap().to_string();
        assert!(s["manifest"].as_str().unwrap().contains("https://box.example.net/api/github/callback"));
        // A wrong word, then the right word with a bad code, then the right word and code.
        assert!(location(&created(State(app.clone()), user(), q(&[("code", "good"), ("state", "nope")])).await).contains("github=error"));
        assert!(location(&created(State(app.clone()), user(), q(&[("code", "bad"), ("state", &state_word)])).await).contains("github=error"), "a refused code still spends the word");
        let s = setup(State(app.clone()), user(), Json(json!({ "origin": "https://box.example.net" }))).await.unwrap().0;
        let state_word = s["action"].as_str().unwrap().split("state=").nth(1).unwrap().to_string();
        let r = created(State(app.clone()), user(), q(&[("code", "good"), ("state", &state_word)])).await;
        let to = location(&r);
        assert!(to.contains("/apps/vectobots-code-x/installations/new?state="), "{to}");
        assert_eq!(status(State(app.clone()), user()).await.unwrap().0["state"], "needs_sign_in");
        // The App's key and secret are sealed on disk, not readable in the file.
        let raw = std::fs::read(tmp.join("data").join(FILE)).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("sec") || !String::from_utf8_lossy(&raw).contains("BEGIN RSA"));
        assert!(!raw.windows(14).any(|w| w == b"BEGIN RSA PRIV"));

        // Step 2: GitHub sends the browser back to the callback.
        let st = to.split("state=").nth(1).unwrap().to_string();
        assert!(location(&callback(State(app.clone()), user(), q(&[("code", "abc"), ("state", "nope")])).await).contains("github=error"));
        let r = callback(State(app.clone()), user(), q(&[("code", "abc"), ("state", &st)])).await;
        assert_eq!(location(&r), "/?github=connected");
        let s = status(State(app.clone()), user()).await.unwrap().0;
        assert_eq!(s["state"], "connected");
        assert_eq!(s["login"], "acme-test");
        assert_eq!(s["repos"], 2, "the repo with an odd name is dropped");
        let list = repos(State(app.clone()), user(), q(&[("q", "COACH")])).await.unwrap().0;
        assert_eq!(list["repos"].as_array().unwrap().len(), 1);
        assert_eq!(list["repos"][0]["full_name"], "acme-test/coaching-site");
        // The user token and App key never appear in any answer.
        assert!(!s.to_string().contains("ghu_") && !s.to_string().contains("sec"));
        assert_eq!(refresh(State(app.clone()), user()).await.unwrap().0["count"], 2);

        // Step 3: start a project from a repo, which copies it into its own folder.
        assert!(add_project(State(app.clone()), user(), Json(json!({ "repo": "acme-test/not-allowed" }))).await.is_err());
        assert!(add_project(State(app.clone()), user(), Json(json!({ "repo": "../../etc" }))).await.is_err());
        let p = add_project(State(app.clone()), user(), Json(json!({ "repo": "acme-test/coaching-site", "name": "Coaching site" }))).await.unwrap().0;
        let id = p["id"].as_str().unwrap().to_string();
        let mut state = String::new();
        for _ in 0..100 {
            let all = projects(State(app.clone()), user()).await.unwrap().0;
            state = all["projects"][0]["status"].as_str().unwrap().to_string();
            if state != "copying" {
                assert_eq!(all["projects"][0]["error"], "", "{all}");
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(state, "ready");
        assert!(workspace(&app, &id).join("repo").join("index.html").exists());
        // Pushing the default branch is refused; a Bot cannot push at all.
        assert!(push_project(State(app.clone()), Extension(Caller::Bot), UrlPath(id.clone()), Json(json!({ "branch": "bot/x" }))).await.is_err());
        assert!(push_project(State(app.clone()), user(), UrlPath(id.clone()), Json(json!({ "branch": "main" }))).await.is_err());
        let dir = workspace(&app, &id).join("repo");
        sh(&dir, &["checkout", "--quiet", "-b", "bot/edit"]);
        std::fs::write(dir.join("new.txt"), "x").unwrap();
        sh(&dir, &["add", "."]);
        sh(&dir, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "edit"]);
        let _ = push_project(State(app.clone()), user(), UrlPath(id.clone()), Json(json!({ "branch": "bot/edit" }))).await.unwrap();
        let o = std::process::Command::new("git").args(["branch", "--list"]).current_dir(&bare).output().unwrap();
        assert!(String::from_utf8_lossy(&o.stdout).contains("bot/edit"));
        // What went out is noted in the copy, so the next check does not look at it again.
        let rev = |d: &std::path::Path, r: &str| String::from_utf8(std::process::Command::new("git").args(["rev-parse", r]).current_dir(d).output().unwrap().stdout).unwrap().trim().to_string();
        assert_eq!(rev(&dir, "refs/vectocode/sent/bot/edit"), rev(&dir, "refs/heads/bot/edit"));
        // A failed copy can be tried again; only a failed one.
        assert!(retry_project(State(app.clone()), user(), UrlPath(id.clone())).await.is_err(), "a ready project has nothing to retry");
        set_status(&app, &id, "failed", "pretend");
        let _ = retry_project(State(app.clone()), user(), UrlPath(id.clone())).await.unwrap();
        for _ in 0..100 {
            if projects(State(app.clone()), user()).await.unwrap().0["projects"][0]["status"] == "ready" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(projects(State(app.clone()), user()).await.unwrap().0["projects"][0]["status"], "ready");
        // Removing a project removes only its folder.
        let _ = remove_project(State(app.clone()), user(), UrlPath(id.clone())).await.unwrap();
        assert!(!workspace(&app, &id).exists());
        assert!(remove_project(State(app.clone()), user(), UrlPath("../../x".into())).await.is_err());

        // A starter project gets its own private repo. Not allowed on the install yet: it says so and remembers the repo.
        sh(&seed, &["checkout", "--quiet", "-b", "vectocode-work"]);
        std::fs::write(seed.join("starter.html"), "s").unwrap();
        sh(&seed, &["add", "."]);
        sh(&seed, &["-c", "user.name=t", "-c", "user.email=t@t", "commit", "--quiet", "-m", "starter files"]);
        let bare2 = tmp.join("git").join("acme-test").join("new-site.git");
        std::fs::create_dir_all(&bare2).unwrap();
        sh(&bare2, &["init", "--quiet", "--bare", "-b", "main"]);
        assert!(create_repo_for(&app, "aa11", "bad name", &seed, "main").await.is_err());
        // A taken name gets a number after it, and the row is tied to this person's sign-in.
        let taken = create_repo_for(&app, "bb22", "old-blog", &seed, "main").await.unwrap().0;
        assert_eq!(taken["repo"], "acme-test/old-blog-2", "{taken}");
        assert_eq!(taken["state"], "needs_allow");
        let _ = with_store(&app, |c| c.execute("DELETE FROM pending_links WHERE vc_id = 'bb22'", []));
        let first = create_repo_for(&app, "aa11", "new-site", &seed, "vectocode-work").await.unwrap().0;
        assert_eq!(first["state"], "needs_allow", "{first}");
        assert_eq!(first["repo"], "acme-test/new-site");
        assert!(first["allow_url"].as_str().unwrap().ends_with("/settings/installations"));
        let o = std::process::Command::new("git").args(["log", "--oneline", "main"]).current_dir(&bare2).output().unwrap();
        assert!(!o.status.success() || o.stdout.is_empty(), "nothing is sent before GitHub allows the repo");
        ALLOWED.store(true, std::sync::atomic::Ordering::SeqCst);
        let second = create_repo_for(&app, "aa11", "ignored-now", &seed, "vectocode-work").await.unwrap().0;
        assert_eq!(second["state"], "copying", "{second}");
        assert_eq!(second["repo"], "acme-test/new-site", "the second tap uses the repo already made");
        let o = std::process::Command::new("git").args(["log", "--oneline", "main"]).current_dir(&bare2).output().unwrap();
        assert!(String::from_utf8_lossy(&o.stdout).contains("starter files"), "the work branch (where starter files and saves live) reached the new repo: {}", String::from_utf8_lossy(&o.stdout));
        let rev = |d: &std::path::Path, r: &str| String::from_utf8(std::process::Command::new("git").args(["rev-parse", r]).current_dir(d).output().unwrap().stdout).unwrap().trim().to_string();
        assert_eq!(rev(&seed, "refs/vectocode/sent/main"), rev(&seed, "refs/heads/vectocode-work"), "the first send is noted too");
        let all = projects(State(app.clone()), user()).await.unwrap().0;
        assert!(all["projects"].as_array().unwrap().iter().any(|p| p["repo"] == "acme-test/new-site"));
        assert!(with_store(&app, |c| c.query_row("SELECT count(*) FROM pending_links", [], |r| r.get::<_, i64>(0)).unwrap()).unwrap() == 0);

        // Signing out forgets the person but keeps the App.
        let _ = disconnect(State(app.clone()), user()).await.unwrap();
        assert_eq!(status(State(app.clone()), user()).await.unwrap().0["state"], "needs_sign_in");
        assert_eq!(repos(State(app.clone()), user(), q(&[])).await.unwrap().0["repos"].as_array().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
