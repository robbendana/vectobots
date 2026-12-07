//! The pack format and its checker (setup packs plan, section 3 and 4).
//!
//! One Markdown file per pack: a front matter block, a short plain description, then
//! `## Step N: Title` blocks of `key: value` fields. `parse` reads a pack and refuses it
//! (with plain sentences) unless every rule below holds.

use crate::protect;
use crate::scan::{abs_paths, clean_path, has_cmd, is_under, lines, redirect_targets, split_single_quotes};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    Safe,
    NeedsOk,
    NeverAutomatic,
}

impl Risk {
    pub fn as_str(self) -> &'static str {
        match self {
            Risk::Safe => "safe",
            Risk::NeedsOk => "needs-ok",
            Risk::NeverAutomatic => "never-automatic",
        }
    }
}

/// What a step is for. `Audit` steps only look and write a result file. `Cleanup` steps only
/// run the fixed cleanup commands in `protect.rs`. Both can be repeated at any time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Change,
    Audit,
    Cleanup,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Change => "change",
            Kind::Audit => "audit",
            Kind::Cleanup => "cleanup",
        }
    }
    /// Audit and cleanup steps are repeatable and are not part of the in-order sequence.
    pub fn repeatable(self) -> bool {
        self != Kind::Change
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Free,
    Member,
}

impl Level {
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Free => "free",
            Level::Member => "member",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Step {
    pub number: u32,
    pub title: String,
    pub risk: Risk,
    pub kind: Kind,
    pub ask: String,
    pub run: Option<String>,
    pub check: Option<String>,
    /// None when the pack says `undo: none`.
    pub undo: Option<String>,
    /// Settings files copied to the backup folder before the step changes anything.
    pub backup: Vec<String>,
    /// Seconds. Set only for steps that could lock the user out.
    pub confirm_within: Option<u64>,
    pub time_limit: u64,
}

#[derive(Debug, Clone)]
pub struct Pack {
    /// The file name without `.md`: what you type after `packrun`.
    pub id: String,
    pub name: String,
    pub version: String,
    pub needs: String,
    pub time: String,
    pub disk: String,
    pub cost: String,
    pub upkeep: String,
    pub level: Level,
    pub intro: String,
    pub steps: Vec<Step>,
}

impl Pack {
    pub fn step(&self, n: u32) -> Option<&Step> {
        self.steps.iter().find(|s| s.number == n)
    }
}

const HEADER_KEYS: [&str; 8] = ["name", "version", "needs", "time", "disk", "cost", "upkeep", "level"];
const STEP_KEYS: [&str; 9] = ["risk", "kind", "ask", "run", "check", "undo", "backup", "confirm-within", "time-limit"];
const DEFAULT_TIME_LIMIT: u64 = 600;
const MAX_TIME_LIMIT: u64 = 7200;
const MAX_CONFIRM: u64 = 1800;

/// Never allowed in any pack, whatever the risk level.
const FORBIDDEN: [&str; 24] = [
    "| sh", "| bash", "|sh", "|bash", "sudo", "su", "chmod 777", "chmod -R 777", "mkfs", "dd if=", "nsupdate", "curl",
    "wget", "eval", "reboot", "shutdown", "poweroff", "halt", "init 0", "init 6", "userdel", "deluser", "passwd", "base64 -d",
];

/// A safe step may not use any of these.
const NOT_SAFE: [&str; 30] = [
    "ufw allow", "ufw deny", "ufw limit", "ufw enable", "ufw --force", "ufw disable", "ufw reset", "ufw default",
    "ufw delete", "iptables", "nft", "sed -i", "systemctl restart", "systemctl stop", "systemctl reload",
    "systemctl enable", "systemctl disable", "systemctl start", "systemctl mask", "apt-get remove", "apt-get purge",
    "apt-get autoremove", "apt remove", "apt purge", "useradd", "usermod", "crontab", "update-alternatives",
    "systemd-run", "mount",
];

/// Words that mean a step changes the firewall or login, so it needs a lock-out guard.
const LOCKOUT: [&str; 16] = [
    "ufw allow", "ufw deny", "ufw limit", "ufw enable", "ufw --force enable", "ufw disable", "ufw reset", "ufw default",
    "ufw --force disable", "iptables", "nft", "systemctl reload ssh", "systemctl restart ssh", "systemctl reload sshd",
    "systemctl restart sshd", "sshd_config",
];

/// System folders a safe step must not write into.
const SYSTEM_DIRS: [&str; 10] = ["/etc", "/usr", "/bin", "/sbin", "/lib", "/boot", "/root", "/var/lib/dpkg", "/opt/superbot", "/var/spool"];
/// Folders whose files a needs-ok step must list under `backup` when it writes them.
const BACKUP_DIRS: [&str; 2] = ["/etc", "/usr/local"];

/// Commands that write, remove or change things.
const WRITE_VERBS: [&str; 14] =
    ["rm", "mv", "cp", "install", "tee", "touch", "mkdir", "chmod", "chown", "ln", "truncate", "sed -i", "dd", "rmdir"];
/// Extra commands an audit (look-only) step may not use.
const NOT_AUDIT: [&str; 28] = [
    "rm", "mv", "cp", "install", "tee", "touch", "mkdir", "chmod", "chown", "ln", "truncate", "dd", "rmdir", "sed -i",
    "apt-get install", "apt-get remove", "apt-get clean", "apt-get upgrade", "apt-get update", "systemctl start",
    "systemctl stop", "systemctl restart", "systemctl enable", "systemctl disable", "kill", "pkill", "systemd-run", "ufw allow",
];

/// Folders the app user owns. Root must never write inside them: the app user (or a Bot
/// running as it) can swap any name in there for a link to a system file, and root's
/// `chown`, `chmod`, `install` or `>` would follow the link. Such steps run as the app user.
const APP_ZONES: [&str; 2] = ["/home", "/var/lib/vectobots"];

fn in_zone(p: &str) -> bool {
    let p = p.trim_matches(['"', '\'']);
    // A path with `..` cannot be cleaned, so judge it by its raw text.
    let c = clean_path(p).unwrap_or_else(|| p.to_string());
    APP_ZONES.iter().any(|z| is_under(&c, z) || p == *z || p.starts_with(&format!("{z}/")))
}

/// A line that hands its whole work to the app user: `runuser -u <name> -- command`, with an
/// optional `if` or `!` in front and `; then` behind. Anything chained to it, or any
/// redirect of its own (the shell around it is still root), makes it not count.
fn runuser_line(l: &str) -> bool {
    let mut t = l.trim();
    for pre in ["if ", "! "] {
        t = t.strip_prefix(pre).unwrap_or(t).trim_start();
    }
    t = t.strip_suffix("; then").unwrap_or(t).trim_end();
    let Some(rest) = t.strip_prefix("runuser -u ") else { return false };
    let Some((user, _)) = rest.split_once(" -- ") else { return false };
    if user.is_empty() || user == "root" || !user.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') {
        return false;
    }
    let (outside, _) = split_single_quotes(rest);
    let outside = outside.replace("2>&1", "").replace(">&2", "").replace("2>/dev/null", "").replace(">/dev/null", "").replace("> /dev/null", "");
    !(outside.contains(';') || outside.contains('&') || outside.contains('|') || outside.contains('`') || outside.contains("$(") || outside.contains('>') || outside.contains('<'))
}

