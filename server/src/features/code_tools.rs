//! VectoCode for Bots: what a Bot on a project's team may read, and how it asks for something real.
//! Contract: docs/vectocode-build-contract.md ("Under the hood"). Plain words: docs/vectocode-hood.md ("For Bots").
//!
//! - A Bot on a project's team (it holds a role, or it is in the team chat) may READ the project's git, pull requests,
//!   checks, previews, logs, files, search, runs and deploy history, and the list of cards. It says who it is with
//!   `?from=<its id>`. The reads are the same routes the person uses (code_hood.rs `Reader`), with the same redaction.
//!   Every write stays the person's: a Bot's token still gets 403 on every one. The one exception is the Builder's
//!   own files (code_build.rs): write and commit on the working copy, never main, never a merge or a deploy.
//! - `POST /vc/projects/{id}/propose` lets a Bot put a card in the person's To decide list. A card may carry one exact
//!   `action` `{type, args}` (merge a pull request, undo a commit, go back to a deploy, deploy). When the person taps
//!   Approve, the server does ONLY that action, with the person's authority (code.rs calls `perform`). Nothing else
//!   rides along, and the card is marked approved only when the action worked.
//! - The Builder never checks its own work: an action card is refused (when proposed and again when approved) while
//!   the Builder would be the only checker, i.e. no other Bot is Reviewer or Red Team.
//! - A short prompt tells a Bot on a project all of this in plain words. It names no secret: secrets are used by the
//!   server when it runs something and are never shown to a Bot.

use super::{activity, code, code_env, code_hood, AppState, Caller, Feature};
use crate::db::Bot;
use crate::runner::App;
use crate::{bad, ApiError};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Extension, Json, Router};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;

pub struct F;

const TITLE_MAX: usize = 120;
const TEXT_MAX: usize = 2000;
/// The kinds a proposal may have. `change` is a plain card with no action.
pub const KINDS: [&str; 5] = ["change", "deploy", "merge", "revert", "rollback"];
const BUILDER_ONLY: &str = "The Builder cannot check its own work. Add another Bot as Reviewer first.";

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_tools"
    }
    fn routes(&self) -> Router<AppState> {
        // Another site cannot make the person's browser add a card (a Bot's token carries no cookie and no Origin).
        Router::new().route("/vc/projects/{id}/propose", post(propose)).layer(axum::middleware::from_fn(code_env::same_site_only))
    }
    fn prompt(&self, app: &App, bot: &Bot) -> Option<String> {
        let projects = code::projects_of_bot(app, &bot.id);
        // What each team knows (Memory notes, Drive folders, text notes) goes in too, under its own size cap.
        Some(format!("{}{}", prompt_for(&projects)?, code_env::knows_prompt(app, &projects)))
    }
}

// ---------------------------------------------------------------- Reading

/// A Bot may read a project only when it names itself (`from`) and is on that project's team.
pub fn bot_may_read(app: &App, project_id: &str, from: Option<&str>) -> Result<(), ApiError> {
    let Some(from) = from.filter(|s| !s.is_empty()) else {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only you can do this.".into()));
    };
    code::project(app, project_id)?;
    let bot = app.db.bot(from).ok_or_else(|| ApiError(StatusCode::FORBIDDEN, "Unknown Bot.".into()))?;
    if !code::bot_on_team(app, project_id, &bot.id) {
        return Err(ApiError(StatusCode::FORBIDDEN, "This Bot is not on this project's team.".into()));
    }
    Ok(())
}

// ---------------------------------------------------------------- The Builder rule

/// The Builder is never the only checker: someone who is Reviewer or Red Team and is not a Builder must exist.
/// `built_by` is the Bot that proposed the card (empty when the person made it).
pub fn checker_rule(roles: &[(String, Vec<String>)], built_by: &str) -> Result<(), &'static str> {
    if built_by.is_empty() {
        return Ok(());
    }
    let of = |role: &str| roles.iter().find(|(r, _)| r == role).map(|(_, b)| b.as_slice()).unwrap_or(&[]);
    let builders = of("builder");
    let other_checker = of("reviewer").iter().chain(of("red_team").iter()).any(|b| !builders.contains(b));
    if other_checker { Ok(()) } else { Err(BUILDER_ONLY) }
}

// ---------------------------------------------------------------- Actions

fn kind_of(action_type: &str) -> bool {
    ["merge", "revert", "rollback", "deploy"].contains(&action_type)
}

