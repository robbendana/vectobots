//! `botctl huddle ...`: how Bots answer in a Huddle. The server enforces every limit; this only sends the request.

use super::rooms::{flags, get, need, take_switch};
use super::Api;
use serde_json::json;

/// Lines for `botctl help`.
pub const HELP: &str = r#"
Huddles (the owner asks, Bots answer once; text you write in a Huddle run is read by nobody):
  botctl huddle pick "<huddle>" --bots "A,B"       (Lead, when asked to pick) Which Bots to ask
  botctl huddle answer "<huddle>" --position agrees|agrees-if|disagrees --line "<25 words at most>"
                                                   (An asked Bot) Your position and one line, once per round
  botctl huddle conclude "<huddle>" --answer "<two sentences, 60 words at most>"
                                                   (Lead, when asked to write the answer) The one answer for the owner
  botctl huddle new --name "<name>" --members "A,B" [--text "<question>"] [--owner-said]
                                                   (Primary Bot only) Start a Huddle and optionally ask it. Use Bots that already exist
  botctl huddle ask "<huddle>" --text "<question>" [--owner-said]
                                                   (Primary Bot only) Ask an existing Huddle a question
                                                   --owner-said: the owner's own message just asked for it. The server checks that; if it holds, no card"#;

const PICK_USAGE: &str = "Usage: botctl huddle pick \"<huddle>\" --bots \"A,B\"";
const ANSWER_USAGE: &str = "Usage: botctl huddle answer \"<huddle>\" --position agrees|agrees-if|disagrees --line \"<25 words at most>\"";
const NEW_USAGE: &str = "Usage: botctl huddle new --name \"<name>\" --members \"A,B\" [--text \"<question>\"] [--owner-said]";
const ASK_USAGE: &str = "Usage: botctl huddle ask \"<huddle>\" --text \"<question>\" [--owner-said]";
const CONCLUDE_USAGE: &str = "Usage: botctl huddle conclude \"<huddle>\" --answer \"<two sentences, 60 words at most>\"";

fn pick(bot: &str, huddle: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--bots"], PICK_USAGE)?;
    let body = json!({ "from": bot, "huddle": huddle, "bots": need(&f, "bots", PICK_USAGE)? });
    api("POST", "/api/huddles/pick", Some(body.to_string()))
}

fn answer(bot: &str, huddle: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--position", "--line"], ANSWER_USAGE)?;
    let position = need(&f, "position", ANSWER_USAGE)?;
    if !matches!(position.trim(), "agrees" | "agrees-if" | "agrees_if" | "disagrees") {
        return Err(format!("--position is agrees, agrees-if or disagrees.\n{ANSWER_USAGE}"));
    }
    let body = json!({ "from": bot, "huddle": huddle, "position": position, "line": need(&f, "line", ANSWER_USAGE)? });
    api("POST", "/api/huddles/answer", Some(body.to_string()))
}

fn conclude(bot: &str, huddle: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--answer"], CONCLUDE_USAGE)?;
    let body = json!({ "from": bot, "huddle": huddle, "answer": need(&f, "answer", CONCLUDE_USAGE)? });
    api("POST", "/api/huddles/conclude", Some(body.to_string()))
}

