//! VectoCode keys: a truthful Keys screen. Plain words: docs/vectocode-env.md ("Keys").
//!
//! - `KEY_KINDS` is the small table of services the app knows: the standard name of the key, how it is labelled
//!   (English and Spanish), its icon, how its keys start, the exact hosts it talks to and, only where a free read-only
//!   call is confirmed from the service's own documentation, a test.
//! - `POST /vc/projects/{id}/keys/detect` names the service from the key alone. It never calls the network and never
//!   answers with the key.
//! - `GET /vc/projects/{id}/keys` lists the saved keys (with a truthful status) and the apps the project uses.
//! - The test of a key (run when a key is saved, from `code_env::secret_put`) goes only to the fixed https address in
//!   this table, with a short timeout, never follows a redirect, and never logs or returns the key. It is behind the
//!   `Tester` trait so unit tests never touch the network.
//! - "Working" is only ever the answer of a passed test. A key with no test is "Saved, not tested".
//! - "This project asks for": a Bot on the team may ask for a key (`POST keys/ask`, `botctl code need`). That is a row in
//!   `key_asks`, never a Decide card (a waiting card blocks a deploy). The Bot never sees or sends a key: the owner pastes it
//!   on the Keys screen, and saving a key under the asked name closes the ask. A link a Bot suggests for getting a key is
//!   checked (https only, no user@, no port, no IP address, no `xn--`) and, for a service in the table, must be on that
//!   service's own domain or the server's own link is used instead.

use super::{activity, code, code_env, code_hood, AppState, Caller, Feature};
use crate::{bad, not_found, ApiError};
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

pub struct F;

type Res<T = Json<Value>> = Result<T, ApiError>;

impl Feature for F {
    fn name(&self) -> &'static str {
        "code_keys"
    }
    fn routes(&self) -> Router<AppState> {
        Router::new()
            .route("/vc/projects/{id}/keys", get(keys_get))
            .route("/vc/projects/{id}/keys/detect", post(keys_detect))
            .route("/vc/projects/{id}/keys/ask", post(ask_post))
            .route("/vc/projects/{id}/keys/asks/{ask}", delete(ask_delete))
            .layer(axum::middleware::from_fn(code_env::same_site_only))
    }
}

// ---------------------------------------------------------------- The table

/// How a key is sent to its service's test address.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Auth {
    /// `Authorization: Bearer <key>`.
    Bearer,
    /// `x-api-key: <key>` and `anthropic-version`.
    Anthropic,
    /// The key in a header of this name.
    Header(&'static str),
}

/// One free, read-only call that shows whether a service accepts a key.
#[derive(Clone, Copy, Debug)]
pub struct Test {
    pub url: &'static str,
    pub auth: Auth,
    /// Statuses that mean "the service does not know this key".
    pub refuse: &'static [u16],
    /// When set, a refusing status only counts when the answer holds this word (a limited key is also refused for
    /// other reasons). Without it the key is "Saved, not tested".
    pub refuse_body: &'static str,
    /// When set, a 401 whose answer holds this word means the key is real but limited: that counts as accepted.
    pub ok_body: &'static str,
}

pub struct Kind {
    /// The service id kept in the table of keys.
    pub id: &'static str,
    /// The standard name of the key.
    pub name: &'static str,
    /// Other standard names that mean the same key.
    pub aliases: &'static [&'static str],
    /// The service as a person says it ("Fish Audio").
    pub brand: &'static str,
    pub en: &'static str,
    pub es: &'static str,
    pub icon: &'static str,
    /// Keys of non-AI services start like this. (AI services: see `ai`.)
    pub prefixes: &'static [&'static str],
    /// The id in `provider_connect::SERVICES` for an AI service: its key starts and its test come from there.
    pub ai: &'static str,
    /// Other ways a person may say the service when asked.
    pub aka: &'static [&'static str],
    /// The exact hosts the key is ever sent to.
    pub hosts: &'static [&'static str],
    /// A test, for services that are not AI services (an AI service's test is its model list, see `Kind::test`).
    pub test: Option<Test>,
    /// The service's own web domains. A link a Bot suggests for getting this key must be on one of them.
    pub sites: &'static [&'static str],
    /// The page where a person gets this key. The server's own link: used when a Bot's link is missing or off these domains.
    pub keys_url: &'static str,
}

const fn ai(id: &'static str, name: &'static str, brand: &'static str, en: &'static str, es: &'static str, host: &'static [&'static str], ai: &'static str, sites: &'static [&'static str], keys_url: &'static str) -> Kind {
    Kind { id, name, aliases: &[], brand, en, es, icon: "key", prefixes: &[], ai, aka: &[], hosts: host, test: None, sites, keys_url }
}

const GET_401: &[u16] = &[401];

pub static KEY_KINDS: &[Kind] = &[
    // The AI services the app already connects (provider_connect.rs). Test = the model list, a free read-only call.
    ai("anthropic", "ANTHROPIC_API_KEY", "Anthropic", "Anthropic (AI)", "Anthropic (IA)", &["api.anthropic.com"], "anthropic-api", &["anthropic.com", "claude.com"], "https://platform.claude.com/settings/keys"),
    ai("openai", "OPENAI_API_KEY", "OpenAI", "OpenAI (AI)", "OpenAI (IA)", &["api.openai.com"], "openai", &["openai.com"], "https://platform.openai.com/api-keys"),
    Kind { aliases: &["GOOGLE_API_KEY"], aka: &["google", "gemini", "lyria"], icon: "music", ..ai("google", "GEMINI_API_KEY", "Google", "Google (Gemini, Lyria)", "Google (Gemini, Lyria)", &["generativelanguage.googleapis.com"], "gemini", &["google.com"], "https://aistudio.google.com/apikey") },
    ai("openrouter", "OPENROUTER_API_KEY", "OpenRouter", "OpenRouter (AI)", "OpenRouter (IA)", &["openrouter.ai"], "openrouter", &["openrouter.ai"], "https://openrouter.ai/keys"),
    ai("deepseek", "DEEPSEEK_API_KEY", "DeepSeek", "DeepSeek (AI)", "DeepSeek (IA)", &["api.deepseek.com"], "deepseek", &["deepseek.com"], "https://platform.deepseek.com/api_keys"),
    ai("groq", "GROQ_API_KEY", "Groq", "Groq (AI)", "Groq (IA)", &["api.groq.com"], "groq", &["groq.com"], "https://console.groq.com/keys"),
    ai("xai", "XAI_API_KEY", "xAI", "xAI (AI)", "xAI (IA)", &["api.x.ai"], "xai", &["x.ai"], "https://console.x.ai/"),
    ai("cerebras", "CEREBRAS_API_KEY", "Cerebras", "Cerebras (AI)", "Cerebras (IA)", &["api.cerebras.ai"], "cerebras", &["cerebras.ai"], "https://cloud.cerebras.ai/"),
    ai("fireworks", "FIREWORKS_API_KEY", "Fireworks", "Fireworks (AI)", "Fireworks (IA)", &["api.fireworks.ai"], "fireworks", &["fireworks.ai"], "https://fireworks.ai/account/api-keys"),
    ai("moonshot", "MOONSHOT_API_KEY", "Moonshot", "Moonshot (AI)", "Moonshot (IA)", &["api.moonshot.ai"], "moonshot", &["moonshot.ai"], "https://platform.moonshot.ai/console/api-keys"),
    ai("nvidia", "NVIDIA_API_KEY", "NVIDIA", "NVIDIA (AI)", "NVIDIA (IA)", &["integrate.api.nvidia.com"], "nvidia", &["nvidia.com"], "https://build.nvidia.com/settings/api-keys"),
    ai("vercel-ai", "AI_GATEWAY_API_KEY", "Vercel AI Gateway", "Vercel AI Gateway (AI)", "Vercel AI Gateway (IA)", &["ai-gateway.vercel.sh"], "vercel", &["vercel.com"], "https://vercel.com/ai-gateway"),
    // Perplexity has no free model list, so it has no test.
    ai("perplexity", "PERPLEXITY_API_KEY", "Perplexity", "Perplexity (AI)", "Perplexity (IA)", &["api.perplexity.ai"], "perplexity", &["perplexity.ai"], "https://www.perplexity.ai/settings/api"),
    // Fish Audio: https://docs.fish.audio/api-reference/endpoint/wallet/get-api-credit (GET /wallet/self/api-credit, Bearer).
    Kind {
        id: "fish-audio", name: "FISH_AUDIO_API_KEY", aliases: &[], brand: "Fish Audio", en: "Fish Audio (voice)", es: "Fish Audio (voz)", icon: "voice", prefixes: &[], ai: "", aka: &["fish"], hosts: &["api.fish.audio"],
        test: Some(Test { url: "https://api.fish.audio/wallet/self/api-credit", auth: Auth::Bearer, refuse: GET_401, refuse_body: "", ok_body: "" }),
        sites: &["fish.audio"], keys_url: "https://fish.audio/app/api-keys/",
    },
    // ElevenLabs: https://elevenlabs.io/docs/api-reference/user/get (GET /v1/user, header xi-api-key). A limited key may lack
    // permission for this call, so only an answer that says the key is invalid counts as a no.
    Kind {
        id: "elevenlabs", name: "ELEVENLABS_API_KEY", aliases: &["ELEVEN_API_KEY"], brand: "ElevenLabs", en: "ElevenLabs (voice)", es: "ElevenLabs (voz)", icon: "voice", prefixes: &["sk_"], ai: "", aka: &["eleven labs", "eleven"], hosts: &["api.elevenlabs.io"],
        test: Some(Test { url: "https://api.elevenlabs.io/v1/user", auth: Auth::Header("xi-api-key"), refuse: GET_401, refuse_body: "invalid_api_key", ok_body: "" }),
        sites: &["elevenlabs.io"], keys_url: "https://elevenlabs.io/app/settings/api-keys",
    },
    // Stripe: https://docs.stripe.com/api/balance/balance_retrieve (GET /v1/balance, Bearer allowed by https://docs.stripe.com/api/authentication).
    // A limited key without that permission answers 403: that is "not tested", not a no.
    Kind {
        id: "stripe", name: "STRIPE_SECRET_KEY", aliases: &[], brand: "Stripe", en: "Stripe (payments)", es: "Stripe (pagos)", icon: "coin", prefixes: &["sk_live_", "sk_test_", "rk_live_", "rk_test_"], ai: "", aka: &[], hosts: &["api.stripe.com"],
        test: Some(Test { url: "https://api.stripe.com/v1/balance", auth: Auth::Bearer, refuse: GET_401, refuse_body: "", ok_body: "" }),
        sites: &["stripe.com"], keys_url: "https://dashboard.stripe.com/apikeys",
    },
    // Resend: https://resend.com/docs/api-reference/domains/list-domains (GET /domains, Bearer) and
    // https://resend.com/docs/api-reference/errors (401 restricted_api_key = a real key that may only send; 401 validation_error = invalid key).
    Kind {
        id: "resend", name: "RESEND_API_KEY", aliases: &[], brand: "Resend", en: "Resend (email)", es: "Resend (correo)", icon: "paste", prefixes: &["re_"], ai: "", aka: &[], hosts: &["api.resend.com"],
        test: Some(Test { url: "https://api.resend.com/domains", auth: Auth::Bearer, refuse: GET_401, refuse_body: "validation_error", ok_body: "restricted_api_key" }),
        sites: &["resend.com"], keys_url: "https://resend.com/api-keys",
    },
    // Replicate: https://replicate.com/docs/reference/http#account.get (GET /v1/account, Bearer).
    Kind {
        id: "replicate", name: "REPLICATE_API_TOKEN", aliases: &[], brand: "Replicate", en: "Replicate (AI models)", es: "Replicate (modelos de IA)", icon: "gauge", prefixes: &["r8_"], ai: "", aka: &[], hosts: &["api.replicate.com"],
        test: Some(Test { url: "https://api.replicate.com/v1/account", auth: Auth::Bearer, refuse: GET_401, refuse_body: "", ok_body: "" }),
        sites: &["replicate.com"], keys_url: "https://replicate.com/account/api-tokens",
    },
];

