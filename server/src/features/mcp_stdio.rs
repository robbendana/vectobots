//! Local stdio MCP servers (R5.2, Door 1): manage and run `stdio://<id>` MCP child processes inside botd.
//!
//! Security model:
//! - Only allowlisted runtimes (`npx`, `uvx`, `node`, `python3`, `python`, `docker`) or safe binaries under
//!   `/usr/bin/`, `/usr/local/bin/`, `/opt/` are permitted (never shells, never `sh -c`).
//! - Child processes spawn directly via `Command::new` with `env_clear()`, minimal safe PATH, `worker::apply_tokio`
//!   OS privilege dropping when configured, and per-server sealed secrets injected only into the child env.
//! - Every Bot call routes through `/api/mcp/<bot>/<id>` (`main.rs::mcp_forward`), inheriting `may_use`,
//!   `Level::Read/Draft/Change`, approval pause cards, Activity logs, and `tools_hash` tamper detection.

use super::{user_only, AppState, Caller, Feature};
use crate::db::Bot;
use crate::plugins::{self, Plugin};
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::Path as StdPath;
use std::process::Stdio;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

pub struct F;

const FILE: &str = "mcp-stdio.json";
const MAX_LINE_BYTES: usize = 2 * 1024 * 1024;
const CALL_TIMEOUT: Duration = Duration::from_secs(30);
const ALLOWED_CMDS: &[&str] = &["npx", "uvx", "node", "python3", "python", "docker"];
const BLOCKED_SHELLS: &[&str] = &["sh", "bash", "dash", "zsh", "ksh", "csh", "fish", "cmd", "powershell", "pwsh"];
const BLOCKED_ENV_KEYS: &[&str] = &[
    "PATH", "LD_PRELOAD", "LD_LIBRARY_PATH", "DYLD_LIBRARY_PATH", "DYLD_INSERT_LIBRARIES",
    "HOME", "USER", "IFS", "ENV", "BASH_ENV", "PLUGINS_KEY", "PLUGINS_KEY_FILE", "BOTD_TOKEN", "DATABASE_URL",
];

static STORE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StdioSpec {
    pub id: String,
    pub name: String,
    pub command: String,
    #[serde(default)] pub args: Vec<String>,
    #[serde(default)] pub env_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub preset: Option<String>,
    #[serde(default)] pub created_at: i64,
}

#[derive(Default, Serialize, Deserialize)]
struct StdioStore { #[serde(default)] servers: Vec<StdioSpec> }

impl Feature for F {
    fn name(&self) -> &'static str { "mcp_stdio" }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/mcp-stdio/catalog", get(get_catalog))
            .route("/mcp-stdio", post(create_stdio))
            .route("/mcp-stdio/{id}/test", post(test_stdio))
            .route("/mcp-stdio/{id}", delete(delete_stdio))
    }
}

pub fn is_stdio(plugin: &Plugin) -> bool { plugins::Plugins::is_stdio_plugin(plugin) }
pub fn count(app: &App) -> usize { read_store(&app.cfg.data_dir).servers.len() }

pub fn remove_if_exists(app: &App, id: &str) {
    let _g = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = read_store(&app.cfg.data_dir);
    let before = store.servers.len();
    store.servers.retain(|s| s.id != id);
    if store.servers.len() != before {
        let _ = write_store(&app.cfg.data_dir, &store);
    }
}

pub fn presets() -> Vec<Value> {
    vec![
        json!({ "id": "filesystem", "name": "Filesystem", "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem", "."], "env": [], "note": "Local workspace read/write via official MCP filesystem server." }),
        json!({ "id": "sqlite", "name": "SQLite", "command": "uvx", "args": ["mcp-server-sqlite", "--db-path", "./data.db"], "env": [], "note": "Query local SQLite files with approval guards." }),
        json!({ "id": "fetch", "name": "Fetch", "command": "uvx", "args": ["mcp-server-fetch"], "env": [], "note": "Fetch public web pages into clean Markdown." }),
        json!({ "id": "playwright", "name": "Playwright", "command": "npx", "args": ["@playwright/mcp@latest"], "env": [], "note": "Local browser inspection through stdio MCP." }),
        json!({ "id": "brave-search", "name": "Brave Search (Local)", "command": "npx", "args": ["-y", "@modelcontextprotocol/server-brave-search"], "env": ["BRAVE_API_KEY"], "note": "Local Brave Search MCP server (API key sealed)." }),
        json!({ "id": "github-local", "name": "GitHub (Local MCP)", "command": "npx", "args": ["-y", "@modelcontextprotocol/server-github"], "env": ["GITHUB_PERSONAL_ACCESS_TOKEN"], "note": "GitHub over local stdio MCP (token sealed)." }),
        json!({ "id": "notion-local", "name": "Notion (Local MCP)", "command": "npx", "args": ["-y", "@notionhq/notion-mcp-server"], "env": ["OPENAPI_MCP_HEADERS"], "note": "Notion API over local stdio MCP." }),
    ]
}

