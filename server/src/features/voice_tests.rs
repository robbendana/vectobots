//! Tests for live voice. A child of `voice`.

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

struct W {
    app: Arc<App>,
    dir: PathBuf,
    bot: Bot,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Tests that point the server at a stand-in Google through environment variables take turns.
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn world() -> W {
    let dir = std::env::temp_dir().join(format!("voice-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let app = App::new(
        db,
        Config {
            data_dir: dir.join("data"),
            workspace: dir.clone(),
            user_name: "Tester".into(),
            bin_dir: dir.clone(),
            api_url: "http://127.0.0.1:1".into(),
            bot_token: "t".repeat(24),
            run_timeout: Duration::from_secs(5),
            default_harness: "claude".into(),
        },
        None,
    );
    let bot = app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    W { app, dir, bot }
}

fn call(w: &W, name: &str, secs: f64, pt: i64, rt: i64) -> i64 {
    let id = w.app.db.with(|c| {
        c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at) VALUES (?, 'gemini', 0, ?)", params![w.bot.id, now()]).unwrap();
        c.last_insert_rowid()
    });
    let _ = name;
    let r = tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(end(State(w.app.clone()), Extension(Caller::User), Json(json!({ "callId": id, "seconds": secs, "promptTokens": pt, "responseTokens": rt }))));
    let _ = r.unwrap();
    id
}

#[test]
fn defaults_are_calm_and_bounded() {
    let w = world();
    let p = prefs(&w.app);
    assert_eq!((p.provider.as_str(), p.voice.as_str(), p.speed, p.daily_cap_usd, p.max_minutes), ("gemini", "Kore", 1.0, 0.0, MAX_MINUTES)); // No limit on either until the Limits page sets one
    super::super::settings::set(&w.app, "voice_speed", "9");
    crate::features::all_limits::set_for_test(&w.app, "voicemin", "call", "total", 999.0);
    let p = prefs(&w.app);
    assert_eq!((p.speed, p.max_minutes), (1.25, 999));
    crate::features::all_limits::set_for_test(&w.app, "voicemin", "call", "total", 99_999.0);
    assert_eq!(prefs(&w.app).max_minutes, MAX_MINUTES, "never past the keep time of a call nobody hangs up");
}

#[test]
fn a_call_costs_the_larger_of_tokens_and_minutes() {
    // One minute with no token counts still costs something.
    assert!(call_cost(60.0, 0, 0) > 0.009);
    // Many tokens win over a short time.
    assert!((call_cost(1.0, 1_000_000, 0) - 3.0).abs() < 1e-9);
    assert!((call_cost(1.0, 0, 1_000_000) - 12.0).abs() < 1e-9);
    // Nonsense never goes negative.
    assert_eq!(call_cost(-5.0, -1, -1), 0.0);
}

#[test]
fn ending_a_call_records_cost_under_the_bot_and_counts_today() {
    let w = world();
    assert_eq!(spent_today(&w.app), 0.0);
    let id = call(&w, "a", 120.0, 40_000, 10_000);
    let (cost, cost_usage): (f64, f64) = w.app.db.with(|c| {
        (
            c.query_row("SELECT cost_usd FROM voice_calls WHERE id = ?", [id], |r| r.get(0)).unwrap(),
            c.query_row("SELECT COALESCE(SUM(cost_usd),0) FROM usage WHERE bot_id = ? AND provider = 'gemini-live'", [&w.bot.id], |r| r.get(0)).unwrap(),
        )
    });
    assert!(cost > 0.0 && (cost - cost_usage).abs() < 1e-9, "{cost} {cost_usage}");
    assert!((spent_today(&w.app) - cost).abs() < 1e-9);
    // Ending twice does not charge twice.
    let r = tokio::runtime::Builder::new_current_thread().build().unwrap().block_on(end(State(w.app.clone()), Extension(Caller::User), Json(json!({ "callId": id, "seconds": 999.0 })))).unwrap();
    assert_eq!(r.0["already"], true);
    assert!((spent_today(&w.app) - cost).abs() < 1e-9);
}

#[test]
fn only_the_owner_can_touch_voice() {
    let w = world();
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    assert!(rt.block_on(session(State(w.app.clone()), Extension(Caller::Bot), Json(json!({ "botId": w.bot.id })))).is_err());
    assert!(rt.block_on(put_settings(State(w.app.clone()), Extension(Caller::Bot), Json(json!({ "voice": "Puck" })))).is_err());
}

#[test]
fn settings_refuse_unknown_voice_and_unready_provider() {
    let w = world();
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let put = |v: Value| rt.block_on(put_settings(State(w.app.clone()), Extension(Caller::User), Json(v)));
    assert!(put(json!({ "voice": "Nope" })).is_err());
    assert!(put(json!({ "provider": "unknown_voice_provider" })).is_err());
    assert!(put(json!({ "provider": "xai" })).is_ok());
    assert!(put(json!({ "provider": "openai" })).is_ok());
    assert!(put(json!({ "provider": "gemini" })).is_ok());
    assert!(put(json!({ "dailyCapUsd": -1 })).is_err());
    assert!(put(json!({ "voice": "Puck", "speed": 1.2, "dailyCapUsd": 3.5, "maxMinutes": 5 })).is_ok());
    let p = prefs(&w.app);
    assert_eq!((p.voice.as_str(), p.speed, p.daily_cap_usd, p.max_minutes), ("Puck", 1.2, 3.5, 5));
}

#[test]
fn the_setup_names_the_model_voice_tool_and_keeps_memory_short() {
    let w = world();
    w.app.db.add_message(&w.bot.id, "user", "What is on today?", None, false, None);
    w.app.db.add_message(&w.bot.id, "bot", "Two meetings and the invoice.", None, false, None);
    let ins = instructions(&w.app, &w.bot, 1.0);
    assert!(ins.contains("You ARE Anchor") && ins.contains("English or Spanish only") && ins.contains("[Chat note]") && !ins.contains("voice of Anchor") && ins.contains("one or two short sentences") && ins.contains("ask_bot"), "{ins}");
    assert!(ins.contains("Owner: What is on today?") && ins.contains("Anchor: Two meetings"), "{ins}");
    let s = gemini_setup(&ins, "Kore");
    assert_eq!(s["model"], "models/gemini-4-live");
    assert_eq!(s["generationConfig"]["responseModalities"][0], "AUDIO");
    assert_eq!(s["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]["voiceName"], "Kore");
    assert_eq!(s["tools"][0]["functionDeclarations"][0]["name"], "ask_bot");
    assert!(s["contextWindowCompression"]["slidingWindow"]["targetTokens"].as_i64().unwrap() <= 8000);
    // No thinking settings on this model (the docs say to omit them), and no affective dialogue.
    let txt = s.to_string();
    assert!(!txt.contains("thinking") && !txt.contains("affective"), "{txt}");
    // Brisk and slow change the line the voice is given.
    assert!(instructions(&w.app, &w.bot, 1.4).contains("Speak briskly."));
    assert!(instructions(&w.app, &w.bot, 0.8).contains("Speak slowly"));
}

#[test]
fn a_transcript_lands_in_the_chat_as_plain_text() {
    let w = world();
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let r = rt
        .block_on(transcript(State(w.app.clone()), Extension(Caller::User), Json(json!({ "botId": w.bot.id, "turns": [
            { "role": "user", "text": "  Hello there " }, { "role": "bot", "text": "Hi." }, { "role": "bot", "text": "   " } ] }))))
        .unwrap();
    assert_eq!(r.0["saved"], 2);
    let said: Vec<(String, String)> = w.app.db.messages(&w.bot.id, 10).into_iter().map(|m| (m.role, m.text)).collect();
    assert_eq!(said, vec![("user".to_string(), "Hello there".to_string()), ("bot".to_string(), "Hi.".to_string())]);
}

/// The token request goes to Google with the key in a header and a one-use, short-lived body; the answer's name is the token.
#[test]
fn session_mints_a_one_use_token_and_stops_at_the_daily_limit() {
    use std::io::{Read, Write};
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let w = world();
    let dir = w.dir.join("creds");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("gemini_voice_key"), "test-key-123\n").unwrap();
    // SAFETY: only this test reads these variables.
    unsafe { std::env::set_var("CREDENTIALS_DIRECTORY", &dir) };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    unsafe { std::env::set_var("VOICE_GEMINI_HTTP", format!("http://127.0.0.1:{port}")) };
    let seen = Arc::new(std::sync::Mutex::new(String::new()));
    let seen2 = seen.clone();
    std::thread::spawn(move || {
        if let Ok((mut s, _)) = listener.accept() {
            // Read the whole request: the body now carries the setup, so it spans several reads.
            let mut got: Vec<u8> = Vec::new();
            let mut buf = vec![0u8; 8192];
            loop {
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).to_lowercase();
                if let Some(h) = text.find("\r\n\r\n") {
                    let len = text.split("content-length:").nth(1).and_then(|x| x.split("\r\n").next()).and_then(|x| x.trim().parse::<usize>().ok()).unwrap_or(0);
                    if got.len() >= h + 4 + len {
                        break;
                    }
                }
            }
            *seen2.lock().unwrap() = String::from_utf8_lossy(&got).to_string();
            let body = r#"{"name":"auth_tokens/abc123"}"#;
            let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body);
        }
    });
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let r = rt.block_on(session(State(w.app.clone()), Extension(Caller::User), Json(json!({ "botId": w.bot.id })))).unwrap();
    assert_eq!(r.0["token"], "auth_tokens/abc123");
    assert!(r.0["wsUrl"].as_str().unwrap().contains("BidiGenerateContentConstrained"));
    assert_eq!(r.0["setup"]["model"], "models/gemini-4-live");
    let req = seen.lock().unwrap().to_lowercase();
    assert!(req.starts_with("post /v1beta/auth_tokens"), "{req}");
    assert!(req.contains("x-goog-api-key: test-key-123"), "{req}");
    assert!(req.contains("\"uses\":1"), "{req}");
    // The token is bound to the setup the server wrote.
    assert!(req.contains("bidigeneratecontentsetup") && req.contains("models/gemini-4-live"), "{req}");
    // The key itself is never in what the page gets.
    assert!(!r.0.to_string().contains("test-key-123"));
    // Spend today up to the limit: the next call is refused with plain words.
    crate::features::all_limits::set_for_test(&w.app, "voice", "day", "month", 0.01);
    call(&w, "x", 600.0, 3_000_000, 0);
    let e = rt.block_on(session(State(w.app.clone()), Extension(Caller::User), Json(json!({ "botId": w.bot.id })))).unwrap_err();
    assert!(e.1.contains("voice limit"), "{}", e.1);
}

