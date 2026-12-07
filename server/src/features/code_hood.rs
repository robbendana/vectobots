//! VectoCode "under the hood": git, pull requests, checks, go back, logs, files, terminal and cost per run.
//! Contract: docs/vectocode-build-contract.md (section "Under the hood"). Plain words: docs/vectocode-hood.md.
//!
//! The rules live here, not on the screen:
//! - Every write is for the person only (`Caller::User`); a Bot's token gets 403. A Bot on the project's team may READ
//!   (the `Reader` extractor: `?from=<bot id>`, see code_tools.rs). Nothing here pushes, merges or goes back by itself;
//!   each is the person's own tap (or the Approve of a card a Bot proposed, which does that one action).
//! - `git` is always started with an argument list, never through a shell, with a clean environment, hooks off and no
//!   outside diff or conversion programs. A copy whose `.git/config` holds anything but plain settings is not touched.
//! - Files: only inside the repo copy, never through a link, never `.git/`, never secret-looking files like `.env`.
//! - Output a person sees (logs, terminal, raw git) is run through a redactor: the project's own secret values and
//!   anything shaped like a token (`ghp_`, `ghs_`, `sk-`, `AKIA`, `eyJ`...) become `***`.
//! - GitHub is reached through github.rs (`repo_api`): the token never leaves it.
//!
//! Routes under /api/vc/projects/{id}/: `git/branches`, `git/log`, `git/commit/{sha}`, `git/branch`, `git/revert`, `git/run`,
//! `prs`, `prs/{n}`, `prs/{n}/comment`, `prs/{n}/merge`, `checks`, `deploy/rollback`, `previews`, `logs`, `files/tree`,
//! `files/read`, `files/write`, `terminal/run`, `terminal/history`, `runs/usage`.

use super::{activity, code, code_env, code_tools, github, groups, AppState, Caller, Feature};
use crate::runner::App;
use crate::{bad, not_found, ApiError};
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::AsyncReadExt;

pub struct F;

const FILE: &str = "vectocode-hood.sqlite";
type Res<T = Json<Value>> = Result<T, ApiError>;

const PATCH_MAX: usize = 200 * 1024;
const FILES_MAX: usize = 200;
pub(crate) const READ_MAX: u64 = 512 * 1024;
const TREE_MAX: usize = 1000;
const TERM_SECS: u64 = 60;
/// A command a Bot asked for (code_run.rs) may run longer than the person's own terminal, but never forever.
pub(crate) const TEAM_SECS: u64 = 180;
const TERM_OUT: usize = 256 * 1024;
const RUN_OUT: usize = 256 * 1024;
const RUN_SECS: u64 = 30;
const HISTORY_KEEP: i64 = 50;
const COMMENT_MAX: usize = 20_000;
const NOT_YOU: &str = "Only you can do this.";

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_hood"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vc/projects/{id}/git/branches", get(git_branches))
            .route("/vc/projects/{id}/git/log", get(git_log))
            .route("/vc/projects/{id}/git/commit/{sha}", get(git_commit))
            .route("/vc/projects/{id}/git/branch", post(git_branch_new))
            // "Get the latest": read-only towards GitHub, for the person and for a Bot on the team (code_heal.rs).
            .route("/vc/projects/{id}/git/latest", post(super::code_heal::git_latest))
            .route("/vc/projects/{id}/git/revert", post(git_revert))
            .route("/vc/projects/{id}/git/run", post(git_run))
            .route("/vc/projects/{id}/prs", get(prs_list).post(prs_create))
            .route("/vc/projects/{id}/prs/{n}", get(prs_show))
            .route("/vc/projects/{id}/prs/{n}/comment", post(prs_comment))
            .route("/vc/projects/{id}/prs/{n}/merge", post(prs_merge))
            .route("/vc/projects/{id}/checks", get(checks_get))
            .route("/vc/projects/{id}/deploy/rollback", post(rollback))
            .route("/vc/projects/{id}/deploy/promote", post(rollback))
            .route("/vc/decisions/{did}/facts", get(decision_facts))
            .route("/vc/projects/{id}/previews", get(previews))
            .route("/vc/projects/{id}/logs", get(logs_get))
            .route("/vc/projects/{id}/files/tree", get(files_tree))
            .route("/vc/projects/{id}/files/read", get(files_read))
            .route("/vc/projects/{id}/files/write", put(files_write))
            .route("/vc/projects/{id}/terminal/run", post(terminal_run))
            .route("/vc/projects/{id}/terminal/history", get(terminal_history))
            .route("/vc/projects/{id}/runs/usage", get(runs_usage))
            .route("/vc/projects/{id}/search", get(search))
            .route("/vc/projects/{id}/deploy/history", get(deploy_history))
            .layer(axum::middleware::from_fn(code_env::same_site_only))
    }
}

// ---------------------------------------------------------------- Small helpers

pub(crate) fn conflict(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::CONFLICT, msg.into())
}

/// Every route here is the person's own: a Bot's token gets 403.
pub(crate) fn only_you(caller: Caller) -> Result<(), ApiError> {
    if caller == Caller::User { Ok(()) } else { Err(ApiError(StatusCode::FORBIDDEN, NOT_YOU.into())) }
}

/// Who reads: the person, or a Bot that says who it is with `?from=<bot id>`. A Bot may only READ, and only in a
/// project whose team it is on; every write route still uses `only_you`.
pub(crate) struct Reader {
    pub caller: Caller,
    pub from: Option<String>,
}

/// What a Bot may not read: the values of the project's keys. The person's own reads are not changed.
pub(crate) struct Hide(Option<Vec<String>>);

impl Hide {
    /// The text as this reader may see it.
    pub(crate) fn text(&self, t: &str) -> String {
        match &self.0 {
            Some(secrets) => redact(t, secrets),
            None => t.to_string(),
        }
    }
    pub(crate) fn on(&self) -> bool {
        self.0.is_some()
    }
}

/// What a Bot may not read, as a list for the redactor: every key value, and a value that spans lines also line by line
/// (in a patch or a search hit every line stands alone). The one place this list is built, so no read can drift from the others.
pub(crate) fn bot_hidden_values(app: &App, project_id: &str) -> Vec<String> {
    let mut all = project_secrets(app, project_id);
    let lines: Vec<String> = all.iter().filter(|v| v.contains('\n')).flat_map(|v| v.lines().map(|l| l.trim_end_matches('\r').to_string()).filter(|l| l.chars().count() >= 8).collect::<Vec<_>>()).collect();
    all.extend(lines);
    all
}

impl Reader {
    /// A Bot reads the project's files, steps and proposals with every key value (and anything shaped like a token) hidden.
    pub(crate) fn hide(&self, app: &App, project_id: &str) -> Hide {
        Hide((self.caller == Caller::Bot).then(|| {
            bot_hidden_values(app, project_id)
        }))
    }

    pub fn check(&self, app: &App, project_id: &str) -> Result<(), ApiError> {
        match self.caller {
            Caller::User => Ok(()),
            Caller::Bot => code_tools::bot_may_read(app, project_id, self.from.as_deref()),
        }
    }
}

impl axum::extract::FromRequestParts<AppState> for Reader {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, _state: &AppState) -> Result<Self, ApiError> {
        let caller = parts.extensions.get::<Caller>().copied().ok_or_else(|| ApiError(StatusCode::UNAUTHORIZED, "Sign in first.".into()))?;
        let from = parts.uri.query().and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("from="))).filter(|v| !v.is_empty() && v.len() <= 64 && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).map(str::to_string);
        Ok(Reader { caller, from })
    }
}

pub(crate) fn hex(n: usize) -> String {
    crate::random_bytes(n).iter().map(|b| format!("{b:02x}")).collect()
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

pub(crate) fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn valid_sha(s: &str) -> bool {
    (7..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A name git may be asked about: `HEAD`, a sha or a plain branch name (never something that starts with `-`).
fn valid_ref(s: &str) -> bool {
    s == "HEAD" || valid_sha(s) || github::valid_branch(s)
}

/// The text cut to at most `max` bytes, at a whole character, with no note.
fn cut_chars(mut s: String, max: usize) -> String {
    if s.len() > max {
        let mut end = max;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
    s
}

/// Output that was cut short (a size cut, or a stop at the time limit) may end in the START of a secret or of a token. Nothing of
/// one may stay: the longest ending that is the start of a project secret, and the last word, are replaced by `***`.
pub(crate) fn mask_cut_tail(text: String, secrets: &[String]) -> String {
    let mut keep = text.len();
    for s in secrets.iter().filter(|s| s.chars().count() >= 4) {
        for (at, _) in s.char_indices().skip(1).chain(std::iter::once((s.len(), ' '))) {
            let start = &s[..at];
            if text.len() >= start.len() && text.ends_with(start) {
                keep = keep.min(text.len() - start.len());
            }
        }
    }
    // The last word goes too (a token's start has no fixed length), but at most its last 512 characters.
    let mut word = text[..keep].rfind(char::is_whitespace).map(|i| i + text[i..].chars().next().map_or(1, |c| c.len_utf8())).unwrap_or(0);
    word = word.max(keep.saturating_sub(512));
    while !text.is_char_boundary(word) {
        word += 1;
    }
    let mut out = text[..word].to_string();
    if word < keep || keep < text.len() {
        out.push_str("***");
    }
    out
}

fn cut_text(mut s: String, max: usize, note: &str) -> String {
    if s.len() > max {
        let mut end = max;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
        s.push_str(note);
    }
    s
}

fn cut_patch(s: String) -> String {
    cut_text(s, PATCH_MAX, "\n(The rest of this change is not shown: it is longer than 200 KB.)\n")
}

// ---------------------------------------------------------------- Own store (terminal history, going back)

static STORE: std::sync::LazyLock<crate::sqlite_pool::PoolRegistry> =
    std::sync::LazyLock::new(crate::sqlite_pool::PoolRegistry::new);

fn init_db(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS hood_terminal (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, cmd TEXT NOT NULL, output TEXT NOT NULL DEFAULT '',
           exit INTEGER, started INTEGER NOT NULL, ms INTEGER NOT NULL DEFAULT 0
         );
         CREATE INDEX IF NOT EXISTS hood_terminal_by_project ON hood_terminal (project_id, started);
         CREATE TABLE IF NOT EXISTS hood_rollbacks (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, from_history TEXT NOT NULL, new_history TEXT NOT NULL,
           branch TEXT NOT NULL, created INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS hood_bot_changes (
           id TEXT PRIMARY KEY, project_id TEXT NOT NULL, bot_id TEXT NOT NULL, kind TEXT NOT NULL, what TEXT NOT NULL,
           branch TEXT NOT NULL, sha TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS hood_bot_changes_by_project ON hood_bot_changes (project_id, at);
         CREATE TABLE IF NOT EXISTS hood_build_written (
           project_id TEXT NOT NULL, branch TEXT NOT NULL, path TEXT NOT NULL, sha TEXT NOT NULL, bot_id TEXT NOT NULL DEFAULT '', at INTEGER NOT NULL,
           PRIMARY KEY (project_id, branch, path)
         );",
    )?;
    Ok(())
}

fn store_pool(app: &App) -> Result<std::sync::Arc<crate::sqlite_pool::WalPool>, ApiError> {
    let path = app.cfg.data_dir.join(FILE);
    STORE
        .get_or_open(&path, crate::sqlite_pool::DEFAULT_READERS, true, init_db)
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "The notes for this screen could not be opened.".into()))
}

fn db<T>(app: &App, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, ApiError> {
    store_pool(app)?.write(f).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "That could not be saved. Try again.".into()))
}

fn db_read<T>(app: &App, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T, ApiError> {
    store_pool(app)?.read(f).map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "That could not be read. Try again.".into()))
}

/// One change a Bot made to a project's files (`kind` is "write" or "commit"). Shown in the runs list.
pub(crate) fn record_change(app: &App, project_id: &str, bot_id: &str, kind: &str, what: &str, branch: &str, sha: &str) {
    let _ = db(app, |c| {
        c.execute("INSERT INTO hood_bot_changes (id, project_id, bot_id, kind, what, branch, sha, at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)", params![hex(6), project_id, bot_id, kind, clip(what, 200), clip(branch, 100), sha, crate::db::now()])?;
        // Only the newest 500 writes per project are kept. The rows of saved commits are never pruned: the Versions list needs them to say which Bot saved a commit.
        c.execute("DELETE FROM hood_bot_changes WHERE project_id = ?1 AND kind != 'commit' AND rowid NOT IN (SELECT rowid FROM hood_bot_changes WHERE project_id = ?1 AND kind != 'commit' ORDER BY at DESC, rowid DESC LIMIT 500)", [project_id])
    });
}

/// The Builder wrote `path` (text with this sha) on `branch`: only files still matching are saved by its next save.
pub(crate) fn note_written(app: &App, project_id: &str, branch: &str, path: &str, sha: &str, bot_id: &str) -> Result<(), ApiError> {
    db(app, |c| c.execute("INSERT OR REPLACE INTO hood_build_written (project_id, branch, path, sha, bot_id, at) VALUES (?, ?, ?, ?, ?, ?)", params![project_id, branch, path, sha, bot_id, crate::db::now()])).map(|_| ())
}

/// What the Builder wrote on `branch` and has not saved yet: `(path, sha)`, oldest first.
pub(crate) fn written_of(app: &App, project_id: &str, branch: &str) -> Vec<(String, String)> {
    db_read(app, |c| {
        let mut st = c.prepare("SELECT path, sha FROM hood_build_written WHERE project_id = ? AND branch = ? ORDER BY at, rowid LIMIT 1000")?;
        Ok(st.query_map(params![project_id, branch], |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect())
    })
    .unwrap_or_default()
}

pub(crate) fn forget_written(app: &App, project_id: &str, branch: &str, paths: &[String]) {
    let _ = db(app, |c| {
        for p in paths {
            c.execute("DELETE FROM hood_build_written WHERE project_id = ? AND branch = ? AND path = ?", params![project_id, branch, p])?;
        }
        Ok(())
    });
}

/// Which Bot made each commit it saved (commit sha to the Bot's name), for the Versions list: those commits are by the owner's identity.
fn bot_commit_names(app: &App, project_id: &str, shas: &[String]) -> HashMap<String, String> {
    let shas: Vec<&String> = shas.iter().filter(|s| valid_full_sha(s)).take(200).collect();
    if shas.is_empty() {
        return HashMap::new();
    }
    let rows: Vec<(String, String)> = db_read(app, |c| {
        let marks = vec!["?"; shas.len()].join(",");
        let mut st = c.prepare(&format!("SELECT sha, bot_id FROM hood_bot_changes WHERE project_id = ? AND kind = 'commit' AND bot_id != '' AND sha IN ({marks})"))?;
        let mut args: Vec<&str> = vec![project_id];
        args.extend(shas.iter().map(|s| s.as_str()));
        let r = st.query_map(rusqlite::params_from_iter(args), |r| Ok((r.get(0)?, r.get(1)?)))?.flatten().collect();
        Ok(r)
    })
    .unwrap_or_default();
    // Each Bot is looked up once.
    let mut bots: HashMap<String, Option<String>> = HashMap::new();
    rows.into_iter()
        .filter_map(|(sha, bot)| {
            let name = bots.entry(bot.clone()).or_insert_with(|| app.db.bot(&bot).map(|b| b.name)).clone()?;
            Some((sha, name))
        })
        .collect()
}

/// The newest Bot changes of a project, newest first, as rows for the runs list.
fn bot_changes(app: &App, project_id: &str) -> Vec<Value> {
    let rows: Vec<(String, String, String, String, String, String, i64)> = db_read(app, |c| {
        let mut st = c.prepare("SELECT id, bot_id, kind, what, branch, sha, at FROM hood_bot_changes WHERE project_id = ? ORDER BY at DESC, rowid DESC LIMIT 100")?;
        let r = st.query_map([project_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?.flatten().collect();
        Ok(r)
    })
    .unwrap_or_default();
    rows.into_iter()
        .map(|(id, bot, kind, what, branch, sha, at)| {
            json!({ "id": format!("c{id}"), "kind": "change", "change": kind, "what": what, "branch": branch, "sha": sha, "bot": if bot.is_empty() { "You".to_string() } else { app.db.bot(&bot).map(|b| b.name).unwrap_or_else(|| "Removed Bot".into()) }, "botId": bot, "started": at, "finished": at, "cost": 0.0, "tokens": 0 })
        })
        .collect()
}

// ---------------------------------------------------------------- The redactor

/// Where a secret-looking word starts: (bytes to keep as they are, bytes to hide after them).
fn secret_at(b: &[u8], i: usize, strict: bool) -> Option<(usize, usize)> {
    let before_ok = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
    if !before_ok {
        return None;
    }
    let rest = &b[i..];
    let body = |from: usize| rest[from..].iter().take_while(|c| c.is_ascii_alphanumeric() || b"_-.=+".contains(c)).count();
    // (prefix, shortest body that counts as a token)
    const PREFIXES: [(&str, usize); 11] = [("ghp_", 8), ("gho_", 8), ("ghu_", 8), ("ghs_", 8), ("ghr_", 8), ("github_pat_", 8), ("sk-", 8), ("AKIA", 12), ("eyJ", 8), ("xoxb-", 8), ("xoxp-", 8)];
    for (p, min) in PREFIXES {
        if rest.starts_with(p.as_bytes()) {
            let n = body(p.len());
            // For text a Bot writes into a file only the real shape counts (a real key is long; a token that is a JWT has dots),
            // so ordinary words like "sk-learn" or a CSS class are left alone.
            let min = if strict { if p == "AKIA" { 16 } else { 20 } } else { min };
            let jwt_ok = !strict || p != "eyJ" || rest[p.len()..p.len() + n].contains(&b'.');
            return (n >= min && jwt_ok).then_some((0, p.len() + n));
        }
    }
    if strict {
        return None;
    }
    // The word after `Bearer ` or `Basic ` is the secret; the word stays.
    for p in ["Bearer ", "Basic ", "bearer ", "basic "] {
        if rest.starts_with(p.as_bytes()) {
            let n = body(p.len());
            return (n >= 12).then_some((p.len(), n));
        }
    }
    None
}

/// `https://name:password@host` -> `https://name:***@host`.
fn mask_userinfo(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("://") {
        let (head, tail) = rest.split_at(i + 3);
        out.push_str(head);
        let end = tail.find(|c: char| c == '/' || c == '?' || c == '#' || c.is_whitespace()).unwrap_or(tail.len());
        let auth = &tail[..end];
        match (auth.rfind('@'), auth.find(':')) {
            (Some(at), Some(colon)) if colon < at => {
                out.push_str(&auth[..colon + 1]);
                out.push_str("***");
                out.push_str(&auth[at..]);
            }
            _ => out.push_str(auth),
        }
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// Hides what must never be shown: the project's own secret values and anything shaped like a token.
pub fn redact(text: &str, secrets: &[String]) -> String {
    redact_with(text, secrets, 4, false)
}

/// The shorter, stricter test used for text a Bot WRITES into a file: only project secret values of 8 characters or more
/// and strict token shapes count. Ordinary prose and CSS ("Basic plan", "Bearer of good news") are never refused.
pub fn redact_strict(text: &str, secrets: &[String]) -> String {
    redact_with(text, secrets, 8, true)
}

fn redact_with(text: &str, secrets: &[String], min_secret: usize, strict: bool) -> String {
    let mut t = text.to_string();
    for s in secrets {
        if s.chars().count() >= min_secret {
            t = t.replace(s.as_str(), "***");
        }
    }
    let b = t.as_bytes();
    let mut out = String::with_capacity(t.len());
    let mut i = 0;
    while i < b.len() {
        if let Some((keep, hide)) = secret_at(b, i, strict) {
            out.push_str(&t[i..i + keep]);
            out.push_str("***");
            i += keep + hide;
            continue;
        }
        let ch = t[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    mask_userinfo(&out)
}

/// The values of the project's secrets, for the redactor. The server is their only reader.
pub(crate) fn project_secrets(app: &App, id: &str) -> Vec<String> {
    code_env::secret_names(app, id).iter().filter_map(|n| code_env::secret_for_run(app, id, n)).filter(|v| v.chars().count() >= 4).collect()
}

// ---------------------------------------------------------------- The repo copy and git

#[derive(Clone)]
pub(crate) struct Ctx {
    pub(crate) p: code::Project,
    pub(crate) dir: PathBuf,
    pub(crate) default: String,
}

/// The project, its repo copy and a check that the copy's git settings are plain.
pub(crate) fn ctx(app: &App, id: &str) -> Result<Ctx, ApiError> {
    let p = code::project(app, id)?;
    if p.repo.is_empty() && super::code_templates::local_copy(app, &p.id).is_none() {
        return Err(conflict("This project has no repository yet."));
    }
    let (dir, default) = code::copy_for(app, &p).ok_or_else(|| conflict("The copy of the repository is not ready yet."))?;
    plain_config(&dir)?;
    Ok(Ctx { p, dir, default })
}

/// True for a blank project: no GitHub repo and no working copy made yet (code_templates.rs makes an empty one on demand).
pub(crate) fn blank(app: &App, id: &str) -> bool {
    code::project(app, id).is_ok_and(|p| p.repo.is_empty() && super::code_templates::local_copy(app, &p.id).is_none())
}

/// `ctx` for an ACTION (a terminal, a command, a file write, a team write, save or run): a blank project gets its empty
/// working copy first, so the place is the same everywhere and nothing says "no repository yet" for it. A project with a
/// repo whose copy is not ready keeps the old answer. Plain reads use `ctx` and never make a copy.
pub(crate) async fn ctx_make(app: &App, id: &str) -> Result<Ctx, ApiError> {
    if blank(app, id) {
        super::code_templates::ensure_local_copy(app, id).await?;
    }
    let c = ctx(app, id)?;
    // A copy with no first commit (a brand-new empty GitHub repo) heals itself here: it takes GitHub's main line when GitHub has one,
    // else makes one empty first commit (nothing is sent). It takes the copy lock itself, so the caller must not hold it.
    super::code_heal::ensure_first_commit(app, &c).await?;
    Ok(c)
}

/// `.git/config` may hold only the plain settings a clone writes. Anything else (a program to run for a diff, a
/// filter, an alias, an editor, a hook folder, an include) could run something with the server's rights, so git is
/// not started in such a copy. `.git` must be a real folder or a verified worktree pointer inside `worktrees/`.
pub(crate) fn plain_config(dir: &Path) -> Result<(), ApiError> {
    let refuse = || conflict("The settings of this copy were changed in a way that could run programs, so VectoCode will not run git here. Ask a Bot to put them back, or copy the project again.");
    let config_path = match std::fs::symlink_metadata(dir.join(".git")) {
        Ok(m) if m.is_dir() => dir.join(".git").join("config"),
        Ok(m) if m.is_file() => worktree_git_config(dir, &dir.join(".git"), &refuse)?,
        _ => return Err(refuse()),
    };
    let Ok(text) = std::fs::read_to_string(&config_path) else {
        return Err(refuse());
    };
    parse_git_config_text(&text, &refuse)
}

fn worktree_git_config(wt_dir: &Path, dotgit: &Path, refuse: &dyn Fn() -> ApiError) -> Result<std::path::PathBuf, ApiError> {
    let Ok(ptr) = std::fs::read_to_string(dotgit) else { return Err(refuse()) };
    let Some(raw) = ptr.lines().next().and_then(|l| l.strip_prefix("gitdir:")).map(str::trim).filter(|s| !s.is_empty()) else {
        return Err(refuse());
    };
    let gd = if Path::new(raw).is_absolute() { std::path::PathBuf::from(raw) } else { wt_dir.join(raw) };
    if std::fs::symlink_metadata(&gd).map(|m| !m.is_dir()).unwrap_or(true) {
        return Err(refuse());
    }
    let (Ok(wt_c), Ok(gd_c)) = (std::fs::canonicalize(wt_dir), std::fs::canonicalize(&gd)) else { return Err(refuse()) };
    let Some(meta_dir) = gd_c.parent().filter(|p| p.file_name().is_some_and(|n| n == "worktrees")) else { return Err(refuse()) };
    let Some(common_git) = meta_dir.parent().filter(|p| p.file_name().is_some_and(|n| n == ".git")) else { return Err(refuse()) };
    let Some(base_repo) = common_git.parent().filter(|p| p.file_name().is_some_and(|n| n == "repo")) else { return Err(refuse()) };
    let same_copy = wt_c.parent().is_some_and(|p| p.file_name().is_some_and(|n| n == "worktrees") && p.parent() == base_repo.parent());
    let common_ok = std::fs::symlink_metadata(gd_c.join("commondir")).is_ok_and(|m| m.is_file())
        && std::fs::read_to_string(gd_c.join("commondir")).is_ok_and(|c| c.trim() == "../..");
    if !same_copy || !common_ok || std::fs::symlink_metadata(common_git.join("config")).map(|m| !m.is_file()).unwrap_or(true) {
        return Err(refuse());
    }
    Ok(common_git.join("config"))
}

fn parse_git_config_text(text: &str, refuse: &dyn Fn() -> ApiError) -> Result<(), ApiError> {
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if line.ends_with('\\') {
            return Err(refuse());
        }
        if let Some(h) = line.strip_prefix('[') {
            let Some(end) = h.find(']') else { return Err(refuse()) };
            let after = h[end + 1..].trim();
            if !after.is_empty() && !after.starts_with('#') && !after.starts_with(';') {
                return Err(refuse());
            }
            let name = h[..end].trim().to_ascii_lowercase();
            let base = name.split_whitespace().next().unwrap_or("").to_string();
            if !["core", "remote", "branch", "user", "init"].contains(&base.as_str()) {
                return Err(refuse());
            }
            section = base;
            continue;
        }
        let (key, value) = match line.split_once('=') {
            Some((k, v)) => (k.trim().to_ascii_lowercase(), v.trim().to_string()),
            None => (line.to_ascii_lowercase(), String::new()),
        };
        let ok = match section.as_str() {
            "core" => ["repositoryformatversion", "filemode", "bare", "logallrefupdates", "ignorecase", "precomposeunicode", "symlinks"].contains(&key.as_str()),
            "remote" => (key == "fetch") || (key == "url" && !value.contains("::") && !value.starts_with('-')),
            "branch" => ["remote", "merge"].contains(&key.as_str()),
            "user" => ["name", "email"].contains(&key.as_str()),
            "init" => key == "defaultbranch",
            _ => false,
        };
        if !ok {
            return Err(refuse());
        }
    }
    Ok(())
}

pub(crate) struct Out {
    bytes: Vec<u8>,
    cut: bool,
}

impl Out {
    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).to_string()
    }
    /// True when the output was longer than the limit and was cut.
    pub(crate) fn was_cut(&self) -> bool {
        self.cut
    }
}

pub(crate) fn kill_group(pid: Option<u32>) {
    if let Some(p) = pid {
        crate::worker::kill_group(p, "KILL");
    }
}

/// Every git this server starts for a copy is made here: hooks, file watchers and outside programs are off, nothing of the
/// server's own environment is passed on, and the arguments are fixed text (a key's value is never one of them).
pub(crate) fn git_cmd(dir: &Path, args: &[&str], who: Option<&(String, String)>) -> tokio::process::Command {
    #[cfg(test)]
    GIT_LOG.lock().unwrap_or_else(|e| e.into_inner()).push((dir.to_path_buf(), args.iter().map(|a| a.to_string()).collect()));
    let mut cmd = tokio::process::Command::new("git");
    cmd.args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "core.quotepath=false", "-c", "protocol.allow=never", "-c", "core.pager=cat", "-c", "gc.auto=0", "-c", "commit.gpgsign=false", "-c", "core.editor=true"])
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into()))
        .env("HOME", std::env::temp_dir())
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_EDITOR", "true")
        .env("GIT_PAGER", "cat")
        .env("GIT_AUTHOR_NAME", "VectoCode")
        .env("GIT_AUTHOR_EMAIL", "vectocode@localhost")
        .env("GIT_COMMITTER_NAME", "VectoCode")
        .env("GIT_COMMITTER_EMAIL", "vectocode@localhost")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .process_group(0)
        .kill_on_drop(true);
    // The owner's GitHub identity, for this one command: author and committer (a later `env` replaces the default above).
    if let Some((name, email)) = who {
        cmd.env("GIT_AUTHOR_NAME", name).env("GIT_AUTHOR_EMAIL", email).env("GIT_COMMITTER_NAME", name).env("GIT_COMMITTER_EMAIL", email);
    }
    cmd
}

/// Tests only: every git argument list started, with the folder it ran in.
#[cfg(test)]
pub(crate) static GIT_LOG: Mutex<Vec<(PathBuf, Vec<String>)>> = Mutex::new(Vec::new());

/// Runs `git` with an argument list (never a shell). Hooks, file watchers and outside programs are off, nothing of
/// the server's own environment is passed on, and the output is capped at `limit` bytes. `Err` is a plain sentence.
pub(crate) async fn git(dir: &Path, args: &[&str], limit: usize, secs: u64) -> Result<Out, String> {
    git_as(dir, args, limit, secs, None).await
}

/// `git`, with commits made by this command authored and committed as `who` (name, email) instead of the default.
pub(crate) async fn git_as(dir: &Path, args: &[&str], limit: usize, secs: u64, who: Option<&(String, String)>) -> Result<Out, String> {
    clear_stale_index_lock(dir, STALE_LOCK_SECS);
    let had_lock = std::fs::symlink_metadata(dir.join(".git").join("index.lock")).is_ok();
    let started = std::time::SystemTime::now();
    let mut cmd = git_cmd(dir, args, who);
    let mut child = cmd.spawn().map_err(|_| "Git is not installed on the server.".to_string())?;
    let pid = child.id();
    let (mut so, se) = (child.stdout.take().ok_or("Git gave no answer.")?, child.stderr.take().ok_or("Git gave no answer.")?);
    // What git says on the side is read on its own, so a full pipe on either side cannot hold the other up.
    let err_task = tokio::spawn(async move {
        let mut b = Vec::new();
        let _ = se.take(64 * 1024).read_to_end(&mut b).await;
        b
    });
    let mut bytes = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(secs), (&mut so).take(limit as u64 + 1).read_to_end(&mut bytes)).await;
    if !matches!(read, Ok(Ok(_))) {
        kill_group(pid);
        let _ = child.kill().await;
        let _ = child.wait().await;
        err_task.abort();
        // A git that was killed in the middle leaves its own lock behind, and every later change would fail on it.
        drop_lock_made_since(dir, started, had_lock);
        return Err("Git took too long.".into());
    }
    if bytes.len() > limit {
        bytes.truncate(limit);
        kill_group(pid);
        let _ = child.kill().await;
        err_task.abort();
        return Ok(Out { bytes, cut: true });
    }
    let err = tokio::time::timeout(Duration::from_secs(5), err_task).await.ok().and_then(|r| r.ok()).unwrap_or_default();
    let status = child.wait().await.map_err(|_| "Git did not finish.".to_string())?;
    if status.success() {
        Ok(Out { bytes, cut: false })
    } else {
        let said: String = String::from_utf8_lossy(&err).lines().map(str::trim).filter(|l| !l.is_empty()).take(2).collect::<Vec<_>>().join(" ");
        Err(redact(&clip(&said, 300), &[]))
    }
}

