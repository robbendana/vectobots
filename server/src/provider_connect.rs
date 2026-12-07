//! "Paste the key and the app does the rest": recognise the service from the key, check the key
//! works, list the service's models, and switch the provider on.
//!
//! The key is only ever sent to the service's own official address, over https. A key that
//! doesn't say which service it is from is tried against at most the few services whose keys look
//! like it, one at a time (a mismatch only shows that service a key that isn't its own).

use crate::providers::{self, Added, ProviderModel};
use serde_json::{Value, json};

/// A service we know how to talk to.
pub struct Service {
    pub id: &'static str,
    pub label: &'static str,
    /// Already built in (Anthropic, DeepSeek, OpenRouter): connecting only saves the key.
    pub builtin: bool,
    /// "anthropic" or "openai": the API style the service speaks.
    pub api: &'static str,
    /// Where chat requests go (OpenAI-style services).
    pub base: &'static str,
    /// Where the list of models is read.
    pub models_url: &'static str,
    /// Keys from this service start like this.
    pub prefixes: &'static [&'static str],
    pub note: &'static str,
    /// Services with no model list to read: the models to offer (checked with a test message).
    pub models_static: &'static [&'static str],
}

pub const SERVICES: &[Service] = &[
    Service { id: "anthropic-api", label: "Anthropic", builtin: true, api: "anthropic", base: "", models_url: "https://api.anthropic.com/v1/models", prefixes: &["sk-ant-"], note: "", models_static: &[] },
    Service { id: "openrouter", label: "OpenRouter", builtin: true, api: "anthropic", base: "", models_url: "https://openrouter.ai/api/v1/key", prefixes: &["sk-or-"], note: "", models_static: &[] },
    Service { id: "deepseek", label: "DeepSeek", builtin: true, api: "anthropic", base: "", models_url: "https://api.deepseek.com/models", prefixes: &["sk-"], note: "", models_static: &[] },
    Service { id: "openai", label: "OpenAI", builtin: false, api: "openai", base: "https://api.openai.com/v1", models_url: "https://api.openai.com/v1/models", prefixes: &["sk-proj-", "sk-svcacct-", "sk-"], note: "OpenAI models, paid from your OpenAI balance.", models_static: &[] },
    Service { id: "gemini", label: "Google Gemini", builtin: false, api: "openai", base: "https://generativelanguage.googleapis.com/v1beta/openai", models_url: "https://generativelanguage.googleapis.com/v1beta/openai/models", prefixes: &["AIza"], note: "Google Gemini models, paid from your Google AI account.", models_static: &[] },
    Service { id: "groq", label: "Groq", builtin: false, api: "openai", base: "https://api.groq.com/openai/v1", models_url: "https://api.groq.com/openai/v1/models", prefixes: &["gsk_"], note: "Fast open models on Groq.", models_static: &[] },
    Service { id: "xai", label: "xAI", builtin: false, api: "openai", base: "https://api.x.ai/v1", models_url: "https://api.x.ai/v1/models", prefixes: &["xai-"], note: "xAI Grok models.", models_static: &[] },
    Service { id: "cerebras", label: "Cerebras", builtin: false, api: "openai", base: "https://api.cerebras.ai/v1", models_url: "https://api.cerebras.ai/v1/models", prefixes: &["csk-"], note: "Open models on Cerebras.", models_static: &[] },
    Service { id: "fireworks", label: "Fireworks", builtin: false, api: "openai", base: "https://api.fireworks.ai/inference/v1", models_url: "https://api.fireworks.ai/inference/v1/models", prefixes: &["fw_"], note: "Open models on Fireworks.", models_static: &[] },
    Service { id: "moonshot", label: "Moonshot (Kimi)", builtin: false, api: "openai", base: "https://api.moonshot.ai/v1", models_url: "https://api.moonshot.ai/v1/models", prefixes: &["sk-"], note: "Kimi models from Moonshot.", models_static: &[] },
    Service { id: "nvidia", label: "NVIDIA NIM", builtin: false, api: "openai", base: "https://integrate.api.nvidia.com/v1", models_url: "https://integrate.api.nvidia.com/v1/models", prefixes: &["nvapi-"], note: "Models hosted by NVIDIA.", models_static: &[] },
    Service { id: "vercel", label: "Vercel AI Gateway", builtin: false, api: "openai", base: "https://ai-gateway.vercel.sh/v1", models_url: "https://ai-gateway.vercel.sh/v1/models", prefixes: &["vck_"], note: "Many models through your Vercel AI Gateway.", models_static: &[] },
    Service { id: "perplexity", label: "Perplexity", builtin: false, api: "openai", base: "https://api.perplexity.ai", models_url: "", prefixes: &["pplx-"], note: "Perplexity Sonar models (they search the web, and can't use tools).", models_static: &["sonar-pro", "sonar", "sonar-reasoning-pro"] },
    Service { id: "qwen", label: "Alibaba Qwen", builtin: false, api: "openai", base: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1", models_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1/models", prefixes: &[], note: "Qwen models from Alibaba Cloud.", models_static: &[] },
    Service { id: "zhipu", label: "Zhipu GLM", builtin: false, api: "openai", base: "https://api.z.ai/api/paas/v4", models_url: "https://api.z.ai/api/paas/v4/models", prefixes: &[], note: "GLM models from Zhipu (Z.ai).", models_static: &[] },
    Service { id: "minimax", label: "MiniMax", builtin: false, api: "openai", base: "https://api.minimax.io/v1", models_url: "https://api.minimax.io/v1/models", prefixes: &[], note: "MiniMax models.", models_static: &[] },
    // No telltale start: only used when the person says which one it is.
    Service { id: "mistral", label: "Mistral", builtin: false, api: "openai", base: "https://api.mistral.ai/v1", models_url: "https://api.mistral.ai/v1/models", prefixes: &[], note: "Mistral models.", models_static: &[] },
    Service { id: "together", label: "Together", builtin: false, api: "openai", base: "https://api.together.xyz/v1", models_url: "https://api.together.xyz/v1/models", prefixes: &[], note: "Open models on Together.", models_static: &[] },
];

