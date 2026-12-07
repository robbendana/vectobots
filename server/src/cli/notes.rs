//! `botctl note ...`: the Bot-owned vault of Markdown notes (see features/notes.rs).

use super::Api;
use serde_json::json;

pub const HELP: &str = r#"  botctl note append <path|journal> "<text>" [--outside] [--stale]   Add to a note in your vault folder (creates it). `journal` = today's journal note.
                                            Paths: Me/..., Projects/..., Areas/..., People/..., Ideas/... (every Bot reads and writes these) and Bots/<your name>/... (yours). --outside marks text taken from the web, a file or a tool. --stale marks old material you are keeping: readable, never recalled as a fact.
  botctl note read <path>                  Read a note (your folder, the shared folders, Daily/)
  botctl note search "<words>"             Search your notes and memories by meaning and words"#;

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    if args.first().copied()? != "note" {
        return None;
    }
    let sub = args.get(1).copied().unwrap_or("");
    let rest: Vec<&str> = args.iter().skip(2).copied().filter(|a| *a != "--outside" && *a != "--stale").collect();
    let outside = args.contains(&"--outside");
    let stale = args.contains(&"--stale");
    let (path, body) = match sub {
        "append" => {
            let Some(p) = rest.first() else { return Some(Err("Usage: botctl note append <path|journal> \"<text>\" [--outside]".into())) };
            ("/api/vault/append", json!({ "from": bot, "path": p, "text": rest[1..].join(" "), "outside": outside, "stale": stale }))
        }
        "read" => {
            let Some(p) = rest.first() else { return Some(Err("Usage: botctl note read <path>".into())) };
            ("/api/vault/read", json!({ "from": bot, "path": p }))
        }
        "search" => {
            if rest.is_empty() {
                return Some(Err("Usage: botctl note search \"<words>\"".into()));
            }
            ("/api/vault/search", json!({ "from": bot, "text": rest.join(" ") }))
        }
        _ => return Some(Err("Usage: botctl note append|read|search ...".into())),
    };
    Some(api("POST", path, Some(body.to_string())).map(|out| serde_json::from_str::<serde_json::Value>(&out).ok().and_then(|v| v["text"].as_str().map(str::to_string)).unwrap_or(out)))
}
