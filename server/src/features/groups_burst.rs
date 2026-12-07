//! Bursts ("Let the Bots discuss"): a bounded Bot-to-Bot talk inside a Group chat. A child of `groups`.
//! Plan: group-chats v2, rules 5 to 8 and section 2B.
//!
//! - The owner opens one burst (`POST /api/groups/:id/burst`, or "@all hash this out"). The lead leads; Bots address
//!   each other one to one: every burst message goes to exactly one member (`--tag`).
//! - The server stops the burst at the first of: 6 Bot messages, 2 messages from one Bot to the same Bot, 90 seconds of
//!   runs, $0.40 of cost, or the owner's Stop. A run still going when the cost reaches 120% of the cap is stopped.
//! - A burst is talk only: a Bot in a burst run cannot give jobs, share files, propose rooms or spin up anything
//!   (`features::from_bot` refuses every Bot command except the group commands).
//! - After it stops the lead gets one more run for the one-line summary "Agreed: ... Open: ...". The summary is posted
//!   and pinned, replacing the previous summary pin (5 pins at most: when the chat is full the summary shows
//!   `pinProposed` and the owner pins it). No summary run when the owner stopped the burst or paused the chat.
//! - Then silence until the owner speaks. One burst at a time per chat. A new burst needs a new request.

use super::*;

pub(super) const BURST_MSGS: i64 = 6;
pub(super) const BURST_PAIR: i64 = 2;
pub(super) const BURST_MS: i64 = 90_000;
/// The most one burst may cost, from the Limits page (a row that starts at No limit); no row means no cost stop.
pub(super) fn burst_cost(app: &App) -> f64 {
    crate::features::all_limits::amount_of(app, "burst", "run").unwrap_or(f64::INFINITY)
}
/// A run still going when the burst has cost this multiple of its cap is stopped (same as a Sprint).
const HARD_STOP: f64 = 1.2;
const TOPIC_MAX: usize = 300;

/// What the burst's runs that are going now have cost so far, per (app, run message).
static LIVE: Mutex<Vec<((usize, i64), f64)>> = Mutex::new(Vec::new());

#[derive(Clone, Debug)]
pub(super) struct Burst {
    pub id: i64,
    pub group_id: String,
    pub topic: String,
    /// open (talking) | summary (the lead writes the summary) | ended
    pub state: String,
    pub reason: String,
    pub msgs: i64,
    pub run_ms: i64,
    pub cost: f64,
    pub started: i64,
    pub ended: Option<i64>,
    pub summary: Option<i64>,
    pub head_made: bool,
}

pub(super) const BURST_COLS: &str = "id, group_id, topic, state, end_reason, bot_msgs, run_ms, cost_usd, started_at, ended_at, summary_msg, head_made";

pub(super) fn burst_row(r: &rusqlite::Row) -> rusqlite::Result<Burst> {
    Ok(Burst {
        id: r.get(0)?,
        group_id: r.get(1)?,
        topic: r.get(2)?,
        state: r.get(3)?,
        reason: r.get(4)?,
        msgs: r.get(5)?,
        run_ms: r.get(6)?,
        cost: r.get(7)?,
        started: r.get(8)?,
        ended: r.get(9)?,
        summary: r.get(10)?,
        head_made: r.get::<_, i64>(11)? != 0,
    })
}

pub(super) fn get_burst(c: &Connection, id: i64) -> Option<Burst> {
    c.query_row(&format!("SELECT {BURST_COLS} FROM group_bursts WHERE id = ?"), [id], burst_row).optional().ok().flatten()
}

/// The chat's burst that is still going (talking, or waiting for its summary).
pub(super) fn active_burst(c: &Connection, group_id: &str) -> Option<Burst> {
    c.query_row(&format!("SELECT {BURST_COLS} FROM group_bursts WHERE group_id = ? AND state IN ('open', 'summary') ORDER BY id DESC LIMIT 1"), [group_id], burst_row).optional().ok().flatten()
}

