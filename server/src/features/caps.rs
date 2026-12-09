//! Per-Bot monthly spend caps (Rob, 2026-11-17: "a small step right after A2").
//!
//! The owner gives a Bot a monthly cap in dollars. Spend is what the Bot's runs cost this calendar month (the
//! server's time zone), at API prices: a run on a subscription counts what the same work would cost through an
//! API key, so one number works for every Bot. When a Bot has reached its cap, its next message does not start:
//! it waits, calmly (never a failure), and ONE card per Bot asks the owner to raise the cap by an exact amount or
//! keep the Bot paused. Raising the cap (on the card or in About this Bot) starts what waited, in order.
//!
//! What this version does not do: a run that is already going is not stopped at the cap (a run can go past it);
//! and a cap as a percent of a subscription plan is later (Claude reports the whole account's use, not a Bot's).

use super::{user_only, AppState, Caller, Feature};
use crate::db::{now, Message};
use crate::runner::App;
use crate::ApiError;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::sync::Arc;

pub struct Caps;
pub static F: Caps = Caps;

const KEEP: &str = "Keep it paused";
/// The most a cap can be: a typo of an extra zero should not open the tap.
const CAP_MAX: f64 = 10_000.0;

impl Feature for Caps {
    fn name(&self) -> &'static str {
        "caps"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS bot_caps (
               bot_id TEXT PRIMARY KEY,
               cap_usd REAL NOT NULL,
               alert_message INTEGER
             );
             CREATE TABLE IF NOT EXISTS bot_cap_waiting (
               message_id INTEGER PRIMARY KEY,
               bot_id TEXT NOT NULL,
               at INTEGER NOT NULL
             );",
        )
        .unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/caps", get(caps_api)).route("/bots/{id}/cap", put(set_cap_api))
    }

    fn on_start(&self, app: &Arc<App>) {
        remember(app);
        // A new month (or a cap raised while the server was down): what waited and may run now, runs.
        release(app);
        // And at a new month while the server runs: look again every ten minutes.
        let weak = Arc::downgrade(app);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(600)).await;
                let Some(app) = weak.upgrade() else { return };
                release(&app);
            }
        });
    }

    /// A Bot that has reached its cap does not start a new run: the message waits, and one card says why.
    fn veto_run(&self, app: &App, msg: &Message) -> bool {
        let Some(cap) = cap_of(app, &msg.bot_id) else { return false };
        let spent = spent_this_month(app, &msg.bot_id);
        if spent < cap {
            return false;
        }
        // SEATS: a seat's message has a negative id nothing can release later: it is refused, with the seat's own line.
        if msg.role == "seat" {
            super::seats::refused_by_bot_cap(app, msg);
            return true;
        }
        app.db.set_status(msg.id, "paused");
        app.db.with(|c| c.execute("INSERT OR IGNORE INTO bot_cap_waiting (message_id, bot_id, at) VALUES (?, ?, ?)", params![msg.id, msg.bot_id, now()]).ok());
        cap_card(app, &msg.bot_id, cap, spent);
        true
    }

    fn on_card_answered(&self, app: &App, m: &Message, answer: &str) {
        let Some(q) = m.question.as_ref() else { return };
        let Some(bot_id) = q["capBot"].as_str() else { return };
        app.db.with(|c| c.execute("UPDATE bot_caps SET alert_message = NULL WHERE bot_id = ? AND alert_message = ?", params![bot_id, m.id]).ok());
        // Only the raise option raises (the runner hands over the picked option's label, for the owner only).
        if answer == KEEP || !answer.starts_with("Raise the cap to ") {
            return;
        }
        if let Some(new_cap) = q["raiseTo"].as_f64() {
            set_cap(app, bot_id, Some(new_cap));
        }
    }
}

/// The Bot's cap in dollars, if it has one.
pub fn cap_of(app: &App, bot_id: &str) -> Option<f64> {
    super::all_limits::amount_of(app, "bot", bot_id) // the Limits page owns the mode; No limit gives None
}

