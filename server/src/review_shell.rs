//! Shell tokenizer, secret/safety-file guards, and quote/heredoc-aware output redirect checks.

use super::shell_cmds::simple_command;
use super::{combine, Action, Facts, Verdict, SECRET_PATHS};

pub(super) const READERS: &[&str] = &["cat", "ls", "grep", "rg", "head", "tail", "wc", "stat", "file", "less", "echo", "pwd", "du", "diff"];

pub fn globbed(text: &str) -> bool {
    let is_glob = |c: char| matches!(c, '*' | '?' | '[' | '{');
    let chars: Vec<char> = text.chars().collect();
    let has_at = |needle: &str, at: usize| chars.len() >= at + needle.chars().count() && chars[at..].iter().zip(needle.chars()).all(|(a, b)| *a == b);
    let lower = |c: char| c.to_ascii_lowercase();
    (0..chars.len()).any(|i| {
        ((has_at(".agent-", i) && chars[i + 7..].iter().take(8).take_while(|c| !c.is_whitespace()).any(|c| is_glob(*c)))
            || (has_at(".encryption-", i) && chars[i + 12..].iter().take(4).take_while(|c| !c.is_whitespace()).any(|c| is_glob(*c)))
            || (has_at(".agents/", i) && !has_at(".agents/skills/", i) && chars[i + 8..].iter().take(10).take_while(|c| !c.is_whitespace()).any(|c| is_glob(*c)))
            || (has_at(".gemini", i) && chars[i + 7..].iter().take(16).take_while(|c| !c.is_whitespace()).any(|c| is_glob(*c)))
            || (has_at(".config/antig", i) && chars[i + 13..].iter().take(16).take_while(|c| !c.is_whitespace()).any(|c| is_glob(*c))))
            || (has_at("/run/", i) && chars[i + 5..].iter().take(8).any(|c| is_glob(*c)))
            || SECRET_PATHS.iter().any(|p| {
                let p: Vec<char> = p.chars().map(lower).collect();
                (p.len() >= 6 && chars.len() > i + 4 && (0..4).all(|k| lower(chars[i + k]) == p[k]) && is_glob(chars[i + 4]))
                    || (p.len() >= 6 && chars.len() > i + 5 && (0..5).all(|k| lower(chars[i + k]) == p[k]) && is_glob(chars[i + 5]))
            })
    })
}

fn norm_secret_text(text: &str) -> String {
    let mut s: String = text.chars().filter(|c| !matches!(c, '"' | '\'' | '\\')).collect();
    while s.contains("//") { s = s.replace("//", "/"); }
    while s.contains("/./") { s = s.replace("/./", "/"); }
    s
}

pub(super) fn unquoted(text: &str) -> String {
    text.chars().filter(|c| !matches!(c, '"' | '\'' | '\\')).collect::<String>().to_lowercase()
}

pub(super) fn secret_guard(text: &str) -> Option<Verdict> {
    let norm = norm_secret_text(text);
    let low = norm.to_lowercase();
    if SECRET_PATHS.iter().any(|p| text.contains(p) || norm.contains(p))
        || (low.contains(".agents") && (low.contains("hooks.json") || low.contains("mcp_config")))
        || globbed(text)
        || globbed(&norm)
    {
        return Some(Verdict::Deny("Blocked: that points at saved passwords or the Bots' own safety settings. Leave those to the user.".into()));
    }
    None
}

/// Safe read-only exceptions for Antigravity's generated MCP tool schemas and brain artifacts inside `agy-home/.gemini/antigravity-cli/{mcp,brain}`.
pub(super) fn is_safe_agy_read(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() || t.contains("..") || t.contains('\0') || t.chars().any(|c| matches!(c, '*' | '?' | '[' | '{')) {
        return false;
    }
    let norm = norm_secret_text(t);
    if norm.contains("..") {
        return false;
    }
    let parts: Vec<&str> = norm.split('/').filter(|s| !s.is_empty() && *s != ".").collect();
    let Some(pos) = parts.windows(3).position(|w| w[0] == ".gemini" && w[1] == "antigravity-cli" && matches!(w[2], "mcp" | "brain")) else {
        return false;
    };
    if pos + 3 >= parts.len() {
        return false;
    }
    let marker = format!(".gemini/antigravity-cli/{}", parts[pos + 2]);
    let stripped = norm.replace(&marker, "");
    !SECRET_PATHS.iter().any(|p| stripped.contains(p)) && !globbed(t) && !globbed(&norm)
}

