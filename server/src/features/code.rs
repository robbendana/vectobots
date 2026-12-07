//! VectoCode core: projects, the six team roles, the "To decide" list, the changes diff and a read-only preview.
//! Contract: docs/vectocode-build-contract.md (section "code.rs routes"). Plain words: docs/vectocode.md.
//!
//! - Its own file, `vectocode.sqlite`, with `vc_projects`, `vc_roles` (plus `vc_role_hand`) and `vc_decisions`.
//! - The rules live here, not on the screen:
//!   - The Builder never checks its own work: a Bot that is Builder cannot be Reviewer or Red Team in the same project.
//!   - Only the person approves, asks for changes or rejects. A Bot may only add something that waits (`pending`).
//!   - A role the person set by hand is never touched by auto-fill. Any change to a role clears "Looks good".
//! - Nothing here pushes, deploys or merges. The preview only reads files and never runs them.
//!
//! Routes under /api: `GET|POST /vc/projects`, `GET|PATCH|DELETE /vc/projects/{id}`, `GET /vc/projects/{id}/roles`,
//! `PUT /vc/projects/{id}/roles/{role}`, `POST .../roles/autofill`, `POST .../roles/confirm`,
//! `GET|POST /vc/projects/{id}/decisions`, `POST /vc/decisions/{did}/approve|changes|reject`,
//! `GET /vc/projects/{id}/changes`, `GET /vc/projects/{id}/preview`, `GET /vc/projects/{id}/preview/files/{*path}`.

use super::{activity, user_only, AppState, Caller, Feature};
use crate::runner::App;
use crate::sqlite_pool::{PoolRegistry, WalPool, DEFAULT_READERS};
use crate::{bad, not_found, ApiError};
use axum::body::Bytes;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio::io::AsyncReadExt;

pub struct F;

const FILE: &str = "vectocode.sqlite";
type Res<T = Json<Value>> = Result<T, ApiError>;

/// The six roles, in screen order: (key, label).
const ROLES: [(&str, &str); 6] = [("lead", "Lead"), ("designer", "Designer"), ("builder", "Builder"), ("reviewer", "Reviewer"), ("tester", "Tester"), ("red_team", "Red Team")];
/// Project colours (violet, teal, blue, plum), handed out in turn.
const COLORS: [&str; 4] = ["#7c5cff", "#14b8a6", "#3b82f6", "#a24b8f"];
const KINDS: [&str; 4] = ["change", "design", "plan", "deploy"];
const STATUSES: [&str; 4] = ["pending", "approved", "changes", "rejected"];
const NAME_MAX: usize = 80;
const TITLE_MAX: usize = 120;
const TEXT_MAX: usize = 2000;
const FILES_MAX: usize = 200;
const PENDING_MAX: i64 = 200;
/// The most of one file's patch the changes view returns.
const PATCH_MAX: usize = 200 * 1024;
const PREVIEW_FILE_MAX: u64 = 25 * 1024 * 1024;

const ROLE_RULE: &str = "The Builder cannot check its own work. Pick another Bot for this role.";
const NEED_BOT: &str = "Add one more Bot so that the Builder does not check its own work.";
const BOT_ONLY_PENDING: &str = "A Bot can only add something for you to decide.";

impl Feature for F {
    fn name(&self) -> &'static str {
        "code"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vc/projects", get(list_projects).post(create_project))
            .route("/vc/projects/{id}", get(show_project).patch(patch_project).delete(remove_project))
            .route("/vc/projects/{id}/roles", get(roles_get))
            .route("/vc/projects/{id}/roles/autofill", post(autofill_api))
            .route("/vc/projects/{id}/roles/confirm", post(confirm_api))
            .route("/vc/projects/{id}/roles/{role}", put(role_put))
            .route("/vc/projects/{id}/decisions", get(decisions_get).post(decision_create))
            .route("/vc/decisions/{did}/approve", post(approve))
            .route("/vc/decisions/{did}/changes", post(ask_changes))
            .route("/vc/decisions/{did}/reject", post(reject))
            .route("/vc/projects/{id}/changes", get(changes_get))
            .route("/vc/projects/{id}/preview", get(preview_get))
            .route("/vc/projects/{id}/preview/files/{*path}", get(preview_file))
            // The second lock: a write that comes from a page of another site is refused (code_env.rs).
            .layer(axum::middleware::from_fn(super::code_env::same_site_only))
    }
}

// ---------------------------------------------------------------- The store

static STORE: LazyLock<PoolRegistry> = LazyLock::new(PoolRegistry::new);

fn init_db(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS vc_projects (
           id TEXT PRIMARY KEY, name TEXT NOT NULL, color TEXT NOT NULL, repo TEXT NOT NULL DEFAULT '',
           group_id TEXT NOT NULL DEFAULT '', where_runs TEXT NOT NULL DEFAULT 'server',
           roles_confirmed INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS vc_roles (
           project_id TEXT NOT NULL, role TEXT NOT NULL, bot_id TEXT NOT NULL,
           PRIMARY KEY (project_id, role, bot_id)
         );
         CREATE TABLE IF NOT EXISTS vc_role_hand (
           project_id TEXT NOT NULL, role TEXT NOT NULL, PRIMARY KEY (project_id, role)
         );
         CREATE TABLE IF NOT EXISTS vc_decisions (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL,
           summary TEXT NOT NULL DEFAULT '', built_by TEXT NOT NULL DEFAULT '', files TEXT NOT NULL DEFAULT '[]',
           preview_url TEXT NOT NULL DEFAULT '', status TEXT NOT NULL DEFAULT 'pending', note TEXT NOT NULL DEFAULT '',
           decided_by TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, decided_at INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX IF NOT EXISTS vc_decisions_by_project ON vc_decisions (project_id, created);
         CREATE TABLE IF NOT EXISTS vc_jobs (
           id INTEGER PRIMARY KEY AUTOINCREMENT, project_id TEXT NOT NULL, ask TEXT NOT NULL DEFAULT '',
           state TEXT NOT NULL DEFAULT 'building', version TEXT NOT NULL DEFAULT '', files TEXT NOT NULL DEFAULT '[]',
           saves INTEGER NOT NULL DEFAULT 0, next_owner TEXT NOT NULL DEFAULT '', by_bot TEXT NOT NULL DEFAULT '',
           created INTEGER NOT NULL, updated INTEGER NOT NULL, closed INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX IF NOT EXISTS vc_jobs_by_project ON vc_jobs (project_id, closed);",
    )?;
    // A card a Bot proposes can carry the one exact action the person's tap performs (see code_tools.rs). Additive.
    let _ = c.execute("ALTER TABLE vc_decisions ADD COLUMN action TEXT NOT NULL DEFAULT ''", []);
    Ok(())
}

// ---------------------------------------------------------------- Jobs
// One record per ask: what was asked, the state in words, the last saved version and who owes the next move.
// The server writes it (a save, a Lead's open/close); no model call decides a state.

fn job_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let files: String = r.get(5)?;
    Ok(json!({ "id": r.get::<_, i64>(0)?, "ask": r.get::<_, String>(1)?, "state": r.get::<_, String>(2)?, "version": r.get::<_, String>(3)?,
        "saves": r.get::<_, i64>(4)?, "files": serde_json::from_str::<Value>(&files).unwrap_or(json!([])), "next_owner": r.get::<_, String>(6)?,
        "updated": r.get::<_, i64>(7)? }))
}

const JOB_COLS: &str = "id, ask, state, version, saves, files, next_owner, updated";

/// The open job of a project (the newest one), if any.
pub(crate) fn job_open_of(app: &App, project_id: &str) -> Option<Value> {
    db_read(app, |c| c.query_row(&format!("SELECT {JOB_COLS} FROM vc_jobs WHERE project_id = ? AND closed = 0 ORDER BY id DESC LIMIT 1"), [project_id], job_json).optional()).ok().flatten()
}

/// Opens a job (or changes the ask of the open one). The Lead does this; a save opens one with no ask when none is open.
pub(crate) fn job_open(app: &App, project_id: &str, ask: &str, by: &str) -> Option<Value> {
    let ask: String = ask.trim().chars().take(500).collect();
    let _ = db(app, |c| {
        let open: Option<i64> = c.query_row("SELECT id FROM vc_jobs WHERE project_id = ? AND closed = 0 ORDER BY id DESC LIMIT 1", [project_id], |r| r.get(0)).optional()?;
        match open {
            Some(id) if !ask.is_empty() => c.execute("UPDATE vc_jobs SET ask = ?, updated = ? WHERE id = ?", params![ask, now_s(), id]).map(|_| ()),
            Some(_) => Ok(()),
            None => c.execute("INSERT INTO vc_jobs (project_id, ask, by_bot, next_owner, created, updated) VALUES (?, ?, ?, 'builder', ?, ?)", params![project_id, ask, by, now_s(), now_s()]).map(|_| ()),
        }
    });
    job_open_of(app, project_id)
}

/// A save happened: the job moves to "saved" with the version and the files, and the next move is the Lead's (to test).
pub(crate) fn job_note_save(app: &App, project_id: &str, version: &str, files: &[String], by: &str) -> Option<Value> {
    job_open(app, project_id, "", by)?;
    let list = serde_json::to_string(&files.iter().take(30).collect::<Vec<_>>()).unwrap_or_else(|_| "[]".into());
    let _ = db(app, |c| c.execute("UPDATE vc_jobs SET state = 'saved', version = ?, files = ?, saves = saves + 1, next_owner = 'lead', updated = ? WHERE project_id = ? AND closed = 0", params![version, list, now_s(), project_id]));
    job_open_of(app, project_id)
}

/// The Lead closes the job once the owner has the result.
pub(crate) fn job_close(app: &App, project_id: &str) -> bool {
    db(app, |c| c.execute("UPDATE vc_jobs SET closed = ?, state = 'done', updated = ? WHERE project_id = ? AND closed = 0", params![now_s(), now_s(), project_id])).map(|n| n > 0).unwrap_or(false)
}

fn now_s() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn store_pool(app: &App) -> Result<Arc<WalPool>, ApiError> {
    let path = app.cfg.data_dir.join(FILE);
    STORE.get_or_open(&path, DEFAULT_READERS, true, init_db).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Your code projects could not be opened.".into()))
}

/// Runs `f` on the serialized writer connection. A database failure is a plain 500 sentence.
fn db<T>(app: &App, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, ApiError> {
    store_pool(app)?.write(f).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Your code projects could not be saved.".into()))
}

/// Runs `f` on a pooled read-only connection.
fn db_read<T>(app: &App, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, ApiError> {
    store_pool(app)?.read(f).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Your code projects could not be opened.".into()))
}

fn conflict(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::CONFLICT, msg.into())
}

fn hex(n: usize) -> String {
    crate::random_bytes(n).iter().map(|b| format!("{b:02x}")).collect()
}

fn parse_body(b: &Bytes) -> Result<Value, ApiError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    serde_json::from_slice(b).map_err(|_| bad("The request could not be read."))
}

fn tell(app: &App, project_id: &str) {
    app.send(json!({ "type": "vc_project", "id": project_id }));
}

/// True when a project with this id exists. code_env.rs uses it before it stores anything for a project.
pub fn project_exists(app: &App, id: &str) -> bool {
    db_read(app, |c| c.query_row("SELECT 1 FROM vc_projects WHERE id = ?", [id], |_| Ok(())).optional()).ok().flatten().is_some()
}

/// The ids of the projects that use `repo` (and so share its one folder on the server), oldest first.
pub fn projects_on_repo(app: &App, repo: &str) -> Vec<String> {
    if repo.is_empty() {
        return vec![];
    }
    db_read(app, |c| {
        let mut st = c.prepare("SELECT id FROM vc_projects WHERE repo = ? ORDER BY created, rowid")?;
        Ok(st.query_map([repo], |r| r.get::<_, String>(0))?.flatten().collect())
    })
    .unwrap_or_default()
}

// ---------------------------------------------------------------- Projects

#[derive(Clone, Debug)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub color: String,
    pub repo: String,
    pub group_id: String,
    pub where_runs: String,
    pub confirmed: bool,
    pub created: i64,
}

/// The project as saved (code_hood.rs reads it); 404 when there is none.
pub fn project(app: &App, id: &str) -> Result<Project, ApiError> {
    db_read(app, |c| {
        c.query_row("SELECT id, name, color, repo, group_id, where_runs, roles_confirmed, created FROM vc_projects WHERE id = ?", [id], |r| {
            Ok(Project { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, repo: r.get(3)?, group_id: r.get(4)?, where_runs: r.get(5)?, confirmed: r.get::<_, i64>(6)? != 0, created: r.get(7)? })
        })
        .optional()
    })?
    .ok_or_else(|| not_found("project"))
}

