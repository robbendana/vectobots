//! R7.1 Boardroom Voice v2: per-Bot Chirp 3 HD TTS, GCP STT, natural mid-sentence EN/ES Bot addressing, and non-verbal approval guard.

use super::gcp::{detect_lang, SpeechBackend};
use super::state::is_approval_attempt;
use super::turns::collect_speech_hints;
use super::{check_cap, mark_warm_interest, open_approval_card, record_synth_usage};
use crate::features::{user_only, AppState, Caller};
use crate::{bad, ApiError};
use axum::extract::State;
use axum::routing::post;
use axum::{Extension, Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};

const MAX_SAY_CHARS: usize = 2000;
const MAX_STT_PCM_BYTES: usize = 1_400_000;
const GREETINGS: &[&str] = &["hey", "hi", "hello", "ok", "okay", "oye", "hola", "ey"];
const CUE_WORDS: &[&str] = &["thanks", "gracias", "opinas", "dices", "crees", "usted"];
const CUE_PHRASES: &[(&str, &str)] = &[
    ("you", "think"), ("and", "you"), ("thank", "you"), ("what", "about"), ("how", "about"), ("que", "tal"), ("y", "tu"),
];

#[derive(Clone, Debug)]
struct Word {
    w: String,
    comma_before: bool,
    comma_after: bool,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/voice/v2/say", post(say))
        .route("/voice/v2/stt", post(stt))
        .route("/voice/v2/boardroom/route", post(route_boardroom))
}

fn fold_es(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        _ => c,
    }
}

fn words_of(s: &str) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let (mut cur, mut comma_before) = (String::new(), false);
    for c in s.chars().flat_map(char::to_lowercase).map(fold_es).chain(std::iter::once(' ')) {
        if c.is_alphanumeric() {
            cur.push(c);
        } else {
            if !cur.is_empty() {
                out.push(Word { w: std::mem::take(&mut cur), comma_before, comma_after: c == ',' });
                comma_before = false;
            } else if c == ',' && let Some(prev) = out.last_mut() {
                prev.comma_after = true;
            }
            if c == ',' {
                comma_before = true;
            }
        }
    }
    out
}

fn cue_before(line: &[Word], pos: usize) -> bool {
    let Some(p) = pos.checked_sub(1) else { return false };
    let w = line[p].w.as_str();
    let before = p.checked_sub(1).map(|i| line[i].w.as_str());
    CUE_WORDS.contains(&w)
        || matches!(w, "hey" | "hi" | "hello" | "hola" | "oye")
        || before.is_some_and(|b| CUE_PHRASES.contains(&(b, w)))
        || (matches!(w, "and" | "y") && p == 0)
}

fn is_vocative_broadcast(line: &[Word]) -> bool {
    line.iter().enumerate().any(|(i, x)| {
        matches!(x.w.as_str(), "everyone" | "everybody" | "todos" | "equipo")
            && (i == 0
                || (x.comma_before && (x.comma_after || i + 1 == line.len()))
                || (i > 0 && matches!(line[i - 1].w.as_str(), "hey" | "hi" | "hello" | "hola" | "oye" | "ey" | "a" | "al")))
    })
}