fn last_burst(c: &Connection, group_id: &str) -> Option<Burst> {
    c.query_row(&format!("SELECT {BURST_COLS} FROM group_bursts WHERE group_id = ? ORDER BY id DESC LIMIT 1"), [group_id], burst_row).optional().ok().flatten()
}

fn reason_sentence(reason: &str) -> &'static str {
    match reason {
        "count" => "6 Bot messages were posted",
        "pair" => "one Bot wrote twice to the same Bot",
        "time" => "it used its 90 seconds",
        "cost" => "it reached its cost cap",
        "owner" => "the owner stopped it",
        "quiet" => "nobody had more to add",
        "paused" => "the chat was paused",
        "archived" => "the chat was archived",
        _ => "it ended",
    }
}

/// The burst as the screen sees it.
pub(super) fn burst_json(app: &App, b: &Burst) -> Value {
    let live = live_cost(app, b.id);
    json!({
        "id": b.id, "state": b.state, "topic": b.topic, "endReason": b.reason, "headMade": b.head_made,
        "messages": b.msgs, "maxMessages": BURST_MSGS, "maxPerPair": BURST_PAIR,
        "runSeconds": b.run_ms / 1000, "maxSeconds": BURST_MS / 1000,
        "costUsd": b.cost + live, "maxCostUsd": if burst_cost(app).is_finite() { burst_cost(app) } else { 0.0 },
        "summaryMessageId": b.summary, "startedAt": b.started, "endedAt": b.ended,
    })
}

/// The chat's burst for GET /api/groups/:id: the one going now, else the last one, else null.
pub(super) fn latest_json(app: &App, group_id: &str) -> Value {
    match app.db.with(|c| active_burst(c, group_id).or_else(|| last_burst(c, group_id))) {
        Some(b) => burst_json(app, &b),
        None => Value::Null,
    }
}

// ---------------------------------------------------------------------------
// Runs
// ---------------------------------------------------------------------------

/// The burst a group run belongs to (None for an ordinary turn run).
pub(super) fn burst_of_run(app: &App, message_id: i64) -> Option<i64> {
    app.db.with(|c| c.query_row("SELECT burst_id FROM group_runs WHERE message_id = ? AND burst_id > 0", [message_id], |r| r.get(0)).optional().ok().flatten())
}

/// True while this Bot is working on a burst run (talk only: no jobs, no files, no spin-ups).
pub fn in_burst_run(app: &App, bot_id: &str) -> bool {
    match app.current_task(bot_id) {
        Some((mid, role)) if role == "group" => burst_of_run(app, mid).is_some(),
        _ => false,
    }
}

fn live_cost(app: &App, burst_id: i64) -> f64 {
    let me = app as *const App as usize;
    let mine: Vec<(i64, f64)> = LIVE.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|((a, _), _)| *a == me).map(|((_, m), v)| (*m, *v)).collect();
    mine.into_iter().filter(|(m, _)| burst_of_run(app, *m) == Some(burst_id)).map(|(_, v)| v).sum()
}

/// The first stop rule that holds for a burst that is talking, in the order count, time, cost.
fn limit_hit(app: &App, b: &Burst) -> Option<&'static str> {
    if b.msgs >= BURST_MSGS {
        Some("count")
    } else if b.run_ms >= BURST_MS {
        Some("time")
    } else if b.cost + live_cost(app, b.id) >= burst_cost(app) - 1e-9 {
        Some("cost")
    } else {
        None
    }
}

