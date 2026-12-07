//! Translator between Claude Code's API format (Anthropic Messages) and the "OpenAI-style"
//! chat API that OpenAI, Google Gemini, Groq, xAI, Mistral, Together and many others speak.
//!
//! A Bot's Claude Code always talks Anthropic's format to botd. For an OpenAI-style provider,
//! botd translates the request, calls the provider with the key, and translates the answer
//! (including streamed answers and tool calls) back. Nothing here touches keys.

use bytes::Bytes;
use serde_json::{Value, json};

/// Pulls the plain text out of a content value (string, or list of blocks).
fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .filter_map(|b| match b["type"].as_str() {
                Some("text") => b["text"].as_str().map(String::from),
                Some("image") => Some("[image]".into()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Some providers (Gemini) reject JSON-schema keywords they don't know. Strip them there.
fn clean_schema(v: &mut Value, strict: bool) {
    match v {
        Value::Object(m) => {
            m.remove("$schema");
            if strict {
                for k in ["additionalProperties", "propertyNames", "exclusiveMinimum", "exclusiveMaximum", "$id", "const", "patternProperties"] {
                    m.remove(k);
                }
            }
            for x in m.values_mut() {
                clean_schema(x, strict);
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|x| clean_schema(x, strict)),
        _ => {}
    }
}

/// The model id without Claude Code's "[1m]" suffix or Gemini's "models/" prefix.
pub fn clean_model(m: &str) -> String {
    let m = m.trim();
    let m = m.strip_suffix("[1m]").unwrap_or(m);
    m.strip_prefix("models/").unwrap_or(m).to_string()
}

/// An Anthropic Messages request in, an OpenAI chat request out. `base` is the provider's base URL.
pub fn request(body: &Value, base: &str) -> Result<(Value, bool), String> {
    let stream = body["stream"].as_bool().unwrap_or(false);
    let gemini = base.contains("googleapis.com");
    let mut msgs: Vec<Value> = vec![];
    let sys = text_of(&body["system"]);
    if !sys.trim().is_empty() {
        msgs.push(json!({ "role": "system", "content": sys }));
    }
    for m in body["messages"].as_array().ok_or("Missing messages")? {
        let blocks = match &m["content"] {
            Value::String(s) => vec![json!({ "type": "text", "text": s })],
            Value::Array(a) => a.clone(),
            _ => vec![],
        };
        if m["role"] == "assistant" {
            let text: Vec<&str> = blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
            let calls: Vec<Value> = blocks
                .iter()
                .filter(|b| b["type"] == "tool_use")
                .map(|b| json!({ "id": b["id"], "type": "function", "function": { "name": b["name"], "arguments": b["input"].to_string() } }))
                .collect();
            let mut out = json!({ "role": "assistant", "content": if text.is_empty() { Value::Null } else { json!(text.join("\n")) } });
            if !calls.is_empty() {
                out["tool_calls"] = json!(calls);
            } else if text.is_empty() {
                continue; // nothing to say (thinking only)
            }
            msgs.push(out);
        } else {
            // Tool results come first: they must directly follow the assistant's tool calls.
            for b in blocks.iter().filter(|b| b["type"] == "tool_result") {
                let mut c = text_of(&b["content"]);
                if b["is_error"] == true {
                    c = format!("Error: {c}");
                }
                msgs.push(json!({ "role": "tool", "tool_call_id": b["tool_use_id"], "content": c }));
            }
            let mut parts: Vec<Value> = vec![];
            for b in &blocks {
                match b["type"].as_str() {
                    Some("text") if !b["text"].as_str().unwrap_or("").is_empty() => parts.push(json!({ "type": "text", "text": b["text"] })),
                    Some("image") => {
                        let s = &b["source"];
                        let url = if s["type"] == "base64" {
                            format!("data:{};base64,{}", s["media_type"].as_str().unwrap_or("image/png"), s["data"].as_str().unwrap_or(""))
                        } else {
                            s["url"].as_str().unwrap_or("").to_string()
                        };
                        parts.push(json!({ "type": "image_url", "image_url": { "url": url } }));
                    }
                    _ => {}
                }
            }
            if parts.iter().all(|p| p["type"] == "text") {
                let t: Vec<&str> = parts.iter().filter_map(|p| p["text"].as_str()).collect();
                if !t.is_empty() {
                    msgs.push(json!({ "role": "user", "content": t.join("\n") }));
                }
            } else {
                msgs.push(json!({ "role": "user", "content": parts }));
            }
        }
    }
    let mut out = json!({ "model": clean_model(body["model"].as_str().ok_or("Missing model")?), "messages": msgs, "stream": stream });
    if stream {
        out["stream_options"] = json!({ "include_usage": true });
    }
    if let Some(mut n) = body["max_tokens"].as_u64() {
        // Some providers refuse a bigger output limit than the model has (Claude Code asks for a lot).
        if ["api.groq.com", "api.cerebras.ai", "api.mistral.ai"].iter().any(|h| base.contains(h)) {
            n = n.min(8192);
        }
        out[if base.contains("api.openai.com") { "max_completion_tokens" } else { "max_tokens" }] = json!(n);
    }
    for k in ["temperature", "top_p"] {
        if body[k].is_number() {
            out[k] = body[k].clone();
        }
    }
    if let Some(s) = body["stop_sequences"].as_array().filter(|s| !s.is_empty()) {
        out["stop"] = json!(s.iter().take(4).collect::<Vec<_>>());
    }
    if let Some(tools) = body["tools"].as_array().filter(|t| !t.is_empty()) {
        out["tools"] = json!(
            tools
                .iter()
                .map(|t| {
                    let mut schema = t["input_schema"].clone();
                    if schema.is_null() {
                        schema = json!({ "type": "object", "properties": {} });
                    }
                    clean_schema(&mut schema, gemini);
                    json!({ "type": "function", "function": { "name": t["name"], "description": t["description"].as_str().unwrap_or(""), "parameters": schema } })
                })
                .collect::<Vec<_>>()
        );
        out["tool_choice"] = match body["tool_choice"]["type"].as_str() {
            Some("any") => json!("required"),
            Some("none") => json!("none"),
            Some("tool") => json!({ "type": "function", "function": { "name": body["tool_choice"]["name"] } }),
            _ => json!("auto"),
        };
    }
    Ok((out, stream))
}

fn stop_reason(finish: Option<&str>, had_tools: bool) -> &'static str {
    if finish == Some("length") {
        return "max_tokens";
    }
    if had_tools {
        return "tool_use"; // some providers say "stop" even when they called a tool
    }
    match finish {
        Some("tool_calls") | Some("function_call") => "tool_use",
        _ => "end_turn",
    }
}

/// Token counts in Anthropic's shape from OpenAI's `usage`.
fn usage(u: &Value) -> Value {
    let cached = u["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0);
    let prompt = u["prompt_tokens"].as_u64().unwrap_or(0);
    json!({ "input_tokens": prompt.saturating_sub(cached), "output_tokens": u["completion_tokens"].as_u64().unwrap_or(0), "cache_read_input_tokens": cached, "cache_creation_input_tokens": 0 })
}

fn new_id() -> String {
    format!("call_{}", crate::short_id())
}

/// A whole (not streamed) OpenAI answer in, an Anthropic message out.
pub fn response(r: &Value, model: &str) -> Value {
    let msg = &r["choices"][0]["message"];
    let mut content: Vec<Value> = vec![];
    if let Some(t) = msg["content"].as_str().filter(|t| !t.is_empty()) {
        content.push(json!({ "type": "text", "text": t }));
    }
    let mut tools = false;
    for c in msg["tool_calls"].as_array().cloned().unwrap_or_default() {
        tools = true;
        let input: Value = c["function"]["arguments"].as_str().and_then(|s| serde_json::from_str(s).ok()).unwrap_or_else(|| json!({}));
        content.push(json!({ "type": "tool_use", "id": c["id"].as_str().map(String::from).unwrap_or_else(new_id), "name": c["function"]["name"], "input": input }));
    }
    if content.is_empty() {
        content.push(json!({ "type": "text", "text": "" }));
    }
    json!({ "id": r["id"].as_str().unwrap_or("msg_bridge"), "type": "message", "role": "assistant", "model": model, "content": content,
            "stop_reason": stop_reason(r["choices"][0]["finish_reason"].as_str(), tools), "stop_sequence": null, "usage": usage(&r["usage"]) })
}

/// An upstream error in Anthropic's shape. Never contains `key`.
pub fn error_body(status: u16, upstream: &str, key: &str) -> Value {
    let v: Value = serde_json::from_str(upstream).unwrap_or(Value::Null);
    let first = if v.is_array() { &v[0] } else { &v };
    let mut msg = first["error"]["message"].as_str().or(first["message"].as_str()).map(String::from).unwrap_or_else(|| upstream.chars().take(300).collect());
    if key.len() >= 8 {
        msg = msg.replace(key, "[key]");
    }
    let kind = match status {
        400 | 422 => "invalid_request_error",
        401 => "authentication_error",
        403 => "permission_error",
        404 => "not_found_error",
        429 => "rate_limit_error",
        _ => "api_error",
    };
    json!({ "type": "error", "error": { "type": kind, "message": msg } })
}

fn sse(event: &str, data: Value) -> Bytes {
    Bytes::from(format!("event: {event}\ndata: {data}\n\n"))
}

/// Turns OpenAI's streamed chunks into Anthropic's streamed events, one piece at a time.
pub struct StreamState {
    buf: Vec<u8>,
    model: String,
    started: bool,
    done: bool,
    next: usize,
    /// The block now open: (anthropic index, is a tool call, openai tool index).
    open: Option<(usize, bool, i64)>,
    had_tools: bool,
    emitted: bool,
    finish: Option<String>,
    usage: Value,
}

impl StreamState {
    pub fn new(model: &str) -> Self {
        StreamState { buf: vec![], model: model.into(), started: false, done: false, next: 0, open: None, had_tools: false, emitted: false, finish: None, usage: json!({}) }
    }

    fn start(&mut self, out: &mut Vec<Bytes>) {
        if !self.started {
            self.started = true;
            out.push(sse("message_start", json!({ "type": "message_start", "message": { "id": format!("msg_{}", crate::short_id()), "type": "message", "role": "assistant",
                "model": self.model, "content": [], "stop_reason": null, "stop_sequence": null, "usage": { "input_tokens": 0, "output_tokens": 0 } } })));
        }
    }

    fn close(&mut self, out: &mut Vec<Bytes>) {
        if let Some((i, _, _)) = self.open.take() {
            out.push(sse("content_block_stop", json!({ "type": "content_block_stop", "index": i })));
        }
    }

    /// Feeds raw bytes from the provider; returns the events to send on.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Bytes> {
        self.buf.extend_from_slice(bytes);
        let mut out = vec![];
        while let Some(p) = self.buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=p).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim();
            if let Some(data) = line.strip_prefix("data:") {
                self.data(data.trim(), &mut out);
            }
        }
        out
    }

    fn data(&mut self, data: &str, out: &mut Vec<Bytes>) {
        if self.done {
            return;
        }
        if data == "[DONE]" {
            self.finish(out);
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else { return };
        if v["error"].is_object() {
            self.start(out);
            self.close(out);
            out.push(sse("error", json!({ "type": "error", "error": { "type": "api_error", "message": v["error"]["message"].as_str().unwrap_or("The provider stopped with an error.") } })));
            self.done = true;
            return;
        }
        self.start(out);
        if v["usage"].is_object() {
            self.usage = usage(&v["usage"]);
        }
        let ch = &v["choices"][0];
        if let Some(f) = ch["finish_reason"].as_str() {
            self.finish = Some(f.into());
        }
        let d = &ch["delta"];
        if let Some(t) = d["content"].as_str().filter(|t| !t.is_empty()) {
            if !matches!(self.open, Some((_, false, _))) {
                self.close(out);
                out.push(sse("content_block_start", json!({ "type": "content_block_start", "index": self.next, "content_block": { "type": "text", "text": "" } })));
                self.open = Some((self.next, false, -1));
                self.next += 1;
            }
            self.emitted = true;
            out.push(sse("content_block_delta", json!({ "type": "content_block_delta", "index": self.open.unwrap().0, "delta": { "type": "text_delta", "text": t } })));
        }
        for c in d["tool_calls"].as_array().cloned().unwrap_or_default() {
            let oi = c["index"].as_i64().unwrap_or(0);
            let named = c["function"]["name"].as_str().filter(|n| !n.is_empty());
            let continues = matches!(self.open, Some((_, true, i)) if i == oi) && named.is_none();
            if !continues {
                self.close(out);
                let id = c["id"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(new_id);
                out.push(sse("content_block_start", json!({ "type": "content_block_start", "index": self.next,
                    "content_block": { "type": "tool_use", "id": id, "name": named.unwrap_or(""), "input": {} } })));
                self.open = Some((self.next, true, oi));
                self.next += 1;
                self.had_tools = true;
                self.emitted = true;
            }
            if let (Some(a), Some((i, true, _))) = (c["function"]["arguments"].as_str().filter(|a| !a.is_empty()), self.open) {
                out.push(sse("content_block_delta", json!({ "type": "content_block_delta", "index": i, "delta": { "type": "input_json_delta", "partial_json": a } })));
            }
        }
    }

    /// The provider's stream ended: close everything and say how it stopped.
    pub fn finish(&mut self, out: &mut Vec<Bytes>) {
        if self.done {
            return;
        }
        self.done = true;
        self.start(out);
        if !self.emitted {
            out.push(sse("content_block_start", json!({ "type": "content_block_start", "index": self.next, "content_block": { "type": "text", "text": "" } })));
            self.open = Some((self.next, false, -1));
        }
        self.close(out);
        let mut u = self.usage.clone();
        if u.get("output_tokens").is_none() {
            u = json!({ "input_tokens": 0, "output_tokens": 0 });
        }
        out.push(sse("message_delta", json!({ "type": "message_delta", "delta": { "stop_reason": stop_reason(self.finish.as_deref(), self.had_tools), "stop_sequence": null }, "usage": u })));
        out.push(sse("message_stop", json!({ "type": "message_stop" })));
    }

    /// The connection broke part way: say so, so Claude Code doesn't act on half an answer.
    pub fn abort(&mut self, msg: &str) -> Vec<Bytes> {
        let mut out = vec![];
        if self.done {
            return out;
        }
        self.start(&mut out);
        self.close(&mut out);
        self.done = true;
        out.push(sse("error", json!({ "type": "error", "error": { "type": "api_error", "message": msg } })));
        out
    }

    /// Called when the byte stream ends (with or without "[DONE]").
    pub fn end(&mut self) -> Vec<Bytes> {
        let mut out = vec![];
        if !self.buf.is_empty() {
            let mut rest = std::mem::take(&mut self.buf);
            rest.push(b'\n');
            out.extend(self.feed(&rest));
        }
        self.finish(&mut out);
        out
    }
}

/// A rough token count for Claude Code's "count tokens" call (about 4 characters per token).
pub fn estimate_tokens(body: &Value) -> u64 {
    let n = body["system"].to_string().len() + body["messages"].to_string().len() + body["tools"].to_string().len();
    (n as u64 / 4).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(chunks: &[&str]) -> Vec<Value> {
        let mut s = StreamState::new("m");
        let mut raw = vec![];
        for c in chunks {
            raw.extend(s.feed(c.as_bytes()));
        }
        raw.extend(s.end());
        raw.iter()
            .map(|b| {
                let t = String::from_utf8_lossy(b);
                serde_json::from_str(t.split("data: ").nth(1).unwrap().trim()).unwrap()
            })
            .collect()
    }

    #[test]
    fn request_maps_system_tools_and_results() {
        let body = json!({ "model": "gpt-x[1m]", "max_tokens": 100, "stream": true, "system": [{ "type": "text", "text": "Be brief." }],
            "tools": [{ "name": "ls", "description": "list", "input_schema": { "$schema": "x", "type": "object", "additionalProperties": false, "properties": {} } }],
            "messages": [
              { "role": "user", "content": "hi" },
              { "role": "assistant", "content": [{ "type": "thinking", "thinking": "..." }, { "type": "text", "text": "ok" }, { "type": "tool_use", "id": "t1", "name": "ls", "input": { "p": 1 } }] },
              { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": [{ "type": "text", "text": "a b" }] }, { "type": "text", "text": "go" }] } ] });
        let (o, stream) = request(&body, "https://api.openai.com/v1").unwrap();
        assert!(stream);
        assert_eq!(o["model"], "gpt-x");
        assert_eq!(o["max_completion_tokens"], 100);
        let m = o["messages"].as_array().unwrap();
        assert_eq!(m[0]["role"], "system");
        assert_eq!(m[2]["tool_calls"][0]["function"]["arguments"], "{\"p\":1}");
        assert_eq!(m[3]["role"], "tool");
        assert_eq!(m[3]["content"], "a b");
        assert_eq!(m[4]["content"], "go");
        assert!(o["tools"][0]["function"]["parameters"].get("$schema").is_none());
        assert!(o["tools"][0]["function"]["parameters"].get("additionalProperties").is_some()); // only stripped for Gemini
        let (g, _) = request(&body, "https://generativelanguage.googleapis.com/v1beta/openai").unwrap();
        assert!(g["tools"][0]["function"]["parameters"].get("additionalProperties").is_none());
        assert_eq!(g["max_tokens"], 100);
    }

    #[test]
    fn whole_answer_with_tool_call() {
        let r = json!({ "id": "x", "choices": [{ "message": { "content": "hello", "tool_calls": [{ "id": "c1", "function": { "name": "ls", "arguments": "{\"a\":2}" } }] }, "finish_reason": "stop" }],
            "usage": { "prompt_tokens": 10, "completion_tokens": 3, "prompt_tokens_details": { "cached_tokens": 4 } } });
        let a = response(&r, "m");
        assert_eq!(a["content"][1]["input"]["a"], 2);
        assert_eq!(a["stop_reason"], "tool_use");
        assert_eq!(a["usage"]["input_tokens"], 6);
        assert_eq!(a["usage"]["cache_read_input_tokens"], 4);
    }

    #[test]
    fn streams_text_then_tool() {
        let ev = events(&[
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n",
            "\ndata: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"ls\",\"arguments\":\"{\\\"a\\\"\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\":1}\"}}]},\"finish_reason\":\"tool_calls\"}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":2}}\n\ndata: [DONE]\n\n",
        ]);
        let kinds: Vec<&str> = ev.iter().map(|e| e["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["message_start", "content_block_start", "content_block_delta", "content_block_delta", "content_block_stop",
            "content_block_start", "content_block_delta", "content_block_delta", "content_block_stop", "message_delta", "message_stop"]);
        assert_eq!(ev[5]["content_block"]["name"], "ls");
        assert_eq!(ev[7]["delta"]["partial_json"], ":1}");
        assert_eq!(ev[9]["delta"]["stop_reason"], "tool_use");
        assert_eq!(ev[9]["usage"]["output_tokens"], 2);
    }

    #[test]
    fn a_dropped_stream_is_an_error_not_a_finish() {
        let mut s = StreamState::new("m");
        s.feed(b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c\",\"function\":{\"name\":\"ls\",\"arguments\":\"{\\\"a\"}}]}}]}\n\n");
        let out: String = s.abort("dropped").iter().map(|b| String::from_utf8_lossy(b).to_string()).collect();
        assert!(out.contains("event: error") && !out.contains("message_stop"), "{out}");
        assert!(s.end().is_empty());
        assert_eq!(stop_reason(Some("length"), true), "max_tokens");
    }

    #[test]
    fn empty_stream_still_ends_cleanly() {
        let ev = events(&["data: [DONE]\n\n"]);
        let kinds: Vec<&str> = ev.iter().map(|e| e["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["message_start", "content_block_start", "content_block_stop", "message_delta", "message_stop"]);
    }

    #[test]
    fn errors_never_carry_the_key() {
        let e = error_body(401, "{\"error\":{\"message\":\"Bad key sk-1234567890\"}}", "sk-1234567890");
        assert_eq!(e["error"]["type"], "authentication_error");
        assert!(!e.to_string().contains("sk-1234567890"));
    }
}
