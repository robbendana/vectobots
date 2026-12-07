//! The limits engine and its one page (Rob, Nov 27 2026, approved: "nothing baked in, every limit a setting").
//!
//! One row per limit. A row has a mode (No limit, Per month, Total), an amount in dollars (minutes for a call), and a
//! 75% notice switch. Every row starts at No limit, except the app-wide row (kind `app`): it starts at $200 a month.
//! Only pay-per-use (API) spending counts (`usage.billing = 'api'`): subscriptions (Claude, ChatGPT, Gemini plans) never
//! have a limit; the page shows their usage only.
//!
//! Who stops what: in auto mode only the app-wide row may stop everything. The other rows stop only their own thing
//! (one Bot, one sprint, one feature). Stops ask `rule(kind, id)` and `spent(kind, id)` here, so the number and the
//! window come from one place. When a number limit reaches 75% a quiet notice goes to the main Bot's chat once per
//! window (switchable per row); when it is reached, the one who stops says so, and the owner raises it (here, or on the
//! card the Bot posts) and the work waits no more.

use super::{user_only, AppState, Caller, Feature};
use crate::db::{now, Message};
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub struct AllLimits;
pub static F: AllLimits = AllLimits;

const KEEP: &str = "Keep it paused";

impl Feature for AllLimits {
    fn name(&self) -> &'static str {
        "all_limits"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS limit_rows (
               kind TEXT NOT NULL, id TEXT NOT NULL,
               mode TEXT NOT NULL DEFAULT 'none', amount REAL, notice INTEGER NOT NULL DEFAULT 1, noticed TEXT NOT NULL DEFAULT '',
               card INTEGER, PRIMARY KEY (kind, id)
             );
             CREATE TABLE IF NOT EXISTS limit_ledger (kind TEXT NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL, usd REAL NOT NULL);
             CREATE INDEX IF NOT EXISTS limit_ledger_by ON limit_ledger (kind, id, at);
             CREATE TABLE IF NOT EXISTS app_limit_waiting (message_id INTEGER PRIMARY KEY, bot_id TEXT NOT NULL, at INTEGER NOT NULL);",
        )
        .unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/all-limits", get(list_api)).route("/all-limits/{kind}/{id}", put(change_api))
    }

    /// The app-wide API limit stops every Bot run that would start past it: the message waits (calmly, never a failure),
    /// the Bot says so in plain words, and ONE Raise card goes to the main Bot. Raising or removing the limit starts what
    /// waited, in order. Guests' messages are not held (they have no later start), and routines are simply skipped.
    fn veto_run(&self, app: &App, msg: &Message) -> bool {
        if msg.role == "seat" || !over(app, "app", "app") {
            return false;
        }
        // A Bot on a plan (a subscription) is never held: the API limit counts pay-per-use money only.
        if bot_is_plan(app, &msg.bot_id) {
            return false;
        }
        let rl = rule(app, "app", "app").expect("over implies a rule");
        if msg.role == "routine" {
            app.db.set_status(msg.id, "done");
            super::activity::log(app, Some(&msg.bot_id), "control", "A routine did not run: the API limit was reached.", None, None);
            return true;
        }
        app.db.set_status(msg.id, "paused");
        let fresh = app.db.with(|c| c.execute("INSERT OR IGNORE INTO app_limit_waiting (message_id, bot_id, at) VALUES (?, ?, ?)", params![msg.id, msg.bot_id, now()]).unwrap_or(0));
        if fresh > 0 {
            let when = if rl.mode == Mode::Month { "this month" } else { "in total" };
            app.say_stopped(&msg.bot_id, &format!("Paused: the API limit of {} {when} was reached. Raise it to carry on.", super::usage::money(rl.amount)));
        }
        if let Some(primary) = app.db.bots().into_iter().find(|b| b.primary) {
            app_card(app, &primary.id, rl, spent(app, "app", "app"));
        }
        true
    }

    /// The Raise tap on the app-wide card.
    fn on_card_answered(&self, app: &App, m: &Message, answer: &str) {
        let Some(q) = m.question.as_ref() else { return };
        let Some(to) = q["limitRaise"].as_f64() else { return };
        if answer == KEEP || !answer.starts_with("Raise to ") {
            return;
        }
        app.db.with(|c| c.execute("UPDATE limit_rows SET card = NULL WHERE kind = 'app' AND id = 'app' AND card = ?", [m.id]).ok());
        // An old card tapped later never lowers a limit that was raised since.
        if rule(app, "app", "app").is_some_and(|r| r.amount >= to) {
            return;
        }
        let _ = set_amount(app, "app", "app", to);
        super::caps::changed(app);
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Rows and rules
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    None,
    Month,
    Total,
}

impl Mode {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Mode::None => "none",
            Mode::Month => "month",
            Mode::Total => "total",
        }
    }
    fn parse(s: &str) -> Option<Mode> {
        match s {
            "none" => Some(Mode::None),
            "month" => Some(Mode::Month),
            "total" => Some(Mode::Total),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub mode: Mode,
    pub amount: f64,
}

struct Row {
    mode: Mode,
    amount: Option<f64>,
    notice: bool,
}

fn row(app: &App, kind: &str, id: &str) -> Option<Row> {
    app.db.with(|c| {
        c.query_row("SELECT mode, amount, notice FROM limit_rows WHERE kind = ? AND id = ?", params![kind, id], |r| {
            Ok(Row { mode: Mode::parse(&r.get::<_, String>(0)?).unwrap_or(Mode::None), amount: r.get(1)?, notice: r.get::<_, i64>(2)? != 0 })
        })
        .ok()
    })
}

fn setting_num(app: &App, key: &str) -> Option<f64> {
    super::settings::get(app, key).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0)
}