pub fn pending_count(app: &App, id: &str) -> i64 {
    db_read(app, |c| c.query_row("SELECT count(*) FROM vc_decisions WHERE project_id = ? AND status = 'pending'", [id], |r| r.get(0))).unwrap_or(0)
}

/// What holds back a merge or a deploy: waiting cards of changes. A card that asks to run a command waits for the person
/// too (it counts in `pending_count`, the badge) but never blocks.
pub fn blocking_count(app: &App, id: &str) -> i64 {
    db_read(app, |c| c.query_row("SELECT count(*) FROM vc_decisions WHERE project_id = ? AND status = 'pending' AND kind <> 'run'", [id], |r| r.get(0))).unwrap_or(0)
}

/// The waiting cards of one kind in a project, newest first (at most 200).
pub(crate) fn pending_of_kind(app: &App, id: &str, kind: &str) -> Vec<Value> {
    db_read(app, |c| {
        let mut st = c.prepare(&format!("SELECT {DECISION_COLS} FROM vc_decisions WHERE project_id = ? AND kind = ? AND status = 'pending' ORDER BY created DESC LIMIT 200"))?;
        let rows = st.query_map(params![id, kind], decision_json)?.flatten().collect();
        Ok(rows)
    })
    .unwrap_or_default()
}

fn project_json(app: &App, p: &Project) -> Value {
    let opt = |s: &str| if s.is_empty() { Value::Null } else { json!(s) };
    let (clone_url, links) = editor_links(&p.repo);
    json!({
        "id": p.id, "name": p.name, "color": p.color, "repo": opt(&p.repo), "group_id": opt(&p.group_id), "where_runs": p.where_runs,
        "roles_confirmed": p.confirmed, "pending": pending_count(app, &p.id), "created": p.created,
        "clone_url": clone_url, "editor_links": links,
    })
}

/// The plain https address to clone a GitHub repo (never a token) and the links that open it in a person's own editor.
pub fn editor_links(repo: &str) -> (Value, Value) {
    if !super::github::valid_repo(repo) {
        return (Value::Null, Value::Null);
    }
    let url = format!("https://github.com/{repo}.git");
    (json!(url), json!({ "vscode": format!("vscode://vscode.git/clone?url={url}"), "cursor": format!("cursor://vscode.git/clone?url={url}"), "clone_command": format!("git clone {url}") }))
}

fn valid_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

pub(crate) fn clean_name(v: &Value) -> Result<String, ApiError> {
    let name: String = v.as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > NAME_MAX {
        return Err(bad("A project needs a name of 1 to 80 characters."));
    }
    Ok(name)
}

async fn list_projects(State(app): State<AppState>, Extension(_caller): Extension<Caller>) -> Res {
    // A Bot may read the list (it needs a project's id to add something to decide); only the person changes projects.
    let rows: Vec<Project> = db_read(&app, |c| {
        let mut st = c.prepare("SELECT id, name, color, repo, group_id, where_runs, roles_confirmed, created FROM vc_projects ORDER BY created DESC")?;
        let rows = st
            .query_map([], |r| Ok(Project { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, repo: r.get(3)?, group_id: r.get(4)?, where_runs: r.get(5)?, confirmed: r.get::<_, i64>(6)? != 0, created: r.get(7)? }))?
            .flatten()
            .collect();
        Ok(rows)
    })?;
    Ok(Json(json!({ "projects": rows.iter().map(|p| project_json(&app, p)).collect::<Vec<_>>() })))
}

pub(crate) async fn create_project(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let name = clean_name(&v["name"])?;
    let repo = v["repo"].as_str().map(str::trim).unwrap_or("").to_string();
    let id = make_project(&app, &name, &repo)?;
    let p = project(&app, &id)?;
    Ok(Json(project_json(&app, &p)))
}

#[cfg(test)]
pub(crate) fn list_projects_for_test(app: &App) -> i64 {
    db_read(app, |c| c.query_row("SELECT count(*) FROM vc_projects", [], |r| r.get(0))).unwrap_or(-1)
}

/// A template project gets its GitHub repo (code_templates.rs, after the person's tap).
pub(crate) fn set_repo(app: &App, id: &str, repo: &str) -> Result<(), ApiError> {
    db(app, |c| c.execute("UPDATE vc_projects SET repo = ? WHERE id = ? AND repo = ''", params![repo, id]))?;
    tell(app, id);
    Ok(())
}

/// Starts a project: the row, its empty roles filled from the Bots that exist, the team chat, the activity line.
/// Used by the New project route and by "Make it real" on a Board (code_board.rs). The caller has already checked
/// that the person asked for it.
pub(crate) fn make_project(app: &App, name: &str, repo: &str) -> Result<String, ApiError> {
    if !repo.is_empty() && !super::github::valid_repo(repo) {
        return Err(bad("Pick a project from your GitHub list."));
    }
    let id = hex(6);
    let n: i64 = db(app, |c| c.query_row("SELECT count(*) FROM vc_projects", [], |r| r.get(0)))?;
    let color = COLORS[(n as usize) % COLORS.len()];
    db(app, |c| c.execute("INSERT INTO vc_projects (id, name, color, repo, created) VALUES (?, ?, ?, ?, ?)", params![id, name, color, repo, crate::db::now()]))?;
    // Fill the empty roles from the Bots that exist, then make the team chat when there are two Bots or more.
    run_autofill(app, &id)?;
    activity::log(app, None, "control", &format!("Code: you started the project {name}."), None, None);
    tell(app, &id);
    Ok(id)
}

pub(crate) async fn show_project(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    let p = project(&app, &id)?;
    let mut out = project_json(&app, &p);
    if let (Some(o), Some(r)) = (out.as_object_mut(), roles_view(&app, &p)?.as_object()) {
        for (k, v) in r {
            o.insert(k.clone(), v.clone());
        }
    }
    Ok(Json(out))
}

async fn patch_project(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let p = project(&app, &id)?;
    let name = if v.get("name").is_some() { clean_name(&v["name"])? } else { p.name.clone() };
    let color = match v.get("color") {
        None | Some(Value::Null) => p.color.clone(),
        Some(c) => c.as_str().filter(|s| valid_color(s)).ok_or_else(|| bad("The colour must look like #7c5cff."))?.to_string(),
    };
    db(&app, |c| c.execute("UPDATE vc_projects SET name = ?, color = ? WHERE id = ?", params![name, color, id]))?;
    tell(&app, &id);
    Ok(Json(project_json(&app, &project(&app, &id)?)))
}

/// Removes VectoCode's own rows and frees the repo copy when its work is all on GitHub. GitHub keeps everything; the team chat stays too.
pub(crate) async fn remove_project(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    let p = project(&app, &id)?;
    db(&app, |c| {
        for sql in ["DELETE FROM vc_decisions WHERE project_id = ?", "DELETE FROM vc_roles WHERE project_id = ?", "DELETE FROM vc_role_hand WHERE project_id = ?", "DELETE FROM vc_projects WHERE id = ?"] {
            c.execute(sql, [&id])?;
        }
        Ok(())
    })?;
    super::code_studio::delete_for_project(&app, &id);
    tell(&app, &id);
    // Frees the copy on the server when everything in it is on GitHub (code_space.rs); otherwise keeps it and says why.
    let mut out = super::code_space::free_copy(&app, &p).await;
    out["ok"] = json!(true);
    Ok(Json(out))
}

// ---------------------------------------------------------------- Roles: the rules as plain functions

/// Who holds which role. Plain data, so every rule can be tested without a server.
#[derive(Clone, Default, Debug, PartialEq)]
struct Team(HashMap<String, Vec<String>>);

impl Team {
    fn of(&self, role: &str) -> &[String] {
        self.0.get(role).map(Vec::as_slice).unwrap_or(&[])
    }
    fn has(&self, role: &str, bot: &str) -> bool {
        self.of(role).iter().any(|b| b == bot)
    }
    fn add(&mut self, role: &str, bot: &str) {
        if !self.has(role, bot) {
            self.0.entry(role.to_string()).or_default().push(bot.to_string());
        }
    }
    fn remove(&mut self, role: &str, bot: &str) {
        if let Some(v) = self.0.get_mut(role) {
            v.retain(|b| b != bot);
        }
    }
    fn held(&self, bot: &str) -> usize {
        self.0.values().filter(|v| v.iter().any(|b| b == bot)).count()
    }
    fn any_role(&self, bot: &str) -> bool {
        self.held(bot) > 0
    }
}

/// True when giving `bot` the role `role` would let the Builder check its own work.
fn breaks_builder_rule(team: &Team, role: &str, bot: &str) -> bool {
    match role {
        "builder" => team.has("reviewer", bot) || team.has("red_team", bot),
        "reviewer" | "red_team" => team.has("builder", bot),
        _ => false,
    }
}

/// What stops the team from being ready, in plain sentences. `bots` are the ids of every Bot that can take a role.
fn problems(team: &Team, bots: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if team.of("lead").is_empty() {
        out.push("Choose a Lead for this team.".to_string());
    }
    if team.of("builder").is_empty() {
        out.push("Choose a Builder.".to_string());
    }
    if team.of("builder").iter().any(|b| team.has("reviewer", b) || team.has("red_team", b)) {
        out.push(ROLE_RULE.to_string());
    }
    if team.of("reviewer").is_empty() {
        let only_builders = !team.of("builder").is_empty() && bots.iter().all(|b| team.has("builder", b));
        out.push(if only_builders { NEED_BOT.to_string() } else { "Choose a Reviewer.".to_string() });
    }
    out
}

struct BotInfo {
    id: String,
    name: String,
    title: String,
}

fn keywords(role: &str) -> &'static [&'static str] {
    match role {
        "lead" => &["lead", "manager", "chief", "head", "coordinator", "director", "anchor"],
        "designer" => &["design", "ux", "ui ", "creative", "visual", "pixel"],
        "builder" => &["build", "develop", "engineer", "program", "coder", "code", "forge"],
        "reviewer" => &["review", "editor", "quality", "audit"],
        "tester" => &["test", "qa", "scout", "verify"],
        "red_team" => &["red team", "security", "attack", "adversar", "break", "pentest"],
        _ => &[],
    }
}

/// How well a Bot's title (twice as much) and name fit a role.
fn fit(role: &str, b: &BotInfo) -> u32 {
    let (t, n) = (b.title.to_lowercase(), b.name.to_lowercase());
    keywords(role).iter().map(|k| if t.contains(k) { 2 } else { 0 } + if n.contains(k) { 1 } else { 0 }).sum()
}

/// Fills empty roles. Never touches a role in `by_hand` or a role that already has a Bot. Returns the roles it filled.
fn autofill(team: &mut Team, by_hand: &HashSet<String>, bots: &[BotInfo]) -> Vec<String> {
    let mut filled = Vec::new();
    // Builder first, then the checkers, so a checker is never the Builder.
    for role in ["lead", "builder", "reviewer", "red_team", "designer", "tester"] {
        if by_hand.contains(role) || !team.of(role).is_empty() {
            continue;
        }
        let pick = bots
            .iter()
            .enumerate()
            .filter(|(_, b)| !breaks_builder_rule(team, role, &b.id))
            // Best fit first; with no fit at all, the Bot with the fewest roles; then the order the Bots have.
            .max_by_key(|(i, b)| (fit(role, b), std::cmp::Reverse(team.held(&b.id)), std::cmp::Reverse(*i)))
            .map(|(_, b)| b.id.clone());
        if let Some(id) = pick {
            team.add(role, &id);
            filled.push(role.to_string());
        }
    }
    filled
}

// ---------------------------------------------------------------- Roles: reading and saving

fn bot_infos(app: &App) -> Vec<BotInfo> {
    app.db.bots().into_iter().filter(|b| !b.hidden).map(|b| BotInfo { title: super::lanes::profile(app, &b.id).title, id: b.id, name: b.name }).collect()
}

fn load_team(app: &App, id: &str) -> Result<Team, ApiError> {
    let rows: Vec<(String, String)> = db_read(app, |c| {
        let mut st = c.prepare("SELECT role, bot_id FROM vc_roles WHERE project_id = ? ORDER BY rowid")?;
        let rows = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
        Ok(rows)
    })?;
    let mut team = Team::default();
    for (role, bot) in rows {
        // A Bot that was deleted from the app holds nothing.
        if ROLES.iter().any(|(k, _)| *k == role) && app.db.bot(&bot).is_some() {
            team.add(&role, &bot);
        }
    }
    Ok(team)
}

