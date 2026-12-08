//! Sentence chunker and markdown-for-speech sanitizer for duplex voice v2.

/// Strip markdown, fenced code blocks, URLs, and inline formatting into plain speech text.
pub fn strip_for_speech(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_fence = false;
    for raw_line in input.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            if !in_fence {
                push_phrase(&mut out, "Code block omitted.");
            }
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let clean = clean_line(trimmed);
        if !clean.is_empty() {
            push_phrase(&mut out, &clean);
        }
    }
    collapse_spaces(&out)
}

fn clean_line(line: &str) -> String {
    let without_heading = line.trim_start_matches('#').trim_start_matches('>').trim();
    let without_bullet = strip_bullet(without_heading);
    let no_links = strip_markdown_links(without_bullet);
    let mut s = String::with_capacity(no_links.len());
    let mut prev_space = false;
    for ch in no_links.chars() {
        if matches!(ch, '*' | '_' | '`' | '~') {
            continue;
        }
        if ch.is_whitespace() {
            if !prev_space {
                s.push(' ');
                prev_space = true;
            }
        } else {
            s.push(ch);
            prev_space = false;
        }
    }
    s.trim().to_string()
}

fn strip_bullet(s: &str) -> &str {
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            return rest.trim_start();
        }
    }
    let digits = s.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let after = &s[digits..];
        if let Some(rest) = after.strip_prefix(". ").or_else(|| after.strip_prefix(") ")) {
            return rest.trim_start();
        }
    }
    s
}

fn strip_markdown_links(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'['
            && let Some((label, end_idx)) = parse_md_link(&s[i..])
        {
            out.push_str(label);
            i += end_idx;
            continue;
        }
        if (s[i..].starts_with("https://") || s[i..].starts_with("http://"))
            && (i == 0 || bytes[i - 1].is_ascii_whitespace() || bytes[i - 1] == b'(')
        {
            let url_len = s[i..].find(char::is_whitespace).unwrap_or(s.len() - i);
            i += url_len;
            continue;
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn parse_md_link(slice: &str) -> Option<(&str, usize)> {
    let close_bracket = slice.find("](")?;
    let rest = &slice[close_bracket + 2..];
    let close_paren = rest.find(')')?;
    let label = &slice[1..close_bracket];
    Some((label, close_bracket + 2 + close_paren + 1))
}

fn push_phrase(out: &mut String, phrase: &str) {
    if !out.is_empty() && !out.ends_with(' ') {
        out.push(' ');
    }
    out.push_str(phrase);
}

fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

const ABBREVIATIONS: &[&str] = &[
    "mr.", "mrs.", "ms.", "dr.", "prof.", "sr.", "jr.", "vs.", "etc.", "e.g.", "i.e.",
    "v1.", "v2.", "st.", "no.", "fig.", "sec.",
];

/// Buffers partial assistant drafts and yields speakable sentence chunks as soon as ready.
#[derive(Debug, Default)]
pub struct SentenceChunker {
    emitted_raw_len: usize,
    emitted_chunks: usize,
    pending: String,
    in_fence: bool,
}

impl SentenceChunker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.emitted_raw_len = 0;
        self.emitted_chunks = 0;
        self.pending.clear();
        self.in_fence = false;
    }

    /// Clear unuttered pending buffer without rewinding emitted draft offset (used on barge-in).
    pub fn discard_pending(&mut self) {
        self.emitted_chunks = 0;
        self.pending.clear();
        self.in_fence = false;
    }

    /// Feed the cumulative draft text from the runner and return any complete sentences.
    pub fn push_draft(&mut self, full_draft: &str) -> Vec<String> {
        if full_draft.len() < self.emitted_raw_len || !full_draft.is_char_boundary(self.emitted_raw_len) {
            self.reset();
        }
        let delta = &full_draft[self.emitted_raw_len..];
        if delta.is_empty() {
            return Vec::new();
        }
        self.emitted_raw_len = full_draft.len();
        self.pending.push_str(delta);
        self.drain_ready(false)
    }

    /// Flush any remaining buffered text when the assistant message completes.
    pub fn flush(&mut self, final_text: &str) -> Vec<String> {
        let mut out = if !final_text.is_empty() {
            self.push_draft(final_text)
        } else {
            Vec::new()
        };
        out.extend(self.drain_ready(true));
        self.reset();
        out
    }

    fn drain_ready(&mut self, force: bool) -> Vec<String> {
        let mut chunks = Vec::new();
        while let Some((cut, prefix_note)) = self.next_boundary(force) {
            let head: String = self.pending.drain(..cut).collect();
            let spoken = if let Some(note) = prefix_note {
                note.to_string()
            } else {
                strip_for_speech(&head)
            };
            if !spoken.is_empty() {
                self.emitted_chunks += 1;
                chunks.push(spoken);
            }
        }
        chunks
    }

    fn next_boundary(&mut self, force: bool) -> Option<(usize, Option<&'static str>)> {
        if let Some(fence_pos) = self.pending.find("```") {
            if fence_pos == 0 {
                let end = match self.pending.find('\n') {
                    Some(i) => i + 1,
                    None if force => self.pending.len(),
                    None => return None,
                };
                self.pending.drain(..end);
                self.in_fence = !self.in_fence;
                return if self.in_fence {
                    Some((0, Some("Code block omitted.")))
                } else {
                    self.next_boundary(force)
                };
            }
            if self.in_fence {
                self.pending.drain(..fence_pos);
                return self.next_boundary(force);
            }
            return Some((fence_pos, None));
        }
        if self.in_fence {
            if force {
                self.pending.clear();
                self.in_fence = false;
            }
            return None;
        }
        if let Some(idx) = find_sentence_end(&self.pending) {
            return Some((idx, None));
        }
        if self.emitted_chunks == 0 {
            if self.pending.len() >= 30
                && let Some(idx) = find_early_clause(&self.pending)
            {
                return Some((idx, None));
            }
            if self.pending.len() >= 68
                && let Some(idx) = find_clause_split(&self.pending, 68)
            {
                return Some((idx, None));
            }
        }
        if self.pending.len() >= 180
            && let Some(idx) = find_clause_split(&self.pending, 180)
        {
            return Some((idx, None));
        }
        if force && !self.pending.trim().is_empty() {
            return Some((self.pending.len(), None));
        }
        None
    }
}

