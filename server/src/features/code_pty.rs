//! VectoCode live terminal: a real shell in the project's repo copy, over a WebSocket (a PTY on the server).
//! Contract: docs/vectocode-build-contract.md ("Round 2 additions", item 1). Plain words: docs/vectocode-hood.md.
//!
//! - Only the person: a Bot's token gets 403, and nothing a Bot sends reaches a shell.
//! - One session per project at a time (a second one is refused with a plain sentence).
//! - It ends by itself after 15 minutes without the person typing, when the shell exits, or when the person taps Stop
//!   (`POST terminal/stop`, or `{"type":"stop"}` on the socket). Stop kills the whole process group.
//! - The shell starts with a short fixed environment (the same list as the one-command terminal), plus the project's own
//!   variables and secrets for the preview. Nothing of the server's own environment is passed on.
//! - What the shell prints is redacted on its way out (the project's secret values and token shapes become `***`).
//! - If a PTY cannot be made here, the answer says so and the one-command terminal (`terminal/run`) stays the fallback.
//!
//! Socket words. The person sends: binary frames = keys typed; text frames = JSON `{"type":"resize","cols":80,"rows":24}`,
//! `{"type":"input","data":"ls\n"}` or `{"type":"stop"}`. The server sends: binary frames = what the shell printed;
//! text frames = JSON `{"type":"ready"}` and `{"type":"closed","reason":"exit"|"idle"|"stop"|"gone"}`.

use super::code_hood::{conflict, kill_group, only_you, project_secrets, redact, terminal_env};
use super::{code, code_env, netwall, AppState, Caller, Feature};
use crate::runner::App;
use crate::ApiError;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as UrlPath, State};
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, Notify};

pub struct F;

/// A session with no typing for this long ends.
pub const IDLE_SECS: u64 = 15 * 60;
const INPUT_MAX: usize = 64 * 1024;

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_pty"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new().route("/vc/projects/{id}/terminal/ws", get(terminal_ws)).route("/vc/projects/{id}/terminal/stop", post(terminal_stop)).route("/vc/projects/{id}/terminal/live", get(terminal_live)).layer(axum::middleware::from_fn(code_env::same_site_only))
    }
}

// ---------------------------------------------------------------- One session per project

struct Entry {
    data_dir: PathBuf,
    project: String,
    stop: Arc<Notify>,
}

static SESSIONS: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

/// The place a project's session holds while it lives. Dropping it frees the place.
struct Place {
    data_dir: PathBuf,
    project: String,
    stop: Arc<Notify>,
}

impl Place {
    fn take(app: &App, project: &str) -> Option<Place> {
        let mut g = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
        if g.iter().any(|e| e.data_dir == app.cfg.data_dir && e.project == project) {
            return None;
        }
        let stop = Arc::new(Notify::new());
        g.push(Entry { data_dir: app.cfg.data_dir.clone(), project: project.to_string(), stop: stop.clone() });
        Some(Place { data_dir: app.cfg.data_dir.clone(), project: project.to_string(), stop })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).retain(|e| !(e.data_dir == self.data_dir && e.project == self.project));
    }
}

/// True when the project has a live session.
pub fn is_live(app: &App, project: &str) -> bool {
    SESSIONS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|e| e.data_dir == app.cfg.data_dir && e.project == project)
}

/// Asks the project's session to stop. Returns true when there was one.
pub fn stop(app: &App, project: &str) -> bool {
    let g = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    match g.iter().find(|e| e.data_dir == app.cfg.data_dir && e.project == project) {
        Some(e) => {
            // `notify_one` keeps the wake-up until the session looks, so a Stop is never lost.
            e.stop.notify_one();
            true
        }
        None => false,
    }
}

// ---------------------------------------------------------------- The PTY

/// A shell on a PTY. Dropping it kills the shell's whole process group.
pub struct Pty {
    master: Mutex<Box<dyn MasterPty + Send>>,
    keys: Option<std::sync::mpsc::Sender<Vec<u8>>>,
    out: mpsc::Receiver<Vec<u8>>,
    child: Box<dyn Child + Send + Sync>,
    pub pid: Option<u32>,
    /// Holds the network wall's door open while the shell lives.
    _plan: netwall::Plan,
}

fn shell_path() -> &'static str {
    if std::path::Path::new("/bin/bash").exists() { "/bin/bash" } else { "/bin/sh" }
}

