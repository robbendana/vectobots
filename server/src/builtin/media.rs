//! Voice, music, image and video services with the user's own keys: ElevenLabs and Fish Audio (voice),
//! Lyria (music, Google Gemini API), Higgsfield (image and video) and Seedance (video, ByteDance through
//! BytePlus ModelArk).
//!
//! The keys live in `plugins.secrets` (encrypted) and are read only here, in botd. A Bot gets tools for the
//! services that have a key, never the key. Every generation tool is `Change` and `paid`: it asks the user
//! first, on a card that shows the price (`media_prices.rs`), and it is counted in the day's spend
//! (`features/media_keys.rs`). Results are saved as files in the Bot's own folder and put in the Library.
//!
//! Real requests follow each service's public API documents (checked 2026-11-22). Anything that could not
//! be confirmed from a document is marked UNVERIFIED next to the code. Nothing here has been run against a
//! real service: tests use a fake local server (see `base`).

use super::media_prices as prices;
use super::{CallResult, Tool};
use crate::features::media_keys as store;
use crate::plugins::{Level, Plugins};
use crate::runner::App;
use serde_json::{json, Value};
use std::time::Duration;

/// The services, in the order the web page lists them.
pub const SERVICES: [&str; 5] = ["elevenlabs", "fishaudio", "lyria", "higgsfield", "seedance"];

pub struct Svc {
    pub id: &'static str,
    pub name: &'static str,
    /// What it makes, in two or three words.
    pub makes: &'static str,
    /// Where the key comes from.
    pub key_help: &'static str,
}

pub fn services() -> Vec<Svc> {
    vec![
        Svc { id: "elevenlabs", name: "ElevenLabs", makes: "voice", key_help: "Your API key from elevenlabs.io (Developers, API keys)" },
        Svc { id: "fishaudio", name: "Fish Audio", makes: "voice", key_help: "Your API key from fish.audio (API keys)" },
        Svc { id: "lyria", name: "Lyria (Google)", makes: "music", key_help: "A Gemini API key from Google AI Studio" },
        Svc { id: "higgsfield", name: "Higgsfield", makes: "images and video", key_help: "From console.higgsfield.ai: the key ID and the secret, written as ID:SECRET" },
        Svc { id: "seedance", name: "Seedance (BytePlus)", makes: "video", key_help: "A BytePlus ModelArk API key" },
    ]
}

pub fn is_service(id: &str) -> bool {
    SERVICES.contains(&id)
}

pub fn has_key(p: &Plugins, id: &str) -> bool {
    p.has_service_key(id)
}

/// Pro only, and at least one key saved.
pub fn ready(p: &Plugins) -> bool {
    p.is_pro() && SERVICES.iter().any(|s| has_key(p, s))
}

pub const PRO_MEDIA: &str = "Extra keys are part of Pro";

const MAX_TEXT: usize = 5000;
const MAX_PROMPT: usize = 2000;
const MAX_FILE: u64 = 100 * 1024 * 1024;

// ---- Tools ----

pub fn tools() -> Vec<Tool> {
    let s = |v: Value| v;
    vec![
        Tool {
            name: "list_media_services",
            description: "Free. Lists which voice, music, image and video services are connected, the voices of ElevenLabs, and the price list VectoBots uses. Nothing is made and nothing is charged.".into(),
            schema: s(json!({ "type": "object", "properties": { "service": { "type": "string", "description": "Optional: elevenlabs, fishaudio, lyria, higgsfield or seedance" } } })),
            level: Level::Read,
            paid: false,
        },
        Tool {
            name: "speak",
            description: "Costs money. Turns text into a speech audio file (mp3) with the user's own ElevenLabs or Fish Audio account. The user is asked first and sees the price. Returns the file's path.".into(),
            schema: s(json!({ "type": "object", "required": ["text"], "properties": {
                "text": { "type": "string", "description": "What to say (up to 5000 characters)" },
                "voice": { "type": "string", "description": "A voice name or id. See list_media_services. Optional." },
                "service": { "type": "string", "enum": ["elevenlabs", "fishaudio"], "description": "Optional. Default: the first one that is connected." } } })),
            level: Level::Change,
            paid: true,
        },
        Tool {
            name: "make_music",
            description: "Costs money. Makes a music file with the user's own Google Gemini key (Lyria): a 30 second clip, or a full song. The user is asked first and sees the price. Returns the file's path.".into(),
            schema: s(json!({ "type": "object", "required": ["prompt"], "properties": {
                "prompt": { "type": "string", "description": "The music wanted: style, mood, instruments, lyrics" },
                "seconds": { "type": "integer", "description": "About how long. 30 or less makes a clip; more makes a full song. Default 30." } } })),
            level: Level::Change,
            paid: true,
        },
        Tool {
            name: "make_image",
            description: "Costs money. Makes an image with the user's own Higgsfield account. The user is asked first and sees the price. Returns the file's path.".into(),
            schema: s(json!({ "type": "object", "required": ["prompt"], "properties": {
                "prompt": { "type": "string", "description": "What the image shows" } } })),
            level: Level::Change,
            paid: true,
        },
        Tool {
            name: "make_video",
            description: "Costs money. Makes a short video with the user's own Seedance (BytePlus) or Higgsfield account. The user is asked first and sees the price. A video takes a minute or more: if it is not ready, you get a job id; ask again with check_media_job.".into(),
            schema: s(json!({ "type": "object", "required": ["prompt"], "properties": {
                "prompt": { "type": "string", "description": "What happens in the video" },
                "seconds": { "type": "integer", "description": "Length, 4 to 15. Default 5." },
                "resolution": { "type": "string", "enum": ["480p", "720p", "1080p"], "description": "Default 720p" },
                "aspect_ratio": { "type": "string", "enum": ["16:9", "9:16", "1:1", "4:3", "3:4", "21:9"], "description": "Default 16:9" },
                "service": { "type": "string", "enum": ["seedance", "higgsfield"], "description": "Optional. Default: the first one that is connected." } } })),
            level: Level::Change,
            paid: true,
        },
        Tool {
            name: "check_media_job",
            description: "Free. Asks if a video you started with make_video is ready. When it is, saves the file and returns its path. Does not charge again.".into(),
            schema: s(json!({ "type": "object", "required": ["job"], "properties": { "job": { "type": "string", "description": "The job id make_video gave you" } } })),
            level: Level::Read,
            paid: false,
        },
    ]
}