fn run_message(app: &App, g: &Group, b: &Burst, bot_id: &str, role: &str, trigger_id: i64) -> String {
    let (pins, recent, trigger, members) = app.db.with(|c| {
        let pins = msgs_where(c, "WHERE group_id = ? AND pinned = 1 AND kind != 'react' ORDER BY id LIMIT 5", [&g.id]);
        let mut recent = msgs_where(c, "WHERE group_id = ? AND kind IN ('say', 'system') AND id != ? ORDER BY id DESC LIMIT ?", params![g.id, trigger_id, CONTEXT]);
        recent.reverse();
        (pins, recent, get_msg(c, trigger_id), member_ids(c, &g.id))
    });
    let line = |m: &GMsg| format!("- {}: {}", author_label(app, &m.author), clip_chars(&m.text, 500));
    let me = bot_name(app, bot_id);
    let mut s = format!(
        "(Group chat \"{}\". A BURST is going: the owner let the Bots discuss. Text you write here outside these commands is read by nobody. Act only with the botctl commands named below.)\nYou are {me}. Members: {}. The lead is {}.\n",
        g.name,
        members.iter().map(|m| bot_name(app, m)).collect::<Vec<_>>().join(", "),
        bot_name(app, &g.lead),
    );
    if !b.topic.is_empty() {
        s += &format!("Topic: {}\n", clip_chars(&b.topic, 300));
    }
    if role == "summary" {
        s += &format!(
            "The burst is over ({}). You are the lead: write ONE line of {WORDS} words at most, exactly in this form: \"Agreed: ... Open: ...\". No --tag. Say it once.\n",
            reason_sentence(&b.reason)
        );
    } else {
        let first = trigger.as_ref().is_none_or(|t| t.author.is_none());
        s += &if first {
            "You are the lead: start by addressing one Bot with the first question or proposal.\n".to_string()
        } else {
            let from = trigger.as_ref().map(|t| author_label(app, &t.author)).unwrap_or_default();
            format!("{from} wrote to you. Answer them, or move the problem to one other Bot.\n")
        };
        s += &format!(
            "Burst rules: talk only. No jobs, no files, no approvals, no tags other than the one addressee; the server refuses them. Speak to exactly one Bot at a time with --tag, move the problem forward, never restate. Agree, or disagree with one reason. {} of {BURST_MSGS} messages are used. The server ends the burst at {BURST_MSGS} messages, {BURST_PAIR} messages between the same two Bots, 90 seconds, or its cost cap; then the lead posts the summary.\n",
            b.msgs
        );
    }
    if !pins.is_empty() {
        s += "Pinned:\n";
        for m in &pins {
            s += &(line(m) + "\n");
        }
    }
    let recent: Vec<&GMsg> = recent.iter().filter(|m| !m.pinned).collect();
    if !recent.is_empty() {
        s += "Last messages:\n";
        for m in recent {
            s += &(line(m) + "\n");
        }
    }
    if role != "summary"
        && let Some(t) = trigger
    {
        s += &format!("New message from {}: \"{}\"\n", author_label(app, &t.author), clip_chars(&t.full_text, 1000));
    }
    let bin = botctl(app);
    if role == "summary" {
        s + &format!("Command (run exactly this):\n  {bin} group say \"{}\" --text \"Agreed: ... Open: ...\"", g.name)
    } else {
        s + &format!(
            "Write like a text message: {WORDS} words and {CHARS} characters at most.\nCommands (run exactly one):\n  {bin} group say \"{}\" --text \"...\" --tag \"<the one Bot you speak to>\"   (--tag is required)\n  {bin} group pass \"{}\"   (nothing to add: the burst ends)",
            g.name, g.name
        )
    }
}

/// Queues a quiet burst run (role "burst" or "summary") for a Bot.
fn queue_run(app: &Arc<App>, g: &Group, b: &Burst, bot_id: &str, role: &str, trigger_id: i64) -> Option<i64> {
    app.db.bot(bot_id)?;
    let text = run_message(app, g, b, bot_id, role, trigger_id);
    let m = app.db.add_message(bot_id, "group", &text, None, false, Some("queued"));
    app.db.with(|c| {
        c.execute(
            "INSERT INTO group_runs (message_id, group_id, turn_id, bot_id, role, trigger_id, done, burst_id) VALUES (?, ?, 0, ?, ?, ?, 0, ?)",
            params![m.id, g.id, bot_id, role, trigger_id, b.id],
        )
        .ok()
    });
    app.push_message(&m);
    app.enqueue(m.clone());
    Some(m.id)
}