#[test]
fn a_call_that_never_ended_is_closed_and_charged_by_the_server_clock() {
    let w = world();
    // Start it 40 minutes back, but never before today's midnight, so the test does not depend on the time of day.
    let old = (now() - 40 * 60_000).max(day_start() + 1_000).min(now() - 1_000);
    w.app.db.with(|c| c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at, last_beat) VALUES (?, 'gemini', 0, ?, ?)", params![w.bot.id, old, (old + 1_000).min(now())]).unwrap());
    // Reading what was spent today closes it and counts it, capped at the longest call.
    let spent = spent_today(&w.app);
    assert!(spent > 0.0, "{spent}");
    assert!(spent <= call_cost((prefs(&w.app).max_minutes * 60) as f64, 0, 0) + 1e-9);
    let open: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM voice_calls WHERE ended_at IS NULL", [], |r| r.get(0)).unwrap());
    assert_eq!(open, 0);
}

#[test]
fn one_price_for_a_minute() {
    assert!((call_cost(60.0, 0, 0) - per_minute()).abs() < 1e-9);
}

#[test]
fn a_call_is_charged_once_even_if_two_requests_close_it() {
    let w = world();
    let id = call(&w, "a", 60.0, 100_000, 0);
    // A second close of the same call writes nothing more.
    assert!(finish_call(&w.app, id, 60.0, 100_000, 0).is_none());
    let lines: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM usage WHERE provider = 'gemini-live'", [], |r| r.get(0)).unwrap());
    assert_eq!(lines, 1);
}