/// A `.git/index.lock` that is older than this was left by a git that died. Nothing real holds it that long.
pub(crate) const STALE_LOCK_SECS: u64 = 60;

/// Removes `.git/index.lock` when it is older than `older_than` seconds.
pub(crate) fn clear_stale_index_lock(dir: &Path, older_than: u64) -> bool {
    let lock = dir.join(".git").join("index.lock");
    let old = std::fs::symlink_metadata(&lock).ok().filter(|m| m.is_file()).and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() >= older_than);
    old && std::fs::remove_file(&lock).is_ok()
}

/// After a git was killed: removes `.git/index.lock` when this command created it (no lock existed before)
/// or its modified time is at or after `started - 1s` (accounting for coarse filesystem timestamp ticks).
pub(crate) fn drop_lock_made_since(dir: &Path, started: std::time::SystemTime, had_lock: bool) {
    let lock = dir.join(".git").join("index.lock");
    let Ok(meta) = std::fs::symlink_metadata(&lock) else { return };
    if !meta.is_file() {
        return;
    }
    let floor = started.checked_sub(Duration::from_secs(1)).unwrap_or(started);
    let ours = !had_lock || meta.modified().ok().is_some_and(|t| t >= floor);
    if ours {
        let _ = std::fs::remove_file(&lock);
    }
}

static COPY_LOCKS: Mutex<Option<HashMap<PathBuf, std::sync::Arc<tokio::sync::Mutex<()>>>>> = Mutex::new(None);

/// The one lock per repo copy that every route that changes git holds while it works (the Builder's write and save, the
/// person's file save, an undo, going back, a deploy branch), so two of them never fight over the index or a branch.
/// Do not take it twice in a row in one task (it is not re-entrant).
pub(crate) async fn copy_lock(dir: &Path) -> tokio::sync::OwnedMutexGuard<()> {
    let m = {
        let mut g = COPY_LOCKS.lock().unwrap_or_else(|e| e.into_inner());
        g.get_or_insert_with(HashMap::new).entry(dir.to_path_buf()).or_default().clone()
    };
    m.lock_owned().await
}

pub(crate) async fn git_text(dir: &Path, args: &[&str]) -> Result<String, String> {
    Ok(git(dir, args, 1_000_000, 60).await?.text().trim().to_string())
}

/// `git_text` for a command that makes a commit: as the owner's GitHub identity when there is one.
pub(crate) async fn git_text_as(dir: &Path, args: &[&str], who: Option<&(String, String)>) -> Result<String, String> {
    Ok(git_as(dir, args, 1_000_000, 60, who).await?.text().trim().to_string())
}

/// The commit to send to GitHub in place of `sha` (the copy's head) so that the head is the owner's. `who` is the owner's identity,
/// read BEFORE any lock (`github::commit_identity`); `None` (not signed in) leaves `sha` as it is. When the head's author email is not
/// the owner's and its files are not the empty tree, one child commit with the same files is made on top of it as the owner, and the
/// current branch moves to it with compare-and-set. Nothing is rewritten, nothing is forced, no network, no store. Takes the copy lock
/// itself: do not hold it. Any trouble (a detached head, the branch moved in between) gives back `sha` unchanged.
/// `keep_main`: the copy way (a branch is sent, the main line is not) passes the repository's default branch name, and then a branch
/// that is a main line of the copy (`code_build::main_line`) is NOT moved: the commit is made and sent, the local main stays where it was.
pub(crate) async fn owner_tip(dir: &Path, who: Option<&(String, String)>, sha: &str, keep_main: Option<&str>) -> String {
    if who.is_none() {
        return sha.to_string();
    }
    let _one = copy_lock(dir).await;
    owner_tip_inner(dir, who, sha, None, keep_main).await
}

/// `owner_tip` for a caller that already holds the copy lock. `branch`: the branch to move (None: the one the copy stands on).
pub(crate) async fn owner_tip_locked(dir: &Path, who: Option<&(String, String)>, sha: &str, branch: Option<&str>) -> String {
    owner_tip_inner(dir, who, sha, branch, None).await
}

async fn owner_tip_inner(dir: &Path, who: Option<&(String, String)>, sha: &str, branch: Option<&str>, keep_main: Option<&str>) -> String {
    let unchanged = || sha.to_string();
    let Some(who) = who else { return unchanged() };
    if !valid_full_sha(sha) {
        return unchanged();
    }
    let name = match branch {
        Some(b) => b.to_string(),
        None => working_branch(dir).await,
    };
    if name == "HEAD" || !github::valid_branch(&name) {
        return unchanged();
    }
    let reference = format!("refs/heads/{name}");
    let (Ok(author), Ok(tree), Ok(empty)) = (
        git_text(dir, &["log", "-1", "--format=%ae", sha]).await,
        git_text(dir, &["rev-parse", &format!("{sha}^{{tree}}")]).await,
        git_text(dir, &["hash-object", "-t", "tree", "--", "/dev/null"]).await,
    ) else {
        return unchanged();
    };
    if author == who.1 || tree == empty {
        return unchanged();
    }
    let made = match git_text_as(dir, &["commit-tree", &tree, "-p", sha, "-m", OWNER_TIP_MESSAGE], Some(who)).await {
        Ok(n) if valid_full_sha(&n) => n,
        Ok(_) => return unchanged(),
        Err(e) => {
            eprintln!("code_hood: the owner's commit could not be made: {e}");
            return unchanged();
        }
    };
    // The copy way never moves a main line of the copy: the new commit gets its own branch on GitHub, and the local main stays put.
    if keep_main.is_some_and(|d| super::code_build::main_line(&name, d)) {
        return made;
    }
    // Compare-and-set: the branch moves only while it is still at `sha`.
    if let Err(e) = git_text(dir, &["update-ref", &reference, &made, sha]).await {
        eprintln!("code_hood: the branch moved before the owner's commit could be put on it, so it was not sent as the owner: {e}");
        return unchanged();
    }
    made
}

/// The message of the commit that puts the owner's name on top of a head made by someone else.
pub(crate) const OWNER_TIP_MESSAGE: &str = "Deploy";

/// How a key is called for the person, never its value: the service's name ("Fish Audio"), the name the person gave it, or its own name.
pub(crate) fn key_label(app: &App, id: &str, name: &str) -> String {
    let row = code_env::secret_rows(app, id).into_iter().find(|r| r.name == name);
    row.as_ref()
        .and_then(|r| super::code_keys::kind_by_id(&r.service))
        .or_else(|| super::code_keys::kind_by_name(name))
        .map(|k| k.brand.to_string())
        .or_else(|| row.filter(|r| r.service == "custom" && !r.label.is_empty()).map(|r| r.label))
        .unwrap_or_else(|| name.to_string())
}

/// A key the check found in what is about to be sent. Never its value.
#[derive(Debug)]
pub(crate) struct KeyHit {
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) file: String,
    /// True when the files as they are now (the commit being sent) hold it. False when only an earlier saved step does.
    pub(crate) current: bool,
}

/// Where the app keeps a local note of what it has already sent, one per place it sent to (`refs/vectocode/sent/<branch>`).
/// What these notes reach is not looked at again: it is already on GitHub.
pub(crate) const SENT_REFS: &str = "refs/vectocode/sent";

/// After a push worked: notes what was sent (best effort; a failure only means the next check looks at a little more).
pub(crate) async fn record_sent(dir: &Path, target: &str, sha: &str) {
    if !valid_full_sha(sha) || !github::valid_branch(target) {
        return;
    }
    let name = format!("{SENT_REFS}/{target}");
    let _ = git(dir, &["update-ref", &name, sha], 10_000, 20).await;
}

fn valid_full_sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What to look for in the files for one key: its longest line of 8 or more characters (a value that spans lines is found by
/// that line; one shorter than 8 characters would match ordinary text and is not looked for), cut to 8 KB.
fn needle_of(value: &str) -> Option<String> {
    let line = value.split('\n').map(|l| l.trim_end_matches('\r')).filter(|l| l.chars().count() >= 8 && !l.contains('\0')).max_by_key(|l| l.len())?;
    let mut end = line.len().min(8192);
    while !line.is_char_boundary(end) {
        end -= 1;
    }
    Some(line[..end].to_string())
}

/// Checks the commits that would go out: everything up to `tip` that no remote branch of the copy and no earlier send has.
/// No key value is ever put on a command line or in the environment: git's own output is read as it comes (the objects that
/// are new, then their text in 64 KB pieces, with the end of each piece kept so a value split across two pieces is still found),
/// and the values are compared here. Each key is looked for by its longest line of 8 or more characters. Returns the keys found,
/// by name, label and file. `Err` is a plain sentence when git could not be asked or took too long.
pub(crate) async fn keys_in_unpushed(app: &App, id: &str, dir: &Path, tip: &str) -> Result<Vec<KeyHit>, ApiError> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
    // The keys are read FIRST (each read takes and frees the store lock); no lock is held while git runs.
    let mut needles: Vec<(String, String)> = Vec::new();
    for n in code_env::secret_names(app, id) {
        if let Some(needle) = code_env::secret_for_run(app, id, &n).and_then(|v| needle_of(&v)) {
            needles.push((n, needle));
        }
    }
    if needles.is_empty() {
        return Ok(vec![]);
    }
    let unchecked = || conflict("The work could not be checked for keys, so nothing was sent.");
    let tip_ok = tip == "HEAD" || valid_full_sha(tip) || tip.strip_prefix("refs/heads/").is_some_and(github::valid_branch);
    if !tip_ok {
        return Err(unchecked());
    }
    // The files as they are at the tip: blob id and path.
    let tree = git(dir, &["ls-tree", "-r", "-z", "--full-tree", tip], 16_000_000, 60).await.map_err(|_| unchecked())?;
    if tree.cut {
        return Err(unchecked());
    }
    let mut current: HashMap<String, String> = HashMap::new();
    for e in tree.text().split('\0').filter(|e| !e.is_empty()) {
        if let Some((meta, path)) = e.split_once('\t') {
            let mut m = meta.split_whitespace();
            if let (Some(_mode), Some("blob"), Some(sha)) = (m.next(), m.next(), m.next()) {
                current.insert(sha.to_string(), path.to_string());
            }
        }
    }
    // The objects that are new: not reachable from any remote branch of the copy or from an earlier send.
    let glob = format!("--glob={SENT_REFS}/*");
    let listed = git(dir, &["rev-list", "--objects", tip, "--not", "--remotes", &glob, "--"], 16_000_000, 60).await.map_err(|_| unchecked())?;
    if listed.cut {
        return Err(unchecked());
    }
    let mut shas: Vec<String> = Vec::new();
    let mut hint: HashMap<String, String> = HashMap::new();
    for l in listed.text().lines() {
        let (sha, path) = l.split_once(' ').unwrap_or((l, ""));
        if valid_full_sha(sha) {
            shas.push(sha.to_string());
            if !path.is_empty() {
                hint.insert(sha.to_string(), path.to_string());
            }
        }
    }
    if shas.is_empty() {
        return Ok(vec![]);
    }
    let mut cmd = git_cmd(dir, &["cat-file", "--batch"], None);
    cmd.stdin(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().map_err(|_| unchecked())?;
    let pid = child.id();
    let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else { return Err(unchecked()) };
    // The ids go in on one side while the text comes out on the other, so neither pipe can fill and stop the other.
    let feed = tokio::spawn(async move {
        let mut w = tokio::io::BufWriter::new(stdin);
        for s in shas {
            if w.write_all(s.as_bytes()).await.is_err() || w.write_all(b"\n").await.is_err() {
                return;
            }
        }
        let _ = w.flush().await;
        let _ = w.shutdown().await;
    });
    let overlap = needles.iter().map(|(_, n)| n.len()).max().unwrap_or(8).saturating_sub(1);
    let read = async {
        let mut r = tokio::io::BufReader::with_capacity(64 * 1024, stdout);
        let mut found: HashMap<String, (bool, String)> = HashMap::new();
        let mut head: Vec<u8> = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        let mut hay: Vec<u8> = Vec::new();
        loop {
            head.clear();
            let n = (&mut r).take(512).read_until(b'\n', &mut head).await.map_err(|_| ())?;
            if n == 0 {
                break;
            }
            let line = String::from_utf8_lossy(&head);
            let mut p = line.trim_end().split(' ');
            let (sha, kind, size) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().and_then(|x| x.parse::<u64>().ok()));
            let Some(size) = size else {
                if kind == "missing" {
                    continue;
                }
                return Err(());
            };
            let is_blob = kind == "blob";
            let mut hit = vec![false; needles.len()];
            let mut carry: Vec<u8> = Vec::new();
            let mut left = size;
            while left > 0 {
                let want = (buf.len() as u64).min(left) as usize;
                let n = r.read(&mut buf[..want]).await.map_err(|_| ())?;
                if n == 0 {
                    return Err(());
                }
                left -= n as u64;
                if is_blob {
                    hay.clear();
                    hay.extend_from_slice(&carry);
                    hay.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&hay);
                    for (i, (_, needle)) in needles.iter().enumerate() {
                        if !hit[i] && text.contains(needle.as_str()) {
                            hit[i] = true;
                        }
                    }
                    drop(text);
                    carry = hay[hay.len().saturating_sub(overlap)..].to_vec();
                }
            }
            // The line feed after the text.
            let mut nl = [0u8; 1];
            r.read_exact(&mut nl).await.map_err(|_| ())?;
            if is_blob && hit.iter().any(|h| *h) {
                let now = current.get(sha);
                let file = now.or_else(|| hint.get(sha)).cloned().unwrap_or_default();
                for (i, (name, _)) in needles.iter().enumerate() {
                    if !hit[i] {
                        continue;
                    }
                    let entry = found.entry(name.clone()).or_insert_with(|| (false, file.clone()));
                    // The files as they are now win over an earlier step.
                    if now.is_some() && !entry.0 {
                        *entry = (true, file.clone());
                    }
                }
            }
        }
        Ok::<_, ()>(found)
    };
    let done = tokio::time::timeout(Duration::from_secs(120), read).await;
    feed.abort();
    kill_group(pid);
    let _ = child.kill().await;
    let _ = child.wait().await;
    let found = match done {
        Ok(Ok(f)) => f,
        _ => return Err(unchecked()),
    };
    let secrets = project_secrets(app, id);
    let mut hits: Vec<KeyHit> = found
        .into_iter()
        .map(|(name, (now, file))| KeyHit { label: key_label(app, id, &name), file: clip(&redact(&file, &secrets), 200), current: now, name })
        .collect();
    hits.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(hits)
}

/// Before the person's Deploy (or any send to a host) pushes: the commits about to go (everything up to `tip` that GitHub does not
/// already have) must not hold the value of any of the project's keys, in any file or any step of the history. When one does,
/// nothing is sent and the answer says which key (by its label, never its value), in which file, and whether it is in the files
/// as they are now or only in an earlier saved step. The answer also lists the key names (`keys`), so the owner can choose to
/// send anyway for exactly those keys, this one time (`allow`). Returns the hits that were allowed (for the activity line).
pub(crate) async fn refuse_keys_in_unpushed(app: &App, id: &str, dir: &Path, tip: &str, allow: &[String]) -> Result<Vec<KeyHit>, ApiError> {
    let hits = keys_in_unpushed(app, id, dir, tip).await?;
    if hits.is_empty() || hits.iter().all(|h| allow.contains(&h.name)) {
        return Ok(hits);
    }
    let said: Vec<String> = hits
        .iter()
        .map(|h| if h.current { format!("Your {} key is written in {}. Take it out, or send anyway.", h.label, h.file_or_step()) } else { format!("An earlier saved step still holds your {} key ({}). Sending now would send that step too.", h.label, h.file_or_step()) })
        .collect();
    let keys: Vec<Value> = hits.iter().map(|h| json!({ "name": h.name, "label": h.label, "file": h.file, "where": if h.current { "files" } else { "step" } })).collect();
    Err(crate::coded_with(StatusCode::CONFLICT, "keys_found", &json!({ "keys": keys }), format!("Nothing was sent. {}", said.join(" "))))
}

impl KeyHit {
    fn file_or_step(&self) -> String {
        if self.file.is_empty() { "a step of your work".to_string() } else { self.file.clone() }
    }
}

/// The key names the owner chose to send anyway (`allow_keys` in the body of a send). Plain names only.
pub(crate) fn allow_keys_of(v: &Value) -> Vec<String> {
    v["allow_keys"].as_array().map(|a| a.iter().filter_map(|k| k.as_str()).map(|k| k.trim().to_string()).filter(|k| !k.is_empty() && k.len() <= 128).take(40).collect()).unwrap_or_default()
}

/// The activity line for a send the owner chose to make with keys in the files: the key labels only.
pub(crate) fn log_sent_anyway(app: &App, project: &str, hits: &[KeyHit]) {
    for h in hits {
        let line = if h.current { format!("Code: you chose to send {project} with your {} key in the files.", h.label) } else { format!("Code: you chose to send {project} with your {} key in an earlier saved step.", h.label) };
        activity::log(app, None, "control", &line, None, None);
    }
}

/// The full sha of a commit-ish, or None.
pub(crate) async fn resolve(dir: &Path, name: &str) -> Option<String> {
    let spec = format!("{name}^{{commit}}");
    git_text(dir, &["rev-parse", "--verify", "--quiet", &spec]).await.ok().filter(|s| s.len() == 40)
}

pub(crate) async fn base_ref(c: &Ctx) -> Option<String> {
    for r in [format!("refs/remotes/origin/{}", c.default), format!("refs/heads/{}", c.default)] {
        if resolve(&c.dir, &r).await.is_some() {
            return Some(r);
        }
    }
    None
}

pub(crate) async fn working_branch(dir: &Path) -> String {
    git_text(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).await.unwrap_or_else(|_| "HEAD".into())
}

// ---------------------------------------------------------------- Git: branches, log, commit

pub(crate) async fn git_branches(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    // A blank project has no copy yet (an action makes it): there are no branches to show.
    if blank(&app, &id) {
        return Ok(Json(json!({ "branches": [], "default": "main", "current": "main" })));
    }
    let c = ctx(&app, &id)?;
    let fmt = "%(refname:short)%1f%(objectname)%1f%(HEAD)%1f%(authorname)%1f%(committerdate:iso-strict)%1f%(contents:subject)%1e";
    let raw = git(&c.dir, &["for-each-ref", &format!("--format={fmt}"), "--sort=-committerdate", "refs/heads", "refs/remotes"], 2_000_000, 60).await.map_err(conflict)?.text();
    let base = base_ref(&c).await;
    let current = working_branch(&c.dir).await;
    let hide = rd.hide(&app, &id);
    let mut branches = Vec::new();
    for rec in raw.split('\u{1e}').map(|r| r.trim_matches('\n')).filter(|r| !r.is_empty()) {
        let f: Vec<&str> = rec.split('\u{1f}').collect();
        if f.len() < 6 || f[0].ends_with("/HEAD") || f[0] == "origin" {
            continue;
        }
        let remote = f[0].starts_with("origin/");
        let (mut ahead, mut behind) = (Value::Null, Value::Null);
        if let (Some(b), true) = (&base, branches.len() < 60) {
            if let Ok(s) = git_text(&c.dir, &["rev-list", "--left-right", "--count", &format!("{b}...{}", f[1])]).await {
                let mut it = s.split_whitespace().filter_map(|n| n.parse::<u64>().ok());
                (behind, ahead) = (json!(it.next()), json!(it.next()));
            }
        }
        branches.push(json!({
            "name": f[0], "remote": remote, "current": f[2].trim() == "*", "sha": f[1], "short": &f[1][..f[1].len().min(7)],
            "ahead": ahead, "behind": behind,
            "last": { "author": f[3], "date": f[4], "subject": hide.text(&clip(f[5], 200)) },
        }));
        if branches.len() >= 200 {
            break;
        }
    }
    Ok(Json(json!({ "branches": branches, "default": c.default, "current": current })))
}

pub(crate) async fn git_log(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    rd.check(&app, &id)?;
    if blank(&app, &id) {
        return Ok(Json(json!({ "branch": "main", "commits": [] })));
    }
    let c = ctx(&app, &id)?;
    let branch = q.get("branch").map(String::as_str).filter(|s| !s.is_empty()).unwrap_or("HEAD");
    if !valid_ref(branch) {
        return Err(bad("That branch name is not allowed."));
    }
    let limit = q.get("limit").and_then(|s| s.parse::<usize>().ok()).unwrap_or(50).clamp(1, 200);
    let fmt = "--format=%H%x1f%an%x1f%aI%x1f%s%x1e";
    let raw = git(&c.dir, &["log", "--no-ext-diff", "--no-textconv", "-n", &limit.to_string(), fmt, branch, "--"], 2_000_000, 60).await.map_err(conflict)?.text();
    let hide = rd.hide(&app, &id);
    let page: Vec<String> = raw.split('\u{1e}').filter_map(|r| r.trim_matches('\n').split('\u{1f}').next().map(String::from)).collect();
    let bots = bot_commit_names(&app, &id, &page);
    let commits: Vec<Value> = raw
        .split('\u{1e}')
        .map(|r| r.trim_matches('\n'))
        .filter(|r| !r.is_empty())
        .filter_map(|r| {
            let f: Vec<&str> = r.split('\u{1f}').collect();
            (f.len() >= 4).then(|| json!({ "sha": f[0], "short": &f[0][..f[0].len().min(7)], "author": bots.get(f[0]).map(String::as_str).unwrap_or(f[1]), "date": f[2], "subject": hide.text(&clip(f[3], 200)) }))
        })
        .collect();
    Ok(Json(json!({ "branch": branch, "commits": commits })))
}

/// `git show --numstat -z`: `<added>\t<removed>\t<path>\0` per file (no renames).
fn parse_numstat(raw: &str) -> Vec<(String, u64, u64, bool)> {
    raw.split('\0')
        .filter(|e| !e.trim_matches('\n').is_empty())
        .filter_map(|e| {
            let mut p = e.trim_start_matches('\n').splitn(3, '\t');
            let (a, r, path) = (p.next()?, p.next()?, p.next()?);
            Some((path.to_string(), a.parse().unwrap_or(0), r.parse().unwrap_or(0), a == "-" && r == "-"))
        })
        .collect()
}

/// Splits one long patch into the pieces that start with `diff --git`, in order.
fn split_patch(all: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    for line in all.split_inclusive('\n') {
        if line.starts_with("diff --git ") && !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        }
        cur.push_str(line);
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    parts
}

