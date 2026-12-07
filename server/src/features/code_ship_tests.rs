//! Tests for code_ship.rs and what calls it: a Deploy to Vercel, going back by promoting, the cards, and the PostHog reads.
//! Both services are pretend: a small server on this machine that records every call. Nothing here reaches the internet,
//! and the "token" is a made-up string.

use super::super::code_hood::tests::*;
use super::super::{code, code_env, code_hood, code_tools, AppState, Caller};
use super::Dep;
use crate::ApiError;
use axum::extract::{Path as UrlPath, State};
use axum::{Extension, Json};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A pretend web service on this machine: answers by a function and keeps every call it heard.
pub(crate) mod pretend {
    use super::*;
    use axum::response::IntoResponse;

    #[derive(Clone, Debug)]
    pub struct Call {
        pub method: String,
        pub path: String,
        pub auth: String,
        pub body: Value,
    }
    pub type Log = Arc<Mutex<Vec<Call>>>;

    pub async fn serve(f: impl Fn(&Call) -> (u16, Value) + Send + Sync + 'static) -> (String, Log) {
        let log: Log = Default::default();
        let (l2, f) = (log.clone(), Arc::new(f));
        let handler = move |req: axum::extract::Request| {
            let (log, f) = (l2.clone(), f.clone());
            async move {
                let (parts, body) = req.into_parts();
                let bytes = axum::body::to_bytes(body, 1 << 20).await.unwrap_or_default();
                let call = Call {
                    method: parts.method.to_string(),
                    path: parts.uri.path_and_query().map(|p| p.as_str().to_string()).unwrap_or_default(),
                    auth: parts.headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_string(),
                    body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
                };
                log.lock().unwrap().push(call.clone());
                let (code, v) = f(&call);
                (axum::http::StatusCode::from_u16(code).unwrap(), Json(v)).into_response()
            }
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let _ = axum::serve(listener, axum::Router::new().fallback(handler)).await;
        });
        (base, log)
    }

    /// Makes this app talk to the pretend service instead of the real one.
    pub fn point(app: &AppState, service: &'static str, base: &str) {
        let mut g = super::super::FAKE_BASE.lock().unwrap();
        g.retain(|(d, s, _)| !(d == &app.cfg.data_dir && *s == service));
        g.push((app.cfg.data_dir.clone(), service, base.to_string()));
    }
}

pub(crate) const TOKEN: &str = "vcp_pretend_token_0123456789abcdef";
const PH_KEY: &str = "phx_pretend_personal_key_0123456789";

pub(crate) struct VState {
    pub project: bool,
    pub linked: bool,
    pub n: u32,
    /// Deployment id -> (state, target).
    pub deps: HashMap<String, (String, String)>,
    /// A path prefix -> the status Vercel answers with instead.
    pub fail: HashMap<String, u16>,
}

pub(crate) async fn vercel(w: &W) -> (pretend::Log, Arc<Mutex<VState>>) {
    let st = Arc::new(Mutex::new(VState { project: true, linked: true, n: 0, deps: HashMap::new(), fail: HashMap::new() }));
    let s2 = st.clone();
    let (base, log) = pretend::serve(move |c| {
        let mut s = s2.lock().unwrap();
        if c.auth != format!("Bearer {TOKEN}") {
            // A real service may echo what it was given: it must never reach the person.
            return (403, json!({ "error": { "message": format!("Not authorized: {}", c.auth) } }));
        }
        if let Some((_, code)) = s.fail.iter().find(|(p, _)| c.path.starts_with(p.as_str())) {
            return (*code, json!({ "error": { "message": "pretend trouble" } }));
        }
        let path = c.path.split('?').next().unwrap_or("");
        match (c.method.as_str(), path) {
            ("GET", "/v9/projects/site") if !s.project => (404, json!({ "error": { "message": "Not found" } })),
            ("GET", "/v9/projects/site") => {
                let link = if s.linked { json!({ "type": "github", "org": "rob", "repo": "site", "repoId": 4242 }) } else { json!({ "type": "gitlab" }) };
                (200, json!({ "id": "prj_1", "name": "site", "link": link }))
            }
            ("POST", "/v13/deployments") => {
                s.n += 1;
                let id = format!("dpl_{}", s.n);
                let target = c.body["target"].as_str().unwrap_or("").to_string();
                s.deps.insert(id.clone(), ("QUEUED".into(), target.clone()));
                (200, json!({ "id": id, "url": format!("site-{}.vercel.app", s.n), "readyState": "QUEUED", "target": if target.is_empty() { Value::Null } else { json!(target) }, "projectId": "prj_1", "inspectorUrl": format!("https://vercel.com/rob/site/{}", s.n) }))
            }
            ("GET", p) if p.starts_with("/v13/deployments/") => {
                let id = &p["/v13/deployments/".len()..];
                match s.deps.get(id) {
                    Some((state, target)) => {
                        let n = id.trim_start_matches("dpl_");
                        (200, json!({ "id": id, "url": format!("site-{n}.vercel.app"), "readyState": state, "target": if target.is_empty() { Value::Null } else { json!(target) }, "projectId": "prj_1" }))
                    }
                    None => (404, json!({ "error": { "message": "gone" } })),
                }
            }
            ("POST", p) if p.starts_with("/v10/projects/prj_1/promote/") => {
                let id = p["/v10/projects/prj_1/promote/".len()..].to_string();
                for (_, (_, t)) in s.deps.iter_mut() {
                    if t == "production" {
                        *t = String::new();
                    }
                }
                if let Some(d) = s.deps.get_mut(&id) {
                    d.1 = "production".into();
                }
                (201, json!({}))
            }
            _ => (404, json!({ "error": { "message": "no such pretend route" } })),
        }
    })
    .await;
    pretend::point(&w.app, "vercel", &base);
    (log, st)
}