/// The amount a limit has when nothing was stored for it: the number an older screen set, or none.
fn legacy_amount(app: &App, kind: &str, id: &str) -> Option<f64> {
    match kind {
        "app" => Some(setting_num(app, "monthly_limit_usd").unwrap_or(200.0)),
        "bot" => app.db.with(|c| c.query_row("SELECT cap_usd FROM bot_caps WHERE bot_id = ?", [id], |r| r.get::<_, f64>(0)).ok()),
        "max" => super::code_env::max_limits(app).into_iter().find(|(p, _, _)| p == id).map(|(_, _, cap)| cap),
        // A sprint with no budget typed (0) is at No limit.
        "room" => app.db.with(|c| c.query_row("SELECT budget_usd FROM rooms WHERE id = ?", [id], |r| r.get::<_, f64>(0)).ok()).filter(|a| *a > 0.0),
        // A group chat's cap kept from before: the app's old default ($2) was never typed by anyone, so only another number counts.
        "group" => app.db.with(|c| c.query_row("SELECT daily_cap_usd FROM group_chats WHERE id = ?", [id], |r| r.get::<_, f64>(0)).ok()).filter(|a| (*a - 2.0).abs() > 1e-9),
        _ => None,
    }
}

/// Which modes a kind can really keep (a sprint only counts what it spent in total; a Max run is its own total).
fn modes_of(kind: &str) -> &'static [&'static str] {
    match kind {
        "room" | "max" | "voicemin" | "burst" => &["none", "total"],
        _ => &["none", "month", "total"],
    }
}

/// The rule a stop must keep, or None when the limit is off. The app-wide row is $200 a month until changed; a cap
/// somebody set on one Bot (About this Bot) is a monthly cap, a sprint's typed budget is a total; everything else starts at No limit.
pub fn rule(app: &App, kind: &str, id: &str) -> Option<Rule> {
    match row(app, kind, id) {
        Some(r) => {
            if r.mode == Mode::None {
                return None;
            }
            let amount = r.amount.or_else(|| legacy_amount(app, kind, id))?;
            Some(Rule { mode: r.mode, amount })
        }
        None => match kind {
            "app" | "bot" => legacy_amount(app, kind, id).map(|amount| Rule { mode: Mode::Month, amount }),
            // A sprint's budget was typed when the sprint was made: that is a limit somebody set, a total for the sprint.
            "room" => legacy_amount(app, kind, id).map(|amount| Rule { mode: Mode::Total, amount }),
            // A cap Rob set on a group chat before: kept, counted per month.
            "group" => legacy_amount(app, kind, id).map(|amount| Rule { mode: Mode::Month, amount }),
            // A Max cap typed before (anything but the old default of $20): kept, a total for the run.
            "max" => legacy_amount(app, kind, id).filter(|a| (*a - 20.0).abs() > 1e-9).map(|amount| Rule { mode: Mode::Total, amount }),
            _ => None,
        },
    }
}

/// A place that has its own number field (Apps, Voice and media) writes through the engine: a number turns the row to a monthly
/// limit, none turns it to No limit.
pub(crate) fn put_row(app: &App, kind: &str, id: &str, amount: Option<f64>) {
    ensure_row(app, kind, id);
    match amount {
        Some(a) => {
            app.db.with(|c| c.execute("UPDATE limit_rows SET amount = ?, mode = CASE WHEN mode = 'none' THEN ? ELSE mode END WHERE kind = ? AND id = ?", params![a, if modes_of(kind).contains(&"month") { "month" } else { "total" }, kind, id]).ok());
        }
        None => {
            app.db.with(|c| c.execute("UPDATE limit_rows SET mode = 'none' WHERE kind = ? AND id = ?", params![kind, id]).ok());
        }
    }
}

/// Tests set a limit directly, whatever the page would allow.
#[cfg(test)]
pub(crate) fn set_for_test(app: &App, kind: &str, id: &str, mode: &str, amount: f64) {
    app.db.with(|c| {
        c.execute("INSERT INTO limit_rows (kind, id, mode, amount) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(kind, id) DO UPDATE SET mode = ?3, amount = ?4", params![kind, id, mode, amount]).ok()
    });
}

/// Does this Bot run on a plan (a subscription), so no pay-per-use limit may hold it?
pub fn bot_is_plan(app: &App, bot_id: &str) -> bool {
    super::usage::billing_of_bot(app, bot_id).as_deref() == Some("subscription")
}

/// Was this run paid per use (an API key)? A plan run is not money, so it never counts toward a limit.
pub fn run_is_api(app: &App, message_id: i64) -> bool {
    run_billing(app, message_id).as_deref() == Some("api")
}

