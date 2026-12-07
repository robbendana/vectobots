//! The VectoBots guide: a fixed, built-in "how the app works" layer every Bot gets, on every
//! harness. Like BOT.md it is compiled into the program, so no Bot or user can edit it.
//! `deploy/guide/map.md` is always in the prompt; `deploy/guide/topics.md` is read on demand with
//! `botctl guide <topic>`. Both are shared with the botctl binary.
#![allow(dead_code)] // the server and botctl each use a different half

const MAP: &str = include_str!("../../deploy/guide/map.md");
const TOPICS: &str = include_str!("../../deploy/guide/topics.md");

/// Topic names with their status tag, in file order: `("chats", "live")`.
pub fn topics() -> Vec<(&'static str, &'static str, &'static str)> {
    let mut out = Vec::new();
    let mut rest = TOPICS;
    while let Some(i) = rest.find("## ") {
        let after = &rest[i + 3..];
        let end = after.find("\n## ").map(|e| e + 1).unwrap_or(after.len());
        let (head, body) = after[..end].split_once('\n').unwrap_or((&after[..end], ""));
        let (name, tag) = match head.split_once('[') {
            Some((n, t)) => (n.trim(), t.trim_end_matches(']').trim()),
            None => (head.trim(), ""),
        };
        out.push((name, tag, body.trim()));
        rest = &after[end..];
    }
    out
}

/// What `botctl guide` prints: the list, or one topic.
pub fn read(name: Option<&str>) -> Result<String, String> {
    let all = topics();
    match name {
        None => {
            let mut s = String::from("Topics (run `botctl guide <topic>`):\n");
            for (n, t, _) in &all {
                s.push_str(&format!("- {n} [{t}]\n"));
            }
            Ok(s)
        }
        Some(want) => {
            let want = want.trim().to_lowercase();
            all.iter()
                .find(|(n, _, _)| *n == want)
                .map(|(n, t, b)| format!("{n} [{t}]\n{b}\n"))
                .ok_or_else(|| format!("No topic called \"{want}\". Run `botctl guide` for the list."))
        }
    }
}

/// The fixed guide as a prompt section, plus the server's facts about this Bot.
pub fn prompt(about_you: &str) -> String {
    let map = MAP.trim();
    let map = map.strip_prefix("# ").map(|m| format!("## {m}")).unwrap_or_else(|| map.to_string());
    format!("\n{map}\n\n### About you\n{about_you}\n")
}

/// A short, stable fingerprint of the always-on map (FNV-1a); topics are read fresh and need no new session, so a Codex Bot starts a fresh session when it changes.
pub fn hash() -> u64 {
    MAP.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_topic_has_a_known_status_and_text() {
        let all = topics();
        assert!(all.len() >= 10);
        for (n, t, b) in &all {
            assert!(!b.is_empty(), "{n} has no text");
            assert!(["live", "next", "coming"].iter().any(|k| t.starts_with(k)), "{n} has no status tag");
        }
    }

    #[test]
    fn every_topic_the_map_names_exists() {
        let names: Vec<&str> = topics().iter().map(|t| t.0).collect();
        for line in MAP.lines().filter(|l| l.starts_with("- ")) {
            if let Some(open) = line.rfind(" (") {
                let t = line[open + 2..].trim_end_matches(')').trim();
                if !t.contains(' ') && line.ends_with(')') {
                    assert!(names.contains(&t), "the map names a topic that does not exist: {t}");
                }
            }
        }
    }

    #[test]
    fn the_map_stays_lean() {
        // About 4 characters a token: keep the always-on part under about 900 tokens.
        assert!(MAP.len() < 3900, "the map is {} bytes; move detail into a topic", MAP.len());
    }

    #[test]
    fn nothing_unbuilt_is_promised_and_memory_stays_a_black_box() {
        assert!(MAP.contains("[coming]"));
        let all = TOPICS.to_lowercase();
        for banned in ["vector", "embedding", "sqlite", "dreaming"] {
            assert!(!all.contains(banned) && !MAP.to_lowercase().contains(banned), "guide mentions {banned}");
        }
    }

    #[test]
    fn reading_a_topic_and_a_missing_one() {
        assert!(read(Some("chats")).unwrap().starts_with("chats [live]"));
        assert!(read(Some("nope")).is_err());
        assert!(read(None).unwrap().contains("- vectocode [live; parts coming]"));
    }

    #[test]
    fn a_topics_only_edit_does_not_change_the_hash() {
        assert_eq!(hash(), MAP.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)));
    }

    #[test]
    fn no_topic_names_an_app_place_that_is_not_there() {
        // Checked against web/app.js by hand on 2026-11-22: OpenRouter is hidden from every AI picker.
        assert!(!TOPICS.contains("OpenRouter") && !MAP.contains("OpenRouter"));
    }

    #[test]
    fn the_prompt_has_the_map_and_the_bots_own_facts() {
        let p = prompt("You are Anchor.");
        assert!(p.starts_with("\n## How VectoBots works"));
        assert!(p.contains("### About you\nYou are Anchor."));
    }
}
