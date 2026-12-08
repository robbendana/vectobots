//! `botctl`: the CLI Bots use for routines, other Bots, and handing their screen to the user. Works with any harness,
//! because every harness can run a shell command. Talks to botd over local HTTP.
//! No dependencies: a tiny HTTP/1.0 client over a TCP socket.

#[path = "../cli/agy.rs"]
mod agy;
#[path = "../cli/mcp_bridge.rs"]
mod mcp_bridge;
#[path = "../cli/mod.rs"]
mod cli;
#[path = "../product.rs"]
mod product;

use std::io::{Read, Write};
use std::net::TcpStream;

const HELP: &str = r#"botctl: manage your routines (scheduled tasks).

  botctl routines                                  List your routines
  botctl routine add "<name>" "<cron>" "<what to do>"
  botctl routine rm <id>                           Delete a routine
  botctl routine pause <id> | resume <id>
  botctl bots                                      List all Bots
  botctl ask "<Bot name or id>" "<message>"        Ask another Bot; prints its reply
  botctl handoff "<what you need>"                 Ask the user to take control of your screen; waits for "Done"
  botctl wait-screen                               While the user has control of your screen, wait until they give it back
  botctl login-form "<name>" "<https login URL>"   Ask the user to save a login privately; waits
  botctl login-1password "<item name>"             Get a login from the user's 1Password vault for Bots
  botctl vault-new "<https site>" "<user name>" ["<name>"]  Add a new password to the Vault. The Vault makes it; you never see it
  botctl vault-login "<name or site>" ["<user name>"]  Get a saved Vault password ready to sign in with; you never see it
  botctl vault-list                                Names and sites in the Vault (never passwords)
  botctl review                                    (Used by the harness hook, not by you) checks a tool call

Cron has 5 fields in the server's local time: minute hour day month weekday.
  "30 7 * * *"    every day at 07:30
  "0 9 * * 1-5"   weekdays at 09:00
  "*/15 * * * *"  every 15 minutes
When a routine fires, you get "<what to do>" as a message and your reply goes to the user's chat.
Confirm the schedule with the user in plain words.

`ask`, `handoff` and `wait-screen` can take minutes: run them with a long command timeout (10 minutes).
If the other Bot takes longer, its reply arrives later as a new message."#;