pub fn service(id: &str) -> Option<&'static Service> {
    SERVICES.iter().find(|s| s.id == id)
}

/// The services this key could belong to, most likely first. Empty = no idea.
pub fn candidates(key: &str) -> Vec<&'static Service> {
    let mut hits: Vec<(&Service, usize)> = SERVICES.iter().filter_map(|s| s.prefixes.iter().filter(|p| key.starts_with(**p)).map(|p| p.len()).max().map(|n| (s, n))).collect();
    hits.sort_by_key(|(_, n)| std::cmp::Reverse(*n)); // the most specific start first
    // A telltale start (sk-ant-, sk-or-, AIza...): that service only, so the key goes nowhere else.
    if hits.first().is_some_and(|(_, n)| *n > 3) {
        let best = hits[0].1;
        hits.retain(|(_, n)| *n == best);
    }
    let mut out: Vec<&Service> = hits.into_iter().map(|(s, _)| s).collect();
    // A plain "sk-" key: DeepSeek's are "sk-" and 32 hex characters; the others are longer.
    let hex32 = key.strip_prefix("sk-").is_some_and(|r| r.len() == 32 && r.chars().all(|c| c.is_ascii_hexdigit()));
    if hex32
        && let Some(i) = out.iter().position(|s| s.id == "deepseek")
    {
        let d = out.remove(i);
        out.insert(0, d);
    }
    if key.starts_with("sk-") && !hex32 {
        // DeepSeek last for the long form.
        if let Some(i) = out.iter().position(|s| s.id == "deepseek") {
            let d = out.remove(i);
            out.push(d);
        }
    }
    out
}

