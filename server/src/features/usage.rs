//! Usage: spend per Bot and provider, monthly limit warnings.
//! Owned by WP8. See megabots-master-spec.md, Part 2.
//!
//! Every task result the harness reports lands in the `usage` table (tokens, and cost when
//! the harness says it; NULL cost means "covered by plan"). At 80% and 95% of the monthly
//! limit the primary Bot posts one warning each, once per month.

use super::{settings, AppState, Feature};
use crate::adapters::Usage;
use crate::db::now;
use crate::runner::App;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, Datelike, Duration, FixedOffset, TimeZone};
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;

pub struct F;

impl Feature for F {
    fn name(&self) -> &'static str {
        "usage"
    }
    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS usage (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              bot_id TEXT NOT NULL,
              provider TEXT NOT NULL,
              model TEXT,
              input_tokens INTEGER NOT NULL DEFAULT 0,
              output_tokens INTEGER NOT NULL DEFAULT 0,
              cost_usd REAL,
              at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS usage_at ON usage(at);
            CREATE INDEX IF NOT EXISTS usage_bot ON usage(bot_id, at);",
        )
        .unwrap();
        // How the run was paid: "api" (real money on a key) or "subscription" (a plan; cost_usd is then an estimate at API prices).
        c.execute("ALTER TABLE usage ADD COLUMN billing TEXT", []).ok();
    }
    fn on_start(&self, app: &std::sync::Arc<App>) {
        fresh_start(app);
    }
    fn routes(&self) -> Router<AppState> {
        Router::new().route("/usage", get(summary))
    }
    fn on_usage(&self, app: &App, bot_id: &str, u: &Usage) {
        record(app, bot_id, u);
        check_limits(app);
    }
}

/// Stores one usage row.
fn record(app: &App, bot_id: &str, u: &Usage) {
    // The AI provider (e.g. "deepseek"), so API and plan rows can be told apart. Harness if unknown.
    // The provider the run really used (the runner names it); the Bot's current setting only when the runner did not say.
    let provider = u.provider.clone().unwrap_or_else(|| {
        app.db
            .bot(bot_id)
            .map(|b| crate::providers::of(b.provider.as_deref(), &b.harness).map(|p| p.id.clone()).unwrap_or(b.harness))
            .unwrap_or_default()
    });
    // The run's own billing (the harness's first event, kept by `limits`), else what the Bot's AI provider says.
    let billing = app
        .current_task(bot_id)
        .and_then(|(mid, _)| app.db.with(|c| super::limits::billing_of_run(c, mid)))
        .or_else(|| u.provider.as_deref().and_then(crate::providers::get).filter(|p| p.harness != "pi").map(|p| if p.uses_key() { "api" } else { "subscription" }.to_string()))
        .or_else(|| billing_of_bot(app, bot_id));
    app.db.with(|c| {
        c.execute(
            "INSERT INTO usage (bot_id, provider, model, input_tokens, output_tokens, cost_usd, at, billing) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![bot_id, provider, u.model, u.input_tokens as i64, u.output_tokens as i64, u.cost_usd, now(), billing],
        )
        .ok()
    });
}

/// For tests: one AI run of this Bot costing `usd`, paid on a key.
#[cfg(test)]
pub fn record_for_tests(app: &App, bot_id: &str, usd: f64) {
    app.db.with(|c| c.execute("INSERT INTO usage (bot_id, provider, model, input_tokens, output_tokens, cost_usd, at, billing) VALUES (?, 'anthropic', 'm', 10, 10, ?, ?, 'api')", params![bot_id, usd, now()]).ok());
}

/// How a Bot's runs are paid, from its AI provider: "api" on a key, "subscription" on a sign-in, None when unknown (Pi).
pub fn billing_of_bot(app: &App, bot_id: &str) -> Option<String> {
    let b = app.db.bot(bot_id)?;
    crate::providers::of(b.provider.as_deref(), &b.harness).filter(|p| p.harness != "pi").map(|p| if p.uses_key() { "api" } else { "subscription" }.to_string())
}


