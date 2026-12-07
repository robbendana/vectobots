//! VectoCode, two connectors a project can use: a real Deploy to Vercel (preview by default, production only on its own
//! confirm, go back by promoting an earlier deployment) and a read-only PostHog (`botctl code analytics`).
//! Plain words: docs/vectocode-ship.md.
//!
//! - Vercel is called with the token the person stored under Apps (`Plugins::access_token`). The token is used inside
//!   `vercel_call` only: it is never returned to the web app or a Bot, never logged, and wiped from any error sentence.
//! - Nothing here runs on its own. code_env.rs (Deploy) and code_hood.rs (go back) call these after the person's tap.
//! - PostHog is read only. A Bot asks a fixed question (events, pages, funnel) and the server builds the query itself;
//!   a Bot never sends query text, so it cannot write or ask for anything else.
//! - Both services are reached at `VERCEL_API_URL` / `POSTHOG_API_URL` when set (the end-to-end checks use a pretend one).

use super::{code, code_hood, AppState, Caller, Feature};
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Extension, Json, Router};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

pub struct F;

type Res<T = Json<Value>> = Result<T, ApiError>;

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_ship"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vc/projects/{id}/deploy/vercel/{hid}", get(vercel_status))
            .route("/vc/projects/{id}/analytics", get(analytics_get))
            .layer(axum::middleware::from_fn(super::code_env::same_site_only))
    }
}

/// Test only: a pretend Vercel or PostHog, by data folder and service, so tests never touch the environment.
#[cfg(test)]
pub(crate) static FAKE_BASE: std::sync::Mutex<Vec<(std::path::PathBuf, &'static str, String)>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn base_of(app: &App, service: &'static str, env: &str, default: &str) -> String {
    #[cfg(test)]
    {
        if let Some((_, _, b)) = FAKE_BASE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(d, s, _)| d == &app.cfg.data_dir && *s == service) {
            return b.clone();
        }
    }
    let _ = (app, service);
    std::env::var(env).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| default.into()).trim_end_matches('/').to_string()
}

fn client() -> reqwest::Client {
    reqwest::Client::builder().timeout(Duration::from_secs(30)).redirect(reqwest::redirect::Policy::none()).build().unwrap_or_default()
}

fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

/// A sentence with the token (and anything shaped like one) taken out.
fn scrub(s: &str, token: &str) -> String {
    let mut out = if token.len() >= 4 { s.replace(token, "***") } else { s.to_string() };
    out = out
        .split_whitespace()
        .map(|w| if w.len() > 20 && w.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b)) { "***" } else { w })
        .collect::<Vec<_>>()
        .join(" ");
    clip(&out, 300)
}

fn conflict(msg: impl Into<String>) -> ApiError {
    code_hood::conflict(msg)
}

// ---------------------------------------------------------------- Vercel

fn vercel_base(app: &App) -> String {
    base_of(app, "vercel", "VERCEL_API_URL", "https://api.vercel.com")
}

/// What Vercel said, in a plain sentence. Never holds the token.
fn vercel_words(status: u16, body: &Value, token: &str) -> String {
    match status {
        401 | 403 => "Vercel did not accept the sign-in. Reconnect Vercel in Apps, then try again. Nothing was sent.".into(),
        404 => "Vercel could not find that. Check the project is on your Vercel account and linked to your GitHub repo. Nothing was sent.".into(),
        429 => "Vercel says there were too many requests. Wait a minute and try again.".into(),
        s if s >= 500 => "Vercel is having trouble right now. Try again later.".into(),
        400 | 409 | 422 => {
            let m = body["error"]["message"].as_str().or_else(|| body["message"].as_str()).unwrap_or("");
            if m.is_empty() { "Vercel refused it. Nothing was sent.".into() } else { format!("Vercel refused it: {}", scrub(m, token)) }
        }
        s => format!("Vercel answered with an error (code {s})."),
    }
}