/// Resolves addressed Bot IDs across start, vocative mid-sentence/tail cues, or vocative broadcasts (EN/ES).
pub fn resolve_addressed_bots(members: &[(String, String)], text: &str) -> (Vec<String>, bool) {
    let all = words_of(text);
    let skip = all.first().is_some_and(|x| GREETINGS.contains(&x.w.as_str())) as usize;
    let line = &all[skip..];
    if is_vocative_broadcast(line) {
        return (members.iter().map(|(id, _)| id.clone()).collect(), true);
    }
    let same = |a: &[Word], b: &[Word]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.w == y.w);
    let mut hits: Vec<(usize, usize, String)> = Vec::new();
    for (id, raw_name) in members {
        let name = words_of(raw_name);
        let n = name.len();
        if n == 0 || line.len() < n { continue; }
        for idx in 0..=line.len() - n {
            if !same(&line[idx..idx + n], &name) || !line[idx + 1..idx + n].iter().all(|w| !w.comma_before) {
                continue;
            }
            let first = &line[idx];
            let last = &line[idx + n - 1];
            let mid_vocative = first.comma_before && (last.comma_after || idx + n == line.len());
            let conj_vocative = idx > 0 && matches!(line[idx - 1].w.as_str(), "and" | "y") && last.comma_after;
            if idx == 0 || cue_before(line, idx) || mid_vocative || conj_vocative {
                hits.push((idx, n, id.clone()));
                break;
            }
        }
    }
    // Longer matches suppress overlapping shorter names (e.g., "Scout Two" suppresses "Scout").
    hits.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut picked: Vec<(usize, usize, String)> = Vec::new();
    for (idx, n, id) in hits {
        let overlaps = picked.iter().any(|(s, len, _)| idx < s + len && s < &(idx + n));
        if !overlaps {
            picked.push((idx, n, id));
        }
    }
    picked.sort_by_key(|x| x.0);
    let mut out = Vec::new();
    for (_, _, id) in picked {
        if !out.contains(&id) { out.push(id); }
    }
    (out, false)
}

async fn say(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let bot_id = v["botId"].as_str().unwrap_or("").trim();
    let bot = app.db.bot(bot_id).ok_or_else(|| bad("Unknown Bot."))?;
    let text = v["text"].as_str().unwrap_or("").trim();
    if text.is_empty() { return Err(bad("Text is required.")); }
    let clipped: String = text.chars().take(MAX_SAY_CHARS).collect();
    check_cap(&app)?;
    let backend = SpeechBackend::from_env().map_err(bad)?;
    let prefs = super::super::voice::prefs(&app);
    let voice = super::super::voice::bot_voice(&app, &bot.id);
    let lang = detect_lang(&clipped, v["lang"].as_str());
    let pcm = backend.synthesize(&clipped, &voice, prefs.speed, lang).await.map_err(bad)?;
    let est_secs = ((clipped.chars().count() as f64 / 15.0).ceil() as i64).max(1);
    record_synth_usage(&app, &bot.id, "boardroom-tts", est_secs, clipped.chars().count());
    Ok(Json(json!({ "ok": true, "botId": bot.id, "voice": voice, "lang": lang, "sampleRate": 24000, "audio": STANDARD.encode(&pcm) })))
}

async fn stt(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    check_cap(&app)?;
    let b64 = v["pcmBase64"].as_str().unwrap_or("").trim();
    if b64.len() > 2_000_000 { return Err(bad("Audio clip is empty or too long.")); }
    let pcm = STANDARD.decode(b64).map_err(|_| bad("Invalid audio payload."))?;
    if pcm.is_empty() || pcm.len() > MAX_STT_PCM_BYTES { return Err(bad("Audio clip is empty or too long.")); }
    let backend = SpeechBackend::from_env().map_err(bad)?;
    let hints = collect_speech_hints(&app);
    let res = backend.recognize(&pcm, &hints).await.map_err(bad)?;
    if let Some(bot) = app.db.bots().into_iter().next() {
        record_synth_usage(&app, &bot.id, "boardroom-stt", ((pcm.len() / 32000) as i64).max(1), 0);
    }
    Ok(Json(json!({ "ok": true, "transcript": res.transcript, "languageCode": res.language_code })))
}