/// Tells the runs of a burst that are going to stop. Queued ones do not start (`veto`).
fn abort_runs(app: &App, burst_id: i64) {
    let runs: Vec<(i64, String)> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT message_id, bot_id FROM group_runs WHERE burst_id = ? AND done = 0") else { return vec![] };
        s.query_map([burst_id], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for (mid, bot) in runs {
        app.stop_run(&bot, mid, "burst");
    }
}

// ---------------------------------------------------------------------------
// Opening and ending
// ---------------------------------------------------------------------------

/// "@all hash this out" in an owner message.
pub(super) fn wants_burst(text: &str) -> bool {
    let t = text.to_lowercase();
    t.contains("@all") && ["discuss this", "discuss it", "hash this out", "hash it out", "hammer it out", "hammer this out"].iter().any(|p| t.contains(p))
}

/// Opens a burst. `head` is the head Bot when it opens one from the owner's message. Returns the response body.
pub(super) fn open(app: &Arc<App>, group_id: &str, topic: &str, head: Option<&Bot>) -> Result<Value, ApiError> {
    remember(app);
    let mut g = load(app, group_id)?;
    if g.status == "active" && capped(app, &g) {
        pause_group(app, &g.id, "cap");
        g = load(app, group_id)?;
    }
    match g.status.as_str() {
        "active" => {}
        "paused" => return Err(conflict(paused_sentence(&g))),
        _ => return Err(conflict("This group chat is archived.")),
    }
    let said = topic.trim().to_string();
    if said.chars().count() > OWNER_TEXT_MAX {
        return Err(bad("The topic is too long. Keep it to 2000 characters or fewer."));
    }
    let topic = clip_chars(&said, TOPIC_MAX);
    // One burst at a time: checked and inserted in ONE db step.
    let at = now();
    let made: Result<i64, ApiError> = app.db.with(|c| {
        if active_burst(c, &g.id).is_some() {
            return Err(conflict("A burst is already going in this group chat. Stop it first."));
        }
        c.execute(
            "INSERT INTO group_bursts (group_id, topic, state, end_reason, bot_msgs, run_ms, cost_usd, started_at, head_made) VALUES (?, ?, 'open', '', 0, 0, 0, ?, ?)",
            params![g.id, topic, at, head.is_some() as i64],
        )
        .ok();
        Ok(c.last_insert_rowid())
    });
    let bid = made?;
    // The burst replaces whatever turn was open: nothing of it starts any more.
    app.db.with(|c| c.execute("UPDATE group_turns SET state = 'stopped' WHERE group_id = ? AND state = 'open'", [&g.id]).ok());
    let mid = match head {
        None => {
            let t = if said.is_empty() { "Let the Bots discuss." } else { said.as_str() };
            insert_message(app, &g.id, None, t, t, false, "say", None, None)
        }
        Some(h) => {
            let t = format!("{} let the Bots discuss.", h.name);
            insert_message(app, &g.id, None, &t, &t, false, "system", None, None)
        }
    };
    let b = app.db.with(|c| get_burst(c, bid)).ok_or_else(|| not_found("Burst"))?;
    if queue_run(app, &g, &b, &g.lead, "burst", mid).is_none() {
        end(app, bid, "quiet");
    }
    changed(app, &g.id);
    Ok(json!({ "burstId": bid, "messageId": mid, "woken": [g.lead], "burst": latest_json(app, &g.id) }))
}

pub(super) async fn open_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, body: Option<Json<Value>>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let v = body.map(|b| b.0).unwrap_or(Value::Null);
    open(&app, &id, v["topic"].as_str().unwrap_or(""), None).map(Json)
}

pub(super) async fn stop_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let g = load(&app, &id)?;
    let Some(b) = app.db.with(|c| active_burst(c, &g.id)) else { return Err(conflict("No burst is going in this group chat.")) };
    stop_burst(&app, &b);
    Ok(Json(json!({ "burst": latest_json(&app, &g.id) })))
}

