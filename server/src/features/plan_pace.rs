//! Plan pace: from how fast a plan's window has been filling, when it would run out, and one plain heads-up.
//!
//! Every reading of a plan's 5-hour and weekly window is kept for 9 days (`plan_history`). The pace is the
//! change in "used" between the oldest reading of the SAME window (same reset time) within a short look-back
//! and the newest one. It is an estimate, and says so: use is bursty, so a projection is only made when the
//! window is at least 20% used, the look-back spans enough time (10 minutes for the 5-hour window, 6 hours for the week), and the figure is rising.
//!
//! The heads-up goes to the owner through the proactivity door (`proactive::post_nudge`), from the point-person
//! Bot, so the dial, quiet hours, the daily limit and the gap all apply. A Bot whose dial is below "Check in"
//! never starts one; it gets the same projection in its instructions (see `plan_poll`) to say in a reply.
//! At most one heads-up per window per kind: "pace" (the window is projected to run out before it resets) and
//! "85" (85% used). A heads-up refused by the dial is not marked sent, so it can still go out when allowed.
//!
//! Tables: `plan_history` (readings), `plan_alerts` (heads-ups already sent).

use super::{limits, proactive};
use super::{Feature};
use crate::db::now;
use crate::runner::App;
use rusqlite::{params, Connection};
use serde_json::Value;

pub struct F;

const WINDOWS: [&str; 2] = ["five_hour", "seven_day"];
const KEEP_MS: i64 = 9 * 24 * 3_600_000;
/// A reading older than this is not a basis for a projection.
const FRESH_MS: i64 = 15 * 60_000;
/// Within this long of the reset, "will run out first" is not worth saying.
const MARGIN_MS: i64 = 10 * 60_000;
const MIN_USED: f64 = 0.2;
const HIGH: f64 = 0.85;

impl Feature for F {
    fn name(&self) -> &'static str {
        "plan_pace"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS plan_history (account TEXT NOT NULL, win TEXT NOT NULL, at INTEGER NOT NULL, used REAL NOT NULL, resets_at INTEGER NOT NULL DEFAULT 0);
             CREATE INDEX IF NOT EXISTS plan_history_k ON plan_history(account, win, at);
             CREATE TABLE IF NOT EXISTS plan_alerts (account TEXT NOT NULL, win TEXT NOT NULL, bucket INTEGER NOT NULL, kind TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (account, win, bucket, kind));",
        )
        .unwrap();
    }
}

/// The reset hour, so a few seconds of jitter in a reset time stays one window.
fn bucket(resets_ms: i64) -> i64 {
    (resets_ms + 1_800_000) / 3_600_000
}

/// Keeps one reading of each window (called whenever a reading is stored). A reading equal to the last one is not kept again.
pub fn record(app: &App, account: &str, info: &Value, at: i64) {
    for key in WINDOWS {
        let Some(w) = limits::window(info, key) else { continue };
        let Some(used) = w["used"].as_f64() else { continue };
        let resets = w["resetsAt"].as_i64().unwrap_or(0);
        app.db.with(|c| {
            let last: Option<(f64, i64)> = c
                .query_row("SELECT used, resets_at FROM plan_history WHERE account = ?1 AND win = ?2 ORDER BY at DESC LIMIT 1", params![account, key], |r| Ok((r.get(0)?, r.get(1)?)))
                .ok();
            if last.is_some_and(|(u, r)| (u - used).abs() < 1e-9 && r == resets) {
                return;
            }
            c.execute("INSERT INTO plan_history (account, win, at, used, resets_at) VALUES (?, ?, ?, ?, ?)", params![account, key, at, used, resets]).ok();
            c.execute("DELETE FROM plan_history WHERE at < ?", [now() - KEEP_MS]).ok();
        });
    }
}

/// A window's projection: it would be used up at `hit_ms`, before it resets at `resets_ms`.
#[derive(Debug, PartialEq)]
pub struct Pace {
    pub used: f64,
    pub hit_ms: i64,
    pub resets_ms: i64,
}

