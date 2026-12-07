//! CLI handler for `botctl code brief` structured task briefs (`R3.2`).

use super::{enc, get, project_of, short, split, Api};
use serde_json::{json, Value};

const BRIEF_USAGE: &str = "Usage: botctl code brief <open|list|show|check|submit> ... [--project \"<id or name>\"]";

pub(super) fn run(bot: &str, rest: &[&str], api: Api) -> Result<String, String> {
    match rest {
        ["list", args @ ..] => list(bot, args, api),
        ["show", task, args @ ..] => show(bot, task, args, api),
        ["open", args @ ..] => open(bot, args, api),
        ["check", task, args @ ..] => check(bot, task, args, api),
        ["submit", task, args @ ..] => submit(bot, task, args, api),
        _ => Err(BRIEF_USAGE.into()),
    }
}

fn check(bot: &str, task: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let (f, _) = split(rest, &["--project"]).map_err(|e| format!("{e}\n{BRIEF_USAGE}"))?;
    let id = project_of(&f, api)?;
    let v: Value = serde_json::from_str(&api("POST", &format!("/api/vc/projects/{id}/briefs/{}/checks", enc(task)), Some(json!({ "from": bot }).to_string()))?)
        .map_err(|_| "The server gave an unreadable answer.".to_string())?;
    let b = &v["brief"];
    Ok(format!("Checks for {} ({}): [{}] {}.", short(b, "task_id"), short(&v, "team_mode"), short(b, "status"), short(b, "diff_summary")))
}

fn list(bot: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let (f, _) = split(rest, &["--project"]).map_err(|e| format!("{e}\n{BRIEF_USAGE}"))?;
    let id = project_of(&f, api)?;
    let v: Value = serde_json::from_str(&api("GET", &format!("/api/vc/projects/{id}/briefs?from={}", enc(bot)), None)?)
        .map_err(|_| "The server gave an unreadable answer.".to_string())?;
    let rows = v["briefs"].as_array().cloned().unwrap_or_default();
    if rows.is_empty() {
        return Ok("No task briefs yet.".into());
    }
    Ok(rows
        .iter()
        .map(|b| format!("{}  [{}]  {} risk  {}  {}", short(b, "task_id"), short(b, "status"), short(b, "risk_tier"), short(b, "worktree_branch"), short(b, "goal")))
        .collect::<Vec<_>>()
        .join("\n"))
}

fn show(bot: &str, task: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let (f, _) = split(rest, &["--project"]).map_err(|e| format!("{e}\n{BRIEF_USAGE}"))?;
    let id = project_of(&f, api)?;
    let v: Value = serde_json::from_str(&api("GET", &format!("/api/vc/projects/{id}/briefs/{}?from={}", enc(task), enc(bot)), None)?)
        .map_err(|_| "The server gave an unreadable answer.".to_string())?;
    let b = &v["brief"];
    let list = |k: &str| b[k].as_array().cloned().unwrap_or_default().into_iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>().join("; ");
    Ok(format!(
        "Task {} [{}] ({} risk, branch {})\nGoal: {}\nScope: {}\nChecks: {}\nDiff: {}\nPreview: {}\nLogs: {}",
        short(b, "task_id"),
        short(b, "status"),
        short(b, "risk_tier"),
        short(b, "worktree_branch"),
        short(b, "goal"),
        list("scope"),
        list("acceptance_checks"),
        short(b, "diff_summary"),
        short(b, "preview_url"),
        short(b, "test_logs")
    ))
}

