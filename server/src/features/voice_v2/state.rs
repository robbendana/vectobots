//! Per-call state machine, barge-in tracking, stop-job tracking, and approval refusal.

use std::collections::{BTreeMap, HashSet};

pub const RATE_PER_MIN_USD: f64 = 0.015;
pub const MAX_PCM_BYTES: usize = 32 * 1024 * 60; // ~60s of 16kHz mono PCM16

#[derive(Debug)]
pub struct SttDone {
    pub seq: u64,
    pub res: Result<super::gcp::SttResult, String>,
    pub is_final: bool,
}

#[derive(Debug, Default)]
pub struct SttOrderer {
    next_seq: u64,
    applied_seq: u64,
    done: BTreeMap<u64, SttDone>,
}

impl SttOrderer {
    pub fn alloc(&mut self) -> u64 {
        let s = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        s
    }

    pub fn in_flight(&self) -> usize {
        self.next_seq.saturating_sub(self.applied_seq) as usize
    }

    pub fn push(&mut self, item: SttDone) -> Vec<SttDone> {
        if item.seq < self.applied_seq {
            return Vec::new();
        }
        self.done.insert(item.seq, item);
        let mut ready = Vec::new();
        while let Some(next) = self.done.remove(&self.applied_seq) {
            self.applied_seq = self.applied_seq.saturating_add(1);
            ready.push(next);
        }
        ready
    }

    pub fn discard_pending(&mut self) {
        self.applied_seq = self.next_seq;
        self.done.clear();
    }
}

/// Phrase indicating the caller is asking to stop or cancel active work.
const STOP_PHRASES: &[&str] = &[
    "stop",
    "cancel",
    "abort",
    "halt",
    "never mind",
    "nevermind",
    "stop the job",
    "cancel the task",
    "stop that",
    "para",
    "detente",
    "cancela",
];

/// Phrases attempting to approve or confirm a gated action by voice.
const APPROVAL_VERBS: &[&str] = &[
    "approve",
    "confirm",
    "allow",
    "authorize",
    "accept",
    "grant",
    "aprueba",
    "confirma",
    "autoriza",
    "acepta",
    "aprobar",
    "confirmar",
    "autorizar",
    "aceptar",
    "apruebalo",
    "confirmalo",
    "autorizalo",
];

const CARD_NOUNS: &[&str] = &[
    "card",
    "approval",
    "action",
    "deploy",
    "command",
    "tool",
    "request",
    "it",
    "this",
    "that",
    "yes",
    "tarjeta",
    "accion",
    "eso",
];

/// Runtime state for a single duplex voice v2 call.
#[derive(Debug, Default)]
pub struct CallState {
    pub tts_generation: u64,
    pub active_msg_id: Option<i64>,
    pub stopped_msgs: HashSet<i64>,
    pub announced_cards: HashSet<i64>,
    pub ended_at: Option<i64>,
    pub active_seconds: f64,
}

impl CallState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Advance generation so any in-flight TTS synthesis/playback aborts within ms.
    pub fn on_barge_in(&mut self) -> u64 {
        self.tts_generation = self.tts_generation.saturating_add(1);
        self.tts_generation
    }

    /// Track the latest turn id so Stop can cancel it cleanly.
    pub fn track_msg(&mut self, msg_id: i64) {
        self.active_msg_id = Some(msg_id);
    }

    /// Record a stopped message id so delayed drafts/results never resume TTS.
    pub fn on_stop(&mut self) -> Option<i64> {
        self.on_barge_in();
        let prev = self.active_msg_id.take();
        if let Some(id) = prev {
            self.stopped_msgs.insert(id);
        }
        prev
    }

    pub fn is_stopped(&self, msg_id: i64) -> bool {
        self.stopped_msgs.contains(&msg_id)
    }

    /// Record an approval card announcement once per pending question/tool id.
    pub fn mark_card_announced(&mut self, card_id: i64) -> bool {
        self.announced_cards.insert(card_id)
    }

    /// Returns true only once when billing/ending a call (idempotent hangup).
    pub fn finish(&mut self, ended_ms: i64, started_ms: i64) -> Option<i64> {
        if self.ended_at.is_some() {
            return None;
        }
        self.ended_at = Some(ended_ms);
        let secs = ((ended_ms - started_ms).max(0) + 500) / 1000;
        self.active_seconds = secs as f64;
        Some(secs)
    }
}