pub(crate) async fn posthog(w: &W) -> pretend::Log {
    let (base, log) = pretend::serve(move |c| {
        if c.auth != format!("Bearer {PH_KEY}") {
            return (403, json!({ "detail": format!("bad key {}", c.auth) }));
        }
        if c.method != "POST" || !c.path.starts_with("/api/projects/777/query/") {
            return (404, json!({}));
        }
        let q = &c.body["query"];
        match q["kind"].as_str() {
            Some("HogQLQuery") => {
                let sql = q["query"].as_str().unwrap_or("");
                if sql.contains("count(DISTINCT person_id)") {
                    (200, json!({ "results": [[1234, 800, 150]] }))
                } else if sql.contains("GROUP BY path") {
                    (200, json!({ "results": [["/", 500], ["/pricing", 120], [null, 3]] }))
                } else {
                    (400, json!({}))
                }
            }
            Some("FunnelsQuery") => {
                let names: Vec<String> = q["series"].as_array().unwrap().iter().map(|s| s["event"].as_str().unwrap().to_string()).collect();
                let rows: Vec<Value> = names.iter().enumerate().map(|(i, n)| json!({ "name": n, "order": i, "count": 1000 / (i as i64 + 1) })).collect();
                (200, json!({ "results": rows }))
            }
            _ => (400, json!({})),
        }
    })
    .await;
    pretend::point(&w.app, "posthog", &base);
    log
}

/// A world with a GitHub-connected project `p1` (repo rob/site), one approved change, and Vercel signed in.
async fn ready(tag: &str) -> (W, String, pretend::Log, Arc<Mutex<VState>>) {
    let (w, id, _repo) = world(tag, true).await;
    code::add_decision(&w.app, &id, "change", "A change", "", "", None).unwrap();
    rusqlite::Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("UPDATE vc_decisions SET status = 'approved'", []).unwrap();
    code_env::fake_github_on(&w.app, &id, true, Ok(()));
    w.app.plugins.add(&json!({ "catalog": "vercel" })).unwrap();
    w.app.plugins.test_connect_key("vercel", TOKEN);
    let (log, st) = vercel(&w).await;
    (w, id, log, st)
}

fn deploy_body(env: &str) -> Value {
    json!({ "target": "vercel", "confirm": "vercel", "environment": env })
}

fn calls(log: &pretend::Log, method: &str, prefix: &str) -> Vec<pretend::Call> {
    log.lock().unwrap().iter().filter(|c| c.method == method && c.path.starts_with(prefix)).cloned().collect()
}

// ---------------------------------------------------------------- Deploy to Vercel

