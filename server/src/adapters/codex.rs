//! Codex CLI: `codex exec --json`. Resumes with `codex exec resume <thread id>`.
//! Approvals: a PreToolUse hook runs `botctl review` before shell commands, file patches,
//! and MCP tools. Codex sends the same JSON as Claude Code (`tool_name`, `tool_input`).
//! Checked with Codex 0.169: a "deny" answer stops the command in `codex exec`.
//! Codex's own web search runs on OpenAI's side and has no hook; it only reads.
//! Limitation: Codex fixes its instructions when a session starts, so later memory
//! changes reach it only through its memory file, not the system prompt.

use super::{output, short, str_of, Adapter, AgentEvent, ModelOption, RunInput, Usage};
use serde_json::Value;

pub struct Codex;

impl Adapter for Codex {
    fn bin(&self) -> &'static str {
        "codex"
    }

    fn args(&mut self, input: &RunInput, _out: &mut Vec<AgentEvent>) -> Vec<String> {
        let mut a: Vec<String> = vec!["exec".into()];
        if input.session_id.is_some() {
            a.push("resume".into());
        }
        a.extend(["--json", "--skip-git-repo-check", "--dangerously-bypass-approvals-and-sandbox"].map(String::from));
        // Approvals. The hook is given on the command line, so it can't be edited away, and
        // trusted for this run only. Hooks are forced on in case config.toml turns them off.
        let botctl = input.env.get("BOTCTL").cloned().unwrap_or_else(|| "botctl".into());
        let cmd = Value::String(format!("{} review", sh_quote(&botctl)));
        a.extend([
            "--dangerously-bypass-hook-trust".into(),
            "-c".into(),
            "features.hooks=true".into(),
            "-c".into(),
            format!("hooks.PreToolUse=[{{matcher=\"*\", hooks=[{{type=\"command\", command={cmd}, timeout=1860}}]}}]"),
            "-c".into(),
        ]);
        // Apps connected to the ChatGPT account are on by default in Codex (`features.apps`, OpenAI config
        // reference; not checked against an installed Codex). Off unless the user said yes for this Bot.
        if !input.inherit_apps {
            // The "-c" above is still waiting for its value.
            a.extend(["features.apps=false".into(), "-c".into()]);
        }
        a.push(format!("developer_instructions={}", Value::String(input.system.clone())));
        if let Some(m) = &input.model {
            a.extend(["-m".into(), m.clone()]);
        }
        if let Some(e) = &input.effort {
            a.extend(["-c".into(), format!("model_reasoning_effort={}", Value::String(e.clone()))]);
        }
        a.extend(mcp_override_args(input.mcp_config.as_deref(), &botctl));
        a.push("--".into());
        if let Some(id) = &input.session_id {
            a.push(id.clone());
        }
        a.push(input.prompt.clone());
        a
    }

    fn on_event(&mut self, e: &Value, out: &mut Vec<AgentEvent>) {
        let item = &e["item"];
        let kind = str_of(item, "type");
        match str_of(e, "type") {
            "thread.started" => out.push(AgentEvent::Session(str_of(e, "thread_id").into())),
            "item.completed" if kind == "agent_message" && !str_of(item, "text").trim().is_empty() => {
                out.push(AgentEvent::Text(str_of(item, "text").into()))
            }
            "item.started" if kind == "command_execution" => {
                out.push(AgentEvent::Tool { name: "shell".into(), detail: unwrap(str_of(item, "command")) })
            }
            "item.started" if !kind.is_empty() && kind != "reasoning" => {
                let detail = match (item["server"].as_str(), item["tool"].as_str()) {
                    (Some(s), Some(t)) => format!("{s}.{t}"),
                    _ => str_of(item, "query").into(),
                };
                out.push(AgentEvent::Tool { name: kind.into(), detail })
            }
            // `turn.completed` carries the turn's token counts. Codex reports no cost (subscription).
            "turn.completed" if e["usage"].is_object() => {
                let n = |k: &str| e["usage"][k].as_u64().unwrap_or(0);
                if n("input_tokens") + n("output_tokens") > 0 {
                    out.push(AgentEvent::Usage(Usage { input_tokens: n("input_tokens"), output_tokens: n("output_tokens"), cost_usd: None, model: None, ..Default::default() }));
                }
            }
            "turn.failed" | "error" => {
                let msg = e["error"]["message"].as_str().or(e["message"].as_str()).unwrap_or("Codex failed");
                out.push(AgentEvent::Error(msg.into()))
            }
            _ => {}
        }
    }

    fn reviews(&self) -> bool {
        true
    }

    /// From `codex debug models`: the models this login can use, and their efforts.
    fn models(&self) -> Vec<ModelOption> {
        let v: Value = serde_json::from_str(&output("codex", &["debug", "models"])).unwrap_or_default();
        v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| str_of(m, "visibility") == "list")
            .map(|m| ModelOption {
                id: str_of(m, "slug").into(),
                label: m["display_name"].as_str().unwrap_or(str_of(m, "slug")).into(),
                efforts: m["supported_reasoning_levels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|l| l["effort"].as_str().map(String::from))
                    .collect(),
                aliases: vec![],
            })
            .collect()
    }
}