/// The pure part: the newest reading `(at, used, resets_ms)` and the oldest reading of the same window in the look-back.
pub fn project(key: &str, newest: (i64, f64, i64), oldest: (i64, f64), now_ms: i64) -> Option<Pace> {
    let (at, used, resets) = newest;
    let (base_at, base_used) = oldest;
    let min_span = if key == "five_hour" { 10 * 60_000 } else { 6 * 3_600_000 };
    if resets <= now_ms || used < MIN_USED || used >= 1.0 || now_ms - at > FRESH_MS || at - base_at < min_span {
        return None;
    }
    let rate = (used - base_used) / (at - base_at) as f64; // per ms
    if !(rate.is_finite() && rate > 0.0) {
        return None;
    }
    let hit = at + ((1.0 - used) / rate) as i64;
    (hit < resets - MARGIN_MS).then_some(Pace { used, hit_ms: hit.max(now_ms), resets_ms: resets })
}

/// The projection for one window of one account, from what is stored.
pub fn pace(app: &App, account: &str, key: &str) -> Option<Pace> {
    let (info, read_at): (String, i64) = app.db.with(|c| c.query_row("SELECT info, read_at FROM account_limits WHERE account = ?", [account], |r| Ok((r.get(0)?, r.get(1)?))).ok())?;
    let info: Value = serde_json::from_str(&info).ok()?;
    let w = limits::window(&info, key)?;
    let (used, resets) = (w["used"].as_f64()?, w["resetsAt"].as_i64()?);
    let look = if key == "five_hour" { 90 * 60_000 } else { 24 * 3_600_000 };
    let base: (i64, f64) = app.db.with(|c| {
        c.query_row(
            "SELECT at, used FROM plan_history WHERE account = ?1 AND win = ?2 AND resets_at BETWEEN ?3 AND ?4 AND at >= ?5 ORDER BY at ASC LIMIT 1",
            params![account, key, resets - 120_000, resets + 120_000, now() - look],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .ok()
    })?;
    project(key, (read_at, used, resets), base, now())
}

fn plan_name(harness: &str) -> &'static str {
    if harness == "codex" { "ChatGPT" } else { "Claude" }
}

/// "3:40 PM" today, "Wed 1:00 AM" on another day, in the owner's time zone.
pub fn day_clock(app: &App, ms: i64) -> String {
    let off = super::waiting::tz_offset_secs(&super::settings::get(app, "timezone").unwrap_or_default());
    let tz = chrono::FixedOffset::east_opt(off).unwrap_or(chrono::FixedOffset::east_opt(0).unwrap());
    let t = chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default().with_timezone(&tz);
    let today = chrono::Utc::now().with_timezone(&tz).date_naive();
    if t.date_naive() == today { t.format("%-I:%M %p").to_string() } else { t.format("%a %-I:%M %p").to_string() }
}

/// Plain words for a projection, for a Bot's instructions and the heads-up.
pub fn pace_words(app: &App, key: &str, p: &Pace) -> String {
    let when = |ms: i64| day_clock(app, ms);
    format!(
        "at this pace the {} runs out around {}, before it resets at {} (an estimate)",
        if key == "five_hour" { "5-hour window" } else { "weekly window" },
        when(p.hit_ms),
        when(p.resets_ms)
    )
}

