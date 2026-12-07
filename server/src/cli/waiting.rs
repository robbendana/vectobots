//! `botctl` commands for the waiting module. See megabots-master-spec.md, Part 2.

use super::Api;
use serde_json::{json, Value};

/// Lines for `botctl help`.
pub const HELP: &str = r#"
Waiting list (what waits on the user, and what you wait on others for):
  botctl waiting add "<title>" [--deadline "tomorrow 5pm"] [--blocking] [--money] [--detail "<why>"]
                                                   Something only the user can do or decide
  botctl waiting others "<who>" "<what>" [--deadline "Fri 9am"]
                                                   You are waiting on someone else
  botctl waiting done <id>                         Close one of your items
  botctl waiting park <id>                         Put one of your items aside for later (it stops showing as needing the user)
  botctl waiting list                              Open, waiting-on-others and parked items
  botctl briefing-data                             Facts for the morning briefing, as compact text
  Deadlines: "tomorrow 5pm", "Fri 9am", "in 3 hours", "2026-11-20". Parked items are never asked again."#;

/// Splits `--flag value` pairs and bare `--switch`es from positional words.
fn split<'a>(args: &[&'a str]) -> (Vec<&'a str>, Vec<(&'a str, Option<&'a str>)>) {
    let (mut pos, mut flags) = (vec![], vec![]);
    let mut i = 0;
    while i < args.len() {
        let a = args[i];
        if let Some(name) = a.strip_prefix("--") {
            if matches!(name, "deadline" | "detail") {
                flags.push((name, args.get(i + 1).copied()));
                i += 1;
            } else {
                flags.push((name, None));
            }
        } else {
            pos.push(a);
        }
        i += 1;
    }
    (pos, flags)
}

fn flag<'a>(flags: &[(&'a str, Option<&'a str>)], name: &str) -> Option<&'a str> {
    flags.iter().find(|(n, _)| *n == name).and_then(|(_, v)| *v)
}

fn has(flags: &[(&str, Option<&str>)], name: &str) -> bool {
    flags.iter().any(|(n, _)| *n == name)
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["briefing-data"] => Some(api("GET", "/api/briefing-data", None).and_then(|b| briefing_text(&b))),
        ["waiting", "list"] => Some(api("GET", "/api/waiting", None).and_then(|b| list_text(&b))),
        ["waiting", "done", id] => {
            let Ok(id) = id.parse::<i64>() else { return Some(Err("Give the item's number, like: botctl waiting done 12".into())) };
            let body = json!({ "from": bot, "action": "done" }).to_string();
            Some(api("POST", &format!("/api/waiting/{id}"), Some(body)).map(|_| format!("Item {id} is closed.")))
        }
        ["waiting", "park", id] => {
            let Ok(id) = id.parse::<i64>() else { return Some(Err("Give the item's number, like: botctl waiting park 12".into())) };
            let body = json!({ "from": bot, "action": "park" }).to_string();
            Some(api("POST", &format!("/api/waiting/{id}"), Some(body)).map(|_| format!("Item {id} is set aside for later.")))
        }
        ["waiting", "add", rest @ ..] => {
            let (pos, flags) = split(rest);
            let Some(title) = pos.first() else { return Some(Err("Usage: botctl waiting add \"<title>\" [--deadline ...] [--blocking] [--money]".into())) };
            let mut body = json!({ "from": bot, "kind": "decision", "title": title, "blocking": has(&flags, "blocking"), "money": has(&flags, "money") });
            if let Some(d) = flag(&flags, "deadline") {
                body["deadline"] = json!(d);
            } else if has(&flags, "deadline") {
                return Some(Err("--deadline needs a value, like --deadline \"tomorrow 5pm\"".into()));
            }
            if let Some(d) = flag(&flags, "detail") {
                body["detail"] = json!(d);
            }
            Some(api("POST", "/api/waiting", Some(body.to_string())).map(|r| added(&r, "Added to the waiting list")))
        }
        ["waiting", "others", rest @ ..] => {
            let (pos, flags) = split(rest);
            let (Some(who), Some(what)) = (pos.first(), pos.get(1)) else {
                return Some(Err("Usage: botctl waiting others \"<who>\" \"<what>\" [--deadline ...]".into()));
            };
            let mut body = json!({ "from": bot, "kind": "others", "who": who, "title": what });
            if let Some(d) = flag(&flags, "deadline") {
                body["deadline"] = json!(d);
            }
            Some(api("POST", "/api/waiting", Some(body.to_string())).map(|r| added(&r, "Noted: waiting on others")))
        }
        ["waiting", ..] => Some(Err("Unknown waiting command. Run `botctl help`.".into())),
        _ => None,
    }
}

fn added(resp: &str, what: &str) -> String {
    let id = serde_json::from_str::<Value>(resp).ok().and_then(|v| v["id"].as_i64());
    match id {
        Some(id) => format!("{what} (item {id}). Close it later with: botctl waiting done {id}"),
        None => format!("{what}."),
    }
}

