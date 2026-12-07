//! One central wall for team seats: while a Bot's current task is a seat run, a request that carries the Bots' token
//! may reach only the few `/api` routes a seat conversation really needs. Everything else answers 403 with the code
//! `seat_run_blocked`. Deny by default: a new route is closed to a seat run until someone adds it to `ALLOW` on purpose.
//!
//! Who is calling? Each seat run gets its own random token (`runner.rs`, in the run's environment as `BOT_TOKEN`, so `botctl`
//! and the harness send it). The token works only while that run goes and names that run's Bot. A call with it may reach only
//! `ALLOW`, and every Bot id it names (header, path, query, body `from`) must be that Bot. A call with a Bot's own token
//! (owner runs) names that Bot, and is refused entirely if that Bot, or any Bot it names, is in a seat run; a name that is not a Bot
//! counts as no name. Only the dev token (tests) names nobody, and a call that names no Bot while a seat run is going gets the seat rules. Seat runs share one Linux user (plan 2.12), so this
//! raises the bar from "one environment variable" to tricks on the operating system; it does not remove it.
//!
//! This is not about the seat's own pages (`/seat/...`) or the owner's routes (they refuse a Bot token on their own).

use crate::runner::App;
use super::Caller;
use super::files::percent_decode;
use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{header, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::sync::Arc;

/// The only routes a seat run may call with the Bots' token. Paths are after `/api`. `{x}` is one segment, `{*}` is the rest.
pub const ALLOW: &[(&str, &str)] = &[
    // The harness hook that checks each tool call; it raises the cards the owner answers.
    ("POST", "/review"),
    // Ask the owner to take over the screen or answer something; the card is marked "asked by" the seat.
    ("POST", "/handoff"),
    // A draft for the owner to approve (it is a card; the Bot never sends it).
    ("POST", "/draft"),
    ("POST", "/draft-sent"),
    // Publishing a page for the seat to see (the owner's review card follows).
    ("POST", "/artifact/publish"),
    // The Bot's own model route and its own connected tools (what the owner shared with this Bot, nothing else).
    ("*", "/llm/{x}/{*}"),
    ("*", "/mcp/{x}/{x}"),
];

fn matches(pattern: &str, path: &str) -> bool {
    let (p, s): (Vec<&str>, Vec<&str>) = (pattern.split('/').collect(), path.split('/').collect());
    for (i, seg) in p.iter().enumerate() {
        if *seg == "{*}" {
            return s.len() > i;
        }
        match s.get(i) {
            Some(x) if *seg == "{x}" => {
                if x.is_empty() {
                    return false;
                }
            }
            Some(x) if x == seg => {}
            _ => return false,
        }
    }
    p.len() == s.len()
}

/// True when `method path` (path after `/api`) is on the allowlist.
pub fn allowed(method: &Method, path: &str) -> bool {
    ALLOW.iter().any(|(m, p)| (*m == "*" || *m == method.as_str()) && matches(p, path))
}

/// Set by the login layer when the bearer is a seat run's own token: the Bot that run belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct SeatRun(pub String);

/// Set by the login layer when the bearer is a Bot's own token: the Bot that token belongs to. It counts as the name of the call.
#[derive(Clone, Debug, PartialEq)]
pub struct OwnBot(pub String);

const MAX_BODY: usize = 16 * 1024 * 1024;

fn blocked() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({ "error": "This is not available in a team member's conversation.", "code": "seat_run_blocked" })),
    )
        .into_response()
}

/// The Bot ids a request names, apart from its body: the header, the query's `from`, and path segments that are Bot ids.
pub(crate) fn claims_of(app: &App, req: &Request) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    // A name that is not a Bot counts as no name.
    let mut add = |id: &str| {
        let id = percent_decode(id);
        if app.db.bot(&id).is_some() && !out.iter().any(|x| *x == id) {
            out.push(id);
        }
    };
    if let Some(h) = req.headers().get("x-bot-id").and_then(|v| v.to_str().ok()) {
        add(h.trim());
    }
    if let Some(q) = req.uri().query() {
        for kv in q.split('&') {
            if let Some((k, v)) = kv.split_once('=')
                && matches!(k, "from" | "bot" | "bot_id")
            {
                add(v);
            }
        }
    }
    for seg in req.uri().path().split('/') {
        // Decoded first: axum decodes a path segment before the handler sees it, so `%62ot` names the Bot `bot`.
        let seg = percent_decode(seg);
        if !seg.is_empty() {
            add(&seg);
        }
    }
    out
}