impl Kind {
    /// The test of this kind, if there is one. An AI service's test is the model list `provider_connect` already uses.
    pub fn test(&self) -> Option<Test> {
        if self.ai.is_empty() {
            return self.test;
        }
        let s = crate::provider_connect::service(self.ai)?;
        if s.models_url.is_empty() {
            return None;
        }
        Some(Test { url: s.models_url, auth: if s.id == "anthropic-api" { Auth::Anthropic } else { Auth::Bearer }, refuse: GET_401, refuse_body: "", ok_body: "" })
    }

    pub fn label(&self) -> Value {
        json!({ "en": self.en, "es": self.es })
    }

    /// True when this key could belong to this service: its start is right. Never send a key to a service it does not look like.
    pub fn looks_like(&self, key: &str) -> bool {
        if !self.ai.is_empty() {
            return crate::provider_connect::candidates(key).iter().any(|s| s.id == self.ai);
        }
        self.prefixes.is_empty() || self.prefixes.iter().any(|p| key.starts_with(p))
    }
}

pub fn kind_by_id(id: &str) -> Option<&'static Kind> {
    KEY_KINDS.iter().find(|k| k.id == id)
}

/// The kind whose standard name (or alias) this is.
pub fn kind_by_name(name: &str) -> Option<&'static Kind> {
    KEY_KINDS.iter().find(|k| k.name == name || k.aliases.contains(&name))
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// The kind a person means by "OpenAI" or "fish audio".
pub fn kind_by_text(text: &str) -> Option<&'static Kind> {
    let t = squash(text);
    if t.is_empty() {
        return None;
    }
    KEY_KINDS.iter().find(|k| squash(k.id) == t || squash(k.brand) == t || k.aka.iter().any(|a| squash(a) == t))
}

/// The known service a text is about, by whole words: "your Fish Audio key" or "FISH_AUDIO_KEY" is about Fish Audio, "pinstripe" is not
/// about Stripe. The text is cut into words (letters and digits); the brand, the id and the other ways to say it count when they are
/// those words in a row (so "Fish Audio", "fish-audio" and "F i s h Audio" all count). Used so a Bot's link is never shown on a known brand.
pub fn kind_in_text(text: &str) -> Option<&'static Kind> {
    let words: Vec<String> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.chars().flat_map(|c| c.to_lowercase()).collect()).collect();
    if squash(text).len() < 3 {
        return None;
    }
    // Every run of words, joined: "open", "a", "i" is "openai".
    let mut runs: HashSet<String> = HashSet::new();
    for i in 0..words.len() {
        let mut joined = String::new();
        for w in words.iter().skip(i).take(8) {
            joined.push_str(w);
            if joined.len() > 40 {
                break;
            }
            runs.insert(joined.clone());
        }
    }
    KEY_KINDS.iter().find(|k| [squash(k.brand), squash(k.id)].iter().chain(k.aka.iter().map(|a| squash(a)).collect::<Vec<_>>().iter()).any(|b| b.len() >= 3 && runs.contains(b.as_str())))
}

/// The service a key is from, worked out from the key alone (no network). None when it is not clear.
pub fn kind_of_key(key: &str) -> Option<&'static Kind> {
    let c = crate::provider_connect::candidates(key);
    if !c.is_empty() {
        // DeepSeek's keys are "sk-" and 32 hex characters; a longer plain "sk-" key could be several services: not clear.
        let hex32 = key.strip_prefix("sk-").is_some_and(|r| r.len() == 32 && r.chars().all(|ch| ch.is_ascii_hexdigit()));
        let one = if c.len() == 1 { Some(c[0]) } else if hex32 && c[0].id == "deepseek" { Some(c[0]) } else { None }?;
        return KEY_KINDS.iter().find(|k| k.ai == one.id);
    }
    let best = KEY_KINDS.iter().filter(|k| k.ai.is_empty()).filter_map(|k| k.prefixes.iter().filter(|p| key.starts_with(**p)).map(|p| p.len()).max().map(|n| (k, n))).max_by_key(|(_, n)| *n)?;
    // The most specific start wins; two kinds with the same best start are not clear.
    let ties = KEY_KINDS.iter().filter(|k| k.ai.is_empty() && k.prefixes.iter().any(|p| key.starts_with(*p) && p.len() == best.1)).count();
    if ties == 1 { Some(best.0) } else { None }
}

/// A service name typed by the person, cleaned: letters, digits, spaces, dot, dash, & and apostrophe; up to 40 characters.
pub fn clean_service(s: &str) -> Option<String> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() || t.chars().count() > 40 || !t.chars().all(|c| c.is_alphanumeric() || " .-&'".contains(c)) || !t.chars().any(|c| c.is_alphanumeric()) {
        return None;
    }
    Some(t)
}

/// The name the server makes for a service that is not in the table: "Fish Audio" is FISH_AUDIO_API_KEY.
pub fn name_for_service(text: &str) -> Option<String> {
    let mut words: Vec<String> = text.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_ascii_uppercase()).collect();
    while words.len() > 1 && matches!(words.last().map(|w| w.as_str()), Some("KEY" | "API" | "TOKEN" | "SECRET")) {
        words.pop();
    }
    if words.is_empty() {
        return None;
    }
    let mut base = words.join("_");
    base.truncate(40);
    let base = base.trim_end_matches('_').to_string();
    let name = format!("{}{base}_API_KEY", if base.as_bytes()[0].is_ascii_digit() { "KEY_" } else { "" });
    code_env::valid_var_name(&name).then_some(name)
}

