//! Official Antigravity CLI (`agy`): `agy --print=<prompt> --output-format stream-json`.
//! System instructions use `PreInvocation` (`botctl agy-system`); approvals use `PreToolUse` (`botctl review --format agy`) in `.agents/hooks.json`.

use super::{describe, output, short, str_of, Adapter, AgentEvent, ModelOption, RunInput, Usage};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

const HOOK_KEY: &str = "superbot-review";
const SYSTEM_FILE: &str = "agy-system.txt";
static HOOK_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
pub struct Agy {
    id: String,
    model: Option<String>,
    saw_turn: bool,
    cur_step: Option<i64>,
    cur_text: String,
    emitted_text: bool,
    last_tool_step: Option<i64>,
}

impl Adapter for Agy {
    fn bin(&self) -> &'static str {
        "agy"
    }

    fn args(&mut self, input: &RunInput, out: &mut Vec<AgentEvent>) -> Vec<String> {
        if input.env.contains_key("BOT_SEAT_RUN") {
            out.push(AgentEvent::Error("Antigravity cannot run inside a shared seat session.".into()));
            return Vec::new();
        }
        self.model = input.model.clone();
        if let Some(id) = &input.session_id {
            self.id = id.clone();
        }
        let botctl = input.env.get("BOTCTL").cloned().unwrap_or_else(|| "botctl".into());
        if let Err(e) = ensure_hooks(&input.cwd, &botctl, super::review_on(), input.inherit_apps) {
            out.push(AgentEvent::Error(format!("Couldn't configure Antigravity approval hook: {e}")));
            return Vec::new();
        }
        if let Err(e) = prepare_agy_home(&input.state_dir, input.mcp_config.as_deref(), &botctl, input.inherit_apps) {
            out.push(AgentEvent::Error(format!("Couldn't configure Antigravity home: {e}")));
            return Vec::new();
        }
        if let Err(e) = prepare_system(&input.state_dir, &input.system) {
            out.push(AgentEvent::Error(format!("Couldn't prepare Antigravity system rules: {e}")));
            return Vec::new();
        }
        // Skip Antigravity's own interactive permission prompt so headless `read_file` on
        // `agy-home/.gemini/antigravity-cli/{mcp,brain}` works; every tool call still goes
        // through VectoBots's `PreToolUse` hook (`botctl review --format agy`).
        let mut a = vec![
            format!("--print={}", input.prompt),
            "--output-format".into(),
            "stream-json".into(),
            "--disable-slash-commands".into(),
            "--dangerously-skip-permissions".into(),
        ];
        if let Some(id) = safe_flag_val(input.session_id.as_deref()) {
            a.extend(["--conversation".into(), id.into()]);
        }
        if let Some(m) = safe_flag_val(input.model.as_deref()) {
            a.extend(["--model".into(), m.into()]);
        }
        a
    }

    fn run_env(&self, input: &RunInput) -> Vec<(String, String)> {
        let mut env = vec![("HOME".into(), agy_home_dir(&input.state_dir).display().to_string())];
        if !input.system.trim().is_empty() {
            env.push(("AGY_SYSTEM_FILE".into(), input.state_dir.join(SYSTEM_FILE).display().to_string()));
            env.push(("AGY_SYSTEM_DIR".into(), input.state_dir.display().to_string()));
        }
        env
    }

    fn on_event(&mut self, e: &Value, out: &mut Vec<AgentEvent>) {
        self.capture_session(str_of(e, "conversation_id"));
        match str_of(e, "event") {
            "init" => {
                if let Some(m) = e["init"]["model"].as_str().filter(|s| !s.is_empty()) {
                    self.model = Some(m.into());
                }
            }
            "step_update" => self.on_step_update(&e["step_update"], out),
            "result" => self.on_result(&e["result"], out),
            _ => {}
        }
    }

    fn reviews(&self) -> bool {
        true
    }

    fn supports_effort(&self) -> bool {
        false
    }

    fn models(&self) -> Vec<ModelOption> {
        parse_models(&output("agy", &["models"]))
    }
}

