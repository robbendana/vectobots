//! VectoCode starter templates and host setup files. One file, so it can be left out (remove it from mod.rs).
//! Plain words: docs/vectocode-templates.md.
//!
//! - `GET  /vc/templates`                                    the four starters, one plain sentence each.
//! - `POST /vc/templates/{tid}/start`  `{name?}`             makes a project and puts the starter files in its working copy.
//! - `GET  /vc/projects/{id}/host-plans`                     the "Set up with Bots" cards for Netlify and Railway (Vercel has the real Deploy).
//! - `POST /vc/projects/{id}/host-plans/{host}/prepare`      writes that host's setup file into the working copy.
//! Who may call: only the person (a Bot's token gets 403 on every route here). The person taps.
//! Rules, all checked here:
//! - The files go through the same rules as the Builder's writes (code_build.rs): never on the main line (the first write
//!   moves the copy to `vectocode-work`), no link followed, nothing that may hold keys, one change at a time.
//! - Every write is logged (activity feed and the runs list) and shows up as a Change card in "To decide". The files are saved
//!   in the working copy first (so Preview shows them). Approve keeps them. Reject takes them back out: it reverts exactly that
//!   commit (`take_back`), and says so and changes nothing if later work clashes with it.
//! - Nothing is pushed, merged or deployed. No call is made to Netlify or Railway, and nothing is spent.
//! - The starter files are data in this binary (`include_str!`). No database table is added.
//! - A project that starts from a template has no GitHub repo, so it gets a local working copy in the data folder
//!   (`code/local-<project id>/repo`). `code::copy_for` finds it.

use super::{activity, code, code_build, code_env, code_hood as hood, user_only, AppState, Caller, Feature};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path as UrlPath, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde_json::{json, Value};
use std::path::PathBuf;

pub struct F;
type Res<T = Json<Value>> = Result<T, ApiError>;

struct Tpl {
    id: &'static str,
    name: &'static str,
    name_es: &'static str,
    about: &'static str,
    index: &'static str,
    app: &'static str,
    readme: &'static str,
}

const BASE_CSS: &str = include_str!("templates/_shared/base.css");
const CORE_JS: &str = include_str!("templates/_shared/core.js");
const HONEST: &str = include_str!("templates/_shared/honest-en.md");

const TEMPLATES: [Tpl; 4] = [
    Tpl {
        id: "crm",
        name: "Client CRM",
        name_es: "CRM de clientes",
        about: "Keep contacts, companies, deal stages, notes and the next follow-up date in one place.",
        index: include_str!("templates/crm/index.html"),
        app: include_str!("templates/crm/app.js"),
        readme: include_str!("templates/crm/README.md"),
    },
    Tpl {
        id: "tracker",
        name: "Client tracker",
        name_es: "Seguimiento de clientes",
        about: "See who you work with, where it stands, when you last spoke and who is waiting on whom.",
        index: include_str!("templates/tracker/index.html"),
        app: include_str!("templates/tracker/app.js"),
        readme: include_str!("templates/tracker/README.md"),
    },
    Tpl {
        id: "books",
        name: "Income and expenses",
        name_es: "Ingresos y gastos",
        about: "A record keeper for what comes in, what goes out and your profit each month. Not tax advice.",
        index: include_str!("templates/books/index.html"),
        app: include_str!("templates/books/app.js"),
        readme: include_str!("templates/books/README.md"),
    },
    Tpl {
        id: "kpi",
        name: "KPI dashboard",
        name_es: "Panel de indicadores",
        about: "A few numbers you type or import, with simple charts and a week or month compare.",
        index: include_str!("templates/kpi/index.html"),
        app: include_str!("templates/kpi/app.js"),
        readme: include_str!("templates/kpi/README.md"),
    },
];

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_templates"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vc/templates", get(list))
            .route("/vc/templates/{tid}/start", post(start))
            .route("/vc/projects/{id}/create-repo", post(create_repo))
            .route("/vc/projects/{id}/host-plans", get(plans))
            .route("/vc/projects/{id}/host-plans/{host}/prepare", post(prepare))
            .layer(axum::middleware::from_fn(code_env::same_site_only))
    }
}

/// The card texts are stored when the card is made, so the person's language (sent as `lang`) is used then.
fn es_of(v: &Value) -> bool {
    v["lang"].as_str() == Some("es")
}

fn template(id: &str) -> Option<&'static Tpl> {
    TEMPLATES.iter().find(|t| t.id == id)
}

