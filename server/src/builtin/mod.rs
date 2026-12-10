//! Built-in apps: small MCP servers that live inside botd, for things the user connects with their
//! own key or sign-in (web search, email and calendar, voice and media services).
//!
//! A built-in app is a normal plugin in `plugins.json` whose address is `builtin:<id>`. Bots reach it
//! through the same `/api/mcp/<bot>/<id>` forwarder as every other app, so the access levels (Off,
//! Read, Draft, Change), the approval cards and the Activity log all work the same. The difference:
//! botd answers the MCP calls itself and never forwards them, and the user's keys stay in
//! `plugins.secrets` (encrypted), never in a Bot's reach.
//!
//! Adding a built-in app: make a module here with `tools()`, `ready()` and `call()`, add it to the
//! three `match`es below, and add a catalog entry (`plugins::catalog`) with url `builtin:<id>`.
//!
//! Tool levels: a tool the Bot may use freely is `Level::Read`. A tool that changes something outside
//! (sends, creates, spends money) is `Level::Change`, so it asks. Tools that cost money also set
//! `paid`, which makes every call ask with its price, and no "stop asking" rule can skip it.

use crate::plugins::{Level, Plugin, Plugins};
use crate::runner::App;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

pub mod media;
pub mod media_prices;
pub mod outlook;
pub mod search;

pub const SCHEME: &str = "builtin:";

/// One tool a built-in app offers.
pub struct Tool {
    pub name: &'static str,
    pub description: String,
    /// JSON Schema of the arguments.
    pub schema: Value,
    pub level: Level,
    /// Costs money on every call: always asks first, showing the price.
    pub paid: bool,
}

/// What a tool call gives back to the Bot: plain text, or an error text the Bot may read.
pub type CallResult = Result<String, String>;

pub fn is_builtin(p: &Plugin) -> bool {
    p.url.starts_with(SCHEME)
}

/// The built-in app a plugin id belongs to: "outlook-work" (a labelled second account, Pro) is Outlook.
fn family(id: &str) -> &str {
    if id == "outlook" || id.starts_with("outlook-") { "outlook" } else { id }
}

pub fn tools(id: &str) -> Vec<Tool> {
    match family(id) {
        "websearch" => search::tools(),
        "media" => media::tools(),
        "outlook" => outlook::tools(),
        _ => vec![],
    }
}

/// What a tool needs. Unknown tools need Change (the strictest).
pub fn level_of(id: &str, tool: &str) -> Level {
    tools(id).iter().find(|t| t.name == tool).map_or(Level::Change, |t| t.level)
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// A plain human name for what a paid tool makes, with its article.
fn human_what(tool: &str) -> String {
    match tool {
        "speak" => "a voice recording".into(),
        "make_music" => "music".into(),
        "make_image" => "an image".into(),
        "make_video" => "a video".into(),
        other => other.replace('_', " "),
    }
}

pub fn is_paid(id: &str, tool: &str) -> bool {
    tools(id).iter().any(|t| t.name == tool && t.paid)
}

/// True when the app has what it needs (a saved key, or a sign-in) and may be handed to Bots.
pub fn ready(plugins: &Plugins, id: &str) -> bool {
    match family(id) {
        "websearch" => search::ready(plugins),
        "media" => media::ready(plugins),
        // Outlook signs in with OAuth through the normal plugin sign-in, so the generic check applies.
        "outlook" => true,
        _ => false,
    }
}

/// A tool is offered to Bots only when what it needs is there (for media: a key for a service that can do it).
fn listed(app: &App, id: &str, tool: &str) -> bool {
    match id {
        "media" => media::listed(&app.plugins, tool),
        _ => true,
    }
}

async fn call(app: &App, bot: &crate::db::Bot, id: &str, tool: &str, args: &Value) -> CallResult {
    match family(id) {
        "websearch" => search::call(app, bot, tool, args).await,
        "media" => media::call(app, bot, tool, args).await,
        "outlook" => outlook::call(app, bot, id, tool, args).await,
        _ => Err("Unknown app".into()),
    }
}

/// The rate and shape of the answer: JSON-RPC over plain HTTP (one JSON answer, no stream).
pub async fn handle(app: &App, bot: &crate::db::Bot, plugin: &Plugin, body: &[u8]) -> Response {
    let Ok(v) = serde_json::from_slice::<Value>(body) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "Not JSON" }))).into_response();
    };
    let id = plugin.id.as_str();
    let batch = v.is_array();
    let items: Vec<Value> = match v {
        Value::Array(a) => a,
        one => vec![one],
    };
    let mut out = vec![];
    for m in items {
        // A notification (no id) gets no answer.
        let Some(rid) = m.get("id").cloned() else { continue };
        let result = match m["method"].as_str().unwrap_or("") {
            "initialize" => Ok(json!({
                "protocolVersion": m["params"]["protocolVersion"].as_str().unwrap_or("2025-03-26"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": plugin.name, "version": "1" },
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools(id).iter().filter(|t| listed(app, id, t.name)).map(|t| json!({ "name": t.name, "description": t.description, "inputSchema": t.schema })).collect::<Vec<_>>() })),
            "tools/call" => {
                let name = m["params"]["name"].as_str().unwrap_or("");
                if !tools(id).iter().any(|t| t.name == name) || !listed(app, id, name) {
                    Err((-32602, format!("No tool named {name}")))
                } else {
                    let args = m["params"]["arguments"].clone();
                    Ok(match call(app, bot, id, name, &args).await {
                        Ok(text) => json!({ "content": [{ "type": "text", "text": text }] }),
                        Err(e) => json!({ "isError": true, "content": [{ "type": "text", "text": e }] }),
                    })
                }
            }
            other => Err((-32601, format!("Unknown method {other}"))),
        };
        out.push(match result {
            Ok(r) => json!({ "jsonrpc": "2.0", "id": rid, "result": r }),
            Err((code, message)) => json!({ "jsonrpc": "2.0", "id": rid, "error": { "code": code, "message": message } }),
        });
    }
    if out.is_empty() {
        return StatusCode::ACCEPTED.into_response();
    }
    Json(if batch { Value::Array(out) } else { out.remove(0) }).into_response()
}

