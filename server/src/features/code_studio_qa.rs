//! VectoCode Studio: Visual QA gate, Security Review sign-off, Deploy+Verify SHA & Rollback (`R9.2`).

use super::{activity, code, code_brief::checks, code_build, code_env, code_heal, code_hood as hood, code_land, code_studio as studio, code_studio_audit as audit, code_worktree, github, AppState, Caller};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::{body::Body, extract::{Path as UrlPath, State}, http::{header, StatusCode}, response::Response, Extension, Json};
use rusqlite::params;
use serde_json::{json, Value};
use std::path::Path;

#[cfg(test)]
pub(crate) use audit::audit_unified_diff;
pub(super) use audit::valid_sha;

type Res<T = Json<Value>> = Result<T, ApiError>;

fn make_deploy_card(app: &App, project_id: &str, run: &Value, security: &Value) -> Result<String, ApiError> {
    let title: String = format!("Deploy Studio build: {}", run["title"].as_str().unwrap_or("Studio release")).chars().take(115).collect();
    let n_tasks = run["tasks"].as_array().map(|a| a.len()).unwrap_or(0);
    let summary = format!(
        "{n_tasks} worktrees merged · {} · Security: {} · Accessibility: 0 blocking issues.",
        run["checks"]["diff_summary"].as_str().unwrap_or(""),
        security["verdict"].as_str().unwrap_or("pass")
    );
    let creator = run["created_by"].as_str().unwrap_or("");
    let built_by = if creator == "owner" { "" } else { creator };
    let act = json!({ "type": "deploy", "args": { "target": "github", "task_id": run["integration_task_id"], "studio_run_id": run["id"] } });
    Ok(code::add_decision(app, project_id, "deploy", &title, &summary, built_by, Some(&act))?["id"].as_str().unwrap_or("").to_string())
}

pub(super) async fn qa_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, run_id)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    let p = code::project(&app, &id)?;
    let (_, actor_opt) = studio::may_work(&app, caller, &id, &v)?;
    let _rl = studio::run_lock(&app, &id, &run_id).await;
    let run = studio::load_run(&app, &id, &run_id)?;
    let rid = run["id"].as_str().unwrap_or("").to_string();
    let prev_status = run["status"].as_str().unwrap_or("").to_string();
    let (int_sha, base_sha) = (run["integration_sha"].as_str().unwrap_or("").to_string(), run["base_sha"].as_str().unwrap_or("").to_string());
    if !valid_sha(&int_sha) || !valid_sha(&base_sha) || !["integrated", "qa_ready", "qa_blocked", "review_needed"].contains(&prev_status.as_str()) {
        return Err(hood::conflict("Integrate passing worktrees onto preview before running Visual QA."));
    }
    let base = hood::ctx(&app, &id)?;
    code_build::own_copy(&app, &base)?;
    let studio_dir = base.dir.parent().unwrap_or(&base.dir).join("studio").join(&rid);
    let (before_dir, after_dir, shots_dir) = (studio_dir.join("before"), studio_dir.join("after"), studio_dir.join("shots"));
    audit::extract_tree(&base.dir, &base_sha, &before_dir, &studio_dir.join("before.idx")).await?;
    if let Err(e) = audit::extract_tree(&base.dir, &int_sha, &after_dir, &studio_dir.join("after.idx")).await {
        let _ = std::fs::remove_dir_all(&before_dir);
        return Err(e);
    }
    let script = audit::find_qa_script(&app).ok_or_else(|| {
        let _ = std::fs::remove_dir_all(&before_dir);
        let _ = std::fs::remove_dir_all(&after_dir);
        hood::conflict("Visual QA script is missing on this server.")
    })?;
    let vis_res = audit::run_visual_script(&script, &before_dir, &after_dir, &shots_dir).await;
    let _ = std::fs::remove_dir_all(&before_dir);
    let _ = std::fs::remove_dir_all(&after_dir);
    let visual = vis_res?;

    let mut security = audit::audit_unified_diff(&app, &id, &base, &base_sha, &int_sha).await;
    let rev_bot = security["reviewer_bot"].as_str().unwrap_or("").to_string();
    if !rev_bot.is_empty() {
        let msg = json!({
            "task_id": run["integration_task_id"], "worktree_branch": run["integration_branch"], "goal": run["goal"],
            "escalation_reason": format!("Studio security diff audit ({})", security["verdict"].as_str().unwrap_or("pass")),
            "diff_summary": run["checks"]["diff_summary"], "commit_sha": int_sha, "test_logs": security["findings"].to_string(),
        });
        if let Some(mid) = checks::wake_fresh_reviewer(&app, &p.name, &msg, &rev_bot)
            && let Some(obj) = security.as_object_mut()
        {
            obj.insert("review_message_id".into(), json!(mid));
        }
    }

    let checks_ok = run["checks"]["passed"] == true;
    let axe_block = visual["axe"]["blocking"].as_i64().unwrap_or(1);
    let sec_v = security["verdict"].as_str().unwrap_or("block");
    let status = if !checks_ok || axe_block != 0 || sec_v == "block" {
        "qa_blocked"
    } else if sec_v == "warn" {
        if rev_bot.is_empty() {
            if let Some(arr) = security["findings"].as_array_mut() {
                arr.push(json!({ "severity": "high", "file": "(team)", "rule": "reviewer-required", "message": "Security-sensitive changes require a distinct Reviewer Bot on the team." }));
            }
            "qa_blocked"
        } else {
            "review_needed"
        }
    } else {
        "qa_ready"
    };
    let ready = status == "qa_ready";
    let mut decision_id = run["decision_id"].as_str().unwrap_or("").to_string();
    if !ready && !decision_id.is_empty() {
        let _ = code::decide(&app, Caller::User, &decision_id, "reject", &json!({ "note": "Withdrawn after Studio re-audit." }));
        decision_id.clear();
    } else if ready && decision_id.is_empty() {
        decision_id = make_deploy_card(&app, &id, &run, &security)?;
    }

    let (vs, ss, now) = (visual.to_string(), security.to_string(), crate::db::now());
    let rows = studio::db(&app, |c| {
        c.execute("UPDATE vc_studio_runs SET status = ?, visual_json = ?, security_json = ?, decision_id = ?, updated = ? WHERE project_id = ? AND id = ? AND status = ?", params![status, vs, ss, decision_id, now, id, rid, prev_status])
    })?;
    if rows == 0 {
        return Err(hood::conflict("Studio run state changed during Visual QA."));
    }
    activity::log(&app, actor_opt.as_deref(), "control", &format!("Code: Studio visual & security audit {} for {}.", status.replace('_', " "), p.name), None, None);
    Ok(Json(json!({ "ok": true, "ready": ready, "run": studio::load_run(&app, &id, &rid)? })))
}

