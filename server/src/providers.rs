//! AI providers: where a Bot's thinking comes from. Each Bot picks one.
//!
//! Two kinds:
//! - Sign-in: the harness uses the account it is signed in to on this server
//!   (`claude login` for a Claude subscription, `codex login` for a ChatGPT subscription).
//! - API key: the Bot runs on Claude Code, pointed at an Anthropic-compatible endpoint
//!   (Anthropic, DeepSeek, OpenRouter, or any you add). The key is a systemd credential
//!   that only botd reads. Bots never see it: botd forwards their requests and adds the
//!   key itself (see `forward` below), so a Bot only holds its usual one-run token.
//!
//! A key can also be added in the app: it is saved encrypted as a file under `$DATA_DIR/keys/`
//! (owner-only permissions, never in the database, never sent back out). The encryption key is the
//! same `plugins_key` credential the plugins use, which a Bot can't read. With no such key on the
//! server, adding keys in the app is off.
//!
//! Add more providers in `$DATA_DIR/providers.json` (same fields as `BUILT_IN`).
//! It holds no secrets: only the name of the credential that does.

use crate::adapters::ModelOption;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, OnceLock, RwLock};

#[derive(Clone, Deserialize, Serialize)]
pub struct Provider {
    pub id: String,
    pub label: String,
    /// The harness that runs the Bot: "claude", "codex", "agy", or "pi".
    pub harness: String,
    /// One plain sentence for the picker.
    #[serde(default)]
    pub note: String,
    /// "openai" = the provider speaks the OpenAI-style chat API and botd translates for Claude Code
    /// (see openai_bridge.rs). Anything else (or none) = it speaks Anthropic's API directly.
    #[serde(default, skip_serializing)]
    pub api: Option<String>,
    /// Added from the app (not built in, not hand-written in providers.json).
    #[serde(default, skip_serializing)]
    pub custom: bool,
    /// API key providers only: the Anthropic-compatible endpoint, e.g. "https://api.anthropic.com".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// How the key is sent: "x-api-key" or "bearer".
    #[serde(default, skip_serializing)]
    pub auth: Option<String>,
    /// Name of the systemd credential that holds the key, e.g. "deepseek_api_key".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
    /// Models to offer. Empty = the harness's own list.
    #[serde(default)]
    pub models: Vec<ProviderModel>,
    /// Model for Claude Code's small background jobs (titles, summaries). Needed when
    /// the endpoint doesn't know Claude's model names.
    #[serde(default, skip_serializing)]
    pub small_model: Option<String>,
    /// List prices in USD per million tokens, by model id. Claude Code prices every run as
    /// if it were a Claude model, so for other models botd works the cost out from these.
    #[serde(default, skip_serializing)]
    pub prices: HashMap<String, Price>,
    /// Cheaper hours, if the provider has them.
    #[serde(default, skip_serializing)]
    pub off_peak: Option<OffPeak>,
    /// The built-in "local" provider: its address is chosen in the app (see local_models.rs).
    #[serde(default, skip_serializing)]
    pub local: bool,
}

#[derive(Clone, Copy, Deserialize, Debug, PartialEq)]
pub struct Price {
    /// Input not read from the cache (cache writes are billed like this too, unless `cache_write` is set).
    pub input: f64,
    pub cache_read: f64,
    #[serde(default)]
    pub cache_write: Option<f64>,
    pub output: f64,
}

/// Prices are multiplied by `factor` outside the peak hours.
#[derive(Clone, Deserialize)]
pub struct OffPeak {
    pub factor: f64,
    /// [start, end) hours in UTC, e.g. [[1, 4], [6, 10]].
    pub peak_hours_utc: Vec<[u32; 2]>,
    /// Peak hours apply Monday to Friday only.
    #[serde(default)]
    pub weekdays_only: bool,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct ProviderModel {
    pub id: String,
    pub label: String,
}

impl Provider {
    pub fn uses_key(&self) -> bool {
        self.base_url.is_some() || self.local
    }

    pub fn is_openai(&self) -> bool {
        self.api.as_deref() == Some("openai")
    }
}

/// Model ids for DeepSeek and OpenRouter come from their own Claude Code guides
/// (Nov 2026). Any other model can be typed in the app ("Other model...").
const BUILT_IN: &str = r#"[
  { "id": "anthropic-api", "label": "Anthropic API key", "harness": "claude",
    "note": "Claude models, paid from your Anthropic API credits.",
    "base_url": "https://api.anthropic.com", "auth": "x-api-key", "credential": "anthropic_api_key" },
  { "id": "claude-sub", "label": "Claude subscription", "harness": "claude",
    "note": "Claude models, through the Claude account signed in on the server (claude login)." },
  { "id": "chatgpt-sub", "label": "ChatGPT subscription", "harness": "codex",
    "note": "OpenAI GPT models on Codex, through the ChatGPT account signed in on the server (codex login)." },
  { "id": "antigravity-sub", "label": "Antigravity subscription", "harness": "agy",
    "note": "Gemini and Claude models on Antigravity, through the Google account signed in on the server (agy)." },
  { "id": "deepseek", "label": "DeepSeek API", "harness": "claude",
    "note": "DeepSeek models on Claude Code, paid from your DeepSeek API balance.",
    "base_url": "https://api.deepseek.com/anthropic", "auth": "bearer", "credential": "deepseek_api_key",
    "models": [
      { "id": "deepseek-v4-pro", "label": "DeepSeek V4 Pro" },
      { "id": "deepseek-flash", "label": "DeepSeek Flash" }
    ],
    "small_model": "deepseek-flash",
    "prices": {
      "deepseek-flash": { "input": 0.30, "cache_read": 0.006, "output": 1.20 },
      "deepseek-v4-flash": { "input": 0.30, "cache_read": 0.006, "output": 1.20 },
      "deepseek-v4-pro": { "input": 1.32, "cache_read": 0.044, "output": 3.96 }
    },
    "off_peak": { "factor": 0.5, "peak_hours_utc": [[1, 4], [6, 10]], "weekdays_only": true } },
  { "id": "openrouter", "label": "OpenRouter API", "harness": "claude",
    "note": "Many models (Claude, GPT, DeepSeek, and more) on Claude Code, paid from your OpenRouter balance.",
    "base_url": "https://openrouter.ai/api", "auth": "bearer", "credential": "openrouter_api_key",
    "models": [
      { "id": "~anthropic/claude-sonnet-latest", "label": "Claude Sonnet (latest)" },
      { "id": "~anthropic/claude-opus-latest", "label": "Claude Opus (latest)" }
    ],
    "small_model": "~anthropic/claude-haiku-latest" },
  { "id": "local", "label": "Local model", "harness": "claude", "local": true,
    "note": "Ollama or another server on your own computer or network. No AI bill, and often weaker than Claude or GPT." },
  { "id": "pi", "label": "Pi (its own settings)", "harness": "pi",
    "note": "Whatever Pi is set up to use on the server." }
]"#;

fn leak(p: Provider) -> &'static Provider {
    Box::leak(Box::new(p))
}

