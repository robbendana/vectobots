//! Local models: an Ollama (or any Anthropic-compatible) server the owner points a Bot at.
//!
//! The address is chosen in the app and kept in the settings table (`local_model_url`). It is not a
//! secret. An optional key is kept like any other app key. Claude Code speaks the Anthropic Messages
//! API, which recent Ollama versions offer at the plain address (no /v1). An endpoint that only speaks
//! OpenAI chat-completions needs an Anthropic-compatible adapter in front; botd does not translate.
//!
//! Who may call the routes: the owner only. A Bot's token gets 403 on all of them, so a Bot cannot set
//! the address or key. (A Bot can still switch itself onto the local provider through PATCH /api/bots/<id>,
//! as it could before; it cannot choose where that provider points.)
//! To leave it out: remove the "local" entry in providers.rs, the routes in main.rs and this file.

use crate::runner::App;
use crate::{ApiError, Caller, bad};
use axum::extract::State;
use axum::{Extension, Json};
use serde_json::{Value, json};
use std::net::IpAddr;
use std::sync::{Arc, RwLock};

pub const KEY_NAME: &str = "local_api_key";
pub const URL_SETTING: &str = "local_model_url";
const NAMES_SETTING: &str = "local_model_names";

static URL: RwLock<Option<String>> = RwLock::new(None);
static NAMES: RwLock<Vec<String>> = RwLock::new(Vec::new());

/// The saved address, if any.
pub fn url() -> Option<String> {
    URL.read().ok().and_then(|u| u.clone())
}

/// Model names found by the last test of the saved address.
pub fn names() -> Vec<String> {
    NAMES.read().map(|n| n.clone()).unwrap_or_default()
}

/// Loads the saved address at startup. A stored address that no longer passes the checks is ignored.
pub fn init(app: &App) {
    let url = crate::features::settings::get(app, URL_SETTING).and_then(|u| check_url(&u).ok());
    let names: Vec<String> = clean_names(crate::features::settings::get(app, NAMES_SETTING).and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok()).unwrap_or_default());
    *URL.write().unwrap() = url;
    *NAMES.write().unwrap() = names;
}

fn blocked_v4(v: std::net::Ipv4Addr) -> bool {
    let o = v.octets();
    (o[0] == 169 && o[1] == 254) || o == [100, 100, 100, 200] // cloud metadata (link-local range, Alibaba)
}

fn blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => blocked_v4(v),
        IpAddr::V6(v) => {
            (v.segments()[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || v == "fd00:ec2::254".parse::<std::net::Ipv6Addr>().unwrap()
                || crate::features::feed_pics::v6_embedded_v4(v).is_some_and(blocked_v4)
        }
    }
}

/// Only these names are kept from a model list: at most this many, each this long, with no control characters.
const MAX_NAMES: usize = 200;
const MAX_NAME_LEN: usize = 200;

pub fn clean_names<I: IntoIterator<Item = String>>(names: I) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in names {
        if n.trim().is_empty() || n.chars().count() > MAX_NAME_LEN || n.chars().any(char::is_control) || out.contains(&n) {
            continue;
        }
        out.push(n);
        if out.len() >= MAX_NAMES {
            break;
        }
    }
    out
}

/// True when runs on this address cost nothing: this computer, a home or office network, a tailnet
/// (100.64.0.0/10) or a .local name. Any other address could be a paid cloud, so its cost is not claimed to be $0.
pub fn is_free_host(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    let h = u.host_str().unwrap_or("").trim_start_matches('[').trim_end_matches(']').to_lowercase();
    if h == "localhost" || h.ends_with(".localhost") || h.ends_with(".local") {
        return true;
    }
    match h.parse::<IpAddr>() {
        Ok(IpAddr::V4(v)) => v.is_loopback() || v.is_private() || (v.octets()[0] == 100 && (64..128).contains(&v.octets()[1])),
        Ok(IpAddr::V6(v)) => v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00,
        Err(_) => false,
    }
}

