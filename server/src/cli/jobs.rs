//! `botctl job ...`: a Bot's work for the owner outside a sprint (step B, spec 0.17). The server
//! makes the job on the first tool step; these only rename it or hand it on.

use super::rooms::{flags, get, need};
use super::Api;
use serde_json::json;

/// Lines for `botctl help`.
pub const HELP: &str = r#"
Jobs (work for the owner outside a sprint):
  botctl job title "<80 characters at most>"      Rename the job you are working on
  botctl job give --to "<Bot>" --title "<title>" --text "<40 words at most>" [--file <path>]
                                                   (Primary Bot only) Hand one piece of the owner's work to another Bot"#;

const TITLE_USAGE: &str = "Usage: botctl job title \"<80 characters at most>\"";
const GIVE_USAGE: &str = "Usage: botctl job give --to \"<Bot>\" --title \"<title>\" --text \"<40 words at most>\" [--file <path>]";

fn give(bot: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--to", "--title", "--text", "--file"], GIVE_USAGE)?;
    let body = json!({
        "from": bot, "to": need(&f, "to", GIVE_USAGE)?, "title": need(&f, "title", GIVE_USAGE)?,
        "text": need(&f, "text", GIVE_USAGE)?, "file": get(&f, "file"),
    });
    api("POST", "/api/jobs/give", Some(body.to_string()))
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["job", "title", title] => Some(api("POST", "/api/jobs/title", Some(json!({ "from": bot, "title": title }).to_string()))),
        ["job", "title", ..] => Some(Err(TITLE_USAGE.into())),
        ["job", "give", rest @ ..] => Some(give(bot, rest, api)),
        ["job", ..] => Some(Err(format!("{TITLE_USAGE}\n{GIVE_USAGE}"))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::cell::RefCell;

    #[test]
    fn title_and_give_send_their_fields() {
        let calls: RefCell<Vec<(String, Value)>> = RefCell::new(vec![]);
        let api = |_: &str, p: &str, b: Option<String>| {
            calls.borrow_mut().push((p.into(), serde_json::from_str(&b.unwrap_or_default()).unwrap_or(Value::Null)));
            Ok("ok".to_string())
        };
        assert_eq!(run("b1", &["job", "title", "Venue shortlist"], &api).unwrap().unwrap(), "ok");
        run("b1", &["job", "give", "--to", "Mila", "--title", "Compare prices", "--text", "By price per head", "--file=v.md"], &api).unwrap().unwrap();
        let c = calls.borrow();
        assert_eq!((c[0].0.as_str(), c[0].1["title"].as_str(), c[0].1["from"].as_str()), ("/api/jobs/title", Some("Venue shortlist"), Some("b1")));
        assert_eq!(c[1].0, "/api/jobs/give");
        assert_eq!((c[1].1["to"].as_str(), c[1].1["title"].as_str(), c[1].1["text"].as_str(), c[1].1["file"].as_str()), (Some("Mila"), Some("Compare prices"), Some("By price per head"), Some("v.md")));
    }

    #[test]
    fn missing_parts_say_how() {
        let api = |_: &str, _: &str, _: Option<String>| Ok("ok".to_string());
        assert!(run("b", &["job", "title"], &api).unwrap().unwrap_err().contains("job title"));
        assert!(run("b", &["job", "give", "--to", "Mila"], &api).unwrap().unwrap_err().contains("--title"));
        assert!(run("b", &["job"], &api).unwrap().is_err());
        assert!(run("b", &["room", "plan", "x"], &api).is_none());
    }
}