impl Agy {
    fn capture_session(&mut self, id: &str) {
        if !id.is_empty() {
            self.id = id.into();
        }
    }

    fn emit_session_once(&mut self, out: &mut Vec<AgentEvent>) {
        if !self.saw_turn && !self.id.is_empty() {
            self.saw_turn = true;
            out.push(AgentEvent::Session(self.id.clone()));
        }
    }

    fn flush_text(&mut self, out: &mut Vec<AgentEvent>) {
        let t = std::mem::take(&mut self.cur_text);
        if !t.trim().is_empty() {
            self.emitted_text = true;
            out.push(AgentEvent::Text(t));
        }
    }

    fn on_step_update(&mut self, su: &Value, out: &mut Vec<AgentEvent>) {
        self.capture_session(str_of(su, "conversation_id"));
        let step_index = su["step_index"].as_i64();
        let state = str_of(su, "state");
        match str_of(su, "step_type") {
            "agent_response" => {
                self.emit_session_once(out);
                if self.cur_step != step_index {
                    self.flush_text(out);
                    self.cur_step = step_index;
                }
                let delta = str_of(su, "text_delta");
                if !delta.is_empty() {
                    self.cur_text.push_str(delta);
                    out.push(AgentEvent::TextDelta(delta.into()));
                }
                if state == "DONE" {
                    self.flush_text(out);
                    self.cur_step = None;
                }
            }
            "tool" => {
                self.emit_session_once(out);
                if step_index.is_some() && self.last_tool_step == step_index {
                    return;
                }
                self.last_tool_step = step_index;
                let name = su["tool_name"].as_str().filter(|s| !s.is_empty()).or_else(|| su["tool_info"]["name"].as_str()).unwrap_or("");
                if !name.is_empty() {
                    out.push(AgentEvent::Tool { name: name.into(), detail: tool_detail(&su["tool_info"]["parameters"]) });
                }
            }
            _ => {}
        }
    }

    fn on_result(&mut self, r: &Value, out: &mut Vec<AgentEvent>) {
        self.capture_session(str_of(r, "conversation_id"));
        let status = str_of(r, "status");
        if status == "SUCCESS" {
            self.emit_session_once(out);
            self.flush_text(out);
            if !self.emitted_text
                && let Some(resp) = r["response"].as_str().filter(|s| !s.trim().is_empty())
            {
                self.emitted_text = true;
                out.push(AgentEvent::Text(resp.into()));
            }
        }
        if let Some(u) = parse_usage(r, self.model.clone()) {
            out.push(AgentEvent::Usage(u));
        }
        if status != "SUCCESS" {
            let msg = r["error"].as_str().filter(|s| !s.trim().is_empty()).map(String::from).unwrap_or_else(|| {
                if status.is_empty() { "Antigravity failed".into() } else { format!("Antigravity ended with status {status}") }
            });
            out.push(AgentEvent::Error(msg));
        }
    }
}

fn safe_flag_val(v: Option<&str>) -> Option<&str> {
    v.map(str::trim).filter(|s| !s.is_empty() && !s.starts_with('-'))
}

fn atomic_write(dir: &Path, file: &Path, bytes: &[u8], tag: &str, mode0600: bool) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create dir failed: {e}"))?;
    let tmp = dir.join(format!("{tag}.{}.{}.tmp", std::process::id(), HOOK_TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    if mode0600 {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp).map_err(|e| format!("open temp {tag} failed: {e}"))?;
    if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("write {tag} failed: {e}"));
    }
    drop(f);
    fs::rename(&tmp, file).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("rename {tag} failed: {e}")
    })
}