/// The providers now on this server. Providers added or removed from the app change this list while botd runs.
static REG: LazyLock<RwLock<Vec<&'static Provider>>> =
    LazyLock::new(|| RwLock::new(serde_json::from_str::<Vec<Provider>>(BUILT_IN).expect("built-in providers").into_iter().map(leak).collect()));

/// The server's data folder, as given to `load`. None before `load` ran (tests that never loaded).
pub fn data_dir() -> Option<std::path::PathBuf> {
    KEYS_DIR.get().and_then(|k| k.parent()).map(|p| p.to_path_buf())
}

/// Loads the built-in providers, `providers.json` and the ones added from the app. Call once at startup.
pub fn load(data_dir: &std::path::Path) {
    let all = load_all(data_dir);
    *REG.write().unwrap_or_else(|e| e.into_inner()) = all.into_iter().map(leak).collect();
    let _ = KEYS_DIR.set(data_dir.join("keys"));
}

/// Every provider the folder holds. It reads `providers-app.json` from this folder itself: the global data
/// folder is not set yet when this runs at startup (it was, once, why providers added in the app were forgotten at each restart).
fn load_all(data_dir: &std::path::Path) -> Vec<Provider> {
    let mut all: Vec<Provider> = serde_json::from_str(BUILT_IN).expect("built-in providers");
    let file = data_dir.join("providers.json");
    if let Ok(text) = std::fs::read_to_string(&file) {
        match serde_json::from_str::<Vec<Provider>>(&text) {
            Ok(extra) => {
                for p in extra {
                    if p.local {
                        eprintln!("providers.json: skipped \"{}\": the local model entry is built in", p.id);
                        continue;
                    }
                    if let Err(e) = check(&p) {
                        eprintln!("providers.json: skipped \"{}\": {e}", p.id);
                        continue;
                    }
                    all.retain(|x| x.id != p.id); // a file entry replaces a built-in one
                    all.push(p);
                }
            }
            Err(e) => eprintln!("providers.json is not valid, so only built-in providers are on: {e}"),
        }
    }
    for p in app_added(data_dir) {
        all.retain(|x| x.id != p.id);
        all.push(p);
    }
    all
}

fn check(p: &Provider) -> Result<(), String> {
    if p.id.is_empty() || !p.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("id must be letters, digits, - or _".into());
    }
    if crate::adapters::get(&p.harness).is_none() {
        return Err(format!("unknown harness \"{}\"", p.harness));
    }
    if !matches!(p.api.as_deref(), None | Some("anthropic" | "openai")) {
        return Err("api must be \"anthropic\" or \"openai\"".into());
    }
    if p.is_openai() && p.models.is_empty() {
        return Err("an OpenAI-style provider needs at least one model".into());
    }
    if let Some(url) = &p.base_url {
        if p.harness != "claude" {
            return Err("API key providers run on Claude Code: set harness to \"claude\"".into());
        }
        if !url.starts_with("https://") {
            return Err("base_url must start with https://".into());
        }
        if !matches!(p.auth.as_deref(), Some("x-api-key" | "bearer")) {
            return Err("auth must be \"x-api-key\" or \"bearer\"".into());
        }
        let cred = p.credential.as_deref().unwrap_or("");
        if cred.is_empty() || !cred.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            return Err("credential must be a credential name like \"my_api_key\"".into());
        }
    }
    Ok(())
}

pub fn all() -> Vec<&'static Provider> {
    REG.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn get(id: &str) -> Option<&'static Provider> {
    all().into_iter().find(|p| p.id == id)
}

/// The provider a Bot uses: its own choice, else the server default for its harness.
pub fn of(bot_provider: Option<&str>, harness: &str) -> Option<&'static Provider> {
    if let Some(p) = bot_provider.and_then(get) {
        return Some(p);
    }
    let default = crate::env("DEFAULT_PROVIDER", "");
    if let Some(p) = get(&default).filter(|p| p.harness == harness) {
        return Some(p);
    }
    all().into_iter().find(|p| p.harness == harness && !p.uses_key())
}

static KEYS_DIR: OnceLock<std::path::PathBuf> = OnceLock::new();

/// Reads a key: the systemd credential first, then a key added in the app. None if neither exists.
pub fn credential(name: &str) -> Option<String> {
    system_credential(name).or_else(|| KEYS_DIR.get().and_then(|d| app_store_read(d, name)))
}

/// Reads a systemd credential (`LoadCredentialEncrypted=`).
fn system_credential(name: &str) -> Option<String> {
    let dir = std::env::var("CREDENTIALS_DIRECTORY").ok()?;
    let s = std::fs::read_to_string(std::path::Path::new(&dir).join(name)).ok()?;
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Where a provider's key comes from: "server" (systemd credential), "app" (added in the app), or None.
pub fn key_source(p: &Provider) -> Option<&'static str> {
    let cred = p.credential.as_deref()?;
    if system_credential(cred).is_some() {
        Some("server")
    } else if KEYS_DIR.get().and_then(|d| app_store_read(d, cred)).is_some() {
        Some("app")
    } else {
        None
    }
}

// The app key store: one file per credential name under `$DATA_DIR/keys/` (dir 0700, files 0600).
// Names are checked by `check` (letters, digits, - and _), so they can't escape the folder.

const MAGIC: &[u8] = b"SBKEY1\0";

/// Whether the server has its encryption key, so keys can be added in the app.
pub fn keys_in_app() -> bool {
    crate::plugins::load_key().is_some()
}

fn app_store_read(dir: &std::path::Path, name: &str) -> Option<String> {
    store_read(dir, name, crate::plugins::load_key().as_ref())
}

/// Reads a key. Encrypted files need the master key. An old plaintext file is returned once and
/// re-written encrypted (only if there is a master key).
fn store_read(dir: &std::path::Path, name: &str, master: Option<&[u8; 32]>) -> Option<String> {
    let master = master?;
    let bytes = std::fs::read(dir.join(name)).ok()?;
    let text = if let Some(sealed) = bytes.strip_prefix(MAGIC) {
        String::from_utf8(crate::plugins::open(master, sealed)?).ok()?
    } else {
        let t = String::from_utf8(bytes).ok()?;
        let t = t.trim().to_string();
        if !t.is_empty() {
            let _ = store_write(dir, name, &t, Some(master));
        }
        t
    };
    Some(text.trim().to_string()).filter(|s| !s.is_empty())
}

fn store_write(dir: &std::path::Path, name: &str, key: &str, master: Option<&[u8; 32]>) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let fail = |_: std::io::Error| "Couldn't save the key on the server.".to_string();
    let Some(master) = master else { return Err(NO_MASTER.into()) };
    let data = [MAGIC, &crate::plugins::seal(master, key.as_bytes())].concat();
    std::fs::create_dir_all(dir).map_err(fail)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(fail)?;
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let tmp = dir.join(format!(".{name}.{}.tmp", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).map_err(fail)?;
    f.write_all(&data).and_then(|_| f.sync_all()).map_err(fail)?;
    std::fs::rename(&tmp, dir.join(name)).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        fail(e)
    })
}