/// The Limits page writes a Bot's amount without touching its waiting card.
pub fn set_cap_amount(app: &App, bot_id: &str, v: f64) {
    app.db.with(|x| x.execute("INSERT INTO bot_caps (bot_id, cap_usd) VALUES (?, ?) ON CONFLICT(bot_id) DO UPDATE SET cap_usd = excluded.cap_usd", params![bot_id, v]).ok());
}

/// What the Bot's runs cost this calendar month, in the server's time zone, at API prices.
pub fn spent_this_month(app: &App, bot_id: &str) -> f64 {
    super::all_limits::spent(app, "bot", bot_id) // pay-per-use only, in the limit's own window
}

/// What this Bot's live voice (Gemini Live) cost since `from` (ms): part of its spend above, shown apart on Costs.
fn voice_since(app: &App, bot_id: &str, from: i64) -> f64 {
    app.db.with(|c| c.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM usage WHERE bot_id = ? AND provider IN ('gemini-live', 'openai-realtime', 'xai-realtime', 'google-voice-v2') AND at >= ?", params![bot_id, from], |r| r.get::<_, f64>(0)).unwrap_or(0.0))
}
/// This month's and today's live voice cost for a Bot, in the server's own day and month.
fn voice_figures(app: &App, bot_id: &str) -> (f64, f64) {
    let offset = chrono::Local::now().offset().local_minus_utc() / 60;
    let (start, _, _) = super::usage::month_window(now(), offset);
    let n = chrono::Local::now();
    let midnight = chrono::TimeZone::with_ymd_and_hms(&chrono::Local, chrono::Datelike::year(&n), chrono::Datelike::month(&n), chrono::Datelike::day(&n), 0, 0, 0).single().map(|d| d.timestamp_millis()).unwrap_or(0);
    ((voice_since(app, bot_id, start) * 100.0).round() / 100.0, (voice_since(app, bot_id, midnight) * 100.0).round() / 100.0)
}

/// What a Bot really paid (billing 'api', live voice included) and what a plan covered (billing 'subscription'), since `from`.
/// Each row keeps the billing it had when it ran, so a Bot that switches between plan and keys is never repriced afterwards.
fn paid_since(app: &App, bot_id: &str, from: i64) -> (f64, f64) {
    app.db.with(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(CASE WHEN billing = 'api' THEN cost_usd END), 0), COALESCE(SUM(CASE WHEN billing = 'subscription' THEN cost_usd END), 0) FROM usage WHERE bot_id = ? AND at >= ? AND cost_usd IS NOT NULL",
            params![bot_id, from],
            |r| Ok((r.get::<_, f64>(0)?, r.get::<_, f64>(1)?)),
        )
        .unwrap_or((0.0, 0.0))
    })
}
/// (api this month, plan this month, api today, plan today), rounded to cents.
fn paid_figures(app: &App, bot_id: &str) -> (f64, f64, f64, f64) {
    let offset = chrono::Local::now().offset().local_minus_utc() / 60;
    let (start, _, _) = super::usage::month_window(now(), offset);
    let n = chrono::Local::now();
    let midnight = chrono::TimeZone::with_ymd_and_hms(&chrono::Local, chrono::Datelike::year(&n), chrono::Datelike::month(&n), chrono::Datelike::day(&n), 0, 0, 0).single().map(|d| d.timestamp_millis()).unwrap_or(0);
    let r = |x: f64| (x * 100.0).round() / 100.0;
    let (am, pm) = paid_since(app, bot_id, start);
    let (at, pt) = paid_since(app, bot_id, midnight);
    (r(am), r(pm), r(at), r(pt))
}

/// The amount offered on the card: half again the cap, and at least $1 above this month's spend, in whole dollars.
fn raise_to(cap: f64, spent: f64) -> f64 {
    (cap * 1.5).max(spent + 1.0).ceil().min(CAP_MAX)
}

