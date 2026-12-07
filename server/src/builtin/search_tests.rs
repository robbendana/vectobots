use super::*;
use crate::plugins::Plugin;
use axum::body::Bytes;
use axum::extract::Request;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use std::sync::Arc;

/// What the fake server saw.
#[derive(Clone, Debug)]
pub struct Seen {
    pub method: String,
    pub path: String,
    pub query: String,
    pub headers: HashMap<String, String>,
    pub body: String,
}

static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
static BASE: OnceLock<String> = OnceLock::new();

/// All requests the fake got for a path (and whose query or body mentions `needle`).
pub fn seen(path: &str, needle: &str) -> Vec<Seen> {
    SEEN.lock().unwrap().iter().filter(|s| s.path == path && (s.query.contains(needle) || s.body.contains(needle))).cloned().collect()
}

fn text(code: u16, ctype: &str, body: impl Into<Vec<u8>>) -> Response {
    (StatusCode::from_u16(code).unwrap(), [(header::CONTENT_TYPE, ctype.to_string())], body.into()).into_response()
}

fn page_html() -> String {
    "<html><head><title>Fake &amp; Page</title><style>.x{}</style><script>var secret=1;</script></head><body><nav>Menu Home</nav>\
     <h1>Big news</h1><p>First paragraph with <b>bold</b> &amp; text.</p><p>Second&nbsp;paragraph.</p><footer>Footer stuff</footer></body></html>"
        .into()
}

async fn fake(req: Request) -> Response {
    let (parts, body) = req.into_parts();
    let bytes: Bytes = axum::body::to_bytes(body, 1 << 20).await.unwrap_or_default();
    let headers: HashMap<String, String> = parts.headers.iter().map(|(k, v)| (k.as_str().to_lowercase(), v.to_str().unwrap_or("").to_string())).collect();
    let rec = Seen { method: parts.method.to_string(), path: parts.uri.path().to_string(), query: parts.uri.query().unwrap_or("").to_string(), headers: headers.clone(), body: String::from_utf8_lossy(&bytes).to_string() };
    SEEN.lock().unwrap().push(rec.clone());
    let key_of = |h: &str| headers.get(h).cloned().unwrap_or_default();
    let want = |h: &str, prefix: &str| key_of(h).strip_prefix(prefix).unwrap_or("").to_string();
    // The key decides the outcome. A body that repeats the key proves the code never passes bodies on.
    let answer = |key: &str, ok: Value| -> Response {
        if key.is_empty() || key.starts_with("bad") {
            return text(401, "application/json", format!("{{\"error\":\"bad key {key}\"}}"));
        }
        if key.starts_with("limit") {
            return text(429, "application/json", "{}");
        }
        if key.starts_with("boom") {
            return text(500, "text/plain", format!("crashed with {key}"));
        }
        if key.starts_with("junk") {
            return text(200, "text/plain", "not json");
        }
        text(200, "application/json", ok.to_string())
    };
    let empty = rec.query.contains("empty") || rec.body.contains("empty");
    match rec.path.as_str() {
        "/brave/res/v1/web/search" => answer(
            &key_of("x-subscription-token"),
            json!({ "web": { "results": if empty { vec![] } else { vec![
                json!({ "title": "Brave <strong>One</strong>", "url": "https://example.com/brave1", "description": "A <strong>bold</strong> &amp; short text", "page_age": "2026-11-20T08:00:00" }),
                json!({ "title": "Brave Two", "url": "https://example.com/brave2", "description": "Second", "age": "2 days ago" }),
                json!({ "title": "Not a web address", "url": "javascript:alert(1)", "description": "dropped" }),
            ] } } }),
        ),
        "/tavily/search" => answer(
            &want("authorization", "Bearer "),
            json!({ "results": if empty { vec![] } else { vec![
                json!({ "title": "Tavily One", "url": "https://example.com/tav1", "content": "Tavily text one", "published_date": "2026-11-19" }),
                json!({ "title": "Tavily Two", "url": "https://example.com/tav2", "content": "Tavily text two" }),
            ] } }),
        ),
        "/firecrawl/v2/search" => answer(
            &want("authorization", "Bearer "),
            json!({ "success": true, "data": { "web": if empty { vec![] } else { vec![
                json!({ "title": "Fire One", "url": "https://example.com/fire1", "description": "Firecrawl text one" }),
                json!({ "title": "Fire Two", "url": "https://example.com/fire2", "description": "Firecrawl text two" }),
            ] } } }),
        ),
        "/exa/search" => answer(
            &key_of("x-api-key"),
            json!({ "results": if empty { vec![] } else { vec![
                json!({ "title": "Exa One", "url": "https://example.com/exa1", "publishedDate": "2026-11-18T00:00:00.000Z", "text": "Exa text one" }),
                json!({ "title": "Exa Two", "url": "https://example.com/exa2", "highlights": ["high one", "high two"] }),
            ] } }),
        ),
        "/page/html" => text(200, "text/html; charset=utf-8", page_html()),
        "/page/json" => text(200, "application/json", "{\"a\":1}"),
        "/page/big" => text(200, "text/plain", "word ".repeat(1_000_000)),
        "/page/image" => text(200, "image/png", vec![0x89, 0x50, 0x4e, 0x47]),
        "/page/missing" => text(404, "text/plain", "no"),
        "/page/redirect" => (StatusCode::FOUND, [(header::LOCATION, "/page/html")]).into_response(),
        "/page/redirect-private" => (StatusCode::FOUND, [(header::LOCATION, "https://10.0.0.1/secret")]).into_response(),
        "/page/redirect-loop" => (StatusCode::FOUND, [(header::LOCATION, "/page/redirect-loop")]).into_response(),
        _ => text(404, "text/plain", "none"),
    }
}

