//! Keeps one warm persistent harness process alive per Bot during live voice calls.

use super::{kill_group, strip_env, AbortReason, Adapter, AgentEvent, RunInput};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{LazyLock, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Split};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::watch;
use tokio::task::JoinHandle;

#[derive(Clone, Debug, PartialEq, Eq)]
struct WarmKey {
    harness: String,
    session_id: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    mcp_config: Option<PathBuf>,
    mcp_hash: String,
    provider_sig: String,
    inherit_apps: bool,
}

impl WarmKey {
    fn from_input(harness: &str, input: &RunInput) -> Self {
        let mcp_hash = input
            .mcp_config
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        let mut sig_parts: Vec<String> = ["BOT_MCP_SERVERS", "ANTHROPIC_BASE_URL", "OPENAI_BASE_URL", "GEMINI_API_KEY", "BOT_PROVIDER"]
            .iter()
            .filter_map(|k| input.env.get(*k).map(|v| format!("{k}={v}")))
            .collect();
        sig_parts.sort();
        Self {
            harness: harness.to_string(),
            session_id: input.session_id.clone(),
            model: input.model.clone(),
            effort: if super::supports_effort(harness) { input.effort.clone() } else { None },
            mcp_config: input.mcp_config.clone(),
            mcp_hash,
            provider_sig: sig_parts.join(";"),
            inherit_apps: input.inherit_apps,
        }
    }
}

struct WarmProc {
    key: WarmKey,
    adapter: Box<dyn Adapter>,
    child: Child,
    pid: Option<u32>,
    stdin: Option<ChildStdin>,
    lines: Split<BufReader<ChildStdout>>,
    stderr: JoinHandle<String>,
    bin: &'static str,
}

static SESSIONS: LazyLock<Mutex<HashMap<String, WarmProc>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

pub fn drop_bot(bot_id: &str) {
    if let Some(proc) = SESSIONS.lock().ok().and_then(|mut m| m.remove(bot_id)) { terminate(proc); }
}

pub fn drop_all() {
    let all: Vec<WarmProc> = SESSIONS.lock().ok().map(|mut m| m.drain().map(|(_, p)| p).collect()).unwrap_or_default();
    for proc in all { terminate(proc); }
}

pub fn prewarm(bot_id: &str, harness: &str, mut input: RunInput) {
    let Some(mut adapter) = super::get(harness) else { return };
    if !adapter.supports_effort() {
        input.effort = None;
    }
    let mut out = Vec::new();
    let Some(args) = adapter.persistent_args(&input, &mut out) else { return };
    let key = WarmKey::from_input(harness, &input);
    let live = SESSIONS.lock().ok().and_then(|mut m| m.get_mut(bot_id).map(|p| p.key == key && is_alive(&mut p.child))).unwrap_or(false);
    if !live && let Ok(proc) = spawn_warm(adapter, args, key, &input) { park_proc(bot_id, proc); }
}

pub async fn run_turn(bot_id: &str, harness: &str, input: RunInput, abort: watch::Receiver<AbortReason>, emit: impl FnMut(AgentEvent)) {
    run_turn_with(bot_id, harness, super::get, input, abort, emit).await;
}

async fn run_turn_with(
    bot_id: &str, harness: &str, factory: fn(&str) -> Option<Box<dyn Adapter>>,
    mut input: RunInput, mut abort: watch::Receiver<AbortReason>, mut emit: impl FnMut(AgentEvent),
) {
    let Some(mut adapter) = factory(harness) else { return };
    if !adapter.supports_effort() {
        input.effort = None;
    }
    let mut pre_out = Vec::new();
    let turn_id = super::new_uuid();
    let (Some(args), Some(line)) = (adapter.persistent_args(&input, &mut pre_out), adapter.stdin_turn(&input.prompt, &turn_id)) else {
        super::run(adapter, input, abort, emit).await;
        return;
    };
    let key = WarmKey::from_input(harness, &input);
    let mut proc = match acquire_or_spawn(bot_id, adapter, args, pre_out, key.clone(), &input, &mut emit) {
        Some(p) => p,
        None => return,
    };
    if send_turn(&mut proc, &line).await.is_err() {
        terminate(proc);
        proc = match respawn_and_send(factory, harness, key, &input, &line).await {
            Ok(p) => p,
            Err(e) => return emit(AgentEvent::Error(e)),
        };
    }
    let out = drive_turn(&mut proc, &turn_id, &mut abort, &mut emit).await;
    if out.turn_done && !out.saw_error && !out.aborted {
        if crate::features::voice_v2::is_warm_wanted(bot_id) && is_alive(&mut proc.child) {
            park_proc(bot_id, proc);
        } else {
            terminate(proc);
        }
    } else {
        finish_dead_proc(proc, out.saw_error, out.aborted, &mut emit).await;
    }
}