// Per-person keys for team seats. One sealed file per (seat, provider) under `$DATA_DIR/seat-keys/`, written by the same
// code and the same encryption key as the provider keys above. Never listed, never returned: only `seat_key_read` opens one.

/// The master key. Tests may set their own for the thread (the real one comes from the server's credential).
#[cfg(feature = "saas")]
fn master() -> Option<[u8; 32]> {
    #[cfg(test)]
    if let Some(m) = TEST_MASTER.with(|m| m.get()) {
        return Some(m);
    }
    crate::plugins::load_key()
}

#[cfg(all(test, feature = "saas"))]
thread_local! {
    static TEST_MASTER: std::cell::Cell<Option<[u8; 32]>> = const { std::cell::Cell::new(None) };
}

/// Tests: this thread has an encryption key.
#[cfg(all(test, feature = "saas"))]
pub fn use_master_for_test() {
    TEST_MASTER.with(|m| m.set(Some([7u8; 32])));
}

/// The file name for one seat's key on one provider: a hash, so it names neither the person nor the provider.
#[cfg(feature = "saas")]
fn seat_key_name(seat_id: &str, provider_id: &str) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(format!("seat-key:{seat_id}:{provider_id}").as_bytes());
    format!("sk_{}", h.iter().take(16).map(|b| format!("{b:02x}")).collect::<String>())
}

/// One folder per person under `seat-keys/`, named by a hash of the seat id, so removing a person removes everything of theirs.
#[cfg(feature = "saas")]
fn seat_key_dir(data_dir: &std::path::Path, seat_id: &str) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(format!("seat-dir:{seat_id}").as_bytes());
    data_dir.join("seat-keys").join(format!("p_{}", h.iter().take(16).map(|b| format!("{b:02x}")).collect::<String>()))
}

/// Deletes every key of one person: the whole folder, for any provider (even one no longer in `providers.json`).
#[cfg(feature = "saas")]
pub fn seat_keys_delete_all(data_dir: &std::path::Path, seat_id: &str) -> Result<(), String> {
    match std::fs::remove_dir_all(seat_key_dir(data_dir, seat_id)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Couldn't remove the keys on the server.".into()),
    }
}

/// Whether the server can keep per-person keys (it has its encryption key).
#[cfg(feature = "saas")]
pub fn seat_keys_ready() -> bool {
    master().is_some()
}

#[cfg(feature = "saas")]
pub fn seat_key_save(data_dir: &std::path::Path, seat_id: &str, provider_id: &str, key: &str) -> Result<(), String> {
    store_write(&seat_key_dir(data_dir, seat_id), &seat_key_name(seat_id, provider_id), key, master().as_ref())
}

#[cfg(feature = "saas")]
pub fn seat_key_read(data_dir: &std::path::Path, seat_id: &str, provider_id: &str) -> Option<String> {
    store_read(&seat_key_dir(data_dir, seat_id), &seat_key_name(seat_id, provider_id), master().as_ref())
}

#[cfg(feature = "saas")]
pub fn seat_key_exists(data_dir: &std::path::Path, seat_id: &str, provider_id: &str) -> bool {
    seat_key_dir(data_dir, seat_id).join(seat_key_name(seat_id, provider_id)).is_file()
}

#[cfg(feature = "saas")]
pub fn seat_key_delete(data_dir: &std::path::Path, seat_id: &str, provider_id: &str) -> Result<(), String> {
    store_delete(&seat_key_dir(data_dir, seat_id), &seat_key_name(seat_id, provider_id))
}

/// The probe for a person's key. Tests: a key that starts with "bad-" is refused, any other is accepted, nothing goes on the network.
#[cfg(feature = "saas")]
pub async fn seat_key_probe(p: &Provider, key: &str) -> Probe {
    #[cfg(test)]
    {
        let _ = p;
        return if key.starts_with("bad-") { Probe::Refused } else { Probe::Accepted };
    }
    #[cfg(not(test))]
    probe(p.base_url.as_deref().unwrap_or(""), p.auth.as_deref(), key).await
}

pub const NO_MASTER: &str = "Adding keys in the app is off until the server has its encryption key (see docs/providers.md).";

fn store_delete(dir: &std::path::Path, name: &str) -> Result<(), String> {
    match std::fs::remove_file(dir.join(name)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Couldn't remove the key on the server.".into()),
    }
}

/// Why a key typed in the app is not acceptable, or the cleaned key.
pub fn clean_key(raw: &str) -> Result<String, &'static str> {
    let k = raw.trim();
    if k.is_empty() {
        Err("Paste the key first.")
    } else if k.chars().count() > 500 {
        Err("That key is too long.")
    } else if k.chars().any(char::is_whitespace) {
        Err("A key has no spaces or line breaks. Paste just the key.")
    } else {
        Ok(k.to_string())
    }
}

/// Saves a key added in the app. The provider must use a key.
pub fn save_key(p: &Provider, key: &str) -> Result<(), String> {
    let (Some(cred), Some(dir)) = (&p.credential, KEYS_DIR.get()) else { return Err("This provider doesn't use a key.".into()) };
    store_write(dir, cred, key, crate::plugins::load_key().as_ref())
}

/// Saves a key under a plain credential name (voice providers have no entry in the provider list).
pub fn save_named_key(cred: &str, key: &str) -> Result<(), String> {
    let Some(dir) = KEYS_DIR.get() else { return Err(NO_MASTER.into()) };
    if cred.is_empty() || !cred.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
        return Err("Bad key name.".into());
    }
    store_write(dir, cred, key, crate::plugins::load_key().as_ref())
}

/// Removes a key saved with `save_named_key`. A key from the server can't be removed here.
pub fn remove_named_key(cred: &str) -> Result<(), String> {
    let Some(dir) = KEYS_DIR.get() else { return Err(NO_MASTER.into()) };
    if system_credential(cred).is_some() {
        return Err("This key is set up on the server, so it can't be removed from the app.".into());
    }
    store_delete(dir, cred)
}

/// Where a named key comes from: "server", "app" or None.
pub fn named_key_source(cred: &str) -> Option<&'static str> {
    if system_credential(cred).is_some() {
        Some("server")
    } else if KEYS_DIR.get().and_then(|d| app_store_read(d, cred)).is_some() {
        Some("app")
    } else {
        None
    }
}

/// Removes a key added in the app. A key from the server can't be removed here.
pub fn remove_key(p: &Provider) -> Result<(), String> {
    let (Some(cred), Some(dir)) = (&p.credential, KEYS_DIR.get()) else { return Err("This provider doesn't use a key.".into()) };
    if system_credential(cred).is_some() {
        return Err("This key is set up on the server, so it can't be removed from the app.".into());
    }
    store_delete(dir, cred)
}

#[derive(Debug, PartialEq)]
pub enum Probe {
    Accepted,
    Refused,
    Unreachable,
}