/// A tool is offered only when a service that can do it has a key.
pub fn listed(p: &Plugins, tool: &str) -> bool {
    let k = |s: &str| has_key(p, s);
    match tool {
        "list_media_services" => true,
        "speak" => k("elevenlabs") || k("fishaudio"),
        "make_music" => k("lyria"),
        "make_image" => k("higgsfield"),
        "make_video" | "check_media_job" => k("seedance") || k("higgsfield"),
        _ => false,
    }
}

// ---- Plans: what exactly a call will do. The price card and the call read the same plan. ----

#[derive(Debug, Clone)]
enum Plan {
    Speak { service: &'static str, model: String, voice: Option<String>, text: String },
    Music { model: &'static str, seconds: u32, prompt: String },
    Image { model: &'static str, prompt: String },
    Video { service: &'static str, model: &'static str, seconds: u32, resolution: String, aspect: String, prompt: String },
}

fn text_arg(args: &Value, k: &str, max: usize) -> Result<String, String> {
    let t = args[k].as_str().map(str::trim).unwrap_or("");
    if t.is_empty() {
        return Err(format!("Give the {k}"));
    }
    if t.chars().count() > max {
        return Err(format!("The {k} is over {max} characters. Make it shorter, or make it in parts."));
    }
    Ok(t.to_string())
}

fn pick(p: &Plugins, args: &Value, allowed: &[&'static str]) -> Result<&'static str, String> {
    if let Some(w) = args["service"].as_str().filter(|w| !w.is_empty()) {
        let s = allowed.iter().find(|a| **a == w).ok_or_else(|| format!("{w} can't do this. Use one of: {}.", allowed.join(", ")))?;
        return if has_key(p, s) { Ok(s) } else { Err(format!("{} isn't connected. The user can add its key in Apps, under Voice, music and media.", prices::service_name(s))) };
    }
    allowed.iter().find(|s| has_key(p, s)).copied().ok_or_else(|| "No service for this is connected. The user can add a key in Apps, under Voice, music and media.".to_string())
}

fn plan(p: &Plugins, tool: &str, args: &Value) -> Result<Plan, String> {
    Ok(match tool {
        "speak" => {
            let service = pick(p, args, &["elevenlabs", "fishaudio"])?;
            let text = text_arg(args, "text", MAX_TEXT)?;
            let voice = args["voice"].as_str().map(str::trim).filter(|v| !v.is_empty()).map(|v| v.chars().take(100).collect());
            let model = if service == "elevenlabs" { "eleven_multilingual_v2" } else { "s2-pro" };
            Plan::Speak { service, model: model.into(), voice, text }
        }
        "make_music" => {
            let prompt = text_arg(args, "prompt", MAX_PROMPT)?;
            let seconds = args["seconds"].as_u64().unwrap_or(30).clamp(5, 180) as u32;
            if !has_key(p, "lyria") {
                return Err("Lyria isn't connected. The user can add a Gemini key in Apps, under Voice, music and media.".into());
            }
            Plan::Music { model: if seconds <= 30 { "lyria-3-clip-preview" } else { "lyria-3.5" }, seconds, prompt }
        }
        "make_image" => {
            let prompt = text_arg(args, "prompt", MAX_PROMPT)?;
            if !has_key(p, "higgsfield") {
                return Err("Higgsfield isn't connected. The user can add its key in Apps, under Voice, music and media.".into());
            }
            Plan::Image { model: "higgsfield-ai/soul/v2/standard", prompt }
        }
        "make_video" => {
            let service = pick(p, args, &["seedance", "higgsfield"])?;
            let prompt = text_arg(args, "prompt", MAX_PROMPT)?;
            let seconds = args["seconds"].as_u64().unwrap_or(5).clamp(4, 15) as u32;
            let resolution = match args["resolution"].as_str() {
                Some(r @ ("480p" | "720p" | "1080p")) => r.to_string(),
                _ => "720p".into(),
            };
            let aspect = match args["aspect_ratio"].as_str() {
                Some(a @ ("16:9" | "9:16" | "1:1" | "4:3" | "3:4" | "21:9")) => a.to_string(),
                _ => "16:9".into(),
            };
            let model = if service == "seedance" { "dreamina-seedance-2-5-260628" } else { "bytedance/seedance-2.5/text-to-video" };
            Plan::Video { service, model, seconds, resolution, aspect, prompt }
        }
        other => return Err(format!("{other} doesn't cost anything")),
    })
}

fn quote_of(plan: &Plan) -> prices::Quote {
    match plan {
        Plan::Speak { service, model, text, .. } => prices::speak_quote(service, model, text),
        Plan::Music { model, .. } => prices::music_quote(model),
        Plan::Image { model, .. } => prices::image_quote("higgsfield", model),
        Plan::Video { service, model, seconds, resolution, .. } => prices::video_quote(service, model, *seconds, resolution),
    }
}

fn service_of(plan: &Plan) -> &'static str {
    match plan {
        Plan::Speak { service, .. } | Plan::Video { service, .. } => service,
        Plan::Music { .. } => "lyria",
        Plan::Image { .. } => "higgsfield",
    }
}

/// The plain-words price of one call, shown on its approval card BEFORE anything is made. A call whose
/// plan can't be read still gets a line, so the card always says something about the price.
/// Gives the card's price words ("$0.07 for 887 characters") and the price list line for its details.
pub fn price(p: &Plugins, tool: &str, input: &Value) -> Option<(String, String)> {
    match plan(p, tool, input) {
        Ok(pl) => {
            let q = quote_of(&pl);
            Some((q.short, q.list))
        }
        Err(_) => None,
    }
}

/// True when any service that spent money today has estimated prices (the day's total then says "about").
pub fn today_is_estimate(app: &App) -> bool {
    store::spent_today_by_service(app).iter().any(|(s, usd)| *usd > 0.0 && prices::is_estimated_service(s))
}

/// Said before the card is posted: a call that can't be made (no key, not Pro, a bad argument) or would pass
/// the day's limit is refused here, without asking. Returns the text the Bot is told.
pub fn refuse(app: &App, tool: &str, input: &Value) -> Option<String> {
    if !app.plugins.is_pro() {
        return Some(format!("{PRO_MEDIA}. Nothing was made. Tell the user in one line."));
    }
    let pl = match plan(&app.plugins, tool, input) {
        Ok(p) => p,
        Err(e) => return Some(format!("{e} Nothing was made.")),
    };
    let q = quote_of(&pl);
    if let Some(cap) = store::daily_cap(app) {
        let spent = crate::features::all_limits::spent(app, "media", "day");
        match q.usd {
            None => return Some(format!("The daily limit is ${cap:.2}, and the price of this is not known, so it can't be checked. Nothing was made. The user can raise or remove the limit in Apps, under Voice, music and media.")),
            Some(u) if spent + u > cap + 1e-9 => {
                return Some(format!("This would pass the daily limit of ${cap:.2} (${spent:.2} spent today, this costs about ${u:.2}). Nothing was made. The user can raise the limit in Apps, under Voice, music and media."))
            }
            _ => {}
        }
    }
    None
}

// ---- HTTP ----

/// The address of a service. Tests and local development can point it at a fake server with
/// `VECTOBOTS_TEST_BASE_<SERVICE>`; a release build ignores that.
fn base(service: &str) -> String {
    #[cfg(any(test, debug_assertions))]
    if let Ok(v) = std::env::var(format!("VECTOBOTS_TEST_BASE_{}", service.to_uppercase())) {
        if !v.trim().is_empty() {
            return v.trim().trim_end_matches('/').to_string();
        }
    }
    match service {
        "elevenlabs" => "https://api.elevenlabs.io",
        "fishaudio" => "https://api.fish.audio",
        "lyria" => "https://generativelanguage.googleapis.com",
        "higgsfield" => "https://api.higgsfield.ai",
        "seedance" => "https://ark.ap-southeast.bytepluses.com",
        _ => "https://invalid.example",
    }
    .to_string()
}

fn tuned(var: &str, default: u64) -> u64 {
    #[cfg(any(test, debug_assertions))]
    if let Some(v) = std::env::var(var).ok().and_then(|v| v.parse().ok()) {
        return v;
    }
    let _ = var;
    default
}

fn client() -> reqwest::Client {
    // No redirects: a key header must never follow a redirect to another host.
    reqwest::Client::builder().timeout(Duration::from_secs(150)).redirect(reqwest::redirect::Policy::none()).build().unwrap_or_default()
}

fn key_of(app: &App, service: &str) -> Result<String, String> {
    app.plugins.service_key(service).ok_or_else(|| format!("{} isn't connected", prices::service_name(service)))
}

/// Text meant for a Bot or the web app, with every saved key removed from it.
pub fn scrub(app: &App, text: &str) -> String {
    let mut out = text.to_string();
    for s in SERVICES {
        if let Some(k) = app.plugins.service_key(s) {
            for part in std::iter::once(k.clone()).chain(k.split(':').map(String::from)) {
                if part.len() >= 6 {
                    out = out.replace(&part, "[key]");
                }
            }
        }
    }
    out
}

async fn said_no(service: &str, r: reqwest::Response) -> String {
    // Only a short fixed text by kind of status: the service's own words are never passed on.
    let code = r.status().as_u16();
    let why = match code {
        401 | 403 => "It refused the key. The user may need to check it in Apps, under Voice, music and media.",
        402 => "The account may be out of money.",
        400 | 422 => "It did not accept the request. Try a shorter or simpler one.",
        429 => "Too many requests right now. Try again in a little while.",
        500..=599 => "It had a problem on its side. Try again later.",
        _ => "",
    };
    format!("{} said no (HTTP {code}). {why}", prices::service_name(service)).trim().to_string()
}

fn net_err(service: &str, e: reqwest::Error) -> String {
    // reqwest's own text can carry the address; give only the kind.
    let kind = if e.is_timeout() { "took too long" } else if e.is_connect() { "could not be reached" } else { "failed" };
    format!("{} {kind}. Nothing was charged that VectoBots knows of.", prices::service_name(service))
}

fn url_ok(service: &str, url: &str) -> bool {
    if url.starts_with("https://") {
        return true;
    }
    #[cfg(any(test, debug_assertions))]
    if std::env::var(format!("VECTOBOTS_TEST_BASE_{}", service.to_uppercase())).is_ok_and(|b| !b.is_empty() && url.starts_with(b.trim_end_matches('/'))) {
        return true;
    }
    let _ = service;
    false
}

async fn download(service: &str, url: &str) -> Result<Vec<u8>, String> {
    if !url_ok(service, url) {
        return Err(format!("{} gave an address that is not safe to open", prices::service_name(service)));
    }
    // The same public-address check and pin as the page reader. Only a test or dev build may fetch from this computer.
    let allow_local = cfg!(any(test, debug_assertions)) && std::env::var(format!("VECTOBOTS_TEST_BASE_{}", service.to_uppercase())).is_ok_and(|b| !b.is_empty() && url.starts_with(b.trim_end_matches('/')));
    let (u, host, addr) = crate::plugins::resolve_public(url, allow_local).await.map_err(|_| format!("{} gave an address that is not safe to open", prices::service_name(service)))?;
    let pinned = reqwest::Client::builder().timeout(Duration::from_secs(150)).redirect(reqwest::redirect::Policy::none()).no_proxy().resolve(&host, addr).build().map_err(|_| "Couldn't start the download".to_string())?;
    let r = pinned.get(u).send().await.map_err(|e| net_err(service, e))?;
    if !r.status().is_success() {
        return Err(format!("The finished file could not be downloaded (HTTP {}).", r.status().as_u16()));
    }
    if r.content_length().is_some_and(|n| n > MAX_FILE) {
        return Err("The finished file is over 100 MB, too big to keep".into());
    }
    let b = r.bytes().await.map_err(|e| net_err(service, e))?;
    if b.len() as u64 > MAX_FILE {
        return Err("The finished file is over 100 MB, too big to keep".into());
    }
    Ok(b.to_vec())
}

// ---- Saving ----

/// Writes the result into the Bot's own folder and puts it in the Library. Returns the path a Bot can share.
fn save(app: &App, bot: &crate::db::Bot, kind: &str, ext: &str, bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("The service sent an empty file".into());
    }
    let home = crate::screen::bot_home(&app.cfg.workspace, &bot.name);
    let dir = home.join("Media");
    std::fs::create_dir_all(&dir).map_err(|_| "Couldn't make the Media folder".to_string())?;
    let name = format!("{kind}-{}-{}.{ext}", chrono::Local::now().format("%Y%m%d-%H%M%S"), crate::short_id());
    let path = dir.join(&name);
    std::fs::write(&path, bytes).map_err(|_| "Couldn't save the file".to_string())?;
    crate::features::files::add_to_library(app, &bot.id, &path.to_string_lossy(), "bot", 0)?;
    let rel = path.strip_prefix(&app.cfg.workspace).unwrap_or(&path);
    Ok(rel.to_string_lossy().into_owned())
}

// ---- Calls ----

pub async fn call(app: &App, bot: &crate::db::Bot, tool: &str, args: &Value) -> CallResult {
    if !app.plugins.is_pro() {
        return Err(PRO_MEDIA.into());
    }
    let r = match tool {
        "list_media_services" => list(app, args).await,
        "check_media_job" => check_job(app, bot, args).await,
        "speak" | "make_music" | "make_image" | "make_video" => generate(app, bot, tool, args).await,
        other => Err(format!("{other} is not built yet")),
    };
    r.map(|t| scrub(app, &t)).map_err(|e| scrub(app, &e))
}

async fn generate(app: &App, bot: &crate::db::Bot, tool: &str, args: &Value) -> CallResult {
    // Again here, in case the limit moved meanwhile. (The forwarder never lets a paid tool in without a fresh OK on these exact arguments.)
    if let Some(no) = refuse(app, tool, args) {
        return Err(no);
    }
    let pl = plan(&app.plugins, tool, args)?;
    let q = quote_of(&pl);
    let service = service_of(&pl);
    let key = key_of(app, service)?;
    match &pl {
        Plan::Speak { service, model, voice, text } => {
            let bytes = if *service == "elevenlabs" { elevenlabs_speak(app, &key, model, voice.as_deref(), text).await? } else { fish_speak(&key, model, voice.as_deref(), text).await? };
            let path = save(app, bot, "speech", "mp3", &bytes)?;
            store::add_spend(app, service, q.usd.unwrap_or(0.0));
            Ok(format!("Made the speech with {} and saved it to {path} (also in the Library). {}.", prices::service_name(service), q.words))
        }
        Plan::Music { model, seconds, prompt } => {
            let (bytes, ext, words) = lyria_make(&key, model, *seconds, prompt).await?;
            let path = save(app, bot, "music", ext, &bytes)?;
            store::add_spend(app, "lyria", q.usd.unwrap_or(0.0));
            let lyrics = if words.is_empty() { String::new() } else { format!("\nSong notes: {}", words.chars().take(600).collect::<String>()) };
            Ok(format!("Made the music with Lyria and saved it to {path} (also in the Library). {}.{lyrics}", q.words))
        }
        Plan::Image { model, prompt } => {
            let id = higgsfield_submit(&key, model, json!({ "prompt": prompt })).await?;
            store::add_spend(app, "higgsfield", q.usd.unwrap_or(0.0));
            let job = store::Job { id: format!("job-{}", crate::short_id()), bot_id: bot.id.clone(), service: "higgsfield".into(), kind: "image".into(), remote_id: id, usd: q.usd.unwrap_or(0.0), file: None };
            store::job_new(app, &job);
            run_job(app, bot, &job, &key, &q.words).await
        }
        Plan::Video { service, model, seconds, resolution, aspect, prompt } => {
            let remote = if *service == "seedance" { seedance_submit(&key, model, prompt, *seconds, resolution, aspect).await? } else { higgsfield_submit(&key, model, json!({ "prompt": prompt, "duration": seconds, "resolution": resolution, "aspect_ratio": aspect })).await? };
            store::add_spend(app, service, q.usd.unwrap_or(0.0));
            let job = store::Job { id: format!("job-{}", crate::short_id()), bot_id: bot.id.clone(), service: (*service).into(), kind: "video".into(), remote_id: remote, usd: q.usd.unwrap_or(0.0), file: None };
            store::job_new(app, &job);
            run_job(app, bot, &job, &key, &q.words).await
        }
    }
}

// ---- ElevenLabs ----
// POST /v1/text-to-speech/{voice_id}, header xi-api-key, body { text, model_id }, answer: the audio bytes.
// Voices: GET /v1/voices (xi-api-key) -> { voices: [{ voice_id, name }] }. Both from elevenlabs.io/docs/api-reference.

async fn elevenlabs_voices(key: &str) -> Result<Vec<(String, String)>, String> {
    let r = client().get(format!("{}/v1/voices", base("elevenlabs"))).header("xi-api-key", key).send().await.map_err(|e| net_err("elevenlabs", e))?;
    if !r.status().is_success() {
        return Err(said_no("elevenlabs", r).await);
    }
    let v: Value = r.json().await.map_err(|_| "ElevenLabs sent an answer VectoBots could not read".to_string())?;
    Ok(v["voices"].as_array().map(|a| a.iter().filter_map(|x| Some((x["voice_id"].as_str()?.to_string(), x["name"].as_str().unwrap_or("").to_string()))).collect()).unwrap_or_default())
}

async fn elevenlabs_speak(_app: &App, key: &str, model: &str, voice: Option<&str>, text: &str) -> Result<Vec<u8>, String> {
    let voices = elevenlabs_voices(key).await;
    let id = match (voice, &voices) {
        (Some(v), Ok(list)) => list
            .iter()
            .find(|(id, name)| id == v || name.eq_ignore_ascii_case(v))
            .map(|(id, _)| id.clone())
            .or_else(|| (v.len() >= 15 && v.chars().all(|c| c.is_ascii_alphanumeric())).then(|| v.to_string()))
            .ok_or_else(|| format!("No voice called {v}. Use list_media_services to see the voices."))?,
        (Some(v), Err(_)) => v.to_string(),
        (None, Ok(list)) => list.first().map(|(id, _)| id.clone()).ok_or("This ElevenLabs account has no voices. Pick one in your account first.")?,
        (None, Err(e)) => return Err(e.clone()),
    };
    let id: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
    let r = client()
        .post(format!("{}/v1/text-to-speech/{id}?output_format=mp3_44100_128", base("elevenlabs")))
        .header("xi-api-key", key)
        .json(&json!({ "text": text, "model_id": model }))
        .send()
        .await
        .map_err(|e| net_err("elevenlabs", e))?;
    if !r.status().is_success() {
        return Err(said_no("elevenlabs", r).await);
    }
    Ok(r.bytes().await.map_err(|e| net_err("elevenlabs", e))?.to_vec())
}

// ---- Fish Audio ----
// POST /v1/tts, header Authorization: Bearer <key>, header model: s2-pro, body { text, reference_id?, format },
// answer: the audio bytes. From docs.fish.audio/features/text-to-speech.

async fn fish_speak(key: &str, model: &str, voice: Option<&str>, text: &str) -> Result<Vec<u8>, String> {
    let mut body = json!({ "text": text, "format": "mp3" });
    if let Some(v) = voice {
        body["reference_id"] = json!(v);
    }
    let r = client().post(format!("{}/v1/tts", base("fishaudio"))).bearer_auth(key).header("model", model).json(&body).send().await.map_err(|e| net_err("fishaudio", e))?;
    if !r.status().is_success() {
        return Err(said_no("fishaudio", r).await);
    }
    Ok(r.bytes().await.map_err(|e| net_err("fishaudio", e))?.to_vec())
}

// ---- Lyria (Google Gemini API, Interactions API) ----
// POST https://generativelanguage.googleapis.com/v1beta/interactions, header x-goog-api-key,
// body { model, input }. Endpoint, header and body are from aistudio.google.com/api-reference/interactions-api
// and aistudio.google.com/docs/music-generation (2026-11-22).
// UNVERIFIED: the shape of the REST answer. The documents show it only through the SDKs: steps[] with
// type "model_output" holding content[] blocks of type "audio" (base64 `data`) and "text" (lyrics). The
// parser below walks the whole answer for those blocks instead of trusting one exact path.

fn find_blocks(v: &Value, audio: &mut Option<(String, String)>, text: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            match o.get("type").and_then(Value::as_str) {
                Some("audio") if audio.is_none() => {
                    if let Some(d) = o.get("data").and_then(Value::as_str) {
                        *audio = Some((d.to_string(), o.get("mime_type").and_then(Value::as_str).unwrap_or("").to_string()));
                    }
                }
                Some("text") => {
                    if let Some(t) = o.get("text").and_then(Value::as_str) {
                        text.push(t.to_string());
                    }
                }
                _ => {}
            }
            for x in o.values() {
                find_blocks(x, audio, text);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| find_blocks(x, audio, text)),
        _ => {}
    }
}

async fn lyria_make(key: &str, model: &str, seconds: u32, prompt: &str) -> Result<(Vec<u8>, &'static str, String), String> {
    use base64::Engine;
    let input = if model == "lyria-3.5" { format!("{prompt}\n\n(Make it about {seconds} seconds long.)") } else { prompt.to_string() };
    let r = client().post(format!("{}/v1beta/interactions", base("lyria"))).header("x-goog-api-key", key).json(&json!({ "model": model, "input": input })).send().await.map_err(|e| net_err("lyria", e))?;
    if !r.status().is_success() {
        return Err(said_no("lyria", r).await);
    }
    let v: Value = r.json().await.map_err(|_| "Lyria sent an answer VectoBots could not read".to_string())?;
    let (mut audio, mut text) = (None, vec![]);
    find_blocks(&v, &mut audio, &mut text);
    let (data, mime) = audio.ok_or("Lyria answered without any music in it. Its safety filter may have blocked the prompt.")?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|_| "Lyria's music could not be decoded".to_string())?;
    Ok((bytes, if mime.contains("wav") { "wav" } else { "mp3" }, text.join("\n")))
}

// ---- Higgsfield ----
// POST https://api.higgsfield.ai/{model path}, header Authorization: Key <id>:<secret>, JSON body.
// Answer: { status: "queued", request_id, status_url }. Poll GET /requests/{request_id}/status until status is
// completed (output in images[].url or video.url), failed, nsfw or canceled. From docs.higgsfield.ai and the
// model pages on open.higgsfield.ai (2026-11-22). The status address is built here from the request id, not taken
// from the answer, so the key can only ever go to the one host.
// UNVERIFIED: the parameter names `resolution` and `aspect_ratio` for Seedance 2.5 are from its API page; the
// image model's own parameters beyond `prompt` were not read.

async fn higgsfield_submit(key: &str, model: &str, body: Value) -> Result<String, String> {
    let r = client().post(format!("{}/{model}", base("higgsfield"))).header("Authorization", format!("Key {key}")).json(&body).send().await.map_err(|e| net_err("higgsfield", e))?;
    if !r.status().is_success() {
        return Err(said_no("higgsfield", r).await);
    }
    let v: Value = r.json().await.map_err(|_| "Higgsfield sent an answer VectoBots could not read".to_string())?;
    v["request_id"].as_str().map(String::from).ok_or_else(|| "Higgsfield did not say which request this is".to_string())
}

// ---- Seedance (BytePlus ModelArk) ----
// POST https://ark.ap-southeast.bytepluses.com/api/v3/contents/generations/tasks, header Authorization: Bearer,
// body { model, content: [{ type: "text", text: "<prompt> --rs 720p --rt 16:9 --dur 5" }] }; answer { id }.
// Poll GET .../tasks/{id}: { status: "succeeded", content: { video_url } } (status values include queued, running,
// succeeded). From docs.byteplus.com ModelArk "Create a video generation task" and "Retrieve a video generation
// task" (2026-11-22). UNVERIFIED: the failure status words ("failed", "cancelled", "expired") and whether the model
// id `dreamina-seedance-2-5-260628` (seen in the playground link) is the one an API key may use.

async fn seedance_submit(key: &str, model: &str, prompt: &str, seconds: u32, resolution: &str, aspect: &str) -> Result<String, String> {
    let text = format!("{prompt} --rs {resolution} --rt {aspect} --dur {seconds}");
    let r = client()
        .post(format!("{}/api/v3/contents/generations/tasks", base("seedance")))
        .bearer_auth(key)
        .json(&json!({ "model": model, "content": [{ "type": "text", "text": text }] }))
        .send()
        .await
        .map_err(|e| net_err("seedance", e))?;
    if !r.status().is_success() {
        return Err(said_no("seedance", r).await);
    }
    let v: Value = r.json().await.map_err(|_| "Seedance sent an answer VectoBots could not read".to_string())?;
    v["id"].as_str().map(String::from).ok_or_else(|| "Seedance did not say which task this is".to_string())
}

// ---- Jobs: submit, then poll with a cap ----

enum Poll {
    Pending,
    Done(String),
    Failed(String),
}

async fn poll_once(service: &str, key: &str, remote: &str) -> Result<Poll, String> {
    let remote: String = remote.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    if service == "seedance" {
        let r = client().get(format!("{}/api/v3/contents/generations/tasks/{remote}", base("seedance"))).bearer_auth(key).send().await.map_err(|e| net_err(service, e))?;
        if !r.status().is_success() {
            return Err(said_no(service, r).await);
        }
        let v: Value = r.json().await.map_err(|_| "Seedance sent an answer VectoBots could not read".to_string())?;
        return Ok(match v["status"].as_str().unwrap_or("") {
            "succeeded" => match v["content"]["video_url"].as_str() {
                Some(u) => Poll::Done(u.to_string()),
                None => Poll::Failed("Seedance said it was done but gave no video".into()),
            },
            s @ ("failed" | "cancelled" | "canceled" | "expired") => Poll::Failed(format!("Seedance could not make the video ({s}). Seedance charges only for videos that were made.")),
            _ => Poll::Pending,
        });
    }
    let r = client().get(format!("{}/requests/{remote}/status", base("higgsfield"))).header("Authorization", format!("Key {key}")).send().await.map_err(|e| net_err(service, e))?;
    if !r.status().is_success() {
        return Err(said_no(service, r).await);
    }
    let v: Value = r.json().await.map_err(|_| "Higgsfield sent an answer VectoBots could not read".to_string())?;
    Ok(match v["status"].as_str().unwrap_or("") {
        "completed" => match v["video"]["url"].as_str().or_else(|| v["images"][0]["url"].as_str()).or_else(|| v["image"]["url"].as_str()) {
            Some(u) => Poll::Done(u.to_string()),
            None => Poll::Failed("Higgsfield said it was done but gave no file".into()),
        },
        "failed" => Poll::Failed("Higgsfield could not make it.".into()),
        "nsfw" => Poll::Failed("Higgsfield refused it (content check).".into()),
        "canceled" => Poll::Failed("The request was canceled.".into()),
        _ => Poll::Pending,
    })
}

/// Polls until the job ends or the cap passes. A job still running gives back its id.
async fn run_job(app: &App, bot: &crate::db::Bot, job: &store::Job, key: &str, price_words: &str) -> CallResult {
    let gap = Duration::from_millis(tuned("VECTOBOTS_TEST_MEDIA_POLL_MS", 4000));
    let cap = Duration::from_millis(tuned("VECTOBOTS_TEST_MEDIA_WAIT_MS", 50_000));
    let started = std::time::Instant::now();
    loop {
        match poll_once(&job.service, key, &job.remote_id).await {
            Ok(Poll::Done(url)) => return finish(app, bot, job, &url, price_words).await,
            Ok(Poll::Failed(why)) => {
                store::add_spend(app, &job.service, -job.usd);
                return Err(format!("{why} The {} was not charged to your daily count.", job.kind));
            }
            Ok(Poll::Pending) => {}
            // A hiccup while waiting: the job itself is fine, ask again later.
            Err(_) if started.elapsed() >= cap => break,
            Err(_) => {}
        }
        if started.elapsed() + gap >= cap {
            break;
        }
        tokio::time::sleep(gap).await;
    }
    Ok(format!(
        "Started, and it is not ready yet (a {} takes a while). The job id is {}. Ask again with check_media_job in a minute or two. It does not charge again. {price_words}.",
        job.kind, job.id
    ))
}

async fn finish(app: &App, bot: &crate::db::Bot, job: &store::Job, url: &str, price_words: &str) -> CallResult {
    let bytes = download(&job.service, url).await?;
    let ext = if job.kind == "image" { image_ext(&bytes, url) } else { "mp4" };
    let path = save(app, bot, &job.kind, ext, &bytes)?;
    store::job_set_file(app, &job.id, &path);
    Ok(format!("Made the {} with {} and saved it to {path} (also in the Library). {price_words}.", job.kind, prices::service_name(&job.service)))
}

fn image_ext(bytes: &[u8], url: &str) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        "jpg"
    } else if bytes.starts_with(b"RIFF") {
        "webp"
    } else if url.split('?').next().is_some_and(|u| u.ends_with(".png")) {
        "png"
    } else {
        "jpg"
    }
}

