//! `botctl` commands for the lanes module: `delegate`, `bot create`, `bot soul`.
//! See megabots-master-spec.md, Part 2 (WP1).

use super::Api;
use serde_json::{json, Value};

/// Lines for `botctl help`.
pub const HELP: &str = r#"  botctl delegate "<Bot>" --ask "<what>" --deliver "<where to put the result>" [--inputs "<files, links>"] [--deadline "<when>"] [--done "<what others already did>"]
                                                   Hand work to another Bot with a full brief; waits for its reply
  botctl bot create "<name>" --title "<title>" --owns "<lane>" --soul-file <path> [--memory-file <path>] [--reports-to "<Bot>"]
                                                   (Primary Bot only) Ask the user to approve a new Bot with its own soul and memory
  botctl bot soul "<Bot>" --file <path>            (Primary Bot only) Ask the user to approve a new soul for a Bot
  botctl bot team --file <team.json>               (Primary Bot only) Propose 1 to 4 Bots (and a sprint) on ONE approval card"#;

const DELEGATE_USAGE: &str = "Usage: botctl delegate \"<Bot>\" --ask \"<what>\" --deliver \"<where to put the result>\" [--inputs \"<where>\"] [--deadline \"<when>\"] [--done \"<what is already done>\"]";
const CREATE_USAGE: &str = "Usage: botctl bot create \"<name>\" --title \"<title>\" --owns \"<lane>\" --soul-file <path> [--memory-file <path>] [--reports-to \"<Bot>\"]";
const SOUL_USAGE: &str = "Usage: botctl bot soul \"<Bot>\" --file <path>";
const TEAM_USAGE: &str = "Usage: botctl bot team --file <team.json>  (JSON: {\"for\", \"project\"?: {\"name\", \"goal\", \"lead\"}, \"bots\": [{\"name\", \"role\", \"lane\", \"soul\", \"ai\"?, \"temper\"?}]})";
/// The most a team file may hold: four souls and their rows.
const TEAM_FILE_MAX: u64 = 100 * 1024;
/// The most a soul or memory file may hold.
const FILE_MAX: u64 = 20 * 1024;

/// Reads `--flag value` pairs (or `--flag=value`). Only the listed flags are allowed.
fn flags(args: &[&str], allowed: &[&str], usage: &str) -> Result<Vec<(String, String)>, String> {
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

fn get<'a>(f: &'a [(String, String)], key: &str) -> Option<&'a str> {
    f.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn read_file(path: &str, what: &str) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Can't read the {what} file {path}: {e}"))?;
    if !meta.is_file() || meta.len() > FILE_MAX {
        return Err(format!("The {what} file must be a file under 20 KB."));
    }
    std::fs::read_to_string(path).map_err(|e| format!("Can't read the {what} file {path}: {e}"))
}

fn delegate(bot: &str, to: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--ask", "--deliver", "--inputs", "--deadline", "--done"], DELEGATE_USAGE)?;
    let need = |k: &str| get(&f, k).filter(|v| !v.trim().is_empty()).ok_or_else(|| format!("--{k} is required.\n{DELEGATE_USAGE}"));
    let body = json!({
        "from": bot, "to": to, "ask": need("ask")?, "deliver": need("deliver")?,
        "inputs": get(&f, "inputs"), "deadline": get(&f, "deadline"), "done": get(&f, "done"),
    });
    api("POST", "/api/lanes/delegate", Some(body.to_string()))
}

fn create(bot: &str, name: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--title", "--owns", "--soul-file", "--memory-file", "--reports-to"], CREATE_USAGE)?;
    let soul = read_file(get(&f, "soul-file").ok_or_else(|| format!("--soul-file is required.\n{CREATE_USAGE}"))?, "soul")?;
    let owns = get(&f, "owns").filter(|v| !v.trim().is_empty()).ok_or_else(|| format!("--owns is required.\n{CREATE_USAGE}"))?;
    let memory = match get(&f, "memory-file") {
        Some(p) => read_file(p, "memory")?,
        None => String::new(),
    };
    let body: Value = json!({
        "from": bot, "name": name, "title": get(&f, "title"), "owns": owns,
        "soul": soul, "memory": memory, "reports_to": get(&f, "reports-to"),
    });
    api("POST", "/api/lanes/bot-create", Some(body.to_string()))
}

fn soul(bot: &str, target: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--file"], SOUL_USAGE)?;
    let text = read_file(get(&f, "file").ok_or_else(|| format!("--file is required.\n{SOUL_USAGE}"))?, "soul")?;
    let body = json!({ "from": bot, "bot": target, "soul": text });
    api("POST", "/api/lanes/bot-soul", Some(body.to_string()))
}

