//! One place that turns anything a Bot (or a tool) wrote into words an ordinary person can read: no commands, long paths,
//! ids, stack lines, ANSI colour codes or odd characters. Used wherever the app shows a SHORT line outside the chat itself
//! (notification text, chat previews, Today and Activity cards). The chat bubble has its own twin in web/app.js (`plainSrc`).
//! Nothing here changes what is stored: the full text stays in the Bot's reply, behind "Show details".

const COMMAND_WORDS: &[&str] = &[
    "botctl", "git", "npm", "npx", "cargo", "curl", "wget", "sudo", "cd", "ls", "rm", "mv", "cp", "cat", "grep", "sed", "awk", "chmod",
    "chown", "python", "python3", "pip", "node", "docker", "systemctl", "ssh", "scp", "make", "bash", "sh", "echo", "export", "kill",
    "tail", "head", "find", "tar", "unzip", "apt", "brew", "yarn", "pnpm", "rustc", "go", "java", "psql", "sqlite3",
];

/// True for a character that should never show to a person: control codes, zero-width and direction marks, the replacement
/// character, box-drawing and block characters (terminal art).
fn odd_char(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\t' && c != CUT)
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{feff}' | '\u{fffd}' | '\u{00ad}')
        || ('\u{2500}'..='\u{259f}').contains(&c)
}

/// Removes ANSI colour/cursor sequences (ESC [ ... letter).
fn without_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            if it.peek() == Some(&'[') {
                it.next();
                while let Some(&n) = it.peek() {
                    it.next();
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    out
}

/// Long lowercase hex with digits and letters: a machine id, never a word or a booking code.
fn is_hexish(w: &str) -> bool {
    let n = w.len();
    if !(12..=40).contains(&n) || !w.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
        return false;
    }
    w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| c.is_ascii_alphabetic())
}

/// A shorter hex run is an id only right after "id", "commit" or "hash".
fn is_short_hex(w: &str) -> bool {
    let w = w.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    (7..=40).contains(&w.len()) && w.chars().all(|c| c.is_ascii_hexdigit()) && w.chars().any(|c| c.is_ascii_digit()) && w.chars().any(|c| matches!(c, 'a'..='f' | 'A'..='F'))
}

