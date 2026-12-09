//! Inherited apps (spec 2.8, roadmap 1.6): apps the user connected in their ChatGPT or Claude plan.
//! A Bot on a plan sign-in may be able to use them. This module owns the per-Bot switch (OFF by
//! default, for every Bot), the account's one-time question (its "Yes" turns on the main Bot only), the list of tool-name shapes these
//! apps have, and the rule the approval hook applies to them (reads free, everything else asks).
//!
//! Stored in the `settings` table (no schema change): `inherit_apps_<bot id>` = "1" when ON,
//! `inherit_asked` = "yes" | "no" once the user answered the first-time question.
//! To leave it out: remove `&inherit::F` from `ALL`, the two lines in `review_call`, the line in
//! `review()`, and `inherit_apps` in `RunInput`/the Codex adapter.

use super::{settings, user_only, AppState, Caller, Feature};
use crate::db::Bot;
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use serde_json::{json, Value};

pub struct F;

/// Known shapes of tool names that come from the plan's connected apps, not from a botd app.
/// One place; add to it when a real server run shows another shape.
/// - Claude Code names a claude.ai connector `mcp__claude_ai_<Name>__<tool>` (documented).
/// - Codex serves ChatGPT apps through an MCP server it calls `codex_apps`, so the hook should see
///   `mcp__codex_apps__<app>_<tool>` (UNVERIFIED: no Codex on a server was available to check).
pub const PREFIXES: &[&str] = &["mcp__claude_ai_", "mcp__claude.ai", "mcp__codex_apps__", "mcp__codex_app__", "mcp__chatgpt_", "mcp__agy__", "mcp__agy_"];

/// Paid apps the AI account may have connected: (tool prefix, name shown). Every tool of these asks, even a read,
/// because each call uses the person's credits with that app ("This uses your Firecrawl credits"). Nothing here
/// leaves to another person, so "stop asking for this Bot" is allowed. One place: add a line here and nowhere else.
/// An unknown app keeps the normal rule (reads free, the rest asks).
pub const PAID_APPS: &[(&str, &str)] = &[
    ("firecrawl", "Firecrawl"), ("higgsfield", "Higgsfield"), ("elevenlabs", "ElevenLabs"), ("apollo", "Apollo"),
    ("hunter", "Hunter"), ("similarweb", "Similarweb"), ("semrush", "Semrush"),
];

/// The paid app an inherited tool belongs to, as the person knows it ("Firecrawl"), or None.
/// Claude shape `mcp__claude_ai_Firecrawl__scrape`: the app is the part before the tool. Codex shape
/// `mcp__codex_apps__firecrawl_scrape`: the app is the start of the tool's own name.
pub fn paid_app(tool: &str) -> Option<&'static str> {
    let t = tool.to_lowercase();
    let prefix = PREFIXES.iter().find(|p| t.starts_with(**p))?;
    let rest = &t[prefix.len()..];
    let rest = rest.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    let squashed: String = rest.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    let app_part = if prefix.contains("codex") || prefix.contains("chatgpt") || *prefix == "mcp__agy__" { squashed.as_str() } else { squashed.split("__").next().unwrap_or("") };
    PAID_APPS.iter().find(|(p, _)| app_part.starts_with(p)).map(|(_, name)| *name)
}

/// True when the tool name has the shape of an inherited app tool.
pub fn is_inherited_tool(tool: &str) -> bool {
    let t = tool.to_lowercase();
    PREFIXES.iter().any(|p| t.starts_with(p))
}

/// Names the harnesses use for their own tools (no app involved). Anything else with a separator
/// in its name is treated as an unknown app tool and asks (fail closed).
pub fn is_odd_shape(tool: &str) -> bool {
    !tool.starts_with("mcp__") && (tool.contains("__") || tool.contains('.') || tool.contains('/') || tool.contains(':'))
}