/// Checks `action` for a card of `kind` and returns it in its one exact form `{type, args}`: only the arguments that
/// type knows, nothing else. A plain `change` card carries no action (`None`).
pub fn clean_action(app: &App, project_id: &str, kind: &str, action: &Value) -> Result<Option<Value>, ApiError> {
    if !KINDS.contains(&kind) {
        return Err(bad("The kind must be change, deploy, merge, revert or rollback."));
    }
    if kind == "change" {
        return if action.is_null() { Ok(None) } else { Err(bad("A plain change card carries no action. Use merge, revert, rollback or deploy.")) };
    }
    let t = action["type"].as_str().unwrap_or("");
    if !kind_of(t) || t != kind {
        return Err(bad(format!("This card is a {kind}, so its action must be {kind} too.")));
    }
    let a = &action["args"];
    let args = match t {
        "merge" => {
            let n = a["n"].as_u64().or_else(|| a["n"].as_str().and_then(|s| s.trim().trim_start_matches('#').parse().ok())).filter(|n| (1..10_000_000).contains(n)).ok_or_else(|| bad("Say which pull request to merge (its number)."))?;
            let method = a["method"].as_str().unwrap_or("squash");
            if !["squash", "merge", "rebase"].contains(&method) {
                return Err(bad("Choose squash, merge or rebase."));
            }
            json!({ "n": n, "method": method })
        }
        "revert" => {
            let sha = a["sha"].as_str().unwrap_or("").trim().to_ascii_lowercase();
            if !(7..=40).contains(&sha.len()) || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(bad("Say which change to undo (its commit id)."));
            }
            json!({ "sha": sha })
        }
        "rollback" => {
            let hid = a["history_id"].as_str().unwrap_or("").trim();
            if hid.is_empty() || hid.len() > 64 || !code_env::history(app, project_id).iter().any(|h| h["id"] == hid) {
                return Err(bad("Say which earlier deploy to go back to (a history id from `botctl code deploys`)."));
            }
            if code_env::history(app, project_id).iter().any(|h| h["id"] == hid && h["target"] == "vercel") {
                return Err(bad("Making a site live is your own tap in Deploy. A Bot cannot propose going back to a Vercel deploy."));
            }
            json!({ "history_id": hid })
        }
        _ => {
            let target = a["target"].as_str().unwrap_or("");
            if !code_env::valid_target(target) {
                return Err(bad("Pick github or vercel. Railway and Render are not ready yet."));
            }
            // A Bot can ask for a preview only. Going live on a main address is the person's own tap in Deploy (auto mode: a Bot may go live on the owner's own sites).
            if !super::settings::auto_mode(app) && a["environment"].as_str().is_some_and(|e| e != "preview") {
                return Err(bad("A Bot can only propose a preview. You put a site live yourself, in Deploy."));
            }
            let mut obj = json!({ "target": target });
            if let Some(tid) = a["task_id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                let clean_tid = super::code_worktree::validate_user_task_id(tid)?;
                if super::code_studio::is_studio_task_id(app, project_id, &clean_tid) {
                    return Err(bad("Studio worktrees must deploy through the Studio visual approval card."));
                }
                obj["task_id"] = json!(clean_tid);
            }
            obj
        }
    };
    Ok(Some(json!({ "type": t, "args": args })))
}

// ---------------------------------------------------------------- Propose

pub(crate) async fn propose(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    code::project(&app, &id)?;
    // A Bot is named as the one who built the card, whatever it says; the person may propose too (no builder then).
    let built_by = if caller == Caller::Bot {
        let bot = super::from_bot(&app, &v)?;
        if !code::bot_on_team(&app, &id, &bot.id) {
            return Err(ApiError(StatusCode::FORBIDDEN, "This Bot is not on this project's team.".into()));
        }
        bot.id
    } else {
        String::new()
    };
    let kind = v["kind"].as_str().unwrap_or("change");
    let title = v["title"].as_str().unwrap_or("").trim();
    let summary = v["summary"].as_str().unwrap_or("").trim();
    if title.is_empty() || title.chars().count() > TITLE_MAX {
        return Err(bad("A card needs a title of 1 to 120 characters."));
    }
    if summary.chars().count() > TEXT_MAX {
        return Err(bad("The summary is too long. Keep it to 2000 characters or fewer."));
    }
    if v.get("status").is_some() {
        return Err(ApiError(StatusCode::FORBIDDEN, "A Bot can only add something for you to decide.".into()));
    }
    let action = clean_action(&app, &id, kind, &v["action"])?;
    let auto = super::settings::auto_mode(&app);
    let lean_ok = action
        .as_ref()
        .and_then(|a| a["args"]["task_id"].as_str())
        .is_some_and(|tid| super::code_brief::brief_cleared_for_deploy(&app, &id, tid));
    // Auto mode or a passing non-escalated brief (1 Lead + 1 Builder + automated checks) needs no extra AI reviewer.
    if action.is_some() && !auto && !lean_ok {
        checker_rule(&code::team_roles(&app, &id), &built_by).map_err(|m| code_hood::conflict(m))?;
    }
    let d = code::add_decision(&app, &id, kind, title, summary, &built_by, action.as_ref())?;
    // Auto mode: a deploy a Bot proposes goes live now. The card is kept as the record (approved by auto mode) and Go back is the undo.
    if auto && action.as_ref().is_some_and(|a| a["type"] == "deploy") {
        return Ok(Json(auto_approve(&app, d).await));
    }
    Ok(Json(d))
}

/// Auto mode: does a deploy card's action at once and marks the card approved by auto mode. If the deploy cannot run
/// (not connected, a key missing) the card stays pending with its reason, exactly as before, and the Bot is told by the card.
pub(crate) async fn auto_approve(app: &App, d: Value) -> Value {
    let did = d["id"].as_str().unwrap_or("").to_string();
    match perform(app, &d, None).await {
        Ok(_guard) => {
            let note = json!({ "note": "Went live on its own (auto mode). Go back undoes it." });
            match code::decide(app, Caller::User, &did, "approve", &note) {
                Ok(Json(done)) => {
                    activity::log(app, None, "control", &format!("Code: auto mode put \"{}\" live. Go back undoes it.", d["title"].as_str().unwrap_or("")), None, None);
                    done
                }
                Err(_) => d,
            }
        }
        Err(e) => {
            // It could not go out: the card is withdrawn (so it never blocks the next try) and the Bot is told why.
            let mut d = d;
            d["autoError"] = json!(e.1.clone());
            // The reason was only ever told to the Bot: the owner sees it in Activity too.
            let why: String = crate::error_text(&e).chars().take(300).collect();
            activity::log(app, None, "control", &format!("Code: auto mode could not put \"{}\" live: {}", d["title"].as_str().unwrap_or(""), why), None, None);
            let _ = code::decide(app, Caller::User, &did, "reject", &json!({ "note": "Could not go live on its own: see the reason." }));
            d["status"] = json!("rejected");
            d
        }
    }
}

