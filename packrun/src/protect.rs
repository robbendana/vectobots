//! The protected list and the cleanup rules (setup packs plan, section 9).
//!
//! Cleanup steps are the only steps that delete things the user did not just install. They are
//! held to a closed grammar: every line must be one of a few fixed command shapes that name one
//! of a few fixed target folders. Anything else is refused when the pack is checked (build and
//! test time) and again when a step runs.

use crate::scan::{abs_paths, clean_path, is_under, lines, norm_ws};

/// The only folders a cleanup step may name. Hard coded on purpose.
pub const CLEANUP_TARGETS: [&str; 4] = ["/tmp", "/var/tmp", "/var/log", "/var/cache/apt/archives"];

/// Folder names that are protected wherever they appear in a path.
const PROTECTED_NAMES: [(&str, &str); 12] = [
    ("vault", "the Vault and keys"),
    ("credstore", "keys and credentials"),
    ("credstore.encrypted", "keys and credentials"),
    ("notes", "notes"),
    ("library", "the Library"),
    ("backups", "backups"),
    ("pack-backups", "backups"),
    ("pack-state", "pack records"),
    ("vectobots", "VectoBots data"),
    ("superbot", "VectoBots data"),
    ("app.sqlite", "the VectoBots database"),
    (".ssh", "keys and credentials"),
];

/// Folders that are protected as a whole (and everything under them).
const PROTECTED_TREES: [(&str, &str); 24] = [
    ("/opt/superbot", "the app itself"),
    ("/opt", "installed apps"),
    ("/home", "home folders and VectoBots data"),
    ("/root", "the admin home folder"),
    ("/var/lib", "system and app data"),
    ("/var/backups", "backups"),
    ("/var/log/vectobots", "the VectoBots log"),
    ("/etc", "system settings"),
    ("/usr", "system programs"),
    ("/bin", "system programs"),
    ("/sbin", "system programs"),
    ("/lib", "system programs"),
    ("/lib32", "system programs"),
    ("/lib64", "system programs"),
    ("/boot", "the boot files"),
    ("/sys", "system folders"),
    ("/proc", "system folders"),
    ("/dev", "system folders"),
    ("/run", "system folders"),
    ("/srv", "served files"),
    ("/mnt", "attached disks"),
    ("/media", "attached disks"),
    ("/snap", "system programs"),
    ("/var/mail", "mail"),
];

/// Why a path must never be touched by a cleanup step, or None if it is not protected.
/// Paths with `..`, `~` or `$` are treated as protected: a cleanup target must be fixed text.
pub fn protected_reason(path: &str) -> Option<&'static str> {
    if path.contains('$') || path.contains('~') || path.contains('`') {
        return Some("a path that is not fixed text");
    }
    let Some(p) = clean_path(path) else { return Some("a path with '..'") };
    if p == "/" {
        return Some("the whole disk");
    }
    for comp in p.split('/') {
        let lc = comp.to_lowercase();
        if let Some((_, why)) = PROTECTED_NAMES.iter().find(|(n, _)| lc == *n || (n.contains('.') && lc.starts_with(n))) {
            return Some(why);
        }
    }
    PROTECTED_TREES.iter().find(|(t, _)| is_under(&p, t)).map(|(_, why)| *why)
}

/// True when a path is one of the fixed cleanup targets or inside one, and not protected.
pub fn is_allowed_target(path: &str) -> bool {
    match clean_path(path) {
        Some(p) => protected_reason(&p).is_none() && CLEANUP_TARGETS.iter().any(|t| is_under(&p, t)),
        None => false,
    }
}

/// Fixed command shapes a cleanup step may use. `{N}` is a whole number from 1 to 3650.
const RUN_SHAPES: [&str; 10] = [
    "apt-get clean",
    "find /tmp -xdev -type f -mtime +{N} -delete",
    "find /var/tmp -xdev -type f -mtime +{N} -delete",
    "find /var/log -xdev -type f -not -path \"/var/log/vectobots/*\" -mtime +{N} \\( -name \"*.gz\" -o -name \"*.old\" -o -name \"*.[0-9]\" \\) -delete",
    "journalctl --vacuum-time={N}d",
    "df -k /",
    "du -sk /tmp",
    "du -sk /var/tmp",
    "du -sk /var/log",
    "du -sk /var/cache/apt/archives",
];

/// Extra shapes allowed in a cleanup step's `check` (read-only, and nothing else).
const CHECK_SHAPES: [&str; 7] = [
    "true",
    "test -d /tmp",
    "test -d /var/tmp",
    "test -d /var/log",
    "test -d /var/cache/apt/archives",
    "journalctl --disk-usage",
    "df -k /",
];

fn shape_matches(shape: &str, line: &str) -> bool {
    match shape.split_once("{N}") {
        None => shape == line,
        Some((pre, post)) => {
            let Some(rest) = line.strip_prefix(pre) else { return false };
            let Some(mid) = rest.strip_suffix(post) else { return false };
            !mid.is_empty()
                && mid.len() <= 4
                && mid.chars().all(|c| c.is_ascii_digit())
                && mid.parse::<u32>().is_ok_and(|n| (1..=3650).contains(&n))
        }
    }
}