const READ_WORDS: &[&str] = &["get", "list", "search", "read", "fetch", "find", "query", "view", "describe", "lookup", "count", "suggest", "show", "check", "browse"];
const WRITE_WORDS: &[&str] = &[
    "send", "reply", "forward", "delete", "trash", "remove", "destroy", "purge", "cancel", "create", "update", "post", "publish", "share", "invite",
    "pay", "charge", "buy", "purchase", "checkout", "refund", "write", "edit", "modify", "set", "add", "insert", "upload", "archive", "label", "draft",
    "save", "run", "execute", "deploy", "merge", "submit", "respond", "accept", "decline", "book", "schedule", "comment", "rename", "move", "copy",
    "import", "reset", "clear", "grant", "revoke", "transfer", "tweet", "notify", "append", "replace", "overwrite", "sync", "and", "then", "also",
    // The review hook's risky words (review.rs RISKY_WORDS) and "out" ("check_out_cart").
    "out", "order", "confirm", "approve", "apply", "subscribe", "register", "donate", "sign", "wipe", "drop", "patch", "put", "start", "stop", "trigger", "invoke",
    // Found by real connector names (Vercel's get_access_to_vercel_url makes a public link, rerequest_check re-runs a check; "get_or_make_folder").
    "in", "temporary", "magic", "login", "sharing", "access", "rerun", "retry", "or", "make", "generate", "open", "mark", "lock", "unlock", "request", "rerequest", "restart", "reboot", "kill", "unsubscribe", "countersign",
    "assign", "unassign", "touch", "enable", "disable", "install", "uninstall", "redeploy", "resend", "promote", "rollback", "pause", "unpause", "resume", "connect", "disconnect",
    "authorize", "activate", "fork", "stage", "upsert", "make", "build", "launch", "mute", "unmute", "block", "unblock", "follow", "unfollow", "star", "unstar", "pin", "unpin",
];
/// Long, unmistakable write stems: a name that contains one of these anywhere ("sendmessage", "deleteall") is not a read. Short words
/// ("sign", "pay", "post", "order") are matched as whole words only, so "get_design" stays a read.
const WRITE_PARTS: &[&str] = &["delete", "trash", "send", "create", "update", "remove", "archive", "confirm", "approve", "cancel", "transfer", "merge"];

/// Reads only? The tool's own words decide: the name's last part, split into words. A read word and
/// no write word. Anything unclear is not a read, so it asks.
pub fn is_read_only(tool: &str) -> bool {
    let action = tool.rsplit("__").next().unwrap_or(tool).to_lowercase();
    let words: Vec<&str> = action.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    // "in" is a write word only when no read verb comes before it ("check_in", "log_in"): "get_emails_in_folder" and "search_in_mailbox" read.
    // "check" leads a read ("check_status") but "check_in" is a check-in.
    let first_read = words.iter().position(|w| READ_WORDS.contains(w));
    let leads_read = first_read.is_some_and(|i| !(words[i] == "check" && words.get(i + 1) == Some(&"in")) && words.iter().position(|w| *w == "in").is_none_or(|j| i < j));
    // A send word before the first read word ("email_list", "broadcast_to_list") is not a read.
    let first_read = words.iter().position(|w| READ_WORDS.contains(w));
    if first_read.is_some_and(|i| words[..i].iter().any(|w| matches!(*w, "email" | "emails" | "mail" | "message" | "messages" | "broadcast" | "sms" | "dm" | "post" | "notify" | "reply" | "forward" | "send"))) {
        return false;
    }
    words.iter().any(|w| READ_WORDS.contains(w)) && !words.iter().any(|w| WRITE_WORDS.contains(w) && !(*w == "in" && leads_read)) && !WRITE_PARTS.iter().any(|p| action.contains(p))
        && !action.replace("design", "").replace("assign", "").contains("sign")
}

/// Verbs that act on other people or destroy data and are rarely the noun of a read ("get_send" is not "get_sent_mail").
/// "and", "then", "also" are the tell of "get_and_send_all". Nouns that are often read ("get_refund", "list_charges",
/// "get_post", "get_share") are NOT here, so a plain read of a payment or a post still goes ahead as before.
const DANGER_WORDS: &[&str] = &[
    "send", "resend", "unsend", "forward", "delete", "remove", "destroy", "purge", "cancel", "wipe", "erase", "drop", "nuke", "discard", "unlink",
    "kick", "ban", "withdraw", "void", "announce", "exec", "execute", "notify", "tweet", "and", "then", "also",
];
/// Stems that sit inside longer names ("fetch_page_erase", "list_wipeall", "get_postnow").
const DANGER_STEMS: &[&str] = &["delete", "send", "destroy", "purge", "erase", "wipe", "payall", "shareall", "postnow", "replyall", "forwardall"];