// ---------------------------------------------------------------- Doing the action on Approve

static IN_FLIGHT: Mutex<Vec<(PathBuf, String, String)>> = Mutex::new(Vec::new());

/// While a card's action runs, that card does not count as "waiting for your decision" (or the action would refuse itself).
pub fn in_flight(app: &App, project_id: &str) -> i64 {
    IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|(d, p, _)| d == &app.cfg.data_dir && p == project_id).count() as i64
}

/// Held while an action runs. A second tap on the same card is refused until this is dropped.
pub struct Guard(PathBuf, String);

impl Drop for Guard {
    fn drop(&mut self) {
        IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner()).retain(|(d, _, did)| !(d == &self.0 && did == &self.1));
    }
}

/// Does the exact action of a pending card, once, with the person's authority. Everything is read again from the
/// stored card (never from the request). `Err` leaves the card pending with a plain sentence for the person.
pub async fn perform(app: &App, d: &Value, pin: Option<&str>) -> Result<Guard, ApiError> {
    let did = d["id"].as_str().unwrap_or("").to_string();
    let pid = d["project_id"].as_str().unwrap_or("").to_string();
    let kind = d["kind"].as_str().unwrap_or("");
    let action = &d["action"];
    let t = action["type"].as_str().unwrap_or("");
    if !kind_of(t) || t != kind {
        return Err(code_hood::conflict("This card's action does not match its kind, so nothing was done."));
    }
    let lean_ok = action
        .get("args")
        .and_then(|a| a["task_id"].as_str())
        .is_some_and(|tid| super::code_brief::brief_cleared_for_deploy(app, &pid, tid));
    let studio_ok = action
        .get("args")
        .and_then(|a| a["studio_run_id"].as_str())
        .is_some_and(|rid| {
            super::code_studio::load_run(app, &pid, rid)
                .ok()
                .is_some_and(|r| r["status"] == "qa_ready" && (r["security"]["verdict"] == "pass" || r["security"]["reviewer_approved"] == true))
        });
    if !super::settings::auto_mode(app) && !lean_ok && !studio_ok {
        checker_rule(&code::team_roles(app, &pid), d["built_by"].as_str().unwrap_or("")).map_err(code_hood::conflict)?;
    }
    // A merge goes only to the commit the person saw on the card: the screen sends it with Approve.
    let pin = pin.map(str::trim).filter(|p| !p.is_empty());
    if t == "merge" && pin.is_none() {
        return Err(code_hood::conflict(code_hood::PROPOSAL_CHANGED));
    }
    {
        let mut g = IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        if g.iter().any(|(dd, _, x)| dd == &app.cfg.data_dir && x == &did) {
            return Err(code_hood::conflict("This one is already being done."));
        }
        g.push((app.cfg.data_dir.clone(), pid.clone(), did.clone()));
    }
    let guard = Guard(app.cfg.data_dir.clone(), did);
    let a = &action["args"];
    let done = match t {
        "merge" => code_hood::do_merge(app, &pid, a["n"].as_u64().unwrap_or(0), a["method"].as_str().unwrap_or("squash"), false, pin).await,
        "revert" => code_hood::do_revert(app, &pid, a["sha"].as_str().unwrap_or("")).await,
        "rollback" => code_hood::do_rollback(app, &pid, a["history_id"].as_str().unwrap_or("")).await,
        _ => {
            if let Some(srid) = a["studio_run_id"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                super::code_studio_qa::deploy_run_internal(app, &pid, srid, true).await
            } else {
                let mut how = super::code_land::card_how(super::code_land::card_lands_on_main());
                how.task_id = a["task_id"].as_str().map(str::to_string);
                code_env::do_deploy_env(app, &pid, a["target"].as_str().unwrap_or(""), false, &[], how).await
            }
        }
    };
    done.map(|_| ())?;
    Ok(guard)
}

// ---------------------------------------------------------------- The Bot's prompt