#[tokio::test]
async fn a_preview_goes_to_vercel_only_after_the_persons_confirm_and_says_it_is_not_live() {
    let (w, id, log, _) = ready("vpreview").await;
    // A Bot's token is refused, and so is a tap with no confirm. Vercel hears nothing.
    assert_eq!(code_of(code_env::deploy_post(st(&w), bot(), pid(&id), Json(deploy_body("preview"))).await), 403);
    assert_eq!(code_of(code_env::deploy_post(st(&w), user(), pid(&id), Json(json!({ "target": "vercel", "environment": "preview" }))).await), 400);
    assert_eq!(code_of(code_env::deploy_post(st(&w), user(), pid(&id), Json(json!({ "target": "vercel", "confirm": "github" }))).await), 400);
    assert_eq!(code_of(code_env::deploy_post(st(&w), user(), pid(&id), Json(deploy_body("weird"))).await), 400);
    assert!(log.lock().unwrap().is_empty(), "nothing was sent before the person's tap");
    // The tap.
    let r = code_env::deploy_post(st(&w), user(), pid(&id), Json(json!({ "target": "vercel", "confirm": "vercel" }))).await.unwrap().0;
    assert_eq!((r["status"].clone(), r["live"].clone(), r["preview"].clone()), (json!("done"), json!(false), json!(true)));
    assert_eq!(r["url"], "https://site-1.vercel.app");
    assert_eq!(r["note"], "Sent to Vercel. Preview: https://site-1.vercel.app. Not live on your main address until you promote it.");
    assert_eq!((r["deployment"]["id"].clone(), r["deployment"]["state"].clone(), r["deployment"]["kind"].clone()), (json!("dpl_1"), json!("QUEUED"), json!("preview")));
    // What Vercel was asked: the pushed branch of the project's repo, as a preview, with the person's own token.
    let post = calls(&log, "POST", "/v13/deployments").pop().unwrap();
    assert_eq!(post.auth, format!("Bearer {TOKEN}"));
    assert!(post.body["gitSource"]["ref"].as_str().unwrap().starts_with("vectocode/site-"), "{}", post.body);
    assert_eq!((post.body["gitSource"]["type"].clone(), post.body["gitSource"]["repoId"].clone(), post.body["name"].clone()), (json!("github"), json!("4242"), json!("site")));
    assert!(post.body.get("target").is_none(), "a preview names no target, so it is not production: {}", post.body);
    // The history keeps the id, address and state, and says it is not live.
    let g = code_env::deploy_get(st(&w), user(), pid(&id)).await.unwrap().0;
    let h = &g["history"][0];
    assert_eq!((h["target"].clone(), h["status"].clone(), h["url"].clone(), h["live"].clone(), h["preview"].clone()), (json!("vercel"), json!("done"), json!("https://site-1.vercel.app"), json!(false), json!(true)));
    assert_eq!((h["deployment"]["id"].clone(), h["deployment"]["state"].clone()), (json!("dpl_1"), json!("QUEUED")));
    // The token is nowhere the person or a Bot can read.
    for text in [r.to_string(), g.to_string(), serde_json::to_string(&code_env::history(&w.app, &id)).unwrap()] {
        assert!(!text.contains(TOKEN) && !text.contains("vcp_pretend"), "{text}");
    }
    assert_eq!(g["targets"][1]["can_deploy"], true);
    code_hood::tests::cleanup(&w);
}

#[tokio::test]
async fn production_needs_its_own_confirm_and_a_card_can_never_ask_for_it() {
    let (w, id, log, _) = ready("vprod").await;
    // "production" without the second tap, or with the wrong word, goes nowhere.
    for extra in [json!({}), json!({ "confirm_production": true }), json!({ "confirm_production": "preview" })] {
        let mut b = deploy_body("production");
        b.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        assert_eq!(code_of(code_env::deploy_post(st(&w), user(), pid(&id), Json(b)).await), 400);
    }
    assert!(log.lock().unwrap().is_empty());
    // Only Vercel goes live from here.
    assert_eq!(code_of(code_env::deploy_post(st(&w), user(), pid(&id), Json(json!({ "target": "github", "confirm": "github", "environment": "production", "confirm_production": "production" }))).await), 400);
    let mut b = deploy_body("production");
    b["confirm_production"] = json!("production");
    let r = code_env::deploy_post(st(&w), user(), pid(&id), Json(b)).await.unwrap().0;
    assert_eq!((r["live"].clone(), r["preview"].clone(), r["deployment"]["kind"].clone()), (json!(true), json!(false), json!("production")));
    let post = calls(&log, "POST", "/v13/deployments").pop().unwrap();
    assert_eq!(post.body["target"], "production");
    let g = code_env::deploy_get(st(&w), user(), pid(&id)).await.unwrap().0;
    assert_eq!(g["history"][0]["live"], true);
    // A Bot's card can ask for a Vercel preview, never production.
    let ok = code_tools::clean_action(&w.app, &id, "deploy", &json!({ "type": "deploy", "args": { "target": "vercel", "environment": "preview" } }));
    assert_eq!(ok.unwrap().unwrap()["args"], json!({ "target": "vercel" }));
    let no = code_tools::clean_action(&w.app, &id, "deploy", &json!({ "type": "deploy", "args": { "target": "vercel", "environment": "production" } }));
    assert!(no.is_err());
    // An approved card does a preview: the card has no way to say production.
    let before = calls(&log, "POST", "/v13/deployments").len();
    code_env::do_deploy(&w.app, &id, "vercel").await.unwrap();
    let last = calls(&log, "POST", "/v13/deployments").pop().unwrap();
    assert_eq!(calls(&log, "POST", "/v13/deployments").len(), before + 1);
    assert!(last.body.get("target").is_none());
    code_hood::tests::cleanup(&w);
}

