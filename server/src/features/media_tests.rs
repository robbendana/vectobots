//! Tests for the voice, music and media keys. A child of `media_keys`. Nothing here reaches a real service:
//! every service address points at a small fake server on this machine (`VECTOBOTS_TEST_BASE_<SERVICE>`).

use super::*;
use crate::db::Db;
use crate::plugins::Plugins;
use crate::runner::Config;
use axum::http::StatusCode;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const KEY: &str = "sk-TESTKEY-0123456789abcdef";
const HF_KEY: &str = "hfid-AAAA1111:hfsecret-BBBB2222";

// ---- The fake services ----

#[derive(Clone, Debug)]
struct Rec {
    method: String,
    path: String,
    /// authorization, xi-api-key, x-goog-api-key, model (the headers a key could ride in)
    heads: Vec<(String, String)>,
    body: String,
}

static LOG: Mutex<Vec<Rec>> = Mutex::new(Vec::new());
static SLOW_DONE: AtomicBool = AtomicBool::new(false);

fn recs(marker: &str) -> Vec<Rec> {
    LOG.lock().unwrap().iter().filter(|r| r.body.contains(marker) || r.path.contains(marker)).cloned().collect()
}

fn head<'a>(r: &'a Rec, name: &str) -> Option<&'a str> {
    r.heads.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

async fn fake_service(req: axum::extract::Request) -> axum::response::Response {
    use axum::response::IntoResponse;
    let (parts, body) = req.into_parts();
    let bytes = axum::body::to_bytes(body, 1 << 20).await.unwrap_or_default();
    let body = String::from_utf8_lossy(&bytes).to_string();
    let path = parts.uri.path().to_string();
    let heads: Vec<(String, String)> = ["authorization", "xi-api-key", "x-goog-api-key", "model"]
        .iter()
        .filter_map(|h| parts.headers.get(*h).and_then(|v| v.to_str().ok()).map(|v| (h.to_string(), v.to_string())))
        .collect();
    LOG.lock().unwrap().push(Rec { method: parts.method.to_string(), path: path.clone(), heads: heads.clone(), body: body.clone() });
    let host = parts.headers.get("host").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let me = format!("http://{host}");
    let json = |v: Value| (StatusCode::OK, axum::Json(v)).into_response();
    // A request that says "refuse-me" is refused, and the refusal text echoes the key header back (the worst case).
    if body.contains("refuse-me") {
        let echoed = heads.iter().map(|(_, v)| v.clone()).collect::<Vec<_>>().join(" ");
        return (StatusCode::UNAUTHORIZED, format!("{{\"detail\":\"bad key {echoed}\"}}")).into_response();
    }
    match (parts.method.as_str(), path.as_str()) {
        ("GET", "/v1/voices") => json(json!({ "voices": [{ "voice_id": "voiceidAAAAAAAAAAAAAAA", "name": "Rachel" }, { "voice_id": "voiceidBBBBBBBBBBBBBBB", "name": "Marco" }] })),
        ("GET", "/v1beta/models") => json(json!({ "models": [] })),
        ("POST", p) if p.starts_with("/v1/text-to-speech/") => (StatusCode::OK, b"ID3fake-elevenlabs-audio".to_vec()).into_response(),
        ("POST", "/v1/tts") => (StatusCode::OK, b"ID3fake-fish-audio".to_vec()).into_response(),
        ("POST", "/v1beta/interactions") => {
            use base64::Engine;
            let data = base64::engine::general_purpose::STANDARD.encode(b"ID3fake-lyria-music");
            json(json!({ "id": "i1", "steps": [{ "type": "model_output", "content": [{ "type": "text", "text": "[Verse] la la" }, { "type": "audio", "mime_type": "audio/mpeg", "data": data }] }] }))
        }
        ("POST", "/api/v3/contents/generations/tasks") => json(json!({ "id": if body.contains("slow") { "slow-sd" } else { "fast-sd" } })),
        ("GET", p) if p.starts_with("/api/v3/contents/generations/tasks/") => {
            let id = p.rsplit('/').next().unwrap_or("");
            if id.starts_with("slow") && !SLOW_DONE.load(Ordering::SeqCst) {
                json(json!({ "id": id, "status": "running" }))
            } else {
                json(json!({ "id": id, "status": "succeeded", "content": { "video_url": format!("{me}/files/video.mp4") } }))
            }
        }
        ("GET", p) if p.starts_with("/requests/") && p.ends_with("/status") => {
            let id = p.trim_start_matches("/requests/").trim_end_matches("/status");
            if id.starts_with("slow") && !SLOW_DONE.load(Ordering::SeqCst) {
                json(json!({ "status": "queued", "request_id": id }))
            } else if id.starts_with("img") {
                json(json!({ "status": "completed", "request_id": id, "images": [{ "url": format!("{me}/files/image.png") }] }))
            } else {
                json(json!({ "status": "completed", "request_id": id, "video": { "url": format!("{me}/files/video.mp4") } }))
            }
        }
        ("POST", p) if p.starts_with("/bytedance/") || p.starts_with("/higgsfield-ai/") => {
            let id = if p.starts_with("/higgsfield-ai/") { "img-1" } else if body.contains("slow") { "slow-hf" } else { "fast-hf" };
            json(json!({ "status": "queued", "request_id": id, "status_url": "https://elsewhere.example/never-used" }))
        }
        ("GET", "/files/video.mp4") => (StatusCode::OK, b"\x00\x00\x00\x18ftypmp42fake-video".to_vec()).into_response(),
        ("GET", "/files/image.png") => (StatusCode::OK, b"\x89PNG\r\n\x1a\nfake-image".to_vec()).into_response(),
        _ => (StatusCode::NOT_FOUND, "no such fake route").into_response(),
    }
}

