//! The embedding helper for memory recall: a small multilingual model on the server's CPU, run the way read
//! aloud runs (`speech.rs`): a Python worker botd starts on first use and stops after a quiet spell.
//!
//! Installed by `deploy/install-memory.sh`. Without it, recall uses keywords only and nothing else changes.
//! A message never waits for the helper to wake up: it gets keywords this time, the helper loads for the next one.
//!
//! Settings (environment, all optional): `MEMORY_PYTHON` (default `/opt/memory/venv/bin/python`),
//! `MEMORY_WORKER` (default `/opt/memory/worker.py`), `MEMORY_MODEL` (default `/opt/memory/model`),
//! `MEMORY_IDLE_MINUTES` (default 10; 0 keeps it loaded), `MEMORY_THREADS` (default 2).
//! Protocol: one JSON line `{"texts":["..."], "kind":"query"|"passage"}`; answer `{"ok":true,"model":"..","vectors":[[..]]}`.

use crate::runner::App;
use rusqlite::params;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{Mutex, Notify};

const START_WAIT: Duration = Duration::from_secs(120);
/// A user message waits at most this long for its own embedding.
const QUERY_WAIT: Duration = Duration::from_millis(600);
const BATCH_WAIT: Duration = Duration::from_secs(60);

struct Worker {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    last_used: Instant,
    model: String,
}

static WORKER: LazyLock<Mutex<Option<Worker>>> = LazyLock::new(|| Mutex::new(None));
static STARTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static WAKE: LazyLock<Notify> = LazyLock::new(Notify::new);

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string())
}

fn python() -> PathBuf {
    PathBuf::from(env_or("MEMORY_PYTHON", "/opt/memory/venv/bin/python"))
}
fn worker_script() -> PathBuf {
    PathBuf::from(env_or("MEMORY_WORKER", "/opt/memory/worker.py"))
}

/// Set when the helper reported a model other than the one this server compares. Remembered until the server restarts, so botd does not
/// start the helper again and again and the Memory page does not claim "by meaning".
static WRONG_MODEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True when the helper is installed and uses the expected model (meaning search can work).
pub fn ready() -> bool {
    !WRONG_MODEL.load(std::sync::atomic::Ordering::Acquire) && python().is_file() && worker_script().is_file()
}

fn idle_limit() -> Duration {
    let mins: u64 = env_or("MEMORY_IDLE_MINUTES", "10").trim().parse().unwrap_or(10);
    Duration::from_secs(mins * 60)
}