/// The owner's Stop: the burst ends at once with no summary, and runs that are going stop.
fn stop_burst(app: &App, b: &Burst) {
    let n = app.db.with(|c| {
        c.execute(
            "UPDATE group_bursts SET state = 'ended', end_reason = CASE WHEN state = 'open' THEN 'owner' ELSE end_reason END, ended_at = ? WHERE id = ? AND state IN ('open', 'summary')",
            params![now(), b.id],
        )
        .unwrap_or(0)
    });
    if n == 0 {
        return;
    }
    abort_runs(app, b.id);
    insert_message(app, &b.group_id, None, "Burst stopped.", "Burst stopped.", false, "system", None, None);
}

/// The owner wrote while a burst was going: it ends (no summary), the owner directs now.
pub(super) fn end_for_owner(app: &App, group_id: &str) {
    if let Some(b) = app.db.with(|c| active_burst(c, group_id)) {
        stop_burst(app, &b);
    }
}

/// The chat was paused or archived: its burst ends with nothing more (no summary).
pub(super) fn abort_group(app: &App, group_id: &str, reason: &str) {
    let ids: Vec<i64> = app.db.with(|c| {
        let Ok(mut s) = c.prepare("SELECT id FROM group_bursts WHERE group_id = ? AND state IN ('open', 'summary')") else { return vec![] };
        s.query_map([group_id], |r| r.get(0)).map(|m| m.flatten().collect()).unwrap_or_default()
    });
    for id in ids {
        app.db.with(|c| c.execute("UPDATE group_bursts SET state = 'ended', end_reason = ?, ended_at = ? WHERE id = ?", params![reason, now(), id]).ok());
        abort_runs(app, id);
    }
}

/// The burst stops talking, for `reason`. Once: only the call that changes the state does the rest. The lead then
/// gets one run for the summary, unless nothing was said, or the cost is far past its cap.
pub(super) fn end(app: &App, burst_id: i64, reason: &str) -> bool {
    let Some(b) = app.db.with(|c| get_burst(c, burst_id)) else { return false };
    let hopeless = reason == "cost" && b.cost + live_cost(app, b.id) >= burst_cost(app) * HARD_STOP;
    let arc = arc_of(app);
    let summary = b.msgs > 0 && !hopeless && arc.is_some();
    let state = if summary { "summary" } else { "ended" };
    let n = app.db.with(|c| c.execute("UPDATE group_bursts SET state = ?, end_reason = ?, ended_at = ? WHERE id = ? AND state = 'open'", params![state, reason, now(), burst_id]).unwrap_or(0));
    if n == 0 {
        return false;
    }
    let line = format!("Burst ended: {}.", reason_sentence(reason));
    insert_message(app, &b.group_id, None, &line, &line, false, "system", None, None);
    if summary
        && let (Some(app), Some((g, b))) = (arc, app.db.with(|c| get_group(c, &b.group_id).zip(get_burst(c, burst_id))))
        && queue_run(&app, &g, &b, &g.lead, "summary", 0).is_none()
    {
        app.db.with(|c| c.execute("UPDATE group_bursts SET state = 'ended' WHERE id = ?", [burst_id]).ok());
    }
    changed(app, &b.group_id);
    true
}

// ---------------------------------------------------------------------------
// Run hooks
// ---------------------------------------------------------------------------

/// Run-start check: a burst run does not start when its burst is over, or when a limit now holds.
pub(super) fn veto(app: &App, message_id: i64, burst_id: i64, run: &GRun) -> bool {
    let live = match app.db.with(|c| get_burst(c, burst_id).zip(get_group(c, &run.group_id))) {
        None => false,
        Some((b, g)) if g.status == "active" => {
            if run.role == "summary" {
                b.state == "summary"
            } else if b.state != "open" {
                false
            } else if let Some(r) = limit_hit(app, &b) {
                end(app, b.id, r);
                false
            } else {
                true
            }
        }
        Some(_) => false,
    };
    if !live {
        app.db.set_status(message_id, "done");
        app.db.with(|c| c.execute("UPDATE group_runs SET done = 1 WHERE message_id = ?", [message_id]).ok());
    }
    !live
}