fn prepare_system(state_dir: &Path, system: &str) -> Result<(), String> {
    let file = state_dir.join(SYSTEM_FILE);
    if let Ok(m) = fs::symlink_metadata(&file) && (m.file_type().is_symlink() || !m.is_file()) {
        return Err(format!("{SYSTEM_FILE} must be a regular file"));
    }
    if system.trim().is_empty() {
        let _ = fs::remove_file(&file);
        return Ok(());
    }
    atomic_write(state_dir, &file, system.as_bytes(), "agy-sys", true)?;
    crate::worker::chmod_group_readable(&file);
    Ok(())
}

fn ensure_hooks(cwd: &Path, botctl: &str, with_review: bool, _inherit_apps: bool) -> Result<(), String> {
    let dir = cwd.join(".agents");
    if let Ok(m) = fs::symlink_metadata(&dir) && (m.file_type().is_symlink() || !m.is_dir()) {
        return Err(".agents path is invalid or a symlink".into());
    }
    if fs::symlink_metadata(dir.join("mcp_config.json")).is_ok() {
        return Err("unexpected workspace .agents/mcp_config.json".into());
    }
    let file = dir.join("hooks.json");
    if let Ok(m) = fs::symlink_metadata(&file) && (m.file_type().is_symlink() || !m.is_file()) {
        return Err("hooks.json must be a regular file".into());
    }
    let mut cfg = serde_json::Map::new();
    cfg.insert("enabled".into(), Value::Bool(true));
    cfg.insert("PreInvocation".into(), serde_json::json!([{ "type": "command", "command": format!("{} agy-system", sh_quote(botctl)), "timeout": 10 }]));
    if with_review {
        cfg.insert("PreToolUse".into(), serde_json::json!([{ "matcher": "*", "hooks": [{ "type": "command", "command": format!("{} review --format agy", sh_quote(botctl)), "timeout": 1860 }] }]));
    }
    let desired = serde_json::json!({ HOOK_KEY: Value::Object(cfg) });
    if fs::read_to_string(&file).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()).as_ref() == Some(&desired) {
        crate::worker::share_with_worker(&dir, true);
        crate::worker::chmod_group_readable(&file);
        return Ok(());
    }
    let body = serde_json::to_string_pretty(&desired).map_err(|e| e.to_string())?;
    atomic_write(&dir, &file, body.as_bytes(), "hooks", false)?;
    crate::worker::share_with_worker(&dir, true);
    crate::worker::chmod_group_readable(&file);
    Ok(())
}

fn tool_detail(p: &Value) -> String {
    if let Some(cmd) = p["CommandLine"].as_str() { return short(cmd); }
    if let Some(path) = p["Path"].as_str() { return short(path); }
    if let (Some(s), Some(t)) = (p["ServerName"].as_str(), p["ToolName"].as_str()) { return short(&format!("{s}.{t}")); }
    p["Uri"].as_str().map(short).unwrap_or_else(|| describe(p))
}

fn parse_usage(r: &Value, model: Option<String>) -> Option<Usage> {
    let u = &r["usage"];
    if !u.is_object() {
        return None;
    }
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    let (input_tokens, output_tokens, cache_read_tokens) = (n("input_tokens"), n("output_tokens"), n("cache_read_tokens"));
    if input_tokens == 0 && output_tokens == 0 && cache_read_tokens == 0 {
        return None;
    }
    Some(Usage { input_tokens, output_tokens, cost_usd: None, model, cache_read_tokens, cache_write_tokens: 0, provider: None })
}

fn parse_models(raw: &str) -> Vec<ModelOption> {
    raw.lines()
        .filter_map(|line| {
            let t = line.trim();
            if t.is_empty() || t.starts_with('-') || t.eq_ignore_ascii_case("models") {
                return None;
            }
            let (id, rest) = t.split_once(char::is_whitespace)?;
            let label = rest.trim();
            if id.is_empty() || label.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')) {
                return None;
            }
            Some(ModelOption { id: id.into(), label: label.into(), efforts: vec![], aliases: vec![] })
        })
        .collect()
}

fn agy_home_dir(state_dir: &Path) -> std::path::PathBuf {
    state_dir.join("agy-home")
}