fn acquire_or_spawn(
    bot_id: &str, adapter: Box<dyn Adapter>, args: Vec<String>, mut pre_out: Vec<AgentEvent>,
    key: WarmKey, input: &RunInput, emit: &mut impl FnMut(AgentEvent),
) -> Option<WarmProc> {
    if let Some(p) = take_matching(bot_id, &key) { return Some(p); }
    let has_err = pre_out.iter().any(|e| matches!(e, AgentEvent::Error(_)));
    pre_out.drain(..).for_each(&mut *emit);
    if has_err { return None; }
    spawn_warm(adapter, args, key, input).map_err(|e| emit(AgentEvent::Error(e))).ok()
}

async fn respawn_and_send(
    factory: fn(&str) -> Option<Box<dyn Adapter>>, harness: &str, key: WarmKey, input: &RunInput, line: &str,
) -> Result<WarmProc, String> {
    let mut a = factory(harness).ok_or_else(|| format!("Unknown harness {harness}"))?;
    let mut out = Vec::new();
    let args = a.persistent_args(input, &mut out).ok_or_else(|| format!("{harness} has no persistent mode"))?;
    let mut proc = spawn_warm(a, args, key, input)?;
    if let Err(e) = send_turn(&mut proc, line).await {
        terminate(proc);
        return Err(e);
    }
    Ok(proc)
}

fn is_alive(child: &mut Child) -> bool {
    child.try_wait().ok().flatten().is_none()
}

fn take_matching(bot_id: &str, key: &WarmKey) -> Option<WarmProc> {
    let mut proc = SESSIONS.lock().ok().and_then(|mut m| m.remove(bot_id))?;
    if proc.key == *key && is_alive(&mut proc.child) { Some(proc) } else { terminate(proc); None }
}

fn park_proc(bot_id: &str, proc: WarmProc) {
    if let Some(old) = SESSIONS.lock().ok().and_then(|mut m| m.insert(bot_id.to_string(), proc)) { terminate(old); }
}

fn spawn_warm(adapter: Box<dyn Adapter>, args: Vec<String>, key: WarmKey, input: &RunInput) -> Result<WarmProc, String> {
    let worker = crate::worker::configured()?;
    let bin = adapter.bin();
    let extra_env = adapter.run_env(input);
    let set_worker_home = !extra_env.iter().any(|(k, _)| k == "HOME");
    let mut cmd = Command::new(bin);
    strip_env(&mut cmd);
    cmd.args(&args).current_dir(&input.cwd).envs(&input.env).envs(extra_env)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .process_group(0).kill_on_drop(true);
    if let Some(spec) = &worker {
        crate::worker::apply_tokio(&mut cmd, spec, set_worker_home);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't start {bin}: {e}"))?;
    let pid = child.id();
    let stdin = child.stdin.take();
    let stdout = child.stdout.take().ok_or_else(|| format!("Missing stdout for {bin}"))?;
    let mut stderr = child.stderr.take().ok_or_else(|| format!("Missing stderr for {bin}"))?;
    let stderr_task = tokio::spawn(async move {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s).await;
        s
    });
    Ok(WarmProc { key, adapter, child, pid, stdin, lines: BufReader::new(stdout).split(b'\n'), stderr: stderr_task, bin })
}

async fn send_turn(proc: &mut WarmProc, line: &str) -> Result<(), String> {
    let Some(stdin) = proc.stdin.as_mut() else { return Err(format!("{} stdin is closed", proc.bin)); };
    let payload = format!("{line}\n");
    stdin.write_all(payload.as_bytes()).await.map_err(|e| format!("Couldn't write to {}: {e}", proc.bin))?;
    stdin.flush().await.map_err(|e| format!("Couldn't flush {}: {e}", proc.bin))
}

struct TurnOutcome { turn_done: bool, saw_error: bool, aborted: bool }

async fn drive_turn(proc: &mut WarmProc, turn_id: &str, abort: &mut watch::Receiver<AbortReason>, emit: &mut impl FnMut(AgentEvent)) -> TurnOutcome {
    let (mut out, mut turn_done, mut saw_error, mut aborted) = (Vec::new(), false, false, false);
    let mut started = !proc.adapter.supports_turn_replay();
    loop {
        tokio::select! {
            line = proc.lines.next_segment() => match line {
                Ok(Some(bytes)) => {
                    let Ok(v) = serde_json::from_slice::<Value>(&bytes) else { continue };
                    if handle_warm_line(proc, turn_id, &v, &mut out, &mut started, &mut saw_error, emit) {
                        turn_done = true;
                        break;
                    }
                }
                _ => break,
            },
            _ = abort.wait_for(|r| r.is_some()), if !aborted => {
                aborted = true;
                if let Some(pid) = proc.pid {
                    kill_group(pid, "TERM");
                    tokio::spawn(async move { tokio::time::sleep(std::time::Duration::from_secs(5)).await; kill_group(pid, "KILL"); });
                }
            }
        }
    }
    TurnOutcome { turn_done, saw_error, aborted }
}