/// A key as pasted: whole, one line, a sensible size.
pub fn plausible(key: &str) -> bool {
    (8..=600).contains(&key.len()) && !key.chars().any(|c| c.is_whitespace() || c.is_control())
}

// ---------------------------------------------------------------- The test of a key

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    /// The service accepted the key.
    Pass,
    /// The service said no.
    Refused,
    /// No clear answer (busy, down, no network, a limited key): the key stays "Saved, not tested".
    Unknown,
}

/// What an answer means. Pure: no network.
pub fn classify(t: &Test, status: u16, body: &str) -> Outcome {
    if (200..300).contains(&status) {
        return Outcome::Pass;
    }
    if status == 401 && !t.ok_body.is_empty() && body.contains(t.ok_body) {
        return Outcome::Pass;
    }
    if t.refuse.contains(&status) && (t.refuse_body.is_empty() || body.contains(t.refuse_body)) {
        return Outcome::Refused;
    }
    Outcome::Unknown
}

pub trait Tester: Sync {
    fn check<'a>(&'a self, test: &'a Test, key: &'a str) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>>;
}

/// The real tester: one GET to the fixed https address, a short timeout, no redirects.
pub struct Net;
pub static NET: Net = Net;

#[cfg_attr(test, allow(dead_code))]
fn client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(8)).build().unwrap_or_default())
}

impl Tester for Net {
    fn check<'a>(&'a self, test: &'a Test, key: &'a str) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>> {
        Box::pin(async move {
            #[cfg(test)]
            {
                let _ = (test, key);
                panic!("a unit test must not call the network: pass a pretend tester");
            }
            #[cfg(not(test))]
            {
                if !test.url.starts_with("https://") {
                    return Outcome::Unknown;
                }
                let mut req = client().get(test.url).timeout(Duration::from_secs(8));
                req = match test.auth {
                    Auth::Bearer => req.bearer_auth(key),
                    Auth::Anthropic => req.header("x-api-key", key).header("anthropic-version", "2023-06-01"),
                    Auth::Header(h) => req.header(h, key),
                };
                let Ok(res) = req.send().await else { return Outcome::Unknown };
                let status = res.status().as_u16();
                // The answer is read only for a word the table names, and is never kept or returned.
                let body = if (200..300).contains(&status) || (test.refuse_body.is_empty() && test.ok_body.is_empty()) {
                    String::new()
                } else {
                    let b = res.bytes().await.unwrap_or_default();
                    String::from_utf8_lossy(&b[..b.len().min(4096)]).to_string()
                };
                classify(test, status, &body)
            }
        })
    }
}

/// Runs the test of `kind` for `key`, when there is one and the key looks like that service's. Unknown otherwise.
pub async fn run_test(tester: &dyn Tester, kind: &Kind, key: &str) -> Outcome {
    let Some(test) = kind.test() else { return Outcome::Unknown };
    if !plausible(key) || !kind.looks_like(key) {
        return Outcome::Unknown;
    }
    tester.check(&test, key).await
}

// ---------------------------------------------------------------- Routes

const KEYS_MSG: &str = "Only you can do this with keys.";

const MAX_ASKS: i64 = 20;
const ASK_APPS: [&str; 4] = ["supabase", "posthog", "linear", "vercel"];

/// One thing the project asks for: a key (kind `key`, `name` is the key's name) or an app (kind `app`, `name` is its id).
pub(crate) struct Ask {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub service: String,
    pub what: String,
    pub get_url: String,
    pub own: bool,
    pub why: String,
    pub bot_id: String,
}

