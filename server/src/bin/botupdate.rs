//! `botupdate`: the helper behind the app's Install button. It runs as its own service (as root, apart from the build,
//! which runs as a separate build user that nothing else uses) so that the app itself never needs the power to replace itself.
//!
//!   botupdate run     do what is waiting in the inbox (the .path unit starts this)
//!   botupdate check   look at GitHub and write what is ready into status.json (a timer starts this)
//!   botupdate help
//!
//! An install: get the approved commit from GitHub, build it, try it on a COPY of the data, back the data up, stop the app,
//! swap the programs, start the app, check that it works and stays up. If anything after the stop goes wrong it puts the old
//! programs back (and the data too, if the old ones still will not start). Before the stop, a failure changes nothing.
//!
//! It never trusts the request it is given: it asks GitHub itself which commit is approved, refuses the never-install list,
//! and touches only the app's programs, the read-aloud worker and its own backups. It never touches the app's unit file,
//! the unit's drop-ins, the vault key, `deploy/install-memory.sh` or the laptop helper. See docs/updates.md.

#[path = "../update.rs"]
mod update;

use chrono::Utc;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use update::{Available, Request, Status};

// ---------------------------------------------------------------- settings

struct Cfg {
    dir: PathBuf,
    repo_url: String,
    git_ref: String,
    /// The user the app (and so every Bot) runs as. The trial app runs as this user too.
    app_user: String,
    /// A separate user that only builds. It owns the build folder and its own Rust tools; the app's user owns nothing there.
    build_user: String,
    build_home: String,
    build_path: String,
    /// Who must own the programs folder, the helper and its units (0 = root). Anyone else, or write access for others, stops the install.
    owner_uid: u32,
    unit_files: Vec<PathBuf>,
    max_per_day: usize,
    undo_days: i64,
    bin_dir: PathBuf,
    data_dir: PathBuf,
    backups: PathBuf,
    service: String,
    health_url: String,
    speech_dir: PathBuf,
    vault_cred: String,
    keep: usize,
    test_port: u16,
    min_free_mb: u64,
    health_secs: u64,
    stable_secs: u64,
    build_mins: u64,
    token_file: Option<PathBuf>,
    git: String,
    cargo: String,
    systemctl: String,
    tar: String,
}

fn env(key: &str, default: &str) -> String {
    std::env::var(key).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.to_string())
}

impl Cfg {
    fn from_env() -> Cfg {
        let app_user = std::env::var("UPDATE_APP_USER").unwrap_or_else(|_| "superbot".into());
        let build_user = std::env::var("UPDATE_BUILD_USER").unwrap_or_else(|_| "botbuild".into());
        let token_file = std::env::var("UPDATE_TOKEN_FILE").ok().filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| {
            std::env::var("CREDENTIALS_DIRECTORY").ok().map(|d| PathBuf::from(d).join("github_token"))
        });
        Cfg {
            dir: update::dir_from_env(),
            // No default: the address of the repository is set on the server (setup.sh asks for it).
            repo_url: env("UPDATE_REPO_URL", ""),
            git_ref: env("UPDATE_REF", "approved"),
            build_home: env("UPDATE_BUILD_HOME", &format!("/home/{build_user}")),
            build_path: env("UPDATE_PATH", &format!("/home/{build_user}/.cargo/bin:/usr/local/bin:/usr/bin:/bin")),
            owner_uid: env("UPDATE_OWNER_UID", "0").parse().unwrap_or(0),
            unit_files: env("UPDATE_UNIT_FILES", "/etc/systemd/system/botd-update.service:/etc/systemd/system/botd-update.path:/etc/systemd/system/botd-update-check.service:/etc/systemd/system/botd-update-check.timer").split(':').map(PathBuf::from).collect(),
            max_per_day: env("UPDATE_MAX_PER_DAY", "4").parse().unwrap_or(4),
            undo_days: env("UPDATE_UNDO_DAYS", "7").parse().unwrap_or(7),
            app_user,
            build_user,
            bin_dir: PathBuf::from(env("BIN_DIR", "/opt/superbot/bin")),
            data_dir: PathBuf::from(env("DATA_DIR", "/home/superbot/data")),
            backups: PathBuf::from(env("UPDATE_BACKUPS", "/var/backups/botd")),
            service: env("UPDATE_SERVICE", "botd"),
            health_url: env("UPDATE_HEALTH_URL", "http://127.0.0.1:3000/healthz"),
            speech_dir: PathBuf::from(env("SPEECH_DIR", "/opt/kokoro")),
            // Never moved, never deleted: only checked for, and copied into the backup. Set to "none" on a server without a vault.
            vault_cred: env("VAULT_CRED", "/etc/credstore.encrypted/superbot-vault.cred"),
            keep: env("UPDATE_KEEP", "3").parse().unwrap_or(3),
            test_port: env("UPDATE_TEST_PORT", "39990").parse().unwrap_or(39990),
            min_free_mb: env("UPDATE_MIN_FREE_MB", "4000").parse().unwrap_or(4000),
            health_secs: env("UPDATE_HEALTH_SECS", "90").parse().unwrap_or(90),
            stable_secs: env("UPDATE_STABLE_SECS", "20").parse().unwrap_or(20),
            build_mins: env("UPDATE_BUILD_MINUTES", "90").parse().unwrap_or(90),
            token_file,
            git: env("UPDATE_GIT", "git"),
            cargo: env("UPDATE_CARGO", "cargo"),
            systemctl: env("UPDATE_SYSTEMCTL", "systemctl"),
            tar: env("UPDATE_TAR", "tar"),
        }
    }
    fn repo(&self) -> PathBuf {
        self.dir.join("repo.git")
    }
    fn build_dir(&self) -> PathBuf {
        self.dir.join("build")
    }
    /// Root's own copies of the built programs. Nothing but root can write here.
    fn staged(&self, sha: &str) -> PathBuf {
        self.dir.join("staged").join(sha)
    }
    fn state_file(&self, name: &str) -> PathBuf {
        self.dir.join("state").join(name)
    }
}

// ---------------------------------------------------------------- failure and logging

/// A step that went wrong: `msg` is the plain sentence the person sees, `detail` goes to the log only.
#[derive(Debug)]
struct Fail {
    step: &'static str,
    msg: String,
    detail: String,
}
type R<T = ()> = Result<T, Fail>;

fn fail<T>(step: &'static str, msg: &str, detail: impl Into<String>) -> R<T> {
    Err(Fail { step, msg: msg.into(), detail: detail.into() })
}

struct Ctx {
    voice_back_failed: bool,
    cfg: Cfg,
    status: Status,
    log: File,
    token: Option<String>,
}

impl Ctx {
    fn open(cfg: Cfg) -> Ctx {
        let _ = fs::create_dir_all(cfg.dir.join("logs"));
        let _ = fs::create_dir_all(cfg.dir.join("state"));
        let name = format!("{}.log", Utc::now().format("%Y%m%d-%H%M%S"));
        let log = fs::OpenOptions::new().create(true).append(true).open(cfg.dir.join("logs").join(name)).expect("open log");
        let status = update::read_status(&cfg.dir).unwrap_or_else(Status::idle);
        let token = cfg.token_file.as_ref().and_then(|p| fs::read_to_string(p).ok()).map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        Ctx { voice_back_failed: false, cfg, status, log, token }
    }
    fn say(&mut self, line: &str) {
        let _ = writeln!(self.log, "[{}] {}", Utc::now().format("%H:%M:%S"), line);
        eprintln!("{line}");
    }
    fn save(&mut self) {
        self.status.updated_at = update::now();
        if let Err(e) = update::write_status(&self.cfg.dir, &self.status) {
            eprintln!("could not write status: {e}");
        }
    }
    fn step(&mut self, id: &str, state: &str) {
        self.status.set_step(id, state);
        self.save();
    }
}