pub(super) async fn review_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, run_id)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    let p = code::project(&app, &id)?;
    let (actor, actor_opt) = if caller == Caller::User {
        ("owner".into(), None)
    } else {
        let bot = super::from_bot(&app, &v).map_err(|e| if e.0 == StatusCode::BAD_REQUEST { ApiError(StatusCode::FORBIDDEN, "Only you or a non-Builder Reviewer Bot can sign off Studio builds.".into()) } else { e })?;
        let roles = code::team_roles(&app, &id);
        let is_rev = roles.iter().any(|(r, bs)| (r == "reviewer" || r == "red_team") && bs.iter().any(|x| x == &bot.id));
        let is_bld = roles.iter().any(|(r, bs)| r == "builder" && bs.iter().any(|x| x == &bot.id));
        if !is_rev || is_bld {
            return Err(ApiError(StatusCode::FORBIDDEN, "Only a distinct Reviewer or Red Team Bot can sign off Studio security warnings.".into()));
        }
        (bot.id.clone(), Some(bot.id))
    };
    let _rl = studio::run_lock(&app, &id, &run_id).await;
    let run = studio::load_run(&app, &id, &run_id)?;
    let rid = run["id"].as_str().unwrap_or("").to_string();
    if run["status"] != "review_needed" {
        return Err(hood::conflict("This Studio run is not waiting for Reviewer sign-off."));
    }
    let int_sha = run["integration_sha"].as_str().unwrap_or("");
    if !valid_sha(int_sha) || run["security"]["diff_sha"].as_str() != Some(int_sha) {
        return Err(hood::conflict("Studio security audit does not match the preview commit."));
    }
    let approved = v["approved"] == true;
    let mut security = run["security"].clone();
    if let Some(obj) = security.as_object_mut() {
        obj.insert("reviewer_approved".into(), json!(approved));
        obj.insert("reviewed_by".into(), json!(actor));
    }
    let status = if approved { "qa_ready" } else { "qa_blocked" };
    let decision_id = if approved && run["decision_id"].as_str().unwrap_or("").is_empty() {
        make_deploy_card(&app, &id, &run, &security)?
    } else {
        run["decision_id"].as_str().unwrap_or("").to_string()
    };
    let (ss, now) = (security.to_string(), crate::db::now());
    let rows = studio::db(&app, |c| {
        c.execute("UPDATE vc_studio_runs SET status = ?, security_json = ?, decision_id = ?, updated = ? WHERE project_id = ? AND id = ? AND status = 'review_needed'", params![status, ss, decision_id, now, id, rid])
    })?;
    if rows == 0 {
        return Err(hood::conflict("Studio run state changed during review."));
    }
    activity::log(&app, actor_opt.as_deref(), "control", &format!("Code: Studio security review {} for {}.", status.replace('_', " "), p.name), None, None);
    Ok(Json(json!({ "ok": true, "ready": approved, "run": studio::load_run(&app, &id, &rid)? })))
}

