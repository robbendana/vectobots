//! Google Cloud Service Account OAuth2 (RS256 JWT), Speech-to-Text, and Chirp 3 HD TTS.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use reqwest::redirect::Policy;
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEFAULT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";
const CLOUD_SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform";
const STT_URL: &str = "https://speech.googleapis.com/v1/speech:recognize";
const TTS_URL: &str = "https://texttospeech.googleapis.com/v1/text:synthesize";
const MAX_SA_BYTES: usize = 64 * 1024;

#[derive(Clone)]
pub struct ServiceAccount {
    pub client_email: String,
    pub private_key: String,
    pub token_uri: String,
}

impl std::fmt::Debug for ServiceAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceAccount")
            .field("client_email", &self.client_email)
            .field("private_key", &"[REDACTED]")
            .field("token_uri", &self.token_uri)
            .finish()
    }
}

#[derive(Clone)]
struct CachedToken {
    access_token: String,
    expires_at_ms: i64,
}

impl std::fmt::Debug for CachedToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CachedToken")
            .field("access_token", &"[REDACTED]")
            .field("expires_at_ms", &self.expires_at_ms)
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SttResult {
    pub transcript: String,
    pub language_code: String,
}

#[derive(Clone)]
pub enum SpeechBackend {
    Mock,
    Gcp(Arc<GcpClient>),
    Local(super::local::LocalSpeech),
}

pub struct GcpClient {
    sa: ServiceAccount,
    http: reqwest::Client,
    token: Mutex<Option<CachedToken>>,
}