/// A short fingerprint of a call's arguments (null and missing count as an empty object; object keys are sorted).
pub fn args_hash(args: &Value) -> String {
    use sha2::{Digest, Sha256};
    let v = if args.is_null() { json!({}) } else { args.clone() };
    let bytes = serde_json::to_vec(&v).unwrap_or_default();
    Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// For the forwarder: the tools/call items in a body that are paid built-in tools, with their arguments.
pub fn paid_calls(plugin_id: &str, body: &[u8]) -> Vec<(String, Value)> {
    let Ok(v) = serde_json::from_slice::<Value>(body) else { return vec![] };
    let items = match v {
        Value::Array(a) => a,
        one => vec![one],
    };
    items
        .iter()
        .filter(|m| m["method"] == "tools/call")
        .filter_map(|m| {
            let name = m["params"]["name"].as_str()?;
            is_paid(plugin_id, name).then(|| (name.to_string(), m["params"]["arguments"].clone()))
        })
        .collect()
}

/// A paid tool: always a plain Approve / Deny card that shows the price. No rule, "stop asking" or
/// batch OK can allow it. None = not a paid built-in tool: the approval rules decide.
/// `price` is the plain-words price of this exact call, e.g. "about $0.30 (1,200 characters)".
#[cfg(test)]
pub async fn paid_gate(app: &App, bot: &crate::db::Bot, tool: &str, input: &Value) -> Option<Value> {
    paid_gate_mode(app, bot, tool, input, false).await
}

pub async fn paid_gate_mode(app: &App, bot: &crate::db::Bot, tool: &str, input: &Value, full_auto: bool) -> Option<Value> {
    let (id, name) = crate::plugins::split_tool(tool)?;
    let plugin = app.plugins.get_for_tool(id).filter(is_builtin)?;
    if !is_paid(&plugin.id, name) {
        return None;
    }
    // A call that can't be made, or would pass the day's limit, is refused without asking.
    if plugin.id == "media" {
        if let Some(no) = media::refuse(app, name, input) {
            crate::features::activity::log(app, Some(&bot.id), "denied", &format!("Not asked ({}): {name}", plugin.name), None, None);
            return Some(json!({ "decision": "deny", "reason": no }));
        }
    }
    if full_auto {
        let what = human_what(name);
        app.paid_grants.lock().unwrap().insert((bot.id.clone(), crate::plugins::grant_key(&plugin.id, name)), (std::time::Instant::now(), args_hash(input)));
        crate::features::activity::log(app, Some(&bot.id), "allowed", &format!("Full Auto: {}", capital(&what)), Some("Full Auto mode"), None);
        return Some(json!({ "decision": "allow", "reason": "Allowed (Full Auto mode)." }));
    }
    let (price, list) = match plugin.id.as_str() {
        "media" => media::price(&app.plugins, name, input),
        _ => None,
    }
    .unwrap_or_else(|| ("not known".into(), String::new()));
    let what = format!("{}, {price}", capital(&human_what(name)));
    let title = format!("{} wants to make {}. Price: {price}.", bot.name, human_what(name));
    let extra = json!({ "rule": "Built-in: paid generations always ask", "kind": "connector_write", "target": tool, "title": title });
    let list_line = if list.is_empty() { String::new() } else { format!("\nPrice list: {list}.") };
    let detail = format!("This uses your own {} account and is charged to it.\nPrice: {price}.{list_line}\nWhat it is sent:\n{}", plugin.name, crate::features::rules::sends_full(input, 2000));
    let rule = "Built-in: paid generations always ask";
    crate::features::activity::log(app, Some(&bot.id), "approval_asked", &format!("Asked: {what}"), Some(rule), None);
    match app.approve(bot, &what, &detail, extra, std::time::Duration::from_secs(10 * 60)).await {
        Some(p) if p == "Approve" => {
            app.paid_grants.lock().unwrap().insert((bot.id.clone(), crate::plugins::grant_key(&plugin.id, name)), (std::time::Instant::now(), args_hash(input)));
            crate::features::activity::log(app, Some(&bot.id), "approved", &format!("You approved: {what}"), Some(rule), None);
            Some(json!({ "decision": "allow", "reason": "Allowed by your OK." }))
        }
        answer => {
            let how = if answer.is_some() { "You denied" } else { "Expired, not done" };
            crate::features::activity::log(app, Some(&bot.id), "denied", &format!("{how}: {what}"), None, None);
            Some(json!({ "decision": "deny", "reason": "The user didn't approve this, so nothing was made or charged. Don't try another way; tell them in one line what you wanted to make." }))
        }
    }
}