fn fake() -> String {
    static BASE: OnceLock<String> = OnceLock::new();
    BASE.get_or_init(|| {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.set_nonblocking(true).unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(async move {
                let l = tokio::net::TcpListener::from_std(l).unwrap();
                axum::serve(l, axum::Router::new().fallback(fake_service)).await.unwrap();
            });
        });
        for s in ["ELEVENLABS", "FISHAUDIO", "LYRIA", "HIGGSFIELD", "SEEDANCE"] {
            unsafe { std::env::set_var(format!("VECTOBOTS_TEST_BASE_{s}"), &base) };
        }
        unsafe {
            std::env::set_var("VECTOBOTS_TEST_MEDIA_POLL_MS", "20");
            std::env::set_var("VECTOBOTS_TEST_MEDIA_WAIT_MS", "400");
        }
        base
    })
    .clone()
}

// ---- A real App on a temp folder ----

struct W {
    app: Arc<App>,
    dir: PathBuf,
    bot: crate::db::Bot,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world(pro: bool) -> W {
    fake();
    let dir = std::env::temp_dir().join(format!("media-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    #[cfg(feature = "saas")]
    if !pro {
        crate::license::force_free_for_test(&dir.join("data"));
    }
    #[cfg(not(feature = "saas"))]
    let _ = pro;
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let mut app = App::new(
        db,
        Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "none".into() },
        None,
    );
    // The test's own encryption key (the process-wide one would be shared between tests).
    Arc::get_mut(&mut app).unwrap().plugins = Plugins::with_key(&dir.join("data"), Some([9u8; 32]));
    let bot = app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    W { app, dir, bot }
}

fn user() -> Extension<Caller> {
    Extension(Caller::User)
}
fn botc() -> Extension<Caller> {
    Extension(Caller::Bot)
}

async fn save(w: &W, service: &str, key: &str) {
    save_key(State(w.app.clone()), user(), Path(service.into()), Json(json!({ "key": key }))).await.unwrap_or_else(|e| panic!("save {service}: {}", e.1));
}

/// A Bot's MCP call through the real built-in handler.
async fn mcp(w: &W, method: &str, params: Value) -> Value {
    let plugin = w.app.plugins.get("media").expect("the media app should be added");
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
    let resp = crate::builtin::handle(&w.app, &w.bot, &plugin, body.as_bytes()).await;
    let bytes = axum::body::to_bytes(resp.into_body(), 1 << 22).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn tool(w: &W, name: &str, args: Value) -> (bool, String) {
    let r = mcp(w, "tools/call", json!({ "name": name, "arguments": args })).await;
    let text = r["result"]["content"][0]["text"].as_str().unwrap_or_else(|| r["error"]["message"].as_str().unwrap_or("")).to_string();
    (r["result"]["isError"] != true && r["error"].is_null(), text)
}

async fn answer_next_card(app: Arc<App>, bot_id: String, label: &'static str) -> Value {
    for _ in 0..300 {
        if let Some(m) = app.db.last_message(&bot_id)
            && let Some(q) = m.question.clone()
            && q["approval"] == true
            && q["picked"].is_null()
            && let Some(tx) = app.take_waiter(m.id)
        {
            let _ = tx.send(label.to_string());
            return q;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no approval card appeared");
}

fn library_rows(w: &W) -> Vec<(String, String)> {
    w.app.db.with(|c| {
        let mut s = c.prepare("SELECT name, path FROM files WHERE bot_id = ? ORDER BY id").unwrap();
        s.query_map([&w.bot.id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect()
    })
}

// ---- Tests ----

#[tokio::test]
async fn every_route_refuses_a_bot() {
    let w = world(true);
    let denied = |e: ApiError| assert_eq!(e.0, StatusCode::FORBIDDEN, "{}", e.1);
    denied(overview(State(w.app.clone()), botc()).await.unwrap_err());
    denied(save_key(State(w.app.clone()), botc(), Path("elevenlabs".into()), Json(json!({ "key": KEY }))).await.unwrap_err());
    denied(remove_key(State(w.app.clone()), botc(), Path("elevenlabs".into())).await.unwrap_err());
    denied(check_key(State(w.app.clone()), botc(), Path("elevenlabs".into())).await.unwrap_err());
    denied(set_cap(State(w.app.clone()), botc(), Json(json!({ "usd": 5 }))).await.unwrap_err());
    // And nothing was saved or changed by those tries.
    assert!(!w.app.plugins.has_service_key("elevenlabs"));
    assert_eq!(daily_cap(&w.app), None);
    // The user is let in.
    assert_eq!(overview(State(w.app.clone()), user()).await.unwrap().0["pro"], true);
    // An unknown service is not found.
    assert_eq!(save_key(State(w.app.clone()), user(), Path("nope".into()), Json(json!({ "key": KEY }))).await.unwrap_err().0, StatusCode::NOT_FOUND);
}

#[cfg(feature = "saas")]
#[tokio::test]
async fn free_cannot_save_a_key_and_the_tools_stay_off() {
    let w = world(false);
    let e = save_key(State(w.app.clone()), user(), Path("elevenlabs".into()), Json(json!({ "key": KEY }))).await.unwrap_err();
    assert_eq!((e.0, e.1.as_str()), (StatusCode::FORBIDDEN, "\u{1}pro_media\u{1}Extra keys are part of Pro"));
    let body = axum::body::to_bytes(axum::response::IntoResponse::into_response(e).into_body(), 1 << 16).await.unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), json!({ "error": "Extra keys are part of Pro", "code": "pro_media" }));
    assert!(!w.app.plugins.has_service_key("elevenlabs"));
    assert!(w.app.plugins.get("media").is_none(), "no app is added on Free");
    let v = overview(State(w.app.clone()), user()).await.unwrap().0;
    assert_eq!((v["pro"].clone(), v["proNote"].clone()), (json!(false), json!("Extra keys are part of Pro")));
    // Removing a key is always allowed. A key saved while Pro does nothing after a drop to Free.
    let p = world(true);
    save(&p, "elevenlabs", KEY).await;
    assert!(crate::builtin::ready(&p.app.plugins, "media"));
    crate::license::force_free_for_test(&p.dir.join("data"));
    assert!(!crate::builtin::ready(&p.app.plugins, "media"));
    let (ok, text) = tool(&p, "speak", json!({ "text": "hola" })).await;
    assert!(!ok && text == "Extra keys are part of Pro", "{text}");
    assert!(remove_key(State(p.app.clone()), user(), Path("elevenlabs".into())).await.is_ok());
    assert!(!p.app.plugins.has_service_key("elevenlabs"));
}

#[tokio::test]
async fn the_first_key_adds_the_app_with_nobody_on_and_tools_follow_the_keys() {
    let w = world(true);
    assert!(w.app.plugins.get("media").is_none());
    save(&w, "fishaudio", KEY).await;
    let p = w.app.plugins.get("media").unwrap();
    assert_eq!(p.name, "Voice, music and media");
    assert!(crate::builtin::is_builtin(&p));
    assert_eq!(p.access.get("*"), Some(&Level::None));
    assert!(!w.app.plugins.may_use(&w.bot.id, &p), "nobody may use it until the user switches a Bot on");
    // Only Fish Audio has a key: the voice tool and the free list, nothing else.
    let names = |r: &Value| r["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&mcp(&w, "tools/list", json!({})).await), vec!["list_media_services", "speak"]);
    save(&w, "higgsfield", HF_KEY).await;
    save(&w, "lyria", KEY).await;
    assert_eq!(names(&mcp(&w, "tools/list", json!({})).await), vec!["list_media_services", "speak", "make_music", "make_image", "make_video", "check_media_job"]);
    // A tool with no key is not callable either.
    remove_key(State(w.app.clone()), user(), Path("lyria".into())).await.unwrap();
    let r = mcp(&w, "tools/call", json!({ "name": "make_music", "arguments": { "prompt": "x" } })).await;
    assert_eq!(r["error"]["code"], -32602);
    // Levels and the always-ask rule: every generation is Change and paid, the free ones are Read.
    for t in ["speak", "make_music", "make_image", "make_video"] {
        assert!(crate::builtin::is_paid("media", t), "{t}");
        assert_eq!(crate::builtin::level_of("media", t), Level::Change);
    }
    for t in ["list_media_services", "check_media_job"] {
        assert!(!crate::builtin::is_paid("media", t));
        assert_eq!(crate::builtin::level_of("media", t), Level::Read);
    }
    // The first Higgsfield key must be written ID:SECRET.
    let e = save_key(State(w.app.clone()), user(), Path("higgsfield".into()), Json(json!({ "key": "nocolon123456" }))).await.unwrap_err();
    assert_eq!(e.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_app_stays_built_in_after_a_restart() {
    let w = world(true);
    save(&w, "elevenlabs", KEY).await;
    let again = Plugins::with_key(&w.dir.join("data"), Some([9u8; 32]));
    let p = again.get("media").unwrap();
    assert!(!p.custom, "a built-in app must not be turned into a by-address app on load");
    assert!(crate::builtin::is_builtin(&p));
    assert!(again.has_service_key("elevenlabs"));
}

#[tokio::test]
async fn a_key_never_shows_in_answers_lists_logs_files_or_errors() {
    let w = world(true);
    for (s, k) in [("elevenlabs", KEY), ("fishaudio", "fish-SECRET-9999999999"), ("lyria", "AIza-SECRET-8888888888"), ("higgsfield", HF_KEY), ("seedance", "ark-SECRET-7777777777")] {
        save(&w, s, k).await;
    }
    let secrets = [KEY, "fish-SECRET-9999999999", "AIza-SECRET-8888888888", "hfid-AAAA1111", "hfsecret-BBBB2222", "ark-SECRET-7777777777"];
    let clean = |what: &str, text: &str| {
        for s in secrets {
            assert!(!text.contains(s), "{what} leaked {s}: {text}");
        }
    };
    clean("overview", &overview(State(w.app.clone()), user()).await.unwrap().0.to_string());
    clean("plugins view", &w.app.plugins.view().to_string());
    clean("tools/list", &mcp(&w, "tools/list", json!({})).await.to_string());
    clean("list_media_services", &tool(&w, "list_media_services", json!({})).await.1);
    // The service itself echoes the key back in its refusal (the worst case): the Bot is told nothing of it.
    for (name, args) in [("speak", json!({ "text": "refuse-me one" })), ("make_music", json!({ "prompt": "refuse-me two" })), ("make_image", json!({ "prompt": "refuse-me three" })), ("make_video", json!({ "prompt": "refuse-me four", "service": "seedance" })), ("make_video", json!({ "prompt": "refuse-me five", "service": "higgsfield" }))] {
        let (ok, text) = tool(&w, name, args).await;
        assert!(!ok, "{name} should fail");
        assert!(text.contains("HTTP 401"), "{name}: {text}");
        clean(name, &text);
    }
    // The approval card, the Activity log, every saved message and the files on disk.
    let (card_task, card) = (tokio::spawn(answer_next_card(w.app.clone(), w.bot.id.clone(), "Approve")), crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__speak", &json!({ "text": "card text" })).await);
    clean("approval card", &card_task.await.unwrap().to_string());
    clean("gate answer", &card.unwrap().to_string());
    let activity: String = w.app.db.with(|c| {
        let mut s = c.prepare("SELECT text FROM activity").unwrap();
        s.query_map([], |r| r.get::<_, String>(0)).unwrap().flatten().collect::<Vec<_>>().join("\n")
    });
    clean("activity", &activity);
    let messages: String = w.app.db.with(|c| {
        let mut s = c.prepare("SELECT text || coalesce(question, '') FROM messages").unwrap();
        s.query_map([], |r| r.get::<_, String>(0)).unwrap().flatten().collect::<Vec<_>>().join("\n")
    });
    clean("messages", &messages);
    let on_disk = std::fs::read(w.dir.join("data").join(crate::plugins::SECRETS_FILE)).unwrap();
    for s in secrets {
        assert!(!on_disk.windows(s.len()).any(|x| x == s.as_bytes()), "plugins.secrets holds {s} in plain text");
    }
    let store = std::fs::read_to_string(w.dir.join("data").join(crate::plugins::FILE)).unwrap();
    clean("plugins.json", &store);
    // The key did reach the service in the right header, and only there.
    assert!(recs("refuse-me one").iter().any(|r| head(r, "xi-api-key") == Some(KEY)));
}

#[tokio::test]
async fn speak_with_elevenlabs_saves_a_file_in_the_library_and_counts_the_spend() {
    let w = world(true);
    save(&w, "elevenlabs", KEY).await;
    let text = format!("marker-speak-el {}", "a".repeat(984)); // 1000 characters
    let (ok, out) = tool(&w, "speak", json!({ "text": text, "voice": "marco" })).await;
    assert!(ok, "{out}");
    assert!(out.contains("Bots/Anchor/Media/speech-") && out.contains(".mp3") && out.contains("$0.08"), "{out}");
    assert!(!out.contains(KEY));
    // The file is on disk, inside the Bot's folder, and in the Library.
    let rel = out.split("saved it to ").nth(1).unwrap().split(' ').next().unwrap();
    assert_eq!(std::fs::read(w.dir.join(rel)).unwrap(), b"ID3fake-elevenlabs-audio");
    let rows = library_rows(&w);
    assert_eq!(rows.len(), 1);
    assert!(rows[0].0.starts_with("speech-") && rows[0].0.ends_with(".mp3"));
    // What the service was sent: Marco's id (found by name), the key in xi-api-key only, the model.
    let r = recs("marker-speak-el").pop().unwrap();
    assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", "/v1/text-to-speech/voiceidBBBBBBBBBBBBBBB"));
    assert_eq!(head(&r, "xi-api-key"), Some(KEY));
    assert_eq!(head(&r, "authorization"), None);
    assert!(r.body.contains("\"model_id\":\"eleven_multilingual_v2\""));
    // Today's spend: $0.08, shown on the page's answer too.
    assert!((spent_today(&w.app) - 0.08).abs() < 1e-9);
    assert_eq!(overview(State(w.app.clone()), user()).await.unwrap().0["todayUsd"], 0.08);
    // An unknown voice name is told plainly and costs nothing.
    let (ok, out) = tool(&w, "speak", json!({ "text": "marker-speak-no", "voice": "Nobody Here" })).await;
    assert!(!ok && out.contains("No voice called Nobody Here"), "{out}");
    assert!((spent_today(&w.app) - 0.08).abs() < 1e-9);
}

#[tokio::test]
async fn speak_with_fish_audio_uses_bearer_and_the_model_header() {
    let w = world(true);
    save(&w, "fishaudio", "fish-KEY-1234567890").await;
    let (ok, out) = tool(&w, "speak", json!({ "text": "marker-speak-fish", "voice": "9a9cf47702da476aa4629e2506d4a857" })).await;
    assert!(ok, "{out}");
    assert!(out.contains("Fish Audio"));
    let r = recs("marker-speak-fish").pop().unwrap();
    assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", "/v1/tts"));
    assert_eq!(head(&r, "authorization"), Some("Bearer fish-KEY-1234567890"));
    assert_eq!(head(&r, "model"), Some("s2-pro"));
    assert!(r.body.contains("\"reference_id\":\"9a9cf47702da476aa4629e2506d4a857\"") && r.body.contains("\"format\":\"mp3\""));
    let rows = library_rows(&w);
    assert_eq!(rows.len(), 1);
}

#[tokio::test]
async fn music_with_lyria_reads_the_audio_out_of_the_answer() {
    let w = world(true);
    save(&w, "lyria", "AIza-KEY-1234567890").await;
    let (ok, out) = tool(&w, "make_music", json!({ "prompt": "marker-music a calm guitar", "seconds": 30 })).await;
    assert!(ok, "{out}");
    assert!(out.contains("$0.04 (one song)") && out.contains("[Verse] la la"), "{out}");
    let r = recs("marker-music").pop().unwrap();
    assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", "/v1beta/interactions"));
    assert_eq!(head(&r, "x-goog-api-key"), Some("AIza-KEY-1234567890"));
    assert!(r.body.contains("lyria-3-clip-preview"));
    let rel = out.split("saved it to ").nth(1).unwrap().split(' ').next().unwrap();
    assert_eq!(std::fs::read(w.dir.join(rel)).unwrap(), b"ID3fake-lyria-music");
    // A longer song uses the full model and its price.
    let (ok, out) = tool(&w, "make_music", json!({ "prompt": "marker-music-long", "seconds": 120 })).await;
    assert!(ok && out.contains("$0.08"), "{out}");
    assert!(recs("marker-music-long").pop().unwrap().body.contains("\"model\":\"lyria-3.5\""));
    assert!((spent_today(&w.app) - 0.12).abs() < 1e-9);
}

#[tokio::test]
async fn images_and_videos_submit_then_poll_and_save() {
    let w = world(true);
    save(&w, "higgsfield", HF_KEY).await;
    save(&w, "seedance", "ark-KEY-1234567890").await;
    // Image on Higgsfield: Key id:secret, the model's own address, the file comes from the status answer.
    let (ok, out) = tool(&w, "make_image", json!({ "prompt": "marker-image a red door" })).await;
    assert!(ok, "{out}");
    assert!(out.contains(".png") && out.contains("about $0.09 (unconfirmed price; one image)"), "{out}");
    let r = recs("marker-image").pop().unwrap();
    assert_eq!(r.path, "/higgsfield-ai/soul/v2/standard");
    assert_eq!(head(&r, "authorization"), Some(&*format!("Key {HF_KEY}")));
    // The status request went to our host (built from the id), never to the address in the answer.
    assert!(LOG.lock().unwrap().iter().any(|r| r.path == "/requests/img-1/status" && head(r, "authorization") == Some(&*format!("Key {HF_KEY}"))));
    assert!(!LOG.lock().unwrap().iter().any(|r| r.path.contains("never-used")));
    // Video on Higgsfield.
    let (ok, out) = tool(&w, "make_video", json!({ "prompt": "marker-video-hf waves", "service": "higgsfield", "seconds": 6 })).await;
    assert!(ok && out.contains(".mp4") && out.contains("6 seconds of video)"), "{out}");
    let r = recs("marker-video-hf").pop().unwrap();
    assert_eq!(r.path, "/bytedance/seedance-2.5/text-to-video");
    assert!(r.body.contains("\"duration\":6") && r.body.contains("\"resolution\":\"720p\"") && r.body.contains("\"aspect_ratio\":\"16:9\""));
    // Video on Seedance: Bearer, ModelArk path, flags in the text.
    let (ok, out) = tool(&w, "make_video", json!({ "prompt": "marker-video-sd tides", "service": "seedance", "seconds": 5, "resolution": "480p", "aspect_ratio": "9:16" })).await;
    assert!(ok && out.contains(".mp4") && out.contains("Seedance"), "{out}");
    let r = recs("marker-video-sd").into_iter().find(|r| r.method == "POST").unwrap();
    assert_eq!(r.path, "/api/v3/contents/generations/tasks");
    assert_eq!(head(&r, "authorization"), Some("Bearer ark-KEY-1234567890"));
    assert!(r.body.contains("--rs 480p --rt 9:16 --dur 5") && r.body.contains("dreamina-seedance-2-5-260628"));
    assert_eq!(library_rows(&w).len(), 3);
}

#[tokio::test]
async fn a_slow_video_returns_a_job_id_and_check_media_job_finishes_it_once() {
    let w = world(true);
    save(&w, "seedance", "ark-KEY-1234567890").await;
    let (ok, out) = tool(&w, "make_video", json!({ "prompt": "slow marker-slow", "service": "seedance" })).await;
    assert!(ok, "{out}");
    let job = out.split("job id is ").nth(1).unwrap().split(['.', ' ']).next().unwrap().to_string();
    assert!(job.starts_with("job-"), "{out}");
    assert!(library_rows(&w).is_empty());
    // Charged once, at the start.
    let spent = spent_today(&w.app);
    assert!(spent > 0.0);
    let (ok, out) = tool(&w, "check_media_job", json!({ "job": job })).await;
    assert!(ok && out.contains("Not ready yet"), "{out}");
    // Another Bot can't read this job.
    let other = w.app.db.create_bot("Other", "#fff", "visor", "none", None, false);
    let plugin = w.app.plugins.get("media").unwrap();
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "check_media_job", "arguments": { "job": job } } }).to_string();
    let resp = crate::builtin::handle(&w.app, &other, &plugin, body.as_bytes()).await;
    let v: Value = serde_json::from_slice(&axum::body::to_bytes(resp.into_body(), 1 << 20).await.unwrap()).unwrap();
    assert_eq!(v["result"]["isError"], true);
    SLOW_DONE.store(true, Ordering::SeqCst);
    let (ok, out) = tool(&w, "check_media_job", json!({ "job": job })).await;
    assert!(ok && out.contains(".mp4") && out.contains("No new charge"), "{out}");
    assert_eq!(library_rows(&w).len(), 1);
    // Asking again does not make a second file or a second charge.
    let (ok, again) = tool(&w, "check_media_job", json!({ "job": job })).await;
    assert!(ok && again.starts_with("Already done"), "{again}");
    assert_eq!(library_rows(&w).len(), 1);
    assert!((spent_today(&w.app) - spent).abs() < 1e-9);
    SLOW_DONE.store(false, Ordering::SeqCst);
}

#[tokio::test]
async fn the_approval_card_shows_the_price_before_anything_is_made() {
    let w = world(true);
    save(&w, "elevenlabs", KEY).await;
    let text = "c".repeat(1000);
    let input = json!({ "text": text });
    // Approve: the card names the service, the price and the date of the price list; the Bot may go on once.
    let a = tokio::spawn(answer_next_card(w.app.clone(), w.bot.id.clone(), "Approve"));
    let d = crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__speak", &input).await.unwrap();
    let card = a.await.unwrap();
    assert_eq!(d["decision"], "allow");
    let title = card["title"].as_str().unwrap();
    assert_eq!(title, "Anchor wants to make a voice recording. Price: $0.08 for 1,000 characters.");
    assert!(!title.contains("costs money") && !title.contains(super::media_prices::WRITTEN));
    let detail = card["detail"].as_str().unwrap();
    assert!(detail.contains("Price: $0.08 for 1,000 characters.") && detail.contains("ElevenLabs price list, Nov 22, 2026"), "{detail}");
    assert!(!detail.contains("2026-11-22"));
    assert_eq!(card["approval"], true);
    assert_eq!(card["options"], json!(["Approve", "Deny"]));
    assert!(w.app.paid_grants.lock().unwrap().contains_key(&(w.bot.id.clone(), "mcp__media__speak".to_string())));
    // Deny: nothing is allowed, nothing is made.
    w.app.paid_grants.lock().unwrap().clear();
    let a = tokio::spawn(answer_next_card(w.app.clone(), w.bot.id.clone(), "Deny"));
    let d = crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__speak", &input).await.unwrap();
    a.await.unwrap();
    assert_eq!(d["decision"], "deny");
    assert!(w.app.paid_grants.lock().unwrap().is_empty());
    assert_eq!(spent_today(&w.app), 0.0);
    // Free tools never ask; a tool of another app is not this gate's.
    assert!(crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__list_media_services", &json!({})).await.is_none());
    assert!(crate::builtin::paid_gate(&w.app, &w.bot, "mcp__notion__search", &json!({})).await.is_none());
}

#[tokio::test]
async fn the_daily_limit_refuses_without_asking_and_the_counter_adds_up() {
    let w = world(true);
    save(&w, "elevenlabs", KEY).await;
    let thousand = json!({ "text": "d".repeat(1000) }); // $0.08
    // A limit of 15 cents: the first one passes (8 cents), the second would make 16.
    assert_eq!(set_cap(State(w.app.clone()), user(), Json(json!({ "usd": 0.15 }))).await.unwrap().0["capUsd"], 0.15);
    let a = tokio::spawn(answer_next_card(w.app.clone(), w.bot.id.clone(), "Approve"));
    assert_eq!(crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__speak", &thousand).await.unwrap()["decision"], "allow");
    a.await.unwrap();
    assert!(tool(&w, "speak", thousand.clone()).await.0);
    assert!((spent_today(&w.app) - 0.08).abs() < 1e-9);
    // The second is refused at the gate: no card is posted.
    let before = w.app.db.last_message(&w.bot.id).map(|m| m.id);
    let d = crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__speak", &thousand).await.unwrap();
    assert_eq!(d["decision"], "deny");
    assert!(d["reason"].as_str().unwrap().contains("daily limit of $0.15"), "{d}");
    assert_eq!(w.app.db.last_message(&w.bot.id).map(|m| m.id), before, "a refused call posts no card");
    // And again at the call itself, if a card was somehow skipped.
    let (ok, out) = tool(&w, "speak", thousand.clone()).await;
    assert!(!ok && out.contains("daily limit"), "{out}");
    assert!((spent_today(&w.app) - 0.08).abs() < 1e-9);
    // A cheaper one still fits. Removing the limit lets the big one through.
    assert!(tool(&w, "speak", json!({ "text": "d".repeat(500) })).await.0);
    assert!((spent_today(&w.app) - 0.12).abs() < 1e-9);
    assert_eq!(set_cap(State(w.app.clone()), user(), Json(json!({ "usd": null }))).await.unwrap().0["capUsd"], Value::Null);
    assert!(tool(&w, "speak", thousand.clone()).await.0);
    assert!((spent_today(&w.app) - 0.20).abs() < 1e-9);
    // A bad limit is refused.
    for bad_cap in [json!({ "usd": -3 }), json!({ "usd": "lots" }), json!({ "usd": 0 })] {
        assert_eq!(set_cap(State(w.app.clone()), user(), Json(bad_cap)).await.unwrap_err().0, StatusCode::BAD_REQUEST);
    }
    // A failed video gives its charge back.
    add_spend(&w.app, "seedance", 0.5);
    add_spend(&w.app, "seedance", -0.5);
    assert!((spent_today(&w.app) - 0.20).abs() < 1e-9);
    add_spend(&w.app, "seedance", -9.0);
    assert!(spent_today(&w.app) >= 0.0);
}

#[tokio::test]
async fn a_call_that_cannot_be_made_is_refused_before_a_card_and_the_check_button_is_honest() {
    let w = world(true);
    save(&w, "lyria", "AIza-KEY-1234567890").await;
    // No voice service has a key: refused at the gate, plainly.
    let d = crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__speak", &json!({ "text": "hola" })).await.unwrap();
    assert_eq!(d["decision"], "deny");
    assert!(d["reason"].as_str().unwrap().contains("Nothing was made"));
    let d = crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__make_music", &json!({})).await.unwrap();
    assert!(d["reason"].as_str().unwrap().contains("Give the prompt"));
    // Check: Lyria has a free check, ElevenLabs has none saved, Seedance has no free check.
    let r = check_key(State(w.app.clone()), user(), Path("lyria".into())).await.unwrap().0;
    assert_eq!(r["ok"], true);
    assert_eq!(check_key(State(w.app.clone()), user(), Path("elevenlabs".into())).await.unwrap_err().0, StatusCode::BAD_REQUEST);
    save(&w, "seedance", "ark-KEY-1234567890").await;
    assert_eq!(check_key(State(w.app.clone()), user(), Path("seedance".into())).await.unwrap().0["ok"], Value::Null);
}

#[test]
fn the_tables_are_additive_and_migrate_twice() {
    let c = Connection::open_in_memory().unwrap();
    F.migrate(&c);
    F.migrate(&c);
    c.execute("INSERT INTO media_spend (day, service, micro, n) VALUES ('2026-11-22', 'lyria', 40000, 1)", []).unwrap();
    F.migrate(&c);
    let n: i64 = c.query_row("SELECT micro FROM media_spend", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 40000);
}

// ---- The forwarder holds paid tools: approvals off, and different arguments ----

async fn fwd(w: &W, tool: &str, args: Value) -> (StatusCode, String) {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": args } }).to_string();
    let res = crate::mcp_forward(State(w.app.clone()), Extension(Caller::Bot), Path((w.bot.id.clone(), "media".into())), axum::http::Method::POST, Default::default(), body.into()).await;
    let code = res.status();
    (code, String::from_utf8_lossy(&axum::body::to_bytes(res.into_body(), 1 << 22).await.unwrap()).into_owned())
}

fn switch_on(w: &W) {
    let mut m = std::collections::BTreeMap::new();
    m.insert(w.bot.id.clone(), Level::Change);
    w.app.plugins.set_access("media", m).unwrap();
}

#[tokio::test]
async fn with_approvals_off_a_paid_tool_is_refused_by_the_forwarder() {
    let w = world(true);
    save(&w, "elevenlabs", KEY).await;
    switch_on(&w);
    crate::adapters::TEST_REVIEW_OFF.with(|c| c.set(true));
    let (c, text) = fwd(&w, "speak", json!({ "text": "marker-off hello" })).await;
    crate::adapters::TEST_REVIEW_OFF.with(|c| c.set(false));
    assert_eq!(c, StatusCode::FORBIDDEN, "{text}");
    assert!(text.contains("approvals are switched off"), "{text}");
    assert!(recs("marker-off").is_empty(), "the service was never called");
    assert_eq!(spent_today(&w.app), 0.0);
}

#[tokio::test]
async fn an_ok_covers_exactly_the_arguments_on_the_card_and_only_once() {
    let w = world(true);
    save(&w, "elevenlabs", KEY).await;
    switch_on(&w);
    let cheap = json!({ "text": "marker-cheap hi" });
    let a = tokio::spawn(answer_next_card(w.app.clone(), w.bot.id.clone(), "Approve"));
    assert_eq!(crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__speak", &cheap).await.unwrap()["decision"], "allow");
    a.await.unwrap();
    // The expensive call with the same tool name is refused, and the OK is spent on the refusal.
    let (c, text) = fwd(&w, "speak", json!({ "text": format!("marker-big {}", "x".repeat(5000)) })).await;
    assert_eq!(c, StatusCode::FORBIDDEN, "{text}");
    assert!(recs("marker-big").is_empty());
    assert_eq!(spent_today(&w.app), 0.0);
    // Ask again: the same arguments pass once, and not twice.
    let a = tokio::spawn(answer_next_card(w.app.clone(), w.bot.id.clone(), "Approve"));
    crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__speak", &cheap).await.unwrap();
    a.await.unwrap();
    let (c, text) = fwd(&w, "speak", cheap.clone()).await;
    assert_eq!(c, StatusCode::OK, "{text}");
    assert_eq!(fwd(&w, "speak", cheap).await.0, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn untried_services_say_so_and_the_total_says_about_when_a_part_is_an_estimate() {
    let w = world(true);
    save(&w, "elevenlabs", KEY).await;
    let Json(v) = overview(State(w.app.clone()), user()).await.unwrap();
    let tried = |v: &Value, id: &str| v["services"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap()["tried"].clone();
    for (id, want) in [("elevenlabs", true), ("fishaudio", true), ("lyria", false), ("higgsfield", false), ("seedance", false)] {
        assert_eq!(tried(&v, id), want, "{id}");
    }
    assert_eq!(v["estimate"], false);
    // A known price does not make the total an estimate; an estimated one does.
    add_spend(&w.app, "elevenlabs", 0.08);
    assert_eq!(overview(State(w.app.clone()), user()).await.unwrap().0["estimate"], false);
    add_spend(&w.app, "seedance", 1.16);
    assert_eq!(overview(State(w.app.clone()), user()).await.unwrap().0["estimate"], true);
    // The card for an estimated price says so.
    save(&w, "higgsfield", HF_KEY).await;
    let a = tokio::spawn(answer_next_card(w.app.clone(), w.bot.id.clone(), "Deny"));
    let _ = crate::builtin::paid_gate(&w.app, &w.bot, "mcp__media__make_video", &json!({ "prompt": "x", "service": "higgsfield", "seconds": 10 })).await;
    let card = a.await.unwrap();
    let title = card["title"].as_str().unwrap();
    assert!(title.contains("Price: about $") && title.contains("seconds of video (not confirmed)."), "{title}");
}