// ---------------------------------------------------------------- running things

/// Runs a command, sending everything it prints to the log. Kills it when it takes longer than `limit`.
fn run_logged(ctx: &mut Ctx, mut cmd: Command, limit: Duration) -> Result<(), String> {
    let out = ctx.log.try_clone().map_err(|e| e.to_string())?;
    let err = ctx.log.try_clone().map_err(|e| e.to_string())?;
    cmd.stdin(Stdio::null()).stdout(out).stderr(err);
    ctx.say(&format!("run: {}", describe(&cmd)));
    let mut child = cmd.spawn().map_err(|e| format!("could not start {}: {e}", describe(&cmd)))?;
    let t0 = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(st)) if st.success() => return Ok(()),
            Ok(Some(st)) => return Err(format!("{} ended with {st}", describe(&cmd))),
            Ok(None) if t0.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{} took too long", describe(&cmd)));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => return Err(e.to_string()),
        }
    }
}

/// Runs a command and returns what it printed. The error text carries what it said, for the log.
fn run_out(ctx: &mut Ctx, mut cmd: Command) -> Result<String, String> {
    ctx.say(&format!("run: {}", describe(&cmd)));
    let o = cmd.stdin(Stdio::null()).output().map_err(|e| format!("could not start {}: {e}", describe(&cmd)))?;
    let text = String::from_utf8_lossy(&o.stdout).to_string();
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let _ = writeln!(ctx.log, "{}", err.trim());
        return Err(format!("{} ended with {}: {}", describe(&cmd), o.status, err.trim().lines().last().unwrap_or("")));
    }
    Ok(text)
}

/// Runs a command as the app's user (so root never writes inside a folder that user can write), optionally feeding it a file on its input.
fn run_as_app(ctx: &mut Ctx, program: &str, args: &[&str], input: Option<&Path>) -> Result<String, String> {
    let mut cmd = as_user(&ctx.cfg.app_user, program, args, &[("PATH", ctx.cfg.build_path.clone())]);
    ctx.say(&format!("run as app user: {}", describe(&cmd)));
    let stdin = match input {
        Some(p) => Stdio::from(fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?),
        None => Stdio::null(),
    };
    let o = cmd.stdin(stdin).output().map_err(|e| format!("could not start {}: {e}", describe(&cmd)))?;
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let _ = writeln!(ctx.log, "{}", err.trim());
        return Err(format!("{} ended with {}: {}", describe(&cmd), o.status, err.trim().lines().last().unwrap_or("")));
    }
    Ok(String::from_utf8_lossy(&o.stdout).to_string())
}

fn describe(cmd: &Command) -> String {
    let mut s = cmd.get_program().to_string_lossy().to_string();
    for a in cmd.get_args() {
        s.push(' ');
        s.push_str(&a.to_string_lossy());
    }
    s
}

/// A command that runs as another user with a CLEAN environment (nothing from root's own: no credentials), when the helper
/// runs as root. With an empty `user` (tests) it runs as the current user, still with only the given environment.
fn as_user(user: &str, program: &str, args: &[&str], env: &[(&str, String)]) -> Command {
    let mut cmd;
    if user.is_empty() {
        cmd = Command::new(program);
        cmd.args(args).env_clear();
        for (k, v) in env {
            cmd.env(k, v);
        }
    } else {
        cmd = Command::new("runuser");
        cmd.args(["-u", user, "--", "env", "-i"]);
        for (k, v) in env {
            cmd.arg(format!("{k}={v}"));
        }
        cmd.arg(program);
        cmd.args(args);
    }
    cmd
}

/// `git` with the GitHub token in the environment (not on the command line, so no `ps` shows it).
fn git(ctx: &Ctx, args: &[&str]) -> Command {
    let mut c = Command::new(&ctx.cfg.git);
    c.args(args).current_dir(&ctx.cfg.dir).env("GIT_TERMINAL_PROMPT", "0").env("GIT_CONFIG_NOSYSTEM", "1");
    if let (Some(t), true) = (&ctx.token, ctx.cfg.repo_url.starts_with("https://github.com/")) {
        let b = base64(format!("x-access-token:{t}").as_bytes());
        c.env("GIT_CONFIG_COUNT", "1").env("GIT_CONFIG_KEY_0", "http.https://github.com/.extraheader").env("GIT_CONFIG_VALUE_0", format!("Authorization: Basic {b}"));
    }
    c
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for ch in b.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if ch.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if ch.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

fn ctl(ctx: &mut Ctx, args: &[&str]) -> Result<String, String> {
    let mut c = Command::new(&ctx.cfg.systemctl);
    c.args(args);
    run_out(ctx, c)
}

// ---------------------------------------------------------------- the app's health

/// GET a plain http address. Returns the body, or None when nothing answers.
fn http_get(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, "/".into()));
    let mut s = TcpStream::connect_timeout(&host.parse().ok().or_else(|| std::net::ToSocketAddrs::to_socket_addrs(host).ok()?.next())?, Duration::from_secs(2)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    s.write_all(format!("GET {path} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n").as_bytes()).ok()?;
    let mut buf = String::new();
    s.read_to_string(&mut buf).ok()?;
    if !buf.starts_with("HTTP/1.") || !buf.lines().next()?.contains(" 200") {
        return None;
    }
    buf.split_once("\r\n\r\n").map(|(_, b)| b.to_string())
}

/// What `/healthz` says: `Some(commit)` when it answered ok (the commit is "" for an older app that does not say).
fn health(url: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(&http_get(url)?).ok()?;
    if v["ok"] != true {
        return None;
    }
    Some(v["commit"].as_str().unwrap_or("").to_string())
}

/// Waits until the app answers and (when `want` is given) says it is that version.
fn wait_healthy(url: &str, want: Option<&str>, secs: u64) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        if health(url).is_some_and(|c| want.is_none_or(|w| c == w)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    false
}

fn main_pid(ctx: &mut Ctx) -> String {
    let svc = ctx.cfg.service.clone();
    ctl(ctx, &["show", "-p", "MainPID", "--value", &svc]).unwrap_or_default().trim().to_string()
}

// ---------------------------------------------------------------- GitHub

/// What GitHub says is approved: the head of the approved branch and, when that head is a merge, the commit that was merged in
/// (the one that was reviewed and signed off).
struct Approved {
    head: String,
    signed: Option<String>,
}