fn when_text(ms: Option<i64>) -> String {
    let Some(ms) = ms else { return String::new() };
    let secs = ms / 1000;
    // Days since epoch to a calendar date (UTC, civil-from-days).
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(" (due {y:04}-{m:02}-{d:02} {:02}:{:02} UTC)", rem / 3600, rem % 3600 / 60)
}

fn line(it: &Value) -> String {
    let flags = [("blocking", " [blocking]"), ("moneyOrJob", " [money or job]")]
        .iter()
        .filter(|(k, _)| it[k] == json!(true))
        .map(|(_, s)| *s)
        .collect::<String>();
    let who = it["who"].as_str().map(|w| format!(" from {w}")).unwrap_or_default();
    let outcome = if it["status"] == "parked" { format!(" [parked: {}]", it["outcome"].as_str().unwrap_or("parked")) } else { String::new() };
    format!(
        "- #{} {}: {} ({}{who}){}{flags}{outcome}",
        it["id"],
        it["bot"].as_str().unwrap_or("?"),
        it["title"].as_str().unwrap_or(""),
        it["kind"].as_str().unwrap_or(""),
        when_text(it["deadlineAt"].as_i64()),
    )
}

fn section(title: &str, items: &Value) -> String {
    let a = items.as_array().cloned().unwrap_or_default();
    if a.is_empty() {
        return format!("{title}: nothing\n");
    }
    format!("{title}:\n{}\n", a.iter().map(line).collect::<Vec<_>>().join("\n"))
}

fn list_text(body: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "The server sent an unreadable answer.".to_string())?;
    Ok(format!(
        "{}{}{}",
        section("Waiting on the user", &v["open"]),
        section("Waiting on others", &v["others"]),
        section("Parked (never ask again)", &v["parked"])
    ))
}

fn briefing_text(body: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(body).map_err(|_| "The server sent an unreadable answer.".to_string())?;
    let mut out = String::from("BRIEFING DATA (the open list is already in priority order)\n\n");
    out += &section("Needs the user", &v["open"]);
    out += &section("Waiting on others", &v["others"]);
    out += &format!("Parked items: {}\n\n", v["parkedCount"]);
    let r = &v["routines"];
    if r["available"] == json!(true) {
        let failed = r["failed"].as_array().cloned().unwrap_or_default();
        let ran = r["ran"].as_array().cloned().unwrap_or_default();
        let nothing = ran.iter().filter(|x| x["outcome"] == "nothing").count();
        out += &format!("Routines in the last 24 hours: {} ran ({} with nothing new), {} failed\n", ran.len(), nothing, failed.len());
        for f in &failed {
            out += &format!("- FAILED: {} / {} {}\n", f["bot"].as_str().unwrap_or("?"), f["routine"].as_str().unwrap_or("?"), f["note"].as_str().unwrap_or(""));
        }
    } else {
        out += "Routines in the last 24 hours: no run history yet\n";
    }
    out += "\nActivity in the last 24 hours:\n";
    let act = v["activity"].as_array().cloned().unwrap_or_default();
    if act.is_empty() {
        out += "- nothing recorded\n";
    }
    for a in act {
        let kinds = a["kinds"].as_object().map(|k| k.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        out += &format!("- {}: {} events ({kinds})\n", a["bot"].as_str().unwrap_or("?"), a["total"]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(method: &str, path: &str, body: Option<String>) -> Result<String, String> {
        match (method, path) {
            ("POST", "/api/waiting") => {
                let b: Value = serde_json::from_str(&body.unwrap()).unwrap();
                assert_eq!(b["from"], "bot1");
                Ok(json!({ "id": 7 }).to_string())
            }
            ("GET", "/api/briefing-data") => Ok(json!({
                "open": [{ "id": 1, "bot": "Anchor", "title": "Sign the form", "kind": "decision", "blocking": true, "deadlineAt": 1_794_844_800_000i64 }],
                "others": [], "parkedCount": 2,
                "routines": { "available": false, "ran": [], "failed": [] },
                "activity": [{ "bot": "Anchor", "total": 3, "kinds": { "task_done": 3 } }],
            }).to_string()),
            _ => Err("no".into()),
        }
    }

    #[test]
    fn add_parses_flags() {
        let r = run("bot1", &["waiting", "add", "Sign it", "--deadline", "Fri 9am", "--blocking"], &fake).unwrap().unwrap();
        assert!(r.contains("item 7"), "{r}");
        assert!(run("bot1", &["waiting", "add"], &fake).unwrap().is_err());
        assert!(run("bot1", &["routines"], &fake).is_none());
    }

    #[test]
    fn briefing_prints_compact_text() {
        let r = run("bot1", &["briefing-data"], &fake).unwrap().unwrap();
        assert!(r.contains("#1 Anchor: Sign the form"));
        assert!(r.contains("[blocking]"));
        assert!(r.contains("due 2026-11-16 16:00 UTC"));
        assert!(r.contains("no run history yet"));
        assert!(r.contains("Anchor: 3 events"));
    }
}