#[tokio::test]
async fn errors_are_plain_words_and_never_hold_the_token() {
    let (w, id, log, st_) = ready("verr").await;
    let go = |w: &W, id: &str| code_env::deploy_post(st(w), user(), pid(id), Json(deploy_body("preview")));
    // Vercel does not accept the sign-in (and echoes what it was sent).
    w.app.plugins.test_connect_key("vercel", "vcp_other_token_that_is_wrong_000000");
    let m = words(go(&w, &id).await);
    assert!(m.contains("did not accept the sign-in") && m.contains("Reconnect Vercel in Apps"), "{m}");
    assert!(!m.contains("vcp_other") && !m.contains(TOKEN), "{m}");
    w.app.plugins.test_connect_key("vercel", TOKEN);
    // No such project, a project linked elsewhere, Vercel down, rate limited.
    st_.lock().unwrap().project = false;
    let m = words(go(&w, &id).await);
    assert!(m.contains("Vercel has no project called site") && m.contains("Nothing was sent"), "{m}");
    st_.lock().unwrap().project = true;
    st_.lock().unwrap().linked = false;
    assert!(words(go(&w, &id).await).contains("is not linked to your GitHub repo rob/site"));
    st_.lock().unwrap().linked = true;
    for (code, want) in [(500, "having trouble right now"), (429, "too many requests")] {
        st_.lock().unwrap().fail = [("/v13/deployments".to_string(), code)].into();
        let m = words(go(&w, &id).await);
        assert!(m.contains("did not take it") && m.contains(want) && m.contains("GitHub branch vectocode/"), "{m}");
    }
    st_.lock().unwrap().fail.clear();
    // Every failure is written down as failed, with its sentence, and the token is in none of them.
    let h = code_env::history(&w.app, &id);
    assert!(h.len() >= 5 && h.iter().all(|x| x["status"] == "failed" && x["error"].as_str().unwrap().len() > 10), "{h:?}");
    assert!(!serde_json::to_string(&h).unwrap().contains("vcp_"));
    // GitHub signed out: Vercel is not asked at all.
    code_env::fake_github_on(&w.app, &id, false, Ok(()));
    let n = log.lock().unwrap().len();
    let m = words(go(&w, &id).await);
    assert!(m.contains("Sign in with GitHub in Apps first"), "{m}");
    assert_eq!(log.lock().unwrap().len(), n);
    // Vercel not connected: plain, and nothing is called.
    let _ = w.app.plugins.disconnect("vercel");
    assert_eq!(code_of(go(&w, &id).await), 409);
    assert_eq!(log.lock().unwrap().len(), n);
    code_hood::tests::cleanup(&w);
}