/// The files of a template: (path, text). Five small plain files that run with no build step and no backend.
fn files_of(t: &Tpl) -> Vec<(String, String)> {
    vec![
        ("index.html".into(), t.index.to_string()),
        ("styles.css".into(), BASE_CSS.to_string()),
        ("core.js".into(), CORE_JS.to_string()),
        ("app.js".into(), t.app.to_string()),
        ("README.md".into(), format!("{}{}", t.readme, HONEST)),
    ]
}

// ---------------------------------------------------------------- The local working copy

fn local_dir(app: &App, id: &str) -> PathBuf {
    app.cfg.data_dir.join("code").join(format!("local-{id}")).join("repo")
}

/// The working copy a starter project has instead of a GitHub copy: (folder, main line). None when there is none.
pub fn local_copy(app: &App, id: &str) -> Option<(PathBuf, String)> {
    if id.is_empty() || id.len() > 24 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let dir = local_dir(app, id);
    dir.join(".git").is_dir().then_some((dir, "main".to_string()))
}

/// A fresh git folder at `dir` on `main` with one empty first commit. One commit is enough for every later path: the changes
/// view, a save, "Put it on GitHub", going back, the key check before sending and the disk space meter all read a copy like this.
async fn init_empty(dir: &std::path::Path, who: Option<&(String, String)>) -> Result<(), ApiError> {
    hood::git_text(dir, &["init", "--quiet", "-b", "main"]).await.map_err(|e| git_detail("make the working copy", &e, "The working copy could not be made."))?;
    hood::git_text_as(dir, &["commit", "--quiet", "--allow-empty", "--no-verify", "-m", super::code_heal::FIRST_MESSAGE], who).await.map_err(|e| git_detail("make the working copy", &e, "The working copy could not be made."))?;
    Ok(())
}

async fn make_local_copy(app: &App, id: &str) -> Result<(), ApiError> {
    let dir = local_dir(app, id);
    std::fs::create_dir_all(&dir).map_err(|_| hood::conflict("The working copy could not be made."))?;
    let who = super::github::commit_identity(app).await;
    init_empty(&dir, who.as_ref()).await
}

/// A blank project (no GitHub repo, not from a starter) has no working copy until something needs one. This makes an EMPTY one
/// on demand, so the live terminal, "Run one command", Files and the team's write, save and run all work on it. Safe to call
/// again and again, and from two requests at once: the one lock every route that changes a copy takes (`copy_lock`) makes the
/// second wait, then see the copy is there. The copy is built beside its place and moved in with one rename, so nobody ever
/// sees a half-made one. The disk space guard applies, as for any new copy. Callers take no copy lock of their own around it.
pub(crate) async fn ensure_local_copy(app: &App, id: &str) -> Result<(), ApiError> {
    if local_copy(app, id).is_some() {
        return Ok(());
    }
    if id.is_empty() || id.len() > 24 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(hood::conflict("This project has no repository yet."));
    }
    if let Some(m) = super::code_space::guard_message(app).await {
        return Err(hood::conflict(m));
    }
    let dir = local_dir(app, id);
    let who = super::github::commit_identity(app).await;
    let _one = hood::copy_lock(&dir).await;
    if local_copy(app, id).is_some() {
        return Ok(());
    }
    let home = dir.parent().map(|p| p.to_path_buf()).ok_or_else(|| hood::conflict("The working copy could not be made."))?;
    let tmp = home.join(format!(".making-{}", hood::hex(6)));
    let made = async {
        std::fs::create_dir_all(&tmp).map_err(|_| hood::conflict("The working copy could not be made."))?;
        init_empty(&tmp, who.as_ref()).await?;
        std::fs::rename(&tmp, &dir).map_err(|e| {
            eprintln!("code_templates: the empty working copy could not be moved into place: {e}");
            hood::conflict("The working copy could not be made.")
        })
    }
    .await;
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    made?;
    super::code_space::forget(id);
    Ok(())
}

// ---------------------------------------------------------------- Writing through the Builder's rules

/// Git's own words never reach the screen: they go to the server log, and the person gets one plain sentence.
fn git_detail(what: &str, detail: &dyn std::fmt::Display, plain: &str) -> ApiError {
    eprintln!("code_templates: git failed while trying to {what}: {detail}");
    hood::conflict(plain)
}

const NO_WRITE: &str = "Nothing was saved. The project's own settings (a .gitignore file, for example) may be keeping this file out. Nothing was changed.";
const NO_GROUND: &str = "The working copy could not be used, so nothing was added.";

