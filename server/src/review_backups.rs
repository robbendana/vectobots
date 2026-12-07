//! Protects backup archives and skills shadow/recovery folders against modification or deletion.

use super::shell::{segments, unquoted};
use super::Verdict;

const BACKUP_MARKERS: &[&str] = &[
    "/var/backups", "var/backups", "backups/botd", "backups/vectobots", "botd-backup", "vectobots-backup", "bin.bak-", "skills-shadow",
    "skills-removed", "-combined.tar",
];

const BACKUP_READERS: &[&str] = &[
    "cat", "ls", "grep", "rg", "head", "tail", "wc", "stat", "file", "less", "du", "df", "diff", "echo", "pwd", "sha256sum", "sha1sum",
    "md5sum", "realpath", "readlink", "find", "zipinfo", "zcat", "zless", "jq", "journalctl", "true", "cd", "pushd", "popd", "test", "[",
    "date", "cut", "tr", "read", "while", "for", "if", "fi", "done",
];

const BACKUP_DESTROYERS: &[&str] = &[
    "rm", "unlink", "shred", "rmdir", "mv", "truncate", "xargs", "tee", "dd", "rsync", "srm", "sponge", "wipe", "sh", "bash", "zsh",
    "dash", "ksh", "parallel", "eval", "source", "python", "python3", "perl", "ruby", "node", "awk", "gawk", "mawk", "tree", "sort", "uniq",
];

const LEADERS: &[&str] = &[
    "sudo", "doas", "env", "nohup", "time", "exec", "command", "timeout", "nice", "do", "then", "else", "{", "!", "builtin", "ionice",
    "setsid", "stdbuf", "chroot",
];

fn deny_backups() -> Verdict {
    Verdict::Deny("Blocked: backups are never changed or deleted by a Bot. Tell the user what you wanted to do and let them do it.".into())
}

fn backup_marker(raw: &str) -> bool {
    let low = raw.to_lowercase();
    let un = unquoted(raw);
    let configured = std::env::var("UPDATE_BACKUPS").ok().filter(|p| p.len() > 4).map(|p| p.to_lowercase());
    let glob_after = |t: &str, take: usize| t.chars().take_while(|c| !c.is_whitespace()).take(take).any(|c| matches!(c, '*' | '?' | '[' | '{'));
    [&low, &un].iter().any(|t| {
        BACKUP_MARKERS.iter().any(|m| t.contains(m))
            || configured.as_ref().is_some_and(|c| t.contains(c.as_str()))
            || t.match_indices("/var/").any(|(i, _)| glob_after(&t[i + 5..], 10))
            || t.match_indices("skills-").any(|(i, _)| glob_after(&t[i + 7..], 6))
    })
}

fn names_backup_by_pattern(word: &str) -> bool {
    let w = unquoted(word);
    let last = w.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    if !last.contains(['*', '?', '[']) {
        return false;
    }
    fn glob(p: &[u8], t: &[u8]) -> bool {
        match (p.first(), t.first()) {
            (None, None) => true,
            (Some(b'*'), _) => glob(&p[1..], t) || (!t.is_empty() && glob(p, &t[1..])),
            (Some(b'?') | Some(b'['), Some(_)) => glob(&p[1..], &t[1..]),
            (Some(a), Some(b)) if a == b => glob(&p[1..], &t[1..]),
            _ => false,
        }
    }
    ["skills-removed", "skills-shadow", "bin.bak-20261121-combined"].iter().any(|n| glob(last.as_bytes(), n.as_bytes()))
}

/// Denies file writes or patches targeting a backup or skills-shadow folder.
pub(super) fn path_guard(text: &str) -> Option<Verdict> {
    backup_marker(text).then(deny_backups)
}

fn real_prog(seg: &[String]) -> (usize, String) {
    let mut i = 0;
    while i < seg.len() && ((seg[i].contains('=') && !seg[i].starts_with('-')) || LEADERS.contains(&seg[i].as_str())) {
        i += 1;
    }
    (i, seg.get(i).map(|w| w.rsplit('/').next().unwrap_or(w).to_lowercase()).unwrap_or_default())
}