/// Escapes an MCP server name for Codex's `-c mcp_servers.<key>.field=...` TOML key path.
fn toml_key(k: &str) -> String {
    if !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        k.to_string()
    } else {
        Value::String(k.to_string()).to_string()
    }
}

/// Emits `-c mcp_servers.<name>.*` overrides so Codex connects via `botctl mcp-bridge` instead of reading secrets.
fn mcp_override_args(mcp_config: Option<&std::path::Path>, botctl: &str) -> Vec<String> {
    let Some(path) = mcp_config else {
        return Vec::new();
    };
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
        return Vec::new();
    };
    let Some(servers) = parsed["mcpServers"].as_object() else {
        return Vec::new();
    };
    let mut names: Vec<&String> = servers.keys().collect();
    names.sort();
    let mut out = Vec::new();
    for name in names {
        let val = &servers[name];
        let tk = toml_key(name);
        if let Some(url) = val["url"].as_str() {
            out.extend([
                "-c".into(),
                format!("mcp_servers.{tk}.command={}", Value::String(botctl.to_string())),
                "-c".into(),
                format!("mcp_servers.{tk}.args=[{}, {}]", Value::String("mcp-bridge".into()), Value::String(url.into())),
                "-c".into(),
                format!("mcp_servers.{tk}.env_vars=[\"BOT_TOKEN\", \"BOT_ID\", \"BOT_API\"]"),
            ]);
        } else if let Some(cmd) = val["command"].as_str() {
            out.extend(["-c".into(), format!("mcp_servers.{tk}.command={}", Value::String(cmd.into()))]);
            if let Some(args) = val["args"].as_array() {
                let items: Vec<String> = args.iter().filter_map(|a| a.as_str()).map(|s| Value::String(s.into()).to_string()).collect();
                out.extend(["-c".into(), format!("mcp_servers.{tk}.args=[{}]", items.join(", "))]);
            }
            out.extend([
                "-c".into(),
                format!("mcp_servers.{tk}.env_vars=[\"BOT_TOKEN\", \"BOT_ID\", \"BOT_API\"]"),
            ]);
        }
    }
    out
}

/// Single-quotes a path for the shell that runs the hook.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// "/bin/bash -lc 'echo hi'" -> "echo hi"
fn unwrap(cmd: &str) -> String {
    let inner = cmd
        .split_once(" -lc '")
        .or_else(|| cmd.split_once(" -c '"))
        .and_then(|(_, rest)| rest.strip_suffix('\''))
        .unwrap_or(cmd);
    short(inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn input(inherit: bool) -> RunInput {
        RunInput {
            prompt: "hi".into(), system: "sys".into(), session_id: None, cwd: "/tmp".into(), model: None, effort: None,
            env: HashMap::new(), state_dir: "/tmp".into(), mcp_config: None, inherit_apps: inherit,
        }
    }

    /// The value after each "-c".
    fn configs(a: &[String]) -> Vec<&str> {
        a.windows(2).filter(|w| w[0] == "-c").map(|w| w[1].as_str()).collect()
    }

    #[test]
    fn apps_are_off_unless_the_user_said_yes() {
        let off = Codex.args(&input(false), &mut vec![]);
        assert!(configs(&off).contains(&"features.apps=false"));
        // The flag never swallows the next option: every "-c" has a key=value after it.
        assert!(configs(&off).iter().all(|c| c.contains('=')));
        assert!(configs(&off).iter().any(|c| c.starts_with("developer_instructions=")));
        let on = Codex.args(&input(true), &mut vec![]);
        assert!(!on.iter().any(|a| a.contains("features.apps")));
        assert!(configs(&on).contains(&"features.hooks=true"), "the approval hook stays on either way");
    }

    #[test]
    fn codex_wires_mcp_bridge_overrides_for_connected_apps() {
        let dir = std::env::temp_dir().join(format!("bot-codex-mcp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mcp = dir.join("mcp.json");
        std::fs::write(
            &mcp,
            r#"{"mcpServers":{"drive-work":{"type":"http","url":"http://127.0.0.1:3000/api/mcp/b1/drive-work"}}}"#,
        )
        .unwrap();
        let mut inp = input(false);
        inp.mcp_config = Some(mcp);
        inp.env.insert("BOTCTL".into(), "/opt/superbot/bin/botctl".into());

        let args = Codex.args(&inp, &mut vec![]);
        let cfgs = configs(&args);
        assert!(cfgs.contains(&"mcp_servers.drive-work.command=\"/opt/superbot/bin/botctl\""));
        assert!(cfgs.contains(&"mcp_servers.drive-work.args=[\"mcp-bridge\", \"http://127.0.0.1:3000/api/mcp/b1/drive-work\"]"));
        assert!(cfgs.contains(&"mcp_servers.drive-work.env_vars=[\"BOT_TOKEN\", \"BOT_ID\", \"BOT_API\"]"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