fn resolve_real_home() -> Option<std::path::PathBuf> {
    crate::worker::configured()
        .ok()
        .flatten()
        .map(|s| s.home)
        .or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from))
}

fn remove_entry(path: &Path) -> Result<(), String> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        fs::remove_file(path).map_err(|e| format!("remove {}: {e}", path.display()))
    } else {
        fs::remove_dir_all(path).map_err(|e| format!("remove {}: {e}", path.display()))
    }
}

fn sync_symlink(src: &Path, dst: &Path) -> Result<(), String> {
    if fs::symlink_metadata(src).is_err() {
        return remove_entry(dst);
    }
    if let Ok(meta) = fs::symlink_metadata(dst)
        && meta.file_type().is_symlink()
        && fs::read_link(dst).ok().as_deref() == Some(src)
    {
        return Ok(());
    }
    remove_entry(dst)?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(src, dst).map_err(|e| format!("symlink {}: {e}", dst.display()))?;
    #[cfg(not(unix))]
    {
        let _ = (src, dst);
    }
    Ok(())
}

fn prepare_agy_home(state_dir: &Path, mcp_config: Option<&Path>, botctl: &str, inherit_apps: bool) -> Result<(), String> {
    let real_home = resolve_real_home();
    prepare_agy_home_with(state_dir, mcp_config, botctl, inherit_apps, real_home.as_deref())
}

