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
}