fn api(method: &str, path: &str, body: Option<String>) -> Result<String, String> {
    let (Ok(base), Ok(token)) = (std::env::var("BOT_API"), std::env::var("BOT_TOKEN")) else {
        return Err("botctl only works inside a Bot run (BOT_API and BOT_TOKEN are missing).".into());
    };
    let addr = base.trim_start_matches("http://").trim_end_matches('/');
    let mut s = TcpStream::connect(addr).map_err(|e| format!("Can't reach the server: {e}"))?;
    let body = body.unwrap_or_default();
    // Which Bot is asking: the server uses it to apply the seat rules while this Bot works for a team member.
    let bot_id: String = std::env::var("BOT_ID").unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    let req = format!(
        "{method} {path} HTTP/1.0\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nX-Bot-Id: {bot_id}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    s.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    let mut res = String::new();
    s.read_to_string(&mut res).map_err(|e| e.to_string())?;
    let (head, body) = res.split_once("\r\n\r\n").unwrap_or((&res, ""));
    let code: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    if (200..300).contains(&code) {
        Ok(body.to_string())
    } else {
        // Pull "error" out of {"error":"..."} without a JSON library.
        let msg = body.split("\"error\":\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or(body);
        Err(format!("{msg} (HTTP {code})"))
    }
}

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
    out + "\""
}

fn run(args: &[String]) -> Result<String, String> {
    let bot = std::env::var("BOT_ID").unwrap_or_default();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["routines"] | ["routine", "list"] => api("GET", &format!("/api/bots/{bot}/routines"), None),
        ["routine", "add", name, cron, what] => {
            let body = format!("{{\"name\":{},\"cron\":{},\"instruction\":{}}}", json_str(name), json_str(cron), json_str(what));
            api("POST", &format!("/api/bots/{bot}/routines"), Some(body)).map(|_| format!("Added routine \"{name}\" ({cron})."))
        }
        ["routine", "rm" | "delete", id] => api("DELETE", &format!("/api/routines/{id}?from={bot}"), None).map(|_| "Deleted.".into()),
        ["routine", cmd @ ("pause" | "resume"), id] => {
            let body = format!("{{\"enabled\":{},\"from\":{}}}", *cmd == "resume", json_str(&bot));
            api("PATCH", &format!("/api/routines/{id}"), Some(body)).map(|_| if *cmd == "pause" { "Paused." } else { "Resumed." }.into())
        }
        ["bots"] => api("GET", "/api/bots", None),
        ["ask", to, message] => {
            let body = format!("{{\"from\":{},\"to\":{},\"text\":{}}}", json_str(&bot), json_str(to), json_str(message));
            api("POST", "/api/ask", Some(body))
        }
        ["handoff", text] => {
            let body = format!("{{\"from\":{},\"text\":{}}}", json_str(&bot), json_str(text));
            api("POST", "/api/handoff", Some(body))
        }
        ["review"] => Ok(review(&bot, false)),
        ["review", "--format", fmt] => Ok(review(&bot, *fmt == "agy")),
        ["agy-system"] => Ok(agy::handle_system_hook()),
        // Used by the harness (MCP headersHelper) to reach plugins through botd. Bots can't run it themselves.
        ["mcp-headers"] => {
            let token = std::env::var("BOT_TOKEN").map_err(|_| "BOT_TOKEN is missing".to_string())?;
            Ok(format!("{{\"Authorization\":{}}}", json_str(&format!("Bearer {token}"))))
        }
        // Used by Antigravity and Codex to reach botd's HTTP MCP proxy over stdio without exposing BOT_TOKEN on disk.
        ["mcp-bridge", url] => mcp_bridge::run(url).map(|_| String::new()),
        ["wait-screen"] => api("POST", "/api/wait-screen", Some(format!("{{\"from\":{}}}", json_str(&bot)))),
        ["login-form", name, url] => {
            let body = format!("{{\"from\":{},\"name\":{},\"url\":{}}}", json_str(&bot), json_str(name), json_str(url));
            api("POST", "/api/login-form", Some(body))
        }
        ["vault-new", site, username] | ["vault-new", site, username, _] => {
            let name = a.get(3).copied().unwrap_or("");
            let body = format!("{{\"from\":{},\"site\":{},\"username\":{},\"name\":{}}}", json_str(&bot), json_str(site), json_str(username), json_str(name));
            api("POST", "/api/vault-new", Some(body))
        }
        ["vault-login", login] | ["vault-login", login, _] => {
            let user = a.get(2).copied().unwrap_or("");
            let body = format!("{{\"from\":{},\"login\":{},\"user\":{}}}", json_str(&bot), json_str(login), json_str(user));
            api("POST", "/api/vault-login", Some(body))
        }
        ["vault-list"] => api("POST", "/api/vault-list", Some(format!("{{\"from\":{}}}", json_str(&bot)))),
        ["login-1password" | "login-1p", item] => {
            let body = format!("{{\"from\":{},\"item\":{}}}", json_str(&bot), json_str(item));
            api("POST", "/api/login-1password", Some(body))
        }
        _ => match cli::run(&bot, &a, &api) {
            Some(r) => r,
            None => Ok(help_text()),
        },
    }
}

/// What `botctl help` prints: the product's name, the built-in commands, then each module's.
fn help_text() -> String {
    format!("{} Bot command line.\n{HELP}\n\n{}", product::PRODUCT, cli::help())
}

fn collect_bash_scripts(cmd: &str) -> serde_json::Map<String, serde_json::Value> {
    let mut scripts = serde_json::Map::new();
    for w in cmd.split_whitespace() {
        let w = w.trim_matches(|c| matches!(c, '\'' | '"' | ';' | '&' | '(' | ')'));
        if [".py", ".js", ".mjs", ".cjs", ".ts", ".sh", ".rb", ".pl", ".php"].iter().any(|e| w.ends_with(e))
            && let Ok(meta) = std::fs::metadata(w)
            && meta.is_file()
            && let Ok(bytes) = std::fs::read(w)
        {
            scripts.insert(w.to_string(), serde_json::json!(String::from_utf8_lossy(&bytes[..bytes.len().min(100_000)]).to_string()));
        }
    }
    scripts
}