/// Adds what a burst run has cost so far. Once the burst's cost is at 120% of its cap, the burst ends and this one
/// run is stopped. Returns true when it stopped the run.
pub(super) fn watch_run(app: &App, bot_id: &str, message_id: i64, cost: f64) -> bool {
    let Some(bid) = burst_of_run(app, message_id) else { return false };
    {
        let key = (app as *const App as usize, message_id);
        let mut m = LIVE.lock().unwrap_or_else(|e| e.into_inner());
        let add = cost.max(0.0);
        match m.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => *v += add,
            None => m.push((key, add)),
        }
    }
    let Some(b) = app.db.with(|c| get_burst(c, bid)) else { return false };
    // A plan run is not money: it never trips the burst's cost guard.
    if crate::features::all_limits::run_is_plan(app, message_id) || b.cost + live_cost(app, bid) < burst_cost(app) * HARD_STOP {
        return false;
    }
    if b.state == "open" {
        end(app, bid, "cost");
    }
    activity::log(app, Some(bot_id), "control", &format!("Stopped a run in a group chat burst: it passed 120% of the {} cost cap", usage::money(burst_cost(app))), None, Some(&b.group_id));
    app.stop_run(bot_id, message_id, "burst");
    true
}

/// Money and time of a burst run, then what its end means.
pub(super) fn run_finished(app: &App, burst_id: i64, run: &GRun, s: &RunSummary) {
    let key = (app as *const App as usize, s.message_id);
    LIVE.lock().unwrap_or_else(|e| e.into_inner()).retain(|(k, _)| *k != key);
    let cost = s.cost_usd.unwrap_or(0.0).max(0.0);
    let ms = (s.finished_at - s.started_at).max(0);
    let counted = if !crate::features::all_limits::run_is_plan(app, s.message_id) { cost } else { 0.0 };
    app.db.with(|c| {
        c.execute("UPDATE group_bursts SET cost_usd = cost_usd + ?, run_ms = run_ms + ? WHERE id = ?", params![counted, ms, burst_id]).ok();
        let day = today();
        c.execute("UPDATE group_chats SET spent_today_usd = 0, spent_day = ? WHERE id = ? AND spent_day != ?", params![day, run.group_id, day]).ok();
        c.execute("UPDATE group_chats SET spent_today_usd = spent_today_usd + ?, updated_at = ? WHERE id = ?", params![counted, now(), run.group_id]).ok();
        c.execute("INSERT INTO limit_ledger (kind, id, at, usd) SELECT 'group', ?, ?, ? WHERE ? > 0", params![run.group_id, now(), counted, counted]).ok();
    });
    if let Some(g) = app.db.with(|c| get_group(c, &run.group_id))
        && g.status == "active"
        && capped(app, &g)
    {
        pause_group(app, &g.id, "cap");
    }
    let unanswered = !run.done && mark_done(app, s.message_id);
    let Some(b) = app.db.with(|c| get_burst(c, burst_id)) else { return };
    if run.role == "summary" {
        if unanswered {
            app.db.with(|c| c.execute("UPDATE group_bursts SET state = 'ended' WHERE id = ? AND state = 'summary'", [burst_id]).ok());
            if b.summary.is_none() {
                insert_message(app, &b.group_id, Some(&run.bot_id), "No summary was written.", "No summary was written.", false, "system", None, None);
            }
        }
    } else if b.state == "open" {
        if unanswered && s.error.is_some() && s.stopped.is_none() {
            let t = format!("{} could not answer.", bot_name(app, &run.bot_id));
            insert_message(app, &b.group_id, Some(&run.bot_id), &t, &t, false, "system", None, None);
        }
        // A limit that now holds wins over "quiet".
        if let Some(r) = limit_hit(app, &b) {
            end(app, burst_id, r);
        } else if unanswered {
            end(app, burst_id, "quiet");
        }
    }
    changed(app, &b.group_id);
}

// ---------------------------------------------------------------------------
// Bot commands inside a burst run
// ---------------------------------------------------------------------------