pub(crate) async fn git_commit(State(app): State<AppState>, rd: Reader, UrlPath((id, sha)): UrlPath<(String, String)>) -> Res {
    rd.check(&app, &id)?;
    if !valid_sha(&sha) {
        return Err(bad("That is not a commit."));
    }
    let c = ctx(&app, &id)?;
    let full = resolve(&c.dir, &sha).await.ok_or_else(|| not_found("Commit"))?;
    let meta = git(&c.dir, &["show", "-s", "--format=%an%x1f%aI%x1f%s%x1f%b", &full], 200_000, 60).await.map_err(conflict)?.text();
    let f: Vec<&str> = meta.trim_end().splitn(4, '\u{1f}').collect();
    let flags = ["show", "--format=", "--no-ext-diff", "--no-textconv", "--no-renames", "--first-parent"];
    let nums = {
        let mut a = flags.to_vec();
        a.extend(["--numstat", "-z", full.as_str()]);
        parse_numstat(&git(&c.dir, &a, 4_000_000, 60).await.map_err(conflict)?.text())
    };
    let patch = {
        let mut a = flags.to_vec();
        a.extend(["-p", full.as_str()]);
        git(&c.dir, &a, 4_000_000, 60).await.map_err(conflict)?
    };
    // A Bot reads the patch with every key value hidden (the owner's own read is whole).
    let hide = rd.hide(&app, &id);
    let parts = split_patch(&hide.text(&patch.text()));
    let files: Vec<Value> = nums
        .iter()
        .take(FILES_MAX)
        .enumerate()
        .map(|(i, (path, added, removed, binary))| {
            let text = if *binary { "Binary file: not shown.".to_string() } else { cut_patch(parts.get(i).cloned().unwrap_or_default()) };
            json!({ "path": path, "added": added, "removed": removed, "patch": text })
        })
        .collect();
    Ok(Json(json!({
        "sha": full, "short": &full[..7], "author": bot_commit_names(&app, &id, std::slice::from_ref(&full)).get(&full).map(String::as_str).unwrap_or(f.first().unwrap_or(&"")), "date": f.get(1).unwrap_or(&""), "subject": hide.text(&clip(f.get(2).unwrap_or(&""), 200)),
        "body": hide.text(&clip(f.get(3).unwrap_or(&"").trim(), 4000)), "files": files, "more_files": nums.len() > FILES_MAX || patch.cut,
    })))
}

async fn git_branch_new(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller)?;
    let name = v["name"].as_str().unwrap_or("").trim().to_string();
    let from = v["from"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("HEAD").to_string();
    if !github::valid_branch(&name) || name.eq_ignore_ascii_case("HEAD") || name.starts_with("refs/") {
        return Err(bad("Use letters, digits, dashes and slashes for the name of the working copy."));
    }
    if !valid_ref(&from) {
        return Err(bad("That starting point is not allowed."));
    }
    let c = ctx_make(&app, &id).await?;
    if resolve(&c.dir, &format!("refs/heads/{name}")).await.is_some() {
        return Err(conflict("A working copy with that name already exists."));
    }
    let start = resolve(&c.dir, &from).await.ok_or_else(|| conflict("That starting point was not found."))?;
    git_text(&c.dir, &["branch", &name, &start]).await.map_err(conflict)?;
    activity::log(&app, None, "control", &format!("Code: you made the working copy {name} in {}.", c.p.name), None, None);
    Ok(Json(json!({ "ok": true, "name": name, "sha": start })))
}

async fn git_revert(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller)?;
    do_revert(&app, &id, v["sha"].as_str().unwrap_or("").trim()).await
}

/// Adds a new commit that undoes `sha` on the working branch (never rewrites history, never pushes).
pub(crate) async fn do_revert(app: &App, id: &str, sha: &str) -> Res {
    if !valid_sha(sha) {
        return Err(bad("That is not a commit."));
    }
    let c = ctx(app, id)?;
    // The owner's GitHub identity is read before the lock (it may call GitHub once), and the undo is made as them.
    let who = github::commit_identity(app).await;
    let _one = copy_lock(&c.dir).await;
    let full = resolve(&c.dir, sha).await.ok_or_else(|| not_found("Commit"))?;
    let branch = working_branch(&c.dir).await;
    if branch == "HEAD" {
        return Err(conflict("The working copy is not on a branch, so there is nowhere to add the undo."));
    }
    if git_text(&c.dir, &["merge-base", "--is-ancestor", &full, "HEAD"]).await.is_err() {
        return Err(conflict("That change is not part of the working copy you are on."));
    }
    let parents = git_text(&c.dir, &["rev-list", "--parents", "-n", "1", &full]).await.map_err(conflict)?;
    if parents.split_whitespace().count() > 2 {
        return Err(conflict("That change joins two lines of work. Go back to the version before it by making a new working copy instead."));
    }
    if let Err(e) = git_text_as(&c.dir, &["revert", "--no-edit", &full], who.as_ref()).await {
        // A half-done undo is put back so the copy is as it was.
        let _ = git_text(&c.dir, &["revert", "--abort"]).await;
        let msg = if e.to_ascii_lowercase().contains("conflict") { "Undoing that change clashes with later work, so nothing was changed.".to_string() } else { format!("Nothing was changed. Git said: {e}") };
        return Err(conflict(msg));
    }
    let head = git_text(&c.dir, &["rev-parse", "HEAD"]).await.unwrap_or_default();
    activity::log(app, None, "control", &format!("Code: you undid commit {} in {} (a new commit, nothing rewritten).", &full[..7], c.p.name), None, None);
    Ok(Json(json!({ "ok": true, "branch": branch, "reverted": full, "sha": head, "short": head.get(..7).unwrap_or("") })))
}

// ---------------------------------------------------------------- Raw git: read-only allow-list

const RUN_COMMANDS: [&str; 10] = ["status", "log", "diff", "show", "branch", "remote", "rev-parse", "blame", "ls-files", "shortlog"];
/// Long options that write a file, read a file outside the copy, run a program or leave the copy.
const RUN_BANNED: [&str; 17] = [
    "output", "ext-diff", "textconv", "no-index", "exec", "upload-pack", "receive-pack", "git-dir", "work-tree", "contents", "ignore-revs-file", "exclude-from", "exclude-per-directory", "open-files-in-pager", "paginate", "stdin",
    "no-pager",
];

/// Checks the words of a raw git call and returns what to run. Nothing that writes gets through.
fn check_run_args(args: &[String]) -> Result<Vec<String>, ApiError> {
    let no = |m: &str| bad(m.to_string());
    if args.is_empty() || args.len() > 24 {
        return Err(no("Give git between 1 and 24 words."));
    }
    if args.iter().any(|a| a.len() > 300 || a.contains('\0')) {
        return Err(no("One of the words is too long."));
    }
    let cmd = args[0].as_str();
    if !RUN_COMMANDS.contains(&cmd) {
        return Err(no("Only reading is allowed here: status, log, diff, show, branch, remote -v, rev-parse, blame, ls-files, shortlog."));
    }
    for a in &args[1..] {
        if let Some(long) = a.strip_prefix("--") {
            let name = long.split('=').next().unwrap_or("").to_ascii_lowercase();
            // An unambiguous start of a banned option counts as the option itself.
            if !name.is_empty() && RUN_BANNED.iter().any(|b| b.starts_with(&name)) {
                return Err(no("That option is not allowed here."));
            }
        } else if a.starts_with("-O") || a.starts_with("-X") || a.starts_with("-P") || a == "-o" && cmd == "diff" {
            return Err(no("That option is not allowed here."));
        }
    }
    match cmd {
        "remote" => {
            if !(args.len() == 1 || (args.len() == 2 && args[1] == "-v")) {
                return Err(no("Only `remote -v` is allowed."));
            }
        }
        "branch" => {
            let flags = ["-a", "-r", "-v", "-vv", "--list", "-l", "--show-current", "--all", "--remotes", "--verbose"];
            let takes_ref = ["--contains", "--merged", "--no-merged", "--points-at"];
            let mut i = 1;
            while i < args.len() {
                let a = args[i].as_str();
                if flags.contains(&a) {
                    i += 1;
                } else if takes_ref.contains(&a) && args.get(i + 1).is_some_and(|r| valid_ref(r)) {
                    i += 2;
                } else {
                    return Err(no("Only listing branches is allowed here."));
                }
            }
        }
        _ => {}
    }
    let mut run: Vec<String> = vec![cmd.to_string()];
    if ["diff", "log", "show", "blame"].contains(&cmd) {
        run.extend(["--no-textconv".to_string()]);
    }
    if ["diff", "log", "show"].contains(&cmd) {
        run.push("--no-ext-diff".to_string());
    }
    run.extend(args[1..].iter().cloned());
    // `shortlog` reads from the keyboard unless it is told where to look.
    if cmd == "shortlog" && !args[1..].iter().any(|a| !a.starts_with('-')) {
        run.push("HEAD".to_string());
    }
    Ok(run)
}

async fn git_run(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller)?;
    let args: Vec<String> = v["args"].as_array().ok_or_else(|| bad("Send the words for git as a list."))?.iter().map(|a| a.as_str().map(String::from).ok_or_else(|| bad("Every word must be text."))).collect::<Result<_, _>>()?;
    let run = check_run_args(&args)?;
    let c = ctx(&app, &id)?;
    let refs: Vec<&str> = run.iter().map(String::as_str).collect();
    let out = git(&c.dir, &refs, RUN_OUT, RUN_SECS).await.map_err(conflict)?;
    let text = redact(&out.text(), &project_secrets(&app, &id));
    Ok(Json(json!({ "args": args, "output": text, "truncated": out.cut })))
}

// ---------------------------------------------------------------- GitHub (through github.rs)

#[cfg(test)]
pub(crate) type FakeGh = std::sync::Arc<dyn Fn(&str, &str, Option<Value>) -> Result<Value, ApiError> + Send + Sync>;
#[cfg(test)]
pub(crate) static FAKE_GH: Mutex<Vec<(PathBuf, FakeGh)>> = Mutex::new(Vec::new());
#[cfg(test)]
pub(crate) type PushLog = std::sync::Arc<Mutex<Vec<(String, String, String)>>>;
#[cfg(test)]
pub(crate) static FAKE_PUSH: Mutex<Vec<(PathBuf, PushLog)>> = Mutex::new(Vec::new());

pub(crate) async fn gh(app: &App, method: &str, path: &str, body: Option<Value>) -> Result<Value, ApiError> {
    #[cfg(test)]
    {
        let f = FAKE_GH.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(d, _)| d == &app.cfg.data_dir).map(|(_, f)| f.clone());
        if let Some(f) = f {
            return f(method, path, body);
        }
    }
    github::repo_api(app, method, path, body).await
}

/// The Builder's send of the work branch (see code_build.rs). Tests record it instead of pushing.
pub(crate) async fn send_work_commit(app: &App, repo: &str, branch: &str, commit: &str) -> Result<(), ApiError> {
    #[cfg(test)]
    {
        let l = FAKE_PUSH.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(d, _)| d == &app.cfg.data_dir).map(|(_, l)| l.clone());
        if let Some(l) = l {
            l.lock().unwrap_or_else(|e| e.into_inner()).push((repo.into(), branch.into(), commit.into()));
            return Ok(());
        }
    }
    github::push_work_branch(app, repo, branch, commit).await
}

pub(crate) fn repo_of_project(app: &App, id: &str) -> Result<String, ApiError> {
    repo_of(app, id).map(|(_, r)| r)
}

async fn push_commit(app: &App, repo: &str, branch: &str, commit: &str) -> Result<(), ApiError> {
    #[cfg(test)]
    {
        let l = FAKE_PUSH.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(d, _)| d == &app.cfg.data_dir).map(|(_, l)| l.clone());
        if let Some(l) = l {
            l.lock().unwrap_or_else(|e| e.into_inner()).push((repo.into(), branch.into(), commit.into()));
            return Ok(());
        }
    }
    github::push_repo_commit(app, repo, branch, commit).await
}

/// The project and its GitHub repo name (`owner/name`).
fn repo_of(app: &App, id: &str) -> Result<(code::Project, String), ApiError> {
    let p = code::project(app, id)?;
    if !github::valid_repo(&p.repo) {
        return Err(conflict("This project has no GitHub repository yet."));
    }
    let repo = p.repo.clone();
    Ok((p, repo))
}

fn pr_number(n: &str) -> Result<u64, ApiError> {
    n.parse::<u64>().ok().filter(|n| (1..10_000_000).contains(n)).ok_or_else(|| bad("That is not a pull request number."))
}

fn pr_row(v: &Value) -> Value {
    let state = if !v["merged_at"].is_null() || v["merged"] == true { "merged" } else { v["state"].as_str().unwrap_or("open") };
    json!({
        "number": v["number"], "title": clip(v["title"].as_str().unwrap_or(""), 300), "state": state, "draft": v["draft"] == true,
        "author": v["user"]["login"].as_str().unwrap_or(""), "branch": v["head"]["ref"].as_str().unwrap_or(""), "base": v["base"]["ref"].as_str().unwrap_or(""),
        "sha": v["head"]["sha"].as_str().unwrap_or(""),
        "created": v["created_at"], "updated": v["updated_at"], "url": v["html_url"], "comments": v["comments"].as_i64().unwrap_or(0) + v["review_comments"].as_i64().unwrap_or(0),
    })
}

async fn prs_list(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    rd.check(&app, &id)?;
    let (_, repo) = repo_of(&app, &id)?;
    let state = q.get("state").map(String::as_str).unwrap_or("open");
    if !["open", "closed", "all"].contains(&state) {
        return Err(bad("Choose open, closed or all."));
    }
    let v = gh(&app, "GET", &format!("/repos/{repo}/pulls?state={state}&per_page=50&sort=updated&direction=desc"), None).await?;
    let mut prs: Vec<Value> = v.as_array().map(|a| a.iter().map(pr_row).collect()).unwrap_or_default();
    let hide = rd.hide(&app, &id);
    if hide.on() {
        for row in prs.iter_mut() {
            row["title"] = json!(hide.text(row["title"].as_str().unwrap_or("")));
        }
    }
    // A preview link for the newest ones (each costs a few GitHub calls, so not for all 50).
    for (i, row) in prs.iter_mut().enumerate() {
        let sha = row["sha"].as_str().unwrap_or("").to_string();
        if i < PREVIEW_ROWS && row["state"] == "open" && !sha.is_empty() {
            row["preview"] = preview_json(preview_for(&app, &repo, &sha).await);
        }
    }
    Ok(Json(json!({ "prs": prs, "state": state })))
}

/// What the checks of one commit say.
struct Checks {
    state: &'static str,
    items: Vec<Value>,
    failing: Vec<String>,
    note: String,
}

/// `passing`, `failing`, `running`, `none` (no checks) or `unknown` (GitHub would not say).
async fn checks_for(app: &App, repo: &str, sha: &str) -> Checks {
    let r = gh(app, "GET", &format!("/repos/{repo}/commits/{sha}/check-runs?per_page=100"), None).await;
    let v = match r {
        Ok(v) => v,
        Err(_) => return Checks { state: "unknown", items: vec![], failing: vec![], note: "GitHub has not shared the checks for this one.".into() },
    };
    let runs = v["check_runs"].as_array().cloned().unwrap_or_default();
    if runs.is_empty() {
        return Checks { state: "none", items: vec![], failing: vec![], note: "No checks yet.".into() };
    }
    let (mut running, mut failing) = (false, Vec::new());
    let items: Vec<Value> = runs
        .iter()
        .map(|c| {
            let name = clip(c["name"].as_str().unwrap_or("check"), 120);
            let state = if c["status"].as_str() != Some("completed") {
                running = true;
                "running"
            } else if ["success", "neutral", "skipped"].contains(&c["conclusion"].as_str().unwrap_or("")) {
                "passing"
            } else {
                failing.push(name.clone());
                "failing"
            };
            json!({ "name": name, "state": state, "link": c["html_url"].as_str().unwrap_or("") })
        })
        .collect();
    let state = if !failing.is_empty() { "failing" } else if running { "running" } else { "passing" };
    Checks { state, items, failing, note: String::new() }
}

async fn prs_show(State(app): State<AppState>, rd: Reader, UrlPath((id, n)): UrlPath<(String, String)>) -> Res {
    rd.check(&app, &id)?;
    let n = pr_number(&n)?;
    let (_, repo) = repo_of(&app, &id)?;
    let pr = gh(&app, "GET", &format!("/repos/{repo}/pulls/{n}"), None).await?;
    let sha = pr["head"]["sha"].as_str().unwrap_or("").to_string();
    let files_raw = gh(&app, "GET", &format!("/repos/{repo}/pulls/{n}/files?per_page=100"), None).await.unwrap_or(Value::Null);
    let all_files = files_raw.as_array().cloned().unwrap_or_default();
    let hide = rd.hide(&app, &id);
    let files: Vec<Value> = all_files
        .iter()
        .take(FILES_MAX)
        .map(|f| json!({ "path": f["filename"], "status": f["status"], "added": f["additions"], "removed": f["deletions"], "patch": cut_patch(hide.text(f["patch"].as_str().unwrap_or(""))) }))
        .collect();
    let mut comments: Vec<Value> = Vec::new();
    for (path, kind) in [(format!("/repos/{repo}/issues/{n}/comments?per_page=50"), "comment"), (format!("/repos/{repo}/pulls/{n}/comments?per_page=50"), "review")] {
        if let Ok(v) = gh(&app, "GET", &path, None).await {
            for c in v.as_array().cloned().unwrap_or_default() {
                comments.push(json!({ "id": c["id"], "kind": kind, "author": c["user"]["login"].as_str().unwrap_or(""), "body": hide.text(&clip(c["body"].as_str().unwrap_or(""), 4000)), "created": c["created_at"], "path": c["path"] }));
            }
        }
    }
    comments.sort_by(|a, b| a["created"].as_str().cmp(&b["created"].as_str()));
    let checks = if sha.is_empty() { Checks { state: "none", items: vec![], failing: vec![], note: "No checks yet.".into() } } else { checks_for(&app, &repo, &sha).await };
    let mut row = pr_row(&pr);
    row["title"] = json!(hide.text(row["title"].as_str().unwrap_or("")));
    row["body"] = json!(hide.text(&clip(pr["body"].as_str().unwrap_or(""), 20_000)));
    row["mergeable"] = pr["mergeable"].clone();
    row["sha"] = json!(sha);
    row["files"] = json!(files);
    row["more_files"] = json!(all_files.len() > FILES_MAX);
    row["comments_list"] = json!(comments);
    row["checks"] = json!({ "state": checks.state, "items": checks.items, "note": checks.note });
    if !sha.is_empty() {
        row["preview"] = preview_json(preview_for(&app, &repo, &sha).await);
    }
    Ok(Json(row))
}

async fn prs_create(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller)?;
    let title = v["title"].as_str().unwrap_or("").trim().to_string();
    let body = v["body"].as_str().unwrap_or("").to_string();
    let (head, base) = (v["head"].as_str().unwrap_or("").trim().to_string(), v["base"].as_str().unwrap_or("").trim().to_string());
    if title.is_empty() || title.chars().count() > 256 || title.contains('\0') {
        return Err(bad("Give the pull request a title of 1 to 256 characters."));
    }
    if body.chars().count() > 60_000 || body.contains('\0') {
        return Err(bad("The description is too long."));
    }
    if !github::valid_branch(&head) || !github::valid_branch(&base) {
        return Err(bad("The two working copies need plain names."));
    }
    if head == base {
        return Err(bad("Pick two different working copies."));
    }
    let (p, repo) = repo_of(&app, &id)?;
    let pr = gh(&app, "POST", &format!("/repos/{repo}/pulls"), Some(json!({ "title": title, "body": body, "head": head, "base": base }))).await?;
    activity::log(&app, None, "control", &format!("Code: you opened a pull request in {}: {}.", p.name, clip(&title, 80)), None, None);
    Ok(Json(pr_row(&pr)))
}

async fn prs_comment(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, n)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    only_you(caller)?;
    let n = pr_number(&n)?;
    let body = v["body"].as_str().unwrap_or("").trim().to_string();
    if body.is_empty() || body.chars().count() > COMMENT_MAX || body.contains('\0') {
        return Err(bad("Write a comment of up to 20000 characters."));
    }
    let (_, repo) = repo_of(&app, &id)?;
    let c = gh(&app, "POST", &format!("/repos/{repo}/issues/{n}/comments"), Some(json!({ "body": body }))).await?;
    Ok(Json(json!({ "ok": true, "id": c["id"], "url": c["html_url"] })))
}

pub(crate) async fn prs_merge(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, n)): UrlPath<(String, String)>, Json(v): Json<Value>) -> Res {
    only_you(caller)?;
    let n = pr_number(&n)?;
    // The person must repeat the number: a tap on the wrong row cannot merge the wrong one.
    let said = v["confirm"].as_u64().or_else(|| v["confirm"].as_str().and_then(|s| s.trim().trim_start_matches('#').parse().ok()));
    if said != Some(n) {
        return Err(bad(format!("Confirm by repeating the number of the pull request: {n}.")));
    }
    let method = v["method"].as_str().unwrap_or("squash");
    if !["squash", "merge", "rebase"].contains(&method) {
        return Err(bad("Choose squash, merge or rebase."));
    }
    do_merge(&app, &id, n, method, v["override"] == true, v["head"].as_str().filter(|h| !h.is_empty())).await
}

/// Merges pull request `n` with the person's authority. The person's tap (or an approved card) is what calls this.
/// `pin` is the head commit the person saw on the card. When it is given and the pull request has moved on, nothing is merged.
pub(crate) const PROPOSAL_CHANGED: &str = "The proposal changed. Read it again.";

pub(crate) async fn do_merge(app: &App, id: &str, n: u64, method: &str, override_: bool, pin: Option<&str>) -> Res {
    let (app, id) = (app, id);
    let (p, repo) = repo_of(app, id)?;
    let pr = gh(app, "GET", &format!("/repos/{repo}/pulls/{n}"), None).await?;
    if let Some(seen) = pin {
        if pr["head"]["sha"].as_str() != Some(seen) {
            return Err(conflict(PROPOSAL_CHANGED));
        }
    }
    if pr["merged"] == true || !pr["merged_at"].is_null() {
        return Err(conflict("This pull request is already merged."));
    }
    if pr["state"].as_str() != Some("open") {
        return Err(conflict("This pull request is closed."));
    }
    if pr["draft"] == true {
        return Err(conflict("This pull request is still a draft."));
    }
    if pr["mergeable"] == false {
        return Err(conflict("GitHub says this cannot be merged yet: it clashes with the main line. Update the working copy first."));
    }
    let sha = pr["head"]["sha"].as_str().unwrap_or("").to_string();
    let mut stop: Vec<String> = Vec::new();
    if !p.confirmed {
        stop.push("Confirm your team first (tap Looks good).".into());
    }
    // The card that is being approved right now does not count as waiting (see code_tools.rs).
    let waiting = code::blocking_count(app, id).saturating_sub(code_tools::in_flight(app, id));
    if waiting > 0 {
        stop.push(if waiting == 1 { "1 change is waiting for your decision.".into() } else { format!("{waiting} changes are waiting for your decision.") });
    }
    if !sha.is_empty() {
        let c = checks_for(app, &repo, &sha).await;
        match c.state {
            "failing" => stop.push(format!("Checks are failing: {}.", c.failing.join(", "))),
            "running" => stop.push("Checks are still running.".into()),
            _ => {}
        }
    }
    if !stop.is_empty() && !override_ {
        return Err(conflict(format!("Not ready to merge. {}", stop.join(" "))));
    }
    let mut body = json!({ "merge_method": method });
    if !sha.is_empty() {
        // Only the commit that was looked at is merged: a push in between makes GitHub refuse.
        body["sha"] = json!(sha);
    }
    let r = gh(app, "PUT", &format!("/repos/{repo}/pulls/{n}/merge"), Some(body)).await?;
    activity::log(app, None, "control", &format!("Code: you merged pull request #{n} in {} ({method}){}.", p.name, if stop.is_empty() { "" } else { " after choosing to go ahead anyway" }), None, None);
    Ok(Json(json!({ "merged": r["merged"] != false, "sha": r["sha"], "message": r["message"], "overrode": !stop.is_empty() })))
}

async fn checks_get(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    rd.check(&app, &id)?;
    let (_, repo) = repo_of(&app, &id)?;
    let want = q.get("ref").map(String::as_str).filter(|s| !s.is_empty()).unwrap_or("HEAD");
    if !valid_ref(want) {
        return Err(bad("That name is not allowed."));
    }
    // HEAD means the working copy's own latest commit.
    let target = if want == "HEAD" {
        let c = ctx(&app, &id)?;
        resolve(&c.dir, "HEAD").await.ok_or_else(|| conflict("The working copy has no commits yet."))?
    } else {
        want.to_string()
    };
    let c = checks_for(&app, &repo, &target).await;
    Ok(Json(json!({ "ref": want, "state": c.state, "checks": c.items, "note": c.note })))
}

// ---------------------------------------------------------------- What a card's Approve would do (read fresh)

const COULD_NOT_READ: &str = "Could not read it. Check before you approve.";

/// `GET /vc/decisions/{did}/facts`: the facts behind a waiting card that does something for real, read from GitHub and
/// from git when the card is drawn, never from the Bot's own words. The person only. When GitHub or git cannot be read
/// the answer is `{ok:false, note}` (a plain sentence), so the screen says so and never shows a made-up number.
/// - merge: GitHub's own title, from and to branches, the number of files (GitHub's count) and the state of the checks.
/// - revert: the commit's own subject line and the number of files it changed (from git).
/// - rollback and deploy: the earlier deploy's place, branch and date, or the place a deploy would go to.
pub(crate) async fn decision_facts(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(did): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    only_you(caller)?;
    // The same card is read from GitHub at most once a minute, unless the person's own tap asks for it fresh (`?fresh=1`).
    let fresh = q.get("fresh").is_some_and(|v| v == "1" || v == "true");
    if !fresh {
        if let Some(v) = facts_cached(&app, &did) {
            return Ok(Json(v));
        }
    }
    let out = facts_read(&app, &did).await?;
    if out.0["ok"] == true {
        facts_keep(&app, &did, &out.0);
    } else {
        // A read that failed drops what was kept: the next draw reads again.
        FACTS_CACHE.lock().unwrap_or_else(|e| e.into_inner()).retain(|(d, x, _, _)| !(d == &app.cfg.data_dir && x == &did));
    }
    Ok(out)
}

const FACTS_TTL_SECS: u64 = 60;
static FACTS_CACHE: Mutex<Vec<(PathBuf, String, std::time::Instant, Value)>> = Mutex::new(Vec::new());
#[cfg(test)]
pub(crate) static FACTS_CACHE_ON: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn facts_ttl(app: &App) -> u64 {
    #[cfg(test)]
    {
        if !FACTS_CACHE_ON.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|d| d == &app.cfg.data_dir) {
            return 0;
        }
    }
    let _ = app;
    FACTS_TTL_SECS
}

fn facts_cached(app: &App, did: &str) -> Option<Value> {
    let ttl = facts_ttl(app);
    FACTS_CACHE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(d, x, at, _)| d == &app.cfg.data_dir && x == did && at.elapsed().as_secs() < ttl).map(|(_, _, _, v)| v.clone())
}

