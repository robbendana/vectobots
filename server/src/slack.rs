//! Slack: talk to your Bots from Slack (a DM with the Slack app), and answer approvals there.
//!
//! Uses Socket Mode, so the server needs no public address: it opens an outgoing
//! websocket to Slack. Only the owner (`SLACK_OWNER`, a Slack user id) is listened to.
//! Tokens are systemd credentials (`slack_bot_token`, `slack_app_token`); Bots never get them.
//!
//! What goes to Slack:
//! - every approval, hand-off and login-form card (login forms only as a link: passwords
//!   are never typed into Slack);
//! - a Bot's replies while you talk to it from Slack, or while it runs a routine.
//!
//! What comes from Slack: DMs to the app. Start with a Bot's name ("Scout: ...") to pick
//! it; otherwise the message goes to the Bot that last wrote to you in Slack, or the primary Bot.
//!
//! One exception to "only the owner": a Slack mention trigger (see `features/triggers.rs`) can start a
//! routine from a channel message or an @mention of the app. That text reaches the Bot as data only.

use crate::runner::App;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message as Ws;

struct Slack {
    app: Arc<App>,
    bot_token: String,
    app_token: String,
    owner: String,
    app_url: String,
    http: reqwest::Client,
    dm: tokio::sync::OnceCell<String>,
    /// Bots the next user message from Slack is for (set just before sending it).
    pending: Mutex<HashSet<String>>,
    /// The Bot that last wrote to Slack: plain DMs go to it.
    last_bot: Mutex<Option<String>>,
    /// Cards already posted, by message id: Slack message ts, to update when answered.
    posted: Mutex<HashMap<i64, String>>,
}

