//! Spoken turns in a group chat: a quick reply instead of a full Bot run.
//!
//! A turn the owner spoke (the page marks it) does not wake a Bot's whole working setup (tools, files, thousands of tokens of
//! context). The Bot answers from a short card instead, in one fast call to the AI: its name and manner, a few lines about
//! it, the last few messages, the new message. The answer goes through the same rules as a typed turn (who runs, one tag,
//! 40 words, the turn limit), so the chat looks the same.
//!
//! If the card says the request needs real work, the Bot says "On it" at once and the normal full run starts for the same
//! message; its result arrives later as the second line. If anything goes wrong (no key, a slow or failed call, an answer
//! that makes no sense) the full run starts instead, so a spoken turn is never lost.

use super::*;
use std::collections::HashSet;

/// Turns the owner spoke. Kept in memory: a turn is over in minutes, and after a restart the full run is the safe path.
static VOICE_TURNS: Mutex<Option<HashSet<i64>>> = Mutex::new(None);

pub(super) fn mark_turn(turn_id: i64) {
    let mut s = VOICE_TURNS.lock().unwrap_or_else(|e| e.into_inner());
    let set = s.get_or_insert_with(HashSet::new);
    if set.len() > 200 {
        set.clear();
    }
    set.insert(turn_id);
}

/// Runs whose Bot already said "On it" out loud: a promise made is kept, so such a run still starts after the turn moved on (the owner spoke again).
static PROMISED: Mutex<Option<HashSet<i64>>> = Mutex::new(None);

pub(super) fn promised(mid: i64) -> bool {
    PROMISED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&mid))
}

fn promise(mid: i64) {
    let mut s = PROMISED.lock().unwrap_or_else(|e| e.into_inner());
    let set = s.get_or_insert_with(HashSet::new);
    if set.len() > 200 {
        set.clear();
    }
    set.insert(mid);
}

fn is_voice_turn(turn_id: i64) -> bool {
    VOICE_TURNS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&turn_id))
}

const DEFAULT_MODEL: &str = "claude-sonnet-5-5";
/// Dollars per million tokens (Sonnet 5.5 list price, input / output; checked Nov 2026) used for the cost line of one quick reply.
const IN_PER_M: f64 = 2.0;
const OUT_PER_M: f64 = 10.0;
const TIMEOUT_SECS: u64 = 5;

fn base() -> String {
    // Only a test build may point the key anywhere else.
    #[cfg(any(test, debug_assertions))]
    if let Ok(u) = std::env::var("VOICE_LANE_HTTP") {
        return u;
    }
    "https://api.anthropic.com".into()
}

fn key() -> Option<String> {
    #[cfg(test)]
    if let Ok(k) = std::env::var("VOICE_LANE_TEST_KEY") {
        return Some(k);
    }
    crate::providers::credential("anthropic_api_key")
}

fn model(_app: &App) -> String {
    // One fixed model: the price line, the thinking setting and the voice of the Bots are all set for it.
    DEFAULT_MODEL.into()
}

/// Whether this run is answered by the quick reply: the owner spoke the turn, the Bot works on the Anthropic key, the setting is not off.
pub(super) fn applies(app: &App, turn: &Turn, bot_id: &str) -> bool {
    if !is_voice_turn(turn.id) || tokio::runtime::Handle::try_current().is_err() {
        return false;
    }
    if super::super::settings::get(app, "voice_lane").as_deref() == Some("off") || key().is_none() {
        return false;
    }
    super::super::usage::billing_of_bot(app, bot_id).as_deref() == Some("api") && app.db.bot(bot_id).is_some_and(|b| b.harness == "claude" && b.provider.as_deref() == Some("anthropic-api"))
}

