//! Claude Code CLI: `claude -p --output-format stream-json`.
//! Resumes with `--resume <session id>`. The system prompt is applied fresh every run.

use super::{describe, new_uuid, str_of, Adapter, AgentEvent, ModelOption, RunInput, Usage};
use serde_json::Value;

#[derive(Default)]
pub struct Claude {
    id: String,
    saw_turn: bool,
}

impl Claude {
    fn base_args(&mut self, input: &RunInput) -> Vec<String> {
        self.id = input.session_id.clone().unwrap_or_else(new_uuid);
        let mut a: Vec<String> = [
            "-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages",
            "--dangerously-skip-permissions", "--append-system-prompt", &input.system,
        ]
        .map(String::from)
        .into();
        // Approvals: every tool call goes through `botctl review` first. It waits up to
        // 30 minutes for the user, so the hook's timeout is a little longer.
        let botctl = input.env.get("BOTCTL").cloned().unwrap_or_else(|| "botctl".into());
        let hooks = serde_json::json!({ "hooks": { "PreToolUse": [{ "matcher": "*", "hooks": [
            { "type": "command", "command": format!("{} review", sh_quote(&botctl)), "timeout": 1860 }
        ]}]}});
        a.extend(["--settings".into(), hooks.to_string()]);
        // A team member's run never loads user-level settings (a file planted in its kept config folder). The review hook above comes
        // from `--settings`, which is always loaded.
        if input.env.contains_key("BOT_SEAT_RUN") {
            a.extend(["--setting-sources".into(), "project,local".into()]);
        }
        // Plugins: only the ones botd gives this Bot, never stray MCP configs on the computer.
        // Apps inherited from the Claude plan (`input.inherit_apps`): the flag stays either way. Whether it
        // also blocks claude.ai connectors is NOT proven, and nothing proves that dropping it loads no other
        // stray config, so the switch does not change this line. See features/inherit.rs (extra_env).
        a.push("--strict-mcp-config".into());
        if let Some(p) = &input.mcp_config {
            a.extend(["--mcp-config".into(), p.display().to_string()]);
        }
        a.extend([if input.session_id.is_some() { "--resume" } else { "--session-id" }.into(), self.id.clone()]);
        if let Some(m) = &input.model {
            a.extend(["--model".into(), m.clone()]);
        }
        if let Some(e) = &input.effort {
            a.extend(["--effort".into(), e.clone()]);
        }
        a
    }
}

impl Adapter for Claude {
    fn bin(&self) -> &'static str {
        "claude"
    }

    fn args(&mut self, input: &RunInput, _out: &mut Vec<AgentEvent>) -> Vec<String> {
        let mut a = self.base_args(input);
        a.extend(["--".into(), input.prompt.clone()]);
        a
    }

    fn persistent_args(&mut self, input: &RunInput, _out: &mut Vec<AgentEvent>) -> Option<Vec<String>> {
        let mut a = self.base_args(input);
        a.extend(["--input-format".into(), "stream-json".into(), "--replay-user-messages".into()]);
        Some(a)
    }

    fn stdin_turn(&self, prompt: &str, turn_id: &str) -> Option<String> {
        Some(serde_json::json!({ "type": "user", "uuid": turn_id, "message": { "role": "user", "content": prompt } }).to_string())
    }

    fn supports_turn_replay(&self) -> bool {
        true
    }

    fn is_turn_start(&self, e: &Value, turn_id: &str) -> bool {
        str_of(e, "type") == "user" && str_of(e, "uuid") == turn_id
    }

    fn is_turn_done(&self, e: &Value) -> bool {
        str_of(e, "type") == "result"
    }

    fn on_event(&mut self, e: &Value, out: &mut Vec<AgentEvent>) {
        match str_of(e, "type") {
            "stream_event" => {
                let ev = &e["event"];
                if str_of(ev, "type") == "content_block_delta" && str_of(&ev["delta"], "type") == "text_delta" {
                    out.push(AgentEvent::TextDelta(str_of(&ev["delta"], "text").into()));
                }
            }
            "assistant" => {
                // Save the session only once it really exists.
                if !self.saw_turn {
                    self.saw_turn = true;
                    out.push(AgentEvent::Session(self.id.clone()));
                }
                for c in e["message"]["content"].as_array().into_iter().flatten() {
                    match str_of(c, "type") {
                        "text" if !str_of(c, "text").trim().is_empty() => out.push(AgentEvent::Text(str_of(c, "text").into())),
                        "tool_use" => out.push(AgentEvent::Tool { name: str_of(c, "name").into(), detail: describe(&c["input"]) }),
                        _ => {}
                    }
                }
            }
            // How the run is billed: "none" means an account sign-in (a subscription), anything else names an API key.
            "system" if str_of(e, "subtype") == "init" && e.get("apiKeySource").is_some() => {
                out.push(AgentEvent::Info { kind: "billing", value: serde_json::json!({ "source": e["apiKeySource"] }) });
            }
            // The account's 5-hour and weekly limits (not a documented format: `features::limits` reads it defensively).
            "rate_limit_event" if e["rate_limit_info"].is_object() => {
                out.push(AgentEvent::Info { kind: "limits", value: e["rate_limit_info"].clone() });
            }
            "result" => {
                if let Some(u) = parse_usage(e) {
                    out.push(AgentEvent::Usage(u));
                }
                if e["is_error"].as_bool() == Some(true) {
                    let msg = e["result"].as_str().unwrap_or("Claude Code failed");
                    out.push(AgentEvent::Error(msg.into()));
                }
            }
            _ => {}
        }
    }

    fn reviews(&self) -> bool {
        true
    }

    /// Claude Code has no command to list models, so this is the current lineup.
    /// Update it when Anthropic ships new models.
    fn models(&self) -> Vec<ModelOption> {
        let efforts: Vec<String> = ["low", "medium", "high", "xhigh", "max"].map(String::from).into();
        [
            ("claude-fable-5-2", "Fable 5.2", "fable"),
            ("claude-opus-5-5", "Opus 5.5", "opus"),
            ("claude-sonnet-5-5", "Sonnet 5.5", "sonnet"),
            ("claude-haiku-5-5", "Haiku 5.5", "haiku"),
        ]
        .map(|(id, label, alias)| ModelOption { id: id.into(), label: label.into(), efforts: efforts.clone(), aliases: vec![alias.into()] })
        .into()
    }
}