/// Detect spoken stop commands (`stop`, `cancel`, `abort`, etc.) strictly.
pub fn is_stop_command(text: &str) -> bool {
    let norm = normalize_words(text);
    if norm.is_empty() {
        return false;
    }
    if STOP_PHRASES.contains(&norm.as_str()) {
        return true;
    }
    let words: Vec<&str> = norm.split_whitespace().collect();
    words.len() <= 5
        && matches!(words.first().copied(), Some("stop" | "cancel" | "abort" | "halt" | "para" | "detente" | "cancela"))
}

fn has_negated_clause(clause: &str) -> bool {
    let words: Vec<&str> = clause.split_whitespace().collect();
    words.iter().any(|w| APPROVAL_VERBS.contains(w))
        && !words
            .windows(2)
            .any(|p| matches!(p[0], "don" | "dont" | "do" | "not" | "never" | "no") && APPROVAL_VERBS.contains(&p[1]))
        && !words
            .windows(3)
            .any(|p| ((p[0] == "do" && p[1] == "not") || (matches!(p[0], "don" | "didn" | "doesn" | "won" | "can" | "couldn") && p[1] == "t")) && APPROVAL_VERBS.contains(&p[2]))
}

/// Detect voice attempts to approve gated actions (always refused; card click only).
pub fn is_approval_attempt(text: &str, has_pending_card: bool) -> bool {
    let mut sentences: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        cur.push(ch);
        if matches!(ch, '.' | '!' | '?') {
            sentences.push(std::mem::take(&mut cur));
        }
    }
    if !cur.trim().is_empty() {
        sentences.push(cur);
    }
    for sent in &sentences {
        let norm = normalize_words(sent);
        if norm.is_empty() {
            continue;
        }
        let words: Vec<&str> = norm.split_whitespace().collect();
        let is_info_question = sent.trim_end().ends_with('?')
            && matches!(words.first().copied(), Some("what" | "why" | "how" | "when" | "which" | "who" | "que" | "como" | "cuando" | "cual"));
        if is_info_question {
            continue;
        }
        let active_clause = sent.split([',', ';']).any(|seg| {
            let s = normalize_words(seg);
            let ws: Vec<&str> = s.split_whitespace().collect();
            let has_verb = ws.iter().any(|w| APPROVAL_VERBS.contains(w));
            has_verb && has_negated_clause(&s) && (ws.iter().any(|w| CARD_NOUNS.contains(w)) || ws.len() <= 3 || has_pending_card)
        });
        if active_clause
            || (has_pending_card && matches!(norm.as_str(), "yes approve" | "go ahead and approve" | "yes confirm" | "i approve"))
        {
            return true;
        }
    }
    false
}

/// Match handoff trigger phrases to return to the screen chat.
pub fn is_handoff_command(text: &str) -> bool {
    let norm = normalize_words(text);
    matches!(
        norm.as_str(),
        "open chat" | "go back to chat" | "switch to chat" | "show chat" | "back to chat" | "open the card"
    )
}

/// Match short check-in phrases so busy voice turns reply instantly without jumping the queue.
pub fn is_checkin_phrase(text: &str) -> bool {
    matches!(
        normalize_words(text).as_str(),
        "hello" | "hi" | "hey" | "are you there" | "you there" | "still there"
            | "can you hear me" | "hello are you there" | "hola" | "estas ahi" | "sigues ahi"
    )
}

/// Heuristic for holding briefly when the caller appears mid-thought rather than done talking.
pub fn looks_incomplete(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() || t.ends_with('?') || t.ends_with('!') {
        return false;
    }
    let clean = t.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | '…' | ';'));
    let lower = clean.to_lowercase();
    if matches!(
        lower.as_str(),
        "yes" | "yeah" | "yep" | "no" | "nope" | "ok" | "okay" | "sure" | "thanks"
            | "thank you" | "hello" | "hi" | "hey" | "bye" | "alright" | "all right"
            | "go ahead" | "got it" | "sounds good" | "will do" | "si" | "sí" | "claro"
            | "gracias" | "hola" | "listo" | "bueno" | "vale" | "perfecto"
    ) {
        return false;
    }
    let last = lower.split_whitespace().last().unwrap_or("");
    if matches!(
        last,
        "and" | "but" | "so" | "because" | "or" | "of" | "to" | "the" | "a" | "an"
            | "my" | "that" | "this" | "like" | "with" | "for" | "in" | "on" | "at"
            | "from" | "just" | "well" | "actually" | "mean" | "know" | "think" | "um" | "uh"
            | "it" | "is" | "was" | "are" | "if" | "when" | "where" | "that's" | "it's"
            | "we're" | "i'm" | "let's" | "talk"
            | "y" | "pero" | "que" | "porque" | "pues" | "como" | "de" | "en" | "el"
            | "la" | "un" | "una" | "o" | "con" | "para"
    ) {
        return true;
    }
    clean.chars().count() <= 28
}

