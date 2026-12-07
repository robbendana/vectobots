//! `botctl` commands for the rules module. See megabots-master-spec.md, Part 2.

use super::Api;
use serde_json::{json, Value};

/// Lines for `botctl help`, like: "  botctl rules ...   What it does".
pub const HELP: &str = "  botctl rules                                     What always needs the user's OK, and the user's approval rules
  botctl rules check \"<command>\"                   Would this command be asked about? Nothing is run or asked";

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["rules"] | ["rules", "list"] => Some(list(bot, api)),
        ["rules", "check", rest @ ..] if !rest.is_empty() => Some(check(bot, &rest.join(" "), api)),
        _ => None,
    }
}

fn list(bot: &str, api: Api) -> Result<String, String> {
    let v: Value = serde_json::from_str(&api("GET", "/api/rules", None)?).map_err(|_| "The server's answer was unreadable.".to_string())?;
    let mut out = String::from("Always needs the user's OK (no rule can change this):\n");
    for n in v["never"].as_array().into_iter().flatten() {
        out.push_str(&format!("- {}\n", n["text"].as_str().unwrap_or("")));
    }
    out.push_str("\nThe user's rules for you:\n");
    let mut any = false;
    for r in v["rules"].as_array().into_iter().flatten() {
        let mine = r["botId"].is_null() || r["botId"].as_str() == Some(bot);
        if mine && r["enabled"].as_bool().unwrap_or(true) {
            any = true;
            out.push_str(&format!("- {}\n", r["sentence"].as_str().unwrap_or("")));
        }
    }
    if !any {
        out.push_str("- None. Everything else is asked about, one by one.\n");
    }
    let live: Vec<&Value> = v["grants"].as_array().into_iter().flatten().filter(|g| g["botId"].as_str() == Some(bot)).collect();
    if !live.is_empty() {
        out.push_str("\nThe user already said yes to:\n");
        for g in live {
            out.push_str(&format!("- {} ({})\n", g["kind"].as_str().unwrap_or(""), g["label"].as_str().unwrap_or("")));
        }
    }
    Ok(out)
}

fn check(bot: &str, command: &str, api: Api) -> Result<String, String> {
    let body = json!({ "from": bot, "bot": bot, "command": command }).to_string();
    let v: Value = serde_json::from_str(&api("POST", "/api/rules/preview", Some(body))?).map_err(|_| "The server's answer was unreadable.".to_string())?;
    let rule = v["rule"].as_str().unwrap_or("");
    Ok(match v["decision"].as_str() {
        Some("allow") => format!("Would go ahead without asking. {rule}"),
        Some("block") => format!("Would be blocked. {rule}. {}", v["summary"].as_str().unwrap_or("")),
        _ => format!("Would ask the user first: {} ({rule})", v["summary"].as_str().unwrap_or("")),
    })
}