fn facts_keep(app: &App, did: &str, v: &Value) {
    let ttl = facts_ttl(app);
    if ttl == 0 {
        return;
    }
    let mut g = FACTS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    g.retain(|(d, x, at, _)| at.elapsed().as_secs() < ttl && !(d == &app.cfg.data_dir && x == did));
    g.push((app.cfg.data_dir.clone(), did.to_string(), std::time::Instant::now(), v.clone()));
}

async fn facts_read(app: &App, did: &str) -> Res {
    let d = code::decision(app, did)?;
    let id = d["project_id"].as_str().unwrap_or("").to_string();
    let (t, a) = (d["action"]["type"].as_str().unwrap_or(""), &d["action"]["args"]);
    let unread = || Json(json!({ "ok": false, "type": t, "note": COULD_NOT_READ }));
    match t {
        "merge" => {
            let Some(n) = a["n"].as_u64() else { return Ok(unread()) };
            let Ok((_, repo)) = repo_of(app, &id) else { return Ok(unread()) };
            let Ok(pr) = gh(app, "GET", &format!("/repos/{repo}/pulls/{n}"), None).await else { return Ok(unread()) };
            let state = if pr["merged"] == true || !pr["merged_at"].is_null() { "merged" } else { pr["state"].as_str().unwrap_or("open") };
            let sha = pr["head"]["sha"].as_str().unwrap_or("");
            let checks = if sha.is_empty() { Checks { state: "none", items: vec![], failing: vec![], note: "No checks yet.".into() } } else { checks_for(app, &repo, sha).await };
            Ok(Json(json!({
                "ok": true, "type": t, "number": n, "title": clip(pr["title"].as_str().unwrap_or(""), 300), "from": pr["head"]["ref"].as_str().unwrap_or(""), "to": pr["base"]["ref"].as_str().unwrap_or(""),
                "files": pr["changed_files"].as_u64(), "state": state, "head": if sha.is_empty() { Value::Null } else { json!(sha) }, "checks": { "state": checks.state, "failing": checks.failing, "note": checks.note },
            })))
        }
        "revert" => {
            let sha = a["sha"].as_str().unwrap_or("");
            if !valid_sha(sha) {
                return Ok(unread());
            }
            let Ok(c) = ctx(app, &id) else { return Ok(unread()) };
            let Some(full) = resolve(&c.dir, sha).await else { return Ok(unread()) };
            let Ok(subject) = git_text(&c.dir, &["show", "-s", "--format=%s", &full]).await else { return Ok(unread()) };
            let files = match git(&c.dir, &["show", "--format=", "--no-ext-diff", "--no-textconv", "--no-renames", "--first-parent", "--numstat", "-z", &full], 4_000_000, 60).await {
                Ok(o) => Some(parse_numstat(&o.text()).len()),
                Err(_) => None,
            };
            Ok(Json(json!({ "ok": true, "type": t, "short": &full[..7], "subject": clip(subject.trim(), 200), "files": files })))
        }
        "rollback" => {
            let hid = a["history_id"].as_str().unwrap_or("");
            let Some(h) = code_env::history(app, &id).into_iter().find(|h| h["id"] == hid) else { return Ok(unread()) };
            if h["target"] == "vercel" {
                // The real deployment, read from Vercel now: its address, whether it is built, and what it was made as.
                let Some(dep_id) = h["deployment"]["id"].as_str() else { return Ok(unread()) };
                let Ok(d) = super::code_ship::read_deployment(app, dep_id).await else { return Ok(unread()) };
                let live = code_env::history(app, &id).iter().any(|x| x["live"] == true && x["deployment"]["id"] == dep_id);
                let note = if live { "This one is already live on your main address." } else if d.state != "READY" { "It is not ready on Vercel yet, so it cannot be made live." } else { "Approve makes this the version on your main address." };
                return Ok(Json(json!({
                    "ok": true, "type": t, "target": "vercel", "created": h["created"], "status": h["status"],
                    "deployment": super::code_ship::dep_json(&d), "live": live, "note": note,
                })));
            }
            Ok(Json(json!({ "ok": true, "type": t, "target": h["target"], "branch": h["branch"], "created": h["created"], "status": h["status"] })))
        }
        "deploy" if a["target"] == "vercel" => Ok(Json(json!({ "ok": true, "type": t, "target": "vercel", "environment": "preview", "note": "Approve sends a preview to Vercel. It is not live on your main address." }))),
        "deploy" => Ok(Json(json!({ "ok": true, "type": t, "target": a["target"] }))),
        // A command a Bot asked to run: the exact command and keys as the server stored them, who asked, and the Bot's own words apart.
        "run" => Ok(Json(super::code_run::facts(app, &d))),
        _ => Ok(unread()),
    }
}

// ---------------------------------------------------------------- Go back (deploy history)

fn tree_branch(url: &str, repo: &str) -> Option<String> {
    let b = url.strip_prefix(&format!("https://github.com/{repo}/tree/"))?;
    (b.starts_with("vectocode/") && github::valid_branch(b)).then(|| b.to_string())
}

fn slug(s: &str) -> String {
    let t: String = s.to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let t = t.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-");
    t.chars().take(30).collect::<String>().trim_matches('-').to_string()
}

pub(crate) async fn rollback(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller)?;
    // Making an earlier Vercel deployment the live one is its own tap that names production (a plain GitHub branch needs nothing more).
    // The person's own tap goes the way this project's Deploy goes.
    let way = code_env::way_of(&app, &id);
    do_rollback_with(&app, &id, v["history_id"].as_str().unwrap_or("").trim(), v["confirm"].as_str() == Some("production"), &allow_keys_of(&v), way).await
}

/// Goes back to an earlier deploy. The main-line way: a new commit with that version's files on top of GitHub's main line, sent there
/// like a Deploy. The copy way: the same commit on a NEW branch the person merges. Never a rewrite, never a force.
/// A Bot's card is approved by the person's own tap and follows `code_land::card_lands_on_main()` like a deploy card.
pub(crate) async fn do_rollback(app: &App, id: &str, hid: &str) -> Res {
    let way = if super::code_land::card_lands_on_main() { code_env::way_of(app, id) } else { super::code_land::Way::Copy };
    // A Bot's card never puts a Vercel deployment live: that stays the person's own tap, with its own production confirm.
    do_rollback_with(app, id, hid, false, &[], way).await
}

/// The main-line way of going back: the commit is built on top of what GitHub's main line is NOW (read first), then it goes through the
/// same landing as a Deploy (key check, plain push, the copy follows, a landed row in the history). When GitHub's main line cannot be
/// read, or does not take it, nothing changes and one plain sentence says so.
async fn go_back_on_main(app: &App, id: &str, c: &Ctx, old: &str, msg: &str, hid: &str, allow: &[String]) -> Res {
    let stopped = || conflict(super::code_land::GO_BACK_STOPPED);
    let default = super::code_heal::default_name(&c.default);
    let remote = match super::code_heal::read_main(app, c, &default).await {
        Ok(Some(r)) => r,
        Ok(None) => return Err(stopped()),
        Err(e) => return Err(e),
    };
    let tree = format!("{old}^{{tree}}");
    let who = github::commit_identity(app).await;
    let commit = {
        let _one = copy_lock(&c.dir).await;
        git_text_as(&c.dir, &["commit-tree", &tree, "-p", &remote, "-m", msg], who.as_ref()).await.map_err(conflict)?
    };
    if commit.len() != 40 {
        return Err(conflict("The earlier version could not be prepared."));
    }
    let landed = match super::code_land::hits_for(app, id, c, &commit, allow).await {
        Ok(hits) => super::code_land::land_commit(app, c, &default, commit, hits, false).await,
        Err(s) => Err(s),
    };
    match landed {
        Ok(l) => {
            log_sent_anyway(app, &c.p.name, &l.hits);
            let url = format!("https://github.com/{}/commit/{}", c.p.repo, l.sha);
            let new_id = code_env::record_deploy(app, id, "github", "done", &url, "").unwrap_or_default();
            let _ = db(app, |q| q.execute("INSERT INTO hood_rollbacks (id, project_id, from_history, new_history, branch, created) VALUES (?, ?, ?, ?, ?, ?)", params![hex(6), id, hid, new_id, default, crate::db::now()]));
            activity::log(app, None, "control", &format!("Code: you went back to an earlier version of {} on GitHub's main line.", c.p.name), None, None);
            Ok(Json(json!({ "ok": true, "id": new_id, "way": "main", "landed": true, "url": url, "note": "The earlier version is now on GitHub's main line, on top of everything that was there." })))
        }
        // A question for the Deploy screen (bring it in, send a copy) means nothing here: one plain sentence, nothing changed.
        Err(s) if s.question => Err(stopped()),
        Err(s) => Err(s.error),
    }
}

pub(crate) async fn do_rollback_with(app: &App, id: &str, hid: &str, confirmed_production: bool, allow: &[String], way: super::code_land::Way) -> Res {
    let (app, id, hid) = (app, id, hid.to_string());
    if hid.is_empty() || hid.len() > 64 {
        return Err(bad("Pick the version to go back to."));
    }
    let p = code::project(app, id)?;
    let row = code_env::history(app, id).into_iter().find(|h| h["id"] == hid.as_str()).ok_or_else(|| not_found("Version"))?;
    let target = row["target"].as_str().unwrap_or("").to_string();
    if target == "practice" {
        return Err(conflict("This was a practice run. There is nothing to go back to."));
    }
    if target == "vercel" {
        return vercel_go_back(app, id, &p.name, &hid, &row, confirmed_production).await;
    }
    if target != "github" {
        let name = match target.as_str() {
            "vercel" => "Vercel",
            "railway" => "Railway",
            "render" => "Render",
            _ => "That place",
        };
        return Err(conflict(format!("Going back on {name} is not connected yet. Connect it first in Apps, or promote the earlier version on {name} yourself.")));
    }
    if row["status"] != "done" {
        return Err(conflict("Only a version that went out can be gone back to."));
    }
    let busy = code_env::history(app, id).iter().any(|h| h["status"] == "working" && h["created"].as_i64().unwrap_or(0) > crate::db::now() - 15 * 60_000);
    if busy {
        return Err(conflict("A deploy is already running for this project."));
    }
    if !github::valid_repo(&p.repo) {
        return Err(conflict("This project has no GitHub repository yet."));
    }
    let url = row["url"].as_str().unwrap_or("");
    let c = ctx(app, id)?;
    // A deploy that went to its own branch is that branch's tip; one that went straight to the main line is the commit it landed (still in the copy).
    let old = if let Some(sha) = super::code_land::landed_commit(url, &p.repo) {
        resolve(&c.dir, &sha).await
    } else {
        let old_branch = tree_branch(url, &p.repo).ok_or_else(|| conflict("This version has no working copy to go back to."))?;
        resolve(&c.dir, &format!("refs/heads/{old_branch}")).await
    }
    .ok_or_else(|| conflict("That version is no longer in the working copy."))?;
    // A new commit with that version's files on top of where the work is now: nothing is rewritten or forced.
    let msg = format!("Go back to the version of {}", row["created"].as_i64().and_then(|ms| chrono::DateTime::from_timestamp_millis(ms)).map(|d| d.format("%Y-%m-%d %H:%M").to_string()).unwrap_or_else(|| "earlier".into()));
    if way == super::code_land::Way::Main {
        return go_back_on_main(app, id, &c, &old, &msg, &hid, allow).await;
    }
    let tree = format!("{old}^{{tree}}");
    // Held only while the commit is made: the push below takes the same lock itself for the branch it moves.
    let who = github::commit_identity(app).await;
    let commit = {
        let _one = copy_lock(&c.dir).await;
        git_text_as(&c.dir, &["commit-tree", &tree, "-p", "HEAD", "-m", &msg], who.as_ref()).await.map_err(conflict)?
    };
    if commit.len() != 40 {
        return Err(conflict("The earlier version could not be prepared."));
    }
    let now = crate::db::now();
    let stamp = chrono::DateTime::from_timestamp_millis(now).unwrap_or_default().format("%Y%m%d-%H%M%S");
    let branch = format!("vectocode/go-back-{}-{stamp}", Some(slug(&p.name)).filter(|s| !s.is_empty()).unwrap_or_else(|| "project".into()));
    if !github::valid_branch(&branch) || branch == c.default {
        return Err(conflict("That name is not allowed."));
    }
    let checked = refuse_keys_in_unpushed(app, id, &c.dir, &commit, allow).await;
    let pushed = match checked {
        Ok(hits) => push_commit(app, &p.repo, &branch, &commit).await.map(|_| hits),
        Err(e) => Err(e),
    };
    match pushed {
        Ok(hits) => {
            record_sent(&c.dir, &branch, &commit).await;
            log_sent_anyway(app, &p.name, &hits);
            let url = format!("https://github.com/{}/tree/{branch}", p.repo);
            let new_id = code_env::record_deploy(app, id, "github", "done", &url, "").unwrap_or_default();
            let _ = db(app, |c| c.execute("INSERT INTO hood_rollbacks (id, project_id, from_history, new_history, branch, created) VALUES (?, ?, ?, ?, ?, ?)", params![hex(6), id, hid, new_id, branch, now]));
            activity::log(app, None, "control", &format!("Code: you went back to an earlier version of {} (new branch {branch}).", p.name), None, None);
            Ok(Json(json!({ "ok": true, "id": new_id, "branch": branch, "url": url, "note": format!("The earlier version is on a new branch, {branch}. You merge it yourself.") })))
        }
        Err(e) => {
            let _ = code_env::record_deploy(app, id, "github", "failed", "", &clip(crate::error_text(&e), 300));
            Err(e)
        }
    }
}

/// Goes back on Vercel by promoting an earlier deployment to the project's main address. Asks Vercel first, so the
/// answer carries Vercel's own facts. Nothing is rebuilt and nothing is deleted.
async fn vercel_go_back(app: &App, id: &str, name: &str, hid: &str, row: &Value, confirmed: bool) -> Res {
    if !app.plugins.connected_like("vercel") {
        return Err(conflict("Vercel is not connected. Connect it first in Apps, or promote the earlier version on Vercel yourself."));
    }
    if !confirmed {
        return Err(bad("Making it live on your main address needs its own tap. Confirm production once more."));
    }
    if row["status"] != "done" {
        return Err(conflict("Only a version that went out can be made live."));
    }
    let v = code_env::vercel_get(app, id, hid).ok_or_else(|| conflict("This version has no Vercel details to go back to."))?;
    let busy = code_env::history(app, id).iter().any(|h| h["status"] == "working" && h["created"].as_i64().unwrap_or(0) > crate::db::now() - 15 * 60_000);
    if busy {
        return Err(conflict("A deploy is already running for this project."));
    }
    let dep = &v["deployment"];
    let dep_id = dep["id"].as_str().unwrap_or("");
    // Vercel's word now, not what we saved: it must be built, and it must be what we think it is.
    let now_dep = super::code_ship::read_deployment(app, dep_id).await?;
    code_env::vercel_update(app, hid, &now_dep.state, &now_dep.url);
    if now_dep.state != "READY" {
        return Err(conflict(format!("That version is not ready on Vercel yet ({}). Wait until it is ready, then try again.", super::code_ship::state_words(&now_dep.state).to_lowercase())));
    }
    if code_env::history(app, id).iter().any(|h| h["live"] == true && h["deployment"]["id"] == dep_id) {
        return Err(conflict("That version is already live on your main address."));
    }
    let vproject = dep["vercel_project"].as_str().unwrap_or("");
    let vproject = if vproject.is_empty() { now_dep.project_id.as_str() } else { vproject };
    let mut promoted = now_dep.clone();
    promoted.kind = "production".into();
    let did = code_env::record_deploy(app, id, "vercel", "working", "", "").unwrap_or_default();
    match super::code_ship::promote(app, vproject, dep_id).await {
        Ok(()) => {
            code_env::finish_deploy(app, &did, "done", &promoted.url, "");
            code_env::vercel_save(app, id, &did, &promoted, vproject, true, hid);
            activity::log(app, None, "control", &format!("Code: you made an earlier Vercel version of {name} live on its main address."), None, None);
            Ok(Json(json!({
                "ok": true, "id": did, "target": "vercel", "url": promoted.url, "live": true, "deployment": super::code_ship::dep_json(&promoted),
                "note": format!("Done. {} is now live on your main address. To go back again, pick the version you want in Earlier deploys.", promoted.url),
            })))
        }
        Err(e) => {
            code_env::finish_deploy(app, &did, "failed", "", &clip(&e.1, 300));
            Err(e)
        }
    }
}

// ---------------------------------------------------------------- Preview link of a pull request

const PREVIEW_ROWS: usize = 8;

/// A page address a person may be sent to: https, no spaces, no controls.
pub(crate) fn safe_https(u: &str) -> Option<String> {
    let u = u.trim();
    (u.starts_with("https://") && u.len() <= 500 && u.len() > 12 && !u.chars().any(|c| c.is_control() || c.is_whitespace())).then(|| u.to_string())
}

fn preview_json(p: Option<(String, &'static str)>) -> Value {
    match p {
        Some((url, source)) => json!({ "url": url, "source": source, "note": "" }),
        None => json!({ "url": null, "source": null, "note": "No preview yet." }),
    }
}

/// The preview of a commit, as the hosting service reported it to GitHub: a deployment status on the commit
/// (Vercel and Netlify post these), else a passing check named like a preview. GitHub is only read.
pub(crate) async fn preview_for(app: &App, repo: &str, sha: &str) -> Option<(String, &'static str)> {
    if !valid_sha(sha) {
        return None;
    }
    if let Ok(deps) = gh(app, "GET", &format!("/repos/{repo}/deployments?sha={sha}&per_page=10"), None).await {
        for d in deps.as_array().cloned().unwrap_or_default().iter().take(5) {
            let Some(did) = d["id"].as_u64() else { continue };
            let Ok(sts) = gh(app, "GET", &format!("/repos/{repo}/deployments/{did}/statuses?per_page=5"), None).await else { continue };
            // Newest first: the latest word on that deployment decides.
            if let Some(latest) = sts.as_array().and_then(|a| a.first()) {
                if latest["state"] == "success" {
                    if let Some(u) = latest["environment_url"].as_str().and_then(safe_https).or_else(|| latest["target_url"].as_str().and_then(safe_https)) {
                        return Some((u, "deployment"));
                    }
                }
            }
        }
    }
    if let Ok(v) = gh(app, "GET", &format!("/repos/{repo}/commits/{sha}/check-runs?per_page=100"), None).await {
        for r in v["check_runs"].as_array().cloned().unwrap_or_default() {
            let name = r["name"].as_str().unwrap_or("").to_ascii_lowercase();
            if r["conclusion"] == "success" && ["preview", "vercel", "netlify", "deploy"].iter().any(|k| name.contains(k)) {
                if let Some(u) = r["details_url"].as_str().and_then(safe_https).filter(|u| !u.starts_with("https://github.com/")) {
                    return Some((u, "check"));
                }
            }
        }
    }
    None
}

async fn deploy_history(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    code::project(&app, &id)?;
    let secrets = project_secrets(&app, &id);
    let rows: Vec<Value> = code_env::history(&app, &id)
        .into_iter()
        .map(|mut h| {
            h["error"] = json!(redact(h["error"].as_str().unwrap_or(""), &secrets));
            h
        })
        .collect();
    Ok(Json(json!({ "history": rows })))
}

// ---------------------------------------------------------------- Code search

const SEARCH_HITS: usize = 200;
const SEARCH_LINE: usize = 200;

/// What `git grep` printed (`path NUL line NUL text NL`), without the files that may hold keys, capped.
fn parse_hits(raw: &str, secrets: &[String]) -> (Vec<Value>, bool) {
    let mut hits = Vec::new();
    let mut more = false;
    for rec in raw.split('\n').filter(|r| !r.is_empty()) {
        let mut f = rec.splitn(3, '\0');
        let (Some(path), Some(line), Some(text)) = (f.next(), f.next(), f.next()) else { continue };
        let parts: Vec<String> = path.split('/').map(str::to_string).collect();
        if parts.iter().any(|c| c.eq_ignore_ascii_case(".git")) || protected(&parts) {
            continue;
        }
        if hits.len() >= SEARCH_HITS {
            more = true;
            break;
        }
        hits.push(json!({ "path": path, "line": line.parse::<u64>().unwrap_or(0), "text": clip(&redact(text.trim_end_matches('\r'), secrets), SEARCH_LINE) }));
    }
    (hits, more)
}

pub(crate) async fn search(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    rd.check(&app, &id)?;
    let term = q.get("q").map(|s| s.trim()).unwrap_or("");
    if term.is_empty() || term.chars().count() > 200 || term.chars().any(char::is_control) {
        return Err(bad("Type something to look for (up to 200 characters)."));
    }
    let c = ctx(&app, &id)?;
    // Words in a list, never a shell. `-F` takes the text as it is (no pattern tricks), `-e` keeps it from being read as an option.
    let out = git(&c.dir, &["grep", "-n", "-I", "-i", "-F", "-z", "--no-color", "--max-count=50", "-e", term, "--"], 4_000_000, 30).await;
    let raw = match out {
        Ok(o) => o.text(),
        // git grep says "nothing found" with exit 1: that is an answer, not an error.
        Err(e) if e.trim().is_empty() || e.contains("exit 1") => String::new(),
        Err(e) => return Err(conflict(e)),
    };
    // A Bot gets the same list as every other Bot read (a key that spans lines is hidden line by line); the owner's search is unchanged.
    let secrets = if rd.caller == Caller::Bot { bot_hidden_values(&app, &id) } else { project_secrets(&app, &id) };
    let (hits, more) = parse_hits(&raw, &secrets);
    Ok(Json(json!({ "q": term, "hits": hits, "truncated": more, "note": if hits.is_empty() { "Nothing found." } else { "" } })))
}

// ---------------------------------------------------------------- Preview links

fn core_read(app: &App) -> Option<Connection> {
    let path = app.cfg.data_dir.join("vectocode.sqlite");
    if !path.exists() {
        return None;
    }
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let _ = c.busy_timeout(Duration::from_secs(5));
    Some(c)
}

async fn previews(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>) -> Res {
    rd.check(&app, &id)?;
    let p = code::project(&app, &id)?;
    let mut list: Vec<Value> = Vec::new();
    // A page the repo copy can show itself (read only; code.rs serves it).
    if let Some((dir, _)) = code::copy_for(&app, &p) {
        if ["dist", "docs", "public", ""].iter().any(|d| dir.join(d).join("index.html").is_file()) {
            list.push(json!({ "kind": "static", "title": "This working copy", "url": format!("/api/vc/projects/{id}/preview/files/index.html"), "created": null }));
        }
    }
    if let Some(c) = core_read(&app) {
        if let Ok(mut st) = c.prepare("SELECT title, preview_url, created FROM vc_decisions WHERE project_id = ? AND preview_url != '' ORDER BY created DESC LIMIT 20") {
            let rows = st.query_map([&id], |r| Ok(json!({ "kind": "decision", "title": clip(&r.get::<_, String>(0)?, 120), "url": r.get::<_, String>(1)?, "created": r.get::<_, i64>(2)? }))).map(|r| r.flatten().collect::<Vec<_>>()).unwrap_or_default();
            list.extend(rows);
        }
    }
    for h in code_env::history(&app, &id) {
        if h["status"] == "done" && h["url"].as_str().is_some_and(|u| !u.is_empty()) {
            list.push(json!({ "kind": "deploy", "title": format!("Sent to {}", h["target"].as_str().unwrap_or("")), "url": h["url"], "created": h["created"] }));
        }
    }
    Ok(Json(json!({ "previews": list })))
}

// ---------------------------------------------------------------- Logs

async fn logs_get(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    rd.check(&app, &id)?;
    let p = code::project(&app, &id)?;
    let kind = q.get("kind").map(String::as_str).unwrap_or("run");
    if !["build", "run"].contains(&kind) {
        return Err(bad("Choose build or run."));
    }
    let limit = q.get("limit").and_then(|s| s.parse::<usize>().ok()).unwrap_or(200).clamp(1, 500);
    let secrets = project_secrets(&app, &id);
    let mut rows: Vec<(i64, String, &'static str)> = Vec::new();
    let mut note = String::new();
    if kind == "build" {
        for h in code_env::history(&app, &id) {
            let failed = h["status"] == "failed";
            let text = format!(
                "Deploy to {}: {}{}{}",
                h["target"].as_str().unwrap_or("?"),
                h["status"].as_str().unwrap_or("?"),
                h["url"].as_str().filter(|u| !u.is_empty()).map(|u| format!(" · {u}")).unwrap_or_default(),
                h["error"].as_str().filter(|u| !u.is_empty()).map(|u| format!(" · {u}")).unwrap_or_default()
            );
            rows.push((h["created"].as_i64().unwrap_or(0), text, if failed { "error" } else { "info" }));
        }
        let back = db_read(&app, |c| {
            let mut st = c.prepare("SELECT created, branch FROM hood_rollbacks WHERE project_id = ?")?;
            st.query_map([&id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))).map(|r| r.flatten().collect::<Vec<_>>())
        })
        .unwrap_or_default();
        rows.extend(back.into_iter().map(|(at, b)| (at, format!("Went back to an earlier version on branch {b}"), "info")));
    } else if p.group_id.is_empty() {
        note = "This project has no team chat yet, so there are no runs to show.".into();
    } else {
        let bots = groups::vc_members(&app, &p.group_id);
        if !bots.is_empty() {
            let marks = vec!["?"; bots.len()].join(",");
            let sql = format!("SELECT bot_id, kind, text, at FROM activity WHERE bot_id IN ({marks}) AND kind IN ('task_started','task_done','task_failed','task_stopped','file','blocked','approval_asked','approved','denied','handoff','delegated') AND at >= ? ORDER BY id DESC LIMIT {limit}");
            let mut ps: Vec<rusqlite::types::Value> = bots.iter().map(|b| rusqlite::types::Value::Text(b.clone())).collect();
            ps.push(rusqlite::types::Value::Integer(p.created));
            let found: Vec<(String, String, String, i64)> = app.db.read(|c| {
                let Ok(mut st) = c.prepare(&sql) else { return vec![] };
                st.query_map(rusqlite::params_from_iter(ps.iter()), |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))).map(|r| r.flatten().collect()).unwrap_or_default()
            });
            for (bot, k, text, at) in found {
                let name = app.db.bot(&bot).map(|b| b.name).unwrap_or_else(|| "Removed Bot".into());
                rows.push((at, format!("{name}: {text}"), if k == "task_failed" || k == "blocked" || k == "denied" { "error" } else { "info" }));
            }
        }
    }
    rows.sort_by_key(|r| r.0);
    let skip = rows.len().saturating_sub(limit);
    let lines: Vec<Value> = rows.into_iter().skip(skip).map(|(at, t, lvl)| json!({ "at": at, "level": lvl, "text": redact(&clip(&t, 600), &secrets) })).collect();
    let text = lines.iter().map(|l| format!("{} {}", l["at"], l["text"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
    Ok(Json(json!({ "kind": kind, "lines": lines, "text": text, "note": note })))
}

// ---------------------------------------------------------------- Files

/// A path from the client as plain parts: no `..`, no `.git`, nothing absolute. Never used as a path as it is.
pub(crate) fn clean_rel(p: &str) -> Result<Vec<String>, ApiError> {
    let refuse = |m: &str| bad(m.to_string());
    if p.len() > 1000 || p.contains('\0') || p.contains('\\') || p.starts_with('/') {
        return Err(refuse("That path is not allowed."));
    }
    let mut parts = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => return Err(refuse("That path is not allowed.")),
            c if c.len() > 255 => return Err(refuse("That path is not allowed.")),
            c if c.eq_ignore_ascii_case(".git") => return Err(refuse("The .git folder is not opened here.")),
            c => parts.push(c.to_string()),
        }
    }
    Ok(parts)
}