/// Gets the approved branch into our own copy (two commits deep) and says what is on it. A merge must add nothing of its own:
/// its content has to be exactly the content of the commit that was merged in.
fn fetch_approved(ctx: &mut Ctx) -> R<Approved> {
    if ctx.cfg.repo_url.is_empty() {
        return fail("download", "Updates are not set up on this server yet.", "UPDATE_REPO_URL is empty");
    }
    let repo = ctx.cfg.repo();
    if !repo.join("HEAD").exists() {
        let c = git(ctx, &["init", "--bare", "-q", repo.to_str().unwrap()]);
        run_out(ctx, c).map_err(|d| Fail { step: "download", msg: "The app could not prepare a place for the new version.".into(), detail: d })?;
    }
    let refspec = format!("+refs/heads/{0}:refs/remotes/origin/{0}", ctx.cfg.git_ref);
    let (url, repo_s) = (ctx.cfg.repo_url.clone(), repo.to_str().unwrap().to_string());
    let c = git(ctx, &["-C", &repo_s, "fetch", "-q", "--depth", "2", "--no-tags", "--force", &url, &refspec]);
    run_out(ctx, c).map_err(|d| Fail { step: "download", msg: "Could not reach GitHub. Check the server's internet and try again.".into(), detail: d })?;
    let rf = format!("refs/remotes/origin/{}", ctx.cfg.git_ref);
    let rev = |ctx: &mut Ctx, what: &str| -> Result<String, String> {
        let c = git(ctx, &["-C", &repo_s, "rev-parse", "--verify", what]);
        run_out(ctx, c).map(|o| o.trim().to_string())
    };
    let head = rev(ctx, &format!("{rf}^{{commit}}")).map_err(|d| Fail { step: "download", msg: "GitHub has no approved version yet.".into(), detail: d })?;
    if !update::valid_commit(&head) {
        return fail("download", "GitHub gave an answer the app does not understand.", head);
    }
    let c = git(ctx, &["-C", &repo_s, "rev-list", "--parents", "-n", "1", &head]);
    let line = run_out(ctx, c).unwrap_or_default();
    let parents: Vec<String> = line.split_whitespace().skip(1).map(str::to_string).collect();
    let signed = match parents.len() {
        0 | 1 => None,
        2 => {
            let merged = parents[1].clone();
            let (a, b) = (rev(ctx, &format!("{head}^{{tree}}")), rev(ctx, &format!("{merged}^{{tree}}")));
            if a.is_err() || a != b {
                return fail("download", "The approved branch holds changes nobody signed off, so it is not offered.", format!("head {head} tree {a:?} differs from merged {merged} tree {b:?}"));
            }
            Some(merged)
        }
        _ => return fail("download", "The approved branch holds changes nobody signed off, so it is not offered.", "more than two parents"),
    };
    Ok(Approved { head, signed })
}

fn describe_commit(ctx: &mut Ctx, a: &Approved) -> Available {
    let sha = a.head.as_str();
    let repo = ctx.cfg.repo().to_str().unwrap().to_string();
    // The title of the reviewed commit, not of the merge ("Merge pull request ...").
    let shown = a.signed.as_deref().unwrap_or(sha).to_string();
    let c = git(ctx, &["-C", &repo, "show", "-s", "--format=%s", &shown]);
    let subject = run_out(ctx, c).unwrap_or_default();
    let c = git(ctx, &["-C", &repo, "show", &format!("{sha}:deploy/update-notes.json")]);
    let notes: update::Notes = run_out(ctx, c).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let title = if notes.title.trim().is_empty() { subject.trim().to_string() } else { notes.title };
    Available { commit: sha.into(), title: update::tidy(&title, 120), notes: update::tidy_lines(notes.notes, 12), not_included: update::tidy_lines(notes.not_included, 12), signed: a.signed.clone() }
}

/// A short id for how something ended, so the page can say it in its own words (and in Spanish). `message` stays as the English fallback.
fn code_of(msg: &str) -> &'static str {
    CODES.iter().find(|(k, _)| msg.contains(k)).map(|(_, c)| *c).unwrap_or("failed")
}

const CODES: &[(&str, &str)] = &[
    ("could not start again", "restart_failed"),
    ("already running", "already_running"),
    ("Could not reach GitHub", "no_connection"),
    ("GitHub has no approved version", "nothing_approved"),
    ("GitHub gave an answer", "bad_answer"),
    ("never-install list", "blocked"),
    ("vault key", "vault_missing"),
    ("data folder was not found", "no_data_dir"),
    ("not enough free space", "disk_space"),
    ("newer version was approved", "newer_approved"),
    ("could not be built", "build_failed"),
    ("trial on a copy", "trial_failed"),
    ("backup did not work", "backup_failed"),
    ("could not be put in place", "swap_failed"),
    ("did not start properly", "health_failed"),
    ("read-aloud voice", "voice_parts"),
    ("not locked down", "unsafe_install"),
    ("Too many updates", "too_many"),
    ("nobody signed off", "unsigned_change"),
    ("not set up", "not_set_up"),
    ("no earlier version", "no_earlier"),
    ("too old to go back", "undo_too_old"),
    ("not a plain file", "bad_request"),
    ("could not prepare", "prepare_failed"),
    ("could not unpack", "prepare_failed"),
];

// ---------------------------------------------------------------- check

fn do_check(ctx: &mut Ctx) {
    ctx.status.state = "checking".into();
    ctx.save();
    let res = fetch_approved(ctx);
    ctx.status.checked_at = Some(update::now());
    ctx.status.state = "idle".into();
    ctx.status.message = None;
    ctx.status.code = None;
    match res {
        Ok(a) if update::is_blocked(&a.head) || a.signed.as_deref().is_some_and(update::is_blocked) => {
            ctx.status.available = None;
            ctx.status.code = Some("blocked".into());
            ctx.status.message = Some(format!("The approved version ({}) is on the never-install list, so it is not offered.", update::short(&a.head)));
        }
        Ok(a) => {
            let d = describe_commit(ctx, &a);
            ctx.status.available = Some(d);
        }
        Err(f) => {
            ctx.say(&format!("check failed: {}", f.detail));
            ctx.status.code = Some(code_of(&f.msg).into());
            ctx.status.message = Some(f.msg);
        }
    }
    ctx.save();
}

// ---------------------------------------------------------------- install

fn dir_size(p: &Path) -> u64 {
    let Ok(rd) = fs::read_dir(p) else { return 0 };
    rd.flatten().map(|e| match e.metadata() {
        Ok(m) if m.is_dir() => dir_size(&e.path()),
        Ok(m) if m.is_file() => m.len(),
        _ => 0,
    }).sum()
}

fn free_mb(path: &Path) -> Option<u64> {
    let o = Command::new("df").args(["-Pk"]).arg(path).output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout).to_string();
    t.lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok().map(|k| k / 1024)
}

/// Must be root's, and nobody else may write to it. Anything else could let the app's user (and so any Bot) swap what root installs.
fn locked_down(cfg: &Cfg, p: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let m = fs::symlink_metadata(p).map_err(|e| format!("{}: {e}", p.display()))?;
    if m.file_type().is_symlink() {
        return Err(format!("{} is a link", p.display()));
    }
    if m.uid() != cfg.owner_uid {
        return Err(format!("{} belongs to user {}, not {}", p.display(), m.uid(), cfg.owner_uid));
    }
    if m.mode() & 0o022 != 0 {
        return Err(format!("{} can be changed by others (mode {:o})", p.display(), m.mode() & 0o7777));
    }
    Ok(())
}

/// The programs folder, the helper, its units, its own folders and the backups must all be locked down before anything is installed.
fn verify_trust(ctx: &mut Ctx) -> R {
    let cfg = &ctx.cfg;
    let mut paths: Vec<PathBuf> = vec![cfg.bin_dir.clone(), cfg.dir.clone(), cfg.backups.clone()];
    if let Some(parent) = cfg.bin_dir.parent() {
        paths.push(parent.to_path_buf());
    }
    for n in ["botd", "botctl", "botupdate"] {
        paths.push(cfg.bin_dir.join(n));
    }
    // Root copies the voice worker in and out of this folder, so it must be root's too.
    paths.push(cfg.speech_dir.clone());
    paths.push(cfg.speech_dir.join("worker.py"));
    paths.extend(cfg.unit_files.iter().cloned());
    for p in paths {
        if !p.exists() && fs::symlink_metadata(&p).is_err() {
            continue; // a program or unit that is not there yet cannot be swapped
        }
        if let Err(d) = locked_down(cfg, &p) {
            ctx.say(&format!("not locked down: {d}"));
            return fail("download", "The server's program folder is not locked down, so nothing was changed.", d);
        }
    }
    Ok(())
}

