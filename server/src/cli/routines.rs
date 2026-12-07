//! `botctl` commands for the routines module. See megabots-master-spec.md, Part 2.
//! `routine add / rm / pause / resume` and `routines` live in botctl itself.

use super::Api;
use serde_json::Value;

/// Lines for `botctl help`, like: "  botctl routines ...   What it does".
pub const HELP: &str = "  botctl routine history <id>           How a routine did lately (ok, nothing, failed)
  botctl routine urgent <id> on|off     Let a routine ignore quiet hours (only if Rob must hear it at night)
  botctl routine templates              Ready-made routines Rob can start from";

fn json_str(s: &str) -> String {
    Value::String(s.to_string()).to_string()
}

fn when(ms: i64) -> String {
    let secs = ms / 1000;
    let (d, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (UTC).
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year}-{month:02}-{day:02} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}

fn history_text(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let runs = v["runs"].as_array().cloned().unwrap_or_default();
    if runs.is_empty() {
        return "No runs yet.".into();
    }
    runs.iter()
        .map(|r| {
            let note = r["note"].as_str().filter(|n| !n.is_empty()).map(|n| format!(" - {n}")).unwrap_or_default();
            let manual = if r["manual"] == true { " (run now)" } else { "" };
            format!("{}  {}{manual}{note}", when(r["started_at"].as_i64().unwrap_or(0)), r["outcome"].as_str().unwrap_or("?"))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn templates_text(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|t| format!("{}  {} ({})\n    {}", t["id"].as_str().unwrap_or(""), t["name"].as_str().unwrap_or(""), t["schedule"].as_str().unwrap_or(""), t["about"].as_str().unwrap_or("")))
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    match args {
        ["routine", "history", id] => Some(api("GET", &format!("/api/routines/{id}/history?limit=20"), None).map(|b| history_text(&b))),
        ["routine", "templates"] => Some(api("GET", "/api/routine-templates", None).map(|b| templates_text(&b))),
        ["routine", "urgent", id, state @ ("on" | "off")] => {
            let body = format!("{{\"from\":{},\"urgent\":{}}}", json_str(bot), *state == "on");
            Some(api("PUT", &format!("/api/routines/{id}/urgent"), Some(body)).map(|_| {
                if *state == "on" { "Marked urgent: it ignores quiet hours." } else { "Back to normal: quiet hours apply." }.to_string()
            }))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(when(0), "1970-01-01 00:00 UTC");
        assert_eq!(when(1_794_816_000_000), "2026-11-16 08:00 UTC");
    }

    #[test]
    fn history_lines() {
        let body = r#"{"runs":[{"started_at":0,"outcome":"nothing","manual":true,"note":null},{"started_at":0,"outcome":"failed","note":"Boom"}]}"#;
        let t = history_text(body);
        assert!(t.contains("nothing (run now)"));
        assert!(t.contains("failed - Boom"));
        assert_eq!(history_text(r#"{"runs":[]}"#), "No runs yet.");
    }

    #[test]
    fn unknown_commands_are_not_ours() {
        let api: Api = &|_, _, _| Err("no".into());
        assert!(run("b", &["routine", "add", "a", "b", "c"], api).is_none());
        assert!(run("b", &["routine", "urgent", "x", "maybe"], api).is_none());
    }
}