pub async fn gate(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let Some(rest) = path.strip_prefix("/api").filter(|r| r.starts_with('/')) else { return next.run(req).await };
    let run = req.extensions().get::<SeatRun>().map(|r| r.0.clone());
    let own = req.extensions().get::<OwnBot>().map(|r| r.0.clone());
    if req.extensions().get::<Caller>() != Some(&Caller::Bot) || (run.is_none() && !app.any_seat_run()) {
        return next.run(req).await;
    }
    let (parts, body) = req.into_parts();
    let mut body = Some(body);
    // The JSON body's `from` names the Bot too. The model and app routes carry large bodies and name the Bot in the path: not read.
    let is_json = parts.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|t| t.to_ascii_lowercase().contains("json"));
    let big = rest.starts_with("/llm/") || rest.starts_with("/mcp/");
    // A seat run's own token: every non-GET body is read, whatever its content type (the extractors are lenient about it).
    let read_body = run.is_some() || is_json;
    let (bytes, body_from) = if parts.method != Method::GET && parts.method != Method::HEAD && read_body && !big {
        match to_bytes(body.take().unwrap_or_default(), MAX_BODY).await {
            Ok(b) => {
                let from = serde_json::from_slice::<Value>(&b).ok().and_then(|v| v["from"].as_str().map(str::to_string));
                (Some(b), from)
            }
            Err(_) => return (StatusCode::PAYLOAD_TOO_LARGE, Json(json!({ "error": "That is too large." }))).into_response(),
        }
    } else {
        (None, None)
    };
    let probe = Request::from_parts(parts.clone(), Body::empty());
    let mut ids = claims_of(&app, &probe);
    if let Some(f) = body_from.as_deref().map(percent_decode).filter(|f| app.db.bot(f).is_some())
        && !ids.contains(&f)
    {
        ids.push(f);
    }
    let refused = match &run {
        // A seat run's own token: the allowlist, and nobody but its own Bot named.
        Some(bot) => !allowed(&parts.method, rest) || ids.iter().any(|i| i != bot),
        // A Bot's own token: not for a Bot that is in a seat run (the token's Bot counts as named). A call with the dev token names
        // nobody unless it says so, and then gets the seat rules.
        None => {
            own.iter().chain(ids.iter()).any(|i| crate::features::seats::in_seat_run(&app, i)) || (own.is_none() && ids.is_empty() && !allowed(&parts.method, rest))
        }
    };
    if refused {
        return blocked();
    }
    let body = match (bytes, body) {
        (Some(b), _) => Body::from(b),
        (None, b) => b.unwrap_or_default(),
    };
    next.run(Request::from_parts(parts, body)).await
}

fn runs_binary(cmd: &str, bin: &str) -> bool {
    crate::review::segments(cmd).into_iter().any(|seg| {
        if seg.first().is_some_and(|s| s == "command") && seg.iter().any(|a| a == "-v" || a == "-V") {
            return false;
        }
        let i = crate::review::skip_wrappers(&seg);
        let Some(w) = seg.get(i) else { return false };
        let prog = w.rsplit('/').next().unwrap_or(w).to_lowercase();
        let args = seg.get(i + 1..).unwrap_or_default();
        prog == bin
            || (matches!(prog.as_str(), "sudo" | "doas") && args.iter().any(|a| a.rsplit('/').next().map(str::to_lowercase).as_deref() == Some(bin)))
            || (matches!(prog.as_str(), "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish" | "csh" | "tcsh" | "busybox")
                && args.iter().position(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('c'))
                    .and_then(|k| args[k + 1..].iter().find(|a| *a != "--"))
                    .is_some_and(|script| script.len() < cmd.len() && runs_binary(script, bin)))
    })
}

/// Extra check for a tool call made inside a seat run (called before `review`). Deny only; None means "no extra objection".
pub fn seat_run_guard(tool: &str, input: &Value) -> Option<crate::review::Verdict> {
    let mut text = String::new();
    fn walk(v: &Value, out: &mut String) {
        match v {
            Value::String(s) => {
                out.push_str(s);
                out.push('\n');
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            Value::Object(o) => o.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    walk(input, &mut text);
    let low = text.to_lowercase();
    let hidden_glob = low.match_indices("/.").any(|(i, _)| {
        low[i + 2..].chars().take_while(|c| !c.is_whitespace() && !matches!(c, '/' | '"' | '\'')).take(12).any(|c| matches!(c, '*' | '?' | '[' | '{'))
    });
    if crate::review::SEAT_RUN_BLOCKED.iter().any(|p| low.contains(p))
        || crate::review::globbed(&text)
        || hidden_glob
        || (tool == "Bash" && runs_binary(input["command"].as_str().unwrap_or(""), "agy"))
    {
        return Some(crate::review::Verdict::Deny("Blocked: team members' Bots cannot use the owner's sign-ins, keys or server settings.".into()));
    }
    None
}