/// Reads the model list with the key. Ok(ids, newest first) means the key works.
async fn probe(s: &Service, key: &str) -> Result<Vec<String>, (u16, String)> {
    if s.models_url.is_empty() {
        return Ok(s.models_static.iter().map(|m| m.to_string()).collect()); // checked by the test message after
    }
    let mut req = providers::client().get(s.models_url).timeout(std::time::Duration::from_secs(20));
    req = if s.id == "anthropic-api" { req.header("x-api-key", key).header("anthropic-version", "2023-06-01") } else { req.bearer_auth(key) };
    let res = req.send().await.map_err(|_| (0, format!("Couldn't reach {}. Check the connection and try again.", s.label)))?;
    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        return Err((status, res.text().await.unwrap_or_default().chars().take(200).collect()));
    }
    let v: Value = res.json().await.map_err(|_| (status, "Unexpected answer".to_string()))?;
    let list = v["data"].as_array().or(v["models"].as_array()).cloned().unwrap_or_default();
    let mut ids: Vec<(i64, String)> = list
        .iter()
        .filter_map(|m| {
            let id = m["id"].as_str().or(m["name"].as_str())?;
            let created = m["created"].as_i64().or_else(|| m["created_at"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok().map(|d| d.timestamp()))).unwrap_or(0);
            let clean = {
                #[cfg(feature = "saas")]
                { crate::openai_bridge::clean_model(id) }
                #[cfg(not(feature = "saas"))]
                { id.strip_prefix("models/").unwrap_or(id).to_string() }
            };
            Some((created, clean))
        })
        .filter(|(_, id)| chat_model(id))
        .collect();
    ids.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    ids.dedup_by(|a, b| a.1 == b.1);
    Ok(ids.into_iter().take(150).map(|x| x.1).collect())
}

/// Leaves out models that can't chat: embeddings, speech, images, moderation.
fn chat_model(id: &str) -> bool {
    let l = id.to_lowercase();
    !["sora", "codex", "computer-use", "learnlm", "gemma", "search", "deep-research", "robotics", "embed", "whisper", "tts", "dall-e", "moderation", "transcribe", "realtime", "image", "audio", "imagen", "veo", "guard", "rerank", "aqa", "babbage", "davinci", "speech"].iter().any(|w| l.contains(w))
}

/// Sends a one-line message through the provider the way a Bot would. Costs a fraction of a cent.
async fn chat_test(p: &providers::Provider, model: &str) -> Result<(), String> {
    use axum::http::Method;
    use futures_util::StreamExt;
    let body = json!({ "model": model, "max_tokens": 16, "stream": false, "messages": [{ "role": "user", "content": "Say hi." }] });
    let res = providers::forward(p, None, Method::POST, "v1/messages", None, &axum::http::HeaderMap::new(), serde_json::to_vec(&body).unwrap().into()).await;
    let status = res.status();
    let mut data = Vec::new();
    let mut s = res.into_body().into_data_stream();
    while let Some(Ok(c)) = s.next().await {
        data.extend_from_slice(&c);
        if data.len() > 20_000 {
            break;
        }
    }
    let v: Value = serde_json::from_slice(&data).unwrap_or(Value::Null);
    if status.is_success() {
        Ok(())
    } else {
        let msg: String = v["error"]["message"].as_str().unwrap_or("The test message failed.").chars().take(200).collect();
        Err(if matches!(v["error"]["type"].as_str(), Some("authentication_error" | "permission_error")) { format!("AUTH:{msg}") } else { msg })
    }
}

fn models_of(ids: &[String]) -> Vec<ProviderModel> {
    ids.iter().map(|m| ProviderModel { id: m.clone(), label: m.clone() }).collect()
}

/// The answer to "connect this key": what was recognised and what works.
/// `gate` is asked (with the provider's id) just before a key is saved: it says no when the plan doesn't allow another key.
/// Which service a pasted key looks like, worked out from the key alone (no network). The app shows it while it checks.
pub fn detect(key: &str) -> Option<&'static str> {
    let c = candidates(key.trim());
    if c.len() == 1 { Some(c[0].label) } else { None }
}