impl Pty {
    /// Starts a shell in `dir` with exactly `env` (nothing else) on a new PTY.
    pub fn spawn(dir: &std::path::Path, env: &[(String, String)], cols: u16, rows: u16) -> Result<Pty, String> {
        Pty::spawn_in(dir, env, cols, rows, netwall::Plan::full())
    }

    /// Like `spawn`, inside the network wall of `plan` (see netwall.rs). The helper builds the wall and only then starts the
    /// shell, so a wall that cannot be built means no shell.
    pub fn spawn_in(dir: &std::path::Path, env: &[(String, String)], cols: u16, rows: u16, plan: netwall::Plan) -> Result<Pty, String> {
        let pair = native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).map_err(|e| e.to_string())?;
        let mut cmd = if plan.prefix.is_empty() {
            CommandBuilder::new(shell_path())
        } else {
            let mut c = CommandBuilder::new(&plan.prefix[0]);
            c.args(&plan.prefix[1..]);
            c.arg(shell_path());
            c
        };
        if shell_path().ends_with("bash") {
            cmd.args(["--noprofile", "--norc", "-i"]);
        } else {
            cmd.arg("-i");
        }
        cmd.env_clear();
        for (k, v) in env.iter().chain(plan.env.iter()) {
            cmd.env(k, v);
        }
        cmd.cwd(dir);
        let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
        drop(pair.slave);
        let pid = child.process_id();
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let mut writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        // The PTY reads and writes block, so each has its own thread.
        let (tx, rx) = mpsc::channel::<Vec<u8>>(64);
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.blocking_send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let (ktx, krx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            while let Ok(b) = krx.recv() {
                if writer.write_all(&b).and_then(|_| writer.flush()).is_err() {
                    break;
                }
            }
        });
        Ok(Pty { master: Mutex::new(pair.master), keys: Some(ktx), out: rx, child, pid, _plan: plan })
    }

    pub fn write(&self, bytes: &[u8]) {
        if let Some(k) = &self.keys {
            let _ = k.send(bytes.to_vec());
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let _ = self.master.lock().unwrap_or_else(|e| e.into_inner()).resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    }

    /// Kills the shell and everything it started: its process group, and its whole session (an interactive shell
    /// puts each background job in a group of its own, so the group alone would miss them).
    pub fn kill(&mut self) {
        kill_group(self.pid);
        kill_session(self.pid);
        let _ = self.child.kill();
    }

    pub async fn read(&mut self) -> Option<Vec<u8>> {
        self.out.recv().await
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.keys = None;
        self.kill();
        let _ = self.child.wait();
    }
}

/// Kills every process whose session is `sid` (the PTY's shell leads its own session). Reads `/proc` where there is one;
/// elsewhere asks `pkill -s`.
fn kill_session(sid: Option<u32>) {
    let Some(sid) = sid else { return };
    let quiet = |c: &mut std::process::Command| {
        let _ = c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    };
    let mut seen_proc = false;
    if let Ok(dir) = std::fs::read_dir("/proc") {
        for e in dir.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            seen_proc = true;
            // /proc/<pid>/stat is `pid (name) state ppid pgrp session ...`; the name may hold spaces, so read after the last ')'.
            let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
            let Some(rest) = stat.rsplit_once(')').map(|(_, r)| r) else { continue };
            if rest.split_whitespace().nth(3).and_then(|x| x.parse::<u32>().ok()) == Some(sid) {
                quiet(std::process::Command::new("kill").args(["-KILL", &pid.to_string()]));
            }
        }
    }
    if !seen_proc {
        quiet(std::process::Command::new("pkill").args(["-KILL", "-s", &sid.to_string()]));
    }
}

// ---------------------------------------------------------------- Redacting a stream

/// Redacts what a shell prints as it arrives. A piece that could be the start of a secret is held back for a moment
/// (until the next piece, or `flush`), so a secret split between two reads is still hidden.
pub struct StreamRedactor {
    secrets: Vec<String>,
    held: Vec<u8>,
}

/// The longest tail of `s` (at a character edge) that is a proper start of one of `secrets`.
fn partial_secret_len(s: &str, secrets: &[String]) -> usize {
    let mut best = 0;
    for sec in secrets {
        let max = sec.len().saturating_sub(1).min(s.len());
        for n in (1..=max).rev() {
            if n <= best {
                break;
            }
            if s.is_char_boundary(s.len() - n) && sec.is_char_boundary(n) && s.ends_with(&sec[..n]) {
                best = n;
                break;
            }
        }
    }
    best
}