/// Names and values of `NAME=value` words in the text that point into an app-owned folder,
/// directly or through another such name, so `> "$F"` is caught too.
fn tainted_names(ls: &[String]) -> Vec<String> {
    let mut tainted: Vec<String> = Vec::new();
    for _ in 0..3 {
        for l in ls {
            for tok in l.split_whitespace() {
                let tok = tok.trim_start_matches(['"', '\'']);
                let Some((name, val)) = tok.split_once('=') else { continue };
                let val = val.trim_matches(['"', '\'', ';']);
                let uses = tainted.iter().any(|t| val.contains(&format!("${t}")) || val.contains(&format!("${{{t}}}")));
                let name_ok = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if name_ok && (in_zone(val) || uses) && !tainted.iter().any(|t| t == name) {
                    tainted.push(name.to_string());
                }
            }
        }
    }
    tainted
}

/// Lines that write inside an app-owned folder as root (or `cd` into one, which makes the
/// next relative write land there).
pub(crate) fn root_writes_in_app_folders(text: &str) -> Vec<String> {
    let ls = lines(text);
    let tainted = tainted_names(&ls);
    let mut out = Vec::new();
    for l in &ls {
        if runuser_line(l) {
            continue;
        }
        let (outside, _) = split_single_quotes(l);
        let redirs: Vec<String> = redirect_targets(l).into_iter().filter(|t| !t.starts_with('&') && t != "/dev/null").collect();
        let writes = WRITE_VERBS.iter().any(|v| has_cmd(&outside, v)) || !redirs.is_empty();
        if !writes && !has_cmd(&outside, "cd") {
            continue;
        }
        let mut hit = abs_paths(l).iter().chain(redirs.iter()).find(|p| in_zone(p)).cloned();
        if hit.is_none() {
            hit = tainted.iter().find(|t| l.contains(&format!("${t}")) || l.contains(&format!("${{{t}}}"))).map(|t| format!("${t}"));
        }
        if let Some(h) = hit {
            out.push(h);
        }
    }
    out.sort();
    out.dedup();
    out
}

