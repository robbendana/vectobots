//! `botctl room ...`: how Bots work in a sprint. The server enforces every limit; this only sends the request.
//! See docs/rooms-build-spec.md, section 2.7.

use super::Api;
use serde_json::{json, Value};

/// Lines for `botctl help`.
pub const HELP: &str = r#"
Rooms (a few Bots, one goal, one lead; notes are 40 words at most):
  botctl room plan "<sprint>"                        The plan, open proposals and the last notes sent to you
  botctl room note "<sprint>" --to "<Bot>" --type ask|answer|proposal|objection|decision|done|needs-you --text "<40 words at most>" [--re <note id>] [--piece <n>] [--file <path>] [--result "<where it is>"] [--options "A|B|C"]
                                                   One note to one Bot. Long work goes in a file: send the path with --file
  botctl room piece "<sprint>" add "<title>" --owner "<Bot>" [--after <n>]
                                                   (Lead only) Add a piece to the plan
  botctl room piece "<sprint>" set <n> --state todo|working|waiting|done [--waits-on <n>] [--result "<where>"]
                                                   (The piece's owner or the lead) Change a piece
  botctl room propose --name "<name>" --goal "<goal>" --members "A,B,C" --budget <usd> --plan-file <path> [--owner-said]
                                                   (Primary Bot only) Ask the owner to open a sprint. Plan file: one "<title> | <owner>" per line.
                                                   --owner-said: the owner's own message just asked for it. The server checks that; if it holds, no card and the sprint has no money limit of its own
  botctl room done "<sprint>" --result <file> --summary "<40 words at most>"
                                                   (Lead only) Close the sprint: the result file goes to the owner's Library
  botctl room check "<sprint>" --job <n> add "<step, 80 characters at most>" | done <line> | undo <line>
                                                   (The piece's owner) Keep the piece's checklist, 12 lines at most"#;

const PLAN_USAGE: &str = "Usage: botctl room plan \"<room>\"";
const NOTE_USAGE: &str = "Usage: botctl room note \"<room>\" --to \"<Bot>\" --type ask|answer|proposal|objection|decision|done|needs-you --text \"<40 words at most>\" [--re <note id>] [--piece <n>] [--file <path>] [--result \"<where it is>\"] [--options \"A|B|C\"]";
const PIECE_ADD_USAGE: &str = "Usage: botctl room piece \"<room>\" add \"<title>\" --owner \"<Bot>\" [--after <n>]";
const PIECE_SET_USAGE: &str = "Usage: botctl room piece \"<room>\" set <n> --state todo|working|waiting|done [--waits-on <n>] [--result \"<where>\"]";
const PROPOSE_USAGE: &str = "Usage: botctl room propose --name \"<name>\" --goal \"<goal>\" --members \"A,B,C\" --budget <usd> --plan-file <path> [--owner-said]";
const CHECK_USAGE: &str = "Usage: botctl room check \"<room>\" --job <n> add \"<step>\" | done <line> | undo <line>";
const DONE_USAGE: &str = "Usage: botctl room done \"<room>\" --result <file> --summary \"<40 words at most>\"";
/// The most a plan file may hold.
const FILE_MAX: u64 = 20 * 1024;

/// Reads `--flag value` pairs (or `--flag=value`). Only the listed flags are allowed.
pub(super) fn flags(args: &[&str], allowed: &[&str], usage: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let (name, inline) = match args[i].split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (args[i], None),
        };
        if !allowed.contains(&name) {
            return Err(format!("Unexpected \"{}\".\n{usage}", args[i]));
        }
        let value = match inline {
            Some(v) => v,
            None => {
                i += 1;
                args.get(i).ok_or_else(|| format!("{name} needs a value.\n{usage}"))?.to_string()
            }
        };
        out.push((name.trim_start_matches('-').to_string(), value));
        i += 1;
    }
    Ok(out)
}

/// Takes a flag that has no value (like `--owner-said`) out of the arguments. Returns whether it was there.
pub(super) fn take_switch<'a>(args: &[&'a str], name: &str) -> (bool, Vec<&'a str>) {
    let rest: Vec<&str> = args.iter().copied().filter(|a| *a != name).collect();
    (rest.len() != args.len(), rest)
}

pub(super) fn get<'a>(f: &'a [(String, String)], key: &str) -> Option<&'a str> {
    f.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// A whole number flag, or an error that names the flag.
fn number(f: &[(String, String)], key: &str) -> Result<Option<i64>, String> {
    match get(f, key).map(str::trim).filter(|v| !v.is_empty()) {
        None => Ok(None),
        Some(v) => v.trim_start_matches('#').parse().map(Some).map_err(|_| format!("--{key} must be a whole number.")),
    }
}