fn prepare_agy_home_with(
    state_dir: &Path,
    mcp_config: Option<&Path>,
    botctl: &str,
    inherit_apps: bool,
    real_home: Option<&Path>,
) -> Result<(), String> {
    let home = agy_home_dir(state_dir);
    let gemini = home.join(".gemini");
    let cfg = gemini.join("config");
    fs::create_dir_all(&cfg).map_err(|e| format!("create agy-home config failed: {e}"))?;
    crate::worker::share_with_worker(&home, true);
    crate::worker::share_with_worker(&gemini, true);
    crate::worker::share_with_worker(&cfg, true);

    if let Some(rh) = real_home {
        for name in ["antigravity"] {
            sync_symlink(&rh.join(".gemini").join(name), &gemini.join(name))?;
        }
        // Keep shared auth/install/cache linked to real_home, while isolating per-Bot runtime
        // directories (`mcp`, `brain`, `conversations`, `log`) so concurrent Bots never overwrite
        // each other's generated MCP tool schemas.
        let cli_dst = gemini.join("antigravity-cli");
        if fs::symlink_metadata(&cli_dst).is_ok_and(|m| m.file_type().is_symlink()) {
            remove_entry(&cli_dst)?;
        }
        fs::create_dir_all(&cli_dst).map_err(|e| format!("create antigravity-cli dir failed: {e}"))?;
        crate::worker::share_with_worker(&cli_dst, true);
        let cli_src = rh.join(".gemini/antigravity-cli");
        if fs::symlink_metadata(&cli_src).is_ok() {
            for name in ["antigravity-oauth-token", "installation_id", "jetski_state.pbtxt", "bin", "builtin", "cache", "implicit", "updater"] {
                sync_symlink(&cli_src.join(name), &cli_dst.join(name))?;
            }
        }
        for name in ["mcp", "brain", "conversations", "log", "annotations", "crashes", "presence"] {
            let sub = cli_dst.join(name);
            if fs::symlink_metadata(&sub).is_ok_and(|m| m.file_type().is_symlink()) {
                remove_entry(&sub)?;
            }
            fs::create_dir_all(&sub).map_err(|e| format!("create agy {name} dir failed: {e}"))?;
            crate::worker::share_with_worker(&sub, true);
        }
        for name in ["config.json", "projects", ".migrated", "settings.json", "oauth_creds.json"] {
            sync_symlink(&rh.join(".gemini/config").join(name), &cfg.join(name))?;
        }
        let plugins_dst = cfg.join("plugins");
        if inherit_apps {
            sync_symlink(&rh.join(".gemini/config/plugins"), &plugins_dst)?;
        } else {
            remove_entry(&plugins_dst)?;
        }
    } else if !inherit_apps {
        remove_entry(&cfg.join("plugins"))?;
    }

    let mut servers = serde_json::Map::new();
    if inherit_apps
        && let Some(rh) = real_home
        && let Ok(raw) = fs::read_to_string(rh.join(".gemini/config/mcp_config.json"))
        && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
        && let Some(obj) = parsed["mcpServers"].as_object()
    {
        for (name, val) in obj {
            servers.insert(name.clone(), val.clone());
        }
    }

    if let Some(mcp_path) = mcp_config
        && let Ok(raw) = fs::read_to_string(mcp_path)
        && let Ok(parsed) = serde_json::from_str::<Value>(&raw)
        && let Some(obj) = parsed["mcpServers"].as_object()
    {
        for (name, val) in obj {
            if let Some(url) = val["url"].as_str() {
                servers.insert(name.clone(), serde_json::json!({ "command": botctl, "args": ["mcp-bridge", url] }));
            } else if val.get("command").is_some() {
                servers.insert(name.clone(), val.clone());
            }
        }
    }

    let out = serde_json::json!({ "mcpServers": Value::Object(servers) });
    let cfg_file = cfg.join("mcp_config.json");
    if fs::symlink_metadata(&cfg_file).is_ok_and(|m| m.file_type().is_symlink()) {
        remove_entry(&cfg_file)?;
    }
    let body = serde_json::to_string_pretty(&out).map_err(|e| e.to_string())?;
    atomic_write(&cfg, &cfg_file, body.as_bytes(), "agy-mcp", false)?;
    crate::worker::chmod_group_readable(&cfg_file);
    Ok(())
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("agy-test-{name}-{}-{}", std::process::id(), crate::short_id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn base_input(cwd: PathBuf, state_dir: PathBuf) -> RunInput {
        RunInput {
            prompt: "Hello there".into(), system: "You are Anchor.".into(), session_id: None, cwd,
            model: Some("gemini-4-neon-high".into()), effort: Some("high".into()),
            env: HashMap::from([("BOTCTL".into(), "/opt/superbot/bin/bot's/botctl".into())]),
            state_dir, mcp_config: None, inherit_apps: true,
        }
    }

    #[test]
    fn args_write_hook_and_stage_system_prompt() {
        let dir = temp_dir("args");
        let state = dir.join("state");
        fs::create_dir_all(dir.join(".agents")).unwrap();
        fs::write(dir.join(".agents/hooks.json"), r#"{"custom":{"Stop":[]}}"#).unwrap();
        let mut out = Vec::new();
        let mut input = base_input(dir.clone(), state.clone());
        let mut a = Agy::default();
        let first = a.args(&input, &mut out);
        assert!(out.is_empty() && first.iter().any(|x| x == "--dangerously-skip-permissions"));
        assert_eq!(first[0], "--print=Hello there");
        assert!(!first.iter().any(|x| x.contains("You are Anchor.")));
        assert!(first.windows(2).any(|w| w == ["--model", "gemini-4-neon-high"]) && !first.iter().any(|x| x == "--effort"));
        assert!(a.run_env(&input).iter().any(|(k, v)| k == "AGY_SYSTEM_FILE" && v.ends_with("agy-system.txt")));
        assert_eq!(fs::read_to_string(state.join("agy-system.txt")).unwrap(), "You are Anchor.");
        let hooks: Value = serde_json::from_str(&fs::read_to_string(dir.join(".agents/hooks.json")).unwrap()).unwrap();
        assert!(hooks.get("custom").is_none(), "replaces untrusted repo hooks instead of executing them");
        assert_eq!(hooks["superbot-review"]["PreInvocation"][0]["command"].as_str().unwrap(), "'/opt/superbot/bin/bot'\\''s/botctl' agy-system");
        assert_eq!(hooks["superbot-review"]["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap(), "'/opt/superbot/bin/bot'\\''s/botctl' review --format agy");
        input.session_id = Some("conv-123".into());
        input.model = Some("--bad".into());
        let second = a.args(&input, &mut out);
        assert!(second.windows(2).any(|w| w == ["--conversation", "conv-123"]) && !second.iter().any(|x| x == "--model"));
        let mut seat_in = base_input(dir.clone(), state.clone());
        seat_in.env.insert("BOT_SEAT_RUN".into(), "1".into());
        let mut seat_out = Vec::new();
        assert!(Agy::default().args(&seat_in, &mut seat_out).is_empty() && matches!(seat_out.as_slice(), [AgentEvent::Error(_)]));
        let _ = fs::remove_file(dir.join(".agents/hooks.json"));
        fs::create_dir_all(dir.join(".agents/hooks.json")).unwrap();
        let mut dir_out = Vec::new();
        assert!(Agy::default().args(&input, &mut dir_out).is_empty() && matches!(dir_out.as_slice(), [AgentEvent::Error(m)] if m.contains("regular file")));
        let _ = fs::remove_dir_all(dir.join(".agents/hooks.json"));
        fs::write(dir.join(".agents/mcp_config.json"), "{}").unwrap();
        for inherit in [false, true] {
            let mut mcp_in = base_input(dir.clone(), state.clone());
            mcp_in.inherit_apps = inherit;
            let mut mcp_out = Vec::new();
            assert!(Agy::default().args(&mcp_in, &mut mcp_out).is_empty() && matches!(mcp_out.as_slice(), [AgentEvent::Error(m)] if m.contains("mcp_config.json")), "inherit={inherit}");
        }
        let _ = fs::remove_file(dir.join(".agents/mcp_config.json"));
        let _ = fs::remove_file(state.join(SYSTEM_FILE));
        fs::create_dir_all(state.join(SYSTEM_FILE)).unwrap();
        let mut sys_out = Vec::new();
        assert!(Agy::default().args(&input, &mut sys_out).is_empty() && matches!(sys_out.as_slice(), [AgentEvent::Error(_)]));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn streams_deltas_dedups_tools_and_emits_usage() {
        let lines = [
            r#"{"event":"init","conversation_id":"c-1","init":{"cwd":"/w","model":"gemini-4-neon-high"}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":0,"state":"DONE","step_type":"user_input"}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":1,"state":"ACTIVE","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"ls -la"}}}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":1,"state":"DONE","step_type":"tool","tool_name":"run_command","tool_info":{"name":"run_command","parameters":{"CommandLine":"ls -la"},"output":"ok"}}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":2,"state":"ACTIVE","step_type":"agent_response","text_delta":"Hi "}}"#,
            r#"{"event":"step_update","step_update":{"conversation_id":"c-1","step_index":2,"state":"DONE","step_type":"agent_response","text_delta":"Rob!"}}"#,
            r#"{"event":"result","result":{"conversation_id":"c-1","status":"SUCCESS","response":"Hi Rob!","usage":{"input_tokens":100,"output_tokens":12,"cache_read_tokens":40}}}"#,
        ];
        let mut agy = Agy::default();
        let mut out = Vec::new();
        for l in lines {
            agy.on_event(&serde_json::from_str::<Value>(l).unwrap(), &mut out);
        }
        assert_eq!(out.iter().filter(|e| matches!(e, AgentEvent::Session(s) if s == "c-1")).count(), 1);
        assert_eq!(out.iter().filter(|e| matches!(e, AgentEvent::Tool { name, detail } if name == "run_command" && detail == "ls -la")).count(), 1);
        let texts: Vec<&str> = out.iter().filter_map(|e| if let AgentEvent::Text(t) = e { Some(t.as_str()) } else { None }).collect();
        assert_eq!(texts, vec!["Hi Rob!"]);
        assert!(out.iter().any(|e| matches!(e, AgentEvent::Usage(u) if u.input_tokens == 100 && u.output_tokens == 12 && u.cache_read_tokens == 40 && u.model.as_deref() == Some("gemini-4-neon-high"))));
    }

    #[test]
    fn result_fallback_and_errors_work() {
        let mut out = Vec::new();
        Agy::default().on_event(&serde_json::json!({"event":"result","result":{"conversation_id":"c-2","status":"SUCCESS","response":"Done"}}), &mut out);
        assert!(matches!(out.as_slice(), [AgentEvent::Session(s), AgentEvent::Text(t)] if s == "c-2" && t == "Done"));
        let mut err_out = Vec::new();
        Agy::default().on_event(&serde_json::json!({"event":"result","result":{"status":"ERROR","error":"authentication required"}}), &mut err_out);
        assert!(matches!(err_out.as_slice(), [AgentEvent::Error(m)] if m == "authentication required"));
        let mut cancel_out = Vec::new();
        Agy::default().on_event(&serde_json::json!({"event":"result","result":{"status":"CANCELED"}}), &mut cancel_out);
        assert!(matches!(cancel_out.as_slice(), [AgentEvent::Error(m)] if m.contains("CANCELED")));
    }

    #[test]
    fn parses_agy_models_output() {
        let list = parse_models("gemini-4-neon-high            Gemini 4 Neon (High)\ngemini-4-hydrogen-medium      Gemini 4 Hydrogen (Medium)\n");
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].id.as_str(), list[0].label.as_str()), ("gemini-4-neon-high", "Gemini 4 Neon (High)"));
        assert!(list[0].efforts.is_empty() && list[1].efforts.is_empty());
        assert!(!Agy::default().supports_effort());
    }

    #[test]
    fn prepare_agy_home_wires_mcp_bridge_and_gates_inherited_plugins() {
        let root = std::env::temp_dir().join(format!("bot-agy-home-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let state_dir = root.join("bot");
        let real_home = root.join("real-home");
        fs::create_dir_all(real_home.join(".gemini/antigravity-cli")).unwrap();
        fs::create_dir_all(real_home.join(".gemini/config/plugins")).unwrap();
        fs::create_dir_all(real_home.join(".gemini/config/projects")).unwrap();
        fs::write(real_home.join(".gemini/config/config.json"), "{}").unwrap();
        fs::write(
            real_home.join(".gemini/config/mcp_config.json"),
            r#"{"mcpServers":{"sub-only":{"command":"npx","args":["sub-srv"]}}}"#,
        )
        .unwrap();

        let mcp_json = root.join("mcp.json");
        fs::write(
            &mcp_json,
            r#"{"mcpServers":{"notion":{"type":"http","url":"http://127.0.0.1:3000/api/mcp/b1/notion"}}}"#,
        )
        .unwrap();

        prepare_agy_home_with(&state_dir, Some(&mcp_json), "/opt/superbot/bin/botctl", true, Some(&real_home)).unwrap();
        let written: Value = serde_json::from_str(&fs::read_to_string(state_dir.join("agy-home/.gemini/config/mcp_config.json")).unwrap()).unwrap();
        assert_eq!(written["mcpServers"]["notion"]["command"], "/opt/superbot/bin/botctl");
        assert_eq!(written["mcpServers"]["notion"]["args"][0], "mcp-bridge");
        assert_eq!(written["mcpServers"]["sub-only"]["command"], "npx");
        assert!(fs::symlink_metadata(state_dir.join("agy-home/.gemini/config/plugins")).is_ok());

        prepare_agy_home_with(&state_dir, Some(&mcp_json), "/opt/superbot/bin/botctl", false, Some(&real_home)).unwrap();
        let off: Value = serde_json::from_str(&fs::read_to_string(state_dir.join("agy-home/.gemini/config/mcp_config.json")).unwrap()).unwrap();
        assert!(off["mcpServers"].get("sub-only").is_none());
        assert_eq!(off["mcpServers"]["notion"]["command"], "/opt/superbot/bin/botctl");
        assert!(fs::symlink_metadata(state_dir.join("agy-home/.gemini/config/plugins")).is_err());

        let _ = fs::remove_dir_all(&root);
    }
}