/// Tokens and cost from Claude Code's final `result` line. Cache tokens count as input.
/// None when the line reports neither tokens nor cost.
fn parse_usage(e: &Value) -> Option<Usage> {
    let u = &e["usage"];
    let n = |k: &str| u[k].as_u64().unwrap_or(0);
    let input_tokens = n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens");
    let output_tokens = n("output_tokens");
    let cost_usd = e["total_cost_usd"].as_f64().filter(|c| c.is_finite() && *c >= 0.0);
    if input_tokens == 0 && output_tokens == 0 && cost_usd.is_none() {
        return None;
    }
    let model = e["modelUsage"].as_object().and_then(|m| m.keys().next().cloned());
    Some(Usage { input_tokens, output_tokens, cost_usd, model, cache_read_tokens: n("cache_read_input_tokens"), cache_write_tokens: n("cache_creation_input_tokens"), provider: None })
}

/// Single-quotes a path for the shell that runs the hook.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines as Claude Code 2.1.326 wrote them on an account sign-in (Nov 17 2026), trimmed.
    #[test]
    fn billing_and_limits_are_passed_on() {
        let mut c = Claude::default();
        let mut out = vec![];
        let init: Value = serde_json::from_str(r#"{"type":"system","subtype":"init","apiKeySource":"none","model":"claude-haiku-5-5"}"#).unwrap();
        let rl: Value = serde_json::from_str(r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","resetsAt":1794910200,"rateLimitType":"five_hour","isUsingOverage":false,"unifiedWindows":{"five_hour":{"utilization":0.33,"resetsAt":1794910200,"status":"allowed"},"seven_day":{"utilization":0.7,"resetsAt":1794985200,"status":"allowed"}}}}"#).unwrap();
        c.on_event(&init, &mut out);
        c.on_event(&rl, &mut out);
        match &out[..] {
            [AgentEvent::Info { kind: "billing", value: b }, AgentEvent::Info { kind: "limits", value: l }] => {
                assert_eq!(b["source"], "none");
                assert_eq!(l["unifiedWindows"]["seven_day"]["utilization"], 0.7);
            }
            _ => panic!("unexpected events"),
        }
        // A system line that is not init, or a rate-limit line without its object, says nothing.
        c.on_event(&serde_json::json!({ "type": "system", "subtype": "status" }), &mut out);
        c.on_event(&serde_json::json!({ "type": "rate_limit_event" }), &mut out);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn strict_mcp_config_stays_with_the_switch_off_or_on() {
        let input = |on: bool| RunInput {
            prompt: "hi".into(), system: "sys".into(), session_id: None, cwd: "/tmp".into(), model: None, effort: None,
            env: std::collections::HashMap::new(), state_dir: "/tmp".into(), mcp_config: Some("/tmp/mcp.json".into()), inherit_apps: on,
        };
        for on in [false, true] {
            let a = Claude::default().args(&input(on), &mut vec![]);
            assert!(a.contains(&"--strict-mcp-config".to_string()));
            let i = a.iter().position(|x| x == "--mcp-config").expect("our own plugins still use --mcp-config");
            assert_eq!(a[i + 1], "/tmp/mcp.json");
        }
    }

    #[test]
    fn parses_result_usage() {
        let line = r#"{"type":"result","subtype":"success","is_error":false,"result":"ok","total_cost_usd":0.0412,"usage":{"input_tokens":120,"cache_creation_input_tokens":1000,"cache_read_input_tokens":5000,"output_tokens":30},"modelUsage":{"claude-sonnet-5-5":{"inputTokens":120}}}"#;
        let e: Value = serde_json::from_str(line).unwrap();
        let mut out = Vec::new();
        Claude::default().on_event(&e, &mut out);
        assert_eq!(out.len(), 1);
        let AgentEvent::Usage(u) = &out[0] else { panic!("expected usage") };
        assert_eq!(*u, Usage { input_tokens: 6120, output_tokens: 30, cost_usd: Some(0.0412), model: Some("claude-sonnet-5-5".into()), cache_read_tokens: 5000, cache_write_tokens: 1000, provider: None });
    }

    #[test]
    fn fake_harness_line_and_no_cost() {
        let e: Value = serde_json::from_str(r#"{"type":"result","total_cost_usd":0.0012,"usage":{"input_tokens":120,"output_tokens":30}}"#).unwrap();
        let u = parse_usage(&e).unwrap();
        assert_eq!((u.input_tokens, u.output_tokens, u.cost_usd), (120, 30, Some(0.0012)));
        let plan: Value = serde_json::from_str(r#"{"type":"result","usage":{"input_tokens":10,"output_tokens":2}}"#).unwrap();
        assert_eq!(parse_usage(&plan).unwrap().cost_usd, None);
        assert!(parse_usage(&serde_json::json!({"type":"result"})).is_none());
    }

    #[test]
    fn error_result_still_reports_error() {
        let e: Value = serde_json::from_str(r#"{"type":"result","is_error":true,"result":"boom"}"#).unwrap();
        let mut out = Vec::new();
        Claude::default().on_event(&e, &mut out);
        assert!(matches!(out.as_slice(), [AgentEvent::Error(m)] if m == "boom"));
    }

    #[test]
    fn persistent_args_and_stdin_turn() {
        let input = RunInput {
            prompt: "ignored".into(), system: "sys".into(), session_id: None, cwd: "/tmp".into(),
            model: Some("claude-sonnet-5-5".into()), effort: Some("low".into()),
            env: std::collections::HashMap::new(), state_dir: "/tmp".into(), mcp_config: None, inherit_apps: false,
        };
        let mut c = Claude::default();
        let args = c.persistent_args(&input, &mut vec![]).unwrap();
        let i = args.iter().position(|x| x == "--input-format").unwrap();
        assert_eq!(args[i + 1], "stream-json");
        assert!(args.contains(&"--replay-user-messages".to_string()));
        let e = args.iter().position(|x| x == "--effort").unwrap();
        assert_eq!(args[e + 1], "low");
        assert!(!args.contains(&"--".to_string()));
        assert!(c.supports_turn_replay());
        let line: Value = serde_json::from_str(&c.stdin_turn("hello there", "turn-uuid-1").unwrap()).unwrap();
        assert_eq!(line["type"], "user");
        assert_eq!(line["uuid"], "turn-uuid-1");
        assert_eq!(line["message"]["content"], "hello there");
        assert!(c.is_turn_start(&serde_json::json!({"type":"user","uuid":"turn-uuid-1"}), "turn-uuid-1"));
        assert!(!c.is_turn_start(&serde_json::json!({"type":"user","uuid":"other"}), "turn-uuid-1"));
        assert!(c.is_turn_done(&serde_json::json!({"type":"result"})));
        assert!(!c.is_turn_done(&serde_json::json!({"type":"assistant"})));
    }
}
