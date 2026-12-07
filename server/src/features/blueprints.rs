//! R6.2 Portable Bot Blueprint export/import with zero-secret scrubbing & starter workflows.

use super::{lanes, user_only, AppState, Caller, Feature};
use crate::cron;
use crate::db::BotPatch;
use crate::runner::App;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::HashMap;

pub struct F;

const FIELD_MAX: usize = 600;
const MAX_IMPORT_BYTES: usize = 256 * 1024;
const SECRET_PREFIXES: &[&str] = &[
    "sk-", "sk_live_", "sk_test_", "ghp_", "gho_", "ghs_", "github_pat_", "glpat-", "xoxb-", "xoxp-", "xoxe-", "xapp-",
    "AIza", "mbk_", "whsec_", "AKIA",
];
const AUTH_SCHEMES: &[&str] = &["bearer ", "basic "];

impl Feature for F {
    fn name(&self) -> &'static str { "blueprints" }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/bots/{id}/blueprint", get(export_blueprint))
            .route("/bots/blueprint/import", post(import_blueprint))
            .route("/blueprints/starters", get(starter_blueprints))
    }
}

fn boundary_ok(s: &str, idx: usize) -> bool {
    idx == 0 || s.as_bytes().get(idx - 1).is_some_and(|b| !b.is_ascii_alphanumeric() && *b != b'_' && *b != b'-')
}

fn find_prefix_at<'a>(rest: &'a str) -> Option<(usize, &'a str)> {
    let mut best: Option<(usize, &str)> = None;
    for &p in SECRET_PREFIXES {
        let mut off = 0;
        while let Some(rel) = rest[off..].find(p) {
            let idx = off + rel;
            if boundary_ok(rest, idx) {
                if best.is_none_or(|(b, _)| idx < b) { best = Some((idx, p)); }
                break;
            }
            off = idx + 1;
        }
    }
    let bytes = rest.as_bytes();
    for &sch in AUTH_SCHEMES {
        let sb = sch.as_bytes();
        if bytes.len() >= sb.len() {
            for idx in 0..=bytes.len() - sb.len() {
                if rest.is_char_boundary(idx) && boundary_ok(rest, idx) && bytes[idx..idx + sb.len()].eq_ignore_ascii_case(sb) {
                    if best.is_none_or(|(b, _)| idx < b) { best = Some((idx, &rest[idx..idx + sb.len()])); }
                    break;
                }
            }
        }
    }
    best
}

pub(crate) fn scrub_secrets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while !rest.is_empty() {
        let Some((idx, pref)) = find_prefix_at(rest) else { out.push_str(rest); break; };
        out.push_str(&rest[..idx]);
        let after = &rest[idx + pref.len()..];
        let tok_len = after.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ',' | ')' | ']' | '}')).unwrap_or(after.len());
        if tok_len >= 6 {
            out.push_str("[REDACTED]");
            rest = &after[tok_len..];
        } else {
            out.push_str(pref);
            rest = after;
        }
    }
    out
}

