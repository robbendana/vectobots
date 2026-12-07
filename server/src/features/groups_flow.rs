//! Group chats, packages 3 and 4: the flow buttons ("Ask as a Huddle", "Make it a Sprint") and the head Bot's
//! Group chats. A child of `groups`.
//!
//! Flow (owner routes): the chat's own Bots and lead carry over; nothing is retyped.
//! Head-made chats (`botctl group new`, `botctl group burst`): the same rules as the head Bot's Sprints and Huddles
//! (`features::spinup`): head Bot only, card-free only when the run was started by the owner's own message that asks for
//! it, 1 Group chat per owner message, 3 head-made Groups or Sprints running at once (the 4th needs the card), the $15
//! card-free day total, and ONE head-made burst per spin-up. Never from inside a room, a Sprint or a group run.

use super::*;
use crate::features::rooms::{finish_later, only_primary};
use crate::features::{from_bot, huddles, rooms, rules, spinup};

/// The owner's last message in the chat (a plain message of theirs, not a system line).
fn last_owner_message(app: &App, group_id: &str) -> Option<GMsg> {
    app.db.with(|c| msgs_where(c, "WHERE group_id = ? AND author_bot IS NULL AND kind = 'say' ORDER BY id DESC LIMIT 1", [group_id]).into_iter().next())
}

pub(super) async fn to_huddle_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let g = load(&app, &id)?;
    if g.status == "archived" {
        return Err(conflict("This group chat is archived."));
    }
    let q = last_owner_message(&app, &g.id).ok_or_else(|| bad("Write a message first: the question is your last message in this chat."))?;
    let members = app.db.with(|c| member_ids(c, &g.id));
    let (hid, aid) = huddles::open_from_group(&app, &format!("{} huddle", g.name), &g.lead, &members, &q.full_text)?;
    Ok(Json(json!({ "huddleId": hid, "askId": aid, "name": format!("{} huddle", clip_chars(&g.name, 53)), "question": clip_chars(&q.full_text, 500) })))
}

/// The goal of a Sprint made from a chat: the pinned messages, else the owner's last message (200 characters).
fn goal_of(app: &App, g: &Group) -> Option<String> {
    let pins = app.db.with(|c| msgs_where(c, "WHERE group_id = ? AND pinned = 1 AND kind != 'react' ORDER BY id", [&g.id]));
    let text = if pins.is_empty() { crate::features::files::without_reply_quotes(&last_owner_message(app, &g.id)?.full_text) } else { pins.iter().map(|m| crate::features::files::without_reply_quotes(&m.full_text).trim_end_matches('.').to_string()).collect::<Vec<_>>().join(". ") };
    Some(clip_chars(&text, 200))
}

/// "Make it a Sprint": a PROPOSED Sprint. The usual approval card appears in the lead's chat with the Bots, the lead,
/// the goal and the $5 default cap; the Sprint opens when the owner taps OK, so no id exists yet.
pub(super) async fn to_sprint_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, body: Option<Json<Value>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let g = load(&app, &id)?;
    if g.status == "archived" {
        return Err(conflict("This group chat is archived."));
    }
    let goal = goal_of(&app, &g).ok_or_else(|| bad("Pin a decision or write a message first: the goal comes from them."))?;
    let lead = app.db.bot(&g.lead).ok_or_else(|| bad("The lead Bot is gone."))?;
    let members = app.db.with(|c| member_ids(c, &g.id));
    let budget = match body.as_ref().and_then(|b| b.0.get("budgetUsd")).filter(|x| !x.is_null()) {
        None => 0.0,
        Some(x) => x.as_f64().ok_or_else(|| bad("The budget must be a number."))?,
    };
    // The Sprint's name must be new among the Sprints: the chat's name, then "name 2"...
    let mut last: Option<ApiError> = None;
    for n in 1..=20 {
        let name = if n == 1 { clip_chars(&g.name, 60) } else { format!("{} {n}", clip_chars(&g.name, 56)) };
        match rooms::owner_propose(&app, &lead, &name, &goal, members.clone(), budget) {
            Ok(name) => return Ok(Json(json!({ "proposed": true, "name": name, "goal": goal, "budgetUsd": budget, "botId": lead.id, "members": members, "sprintId": null }))),
            Err(e) if e.1.contains("There is already a") => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| conflict("Could not name the Sprint.")))
}