#[test]
fn a_tab_that_stopped_beating_is_closed_and_charged_to_its_last_beat() {
    let w = world();
    let t = now();
    w.app.db.with(|c| c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at, last_beat) VALUES (?, 'gemini', 0, ?, ?)", params![w.bot.id, t - 5 * 60_000, t - 4 * 60_000 - 20_000]).unwrap());
    assert!(call_is_live(&w.app, &w.bot.id) == false);
    close_stale(&w.app);
    let secs: f64 = w.app.db.with(|c| c.query_row("SELECT seconds FROM voice_calls ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap());
    assert!((secs - 40.0).abs() < 1.5, "{secs}");
}

#[test]
fn the_bot_answers_short_only_while_a_call_is_beating_and_a_spoken_message_never_approves() {
    let w = world();
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    assert!(Feature::prompt(&F, &w.app, &w.bot).is_none());
    let t = now();
    w.app.db.with(|c| c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at, last_beat) VALUES (?, 'gemini', 0, ?, ?)", params![w.bot.id, t - 30_000, t - 5_000]).unwrap());
    let p = Feature::prompt(&F, &w.app, &w.bot).unwrap();
    assert!(p.contains("three short sentences") && p.contains("never approves"), "{p}");
    let _ = rt;
}

#[test]
fn the_voice_may_not_state_facts_and_the_chat_is_quoted_background() {
    let w = world();
    let i = instructions(&w.app, &w.bot, 1.0);
    assert!(i.contains("Never state a fact"));
}

#[test]
fn a_beat_for_a_closed_call_says_ended_and_one_for_an_open_call_does_not() {
    let w = world();
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let id = call(&w, "a", 30.0, 1000, 0); // `call` starts and ends one
    let r = rt.block_on(beat(State(w.app.clone()), Extension(Caller::User), Json(json!({ "callId": id })))).unwrap();
    assert_eq!(r.0["ended"], true);
    let open = w.app.db.with(|c| {
        c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at) VALUES (?, 'gemini', 0, ?)", params![w.bot.id, now()]).unwrap();
        c.last_insert_rowid()
    });
    let r = rt.block_on(beat(State(w.app.clone()), Extension(Caller::User), Json(json!({ "callId": open })))).unwrap();
    assert!(r.0.get("ended").is_none());
}

#[test]
fn ask_never_marks_a_message_as_typed_by_the_owner() {
    let w = world();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    // Enqueuing a run needs a runtime; the message row is all that matters here.
    let _g = rt.enter();
    let r = rt.block_on(ask(State(w.app.clone()), Extension(Caller::User), Json(json!({ "botId": w.bot.id, "said": "start a sprint on the launch", "request": "x" }))));
    let msg = r.unwrap().1 .0;
    let id = msg["id"].as_i64().unwrap();
    let typed: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM owner_typed WHERE message_id = ?", [id], |r| r.get(0)).unwrap_or(0));
    assert_eq!(typed, 0);
}

#[test]
fn only_bot_lines_make_the_unchecked_voice_note() {
    let w = world();
    w.app.db.add_message(&w.bot.id, "user", "hello by voice", None, false, Some("voice"));
    assert!(Feature::prompt(&F, &w.app, &w.bot).is_none());
    w.app.db.add_message(&w.bot.id, "bot", "hi", None, false, Some("voice"));
    assert!(Feature::prompt(&F, &w.app, &w.bot).unwrap().contains("Voice call lines"));
}

/// Every refusal Rob can hit reads as one plain line, with no Google JSON and no key in it.
#[test]
fn google_refusals_become_one_plain_line() {
    let e = |status: u16, st: &str, msg: &str| google_reason(status, &json!({ "error": { "status": st, "message": msg } }));
    assert!(e(400, "INVALID_ARGUMENT", "API key not valid. Please pass a valid API key.").contains("isn't valid"));
    assert!(e(400, "INVALID_ARGUMENT", "API key expired. Please renew the API key.").contains("expired"));
    assert!(e(403, "PERMISSION_DENIED", "Method doesn't allow unregistered callers").contains("isn't allowed to use Live voice"));
    assert!(e(403, "PERMISSION_DENIED", "Billing must be enabled").contains("billing"));
    assert!(e(429, "RESOURCE_EXHAUSTED", "Quota exceeded").contains("quota"));
    assert!(e(404, "NOT_FOUND", "models/x is not found").contains("live voice model"));
    assert!(e(503, "UNAVAILABLE", "overloaded").contains("trouble"));
    assert!(google_reason(302, &Value::Null).contains("302"));
    for s in [e(400, "X", "{\"error\":1}"), e(500, "", "")] {
        assert!(!s.contains('{'));
    }
}

/// Test voice key: asks for a token only (no call row, no cost), and a refusal comes back as a plain line while the log has Google's answer.
#[test]
fn test_voice_key_asks_for_a_token_only_and_reports_plainly() {
    use std::io::{Read, Write};
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let w = world();
    let dir = w.dir.join("creds2");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("gemini_voice_key"), "test-key-456\n").unwrap();
    unsafe { std::env::set_var("CREDENTIALS_DIRECTORY", &dir) };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    unsafe { std::env::set_var("VOICE_GEMINI_HTTP", format!("http://127.0.0.1:{port}")) };
    let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let seen2 = seen.clone();
    std::thread::spawn(move || {
        // First request answers 400 about the field itself (so the other form is tried), then 403 billing.
        for (i, (code, body)) in [(400, r#"{"error":{"status":"INVALID_ARGUMENT","message":"Unknown name \"bidiGenerateContentSetup\""}}"#), (403, r#"{"error":{"status":"PERMISSION_DENIED","message":"Billing is not enabled for this project"}}"#)].into_iter().enumerate() {
            let Ok((mut s, _)) = listener.accept() else { return };
            let mut got: Vec<u8> = Vec::new();
            let mut buf = vec![0u8; 8192];
            loop {
                let n = s.read(&mut buf).unwrap_or(0);
                if n == 0 { break; }
                got.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&got).to_lowercase();
                if let Some(h) = text.find("\r\n\r\n") {
                    let len = text.split("content-length:").nth(1).and_then(|x| x.split("\r\n").next()).and_then(|x| x.trim().parse::<usize>().ok()).unwrap_or(0);
                    if got.len() >= h + 4 + len { break; }
                }
            }
            seen2.lock().unwrap().push(String::from_utf8_lossy(&got).to_lowercase());
            let _ = i;
            let _ = write!(s, "HTTP/1.1 {code} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body);
        }
    });
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let e = rt.block_on(test_key(Extension(Caller::User))).unwrap_err();
    assert!(e.1.contains("billing"), "{}", e.1);
    assert!(!e.1.contains("test-key-456"));
    let reqs = seen.lock().unwrap().clone();
    assert_eq!(reqs.len(), 2, "{reqs:?}");
    assert!(reqs[0].contains("bidigeneratecontentsetup"));
    assert!(reqs[1].contains("liveconnectconstraints") && reqs[1].contains("models/gemini-4-live"));
    let calls: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM voice_calls", [], |r| r.get(0)).unwrap());
    assert_eq!(calls, 0);
}

#[test]
fn the_socket_for_a_one_use_token_is_the_constrained_one_on_v1beta() {
    let u = format!("/ws/google.ai.generativelanguage.{}.GenerativeService.BidiGenerateContentConstrained", gemini_ws_version());
    assert!(u.contains("v1beta.GenerativeService.BidiGenerateContentConstrained"));
    assert_eq!(gemini_version(), "v1beta");
}

#[test]
fn each_bot_keeps_its_own_voice() {
    let w = world();
    let other = w.app.db.create_bot("Scout", "#fff", "visor", "none", None, false);
    let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
    let put = |v: Value| rt.block_on(put_settings(State(w.app.clone()), Extension(Caller::User), Json(v)));
    // Nobody has picked: both use the default.
    assert_eq!((bot_voice(&w.app, &w.bot.id), bot_voice(&w.app, &other.id)), ("Kore".to_string(), "Kore".to_string()));
    assert!(put(json!({ "voice": "Puck", "botId": w.bot.id })).is_ok());
    // Only that Bot changed; the other and the default did not.
    assert_eq!(bot_voice(&w.app, &w.bot.id), "Puck");
    assert_eq!(bot_voice(&w.app, &other.id), "Kore");
    assert_eq!(prefs(&w.app).voice, "Kore");
    assert!(put(json!({ "voice": "Nope", "botId": other.id })).is_err());
    assert!(put(json!({ "voice": "Puck", "botId": "nobody" })).is_err());
    assert_eq!(bot_voices(&w.app)[&w.bot.id], json!("Puck"));
}

#[test]
fn the_voice_can_put_the_owner_through_to_another_bot_only_when_there_is_one() {
    let alone = gemini_setup("x", "Kore");
    assert_eq!(alone["tools"][0]["functionDeclarations"].as_array().unwrap().len(), 1);
    let s = gemini_setup_team("x", "Kore", &["Scout".to_string(), "Blip".to_string()]);
    let d = s["tools"][0]["functionDeclarations"].as_array().unwrap();
    assert_eq!(d.len(), 2);
    assert_eq!(d[0]["name"], "ask_bot");
    assert_eq!(d[1]["name"], "hand_off");
    assert_eq!(d[1]["parameters"]["properties"]["bot"]["enum"][1], "Blip");
}

#[test]
fn group_talk_has_a_reader_in_one_bots_voice_and_a_silent_note_taker() {
    let say = say_setup("Puck");
    assert_eq!(say["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]["voiceName"], "Puck");
    assert!(say.get("tools").is_none(), "the reader has no tools");
    assert!(say["systemInstruction"]["parts"][0]["text"].as_str().unwrap().contains("only a voice"));
    let listen = listen_setup();
    assert!(listen.get("inputAudioTranscription").is_some(), "the note taker writes the owner's words down");
    assert!(listen.get("tools").is_none());
}

#[test]
fn costs_split_a_bots_thinking_from_its_voice_and_total_all_voice() {
    let w = world();
    let t = crate::db::now();
    let ins = |bot: Option<&str>, preview: i64, kind: Option<&str>| -> i64 {
        w.app.db.with(|c| {
            c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at, kind) VALUES (?, 'gemini', ?, ?, ?)", rusqlite::params![bot, preview, t, kind]).unwrap();
            c.last_insert_rowid()
        })
    };
    // The Bot's own AI run, a call with it, it reading aloud in a group, and listening in a group (no Bot).
    super::super::usage::record_for_tests(&w.app, &w.bot.id, 0.50);
    let call = ins(Some(&w.bot.id), 0, None);
    let say = ins(Some(&w.bot.id), 1, Some("say"));
    let listen = ins(None, 1, Some("listen"));
    let preview = ins(None, 1, None);
    let (c1, c2, c3) = (finish_call(&w.app, call, 60.0, 0, 0).unwrap(), finish_call(&w.app, say, 30.0, 0, 0).unwrap(), finish_call(&w.app, listen, 60.0, 0, 0).unwrap());
    finish_call(&w.app, preview, 5.0, 0, 0);
    let s = super::super::usage::build_summary(&w.app, t + 1000, 0);
    let me = s["bots"].as_array().unwrap().iter().find(|b| b["botId"] == w.bot.id.as_str()).unwrap();
    assert!((me["voiceUsd"].as_f64().unwrap() - (c1 + c2)).abs() < 1e-9, "{me}");
    assert!((me["thinkingUsd"].as_f64().unwrap() - 0.50).abs() < 1e-9, "{me}");
    assert!((me["costUsd"].as_f64().unwrap() - (0.50 + c1 + c2)).abs() < 1e-9);
    assert!((s["voice"]["totalUsd"].as_f64().unwrap() - (c1 + c2 + c3)).abs() < 1e-9, "{}", s["voice"]);
    assert!(s["bots"].as_array().unwrap().iter().any(|b| b["name"] == "Voice in groups"), "listening shows apart");
}

#[test]
fn a_listening_group_talk_is_not_closed_at_the_one_bot_limit_but_a_one_bot_call_is() {
    let w = world();
    let t = now();
    crate::features::all_limits::set_for_test(&w.app, "voicemin", "call", "total", 10.0);
    // Both started 20 minutes ago and are still beating: the setting (10 min + 2) must close the one-Bot call only.
    w.app.db.with(|c| {
        c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at, last_beat, kind) VALUES (NULL, 'gemini', 0, ?, ?, 'listen')", params![t - 20 * 60_000, t - 5_000]).unwrap();
        c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at, last_beat) VALUES (?, 'gemini', 0, ?, ?)", params![w.bot.id, t - 20 * 60_000, t - 5_000]).unwrap();
    });
    close_stale(&w.app);
    let open: Vec<Option<String>> = w.app.db.with(|c| c.prepare("SELECT kind FROM voice_calls WHERE ended_at IS NULL").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect());
    assert_eq!(open, vec![Some("listen".to_string())], "only the listening talk stays open");
    // A listening talk has no ceiling of ours either: it is closed only when its page goes quiet (or after the day-long keep time).
    w.app.db.with(|c| c.execute("UPDATE voice_calls SET started_at = ? WHERE ended_at IS NULL", params![t - (MAX_MINUTES + 3) * 60_000]).unwrap());
    close_stale(&w.app);
    let still: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM voice_calls WHERE ended_at IS NULL", [], |r| r.get(0)).unwrap());
    assert_eq!(still, 0);
}