fn handle_warm_line(
    proc: &mut WarmProc, turn_id: &str, v: &Value, out: &mut Vec<AgentEvent>,
    started: &mut bool, saw_error: &mut bool, emit: &mut impl FnMut(AgentEvent),
) -> bool {
    if !*started {
        if proc.adapter.is_turn_start(v, turn_id) {
            *started = true;
            return false;
        }
        proc.adapter.on_event(v, out);
        for e in out.drain(..) {
            match e {
                AgentEvent::Session(ref s) => { proc.key.session_id = Some(s.clone()); emit(e); }
                AgentEvent::Info { .. } => emit(e),
                AgentEvent::Error(_) => { *saw_error = true; emit(e); }
                _ => {}
            }
        }
        if proc.adapter.is_turn_done(v) {
            if !*saw_error {
                eprintln!("[warm] skipped unsolicited pre-turn result while waiting for turn={turn_id}");
                return false;
            }
            return true;
        }
        return false;
    }
    proc.adapter.on_event(v, out);
    for e in out.drain(..) {
        if let AgentEvent::Session(ref s) = e { proc.key.session_id = Some(s.clone()); }
        *saw_error |= matches!(e, AgentEvent::Error(_));
        emit(e);
    }
    proc.adapter.is_turn_done(v)
}

async fn finish_dead_proc(mut proc: WarmProc, saw_error: bool, aborted: bool, emit: &mut impl FnMut(AgentEvent)) {
    drop(proc.stdin.take());
    if !aborted && let Some(pid) = proc.pid { kill_group(pid, "TERM"); }
    let status = match tokio::time::timeout(std::time::Duration::from_secs(2), proc.child.wait()).await {
        Ok(res) => res,
        Err(_) => {
            if let Some(pid) = proc.pid { kill_group(pid, "KILL"); }
            proc.child.wait().await
        }
    };
    let stderr = proc.stderr.await.unwrap_or_default();
    if !status.as_ref().is_ok_and(|s| s.success()) && !saw_error && !aborted {
        let msg = stderr.trim().lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
        emit(AgentEvent::Error(if msg.is_empty() {
            format!("{} exited with {}", proc.bin, status.map(|s| s.to_string()).unwrap_or_default())
        } else { msg }));
    }
}