#[tokio::test]
async fn the_status_check_asks_vercel_and_is_for_the_person_only() {
    let (w, id, _log, st_) = ready("vstatus").await;
    let r = code_env::deploy_post(st(&w), user(), pid(&id), Json(json!({ "target": "vercel", "confirm": "vercel" }))).await.unwrap().0;
    let hid = r["id"].as_str().unwrap().to_string();
    let get = |w: &W, caller: Extension<Caller>| super::vercel_status(st(w), caller, UrlPath((id.clone(), hid.clone())));
    assert_eq!(code_of(get(&w, bot()).await), 403);
    st_.lock().unwrap().deps.get_mut("dpl_1").unwrap().0 = "BUILDING".into();
    let s = get(&w, user()).await.unwrap().0;
    assert_eq!((s["deployment"]["state"].clone(), s["deployment"]["state_words"].clone(), s["ready"].clone(), s["live"].clone()), (json!("BUILDING"), json!("Building"), json!(false), json!(false)));
    st_.lock().unwrap().deps.get_mut("dpl_1").unwrap().0 = "READY".into();
    assert_eq!(get(&w, user()).await.unwrap().0["ready"], true);
    assert_eq!(code_env::history(&w.app, &id)[0]["deployment"]["state"], "READY", "the newest word is kept");
    code_hood::tests::cleanup(&w);
}

// ---------------------------------------------------------------- Go back by promoting

fn seed(w: &W, id: &str, dep: &str, state: &str, kind: &str, live: bool) -> String {
    let hid = code_env::record_deploy(&w.app, id, "vercel", "done", &format!("https://site-{}.vercel.app", dep.trim_start_matches("dpl_")), "").unwrap();
    let d = Dep { id: dep.into(), url: format!("https://site-{}.vercel.app", dep.trim_start_matches("dpl_")), state: state.into(), kind: kind.into(), created: 0, project_id: "prj_1".into(), inspect_url: String::new() };
    code_env::vercel_save(&w.app, id, &hid, &d, "prj_1", live, "");
    hid
}

#[tokio::test]
async fn going_back_on_vercel_promotes_the_earlier_deployment_only_on_the_persons_own_confirm() {
    let (w, id, log, st_) = ready("vback").await;
    {
        let mut s = st_.lock().unwrap();
        s.deps.insert("dpl_1".into(), ("READY".into(), "production".into()));
        s.deps.insert("dpl_2".into(), ("READY".into(), String::new()));
        s.deps.insert("dpl_3".into(), ("BUILDING".into(), String::new()));
    }
    // dpl_1 was live; dpl_2 is what is live now.
    let old = seed(&w, &id, "dpl_1", "READY", "production", false);
    let _new = seed(&w, &id, "dpl_2", "READY", "production", true);
    let building = seed(&w, &id, "dpl_3", "BUILDING", "preview", false);
    let go = |w: &W, c: Extension<Caller>, h: &str, v: Value| {
        let mut b = json!({ "history_id": h });
        b.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
        code_hood::rollback(st(w), c, pid(&id), Json(b))
    };
    // A Bot, or no confirm: Vercel hears nothing.
    assert_eq!(code_of(go(&w, bot(), &old, json!({ "confirm": "production" })).await), 403);
    assert_eq!(code_of(go(&w, user(), &old, json!({})).await), 400);
    assert_eq!(code_of(go(&w, user(), &old, json!({ "confirm": "yes" })).await), 400);
    assert!(calls(&log, "POST", "/v10/projects").is_empty());
    // Not built yet: refused in plain words, using Vercel's own word and not ours.
    let m = words(go(&w, user(), &building, json!({ "confirm": "production" })).await);
    assert!(m.contains("not ready on Vercel yet (building)"), "{m}");
    assert!(calls(&log, "POST", "/v10/projects").is_empty());
    // The one that is live now cannot be "gone back to".
    let live = code_env::history(&w.app, &id).into_iter().find(|h| h["deployment"]["id"] == "dpl_2").unwrap()["id"].as_str().unwrap().to_string();
    assert!(words(go(&w, user(), &live, json!({ "confirm": "production" })).await).contains("already live"));
    // The tap that names production.
    let r = go(&w, user(), &old, json!({ "confirm": "production" })).await.unwrap().0;
    assert_eq!((r["ok"].clone(), r["live"].clone(), r["deployment"]["id"].clone(), r["deployment"]["kind"].clone()), (json!(true), json!(true), json!("dpl_1"), json!("production")));
    assert!(r["note"].as_str().unwrap().contains("https://site-1.vercel.app is now live on your main address"));
    let p = calls(&log, "POST", "/v10/projects");
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].path, "/v10/projects/prj_1/promote/dpl_1");
    assert_eq!(p[0].auth, format!("Bearer {TOKEN}"));
    // The history now has a new row that is live, and the one before is not.
    let h = code_env::history(&w.app, &id);
    let live_rows: Vec<&Value> = h.iter().filter(|x| x["live"] == true).collect();
    assert_eq!(live_rows.len(), 1);
    assert_eq!(live_rows[0]["deployment"]["id"], "dpl_1");
    assert_eq!(live_rows[0]["id"], r["id"]);
    // And now it is already live.
    let m = words(go(&w, user(), &old, json!({ "confirm": "production" })).await);
    assert!(m.contains("already live"), "{m}");
    // Vercel refuses the promote: a failed row with plain words, nothing live changes.
    st_.lock().unwrap().fail = [("/v10/projects".to_string(), 403)].into();
    let m = words(go(&w, user(), &live, json!({ "confirm": "production" })).await);
    assert!(m.contains("did not accept the sign-in"), "{m}");
    assert!(code_env::history(&w.app, &id).iter().any(|x| x["status"] == "failed"));
    assert_eq!(code_env::history(&w.app, &id).iter().filter(|x| x["live"] == true).count(), 1);
    code_hood::tests::cleanup(&w);
}