/// Compute billed call cost rounded consistently to 6 decimal places.
pub fn calc_cost_usd(seconds: i64) -> f64 {
    let raw = (seconds.max(0) as f64 / 60.0) * RATE_PER_MIN_USD;
    (raw * 1_000_000.0).round() / 1_000_000.0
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

fn normalize_words(s: &str) -> String {
    let cleaned: String = s
        .chars()
        .flat_map(char::to_lowercase)
        .map(fold_es)
        .map(|c| {
            if c.is_alphanumeric() || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barge_in_and_stop_tracking() {
        let mut st = CallState::new();
        assert_eq!(st.tts_generation, 0);
        assert_eq!(st.on_barge_in(), 1);
        st.track_msg(42);
        assert_eq!(st.on_stop(), Some(42));
        assert!(st.is_stopped(42));
        assert!(!st.is_stopped(99));
        assert_eq!(st.tts_generation, 2);
    }

    #[test]
    fn approval_attempts_blocked_without_false_positives() {
        assert!(is_approval_attempt("approve the card", false));
        assert!(is_approval_attempt("Please confirm deploy!", false));
        assert!(is_approval_attempt("yes, go ahead and approve", true));
        assert!(is_approval_attempt("Por favor aprueba la acción", true));
        assert!(is_approval_attempt("Please approve pushing the branch", true));
        assert!(is_approval_attempt("don't approve that, actually approve the card", true));
        assert!(is_approval_attempt("What is that? Approve the card?", true));
        assert!(!is_approval_attempt("don't approve the card", true));
        assert!(!is_approval_attempt("check what files changed in the repo", true));
        assert!(!is_approval_attempt("what are you asking me to approve?", false));
    }

    #[test]
    fn stop_and_billing_behavior() {
        assert!(is_stop_command("Stop!"));
        assert!(is_stop_command("Cancel the job please"));
        assert!(!is_stop_command("explain how stop words work in nlp"));
        let mut st = CallState::new();
        assert_eq!(st.finish(125_000, 5_000), Some(120));
        assert_eq!(st.finish(130_000, 5_000), None);
        assert!((calc_cost_usd(120) - 0.03).abs() < 1e-9);
    }

    #[test]
    fn incomplete_thought_detection_distinguishes_rambles_from_complete_turns() {
        assert!(!looks_incomplete("What do you think?"));
        assert!(!looks_incomplete("Can you hear me?"));
        assert!(!looks_incomplete("All right."));
        assert!(!looks_incomplete("Yeah."));
        assert!(!looks_incomplete("Go ahead."));
        assert!(!looks_incomplete("Claro."));
        assert!(looks_incomplete("At this point."));
        assert!(looks_incomplete("Could be my calling card."));
        assert!(looks_incomplete("And I think because"));
        assert!(looks_incomplete("Of Opus connect and"));
        assert!(looks_incomplete("You know, I mean"));
        assert!(looks_incomplete("yes, it"));
        assert!(looks_incomplete("let's talk"));
        assert!(!looks_incomplete("I think remote only is the right focus for my job search right now."));
        assert!(is_checkin_phrase("Are you there?"));
        assert!(is_checkin_phrase("Hello?"));
        assert!(!is_checkin_phrase("Are you there to help me deploy?"));
    }

    #[test]
    fn stt_orderer_reorders_chunks_and_discards_on_stop() {
        let mut ord = SttOrderer::default();
        let s0 = ord.alloc();
        let s1 = ord.alloc();
        let s2 = ord.alloc();
        assert_eq!((s0, s1, s2), (0, 1, 2));
        assert_eq!(ord.in_flight(), 3);
        let mk = |seq: u64, txt: &str, is_final: bool| SttDone {
            seq,
            res: Ok(super::super::gcp::SttResult { transcript: txt.into(), language_code: "en-US".into() }),
            is_final,
        };
        assert!(ord.push(mk(s1, "second", false)).is_empty());
        let drained = ord.push(mk(s0, "first", false));
        assert_eq!(drained.len(), 2);
        assert_eq!(drained[0].res.as_ref().unwrap().transcript, "first");
        assert_eq!(drained[1].res.as_ref().unwrap().transcript, "second");
        assert_eq!(ord.in_flight(), 1);
        ord.discard_pending();
        assert_eq!(ord.in_flight(), 0);
        assert!(ord.push(mk(s2, "stale", true)).is_empty());
    }
}