/// Tokens this Bot reported since `since` (ms). Tells "plan" from "no usage" on a task line.
pub fn tokens_since(app: &App, bot_id: &str, since: i64) -> u64 {
    app.db.with(|c| {
        c.query_row("SELECT COALESCE(SUM(input_tokens + output_tokens), 0) FROM usage WHERE bot_id = ? AND at >= ?", params![bot_id, since], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as u64
    })
}

/// "$0.04" (or "$0.001" for tiny amounts).
pub fn money(x: f64) -> String {
    if x > 0.0 && x < 0.01 { format!("${x:.3}") } else { format!("${x:.2}") }
}

fn tz_of(offset_min: i32) -> FixedOffset {
    FixedOffset::east_opt(offset_min.clamp(-14 * 60, 14 * 60) * 60).unwrap_or_else(|| FixedOffset::east_opt(0).unwrap())
}

/// Start and end (ms) of the calendar month containing `at_ms`, in a fixed offset (minutes
/// east of UTC), plus a key like "2026_11".
pub fn month_window(at_ms: i64, offset_min: i32) -> (i64, i64, String) {
    let tz = tz_of(offset_min);
    let d = DateTime::from_timestamp_millis(at_ms).unwrap_or_default().with_timezone(&tz);
    let start = tz.with_ymd_and_hms(d.year(), d.month(), 1, 0, 0, 0).unwrap();
    let (ny, nm) = if d.month() == 12 { (d.year() + 1, 1) } else { (d.year(), d.month() + 1) };
    let end = tz.with_ymd_and_hms(ny, nm, 1, 0, 0, 0).unwrap();
    (start.timestamp_millis(), end.timestamp_millis(), format!("{}_{:02}", d.year(), d.month()))
}

/// Which warning to post now, if any. `already` is the comma list stored for this month
/// ("80,95"). If spend jumped past both, only the louder one fires.
pub fn due_warning(spent: f64, limit: f64, already: &str) -> Option<u8> {
    if limit <= 0.0 {
        return None;
    }
    let pct = spent / limit * 100.0;
    let done = |t: u8| already.split(',').any(|x| x.trim() == t.to_string());
    [95u8, 80].into_iter().find(|&t| pct >= t as f64 && !done(t))
}

/// What to remember after firing `t`: firing 95 also covers 80.
fn remember(already: &str, t: u8) -> String {
    let mut v: Vec<String> = already.split(',').filter(|x| !x.trim().is_empty()).map(String::from).collect();
    let mut add = |x: String| {
        if !v.contains(&x) {
            v.push(x)
        }
    };
    if t >= 95 {
        add("80".into());
    }
    add(t.to_string());
    v.join(",")
}

/// Money paid this month: runs on an API key only (design strategy decision 1, approved by Rob Nov 17). Work covered by
/// a plan is not money, and rows from before VectoBots noted how a run was paid (billing NULL) are not counted: their
/// prices were wrong before the Nov 17 cost fixes (DeepSeek at Claude rates, resumed sessions counted again).
/// Rob, Nov 18 2026, 1:02 AM: "wipe those metrics, they are wrong, and start me from scratch". The cost rows saved before
/// the Nov 17 price fixes were inflated (DeepSeek priced at Claude rates, a resumed session counted again), so once, at
/// the first start of this build, every cost row so far is moved to `usage_before_reset` (kept, not shown, not counted)
/// and Huddle spend starts again from zero. `session_costs` stays, so a resumed session never counts its past again.
pub const FRESH_START: &str = "costs-2026-11-18";
pub(crate) fn fresh_start(app: &App) {
    app.db.with(|c| {
        c.execute_batch("CREATE TABLE IF NOT EXISTS usage_resets (id TEXT PRIMARY KEY, at INTEGER NOT NULL, rows INTEGER NOT NULL)").ok();
        let done: bool = c.query_row("SELECT 1 FROM usage_resets WHERE id = ?", [FRESH_START], |_| Ok(())).is_ok();
        if done {
            return;
        }
        let tx = c.unchecked_transaction().expect("transaction");
        tx.execute_batch("CREATE TABLE IF NOT EXISTS usage_before_reset AS SELECT * FROM usage WHERE 0").ok();
        tx.execute("INSERT INTO usage_before_reset SELECT * FROM usage", []).ok();
        let rows = tx.execute("DELETE FROM usage", []).unwrap_or(0);
        tx.execute("UPDATE rooms SET spent_usd = 0", []).ok(); // no rooms table (an old test app): nothing to reset
        tx.execute("INSERT INTO usage_resets (id, at, rows) VALUES (?, ?, ?)", params![FRESH_START, crate::db::now(), rows as i64]).ok();
        tx.commit().ok();
    });
}

fn month_spent(app: &App, start: i64, end: i64) -> f64 {
    app.db.with(|c| c.query_row("SELECT COALESCE(SUM(cost_usd), 0) FROM usage WHERE at >= ? AND at < ? AND billing = 'api'", params![start, end], |r| r.get::<_, f64>(0)).unwrap_or(0.0))
}

pub(crate) fn limit_usd(app: &App) -> f64 {
    settings::get(app, "monthly_limit_usd").and_then(|s| s.trim().parse::<f64>().ok()).filter(|x| x.is_finite() && *x > 0.0).unwrap_or(200.0)
}

/// True when pay-per-use spending has reached the app-wide limit (the Limits page: No limit, Per month or Total).
pub fn over_limit(app: &App) -> bool {
    super::all_limits::over(app, "app", "app")
}

/// After every usage report: the 75% notices, and the one card when the app-wide limit is reached.
pub fn check_limits(app: &App) {
    super::all_limits::check_notices(app);
}

#[derive(Deserialize, Default)]
struct Q {
    /// The browser's offset from UTC in minutes east, so month and day edges follow the user's clock.
    offset: Option<i32>,
}

async fn summary(State(app): State<AppState>, Query(q): Query<Q>) -> Json<Value> {
    Json(build_summary(&app, now(), q.offset.unwrap_or(0)))
}

pub fn build_summary(app: &App, at: i64, offset_min: i32) -> Value {
    super::voice::close_stale(app);
    let (start, end, key) = month_window(at, offset_min);
    let limit = limit_usd(app);
    let spent = month_spent(app, start, end);
    // The app-wide row of the Limits page: No limit shows no limit; a Total limit is measured against everything so far.
    let (limit_shown, limit_mode, limit_spent) = match super::all_limits::rule(app, "app", "app") {
        Some(r) => (r.amount, if r.mode == super::all_limits::Mode::Total { "total" } else { "month" }, super::all_limits::spent(app, "app", "app")),
        None => (0.0, "none", spent),
    };
    let _ = limit;
    let (plan_tokens, tin, tout) = app.db.with(|c| {
        c.query_row(
            "SELECT COALESCE(SUM(CASE WHEN cost_usd IS NULL THEN input_tokens + output_tokens END), 0), COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0) FROM usage WHERE at >= ? AND at < ?",
            params![start, end],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)),
        )
        .unwrap_or_default()
    });
    // Per Bot: (tasks, tokens in, tokens out, cost)
    let mut per: HashMap<String, (i64, i64, i64, f64)> = HashMap::new();
    app.db.with(|c| {
        let mut s = c
            .prepare("SELECT bot_id, COUNT(*), COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0), COALESCE(SUM(cost_usd), 0) FROM usage WHERE at >= ? AND at < ? GROUP BY bot_id")
            .unwrap();
        for r in s.query_map(params![start, end], |r| Ok((r.get::<_, String>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))).unwrap().flatten() {
            per.insert(r.0, r.1);
        }
    });
    // Live voice (Gemini Live) is its own line under each Bot: what the Bot's AI cost (thinking) and what talking out loud cost (voice).
    let mut voice_per: HashMap<String, (i64, f64)> = HashMap::new();
    app.db.with(|c| {
        let mut s = c.prepare("SELECT bot_id, COUNT(*), COALESCE(SUM(cost_usd), 0) FROM usage WHERE provider IN ('gemini-live', 'openai-realtime', 'xai-realtime', 'google-voice-v2') AND at >= ? AND at < ? GROUP BY bot_id").unwrap();
        for r in s.query_map(params![start, end], |r| Ok((r.get::<_, String>(0)?, (r.get::<_, i64>(1)?, r.get::<_, f64>(2)?)))).unwrap().flatten() {
            voice_per.insert(r.0, r.1);
        }
    });
    let voice_total: f64 = voice_per.values().map(|v| v.1).sum();
    let mut bots: Vec<Value> = Vec::new();
    for b in app.db.bots() {
        let (t, i, o, cost) = per.remove(&b.id).unwrap_or_default();
        let (vt, vc) = voice_per.remove(&b.id).unwrap_or_default();
        bots.push(json!({ "botId": b.id, "name": b.name, "tasks": t, "inputTokens": i, "outputTokens": o, "costUsd": cost, "voiceUsd": vc, "thinkingUsd": (cost - vc).max(0.0), "voiceCalls": vt }));
    }
    // Listening in group chats and Huddles belongs to no one Bot.
    if let Some((t, i, o, cost)) = per.remove("_voice") {
        bots.push(json!({ "botId": null, "name": "Voice in groups", "tasks": t, "inputTokens": i, "outputTokens": o, "costUsd": cost, "voiceUsd": cost, "thinkingUsd": 0.0, "voiceCalls": t }));
    }
    // Overnight thinking is not a Bot: its cost shows as one line named Memory.
    if let Some((t, i, o, cost)) = per.remove("_memory") {
        bots.push(json!({ "botId": null, "name": "Memory", "tasks": t, "inputTokens": i, "outputTokens": o, "costUsd": cost }));
    }
    for (t, i, o, cost) in per.into_values() {
        bots.push(json!({ "botId": null, "name": "Removed Bot", "tasks": t, "inputTokens": i, "outputTokens": o, "costUsd": cost }));
    }
    bots.sort_by(|a, b| b["costUsd"].as_f64().partial_cmp(&a["costUsd"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));

    // Last 30 days, newest day last, in the user's offset.
    let tz = tz_of(offset_min);
    let today = DateTime::from_timestamp_millis(at).unwrap_or_default().with_timezone(&tz).date_naive();
    let first = today - Duration::days(29);
    let first_ms = tz.from_local_datetime(&first.and_hms_opt(0, 0, 0).unwrap()).unwrap().timestamp_millis();
    // Per day: the size of all runs (costUsd, as before), what was paid on keys (paidUsd) and what plans covered (planUsd).
    let mut by_day: HashMap<String, (f64, i64, f64, f64)> = HashMap::new();
    app.db.with(|c| {
        let mut s = c.prepare("SELECT at, cost_usd, input_tokens, output_tokens, billing, provider, model FROM usage WHERE at >= ?").unwrap();
        for (t, cost, tin_r, tout_r, billing, prov, model) in s
            .query_map([first_ms], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<f64>>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Option<String>>(6)?,
                ))
            })
            .unwrap()
            .flatten()
        {
            let d = DateTime::from_timestamp_millis(t).unwrap_or_default().with_timezone(&tz).date_naive().to_string();
            let e = by_day.entry(d).or_default();
            let x = cost.unwrap_or(0.0);
            let tok = tin_r + tout_r;
            e.0 += x;
            e.1 += tok;
            match billing.as_deref() {
                Some("api") => e.2 += x,
                Some("subscription") => {
                    let est = cost.unwrap_or_else(|| {
                        let harness = crate::providers::get(&prov).map(|p| p.harness.as_str()).unwrap_or(prov.as_str());
                        crate::providers::estimate_plan_cost(harness, model.as_deref(), tin_r.max(0) as u64, tout_r.max(0) as u64, 0).unwrap_or(0.0)
                    });
                    e.3 += est;
                }
                _ => {}
            }
        }
    });
    let days: Vec<Value> = (0..30)
        .map(|i| {
            let d = (first + Duration::days(i)).to_string();
            let (cost, tokens, paid, plan) = by_day.get(&d).copied().unwrap_or_default();
            json!({ "day": d, "costUsd": cost, "tokens": tokens, "paidUsd": paid, "planUsd": plan })
        })
        .collect();
    // One line per plan sign-in (Claude plan, ChatGPT plan, ...): the Bots on it, and what its runs used this month. A plan has no price per call, so
    // this is tasks, tokens and an at-API-prices estimate. A plan shows once a Bot uses it or it has run something this month.
    let all_bots = app.db.bots();
    let plans: Vec<Value> = crate::providers::all()
        .iter()
        .filter(|p| !p.uses_key() && p.harness != "pi")
        .filter_map(|p| {
            let on: Vec<String> = all_bots
                .iter()
                .filter(|b| crate::providers::of(b.provider.as_deref(), &b.harness).map(|x| x.id == p.id).unwrap_or(false))
                .map(|b| b.name.clone())
                .collect();
            let (tasks, tin, tout, est, last) = app.db.with(|c| {
                let mut s = c
                    .prepare("SELECT model, input_tokens, output_tokens, cost_usd, at FROM usage WHERE provider = ? AND at >= ? AND at < ?")
                    .unwrap();
                let mut n = 0_i64;
                let mut i_sum = 0_i64;
                let mut o_sum = 0_i64;
                let mut e_sum = 0.0_f64;
                let mut last_at = 0_i64;
                for (m, i, o, cost, at_row) in s
                    .query_map(params![p.id, start, end], |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, Option<f64>>(3)?, r.get::<_, i64>(4)?)))
                    .unwrap()
                    .flatten()
                {
                    n += 1;
                    i_sum += i;
                    o_sum += o;
                    e_sum += cost.unwrap_or_else(|| {
                        crate::providers::estimate_plan_cost(&p.harness, m.as_deref(), i.max(0) as u64, o.max(0) as u64, 0).unwrap_or(0.0)
                    });
                    if at_row > last_at {
                        last_at = at_row;
                    }
                }
                (n, i_sum, o_sum, e_sum, last_at)
            });
            if on.is_empty() && tasks == 0 {
                return None;
            }
            Some(json!({ "id": p.id, "label": p.label, "harness": p.harness, "bots": on, "tasks": tasks, "inputTokens": tin, "outputTokens": tout, "estimateUsd": est, "lastAt": last }))
        })
        .collect();
    // Voice calls this month: calls, minutes and what they cost (already inside spentUsd).
    let (v_calls, v_secs, v_cost) = app.db.with(|c| {
        c.query_row(
            "SELECT COUNT(*), COALESCE(SUM(seconds), 0), COALESCE(SUM(cost_usd), 0) FROM voice_calls WHERE preview = 0 AND started_at >= ? AND started_at < ?",
            params![start, end],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?, r.get::<_, f64>(2)?)),
        )
        .unwrap_or_default()
    });
    json!({
        "voice": { "calls": v_calls, "minutes": v_secs / 60.0, "costUsd": v_cost, "totalUsd": voice_total },
        "month": key.replace('_', "-"), "limitUsd": limit_shown, "limitMode": limit_mode, "spentUsd": spent,
        "percent": if limit_shown > 0.0 { limit_spent / limit_shown * 100.0 } else { 0.0 },
        "planTokens": plan_tokens, "inputTokens": tin, "outputTokens": tout,
        "bots": bots, "days": days, "plans": plans
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn thresholds_fire_once() {
        assert_eq!(due_warning(100.0, 180.0, ""), None);
        assert_eq!(due_warning(145.0, 180.0, ""), Some(80)); // 80.5%
        let a = remember("", 80);
        assert_eq!(a, "80");
        assert_eq!(due_warning(150.0, 180.0, &a), None);
        assert_eq!(due_warning(172.0, 180.0, &a), Some(95)); // 95.5%
        let b = remember(&a, 95);
        assert_eq!(due_warning(500.0, 180.0, &b), None);
    }

    #[test]
    fn jump_past_both_fires_the_louder_once() {
        let t = due_warning(179.0, 180.0, "").unwrap();
        assert_eq!(t, 95);
        let a = remember("", t);
        assert_eq!(a, "80,95");
        assert_eq!(due_warning(179.0, 180.0, &a), None);
    }

    #[test]
    fn bad_limit_never_fires() {
        assert_eq!(due_warning(10.0, 0.0, ""), None);
    }

    #[test]
    fn month_buckets() {
        // 2026-11-30 23:30 UTC is already December in UTC+1, still November in UTC.
        let t = Utc.with_ymd_and_hms(2026, 11, 30, 23, 30, 0).unwrap().timestamp_millis();
        let (s, e, k) = month_window(t, 0);
        assert_eq!(k, "2026_11");
        assert_eq!(s, Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap().timestamp_millis());
        assert_eq!(e, Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap().timestamp_millis());
        assert_eq!(month_window(t, 60).2, "2026_12");
        // December rolls into the next year.
        let d = Utc.with_ymd_and_hms(2026, 12, 15, 12, 0, 0).unwrap().timestamp_millis();
        assert_eq!(month_window(d, 0).1, Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap().timestamp_millis());
    }

    #[test]
    fn money_format() {
        assert_eq!(money(0.04), "$0.04");
        assert_eq!(money(0.0012), "$0.001");
        assert_eq!(money(12.5), "$12.50");
    }
}