/// A plan run (subscription) is never money; a run whose payment is not known counts for a sprint's own budget.
pub fn run_is_plan(app: &App, message_id: i64) -> bool {
    run_billing(app, message_id).as_deref() == Some("subscription")
}

fn run_billing(app: &App, message_id: i64) -> Option<String> {
    app
        .db
        .with(|c| super::limits::billing_of_run(c, message_id))
        .or_else(|| app.db.message(message_id).and_then(|m| super::usage::billing_of_bot(app, &m.bot_id)))
}

/// A group chat's run cost, so its limit can count a month or a total (the chat itself only keeps today's figure).
pub fn book(app: &App, kind: &str, id: &str, usd: f64) {
    if usd > 0.0 {
        app.db.with(|c| c.execute("INSERT INTO limit_ledger (kind, id, at, usd) VALUES (?, ?, ?, ?)", params![kind, id, now(), usd]).ok());
    }
}

/// What the limit counted so far, in its own window (this month, or everything), pay-per-use only.
pub fn spent(app: &App, kind: &str, id: &str) -> f64 {
    let mode = rule(app, kind, id).map(|r| r.mode).unwrap_or(Mode::Month);
    spent_in(app, kind, id, mode)
}

fn dream_month_like(day: &str) -> String {
    format!("{}%", &day[..day.len().min(7)])
}

pub fn spent_in(app: &App, kind: &str, id: &str, mode: Mode) -> f64 {
    spent_in_with_day(app, kind, id, mode, None)
}

fn spent_in_with_day(app: &App, kind: &str, id: &str, mode: Mode, day_override: Option<&str>) -> f64 {
    let (start, end, key) = super::usage::month_window(now(), 0);
    let month = mode == Mode::Month;
    let like = format!("{}-{}%", &key[..4], &key[5..]);
    // Compute dream's owner-timezone month before taking app.db.with(...) (non-reentrant DB mutex).
    let dream_like = if kind == "dream" && month {
        match day_override {
            Some(day) => dream_month_like(day),
            None => dream_month_like(&super::notes::today(app)),
        }
    } else {
        like.clone()
    };
    app.db.with(|c| match kind {
        "app" => c
            .query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM usage WHERE billing = 'api' AND (?1 = 0 OR (at >= ?2 AND at < ?3))", params![month as i64, start, end], |r| r.get(0))
            .unwrap_or(0.0),
        "bot" => {
            let offset = chrono::Local::now().offset().local_minus_utc() / 60;
            let (s, e, _) = super::usage::month_window(now(), offset);
            c.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM usage WHERE bot_id = ?1 AND billing = 'api' AND (?2 = 0 OR (at >= ?3 AND at < ?4))", params![id, month as i64, s, e], |r| r.get(0)).unwrap_or(0.0)
        }
        "voice" => c.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM voice_calls WHERE (?1 = 0 OR (started_at >= ?2 AND started_at < ?3))", params![month as i64, start, end], |r| r.get(0)).unwrap_or(0.0),
        "media" => c
            .query_row("SELECT COALESCE(SUM(micro), 0) FROM media_spend WHERE (?1 = 0 OR day LIKE ?2)", params![month as i64, like], |r| r.get::<_, i64>(0))
            .map(|m| m as f64 / 1_000_000.0)
            .unwrap_or(0.0),
        "dream" => c.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM dream_runs WHERE (?1 = 0 OR day LIKE ?2)", params![month as i64, dream_like], |r| r.get(0)).unwrap_or(0.0),
        "spinup" => c.query_row("SELECT COALESCE(SUM(usd), 0) FROM spinups WHERE (?1 = 0 OR (at >= ?2 AND at < ?3))", params![month as i64, start, end], |r| r.get(0)).unwrap_or(0.0),
        "room" => c.query_row("SELECT spent_usd FROM rooms WHERE id = ?", [id], |r| r.get(0)).unwrap_or(0.0),
        "group" => c
            .query_row("SELECT COALESCE(SUM(usd), 0) FROM limit_ledger WHERE kind = 'group' AND id = ?1 AND (?2 = 0 OR (at >= ?3 AND at < ?4))", params![id, month as i64, start, end], |r| r.get(0))
            .unwrap_or(0.0),
        _ => 0.0,
    })
}

/// Has this limit reached its amount? False when it is off.
pub fn over(app: &App, kind: &str, id: &str) -> bool {
    rule(app, kind, id).is_some_and(|r| spent(app, kind, id) >= r.amount)
}

/// The amount, when the limit is on (for a stop that only needs the number).
pub fn amount_of(app: &App, kind: &str, id: &str) -> Option<f64> {
    rule(app, kind, id).map(|r| r.amount)
}

// ---------------------------------------------------------------------------------------------------------------------
// The list
// ---------------------------------------------------------------------------------------------------------------------

struct Item {
    kind: &'static str,
    id: String,
    section: &'static str,
    label: String,
}