fn terminate(mut proc: WarmProc) {
    drop(proc.stdin.take());
    let pid = proc.pid;
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            if let Some(p) = pid { kill_group(p, "TERM"); }
            if tokio::time::timeout(std::time::Duration::from_secs(3), proc.child.wait()).await.is_err() {
                if let Some(p) = pid { kill_group(p, "KILL"); }
                let _ = proc.child.wait().await;
            }
            proc.stderr.abort();
        });
    } else if let Some(p) = pid { kill_group(p, "KILL"); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::ModelOption;

    struct ShellEcho;

    impl Adapter for ShellEcho {
        fn bin(&self) -> &'static str { "sh" }
        fn args(&mut self, _: &RunInput, _: &mut Vec<AgentEvent>) -> Vec<String> { vec![] }
        fn persistent_args(&mut self, _: &RunInput, _: &mut Vec<AgentEvent>) -> Option<Vec<String>> {
            Some(vec!["-c".into(), "while IFS= read -r l; do printf '{\"pid\":%d,\"line\":%s}\\n' \"$$\" \"$l\"; done".into()])
        }
        fn stdin_turn(&self, prompt: &str, _turn_id: &str) -> Option<String> { Some(serde_json::json!({ "text": prompt }).to_string()) }
        fn is_turn_done(&self, e: &Value) -> bool { e["pid"].is_number() }
        fn on_event(&mut self, e: &Value, out: &mut Vec<AgentEvent>) {
            if let Some(pid) = e["pid"].as_i64() {
                out.push(AgentEvent::Text(format!("{pid}:{}", e["line"]["text"].as_str().unwrap_or(""))));
            }
        }
        fn models(&self) -> Vec<ModelOption> { vec![] }
    }

    fn echo_factory(_: &str) -> Option<Box<dyn Adapter>> { Some(Box::new(ShellEcho)) }

    fn sample_input(prompt: &str) -> RunInput {
        RunInput {
            prompt: prompt.into(), system: String::new(), session_id: None, cwd: std::env::temp_dir(),
            model: Some("m".into()), effort: Some("low".into()), env: HashMap::new(),
            state_dir: std::env::temp_dir(), mcp_config: None, inherit_apps: false,
        }
    }

    #[test]
    fn warm_key_detects_config_changes() {
        let a = sample_input("hi");
        let mut b = sample_input("bye");
        assert_eq!(WarmKey::from_input("claude", &a), WarmKey::from_input("claude", &b));
        b.effort = Some("high".into());
        assert_ne!(WarmKey::from_input("claude", &a), WarmKey::from_input("claude", &b));
        assert_eq!(WarmKey::from_input("agy", &a), WarmKey::from_input("agy", &b));
    }

    #[tokio::test]
    async fn warm_process_reuses_one_child_across_two_turns() {
        let bot_id = "warm-test-bot";
        crate::features::voice_v2::track_call(bot_id, 8801);
        let (_tx, rx) = watch::channel(None);
        let mut first = Vec::new();
        run_turn_with(bot_id, "sh", echo_factory, sample_input("one"), rx.clone(), |e| {
            if let AgentEvent::Text(t) = e { first.push(t); }
        }).await;
        let mut second = Vec::new();
        run_turn_with(bot_id, "sh", echo_factory, sample_input("two"), rx, |e| {
            if let AgentEvent::Text(t) = e { second.push(t); }
        }).await;
        drop_bot(bot_id);
        crate::features::voice_v2::untrack_call(bot_id, 8801);
        assert_eq!(first[0].split(':').next(), second[0].split(':').next());
        assert!(first[0].ends_with(":one") && second[0].ends_with(":two"));
    }

    #[tokio::test]
    async fn clean_turn_after_hangup_emits_no_error() {
        let bot_id = "warm-hangup-bot";
        let (_tx, rx) = watch::channel(None);
        let mut texts = Vec::new();
        let mut errors = Vec::new();
        run_turn_with(bot_id, "sh", echo_factory, sample_input("notes"), rx, |e| match e {
            AgentEvent::Text(t) => texts.push(t),
            AgentEvent::Error(m) => errors.push(m),
            _ => {}
        }).await;
        assert_eq!(texts.len(), 1);
        assert!(texts[0].ends_with(":notes"));
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    }

    struct ShellReplay;

    impl Adapter for ShellReplay {
        fn bin(&self) -> &'static str { "sh" }
        fn args(&mut self, _: &RunInput, _: &mut Vec<AgentEvent>) -> Vec<String> { vec![] }
        fn persistent_args(&mut self, _: &RunInput, _: &mut Vec<AgentEvent>) -> Option<Vec<String>> {
            Some(vec!["-c".into(), "IFS= read -r a; printf '{\"type\":\"text\",\"t\":\"unsolicited\"}\\n{\"type\":\"result\"}\\n'; printf '%s\\n' \"$a\"; printf '{\"type\":\"text\",\"t\":\"first\"}\\n{\"type\":\"result\"}\\n'; IFS= read -r b; printf '{\"type\":\"text\",\"t\":\"stale\"}\\n{\"type\":\"result\"}\\n'; printf '%s\\n' \"$b\"; printf '{\"type\":\"text\",\"t\":\"second\"}\\n{\"type\":\"result\"}\\n'".into()])
        }
        fn stdin_turn(&self, prompt: &str, turn_id: &str) -> Option<String> {
            Some(serde_json::json!({ "type": "user", "uuid": turn_id, "text": prompt }).to_string())
        }
        fn supports_turn_replay(&self) -> bool { true }
        fn is_turn_start(&self, e: &Value, turn_id: &str) -> bool { e["type"] == "user" && e["uuid"] == turn_id }
        fn is_turn_done(&self, e: &Value) -> bool { e["type"] == "result" }
        fn on_event(&mut self, e: &Value, out: &mut Vec<AgentEvent>) {
            if let Some(t) = e["t"].as_str() { out.push(AgentEvent::Text(t.into())); }
        }
        fn models(&self) -> Vec<ModelOption> { vec![] }
    }

    fn replay_factory(_: &str) -> Option<Box<dyn Adapter>> { Some(Box::new(ShellReplay)) }

    #[tokio::test]
    async fn unsolicited_output_before_turn_replay_is_ignored() {
        let bot_id = "warm-replay-bot";
        crate::features::voice_v2::track_call(bot_id, 8802);
        let (_tx, rx) = watch::channel(None);
        let mut first = Vec::new();
        run_turn_with(bot_id, "sh", replay_factory, sample_input("one"), rx.clone(), |e| {
            if let AgentEvent::Text(t) = e { first.push(t); }
        }).await;
        let mut second = Vec::new();
        run_turn_with(bot_id, "sh", replay_factory, sample_input("two"), rx, |e| {
            if let AgentEvent::Text(t) = e { second.push(t); }
        }).await;
        drop_bot(bot_id);
        crate::features::voice_v2::untrack_call(bot_id, 8802);
        assert_eq!(first, vec!["first"]);
        assert_eq!(second, vec!["second"]);
    }
}