pub(super) async fn shot_api(State(app): State<AppState>, rd: hood::Reader, UrlPath((id, run_id, name)): UrlPath<(String, String, String)>) -> Result<Response, ApiError> {
    rd.check(&app, &id)?;
    if !audit::ALLOWED_SHOTS.contains(&name.as_str()) {
        return Err(not_found("Screenshot"));
    }
    let run = studio::load_run(&app, &id, &run_id)?;
    let path = hood::ctx(&app, &id)?.dir.parent().unwrap_or(Path::new(".")).join("studio").join(run["id"].as_str().unwrap_or("")).join("shots").join(&name);
    let bytes = std::fs::read(&path).map_err(|_| not_found("Screenshot"))?;
    Response::builder().status(StatusCode::OK).header(header::CONTENT_TYPE, "image/png").header(header::X_CONTENT_TYPE_OPTIONS, "nosniff").header(header::CACHE_CONTROL, "no-store").body(Body::from(bytes)).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Could not stream screenshot.".into()))
}

pub(crate) async fn deploy_run_internal(app: &App, project_id: &str, run_id: &str, from_decision_card: bool) -> Res {
    let p = code::project(app, project_id)?;
    if !p.confirmed && !super::settings::auto_mode(app) {
        return Err(hood::conflict("Confirm your team first (tap Looks good)."));
    }
    let _rl = studio::run_lock(app, project_id, run_id).await;
    let run = studio::load_run(app, project_id, run_id)?;
    let rid = run["id"].as_str().unwrap_or("").to_string();
    let sec_v = run["security"]["verdict"].as_str().unwrap_or("block");
    let sec_ok = sec_v == "pass" || (sec_v == "warn" && run["security"]["reviewer_approved"] == true);
    if run["status"] != "qa_ready" || !sec_ok || run["checks"]["passed"] != true || run["visual"]["axe"]["blocking"].as_i64().unwrap_or(1) != 0 {
        return Err(hood::conflict("Visual QA, Security Diff Audit, and any required review must pass before deploying to main."));
    }
    let int_sha = run["integration_sha"].as_str().unwrap_or("");
    if !valid_sha(int_sha) || run["security"]["diff_sha"].as_str() != Some(int_sha) {
        return Err(hood::conflict("Preview commit changed since security audit; re-run Visual QA before deploy."));
    }
    let did = run["decision_id"].as_str().unwrap_or("").to_string();
    if !from_decision_card && !did.is_empty() && code::decision(app, &did).is_ok_and(|d| d["status"] == "rejected" || d["status"] == "changes") {
        return Err(hood::conflict("This Studio approval card was rejected."));
    }
    let int_tid = run["integration_task_id"].as_str().unwrap_or("").to_string();
    let base = hood::ctx(app, project_id)?;
    let (int_wt, _) = code_worktree::open_worktree(&base, &int_tid)?;
    {
        let _lock = hood::copy_lock(&int_wt.dir).await;
        let cur = hood::resolve(&int_wt.dir, "HEAD").await.unwrap_or_default();
        let dirty = hood::git_text(&int_wt.dir, &["status", "--porcelain", "--untracked-files=normal"]).await.unwrap_or_else(|e| e);
        if cur != int_sha || !dirty.trim().is_empty() {
            return Err(hood::conflict("Studio preview worktree changed after Visual QA. Re-integrate and re-run QA first."));
        }
    }
    let how = code_land::How { way: Some(code_land::Way::Main), bring_in: false, task_id: Some(int_tid) };
    let landed = code_land::land_with(app, project_id, &[], &how).await.map_err(|s| s.error)?;
    hood::log_sent_anyway(app, &p.name, &landed.hits);
    let url = format!("https://github.com/{}/commit/{}", p.repo, landed.sha);
    let hid = code_env::record_deploy(app, project_id, "github", "done", &url, "").unwrap_or_default();
    let short = landed.sha.get(..7).unwrap_or("").to_string();
    if !from_decision_card && !did.is_empty() {
        let _ = code::decide(app, Caller::User, &did, "approve", &json!({ "note": format!("Studio deploy verified on main ({short}).") }));
    }
    let now = crate::db::now();
    let rows = studio::db(app, |c| {
        c.execute("UPDATE vc_studio_runs SET status = 'deployed', deploy_history_id = ?, deploy_sha = ?, deploy_verified = ?, updated = ? WHERE project_id = ? AND id = ? AND status = 'qa_ready'", params![hid, landed.sha, landed.verified as i64, now, project_id, rid])
    })?;
    if rows == 0 {
        return Err(hood::conflict("Studio run state changed during deploy."));
    }
    activity::log(app, None, "control", &format!("Code: deployed Studio build for {} to main (verified {short}).", p.name), None, None);
    Ok(Json(json!({ "ok": true, "sha": landed.sha, "short": short, "verified": landed.verified, "history_id": hid, "url": url, "can_rollback": true, "run": studio::load_run(app, project_id, &rid)? })))
}