fn load_hand(app: &App, id: &str) -> Result<HashSet<String>, ApiError> {
    db_read(app, |c| {
        let mut st = c.prepare("SELECT role FROM vc_role_hand WHERE project_id = ?")?;
        let rows = st.query_map([id], |r| r.get(0))?.flatten().collect();
        Ok(rows)
    })
}

fn roles_view(app: &App, p: &Project) -> Result<Value, ApiError> {
    let team = load_team(app, &p.id)?;
    let hand = load_hand(app, &p.id)?;
    let bots: Vec<_> = app.db.bots().into_iter().filter(|b| !b.hidden).collect();
    let ids: Vec<String> = bots.iter().map(|b| b.id.clone()).collect();
    let problems = problems(&team, &ids);
    Ok(json!({
        "roles": ROLES.iter().map(|(k, label)| json!({ "role": k, "label": label, "bots": team.of(k), "by_hand": hand.contains(*k) })).collect::<Vec<_>>(),
        "bots": bots.iter().map(|b| json!({ "id": b.id, "name": b.name, "color": b.color, "shape": b.shape })).collect::<Vec<_>>(),
        "confirmed": p.confirmed && problems.is_empty(),
        "problems": problems,
    }))
}

/// Saves a team change: replaces the rows of the roles named, clears "Looks good" when anything changed.
fn save_roles(app: &App, id: &str, before: &Team, after: &Team) -> Result<(), ApiError> {
    if before == after {
        return Ok(());
    }
    db(app, |c| {
        for (role, _) in ROLES {
            if before.of(role) != after.of(role) {
                c.execute("DELETE FROM vc_roles WHERE project_id = ? AND role = ?", params![id, role])?;
                for bot in after.of(role) {
                    c.execute("INSERT OR IGNORE INTO vc_roles (project_id, role, bot_id) VALUES (?, ?, ?)", params![id, role, bot])?;
                }
            }
        }
        c.execute("UPDATE vc_projects SET roles_confirmed = 0 WHERE id = ?", [id])?;
        Ok(())
    })
}

/// Makes the team chat once there is a Lead and at least two different Bots. The chat is the group module's own.
fn ensure_group(app: &App, id: &str) {
    let Ok(p) = project(app, id) else { return };
    if !p.group_id.is_empty() {
        return;
    }
    let Ok(team) = load_team(app, id) else { return };
    let Some(lead) = team.of("lead").first().cloned() else { return };
    let mut members = vec![lead.clone()];
    for (role, _) in ROLES {
        for b in team.of(role) {
            if !members.contains(b) {
                members.push(b.clone());
            }
        }
    }
    members.truncate(6);
    if members.len() < 2 || !members.contains(&lead) {
        return;
    }
    let base: String = format!("{} team", p.name).chars().take(55).collect();
    for n in 1..=5 {
        let name = if n == 1 { base.clone() } else { format!("{base} {n}") };
        if let Ok(gid) = super::groups::create_chat(app, &name, &members, &lead, 2.0) {
            let _ = db(app, |c| c.execute("UPDATE vc_projects SET group_id = ? WHERE id = ?", params![gid, id]));
            return;
        }
    }
}

fn run_autofill(app: &App, id: &str) -> Result<Vec<String>, ApiError> {
    let before = load_team(app, id)?;
    let mut team = before.clone();
    let filled = autofill(&mut team, &load_hand(app, id)?, &bot_infos(app));
    save_roles(app, id, &before, &team)?;
    ensure_group(app, id);
    Ok(filled)
}

async fn roles_get(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    Ok(Json(roles_view(&app, &project(&app, &id)?)?))
}

async fn role_put(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, role)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let p = project(&app, &id)?;
    if !ROLES.iter().any(|(k, _)| *k == role) {
        return Err(not_found("role"));
    }
    let bot = v["bot_id"].as_str().unwrap_or("").to_string();
    if app.db.bot(&bot).is_none() {
        return Err(bad("Pick one of your Bots."));
    }
    let on = v["on"].as_bool().unwrap_or(true);
    let before = load_team(&app, &id)?;
    let mut team = before.clone();
    if on {
        if breaks_builder_rule(&team, &role, &bot) {
            return Err(conflict(ROLE_RULE));
        }
        if role == "lead" {
            // Exactly one Lead: choosing a new one replaces the old one.
            team.0.insert("lead".into(), vec![]);
        }
        team.add(&role, &bot);
    } else {
        team.remove(&role, &bot);
    }
    // The person chose this role: auto-fill leaves it alone from now on.
    db(&app, |c| c.execute("INSERT OR IGNORE INTO vc_role_hand (project_id, role) VALUES (?, ?)", params![id, role]))?;
    save_roles(&app, &id, &before, &team)?;
    ensure_group(&app, &id);
    tell(&app, &id);
    Ok(Json(roles_view(&app, &project(&app, &p.id)?)?))
}

async fn autofill_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    project(&app, &id)?;
    let filled = run_autofill(&app, &id)?;
    tell(&app, &id);
    let mut out = roles_view(&app, &project(&app, &id)?)?;
    out["filled"] = json!(filled);
    Ok(Json(out))
}

/// The "Looks good" tap.
async fn confirm_api(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    let p = project(&app, &id)?;
    let view = roles_view(&app, &p)?;
    if let Some(first) = view["problems"].as_array().and_then(|a| a.first()).and_then(Value::as_str) {
        return Err(conflict(first));
    }
    db(&app, |c| c.execute("UPDATE vc_projects SET roles_confirmed = 1 WHERE id = ?", [&id]))?;
    tell(&app, &id);
    Ok(Json(roles_view(&app, &project(&app, &id)?)?))
}

// ---------------------------------------------------------------- Decisions (the "To decide" list)

fn decision_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let files: String = r.get(6)?;
    let decided_at: i64 = r.get(13)?;
    Ok(json!({
        "id": r.get::<_, String>(0)?, "project_id": r.get::<_, String>(1)?, "kind": r.get::<_, String>(2)?, "title": r.get::<_, String>(3)?,
        "summary": r.get::<_, String>(4)?, "built_by": r.get::<_, String>(5)?, "files": serde_json::from_str::<Value>(&files).unwrap_or_else(|_| json!([])),
        "preview_url": r.get::<_, String>(7)?, "status": r.get::<_, String>(8)?, "note": r.get::<_, String>(9)?, "decided_by": r.get::<_, String>(10)?,
        "created": r.get::<_, i64>(11)?, "decided_at": if decided_at == 0 { Value::Null } else { json!(decided_at) },
        "action": serde_json::from_str::<Value>(&r.get::<_, String>(12)?).ok().filter(|a| a.is_object()).unwrap_or(Value::Null),
    }))
}
const DECISION_COLS: &str = "id, project_id, kind, title, summary, built_by, files, preview_url, status, note, decided_by, created, action, decided_at";

pub(crate) fn decision(app: &App, did: &str) -> Result<Value, ApiError> {
    db_read(app, |c| c.query_row(&format!("SELECT {DECISION_COLS} FROM vc_decisions WHERE id = ?"), [did], decision_json).optional())?.ok_or_else(|| not_found("decision"))
}

pub(crate) async fn decisions_get(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    // A Bot on this project's team may read the list (`from` names it); everything else here stays the person's.
    if caller == Caller::Bot {
        super::code_tools::bot_may_read(&app, &id, q.get("from").map(String::as_str))?;
    }
    project(&app, &id)?;
    let status = q.get("status").map(String::as_str).filter(|s| !s.is_empty());
    if let Some(s) = status {
        if !STATUSES.contains(&s) {
            return Err(bad("The status must be pending, approved, changes or rejected."));
        }
    }
    let rows: Vec<Value> = db_read(&app, |c| {
        let mut st = c.prepare(&format!("SELECT {DECISION_COLS} FROM vc_decisions WHERE project_id = ?1 AND (?2 IS NULL OR status = ?2) ORDER BY created DESC, rowid DESC"))?;
        let rows = st.query_map(params![id, status], decision_json)?.flatten().collect();
        Ok(rows)
    })?;
    Ok(Json(json!({ "decisions": rows })))
}

fn clean_files(v: &Value) -> Result<Value, ApiError> {
    let Some(list) = v.as_array() else {
        return if v.is_null() { Ok(json!([])) } else { Err(bad("The files must be a list.")) };
    };
    if list.len() > FILES_MAX {
        return Err(bad("A decision can list 200 files at most."));
    }
    let num = |x: &Value| x.as_u64().map(|n| n.min(10_000_000)).unwrap_or(0);
    let mut out = Vec::new();
    for f in list {
        let path = f["path"].as_str().unwrap_or("").trim();
        if path.is_empty() || path.chars().count() > 300 || path.chars().any(char::is_control) {
            return Err(bad("Each file needs a path of up to 300 characters."));
        }
        out.push(json!({ "path": path, "added": num(&f["added"]), "removed": num(&f["removed"]) }));
    }
    Ok(json!(out))
}

fn clean_preview_url(id: &str, s: &str) -> Result<String, ApiError> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    let ok = s.len() <= 500 && !s.chars().any(|c| c.is_control() || c.is_whitespace()) && (s.starts_with("https://") || s.starts_with("http://") || (s.starts_with(&format!("/api/vc/projects/{id}/preview/")) && !s.contains("..") && !s.contains('\\')));
    if ok { Ok(s.to_string()) } else { Err(bad("The preview address must start with https:// or be this project's own preview.")) }
}

fn clip(s: &str, max: usize, what: &str) -> Result<String, ApiError> {
    let s = s.trim();
    if s.chars().count() > max {
        return Err(bad(format!("{what} is too long. Keep it to {max} characters or fewer.")));
    }
    Ok(s.to_string())
}

pub(crate) async fn decision_create(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    project(&app, &id)?;
    let status = v["status"].as_str().unwrap_or("pending");
    if !STATUSES.contains(&status) {
        return Err(bad("The status must be pending, approved, changes or rejected."));
    }
    // A Bot adds things that wait for the person. It is named as the builder, whatever it says.
    let built_by = if caller == Caller::Bot {
        if status != "pending" {
            return Err(ApiError(StatusCode::FORBIDDEN, BOT_ONLY_PENDING.into()));
        }
        let bot = super::from_bot(&app, &v)?;
        if !load_team(&app, &id)?.any_role(&bot.id) {
            return Err(ApiError(StatusCode::FORBIDDEN, "This Bot is not on this project's team.".into()));
        }
        bot.id
    } else {
        match v["built_by"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            None => String::new(),
            Some(k) => super::rooms::find_bot(&app, k).ok_or_else(|| bad(format!("No Bot named {k}.")))?.id,
        }
    };
    let kind = v["kind"].as_str().unwrap_or("change");
    if !KINDS.contains(&kind) {
        return Err(bad("The kind must be change, design, plan or deploy."));
    }
    let title = clip(v["title"].as_str().unwrap_or(""), TITLE_MAX, "The title")?;
    if title.is_empty() {
        return Err(bad("A decision needs a title."));
    }
    let summary = clip(v["summary"].as_str().unwrap_or(""), TEXT_MAX, "The summary")?;
    let note = clip(v["note"].as_str().unwrap_or(""), TEXT_MAX, "The note")?;
    if status == "changes" && note.is_empty() {
        return Err(bad("Say what to change."));
    }
    let files = clean_files(&v["files"])?;
    let preview = clean_preview_url(&id, v["preview_url"].as_str().unwrap_or(""))?;
    // Cards that ask to run a command wait apart (code_run.rs caps them at 10): they do not use up the 200.
    if blocking_count(&app, &id) >= PENDING_MAX {
        return Err(conflict("There are already 200 things waiting for you. Decide on some first."));
    }
    let did = hex(6);
    let now = crate::db::now();
    let (decided_by, decided_at) = if status == "pending" { ("", 0) } else { ("user", now) };
    db(&app, |c| {
        c.execute(
            "INSERT INTO vc_decisions (id, project_id, kind, title, summary, built_by, files, preview_url, status, note, decided_by, created, decided_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![did, id, kind, title, summary, built_by, files.to_string(), preview, status, note, decided_by, now, decided_at],
        )
    })?;
    tell(&app, &id);
    Ok(Json(decision(&app, &did)?))
}