/// 16 random bytes as text, for the trial's throwaway password.
fn random_hex() -> String {
    use std::io::Read;
    let mut b = [0u8; 16];
    if fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_err() {
        return format!("{}-{}", update::now(), std::process::id());
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn history(cfg: &Cfg) -> Vec<i64> {
    let day_ago = update::now() - 86400;
    fs::read_to_string(cfg.state_file("history.json")).ok().and_then(|t| serde_json::from_str::<Vec<i64>>(&t).ok()).unwrap_or_default().into_iter().filter(|t| *t > day_ago).collect()
}

/// At most a few installs and go-backs a day: a Bot (it can write the request file) cannot loop on them.
fn brake(ctx: &mut Ctx) -> R {
    let h = history(&ctx.cfg);
    ctx.status.used_today = Some(h.len() as i64);
    if h.len() >= ctx.cfg.max_per_day {
        return fail("download", "Too many updates today, so nothing was changed. Try again tomorrow.", format!("{} in the last 24 hours", h.len()));
    }
    Ok(())
}

fn record_use(ctx: &mut Ctx) {
    let mut h = history(&ctx.cfg);
    h.push(update::now());
    ctx.status.used_today = Some(h.len() as i64);
    let _ = fs::write(ctx.cfg.state_file("history.json"), serde_json::to_string(&h).unwrap());
}

fn preflight(ctx: &mut Ctx, sha: &str) -> R {
    if update::is_blocked(sha) {
        return fail("download", &format!("Version {} is on the never-install list.", update::short(sha)), "blocked");
    }
    if ctx.status.current.as_deref() == Some(sha) {
        return fail("download", "This version is already running, so nothing was changed.", "same version");
    }
    brake(ctx)?;
    verify_trust(ctx)?;
    if !ctx.cfg.vault_cred.is_empty() && ctx.cfg.vault_cred != "none" && !Path::new(&ctx.cfg.vault_cred).exists() {
        return fail("download", "The vault key is missing on this server, so nothing was changed.", ctx.cfg.vault_cred.clone());
    }
    if !ctx.cfg.data_dir.is_dir() {
        return fail("download", "The app's data folder was not found, so nothing was changed.", ctx.cfg.data_dir.display().to_string());
    }
    let need = dir_size(&ctx.cfg.data_dir) / 1_048_576 * 2 + ctx.cfg.min_free_mb;
    let _ = fs::create_dir_all(&ctx.cfg.backups);
    for p in [ctx.cfg.backups.clone(), ctx.cfg.dir.clone()] {
        if let Some(free) = free_mb(&p).filter(|f| *f < need) {
            return fail("download", "There is not enough free space on the server to install safely. Nothing was changed.", format!("{} has {free} MB free, needs {need} MB", p.display()));
        }
    }
    Ok(())
}

fn download(ctx: &mut Ctx, want: &str) -> R<PathBuf> {
    ctx.step("download", "doing");
    let a = fetch_approved(ctx)?;
    if update::is_blocked(&a.head) || a.signed.as_deref().is_some_and(update::is_blocked) {
        return fail("download", "That version is on the never-install list.", format!("approved {} signed {:?}", a.head, a.signed));
    }
    if a.head != want {
        return fail("download", "A newer version was approved while you were deciding. Look at it again before you install.", format!("approved {}, asked {want}", a.head));
    }
    let build = ctx.cfg.build_dir();
    let src = build.join("src");
    let prep = |detail: String| Fail { step: "download", msg: "The app could not prepare the new version.".into(), detail };
    let _ = fs::remove_dir_all(&src);
    fs::create_dir_all(&src).map_err(|e| prep(e.to_string()))?;
    fs::create_dir_all(build.join("target")).map_err(|e| prep(e.to_string()))?;
    let repo = ctx.cfg.repo().to_str().unwrap().to_string();
    // archive | tar -m: files get today's time, so the build never thinks an old file is "already built".
    let mut ar = git(ctx, &["-C", &repo, "archive", "--format=tar", want]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| prep(e.to_string()))?;
    let st = Command::new("tar").args(["-x", "-m", "-C"]).arg(&src).stdin(ar.stdout.take().unwrap()).status();
    let ok = ar.wait().map(|s| s.success()).unwrap_or(false) && st.map(|s| s.success()).unwrap_or(false);
    if !ok {
        return fail("download", "The app could not unpack the new version.", "git archive | tar failed");
    }
    // The build folder belongs to the build user, and only to it. The app's user (and so any Bot) owns nothing in it.
    if !ctx.cfg.build_user.is_empty() {
        let who = format!("{0}:{0}", ctx.cfg.build_user);
        let mut c = Command::new("chown");
        c.args(["-R", &who]).arg(&build);
        run_out(ctx, c).map_err(|d| prep(d))?;
    }
    // The read-aloud voice installs Python parts the helper cannot add: refuse a version that wants different ones.
    let c = git(ctx, &["-C", &repo, "show", &format!("{want}:deploy/speech/requirements.txt")]);
    if let Ok(text) = run_out(ctx, c) {
        let now_sum = sum(text.as_bytes());
        let saved = fs::read_to_string(ctx.cfg.state_file("speech-requirements")).ok();
        if let Some(old) = saved.filter(|o| o.trim() != now_sum) {
            return fail("download", "This version needs the read-aloud voice set up again on the server first. Nothing was changed.", format!("speech requirements changed: {} -> {now_sum}", old.trim()));
        }
    }
    ctx.step("download", "done");
    Ok(src)
}

fn sum(b: &[u8]) -> String {
    // A plain checksum of a small file, enough to notice that it changed.
    let mut h: u64 = 0xcbf29ce484222325;
    for x in b {
        h = (h ^ *x as u64).wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Builds as the build user, gently (lowest priority, half the cores), then root copies the three programs and the worker into
/// its own folder. Everything after this uses only those copies, never the build folder.
fn build(ctx: &mut Ctx, sha: &str, src: &Path) -> R<PathBuf> {
    ctx.step("build", "doing");
    let t0 = Instant::now();
    let target = ctx.cfg.build_dir().join("target");
    let jobs = (std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2) / 2).max(1);
    let env = [
        ("HOME", ctx.cfg.build_home.clone()),
        ("PATH", ctx.cfg.build_path.clone()),
        ("CARGO_TARGET_DIR", target.display().to_string()),
        ("BOTD_COMMIT", sha.to_string()),
        ("CARGO_BUILD_JOBS", jobs.to_string()),
    ];
    let cargo = ctx.cfg.cargo.clone();
    let mut args: Vec<&str> = vec!["-n", "19", &cargo, "build", "--release", "--locked"];
    let mut program = "nice";
    if Path::new("/usr/bin/ionice").exists() {
        args.splice(0..0, ["-c", "3", "nice"]);
        program = "ionice";
    }
    let mut cmd = as_user(&ctx.cfg.build_user, program, &args, &env);
    cmd.current_dir(src);
    let limit = Duration::from_secs(ctx.cfg.build_mins * 60);
    let bad = |d: String| Fail { step: "build", msg: "The new version could not be built. Nothing was changed.".into(), detail: d };
    run_logged(ctx, cmd, limit).map_err(bad)?;
    let rel = target.join("release");
    let staged = ctx.cfg.staged(sha);
    let _ = fs::remove_dir_all(&staged);
    fs::create_dir_all(&staged).map_err(|e| bad(e.to_string()))?;
    for n in ["botd", "botctl", "botupdate"] {
        let from = rel.join(n);
        if fs::metadata(&from).map(|m| !m.is_file() || m.len() == 0).unwrap_or(true) {
            return Err(bad(format!("{n} is missing from the build")));
        }
        put_file(&from, &staged.join(n), 0o755).map_err(|e| bad(format!("copy {n}: {e}")))?;
    }
    // The worker comes straight from GitHub's copy (not from the build folder) and is only stored if the version has one.
    let repo = ctx.cfg.repo().to_str().unwrap().to_string();
    let c = git(ctx, &["-C", &repo, "show", &format!("{sha}:deploy/speech/worker.py")]);
    if let Ok(text) = run_out(ctx, c) {
        fs::write(staged.join("worker.py"), text).map_err(|e| bad(format!("worker: {e}")))?;
    }
    ctx.status.last_build_secs = Some(t0.elapsed().as_secs() as i64);
    ctx.step("build", "done");
    Ok(staged)
}

/// A few of the live app's plain settings, for the trial. An allow-list: nothing else is passed on.
fn live_env(ctx: &mut Ctx) -> BTreeMap<String, String> {
    const ALLOWED: &[&str] = &["TZ", "DEFAULT_HARNESS", "DEFAULT_PROVIDER", "PRIMARY_BOT_NAME", "USER_NAME", "PATH"];
    let svc = ctx.cfg.service.clone();
    let text = ctl(ctx, &["show", "-p", "Environment", "--value", &svc]).unwrap_or_default();
    let mut out = BTreeMap::new();
    for item in split_words(text.trim()) {
        if let Some((k, v)) = item.split_once('=') {
            if ALLOWED.contains(&k) {
                out.insert(k.to_string(), v.to_string());
            }
        }
    }
    out
}

/// Splits on spaces, keeping "double quoted words" together (the way systemd prints Environment).
fn split_words(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut q) = (Vec::new(), String::new(), false);
    for c in s.chars() {
        match c {
            '"' => q = !q,
            ' ' if !q => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Every table in a database and how many rows it holds.
fn table_counts(db: &Path) -> Result<BTreeMap<String, i64>, String> {
    let c = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
    let _ = c.busy_timeout(Duration::from_secs(5));
    let names: Vec<String> = c
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .and_then(|mut s| s.query_map([], |r| r.get(0)).map(|r| r.flatten().collect()))
        .map_err(|e| e.to_string())?;
    let mut out = BTreeMap::new();
    for n in names {
        let k: i64 = c.query_row(&format!("SELECT count(*) FROM \"{}\"", n.replace('"', "")), [], |r| r.get(0)).map_err(|e| e.to_string())?;
        out.insert(n, k);
    }
    let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| e.to_string())?;
    if ok != "ok" {
        return Err(format!("integrity check said: {ok}"));
    }
    Ok(out)
}

fn copy_databases(from: &Path, to: &Path) -> Result<Vec<String>, String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let mut names = vec![];
    for e in fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n.ends_with(".sqlite") && e.metadata().map(|m| m.is_file()).unwrap_or(false) {
            let src = rusqlite::Connection::open_with_flags(e.path(), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
            let _ = src.busy_timeout(Duration::from_secs(5));
            let mut dst = rusqlite::Connection::open(to.join(&n)).map_err(|e| e.to_string())?;
            let b = rusqlite::backup::Backup::new(&src, &mut dst).map_err(|e| e.to_string())?;
            b.run_to_completion(256, Duration::from_millis(5), None).map_err(|e| e.to_string())?;
            names.push(n);
        }
    }
    Ok(names)
}

/// Stops the trial app and everything it started (they share a process group), and waits until it is gone.
fn stop_trial(child: &mut std::process::Child) {
    let pgid = format!("-{}", child.id());
    let _ = Command::new("kill").args(["-TERM", "--", &pgid]).status();
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(5) {
        if matches!(child.try_wait(), Ok(Some(_))) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = Command::new("kill").args(["-KILL", "--", &pgid]).status();
    let _ = child.kill();
    let _ = child.wait();
}

/// Starts the new app on a copy of the data, on another port, and checks that it comes up, keeps all rows and the data stays sound.
fn trial(ctx: &mut Ctx, sha: &str, staged: &Path) -> R {
    ctx.step("test", "doing");
    let trial = ctx.cfg.dir.join("trial");
    let _ = fs::remove_dir_all(&trial);
    let res = trial_inner(ctx, sha, staged, &trial);
    let _ = fs::remove_dir_all(&trial);
    res?;
    ctx.step("test", "done");
    Ok(())
}

fn trial_inner(ctx: &mut Ctx, sha: &str, staged: &Path, trial: &Path) -> R {
    use std::os::unix::process::CommandExt;
    let bad = |detail: String| Fail { step: "test", msg: "The new version did not pass its trial on a copy of your data. Nothing was changed.".into(), detail };
    let data = trial.join("data");
    let work = trial.join("work");
    let home = trial.join("home");
    for d in [&work, &home] {
        fs::create_dir_all(d).map_err(|e| bad(e.to_string()))?;
    }
    let dbs = copy_databases(&ctx.cfg.data_dir, &data).map_err(bad)?;
    let mut before = BTreeMap::new();
    for d in &dbs {
        before.insert(d.clone(), table_counts(&data.join(d)).map_err(|e| bad(format!("the copy of {d}: {e}")))?);
    }
    if !ctx.cfg.app_user.is_empty() {
        let who = format!("{0}:{0}", ctx.cfg.app_user);
        let mut c = Command::new("chown");
        c.args(["-R", &who]).arg(trial);
        run_out(ctx, c).map_err(bad)?;
    }
    // Only a few plain settings, an empty home folder (no sign-ins), and trial mode: the new app opens the data, runs its database
    // step and answers the health check, and starts nothing else (no queued work, no routines, no Slack, no screens).
    let mut envs: BTreeMap<String, String> = live_env(ctx);
    envs.entry("PATH".into()).or_insert_with(|| ctx.cfg.build_path.clone());
    let port = ctx.cfg.test_port.to_string();
    for (k, v) in [
        ("PORT", port.clone()),
        ("HOST", "127.0.0.1".into()),
        ("HOME", home.display().to_string()),
        ("DATA_DIR", data.display().to_string()),
        ("WORKSPACE_DIR", work.display().to_string()),
        ("SCREENS", "off".into()),
        ("BOTD_TRIAL", "1".into()),
        ("AUTH_PASSWORD", format!("trial-{}", random_hex())),
    ] {
        envs.insert(k.into(), v);
    }
    let pairs: Vec<(&str, String)> = envs.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
    let mut cmd = as_user(&ctx.cfg.app_user, staged.join("botd").to_str().unwrap(), &[], &pairs);
    cmd.current_dir(trial).stdin(Stdio::null()).stdout(ctx.log.try_clone().unwrap()).stderr(ctx.log.try_clone().unwrap()).process_group(0);
    ctx.say(&format!("trial: starting the new app on port {port} with a copy of the data (trial mode: nothing else starts)"));
    let mut child = cmd.spawn().map_err(|e| bad(e.to_string()))?;
    let url = format!("http://127.0.0.1:{port}/healthz");
    let up = wait_healthy(&url, Some(sha), 60);
    let exited = child.try_wait().ok().flatten();
    let result = if !up {
        Err(bad(format!("the new app did not answer on the trial port within 60 seconds{}", exited.map(|s| format!(" (it ended with {s})")).unwrap_or_default())))
    } else {
        std::thread::sleep(Duration::from_secs(3));
        let mut problem = None;
        for (d, was) in &before {
            match table_counts(&data.join(d)) {
                Err(e) => problem = Some(format!("{d}: {e}")),
                Ok(now) => {
                    for (t, n) in was {
                        match now.get(t) {
                            None => problem = Some(format!("{d}: table {t} is gone")),
                            Some(m) if m < n => problem = Some(format!("{d}: table {t} went from {n} rows to {m}")),
                            _ => {}
                        }
                    }
                }
            }
        }
        match problem {
            Some(p) => Err(bad(p)),
            None => Ok(()),
        }
    };
    stop_trial(&mut child);
    result
}

struct Backup {
    dir: PathBuf,
    /// When the app was stopped: the time the app is off is counted from here.
    stopped: Instant,
}

/// If anything goes wrong after the app was stopped, the old app is started again (the old programs are still in place).
fn backup(ctx: &mut Ctx, sha: &str) -> R<Backup> {
    let before: Vec<PathBuf> = fs::read_dir(&ctx.cfg.backups).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    let r = backup_inner(ctx, sha);
    if let Err(f) = r {
        // A half-made backup folder is removed: prune only knows folders that are complete.
        if let Ok(rd) = fs::read_dir(&ctx.cfg.backups) {
            for e in rd.flatten() {
                if !before.contains(&e.path()) && !e.path().join("manifest.json").exists() {
                    let _ = fs::remove_dir_all(e.path());
                }
            }
        }
        let svc = ctx.cfg.service.clone();
        let _ = ctl(ctx, &["start", &svc]);
        let up = wait_healthy(&ctx.cfg.health_url.clone(), None, ctx.cfg.health_secs);
        ctx.say(&format!("backup failed; the old app was started again: {}", if up { "it answers" } else { "it does NOT answer" }));
        if !up {
            return Err(Fail { step: "backup", msg: "The backup did not work and the app could not start again. Tell your lead Bot.".into(), detail: f.detail });
        }
        return Err(f);
    }
    r
}

fn backup_inner(ctx: &mut Ctx, sha: &str) -> R<Backup> {
    ctx.step("backup", "doing");
    let bad = |detail: String| Fail { step: "backup", msg: "The backup did not work, so the app was not changed.".into(), detail };
    let svc = ctx.cfg.service.clone();
    // The app stops here. From now on a failure puts the old programs back.
    ctl(ctx, &["stop", &svc]).map_err(bad)?;
    let stopped_at = Instant::now();
    let dir = ctx.cfg.backups.join(format!("{}-{}", Utc::now().format("%Y%m%d-%H%M%S"), update::short(sha)));
    mkdir_private(&dir).map_err(|e| bad(e.to_string()))?;
    let parent = ctx.cfg.data_dir.parent().unwrap_or(Path::new("/")).to_path_buf();
    let name = ctx.cfg.data_dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "data".into());
    let tarball = dir.join("data.tar.gz");
    let mut c = Command::new(&ctx.cfg.tar);
    c.args(["--warning=no-file-changed", "-czf"]).arg(&tarball).arg("-C").arg(&parent).arg(&name);
    run_out(ctx, c).map_err(bad)?;
    fs::set_permissions(&tarball, std::os::unix::fs::PermissionsExt::from_mode(0o600)).map_err(|e| bad(e.to_string()))?;
    let mut c = Command::new("tar");
    c.arg("-tzf").arg(&tarball);
    let listing = run_out(ctx, c).map_err(bad)?;
    if listing.lines().count() < 1 {
        return fail("backup", "The backup did not work, so the app was not changed.", "the backup file is empty");
    }
    let _ = fs::create_dir_all(dir.join("bin"));
    for n in ["botd", "botctl", "botupdate"] {
        let live = ctx.cfg.bin_dir.join(n);
        if live.is_file() {
            fs::copy(&live, dir.join("bin").join(n)).map_err(|e| bad(format!("copy {n}: {e}")))?;
        }
    }
    let live_worker = ctx.cfg.speech_dir.join("worker.py");
    if live_worker.is_file() {
        let _ = fs::create_dir_all(dir.join("speech"));
        fs::copy(&live_worker, dir.join("speech/worker.py")).map_err(|e| bad(format!("copy worker: {e}")))?;
    }
    // The vault key is only copied (it stays where it is). The copy is as private as the data.
    if ctx.cfg.vault_cred != "none" && Path::new(&ctx.cfg.vault_cred).is_file() {
        let _ = fs::copy(&ctx.cfg.vault_cred, dir.join("vault.cred"));
        let _ = fs::set_permissions(dir.join("vault.cred"), std::os::unix::fs::PermissionsExt::from_mode(0o600));
    }
    let manifest = serde_json::json!({ "from": ctx.status.current, "to": sha, "at": update::now(), "data": name });
    let _ = fs::write(dir.join("manifest.json"), manifest.to_string());
    ctx.say(&format!("backup: {}", dir.display()));
    ctx.step("backup", "done");
    Ok(Backup { dir, stopped: stopped_at })
}

fn mkdir_private(p: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(p)
}

fn put_file(from: &Path, to: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let tmp = to.with_extension("new");
    fs::copy(from, &tmp)?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))?;
    fs::rename(&tmp, to)
}

fn swap_in(ctx: &mut Ctx, staged: &Path) -> R {
    ctx.step("install", "doing");
    let bad = |detail: String| Fail { step: "install", msg: "The new version could not be put in place.".into(), detail };
    // The helper and the CLI first, the app last: if this stops half way, the app itself is still the old one.
    for n in ["botctl", "botupdate", "botd"] {
        put_file(&staged.join(n), &ctx.cfg.bin_dir.join(n), 0o755).map_err(|e| bad(format!("{n}: {e}")))?;
    }
    // The read-aloud worker ships with the app. Only replaced where it already lives; the unit is never touched.
    let new_worker = staged.join("worker.py");
    let live_worker = ctx.cfg.speech_dir.join("worker.py");
    if new_worker.is_file() && live_worker.is_file() {
        put_file(&new_worker, &live_worker, 0o644).map_err(|e| bad(format!("worker: {e}")))?;
    }
    ctx.step("install", "done");
    Ok(())
}

/// Starts the app and waits until it is the right version, answers, and stays up for a while.
fn start_and_check(ctx: &mut Ctx, want: Option<&str>) -> R {
    ctx.step("health", "doing");
    let bad = |detail: String| Fail { step: "health", msg: "The new version did not start properly.".into(), detail };
    let svc = ctx.cfg.service.clone();
    ctl(ctx, &["start", &svc]).map_err(bad)?;
    if !wait_healthy(&ctx.cfg.health_url.clone(), want, ctx.cfg.health_secs) {
        return Err(bad(format!("no healthy answer from {} in {} seconds", ctx.cfg.health_url, ctx.cfg.health_secs)));
    }
    let pid = main_pid(ctx);
    std::thread::sleep(Duration::from_secs(ctx.cfg.stable_secs));
    if health(&ctx.cfg.health_url).is_none() {
        return Err(bad("it answered, then stopped answering".into()));
    }
    let again = main_pid(ctx);
    if pid != again {
        return Err(bad(format!("it restarted by itself (process {pid} became {again})")));
    }
    ctx.step("health", "done");
    Ok(())
}

/// Puts the old programs (and the old worker) back from a backup, and starts the app.
/// `with_data` also puts the old data back, keeping the current data beside it.
fn restore(ctx: &mut Ctx, b: &Path, with_data: bool) -> Result<(), String> {
    let svc = ctx.cfg.service.clone();
    let _ = ctl(ctx, &["stop", &svc]);
    let mut copy_err: Option<String> = None;
    for n in ["botctl", "botupdate", "botd"] {
        let from = b.join("bin").join(n);
        if from.is_file() {
            // A program that cannot be put back is noted, but the app is still started: leaving it off is worse.
            if let Err(e) = put_file(&from, &ctx.cfg.bin_dir.join(n), 0o755) {
                ctx.say(&format!("restore {n}: {e}"));
                copy_err.get_or_insert(format!("restore {n}: {e}"));
            }
        }
    }
    let w = b.join("speech/worker.py");
    if w.is_file() && ctx.cfg.speech_dir.join("worker.py").exists() {
        let to = ctx.cfg.speech_dir.join("worker.py");
        if let Err(e) = put_file(&w, &to, 0o644) {
            // The old voice worker not coming back must never keep the old app from starting.
            ctx.say(&format!("could not put the old voice worker back: {e}"));
            ctx.voice_back_failed = true;
        }
    }
    if with_data {
        let aside = ctx.cfg.data_dir.with_extension(format!("failed-{}", Utc::now().format("%Y%m%d-%H%M%S")));
        // Both steps run as the app's user: root never writes inside that user's own folders.
        let live = ctx.cfg.data_dir.clone();
        run_as_app(ctx, "mv", &["--", live.to_str().unwrap_or(""), aside.to_str().unwrap_or("")], None).map_err(|e| format!("move the data aside: {e}"))?;
        let parent = ctx.cfg.data_dir.parent().unwrap_or(Path::new("/")).to_path_buf();
        run_as_app(ctx, "tar", &["-xzf", "-", "-C", parent.to_str().unwrap_or("/")], Some(&b.join("data.tar.gz")))?;
    }
    let started = ctl(ctx, &["start", &svc]);
    // An older app does not say its version; "answers ok" is enough.
    let up = started.is_ok() && wait_healthy(&ctx.cfg.health_url.clone(), None, ctx.cfg.health_secs);
    match (up, copy_err) {
        (true, None) => Ok(()),
        (true, Some(e)) => Err(e),
        (false, _) => Err("the old version did not answer either".into()),
    }
}

/// Keeps the last two staged versions (the one just installed and the one before).
fn prune_staged(ctx: &mut Ctx) {
    let root = ctx.cfg.dir.join("staged");
    let Ok(rd) = fs::read_dir(&root) else { return };
    let mut v: Vec<(std::time::SystemTime, PathBuf)> = rd.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    v.sort();
    while v.len() > 2 {
        let (_, p) = v.remove(0);
        remove_any(&p);
    }
}

fn prune(ctx: &mut Ctx, keep_dir: &Path) {
    prune_staged(ctx);
    let Ok(rd) = fs::read_dir(&ctx.cfg.backups) else { return };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.join("manifest.json").exists()).collect();
    dirs.sort();
    while dirs.len() > ctx.cfg.keep.max(1) {
        let old = dirs.remove(0);
        if old != keep_dir {
            ctx.say(&format!("prune: removing old backup {}", old.display()));
            let _ = fs::remove_dir_all(old);
        }
    }
}

