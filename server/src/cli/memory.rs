//! `botctl` commands for the memory module. See megabots-master-spec.md, Part 2.

use super::Api;
use serde_json::json;

/// Lines for `botctl help`, like: "  botctl memory ...   What it does".
pub const HELP: &str = r#"  botctl remember "<fact>" [--shared]     Save a lasting fact or rule (--shared: every Bot should know it)
  botctl forget "<words>" [--shared]       Remove matching memory lines; prints what it removed
  botctl journal "<line>" [--shared]       Add a dated line to your journal (what you did, what is pending)
  botctl recall "<words>"                  Search your memory and the shared memory
  botctl search-chats "<words>"            Search all past chat messages (up to 10 hits, with the lines around them)"#;

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    let (cmd, path) = match args.first().copied()? {
        "remember" => ("remember", "/api/memory/remember"),
        "forget" => ("forget", "/api/memory/forget"),
        "journal" => ("journal", "/api/memory/journal"),
        "recall" => ("recall", "/api/memory/recall"),
        "search-chats" => ("search-chats", "/api/memory/search-chats"),
        _ => return None,
    };
    let shared = args[1..].contains(&"--shared");
    let text = args[1..].iter().filter(|a| **a != "--shared").copied().collect::<Vec<_>>().join(" ");
    if text.trim().is_empty() {
        return Some(Err(format!("Usage: botctl {cmd} \"<words>\"")));
    }
    let body = json!({ "from": bot, "text": text, "shared": shared }).to_string();
    Some(api("POST", path, Some(body)).map(|out| {
        serde_json::from_str::<serde_json::Value>(&out).ok().and_then(|v| v["text"].as_str().map(str::to_string)).unwrap_or(out)
    }))
}