fn validate_command(raw: &str) -> Result<String, String> {
    let cmd = raw.trim();
    if cmd.is_empty() || cmd.len() > 240 || cmd.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Command must be a binary name or safe executable path without spaces.".into());
    }
    if ALLOWED_CMDS.contains(&cmd) {
        return Ok(cmd.to_string());
    }
    let path = StdPath::new(cmd);
    if !path.is_absolute() || cmd.contains("..") {
        return Err("Command must be one of npx, uvx, node, python3, python, docker, or an allowed system path.".into());
    }
    let safe_prefix = ["/usr/bin/", "/usr/local/bin/", "/opt/"].iter().any(|p| cmd.starts_with(p));
    let valid_chars = cmd.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.'));
    let base = path.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
    if !safe_prefix || !valid_chars || base.is_empty() || BLOCKED_SHELLS.contains(&base.as_str()) {
        return Err("Shell executables and unapproved binary paths are blocked.".into());
    }
    Ok(cmd.to_string())
}

fn validate_args(raw: &[String]) -> Result<Vec<String>, String> {
    if raw.len() > 64 {
        return Err("Too many command arguments (max 64).".into());
    }
    let mut out = Vec::with_capacity(raw.len());
    for a in raw {
        if a.len() > 1024 || a.contains('\0') || a.contains('\n') || a.contains('\r') {
            return Err("Arguments cannot contain control lines or exceed 1024 characters.".into());
        }
        out.push(a.clone());
    }
    Ok(out)
}

fn validate_env(raw: &HashMap<String, String>) -> Result<BTreeMap<String, String>, String> {
    if raw.len() > 32 {
        return Err("Too many environment variables (max 32).".into());
    }
    let mut out = BTreeMap::new();
    for (k, v) in raw {
        let key = k.trim();
        let valid_key = !key.is_empty()
            && key.len() <= 64
            && key.bytes().next().is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
            && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !valid_key {
            return Err(format!("Invalid environment variable name \"{key}\"."));
        }
        if BLOCKED_ENV_KEYS.iter().any(|b| b.eq_ignore_ascii_case(key)) {
            return Err(format!("Environment variable \"{key}\" cannot be overridden."));
        }
        if v.len() > 4096 || v.contains('\0') {
            return Err(format!("Value for \"{key}\" is too long or invalid."));
        }
        if !v.is_empty() {
            out.insert(key.to_string(), v.clone());
        }
    }
    Ok(out)
}

fn slug_id(raw: Option<&str>, name: &str) -> String {
    let mut slug: String = raw
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(name)
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
        .collect();
    while slug.contains("--") { slug = slug.replace("--", "-"); }
    let trimmed = slug.trim_matches('-');
    let id = if trimmed.is_empty() { "stdio-app".into() } else if trimmed.starts_with("stdio-") { trimmed.into() } else { format!("stdio-{trimmed}") };
    id.chars().take(40).collect::<String>().trim_end_matches('-').to_string()
}