/// Starts the one fake server (on its own thread, so it lives for every test) and points the four providers at it.
pub fn fake_base() -> String {
    BASE.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
            rt.block_on(async move {
                let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                tx.send(format!("http://{}", l.local_addr().unwrap())).unwrap();
                axum::serve(l, axum::Router::new().fallback(fake)).await.unwrap();
            });
        });
        let base = rx.recv().unwrap();
        for p in PROVIDERS.iter() {
            unsafe { std::env::set_var(format!("VECTOBOTS_TEST_BASE_{}", p.id.to_uppercase()), format!("{base}/{}", p.id)) };
        }
        base
    })
    .clone()
}

/// A real App on a temp folder with a key store (so keys can be saved). `free` writes the plan file.
pub fn test_app(free: bool) -> (Arc<App>, std::path::PathBuf) {
    static KEYFILE: OnceLock<std::path::PathBuf> = OnceLock::new();
    let kf = KEYFILE.get_or_init(|| {
        let p = std::env::temp_dir().join(format!("search-test-masterkey-{}", std::process::id()));
        std::fs::write(&p, "a-search-test-master-key-long-enough").unwrap();
        p
    });
    fake_base();
    let dir = std::env::temp_dir().join(format!("search-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    #[cfg(feature = "saas")]
    if free {
        crate::license::force_free_for_test(&dir.join("data"));
    }
    #[cfg(not(feature = "saas"))]
    let _ = free;
    // The key store file is read when the App is made. Other tests also set this variable, so put it back
    // as it was straight after, and try again if theirs got in between.
    let _g = KEY_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut tries = 0;
    let app = loop {
        let before = std::env::var_os("PLUGINS_KEY_FILE");
        unsafe { std::env::set_var("PLUGINS_KEY_FILE", kf) };
        let cfg = crate::runner::Config {
            data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(), bin_dir: dir.clone(),
            api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "none".into(),
        };
        let app = App::new(db_for(&dir), cfg, None);
        unsafe {
            match before {
                Some(v) => std::env::set_var("PLUGINS_KEY_FILE", v),
                None => std::env::remove_var("PLUGINS_KEY_FILE"),
            }
        }
        tries += 1;
        if app.plugins.has_key() || tries > 20 {
            break app;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(app.plugins.has_key(), "the test key store should be on");
    (app, dir)
}

fn db_for(dir: &std::path::Path) -> crate::db::Db {
    let db = crate::db::Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    db
}

static KEY_LOCK: Mutex<()> = Mutex::new(());

pub fn bot(app: &App, name: &str, provider: Option<&str>) -> crate::db::Bot {
    app.db.create_bot_on(name, "#2f9e6e", "gem", "claude", provider, None, false)
}

fn plugin() -> Plugin {
    Plugin { id: ID.into(), name: "Web search".into(), url: "builtin:websearch".into(), ..Default::default() }
}

/// One JSON-RPC call through `builtin::handle`, as a Bot makes it. Returns (is_error, text).
pub async fn rpc(app: &App, bot: &crate::db::Bot, method: &str, params: Value) -> Value {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
    let r = super::super::handle(app, bot, &plugin(), body.as_bytes()).await;
    assert_eq!(r.status(), StatusCode::OK);
    let b = axum::body::to_bytes(r.into_body(), 1 << 22).await.unwrap();
    serde_json::from_slice(&b).unwrap()
}

pub async fn tool(app: &App, bot: &crate::db::Bot, name: &str, args: Value) -> (bool, String) {
    let v = rpc(app, bot, "tools/call", json!({ "name": name, "arguments": args })).await;
    let r = &v["result"];
    (r["isError"].as_bool().unwrap_or(false), r["content"][0]["text"].as_str().unwrap_or("").to_string())
}

const SECRET: &str = "SECRET-key-0123456789abcdef";

// ---------------------------------------------------------------- the four providers, request and answer

fn prov_base(id: &str) -> String {
    format!("{}/{id}", fake_base())
}

#[tokio::test]
async fn brave_is_asked_with_a_get_and_the_token_header_and_its_answer_is_normalized() {
    let p = provider("brave").unwrap();
    let hits = search_at(p, &format!("{SECRET}-brave"), &prov_base("brave"), "brave query alpha", 2, Some(Fresh::Week)).await.unwrap();
    let s = &seen("/brave/res/v1/web/search", "brave%20query%20alpha")[0];
    assert_eq!(s.method, "GET");
    assert_eq!(s.headers["x-subscription-token"], format!("{SECRET}-brave"));
    assert!(s.query.contains("count=2") && s.query.contains("freshness=pw"), "{}", s.query);
    assert!(!s.query.contains(SECRET), "the key is a header, never in the address");
    // Two good results; the javascript: address is dropped. Tags and entities are gone.
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0], Hit { title: "Brave One".into(), url: "https://example.com/brave1".into(), snippet: "A bold & short text".into(), date: Some("2026-11-20".into()) });
    assert_eq!(hits[1].date.as_deref(), Some("2 days ago"));
}

#[tokio::test]
async fn tavily_is_asked_with_a_post_bearer_and_time_range() {
    let p = provider("tavily").unwrap();
    let hits = search_at(p, &format!("{SECRET}-tav"), &prov_base("tavily"), "tavily query alpha", 3, Some(Fresh::Day)).await.unwrap();
    let s = &seen("/tavily/search", "tavily query alpha")[0];
    assert_eq!(s.method, "POST");
    assert_eq!(s.headers["authorization"], format!("Bearer {SECRET}-tav"));
    let b: Value = serde_json::from_str(&s.body).unwrap();
    assert_eq!((b["query"].as_str(), b["max_results"].as_u64(), b["time_range"].as_str()), (Some("tavily query alpha"), Some(3), Some("day")));
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0], Hit { title: "Tavily One".into(), url: "https://example.com/tav1".into(), snippet: "Tavily text one".into(), date: Some("2026-11-19".into()) });
    assert_eq!(hits[1].date, None);
}