const DANGER_PAIRS: &[(&str, &str)] = &[("reply", "all"), ("post", "all"), ("share", "all"), ("pay", "all"), ("post", "now")];

/// A tool name that says it sends, deletes or posts something else beside a read ("get_and_send_all", "list_and_delete", "getAndPayInvoice"),
/// or that is not plain ASCII (a lookalike letter hides a word). The plain "starts with a read verb" test must not wave such a name through.
/// `name` is everything after the server, so a double `__` inside it cannot hide the front half.
pub fn names_a_write(name: &str) -> bool {
    if !name.is_ascii() {
        return true;
    }
    // Split camelCase before lowercasing: getAndPayInvoice -> get and pay invoice.
    let mut spaced = String::with_capacity(name.len() + 8);
    let mut prev_lower = false;
    for c in name.chars() {
        if c.is_ascii_uppercase() && prev_lower {
            spaced.push(' ');
        }
        prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
        spaced.push(c);
    }
    let low = spaced.to_ascii_lowercase();
    let plain = name.to_ascii_lowercase();
    // Words from the camelCase split and from the plain lowercase split, so get_reMove cannot hide "remove" either.
    let mut words: Vec<&str> = low.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    words.extend(plain.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()));
    // Same words, same answer in any spelling: get_reply_all, getReplyAll and get-reply-all all ask (whole words, so get_post_allergies does not).
    words.iter().any(|w| DANGER_WORDS.contains(w))
        || DANGER_PAIRS.iter().any(|(a, b)| words.contains(a) && words.contains(b))
        || DANGER_STEMS.iter().any(|st| low.replace(' ', "").contains(st))
}

/// Can this Bot's AI bring the plan's apps at all? Only a plan sign-in on Codex, Claude Code, or Antigravity.
pub fn can_inherit(bot: &Bot) -> bool {
    let Some(p) = crate::providers::of(bot.provider.as_deref(), &bot.harness) else { return false };
    !p.uses_key() && matches!(p.harness.as_str(), "codex" | "claude" | "agy")
}

/// "ChatGPT", "Claude", or "Antigravity" for a Bot that can inherit.
fn plan_name(bot: &Bot) -> Option<&'static str> {
    if !can_inherit(bot) {
        return None;
    }
    Some(match bot.harness.as_str() { "codex" => "ChatGPT", "agy" => "Antigravity", _ => "Claude" })
}

fn key(bot_id: &str) -> String {
    format!("inherit_apps_{bot_id}")
}

fn default_on() -> bool {
    !cfg!(test) && std::env::var("AUTO_MODE_DEFAULT").as_deref() != Ok("0")
}

/// The switch as the user left it: ON by default for subscription Bots in live mode unless explicitly switched off ("0").
pub fn switch_on(app: &App, bot_id: &str) -> bool {
    match settings::get(app, &key(bot_id)).as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => default_on(),
    }
}

fn agy_installed_plugins_in(home: Option<&std::path::Path>) -> Vec<String> {
    let Some(h) = home else { return Vec::new() };
    let dir = h.join(".gemini/config/plugins");
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<String> = rd
        .flatten()
        .filter_map(|e| {
            let ft = e.file_type().ok()?;
            if !ft.is_dir() && !ft.is_symlink() {
                return None;
            }
            let name = e.file_name().to_string_lossy().to_string();
            (!name.starts_with('.')).then_some(name)
        })
        .collect();
    out.sort();
    out
}

fn agy_installed_plugins() -> Vec<String> {
    let home = crate::worker::configured().ok().flatten().map(|s| s.home).or_else(|| std::env::var_os("HOME").map(std::path::PathBuf::from));
    agy_installed_plugins_in(home.as_deref())
}

/// What a run uses: the switch AND a harness that can inherit. Never ON by itself.
pub fn enabled(app: &App, bot: &Bot) -> bool {
    can_inherit(bot) && switch_on(app, &bot.id)
}