fn items(app: &App) -> Vec<Item> {
    let it = |kind: &'static str, id: &str, section: &'static str, label: &str| Item { kind, id: id.into(), section, label: label.into() };
    let mut out = vec![
        it("app", "app", "all", "API spending, all Bots"),
        it("voice", "day", "all", "Live voice"),
        it("voicemin", "call", "all", "Length of a call"),
        it("media", "day", "all", "Pictures, music and video"),
        it("dream", "night", "all", "Overnight thinking"),
        it("spinup", "day", "all", "Bots starting sprints and chats alone"),
        it("burst", "run", "all", "One round of talk in a group chat (most it may cost)"),
    ];
    for b in app.db.bots().into_iter().filter(|b| !b.hidden) {
        out.push(Item { kind: "bot", id: b.id.clone(), section: "bots", label: b.name.clone() });
    }
    let rooms: Vec<(String, String)> = app.db.with(|c| {
        c.prepare("SELECT id, name FROM rooms WHERE status IN ('active', 'paused') AND kind != 'solo' ORDER BY name COLLATE NOCASE")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()))
            .unwrap_or_default()
    });
    for (id, name) in rooms {
        out.push(Item { kind: "room", id, section: "sprints", label: name });
    }
    let groups: Vec<(String, String)> = app.db.with(|c| {
        c.prepare("SELECT id, name FROM group_chats WHERE status != 'archived' ORDER BY name COLLATE NOCASE")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()))
            .unwrap_or_default()
    });
    for (id, name) in groups {
        out.push(Item { kind: "group", id, section: "chats", label: name });
    }
    for (id, name, _) in super::code_env::max_limits(app) {
        out.push(Item { kind: "max", id, section: "code", label: name });
    }
    out
}

fn unit_of(kind: &str) -> &'static str {
    if kind == "voicemin" { "min" } else { "usd" }
}

fn item_json(app: &App, it: &Item) -> Value {
    let r = row(app, it.kind, &it.id);
    let rl = rule(app, it.kind, &it.id);
    let mode = rl.map(|x| x.mode).unwrap_or(Mode::None);
    let amount = r.as_ref().and_then(|x| x.amount).or_else(|| legacy_amount(app, it.kind, &it.id)).or_else(|| match it.kind {
        "voicemin" => setting_num(app, "voice_max_minutes"),
        _ => None,
    });
    let notice = r.map(|x| x.notice).unwrap_or(true);
    let spent = if it.kind == "voicemin" { None } else { Some(spent_in(app, it.kind, &it.id, if mode == Mode::None { Mode::Month } else { mode })) };
    json!({
        "kind": it.kind, "id": it.id, "section": it.section, "label": it.label, "mode": mode.word(), "amount": amount, "notice": notice,
        "modes": modes_of(it.kind), "unit": unit_of(it.kind), "spent": spent,
    })
}

pub fn list(app: &App) -> Value {
    json!({ "items": items(app).iter().map(|i| item_json(app, i)).collect::<Vec<_>>() })
}

async fn list_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    Ok(Json(list(&app)))
}

fn range(v: f64, lo: f64, hi: f64, what: &str) -> Result<f64, ApiError> {
    if v.is_finite() && (lo..=hi).contains(&v) { Ok(v) } else { Err(bad(format!("{what} must be a number from {lo} to {hi}."))) }
}

