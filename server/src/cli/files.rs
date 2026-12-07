//! `botctl` commands for the files module. See megabots-master-spec.md, Part 2.

use super::Api;
use serde_json::json;

/// Lines for `botctl help`, like: "  botctl files ...   What it does".
pub const HELP: &str = "  botctl share <path> [\"caption\"]   Send a file you made to the user (it appears in the chat and the Library)";

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    if args.first() != Some(&"share") {
        return None;
    }
    let Some(path) = args.get(1).filter(|p| !p.trim().is_empty()) else {
        return Some(Err("Usage: botctl share <path> [\"caption\"]".into()));
    };
    // Relative paths are relative to where the Bot is working right now.
    let full = std::path::Path::new(path);
    let full = if full.is_absolute() { full.to_path_buf() } else { std::env::current_dir().map(|d| d.join(full)).unwrap_or_else(|_| full.to_path_buf()) };
    let caption = args[2..].join(" ");
    let body = json!({ "from": bot, "path": full.to_string_lossy(), "caption": caption }).to_string();
    Some(api("POST", "/api/files/share", Some(body)).map(|res| {
        // The reply names the file by this link. The user never sees the path.
        let v: serde_json::Value = serde_json::from_str(&res).unwrap_or_default();
        match (v["id"].as_i64(), v["name"].as_str()) {
            (Some(id), Some(name)) => {
                let title: String = name.chars().filter(|c| !matches!(c, '[' | ']' | '(' | ')')).collect();
                format!("Shared {name} with the user. If you mention it in your reply, use this link and no file path: [{title}](file:{id})")
            }
            _ => format!("Shared {path} with the user."),
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_needs_a_path_and_ignores_other_commands() {
        let api = |_: &str, _: &str, _: Option<String>| -> Result<String, String> { Ok("{}".into()) };
        assert!(run("b", &["memory"], &api).is_none());
        assert!(run("b", &["share"], &api).unwrap().is_err());
        assert!(run("b", &["share", "a.txt", "hi", "there"], &api).unwrap().is_ok());
        let api = |_: &str, _: &str, _: Option<String>| -> Result<String, String> { Ok(r#"{"ok":true,"id":12,"name":"Invoice summary.pdf"}"#.into()) };
        let out = run("b", &["share", "a.pdf"], &api).unwrap().unwrap();
        assert!(out.contains("[Invoice summary.pdf](file:12)"), "{out}");
    }
}