/// Extra environment for a run. Claude Code with the switch OFF is also told not to load claude.ai
/// connectors (`ENABLE_CLAUDEAI_MCP_SERVERS`), in case `--strict-mcp-config` alone does not stop them.
/// With it ON nothing is set (the harness default), see HANDOFF: the Claude side is unproven.
pub fn extra_env(harness: &str, on: bool) -> Vec<(&'static str, &'static str)> {
    if harness == "claude" && !on { vec![("ENABLE_CLAUDEAI_MCP_SERVERS", "false")] } else { vec![] }
}

/// The hook's answer for inherited-shaped tools when the switch is OFF: not done. None = not such a tool or the switch is on.
pub fn off_gate(app: &App, bot: &Bot, tool: &str) -> Option<Value> {
    if !is_inherited_tool(tool) || enabled(app, bot) {
        return None;
    }
    let user = crate::env("USER_NAME", "the user");
    Some(json!({ "decision": "deny", "reason": format!("{user} has not let you use the apps connected to their AI account. Tell them in one line what you wanted to do; they can switch it on in your settings.") }))
}

fn asked(app: &App) -> Option<String> {
    settings::get(app, "inherit_asked").filter(|v| v == "yes" || v == "no")
}

/// The sentence behind "See the apps". The app list itself cannot be read from here (no known read-only
/// command in Codex), so the user is sent to their own settings.
const NOTE: &str = "Bots read without asking. They ask before they send, delete or change anything. To add or remove an app, open your ChatGPT settings.";

fn bot_row(app: &App, b: &Bot) -> Value {
    let plan = plan_name(b);
    json!({
        "id": b.id, "name": b.name, "harness": b.harness,
        "canInherit": plan.is_some(), "plan": plan, "on": plan.is_some() && switch_on(app, &b.id),
        // Neither is confirmed yet: Codex (features.apps and the mcp__codex_apps__ prefix are unverified until Rob's server test); Claude Code (--strict-mcp-config).
        "proven": false,
        "warning": plan.map(|_| warning(b)),
    })
}

/// The line under a Bot's switch while the plan side is unchecked. Tells the person the safe thing to assume.
/// Goes away only after the three server checks in handoffs/HANDOFF-inherit.md pass on a real server.
fn warning(b: &Bot) -> String {
    let who = match b.harness.as_str() { "codex" => "Codex", "agy" => "Antigravity", _ => "Claude" };
    format!("Not checked on a real {who} plan yet. Until it is, assume this Bot can use these apps.")
}

/// The Bot the question's "Yes" turns on: the main Bot when its AI can inherit, else the first Bot that can (main order).
fn question_bot(app: &App) -> Option<Bot> {
    app.db.main_bot().filter(can_inherit).or_else(|| app.db.bots().into_iter().find(|b| !b.hidden && can_inherit(b)))
}

/// The one-time question, as words for the card. Names the Bot that "Yes" turns on.
fn question(app: &App) -> Value {
    let bot = question_bot(app);
    let plan = bot.as_ref().and_then(plan_name).unwrap_or("Claude");
    let name = bot.map(|b| b.name).unwrap_or_default();
    json!({
        "bot": name,
        "title": format!("Your {plan} account has apps connected. Let {name} use them?"),
        "body": format!("{name} can read with them. It asks you before it sends, deletes or changes anything. Other Bots stay off until you turn them on in their settings."),
        "yes": "Yes", "no": "Not now",
    })
}

async fn list(State(app): State<AppState>, Extension(c): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(c)?;
    let bots: Vec<Value> = app.db.bots().iter().filter(|b| !b.hidden).map(|b| bot_row(&app, b)).collect();
    let any = bots.iter().any(|b| b["canInherit"] == true);
    let a = asked(&app);
    Ok(Json(json!({
        "asked": a.is_some(), "answer": a, "showCard": !default_on() && any && a.is_none(), "bots": bots, "question": question(&app),
        "apps": null, "note": NOTE,
        "agyPlugins": agy_installed_plugins(),
        "hostedNote": "Web search and image creation run on the plan's side and use the plan's limits.",
    })))
}