fn team(bot: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let f = flags(rest, &["--file"], TEAM_USAGE)?;
    let path = get(&f, "file").ok_or_else(|| format!("--file is required.\n{TEAM_USAGE}"))?;
    let meta = std::fs::metadata(path).map_err(|e| format!("Can't read the team file {path}: {e}"))?;
    if !meta.is_file() || meta.len() > TEAM_FILE_MAX {
        return Err("The team file must be a file under 100 KB.".into());
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("Can't read the team file {path}: {e}"))?;
    let mut body: Value = serde_json::from_str(&text).map_err(|e| format!("The team file is not valid JSON: {e}\n{TEAM_USAGE}"))?;
    if !body.is_object() {
        return Err(TEAM_USAGE.into());
    }
    body["from"] = json!(bot);
    api("POST", "/api/lanes/bot-team", Some(body.to_string()))
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["delegate", to, rest @ ..] => Some(delegate(bot, to, rest, api)),
        ["delegate"] => Some(Err(DELEGATE_USAGE.into())),
        ["bot", "create", name, rest @ ..] => Some(create(bot, name, rest, api)),
        ["bot", "create"] => Some(Err(CREATE_USAGE.into())),
        ["bot", "soul", target, rest @ ..] => Some(soul(bot, target, rest, api)),
        ["bot", "soul"] => Some(Err(SOUL_USAGE.into())),
        ["bot", "team", rest @ ..] => Some(team(bot, rest, api)),
        ["bot", ..] => Some(Err(format!("{CREATE_USAGE}\n{SOUL_USAGE}\n{TEAM_USAGE}"))),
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
    fn delegate_needs_ask_and_deliver() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        let r = run("b1", &["delegate", "Muse", "--ask", "x"], &api).unwrap();
        assert!(r.unwrap_err().contains("--deliver is required"));
        let r = run("b1", &["delegate", "Muse", "--deliver", "x"], &api).unwrap();
        assert!(r.unwrap_err().contains("--ask is required"));
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn delegate_sends_the_brief_fields() {
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        let args = ["delegate", "Muse", "--ask", "Write it", "--deliver", "A doc", "--inputs", "notes", "--deadline=Friday", "--done", "outline"];
        assert_eq!(run("b1", &args, &api).unwrap().unwrap(), "ok");
        let c = calls.borrow();
        assert_eq!(c[0].1, "/api/lanes/delegate");
        assert_eq!(c[0].2["to"], "Muse");
        assert_eq!(c[0].2["deadline"], "Friday");
        assert_eq!(c[0].2["done"], "outline");
        assert_eq!(c[0].2["from"], "b1");
    }

    #[test]
    fn bad_flags_are_explained() {
        let api = |_: &str, _: &str, _: Option<String>| -> Result<String, String> { Ok(String::new()) };
        let e = run("b", &["delegate", "Muse", "--ask"], &api).unwrap().unwrap_err();
        assert!(e.contains("--ask needs a value"));
        let e = run("b", &["delegate", "Muse", "--wat", "x"], &api).unwrap().unwrap_err();
        assert!(e.contains("Unexpected"));
        assert!(run("b", &["routines"], &api).is_none());
        assert!(run("b", &["bots"], &api).is_none());
    }

    #[test]
    fn create_reads_the_files() {
        let dir = std::env::temp_dir().join(format!("lanes-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let soul = dir.join("soul.md");
        std::fs::write(&soul, "I write.").unwrap();
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        let s = soul.to_str().unwrap();
        let args = ["bot", "create", "Muse", "--title", "Writer", "--owns", "Posts", "--soul-file", s];
        assert!(run("b1", &args, &api).unwrap().is_ok());
        let c = calls.borrow();
        assert_eq!(c[0].1, "/api/lanes/bot-create");
        assert_eq!(c[0].2["soul"], "I write.");
        assert_eq!(c[0].2["name"], "Muse");
        let e = run("b1", &["bot", "create", "Muse", "--owns", "x", "--soul-file", "/nope/missing.md"], &api).unwrap().unwrap_err();
        assert!(e.contains("Can't read the soul file"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn team_sends_the_file_as_json() {
        let dir = std::env::temp_dir().join(format!("lanes-team-cli-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("team.json");
        std::fs::write(&file, r#"{"for":"Launch","bots":[{"name":"Ada","role":"Writer","lane":"Posts","soul":"I write."}]}"#).unwrap();
        let calls = RefCell::new(vec![]);
        let api = recorder(&calls);
        assert!(run("b1", &["bot", "team", "--file", file.to_str().unwrap()], &api).unwrap().is_ok());
        let c = calls.borrow();
        assert_eq!(c[0].1, "/api/lanes/bot-team");
        assert_eq!((c[0].2["from"].as_str(), c[0].2["bots"][0]["name"].as_str()), (Some("b1"), Some("Ada")));
        std::fs::write(&file, "not json").unwrap();
        assert!(run("b1", &["bot", "team", "--file", file.to_str().unwrap()], &api).unwrap().unwrap_err().contains("not valid JSON"));
        assert!(run("b1", &["bot", "team"], &api).unwrap().unwrap_err().contains("--file is required"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