fn open(bot: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let (f, words) = split(rest, &["--project", "--task", "--goal", "--scope", "--check", "--risk"]).map_err(|e| format!("{e}\n{BRIEF_USAGE}"))?;
    let goal = get(&f, "goal").map(str::to_string).unwrap_or_else(|| words.join(" "));
    if goal.trim().is_empty() {
        return Err(format!("Say --goal \"<what to build>\".\n{BRIEF_USAGE}"));
    }
    let id = project_of(&f, api)?;
    let vals = |k: &str| f.iter().filter(|(n, _)| n == k).map(|(_, v)| v.clone()).collect::<Vec<_>>();
    let mut body = json!({ "from": bot, "goal": goal, "scope": vals("scope"), "acceptance_checks": vals("check"), "risk_tier": get(&f, "risk").unwrap_or("low") });
    if let Some(t) = get(&f, "task") {
        body["task_id"] = json!(t);
    }
    let v: Value = serde_json::from_str(&api("POST", &format!("/api/vc/projects/{id}/briefs"), Some(body.to_string()))?)
        .map_err(|_| "The server gave an unreadable answer.".to_string())?;
    let b = &v["brief"];
    Ok(format!("Opened brief {} on {} ({} risk).", short(b, "task_id"), short(b, "worktree_branch"), short(b, "risk_tier")))
}

fn submit(bot: &str, task: &str, rest: &[&str], api: Api) -> Result<String, String> {
    let passed = rest.contains(&"--pass");
    let failed = rest.contains(&"--fail");
    let cleaned: Vec<&str> = rest.iter().copied().filter(|a| *a != "--pass" && *a != "--fail").collect();
    let (f, _) = split(&cleaned, &["--project", "--logs", "--preview", "--sha"]).map_err(|e| format!("{e}\n{BRIEF_USAGE}"))?;
    let id = project_of(&f, api)?;
    let mut body = json!({
        "from": bot,
        "checks_passed": passed && !failed,
        "test_logs": get(&f, "logs").unwrap_or(""),
        "preview_url": get(&f, "preview").unwrap_or(""),
    });
    if let Some(s) = get(&f, "sha") {
        body["commit_sha"] = json!(s);
    }
    let v: Value = serde_json::from_str(&api("POST", &format!("/api/vc/projects/{id}/briefs/{}/submit", enc(task)), Some(body.to_string()))?)
        .map_err(|_| "The server gave an unreadable answer.".to_string())?;
    let b = &v["brief"];
    Ok(format!("Submitted brief {} [{}]: {}.", short(b, "task_id"), short(b, "status"), short(b, "diff_summary")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn brief_cli_routes_open_show_list_and_submit() {
        let calls: RefCell<Vec<(String, String, Option<String>)>> = RefCell::new(vec![]);
        let api = |m: &str, p: &str, b: Option<String>| -> Result<String, String> {
            calls.borrow_mut().push((m.into(), p.into(), b));
            if p == "/api/vc/projects" {
                Ok(json!({ "projects": [{ "id": "b2", "name": "Shop" }] }).to_string())
            } else {
                Ok(json!({ "brief": { "task_id": "t1", "status": "ready", "risk_tier": "low", "worktree_branch": "worktree/t1", "goal": "Fix", "diff_summary": "1 file" }, "briefs": [] }).to_string())
            }
        };
        assert!(run("bot7", &["open", "--task", "t1", "--goal", "Fix nav", "--scope", "nav.js", "--check", "npm test", "--risk", "medium"], &api).unwrap().contains("Opened brief"));
        assert!(run("bot7", &["check", "t1"], &api).unwrap().contains("Checks for t1"));
        assert!(run("bot7", &["submit", "t1", "--pass", "--logs", "all green", "--preview", "https://prev.example"], &api).unwrap().contains("Submitted brief t1"));
        assert!(run("bot7", &["show", "t1"], &api).unwrap().contains("Task t1"));
        assert!(run("bot7", &["list"], &api).unwrap().contains("No task briefs"));
        let log = calls.borrow();
        assert!(log.iter().any(|c| c.0 == "POST" && c.1 == "/api/vc/projects/b2/briefs"));
        assert!(log.iter().any(|c| c.0 == "POST" && c.1 == "/api/vc/projects/b2/briefs/t1/checks"));
        assert!(log.iter().any(|c| c.0 == "POST" && c.1 == "/api/vc/projects/b2/briefs/t1/submit" && c.2.as_deref().unwrap().contains("\"checks_passed\":true")));
    }
}