/// One call to Vercel's REST API with the person's stored token. `Err` is a plain sentence.
async fn vercel_call(app: &App, method: reqwest::Method, path: &str, body: Option<Value>) -> Res<Value> {
    // The real Vercel is off until whoever runs the server switches it on (VECTOCODE_VERCEL_LIVE=1). A pretend address (tests) is always fine.
    if vercel_base(app).starts_with("https://api.vercel.com") && std::env::var("VECTOCODE_VERCEL_LIVE").ok().as_deref() != Some("1") {
        return Err(conflict("Real Vercel deploys are switched off on this server. Nothing was sent."));
    }
    let Some(pid) = app.plugins.connected_id_like("vercel") else { return Err(conflict("Vercel is not connected. Connect it first in Apps.")) };
    let token = app.plugins.access_token(&pid, false).await.map_err(|e| conflict(scrub(&e, "")))?;
    let mut req = client().request(method, format!("{}{path}", vercel_base(app))).bearer_auth(&token).header("Accept", "application/json");
    if let Some(b) = body {
        req = req.json(&b);
    }
    let r = req.send().await.map_err(|_| conflict("Could not reach Vercel. Nothing was sent. Try again in a minute."))?;
    let status = r.status().as_u16();
    let text = r.text().await.unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(v);
    }
    Err(conflict(vercel_words(status, &v, &token)))
}

/// Makes the Vercel project for a repo, linked to it, so the first Deploy needs nothing made by hand. Returns
/// `"made"` or `"failed"` (the screen words it in the person's language). Never an error: the repo is already made.
pub async fn make_project_for(app: &App, repo: &str) -> &'static str {
    let name = repo.split('/').nth(1).unwrap_or(repo);
    match vercel_call(app, reqwest::Method::POST, "/v11/projects", Some(json!({ "name": name, "gitRepository": { "type": "github", "repo": repo } }))).await {
        Ok(_) => "made",
        Err(_) => "failed",
    }
}

/// A Vercel address a person may be sent to: a plain host name, made into https.
fn host_url(host: &str) -> Option<String> {
    let h = host.trim().trim_start_matches("https://").trim_end_matches('/');
    let ok = h.len() >= 4
        && h.len() <= 253
        && h.contains('.')
        && !h.starts_with(['.', '-'])
        && !h.ends_with(['.', '-'])
        && h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && !h.contains("..");
    ok.then(|| format!("https://{h}"))
}

/// Plain words for Vercel's build state.
pub fn state_words(state: &str) -> &'static str {
    match state {
        "QUEUED" | "INITIALIZING" => "Waiting to start",
        "BUILDING" => "Building",
        "READY" => "Ready",
        "ERROR" => "Failed",
        "CANCELED" => "Stopped",
        _ => "Unknown",
    }
}

/// A deployment as Vercel reports it.
#[derive(Clone, Debug)]
pub struct Dep {
    pub id: String,
    pub url: String,
    pub state: String,
    /// "production" or "preview", as Vercel says.
    pub kind: String,
    pub created: i64,
    pub project_id: String,
    pub inspect_url: String,
}

fn dep_of(v: &Value) -> Option<Dep> {
    let id = v["id"].as_str().or_else(|| v["uid"].as_str()).filter(|s| !s.is_empty() && s.len() <= 80 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))?;
    let url = host_url(v["url"].as_str()?)?;
    let state = v["readyState"].as_str().or_else(|| v["status"].as_str()).unwrap_or("QUEUED").to_ascii_uppercase();
    let kind = if v["target"].as_str() == Some("production") { "production" } else { "preview" };
    Some(Dep {
        id: id.into(),
        url,
        state: clip(&state, 20),
        kind: kind.into(),
        created: v["createdAt"].as_i64().or_else(|| v["created"].as_i64()).unwrap_or(0),
        project_id: v["projectId"].as_str().unwrap_or("").chars().take(80).collect(),
        inspect_url: v["inspectorUrl"].as_str().and_then(|u| u.strip_prefix("https://").and_then(host_url_with_path)).unwrap_or_default(),
    })
}

/// `vercel.com/team/proj/dpl` -> an https address (path allowed, no spaces).
fn host_url_with_path(rest: &str) -> Option<String> {
    let ok = !rest.is_empty() && rest.len() < 300 && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b"./-_".contains(&b)) && rest.contains('.');
    ok.then(|| format!("https://{rest}"))
}

/// What a Vercel project must look like for us to send to it.
struct Linked {
    id: String,
    /// GitHub's numeric repo id when Vercel has it, else None.
    repo_id: Option<String>,
}