// ---------------------------------------------------------------------------
// The head Bot
// ---------------------------------------------------------------------------

/// Makes a Group chat with its Bots. The caller has checked who may. Returns its id.
fn make_group(app: &Arc<App>, name: &str, lead: &str, members: &[String]) -> Result<String, ApiError> {
    remember(app);
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(bad("A group chat needs a name of 1 to 60 characters."));
    }
    if members.len() < MEMBERS_MIN || members.len() > MEMBERS_MAX {
        return Err(bad("A group chat has 2 to 6 Bots."));
    }
    if !members.iter().any(|m| m == lead) {
        return Err(bad("The lead must be one of the group chat's Bots."));
    }
    let id = crate::short_id();
    let at = now();
    app.db.with(|c| {
        if name_taken(c, name, None) {
            return Err(conflict(format!("There is already a group chat named {name}.")));
        }
        c.execute(
            "INSERT INTO group_chats (id, name, lead_bot, daily_cap_usd, spent_today_usd, spent_day, status, stop_reason, created_at, updated_at) VALUES (?, ?, ?, ?, 0, '', 'active', '', ?, ?)",
            params![id, name, lead, DEFAULT_CAP, at, at],
        )
        .ok();
        for m in members {
            c.execute("INSERT OR IGNORE INTO group_members (group_id, bot_id) VALUES (?, ?)", params![id, m]).ok();
        }
        Ok(())
    })?;
    changed(app, &id);
    Ok(id)
}

struct New {
    name: String,
    lead: String,
    members: Vec<String>,
    first: String,
}

/// Makes the chat and posts the head Bot's first line (a Bot's message wakes nobody).
fn open_group(app: &Arc<App>, head: &Bot, n: &New) -> Result<String, ApiError> {
    let id = make_group(app, &n.name, &n.lead, &n.members)?;
    if !n.first.is_empty() {
        let (shown, clipped) = clip_say(&n.first);
        insert_message(app, &id, Some(&head.id), &shown, &n.first, clipped, "say", None, None);
    }
    Ok(id)
}

fn new_text(app: &App, n: &New) -> String {
    let names: Vec<String> = n.members.iter().map(|m| bot_name(app, m)).collect();
    format!("Start a group chat: {}", format_args!("{} ({}, lead {})", n.name, names.join(", "), bot_name(app, &n.lead)))
}