pub(super) fn need<'a>(f: &'a [(String, String)], key: &str, usage: &str) -> Result<&'a str, String> {
    get(f, key).filter(|v| !v.trim().is_empty()).ok_or_else(|| format!("--{key} is required.\n{usage}"))
}

fn plan(bot: &str, room: &str, api: Api) -> Result<String, String> {
    api("POST", "/api/rooms/plan", Some(json!({ "from": bot, "room": room }).to_string()))
}

fn note(bot: &str, room: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--to", "--type", "--text", "--re", "--piece", "--file", "--result", "--options"], NOTE_USAGE)?;
    let body: Value = json!({
        "from": bot, "room": room, "to": get(&f, "to"), "type": need(&f, "type", NOTE_USAGE)?, "text": get(&f, "text"),
        "re": number(&f, "re")?, "piece": number(&f, "piece")?, "file": get(&f, "file"), "result": get(&f, "result"), "options": get(&f, "options"),
    });
    // The text is required for every type but `done`, which may say it with --result. The server decides.
    api("POST", "/api/rooms/note", Some(body.to_string()))
}

fn piece_add(bot: &str, room: &str, title: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--owner", "--after"], PIECE_ADD_USAGE)?;
    let body = json!({ "from": bot, "room": room, "action": "add", "title": title, "owner": need(&f, "owner", PIECE_ADD_USAGE)?, "after": number(&f, "after")? });
    api("POST", "/api/rooms/piece", Some(body.to_string()))
}

fn piece_set(bot: &str, room: &str, n: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let n: i64 = n.trim().trim_start_matches('#').parse().map_err(|_| format!("The piece number must be a whole number.\n{PIECE_SET_USAGE}"))?;
    let f = flags(rest, &["--state", "--waits-on", "--result"], PIECE_SET_USAGE)?;
    if get(&f, "state").is_none() && get(&f, "waits-on").is_none() && get(&f, "result").is_none() {
        return Err(format!("--state is required.\n{PIECE_SET_USAGE}"));
    }
    let body = json!({ "from": bot, "room": room, "action": "set", "n": n, "state": get(&f, "state"), "waitsOn": number(&f, "waits-on")?, "result": get(&f, "result") });
    api("POST", "/api/rooms/piece", Some(body.to_string()))
}

fn propose(bot: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let (owner_said, rest) = take_switch(rest, "--owner-said");
    let f = flags(&rest, &["--name", "--goal", "--members", "--budget", "--plan-file"], PROPOSE_USAGE)?;
    let path = need(&f, "plan-file", PROPOSE_USAGE)?;
    let meta = std::fs::metadata(path).map_err(|e| format!("Can't read the plan file {path}: {e}"))?;
    if !meta.is_file() || meta.len() > FILE_MAX {
        return Err("The plan file must be a file under 20 KB.".into());
    }
    let plan = std::fs::read_to_string(path).map_err(|e| format!("Can't read the plan file {path}: {e}"))?;
    // With --owner-said the budget may be left out: the server uses the default cap, and decides itself whether the card is needed.
    let budget: Option<f64> = match get(&f, "budget") {
        None if owner_said => None,
        _ => Some(need(&f, "budget", PROPOSE_USAGE)?.trim().trim_start_matches('$').parse().map_err(|_| format!("--budget must be a number of US dollars.\n{PROPOSE_USAGE}"))?),
    };
    let mut body = json!({
        "from": bot, "name": need(&f, "name", PROPOSE_USAGE)?, "goal": need(&f, "goal", PROPOSE_USAGE)?,
        "members": need(&f, "members", PROPOSE_USAGE)?, "budget": budget, "plan": plan,
    });
    if owner_said {
        body["ownerSaid"] = json!(true);
    }
    api("POST", "/api/rooms/propose", Some(body.to_string()))
}

fn done(bot: &str, room: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--summary", "--result"], DONE_USAGE)?;
    let summary = need(&f, "summary", DONE_USAGE)?;
    let result = need(&f, "result", DONE_USAGE)?;
    // The server checks the path against the Bot's working folder; send it absolute.
    let result = std::fs::canonicalize(result).map(|p| p.display().to_string()).unwrap_or_else(|_| result.to_string());
    let body = json!({ "from": bot, "room": room, "summary": summary, "result": result });
    api("POST", "/api/rooms/done", Some(body.to_string()))
}