pub(super) async fn deploy_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, run_id)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    super::user_only(caller)?;
    if v["confirm"].as_str() != Some("main") {
        return Err(bad("Confirm deploy to main once more."));
    }
    deploy_run_internal(&app, &id, &run_id, false).await
}

pub(super) async fn rollback_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, run_id)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    super::user_only(caller)?;
    if v["confirm"].as_str() != Some("rollback") {
        return Err(bad("Confirm rollback once more."));
    }
    let p = code::project(&app, &id)?;
    let _rl = studio::run_lock(&app, &id, &run_id).await;
    let run = studio::load_run(&app, &id, &run_id)?;
    let rid = run["id"].as_str().unwrap_or("").to_string();
    if run["status"] != "deployed" {
        return Err(hood::conflict("Only a deployed Studio build can be rolled back."));
    }
    let (base_sha, dep_sha) = (run["base_sha"].as_str().unwrap_or("").to_string(), run["deploy_sha"].as_str().unwrap_or("").to_string());
    if !valid_sha(&base_sha) || !valid_sha(&dep_sha) {
        return Err(hood::conflict("Previous main commit SHA is missing."));
    }
    let c = hood::ctx(&app, &id)?;
    let default = code_heal::default_name(&c.default);
    let remote = code_heal::read_main(&app, &c, &default).await?.ok_or_else(|| hood::conflict(code_land::GO_BACK_STOPPED))?;
    if remote != dep_sha {
        return Err(hood::conflict("Main has newer commits after this Studio deploy. Review main before rolling back."));
    }
    let tree = format!("{base_sha}^{{tree}}");
    let who = github::commit_identity(&app).await;
    let commit = {
        let _lock = hood::copy_lock(&c.dir).await;
        studio::commit_as(&c.dir, &["commit-tree", &tree, "-p", &remote, "-m", &format!("Rollback Studio run {rid}")], who.as_ref()).await.map_err(hood::conflict)?
    };
    if !valid_sha(&commit) {
        return Err(hood::conflict("Could not create a valid rollback commit."));
    }
    let hits = code_land::hits_for(&app, &id, &c, &commit, &[]).await.map_err(|s| s.error)?;
    let landed = code_land::land_commit(&app, &c, &default, commit, hits, false).await.map_err(|s| s.error)?;
    let url = format!("https://github.com/{}/commit/{}", p.repo, landed.sha);
    let hid = code_env::record_deploy(&app, &id, "github", "done", &url, "").unwrap_or_default();
    let short = landed.sha.get(..7).unwrap_or("").to_string();
    let now = crate::db::now();
    let rows = studio::db(&app, |c| {
        c.execute("UPDATE vc_studio_runs SET status = 'rolled_back', rollback_history_id = ?, rollback_sha = ?, rollback_verified = ?, updated = ? WHERE project_id = ? AND id = ? AND status = 'deployed'", params![hid, landed.sha, landed.verified as i64, now, id, rid])
    })?;
    if rows == 0 {
        return Err(hood::conflict("Studio run state changed during rollback."));
    }
    activity::log(&app, None, "control", &format!("Code: rolled back Studio build for {} on main (verified {short}).", p.name), None, None);
    Ok(Json(json!({ "ok": true, "sha": landed.sha, "short": short, "verified": landed.verified, "target_sha": base_sha, "history_id": hid, "url": url, "run": studio::load_run(&app, &id, &rid)? })))
}