pub async fn connect(key: &str, service_id: Option<&str>, custom_url: Option<&str>, gate: &(dyn Fn(&str) -> Result<(), String> + Sync)) -> Result<Value, String> {
    let key = key.trim().to_string();
    if key.len() < 8 || key.len() > 600 || key.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("That doesn't look like a key. Paste the whole key, nothing else.".into());
    }
    // A service that isn't in the list: its own address, OpenAI-style.
    let custom_service;
    let tries: Vec<&Service> = if let Some(url) = custom_url.filter(|u| !u.trim().is_empty()) {
        let url = url.trim().trim_end_matches('/');
        if !url.starts_with("https://") || url.contains(char::is_whitespace) || url.len() > 200 {
            return Err("The address must start with https://".into());
        }
        let host = crate::vault::host(url).replace(':', "-");
        let id = format!("custom-{}", crate::vault::slug(&host));
        let leaked = |s: String| -> &'static str { Box::leak(s.into_boxed_str()) };
        custom_service = Service { id: leaked(id), label: leaked(host), builtin: false, api: "openai", base: leaked(url.to_string()), models_url: leaked(format!("{url}/models")), prefixes: &[], note: "Models from a service you added.", models_static: &[] };
        vec![&custom_service]
    } else if let Some(id) = service_id.filter(|s| !s.is_empty()) {
        vec![service(id).ok_or("Unknown service")?]
    } else {
        candidates(&key)
    };
    if tries.is_empty() {
        return Err("UNKNOWN".into()); // the app then asks which service it is
    }
    let mut last: Option<(u16, String, &Service)> = None;
    for s in tries {
        match probe(s, &key).await {
            Ok(ids) => return finish(s, &key, ids, gate).await,
            Err((code, msg)) => {
                let refused = matches!(code, 400 | 401 | 403);
                last = Some((code, msg, s));
                if !refused {
                    break; // busy or down: don't hand the key to the next service
                }
            }
        }
    }
    let (code, msg, s) = last.unwrap();
    if matches!(code, 400 | 401 | 403) && key.starts_with("sk-") && service_id.is_none() && custom_url.is_none() {
        return Err("UNKNOWN".into()); // a plain sk- key none of the guesses took: ask which service it is
    }
    Err(if matches!(code, 400 | 401 | 403) {
        format!("{} didn't accept this key. Check that you copied all of it.", s.label)
    } else if code == 0 {
        msg
    } else {
        format!("{} answered with an error ({code}). Try again in a minute.", s.label)
    })
}

/// The key store's name for a service: lowercase letters, digits and _ only.
fn cred_name(id: &str) -> String {
    format!("{}_api_key", id.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect::<String>())
}