fn clean_path(raw: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in raw.split('/').filter(|s| !s.is_empty() && *s != ".") {
        if seg == ".." { parts.pop(); } else { parts.push(seg); }
    }
    parts.join("/").to_lowercase()
}

pub(super) fn is_agents_root_token(w: &str) -> bool {
    let clean = clean_path(&norm_secret_text(&unquoted(w)));
    clean == ".agents" || clean.ends_with("/.agents")
}

pub(super) fn patch_files(patch: &str) -> String {
    patch.lines().filter(|l| (l.trim_start().starts_with("*** ") && l.contains("File:")) || l.trim_start().starts_with("*** Move to:")).collect::<Vec<_>>().join("\n")
}

fn touches_agents_root(cmd: &str) -> bool {
    for seg in &segments(cmd) {
        let i = skip_wrappers(seg);
        let prog = seg.get(i).map(|w| w.rsplit('/').next().unwrap_or(w).to_lowercase()).unwrap_or_default();
        let rest = seg.get(i + 1..).unwrap_or_default();
        if matches!(prog.as_str(), "cd" | "pushd") && rest.iter().any(|w| is_agents_root_token(w)) {
            return true;
        }
        let direct_mutate = matches!(prog.as_str(), "rm" | "mv" | "rmdir" | "unlink" | "chmod" | "chown" | "ln" | "shred" | "rsync" | "install" | "tar")
            && rest.iter().any(|w| is_agents_root_token(w));
        let py_node_agents = ["python", "node", "perl", "ruby", "bun", "deno"].iter().any(|p| prog == *p || prog.starts_with(p))
            && { let low = norm_secret_text(&unquoted(&seg.join(" "))).to_lowercase(); low.contains(".agents") && !low.contains(".agents/skills") };
        let sub_script = matches!(prog.as_str(), "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish" | "csh" | "tcsh" | "busybox")
            && rest.iter().position(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('c'))
                .and_then(|k| rest[k + 1..].iter().find(|a| *a != "--"))
                .is_some_and(|s| s.len() < cmd.len() && touches_agents_root(s));
        if direct_mutate || py_node_agents || sub_script {
            return true;
        }
    }
    false
}

/// Variables unambiguously initialized to `/tmp/...` or `/var/tmp/...` (no `..`) and plain `for` loop names.
fn safe_tmp_vars(cmd: &str) -> (Vec<String>, Vec<String>) {
    let (mut dirs, mut words, mut bad) = (Vec::new(), Vec::new(), Vec::new());
    for raw in cmd.lines() {
        let t = raw.trim();
        for stmt in t.split([';', '&', '|']) {
            let s = stmt.trim();
            if let Some(rest) = s.strip_prefix("for ").and_then(|r| r.split_once(" in ")) {
                let v = rest.0.trim().to_string();
                let list = rest.1.split([';', '\n']).next().unwrap_or("");
                let plain = !list.trim().is_empty() && list.split_whitespace().all(|w| !w.contains('/') && !w.contains("..") && !w.contains('$') && !w.contains('('));
                if plain { if !words.contains(&v) { words.push(v); } } else { bad.push(v); }
            }
            if let Some((lhs, rhs)) = s.split_once('=')
                && !lhs.is_empty() && lhs.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                let v = lhs.to_string();
                let r = rhs.trim_matches(['"', '\'']);
                let safe = (r.starts_with("/tmp/") || r.starts_with("/var/tmp/") || (r.starts_with("$(mktemp") && r.contains("/tmp/"))) && !r.contains("..");
                if safe { if !dirs.contains(&v) { dirs.push(v); } } else { bad.push(v); }
            }
            let head = s.split_whitespace().find(|w| !matches!(*w, "while" | "until" | "if" | "elif" | "then" | "do" | "else" | "!"));
            if matches!(head, Some("read" | "eval")) || head.is_some_and(|w| w.starts_with("read<")) || s.contains("printf -v") {
                return (Vec::new(), Vec::new());
            }
        }
    }
    dirs.retain(|v| !bad.contains(v));
    words.retain(|v| !bad.contains(v));
    dirs.sort_by_key(|v| std::cmp::Reverse(v.len()));
    words.sort_by_key(|v| std::cmp::Reverse(v.len()));
    (dirs, words)
}

