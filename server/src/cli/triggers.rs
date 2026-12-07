//! `botctl` commands for the triggers module. See megabots-master-spec.md, Part 2.

use super::Api;
use serde_json::{json, Value};

/// Lines for `botctl help`.
pub const HELP: &str = r#"  botctl trigger list                              List the event triggers on your routines
  botctl trigger add <routine-id> webhook|github|slack [--filter "<text>"]
                                                   Start a routine from an event. Prints the URL and secret once
  botctl trigger rm <id>                           Remove a trigger
  Filters: github = events like pull_request.opened,push. slack = words or channel ids, like "deploy, #C0123ABCD"."#;

type Parsed = (String, String, String);

/// `trigger add <routine-id> <kind> [--filter <text>]` into (routine id, kind, filter).
fn parse(args: &[&str]) -> Result<Parsed, String> {
    let rest = args.strip_prefix(&["trigger", "add"]).unwrap_or(&[]);
    let [routine, kind, rest @ ..] = rest else {
        return Err("Use: botctl trigger add <routine-id> webhook|github|slack [--filter \"...\"]".into());
    };
    let kind = match *kind {
        "webhook" => "webhook",
        "github" => "github",
        "slack" | "slack_mention" => "slack_mention",
        "email" => "email",
        _ => return Err("The kind must be webhook, github or slack".into()),
    };
    let filter = match rest {
        [] => String::new(),
        ["--filter", f] => f.to_string(),
        _ => return Err("Only --filter \"<text>\" is allowed after the kind".into()),
    };
    Ok((routine.to_string(), kind.to_string(), filter))
}

fn show(v: &Value) -> String {
    let fired = if v["lastFiredAt"].is_i64() { "has fired" } else { "never fired" };
    let target = v["url"].as_str().or(v["path"].as_str()).or(v["note"].as_str()).unwrap_or("");
    format!(
        "{}  {}  routine \"{}\" ({})  {}  {}  {}",
        v["id"].as_str().unwrap_or(""),
        v["kind"].as_str().unwrap_or(""),
        v["routineName"].as_str().unwrap_or(""),
        v["routineId"].as_str().unwrap_or(""),
        if v["enabled"] == true { "on" } else { "paused" },
        fired,
        target,
    )
}

fn add(bot: &str, args: &[&str], api: Api) -> Result<String, String> {
    let (routine, kind, filter) = parse(args)?;
    let body = json!({ "from": bot, "routine_id": routine, "kind": kind, "filter": filter }).to_string();
    let out = api("POST", "/api/triggers", Some(body))?;
    let v: Value = serde_json::from_str(&out).map_err(|_| "The server gave an unreadable answer".to_string())?;
    let mut lines = vec![format!("Added a {kind} trigger (id {}).", v["id"].as_str().unwrap_or(""))];
    if let Some(path) = v["path"].as_str() {
        match v["url"].as_str() {
            Some(url) => lines.push(format!("URL: {url}")),
            None => lines.push(format!("URL: <the app's address>{path}")),
        }
    }
    if let Some(secret) = v["secret"].as_str() {
        if kind == "github" {
            lines.push(format!("Secret: {secret}\nIn GitHub: Settings, Webhooks, Add webhook. Payload URL: the URL above. Content type: application/json. Secret: the one above."));
        } else {
            lines.push(format!("Secret: {secret}\nSend it in the header X-Trigger-Key with a POST. Body up to 256 KB. At most 30 events an hour."));
        }
        lines.push("This secret is shown only once. Give it to the user now; don't save it anywhere.".into());
    } else if kind == "slack_mention" {
        lines.push("Starts the routine when a Slack message matches the filter. With no filter, when someone @mentions the Slack app.".into());
    } else if kind == "email" {
        lines.push("Needs the Gmail plugin, so it won't fire yet.".into());
    }
    Ok(lines.join("\n"))
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["trigger" | "triggers", "list"] | ["triggers"] => Some(api("GET", &format!("/api/bots/{bot}/triggers"), None).map(|body| {
            let list: Vec<Value> = serde_json::from_str(&body).unwrap_or_default();
            if list.is_empty() { "No triggers yet.".to_string() } else { list.iter().map(show).collect::<Vec<_>>().join("\n") }
        })),
        ["trigger", "rm" | "delete", id] => Some(api("DELETE", &format!("/api/triggers/{id}?from={bot}"), None).map(|_| "Removed.".into())),
        ["trigger", "add", ..] => Some(add(bot, args, api)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_add() {
        assert_eq!(parse(&["trigger", "add", "r1", "github", "--filter", "push"]).unwrap(), ("r1".into(), "github".into(), "push".into()));
        assert_eq!(parse(&["trigger", "add", "r1", "slack"]).unwrap().1, "slack_mention");
        assert!(parse(&["trigger", "add", "r1", "carrier-pigeon"]).is_err());
        assert!(parse(&["trigger", "add", "r1"]).is_err());
        assert!(parse(&["trigger", "add", "r1", "webhook", "--bogus"]).is_err());
    }
}