/// The Builder's write checks carry words written for a Bot ("Ask the person ..."). The person who tapped gets words for them.
fn owner_words(e: ApiError) -> ApiError {
    let m = e.1.as_str();
    let plain = if m.contains("pick a working copy") {
        "The working copy is not on a branch, so there is nowhere to save. Nothing was added."
    } else if m.contains("not saved yet") {
        "The working copy is on the main line and has changes that are not saved yet. Save or undo them first, then try again. Nothing was added."
    } else if m.contains("different team") {
        "Another project uses the same repository folder with a different team, so nothing was added here. Give each project its own repository."
    } else if m.contains("could not be started") {
        "The working copy could not be started. Nothing was changed."
    } else {
        eprintln!("code_templates: the working copy could not be used: {m}");
        NO_GROUND
    };
    ApiError(e.0, plain.to_string())
}

fn lines(s: &str) -> usize {
    s.lines().count()
}

/// Writes `files` into the working copy on the working branch and saves them as one commit. Returns the branch, the
/// full commit and the (path, line count) of each file written. Nothing is written when any file would overwrite a
/// different file that is already there.
async fn apply(app: &App, id: &str, files: &[(String, String)], msg: &str) -> Result<(String, String, Vec<(String, usize)>), ApiError> {
    for (_, text) in files {
        if text.len() as u64 > hood::READ_MAX || text.contains('\0') {
            return Err(bad("A file is too long or not plain text."));
        }
        code_build::secret_free(app, id, text)?;
    }
    let c = hood::ctx(app, id)?;
    let who = super::github::commit_identity(app).await;
    let github_main = super::code_heal::read_for_first_save(app, &c).await;
    // The same lock every other route that changes git takes (not re-entrant: nothing below takes it again).
    let _one = hood::copy_lock(&c.dir).await;
    if !c.p.repo.is_empty() {
        code_build::own_copy(app, &c).map_err(owner_words)?;
    }
    let branch = code_build::working_ground(app, &c, github_main.as_deref()).await.map_err(owner_words)?;
    // Check every file first, so a refusal changes nothing.
    let mut todo: Vec<(Vec<String>, &String, &String)> = Vec::new();
    for (path, text) in files {
        let parts = hood::clean_rel(path)?;
        if parts.is_empty() || hood::protected(&parts) {
            return Err(ApiError(axum::http::StatusCode::FORBIDDEN, hood::PROTECTED_MSG.into()));
        }
        let file = hood::walk(&c.dir, &parts, hood::Last::Maybe)?;
        match std::fs::symlink_metadata(&file) {
            Ok(m) if m.is_file() => {
                if std::fs::read(&file).map(|b| b == text.as_bytes()).unwrap_or(false) {
                    continue;
                }
                return Err(hood::conflict(format!("{path} is already in the project and is different. Nothing was changed.")));
            }
            Ok(_) => return Err(bad("That is not a file.")),
            Err(_) => todo.push((parts, path, text)),
        }
    }
    if todo.is_empty() {
        return Err(hood::conflict("Those files are already in the project."));
    }
    if code_build::changed_paths(&c).await.map_err(|e| git_detail("list the unsaved files", &e.1, NO_GROUND))?.len() + todo.len() > code_build::DIRTY_MAX {
        return Err(hood::conflict("200 files are already waiting to be saved. Save or undo some first."));
    }
    let mut written = Vec::new();
    for (parts, path, text) in &todo {
        let file = hood::walk(&c.dir, parts, hood::Last::Maybe)?;
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|_| hood::conflict("The folder could not be made."))?;
        }
        let tmp = file.with_file_name(format!(".vc-{}.tmp", hood::hex(4)));
        std::fs::write(&tmp, text.as_bytes()).map_err(|_| hood::conflict("That file could not be saved."))?;
        if std::fs::rename(&tmp, &file).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return Err(hood::conflict("That file could not be saved."));
        }
        written.push((path.to_string(), lines(text)));
    }
    // Leave nothing half done if saving fails: the new files go back to not being written.
    let undo = |todo: &Vec<(Vec<String>, &String, &String)>| {
        for (parts, _, _) in todo {
            if let Ok(f) = hood::walk(&c.dir, parts, hood::Last::Maybe) {
                let _ = std::fs::remove_file(f);
            }
        }
    };
    let mut args: Vec<&str> = vec!["--literal-pathspecs", "add", "--"];
    args.extend(todo.iter().map(|(_, p, _)| p.as_str()));
    if let Err(e) = hood::git_text(&c.dir, &args).await {
        undo(&todo);
        let mut rm: Vec<&str> = vec!["--literal-pathspecs", "reset", "--quiet", "--"];
        rm.extend(todo.iter().map(|(_, p, _)| p.as_str()));
        let _ = hood::git_text(&c.dir, &rm).await;
        eprintln!("code_templates: git could not save the files: {e}");
        return Err(hood::conflict(NO_WRITE));
    }
    // Only the files written here: anything else already staged (for example from the terminal) stays out of this commit.
    let mut cargs: Vec<&str> = vec!["--literal-pathspecs", "commit", "--quiet", "--no-verify", "--only", "-m", msg, "--"];
    cargs.extend(todo.iter().map(|(_, p, _)| p.as_str()));
    if let Err(e) = hood::git_text_as(&c.dir, &cargs, who.as_ref()).await {
        undo(&todo);
        let mut rm: Vec<&str> = vec!["--literal-pathspecs", "reset", "--quiet", "--"];
        rm.extend(todo.iter().map(|(_, p, _)| p.as_str()));
        let _ = hood::git_text(&c.dir, &rm).await;
        eprintln!("code_templates: git could not save the files: {e}");
        return Err(hood::conflict(NO_WRITE));
    }
    let head = hood::git_text(&c.dir, &["rev-parse", "HEAD"]).await.unwrap_or_default();
    let what = format!("saved {} file{}: {}", written.len(), if written.len() == 1 { "" } else { "s" }, hood::clip(msg, 120));
    hood::record_change(app, id, "", "commit", &what, &branch, &head);
    // One fixed sentence with the changing parts as {0}.. so the Spanish line is whole (the Builder's own line has its own Spanish).
    activity::log(app, None, "control", &format!("Code: you saved {} file{} in {} (working copy {branch}).", written.len(), if written.len() == 1 { "" } else { "s" }, c.p.name), None, None);
    Ok((branch, head, written))
}