#[test]
fn a_call_the_page_never_hung_up_shows_on_costs_without_opening_the_voice_page() {
    let w = world();
    let t = now();
    // A two-minute call whose page vanished 3 minutes ago: Costs itself must close and charge it.
    w.app.db.with(|c| {
        c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at, last_beat) VALUES (?, 'gemini', 0, ?, ?)", params![w.bot.id, t - 5 * 60_000, t - 3 * 60_000]).unwrap();
    });
    let v = super::super::activity::totals(&w.app, t, 0);
    assert!(v["voice"]["todayUsd"].as_f64().unwrap() > 0.0, "{}", v["voice"]);
    assert!(v["voice"]["todayByBot"][w.bot.id.as_str()].as_f64().unwrap() > 0.0, "{}", v["voice"]);
}

#[test]
fn a_reading_session_for_a_bot_is_recorded_under_it_and_never_freezes_the_server() {
    use std::io::{Read, Write};
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let w = world();
    let dir = w.dir.join("creds");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("gemini_voice_key"), "test-key-123\n").unwrap();
    unsafe { std::env::set_var("CREDENTIALS_DIRECTORY", &dir) };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    unsafe { std::env::set_var("VOICE_GEMINI_HTTP", format!("http://127.0.0.1:{port}")) };
    std::thread::spawn(move || {
        while let Ok((mut s, _)) = listener.accept() {
            let mut buf = vec![0u8; 16384];
            let _ = s.read(&mut buf);
            let body = r#"{"name":"auth_tokens/abc123"}"#;
            let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body);
        }
    });
    let (app, bot_id) = (w.app.clone(), w.bot.id.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let r = rt.block_on(session(State(app), Extension(Caller::User), Json(json!({ "mode": "say", "botId": bot_id })))).map(|j| j.0["callId"].clone());
        let _ = tx.send(r.is_ok());
    });
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(10)), Ok(true), "the session answered (it must not wait on itself)");
    let who: Option<String> = w.app.db.with(|c| c.query_row("SELECT bot_id FROM voice_calls WHERE kind = 'say'", [], |r| r.get(0)).unwrap());
    assert_eq!(who.as_deref(), Some(w.bot.id.as_str()));
}