/// The harness's pre-tool hook: reads the tool call as JSON on stdin and prints the decision
/// for the hook. Looks at the Bot's browser first, so the server can see which button a
/// click hits. Fails closed: if anything goes wrong, the tool call is denied.
fn review(bot: &str, force_agy: bool) -> String {
    use serde_json::{json, Value};
    let mut raw = String::new();
    if std::io::stdin().read_to_string(&mut raw).is_err() {
        return agy::format_decision(force_agy, "deny", "Couldn't read the tool call to check it.");
    }
    let call = match agy::parse_review_input(&raw, force_agy) {
        Ok(c) => c,
        Err((is_agy, msg)) => return agy::format_decision(is_agy, "deny", &msg),
    };
    let mut facts = if call.tool == "Bash" { browser_facts(call.input["command"].as_str().unwrap_or("")) } else { json!({}) };
    if call.tool == "Bash" {
        let scripts = collect_bash_scripts(call.input["command"].as_str().unwrap_or(""));
        if !scripts.is_empty() {
            facts["scripts"] = Value::Object(scripts);
        }
    }
    let body = json!({ "from": bot, "tool": call.tool, "input": call.input, "facts": facts }).to_string();
    match api("POST", "/api/review", Some(body)) {
        Ok(out) => match serde_json::from_str::<Value>(&out) {
            Ok(v) if v["decision"] == "allow" => agy::format_decision(call.is_agy, "allow", v["reason"].as_str().unwrap_or("")),
            Ok(v) => agy::format_decision(call.is_agy, "deny", v["reason"].as_str().unwrap_or("Not allowed.")),
            Err(_) => agy::format_decision(call.is_agy, "deny", "The approval check gave an unreadable answer."),
        },
        Err(e) => agy::format_decision(call.is_agy, "deny", &format!("The approval check failed, so this was not done: {e}")),
    }
}

/// For `agent-browser` commands: the page URL, the text of each clicked element, and the
/// focused element when pressing Enter. Best effort; missing facts make the server ask.
fn browser_facts(cmd: &str) -> serde_json::Value {
    use serde_json::json;
    if !cmd.contains("agent-browser") {
        return json!({});
    }
    let words: Vec<String> = cmd.split_whitespace().map(|w| w.trim_matches(|c| c == '\'' || c == '"' || c == ';').to_string()).collect();
    let mut labels = serde_json::Map::new();
    let mut types = serde_json::Map::new();
    let mut wants_focus = false;
    for (i, w) in words.iter().enumerate() {
        if w != "agent-browser" {
            continue;
        }
        let rest: Vec<&String> = words[i + 1..].iter().take_while(|x| x.as_str() != "agent-browser").filter(|x| !x.starts_with('-')).collect();
        match rest.first().map(|s| s.as_str()) {
            Some("click" | "dblclick" | "tap") => {
                if let Some(t) = rest.get(1)
                    && let Some(text) = run_browser(&["get", "text", t]) {
                        let text = if text.trim().is_empty() { run_browser(&["get", "attr", t, "aria-label"]).unwrap_or_default() } else { text };
                        labels.insert(t.to_string(), json!(text.trim().chars().take(200).collect::<String>()));
                    }
            }
            // Reading a field's value: find out what kind of field it is, so a password is never printed.
            Some("get") if rest.get(1).is_some_and(|w| w.as_str() == "value") || (rest.get(1).is_some_and(|w| w.as_str() == "attr") && rest.get(3).is_some_and(|w| w.eq_ignore_ascii_case("value"))) => {
                if let Some(t) = rest.get(2)
                    && let Some(kind) = run_browser(&["get", "attr", t, "type"]) {
                        types.insert(t.to_string(), json!(if kind.is_empty() || kind == "null" { "text".to_string() } else { kind }));
                    }
            }
            Some("press" | "keyboard" | "keydown") => wants_focus = true,
            _ => {}
        }
    }
    let focused = if wants_focus {
        run_browser(&["eval", "(()=>{const e=document.activeElement;if(!e)return '';return [e.tagName,e.type||'',e.getAttribute('role')||'',e.name||'',e.placeholder||'',e.getAttribute('aria-label')||''].join('|')})()"])
    } else {
        None
    };
    json!({ "labels": labels, "types": types, "url": run_browser(&["get", "url"]), "focused": focused })
}

/// Runs one read-only `agent-browser` command with a 5 second limit.
fn run_browser(args: &[&str]) -> Option<String> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let mut child = Command::new("agent-browser").args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if start.elapsed() > Duration::from_secs(5) => {
                let _ = child.kill();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    let mut out = String::new();
    child.stdout.take()?.read_to_string(&mut out).ok()?;
    Some(out.trim().trim_matches('"').to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(out) => {
            if !out.is_empty() {
                println!("{out}");
            }
        }
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn help_names_the_product_from_the_one_constant() {
        let h = super::help_text();
        assert!(h.contains(super::product::PRODUCT), "botctl help should name the product");
        assert!(!h.to_lowercase().replace(' ', "").contains("megabots"), "botctl help should not use the old name");
        assert_eq!(h.to_lowercase().replace(' ', "").matches("vectobots").count(), h.matches(super::product::PRODUCT).count(), "no other spelling of the name");
    }
}
