//! `botctl` commands for workflow bridges (`botctl bridge list | trigger`).

use super::Api;
use serde_json::{json, Value};

/// Lines for `botctl help`.
pub const HELP: &str = r#"  botctl bridge list                               List workflow bridges assigned to you
  botctl bridge trigger <bridge-id> <url> [--payload '<json>']
                                                   Send a signed webhook to an external bridge URL (asks OK)"#;

fn parse_trigger(args: &[&str]) -> Result<(String, String, Value), String> {
    let rest = args.strip_prefix(&["bridge", "trigger"]).unwrap_or(&[]);
    let [id, url, tail @ ..] = rest else {
        return Err("Use: botctl bridge trigger <bridge-id> <url> [--payload '<json>']".into());
    };
    let payload = match tail {
        [] => json!({}),
        ["--payload", raw] => serde_json::from_str(raw).map_err(|_| "Payload after --payload must be valid JSON.".to_string())?,
        _ => return Err("Only --payload '<json>' is allowed after the URL.".into()),
    };
    Ok(((*id).to_string(), (*url).to_string(), payload))
}

fn show(v: &Value) -> String {
    format!(
        "{}  {}  {}  {}  {}",
        v["id"].as_str().unwrap_or(""),
        v["platform"].as_str().unwrap_or(""),
        v["name"].as_str().unwrap_or(""),
        if v["enabled"] == true { "on" } else { "paused" },
        v["path"].as_str().unwrap_or(""),
    )
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["bridge" | "bridges", "list"] | ["bridges"] => Some(
            api("GET", &format!("/api/bridges?bot_id={bot}"), None).map(|body| {
                let v: Value = serde_json::from_str(&body).unwrap_or_default();
                let list = v["bridges"].as_array().map_or(&[][..], Vec::as_slice);
                if list.is_empty() { "No bridges assigned to you.".into() } else { list.iter().map(show).collect::<Vec<_>>().join("\n") }
            }),
        ),
        ["bridge", "trigger", ..] => Some(parse_trigger(args).and_then(|(id, url, payload)| {
            let body = json!({ "from": bot, "url": url, "payload": payload }).to_string();
            api("POST", &format!("/api/bridges/{id}/trigger-outbound"), Some(body))
        })),
        ["bridge", ..] => Some(Err("Use: botctl bridge list | trigger <bridge-id> <url> [--payload '<json>']".into())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_bridge_trigger() {
        let (id, url, p) = parse_trigger(&["bridge", "trigger", "b1", "https://hooks.n8n.example/h", "--payload", "{\"ok\":true}"]).unwrap();
        assert_eq!((id.as_str(), url.as_str(), p["ok"].as_bool()), ("b1", "https://hooks.n8n.example/h", Some(true)));
        assert!(parse_trigger(&["bridge", "trigger", "b1"]).is_err());
        assert!(parse_trigger(&["bridge", "trigger", "b1", "https://a.example", "--bad"]).is_err());
    }
}