#[test]
fn a_reading_that_sends_no_beats_is_not_closed_for_silence_but_a_call_is() {
    let w = world();
    let t = now();
    w.app.db.with(|c| {
        c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at, last_beat, kind) VALUES (?, 'gemini', 0, ?, NULL, 'say')", params![w.bot.id, t - 120_000]).unwrap();
        c.execute("INSERT INTO voice_calls (bot_id, provider, preview, started_at, last_beat) VALUES (?, 'gemini', 0, ?, ?)", params![w.bot.id, t - 200_000, t - 150_000]).unwrap();
    });
    close_stale(&w.app);
    let open: Vec<Option<String>> = w.app.db.with(|c| c.prepare("SELECT kind FROM voice_calls WHERE ended_at IS NULL").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect());
    assert_eq!(open, vec![Some("say".to_string())], "the silent call is closed, the reading stays open");
}

#[test]
fn every_voice_in_the_picker_carries_the_gender_google_lists_for_it() {
    // Google's Chirp 3 HD voice list: six of the twelve voices offered are male, six female.
    let male: Vec<&str> = GEMINI_VOICES.iter().filter(|v| v.2 == "m").map(|v| v.0).collect();
    let female: Vec<&str> = GEMINI_VOICES.iter().filter(|v| v.2 == "f").map(|v| v.0).collect();
    assert_eq!(male, ["Puck", "Charon", "Achird", "Schedar", "Umbriel", "Sadaltager"]);
    assert_eq!(female, ["Kore", "Zephyr", "Aoede", "Sulafat", "Gacrux", "Vindemiatrix"]);
    assert_eq!(male.len() + female.len(), GEMINI_VOICES.len(), "no voice is left unmarked");
}