fn cap_card(app: &App, bot_id: &str, cap: f64, spent: f64) {
    let open: Option<i64> = app.db.with(|c| c.query_row("SELECT alert_message FROM bot_caps WHERE bot_id = ?", [bot_id], |r| r.get(0)).ok().flatten());
    if open.and_then(|id| app.db.message(id)).is_some_and(|m| m.question.as_ref().is_some_and(|q| !q["picked"].is_number())) {
        return; // one card per Bot
    }
    let Some(bot) = app.db.bot(bot_id) else { return };
    let Some(primary) = app.db.bots().into_iter().find(|b| b.primary) else { return };
    let to = raise_to(cap, spent);
    let money = super::usage::money;
    let q = json!({
        "title": format!("{} reached its monthly cap", bot.name),
        "detail": format!("Bot cap: {} of {} this month, at API prices. Its work waits; nothing failed. Raise the cap to {} to carry on now, or keep it paused until next month.", money(spent), money(cap), money(to)),
        "options": [format!("Raise the cap to {}", money(to)), KEEP],
        "capBot": bot_id,
        "raiseTo": to,
    });
    let m = app.post_card(&primary.id, &q);
    app.db.with(|c| c.execute("UPDATE bot_caps SET alert_message = ? WHERE bot_id = ?", params![m.id, bot_id]).ok());
    // The Bot's own chat says so too, calmly (the saved stop mark: never a failure).
    app.say_stopped(bot_id, &format!("Paused: I reached my monthly cap of {}. Raise it to carry on.", money(cap)));
}

/// Sets (Some) or removes (None) a Bot's cap, then starts what waited if the Bot is now under it.
pub fn set_cap(app: &App, bot_id: &str, cap: Option<f64>) {
    // An open card for this Bot is answered by the change (read before a removal drops the row).
    let open: Option<i64> = app.db.with(|c| c.query_row("SELECT alert_message FROM bot_caps WHERE bot_id = ?", [bot_id], |r| r.get(0)).ok().flatten());
    match cap {
        Some(c) => app.db.with(|x| {
            x.execute("INSERT INTO bot_caps (bot_id, cap_usd) VALUES (?, ?) ON CONFLICT(bot_id) DO UPDATE SET cap_usd = excluded.cap_usd", params![bot_id, c]).ok()
        }),
        None => app.db.with(|x| x.execute("DELETE FROM bot_caps WHERE bot_id = ?", [bot_id]).ok()),
    };
    // About this Bot and the Limits page are one setting: a cap there turns the row on (monthly), No cap turns it off.
    app.db.with(|x| match cap {
        Some(c) => x.execute("UPDATE limit_rows SET mode = CASE WHEN mode = 'none' THEN 'month' ELSE mode END, amount = ? WHERE kind = 'bot' AND id = ?", params![c, bot_id]).ok(),
        None => x.execute("UPDATE limit_rows SET mode = 'none' WHERE kind = 'bot' AND id = ?", [bot_id]).ok(),
    });
    if let Some(m) = open.and_then(|id| app.db.message(id))
        && let Some(mut q) = m.question.clone().filter(|q| !q["picked"].is_number())
    {
        q["picked"] = json!(0);
        q["answer"] = json!("Cap changed");
        app.db.set_question(m.id, &q);
        app.db.with(|c| c.execute("UPDATE bot_caps SET alert_message = NULL WHERE bot_id = ?", [bot_id]).ok());
        if let Some(m) = app.db.message(m.id) {
            app.push_message(&m);
        }
    }
    if let Some(a) = arc_of(app) {
        release(&a);
    }
    app.send(json!({ "type": "caps", "botId": bot_id }));
}

/// A limit changed on the Limits page: what waited for a Bot cap may start now.
pub fn changed(app: &App) {
    if let Some(a) = arc_of(app) {
        release(&a);
    }
}

