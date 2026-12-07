//! Approval-kind classification for external MCP / OAuth connectors.

use serde_json::Value;

/// Words (whole words in the tool's name, camelCase split) that mean the tool reaches another person.
/// Hard words reach even next to a label; soft words (message, mail ...) are silenced by a draft or a label.
const HARD_WORDS: &[&str] = &["send", "sent", "resend", "reply", "replyall", "forward", "invite", "invites", "invitation", "invitations", "respond", "rsvp", "notify", "broadcast"];
/// Reaching the public or the team: posts and shares.
const POST_WORDS: &[&str] = &["share", "shares", "post", "posts", "publish", "tweet"];
const SOFT_WORDS: &[&str] = &[
    "message", "messages", "email", "emails", "mail", "sms", "mms", "dm", "dms", "ping", "mention", "call", "calls", "campaign", "campaigns", "sequence",
    "sequences",
];
/// "assign" reaches someone only with a person or a task after it ("assign_task", "assign_to_user"); not "assign_alias".
const ASSIGN_WORDS: &[&str] = &["assign", "assigns", "reassign"];
const ASSIGN_TARGETS: &[&str] = &[
    "task", "tasks", "issue", "issues", "ticket", "tickets", "user", "users", "member", "members", "person", "people", "teammate", "owner", "reviewer",
    "reviewers", "contact", "contacts", "story", "todo", "card", "lead", "leads", "conversation", "thread",
];
/// Words naming the people of an event: a tool made for them tells them.
const ATTENDEE_WORDS: &[&str] = &["attendee", "attendees", "guest", "guests", "invitee", "invitees", "registrant", "registrants", "participant", "participants"];
/// Long stems matched anywhere in the name ("sendmessage", "invitation").
const REACH_STEMS: &[&str] = &["send", "reply", "forward", "email", "message", "notify", "invit", "respond", "rsvp"];
const POST_STEMS: &[&str] = &["publish", "tweet"];
/// Input fields (name with `_` and `-` removed, lowercased) that hold the other people of an event.
const GUEST_FIELDS: &[&str] = &[
    "attendees", "attendee", "guests", "guest", "invitees", "invitee", "attendeeemails", "guestemails", "inviteeemails", "addedattendees",
    "addedattendeeemails", "requiredattendees", "optionalattendees", "addattendees", "addguests", "removedattendeeemails", "removedattendees",
    "removeattendees", "removeguests",
];
/// Input fields that say the guests are told. True unless "none"/false/empty.
const NOTICE_FIELDS: &[&str] = &["sendupdates", "sendnotifications", "notifyattendees", "notify", "notificationlevel", "sendnotification", "notifyguests"];
const ASSIGNEE_FIELDS: &[&str] = &["assignee", "assigneeid", "assigneeemail", "assignees", "assignedto", "assignto"];

#[derive(PartialEq, Clone, Copy, Debug)]
enum Reach {
    Post,
    Send,
}

fn filled(v: &Value) -> bool {
    match v {
        Value::Array(a) => !a.is_empty(),
        Value::String(s) => !s.trim().is_empty(),
        Value::Object(o) => !o.is_empty(),
        _ => false,
    }
}

