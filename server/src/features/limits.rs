//! The subscription usage meter: how each run was billed, and the latest 5-hour and weekly limit
//! readings of each sign-in, exactly as the harness reported them. Spec 0.16 (A2), roadmap item
//! "subscription usage meter".
//!
//! Nothing here is computed from a plan's quota. A reading is only what the harness said, with the
//! time it said it. The format is not documented by the harness and can change, so it is read
//! defensively: a missing or odd field is "not reported", never guessed.
//! Tested against Claude Code 2.1.326 (Nov 17 2026): the `init` event's `apiKeySource` ("none" for an
//! account sign-in) and the `rate_limit_event` with `unifiedWindows.five_hour` / `seven_day`.
//!
//! The limit belongs to a sign-in, not to a Bot: every Bot on one harness shares the server's sign-in,
//! so a reading is keyed by harness and billing kind ("claude:subscription").
//!
//! Tables: `run_billing` (one row per run), `account_limits` (one row per sign-in).

use super::{user_only, AppState, Caller, Feature, RunSummary};
use crate::db::{now, Message};
use crate::runner::App;
use crate::ApiError;
use axum::extract::State;
use axum::routing::get;
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;

pub struct F;

/// The windows the meter shows, in order, with their on-screen names.
const WINDOWS: [(&str, &str); 2] = [("five_hour", "5 hours"), ("seven_day", "Week")];

/// Runs refused at a limit while they ran: (App, message id) -> (when the limit resets in ms, account, harness).
type Refused = ((String, i64), (Option<i64>, String, String));
static REFUSED: Mutex<Vec<Refused>> = Mutex::new(Vec::new());

impl Feature for F {
    fn name(&self) -> &'static str {
        "limits"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS run_billing (
              message_id INTEGER PRIMARY KEY,
              bot_id TEXT NOT NULL,
              harness TEXT NOT NULL,
              billing TEXT NOT NULL,
              at INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS run_billing_bot ON run_billing(bot_id, at);
            CREATE TABLE IF NOT EXISTS account_limits (
              account TEXT PRIMARY KEY,
              harness TEXT NOT NULL,
              billing TEXT NOT NULL,
              info TEXT NOT NULL,
              read_at INTEGER NOT NULL DEFAULT 0
            );",
        )
        .unwrap();
        // The one Today card per account that hit its limit (contract v6).
        c.execute("ALTER TABLE account_limits ADD COLUMN alert_message INTEGER", []).ok();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/limits", get(limits_api))
    }

    fn on_harness_info(&self, app: &App, bot_id: &str, harness: &str, kind: &str, value: &Value) {
        let at = now();
        match kind {
            "billing" => {
                let Some((mid, _)) = app.current_task(bot_id) else { return };
                let billing = billing_for(app, bot_id, harness, value);
                app.db.with(|c| {
                    c.execute("INSERT OR REPLACE INTO run_billing (message_id, bot_id, harness, billing, at) VALUES (?, ?, ?, ?, ?)", params![mid, bot_id, harness, billing, at]).ok()
                });
            }
            "limits" => {
                if !value.is_object() {
                    return;
                }
                let billing = app
                    .current_task(bot_id)
                    .and_then(|(mid, _)| app.db.with(|c| c.query_row("SELECT billing FROM run_billing WHERE message_id = ?", [mid], |r| r.get::<_, String>(0)).ok()))
                    .unwrap_or_else(|| billing_for(app, bot_id, harness, &Value::Null).into());
                let account = format!("{harness}:{billing}");
                store_reading(app, harness, &billing, value, at);
                // A run refused at its limit: its job stops calmly until the reset (see `jobs`).
                if refused(value)
                    && let Some((mid, _)) = app.current_task(bot_id)
                {
                    let key = (app.cfg.data_dir.display().to_string(), mid);
                    let mut v = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
                    v.retain(|(k, _)| *k != key);
                    v.push((key, (secs_to_ms(&value["resetsAt"]), account.clone(), harness.to_string())));
                }
                app.send(json!({ "type": "limits" }));
            }
            _ => {}
        }
    }

    /// The `jobs` module has stopped the refused run's job by now (it comes first): the account's one card follows.
    fn on_run_finished(&self, app: &App, _bot_id: &str, s: &RunSummary) {
        let key = (app.cfg.data_dir.display().to_string(), s.message_id);
        let gone = {
            let mut v = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
            let i = v.iter().position(|(k, _)| *k == key);
            i.map(|i| v.remove(i).1)
        };
        if let Some((_, account, harness)) = gone {
            limit_card(app, &account, &harness);
        }
    }

    /// "Hold them" on the limit card: those jobs wait for the owner's Resume.
    fn on_card_answered(&self, app: &App, m: &Message, answer: &str) {
        let Some(q) = m.question.as_ref() else { return };
        let Some(account) = q["limitAccount"].as_str() else { return };
        if answer == HOLD {
            let harness = account.split(':').next().unwrap_or("");
            let ids: Vec<i64> = super::jobs::limit_waiting(app, harness).into_iter().filter(|(_, t)| t.is_some()).map(|(id, _)| id).collect();
            super::jobs::hold_limit_jobs(app, &ids);
        }
        app.db.with(|c| c.execute("UPDATE account_limits SET alert_message = NULL WHERE account = ? AND alert_message = ?", params![account, m.id]).ok());
    }
}

