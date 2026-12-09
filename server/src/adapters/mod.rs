//! The only contract between the server and a harness (Claude Code, Codex, Antigravity, Pi).
//! Each adapter builds a command line and maps the harness's JSON lines to `AgentEvent`s.
//! Spawning, streaming, stopping, and exit handling are shared here.

mod agy;
mod claude;
mod codex;
mod pi;
pub mod warm;

use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::watch;

pub enum AgentEvent {
    /// Harness session to resume next time.
    Session(String),
    /// Streaming piece of the current text block.
    TextDelta(String),
    /// A finished text block: one chat bubble.
    Text(String),
    /// The agent started using a tool.
    Tool { name: String, detail: String },
    Error(String),
    /// Facts about the sign-in a run used, as the harness reports them: `"billing"` with
    /// `{ "source": ... }`, or `"limits"` with the harness's own rate-limit object. Read by `features::limits`.
    Info { kind: &'static str, value: serde_json::Value },
    /// Tokens and cost for the task, when the harness reports them.
    #[allow(dead_code)] // emitted by adapters that report usage (WP8)
    Usage(Usage),
}

/// What one task used. `cost_usd` is None when the harness doesn't say (e.g. a subscription).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cost_usd: Option<f64>,
    pub model: Option<String>,
    /// Parts of `input_tokens` read from / written to the provider's prompt cache.
    /// Cheaper (or dearer) than plain input, so pricing needs them apart.
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    /// The AI provider the run really used (set by the runner, never by an adapter): the usage record names it, not the Bot's setting at the time of writing.
    pub provider: Option<String>,
}

pub struct RunInput {
    pub prompt: String,
    /// Bot identity, rules, and memory. Rebuilt every run.
    pub system: String,
    /// None = start a new harness session.
    pub session_id: Option<String>,
    pub cwd: PathBuf,
    pub model: Option<String>,
    /// Reasoning effort, in the harness's own words (e.g. "high").
    pub effort: Option<String>,
    pub env: HashMap<String, String>,
    /// A private folder for this Bot's harness files.
    pub state_dir: PathBuf,
    /// MCP config with the plugins this Bot may use (Claude Code's --mcp-config format).
    pub mcp_config: Option<PathBuf>,
    /// The user let this Bot use the apps connected to its ChatGPT or Claude plan (features::inherit). Default off.
    pub inherit_apps: bool,
}

pub trait Adapter: Send {
    fn bin(&self) -> &'static str;
    /// Command-line arguments. May emit events up front (e.g. a session id it chose).
    fn args(&mut self, input: &RunInput, out: &mut Vec<AgentEvent>) -> Vec<String>;
    /// Map one JSON line from the harness to zero or more events.
    fn on_event(&mut self, e: &Value, out: &mut Vec<AgentEvent>);
    /// Models this harness can run here, with their reasoning efforts. Blocking.
    fn models(&self) -> Vec<ModelOption>;
    /// True if this harness checks every tool call with `botctl review` (approvals).
    fn reviews(&self) -> bool {
        false
    }
    /// Extra environment variables passed when spawning the harness.
    fn run_env(&self, _input: &RunInput) -> Vec<(String, String)> {
        Vec::new()
    }
    /// Args for a persistent multi-turn stream process (None when one-shot only).
    fn persistent_args(&mut self, _input: &RunInput, _out: &mut Vec<AgentEvent>) -> Option<Vec<String>> {
        None
    }
    /// Formats one user prompt as a single stdin line (without trailing newline) for persistent mode.
    fn stdin_turn(&self, _prompt: &str, _turn_id: &str) -> Option<String> {
        None
    }
    /// True when this adapter echoes incoming user turns so stdout can synchronize on `is_turn_start`.
    fn supports_turn_replay(&self) -> bool {
        false
    }
    /// True when this JSON event echoes the start of `turn_id` on stdout.
    fn is_turn_start(&self, _e: &Value, _turn_id: &str) -> bool {
        false
    }
    /// True when this JSON event marks the end of the current turn in persistent mode.
    fn is_turn_done(&self, _e: &Value) -> bool {
        false
    }
    /// True when this harness accepts a separate `--effort` flag alongside `--model`.
    /// Harnesses whose model IDs bundle thinking effort (like Antigravity) return `false`.
    fn supports_effort(&self) -> bool {
        true
    }
}