pub fn build_blueprint(app: &App, id: &str) -> Option<Value> {
    let b = app.db.bot(id)?;
    let p = lanes::profile(app, id);
    let soul = scrub_secrets(&lanes::read_soul(app, id));
    let routines: Vec<Value> = app.db.routines(Some(id)).into_iter().map(|r| json!({
        "name": scrub_secrets(&r.name), "cron": r.cron, "instruction": scrub_secrets(&r.instruction), "enabled": false,
    })).collect();
    let rules: Vec<Value> = app.db.with(|c| {
        let mut s = c.prepare("SELECT kind, target_pattern, decision, note FROM rules WHERE bot_id = ? AND enabled = 1 ORDER BY id LIMIT 40").unwrap();
        s.query_map([id], |r| Ok(json!({
            "kind": r.get::<_, String>(0)?, "target": scrub_secrets(&r.get::<_, String>(1)?),
            "decision": r.get::<_, String>(2)?, "note": scrub_secrets(&r.get::<_, String>(3)?),
        }))).unwrap().flatten().collect()
    });
    let bridges: Vec<Value> = app.db.with(|c| {
        let mut s = c.prepare("SELECT name, platform, require_approval FROM workflow_bridges WHERE bot_id = ? ORDER BY created_at").unwrap();
        s.query_map([id], |r| Ok(json!({
            "name": scrub_secrets(&r.get::<_, String>(0)?),
            "platform": r.get::<_, String>(1)?,
            "requireApproval": r.get::<_, i64>(2)? != 0,
        }))).unwrap().flatten().collect()
    });
    let connectors: Vec<Value> = app.plugins.view()["plugins"].as_array().map(|arr| {
        arr.iter().filter(|x| x["access"].get(id).and_then(|v| v.as_str()).is_some_and(|l| l != "none")).map(|x| {
            let is_stdio = x["url"].as_str().is_some_and(|u| u.starts_with("stdio://"));
            json!({ "name": x["name"], "mode": if is_stdio { "stdio" } else { "mcp" } })
        }).collect()
    }).unwrap_or_default();

    Some(json!({
        "format": "vectobots-blueprint",
        "version": 2,
        "exportedAt": crate::db::now(),
        "note": "Portable zero-secret Bot blueprint: no API keys, webhook secrets, passwords, chat history, or private memories.",
        "name": scrub_secrets(&b.name),
        "color": b.color, "shape": b.shape, "temper": b.temper, "soul": soul,
        "profile": {
            "title": scrub_secrets(&p.title), "owns": scrub_secrets(&p.owns), "does": scrub_secrets(&p.does),
            "doesnt": scrub_secrets(&p.doesnt), "reports_to": scrub_secrets(&p.reports_to), "hard_rules": scrub_secrets(&p.hard_rules),
        },
        "routines": routines, "rules": rules, "connectorHints": connectors, "bridgeHints": bridges,
    }))
}

