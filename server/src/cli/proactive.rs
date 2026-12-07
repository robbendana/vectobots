//! `botctl nudge` and `botctl dial`: how a Bot speaks first. The server enforces the owner's dial; this only sends the request.

use super::rooms::{flags, get};
use super::Api;
use serde_json::json;

pub const HELP: &str = r#"
Speaking first (only if the owner's dial allows it; the server checks):
  botctl nudge "<one line>" [--why "<why now>"]   Put one thing worth knowing on the owner's Today
  botctl nudge --did "<what you did>"             After safe work you started on your own (Act first only)
  botctl dial                                      Your dial setting and nudges left today"#;

const USAGE: &str = "Usage: botctl nudge \"<one line, 280 characters at most>\" [--why \"<why now>\"]  or  botctl nudge --did \"<what you did>\"";

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["dial"] => Some(api("POST", "/api/proactivity/me", Some(json!({ "from": bot }).to_string()))),
        ["nudge", rest @ ..] => Some(nudge(bot, rest, api)),
        _ => None,
    }
}

fn nudge(bot: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let (text, did, tail) = match rest {
        ["--did", t, tail @ ..] => (t.to_string(), true, tail),
        [t, tail @ ..] if !t.starts_with("--") => (t.to_string(), false, tail),
        _ => return Err(USAGE.into()),
    };
    let f = flags(tail, &["--why"], USAGE)?;
    let body = json!({ "from": bot, "text": text, "why": get(&f, "why"), "did": did });
    api("POST", "/api/proactivity/nudge", Some(body.to_string()))
}