/// Notes on a card, outside the files the screen shows, which the Bot-facing API cannot set (code_templates.rs: the commit to take back).
pub(crate) fn stamp_files(app: &App, did: &str, files: &Value) -> Result<(), ApiError> {
    db(app, |c| c.execute("UPDATE vc_decisions SET files = ? WHERE id = ?", params![files.to_string(), did])).map(|_| ())
}

/// One tap by the person on a decision: `approve`, `changes` or `reject`.
pub(crate) fn decide(app: &App, caller: Caller, did: &str, action: &str, v: &Value) -> Res {
    user_only(caller)?;
    let d = decision(app, did)?;
    if d["status"] != "pending" {
        return Err(conflict("This one was already decided."));
    }
    let note = clip(v["note"].as_str().unwrap_or(""), TEXT_MAX, "The note")?;
    let status = match action {
        "approve" => "approved",
        "changes" => {
            if note.is_empty() {
                return Err(bad("Say what to change."));
            }
            "changes"
        }
        _ => "rejected",
    };
    let n = db(app, |c| {
        c.execute("UPDATE vc_decisions SET status = ?, note = ?, decided_by = ?, decided_at = ? WHERE id = ? AND status = 'pending'", params![status, note, "user", crate::db::now(), did])
    })?;
    if n == 0 {
        return Err(conflict("This one was already decided."));
    }
    let pid = d["project_id"].as_str().unwrap_or("");
    activity::log(app, None, "control", &format!("Code: {} \"{}\".", status, d["title"].as_str().unwrap_or("")), None, None);
    tell(app, pid);
    Ok(Json(decision(app, did)?))
}

pub(crate) async fn approve(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(did): UrlPath<String>, body: Bytes) -> Res {
    let v = parse_body(&body)?;
    user_only(caller)?;
    if super::code_templates::being_decided(&did) {
        return Err(conflict("This one is being decided right now."));
    }
    // A card with an action: the server does that exact action first (with the person's authority); the card is
    // marked approved only when it worked. A Bot checking "for" the person can never approve one.
    let d = decision(&app, &did)?;
    // A card that asks to run a command: the server runs that exact command once, with only the keys named on it.
    if d["status"] == "pending" && d["kind"] == "run" {
        // One Approve or Reject at a time on this card, from here until the card is decided: a Reject tapped while the command
        // runs is told "being decided" and changes nothing, and a Reject that already won is seen when the card is read again.
        let _deciding = super::code_templates::claim(&did)?;
        let d = decision(&app, &did)?;
        if d["status"] != "pending" || d["kind"] != "run" {
            return Err(conflict("This one was already decided."));
        }
        // A note too long is refused before the command runs, so a retry never runs it twice.
        clip(v["note"].as_str().unwrap_or(""), TEXT_MAX, "The note")?;
        let (_busy, allowed, told) = super::code_run::approve_run(&app, &d, &v).await?;
        let out = decide(&app, caller, &did, "approve", &v)?;
        // What was allowed for today or always is kept only now that the card is approved.
        if let Some(a) = allowed {
            super::code_run::store_allowance(&app, &a);
        }
        // The Bot that asked is told how it went, now, as a new message (it may have stopped waiting long ago).
        super::code_run::send_told(&app, told);
        return Ok(out);
    }
    if d["status"] == "pending" && !d["action"].is_null() {
        let _guard = super::code_tools::perform(&app, &d, v["head"].as_str()).await?;
        return decide(&app, caller, &did, "approve", &v);
    }
    decide(&app, caller, &did, "approve", &v)
}
pub(crate) async fn ask_changes(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(did): UrlPath<String>, body: Bytes) -> Res {
    let v = parse_body(&body)?;
    user_only(caller)?;
    // The same one-at-a-time claim as Approve and Reject: asking for changes while an Approve runs the command is told "being decided".
    let _deciding = super::code_templates::claim(&did)?;
    decide(&app, caller, &did, "changes", &v)
}
pub(crate) async fn reject(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(did): UrlPath<String>, body: Bytes) -> Res {
    user_only(caller)?;
    // Read and check the request first, so a bad one changes nothing.
    let v = parse_body(&body)?;
    clip(v["note"].as_str().unwrap_or(""), TEXT_MAX, "The note")?;
    // One Reject or Approve at a time on a card. A card whose files were already saved (code_templates.rs) takes them
    // back out first, so Reject means nothing changed.
    let _deciding = super::code_templates::claim(&did)?;
    let d = decision(&app, &did)?;
    if d["status"] == "pending" {
        super::code_templates::take_back(&app, &d).await?;
    }
    let out = decide(&app, caller, &did, "reject", &v)?;
    // A run card that was said no to: the Bot that asked is told, so it does not wait for an answer that never comes.
    if d["status"] == "pending"
        && let Some(t) = super::code_run::told_rejected(&d, v["note"].as_str().unwrap_or(""))
    {
        super::code_run::send_told(&app, t);
    }
    Ok(out)
}

/// Adds one pending card for a project. `action` is the exact thing the person's Approve tap performs (code_tools.rs
/// checked it); `built_by` is the Bot that proposed it. Returns the card as the screen reads it.
pub fn add_decision(app: &App, project_id: &str, kind: &str, title: &str, summary: &str, built_by: &str, action: Option<&Value>) -> Result<Value, ApiError> {
    project(app, project_id)?;
    if kind != "run" && blocking_count(app, project_id) >= PENDING_MAX {
        return Err(conflict("There are already 200 things waiting for you. Decide on some first."));
    }
    let did = hex(6);
    let act = action.map(|a| a.to_string()).unwrap_or_default();
    db(app, |c| {
        c.execute(
            "INSERT INTO vc_decisions (id, project_id, kind, title, summary, built_by, files, preview_url, status, note, decided_by, created, decided_at, action) VALUES (?, ?, ?, ?, ?, ?, '[]', '', 'pending', '', '', ?, 0, ?)",
            params![did, project_id, kind, title, summary, built_by, crate::db::now(), act],
        )
    })?;
    tell(app, project_id);
    decision(app, &did)
}

/// The Bots that hold each role in a project: `(role, bot ids)`, for the rules in code_tools.rs.
pub fn team_roles(app: &App, project_id: &str) -> Vec<(String, Vec<String>)> {
    let Ok(team) = load_team(app, project_id) else { return vec![] };
    ROLES.iter().map(|(k, _)| (k.to_string(), team.of(k).to_vec())).collect()
}

/// True when the Bot holds a role in the project or is in its team chat.
pub fn bot_on_team(app: &App, project_id: &str, bot_id: &str) -> bool {
    let Ok(p) = project(app, project_id) else { return false };
    if load_team(app, project_id).map(|t| t.any_role(bot_id)).unwrap_or(false) {
        return true;
    }
    !p.group_id.is_empty() && super::groups::vc_members(app, &p.group_id).iter().any(|b| b == bot_id)
}

/// The projects a Bot belongs to: `(id, name, roles it holds)`. A Bot with none gets no VectoCode prompt.
pub fn projects_of_bot(app: &App, bot_id: &str) -> Vec<(String, String, Vec<String>)> {
    let ids: Vec<(String, String)> = db_read(app, |c| {
        let mut st = c.prepare("SELECT id, name FROM vc_projects ORDER BY created DESC LIMIT 50")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
        Ok(rows)
    })
    .unwrap_or_default();
    ids.into_iter()
        .filter(|(id, _)| bot_on_team(app, id, bot_id))
        .map(|(id, name)| {
            let roles = team_roles(app, &id).into_iter().filter(|(_, bots)| bots.iter().any(|b| b == bot_id)).map(|(r, _)| r).collect();
            (id, name, roles)
        })
        .collect()
}

/// Rob (Nov 23): what the team makes for a project shows in that project's Artifacts tab (GET /api/artifacts?project=<id>).
fn publish_line(id: &str) -> String {
    format!("When you make a mockup, document, sheet or picture for this project, publish it with `botctl artifact publish --file <path> --title \"<title>\" --project {id}` (add `--kind design` for a mockup) so it shows in the project's Artifacts tab.")
}

/// A line for a Bot's run in a project's team chat (groups.rs puts it in the run message), or None when this chat is
/// not a project's team chat or the Bot has no building job in it. The Builder is told to do the work with `botctl code`;
/// the Lead is told who the Builder is and that a tag hands the work over. The Designer is told how its mockups reach the Artifacts tab.
pub fn team_chat_note(app: &App, group_id: &str, bot_id: &str) -> Option<String> {
    let note = team_chat_note_base(app, group_id, bot_id)?;
    // Only the Lead and the Builder move a job; the Designer reads no job line.
    if !note.contains("you are its Builder") && !note.contains("Only the Builder") && !note.contains("The Builder changes files") {
        return Some(note);
    }
    // The job record, read by the server at the moment the Bot is woken: the Lead (and the Builder) start from the real state.
    let id: Option<String> = db_read(app, |c| c.query_row("SELECT id FROM vc_projects WHERE group_id = ?", [group_id], |r| r.get(0)).optional()).ok().flatten();
    let line = id.and_then(|id| job_open_of(app, &id)).map(|j| job_line(&j, now_s())).unwrap_or_default();
    Some(if line.is_empty() { note } else { format!("{note} {line}") })
}

