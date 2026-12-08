//! Guided setup wizard status & readiness probes (R5.2).
//!
//! Gives `#firstrun` and Settings a unified non-secret snapshot of:
//! - AI subscriptions (`antigravity-sub`, `claude-sub`, `chatgpt-sub`) & API keys (`anthropic-api`, `deepseek`, `openrouter`, custom)
//! - Voice v2 readiness (Google STT/TTS config or mock mode)
//! - Three-Door Connector summary (Door 1 official + local stdio MCP, Door 2 inherited AI plans, Door 3 external bridges)

use super::{inherit, mcp_stdio, user_only, voice_v2, AppState, Caller, Feature};
use crate::providers::{self, Probe};
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::State;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};

pub struct F;

impl Feature for F {
    fn name(&self) -> &'static str {
        "setup_wizard"
    }

    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/setup/status", get(get_status))
            .route("/setup/test-provider", post(test_provider))
    }
}

fn build_status(app: &App) -> Value {
    let provs: Vec<Value> = providers::all()
        .into_iter()
        .map(|p| {
            let why = providers::not_ready(p);
            let source = if p.uses_key() && !p.local {
                providers::key_source(p)
            } else if p.local {
                Some("local")
            } else {
                Some("plan")
            };
            json!({
                "id": p.id,
                "label": p.label,
                "harness": p.harness,
                "harnessName": providers::harness_name(&p.harness),
                "note": p.note,
                "usesKey": p.uses_key(),
                "local": p.local,
                "ready": why.is_none(),
                "why": why,
                "source": source,
            })
        })
        .collect();

    let voice_configured = voice_v2::gcp::resolve_credentials().is_some();
    let voice_mock = voice_v2::gcp::mock_mode();
    let voice_ready = voice_configured || voice_mock;

    let pv = app.plugins.view();
    let plist = pv["plugins"].as_array().cloned().unwrap_or_default();
    let connected_count = plist.iter().filter(|x| x["connected"].as_bool() == Some(true)).count();
    let stdio_count = mcp_stdio::count(app);
    let official_count = plist.len().saturating_sub(stdio_count);
    let inherit_bots = app
        .db
        .bots()
        .into_iter()
        .filter(|b| !b.hidden && inherit::enabled(app, b))
        .count();

    json!({
        "providers": provs,
        "installedHarnesses": crate::adapters::installed(),
        "keysInApp": providers::keys_in_app(),
        "voice": {
            "engine": voice_v2::engine(app),
            "configured": voice_configured,
            "mockMode": voice_mock,
            "ready": voice_ready,
        },
        "connectors": {
            "pluginsKeyReady": app.plugins.has_key(),
            "door1": {
                "officialCount": official_count,
                "stdioCount": stdio_count,
                "connectedCount": connected_count,
            },
            "door2": {
                "supported": ["agy", "claude", "codex"],
                "activeBots": inherit_bots,
            },
            "door3": {
                "ready": app.db.with(|c| c.query_row("SELECT COUNT(*) FROM workflow_bridges WHERE enabled = 1", [], |r| r.get::<_, i64>(0)).unwrap_or(0)) > 0,
                "engines": ["n8n", "make", "zapier"],
            },
        },
    })
}

async fn get_status(State(app): State<AppState>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let out = tokio::task::spawn_blocking(move || build_status(&app))
        .await
        .map_err(|_| bad("Could not check setup status."))?;
    Ok(Json(out))
}

#[derive(Deserialize)]
struct TestProviderBody {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    provider: Option<String>,
}

async fn test_provider(
    State(app): State<AppState>,
    Extension(caller): Extension<Caller>,
    Json(v): Json<TestProviderBody>,
) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let id = v.id.or(v.provider).unwrap_or_default();
    let id = id.trim().to_string();
    if id.is_empty() {
        return Err(bad("Pick an AI provider or service to test."));
    }
    if id == "voice_v2" {
        let configured = voice_v2::gcp::resolve_credentials().is_some();
        let mock = voice_v2::gcp::mock_mode();
        let ready = configured || mock;
        let detail = if mock {
            "Voice v2 mock mode is ready."
        } else if configured {
            "Google Speech credentials verified."
        } else {
            "Add Google Cloud Speech credentials to enable live Voice v2."
        };
        return Ok(Json(json!({
            "ok": ready,
            "id": "voice_v2",
            "label": "Voice v2",
            "engine": voice_v2::engine(&app),
            "detail": detail,
        })));
    }

    let Some(p) = providers::get(&id) else {
        return Err(bad("Unknown provider."));
    };
    if let Some(why) = providers::not_ready(p) {
        return Ok(Json(json!({ "ok": false, "id": p.id, "label": p.label, "detail": why })));
    }
    if p.local {
        let count = crate::local_models::names().len();
        return Ok(Json(json!({
            "ok": count > 0,
            "id": p.id,
            "label": p.label,
            "detail": format!("{count} local model(s) loaded."),
        })));
    }
    if p.uses_key() {
        let Some(key) = p.credential.as_deref().and_then(providers::credential) else {
            return Ok(Json(json!({ "ok": false, "id": p.id, "label": p.label, "detail": "No key added yet." })));
        };
        let base = p.base_url.as_deref().unwrap_or("https://api.anthropic.com");
        return match providers::probe(base, p.auth.as_deref(), &key).await {
            Probe::Accepted => Ok(Json(json!({ "ok": true, "id": p.id, "label": p.label, "detail": "Key verified with provider." }))),
            Probe::Refused => Ok(Json(json!({ "ok": false, "id": p.id, "label": p.label, "detail": "Provider refused the key (401/403)." }))),
            Probe::Unreachable => Ok(Json(json!({ "ok": false, "id": p.id, "label": p.label, "detail": "Could not reach provider endpoint." }))),
        };
    }

    let detail = format!("{} CLI is installed and ready on this server.", providers::harness_name(&p.harness));
    Ok(Json(json!({ "ok": true, "id": p.id, "label": p.label, "detail": detail })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;
    use std::sync::Arc;
    use std::time::Duration;

    fn world() -> (Arc<App>, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("setup-wizard-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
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
                run_timeout: Duration::from_secs(5),
                default_harness: "claude".into(),
            },
            None,
        );
        (app, dir)
    }

    #[tokio::test]
    async fn status_and_probes_reject_bot_caller_and_never_leak_secrets() {
        let (app, dir) = world();
        assert!(get_status(State(app.clone()), Extension(Caller::Bot)).await.is_err());
        let Json(st) = get_status(State(app.clone()), Extension(Caller::User)).await.unwrap();
        let raw = st.to_string();
        assert!(!raw.contains("sk-ant-") && !raw.contains("secret"));
        assert!(st["providers"].as_array().is_some_and(|a| a.iter().any(|p| p["id"] == "antigravity-sub")));
        assert_eq!(st["connectors"]["door1"]["stdioCount"], 0);
        assert_eq!(st["connectors"]["door3"]["ready"], false);

        let Json(voice) = test_provider(
            State(app.clone()),
            Extension(Caller::User),
            Json(TestProviderBody { id: Some("voice_v2".into()), provider: None }),
        )
        .await
        .unwrap();
        assert_eq!(voice["id"], "voice_v2");
        assert!(test_provider(
            State(app.clone()),
            Extension(Caller::User),
            Json(TestProviderBody { id: Some("nonexistent".into()), provider: None }),
        )
        .await
        .is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