fn secret(name: &str, env_name: &str) -> Option<String> {
    let from_cred = std::env::var("CREDENTIALS_DIRECTORY").ok().and_then(|d| std::fs::read_to_string(std::path::Path::new(&d).join(name)).ok());
    from_cred.or_else(|| std::env::var(env_name).ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Starts Slack if it is set up. Returns a line for the startup log.
pub fn start(app: Arc<App>) -> String {
    let (Some(bot_token), Some(app_token)) = (secret("slack_bot_token", "SLACK_BOT_TOKEN"), secret("slack_app_token", "SLACK_APP_TOKEN")) else {
        return "off (no tokens)".into();
    };
    let owner = crate::env("SLACK_OWNER", "");
    if owner.is_empty() {
        return "off (set SLACK_OWNER to your Slack user id, so the Bots only listen to you)".into();
    }
    let s = Arc::new(Slack {
        app,
        bot_token,
        app_token,
        owner,
        app_url: crate::env("APP_URL", ""),
        http: reqwest::Client::builder().timeout(Duration::from_secs(20)).build().expect("http client"),
        dm: tokio::sync::OnceCell::new(),
        pending: Mutex::default(),
        last_bot: Mutex::default(),
        posted: Mutex::default(),
    });
    tokio::spawn(s.clone().outgoing());
    tokio::spawn(s.socket());
    "on".into()
}

impl Slack {
    async fn call(&self, method: &str, body: Value) -> Result<Value, String> {
        let token = if method == "apps.connections.open" { &self.app_token } else { &self.bot_token };
        let base = crate::env("SLACK_API_URL", "https://slack.com/api");
        let res = self.http.post(format!("{base}/{method}")).bearer_auth(token).json(&body).send().await.map_err(|e| e.to_string())?;
        let v: Value = res.json().await.map_err(|e| e.to_string())?;
        if v["ok"] == true { Ok(v) } else { Err(v["error"].as_str().unwrap_or("unknown error").to_string()) }
    }

    async fn dm(&self) -> Option<String> {
        self.dm
            .get_or_try_init(|| async {
                let v = self.call("conversations.open", json!({ "users": self.owner })).await?;
                v["channel"]["id"].as_str().map(String::from).ok_or_else(|| "no channel".to_string())
            })
            .await
            .map_err(|e| eprintln!("Slack: can't open the DM: {e}"))
            .ok()
            .cloned()
    }

    async fn post(&self, text: &str, blocks: Option<Value>) -> Option<String> {
        let channel = self.dm().await?;
        let mut body = json!({ "channel": channel, "text": short(text, 3500), "unfurl_links": false });
        if let Some(b) = blocks {
            body["blocks"] = b;
        }
        match self.call("chat.postMessage", body).await {
            Ok(v) => v["ts"].as_str().map(String::from),
            Err(e) => {
                eprintln!("Slack: post failed: {e}");
                None
            }
        }
    }

    async fn update(&self, ts: &str, text: &str) {
        let Some(channel) = self.dm().await else { return };
        let body = json!({ "channel": channel, "ts": ts, "text": text, "blocks": [section(text)] });
        if let Err(e) = self.call("chat.update", body).await {
            eprintln!("Slack: update failed: {e}");
        }
    }

    fn bot_name(&self, id: &str) -> String {
        self.app.db.bot(id).map(|b| b.name).unwrap_or_else(|| "A Bot".into())
    }

    fn open_app(&self) -> String {
        if self.app_url.is_empty() { "Open the app".into() } else { format!("Open the app: {}", self.app_url) }
    }

    // Server → Slack

    async fn outgoing(self: Arc<Self>) {
        let mut rx = self.app.tx.subscribe();
        loop {
            let raw = match rx.recv().await {
                Ok(r) => r,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            };
            let Ok(e) = serde_json::from_str::<Value>(&raw) else { continue };
            // Held replies (quiet hours) stay in the web app.
            if e["type"] == "message" && e["held"] != true {
                self.on_message(&e["message"]).await;
            }
        }
    }

    async fn on_message(&self, m: &Value) {
        let (id, bot_id, role) = (m["id"].as_i64().unwrap_or(0), m["botId"].as_str().unwrap_or(""), m["role"].as_str().unwrap_or(""));
        let name = self.bot_name(bot_id);
        match role {
            "user" => {
                if self.pending.lock().unwrap().remove(bot_id) {
                    self.app.slack_routes.lock().unwrap().insert(bot_id.into());
                }
                return;
            }
            "routine" => {
                self.app.slack_routes.lock().unwrap().insert(bot_id.into());
                return;
            }
            "bot" => {}
            _ => return,
        }
        let routed = self.app.slack_routes.lock().unwrap().contains(bot_id);
        let text = m["text"].as_str().unwrap_or("").trim();
        if !text.is_empty() && routed && !self.posted.lock().unwrap().contains_key(&id) {
            let prefix = if m["error"] == true { "⚠️ " } else { "" };
            if self.post(&format!("{prefix}*{name}:* {text}"), None).await.is_some() {
                self.posted.lock().unwrap().insert(id, String::new());
                *self.last_bot.lock().unwrap() = Some(bot_id.into());
            }
        }
        let Some(q) = m.get("question").filter(|q| q.is_object()) else { return };
        let title = q["title"].as_str().unwrap_or("");
        let picked = q["picked"].as_u64();
        let already = self.posted.lock().unwrap().get(&id).cloned();
        match (already, picked) {
            // Answered or expired: update the card in Slack, without buttons.
            (Some(ts), Some(p)) if !ts.is_empty() => {
                let what = if q["approval"] == true {
                    if q["expired"] == true { "expired (not done)" } else if p == 0 { "approved" } else { "denied" }
                } else {
                    "answered"
                };
                self.update(&ts, &format!("*{name}:* {title} — {what}")).await;
                self.posted.lock().unwrap().insert(id, String::new());
            }
            (None, None) => {
                let value = |k: usize| format!("{bot_id}:{id}:{k}");
                let ts = if q["approval"] == true {
                    let detail = q["detail"].as_str().unwrap_or("");
                    let text = format!("*{name}* needs your approval: {title}\n```{}```", short(detail, 2500));
                    let blocks = json!([section(&text), buttons(&[("Approve", "primary", value(0)), ("Deny", "danger", value(1))])]);
                    self.post(&text, Some(blocks)).await
                } else if q["loginForm"].is_object() {
                    let text = format!("*{name}* needs a login: {title}. Fill in the private form in the app, never in Slack. {}", self.open_app());
                    self.post(&text, None).await.map(|_| String::new())
                } else if q["handoff"] == true {
                    // Links straight to the Bot's screen, full size, so it works from a phone too.
                    let open = if self.app_url.is_empty() {
                        self.open_app()
                    } else {
                        format!("Open its screen: {}/#screen={bot_id}", self.app_url.trim_end_matches('/'))
                    };
                    let text = format!("*{name}* needs you on its screen: {title}\n{open}");
                    let blocks = json!([section(&text), buttons(&[("Done", "primary", value(0)), ("I can't right now", "", value(1))])]);
                    self.post(&text, Some(blocks)).await
                } else if routed {
                    let opts: Vec<(&str, &str, String)> =
                        q["options"].as_array().into_iter().flatten().enumerate().filter_map(|(k, o)| o.as_str().map(|o| (o, "", value(k)))).take(5).collect();
                    let text = format!("*{name}:* {title}");
                    self.post(&text, Some(json!([section(&text), buttons(&opts)]))).await
                } else {
                    return;
                };
                if let Some(ts) = ts {
                    self.posted.lock().unwrap().insert(id, ts);
                    *self.last_bot.lock().unwrap() = Some(bot_id.into());
                }
            }
            _ => {}
        }
    }

    // Slack → server

    async fn socket(self: Arc<Self>) {
        let mut backoff = 2;
        loop {
            match self.connect_once().await {
                Ok(()) => backoff = 2,
                Err(e) => {
                    eprintln!("Slack: connection problem: {e}. Retrying in {backoff}s.");
                    tokio::time::sleep(Duration::from_secs(backoff)).await;
                    backoff = (backoff * 2).min(120);
                }
            }
        }
    }

    async fn connect_once(&self) -> Result<(), String> {
        let v = self.call("apps.connections.open", json!({})).await?;
        let url = v["url"].as_str().ok_or("no socket url")?;
        let (mut ws, _) = tokio_tungstenite::connect_async(url).await.map_err(|e| e.to_string())?;
        println!("Slack: connected.");
        while let Some(frame) = ws.next().await {
            let text = match frame.map_err(|e| e.to_string())? {
                Ws::Text(t) => t.to_string(),
                Ws::Ping(p) => {
                    ws.send(Ws::Pong(p)).await.map_err(|e| e.to_string())?;
                    continue;
                }
                Ws::Close(_) => return Ok(()),
                _ => continue,
            };
            let Ok(env) = serde_json::from_str::<Value>(&text) else { continue };
            if let Some(eid) = env["envelope_id"].as_str() {
                ws.send(Ws::Text(json!({ "envelope_id": eid }).to_string().into())).await.map_err(|e| e.to_string())?;
            }
            match env["type"].as_str().unwrap_or("") {
                "disconnect" => return Ok(()),
                "events_api" => self.on_event(&env["payload"]["event"]).await,
                "interactive" => self.on_action(&env["payload"]).await,
                _ => {}
            }
        }
        Ok(())
    }

    async fn on_event(&self, e: &Value) {
        // Channel messages and @mentions of the app can start routines (Slack mention triggers).
        crate::features::triggers::slack_event(&self.app, e);
        if e["type"] != "message" || e["channel_type"] != "im" || e.get("subtype").is_some() || e.get("bot_id").is_some() {
            return;
        }
        if e["user"].as_str() != Some(self.owner.as_str()) {
            return; // only the owner talks to the Bots
        }
        let text = e["text"].as_str().unwrap_or("").trim();
        if text.is_empty() {
            return;
        }
        let bots = self.app.db.bots();
        if text.eq_ignore_ascii_case("bots") || text.eq_ignore_ascii_case("help") {
            let names: Vec<String> = bots.iter().filter(|b| !b.hidden).map(|b| format!("• {}", b.name)).collect();
            let msg = format!("Your Bots:\n{}\nStart a message with a Bot's name to talk to it, like \"{}: hi\". Otherwise it goes to the Bot that last wrote to you here.", names.join("\n"), bots.first().map(|b| b.name.as_str()).unwrap_or("Assistant"));
            self.post(&msg, None).await;
            return;
        }
        let (bot, rest) = pick_bot(&bots, text);
        let bot_id = bot
            .map(|b| b.id.clone())
            .or_else(|| self.last_bot.lock().unwrap().clone().filter(|id| bots.iter().any(|b| &b.id == id)))
            .or_else(|| bots.iter().find(|b| b.primary).map(|b| b.id.clone()));
        let Some(bot_id) = bot_id else { return };
        self.pending.lock().unwrap().insert(bot_id.clone());
        *self.last_bot.lock().unwrap() = Some(bot_id.clone());
        if let Err((_, e)) = self.app.user_message_typed(&bot_id, rest, None, true, true) {
            self.pending.lock().unwrap().remove(&bot_id);
            self.post(&format!("Couldn't send that: {e}"), None).await;
        }
    }

    async fn on_action(&self, p: &Value) {
        if p["type"] != "block_actions" || p["user"]["id"].as_str() != Some(self.owner.as_str()) {
            return;
        }
        let Some(value) = p["actions"][0]["value"].as_str() else { return };
        let parts: Vec<&str> = value.split(':').collect();
        let [bot_id, mid, opt] = parts[..] else { return };
        let (Ok(mid), Ok(opt)) = (mid.parse::<i64>(), opt.parse::<u64>()) else { return };
        let Some(q) = self.app.db.message(mid).filter(|m| m.bot_id == bot_id).and_then(|m| m.question) else { return };
        let label = q["options"][opt as usize].as_str().unwrap_or("OK").to_string();
        if let Err((_, e)) = self.app.user_message(bot_id, &label, Some((mid, Some(opt))), true) {
            self.post(&format!("Couldn't answer: {e}"), None).await;
        }
    }
}

/// "Scout: find jobs" → (Scout, "find jobs"). Longest matching name wins.
fn pick_bot<'a>(bots: &'a [crate::db::Bot], text: &'a str) -> (Option<&'a crate::db::Bot>, &'a str) {
    let lower = text.to_lowercase();
    let mut best: Option<(&crate::db::Bot, usize)> = None;
    for b in bots {
        let n = b.name.to_lowercase();
        for prefix in [format!("@{n}"), n.clone()] {
            if lower.starts_with(&prefix) {
                let after = &text[prefix.len()..];
                let next = after.chars().next();
                if matches!(next, Some(':' | ',' | ' ') | None) && best.is_none_or(|(_, l)| prefix.len() > l) {
                    best = Some((b, prefix.len()));
                }
            }
        }
    }
    match best {
        Some((b, len)) => {
            let rest = text[len..].trim_start_matches([':', ',', ' ']).trim();
            (Some(b), if rest.is_empty() { text } else { rest })
        }
        None => (None, text),
    }
}

fn section(text: &str) -> Value {
    json!({ "type": "section", "text": { "type": "mrkdwn", "text": short(text, 2900) } })
}

fn buttons(items: &[(&str, &str, String)]) -> Value {
    let elements: Vec<Value> = items
        .iter()
        .enumerate()
        .map(|(k, (label, style, value))| {
            let mut b = json!({ "type": "button", "action_id": format!("pick{k}"), "text": { "type": "plain_text", "text": short(label, 70) }, "value": value });
            if !style.is_empty() {
                b["style"] = json!(style);
            }
            b
        })
        .collect();
    json!({ "type": "actions", "elements": elements })
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { format!("{}…", s.chars().take(n).collect::<String>()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot(name: &str) -> crate::db::Bot {
        crate::db::Bot {
            id: name.to_lowercase(), name: name.into(), color: "#fff".into(), shape: "arch".into(), harness: "claude".into(), provider: None,
            model: None, effort: None, temper: None, session_id: None, primary: false, hidden: false, unread: false, created_at: 0,
        }
    }

    #[test]
    fn picks_the_bot_by_name() {
        let bots = vec![bot("Scout"), bot("Scout Pro"), bot("Vera")];
        assert_eq!(pick_bot(&bots, "Vera: find papers").0.map(|b| b.name.as_str()), Some("Vera"));
        assert_eq!(pick_bot(&bots, "Vera: find papers").1, "find papers");
        assert_eq!(pick_bot(&bots, "scout pro, check jobs").0.map(|b| b.name.as_str()), Some("Scout Pro"));
        assert_eq!(pick_bot(&bots, "@Scout hi").1, "hi");
        assert!(pick_bot(&bots, "Veranda trip").0.is_none());
        assert!(pick_bot(&bots, "hello there").0.is_none());
    }
}