/// Starts, in order, the messages that waited for Bots now under their cap.
fn release(app: &Arc<App>) {
    super::all_limits::release_waiting(app);
    let rows: Vec<(i64, String)> = app.db.with(|c| {
        c.prepare("SELECT message_id, bot_id FROM bot_cap_waiting ORDER BY message_id")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()))
            .unwrap_or_default()
    });
    for (mid, bot_id) in rows {
        if cap_of(app, &bot_id).is_some_and(|cap| spent_this_month(app, &bot_id) >= cap) {
            continue;
        }
        app.db.with(|c| c.execute("DELETE FROM bot_cap_waiting WHERE message_id = ?", [mid]).ok());
        if let Some(m) = app.db.message(mid).filter(|m| m.status.as_deref() == Some("paused")) {
            app.db.set_status(mid, "queued");
            app.enqueue(m);
        }
    }
}

async fn caps_api(State(app): State<AppState>) -> Json<Value> {
    super::voice::close_stale(&app);
    let ids: Vec<String> = app.db.bots().into_iter().map(|b| b.id).collect();
    let mut out = serde_json::Map::new();
    for id in ids {
        let waiting: i64 = app.db.with(|c| c.query_row("SELECT COUNT(*) FROM bot_cap_waiting WHERE bot_id = ?", [&id], |r| r.get(0)).unwrap_or(0));
        let (vm, vt) = voice_figures(&app, &id);
        let pm = paid_figures(&app, &id);
        out.insert(id.clone(), json!({ "capUsd": cap_of(&app, &id), "spentUsd": (spent_this_month(&app, &id) * 100.0).round() / 100.0, "waiting": waiting, "voiceUsd": vm, "voiceTodayUsd": vt, "apiUsd": pm.0, "planUsd": pm.1, "apiTodayUsd": pm.2, "planTodayUsd": pm.3 }));
    }
    Json(json!({ "bots": out }))
}

/// PUT /api/bots/{id}/cap `{ capUsd: number | null }`: the owner only.
async fn set_cap_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    app.db.bot(&id).ok_or_else(|| crate::bad("No such Bot"))?;
    let cap = match &v["capUsd"] {
        Value::Null => None,
        x => Some(
            x.as_f64()
                .map(|c| (c * 100.0).round() / 100.0)
                .filter(|c| c.is_finite() && *c >= 0.01 && *c <= CAP_MAX)
                .ok_or_else(|| crate::bad("A cap is a dollar amount from $0.01 up to $10,000."))?,
        ),
    };
    set_cap(&app, &id, cap);
    let (vm, vt) = voice_figures(&app, &id);
    let pm = paid_figures(&app, &id);
    Ok(Json(json!({ "capUsd": cap_of(&app, &id), "spentUsd": spent_this_month(&app, &id), "voiceUsd": vm, "voiceTodayUsd": vt, "apiUsd": pm.0, "planUsd": pm.1, "apiTodayUsd": pm.2, "planTodayUsd": pm.3 })))
}

// ---- plumbing: hooks only have `&App`; `enqueue` needs the Arc ----

static APPS: std::sync::Mutex<Vec<(usize, std::sync::Weak<App>)>> = std::sync::Mutex::new(Vec::new());

fn remember(app: &Arc<App>) {
    let key = Arc::as_ptr(app) as usize;
    let mut v = APPS.lock().unwrap_or_else(|e| e.into_inner());
    v.retain(|(_, w)| w.strong_count() > 0);
    if !v.iter().any(|(k, _)| *k == key) {
        v.push((key, Arc::downgrade(app)));
    }
}

fn arc_of(app: &App) -> Option<Arc<App>> {
    let key = app as *const App as usize;
    APPS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, _)| *k == key).and_then(|(_, w)| w.upgrade())
}

#[cfg(test)]
#[path = "caps_tests.rs"]
mod tests;