pub(crate) fn ask_rows(app: &crate::runner::App, id: &str) -> Vec<Ask> {
    code_env::with_store(app, |c| {
        let Ok(mut st) = c.prepare("SELECT id, kind, name, service, what, get_url, own, why, bot_id FROM key_asks WHERE project_id = ? ORDER BY created, rowid") else { return vec![] };
        st.query_map([id], |r| Ok(Ask { id: r.get(0)?, kind: r.get(1)?, name: r.get(2)?, service: r.get(3)?, what: r.get(4)?, get_url: r.get(5)?, own: r.get::<_, i64>(6)? != 0, why: r.get(7)?, bot_id: r.get(8)? }))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

/// A key is saved under an asked name: that ask is done.
pub(crate) fn close_ask(app: &crate::runner::App, id: &str, name: &str) {
    let _ = code_env::with_store(app, |c| c.execute("DELETE FROM key_asks WHERE project_id = ? AND kind = 'key' AND name = ?", params![id, name]));
}

/// The words of an ask, as a person reads them: what the Bot said ("a voice key") and the service ("Fish Audio").
fn ask_text(a: &Ask) -> String {
    let mut what: String = a.what.trim().to_string();
    if let Some(f) = what.chars().next() {
        what = f.to_uppercase().chain(what.chars().skip(1)).collect();
    }
    if a.service.is_empty() || what.to_lowercase().contains(&a.service.to_lowercase()) { what } else { format!("{what} ({})", a.service) }
}

/// The open asks a pasted key may answer (the key asks that are not saved yet), for `keys/detect`.
fn open_asks(app: &crate::runner::App, id: &str) -> Vec<Value> {
    let saved = code_env::secret_names(app, id);
    ask_rows(app, id)
        .into_iter()
        .filter(|a| a.kind == "key" && !saved.contains(&a.name))
        .map(|a| {
            let k = kind_by_name(&a.name).or_else(|| kind_by_text(&a.service));
            json!({ "id": a.id, "name": a.name, "label": { "en": ask_text(&a), "es": ask_text(&a) }, "icon": k.map(|k| k.icon).unwrap_or("key"), "service_name": k.map(|k| k.brand.to_string()).unwrap_or_else(|| a.service.clone()) })
        })
        .collect()
}

/// A link a Bot suggests, made safe: https only, no user name, no port, no IP address, no `xn--` look-alike names, a plain
/// host name, at most 200 characters. Returns the link (the host in lower case) and its host, or None.
pub fn clean_link(raw: &str) -> Option<(String, String)> {
    let s = raw.trim();
    if s.is_empty() || s.chars().count() > 200 || s.chars().any(|c| c.is_control() || c.is_whitespace() || "\\\"'<>`".contains(c)) {
        return None;
    }
    let rest = s.get(..8).filter(|p| p.eq_ignore_ascii_case("https://")).map(|_| &s[8..])?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let auth = &rest[..end];
    // No user name or password (`@`), no port or IPv6 address (`:`, `[`), nothing but a plain name.
    if auth.contains(['@', ':', '[', ']', '%']) {
        return None;
    }
    let host = auth.to_ascii_lowercase();
    if !code_env::valid_host(&host) || !host.contains('.') {
        return None;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.iter().any(|l| l.is_empty() || l.len() > 63 || l.starts_with("xn--")) {
        return None;
    }
    // The last label is letters only: an IP address (1.2.3.4, 0x7f.0.0.1) never ends so. Names that stay on the local network are refused too.
    let tld = labels[labels.len() - 1];
    if tld.len() < 2 || !tld.bytes().all(|b| b.is_ascii_lowercase()) || ["local", "localhost", "internal", "lan", "home", "corp", "intranet", "test", "invalid", "example"].contains(&tld) {
        return None;
    }
    Some((format!("https://{host}{}", &rest[end..]), host))
}

/// The link shown for an ask, and whether it is the server's own: for a service in the table (found by its name, or by its brand
/// anywhere in the Bot's words) the server's own link is ALWAYS used, never a Bot's, so a look-alike address never sits under a
/// known brand. A service that is not in the table shows the Bot's link (marked as a Bot's) or none.
fn link_for(kind: Option<&Kind>, bot_link: Option<(String, String)>) -> (String, bool) {
    match (kind, bot_link) {
        (Some(k), _) => (k.keys_url.to_string(), true),
        (None, Some((url, _))) => (url, false),
        (None, None) => (String::new(), false),
    }
}

const ASK_MSG: &str = "Only a Bot on the team asks for a key here.";

/// A name a Bot may choose for a key it needs: a plain key name ending in _KEY, _TOKEN or _SECRET (so never PATH or LD_PRELOAD).
fn asked_name_ok(n: &str) -> bool {
    code_env::valid_var_name(n) && n.len() <= 64 && ["_KEY", "_TOKEN", "_SECRET"].iter().any(|e| n.ends_with(e))
}

/// `POST keys/ask {from, what, service?, name?, get_url?, why?}` or `{from, app}`. A Bot on the team asks the person for a key
/// (or an app). It adds a row to "This project asks for" and nothing else: no card, no value, no waiting.
pub(crate) async fn ask_post(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    if caller != Caller::Bot {
        return Err(ApiError(StatusCode::FORBIDDEN, ASK_MSG.into()));
    }
    let p = code::project(&app, &id)?;
    let bot = super::from_bot(&app, &v)?;
    if !code::bot_on_team(&app, &id, &bot.id) {
        return Err(ApiError(StatusCode::FORBIDDEN, "This Bot is not on this project's team.".into()));
    }
    // A key is only ever taken in the paste box on the owner's screen: never from a Bot, in any field.
    if ["value", "key", "secret", "token"].iter().any(|k| v.get(*k).is_some_and(|x| !x.is_null())) {
        return Err(bad("Never send a key. Ask with --what and --service, and the owner pastes it themselves."));
    }
    let secrets = code_hood::project_secrets(&app, &id);
    let text = |k: &str| -> Result<Option<String>, ApiError> {
        let Some(x) = v.get(k).filter(|x| !x.is_null()) else { return Ok(None) };
        let t = x.as_str().map(|s| s.trim().to_string()).ok_or_else(|| bad(format!("{k} must be text.")))?;
        // Words with something that looks like a key or token in them are refused: the screen and the log never hold one.
        if code_hood::redact(&t, &secrets) != t {
            return Err(bad("That text holds something that looks like a key. Never send a key; the owner pastes it themselves."));
        }
        Ok(Some(t))
    };
    let why = text("why")?.unwrap_or_default();
    if why.chars().count() > 200 || why.chars().any(|c| c.is_control()) {
        return Err(bad("Keep the reason to 200 characters, on one line."));
    }
    let (kind, name, service, what, link) = if let Some(a) = text("app")?.filter(|a| !a.is_empty()) {
        if !ASK_APPS.contains(&a.as_str()) {
            return Err(bad("The app must be supabase, posthog, linear or vercel."));
        }
        ("app", a, String::new(), String::new(), (String::new(), false))
    } else {
        let what = text("what")?.unwrap_or_default();
        if what.is_empty() || what.chars().count() > 80 || what.chars().any(|c| c.is_control()) {
            return Err(bad("Say in a few plain words what the key is for (up to 80 characters), like \"a voice key\"."));
        }
        let service = match text("service")?.filter(|s| !s.is_empty()) {
            Some(s) => Some(clean_service(&s).ok_or_else(|| bad("Name the service in plain letters."))?),
            None => None,
        };
        let named = match text("name")?.filter(|s| !s.is_empty()) {
            Some(n) if asked_name_ok(&n) => Some(n),
            Some(_) => return Err(bad("A key name uses capital letters, digits and underscores, and ends in _KEY, _TOKEN or _SECRET.")),
            None => None,
        };
        let by_service = service.as_deref().and_then(kind_by_text);
        let by_name = named.as_deref().and_then(kind_by_name);
        if let (Some(a), Some(b)) = (by_service, by_name) {
            if a.id != b.id {
                return Err(bad("That key name belongs to another service."));
            }
        }
        let kind = by_name.or(by_service);
        let name = match (&named, kind, &service) {
            (Some(n), _, _) => n.clone(),
            (None, Some(k), _) => k.name.to_string(),
            (None, None, Some(s)) => name_for_service(s).ok_or_else(|| bad("Name the service in plain letters."))?,
            _ => return Err(bad("Say which service the key is for: --service \"Fish Audio\".")),
        };
        // A letter from another alphabet can make a word look like a known brand (a Cyrillic "і" in "Fish Audio"): then the Bot's link is not shown at all.
        let odd_letters = [what.as_str(), service.as_deref().unwrap_or("")].iter().any(|t| t.chars().any(|c| c.is_alphabetic() && !c.is_ascii()));
        // For a service in the table the words are the table's own brand; the link is checked against its own domain.
        let service = kind.map(|k| k.brand.to_string()).or(service).unwrap_or_default();
        let given = match text("get_url")?.filter(|s| !s.is_empty()) {
            Some(u) => {
                let clean = clean_link(&u).ok_or_else(|| bad("The link must be a plain https address of the service (no user name, no port, no number address)."))?;
                (!odd_letters).then_some(clean)
            }
            None => None,
        };
        let by_words = [what.as_str(), service.as_str(), name.as_str()].into_iter().find_map(kind_in_text);
        let link = link_for(kind.or(by_words), given);
        ("key", name, service, what, link)
    };
    // A key that is already saved needs no ask.
    if kind == "key" && code_env::secret_names(&app, &id).contains(&name) {
        return Ok(Json(json!({ "ok": true, "status": "saved", "name": name, "message": format!("{name} is already saved in this project. Use it by name; you never see its value.") })));
    }
    let existing = ask_rows(&app, &id);
    let apps_on: Vec<&str> = code_env::app_states(&app, &id)?.into_iter().filter(|(_, connected, _)| *connected).map(|(a, _, _)| a).collect();
    if kind == "app" && apps_on.contains(&name.as_str()) {
        return Ok(Json(json!({ "ok": true, "status": "connected", "name": name, "message": format!("{name} is already connected for this project.") })));
    }
    let open = existing.iter().filter(|a| !(a.kind == "app" && apps_on.contains(&a.name.as_str())) && !(a.kind == "key" && code_env::secret_names(&app, &id).contains(&a.name))).count() as i64;
    let had = existing.iter().find(|a| a.kind == kind && a.name == name);
    if had.is_none() && open >= MAX_ASKS {
        return Err(ApiError(StatusCode::CONFLICT, "20 keys are already asked for. The owner clears some first.".into()));
    }
    let (get_url, own) = link;
    let n = code_env::db(&app, |c| {
        if had.is_some() {
            c.execute("UPDATE key_asks SET service = ?, what = ?, get_url = ?, own = ?, why = ?, bot_id = ? WHERE project_id = ? AND kind = ? AND name = ?", params![service, what, get_url, own as i64, why, bot.id, id, kind, name])
        } else {
            c.execute(
                "INSERT INTO key_asks (id, project_id, kind, name, service, what, get_url, own, why, bot_id, created) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![hex(6), id, kind, name, service, what, get_url, own as i64, why, bot.id, crate::db::now()],
            )
        }
    })?;
    if n > 0 && had.is_none() {
        let line = if kind == "app" { format!("Code: {} asked you to connect {name} in {}.", bot.name, p.name) } else { format!("Code: {} asked for a key: {} in {}.", bot.name, ask_text(&Ask { id: String::new(), kind: "key".into(), name: name.clone(), service: service.clone(), what: what.clone(), get_url: String::new(), own: false, why: String::new(), bot_id: String::new() }).chars().take(80).collect::<String>(), p.name) };
        activity::log(&app, None, "control", &line, None, None);
    }
    Ok(Json(json!({ "ok": true, "status": "asked", "name": name, "message": "The owner sees it under \"This project asks for\" and pastes the key themselves. You will not see the value; once it is saved you can use it by name. Never ask for a key in chat." })))
}

async fn ask_delete(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath((id, ask)): UrlPath<(String, String)>) -> Res {
    code_env::guard(&app, caller, &id, KEYS_MSG)?;
    let n = code_env::db(&app, |c| c.execute("DELETE FROM key_asks WHERE project_id = ? AND id = ?", params![id, ask]))?;
    if n == 0 {
        return Err(not_found("Ask"));
    }
    Ok(Json(json!({ "ok": true })))
}

fn hex(n: usize) -> String {
    crate::random_bytes(n).iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) async fn keys_detect(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>, Json(v): Json<Value>) -> Res {
    code_env::guard(&app, caller, &id, KEYS_MSG)?;
    let key = v["key"].as_str().unwrap_or("").trim().to_string();
    if !plausible(&key) {
        return Err(bad("That doesn't look like a key. Paste the whole key, nothing else."));
    }
    // A service typed by the person: the server makes (or finds) the name.
    if let Some(text) = v.get("service").filter(|s| !s.is_null()) {
        let text = text.as_str().and_then(clean_service).ok_or_else(|| bad("Name the service in plain letters."))?;
        if let Some(k) = kind_by_text(&text) {
            return Ok(Json(answer(k)));
        }
        let name = name_for_service(&text).ok_or_else(|| bad("Name the service in plain letters."))?;
        return Ok(Json(json!({ "name": name, "label": { "en": text, "es": text }, "icon": "key", "service": "custom", "service_name": text, "testable": false })));
    }
    match kind_of_key(&key) {
        Some(k) => Ok(Json(answer(k))),
        None => Ok(Json(json!({ "unknown": true, "choices": open_asks(&app, &id) }))),
    }
}

fn answer(k: &Kind) -> Value {
    json!({ "name": k.name, "label": k.label(), "icon": k.icon, "service": k.id, "service_name": k.brand, "testable": k.test().is_some() })
}

pub(crate) async fn keys_get(State(app): State<AppState>, Extension(caller): Extension<Caller>, UrlPath(id): UrlPath<String>) -> Res {
    code_env::guard(&app, caller, &id, KEYS_MSG)?;
    let mut asks: Vec<Value> = vec![];
    for r in code_env::secret_rows(&app, &id) {
        // A key shows here when the app knows what it is for (a service, or a name the person gave it). The rest stay in Advanced.
        let kind = kind_by_id(&r.service).or_else(|| kind_by_name(&r.name));
        let custom = r.service == "custom" && !r.label.is_empty();
        if kind.is_none() && !custom {
            continue;
        }
        let (label, icon, brand, host) = match kind {
            Some(k) => (k.label(), k.icon.to_string(), k.brand.to_string(), k.hosts.first().copied().unwrap_or("").to_string()),
            None => (json!({ "en": r.label, "es": r.label }), if r.icon.is_empty() { "key".into() } else { r.icon.clone() }, r.label.clone(), String::new()),
        };
        let status = if matches!(r.status.as_str(), "working" | "refused") { r.status.as_str() } else { "saved" };
        asks.push(json!({ "id": r.name, "kind": "key", "name": r.name, "label": label, "icon": icon, "service": kind.map(|k| k.id).unwrap_or("custom"), "service_name": brand, "host": host, "status": status, "tested_at": r.tested_at, "scope": r.scope, "used_in": used_in(&r.scope) }));
    }
    let asked = ask_rows(&app, &id);
    let saved = code_env::secret_names(&app, &id);
    for (aid, connected, coming) in code_env::app_states(&app, &id)? {
        let (en, es, icon) = app_words(aid);
        // An app a Bot asked for, and that is not joined yet, is one of the asks.
        let ask = !connected && asked.iter().any(|a| a.kind == "app" && a.name == aid);
        // GitHub and Vercel are what a build needs, so they always show. The other apps show once they are joined, or asked for.
        if !connected && !ask && !matches!(aid, "github" | "vercel") {
            continue;
        }
        asks.push(json!({ "id": aid, "kind": "app", "ask": ask, "name": "", "label": { "en": en, "es": es }, "icon": icon, "connected": connected, "coming": coming, "status": if connected { "connected" } else { "needed" } }));
    }
    for a in asked.iter().filter(|a| a.kind == "key" && !saved.contains(&a.name)) {
        let k = kind_by_name(&a.name).or_else(|| kind_by_text(&a.service));
        let text = ask_text(a);
        let host = clean_link(&a.get_url).map(|(_, h)| h).unwrap_or_default();
        let by = app.db.bot(&a.bot_id).map(|b| b.name).unwrap_or_default();
        asks.push(json!({
            "id": format!("ask:{}", a.id), "ask_id": a.id, "kind": "key", "ask": true, "name": a.name, "label": { "en": text, "es": text }, "icon": k.map(|k| k.icon).unwrap_or("key"),
            "service": k.map(|k| k.id).unwrap_or("custom"), "service_name": k.map(|k| k.brand.to_string()).unwrap_or_else(|| a.service.clone()), "host": k.and_then(|k| k.hosts.first().copied()).unwrap_or(""),
            "get_url": a.get_url, "get_host": host, "link_own": a.own, "why": a.why, "by": by, "status": "needed",
        }));
    }
    Ok(Json(json!({ "asks": asks, "team_can": false, "why": "Your keys are used in your terminal, and in commands you allow." })))
}

/// Where a saved key is really used, from its scope: the terminal and the commands the owner allows get a key that is used in
/// the preview or in both; a key for the live site only goes to the live site and to neither.
fn used_in(scope: &str) -> Vec<&'static str> {
    if code_env::scope_wants(scope, "preview") { vec!["terminal", "commands"] } else { vec!["live"] }
}

fn app_words(id: &str) -> (&'static str, &'static str, &'static str) {
    match id {
        "github" => ("Code home (GitHub)", "Casa del código (GitHub)", "code"),
        "vercel" => ("A place to put it online (Vercel)", "Un lugar para publicarlo en línea (Vercel)", "cloud"),
        "supabase" => ("Saved data and sign-in (Supabase)", "Datos guardados e inicio de sesión (Supabase)", "book"),
        "posthog" => ("Visitors (PostHog)", "Visitantes (PostHog)", "globe"),
        _ => ("Task list (Linear)", "Lista de tareas (Linear)", "clock"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_consistent() {
        let mut ids = std::collections::HashSet::new();
        let mut names = std::collections::HashSet::new();
        for k in KEY_KINDS {
            assert!(ids.insert(k.id), "{}", k.id);
            assert!(names.insert(k.name), "{}", k.name);
            assert!(code_env::valid_var_name(k.name), "{}", k.name);
            assert!(k.aliases.iter().all(|a| code_env::valid_var_name(a) && names.insert(*a)), "{}", k.id);
            assert!(!k.en.is_empty() && !k.es.is_empty() && !k.brand.is_empty() && !k.hosts.is_empty());
            // The only addresses a key is sent to are https addresses on the kind's own exact hosts.
            if let Some(t) = k.test() {
                let rest = t.url.strip_prefix("https://").unwrap_or_else(|| panic!("{} is not https", k.id));
                let host = rest.split('/').next().unwrap();
                assert!(!host.contains(['@', ':']), "{}", k.id);
                assert!(k.hosts.contains(&host), "{} tests {host}", k.id);
            }
            if !k.ai.is_empty() {
                assert!(crate::provider_connect::service(k.ai).is_some(), "{}", k.id);
            }
        }
        // Every AI service the app can tell from its key has a kind.
        for s in crate::provider_connect::SERVICES.iter().filter(|s| !s.prefixes.is_empty()) {
            assert!(KEY_KINDS.iter().any(|k| k.ai == s.id), "{} has no kind", s.id);
        }
    }

    #[test]
    fn which_kinds_have_a_test() {
        let with: Vec<&str> = KEY_KINDS.iter().filter(|k| k.test().is_some()).map(|k| k.id).collect();
        assert!(!with.contains(&"perplexity"), "no free read-only call is confirmed for it");
        for id in ["fish-audio", "elevenlabs", "stripe", "resend", "replicate", "openai", "anthropic", "google"] {
            assert!(with.contains(&id), "{id}");
        }
    }

    #[test]
    fn a_key_is_named_from_its_start_alone() {
        let id = |k: &str| kind_of_key(k).map(|k| k.id);
        assert_eq!(id("sk-ant-api03-abcdefgh"), Some("anthropic"));
        assert_eq!(id("AIzaSyAbcdefghijkl"), Some("google"));
        assert_eq!(id("sk-proj-abcdefghijk"), Some("openai"));
        assert_eq!(id("sk-0123456789abcdef0123456789abcdef"), Some("deepseek"));
        assert_eq!(id(&format!("sk-{}", "Ab1".repeat(16))), None, "a long plain sk- key could be several services");
        assert_eq!(id("sk_live_abcdefgh1234"), Some("stripe"));
        assert_eq!(id("rk_test_abcdefgh1234"), Some("stripe"));
        assert_eq!(id("sk_0123456789abcdef0123"), Some("elevenlabs"));
        assert_eq!(id("re_abcdefgh1234"), Some("resend"));
        assert_eq!(id("r8_abcdefgh1234"), Some("replicate"));
        assert_eq!(id("0123456789abcdef0123456789abcdef"), None);
    }

    #[test]
    fn a_typed_service_becomes_a_name() {
        assert_eq!(name_for_service("Fish Audio").as_deref(), Some("FISH_AUDIO_API_KEY"));
        assert_eq!(name_for_service("fish audio key").as_deref(), Some("FISH_AUDIO_API_KEY"));
        assert_eq!(name_for_service("3M").as_deref(), Some("KEY_3M_API_KEY"));
        let _ = name_for_service("Ünï"); // never panics
        assert_eq!(name_for_service("???"), None);
        assert_eq!(kind_by_text("open ai").map(|k| k.id), Some("openai"));
        assert_eq!(kind_by_text("Lyria").map(|k| k.id), Some("google"));
        assert_eq!(kind_by_text("Fish Audio").map(|k| k.id), Some("fish-audio"));
        assert!(kind_by_text("Acme").is_none());
        assert!(clean_service("Fish Audio").is_some());
        assert!(clean_service("a<b>").is_none() && clean_service("").is_none() && clean_service(&"x".repeat(41)).is_none() && clean_service("...").is_none());
    }

    #[test]
    fn answers_mean_what_the_table_says() {
        let t = KEY_KINDS.iter().find(|k| k.id == "resend").unwrap().test().unwrap();
        assert_eq!(classify(&t, 200, ""), Outcome::Pass);
        assert_eq!(classify(&t, 401, r#"{"name":"restricted_api_key"}"#), Outcome::Pass, "a real key that may only send");
        assert_eq!(classify(&t, 401, r#"{"name":"validation_error"}"#), Outcome::Refused);
        assert_eq!(classify(&t, 401, "{}"), Outcome::Unknown);
        assert_eq!(classify(&t, 429, ""), Outcome::Unknown);
        assert_eq!(classify(&t, 500, ""), Outcome::Unknown);
        let s = KEY_KINDS.iter().find(|k| k.id == "stripe").unwrap().test().unwrap();
        assert_eq!(classify(&s, 401, ""), Outcome::Refused);
        assert_eq!(classify(&s, 403, ""), Outcome::Unknown, "a limited key without that permission");
        let o = KEY_KINDS.iter().find(|k| k.id == "openai").unwrap().test().unwrap();
        assert_eq!(classify(&o, 401, ""), Outcome::Refused);
        // Only 401 means "said no": a real key that may not list models (403) or a bad request (400) is "could not check".
        for ai_kind in KEY_KINDS.iter().filter(|k| !k.ai.is_empty()) {
            if let Some(t) = ai_kind.test() {
                assert_eq!(classify(&t, 401, ""), Outcome::Refused, "{}", ai_kind.id);
                for status in [400, 403, 404, 429, 500] {
                    assert_eq!(classify(&t, status, ""), Outcome::Unknown, "{} {status}", ai_kind.id);
                }
            }
        }
        assert_eq!(o.url, "https://api.openai.com/v1/models");
    }

    #[test]
    fn a_key_goes_only_to_a_service_it_looks_like() {
        let openai = kind_by_id("openai").unwrap();
        assert!(openai.looks_like("sk-proj-abcdefghijk") && !openai.looks_like("AIzaSyAbcdefghijkl") && !openai.looks_like("hello-world-1234"));
        let stripe = kind_by_id("stripe").unwrap();
        assert!(stripe.looks_like("sk_live_abcd") && !stripe.looks_like("sk-proj-abcdefghijk"));
        assert!(kind_by_id("fish-audio").unwrap().looks_like("anything-at-all-1234"));
    }

    // ---- "This project asks for"

    use super::super::code_hood::tests::{bot, cleanup, code_of, pid, st, team_bot, user, words, world};

    /// A pretend service that is never asked (a unit test must not call the network).
    struct Quiet;
    impl Tester for Quiet {
        fn check<'a>(&'a self, _t: &'a Test, _key: &'a str) -> Pin<Box<dyn Future<Output = Outcome> + Send + 'a>> {
            Box::pin(async { Outcome::Unknown })
        }
    }
    async fn ask(w: &super::super::code_hood::tests::W, from: &str, v: Value) -> Res {
        let mut v = v;
        v["from"] = json!(from);
        ask_post(st(w), bot(), pid("p1"), Json(v)).await
    }
    fn rows(k: &Value) -> Vec<Value> {
        k["asks"].as_array().unwrap().iter().filter(|r| r["ask"] == true).cloned().collect()
    }

    #[test]
    fn a_link_a_bot_suggests_is_plain_https_or_refused() {
        let ok = |u: &str| clean_link(u).map(|(url, host)| (url, host));
        assert_eq!(ok("https://fish.audio/app/api-keys"), Some(("https://fish.audio/app/api-keys".into(), "fish.audio".into())));
        assert_eq!(ok("HTTPS://Docs.Fish.Audio/Keys?x=1#top").map(|x| x.1), Some("docs.fish.audio".into()), "the host is lower case");
        for bad in [
            "http://fish.audio/keys",
            "ftp://fish.audio/keys",
            "//fish.audio/keys",
            "fish.audio/keys",
            "https://user@fish.audio/keys",
            "https://user:pass@fish.audio/keys",
            "https://fish.audio@evil-site.com/keys",
            "https://fish.audio:8443/keys",
            "https://fish.audio:443/keys",
            "https://127.0.0.1/keys",
            "https://10.0.0.5/keys",
            "https://1.2.3.4/keys",
            "https://0x7f.0.0.1/keys",
            "https://2130706433/keys",
            "https://[::1]/keys",
            "https://[2001:db8::1]:443/keys",
            "https://xn--fsh-audio-9xa.com/keys",
            "https://api.xn--80ak6aa92e.com/keys",
            "https://localhost/keys",
            "https://printer.local/keys",
            "https://fish/keys",
            "https://.fish.audio/keys",
            "https://fish..audio/keys",
            "https://fish audio.com/keys",
            "https://fish.audio/a b",
            "https://fish.audio/\u{7}",
            "https://fish.audio/'><script>",
            "https://fish.audio/%0d%0a:x@y",
            "",
        ] {
            let got = clean_link(bad);
            // A percent sign inside the path is plain; the rest of that line is not a host problem.
            if bad.contains("%0d") {
                assert!(got.is_some(), "{bad}");
                continue;
            }
            assert!(got.is_none(), "{bad} was accepted as {got:?}");
        }
        assert!(clean_link(&format!("https://fish.audio/{}", "a".repeat(200))).is_none(), "over 200 characters");
        assert!(clean_link(&format!("https://fish.audio/{}", "a".repeat(170))).is_some());
    }

    #[tokio::test]
    async fn a_bot_on_the_team_asks_and_the_owner_sees_it_with_no_card_and_no_value() {
        let (w, id, _) = world("askbasic", false).await;
        let bea = team_bot(&w, "Bea", &["builder"]);
        let r = ask(&w, &bea, json!({ "what": "a voice key", "service": "Fish Audio", "why": "to read the page aloud" })).await.unwrap().0;
        assert_eq!((r["status"].as_str(), r["name"].as_str()), (Some("asked"), Some("FISH_AUDIO_API_KEY")));
        // Not a Decide card: nothing waits, so nothing blocks a deploy.
        assert_eq!(super::super::code::pending_count(&w.app, &id), 0);
        let k = keys_get(st(&w), user(), pid(&id)).await.unwrap().0;
        let a = rows(&k);
        assert_eq!(a.len(), 1, "{k}");
        assert_eq!((a[0]["label"]["en"].as_str(), a[0]["status"].as_str(), a[0]["name"].as_str(), a[0]["by"].as_str()), (Some("A voice key (Fish Audio)"), Some("needed"), Some("FISH_AUDIO_API_KEY"), Some("Bea")));
        assert_eq!((a[0]["icon"].as_str(), a[0]["service_name"].as_str()), (Some("voice"), Some("Fish Audio")));
        // A known service with no link of its own from the Bot: the server's own link, and it says so.
        assert_eq!((a[0]["get_url"].as_str(), a[0]["link_own"].as_bool(), a[0]["get_host"].as_str()), (Some("https://fish.audio/app/api-keys/"), Some(true), Some("fish.audio")));
        // One activity line, once, and asking again changes nothing (one row per name).
        let again = ask(&w, &bea, json!({ "what": "a voice key", "service": "Fish Audio" })).await.unwrap().0;
        assert_eq!(again["status"], "asked");
        assert_eq!(rows(&keys_get(st(&w), user(), pid(&id)).await.unwrap().0).len(), 1);
        let lines: Vec<String> = w.app.db.with(|c| c.prepare("SELECT text FROM activity WHERE text LIKE 'Code: Bea asked%'").unwrap().query_map([], |r| r.get(0)).unwrap().flatten().collect());
        assert_eq!(lines, vec!["Code: Bea asked for a key: A voice key (Fish Audio) in Site."]);
        // The owner can dismiss it; a Bot cannot.
        let ask_id = a[0]["ask_id"].as_str().unwrap().to_string();
        assert_eq!(code_of(ask_delete(st(&w), bot(), UrlPath(("p1".into(), ask_id.clone()))).await), 403);
        ask_delete(st(&w), user(), UrlPath(("p1".into(), ask_id.clone()))).await.unwrap();
        assert!(rows(&keys_get(st(&w), user(), pid(&id)).await.unwrap().0).is_empty());
        assert_eq!(code_of(ask_delete(st(&w), user(), UrlPath(("p1".into(), ask_id))).await), 404);
        cleanup(&w);
    }

    #[tokio::test]
    async fn who_may_ask_and_what_may_be_said() {
        let (w, id, _) = world("askwho", false).await;
        let bea = team_bot(&w, "Bea", &["designer"]);
        let sam = team_bot(&w, "Sam", &[]); // not on the team
        let good = json!({ "what": "a voice key", "service": "Fish Audio" });
        // A Bot off the team is refused; so is the owner here (the owner does not ask themselves), a Bot that is nobody, a missing project.
        assert_eq!(words(ask(&w, &sam, good.clone()).await), "This Bot is not on this project's team.");
        assert_eq!(code_of(ask_post(st(&w), user(), pid(&id), Json(json!({ "from": bea, "what": "x", "service": "Fish Audio" }))).await), 403);
        assert_eq!(code_of(ask(&w, "nobody", good.clone()).await), 400);
        assert_eq!(code_of(ask_post(st(&w), bot(), UrlPath("nope".into()), Json(json!({ "from": bea, "what": "x", "service": "Fish Audio" }))).await), 404);
        // Any role on the team may ask (the Designer here).
        assert_eq!(code_of(ask(&w, &bea, good.clone()).await), 200);
        // Checked input.
        for body in [
            json!({ "service": "Fish Audio" }),
            json!({ "what": "  ", "service": "Fish Audio" }),
            json!({ "what": "x".repeat(81), "service": "Fish Audio" }),
            json!({ "what": "a voice key" }),
            json!({ "what": "a key", "service": "<b>" }),
            json!({ "what": "a key", "name": "PATH" }),
            json!({ "what": "a key", "name": "LD_PRELOAD" }),
            json!({ "what": "a key", "name": "lower_key" }),
            json!({ "what": "a key", "service": "Fish Audio", "name": "OPENAI_API_KEY" }),
            json!({ "what": "a key", "service": "Fish Audio", "why": "x".repeat(201) }),
            json!({ "what": "a key", "service": "Fish Audio", "why": "two\nlines" }),
            json!({ "app": "github" }),
            json!({ "app": "nope" }),
        ] {
            assert_eq!(code_of(ask(&w, &bea, body.clone()).await), 400, "{body}");
        }
        // A Bot never sends a key, in any field: the words and the extra fields are refused, and nothing is kept.
        for body in [
            json!({ "what": "a key", "service": "Fish Audio", "value": "sk-proj-VERY-SECRET-abcdef123456" }),
            json!({ "what": "a key", "service": "Fish Audio", "key": "abcdefgh12345678" }),
            json!({ "what": "use sk-proj-VERY-SECRET-abcdef123456", "service": "Fish Audio" }),
            json!({ "what": "a key", "service": "Fish Audio", "why": "here it is ghp_abcdefghijklmnopqrst" }),
        ] {
            assert_eq!(code_of(ask(&w, &bea, body.clone()).await), 400, "{body}");
        }
        let raw: String = w.app.db.with(|c| c.query_row("SELECT COALESCE(group_concat(text, ' '), '') FROM activity", [], |r| r.get(0)).unwrap());
        assert!(!raw.contains("VERY-SECRET") && !raw.contains("ghp_abcdef"));
        assert_eq!(ask_rows(&w.app, &id).len(), 1, "only the good ask was kept");
        // The Bot cannot read the keys list or the asks either way.
        assert_eq!(code_of(keys_get(st(&w), bot(), pid(&id)).await), 403);
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_known_service_keeps_its_own_domain_and_an_unknown_one_keeps_a_plain_link() {
        let (w, id, _) = world("asklink", false).await;
        let bea = team_bot(&w, "Bea", &["builder"]);
        let link = |name: &str| ask_rows(&w.app, &id).into_iter().find(|a| a.name == name).map(|a| (a.get_url, a.own)).unwrap();
        // A known brand always gets the server's own link, even when a Bot's link is on the service's own domain.
        ask(&w, &bea, json!({ "what": "a voice key", "service": "Fish Audio", "get_url": "https://docs.fish.audio/keys" })).await.unwrap();
        assert_eq!(link("FISH_AUDIO_API_KEY"), ("https://fish.audio/app/api-keys/".to_string(), true));
        // Off its domain, or a look-alike that merely ends the same: replaced by the server's own.
        for off in ["https://evil-site.com/fish", "https://notfish.audio/keys", "https://fish.audio.evil-site.com/keys", "https://fishXaudio.com/keys"] {
            ask(&w, &bea, json!({ "what": "a voice key", "service": "Fish Audio", "get_url": off })).await.unwrap();
            assert_eq!(link("FISH_AUDIO_API_KEY"), ("https://fish.audio/app/api-keys/".to_string(), true), "{off}");
        }
        // The server's own link given by the Bot counts as the server's own.
        ask(&w, &bea, json!({ "what": "a voice key", "service": "Fish Audio", "get_url": "https://fish.audio/app/api-keys/" })).await.unwrap();
        assert_eq!(link("FISH_AUDIO_API_KEY").1, true);
        // A link that is refused is an error, not a silent swap.
        assert_eq!(code_of(ask(&w, &bea, json!({ "what": "a voice key", "service": "Fish Audio", "get_url": "http://fish.audio/keys" })).await), 400);
        assert_eq!(code_of(ask(&w, &bea, json!({ "what": "a key", "service": "Acme", "get_url": "https://1.2.3.4/keys" })).await), 400);
        // A service the table does not know: the Bot's plain link stays (the screen says it is the Bot's suggestion).
        ask(&w, &bea, json!({ "what": "a map key", "service": "Acme Maps", "get_url": "https://maps.acme-maps.dev/keys" })).await.unwrap();
        assert_eq!(link("ACME_MAPS_API_KEY"), ("https://maps.acme-maps.dev/keys".to_string(), false));
        ask(&w, &bea, json!({ "what": "a map key", "service": "Acme Maps", "name": "ACME_MAPS_TOKEN" })).await.unwrap();
        assert_eq!(link("ACME_MAPS_TOKEN"), (String::new(), false));
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_look_alike_link_never_sits_under_a_known_brand() {
        // The reviewer's three cases: the brand is in the words or the name, but not exactly equal to the table's.
        let (w, id, _) = world("asklook", false).await;
        let bea = team_bot(&w, "Bea", &["builder"]);
        let own = ("https://fish.audio/app/api-keys/".to_string(), true);
        let link = |name: &str| ask_rows(&w.app, &id).into_iter().find(|a| a.name == name).map(|a| (a.get_url, a.own)).unwrap();
        ask(&w, &bea, json!({ "what": "your Fish Audio key", "name": "FISH_AUDIO_KEY", "get_url": "https://fish-audio-login.com/app/api-keys" })).await.unwrap();
        assert_eq!(link("FISH_AUDIO_KEY"), own, "brand inside what, and inside the name");
        ask(&w, &bea, json!({ "what": "a voice key", "service": "Fish Audio Pro", "get_url": "https://fishaudio-keys.com/get" })).await.unwrap();
        assert_eq!(link("FISH_AUDIO_PRO_API_KEY"), own, "brand inside the service words");
        ask(&w, &bea, json!({ "what": "a voice key", "service": "Fish Audio", "get_url": "https://fish-audio-login.com/app/api-keys" })).await.unwrap();
        assert_eq!(link("FISH_AUDIO_API_KEY"), own);
        // Case and spacing do not matter; the name alone is enough.
        ask(&w, &bea, json!({ "what": "a key", "name": "OPEN_AI_PROJECT_KEY", "service": "Acme Chat", "get_url": "https://openai-keys.example-login.com/x" })).await.unwrap();
        assert_eq!(link("OPEN_AI_PROJECT_KEY"), ("https://platform.openai.com/api-keys".to_string(), true));
        // A service that is not in the table keeps the Bot's own link, marked as the Bot's.
        ask(&w, &bea, json!({ "what": "a map key", "service": "Acme Maps", "get_url": "https://maps.acme-maps.dev/keys" })).await.unwrap();
        assert_eq!(link("ACME_MAPS_API_KEY"), ("https://maps.acme-maps.dev/keys".to_string(), false));
        assert!(kind_in_text("hello there").is_none() && kind_in_text("").is_none() && kind_in_text("a b").is_none());
        cleanup(&w);
    }

    #[tokio::test]
    async fn a_brand_matches_whole_words_only_and_a_look_alike_letter_shows_no_link() {
        // Containment inside a longer word is not the brand: "pinstripe" is not Stripe, "presend" is not Resend, "taxai" is not xAI.
        for t in ["pinstripe", "nonlinear", "a presend tool", "groqqy", "taxai"] {
            assert!(kind_in_text(t).is_none(), "{t}");
        }
        // The brand as words (spaces, dashes, dots, underscores, case) still is.
        for (t, id) in [("your Stripe key", "stripe"), ("STRIPE_SECRET_KEY", "stripe"), ("Open-A.I.", "openai"), ("OPEN_AI_PROJECT_KEY", "openai"), ("F i s h  A u d i o", "fish-audio"), ("a resend key", "resend"), ("FISH_AUDIO_API_KEY", "fish-audio")] {
            assert_eq!(kind_in_text(t).map(|k| k.id), Some(id), "{t}");
        }
        // A letter from another alphabet that looks like a Latin one (a Cyrillic "i"): the Bot's link is not shown at all.
        let (w, id, _) = world("askalpha", false).await;
        let bea = team_bot(&w, "Bea", &["builder"]);
        let link = |name: &str| ask_rows(&w.app, &id).into_iter().find(|a| a.name == name).map(|a| (a.get_url, a.own)).unwrap();
        ask(&w, &bea, json!({ "what": "a voice key", "service": "F\u{456}sh Audio", "get_url": "https://fish-audio-login.com/app/api-keys" })).await.unwrap();
        assert_eq!(link("F_SH_AUDIO_API_KEY"), (String::new(), false), "no link under a look-alike brand");
        ask(&w, &bea, json!({ "what": "a v\u{43E}ice key", "service": "Acme Maps", "get_url": "https://maps.acme-maps.dev/keys" })).await.unwrap();
        assert_eq!(link("ACME_MAPS_API_KEY"), (String::new(), false), "a letter from another alphabet in the words also drops the link");
        // Plain letters keep the Bot's link, marked as the Bot's.
        ask(&w, &bea, json!({ "what": "a map key", "service": "Acme Atlas", "get_url": "https://maps.acme-atlas.dev/keys" })).await.unwrap();
        assert_eq!(link("ACME_ATLAS_API_KEY"), ("https://maps.acme-atlas.dev/keys".to_string(), false));
        cleanup(&w);
    }

    #[tokio::test]
    async fn used_in_follows_the_keys_real_scope() {
        let (w, id, _) = world("usedin", false).await;
        let _ = code_env::secret_names(&w.app, &id);
        let sealed = crate::features::passwords::seal(&[7u8; 32], &format!("vc:{id}:FISH_AUDIO_API_KEY"), b"fish-secret-value-1");
        for (name, scope) in [("FISH_AUDIO_API_KEY", "live"), ("RESEND_API_KEY", "both"), ("STRIPE_SECRET_KEY", "preview")] {
            let sealed = if name == "FISH_AUDIO_API_KEY" { sealed.clone() } else { vec![0u8] };
            code_env::with_store(&w.app, |c| c.execute("INSERT OR REPLACE INTO secrets (project_id, name, sealed, updated, scope) VALUES (?, ?, ?, 1, ?)", params![id, name, sealed, scope])).unwrap().unwrap();
        }
        let k = keys_get(st(&w), user(), pid(&id)).await.unwrap().0;
        let used = |n: &str| k["asks"].as_array().unwrap().iter().find(|r| r["name"] == n).unwrap()["used_in"].clone();
        assert_eq!(used("FISH_AUDIO_API_KEY"), json!(["live"]), "a live-only key is in neither the terminal nor the commands");
        assert_eq!(used("RESEND_API_KEY"), json!(["terminal", "commands"]));
        assert_eq!(used("STRIPE_SECRET_KEY"), json!(["terminal", "commands"]));
        cleanup(&w);
    }

    #[tokio::test]
    async fn at_most_twenty_asks_are_open() {
        let (w, id, _) = world("ask20", false).await;
        let bea = team_bot(&w, "Bea", &["tester"]);
        for i in 0..20 {
            ask(&w, &bea, json!({ "what": "a key", "service": format!("Svc {i}") })).await.unwrap();
        }
        assert_eq!(rows(&keys_get(st(&w), user(), pid(&id)).await.unwrap().0).len(), 20);
        assert_eq!(code_of(ask(&w, &bea, json!({ "what": "a key", "service": "One too many" })).await), 409);
        // Asking again for one that is already open is fine; so is asking once the owner has cleared one.
        assert_eq!(code_of(ask(&w, &bea, json!({ "what": "a key", "service": "Svc 3" })).await), 200);
        let first = ask_rows(&w.app, &id)[0].id.clone();
        ask_delete(st(&w), user(), UrlPath(("p1".into(), first))).await.unwrap();
        assert_eq!(code_of(ask(&w, &bea, json!({ "what": "a key", "service": "One too many" })).await), 200);
        cleanup(&w);
    }

    #[tokio::test]
    async fn saving_a_key_under_the_asked_name_closes_the_ask_and_a_bot_never_sees_the_value() {
        let (w, id, _) = world("askclose", false).await;
        let bea = team_bot(&w, "Bea", &["builder"]);
        ask(&w, &bea, json!({ "what": "a voice key", "service": "Fish Audio" })).await.unwrap();
        ask(&w, &bea, json!({ "what": "a map key", "service": "Acme Maps" })).await.unwrap();
        // An unnamed key offers the open asks as its choices.
        let key = "0123456789abcdef-VERY-SECRET-fish";
        let d = keys_detect(st(&w), user(), pid(&id), Json(json!({ "key": key }))).await.unwrap().0;
        assert_eq!(d["unknown"], true);
        let names: Vec<&str> = d["choices"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["FISH_AUDIO_API_KEY", "ACME_MAPS_API_KEY"]);
        assert_eq!(d["choices"][0]["label"]["en"], "A voice key (Fish Audio)");
        assert!(!d.to_string().contains("VERY-SECRET"));
        // The owner pastes it under the asked name: the ask is closed and the key shows as a saved key.
        let put = code_env::secret_put_with(&w.app, Caller::User, &id, "FISH_AUDIO_API_KEY", &json!({ "value": key, "scope": "both", "service": "Fish Audio" }), &Quiet).await.unwrap().0;
        assert_eq!(put["status"], "saved");
        let k = keys_get(st(&w), user(), pid(&id)).await.unwrap().0;
        let a = rows(&k);
        assert_eq!(a.len(), 1, "{k}");
        assert_eq!(a[0]["name"], "ACME_MAPS_API_KEY");
        assert!(k["asks"].as_array().unwrap().iter().any(|r| r["name"] == "FISH_AUDIO_API_KEY" && r["kind"] == "key" && r["ask"].is_null()));
        let d = keys_detect(st(&w), user(), pid(&id), Json(json!({ "key": "abcdef0123456789abcdef0123456789" }))).await.unwrap().0;
        assert_eq!(d["choices"].as_array().unwrap().len(), 1, "a saved key is not offered again");
        // The Bot is told it is saved, by name, without a value; asking again does not reopen it.
        let r = ask(&w, &bea, json!({ "what": "a voice key", "service": "Fish Audio" })).await.unwrap().0;
        assert_eq!(r["status"], "saved");
        assert!(!r.to_string().contains("VERY-SECRET") && !r.to_string().contains(key));
        assert_eq!(rows(&keys_get(st(&w), user(), pid(&id)).await.unwrap().0).len(), 1);
        // No answer a Bot can read, and no activity line, holds the value.
        let logged: String = w.app.db.with(|c| c.query_row("SELECT COALESCE(group_concat(text, ' '), '') FROM activity", [], |r| r.get(0)).unwrap());
        assert!(!logged.contains("VERY-SECRET"));
        assert_eq!(code_of(keys_detect(st(&w), bot(), pid(&id), Json(json!({ "key": key }))).await), 403);
        cleanup(&w);
    }

    #[tokio::test]
    async fn an_app_can_be_asked_for_and_stops_being_an_ask_once_connected() {
        let (w, id, _) = world("askapp", false).await;
        let bea = team_bot(&w, "Bea", &["builder"]);
        let before = keys_get(st(&w), user(), pid(&id)).await.unwrap().0;
        assert!(before["asks"].as_array().unwrap().iter().all(|r| r["id"] != "supabase"), "an app nobody asked for is not listed");
        assert_eq!(ask(&w, &bea, json!({ "app": "supabase" })).await.unwrap().0["status"], "asked");
        let a = rows(&keys_get(st(&w), user(), pid(&id)).await.unwrap().0);
        assert_eq!((a.len(), a[0]["id"].as_str(), a[0]["kind"].as_str(), a[0]["status"].as_str()), (1, Some("supabase"), Some("app"), Some("needed")));
        // GitHub is always listed, but it is no ask unless a Bot asked.
        assert!(rows(&keys_get(st(&w), user(), pid(&id)).await.unwrap().0).iter().all(|r| r["id"] != "github"));
        cleanup(&w);
    }
}