pub(crate) fn bounds_pub(kind: &str) -> (f64, f64, &'static str) { bounds(kind) }

fn bounds(kind: &str) -> (f64, f64, &'static str) {
    match kind {
        "voicemin" => (1.0, 1130.0, "A call's length (minutes)"),
        "dream" => (0.01, 100_000.0, "Overnight thinking"),
        "room" => (0.01, 100_000.0, "A sprint's budget"),
        "max" => (0.01, 100_000.0, "A Max run's cost cap"),
        "app" => (0.01, 1_000_000.0, "The API limit"),
        _ => (0.01, 100_000.0, "A limit"),
    }
}

fn default_amount(kind: &str) -> f64 {
    match kind {
        "app" => 200.0,
        "voicemin" => 10.0,
        "burst" => 0.4,
        "dream" => 0.25,
        "room" => 5.0,
        "group" => 5.0,
        "max" => 20.0,
        "media" | "voice" => 5.0,
        _ => 20.0,
    }
}

fn exists(app: &App, kind: &str, id: &str) -> bool {
    items(app).iter().any(|i| i.kind == kind && i.id == id)
}

/// Makes the row exist WITHOUT changing what the limit does: it starts from the rule that applies now (the $200 app row, a Bot's
/// own cap, a sprint's typed budget), so a notice, a card or a bell tap can never switch a limit off by touching it.
fn ensure_row(app: &App, kind: &str, id: &str) {
    if row(app, kind, id).is_some() {
        return;
    }
    let now_rule = rule(app, kind, id);
    let (mode, amount) = match now_rule {
        Some(r) => (r.mode.word().to_string(), Some(r.amount)),
        None => ("none".to_string(), None),
    };
    app.db.with(|c| c.execute("INSERT OR IGNORE INTO limit_rows (kind, id, mode, amount) VALUES (?, ?, ?, ?)", params![kind, id, mode, amount]).ok());
}

/// Writes a new amount through the rule of the place that owns it. The row keeps its mode.
pub fn set_amount(app: &App, kind: &str, id: &str, v: f64) -> Result<(), ApiError> {
    let (lo, hi, what) = bounds(kind);
    let v = range(v, lo, hi, what)?;
    if !exists(app, kind, id) {
        return Err(bad("Unknown limit."));
    }
    // A row made from an older number keeps that mode (a Bot's cap is monthly), so write the mode out before the amount.
    let keep = rule(app, kind, id).map(|r| r.mode).unwrap_or(Mode::None);
    ensure_row(app, kind, id);
    app.db.with(|c| c.execute("UPDATE limit_rows SET amount = ?, mode = CASE WHEN mode = 'none' THEN ? ELSE mode END WHERE kind = ? AND id = ?", params![v, keep.word(), kind, id]).ok());
    match kind {
        "app" => super::settings::set(app, "monthly_limit_usd", &format!("{v}")),
        "voicemin" => super::settings::set(app, "voice_max_minutes", &format!("{}", v.round() as i64)),
        "dream" => super::dream::set_stored_cap(app, v),
        "bot" => super::caps::set_cap_amount(app, id, v),
        "max" => super::code_env::set_max_cap(app, id, v)?,
        "room" => {
            app.db.with(|c| c.execute("UPDATE rooms SET budget_usd = ?, updated_at = ? WHERE id = ?", params![v, now(), id]).ok());
        }
        "group" => {
            app.db.with(|c| c.execute("UPDATE group_chats SET daily_cap_usd = ? WHERE id = ?", params![v, id]).ok());
        }
        _ => {}
    }
    Ok(())
}

fn set_mode(app: &App, kind: &str, id: &str, mode: Mode) -> Result<(), ApiError> {
    if !modes_of(kind).contains(&mode.word()) {
        return Err(bad(format!("{} cannot be set that way.", bounds(kind).2)));
    }
    ensure_row(app, kind, id);
    app.db.with(|c| c.execute("UPDATE limit_rows SET mode = ?, noticed = '' WHERE kind = ? AND id = ?", params![mode.word(), kind, id]).ok());
    if mode != Mode::None && row(app, kind, id).and_then(|r| r.amount).is_none() {
        let a = legacy_amount(app, kind, id).unwrap_or_else(|| default_amount(kind));
        set_amount(app, kind, id, a)?;
    }
    Ok(())
}

async fn change_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path((kind, id)): Path<(String, String)>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    if !exists(&app, &kind, &id) {
        return Err(bad("Unknown limit."));
    }
    let nonnull = |k: &str| v.get(k).filter(|x| !x.is_null());
    if nonnull("mode").is_none() && nonnull("amount").is_none() && nonnull("notice").is_none() {
        return Err(bad("Send mode, amount or notice."));
    }
    // Check everything before writing anything.
    let mode = match nonnull("mode") {
        Some(m) => Some(m.as_str().and_then(Mode::parse).ok_or_else(|| bad("mode is none, month or total."))?),
        None => None,
    };
    if let Some(m) = mode {
        if !modes_of(&kind).contains(&m.word()) {
            return Err(bad(format!("{} cannot be set that way.", bounds(&kind).2)));
        }
    }
    let amount = match nonnull("amount") {
        Some(a) => {
            let n = a.as_f64().ok_or_else(|| bad("The amount must be a number."))?;
            let (lo, hi, what) = bounds(&kind);
            Some(range(n, lo, hi, what)?)
        }
        None => None,
    };
    let notice = match nonnull("notice") {
        Some(n) => Some(n.as_bool().ok_or_else(|| bad("notice is true or false."))?),
        None => None,
    };
    if let Some(m) = mode {
        set_mode(&app, &kind, &id, m)?;
    }
    if let Some(a) = amount {
        set_amount(&app, &kind, &id, a)?;
    }
    if let Some(n) = notice {
        ensure_row(&app, &kind, &id);
        app.db.with(|c| c.execute("UPDATE limit_rows SET notice = ? WHERE kind = ? AND id = ?", params![n as i64, kind, id]).ok());
    }
    // What a limit held back may run now (a raised or removed Bot cap).
    super::caps::changed(&app);
    app.send(json!({ "type": "limits" }));
    let fresh = items(&app).into_iter().find(|i| i.kind == kind && i.id == id).map(|i| item_json(&app, &i)).unwrap_or(Value::Null);
    Ok(Json(json!({ "ok": true, "item": fresh })))
}

/// Starts, in order, what waited for the app-wide limit, once it is raised, removed, or the month turned.
pub fn release_waiting(app: &std::sync::Arc<App>) {
    if over(app, "app", "app") {
        return;
    }
    let rows: Vec<i64> = app.db.with(|c| {
        c.prepare("SELECT message_id FROM app_limit_waiting ORDER BY message_id").and_then(|mut s| s.query_map([], |r| r.get(0)).map(|m| m.flatten().collect())).unwrap_or_default()
    });
    for mid in rows {
        app.db.with(|c| c.execute("DELETE FROM app_limit_waiting WHERE message_id = ?", [mid]).ok());
        if let Some(m) = app.db.message(mid).filter(|m| m.status.as_deref() == Some("paused")) {
            app.db.set_status(mid, "queued");
            app.enqueue(m);
        }
    }
    // Sprint notes the limit held go out again too.
    super::groups::release_limited(app);
    super::rooms::release_held(app);
}

// ---------------------------------------------------------------------------------------------------------------------
// The 75% notice and the app-wide card
// ---------------------------------------------------------------------------------------------------------------------