fn find_sentence_end(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    for (i, ch) in s.char_indices() {
        let end = i + ch.len_utf8();
        if matches!(ch, '!' | '?' | '。' | '！' | '？') {
            if end < bytes.len() && bytes[end].is_ascii_whitespace() {
                return Some(end);
            }
            if matches!(ch, '。' | '！' | '？') {
                return Some(end);
            }
        } else if ch == '.' && is_real_period(s, i, end) {
            return Some(end);
        } else if ch == '\n' && bytes.get(end) == Some(&b'\n') {
            return Some(end + 1);
        }
    }
    None
}

fn is_real_period(s: &str, dot_idx: usize, after_dot: usize) -> bool {
    let after = &s[after_dot..];
    if after.is_empty() || !after.chars().next().is_some_and(char::is_whitespace) {
        return false;
    }
    let before = &s[..dot_idx];
    if before.chars().next_back().is_some_and(|c| c.is_ascii_digit())
        && before.chars().rev().take_while(|c| c.is_ascii_digit()).count() <= 2
        && before.trim_end_matches(|c: char| c.is_ascii_digit()).is_empty()
    {
        return false;
    }
    let word_start = before
        .rfind(char::is_whitespace)
        .map_or(0, |p| p + before[p..].chars().next().map_or(1, char::len_utf8));
    let word_with_dot = s[word_start..after_dot].to_ascii_lowercase();
    !ABBREVIATIONS.contains(&word_with_dot.as_str())
}