/// Google refuses a pass that lives 20 hours or more. "No limit" (the 24 h keep time), a long listen and normal calls must all stay under it.
#[test]
fn token_lifetime_never_reaches_google_s_20_hour_ceiling() {
    let at = 1_700_000_000_000_i64;
    let life = |minutes: i64| -> i64 {
        let b = token_body(at, minutes, &json!({}));
        let exp = b["expireTime"].as_str().unwrap().to_string();
        let want_for = |m: i64| rfc3339(at + m * 60_000);
        // find the lifetime in whole minutes by matching the stamp
        (0..=3000).find(|m| want_for(*m) == exp).expect("expireTime is a whole number of minutes")
    };
    assert_eq!(life(30), 35, "a 30 minute call keeps its 5 minute grace");
    assert_eq!(life(60), 65);
    assert_eq!(life(3), 8);
    assert_eq!(life(MAX_MINUTES), 19 * 60, "No limit (24 h) is cut to 19 hours");
    assert_eq!(life(100_000), 19 * 60);
    assert!(life(MAX_MINUTES) < 20 * 60);
    let b = token_body(at, MAX_MINUTES, &json!({"liveConnectConstraints": {"model": "m"}}));
    assert_eq!(b["uses"], 1);
    assert!(b["liveConnectConstraints"].is_object(), "the lock is still carried");
}

