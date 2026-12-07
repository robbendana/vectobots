//! `botctl laptop ...`: see and use the user's laptop, when they switched it on for you.

use super::Api;
use serde_json::{json, Value};

/// Lines for `botctl help`.
pub const HELP: &str = r#"
The user's laptop (only if they switched it on for you; the first action asks them for an OK):
  botctl laptop status                   Is the laptop helper connected?
  botctl laptop screenshot               Save a picture of the screen; prints the file path
  botctl laptop windows                  List the open windows
  botctl laptop click <x> <y> [right|double]
  botctl laptop move <x> <y>
  botctl laptop type "<text>"
  botctl laptop key "<keys>"             Like "enter", "ctrl+l", "alt+tab"
  botctl laptop scroll <x> <y> <amount>  Positive scrolls down
  botctl laptop open "<app name>"        An app on the helper's list
  x and y are pixels in the last screenshot."#;

fn n(s: &str) -> Result<i64, String> {
    s.parse().map_err(|_| format!("\"{s}\" is not a number"))
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    let [first, rest @ ..] = args else { return None };
    if *first != "laptop" {
        return None;
    }
    let call = |action: &str, a: Value| {
        let body = json!({ "from": bot, "action": action, "args": a }).to_string();
        api("POST", "/api/laptop/do", Some(body))
    };
    Some(match rest {
        ["status"] => call("status", json!({})),
        ["screenshot"] => call("screenshot", json!({})),
        ["windows"] => call("windows", json!({})),
        ["click", x, y, extra @ ..] | ["move", x, y, extra @ ..] => {
            let action = rest[0];
            let button = extra.first().copied().unwrap_or("left");
            n(x).and_then(|x| n(y).map(|y| (x, y))).and_then(|(x, y)| call(action, json!({ "x": x, "y": y, "button": button })))
        }
        ["type", text] => call("type", json!({ "text": text })),
        ["key", key] => call("key", json!({ "key": key })),
        ["scroll", x, y, amount] => {
            n(x).and_then(|x| n(y).and_then(|y| n(amount).map(|a| (x, y, a)))).and_then(|(x, y, a)| call("scroll", json!({ "x": x, "y": y, "amount": a })))
        }
        ["open", app] => call("open", json!({ "app": app })),
        _ => Err("Usage: botctl laptop status | screenshot | windows | click <x> <y> | move <x> <y> | type \"<text>\" | key \"<keys>\" | scroll <x> <y> <amount> | open \"<app>\"".into()),
    })
}