/// The Change card in "To decide", as for any Builder change.
/// The card remembers which commit it saved (in its file list, which a Bot cannot set), so Reject can take exactly that back.
async fn card(app: &AppState, id: &str, title: &str, summary: &str, written: &[(String, usize)], head: &str) -> Res {
    let files: Vec<Value> = written.iter().map(|(p, n)| json!({ "path": p, "added": n, "removed": 0 })).collect();
    let made = code::decision_create(State(app.clone()), Extension(Caller::User), UrlPath(id.to_string()), Json(json!({ "kind": "change", "title": title, "summary": summary, "files": files, "status": "pending" }))).await?;
    let did = made.0["id"].as_str().unwrap_or("").to_string();
    let stamped: Vec<Value> = written.iter().map(|(p, n)| json!({ "path": p, "added": n, "removed": 0, "commit": head })).collect();
    code::stamp_files(app, &did, &json!(stamped))?;
    Ok(Json(code::decision(app, &did)?))
}

/// Cards being decided right now (Reject holds one while it takes the file back and marks the card). Approve and a second
/// Reject on the same card are told to wait, so a card can never be Approved while its file is being taken out.
static DECIDING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

pub(crate) struct Deciding(String);
impl Drop for Deciding {
    fn drop(&mut self) {
        DECIDING.lock().unwrap_or_else(|e| e.into_inner()).retain(|d| d != &self.0);
    }
}
pub(crate) fn claim(did: &str) -> Result<Deciding, ApiError> {
    let mut g = DECIDING.lock().unwrap_or_else(|e| e.into_inner());
    if g.iter().any(|d| d == did) {
        return Err(hood::conflict("This one is being decided right now."));
    }
    g.push(did.to_string());
    Ok(Deciding(did.to_string()))
}
pub(crate) fn being_decided(did: &str) -> bool {
    DECIDING.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|d| d == did)
}

const NO_HISTORY: &str = "The saved history of this copy could not be read. Nothing was changed.";
const NO_UNDO: &str = "Git could not undo it. Nothing was changed.";
const UNSAVED: &str = "You have unsaved changes in this copy, so it was not taken back. Nothing was changed.";
const LATER_WORK: &str = "Later work touched this file, so it was not taken back. Nothing was changed.";