fn line_ok(line: &str, allow_check_shapes: bool) -> bool {
    let line = norm_ws(line);
    RUN_SHAPES.iter().any(|s| shape_matches(s, &line)) || (allow_check_shapes && CHECK_SHAPES.contains(&line.as_str()))
}

/// Problems with the text of a cleanup step's `run` (or `check` when `is_check`).
pub fn check_cleanup_text(text: &str, is_check: bool) -> Vec<String> {
    let mut errs = Vec::new();
    for p in abs_paths(text) {
        if p == "/var/log/vectobots/*" {
            continue; // the exclusion inside the fixed old-logs command
        }
        if let Some(why) = protected_reason(&p) {
            // Naming a target folder itself is fine; only protected places are refused here.
            if !CLEANUP_TARGETS.iter().any(|t| *t == p) {
                errs.push(format!("cleanup touches a protected place ({why}): {p}"));
            }
        } else if !is_allowed_target(&p) && p != "/" && !p.starts_with("/dev/null") {
            errs.push(format!("cleanup names a folder that is not an allowed target: {p}"));
        }
    }
    for l in lines(text) {
        if !line_ok(&l, is_check) {
            errs.push(format!("cleanup line is not one of the fixed cleanup commands: {l}"));
        }
    }
    errs
}

/// The cleanup target folders a step's text names (used again at run time).
pub fn targets_named(text: &str) -> Vec<String> {
    let mut v: Vec<String> = abs_paths(text)
        .into_iter()
        .filter(|p| !p.contains('*')) // the exclusion pattern inside the old-logs command
        .filter_map(|p| clean_path(&p))
        .filter(|p| CLEANUP_TARGETS.iter().any(|t| is_under(p, t)))
        .collect();
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_places() {
        for p in [
            "/home/superbot/data", "/home/anyone/tmp", "/opt/superbot/bin/botd", "/var/lib/vectobots/pack-backups",
            "/var/backups/vectobots", "/etc/ssh", "/usr/bin", "/", "/boot", "/var/log/vectobots/packs.log",
            "/tmp/vault", "/tmp/x/Library/a", "/var/tmp/notes/a", "/tmp/../etc", "$HOME/x", "~/x",
            "/etc/credstore.encrypted/a.cred", "/tmp/app.sqlite-wal",
        ] {
            assert!(protected_reason(p).is_some(), "{p} should be protected");
        }
        for p in ["/tmp", "/tmp/a/b.txt", "/var/tmp/x", "/var/log/syslog.1", "/var/cache/apt/archives/a.deb"] {
            assert!(protected_reason(p).is_none(), "{p} should not be protected");
        }
    }

    #[test]
    fn allowed_targets() {
        assert!(is_allowed_target("/tmp/a"));
        assert!(is_allowed_target("/var/log/syslog.1"));
        assert!(!is_allowed_target("/var/log/vectobots/packs.log"));
        assert!(!is_allowed_target("/var/lib/apt/lists"));
        assert!(!is_allowed_target("/home/x/tmp"));
    }

    #[test]
    fn fixed_shapes_only() {
        assert!(check_cleanup_text("apt-get clean", false).is_empty());
        assert!(check_cleanup_text("find /tmp -xdev -type f -mtime +7 -delete", false).is_empty());
        assert!(check_cleanup_text("journalctl --vacuum-time=30d", false).is_empty());
        for bad in [
            "rm -rf /tmp/*",
            "find /tmp -mtime +7 -delete",
            "find /tmp -xdev -type f -mtime +0 -delete",
            "find /tmp -xdev -type f -mtime +7 -delete; rm -rf /home",
            "find /home -xdev -type f -mtime +7 -delete",
            "find /var/log -xdev -type f -mtime +7 -delete",
            "apt-get clean && apt-get remove -y x",
            "rm /var/lib/vectobots/pack-backups/a",
            "find /var/tmp -xdev -type f -mtime +$X -delete",
        ] {
            assert!(!check_cleanup_text(bad, false).is_empty(), "should refuse: {bad}");
        }
    }

    #[test]
    fn check_shapes_only_in_checks() {
        assert!(check_cleanup_text("test -d /tmp", true).is_empty());
        assert!(!check_cleanup_text("test -d /tmp", false).is_empty());
        assert!(!check_cleanup_text("test -d /home", true).is_empty());
    }

    #[test]
    fn targets() {
        assert_eq!(targets_named("find /tmp -xdev -type f -mtime +7 -delete\ndu -sk /var/tmp"), vec!["/tmp", "/var/tmp"]);
        let logs = "find /var/log -xdev -type f -not -path \"/var/log/vectobots/*\" -mtime +30 \\( -name \"*.gz\" -o -name \"*.old\" -o -name \"*.[0-9]\" \\) -delete";
        assert_eq!(targets_named(logs), vec!["/var/log"]);
    }
}
