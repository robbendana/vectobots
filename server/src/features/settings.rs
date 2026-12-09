//! Settings: a small key/value store every module can read (`get`) and the user can change
//! through `PUT /api/settings`. Values are short strings. Never store secrets here.
//! Built by the foundation (WP0). WP9 builds the pages on top.

use super::{user_only, AppState, Caller, Feature};
use crate::runner::App;
use axum::extract::State;
use axum::routing;
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Map, Value};

pub struct F;

/// Defaults for keys modules rely on. A stored value overrides them.
pub const DEFAULTS: &[(&str, &str)] = &[
    ("timezone", "America/Mexico_City"),
    ("quiet_start", "22:00"),
    ("quiet_end", "07:30"),
    ("monthly_limit_usd", "200"),
];

impl Feature for F {
    fn name(&self) -> &'static str {
        "settings"
    }
    fn migrate(&self, c: &Connection) {
        c.execute_batch("CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER NOT NULL);").unwrap();
        // The moment this build first started: comment pins saved before it are a share of the frame, later ones a share of the page (the web app reads this). Added once, never changed.
        c.execute("INSERT OR IGNORE INTO settings (key, value, updated_at) VALUES ('page_pins_from', ?1, ?1)", [crate::db::now()]).ok();
        // Auto mode (decision 2A): one monthly hard stop (200 since Rob corrected it, see ceiling_2b). The old 180 default and 190 are raised once; a value the owner set to anything else stays.
        if c.query_row("SELECT 1 FROM settings WHERE key = 'ceiling_2b'", [], |_| Ok(())).optional().ok().flatten().is_none() {
            // Rob, Nov 27 11:17 AM: the monthly limit is $200 (not $500).
            c.execute("UPDATE settings SET value = '200' WHERE key = 'monthly_limit_usd' AND value IN ('180', '190', '500')", []).ok();
            c.execute("INSERT OR IGNORE INTO settings (key, value, updated_at) VALUES ('ceiling_2b', '1', ?1)", [crate::db::now()]).ok();
        }
        if c.query_row("SELECT 1 FROM settings WHERE key = 'ceiling_2a'", [], |_| Ok(())).optional().ok().flatten().is_none() {
            c.execute("UPDATE settings SET value = '500' WHERE key = 'monthly_limit_usd' AND value IN ('180', '190')", []).ok();
            c.execute("INSERT OR IGNORE INTO settings (key, value, updated_at) VALUES ('ceiling_2a', '1', ?1)", [crate::db::now()]).ok();
        }
    }
    fn routes(&self) -> Router<AppState> {
        Router::new().route("/settings", routing::get(list).put(put))
    }
}

fn valid_key(k: &str) -> bool {
    !k.is_empty() && k.len() <= 40 && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// A setting, or its default, or None.
pub fn get(app: &App, key: &str) -> Option<String> {
    let v = app.db.with(|c| c.query_row("SELECT value FROM settings WHERE key = ?", [key], |r| r.get::<_, String>(0)).optional().ok().flatten());
    v.or_else(|| DEFAULTS.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string()))
}

/// Auto mode: the one way the app runs for its owner. Bots do the work without asking; only the five things Rob named
/// still ask (spending, sending as him, one-time codes, acting in financial apps, permanent deletes of his real things).
/// On unless the `auto_mode` setting is "0" (no screen shows it). A test app starts with it off so the old approval
/// tests keep their meaning; a test that checks auto mode turns it on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionMode {
    Guarded,
    Balanced,
    FullAuto,
}

impl PermissionMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "guarded" | "strict" | "0" => Some(Self::Guarded),
            "balanced" | "auto" | "1" => Some(Self::Balanced),
            "full_auto" | "full-auto" | "fullauto" | "yolo" | "2" => Some(Self::FullAuto),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Guarded => "guarded",
            Self::Balanced => "balanced",
            Self::FullAuto => "full_auto",
        }
    }

    pub fn is_auto(self) -> bool {
        self != Self::Guarded
    }
}

pub fn permission_mode(app: &App) -> PermissionMode {
    let stored = app.db.with(|c| c.query_row("SELECT value FROM settings WHERE key = 'permission_mode'", [], |r| r.get::<_, String>(0)).optional().ok().flatten());
    if let Some(m) = stored.as_deref().and_then(PermissionMode::parse) {
        return m;
    }
    let legacy = app.db.with(|c| c.query_row("SELECT value FROM settings WHERE key = 'auto_mode'", [], |r| r.get::<_, String>(0)).optional().ok().flatten());
    match legacy.as_deref() {
        Some(v) => if v.trim() != "0" { PermissionMode::Balanced } else { PermissionMode::Guarded },
        // The screen test runner (scripts/e2e.sh) starts its dev server with AUTO_MODE_DEFAULT=0 so the old approval-card checks keep their meaning.
        None => if !cfg!(test) && std::env::var("AUTO_MODE_DEFAULT").as_deref() != Ok("0") { PermissionMode::Balanced } else { PermissionMode::Guarded },
    }
}

pub fn bot_permission_override(app: &App, bot_id: &str) -> Option<PermissionMode> {
    let key = format!("permission_mode_{bot_id}");
    let stored = app.db.with(|c| c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get::<_, String>(0)).optional().ok().flatten());
    stored.as_deref().filter(|s| !s.trim().is_empty()).and_then(PermissionMode::parse)
}

