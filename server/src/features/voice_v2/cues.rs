//! Varied bilingual conversational cue pools for thinking latency, slow follow-ups, and busy check-ins.

use crate::runner::App;
use std::time::Duration;

pub const THINK_CUE_DELAY: Duration = Duration::from_millis(3600);
pub const WORKING_CUE_DELAY: Duration = Duration::from_millis(6500);

type CueEntry = (&'static str, &'static str);

const THINK_EN: &[CueEntry] = &[
    ("Let me think about that.", ""),
    ("Hold on, let me really weigh that.", "Hold on {name}, let me really weigh that."),
    ("Give me a moment to think.", ""),
    ("I'm thinking about it right now.", ""),
    ("Good question. Let me think that through.", ""),
    ("Give me a second to pull my thoughts together.", "Give me a second, {name}, let me pull my thoughts together."),
    ("Let me sit with that for a second.", ""),
    ("Hmm, let me think carefully about that.", ""),
    ("One moment, I'm working through that.", ""),
    ("Let me look at that from a couple of angles.", "Let me look at that carefully, {name}."),
    ("Give me just a beat on that one.", ""),
    ("Let me weigh the options for a second.", ""),
    ("Thinking that through right now.", "Thinking that through right now, {name}."),
    ("Hold on a second, let me organize my thoughts.", ""),
    ("Bear with me a second, I'm weighing that.", "Bear with me a second, {name}, I'm weighing that."),
    ("Let me pause and think that through properly.", ""),
    ("Give me one moment to sort out the best answer.", ""),
    ("Let me think carefully before I answer that.", "Let me think carefully about that, {name}."),
];

const THINK_ES: &[CueEntry] = &[
    ("Déjame pensar en eso.", ""),
    ("Espera, déjame pensarlo bien.", "Espera {name}, déjame pensarlo bien."),
    ("Dame un momento para pensar.", ""),
    ("Lo estoy pensando ahora mismo.", ""),
    ("Buena pregunta. Déjame darle una vuelta.", ""),
    ("Dame un segundo para ordenar mis ideas.", "Dame un segundo, {name}, para ordenar mis ideas."),
    ("Déjame analizarlo un momento.", ""),
    ("Mmm, déjame pensar eso con calma.", ""),
    ("Un momento, estoy procesando eso.", ""),
    ("Déjame verlo desde varios ángulos.", "Déjame verlo con cuidado, {name}."),
    ("Dame un respiro para pensarlo.", ""),
    ("Déjame evaluar las opciones un segundo.", ""),
    ("Lo estoy analizando justo ahora.", "Lo estoy analizando justo ahora, {name}."),
    ("Un segundo, estoy organizando la respuesta.", ""),
    ("Aguántame un momento, lo estoy sopesando.", "Aguántame un segundo, {name}, lo estoy sopesando."),
    ("Déjame tomarme un instante para responder bien.", ""),
    ("Dame un momento para armar la mejor respuesta.", ""),
    ("Déjame pensarlo con detalle antes de contestar.", "Déjame pensarlo bien, {name}."),
];

const WORKING_EN: &[CueEntry] = &[
    ("Still working on that, almost ready.", ""),
    ("Hang on just a few more seconds, pulling it together.", "Hang on a few more seconds, {name}, pulling it together."),
    ("Still checking a couple of details for you.", ""),
    ("Almost there, just tying the pieces together.", ""),
    ("Bear with me a few more seconds, I'm still on it.", "Bear with me a bit longer, {name}, I'm still on it."),
    ("Still digging into that, won't be long.", ""),
    ("Just finishing up my check, almost ready to answer.", ""),
    ("Taking a slightly deeper look, almost got it.", ""),
    ("Nearly done thinking this through.", "Nearly done thinking this through, {name}."),
    ("Still putting the answer together, just a moment more.", ""),
    ("Working through the last part of that now.", ""),
    ("Just weighing the final details, almost ready for you.", "Just weighing the last details, {name}, almost ready."),
];

