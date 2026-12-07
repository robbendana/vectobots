//! `botctl web ...`: look things up on the web (search, read a page, small deep research, social pulse).

use super::Api;
use serde_json::{json, Value};

/// Lines for `botctl help`.
pub const HELP: &str = r#"
Look things up online (free; the user can switch it off in Settings):
  botctl web search "<question>" [--n 5] [--social x|linkedin|facebook|instagram|threads|reddit|tiktok|youtube|hn]
  botctl web read <url> [--chars 12000]       The text of one page
  botctl web crawl <url> [--pages 15] [--depth 2]  Many pages of ONE site (slow and polite; can take up to 2 minutes)
  botctl web research "<q1>" ["<q2>" ...] [--social <network>] [--pages 6]
                                              Up to 4 searches, best pages read, numbered sources to cite
  botctl web status                           Which engines are on (no keys shown)"#;

fn flag(args: &[&str], name: &str) -> Option<String> {
    args.iter().position(|a| *a == name).and_then(|i| args.get(i + 1)).map(|s| s.to_string())
}

/// The words of a command without its `--flag value` pairs.
fn words<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if a.starts_with("--") {
            skip = true;
        } else {
            out.push(*a);
        }
    }
    out
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    let [first, rest @ ..] = args else { return None };
    if *first != "web" {
        return None;
    }
    let w = words(rest);
    let post = |path: &str, body: Value| api("POST", path, Some(body.to_string()));
    Some(match w.as_slice() {
        ["search", q @ ..] if !q.is_empty() => {
            let mut b = json!({ "from": bot, "q": q.join(" ") });
            if let Some(n) = flag(rest, "--n").and_then(|n| n.parse::<u64>().ok()) {
                b["n"] = json!(n);
            }
            if let Some(s) = flag(rest, "--social") {
                b["social"] = json!(s);
            }
            post("/api/web/search", b)
        }
        ["read", url] => {
            let mut b = json!({ "from": bot, "url": url });
            if let Some(n) = flag(rest, "--chars").and_then(|n| n.parse::<u64>().ok()) {
                b["chars"] = json!(n);
            }
            post("/api/web/read", b)
        }
        ["crawl", url] => {
            let mut b = json!({ "from": bot, "url": url });
            if let Some(n) = flag(rest, "--pages").and_then(|n| n.parse::<u64>().ok()) {
                b["pages"] = json!(n);
            }
            if let Some(n) = flag(rest, "--depth").and_then(|n| n.parse::<u64>().ok()) {
                b["depth"] = json!(n);
            }
            post("/api/web/crawl", b)
        }
        ["research", q @ ..] if !q.is_empty() => {
            let mut b = json!({ "from": bot, "queries": q });
            if let Some(s) = flag(rest, "--social") {
                b["social"] = json!(s);
            }
            if let Some(n) = flag(rest, "--pages").and_then(|n| n.parse::<u64>().ok()) {
                b["pages"] = json!(n);
            }
            post("/api/web/research", b)
        }
        ["status"] => api("GET", "/api/web/status", None),
        _ => Err("Use: botctl web search \"<question>\" | read <url> | crawl <url> | research \"<q1>\" [\"<q2>\"] | status".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn builds_the_right_calls() {
        let seen = RefCell::new(Vec::<(String, String)>::new());
        let api = |m: &str, p: &str, b: Option<String>| -> Result<String, String> {
            seen.borrow_mut().push((format!("{m} {p}"), b.unwrap_or_default()));
            Ok("ok".into())
        };
        run("b1", &["web", "search", "ai", "news", "--n", "3", "--social", "x"], &api).unwrap().unwrap();
        run("b1", &["web", "read", "https://example.com"], &api).unwrap().unwrap();
        run("b1", &["web", "research", "a", "b"], &api).unwrap().unwrap();
        run("b1", &["web", "crawl", "https://example.com", "--pages", "9", "--depth", "1"], &api).unwrap().unwrap();
        let s = seen.borrow();
        assert_eq!(s[0].0, "POST /api/web/search");
        let v: Value = serde_json::from_str(&s[0].1).unwrap();
        assert_eq!((v["q"].as_str(), v["n"].as_u64(), v["social"].as_str()), (Some("ai news"), Some(3), Some("x")));
        assert_eq!(s[1].0, "POST /api/web/read");
        assert_eq!(s[2].0, "POST /api/web/research");
        assert_eq!(s[3].0, "POST /api/web/crawl");
        let c: Value = serde_json::from_str(&s[3].1).unwrap();
        assert_eq!((c["pages"].as_u64(), c["depth"].as_u64()), (Some(9), Some(1)));
        assert!(run("b1", &["laptop", "status"], &api).is_none());
        assert!(run("b1", &["web", "search"], &api).unwrap().is_err());
    }
}