const HOLD: &str = "Hold them";

/// Saves a sign-in's latest reading (from a run, or from the 5-minute check in `plan_poll`).
pub fn store_reading(app: &App, harness: &str, billing: &str, info: &Value, read_at: i64) {
    let account = format!("{harness}:{billing}");
    super::plan_pace::record(app, &account, info, read_at);
    app.db.with(|c| {
        c.execute(
            "INSERT INTO account_limits (account, harness, billing, info, read_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(account) DO UPDATE SET info = ?4, read_at = ?5",
            params![account, harness, billing, info.to_string(), read_at],
        )
        .ok()
    });
}

/// When a sign-in's reading was taken, if it has one.
pub fn read_at(app: &App, harness: &str, billing: &str) -> Option<i64> {
    let account = format!("{harness}:{billing}");
    app.db.with(|c| c.query_row("SELECT read_at FROM account_limits WHERE account = ?", [account], |r| r.get(0)).ok())
}

fn harness_label(h: &str) -> String {
    match h {
        "claude" => "Claude".into(),
        "codex" => "Codex".into(),
        "agy" => "Gemini / Antigravity".into(),
        _ => h.to_string(),
    }
}

/// The card's words for what waits on this account.
fn limit_words(app: &App, harness: &str) -> Option<(String, String)> {
    let waiting = super::jobs::limit_waiting(app, harness);
    if waiting.is_empty() {
        return None;
    }
    let timed: Vec<i64> = waiting.iter().filter_map(|(_, t)| *t).collect();
    let title = format!("{} usage limit reached", harness_label(harness));
    let jobs = |n: usize| if n == 1 { "1 job".to_string() } else { format!("{n} jobs") };
    let detail = match timed.iter().min() {
        Some(t) => format!("{} start again at {}, one at a time. Hold them to start them yourself.", jobs(timed.len()), super::jobs::local_time(app, *t)),
        None => format!("{} wait for you to press Resume.", jobs(waiting.len())),
    };
    Some((title, detail))
}

/// Posts or updates the one Today card of an account that hit its limit.
fn limit_card(app: &App, account: &str, harness: &str) {
    let Some((title, detail)) = limit_words(app, harness) else { return };
    let open: Option<i64> = app.db.with(|c| c.query_row("SELECT alert_message FROM account_limits WHERE account = ?", [account], |r| r.get(0)).ok().flatten());
    let open = open.and_then(|id| app.db.message(id)).filter(|m| m.question.as_ref().is_some_and(|q| !q["picked"].is_number()));
    match open {
        Some(m) => {
            let mut q = m.question.clone().unwrap_or_default();
            q["title"] = json!(title);
            q["detail"] = json!(detail);
            app.db.set_question(m.id, &q);
            if let Some(m) = app.db.message(m.id) {
                app.push_message(&m);
            }
        }
        None => {
            let Some(primary) = app.db.bots().into_iter().find(|b| b.primary) else { return };
            let q = json!({ "title": title, "detail": detail, "options": [HOLD, "OK"], "limitAccount": account });
            let m = app.post_card(&primary.id, &q);
            app.db.with(|c| c.execute("UPDATE account_limits SET alert_message = ? WHERE account = ?", params![m.id, account]).ok());
        }
    }
}

/// Clears each account's limit card once nothing on it waits to start by itself.
pub fn clear_done_alerts(app: &App) {
    let open: Vec<(String, String, i64)> = app.db.with(|c| {
        c.prepare("SELECT account, harness, alert_message FROM account_limits WHERE alert_message IS NOT NULL")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).map(|m| m.flatten().collect()))
            .unwrap_or_default()
    });
    for (account, harness, mid) in open {
        if super::jobs::limit_waiting(app, &harness).iter().any(|(_, t)| t.is_some()) {
            continue;
        }
        if let Some(m) = app.db.message(mid)
            && let Some(mut q) = m.question.clone().filter(|q| !q["picked"].is_number())
        {
            q["picked"] = json!(1);
            q["answer"] = json!("Work started again");
            app.db.set_question(mid, &q);
            if let Some(m) = app.db.message(mid) {
                app.push_message(&m);
            }
            super::waiting::close_for_message(app, mid, "work started again");
        }
        app.db.with(|c| c.execute("UPDATE account_limits SET alert_message = NULL WHERE account = ?", [&account]).ok());
    }
}