/// Reject on a card made here: put the saved files back out, so "Reject" means nothing changed. Reverts exactly the commit
/// the card saved (a new commit, never a rewrite). It refuses, changing nothing and leaving the card waiting, when any
/// later commit touched the card's files (even to the same text, because another card may now own the file), when the
/// copy is on the main line, or when unsaved edits are in the way. If the files are no longer in the saved copy, there is
/// nothing to take back and the card is just marked.
pub(crate) async fn take_back(app: &App, d: &Value) -> Result<(), ApiError> {
    let files = d["files"].as_array().cloned().unwrap_or_default();
    let sha = files.first().and_then(|f| f["commit"].as_str()).unwrap_or("");
    if sha.is_empty() || d["kind"] != "change" || !d["built_by"].as_str().unwrap_or("").is_empty() {
        return Ok(());
    }
    if sha.len() != 40 || !sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(());
    }
    let pid = d["project_id"].as_str().unwrap_or("");
    let Ok(c) = hood::ctx(app, pid) else { return Ok(()) };
    let paths: Vec<String> = files.iter().filter_map(|f| f["path"].as_str().map(str::to_string)).collect();
    let who = super::github::commit_identity(app).await;
    // The same lock every other route that changes git takes.
    let _one = hood::copy_lock(&c.dir).await;
    let no = |m: &str| hood::conflict(format!("Reject did not go through, because the file could not be taken back. {m} The card is still waiting."));
    // Is the file still in the saved copy? (The saved copy, not the disk: an unsaved delete does not count.)
    let mut held = false;
    for p in &paths {
        if hood::git_text(&c.dir, &["--literal-pathspecs", "cat-file", "-e", &format!("HEAD:{p}")]).await.is_ok() {
            held = true;
        }
    }
    if !held {
        return Ok(());
    }
    let branch = hood::working_branch(&c.dir).await;
    if branch == "HEAD" || code_build::main_line(&branch, &c.default) {
        return Err(no("The copy is on the main line, and nothing is ever taken out there from here."));
    }
    if hood::git_text(&c.dir, &["merge-base", "--is-ancestor", sha, "HEAD"]).await.is_err() {
        return Err(no("That change is not part of the working copy you are on."));
    }
    // Any later commit on these files, with the same text or not, means the file is no longer only this card's.
    let range = format!("{sha}..HEAD");
    let mut largs: Vec<&str> = vec!["--literal-pathspecs", "log", "--format=%H", &range, "--"];
    largs.extend(paths.iter().map(String::as_str));
    match hood::git_text(&c.dir, &largs).await {
        Ok(l) if l.trim().is_empty() => {}
        Ok(_) => return Err(no(LATER_WORK)),
        Err(e) => {
            eprintln!("code_templates: git could not read the file history: {e}");
            return Err(no(NO_HISTORY));
        }
    }
    if let Err(e) = hood::git_text_as(&c.dir, &["revert", "--no-edit", sha], who.as_ref()).await {
        let _ = hood::git_text(&c.dir, &["revert", "--abort"]).await;
        let l = e.to_ascii_lowercase();
        eprintln!("code_templates: git could not undo the commit: {e}");
        return Err(no(if l.contains("conflict") { LATER_WORK } else if l.contains("overwritten") || l.contains("local changes") || l.contains("staged") || l.contains("unmerged") || l.contains("not clean") { UNSAVED } else { NO_UNDO }));
    }
    activity::log(app, None, "control", &format!("Code: you took back the file saved by commit {} in {} (a new commit, nothing rewritten).", &sha[..7], c.p.name), None, None);
    Ok(())
}

// ---------------------------------------------------------------- Starter templates

async fn list(Extension(caller): Extension<Caller>) -> Res {
    user_only(caller)?;
    Ok(Json(json!({ "templates": TEMPLATES.iter().map(|t| json!({ "id": t.id, "name": t.name, "about": t.about })).collect::<Vec<_>>() })))
}