/// One cheap request (list models) to see whether the provider accepts the key.
/// Only 401 and 403 count as refused: some endpoints have no models route.
pub async fn probe(base_url: &str, auth: Option<&str>, key: &str) -> Probe {
    let client = match reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).redirect(reqwest::redirect::Policy::none()).build() {
        Ok(c) => c,
        Err(_) => return Probe::Unreachable,
    };
    // An address that already ends in its version (".../v1", ".../v4", ".../v1beta/openai") needs only "/models".
    let base = base_url.trim_end_matches('/');
    let last = base.rsplit('/').next().unwrap_or("");
    let versioned = last == "openai" || (last.starts_with('v') && last[1..].starts_with(|c: char| c.is_ascii_digit()));
    let url = if versioned { format!("{base}/models") } else { format!("{base}/v1/models") };
    let req = client.get(url);
    let req = match auth {
        Some("bearer") => req.bearer_auth(key),
        _ => req.header("x-api-key", key).header("anthropic-version", "2023-06-01"),
    };
    match req.send().await {
        Ok(r) if matches!(r.status().as_u16(), 401 | 403) => Probe::Refused,
        // 2xx is a yes; 404/405 mean the endpoint has no models route. Anything else (400, 429, 5xx, a redirect) says nothing about the key.
        Ok(r) if r.status().is_success() || matches!(r.status().as_u16(), 404 | 405) => Probe::Accepted,
        Ok(_) | Err(_) => Probe::Unreachable,
    }
}

/// Why a provider can't be used right now, in plain words. None = ready.
pub fn not_ready(p: &Provider) -> Option<String> {
    if !crate::adapters::installed().contains(&p.harness.as_str()) {
        return Some(if crate::adapters::get(&p.harness).is_some_and(|a| a.bin() == "pi") && crate::adapters::review_on() {
            "Pi can't stop and ask you before risky actions, so it is off while approvals are on.".into()
        } else {
            format!("{} isn't installed on the server.", harness_name(&p.harness))
        });
    }
    if p.local && crate::local_models::url().is_none() {
        return Some("Add the address first.".to_string());
    }
    if p.local && crate::local_models::names().is_empty() {
        return Some("Test the address so there is a model to use.".to_string());
    }
    if let Some(cred) = &p.credential
        && credential(cred).is_none()
    {
        return Some("No key added yet.".to_string());
    }
    None
}

pub fn harness_name(h: &str) -> &str {
    match h {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "agy" => "Antigravity",
        "pi" => "Pi",
        other => other,
    }
}

/// Models to offer for a provider: its own list, or its harness's.
pub fn models(p: &Provider) -> Vec<ModelOption> {
    if p.local {
        // Found by the last test of the address. Local models have no effort levels.
        return crate::local_models::names().into_iter().map(|n| ModelOption { label: n.clone(), id: n, efforts: vec![], aliases: vec![] }).collect();
    }
    if p.models.is_empty() {
        return crate::adapters::models(&p.harness);
    }
    // Only harnesses that accept a separate `--effort` flag offer effort levels.
    let efforts: Vec<String> = if crate::adapters::supports_effort(&p.harness) {
        ["low", "medium", "high", "xhigh", "max"].map(String::from).into()
    } else {
        vec![]
    };
    p.models
        .iter()
        .map(|m| ModelOption { id: m.id.clone(), label: m.label.clone(), efforts: efforts.clone(), aliases: vec![] })
        .collect()
}

/// Settings a run needs for this provider. The key itself is never among them.
/// `proxy_url` is where botd forwards this Bot's requests; `token` is the Bot's run token.
pub fn run_env(p: &Provider, model: Option<&str>, proxy_url: &str, token: &str) -> HashMap<String, String> {
    let mut env = HashMap::new();
    if !p.uses_key() {
        return env; // sign-in: the harness uses its own login
    }
    env.insert("ANTHROPIC_BASE_URL".into(), proxy_url.into());
    env.insert("ANTHROPIC_AUTH_TOKEN".into(), token.into());
    env.insert("ANTHROPIC_API_KEY".into(), String::new());
    // A Claude sign-in token on the server must not win over the provider.
    env.insert("CLAUDE_CODE_OAUTH_TOKEN".into(), String::new());
    if p.local {
        // The endpoint doesn't know Claude's names: map every tier (and the small jobs) to the chosen model.
        if let Some(main) = model.map(String::from).or_else(|| crate::local_models::names().into_iter().next()) {
            for k in ["ANTHROPIC_MODEL", "ANTHROPIC_DEFAULT_OPUS_MODEL", "ANTHROPIC_DEFAULT_SONNET_MODEL", "ANTHROPIC_DEFAULT_FABLE_MODEL", "ANTHROPIC_DEFAULT_HAIKU_MODEL", "ANTHROPIC_SMALL_FAST_MODEL", "CLAUDE_CODE_SUBAGENT_MODEL"] {
                env.insert(k.into(), main.clone());
            }
        }
        return env;
    }
    if let Some(small) = &p.small_model {
        env.insert("ANTHROPIC_DEFAULT_HAIKU_MODEL".into(), small.clone());
        env.insert("ANTHROPIC_SMALL_FAST_MODEL".into(), small.clone());
    }
    // Endpoints that don't know Claude's names: map every tier to the chosen model.
    if !p.models.is_empty() {
        let main = model.map(String::from).unwrap_or_else(|| p.models[0].id.clone());
        for k in ["ANTHROPIC_MODEL", "ANTHROPIC_DEFAULT_OPUS_MODEL", "ANTHROPIC_DEFAULT_SONNET_MODEL", "ANTHROPIC_DEFAULT_FABLE_MODEL", "CLAUDE_CODE_SUBAGENT_MODEL"] {
            env.insert(k.into(), main.clone());
        }
    }
    env
}

/// What a run cost on this provider. `harness_cost` is what the harness reported.
/// - Models with a price list here: worked out from the tokens (Claude Code's own figure uses
///   Claude prices, which made a few seconds on DeepSeek Flash look like dollars).
/// - Anthropic itself, or a Claude model elsewhere: the harness's figure is right.
/// - Anything else on an API key: unknown (None) rather than a wrong number.
pub fn cost(p: &Provider, run_model: Option<&str>, u: &crate::adapters::Usage, at_ms: i64) -> Option<f64> {
    if p.local {
        // Free only on this computer, a home network, a tailnet or a .local name. Another address could be a paid cloud.
        return crate::local_models::url().is_none_or(|u| crate::local_models::is_free_host(&u)).then_some(0.0);
    }
    if !p.uses_key() {
        return u.cost_usd; // sign-in: the plan pays (the harness says None)
    }
    let names = [u.model.as_deref(), run_model];
    if let Some(price) = names.into_iter().flatten().find_map(|m| price_of(p, m)) {
        let factor = p.off_peak.as_ref().filter(|o| !is_peak(o, at_ms)).map(|o| o.factor).unwrap_or(1.0);
        let fresh = u.input_tokens.saturating_sub(u.cache_read_tokens + u.cache_write_tokens) as f64;
        let usd = (fresh * price.input
            + u.cache_read_tokens as f64 * price.cache_read
            + u.cache_write_tokens as f64 * price.cache_write.unwrap_or(price.input)
            + u.output_tokens as f64 * price.output)
            / 1_000_000.0;
        return Some(usd * factor);
    }
    let claude = |m: &str| m.starts_with("claude") || m.contains("anthropic/") || m.contains("anthropic.claude");
    if p.id == "anthropic-api" || names.into_iter().flatten().next().is_some_and(claude) {
        return u.cost_usd;
    }
    None
}