fn last_install(ctx: &Ctx) -> Option<serde_json::Value> {
    serde_json::from_str(&fs::read_to_string(ctx.cfg.state_file("last.json")).ok()?).ok()
}

fn do_install(ctx: &mut Ctx, want: &str) {
    let t0 = update::now();
    ctx.status.state = "installing".into();
    ctx.status.target = Some(want.into());
    ctx.status.steps = Status::fresh_steps();
    ctx.status.message = None;
    ctx.status.code = None;
    ctx.status.started_at = Some(t0);
    ctx.status.finished_at = None;
    ctx.save();
    ctx.say(&format!("install {want}"));
    let old = ctx.status.current.clone();
    let old_at = fs::read_to_string(ctx.cfg.state_file("installed.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v["at"].as_i64());
    let mut downtime: Option<Backup> = None;
    let res: R = (|| {
        preflight(ctx, want)?;
        record_use(ctx);
        let src = download(ctx, want)?;
        let staged = build(ctx, want, &src)?;
        trial(ctx, want, &staged)?;
        let b = backup(ctx, want)?;
        // From here the app is stopped.
        downtime = Some(Backup { dir: b.dir.clone(), stopped: b.stopped });
        swap_in(ctx, &staged)?;
        start_and_check(ctx, Some(want))?;
        let _ = fs::write(ctx.cfg.state_file("last.json"), serde_json::json!({ "backup": b.dir, "from": old, "to": want, "at": update::now() }).to_string());
        let _ = fs::write(ctx.cfg.state_file("installed.json"), serde_json::json!({ "commit": want, "at": update::now() }).to_string());
        let repo = ctx.cfg.repo().to_str().unwrap().to_string();
        let c = git(ctx, &["-C", &repo, "show", &format!("{want}:deploy/speech/requirements.txt")]);
        if let Ok(text) = run_out(ctx, c) {
            let _ = fs::write(ctx.cfg.state_file("speech-requirements"), sum(text.as_bytes()));
        }
        prune(ctx, &b.dir);
        Ok(())
    })();
    ctx.status.finished_at = Some(update::now());
    if let Some(b) = &downtime {
        ctx.status.last_off_secs = Some(b.stopped.elapsed().as_secs() as i64);
    }
    match res {
        Ok(()) => {
            ctx.status.state = "done".into();
            ctx.status.previous = Some(old.clone().unwrap_or_else(|| "earlier".into()));
            ctx.status.previous_at = old_at;
            ctx.status.current = Some(want.into());
            ctx.status.code = Some("installed".into());
            ctx.status.message = Some(format!("Installed version {}. Your data was backed up first.", update::short(want)));
        }
        Err(f) => {
            ctx.say(&format!("FAILED at {}: {} -- {}", f.step, f.msg, f.detail));
            ctx.step(f.step, "failed");
            match downtime {
                None => {
                    ctx.status.state = "failed".into();
                    ctx.status.code = Some(code_of(&f.msg).into());
                    ctx.status.message = Some(f.msg);
                }
                Some(b) => {
                    ctx.say("rolling back");
                    // Programs first. If the old ones will not start either, the old data comes back too.
                    let mut with_data = false;
                    let back = restore(ctx, &b.dir, false).or_else(|e| {
                        ctx.say(&format!("rollback without data failed: {e}; putting the old data back"));
                        with_data = true;
                        restore(ctx, &b.dir, true)
                    });
                    ctx.status.last_off_secs = Some(b.stopped.elapsed().as_secs() as i64);
                    match back {
                        Ok(()) if !with_data => {
                            ctx.status.state = "rolled_back".into();
                            ctx.status.code = Some(if ctx.voice_back_failed { "rolled_back_voice" } else { "rolled_back" }.into());
                            ctx.status.message = Some(if ctx.voice_back_failed { "Something was wrong, so the app went back to the version you had. The read-aloud voice could not be put back, so it needs to be set up again. Your data is safe.".into() } else { "Something was wrong, so the app went back to the version you had. Nothing was lost.".into() });
                        }
                        Ok(()) => {
                            ctx.status.state = "rolled_back".into();
                            ctx.status.code = Some("rolled_back_data".into());
                            ctx.status.message = Some("Something was wrong, so the app went back to the version you had and put your data back from the backup. Newer data was kept in a separate folder.".into());
                        }
                        Err(e) => {
                            ctx.say(&format!("ROLLBACK FAILED: {e}"));
                            ctx.status.state = "failed".into();
                            ctx.status.code = Some("rollback_failed".into());
                            ctx.status.message = Some(format!("The new version did not work and the app could not go back by itself. Your data is safe in a backup. Tell your lead Bot. ({})", b.dir.display()));
                        }
                    }
                }
            }
        }
    }
    ctx.save();
}

fn do_undo(ctx: &mut Ctx) {
    ctx.status.state = "installing".into();
    ctx.status.steps = vec![update::Step { id: "install".into(), text: "Going back to the earlier version".into(), state: "doing".into() }];
    ctx.status.message = None;
    ctx.status.code = None;
    ctx.status.started_at = Some(update::now());
    ctx.save();
    let end_failed = |ctx: &mut Ctx, msg: &str, code: &str, keep_previous: bool| {
        ctx.status.finished_at = Some(update::now());
        ctx.status.state = "failed".into();
        ctx.status.steps.clear();
        if !keep_previous {
            ctx.status.previous = None;
        }
        ctx.status.code = Some(code.into());
        ctx.status.message = Some(msg.into());
        ctx.save();
    };
    if let Err(f) = brake(ctx).and_then(|_| verify_trust(ctx)) {
        end_failed(ctx, &f.msg, code_of(&f.msg), true);
        return;
    }
    let last = last_install(ctx);
    let b = last.as_ref().and_then(|l| l["backup"].as_str()).map(PathBuf::from).filter(|p| p.starts_with(&ctx.cfg.backups) && p.join("bin").is_dir());
    let Some(b) = b else {
        end_failed(ctx, "There is no earlier version to go back to.", "no_earlier", false);
        return;
    };
    // A go-back relies on "a new version only ever adds to the database", so it is only offered for a few days.
    let age = update::now() - last.as_ref().and_then(|l| l["at"].as_i64()).unwrap_or(0);
    if age > ctx.cfg.undo_days * 86400 {
        end_failed(ctx, "That earlier version is too old to go back to safely.", "undo_too_old", false);
        return;
    }
    // Only a go-back that really starts counts toward today's tries.
    record_use(ctx);
    // A copy of the programs that run now: if going back fails, they are put back and the app is started again.
    let safety = ctx.cfg.dir.join("state/undo-safety");
    remove_any(&safety);
    let _ = mkdir_private(&safety.join("bin"));
    for n in ["botd", "botctl", "botupdate"] {
        let (from, to) = (ctx.cfg.bin_dir.join(n), safety.join("bin").join(n));
        if from.exists() {
            // Each copy must be complete: a cut-off copy (full disk) put back later would be worse than the failure it guards against.
            let whole = fs::copy(&from, &to).ok().and_then(|n| fs::metadata(&from).ok().map(|m| m.len() == n && n > 0)).unwrap_or(false);
            if !whole {
                remove_any(&safety);
                end_failed(ctx, "Going back did not start: there was no room to keep a copy of what runs now. The app is as it was. Tell your lead Bot.", "undo_failed", true);
                return;
            }
        }
    }
    let went = restore(ctx, &b, false);
    if went.is_err() && safety.join("bin/botd").is_file() {
        ctx.say("putting the programs that were running back");
        let again = restore(ctx, &safety, false);
        ctx.say(&format!("after putting the newer programs back: {}", if again.is_ok() { "the app answers" } else { "the app does NOT answer" }));
        remove_any(&safety);
        let msg = if again.is_ok() { "Going back did not work. The app is as it was. Tell your lead Bot." } else { "Going back did not work and the app could not start again. Your data is safe. Tell your lead Bot." };
        end_failed(ctx, msg, if again.is_ok() { "undo_failed" } else { "rollback_failed" }, true);
        return;
    }
    remove_any(&safety);
    match went {
        Ok(()) => {
            let from = last.as_ref().and_then(|l| l["from"].as_str()).map(str::to_string);
            ctx.status.finished_at = Some(update::now());
            ctx.status.state = "done".into();
            ctx.status.steps.iter_mut().for_each(|s| s.state = "done".into());
            ctx.status.current = from.filter(|f| update::valid_commit(f));
            ctx.status.previous = None;
            ctx.status.previous_at = None;
            ctx.status.code = Some("undone".into());
            ctx.status.message = Some("Went back to the earlier version. Your data was not changed.".into());
            let _ = fs::remove_file(ctx.cfg.state_file("last.json"));
            ctx.save();
        }
        Err(e) => {
            ctx.say(&format!("undo failed: {e}"));
            end_failed(ctx, &format!("Going back did not work. The backup is safe. Tell your lead Bot. ({})", b.display()), "undo_failed", true);
        }
    }
}

// ---------------------------------------------------------------- entry

fn take_request(cfg: &Cfg) -> Option<Result<Request, String>> {
    let inbox = update::inbox_dir(&cfg.dir);
    let work = cfg.dir.join("work");
    let _ = fs::create_dir_all(&work);
    let mine = work.join("request.json");
    remove_any(&mine);
    // A rename moves the entry itself (a file, a link or a folder), so nothing the app wrote is followed.
    let moved = fs::rename(update::request_path(&cfg.dir), &mine).is_ok();
    // Anything else in the inbox is cleared so the folder is empty again (a stuck entry would start this over and over).
    if let Ok(rd) = fs::read_dir(&inbox) {
        for e in rd.flatten() {
            remove_any(&e.path());
        }
    }
    if !moved {
        return None;
    }
    let ok = fs::symlink_metadata(&mine).map(|m| m.is_file()).unwrap_or(false);
    if !ok {
        remove_any(&mine);
        return Some(Err("The request was not a plain file".into()));
    }
    // A request is a few dozen bytes: anything big is refused before it is read.
    if fs::metadata(&mine).map(|m| m.len() > 4096).unwrap_or(true) {
        remove_any(&mine);
        return Some(Err("The request was too big".into()));
    }
    let bytes = fs::read(&mine).unwrap_or_default();
    remove_any(&mine);
    Some(update::parse_request(&bytes))
}

/// Removes a file, a link or a whole folder (never following a link).
fn remove_any(p: &Path) {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => {
            let _ = fs::remove_dir_all(p);
        }
        Ok(_) => {
            let _ = fs::remove_file(p);
        }
        Err(_) => {}
    }
}

fn lock(cfg: &Cfg, wait: bool) -> Option<File> {
    let _ = fs::create_dir_all(&cfg.dir);
    let f = fs::OpenOptions::new().create(true).write(true).truncate(false).open(cfg.dir.join("lock")).ok()?;
    if wait {
        f.lock().ok()?;
        Some(f)
    } else {
        f.try_lock().ok().map(|_| f)
    }
}

/// A previous run that died in the middle leaves "installing" behind. Make sure the app is running, and say so.
fn recover(ctx: &mut Ctx) {
    if ctx.status.state != "installing" {
        return;
    }
    ctx.say("a previous install did not finish; making sure the app is running");
    let svc = ctx.cfg.service.clone();
    if ctl(ctx, &["is-active", &svc]).map(|s| s.trim() != "active").unwrap_or(true) {
        let _ = ctl(ctx, &["start", &svc]);
    }
    ctx.status.state = "failed".into();
    ctx.status.message = Some("An earlier update did not finish. The app was started again. Ask for help if something looks wrong.".into());
    ctx.save();
}

fn run_once(ctx: &mut Ctx, r: Result<Request, String>) {
    match r {
        Ok(Request::Check) => do_check(ctx),
        Ok(Request::Install(c)) => do_install(ctx, &c),
        Ok(Request::Undo) => do_undo(ctx),
        Err(e) => {
            ctx.say(&format!("refused: {e}"));
            ctx.status.state = "failed".into();
            ctx.status.message = Some(format!("{e}. Nothing was changed."));
            ctx.save();
        }
    }
}

fn main() {
    let cmd = std::env::args().nth(1).unwrap_or_default();
    match cmd.as_str() {
        "run" => {
            let cfg = Cfg::from_env();
            let _l = lock(&cfg, true);
            let mut ctx = Ctx::open(cfg);
            recover(&mut ctx);
            while let Some(r) = take_request(&ctx.cfg) {
                run_once(&mut ctx, r);
            }
        }
        "check" => {
            let cfg = Cfg::from_env();
            let Some(_l) = lock(&cfg, false) else { return };
            let mut ctx = Ctx::open(cfg);
            if ctx.status.state != "installing" {
                do_check(&mut ctx);
            }
        }
        _ => {
            println!("botupdate: the helper behind the app's Install button.\n\n  botupdate run     do what is waiting in the inbox\n  botupdate check   look at GitHub and write what is ready\n\nSee docs/updates.md.");
        }
    }
}

#[cfg(test)]
#[path = "botupdate/tests.rs"]
mod tests;