fn pattern_hit(segs: &[Vec<String>]) -> bool {
    let soft_moved = segs.iter().any(|s| {
        let (i, prog) = real_prog(s);
        matches!(prog.as_str(), "cd" | "pushd") && s.get(i + 1).is_some_and(|d| {
            let d = unquoted(d);
            let d = d.trim_end_matches('/');
            matches!(d, "/var" | "/opt/superbot" | ".claude" | ".codex") || d.ends_with("/.claude") || d.ends_with("/.codex") || d.ends_with('~')
        })
    });
    for seg in segs {
        let (_, prog) = real_prog(seg);
        let changes_things = !BACKUP_READERS.contains(&prog.as_str())
            || (prog == "find" && seg.iter().any(|w| ["-delete", "-exec", "-execdir", "-ok", "-okdir"].contains(&w.as_str())));
        let pattern = seg.iter().any(|w| names_backup_by_pattern(w) && (unquoted(w).contains(".claude/") || unquoted(w).contains(".codex/") || unquoted(w).contains("/var/") || prog == "find"));
        let aside = prog == "find" && seg.iter().any(|w| unquoted(w).contains("-unapproved") || unquoted(w).contains("-removed"));
        if changes_things && (pattern || aside) {
            return true;
        }
    }
    soft_moved && segs.iter().any(|s| s.iter().any(|w| names_backup_by_pattern(w)))
}

fn seg_writes_backup(seg: &[String], cmd_has_marker: bool, after_cd: bool) -> bool {
    let (i, prog) = real_prog(seg);
    let line = seg.join(" ");
    let names = backup_marker(&line);
    if BACKUP_DESTROYERS.contains(&prog.as_str()) && (names || cmd_has_marker) {
        return true;
    }
    let redirect_to_backup = seg.iter().enumerate().any(|(n, w)| match w.split_once('>').map(|(_, t)| t.trim_start_matches('>').to_string()) {
        Some(t) if !t.is_empty() => backup_marker(&t),
        Some(_) => seg.get(n + 1).is_some_and(|t| backup_marker(t)),
        None => false,
    });
    let git_look = prog == "git" && seg.get(i + 1).is_some_and(|a| matches!(a.as_str(), "commit" | "log" | "status" | "diff" | "show" | "add" | "branch"));
    let rg_pre = prog == "rg" && seg.iter().any(|w| w.starts_with("--pre"));
    let find_changes = rg_pre || prog == "find" && seg.iter().any(|w| ["-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fls", "-fprintf"].contains(&w.as_str()));
    let in_place = seg.iter().any(|w| w == "-i" || w.starts_with("--in-place"));
    let tar_look = prog == "tar" && seg.iter().any(|w| w == "-t" || (w.starts_with('-') && !w.starts_with("--") && w.contains('t') && !w.contains('x') && !w.contains('c')) || w == "--list") && !seg.iter().any(|w| w.starts_with("--remove") || w.starts_with("--delete"));
    let systemd_look = prog == "systemctl" && seg.get(i + 1).is_some_and(|a| matches!(a.as_str(), "status" | "is-active" | "is-enabled" | "list-timers" | "show"));
    let changes = !(BACKUP_READERS.contains(&prog.as_str()) || git_look || tar_look || systemd_look) || find_changes || in_place || seg.iter().any(|w| w.starts_with("--delete") || w == "--remove-files");
    let writes_here = BACKUP_DESTROYERS.contains(&prog.as_str()) || ["cp", "install", "ln", "chmod", "chown", "chattr", "touch", "tar", "unzip", "zip"].contains(&prog.as_str()) || in_place || find_changes;
    let into_backup = matches!(prog.as_str(), "cd" | "pushd") && seg.get(i + 1).is_some_and(|d| backup_marker(d));
    into_backup || redirect_to_backup || (names && changes) || (after_cd && writes_here && !tar_look)
}

/// Denies shell commands that would modify, redirect into, or delete backup/skills-shadow paths.
pub(super) fn shell_guard(cmd: &str) -> Option<Verdict> {
    let segs = segments(cmd);
    if pattern_hit(&segs) {
        return Some(deny_backups());
    }
    let leads_to = |seg: &[String]| {
        let (i, prog) = real_prog(seg);
        matches!(prog.as_str(), "cd" | "pushd") && seg.get(i + 1).is_some_and(|d| backup_marker(d))
    };
    let moved = segs.iter().any(|s| leads_to(s));
    let cmd_has_marker = backup_marker(cmd);
    if !cmd_has_marker && !moved {
        return None;
    }
    let mut after_cd = false;
    for seg in &segs {
        if seg_writes_backup(seg, cmd_has_marker, after_cd) {
            return Some(deny_backups());
        }
        if leads_to(seg) {
            after_cd = true;
        }
    }
    None
}
