//! Freeze reports: when the page stops answering, its own recorder (web/features/freeze.js) sends what it was doing.
//! Each report is kept here (the latest 200) so Settings > Computer > App freezes can show them without a shell on the server.
//!
//! Table: `page_stalls`.

use super::{user_only, AppState, Caller, Feature};
use crate::db::now;
use crate::runner::App;
use crate::ApiError;
use axum::routing::get;
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};

pub struct F;

const KEEP: i64 = 200;

impl Feature for F {
    fn name(&self) -> &'static str {
        "stalls"
    }

    fn migrate(&self, c: &Connection) {
        c.execute_batch(
            "CREATE TABLE IF NOT EXISTS page_stalls (
              id INTEGER PRIMARY KEY AUTOINCREMENT,
              at INTEGER NOT NULL,
              ended INTEGER NOT NULL DEFAULT 0,
              ms INTEGER NOT NULL DEFAULT 0,
              open_calls TEXT NOT NULL DEFAULT '',
              user_marks TEXT NOT NULL DEFAULT '',
              slow TEXT NOT NULL DEFAULT '',
              last_marks TEXT NOT NULL DEFAULT '',
              page TEXT NOT NULL DEFAULT ''
            );",
        )
        .unwrap();
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/stalls", get(list_api).delete(clear_api))
    }
}

/// One field of a report as plain text (a list is joined), cut to `max` characters, never with line breaks.
fn field(v: &Value, key: &str, max: usize) -> String {
    let Some(x) = v.get(key).filter(|x| !x.is_null()) else { return String::new() };
    let text = match x {
        Value::Array(a) => a.iter().map(|i| i.as_str().map(String::from).unwrap_or_else(|| i.to_string())).collect::<Vec<_>>().join(" | "),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    text.replace(['\n', '\r'], " ").chars().take(max).collect()
}

/// Keeps one report from the page. A flood is cut: at most the latest 200 stay.
pub fn save(app: &App, v: &Value) {
    let (ended, ms) = match (v.get("stalledMs").and_then(Value::as_i64), v.get("endedAfterMs").and_then(Value::as_i64)) {
        (Some(m), _) => (0, m),
        (None, Some(m)) => (1, m),
        _ => (0, 0),
    };
    let last = if v.get("lastMarks").is_some() { field(v, "lastMarks", 5000) } else { field(v, "marks", 5000) };
    app.db.with(|c| {
        c.execute(
            "INSERT INTO page_stalls (at, ended, ms, open_calls, user_marks, slow, last_marks, page) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![now(), ended, ms, field(v, "openCalls", 6000), field(v, "userMarks", 2000), field(v, "slow", 2500), last, field(v, "page", 200)],
        )
        .ok();
        c.execute("DELETE FROM page_stalls WHERE id <= (SELECT MAX(id) FROM page_stalls) - ?", [KEEP]).ok();
    });
}

async fn list_api(axum::extract::State(app): axum::extract::State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let rows: Vec<Value> = app.db.with(|c| {
        let Ok(mut st) = c.prepare("SELECT id, at, ended, ms, open_calls, user_marks, slow, last_marks, page FROM page_stalls ORDER BY id DESC LIMIT 100") else { return vec![] };
        st.query_map([], |r| {
            Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "ended": r.get::<_, i64>(2)? == 1, "ms": r.get::<_, i64>(3)?,
                "openCalls": r.get::<_, String>(4)?, "userMarks": r.get::<_, String>(5)?, "slow": r.get::<_, String>(6)?, "lastMarks": r.get::<_, String>(7)?, "page": r.get::<_, String>(8)? }))
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    });
    Ok(Json(json!({ "stalls": rows })))
}

async fn clear_api(axum::extract::State(app): axum::extract::State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    app.db.with(|c| c.execute("DELETE FROM page_stalls", []).ok());
    Ok(Json(json!({ "ok": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_reads_back_and_only_the_latest_are_kept() {
        let c = Connection::open_in_memory().unwrap();
        F.migrate(&c);
        let ins = |n: i64| c.execute("INSERT INTO page_stalls (at, ms) VALUES (?, ?)", params![n, n]).unwrap();
        for i in 0..250 {
            ins(i);
        }
        c.execute("DELETE FROM page_stalls WHERE id <= (SELECT MAX(id) FROM page_stalls) - ?", [KEEP]).unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM page_stalls", [], |r| r.get(0)).unwrap();
        assert_eq!(n, KEEP);
        assert_eq!(field(&json!({ "openCalls": ["a", "b"] }), "openCalls", 100), "a | b");
        assert_eq!(field(&json!({ "x": "line\nbreak" }), "x", 100), "line break");
    }
}