pub fn mock_mode() -> bool {
    cfg!(test)
        || std::env::var("VOICE_V2_MOCK")
            .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

pub fn resolve_credentials() -> Option<ServiceAccount> {
    if let Some(raw) = crate::providers::credential("gcp_sa")
        && let Ok(sa) = parse_service_account(&raw)
    {
        return Some(sa);
    }
    let path_or_json = std::env::var("GOOGLE_APPLICATION_CREDENTIALS").ok()?;
    let trimmed = path_or_json.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{') {
        return parse_service_account(trimmed).ok();
    }
    let meta = std::fs::metadata(trimmed).ok()?;
    if !meta.is_file() || meta.len() > MAX_SA_BYTES as u64 {
        return None;
    }
    let raw = std::fs::read_to_string(trimmed).ok()?;
    parse_service_account(&raw).ok()
}

pub fn parse_service_account(raw: &str) -> Result<ServiceAccount, String> {
    let v: Value = serde_json::from_str(raw)
        .map_err(|_| "Service account JSON could not be parsed.".to_string())?;
    let email = v["client_email"].as_str().unwrap_or("").trim();
    let pem = v["private_key"].as_str().unwrap_or("").trim();
    let token_uri = v["token_uri"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_TOKEN_URI);
    if email.is_empty() || pem.is_empty() || !email.contains('@') {
        return Err("Service account JSON is missing client_email or private_key.".to_string());
    }
    if token_uri != DEFAULT_TOKEN_URI {
        return Err("Service account token_uri must point to https://oauth2.googleapis.com/token.".to_string());
    }
    load_rsa_key(pem)?;
    Ok(ServiceAccount {
        client_email: email.to_string(),
        private_key: pem.to_string(),
        token_uri: token_uri.to_string(),
    })
}

fn load_rsa_key(pem: &str) -> Result<rsa::RsaPrivateKey, String> {
    rsa::RsaPrivateKey::from_pkcs8_pem(pem)
        .or_else(|_| rsa::RsaPrivateKey::from_pkcs1_pem(pem))
        .map_err(|_| "Service account private_key is not a valid RSA PEM key.".to_string())
}

pub fn build_jwt_assertion(sa: &ServiceAccount, now_secs: i64) -> Result<String, String> {
    let key = load_rsa_key(&sa.private_key)?;
    let head = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
    let claims = json!({
        "iss": sa.client_email,
        "scope": CLOUD_SCOPE,
        "aud": sa.token_uri,
        "iat": now_secs - 30,
        "exp": now_secs + 3300,
    });
    let body = URL_SAFE_NO_PAD.encode(claims.to_string());
    let msg = format!("{head}.{body}");
    let signer = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(key);
    let sig = signer.sign(msg.as_bytes());
    Ok(format!("{msg}.{}", URL_SAFE_NO_PAD.encode(sig.to_bytes())))
}

pub fn build_stt_body(pcm16: &[u8], hints: &[String]) -> Value {
    let mut cfg = json!({
        "encoding": "LINEAR16", "sampleRateHertz": 16000, "languageCode": "en-US",
        "alternativeLanguageCodes": ["es-MX"], "model": "latest_short", "enableAutomaticPunctuation": true
    });
    if !hints.is_empty() {
        cfg["speechContexts"] = json!([{ "phrases": hints, "boost": 12.0 }]);
    }
    json!({ "config": cfg, "audio": { "content": STANDARD.encode(pcm16) } })
}

impl GcpClient {
    pub fn new(sa: ServiceAccount) -> Result<Self, String> {
        let http = reqwest::Client::builder().redirect(Policy::none()).tcp_nodelay(true).timeout(Duration::from_secs(20))
            .build().map_err(|_| "Could not initialize HTTP client.".to_string())?;
        Ok(Self { sa, http, token: Mutex::new(None) })
    }

    async fn bearer_token(&self) -> Result<String, String> {
        let now_ms = now_ms();
        if let Ok(guard) = self.token.lock() && let Some(ref c) = *guard && c.expires_at_ms > now_ms + 60_000 {
            return Ok(c.access_token.clone());
        }
        let assertion = build_jwt_assertion(&self.sa, now_ms / 1000)?;
        let resp = self.http.post(&self.sa.token_uri)
            .form(&[("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"), ("assertion", assertion.as_str())])
            .send().await.map_err(|_| "Could not reach Google OAuth to authenticate.".to_string())?;
        if !resp.status().is_success() {
            return Err(format!("Google OAuth refused the service account ({}).", resp.status()));
        }
        let v: Value = resp.json().await.map_err(|_| "Google OAuth returned an unexpected response.".to_string())?;
        let access = v["access_token"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| "Google OAuth did not return an access token.".to_string())?;
        let ttl_secs = v["expires_in"].as_i64().unwrap_or(3600).clamp(120, 3600);
        if let Ok(mut guard) = self.token.lock() {
            *guard = Some(CachedToken { access_token: access.to_string(), expires_at_ms: now_ms + ttl_secs * 1000 });
        }
        Ok(access.to_string())
    }

    pub async fn recognize(&self, pcm16: &[u8], hints: &[String]) -> Result<SttResult, String> {
        if pcm16.len() < 320 { return Ok(SttResult { transcript: String::new(), language_code: "en-US".into() }); }
        let tok = self.bearer_token().await?;
        let body = build_stt_body(pcm16, hints);
        let resp = self.http.post(STT_URL).bearer_auth(&tok).json(&body).send().await.map_err(|_| "Speech recognition request failed.".to_string())?;
        if !resp.status().is_success() { return Err(format!("Speech recognition returned {}.", resp.status())); }
        let v: Value = resp.json().await.map_err(|_| "Bad STT response.".to_string())?;
        Ok(parse_stt_response(&v))
    }

    pub async fn synthesize(&self, text: &str, bot_voice: &str, speed: f64, lang_hint: &str) -> Result<Vec<u8>, String> {
        let tok = self.bearer_token().await?;
        let lang = detect_lang(text, Some(lang_hint));
        let voice_name = chirp_voice_name(bot_voice, lang);
        let body = json!({
            "input": { "text": text }, "voice": { "languageCode": lang, "name": voice_name },
            "audioConfig": { "audioEncoding": "LINEAR16", "sampleRateHertz": 24000, "speakingRate": speed.clamp(0.8, 1.25) }
        });
        let resp = self.http.post(TTS_URL).bearer_auth(&tok).json(&body).send().await.map_err(|_| "Text-to-speech request failed.".to_string())?;
        if !resp.status().is_success() { return Err(format!("Text-to-speech returned {}.", resp.status())); }
        let v: Value = resp.json().await.map_err(|_| "Bad TTS response.".to_string())?;
        let b64 = v["audioContent"].as_str().ok_or_else(|| "TTS returned empty audio.".to_string())?;
        let raw = STANDARD.decode(b64).map_err(|_| "TTS returned corrupt audio.".to_string())?;
        Ok(strip_wav_header(&raw).to_vec())
    }
}

impl SpeechBackend {
    pub fn from_env() -> Result<Self, String> {
        static CLIENT_CACHE: std::sync::LazyLock<Mutex<Option<(String, String, String, Arc<GcpClient>)>>> =
            std::sync::LazyLock::new(|| Mutex::new(None));
        if let Some(sa) = resolve_credentials() {
            if let Ok(mut guard) = CLIENT_CACHE.lock() {
                if let Some((email, key, uri, client)) = guard.as_ref()
                    && *email == sa.client_email
                    && *key == sa.private_key
                    && *uri == sa.token_uri
                {
                    return Ok(Self::Gcp(client.clone()));
                }
                let client = Arc::new(GcpClient::new(sa.clone())?);
                *guard = Some((sa.client_email, sa.private_key, sa.token_uri, client.clone()));
                return Ok(Self::Gcp(client));
            }
            return Ok(Self::Gcp(Arc::new(GcpClient::new(sa)?)));
        }
        if mock_mode() { return Ok(Self::Mock); }
        Err("Google Cloud voice credentials are not set up on the server yet.".to_string())
    }

    pub fn local_from_env() -> Self {
        Self::Local(super::local::LocalSpeech::from_env())
    }

    pub fn is_local(&self) -> bool {
        matches!(self, Self::Local(_))
    }

    pub fn local_tts_mode(&self) -> &'static str {
        match self {
            Self::Local(l) => l.mode.as_str(),
            _ => "none",
        }
    }

    pub async fn warmup(&self) {
        if let Self::Gcp(c) = self { let _ = c.bearer_token().await; }
    }

    pub async fn recognize(&self, pcm16: &[u8], hints: &[String]) -> Result<SttResult, String> {
        match self {
            Self::Gcp(c) => c.recognize(pcm16, hints).await,
            Self::Mock | Self::Local(_) => Ok(SttResult { transcript: String::new(), language_code: "en-US".to_string() }),
        }
    }

    pub async fn synthesize(&self, text: &str, bot_voice: &str, speed: f64, lang_hint: &str) -> Result<Vec<u8>, String> {
        match self {
            Self::Gcp(c) => c.synthesize(text, bot_voice, speed, lang_hint).await,
            Self::Local(l) => Ok(l.synthesize(text, speed).await.unwrap_or_default()),
            Self::Mock => {
                let _ = (text, bot_voice, speed, lang_hint);
                Ok(vec![0u8; 2400])
            }
        }
    }

    /// Synthesize 24 kHz mono PCM for audio backends, returning `None` when a local session delegates TTS to browser speech synthesis.
    pub async fn synthesize_or_browser(&self, text: &str, bot_voice: &str, speed: f64, lang_hint: &str) -> Result<Option<Vec<u8>>, String> {
        match self {
            Self::Local(l) => Ok(l.synthesize(text, speed).await),
            _ => self.synthesize(text, bot_voice, speed, lang_hint).await.map(Some),
        }
    }
}