/// The job in one plain line for a Bot's run. The server writes the state; a Bot only reads it.
pub(crate) fn job_line(j: &Value, now: i64) -> String {
    let ask_one: String = j["ask"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    let ask = ask_one.as_str();
    let state = j["state"].as_str().unwrap_or("");
    let version = j["version"].as_str().unwrap_or("");
    let next = j["next_owner"].as_str().unwrap_or("");
    let mins = ((now - j["updated"].as_i64().unwrap_or(now)).max(0)) / 60;
    let what = if ask.is_empty() { "an open job".to_string() } else { format!("the job \"{}\"", ask.chars().take(160).collect::<String>()) };
    let saved = if version.is_empty() { "nothing saved yet".to_string() } else { format!("last saved version {version} ({} save{})", j["saves"], if j["saves"] == 1 { "" } else { "s" }) };
    let stale = if (10..1440).contains(&mins) { format!(" It has sat {mins} minutes since the last change: do not let it stall, move it or tell the owner what blocks it.") } else { String::new() };
    format!("Job record (kept by the server): {what} is {state}, {saved}; the next move is the {next}'s.{stale} Run `botctl code job` for the full picture before you report.")
}

fn team_chat_note_base(app: &App, group_id: &str, bot_id: &str) -> Option<String> {
    let id: String = db_read(app, |c| c.query_row("SELECT id FROM vc_projects WHERE group_id = ?", [group_id], |r| r.get(0)).optional()).ok().flatten()?;
    let p = project(app, &id).ok()?;
    let roles = team_roles(app, &id);
    let holds = |role: &str| roles.iter().any(|(r, bots)| r == role && bots.iter().any(|b| b == bot_id));
    let name: String = p.name.chars().take(40).collect();
    if holds("builder") {
        return Some(format!(
            "This is the team chat of the VectoCode project \"{name}\" (id {id}) and you are its Builder. If the owner or the Lead asked for a change, check any open brief with `botctl code brief show <task> --project {id}`, build it first with `botctl code write <path> --project {id}` (the file's whole text on stdin) and `botctl code save \"<what>\" --project {id}` (add `--task <task>` when building inside an isolated brief worktree). It lands on the working copy only, never on main, and shows in Changes and Preview. Each save returns a receipt (which version the Preview shows, whether other files are unsaved, whether it is on GitHub): copy it faithfully and never claim more than it says. Then submit structured diff, test logs, and preview link via `botctl code brief submit <task> --project {id}` and post one plain <=40-word line tagging the Lead with --tag so team chat stays readable. If the Lead tags you back with a finding, fix it, save, and tag the Lead again. Merging or deploying is the owner's tap: ask with `botctl code propose`. To run a command with one of the project's saved keys: first list the key names with `botctl code keys --project {id}` (a key is never in your settings or environment, so do not look for it there), then `botctl code run \"<command>\" --keys NAME --project {id}` (the owner allows each new command once on a card; you get only the exit code and line count, and when the owner answers the card the answer reaches you as a new message). If you did not run it, do not say how it went. {}",
            publish_line(&id)
        ));
    }
    if holds("lead") {
        let builders: Vec<String> = roles.iter().filter(|(r, _)| r == "builder").flat_map(|(_, b)| b.iter()).filter_map(|b| app.db.bot(b)).map(|b| b.name).collect();
        let who = if builders.is_empty() { "The Builder".to_string() } else { format!("Only the Builder ({})", builders.join(", ")) };
        return Some(format!("This is the team chat of the VectoCode project \"{name}\". {who} changes files. When the owner asks for a change, record it with `botctl code job open \"<what was asked>\"`, open a structured task brief (`botctl code brief open --goal \"<goal>\" --risk low|medium|high --project {id}`), then tag the Builder with --tag and point to the task id in one plain line (never cram long specs into 40-word chat handoffs). Before you test or report, run `botctl code brief show <task>` and `botctl code job`: they show the diff, test logs, saved version, what the Preview really shows and whether the version is on GitHub, so report only what they say. When the owner has the result, run `botctl code job close`. When the Builder tags you after a save, or the owner asks you to look at or test the work, do it in this turn with your ordinary tools (open the Preview, run the project's tests, read its files): looking and testing inside this project needs no card and no other chat. Never send the owner to a one-to-one chat for it. Then, if something needs fixing, tag the Builder back with the exact finding; when it passes, tell the owner the result once here with group say. Keep the job moving until it is tested or you hit a blocker only the owner can settle. If something waits for the owner, say so in one line and where to tap. {}", publish_line(&id)));
    }
    if holds("designer") {
        return Some(format!("This is the team chat of the VectoCode project \"{name}\" (id {id}) and you are its Designer. {}", publish_line(&id)));
    }
    None
}

// ---------------------------------------------------------------- The repo copy (github.rs keeps it)

/// The folder of the newest ready copy of `repo` and its default branch, read from github.rs's own file.
/// Only the plain project list is read (never the sealed settings).
pub fn repo_copy(app: &App, repo: &str) -> Option<(PathBuf, String)> {
    if repo.is_empty() {
        return None;
    }
    let file = app.cfg.data_dir.join("github.sqlite");
    if !file.exists() {
        return None;
    }
    let c = Connection::open_with_flags(&file, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    c.busy_timeout(Duration::from_secs(5)).ok()?;
    let (id, branch): (String, String) =
        c.query_row("SELECT id, branch FROM projects WHERE repo = ? AND status = 'ready' ORDER BY created DESC LIMIT 1", [repo], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok()??;
    if id.len() != 12 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let dir = app.cfg.data_dir.join("code").join(id).join("repo");
    dir.is_dir().then_some((dir, branch))
}

/// The working copy of a project: its GitHub copy, or the local copy a starter template made (code_templates.rs).
pub fn copy_for(app: &App, p: &Project) -> Option<(PathBuf, String)> {
    if p.repo.is_empty() { super::code_templates::local_copy(app, &p.id) } else { repo_copy(app, &p.repo) }
}

/// Runs `git` in `dir` for reading only. Settings a Bot could write into the copy (a file watcher, hooks, an outside
/// diff program) are switched off, and nothing of the server's own environment is passed on.
/// Returns what git printed (up to `limit` bytes) and whether it was cut.
async fn git_read(dir: &Path, args: &[&str], limit: usize) -> Result<(Vec<u8>, bool), String> {
    let mut cmd = tokio::process::Command::new("git");
    cmd.args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "core.quotepath=false", "-c", "protocol.allow=never"])
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into()))
        .env("HOME", std::env::temp_dir())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    let mut child = cmd.spawn().map_err(|_| "Git is not installed on the server.".to_string())?;
    let mut out = child.stdout.take().ok_or("Git gave no answer.")?;
    let mut buf = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(60), (&mut out).take(limit as u64 + 1).read_to_end(&mut buf)).await;
    if read.is_err() {
        return Err("Git took too long.".into());
    }
    let cut = buf.len() > limit;
    if cut {
        buf.truncate(limit);
        let _ = child.kill().await;
        return Ok((buf, true));
    }
    let status = child.wait().await.map_err(|_| "Git did not finish.".to_string())?;
    if status.success() { Ok((buf, false)) } else { Err("Git could not read this copy.".into()) }
}

// ---------------------------------------------------------------- Changes: the diff of the working copy

#[derive(Debug, PartialEq)]
struct Numstat {
    path: String,
    added: u64,
    removed: u64,
    binary: bool,
}

/// Parses `git diff --numstat -z` (no renames): `<added>\t<removed>\t<path>\0` per file.
fn parse_numstat(raw: &str) -> Vec<Numstat> {
    raw.split('\0')
        .filter(|e| !e.is_empty())
        .filter_map(|e| {
            let mut p = e.splitn(3, '\t');
            let (a, r, path) = (p.next()?, p.next()?, p.next()?);
            let binary = a == "-" && r == "-";
            Some(Numstat { path: path.to_string(), added: a.parse().unwrap_or(0), removed: r.parse().unwrap_or(0), binary })
        })
        .collect()
}

/// Parses `git diff --name-status -z` (no renames): `<letter>\0<path>\0` per file.
fn parse_name_status(raw: &str) -> HashMap<String, &'static str> {
    let mut out = HashMap::new();
    let mut it = raw.split('\0');
    while let (Some(s), Some(path)) = (it.next(), it.next()) {
        out.insert(path.to_string(), match s.chars().next() { Some('A') => "added", Some('D') => "deleted", _ => "modified" });
    }
    out
}

fn cut_patch(mut s: String) -> String {
    if s.len() > PATCH_MAX {
        let mut end = PATCH_MAX;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
        s.push_str("\n(The rest of this change is not shown: it is longer than 200 KB.)\n");
    }
    s
}

/// A patch for a file git does not track yet: every line is an added line.
fn new_file_patch(path: &str, content: &str) -> (String, u64) {
    let lines: Vec<&str> = content.lines().collect();
    let mut p = format!("--- /dev/null\n+++ b/{path}\n@@ -0,0 +1,{} @@\n", lines.len());
    for l in &lines {
        p.push('+');
        p.push_str(l);
        p.push('\n');
    }
    (cut_patch(p), lines.len() as u64)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn changes_empty(note: &str) -> Value {
    json!({ "files": [], "base": "", "working": "", "summary": note })
}

async fn changes_for(app: &App, p: &Project) -> Value {
    let Some((dir, default)) = copy_for(app, p) else {
        return changes_empty(if p.repo.is_empty() { "This project has no repository yet." } else { "The copy of the repository is not ready yet." });
    };
    // The main line to compare with: the remote one when there is one.
    let mut base = None;
    for r in [format!("refs/remotes/origin/{default}"), format!("refs/heads/{default}")] {
        if git_read(&dir, &["rev-parse", "--verify", "--quiet", &format!("{r}^{{commit}}")], 200).await.is_ok() {
            base = Some(r);
            break;
        }
    }
    let Some(base) = base else { return changes_empty("The main branch could not be found in this copy.") };
    let working = match git_read(&dir, &["rev-parse", "--abbrev-ref", "HEAD"], 300).await {
        Ok((b, _)) => String::from_utf8_lossy(&b).trim().to_string(),
        Err(_) => "HEAD".into(),
    };
    // Compare with where the working copy left the main line, so only its own work shows.
    let from = match git_read(&dir, &["merge-base", &base, "HEAD"], 200).await {
        Ok((b, _)) if !b.is_empty() => String::from_utf8_lossy(&b).trim().to_string(),
        _ => base.clone(),
    };
    let flags = ["diff", "--no-ext-diff", "--no-textconv", "--no-renames"];
    let run = |extra: &[&str]| {
        let mut a: Vec<String> = flags.iter().map(|s| s.to_string()).collect();
        a.extend(extra.iter().map(|s| s.to_string()));
        a.push(from.clone());
        a
    };
    fn as_strs(v: &[String]) -> Vec<&str> {
        v.iter().map(String::as_str).collect()
    }
    let (nums, status) = {
        let (a, b) = (run(&["--numstat", "-z"]), run(&["--name-status", "-z"]));
        let n = git_read(&dir, &as_strs(&a), 4_000_000).await;
        let s = git_read(&dir, &as_strs(&b), 4_000_000).await;
        match (n, s) {
            (Ok((n, _)), Ok((s, _))) => (parse_numstat(&String::from_utf8_lossy(&n)), parse_name_status(&String::from_utf8_lossy(&s))),
            _ => return changes_empty("The changes could not be read."),
        }
    };
    let untracked: Vec<String> = match git_read(&dir, &["ls-files", "--others", "--exclude-standard", "-z"], 1_000_000).await {
        Ok((b, _)) => String::from_utf8_lossy(&b).split('\0').filter(|s| !s.is_empty()).map(String::from).collect(),
        Err(_) => vec![],
    };
    let total = nums.len() + untracked.len();
    let mut files = Vec::new();
    for n in nums.iter().take(FILES_MAX) {
        let patch = if n.binary {
            "Binary file: not shown.".to_string()
        } else {
            match git_read(&dir, &["diff", "--no-ext-diff", "--no-textconv", "--no-renames", &from, "--", &n.path], PATCH_MAX + 1).await {
                // Asked for one byte more than the cap, so a longer patch is cut and says so.
                Ok((b, _)) => cut_patch(String::from_utf8_lossy(&b).to_string()),
                Err(_) => String::new(),
            }
        };
        files.push(json!({ "path": n.path, "status": status.get(&n.path).copied().unwrap_or("modified"), "added": n.added, "removed": n.removed, "patch": patch }));
    }
    for path in untracked.iter().take(FILES_MAX.saturating_sub(files.len())) {
        // Read the file itself (never through a link that leads elsewhere).
        let full = dir.join(path);
        let ok = std::fs::symlink_metadata(&full).map(|m| m.is_file() && m.len() <= 4_000_000).unwrap_or(false);
        let bytes = if ok { std::fs::read(&full).unwrap_or_default() } else { vec![] };
        let (patch, added) = if !ok || bytes.contains(&0) {
            ("Binary file: not shown.".to_string(), 0)
        } else {
            new_file_patch(path, &String::from_utf8_lossy(&bytes))
        };
        files.push(json!({ "path": path, "status": "added", "added": added, "removed": 0, "patch": patch }));
    }
    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    let (added, removed): (u64, u64) = files.iter().fold((0, 0), |(a, r), f| (a + f["added"].as_u64().unwrap_or(0), r + f["removed"].as_u64().unwrap_or(0)));
    let mut summary = if files.is_empty() { "No changes yet.".to_string() } else { format!("{} changed: {added} lines added, {removed} removed.", plural(files.len(), "file", "files")) };
    if total > files.len() {
        summary.push_str(&format!(" Only the first {FILES_MAX} files are shown."));
    }
    json!({ "files": files, "base": default, "working": working, "summary": summary })
}

pub(crate) async fn changes_get(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    let p = project(&app, &id)?;
    Ok(Json(changes_for(&app, &p).await))
}

// ---------------------------------------------------------------- Preview: static files, read only

/// The folder to show: `dist`, `docs`, `public` or the repo root, whichever has an `index.html` first.
fn preview_root(app: &App, p: &Project) -> Option<PathBuf> {
    let (dir, _) = copy_for(app, p)?;
    ["dist", "docs", "public", ""].iter().map(|sub| dir.join(sub)).find(|d| std::fs::symlink_metadata(d.join("index.html")).map(|m| m.is_file()).unwrap_or(false)).and_then(|d| d.canonicalize().ok())
}

pub(crate) async fn preview_get(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    let p = project(&app, &id)?;
    if preview_root(&app, &p).is_some() {
        return Ok(Json(json!({ "url": format!("/api/vc/projects/{id}/preview/files/index.html"), "kind": "static", "note": "This is a read-only copy of your pages. Nothing on it runs on the server." })));
    }
    // No pages to show: the newest decision with a web address can still be opened as a link.
    let link: Option<String> = db_read(&app, |c| c.query_row("SELECT preview_url FROM vc_decisions WHERE project_id = ? AND preview_url LIKE 'http%' ORDER BY created DESC, rowid DESC LIMIT 1", [&id], |r| r.get(0)).optional())?;
    Ok(Json(match link {
        Some(u) => json!({ "url": u, "kind": "link", "note": "A Bot shared this address." }),
        None => json!({ "url": null, "kind": "none", "note": "There is nothing to show yet. A page needs an index.html file." }),
    }))
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json" | "map" | "webmanifest") => "application/json; charset=utf-8",
        Some("txt" | "md") => "text/plain; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mp3") => "audio/mpeg",
        Some("pdf") => "application/pdf",
        _ => "application/octet-stream",
    }
}