/// One heads-up at most per call: the point-person Bot tells the owner, through the proactivity door.
pub fn heads_up(app: &App) {
    let Some(bot) = app.db.bots().into_iter().find(|b| b.primary) else { return };
    let accounts: Vec<(String, String, String, i64)> = app.db.with(|c| {
        c.prepare("SELECT account, harness, info, read_at FROM account_limits WHERE billing = 'subscription'")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|m| m.flatten().collect()))
            .unwrap_or_default()
    });
    for (account, harness, info, read_at) in accounts {
        let Ok(info) = serde_json::from_str::<Value>(&info) else { continue };
        if now() - read_at > FRESH_MS {
            continue;
        }
        for key in WINDOWS {
            let Some(w) = limits::window(&info, key) else { continue };
            let (Some(used), Some(resets)) = (w["used"].as_f64(), w["resetsAt"].as_i64()) else { continue };
            if resets <= now() || used >= 1.0 {
                continue;
            }
            let name = plan_name(&harness);
            let window = if key == "five_hour" { "5-hour" } else { "weekly" };
            let b = bucket(resets);
            let when = |ms: i64| day_clock(app, ms);
            let mut want: Vec<(&str, String, String)> = Vec::new();
            if used >= HIGH {
                want.push(("85", format!("Your {name} {window} limit is {}% used. It resets at {}. I'll do the most important work first.", (used * 100.0).round(), when(resets)), "This is the figure your plan last reported.".into()));
            }
            if let Some(p) = pace(app, &account, key)
                && (key == "five_hour" || p.hit_ms - now() < 48 * 3_600_000)
            {
                want.push(("pace", format!("At this pace your {name} {window} limit runs out around {}, before it resets at {}. I'll do the most important work first.", when(p.hit_ms), when(p.resets_ms)), "An estimate from how fast it has been filling. It can change if the pace does.".into()));
            }
            for (kind, text, why) in want {
                let sent: bool = app.db.with(|c| c.query_row("SELECT 1 FROM plan_alerts WHERE account = ?1 AND win = ?2 AND bucket = ?3 AND kind = ?4", params![account, key, b, kind], |_| Ok(true)).unwrap_or(false));
                if sent {
                    continue;
                }
                if proactive::post_nudge(app, &bot, &text, &why, false, true).is_ok() {
                    app.db.with(|c| c.execute("INSERT OR IGNORE INTO plan_alerts (account, win, bucket, kind, at) VALUES (?, ?, ?, ?, ?)", params![account, key, b, kind, now()]).ok());
                    return; // one at a time: the next one waits for the next check
                }
                return; // the dial, quiet hours or the daily limit said not now: try again at the next check
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: i64 = 3_600_000;

    #[test]
    fn a_rising_window_is_projected_to_run_out_before_its_reset() {
        // 30% to 60% in 30 minutes: 60% per hour, 40% left, so 40 minutes more.
        let now_ms = 100 * H;
        let p = project("five_hour", (now_ms, 0.6, now_ms + 3 * H), (now_ms - H / 2, 0.3), now_ms).unwrap();
        assert_eq!((p.hit_ms - now_ms, p.resets_ms - now_ms), (40 * 60_000, 3 * H));
    }

    #[test]
    fn no_projection_when_it_would_not_run_out_or_there_is_too_little_to_go_on() {
        let n = 100 * H;
        // Slow: 10% an hour, 40% left, 4 hours; it resets in 3.
        assert!(project("five_hour", (n, 0.6, n + 3 * H), (n - H, 0.5), n).is_none());
        // Flat or falling.
        assert!(project("five_hour", (n, 0.6, n + 3 * H), (n - H, 0.6), n).is_none());
        // Under 20% used, or a span under 10 minutes, or an old reading, or an already reset window.
        assert!(project("five_hour", (n, 0.1, n + 3 * H), (n - H, 0.0), n).is_none());
        assert!(project("five_hour", (n, 0.6, n + 3 * H), (n - 5 * 60_000, 0.3), n).is_none());
        assert!(project("five_hour", (n - H, 0.6, n + 3 * H), (n - 2 * H, 0.3), n).is_none());
        assert!(project("five_hour", (n, 0.6, n - 1), (n - H, 0.3), n).is_none());
        // Used up already: the limit card says so, not a projection.
        assert!(project("five_hour", (n, 1.0, n + 3 * H), (n - H, 0.5), n).is_none());
        // The weekly window needs six hours of history.
        assert!(project("seven_day", (n, 0.6, n + 48 * H), (n - 30 * 60_000, 0.3), n).is_none());
        assert!(project("seven_day", (n, 0.6, n + 48 * H), (n - 2 * H, 0.3), n).is_none());
        assert!(project("seven_day", (n, 0.6, n + 48 * H), (n - 7 * H, 0.3), n).is_some());
    }

    #[test]
    fn a_reset_hour_is_one_window_despite_jitter() {
        assert_eq!(bucket(1_795_500_000_000 + 40_000), bucket(1_795_500_000_000 - 40_000));
        assert_ne!(bucket(1_795_500_000_000), bucket(1_795_500_000_000 + 4 * H));
    }
}
