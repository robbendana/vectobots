//! botd: the server. Owns Bots, chats, memory files, and routines; runs each Bot
//! on its harness (Claude Code, Codex, or Pi); serves the web app and its API.

mod adapters;
#[cfg(feature = "saas")]
mod claim;
mod builtin;
mod control;
mod cron;
mod db;
#[allow(dead_code)] // shared helpers that some modules use and others don't
mod features;
mod guide;
#[cfg(feature = "saas")]
mod license;
#[cfg(feature = "saas")]
mod license_cli;
mod local_models;
mod plain;
mod product;
#[cfg(feature = "saas")]
mod openai_bridge;
mod provider_connect;
mod providers;
mod review;
#[cfg(not(feature = "saas"))]
mod saas_off;
#[cfg(not(feature = "saas"))]
pub(crate) use saas_off::{claim, license, slack};
#[cfg(test)]
#[path = "aetherflow_tests/aetherflow_contract.rs"]
mod aetherflow_contract;
#[cfg(test)]
#[path = "aetherflow_tests/gate_tests.rs"]
mod gate_tests;
mod runner;
#[cfg(feature = "saas")]
mod packs;
mod screen;
mod screen_input;
mod session;
mod shared_logins;
mod signin;
#[cfg(feature = "saas")]
mod slack;
mod sqlite_pool;
mod stoplog;
mod update;
mod plugins;
mod vault;
mod worker;

use axum::extract::{Path, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use db::{BotPatch, Db};
use runner::{App, Config};
use serde_json::{json, Value};
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;

type AppState = Arc<App>;

pub(crate) static PASSWORD: OnceLock<String> = OnceLock::new();
/// Tests and dev only: a fixed token (BOTD_DEV_BOT_TOKEN) that may act as any Bot. Unset on a real server.
pub(crate) static DEV_BOT_TOKEN: OnceLock<String> = OnceLock::new();
static WEB_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();

pub(crate) const COLORS: [&str; 11] = ["#f5f5f5", "#9a6b3f", "#e5484d", "#e8702e", "#e9a23b", "#4cc06a", "#4fb5a5", "#3b82f6", "#8b5cf6", "#e64a9c", "#7a7a7a"];
/// The Bot face shapes a NEW Bot can get (the Blocks faces). Random picks come from here.
pub(crate) const SHAPES: [&str; 10] = ["visor", "sunrise", "corner", "split", "arch", "slope", "ring", "bars", "wave", "steps"];
/// Shapes from before the Blocks faces. Stored Bots keep them; they are still accepted on create and edit.
pub(crate) const OLD_SHAPES: [&str; 12] = ["waddle", "drop", "cloud", "bean", "onigiri", "peanut", "pebble", "square", "jelly", "gem", "gear", "heart"];
/// A Bot's temper (its personality). Optional; the web picks a default from the shape when unset.
pub(crate) const TEMPERS: [&str; 8] = ["steady", "eager", "curious", "playful", "precise", "sleepy", "calm", "punctual"];

/// True for any shape name the server accepts: the 10 current ones and the 12 old ones.
pub(crate) fn shape_ok(s: &str) -> bool {
    SHAPES.contains(&s) || OLD_SHAPES.contains(&s)
}

/// The shape name a starter Bot or new Bot is stored with: its own if valid, otherwise one of the 8 current ones.
fn shape_or_pick(named: Option<&str>) -> &str {
    named.filter(|s| shape_ok(s)).unwrap_or_else(|| pick(&SHAPES))
}

/// True when `BOTD_TRIAL=1`: the app starts only far enough to open the data and answer the health check.
pub(crate) fn trial_mode() -> bool {
    std::env::var("BOTD_TRIAL").is_ok_and(|v| v == "1")
}

fn env(key: &str, default: &str) -> String {
    std::env::var(key).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| default.into())
}

/// The web login password. Prefers the systemd credential `auth_password`
/// (`LoadCredentialEncrypted=`), so it never sits in a plaintext file. Falls back to `AUTH_PASSWORD`.
fn auth_password() -> String {
    if let Ok(dir) = std::env::var("CREDENTIALS_DIRECTORY") {
        match std::fs::read_to_string(PathBuf::from(dir).join("auth_password")) {
            Ok(p) => return p.trim_end_matches(['\r', '\n']).to_string(),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                eprintln!("Can't read the auth_password credential: {e}");
                std::process::exit(1);
            }
            Err(_) => {}
        }
    }
    env("AUTH_PASSWORD", "")
}

pub fn random_bytes(n: usize) -> Vec<u8> {
    use std::io::Read;
    let mut b = vec![0u8; n];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("read /dev/urandom");
    b
}

pub fn short_id() -> String {
    random_bytes(4).iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn pick<'a>(a: &[&'a str]) -> &'a str {
    a[random_bytes(1)[0] as usize % a.len()]
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    #[cfg(feature = "saas")]
    if args.first().map(String::as_str) == Some("license") {
        std::process::exit(license_cli::run(&args[1..]));
    }
    #[cfg(not(feature = "saas"))]
    let _ = &args;
    if let Some(code) = claim::cli() {
        std::process::exit(code); // `botd reset-link`
    }
    let port: u16 = env("PORT", "3000").parse().expect("PORT must be a number");
    let host = env("HOST", "127.0.0.1");
    let password = auth_password();
    // Trial mode (the Install button tries a new version on a copy of the data): open the data, run the database step, answer
    // /healthz, and start nothing else: no queued work, no routines, no jobs, no Slack, no screens. See docs/updates.md.
    let trial = trial_mode();
    let default_harness = env("DEFAULT_HARNESS", "claude");
    if password.is_empty() && !claim::wanted(&password) && !["127.0.0.1", "localhost", "::1"].contains(&host.as_str()) {
        eprintln!("Refusing to listen on a public address without a password (auth_password credential or AUTH_PASSWORD).");
        std::process::exit(1);
    }
    if adapters::get(&default_harness).is_none() {
        eprintln!("DEFAULT_HARNESS must be one of: {}", adapters::NAMES.join(", "));
        std::process::exit(1);
    }
    if !trial && !adapters::usable(&default_harness) {
        eprintln!("DEFAULT_HARNESS={default_harness} can't ask before risky actions. Use claude, or set REVIEW=off.");
        std::process::exit(1);
    }
    if adapters::review_on() && password.is_empty() && !claim::wanted(&password) {
        eprintln!("Warning: no password set. Without one, a Bot could answer its own approval cards.");
    }
    PASSWORD.set(password).unwrap();
    WEB_DIR.set(std::env::var("WEB_DIR").ok().map(PathBuf::from)).unwrap();

    if let Err(e) = worker::configured() {
        eprintln!("{e}");
        std::process::exit(1);
    }
    let abs = |p: String| std::path::absolute(p).expect("bad path");
    let data_dir = abs(env("DATA_DIR", "data"));
    let workspace = abs(env("WORKSPACE_DIR", "workspace"));
    std::fs::create_dir_all(&data_dir).expect("create DATA_DIR");
    std::fs::create_dir_all(&workspace).expect("create WORKSPACE_DIR");
    worker::share_with_worker(&workspace, true);
    let bots_dir = data_dir.join("bots");
    let _ = std::fs::create_dir_all(&bots_dir);
    worker::share_with_worker(&bots_dir, true);
    session::init(&data_dir);
    // The license identity, before the database exists: a data folder that already holds one is the owner's own server.
    license::ensure_install(&data_dir, db::now(), data_dir.join("app.sqlite").exists());
    claim::init(&data_dir, PASSWORD.get().map(String::as_str).unwrap_or(""));
    let db = Db::open(&data_dir.join("app.sqlite")).expect("open database");
    db.with(features::migrate);
    license::note_oldest_bot(&data_dir, db::now(), db.bots().iter().map(|b| b.created_at).min());
    providers::load(&data_dir);
    let default_provider = std::env::var("DEFAULT_PROVIDER").ok().filter(|p| !p.is_empty());
    if let Some(p) = &default_provider {
        match providers::get(p) {
            None => {
                eprintln!("DEFAULT_PROVIDER must be one of: {}", providers::all().iter().map(|p| p.id.as_str()).collect::<Vec<_>>().join(", "));
                std::process::exit(1);
            }
            Some(p) if p.harness != default_harness => {
                eprintln!("DEFAULT_PROVIDER={} runs on {}, but DEFAULT_HARNESS is {default_harness}.", p.id, p.harness);
                std::process::exit(1);
            }
            Some(_) => {}
        }
    }

    tokio::spawn(vault::sweep()); // throwaway Vault sign-in copies a stopped server left behind
    let screens = screen::Screens::from_env(&data_dir, &workspace);
    let app = App::new(db, Config {
        data_dir,
        workspace,
        user_name: env("USER_NAME", "the user"),
        // `botctl` ships next to `botd`.
        bin_dir: std::env::current_exe().unwrap().parent().unwrap().to_path_buf(),
        api_url: format!("http://127.0.0.1:{port}"),
        // Tests only: a fixed Bot token, so a test can act as a Bot. Never set it on a server.
        bot_token: match std::env::var("BOTD_DEV_BOT_TOKEN").ok().filter(|t| t.len() >= 16) {
            Some(t) => {
                let _ = DEV_BOT_TOKEN.set(t.clone());
                t
            }
            // Not a login: every Bot has its own token (see `Db::bot_token`).
            None => random_bytes(24).iter().map(|x| format!("{x:02x}")).collect(),
        },
        run_timeout: Duration::from_secs(60 * env("RUN_TIMEOUT_MINUTES", "60").parse::<u64>().unwrap_or(60)),
        default_harness,
    }, screens);
    local_models::init(&app);

    // First start: create the starter Bots (STARTER_BOTS file), or one primary Bot.
    if !trial && app.db.bots().is_empty() {
        let starters = std::env::var("STARTER_BOTS").ok().and_then(|p| std::fs::read_to_string(p).ok());
        let starters: Vec<Value> = starters.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        if starters.is_empty() {
            let name = env("PRIMARY_BOT_NAME", "Assistant");
            let bot = app.db.create_bot_on(&name, "#f5f5f5", "visor", &app.cfg.default_harness, default_provider.as_deref(), None, true);
            app.init_bot_files(&bot);
            features::bot_created(&app, &bot);
        }
        for s in &starters {
            let Some(name) = s["name"].as_str().map(str::trim).filter(|n| !n.is_empty()) else { continue };
            let color = s["color"].as_str().filter(|c| COLORS.contains(c)).unwrap_or(pick(&COLORS));
            let shape = shape_or_pick(s["shape"].as_str());
            let bot = app.db.create_bot_on(name, color, shape, &app.cfg.default_harness, default_provider.as_deref(), s["model"].as_str(), s["primary"] == true);
            app.write_starter_memory(&bot, s["job"].as_str().unwrap_or(""), s["rules"].as_array().map(|r| r.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default());
            app.init_bot_files(&bot);
            features::bot_created(&app, &bot);
        }
        if !starters.is_empty() {
            println!("Created {} starter Bots.", starters.len());
        }
    }

    let router = build_router(&app);

    if !trial {
        for b in app.db.bots() {
            if !adapters::supports_effort(&b.harness) && b.effort.is_some() {
                app.db.update_bot(&b.id, BotPatch { effort: Some(None), ..Default::default() });
            }
        }
        app.recover();
        cron::start(app.clone());
        features::start(&app);
    }
    if app.screens.is_some() && !trial {
        let app2 = app.clone();
        tokio::spawn(async move {
            let app = app2;
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                app.screens.as_ref().unwrap().reap(|id| app.is_running(id) || app.controls.held(id)).await;
            }
        });
        // Control the web app stopped renewing (tab closed) goes back to the Bot.
        let app2 = app.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(20)).await;
                for id in app2.controls.expire() {
                    println!("Screen: control of {id} went back to the Bot (the web app stopped checking in).");
                    app2.push_bot(&id);
                }
            }
        });
    }

    let listener = tokio::net::TcpListener::bind((host.as_str(), port)).await.expect("bind");
    println!("Listening on http://{host}:{port}");
    println!("Harnesses on PATH: {}. Default: {}.", adapters::installed().join(", "), app.cfg.default_harness);
    let ready: Vec<&str> = providers::all().iter().filter(|p| providers::not_ready(p).is_none()).map(|p| p.id.as_str()).collect();
    println!("AI providers ready: {}.", if ready.is_empty() { "none".into() } else { ready.join(", ") });
    println!("Slack: {}.", if trial { "off (trial)".to_string() } else { slack::start(app.clone()) });
    println!("Plugins: {}.", if app.plugins.has_key() { "on" } else { "off until the plugins_key credential is set (docs/plugins.md)" });
    println!("Screens: {}.", if app.screens.is_some() { "on" } else { "off (install Xvfb and openbox to turn them on)" });
    stoplog::say_last_stop(&app.cfg.data_dir);

    // On SIGTERM/SIGINT: stop agents (queued work runs after restart), then exit.
    let shutdown_app = app.clone();
    let up_since = std::time::Instant::now();
    tokio::spawn(async move {
        use tokio::signal::unix::{signal, SignalKind};
        let (mut term, mut int) = (signal(SignalKind::terminate()).unwrap(), signal(SignalKind::interrupt()).unwrap());
        let which = tokio::select! { _ = term.recv() => "SIGTERM", _ = int.recv() => "SIGINT" };
        // Say who was running when the stop arrived, so the next start can tell what asked for it.
        stoplog::record_stop(&shutdown_app.cfg.data_dir, which, up_since.elapsed().as_secs());
        shutdown_app.shutdown();
        for _ in 0..60 {
            if shutdown_app.is_idle() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        std::process::exit(0);
    });

    axum::serve(listener, router.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap();
}

/// Every route with its login layers. Split out of `main` so route tests (see features/seats_tests.rs) walk the real router.
pub(crate) fn build_router(app: &AppState) -> Router {
    let api = Router::new()
        .route("/state", get(state))
        .route("/session", get(session_check))
        .route("/stall", post(stall_report))
        .route("/events", get(events))
        .route("/harnesses/{name}/models", get(list_models))
        .route("/providers", get(list_providers))
        .route("/providers/local", get(local_models::get_local).put(local_models::save_local).delete(local_models::remove_local))
        .route("/providers/local/test", post(local_models::test_local))
        .route("/providers/connect", post(connect_provider))
        .route("/providers/detect", post(detect_provider))
        .route("/providers/services", get(provider_services))
        .route("/providers/{id}/refresh", post(refresh_provider))
        .route("/providers/{id}", axum::routing::delete(forget_provider))
        .route("/providers/{id}/models", get(provider_models))
        .route("/providers/{id}/key", axum::routing::put(set_provider_key).delete(remove_provider_key))
        .route("/providers/{id}/signin", post(signin_start))
        .route("/providers/{id}/signin/code", post(signin_code))
        .route("/providers/{id}/signin/status", get(signin_status))
        .route("/providers/{id}/signin/cancel", post(signin_cancel))
        .route("/llm/{bot}/{*rest}", axum::routing::any(llm).layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024)))
        .route("/bots", get(list_bots).post(create_bot))
        .route("/bots/{id}", patch(update_bot).delete(delete_bot))
        .route("/bots/{id}/main", post(make_main_bot))
        .route("/bots/{id}/messages", get(list_messages).post(send_message))
        .route("/bots/{id}/messages/{mid}/again", post(message_again))
        .route("/messages/{id}/reactions", axum::routing::put(react_message))
        .route("/bots/{id}/read", post(mark_read))
        .route("/bots/{id}/clear", post(clear_chat))
        .route("/bots/{id}/stop", post(stop_bot))
        .route("/bots/{id}/rotate-token", post(rotate_bot_token))
        .route("/bots/{id}/routines", get(list_routines).post(create_routine))
        .route("/routines/{id}", patch(update_routine).delete(delete_routine))
        .route("/bots/{id}/screen", get(screen_info))
        .route("/bots/{id}/screen/orientation", post(screen_orientation))
        .route("/bots/{id}/screen/input", post(screen_input_api))
        .route("/bots/{id}/control", post(set_control))
        .route("/ask", post(ask))
        .route("/handoff", post(handoff))
        .route("/review", post(review_call))
        .route("/wait-screen", post(wait_screen))
        .route("/login-form", post(login_form))
        .route("/login-1password", post(login_1password))
        .route("/bots/{id}/login-form/{mid}", post(submit_login_form))
        .route("/plugins", get(list_plugins).post(add_plugin))
        .route("/plugins/probe", get(probe_plugin))
        .route("/plugins/interest", post(plugin_interest))
        .route("/plugins/{id}", patch(update_plugin).delete(remove_plugin))
        .route("/plugins/{id}/approve-tools", post(approve_plugin_tools))
        .route("/plugins/{id}/connect", post(connect_plugin))
        .route("/plugins/{id}/key", post(plugin_key))
        .route("/plugins/{id}/disconnect", post(disconnect_plugin))
        .route("/plugin-apps/{app}", post(plugin_app))
        .route("/mcp/{bot}/{plugin}", axum::routing::any(mcp_forward))
        .merge(features::routes());
    #[cfg(feature = "saas")]
    let api = api.merge(claim::api_routes());
    let router = Router::new()
        .nest("/api", api)
        .route("/oauth/callback", get(oauth_callback))
        .fallback(get(web));
    // SEATS: one deny-by-default wall for a seat run's token (features/seat_gate.rs). Inside the login layer.
    #[cfg(feature = "saas")]
    let router = router.layer(middleware::from_fn_with_state(app.clone(), features::seat_gate::gate));
    let router = router
        .layer(middleware::from_fn_with_state(app.clone(), auth))
        .route("/healthz", get(|| async { Json(json!({ "ok": true, "commit": update::built_commit() })) }))
        // Sign-in page and the files a phone needs to install the app: outside the login.
        .route("/login", get(session::login_page).post(session::login))
        .route("/logout", post(session::logout))
        .route("/manifest.webmanifest", get(app_file))
        .route("/sw.js", get(app_file))
        .route("/icons/{name}", get(app_file))
        .route("/icons/face/{name}", get(features::webpush::face_file))
        .route("/tokens.css", get(web))
        .route("/fonts/{name}", get(web))
        // Webhooks: outside the login; each one checks its own secret.
        .merge(features::public_routes());
    // First-run claim, password setup and recovery (src/claim.rs). Each route says who may call it.
    #[cfg(feature = "saas")]
    let router = router.merge(claim::routes());
    // Text answers go gzipped: the web files are about 780 KB as plain text, a fifth of that zipped.
    let router = router.layer(tower_http::compression::CompressionLayer::new().gzip(true).compress_when(compressible));
    // Outermost: until the server is claimed, nothing but the claim page answers (src/claim.rs).
    #[cfg(feature = "saas")]
    let router = router.layer(middleware::from_fn(claim::gate));
    router.with_state(app.clone())
}

// Errors

#[derive(Debug)]
pub(crate) struct ApiError(pub(crate) StatusCode, pub(crate) String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        // A refusal the web shows in the user's language carries a stable `code` beside the English `error`.
        match coded_split(&self.1) {
            Some((code, msg)) => match code.split_once('\u{2}') {
                // A refusal may carry plain facts beside its code (the key names found, never a value).
                Some((code, extra)) => {
                    let mut body = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(extra).unwrap_or_default();
                    body.insert("error".into(), json!(msg));
                    body.insert("code".into(), json!(code));
                    (self.0, Json(serde_json::Value::Object(body))).into_response()
                }
                None => (self.0, Json(json!({ "error": msg, "code": code }))).into_response(),
            },
            None => (self.0, Json(json!({ "error": self.1 }))).into_response(),
        }
    }
}