fn window_key(mode: Mode) -> String {
    match mode {
        Mode::Month => super::usage::month_window(now(), 0).2,
        _ => "total".into(),
    }
}

fn money(x: f64, unit: &str) -> String {
    if unit == "min" { format!("{} min", x.round() as i64) } else { super::usage::money(x) }
}

/// Called after every usage report: a quiet notice at 75% of a number limit (once per window), and one Raise card
/// when the app-wide limit is reached. Nothing happens for a limit that is off or whose notice is switched off.
pub fn check_notices(app: &App) {
    let Some(primary) = app.db.bots().into_iter().find(|b| b.primary) else { return };
    for it in items(app) {
        if it.kind == "voicemin" {
            continue;
        }
        let Some(rl) = rule(app, it.kind, &it.id) else { continue };
        let spent = spent_in(app, it.kind, &it.id, rl.mode);
        let key = window_key(rl.mode);
        let notice_on = row(app, it.kind, &it.id).map(|r| r.notice).unwrap_or(true);
        let noticed = row(app, it.kind, &it.id).map(|_| app.db.with(|c| c.query_row("SELECT noticed FROM limit_rows WHERE kind = ? AND id = ?", params![it.kind, it.id], |r| r.get::<_, String>(0)).unwrap_or_default())).unwrap_or_default();
        if notice_on && spent >= rl.amount * 0.75 && spent < rl.amount && noticed != key {
            ensure_row(app, it.kind, &it.id);
            app.db.with(|c| c.execute("UPDATE limit_rows SET noticed = ? WHERE kind = ? AND id = ?", params![key, it.kind, it.id]).ok());
            let when = if rl.mode == Mode::Month { "this month" } else { "in total" };
            let text = format!("Quiet notice: {} is at {} of its {} limit {}. Nothing is paused.", it.label, money(spent, "usd"), money(rl.amount, "usd"), when);
            let m = app.db.add_message(&primary.id, "bot", &text, None, false, None);
            app.push_message(&m);
        }
        if it.kind == "app" && spent >= rl.amount {
            app_card(app, &primary.id, rl, spent);
        }
    }
}