async fn finish(s: &Service, key: &str, ids: Vec<String>, gate: &(dyn Fn(&str) -> Result<(), String> + Sync)) -> Result<Value, String> {
    let p = if s.builtin {
        let p = providers::get(s.id).ok_or("That provider isn't on this server.")?;
        gate(&p.id)?;
        providers::save_key(p, key)?;
        p
    } else {
        if ids.is_empty() {
            return Err(format!("{} accepted the key but lists no chat models for it.", s.label));
        }
        let id = s.id.to_string();
        let a = Added {
            credential: cred_name(&id),
            id,
            label: s.label.to_string(),
            note: s.note.to_string(),
            api: s.api.to_string(),
            base_url: s.base.to_string(),
            auth: "bearer".into(),
            models: models_of(&ids),
        };
        gate(&a.id)?;
        let had_key = providers::credential(&a.credential).is_some();
        providers::save_named_key(&a.credential, key)?;
        match providers::add_from_app(a) {
            Ok(p) => p,
            Err(e) => {
                if !had_key {
                    let _ = providers::remove_named_key(&cred_name(s.id)); // never delete a key that was already there
                }
                return Err(e);
            }
        }
    };
    // Test it like a Bot would. The first model that answers becomes the default (the newest in a list
    // is sometimes one that can't chat), so try a few.
    let mut p = p;
    let mut tested: Option<Result<(), String>> = None;
    if p.is_openai() {
        let tries: Vec<String> = p.models.iter().take(6).map(|m| m.id.clone()).collect();
        let began = std::time::Instant::now();
        for (i, m) in tries.iter().enumerate() {
            // A test message never waits long: a service that lists models but never answers must not hold the screen.
            if began.elapsed() > std::time::Duration::from_secs(30) {
                break;
            }
            let r = match tokio::time::timeout(std::time::Duration::from_secs(12), chat_test(p, m)).await {
                Ok(r) => r,
                Err(_) => Err("The test message took too long. The key was saved; try a message to a Bot.".to_string()),
            };
            let ok = r.is_ok();
            if tested.is_none() || ok {
                tested = Some(r);
            }
            if ok {
                if i > 0 {
                    let mut a = providers::added(&p.id).ok_or("Lost the provider")?;
                    let at = a.models.iter().position(|x| &x.id == m).unwrap();
                    let chosen = a.models.remove(at);
                    a.models.insert(0, chosen);
                    p = providers::add_from_app(a)?;
                }
                break;
            }
        }
    }
    // A key the service refuses at chat time (some services list models without a key): undo and say so.
    if let Some(Err(e)) = &tested
        && e.starts_with("AUTH:")
        && !s.builtin
    {
        let _ = providers::remove_from_app(&p.id);
        return Err(format!("{} didn't accept this key. Check that you copied all of it.", s.label));
    }
    let tested = tested.map(|t| t.map_err(|e| e.trim_start_matches("AUTH:").to_string()));
    let test_model = p.models.first().map(|m| m.id.clone());
    println!("AI provider: {} connected from the app ({} models)", p.label, ids.len());
    Ok(json!({
        "id": p.id, "label": p.label, "models": p.models.len().max(ids.len()), "default": test_model,
        "tested": tested.as_ref().map(|t| t.is_ok()), "testError": tested.and_then(|t| t.err()),
    }))
}

/// Re-reads a provider's model list (for providers added from the app).
pub async fn refresh(id: &str) -> Result<Value, String> {
    let p = providers::get(id).filter(|p| p.custom).ok_or("Only providers added from the app have a model list to refresh.")?;
    let s = service(id).ok_or("Can't refresh this one: connect it again by pasting its key.")?;
    let key = providers::credential(p.credential.as_deref().unwrap_or("")).ok_or("This provider has no key.")?;
    let ids = probe(s, &key).await.map_err(|(c, m)| if c == 401 || c == 403 { format!("{} no longer accepts the key.", s.label) } else { m })?;
    finish(s, &key, ids, &|_| Ok(())).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(k: &str) -> Vec<&'static str> {
        candidates(k).iter().map(|s| s.id).collect()
    }

    #[test]
    fn keys_are_recognised_from_their_start() {
        assert_eq!(ids("sk-ant-api03-abcdefgh")[0], "anthropic-api");
        assert_eq!(ids("sk-or-v1-abcdefgh")[0], "openrouter");
        assert_eq!(ids("AIzaSyAbcdefghijkl"), ["gemini"]);
        assert_eq!(ids("gsk_abcdefghijkl"), ["groq"]);
        assert_eq!(ids("xai-abcdefghijkl"), ["xai"]);
        assert_eq!(ids("nvapi-abcdefghijkl"), ["nvidia"]);
        assert_eq!(ids("vck_abcdefghijkl"), ["vercel"]);
        assert_eq!(ids("pplx-abcdefghijkl"), ["perplexity"]);
        assert_eq!(ids("sk-proj-abcdefghijk")[0], "openai");
        assert!(ids("abcdefghijklmnop").is_empty());
    }

    #[test]
    fn plain_sk_keys_try_deepseek_first_only_when_they_look_like_its_keys() {
        assert_eq!(ids("sk-0123456789abcdef0123456789abcdef")[0], "deepseek");
        let long = format!("sk-{}", "Ab1".repeat(16));
        assert_eq!(ids(&long).last().copied(), Some("deepseek"));
        assert_eq!(ids(&long)[0], "openai");
    }

    #[test]
    fn only_chat_models_are_listed() {
        assert!(chat_model("gpt-x"));
        assert!(!chat_model("text-embedding-3-large"));
        assert!(!chat_model("whisper-1"));
    }
}