/// A spoken line that calls a member by name names that Bot, as a typed "@Blip" would: nobody can say "@". At the start of the line ("Blip, what do you think?",
/// "hey Scout ...") the name is enough; at the end it must be addressed (a comma before it, or a cue word). A name inside a sentence never wakes anyone.
/// Where names overlap ("Do" and "Do-it-all") only the longest counts on each side.
pub(super) fn spoken_names(app: &App, g: &Group, text: &str) -> Vec<String> {
    let members: Vec<(String, String)> = app.db.with(|c| member_ids(c, &g.id))
        .into_iter()
        .map(|id| {
            let name = bot_name(app, &id);
            (id, name)
        })
        .collect();
    let (ids, _all) = crate::features::voice_v2::boardroom::resolve_addressed_bots(&members, text);
    ids
}

fn head(s: &str, n: usize) -> String {
    let t = s.trim();
    if t.chars().count() <= n { t.to_string() } else { format!("{}...", t.chars().take(n).collect::<String>().trim_end()) }
}

/// The few lines about the Bot that keep its manner: its own profile and the shared one, cut short.
fn about(app: &App, bot_id: &str) -> String {
    let read = |p: std::path::PathBuf, n: usize| std::fs::read_to_string(p).map(|t| head(&t, n)).unwrap_or_default();
    let mine = read(app.bot_dir(bot_id).join("PROFILE.md"), 900);
    let shared = read(app.cfg.data_dir.join("SHARED_PROFILE.md"), 500);
    let mut s = String::new();
    if !mine.is_empty() {
        s += &format!("About you:\n{mine}\n");
    }
    if !shared.is_empty() {
        s += &format!("About the owner:\n{shared}\n");
    }
    s
}

/// One short line per other Bot about what it is good at, so a hand-off goes to the Bot whose skill fits.
fn skill_lines(app: &App, bots: &[String]) -> String {
    let mut s = String::new();
    for id in bots {
        let text = std::fs::read_to_string(app.bot_dir(id).join("PROFILE.md")).unwrap_or_default();
        let line = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#')).unwrap_or("");
        if !line.is_empty() {
            s += &format!("- {}: {}\n", bot_name(app, id), head(line, 110));
        }
    }
    if s.is_empty() { s } else { format!("What the others are good at:\n{s}") }
}

/// The whole card: system words and the one user message.
fn card(app: &App, g: &Group, turn: &Turn, bot_id: &str, role: &str, trigger_id: i64) -> (String, String) {
    let (recent, trigger, members) = app.db.with(|c| {
        let mut recent = msgs_where(c, "WHERE group_id = ? AND kind IN ('say', 'system') AND id != ? ORDER BY id DESC LIMIT 6", params![g.id, trigger_id]);
        recent.reverse();
        (recent, get_msg(c, trigger_id), member_ids(c, &g.id))
    });
    let me = bot_name(app, bot_id);
    let names: Vec<String> = members.iter().map(|m| bot_name(app, m)).collect();
    let who = match role {
        "named" => "The owner named you: answer.",
        "lead" => "The owner named nobody, so you answer as the lead.",
        _ => "Another Bot tagged you for its skill. Answer once, or pass if you have nothing to add.",
    };
    let date = chrono::Local::now().format("%A %Y-%m-%d").to_string();
    let others: Vec<String> = members.iter().filter(|m| **m != bot_id).cloned().collect();
    let skills = skill_lines(app, &others);
    // The lead answers when nobody is named; every other role may pass.
    let pass_rule = if role == "lead" {
        "You are the lead and the owner named nobody, so never pass: always answer."
    } else {
        "If you were not asked and have nothing to add, choose \"pass\"."
    };
    let system = format!(
        "You are {me}, one voice in a live spoken conversation in the group chat \"{}\". Members: {}. {who} Today is {date}.\n{}\
You are talking out loud, so write the words you would say: plain, warm, no lists, no symbols, at most {WORDS} words, headline first. Speak the language of the owner's newest message (English or Spanish), whatever language the earlier lines used.\n\
You only know what is written here. Never state a fact about the owner's files, schedule, money, messages or work that is not written here: if the owner asks for something that needs files, tools, the web, looking something up, doing work, or a fact you do not have, choose action \"work\" and write a spoken line of at most 8 words that says you are on it and what is coming, in the language of the owner's NEWEST message (English example: \"On it. One-page summary coming.\" Spanish example: \"Enseguida. Resumen en camino.\"). Never repeat the request, never say a file name, never mention approval.\n\
{pass_rule} Choose \"say\" for everything else. Tag one other Bot when the owner's line is about something that Bot's skill covers, or when the owner invites the others to weigh in; the tagged Bot then speaks right after you, so keep your own line short.\n{skills}\
\
Always answer by calling the respond tool, exactly once.",
        g.name,
        names.join(", "),
        about(app, bot_id),
        pass_rule = pass_rule,
        skills = skills,
    );
    let mut user = String::new();
    if !recent.is_empty() {
        user += "Last messages:\n";
        for m in &recent {
            user += &format!("- {}: {}\n", author_label(app, &m.author), clip_chars(&m.text, 200));
        }
    }
    if let Some(t) = trigger {
        user += &format!("New message from {}: \"{}\"\n", author_label(app, &t.author), clip_chars(&t.full_text, 600));
    }
    let _ = turn;
    (system, user)
}