/// "Put it on GitHub": a template project gets its own private repo in the person's GitHub account, then (if Vercel is
/// connected) a Vercel project linked to it. Only the person, only with `confirm: "create"`.
pub(crate) async fn create_repo(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    if v["confirm"] != "create" {
        return Err(bad("Confirm first: this makes a private GitHub project in your account."));
    }
    let p = code::project(&app, &id)?;
    if !p.repo.is_empty() {
        return Err(bad("This project is already on GitHub."));
    }
    let (dir, _) = local_copy(&app, &id).ok_or_else(|| bad("This project has no files to send yet."))?;
    // The owner's GitHub identity, read before the lock.
    let who = super::github::commit_identity(&app).await;
    // One at a time on this copy (a double tap waits, then sees the repo is already there).
    let _one = hood::copy_lock(&dir).await;
    if !code::project(&app, &id)?.repo.is_empty() {
        return Err(bad("This project is already on GitHub."));
    }
    let dirty = hood::git_text(&dir, &["status", "--porcelain", "--untracked-files=normal"]).await.map_err(|_| bad("The working copy could not be read."))?;
    if !dirty.trim().is_empty() {
        return Err(bad("Save or discard your unsaved files first, then try again."));
    }
    // The starter files and every save live on the work branch; main alone is just the empty start.
    let from = if hood::git_text(&dir, &["rev-parse", "--verify", "--quiet", "refs/heads/vectocode-work"]).await.is_ok() { code_build::WORK_BRANCH } else { "main" };
    let name = v["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| super::github::repo_name_from(&p.name));
    // The first commit goes to a new repo: it must not hold any of the project's key values. One commit is looked at and that same
    // commit is sent.
    let sha = hood::resolve(&dir, &format!("refs/heads/{from}")).await.ok_or_else(|| bad("The working copy could not be read."))?;
    // The first commit that reaches GitHub is the owner's (Vercel refuses a head by someone else). The copy lock is held already.
    let sha = hood::owner_tip_locked(&dir, who.as_ref(), &sha, Some(from)).await;
    let hits = hood::refuse_keys_in_unpushed(&app, &id, &dir, &sha, &hood::allow_keys_of(&v)).await?;
    let mut out = super::github::create_repo_for(&app, &id, &name, &dir, &sha).await?.0;
    if out["state"] == "copying" {
        hood::log_sent_anyway(&app, &p.name, &hits);
        let repo = out["repo"].as_str().unwrap_or("").to_string();
        code::set_repo(&app, &id, &repo)?;
        if app.plugins.connected_like("vercel") {
            out["vercel"] = json!(super::code_ship::make_project_for(&app, &repo).await);
        }
    }
    Ok(Json(out))
}

async fn start(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(tid): UrlPath<String>, Json(v): Json<Value>) -> Res {
    // Only the person starts a project from a template. A Bot's token stops here.
    user_only(caller)?;
    let t = template(&tid).ok_or_else(|| not_found("template"))?;
    let es = es_of(&v);
    let name = v["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(if es { t.name_es } else { t.name }).to_string();
    let made = code::create_project(State(app.clone()), Extension(Caller::User), Json(json!({ "name": name }))).await?.0;
    let id = made["id"].as_str().unwrap_or("").to_string();
    let go = async {
        make_local_copy(&app, &id).await?;
        let (branch, head, written) = apply(&app, &id, &files_of(t), &format!("Starter files: {}", t.name)).await?;
        let short = head.get(..7).unwrap_or("").to_string();
        let (title, summary) = if es {
            (format!("Archivos iniciales: {}", t.name_es), format!("Los archivos iniciales de {}: una página, sus estilos y su código, más un README corto. Funcionan sin paso de compilación y guardan los datos en el navegador. Son datos de ejemplo hasta que los borres. Nada está en internet. Los archivos quedan guardados para que los veas en la vista previa: Aprobar los conserva, Rechazar los quita.", t.name_es))
        } else {
            (format!("Starter files: {}", t.name), format!("The starter files for {}: a page, its styles and its code, plus a short README. They run with no build step and keep data in the browser. This is sample data until you clear it. Nothing is online. The files are saved so you can see them in Preview: Approve keeps them, Reject takes them back out.", t.name))
        };
        let c = card(&app, &id, &title, &summary, &written, &head).await?;
        Ok::<_, ApiError>((branch, short, c.0))
    }
    .await;
    match go {
        Ok((branch, short, decision)) => Ok(Json(json!({ "project": made, "template": t.id, "branch": branch, "commit": short, "decision": decision, "shows_in": "Changes and Preview" }))),
        Err(e) => {
            // Leave nothing half made behind.
            let _ = code::remove_project(State(app.clone()), Extension(Caller::User), UrlPath(id.clone())).await;
            let _ = std::fs::remove_dir_all(local_dir(&app, &id).parent().map(|p| p.to_path_buf()).unwrap_or_default());
            Err(e)
        }
    }
}

// ---------------------------------------------------------------- Host setup ("Set up with Bots")

struct Host {
    id: &'static str,
    name: &'static str,
    file: &'static str,
}

/// Vercel is not here: it has the real Deploy (code_ship.rs), so it has one way only.
const HOSTS: [Host; 2] = [Host { id: "netlify", name: "Netlify", file: "netlify.toml" }, Host { id: "railway", name: "Railway", file: "railway.json" }];
const COST: &str = "The host sets its prices. Some hosts have free plans. When going live is built, you will approve any amount in dollars before it is spent.";
const NOT_BUILT: &str = "Going live on this host is not built.";
const ONLINE: &str = "A project started from a template stays on this server until you put it on GitHub (Deploy, Put it on GitHub). Netlify and Railway going live is not built yet.";
const BUILD_WHY: &str = "This project has a build setup, so a setup file made for plain pages could stop it from building. Nothing was added.";
const NO_PAGE_WHY: &str = "There is no index.html in the top folder, dist, docs or public, so there is no plain page to publish. Nothing was added.";

/// Why a host is not offered: the English text (also the error) and its Spanish.
struct Why(String, String);
fn why(en: &str, es: &str) -> Why {
    Why(en.to_string(), es.to_string())
}

fn host(id: &str) -> Option<&'static Host> {
    HOSTS.iter().find(|h| h.id == id)
}

/// Files that say a project has a build, a framework or a server. The setup files here are made for plain pages only, so a
/// project with any of these is not offered one: it could stop that project from building.
const BUILD_FILES: [&str; 35] = [
    "package.json", "next.config.js", "next.config.mjs", "next.config.ts", "vite.config.js", "vite.config.ts", "astro.config.mjs", "astro.config.ts", "nuxt.config.ts", "nuxt.config.js", "svelte.config.js", "gatsby-config.js",
    "angular.json", "remix.config.js", "webpack.config.js", "requirements.txt", "Gemfile", "go.mod", "Cargo.toml", "pom.xml", "composer.json", "Dockerfile",
    "hugo.toml", "hugo.yaml", "hugo.json", "config.toml", "_config.yml", "_config.yaml", "mkdocs.yml", "pyproject.toml", "Pipfile", "Procfile", "deno.json", "deno.jsonc", "Makefile",
];

/// The folder a host would publish, or why there is none. Nothing that says the project has a build. The top folder wins when
/// it has an `index.html`. Otherwise it is the one of `dist`, `docs`, `public` that has one, and when two or more have one the
/// answer is "ask", not a guess. "." means the top folder.
fn site_dir(dir: &std::path::Path) -> Result<String, Why> {
    if BUILD_FILES.iter().any(|f| std::fs::symlink_metadata(dir.join(f)).is_ok()) {
        return Err(why(BUILD_WHY, "Este proyecto tiene una configuración de compilación, así que un archivo hecho para páginas simples podría impedir que compile. No se agregó nada."));
    }
    if dir.join("index.html").is_file() {
        return Ok(".".to_string());
    }
    let found: Vec<&str> = ["dist", "docs", "public"].into_iter().filter(|d| dir.join(d).join("index.html").is_file()).collect();
    match found.as_slice() {
        [] => Err(why(NO_PAGE_WHY, "No hay un index.html en la carpeta principal, dist, docs ni public, así que no hay una página simple que publicar. No se agregó nada.")),
        [one] => Ok(one.to_string()),
        many => {
            let l = many.join(", ");
            Err(Why(format!("More than one folder has a page ({l}), and none is in the top folder. VectoCode will not guess which one to publish. Nothing was added. Keep the page in one folder, then try again."), format!("Más de una carpeta tiene una página ({l}) y ninguna está en la carpeta principal. VectoCode no va a adivinar cuál publicar. No se agregó nada. Deja la página en una sola carpeta e intenta de nuevo.")))
        }
    }
}

/// The same, for one host. Railway gets no folder setting, so it is offered only when the page is in the top folder.
fn host_dir(h: &Host, dir: &std::path::Path) -> Result<String, Why> {
    let d = site_dir(dir)?;
    if h.id == "railway" && d != "." {
        return Err(Why(format!("Railway would serve the top folder, but the page is in the {d} folder. Nothing was added."), format!("Railway serviría la carpeta principal, pero la página está en la carpeta {d}. No se agregó nada.")));
    }
    Ok(d)
}

fn folder_words(dir: &str, es: bool) -> String {
    match (dir == ".", es) {
        (true, false) => "the top folder".to_string(),
        (true, true) => "la carpeta principal".to_string(),
        (false, false) => format!("the {dir} folder"),
        (false, true) => format!("la carpeta {dir}"),
    }
}

/// The fixed setup file for a host, for plain pages with no build step. Only the folder to publish is filled in, from a fixed list.
fn host_text(h: &Host, dir: &str) -> String {
    match h.id {
        "netlify" => format!("# Prepared by VectoCode from a fixed template, for plain pages with no build step.\n# It has not been tried on Netlify yet.\n[build]\n  publish = \"{dir}\"\n"),
        _ => "{\n  \"$schema\": \"https://railway.com/railway.schema.json\",\n  \"deploy\": {\n    \"restartPolicyType\": \"ON_FAILURE\"\n  }\n}\n".to_string(),
    }
}

/// `state` is what is true of the file now: "pending" (a card from Prepare waits in To decide), "kept" (that card was approved), "changes" (the person asked for changes to it),
/// "own" (the file is there, but not from Prepare: the project's own file) or "" (no file).
fn plan(h: &Host, state: &str, can: bool, w: &Why, folder: &str) -> Value {
    json!({
        "id": h.id, "name": h.name, "file": h.file, "prepared": !state.is_empty(), "state": state, "can_prepare": can && state.is_empty(), "why": w.0, "why_es": w.1, "folder": folder,
        "will_prepare": format!("VectoCode adds one setup file, {}, to your working copy. It is written from a fixed template for plain pages with no build step. It has not been tried on {} yet.", h.file, h.name),
        "cost": COST, "status": NOT_BUILT,
    })
}

/// What the file on disk is: ours (with the state of its card in To decide) or the project's own.
async fn file_state(app: &AppState, id: &str, h: &Host, dir: &std::path::Path) -> &'static str {
    if std::fs::symlink_metadata(dir.join(h.file)).map(|m| m.is_file()).unwrap_or(false) {
        let list = code::decisions_get(State(app.clone()), Extension(Caller::User), UrlPath(id.to_string()), axum::extract::Query(Default::default())).await.map(|j| j.0).unwrap_or(Value::Null);
        // Newest first. A card made by Prepare is the person's own (no Bot) and carries the commit it saved.
        let ours = list["decisions"].as_array().into_iter().flatten().find(|d| d["kind"] == "change" && d["built_by"].as_str().unwrap_or("").is_empty() && d["files"].as_array().map(|f| f.len() == 1 && f[0]["path"] == h.file && f[0]["commit"].is_string()).unwrap_or(false));
        return match ours.map(|d| d["status"].as_str().unwrap_or("")) {
            Some("pending") => "pending",
            Some("approved") => "kept",
            Some("changes") => "changes",
            _ => "own",
        };
    }
    ""
}