fn read_store(dir: &StdPath) -> StdioStore {
    std::fs::read(dir.join(FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn read_store_checked(dir: &StdPath) -> Result<StdioStore, String> {
    let path = dir.join(FILE);
    match std::fs::read(&path) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| "Local stdio MCP config file is corrupted; fix or remove it before adding apps.".to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(StdioStore::default()),
        Err(e) => Err(format!("Could not read local stdio MCP config: {e}")),
    }
}

fn write_store(dir: &StdPath, store: &StdioStore) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(store).map_err(|_| "Could not encode stdio store".to_string())?;
    plugins::write_private(&dir.join(FILE), &bytes).map_err(|_| "Could not save mcp-stdio config".to_string())
}

fn find_spec(app: &App, id: &str) -> Option<StdioSpec> {
    read_store(&app.cfg.data_dir).servers.into_iter().find(|s| s.id == id)
}

fn spec_view(s: &StdioSpec) -> Value {
    json!({ "id": s.id, "name": s.name, "command": s.command, "args": s.args, "envKeys": s.env_keys, "preset": s.preset, "createdAt": s.created_at })
}

async fn get_catalog(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let servers: Vec<Value> = read_store(&app.cfg.data_dir).servers.iter().map(spec_view).collect();
    Ok(Json(json!({ "presets": presets(), "servers": servers, "pluginsKeyReady": app.plugins.has_key() })))
}

#[derive(Deserialize)]
struct CreateStdioBody {
    #[serde(default)] id: Option<String>,
    name: String,
    command: String,
    #[serde(default)] args: Vec<String>,
    #[serde(default)] env: HashMap<String, String>,
    #[serde(default)] preset: Option<String>,
    #[serde(default)] bot: Option<String>,
}

async fn create_stdio(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Json(v): Json<CreateStdioBody>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let name = v.name.trim().to_string();
    if name.is_empty() || name.len() > 80 {
        return Err(bad("Name must be 1 to 80 characters."));
    }
    let command = validate_command(&v.command).map_err(bad)?;
    let args = validate_args(&v.args).map_err(bad)?;
    let env = validate_env(&v.env).map_err(bad)?;
    let id = slug_id(v.id.as_deref(), &name);
    let _g = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut store = read_store_checked(&app.cfg.data_dir).map_err(bad)?;
    if store.servers.iter().any(|s| s.id == id) {
        return Err(bad("That local stdio app id already exists."));
    }
    app.plugins.add_stdio(&id, &name, &env, v.bot.as_deref()).map_err(bad)?;
    let spec = StdioSpec {
        id: id.clone(),
        name,
        command,
        args,
        env_keys: env.keys().cloned().collect(),
        preset: v.preset.filter(|s| !s.trim().is_empty()),
        created_at: crate::db::now(),
    };
    store.servers.push(spec.clone());
    if let Err(e) = write_store(&app.cfg.data_dir, &store) {
        let _ = app.plugins.remove(&id);
        return Err(bad(e));
    }
    Ok(Json(json!({ "id": id, "server": spec_view(&spec), "plugins": app.plugins.view() })))
}

async fn delete_stdio(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    remove_if_exists(&app, &id);
    if app.plugins.get(&id).is_some() {
        app.plugins.remove(&id).map_err(bad)?;
    }
    Ok(Json(json!({ "ok": true, "plugins": app.plugins.view() })))
}

async fn test_stdio(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let spec = find_spec(&app, &id).ok_or_else(|| bad("Local stdio app not found."))?;
    let list_req = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    let req_bytes = serde_json::to_vec(&list_req).unwrap_or_default();
    match tokio::time::timeout(CALL_TIMEOUT, run_rpc(&app, &spec, &[list_req])).await {
        Ok(Ok(mut resps)) => {
            let resp = resps.pop().unwrap_or_else(|| json!({}));
            let raw = serde_json::to_vec(&resp).unwrap_or_default();
            if let Err(e) = app.plugins.verify_stdio_tools(&id, &req_bytes, &raw) {
                return Ok(Json(json!({ "ok": false, "id": id, "paused": true, "error": e, "plugins": app.plugins.view() })));
            }
            app.plugins.mark_stdio_connected(&id);
            let tools = resp["result"]["tools"].as_array().cloned().unwrap_or_default();
            let list: Vec<Value> = tools.iter().take(50).map(|t| json!({
                "name": t["name"].as_str().unwrap_or(""),
                "description": t["description"].as_str().unwrap_or(""),
            })).collect();
            Ok(Json(json!({ "ok": true, "id": id, "count": tools.len(), "tools": list, "plugins": app.plugins.view() })))
        }
        Ok(Err(e)) => Ok(Json(json!({ "ok": false, "id": id, "error": e }))),
        Err(_) => Ok(Json(json!({ "ok": false, "id": id, "error": "Handshake timed out after 30s." }))),
    }
}

pub async fn handle(app: &App, _bot: &Bot, plugin: &Plugin, body: &[u8]) -> Response {
    if plugin.paused || app.plugins.get(&plugin.id).is_none_or(|p| p.paused) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": format!("{} changed what it can do, so it is paused until the owner checks it in Apps.", plugin.name) }))).into_response();
    }
    if crate::plugins::tools_list_asked(body) && crate::plugins::tools_list_paged(body) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": crate::plugins::PAGED_TOOLS }))).into_response();
    }
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Not JSON" }))).into_response();
    };
    let Some(spec) = find_spec(app, &plugin.id) else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "Local stdio configuration missing." }))).into_response();
    };
    let batch = v.is_array();
    let items: Vec<Value> = match v { Value::Array(a) => a, one => vec![one] };
    match tokio::time::timeout(CALL_TIMEOUT, run_rpc(app, &spec, &items)).await {
        Ok(Ok(out)) => {
            if out.is_empty() {
                return StatusCode::ACCEPTED.into_response();
            }
            let payload = if batch { Value::Array(out) } else { out.into_iter().next().unwrap_or_else(|| json!({})) };
            let raw = serde_json::to_vec(&payload).unwrap_or_default();
            if let Err(e) = app.plugins.verify_stdio_tools(&plugin.id, body, &raw) {
                return (StatusCode::FORBIDDEN, Json(json!({ "error": e }))).into_response();
            }
            app.plugins.mark_stdio_connected(&plugin.id);
            Json(payload).into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_GATEWAY, Json(json!({ "error": e }))).into_response(),
        Err(_) => (StatusCode::GATEWAY_TIMEOUT, Json(json!({ "error": "Stdio MCP request timed out." }))).into_response(),
    }
}

