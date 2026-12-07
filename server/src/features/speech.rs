//! Read aloud: the speaker button under each Bot reply plays it as speech.
//!
//! The voice is Kokoro 82M (int8 ONNX, Apache-2.0, CPU only), installed on the server by
//! `deploy/install-speech.sh`. It runs in a small Python worker (`deploy/speech/worker.py`)
//! that botd starts on the first tap and stops after a quiet spell, so its memory
//! goes back to the Bots when nobody is listening.
//!
//! - `GET /api/speech`: `{ready}`. The web page shows the button only when ready.
//! - `POST /api/speech` `{text, lang?}`: a WAV of that text. The page sends a reply one to three short
//!   sentences at a time and keeps two pieces rendering ahead of the one playing, so speech starts within
//!   a couple of seconds and the next piece is ready before the current one ends.
//!
//! Settings (environment, all optional):
//! `SPEECH_PYTHON` (default `/opt/kokoro/venv/bin/python`), `SPEECH_WORKER` (default `/opt/kokoro/worker.py`),
//! `SPEECH_MODEL` (default `/opt/kokoro/model`, the voice model folder),
//! `SPEECH_VOICE_EN` (default `af_heart`), `SPEECH_VOICE_ES` (default `ef_dora`),
//! `SPEECH_IDLE_MINUTES` (default 10; 0 keeps the voice loaded all the time),
//! `SPEECH_NICE` (default 0; a negative number gives the voice CPU priority over the Bots' runs, and needs `CAP_SYS_NICE`, see `deploy/speech/botd-speech.conf.example`).

use super::{AppState, Feature};
use crate::runner::App;
use crate::{bad, ApiError};
use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

pub struct F;

/// Longest text in one request. The page splits longer replies.
const MAX_TEXT: usize = 2_000;
/// Loading the model takes a few seconds; allow for a busy server.
const START_WAIT: Duration = Duration::from_secs(120);
const SPEAK_WAIT: Duration = Duration::from_secs(90);

struct Worker {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    last_used: Instant,
}

/// One worker at a time; requests take turns.
static WORKER: LazyLock<Mutex<Option<Worker>>> = LazyLock::new(|| Mutex::new(None));

impl Feature for F {
    fn name(&self) -> &'static str {
        "speech"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new().route("/speech", get(status).post(speak))
    }
    fn on_start(&self, _app: &Arc<App>) {
        let idle = idle_limit();
        if idle.is_zero() {
            return;
        }
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                if let Ok(mut w) = WORKER.try_lock()
                    && w.as_ref().is_some_and(|w| w.last_used.elapsed() >= idle)
                {
                    *w = None; // kill_on_drop stops the process
                }
            }
        });
    }
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string())
}

fn idle_limit() -> Duration {
    let mins: u64 = env_or("SPEECH_IDLE_MINUTES", "10").trim().parse().unwrap_or(10);
    Duration::from_secs(mins * 60)
}

fn python() -> PathBuf {
    PathBuf::from(env_or("SPEECH_PYTHON", "/opt/kokoro/venv/bin/python"))
}

fn worker_script() -> PathBuf {
    PathBuf::from(env_or("SPEECH_WORKER", "/opt/kokoro/worker.py"))
}

fn ready() -> bool {
    python().is_file() && worker_script().is_file()
}

async fn status() -> Json<Value> {
    Json(json!({ "ready": ready() }))
}