fn expand_safe_target(target: &str, safe_vars: &(Vec<String>, Vec<String>)) -> String {
    let mut out = target.to_string();
    for v in &safe_vars.0 {
        out = out.replace(&format!("${{{v}}}"), "/tmp/x").replace(&format!("${v}"), "/tmp/x");
    }
    for v in &safe_vars.1 {
        out = out.replace(&format!("${{{v}}}"), "x").replace(&format!("${v}"), "x");
    }
    out
}

/// Quote- and heredoc-aware output redirect scanner.
fn scan_redirects(cmd: &str, safe_vars: &(Vec<String>, Vec<String>)) -> Vec<Action> {
    let mut asks = Vec::new();
    let mut delim: Option<String> = None;
    for raw in cmd.lines() {
        if let Some(d) = &delim {
            if raw.trim() == d { delim = None; }
            continue;
        }
        let b = raw.as_bytes();
        let (mut i, mut quote) = (0usize, None::<char>);
        while i < b.len() {
            match (quote, b[i] as char) {
                (Some(q), c) if c == q => { quote = None; i += 1; }
                (Some('"'), '\\') if i + 1 < b.len() => i += 2,
                (Some(_), _) => i += 1,
                (None, '\'' | '"') => { quote = Some(b[i] as char); i += 1; }
                (None, '\\') if i + 1 < b.len() => i += 2,
                (None, '#') if i == 0 || b[i - 1].is_ascii_whitespace() => break,
                (None, '<') if b.get(i + 1) == Some(&b'<') => {
                    let mut k = i + 2;
                    if b.get(k) == Some(&b'-') { k += 1; }
                    while k < b.len() && b[k].is_ascii_whitespace() { k += 1; }
                    let rest = &raw[k..];
                    let word: String = rest.chars().take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '&' | '|' | '>' | '<')).collect();
                    let clean: String = word.chars().filter(|c| !matches!(c, '\'' | '"' | '\\')).collect();
                    if !clean.is_empty() { delim = Some(clean); }
                    i = k + word.len();
                }
                (None, '>') => {
                    let rest = raw[i + 1..].trim_start_matches(['>', '|', '&']).trim_start();
                    let tok: String = rest.chars().take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '&' | '|' | ')')).collect();
                    let raw_t = tok.trim_matches(['"', '\'']);
                    let exp = expand_safe_target(raw_t, safe_vars);
                    if !raw_t.is_empty() && !raw_t.starts_with('&') && !["/dev/null", "/dev/stdout", "/dev/stderr", "/dev/tty"].contains(&raw_t) && outside_space(&exp) {
                        asks.push(Action::new("delete", raw_t, "Move or overwrite files outside its own space"));
                    }
                    i += 1;
                }
                _ => i += 1,
            }
        }
    }
    asks
}