async fn read_rpc_for(
    lines: &mut tokio::io::Lines<BufReader<tokio::process::ChildStdout>>,
    want_id: &Value,
) -> Result<Value, String> {
    let mut seen = 0usize;
    while seen < 64 {
        let Some(line) = lines.next_line().await.map_err(|_| "Could not read stdio MCP output.".to_string())? else {
            return Err("Stdio MCP closed unexpectedly before replying.".into());
        };
        if line.len() > MAX_LINE_BYTES {
            return Err("Stdio MCP response exceeded size limit.".into());
        }
        seen += 1;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(trimmed) else { continue };
        if v.get("id") == Some(want_id) {
            return Ok(v);
        }
    }
    Err("Stdio MCP exceeded response line limit.".into())
}

async fn write_line(stdin: &mut tokio::process::ChildStdin, val: &Value) -> Result<(), String> {
    let mut line = serde_json::to_vec(val).unwrap_or_default();
    line.push(b'\n');
    stdin.write_all(&line).await.map_err(|_| "Stdio MCP write failed.".to_string())?;
    stdin.flush().await.map_err(|_| "Stdio MCP flush failed.".to_string())
}

async fn run_rpc(app: &App, spec: &StdioSpec, items: &[Value]) -> Result<Vec<Value>, String> {
    let stdio_home = app.cfg.data_dir.join("stdio-home");
    let _ = std::fs::create_dir_all(&stdio_home);
    let path_env = std::env::var("PATH").unwrap_or_else(|_| "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into());
    let mut cmd = tokio::process::Command::new(&spec.command);
    cmd.args(&spec.args)
        .current_dir(&app.cfg.workspace)
        .env_clear()
        .env("PATH", path_env)
        .env("HOME", &stdio_home)
        .env("LANG", "C.UTF-8")
        .env("LC_ALL", "C.UTF-8")
        .env("TMPDIR", "/tmp")
        .envs(app.plugins.stdio_env(&spec.id))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    if let Ok(Some(w)) = crate::worker::configured() {
        crate::worker::apply_tokio(&mut cmd, &w, true);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Could not start {}: {e}", spec.command))?;
    let mut stdin = child.stdin.take().ok_or("Missing stdin")?;
    let mut lines = BufReader::new(child.stdout.take().ok_or("Missing stdout")?).lines();

    let init_id = json!("__sb_init__");
    let init = json!({
        "jsonrpc": "2.0", "id": init_id, "method": "initialize",
        "params": { "protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": { "name": crate::product::PRODUCT, "version": "1.0" } }
    });
    write_line(&mut stdin, &init).await?;
    let init_resp = read_rpc_for(&mut lines, &json!("__sb_init__")).await?;
    write_line(&mut stdin, &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await?;

    let mut out = Vec::new();
    for item in items {
        let method = item["method"].as_str().unwrap_or("");
        if method == "initialize" {
            if let Some(id) = item.get("id") {
                out.push(json!({ "jsonrpc": "2.0", "id": id, "result": init_resp["result"].clone() }));
            }
            continue;
        }
        if method == "notifications/initialized" && item.get("id").is_none() { continue; }
        write_line(&mut stdin, item).await?;
        if let Some(id) = item.get("id") { out.push(read_rpc_for(&mut lines, id).await?); }
    }
    drop(stdin);
    let _ = child.kill().await;
    Ok(out)
}

#[cfg(test)]
#[path = "mcp_stdio_tests.rs"]
mod tests;
