//! Tests for web search: the address guard, text extraction, result parsing and who may call what.

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::path::PathBuf;

fn ip(s: &str) -> IpAddr {
    s.parse().unwrap()
}

#[test]
fn internal_addresses_are_blocked() {
    for a in ["127.0.0.1", "10.0.0.5", "192.168.1.1", "172.16.0.9", "169.254.169.254", "100.100.1.1", "0.0.0.0", "::1", "fd00::1", "fe80::1", "::ffff:127.0.0.1", "::ffff:10.1.1.1"] {
        assert!(blocked_ip(ip(a)), "{a} should be blocked");
    }
    for a in ["8.8.8.8", "93.184.216.34", "2606:4700:4700::1111"] {
        assert!(!blocked_ip(ip(a)), "{a} should be allowed");
    }
}

#[test]
fn urls_are_checked() {
    assert_eq!(parse_target("https://Example.com/a?b=1").unwrap().host_str(), Some("example.com"));
    assert_eq!(parse_target("http://example.com:8080/x").unwrap().port_or_known_default(), Some(8080));
    for bad in ["file:///etc/passwd", "ftp://example.com", "https://user:pw@example.com/", "https://example.com:22/", "not a url"] {
        assert!(parse_target(bad).is_err(), "{bad}");
    }
}

/// What is checked must be what is visited: odd spellings are turned into the real host BEFORE the check.
#[tokio::test]
async fn odd_spellings_cannot_hide_an_internal_host() {
    for u in [
        "http://127.0.0.1\\.x.attacker.com/",
        "http://\u{FF11}\u{FF12}\u{FF17}.\u{FF10}.\u{FF10}.\u{FF11}/",
        "http://0x7f.0.0.1/",
        "http://2130706433/",
        "http://[::ffff:127.0.0.1]/",
        "http://[::1]/",
        "http://[64:ff9b::7f00:1]/",
        "http://[2002:7f00:1::]/",
        "http://[::127.0.0.1]/",
    ] {
        let r = match parse_target(u) {
            Err(e) => Err(e),
            Ok(p) => resolve_safe(&p).await.map(|_| ()),
        };
        assert!(r.is_err(), "{u} must be refused");
    }
    // The parsed host is what gets checked and sent.
    assert_eq!(parse_target("http://127.0.0.1\\.x.attacker.com/").unwrap().host_str(), Some("127.0.0.1"));
}

#[tokio::test]
async fn internal_hosts_are_refused_before_any_request() {
    for u in ["http://localhost/", "http://127.0.0.1/", "http://169.254.169.254/latest/meta-data/", "http://[::1]/", "http://100.64.0.1/", "http://box.internal/"] {
        let r = fetch_safe(u, "*/*").await;
        assert!(r.is_err(), "{u} must be refused");
    }
}

#[test]
fn page_text_survives_letters_that_change_length_when_lowercased() {
    for h in ["<p>\u{130}stanbul</p><p>Merhaba <b>d\u{FC}nya</b></p>", "<p>\u{212A}\u{212A}\u{212A}<b>bold</b> tail</p>", "<p>\u{130}\u{130}<b>bold</b> x</p><script>bad()</script>"] {
        let (_, text) = html_to_text(h);
        assert!(!text.contains("p>") && !text.contains("bad()"), "{text}");
    }
    assert!(html_to_text("<p>\u{130}stanbul</p>").1.contains("stanbul"));
}

#[test]
fn page_text_drops_scripts_and_keeps_words() {
    let html = "<html><head><title>Hello &amp; welcome</title><style>p{}</style></head><body><nav>menu</nav><script>alert(1)</script><h1>Big</h1><p>One  two<br>three</p><ul><li>a</li><li>b</li></ul><!-- hidden --></body></html>";
    let (title, text) = html_to_text(html);
    assert_eq!(title, "Hello & welcome");
    assert!(text.contains("# Big") && text.contains("One two") && text.contains("- a"));
    assert!(!text.contains("alert") && !text.contains("menu") && !text.contains("hidden"));
}

#[test]
fn duckduckgo_results_parse() {
    let html = r#"<div class="result"><a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Fa%3Fx%3D1&amp;rut=abc">Example <b>one</b></a><a class="result__snippet" href="x">A snippet here</a></div>"#;
    let h = parse_ddg(html, 5);
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].url, "https://example.com/a?x=1");
    assert_eq!(h[0].title, "Example one");
    assert_eq!(h[0].snippet, "A snippet here");
}