async fn start_worker() -> Result<Worker, String> {
    let mut child = Command::new(python())
        .arg("-I")
        .arg(worker_script())
        .env("KOKORO_DIR", env_or("SPEECH_MODEL", "/opt/kokoro/model"))
        .env("OMP_NUM_THREADS", env_or("SPEECH_THREADS", "2"))
        .env("SPEECH_NICE", env_or("SPEECH_NICE", "0"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Could not start the voice: {e}"))?;
    let stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    tokio::time::timeout(START_WAIT, stdout.read_line(&mut line))
        .await
        .map_err(|_| "The voice took too long to start".to_string())?
        .map_err(|e| format!("The voice failed to start: {e}"))?;
    if !line.contains("\"ready\"") {
        return Err("The voice failed to start".into());
    }
    Ok(Worker { _child: child, stdin, stdout, last_used: Instant::now() })
}

/// Why a request failed: `Dead` means the worker must be restarted, `Text` means only this text failed.
enum AskError {
    Dead(String),
    Text(String),
}

/// Ask the worker for one piece of speech. Returns 16-bit PCM and its sample rate.
async fn ask(w: &mut Worker, text: &str, lang: &str) -> Result<(Vec<u8>, u32), AskError> {
    let dead = |e: std::io::Error| AskError::Dead(format!("The voice stopped: {e}"));
    let voice = if lang == "es" { env_or("SPEECH_VOICE_ES", "ef_dora") } else { env_or("SPEECH_VOICE_EN", "af_heart") };
    let mut req = serde_json::to_vec(&json!({ "text": text, "lang": lang, "voice": voice })).unwrap();
    req.push(b'\n');
    w.stdin.write_all(&req).await.map_err(dead)?;
    w.stdin.flush().await.map_err(dead)?;
    let mut line = String::new();
    w.stdout.read_line(&mut line).await.map_err(dead)?;
    let head: Value = serde_json::from_str(&line).map_err(|_| AskError::Dead("The voice stopped".into()))?;
    if head["ok"] != json!(true) {
        return Err(AskError::Text(head["error"].as_str().unwrap_or("The voice failed").to_string()));
    }
    let n = head["bytes"].as_u64().unwrap_or(0) as usize;
    if n > 64 * 1024 * 1024 {
        return Err(AskError::Dead("The voice sent too much".into()));
    }
    let mut pcm = vec![0u8; n];
    w.stdout.read_exact(&mut pcm).await.map_err(dead)?;
    Ok((pcm, head["rate"].as_u64().unwrap_or(24_000) as u32))
}

/// Spanish or English, from common short words and Spanish letters. Good enough to pick a voice.
pub fn guess_lang(text: &str) -> &'static str {
    const ES: &[&str] = &[
        "el", "la", "los", "las", "de", "que", "y", "en", "un", "una", "es", "por", "para", "con", "no", "se", "lo", "del",
        "al", "como", "más", "pero", "su", "sus", "ya", "muy", "también", "esto", "está", "son", "hay", "tu", "te",
    ];
    const EN: &[&str] = &[
        "the", "and", "of", "to", "a", "in", "is", "it", "that", "for", "on", "with", "as", "this", "are", "you", "be",
        "was", "at", "or", "your", "have", "not", "but", "can", "will", "i", "my",
    ];
    let (mut es, mut en) = (0usize, 0usize);
    for w in text.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).take(400) {
        let w = w.to_lowercase();
        if ES.contains(&w.as_str()) {
            es += 1;
        }
        if EN.contains(&w.as_str()) {
            en += 1;
        }
        if w.contains(['ñ', 'á', 'é', 'í', 'ó', 'ú']) {
            es += 1;
        }
    }
    es += text.matches(['¿', '¡']).count() * 2;
    if es > en { "es" } else { "en" }
}

