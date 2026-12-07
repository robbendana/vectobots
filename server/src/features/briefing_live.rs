//! Live calendar events & inbox signal enrichment for R7.2 Morning Executive Briefing.

use crate::runner::App;
use serde_json::{json, Value};
use std::time::Duration;

fn clean_title(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(64)
        .collect()
}

fn extract_titles(raw: &str, key: &str, title_field: &str) -> Vec<String> {
    let body = raw.split_once("\n\n").map(|(_, j)| j).unwrap_or(raw);
    let Ok(v) = serde_json::from_str::<Value>(body) else { return Vec::new() };
    v[key]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item[title_field].as_str())
        .map(clean_title)
        .filter(|s| !s.is_empty())
        .take(3)
        .collect()
}

/// Fetches upcoming calendar events & unread inbox subjects from connected built-in Outlook plugins within 1.2s.
pub(super) async fn fetch_connected_calendar_mail(app: &App) -> (Vec<String>, Vec<String>) {
    let Some(bot) = app.db.bots().into_iter().next() else { return (Vec::new(), Vec::new()); };
    let plugins = app.plugins.view()["plugins"].as_array().cloned().unwrap_or_default();
    let outlook_id = plugins
        .iter()
        .find(|p| {
            p["id"].as_str().is_some_and(|i| i == "outlook" || i.starts_with("outlook-"))
                && p["connected"] == json!(true)
        })
        .and_then(|p| p["id"].as_str().map(str::to_string));
    let Some(pid) = outlook_id else { return (Vec::new(), Vec::new()); };

    let fut = async {
        let ev_raw = crate::builtin::outlook::call(app, &bot, &pid, "list_events", &json!({ "limit": 3 })).await.ok();
        let ml_raw = crate::builtin::outlook::call(app, &bot, &pid, "search_mail", &json!({ "unread_only": true, "limit": 3 })).await.ok();
        let events = ev_raw.as_deref().map(|s| extract_titles(s, "events", "subject")).unwrap_or_default();
        let mails = ml_raw.as_deref().map(|s| extract_titles(s, "emails", "subject")).unwrap_or_default();
        (events, mails)
    };
    tokio::time::timeout(Duration::from_millis(1200), fut).await.unwrap_or_default()
}