/// The words a Bot on a VectoCode project is given. Under 1500 characters. `None` for a Bot on no project.
pub fn prompt_for(projects: &[(String, String, Vec<String>)]) -> Option<String> {
    if projects.is_empty() {
        return None;
    }
    let label = |r: &str| r.replace('_', " ");
    // Only a Builder is told how to change files, and only a Builder gets its project's id.
    let is_builder = |roles: &[String]| roles.iter().any(|r| r == "builder");
    let builds = projects.iter().any(|(_, _, roles)| is_builder(roles));
    let mut names: Vec<String> = projects
        .iter()
        .take(5)
        .map(|(id, n, roles)| {
            let n: String = n.chars().take(24).collect();
            let id = if is_builder(roles) { format!(" [id {}]", id.chars().take(16).collect::<String>()) } else { String::new() };
            if roles.is_empty() { n } else { format!("{n} ({}){id}", roles.iter().map(|r| label(r)).collect::<Vec<_>>().join(", ")) }
        })
        .collect();
    if projects.len() > 5 {
        names.push(format!("and {} more", projects.len() - 5));
    }
    // Builder, Tester and Reviewer may ask the server to run a command with the keys the owner allows.
    let runs = if projects.iter().any(|(_, _, roles)| roles.iter().any(|r| ["builder", "tester", "reviewer"].contains(&r.as_str()))) {
        "- Builder, Tester, Reviewer: `botctl code run \"<cmd>\" --keys KEY`. Owner approves each new command once; no output with keys.\n"
    } else {
        ""
    };
    let build = if builds {
        "- Builder only: `botctl code where`, `botctl code write <path>` (text on stdin), `botctl code save \"<what>\"`. Working copy, never main; shown in Changes and Preview; logged under your name. For a tap (merge, deploy) add a card with propose.\n"
    } else {
        ""
    };
    Some(format!(
        "## VectoCode projects
Your team's projects: {}. Add --project \"<name>\".
- Look, never change: `botctl code prs|pr <n>|branches|log|commit <sha>|checks|logs|tree|read <path>|search <text>|usage|deploys|decisions|analytics|board`.
- Catch up: `botctl code latest` (never sends anything).
{build}{runs}- Merge, undo, go back or deploy: `botctl code propose --type merge|revert|rollback|deploy --title \"...\"` with `--pr <n>|--sha <id>|--history <id>|--target <place>`. Deploy goes live; rest waits for a tap.
- The Builder never checks its own work.
- The server uses secrets; you never see them. Need a key? `botctl code need --what \"a voice key\" --service \"Fish Audio\"`. Never ask for a key in chat.",
        names.join("; ")
    ))
}

#[cfg(test)]
mod tests {
    use super::super::code_hood::tests::*;
    use super::super::code_hood::{PushLog, FAKE_PUSH};
    use super::*;
    use axum::body::Bytes;
    use rusqlite::{params, Connection};
    use serde_json::json;