async fn put_bot(State(app): State<AppState>, Extension(c): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(c)?;
    let bot = app.db.bot(&id).ok_or_else(|| bad("Unknown Bot"))?;
    let on = v["on"].as_bool().ok_or_else(|| bad("\"on\" must be true or false"))?;
    if on && !can_inherit(&bot) {
        return Err(bad("This Bot's AI cannot use apps from a plan. Only a ChatGPT, Claude, or Antigravity plan sign-in can."));
    }
    settings::set(&app, &key(&bot.id), if on { "1" } else { "0" });
    if on && asked(&app).is_none() {
        settings::set(&app, "inherit_asked", "yes");
    }
    Ok(Json(bot_row(&app, &bot)))
}

/// The one-time question. "yes" turns the switch on for the main Bot only (the answer says which Bot, `turnedOnFor`),
/// "no" ("Not now") only records the answer. Every other Bot stays off until the person turns it on in its settings.
async fn post_asked(State(app): State<AppState>, Extension(c): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(c)?;
    let yes = match v["answer"].as_str() {
        Some("yes") => true,
        Some("no") => false,
        _ => return Err(bad("\"answer\" must be \"yes\" or \"no\"")),
    };
    settings::set(&app, "inherit_asked", if yes { "yes" } else { "no" });
    let mut turned_on = None;
    if yes && let Some(b) = question_bot(&app) {
        settings::set(&app, &key(&b.id), "1");
        turned_on = Some(b.name);
    }
    let Json(mut out) = list(State(app), Extension(Caller::User)).await?;
    out["turnedOnFor"] = json!(turned_on);
    Ok(Json(out))
}