/// Looks up the Vercel project named like the repo and checks it is linked to that GitHub repo.
async fn linked_project(app: &App, repo: &str) -> Res<Linked> {
    let (owner, name) = repo.split_once('/').unwrap_or(("", repo));
    let v = vercel_call(app, reqwest::Method::GET, &format!("/v9/projects/{}", enc(name)), None).await.map_err(|e| {
        if e.1.starts_with("Vercel could not find") {
            conflict(format!("Vercel has no project called {name}. Create it in Vercel from your GitHub repo {repo}, then try again. Nothing was sent."))
        } else {
            e
        }
    })?;
    let link = &v["link"];
    let linked = link["type"].as_str() == Some("github")
        && link["repo"].as_str().is_some_and(|r| r.eq_ignore_ascii_case(name) || r.eq_ignore_ascii_case(repo))
        && link["org"].as_str().is_none_or(|o| o.eq_ignore_ascii_case(owner));
    if !linked {
        return Err(conflict(format!("The Vercel project {name} is not linked to your GitHub repo {repo}. Link it in Vercel, then try again. Nothing was sent.")));
    }
    let id = v["id"].as_str().filter(|s| !s.is_empty() && s.len() <= 80).ok_or_else(|| conflict("Vercel did not say which project that is. Nothing was sent."))?.to_string();
    let repo_id = link["repoId"].as_i64().map(|n| n.to_string()).or_else(|| link["repoId"].as_str().map(String::from));
    Ok(Linked { id, repo_id })
}

fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Asks Vercel to build `branch` of `repo`. A preview unless `production`. Returns Vercel's deployment.
pub(crate) async fn create_deployment(app: &App, repo: &str, branch: &str, production: bool) -> Res<Dep> {
    let name = repo.split_once('/').map(|x| x.1).unwrap_or(repo);
    let linked = linked_project(app, repo).await?;
    let mut git = json!({ "type": "github", "ref": branch });
    match &linked.repo_id {
        Some(r) => git["repoId"] = json!(r),
        None => {
            git["org"] = json!(repo.split_once('/').map(|x| x.0).unwrap_or(""));
            git["repo"] = json!(name);
        }
    }
    let mut body = json!({ "name": name, "project": name, "gitSource": git });
    if production {
        body["target"] = json!("production");
    }
    let v = vercel_call(app, reqwest::Method::POST, "/v13/deployments?forceNew=1&skipAutoDetectionConfirmation=1", Some(body)).await?;
    let mut d = dep_of(&v).ok_or_else(|| conflict("Vercel answered, but not with a deployment we can use. Check Vercel before you try again."))?;
    if d.project_id.is_empty() {
        d.project_id = linked.id;
    }
    // The kind is what the person asked for, whatever the answer left out.
    d.kind = if production { "production".into() } else { "preview".into() };
    Ok(d)
}

/// Reads one deployment from Vercel (its state, address and kind), fresh.
pub(crate) async fn read_deployment(app: &App, deployment_id: &str) -> Res<Dep> {
    let v = vercel_call(app, reqwest::Method::GET, &format!("/v13/deployments/{}", enc(deployment_id)), None).await?;
    dep_of(&v).ok_or_else(|| conflict("Vercel did not give the facts of that deployment."))
}

/// Makes a deployment the live one on the project's main address (Vercel's promote).
pub(crate) async fn promote(app: &App, vercel_project: &str, deployment_id: &str) -> Res<()> {
    if vercel_project.is_empty() || deployment_id.is_empty() {
        return Err(conflict("This version has no Vercel details to go back to."));
    }
    vercel_call(app, reqwest::Method::POST, &format!("/v10/projects/{}/promote/{}", enc(vercel_project), enc(deployment_id)), Some(json!({}))).await.map(|_| ())
}

/// The facts of a deployment as the screen shows them.
pub(crate) fn dep_json(d: &Dep) -> Value {
    json!({ "id": d.id, "url": d.url, "state": d.state, "state_words": state_words(&d.state), "kind": d.kind, "inspect_url": d.inspect_url })
}

/// `GET deploy/vercel/{hid}`: asks Vercel how that deployment is doing now and saves the answer. The person only.
async fn vercel_status(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, hid)): UrlPath<(String, String)>) -> Res {
    if caller != Caller::User {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only you can do this.".into()));
    }
    code::project(&app, &id)?;
    let row = super::code_env::vercel_get(&app, &id, &hid).ok_or_else(|| crate::not_found("Deploy"))?;
    let d = read_deployment(&app, row["deployment"]["id"].as_str().unwrap_or("")).await?;
    super::code_env::vercel_update(&app, &hid, &d.state, &d.url);
    let live = row["live"] == true;
    let mut dj = dep_json(&d);
    dj["kind"] = row["deployment"]["kind"].clone();
    Ok(Json(json!({ "id": hid, "deployment": dj, "live": live, "ready": d.state == "READY" })))
}