async fn route_boardroom(State(app): State<AppState>, Extension(caller): Extension<Caller>, Json(v): Json<Value>) -> Result<Json<Value>, ApiError> {
    user_only(caller)?;
    let raw = v["text"].as_str().unwrap_or("").trim();
    if raw.is_empty() { return Err(bad("Text is required.")); }
    let text: String = raw.chars().take(MAX_SAY_CHARS).collect();
    let raw_ids: Vec<String> = v["memberIds"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).take(16).collect()).unwrap_or_default();
    let pending: Option<i64> = raw_ids.iter().find_map(|id| open_approval_card(&app, id))
        .or_else(|| app.db.bots().into_iter().find_map(|b| open_approval_card(&app, &b.id)));
    if is_approval_attempt(&text, pending.is_some()) {
        return Ok(Json(json!({
            "ok": false,
            "approvalBlocked": true,
            "cardId": pending,
            "message": "Approvals only work on the card in chat. Please tap Approve or Deny on screen."
        })));
    }
    let members: Vec<(String, String)> = raw_ids.iter().filter_map(|id| app.db.bot(id).map(|b| (b.id, b.name))).collect();
    let (target_ids, is_everyone) = resolve_addressed_bots(&members, &text);
    for id in target_ids.iter().take(2) {
        mark_warm_interest(id, 120_000);
        let (a2, bid) = (app.clone(), id.clone());
        tokio::spawn(async move { a2.prewarm_voice(&bid).await; });
    }
    Ok(Json(json!({ "ok": true, "targetIds": target_ids, "isEveryone": is_everyone })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mid_sentence_and_es_bot_addressing_respects_unaddressed_sentences() {
        let members = vec![("b1".into(), "Anchor".into()), ("b2".into(), "Noor".into()), ("b3".into(), "Do-it-all".into()), ("b4".into(), "Anchor Two".into())];
        assert_eq!(resolve_addressed_bots(&members, "Anchor two, are you there?"), (vec!["b4".to_string()], false));
        assert_eq!(resolve_addressed_bots(&members, "Check budgets and Noor, what do you think?"), (vec!["b2".to_string()], false));
        assert_eq!(resolve_addressed_bots(&members, "Check the numbers, Noor, and respond"), (vec!["b2".to_string()], false));
        assert_eq!(resolve_addressed_bots(&members, "Revisa la propuesta y Do it all, dinos tu opinión"), (vec!["b3".to_string()], false));
        assert_eq!(resolve_addressed_bots(&members, "Check status hey Noor look at this"), (vec!["b2".to_string()], false));
        assert_eq!(resolve_addressed_bots(&members, "and Noor?"), (vec!["b2".to_string()], false));
        assert_eq!(resolve_addressed_bots(&members, "¿y Noor?"), (vec!["b2".to_string()], false));
        assert_eq!(resolve_addressed_bots(&members, "Okay everyone, give me one line"), (vec!["b1".to_string(), "b2".to_string(), "b3".to_string(), "b4".to_string()], true));
        assert_eq!(resolve_addressed_bots(&members, "Revisa todos los pendientes"), (Vec::<String>::new(), false));
        assert_eq!(resolve_addressed_bots(&members, "Wait, everyone thinks that already"), (Vec::<String>::new(), false));
        assert_eq!(resolve_addressed_bots(&members, "Hey Anchor, hey Noor, check this"), (vec!["b1".to_string(), "b2".to_string()], false));
        assert_eq!(resolve_addressed_bots(&members, "Anchor, did everyone see this?"), (vec!["b1".to_string()], false));
        assert_eq!(resolve_addressed_bots(&members, "Check with Anchor, then send it"), (Vec::<String>::new(), false));
        assert_eq!(resolve_addressed_bots(&members, "Send it to Anchor, who knows the answer"), (Vec::<String>::new(), false));
        assert_eq!(resolve_addressed_bots(&members, "Can you do it all?"), (Vec::<String>::new(), false));
        assert_eq!(resolve_addressed_bots(&members, "Send it to Anchor and Noor"), (Vec::<String>::new(), false));
        assert_eq!(resolve_addressed_bots(&members, "Tell me what anchor means in this game, please"), (Vec::<String>::new(), false));
    }
}