#[test]
fn social_networks_map_to_site_filters() {
    assert_eq!(social_filter("linkedin"), Some("site:linkedin.com"));
    assert!(social_filter("x").unwrap().contains("x.com"));
    assert!(social_filter("myspace").is_none());
}

struct W {
    app: std::sync::Arc<App>,
    dir: PathBuf,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world() -> W {
    let dir = std::env::temp_dir().join(format!("web-test-{}-{}", std::process::id(), crate::short_id()));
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
    W { app, dir }
}

#[tokio::test]
async fn a_bot_cannot_change_settings_or_keys() {
    let w = world();
    let st = State(w.app.clone());
    assert!(get_settings(st.clone(), Extension(Caller::Bot)).await.is_err());
    assert!(put_settings(st.clone(), Extension(Caller::Bot), Json(json!({ "enabled": false }))).await.is_err());
    assert!(put_key(st.clone(), Extension(Caller::Bot), Json(json!({ "engine": "brave", "key": "abc123abc123abc123" }))).await.is_err());
    assert!(delete_key(st.clone(), Extension(Caller::Bot), Json(json!({ "engine": "brave" }))).await.is_err());
    assert!(settings::get(&w.app, "web_enabled").as_deref() != Some("0"));
    // The user can; a Bot sees only the short status, never keys.
    assert!(put_settings(st.clone(), Extension(Caller::User), Json(json!({ "cap_paid": 7 }))).await.is_ok());
    let bot_view = status_route(st.clone(), Extension(Caller::Bot)).await.unwrap().0;
    assert!(bot_view.get("keys").is_none() && bot_view["enabled"] == true);
}

#[tokio::test]
async fn settings_are_checked() {
    let w = world();
    let st = State(w.app.clone());
    assert!(put_settings(st.clone(), Extension(Caller::User), Json(json!({ "searxng": "ftp://x" }))).await.is_err());
    assert!(put_settings(st.clone(), Extension(Caller::User), Json(json!({ "cap_paid": -1 }))).await.is_err());
    assert!(put_key(st.clone(), Extension(Caller::User), Json(json!({ "engine": "nope", "key": "abc123abc123abc123" }))).await.is_err());
    let ok = put_settings(st, Extension(Caller::User), Json(json!({ "searxng": "http://127.0.0.1:8080/", "enabled": true }))).await.unwrap().0;
    assert_eq!(ok["searxng"], "http://127.0.0.1:8080");
    assert_eq!(ok["engines"][0], "searxng");
}

#[tokio::test]
async fn bots_calls_need_a_known_bot_and_the_switch() {
    let w = world();
    let st = State(w.app.clone());
    // Unknown Bot name.
    assert!(search_route(st.clone(), Json(json!({ "from": "nobody", "q": "x" }))).await.is_err());
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    // A private address never reaches the network.
    let r = read_route(st.clone(), Json(json!({ "from": bot.id, "url": "http://169.254.169.254/latest/" }))).await;
    assert!(r.is_err());
    // Switched off: refused with a plain reason.
    settings::set(&w.app, "web_enabled", "0");
    let e = search_route(st.clone(), Json(json!({ "from": bot.id, "q": "x" }))).await.err().unwrap();
    assert!(e.1.contains("switched off"));
    assert!(w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM web_log", [], |r| r.get::<_, i64>(0))).unwrap() == 0);
}

#[tokio::test]
async fn the_paid_cap_is_a_real_day_and_slots_are_taken_one_at_a_time() {
    let w = world();
    settings::set(&w.app, "web_cap_paid", "3");
    log(&w.app, "b", "search", "duckduckgo", false);
    // A paid call from an hour ago still counts today.
    w.app.db.with(|c| c.execute("INSERT INTO web_log (at, bot_id, kind, engine, paid) VALUES (?, 'b', 'search', 'brave', 1)", [crate::db::now() - 3_600_000]).unwrap());
    assert_eq!(paid_today(&w.app), 1);
    assert!(reserve_paid(&w.app, "b", "search", "brave"));
    assert!(reserve_paid(&w.app, "b", "read", "firecrawl"));
    assert!(!reserve_paid(&w.app, "b", "search", "tavily"), "the 4th paid call must be refused");
    assert_eq!(paid_today(&w.app), 3);
    // A paid call from two days ago does not count.
    w.app.db.with(|c| c.execute("UPDATE web_log SET at = at - 172800000 WHERE paid = 1 AND id = (SELECT MIN(id) FROM web_log WHERE paid = 1)", []).unwrap());
    assert_eq!(paid_today(&w.app), 2);
}

#[tokio::test]
async fn a_bot_that_loops_is_slowed_down() {
    let w = world();
    for _ in 0..30 {
        log(&w.app, "loopy", "search", "duckduckgo", false);
    }
    assert!(too_fast(&w.app, "loopy"));
    assert!(!too_fast(&w.app, "calm"));
}

#[test]
fn more_ipv6_forms_are_blocked() {
    for a in ["64:ff9b::7f00:1", "2002:7f00:1::", "::7f00:1", "fec0::1", "2001:0:4136:e378:8000:63bf:3fff:fdd2"] {
        assert!(blocked_ip(ip(a)), "{a}");
    }
}

// ---------------------------------------------------------------------------
// The site crawler

use super::crawl::{links_of, memory_mb, peak_mb, plan, robots_disallow, rule_matches};

#[test]
fn the_crawler_shrinks_to_the_server() {
    assert_eq!(plan(2048, 900, 40), (15, 1)); // 4 GB or less: one at a time, at most 15
    assert_eq!(plan(4096, 3000, 40), (15, 1));
    assert_eq!(plan(8192, 300, 40), (1, 1)); // very tight: a single page
    assert_eq!(plan(8192, 1500, 40), (30, 2));
    assert_eq!(plan(16384, 8000, 40), (40, 2)); // never more than 2 at once to one site
    assert_eq!(plan(16384, 8000, 0), (1, 2));
}

#[test]
fn robots_rules_are_read() {
    let r = "User-agent: *\nDisallow: /private\nDisallow: /a/*\n\nUser-agent: vectobots\nDisallow: /only-us\n";
    assert_eq!(robots_disallow(r), vec!["/only-us".to_string()]);
    assert_eq!(robots_disallow("User-agent: *\nDisallow: /private # note\nDisallow:\n"), vec!["/private".to_string()]);
    assert!(robots_disallow("").is_empty());
}

#[test]
fn links_stay_on_the_site() {
    let base = reqwest::Url::parse("https://a.com/dir/page").unwrap();
    let html = r##"<a href="/x">x</a> <a href='y#frag'>y</a> <a href="https://b.com/z">other</a> <a href="/file.pdf">f</a> <a href="/login">l</a> <a href="mailto:a@a.com">m</a> <a class="k" href=/z?a=1&amp;b=2>z</a>"##;
    let got: Vec<String> = links_of(&base, html).iter().map(|u| u.to_string()).collect();
    assert_eq!(got, vec!["https://a.com/x", "https://a.com/dir/y", "https://a.com/z?a=1&b=2"]);
}

#[test]
fn robots_rules_match_like_the_standard_says() {
    assert!(rule_matches("/private", "/private/x"));
    assert!(!rule_matches("/private", "/public"));
    assert!(rule_matches("/*?replytocom", "/post/1?replytocom=5"));
    assert!(rule_matches("/*/private/", "/a/b/private/x"));
    assert!(rule_matches("/search?q=", "/search?q=cats"));
    assert!(rule_matches("/*.pdf$", "/a/b.pdf"));
    assert!(!rule_matches("/*.pdf$", "/a/b.pdf?x=1"));
    assert!(rule_matches("/*.pdf$", "/a.pdf/b.pdf"));
    assert!(rule_matches("/exact$", "/exact") && !rule_matches("/exact$", "/exact/more"));
    assert_eq!(robots_disallow("\u{feff}User-agent: VectoBots/1.0\nDisallow: /x\n"), vec!["/x".to_string()]);
}

#[derive(Clone)]
enum Mode {
    Normal,
    Thin,
    /// "/go" redirects to this address.
    Leaves(String),
}

/// A tiny local site. Counts every request it gets.
async fn serve_site(ip: &str, mode: Mode, hits: std::sync::Arc<std::sync::atomic::AtomicUsize>) -> u16 {
    let l = tokio::net::TcpListener::bind(format!("{ip}:0")).await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        loop {
            let Ok((mut s, _)) = l.accept().await else { return };
            let (mode, hits) = (mode.clone(), hits.clone());
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let path = req.split_whitespace().nth(1).unwrap_or("/").to_string();
                hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let words = "Real words about the topic of this page, written out so it is long enough to count as text. ".repeat(8);
                let thin = matches!(mode, Mode::Thin) && path != "/";
                let (status, ctype, body) = if path == "/robots.txt" {
                    ("200 OK", "text/plain", "User-agent: *\nDisallow: /private\n".to_string())
                } else if path == "/go" {
                    ("302 Found", "text/html", String::new())
                } else if path == "/" {
                    let mut links: String = (1..=60).map(|i| format!("<a href=\"/p{i}\">Page {i}</a> ")).collect();
                    if matches!(mode, Mode::Thin) {
                        links = (1..=400).map(|i| format!("<a href=\"/t{i}\">t</a> ")).collect();
                    }
                    ("200 OK", "text/html", format!("<html><head><title>Home</title></head><body><h1>Home</h1><p>{words}</p><a href=\"/go\">out</a><a href=\"/private/secret\">no</a>{links}</body></html>"))
                } else {
                    ("200 OK", "text/html", format!("<html><head><title>{path}</title></head><body><p>{}</p><a href=\"/\">home</a></body></html>", if thin { "tiny" } else { &words }))
                };
                let loc = if let Mode::Leaves(to) = &mode { if path == "/go" { format!("location: {to}\r\n") } else { String::new() } } else { String::new() };
                let resp = format!("HTTP/1.1 {status}\r\ncontent-type: {ctype}\r\n{loc}content-length: {}\r\nconnection: close\r\n\r\n{body}", body.len());
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    port
}

/// Another test may hold the server's one crawl slot for a moment: wait for it.
async fn crawl_retry(app: &std::sync::Arc<App>, url: &str, pages: usize) -> Result<String, String> {
    for _ in 0..50 {
        match super::crawl::crawl(app, "b", url, pages, 2).await {
            Err(e) if e.contains("Another site") => tokio::time::sleep(Duration::from_millis(200)).await,
            r => return r,
        }
    }
    Err("slot never freed".into())
}

/// The crawler scenarios run one after another: only one crawl may run on the server at a time.
#[tokio::test]
async fn the_crawler_is_polite_stays_on_its_site_and_reports_memory() {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    TEST_LOOPBACK.with(|c| c.set(true));
    let w = world();
    let (total, avail) = memory_mb();
    let (cap, conc) = plan(total, avail, 40);

    // 1. A normal site: reads pages, respects robots.txt, reports memory.
    let h1 = std::sync::Arc::new(AtomicUsize::new(0));
    let port = serve_site("127.0.0.1", Mode::Normal, h1.clone()).await;
    let before = peak_mb();
    let t0 = std::time::Instant::now();
    let out = crawl_retry(&w.app, &format!("http://127.0.0.1:{port}/"), 40).await.unwrap();
    println!("CRAWL: server {total} MB total, {avail} MB free -> up to {cap} pages, {conc} at once; took {:?}; peak memory of the program {} MB (was {} MB before)", t0.elapsed(), peak_mb(), before);
    assert!(out.contains("[1] Home"));
    assert!(!out.contains("/private/secret"), "robots.txt must be respected");
    let n = out.matches("\n[").count();
    assert!(n >= 2 && n <= cap + 1, "read {n} pages, cap {cap}");

    // 2. Thin pages don't count as pages, but the number of requests is still capped.
    let h2 = std::sync::Arc::new(AtomicUsize::new(0));
    let port = serve_site("127.0.0.1", Mode::Thin, h2.clone()).await;
    let _ = crawl_retry(&w.app, &format!("http://127.0.0.1:{port}/"), 15).await;
    let asked = h2.load(SeqCst);
    assert!(asked <= 2 * 15 + 5 + 2, "{asked} requests for 15 pages");

    // 3. A link that redirects to another site: that site is never read, and its robots.txt is never needed.
    let hb = std::sync::Arc::new(AtomicUsize::new(0));
    let port_b = serve_site("127.0.0.2", Mode::Normal, hb.clone()).await;
    let ha = std::sync::Arc::new(AtomicUsize::new(0));
    let port_a = serve_site("127.0.0.1", Mode::Leaves(format!("http://127.0.0.2:{port_b}/")), ha).await;
    let out = crawl_retry(&w.app, &format!("http://127.0.0.1:{port_a}/"), 20).await.unwrap();
    assert!(!out.contains("127.0.0.2"), "pages of another site must not be cited");
    assert_eq!(hb.load(SeqCst), 1, "the other site may be asked once (the redirect) and must not be crawled");
    assert!(out.contains(&format!("127.0.0.1:{port_a}")));
    TEST_LOOPBACK.with(|c| c.set(false));
}

#[tokio::test]
async fn the_crawl_route_refuses_unknown_bots_internal_addresses_and_the_switch() {
    let w = world();
    let st = State(w.app.clone());
    assert!(crawl_route(st.clone(), Json(json!({ "from": "nobody", "url": "https://example.com" }))).await.is_err());
    let bot = w.app.db.create_bot("Anchor", "#fff", "visor", "none", None, true);
    assert!(crawl_route(st.clone(), Json(json!({ "from": bot.id, "url": "http://169.254.169.254/" }))).await.is_err());
    settings::set(&w.app, "web_enabled", "0");
    let e = crawl_route(st, Json(json!({ "from": bot.id, "url": "https://example.com" }))).await.err().unwrap();
    assert!(e.1.contains("switched off"));
}

#[test]
fn a_proxy_address_must_look_like_one() {
    for ok in ["http://user:pw@geo.example.com:12321", "https://h.example.com:8000"] {
        assert!(valid_proxy(ok), "{ok}");
    }
    for bad in ["geo.example.com:12321", "ftp://h:21", "http://nohost", "http://user:pw@host", "javascript:alert(1)", ""] {
        assert!(!valid_proxy(bad), "{bad}");
    }
}

#[test]
fn only_refusals_trigger_the_proxy() {
    assert!(blocked_like("The site answered with an error (403)."));
    assert!(!blocked_like("The site answered with an error (429)."));
    assert!(!blocked_like("The site answered with an error (401)."));
    assert!(blocked_like("Could not reach the site."));
    assert!(!blocked_like("The site answered with an error (404)."));
    assert!(!blocked_like("That address is inside the server's network, so it can't be read."));
}

#[tokio::test]
async fn the_proxy_is_used_only_with_a_key_and_counts_toward_the_limit() {
    let w = world();
    // No proxy added: a blocked page is just an error and nothing is spent.
    let r = fetch_via_proxy(&w.app, "b", "https://example.com/", "*/*").await;
    assert!(r.is_err());
    assert_eq!(paid_today(&w.app), 0);
    // The paid-limit slot is taken before the proxy is used (checked through reserve_paid's cap).
    settings::set(&w.app, "web_cap_paid", "0");
    assert!(!reserve_paid(&w.app, "b", "read", "proxy"));
}

#[tokio::test]
async fn a_bot_cannot_set_or_see_the_proxy() {
    let w = world();
    let st = State(w.app.clone());
    assert!(put_key(st.clone(), Extension(Caller::Bot), Json(json!({ "engine": "proxy", "key": "http://u:p@h.example.com:80" }))).await.is_err());
    let user = put_key(st.clone(), Extension(Caller::User), Json(json!({ "engine": "proxy", "key": "not a proxy" }))).await;
    assert!(user.is_err());
    let bot_view = status_route(st, Extension(Caller::Bot)).await.unwrap().0.to_string();
    assert!(!bot_view.contains("proxy"));
}

#[test]
fn bing_results_parse_and_unwrap_the_redirect() {
    // "https://code.claude.com/docs/en/overview" wrapped the way Bing wraps it.
    let html = r#"<ol><li class="b_algo"><h2><a href="https://www.bing.com/ck/a?!&amp;&amp;p=1&amp;u=a1aHR0cHM6Ly9jb2RlLmNsYXVkZS5jb20vZG9jcy9lbi9vdmVydmlldw&amp;ntb=1">Claude Code <b>overview</b></a></h2><div class="b_caption"><p>Terminal agent for coding.</p></div></li><li class="b_algo"><h2><a href="https://example.org/x">Plain</a></h2></li></ol>"#;
    let h = parse_bing(html, 5);
    assert_eq!(h.len(), 2);
    assert_eq!(h[0].url, "https://code.claude.com/docs/en/overview");
    assert_eq!(h[0].title, "Claude Code overview");
    assert_eq!(h[0].snippet, "Terminal agent for coding.");
    assert_eq!(h[1].url, "https://example.org/x");
    assert_eq!(parse_bing(html, 1).len(), 1);
}

#[test]
fn bing_undecodable_redirects_are_dropped() {
    let html = r#"<li class="b_algo"><h2><a href="https://www.bing.com/ck/a?!&amp;p=1&amp;u=zzz">Wrapped</a></h2><p>x</p></li>"#;
    assert!(parse_bing(html, 5).is_empty());
}

#[test]
fn proxy_only_after_every_free_engine_failed_and_one_refused() {
    assert!(!use_proxy_now(false, true), "nothing refused: no proxy");
    assert!(!use_proxy_now(true, false), "no proxy saved");
    assert!(use_proxy_now(true, true));
}