/// `room check "<room>" --job N add "<text>" | done K | undo K`. --job may come before or after the action.
fn check(bot: &str, room: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let mut job: Option<&str> = None;
    let mut words: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].split_once('=') {
            Some(("--job", v)) => job = Some(v),
            _ if rest[i] == "--job" => {
                i += 1;
                job = Some(rest.get(i).ok_or_else(|| format!("--job needs a value.\n{CHECK_USAGE}"))?);
            }
            _ => words.push(rest[i]),
        }
        i += 1;
    }
    let job: i64 = job.ok_or_else(|| format!("--job is required.\n{CHECK_USAGE}"))?.trim().trim_start_matches('#').parse().map_err(|_| "--job must be a whole number.".to_string())?;
    let body = match words.as_slice() {
        ["add", text] => json!({ "from": bot, "room": room, "job": job, "action": "add", "text": text }),
        [a @ ("done" | "undo"), k] => {
            let k: i64 = k.trim().parse().map_err(|_| format!("The line must be a whole number.\n{CHECK_USAGE}"))?;
            json!({ "from": bot, "room": room, "job": job, "action": a, "line": k })
        }
        _ => return Err(CHECK_USAGE.into()),
    };
    api("POST", "/api/rooms/check", Some(body.to_string()))
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["room", "plan", room] => Some(plan(bot, room, api)),
        ["room", "plan", ..] => Some(Err(PLAN_USAGE.into())),
        ["room", "note", room, rest @ ..] => Some(note(bot, room, rest, api)),
        ["room", "note"] => Some(Err(NOTE_USAGE.into())),
        ["room", "piece", room, "add", title, rest @ ..] => Some(piece_add(bot, room, title, rest, api)),
        ["room", "piece", _, "add"] => Some(Err(PIECE_ADD_USAGE.into())),
        ["room", "piece", room, "set", n, rest @ ..] => Some(piece_set(bot, room, n, rest, api)),
        ["room", "piece", _, "set"] => Some(Err(PIECE_SET_USAGE.into())),
        ["room", "piece", ..] => Some(Err(format!("{PIECE_ADD_USAGE}\n{PIECE_SET_USAGE}"))),
        ["room", "propose", rest @ ..] => Some(propose(bot, rest, api)),
        ["room", "done", room, rest @ ..] => Some(done(bot, room, rest, api)),
        ["room", "check", room, rest @ ..] => Some(check(bot, room, rest, api)),
        ["room", "check"] => Some(Err(CHECK_USAGE.into())),
        ["room", "done"] => Some(Err(DONE_USAGE.into())),
        ["room", ..] => Some(Err(format!("{PLAN_USAGE}\n{NOTE_USAGE}\n{PIECE_ADD_USAGE}\n{PIECE_SET_USAGE}\n{PROPOSE_USAGE}\n{DONE_USAGE}\n{CHECK_USAGE}"))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    type Calls = RefCell<Vec<(String, String, Value)>>;

    fn recorder(calls: &Calls) -> impl Fn(&str, &str, Option<String>) -> Result<String, String> + '_ {
        move |m, p, b| {
            calls.borrow_mut().push((m.into(), p.into(), serde_json::from_str(&b.unwrap_or_default()).unwrap_or(Value::Null)));
            Ok("ok".into())
        }
    }

    #[test]
    fn note_sends_every_field() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        let args = ["room", "note", "Launch", "--to", "Mila", "--type", "needs-you", "--text", "Pay the venue?", "--re", "4", "--piece", "2", "--file=a.md", "--options", "Pay|Wait"];
        assert_eq!(run("b1", &args, &api).unwrap().unwrap(), "ok");
        let c = calls.borrow();
        assert_eq!(c[0].1, "/api/rooms/note");
        let b = &c[0].2;
        assert_eq!((b["from"].as_str(), b["room"].as_str(), b["to"].as_str(), b["type"].as_str()), (Some("b1"), Some("Launch"), Some("Mila"), Some("needs-you")));
        assert_eq!((b["re"].as_i64(), b["piece"].as_i64(), b["file"].as_str(), b["options"].as_str()), (Some(4), Some(2), Some("a.md"), Some("Pay|Wait")));
    }

    #[test]
    fn note_needs_a_type_and_numbers_are_checked() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        let e = run("b", &["room", "note", "Launch", "--to", "Mila", "--text", "x"], &api).unwrap().unwrap_err();
        assert!(e.contains("--type is required"));
        let e = run("b", &["room", "note", "Launch", "--type", "ask", "--re", "four"], &api).unwrap().unwrap_err();
        assert!(e.contains("--re must be a whole number"));
        let e = run("b", &["room", "note", "Launch", "--wat", "x"], &api).unwrap().unwrap_err();
        assert!(e.contains("Unexpected"));
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn check_sends_the_job_and_the_line() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        assert!(run("b1", &["room", "check", "Launch", "--job", "2", "add", "Book the room"], &api).unwrap().is_ok());
        assert!(run("b1", &["room", "check", "Launch", "done", "1", "--job=#2"], &api).unwrap().is_ok());
        let c = calls.borrow();
        assert_eq!(c[0].1, "/api/rooms/check");
        assert_eq!((c[0].2["job"].as_i64(), c[0].2["action"].as_str(), c[0].2["text"].as_str()), (Some(2), Some("add"), Some("Book the room")));
        assert_eq!((c[1].2["job"].as_i64(), c[1].2["action"].as_str(), c[1].2["line"].as_i64()), (Some(2), Some("done"), Some(1)));
        drop(c);
        assert!(run("b1", &["room", "check", "Launch", "add", "x"], &api).unwrap().unwrap_err().contains("--job is required"));
        assert!(run("b1", &["room", "check", "Launch", "--job", "2", "done", "one"], &api).unwrap().unwrap_err().contains("whole number"));
        assert!(run("b1", &["room", "check", "Launch", "--job", "2", "wat"], &api).unwrap().unwrap_err().starts_with("Usage"));
        assert_eq!(calls.borrow().len(), 2);
    }

    #[test]
    fn plan_and_pieces() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        assert!(run("b1", &["room", "plan", "Launch"], &api).unwrap().is_ok());
        assert!(run("b1", &["room", "piece", "Launch", "add", "Venue", "--owner", "Mila", "--after", "1"], &api).unwrap().is_ok());
        assert!(run("b1", &["room", "piece", "Launch", "set", "2", "--state", "waiting", "--waits-on", "1"], &api).unwrap().is_ok());
        let c = calls.borrow();
        assert_eq!(c[0].1, "/api/rooms/plan");
        assert_eq!((c[1].2["action"].as_str(), c[1].2["title"].as_str(), c[1].2["owner"].as_str(), c[1].2["after"].as_i64()), (Some("add"), Some("Venue"), Some("Mila"), Some(1)));
        assert_eq!((c[2].2["action"].as_str(), c[2].2["n"].as_i64(), c[2].2["state"].as_str(), c[2].2["waitsOn"].as_i64()), (Some("set"), Some(2), Some("waiting"), Some(1)));
        let e = run("b1", &["room", "piece", "Launch", "add", "Venue"], &api).unwrap().unwrap_err();
        assert!(e.contains("--owner is required"));
        let e = run("b1", &["room", "piece", "Launch", "set", "x", "--state", "done"], &api).unwrap().unwrap_err();
        assert!(e.contains("whole number"));
    }

    #[test]
    fn propose_reads_the_plan_file_and_done_needs_a_summary() {
        let dir = std::env::temp_dir().join(format!("rooms-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("plan.txt");
        std::fs::write(&file, "Venue | Mila\nSlides | Noor\n").unwrap();
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        let p = file.to_str().unwrap();
        let args = ["room", "propose", "--name", "Workshop", "--goal", "Run it", "--members", "Mila,Noor", "--budget", "$3", "--plan-file", p];
        assert!(run("b1", &args, &api).unwrap().is_ok());
        let c = calls.borrow();
        assert_eq!(c[0].1, "/api/rooms/propose");
        assert_eq!((c[0].2["plan"].as_str(), c[0].2["budget"].as_f64(), c[0].2["members"].as_str()), (Some("Venue | Mila\nSlides | Noor\n"), Some(3.0), Some("Mila,Noor")));
        drop(c);
        let e = run("b1", &["room", "propose", "--name", "x", "--goal", "y", "--members", "A", "--budget", "3", "--plan-file", "/nope/missing.txt"], &api).unwrap().unwrap_err();
        assert!(e.contains("Can't read the plan file"));
        let e = run("b1", &["room", "done", "Launch"], &api).unwrap().unwrap_err();
        assert!(e.contains("--summary is required"));
        let e = run("b1", &["room", "done", "Launch", "--summary", "All shipped."], &api).unwrap().unwrap_err();
        assert!(e.contains("--result is required"));
        assert!(run("b1", &["room", "done", "Launch", "--summary", "All shipped.", "--result", p], &api).unwrap().is_ok());
        assert_eq!(calls.borrow().last().unwrap().2["result"].as_str(), Some(std::fs::canonicalize(p).unwrap().to_str().unwrap()));
        // --owner-said sends the flag, and the budget may then be left out (the server uses the default).
        let args = ["room", "propose", "--owner-said", "--name", "W", "--goal", "G", "--members", "Mila", "--plan-file", p];
        assert!(run("b1", &args, &api).unwrap().is_ok());
        let c = calls.borrow();
        let last = &c.last().unwrap().2;
        assert_eq!((last["ownerSaid"].as_bool(), last["budget"].is_null()), (Some(true), true));
        drop(c);
        // Without the flag the budget is still required, and no flag is sent.
        let args = ["room", "propose", "--name", "W", "--goal", "G", "--members", "Mila", "--plan-file", p];
        assert!(run("b1", &args, &api).unwrap().unwrap_err().contains("--budget is required"));
        assert!(run("b", &["routines"], &api).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }
}