impl StreamRedactor {
    pub fn new(secrets: Vec<String>) -> Self {
        StreamRedactor { secrets, held: Vec::new() }
    }

    /// Adds a piece and returns what is safe to show now.
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.held.extend_from_slice(bytes);
        // Keep an unfinished character (at most 3 bytes) for the next piece.
        let cut = match std::str::from_utf8(&self.held) {
            Ok(_) => self.held.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => self.held.len(),
        };
        let tail = self.held.split_off(cut);
        let text = String::from_utf8_lossy(&self.held).to_string();
        let keep = partial_secret_len(&text, &self.secrets);
        let (show, hold) = text.split_at(text.len() - keep);
        self.held = [hold.as_bytes(), &tail].concat();
        redact(show, &self.secrets)
    }

    /// Shows everything held (the shell went quiet, or ended).
    pub fn flush(&mut self) -> String {
        let all = std::mem::take(&mut self.held);
        redact(&String::from_utf8_lossy(&all), &self.secrets)
    }

    pub fn has_held(&self) -> bool {
        !self.held.is_empty()
    }
}

// ---------------------------------------------------------------- Routes

/// True when `last_input` is further back than the idle limit.
pub fn idle_expired(last_input: Instant, now: Instant, limit: Duration) -> bool {
    now.saturating_duration_since(last_input) >= limit
}

#[cfg(test)]
static TEST_IDLE: Mutex<Vec<(PathBuf, u64)>> = Mutex::new(Vec::new());

fn idle_limit(app: &App) -> Duration {
    #[cfg(test)]
    {
        if let Some((_, ms)) = TEST_IDLE.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(d, _)| d == &app.cfg.data_dir) {
            return Duration::from_millis(*ms);
        }
    }
    let _ = app;
    Duration::from_secs(IDLE_SECS)
}

fn size(cols: Option<u64>, rows: Option<u64>) -> (u16, u16) {
    (cols.unwrap_or(80).clamp(20, 500) as u16, rows.unwrap_or(24).clamp(5, 200) as u16)
}