async fn check_job(app: &App, bot: &crate::db::Bot, args: &Value) -> CallResult {
    let id = args["job"].as_str().map(str::trim).unwrap_or("");
    let job = store::job_get(app, id).filter(|j| j.bot_id == bot.id).ok_or("No job with that id for you")?;
    if let Some(f) = &job.file {
        return Ok(format!("Already done. The {} is saved at {f} (also in the Library).", job.kind));
    }
    let key = key_of(app, &job.service)?;
    match poll_once(&job.service, &key, &job.remote_id).await? {
        Poll::Pending => Ok(format!("Not ready yet. Ask again in a minute or two (job {}).", job.id)),
        Poll::Failed(why) => {
            store::add_spend(app, &job.service, -job.usd);
            store::job_set_file(app, &job.id, "failed");
            Err(why)
        }
        Poll::Done(url) => finish(app, bot, &job, &url, "No new charge").await,
    }
}

// ---- Free: list ----

async fn list(app: &App, args: &Value) -> CallResult {
    let only = args["service"].as_str().filter(|s| !s.is_empty());
    let mut out = String::new();
    for s in services() {
        if only.is_some_and(|o| o != s.id) {
            continue;
        }
        let on = has_key(&app.plugins, s.id);
        out += &format!("{}: {} ({})\n", s.name, if on { "connected" } else { "not connected" }, s.makes);
        if on && s.id == "elevenlabs" {
            if let Ok(key) = key_of(app, "elevenlabs") {
                match elevenlabs_voices(&key).await {
                    Ok(v) => {
                        for (id, name) in v.iter().take(40) {
                            out += &format!("  voice: {name} (id {id})\n");
                        }
                    }
                    Err(e) => out += &format!("  could not list voices: {e}\n"),
                }
            }
        }
        if on && s.id == "fishaudio" {
            out += "  voices: pass a voice id from fish.audio as `voice`, or leave it out for the default\n";
        }
    }
    out += &format!(
        "\nPrices VectoBots uses (written {}): ElevenLabs $0.04 to $0.08 per 1,000 characters, Fish Audio $15 per million bytes of text, Lyria $0.04 per 30 second clip and $0.08 per full song, Seedance about $0.10 to $0.57 per second of video by size, Higgsfield about $0.12 per second of video and about $0.09 per image. Every paid call shows its exact price to the user first.\n",
        prices::WRITTEN
    );
    out += &format!("Spent today through VectoBots: ${:.2}.\n", store::spent_today(app));
    Ok(out)
}

/// A cheap, free call that tells the user whether a saved key is accepted. Only for services that have a
/// free "who am I" request. Used by the "Check" button on the web page.
pub async fn check_key(app: &App, service: &str) -> Result<Option<bool>, String> {
    let key = key_of(app, service)?;
    let r = match service {
        // GET /v1/user (xi-api-key). UNVERIFIED: that every key scope may read /v1/user; /v1/voices is used instead.
        "elevenlabs" => client().get(format!("{}/v1/voices", base("elevenlabs"))).header("xi-api-key", &key).send().await,
        // GET /v1beta/models lists models and is free.
        "lyria" => client().get(format!("{}/v1beta/models", base("lyria"))).header("x-goog-api-key", &key).send().await,
        _ => return Ok(None),
    };
    let r = r.map_err(|e| net_err(service, e))?;
    let s = r.status();
    if s.is_success() {
        Ok(Some(true))
    } else if s.as_u16() == 401 || s.as_u16() == 403 {
        Ok(Some(false))
    } else {
        Err(format!("{} answered HTTP {} when asked to check the key", prices::service_name(service), s.as_u16()))
    }
}