pub fn parse_stt_response(v: &Value) -> SttResult {
    let mut parts = Vec::new();
    let mut lang = "en-US".to_string();
    if let Some(results) = v["results"].as_array() {
        for r in results {
            if let Some(t) = r["alternatives"][0]["transcript"].as_str() {
                let trimmed = t.trim();
                if !trimmed.is_empty() {
                    parts.push(trimmed);
                }
            }
            if let Some(lc) = r["languageCode"].as_str() {
                lang = lc.to_string();
            }
        }
    }
    SttResult { transcript: parts.join(" "), language_code: lang }
}

pub fn detect_lang(text: &str, hint: Option<&str>) -> &'static str {
    let lower = format!(" {} ", text.to_ascii_lowercase());
    let has_es_chars = text.chars().any(|c| matches!(c, 'á' | 'é' | 'í' | 'ó' | 'ú' | 'ñ' | 'ü' | '¿' | '¡'));
    let es_markers = [
        " el ", " la ", " los ", " las ", " de ", " del ", " en ", " con ", " sin ", " ni ",
        " que ", " para ", " por ", " tus ", " hola ", " gracias ", " buenos ",
    ];
    let es_hits = es_markers.iter().filter(|m| lower.contains(**m)).count();
    if has_es_chars || es_hits >= 2 {
        "es-US"
    } else if hint.is_some_and(|h| h.to_ascii_lowercase().starts_with("es")) && es_hits >= 1 {
        "es-US"
    } else {
        "en-US"
    }
}