/// The host and port of an address, for noticing that the host changed.
fn host_of(url: &str) -> Option<String> {
    let u = reqwest::Url::parse(url).ok()?;
    Some(format!("{}:{}", u.host_str()?.to_lowercase(), u.port_or_known_default()?))
}

/// Checks an address typed by the owner and returns it in a clean form (no trailing slash).
/// Only http and https; no user name or password in it; never the cloud metadata addresses (169.254.0.0/16, 100.100.100.200) or IPv6 link-local.
/// localhost, home network and tailnet addresses are fine.
pub fn check_url(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 300 {
        return Err("Type the address first, like http://localhost:11434".into());
    }
    let u = reqwest::Url::parse(raw).map_err(|_| "That doesn't look like an address. Try http://localhost:11434".to_string())?;
    if !matches!(u.scheme(), "http" | "https") {
        return Err("The address must start with http:// or https://".into());
    }
    if !u.username().is_empty() || u.password().is_some() {
        return Err("Don't put a name or password in the address. Use the key field instead.".into());
    }
    if u.query().is_some() || u.fragment().is_some() {
        return Err("The address should be only the server, without ? or #.".into());
    }
    let host = u.host_str().ok_or("That address has no computer name in it.")?;
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if host.eq_ignore_ascii_case("metadata.google.internal") || bare.parse::<IpAddr>().is_ok_and(blocked_ip) {
        return Err("That address is not allowed (it is a cloud-internal address).".into());
    }
    Ok(u.as_str().trim_end_matches('/').to_string())
}

/// A name in the address is looked up, and refused if it points into the blocked range or can't be looked up at all.
pub async fn check_resolved(url: &str) -> Result<(), String> {
    let u = reqwest::Url::parse(url).map_err(|_| "Bad address.".to_string())?;
    let host = u.host_str().unwrap_or("").to_string();
    if host.parse::<IpAddr>().is_ok() || host.starts_with('[') {
        return Ok(());
    }
    let port = u.port_or_known_default().unwrap_or(80);
    let Ok(addrs) = tokio::net::lookup_host((host.as_str(), port)).await else {
        return Err("Couldn't find that computer name. Check the address.".into());
    };
    let addrs: Vec<_> = addrs.collect();
    if addrs.is_empty() || addrs.iter().any(|a| blocked_ip(a.ip())) {
        return Err("That address points to a cloud-internal address, which is not allowed.".into());
    }
    Ok(())
}

/// True when the address is this same computer (so the server's RAM is the model's RAM).
pub fn is_this_machine(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    let h = u.host_str().unwrap_or("").trim_start_matches('[').trim_end_matches(']').to_lowercase();
    h == "localhost" || h.ends_with(".localhost") || h.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Verdict {
    Fits,
    Tight,
    WillNot,
}

impl Verdict {
    pub fn key(self) -> &'static str {
        match self {
            Verdict::Fits => "fits",
            Verdict::Tight => "tight",
            Verdict::WillNot => "wont",
        }
    }
}

/// The rule: the model needs its size times 1.3. It fits comfortably when that is within the free RAM,
/// is tight when it is within the total RAM, and will not fit beyond that. All numbers in bytes.
pub fn ram_verdict(model_bytes: u64, total_bytes: u64, available_bytes: u64) -> Verdict {
    let need = model_bytes as f64 * 1.3;
    if need <= available_bytes as f64 {
        Verdict::Fits
    } else if need <= total_bytes as f64 {
        Verdict::Tight
    } else {
        Verdict::WillNot
    }
}

/// (total, available) in bytes from the text of /proc/meminfo.
pub fn parse_meminfo(text: &str) -> Option<(u64, u64)> {
    let kb = |name: &str| -> Option<u64> {
        let line = text.lines().find(|l| l.starts_with(name))?;
        line.split_whitespace().nth(1)?.parse::<u64>().ok().map(|v| v * 1024)
    };
    Some((kb("MemTotal:")?, kb("MemAvailable:")?))
}