async fn plans(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    user_only(caller)?;
    let p = code::project(&app, &id)?;
    let c = hood::ctx(&app, &id);
    let none = why("", "");
    let mut out: Vec<Value> = Vec::new();
    for h in HOSTS.iter() {
        out.push(match &c {
            Ok(c) => match host_dir(h, &c.dir) {
                Err(w) => plan(h, "", false, &w, ""),
                Ok(d) => plan(h, file_state(&app, &id, h, &c.dir).await, true, &none, &d),
            },
            Err(_) => plan(h, "", false, &why("This project has no working copy yet, so there is nothing to add the file to.", "Este proyecto aún no tiene copia de trabajo, así que no hay dónde agregar el archivo."), ""),
        });
    }
    // A project with no GitHub repo (every template project) cannot go online, and the card says so.
    Ok(Json(json!({ "hosts": out, "online": if p.repo.is_empty() { json!(ONLINE) } else { Value::Null } })))
}

async fn prepare(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, host_id)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    // Only the person taps this. A Bot's token stops here.
    user_only(caller)?;
    code::project(&app, &id)?;
    let h = host(&host_id).ok_or_else(|| bad("Pick Netlify or Railway. Vercel deploys from Deploy, above."))?;
    let c = hood::ctx(&app, &id)?;
    let es = es_of(&v);
    let dir = host_dir(h, &c.dir).map_err(|w| hood::conflict(if es { w.1 } else { w.0 }))?;
    let text = host_text(h, &dir);
    drop(c);
    let (branch, head, written) = apply(&app, &id, &[(h.file.to_string(), text)], &format!("Prepare the setup file for {}", h.name)).await?;
    let (title, summary) = if es {
        (format!("Preparar para {}", h.name), format!("Agrega {}, un archivo de configuración corto para páginas simples que {} puede leer. {} publicará {}. Ya queda guardado en tu copia de trabajo para que lo veas en Cambios: Aprobar lo conserva, Rechazar lo quita. No se envía nada a {} y no se gasta nada. Todavía no se ha probado en {}.", h.file, h.name, h.name, folder_words(&dir, true), h.name, h.name))
    } else {
        (format!("Prepare for {}", h.name), format!("Adds {}, a short setup file for plain pages that {} can read. {} will publish {}. It is saved in your working copy now so you can see it in Changes: Approve keeps it, Reject takes it back out. Nothing is sent to {} and nothing is spent. It has not been tried on {} yet.", h.file, h.name, h.name, folder_words(&dir, false), h.name, h.name))
    };
    let d = card(&app, &id, &title, &summary, &written, &head).await?;
    Ok(Json(json!({ "ok": true, "host": h.id, "file": h.file, "branch": branch, "commit": head.get(..7).unwrap_or(""), "decision": d.0, "live": false, "status": NOT_BUILT, "shows_in": "Changes and Preview" })))
}

#[cfg(test)]
#[path = "code_templates_tests.rs"]
mod tests;