/// `botctl group new`: the head Bot makes a Group chat.
pub(super) async fn new_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    remember(&app);
    let from = from_bot(&app, &v)?;
    only_primary(&app, &from)?;
    let name = text_of(&v, "name");
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(bad("A group chat needs a name of 1 to 60 characters."));
    }
    let members = members_from(&app, &v["members"])?;
    if members.len() < MEMBERS_MIN || members.len() > MEMBERS_MAX {
        return Err(bad("A group chat has 2 to 6 Bots."));
    }
    let lead = match v["lead"].as_str().filter(|s| !s.trim().is_empty()) {
        Some(k) => find_bot(&app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?.id,
        None => return Err(bad("A group chat needs a lead: --lead \"<Bot>\".")),
    };
    if !members.contains(&lead) {
        return Err(bad("The lead must be one of the group chat's Bots."));
    }
    let first = text_of(&v, "first");
    if first.chars().count() > OWNER_TEXT_MAX {
        return Err(bad("The first message is too long. Keep it to 2000 characters or fewer."));
    }
    if app.db.with(|c| name_taken(c, &name, None)) {
        return Err(conflict(format!("There is already a group chat named {name}.")));
    }
    let n = New { name, lead, members, first };
    // Card-free only when the server sees the owner's own message asking for it. The flag is just a request.
    let mut why = String::new();
    if v["ownerSaid"] == json!(true) {
        match spinup::owner_run(&app, &from, "group") {
            None => why = "this was not started by your own message asking for it".to_string(),
            Some(mid) => match spinup::reserve(&app, mid, "group", spinup::GROUP_DAY_USD) {
                Ok(rid) => {
                    return match open_group(&app, &from, &n) {
                        Ok(id) => {
                            spinup::attach(&app, rid, &id);
                            let line = format!("Group chat '{}' started, {} Bots, cap ${}", n.name, n.members.len(), DEFAULT_CAP as i64);
                            spinup::report(&app, &from, &line);
                            Ok(format!("Done, with no card because you asked for it. {line}. Its id is {id}. The owner has a one-line report. Do not post in it again unless the owner asks."))
                        }
                        Err(e) => {
                            spinup::release(&app, rid);
                            Err(e)
                        }
                    };
                }
                Err(e) => why = e,
            },
        }
    }
    let app2 = app.clone();
    Ok(finish_later(app.clone(), from.id.clone(), async move {
        let what = new_text(&app2, &n);
        let mut detail = format!("The group chat has a ${} daily cap. Bots speak only when named or when you open a burst.", DEFAULT_CAP as i64);
        if !why.is_empty() {
            detail += &format!("\nYour OK is needed because {why}.");
        }
        activity::log(&app2, Some(&from.id), "approval_asked", &format!("Asked: {what}"), Some(rooms::PROPOSE_RULE), None);
        match app2.approve(&from, &what, &detail, json!({ "rule": rooms::PROPOSE_RULE }), rules::APPROVAL_WAIT).await {
            Some(label) if label.starts_with("Approve") => match open_group(&app2, &from, &n) {
                Ok(id) => format!("The owner approved. The group chat {} is open (id {id}).", n.name),
                Err(e) => format!("Nothing was started: {} Fix it and try again.", e.1),
            },
            Some(_) => {
                activity::log(&app2, Some(&from.id), "denied", &format!("You denied: {what}"), Some(rooms::PROPOSE_RULE), None);
                "The owner said no, so nothing was started. Don't ask again unless they ask.".into()
            }
            None => "The owner didn't answer in time, so nothing was started. Tell them in one line; they can ask again.".into(),
        }
    })
    .await)
}

/// `botctl group burst`: the head Bot's ONE burst in a Group chat it just made for the owner's message.
pub(super) async fn burst_api(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    remember(&app);
    let from = from_bot(&app, &v)?;
    only_primary(&app, &from)?;
    let key = text_of(&v, "group");
    let g: Group = app
        .db
        .with(|c| c.query_row("SELECT id FROM group_chats WHERE (id = ?1 OR lower(name) = lower(?1)) AND status = 'active' ORDER BY created_at DESC LIMIT 1", [&key], |r| r.get::<_, String>(0)).optional().ok().flatten().and_then(|id| get_group(c, &id)))
        .ok_or_else(|| not_found("Group chat"))?;
    let Some(mid) = spinup::owner_run(&app, &from, "group") else {
        return Err(forbidden("A burst needs the owner's tap, except one from your head Bot's run on the owner's own message that asked for it."));
    };
    let rid = spinup::reserve_burst(&app, mid, &g.id).map_err(|e| forbidden(format!("No burst: {e}.")))?;
    match burst::open(&app, &g.id, v["topic"].as_str().unwrap_or(""), Some(&from)) {
        Ok(_) => {
            spinup::attach(&app, rid, &g.id);
            spinup::report(&app, &from, &format!("Burst started in '{}': the Bots discuss it, then the lead posts a one-line summary", g.name));
            Ok("The burst is open. The lead leads, then posts the summary. Do not post in the chat yourself.".into())
        }
        Err(e) => {
            spinup::release(&app, rid);
            Err(e)
        }
    }
}
