//! Edit classification and Markdown mirroring helpers for `playbooks.rs`.

use crate::features::{notes, recall};
use crate::runner::App;

pub(super) const MAX_RULE: usize = 240;

pub(super) fn clip(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in s.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let t = out.trim_matches('-').to_string();
    if t.is_empty() { "style".into() } else { t }
}

fn edge_line(s: &str, first: bool) -> String {
    let pick = if first { s.lines().find(|l| !l.trim().is_empty()) } else { s.lines().rev().find(|l| !l.trim().is_empty()) };
    pick.unwrap_or("").trim().to_lowercase()
}

pub(super) fn classify_edit(before: &str, after: &str, explicit_topic: Option<&str>, rule_hint: Option<&str>) -> (String, String, String) {
    let hint = rule_hint.map(|h| clip(h, MAX_RULE)).filter(|h| !h.is_empty());
    if let Some(raw_topic) = explicit_topic.map(str::trim).filter(|s| !s.is_empty()) {
        let t = slugify(raw_topic);
        let label = t.replace('-', " ");
        let rule = hint.unwrap_or_else(|| clip(&format!("Apply owner preference for {label}: {}", after.trim()), MAX_RULE));
        return (t, label, rule);
    }
    let (bl, al) = (before.trim().chars().count(), after.trim().chars().count());
    let (f_b, f_a) = (edge_line(before, true), edge_line(after, true));
    let (l_b, l_a) = (edge_line(before, false), edge_line(after, false));

    if bl > 40 && al * 10 <= bl * 6 {
        let rule = hint.unwrap_or_else(|| "Keep drafts concise and direct; cut extra filler before sending.".into());
        return ("concise-tone".into(), "Concise tone".into(), rule);
    }
    if !f_b.is_empty() && !f_a.is_empty() && f_b != f_a && f_a.len() <= 48 && l_b == l_a {
        let rule = hint.unwrap_or_else(|| format!("Open drafts with \"{}\" rather than \"{}\".", clip(&f_a, 48), clip(&f_b, 48)));
        return ("greeting-style".into(), "Opening greeting style".into(), clip(&rule, MAX_RULE));
    }
    if !l_b.is_empty() && !l_a.is_empty() && l_b != l_a && l_a.len() <= 48 && f_b == f_a {
        let rule = hint.unwrap_or_else(|| format!("Close drafts with \"{}\".", clip(&l_a, 48)));
        return ("signoff-style".into(), "Sign-off style".into(), clip(&rule, MAX_RULE));
    }
    let mut kw: Vec<String> = recall::keywords(after).into_iter().take(2).collect();
    kw.sort();
    let key = if kw.is_empty() { "reply-style".into() } else { slugify(&kw.join("-")) };
    let label = key.replace('-', " ");
    let rule = hint.unwrap_or_else(|| clip(&format!("Prefer: {}", after.trim()), MAX_RULE));
    (key, label, rule)
}

pub(super) fn summarize_edit(before: &str, after: &str) -> String {
    format!("Changed \"{}\" -> \"{}\"", clip(before, 32), clip(after, 40))
}

pub(super) fn mirror_playbook_md(app: &App, bot_id: &str) {
    let Some(bot) = app.db.bot(bot_id) else { return };
    let rules: Vec<(String, String)> = app.db.with(|c| {
        let mut s = c.prepare("SELECT title, rule_text FROM playbook_rules WHERE bot_id = ? AND status = 'active' ORDER BY promoted_at ASC, id ASC").unwrap();
        s.query_map([bot_id], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().flatten().collect()
    });
    let mut md = format!("# Playbook rules for {}\n\n", bot.name);
    if rules.is_empty() {
        md.push_str("No active Playbook rules yet.\n");
    } else {
        for (title, rule) in rules {
            md.push_str(&format!("- **{title}**: {rule}\n"));
        }
    }
    let rel = format!("Bots/{}/Playbook.md", notes::folder_of(app, &bot));
    if let Ok(path) = notes::real_path(app, &rel) {
        let _g = notes::LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _ = notes::write_atomic(&path, &md);
    }
}
