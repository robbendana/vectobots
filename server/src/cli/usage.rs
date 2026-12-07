//! `botctl` commands for the usage module. See megabots-master-spec.md, Part 2.

use super::Api;
use serde_json::Value;

/// Lines for `botctl help`, like: "  botctl usage ...   What it does".
pub const HELP: &str = "  botctl usage    This month's spend against the monthly limit, per Bot";

pub fn run(_bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    if args.first() != Some(&"usage") {
        return None;
    }
    Some(api("GET", "/api/usage", None).map(|body| format(&serde_json::from_str(&body).unwrap_or_default())))
}

fn money(x: f64) -> String {
    format!("${x:.2}")
}

fn format(v: &Value) -> String {
    let spent = v["spentUsd"].as_f64().unwrap_or(0.0);
    let limit = v["limitUsd"].as_f64().unwrap_or(0.0);
    let mut out = format!("{}: {} of {} ({:.0}%)\n", v["month"].as_str().unwrap_or("This month"), money(spent), money(limit), v["percent"].as_f64().unwrap_or(0.0));
    if let Some(p) = v["planTokens"].as_i64().filter(|p| *p > 0) {
        out.push_str(&format!("{p} tokens covered by plan (no cost reported)\n"));
    }
    for b in v["bots"].as_array().into_iter().flatten().filter(|b| b["tasks"].as_i64().unwrap_or(0) > 0) {
        out.push_str(&format!("  {}: {} tasks, {}\n", b["name"].as_str().unwrap_or("Bot"), b["tasks"], money(b["costUsd"].as_f64().unwrap_or(0.0))));
    }
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn formats_summary() {
        let v = serde_json::json!({"month":"2026-11","spentUsd":12.5,"limitUsd":180.0,"percent":6.94,"planTokens":0,
            "bots":[{"name":"Anchor","tasks":3,"costUsd":12.5},{"name":"Idle","tasks":0,"costUsd":0.0}]});
        let s = super::format(&v);
        assert!(s.starts_with("2026-11: $12.50 of $180.00 (7%)"));
        assert!(s.contains("Anchor: 3 tasks, $12.50") && !s.contains("Idle"));
    }
}