pub fn bot_permission_mode(app: &App, bot_id: &str) -> PermissionMode {
    if super::seats::in_seat_run(app, bot_id) {
        return PermissionMode::Guarded;
    }
    bot_permission_override(app, bot_id).unwrap_or_else(|| permission_mode(app))
}

/// On unless the `auto_mode` setting is "0" (or `permission_mode` is "guarded"). A test app starts guarded so old approval
/// checks keep their meaning.
pub fn auto_mode(app: &App) -> bool {
    permission_mode(app).is_auto()
}

pub fn set(app: &App, key: &str, value: &str) {
    app.db.with(|c| {
        c.execute(
            "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT(key) DO UPDATE SET value = ?2, updated_at = ?3",
            params![key, value, crate::db::now()],
        )
        .unwrap()
    });
}

pub fn all(app: &App) -> Map<String, Value> {
    let mut out: Map<String, Value> = DEFAULTS.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
    app.db.with(|c| {
        let mut s = c.prepare("SELECT key, value FROM settings").unwrap();
        for (k, v) in s.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).unwrap().flatten() {
            out.insert(k, json!(v));
        }
    });
    let mode = permission_mode(app);
    out.insert("permission_mode".into(), json!(mode.as_str()));
    out.insert("auto_mode".into(), json!(if mode.is_auto() { "1" } else { "0" }));
    out
}

async fn list(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Json<Value> {
    let mut all = all(&app);
    // The owner's own account flags (recovery reminder, password-reset banner). A Bot never sees them.
    if caller == Caller::User {
        crate::claim::add_flags(&mut all);
    }
    Json(Value::Object(all))
}

/// `PUT /api/settings` with `{ "key": "value", ... }`. User only.
async fn put(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    let obj = v.as_object().ok_or_else(|| crate::bad("Send an object of settings"))?;
    for (k, val) in obj {
        let val = match val {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        // SEATS: the seats switch changes only through /api/seats/enabled, which checks the address and ends sessions when it goes off.
        if k == "seats_enabled" {
            return Err(crate::bad("This setting is changed in the Seats page."));
        }
        if k.starts_with("local_model") {
            return Err(crate::bad("Set the local model address in AI accounts."));
        }
        if k == "page_pins_from" {
            return Err(crate::bad("That setting is written by the server only"));
        }
        if !valid_key(k) || val.len() > 4096 {
            return Err(crate::bad(format!("Bad setting \"{k}\"")));
        }
        if k == "permission_mode" && PermissionMode::parse(&val).is_none() {
            return Err(crate::bad("Pick Guarded, Balanced, or Full Auto."));
        }
        if k.starts_with("permission_mode_") && !val.trim().is_empty() && val.trim() != "default" && PermissionMode::parse(&val).is_none() {
            return Err(crate::bad("Pick Default, Guarded, Balanced, or Full Auto."));
        }
    }
    let has_explicit_mode = obj.contains_key("permission_mode");
    for (k, val) in obj {
        let val = match val {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        // The monthly limit is the app-wide row on the Limits page: one number, checked there, never a second copy.
        if k == "monthly_limit_usd" {
            let n = val.trim().parse::<f64>().map_err(|_| crate::bad("The amount must be a number."))?;
            super::all_limits::set_amount(&app, "app", "app", n)?;
            continue;
        }
        if k == "permission_mode" {
            if let Some(m) = PermissionMode::parse(&val) {
                set(&app, "permission_mode", m.as_str());
                set(&app, "auto_mode", if m.is_auto() { "1" } else { "0" });
            }
            continue;
        }
        if k == "auto_mode" {
            let on = val.trim() != "0";
            set(&app, "auto_mode", if on { "1" } else { "0" });
            if !has_explicit_mode {
                let next = if !on {
                    PermissionMode::Guarded
                } else if permission_mode(&app) == PermissionMode::FullAuto {
                    PermissionMode::FullAuto
                } else {
                    PermissionMode::Balanced
                };
                set(&app, "permission_mode", next.as_str());
            }
            continue;
        }
        if k.starts_with("permission_mode_") {
            let cleaned = if val.trim().is_empty() || val.trim() == "default" {
                ""
            } else {
                PermissionMode::parse(&val).map(|m| m.as_str()).unwrap_or("")
            };
            set(&app, k, cleaned);
            continue;
        }
        set(&app, k, &val);
    }
    app.send(json!({ "type": "settings" }));
    if obj.keys().any(|k| k == "permission_mode" || k == "auto_mode" || k.starts_with("permission_mode_")) {
        for b in app.db.bots() {
            app.push_bot(&b.id);
        }
    }
    Ok(Json(Value::Object(all(&app))))
}

#[cfg(test)]
mod tests {
    #[test]
    fn keys() {
        assert!(super::valid_key("quiet_start"));
        assert!(!super::valid_key("Quiet"));
        assert!(!super::valid_key(""));
        assert!(!super::valid_key("a.b"));
        assert_eq!(super::PermissionMode::parse("guarded"), Some(super::PermissionMode::Guarded));
        assert_eq!(super::PermissionMode::parse("balanced"), Some(super::PermissionMode::Balanced));
        assert_eq!(super::PermissionMode::parse("full_auto"), Some(super::PermissionMode::FullAuto));
        assert_eq!(super::PermissionMode::parse("nope"), None);
    }
}