/// Files that usually hold keys or passwords.
pub(crate) fn secret_looking(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    if [".example", ".sample", ".template", ".dist", ".defaults"].iter().any(|s| n.ends_with(s)) {
        return false;
    }
    n == ".env"
        || n.starts_with(".env.")
        || n.ends_with(".env")
        || [".envrc", ".netrc", ".npmrc", ".pypirc", ".pgpass", ".htpasswd", ".git-credentials", ".dockercfg", "credentials", "credentials.json", "secrets.json", "secrets.yml", "secrets.yaml", "secrets.toml"].contains(&n.as_str())
        || ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"].iter().any(|k| n.starts_with(k))
        || [".pem", ".key", ".p12", ".pfx", ".jks", ".keystore"].iter().any(|s| n.ends_with(s))
        || (n.starts_with("service-account") && n.ends_with(".json"))
}

pub(crate) fn protected(parts: &[String]) -> bool {
    parts.iter().any(|c| [".ssh", ".aws", ".gnupg"].contains(&c.to_ascii_lowercase().as_str())) || parts.last().is_some_and(|l| secret_looking(l))
}

pub(crate) const PROTECTED_MSG: &str = "This file may hold keys or passwords, so it is not opened here.";

/// CI settings: files that make a machine run code on a push. A Bot never writes or saves them (a change there would
/// run with the repo's own rights, and the person's own merge is what would start it).
pub(crate) fn ci_config(parts: &[String]) -> bool {
    let low: Vec<String> = parts.iter().map(|c| c.to_ascii_lowercase()).collect();
    let at = |i: usize| low.get(i).map(String::as_str).unwrap_or("");
    if at(0) == ".github" && matches!(at(1), "workflows" | "actions") {
        return true;
    }
    // The same folders deeper down (a nested package) and the other CI systems that run on push.
    if low.windows(2).any(|w| w[0] == ".github" && matches!(w[1].as_str(), "workflows" | "actions")) {
        return true;
    }
    if low.iter().any(|c| matches!(c.as_str(), ".circleci" | ".buildkite" | ".gitlab" | ".drone" | ".woodpecker")) {
        return true;
    }
    matches!(at(low.len().saturating_sub(1)), ".gitlab-ci.yml" | ".gitlab-ci.yaml" | ".travis.yml" | "azure-pipelines.yml" | "bitbucket-pipelines.yml" | ".drone.yml" | ".woodpecker.yml" | "jenkinsfile" | "cloudbuild.yaml" | "cloudbuild.yml" | "appveyor.yml" | ".appveyor.yml")
}

/// What a Bot may not write or save: everything `protected` covers, and CI settings.
pub(crate) fn protected_bot(parts: &[String]) -> bool {
    protected(parts) || ci_config(parts)
}

pub(crate) const CI_MSG: &str = "This file sets up the checks that run when work is pushed, so a Bot does not change it. Ask the person to change it in the Files tab.";

/// Walks `parts` under `root`, refusing any link on the way. `want` is what the last part may be.
pub(crate) fn walk(root: &Path, parts: &[String], last: Last) -> Result<PathBuf, ApiError> {
    let mut cur = root.to_path_buf();
    for (i, part) in parts.iter().enumerate() {
        cur.push(part);
        let is_last = i + 1 == parts.len();
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() => return Err(bad("Links are not followed here.")),
            Ok(m) if is_last => match last {
                Last::Dir if !m.is_dir() => return Err(bad("That is not a folder.")),
                Last::File if !m.is_file() => return Err(bad("That is not a file.")),
                _ => {}
            },
            Ok(m) if !m.is_dir() => return Err(bad("That path goes through a file.")),
            Ok(_) => {}
            Err(_) if is_last && matches!(last, Last::Maybe) => {}
            Err(_) if matches!(last, Last::Maybe) => {}
            Err(_) => return Err(not_found("File")),
        }
    }
    Ok(cur)
}

#[derive(Clone, Copy)]
pub(crate) enum Last {
    Dir,
    File,
    /// May not exist yet (a new file); every folder that does exist is checked.
    Maybe,
}

pub(crate) fn sha_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

async fn files_tree(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    rd.check(&app, &id)?;
    let parts = clean_rel(q.get("path").map(String::as_str).unwrap_or(""))?;
    if parts.is_empty() && blank(&app, &id) {
        return Ok(Json(json!({ "path": "", "entries": [], "truncated": false })));
    }
    let c = ctx(&app, &id)?;
    let dir = walk(&c.dir, &parts, Last::Dir)?;
    let rd = std::fs::read_dir(&dir).map_err(|_| conflict("That folder could not be read."))?;
    let mut entries: Vec<Value> = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.eq_ignore_ascii_case(".git") {
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
        let kind = if m.file_type().is_symlink() { "link" } else if m.is_dir() { "dir" } else { "file" };
        let mut full = parts.clone();
        full.push(name.clone());
        entries.push(json!({ "name": name, "kind": kind, "size": if kind == "file" { json!(m.len()) } else { Value::Null }, "protected": protected(&full) }));
    }
    entries.sort_by(|a, b| (a["kind"] != "dir", a["name"].as_str().map(str::to_lowercase)).cmp(&(b["kind"] != "dir", b["name"].as_str().map(str::to_lowercase))));
    let truncated = entries.len() > TREE_MAX;
    entries.truncate(TREE_MAX);
    Ok(Json(json!({ "path": parts.join("/"), "entries": entries, "truncated": truncated })))
}

pub(crate) async fn files_read(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>, Query(q): Query<HashMap<String, String>>) -> Res {
    rd.check(&app, &id)?;
    let parts = clean_rel(q.get("path").map(String::as_str).unwrap_or(""))?;
    if parts.is_empty() {
        return Err(bad("Pick a file."));
    }
    if protected(&parts) {
        return Err(ApiError(StatusCode::FORBIDDEN, PROTECTED_MSG.into()));
    }
    let c = ctx(&app, &id)?;
    let file = walk(&c.dir, &parts, Last::File)?;
    let size = std::fs::symlink_metadata(&file).map(|m| m.len()).unwrap_or(0);
    let path = parts.join("/");
    if size > READ_MAX {
        return Ok(Json(json!({ "path": path, "size": size, "text": null, "binary": false, "too_big": true, "note": "This file is bigger than 512 KB, so it is not shown here." })));
    }
    let bytes = std::fs::read(&file).map_err(|_| conflict("That file could not be read."))?;
    match String::from_utf8(bytes.clone()) {
        Ok(text) if !text.contains('\0') => {
            // A Bot reads the file with every key value hidden (a command it was allowed to run may have written one into it).
            let hide = rd.hide(&app, &id);
            let shown = hide.text(&text);
            let mut out = json!({ "path": path, "size": size, "text": shown, "sha": sha_of(&bytes), "binary": false });
            if hide.on() && shown != text {
                out["redacted"] = json!(true);
            }
            Ok(Json(out))
        }
        _ => Ok(Json(json!({ "path": path, "size": size, "text": null, "binary": true, "note": "This is not a text file, so it is not shown here." }))),
    }
}

pub(crate) async fn files_write(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller)?;
    let parts = clean_rel(v["path"].as_str().unwrap_or(""))?;
    if parts.is_empty() {
        return Err(bad("Pick a file."));
    }
    if protected(&parts) {
        return Err(ApiError(StatusCode::FORBIDDEN, PROTECTED_MSG.into()));
    }
    let text = v["text"].as_str().ok_or_else(|| bad("Send the text of the file."))?;
    if text.len() as u64 > READ_MAX || text.contains('\0') {
        return Err(bad("The text is too long (512 KB at most) or not plain text."));
    }
    let base = v["base_sha"].as_str().unwrap_or("");
    let c = ctx_make(&app, &id).await?;
    let _one = copy_lock(&c.dir).await;
    let file = walk(&c.dir, &parts, Last::Maybe)?;
    match std::fs::symlink_metadata(&file) {
        Ok(m) if m.is_file() => {
            if m.len() > READ_MAX {
                return Err(conflict("This file is bigger than 512 KB, so it is not edited here."));
            }
            let cur = std::fs::read(&file).map_err(|_| conflict("That file could not be read."))?;
            if base.is_empty() || sha_of(&cur) != base {
                return Err(conflict("This file changed. Reload it."));
            }
        }
        Ok(_) => return Err(bad("That is not a file.")),
        Err(_) => {
            // A new file: the person did not read one, so there is nothing that could have changed.
            if !base.is_empty() {
                return Err(conflict("This file changed. Reload it."));
            }
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).map_err(|_| conflict("The folder could not be made."))?;
            }
        }
    }
    // Written beside the file and moved over it, so a reader never sees half a file.
    let tmp = file.with_file_name(format!(".vc-{}.tmp", hex(4)));
    let old_mode = std::fs::metadata(&file).ok().map(|m| m.permissions());
    std::fs::write(&tmp, text.as_bytes()).map_err(|_| conflict("That file could not be saved."))?;
    if let Some(mode) = old_mode {
        let _ = std::fs::set_permissions(&tmp, mode);
    }
    if std::fs::rename(&tmp, &file).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err(conflict("That file could not be saved."));
    }
    activity::log(&app, None, "control", &format!("Code: you edited {} in {}.", clip(&parts.join("/"), 120), c.p.name), None, None);
    Ok(Json(json!({ "ok": true, "path": parts.join("/"), "sha": sha_of(text.as_bytes()), "size": text.len() })))
}

// ---------------------------------------------------------------- Terminal (one command at a time)

static RUNNING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// One command at a time per project; the slot is given back when this is dropped.
struct Slot(String);

impl Slot {
    fn take(app: &App, id: &str) -> Option<Slot> {
        let key = format!("{}|{id}", app.cfg.data_dir.display());
        let mut g = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        g.get_or_insert_with(HashSet::new).insert(key.clone()).then(|| Slot(key))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Some(s) = RUNNING.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            s.remove(&self.0);
        }
    }
}

/// The fixed part of a command's environment. Nothing of the server's own environment (no VAULT, AUTH or TOKEN of the
/// server) is passed on.
fn base_env(home: &Path) -> Vec<(String, String)> {
    vec![
        ("PATH".into(), std::env::var("PATH").unwrap_or_else(|_| "/usr/local/bin:/usr/bin:/bin".into())),
        ("HOME".into(), home.to_string_lossy().to_string()),
        ("LANG".into(), "C.UTF-8".into()),
        ("TERM".into(), "dumb".into()),
        ("CI".into(), "true".into()),
        ("GIT_TERMINAL_PROMPT".into(), "0".into()),
    ]
}

/// The environment of the person's own command: the fixed list, then the project's own variables and secrets.
pub(crate) fn terminal_env(app: &App, id: &str, home: &Path) -> Vec<(String, String)> {
    let base = base_env(home);
    let fixed: HashSet<&str> = base.iter().map(|(k, _)| k.as_str()).collect();
    let mut extra: Vec<(String, String)> = Vec::new();
    let s = code_env::saved_settings(app, id);
    for v in s["environment"]["vars"].as_array().cloned().unwrap_or_default() {
        if let (Some(n), Some(val)) = (v["name"].as_str(), v["value"].as_str()) {
            if code_env::valid_var_name(n) && !fixed.contains(n) && !val.contains('\0') && code_env::scope_wants(v["scope"].as_str().unwrap_or("both"), "preview") {
                extra.push((n.to_string(), val.to_string()));
            }
        }
    }
    for (n, scope) in code_env::secret_scopes(app, id) {
        if code_env::valid_var_name(&n) && !fixed.contains(n.as_str()) && code_env::scope_wants(&scope, "preview") {
            if let Some(val) = code_env::secret_for_run(app, id, &n).filter(|v| !v.contains('\0')) {
                extra.push((n, val));
            }
        }
    }
    let mut all = base;
    all.extend(extra);
    all
}

/// The environment of a command the team asked for: the fixed list and ONLY the keys the person allowed for it (and only
/// those that are used in preview or both). No project variables, no other key. No names means no keys.
pub(crate) fn team_env(app: &App, id: &str, home: &Path, names: &[String]) -> Vec<(String, String)> {
    let mut all = base_env(home);
    let scopes = code_env::secret_scopes(app, id);
    for n in names {
        let fixed = all.iter().any(|(k, _)| k == n);
        if !fixed && code_env::valid_var_name(n) && scopes.iter().any(|(k, sc)| k == n && code_env::scope_wants(sc, "preview")) {
            if let Some(val) = code_env::secret_for_run(app, id, n).filter(|v| !v.contains('\0')) {
                all.push((n.clone(), val));
            }
        }
    }
    all
}

#[cfg(test)]
pub(crate) static TEST_SECS: Mutex<Vec<(PathBuf, u64)>> = Mutex::new(Vec::new());

/// How long a command may run. (A test can shorten it for its own data folder.)
fn term_secs(app: &App, default: u64) -> u64 {
    #[cfg(test)]
    {
        if let Some((_, s)) = TEST_SECS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(d, _)| d == &app.cfg.data_dir) {
            return *s;
        }
    }
    let _ = app;
    default
}

pub(crate) async fn terminal_run(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    only_you(caller)?;
    let line = v["cmd"].as_str().unwrap_or("").trim().to_string();
    if line.is_empty() || line.len() > 4000 || line.contains('\0') {
        return Err(bad("Type one command (up to 4000 characters)."));
    }
    let r = run_core(&app, &id, &line, None).await?;
    Ok(Json(json!({ "id": r.id, "cmd": r.cmd, "output": r.output, "exit": r.exit, "timed_out": r.timed_out, "truncated": r.truncated, "ms": r.ms, "note": r.note })))
}

/// A command run for the team (code_run.rs): who asked, which keys the person allowed, and how it was allowed.
pub(crate) struct TeamRun {
    pub bot: String,
    pub keys: Vec<String>,
    /// "this once", "today" or "always", in the words of the activity line.
    pub allowed: String,
}

pub(crate) struct RunDone {
    pub id: String,
    pub cmd: String,
    pub output: String,
    pub exit: Option<i32>,
    pub timed_out: bool,
    pub truncated: bool,
    pub ms: i64,
    pub note: String,
}

/// The one way a command runs: the person's own terminal (`team` is None) and a command the team asked for share this.
/// Clean environment, the caps, the network wall, redaction of every project secret and of token shapes, one command at
/// a time per project, one activity line and one history row. A team run gets ONLY the keys named on its approval, and
/// 180 seconds. `Err` means nothing ran.
pub(crate) async fn run_core(app: &App, id: &str, line: &str, team: Option<&TeamRun>) -> Result<RunDone, ApiError> {
    // The place is checked first, so a project that runs on the person's computer never gets a copy made here.
    if code_env::place_of(app, id) != "server" {
        return Err(conflict("This project runs on your computer, so the terminal here is off. Use the terminal on your computer."));
    }
    // The wall is planned BEFORE any copy is made: a refused wall leaves nothing behind. If it cannot be built, nothing runs.
    let plan = super::netwall::plan(&super::netwall::policy_of(app, id)).map_err(conflict)?;
    let c = ctx_make(app, id).await?;
    let slot = Slot::take(app, id).ok_or_else(|| conflict("Another command is still running. Wait for it to finish."))?;
    let worker = crate::worker::configured().map_err(conflict)?;
    let secrets = project_secrets(app, id);
    let home = app.cfg.data_dir.join("vectocode").join(id).join("home");
    let _ = std::fs::create_dir_all(&home);
    if worker.is_some() {
        crate::worker::share_with_worker(&home, true);
        crate::worker::share_with_worker(&c.dir, true);
    }
    let started = crate::db::now();
    // `eval` gets the line as one argument and the shell sends errors to the same place as output, so the order is kept.
    let mut cmd = if plan.prefix.is_empty() {
        tokio::process::Command::new("sh")
    } else {
        let mut c = tokio::process::Command::new(&plan.prefix[0]);
        c.args(&plan.prefix[1..]).arg("sh");
        c
    };
    let env = match team {
        Some(t) => team_env(app, id, &home, &t.keys),
        None => terminal_env(app, id, &home),
    };
    cmd.args(["-c", "exec 2>&1; eval \"$1\"", "sh"])
        .arg(line)
        .current_dir(&c.dir)
        .env_clear()
        .envs(env)
        .envs(plan.env.iter().map(|(k, v)| (k, v)))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .process_group(0)
        .kill_on_drop(true);
    if let Some(spec) = &worker {
        crate::worker::apply_tokio(&mut cmd, spec, false);
    }
    let mut child = cmd.spawn().map_err(|_| conflict("The command could not be started."))?;
    let pid = child.id();
    let mut out = child.stdout.take().ok_or_else(|| conflict("The command gave no answer."))?;
    let mut buf = Vec::new();
    let limit = term_secs(app, if team.is_some() { TEAM_SECS } else { TERM_SECS });
    // Read a little PAST the cap (the longest secret and some room for a token), redact all of it, and only then cut. A secret that
    // straddles the cap is whole in what is read, so it is masked; no start of one is left at the cut.
    let slack = secrets.iter().map(|s| s.len()).max().unwrap_or(0) + 4096;
    let read = tokio::time::timeout(Duration::from_secs(limit), (&mut out).take((TERM_OUT + slack) as u64 + 1).read_to_end(&mut buf)).await;
    let (mut timed_out, truncated) = (read.is_err(), buf.len() > TERM_OUT);
    if timed_out || truncated {
        kill_group(pid);
        let _ = child.kill().await;
    }
    let exit = match tokio::time::timeout(Duration::from_secs(5), child.wait()).await {
        Ok(Ok(s)) => s.code(),
        _ => {
            timed_out = true;
            None
        }
    };
    drop(slot);
    let mut output = redact(&String::from_utf8_lossy(&buf), &secrets);
    if truncated || timed_out {
        output = mask_cut_tail(cut_chars(output, TERM_OUT - 8), &secrets);
    }
    let shown_cmd = redact(line, &secrets);
    let ms = crate::db::now() - started;
    let rid = hex(6);
    let _ = db(app, |c| {
        c.execute("INSERT INTO hood_terminal (id, project_id, cmd, output, exit, started, ms) VALUES (?, ?, ?, ?, ?, ?, ?)", params![rid, id, shown_cmd, cut_text(output.clone(), 8 * 1024, "\n(cut)"), exit, started, ms])?;
        c.execute("DELETE FROM hood_terminal WHERE project_id = ? AND id NOT IN (SELECT id FROM hood_terminal WHERE project_id = ? ORDER BY started DESC, rowid DESC LIMIT ?)", params![id, id, HISTORY_KEEP])
    });
    let said = match team {
        Some(t) => format!("Code: {} ran `{}` in {} (allowed by you: {}).", t.bot, clip(&shown_cmd, 80), c.p.name, t.allowed),
        None => format!("Code: you ran a command in {}: {}.", c.p.name, clip(&shown_cmd, 80)),
    };
    activity::log(app, None, "control", &said, None, None);
    let note = format!("Runs one command at a time, starting in the working copy. It is a full shell as the app, so it can read more than this project. {}", plan.note());
    drop(plan);
    Ok(RunDone { id: rid, cmd: shown_cmd, output, exit, timed_out, truncated, ms, note })
}

async fn terminal_history(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    only_you(caller)?;
    code::project(&app, &id)?;
    let rows = db_read(&app, |c| {
        let mut st = c.prepare("SELECT id, cmd, output, exit, started, ms FROM hood_terminal WHERE project_id = ? ORDER BY started DESC, rowid DESC LIMIT ?")?;
        st.query_map(params![id, HISTORY_KEEP], |r| Ok(json!({ "id": r.get::<_, String>(0)?, "cmd": r.get::<_, String>(1)?, "output": r.get::<_, String>(2)?, "exit": r.get::<_, Option<i64>>(3)?, "started": r.get::<_, i64>(4)?, "ms": r.get::<_, i64>(5)? })))
            .map(|r| r.flatten().collect::<Vec<_>>())
    })?;
    Ok(Json(json!({ "history": rows, "note": "Runs one command at a time." })))
}

// ---------------------------------------------------------------- Usage per run

pub(crate) async fn runs_usage(State(app): State<AppState>, rd: Reader, UrlPath(id): UrlPath<String>) -> Result<Json<Value>, ApiError> {
    rd.check(&app, &id)?;
    let p = code::project(&app, &id)?;
    let mut runs = if p.group_id.is_empty() { vec![] } else { runs_of(&app, &p) };
    // What the Builder changed in the files shows beside the runs, as lines with no cost (who changed what).
    let changes = bot_changes(&app, &id);
    if !changes.is_empty() {
        runs.extend(changes);
        runs.sort_by_key(|r| std::cmp::Reverse(r["finished"].as_i64().unwrap_or(0)));
    }
    Ok(Json(json!(runs)))
}

fn runs_of(app: &App, p: &code::Project) -> Vec<Value> {
    let bots = groups::vc_members(app, &p.group_id);
    if bots.is_empty() {
        return vec![];
    }
    let marks = vec!["?"; bots.len()].join(",");
    let sql = format!("SELECT id, bot_id, ref, at, cost_usd, ms FROM activity WHERE bot_id IN ({marks}) AND kind IN ('task_done','task_failed','task_stopped') AND at >= ? ORDER BY id DESC LIMIT 100");
    let mut ps: Vec<rusqlite::types::Value> = bots.iter().map(|b| rusqlite::types::Value::Text(b.clone())).collect();
    ps.push(rusqlite::types::Value::Integer(p.created));
    // The database is locked while this runs: names are looked up afterwards.
    let raw: Vec<(i64, String, i64, i64, f64, i64)> = app.db.with(|c| {
        let Ok(mut st) = c.prepare(&sql) else { return vec![] };
        let rows: Vec<(i64, String, Option<String>, i64, Option<f64>, Option<i64>)> = st
            .query_map(rusqlite::params_from_iter(ps.iter()), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))
            .map(|r| r.flatten().collect())
            .unwrap_or_default();
        rows.into_iter()
            .map(|(rid, bot, reference, at, cost, ms)| {
                let started: i64 = c
                    .query_row("SELECT at FROM activity WHERE kind = 'task_started' AND bot_id = ? AND ref IS ? AND id < ? ORDER BY id DESC LIMIT 1", params![bot, reference, rid], |r| r.get(0))
                    .ok()
                    .unwrap_or_else(|| ms.map(|m| at - m).unwrap_or(at));
                let tokens: i64 = c.query_row("SELECT COALESCE(SUM(input_tokens + output_tokens), 0) FROM usage WHERE bot_id = ? AND at >= ? AND at <= ?", params![bot, started, at], |r| r.get(0)).unwrap_or(0);
                (rid, bot, started, at, cost.unwrap_or(0.0), tokens)
            })
            .collect()
    });
    raw.into_iter()
        .map(|(rid, bot, started, at, cost, tokens)| json!({ "id": rid, "bot": app.db.bot(&bot).map(|b| b.name).unwrap_or_else(|| "Removed Bot".into()), "botId": bot, "started": started, "finished": at, "cost": r2(cost), "tokens": tokens }))
        .collect()
}