fn is_uuid(w: &str) -> bool {
    let p: Vec<&str> = w.split('-').collect();
    p.len() == 5 && p.iter().zip([8, 4, 4, 4, 12]).all(|(s, n)| s.len() == n && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')))
}

/// A machine-looking id: a long hex run, a UUID, or something like art_12ab34cd / id=… / --id.
fn is_id(w: &str) -> bool {
    let w = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_');
    if is_uuid(w) || is_hexish(w) {
        return true;
    }
    if let Some((a, b)) = w.split_once('_') {
        return !a.is_empty() && a.len() <= 5 && a.chars().all(|c| c.is_ascii_lowercase()) && b.len() >= 8 && b.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
    }
    false
}

fn looks_like_command(code: &str) -> bool {
    let t = code.trim().trim_start_matches('$').trim();
    let first = t.split_whitespace().next().unwrap_or("");
    t.contains(" --")
        || t.starts_with("--")
        || COMMAND_WORDS.contains(&first)
        || t.contains("()")
        || t.contains("=>")
        || t.contains("::")
        || t.contains('{')
        || t.contains(';')
        || t.contains("&&")
        || t.contains('|')
}

/// A path: an absolute or home path, a Windows drive path, or a relative one with two or more parts and a file ending.
fn path_name(w: &str) -> Option<String> {
    let core = w.trim_matches(|c: char| matches!(c, '(' | ')' | '"' | '\'' | ',' | ';' | ':' | '“' | '”' | '‘' | '’'));
    let core = core.trim_end_matches(|c: char| c == '.' || c == '!' || c == '?');
    if core.starts_with("http://") || core.starts_with("https://") || core.contains("://") {
        return None;
    }
    let win = core.len() > 3 && core.as_bytes()[1] == b':' && core.as_bytes()[0].is_ascii_alphabetic() && matches!(core.as_bytes()[2], b'\\' | b'/');
    let parts: Vec<&str> = core.split(|c| c == '/' || c == '\\').filter(|p| !p.is_empty()).collect();
    let rooted = core.starts_with('/') || core.starts_with("~/") || win;
    let has_ext = parts.last().map(|l| l.rsplit_once('.').map(|(_, e)| (1..=5).contains(&e.len()) && e.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) && e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or(false)).unwrap_or(false)
        && parts[..parts.len() - 1].iter().all(|p| !p.contains('.') || p.starts_with('.'))
        && !parts.first().map(|f| { let f = f.to_lowercase(); f.starts_with("www.") || [".com", ".org", ".net", ".io", ".mx", ".es", ".app", ".dev"].iter().any(|t| f.ends_with(t)) }).unwrap_or(false);
    if parts.len() >= 2 && (rooted || has_ext) && !core.contains(' ') && parts.iter().enumerate().all(|(i, p)| (win && i == 0 && p.len() == 2) || p.chars().all(|c| c.is_alphanumeric() || "._-@+%~ ".contains(c))) {
        return parts.last().map(|s| s.to_string());
    }
    None
}

/// A stack frame or error-code line.
fn technical_line(l: &str) -> bool {
    let t = l.trim_start();
    (t.starts_with("at ") && t.contains(':') && t.contains('('))
        || t.starts_with("Traceback (")
        || (t.starts_with("thread '") && t.contains("panicked"))
        || t.starts_with("error[E")
        || (t.starts_with("File \"") && t.contains(", line "))
        || (t.starts_with("$ ") && looks_like_command(&t[2..]) && COMMAND_WORDS.contains(&t[2..].split_whitespace().next().unwrap_or("")))
        || (t.starts_with('{') || t.starts_with("[{")) && t.len() > 40 && (t.ends_with('}') || t.ends_with(']'))
}

const CUT: char = '\u{5}';

/// The plain version of any text. Whatever is taken out (fenced code, technical lines, commands, flags, ids) leaves one "…" in its place,
/// so a sentence never gets a hole; neighbours share one mark and brackets or punctuation around it are tidied. Paths become file names,
/// odd characters go. Line breaks are kept; use `plain_line` when one line is wanted. A text that is only technical reads "A Bot sent
/// technical detail." The full text stays in the Bot's own chat.
pub fn plain_text(src: &str) -> String {
    let src = without_ansi(src);
    let mut lines_out: Vec<String> = Vec::new();
    let mut in_fence = false;
    for line in src.lines() {
        if line.trim_start().starts_with("```") {
            if in_fence {
                lines_out.push(CUT.to_string());
            }
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if technical_line(line) {
            lines_out.push(CUT.to_string());
            continue;
        }
        let mut text = String::new();
        let parts: Vec<&str> = line.split('`').collect();
        for (i, p) in parts.iter().enumerate() {
            if i % 2 == 1 && parts.len() % 2 == 1 {
                if looks_like_command(p) || is_id(p) {
                    text.push_str(&format!(" {CUT} "));
                    continue;
                }
            }
            text.push_str(p);
        }
        let mut words: Vec<String> = Vec::new();
        let mut skip = 0u8;
        for w in text.split(' ') {
            let w: String = w.chars().filter(|c| !odd_char(*c)).collect();
            if w.is_empty() {
                continue;
            }
            if w == CUT.to_string() {
                words.push(w);
                continue;
            }
            // a command typed out in plain words ("botctl artifact publish --id 15") goes whole, up to the next small joining word
            if skip == 0 && w == "botctl" {
                skip = 7;
                words.push(CUT.to_string());
                continue;
            }
            if skip > 0 {
                let stop = matches!(w.to_lowercase().as_str(), "from" | "to" | "and" | "for" | "at" | "in" | "on" | "with" | "so" | "then" | "but" | "or" | "because" | "which" | "that") || w.contains('/') || w.contains('\\');
                if stop {
                    skip = 0;
                } else {
                    skip -= 1;
                    if w.ends_with(|c| matches!(c, '.' | '!' | '?')) {
                        skip = 0;
                    }
                    continue;
                }
            }
            if w.len() > 2 && w.starts_with("--") && w[2..].chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                words.push(CUT.to_string());
                continue;
            }
            if let Some(n) = path_name(&w) {
                words.push(n);
            } else {
                let labelled = words.last().map(|l| matches!(l.trim_start_matches('(').to_lowercase().as_str(), "id" | "ids" | "commit" | "hash")).unwrap_or(false);
                if is_id(&w) || (labelled && is_short_hex(&w)) {
                    if labelled {
                        words.pop();
                    }
                    words.push(CUT.to_string());
                } else {
                    words.push(w);
                }
            }
        }
        lines_out.push(words.join(" "));
    }
    let mut s = lines_out.join("\n");
    // tidy: brackets around a cut part go with it, neighbours share one mark, no doubled punctuation after a mark
    for pat in [format!("({CUT})"), format!("( {CUT} )"), format!("[{CUT}]")] {
        s = s.replace(&pat, &CUT.to_string());
    }
    s = s.replace("()", "").replace("[]", "");
    let mut out = String::new();
    let mut prev_cut = false; // the last thing written was a mark (spaces after it are waiting)
    let mut space = false;
    for c in s.chars() {
        if c == CUT {
            if !prev_cut {
                if space && !out.ends_with(' ') && !out.is_empty() && !out.ends_with('\n') {
                    out.push(' ');
                }
                out.push(CUT);
            }
            prev_cut = true;
            space = false;
            continue;
        }
        if prev_cut {
            if c == ' ' || c == '\t' {
                space = true;
                continue;
            }
            if matches!(c, '.' | ',' | ';' | ':') {
                continue;
            }
            if c != '\n' && space {
                out.push(' ');
            }
            space = false;
        } else if c == ' ' {
            space = true;
        }
        prev_cut = false;
        out.push(c);
    }
    let mut s: String = out.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\n");
    while s.contains("\n\n\n") {
        s = s.replace("\n\n\n", "\n\n");
    }
    // a line that is only a mark, followed by another such line, is one
    let dedup: Vec<&str> = s.lines().fold(Vec::new(), |mut v, l| {
        if !(l.trim() == CUT.to_string() && v.last().map(|p| p.trim() == CUT.to_string()).unwrap_or(false)) {
            v.push(l);
        }
        v
    });
    let s = dedup.join("\n").trim().to_string();
    if !s.is_empty() && s.chars().all(|c| c == CUT || c.is_whitespace()) {
        return "A Bot sent technical detail.".to_string();
    }
    s.replace(CUT, "…")
}

/// One line: the plain text with line breaks turned into spaces.
pub fn plain_line(src: &str) -> String {
    plain_text(src).split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_ids_paths_and_odd_characters_never_reach_a_person() {
        let raw = "Done! I ran `botctl artifact publish --id 15 --file /home/bot/work/plan.html` and saved it to /home/bot/work/plan.html (id 3fa9c2d1e7). \u{200b}See C:\\Users\\rob\\notes\\plan.md or web/app.js.\n```bash\ncargo test --all\n```\n    at run (/srv/app/main.js:12:5)\nAll good.";
        let p = plain_text(raw);
        assert!(!p.contains("botctl") && !p.contains("--") && !p.contains("/home") && !p.contains("C:\\") && !p.contains("cargo") && !p.contains("main.js:12"), "{p}");
        assert!(!p.contains("3fa9c2d1e7") && !p.contains('\u{200b}') && !p.contains('`'), "{p}");
        assert!(p.contains("plan.html") && p.contains("plan.md") && p.contains("app.js") && p.contains("All good."), "{p}");
    }

    #[test]
    fn ordinary_words_numbers_dates_and_web_addresses_are_left_alone() {
        let raw = "Meet on 2026-11-23 at 9:30, bring 1234567 pesos, see https://example.com/a/b/c.html and read about and/or choices.";
        assert_eq!(plain_line(raw), raw);
    }

    #[test]
    fn real_words_prices_codes_and_places_are_not_mistaken_for_machine_text() {
        for raw in ["$ 1,500 MXN por sesión", "File \"Plan 2027.docx\" is ready.", "face2face booking ABC1234D, order A1B2C3D4", "see vectocode.com/es/index.html and M.A./Ph.D. or 1/2.5"] {
            assert_eq!(plain_line(raw), raw, "{raw}");
        }
    }

    #[test]
    fn a_command_typed_in_plain_words_goes_whole() {
        assert_eq!(plain_line("please run botctl artifact publish --id 15 from /home/bot/work/plan.html and never use --force now"), "please run … from plan.html and never use … now");
    }

    #[test]
    fn a_cut_leaves_one_mark_never_a_hole() {
        assert_eq!(plain_line("Done: `botctl artifact publish --id 15` (id 3fa9c2d1e7)."), "Done: …");
        assert_eq!(plain_line("```\ncargo test\n```"), "A Bot sent technical detail.");
        assert_eq!(plain_text("Ran it.\n```\ncargo test\n```\nAll good."), "Ran it.\n…\nAll good.");
    }

    #[test]
    fn a_command_in_backticks_alone_still_leaves_its_mark() {
        assert_eq!(plain_line("I ran `git push --force` and it worked."), "I ran … and it worked.");
    }

    #[test]
    fn a_plain_code_word_loses_its_quotes_and_ansi_colours_go() {
        assert_eq!(plain_line("Open the `Board` tab \u{1b}[31mnow\u{1b}[0m ──── ok"), "Open the Board tab now ok");
    }
}