pub const SUPPORTED_VOICES: &[&str] = &[
    "Kore", "Puck", "Charon", "Zephyr", "Aoede", "Sulafat",
    "Achird", "Schedar", "Gacrux", "Vindemiatrix", "Umbriel", "Sadaltager",
    "Leda", "Fenrir", "Orus",
];

pub fn chirp_voice_name(bot_voice: &str, lang: &str) -> String {
    let speaker = SUPPORTED_VOICES.iter().copied().find(|v| *v == bot_voice).unwrap_or("Kore");
    let prefix = if lang.starts_with("es") { "es-US" } else { "en-US" };
    format!("{prefix}-Chirp3-HD-{speaker}")
}

pub fn strip_wav_header(raw: &[u8]) -> &[u8] {
    if raw.len() >= 44 && &raw[..4] == b"RIFF" && &raw[8..12] == b"WAVE" {
        if let Some(pos) = raw.windows(4).position(|w| w == b"data")
            && pos + 8 <= raw.len()
        {
            return &raw[pos + 8..];
        }
        return &raw[44..];
    }
    raw
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_mapping_and_lang_detection() {
        assert_eq!(chirp_voice_name("Puck", "en-US"), "en-US-Chirp3-HD-Puck");
        assert_eq!(chirp_voice_name("Sulafat", "es-MX"), "es-US-Chirp3-HD-Sulafat");
        assert_eq!(chirp_voice_name("Unknown", "es-MX"), "es-US-Chirp3-HD-Kore");
        assert_eq!(detect_lang("Hola, ¿cómo va el servidor con las pruebas?", None), "es-US");
        assert_eq!(detect_lang("Sin alertas ni pendientes externos urgentes.", None), "es-US");
        assert_eq!(detect_lang("All unit tests pass cleanly.", Some("es-MX")), "en-US");
    }

    #[test]
    fn wav_header_stripping_and_stt_parsing() {
        let mut wav = b"RIFFxxxxWAVEfmt ----------------data\x04\x00\x00\x00\x01\x02\x03\x04".to_vec();
        while wav.len() < 48 {
            wav.push(9);
        }
        assert_eq!(strip_wav_header(&wav), &[1, 2, 3, 4, 9, 9, 9, 9]);
        let stt = parse_stt_response(&json!({
            "results": [{ "alternatives": [{ "transcript": "Check git status" }], "languageCode": "en-US" }]
        }));
        assert_eq!(stt.transcript, "Check git status");
        assert_eq!(stt.language_code, "en-US");
        let plain = build_stt_body(&[1, 2], &[]);
        assert!(plain["config"].get("speechContexts").is_none());
        let hinted = build_stt_body(&[1, 2], &["VectoBots".into(), "AcmeApp".into()]);
        assert_eq!(hinted["config"]["speechContexts"][0]["boost"], 12.0);
        assert_eq!(hinted["config"]["speechContexts"][0]["phrases"][0], "VectoBots");
    }

    #[test]
    fn service_account_validation_rejects_bad_input() {
        assert!(parse_service_account("not json").is_err());
        assert!(parse_service_account(r#"{"client_email":"x","private_key":"y"}"#).is_err());
        assert!(
            parse_service_account(
                r#"{"client_email":"bot@proj.iam.gserviceaccount.com","private_key":"bad","token_uri":"https://evil.example/tok"}"#
            )
            .is_err()
        );
    }
}