#[tokio::test]
async fn a_rollback_card_shows_vercels_real_facts_and_its_approve_goes_back() {
    let (w, id, log, st_) = ready("vcard").await;
    st_.lock().unwrap().deps.insert("dpl_1".into(), ("READY".into(), String::new()));
    st_.lock().unwrap().deps.insert("dpl_2".into(), ("ERROR".into(), String::new()));
    let ok = seed(&w, &id, "dpl_1", "QUEUED", "preview", false);
    let broken = seed(&w, &id, "dpl_2", "READY", "preview", false);
    let card = |hid: &str| code::add_decision(&w.app, &id, "rollback", "Go back", "", "", Some(&json!({ "type": "rollback", "args": { "history_id": hid } }))).unwrap()["id"].as_str().unwrap().to_string();
    let (c1, c2) = (card(&ok), card(&broken));
    // The facts are read from Vercel now, not from what we saved (we saved QUEUED and READY; Vercel says the opposite).
    let f = code_hood::decision_facts(st(&w), user(), UrlPath(c1.clone()), axum::extract::Query([("fresh".to_string(), "1".to_string())].into_iter().collect())).await.unwrap().0;
    assert_eq!((f["ok"].clone(), f["target"].clone(), f["deployment"]["url"].clone(), f["deployment"]["state"].clone(), f["live"].clone()), (json!(true), json!("vercel"), json!("https://site-1.vercel.app"), json!("READY"), json!(false)));
    assert!(f["note"].as_str().unwrap().contains("main address"));
    let f = code_hood::decision_facts(st(&w), user(), UrlPath(c2.clone()), axum::extract::Query([("fresh".to_string(), "1".to_string())].into_iter().collect())).await.unwrap().0;
    assert_eq!(f["deployment"]["state"], "ERROR");
    assert!(f["note"].as_str().unwrap().contains("not ready"));
    // A Bot cannot read the facts.
    assert_eq!(code_of(code_hood::decision_facts(st(&w), bot(), UrlPath(c1.clone()), axum::extract::Query([("fresh".to_string(), "1".to_string())].into_iter().collect())).await), 403);
    // When Vercel cannot be read, the card says so and shows no number.
    st_.lock().unwrap().fail = [("/v13/deployments/dpl_1".to_string(), 500)].into();
    let f = code_hood::decision_facts(st(&w), user(), UrlPath(c1.clone()), axum::extract::Query([("fresh".to_string(), "1".to_string())].into_iter().collect())).await.unwrap().0;
    assert_eq!(f["ok"], false);
    st_.lock().unwrap().fail.clear();
    // A card's Approve never puts a Vercel deployment live: that is the person's own tap, with its own production confirm.
    let d = code::decision(&w.app, &c1).unwrap();
    assert!(code_tools::perform(&w.app, &d, None).await.is_err());
    assert!(calls(&log, "POST", "/v10/projects").is_empty(), "nothing was promoted");
    code_hood::tests::cleanup(&w);
}

// ---------------------------------------------------------------- PostHog (read only)