struct Reply {
    action: String,
    text: String,
    tag: Option<String>,
    input: i64,
    output: i64,
}

fn client() -> Result<&'static reqwest::Client, String> {
    static C: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    if let Some(c) = C.get() {
        return Ok(c);
    }
    let c = reqwest::Client::builder().timeout(std::time::Duration::from_secs(TIMEOUT_SECS)).build().map_err(|e| e.to_string())?;
    Ok(C.get_or_init(|| c))
}

async fn ask_model(app: &App, system: &str, user: &str, members: &[String], can_pass: bool) -> Result<Reply, String> {
    let k = key().ok_or("no key")?;
    let mut props = json!({
        "action": { "type": "string", "enum": if can_pass { json!(["say", "pass", "work"]) } else { json!(["say", "work"]) } },
        "text": { "type": "string", "description": "The words you say out loud. Empty when you pass." },
    });
    let mut required = vec!["action", "text"];
    if !members.is_empty() {
        // Optional in spirit: an empty string means nobody is tagged (strict tools need every property listed).
        let mut names: Vec<&str> = members.iter().map(String::as_str).collect();
        names.push("");
        props["tag"] = json!({ "type": "string", "enum": names, "description": "Another Bot whose skill is clearly needed, or empty." });
        required.push("tag");
    }
    // This model refuses a forced tool choice, so the tool is strict (its input always matches) and the card says to call it. Thinking is off: the
    // reply is a few spoken words and every second counts.
    let model = model(app);
    // Sonnet 5.5 cannot switch thinking off (400); it takes "between_tools" with nothing else inside, at low effort. Other models take "disabled".
    let sonnet55 = model.starts_with("claude-sonnet-5-5");
    let mut body = json!({
        "model": model,
        "max_tokens": 300,
        "thinking": if sonnet55 { json!({ "type": "between_tools" }) } else { json!({ "type": "disabled" }) },
        "system": system,
        "messages": [{ "role": "user", "content": user }],
        "tools": [{
            "name": "respond",
            "description": "Your answer in the conversation.",
            "strict": true,
            "input_schema": { "type": "object", "properties": props, "required": required, "additionalProperties": false },
        }],
        "tool_choice": { "type": "auto" },
    });
    if sonnet55 { body["output_config"] = json!({ "effort": "low" }); }
    let res = client()?
        .post(format!("{}/v1/messages", base()))
        .header("x-api-key", k)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("request: {e}"))?;
    let status = res.status();
    let v: Value = res.json().await.map_err(|e| format!("body: {e}"))?;
    if !status.is_success() {
        return Err(format!("status {status}: {}", v["error"]["message"].as_str().unwrap_or("").chars().take(160).collect::<String>()));
    }
    let input = v["content"].as_array().into_iter().flatten().find(|c| c["type"] == "tool_use").map(|c| c["input"].clone()).ok_or("no answer")?;
    Ok(Reply {
        action: input["action"].as_str().unwrap_or("").to_string(),
        text: input["text"].as_str().unwrap_or("").trim().to_string(),
        tag: input["tag"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(String::from),
        input: v["usage"]["input_tokens"].as_i64().unwrap_or(0),
        output: v["usage"]["output_tokens"].as_i64().unwrap_or(0),
    })
}

