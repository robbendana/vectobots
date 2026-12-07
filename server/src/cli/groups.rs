//! `botctl group ...`: how Bots speak in a Group chat. The server enforces every limit; this only sends the request.

use super::rooms::{flags, need, take_switch};
use super::Api;
use serde_json::json;

/// Lines for `botctl help`.
pub const HELP: &str = r#"
Group chats (the owner and several Bots, everyone sees everything; text you write in a group run outside these commands is read by nobody):
  botctl group say "<group>" --text "<40 words at most>" [--tag "<Bot>"]
                                                   Post one short message. --tag asks one other Bot once per turn
  botctl group pass "<group>"                      Nothing to add (the lead and named Bots show a quiet line)
  botctl group react "<group>" --emoji "<emoji>"   Agree or react without words
  In a burst (the owner let the Bots discuss) say needs --tag "<Bot>" (exactly one Bot); nothing else works there: no jobs, no files.
Head Bot only, from the owner's own message (the server checks; the flag alone is not trusted):
  botctl group new "<name>" --members "A,B" --lead "A" [--first "<line>"] [--owner-said]
                                                   Make a group chat. Counts toward the spin-up limits
  botctl group burst "<group>" [--topic "<what to settle>"]
                                                   ONE burst, in a group chat you just made for the owner's message"#;

const SAY_USAGE: &str = "Usage: botctl group say \"<group>\" --text \"<40 words at most>\" [--tag \"<Bot>\"]";
const PASS_USAGE: &str = "Usage: botctl group pass \"<group>\"";
const REACT_USAGE: &str = "Usage: botctl group react \"<group>\" --emoji \"<emoji>\"";

const NEW_USAGE: &str = "Usage: botctl group new \"<name>\" --members \"A,B\" --lead \"A\" [--first \"<line>\"] [--owner-said]";
const BURST_USAGE: &str = "Usage: botctl group burst \"<group>\" [--topic \"<what to settle>\"]";

fn new(bot: &str, name: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let (owner_said, rest) = take_switch(rest, "--owner-said");
    let f = flags(&rest, &["--members", "--lead", "--first"], NEW_USAGE)?;
    let mut body = json!({ "from": bot, "name": name, "members": need(&f, "members", NEW_USAGE)?, "lead": need(&f, "lead", NEW_USAGE)? });
    if let Some((_, t)) = f.iter().find(|(k, _)| k == "first") {
        body["first"] = json!(t);
    }
    if owner_said {
        body["ownerSaid"] = json!(true);
    }
    api("POST", "/api/groups/new", Some(body.to_string()))
}

fn burst(bot: &str, group: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--topic"], BURST_USAGE)?;
    let mut body = json!({ "from": bot, "group": group });
    if let Some((_, t)) = f.iter().find(|(k, _)| k == "topic") {
        body["topic"] = json!(t);
    }
    api("POST", "/api/groups/burst", Some(body.to_string()))
}

fn say(bot: &str, group: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--text", "--tag"], SAY_USAGE)?;
    let mut body = json!({ "from": bot, "group": group, "text": need(&f, "text", SAY_USAGE)? });
    if let Some((_, t)) = f.iter().find(|(k, _)| k == "tag") {
        body["tag"] = json!(t);
    }
    api("POST", "/api/groups/say", Some(body.to_string()))
}

fn pass(bot: &str, group: &str, rest: &[&str], api: Api) -> Result<String, String> {
    flags(rest, &[], PASS_USAGE)?;
    api("POST", "/api/groups/pass", Some(json!({ "from": bot, "group": group }).to_string()))
}

fn react(bot: &str, group: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--emoji"], REACT_USAGE)?;
    let body = json!({ "from": bot, "group": group, "emoji": need(&f, "emoji", REACT_USAGE)? });
    api("POST", "/api/groups/react", Some(body.to_string()))
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["group", "say", group, rest @ ..] => Some(say(bot, group, rest, api)),
        ["group", "pass", group, rest @ ..] => Some(pass(bot, group, rest, api)),
        ["group", "react", group, rest @ ..] => Some(react(bot, group, rest, api)),
        ["group", "new", name, rest @ ..] => Some(new(bot, name, rest, api)),
        ["group", "burst", group, rest @ ..] => Some(burst(bot, group, rest, api)),
        ["group", ..] => Some(Err(format!("{SAY_USAGE}\n{PASS_USAGE}\n{REACT_USAGE}\n{NEW_USAGE}\n{BURST_USAGE}"))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::cell::RefCell;

    type Calls = RefCell<Vec<(String, String, Value)>>;

    fn recorder(calls: &Calls) -> impl Fn(&str, &str, Option<String>) -> Result<String, String> + '_ {
        move |m, p, b| {
            calls.borrow_mut().push((m.into(), p.into(), serde_json::from_str(&b.unwrap_or_default()).unwrap_or(Value::Null)));
            Ok("ok".into())
        }
    }

    #[test]
    fn the_three_commands_send_their_fields() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        assert!(run("b1", &["group", "say", "Crew", "--text", "On it.", "--tag", "Scout"], &api).unwrap().is_ok());
        assert!(run("b1", &["group", "say", "Crew", "--text=Done."], &api).unwrap().is_ok());
        assert!(run("b1", &["group", "pass", "Crew"], &api).unwrap().is_ok());
        assert!(run("b1", &["group", "react", "Crew", "--emoji", "+1"], &api).unwrap().is_ok());
        let c = calls.borrow();
        assert_eq!((c[0].1.as_str(), c[0].2["text"].as_str(), c[0].2["tag"].as_str(), c[0].2["group"].as_str()), ("/api/groups/say", Some("On it."), Some("Scout"), Some("Crew")));
        assert!(c[1].2.get("tag").is_none());
        assert_eq!(c[2].1, "/api/groups/pass");
        assert_eq!((c[3].1.as_str(), c[3].2["emoji"].as_str()), ("/api/groups/react", Some("+1")));
    }

    #[test]
    fn new_and_burst_send_their_fields() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        assert!(run("b1", &["group", "new", "Launch", "--members", "A,B", "--lead", "A", "--first", "Hi.", "--owner-said"], &api).unwrap().is_ok());
        assert!(run("b1", &["group", "burst", "Launch", "--topic", "Date?"], &api).unwrap().is_ok());
        assert!(run("b1", &["group", "new", "Launch", "--members", "A,B"], &api).unwrap().unwrap_err().contains("--lead is required"));
        let c = calls.borrow();
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].1.as_str(), c[0].2["lead"].as_str(), c[0].2["first"].as_str(), c[0].2["ownerSaid"].as_bool()), ("/api/groups/new", Some("A"), Some("Hi."), Some(true)));
        assert_eq!((c[1].1.as_str(), c[1].2["topic"].as_str()), ("/api/groups/burst", Some("Date?")));
    }

    #[test]
    fn missing_flags_are_refused_before_any_call() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        assert!(run("b", &["group", "say", "Crew"], &api).unwrap().unwrap_err().contains("--text is required"));
        assert!(run("b", &["group", "react", "Crew"], &api).unwrap().unwrap_err().contains("--emoji is required"));
        assert!(run("b", &["group"], &api).unwrap().unwrap_err().starts_with("Usage"));
        assert!(run("b", &["routines"], &api).is_none());
        assert!(calls.borrow().is_empty());
    }
}