fn read_ram() -> Option<(u64, u64)> {
    parse_meminfo(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

type Found = (&'static str, Vec<(String, Option<u64>)>);

/// Pulls model names (and sizes, for Ollama) out of an answer.
pub fn parse_models(body: &Value) -> Option<Found> {
    if let Some(list) = body["models"].as_array() {
        let out = list.iter().filter_map(|m| Some((m["name"].as_str().or(m["model"].as_str())?.to_string(), m["size"].as_u64()))).collect();
        return Some(("ollama", out));
    }
    if let Some(list) = body["data"].as_array() {
        let out = list.iter().filter_map(|m| Some((m["id"].as_str()?.to_string(), None))).collect();
        return Some(("openai", out));
    }
    None
}

async fn fetch(client: &reqwest::Client, url: &str, key: Option<&str>) -> Option<Value> {
    let mut r = client.get(url);
    if let Some(k) = key.filter(|k| !k.is_empty()) {
        r = r.bearer_auth(k);
    }
    let res = r.send().await.ok()?;
    if !res.status().is_success() || res.content_length().is_some_and(|n| n > 2_000_000) {
        return None;
    }
    let bytes = res.bytes().await.ok()?;
    if bytes.len() > 2_000_000 {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// The "will it fit" word for one model: only when the address is this computer (loopback), where this server's memory is the model's memory.
pub fn model_verdict(here: bool, size: Option<u64>, ram: Option<(u64, u64)>) -> Option<&'static str> {
    match (here, size, ram) {
        (true, Some(s), Some((total, avail))) => Some(ram_verdict(s, total, avail).key()),
        _ => None,
    }
}

/// Asks the endpoint for its models (Ollama /api/tags, else /v1/models) and checks each against this machine's RAM.
pub async fn test(url: &str, key: Option<&str>) -> Result<Value, String> {
    check_resolved(url).await?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| "Couldn't start the test.".to_string())?;
    let mut found = fetch(&client, &format!("{url}/api/tags"), key).await.as_ref().and_then(parse_models);
    if found.is_none() {
        found = fetch(&client, &format!("{url}/v1/models"), key).await.as_ref().and_then(parse_models);
    }
    let Some((kind, models)) = found else {
        return Err("Couldn't get a model list from that address. Check that the server is running and the address is right.".into());
    };
    let here = is_this_machine(url);
    let ram = read_ram();
    let ok: std::collections::HashSet<String> = clean_names(models.iter().map(|m| m.0.clone())).into_iter().collect();
    let list: Vec<Value> = models
        .iter()
        .filter(|(n, _)| ok.contains(n))
        .take(MAX_NAMES)
        .map(|(name, size)| {
            let verdict = model_verdict(here, *size, ram);
            json!({ "id": name, "label": name, "sizeBytes": size, "verdict": verdict })
        })
        .collect();
    // This server's memory says nothing about another machine: for any address that is not this computer there is no verdict and no memory figure.
    let ram = if here { ram } else { None };
    let ram_note = match ram {
        Some(_) => "here",
        None if here => "unknown",
        None => "elsewhere",
    };
    Ok(json!({
        "ok": true, "kind": kind, "models": list, "thisMachine": here, "ramNote": ram_note,
        "ram": ram.map(|(t, a)| json!({ "totalBytes": t, "availableBytes": a })),
        "needsAdapter": kind == "openai",
    }))
}

fn owner(caller: Caller) -> Result<(), ApiError> {
    if caller == Caller::User { Ok(()) } else { Err(ApiError(axum::http::StatusCode::FORBIDDEN, "Only the owner sets up local models".into())) }
}

fn view() -> Value {
    json!({ "url": url(), "hasKey": crate::providers::credential(KEY_NAME).is_some(), "keysInApp": crate::providers::keys_in_app(), "models": names() })
}

async fn done() -> Value {
    json!({ "ok": true, "local": view(), "providers": tokio::task::spawn_blocking(crate::provider_list).await.unwrap_or_default() })
}

/// GET /api/providers/local. Owner only.
pub async fn get_local(Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    owner(caller)?;
    Ok(Json(view()))
}

/// PUT /api/providers/local { url, key?, removeKey? }. Owner only. Checks the address, then saves it in settings.
pub async fn save_local(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    owner(caller)?;
    let url = check_url(v["url"].as_str().unwrap_or("")).map_err(bad)?;
    check_resolved(&url).await.map_err(bad)?;
    let key = v["key"].as_str().map(str::trim).filter(|k| !k.is_empty());
    // A new host must never get the old host's key, and its models are not the old host's models.
    let host_changed = host_of(&url) != self::url().as_deref().and_then(host_of);
    if host_changed {
        if key.is_none() {
            let _ = crate::providers::remove_named_key(KEY_NAME);
        }
        crate::features::settings::set(&app, NAMES_SETTING, "[]");
        NAMES.write().unwrap().clear();
    }
    if let Some(k) = key {
        let k = crate::providers::clean_key(k).map_err(bad)?;
        crate::providers::save_named_key(KEY_NAME, &k).map_err(bad)?;
    } else if v["removeKey"] == true {
        let _ = crate::providers::remove_named_key(KEY_NAME);
    }
    crate::features::settings::set(&app, URL_SETTING, &url);
    *URL.write().unwrap() = Some(url);
    Ok(Json(done().await))
}

/// DELETE /api/providers/local. Owner only. Forgets the address, the key and the model list.
pub async fn remove_local(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>) -> Result<Json<Value>, ApiError> {
    owner(caller)?;
    crate::features::settings::set(&app, URL_SETTING, "");
    crate::features::settings::set(&app, NAMES_SETTING, "[]");
    *URL.write().unwrap() = None;
    NAMES.write().unwrap().clear();
    let _ = crate::providers::remove_named_key(KEY_NAME);
    Ok(Json(done().await))
}

/// POST /api/providers/local/test { url?, key? }. Owner only. Reads the model list and saves nothing,
/// except the model names when the address is the saved one. Without a url it tests the saved one.
pub async fn test_local(State(app): State<Arc<App>>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    owner(caller)?;
    let url = match v["url"].as_str().map(str::trim).filter(|u| !u.is_empty()) {
        Some(u) => check_url(u).map_err(bad)?,
        None => self::url().ok_or_else(|| bad("Type the address first."))?,
    };
    let saved = Some(&url) == self::url().as_ref();
    let typed_key = v["key"].as_str().map(str::trim).filter(|k| !k.is_empty()).map(String::from);
    let key = typed_key.or_else(|| if saved { crate::providers::credential(KEY_NAME) } else { None });
    let out = test(&url, key.as_deref()).await.map_err(|e| ApiError(axum::http::StatusCode::BAD_GATEWAY, e))?;
    if saved {
        let names = clean_names(out["models"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(String::from)));
        crate::features::settings::set(&app, NAMES_SETTING, &serde_json::to_string(&names).unwrap_or_default());
        *NAMES.write().unwrap() = names;
    }
    Ok(Json(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::Config;
    use std::time::Duration;

    #[test]
    fn urls_are_checked() {
        assert_eq!(check_url("http://localhost:11434").unwrap(), "http://localhost:11434");
        assert_eq!(check_url(" http://localhost:11434/ ").unwrap(), "http://localhost:11434");
        assert!(check_url("http://192.168.1.20:11434").is_ok());
        assert!(check_url("http://100.101.102.103:11434").is_ok());
        assert!(check_url("https://my-box.tailnet.ts.net").is_ok());
        assert!(check_url("http://[::1]:11434").is_ok());
        assert!(check_url("http://169.253.1.1").is_ok());
        for bad in ["", "   ", "localhost:11434", "ftp://x.example", "file:///etc/passwd", "javascript:alert(1)", "http://", "not a url",
                    "http://user:pw@localhost:11434", "http://user@localhost", "http://localhost:11434?x=1", "http://localhost#a",
                    "http://169.254.169.254", "http://169.254.169.254/latest/meta-data", "http://169.254.0.1:80", "http://169.254.255.255",
                    "http://0xa9fea9fe", "http://2852039166", "http://[::ffff:169.254.169.254]", "http://[fd00:ec2::254]", "http://metadata.google.internal"] {
            assert!(check_url(bad).is_err(), "{bad} should be refused");
        }
    }

    const GB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn ram_verdict_follows_the_rule() {
        // fits when size * 1.3 <= available; tight when <= total; else will not fit
        assert_eq!(ram_verdict(4 * GB, 16 * GB, 10 * GB), Verdict::Fits);
        assert_eq!(ram_verdict(10 * GB, 16 * GB, 13 * GB), Verdict::Fits); // exactly 13
        assert_eq!(ram_verdict(10 * GB, 16 * GB, 12 * GB), Verdict::Tight); // 13 > 12 free, <= 16 total
        assert_eq!(ram_verdict(8 * GB, 16 * GB, 10 * GB), Verdict::Tight); // 10.4 > 10 free
        assert_eq!(ram_verdict(13 * GB, 16 * GB, 4 * GB), Verdict::WillNot); // 16.9 > 16 total
        assert_eq!(ram_verdict(1, 0, 0), Verdict::WillNot);
    }

    #[test]
    fn meminfo_is_read() {
        let t = "MemTotal:       16384000 kB\nMemFree:  100 kB\nMemAvailable:    8192000 kB\n";
        assert_eq!(parse_meminfo(t), Some((16384000 * 1024, 8192000 * 1024)));
        assert_eq!(parse_meminfo("nonsense"), None);
    }

    #[test]
    fn model_lists_are_read() {
        let o = json!({ "models": [{ "name": "llama3:8b", "size": 4_700_000_000u64 }, { "name": "tiny" }] });
        let (k, m) = parse_models(&o).unwrap();
        assert_eq!((k, m[0].1, m[1].1), ("ollama", Some(4_700_000_000), None));
        let (k, m) = parse_models(&json!({ "data": [{ "id": "gpt-x" }] })).unwrap();
        assert_eq!((k, m[0].0.as_str()), ("openai", "gpt-x"));
        assert!(parse_models(&json!({ "x": 1 })).is_none());
    }

    #[test]
    fn a_fit_verdict_shows_only_for_this_computer() {
        let ram = Some((16_u64 << 30, 12_u64 << 30));
        assert!(model_verdict(true, Some(2 << 30), ram).is_some());
        assert_eq!(model_verdict(false, Some(2 << 30), ram), None);
        assert_eq!(model_verdict(true, None, ram), None);
        assert_eq!(model_verdict(true, Some(2 << 30), None), None);
    }

    #[test]
    fn this_machine_only_for_loopback() {
        assert!(is_this_machine("http://localhost:11434"));
        assert!(is_this_machine("http://127.0.0.1:11434"));
        assert!(is_this_machine("http://[::1]:11434"));
        assert!(!is_this_machine("http://192.168.1.5:11434"));
        assert!(!is_this_machine("http://box.tailnet.ts.net"));
    }

    #[test]
    fn address_gaps_are_closed() {
        for bad in ["http://[::169.254.169.254]", "http://[64:ff9b::a9fe:a9fe]", "http://[fe80::1]", "http://[febf::1]", "http://100.100.100.200",
                    "http://[2002:a9fe:a9fe::1]", "http://[::ffff:a9fe:a9fe]", "http://[2001:0:4136:e378:8000:63bf:5601:56c1]"] {
            assert!(check_url(bad).is_err(), "{bad} should be refused");
        }
        for ok in ["http://[fd12::1]", "http://100.100.100.201", "http://[::1]", "http://192.168.0.2"] {
            assert!(check_url(ok).is_ok(), "{ok} should be allowed");
        }
    }

    #[tokio::test]
    async fn a_name_that_cannot_be_looked_up_fails_closed() {
        assert!(check_resolved("http://no-such-host.invalid:11434").await.is_err());
        assert!(check_resolved("http://localhost:11434").await.is_ok());
    }

    #[test]
    fn model_names_are_capped() {
        let many: Vec<String> = (0..500).map(|i| format!("m{i}")).collect();
        assert_eq!(clean_names(many).len(), MAX_NAMES);
        let names = clean_names(vec!["ok".into(), "a".repeat(201), "bad\0name".into(), "tab\tname".into(), "".into(), "ok".into(), "a".repeat(200)]);
        assert_eq!(names, vec!["ok".to_string(), "a".repeat(200)]);
    }

    #[test]
    fn only_own_machine_networks_are_free() {
        for free in ["http://localhost:11434", "http://127.0.0.1:11434", "http://[::1]:11434", "http://192.168.1.5", "http://10.0.0.2", "http://172.16.3.4",
                     "http://100.64.0.1", "http://100.127.255.1", "http://box.local:11434", "http://[fd12::1]"] {
            assert!(is_free_host(free), "{free} should be free");
        }
        for paid in ["https://api.example.com", "http://8.8.8.8", "http://100.128.0.1", "http://100.63.0.1", "https://my-box.tailnet.ts.net", "http://[2606:4700::1]"] {
            assert!(!is_free_host(paid), "{paid} should not be claimed free");
        }
    }

    #[test]
    fn the_host_decides_when_the_key_goes() {
        assert_eq!(host_of("http://Box:11434"), host_of("http://box:11434/"));
        assert_ne!(host_of("http://box:11434"), host_of("http://other:11434"));
        assert_ne!(host_of("http://box:11434"), host_of("http://box:8080"));
    }

    #[test]
    fn local_models_cost_nothing() {
        let p = crate::providers::get("local").unwrap();
        let u = crate::adapters::Usage { input_tokens: 1000, cache_read_tokens: 0, cache_write_tokens: 0, output_tokens: 500, cost_usd: Some(1.5), model: Some("llama3:8b".into()), provider: None };
        assert_eq!(crate::providers::cost(p, Some("llama3:8b"), &u, 0), Some(0.0));
    }

    #[test]
    fn the_forwarder_path_list_is_short() {
        use crate::providers::local_path_ok as ok;
        assert!(ok("v1/messages") && ok("/v1/messages") && ok("v1/messages/count_tokens") && ok("v1/models"));
        for bad in ["api/delete", "api/pull", "api/tags", "v1/messages/", "v1/models/x", "v1/messagesx", "v1/chat/completions", "", "v1/messages/count_tokens/x"] {
            assert!(!ok(bad), "{bad} should be refused");
        }
    }

    fn app() -> Arc<App> {
        let dir = std::env::temp_dir().join(format!("local-test-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let db = crate::db::Db::open(&dir.join("data").join("app.sqlite")).unwrap();
        db.with(crate::features::migrate);
        let cfg = Config {
            data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(), bin_dir: dir.clone(),
            api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "none".into(),
        };
        App::new(db, cfg, None)
    }

    #[tokio::test]
    async fn a_bot_token_cannot_reach_any_local_model_route() {
        let app = app();
        let body = || Json(json!({ "url": "http://localhost:11434" }));
        let forbidden = |r: Result<Json<Value>, ApiError>| assert_eq!(r.err().unwrap().0, axum::http::StatusCode::FORBIDDEN);
        forbidden(get_local(Extension(Caller::Bot)).await);
        forbidden(save_local(State(app.clone()), Extension(Caller::Bot), body()).await);
        forbidden(test_local(State(app.clone()), Extension(Caller::Bot), body()).await);
        forbidden(remove_local(State(app.clone()), Extension(Caller::Bot)).await);
        // nothing was saved
        assert!(crate::features::settings::get(&app, URL_SETTING).unwrap_or_default().is_empty());
    }

    #[tokio::test]
    async fn the_owner_saving_a_bad_address_is_refused_and_nothing_is_stored() {
        let app = app();
        let r = save_local(State(app.clone()), Extension(Caller::User), Json(json!({ "url": "http://169.254.169.254" }))).await;
        assert_eq!(r.err().unwrap().0, axum::http::StatusCode::BAD_REQUEST);
        assert!(crate::features::settings::get(&app, URL_SETTING).unwrap_or_default().is_empty());
    }
}