pub fn shell(cmd: &str, facts: &Facts) -> Verdict {
    if let Some(v) = secret_guard(cmd) {
        return v;
    }
    if touches_agents_root(cmd) {
        return Verdict::Deny("Blocked: that points at saved passwords or the Bots' own safety settings. Leave those to the user.".into());
    }
    if let Some(v) = super::backups::shell_guard(cmd) {
        return v;
    }
    let mut asks: Vec<Action> = Vec::new();
    if cmd.contains("${IFS}") || cmd.contains("$IFS") || cmd.contains("IFS=") || cmd.contains("base64 -d") || cmd.contains("base64 --decode") {
        asks.push(Action::new("shell_risky", "", "Run a command written in a way that hides what it does"));
    }
    let safe = safe_tmp_vars(cmd);
    asks.extend(scan_redirects(cmd, &safe));
    let expanded = expand_safe_target(cmd, &safe);
    let segs = segments(&expanded);
    let mut cwd_outside = false;
    let mut cur = facts.clone();
    for seg in &segs {
        let prog = seg.iter().find(|w| !w.contains('=')).map(|w| w.rsplit('/').next().unwrap_or(w)).unwrap_or("");
        if matches!(prog, "cd" | "pushd")
            && let Some(d) = seg.iter().skip(1).find(|a| !a.starts_with('-'))
            && outside_space(d) && crate::features::skills::skill_in(d).is_none() && !d.contains("/.claude") && !d.contains("/.codex") && !d.contains("/.agents")
        {
            cwd_outside = true;
        }
        if cwd_outside && crate::features::skills::skill_in(cmd).is_none() && matches!(prog, "rm" | "mv" | "cp" | "dd" | "tee" | "sed" | "truncate" | "shred" | "install" | "ln" | "find" | "rsync" | "unlink" | "tar" | "unzip" | "git") && !seg.iter().any(|w| w == "status" || w == "log" || w == "diff") {
            asks.push(Action::new("delete", "", "Change files in another folder"));
        }
        if prog == "agent-browser"
            && let Some(k) = seg.iter().position(|w| ["open", "goto", "navigate"].contains(&w.as_str()))
            && let Some(u) = seg.get(k + 1)
        {
            cur.url = Some(u.clone());
        }
        if ["sh", "bash", "zsh", "dash", "ksh"].contains(&prog) && !seg.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('c')) {
            match seg.iter().skip(1).find(|a| !a.starts_with('-')) {
                None => asks.push(Action::new("shell_risky", "", "Run commands from a pipe")),
                Some(f) if f.starts_with("<(") || f.starts_with("/dev/fd") => asks.push(Action::new("shell_risky", "", "Run commands from a pipe")),
                Some(f) => if let Ok(t) = std::fs::read_to_string(f) && t.len() < 65_536 {
                    match shell(&t, facts) {
                        Verdict::Deny(d) => return Verdict::Deny(d),
                        Verdict::Ask(a) => asks.push(a),
                        Verdict::Allow => {}
                    }
                },
            }
        }
        if ["python", "python3", "node", "perl", "ruby", "php", "awk", "gawk", "sed", "deno", "bun"].contains(&prog)
            && seg.iter().skip(1).any(|a| ["-c", "-e", "-r", "-E", "--eval", "-p"].contains(&a.as_str()) || (prog == "awk" && a.contains("system(")) || (prog == "sed" && a.contains("e rm")))
        {
            let text = seg.join(" ").to_lowercase();
            let joined = unquoted(&text).replace(" + ", "").replace('+', "");
            const DANGER: &[&str] = &[
                "rmtree", "os.remove", "os.unlink", "os.replace", "os.rmdir", "os.chmod", "unlink(", "rmsync", "rm_rf", "renamesync", "rmdirsync", "chmodsync", "unlinksync", "promises.rm", "promises.rename",
                "fileutils", "os.system", "subprocess", "child_process", "execl", "execv", "execfile", "execsync", "__import__", "smtplib", "sendmail", "requests.post", "requests.put", "requests.delete", "urlopen", "http.client",
                "socket.", "fetch(", "system(", "exec(", "rm -rf", "drop table", "truncate", "shutil.move", "os.rename", "popen", "spawn",
            ];
            let sys_write = ["/etc/", "/root/", "/usr/", "/bin/", "/sbin/", "/boot/", "/opt/"].iter().any(|p| joined.contains(p))
                && (joined.contains("open(") || joined.contains("sysopen") || joined.contains("write") || joined.contains('>'));
            if DANGER.iter().any(|w| text.contains(w) || joined.contains(w)) || sys_write {
                asks.push(Action::new("shell_risky", "", "Run a script that deletes, sends or runs commands"));
            }
        }
        if ["python", "python3", "node", "perl", "ruby", "php", "deno", "bun", "bash", "sh", "zsh", "tsx", "ts-node", "npx"].contains(&prog) || prog.starts_with("python") {
            for a in seg.iter().skip(1) {
                if let Some(text) = facts.scripts.get(a.as_str()) {
                    let low = text.to_lowercase();
                    const SENDS: &[&str] = &[
                        "resend.com", "sendgrid", "mailgun", "postmarkapp", "api.twilio", "hooks.slack.com", "slack.com/api", "api.telegram.org", "discord.com/api", "discordapp.com/api", "smtplib", "nodemailer",
                        "sendmail", "smtp.", "api.brevo", "mailjet", "amazonaws.com/ses", "ses.send", "gmail.googleapis.com", "graph.microsoft.com", "api.mailchimp", "wa.me", "api.whatsapp",
                    ];
                    if SENDS.iter().any(|w| low.contains(w)) {
                        asks.push(Action::new("send_message", a.as_str(), "Run a script that sends an email or a message"));
                    }
                }
            }
        }
        match simple_command(seg, &cur) {
            Verdict::Allow => {}
            Verdict::Deny(d) => return Verdict::Deny(d),
            Verdict::Ask(a) => asks.push(a),
        }
    }
    if (cmd.contains('>') || segs.iter().any(|w| !only_looks(w))) && let Some(h) = skill_hint(cmd) {
        asks.push(h);
    }
    if asks.is_empty() { Verdict::Allow } else { Verdict::Ask(combine(asks)) }
}