/// How a Bot's run is billed. A Bot on a key provider (its own endpoint and key, e.g. anthropic-api) is "api" whatever the
/// harness reports: Claude Code that talks through botd's /api/llm forwarding says its key source is "none", like a sign-in.
/// Otherwise the harness's key source decides (`billing_of`).
fn billing_for(app: &App, bot_id: &str, harness: &str, v: &Value) -> &'static str {
    let bot = app.db.bot(bot_id);
    if crate::providers::of(bot.as_ref().and_then(|b| b.provider.as_deref()), harness).is_some_and(|p| p.uses_key()) {
        return "api";
    }
    billing_of(v)
}

/// "subscription" for an account sign-in, "api" for an API key.
pub fn billing_of(v: &Value) -> &'static str {
    match v["source"].as_str() {
        Some("none") | None => "subscription",
        Some(_) => "api",
    }
}

/// True when the harness said this run was refused at a limit.
fn refused(info: &Value) -> bool {
    info["status"].as_str() == Some("rejected")
}

/// Unix seconds (as the harness sends them) to milliseconds. Anything odd is None.
fn secs_to_ms(v: &Value) -> Option<i64> {
    v.as_f64().filter(|s| s.is_finite() && *s > 0.0 && *s < 1e11).map(|s| (s * 1000.0) as i64)
}

/// Was the run of `message_id` refused at a limit? Some(reset time, if reported). For `jobs`, which runs
/// its finish hook before this module forgets the run.
pub fn refused_run(app: &App, message_id: i64) -> Option<Option<i64>> {
    let key = (app.cfg.data_dir.display().to_string(), message_id);
    REFUSED.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, _)| *k == key).map(|(_, r)| r.0)
}

/// How a run was billed, if the harness said.
pub fn billing_of_run(c: &Connection, message_id: i64) -> Option<String> {
    c.query_row("SELECT billing FROM run_billing WHERE message_id = ?", [message_id], |r| r.get(0)).ok()
}

/// One window of a reading, or None when it was not reported in a shape we understand.
pub(super) fn window(info: &Value, key: &str) -> Option<Value> {
    let w = info["unifiedWindows"].get(key).filter(|w| w.is_object())?;
    let used = w["utilization"].as_f64().filter(|u| u.is_finite() && *u >= 0.0 && *u <= 10.0)?;
    Some(json!({ "used": (used * 1000.0).round() / 1000.0, "resetsAt": secs_to_ms(&w["resetsAt"]), "status": w["status"].as_str() }))
}

/// One sign-in's reading for the web app.
pub fn reading_json(account: &str, harness: &str, billing: &str, info: &str, read_at: i64) -> Value {
    let info: Value = serde_json::from_str(info).unwrap_or(Value::Null);
    let windows: Vec<Value> = WINDOWS
        .iter()
        .map(|(k, label)| match window(&info, k) {
            Some(mut w) => {
                w["key"] = json!(k);
                w["label"] = json!(label);
                w
            }
            None => json!({ "key": k, "label": label, "used": null, "resetsAt": null, "status": null }),
        })
        .collect();
    json!({
        "account": account, "harness": harness, "billing": billing, "readAt": read_at,
        "status": info["status"].as_str(), "planType": info["planType"].as_str(), "refused": refused(&info), "resetsAt": secs_to_ms(&info["resetsAt"]), "windows": windows,
    })
}

/// `GET /api/limits`: every sign-in's last reading, and how each Bot's last run was billed.
async fn limits_api(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    Ok(Json(limits(&app)))
}

