//! `botctl draft` commands. See megabots-master-spec.md, Part 2 (WP7).

use super::Api;

/// Lines for `botctl help`.
pub const HELP: &str = r#"  botctl draft email --to "<a,b>" [--cc "<c>"] --subject "<s>" --body "<text>" | --body-file <path>
                                                   Show the user an email draft card; waits for Send, Edit or Discard
  botctl draft message --channel "<Slack #x / WhatsApp Lena>" --body "<text>" | --body-file <path>
                                                   Same for a chat message
  botctl draft sent <card id>                      After you sent an approved draft, mark its card Sent"#;

const MAX_FILE: u64 = 100_000;

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The value after `--flag`, if given.
fn flag<'a>(args: &[&'a str], name: &str) -> Option<&'a str> {
    args.iter().position(|a| *a == name).and_then(|i| args.get(i + 1)).copied()
}

/// Builds the request body for `draft email|message`. Pure, so it can be tested.
pub fn draft_body(bot: &str, args: &[&str], read: &dyn Fn(&str) -> Result<String, String>) -> Result<String, String> {
    let kind = args.first().copied().unwrap_or("");
    let body = match (flag(args, "--body"), flag(args, "--body-file")) {
        (Some(b), _) => b.to_string(),
        (None, Some(p)) => read(p)?,
        _ => return Err("Add --body \"<text>\" or --body-file <path>.".into()),
    };
    let (to, cc, subject) = match kind {
        "email" => (
            flag(args, "--to").ok_or("Add --to \"<address>\".")?,
            flag(args, "--cc").unwrap_or(""),
            flag(args, "--subject").ok_or("Add --subject \"<subject>\".")?,
        ),
        "message" => (flag(args, "--channel").ok_or("Add --channel \"<where it goes>\".")?, "", ""),
        _ => return Err("Use `botctl draft email ...`, `botctl draft message ...` or `botctl draft sent <id>`.".into()),
    };
    Ok(format!(
        "{{\"from\":{},\"kind\":{},\"to\":{},\"cc\":{},\"subject\":{},\"body\":{}}}",
        json_str(bot),
        json_str(kind),
        json_str(to),
        json_str(cc),
        json_str(subject),
        json_str(&body)
    ))
}

fn read_file(p: &str) -> Result<String, String> {
    let md = std::fs::metadata(p).map_err(|_| format!("Can't read {p}."))?;
    if md.len() > MAX_FILE {
        return Err("The body file is too long.".into());
    }
    std::fs::read_to_string(p).map_err(|_| format!("Can't read {p} as text."))
}

pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    let ["draft", rest @ ..] = args else { return None };
    Some(match rest {
        ["sent", id] => api("POST", "/api/draft-sent", Some(format!("{{\"from\":{},\"id\":{}}}", json_str(bot), json_str(id)))),
        ["email" | "message", ..] => draft_body(bot, rest, &read_file).and_then(|b| api("POST", "/api/draft", Some(b))),
        _ => Err("Use `botctl draft email ...`, `botctl draft message ...` or `botctl draft sent <id>`.".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nofile(_: &str) -> Result<String, String> {
        Err("no".into())
    }

    #[test]
    fn builds_email_body() {
        let b = draft_body("bot1", &["email", "--to", "a@b.co", "--subject", "Hi \"you\"", "--body", "Line1\nLine2"], &nofile).unwrap();
        assert!(b.contains("\"kind\":\"email\"") && b.contains("Hi \\\"you\\\"") && b.contains("Line1\\nLine2"));
    }

    #[test]
    fn message_needs_channel_and_body_file_works() {
        assert!(draft_body("b", &["message", "--body", "x"], &nofile).is_err());
        let read = |_: &str| Ok("from file".to_string());
        let b = draft_body("b", &["message", "--channel", "Slack #x", "--body-file", "f.txt"], &read).unwrap();
        assert!(b.contains("from file") && b.contains("Slack #x"));
        assert!(draft_body("b", &["email", "--to", "a@b.co", "--subject", "s"], &nofile).is_err());
    }

    #[test]
    fn ignores_other_commands() {
        let api = |_: &str, _: &str, _: Option<String>| Ok(String::new());
        assert!(run("b", &["routines"], &api).is_none());
    }
}