async fn terminal_live(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Result<Json<Value>, ApiError> {
    only_you(caller)?;
    code::project(&app, &id)?;
    // The screen asks here before it opens the live terminal, and shows these sentences (a refused upgrade shows nothing).
    // It runs the same checks the socket will run, so a "yes" here means the socket will open.
    if !is_live(&app, &id) {
        check_start(&app, &id).await?;
    }
    Ok(Json(json!({ "live": is_live(&app, &id), "idle_minutes": IDLE_SECS / 60 })))
}

/// The checks before any shell starts, in the order the person should hear them: low server space, a project over its limit,
/// a project that runs on the person's computer, a project with no place to work, and a network wall that cannot be built.
/// No shell is started here. A blank project's empty copy is made when the socket opens; a copy with no first commit gets one here.
async fn check_start(app: &App, id: &str) -> Result<(), ApiError> {
    if let Some(m) = super::code_space::guard_message(app).await {
        return Err(conflict(m));
    }
    if let Some(m) = super::code_space::limit_message(app, id).await {
        return Err(conflict(m));
    }
    if code_env::place_of(app, id) != "server" {
        return Err(conflict(ON_YOUR_COMPUTER));
    }
    // A copy with no first commit heals here too, so a "yes" means the shell will find a working copy that can be saved to.
    if !super::code_hood::blank(app, id) {
        super::code_hood::ctx_make(app, id).await?;
    }
    // The wall is built and dropped at once: the same answer the shell would get, with nothing left open.
    drop(netwall::plan(&netwall::policy_of(app, id)).map_err(conflict)?);
    Ok(())
}

const ON_YOUR_COMPUTER: &str = "This project runs on your computer, so the terminal here is off. Use the terminal on your computer.";

async fn terminal_stop(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Result<Json<Value>, ApiError> {
    only_you(caller)?;
    code::project(&app, &id)?;
    Ok(Json(json!({ "stopped": stop(&app, &id) })))
}

/// Makes the shell for a project: the checks first (so the person gets a plain sentence, not a dead socket).
async fn open_session(app: &App, id: &str, cols: u16, rows: u16) -> Result<(Pty, Place, Vec<String>), ApiError> {
    // A project that runs on the person's computer never gets a copy made here.
    if code_env::place_of(app, id) != "server" {
        return Err(conflict(ON_YOUR_COMPUTER));
    }
    // The wall is planned BEFORE any copy is made: a refused wall leaves nothing behind. (Network access: None and Limited are walled, netwall.rs.)
    let plan = netwall::plan(&netwall::policy_of(app, id)).map_err(conflict)?;
    // A blank project gets its empty working copy now (this is an action, so making it is fine).
    let c = super::code_hood::ctx_make(app, id).await?;
    let place = Place::take(app, id).ok_or_else(|| conflict("A terminal is already open for this project. Stop it first."))?;
    let home = app.cfg.data_dir.join("vectocode").join(id).join("home");
    let _ = std::fs::create_dir_all(&home);
    let mut env = terminal_env(app, id, &home);
    // A live shell may use colours and a cursor; the rest of the list stays as it is.
    env.retain(|(k, _)| k != "TERM" && k != "CI");
    env.push(("TERM".into(), "xterm-256color".into()));
    let pty = Pty::spawn_in(&c.dir, &env, cols, rows, plan).map_err(|_| conflict("A live terminal is not available on this server. Use the one-command terminal instead."))?;
    Ok((pty, place, project_secrets(app, id)))
}

async fn terminal_ws(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, ws: WebSocketUpgrade) -> Result<Response, ApiError> {
    only_you(caller)?;
    // Low server space or a project over its limit: a plain sentence before any shell starts (code_space.rs).
    let opened = async {
        if let Some(m) = super::code_space::guard_message(&app).await {
            return Err(conflict(m));
        }
        if let Some(m) = super::code_space::limit_message(&app, &id).await {
            return Err(conflict(m));
        }
        open_session(&app, &id, 80, 24).await
    }
    .await;
    // A browser never sees why an upgrade was refused, so the server says it once: the path and the plain reason (never a key or a path on disk).
    let (pty, place, secrets) = opened.map_err(|e| {
        eprintln!("code_pty: GET /vc/projects/{id}/terminal/ws was refused ({}): {}", e.0.as_u16(), e.1);
        e
    })?;
    let idle = idle_limit(&app);
    let name = code::project(&app, &id).map(|p| p.name).unwrap_or_default();
    super::activity::log(&app, None, "control", &format!("Code: you opened a live terminal in {name}."), None, None);
    Ok(ws.max_message_size(INPUT_MAX * 2).on_upgrade(move |sock| run(sock, pty, place, secrets, idle)))
}

async fn send_text(sock: &mut WebSocket, v: Value) -> bool {
    sock.send(Message::Text(v.to_string().into())).await.is_ok()
}

/// The session loop. Ends on exit, idle time, Stop or a closed socket, and always kills the shell's process group.
async fn run(mut sock: WebSocket, mut pty: Pty, place: Place, secrets: Vec<String>, idle: Duration) {
    let mut red = StreamRedactor::new(secrets);
    let mut last_input = Instant::now();
    let _ = send_text(&mut sock, json!({ "type": "ready" })).await;
    let reason: &str = loop {
        let until_idle = (last_input + idle).saturating_duration_since(Instant::now());
        tokio::select! {
            chunk = pty.read() => match chunk {
                Some(b) => {
                    let t = red.push(&b);
                    if !t.is_empty() && sock.send(Message::Binary(t.into_bytes().into())).await.is_err() {
                        break "gone";
                    }
                }
                None => {
                    let t = red.flush();
                    if !t.is_empty() {
                        let _ = sock.send(Message::Binary(t.into_bytes().into())).await;
                    }
                    break "exit";
                }
            },
            msg = sock.recv() => match msg {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break "gone",
                Some(Ok(Message::Binary(b))) => {
                    if b.len() <= INPUT_MAX {
                        last_input = Instant::now();
                        pty.write(&b);
                    }
                }
                Some(Ok(Message::Text(t))) => {
                    let v: Value = serde_json::from_str(&t).unwrap_or_default();
                    match v["type"].as_str() {
                        Some("input") => {
                            let d = v["data"].as_str().unwrap_or("");
                            if d.len() <= INPUT_MAX {
                                last_input = Instant::now();
                                pty.write(d.as_bytes());
                            }
                        }
                        Some("resize") => {
                            let (c, r) = size(v["cols"].as_u64(), v["rows"].as_u64());
                            pty.resize(c, r);
                        }
                        Some("stop") => break "stop",
                        _ => {}
                    }
                }
                Some(Ok(_)) => {}
            },
            _ = place.stop.notified() => break "stop",
            _ = tokio::time::sleep(until_idle) => {
                if idle_expired(last_input, Instant::now(), idle) {
                    break "idle";
                }
            }
            // A shell that went quiet shows what was held back.
            _ = tokio::time::sleep(Duration::from_millis(120)), if red.has_held() => {
                let t = red.flush();
                if !t.is_empty() && sock.send(Message::Binary(t.into_bytes().into())).await.is_err() {
                    break "gone";
                }
            }
        }
    };
    pty.kill();
    let _ = send_text(&mut sock, json!({ "type": "closed", "reason": reason })).await;
    let _ = sock.send(Message::Close(None)).await;
    drop(pty);
    drop(place);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_idle_limit_is_fifteen_minutes() {
        assert_eq!(IDLE_SECS, 900);
        let t0 = Instant::now();
        assert!(!idle_expired(t0, t0 + Duration::from_secs(899), Duration::from_secs(IDLE_SECS)));
        assert!(idle_expired(t0, t0 + Duration::from_secs(900), Duration::from_secs(IDLE_SECS)));
    }

    #[test]
    fn a_secret_split_in_two_pieces_is_still_hidden() {
        let mut r = StreamRedactor::new(vec!["swordfish-12345".to_string()]);
        let a = r.push(b"token is sword");
        let b = r.push(b"fish-12345 done\n");
        let all = format!("{a}{b}{}", r.flush());
        assert!(!all.contains("swordfish") && !all.contains("sword"), "{all}");
        assert!(all.contains("***") && all.contains("done"));
        // A piece that is not a start of a secret is shown at once.
        let mut r = StreamRedactor::new(vec!["swordfish-12345".to_string()]);
        assert_eq!(r.push(b"hello $ "), "hello $ ");
        // A held piece comes out when the shell goes quiet.
        assert_eq!(r.push(b"sw"), "");
        assert!(r.has_held());
        assert_eq!(r.flush(), "sw");
        // Characters split between reads stay whole.
        let mut r = StreamRedactor::new(vec![]);
        let bytes = "ñ✓".as_bytes();
        let out = format!("{}{}{}", r.push(&bytes[..1]), r.push(&bytes[1..3]), r.push(&bytes[3..]));
        assert_eq!(out, "ñ✓");
    }

    // ----- A real shell on a real PTY

    use super::super::code_hood::tests::{cleanup, pid, st, user, words, world, blank_world, W};
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message as Wire;

    /// Reads from the shell until `needle` shows (or a time limit), returning everything read.
    async fn read_until(pty: &mut Pty, needle: &str) -> String {
        let mut all = String::new();
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end && !all.contains(needle) {
            if let Ok(Some(b)) = tokio::time::timeout(Duration::from_millis(500), pty.read()).await {
                all.push_str(&String::from_utf8_lossy(&b));
            }
        }
        all
    }

    fn plain_env() -> Vec<(String, String)> {
        vec![("PATH".into(), std::env::var("PATH").unwrap_or_default()), ("HOME".into(), "/tmp".into()), ("TERM".into(), "xterm-256color".into()), ("VC_ONLY".into(), "yes".into())]
    }

    #[tokio::test]
    async fn the_shell_runs_in_the_folder_with_only_the_given_environment() {
        unsafe { std::env::set_var("BOTD_SERVER_SECRET_FOR_TEST", "server-secret-value") };
        let dir = std::env::temp_dir().join(format!("vc-pty-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut pty = Pty::spawn(&dir, &plain_env(), 80, 24).unwrap();
        pty.write(b"echo cwd=$(pwd) only=$VC_ONLY sec=[$BOTD_SERVER_SECRET_FOR_TEST]; echo END-$((20+22))\n");
        let out = read_until(&mut pty, "END-42").await;
        let leaf = dir.file_name().unwrap().to_string_lossy().to_string();
        assert!(out.contains("only=yes") && out.contains(&leaf), "{out}");
        assert!(out.contains("sec=[]") && !out.contains("server-secret-value"), "the server's own environment is not passed on: {out}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_live_shell_in_the_wall_has_no_network_and_stop_still_kills_everything() {
        if let Err(why) = netwall::probe() {
            eprintln!("SKIPPED: this machine cannot build private network rooms ({why}).");
            return;
        }
        let dir = std::env::temp_dir();
        for policy in [netwall::Policy::None, netwall::Policy::Limited(vec!["example.com".into()])] {
            let plan = netwall::plan(&policy).unwrap();
            let mut pty = Pty::spawn_in(&dir, &plain_env(), 80, 24, plan).unwrap();
            pty.write(b"echo ifaces=$(cat /proc/net/dev | tail -n +3 | cut -d: -f1 | tr -d ' ' | tr '\\n' ,); sleep 300 & echo child=$!; echo END-$((20+22))\n");
            let out = read_until(&mut pty, "END-42").await;
            assert!(out.contains("ifaces=lo,"), "only the loopback: {out}");
            let child: u32 = out.split("child=").last().and_then(|s| s.trim_start().split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no child pid in {out:?}"));
            let alive = |p: u32| std::path::Path::new(&format!("/proc/{p}")).exists() && !std::fs::read_to_string(format!("/proc/{p}/stat")).map(|s| s.contains(") Z")).unwrap_or(true);
            assert!(alive(child));
            pty.kill();
            let end = Instant::now() + Duration::from_secs(5);
            while alive(child) && Instant::now() < end {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            assert!(!alive(child), "Stop kills the shell and what it started, also inside the wall");
        }
    }

    #[tokio::test]
    async fn stop_kills_the_whole_process_group() {
        let dir = std::env::temp_dir();
        let mut pty = Pty::spawn(&dir, &plain_env(), 80, 24).unwrap();
        // A child that outlives the shell's own line: a background sleep that prints its own pid.
        pty.write(b"sleep 300 & echo child=$!; echo END-$((20+22))\n");
        let out = read_until(&mut pty, "END-42").await;
        let child: u32 = out.split("child=").last().and_then(|s| s.trim_start().split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no child pid in {out:?}"));
        let alive = |p: u32| std::path::Path::new(&format!("/proc/{p}")).exists() && !std::fs::read_to_string(format!("/proc/{p}/stat")).map(|s| s.contains(") Z")).unwrap_or(true);
        assert!(alive(child));
        pty.kill();
        let end = Instant::now() + Duration::from_secs(5);
        while alive(child) && Instant::now() < end {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!alive(child), "the background process was killed with the shell");
    }

    #[tokio::test]
    async fn one_session_per_project_and_stop_is_never_lost() {
        let (w, id, _) = world("ptyplace", true).await;
        let first = Place::take(&w.app, &id).expect("the first one gets the place");
        assert!(is_live(&w.app, &id));
        assert!(Place::take(&w.app, &id).is_none(), "a second one is refused");
        // Another project is not blocked.
        let other = Place::take(&w.app, "p2").expect("another project");
        // Stop before anyone is waiting still wakes the next wait.
        assert!(stop(&w.app, &id));
        tokio::time::timeout(Duration::from_secs(1), first.stop.notified()).await.expect("the stop was kept");
        drop(first);
        assert!(!is_live(&w.app, &id) && !stop(&w.app, &id));
        assert!(Place::take(&w.app, &id).is_some(), "the place is free again");
        drop(other);
        cleanup(&w);
    }

    // ----- The whole thing over a real WebSocket

    async fn serve(w: &W) -> std::net::SocketAddr {
        let app = F.routes().layer(Extension(Caller::User)).with_state(w.app.clone());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(l, app).await;
        });
        addr
    }

    async fn wire_until(ws: &mut (impl StreamExt<Item = Result<Wire, tokio_tungstenite::tungstenite::Error>> + Unpin), needle: &str) -> String {
        let mut all = String::new();
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end && !all.contains(needle) {
            match tokio::time::timeout(Duration::from_millis(500), ws.next()).await {
                Ok(Some(Ok(Wire::Binary(b)))) => all.push_str(&String::from_utf8_lossy(&b)),
                Ok(Some(Ok(Wire::Text(t)))) => all.push_str(&format!("<{t}>")),
                Ok(Some(Ok(_))) => {}
                Ok(_) => break,
                Err(_) => {}
            }
        }
        all
    }

    #[tokio::test]
    async fn a_person_types_over_the_socket_sees_redacted_output_and_stop_ends_it() {
        let (w, id, _) = world("ptyws", true).await;
        // The project's own secret is sealed in the env file; the server key opens it.
        let key = [7u8; 32];
        let sealed = crate::features::passwords::seal(&key, &format!("vc:{id}:API_KEY"), b"swordfish-12345");
        let _ = code_env::record_deploy(&w.app, &id, "github", "done", "", "");
        let c = rusqlite::Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap();
        c.execute("INSERT INTO secrets (project_id, name, sealed, updated, scope) VALUES (?, 'API_KEY', ?, 1, 'both')", rusqlite::params![id, sealed]).unwrap();
        drop(c);
        let addr = serve(&w).await;
        let url = format!("ws://{addr}/vc/projects/{id}/terminal/ws");
        let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.expect("connects");
        assert!(wire_until(&mut ws, "ready").await.contains("\"ready\""));
        assert!(is_live(&w.app, &id));
        // A second socket for the same project is refused with a plain sentence (before any upgrade).
        let second = tokio_tungstenite::connect_async(&url).await;
        assert!(second.is_err(), "one session per project");
        let live = terminal_live(st(&w), user(), pid(&id)).await.unwrap().0;
        assert_eq!(live["live"], true);
        // Keys go in; what the shell prints comes out with the secret hidden.
        ws.send(Wire::Binary(b"echo val=$API_KEY; echo END-$((20+22))\n".to_vec().into())).await.unwrap();
        let out = wire_until(&mut ws, "END-42").await;
        assert!(out.contains("val=***") && !out.contains("swordfish-12345"), "{out}");
        // A resize and a JSON input are understood.
        ws.send(Wire::Text(r#"{"type":"resize","cols":100,"rows":30}"#.into())).await.unwrap();
        ws.send(Wire::Text(r#"{"type":"input","data":"echo cols=$(tput cols 2>/dev/null || echo na); echo DONE-$((1+1))\n"}"#.into())).await.unwrap();
        let out = wire_until(&mut ws, "DONE-2").await;
        assert!(out.contains("DONE-2"), "{out}");
        // Stop (the button) ends it and says why.
        assert!(terminal_stop(st(&w), user(), pid(&id)).await.unwrap().0["stopped"] == true);
        let tail = wire_until(&mut ws, "\"closed\"").await;
        assert!(tail.contains("\"reason\":\"stop\""), "{tail}");
        let end = Instant::now() + Duration::from_secs(5);
        while is_live(&w.app, &id) && Instant::now() < end {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!is_live(&w.app, &id), "the place is free after Stop");
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_quiet_session_ends_by_itself_and_exit_ends_it_too() {
        let (w, id, _) = world("ptyidle", true).await;
        TEST_IDLE.lock().unwrap().push((w.app.cfg.data_dir.clone(), 700));
        let addr = serve(&w).await;
        let (mut ws, _) = tokio_tungstenite::connect_async(&format!("ws://{addr}/vc/projects/{id}/terminal/ws")).await.unwrap();
        let out = wire_until(&mut ws, "\"reason\"").await;
        assert!(out.contains("\"reason\":\"idle\""), "{out}");
        assert!(wait_free(&w, &id).await);
        // The shell leaving on its own is the other way out.
        TEST_IDLE.lock().unwrap().clear();
        let (mut ws, _) = tokio_tungstenite::connect_async(&format!("ws://{addr}/vc/projects/{id}/terminal/ws")).await.unwrap();
        ws.send(Wire::Binary(b"exit\n".to_vec().into())).await.unwrap();
        let out = wire_until(&mut ws, "\"reason\"").await;
        assert!(out.contains("\"reason\":\"exit\""), "{out}");
        assert!(wait_free(&w, &id).await);
        cleanup(&w);
    }

    async fn wait_free(w: &W, id: &str) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while is_live(&w.app, id) && Instant::now() < end {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        !is_live(&w.app, id)
    }

    #[tokio::test]
    async fn a_bot_gets_403_and_other_refusals_are_plain_sentences() {
        let (w, id, _) = world("ptyrefuse", true).await;
        let b = || Extension(Caller::Bot);
        assert_eq!(terminal_stop(st(&w), b(), pid(&id)).await.map(|_| ()).map_err(|e| e.0.as_u16()), Err(403));
        assert_eq!(terminal_live(st(&w), b(), pid(&id)).await.map(|_| ()).map_err(|e| e.0.as_u16()), Err(403));
        assert_eq!(terminal_stop(st(&w), user(), pid("nope")).await.map(|_| ()).map_err(|e| e.0.as_u16()), Err(404));
        assert_eq!(terminal_stop(st(&w), user(), pid(&id)).await.unwrap().0["stopped"], false);
        // Where it runs: on the person's computer, the server terminal is off (checked before any shell starts).
        let _ = code_env::record_deploy(&w.app, &id, "github", "done", "", "");
        rusqlite::Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap().execute("INSERT OR REPLACE INTO runs_on (project_id, place) VALUES (?, 'computer')", [&id]).unwrap();
        let r = open_session(&w.app, &id, 80, 24).await.map(|_| ());
        assert!(words(r).contains("runs on your computer"));
        assert!(!is_live(&w.app, &id), "a refused start does not hold the place");
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_blank_project_opens_a_live_terminal_that_runs_commands_in_its_new_empty_copy() {
        let (w, id, _) = blank_world("ptyblank").await;
        // The pre-check says yes, and makes nothing.
        assert_eq!(terminal_live(st(&w), user(), pid(&id)).await.unwrap().0["live"], false);
        assert!(!w.dir.join("data").join("code").exists(), "the pre-check makes no copy");
        let addr = serve(&w).await;
        let (mut ws, _) = tokio_tungstenite::connect_async(&format!("ws://{addr}/vc/projects/{id}/terminal/ws")).await.expect("the socket opens on a blank project");
        assert!(wire_until(&mut ws, "ready").await.contains("\"ready\""));
        ws.send(Wire::Binary(b"echo hi && pwd && git log --oneline | wc -l; echo END-$((20+22))\n".to_vec().into())).await.unwrap();
        let out = wire_until(&mut ws, "END-42").await;
        assert!(out.contains("hi") && out.contains(&format!("local-{id}/repo")) && out.contains("\r\n1\r\n"), "{out}");
        assert!(crate::features::code_templates::local_copy(&w.app, &id).is_some());
        assert!(terminal_stop(st(&w), user(), pid(&id)).await.unwrap().0["stopped"] == true);
        assert!(wait_free(&w, &id).await);
        cleanup(&w);
    }

    #[tokio::test]
    async fn the_pre_check_gives_the_real_sentence_the_socket_would_have_refused_with() {
        let (w, id, _) = blank_world("ptycheck").await;
        // Low space: the guard's own sentence, and nothing is made.
        crate::features::code_env::FAKE_DISK.lock().unwrap().push((w.app.cfg.data_dir.clone(), 800));
        let said = words(terminal_live(st(&w), user(), pid(&id)).await);
        assert!(said.starts_with("The server is low on space"), "{said}");
        assert_eq!(words(open_session(&w.app, &id, 80, 24).await.map(|_| ())), said, "the socket would have said the same");
        crate::features::code_env::FAKE_DISK.lock().unwrap().retain(|(d, _)| d != &w.app.cfg.data_dir);
        // On the person's computer.
        let _ = code_env::record_deploy(&w.app, &id, "github", "done", "", "");
        rusqlite::Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap().execute("INSERT OR REPLACE INTO runs_on (project_id, place) VALUES (?, 'computer')", [&id]).unwrap();
        let said = words(terminal_live(st(&w), user(), pid(&id)).await);
        assert!(said.contains("runs on your computer"), "{said}");
        assert_eq!(words(open_session(&w.app, &id, 80, 24).await.map(|_| ())), said);
        rusqlite::Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap().execute("DELETE FROM runs_on", []).unwrap();
        // A wall that cannot be built on this machine: the same refusal, before any shell. (A machine that can build it passes the check.)
        let c = rusqlite::Connection::open(w.dir.join("data").join("vectocode-env.sqlite")).unwrap();
        c.execute("INSERT OR REPLACE INTO env_settings (project_id, data) VALUES (?, ?)", rusqlite::params![id, json!({ "environment": { "network": "none", "network_set": true } }).to_string()]).unwrap();
        drop(c);
        match netwall::probe() {
            Err(_) => {
                let said = words(terminal_live(st(&w), user(), pid(&id)).await);
                assert!(said.contains("Network access is None") && said.contains("cannot build the wall"), "{said}");
                assert_eq!(words(open_session(&w.app, &id, 80, 24).await.map(|_| ())), said);
            }
            Ok(()) => assert!(terminal_live(st(&w), user(), pid(&id)).await.is_ok(), "a machine that can build the wall says yes"),
        }
        assert!(local_copy_absent(&w), "no refusal made a copy except by an action");
        cleanup(&w);
    }

    fn local_copy_absent(w: &W) -> bool {
        !w.dir.join("data").join("code").exists()
    }
}