/// The one check every burst command makes: the caller is working right now on a burst run of the chat named.
fn acting(app: &App, bot_id: &str, key: &str) -> Result<(Group, Burst, GRun, i64), ApiError> {
    let denied = || forbidden("Only a Bot that is working on a group chat message can do this.");
    let Some((mid, role)) = app.current_task(bot_id) else { return Err(denied()) };
    if role != "group" {
        return Err(denied());
    }
    let run = run_of(app, mid).filter(|r| r.bot_id == bot_id).ok_or_else(denied)?;
    let bid = burst_of_run(app, mid).ok_or_else(denied)?;
    let (g, b) = app.db.with(|c| get_group(c, &run.group_id).zip(get_burst(c, bid))).ok_or_else(denied)?;
    let key = key.trim();
    if !(g.id == key || g.name.eq_ignore_ascii_case(key)) {
        return Err(forbidden(format!("You are working on the group chat \"{}\", not \"{key}\".", g.name)));
    }
    if !app.db.with(|c| member_ids(c, &g.id)).iter().any(|m| m == bot_id) {
        return Err(forbidden("You are not a member of this group chat."));
    }
    match g.status.as_str() {
        "active" => {}
        "paused" => return Err(conflict(paused_sentence(&g))),
        _ => return Err(conflict("This group chat is archived.")),
    }
    Ok((g, b, run, mid))
}

fn insert_burst_message(c: &Connection, g: &Group, from: &str, shown: &str, full: &str, clipped: bool, tag: Option<&str>, burst_id: i64, summary: bool) -> i64 {
    c.execute(
        "INSERT INTO group_messages (group_id, author_bot, text, full_text, clipped, kind, tag_bot, turn_id, pinned, created_at, burst_id, summary) VALUES (?, ?, ?, ?, ?, 'say', ?, NULL, 0, ?, ?, ?)",
        params![g.id, from, shown, full, clipped as i64, tag, now(), burst_id, summary as i64],
    )
    .ok();
    c.last_insert_rowid()
}