/// Real path: a one-Bot call is started through `session()` against a stub Google that refuses a pass living 20 hours or more,
/// with the call length at No limit, 30 and 60. All three must start.
#[test]
fn a_call_starts_at_no_limit_and_at_30_and_60_minutes_against_a_google_that_refuses_20_hours() {
    use std::io::{Read, Write};
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let w = world();
    let dir = w.dir.join("creds");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("gemini_voice_key"), "test-key-123\n").unwrap();
    unsafe { std::env::set_var("CREDENTIALS_DIRECTORY", &dir) };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    unsafe { std::env::set_var("VOICE_GEMINI_HTTP", format!("http://127.0.0.1:{port}")) };
    let seen: Arc<std::sync::Mutex<Vec<i64>>> = Arc::new(std::sync::Mutex::new(vec![]));
    let seen2 = seen.clone();
    std::thread::spawn(move || {
        while let Ok((mut s, _)) = listener.accept() {
            let mut buf = vec![0u8; 65536];
            let n = s.read(&mut buf).unwrap_or(0);
            let text = String::from_utf8_lossy(&buf[..n]).to_string();
            let body: Value = text.split("\r\n\r\n").nth(1).and_then(|b| serde_json::from_str(b).ok()).unwrap_or(json!({}));
            let exp = body["expireTime"].as_str().unwrap_or("").to_string();
            let ok = (0..=3000i64).find(|m| rfc3339(now() + m * 60_000)[..16] == exp[..exp.len().min(16)].to_string()).map(|m| (m, true)).or_else(|| (0..=3000i64).find(|m| rfc3339(now() + m * 60_000 + 60_000)[..16] == exp[..exp.len().min(16)].to_string()).map(|m| (m, true)));
            let life = ok.map(|(m, _)| m).unwrap_or(99_999);
            seen2.lock().unwrap().push(life);
            let (status, reply) = if life >= 20 * 60 { ("400 Bad Request", r#"{"error":{"message":"expire_time is too far in the future. Maximum lifetime is 20h"}}"#) } else { ("200 OK", r#"{"name":"auth_tokens/abc123"}"#) };
            let _ = write!(s, "HTTP/1.1 {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", status, reply.len(), reply);
        }
    });
    for limit in [None, Some(30.0), Some(60.0)] {
        crate::features::all_limits::put_row(&w.app, "voicemin", "call", limit);
        let (app, tx) = (w.app.clone(), std::sync::mpsc::channel());
        let bot_id = w.bot.id.clone();
        let sender = tx.0.clone();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let r = rt.block_on(session(State(app), Extension(Caller::User), Json(json!({ "botId": bot_id }))));
            let _ = sender.send(r.is_ok());
        });
        assert_eq!(tx.1.recv_timeout(std::time::Duration::from_secs(10)), Ok(true), "a call must start with the call length at {limit:?}");
    }
    let lives = seen.lock().unwrap().clone();
    assert_eq!(lives.len(), 3, "{lives:?}");
    assert!(lives.iter().all(|m| *m < 20 * 60), "{lives:?}");
}