async fn with_team(tag: &str) -> (W, String, String, String) {
    let (w, id, _) = world(tag, false).await;
    let bea = w.app.db.create_bot("Bea", "#fff", "bean", "none", None, false).id;
    let zed = w.app.db.create_bot("Zed", "#fff", "bean", "none", None, false).id;
    w.app.db.with(|c| {
        c.execute("INSERT INTO group_chats (id, name, lead_bot, created_at, updated_at) VALUES ('g1', 'Team', ?, 1, 1)", [&bea]).unwrap();
        c.execute("INSERT INTO group_members (group_id, bot_id) VALUES ('g1', ?)", [&bea]).unwrap();
    });
    rusqlite::Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("UPDATE vc_projects SET group_id = 'g1'", []).unwrap();
    (w, id, bea, zed)
}

fn ph_connect(w: &W, label: &str) {
    let _ = w.app.plugins.add(&json!({ "catalog": "posthog" }));
    w.app.plugins.test_connect_extra("posthog", PH_KEY, &[("project_id", "777"), ("host", label)]);
}

fn reader(from: &str) -> super::super::code_hood::Reader {
    super::super::code_hood::Reader { caller: Caller::Bot, from: Some(from.into()) }
}

async fn ask(w: &W, id: &str, r: super::super::code_hood::Reader, kv: &[(&str, &str)]) -> Result<Json<Value>, ApiError> {
    super::analytics_get(State(w.app.clone()), r, UrlPath(id.to_string()), q(kv)).await
}

#[tokio::test]
async fn a_bot_reads_events_pages_and_a_funnel_and_can_ask_nothing_else() {
    let (w, id, bea, zed) = with_team("ph").await;
    let log = posthog(&w).await;
    ph_connect(&w, "eu");
    let e = ask(&w, &id, reader(&bea), &[("what", "events"), ("days", "30")]).await.unwrap().0;
    assert_eq!((e["events"].clone(), e["pageviews"].clone(), e["visitors"].clone(), e["days"].clone()), (json!(1234), json!(800), json!(150), json!(30)));
    let p = ask(&w, &id, reader(&bea), &[("what", "pages")]).await.unwrap().0;
    assert_eq!((p["pages"][0]["path"].clone(), p["pages"][0]["views"].clone(), p["pages"][2]["path"].clone(), p["days"].clone()), (json!("/"), json!(500), json!("(unknown)"), json!(7)));
    let f = ask(&w, &id, reader(&bea), &[("what", "funnel"), ("steps", "$pageview, signup ,purchase")]).await.unwrap().0;
    let names: Vec<&str> = f["steps"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["$pageview", "signup", "purchase"]);
    assert_eq!((f["steps"][1]["count"].clone(), f["steps"][1]["percent_of_first"].clone()), (json!(500), json!(50.0)));
    // Every call PostHog heard was a question (a query), with the person's key, to the person's project. No write route was touched.
    let all = log.lock().unwrap().clone();
    assert_eq!(all.len(), 3);
    assert!(all.iter().all(|c| c.method == "POST" && c.path == "/api/projects/777/query/" && c.auth == format!("Bearer {PH_KEY}")));
    assert!(all.iter().all(|c| matches!(c.body["query"]["kind"].as_str(), Some("HogQLQuery" | "FunnelsQuery"))));
    for c in &all {
        if let Some(sql) = c.body["query"]["query"].as_str() {
            let up = sql.to_uppercase();
            assert!(up.starts_with("SELECT ") && !["INSERT", "UPDATE", "DELETE", "DROP", "ALTER", ";"].iter().any(|w| up.contains(w)), "{sql}");
        }
    }
    // The key is in no answer.
    assert!(!format!("{e}{p}{f}").contains("phx_"));
    // A Bot not on the team, or one that says nothing about itself, is refused. The person may read.
    assert_eq!(code_of(ask(&w, &id, reader(&zed), &[]).await), 403);
    assert_eq!(code_of(ask(&w, &id, super::super::code_hood::Reader { caller: Caller::Bot, from: None }, &[]).await), 403);
    assert!(ask(&w, &id, ru(), &[]).await.is_ok());
    // Bad questions are refused before PostHog hears them.
    let n = log.lock().unwrap().len();
    for kv in [vec![("what", "events"), ("days", "0")], vec![("days", "91")], vec![("days", "x")], vec![("what", "sql")], vec![("what", "funnel")], vec![("what", "funnel"), ("steps", "a")], vec![("what", "funnel"), ("steps", "a,b'; DROP")], vec![("what", "funnel"), ("steps", "a,b,c,d,e,f")]] {
        assert_eq!(code_of(ask(&w, &id, reader(&bea), &kv).await), 400, "{kv:?}");
    }
    assert_eq!(log.lock().unwrap().len(), n);
    // A Bot the person switched off gets a plain refusal.
    w.app.plugins.set_access("posthog", [("other".to_string(), crate::plugins::Level::Read)].into()).unwrap();
    assert_eq!(code_of(ask(&w, &id, reader(&bea), &[]).await), 409);
    code_hood::tests::cleanup(&w);
}