impl Feature for F {
    fn name(&self) -> &'static str {
        "inherit"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new().route("/inherit", get(list)).route("/inherit/asked", post(post_asked)).route("/inherit/{bot}", put(put_bot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;
    use std::sync::Arc;
    use std::time::Duration;

    fn world() -> (Arc<App>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("inherit-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
            None,
        );
        (app, dir)
    }

    fn status<T>(r: Result<T, ApiError>) -> axum::http::StatusCode {
        r.err().expect("expected an error").0
    }

    #[tokio::test]
    async fn default_off_and_who_can_inherit() {
        let (app, dir) = world();
        let chatgpt = app.db.create_bot_on("Anchor", "#fff", "bean", "codex", Some("chatgpt-sub"), None, true);
        let claude = app.db.create_bot_on("Scout", "#fff", "bean", "claude", Some("claude-sub"), None, false);
        let key_bot = app.db.create_bot_on("Keyed", "#fff", "bean", "claude", Some("anthropic-api"), None, false);
        let deep = app.db.create_bot_on("Deep", "#fff", "bean", "claude", Some("deepseek"), None, false);
        let pi = app.db.create_bot_on("Pi", "#fff", "bean", "pi", Some("pi"), None, false);
        let Json(v) = list(State(app.clone()), Extension(Caller::User)).await.unwrap();
        let row = |id: &str| v["bots"].as_array().unwrap().iter().find(|b| b["id"] == id).unwrap().clone();
        for b in [&chatgpt, &claude] {
            assert_eq!(row(&b.id)["canInherit"], true);
            assert_eq!(row(&b.id)["on"], false, "every Bot starts OFF");
            assert!(!enabled(&app, b));
        }
        for b in [&key_bot, &deep, &pi] {
            assert_eq!(row(&b.id)["canInherit"], false, "{} cannot inherit", b.name);
            assert_eq!(row(&b.id)["plan"], Value::Null);
        }
        assert_eq!(row(&chatgpt.id)["plan"], "ChatGPT");
        assert_eq!(row(&claude.id)["proven"], false);
        assert_eq!(row(&claude.id)["warning"], "Not checked on a real Claude plan yet. Until it is, assume this Bot can use these apps.");
        assert_eq!(row(&chatgpt.id)["warning"], "Not checked on a real Codex plan yet. Until it is, assume this Bot can use these apps.");
        assert_eq!(row(&key_bot.id)["warning"], Value::Null);
        assert_eq!(v["asked"], false);
        assert_eq!(v["showCard"], true);
        // An API-key Bot cannot be switched on, not even by hand.
        let r = put_bot(State(app.clone()), Extension(Caller::User), Path(key_bot.id.clone()), Json(json!({ "on": true }))).await;
        assert_eq!(status(r), axum::http::StatusCode::BAD_REQUEST);
        assert!(!enabled(&app, &key_bot));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn switch_and_question() {
        let (app, dir) = world();
        let a = app.db.create_bot_on("Anchor", "#fff", "bean", "codex", Some("chatgpt-sub"), None, true);
        let b = app.db.create_bot_on("Scout", "#fff", "bean", "claude", Some("claude-sub"), None, false);
        // Turn one on: only that Bot, and the question counts as answered.
        put_bot(State(app.clone()), Extension(Caller::User), Path(a.id.clone()), Json(json!({ "on": true }))).await.unwrap();
        assert!(enabled(&app, &a) && !enabled(&app, &b));
        assert_eq!(asked(&app).as_deref(), Some("yes"));
        put_bot(State(app.clone()), Extension(Caller::User), Path(a.id.clone()), Json(json!({ "on": false }))).await.unwrap();
        assert!(!enabled(&app, &a));
        // "Not now" changes nothing but the record.
        let (app2, dir2) = world();
        let c = app2.db.create_bot_on("Anchor", "#fff", "bean", "codex", Some("chatgpt-sub"), None, true);
        post_asked(State(app2.clone()), Extension(Caller::User), Json(json!({ "answer": "no" }))).await.unwrap();
        assert!(!enabled(&app2, &c));
        let Json(v) = list(State(app2.clone()), Extension(Caller::User)).await.unwrap();
        assert_eq!((v["asked"].clone(), v["showCard"].clone()), (json!(true), json!(false)));
        // "Yes" turns on the main Bot only: not another Bot that could inherit, not a key Bot.
        let (app3, dir3) = world();
        let d = app3.db.create_bot_on("Anchor", "#fff", "bean", "codex", Some("chatgpt-sub"), None, true);
        let k = app3.db.create_bot_on("Keyed", "#fff", "bean", "claude", Some("anthropic-api"), None, false);
        let o = app3.db.create_bot_on("Scout", "#fff", "bean", "claude", Some("claude-sub"), None, false);
        let Json(q) = list(State(app3.clone()), Extension(Caller::User)).await.unwrap();
        assert_eq!(q["question"]["title"], "Your ChatGPT account has apps connected. Let Anchor use them?");
        assert_eq!(q["question"]["body"], "Anchor can read with them. It asks you before it sends, deletes or changes anything. Other Bots stay off until you turn them on in their settings.");
        assert_eq!((q["question"]["yes"].clone(), q["question"]["no"].clone()), (json!("Yes"), json!("Not now")));
        let Json(a) = post_asked(State(app3.clone()), Extension(Caller::User), Json(json!({ "answer": "yes" }))).await.unwrap();
        assert_eq!(a["turnedOnFor"], "Anchor");
        assert!(enabled(&app3, &d) && !enabled(&app3, &k) && !switch_on(&app3, &k.id) && !enabled(&app3, &o) && !switch_on(&app3, &o.id));
        assert_eq!(status(post_asked(State(app3.clone()), Extension(Caller::User), Json(json!({ "answer": "maybe" }))).await), axum::http::StatusCode::BAD_REQUEST);
        for d in [dir, dir2, dir3] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[tokio::test]
    async fn a_bot_token_is_refused() {
        let (app, dir) = world();
        let a = app.db.create_bot_on("Anchor", "#fff", "bean", "codex", Some("chatgpt-sub"), None, true);
        let f = axum::http::StatusCode::FORBIDDEN;
        assert_eq!(status(list(State(app.clone()), Extension(Caller::Bot)).await), f);
        assert_eq!(status(put_bot(State(app.clone()), Extension(Caller::Bot), Path(a.id.clone()), Json(json!({ "on": true }))).await), f);
        assert_eq!(status(post_asked(State(app.clone()), Extension(Caller::Bot), Json(json!({ "answer": "yes" }))).await), f);
        assert!(!enabled(&app, &a) && asked(&app).is_none(), "a refused call changes nothing");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn hook_denies_inherited_tools_when_off() {
        let (app, dir) = world();
        let a = app.db.create_bot_on("Anchor", "#fff", "bean", "codex", Some("chatgpt-sub"), None, true);
        let t = "mcp__codex_apps__gmail_search_emails";
        assert_eq!(off_gate(&app, &a, t).unwrap()["decision"], "deny");
        assert!(off_gate(&app, &a, "mcp__gmail__search_threads").is_none(), "a botd app is not touched");
        settings::set(&app, &key(&a.id), "1");
        assert!(off_gate(&app, &a, t).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn extra_env_only_for_claude_off() {
        assert_eq!(extra_env("claude", false), vec![("ENABLE_CLAUDEAI_MCP_SERVERS", "false")]);
        assert!(extra_env("claude", true).is_empty());
        assert!(extra_env("codex", false).is_empty());
    }

    #[test]
    fn paid_apps_are_found_by_their_prefix_in_both_shapes() {
        use crate::review::{review, Facts, Verdict};
        assert_eq!(paid_app("mcp__claude_ai_Firecrawl__firecrawl_scrape"), Some("Firecrawl"));
        assert_eq!(paid_app("mcp__claude_ai_ElevenLabs__text_to_speech"), Some("ElevenLabs"));
        assert_eq!(paid_app("mcp__claude_ai_Apollo.io__search_people"), Some("Apollo"));
        assert_eq!(paid_app("mcp__codex_apps__semrush_domain_overview"), Some("Semrush"));
        assert_eq!(paid_app("mcp__codex_apps__hunter_find_email"), Some("Hunter"));
        assert_eq!(paid_app("mcp__claude_ai_Gmail__search_threads"), None);
        assert_eq!(paid_app("mcp__claude_ai_Notion__firecrawl_like"), None, "only the app part counts");
        assert_eq!(paid_app("mcp__firecrawl__scrape"), None, "an app botd added is not an inherited one");
        // A paid app asks even for a read; an unknown app's read stays free.
        let verdict = |t: &str| review(t, &json!({}), &Facts::default());
        for t in ["mcp__claude_ai_Firecrawl__firecrawl_search", "mcp__claude_ai_Similarweb__get_traffic", "mcp__codex_apps__apollo_search_people"] {
            match verdict(t) {
                Verdict::Ask(a) => assert_eq!((a.kind.as_str(), a.target.as_str()), ("connector_write", t), "{t}"),
                v => panic!("{t} must ask, got {v:?}"),
            }
        }
        assert_eq!(verdict("mcp__claude_ai_Acme__search_things"), Verdict::Allow);
    }

    #[test]
    fn reads_are_free_and_the_rest_asks() {
        use crate::review::{review, Facts, Verdict};
        let ask = |t: &str| matches!(review(t, &json!({}), &Facts::default()), Verdict::Ask(_));
        let allow = |t: &str| review(t, &json!({}), &Facts::default()) == Verdict::Allow;
        // Claude-shaped.
        assert!(allow("mcp__claude_ai_Gmail__gmail_search_threads"));
        assert!(allow("mcp__claude_ai_Google_Calendar__list_events"));
        assert!(ask("mcp__claude_ai_Gmail__gmail_send_message"));
        assert!(ask("mcp__claude_ai_Gmail__create_draft"));
        assert!(ask("mcp__claude_ai_Google_Drive__trash_file"));
        assert!(ask("mcp__claude_ai_Slack__slack_post_message"));
        // Codex-shaped.
        assert!(allow("mcp__codex_apps__gmail_search_emails"));
        assert!(allow("mcp__codex_apps__calendar_list_events"));
        assert!(ask("mcp__codex_apps__gmail_send_email"));
        assert!(ask("mcp__codex_apps__github_create_issue"));
        assert!(ask("mcp__codex_apps__notion_update_page"));
        // Unclear words ask (fail closed), also with a read word beside a write word.
        assert!(ask("mcp__codex_apps__gmail_do_it"));
        assert!(ask("mcp__codex_apps__drive_get_and_delete"));
        // Claude-shaped names that START with a read verb must still ask (the old prefix rule let these through).
        for t in [
            "mcp__claude_ai_Google_Drive__get_and_delete",
            "mcp__claude_ai_Gmail__fetch_and_trash_thread",
            "mcp__claude_ai_Gmail__list_then_send",
            "mcp__claude_ai_Stripe__find_or_create_customer",
            "mcp__claude_ai_X__countersign_contract",
            "mcp__claude_ai_Shop__check_out_cart",
            "mcp__codex_apps__list_then_send",
        ] {
            assert!(ask(t), "{t} must ask");
        }
        assert!(allow("mcp__claude_ai_Google_Drive__search_files") && allow("mcp__claude_ai_Gmail__get_message"));
        // Real Vercel tools and look-alikes that change something must ask; whole words, so design reads pass.
        for t in [
            "mcp__claude_ai_Vercel__get_access_to_vercel_url",
            "mcp__claude_ai_Vercel__rerequest_check",
            "mcp__claude_ai_Drive__get_or_make_folder",
            "mcp__claude_ai_Reports__fetch_or_generate_report",
            "mcp__claude_ai_X__get_lock",
            "mcp__claude_ai_X__list_unsubscribe",
            "mcp__codex_apps__drive_get_or_make_folder",
            "mcp__claude_ai_X__open_ticket",
            "mcp__claude_ai_X__mark_read",
            "mcp__claude_ai_X__retry_job",
        ] {
            assert!(ask(t), "{t} must ask");
        }
        for t in ["mcp__claude_ai_X__get_signed_url", "mcp__claude_ai_X__get_presigned_url", "mcp__claude_ai_X__get_signin_link", "mcp__claude_ai_X__get_esign_link", "mcp__claude_ai_X__check_in_guest"] {
            assert!(!super::is_read_only(t), "{t} must ask");
        }
        for t in ["mcp__claude_ai_Figma__get_design", "mcp__claude_ai_Canva__search_designs", "mcp__claude_ai_Drive__read_file", "mcp__claude_ai_Calendar__list_events"] {
            assert!(allow(t), "{t} must pass");
        }
        // Odd shapes with no mcp__ prefix cannot slip through with no card.
        assert!(ask("codex_apps__gmail_send_email"));
        assert!(ask("gmail.send_email"));
        // The harness's own tools are not touched.
        assert!(allow("Glob") && allow("WebSearch"));
    }

    #[tokio::test]
    async fn antigravity_inherited_tools_respect_switch_and_review_rules() {
        use crate::review::{review, Facts, Verdict};
        let (app, dir) = world();
        let agy = app.db.create_bot_on("Anchor", "#fff", "bean", "agy", Some("antigravity-sub"), None, true);
        let Json(v) = list(State(app.clone()), Extension(Caller::User)).await.unwrap();
        let row = v["bots"].as_array().unwrap().iter().find(|b| b["id"] == agy.id).unwrap().clone();
        assert_eq!((row["canInherit"].clone(), row["plan"].clone(), row["on"].clone()), (json!(true), json!("Antigravity"), json!(false)));
        assert_eq!(off_gate(&app, &agy, "mcp__agy_gmail__list_messages").unwrap()["decision"], "deny");
        assert_eq!(off_gate(&app, &agy, "mcp__agy__gmail_list_messages").unwrap()["decision"], "deny");
        settings::set(&app, &key(&agy.id), "1");
        assert!(off_gate(&app, &agy, "mcp__agy_gmail__list_messages").is_none());
        assert_eq!(paid_app("mcp__agy_Firecrawl__scrape"), Some("Firecrawl"));
        assert_eq!(paid_app("mcp__agy__firecrawl_scrape"), Some("Firecrawl"));
        assert_eq!(review("mcp__agy_gmail__list_messages", &json!({}), &Facts::default()), Verdict::Allow);
        assert!(matches!(review("mcp__agy_gmail__send_message", &json!({}), &Facts::default()), Verdict::Ask(a) if a.kind == "send_message"));
        assert!(matches!(review("mcp__agy_Firecrawl__scrape", &json!({}), &Facts::default()), Verdict::Ask(a) if a.kind == "connector_write"));
        assert!(matches!(review("agy:schedule", &json!({}), &Facts::default()), Verdict::Ask(_)));
        let plug_home = dir.join("plug-home");
        std::fs::create_dir_all(plug_home.join(".gemini/config/plugins/canva")).unwrap();
        std::fs::create_dir_all(plug_home.join(".gemini/config/plugins/notion")).unwrap();
        std::fs::create_dir_all(plug_home.join(".gemini/config/plugins/.hidden")).unwrap();
        assert_eq!(agy_installed_plugins_in(Some(&plug_home)), vec!["canva".to_string(), "notion".to_string()]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
