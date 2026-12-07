//! Routines scheduler. Standard 5-field cron: minute hour day-of-month month day-of-week.
//! Supports *, numbers, lists (1,2), ranges (1-5), and steps (*/15, 1-10/2).
//! Uses the server's local time zone (set the TZ environment variable), for the schedule
//! and for quiet hours.

use crate::runner::App;
use chrono::{DateTime, Datelike, Duration, Local, NaiveDateTime, TimeZone, Timelike};
use std::sync::Arc;

const RANGES: [(u32, u32); 5] = [(0, 59), (0, 23), (1, 31), (1, 12), (0, 7)];

/// `@never`: a routine with no schedule, run only by its event triggers or "Run now".
pub const NEVER: &str = "@never";

pub fn parse(expr: &str) -> Result<[Vec<bool>; 5], String> {
    if expr.trim() == NEVER {
        return Ok(RANGES.map(|(_, hi)| vec![false; hi as usize + 1]));
    }
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return Err("Cron needs 5 fields: minute hour day month weekday".into());
    }
    let mut out: [Vec<bool>; 5] = Default::default();
    for (i, f) in fields.iter().enumerate() {
        let (lo, hi) = RANGES[i];
        let mut set = vec![false; hi as usize + 1];
        for part in f.split(',') {
            let bad = || format!("Bad cron field \"{f}\"");
            let (range, step) = match part.split_once('/') {
                Some((r, s)) => (r, s.parse::<u32>().map_err(|_| bad())?),
                None => (part, 1),
            };
            let (start, end) = if range == "*" {
                (lo, hi)
            } else if let Some((a, b)) = range.split_once('-') {
                (a.parse().map_err(|_| bad())?, b.parse().map_err(|_| bad())?)
            } else {
                let v: u32 = range.parse().map_err(|_| bad())?;
                (v, if part.contains('/') { hi } else { v })
            };
            if start < lo || end > hi || start > end || step == 0 {
                return Err(format!("Cron value out of range in \"{f}\""));
            }
            for v in (start..=end).step_by(step as usize) {
                set[if i == 4 && v == 7 { 0 } else { v as usize }] = true;
            }
        }
        out[i] = set;
    }
    Ok(out)
}

pub fn matches(expr: &str, t: &DateTime<Local>) -> bool {
    matches_naive(expr, &t.naive_local())
}

/// Whether the wall-clock time `t` matches the schedule (seconds are ignored).
pub fn matches_naive(expr: &str, t: &NaiveDateTime) -> bool {
    if expr.trim() == NEVER {
        return false;
    }
    let Ok(sets) = parse(expr) else { return false };
    let f: Vec<&str> = expr.split_whitespace().collect();
    sets[0][t.minute() as usize] && sets[1][t.hour() as usize] && day_ok(&sets, &f, t)
}

fn day_ok(sets: &[Vec<bool>; 5], f: &[&str], t: &NaiveDateTime) -> bool {
    let [_, _, dom, mon, dow] = sets;
    let (d, w) = (dom[t.day() as usize], dow[t.weekday().num_days_from_sunday() as usize]);
    // Classic cron: if both day fields are restricted, either one may match.
    let day = if f[2] == "*" || f[4] == "*" { d && w } else { d || w };
    mon[t.month() as usize] && day
}

/// The first time strictly after `from` that the schedule matches, as wall-clock time.
/// None for `@never`, a bad expression, or a schedule that never comes (e.g. 31 February).
pub fn next_after_naive(expr: &str, from: &NaiveDateTime) -> Option<NaiveDateTime> {
    if expr.trim() == NEVER {
        return None;
    }
    let sets = parse(expr).ok()?;
    let f: Vec<&str> = expr.split_whitespace().collect();
    let start = from.date().and_hms_opt(from.hour(), from.minute(), 0)? + Duration::minutes(1);
    let mut day = start.date();
    // Look up to 8 years ahead so "29 February" schedules still resolve.
    for _ in 0..(366 * 8) {
        let midnight = day.and_hms_opt(0, 0, 0)?;
        if day_ok(&sets, &f, &midnight) {
            for h in 0..24u32 {
                if !sets[1][h as usize] {
                    continue;
                }
                for m in 0..60u32 {
                    if !sets[0][m as usize] {
                        continue;
                    }
                    let t = day.and_hms_opt(h, m, 0)?;
                    if t >= start {
                        return Some(t);
                    }
                }
            }
        }
        day = day.succ_opt()?;
    }
    None
}