/// Speech-friendly text: no markdown marks, no bare links, one line per paragraph.
pub fn clean(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches(['#', '>', '-', '*', '•']).trim();
        let words: Vec<&str> = line
            .split_whitespace()
            .map(|w| if w.starts_with("http://") || w.starts_with("https://") { "link" } else { w })
            .collect();
        let line = words.join(" ").replace(['*', '`', '_', '|', '#'], " ");
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if !line.is_empty() {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

/// A 16-bit mono WAV header for `len` bytes of PCM.
fn wav_header(len: u32, rate: u32) -> Vec<u8> {
    let mut h = Vec::with_capacity(44);
    h.extend_from_slice(b"RIFF");
    h.extend_from_slice(&(36 + len).to_le_bytes());
    h.extend_from_slice(b"WAVEfmt ");
    h.extend_from_slice(&16u32.to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes()); // PCM
    h.extend_from_slice(&1u16.to_le_bytes()); // mono
    h.extend_from_slice(&rate.to_le_bytes());
    h.extend_from_slice(&(rate * 2).to_le_bytes());
    h.extend_from_slice(&2u16.to_le_bytes());
    h.extend_from_slice(&16u16.to_le_bytes());
    h.extend_from_slice(b"data");
    h.extend_from_slice(&len.to_le_bytes());
    h
}

/// Take a turn on the voice and make the speech for one piece of text.
async fn render(text: String, lang: &'static str) -> Result<(Vec<u8>, u32), ApiError> {
    let fail = |m: String| ApiError(StatusCode::INTERNAL_SERVER_ERROR, m);
    let mut slot = WORKER.lock().await;
    if slot.is_none() {
        *slot = Some(start_worker().await.map_err(fail)?);
    }
    let w = slot.as_mut().unwrap();
    let res = tokio::time::timeout(SPEAK_WAIT, ask(w, &text, lang)).await;
    match res {
        Ok(Ok(x)) => {
            w.last_used = Instant::now();
            Ok(x)
        }
        Ok(Err(AskError::Text(e))) => {
            w.last_used = Instant::now();
            Err(fail(e))
        }
        Ok(Err(AskError::Dead(e))) => {
            *slot = None; // the next tap starts a fresh worker
            Err(fail(e))
        }
        Err(_) => {
            *slot = None;
            Err(ApiError(StatusCode::GATEWAY_TIMEOUT, "The voice took too long".into()))
        }
    }
}

async fn speak(State(_app): State<AppState>, Json(v): Json<Value>) -> Result<Response, ApiError> {
    let raw = v["text"].as_str().unwrap_or("");
    if raw.trim().is_empty() {
        return Err(bad("Nothing to read"));
    }
    if raw.chars().count() > MAX_TEXT {
        return Err(bad("Text is too long for one request"));
    }
    let text = clean(raw);
    if text.trim().is_empty() {
        return Err(bad("Nothing to read"));
    }
    if !ready() {
        return Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, "Read aloud isn't installed on the server yet".into()));
    }
    let lang = match v["lang"].as_str() {
        Some("es") => "es",
        Some("en") => "en",
        _ => guess_lang(&text),
    };
    // Render in a task of its own. If the page gives up (Stop, or a new reading), this request is dropped, but
    // the voice must still finish the piece it is on, or its answer would be read as the answer to the next
    // request. The task finishes and throws the speech away.
    let (pcm, rate) = tokio::spawn(render(text, lang))
        .await
        .map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, format!("The voice stopped: {e}")))??;

    let mut wav = wav_header(pcm.len() as u32, rate);
    wav.extend_from_slice(&pcm);
    let mut res = Response::new(Body::from(wav));
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/wav"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert("x-speech-lang", HeaderValue::from_static(if lang == "es" { "es" } else { "en" }));
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_spanish_and_english() {
        assert_eq!(guess_lang("Te mandé una copia más pequeña de la mezcla."), "es");
        assert_eq!(guess_lang("I sent you a smaller copy of the mix, and it should open on your phone."), "en");
        assert_eq!(guess_lang("¿Listo?"), "es");
    }

    #[test]
    fn cleans_markdown_and_links() {
        assert_eq!(clean("## Done\n- **Saved** the `file` at https://x.y/z\n\n"), "Done\nSaved the file at link\n");
    }

    #[test]
    fn wav_header_is_44_bytes() {
        let h = wav_header(100, 22_050);
        assert_eq!(h.len(), 44);
        assert_eq!(&h[0..4], b"RIFF");
    }
}