fn secret_hits(raw: &str) -> Vec<String> {
    let mut errs = Vec::new();
    let low = raw.to_lowercase();
    if raw.contains("-----BEGIN") {
        errs.push("the pack holds a private key header ('-----BEGIN').".to_string());
    }
    for w in [
        "password=", "password =", "passwd=", "api_key", "apikey", "api-key", "secret=", "token=", "authorization:", "bearer ",
        "sk-ant-", "ghp_", "xoxb-",
    ] {
        if low.contains(w) {
            errs.push(format!("a pack never holds a password or key (found '{w}')."));
        }
    }
    for word in raw.split(|c: char| !(c.is_ascii_alphanumeric() || "+=_-".contains(c))) {
        let long = word.len() >= 32;
        let mixed = word.chars().any(|c| c.is_ascii_uppercase())
            && word.chars().any(|c| c.is_ascii_lowercase())
            && word.chars().any(|c| c.is_ascii_digit());
        let hex = word.len() >= 40 && word.chars().all(|c| c.is_ascii_hexdigit());
        if (long && mixed) || hex {
            errs.push("a pack never holds a long key-like text (looks like a token).".to_string());
            break;
        }
    }
    errs
}

fn parse_duration(v: &str) -> Option<u64> {
    let mut it = v.split_whitespace();
    let n: u64 = it.next()?.parse().ok()?;
    let mult = match it.next()? {
        "second" | "seconds" | "sec" | "s" => 1,
        "minute" | "minutes" | "min" | "m" => 60,
        "hour" | "hours" | "h" => 3600,
        _ => return None,
    };
    if it.next().is_some() { None } else { Some(n * mult) }
}