const WORKING_ES: &[CueEntry] = &[
    ("Sigo en eso, ya casi está.", ""),
    ("Espera unos segundos más, lo estoy armando.", "Espera unos segundos más, {name}, ya lo armo."),
    ("Todavía revisando un par de detalles.", ""),
    ("Ya casi termino, solo atando los cabos.", ""),
    ("Aguántame unos segundos más, sigo trabajando en ello.", "Aguántame un poco más, {name}, sigo en ello."),
    ("Sigo profundizando en eso, no tardo.", ""),
    ("Terminando de revisar, ya casi te respondo.", ""),
    ("Dándole una mirada más a fondo, ya casi lo tengo.", ""),
    ("Ya casi termino de pensarlo bien.", "Ya casi termino de pensarlo, {name}."),
    ("Sigo armando la respuesta, un momento más.", ""),
    ("Revisando la última parte ahora mismo.", ""),
    ("Evaluando los últimos detalles, ya casi quedo listo.", "Evaluando lo último, {name}, ya casi quedo listo."),
];

const CHECKIN_EN: &[CueEntry] = &[
    ("Still here, just wrapping that up.", ""),
    ("Yep, I'm here, still working on your answer.", "Yep, I'm here, {name}, still working on your answer."),
    ("Right here, almost ready with that.", ""),
    ("Still with you, just finishing my thought.", ""),
    ("Yes, I hear you, pulling that together now.", "I hear you, {name}, pulling that together now."),
    ("Still here, give me just a few more seconds.", ""),
    ("I'm right here, still checking on that.", ""),
    ("Yes, still on it, almost ready to speak.", ""),
    ("Right here with you, just finishing up.", "Right here with you, {name}, just finishing up."),
    ("Still here and thinking it through.", ""),
];

const CHECKIN_ES: &[CueEntry] = &[
    ("Sigo aquí, ya casi termino con eso.", ""),
    ("Sí, aquí estoy, sigo preparando tu respuesta.", "Sí, aquí estoy, {name}, sigo preparando la respuesta."),
    ("Aquí sigo, ya casi quedo listo.", ""),
    ("Contigo sigo, terminando la idea.", ""),
    ("Sí te escucho, ya lo estoy armando.", "Te escucho, {name}, ya lo estoy armando."),
    ("Sigo aquí, dame solo unos segundos más.", ""),
    ("Aquí estoy, todavía revisando eso.", ""),
    ("Sí, sigo en ello, ya casi te hablo.", ""),
    ("Aquí contigo, ya terminando.", "Aquí contigo, {name}, ya casi termino."),
    ("Sigo aquí y pensándolo.", ""),
];

#[derive(Debug)]
struct Deck {
    order: Vec<usize>,
    pos: usize,
    last: Option<usize>,
    rng: u64,
}

impl Deck {
    fn new(len: usize, seed: u64) -> Self {
        let mut d = Self { order: (0..len).collect(), pos: 0, last: None, rng: seed | 1 };
        d.shuffle();
        d
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    fn shuffle(&mut self) {
        let n = self.order.len();
        for i in (1..n).rev() {
            let j = (self.next_u64() as usize) % (i + 1);
            self.order.swap(i, j);
        }
        if n > 1 && Some(self.order[0]) == self.last {
            self.order.swap(0, 1);
        }
        self.pos = 0;
    }

    fn draw(&mut self, len: usize) -> usize {
        if self.order.len() != len {
            self.order = (0..len).collect();
            self.shuffle();
        } else if self.pos >= len {
            self.shuffle();
        }
        let idx = self.order[self.pos];
        self.pos += 1;
        self.last = Some(idx);
        idx
    }
}

/// Manages non-repeating conversational cue rotation across latency stages and check-ins.
#[derive(Debug)]
pub struct CuePicker {
    think: Deck,
    working: Deck,
    checkin: Deck,
    caller_name: Option<String>,
}

impl CuePicker {
    pub fn new(seed: u64, caller_name: Option<String>) -> Self {
        Self {
            think: Deck::new(THINK_EN.len(), seed ^ 0x9E37_79B9_7F4A_7C15),
            working: Deck::new(WORKING_EN.len(), seed ^ 0xBF58_476D_1CE4_E5B9),
            checkin: Deck::new(CHECKIN_EN.len(), seed ^ 0x94D0_49BB_1331_11EB),
            caller_name,
        }
    }

    pub fn next_thinking(&mut self, lang: &str) -> String {
        let pool = if is_spanish(lang) { THINK_ES } else { THINK_EN };
        let idx = self.think.draw(pool.len());
        render_cue(pool[idx], self.caller_name.as_deref())
    }