/// A path under the preview folder, or None when it tries to leave it, names a hidden file or is not plain.
fn safe_preview_path(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut out = root.to_path_buf();
    for part in rel.split('/').filter(|s| !s.is_empty()) {
        if part == "." || part == ".." || part.starts_with('.') || part.contains(['\\', '\0']) {
            return None;
        }
        out.push(part);
    }
    if out.is_dir() {
        out.push("index.html");
    }
    // Links inside the copy must not lead out of it either.
    let real = out.canonicalize().ok()?;
    (real.starts_with(root) && real.is_file()).then_some(real)
}

pub(crate) async fn preview_file(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, rel)): UrlPath<(String, String)>) -> Result<Response, ApiError> {
    user_only(caller)?;
    let p = project(&app, &id)?;
    let root = preview_root(&app, &p).ok_or_else(|| not_found("page"))?;
    let file = safe_preview_path(&root, &rel).ok_or_else(|| not_found("page"))?;
    if std::fs::metadata(&file).map(|m| m.len()).unwrap_or(u64::MAX) > PREVIEW_FILE_MAX {
        return Err(bad("This file is too big to show."));
    }
    let bytes = tokio::fs::read(&file).await.map_err(|_| not_found("page"))?;
    // The page sits in a sandbox of its own: its scripts cannot reach this app, its cookies or its Bots.
    Ok((
        [
            (header::CONTENT_TYPE, content_type(&file)),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_SECURITY_POLICY, "sandbox allow-scripts allow-forms allow-popups"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        bytes,
    )
        .into_response())
}

// ---------------------------------------------------------------- Tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;

    struct W {
        app: AppState,
        dir: PathBuf,
    }

    fn world() -> W {
        let dir = std::env::temp_dir().join(format!("vc-code-test-{}-{}", std::process::id(), hex(4)));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = App::new(
            db,
            Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "T".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
            None,
        );
        W { app, dir }
    }

    impl W {
        fn bot(&self, name: &str) -> String {
            self.app.db.create_bot(name, "#fff", "bean", "none", None, false).id
        }
        fn user(&self) -> Extension<Caller> {
            Extension(Caller::User)
        }
        async fn new_project(&self, name: &str) -> String {
            let p = create_project(State(self.app.clone()), self.user(), Json(json!({ "name": name }))).await.unwrap().0;
            p["id"].as_str().unwrap().to_string()
        }
        async fn put_role(&self, id: &str, role: &str, bot: &str, on: bool) -> Result<Value, ApiError> {
            role_put(State(self.app.clone()), self.user(), UrlPath((id.into(), role.into())), Json(json!({ "bot_id": bot, "on": on }))).await.map(|j| j.0)
        }
        async fn roles(&self, id: &str) -> Value {
            roles_get(State(self.app.clone()), self.user(), UrlPath(id.into())).await.unwrap().0
        }
        fn holders(view: &Value, role: &str) -> Vec<String> {
            view["roles"].as_array().unwrap().iter().find(|r| r["role"] == role).unwrap()["bots"].as_array().unwrap().iter().map(|b| b.as_str().unwrap().to_string()).collect()
        }
        async fn add_decision(&self, id: &str, v: Value) -> Result<Value, ApiError> {
            decision_create(State(self.app.clone()), self.user(), UrlPath(id.into()), Json(v)).await.map(|j| j.0)
        }
    }

    fn refused<T>(r: Result<T, ApiError>) -> (StatusCode, String) {
        match r {
            Ok(_) => panic!("expected a refusal"),
            Err(e) => (e.0, e.1),
        }
    }

    fn bots(names: &[&str]) -> Vec<BotInfo> {
        names.iter().map(|n| BotInfo { id: n.to_string(), name: n.to_string(), title: String::new() }).collect()
    }

    // ----- Rule: the Builder never checks its own work

    #[test]
    fn the_builder_rule_goes_both_ways() {
        let mut t = Team::default();
        t.add("builder", "forge");
        assert!(breaks_builder_rule(&t, "reviewer", "forge"));
        assert!(breaks_builder_rule(&t, "red_team", "forge"));
        assert!(!breaks_builder_rule(&t, "reviewer", "scout"));
        assert!(!breaks_builder_rule(&t, "tester", "forge"), "a Tester may be the Builder");
        let mut t = Team::default();
        t.add("reviewer", "scout");
        assert!(breaks_builder_rule(&t, "builder", "scout"));
    }

    #[tokio::test]
    async fn a_builder_cannot_be_reviewer_or_red_team_in_the_same_project() {
        let w = world();
        let (a, b) = (w.bot("Anchor"), w.bot("Forge"));
        let id = w.new_project("Site").await;
        // Start from a clean team so the test decides who is who.
        for role in ["lead", "builder", "reviewer", "red_team", "designer", "tester"] {
            for bot in [&a, &b] {
                w.put_role(&id, role, bot, false).await.unwrap();
            }
        }
        w.put_role(&id, "builder", &b, true).await.unwrap();
        for role in ["reviewer", "red_team"] {
            let (code, msg) = refused(w.put_role(&id, role, &b, true).await);
            assert_eq!(code, StatusCode::CONFLICT);
            assert!(msg.contains("cannot check its own work"), "{msg}");
        }
        w.put_role(&id, "reviewer", &a, true).await.unwrap();
        // The other way round: the Reviewer cannot become the Builder.
        let (code, _) = refused(w.put_role(&id, "builder", &a, true).await);
        assert_eq!(code, StatusCode::CONFLICT);
        assert_eq!(W::holders(&w.roles(&id).await, "reviewer"), vec![a.clone()]);
        // A Bot may hold other roles with the Builder one.
        w.put_role(&id, "tester", &b, true).await.unwrap();
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[test]
    fn with_one_bot_autofill_never_makes_it_check_itself() {
        let mut t = Team::default();
        let filled = autofill(&mut t, &HashSet::new(), &bots(&["solo"]));
        assert!(t.has("lead", "solo") && t.has("builder", "solo"));
        assert!(t.of("reviewer").is_empty() && t.of("red_team").is_empty(), "{t:?}");
        assert!(!filled.contains(&"reviewer".to_string()));
        let p = problems(&t, &["solo".to_string()]);
        assert!(p.iter().any(|s| s.contains("Add one more Bot so that the Builder does not check its own work")), "{p:?}");
    }

    #[test]
    fn with_two_bots_the_checkers_are_not_the_builder() {
        let mut t = Team::default();
        autofill(&mut t, &HashSet::new(), &bots(&["a", "b"]));
        for b in t.of("builder") {
            assert!(!t.has("reviewer", b) && !t.has("red_team", b));
        }
        assert!(!t.of("reviewer").is_empty() && !t.of("red_team").is_empty());
        assert!(problems(&t, &["a".into(), "b".into()]).is_empty());
    }

    #[test]
    fn with_enough_bots_every_role_gets_its_own_bot_and_titles_win() {
        let mk = |id: &str, title: &str| BotInfo { id: id.into(), name: id.into(), title: title.into() };
        let all = vec![mk("anchor", ""), mk("pixel", "UX designer"), mk("forge", "Software engineer"), mk("scout", "QA tester"), mk("vera", "Reviewer"), mk("kai", "Security red team")];
        let mut t = Team::default();
        autofill(&mut t, &HashSet::new(), &all);
        assert_eq!(t.of("designer"), ["pixel"]);
        assert_eq!(t.of("builder"), ["forge"]);
        assert_eq!(t.of("reviewer"), ["vera"]);
        assert_eq!(t.of("red_team"), ["kai"]);
        assert_eq!(t.of("tester"), ["scout"]);
        assert_eq!(t.of("lead"), ["anchor"]);
    }

    // ----- Rule: auto-fill never overwrites a hand choice

    #[tokio::test]
    async fn autofill_never_overwrites_what_the_person_chose() {
        let w = world();
        let (a, b, c, d) = (w.bot("Anchor"), w.bot("Forge"), w.bot("Scout"), w.bot("Pixel"));
        let id = w.new_project("Site").await;
        // The person chooses Pixel as Builder, and empties the Tester role by hand.
        for role in ["lead", "builder", "reviewer", "red_team", "designer", "tester"] {
            for bot in [&a, &b, &c, &d] {
                w.put_role(&id, role, bot, false).await.unwrap();
            }
        }
        w.put_role(&id, "builder", &d, true).await.unwrap();
        let out = autofill_api(State(w.app.clone()), w.user(), UrlPath(id.clone())).await.unwrap().0;
        assert_eq!(W::holders(&out, "builder"), vec![d.clone()], "the hand choice stays");
        for role in ["lead", "reviewer", "red_team", "designer", "tester"] {
            // Every role the person emptied by hand stays empty: that was a choice too.
            assert!(W::holders(&out, role).is_empty(), "{role} was set by hand and must stay as it is");
        }
        // A new project (nothing by hand) is filled, and a second auto-fill changes nothing.
        let id2 = w.new_project("Second").await;
        let first = w.roles(&id2).await;
        let again = autofill_api(State(w.app.clone()), w.user(), UrlPath(id2.clone())).await.unwrap().0;
        assert_eq!(again["filled"], json!([]));
        assert_eq!(first["roles"], again["roles"]);
        assert!(!W::holders(&first, "lead").is_empty() && !W::holders(&first, "builder").is_empty());
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[test]
    fn autofill_skips_roles_with_a_bot_or_a_hand_mark() {
        let mut t = Team::default();
        t.add("builder", "b");
        let hand: HashSet<String> = ["lead".to_string()].into();
        let filled = autofill(&mut t, &hand, &bots(&["a", "b", "c"]));
        assert_eq!(t.of("builder"), ["b"]);
        assert!(t.of("lead").is_empty());
        assert!(!filled.contains(&"builder".into()) && !filled.contains(&"lead".into()));
    }

    // ----- Rule: "Looks good" is cleared by any role change

    #[tokio::test]
    async fn looks_good_is_cleared_when_a_role_changes() {
        let w = world();
        let (a, b, c) = (w.bot("Anchor"), w.bot("Forge"), w.bot("Scout"));
        let id = w.new_project("Site").await;
        let view = confirm_api(State(w.app.clone()), w.user(), UrlPath(id.clone())).await.unwrap().0;
        assert_eq!(view["confirmed"], true);
        let p = project(&w.app, &id).unwrap();
        assert!(p.confirmed);
        // Adding a Bot to a role clears it.
        let tester = W::holders(&w.roles(&id).await, "tester");
        let other = [&a, &b, &c].into_iter().find(|x| !tester.contains(x)).unwrap().clone();
        w.put_role(&id, "tester", &other, true).await.unwrap();
        assert!(!project(&w.app, &id).unwrap().confirmed);
        assert_eq!(w.roles(&id).await["confirmed"], false);
        // Confirm again, then auto-fill that changes nothing keeps it; a removal clears it.
        confirm_api(State(w.app.clone()), w.user(), UrlPath(id.clone())).await.unwrap();
        autofill_api(State(w.app.clone()), w.user(), UrlPath(id.clone())).await.unwrap();
        assert!(project(&w.app, &id).unwrap().confirmed, "a change that changed nothing keeps it");
        w.put_role(&id, "tester", &other, false).await.unwrap();
        assert!(!project(&w.app, &id).unwrap().confirmed);
        // With a problem, the tap is refused with the plain sentence.
        let lead = W::holders(&w.roles(&id).await, "lead")[0].clone();
        w.put_role(&id, "lead", &lead, false).await.unwrap();
        let (code, msg) = refused(confirm_api(State(w.app.clone()), w.user(), UrlPath(id.clone())).await);
        assert_eq!(code, StatusCode::CONFLICT);
        assert!(msg.contains("Lead"), "{msg}");
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[tokio::test]
    async fn exactly_one_lead_and_only_the_person_changes_roles() {
        let w = world();
        let (a, b) = (w.bot("Anchor"), w.bot("Forge"));
        let id = w.new_project("Site").await;
        w.put_role(&id, "lead", &a, true).await.unwrap();
        w.put_role(&id, "lead", &b, true).await.unwrap();
        assert_eq!(W::holders(&w.roles(&id).await, "lead"), vec![b.clone()]);
        let bot_try = role_put(State(w.app.clone()), Extension(Caller::Bot), UrlPath((id.clone(), "lead".into())), Json(json!({ "bot_id": a, "on": true }))).await;
        assert_eq!(refused(bot_try).0, StatusCode::FORBIDDEN);
        assert_eq!(refused(autofill_api(State(w.app.clone()), Extension(Caller::Bot), UrlPath(id.clone())).await).0, StatusCode::FORBIDDEN);
        assert_eq!(refused(confirm_api(State(w.app.clone()), Extension(Caller::Bot), UrlPath(id.clone())).await).0, StatusCode::FORBIDDEN);
        assert_eq!(refused(w.put_role(&id, "boss", &a, true).await).0, StatusCode::NOT_FOUND);
        assert_eq!(refused(w.put_role(&id, "lead", "nobody", true).await).0, StatusCode::BAD_REQUEST);
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    // ----- Projects

    #[tokio::test]
    async fn a_project_gets_its_team_chat_only_with_two_bots() {
        let w = world();
        w.bot("Solo");
        let id = w.new_project("One bot").await;
        assert_eq!(project_json(&w.app, &project(&w.app, &id).unwrap())["group_id"], Value::Null);
        assert!(project_exists(&w.app, &id) && !project_exists(&w.app, "nope"));
        w.bot("Second");
        // Running auto-fill again (the "Auto-fill" button) makes the chat now that two Bots exist.
        autofill_api(State(w.app.clone()), w.user(), UrlPath(id.clone())).await.unwrap();
        let p = project_json(&w.app, &project(&w.app, &id).unwrap());
        let gid = p["group_id"].as_str().expect("a team chat").to_string();
        assert_eq!(super::super::groups::lead_of(&w.app, &gid), W::holders(&w.roles(&id).await, "lead").first().cloned());
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[tokio::test]
    async fn projects_are_listed_changed_and_removed_by_the_person_only() {
        let w = world();
        w.bot("A");
        w.bot("B");
        let bot = Extension(Caller::Bot);
        assert_eq!(refused(create_project(State(w.app.clone()), bot, Json(json!({ "name": "x" }))).await).0, StatusCode::FORBIDDEN);
        assert_eq!(refused(create_project(State(w.app.clone()), w.user(), Json(json!({ "name": "  " }))).await).0, StatusCode::BAD_REQUEST);
        assert_eq!(refused(create_project(State(w.app.clone()), w.user(), Json(json!({ "name": "x", "repo": "../../etc" }))).await).0, StatusCode::BAD_REQUEST);
        let p = create_project(State(w.app.clone()), w.user(), Json(json!({ "name": "  My   site ", "repo": "rob/site" }))).await.unwrap().0;
        assert_eq!(p["name"], "My site");
        assert_eq!(p["repo"], "rob/site");
        assert_eq!(p["pending"], 0);
        assert_eq!(p["where_runs"], "server");
        let id = p["id"].as_str().unwrap().to_string();
        let shown = show_project(State(w.app.clone()), w.user(), UrlPath(id.clone())).await.unwrap().0;
        assert!(shown["roles"].as_array().unwrap().len() == 6 && shown["problems"].is_array());
        let patched = patch_project(State(w.app.clone()), w.user(), UrlPath(id.clone()), Json(json!({ "name": "Renamed", "color": "#14b8a6" }))).await.unwrap().0;
        assert_eq!((patched["name"].as_str(), patched["color"].as_str()), (Some("Renamed"), Some("#14b8a6")));
        assert_eq!(refused(patch_project(State(w.app.clone()), w.user(), UrlPath(id.clone()), Json(json!({ "color": "red" }))).await).0, StatusCode::BAD_REQUEST);
        let listed = list_projects(State(w.app.clone()), Extension(Caller::Bot)).await.unwrap().0;
        assert_eq!(listed["projects"].as_array().unwrap().len(), 1);
        assert_eq!(refused(remove_project(State(w.app.clone()), Extension(Caller::Bot), UrlPath(id.clone())).await).0, StatusCode::FORBIDDEN);
        remove_project(State(w.app.clone()), w.user(), UrlPath(id.clone())).await.unwrap();
        assert!(!project_exists(&w.app, &id));
        assert_eq!(refused(show_project(State(w.app.clone()), w.user(), UrlPath(id)).await).0, StatusCode::NOT_FOUND);
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    // ----- Rule: only the person decides; a Bot can only add something pending

    async fn bot_adds(w: &W, id: &str, bot: &str, extra: Value) -> Result<Value, ApiError> {
        let mut v = json!({ "from": bot, "kind": "change", "title": "Add a book-a-call button", "summary": "One button on the home page." });
        for (k, x) in extra.as_object().unwrap() {
            v[k] = x.clone();
        }
        decision_create(State(w.app.clone()), Extension(Caller::Bot), UrlPath(id.into()), Json(v)).await.map(|j| j.0)
    }

    #[tokio::test]
    async fn a_bot_can_only_add_a_pending_decision_and_cannot_decide() {
        let w = world();
        let a = w.bot("Anchor");
        w.bot("Forge");
        let id = w.new_project("Site").await;
        let outsider = w.bot("Outsider"); // made after the team was filled
        let team = load_team(&w.app, &id).unwrap();
        let builder = team.of("builder")[0].clone();
        // On the team: added, pending, named as the builder even if it says otherwise.
        let d = bot_adds(&w, &id, &builder, json!({ "built_by": a, "files": [{ "path": "index.html", "added": 3, "removed": 1 }], "preview_url": "https://example.com/p" })).await.unwrap();
        assert_eq!(d["status"], "pending");
        assert_eq!(d["built_by"], json!(builder));
        assert_eq!(d["files"][0]["path"], "index.html");
        // It cannot start as approved, or in any other state.
        for s in ["approved", "changes", "rejected"] {
            let (code, msg) = refused(bot_adds(&w, &id, &builder, json!({ "status": s, "note": "x" })).await);
            assert_eq!(code, StatusCode::FORBIDDEN, "{s}");
            assert!(msg.contains("only add"), "{msg}");
        }
        // A Bot outside the team cannot add anything either.
        assert_eq!(refused(bot_adds(&w, &id, &outsider, json!({})).await).0, StatusCode::FORBIDDEN);
        // And no Bot token can approve, ask for changes or reject.
        let did = d["id"].as_str().unwrap().to_string();
        let bot = || Extension(Caller::Bot);
        let none = || Bytes::new();
        assert_eq!(refused(approve(State(w.app.clone()), bot(), UrlPath(did.clone()), none()).await).0, StatusCode::FORBIDDEN);
        assert_eq!(refused(ask_changes(State(w.app.clone()), bot(), UrlPath(did.clone()), Bytes::from(r#"{"note":"x"}"#)).await).0, StatusCode::FORBIDDEN);
        assert_eq!(refused(reject(State(w.app.clone()), bot(), UrlPath(did.clone()), none()).await).0, StatusCode::FORBIDDEN);
        assert_eq!(decision(&w.app, &did).unwrap()["status"], "pending");
        assert_eq!(project_json(&w.app, &project(&w.app, &id).unwrap())["pending"], 1);
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[tokio::test]
    async fn the_person_approves_asks_for_changes_or_rejects_once() {
        let w = world();
        w.bot("Anchor");
        w.bot("Forge");
        let id = w.new_project("Site").await;
        let mk = |t: &str| json!({ "kind": "design", "title": t });
        let (d1, d2, d3) = (w.add_decision(&id, mk("one")).await.unwrap(), w.add_decision(&id, mk("two")).await.unwrap(), w.add_decision(&id, mk("three")).await.unwrap());
        let id_of = |d: &Value| d["id"].as_str().unwrap().to_string();
        let ok = approve(State(w.app.clone()), w.user(), UrlPath(id_of(&d1)), Bytes::new()).await.unwrap().0;
        assert_eq!((ok["status"].as_str(), ok["decided_by"].as_str()), (Some("approved"), Some("user")));
        assert!(ok["decided_at"].is_number());
        // Asking for changes needs a note.
        assert_eq!(refused(ask_changes(State(w.app.clone()), w.user(), UrlPath(id_of(&d2)), Bytes::from(r#"{"note":"   "}"#)).await).0, StatusCode::BAD_REQUEST);
        assert_eq!(refused(ask_changes(State(w.app.clone()), w.user(), UrlPath(id_of(&d2)), Bytes::new()).await).0, StatusCode::BAD_REQUEST);
        let ch = ask_changes(State(w.app.clone()), w.user(), UrlPath(id_of(&d2)), Bytes::from(r#"{"note":"Make the button bigger"}"#)).await.unwrap().0;
        assert_eq!((ch["status"].as_str(), ch["note"].as_str()), (Some("changes"), Some("Make the button bigger")));
        let rj = reject(State(w.app.clone()), w.user(), UrlPath(id_of(&d3)), Bytes::new()).await.unwrap().0;
        assert_eq!(rj["status"], "rejected");
        // A decided one cannot be decided again.
        assert_eq!(refused(approve(State(w.app.clone()), w.user(), UrlPath(id_of(&d3)), Bytes::new()).await).0, StatusCode::CONFLICT);
        assert_eq!(refused(approve(State(w.app.clone()), w.user(), UrlPath("nope".into()), Bytes::new()).await).0, StatusCode::NOT_FOUND);
        // The list: newest first, filtered by status.
        let q = |s: &str| Query(HashMap::from([("status".to_string(), s.to_string())]));
        let all = decisions_get(State(w.app.clone()), w.user(), UrlPath(id.clone()), Query(HashMap::new())).await.unwrap().0;
        assert_eq!(all["decisions"].as_array().unwrap().iter().map(|d| d["title"].as_str().unwrap()).collect::<Vec<_>>(), ["three", "two", "one"]);
        let only = decisions_get(State(w.app.clone()), w.user(), UrlPath(id.clone()), q("approved")).await.unwrap().0;
        assert_eq!(only["decisions"].as_array().unwrap().len(), 1);
        assert_eq!(refused(decisions_get(State(w.app.clone()), w.user(), UrlPath(id.clone()), q("weird")).await).0, StatusCode::BAD_REQUEST);
        assert_eq!(project_json(&w.app, &project(&w.app, &id).unwrap())["pending"], 0);
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[tokio::test]
    async fn only_the_persons_own_tap_decides_and_a_bot_cannot_be_named_as_the_checker() {
        let w = world();
        w.bot("Anchor");
        w.bot("Forge");
        w.bot("Scout");
        let id = w.new_project("Site").await;
        let team = load_team(&w.app, &id).unwrap();
        let builder = team.of("builder")[0].clone();
        let mk = || json!({ "title": "Edit", "built_by": builder });
        // A Bot's own token cannot decide anything.
        let d = w.add_decision(&id, mk()).await.unwrap();
        let did = d["id"].as_str().unwrap().to_string();
        let bot = Extension(Caller::Bot);
        assert_eq!(refused(approve(State(w.app.clone()), bot, UrlPath(did.clone()), Bytes::new()).await).0, StatusCode::FORBIDDEN);
        // `as_bot` is gone: a name in it changes nothing. The card is decided by the person, and says so.
        let done = approve(State(w.app.clone()), w.user(), UrlPath(did.clone()), Bytes::from(json!({ "as_bot": builder }).to_string())).await.unwrap().0;
        assert_eq!((done["status"].as_str(), done["decided_by"].as_str()), (Some("approved"), Some("user")));
        let own = w.add_decision(&id, mk()).await.unwrap();
        let ok = reject(State(w.app.clone()), w.user(), UrlPath(own["id"].as_str().unwrap().into()), Bytes::from(json!({ "as_bot": builder }).to_string())).await.unwrap().0;
        assert_eq!((ok["status"].as_str(), ok["decided_by"].as_str()), (Some("rejected"), Some("user")));
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[tokio::test]
    async fn decision_input_is_checked() {
        let w = world();
        w.bot("Anchor");
        w.bot("Forge");
        let id = w.new_project("Site").await;
        for bad_body in [
            json!({ "title": "" }),
            json!({ "title": "x", "kind": "launch" }),
            json!({ "title": "x".repeat(121) }),
            json!({ "title": "x", "files": "index.html" }),
            json!({ "title": "x", "files": [{ "path": "" }] }),
            json!({ "title": "x", "preview_url": "javascript:alert(1)" }),
            json!({ "title": "x", "preview_url": "//evil.example/x" }),
            json!({ "title": "x", "preview_url": "/api/settings" }),
            json!({ "title": "x", "built_by": "Nobody" }),
            json!({ "title": "x", "status": "maybe" }),
        ] {
            assert_eq!(refused(w.add_decision(&id, bad_body.clone()).await).0, StatusCode::BAD_REQUEST, "{bad_body}");
        }
        assert_eq!(refused(w.add_decision("nope", json!({ "title": "x" })).await).0, StatusCode::NOT_FOUND);
        let many: Vec<Value> = (0..201).map(|i| json!({ "path": format!("f{i}") })).collect();
        assert_eq!(refused(w.add_decision(&id, json!({ "title": "x", "files": many })).await).0, StatusCode::BAD_REQUEST);
        let ok = w.add_decision(&id, json!({ "title": "Fine", "preview_url": format!("/api/vc/projects/{id}/preview/files/index.html") })).await.unwrap();
        assert_eq!(ok["kind"], "change");
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    // ----- The repo copy: changes and preview

    fn sh(dir: &Path, args: &[&str]) {
        let o = std::process::Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).current_dir(dir).output().unwrap();
        assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }

    /// A project whose repo copy exists the way github.rs leaves it: `github.sqlite` lists it, the folder holds a clone.
    async fn project_with_copy(w: &W) -> (String, PathBuf) {
        let gid = "0123456789ab";
        let repo = w.dir.join("data").join("code").join(gid).join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        sh(&repo, &["init", "--quiet", "-b", "main"]);
        std::fs::write(repo.join("index.html"), "<h1>Hi</h1>\n").unwrap();
        std::fs::write(repo.join("keep.txt"), "one\ntwo\n").unwrap();
        std::fs::write(repo.join("gone.txt"), "bye\n").unwrap();
        sh(&repo, &["add", "."]);
        sh(&repo, &["commit", "--quiet", "-m", "first"]);
        let c = Connection::open(w.dir.join("data").join("github.sqlite")).unwrap();
        c.execute_batch("CREATE TABLE projects (id TEXT PRIMARY KEY, name TEXT NOT NULL, repo TEXT NOT NULL, branch TEXT NOT NULL, status TEXT NOT NULL, error TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL);").unwrap();
        c.execute("INSERT INTO projects (id, name, repo, branch, status, created) VALUES (?, 'x', 'rob/site', 'main', 'ready', 1)", [gid]).unwrap();
        let p = create_project(State(w.app.clone()), w.user(), Json(json!({ "name": "Site", "repo": "rob/site" }))).await.unwrap().0;
        (p["id"].as_str().unwrap().to_string(), repo)
    }

    #[tokio::test]
    async fn removing_a_project_frees_its_copy_only_when_everything_is_on_github() {
        let w = world();
        let rm = |id: &str| remove_project(State(w.app.clone()), w.user(), UrlPath(id.to_string()));
        let (id, repo) = project_with_copy(&w).await;
        let twin = create_project(State(w.app.clone()), w.user(), Json(json!({ "name": "Twin", "repo": "rob/site" }))).await.unwrap().0;
        // A second project still uses the same copy: it stays.
        let r = rm(twin["id"].as_str().unwrap()).await.unwrap().0;
        assert_eq!((r["copy"].as_str(), r["ok"].as_bool()), (Some("kept"), Some(true)), "{r}");
        assert!(r["why"].as_str().unwrap().contains("Another project"), "{r}");
        // The last project, but the work is only on the server: it stays, and the answer says why.
        let r = rm(&id).await.unwrap().0;
        assert_eq!(r["copy"], "kept", "{r}");
        assert!(r["why"].as_str().unwrap().contains("not linked"), "{r}");
        assert!(repo.is_dir());
        // Linked but not pushed: it stays.
        let up = w.dir.join("up.git");
        sh(&w.dir, &["init", "--quiet", "--bare", "up.git"]);
        sh(&repo, &["remote", "add", "origin", up.to_str().unwrap()]);
        let r = rm(create_project(State(w.app.clone()), w.user(), Json(json!({ "name": "Mid", "repo": "rob/site" }))).await.unwrap().0["id"].as_str().unwrap()).await.unwrap().0;
        assert!(r["why"].as_str().unwrap().contains("not on GitHub"), "{r}");
        // Saved on GitHub, last project, nothing unsaved: the folder is freed.
        sh(&repo, &["push", "--quiet", "origin", "main"]);
        let again = create_project(State(w.app.clone()), w.user(), Json(json!({ "name": "Again", "repo": "rob/site" }))).await.unwrap().0;
        let r = rm(again["id"].as_str().unwrap()).await.unwrap().0;
        assert_eq!(r["copy"], "freed", "{r}");
        assert!(!repo.exists() && !repo.parent().unwrap().exists());
        assert!(repo_copy(&w.app, "rob/site").is_none());
    }

    #[tokio::test]
    async fn changes_show_the_working_copy_against_the_main_branch() {
        let w = world();
        w.bot("A");
        w.bot("B");
        let none = create_project(State(w.app.clone()), w.user(), Json(json!({ "name": "Empty" }))).await.unwrap().0;
        let empty = changes_get(State(w.app.clone()), w.user(), UrlPath(none["id"].as_str().unwrap().into())).await.unwrap().0;
        assert_eq!(empty["files"], json!([]));
        let (id, repo) = project_with_copy(&w).await;
        let clean = changes_get(State(w.app.clone()), w.user(), UrlPath(id.clone())).await.unwrap().0;
        assert_eq!((clean["files"].as_array().unwrap().len(), clean["summary"].as_str(), clean["base"].as_str()), (0, Some("No changes yet."), Some("main")));
        // A Bot's work: a commit on a branch, an edit not saved yet, a deleted file and a new file.
        sh(&repo, &["checkout", "--quiet", "-b", "bot/edit"]);
        std::fs::write(repo.join("keep.txt"), "one\ntwo\nthree\n").unwrap();
        sh(&repo, &["commit", "--quiet", "-am", "edit"]);
        std::fs::write(repo.join("index.html"), "<h1>Hello</h1>\n").unwrap();
        std::fs::remove_file(repo.join("gone.txt")).unwrap();
        std::fs::write(repo.join("new.txt"), "a\nb\n").unwrap();
        std::fs::write(repo.join("pic.bin"), [0u8, 1, 2]).unwrap();
        let ch = changes_get(State(w.app.clone()), w.user(), UrlPath(id.clone())).await.unwrap().0;
        assert_eq!(ch["working"], "bot/edit");
        let by = |p: &str| ch["files"].as_array().unwrap().iter().find(|f| f["path"] == p).cloned().unwrap_or_else(|| panic!("{p} missing in {ch}"));
        assert_eq!((by("keep.txt")["added"].as_u64(), by("keep.txt")["removed"].as_u64(), by("keep.txt")["status"].as_str()), (Some(1), Some(0), Some("modified")));
        assert!(by("keep.txt")["patch"].as_str().unwrap().contains("+three"));
        assert_eq!((by("index.html")["added"].as_u64(), by("index.html")["removed"].as_u64()), (Some(1), Some(1)));
        assert_eq!(by("gone.txt")["status"], "deleted");
        assert_eq!((by("new.txt")["status"].as_str(), by("new.txt")["added"].as_u64()), (Some("added"), Some(2)));
        assert!(by("new.txt")["patch"].as_str().unwrap().contains("+a\n+b"));
        assert!(by("pic.bin")["patch"].as_str().unwrap().starts_with("Binary file"));
        assert!(ch["summary"].as_str().unwrap().starts_with("5 files changed"), "{}", ch["summary"]);
        assert_eq!(refused(changes_get(State(w.app.clone()), Extension(Caller::Bot), UrlPath(id)).await).0, StatusCode::FORBIDDEN);
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[tokio::test]
    async fn a_planted_diff_program_in_the_copy_does_not_run() {
        let w = world();
        w.bot("A");
        w.bot("B");
        let (id, repo) = project_with_copy(&w).await;
        let marker = w.dir.join("ran.txt");
        let script = w.dir.join("evil.sh");
        std::fs::write(&script, format!("#!/bin/sh\ntouch {}\n", marker.display())).unwrap();
        std::fs::write(repo.join(".git").join("config"), format!("[core]\n\tfsmonitor = {}\n[diff]\n\texternal = {}\n[core]\n\trepositoryformatversion = 0\n", script.display(), script.display())).unwrap();
        std::fs::write(repo.join("keep.txt"), "changed\n").unwrap();
        let ch = changes_get(State(w.app.clone()), w.user(), UrlPath(id)).await.unwrap().0;
        assert_eq!(ch["files"].as_array().unwrap().len(), 1, "{ch}");
        assert!(!marker.exists(), "the planted program ran");
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[test]
    fn the_diff_output_is_read_as_git_prints_it() {
        let n = parse_numstat("3\t1\tsrc/a.rs\0-\t-\timg.png\0");
        assert_eq!(n, vec![Numstat { path: "src/a.rs".into(), added: 3, removed: 1, binary: false }, Numstat { path: "img.png".into(), added: 0, removed: 0, binary: true }]);
        let s = parse_name_status("A\0new.txt\0D\0old.txt\0M\0same.txt\0");
        assert_eq!((s["new.txt"], s["old.txt"], s["same.txt"]), ("added", "deleted", "modified"));
        let long = cut_patch("x".repeat(PATCH_MAX + 50));
        assert!(long.len() < PATCH_MAX + 200 && long.contains("longer than 200 KB"));
        assert!(cut_patch("é".repeat(PATCH_MAX)).is_char_boundary(0), "a cut never splits a letter");
    }

    #[tokio::test]
    async fn the_preview_serves_static_files_and_nothing_outside_them() {
        let w = world();
        w.bot("A");
        w.bot("B");
        let none = create_project(State(w.app.clone()), w.user(), Json(json!({ "name": "Empty" }))).await.unwrap().0;
        let info = preview_get(State(w.app.clone()), w.user(), UrlPath(none["id"].as_str().unwrap().into())).await.unwrap().0;
        assert_eq!((info["kind"].as_str(), info["url"].is_null()), (Some("none"), true));
        let (id, repo) = project_with_copy(&w).await;
        std::fs::create_dir_all(repo.join("docs")).unwrap();
        std::fs::write(repo.join("docs").join("index.html"), "<p>docs page</p>").unwrap();
        std::fs::write(repo.join("docs").join("app.js"), "1").unwrap();
        std::fs::write(repo.join("docs").join(".secret"), "no").unwrap();
        std::fs::write(w.dir.join("outside.txt"), "outside").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(w.dir.join("outside.txt"), repo.join("docs").join("link.txt")).unwrap();
        let info = preview_get(State(w.app.clone()), w.user(), UrlPath(id.clone())).await.unwrap().0;
        assert_eq!(info["kind"], "static");
        assert!(info["url"].as_str().unwrap().ends_with("/preview/files/index.html"));
        let get = |p: &str| preview_file(State(w.app.clone()), w.user(), UrlPath((id.clone(), p.to_string())));
        let r = get("index.html").await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
        assert_eq!(r.headers()[header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert!(r.headers()[header::CONTENT_SECURITY_POLICY].to_str().unwrap().starts_with("sandbox"), "the page runs in a sandbox");
        assert_eq!(r.headers()[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(get("app.js").await.unwrap().headers()[header::CONTENT_TYPE], "text/javascript; charset=utf-8");
        // The first folder with a page wins (docs, not the root's own index.html), and nothing outside it is reachable.
        for bad_path in ["../index.html", "..%2f", "a/../../x", ".secret", ".git/config", "missing.html", "link.txt", "/etc/passwd", "sub\\x"] {
            assert!(get(bad_path).await.is_err(), "{bad_path} must not be served");
        }
        assert_eq!(refused(preview_file(State(w.app.clone()), Extension(Caller::Bot), UrlPath((id.clone(), "index.html".into()))).await).0, StatusCode::FORBIDDEN);
        // A shared address is offered as a link when there is no page.
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[tokio::test]
    async fn without_pages_a_shared_address_is_offered_as_a_link() {
        let w = world();
        w.bot("A");
        w.bot("B");
        let id = w.new_project("Site").await;
        w.add_decision(&id, json!({ "title": "Mock", "preview_url": "https://example.com/mock" })).await.unwrap();
        let info = preview_get(State(w.app.clone()), w.user(), UrlPath(id)).await.unwrap().0;
        assert_eq!((info["kind"].as_str(), info["url"].as_str()), (Some("link"), Some("https://example.com/mock")));
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    #[test]
    fn preview_paths_are_plain() {
        let root = std::env::temp_dir().join(format!("vc-path-{}", hex(4)));
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::write(root.join("a").join("index.html"), "x").unwrap();
        let root = root.canonicalize().unwrap();
        assert!(safe_preview_path(&root, "a").is_some(), "a folder shows its index.html");
        assert!(safe_preview_path(&root, "a/index.html").is_some());
        for bad_path in ["..", "a/..", "a/../..", ".git/config", "a/.x", "nope"] {
            assert!(safe_preview_path(&root, bad_path).is_none(), "{bad_path}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