/// A refusal with a stable code (`free_search_limit`, `pro_media`, `free_mail_limit`) the web maps to its own words.
/// The code rides in front of the English text, behind a control character, and is split off when the answer is made.
pub(crate) fn coded(status: StatusCode, code: &str, msg: impl Into<String>) -> ApiError {
    ApiError(status, format!("\u{1}{code}\u{1}{}", msg.into()))
}

/// Like `coded`, with plain facts (a JSON object) that ride beside the code in the answer.
pub(crate) fn coded_with(status: StatusCode, code: &str, extra: &serde_json::Value, msg: impl Into<String>) -> ApiError {
    ApiError(status, format!("\u{1}{code}\u{2}{extra}\u{1}{}", msg.into()))
}

/// The sentence of an error with its code and facts taken off (for a history row or an activity line).
pub(crate) fn error_text(e: &ApiError) -> &str {
    coded_split(&e.1).map(|(_, m)| m).unwrap_or(&e.1)
}

/// The facts a refusal carries beside its code (an empty object when it carries none).
#[cfg(test)]
pub(crate) fn error_facts(e: &ApiError) -> serde_json::Value {
    coded_split(&e.1).and_then(|(c, _)| c.split_once('\u{2}')).and_then(|(_, x)| serde_json::from_str(x).ok()).unwrap_or_else(|| json!({}))
}

fn coded_split(s: &str) -> Option<(&str, &str)> {
    s.strip_prefix('\u{1}')?.split_once('\u{1}')
}

pub(crate) fn bad(msg: impl Into<String>) -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, msg.into())
}

pub(crate) fn not_found(what: &str) -> ApiError {
    ApiError(StatusCode::NOT_FOUND, format!("{what} not found"))
}

type Res<T = Json<Value>> = Result<T, ApiError>;

// Auth: browser login with AUTH_PASSWORD (any username), or the Bots' token for `botctl`.

/// Who made a request: the user (browser login) or a Bot (`botctl`'s token).
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Caller {
    User,
    Bot,
}

async fn auth(State(app): State<AppState>, mut req: Request, next: Next) -> Response {
    // Defence in depth: the claim gate already answers 503 before this runs. A server that is not claimed has no user at all.
    if claim::blocking() {
        return claim::not_set_up();
    }
    let h = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let h = h.as_str();
    // The one password check lives in claim.rs: the systemd credential if there is one, otherwise the password the owner chose.
    let has_password = claim::password_set();
    let secret = claim::session_secret();
    // A Bot's own token names the Bot. The dev token (tests only) may act as any Bot.
    let bearer = h.strip_prefix("Bearer ").unwrap_or("");
    let own_bot = if bearer.is_empty() { None } else { app.db.bot_for_token(bearer) };
    let dev_bot = !bearer.is_empty() && DEV_BOT_TOKEN.get().is_some_and(|t| same(t.as_bytes(), bearer.as_bytes()));
    // SEATS: a seat run's own token (valid only while that run goes) is a Bot caller that the seat gate holds to its Bot.
    let run_bot = if own_bot.is_some() || dev_bot || bearer.is_empty() { None } else { app.seat_run_bot(bearer) };
    let bot = own_bot.is_some() || dev_bot || run_bot.is_some();
    let signed_out = session::signed_out_here(req.headers());
    // Basic auth is for scripts on a server with a credential password. On a server whose owner chose the password here (claim mode) it is
    // off: the only way in is the sign-in page, which has the lockout. A Basic attempt there is just logged for fail2ban.
    let claim_mode = claim::active();
    let basic_pass = if signed_out || !has_password || claim_mode {
        None
    } else {
        h.strip_prefix("Basic ").and_then(base64_decode).map(|creds| creds.splitn(2, |b| *b == b':').nth(1).unwrap_or_default().to_vec())
    };
    let basic = match basic_pass {
        Some(pass) => claim::auth_ok_async(pass).await,
        None => false,
    };
    let cookie = has_password && session::valid(req.headers(), &secret);
    let user = basic || cookie;
    // Without a password, anyone who can reach the server counts as the user.
    let caller = if user || (!has_password && !bot) { Some(Caller::User) } else if bot { Some(Caller::Bot) } else { None };
    let path = req.uri().path().to_string();
    let is_api = path.starts_with("/api/");
    // Opening the app renews the sign-in, so it lasts until you sign out. A browser still on the
    // old Basic login gets a lasting session too, so it stops asking.
    let page = req.method() == axum::http::Method::GET && !is_api && !path.contains('.');
    let set_cookie = if !page || !has_password {
        None
    } else if cookie {
        session::renew(req.headers())
    } else if basic {
        Some(session::create(req.headers(), &secret))
    } else {
        None
    };
    if let Some(caller) = caller {
        let is_mutation = !matches!(
            *req.method(),
            axum::http::Method::GET | axum::http::Method::HEAD | axum::http::Method::OPTIONS
        );
        if caller == Caller::User && is_mutation && session::is_cross_site(req.headers()) {
            return (StatusCode::FORBIDDEN, "Not allowed.").into_response();
        }
        // A Bot may only speak for itself: any Bot id it names must be its own.
        // A seat run's token goes through the same check as a Bot's own token: the Bot it names must be its own, byte for byte in the path.
        if let Some(me) = own_bot.as_deref().or(run_bot.as_deref()).filter(|_| caller == Caller::Bot) {
            match check_claims(me, req).await {
                Ok(r) => req = r,
                Err(res) => return res,
            }
        }
        req.extensions_mut().insert(caller);
        if let Some(b) = own_bot.clone().filter(|_| caller == Caller::Bot) {
            req.extensions_mut().insert(features::seat_gate::OwnBot(b));
        }
        if let Some(b) = run_bot {
            req.extensions_mut().insert(features::seat_gate::SeatRun(b));
        }
        let mut res = next.run(req).await;
        if let Some(c) = set_cookie {
            res.headers_mut().append(header::SET_COOKIE, c);
        }
        res
    } else if h.starts_with("Basic ") && !signed_out && claim_mode {
        claim::basic_refused(req.headers(), req.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|c| c.0));
        (StatusCode::UNAUTHORIZED, "Login required").into_response()
    } else if h.starts_with("Basic ") && !signed_out {
        // Scripts that use Basic auth with a wrong password keep the old answer.
        (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Basic realm=\"Bots\"")], "Login required").into_response()
    } else {
        let pq = req.uri().path_and_query().map(|p| p.as_str().to_string()).unwrap_or(path);
        session::signed_out(&pq, is_api)
    }
}

/// The user gives a Bot a fresh server token (for example after a leak). Its next run uses the new one.
async fn rotate_bot_token(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    features::user_only(caller)?;
    if app.db.bot(&id).is_none() || !app.db.rotate_bot_token(&id) {
        return Err(not_found("Bot"));
    }
    Ok(Json(json!({ "ok": true })))
}

const MAX_CLAIM_BODY: usize = 16 * 1024 * 1024;

/// Which Bot ids a request names as the CALLER. The caller's id is the path segment
/// (`/api/bots/{id}/..`, `/api/llm/{id}/..`, `/api/mcp/{id}/..`), the query (`from`, `bot`, `bot_id`,
/// `botId`, decoded the way axum decodes it) and the JSON body's `from`. In a body, `bot`, `bot_id`
/// and `botId` name the caller only when `from` is missing; next to a `from` they name a TARGET
/// (`botctl bot soul <other>`), which the route itself checks.
fn named_bots(path: &str, query: &str, body: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut seg = path.trim_start_matches('/').split('/');
    if seg.next() == Some("api") && matches!(seg.next(), Some("bots" | "llm" | "mcp")) {
        out.extend(seg.next().filter(|s| !s.is_empty()).map(String::from));
    }
    if let Ok(axum::extract::Query(pairs)) = axum::extract::Query::<Vec<(String, String)>>::try_from_uri(&format!("/?{query}").parse().unwrap_or_default()) {
        out.extend(pairs.into_iter().filter(|(k, v)| ["from", "bot", "bot_id", "botId"].contains(&k.as_str()) && !v.is_empty()).map(|(_, v)| v));
    }
    let from = body["from"].as_str().filter(|v| !v.is_empty());
    match from {
        Some(f) => out.push(f.to_string()),
        None => out.extend(["bot", "bot_id", "botId"].iter().filter_map(|k| body[*k].as_str().filter(|v| !v.is_empty())).map(String::from)),
    }
    out
}

/// 403 unless every Bot id the request names is `me`. Reads (and puts back) a JSON body.
async fn check_claims(me: &str, req: Request) -> Result<Request, Response> {
    let (parts, body) = req.into_parts();
    // The model proxy streams big bodies and names the Bot only in its path.
    let (body, json) = if parts.uri.path().starts_with("/api/llm/") {
        (body, Value::Null)
    } else {
        let Ok(b) = axum::body::to_bytes(body, MAX_CLAIM_BODY).await else {
            return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, "Request too large".into()).into_response());
        };
        let j = serde_json::from_slice(&b).unwrap_or(Value::Null);
        (axum::body::Body::from(b), j)
    };
    if named_bots(parts.uri.path(), parts.uri.query().unwrap_or(""), &json).iter().any(|b| b != me) {
        return Err(ApiError(StatusCode::FORBIDDEN, "That is not your Bot id. Each request must name the Bot it comes from".into()).into_response());
    }
    Ok(Request::from_parts(parts, body))
}

/// Constant-time comparison.
pub(crate) fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

pub(crate) fn base64_decode(s: &str) -> Option<Vec<u8>> {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let (mut out, mut buf, mut bits) = (Vec::new(), 0u32, 0);
    for c in s.trim().bytes().filter(|c| *c != b'=') {
        buf = (buf << 6) | T.iter().position(|x| *x == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
        }
    }
    Some(out)
}

// Web app: embedded in the binary. Set WEB_DIR to serve from disk while editing it.

/// Every web file, embedded: (path, contents). Feature modules each have a .js and a .css.
const WEB_FILES: &[(&str, &str)] = &[
    ("index.html", include_str!("../../web/index.html")),
    ("tokens.css", include_str!("../../web/tokens.css")),
    ("app.js", include_str!("../../web/app.js")),
    ("styles.css", include_str!("../../web/styles.css")),
    ("faces.js", include_str!("../../web/faces.js")),
    ("faces.css", include_str!("../../web/faces.css")),
    ("features/lanes.js", include_str!("../../web/features/lanes.js")),
    ("features/lanes.css", include_str!("../../web/features/lanes.css")),
    ("features/living-memory.js", include_str!("../../web/features/living-memory.js")),
    ("features/memory.js", include_str!("../../web/features/memory.js")),
    ("features/export.css", include_str!("../../web/features/export.css")),
    ("features/memory.css", include_str!("../../web/features/memory.css")),
    ("features/brain.js", include_str!("../../web/features/brain.js")),
    ("features/brain.css", include_str!("../../web/features/brain.css")),
    ("features/waiting.js", include_str!("../../web/features/waiting.js")),
    ("features/live.js", include_str!("../../web/features/live.js")),
    ("features/whiteboard.js", include_str!("../../web/features/whiteboard.js")),
    ("features/design.js", include_str!("../../web/features/design.js")),
    ("features/live.css", include_str!("../../web/features/live.css")),
    ("features/waiting.css", include_str!("../../web/features/waiting.css")),
    ("features/seats.js", include_str!("../../web/features/seats.js")),
    ("features/seats.css", include_str!("../../web/features/seats.css")),
    ("features/feed.js", include_str!("../../web/features/feed.js")),
    ("features/feed.css", include_str!("../../web/features/feed.css")),
    ("features/routines.js", include_str!("../../web/features/routines.js")),
    ("features/routines.css", include_str!("../../web/features/routines.css")),
    ("features/triggers.js", include_str!("../../web/features/triggers.js")),
    ("features/triggers.css", include_str!("../../web/features/triggers.css")),
    ("features/rules.js", include_str!("../../web/features/rules.js")),
    ("features/rules.css", include_str!("../../web/features/rules.css")),
    ("features/drafts.js", include_str!("../../web/features/drafts.js")),
    ("features/drafts.css", include_str!("../../web/features/drafts.css")),
    ("features/activity.js", include_str!("../../web/features/activity.js")),
    ("features/activity.css", include_str!("../../web/features/activity.css")),
    ("features/usage.js", include_str!("../../web/features/usage.js")),
    ("features/usage.css", include_str!("../../web/features/usage.css")),
    ("features/updates.js", include_str!("../../web/features/updates.js")),
    ("features/updates.css", include_str!("../../web/features/updates.css")),
    ("features/settings.js", include_str!("../../web/features/settings.js")),
    ("features/settings.css", include_str!("../../web/features/settings.css")),
    ("features/ai-bots.js", include_str!("../../web/features/ai-bots.js")),
    ("features/ai-providers.js", include_str!("../../web/features/ai-providers.js")),
    ("features/ai-providers.css", include_str!("../../web/features/ai-providers.css")),
    ("features/local-models.js", include_str!("../../web/features/local-models.js")),
    ("features/local-models.css", include_str!("../../web/features/local-models.css")),
    ("features/chatkit.js", include_str!("../../web/features/chatkit.js")),
    ("features/chatkit.css", include_str!("../../web/features/chatkit.css")),
    ("features/attach.js", include_str!("../../web/features/attach.js")),
    ("features/attach.css", include_str!("../../web/features/attach.css")),
    ("features/files.js", include_str!("../../web/features/files.js")),
    ("features/files.css", include_str!("../../web/features/files.css")),
    ("features/viewers.js", include_str!("../../web/features/viewers.js")),
    ("features/viewers.css", include_str!("../../web/features/viewers.css")),
    ("features/artifacts.js", include_str!("../../web/features/artifacts.js")),
    ("features/export.js", include_str!("../../web/features/export.js")),
    ("features/artifacts.css", include_str!("../../web/features/artifacts.css")),
    ("features/accounts.js", include_str!("../../web/features/accounts.js")),
    ("features/accounts.css", include_str!("../../web/features/accounts.css")),
    ("features/inherit.js", include_str!("../../web/features/inherit.js")),
    ("features/inherit.css", include_str!("../../web/features/inherit.css")),
    ("features/mail.js", include_str!("../../web/features/mail.js")),
    ("features/mail.css", include_str!("../../web/features/mail.css")),
    ("features/search.js", include_str!("../../web/features/search.js")),
    ("features/search.css", include_str!("../../web/features/search.css")),
    ("features/github.js", include_str!("../../web/features/github.js")),
    ("features/github.css", include_str!("../../web/features/github.css")),
    ("features/media.js", include_str!("../../web/features/media.js")),
    ("features/media.css", include_str!("../../web/features/media.css")),
    ("features/passwords.js", include_str!("../../web/features/passwords.js")),
    ("features/passwords.css", include_str!("../../web/features/passwords.css")),
    ("features/freeze.js", include_str!("../../web/features/freeze.js")),
    ("features/polish.js", include_str!("../../web/features/polish.js")),
    ("features/polish.css", include_str!("../../web/features/polish.css")),
    ("features/speech.js", include_str!("../../web/features/speech.js")),
    ("features/speech.css", include_str!("../../web/features/speech.css")),
    ("features/voicelines.js", include_str!("../../web/features/voicelines.js")),
    ("features/voice.js", include_str!("../../web/features/voice.js")),
    ("features/voice-v2.js", include_str!("../../web/features/voice-v2.js")),
    ("features/voicetalk.js", include_str!("../../web/features/voicetalk.js")),
    ("features/voice.css", include_str!("../../web/features/voice.css")),
    ("features/reactions.js", include_str!("../../web/features/reactions.js")),
    ("features/reactions.css", include_str!("../../web/features/reactions.css")),
    ("features/quote.js", include_str!("../../web/features/quote.js")),
    ("features/quote.css", include_str!("../../web/features/quote.css")),
    ("features/revisions.js", include_str!("../../web/features/revisions.js")),
    ("features/revisions.css", include_str!("../../web/features/revisions.css")),
    ("features/editors.js", include_str!("../../web/features/editors.js")),
    ("features/docs.js", include_str!("../../web/features/docs.js")),
    ("features/make-new.js", include_str!("../../web/features/make-new.js")),
    ("features/editors.css", include_str!("../../web/features/editors.css")),
    ("features/docs.css", include_str!("../../web/features/docs.css")),
    ("features/sheets-calc.js", include_str!("../../web/features/sheets-calc.js")),
    ("features/sheets.js", include_str!("../../web/features/sheets.js")),
    ("features/sheets.css", include_str!("../../web/features/sheets.css")),
    ("features/slides.js", include_str!("../../web/features/slides.js")),
    ("features/slides.css", include_str!("../../web/features/slides.css")),
    ("features/data.js", include_str!("../../web/features/data.js")),
    ("features/data.css", include_str!("../../web/features/data.css")),
    ("features/make-more.js", include_str!("../../web/features/make-more.js")),
    ("features/rooms.js", include_str!("../../web/features/rooms.js")),
    ("features/rooms.css", include_str!("../../web/features/rooms.css")),
    ("features/huddles.js", include_str!("../../web/features/huddles.js")),
    ("features/huddles.css", include_str!("../../web/features/huddles.css")),
    ("features/groups.js", include_str!("../../web/features/groups.js")),
    ("features/archive.js", include_str!("../../web/features/archive.js")),
    ("features/groups.css", include_str!("../../web/features/groups.css")),
    ("features/spaces.js", include_str!("../../web/features/spaces.js")),
    ("features/spaces.css", include_str!("../../web/features/spaces.css")),
    ("login.html", include_str!("../../web/login.html")),
    ("manifest.webmanifest", include_str!("../../web/manifest.webmanifest")),
    ("sw.js", include_str!("../../web/sw.js")),
    ("pwa.js", include_str!("../../web/pwa.js")),
    ("i18n.js", include_str!("../../web/i18n.js")),
    ("i18n/es.js", include_str!("../../web/i18n/es.js")),
    ("features/device.js", include_str!("../../web/features/device.js")),
    ("features/laptop.js", include_str!("../../web/features/laptop.js")),
    ("features/websearch.js", include_str!("../../web/features/websearch.js")),
    ("features/jobs.js", include_str!("../../web/features/jobs.js")),
    ("features/jobs.css", include_str!("../../web/features/jobs.css")),
    ("features/cards.js", include_str!("../../web/features/cards.js")),
    ("features/cards.css", include_str!("../../web/features/cards.css")),
    ("features/team.js", include_str!("../../web/features/team.js")),
    ("features/team.css", include_str!("../../web/features/team.css")),
    ("features/ai-cards.css", include_str!("../../web/features/ai-cards.css")),
    ("features/newbot.css", include_str!("../../web/features/newbot.css")),
    ("features/bot-settings.css", include_str!("../../web/features/bot-settings.css")),
    ("features/proactive.js", include_str!("../../web/features/proactive.js")),
    ("features/proactive.css", include_str!("../../web/features/proactive.css")),
    ("features/firstrun.js", include_str!("../../web/features/firstrun.js")),
    ("features/firstrun.css", include_str!("../../web/features/firstrun.css")),
    ("features/places.css", include_str!("../../web/features/places.css")),
    ("sober.css", include_str!("../../web/sober.css")),
    ("vendor/pdf.min.js", include_str!("../../web/vendor/pdf.min.js")),
    ("vendor/pdf.worker.min.js", include_str!("../../web/vendor/pdf.worker.min.js")),
    ("controls.css", include_str!("../../web/controls.css")),
    ("controls.js", include_str!("../../web/controls.js")),
    ("features/boardview.css", include_str!("../../web/features/boardview.css")),
    ("features/whiteboard.css", include_str!("../../web/features/whiteboard.css")),
    ("features/design.css", include_str!("../../web/features/design.css")),
    ("standard.css", include_str!("../../web/standard.css")),
    ("features/frame.js", include_str!("../../web/features/frame.js")),
    ("features/chatmenu.js", include_str!("../../web/features/chatmenu.js")),
    ("features/frame.css", include_str!("../../web/features/frame.css")),
    ("features/finish.css", include_str!("../../web/features/finish.css")),
    ("features/tidy.css", include_str!("../../web/features/tidy.css")),
    ("features/tidy-chat.css", include_str!("../../web/features/tidy-chat.css")),
    ("features/tidy-home.css", include_str!("../../web/features/tidy-home.css")),
    ("features/tidy-pages.css", include_str!("../../web/features/tidy-pages.css")),
    ("features/shell.css", include_str!("../../web/features/shell.css")),
    ("features/shell.js", include_str!("../../web/features/shell.js")),
    ("features/code.js", include_str!("../../web/features/code.js")),
    ("features/code-studio.js", include_str!("../../web/features/code-studio.js")),
    ("features/makereal.js", include_str!("../../web/features/makereal.js")),
    ("features/makereal.css", include_str!("../../web/features/makereal.css")),
    ("features/code.css", include_str!("../../web/features/code.css")),
    ("features/code-parts.js", include_str!("../../web/features/code-parts.js")),
    ("features/code-parts.css", include_str!("../../web/features/code-parts.css")),
    ("features/code-hood.js", include_str!("../../web/features/code-hood.js")),
    ("features/code-hood.css", include_str!("../../web/features/code-hood.css")),
    ("features/code-templates.js", include_str!("../../web/features/code-templates.js")),
    ("features/code-templates.css", include_str!("../../web/features/code-templates.css")),
    ("features/tidy-settings.css", include_str!("../../web/features/tidy-settings.css")),
];