// ---------------------------------------------------------------- Tests

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::db::Db;
    use crate::runner::Config;
    use std::sync::Arc;

    pub(crate) struct W {
        pub(crate) app: AppState,
        pub(crate) dir: PathBuf,
    }

    pub(crate) fn user() -> Extension<Caller> {
        Extension(Caller::User)
    }
    pub(crate) fn bot() -> Extension<Caller> {
        Extension(Caller::Bot)
    }
    pub(crate) fn ru() -> Reader {
        Reader { caller: Caller::User, from: None }
    }
    pub(crate) fn rb() -> Reader {
        Reader { caller: Caller::Bot, from: None }
    }
    pub(crate) fn st(w: &W) -> State<AppState> {
        State(w.app.clone())
    }
    pub(crate) fn pid(id: &str) -> UrlPath<String> {
        UrlPath(id.to_string())
    }
    pub(crate) fn q(kv: &[(&str, &str)]) -> Query<HashMap<String, String>> {
        Query(kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect())
    }
    pub(crate) fn code_of<T>(r: Result<T, ApiError>) -> u16 {
        match r {
            Ok(_) => 200,
            Err(e) => e.0.as_u16(),
        }
    }
    pub(crate) fn words<T>(r: Result<T, ApiError>) -> String {
        match r {
            Ok(_) => String::new(),
            Err(e) => e.1,
        }
    }

    pub(crate) fn sh(dir: &Path, args: &[&str]) {
        let o = std::process::Command::new("git").args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).current_dir(dir).output().unwrap();
        assert!(o.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&o.stderr));
    }

    /// A data folder, a project in code.rs's file and a repo copy the way github.rs leaves it.
    pub(crate) async fn world(tag: &str, with_repo: bool) -> (W, String, PathBuf) {
        let dir = std::env::temp_dir().join(format!("vc-hood-{tag}-{}-{}", std::process::id(), hex(4)));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let app = crate::runner::App::new(
            db,
            Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "T".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
            None,
        );
        let w = W { app, dir: dir.clone() };
        // code.rs creates its tables the first time it opens its file.
        let _ = code::project_exists(&w.app, "none");
        let gid = "0123456789ab";
        let repo = dir.join("data").join("code").join(gid).join("repo");
        if with_repo {
            std::fs::create_dir_all(&repo).unwrap();
            sh(&repo, &["init", "--quiet", "-b", "main"]);
            std::fs::write(repo.join("index.html"), "<h1>Hi</h1>\n").unwrap();
            std::fs::write(repo.join("keep.txt"), "one\ntwo\n").unwrap();
            sh(&repo, &["add", "."]);
            sh(&repo, &["commit", "--quiet", "-m", "first"]);
            let c = Connection::open(dir.join("data").join("github.sqlite")).unwrap();
            c.execute_batch("CREATE TABLE projects (id TEXT PRIMARY KEY, name TEXT NOT NULL, repo TEXT NOT NULL, branch TEXT NOT NULL, status TEXT NOT NULL, error TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL);").unwrap();
            c.execute("INSERT INTO projects (id, name, repo, branch, status, created) VALUES (?, 'x', 'rob/site', 'main', 'ready', 1)", [gid]).unwrap();
        }
        let c = Connection::open(dir.join("data").join("vectocode.sqlite")).unwrap();
        c.execute("INSERT INTO vc_projects (id, name, color, repo, group_id, where_runs, roles_confirmed, created) VALUES ('p1', 'Site', '#7c5cff', ?, '', 'server', 1, 1)", [if with_repo { "rob/site" } else { "" }]).unwrap();
        (w, "p1".into(), repo)
    }

    /// A blank project the way "New project" leaves it: a real (hex) id, no GitHub repo, not from a starter, and no
    /// `data/code` folder at all. Its Builder's id is returned too.
    pub(crate) async fn blank_world(tag: &str) -> (W, String, String) {
        let (w, _, _) = world(tag, false).await;
        let id = "b1a2c3d4e5f6".to_string();
        let c = Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap();
        c.execute("INSERT INTO vc_projects (id, name, color, repo, group_id, where_runs, roles_confirmed, created) VALUES (?, 'Blank', '#7c5cff', '', '', 'server', 1, 2)", [&id]).unwrap();
        let bot = w.app.db.create_bot("Bea", "#fff", "bean", "none", None, false).id;
        c.execute("INSERT INTO vc_roles (project_id, role, bot_id) VALUES (?, 'builder', ?)", params![id, bot]).unwrap();
        assert!(!w.dir.join("data").join("code").exists(), "a blank project starts with no code folder at all");
        (w, id, bot)
    }

    pub(crate) async fn files_tree_for_test(w: &W, id: &str) -> Value {
        files_tree(st(w), ru(), pid(id), q(&[])).await.unwrap().0
    }

    pub(crate) fn fake_gh(w: &W, f: impl Fn(&str, &str, Option<Value>) -> Result<Value, ApiError> + Send + Sync + 'static) {
        let mut g = FAKE_GH.lock().unwrap();
        g.retain(|(d, _)| d != &w.app.cfg.data_dir);
        g.push((w.app.cfg.data_dir.clone(), Arc::new(f)));
    }

    /// The terminal history as one text (for tests of what is kept).
    pub(crate) async fn terminal_history_for_test(w: &W, id: &str) -> String {
        terminal_history(st(w), user(), pid(id)).await.map(|j| j.0.to_string()).unwrap_or_default()
    }

    /// Holds the one-command-at-a-time slot of a project, as a running command would.
    pub(crate) fn tests_take_slot(app: &App, id: &str) -> impl Drop {
        Slot::take(app, id).expect("the slot is free")
    }

    pub(crate) fn cleanup(w: &W) {
        let _ = std::fs::remove_dir_all(&w.dir);
    }

    // ----- No write without the person's tap

    #[tokio::test]
    async fn a_bot_gets_403_on_every_route() {
        let (w, id, _) = world("bot403", true).await;
        let b = || bot();
        assert_eq!(code_of(git_branches(st(&w), rb(), pid(&id)).await), 403);
        assert_eq!(code_of(git_log(st(&w), rb(), pid(&id), q(&[])).await), 403);
        assert_eq!(code_of(git_commit(st(&w), rb(), UrlPath((id.clone(), "abcdef1".into()))).await), 403);
        assert_eq!(code_of(git_branch_new(st(&w), b(), pid(&id), Json(json!({ "name": "x", "from": "HEAD" }))).await), 403);
        assert_eq!(code_of(git_revert(st(&w), b(), pid(&id), Json(json!({ "sha": "abcdef1" }))).await), 403);
        assert_eq!(code_of(git_run(st(&w), b(), pid(&id), Json(json!({ "args": ["status"] }))).await), 403);
        // "Get the latest" is for the person or a Bot that names itself and is on the team; a Bot with no name is refused.
        assert_eq!(code_of(crate::features::code_heal::git_latest(st(&w), rb(), pid(&id)).await), 403);
        assert_eq!(code_of(prs_list(st(&w), rb(), pid(&id), q(&[])).await), 403);
        assert_eq!(code_of(prs_show(st(&w), rb(), UrlPath((id.clone(), "1".into()))).await), 403);
        assert_eq!(code_of(prs_create(st(&w), b(), pid(&id), Json(json!({}))).await), 403);
        assert_eq!(code_of(prs_comment(st(&w), b(), UrlPath((id.clone(), "1".into())), Json(json!({ "body": "x" }))).await), 403);
        assert_eq!(code_of(prs_merge(st(&w), b(), UrlPath((id.clone(), "1".into())), Json(json!({ "confirm": 1 }))).await), 403);
        assert_eq!(code_of(checks_get(st(&w), rb(), pid(&id), q(&[])).await), 403);
        assert_eq!(code_of(rollback(st(&w), b(), pid(&id), Json(json!({ "history_id": "x" }))).await), 403);
        assert_eq!(code_of(previews(st(&w), rb(), pid(&id)).await), 403);
        assert_eq!(code_of(logs_get(st(&w), rb(), pid(&id), q(&[])).await), 403);
        assert_eq!(code_of(files_tree(st(&w), rb(), pid(&id), q(&[])).await), 403);
        assert_eq!(code_of(files_read(st(&w), rb(), pid(&id), q(&[("path", "keep.txt")])).await), 403);
        assert_eq!(code_of(files_write(st(&w), b(), pid(&id), Json(json!({ "path": "keep.txt", "text": "x", "base_sha": "" }))).await), 403);
        assert_eq!(code_of(terminal_run(st(&w), b(), pid(&id), Json(json!({ "cmd": "echo hi" }))).await), 403);
        assert_eq!(code_of(terminal_history(st(&w), b(), pid(&id)).await), 403);
        assert_eq!(code_of(runs_usage(st(&w), rb(), pid(&id)).await), 403);
        // Nothing was changed by any of it.
        assert_eq!(std::fs::read_to_string(w.dir.join("data/code/0123456789ab/repo/keep.txt")).unwrap(), "one\ntwo\n");
        cleanup(&w);
    }

    #[tokio::test]
    async fn an_unknown_project_is_404_and_a_project_without_a_copy_says_so() {
        let (w, id, _) = world("nocopy", false).await;
        assert_eq!(code_of(git_branches(st(&w), ru(), pid("nope")).await), 404);
        // A plain read of a project with no copy shows empty (an action makes the copy); a read that needs a file still says so plainly.
        let r = git_branches(st(&w), ru(), pid(&id)).await.unwrap().0;
        assert_eq!((r["branches"].as_array().unwrap().len(), r["current"].clone()), (0, json!("main")));
        let r = files_read(st(&w), ru(), pid(&id), q(&[("path", "index.html")])).await;
        assert_eq!((code_of(Err::<(), _>(ApiError(StatusCode::CONFLICT, String::new()))), words(r)), (409, "This project has no repository yet.".to_string()));
        cleanup(&w);
    }

    // ----- Redaction

    #[test]
    fn secrets_and_token_shapes_are_masked() {
        let secrets = vec!["hunter2-secret".to_string()];
        let t = "key=hunter2-secret ghp_abcdefghijklmnop1234 ghs_ABCDEFGH12345678 sk-ant-api03-ABCDEFGHIJ AKIAABCDEFGHIJKLMNOP eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abc \
                 Authorization: Bearer abcdefghijklmnopqrstu https://rob:pa55w0rd@github.com/x.git end";
        let r = redact(t, &secrets);
        for leak in ["hunter2-secret", "ghp_abcdef", "ghs_ABCDEF", "sk-ant-api03", "AKIAABCDEF", "eyJhbGci", "abcdefghijklmnopqrstu", "pa55w0rd"] {
            assert!(!r.contains(leak), "{leak} leaked: {r}");
        }
        assert!(r.contains("Bearer ***") && r.contains("rob:***@github.com") && r.ends_with("end"));
        // Plain text and short look-alikes stay as they are.
        assert_eq!(redact("task-list is risk-free, a sk- b ghp_ x", &[]), "task-list is risk-free, a sk- b ghp_ x");
        assert_eq!(redact("héllo wörld ✓", &[]), "héllo wörld ✓");
    }

    #[tokio::test]
    async fn logs_never_show_a_secret_or_a_token() {
        let (w, id, _) = world("logs", true).await;
        // The project's own secret: sealed on disk like the real thing; the test key opens it.
        let key = [7u8; 32];
        let sealed = crate::features::passwords::seal(&key, &format!("vc:{id}:API_KEY"), b"swordfish-12345");
        let env = Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap_or_else(|_| panic!("env db"));
        drop(env);
        code_env::record_deploy(&w.app, &id, "github", "failed", "", "push said ghp_abcdefghijklmnopqrst and swordfish-12345").unwrap();
        let c = Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap();
        c.execute("INSERT INTO secrets (project_id, name, sealed, updated) VALUES (?, 'API_KEY', ?, 1)", params![id, sealed]).unwrap();
        drop(c);
        let r = logs_get(st(&w), ru(), pid(&id), q(&[("kind", "build")])).await.unwrap().0;
        let all = r.to_string();
        assert!(!all.contains("swordfish-12345") && !all.contains("ghp_abcdefghijklmnopqrst"), "{all}");
        assert!(all.contains("Deploy to github: failed"));
        assert_eq!(code_of(logs_get(st(&w), ru(), pid(&id), q(&[("kind", "other")])).await), 400);
        // Run logs: the team's Bots' lines, secrets hidden.
        let bot_id = w.app.db.create_bot("Bea", "#fff", "bean", "none", None, false).id;
        let g = Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap();
        g.execute("UPDATE vc_projects SET group_id = 'g1' WHERE id = ?", [&id]).unwrap();
        drop(g);
        // No group exists, so there are no members: an honest empty answer, not an error.
        let r = logs_get(st(&w), ru(), pid(&id), q(&[("kind", "run")])).await.unwrap().0;
        assert_eq!(r["lines"].as_array().unwrap().len(), 0);
        let _ = bot_id;
        cleanup(&w);
    }

    // ----- Files

    #[tokio::test]
    async fn paths_that_leave_the_copy_or_touch_git_or_secrets_are_refused() {
        let (w, id, repo) = world("paths", true).await;
        std::fs::write(repo.join(".env"), "KEY=1\n").unwrap();
        std::fs::write(repo.join("prod.env"), "KEY=1\n").unwrap();
        std::fs::write(repo.join(".env.example"), "KEY=\n").unwrap();
        std::fs::write(repo.join("server.pem"), "x").unwrap();
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        std::fs::write(repo.join("sub").join("a.txt"), "a").unwrap();
        for bad in ["../x", "sub/../../x", "/etc/passwd", ".git/config", ".GIT/HEAD", "sub/.git/x", "a\\b", "a\0b"] {
            assert_eq!(code_of(files_read(st(&w), ru(), pid(&id), q(&[("path", bad)])).await), 400, "read {bad:?}");
            assert_eq!(code_of(files_write(st(&w), user(), pid(&id), Json(json!({ "path": bad, "text": "x", "base_sha": "" }))).await), 400, "write {bad:?}");
        }
        for secret in [".env", "prod.env", "server.pem", "sub/.env.local", ".ssh/id_rsa"] {
            assert_eq!(code_of(files_read(st(&w), ru(), pid(&id), q(&[("path", secret)])).await), 403, "read {secret}");
            assert_eq!(code_of(files_write(st(&w), user(), pid(&id), Json(json!({ "path": secret, "text": "x", "base_sha": "" }))).await), 403, "write {secret}");
        }
        assert!(!repo.join("sub/.env.local").exists() && !repo.join(".ssh").exists());
        assert_eq!(code_of(files_read(st(&w), ru(), pid(&id), q(&[("path", ".env.example")])).await), 200, "an example file is plain");
        // The tree lists names but never .git, and marks the protected ones.
        let t = files_tree(st(&w), ru(), pid(&id), q(&[])).await.unwrap().0;
        let names: Vec<&str> = t["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
        assert!(!names.contains(&".git") && names.contains(&"keep.txt") && names.contains(&".env"));
        assert!(t["entries"].as_array().unwrap().iter().any(|e| e["name"] == ".env" && e["protected"] == true));
        assert_eq!(code_of(files_tree(st(&w), ru(), pid(&id), q(&[("path", "..")])).await), 400);
        assert_eq!(code_of(files_tree(st(&w), ru(), pid(&id), q(&[("path", ".git")])).await), 400);
        cleanup(&w);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_is_never_followed_for_reading_listing_or_writing() {
        let (w, id, repo) = world("links", true).await;
        let outside = w.dir.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "top secret").unwrap();
        std::os::unix::fs::symlink(&outside, repo.join("out")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), repo.join("link.txt")).unwrap();
        for p in ["out/secret.txt", "link.txt"] {
            assert_eq!(code_of(files_read(st(&w), ru(), pid(&id), q(&[("path", p)])).await), 400, "{p}");
            assert_eq!(code_of(files_write(st(&w), user(), pid(&id), Json(json!({ "path": p, "text": "pwned", "base_sha": "" }))).await), 400, "{p}");
        }
        assert_eq!(code_of(files_tree(st(&w), ru(), pid(&id), q(&[("path", "out")])).await), 400);
        // A new file under a linked folder is refused too.
        assert_eq!(code_of(files_write(st(&w), user(), pid(&id), Json(json!({ "path": "out/new.txt", "text": "x", "base_sha": "" }))).await), 400);
        assert_eq!(std::fs::read_to_string(outside.join("secret.txt")).unwrap(), "top secret");
        assert!(!outside.join("new.txt").exists());
        // The tree shows the link as a link, not as what it points to.
        let t = files_tree(st(&w), ru(), pid(&id), q(&[])).await.unwrap().0;
        assert!(t["entries"].as_array().unwrap().iter().any(|e| e["name"] == "out" && e["kind"] == "link"));
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_file_is_read_and_saved_only_when_it_has_not_changed() {
        let (w, id, repo) = world("write", true).await;
        let r = files_read(st(&w), ru(), pid(&id), q(&[("path", "keep.txt")])).await.unwrap().0;
        assert_eq!(r["text"], "one\ntwo\n");
        let sha = r["sha"].as_str().unwrap().to_string();
        // Someone else changes it: the save is refused, the file stays theirs.
        std::fs::write(repo.join("keep.txt"), "changed elsewhere\n").unwrap();
        let e = files_write(st(&w), user(), pid(&id), Json(json!({ "path": "keep.txt", "text": "mine", "base_sha": sha }))).await;
        assert_eq!((code_of(Err::<(), _>(ApiError(StatusCode::CONFLICT, String::new()))), words(e)), (409, "This file changed. Reload it.".to_string()));
        assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "changed elsewhere\n");
        // A save with no base is refused for an existing file.
        assert_eq!(code_of(files_write(st(&w), user(), pid(&id), Json(json!({ "path": "keep.txt", "text": "mine" }))).await), 409);
        // Reload, then save.
        let r = files_read(st(&w), ru(), pid(&id), q(&[("path", "keep.txt")])).await.unwrap().0;
        let w2 = files_write(st(&w), user(), pid(&id), Json(json!({ "path": "keep.txt", "text": "mine\n", "base_sha": r["sha"] }))).await.unwrap().0;
        assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "mine\n");
        assert_eq!(w2["sha"], sha_of(b"mine\n"));
        // A new file in a new folder inside the copy.
        let _ = files_write(st(&w), user(), pid(&id), Json(json!({ "path": "src/new.txt", "text": "hi", "base_sha": "" }))).await.unwrap();
        assert_eq!(std::fs::read_to_string(repo.join("src/new.txt")).unwrap(), "hi");
        assert!(std::fs::read_dir(repo.join("src")).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().ends_with(".tmp")));
        // Binary and big files are not shown; big text is not saved.
        std::fs::write(repo.join("pic.bin"), [0u8, 159, 146, 150]).unwrap();
        let b = files_read(st(&w), ru(), pid(&id), q(&[("path", "pic.bin")])).await.unwrap().0;
        assert_eq!((b["binary"].clone(), b["text"].clone()), (json!(true), Value::Null));
        std::fs::write(repo.join("big.txt"), vec![b'a'; 600 * 1024]).unwrap();
        let b = files_read(st(&w), ru(), pid(&id), q(&[("path", "big.txt")])).await.unwrap().0;
        assert_eq!(b["too_big"], true);
        assert_eq!(code_of(files_write(st(&w), user(), pid(&id), Json(json!({ "path": "huge.txt", "text": "a".repeat(600 * 1024), "base_sha": "" }))).await), 400);
        assert_eq!(code_of(files_read(st(&w), ru(), pid(&id), q(&[("path", "nope.txt")])).await), 404);
        cleanup(&w);
    }

    // ----- Git

    #[tokio::test]
    async fn branches_log_and_commit_are_read_from_the_copy() {
        let (w, id, repo) = world("gitread", true).await;
        sh(&repo, &["checkout", "--quiet", "-b", "work"]);
        std::fs::write(repo.join("keep.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(repo.join("new.txt"), "n\n").unwrap();
        sh(&repo, &["add", "."]);
        sh(&repo, &["commit", "--quiet", "-m", "add three"]);
        let b = git_branches(st(&w), ru(), pid(&id)).await.unwrap().0;
        assert_eq!((b["default"].clone(), b["current"].clone()), (json!("main"), json!("work")));
        let work = b["branches"].as_array().unwrap().iter().find(|x| x["name"] == "work").unwrap();
        assert_eq!((work["ahead"].clone(), work["behind"].clone(), work["current"].clone()), (json!(1), json!(0), json!(true)));
        assert_eq!(work["last"]["subject"], "add three");
        let l = git_log(st(&w), ru(), pid(&id), q(&[("limit", "1")])).await.unwrap().0;
        assert_eq!(l["commits"].as_array().unwrap().len(), 1);
        assert_eq!(l["commits"][0]["subject"], "add three");
        let sha = l["commits"][0]["sha"].as_str().unwrap().to_string();
        assert_eq!(git_log(st(&w), ru(), pid(&id), q(&[("branch", "main")])).await.unwrap().0["commits"].as_array().unwrap().len(), 1);
        for bad in ["--output=/x", "-n1", "a b", "x;y", "../x"] {
            assert_eq!(code_of(git_log(st(&w), ru(), pid(&id), q(&[("branch", bad)])).await), 400, "{bad}");
        }
        let d = git_commit(st(&w), ru(), UrlPath((id.clone(), sha[..9].to_string()))).await.unwrap().0;
        assert_eq!(d["subject"], "add three");
        let files = d["files"].as_array().unwrap();
        assert_eq!(files.len(), 2);
        let keep = files.iter().find(|f| f["path"] == "keep.txt").unwrap();
        assert_eq!((keep["added"].clone(), keep["removed"].clone()), (json!(1), json!(0)));
        assert!(keep["patch"].as_str().unwrap().contains("+three") && !keep["patch"].as_str().unwrap().contains("new.txt"));
        assert_eq!(code_of(git_commit(st(&w), ru(), UrlPath((id.clone(), "--help".into()))).await), 400);
        assert_eq!(code_of(git_commit(st(&w), ru(), UrlPath((id.clone(), "deadbeef".into()))).await), 404);
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_new_branch_needs_a_valid_name_and_never_moves_the_work() {
        let (w, id, repo) = world("gitbranch", true).await;
        for bad in ["", "-f", "a b", "x..y", "HEAD", "refs/heads/x", "a;b", ".hidden", "x.lock"] {
            assert_eq!(code_of(git_branch_new(st(&w), user(), pid(&id), Json(json!({ "name": bad, "from": "main" }))).await), 400, "{bad:?}");
        }
        assert_eq!(code_of(git_branch_new(st(&w), user(), pid(&id), Json(json!({ "name": "ok", "from": "--upload-pack=x" }))).await), 400);
        assert_eq!(code_of(git_branch_new(st(&w), user(), pid(&id), Json(json!({ "name": "ok", "from": "nowhere" }))).await), 409);
        let r = git_branch_new(st(&w), user(), pid(&id), Json(json!({ "name": "bot/idea", "from": "main" }))).await.unwrap().0;
        assert_eq!(r["name"], "bot/idea");
        assert_eq!(working_branch(&repo).await, "main", "making a branch does not switch to it");
        assert_eq!(code_of(git_branch_new(st(&w), user(), pid(&id), Json(json!({ "name": "bot/idea", "from": "main" }))).await), 409);
        cleanup(&w);
    }

    #[tokio::test]
    async fn revert_makes_a_new_commit_and_never_rewrites_history() {
        let (w, id, repo) = world("revert", true).await;
        let first = git_text(&repo, &["rev-parse", "HEAD"]).await.unwrap();
        std::fs::write(repo.join("keep.txt"), "one\ntwo\nbad line\n").unwrap();
        sh(&repo, &["commit", "--quiet", "-am", "bad change"]);
        let bad = git_text(&repo, &["rev-parse", "HEAD"]).await.unwrap();
        assert_eq!(code_of(git_revert(st(&w), user(), pid(&id), Json(json!({ "sha": "not-a-sha" }))).await), 400);
        assert_eq!(code_of(git_revert(st(&w), user(), pid(&id), Json(json!({ "sha": "deadbeefdeadbeef" }))).await), 404);
        let r = git_revert(st(&w), user(), pid(&id), Json(json!({ "sha": bad[..10] }))).await.unwrap().0;
        assert_eq!(r["branch"], "main");
        assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "one\ntwo\n");
        let log = git_text(&repo, &["log", "--format=%H %s"]).await.unwrap();
        assert_eq!(log.lines().count(), 3, "first, the bad change and the undo: {log}");
        assert!(log.contains(&first) && log.contains(&bad), "history is kept");
        assert!(log.lines().next().unwrap().contains("Revert"));
        // A change that is not on this branch is refused.
        sh(&repo, &["checkout", "--quiet", "-b", "other", &first]);
        assert_eq!(code_of(git_revert(st(&w), user(), pid(&id), Json(json!({ "sha": bad }))).await), 409);
        // A clash is put back as it was.
        sh(&repo, &["checkout", "--quiet", "main"]);
        std::fs::write(repo.join("keep.txt"), "one\ntwo\nlater\n").unwrap();
        sh(&repo, &["commit", "--quiet", "-am", "later"]);
        let before = git_text(&repo, &["rev-parse", "HEAD"]).await.unwrap();
        let e = git_revert(st(&w), user(), pid(&id), Json(json!({ "sha": bad }))).await;
        assert_eq!(code_of(e), 409);
        assert_eq!(git_text(&repo, &["rev-parse", "HEAD"]).await.unwrap(), before);
        assert_eq!(git_text(&repo, &["status", "--porcelain"]).await.unwrap(), "", "no half-done undo is left");
        cleanup(&w);
    }

    #[test]
    fn raw_git_allows_only_reading_and_never_a_banned_option() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for ok in [vec!["status"], vec!["log", "--oneline", "-5"], vec!["diff", "HEAD~1"], vec!["show", "HEAD"], vec!["branch"], vec!["branch", "-a", "-vv"], vec!["branch", "--contains", "main"], vec!["remote", "-v"], vec!["rev-parse", "HEAD"], vec!["blame", "keep.txt"], vec!["ls-files", "-o", "--exclude-standard"], vec!["shortlog", "-sn"]] {
            assert!(check_run_args(&a(&ok)).is_ok(), "{ok:?} should pass");
        }
        for no in [
            vec![], vec!["commit", "-m", "x"], vec!["push"], vec!["reset", "--hard"], vec!["checkout", "x"], vec!["config", "user.name", "x"], vec!["clean", "-fd"], vec!["fetch"], vec!["clone", "x"], vec!["gc"], vec!["rm", "a"],
            vec!["-c", "core.pager=x", "status"], vec!["--git-dir=/x", "status"], vec!["STATUS"], vec!["status;rm"],
            vec!["branch", "-D", "x"], vec!["branch", "newone"], vec!["branch", "-m", "a", "b"], vec!["branch", "--contains", "--delete"],
            vec!["remote", "add", "x", "y"], vec!["remote", "remove", "origin"], vec!["remote", "set-url", "origin", "x"],
            vec!["diff", "--output=/tmp/x"], vec!["log", "--output", "/tmp/x"], vec!["show", "--out=/tmp/x"], vec!["diff", "--ext-diff"], vec!["diff", "--textconv"], vec!["diff", "--no-index", "/etc/passwd", "/etc/hosts"],
            vec!["diff", "-O/etc/passwd"], vec!["blame", "--contents", "/etc/passwd", "x"], vec!["blame", "--ignore-revs-file=/etc/passwd", "x"], vec!["ls-files", "--exclude-from=/etc/passwd"], vec!["ls-files", "-X", "/etc/passwd"],
            vec!["log", "--paginate"], vec!["log", "--open-files-in-pager"], vec!["log", "--upload-pack=x"], vec!["log", "--exec=x"],
        ] {
            assert!(check_run_args(&a(&no)).is_err(), "{no:?} must be refused");
        }
        let long = "x".repeat(301);
        assert!(check_run_args(&a(&["log", &long])).is_err());
        assert!(check_run_args(&(0..30).map(|_| "log".to_string()).collect::<Vec<_>>()).is_err());
        // The outside programs are switched off for the ones that could use them.
        let run = check_run_args(&a(&["diff", "HEAD"])).unwrap();
        assert!(run.contains(&"--no-ext-diff".to_string()) && run.contains(&"--no-textconv".to_string()));
        assert_eq!(check_run_args(&a(&["shortlog", "-sn"])).unwrap().last().unwrap(), "HEAD");
    }

    #[tokio::test]
    async fn raw_git_runs_without_a_shell_and_writes_nothing() {
        let (w, id, repo) = world("gitrun", true).await;
        let r = git_run(st(&w), user(), pid(&id), Json(json!({ "args": ["log", "--format=%s"] }))).await.unwrap().0;
        assert_eq!(r["output"].as_str().unwrap().trim(), "first");
        // Shell words are only words for git: nothing is run, nothing is written.
        let r = git_run(st(&w), user(), pid(&id), Json(json!({ "args": ["log", "--format=%s", "; touch /tmp/hood-pwned #"] }))).await;
        assert_eq!(code_of(r), 409, "git itself refuses the odd word");
        assert!(!Path::new("/tmp/hood-pwned").exists());
        assert_eq!(code_of(git_run(st(&w), user(), pid(&id), Json(json!({ "args": ["commit", "-am", "x"] }))).await), 400);
        assert_eq!(code_of(git_run(st(&w), user(), pid(&id), Json(json!({ "args": "status" }))).await), 400);
        assert_eq!(code_of(git_run(st(&w), user(), pid(&id), Json(json!({ "args": [1] }))).await), 400);
        std::fs::write(repo.join("keep.txt"), "changed\n").unwrap();
        let r = git_run(st(&w), user(), pid(&id), Json(json!({ "args": ["status", "--short"] }))).await.unwrap().0;
        assert!(r["output"].as_str().unwrap().contains("keep.txt"));
        // The copy is as the person left it.
        assert_eq!(std::fs::read_to_string(repo.join("keep.txt")).unwrap(), "changed\n");
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_copy_with_program_settings_in_its_git_config_is_not_touched() {
        let (w, id, repo) = world("badconfig", true).await;
        let cfg = repo.join(".git").join("config");
        let good = std::fs::read_to_string(&cfg).unwrap();
        assert!(git_branches(st(&w), ru(), pid(&id)).await.is_ok(), "a plain config passes: {good}");
        for planted in [
            "[diff \"x\"]\n\ttextconv = touch /tmp/hood-pwned2\n",
            "[core]\n\tfsmonitor = touch /tmp/hood-pwned2\n",
            "[alias]\n\tstatus = !touch /tmp/hood-pwned2\n",
            "[include]\n\tpath = /tmp/evil\n",
            "[core]\n\teditor = vim\n",
            "[filter \"lfs\"]\n\tclean = evil\n",
            "[core] pager = evil\n",
            "[remote \"o\"]\n\turl = ext::sh -c evil\n",
        ] {
            std::fs::write(&cfg, format!("{good}{planted}")).unwrap();
            for r in [git_branches(st(&w), ru(), pid(&id)).await.map(|_| ()), git_run(st(&w), user(), pid(&id), Json(json!({ "args": ["status"] }))).await.map(|_| ()), git_revert(st(&w), user(), pid(&id), Json(json!({ "sha": "abcdef1" }))).await.map(|_| ())] {
                assert_eq!(code_of(r), 409, "{planted:?}");
            }
        }
        assert!(!Path::new("/tmp/hood-pwned2").exists());
        std::fs::write(&cfg, good).unwrap();
        // `.git` as a link or a file is refused too.
        let moved = repo.join(".git-moved");
        std::fs::rename(repo.join(".git"), &moved).unwrap();
        std::fs::write(repo.join(".git"), "gitdir: ../elsewhere\n").unwrap();
        assert_eq!(code_of(git_branches(st(&w), ru(), pid(&id)).await), 409);
        cleanup(&w);
    }

    // ----- Pull requests and checks (a pretend GitHub)

    pub(crate) type Calls = Arc<Mutex<Vec<(String, String, Option<Value>)>>>;

    /// A pretend GitHub with one open pull request. `checks` is what its check-runs say.
    pub(crate) fn pretend(w: &W, checks: Value) -> Calls {
        let calls: Calls = Arc::new(Mutex::new(vec![]));
        let c2 = calls.clone();
        fake_gh(w, move |m, p, b| {
            c2.lock().unwrap().push((m.to_string(), p.to_string(), b.clone()));
            let path = p.split('?').next().unwrap();
            let pr = json!({ "number": 7, "title": "Add the button", "state": "open", "draft": false, "merged": false, "merged_at": null, "mergeable": true, "user": { "login": "rob" },
                "head": { "ref": "bot/button", "sha": "abc123" }, "base": { "ref": "main" }, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-02T00:00:00Z", "html_url": "https://github.com/rob/site/pull/7", "body": "Please look", "comments": 1, "review_comments": 0, "changed_files": 3 });
            match (m, path) {
                ("GET", "/repos/rob/site/pulls") => Ok(json!([pr.clone()])),
                ("GET", "/repos/rob/site/pulls/7") => Ok(pr),
                ("GET", "/repos/rob/site/pulls/7/files") => Ok(json!([{ "filename": "index.html", "status": "modified", "additions": 2, "deletions": 1, "patch": "@@ -1 +1,2 @@\n-a\n+b\n+c\n" }])),
                ("GET", "/repos/rob/site/issues/7/comments") => Ok(json!([{ "id": 1, "user": { "login": "bea" }, "body": "Looks fine", "created_at": "2026-01-03T00:00:00Z" }])),
                ("GET", "/repos/rob/site/pulls/7/comments") => Ok(json!([])),
                ("GET", "/repos/rob/site/commits/abc123/check-runs") => Ok(checks.clone()),
                ("POST", "/repos/rob/site/pulls") => Ok(json!({ "number": 8, "title": b.as_ref().unwrap()["title"], "state": "open", "user": { "login": "rob" }, "head": { "ref": b.as_ref().unwrap()["head"] }, "base": { "ref": "main" }, "html_url": "https://github.com/rob/site/pull/8" })),
                ("POST", "/repos/rob/site/issues/7/comments") => Ok(json!({ "id": 99, "html_url": "https://github.com/rob/site/pull/7#c99" })),
                ("PUT", "/repos/rob/site/pulls/7/merge") => Ok(json!({ "merged": true, "sha": "mergedsha", "message": "Pull Request successfully merged" })),
                _ => Err(ApiError(StatusCode::NOT_FOUND, "GitHub said: Not Found".into())),
            }
        });
        calls
    }

    pub(crate) fn merged(calls: &Calls) -> bool {
        calls.lock().unwrap().iter().any(|(m, p, _)| m == "PUT" && p.ends_with("/merge"))
    }

    #[tokio::test]
    async fn pull_requests_are_listed_shown_opened_and_commented_through_github() {
        let (w, id, _) = world("prs", true).await;
        let calls = pretend(&w, json!({ "check_runs": [{ "name": "build", "status": "completed", "conclusion": "success", "html_url": "https://x/1" }] }));
        let l = prs_list(st(&w), ru(), pid(&id), q(&[("state", "all")])).await.unwrap().0;
        assert_eq!(l["prs"][0]["number"], 7);
        assert_eq!((l["prs"][0]["branch"].clone(), l["prs"][0]["author"].clone()), (json!("bot/button"), json!("rob")));
        assert!(calls.lock().unwrap()[0].1.contains("state=all"));
        assert_eq!(code_of(prs_list(st(&w), ru(), pid(&id), q(&[("state", "x&y")])).await), 400);
        let one = prs_show(st(&w), ru(), UrlPath((id.clone(), "7".into()))).await.unwrap().0;
        assert_eq!(one["files"][0]["path"], "index.html");
        assert!(one["files"][0]["patch"].as_str().unwrap().contains("+b"));
        assert_eq!(one["comments_list"][0]["body"], "Looks fine");
        assert_eq!((one["checks"]["state"].clone(), one["mergeable"].clone()), (json!("passing"), json!(true)));
        for bad in ["0", "x", "1/../2", "-1", "99999999999"] {
            assert_eq!(code_of(prs_show(st(&w), ru(), UrlPath((id.clone(), bad.into()))).await), 400, "{bad}");
        }
        // Open one and comment.
        let r = prs_create(st(&w), user(), pid(&id), Json(json!({ "title": "More", "body": "why", "head": "bot/more", "base": "main" }))).await.unwrap().0;
        assert_eq!(r["number"], 8);
        for bad in [json!({ "title": "", "head": "a", "base": "main" }), json!({ "title": "t", "head": "a b", "base": "main" }), json!({ "title": "t", "head": "main", "base": "main" }), json!({ "title": "t", "head": "-x", "base": "main" })] {
            assert_eq!(code_of(prs_create(st(&w), user(), pid(&id), Json(bad.clone())).await), 400, "{bad}");
        }
        let c = prs_comment(st(&w), user(), UrlPath((id.clone(), "7".into())), Json(json!({ "body": "Thanks" }))).await.unwrap().0;
        assert_eq!(c["id"], 99);
        assert_eq!(code_of(prs_comment(st(&w), user(), UrlPath((id.clone(), "7".into())), Json(json!({ "body": "  " }))).await), 400);
        // Nothing GitHub-shaped leaves with a token: the calls carry only paths and bodies.
        assert!(calls.lock().unwrap().iter().all(|(_, p, _)| p.starts_with("/repos/rob/site/")));
        cleanup(&w);
    }

    #[tokio::test]
    async fn merge_needs_the_number_and_is_refused_while_checks_fail() {
        let (w, id, _) = world("merge", true).await;
        let failing = json!({ "check_runs": [{ "name": "tests", "status": "completed", "conclusion": "failure", "html_url": "u" }, { "name": "lint", "status": "completed", "conclusion": "success", "html_url": "u" }] });
        let calls = pretend(&w, failing);
        let go = |body: Value| prs_merge(st(&w), user(), UrlPath((id.clone(), "7".into())), Json(body));
        // The number must be repeated.
        assert_eq!(code_of(go(json!({ "method": "squash" })).await), 400);
        assert_eq!(code_of(go(json!({ "method": "squash", "confirm": 8 })).await), 400);
        assert_eq!(code_of(go(json!({ "method": "fast-forward", "confirm": 7 })).await), 400);
        assert!(!merged(&calls), "a wrong confirm never reaches GitHub's merge");
        // Failing checks stop it, in plain words, naming the check.
        let e = go(json!({ "method": "squash", "confirm": 7 })).await;
        let m = words(e);
        assert!(m.starts_with("Not ready to merge.") && m.contains("Checks are failing: tests."), "{m}");
        assert!(!merged(&calls));
        // Only the person's second tap (override) goes ahead, and the merge names the commit that was checked.
        let r = go(json!({ "method": "squash", "confirm": "#7", "override": true })).await.unwrap().0;
        assert_eq!((r["merged"].clone(), r["overrode"].clone()), (json!(true), json!(true)));
        let put = calls.lock().unwrap().iter().find(|(m, _, _)| m == "PUT").cloned().unwrap();
        assert_eq!((put.2.as_ref().unwrap()["merge_method"].clone(), put.2.as_ref().unwrap()["sha"].clone()), (json!("squash"), json!("abc123")));
        cleanup(&w);
    }

    #[tokio::test]
    async fn merge_is_refused_while_the_team_is_unconfirmed_or_a_decision_waits() {
        let (w, id, _) = world("mergegate", true).await;
        let ok = json!({ "check_runs": [{ "name": "build", "status": "completed", "conclusion": "success", "html_url": "u" }] });
        let calls = pretend(&w, ok);
        let go = |body: Value| prs_merge(st(&w), user(), UrlPath((id.clone(), "7".into())), Json(body));
        // All clear: it merges.
        assert!(go(json!({ "method": "merge", "confirm": 7 })).await.is_ok());
        assert!(merged(&calls));
        calls.lock().unwrap().clear();
        // Team not confirmed.
        let c = Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap();
        c.execute("UPDATE vc_projects SET roles_confirmed = 0", []).unwrap();
        let m = words(go(json!({ "method": "merge", "confirm": 7 })).await);
        assert!(m.contains("Confirm your team first"), "{m}");
        // A pending decision.
        c.execute("UPDATE vc_projects SET roles_confirmed = 1", []).unwrap();
        c.execute("INSERT INTO vc_decisions (id, project_id, kind, title, status, created) VALUES ('d1', ?, 'change', 'Button', 'pending', 5)", [&id]).unwrap();
        let m = words(go(json!({ "method": "merge", "confirm": 7 })).await);
        assert!(m.contains("1 change is waiting for your decision."), "{m}");
        assert!(!merged(&calls));
        assert!(go(json!({ "method": "merge", "confirm": 7, "override": true })).await.is_ok());
        assert!(merged(&calls));
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_bot_cannot_merge_and_naming_one_in_the_request_changes_nothing() {
        let (w, id, _) = world("mergebuilder", true).await;
        let calls = pretend(&w, json!({ "check_runs": [] }));
        let builder = w.app.db.create_bot("Bo", "#fff", "bean", "none", None, false).id;
        // A Bot's own token is refused, whatever it says.
        let r = prs_merge(st(&w), Extension(Caller::Bot), UrlPath((id.clone(), "7".into())), Json(json!({ "method": "squash", "confirm": 7 }))).await;
        assert_eq!(code_of(r), 403);
        assert!(!merged(&calls));
        // The old `as_bot` field is gone: it is ignored, and the person's own tap merges.
        assert!(prs_merge(st(&w), user(), UrlPath((id.clone(), "7".into())), Json(json!({ "method": "squash", "confirm": 7, "as_bot": builder }))).await.is_ok());
        assert!(merged(&calls));
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_waiting_card_shows_githubs_own_facts_read_fresh_and_says_so_when_it_cannot_read() {
        let (w, id, repo) = world("facts", true).await;
        let calls = pretend(&w, json!({ "check_runs": [{ "name": "build", "status": "completed", "conclusion": "failure", "html_url": "https://x/1" }] }));
        let act = json!({ "type": "merge", "args": { "n": 7, "method": "squash" } });
        // The Bot's own title says something else; the facts come from GitHub.
        let d = code::add_decision(&w.app, &id, "merge", "Totally safe tiny tweak", "only one file", "", Some(&act)).unwrap();
        let did = d["id"].as_str().unwrap().to_string();
        let f = |w: &W, did: &str| decision_facts(st(w), user(), UrlPath(did.to_string()), Query(HashMap::new()));
        let r = f(&w, &did).await.unwrap().0;
        assert_eq!((r["ok"].clone(), r["title"].clone(), r["from"].clone(), r["to"].clone()), (json!(true), json!("Add the button"), json!("bot/button"), json!("main")));
        assert_eq!(r["files"], 3, "GitHub's own count");
        assert_eq!((r["checks"]["state"].clone(), r["checks"]["failing"].clone()), (json!("failing"), json!(["build"])));
        assert!(!merged(&calls), "reading changes nothing");
        // Read again when the card is drawn again: a changed title is a changed answer.
        fake_gh(&w, |_, p, _| {
            let path = p.split('?').next().unwrap();
            if path == "/repos/rob/site/pulls/7" { Ok(json!({ "number": 7, "title": "Renamed", "state": "open", "head": { "ref": "bot/b2", "sha": "" }, "base": { "ref": "main" } })) } else { Err(ApiError(StatusCode::NOT_FOUND, "no".into())) }
        });
        let r = f(&w, &did).await.unwrap().0;
        assert_eq!((r["title"].clone(), r["files"].clone(), r["checks"]["state"].clone()), (json!("Renamed"), Value::Null, json!("none")), "no number when GitHub gave none");
        // GitHub unreachable: a plain note, and no invented title or number.
        fake_gh(&w, |_, _, _| Err(ApiError(StatusCode::BAD_GATEWAY, "down".into())));
        let r = f(&w, &did).await.unwrap().0;
        assert_eq!((r["ok"].clone(), r["note"].clone()), (json!(false), json!("Could not read it. Check before you approve.")));
        assert!(r.get("title").is_none() && r.get("files").is_none());
        // Undo: the commit's own subject line and the files it changed, from git.
        std::fs::write(repo.join("keep.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(repo.join("extra.txt"), "x\n").unwrap();
        sh(&repo, &["add", "."]);
        sh(&repo, &["commit", "--quiet", "-m", "Add the third line"]);
        let sha = String::from_utf8(std::process::Command::new("git").args(["rev-parse", "HEAD"]).current_dir(&repo).output().unwrap().stdout).unwrap().trim().to_string();
        let u = code::add_decision(&w.app, &id, "revert", "Harmless", "", "", Some(&json!({ "type": "revert", "args": { "sha": sha } }))).unwrap();
        let r = f(&w, u["id"].as_str().unwrap()).await.unwrap().0;
        assert_eq!((r["ok"].clone(), r["subject"].clone(), r["files"].clone(), r["short"].clone()), (json!(true), json!("Add the third line"), json!(2), json!(&sha[..7])));
        // A deploy that went to a branch.
        let hid = code_env::record_deploy(&w.app, &id, "github", "done", "https://github.com/rob/site/tree/vectocode/site-20260101-000000", "").unwrap();
        let g = code::add_decision(&w.app, &id, "rollback", "Back", "", "", Some(&json!({ "type": "rollback", "args": { "history_id": hid } }))).unwrap();
        let r = f(&w, g["id"].as_str().unwrap()).await.unwrap().0;
        assert_eq!((r["ok"].clone(), r["branch"].clone()), (json!(true), json!("vectocode/site-20260101-000000")));
        // A plain card has nothing to read. Only the person reads; a missing card is a 404.
        assert_eq!(f(&w, "nope").await.map(|_| ()).map_err(|e| e.0.as_u16()), Err(404));
        assert_eq!(decision_facts(st(&w), Extension(Caller::Bot), UrlPath(did.clone()), Query(HashMap::new())).await.map(|_| ()).map_err(|e| e.0.as_u16()), Err(403));
        cleanup(&w);
    }

    #[tokio::test]
    async fn merge_refuses_drafts_closed_and_clashing_pull_requests_even_when_overridden() {
        let (w, id, _) = world("mergeodd", true).await;
        for (patch, why) in [(json!({ "draft": true }), "draft"), (json!({ "state": "closed" }), "closed"), (json!({ "merged": true }), "already merged"), (json!({ "mergeable": false }), "clashes")] {
            let calls: Calls = Arc::new(Mutex::new(vec![]));
            let c2 = calls.clone();
            FAKE_GH.lock().unwrap().retain(|(d, _)| d != &w.app.cfg.data_dir);
            fake_gh(&w, move |m, p, b| {
                c2.lock().unwrap().push((m.into(), p.into(), b));
                let mut pr = json!({ "number": 7, "state": "open", "draft": false, "merged": false, "merged_at": null, "mergeable": true, "head": { "sha": "abc123" } });
                for (k, v) in patch.as_object().unwrap() {
                    pr[k] = v.clone();
                }
                Ok(pr)
            });
            let e = prs_merge(st(&w), user(), UrlPath((id.clone(), "7".into())), Json(json!({ "method": "squash", "confirm": 7, "override": true }))).await;
            assert_eq!(code_of(e), 409, "{why}");
            assert!(!merged(&calls), "{why}");
        }
        cleanup(&w);
    }

    #[tokio::test]
    async fn checks_are_summed_up_and_say_so_when_there_are_none() {
        let (w, id, _) = world("checks", true).await;
        let ok = json!({ "check_runs": [{ "name": "build", "status": "completed", "conclusion": "success", "html_url": "https://x/b" }, { "name": "e2e", "status": "in_progress", "conclusion": null, "html_url": "https://x/e" }] });
        let _ = pretend(&w, ok);
        let c = checks_get(st(&w), ru(), pid(&id), q(&[("ref", "abc123")])).await.unwrap().0;
        assert_eq!(c["state"], "running");
        assert_eq!(c["checks"][0], json!({ "name": "build", "state": "passing", "link": "https://x/b" }));
        FAKE_GH.lock().unwrap().retain(|(d, _)| d != &w.app.cfg.data_dir);
        fake_gh(&w, |_, _, _| Ok(json!({ "total_count": 0, "check_runs": [] })));
        let c = checks_get(st(&w), ru(), pid(&id), q(&[("ref", "abc123")])).await.unwrap().0;
        assert_eq!((c["state"].clone(), c["note"].clone()), (json!("none"), json!("No checks yet.")));
        FAKE_GH.lock().unwrap().retain(|(d, _)| d != &w.app.cfg.data_dir);
        fake_gh(&w, |_, _, _| Err(ApiError(StatusCode::CONFLICT, "GitHub said: Resource not accessible by integration".into())));
        let c = checks_get(st(&w), ru(), pid(&id), q(&[("ref", "abc123")])).await.unwrap().0;
        assert_eq!(c["state"], "unknown", "GitHub not sharing checks is not a failure");
        assert_eq!(code_of(checks_get(st(&w), ru(), pid(&id), q(&[("ref", "--x")])).await), 400);
        // HEAD means the working copy's own latest commit.
        assert_eq!(checks_get(st(&w), ru(), pid(&id), q(&[])).await.unwrap().0["ref"], "HEAD");
        cleanup(&w);
    }

    // ----- Go back

    pub(crate) fn history_row(w: &W, id: &str, target: &str, status: &str, url: &str) -> String {
        code_env::record_deploy(&w.app, id, target, status, url, "").unwrap()
    }

    #[tokio::test]
    async fn going_back_pushes_the_earlier_version_to_a_new_branch_and_writes_history() {
        let (w, id, repo) = world("goback", true).await;
        let log: PushLog = Arc::new(Mutex::new(vec![]));
        FAKE_PUSH.lock().unwrap().push((w.app.cfg.data_dir.clone(), log.clone()));
        // The fake push is the copy way's: these tests go back the copy way (the main-line way is tested in code_land_tests.rs).
        code_env::way_save(&w.app, &id, super::super::code_land::Way::Copy).unwrap();
        // Version one went out on a branch; then the work moved on.
        sh(&repo, &["branch", "vectocode/site-1", "HEAD"]);
        let v1 = git_text(&repo, &["rev-parse", "HEAD"]).await.unwrap();
        std::fs::write(repo.join("keep.txt"), "later work\n").unwrap();
        sh(&repo, &["commit", "--quiet", "-am", "later"]);
        let head = git_text(&repo, &["rev-parse", "HEAD"]).await.unwrap();
        let hid = history_row(&w, &id, "github", "done", "https://github.com/rob/site/tree/vectocode/site-1");
        let r = rollback(st(&w), user(), pid(&id), Json(json!({ "history_id": hid }))).await.unwrap().0;
        let branch = r["branch"].as_str().unwrap().to_string();
        assert!(branch.starts_with("vectocode/go-back-site-"), "{branch}");
        let pushed = log.lock().unwrap().clone();
        assert_eq!(pushed.len(), 1);
        assert_eq!((pushed[0].0.as_str(), pushed[0].1.as_str()), ("rob/site", branch.as_str()));
        // The new commit has version one's files, sits on top of where the work was, and nothing was rewritten.
        let new = &pushed[0].2;
        assert_eq!(git_text(&repo, &["show", &format!("{new}:keep.txt")]).await.unwrap(), "one\ntwo");
        assert_eq!(git_text(&repo, &["rev-parse", &format!("{new}^")]).await.unwrap(), head);
        assert_eq!(git_text(&repo, &["rev-parse", "HEAD"]).await.unwrap(), head, "the working branch did not move");
        assert_eq!(git_text(&repo, &["rev-parse", "vectocode/site-1"]).await.unwrap(), v1);
        // It is in the history, and the build log says so.
        let h = code_env::history(&w.app, &id);
        assert_eq!(h[0]["id"], r["id"]);
        assert!(h[0]["url"].as_str().unwrap().ends_with(&branch));
        let l = logs_get(st(&w), ru(), pid(&id), q(&[("kind", "build")])).await.unwrap().0;
        assert!(l["text"].as_str().unwrap().contains("Went back to an earlier version"));
        // The default branch is never a target, and a failed push is written down as failed.
        assert_ne!(branch, "main");
        cleanup(&w);
    }

    #[tokio::test]
    async fn going_back_refuses_what_it_cannot_do_in_plain_words() {
        let (w, id, repo) = world("gobackno", true).await;
        let log: PushLog = Arc::new(Mutex::new(vec![]));
        FAKE_PUSH.lock().unwrap().push((w.app.cfg.data_dir.clone(), log.clone()));
        // The fake push is the copy way's: these tests go back the copy way (the main-line way is tested in code_land_tests.rs).
        code_env::way_save(&w.app, &id, super::super::code_land::Way::Copy).unwrap();
        let go = |h: &str| rollback(st(&w), user(), pid(&id), Json(json!({ "history_id": h })));
        assert_eq!(code_of(go("").await), 400);
        assert_eq!(code_of(go("nope").await), 404);
        for t in ["vercel", "railway", "render"] {
            let h = history_row(&w, &id, t, "done", "https://x.example/d");
            let m = words(go(&h).await);
            assert!(m.contains("not connected") && m.contains("Apps"), "{t}: {m}");
        }
        let failed = history_row(&w, &id, "github", "failed", "");
        assert_eq!(words(go(&failed).await), "Only a version that went out can be gone back to.");
        let odd = history_row(&w, &id, "github", "done", "https://evil.example/rob/site/tree/vectocode/x");
        assert_eq!(words(go(&odd).await), "This version has no working copy to go back to.");
        let main = history_row(&w, &id, "github", "done", "https://github.com/rob/site/tree/main");
        assert_eq!(code_of(go(&main).await), 409, "only a branch VectoCode made can be gone back to");
        let gone = history_row(&w, &id, "github", "done", "https://github.com/rob/site/tree/vectocode/site-gone");
        assert_eq!(words(go(&gone).await), "That version is no longer in the working copy.");
        let c = Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap();
        c.execute("INSERT INTO deploy_history (id, project_id, target, status, created) VALUES ('busy', ?, 'github', 'working', ?)", params![id, crate::db::now()]).unwrap();
        sh(&repo, &["branch", "vectocode/site-ok", "HEAD"]);
        let ok = history_row(&w, &id, "github", "done", "https://github.com/rob/site/tree/vectocode/site-ok");
        assert_eq!(words(go(&ok).await), "A deploy is already running for this project.");
        assert!(log.lock().unwrap().is_empty(), "nothing was pushed by any refusal");
        cleanup(&w);
    }

    #[tokio::test]
    async fn previews_list_pages_decisions_and_deploys() {
        let (w, id, _) = world("previews", true).await;
        let c = Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap();
        c.execute("INSERT INTO vc_decisions (id, project_id, kind, title, preview_url, status, created) VALUES ('d1', ?, 'design', 'Hero', 'https://preview.example/hero', 'pending', 5)", [&id]).unwrap();
        history_row(&w, &id, "github", "done", "https://github.com/rob/site/tree/vectocode/site-1");
        let r = previews(st(&w), ru(), pid(&id)).await.unwrap().0;
        let kinds: Vec<&str> = r["previews"].as_array().unwrap().iter().map(|p| p["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, vec!["static", "decision", "deploy"]);
        cleanup(&w);
    }

    // ----- Terminal

    #[tokio::test]
    async fn the_terminal_runs_in_the_copy_with_a_clean_environment() {
        // The pretend-GitHub tests read VAULT_KEY_FILE for every pass, so wait for them.
        let _pretend = crate::features::github::PRETEND_GITHUB.lock().await;
        let (w, id, repo) = world("term", true).await;
        // Things the server has in its own environment must not reach the command.
        unsafe {
            std::env::set_var("VAULT_KEY_FILE", "/secret/vault");
            std::env::set_var("AUTH_PASSWORD", "server-password-1");
            std::env::set_var("BOT_TOKEN", "server-token-1");
            std::env::set_var("SOME_API_TOKEN", "server-token-2");
        }
        let r = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": "pwd; env; echo oops >&2" }))).await.unwrap().0;
        let out = r["output"].as_str().unwrap();
        assert!(out.contains(repo.file_name().unwrap().to_str().unwrap()) && out.contains("repo"), "{out}");
        assert!(out.contains("oops"), "errors are in the output too");
        for leak in ["VAULT", "AUTH_PASSWORD", "BOT_TOKEN", "SOME_API_TOKEN", "server-password-1", "server-token"] {
            assert!(!out.contains(leak), "{leak} leaked: {out}");
        }
        assert_eq!(r["exit"], 0);
        assert!(r["note"].as_str().unwrap().starts_with("Runs one command at a time, starting in the working copy."));
        // A failing command says its exit code; the line stays one argument (no second command sneaks in).
        let r = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": "exit 3" }))).await.unwrap().0;
        assert_eq!(r["exit"], 3);
        // It is written to the history, newest first.
        let h = terminal_history(st(&w), user(), pid(&id)).await.unwrap().0;
        assert_eq!(h["history"][0]["cmd"], "exit 3");
        assert_eq!(h["history"].as_array().unwrap().len(), 2);
        for bad in [json!({}), json!({ "cmd": "   " }), json!({ "cmd": "a".repeat(4001) }), json!({ "cmd": "echo \u{0}" })] {
            assert_eq!(code_of(terminal_run(st(&w), user(), pid(&id), Json(bad)).await), 400);
        }
        cleanup(&w);
    }

    #[tokio::test]
    async fn the_terminal_hides_secrets_in_output_and_history_and_honours_where_it_runs() {
        let (w, id, _) = world("termsecret", true).await;
        let sealed = crate::features::passwords::seal(&[7u8; 32], &format!("vc:{id}:API_KEY"), b"swordfish-12345");
        let _ = code_env::record_deploy(&w.app, &id, "github", "done", "", "");
        let c = Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap();
        c.execute("INSERT INTO secrets (project_id, name, sealed, updated) VALUES (?, 'API_KEY', ?, 1)", params![id, sealed]).unwrap();
        c.execute("INSERT INTO env_settings (project_id, data) VALUES (?, ?)", params![id, json!({ "environment": { "network": "none", "vars": [{ "name": "GREETING", "value": "hello" }] } }).to_string()]).unwrap();
        drop(c);
        let r = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": "echo \"key=$API_KEY greet=$GREETING\"; echo swordfish-12345; echo ghp_abcdefghijklmnopqrst" }))).await.unwrap().0;
        let out = r["output"].as_str().unwrap();
        assert!(out.contains("key=*** greet=hello"), "the command got the secret and the variable: {out}");
        assert!(!out.contains("swordfish-12345") && !out.contains("ghp_abcdef"), "{out}");
        assert!(r["note"].as_str().unwrap().contains("full shell as the app") && !r["note"].as_str().unwrap().to_lowercase().contains("sandbox"), "an honest note");
        let h = terminal_history(st(&w), user(), pid(&id)).await.unwrap().0.to_string();
        assert!(!h.contains("swordfish-12345") && !h.contains("ghp_abcdef"), "{h}");
        // A line that holds the secret itself is not kept as typed.
        let r = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": "echo swordfish-12345" }))).await.unwrap().0;
        assert_eq!(r["cmd"], "echo ***");
        // On the person's computer the terminal here is off.
        let c = Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap();
        c.execute("INSERT OR REPLACE INTO runs_on (project_id, place) VALUES (?, 'computer')", [&id]).unwrap();
        let m = words(terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": "echo hi" }))).await);
        assert!(m.contains("runs on your computer"), "{m}");
        cleanup(&w);
    }

    /// Saves a Network access choice the way the screen does (through the settings route).
    async fn choose_network(w: &W, id: &str, network: &str, allow: &[&str]) {
        code_env::settings_patch(st(w), user(), pid(id), Json(json!({ "environment": { "network": network, "allow": allow } }))).await.unwrap();
    }

    #[tokio::test]
    async fn the_one_command_terminal_obeys_network_access_and_says_so() {
        let (w, id, _) = world("termnet", true).await;
        let ifaces = "cat /proc/net/dev | tail -n +3 | cut -d: -f1 | tr -d ' ' | tr '\\n' ','";
        // Never chosen: Full, as before.
        let r = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": ifaces }))).await.unwrap().0;
        assert!(r["note"].as_str().unwrap().contains("Network access is Full"), "{r}");
        if let Err(why) = super::super::netwall::probe() {
            eprintln!("SKIPPED: this machine cannot build private network rooms ({why}).");
            return;
        }
        // None: a room with only its own loopback; the note says so.
        choose_network(&w, &id, "none", &[]).await;
        let r = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": ifaces }))).await.unwrap().0;
        assert_eq!(r["output"].as_str().unwrap().trim(), "lo,", "{r}");
        assert!(r["note"].as_str().unwrap().contains("Network access is None") && r["note"].as_str().unwrap().contains("full shell as the app"), "{r}");
        assert_eq!(r["exit"], 0);
        // Limited: the proxy words are set, the room is the same, the note names the sites.
        choose_network(&w, &id, "limited", &["Example.com"]).await;
        let r = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": format!("{ifaces}; echo; echo $HTTPS_PROXY") }))).await.unwrap().0;
        assert!(r["output"].as_str().unwrap().starts_with("lo,") && r["output"].as_str().unwrap().contains("http://127.0.0.1:3128"), "{r}");
        assert!(r["note"].as_str().unwrap().contains("can reach only example.com"), "{r}");
        // Back to Full: no proxy words are set.
        choose_network(&w, &id, "full", &[]).await;
        let r = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": "echo [$HTTPS_PROXY]" }))).await.unwrap().0;
        assert_eq!(r["output"].as_str().unwrap().trim(), "[]");
        cleanup(&w);
    }

    #[tokio::test]
    async fn the_terminal_stops_at_the_time_limit_and_caps_its_output_and_runs_one_at_a_time() {
        let (w, id, _) = world("termcap", true).await;
        // Output over 256 KB is cut and says so; the command is stopped.
        let r = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": "yes aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" }))).await.unwrap().0;
        assert_eq!(r["truncated"], true);
        assert!(r["output"].as_str().unwrap().len() <= TERM_OUT);
        // The slot is free again afterwards.
        assert!(Slot::take(&w.app, &id).is_some());
        // One at a time: while a slot is held, another command is refused and nothing runs.
        let held = Slot::take(&w.app, &id).unwrap();
        let e = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": "touch ran.txt" }))).await;
        assert_eq!(code_of(e), 409);
        drop(held);
        assert!(!w.dir.join("data/code/0123456789ab/repo/ran.txt").exists());
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_command_that_runs_too_long_is_stopped() {
        let (w, id, _) = world("termslow", true).await;
        TEST_SECS.lock().unwrap().push((w.app.cfg.data_dir.clone(), 1));
        let t = std::time::Instant::now();
        let r = terminal_run(st(&w), user(), pid(&id), Json(json!({ "cmd": "echo started; sleep 30; echo never" }))).await.unwrap().0;
        assert!(t.elapsed() < Duration::from_secs(15));
        assert_eq!(r["timed_out"], true);
        assert!(r["output"].as_str().unwrap().contains("started") && !r["output"].as_str().unwrap().contains("never"));
        assert!(Slot::take(&w.app, &id).is_some(), "the slot is free again");
        cleanup(&w);
    }

    #[tokio::test]
    async fn git_gets_a_time_limit_too() {
        let (w, _id, repo) = world("gitslow", true).await;
        let e = git(&repo, &["rev-list", "--all"], 1_000, 60).await;
        assert!(e.is_ok());
        // A fake slow git is not needed: the same timer wraps every call, and the output cap cuts a long answer.
        let big = (0..20_000).map(|i| format!("line {i}\n")).collect::<String>();
        std::fs::write(repo.join("big.txt"), &big).unwrap();
        sh(&repo, &["add", "."]);
        sh(&repo, &["commit", "--quiet", "-m", "big"]);
        let out = git(&repo, &["show", "HEAD:big.txt"], 1000, 60).await.unwrap();
        assert!(out.cut && out.bytes.len() == 1000);
        cleanup(&w);
    }

    // ----- Cost per run

    #[tokio::test]
    async fn runs_and_cost_come_from_the_team_bots_activity() {
        let (w, id, _) = world("runs", true).await;
        // No team chat yet: an empty list, not an error.
        assert_eq!(runs_usage(st(&w), ru(), pid(&id)).await.unwrap().0, json!([]));
        let bea = w.app.db.create_bot("Bea", "#fff", "bean", "none", None, false).id;
        let stranger = w.app.db.create_bot("Zed", "#fff", "bean", "none", None, false).id;
        w.app.db.with(|c| c.execute("INSERT INTO group_members (group_id, bot_id) VALUES ('g1', ?)", [&bea]).ok());
        let c = Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap();
        c.execute("UPDATE vc_projects SET group_id = 'g1' WHERE id = ?", [&id]).unwrap();
        let now = crate::db::now();
        w.app.db.with(|c| {
            c.execute("INSERT INTO activity (bot_id, kind, text, ref, at) VALUES (?, 'task_started', 'Started: x', '5', ?)", params![bea, now + 1000]).unwrap();
            c.execute("INSERT INTO activity (bot_id, kind, text, ref, at, cost_usd, ms) VALUES (?, 'task_done', 'Finished', '5', ?, 0.456, 4000)", params![bea, now + 5000]).unwrap();
            c.execute("INSERT INTO activity (bot_id, kind, text, ref, at) VALUES (?, 'task_failed', 'Stopped: boom ghp_abcdefghijklmnopqrst', '6', ?)", params![bea, now + 6000]).unwrap();
            // Another Bot's run is not this team's.
            c.execute("INSERT INTO activity (bot_id, kind, text, ref, at, cost_usd) VALUES (?, 'task_done', 'Finished', '9', ?, 9.0)", params![stranger, now + 5000]).unwrap();
            c.execute("INSERT INTO usage (bot_id, provider, input_tokens, output_tokens, cost_usd, at) VALUES (?, 'claude', 100, 50, 0.456, ?)", params![bea, now + 3000]).unwrap();
        });
        let r = runs_usage(st(&w), ru(), pid(&id)).await.unwrap().0;
        let rows = r.as_array().unwrap();
        assert_eq!(rows.len(), 2, "{r}");
        let done = rows.iter().find(|x| x["cost"] == 0.46).expect("the paid run");
        assert_eq!((done["bot"].clone(), done["tokens"].clone(), done["started"].clone(), done["finished"].clone()), (json!("Bea"), json!(150), json!(now + 1000), json!(now + 5000)));
        // The run log shows the team's lines and hides the token.
        let l = logs_get(st(&w), ru(), pid(&id), q(&[("kind", "run")])).await.unwrap().0;
        let text = l["text"].as_str().unwrap();
        assert!(text.contains("Bea: Started: x") && text.contains("Bea: Finished") && !text.contains("Zed") && !text.contains("ghp_abcdef"), "{text}");
        assert!(l["lines"].as_array().unwrap().iter().any(|x| x["level"] == "error"));
        cleanup(&w);
    }

    // ----- Bots may read, never write

    /// A Bot with a role (or none) in the project `p1`.
    pub(crate) fn team_bot(w: &W, name: &str, roles: &[&str]) -> String {
        let id = w.app.db.create_bot(name, "#fff", "bean", "none", None, false).id;
        let c = Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap();
        for r in roles {
            c.execute("INSERT INTO vc_roles (project_id, role, bot_id) VALUES ('p1', ?, ?)", params![r, id]).unwrap();
        }
        id
    }

    fn from(id: &str) -> Reader {
        Reader { caller: Caller::Bot, from: Some(id.to_string()) }
    }

    #[tokio::test]
    async fn a_bot_on_the_team_may_read_and_nothing_else() {
        let (w, id, _) = world("botread", true).await;
        let builder = team_bot(&w, "Bea", &["builder"]);
        let stranger = team_bot(&w, "Sam", &[]);
        // Without saying who it is, or from outside the team: no.
        assert_eq!(code_of(git_branches(st(&w), rb(), pid(&id)).await), 403);
        assert_eq!(code_of(git_branches(st(&w), from("nobody"), pid(&id)).await), 403);
        assert_eq!(words(git_branches(st(&w), from(&stranger), pid(&id)).await), "This Bot is not on this project's team.");
        // On the team by a role: every read works.
        assert_eq!(code_of(git_branches(st(&w), from(&builder), pid(&id)).await), 200);
        assert_eq!(code_of(git_log(st(&w), from(&builder), pid(&id), q(&[])).await), 200);
        assert_eq!(code_of(files_tree(st(&w), from(&builder), pid(&id), q(&[])).await), 200);
        assert_eq!(code_of(files_read(st(&w), from(&builder), pid(&id), q(&[("path", "keep.txt")])).await), 200);
        assert_eq!(code_of(previews(st(&w), from(&builder), pid(&id)).await), 200);
        assert_eq!(code_of(logs_get(st(&w), from(&builder), pid(&id), q(&[("kind", "build")])).await), 200);
        assert_eq!(code_of(runs_usage(st(&w), from(&builder), pid(&id)).await), 200);
        assert_eq!(code_of(deploy_history(st(&w), from(&builder), pid(&id)).await), 200);
        assert_eq!(code_of(search(st(&w), from(&builder), pid(&id), q(&[("q", "two")])).await), 200);
        // Still no keys or passwords, and an unknown project is 404.
        std::fs::write(w.dir.join("data/code/0123456789ab/repo/.env"), "K=1\n").unwrap();
        assert_eq!(code_of(files_read(st(&w), from(&builder), pid(&id), q(&[("path", ".env")])).await), 403);
        assert_eq!(code_of(git_branches(st(&w), from(&builder), pid("nope")).await), 404);
        // On the team through the team chat only.
        let chatter = team_bot(&w, "Cy", &[]);
        w.app.db.with(|c| {
            c.execute("INSERT INTO group_chats (id, name, lead_bot, created_at, updated_at) VALUES ('g9', 'T', ?, 1, 1)", [&builder]).unwrap();
            c.execute("INSERT INTO group_members (group_id, bot_id) VALUES ('g9', ?), ('g9', ?)", [&builder, &chatter]).unwrap();
        });
        Connection::open(w.dir.join("data").join("vectocode.sqlite")).unwrap().execute("UPDATE vc_projects SET group_id = 'g9' WHERE id = 'p1'", []).unwrap();
        assert_eq!(code_of(git_branches(st(&w), from(&chatter), pid(&id)).await), 200);
        // Every write is still the person's: a Bot's token gets 403 even for a team member.
        let b = || bot();
        assert_eq!(code_of(git_revert(st(&w), b(), pid(&id), Json(json!({ "sha": "abcdef1", "from": builder }))).await), 403);
        assert_eq!(code_of(prs_merge(st(&w), b(), UrlPath((id.clone(), "1".into())), Json(json!({ "confirm": 1, "from": builder }))).await), 403);
        assert_eq!(code_of(rollback(st(&w), b(), pid(&id), Json(json!({ "history_id": "x", "from": builder }))).await), 403);
        assert_eq!(code_of(files_write(st(&w), b(), pid(&id), Json(json!({ "path": "keep.txt", "text": "x", "base_sha": "", "from": builder }))).await), 403);
        assert_eq!(code_of(terminal_run(st(&w), b(), pid(&id), Json(json!({ "cmd": "echo hi", "from": builder }))).await), 403);
        cleanup(&w);
    }

    #[tokio::test]
    async fn who_is_asking_is_read_from_the_from_word_in_the_address() {
        use axum::extract::FromRequestParts;
        let (w, _, _) = world("fromword", false).await;
        let parse = |uri: String, caller: Caller| {
            let (mut parts, _) = axum::http::Request::builder().uri(uri).extension(caller).body(()).unwrap().into_parts();
            let app = w.app.clone();
            async move { Reader::from_request_parts(&mut parts, &app).await.map(|r| (r.caller, r.from)).map_err(|e| e.0.as_u16()) }
        };
        assert_eq!(parse("/x?from=abc12&q=1".into(), Caller::Bot).await, Ok((Caller::Bot, Some("abc12".into()))));
        assert_eq!(parse("/x?q=1&from=ab-c_d".into(), Caller::Bot).await, Ok((Caller::Bot, Some("ab-c_d".into()))));
        assert_eq!(parse("/x".into(), Caller::User).await, Ok((Caller::User, None)));
        // Odd words are not an identity at all.
        assert_eq!(parse("/x?from=a%20b".into(), Caller::Bot).await, Ok((Caller::Bot, None)));
        assert_eq!(parse("/x?from=../../etc".into(), Caller::Bot).await, Ok((Caller::Bot, None)));
        assert_eq!(parse(format!("/x?from={}", "a".repeat(65)), Caller::Bot).await, Ok((Caller::Bot, None)));
        // No sign-in at all is refused.
        let (mut parts, _) = axum::http::Request::builder().uri("/x").body(()).unwrap().into_parts();
        assert_eq!(Reader::from_request_parts(&mut parts, &w.app).await.map(|_| ()).map_err(|e| e.0.as_u16()), Err(401));
        cleanup(&w);
    }

    // ----- Code search

    #[tokio::test]
    async fn search_finds_lines_with_caps_and_never_in_secret_files_or_with_tricks() {
        let (w, id, repo) = world("search", true).await;
        std::fs::write(repo.join(".env"), "TWO=secret-two\n").unwrap();
        std::fs::write(repo.join("prod.env"), "two\n").unwrap();
        std::fs::write(repo.join(".env.example"), "two=\n").unwrap();
        std::fs::create_dir_all(repo.join("aaa")).unwrap();
        std::fs::write(repo.join("aaa").join("long.txt"), format!("two {}\n", "x".repeat(500))).unwrap();
        let many: String = (0..60).map(|i| format!("two line {i}\n")).collect();
        for n in 0..6 {
            std::fs::write(repo.join(format!("many{n}.txt")), &many).unwrap();
        }
        sh(&repo, &["add", "-A", "-f"]);
        sh(&repo, &["commit", "--quiet", "-m", "more"]);
        let r = search(st(&w), ru(), pid(&id), q(&[("q", "TWO")])).await.unwrap().0;
        let paths: Vec<&str> = r["hits"].as_array().unwrap().iter().map(|h| h["path"].as_str().unwrap()).collect();
        assert!(paths.contains(&"keep.txt") && paths.contains(&".env.example") && paths.contains(&"aaa/long.txt"), "{paths:?}");
        assert!(!paths.contains(&".env") && !paths.contains(&"prod.env"), "secret-looking files are never searched: {paths:?}");
        let keep = r["hits"].as_array().unwrap().iter().find(|h| h["path"] == "keep.txt").unwrap();
        assert_eq!((keep["line"].clone(), keep["text"].clone()), (json!(2), json!("two")));
        // Lines are cut at 200 characters; hits at 200.
        let long = r["hits"].as_array().unwrap().iter().find(|h| h["path"] == "aaa/long.txt").unwrap();
        assert_eq!(long["text"].as_str().unwrap().chars().count(), 200);
        assert_eq!(r["hits"].as_array().unwrap().len(), 200);
        assert_eq!(r["truncated"], true);
        // The words are looked up as plain text, never as an option or a pattern.
        for term in ["--open-files-in-pager=sh", "-e", ".*", "a\\(b", "$(touch pwned)"] {
            let r = search(st(&w), ru(), pid(&id), q(&[("q", term)])).await.unwrap().0;
            assert!(r["hits"].as_array().unwrap().is_empty(), "{term}: {r}");
        }
        assert!(!repo.join("pwned").exists());
        // Nothing found is an answer, not an error; bad input is refused.
        let none = search(st(&w), ru(), pid(&id), q(&[("q", "zzzzqqq")])).await.unwrap().0;
        assert_eq!((none["hits"].clone(), none["note"].clone()), (json!([]), json!("Nothing found.")));
        for bad in ["", "   ", &"x".repeat(201), "a\nb", "a\0b"] {
            assert_eq!(code_of(search(st(&w), ru(), pid(&id), q(&[("q", bad)])).await), 400, "{bad:?}");
        }
        assert_eq!(code_of(search(st(&w), rb(), pid(&id), q(&[("q", "two")])).await), 403);
        assert_eq!(code_of(search(st(&w), ru(), pid("nope"), q(&[("q", "two")])).await), 404);
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_bot_searching_never_sees_a_line_of_a_key_that_spans_lines() {
        let (w, id, repo) = world("searchpem", true).await;
        let bea = team_bot(&w, "Bea", &["builder"]);
        let pem = "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\nKcwggSjAgEAAoIBAQC7VJTUt9Us8cKj\n-----END PRIVATE KEY-----";
        let _ = code_env::secret_names(&w.app, &id); // opens the store and makes its tables
        let sealed = crate::features::passwords::seal(&[7u8; 32], &format!("vc:{id}:PEM_KEY"), pem.as_bytes());
        Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap().execute("INSERT OR REPLACE INTO secrets (project_id, name, sealed, updated) VALUES (?, 'PEM_KEY', ?, 1)", params![id, sealed]).unwrap();
        std::fs::write(repo.join("notes.txt"), format!("{pem}\n")).unwrap();
        sh(&repo, &["add", "."]);
        sh(&repo, &["commit", "--quiet", "-m", "notes"]);
        let bot = Reader { caller: Caller::Bot, from: Some(bea) };
        let r = search(st(&w), bot, pid(&id), q(&[("q", "MIIEvQ")])).await.unwrap().0;
        let hits = r["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 1, "{r}");
        assert_eq!(hits[0]["text"], "***", "{r}");
        // The owner's search is unchanged (whole values only), so a line of the key is shown to the owner.
        let r = search(st(&w), ru(), pid(&id), q(&[("q", "MIIEvQ")])).await.unwrap().0;
        assert_eq!(r["hits"][0]["text"], "MIIEvQIBADANBgkqhkiG9w0BAQEFAASC", "{r}");
        cleanup(&w);
    }

    #[test]
    fn search_lines_are_filtered_and_redacted() {
        let raw = "a.txt\x001\x00hello ghp_abcdefghijklmnopqrstu\n.env\x002\x00KEY=1\n.git/config\x001\x00x\nsub/id_rsa\x001\x00x\n";
        let (hits, more) = parse_hits(raw, &[]);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert!(!hits[0]["text"].as_str().unwrap().contains("ghp_abcdefghij") && !more);
    }

    // ----- Preview link of a pull request

    #[tokio::test]
    async fn a_pull_request_shows_its_preview_from_deployment_statuses_or_says_none() {
        let (w, id, _) = world("preview", true).await;
        let _ = pretend(&w, json!({ "check_runs": [] }));
        // No deployment: a plain "No preview yet".
        let one = prs_show(st(&w), ru(), UrlPath((id.clone(), "7".into()))).await.unwrap().0;
        assert_eq!((one["preview"]["url"].clone(), one["preview"]["note"].clone()), (json!(null), json!("No preview yet.")));
        // A successful deployment status on the head commit (what Vercel posts).
        let calls: Calls = Arc::new(Mutex::new(vec![]));
        let c2 = calls.clone();
        fake_gh(&w, move |m, p, b| {
            c2.lock().unwrap().push((m.into(), p.into(), b));
            let path = p.split('?').next().unwrap();
            let pr = json!({ "number": 7, "title": "T", "state": "open", "draft": false, "mergeable": true, "user": { "login": "rob" }, "head": { "ref": "bot/b", "sha": "abc1234567" }, "base": { "ref": "main" } });
            match path {
                "/repos/rob/site/pulls" => Ok(json!([pr])),
                "/repos/rob/site/pulls/7" => Ok(pr),
                "/repos/rob/site/deployments" => Ok(json!([{ "id": 11 }])),
                "/repos/rob/site/deployments/11/statuses" => Ok(json!([{ "state": "success", "environment_url": "https://site-git-bot-b.vercel.app", "target_url": "https://vercel.com/inspect" }, { "state": "pending" }])),
                _ => Ok(json!({})),
            }
        });
        let one = prs_show(st(&w), ru(), UrlPath((id.clone(), "7".into()))).await.unwrap().0;
        assert_eq!((one["preview"]["url"].clone(), one["preview"]["source"].clone()), (json!("https://site-git-bot-b.vercel.app"), json!("deployment")));
        let l = prs_list(st(&w), ru(), pid(&id), q(&[])).await.unwrap().0;
        assert_eq!(l["prs"][0]["preview"]["url"], "https://site-git-bot-b.vercel.app");
        assert!(calls.lock().unwrap().iter().any(|(_, p, _)| p.contains("deployments?sha=abc1234567")));
        cleanup(&w);
    }

    #[tokio::test]
    async fn only_a_successful_https_preview_is_shown() {
        let (w, _, _) = world("preview2", true).await;
        let answer = Arc::new(Mutex::new(json!([])));
        let a2 = answer.clone();
        fake_gh(&w, move |_, p, _| {
            let path = p.split('?').next().unwrap();
            Ok(match path {
                "/repos/rob/site/deployments" => json!([{ "id": 1 }]),
                "/repos/rob/site/deployments/1/statuses" => a2.lock().unwrap().clone(),
                p if p.ends_with("/check-runs") => json!({ "check_runs": [{ "name": "Vercel Preview", "conclusion": "success", "details_url": "https://site-abc.vercel.app" }, { "name": "tests", "conclusion": "success", "details_url": "https://ci.example/1" }] }),
                _ => json!({}),
            })
        });
        let app = &w.app;
        let sha = "abc1234";
        // Failed, plain http, a javascript link and one with a space: none is shown. The check-run fallback is used.
        for s in [json!([{ "state": "failure", "environment_url": "https://x.example" }]), json!([{ "state": "success", "environment_url": "http://x.example" }]), json!([{ "state": "success", "environment_url": "javascript:alert(1)" }]), json!([{ "state": "success", "environment_url": "https://x.example/a b" }])] {
            *answer.lock().unwrap() = s;
            assert_eq!(preview_for(app, "rob/site", sha).await, Some(("https://site-abc.vercel.app".to_string(), "check")));
        }
        *answer.lock().unwrap() = json!([{ "state": "success", "environment_url": "", "target_url": "https://t.example/p" }]);
        assert_eq!(preview_for(app, "rob/site", sha).await, Some(("https://t.example/p".to_string(), "deployment")));
        assert_eq!(preview_for(app, "rob/site", "not a sha").await, None);
        assert_eq!(safe_https("https://a.example/x").as_deref(), Some("https://a.example/x"));
        assert_eq!(safe_https("ftp://a.example/x"), None);
        cleanup(&w);
    }

    // ----- Variables by scope in the terminal, and the clone address

    #[tokio::test]
    async fn the_terminal_gets_preview_and_both_but_not_live_only_values() {
        let (w, id, _) = world("scopeenv", true).await;
        let mut cur = code_env::saved_settings(&w.app, &id);
        code_env::apply_patch(
            &mut cur,
            &json!({ "environment": { "vars": [{ "name": "V_BOTH", "value": "b" }, { "name": "V_LIVE", "value": "l", "scope": "live" }, { "name": "V_PREV", "value": "p", "scope": "preview" }] } }),
        )
        .unwrap();
        // The env file is made by the first write.
        let _ = code_env::record_deploy(&w.app, &id, "github", "done", "", "");
        let c = Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap();
        c.execute("INSERT OR REPLACE INTO env_settings (project_id, data) VALUES (?, ?)", params![id, cur.to_string()]).unwrap();
        drop(c);
        let names: Vec<String> = terminal_env(&w.app, &id, &w.dir).into_iter().map(|(k, _)| k).collect();
        assert!(names.contains(&"V_BOTH".to_string()) && names.contains(&"V_PREV".to_string()) && !names.contains(&"V_LIVE".to_string()), "{names:?}");
        cleanup(&w);
    }

    #[test]
    fn the_project_shows_a_plain_clone_address_and_editor_links_without_a_token() {
        let (url, links) = code::editor_links("rob/site");
        assert_eq!(url, "https://github.com/rob/site.git");
        assert_eq!(links["vscode"], "vscode://vscode.git/clone?url=https://github.com/rob/site.git");
        assert_eq!(links["cursor"], "cursor://vscode.git/clone?url=https://github.com/rob/site.git");
        assert_eq!(links["clone_command"], "git clone https://github.com/rob/site.git");
        assert!(!links.to_string().contains('@'));
        for repo in ["", "bad", "a/b/c", "../x"] {
            assert_eq!(code::editor_links(repo), (Value::Null, Value::Null), "{repo}");
        }
    }
}