#[tokio::test]
async fn firecrawl_is_asked_on_v2_search_and_reads_data_web() {
    let p = provider("firecrawl").unwrap();
    let hits = search_at(p, &format!("{SECRET}-fire"), &prov_base("firecrawl"), "fire query alpha", 4, Some(Fresh::Month)).await.unwrap();
    let s = &seen("/firecrawl/v2/search", "fire query alpha")[0];
    assert_eq!(s.method, "POST");
    assert_eq!(s.headers["authorization"], format!("Bearer {SECRET}-fire"));
    let b: Value = serde_json::from_str(&s.body).unwrap();
    assert_eq!((b["limit"].as_u64(), b["tbs"].as_str()), (Some(4), Some("qdr:m")));
    assert_eq!(hits.len(), 2);
    assert_eq!((hits[0].title.as_str(), hits[0].url.as_str(), hits[0].snippet.as_str()), ("Fire One", "https://example.com/fire1", "Firecrawl text one"));
}

#[tokio::test]
async fn exa_is_asked_with_x_api_key_and_a_start_date() {
    let p = provider("exa").unwrap();
    let hits = search_at(p, &format!("{SECRET}-exa"), &prov_base("exa"), "exa query alpha", 5, Some(Fresh::Week)).await.unwrap();
    let s = &seen("/exa/search", "exa query alpha")[0];
    assert_eq!(s.method, "POST");
    assert_eq!(s.headers["x-api-key"], format!("{SECRET}-exa"));
    assert!(!s.headers.contains_key("authorization"));
    let b: Value = serde_json::from_str(&s.body).unwrap();
    assert_eq!(b["numResults"], 5);
    assert!(b["startPublishedDate"].as_str().unwrap().starts_with("20"), "{b}");
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].date.as_deref(), Some("2026-11-18"));
    assert_eq!(hits[1].snippet, "high one … high two", "highlights stand in for text");
}