/// True when a run of this Bot's model on this provider gets a dollar cost (see `cost`). A seat's daily limit needs one.
/// `model` is the Bot's own model; None means the provider's default.
#[cfg(feature = "saas")]
pub fn price_known(p: &Provider, model: Option<&str>) -> bool {
    if !p.uses_key() {
        return false;
    }
    if p.id == "anthropic-api" {
        return true;
    }
    let Some(m) = model.map(str::to_string).filter(|m| !m.trim().is_empty()).or_else(|| default_model(p)) else { return false };
    let claude = m.starts_with("claude") || m.contains("anthropic/") || m.contains("anthropic.claude");
    claude || price_of(p, &m).is_some()
}

/// The price for a model id, ignoring Claude Code's "[1m]" suffix and letter case.
fn price_of(p: &Provider, model: &str) -> Option<Price> {
    let m = model.trim().to_lowercase();
    let m = m.strip_suffix("[1m]").unwrap_or(&m);
    p.prices.iter().find(|(k, _)| k.to_lowercase() == m).map(|(_, v)| *v)
}

fn is_peak(o: &OffPeak, at_ms: i64) -> bool {
    use chrono::{Datelike, Timelike};
    let t = chrono::DateTime::from_timestamp_millis(at_ms).unwrap_or_default();
    if o.weekdays_only && t.weekday().number_from_monday() > 5 {
        return false;
    }
    o.peak_hours_utc.iter().any(|[a, b]| (*a..*b).contains(&t.hour()))
}

/// API-equivalent cost estimate (USD) for subscription runs whose CLI does not report a dollar figure.
/// Used only to display estimated value covered by plans on Costs, never counted as paid API spend.
pub fn estimate_plan_cost(harness: &str, model: Option<&str>, input_tokens: u64, output_tokens: u64, cache_read_tokens: u64) -> Option<f64> {
    if input_tokens == 0 && output_tokens == 0 {
        return None;
    }
    let m = model.unwrap_or("").trim().to_ascii_lowercase();
    let (in_rate, cache_rate, out_rate) = if harness == "agy" || m.starts_with("gemini") {
        if m.contains("hydrogen") || m.contains("flash") || m.contains("lite") {
            (0.30, 0.075, 2.50)
        } else if m.contains("carbon") || m.contains("pro") || m.contains("orchestrator") {
            (1.25, 0.31, 10.0)
        } else {
            (2.00, 0.50, 12.0)
        }
    } else if harness == "codex" || m.starts_with("gpt-") {
        if m.contains("terra") || m.contains("mini") || m.contains("nano") {
            (0.40, 0.10, 1.60)
        } else if m.contains("astra") || m.contains("pro") {
            (10.0, 2.50, 40.0)
        } else {
            (2.50, 0.625, 10.0)
        }
    } else if harness == "claude" || m.starts_with("claude") {
        if m.contains("opus") {
            (15.0, 1.50, 75.0)
        } else if m.contains("haiku") {
            (0.80, 0.08, 4.00)
        } else {
            (3.00, 0.30, 15.0)
        }
    } else {
        return None;
    };
    let fresh = input_tokens.saturating_sub(cache_read_tokens) as f64;
    let usd = (fresh * in_rate + cache_read_tokens as f64 * cache_rate + output_tokens as f64 * out_rate) / 1_000_000.0;
    Some(usd)
}

/// The default model for a run when the Bot has none: needed for endpoints that
/// don't know Claude's names.
pub fn default_model(p: &Provider) -> Option<String> {
    if p.local {
        return crate::local_models::names().into_iter().next();
    }
    p.models.first().map(|m| m.id.clone())
}

// Forwarding: a Bot's Claude Code talks to botd, botd talks to the provider with the key.

/// Request headers that are not passed on: the Bot's token, and hop-by-hop headers.
const DROP: &[&str] = &["host", "authorization", "x-api-key", "content-length", "connection", "accept-encoding", "transfer-encoding", "keep-alive", "proxy-authorization", "te", "upgrade"];

/// The only paths a Bot may reach on a local model server (Ollama's own /api/delete, /api/pull and the like stay closed).
pub fn local_path_ok(path: &str) -> bool {
    matches!(path.trim_start_matches('/'), "v1/messages" | "v1/messages/count_tokens" | "v1/models")
}

/// Sends one request from a Bot to its provider, adding the key. Streams the answer back.
pub async fn forward(
    p: &Provider,
    key_override: Option<String>,
    method: axum::http::Method,
    path: &str,
    query: Option<&str>,
    headers: &axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    static LOCAL_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    // The local address was checked once; a redirect could lead anywhere (169.254.169.254 too), so it is never followed.
    let client = if p.local {
        LOCAL_CLIENT.get_or_init(|| reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).build().unwrap())
    } else {
        CLIENT.get_or_init(|| reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(20)).build().unwrap())
    };

    let fail = |code: StatusCode, msg: String| {
        // Same shape as an Anthropic error, so Claude Code shows the message.
        let body = serde_json::json!({ "type": "error", "error": { "type": "api_error", "message": msg } });
        (code, axum::Json(body)).into_response()
    };
    let (base, key, auth) = if p.local {
        let Some(base) = crate::local_models::url() else {
            return fail(StatusCode::SERVICE_UNAVAILABLE, "No local model address is set up yet.".into());
        };
        if let Err(e) = crate::local_models::check_resolved(&base).await {
            return fail(StatusCode::BAD_REQUEST, e);
        }
        (base, credential(crate::local_models::KEY_NAME).unwrap_or_default(), Some("bearer")) // the key is optional here
    } else {
        let (Some(base), Some(cred)) = (&p.base_url, &p.credential) else {
            return fail(StatusCode::BAD_REQUEST, format!("{} is a sign-in provider, not an API key one.", p.label));
        };
        // A team member's own key (seat runs on that person's own Bots) replaces the owner's key; nothing else does.
        let Some(key) = key_override.or_else(|| credential(cred)) else {
            return fail(StatusCode::SERVICE_UNAVAILABLE, format!("The {cred} key isn't set up on the server yet."));
        };
        (base.clone(), key, p.auth.as_deref())
    };
    if path.split('/').any(|s| s == ".." || s == ".") {
        return fail(StatusCode::BAD_REQUEST, "Bad path.".into());
    }
    if p.local && !local_path_ok(path) {
        return fail(StatusCode::FORBIDDEN, "A Bot may only use the messages and model list of a local model.".into());
    }
    if p.is_openai() {
        return forward_openai(p, &base, &key, method, path, body).await;
    }
    let mut url = format!("{}/{}", base.trim_end_matches('/'), path.trim_start_matches('/'));
    if let Some(q) = query {
        url = format!("{url}?{q}");
    }
    let mut req = client.request(method, &url).body(body);
    for (k, v) in headers {
        if !DROP.contains(&k.as_str()) {
            req = req.header(k, v);
        }
    }
    req = match auth {
        _ if p.local && key.is_empty() => req,
        Some("bearer") => req.bearer_auth(&key),
        _ => req.header("x-api-key", &key),
    };
    let res = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            let msg = format!("Couldn't reach {}: {}", p.label, without_key(&format!("{e:#}"), &key));
            println!("AI provider: {msg}");
            return fail(StatusCode::BAD_GATEWAY, msg);
        }
    };
    if !res.status().is_success() {
        println!("AI provider: {} answered {} for {path}", p.label, res.status());
    }
    let mut out = axum::response::Response::builder().status(res.status().as_u16());
    for (k, v) in res.headers() {
        if !["content-length", "transfer-encoding", "connection", "content-encoding", "keep-alive"].contains(&k.as_str()) {
            out = out.header(k.as_str(), v.as_bytes());
        }
    }
    out.body(axum::body::Body::from_stream(res.bytes_stream())).unwrap_or_else(|_| fail(StatusCode::BAD_GATEWAY, "Bad answer from the provider.".into()))
}

