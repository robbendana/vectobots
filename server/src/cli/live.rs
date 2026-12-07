//! `botctl artifact data` and `botctl artifact feed`: keep a published dashboard live.

use super::Api;

/// Lines for `botctl help`.
pub const HELP: &str = r#"
Live dashboards (the page loads /kit/live.js and draws in MB.live(function (data) { ... })):
  botctl artifact data <id> --json '{"found": 13}'   Send new data; the page changes on the user's screen at once
  botctl artifact data <id> --file data.json         The same, from a JSON file (256 KB at most)
  botctl artifact data <id> --set found=13 [--set ...] Change some values, keep the rest
  botctl artifact feed <id> --script "python3 fetch.py" [--every 15m]
                                                   Refresh by itself: botd runs the command and its JSON output becomes
                                                   the data. No AI cost. From 1m to 1d. Starts after the user OKs it.
  botctl artifact feed <id> --costs                Show the app's own spending; refreshes after every task. No cost.
  botctl artifact feed <id> --bot "<what to update>" --every 1h --budget 1.00
                                                   You are asked to refresh it. Costs money; starts after the user OKs
                                                   the amount, stops at the budget. A higher budget asks again.
  botctl artifact feed <id> --off                  Stop refreshing (the last data stays)
  botctl artifact reply <comment> "<answer>"       Answer a comment the user pinned on your board (60 words at most)"#;

fn json_str(s: &str) -> String {
    serde_json::Value::String(s.to_string()).to_string()
}

fn flag<'a>(args: &[&'a str], name: &str) -> Option<&'a str> {
    args.iter().position(|a| *a == name).and_then(|i| args.get(i + 1)).copied()
}

fn all_flags<'a>(args: &[&'a str], name: &str) -> Vec<&'a str> {
    args.iter().enumerate().filter(|(_, a)| **a == name).filter_map(|(i, _)| args.get(i + 1).copied()).collect()
}

// botctl is built without the server modules, so these small checks are repeated here.
// botd checks everything again.
const MAX_DATA: usize = 256 * 1024;

fn check_data(text: &str) -> Result<serde_json::Value, String> {
    if text.len() > MAX_DATA {
        return Err(format!("That data is over {} KB. Send only what the page shows.", MAX_DATA / 1024));
    }
    let v: serde_json::Value = serde_json::from_str(text.trim()).map_err(|e| format!("That isn't valid JSON: {e}"))?;
    if !(v.is_object() || v.is_array()) {
        return Err("Live data must be a JSON object or list, like {\"total\": 12}.".into());
    }
    Ok(v)
}

fn parse_sets(pairs: &[&str]) -> Result<serde_json::Value, String> {
    use serde_json::Value;
    let mut m = serde_json::Map::new();
    for p in pairs {
        let (k, v) = p.split_once('=').ok_or_else(|| format!("\"{p}\" should look like key=value."))?;
        if k.trim().is_empty() {
            return Err(format!("\"{p}\" has no key."));
        }
        let val = match serde_json::from_str::<Value>(v.trim()) {
            Ok(x @ (Value::Number(_) | Value::Bool(_) | Value::Null)) => x,
            _ => Value::String(v.trim().to_string()),
        };
        m.insert(k.trim().to_string(), val);
    }
    Ok(Value::Object(m))
}

fn parse_every(s: &str) -> Result<i64, String> {
    let t = s.trim().to_lowercase();
    let n = t.trim_end_matches(['m', 'h', 'd']);
    match n.trim().parse::<i64>() {
        Ok(x) if x > 0 => Ok(x),
        _ => Err(format!("\"{s}\" isn't a time. Use 15m, 2h or 1d.")),
    }
}

fn check_id(id: &str) -> Result<i64, String> {
    id.trim().parse::<i64>().map_err(|_| format!("\"{id}\" isn't an artifact number. Use `botctl artifact list` to find it."))
}

/// The body for `artifact data`. `read` reads a file (so tests can fake it).
pub fn data_body(bot: &str, id: &str, args: &[&str], read: &dyn Fn(&str) -> Result<String, String>) -> Result<String, String> {
    let id = check_id(id)?;
    let sets = all_flags(args, "--set");
    let (text, merge) = if let Some(j) = flag(args, "--json") {
        (j.to_string(), args.contains(&"--merge"))
    } else if let Some(f) = flag(args, "--file") {
        (read(f)?, args.contains(&"--merge"))
    } else if !sets.is_empty() {
        (parse_sets(&sets)?.to_string(), true)
    } else {
        return Err("Send the data with --json '{...}', --file data.json or --set key=value.".into());
    };
    let data = check_data(&text)?;
    Ok(format!("{{\"from\":{},\"id\":{id},\"data\":{data},\"merge\":{merge}}}", json_str(bot)))
}

/// The body for `artifact feed`.
pub fn feed_body(bot: &str, id: &str, args: &[&str]) -> Result<String, String> {
    let id = check_id(id)?;
    let (mode, run) = if args.contains(&"--off") {
        ("off", "")
    } else if args.contains(&"--costs") {
        ("costs", "")
    } else if let Some(s) = flag(args, "--script") {
        ("script", s)
    } else if let Some(b) = flag(args, "--bot") {
        ("bot", b)
    } else {
        return Err("Pick one: --script \"<command>\", --costs, --bot \"<what to update>\" or --off.".into());
    };
    let mut body = format!("{{\"from\":{},\"id\":{id},\"mode\":\"{mode}\",\"run\":{}", json_str(bot), json_str(run));
    if let Some(e) = flag(args, "--every") {
        parse_every(e)?;
        body += &format!(",\"every\":{}", json_str(e));
    }
    if let Some(b) = flag(args, "--budget") {
        let v: f64 = b.trim().trim_start_matches('$').parse().map_err(|_| format!("\"{b}\" isn't an amount. Use --budget 1.00."))?;
        body += &format!(",\"budget\":{v}");
    }
    body.push('}');
    Ok(body)
}