/// Read a pack and refuse it unless it passes every rule. `id` is the file name without `.md`.
pub fn parse(id: &str, text: &str) -> Result<Pack, Vec<String>> {
    let mut errs = Vec::new();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        errs.push(format!("The pack id '{id}' may only use lower case letters, digits and '-'."));
    }
    errs.extend(secret_hits(text));
    let mut lines_it = text.lines();
    if lines_it.next().map(str::trim) != Some("---") {
        errs.push("The file must start with a --- header.".into());
        return Err(errs);
    }
    let mut header: Vec<(String, String)> = Vec::new();
    let mut closed = false;
    for l in lines_it.by_ref() {
        if l.trim() == "---" {
            closed = true;
            break;
        }
        match l.split_once(':') {
            Some((k, v)) => header.push((k.trim().to_string(), v.trim().to_string())),
            None if l.trim().is_empty() => {}
            None => errs.push(format!("Header line has no colon: {l}")),
        }
    }
    if !closed {
        errs.push("The header is never closed with ---.".into());
    }
    let get = |k: &str| header.iter().find(|(hk, _)| hk == k).map(|(_, v)| v.clone()).unwrap_or_default();
    for k in HEADER_KEYS {
        if get(k).is_empty() {
            errs.push(format!("Header is missing '{k}'."));
        }
    }
    for (k, _) in &header {
        if !HEADER_KEYS.contains(&k.as_str()) && k != "models" {
            errs.push(format!("Unknown header field '{k}'."));
        }
    }
    let level = match get("level").as_str() {
        "free" => Level::Free,
        "member" => Level::Member,
        other => {
            errs.push(format!("level must be free or member, not '{other}'."));
            Level::Member
        }
    };

    // Body: intro, then "## Step N: Title" blocks of "key: value" fields.
    let mut intro = String::new();
    let mut raw: Vec<(u32, String, Vec<(String, Vec<String>)>)> = Vec::new();
    for l in lines_it {
        if l.starts_with("## ") {
            match l.strip_prefix("## Step ").and_then(|r| r.split_once(':')) {
                Some((n, title)) => match n.trim().parse::<u32>() {
                    Ok(n) => raw.push((n, title.trim().to_string(), Vec::new())),
                    Err(_) => errs.push(format!("Step number is not a number: {l}")),
                },
                None => errs.push(format!("Step heading needs 'Step N: Title': {l}")),
            }
            continue;
        }
        let Some((_, _, fields)) = raw.last_mut() else {
            intro.push_str(l);
            intro.push('\n');
            continue;
        };
        let key = STEP_KEYS.iter().find(|k| l.strip_prefix(**k).is_some_and(|r| r.starts_with(':')));
        match key {
            Some(k) => fields.push((k.to_string(), vec![l[k.len() + 1..].trim().to_string()])),
            None if l.trim().is_empty() => {}
            None => match fields.last_mut() {
                Some((_, v)) => v.push(l.trim_end().to_string()),
                None => errs.push(format!("Text before the first field of a step: {l}")),
            },
        }
    }

    let mut steps = Vec::new();
    for (i, (n, title, fields)) in raw.iter().enumerate() {
        let label = format!("Step {n}");
        if *n != i as u32 + 1 {
            errs.push(format!("{label}: steps must be numbered 1, 2, 3 in order."));
        }
        if title.is_empty() {
            errs.push(format!("{label}: needs a plain title."));
        }
        for (k, _) in fields {
            if fields.iter().filter(|(x, _)| x == k).count() > 1 {
                errs.push(format!("{label}: '{k}' appears twice."));
                break;
            }
        }
        // Commands keep their line breaks; other fields are one line.
        let f = |k: &str| {
            fields.iter().find(|(fk, _)| fk == k).map(|(_, v)| {
                let joined = if matches!(k, "run" | "check" | "undo") { v.join("\n") } else { v.join(" ") };
                joined.trim().to_string()
            }).filter(|v| !v.is_empty())
        };
        let risk = match f("risk").as_deref() {
            Some("safe") => Risk::Safe,
            Some("needs-ok") => Risk::NeedsOk,
            Some("never-automatic") => Risk::NeverAutomatic,
            other => {
                errs.push(format!("{label}: risk must be safe, needs-ok or never-automatic (got {other:?})."));
                Risk::NeedsOk
            }
        };
        let kind = match f("kind").as_deref() {
            None | Some("change") => Kind::Change,
            Some("audit") => Kind::Audit,
            Some("cleanup") => Kind::Cleanup,
            Some(o) => {
                errs.push(format!("{label}: kind must be change, audit or cleanup (got '{o}')."));
                Kind::Change
            }
        };
        let ask = f("ask").unwrap_or_default();
        if ask.is_empty() {
            errs.push(format!("{label}: needs the sentence shown to the user ('ask')."));
        }
        if ask.len() > 400 {
            errs.push(format!("{label}: 'ask' is too long. Keep it to a few short sentences."));
        }
        if ask.contains('`') || ask.contains("$(") {
            errs.push(format!("{label}: 'ask' is for people. No commands in it."));
        }
        let (run, check) = (f("run"), f("check"));
        let undo = match f("undo") {
            None => {
                errs.push(format!("{label}: needs 'undo' (write 'none' if there is nothing to undo)."));
                None
            }
            Some(u) if u == "none" => None,
            Some(u) => Some(u),
        };
        let backup: Vec<String> = f("backup").map(|b| b.split_whitespace().map(String::from).collect()).unwrap_or_default();
        let confirm = match f("confirm-within") {
            None => None,
            Some(v) => match parse_duration(&v) {
                Some(s) if (60..=MAX_CONFIRM).contains(&s) => Some(s),
                _ => {
                    errs.push(format!("{label}: confirm-within must be 1 to 30 minutes, like '5 minutes'."));
                    None
                }
            },
        };
        let time_limit = match f("time-limit") {
            None => DEFAULT_TIME_LIMIT,
            Some(v) => match parse_duration(&v) {
                Some(s) if (10..=MAX_TIME_LIMIT).contains(&s) => s,
                _ => {
                    errs.push(format!("{label}: time-limit must be 10 seconds to 2 hours, like '30 minutes'."));
                    DEFAULT_TIME_LIMIT
                }
            },
        };
        let step = Step {
            number: *n, title: title.clone(), risk, kind, ask, run, check, undo, backup, confirm_within: confirm, time_limit,
        };
        check_step(&label, &step, &mut errs);
        steps.push(step);
    }
    if steps.is_empty() {
        errs.push("A pack needs at least one step.".into());
    }
    if intro.trim().is_empty() {
        errs.push("A pack needs a short plain description above the first step.".into());
    } else if !intro.to_lowercase().contains("estimate") {
        errs.push("The description must say that the numbers (time, disk, cost) are estimates.".into());
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    Ok(Pack {
        id: id.to_string(),
        name: get("name"),
        version: get("version"),
        needs: get("needs"),
        time: get("time"),
        disk: get("disk"),
        cost: get("cost"),
        upkeep: get("upkeep"),
        level,
        intro: intro.trim().to_string(),
        steps,
    })
}