// Providers added from the app. Their keys live in the app key store (`save_named_key`), not here.

/// What is saved about a provider added from the app. No secrets: the key lives in the key store.
#[derive(Clone, Deserialize, Serialize)]
pub struct Added {
    pub id: String,
    pub label: String,
    pub note: String,
    pub api: String,
    pub base_url: String,
    pub auth: String,
    pub credential: String,
    pub models: Vec<ProviderModel>,
}

impl Added {
    fn provider(&self) -> Provider {
        Provider {
            id: self.id.clone(),
            label: self.label.clone(),
            harness: "claude".into(),
            note: self.note.clone(),
            api: Some(self.api.clone()),
            custom: true,
            base_url: Some(self.base_url.clone()),
            auth: Some(self.auth.clone()),
            credential: Some(self.credential.clone()),
            small_model: self.models.first().map(|m| m.id.clone()),
            models: self.models.clone(),
            prices: HashMap::new(),
            off_peak: None,
            local: false,
        }
    }
}

fn added_file() -> Option<std::path::PathBuf> {
    data_dir().map(|d| d.join("providers-app.json"))
}

static APP_FILE: Mutex<()> = Mutex::new(());

pub fn added(id: &str) -> Option<Added> {
    read_added().into_iter().find(|a| a.id == id)
}

fn read_added_in(dir: &std::path::Path) -> Vec<Added> {
    std::fs::read(dir.join("providers-app.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn read_added() -> Vec<Added> {
    data_dir().map(|d| read_added_in(&d)).unwrap_or_default()
}

fn app_added(dir: &std::path::Path) -> Vec<Provider> {
    read_added_in(dir)
        .iter()
        .map(Added::provider)
        .filter(|p| match check(p) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("providers-app.json: skipped \"{}\": {e}", p.id);
                false
            }
        })
        .collect()
}

/// Adds (or updates) a provider from the app, saves it, and puts it live at once.
pub fn add_from_app(a: Added) -> Result<&'static Provider, String> {
    let p = a.provider();
    check(&p)?;
    let _lock = APP_FILE.lock().unwrap_or_else(|e| e.into_inner());
    if get(&a.id).is_some_and(|x| !x.custom) {
        return Err("That name is taken by a built-in provider.".into());
    }
    let mut list = read_added();
    list.retain(|x| x.id != a.id);
    list.push(a);
    let f = added_file().ok_or("Not ready yet")?;
    crate::plugins::write_private(&f, &serde_json::to_vec_pretty(&list).unwrap()).map_err(|_| "Couldn't save the provider.".to_string())?;
    let p = leak(p);
    let mut reg = REG.write().unwrap_or_else(|e| e.into_inner());
    reg.retain(|x| x.id != p.id);
    reg.push(p);
    Ok(p)
}

/// Removes a provider added from the app, and its key.
pub fn remove_from_app(id: &str) -> Result<(), String> {
    let p = get(id).filter(|p| p.custom).ok_or("Only providers added from the app can be removed.")?;
    let _lock = APP_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut list = read_added();
    list.retain(|x| x.id != id);
    let f = added_file().ok_or("Not ready yet")?;
    crate::plugins::write_private(&f, &serde_json::to_vec_pretty(&list).unwrap()).map_err(|_| "Couldn't save the change.".to_string())?;
    if let Some(c) = &p.credential {
        let _ = remove_named_key(c);
    }
    REG.write().unwrap_or_else(|e| e.into_inner()).retain(|x| x.id != id);
    Ok(())
}

/// A provider that speaks the OpenAI-style chat API: Claude Code's request is translated, sent
/// with the key, and the answer (streamed or not) is translated back.
#[cfg(feature = "saas")]
async fn forward_openai(p: &Provider, base: &str, key: &str, method: axum::http::Method, path: &str, body: axum::body::Bytes) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use futures_util::StreamExt;
    let fail = |code: StatusCode, msg: String| {
        let body = serde_json::json!({ "type": "error", "error": { "type": "api_error", "message": msg } });
        (code, axum::Json(body)).into_response()
    };
    let path = path.trim_matches('/');
    let json_body: serde_json::Value = serde_json::from_slice(&body).unwrap_or(serde_json::Value::Null);
    match (method.as_str(), path) {
        ("POST", "v1/messages/count_tokens") => axum::Json(serde_json::json!({ "input_tokens": crate::openai_bridge::estimate_tokens(&json_body) })).into_response(),
        ("GET", "v1/models") => {
            axum::Json(serde_json::json!({ "data": p.models.iter().map(|m| serde_json::json!({ "type": "model", "id": m.id, "display_name": m.label })).collect::<Vec<_>>(), "has_more": false })).into_response()
        }
        ("POST", "v1/messages") => {
            let asked_model = json_body["model"].as_str().unwrap_or("").to_string();
            let (req, stream) = match crate::openai_bridge::request(&json_body, base) {
                Ok(r) => r,
                Err(e) => return fail(StatusCode::BAD_REQUEST, e),
            };
            let url = format!("{}/chat/completions", base.trim_end_matches('/'));
            let res = match client().post(&url).bearer_auth(key).json(&req).send().await {
                Ok(r) => r,
                Err(e) => {
                    let msg = format!("Couldn't reach {}: {}", p.label, without_key(&format!("{e:#}"), key));
                    println!("AI provider: {msg}");
                    return fail(StatusCode::BAD_GATEWAY, msg);
                }
            };
            let status = res.status();
            if !status.is_success() {
                let text = res.text().await.unwrap_or_default();
                println!("AI provider: {} answered {status} for {path}", p.label);
                let code = StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
                return (code, axum::Json(crate::openai_bridge::error_body(status.as_u16(), &text, key))).into_response();
            }
            if !stream {
                return match res.json::<serde_json::Value>().await {
                    Ok(v) => axum::Json(crate::openai_bridge::response(&v, &asked_model)).into_response(),
                    Err(_) => fail(StatusCode::BAD_GATEWAY, "Bad answer from the provider.".into()),
                };
            }
            let up: std::pin::Pin<Box<dyn futures_util::Stream<Item = reqwest::Result<bytes::Bytes>> + Send>> = Box::pin(res.bytes_stream());
            let out = futures_util::stream::unfold((up, crate::openai_bridge::StreamState::new(&asked_model), false), |(mut up, mut st, fin)| async move {
                if fin {
                    return None;
                }
                let (events, fin) = match up.next().await {
                    Some(Ok(b)) => (st.feed(&b), false),
                    Some(Err(_)) => (st.abort("The connection to the provider dropped."), true),
                    None => (st.end(), true),
                };
                let joined: Vec<u8> = events.iter().flat_map(|e| e.iter().copied()).collect();
                Some((Ok::<_, std::io::Error>(bytes::Bytes::from(joined)), (up, st, fin)))
            });
            axum::response::Response::builder()
                .status(200)
                .header("content-type", "text/event-stream")
                .header("cache-control", "no-cache")
                .body(axum::body::Body::from_stream(out))
                .unwrap_or_else(|_| fail(StatusCode::BAD_GATEWAY, "Bad answer from the provider.".into()))
        }
        _ => fail(StatusCode::NOT_FOUND, "This provider doesn't offer that.".into()),
    }
}