pub(super) fn say(app: &Arc<App>, from: &str, v: &Value) -> Result<String, ApiError> {
    let (g, b, run, mid) = acting(app, from, v["group"].as_str().unwrap_or(""))?;
    if run.done {
        return Err(conflict("You already answered this run. Done."));
    }
    let full = text_of(v, "text");
    if full.is_empty() {
        return Err(bad("--text is required."));
    }
    let (shown, clipped) = clip_say(&full);
    let tag_key = v["tag"].as_str().map(str::trim).filter(|t| !t.is_empty());
    let cut = if clipped { "Posted, cut to 40 words (the full text is kept behind Read more). Done. Write nothing else." } else { "Posted. Done. Write nothing else." };
    if run.role == "summary" {
        if tag_key.is_some() {
            return Err(bad("The summary goes to everyone: no --tag."));
        }
        let res: Result<(), ApiError> = app.db.with(|c| {
            if get_burst(c, b.id).is_none_or(|x| x.state != "summary") {
                return Err(conflict("The burst is over."));
            }
            let id = insert_burst_message(c, &g, from, &shown, &full, clipped, None, b.id, true);
            c.execute("UPDATE group_bursts SET summary_msg = ?, state = 'ended' WHERE id = ?", params![id, b.id]).ok();
            // The summary replaces the previous summary pin; the chat keeps 5 pins at most.
            c.execute("UPDATE group_messages SET pinned = 0 WHERE group_id = ? AND summary = 1 AND pinned = 1 AND id != ?", params![g.id, id]).ok();
            let pins: i64 = c.query_row("SELECT COUNT(*) FROM group_messages WHERE group_id = ? AND pinned = 1", [&g.id], |r| r.get(0)).unwrap_or(0);
            if pins < PINS_MAX {
                c.execute("UPDATE group_messages SET pinned = 1 WHERE id = ?", [id]).ok();
            }
            Ok(())
        });
        res?;
        mark_done(app, mid);
        changed(app, &g.id);
        // The summary is what the owner waits for after a burst: it always pings.
        crate::features::webpush::notify_group(app, &g.id, &g.name, &bot_name(app, from), &format!("Summary: {shown}"), true);
        return Ok(cut.into());
    }
    // A burst message goes to exactly one member of the chat.
    let Some(key) = tag_key else { return Err(bad("In a burst every message goes to exactly one Bot: use --tag \"<Bot>\".")) };
    let to = find_bot(app, key).ok_or_else(|| bad(format!("No Bot named {key}.")))?;
    if to.id == from {
        return Err(bad("You cannot address yourself."));
    }
    if !app.db.with(|c| member_ids(c, &g.id)).contains(&to.id) {
        return Err(bad(format!("{} is not in this group chat.", to.name)));
    }
    // Every check and write in one db step, so two simultaneous commands cannot both pass.
    let res: Result<(i64, i64, i64), ApiError> = app.db.with(|c| {
        let Some(cur) = get_burst(c, b.id) else { return Err(conflict("The burst is over.")) };
        if cur.state != "open" {
            return Err(conflict("The burst is over."));
        }
        let pair: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM group_messages WHERE burst_id = ?1 AND summary = 0 AND kind = 'say' AND author_bot = ?2 AND tag_bot = ?3",
                params![b.id, from, to.id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if pair >= BURST_PAIR {
            return Err(conflict(format!("You already wrote {BURST_PAIR} messages to {}. Address another Bot, or pass.", to.name)));
        }
        // The addressee's own messages to this Bot: when it has used its 2, it cannot answer, so the burst ends.
        let back: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM group_messages WHERE burst_id = ?1 AND summary = 0 AND kind = 'say' AND author_bot = ?3 AND tag_bot = ?2",
                params![b.id, from, to.id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let id = insert_burst_message(c, &g, from, &shown, &full, clipped, Some(&to.id), b.id, false);
        c.execute("UPDATE group_bursts SET bot_msgs = bot_msgs + 1 WHERE id = ?", [b.id]).ok();
        Ok((id, cur.msgs + 1, back))
    });
    let (msg_id, msgs, pair) = res?;
    mark_done(app, mid);
    changed(app, &g.id);
    // Bots talking to each other in a burst: one ping a minute per chat.
    crate::features::webpush::notify_group(app, &g.id, &g.name, &bot_name(app, from), &shown, false);
    let fresh = app.db.with(|c| get_burst(c, b.id)).ok_or_else(|| conflict("The burst is over."))?;
    if msgs >= BURST_MSGS {
        end(app, b.id, "count");
    } else if pair >= BURST_PAIR {
        end(app, b.id, "pair");
    } else if let Some(r) = limit_hit(app, &fresh) {
        end(app, b.id, r);
    } else if queue_run(app, &g, &fresh, &to.id, "burst", msg_id).is_none() {
        end(app, b.id, "quiet");
    }
    Ok(cut.into())
}

pub(super) fn pass(app: &Arc<App>, from: &str, v: &Value) -> Result<String, ApiError> {
    let (_, b, run, mid) = acting(app, from, v["group"].as_str().unwrap_or(""))?;
    if mark_done(app, mid) {
        if run.role == "summary" {
            app.db.with(|c| c.execute("UPDATE group_bursts SET state = 'ended' WHERE id = ? AND state = 'summary'", [b.id]).ok());
        } else {
            // Nobody else is woken by a pass: the burst has nothing more to say.
            end(app, b.id, "quiet");
        }
    }
    Ok("Passed. Done. Write nothing else.".into())
}

pub(super) fn react(app: &Arc<App>, from: &str, v: &Value) -> Result<String, ApiError> {
    let (g, _, _, _) = acting(app, from, v["group"].as_str().unwrap_or(""))?;
    let emoji = text_of(v, "emoji");
    if emoji.is_empty() || emoji.chars().count() > 16 {
        return Err(bad("--emoji is one emoji."));
    }
    insert_message(app, &g.id, Some(from), &emoji, &emoji, false, "react", None, None);
    pass(app, from, v)
}