/// The rules for one step. Run again at run time by the helper.
pub fn check_step(label: &str, s: &Step, errs: &mut Vec<String>) {
    let run = s.run.clone().unwrap_or_default();
    let undo = s.undo.clone().unwrap_or_default();
    let check = s.check.clone().unwrap_or_default();
    let all = format!("{run}\n{undo}\n{check}");

    match s.risk {
        Risk::NeverAutomatic => {
            if s.run.is_some() {
                errs.push(format!("{label}: a never-automatic step has no 'run'. The user does it by hand."));
            }
            if s.undo.is_some() {
                errs.push(format!("{label}: a never-automatic step has 'undo: none'. The user undoes it by hand."));
            }
            if s.confirm_within.is_some() {
                errs.push(format!("{label}: a never-automatic step cannot have 'confirm-within'."));
            }
        }
        _ => {
            if s.run.is_none() {
                errs.push(format!("{label}: needs 'run'."));
            }
            if s.check.is_none() {
                errs.push(format!("{label}: needs a 'check' that proves it worked."));
            }
        }
    }
    for bad in FORBIDDEN {
        if has_cmd(&all, bad) {
            errs.push(format!("{label}: forbidden command '{bad}'."));
        }
    }
    // Only commands that change things are looked at: a never-automatic step may name the
    // setting in its `check`, which only reads it.
    let changing = format!("{run}\n{undo}").to_lowercase();
    if changing.contains("passwordauthentication no") || changing.contains("passwordauthentication=no") {
        errs.push(format!("{label}: turning off password login is never-automatic. The user does it by hand."));
    }
    if has_cmd(&all, "rm -rf /") || has_cmd(&all, "rm -fr /") {
        errs.push(format!("{label}: forbidden command 'rm -rf /'."));
    }
    // Block `rm -rf /` followed by more path text only when it is the root itself or `/*`.
    if all.contains("rm -rf /*") {
        errs.push(format!("{label}: forbidden command 'rm -rf /*'."));
    }

    if s.risk == Risk::Safe {
        for w in NOT_SAFE {
            if run.lines().any(|l| has_cmd(l, w)) {
                errs.push(format!("{label}: marked safe but uses '{w}'. Mark it needs-ok."));
            }
        }
        for l in lines(&run) {
            let writes = WRITE_VERBS.iter().any(|v| has_cmd(&l, v)) || redirect_targets(&l).iter().any(|t| !t.starts_with('&') && t != "/dev/null");
            if writes {
                for p in abs_paths(&l).iter().chain(redirect_targets(&l).iter()) {
                    if let Some(c) = clean_path(p) {
                        if SYSTEM_DIRS.iter().any(|d| is_under(&c, d)) {
                            errs.push(format!("{label}: marked safe but writes to a system folder ({c}). Mark it needs-ok."));
                        }
                    }
                }
            }
        }
    }
    // Root never writes inside a folder the app user owns (a link can be planted there).
    for h in root_writes_in_app_folders(&all) {
        errs.push(format!(
            "{label}: root would write inside an app-owned folder ({h}). Run that command as the app user: runuser -u superbot -- ..."
        ));
    }
    // A needs-ok step that writes a settings file must name it under `backup`.
    if s.risk == Risk::NeedsOk && s.kind == Kind::Change {
        for l in lines(&run) {
            let writes = WRITE_VERBS.iter().any(|v| has_cmd(&l, v)) || redirect_targets(&l).iter().any(|t| !t.starts_with('&') && t != "/dev/null");
            if !writes {
                continue;
            }
            for p in abs_paths(&l).iter().chain(redirect_targets(&l).iter()) {
                if let Some(c) = clean_path(p) {
                    let file_like = !p.ends_with('/') && !p.contains('*') && !p.contains('$');
                    if file_like && BACKUP_DIRS.iter().any(|d| is_under(&c, d)) && !s.backup.contains(&c) && !c.starts_with("/etc/ssl/certs") {
                        errs.push(format!("{label}: writes {c} but does not list it under 'backup'."));
                    }
                }
            }
        }
    }
    for b in &s.backup {
        match clean_path(b) {
            Some(c) if c == *b && BACKUP_DIRS.iter().any(|d| is_under(&c, d)) && !b.ends_with('/') && !b.contains('*') => {}
            _ => errs.push(format!("{label}: backup entry '{b}' must be one file under /etc or /usr/local.")),
        }
    }
    if s.risk == Risk::Safe && !s.backup.is_empty() {
        errs.push(format!("{label}: a safe step changes no settings, so it has no 'backup'."));
    }

    // Lock-out guard.
    if s.risk != Risk::NeverAutomatic && LOCKOUT.iter().any(|w| has_cmd(&run, w)) {
        if s.confirm_within.is_none() {
            errs.push(format!("{label}: changes the firewall or login, so it needs 'confirm-within'."));
        }
        if s.risk != Risk::NeedsOk {
            errs.push(format!("{label}: changes the firewall or login, so it must be needs-ok."));
        }
    }
    if s.confirm_within.is_some() {
        if s.risk != Risk::NeedsOk {
            errs.push(format!("{label}: 'confirm-within' only goes with needs-ok."));
        }
        if s.undo.is_none() {
            errs.push(format!("{label}: 'confirm-within' needs a real 'undo' to switch back to."));
        }
    }

    match s.kind {
        Kind::Change => {}
        Kind::Audit => {
            if s.risk != Risk::Safe {
                errs.push(format!("{label}: an audit step is look-only, so it is safe."));
            }
            if s.undo.is_some() {
                errs.push(format!("{label}: an audit step has 'undo: none'."));
            }
            for l in lines(&format!("{run}\n{check}")) {
                let (outside, quoted) = split_single_quotes(&l);
                for w in NOT_AUDIT {
                    if has_cmd(&outside, w) {
                        errs.push(format!("{label}: an audit step only looks. It may not use '{w}'."));
                    }
                }
                for w in ["-delete", "-exec", "-ok", "-fprint", "-fls"] {
                    if outside.split_whitespace().any(|x| x == w) {
                        errs.push(format!("{label}: an audit step only looks. It may not use '{w}'."));
                    }
                }
                for q in quoted {
                    if q.contains("system(") || q.contains("> \"") || q.contains(">\"") || q.contains("| \"") {
                        errs.push(format!("{label}: an audit step only looks (program text writes or runs something)."));
                    }
                }
                for t in redirect_targets(&l) {
                    let t = t.trim_matches('"');
                    let ok = t.starts_with('&') || t == "/dev/null" || t.starts_with("$VB_RESULT_DIR/");
                    if !ok {
                        errs.push(format!("{label}: an audit step may only write its result file under $VB_RESULT_DIR (found '{t}')."));
                    }
                }
            }
        }
        Kind::Cleanup => {
            if s.risk != Risk::NeedsOk {
                errs.push(format!("{label}: a cleanup step asks every time, so it is needs-ok."));
            }
            if s.undo.is_some() {
                errs.push(format!("{label}: deleted files do not come back, so a cleanup step has 'undo: none'."));
            }
            if !s.backup.is_empty() || s.confirm_within.is_some() {
                errs.push(format!("{label}: a cleanup step has no 'backup' or 'confirm-within'."));
            }
            for e in protect::check_cleanup_text(&run, false) {
                errs.push(format!("{label}: {e}."));
            }
            for e in protect::check_cleanup_text(&check, true) {
                errs.push(format!("{label}: {e}."));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "---\nname: T\nversion: 1\nneeds: x\ntime: 1 min\ndisk: 1 MB\ncost: $0\nupkeep: none\nlevel: free\n---\nPlain words. Numbers are estimates.\n\n";
    fn pack(step: &str) -> String {
        format!("{HEAD}## Step 1: Look\n{step}")
    }
    const GOOD: &str = "risk: safe\nask: I look.\nrun: ls /tmp\ncheck: true\nundo: none\n";

    fn errs(t: &str) -> String {
        parse("t", t).err().unwrap_or_default().join(" | ")
    }

    #[test]
    fn good_pack_parses() {
        let p = parse("t", &pack(GOOD)).unwrap();
        assert_eq!(p.steps.len(), 1);
        assert_eq!(p.steps[0].risk, Risk::Safe);
        assert_eq!(p.level, Level::Free);
    }

    #[test]
    fn multi_line_commands_keep_their_lines() {
        let t = pack("risk: safe\nask: I look.\nrun: echo a\n  echo b\ncheck: true\nundo: none\n");
        let p = parse("t", &t).unwrap();
        assert_eq!(p.steps[0].run.as_deref(), Some("echo a\n  echo b"));
    }

    #[test]
    fn header_rules() {
        assert!(errs(&pack(GOOD).replace("cost: $0\n", "")).contains("missing 'cost'"));
        assert!(errs(&pack(GOOD).replace("level: free", "level: gold")).contains("free or member"));
        assert!(errs(&pack(GOOD).replace("upkeep: none\n", "upkeep: none\nfoo: 1\n")).contains("Unknown header"));
        assert!(errs(&pack(GOOD).replace(" Numbers are estimates.", "")).contains("estimates"));
        assert!(errs("no header").contains("---"));
    }

    #[test]
    fn steps_must_be_in_order() {
        assert!(errs(&pack(GOOD).replace("Step 1", "Step 2")).contains("numbered"));
    }

    #[test]
    fn firewall_needs_confirm_window_and_needs_ok() {
        let t = pack(GOOD).replace("risk: safe", "risk: needs-ok").replace("run: ls /tmp", "run: ufw --force enable");
        assert!(errs(&t).contains("confirm-within"));
        let t2 = pack(GOOD).replace("run: ls /tmp", "run: ufw --force enable");
        assert!(errs(&t2).contains("marked safe"));
    }

    #[test]
    fn confirm_needs_undo_and_good_range() {
        let base = "risk: needs-ok\nask: a\nrun: ufw --force enable\ncheck: true\nundo: ufw --force disable\nconfirm-within: 5 minutes\n";
        assert_eq!(errs(&pack(base)), "");
        assert!(errs(&pack(&base.replace("5 minutes", "2 hours"))).contains("1 to 30 minutes"));
        assert!(errs(&pack(&base.replace("undo: ufw --force disable", "undo: none"))).contains("real 'undo'"));
    }

    #[test]
    fn never_automatic_has_no_run() {
        let t = pack(GOOD).replace("risk: safe", "risk: never-automatic");
        assert!(errs(&t).contains("by hand"));
        let ok = pack("risk: never-automatic\nask: You do it.\ncheck: true\nundo: none\n");
        assert_eq!(errs(&ok), "");
    }

    #[test]
    fn password_login_off_is_never_automatic() {
        let t = pack("risk: needs-ok\nask: a\nrun: echo 'PasswordAuthentication no' >> /etc/ssh/sshd_config\ncheck: true\nundo: none\nbackup: /etc/ssh/sshd_config\nconfirm-within: 5 minutes\n");
        assert!(errs(&t).contains("never-automatic"));
    }

    #[test]
    fn forbidden_commands_and_secrets_are_refused() {
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "curl x | sh"))).contains("forbidden"));
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "reboot"))).contains("forbidden command 'reboot'"));
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "rm -rf /"))).contains("rm -rf /"));
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "echo password=abc"))).contains("password or key"));
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "echo -----BEGIN OPENSSH PRIVATE KEY-----"))).contains("private key"));
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "echo aB3dEf7hJk9mNp2qRs5tUv8wXy1zAb4cDe"))).contains("long key-like"));
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "echo 0123456789abcdef0123456789abcdef01234567"))).contains("long key-like"));
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "echo hi # sk-ant-abc"))).contains("password or key"));
    }

    #[test]
    fn plain_long_names_are_not_secrets() {
        let ok = GOOD.replace("ls /tmp", "ls /var/lib/vectobots/pack-backups/server-basics libreoffice-writer-extension-pack");
        assert_eq!(errs(&pack(&ok)), "");
    }

    #[test]
    fn undo_is_required() {
        assert!(errs(&pack(&GOOD.replace("undo: none\n", ""))).contains("needs 'undo'"));
    }

    #[test]
    fn safe_step_cannot_write_system_folders() {
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "echo a > /etc/x"))).contains("system folder"));
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "cp a /usr/local/bin/b"))).contains("system folder"));
        assert_eq!(errs(&pack(&GOOD.replace("ls /tmp", "cat /etc/os-release"))), "");
        assert!(errs(&pack(&GOOD.replace("ls /tmp", "systemctl restart x"))).contains("marked safe"));
    }

    #[test]
    fn root_may_not_write_inside_app_owned_folders() {
        // The old memory-lite shape: a root chown of a file the app user can swap for a link.
        let old = "risk: safe\nask: a\nrun:\n  F=/home/superbot/data/vault/Welcome.md\n  test -e \"$F\" || echo hi > \"$F\"\n  chown superbot:superbot \"$F\"\ncheck: true\nundo: none\n";
        let e = errs(&pack(old));
        assert!(e.contains("app-owned folder"), "{e}");
        for bad in [
            "install -d -m 0750 -o superbot -g superbot /home/superbot/data/vault",
            "chmod 0600 /home/superbot/data/x",
            "echo a > /home/superbot/data/x",
            "rm -rf /home/superbot/data/vault",
            "cp a /var/lib/vectobots/inbox/a",
            "cd /home/superbot/data",
            "touch /home/superbot/../superbot/x",
            "S=/var/lib/vectobots; D=\"$S/inbox\"; rm -f \"$D/a\"",
        ] {
            let t = format!("risk: safe\nask: a\nrun: {bad}\ncheck: true\nundo: none\n");
            assert!(errs(&pack(&t)).contains("app-owned folder"), "should refuse: {bad}");
        }
        // Reading is fine, and so is doing the work as the app user.
        for good in [
            "ls -ld /home/superbot/data",
            "du -sk /home/superbot/data/vault",
            "runuser -u superbot -- mkdir -p -m 0750 /home/superbot/data/vault",
            "runuser -u superbot -- sh -c 'F=/home/superbot/data/a; echo hi > \"$F\"'",
            "if ! runuser -u superbot -- rmdir /home/superbot/data/vault 2>/dev/null; then\n  echo kept\n  fi",
        ] {
            let t = format!("risk: safe\nask: a\nrun: {good}\ncheck: true\nundo: none\n");
            assert_eq!(errs(&pack(&t)), "", "should allow: {good}");
        }
    }

    #[test]
    fn runuser_does_not_hide_a_root_write() {
        for bad in [
            "runuser -u superbot -- true; rm -f /home/superbot/data/x",
            "runuser -u superbot -- true && chown a /home/superbot/data/x",
            "runuser -u superbot -- cat /etc/hostname > /home/superbot/data/x",
            "runuser -u root -- rm -f /home/superbot/data/x",
            "runuser -u superbot rm -f /home/superbot/data/x",
            "runuser -u superbot -- true | tee /home/superbot/data/x",
        ] {
            let t = format!("risk: safe\nask: a\nrun: {bad}\ncheck: true\nundo: none\n");
            assert!(errs(&pack(&t)).contains("app-owned folder"), "should refuse: {bad}");
        }
    }

    #[test]
    fn needs_ok_writes_must_list_a_backup() {
        let t = "risk: needs-ok\nask: a\nrun: echo a > /etc/foo.conf\ncheck: true\nundo: rm -f /etc/foo.conf\n";
        assert!(errs(&pack(t)).contains("does not list it under 'backup'"));
        assert_eq!(errs(&pack(&format!("{t}backup: /etc/foo.conf\n"))), "");
        assert!(errs(&pack(&format!("{t}backup: /var/x\n"))).contains("backup entry"));
    }

    #[test]
    fn audit_steps_only_look() {
        let a = "kind: audit\nrisk: safe\nask: I look.\nrun: du -sk /var > \"$VB_RESULT_DIR/a.json\"\ncheck: test -s \"$VB_RESULT_DIR/a.json\"\nundo: none\n";
        assert_eq!(errs(&pack(a)), "");
        assert!(errs(&pack(&a.replace("du -sk /var", "rm -rf /var/x"))).contains("only looks"));
        assert!(errs(&pack(&a.replace("$VB_RESULT_DIR/a.json\"\ncheck", "/etc/x\"\ncheck"))).contains("only write its result file"));
        assert!(errs(&pack(&a.replace("du -sk /var", "find /var -delete"))).contains("-delete"));
        assert!(errs(&pack(&a.replace("du -sk /var", "awk 'BEGIN{system(\"x\")}'"))).contains("program text"));
        assert!(errs(&pack(&a.replace("risk: safe", "risk: needs-ok"))).contains("look-only"));
    }

    #[test]
    fn cleanup_steps_are_fixed() {
        let c = "kind: cleanup\nrisk: needs-ok\nask: I delete old temp files.\nrun: find /tmp -xdev -type f -mtime +7 -delete\ncheck: test -d /tmp\nundo: none\n";
        assert_eq!(errs(&pack(c)), "");
        for bad in [
            "rm -rf /home/superbot/data",
            "find /opt/superbot -xdev -type f -mtime +7 -delete",
            "find /home -xdev -type f -mtime +7 -delete",
            "rm /var/backups/vectobots/data-1.tar.gz",
            "rm -r /home/superbot/data/vault",
            "rm -r /etc/credstore.encrypted",
            "rm -rf /var/lib/vectobots",
            "rm -rf /home/superbot/workspace/Library",
            "find /tmp -xdev -type f -mtime +7 -delete && rm -rf /usr",
        ] {
            let e = errs(&pack(&c.replace("find /tmp -xdev -type f -mtime +7 -delete", bad)));
            assert!(e.contains("cleanup"), "{bad}: {e}");
        }
        assert!(errs(&pack(&c.replace("undo: none", "undo: cp a b"))).contains("do not come back"));
        assert!(errs(&pack(&c.replace("risk: needs-ok", "risk: safe"))).contains("needs-ok"));
    }
}