#[test]
fn the_longest_call_length_a_person_may_type_ends_before_the_pass_dies() {
    assert!(LONGEST_SET_MINUTES + 5 < TOKEN_MAX_MINUTES);
    let (lo, hi, _) = crate::features::all_limits::bounds_pub("voicemin");
    assert_eq!((lo, hi), (1.0, LONGEST_SET_MINUTES as f64));
}

#[test]
fn openai_and_xai_realtime_sessions_mint_tokens_and_keep_single_brain_tools() {
    use std::io::{Read, Write};
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let w = world();
    let other = w.app.db.create_bot("Scout", "#fff", "visor", "none", None, false);
    let dir = w.dir.join("creds_rt");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("openai_voice_key"), "oa-test-key\n").unwrap();
    std::fs::write(dir.join("xai_voice_key"), "xai-test-key\n").unwrap();
    unsafe { std::env::set_var("CREDENTIALS_DIRECTORY", &dir) };

    let oa_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let oa_port = oa_listener.local_addr().unwrap().port();
    unsafe { std::env::set_var("VOICE_OPENAI_HTTP", format!("http://127.0.0.1:{oa_port}")) };
    std::thread::spawn(move || {
        while let Ok((mut s, _)) = oa_listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let body = r#"{"client_secret":{"value":"ephem-oa-secret"}}"#;
            let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body);
        }
    });

    let xai_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let xai_port = xai_listener.local_addr().unwrap().port();
    unsafe { std::env::set_var("VOICE_XAI_HTTP", format!("http://127.0.0.1:{xai_port}")) };
    std::thread::spawn(move || {
        while let Ok((mut s, _)) = xai_listener.accept() {
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let body = r#"{"value":"ephem-xai-secret"}"#;
            let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body);
        }
    });

    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    rt.block_on(async {
        put_settings(State(w.app.clone()), Extension(Caller::User), Json(json!({ "provider": "openai" }))).await.unwrap();
        let oa = session(State(w.app.clone()), Extension(Caller::User), Json(json!({ "botId": w.bot.id }))).await.unwrap().0;
        assert_eq!(oa["protocol"], "realtime");
        assert_eq!(oa["provider"], "openai");
        assert_eq!(oa["token"], "ephem-oa-secret");
        assert!(!oa.to_string().contains("oa-test-key"));
        assert_eq!(oa["setup"]["tools"][0]["name"], "ask_bot");
        assert_eq!(oa["setup"]["tools"][1]["name"], "hand_off");
        assert_eq!(oa["setup"]["turn_detection"]["interrupt_response"], true);
        let _ = end(State(w.app.clone()), Extension(Caller::User), Json(json!({ "callId": oa["callId"], "seconds": 30 }))).await.unwrap();

        put_settings(State(w.app.clone()), Extension(Caller::User), Json(json!({ "provider": "xai" }))).await.unwrap();
        let xa = session(State(w.app.clone()), Extension(Caller::User), Json(json!({ "botId": w.bot.id }))).await.unwrap().0;
        assert_eq!(xa["protocol"], "realtime");
        assert_eq!(xa["provider"], "xai");
        assert_eq!(xa["token"], "ephem-xai-secret");
        assert!(!xa.to_string().contains("xai-test-key"));
        assert_eq!(xa["setup"]["tools"][0]["name"], "ask_bot");
        let _ = end(State(w.app.clone()), Extension(Caller::User), Json(json!({ "callId": xa["callId"], "seconds": 30 }))).await.unwrap();
    });
    let _ = other;
    let recorded: i64 = w.app.db.with(|c| {
        c.query_row("SELECT COUNT(*) FROM usage WHERE provider IN ('openai-realtime', 'xai-realtime')", [], |r| r.get(0)).unwrap()
    });
    assert_eq!(recorded, 2);
}

#[test]
fn instructions_exclude_voice_transcripts_and_mark_voice_messages() {
    let w = world();
    let real_msg = w.app.db.add_bot_message(&w.bot.id, "Real brain update: Notion synced.", None, false, None, None);
    let voice_msg = w.app.db.add_message(&w.bot.id, "bot", "Not yet, still checking.", None, false, Some("voice"));
    let ins = instructions(&w.app, &w.bot, 1.0);
    assert!(ins.contains("Real brain update: Notion synced."), "{ins}");
    assert!(!ins.contains("Not yet, still checking."), "voice chatter must stay out of live instructions: {ins}");
    let real_json = serde_json::to_value(&real_msg).unwrap();
    let voice_json = serde_json::to_value(&voice_msg).unwrap();
    assert!(real_json.get("voice").is_none(), "{real_json}");
    assert_eq!(voice_json["voice"], true, "{voice_json}");
}