#[test]
fn every_provider_answer_shape_that_is_odd_gives_no_results_not_a_crash() {
    for p in PROVIDERS.iter() {
        for v in [json!({}), json!(null), json!({ "results": "x", "data": 5, "web": [] }), json!({ "results": [{ "title": 1, "url": 2 }, 7, null] })] {
            assert!(parse(p, &v, 5).is_empty(), "{} {v}", p.id);
        }
    }
    // A very long title or text is cut; a count above 10 is held to 10.
    let many: Vec<Value> = (0..30).map(|i| json!({ "title": "t".repeat(500), "url": format!("https://e.com/{i}"), "content": "c".repeat(2000) })).collect();
    let hits = parse(provider("tavily").unwrap(), &json!({ "results": many }), 99);
    assert_eq!(hits.len(), 10);
    assert!(hits[0].title.chars().count() <= 160 && hits[0].snippet.chars().count() <= MAX_SNIPPET);
}

#[test]
fn the_request_builder_escapes_the_query_and_never_puts_the_key_in_the_address() {
    for p in PROVIDERS.iter() {
        let r = build(p, SECRET, "https://x.test", "a b&c=d/é", 3, None);
        assert!(!r.url.contains(SECRET), "{}", p.id);
        assert!(r.url.starts_with("https://x.test/"));
        assert!(!r.url.contains(' ') && !r.url.contains("&c=d"), "{}", r.url);
    }
}

// ---------------------------------------------------------------- errors never carry the key

#[tokio::test]
async fn provider_errors_are_plain_and_never_repeat_the_key_or_the_providers_text() {
    for (prefix, want) in [("bad", "refused the key"), ("limit", "too many searches"), ("boom", "had a problem"), ("junk", "could not be read")] {
        for p in PROVIDERS.iter() {
            let key = format!("{prefix}-{SECRET}");
            let e = search_at(p, &key, &prov_base(p.id), "err query", 3, None).await.unwrap_err();
            assert!(e.contains(want), "{} {prefix}: {e}", p.id);
            assert!(!e.contains(SECRET) && !e.contains(&key) && !e.contains("crashed with") && !e.contains("127.0.0.1"), "{} {prefix}: {e}", p.id);
        }
    }
    // Nobody home: no address in the message.
    let e = search_at(provider("brave").unwrap(), SECRET, "http://127.0.0.1:1", "q", 1, None).await.unwrap_err();
    assert!(e.contains("Couldn't reach Brave Search") && !e.contains("127.0.0.1") && !e.contains(SECRET), "{e}");
}

#[tokio::test]
async fn a_key_check_accepts_a_good_key_and_a_busy_one_and_refuses_a_wrong_one() {
    fake_base();
    let p = provider("tavily").unwrap();
    assert!(test_key(p, SECRET).await.is_ok());
    assert!(test_key(p, "limit-key").await.is_ok(), "the provider knows the key, it is only busy");
    let e = test_key(p, "bad-key").await.unwrap_err();
    assert!(e.contains("refused the key"), "{e}");
}

// ---------------------------------------------------------------- the MCP app through builtin::handle