/// The words of a tool's name: split on `_`, `-`, spaces and camelCase, lowercased.
fn name_parts(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut prev_lower = false;
    for ch in name.chars() {
        if !ch.is_alphanumeric() {
            if !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
            prev_lower = false;
            continue;
        }
        if ch.is_uppercase() && prev_lower && !cur.is_empty() { out.push(std::mem::take(&mut cur)); }
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
        cur.extend(ch.to_lowercase());
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

fn reach(action: &str, input: &Value) -> Option<Reach> {
    let action = action.rsplit("__").next().unwrap_or(action);
    if crate::features::inherit::is_read_only(action) {
        return None;
    }
    let words = name_parts(action);
    let has_word = |w: &str| words.iter().any(|x| x == w);
    let any_word = |list: &[&str]| words.iter().any(|x| list.contains(&x.as_str()));
    let flat = words.join("_");
    let hard = any_word(HARD_WORDS)
        || any_word(POST_WORDS)
        || ["send", "reply", "forward", "invit", "respond", "rsvp", "notify"].iter().any(|st| flat.contains(st))
        || POST_STEMS.iter().any(|st| flat.contains(st));
    let slack_draft_saver = flat == "slack_send_message_draft";
    let event = any_word(&["event", "events", "meeting", "meetings", "appointment", "appointments", "invite", "invites"]);
    let tidy = !event && ["spam", "trash", "untrash", "restore", "archive", "unarchive"].iter().any(|w| has_word(w));
    let joined_reach = any_word(&["email", "emails", "mail", "message", "messages", "dm", "dms", "ping", "mention", "call", "calls", "sms", "text"])
        && any_word(&["and", "to", "then", "user", "users", "owner", "sender", "contact", "recipient", "person", "people", "team", "customer", "client", "lead"]);
    let own = if flat.contains("draft") { slack_draft_saver || (!hard && !joined_reach) } else if flat.contains("label") || tidy { !hard && !joined_reach } else { false };
    if !own {
        let position = |w: &str| words.iter().position(|x| x == w);
        let assigns = words.iter().enumerate().any(|(i, w)| ASSIGN_WORDS.contains(&w.as_str()) && words[i + 1..].iter().any(|n| ASSIGN_TARGETS.contains(&n.as_str())));
        let first_call = words.first().is_some_and(|f| f == "call" || f == "calls");
        let tool_call = first_call && words.get(1).is_some_and(|n| matches!(n.as_str(), "tool" | "tools" | "webhook" | "api" | "function" | "fn" | "hook" | "handler" | "method" | "mcp" | "endpoint"));
        let calls = (has_word("call") || has_word("calls")) && !tool_call;
        let pings = position("ping").is_some_and(|i| words.get(i + 1).is_some_and(|n| !["tool", "webhook", "api", "function", "server", "service", "host", "endpoint", "status", "health"].contains(&n.as_str())));
        let campaign_setting = any_word(&["budget", "name", "title", "settings", "tag", "tags", "folder", "color", "description", "notes"]);
        let campaigns = any_word(&["campaign", "campaigns", "sequence", "sequences"]) && !campaign_setting;
        let soft = words.iter().any(|w| SOFT_WORDS.contains(&w.as_str()) && !matches!(w.as_str(), "call" | "calls" | "ping" | "campaign" | "campaigns" | "sequence" | "sequences"));
        let send_hit = any_word(HARD_WORDS)
            || soft
            || calls
            || pings
            || campaigns
            || assigns
            || any_word(ATTENDEE_WORDS)
            || REACH_STEMS.iter().any(|st| flat.contains(st))
            || (has_word("request") && has_word("access"));
        if send_hit {
            return Some(Reach::Send);
        }
        if any_word(POST_WORDS) || POST_STEMS.iter().any(|st| flat.contains(st)) {
            return Some(Reach::Post);
        }
        if has_assignee(input, 6) {
            return Some(Reach::Send);
        }
    }
    let event = any_word(&["event", "events", "meeting", "meetings", "appointment", "appointments", "invite"]) || flat.contains("event");
    if event && !own {
        if guests_in(input, 6, false) {
            return Some(Reach::Send);
        }
        let changes = any_word(&["update", "edit", "modify", "change", "reschedule", "delete", "cancel", "remove", "move", "patch"]);
        let meeting_itself = words.iter().rposition(|w| w == "meeting" || w == "meetings").is_some_and(|i| words[i + 1..].iter().all(|w| ["id", "time", "date", "room", "at", "now"].contains(&w.as_str())));
        if changes && meeting_itself {
            return Some(Reach::Send);
        }
    }
    None
}

/// Does this connected tool reach another person?
pub fn reaches_others(action: &str, input: &Value) -> bool {
    reach(action, input).is_some()
}

fn norm_key(k: &str) -> String {
    k.chars().filter(|c| *c != '_' && *c != '-').flat_map(char::to_lowercase).collect()
}

fn guests_in(v: &Value, depth: u8, in_update: bool) -> bool {
    if depth == 0 {
        return false;
    }
    match v {
        Value::Array(a) => a.iter().any(|x| guests_in(x, depth - 1, in_update)),
        Value::Object(m) => m.iter().any(|(k, x)| {
            let k = norm_key(k);
            let noticed = match x {
                Value::Bool(b) => *b,
                Value::String(s) => !matches!(s.trim().to_lowercase().as_str(), "" | "none" | "false" | "no" | "off"),
                _ => false,
            };
            (GUEST_FIELDS.contains(&k.as_str()) && (filled(x) || (in_update && x.is_array())))
                || (NOTICE_FIELDS.contains(&k.as_str()) && noticed)
                || (matches!(k.as_str(), "rsvp" | "responsestatus") && (filled(x) || matches!(x, Value::Bool(true))))
                || (matches!(k.as_str(), "updatetype" | "type" | "kind" | "action") && x.as_str().is_some_and(|s| s.eq_ignore_ascii_case("rsvp")))
                || guests_in(x, depth - 1, in_update || k == "update")
        }),
        _ => false,
    }
}

fn is_me(x: &Value) -> bool {
    let me = |s: &str| matches!(s.trim().to_lowercase().as_str(), "me" | "@me" | "self" | "myself");
    match x {
        Value::String(s) => me(s),
        Value::Array(a) => !a.is_empty() && a.iter().all(|e| e.as_str().is_some_and(me)),
        _ => false,
    }
}

fn has_assignee(v: &Value, depth: u8) -> bool {
    if depth == 0 {
        return false;
    }
    match v {
        Value::Array(a) => a.iter().any(|x| has_assignee(x, depth - 1)),
        Value::Object(m) => m.iter().any(|(k, x)| {
            (ASSIGNEE_FIELDS.contains(&norm_key(k).as_str()) && filled(x) && !is_me(x))
                || has_assignee(x, depth - 1)
        }),
        _ => false,
    }
}

/// The kind for a connected tool, from its name and what it is sent.
pub(super) fn connector_kind(action: &str, input: &Value) -> &'static str {
    let lower = action.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if has(&["pay", "purchase", "buy", "checkout", "charge", "refund", "transfer", "domain", "invoice", "subscribe"]) {
        return "pay";
    }
    let sql = input.to_string().to_lowercase();
    if lower.contains("sql") && (["drop ", "delete from", "truncate "].iter().any(|w| sql.contains(w)) || (sql.contains("update ") && sql.contains(" set ") && !sql.contains(" where "))) {
        return "delete";
    }
    match reach(action, input) {
        Some(Reach::Send) => "send_message",
        Some(Reach::Post) if has(&["delete", "trash", "remove", "destroy", "purge", "cancel", "drop", "wipe", "erase", "truncate", "clear"]) => "delete",
        Some(Reach::Post) => "post_public",
        None if has(&["delete", "trash", "remove", "destroy", "purge", "cancel", "drop", "wipe", "erase", "truncate", "clear"]) => "delete",
        None if has(&["publish", "post", "tweet", "share", "comment"]) => "post_public",
        None if has(&["deploy"]) => {
            if input.to_string().to_lowercase().contains("prod") { "deploy_prod" } else { "deploy_preview" }
        }
        None => "connector_write",
    }
}

/// The kind a connected tool had before the reach check existed: old block rules match this.
pub fn legacy_kind(action: &str) -> &'static str {
    let lower = action.rsplit("__").next().unwrap_or(action).to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    if has(&["delete", "trash", "remove", "destroy", "purge", "cancel"]) {
        "delete"
    } else if has(&["publish", "post", "tweet", "share", "comment"]) {
        "post_public"
    } else {
        "connector_write"
    }
}