pub(super) fn outside_space(a: &str) -> bool {
    let a = a.trim_start_matches("of=").trim_start_matches("if=").trim_start_matches("--target-directory=").trim_start_matches("--directory=");
    if a.is_empty() || a.starts_with('-') { return false; }
    a.starts_with('~') || a.starts_with('$') || a.contains("..") || (a.starts_with('/') && !a.starts_with("/tmp/") && !a.starts_with("/var/tmp/") && !a.contains("/workspace") && !a.starts_with("/dev/null"))
}

fn take_parens<I: Iterator<Item = char>>(chars: &mut std::iter::Peekable<I>) -> String {
    let (mut inner, mut depth, mut quote) = (String::new(), 1usize, None::<char>);
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => {
                quote = None;
                inner.push(c);
            }
            (Some('"') | None, '\\') => {
                inner.push(c);
                if let Some(n) = chars.next() {
                    inner.push(n);
                }
            }
            (Some(_), c) => inner.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                inner.push(c);
            }
            (None, '(') => {
                depth += 1;
                inner.push(c);
            }
            (None, ')') => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                inner.push(c);
            }
            (None, c) => inner.push(c),
        }
    }
    inner
}

fn take_backtick<I: Iterator<Item = char>>(chars: &mut std::iter::Peekable<I>) -> String {
    let mut inner = String::new();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                if n != '`' {
                    inner.push('\\');
                }
                inner.push(n);
            }
        } else if c == '`' {
            break;
        } else {
            inner.push(c);
        }
    }
    inner
}