fn find_early_clause(s: &str) -> Option<usize> {
    for (i, ch) in s.char_indices() {
        let end = i + ch.len_utf8();
        if i >= 18 && matches!(ch, ',' | ';' | ':' | '—') && s[end..].starts_with(char::is_whitespace) {
            return Some(end);
        }
    }
    None
}

fn find_clause_split(s: &str, limit: usize) -> Option<usize> {
    let safe_limit = s
        .char_indices()
        .map(|(i, _)| i)
        .take_while(|&i| i <= limit)
        .last()
        .unwrap_or(0);
    let mut best = None;
    for (i, ch) in s.char_indices() {
        if i > limit {
            break;
        }
        if matches!(ch, ',' | ';' | ':') && s[i + ch.len_utf8()..].starts_with(char::is_whitespace) {
            best = Some(i + ch.len_utf8());
        }
    }
    best.or_else(|| s[..safe_limit].rfind(char::is_whitespace))
        .or_else(|| s[safe_limit..].find(char::is_whitespace).map(|i| safe_limit + i))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_markdown_and_code_blocks() {
        let md = "## Status\n- Checked **auth.rs** via [docs](https://example.com/a)\n```rust\nfn main() {}\n```\nAll tests pass.";
        assert_eq!(
            strip_for_speech(md),
            "Status Checked auth.rs via docs Code block omitted. All tests pass."
        );
    }

    #[test]
    fn chunker_emits_incremental_sentences_and_ignores_abbreviations() {
        let mut c = SentenceChunker::new();
        assert!(c.push_draft("Dr. Smith checked").is_empty());
        assert_eq!(
            c.push_draft("Dr. Smith checked v1.2 logs. Then restarted "),
            vec!["Dr. Smith checked v1.2 logs."]
        );
        assert_eq!(
            c.flush("Dr. Smith checked v1.2 logs. Then restarted it"),
            vec!["Then restarted it"]
        );
    }

    #[test]
    fn chunker_splits_long_clauses_and_omits_code_blocks() {
        let mut c = SentenceChunker::new();
        let long = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi rho sigma, tau upsilon phi chi psi omega alpha beta gamma delta epsilon zeta eta theta iota kappa lambda mu nu xi omicron pi";
        let first = c.push_draft(long);
        assert!(!first.is_empty());
        let with_code = format!("{long} done.\n```sh\nls -la\n```\nReady now");
        let rest = c.flush(&with_code);
        assert!(rest.iter().any(|s| s == "Code block omitted."));
        assert!(rest.iter().any(|s| s == "Ready now"));
    }

    #[test]
    fn multibyte_spanish_boundary_never_panics() {
        let mut c = SentenceChunker::new();
        // Put multi-byte 'á' right across byte 180 so clause split lands on a UTF-8 boundary.
        let es = format!("a{} canción más rápida ahora mismo sigue funcionando bien", "á".repeat(95));
        let chunks = c.push_draft(&es);
        assert!(!chunks.is_empty());
        c.discard_pending();
        assert!(c.push_draft(&es).is_empty());
    }

    #[test]
    fn early_clause_emits_first_phrase_quickly() {
        let mut c = SentenceChunker::new();
        let draft = "Here is what I found in your calendar, and there are two options waiting for you";
        let first = c.push_draft(draft);
        assert_eq!(first, vec!["Here is what I found in your calendar,"]);
        assert_eq!(c.flush(draft), vec!["and there are two options waiting for you"]);
    }

    #[test]
    fn long_opening_without_comma_splits_early() {
        let mut c = SentenceChunker::new();
        let draft = "Here is the clearest way to make your voice replies start speaking much faster right away";
        let first = c.push_draft(draft);
        assert_eq!(first.len(), 1);
        assert!(first[0].len() <= 68);
        assert!(draft.starts_with(&first[0]));
        assert_eq!(draft.as_bytes()[first[0].len()], b' ');
        let rest = c.flush(draft);
        assert_eq!(rest.len(), 1);
        assert_eq!(format!("{} {}", first[0], rest[0]), draft);
    }
}