    pub fn next_working(&mut self, lang: &str) -> String {
        let pool = if is_spanish(lang) { WORKING_ES } else { WORKING_EN };
        let idx = self.working.draw(pool.len());
        render_cue(pool[idx], self.caller_name.as_deref())
    }

    pub fn next_checkin(&mut self, lang: &str) -> String {
        let pool = if is_spanish(lang) { CHECKIN_ES } else { CHECKIN_EN };
        let idx = self.checkin.draw(pool.len());
        render_cue(pool[idx], self.caller_name.as_deref())
    }
}

fn is_spanish(lang: &str) -> bool {
    lang.trim().to_ascii_lowercase().starts_with("es")
}

fn render_cue((plain, with_name): CueEntry, name: Option<&str>) -> String {
    match (name, with_name) {
        (Some(n), tpl) if !tpl.is_empty() => tpl.replace("{name}", n),
        _ => plain.to_string(),
    }
}

/// Resolves a short first/preferred caller name dynamically from app config or `USER.md`.
pub fn caller_name(app: &App) -> Option<String> {
    if let Some(n) = parse_caller_name(&app.cfg.user_name) {
        return Some(n);
    }
    let txt = std::fs::read_to_string(app.user_file()).ok()?;
    for line in txt.lines() {
        let s = line.trim().trim_start_matches(['-', '*', '#']).trim();
        let lower = s.to_ascii_lowercase();
        for key in ["preferred name:", "name:"] {
            if let Some(rest) = lower.strip_prefix(key) {
                let offset = s.len() - rest.len();
                if let Some(n) = parse_caller_name(&s[offset..]) {
                    return Some(n);
                }
            }
        }
    }
    None
}

pub fn parse_caller_name(raw: &str) -> Option<String> {
    let clean = raw.trim().trim_matches(|c: char| matches!(c, '*' | '`' | '"'));
    let lower = clean.to_ascii_lowercase();
    if matches!(lower.as_str(), "" | "the user" | "user" | "tester" | "admin" | "unknown" | "default" | "owner" | "caller") {
        return None;
    }
    if let Some(q1) = clean.find('"')
        && let Some(q2) = clean[q1 + 1..].find('"')
    {
        let nick = clean[q1 + 1..q1 + 1 + q2].trim();
        if is_clean_name(nick) {
            return Some(nick.to_string());
        }
    }
    let first = clean.split(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | '/' | ';')).next()?.trim();
    is_clean_name(first).then(|| first.to_string())
}

fn is_clean_name(s: &str) -> bool {
    let len = s.chars().count();
    (2..=20).contains(&len) && s.chars().all(|c| c.is_alphabetic() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn assert_deck_cycle(draws: Vec<String>, expected_unique: usize) {
        assert_eq!(draws[..expected_unique].iter().collect::<HashSet<_>>().len(), expected_unique);
        for w in draws.windows(2) {
            assert_ne!(w[0], w[1], "consecutive duplicate cue: {}", w[0]);
        }
        assert!(draws.iter().all(|s| !s.contains("{name}")));
    }

    #[test]
    fn decks_cover_all_phrases_without_consecutive_repeats() {
        let mut p = CuePicker::new(42, Some("Alex".into()));
        let think_en: Vec<_> = (0..THINK_EN.len() * 2).map(|_| p.next_thinking("en-US")).collect();
        assert_deck_cycle(think_en, THINK_EN.len());

        let think_es: Vec<_> = (0..THINK_ES.len() * 2).map(|_| p.next_thinking("es-MX")).collect();
        assert_deck_cycle(think_es, THINK_ES.len());

        let work: Vec<_> = (0..WORKING_EN.len() * 2).map(|_| p.next_working("en-US")).collect();
        assert_deck_cycle(work, WORKING_EN.len());

        let chk: Vec<_> = (0..CHECKIN_EN.len() * 2).map(|_| p.next_checkin("en-US")).collect();
        assert_deck_cycle(chk, CHECKIN_EN.len());
    }

    #[test]
    fn caller_name_parses_plain_nickname_and_skips_generics() {
        assert_eq!(parse_caller_name("Alice Smith").as_deref(), Some("Alice"));
        assert_eq!(parse_caller_name("Jonathan Doe (\"Jon\")").as_deref(), Some("Jon"));
        assert_eq!(parse_caller_name("the user"), None);
        assert_eq!(parse_caller_name("  "), None);
    }
}