/// The body for `artifact reply`. The answer may come as one argument or as several words.
pub fn reply_body(bot: &str, comment: &str, text: &[&str]) -> Result<String, String> {
    let cid: i64 = comment.trim().trim_start_matches('#').parse().map_err(|_| format!("\"{comment}\" isn't a comment number."))?;
    let t = text.join(" ");
    let t = t.trim();
    if t.is_empty() {
        return Err("Write the answer after the comment number.".into());
    }
    if t.split_whitespace().count() > 60 {
        return Err("Keep the answer to 60 words. Put more into a new version.".into());
    }
    Ok(format!("{{\"from\":{},\"comment\":{cid},\"text\":{}}}", json_str(bot), json_str(t)))
}

fn read_file(p: &str) -> Result<String, String> {
    let meta = std::fs::metadata(p).map_err(|e| format!("Can't read {p}: {e}"))?;
    if meta.len() as usize > MAX_DATA {
        return Err(format!("{p} is over {} KB.", MAX_DATA / 1024));
    }
    std::fs::read_to_string(p).map_err(|e| format!("Can't read {p}: {e}"))
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["artifact", "data", id, more @ ..] => Some(data_body(bot, id, more, &read_file).and_then(|b| api("POST", "/api/artifact/data", Some(b)))),
        ["artifact", "feed", id, more @ ..] => Some(feed_body(bot, id, more).and_then(|b| api("POST", "/api/artifact/feed", Some(b)))),
        ["artifact", "reply", comment, text @ ..] => Some(reply_body(bot, comment, text).and_then(|b| api("POST", "/api/artifact/comment-reply", Some(b)))),
        ["artifact", "reply"] => Some(Err("Give the comment number and your answer: `botctl artifact reply 14 \"Done, it is bigger now.\"`.".into())),
        ["artifact", "data" | "feed"] => Some(Err("Give the artifact number: `botctl artifact data 12 --json '{...}'`.".into())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_file(_: &str) -> Result<String, String> {
        Err("no".into())
    }

    #[test]
    fn data_from_json_file_and_sets() {
        assert_eq!(data_body("b1", "12", &["--json", "{\"a\":1}"], &no_file).unwrap(), "{\"from\":\"b1\",\"id\":12,\"data\":{\"a\":1},\"merge\":false}");
        assert_eq!(data_body("b1", "12", &["--file", "d.json"], &|_| Ok("[1,2]".into())).unwrap(), "{\"from\":\"b1\",\"id\":12,\"data\":[1,2],\"merge\":false}");
        assert_eq!(data_body("b1", "12", &["--set", "found=13", "--set", "who=Scout"], &no_file).unwrap(), "{\"from\":\"b1\",\"id\":12,\"data\":{\"found\":13,\"who\":\"Scout\"},\"merge\":true}");
        assert!(data_body("b1", "x", &["--json", "{}"], &no_file).is_err());
        assert!(data_body("b1", "12", &[], &no_file).is_err());
        assert!(data_body("b1", "12", &["--json", "7"], &no_file).is_err());
    }

    #[test]
    fn replies_name_the_comment() {
        assert_eq!(reply_body("b1", "14", &["Done,", "it", "is", "bigger."]).unwrap(), "{\"from\":\"b1\",\"comment\":14,\"text\":\"Done, it is bigger.\"}");
        assert_eq!(reply_body("b1", "#7", &["Ok"]).unwrap(), "{\"from\":\"b1\",\"comment\":7,\"text\":\"Ok\"}");
        assert!(reply_body("b1", "x", &["Ok"]).is_err());
        assert!(reply_body("b1", "7", &[]).is_err());
        let long = vec!["w"; 61];
        assert!(reply_body("b1", "7", &long).is_err());
    }

    #[test]
    fn feed_modes() {
        assert_eq!(feed_body("b1", "3", &["--script", "python3 f.py", "--every", "5m"]).unwrap(), "{\"from\":\"b1\",\"id\":3,\"mode\":\"script\",\"run\":\"python3 f.py\",\"every\":\"5m\"}");
        assert_eq!(feed_body("b1", "3", &["--bot", "refresh", "--every", "1h", "--budget", "$1.50"]).unwrap(), "{\"from\":\"b1\",\"id\":3,\"mode\":\"bot\",\"run\":\"refresh\",\"every\":\"1h\",\"budget\":1.5}");
        assert_eq!(feed_body("b1", "3", &["--off"]).unwrap(), "{\"from\":\"b1\",\"id\":3,\"mode\":\"off\",\"run\":\"\"}");
        assert!(feed_body("b1", "3", &["--costs"]).unwrap().contains("\"costs\""));
        assert!(feed_body("b1", "3", &[]).is_err());
        assert!(feed_body("b1", "3", &["--script", "x", "--every", "soon"]).is_err());
        assert!(feed_body("b1", "3", &["--bot", "x", "--budget", "lots"]).is_err());
    }
}