fn spin(bot: &str, huddle: Option<&str>, rest: &[&str], api: Api) -> Result<String, String> {
    let usage = if huddle.is_some() { ASK_USAGE } else { NEW_USAGE };
    let (owner_said, rest) = take_switch(rest, "--owner-said");
    let f = flags(&rest, if huddle.is_some() { &["--text"] } else { &["--name", "--members", "--text"] }, usage)?;
    let mut body = match huddle {
        Some(h) => json!({ "from": bot, "huddle": h, "ask": need(&f, "text", usage)? }),
        None => json!({ "from": bot, "name": need(&f, "name", usage)?, "members": need(&f, "members", usage)?, "ask": get(&f, "text").unwrap_or("") }),
    };
    if owner_said {
        body["ownerSaid"] = json!(true);
    }
    api("POST", "/api/huddles/spin", Some(body.to_string()))
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["huddle", "new", rest @ ..] => Some(spin(bot, None, rest, api)),
        ["huddle", "ask", huddle, rest @ ..] => Some(spin(bot, Some(huddle), rest, api)),
        ["huddle", "pick", huddle, rest @ ..] => Some(pick(bot, huddle, rest, api)),
        ["huddle", "answer", huddle, rest @ ..] => Some(answer(bot, huddle, rest, api)),
        ["huddle", "conclude", huddle, rest @ ..] => Some(conclude(bot, huddle, rest, api)),
        ["huddle", ..] => Some(Err(format!("{PICK_USAGE}\n{ANSWER_USAGE}\n{CONCLUDE_USAGE}\n{NEW_USAGE}\n{ASK_USAGE}"))),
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
        assert!(run("b1", &["huddle", "pick", "Crew", "--bots", "Scout,Mila"], &api).unwrap().is_ok());
        assert!(run("b1", &["huddle", "answer", "Crew", "--position", "agrees-if", "--line", "Yes if cheap"], &api).unwrap().is_ok());
        assert!(run("b1", &["huddle", "conclude", "Crew", "--answer=Do it."], &api).unwrap().is_ok());
        let c = calls.borrow();
        assert_eq!((c[0].1.as_str(), c[0].2["bots"].as_str(), c[0].2["huddle"].as_str()), ("/api/huddles/pick", Some("Scout,Mila"), Some("Crew")));
        assert_eq!((c[1].1.as_str(), c[1].2["position"].as_str(), c[1].2["line"].as_str()), ("/api/huddles/answer", Some("agrees-if"), Some("Yes if cheap")));
        assert_eq!((c[2].1.as_str(), c[2].2["answer"].as_str()), ("/api/huddles/conclude", Some("Do it.")));
    }

    #[test]
    fn new_and_ask_send_the_owner_said_flag_only_when_given() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        assert!(run("b1", &["huddle", "new", "--name", "Pricing", "--members", "Scout,Mila", "--text", "How much?", "--owner-said"], &api).unwrap().is_ok());
        assert!(run("b1", &["huddle", "new", "--name", "Pricing", "--members", "Scout"], &api).unwrap().is_ok());
        assert!(run("b1", &["huddle", "ask", "Pricing", "--owner-said", "--text", "And tax?"], &api).unwrap().is_ok());
        let c = calls.borrow();
        assert_eq!(c[0].1, "/api/huddles/spin");
        assert_eq!((c[0].2["name"].as_str(), c[0].2["members"].as_str(), c[0].2["ask"].as_str(), c[0].2["ownerSaid"].as_bool()), (Some("Pricing"), Some("Scout,Mila"), Some("How much?"), Some(true)));
        assert_eq!((c[1].2["ownerSaid"].is_null(), c[1].2["ask"].as_str()), (true, Some("")));
        assert_eq!((c[2].2["huddle"].as_str(), c[2].2["ask"].as_str(), c[2].2["ownerSaid"].as_bool()), (Some("Pricing"), Some("And tax?"), Some(true)));
        drop(c);
        assert!(run("b", &["huddle", "new", "--members", "A"], &api).unwrap().unwrap_err().contains("--name is required"));
        assert!(run("b", &["huddle", "ask", "Pricing"], &api).unwrap().unwrap_err().contains("--text is required"));
    }

    #[test]
    fn missing_flags_and_a_bad_position_are_refused_before_any_call() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        assert!(run("b", &["huddle", "pick", "Crew"], &api).unwrap().unwrap_err().contains("--bots is required"));
        assert!(run("b", &["huddle", "answer", "Crew", "--position", "maybe", "--line", "x"], &api).unwrap().unwrap_err().contains("agrees, agrees-if or disagrees"));
        assert!(run("b", &["huddle", "answer", "Crew", "--position", "agrees"], &api).unwrap().unwrap_err().contains("--line is required"));
        assert!(run("b", &["huddle", "conclude", "Crew"], &api).unwrap().unwrap_err().contains("--answer is required"));
        assert!(run("b", &["huddle"], &api).unwrap().unwrap_err().starts_with("Usage"));
        assert!(run("b", &["routines"], &api).is_none());
        assert!(calls.borrow().is_empty());
    }
}