async fn start_worker() -> Result<Worker, String> {
    if WRONG_MODEL.load(std::sync::atomic::Ordering::Acquire) {
        return Err("Memory search uses a different model than this server expects".into());
    }
    let mut child = Command::new(python())
        .arg("-I")
        .arg(worker_script())
        .env("MEMORY_MODEL", env_or("MEMORY_MODEL", "/opt/memory/model"))
        .env("OMP_NUM_THREADS", env_or("MEMORY_THREADS", "2"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Could not start memory search: {e}"))?;
    let stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    tokio::time::timeout(START_WAIT, stdout.read_line(&mut line))
        .await
        .map_err(|_| "Memory search took too long to start".to_string())?
        .map_err(|e| format!("Memory search failed to start: {e}"))?;
    let v: Value = serde_json::from_str(&line).map_err(|_| "Memory search failed to start".to_string())?;
    if v["ready"] != json!(true) {
        return Err("Memory search failed to start".into());
    }
    // Vectors of two models must never meet; any other model is refused, and recall stays on keywords.
    let model = v["model"].as_str().unwrap_or("").to_string();
    if model != super::recall::VECTOR_MODEL {
        WRONG_MODEL.store(true, std::sync::atomic::Ordering::Release);
        return Err("Memory search uses a different model than this server expects".into());
    }
    Ok(Worker { _child: child, stdin, stdout, last_used: Instant::now(), model })
}

async fn ask(w: &mut Worker, texts: &[String], kind: &str) -> Result<Vec<Vec<f32>>, String> {
    let mut req = serde_json::to_vec(&json!({ "texts": texts, "kind": kind })).unwrap();
    req.push(b'\n');
    w.stdin.write_all(&req).await.map_err(|e| e.to_string())?;
    w.stdin.flush().await.map_err(|e| e.to_string())?;
    let mut line = String::new();
    let n = w.stdout.read_line(&mut line).await.map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("memory search stopped".into());
    }
    let v: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
    if v["ok"] != json!(true) {
        return Err(v["error"].as_str().unwrap_or("memory search failed").to_string());
    }
    let out: Vec<Vec<f32>> = v["vectors"]
        .as_array()
        .map(|a| a.iter().map(|r| r.as_array().map(|x| x.iter().filter_map(|f| f.as_f64()).map(|f| f as f32).collect()).unwrap_or_default()).collect())
        .unwrap_or_default();
    if out.len() != texts.len() || out.iter().any(|v| v.is_empty()) {
        return Err("memory search sent a wrong answer".into());
    }
    w.last_used = Instant::now();
    Ok(out)
}

/// Wakes the helper in the background (never makes a caller wait).
fn warm_up() {
    if !ready() || STARTING.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    tokio::spawn(async move {
        let mut slot = WORKER.lock().await;
        if slot.is_none() {
            match start_worker().await {
                Ok(w) => *slot = Some(w),
                Err(e) => eprintln!("memory: {e}"),
            }
        }
        STARTING.store(false, std::sync::atomic::Ordering::Release);
    });
}

/// The embedding of a user's message, or None when the helper is missing or asleep (keywords carry the recall).
pub async fn embed_query(text: &str) -> Option<Vec<f32>> {
    if !ready() {
        return None;
    }
    let text: String = text.chars().take(1000).collect();
    let Ok(mut slot) = WORKER.try_lock() else { return None };
    let Some(w) = slot.as_mut() else {
        drop(slot);
        warm_up();
        return None;
    };
    match tokio::time::timeout(QUERY_WAIT, ask(w, &[text], "query")).await {
        Ok(Ok(mut v)) => v.pop(),
        Ok(Err(_)) => {
            *slot = None;
            None
        }
        Err(_) => {
            // The worker may still be answering: drop it so the next message starts clean.
            *slot = None;
            None
        }
    }
}

/// Asks the background loop to embed new cards now.
pub fn wake(_app: &App) {
    WAKE.notify_one();
}

/// Background loop: embeds cards that have no vector yet, and stops the helper after a quiet spell.
pub fn start_background(app: &Arc<App>) {
    let app = app.clone();
    tokio::spawn(async move {
        loop {
            let _ = tokio::time::timeout(Duration::from_secs(60), WAKE.notified()).await;
            if !ready() {
                continue;
            }
            let todo: Vec<(i64, String)> = app.db.with(|c| {
                c.prepare("SELECT c.id, c.text FROM mem_cards c LEFT JOIN mem_vectors v ON v.card_id = c.id AND v.model = ?1 WHERE c.status = 'active' AND v.card_id IS NULL LIMIT 16")
                    .and_then(|mut s| s.query_map([super::recall::VECTOR_MODEL], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
                    .unwrap_or_default()
            });
            if !todo.is_empty() {
                let mut slot = WORKER.lock().await;
                if slot.is_none() {
                    match start_worker().await {
                        Ok(w) => *slot = Some(w),
                        Err(e) => {
                            eprintln!("memory: {e}");
                            continue;
                        }
                    }
                }
                let w = slot.as_mut().unwrap();
                let texts: Vec<String> = todo.iter().map(|(_, t)| t.clone()).collect();
                match tokio::time::timeout(BATCH_WAIT, ask(w, &texts, "passage")).await {
                    Ok(Ok(vecs)) => {
                        let model = w.model.clone();
                        app.db.with(|c| {
                            for ((id, _), v) in todo.iter().zip(vecs) {
                                let _ = c.execute(
                                    "INSERT OR REPLACE INTO mem_vectors (card_id, model, dims, vec) VALUES (?, ?, ?, ?)",
                                    params![id, model, v.len() as i64, super::recall::vec_to_blob(&v)],
                                );
                            }
                        });
                        if todo.len() == 16 {
                            WAKE.notify_one(); // more waiting
                        }
                    }
                    _ => *slot = None,
                }
            }
            let idle = idle_limit();
            if !idle.is_zero()
                && let Ok(mut w) = WORKER.try_lock()
                && w.as_ref().is_some_and(|w| w.last_used.elapsed() >= idle)
            {
                *w = None;
            }
        }
    });
}