/// App icons for the home screen, served under /icons/<name>.
const ICON_FILES: &[(&str, &[u8])] = &[
    ("icon-32.png", include_bytes!("../../web/icons/icon-32.png")),
    ("icon-48.png", include_bytes!("../../web/icons/icon-48.png")),
    ("icon-96.png", include_bytes!("../../web/icons/icon-96.png")),
    ("icon-144.png", include_bytes!("../../web/icons/icon-144.png")),
    ("icon-256.png", include_bytes!("../../web/icons/icon-256.png")),
    ("icon-384.png", include_bytes!("../../web/icons/icon-384.png")),
    ("icon-192.png", include_bytes!("../../web/icons/icon-192.png")),
    ("icon-512.png", include_bytes!("../../web/icons/icon-512.png")),
    ("maskable-512.png", include_bytes!("../../web/icons/maskable-512.png")),
    ("apple-touch-icon.png", include_bytes!("../../web/icons/apple-touch-icon.png")),
    ("favicon.svg", include_bytes!("../../web/icons/favicon.svg")),
    // White on transparent: the small mark Android draws in the status bar and on a notification's left side.
    ("badge-96.png", include_bytes!("../../web/icons/badge-96.png")),
    ("monochrome-512.png", include_bytes!("../../web/icons/monochrome-512.png")),
];

/// One embedded web file as text (or from WEB_DIR while editing), with the product name filled in.
pub(crate) fn web_text(name: &str) -> String {
    let Some((file, embedded)) = WEB_FILES.iter().find(|(f, _)| *f == name) else { return String::new() };
    let text = match WEB_DIR.get().and_then(|d| d.as_ref()) {
        Some(dir) => std::fs::read_to_string(dir.join(file)).unwrap_or_default(),
        None => embedded.to_string(),
    };
    product::fill(&text)
}

/// The install files (manifest, service worker, icons). Public: a phone fetches them without the login.
async fn app_file(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if let Some(name) = path.strip_prefix("icons/") {
        let Some((file, embedded)) = ICON_FILES.iter().find(|(f, _)| *f == name) else {
            return (StatusCode::NOT_FOUND, "Not found").into_response();
        };
        let kind = if file.ends_with(".svg") { "image/svg+xml" } else { "image/png" };
        let body = match WEB_DIR.get().and_then(|d| d.as_ref()) {
            Some(dir) => std::fs::read(dir.join("icons").join(file)).unwrap_or_default(),
            None => embedded.to_vec(),
        };
        return ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "public, max-age=86400")], body).into_response();
    }
    let kind = if path == "sw.js" { "text/javascript; charset=utf-8" } else { "application/manifest+json" };
    ([(header::CONTENT_TYPE, kind), (header::CACHE_CONTROL, "no-cache")], web_text(path)).into_response()
}

/// The two fonts, served under /fonts/<name>.
const FONT_FILES: &[(&str, &[u8])] = &[
    ("inter-latin-opsz-normal.woff2", include_bytes!("../../web/fonts/inter-latin-opsz-normal.woff2")),
    ("geist-mono-latin-wght-normal.woff2", include_bytes!("../../web/fonts/geist-mono-latin-wght-normal.woff2")),
];

async fn web(uri: axum::http::Uri, headers: axum::http::HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    if let Some(name) = path.strip_prefix("fonts/") {
        let Some((file, embedded)) = FONT_FILES.iter().find(|(f, _)| *f == name) else {
            return (StatusCode::NOT_FOUND, "Not found").into_response();
        };
        let body = match WEB_DIR.get().unwrap() {
            Some(dir) => std::fs::read(dir.join("fonts").join(file)).unwrap_or_default(),
            None => embedded.to_vec(),
        };
        return ([(header::CONTENT_TYPE, "font/woff2"), (header::CACHE_CONTROL, "public, max-age=31536000, immutable")], body).into_response();
    }
    let path = if path.is_empty() { "index.html" } else { path };
    let Some((file, embedded)) = WEB_FILES.iter().find(|(f, _)| *f == path) else {
        return (StatusCode::NOT_FOUND, "Not found").into_response();
    };
    let kind = match file.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        _ => "text/css; charset=utf-8",
    };
    let (body, tag) = web_filled(file, embedded);
    // A file asked for by its fingerprint (index.html names every file as `name?v=<fingerprint>`) can
    // never change, so the phone keeps it and a reload asks for nothing but index.html. A new install
    // changes the fingerprints, so the phone fetches the new files at once.
    let pinned = *file != "index.html" && uri.query().is_some_and(|q| q.split('&').any(|kv| kv.strip_prefix("v=").is_some_and(|v| tag.trim_matches('"') == v)));
    let cache = if pinned { "public, max-age=31536000, immutable" } else { "no-cache" };
    // "no-cache" still means: ask every time. A browser that already has this exact file gets a tiny
    // "not changed" answer instead of the whole file.
    let same = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()).is_some_and(|v| v.split(',').any(|t| t.trim() == tag));
    let common = [(header::CACHE_CONTROL, cache.to_string()), (header::ETAG, tag)];
    if same {
        return (StatusCode::NOT_MODIFIED, common).into_response();
    }
    ([(header::CONTENT_TYPE, kind.to_string())], common, body.to_string()).into_response()
}

/// One web file, filled in and fingerprinted. The embedded files never change while botd runs, so each
/// is done once; while editing (WEB_DIR) it is read fresh every time. Only names from WEB_FILES are ever
/// read from disk, so no path tricks. index.html names each other file with its fingerprint.
fn web_filled(file: &'static str, embedded: &'static str) -> Filled {
    static FILLED: OnceLock<std::sync::Mutex<std::collections::HashMap<&'static str, Filled>>> = OnceLock::new();
    let fresh = || {
        let body = match WEB_DIR.get().and_then(|d| d.as_ref()) {
            Some(dir) => std::fs::read_to_string(dir.join(file)).unwrap_or_default(),
            None => embedded.to_string(),
        };
        let mut body = product::fill(&body); // the name comes from the server, not from the file
        if file == "index.html" {
            for (name, text) in WEB_FILES.iter().filter(|(n, _)| *n != "index.html") {
                let tag = web_filled(name, text).1;
                let v = tag.trim_matches('"');
                for attr in ["src", "href"] {
                    body = body.replace(&format!("{attr}=\"{name}\""), &format!("{attr}=\"{name}?v={v}\""));
                }
            }
        }
        let tag = web_etag(&body);
        (Arc::<str>::from(body), tag)
    };
    if WEB_DIR.get().and_then(|d| d.as_ref()).is_some() {
        return fresh();
    }
    if let Some(f) = FILLED.get_or_init(Default::default).lock().unwrap().get(file) {
        return f.clone();
    }
    let f = fresh(); // outside the lock: index.html fills the others first
    FILLED.get().unwrap().lock().unwrap().entry(file).or_insert(f).clone()
}

/// For a file answer: its ETag, and whether the browser already has exactly these bytes (then the
/// answer is a tiny 304 instead of the whole file). Used for Library files, pictures and pages.
pub(crate) fn etag_for(headers: &axum::http::HeaderMap, bytes: &[u8]) -> (axum::http::HeaderValue, bool) {
    use sha2::Digest;
    let h = sha2::Sha256::digest(bytes);
    let tag = format!("\"{}\"", h[..12].iter().map(|b| format!("{b:02x}")).collect::<String>());
    let same = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()).is_some_and(|v| v.split(',').any(|t| t.trim() == tag));
    (axum::http::HeaderValue::from_str(&tag).unwrap(), same)
}

/// The 304 answer for [etag_for], with the same cache rule as the full answer.
pub(crate) fn not_modified(tag: axum::http::HeaderValue, cache: &'static str) -> Response {
    (StatusCode::NOT_MODIFIED, [(header::ETAG, tag), (header::CACHE_CONTROL, axum::http::HeaderValue::from_static(cache))]).into_response()
}

/// A web file with the product name filled in, and its ETag.
type Filled = (Arc<str>, String);

