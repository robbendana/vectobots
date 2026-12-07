//! The Install button, shared part. `botd` (the app) and `botupdate` (the helper that really installs) both read this file.
//!
//! How it fits together (see docs/updates.md and docs/adr/0010-install-button.md):
//! * `botd` can only ASK. When the user taps Install, `botd` drops a small request file into the inbox folder.
//! * `botupdate` runs as its own service, wakes when the inbox is not empty, and does the whole install.
//!   It checks everything again itself and never trusts the request. It writes `status.json`, which `botd` shows.
//! * Nothing installs on its own. The only requests are `check` (look at GitHub), `install <commit>` and `undo`.
//!
//! No dependencies besides serde, so both programs can share it.

#![allow(dead_code)] // each of the two programs uses a different part

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Commits that must never be installed, whatever anyone asks (Rob's standing rule). Matched by the start of the
/// full commit id, so the short form here is enough. Add to this list, never remove from it.
pub const BLOCKED: &[&str] = &["ba1dbe3", "b6ef886", "bef7c3d", "ca001ea", "d9de24b", "4904148"];

/// True when this commit (full or short id) is on the blocklist.
pub fn is_blocked(commit: &str) -> bool {
    let c = commit.trim().to_ascii_lowercase();
    c.len() >= 7 && BLOCKED.iter().any(|b| c.starts_with(b) || b.starts_with(c.as_str()))
}

/// A full commit id: exactly 40 lowercase hex digits.
pub fn valid_commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The first 7 characters, for showing.
pub fn short(commit: &str) -> &str {
    &commit[..commit.len().min(7)]
}

/// Where the helper keeps its files. `UPDATE_DIR` overrides it (tests do).
pub fn dir_from_env() -> PathBuf {
    PathBuf::from(std::env::var("UPDATE_DIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| "/var/lib/botd-update".into()))
}

pub fn status_path(dir: &Path) -> PathBuf {
    dir.join("status.json")
}
pub fn inbox_dir(dir: &Path) -> PathBuf {
    dir.join("inbox")
}
pub fn request_path(dir: &Path) -> PathBuf {
    inbox_dir(dir).join("request.json")
}

/// The commit this binary was built from. `BOTD_COMMIT` (set by the install helper) takes precedence,
/// falling back to the build-time git HEAD (`BOTD_BUILD_COMMIT` from `build.rs`) outside unit tests.
pub fn built_commit() -> Option<&'static str> {
    #[cfg(test)]
    {
        option_env!("BOTD_COMMIT").filter(|c| valid_commit(c))
    }
    #[cfg(not(test))]
    {
        option_env!("BOTD_COMMIT")
            .filter(|c| valid_commit(c))
            .or_else(|| option_env!("BOTD_BUILD_COMMIT").filter(|c| valid_commit(c)))
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

// ---------------------------------------------------------------- requests (botd -> botupdate)

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    /// Look at GitHub and say what is ready.
    Check,
    /// Install exactly this commit, if it is still the approved one.
    Install(String),
    /// Put the version from before the last install back.
    Undo,
}

#[derive(Serialize, Deserialize)]
struct RequestFile {
    action: String,
    #[serde(default)]
    commit: Option<String>,
    #[serde(default)]
    at: i64,
}

pub fn request_json(r: &Request) -> String {
    let (action, commit) = match r {
        Request::Check => ("check", None),
        Request::Install(c) => ("install", Some(c.clone())),
        Request::Undo => ("undo", None),
    };
    serde_json::to_string(&RequestFile { action: action.into(), commit, at: now() }).unwrap()
}

/// Reads a request the helper found in the inbox. Strict: unknown actions, a bad commit id or a blocked commit are refused.
pub fn parse_request(bytes: &[u8]) -> Result<Request, String> {
    if bytes.len() > 4096 {
        return Err("The request is too big".into());
    }
    let f: RequestFile = serde_json::from_slice(bytes).map_err(|_| "The request is not readable".to_string())?;
    match f.action.as_str() {
        "check" => Ok(Request::Check),
        "undo" => Ok(Request::Undo),
        "install" => {
            let c = f.commit.unwrap_or_default();
            if !valid_commit(&c) {
                return Err("The request names no valid version".into());
            }
            if is_blocked(&c) {
                return Err(format!("Version {} is on the never-install list", short(&c)));
            }
            Ok(Request::Install(c))
        }
        _ => Err("The request is not one this helper knows".into()),
    }
}

// ---------------------------------------------------------------- status (botupdate -> botd)

/// The steps of an install, in order: `(id, plain words shown in the app)`. Spanish-ready: short, no jargon.
pub const STEPS: &[(&str, &str)] = &[
    ("download", "Getting the new version"),
    ("build", "Building it"),
    ("test", "Trying it on a copy of your data"),
    ("backup", "Backing up your data"),
    ("install", "Installing it"),
    ("health", "Checking that it works"),
];

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    pub text: String,
    /// "todo", "doing", "done", "failed" or "skipped"
    pub state: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    pub commit: String,
    pub title: String,
    /// What is in it, in plain words (from deploy/update-notes.json at that commit).
    #[serde(default)]
    pub notes: Vec<String>,
    /// What is NOT in it.
    #[serde(default)]
    pub not_included: Vec<String>,
    /// The commit that was reviewed and signed off, when `commit` is a merge of it (the one the owner tapped Merge on).
    /// Empty when the approved head is the reviewed commit itself.
    #[serde(default)]
    pub signed: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// "idle", "checking", "installing", "done", "rolled_back", "failed"
    pub state: String,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub checked_at: Option<i64>,
    /// The version the helper last installed (or last saw running).
    #[serde(default)]
    pub current: Option<String>,
    #[serde(default)]
    pub available: Option<Available>,
    /// The version being installed now, or the one the last install was about.
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub steps: Vec<Step>,
    /// A plain sentence about how the last check or install ended.
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub started_at: Option<i64>,
    #[serde(default)]
    pub finished_at: Option<i64>,
    /// The version before the last install, when it can be put back.
    #[serde(default)]
    pub previous: Option<String>,
    /// When that earlier version was installed (seconds), if known, so the page can say "the version from Nov 21".
    #[serde(default)]
    pub previous_at: Option<i64>,
    /// How the last check or install ended, as a short id the page turns into a sentence (so the sentence can be translated).
    /// `message` carries the same thing in English as a fallback.
    #[serde(default)]
    pub code: Option<String>,
    /// Seconds the last build took, and seconds the app was off during the last install. For the honest times on the page.
    #[serde(default)]
    pub last_build_secs: Option<i64>,
    #[serde(default)]
    pub last_off_secs: Option<i64>,
    /// Installs and go-backs allowed per day, and how many were used in the last 24 hours.
    #[serde(default)]
    pub used_today: Option<i64>,
}

impl Status {
    pub fn idle() -> Status {
        Status { state: "idle".into(), updated_at: now(), ..Default::default() }
    }
    /// All steps "todo".
    pub fn fresh_steps() -> Vec<Step> {
        STEPS.iter().map(|(id, text)| Step { id: (*id).into(), text: (*text).into(), state: "todo".into() }).collect()
    }
    /// Sets one step's state. Earlier steps still "todo" become "done" when this one starts.
    pub fn set_step(&mut self, id: &str, state: &str) {
        let mut before = true;
        for s in &mut self.steps {
            if s.id == id {
                s.state = state.into();
                before = false;
            } else if before && state == "doing" && s.state == "todo" {
                s.state = "done".into();
            }
        }
        self.updated_at = now();
    }
}

pub fn read_status(dir: &Path) -> Option<Status> {
    let bytes = std::fs::read(status_path(dir)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Writes a file so a reader never sees half of it: write beside it, then rename.
pub fn write_atomic(path: &Path, bytes: &[u8], mode: u32) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    {
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(mode).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

pub fn write_status(dir: &Path, s: &Status) -> std::io::Result<()> {
    write_atomic(&status_path(dir), serde_json::to_string_pretty(s).unwrap().as_bytes(), 0o644)
}

// ---------------------------------------------------------------- notes file

/// `deploy/update-notes.json` in a commit: what the update says about itself. Optional.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Notes {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub notes: Vec<String>,
    #[serde(default)]
    pub not_included: Vec<String>,
}

/// Plain text kept short enough for a card: at most `n` lines of at most 200 characters, no control characters.
pub fn tidy_lines(v: Vec<String>, n: usize) -> Vec<String> {
    v.into_iter().map(|s| tidy(&s, 200)).filter(|s| !s.is_empty()).take(n).collect()
}

pub fn tidy(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "feeba6753f6a69181cf6b2c8f18e664197341225";

    #[test]
    fn the_never_install_list_blocks_every_banned_commit_by_full_or_short_id() {
        for b in BLOCKED {
            assert!(is_blocked(b), "{b}");
            assert!(is_blocked(&format!("{b}0000000000000000000000000000000000").chars().take(40).collect::<String>()), "{b} long");
            assert!(is_blocked(&b.to_uppercase()), "{b} upper");
        }
        assert!(!is_blocked(GOOD));
        assert!(!is_blocked(""));
        assert!(!is_blocked("ba1d"), "too short to mean anything");
    }

    #[test]
    fn the_list_has_the_six_commits_from_the_standing_rule() {
        assert_eq!(BLOCKED, &["ba1dbe3", "b6ef886", "bef7c3d", "ca001ea", "d9de24b", "4904148"]);
    }

    #[test]
    fn commit_ids_are_exactly_forty_lowercase_hex_digits() {
        assert!(valid_commit(GOOD));
        assert!(!valid_commit("feeba67"));
        assert!(!valid_commit(&GOOD.to_uppercase()));
        assert!(!valid_commit(&format!("{}g", &GOOD[..39])));
        assert!(!valid_commit("main"));
        assert!(!valid_commit(&format!("{GOOD}0")));
    }

    #[test]
    fn a_request_round_trips_and_odd_ones_are_refused() {
        for r in [Request::Check, Request::Undo, Request::Install(GOOD.into())] {
            assert_eq!(parse_request(request_json(&r).as_bytes()).unwrap(), r);
        }
        assert!(parse_request(b"{\"action\":\"install\"}").is_err());
        assert!(parse_request(b"{\"action\":\"install\",\"commit\":\"main\"}").is_err());
        assert!(parse_request(b"{\"action\":\"rm -rf\"}").is_err());
        assert!(parse_request(b"not json").is_err());
        assert!(parse_request(&vec![b' '; 5000]).is_err());
        let blocked = format!("{}{}", BLOCKED[5], &GOOD[7..]);
        let e = parse_request(format!("{{\"action\":\"install\",\"commit\":\"{blocked}\"}}").as_bytes()).unwrap_err();
        assert!(e.contains("never-install"), "{e}");
    }

    #[test]
    fn steps_move_forward_and_earlier_ones_finish() {
        let mut s = Status::idle();
        s.steps = Status::fresh_steps();
        s.set_step("build", "doing");
        let st: Vec<&str> = s.steps.iter().map(|x| x.state.as_str()).collect();
        assert_eq!(st, ["done", "doing", "todo", "todo", "todo", "todo"]);
    }

    #[test]
    fn status_is_written_whole_and_read_back() {
        let dir = std::env::temp_dir().join(format!("update-core-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Status::idle();
        s.current = Some(GOOD.into());
        s.available = Some(Available { commit: GOOD.into(), title: "Tidy".into(), notes: vec!["a".into()], not_included: vec![], signed: None });
        write_status(&dir, &s).unwrap();
        assert_eq!(read_status(&dir).unwrap(), s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn notes_text_is_trimmed_for_a_card() {
        let long = "x".repeat(500);
        let v = tidy_lines(vec!["  hi\u{7} there ".into(), "".into(), long], 5);
        assert_eq!(v[0], "hi there");
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].len(), 200);
    }

    #[test]
    fn build_commit_env_is_valid_when_present() {
        if let Some(c) = option_env!("BOTD_BUILD_COMMIT") {
            assert!(valid_commit(c), "invalid BOTD_BUILD_COMMIT: {c}");
        }
    }
}