pub fn segments(cmd: &str) -> Vec<Vec<String>> {
    let (mut out, mut words, mut word, mut quote) = (Vec::new(), Vec::new(), String::new(), None::<char>);
    let mut heredoc_delim: Option<String> = None;
    let flush = |word: &mut String, words: &mut Vec<String>| if !word.is_empty() { words.push(std::mem::take(word)); };
    let push_seg = |word: &mut String, words: &mut Vec<String>, out: &mut Vec<Vec<String>>| {
        flush(word, words);
        if !words.is_empty() {
            out.push(std::mem::take(words));
        }
    };

    for raw in cmd.lines() {
        if quote.is_none()
            && let Some(d) = &heredoc_delim
        {
            if raw.trim() == d {
                heredoc_delim = None;
            }
            continue;
        }
        let mut pending_delim: Option<String> = None;
        let mut chars = raw.chars().peekable();
        while let Some(c) = chars.next() {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some('"'), '\\') => if let Some(n) = chars.next() { word.push(n); },
                (Some('"'), '$') if chars.peek() == Some(&'(') => {
                    chars.next();
                    let inner = take_parens(&mut chars);
                    out.extend(segments(&inner));
                }
                (Some('"'), '`') => {
                    let inner = take_backtick(&mut chars);
                    out.extend(segments(&inner));
                }
                (Some(_), c) => word.push(c),
                (None, '\'' | '"') => quote = Some(c),
                (None, '\\') => if let Some(n) = chars.next() { word.push(n); },
                (None, '#') if word.is_empty() => break,
                (None, '<') if chars.peek() == Some(&'<') => {
                    flush(&mut word, &mut words);
                    chars.next();
                    if chars.peek() == Some(&'<') {
                        chars.next();
                    } else {
                        if chars.peek() == Some(&'-') {
                            chars.next();
                        }
                        while chars.peek().is_some_and(|ch| matches!(ch, ' ' | '\t')) {
                            chars.next();
                        }
                        let mut d = String::new();
                        while let Some(&ch) = chars.peek() {
                            if ch.is_whitespace() || matches!(ch, ';' | '&' | '|' | '>' | '<' | ')') {
                                break;
                            }
                            chars.next();
                            if !matches!(ch, '\'' | '"' | '\\') {
                                d.push(ch);
                            }
                        }
                        if !d.is_empty() {
                            pending_delim = Some(d);
                        }
                    }
                }
                (None, ' ' | '\t') => flush(&mut word, &mut words),
                (None, ';' | '|' | '&' | '\n' | '`' | '(' | ')') => push_seg(&mut word, &mut words, &mut out),
                (None, '$') if chars.peek() == Some(&'(') => push_seg(&mut word, &mut words, &mut out),
                (None, c) => word.push(c),
            }
        }
        if quote.is_some() {
            word.push('\n');
        } else {
            push_seg(&mut word, &mut words, &mut out);
            if pending_delim.is_some() {
                heredoc_delim = pending_delim;
            }
        }
    }
    push_seg(&mut word, &mut words, &mut out);
    out
}

pub fn skip_wrappers(words: &[String]) -> usize {
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str();
        if w.contains('=') && !w.starts_with('-') && !w.starts_with('=') {
            i += 1;
        } else if ["{", "}", "!", "then", "do", "else", "elif", "if", "while", "until", "(", "builtin"].contains(&w) {
            i += 1;
        } else if ["env", "nohup", "time", "exec", "command", "timeout", "xargs", "nice", "ionice", "setsid", "stdbuf", "flock", "strace", "parallel", "watch", "toybox", "npx", "bunx", "pnpx", "chroot", "taskset", "unbuffer"].contains(&w.rsplit('/').next().unwrap_or(w)) {
            let wrapper = w.rsplit('/').next().unwrap_or(w);
            i += 1;
            while i < words.len() {
                let a = words[i].as_str();
                if a.starts_with('-') && a != "--" {
                    let env_takes = wrapper == "env" && matches!(a, "-u" | "-C" | "-S");
                    let gen_takes = !matches!(wrapper, "env" | "xargs" | "parallel" | "sudo") && ["-u", "-s", "-a", "-n", "-c", "-o", "-k", "-p", "-P", "-S", "-C", "-i", "-e", "-I", "-j", "-l"].contains(&a) && a.len() == 2;
                    let sudo_takes = wrapper == "sudo" && ["-u", "-g", "-C", "-p"].contains(&a);
                    i += if env_takes || gen_takes || sudo_takes { 2 } else { 1 };
                } else if a == "--" || (a.chars().all(|c| c.is_ascii_digit() || c == 's' || c == '.') && !a.is_empty()) {
                    i += 1;
                } else {
                    break;
                }
            }
            if wrapper == "flock" && i < words.len() { i += 1; }
        } else {
            break;
        }
    }
    i
}

pub(super) fn only_looks(words: &[String]) -> bool {
    let prog = words.iter().find(|w| !w.contains('=')).map(|w| w.rsplit('/').next().unwrap_or(w)).unwrap_or("");
    (READERS.contains(&prog) || matches!(prog, "cd" | "pushd" | "popd")) && !words.iter().any(|w| w.contains('>'))
}