/// A short fingerprint of a web file's text, for the ETag header.
fn web_etag(body: &str) -> String {
    use sha2::Digest;
    let h = sha2::Sha256::digest(body.as_bytes());
    format!("\"{}\"", h[..12].iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// Which answers are sent gzipped (when the browser asks for it): the web files and JSON.
/// Never the live stream, pictures, video, downloads or anything tiny.
fn compressible(_: StatusCode, _: axum::http::Version, h: &axum::http::HeaderMap, _: &axum::http::Extensions) -> bool {
    let kind = h.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    let text = ["text/html", "text/css", "text/javascript", "application/json", "application/manifest+json"].iter().any(|k| kind.starts_with(k));
    let small = h.get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok()).is_some_and(|n| n < 1024);
    text && !small
}

// Live updates: one Server-Sent Events stream with everything.

async fn events(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>) -> Result<impl IntoResponse, ApiError> {
    features::user_only(caller)?;
    let stream = BroadcastStream::new(app.tx.subscribe()).map(|r| {
        // A slow client that missed events is told to reload its state.
        Ok::<_, Infallible>(Event::default().data(r.unwrap_or_else(|_| r#"{"type":"resync"}"#.into())))
    });
    Ok(([("x-accel-buffering", "no")], Sse::new(stream).keep_alive(
        // A named "ping" (not a comment) so the web app can tell a live line from a dead one.
        KeepAlive::new().interval(Duration::from_secs(15)).event(Event::default().event("ping").data("")),
    )))
}

// Bots

/// The log lines for one stall report, most useful first: how long, the calls still open (never cut), the user's last taps, slow frames, last marks.
/// Each field is cut on its own and the whole report stays near 16,000 characters.
fn stall_lines(v: &Value) -> Vec<String> {
    let field = |k: &str, max: usize| -> Option<String> {
        let x = v.get(k).filter(|x| !x.is_null())?;
        let text = match x {
            Value::Array(a) => a.iter().map(|i| i.as_str().map(String::from).unwrap_or_else(|| i.to_string())).collect::<Vec<_>>().join(" | "),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        Some(text.replace(['\n', '\r'], " ").chars().take(max).collect())
    };
    let mut out = vec![];
    let ms = field("stalledMs", 20).map(|m| format!("{m} ms (never ended)")).or_else(|| field("endedAfterMs", 20).map(|m| format!("{m} ms (ended)")));
    out.push(format!("page stalled: {}", ms.unwrap_or_else(|| "unknown".into())));
    for (label, key, max) in [("open calls", "openCalls", 6000), ("user marks", "userMarks", 2000), ("slow frames", "slow", 2500), ("last marks", "lastMarks", 5000), ("last marks", "marks", 5000)] {
        if let Some(t) = field(key, max) {
            out.push(format!("{label}: {t}"));
        }
    }
    out
}

/// The page reports that it stopped answering (see web/features/freeze.js), so a freeze names its own cause in the server log.
async fn stall_report(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Json(v): Json<Value>) -> &'static str {
    for line in stall_lines(&v) {
        eprintln!("{line}");
    }
    if caller == Caller::User {
        features::stalls::save(&app, &v); // only the owner's page; a Bot's call can't push real reports out. Kept for Settings > Computer > App freezes
    }
    "ok"
}

async fn state(State(app): State<AppState>) -> Json<Value> {
    let bots: Vec<Value> = app.db.bots().iter().map(|b| app.bot_view(b)).collect();
    Json(json!({
        "product": product::PRODUCT,
        "saas": cfg!(feature = "saas"),
        "me": features::settings_pages::me_view(&app),
        "harnesses": adapters::installed(),
        "defaultHarness": app.cfg.default_harness,
        "providers": provider_list(),
        "defaultProvider": providers::of(std::env::var("DEFAULT_PROVIDER").ok().as_deref(), &app.cfg.default_harness).map(|p| p.id.clone()),
        "bots": bots,
    }))
}

/// Models and reasoning efforts the harness offers on this server.
async fn list_models(Path(name): Path<String>) -> Res {
    if adapters::get(&name).is_none() {
        return Err(not_found("Harness"));
    }
    let list = tokio::task::spawn_blocking(move || adapters::models(&name)).await.unwrap_or_default();
    Ok(Json(json!(list)))
}

/// AI providers, and whether each is ready on this server.
pub fn provider_list() -> Vec<Value> {
    let keys_in_app = providers::keys_in_app();
    providers::all()
        .iter()
        .map(|p| {
            let mut why = providers::not_ready(p);
            let plan = !p.uses_key() && p.credential.is_none() && p.harness != "pi";
            let signed = !plan || signin::signed_in(&p.harness);
            if why.is_none() && !signed {
                why = Some("Sign-in needed.".into());
            }
            json!({ "id": p.id, "label": p.label, "harness": p.harness, "harnessName": providers::harness_name(&p.harness),
                    "note": p.note, "apiKey": p.uses_key() && !p.local, "keysInApp": keys_in_app, "keySource": providers::key_source(p), "custom": p.custom, "models": p.models.len(), "supportsEffort": !p.local && adapters::supports_effort(&p.harness), "local": p.local, "localSet": p.local && local_models::url().is_some(), "ready": why.is_none(), "plan": plan, "signedIn": signed, "why": why })
        })
        .collect()
}

async fn list_providers() -> Json<Value> {
    Json(json!(tokio::task::spawn_blocking(provider_list).await.unwrap_or_default()))
}

/// Paste a key, the app recognises the service, checks the key, lists the models and switches it on.
async fn connect_provider(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Json(v): Json<Value>) -> Res {
    owner_only_keys(caller)?;
    if !providers::keys_in_app() {
        return Err(bad(providers::NO_MASTER));
    }
    let key = v["key"].as_str().unwrap_or("");
    // Free holds one key: another provider's key is Pro (402), the same as adding a key one provider at a time.
    let stopped: std::sync::Mutex<Option<ApiError>> = std::sync::Mutex::new(None);
    let gate = |id: &str| -> Result<(), String> {
        keys_gate_id(providers::data_dir().as_deref(), id).map_err(|e| {
            *stopped.lock().unwrap_or_else(|x| x.into_inner()) = Some(e);
            "GATE".to_string()
        })
    };
    let work = provider_connect::connect(key, v["service"].as_str(), v["address"].as_str(), &gate);
    let answer = match tokio::time::timeout(std::time::Duration::from_secs(75), work).await {
        Ok(a) => a,
        Err(_) => return Err(bad("This is taking too long. The service did not answer. Try again in a minute.".to_string())),
    };
    let out = match answer {
        Ok(o) => o,
        Err(e) if e == "UNKNOWN" => return Ok(Json(json!({ "unknown": true }))), // the app then asks which service it is
        Err(_) if stopped.lock().unwrap_or_else(|x| x.into_inner()).is_some() => return Err(stopped.lock().unwrap_or_else(|x| x.into_inner()).take().unwrap()),
        Err(e) => return Err(bad(e)),
    };
    app.send(json!({ "type": "resync" }));
    Ok(Json(out))
}

/// `POST /api/providers/detect { key }`: which service the key looks like, from the key alone. Nothing is sent anywhere.
async fn detect_provider(axum::Extension(caller): axum::Extension<Caller>, Json(v): Json<Value>) -> Res {
    owner_only_keys(caller)?;
    Ok(Json(json!({ "label": provider_connect::detect(v["key"].as_str().unwrap_or("")) })))
}

/// `keys_gate` for a provider that may not exist yet (the app is adding it): by id.
fn keys_gate_id(dir: Option<&std::path::Path>, id: &str) -> Result<(), ApiError> {
    let has = |q: &providers::Provider| q.credential.as_deref().is_some_and(|c| providers::credential(c).is_some());
    let Some(dir) = dir else { return Ok(()) };
    let other_key = providers::all().iter().any(|q| q.uses_key() && !q.local && q.id != id && has(q));
    let own_key = providers::get(id).is_some_and(has);
    if other_key && !own_key { license::require(dir, "keys") } else { Ok(()) }
}

/// The services the app can connect, for when a key isn't recognised from its start.
async fn provider_services() -> Json<Value> {
    Json(json!(provider_connect::SERVICES.iter().map(|s| json!({ "id": s.id, "label": s.label })).collect::<Vec<_>>()))
}

async fn refresh_provider(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    owner_only_keys(caller)?;
    let out = provider_connect::refresh(&id).await.map_err(bad)?;
    app.send(json!({ "type": "resync" }));
    Ok(Json(out))
}

/// Forget a key pasted in the app. A provider added from the app goes too, unless a Bot uses it.
async fn forget_provider(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    owner_only_keys(caller)?;
    let p = providers::get(&id).ok_or_else(|| not_found("AI provider"))?;
    let using: Vec<String> = app.db.bots().iter().filter(|b| b.provider.as_deref() == Some(id.as_str())).map(|b| b.name.clone()).collect();
    if !using.is_empty() {
        return Err(bad(format!("{} still uses {}. Move {} to another AI first.", using.join(", "), p.label, if using.len() == 1 { "it" } else { "them" })));
    }
    if p.custom {
        providers::remove_from_app(&id).map_err(bad)?;
    } else if let Some(c) = &p.credential {
        providers::remove_named_key(c).map_err(bad)?;
    }
    app.send(json!({ "type": "resync" }));
    Ok(Json(json!({ "ok": true })))
}

fn plan_harness(id: &str) -> Result<String, ApiError> {
    providers::get(id).filter(|p| !p.uses_key() && p.credential.is_none() && p.harness != "pi").map(|p| p.harness.clone()).ok_or_else(|| bad("This AI doesn't use a plan sign-in."))
}

/// Starts a plan sign-in from the app: returns the link to open.
/// Owner only. A plan sign-in is Pro (402 on Free).
async fn signin_start(axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    owner_only_keys(caller)?;
    signin_gate(providers::data_dir().as_deref())?;
    let h = plan_harness(&id)?;
    Ok(Json(signin::start(&h).await.map_err(bad)?))
}

/// Owner only. Finishing a plan sign-in is Pro (402 on Free).
async fn signin_code(axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Res {
    owner_only_keys(caller)?;
    signin_gate(providers::data_dir().as_deref())?;
    let h = plan_harness(&id)?;
    signin::code(&h, v["code"].as_str().unwrap_or("")).await.map_err(bad)?;
    Ok(Json(json!({ "ok": true })))
}

async fn signin_cancel(axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    owner_only_keys(caller)?;
    signin::cancel(&plan_harness(&id)?).await;
    Ok(Json(json!({ "ok": true })))
}

async fn signin_status(axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    owner_only_keys(caller)?;
    let h = plan_harness(&id)?;
    Ok(Json(signin::status(&h).await))
}

fn owner_only_keys(caller: Caller) -> Result<(), ApiError> {
    if caller == Caller::User { Ok(()) } else { Err(ApiError(StatusCode::FORBIDDEN, "Only the owner manages AI keys".into())) }
}

/// Plan sign-in is Pro. `dir` is the data folder (None only before startup, then nothing is held back).
fn signin_gate(dir: Option<&std::path::Path>) -> Result<(), ApiError> {
    dir.map_or(Ok(()), |d| license::require(d, "keys"))
}

/// Free holds one API key, replaceable and never added to: a key for a provider that has none, while another provider
/// already has one, is Pro. Replacing a provider's own key is always allowed. Nothing already saved is touched.
fn keys_gate(dir: Option<&std::path::Path>, p: &providers::Provider) -> Result<(), ApiError> {
    keys_gate_with(dir, p, |q| q.credential.as_deref().is_some_and(|c| providers::credential(c).is_some()))
}

/// `keys_gate` with the "does this provider hold a key" question passed in (so a test can answer it).
fn keys_gate_with(dir: Option<&std::path::Path>, p: &providers::Provider, has: impl Fn(&providers::Provider) -> bool) -> Result<(), ApiError> {
    let Some(dir) = dir else { return Ok(()) };
    let other_key = providers::all().iter().any(|q| q.uses_key() && q.id != p.id && has(q));
    if other_key && !has(p) { license::require(dir, "keys") } else { Ok(()) }
}

/// Adds a key in the app: checked with one cheap request, then saved. Never echoed back. Owner only.
/// A second provider's key is Pro (402 on Free); replacing the one key is free.
async fn set_provider_key(axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Res {
    owner_only_keys(caller)?;
    let p = providers::get(&id).filter(|p| p.uses_key() && !p.local).ok_or_else(|| bad("This provider doesn't use a key."))?;
    let key = providers::clean_key(v["key"].as_str().unwrap_or("")).map_err(bad)?;
    if !providers::keys_in_app() {
        return Err(bad(providers::NO_MASTER));
    }
    keys_gate(providers::data_dir().as_deref(), p)?;
    match providers::probe(p.base_url.as_deref().unwrap_or(""), p.auth.as_deref(), &key).await {
        providers::Probe::Refused => return Err(bad(format!("That key was refused by {}. Check it and try again.", p.label))),
        providers::Probe::Unreachable => {
            return Err(ApiError(StatusCode::BAD_GATEWAY, format!("Couldn't reach {} to check the key. Nothing was saved.", p.label)));
        }
        providers::Probe::Accepted => {}
    }
    providers::save_key(p, &key).map_err(|e| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    Ok(Json(json!({ "ok": true, "providers": tokio::task::spawn_blocking(provider_list).await.unwrap_or_default() })))
}

async fn remove_provider_key(axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    owner_only_keys(caller)?;
    let p = providers::get(&id).filter(|p| p.uses_key() && !p.local).ok_or_else(|| bad("This provider doesn't use a key."))?;
    providers::remove_key(p).map_err(bad)?;
    Ok(Json(json!({ "ok": true, "providers": tokio::task::spawn_blocking(provider_list).await.unwrap_or_default() })))
}

async fn provider_models(Path(id): Path<String>) -> Res {
    let p = providers::get(&id).ok_or_else(|| not_found("AI provider"))?;
    Ok(Json(json!(tokio::task::spawn_blocking(move || providers::models(p)).await.unwrap_or_default())))
}

/// A Bot's Claude Code calls its API-key provider through here. botd adds the key,
/// so it never reaches the Bot. Only Bots (with their run token) may call it.
async fn llm(
    State(app): State<AppState>,
    axum::Extension(caller): axum::Extension<Caller>,
    Path((bot, rest)): Path<(String, String)>,
    req: Request,
) -> Response {
    if caller != Caller::Bot {
        return ApiError(StatusCode::FORBIDDEN, "Only Bots use this".into()).into_response();
    }
    let Some(bot) = app.db.bot(&bot) else { return not_found("Bot").into_response() };
    // The provider the running job started on (a switch applies from the next job), else the Bot's own setting.
    let Some(p) = app.call_provider(&bot) else { return not_found("AI provider").into_response() };
    // SEATS: a seat run on a team member's own Bot calls the AI with that person's own key, or not at all. Any other call is as before.
    let key = if req.extensions().get::<features::seat_gate::SeatRun>().is_some() {
        match features::seats::key_for_run(&app, &bot.id, p) {
            features::seats::KeyRule::NotOwn => None,
            features::seats::KeyRule::Key(k) => Some(k),
            features::seats::KeyRule::Missing => {
                let m = serde_json::json!({ "type": "error", "error": { "type": "api_error", "message": "This team member has no AI key yet. Ask the owner to add one." } });
                return (StatusCode::PAYMENT_REQUIRED, Json(m)).into_response();
            }
        }
    } else {
        None
    };
    let (parts, body) = req.into_parts();
    let Ok(body) = axum::body::to_bytes(body, 64 * 1024 * 1024).await else { return bad("Request too large").into_response() };
    providers::forward(p, key, parts.method, &rest, parts.uri.query(), &parts.headers, body).await
}

/// Cheap "am I still signed in?" for the page: 204 for a signed-in caller (the auth layer answers 401 otherwise). Builds nothing. Who may call: the owner (browser). A Bot's token also gets 204, which tells it nothing (tests/e2e/signedout.js).
async fn session_check() -> StatusCode {
    StatusCode::NO_CONTENT
}

async fn list_bots(State(app): State<AppState>) -> Json<Value> {
    Json(app.db.bots().iter().map(|b| app.bot_view(b)).collect())
}

fn need_bot(app: &App, id: &str) -> Res<db::Bot> {
    app.db.bot(id).ok_or_else(|| not_found("Bot"))
}

fn bot_patch(v: &Value) -> Res<BotPatch> {
    let mut p = BotPatch::default();
    if let Some(n) = v["name"].as_str().map(str::trim).filter(|n| !n.is_empty()) {
        p.name = Some(n.chars().take(60).collect());
    }
    // Checked by create_bot and update_bot (an edit that keeps a Bot's old colour is never refused for it).
    if let Some(c) = v["color"].as_str() {
        p.color = Some(c.trim().to_ascii_lowercase());
    }
    // An unknown shape or temper is ignored (the field is left as it was), never an error.
    if let Some(s) = v["shape"].as_str().filter(|s| shape_ok(s)) {
        p.shape = Some(s.into());
    }
    match &v["temper"] {
        Value::Null if v.get("temper").is_some() => p.temper = Some(None), // null clears it
        Value::String(t) if TEMPERS.contains(&t.as_str()) => p.temper = Some(Some(t.clone())),
        _ => {}
    }
    if let Some(h) = v["hidden"].as_bool() {
        p.hidden = Some(h);
    }
    match &v["model"] {
        Value::Null if v.get("model").is_some() => p.model = Some(None),
        Value::String(m) => p.model = Some(Some(m.trim().to_string()).filter(|m| !m.is_empty())),
        _ => {}
    }
    // Effort words like "high" or "xhigh". Null = the harness default.
    match &v["effort"] {
        Value::Null if v.get("effort").is_some() => p.effort = Some(None),
        Value::String(e) if e.is_empty() => p.effort = Some(None),
        Value::String(e) if e.len() <= 20 && e.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => {
            p.effort = Some(Some(e.clone()))
        }
        Value::String(_) => return Err(bad("Invalid effort")),
        _ => {}
    }
    // The AI provider decides the harness. Takes the place of "harness" if both are sent.
    if let Some(id) = v.get("provider") {
        let prov = id.as_str().and_then(providers::get).ok_or_else(|| bad("Unknown AI provider"))?;
        if !adapters::usable(&prov.harness) {
            return Err(bad(format!("{} can't ask before risky actions while approvals are on.", prov.label)));
        }
        p.provider = Some(Some(prov.id.clone()));
        p.harness = Some(prov.harness.clone());
        return Ok(p);
    }
    if let Some(h) = v.get("harness") {
        let h = h.as_str().filter(|h| adapters::usable(h));
        let h = h.ok_or_else(|| bad("This harness can't ask before risky actions. Use Claude Code (claude)."))?;
        p.harness = Some(h.into());
        p.provider = Some(None); // the server default for that harness
    }
    Ok(p)
}

/// A swatch, or any colour that is not amber (amber means "needs you") and not too dark or too light.
fn check_color(c: Option<&str>) -> Res<()> {
    match c {
        Some(c) if !features::looks::color_ok(c) => Err(bad("Pick another colour: amber and orange are kept for \"needs you\", and very dark or very light colours hide the face.")),
        _ => Ok(()),
    }
}

async fn create_bot(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Json(v): Json<Value>) -> Res<(StatusCode, Json<Value>)> {
    features::user_only(caller)?; // a Bot makes Bots only through its approval card
    let p = bot_patch(&v)?;
    check_color(p.color.as_deref())?;
    let name = p.name.ok_or_else(|| bad("Name is required"))?;
    let harness = p.harness.unwrap_or_else(|| app.cfg.default_harness.clone());
    let provider = p.provider.flatten().or_else(|| providers::of(None, &harness).map(|x| x.id.clone()));
    let bot = app.db.create_bot_on(
        &name,
        p.color.as_deref().unwrap_or(pick(&features::looks::BLOCKS_COLORS)),
        shape_or_pick(p.shape.as_deref()),
        &harness,
        provider.as_deref(),
        p.model.flatten().as_deref(),
        false,
    );
    let bot = match p.temper.flatten() {
        Some(t) => {
            app.db.update_bot(&bot.id, BotPatch { temper: Some(Some(t)), ..Default::default() });
            need_bot(&app, &bot.id)?
        }
        None => bot,
    };
    app.init_bot_files(&bot);
    features::bot_created(&app, &bot);
    if v["intro"] == json!(true) {
        features::newbot::post_intro(&app, &bot); // the New Bot window: the Bot says hello and asks what it is for
    }
    app.push_bot(&bot.id);
    Ok((StatusCode::CREATED, Json(app.bot_view(&bot))))
}

async fn update_bot(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Res {
    let bot = need_bot(&app, &id)?;
    if caller != Caller::User
        && v.as_object().is_some_and(|o| ["provider", "harness", "model", "effort"].iter().any(|k| o.contains_key(*k)))
    {
        features::user_only(caller)?;
    }
    let mut p = bot_patch(&v)?;
    if caller != Caller::User && p.hidden.is_some() {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only you can hide or show a Bot".into()));
    }
    if let Some(raw_mode) = v.get("permissionOverride").or_else(|| v.get("permissionMode")) {
        features::user_only(caller)?;
        let val = match raw_mode {
            Value::Null => "",
            Value::String(s) => s.trim(),
            _ => return Err(bad("Pick Default, Guarded, Balanced, or Full Auto.")),
        };
        if val.is_empty() || val.eq_ignore_ascii_case("default") {
            features::settings::set(&app, &format!("permission_mode_{id}"), "");
        } else if let Some(m) = features::settings::PermissionMode::parse(val) {
            features::settings::set(&app, &format!("permission_mode_{id}"), m.as_str());
        } else {
            return Err(bad("Pick Default, Guarded, Balanced, or Full Auto."));
        }
        app.send(json!({ "type": "settings" }));
    }
    // Only a new colour is checked: a Bot saved with an older colour (orange, amber) can still be renamed or edited.
    if p.color.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&bot.color)) {
        p.color = None;
    }
    check_color(p.color.as_deref())?;
    if p.hidden == Some(true) && bot.primary {
        return Err(bad("Choose another main Bot first. The main Bot can't be hidden."));
    }
    let old_provider = providers::of(bot.provider.as_deref(), &bot.harness).map(|x| x.id.clone());
    let new_provider = p.provider.as_ref().map(|np| providers::of(np.as_deref(), p.harness.as_deref().unwrap_or(&bot.harness)).map(|x| x.id.clone()));
    let switched = p.harness.as_ref().is_some_and(|h| *h != bot.harness) || new_provider.as_ref().is_some_and(|np| *np != old_provider);
    if switched {
        // Sessions don't carry across harnesses or providers (each keeps its own
        // conversation format). Memory files do. Models differ too, so reset them.
        p.session_id = Some(None);
        p.model = Some(None);
        p.effort = Some(None);
    }
    let target_harness: String = p
        .provider
        .as_ref()
        .and_then(|np| providers::of(np.as_deref(), p.harness.as_deref().unwrap_or(&bot.harness)))
        .map(|x| x.harness.clone())
        .unwrap_or_else(|| p.harness.as_deref().unwrap_or(&bot.harness).to_string());
    if !adapters::supports_effort(&target_harness) {
        p.effort = Some(None);
    }
    // Who changes the AI a Bot spends on is written down (a run in progress keeps the provider it started on in its usage record).
    if let Some(Some(np)) = &new_provider {
        if Some(np) != old_provider.as_ref() {
            let from = old_provider.as_deref().unwrap_or("none");
            let note = if caller == Caller::User {
                format!("{} was switched from {from} to {np} (by you).", bot.name)
            } else {
                format!("{} was switched from {from} to {np} (by a Bot).", bot.name)
            };
            features::activity::log(&app, Some(&id), "control", &note, None, None);
            // A job in progress keeps the provider it started on: say so once, so nobody believes the new one is paying already.
            if let Some(running) = app.run_provider(&id).filter(|r| r != np) {
                features::activity::log(&app, Some(&id), "control", &format!("The job in progress finishes on {running}."), None, None);
            }
        }
    }
    app.db.update_bot(&id, p);
    if switched {
        let solo_room = format!("solo_{id}");
        let at = db::now();
        let cleared = app.db.with(|c| {
            c.execute(
                "UPDATE room_pieces SET state = 'done', ev_state = 'done', finished_at = COALESCE(finished_at, ?), stop_reason = NULL, resumes_at = NULL, updated_at = ? WHERE room_id = ? AND owner_bot = ? AND state = 'stopped' AND stop_reason IN ('limit', 'error')",
                rusqlite::params![at, at, solo_room, id],
            )
            .unwrap_or(0)
        });
        if cleared > 0 {
            features::jobs::reconcile(&app, &solo_room);
            app.send(json!({ "type": "room", "roomId": solo_room }));
        }
    }
    app.push_bot(&id);
    Ok(Json(app.bot_view(&need_bot(&app, &id)?)))
}

/// The owner makes this Bot their main Bot, at any time. The old one stays a Bot; every "Talk to" and the lead-Bot rules follow the new one.
async fn make_main_bot(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    if caller != Caller::User {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only you can choose your main Bot".into()));
    }
    let bot = need_bot(&app, &id)?;
    if bot.hidden {
        return Err(bad("Show this Bot first. A hidden Bot can't be your main Bot."));
    }
    // The morning briefing is the main Bot's job: its routine moves with the flag, so somebody always writes it.
    let old_main = app.db.bots().into_iter().find(|b| b.primary).map(|b| b.id);
    for changed in app.db.set_primary(&id) {
        app.push_bot(&changed);
    }
    if let Some(old) = old_main.filter(|o| *o != id) {
        let moved = app.db.with(|c| c.execute("UPDATE routines SET bot_id = ? WHERE bot_id = ? AND name = 'Morning briefing'", rusqlite::params![id, old]).unwrap_or(0));
        if moved > 0 {
            app.send(json!({ "type": "routines" }));
        }
    }
    Ok(Json(app.bot_view(&need_bot(&app, &id)?)))
}

/// What a deleted Bot leaves behind, tidied: its memory folder, its place in group chats, Huddles and
/// Sprints, and its open cards on Today. Costs and Library files stay (the Library shows "Deleted Bot").
fn erase_bot_traces(app: &App, id: &str) {
    let _ = std::fs::remove_dir_all(app.bot_dir(id));
    app.db.with(|c| {
        for (table, members, key, kids) in [
            ("group_chats", "group_members", "group_id", &["group_messages", "group_turns", "group_runs", "group_bursts"][..]),
            ("huddles", "huddle_members", "huddle_id", &["huddle_decisions", "huddle_asks"][..]),
        ] {
            // Every chat or Huddle the Bot was in, and the ones it led.
            let was_in: Vec<String> = c
                .prepare(&format!("SELECT {key} FROM {members} WHERE bot_id = ?"))
                .and_then(|mut s| s.query_map([id], |r| r.get(0)).map(|m| m.flatten().collect()))
                .unwrap_or_default();
            c.execute(&format!("DELETE FROM {members} WHERE bot_id = ?"), [id]).ok();
            for g in was_in {
                let left: i64 = c.query_row(&format!("SELECT COUNT(*) FROM {members} WHERE {key} = ?"), [&g], |r| r.get(0)).unwrap_or(0);
                if left >= 2 {
                    // Still two Bots or more: if the lead was the deleted Bot, it moves to one that is left.
                    let new_lead: Option<String> = c.query_row(&format!("SELECT bot_id FROM {members} WHERE {key} = ? ORDER BY rowid LIMIT 1"), [&g], |r| r.get(0)).ok();
                    if let Some(o) = new_lead {
                        c.execute(&format!("UPDATE {table} SET lead_bot = ?1 WHERE id = ?2 AND lead_bot = ?3"), rusqlite::params![o, g, id]).ok();
                    }
                } else {
                    // Fewer than two Bots would be left: the chat or Huddle cannot go on, so it goes.
                    if table == "huddles" {
                        c.execute("DELETE FROM huddle_answers WHERE ask_id IN (SELECT id FROM huddle_asks WHERE huddle_id = ?1)", [&g]).ok();
                        c.execute("DELETE FROM huddle_asks_bots WHERE ask_id IN (SELECT id FROM huddle_asks WHERE huddle_id = ?1)", [&g]).ok();
                        c.execute("DELETE FROM huddle_runs WHERE ask_id IN (SELECT id FROM huddle_asks WHERE huddle_id = ?1)", [&g]).ok();
                    }
                    for t in kids { c.execute(&format!("DELETE FROM {t} WHERE {key} = ?"), [&g]).ok(); }
                    c.execute(&format!("DELETE FROM {members} WHERE {key} = ?"), [&g]).ok();
                    c.execute(&format!("DELETE FROM {table} WHERE id = ?"), [&g]).ok();
                }
            }
        }
        // Closed Sprints led by this Bot, and Sprint pieces it owned, go to the Sprint's lead only if that lead is still here.
        // A Sprint piece the Bot owned goes to the Sprint's lead.
        c.execute("UPDATE room_pieces SET owner_bot = (SELECT lead_bot FROM rooms WHERE rooms.id = room_pieces.room_id) WHERE owner_bot = ?", [id]).ok();
        c.execute("UPDATE rooms SET status = 'done', updated_at = ?1 WHERE lead_bot = ?2 AND kind = 'solo'", rusqlite::params![db::now(), id]).ok();
        c.execute("DELETE FROM room_members WHERE bot_id = ?", [id]).ok();
        c.execute("UPDATE waiting SET status = 'done', closed_at = ?, outcome = 'bot deleted' WHERE bot_id = ? AND status IN ('open', 'parked')", rusqlite::params![db::now(), id]).ok();
    });
    app.send(json!({ "type": "waiting" }));
    app.send(json!({ "type": "resync" }));
}

async fn delete_bot(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    features::user_only(caller)?;
    let bot = need_bot(&app, &id)?;
    if bot.primary {
        return Err(bad("The primary Bot can't be deleted"));
    }
    // A Sprint that is still open and led by this Bot would be left without a lead.
    // (Every Bot also leads its own hidden list of direct jobs, kind 'solo': that one never blocks, and it closes with the Bot.)
    let leads: Option<String> = app.db.with(|c| c.query_row("SELECT name FROM rooms WHERE lead_bot = ? AND status != 'done' AND kind != 'solo' LIMIT 1", [&id], |r| r.get(0)).ok());
    if let Some(sprint) = leads {
        return Err(bad(format!("{} leads the sprint {sprint}, which is still open. Close that sprint first.", bot.name)));
    }
    app.stop(&id);
    app.controls.remove(&id);
    if let Some(screens) = &app.screens {
        screens.remove(&id).await;
    }
    // A copy stays for 30 days so Delete can be undone (its memory cards stay too; they go when the copy goes).
    features::bot_life::stash(&app, &bot);
    app.db.delete_bot(&id);
    erase_bot_traces(&app, &id);
    app.send(json!({ "type": "botDeleted", "botId": id }));
    Ok(Json(json!({ "ok": true })))
}

/// Clear a Bot's chat: the messages go, the Bot starts a fresh session. Its memory, its routines,
/// Library files and Costs are not touched.
async fn clear_chat(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    features::user_only(caller)?;
    let bot = need_bot(&app, &id)?;
    // A run that is still ending could write its reply and old session back: ask the owner to stop it first.
    if app.bot_view(&bot)["working"].as_bool().unwrap_or(false) {
        return Err(bad(format!("{} is working. Stop it first, then clear the chat.", bot.name)));
    }
    app.db.clear_messages(&id);
    app.db.update_bot(&id, BotPatch { session_id: Some(None), unread: Some(false), ..Default::default() });
    app.push_bot(&id);
    app.send(json!({ "type": "chatCleared", "botId": id }));
    Ok(Json(json!({ "ok": true })))
}

async fn mark_read(State(app): State<AppState>, Path(id): Path<String>) -> Res {
    need_bot(&app, &id)?;
    app.db.update_bot(&id, BotPatch { unread: Some(false), ..Default::default() });
    app.push_bot(&id);
    Ok(Json(json!({ "ok": true })))
}

/// An emoji on a message. You react as "you"; a Bot reacts as itself and names itself in `from`.
/// `on` true adds, false removes; left out, it flips what is there now.
async fn react_message(
    State(app): State<AppState>,
    axum::Extension(caller): axum::Extension<Caller>,
    Path(id): Path<i64>,
    Json(v): Json<Value>,
) -> Res {
    let emoji = v["emoji"].as_str().map(str::trim).unwrap_or("");
    // One emoji (it may be several joined characters, like a heart or a flag), never words.
    if emoji.is_empty() || emoji.chars().count() > 8 || emoji.is_ascii() || emoji.chars().any(|c| c.is_alphanumeric() || c.is_whitespace()) {
        return Err(bad("Pick an emoji"));
    }
    let who = if caller == Caller::Bot {
        app.db.bot(v["from"].as_str().unwrap_or("")).ok_or_else(|| bad("Unknown Bot (from)"))?.id
    } else {
        "you".to_string()
    };
    let m = app.db.message(id).ok_or_else(|| not_found("Message"))?;
    let on = v["on"].as_bool().unwrap_or_else(|| !app.db.has_reaction(id, emoji, &who));
    if !app.react(id, emoji, &who, on) {
        return Err(bad("That message already has plenty of emoji"));
    }
    Ok(Json(json!({ "ok": true, "botId": m.bot_id, "messageId": id, "reactions": app.db.message(m.id).map(|m| m.reactions).unwrap_or_default() })))
}

async fn stop_bot(State(app): State<AppState>, Path(id): Path<String>) -> Res {
    need_bot(&app, &id)?;
    app.stop(&id);
    Ok(Json(json!({ "ok": true })))
}

// Messages

async fn list_messages(State(app): State<AppState>, Path(id): Path<String>) -> Res {
    need_bot(&app, &id)?;
    Ok(Json(json!(app.db.messages(&id, 200))))
}

/// Owner only: runs a plain request again (a Board verdict, a comment, a Doc change, a file) after it failed or was cut off.
/// The Bot gets the stored original, with its commands and numbers, and the chat shows nothing new that the owner must type.
async fn message_again(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path((id, mid)): Path<(String, i64)>) -> Res {
    features::user_only(caller)?;
    need_bot(&app, &id)?;
    let m = app.db.message(mid).filter(|m| m.bot_id == id && m.role == "user" && m.for_bot.is_some() && m.kind.as_deref() != Some("info")).ok_or_else(|| not_found("Request"))?;
    // One tap, one run: only a finished request goes back in the queue, and two taps at once change it once.
    if !app.db.requeue_if_done(mid) {
        return Err(ApiError(StatusCode::CONFLICT, "That request is still being worked on.".into()));
    }
    let _ = m;
    if let Some(m) = app.db.message(mid) {
        app.enqueue(m);
    }
    Ok(Json(json!({ "ok": true })))
}

async fn send_message(
    State(app): State<AppState>,
    axum::Extension(caller): axum::Extension<Caller>,
    Path(id): Path<String>,
    Json(v): Json<Value>,
) -> Res<(StatusCode, Json<Value>)> {
    need_bot(&app, &id)?;
    let text = v["text"].as_str().unwrap_or("");
    let answer = v["answer"]["messageId"].as_i64().map(|mid| (mid, v["answer"]["option"].as_u64()));
    if answer.is_none() && caller == Caller::User {
        // The user is chatting in the web app: this Bot's replies stay here.
        app.slack_routes.lock().unwrap().remove(&id);
    }
    // A button in the app can send a plain line for the chat and the Bot's own version of the request.
    let for_bot = v["forBot"].as_str().map(str::trim).filter(|t| !t.is_empty() && answer.is_none() && caller == Caller::User);
    let sent = match for_bot {
        Some(fb) => app.user_message_plain(&id, text, fb, v["kind"].as_str().filter(|k| matches!(*k, "review" | "change"))),
        None => app.user_message_typed(&id, text, answer, caller == Caller::User, caller == Caller::User),
    };
    let msg = sent.map_err(|(code, e)| {
        ApiError(StatusCode::from_u16(code).unwrap_or(StatusCode::BAD_REQUEST), e)
    })?;
    Ok((StatusCode::ACCEPTED, Json(json!(msg))))
}

// Bot to Bot: `botctl ask`. Waits for the reply and returns it as plain text.

async fn ask(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let from = features::from_bot(&app, &v)?;
    let to_key = v["to"].as_str().map(str::trim).unwrap_or("");
    let bots = app.db.bots();
    let to = bots
        .iter()
        .find(|b| b.id == to_key)
        .or_else(|| bots.iter().find(|b| b.name.eq_ignore_ascii_case(to_key)))
        .ok_or_else(|| bad(format!("No Bot named \"{to_key}\". Run `botctl bots` to list them.")))?;
    if to.id == from.id {
        return Err(bad("You can't ask yourself"));
    }
    let text = v["text"].as_str().map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| bad("Message is required"))?;
    let on_call = features::voice_v2::is_call_live(&from.id);
    let wait = if on_call { Duration::ZERO } else { Duration::from_secs(9 * 60) };
    Ok(match app.ask(&from, to, text, wait).await {
        Some(reply) => reply,
        None if on_call => format!(
            "{} is working on it in the background and will send their reply as a new message when ready. You are on a live voice call — reply to the user now and do not wait or poll.",
            to.name
        ),
        None => format!("{} is still working on it. Their reply will arrive later as a new message.", to.name),
    })
}

// Approvals: the harness's pre-tool hook (`botctl review`) asks here before each tool call.

async fn review_call(State(app): State<AppState>, Json(v): Json<Value>) -> Res {
    let bot = v["from"].as_str().and_then(|id| app.db.bot(id)).ok_or_else(|| bad("Unknown Bot (BOT_ID)"))?;
    let tool = v["tool"].as_str().unwrap_or("");
    // "laptop" is reserved for the laptop gate (features/laptop.rs), which asks the rules itself.
    if tool == "laptop" {
        return Ok(Json(json!({ "decision": "deny", "reason": "Not allowed." })));
    }
    // The user has (or just had) control of this Bot's screen: hold screen commands.
    if control::drives_screen(tool, &v["input"])
        && let Some(why) = screen_gate(&app, &bot, &v["input"]).await {
            return Ok(Json(json!({ "decision": "deny", "reason": why })));
        }
    // Apps inherited from a ChatGPT or Claude plan while the Bot's switch is off: not done.
    if let Some(d) = features::inherit::off_gate(&app, &bot, tool) {
        return Ok(Json(d));
    }
    // Connected accounts: the access level the user set for this Bot comes first.
    if let Some(d) = plugins_gate(&app, &bot, tool) {
        return Ok(Json(d));
    }
    let full_auto = features::settings::bot_permission_mode(&app, &bot.id) == features::settings::PermissionMode::FullAuto;
    // Apps the user added by address: a change asks in Guarded/Balanced, bypassed in Full Auto (explicit Block rules still run in rules::decide).
    if !full_auto
        && let Some(d) = custom_change_gate(&app, &bot, tool, &v["input"]).await
    {
        return Ok(Json(d));
    }
    // Paid generations (built-in media tools): ask in Guarded/Balanced, bypass card in Full Auto (daily cap still enforced).
    if let Some(d) = builtin::paid_gate_mode(&app, &bot, tool, &v["input"], full_auto).await {
        return Ok(Json(d));
    }
    let d = features::rules::decide(&app, &bot, tool, &v["input"], &v["facts"]).await;
    // The forwarder lets an approved (or rule-allowed) change through once.
    if tool.starts_with("mcp__") && d["decision"] == "allow" {
        app.mcp_grants.lock().unwrap().insert((bot.id.clone(), plugins::grant_key_from_full(tool)), std::time::Instant::now());
    }
    Ok(Json(d))
}

/// Holds a screen command while the user has control, and turns away the first one after
/// they give it back unless it only looks. None means go ahead.
async fn screen_gate(app: &App, bot: &db::Bot, input: &Value) -> Option<String> {
    if app.controls.held(&bot.id) {
        // A quick look by the user often ends in seconds: wait briefly, then let the Bot
        // get on with work that doesn't need the screen.
        if !app.controls.wait(&bot.id, Duration::from_secs(30)).await {
            app.set_status(&bot.id, "You have control of the screen");
            return Some(control::IN_CONTROL.into());
        }
    }
    if app.controls.take_changed(&bot.id) && !control::only_looks(input) {
        return Some(control::LOOK_FIRST.into());
    }
    // Sign-ins another Bot (or the user) made since this browser last looked.
    if input["command"].as_str().is_some_and(|c| c.contains("agent-browser")) {
        app.pull_logins(&bot.id).await;
    }
    None
}

// `botctl wait-screen`: waits until the user gives the Bot's screen back.

async fn wait_screen(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = v["from"].as_str().and_then(|id| app.db.bot(id)).ok_or_else(|| bad("Unknown Bot (BOT_ID)"))?;
    if !app.controls.held(&bot.id) {
        return Ok("You have your screen. Take a fresh snapshot before you act.".into());
    }
    app.set_status(&bot.id, "Waiting for you to give the screen back");
    // Under the 10 minute max most harnesses allow a command.
    Ok(if app.controls.wait(&bot.id, Duration::from_secs(9 * 60)).await {
        app.set_status(&bot.id, "Working");
        "The user gave your screen back. Take a fresh snapshot before you act; if you were filling in a form, check it and redo that step.".into()
    } else {
        "The user still has control of your screen. Stop here and tell them in one line that you'll continue when they give it back.".into()
    })
}

// Logins: the private form card and 1Password. See vault.rs.

async fn login_form(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = features::from_bot(&app, &v)?;
    let name = vault::user_slug(v["name"].as_str().unwrap_or(""));
    let url = v["url"].as_str().map(str::trim).unwrap_or("");
    if name.is_empty() {
        return Err(bad("Give the login a short name, like \"linkedin\""));
    }
    if !vault::valid_url(url) {
        return Err(bad("The login page must be an https:// address"));
    }
    let wait = Duration::from_secs(9 * 60);
    Ok(match app.login_form(&bot, &name, url, wait).await.as_deref() {
        Some("saved") => format!("Saved. Sign in with: agent-browser auth login {name}"),
        Some(_) => "The user cancelled. Ask them what to do instead.".into(),
        None => "The user hasn't filled in the form yet. Stop here and tell them in one line. When they save it, you'll get a message.".into(),
    })
}

async fn submit_login_form(
    State(app): State<AppState>,
    axum::Extension(caller): axum::Extension<Caller>,
    Path((id, mid)): Path<(String, i64)>,
    Json(v): Json<Value>,
) -> Res {
    if caller != Caller::User {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only the user can fill in a login form".into()));
    }
    let m = app.db.message(mid).filter(|m| m.bot_id == id).ok_or_else(|| not_found("Form"))?;
    let mut q = m.question.filter(|q| q["loginForm"].is_object()).ok_or_else(|| not_found("Form"))?;
    if q["picked"].is_number() {
        return Err(ApiError(StatusCode::CONFLICT, "This form was already used".into()));
    }
    let (name, url) = (q["loginForm"]["name"].as_str().unwrap_or("").to_string(), q["loginForm"]["url"].as_str().unwrap_or("").to_string());
    let cancel = v["cancel"].as_bool() == Some(true);
    if !cancel {
        let user = v["username"].as_str().map(str::trim).unwrap_or("");
        let pass = v["password"].as_str().unwrap_or("");
        vault::save(&name, &url, user, pass).await.map_err(bad)?;
    }
    q["picked"] = json!(if cancel { 1 } else { 0 });
    app.db.set_question(mid, &q);
    if let Some(m) = app.db.message(mid) {
        app.push_message(&m);
        features::card_answered(&app, &m, if cancel { "Cancel" } else { "Save" });
    }
    let note = if cancel { "Cancelled the login form.".to_string() } else { format!("Saved the login \"{name}\" for {}.", vault::host(&url)) };
    match app.take_login_form(mid) {
        Some(tx) => {
            let msg = app.db.add_message(&id, "user", &note, None, false, Some("done"));
            app.push_message(&msg);
            let _ = tx.send(if cancel { "cancelled" } else { "saved" }.into());
        }
        // The Bot stopped waiting: the note reaches it as a new message.
        None => {
            let for_bot = if cancel { note.clone() } else { format!("{note} Sign in with: agent-browser auth login {name}") };
            let msg = app.db.add_message_plain(&id, "card", "Your answer reached the Bot", &for_bot, None, Some("queued"));
            app.push_message(&msg);
            app.enqueue(msg);
        }
    }
    Ok(Json(json!({ "ok": true })))
}

async fn login_1password(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = features::from_bot(&app, &v)?;
    let item = v["item"].as_str().unwrap_or("");
    let (name, url) = vault::from_1password(item).await.map_err(bad)?;
    println!("Vault: {} loaded the 1Password login \"{name}\" ({})", bot.name, vault::host(&url));
    Ok(format!("Ready. Sign in with: agent-browser auth login {name} (site: {})", vault::host(&url)))
}

// Screens: the live view of a Bot's screen. Opening it starts the screen.

#[derive(serde::Deserialize, Default)]
struct ScreenQuery {
    orientation: Option<String>,
    reorient: Option<String>,
}

/// `GET /api/bots/{id}/screen`: the live screen of a Bot (owner; a Bot token may call it too, as before). Pro only (402 on Free).
async fn screen_info(State(app): State<AppState>, Path(id): Path<String>, axum::extract::Query(q): axum::extract::Query<ScreenQuery>) -> Res {
    features::membership::require(&app, "screen")?;
    let bot = need_bot(&app, &id)?;
    let off = || ApiError(StatusCode::NOT_FOUND, "Screens are off on this server. Install Xvfb, openbox, and voxl.".into());
    let screens = app.screens.as_ref().filter(|_| screen::on_path("voxl")).ok_or_else(off)?;
    let force_reorient = matches!(q.reorient.as_deref(), Some("1") | Some("true"));
    let info = screens
        .ensure_oriented(&id, &bot.name, q.orientation.as_deref(), force_reorient, |b| app.is_running(b))
        .await
        .map_err(|e| match e {
            screen::ScreenErr::AllBusy => ApiError(StatusCode::SERVICE_UNAVAILABLE, "All screens are in use. Try again when a Bot finishes.".into()),
            screen::ScreenErr::StartFailed(_) => ApiError(StatusCode::SERVICE_UNAVAILABLE, "The virtual screen couldn't start. Try again in a moment.".into()),
        })?;
    app.controls.renew(&id); // the web app is still watching
    // The proxy in front serves /screen/<port>/ from that local voxl port.
    Ok(Json(json!({
        "url": format!("/screen/{}/?token={}", info.port, info.token),
        "control": app.controls.held(&id),
        "orientation": info.orientation,
        "size": info.size,
    })))
}

/// `POST /api/bots/{id}/screen/orientation`: switches a Bot's virtual display between portrait (`720x1280`) and landscape (`1280x800`).
async fn screen_orientation(
    State(app): State<AppState>,
    axum::Extension(caller): axum::Extension<Caller>,
    Path(id): Path<String>,
    Json(v): Json<Value>,
) -> Res {
    if caller != Caller::User {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only the user can switch screen orientation".into()));
    }
    features::membership::require(&app, "screen")?;
    let bot = need_bot(&app, &id)?;
    let orient = match v["orientation"].as_str().map(str::trim) {
        Some("portrait") => "portrait",
        Some("landscape") => "landscape",
        _ => return Err(bad("Orientation must be \"portrait\" or \"landscape\".")),
    };
    let off = || ApiError(StatusCode::NOT_FOUND, "Screens are off on this server. Install Xvfb, openbox, and voxl.".into());
    let screens = app.screens.as_ref().filter(|_| screen::on_path("voxl")).ok_or_else(off)?;
    let info = screens
        .ensure_oriented(&id, &bot.name, Some(orient), true, |b| app.is_running(b))
        .await
        .map_err(|e| match e {
            screen::ScreenErr::AllBusy => ApiError(StatusCode::SERVICE_UNAVAILABLE, "All screens are in use. Try again when a Bot finishes.".into()),
            screen::ScreenErr::StartFailed(_) => ApiError(StatusCode::SERVICE_UNAVAILABLE, "The virtual screen couldn't start. Try again in a moment.".into()),
        })?;
    app.controls.renew(&id);
    Ok(Json(json!({
        "url": format!("/screen/{}/?token={}", info.port, info.token),
        "control": app.controls.held(&id),
        "orientation": info.orientation,
        "size": info.size,
    })))
}

/// `POST /api/bots/{id}/screen/input`: sends mobile keyboard text or special keys directly to the Bot's virtual display while driving.
async fn screen_input_api(
    State(app): State<AppState>,
    axum::Extension(caller): axum::Extension<Caller>,
    Path(id): Path<String>,
    Json(v): Json<Value>,
) -> Res {
    if caller != Caller::User {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only the user can type on the screen".into()));
    }
    features::membership::require(&app, "screen")?;
    let _bot = need_bot(&app, &id)?;
    if !app.controls.held(&id) {
        return Err(bad("Take control of the screen first."));
    }
    let text = v["text"].as_str().map(|s| s.to_string()).filter(|s| !s.is_empty());
    let key = v["key"].as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    if text.is_none() && key.is_none() {
        return Err(bad("Send text or a key."));
    }
    if text.as_ref().is_some_and(|s| s.chars().count() > 500) {
        return Err(bad("Text must be 500 characters or fewer."));
    }
    if let Some(k) = &key
        && screen_input::normalize_key(k).is_none()
    {
        return Err(bad("Unsupported screen key."));
    }
    let screens = app.screens.as_ref().ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Screens are off on this server.".into()))?;
    let info = screens.current(&id).await.ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "The screen is not active.".into()))?;
    app.controls.renew(&id);
    let display = info.display;
    tokio::task::spawn_blocking(move || screen_input::send(&display, text.as_deref(), key.as_deref()))
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "Screen input task failed".into()))?
        .map_err(|e| ApiError(StatusCode::UNPROCESSABLE_ENTITY, e))?;
    Ok(Json(json!({ "ok": true })))
}

// Take control / give back control of a Bot's screen. Only the user can.
// Giving it back also answers a handoff card the Bot is waiting on with "Done".

async fn set_control(
    State(app): State<AppState>,
    axum::Extension(caller): axum::Extension<Caller>,
    Path(id): Path<String>,
    Json(v): Json<Value>,
) -> Res {
    if caller != Caller::User {
        return Err(ApiError(StatusCode::FORBIDDEN, "Only the user can take control of a screen".into()));
    }
    if v["take"].as_bool() == Some(true) {
        features::membership::require(&app, "screen")?; // taking the screen is Pro; giving it back is always allowed
    }
    let bot = need_bot(&app, &id)?;
    if app.screens.is_none() {
        return Err(ApiError(StatusCode::NOT_FOUND, "Screens are off on this server.".into()));
    }
    if v["take"].as_bool() == Some(true) {
        app.controls.take(&id);
        println!("Screen: the user took control of {}'s screen.", bot.name);
        features::activity::log(&app, Some(&id), "control", "You took control of the screen", None, None);
        app.pull_logins(&id).await; // the user sees every Bot's sign-ins
    } else if app.controls.give_back(&id) {
        println!("Screen: the user gave {}'s screen back.", bot.name);
        features::activity::log(&app, Some(&id), "control", "You gave the screen back", None, None);
        app.push_logins(&id).await; // a sign-in the user just did reaches every Bot
        if let Some(mid) = app.pending_handoff(&id) {
            let _ = app.user_message(&id, "Done", Some((mid, Some(0))), true);
        }
    }
    app.push_bot(&id);
    Ok(Json(app.bot_view(&need_bot(&app, &id)?)))
}

// A Bot hands its screen to the user: `botctl handoff`. Waits for "Done".

async fn handoff(State(app): State<AppState>, Json(v): Json<Value>) -> Result<String, ApiError> {
    let bot = features::from_bot(&app, &v)?;
    let text = v["text"].as_str().map(str::trim).filter(|t| !t.is_empty()).ok_or_else(|| bad("Say what you need"))?;
    let text: String = text.chars().take(300).collect();
    let wait = Duration::from_secs(9 * 60); // under the 10 minute max most harnesses allow a command
    Ok(match app.handoff(&bot, &text, wait).await {
        Some(answer) => format!("The user answered: {answer}"),
        None => "The user hasn't answered yet. Stop here and tell them in one line what you need. You'll get their answer as a new message.".into(),
    })
}

// Routines

async fn list_routines(State(app): State<AppState>, Path(id): Path<String>) -> Res {
    need_bot(&app, &id)?;
    Ok(Json(json!(features::visible_routines(&app, app.db.routines(Some(&id))))))
}

/// `POST /api/bots/{id}/routines`: the owner or a Bot. A schedule that runs by itself is Pro (402 on Free); "@never" is free.
async fn create_routine(State(app): State<AppState>, Path(id): Path<String>, Json(v): Json<Value>) -> Res<(StatusCode, Json<Value>)> {
    need_bot(&app, &id)?;
    let field = |k: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    let (Some(name), Some(cron_expr), Some(instruction)) = (field("name"), field("cron"), field("instruction")) else {
        return Err(bad("name, cron, and instruction are required"));
    };
    cron::parse(cron_expr).map_err(bad)?;
    if cron_expr != "@never" {
        features::membership::require(&app, "away")?; // a schedule that runs by itself is Pro (402 on Free)
    }
    Ok((StatusCode::CREATED, Json(json!(app.db.add_routine(&id, name, cron_expr, instruction)))))
}

/// The user may touch any routine; a Bot only its own (it names itself in `from`).
fn own_routine_only(app: &App, caller: Caller, id: &str, from: Option<&str>) -> Result<(), ApiError> {
    let r = app.db.routine(id).ok_or_else(|| not_found("Routine"))?;
    if caller == Caller::Bot && from != Some(r.bot_id.as_str()) {
        return Err(ApiError(StatusCode::FORBIDDEN, "A Bot can only change its own routines".into()));
    }
    Ok(())
}

async fn update_routine(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Res {
    own_routine_only(&app, caller, &id, v["from"].as_str())?;
    let cron_expr = v["cron"].as_str();
    if let Some(c) = cron_expr {
        cron::parse(c).map_err(bad)?;
    }
    // Turning a schedule on, or giving one, is Pro (402 on Free). Pausing, renaming and "@never" stay open.
    let r = app.db.routine(&id).ok_or_else(|| not_found("Routine"))?;
    let was_scheduled = r.enabled && r.cron != "@never";
    let will_be = v["enabled"].as_bool().unwrap_or(r.enabled) && cron_expr.unwrap_or(&r.cron) != "@never";
    if will_be && !was_scheduled {
        features::membership::require(&app, "away")?;
    }
    app.db.update_routine(&id, v["name"].as_str(), cron_expr, v["instruction"].as_str(), v["enabled"].as_bool());
    Ok(Json(json!(app.db.routine(&id))))
}

async fn delete_routine(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Res {
    own_routine_only(&app, caller, &id, q.get("from").map(String::as_str))?;
    app.db.delete_routine(&id);
    Ok(Json(json!({ "ok": true })))
}

// Plugins: the web app's Plugins page, the sign-in callback, and the forwarder Bots use.

fn user_only(caller: Caller) -> Result<(), ApiError> {
    if caller == Caller::User { Ok(()) } else { Err(ApiError(StatusCode::FORBIDDEN, "Only the user manages plugins".into())) }
}

async fn list_plugins(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>) -> Res {
    user_only(caller)?;
    Ok(Json(app.plugins.view()))
}

/// `POST /api/plugins`: the owner only. A custom app, a second email or calendar account, and a paid media app are Pro (402 on Free).
async fn add_plugin(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let p = app.plugins.add(&v).map_err(|e| match e.as_str() {
        plugins::PRO_MORE_MAIL => license::refusal("more_mail"),
        plugins::PRO_MEDIA => license::refusal("media"),
        _ if e.starts_with("Free includes one") => coded(StatusCode::BAD_REQUEST, "free_mail_limit", e),
        _ => bad(e),
    })?;
    // SEATS: a team member's own Bots start with no apps; a newly connected account does not reach them either.
    app.plugins.close_for_bots(&features::seats::own_bot_ids(&app), Some(&p.id)); // only the new app
    Ok(Json(json!({ "id": p.id, "plugins": app.plugins.view() })))
}

/// `GET /api/plugins/probe?url=...`: the name and sign-in kind of an address, for "Add another app".
async fn probe_plugin(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, uri: axum::http::Uri) -> Res {
    user_only(caller)?;
    let url = uri.query().unwrap_or("").split('&').filter_map(|kv| kv.split_once('=')).find(|(k, _)| *k == "url").map(|(_, v)| percent_decode(v)).unwrap_or_default();
    Ok(Json(app.plugins.probe(&url).await.map_err(bad)?))
}

/// `POST /api/plugins/{id}/approve-tools`: the owner accepts a changed tool list of an added app.
async fn approve_plugin_tools(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    user_only(caller)?;
    app.plugins.approve_tools(&id).map_err(bad)?;
    Ok(Json(app.plugins.view()))
}

async fn update_plugin(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    // "access": { "<Bot id>" | "*": "read" | "draft" | "change" }. A Bot left out can't use it.
    let Some(map) = v["access"].as_object() else { return Err(bad("access must be an object")) };
    let mut access = std::collections::BTreeMap::new();
    for (who, level) in map {
        if who != "*" && app.db.bot(who).is_none() {
            continue;
        }
        let l = level.as_str().and_then(plugins::Level::parse).ok_or_else(|| bad("Levels are none, read, draft or change"))?;
        access.insert(who.clone(), l);
    }
    app.plugins.set_access(&id, access).map_err(bad)?;
    Ok(Json(app.plugins.view()))
}

async fn remove_plugin(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    user_only(caller)?;
    features::mcp_stdio::remove_if_exists(&app, &id);
    app.plugins.remove(&id).map_err(bad)?;
    Ok(Json(app.plugins.view()))
}

async fn disconnect_plugin(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>) -> Res {
    user_only(caller)?;
    app.plugins.disconnect(&id).map_err(bad)?;
    Ok(Json(app.plugins.view()))
}

async fn plugin_key(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    if plugins::is_posthog(&id) {
        app.plugins.set_posthog(&id, v["key"].as_str().unwrap_or(""), v["project_id"].as_str().unwrap_or(""), v["host"].as_str().unwrap_or("")).map_err(bad)?;
        return Ok(Json(app.plugins.view()));
    }
    app.plugins.set_key(&id, v["key"].as_str().unwrap_or("")).map_err(bad)?;
    Ok(Json(app.plugins.view()))
}

/// `POST /api/plugins/interest {id}`: "Tell me when" on an app that is coming soon.
async fn plugin_interest(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    app.plugins.add_interest(v["id"].as_str().unwrap_or("")).map_err(bad)?;
    Ok(Json(app.plugins.view()))
}

async fn plugin_app(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(name): Path<String>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    if !["google", "slack", "hubspot", "microsoft"].contains(&name.as_str()) {
        return Err(bad("Unknown app"));
    }
    app.plugins.set_app(&name, v["clientId"].as_str().unwrap_or(""), v["clientSecret"].as_str().unwrap_or("")).map_err(bad)?;
    Ok(Json(app.plugins.view()))
}

/// The web app's own address, for the sign-in redirect. PUBLIC_URL wins; otherwise the
/// address the browser says it is on.
fn public_origin(v: &Value) -> Result<String, ApiError> {
    if let Some(u) = std::env::var("PUBLIC_URL").ok().map(|s| s.trim().trim_end_matches('/').to_string()).filter(|s| !s.is_empty()) {
        return Ok(u);
    }
    let o = v["origin"].as_str().unwrap_or("").trim_end_matches('/');
    let ok = (o.starts_with("https://") || o.starts_with("http://localhost") || o.starts_with("http://127.0.0.1")) && !o.contains(char::is_whitespace) && !o[8..].contains('/');
    if ok { Ok(o.to_string()) } else { Err(bad(format!("Open {} at its https address to sign in to apps", product::PRODUCT))) }
}

async fn connect_plugin(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, Path(id): Path<String>, Json(v): Json<Value>) -> Res {
    user_only(caller)?;
    let origin = public_origin(&v)?;
    let url = app.plugins.start_signin(&id, &origin).await.map_err(bad)?;
    Ok(Json(json!({ "url": url, "redirect": format!("{origin}/oauth/callback") })))
}

/// Where the sign-in page sends the browser back. Shows a short page and returns to the app.
async fn oauth_callback(State(app): State<AppState>, axum::Extension(caller): axum::Extension<Caller>, uri: axum::http::Uri) -> Response {
    let q: std::collections::HashMap<String, String> = uri
        .query()
        .unwrap_or("")
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .map(|(k, v)| (k.to_string(), percent_decode(v)))
        .collect();
    let result = if caller != Caller::User {
        Err("Only the user can finish a sign-in".to_string())
    } else if let Some(e) = q.get("error") {
        let _ = app.plugins.finish_signin(q.get("state").map(String::as_str).unwrap_or(""), "").await;
        Err(format!("The sign-in was cancelled ({})", e.chars().take(80).collect::<String>()))
    } else {
        app.plugins.finish_signin(q.get("state").map(String::as_str).unwrap_or(""), q.get("code").map(String::as_str).unwrap_or("")).await
    };
    let (title, text) = match &result {
        Ok(name) => ("Connected", format!("{name} is connected. Your Bots can use it now.")),
        Err(e) => ("Not connected", e.clone()),
    };
    if result.is_ok() {
        app.send(json!({ "type": "plugins" }));
    }
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let page = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>{title}</title>\
         <body style='font:16px system-ui;padding:40px;max-width:480px;margin:auto;background:#111;color:#eee'>\
         <h2>{title}</h2><p>{}</p><p><a style='color:#8ab4ff' href='/#accounts'>Back to {}</a></p>",
        esc(&text),
        product::PRODUCT
    );
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], page).into_response()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%' && i + 2 < b.len()).then(|| std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        match (b[i], hex) {
            (_, Some(x)) => {
                out.push(x);
                i += 2;
            }
            (b'+', _) => out.push(b' '),
            (c, _) => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
#[test]
fn decodes_query_values() {
    assert_eq!(percent_decode("4%2F0Ab_x+y"), "4/0Ab_x y");
    assert_eq!(percent_decode("100%"), "100%");
}

/// A connected tool, checked against the access level the user set for this Bot.
/// None = not a plugin tool, or a change within the Bot's level: the approval rules decide.
fn plugins_gate(app: &App, bot: &db::Bot, tool: &str) -> Option<Value> {
    let (id, name) = plugins::split_tool(tool)?;
    let plugin = app.plugins.get_for_tool(id)?;
    let need = plugins::needs_for(&plugin, name);
    let user = env("USER_NAME", "the user");
    match app.plugins.level(&bot.id, &plugin) {
        None => Some(json!({ "decision": "deny", "reason": format!("{user} hasn't given you {}. Tell them in one line what you wanted to do; they can switch it on in Settings > Connected accounts.", plugin.name) })),
        Some(l) if l < need => Some(json!({ "decision": "deny", "reason": format!(
            "{user} set your access to {} to {}, so \"{name}\" was not done. Don't try another way; tell them in one line what you wanted to do{}.",
            plugin.name, l.words(), if need == plugins::Level::Change && l == plugins::Level::Draft { " (you can make a draft instead)" } else { "" }) })),
        // Reading, and drafts within the Bot's level, need no OK.
        Some(_) if need < plugins::Level::Change => Some(json!({ "decision": "allow" })),
        // A mailbox connected without the permission to change mail: no card, nothing sent. The Bot is told plainly what to pass on.
        Some(_) if plugins::needs_mail_change_scope(name) && app.plugins.lacks_mail_change(&plugin) => Some(json!({ "decision": "deny", "reason": format!(
            "{} is connected, but without permission to change mail (archive, label, trash). Reading, drafts and sending still work. Don't try another way; tell {user} in one line to tap Reconnect on {} in Apps, so you may do this.",
            plugin.name, plugin.name) })),
        Some(_) => None,
    }
}

/// A change on an app the user added by address. Always a plain Approve / Deny card: no rule,
/// "stop asking" or batch OK can allow it. None = not such a tool: the approval rules decide.
async fn custom_change_gate(app: &App, bot: &db::Bot, tool: &str, input: &Value) -> Option<Value> {
    let (id, name) = plugins::split_tool(tool)?;
    let plugin = app.plugins.get_for_tool(id).filter(|p| p.custom)?;
    if plugins::needs_for(&plugin, name) < plugins::Level::Change {
        return None;
    }
    let what = format!("Use “{}” on {}", name.replace('_', " "), plugin.name);
    // The card's own title says it all, so the owner sees it without opening anything.
    let title = features::rules::app_change_title(&plugin.name, name, input);
    let extra = json!({ "rule": "Built-in: apps you added always ask", "kind": "connector_write", "target": tool, "title": title });
    let full = features::rules::sends_full(input, 2000);
    let detail = format!("{} is an app you added. It was not reviewed by {}.{}", plugin.name, product::PRODUCT, if full.is_empty() { String::new() } else { format!("\nWhat it is sent:\n{full}") });
    let rule = "Built-in: apps you added always ask";
    features::activity::log(app, Some(&bot.id), "approval_asked", &format!("Asked: {what}"), Some(rule), None);
    match app.approve(bot, &what, &detail, extra, Duration::from_secs(10 * 60)).await {
        Some(p) if p == "Approve" => {
            app.mcp_grants.lock().unwrap().insert((bot.id.clone(), plugins::grant_key_from_full(tool)), std::time::Instant::now());
            features::activity::log(app, Some(&bot.id), "approved", &format!("You approved: {what}"), Some(rule), None);
            Some(json!({ "decision": "allow", "reason": "Allowed by your OK." }))
        }
        answer => {
            let how = if answer.is_some() { "You denied" } else { "Expired, not done" };
            features::activity::log(app, Some(&bot.id), "denied", &format!("{how}: {what}"), None, None);
            Some(json!({ "decision": "deny", "reason": format!("The user didn't approve this, so it was not done. Don't try another way; tell them in one line what you wanted to do with {}.", plugin.name) }))
        }
    }
}

/// Bots' harnesses talk to their plugins through here: botd checks the Bot may use the
/// plugin, checks that any action that changes something was approved, adds the key,
/// and passes the answer (often a stream) straight back.
async fn mcp_forward(
    State(app): State<AppState>,
    axum::Extension(caller): axum::Extension<Caller>,
    Path((bot_id, plugin_id)): Path<(String, String)>,
    method: axum::http::Method,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let fail = |code: StatusCode, msg: String| (code, Json(json!({ "error": msg }))).into_response();
    if caller != Caller::Bot {
        return fail(StatusCode::FORBIDDEN, "Only Bots use this".into());
    }
    let Some(bot) = app.db.bot(&bot_id) else { return fail(StatusCode::NOT_FOUND, "Unknown Bot".into()) };
    let Some(plugin) = app.plugins.get(&plugin_id) else { return fail(StatusCode::NOT_FOUND, "Unknown plugin".into()) };
    if !app.plugins.may_use(&bot.id, &plugin) {
        return fail(StatusCode::FORBIDDEN, format!("{} isn't switched on for {}", plugin.name, bot.name));
    }
    if plugin.api_only() {
        return fail(StatusCode::NOT_FOUND, format!("{} has no tools. Use `botctl code analytics` to read it.", plugin.name));
    }
    // Approvals happen in the harness's hook. A Bot calling here some other way (e.g. curl)
    // can't skip them: an action that changes something needs a fresh approval.
    let level = app.plugins.level(&bot.id, &plugin);
    for tool in plugins::called_tools(&body) {
        let need = plugins::needs_for(&plugin, &tool);
        if level.is_none_or(|l| l < need) {
            return fail(StatusCode::FORBIDDEN, format!("\"{tool}\" is beyond the access the user gave this Bot"));
        }
    }
    // With approvals off there is no card to ask on, so an added app may only be read.
    if !adapters::review_on() && plugin.custom {
        for tool in plugins::called_tools(&body) {
            if plugins::needs_for(&plugin, &tool) >= plugins::Level::Change {
                return fail(StatusCode::FORBIDDEN, format!("\"{tool}\" would change something in {}, and approvals are switched off, so it was not sent", plugin.name));
            }
        }
    }
    // Paid built-in tools: always a fresh OK on these exact arguments, whether approvals are on or not.
    if builtin::is_builtin(&plugin) {
        for (tool, args) in builtin::paid_calls(&plugin.id, &body) {
            if !adapters::review_on() {
                return fail(StatusCode::FORBIDDEN, format!("\"{tool}\" costs money, and approvals are switched off, so it was not made"));
            }
            let key = (bot.id.clone(), plugins::grant_key(&plugin.id, &tool));
            let ok = app.paid_grants.lock().unwrap().remove(&key).is_some_and(|(t, h)| t.elapsed() < Duration::from_secs(120) && h == builtin::args_hash(&args));
            if !ok {
                println!("Plugins: held {} calling {} on {} without approval of these exact details.", bot.name, tool, plugin.name);
                return fail(StatusCode::FORBIDDEN, format!("\"{tool}\" needs the user's approval first, for exactly what is sent"));
            }
        }
    }
    if adapters::review_on() {
        for tool in plugins::called_tools(&body) {
            if plugins::needs_for(&plugin, &tool) < plugins::Level::Change {
                continue;
            }
            if builtin::is_builtin(&plugin) && builtin::is_paid(&plugin.id, &tool) {
                continue;
            }
            let key = (bot.id.clone(), plugins::grant_key(&plugin.id, &tool));
            let granted = app.mcp_grants.lock().unwrap().remove(&key).is_some_and(|t| t.elapsed() < Duration::from_secs(120));
            if !granted {
                println!("Plugins: held {} calling {} on {} without approval.", bot.name, tool, plugin.name);
                return fail(StatusCode::FORBIDDEN, format!("\"{tool}\" needs the user's approval first"));
            }
        }
    }
    // Built-in apps live inside botd: answer here, never forward.
    if builtin::is_builtin(&plugin) {
        if method != axum::http::Method::POST {
            return fail(StatusCode::METHOD_NOT_ALLOWED, "This app only answers POST".into());
        }
        if !app.plugins.connected(&plugin) {
            return fail(StatusCode::FORBIDDEN, format!("{} isn't connected yet", plugin.name));
        }
        return builtin::handle(&app, &bot, &plugin, &body).await;
    }
    // Local stdio MCP servers also run inside botd and enforce the same approval + tamper rules.
    if features::mcp_stdio::is_stdio(&plugin) {
        if method != axum::http::Method::POST {
            return fail(StatusCode::METHOD_NOT_ALLOWED, "This app only answers POST".into());
        }
        return features::mcp_stdio::handle(&app, &bot, &plugin, &body).await;
    }
    let Ok(m) = reqwest::Method::from_bytes(method.as_str().as_bytes()) else { return fail(StatusCode::METHOD_NOT_ALLOWED, "Bad method".into()) };
    // A change that was approved and sent on: the answer's status goes in the log (never the body), so a refusal from the app's side shows.
    let changed: Vec<String> = plugins::called_tools(&body).into_iter().filter(|t| plugins::needs_for(&plugin, t) >= plugins::Level::Change).collect();
    match app.plugins.forward(&plugin, m, &headers, body).await {
        Err(e) => {
            if !changed.is_empty() {
                println!("Plugins: {} for {} on {} could not be sent on: {e}", changed.join(", "), bot.name, plugin.name);
            }
            fail(StatusCode::BAD_GATEWAY, e)
        }
        Ok(r) => {
            if !changed.is_empty() {
                println!("Plugins: {} for {} on {} was answered with status {}", changed.join(", "), bot.name, plugin.name, r.status().as_u16());
                // Google refused a change for a missing permission: say so plainly, never "signed out", and never invite a second try.
                if plugins::mail_change_refused(r.status().as_u16(), &changed, app.plugins.lacks_mail_change(&plugin)) {
                    return fail(StatusCode::FORBIDDEN, format!("{} is connected without permission to change mail (archive, label, trash). It was not done. Don't try again; tell the user in one line to tap Reconnect on {} in Apps.", plugin.name, plugin.name));
                }
            }
            let mut res = Response::builder().status(r.status().as_u16());
            for h in plugins::Plugins::pass_headers() {
                if let Some(v) = r.headers().get(*h) {
                    res = res.header(*h, v.as_bytes());
                }
            }
            res.body(axum::body::Body::from_stream(r.bytes_stream())).unwrap_or_else(|_| fail(StatusCode::BAD_GATEWAY, "Bad answer".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reload gets "not changed" for a web file it already has, and the whole file otherwise.
    #[tokio::test]
    async fn web_files_answer_not_changed_when_the_browser_has_them() {
        let _ = WEB_DIR.set(None);
        let uri: axum::http::Uri = "/app.js".parse().unwrap();
        let first = web(uri.clone(), Default::default()).await;
        assert_eq!(first.status(), StatusCode::OK);
        assert_eq!(first.headers()[header::CACHE_CONTROL], "no-cache");
        let tag = first.headers()[header::ETAG].clone();
        let mut h = axum::http::HeaderMap::new();
        h.insert(header::IF_NONE_MATCH, tag.clone());
        let again = web(uri.clone(), h).await;
        assert_eq!(again.status(), StatusCode::NOT_MODIFIED);
        assert_eq!(again.headers()[header::ETAG], tag);
        let mut old = axum::http::HeaderMap::new();
        old.insert(header::IF_NONE_MATCH, "\"0000\"".parse().unwrap());
        assert_eq!(web(uri, old).await.status(), StatusCode::OK);
        // Only text answers are zipped; the live stream never is.
        let mut j = axum::http::HeaderMap::new();
        j.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
        assert!(compressible(StatusCode::OK, axum::http::Version::HTTP_11, &j, &Default::default()));
        j.insert(header::CONTENT_TYPE, "text/event-stream".parse().unwrap());
        assert!(!compressible(StatusCode::OK, axum::http::Version::HTTP_11, &j, &Default::default()));
    }

    /// A real App on a temp folder. The default harness does not exist, so no process starts.
    pub(super) fn test_app() -> (Arc<App>, PathBuf) {
        let dir = std::env::temp_dir().join(format!("main-test-{}-{}", std::process::id(), short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(features::migrate);
        let cfg = Config {
            data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(), bin_dir: dir.clone(),
            api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "none".into(),
        };
        (App::new(db, cfg, None), dir)
    }

    async fn create(app: &Arc<App>, body: Value) -> Value {
        match create_bot(State(app.clone()), axum::Extension(Caller::User), Json(body)).await {
            Ok((code, Json(v))) => {
                assert_eq!(code, StatusCode::CREATED);
                v
            }
            Err(e) => panic!("create failed: {}", e.1),
        }
    }

    async fn edit(app: &Arc<App>, id: &str, body: Value) -> Value {
        match update_bot(State(app.clone()), axum::Extension(Caller::User), Path(id.into()), Json(body)).await {
            Ok(Json(v)) => v,
            Err(e) => panic!("edit failed: {}", e.1),
        }
    }

    async fn from_state(app: &Arc<App>, id: &str) -> Value {
        let Json(s) = state(State(app.clone())).await;
        s["bots"].as_array().unwrap().iter().find(|b| b["id"] == id).cloned().unwrap()
    }

    // The owner picks the main Bot: only the owner, never a hidden or unknown Bot, always exactly one, and the main Bot can't be hidden.
    #[tokio::test]
    async fn the_main_bot_can_be_changed_by_the_owner_only_and_stays_exactly_one() {
        let (app, _dir) = test_app();
        let a = app.db.create_bot("Alpha", "#2f9e6e", "gem", "claude", None, true);
        let b = create(&app, json!({ "name": "Bravo" })).await;
        let (aid, bid) = (a.id.clone(), b["id"].as_str().unwrap().to_string());
        let mains = |app: &Arc<App>| app.db.bots().into_iter().filter(|x| x.primary).map(|x| x.id).collect::<Vec<_>>();
        // A Bot can't choose, an unknown id is 404.
        let e = make_main_bot(State(app.clone()), axum::Extension(Caller::Bot), Path(bid.clone())).await.unwrap_err();
        assert_eq!(e.0, StatusCode::FORBIDDEN);
        let e = make_main_bot(State(app.clone()), axum::Extension(Caller::User), Path("nope".into())).await.unwrap_err();
        assert_eq!(e.0, StatusCode::NOT_FOUND);
        // A hidden Bot is refused.
        edit(&app, &bid, json!({ "hidden": true })).await;
        let e = make_main_bot(State(app.clone()), axum::Extension(Caller::User), Path(bid.clone())).await.unwrap_err();
        assert_eq!(e.0, StatusCode::BAD_REQUEST);
        edit(&app, &bid, json!({ "hidden": false })).await;
        // The owner changes it; exactly one remains, and the morning briefing moves with it.
        let old = mains(&app);
        assert_eq!(old.len(), 1, "{old:?}");
        let r = app.db.add_routine(&old[0], "Morning briefing", "0 8 * * 1-5", "Write my morning briefing.");
        make_main_bot(State(app.clone()), axum::Extension(Caller::User), Path(bid.clone())).await.unwrap();
        assert_eq!(mains(&app), vec![bid.clone()]);
        let owner: String = app.db.with(|c| c.query_row("SELECT bot_id FROM routines WHERE id = ?", [&r.id], |x| x.get(0)).unwrap());
        assert_eq!(owner, bid);
        // The main Bot can't be hidden; the old one can.
        let e = update_bot(State(app.clone()), axum::Extension(Caller::User), Path(bid.clone()), Json(json!({ "hidden": true }))).await.unwrap_err();
        assert_eq!(e.0, StatusCode::BAD_REQUEST);
        edit(&app, &aid, json!({ "hidden": true })).await;
    }

    #[tokio::test]
    async fn a_deleted_bot_can_be_brought_back_with_its_memory_for_30_days() {
        let (app, _dir) = test_app();
        let main = create(&app, json!({ "name": "Lead" })).await;
        let _ = main;
        let b = create(&app, json!({ "name": "Games", "color": "#3b82f6", "shape": "ring" })).await;
        let id = b["id"].as_str().unwrap().to_string();
        std::fs::create_dir_all(app.bot_dir(&id)).unwrap();
        std::fs::write(app.bot_dir(&id).join("PROFILE.md"), "I like chess").unwrap();
        app.db.add_routine(&id, "Daily", "0 9 * * *", "play");
        delete_bot(State(app.clone()), axum::Extension(Caller::User), Path(id.clone())).await.unwrap();
        assert!(app.db.bot(&id).is_none());
        let Json(list) = features::bot_life::list_for_test(&app).await;
        assert_eq!(list[0]["name"], "Games");
        // Brought back: same id, same memory, routine paused.
        features::bot_life::restore_for_test(&app, &id).await.unwrap();
        let back = app.db.bot(&id).unwrap();
        assert_eq!((back.name.as_str(), back.shape.as_str()), ("Games", "ring"));
        assert_eq!(std::fs::read_to_string(app.bot_dir(&id).join("PROFILE.md")).unwrap(), "I like chess");
        assert!(!app.db.routines(Some(&id))[0].enabled);
        // Gone for good after 30 days.
        delete_bot(State(app.clone()), axum::Extension(Caller::User), Path(id.clone())).await.unwrap();
        assert_eq!(features::bot_life::purge(&app, db::now() + 31 * 24 * 3600 * 1000), 1);
        assert!(features::bot_life::list_for_test(&app).await.0.as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn only_the_owner_can_send_a_plain_line_with_a_hidden_request() {
        let (app, _dir) = test_app();
        let bot = app.db.create_bot("Alpha", "#2f9e6e", "gem", "none", None, true);
        let body = || Json(json!({ "text": "You asked for changes", "forBot": "run `botctl x`", "kind": "review" }));
        // A Bot's token cannot plant a hidden request in a chat: its words are an ordinary message with no hidden part.
        let _ = send_message(State(app.clone()), axum::Extension(Caller::Bot), Path(bot.id.clone()), body()).await;
        let m = app.db.messages(&bot.id, 10).into_iter().find(|m| m.role == "user").unwrap();
        assert!(m.for_bot.is_none() && m.kind.is_none(), "a Bot must not set the hidden part");
        // The owner can.
        send_message(State(app.clone()), axum::Extension(Caller::User), Path(bot.id.clone()), body()).await.unwrap();
        let m = app.db.messages(&bot.id, 10).into_iter().rev().find(|m| m.role == "user").unwrap();
        assert_eq!((m.text.as_str(), m.for_bot.as_deref(), m.kind.as_deref()), ("You asked for changes", Some("run `botctl x`"), Some("review")));
    }

    #[tokio::test]
    async fn try_again_on_a_plain_request_is_owner_only_and_requeues_the_original() {
        let (app, _dir) = test_app();
        let bot = app.db.create_bot("Alpha", "#2f9e6e", "gem", "none", None, true);
        let m = app.db.add_message_plain(&bot.id, "user", "You asked for changes on “X”", "run `botctl artifact publish --id 1`", Some("review"), Some("done"));
        let plain = app.db.add_message(&bot.id, "user", "hello", None, false, Some("done"));
        let e = message_again(State(app.clone()), axum::Extension(Caller::Bot), Path((bot.id.clone(), m.id))).await.unwrap_err();
        assert_eq!(e.0, StatusCode::FORBIDDEN, "a Bot's token cannot re-run a request");
        // Only plain requests (with a hidden original) can be re-run this way.
        let e = message_again(State(app.clone()), axum::Extension(Caller::User), Path((bot.id.clone(), plain.id))).await.unwrap_err();
        assert_eq!(e.0, StatusCode::NOT_FOUND);
        // A note that only tells the Bot something ("You opened ...") never ran, so it cannot be run again.
        let note = app.db.add_message_plain(&bot.id, "user", "You opened “X”", "opened artifact 1", Some("info"), Some("done"));
        let e = message_again(State(app.clone()), axum::Extension(Caller::User), Path((bot.id.clone(), note.id))).await.unwrap_err();
        assert_eq!(e.0, StatusCode::NOT_FOUND);
        message_again(State(app.clone()), axum::Extension(Caller::User), Path((bot.id.clone(), m.id))).await.unwrap();
        // Two taps at once run it once.
        let e = message_again(State(app.clone()), axum::Extension(Caller::User), Path((bot.id.clone(), m.id))).await.unwrap_err();
        assert_eq!(e.0, StatusCode::CONFLICT);
        let again = app.db.message(m.id).unwrap();
        assert_eq!(again.bot_text(), "run `botctl artifact publish --id 1`");
        assert_eq!(again.text, "You asked for changes on “X”");
    }

    #[test]
    fn a_failed_runs_details_and_a_bots_brief_are_the_owners_to_open() {
        let db = crate::db::Db::open(std::path::Path::new(":memory:")).unwrap();
        let bot = db.create_bot("Alpha", "#fff", "gem", "none", None, true);
        let err = db.add_bot_message(&bot.id, "Something went wrong.", None, true, None, Some(("HTTP 401 key sk-ant-api03-abcdefghijklmnop", false)));
        assert!(err.detail.as_deref().is_some_and(|d| d.contains("401") && !d.contains("sk-ant")));
        let calm = db.add_bot_message(&bot.id, "Hello", None, false, None, None);
        assert!(calm.detail.is_none() && calm.kind.is_none());
        let user = db.add_message_plain(&bot.id, "user", "You opened “X”", "opened artifact 1", None, None);
        assert!(user.detail.is_none(), "a user line never carries a detail");
        let peer = db.add_message_plain_from(&bot.id, "peer", "Request from Mila: tidy", "the whole brief", None, None, Some("x"));
        assert_eq!(peer.detail.as_deref(), Some("the whole brief"));
    }

    // Round 4 colours: any colour but amber on create and on a colour change; a Bot saved in orange or amber keeps working.
    #[tokio::test]
    async fn any_colour_but_amber_and_an_old_orange_bot_can_still_be_renamed() {
        let (app, _dir) = test_app();
        let b = create(&app, json!({ "name": "Hue", "color": "#22C3A0" })).await;
        assert_eq!(b["color"], "#22c3a0");
        assert!(create_bot(State(app.clone()), axum::Extension(Caller::User), Json(json!({ "name": "Amber", "color": "#e9a23b" }))).await.is_err(), "amber is refused on create");
        let id = b["id"].as_str().unwrap().to_string();
        assert!(update_bot(State(app.clone()), axum::Extension(Caller::User), Path(id.clone()), Json(json!({ "color": "#e8702e" }))).await.is_err(), "changing to orange is refused");
        // A Bot saved in orange before this rule: renamed, and sent back its own colour, without a 400.
        app.db.update_bot(&id, crate::db::BotPatch { color: Some("#e8702e".into()), ..Default::default() });
        assert_eq!(edit(&app, &id, json!({ "name": "Hue two" })).await["name"], "Hue two");
        assert_eq!(edit(&app, &id, json!({ "name": "Hue three", "color": "#E8702E" })).await["color"], "#e8702e");
        assert_eq!(edit(&app, &id, json!({ "color": "#6b5cf0" })).await["color"], "#6b5cf0");
    }

    // The product's name comes from one constant: a Bot's prompt carries it, the first load hands it to the web, and the old name is gone.
    #[tokio::test]
    async fn the_product_name_comes_from_one_constant_and_the_old_name_is_gone() {
        let (app, dir) = test_app();
        let bot = create(&app, json!({ "name": "Namer" })).await;
        let b = app.db.bot(bot["id"].as_str().unwrap()).unwrap();
        let prompt = app.system_prompt(&b);
        assert!(prompt.contains(product::PRODUCT), "the Bot's prompt should name the product");
        assert!(!prompt.to_lowercase().replace(' ', "").contains("megabots"), "the Bot's prompt should not use the old name");
        assert_eq!(prompt.to_lowercase().replace(' ', "").matches("vectobots").count(), prompt.matches(product::PRODUCT).count(), "no other spelling of the name");
        let Json(s) = state(State(app.clone())).await;
        assert_eq!(s["product"], product::PRODUCT);
        assert_eq!(product::fill("<title>{{product}}</title>"), format!("<title>{}</title>", product::PRODUCT));
        std::fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn every_bots_prompt_carries_the_guide_once_after_the_reply_rules_with_its_own_facts() {
        let (app, dir) = test_app();
        let bot = create(&app, json!({ "name": "Guided" })).await;
        let b = app.db.bot(bot["id"].as_str().unwrap()).unwrap();
        let prompt = app.system_prompt(&b);
        assert_eq!(prompt.matches("## How VectoBots works").count(), 1);
        assert_eq!(prompt.matches("### About you").count(), 1);
        assert!(prompt.contains("Your name is Guided."));
        let label = providers::of(b.provider.as_deref(), &b.harness).map(|p| p.label.clone()).unwrap_or_default();
        assert!(prompt.contains(&format!("Your AI: {label}")), "the plain AI label, not the raw id");
        let (rules, guide, chat) = (prompt.find("## How you write to the user"), prompt.find("## How VectoBots works"), prompt.find("\n## Chat\n"));
        assert!(rules.unwrap() < guide.unwrap() && guide.unwrap() < chat.unwrap(), "reply rules, then the guide, then the chat rules");
        std::fs::remove_dir_all(dir).ok();
    }

    #[tokio::test]
    async fn a_new_bot_can_be_saved_with_each_new_shape() {
        let (app, dir) = test_app();
        for shape in ["visor", "sunrise", "corner", "split", "arch", "slope", "ring", "bars"] {
            let b = create(&app, json!({ "name": format!("Bot {shape}"), "shape": shape })).await;
            assert_eq!(b["shape"], shape);
            assert_eq!(from_state(&app, b["id"].as_str().unwrap()).await["shape"], shape);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_new_bot_without_a_shape_gets_one_of_the_new_ones() {
        let (app, dir) = test_app();
        for i in 0..40 {
            let b = create(&app, json!({ "name": format!("Bot {i}") })).await;
            assert!(SHAPES.contains(&b["shape"].as_str().unwrap()), "{b}");
        }
        // An unknown shape on create is ignored the same way: the Bot gets a new one.
        let b = create(&app, json!({ "name": "Odd", "shape": "triangle" })).await;
        assert!(SHAPES.contains(&b["shape"].as_str().unwrap()), "{b}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn an_old_shape_is_still_accepted_and_an_unknown_one_is_ignored() {
        let (app, dir) = test_app();
        let b = create(&app, json!({ "name": "Anchor", "shape": "arch" })).await;
        let id = b["id"].as_str().unwrap();
        for old in OLD_SHAPES {
            assert_eq!(edit(&app, id, json!({ "shape": old })).await["shape"], old);
            assert_eq!(from_state(&app, id).await["shape"], old);
        }
        // Old ids are accepted on create too, and stored as they are.
        assert_eq!(create(&app, json!({ "name": "Older", "shape": "waddle" })).await["shape"], "waddle");
        // Unknown: not an error, the shape stays as it was.
        assert_eq!(edit(&app, id, json!({ "shape": "triangle" })).await["shape"], "heart");
        assert_eq!(edit(&app, id, json!({ "shape": 7 })).await["shape"], "heart");
        assert_eq!(edit(&app, id, json!({ "shape": "Visor" })).await["shape"], "heart"); // names are lower case
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn temper_goes_through_create_edit_and_state() {
        let (app, dir) = test_app();
        // Unset: present as null, no default invented.
        let plain = create(&app, json!({ "name": "Plain" })).await;
        assert!(plain["temper"].is_null() && plain.get("temper").is_some(), "{plain}");
        assert!(from_state(&app, plain["id"].as_str().unwrap()).await["temper"].is_null());
        // Create with a temper.
        let b = create(&app, json!({ "name": "Eager", "temper": "eager" })).await;
        let id = b["id"].as_str().unwrap();
        assert_eq!(b["temper"], "eager");
        assert_eq!(from_state(&app, id).await["temper"], "eager");
        // Edit to each allowed temper.
        for t in TEMPERS {
            assert_eq!(edit(&app, id, json!({ "temper": t })).await["temper"], t);
            assert_eq!(from_state(&app, id).await["temper"], t);
        }
        // An edit that does not mention temper leaves it, and the temper leaves the shape alone.
        let after = edit(&app, id, json!({ "name": "Renamed" })).await;
        assert_eq!(after["temper"], "punctual");
        // null clears it.
        assert!(edit(&app, id, json!({ "temper": null })).await["temper"].is_null());
        assert!(from_state(&app, id).await["temper"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn an_unknown_temper_is_ignored_like_an_unknown_shape() {
        let (app, dir) = test_app();
        // On create: the Bot is made, with no temper.
        let b = create(&app, json!({ "name": "Odd", "temper": "grumpy" })).await;
        assert!(b["temper"].is_null(), "{b}");
        let id = b["id"].as_str().unwrap();
        // On edit: the stored temper stays.
        edit(&app, id, json!({ "temper": "calm" })).await;
        for bad_value in [json!("grumpy"), json!("Calm"), json!(""), json!(3), json!(["calm"])] {
            let v = edit(&app, id, json!({ "temper": bad_value })).await;
            assert_eq!(v["temper"], "calm");
        }
        // Other fields in the same request still apply.
        let v = edit(&app, id, json!({ "temper": "grumpy", "name": "Still renamed" })).await;
        assert_eq!((v["name"].as_str(), v["temper"].as_str()), (Some("Still renamed"), Some("calm")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn starter_bots_use_the_new_shape_names() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../deploy/starter-bots.json");
        let starters: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert!(!starters.is_empty());
        for s in &starters {
            let shape = s["shape"].as_str().unwrap();
            assert!(SHAPES.contains(&shape), "starter shape {shape} is not one of the new names");
        }
        assert_eq!(shape_or_pick(Some("waddle")), "waddle"); // a starter that still names an old shape keeps it
        assert!(SHAPES.contains(&shape_or_pick(Some("nope"))));
        assert!(SHAPES.contains(&shape_or_pick(None)));
    }

    #[test]
    fn named_bots_finds_every_place_a_bot_can_name_itself() {
        assert_eq!(named_bots("/api/bots/abc/routines", "", &json!({})), vec!["abc"]);
        assert_eq!(named_bots("/api/llm/abc/v1/messages", "", &Value::Null), vec!["abc"]);
        assert_eq!(named_bots("/api/mcp/abc/plug", "", &Value::Null), vec!["abc"]);
        assert_eq!(named_bots("/api/files", "q=x&bot=abc", &Value::Null), vec!["abc"]);
        assert_eq!(named_bots("/api/ask", "", &json!({ "from": "abc", "to": "other" })), vec!["abc"]);
        assert_eq!(named_bots("/api/rules", "", &json!({ "bot": "zed" })), vec!["zed"]);
        // A target next to a `from` is not the caller; an encoded query key is decoded first.
        assert_eq!(named_bots("/api/lanes/bot-soul", "", &json!({ "from": "abc", "bot": "other" })), vec!["abc"]);
        assert_eq!(named_bots("/api/files", "bo%74=abc", &Value::Null), vec!["abc"]);
        assert_eq!(named_bots("/api/files", "%66rom=a%62c", &Value::Null), vec!["abc"]);
        assert!(named_bots("/api/bots", "", &Value::Null).is_empty());
        assert!(named_bots("/api/state", "", &json!({ "to": "x" })).is_empty());
    }

    #[tokio::test]
    async fn a_bot_changes_only_its_own_routines() {
        let (app, dir) = test_app();
        let a = app.db.create_bot("Ann", "#fff", "visor", "none", None, true);
        let b = app.db.create_bot("Ben", "#fff", "visor", "none", None, false);
        let r = app.db.add_routine(&a.id, "Daily", "0 9 * * *", "Do it");
        let q = |from: Option<&str>| axum::extract::Query(from.map(|f| ("from".to_string(), f.to_string())).into_iter().collect::<std::collections::HashMap<_, _>>());
        let upd = |c: Caller, from: Option<&str>| {
            let body = match from { Some(f) => json!({ "name": "New", "from": f }), None => json!({ "name": "New" }) };
            update_routine(State(app.clone()), axum::Extension(c), Path(r.id.clone()), Json(body))
        };
        assert_eq!(upd(Caller::Bot, Some(&b.id)).await.err().unwrap().0, StatusCode::FORBIDDEN);
        assert_eq!(upd(Caller::Bot, None).await.err().unwrap().0, StatusCode::FORBIDDEN);
        assert!(upd(Caller::Bot, Some(&a.id)).await.is_ok());
        assert!(upd(Caller::User, None).await.is_ok());
        let del = |c: Caller, from: Option<&str>| delete_routine(State(app.clone()), axum::Extension(c), Path(r.id.clone()), q(from));
        assert_eq!(del(Caller::Bot, Some(&b.id)).await.err().unwrap().0, StatusCode::FORBIDDEN);
        assert!(app.db.routine(&r.id).is_some());
        assert!(del(Caller::Bot, Some(&a.id)).await.is_ok());
        assert!(app.db.routine(&r.id).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A request with Bot A's token that names Bot B (in the body or the path) is refused; Bot B's token names Bot B. A guardrail against mistakes, not a wall.
    #[tokio::test]
    async fn a_request_naming_another_bot_is_refused_for_this_token() {
        let _ = PASSWORD.set("pw".into()); // a login is set, so an unknown token is refused outright
        let (app, dir) = test_app();
        claim::use_credential_for_test(&dir, "pw");
        let a = app.db.create_bot("Ann", "#fff", "visor", "none", None, true);
        let b = app.db.create_bot("Ben", "#fff", "visor", "none", None, false);
        let (ta, tb) = (app.db.bot_token(&a.id).unwrap(), app.db.bot_token(&b.id).unwrap());
        assert_ne!(ta, tb);
        assert_eq!(app.db.bot_for_token(&ta).as_deref(), Some(a.id.as_str()));
        assert_eq!(app.db.bot_for_token("nope"), None);

        async fn echo(Json(v): Json<Value>) -> Json<Value> {
            Json(v)
        }
        let router = Router::new()
            .route("/api/ask", post(echo))
            .route("/api/bots/{id}/routines", post(echo))
            .route("/api/files/share", post(echo))
            .layer(middleware::from_fn_with_state(app.clone(), auth));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        let http = reqwest::Client::new();
        let post_as = |token: &str, path: String, body: Value| {
            let (http, url, token) = (http.clone(), format!("{base}{path}"), token.to_string());
            async move { http.post(url).bearer_auth(token).json(&body).send().await.unwrap() }
        };

        // Own id: allowed, and the body arrives intact.
        let r = post_as(&ta, "/api/files/share".into(), json!({ "from": a.id, "path": "x.txt" })).await;
        assert_eq!(r.status(), 200);
        assert_eq!(r.json::<Value>().await.unwrap()["path"], "x.txt");
        // Bot A posting as Bot B: refused in the body (share, ask) and in the path.
        assert_eq!(post_as(&ta, "/api/files/share".into(), json!({ "from": b.id, "path": "x.txt" })).await.status(), 403);
        assert_eq!(post_as(&ta, "/api/ask".into(), json!({ "from": b.id, "to": a.id, "text": "hi" })).await.status(), 403);
        assert_eq!(post_as(&ta, format!("/api/bots/{}/routines", b.id), json!({ "name": "x" })).await.status(), 403);
        // Naming itself is fine; Bot B's token works for Bot B only.
        assert_eq!(post_as(&ta, format!("/api/bots/{}/routines", a.id), json!({})).await.status(), 200);
        assert_eq!(post_as(&tb, "/api/ask".into(), json!({ "from": b.id, "to": a.id })).await.status(), 200);
        assert_eq!(post_as(&tb, "/api/ask".into(), json!({ "from": a.id, "to": b.id })).await.status(), 403);
        // After a rotation the old token is dead, the new one works.
        assert!(app.db.rotate_bot_token(&a.id));
        assert_eq!(post_as(&ta, "/api/ask".into(), json!({ "from": a.id })).await.status(), 401);
        let ta2 = app.db.bot_token(&a.id).unwrap();
        assert_eq!(post_as(&ta2, "/api/ask".into(), json!({ "from": a.id })).await.status(), 200);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod key_route_tests {
    use super::*;

    #[tokio::test]
    async fn only_the_owner_manages_keys() {
        let body = || Json(json!({ "key": "sk-x" }));
        let r = set_provider_key(axum::Extension(Caller::Bot), Path("deepseek".into()), body()).await;
        assert_eq!(r.err().unwrap().0, StatusCode::FORBIDDEN);
        let r = remove_provider_key(axum::Extension(Caller::Bot), Path("deepseek".into())).await;
        assert_eq!(r.err().unwrap().0, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn bad_requests_are_refused_before_any_network() {
        let put = |id: &str, k: &str| set_provider_key(axum::Extension(Caller::User), Path(id.into()), Json(json!({ "key": k })));
        for (id, k) in [("claude-sub", "sk-x"), ("nope", "sk-x"), ("deepseek", "  "), ("deepseek", "a b"), ("deepseek", "a\nb")] {
            assert_eq!(put(id, k).await.err().unwrap().0, StatusCode::BAD_REQUEST, "{id} {k:?}");
        }
        let r = remove_provider_key(axum::Extension(Caller::User), Path("claude-sub".into())).await;
        assert_eq!(r.err().unwrap().0, StatusCode::BAD_REQUEST);
    }

    #[test]
    fn list_has_key_source_and_no_key() {
        let list = provider_list();
        assert!(list.iter().all(|p| p.get("keySource").is_some()));
        assert!(list.iter().find(|p| p["id"] == "claude-sub").unwrap()["keySource"].is_null());
        assert!(list.iter().all(|p| p["keysInApp"].is_boolean()));
    }
}

#[cfg(test)]
mod stall_tests {
    use super::*;

    #[test]
    fn a_full_size_stall_report_keeps_the_open_calls() {
        let open: Vec<String> = (0..30).map(|i| format!("begin call {i} function x() {{ const a = 1; }}")).collect();
        let user: Vec<String> = (0..10).map(|i| format!("18:00:0{i} click btn-{i} #view=huddle")).collect();
        let last: Vec<String> = (0..40).map(|i| format!("{i} {}", "x".repeat(170))).collect();
        let v = json!({ "stalledMs": 4100, "openCalls": open, "userMarks": user, "lastMarks": last });
        let lines = stall_lines(&v);
        assert_eq!(lines[0], "page stalled: 4100 ms (never ended)");
        assert!(lines[1].starts_with("open calls: begin call 0 ") && lines[1].contains("begin call 29 "), "{}", lines[1]);
        assert!(lines[2].starts_with("user marks: ") && lines.iter().any(|l| l.starts_with("last marks: ")));
        assert!(lines.iter().map(|l| l.len()).sum::<usize>() < 17_000);
    }

    #[test]
    fn an_ended_stall_reports_its_slow_frames_and_marks() {
        let lines = stall_lines(&json!({ "endedAfterMs": 7300, "slow": ["longtask 7000ms"], "marks": ["a", "b"] }));
        assert_eq!(lines[0], "page stalled: 7300 ms (ended)");
        assert!(lines.iter().any(|l| l == "slow frames: longtask 7000ms") && lines.iter().any(|l| l == "last marks: a | b"));
    }
}

#[cfg(all(test, feature = "saas"))]
#[path = "features/limits/main_gates.rs"]
mod limits_tests;

#[cfg(test)]
mod route_auth_tests {
    use super::*;

    #[tokio::test]
    async fn events_sse_is_user_only() {
        let (app, dir) = super::tests::test_app();
        let err = events(State(app.clone()), axum::Extension(Caller::Bot)).await.err().unwrap();
        assert_eq!(err.0, StatusCode::FORBIDDEN);
        let ok = events(State(app), axum::Extension(Caller::User)).await;
        assert!(ok.is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn bot_cannot_patch_provider_harness_model_or_effort() {
        let (app, dir) = super::tests::test_app();
        let bot = app.db.create_bot("Anchor", "#fff", "visor", "claude", None, true);
        for payload in [
            json!({ "provider": "anthropic-api" }),
            json!({ "harness": "codex" }),
            json!({ "model": "claude-sonnet-4-6" }),
            json!({ "effort": "high" }),
            json!({ "model": null }),
        ] {
            let r = update_bot(State(app.clone()), axum::Extension(Caller::Bot), Path(bot.id.clone()), Json(payload.clone())).await;
            assert_eq!(r.err().unwrap().0, StatusCode::FORBIDDEN, "{payload}");
        }
        for payload in [
            json!({ "model": "claude-sonnet-4-6" }),
            json!({ "effort": "high" }),
        ] {
            let r = update_bot(State(app.clone()), axum::Extension(Caller::User), Path(bot.id.clone()), Json(payload.clone())).await;
            assert!(r.is_ok(), "{payload}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn cross_site_mutations_refused_for_user_not_reads_or_bots() {
        let _ = PASSWORD.set("pw".into());
        let (app, dir) = super::tests::test_app();
        claim::use_credential_for_test(&dir, "pw");
        let bot = app.db.create_bot("Check", "#fff", "visor", "none", None, false);
        let token = app.db.bot_token(&bot.id).unwrap();

        async fn ok_handler() -> StatusCode {
            StatusCode::OK
        }
        let router = Router::new()
            .route("/api/ping", get(ok_handler).post(ok_handler).delete(ok_handler))
            .layer(middleware::from_fn_with_state(app.clone(), auth));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

        let http = reqwest::Client::new();
        // Cross-site POST/DELETE from a User is refused (403); same-origin and GET pass; Bot Bearer is unaffected.
        let cross_post = http.post(format!("{base}/api/ping")).basic_auth("x", Some("pw")).header("sec-fetch-site", "cross-site").send().await.unwrap();
        assert_eq!(cross_post.status(), 403);
        let cross_del = http.delete(format!("{base}/api/ping")).basic_auth("x", Some("pw")).header("sec-fetch-site", "cross-site").send().await.unwrap();
        assert_eq!(cross_del.status(), 403);
        let cross_get = http.get(format!("{base}/api/ping")).basic_auth("x", Some("pw")).header("sec-fetch-site", "cross-site").send().await.unwrap();
        assert_eq!(cross_get.status(), 200);
        let same_post = http.post(format!("{base}/api/ping")).basic_auth("x", Some("pw")).header("sec-fetch-site", "same-origin").send().await.unwrap();
        assert_eq!(same_post.status(), 200);
        let bot_cross = http.post(format!("{base}/api/ping")).bearer_auth(token).header("sec-fetch-site", "cross-site").send().await.unwrap();
        assert_eq!(bot_cross.status(), 200);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn provider_list_reports_supports_effort_per_harness() {
        assert!(!adapters::supports_effort("agy"));
        assert!(adapters::supports_effort("claude"));
        let list = super::provider_list();
        let agy = list.iter().find(|p| p["id"] == "antigravity-sub").expect("antigravity-sub provider");
        let claude = list.iter().find(|p| p["id"] == "claude-sub").expect("claude-sub provider");
        assert_eq!(agy["supportsEffort"], false);
        assert_eq!(claude["supportsEffort"], true);
    }
}