/// The money for one quick reply: a usage row for the Bot (paid on a key) and the chat's own daily figure.
fn charge(app: &App, g: &Group, bot_id: &str, r: &Reply) {
    let cost = r.input as f64 / 1e6 * IN_PER_M + r.output as f64 / 1e6 * OUT_PER_M;
    let m = model(app);
    app.db.with(|c| {
        c.execute(
            "INSERT INTO usage (bot_id, provider, model, input_tokens, output_tokens, cost_usd, at, billing) VALUES (?, 'anthropic', ?, ?, ?, ?, ?, 'api')",
            params![bot_id, m, r.input, r.output, cost, now()],
        )
        .ok();
        let day = today();
        c.execute("UPDATE group_chats SET spent_today_usd = 0, spent_day = ? WHERE id = ? AND spent_day != ?", params![day, g.id, day]).ok();
        c.execute("UPDATE group_chats SET spent_today_usd = spent_today_usd + ?, updated_at = ? WHERE id = ?", params![cost, now(), g.id]).ok();
        c.execute("INSERT INTO limit_ledger (kind, id, at, usd) SELECT 'group', ?, ?, ? WHERE ? > 0", params![g.id, now(), cost, cost]).ok();
    });
}

/// The full run for the same message (the normal way): used for real work and whenever the quick reply cannot answer.
fn full_run(app: &Arc<App>, g: &Group, turn: &Turn, bot_id: &str, role: &str, trigger_id: i64, mid: i64, said_on_it: bool) {
    let mut text = run_text(app, g, turn, bot_id, role, trigger_id);
    if said_on_it {
        text += "\nYou already said \"On it\" out loud in this turn. Do the work now and post ONE line with say: the result and the file name. Do not say \"On it\" again.";
    }
    app.db.with(|c| c.execute("UPDATE messages SET text = ?, status = 'queued' WHERE id = ?", params![text, mid]).ok());
    if let Some(m) = app.db.message(mid) {
        app.push_message(&m);
        app.enqueue(m);
    }
}