#[cfg(not(feature = "saas"))]
async fn forward_openai(_p: &Provider, _base: &str, _key: &str, _method: axum::http::Method, _path: &str, _body: axum::body::Bytes) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    let body = serde_json::json!({ "type": "error", "error": { "type": "api_error", "message": "This provider doesn't offer that." } });
    (StatusCode::NOT_IMPLEMENTED, axum::Json(body)).into_response()
}

pub fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(20)).build().unwrap())
}

fn without_key(s: &str, key: &str) -> String {
    if key.len() >= 8 { s.replace(key, "[key]") } else { s.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_ins_are_valid() {
        let all: Vec<Provider> = serde_json::from_str(BUILT_IN).unwrap();
        for p in &all {
            check(p).unwrap_or_else(|e| panic!("{}: {e}", p.id));
        }
        assert!(all.iter().any(|p| p.id == "deepseek" && p.uses_key()));
        assert!(all.iter().any(|p| p.id == "chatgpt-sub" && p.harness == "codex"));
        assert!(all.iter().any(|p| p.id == "antigravity-sub" && p.harness == "agy" && !p.uses_key()));
    }

    #[test]
    fn key_never_in_run_env() {
        let p = get("deepseek").unwrap();
        let env = run_env(p, None, "http://127.0.0.1:3000/api/llm/abc", "run-token");
        assert_eq!(env["ANTHROPIC_BASE_URL"], "http://127.0.0.1:3000/api/llm/abc");
        assert_eq!(env["ANTHROPIC_AUTH_TOKEN"], "run-token");
        assert_eq!(env["ANTHROPIC_MODEL"], "deepseek-v4-pro");
        assert_eq!(env["ANTHROPIC_DEFAULT_HAIKU_MODEL"], "deepseek-flash");
        assert!(run_env(get("claude-sub").unwrap(), None, "x", "y").is_empty());
        // Anthropic itself knows Claude's names: no model mapping.
        assert!(!run_env(get("anthropic-api").unwrap(), None, "x", "y").contains_key("ANTHROPIC_MODEL"));
    }

    #[test]
    fn deepseek_is_priced_at_deepseek_rates_not_claude_rates() {
        use crate::adapters::Usage;
        let ds = get("deepseek").unwrap();
        // A short Claude Code run: big cached system prompt, a little new input and output.
        let u = Usage { input_tokens: 200_000, cache_read_tokens: 150_000, cache_write_tokens: 40_000, output_tokens: 2_000,
                        cost_usd: Some(1.92), model: Some("deepseek-flash[1m]".into()), provider: None };
        let tue_8_utc = chrono::DateTime::parse_from_rfc3339("2026-11-17T08:00:00Z").unwrap().timestamp_millis();
        let tue_20_utc = chrono::DateTime::parse_from_rfc3339("2026-11-17T20:00:00Z").unwrap().timestamp_millis();
        let sat_8_utc = chrono::DateTime::parse_from_rfc3339("2026-11-21T08:00:00Z").unwrap().timestamp_millis();
        // Peak: 50k * 0.30 + 150k * 0.006 + 2k * 1.20 per million = $0.0183
        let peak = cost(ds, None, &u, tue_8_utc).unwrap();
        assert!((peak - 0.0183).abs() < 1e-9, "{peak}");
        assert!((cost(ds, None, &u, tue_20_utc).unwrap() - peak / 2.0).abs() < 1e-9);
        assert!((cost(ds, None, &u, sat_8_utc).unwrap() - peak / 2.0).abs() < 1e-9);
        // The run's model is used when the harness doesn't name one.
        let mut v = u.clone();
        v.model = None;
        assert!(cost(ds, Some("deepseek-v4-pro"), &v, tue_8_utc).unwrap() > peak);
        // Anthropic: Claude Code's figure stands. Sign-in: none.
        assert_eq!(cost(get("anthropic-api").unwrap(), None, &u, tue_8_utc), Some(1.92));
        assert_eq!(cost(get("claude-sub").unwrap(), None, &Usage { cost_usd: None, ..u.clone() }, tue_8_utc), None);
        // OpenRouter: right for a Claude model, unknown for others rather than a Claude-priced guess.
        let or = get("openrouter").unwrap();
        assert_eq!(cost(or, Some("~anthropic/claude-sonnet-latest"), &Usage { model: None, ..u.clone() }, tue_8_utc), Some(1.92));
        assert_eq!(cost(or, Some("openai/gpt-6"), &Usage { model: None, ..u.clone() }, tue_8_utc), None);
    }

    /// A tiny provider on this computer that answers one chat request with a canned stream.
    async fn mock_provider(reply: &'static str, content_type: &'static str) -> String {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let (mut c, _) = l.accept().await.unwrap();
            let mut buf = vec![0u8; 65536];
            let _ = c.read(&mut buf).await;
            let head = format!("HTTP/1.1 200 OK\r\ncontent-type: {content_type}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", reply.len());
            let _ = c.write_all(head.as_bytes()).await;
            let _ = c.write_all(reply.as_bytes()).await;
        });
        format!("http://{addr}/v1")
    }

    #[cfg(feature = "saas")]
    #[tokio::test]
    async fn an_openai_style_provider_streams_back_in_claudes_format() {
        let base = mock_provider(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":1}}\n\ndata: [DONE]\n\n",
            "text/event-stream",
        )
        .await;
        let p = Provider { id: "t".into(), label: "T".into(), harness: "claude".into(), note: String::new(), api: Some("openai".into()), custom: true, base_url: Some(base.clone()),
            auth: Some("bearer".into()), credential: Some("t_key".into()), models: vec![], small_model: None, prices: HashMap::new(), off_peak: None, local: false };
        let body = serde_json::json!({ "model": "m", "max_tokens": 5, "stream": true, "messages": [{ "role": "user", "content": "hi" }] });
        let res = forward_openai(&p, &base, "secret-key-123", axum::http::Method::POST, "v1/messages", serde_json::to_vec(&body).unwrap().into()).await;
        assert_eq!(res.status(), 200);
        let bytes = axum::body::to_bytes(res.into_body(), 1 << 20).await.unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("event: message_start"), "{text}");
        assert!(text.contains("\"text\":\"Hi\""), "{text}");
        assert!(text.contains("\"stop_reason\":\"end_turn\""), "{text}");
        assert!(text.trim_end().ends_with("\"type\":\"message_stop\"}"), "{text}");
    }

    #[test]
    fn providers_added_in_the_app_come_back_after_a_restart() {
        let dir = std::env::temp_dir().join(format!("pa-{}", crate::short_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = Added { id: "gemini".into(), label: "Google Gemini".into(), note: String::new(), api: "openai".into(), base_url: "https://generativelanguage.googleapis.com/v1beta/openai".into(),
            auth: "bearer".into(), credential: "gemini_api_key".into(), models: vec![ProviderModel { id: "m1".into(), label: "m1".into() }] };
        std::fs::write(dir.join("providers-app.json"), serde_json::to_vec(&vec![a]).unwrap()).unwrap();
        // A fresh start: nothing global is set, only the folder is known.
        let all = load_all(&dir);
        let g = all.iter().find(|p| p.id == "gemini").expect("the saved provider is loaded at startup");
        assert!(g.is_openai() && g.custom && g.credential.as_deref() == Some("gemini_api_key"));
        assert!(all.iter().any(|p| p.id == "deepseek"));
    }

    #[test]
    fn bad_extra_providers_are_refused() {
        let mut p = get("deepseek").unwrap().clone();
        p.base_url = Some("http://insecure.example".into());
        assert!(check(&p).is_err());
        p.base_url = Some("https://ok.example".into());
        p.harness = "codex".into();
        assert!(check(&p).is_err());
    }

    fn tmp_dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("sb-keys-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    const M: [u8; 32] = [7u8; 32];

    #[test]
    fn store_round_trip_is_encrypted_and_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = tmp_dir("rt");
        assert_eq!(store_read(&d, "x_key", Some(&M)), None);
        store_write(&d, "x_key", "sk-secret-123", Some(&M)).unwrap();
        assert_eq!(store_read(&d, "x_key", Some(&M)).as_deref(), Some("sk-secret-123"));
        let raw = std::fs::read(d.join("x_key")).unwrap();
        assert!(raw.starts_with(MAGIC));
        assert!(!raw.windows(13).any(|w| w == b"sk-secret-123"));
        assert_eq!(std::fs::metadata(d.join("x_key")).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::metadata(&d).unwrap().permissions().mode() & 0o777, 0o700);
        store_write(&d, "x_key", "sk-new", Some(&M)).unwrap(); // replace
        assert_eq!(store_read(&d, "x_key", Some(&M)).as_deref(), Some("sk-new"));
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1); // no temp file left
        store_delete(&d, "x_key").unwrap();
        assert_eq!(store_read(&d, "x_key", Some(&M)), None);
        store_delete(&d, "x_key").unwrap(); // already gone is fine
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn wrong_or_missing_master_key_reads_nothing() {
        let d = tmp_dir("wm");
        store_write(&d, "x_key", "sk-secret-123", Some(&M)).unwrap();
        assert_eq!(store_read(&d, "x_key", Some(&[8u8; 32])), None);
        assert_eq!(store_read(&d, "x_key", None), None);
        assert!(store_write(&d, "y_key", "sk-other", None).is_err());
        assert!(!d.join("y_key").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn old_plaintext_file_is_read_once_and_rewritten_encrypted() {
        let d = tmp_dir("mig");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("x_key"), "sk-old-plain\n").unwrap();
        assert_eq!(store_read(&d, "x_key", None), None); // no master: not readable, left alone
        assert_eq!(std::fs::read(d.join("x_key")).unwrap(), b"sk-old-plain\n");
        assert_eq!(store_read(&d, "x_key", Some(&M)).as_deref(), Some("sk-old-plain"));
        let raw = std::fs::read(d.join("x_key")).unwrap();
        assert!(raw.starts_with(MAGIC));
        assert!(!raw.windows(12).any(|w| w == b"sk-old-plain"));
        assert_eq!(store_read(&d, "x_key", Some(&M)).as_deref(), Some("sk-old-plain"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn credential_falls_back_to_the_store_and_key_stays_out_of_lists() {
        let d = tmp_dir("fb");
        let kf = d.join("master");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(&kf, "a-master-key-of-enough-length").unwrap();
        unsafe { std::env::set_var("PLUGINS_KEY_FILE", &kf) };
        assert!(KEYS_DIR.set(d.join("keys")).is_ok());
        let p = get("deepseek").unwrap();
        assert_eq!(key_source(p), None);
        assert_eq!(credential("deepseek_api_key"), None);
        save_key(p, "sk-very-secret-value").unwrap();
        assert_eq!(credential("deepseek_api_key").as_deref(), Some("sk-very-secret-value"));
        assert_eq!(key_source(p), Some("app"));
        let json = serde_json::to_string(&all()).unwrap();
        assert!(!json.contains("sk-very-secret-value"));
        remove_key(p).unwrap();
        assert_eq!(key_source(p), None);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn keys_are_validated() {
        assert_eq!(clean_key("  sk-abc \n").unwrap(), "sk-abc");
        assert!(clean_key("   ").is_err());
        assert!(clean_key("sk abc").is_err());
        assert!(clean_key("sk-a\nb").is_err());
        assert!(clean_key(&"a".repeat(501)).is_err());
        assert!(clean_key(&"a".repeat(500)).is_ok());
    }

    async fn serve_once(status: &'static str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            if let Ok((mut c, _)) = l.accept().await {
                let mut b = [0u8; 2048];
                let _ = c.read(&mut b).await;
                let _ = c.write_all(format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").as_bytes()).await;
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn probe_reads_the_status() {
        assert_eq!(probe(&serve_once("401 Unauthorized").await, Some("bearer"), "k").await, Probe::Refused);
        assert_eq!(probe(&serve_once("403 Forbidden").await, Some("x-api-key"), "k").await, Probe::Refused);
        assert_eq!(probe(&serve_once("404 Not Found").await, Some("bearer"), "k").await, Probe::Accepted);
        assert_eq!(probe(&serve_once("200 OK").await, Some("bearer"), "k").await, Probe::Accepted);
        assert_eq!(probe("http://127.0.0.1:1", Some("bearer"), "k").await, Probe::Unreachable);
    }
}