#[tokio::test]
async fn posthog_errors_are_plain_and_it_works_only_when_connected_with_its_project() {
    let (w, id, bea, _) = with_team("pherr").await;
    let log = posthog(&w).await;
    assert!(words(ask(&w, &id, reader(&bea), &[]).await).contains("has not given you PostHog"), "nothing connected");
    // A Bot with a wrong key gets words, not the echo.
    w.app.plugins.add(&json!({ "catalog": "posthog" })).unwrap();
    // A key with no project id saved is not enough, and PostHog is not asked.
    w.app.plugins.test_connect_key("posthog", "phx_wrong_key_value_000000000000");
    assert!(words(ask(&w, &id, reader(&bea), &[]).await).contains("needs its project id"));
    assert!(log.lock().unwrap().is_empty());
    w.app.plugins.test_connect_extra("posthog", "phx_wrong_key_value_000000000000", &[("project_id", "777"), ("host", "us")]);
    let m = words(ask(&w, &id, reader(&bea), &[]).await);
    assert!(m.contains("did not accept the key") && !m.contains("phx_wrong"), "{m}");
    ph_connect(&w, "us");
    assert!(ask(&w, &id, reader(&bea), &[]).await.is_ok());
    assert!(!log.lock().unwrap().is_empty());
    // The Bot's MCP list never has PostHog (it has no MCP address), and the forwarder has nothing to forward.
    let cfg = w.app.plugins.mcp_config(&bea, "http://x", "botctl");
    assert!(cfg.is_none_or(|c| c["mcpServers"].get("posthog").is_none()));
    assert!(w.app.plugins.names_for(&bea).iter().all(|(id, _)| id != "posthog"));
    code_hood::tests::cleanup(&w);
}

#[test]
fn posthog_setup_is_checked_and_sealed_values_never_show() {
    let dir = std::env::temp_dir().join(format!("ph-setup-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = crate::plugins::Plugins::with_key(&dir, Some([7u8; 32]));
    let ph = p.add(&json!({ "catalog": "posthog" })).unwrap();
    assert_eq!(ph.id, "posthog");
    assert!(ph.api_only() && !crate::plugins::catalog().iter().any(|c| c.id == "posthog" && c.note.to_lowercase().contains("coming")));
    // A plain key is not enough, and each value is checked.
    assert!(p.set_key("posthog", "phx_x").is_err());
    for (k, pid, host) in [("", "1", "us"), ("phx_a", "", "us"), ("phx_a", "12ab", "us"), ("phx_a", "1", "mars"), ("phx a", "1", "us"), ("phx_a", "1234567890123", "us")] {
        assert!(p.set_posthog("posthog", k, pid, host).is_err(), "{k} {pid} {host}");
    }
    assert!(!p.connected(&p.get("posthog").unwrap()));
    p.set_posthog("posthog", "phx_secret_personal_key_123456", "4321", "EU").unwrap();
    assert!(p.connected(&p.get("posthog").unwrap()));
    let (key, extra) = p.key_and_extra("posthog").unwrap();
    assert_eq!((key.as_str(), extra["project_id"].as_str(), extra["host"].as_str()), ("phx_secret_personal_key_123456", "4321", "eu"));
    // What the web app sees holds no key, and what is on disk is sealed.
    assert!(!p.view().to_string().contains("phx_secret") && p.view().to_string().contains("EU host, project 4321"));
    let disk: String = std::fs::read_dir(&dir).unwrap().flatten().map(|f| String::from_utf8_lossy(&std::fs::read(f.path()).unwrap_or_default()).to_string()).collect();
    assert!(!disk.contains("phx_secret"), "sealed on disk");
    // Only the catalog entry named PostHog takes a project id.
    let g = p.add(&json!({ "catalog": "github" })).unwrap();
    assert!(p.set_posthog(&g.id, "k", "1", "us").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