/// The next run in the server's local time zone.
pub fn next_run(expr: &str, after: &DateTime<Local>) -> Option<DateTime<Local>> {
    let mut from = after.naive_local();
    // A matching time can fall into a daylight saving gap; try the one after it.
    for _ in 0..4 {
        let n = next_after_naive(expr, &from)?;
        if let Some(t) = Local.from_local_datetime(&n).earliest() {
            return Some(t);
        }
        from = n;
    }
    None
}

fn values(set: &[bool], max: usize) -> Vec<u32> {
    (0..=max).filter(|&i| set[i]).map(|i| i as u32).collect()
}

fn clock(h: u32, m: u32) -> String {
    let ampm = if h < 12 { "AM" } else { "PM" };
    let h12 = match h % 12 {
        0 => 12,
        x => x,
    };
    format!("{h12}:{m:02} {ampm}")
}

fn join_and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn ordinal(n: u32) -> String {
    let suffix = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

const DAYS: [&str; 7] = ["Sundays", "Mondays", "Tuesdays", "Wednesdays", "Thursdays", "Fridays", "Saturdays"];
const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// A cron expression in plain words: "Weekdays at 8:00 AM", "Every 2 hours".
/// Anything unusual falls back to "Custom schedule (<expr>)".
pub fn describe(expr: &str) -> String {
    let expr = expr.trim();
    if expr == NEVER {
        return "Only when triggered".into();
    }
    let custom = || format!("Custom schedule ({expr})");
    let Ok(sets) = parse(expr) else { return custom() };
    let f: Vec<&str> = expr.split_whitespace().collect();
    let mins = values(&sets[0], 59);
    let hours = values(&sets[1], 23);
    let doms: Vec<u32> = values(&sets[2], 31).into_iter().filter(|&d| d >= 1).collect();
    let months: Vec<u32> = values(&sets[3], 12).into_iter().filter(|&d| d >= 1).collect();
    let dows = values(&sets[4], 6);
    let (all_dom, all_mon, all_dow) = (doms.len() == 31, months.len() == 12, dows.len() == 7);
    let all_hours = hours.len() == 24;
    let step = |s: &str| s.strip_prefix("*/").and_then(|n| n.parse::<u32>().ok()).filter(|&n| n > 1);

    // Frequent schedules, only when the days are unrestricted.
    if all_dom && all_mon && all_dow {
        if f[0] == "*" && all_hours {
            return "Every minute".into();
        }
        if let (Some(n), true) = (step(f[0]), all_hours) {
            return format!("Every {n} minutes");
        }
        if mins.len() == 1 && all_hours {
            return if mins[0] == 0 { "Every hour".into() } else { format!("Every hour at {} minutes past", mins[0]) };
        }
        if let (Some(n), 1) = (step(f[1]), mins.len()) {
            return if mins[0] == 0 { format!("Every {n} hours") } else { format!("Every {n} hours at {} minutes past", mins[0]) };
        }
    }

    // A few fixed times per day.
    if mins.len() != 1 || all_hours || hours.is_empty() || hours.len() > 4 {
        return custom();
    }
    let times: Vec<String> = hours.iter().map(|&h| clock(h, mins[0])).collect();
    let at = format!("at {}", join_and(&times));
    let in_months = if all_mon {
        String::new()
    } else {
        format!(" in {}", join_and(&months.iter().map(|&m| MONTHS[m as usize - 1].to_string()).collect::<Vec<_>>()))
    };
    let day = match (all_dom, all_dow) {
        (true, true) => "Every day".to_string(),
        (true, false) => match dows.as_slice() {
            [1, 2, 3, 4, 5] => "Weekdays".into(),
            [0, 6] => "Weekends".into(),
            list => join_and(&list.iter().map(|&d| DAYS[d as usize].to_string()).collect::<Vec<_>>()),
        },
        (false, true) => {
            if doms.len() > 6 {
                return custom();
            }
            format!("On the {} of the month", join_and(&doms.iter().map(|&d| ordinal(d)).collect::<Vec<_>>()))
        }
        (false, false) => return custom(),
    };
    format!("{day}{in_months} {at}")
}

/// Fires a routine now, exactly as the schedule does: posts the routine message in the Bot's
/// chat, records the run in the history, and queues it. `manual` is true for "Run now".
pub fn fire(app: &Arc<App>, r: &crate::db::Routine, manual: bool) -> crate::db::Message {
    app.db.routine_ran(&r.id, Local::now().timestamp_millis());
    let text = format!("{}: {}", r.name, r.instruction);
    let mut msg = app.db.add_message_plain(&r.bot_id, "routine", &r.name, &text, None, Some("queued"));
    let hidden = crate::features::hides_routine(app, r);
    if hidden {
        app.db.set_hidden(msg.id);
        msg.hidden = true;
    }
    crate::features::routines::record_start(app, r, msg.id, manual);
    if !hidden {
        app.push_message(&msg);
    }
    app.enqueue(msg.clone());
    msg
}

/// Checks every 15 seconds; each routine fires at most once per matching minute.
pub fn start(app: Arc<App>) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(15));
        loop {
            tick.tick().await;
            fire_due(&app, &Local::now());
        }
    });
}