// ---------------------------------------------------------------- PostHog (read only)

fn posthog_base(app: &App, host: &str) -> String {
    base_of(app, "posthog", "POSTHOG_API_URL", if host == "eu" { "https://eu.posthog.com" } else { "https://us.posthog.com" })
}

/// What PostHog said, in a plain sentence.
fn posthog_words(status: u16) -> String {
    match status {
        401 | 403 => "PostHog did not accept the key. The person can paste a personal API key with read access again in Apps.".into(),
        404 => "PostHog could not find that project. The person can check the project id in Apps.".into(),
        429 => "PostHog says there were too many requests. Wait a minute and try again.".into(),
        s if s >= 500 => "PostHog is having trouble right now. Try again later.".into(),
        400 => "PostHog could not answer that question.".into(),
        s => format!("PostHog answered with an error (code {s})."),
    }
}

/// Runs one read-only question (built here, never sent by a Bot) and returns PostHog's `results` and `columns`.
async fn posthog_query(app: &App, query: Value) -> Res<Value> {
    let Some(pid) = app.plugins.connected_id_like("posthog") else { return Err(conflict("PostHog is not connected. The person connects it in Apps.")) };
    let Some((key, extra)) = app.plugins.key_and_extra(&pid) else { return Err(conflict("PostHog is not connected. The person connects it in Apps.")) };
    let project = extra.get("project_id").cloned().unwrap_or_default();
    let host = extra.get("host").cloned().unwrap_or_default();
    if project.is_empty() || !project.bytes().all(|b| b.is_ascii_digit()) {
        return Err(conflict("PostHog needs its project id. The person can add it in Apps."));
    }
    let url = format!("{}/api/projects/{project}/query/", posthog_base(app, &host));
    let r = client()
        .post(url)
        .bearer_auth(&key)
        .json(&json!({ "query": query }))
        .send()
        .await
        .map_err(|_| conflict("Could not reach PostHog. Try again in a minute."))?;
    let status = r.status().as_u16();
    let text = r.text().await.unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if (200..300).contains(&status) {
        return Ok(v);
    }
    Err(conflict(posthog_words(status)))
}

fn hogql(sql: &str) -> Value {
    json!({ "kind": "HogQLQuery", "query": sql })
}

fn num(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0)
}

/// An event name a funnel step may use: letters, digits and `$ _ . : -`, no quotes, never query text.
fn valid_step(s: &str) -> bool {
    !s.is_empty() && s.len() <= 60 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"$_.:- ".contains(&b)) && !s.starts_with(' ') && !s.ends_with(' ')
}

/// Recent events, visitors and page views for the last `days` days.
pub(crate) async fn analytics_events(app: &App, days: u32) -> Res<Value> {
    let v = posthog_query(app, hogql(&format!("SELECT count(), countIf(event = '$pageview'), count(DISTINCT person_id) FROM events WHERE timestamp > now() - INTERVAL {days} DAY"))).await?;
    let row = v["results"][0].clone();
    Ok(json!({ "ok": true, "what": "events", "days": days, "events": num(&row[0]), "pageviews": num(&row[1]), "visitors": num(&row[2]) }))
}

/// The most viewed pages in the last `days` days.
pub(crate) async fn analytics_pages(app: &App, days: u32) -> Res<Value> {
    let v = posthog_query(app, hogql(&format!("SELECT properties.$pathname AS path, count() AS views FROM events WHERE event = '$pageview' AND timestamp > now() - INTERVAL {days} DAY GROUP BY path ORDER BY views DESC LIMIT 10"))).await?;
    let pages: Vec<Value> = v["results"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|r| json!({ "path": clip(r[0].as_str().unwrap_or("(unknown)"), 120), "views": num(&r[1]) }))
        .collect();
    Ok(json!({ "ok": true, "what": "pages", "days": days, "pages": pages }))
}