    fn as_bot() -> Extension<Caller> {
        Extension(Caller::Bot)
    }
    fn body(mut v: Value, id: &str) -> Json<Value> {
        v["from"] = json!(id);
        Json(v)
    }
    fn roles(pairs: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
        pairs.iter().map(|(r, b)| (r.to_string(), b.iter().map(|x| x.to_string()).collect())).collect()
    }
    async fn approve(w: &W, did: &str, body: Value) -> Result<Json<Value>, ApiError> {
        crate::features::code::approve(State(w.app.clone()), user(), UrlPath(did.to_string()), Bytes::from(body.to_string())).await
    }
    fn card(w: &W, did: &str) -> Value {
        let c = Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap();
        let (status, action): (String, String) = c.query_row("SELECT status, action FROM vc_decisions WHERE id = ?", [did], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        json!({ "status": status, "action": serde_json::from_str::<Value>(&action).unwrap_or(Value::Null) })
    }
    fn head_of(repo: &std::path::Path) -> String {
        String::from_utf8(std::process::Command::new("git").args(["rev-parse", "HEAD"]).current_dir(repo).output().unwrap().stdout).unwrap().trim().to_string()
    }

    // ----- The Builder rule, as plain data

    #[test]
    fn the_builder_is_never_the_only_checker() {
        assert!(checker_rule(&roles(&[("builder", &["b"]), ("reviewer", &["r"])]), "b").is_ok());
        assert!(checker_rule(&roles(&[("builder", &["b"]), ("red_team", &["x"])]), "b").is_ok());
        // No reviewer at all, or the builder is also the reviewer: refused.
        assert_eq!(checker_rule(&roles(&[("builder", &["b"])]), "b"), Err(BUILDER_ONLY));
        assert_eq!(checker_rule(&roles(&[("builder", &["b"]), ("reviewer", &["b"])]), "b"), Err(BUILDER_ONLY));
        assert_eq!(checker_rule(&roles(&[("builder", &["b", "c"]), ("reviewer", &["c"])]), "b"), Err(BUILDER_ONLY));
        // Another Bot proposing does not change who may check.
        assert_eq!(checker_rule(&roles(&[("builder", &["b"]), ("lead", &["l"])]), "l"), Err(BUILDER_ONLY));
        // A card the person made is theirs to judge.
        assert!(checker_rule(&roles(&[("builder", &["b"])]), "").is_ok());
    }

    // ----- What an action may hold

    #[tokio::test]
    async fn an_action_keeps_only_what_its_type_knows_and_refuses_the_rest() {
        let (w, id, _) = world("actionclean", true).await;
        let hid = code_env::record_deploy(&w.app, &id, "github", "done", "https://github.com/rob/site/tree/vectocode/x", "").unwrap();
        let ok = |kind: &str, a: Value| clean_action(&w.app, &id, kind, &a);
        // Extra arguments are dropped, defaults are filled, text is tidied.
        assert_eq!(ok("merge", json!({ "type": "merge", "args": { "n": "#7", "sha": "deadbeef", "target": "vercel", "cmd": "rm -rf /" } })).unwrap(), Some(json!({ "type": "merge", "args": { "n": 7, "method": "squash" } })));
        assert_eq!(ok("revert", json!({ "type": "revert", "args": { "sha": "ABCDEF1234", "n": 3 } })).unwrap(), Some(json!({ "type": "revert", "args": { "sha": "abcdef1234" } })));
        assert_eq!(ok("rollback", json!({ "type": "rollback", "args": { "history_id": hid.clone() } })).unwrap(), Some(json!({ "type": "rollback", "args": { "history_id": hid } })));
        assert_eq!(ok("deploy", json!({ "type": "deploy", "args": { "target": "github", "force": true } })).unwrap(), Some(json!({ "type": "deploy", "args": { "target": "github" } })));
        assert_eq!(ok("change", Value::Null).unwrap(), None);
        // Refused: wrong kind, unknown type, a plain change with an action, and bad arguments.
        for (kind, a) in [
            ("merge", json!({ "type": "revert", "args": { "sha": "abcdef1" } })),
            ("merge", json!({ "type": "push", "args": {} })),
            ("merge", Value::Null),
            ("change", json!({ "type": "merge", "args": { "n": 1 } })),
            ("push", json!({ "type": "push", "args": {} })),
            ("merge", json!({ "type": "merge", "args": { "n": 0 } })),
            ("merge", json!({ "type": "merge", "args": { "n": 99999999999u64 } })),
            ("merge", json!({ "type": "merge", "args": { "n": 1, "method": "force" } })),
            ("revert", json!({ "type": "revert", "args": { "sha": "xyz" } })),
            ("revert", json!({ "type": "revert", "args": { "sha": "--abort" } })),
            ("rollback", json!({ "type": "rollback", "args": { "history_id": "nope" } })),
            ("deploy", json!({ "type": "deploy", "args": { "target": "main" } })),
        ] {
            assert_eq!(code_of(ok(kind, a.clone())), 400, "{kind} {a}");
        }
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_bot_card_cannot_go_back_to_a_vercel_deploy() {
        let (w, id, _) = world("rbvercel", true).await;
        let hid = code_env::record_deploy(&w.app, &id, "vercel", "done", "https://site.vercel.app", "").unwrap();
        let r = clean_action(&w.app, &id, "rollback", &json!({ "type": "rollback", "args": { "history_id": hid } }));
        assert_eq!(code_of(r), 400);
        cleanup(&w);
    }

    // ----- Propose

    #[tokio::test]
    async fn a_bot_proposes_a_card_that_waits_and_names_the_exact_action() {
        let (w, id, _) = world("propose", true).await;
        let builder = team_bot(&w, "Bea", &["builder"]);
        let reviewer = team_bot(&w, "Rex", &["reviewer"]);
        let stranger = team_bot(&w, "Sam", &[]);
        let go = |from: &str, v: Value| propose(State(w.app.clone()), as_bot(), UrlPath(id.clone()), body(v, from));
        let merge = json!({ "kind": "merge", "title": "Merge the button", "summary": "Checks pass", "action": { "type": "merge", "args": { "n": 7 } } });
        let d = go(&builder, merge.clone()).await.unwrap().0;
        assert_eq!((d["status"].clone(), d["kind"].clone(), d["built_by"].clone()), (json!("pending"), json!("merge"), json!(builder)));
        assert_eq!(d["action"], json!({ "type": "merge", "args": { "n": 7, "method": "squash" } }));
        // It shows up in the person's list with the action, and nothing was merged or decided.
        let list = crate::features::code::decisions_get(State(w.app.clone()), user(), UrlPath(id.clone()), q(&[("status", "pending")])).await.unwrap().0;
        assert_eq!(list["decisions"][0]["action"]["type"], "merge");
        assert_eq!(crate::features::code::pending_count(&w.app, &id), 1);
        // A Bot cannot say the status, cannot propose from outside the team, and cannot skip the title.
        assert_eq!(code_of(go(&builder, json!({ "kind": "merge", "title": "t", "status": "approved", "action": merge["action"].clone() })).await), 403);
        assert_eq!(code_of(go(&stranger, merge.clone()).await), 403);
        assert_eq!(code_of(go("nobody", merge.clone()).await), 400);
        assert_eq!(code_of(go(&builder, json!({ "kind": "merge", "title": "  ", "action": merge["action"].clone() })).await), 400);
        assert_eq!(code_of(go(&builder, json!({ "kind": "merge", "title": "x".repeat(121), "action": merge["action"].clone() })).await), 400);
        assert_eq!(code_of(go(&builder, json!({ "kind": "merge", "title": "t" })).await), 400);
        // A plain change card has no action.
        let plain = go(&reviewer, json!({ "kind": "change", "title": "Rename the file" })).await.unwrap().0;
        assert_eq!(plain["action"], Value::Null);
        // When the Builder would be the only checker, an action card is refused.
        Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("DELETE FROM vc_roles WHERE role = 'reviewer'", []).unwrap();
        assert_eq!(words(go(&builder, merge.clone()).await), BUILDER_ONLY);
        assert_eq!(code_of(go(&builder, json!({ "kind": "change", "title": "ok without action" })).await), 200);
        cleanup(&w);
    }

    // ----- Approve does exactly the action

    #[tokio::test]
    async fn approving_a_merge_card_merges_only_that_pull_request_with_the_checks_still_needed() {
        let (w, id, _) = world("approvemerge", true).await;
        let builder = team_bot(&w, "Bea", &["builder"]);
        let _reviewer = team_bot(&w, "Rex", &["reviewer"]);
        let calls = pretend(&w, json!({ "check_runs": [{ "name": "tests", "status": "completed", "conclusion": "failure", "html_url": "u" }] }));
        let d = propose(State(w.app.clone()), as_bot(), UrlPath(id.clone()), body(json!({ "kind": "merge", "title": "Merge it", "action": { "type": "merge", "args": { "n": 7, "method": "rebase" } } }), &builder)).await.unwrap().0;
        let did = d["id"].as_str().unwrap().to_string();
        // Failing checks stop it, the card stays pending, and GitHub's merge was never asked.
        assert_eq!(code_of(approve(&w, &did, json!({ "head": "abc123" })).await), 409);
        assert_eq!(card(&w, &did)["status"], "pending");
        assert!(!merged(&calls));
        // Checks pass now: the tap merges pull request 7 by the method on the card, and only that.
        let calls = pretend(&w, json!({ "check_runs": [{ "name": "tests", "status": "completed", "conclusion": "success", "html_url": "u" }] }));
        let done = approve(&w, &did, json!({ "head": "abc123", "n": 8, "action": { "type": "revert" }, "method": "squash" })).await.unwrap().0;
        assert_eq!((done["status"].clone(), done["decided_by"].clone()), (json!("approved"), json!("user")));
        let writes: Vec<(String, String, Option<Value>)> = calls.lock().unwrap().iter().filter(|(m, _, _)| m != "GET").cloned().collect();
        assert_eq!(writes.len(), 1, "{writes:?}");
        assert_eq!((writes[0].0.as_str(), writes[0].1.as_str()), ("PUT", "/repos/rob/site/pulls/7/merge"));
        assert_eq!(writes[0].2.as_ref().unwrap()["merge_method"], "rebase");
        // A second tap on a decided card does nothing more.
        assert_eq!(code_of(approve(&w, &did, json!({})).await), 409);
        assert_eq!(calls.lock().unwrap().iter().filter(|(m, _, _)| m == "PUT").count(), 1);
        cleanup(&w);
    }

    #[tokio::test]
    async fn approving_a_merge_card_merges_only_the_commit_shown_on_the_card() {
        let (w, id, _) = world("approvepin", true).await;
        let builder = team_bot(&w, "Bea", &["builder"]);
        let _reviewer = team_bot(&w, "Rex", &["reviewer"]);
        let calls = pretend(&w, json!({ "check_runs": [] }));
        let d = propose(State(w.app.clone()), as_bot(), UrlPath(id.clone()), body(json!({ "kind": "merge", "title": "Merge it", "action": { "type": "merge", "args": { "n": 7 } } }), &builder)).await.unwrap().0;
        let did = d["id"].as_str().unwrap().to_string();
        // The pull request has moved on since the card was read, or no commit was sent: refused, nothing merged, card still waiting.
        for body in [json!({ "head": "old000" }), json!({}), json!({ "head": "" })] {
            assert_eq!(words(approve(&w, &did, body).await), "The proposal changed. Read it again.");
        }
        assert_eq!(card(&w, &did)["status"], "pending");
        assert!(!merged(&calls));
        // The commit the person saw is still the head: the merge names it and goes ahead.
        let done = approve(&w, &did, json!({ "head": "abc123" })).await.unwrap().0;
        assert_eq!(done["status"], "approved");
        let put = calls.lock().unwrap().iter().find(|(m, _, _)| m == "PUT").cloned().unwrap();
        assert_eq!(put.2.as_ref().unwrap()["sha"], "abc123");
        cleanup(&w);
    }

    #[tokio::test]
    async fn approving_is_refused_when_the_builder_became_the_only_checker_or_a_bot_taps_for_the_person() {
        let (w, id, _) = world("approvebuilder", true).await;
        let builder = team_bot(&w, "Bea", &["builder"]);
        let _reviewer = team_bot(&w, "Rex", &["reviewer"]);
        let calls = pretend(&w, json!({ "check_runs": [] }));
        let d = propose(State(w.app.clone()), as_bot(), UrlPath(id.clone()), body(json!({ "kind": "merge", "title": "Merge it", "action": { "type": "merge", "args": { "n": 7 } } }), &builder)).await.unwrap().0;
        let did = d["id"].as_str().unwrap().to_string();
        // The reviewer leaves: the Builder is the only checker, so the tap is refused and nothing is merged.
        Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("DELETE FROM vc_roles WHERE role = 'reviewer'", []).unwrap();
        assert_eq!(words(approve(&w, &did, json!({})).await), BUILDER_ONLY);
        assert_eq!(card(&w, &did)["status"], "pending");
        assert!(!merged(&calls));
        // A Bot's own token cannot approve at all.
        let r = crate::features::code::approve(State(w.app.clone()), as_bot(), UrlPath(did.clone()), Bytes::new()).await;
        assert_eq!(code_of(r), 403);
        cleanup(&w);
    }

    #[tokio::test]
    async fn approving_a_revert_card_adds_one_undo_commit_and_a_rollback_card_goes_to_a_new_branch() {
        let (w, id, repo) = world("approverevert", true).await;
        let builder = team_bot(&w, "Bea", &["builder"]);
        let _r = team_bot(&w, "Rex", &["reviewer"]);
        sh(&repo, &["branch", "vectocode/site-1", "HEAD"]);
        std::fs::write(repo.join("keep.txt"), "later work\n").unwrap();
        sh(&repo, &["commit", "--quiet", "-am", "later"]);
        let later = head_of(&repo);
        let d = propose(State(w.app.clone()), as_bot(), UrlPath(id.clone()), body(json!({ "kind": "revert", "title": "Undo later", "action": { "type": "revert", "args": { "sha": later } } }), &builder)).await.unwrap().0;
        let did = d["id"].as_str().unwrap().to_string();
        let done = approve(&w, &did, json!({})).await.unwrap().0;
        assert_eq!(done["status"], "approved");
        assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "one\ntwo\n", "the change was undone");
        let log = String::from_utf8(std::process::Command::new("git").args(["log", "--format=%s"]).current_dir(&repo).output().unwrap().stdout).unwrap();
        assert!(log.lines().next().unwrap().starts_with("Revert"), "{log}");
        assert_eq!(log.lines().count(), 3, "one new commit and nothing rewritten: {log}");
        // Go back to an earlier deploy: a new branch, never main.
        let pushes: PushLog = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
        FAKE_PUSH.lock().unwrap().push((w.app.cfg.data_dir.clone(), pushes.clone()));
        code_env::way_save(&w.app, &id, super::super::code_land::Way::Copy).unwrap();
        let hid = code_env::record_deploy(&w.app, &id, "github", "done", "https://github.com/rob/site/tree/vectocode/site-1", "").unwrap();
        let d = propose(State(w.app.clone()), as_bot(), UrlPath(id.clone()), body(json!({ "kind": "rollback", "title": "Go back", "action": { "type": "rollback", "args": { "history_id": hid } } }), &builder)).await.unwrap().0;
        let did = d["id"].as_str().unwrap().to_string();
        assert_eq!(approve(&w, &did, json!({})).await.unwrap().0["status"], "approved");
        let pushed = pushes.lock().unwrap().clone();
        assert_eq!(pushed.len(), 1);
        assert!(pushed[0].1.starts_with("vectocode/go-back-site-") && pushed[0].1 != "main");
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_deploy_card_stays_pending_when_the_place_is_not_connected() {
        let (w, id, _) = world("approvedeploy", true).await;
        let builder = team_bot(&w, "Bea", &["builder"]);
        let _r = team_bot(&w, "Rex", &["reviewer"]);
        let d = propose(State(w.app.clone()), as_bot(), UrlPath(id.clone()), body(json!({ "kind": "deploy", "title": "Ship it", "action": { "type": "deploy", "args": { "target": "vercel" } } }), &builder)).await.unwrap().0;
        let did = d["id"].as_str().unwrap().to_string();
        assert_eq!(code_of(approve(&w, &did, json!({})).await), 409);
        assert_eq!(card(&w, &did)["status"], "pending");
        assert!(code_env::history(&w.app, &id).is_empty(), "nothing went out");
        cleanup(&w);
    }

    #[tokio::test]
    async fn auto_mode_needs_no_reviewer_and_a_deploy_that_cannot_run_stays_a_pending_card() {
        let (w, id, _) = world("autodeploy", true).await;
        let builder = team_bot(&w, "Bea", &["builder"]);
        // Without auto mode a builder alone is refused (no checker on the team).
        let one = |t: &str| body(json!({ "kind": "deploy", "title": t, "action": { "type": "deploy", "args": { "target": "vercel", "environment": "production" } } }), &builder);
        assert!(propose(State(w.app.clone()), as_bot(), UrlPath(id.clone()), one("Ship")).await.is_err());
        super::super::settings::set(&w.app, "auto_mode", "1");
        // Auto mode: accepted with no reviewer. Vercel is not connected here, so nothing goes out and the card waits as before.
        let d = propose(State(w.app.clone()), as_bot(), UrlPath(id.clone()), one("Ship")).await.unwrap().0;
        assert_eq!(d["status"], "rejected", "withdrawn so it never blocks the next try");
        assert!(d["autoError"].as_str().is_some_and(|e| e.contains("not connected")), "{d}");
        assert!(w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM activity WHERE text LIKE 'Code: auto mode could not put \"Ship\" live: %not connected%'", [], |r| r.get::<_, i64>(0))).unwrap_or(0) == 1, "the owner sees the reason in Activity");
        assert!(code_env::history(&w.app, &id).is_empty(), "nothing went out");
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_card_whose_action_does_not_match_its_kind_does_nothing_and_a_double_tap_is_held() {
        let (w, id, _) = world("approveodd", true).await;
        let _b = team_bot(&w, "Bea", &["builder"]);
        let _r = team_bot(&w, "Rex", &["reviewer"]);
        let calls = pretend(&w, json!({ "check_runs": [] }));
        // A hand-made row with a merge action on a "deploy" card: refused, nothing merged.
        let c = Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap();
        c.execute("INSERT INTO vc_decisions (id, project_id, kind, title, status, created, action) VALUES ('odd', ?, 'deploy', 'Odd', 'pending', 5, ?)", params![id, json!({ "type": "merge", "args": { "n": 7 } }).to_string()]).unwrap();
        assert_eq!(code_of(approve(&w, "odd", json!({})).await), 409);
        assert!(!merged(&calls));
        // While one card's action runs, the same card cannot run again, and it is not counted as "waiting".
        let held = Guard(w.app.cfg.data_dir.clone(), "busy".into());
        IN_FLIGHT.lock().unwrap().push((w.app.cfg.data_dir.clone(), id.clone(), "busy".into()));
        assert_eq!(in_flight(&w.app, &id), 1);
        let again = json!({ "id": "busy", "project_id": id, "kind": "merge", "built_by": "", "action": { "type": "merge", "args": { "n": 7, "method": "squash" } } });
        assert_eq!(words(perform(&w.app, &again, Some("abc123")).await.map(|_| ())), "This one is already being done.");
        drop(held);
        assert_eq!(in_flight(&w.app, &id), 0);
        cleanup(&w);
    }

    // ----- The Bot's words

    #[test]
    fn the_prompt_is_short_plain_and_only_for_bots_on_a_project() {
        assert_eq!(prompt_for(&[]), None);
        let one = prompt_for(&[("p1".into(), "Coaching Site".into(), vec!["builder".into(), "red_team".into()])]).unwrap();
        assert!(one.starts_with("## "), "a section with a heading");
        assert!(one.contains("Coaching Site (builder, red team) [id p1]"));
        // Only the Builder is told how to change files, and only the Builder gets the project id.
        for must in ["botctl code write <path>", "botctl code save", "botctl code where", "never main", "Changes and Preview", "logged under your name", "add a card with propose"] {
            assert!(one.contains(must), "the Builder's prompt lacks: {must}");
        }
        let checker = prompt_for(&[("p1".into(), "Coaching Site".into(), vec!["reviewer".into()])]).unwrap();
        assert!(!checker.contains("code write") && !checker.contains("[id ") && !checker.contains("Builder only"), "{checker}");
        // Builder, Tester and Reviewer are told about running a command (one line); the others are not.
        assert!(one.contains("botctl code run") && checker.contains("botctl code run") && checker.contains("approves each new command once"), "{checker}");
        for role in ["lead", "designer", "red_team"] {
            let p = prompt_for(&[("p1".into(), "Coaching Site".into(), vec![role.into()])]).unwrap();
            assert!(!p.contains("botctl code run"), "{role} is not told to run commands");
        }
        let lead = prompt_for(&[("p1".into(), "Coaching Site".into(), vec!["lead".into()])]).unwrap();
        assert!(!lead.contains("code write"), "a Lead that is not the Builder is not told to write");
        // Every Bot on the team is told it may catch up with GitHub (reading only).
        for p in [&one, &checker, &lead] {
            assert!(p.contains("botctl code latest") && p.contains("never sends anything"), "{p}");
        }
        for must in ["botctl code prs", "botctl code propose", "Look, never change", "The Builder never checks its own work", "never see them", "botctl code need", "Never ask for a key in chat"] {
            assert!(one.contains(must), "missing: {must}");
        }
        // Even with many long project names it stays under 1500 characters.
        let many: Vec<_> = (0..9)
            .map(|i| (format!("p{i}"), format!("A very long project name number {i} that keeps going and going"), ["lead", "designer", "builder", "reviewer", "tester", "red_team"].iter().map(|s| s.to_string()).collect::<Vec<_>>()))
            .collect();
        let long = prompt_for(&many).unwrap();
        assert!(long.chars().count() < 1500, "{}", long.chars().count());
        assert!(long.contains("and 4 more"));
        // It names no secret and never invites showing one.
        assert!(!long.to_lowercase().contains("password") && !long.contains("ghp_"));
    }

    #[tokio::test]
    async fn only_a_bot_on_a_project_gets_the_section() {
        let (w, _id, _) = world("promptbot", true).await;
        let on = team_bot(&w, "Bea", &["builder", "tester"]);
        let off = team_bot(&w, "Sam", &[]);
        let bot_on = w.app.db.bot(&on).unwrap();
        let bot_off = w.app.db.bot(&off).unwrap();
        let text = F.prompt(&w.app, &bot_on).unwrap();
        assert!(text.contains("Site (builder, tester)"), "{text}");
        assert_eq!(F.prompt(&w.app, &bot_off), None);
        // What the team knows (Memory notes, the memory choice, text notes) is in the project Bot's instructions too,
        // and still not in those of a Bot that is on no project.
        assert!(!text.contains("What your project team knows"), "nothing set, nothing added");
        code_env::saved_settings(&w.app, "p1");
        Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap().execute("INSERT OR REPLACE INTO env_settings (project_id, data) VALUES ('p1', ?)", [json!({ "memory": { "notes": "Always say hello in Spanish." } }).to_string()]).unwrap();
        let text = F.prompt(&w.app, &bot_on).unwrap();
        assert!(text.contains("## What your project team knows") && text.contains("Always say hello in Spanish."), "{text}");
        assert!(text.len() < 12_000, "the whole section stays small: {}", text.len());
        assert_eq!(F.prompt(&w.app, &bot_off), None);
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_team_bot_reads_the_cards_and_the_project_shows_the_clone_address() {
        let (w, id, _) = world("botcards", true).await;
        let builder = team_bot(&w, "Bea", &["builder"]);
        let stranger = team_bot(&w, "Sam", &[]);
        let list = |from: Option<&str>| {
            let mut kv = vec![];
            if let Some(f) = from {
                kv.push(("from", f));
            }
            crate::features::code::decisions_get(State(w.app.clone()), as_bot(), UrlPath(id.clone()), q(&kv))
        };
        assert_eq!(code_of(list(None).await), 403);
        assert_eq!(code_of(list(Some(&stranger)).await), 403);
        assert_eq!(code_of(list(Some(&builder)).await), 200);
        // The person's project page carries the https clone address and the editor links, never a token.
        let p = crate::features::code::show_project(State(w.app.clone()), user(), UrlPath(id.clone())).await.unwrap().0;
        assert_eq!(p["clone_url"], "https://github.com/rob/site.git");
        assert_eq!(p["editor_links"]["vscode"], "vscode://vscode.git/clone?url=https://github.com/rob/site.git");
        assert!(!p.to_string().contains("x-access-token"));
        // A project with no repository has none to show.
        Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("UPDATE vc_projects SET repo = ''", []).unwrap();
        let p = crate::features::code::show_project(State(w.app.clone()), user(), UrlPath(id.clone())).await.unwrap().0;
        assert_eq!((p["clone_url"].clone(), p["editor_links"].clone()), (Value::Null, Value::Null));
        cleanup(&w);
    }
}