/// Fires every routine whose schedule matches this minute. Returns how many fired.
/// Work while away is Pro: on Free the schedule sleeps (nothing is changed or deleted) and resumes as it was.
pub fn fire_due(app: &Arc<App>, now: &DateTime<Local>) -> usize {
    // Deleted Bots kept for 30 days: erase the ones past it (checked once an hour).
    if now.timestamp() / 60 % 60 == 0 {
        crate::features::bot_life::purge(app, crate::db::now());
    }
    if !crate::features::membership::is_pro(app) {
        return 0;
    }
    let minute = now.timestamp() / 60;
    let mut n = 0;
    for r in app.db.routines(None) {
        // An archived (hidden) Bot does no scheduled work.
        if app.db.bot(&r.bot_id).is_some_and(|b| b.hidden) {
            continue;
        }
        if !r.enabled || r.last_run_at.is_some_and(|t| t / 60_000 == minute) || !matches(&r.cron, now) {
            continue;
        }
        fire(app, &r, false);
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn at(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d).unwrap().and_hms_opt(h, mi, 0).unwrap()
    }

    #[test]
    fn cron() {
        let t = Local.with_ymd_and_hms(2026, 11, 16, 7, 30, 0).unwrap(); // a Monday
        assert!(matches("30 7 * * *", &t));
        assert!(matches("*/15 * * * *", &t));
        assert!(matches("30 7 * * 1-5", &t));
        assert!(!matches("30 7 * * 0,6", &t));
        assert!(matches("30 7 1 * 1", &t)); // day-of-month OR weekday
        assert!(!matches("0 8 * * *", &t));
        assert!(parse("61 * * * *").is_err());
        assert!(parse("* * *").is_err());
        assert!(parse("@never").is_ok());
        assert!(!matches("@never", &t));
    }

    #[test]
    fn describes_in_plain_words() {
        assert_eq!(describe("@never"), "Only when triggered");
        assert_eq!(describe("0 8 * * 1-5"), "Weekdays at 8:00 AM");
        assert_eq!(describe("0 8 * * *"), "Every day at 8:00 AM");
        assert_eq!(describe("0 17 * * 5"), "Fridays at 5:00 PM");
        assert_eq!(describe("30 7 * * 0,6"), "Weekends at 7:30 AM");
        assert_eq!(describe("0 9 * * 1,3,5"), "Mondays, Wednesdays and Fridays at 9:00 AM");
        assert_eq!(describe("0 9,17 * * *"), "Every day at 9:00 AM and 5:00 PM");
        assert_eq!(describe("0 0 * * *"), "Every day at 12:00 AM");
        assert_eq!(describe("0 12 * * *"), "Every day at 12:00 PM");
        assert_eq!(describe("* * * * *"), "Every minute");
        assert_eq!(describe("*/15 * * * *"), "Every 15 minutes");
        assert_eq!(describe("0 * * * *"), "Every hour");
        assert_eq!(describe("0 */2 * * *"), "Every 2 hours");
        assert_eq!(describe("15 */6 * * *"), "Every 6 hours at 15 minutes past");
        assert_eq!(describe("0 9 1 * *"), "On the 1st of the month at 9:00 AM");
        assert_eq!(describe("0 9 1,15 * *"), "On the 1st and 15th of the month at 9:00 AM");
        assert_eq!(describe("0 9 22 * *"), "On the 22nd of the month at 9:00 AM");
        assert_eq!(describe("0 9 * 1,7 *"), "Every day in January and July at 9:00 AM");
        assert_eq!(describe("0 9 1 * 1"), "Custom schedule (0 9 1 * 1)");
        assert_eq!(describe("nonsense"), "Custom schedule (nonsense)");
    }

    #[test]
    fn next_run_calculator() {
        let mon = at(2026, 11, 16, 7, 30); // a Monday
        assert_eq!(next_after_naive("0 8 * * *", &mon), Some(at(2026, 11, 16, 8, 0)));
        assert_eq!(next_after_naive("30 7 * * *", &mon), Some(at(2026, 11, 17, 7, 30))); // strictly after
        assert_eq!(next_after_naive("*/15 * * * *", &mon), Some(at(2026, 11, 16, 7, 45)));
        assert_eq!(next_after_naive("0 8 * * 1-5", &at(2026, 11, 20, 9, 0)), Some(at(2026, 11, 23, 8, 0))); // Friday -> Monday
        assert_eq!(next_after_naive("0 17 * * 5", &mon), Some(at(2026, 11, 20, 17, 0)));
        assert_eq!(next_after_naive("0 9 1 * *", &mon), Some(at(2026, 12, 1, 9, 0)));
        assert_eq!(next_after_naive("0 0 1 1 *", &mon), Some(at(2027, 1, 1, 0, 0)));
        assert_eq!(next_after_naive("0 0 29 2 *", &mon), Some(at(2028, 2, 29, 0, 0))); // leap day
        assert_eq!(next_after_naive("0 0 31 2 *", &mon), None); // never
        assert_eq!(next_after_naive("@never", &mon), None);
        assert_eq!(next_after_naive("bad", &mon), None);
        let late = NaiveDate::from_ymd_opt(2026, 11, 16).unwrap().and_hms_opt(23, 59, 45).unwrap();
        assert_eq!(next_after_naive("0 0 * * *", &late), Some(at(2026, 11, 17, 0, 0))); // seconds ignored
    }

    #[test]
    fn next_run_agrees_with_matches() {
        let from = at(2026, 3, 1, 0, 0);
        for expr in ["*/7 * * * *", "5 4 * * 2", "0 9 15 * 1"] {
            let n = next_after_naive(expr, &from).unwrap();
            assert!(matches_naive(expr, &n), "{expr}");
        }
    }
}

#[cfg(all(test, feature = "saas"))]
#[path = "features/limits/cron.rs"]
mod limits_tests;