/// How many people got through each step, in order.
pub(crate) async fn analytics_funnel(app: &App, days: u32, steps: &[String]) -> Res<Value> {
    if !(2..=5).contains(&steps.len()) || !steps.iter().all(|s| valid_step(s)) {
        return Err(bad("A funnel needs 2 to 5 event names, like --steps \"$pageview,signup,purchase\"."));
    }
    let series: Vec<Value> = steps.iter().map(|s| json!({ "kind": "EventsNode", "event": s, "name": s })).collect();
    let q = json!({ "kind": "FunnelsQuery", "series": series, "dateRange": { "date_from": format!("-{days}d") }, "funnelsFilter": { "funnelVizType": "steps" } });
    let v = posthog_query(app, q).await?;
    let rows = v["results"].as_array().cloned().unwrap_or_default();
    let first = rows.first().map(|r| num(&r["count"])).unwrap_or(0);
    let out: Vec<Value> = rows
        .iter()
        .map(|r| {
            let c = num(&r["count"]);
            json!({ "name": clip(r["custom_name"].as_str().or_else(|| r["name"].as_str()).unwrap_or(""), 60), "count": c, "percent_of_first": if first > 0 { (c as f64 * 1000.0 / first as f64).round() / 10.0 } else { 0.0 } })
        })
        .collect();
    Ok(json!({ "ok": true, "what": "funnel", "days": days, "steps": out }))
}

/// `GET analytics?from=<bot>&what=events|pages|funnel&days=7&steps=a,b`: the person, or a Bot on the project's team.
async fn analytics_get(State(app): State<AppState>, rd: code_hood::Reader, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    rd.check(&app, &id)?;
    code::project(&app, &id)?;
    // A Bot may use it only when the person gave it PostHog (Read is enough: the helpers only read).
    if rd.caller == Caller::Bot {
        let bot = rd.from.clone().unwrap_or_default();
        let ok = app.plugins.connected_id_like("posthog").and_then(|pid| app.plugins.get(&pid)).is_some_and(|p| app.plugins.level(&bot, &p).is_some());
        if !ok {
            return Err(conflict("The person has not given you PostHog. Say so in one line; they can switch it on in Settings > Connected accounts."));
        }
    }
    let days = q.get("days").map(|d| d.parse::<u32>().ok().filter(|d| (1..=90).contains(d)).ok_or_else(|| bad("days is a number from 1 to 90."))).transpose()?.unwrap_or(7);
    let out = match q.get("what").map(String::as_str).unwrap_or("events") {
        "events" => analytics_events(&app, days).await?,
        "pages" => analytics_pages(&app, days).await?,
        "funnel" => {
            let steps: Vec<String> = q.get("steps").map(|s| s.split(',').map(|x| x.trim().to_string()).collect()).unwrap_or_default();
            analytics_funnel(&app, days, &steps).await?
        }
        _ => return Err(bad("what is events, pages or funnel.")),
    };
    Ok(Json(out))
}

#[cfg(test)]
#[path = "code_ship_tests.rs"]
mod tests_flow;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_never_hold_the_token() {
        assert_eq!(scrub("bad token vcp_abcdefghijklmnopqrstuvwxyz1234 given", "x"), "bad token *** given");
        assert!(!scrub("sent secret-token-12", "secret-token-12").contains("secret-token"));
        for s in [401, 403, 404, 429, 500, 502, 400, 418] {
            assert!(!vercel_words(s, &json!({ "error": { "message": "token tok_abcdefghijklmnopqrstuvwxyz rejected" } }), "tok_abcdefghijklmnopqrstuvwxyz").contains("tok_abc"));
        }
        assert!(vercel_words(400, &json!({ "error": { "message": "Bad ref" } }), "t").contains("Bad ref"));
    }

    #[test]
    fn addresses_and_step_names_are_checked() {
        assert_eq!(host_url("site-abc.vercel.app").as_deref(), Some("https://site-abc.vercel.app"));
        for bad in ["", "a b.com", "javascript:alert(1)", "x/y.com", "..", "-a.com", "a..b.com", "nodot"] {
            assert!(host_url(bad).is_none(), "{bad}");
        }
        assert!(valid_step("$pageview") && valid_step("sign up") && !valid_step("a'b") && !valid_step("") && !valid_step("x\"y") && !valid_step(&"a".repeat(61)));
        assert_eq!(state_words("READY"), "Ready");
        assert_eq!(state_words("???"), "Unknown");
    }
}