pub(super) fn skill_guard(text: &str, how: &str) -> Option<Verdict> {
    let (harness, mut name) = crate::features::skills::skill_in(text)?;
    if name == "a new skill" {
        let src = text.split_whitespace().skip(1).filter(|w| !w.starts_with('-') && crate::features::skills::skill_in(w).is_none()).find(|w| (w.contains('/') && !w.starts_with("http")) || w.contains("://"));
        if let Some(n) = src.and_then(|w| w.trim_end_matches('/').rsplit('/').next()).map(|n| n.trim_end_matches(".git")).filter(|n| !n.is_empty() && !n.starts_with('.') && !n.contains(':')) {
            name = n.to_string();
        }
    }
    let what = if name == "a new skill" { "Let {Bot} save new skills during this job".into() } else if how == "Write" { format!("Save or change the skill \u{201c}{name}\u{201d}") } else { format!("Change the skill \u{201c}{name}\u{201d}") };
    Some(Verdict::Ask(Action::new("skill_save", &format!("{harness}:{name}"), what)))
}

pub(super) fn skill_hint(line: &str) -> Option<Action> {
    let low = line.to_lowercase();
    let glob_in = |t: &str| t.chars().take_while(|c| !c.is_whitespace() && *c != '/').take(8).any(|c| matches!(c, '*' | '?' | '[' | '{'));
    let hidden_glob = low.match_indices("/.").any(|(i, _)| glob_in(&low[i + 2..]));
    let dir_glob = [".claude/", ".codex/"].iter().any(|d| low.match_indices(d).any(|(i, _)| glob_in(&low[i + d.len()..])));
    if !(low.contains("skills") || dir_glob) { return None; }
    let harness = if low.contains(".codex") { "codex" } else if low.contains(".claude") || hidden_glob { "claude" } else { return None };
    let spaced: String = line.chars().map(|c| if matches!(c, ';' | '&' | '|' | '(' | ')') { ' ' } else { c }).collect();
    let toks: Vec<&str> = spaced.split_whitespace().collect();
    let is_skills_dir = |s: &str| { let t = s.trim_matches(|c| c == '"' || c == '\'').trim_end_matches('/'); t == "skills" || t.ends_with("/skills") };
    let cd_to_skills = toks.windows(2).any(|w| matches!(w[0], "cd" | "pushd") && is_skills_dir(w[1]));
    let cloned = toks.iter().position(|t| *t == "clone").and_then(|_| toks.iter().find(|t| t.contains("://") || t.starts_with("git@"))).and_then(|u| u.trim_end_matches('/').rsplit(['/', ':']).next()).map(|n| n.trim_end_matches(".git").to_string()).filter(|n| !n.is_empty() && !n.starts_with('.'));
    let after_cd_skills = toks.windows(2).position(|w| matches!(w[0], "cd" | "pushd") && is_skills_dir(w[1])).and_then(|i| {
        toks[i + 2..].iter().map(|t| t.trim_start_matches('>').trim_matches(|c| c == '"' || c == '\'')).find(|t| t.contains('/') && !t.contains("://") && t.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())).map(|t| t.split('/').next().unwrap_or("").to_string())
    }).filter(|n| !n.is_empty());
    let ascii_low = line.to_ascii_lowercase();
    let name = ascii_low.find("skills/").map(|i| &line[i + 7..]).map(|r| r.chars().take_while(|c| !matches!(c, '/' | '"' | '\'' | ' ' | '\n' | ';' | '&' | '|' | ')' | '>' | '<' | '`' | '*' | '?' | '[' | '{')).collect::<String>()).filter(|n| !n.is_empty() && !n.starts_with('.'));
    let cd_named = toks.windows(2).find(|w| matches!(w[0], "cd" | "pushd")).and_then(|w| crate::features::skills::skill_in(w[1].trim_matches(|c| c == '"' || c == '\''))).filter(|(_, n)| n != "a new skill").map(|(_, n)| n);
    if crate::features::skills::skill_in(line).is_some() && after_cd_skills.is_none() && cd_named.is_none() && !cd_to_skills { return None; }
    let name = cd_named.or(name).or(after_cd_skills).or(if cd_to_skills { cloned } else { None });
    Some(match name {
        Some(n) => Action::new("skill_save", &format!("{harness}:{n}"), format!("Save or change the skill \u{201c}{n}\u{201d}")),
        None => Action::new("skill_save", &format!("{harness}:a new skill"), "Let {Bot} save new skills during this job"),
    })
}