#[tokio::test]
async fn the_app_lists_two_read_tools_and_answers_a_search_with_the_data_line_first() {
    let (app, dir) = test_app(false);
    let b = bot(&app, "Searcher", None);
    let list = rpc(&app, &b, "tools/list", json!({})).await;
    let names: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["search_web", "fetch_page"]);
    assert!(tools().iter().all(|t| t.level == Level::Read && !t.paid), "both tools are free reads");
    assert_eq!(crate::builtin::level_of(ID, "search_web"), Level::Read);
    assert_eq!(crate::builtin::level_of(ID, "nope"), Level::Change);

    // No key yet: a plain error, nothing is searched.
    let (err, t) = tool(&app, &b, "search_web", json!({ "query": "nokey query" })).await;
    assert!(err && t.contains("no key saved"), "{t}");
    assert!(seen("/brave/res/v1/web/search", "nokey").is_empty());

    app.plugins.set_service_key("search-brave", &format!("{SECRET}-b")).unwrap();
    let (err, t) = tool(&app, &b, "search_web", json!({ "query": "handle query alpha", "count": 2, "freshness": "week" })).await;
    assert!(!err, "{t}");
    assert!(t.starts_with(DATA_NOTE), "the data line comes first: {t}");
    assert!(t.contains("1. Brave One") && t.contains("https://example.com/brave1") && t.contains("Date: 2026-11-20") && t.contains("2. Brave Two"), "{t}");
    assert!(!t.contains(SECRET), "the key is never in an answer");
    let s = &seen("/brave/res/v1/web/search", "handle%20query%20alpha")[0];
    assert!(s.query.contains("count=2") && s.query.contains("freshness=pw"));

    // Bad arguments.
    for args in [json!({}), json!({ "query": "  " }), json!({ "query": "x".repeat(401) }), json!({ "query": "ok", "freshness": "decade" })] {
        let (err, t) = tool(&app, &b, "search_web", args.clone()).await;
        assert!(err && !t.is_empty(), "{args}: {t}");
    }
    // An unknown tool is a protocol error, not a crash.
    let v = rpc(&app, &b, "tools/call", json!({ "name": "send_email", "arguments": {} })).await;
    assert_eq!(v["error"]["code"], -32602);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn the_provider_in_use_is_the_one_chosen_else_the_first_saved_and_the_key_never_leaks() {
    let (app, dir) = test_app(false);
    let b = bot(&app, "Chooser", None);
    let crate_set = |k: &str, v: &str| crate::features::settings::set(&app, k, v);
    // Exa saved first, then Tavily: with no choice, Exa answers.
    app.plugins.set_service_key("search-exa", &format!("{SECRET}-exa2")).unwrap();
    app.plugins.set_service_key("search-tavily", &format!("{SECRET}-tav2")).unwrap();
    crate_set(SETTING_ORDER, "exa,tavily");
    assert_eq!(active(&app).unwrap().id, "exa");
    let (err, t) = tool(&app, &b, "search_web", json!({ "query": "order query alpha" })).await;
    assert!(!err && t.contains("Exa One") && t.contains("Exa key"), "{t}");
    assert!(!seen("/exa/search", "order query alpha").is_empty() && seen("/tavily/search", "order query alpha").is_empty());
    // The owner chooses Tavily.
    crate_set(SETTING_CHOSEN, "tavily");
    let (_, t) = tool(&app, &b, "search_web", json!({ "query": "choice query alpha" })).await;
    assert!(t.contains("Tavily One"), "{t}");
    // A choice that has no key falls back to the saved order.
    crate_set(SETTING_CHOSEN, "brave");
    assert_eq!(active(&app).unwrap().id, "exa");
    // The one that answers is the user's own: an unusable key says so, in plain words, without the key.
    app.plugins.set_service_key("search-exa", &format!("bad-{SECRET}")).unwrap();
    let (err, t) = tool(&app, &b, "search_web", json!({ "query": "fail query alpha" })).await;
    assert!(err && t.contains("refused the key") && t.contains("Tell the owner") && !t.contains(SECRET), "{t}");
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn a_bot_that_searches_too_often_is_slowed_down() {
    let who = format!("bot-{}", crate::short_id());
    for _ in 0..60 {
        assert!(allow(&who, "search", 60).is_ok());
    }
    assert!(allow(&who, "search", 60).unwrap_err().contains("Too many"));
    assert!(allow(&format!("{who}-other"), "search", 60).is_ok(), "another Bot is not slowed");
}

// ---------------------------------------------------------------- fetch_page

#[tokio::test]
async fn a_page_is_read_as_plain_text_without_scripts_menus_or_footers() {
    let base = fake_base();
    let t = fetch_page(&format!("{base}/page/html"), true).await.unwrap();
    assert!(t.starts_with("Fake & Page\n\nBig news"), "{t:?}");
    assert!(t.contains("First paragraph with bold & text.") && t.contains("Second paragraph."), "{t}");
    for gone in ["secret", "Menu Home", "Footer stuff", "<p>", ".x{}"] {
        assert!(!t.contains(gone), "{gone} in {t}");
    }
    // A redirect inside the same server is followed; JSON comes back as it is.
    assert!(fetch_page(&format!("{base}/page/redirect"), true).await.unwrap().contains("Big news"));
    assert_eq!(fetch_page(&format!("{base}/page/json"), true).await.unwrap(), "{\"a\":1}");
}

#[tokio::test]
async fn a_page_is_cut_when_long_and_refused_when_not_text_or_missing() {
    let base = fake_base();
    let t = fetch_page(&format!("{base}/page/big"), true).await.unwrap();
    assert!(t.chars().count() < MAX_PAGE_CHARS + 100 && t.ends_with("the rest was cut.]"), "{}", t.chars().count());
    assert!(fetch_page(&format!("{base}/page/image"), true).await.unwrap_err().contains("not text"));
    assert!(fetch_page(&format!("{base}/page/missing"), true).await.unwrap_err().contains("404"));
    assert!(fetch_page(&format!("{base}/page/redirect-loop"), true).await.unwrap_err().contains("too many times"));
}

#[tokio::test]
async fn only_public_https_pages_are_opened_never_this_computer_or_a_private_network() {
    let base = fake_base();
    // Without the test switch, the fake server itself is refused (it is on this computer, and plain http).
    for u in [
        format!("{base}/page/html"), "http://example.com/".into(), "https://localhost/".into(), "https://127.0.0.1/".into(), "https://10.0.0.1/".into(),
        "https://192.168.1.5/x".into(), "https://169.254.169.254/latest/meta-data".into(), "https://[::1]/".into(), "https://user:pw@example.com/".into(),
        "https://printer.local/".into(), "https://intranet.internal/".into(), "https://0x7f.1/".into(), "ftp://example.com/a".into(), "file:///etc/passwd".into(), "javascript:alert(1)".into(),
    ] {
        let e = fetch_page(&u, false).await.unwrap_err();
        assert!(e.contains("not a public https page"), "{u}: {e}");
    }
    // A public-looking page that redirects to a private address is stopped at the redirect.
    let e = fetch_page(&format!("{base}/page/redirect-private"), true).await.unwrap_err();
    assert!(e.contains("not a public https page"), "{e}");
    // The tool says the same through the app.
    let (app, dir) = test_app(false);
    let b = bot(&app, "Reader", None);
    let (err, t) = tool(&app, &b, "fetch_page", json!({ "url": "https://127.0.0.1/admin" })).await;
    assert!(err && t.contains("not a public https page"), "{t}");
    let (err, _) = tool(&app, &b, "fetch_page", json!({})).await;
    assert!(err);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn page_text_handles_odd_html_without_crashing() {
    assert_eq!(html_to_text(""), "");
    assert_eq!(html_to_text("plain words"), "plain words");
    assert_eq!(html_to_text("<p>a</p><p>b &lt;c&gt; &#65;&#x42;</p>"), "a\n\nb <c> AB");
    assert_eq!(html_to_text("<script>never</script>kept<!-- hidden -->"), "kept");
    // Broken markup: an open tag at the end, an open script with no end, a lone ampersand.
    assert_eq!(html_to_text("text <b"), "text");
    assert_eq!(html_to_text("x<script>y"), "x");
    assert_eq!(html_to_text("fish & chips &bogus; &amp"), "fish & chips &bogus; &amp");
    assert_eq!(strip_tags("a <b>bold</b> &amp; c"), "a  bold  & c");
}
