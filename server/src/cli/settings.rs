//! `botctl settings`: read the owner's settings, and ask the owner to change a few of them. The owner sees a card and can undo.

use super::rooms::{flags, get};
use super::Api;
use serde_json::{json, Value};

/// Lines for `botctl help`, like: "  botctl settings ...   What it does".
pub const HELP: &str = "  botctl settings                                  Show the user's name, time zone and quiet hours
  botctl settings set <setting> \"<value>\" [--bot \"<Bot>\"] [--why \"<why>\"]
                                                   Ask the owner to change a setting (card, then Undo). Settings: timezone, quiet_start, quiet_end, proactive_checkin_time, proactive_checkins (on or off), dial (quiet, suggest, check_in, act_first; --bot names the Bot)";

const SET_USAGE: &str = "Usage: botctl settings set <setting> \"<value>\" [--bot \"<Bot>\"] [--why \"<why>\"]";

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["settings"] => Some(api("GET", "/api/settings", None).and_then(|b| {
            let v: Value = serde_json::from_str(&b).map_err(|_| "Unreadable answer from the server".to_string())?;
            let g = |k: &str| v[k].as_str().unwrap_or("").to_string();
            Ok(format!("Name: {}\nTime zone: {}\nQuiet hours: {} to {}", g("user_name"), g("timezone"), g("quiet_start"), g("quiet_end")))
        })),
        ["settings", "set", key, value, rest @ ..] => Some((|| {
            let f = flags(rest, &["--bot", "--why"], SET_USAGE)?;
            let body = json!({ "from": bot, "key": key, "value": value, "bot": get(&f, "bot"), "why": get(&f, "why") });
            api("POST", "/api/settings/bot-change", Some(body.to_string()))
        })()),
        ["settings", ..] => Some(Err(SET_USAGE.into())),
        _ => None,
    }
}