pub fn limits(app: &App) -> Value {
    let (accounts, mut bots): (Vec<Value>, HashMap<String, String>) = app.db.with(|c| {
        let accounts = c
            .prepare("SELECT account, harness, billing, info, read_at FROM account_limits ORDER BY account")
            .and_then(|mut s| {
                s.query_map([], |r| Ok(reading_json(&r.get::<_, String>(0)?, &r.get::<_, String>(1)?, &r.get::<_, String>(2)?, &r.get::<_, String>(3)?, r.get(4)?))).map(|m| m.flatten().collect())
            })
            .unwrap_or_default();
        let bots = c
            .prepare("SELECT bot_id, billing FROM run_billing r WHERE at = (SELECT MAX(at) FROM run_billing x WHERE x.bot_id = r.bot_id)")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map(|m| m.flatten().collect()))
            .unwrap_or_default();
        (accounts, bots)
    });
    // A Bot with no run seen yet: its AI provider says how it will be billed (Pi: unknown).
    for b in app.db.bots() {
        if bots.contains_key(&b.id) {
            continue;
        }
        if let Some(p) = crate::providers::of(b.provider.as_deref(), &b.harness).filter(|p| p.harness != "pi") {
            bots.insert(b.id.clone(), if p.uses_key() { "api" } else { "subscription" }.into());
        }
    }
    json!({ "accounts": accounts, "bots": bots, "checks": super::plan_poll::checks(app), "now": now() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Claude Code 2.1.326 sent it on an account sign-in.
    const LIVE: &str = r#"{"status":"allowed","resetsAt":1794910200,"rateLimitType":"five_hour","overageStatus":"rejected","isUsingOverage":false,"unifiedWindows":{"five_hour":{"utilization":0.33,"resetsAt":1794910200,"status":"allowed"},"seven_day":{"utilization":0.7,"resetsAt":1794985200,"status":"allowed"}}}"#;
    /// NOT SEEN LIVE: a refused run, written by hand from the allowed shape.
    const REFUSED_FIXTURE: &str = r#"{"status":"rejected","resetsAt":1794910200,"rateLimitType":"five_hour","unifiedWindows":{"five_hour":{"utilization":1.0,"resetsAt":1794910200,"status":"rejected"}}}"#;

    #[test]
    fn a_reading_is_what_the_harness_said_and_nothing_more() {
        let r = reading_json("claude:subscription", "claude", "subscription", LIVE, 5);
        assert_eq!(r["windows"][0], json!({ "key": "five_hour", "label": "5 hours", "used": 0.33, "resetsAt": 1794910200000_i64, "status": "allowed" }));
        assert_eq!((r["windows"][1]["used"].as_f64(), r["readAt"].as_i64(), r["refused"].as_bool()), (Some(0.7), Some(5), Some(false)));
        // A window that is missing or odd is not reported: null, never a guess.
        let r = reading_json("a", "claude", "subscription", REFUSED_FIXTURE, 5);
        assert_eq!((r["refused"].as_bool(), r["windows"][1]["used"].clone()), (Some(true), Value::Null));
        let odd = r#"{"unifiedWindows":{"five_hour":{"utilization":"lots"},"seven_day":[]}}"#;
        let r = reading_json("a", "claude", "subscription", odd, 5);
        assert!(r["windows"].as_array().unwrap().iter().all(|w| w["used"].is_null()));
        assert!(reading_json("a", "claude", "subscription", "not json", 5)["windows"][0]["used"].is_null());
    }

    /// Install thread, Nov 17: Bots on anthropic-api showed "subscription". Claude Code behind botd's /api/llm forwarding reports
    /// apiKeySource "none", like a sign-in; the Bot's key provider decides instead, and its limits go to the API account.
    #[tokio::test]
    async fn a_key_provider_is_billed_as_api_even_when_the_harness_says_none() {
        use crate::runner::Config;
        let dir = std::env::temp_dir().join(format!("limits-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = crate::db::Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config {
                data_dir: dir.join("data"),
                workspace: dir.clone(),
                user_name: "Tester".into(),
                bin_dir: dir.clone(),
                api_url: "http://127.0.0.1:1".into(),
                bot_token: "t".repeat(24),
                run_timeout: std::time::Duration::from_secs(5),
                default_harness: "claude".into(),
            },
            None,
        );
        let keyed = app.db.create_bot_on("Keyed", "#fff", "visor", "claude", Some("anthropic-api"), None, false);
        let signed = app.db.create_bot_on("Signed", "#fff", "visor", "claude", Some("claude-sub"), None, false);
        for b in [&keyed, &signed] {
            let m = app.db.add_message(&b.id, "user", "go", None, false, Some("queued"));
            let _rx = app.fake_run(&b.id, m.id, "user", false);
            F.on_harness_info(&app, &b.id, "claude", "billing", &json!({ "source": "none" }));
            F.on_harness_info(&app, &b.id, "claude", "limits", &serde_json::from_str::<Value>(LIVE).unwrap());
            let billing = app.db.with(|c| billing_of_run(c, m.id));
            assert_eq!(billing.as_deref(), Some(if b.id == keyed.id { "api" } else { "subscription" }), "{}", b.name);
        }
        // The plan meter (claude:subscription) holds only the signed-in Bot's reading; the keyed run went to claude:api.
        let accounts: Vec<String> = app.db.with(|c| c.prepare("SELECT account FROM account_limits ORDER BY account").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect());
        assert_eq!(accounts, vec!["claude:api".to_string(), "claude:subscription".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn billing_kind_from_the_key_source() {
        assert_eq!(billing_of(&json!({ "source": "none" })), "subscription");
        assert_eq!(billing_of(&json!({ "source": "ANTHROPIC_API_KEY" })), "api");
        assert_eq!(secs_to_ms(&json!(1794910200)), Some(1794910200000));
        assert_eq!(secs_to_ms(&json!(-1)), None);
    }
}