async fn export_blueprint(State(app): State<AppState>, Extension(caller): Extension<Caller>, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> Result<Response, crate::ApiError> {
    user_only(caller)?;
    let bp = build_blueprint(&app, &id).ok_or_else(|| crate::not_found("Bot"))?;
    let stem: String = bp["name"].as_str().unwrap_or("bot").chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let (ctype, disp, body) = if q.get("format").map(String::as_str) == Some("md") {
        let rules_cnt = bp["rules"].as_array().map_or(0, |a| a.len());
        let md = format!(
            "# Bot Blueprint: {}\n\n> {}\n\n## Role\n- Title: {}\n- Owns: {}\n- Does: {}\n- Does not: {}\n- Reports to: {}\n- Hard rules: {}\n\n## Soul\n{}\n\n## Rules ({})\n{}\n\n## Paused Routines ({})\n{}",
            bp["name"].as_str().unwrap_or("Bot"), bp["note"].as_str().unwrap_or(""),
            bp["profile"]["title"].as_str().unwrap_or(""), bp["profile"]["owns"].as_str().unwrap_or(""),
            bp["profile"]["does"].as_str().unwrap_or(""), bp["profile"]["doesnt"].as_str().unwrap_or(""),
            bp["profile"]["reports_to"].as_str().unwrap_or(""), bp["profile"]["hard_rules"].as_str().unwrap_or(""),
            bp["soul"].as_str().unwrap_or(""), rules_cnt,
            bp["rules"].as_array().map(|a| a.iter().map(|r| format!("- `{}` `{}` -> `{}`", r["kind"].as_str().unwrap_or(""), r["target"].as_str().unwrap_or("*"), r["decision"].as_str().unwrap_or("ask"))).collect::<Vec<_>>().join("\n")).unwrap_or_default(),
            bp["routines"].as_array().map_or(0, |a| a.len()),
            bp["routines"].as_array().map(|a| a.iter().map(|r| format!("- **{}** (`{}`)", r["name"].as_str().unwrap_or(""), r["cron"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n")).unwrap_or_default(),
        );
        ("text/markdown; charset=utf-8", format!("attachment; filename=\"{stem}.blueprint.md\""), md)
    } else {
        ("application/json; charset=utf-8", format!("attachment; filename=\"{stem}.blueprint.json\""), serde_json::to_string_pretty(&bp).unwrap_or_default())
    };
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, ctype)
        .header(header::CONTENT_DISPOSITION, disp)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "private, no-store")
        .header(header::REFERRER_POLICY, "no-referrer")
        .body(Body::from(body))
        .unwrap())
}

fn clip(v: &Value, max: usize) -> String {
    scrub_secrets(&v.as_str().unwrap_or("").replace("\r\n", "\n"))
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect::<String>()
        .trim()
        .chars()
        .take(max)
        .collect()
}

pub fn import_blueprint_doc(app: &App, doc: &Value) -> Result<(crate::db::Bot, Value), String> {
    let fmt = doc["format"].as_str().unwrap_or("");
    if fmt == "vectobots-bot" { return Err("Legacy v1 templates use /api/bots/import.".into()); }
    if fmt != "vectobots-blueprint" || doc["version"].as_i64().unwrap_or(0) != 2 {
        return Err("Expected a vectobots-blueprint v2 file.".into());
    }
    let mut name = clip(&doc["name"], 60).replace('\n', " ");
    if name.is_empty() { return Err("Blueprint name is required.".into()); }
    let taken: Vec<String> = app.db.bots().into_iter().map(|b| b.name.to_lowercase()).collect();
    let base = name.clone();
    let mut n = 2;
    while taken.contains(&name.to_lowercase()) { name = format!("{base} {n}"); n += 1; }

    let color = doc["color"].as_str().filter(|c| crate::COLORS.contains(c)).unwrap_or_else(|| crate::pick(&crate::COLORS));
    let shape = doc["shape"].as_str().filter(|s| crate::SHAPES.contains(s)).unwrap_or_else(|| crate::pick(&crate::SHAPES));
    let harness = app.cfg.default_harness.clone();
    let provider = crate::providers::of(None, &harness).map(|x| x.id.clone());
    let bot = app.db.create_bot_on(&name, color, shape, &harness, provider.as_deref(), None, false);
    if let Some(temper) = doc["temper"].as_str().filter(|x| crate::TEMPERS.contains(x)) {
        app.db.update_bot(&bot.id, BotPatch { temper: Some(Some(temper.to_string())), ..Default::default() });
    }
    let bot = app.db.bot(&bot.id).unwrap_or(bot);
    app.init_bot_files(&bot);
    let soul = clip(&doc["soul"], 8000);
    if !soul.is_empty() { let _ = lanes::write_soul(app, &bot.id, &soul); }
    let p = &doc["profile"];
    lanes::save_profile(app, &bot.id, &lanes::Profile {
        title: clip(&p["title"], FIELD_MAX), owns: clip(&p["owns"], FIELD_MAX), does: clip(&p["does"], FIELD_MAX),
        doesnt: clip(&p["doesnt"], FIELD_MAX), reports_to: clip(&p["reports_to"], FIELD_MAX), hard_rules: clip(&p["hard_rules"], FIELD_MAX),
        ..Default::default()
    });

    let mut routines_added = 0usize;
    if let Some(arr) = doc["routines"].as_array() {
        for r in arr.iter().take(20) {
            let rn = clip(&r["name"], 80).replace('\n', " ");
            let rcron = r["cron"].as_str().unwrap_or("").trim();
            let rins = clip(&r["instruction"], 4000);
            if !rn.is_empty() && !rins.is_empty() && cron::parse(rcron).is_ok() {
                let row = app.db.add_routine(&bot.id, &rn, rcron, &rins);
                app.db.update_routine(&row.id, None, None, None, Some(false));
                routines_added += 1;
            }
        }
    }
    let mut rules_added = 0usize;
    if let Some(arr) = doc["rules"].as_array() {
        for ru in arr.iter().take(20) {
            let kind = ru["kind"].as_str().unwrap_or("").trim();
            let dec = match ru["decision"].as_str().unwrap_or("ask").trim() {
                "block" | "deny" => "block",
                "ask" => "ask",
                _ => continue,
            };
            let target = clip(&ru["target"], 120).replace('\n', " ");
            let note = clip(&ru["note"], 200).replace('\n', " ");
            if crate::review::KINDS.contains(&kind) && !super::rules::is_never(kind) && !target.chars().any(char::is_control) && !note.chars().any(char::is_control) {
                app.db.with(|c| {
                    c.execute(
                        "INSERT INTO rules (bot_id, kind, target_pattern, decision, note, enabled, created_at) VALUES (?, ?, ?, ?, ?, 1, ?)",
                        params![bot.id, kind, target, dec, note, crate::db::now()],
                    ).ok();
                });
                rules_added += 1;
            }
        }
    }
    if rules_added > 0 { app.send(json!({ "type": "rules" })); }
    super::bot_created(app, &bot);
    app.push_bot(&bot.id);
    Ok((bot, json!({ "routines": routines_added, "rules": rules_added, "connectorHints": doc["connectorHints"], "bridgeHints": doc["bridgeHints"] })))
}

async fn import_blueprint(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<(StatusCode, Json<Value>), crate::ApiError> {
    user_only(caller)?;
    let doc = if v.get("blueprint").is_some() { &v["blueprint"] } else { &v };
    if doc.to_string().len() > MAX_IMPORT_BYTES { return Err(crate::bad("Blueprint file is too large (max 256 KB).")); }
    let (bot, imported) = import_blueprint_doc(&app, doc).map_err(|e| crate::bad(&e))?;
    Ok((StatusCode::CREATED, Json(json!({ "bot": app.bot_view(&bot), "imported": imported }))))
}

async fn starter_blueprints(Extension(caller): Extension<Caller>) -> Result<Json<Value>, crate::ApiError> {
    user_only(caller)?;
    let hdrs = json!({ "X-SuperBot-Timestamp": "<UNIX_TS>", "X-SuperBot-Nonce": "<UNIQUE_NONCE>", "X-SuperBot-Signature": "sha256=<HMAC_OVER_TS_NONCE_BODY>" });
    Ok(Json(json!({
        "starters": [
            {
                "id": "n8n-approval-pause", "platform": "n8n", "name": "n8n: Pause & Resume via Today Card",
                "about": "Sign an n8n HTTP Request node with timestamp + nonce, wait for owner phone tap, then resume callback.",
                "blueprint": { "nodes": [
                    { "name": "SuperBot Approval Pause", "type": "n8n-nodes-base.httpRequest", "parameters": {
                        "method": "POST", "url": "<YOUR_SUPERBOT_URL>/hooks/<BRIDGE_ID>/bridge",
                        "headers": { "X-SuperBot-Timestamp": "={{$now.toUnixInteger()}}", "X-SuperBot-Nonce": "={{$execution.id}}", "X-SuperBot-Signature": "sha256=<HMAC_OVER_TS_NONCE_BODY>" },
                        "body": { "external_run_id": "={{$execution.id}}", "title": "Approve n8n workflow action", "callback_url": "={{$execution.resumeUrl}}", "risky": true }
                    } },
                    { "name": "Wait for Signed Callback", "type": "n8n-nodes-base.wait", "parameters": { "resume": "webhook" } }
                ] }
            },
            {
                "id": "make-approval-pause", "platform": "make", "name": "Make: Signed Webhook & Approval Router",
                "about": "Call SuperBot from Make HTTP module, pause in Today, and branch on signed approved/denied webhook.",
                "blueprint": { "scenario": "SuperBot Approval Gate", "httpRequest": {
                    "url": "<YOUR_SUPERBOT_URL>/hooks/<BRIDGE_ID>/bridge", "method": "POST",
                    "headers": hdrs, "secretPlaceholder": "<BRIDGE_SECRET>", "callbackUrl": "<MAKE_CUSTOM_WEBHOOK_URL>"
                } }
            },
            {
                "id": "zapier-approval-pause", "platform": "zapier", "name": "Zapier: Catch Hook After Owner Approval",
                "about": "Send Zapier Webhook POST to SuperBot and continue Zap when signed approval callback arrives.",
                "blueprint": { "trigger": "Catch Hook (<ZAPIER_CATCH_HOOK_URL>)", "action": {
                    "url": "<YOUR_SUPERBOT_URL>/hooks/<BRIDGE_ID>/bridge",
                    "headers": { "X-SuperBot-Timestamp": "<UNIX_TS>", "X-SuperBot-Nonce": "<UNIQUE_NONCE>", "X-SuperBot-Signature": "sha256=<HMAC_OVER_TS_NONCE_BODY>" },
                    "secretPlaceholder": "<BRIDGE_SECRET>", "requireApproval": true
                } }
            }
        ]
    })))
}

#[cfg(test)]
#[path = "blueprints_tests.rs"]
mod tests;