/// Starts the quick reply for a run (its message already recorded). Never blocks the caller.
pub(super) fn start(app: &Arc<App>, g: Group, turn: Turn, bot_id: String, role: String, trigger_id: i64, mid: i64) {
    let app = app.clone();
    tokio::spawn(async move {
        let t0 = std::time::Instant::now();
        // The same checks a full run gets right before it starts: the chat still waits for it, and the day's cap is not used up.
        let live = app.db.with(|c| get_group(c, &g.id).is_some_and(|x| x.status == "active") && get_turn(c, turn.id).is_some_and(|t| t.state == "open"));
        if !live {
            mark_done(&app, mid);
            return;
        }
        if capped(&app, &g) {
            pause_group(&app, &g.id, "cap");
            mark_done(&app, mid);
            return;
        }
        // The other rules a full run answers to (the Bot's monthly cap, a sleeping Bot on the Free plan): the module that holds the message back parks it, so it gets
        // its real words back and waits to be released like any run.
        if let Some(m) = app.db.message(mid)
            && super::super::veto_run(&app, &m)
        {
            let text = run_text(&app, &g, &turn, &bot_id, &role, trigger_id);
            app.db.with(|c| c.execute("UPDATE messages SET text = ? WHERE id = ?", params![text, mid]).ok());
            return;
        }
        let (system, user) = card(&app, &g, &turn, &bot_id, &role, trigger_id);
        let members: Vec<String> = app.db.with(|c| member_ids(c, &g.id)).iter().filter(|m| **m != bot_id).map(|m| bot_name(&app, m)).collect();
        let reply = ask_model(&app, &system, &user, &members, role != "lead").await;
        let ms = t0.elapsed().as_millis();
        let r = match reply {
            Ok(r) if matches!(r.action.as_str(), "say" | "work") && !r.text.is_empty() || r.action == "pass" && role != "lead" => r,
            Ok(r) => {
                eprintln!("voice: quick reply gave nothing usable (action {}), running the Bot instead", r.action);
                return full_run(&app, &g, &turn, &bot_id, &role, trigger_id, mid, false);
            }
            Err(e) => {
                eprintln!("voice: quick reply failed ({e}) after {ms} ms, running the Bot instead");
                return full_run(&app, &g, &turn, &bot_id, &role, trigger_id, mid, false);
            }
        };
        charge(&app, &g, &bot_id, &r);
        if let Some(now_g) = app.db.with(|c| get_group(c, &g.id))
            && now_g.status == "active"
            && capped(&app, &now_g)
        {
            pause_group(&app, &g.id, "cap");
        }
        eprintln!("voice: quick reply {} in {ms} ms ({} in, {} out tokens)", r.action, r.input, r.output);
        let say = |text: &str, tag: Option<&String>, finish: bool| {
            let mut v = json!({ "from": bot_id, "group": g.id, "text": text });
            if let Some(t) = tag {
                v["tag"] = json!(t);
            }
            bot_say_at(&app, &v, Some(mid), finish)
        };
        match r.action.as_str() {
            "pass" => {
                if bot_pass_at(&app, &json!({ "from": bot_id, "group": g.id }), Some(mid)).is_err() {
                    close_run(&app, &turn, mid);
                }
            }
            "work" => {
                // "On it" now (the run stays open), and the full run does the work and posts the result.
                // A tagged Bot may post only once, so it works silently and its result is its one line.
                // "On it" counts as a Bot line: if it would be the turn's last, the turn would end and the full run would be dropped, so then the Bot works silently.
                let room = app.db.with(|c| get_turn(c, turn.id)).is_some_and(|t| t.state == "open" && t.bot_msgs + 1 < turn_limit(&app, &t));
                let on_it = role != "tagged" && room && say(&r.text, None, false).is_ok();
                if on_it {
                    promise(mid);
                }
                full_run(&app, &g, &turn, &bot_id, &role, trigger_id, mid, on_it);
            }
            _ => {
                if let Err(e) = say(&r.text, r.tag.as_ref(), true) {
                    // A tag that is not allowed (one per turn, not a member...) is dropped; anything else ends the run quietly.
                    if r.tag.is_some() && say(&r.text, None, true).is_ok() {
                        return;
                    }
                    eprintln!("voice: quick reply could not be posted: {}", e.1);
                    close_run(&app, &turn, mid);
                }
            }
        }
    });
}

/// A run that can no longer post (the turn is over, the chat paused): it ends, and the turn goes on.
fn close_run(app: &Arc<App>, turn: &Turn, mid: i64) {
    if mark_done(app, mid) {
        advance(app, turn.id);
    }
}

/// After a restart: a quick reply that was still being written is gone. Its run ends and the turn goes on without it (the owner can speak again).
pub(super) fn sweep(app: &Arc<App>) {
    let rows: Vec<(i64, i64)> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT r.message_id, r.turn_id FROM group_runs r JOIN messages m ON m.id = r.message_id WHERE r.done = 0 AND m.text = '(a spoken turn)'") else { return vec![] };
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for (mid, turn_id) in rows {
        if mark_done(app, mid) {
            advance(app, turn_id);
        }
    }
}