/// Approvals are on unless `REVIEW=off`. While on, only harnesses that support them can run.
pub fn review_on() -> bool {
    #[cfg(test)]
    if TEST_REVIEW_OFF.with(|c| c.get()) {
        return false;
    }
    crate::env("REVIEW", "on") != "off"
}

#[cfg(test)]
thread_local! {
    /// Tests switch approvals off for their own thread only (the environment is shared by parallel tests).
    pub static TEST_REVIEW_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A harness Bots may use here: it exists, and it supports approvals while they are on.
pub fn usable(name: &str) -> bool {
    get(name).is_some_and(|a| !review_on() || a.reviews())
}

/// True when `name` accepts a separate `--effort` flag alongside `--model`.
pub fn supports_effort(name: &str) -> bool {
    get(name).is_none_or(|a| a.supports_effort())
}

#[derive(Clone, serde::Serialize)]
pub struct ModelOption {
    pub id: String,
    pub label: String,
    /// Efforts this model accepts. Empty = no effort setting.
    pub efforts: Vec<String>,
    /// Other names the harness accepts for this model (e.g. "opus").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

/// Model lists, cached for 10 minutes per harness (listing can take a second).
pub fn models(name: &str) -> Vec<ModelOption> {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    #[allow(clippy::type_complexity)]
    static CACHE: Mutex<Option<HashMap<String, (Instant, Vec<ModelOption>)>>> = Mutex::new(None);
    if let Some((at, list)) = CACHE.lock().unwrap().get_or_insert_default().get(name)
        && at.elapsed() < Duration::from_secs(600) && !list.is_empty() {
            return list.clone();
        }
    let list = get(name).map(|a| a.models()).unwrap_or_default();
    CACHE.lock().unwrap().get_or_insert_default().insert(name.into(), (Instant::now(), list.clone()));
    list
}

/// Runs a command and returns its stdout, or "" if it fails.
pub fn output(bin: &str, args: &[&str]) -> String {
    let mut cmd = std::process::Command::new(bin);
    for k in STRIPPED_ENV {
        cmd.env_remove(k);
    }
    cmd.args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// What a harness process never gets from the server's own environment: the server's credentials, and provider keys
/// (so a sign-in provider really uses the sign-in). A run's own settings are added after. Used for every harness
/// process the server starts, Bots' runs and the plan check alike.
pub const STRIPPED_ENV: &[&str] = &[
    "CREDENTIALS_DIRECTORY", "VAULT_KEY_FILE", "AUTH_PASSWORD", "OP_SERVICE_ACCOUNT_TOKEN", "SLACK_BOT_TOKEN", "SLACK_APP_TOKEN",
    "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_BASE_URL", "OPENAI_API_KEY", "CODEX_API_KEY", "OPENROUTER_API_KEY",
    "DEEPSEEK_API_KEY", "GEMINI_API_KEY", "AGY_ADC_AUTH", "GOOGLE_GEMINI_BASE_URL", "GOOGLE_APPLICATION_CREDENTIALS",
    "GOOGLE_API_KEY", "GOOGLE_CLOUD_PROJECT", "CLOUDSDK_AUTH_CREDENTIAL_FILE_OVERRIDE",
];

pub fn strip_env(cmd: &mut Command) {
    for k in STRIPPED_ENV {
        cmd.env_remove(k);
    }
}

/// To add a harness: write one adapter file and list it here.
pub const NAMES: [&str; 4] = ["claude", "codex", "agy", "pi"];

pub fn get(name: &str) -> Option<Box<dyn Adapter>> {
    match name {
        "claude" => Some(Box::new(claude::Claude::default())),
        "codex" => Some(Box::new(codex::Codex)),
        "agy" => Some(Box::new(agy::Agy::default())),
        "pi" => Some(Box::new(pi::Pi)),
        _ => None,
    }
}

/// Harnesses whose CLI is on PATH.
pub fn installed() -> Vec<&'static str> {
    NAMES
        .into_iter()
        .filter(|n| usable(n))
        .filter(|n| {
            let bin = get(n).unwrap().bin();
            std::process::Command::new("sh")
                .args(["-c", &format!("command -v {bin}")])
                .stdout(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
        .collect()
}

/// Why a run was cut short.
pub type AbortReason = Option<&'static str>;

/// Runs the harness, calling `emit` for every event, until it exits or `abort` fires.
pub async fn run(
    mut adapter: Box<dyn Adapter>,
    mut input: RunInput,
    mut abort: watch::Receiver<AbortReason>,
    mut emit: impl FnMut(AgentEvent),
) {
    if !adapter.supports_effort() {
        input.effort = None;
    }
    let mut out = Vec::new();
    let args = adapter.args(&input, &mut out);
    let has_err = out.iter().any(|e| matches!(e, AgentEvent::Error(_)));
    out.drain(..).for_each(&mut emit);
    if has_err {
        return;
    }

    let worker = match crate::worker::configured() {
        Ok(w) => w,
        Err(e) => return emit(AgentEvent::Error(e)),
    };
    let extra_env = adapter.run_env(&input);
    let set_worker_home = !extra_env.iter().any(|(k, _)| k == "HOME");
    let mut cmd = Command::new(adapter.bin());
    strip_env(&mut cmd);
    cmd.args(&args)
        .current_dir(&input.cwd)
        .envs(&input.env)
        .envs(extra_env)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0) // own group, so stop kills the whole tree
        .kill_on_drop(true);
    if let Some(spec) = &worker {
        crate::worker::apply_tokio(&mut cmd, spec, set_worker_home);
    }
    let mut child = match cmd.spawn()
    {
        Ok(c) => c,
        Err(e) => return emit(AgentEvent::Error(format!("Couldn't start {}: {e}", adapter.bin()))),
    };
    let pid = child.id();

    let mut stderr = child.stderr.take().unwrap();
    let stderr_task = tokio::spawn(async move {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s).await;
        s
    });

    // JSON lines. Split only on "\n": some harnesses put U+2028 inside JSON strings.
    let mut lines = BufReader::new(child.stdout.take().unwrap()).split(b'\n');
    let mut saw_error = false;
    let mut aborted = false;
    loop {
        tokio::select! {
            line = lines.next_segment() => match line {
                Ok(Some(bytes)) => {
                    let Ok(v) = serde_json::from_slice::<Value>(&bytes) else { continue };
                    adapter.on_event(&v, &mut out);
                    for e in out.drain(..) {
                        saw_error |= matches!(e, AgentEvent::Error(_));
                        emit(e);
                    }
                }
                _ => break,
            },
            _ = abort.wait_for(|r| r.is_some()), if !aborted => {
                aborted = true;
                if let Some(pid) = pid {
                    kill_group(pid, "TERM");
                    tokio::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                        kill_group(pid, "KILL");
                    });
                }
            }
        }
    }
    let status = child.wait().await;
    let stderr = stderr_task.await.unwrap_or_default();
    let ok = status.as_ref().is_ok_and(|s| s.success());
    if !ok && !saw_error && !aborted {
        let tail: Vec<&str> = stderr.trim().lines().rev().take(3).collect();
        let msg = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
        emit(AgentEvent::Error(if msg.is_empty() {
            format!("{} exited with {}", adapter.bin(), status.map(|s| s.to_string()).unwrap_or_default())
        } else {
            msg
        }));
    }
}

pub(crate) fn kill_group(pid: u32, signal: &str) {
    crate::worker::kill_group(pid, signal);
}

/// One short line describing a tool call, for the "working" status.
pub fn describe(input: &Value) -> String {
    let v = ["command", "cmd", "file_path", "path", "url", "query", "pattern", "description"]
        .iter()
        .find_map(|k| input.get(*k));
    let s = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    };
    short(&s)
}

pub fn short(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect()
}

pub fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn new_uuid() -> String {
    let mut b = crate::random_bytes(16);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}