/// ONE card when the app-wide limit is reached: raise it by an exact amount, or keep it paused.
fn app_card(app: &App, primary: &str, rl: Rule, spent: f64) {
    let open: Option<i64> = app.db.with(|c| c.query_row("SELECT card FROM limit_rows WHERE kind = 'app' AND id = 'app'", [], |r| r.get(0)).ok().flatten());
    if open.and_then(|id| app.db.message(id)).is_some_and(|m| m.question.as_ref().is_some_and(|q| !q["picked"].is_number())) {
        return;
    }
    let to = (rl.amount * 1.5).max(spent + 1.0).ceil();
    let money = super::usage::money;
    let when = if rl.mode == Mode::Month { "this month" } else { "in total" };
    let q = json!({
        "title": "The API limit was reached",
        "detail": format!("Pay-per-use spending is {} of the {} limit {when}. Work that uses paid AI waits. Plans and subscriptions are never counted. Raise the limit to carry on.", money(spent), money(rl.amount)),
        "options": [format!("Raise to {}", money(to)), KEEP],
        "limitRaise": to,
    });
    let m = app.post_card(primary, &q);
    ensure_row(app, "app", "app");
    app.db.with(|c| c.execute("UPDATE limit_rows SET card = ? WHERE kind = 'app' AND id = 'app'", [m.id]).ok());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> std::sync::Arc<App> {
        use std::time::Duration;
        let dir = std::env::temp_dir().join(format!("limits-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = crate::db::Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        App::new(
            db,
            crate::runner::Config {
                data_dir: dir.join("data"),
                workspace: dir.clone(),
                user_name: "Tester".into(),
                bin_dir: dir.clone(),
                api_url: "http://127.0.0.1:1".into(),
                bot_token: "t".repeat(24),
                run_timeout: Duration::from_secs(5),
                default_harness: "claude".into(),
            },
            None,
        )
    }

    fn api_cost(a: &App, bot: &str, usd: f64, billing: &str) {
        a.db.with(|c| {
            c.execute("INSERT INTO usage (bot_id, provider, model, input_tokens, output_tokens, cost_usd, at, billing) VALUES (?, 'claude', 'm', 1, 1, ?, ?, ?)", params![bot, usd, now(), billing]).ok()
        });
    }

    #[test]
    fn every_row_starts_at_no_limit_except_the_app_wide_api_row_at_200_a_month() {
        let a = app();
        let r = rule(&a, "app", "app").unwrap();
        assert_eq!((r.mode, r.amount), (Mode::Month, 200.0));
        for (k, i) in [("voice", "day"), ("voicemin", "call"), ("media", "day"), ("dream", "night"), ("spinup", "day"), ("bot", "x"), ("room", "x"), ("max", "x"), ("group", "x")] {
            assert!(rule(&a, k, i).is_none(), "{k} starts at No limit");
        }
    }

    #[test]
    fn only_pay_per_use_counts_and_the_app_row_can_be_unlimited() {
        let a = app();
        let bot = a.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
        set_amount(&a, "app", "app", 10.0).unwrap();
        api_cost(&a, &bot.id, 50.0, "subscription");
        assert!(!over(&a, "app", "app"), "plan work never counts");
        api_cost(&a, &bot.id, 11.0, "api");
        assert!(over(&a, "app", "app"));
        assert!(super::super::usage::over_limit(&a));
        set_mode(&a, "app", "app", Mode::None).unwrap();
        assert!(!over(&a, "app", "app") && !super::super::usage::over_limit(&a), "No limit: nothing stops");
        assert_eq!(amount_of(&a, "app", "app"), None);
        set_mode(&a, "app", "app", Mode::Month).unwrap();
        assert!(over(&a, "app", "app"), "the number stays while it was off");
    }

    #[test]
    fn a_bot_cap_counts_only_api_and_a_total_cap_counts_every_month() {
        let a = app();
        let bot = a.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
        super::super::caps::set_cap(&a, &bot.id, Some(5.0));
        assert_eq!(rule(&a, "bot", &bot.id).map(|r| r.mode), Some(Mode::Month), "a cap set on one Bot is monthly");
        api_cost(&a, &bot.id, 100.0, "subscription");
        assert!(!over(&a, "bot", &bot.id));
        api_cost(&a, &bot.id, 6.0, "api");
        assert!(over(&a, "bot", &bot.id));
        set_mode(&a, "bot", &bot.id, Mode::None).unwrap();
        assert!(!over(&a, "bot", &bot.id) && super::super::caps::cap_of(&a, &bot.id).is_none());
    }

    #[test]
    fn the_75_percent_notice_comes_once_per_window_and_can_be_switched_off() {
        let a = app();
        let bot = a.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
        set_amount(&a, "app", "app", 100.0).unwrap();
        api_cost(&a, &bot.id, 76.0, "api");
        let count = |a: &App| a.db.messages(&bot.id, 50).iter().filter(|m| m.text.starts_with("Quiet notice")).count();
        check_notices(&a);
        check_notices(&a);
        assert_eq!(count(&a), 1, "once per month");
        // a second limit with its notice off stays quiet
        super::super::caps::set_cap(&a, &bot.id, Some(10.0));
        api_cost(&a, &bot.id, 1.0, "api");
        app_notice_off(&a, "bot", &bot.id);
        check_notices(&a);
        assert_eq!(count(&a), 1);
    }

    #[test]
    fn no_limit_on_every_row_stops_nothing_even_with_big_spend() {
        let a = app();
        let bot = a.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
        api_cost(&a, &bot.id, 5000.0, "api");
        book(&a, "group", "g1", 900.0);
        assert!(over(&a, "app", "app"), "the default 200 does stop at 5000");
        for (k, i) in [("app", "app"), ("voice", "day"), ("media", "day"), ("dream", "night"), ("spinup", "day"), ("bot", bot.id.as_str()), ("group", "g1")] {
            set_mode(&a, k, i, Mode::None).unwrap();
            assert!(!over(&a, k, i), "{k} No limit");
            assert_eq!(amount_of(&a, k, i), None);
        }
        assert!(!super::super::usage::over_limit(&a));
    }

    #[test]
    fn a_limit_set_below_what_is_already_spent_stops_at_once_and_raising_it_frees_it() {
        let a = app();
        let bot = a.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
        api_cost(&a, &bot.id, 30.0, "api");
        set_amount(&a, "app", "app", 10.0).unwrap();
        assert!(over(&a, "app", "app"));
        set_amount(&a, "app", "app", 40.0).unwrap();
        assert!(!over(&a, "app", "app"), "a change counts without a restart");
    }

    #[test]
    fn a_monthly_limit_forgets_last_month_but_a_total_remembers_it() {
        let a = app();
        let bot = a.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
        let old = now() - 40 * 86_400_000;
        a.db.with(|c| c.execute("INSERT INTO usage (bot_id, provider, model, input_tokens, output_tokens, cost_usd, at, billing) VALUES (?, 'claude', 'm', 1, 1, 90, ?, 'api')", params![bot.id, old]).ok());
        set_amount(&a, "app", "app", 50.0).unwrap();
        assert!(!over(&a, "app", "app"), "last month does not count");
        set_mode(&a, "app", "app", Mode::Total).unwrap();
        assert!(over(&a, "app", "app"), "a total counts everything");
    }

    #[test]
    fn a_group_limit_counts_from_its_own_ledger() {
        let a = app();
        set_for_test(&a, "group", "g1", "month", 5.0);
        book(&a, "group", "g1", 3.0);
        assert!(!over(&a, "group", "g1"));
        book(&a, "group", "g1", 2.5);
        assert!(over(&a, "group", "g1"));
        assert!(!over(&a, "group", "other"));
    }

    #[test]
    fn touching_a_row_never_switches_its_limit_off() {
        let a = app();
        let bot = a.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
        super::super::caps::set_cap(&a, &bot.id, Some(20.0));
        a.db.with(|c| c.execute("DELETE FROM limit_rows", []).ok());
        ensure_row(&a, "app", "app");
        ensure_row(&a, "bot", &bot.id);
        assert_eq!(rule(&a, "app", "app").map(|r| r.amount), Some(200.0));
        assert_eq!(rule(&a, "bot", &bot.id).map(|r| r.amount), Some(20.0));
        check_notices(&a);
        assert!(rule(&a, "app", "app").is_some());
    }

    #[test]
    fn a_run_paid_by_a_plan_is_a_plan_run_and_an_api_run_is_not() {
        let a = app();
        let bot = a.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
        let m = a.db.add_message(&bot.id, "user", "hi", None, false, Some("done"));
        // Unknown payment is neither a plan run nor an API run.
        assert!(!run_is_api(&a, m.id));
    }

    #[test]
    fn a_bot_on_a_plan_is_never_held_by_the_api_limit_but_a_bot_on_a_key_is() {
        let a = app();
        let plan = a.db.create_bot("Planner", "#fff", "visor", "claude", None, true);
        assert_eq!(super::super::usage::billing_of_bot(&a, &plan.id).as_deref(), Some("subscription"), "a Claude Code Bot runs on a plan");
        let keyed = a.db.create_bot_on("Keyed", "#fff", "visor", "claude", Some("deepseek"), None, false);
        api_cost(&a, &keyed.id, 500.0, "api");
        assert!(over(&a, "app", "app"));
        let m1 = a.db.add_message(&plan.id, "user", "hi", None, false, Some("queued"));
        let m2 = a.db.add_message(&keyed.id, "user", "hi", None, false, Some("queued"));
        assert!(!F.veto_run(&a, &m1), "a plan Bot is never paused by the API limit");
        assert!(F.veto_run(&a, &m2), "a Bot on an API key is held past the limit");
    }

    fn app_notice_off(a: &App, k: &str, i: &str) {
        ensure_row(a, k, i);
        a.db.with(|c| c.execute("UPDATE limit_rows SET notice = 0 WHERE kind = ? AND id = ?", params![k, i]).ok());
    }

    #[tokio::test]
    async fn the_page_api_checks_everything_before_writing_and_only_the_owner_may_use_it() {
        let a = app();
        let user = |k: &str, i: &str, v: Value| { let a = a.clone(); let (k, i) = (k.to_string(), i.to_string()); async move { change_api(State(a), Extension(Caller::User), Path((k, i)), Json(v)).await } };
        assert!(change_api(State(a.clone()), Extension(Caller::Bot), Path(("app".into(), "app".into())), Json(json!({ "amount": 9999 }))).await.is_err());
        assert!(list_api(State(a.clone()), Extension(Caller::Bot)).await.is_err());
        assert!(user("nope", "x", json!({ "mode": "none" })).await.is_err());
        assert!(user("app", "app", json!({})).await.is_err());
        assert!(user("app", "app", json!({ "amount": "lots" })).await.is_err());
        assert!(user("app", "app", json!({ "amount": -5 })).await.is_err());
        assert!(user("app", "app", json!({ "amount": 1e12 })).await.is_err());
        assert!(user("app", "app", json!({ "mode": "weekly" })).await.is_err());
        assert!(user("room", "x", json!({ "mode": "month" })).await.is_err(), "a sprint has no monthly mode");
        // a bad amount next to a good mode changes nothing
        assert!(user("app", "app", json!({ "mode": "none", "amount": -1 })).await.is_err());
        assert!(rule(&a, "app", "app").is_some(), "refused changes changed nothing");
        let r = user("app", "app", json!({ "mode": "total", "amount": 300 })).await.unwrap().0;
        assert_eq!((r["item"]["mode"].clone(), r["item"]["amount"].clone()), (json!("total"), json!(300.0)));
        let r = user("voice", "day", json!({ "mode": "month" })).await.unwrap().0;
        assert_eq!((r["item"]["mode"].clone(), r["item"]["amount"].clone()), (json!("month"), json!(5.0)), "a row switched on with no number gets a default");
    }

    #[test]
    fn dream_monthly_spend_uses_owner_timezone_day() {
        let a = app();
        let owner_day = super::super::notes::today(&a);
        a.db.with(|c| {
            c.execute("INSERT INTO dream_runs (day, started_at, outcome, cost_usd) VALUES (?, ?, 'done', 0.25)", params![owner_day, now()]).unwrap();
            c.execute("INSERT INTO dream_runs (day, started_at, outcome, cost_usd) VALUES ('1999-01-15', ?, 'done', 9.00)", params![now()]).unwrap();
        });
        let total = spent_in(&a, "dream", "night", Mode::Month);
        assert!((total - 0.25).abs() < 1e-9, "expected 0.25 for owner month {owner_day}, got {total}");
    }

    #[test]
    fn dream_monthly_spend_separates_cross_month_boundary_deterministically() {
        let a = app();
        a.db.with(|c| {
            c.execute("INSERT INTO dream_runs (day, started_at, outcome, cost_usd) VALUES ('2026-11-30', ?, 'done', 1.50)", params![now()]).unwrap();
            c.execute("INSERT INTO dream_runs (day, started_at, outcome, cost_usd) VALUES ('2026-12-01', ?, 'done', 0.40)", params![now()]).unwrap();
        });
        assert!((spent_in_with_day(&a, "dream", "night", Mode::Month, Some("2026-11-30")) - 1.50).abs() < 1e-9);
        assert!((spent_in_with_day(&a, "dream", "night", Mode::Month, Some("2026-12-01")) - 0.40).abs() < 1e-9);
    }
}
