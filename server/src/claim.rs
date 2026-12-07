//! First-run claim, password setup and password recovery.
//! Plans: plug-and-play setup sections 4 (step 6), 5 and 12 (layers 1 and 3).
//!
//! The problem: a public address with a fresh server behind it. Until the owner claims it, the server
//! must answer nothing but the claim page, health and the install stage. After the claim, the owner's
//! password is kept as a salted slow verifier (`auth.json`), and a recovery code (shown once) and a console
//! command (`botd reset-link`) are the two ways back in without an account anywhere.
//!
//! Safety rules this file keeps (read them before changing anything):
//!  1. Deny by default. The `gate` middleware runs OUTSIDE every other layer and route, so no page, API,
//!     websocket, upload, webhook, file or Bot route answers until the server is claimed and its recovery
//!     code is confirmed, except the short allow-list in `allowed`. A Bot's token does not bypass it.
//!  2. `Unclaimed` is simply "there is no valid auth.json". Nothing else can put a server in that state.
//!  3. The claim code is checked first, with a constant-time compare of hashes. A wrong guess and a wrong
//!     everything-else look the same. Every guess is charged BEFORE it is checked (so a flood of parallel
//!     guesses cannot slip through before the lockout starts) and refunded only if the code was right.
//!  4. Lockout is per client address plus one global bucket, both with exponential backoff. It lives in memory, so the
//!     owner can always clear it by restarting botd from the console; the real defence is that every code here is long
//!     and random (a guesser gets a handful of tries an hour, nowhere near enough).
//!  5. A reset (recovery code, or the console link) writes ONLY `auth.json`, `claim.json`, `reset-link.json` and, through `session::end_all`, `sessions.json`. It never opens Bot data, memory,
//!     the Library, the Vault or AI keys. There is a test for that.
//!  6. The old systemd credential password wins when it is set: then this whole module stays off and every
//!     route behaves exactly as before. `CLAIM=off` turns it off in any case.
//!
//! Who may call what (also written at each route):
//!  - public (anyone): GET /claim /forgot /reset (pages), GET /claim/status, GET /claim/notice,
//!    GET /setup-status, POST /claim, POST /claim/forgot, POST /claim/reset. Each is gated by stage and,
//!    where it changes anything, by a secret the caller must hold (claim code, recovery code, one-time link).
//!  - signed-in user only: POST /claim/new-code and POST /claim/saved (first-run screens),
//!    POST /api/account/recovery-checked and POST /api/account/recovery-code. A Bot's token gets 401 or 403.

use axum::extract::{ConnectInfo, Request};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

// ---------------------------------------------------------------------------------------------------------------------
// Settings

/// PBKDF2-HMAC-SHA256 rounds for new verifiers. 600,000 is the OWASP figure for this algorithm. Debug builds (tests,
/// the dev server) use fewer so a test run is quick; every verifier stores its own round count, so both kinds verify.
const PBKDF2_ITERS: u32 = if cfg!(debug_assertions) { 20_000 } else { 600_000 };
const ALG: &str = "pbkdf2-sha256";
/// How long the "password was changed" banner shows on the sign-in page after a reset: 7 days, then never.
const BANNER_SECS: u64 = 7 * 24 * 3600;
/// After this long the app quietly asks the owner to check where the recovery code is kept.
const RECHECK_SECS: u64 = 7 * 24 * 3600;
/// A console reset link works this long, once.
const LINK_SECS: u64 = 30 * 60;
const MIN_PASSWORD: usize = 10;
const MAX_PASSWORD: usize = 128;
/// Largest body any claim route reads.
const MAX_BODY: usize = 16 * 1024;
/// Letters and digits that cannot be mistaken for each other: no 0 O 1 I L.
const ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
/// Codes are read from a screen and typed by hand, so they are short and in groups of four. A claim code is 16 characters
/// (four groups, made by the setup page or the installer) and a recovery code is 24 (six groups, made here). With 31
/// symbols that is about 79 bits and 119 bits. The sign-in lockout, not the length, stops guessing.
const GROUPS: usize = 6;
const GROUP_LEN: usize = 4;
/// Slow password checks that may run at once, and how many may wait. Past that a sign-in answers "no" at once,
/// so a flood of bad logins cannot eat the CPU or pile up threads.
const SLOW_RUNNING: usize = 3;
const SLOW_WAITING: usize = 24;

// ---------------------------------------------------------------------------------------------------------------------
// Files

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Verifier {
    alg: String,
    iters: u32,
    salt: String,
    hash: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct AuthFile {
    v: u32,
    password: Verifier,
    recovery: Verifier,
    /// When the password was last reset with the recovery code or the reset link (drives the 7 day banner).
    #[serde(default)]
    reset_at: u64,
    /// How: "recovery" (the recovery code) or "link" (the reset link). Empty on files written before this existed.
    #[serde(default)]
    reset_by: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct ClaimFile {
    v: u32,
    /// "unclaimed", "recovery" (password set, recovery code not yet confirmed saved) or "claimed".
    stage: String,
    #[serde(default)]
    claimed_at: u64,
    #[serde(default)]
    recovery_confirmed: bool,
    /// When the owner said "I saved it" for the current recovery code.
    #[serde(default)]
    confirmed_at: u64,
    /// When the owner dismissed the "check your recovery code" reminder (0 = not yet).
    #[serde(default)]
    recovery_checked_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Bucket {
    fails: u32,
    locked_until: u64,
    last: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct LinkFile {
    /// sha256 of the token (the token itself is only ever printed on the console).
    hash: String,
    expires: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Unclaimed,
    /// Password chosen; waiting for "I saved my recovery code". The app stays closed.
    Recovery,
    Claimed,
}

// ---------------------------------------------------------------------------------------------------------------------
// Small helpers

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

fn sha256_hex(s: &[u8]) -> String {
    hex(&Sha256::digest(s))
}

/// Constant-time comparison (same length is assumed public).
fn same(a: &[u8], b: &[u8]) -> bool {
    crate::same(a, b)
}

/// Uppercase, no spaces, no dashes: how a claim code or recovery code is read, whatever the person typed.
pub fn normalize_code(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != '-').flat_map(char::to_uppercase).collect()
}

fn pbkdf2(password: &[u8], salt: &[u8], iters: u32) -> [u8; 32] {
    type H = Hmac<Sha256>;
    let base = H::new_from_slice(password).expect("HMAC takes a key of any length");
    let mut m = base.clone();
    m.update(salt);
    m.update(&1u32.to_be_bytes());
    let mut u: [u8; 32] = m.finalize().into_bytes().into();
    let mut t = u;
    for _ in 1..iters.max(1) {
        let mut m = base.clone();
        m.update(&u);
        u = m.finalize().into_bytes().into();
        for (a, b) in t.iter_mut().zip(u.iter()) {
            *a ^= b;
        }
    }
    t
}

fn make_verifier(secret: &[u8]) -> Verifier {
    let salt = crate::random_bytes(16);
    Verifier { alg: ALG.into(), iters: PBKDF2_ITERS, hash: hex(&pbkdf2(secret, &salt, PBKDF2_ITERS)), salt: hex(&salt) }
}

fn check_verifier(v: &Verifier, input: &[u8]) -> bool {
    if v.alg != ALG || v.iters == 0 || v.iters > 20_000_000 {
        return false;
    }
    let (Some(salt), Some(want)) = (unhex(&v.salt), unhex(&v.hash)) else { return false };
    same(&pbkdf2(input, &salt, v.iters), &want)
}

/// A recovery code: 6 groups of 4 characters (24) from an alphabet without look-alikes, e.g. `K7QM-2WXB-9HTC-4DFN-6PRV-XE3A`.
fn new_recovery_code() -> String {
    let mut out = String::new();
    for g in 0..GROUPS {
        if g > 0 {
            out.push('-');
        }
        let mut n = 0;
        while n < GROUP_LEN {
            // Rejection sampling: 248 = 31 * 8, so every letter is equally likely.
            for b in crate::random_bytes(16) {
                if b < 248 && n < GROUP_LEN {
                    out.push(ALPHABET[b as usize % ALPHABET.len()] as char);
                    n += 1;
                }
            }
        }
    }
    out
}

/// Write a file the way this module always does: private (0600), whole or not at all.
fn write_private(path: &Path, body: &[u8]) -> std::io::Result<()> {
    write_private_for(path, body, None)
}

/// Same, and the finished file belongs to `owner` (uid, gid). The owner is set on the OPEN temp file, before the rename, with
/// fchown: a chown by path after the rename would follow a symlink that somebody swapped in, and root would hand them /etc/shadow.
fn write_private_for(path: &Path, body: &[u8], owner: Option<(u32, u32)>) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = path.with_extension(format!("{}.tmp", hex(&crate::random_bytes(4))));
    let result = (|| {
        // create_new: never follow or reuse a name somebody else prepared.
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        if let Some((uid, gid)) = owner {
            // Best effort: a non-root user can only give the file to itself, which it already is.
            let _ = std::os::unix::fs::fchown(&f, Some(uid), Some(gid));
        }
        f.write_all(body)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn write_json<T: Serialize>(path: &Path, v: &T) -> std::io::Result<()> {
    write_private(path, &serde_json::to_vec_pretty(v).map_err(std::io::Error::other)?)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

// ---------------------------------------------------------------------------------------------------------------------
// Password rule

/// Passwords almost everyone tries first. Checked after lowering the case, dropping everything but letters and digits,
/// and dropping trailing digits (so `Password2024!` is caught). Only words that could pass the length rule matter.
const COMMON: &[&str] = &[
    "password", "passw0rd", "passwort", "contrasena", "contrase", "letmein", "welcome", "iloveyou", "trustno", "sunshine",
    "princess", "football", "baseball", "basketball", "superman", "batman", "starwars", "whatever", "qwertyuiop", "qwertyuiopasdf",
    "qwerty", "asdfghjkl", "asdfghjklzxcv", "zxcvbnm", "adminadmin", "administrator", "changeme", "default", "master",
    "monkey", "dragon", "shadow", "michael", "jennifer", "computer", "internet", "mustang", "abcdefgh", "abcdefghij", "abc123",
    "freedom", "secret", "secretsecret", "hello", "helloworld", "login", "loginlogin", "access", "killer", "hunter", "hunter2",
    "ninja", "pokemon", "samsung", "google", "facebook", "youtube", "amazon", "chocolate", "ranger", "jordan", "liverpool",
    "pepper", "cookie", "flower", "lovelove", "teamo", "tequiero", "mexico", "mexico123", "futbol", "america", "chivas",
    "vectobots", "superbot", "megabots", "personalbots", "mybots", "botbot", "myserver", "server", "serverserver", "claim",
    "recovery", "owner", "ownerowner", "testtest", "testing", "test1234", "temp1234", "temporary", "newpassword", "mypassword",
    "yourpassword", "thepassword", "passpass", "passwordpassword", "1234567890", "12345678910", "0123456789", "0987654321",
    "9876543210", "1q2w3e4r", "1q2w3e4r5t", "zaq12wsx", "1qaz2wsx", "q1w2e3r4", "qazwsxedc", "poiuytrewq", "lkjhgfdsa",
];

/// Runs of letters or digits a keyboard or the alphabet already spells out.
const SEQUENCES: &[&str] = &["abcdefghijklmnopqrstuvwxyz", "qwertyuiopasdfghjklzxcvbnm", "01234567890123456789", "azertyuiopqsdfghjklmwxcvbn"];

/// Why a password is not accepted: short codes the page turns into plain words. Empty means fine.
pub fn password_problems(pw: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    let n = pw.chars().count();
    if pw.trim().is_empty() || n < MIN_PASSWORD {
        out.push("short");
    }
    if n > MAX_PASSWORD {
        out.push("long");
    }
    let simple: String = pw.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    let stripped = simple.trim_end_matches(|c: char| c.is_ascii_digit());
    let distinct = pw.chars().collect::<std::collections::HashSet<_>>().len();
    let in_sequence = simple.len() >= 6
        && SEQUENCES.iter().any(|s| s.contains(simple.as_str()) || s.chars().rev().collect::<String>().contains(simple.as_str()));
    if n >= MIN_PASSWORD && (distinct < 5 || in_sequence) {
        out.push("simple");
    }
    // A common word, with or without digits after it, or a common word repeated.
    let common = COMMON.iter().any(|w| {
        simple == *w || stripped == *w || (!stripped.is_empty() && stripped.len() % w.len() == 0 && stripped == w.repeat(stripped.len() / w.len()))
    });
    if common && !out.contains(&"short") {
        out.push("common");
    }
    // The product's own name is the first thing a guesser tries.
    if simple.contains(&crate::product::PRODUCT.to_ascii_lowercase()) || simple.contains("superbot") {
        out.push("name");
    }
    out
}

// ---------------------------------------------------------------------------------------------------------------------
// Lockout

fn lock_secs(fails: u32, free: u32, base: u64, cap: u64) -> u64 {
    if fails <= free { 0 } else { base.saturating_mul(1u64 << (fails - free - 1).min(20)).min(cap) }
}

/// Per client address, with one global bucket on top. Every attempt is charged before it is checked.
struct Limits {
    ip: HashMap<String, Bucket>,
    global: Bucket,
    global_free: u32,
}

// A person who mistypes a few times is never locked; a guesser is slowed quickly and then stopped.
const IP_FREE: u32 = 4;
const IP_BASE: u64 = 30;
const IP_CAP: u64 = 3600;
// The per-address bucket is the real guard (codes are about 80 bits (claim) and 120 bits (recovery)). The server-wide bucket is only a very high ceiling against a flood
// from thousands of addresses; set low it would let anybody lock the owner out, and server names are public within minutes.
const GLOBAL_FREE: u32 = 1000;
const GLOBAL_BASE: u64 = 30;
const GLOBAL_CAP: u64 = 300;
const MAX_IPS: usize = 4096;

impl Limits {
    fn new() -> Limits {
        Limits { ip: HashMap::new(), global: Bucket::default(), global_free: GLOBAL_FREE }
    }

    /// Charge one attempt. Err(seconds) means locked out now: the attempt must not be checked at all.
    /// `global` false is for the console link only: its token is 256 bits, so the only point of counting is to slow a flood from one address,
    /// and it must keep working while someone is hammering the other doors.
    fn begin(&mut self, ip: &str, now: u64, global: bool) -> Result<(), u64> {
        if self.global.last + 3600 < now && self.global.locked_until <= now {
            self.global = Bucket::default();
        }
        if global && self.global.locked_until > now {
            return Err(self.global.locked_until - now);
        }
        if self.ip.len() >= MAX_IPS {
            self.ip.retain(|_, b| b.locked_until > now || b.last + 3600 > now);
        }
        let key = if self.ip.len() >= MAX_IPS && !self.ip.contains_key(ip) { "overflow" } else { ip };
        let b = self.ip.entry(key.to_string()).or_default();
        if b.last + 86400 < now && b.locked_until <= now {
            *b = Bucket::default();
        }
        if b.locked_until > now {
            return Err(b.locked_until - now);
        }
        b.fails += 1;
        b.last = now;
        b.locked_until = if b.fails > IP_FREE { now + lock_secs(b.fails, IP_FREE, IP_BASE, IP_CAP) } else { 0 };
        if global {
            let g = &mut self.global;
            g.fails += 1;
            g.last = now;
            g.locked_until = if g.fails > self.global_free { now + lock_secs(g.fails, self.global_free, GLOBAL_BASE, GLOBAL_CAP) } else { 0 };
        }
        Ok(())
    }

    /// The code was right but something else (a weak password) was not: give the attempt back.
    fn refund(&mut self, ip: &str) {
        if let Some(b) = self.ip.get_mut(ip) {
            b.fails = b.fails.saturating_sub(1);
            if b.fails <= IP_FREE {
                b.locked_until = 0;
            }
        }
        let g = &mut self.global;
        g.fails = g.fails.saturating_sub(1);
        if g.fails <= self.global_free {
            g.locked_until = 0;
        }
    }

    fn success(&mut self, ip: &str) {
        self.ip.remove(ip);
        self.global = Bucket::default();
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The state machine

#[derive(Clone)]
pub struct Cfg {
    pub data_dir: PathBuf,
    /// The systemd credential password (empty when none). When set, this module is off.
    pub credential: String,
    /// The `CLAIM` env: "off", "on" or unset.
    pub mode: Option<String>,
    /// File holding the sha256 hex of the normalized claim code (written by the installer).
    pub hash_file: PathBuf,
    /// File the installer writes its stage into.
    pub stage_file: PathBuf,
}

impl Cfg {
    pub fn from_env(data_dir: &Path, credential: &str) -> Cfg {
        let env = |k: &str, d: &str| std::env::var(k).ok().filter(|v| !v.is_empty()).unwrap_or_else(|| d.to_string());
        Cfg {
            data_dir: data_dir.to_path_buf(),
            credential: credential.to_string(),
            mode: std::env::var("CLAIM").ok().filter(|v| !v.is_empty()).map(|v| v.to_ascii_lowercase()),
            hash_file: PathBuf::from(env("CLAIM_HASH_FILE", "/etc/vectobots/claim.hash")),
            stage_file: PathBuf::from(env("INSTALL_STAGE_FILE", "/var/lib/vectobots/install-stage")),
        }
    }

    /// On when: no credential password and CLAIM is not "off" and (CLAIM=on, or this server already has a claim code,
    /// a claim state or a password of its own). A server with none of those (a dev machine, an existing install without
    /// a password) is left exactly as it was.
    fn enabled(&self) -> bool {
        if !self.credential.is_empty() || self.mode.as_deref() == Some("off") {
            return false;
        }
        self.mode.as_deref() == Some("on")
            || self.hash_file.exists()
            || self.data_dir.join("claim.json").exists()
            || self.data_dir.join("auth.json").exists()
    }
}

struct Rt {
    stage: Stage,
    auth: Option<AuthFile>,
    file: ClaimFile,
}

pub struct Claim {
    cfg: Cfg,
    enabled: bool,
    rt: RwLock<Rt>,
    limits: Mutex<Limits>,
}

/// Why something was refused. The page turns each into plain words.
#[derive(Debug, PartialEq)]
pub enum Fail {
    /// Locked out; try again after this many seconds.
    Locked(u64),
    /// Wrong code, link or password. Never says which.
    Wrong,
    /// The new password does not pass the rule (reasons are short codes).
    Weak(Vec<&'static str>),
    /// Not possible in the stage the server is in.
    NotNow,
    /// The files could not be written.
    Internal,
}

/// What a successful claim or reset hands back: the recovery code (to show once) and the session secret for the cookie.
pub struct Done {
    pub recovery_code: String,
    pub secret: String,
}

/// Never prints the code, so it cannot end up in a log by accident.
impl std::fmt::Debug for Done {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Done(..)")
    }
}

impl Claim {
    pub fn open(cfg: Cfg) -> Claim {
        let enabled = cfg.enabled();
        let dir = cfg.data_dir.clone();
        let auth: Option<AuthFile> = if enabled { read_json::<AuthFile>(&dir.join("auth.json")).filter(valid_auth) } else { None };
        if enabled && dir.join("auth.json").exists() && auth.is_none() {
            eprintln!("Claim: auth.json is unreadable or damaged, so this server counts as unclaimed. The claim code can set it up again.");
        }
        let file: ClaimFile = if enabled { read_json(&dir.join("claim.json")).unwrap_or_default() } else { ClaimFile::default() };
        let stage = if !enabled {
            Stage::Claimed
        } else if auth.is_none() {
            Stage::Unclaimed
        } else if file.stage == "recovery" && !file.recovery_confirmed {
            Stage::Recovery
        } else {
            Stage::Claimed
        };
        if enabled {
            tighten(&dir.join("auth.json"));
            tighten(&dir.join("claim.json"));
        }
        Claim { cfg, enabled, rt: RwLock::new(Rt { stage, auth, file }), limits: Mutex::new(Limits::new()) }
    }

    /// Whether this module is in charge at all (false: credential password, or CLAIM=off, or a plain dev server).
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn stage(&self) -> Stage {
        self.rt.read().unwrap().stage
    }

    /// The app is closed: not yet claimed, or the recovery code is not yet confirmed.
    pub fn blocking(&self) -> bool {
        self.enabled && self.stage() != Stage::Claimed
    }

    /// True when a password exists (the credential, or a chosen one). False means "open server" as before.
    pub fn password_set(&self) -> bool {
        !self.cfg.credential.is_empty() || self.rt.read().unwrap().auth.is_some()
    }

    /// The text session tags are made from. The credential password itself (so Rob's live sessions stay valid), or the stored
    /// verifier's salt and hash. A new password gives a new salt, so every old session ends.
    pub fn session_secret(&self) -> String {
        if !self.cfg.credential.is_empty() {
            return self.cfg.credential.clone();
        }
        match &self.rt.read().unwrap().auth {
            Some(a) => format!("{}:{}", a.password.salt, a.password.hash),
            None => String::new(),
        }
    }

    /// THE password check. Every sign-in goes through here. The credential wins when set.
    pub fn auth_ok(&self, input: &[u8]) -> bool {
        if !self.cfg.credential.is_empty() {
            return same(input, self.cfg.credential.as_bytes());
        }
        if input.is_empty() || input.len() > 1024 {
            return false;
        }
        let v = match &self.rt.read().unwrap().auth {
            Some(a) => a.password.clone(),
            None => return false,
        };
        check_verifier(&v, input)
    }

    fn charge(&self, ip: &str) -> Result<(), Fail> {
        self.limits.lock().unwrap().begin(ip, now(), true).map_err(Fail::Locked)
    }

    fn refund(&self, ip: &str) {
        self.limits.lock().unwrap().refund(ip);
    }

    fn forgive(&self, ip: &str) {
        self.limits.lock().unwrap().success(ip);
    }

    /// Whether the claim code hash file holds a usable hash (for a start-up warning).
    fn code_file_ok(&self) -> bool {
        let want = std::fs::read_to_string(&self.cfg.hash_file).unwrap_or_default();
        let want = want.split_whitespace().next().unwrap_or("");
        let want = want.strip_prefix("sha256:").unwrap_or(want);
        want.len() == 64 && want.bytes().all(|b| b.is_ascii_hexdigit())
    }

    /// The claim code is right if its hash matches the one the installer left on this server. A missing or broken file means nobody can claim.
    fn code_ok(&self, code: &str) -> bool {
        let want = std::fs::read_to_string(&self.cfg.hash_file).unwrap_or_default();
        let want = want.split_whitespace().next().unwrap_or("").to_ascii_lowercase();
        let want = want.strip_prefix("sha256:").unwrap_or(&want).to_string();
        let got = sha256_hex(normalize_code(code).as_bytes());
        // Always compare, even when the file is missing, so the work does not depend on it.
        let ok = want.len() == 64 && want.bytes().all(|b| b.is_ascii_hexdigit());
        let zero = "0".repeat(64);
        same(got.as_bytes(), if ok { want.as_bytes() } else { zero.as_bytes() }) && ok
    }

    /// Save a new password verifier and recovery code, close the app until the code is confirmed. Caller holds the write lock.
    fn install(&self, rt: &mut Rt, password: &str, reset: &str, now: u64) -> Result<Done, Fail> {
        let code = new_recovery_code();
        let auth = AuthFile { v: 1, password: make_verifier(password.as_bytes()), recovery: make_verifier(normalize_code(&code).as_bytes()), reset_at: if reset.is_empty() { 0 } else { now }, reset_by: reset.into() };
        let file = ClaimFile {
            v: 1,
            stage: "recovery".into(),
            claimed_at: if rt.file.claimed_at > 0 { rt.file.claimed_at } else { now },
            recovery_confirmed: false,
            confirmed_at: 0,
            recovery_checked_at: 0,
        };
        // claim.json first: if the second write fails the old password still works and the owner just tries again.
        write_json(&self.cfg.data_dir.join("claim.json"), &file).map_err(|e| { eprintln!("Claim: can't save claim.json: {e}"); Fail::Internal })?;
        write_json(&self.cfg.data_dir.join("auth.json"), &auth).map_err(|e| { eprintln!("Claim: can't save auth.json: {e}"); Fail::Internal })?;
        let secret = format!("{}:{}", auth.password.salt, auth.password.hash);
        rt.auth = Some(auth);
        rt.file = file;
        rt.stage = Stage::Recovery;
        Ok(Done { recovery_code: code, secret })
    }

    /// Step one: the claim code and a new password.
    pub fn try_claim(&self, ip: &str, code: &str, password: &str) -> Result<Done, Fail> {
        if !self.enabled || self.stage() != Stage::Unclaimed {
            return Err(Fail::NotNow);
        }
        self.charge(ip)?;
        // The code comes first. The password is not looked at until the code is right.
        if !self.code_ok(code) {
            return Err(Fail::Wrong);
        }
        let problems = password_problems(password);
        if !problems.is_empty() {
            self.refund(ip);
            return Err(Fail::Weak(problems));
        }
        let mut rt = self.rt.write().unwrap();
        if rt.stage != Stage::Unclaimed {
            self.refund(ip);
            return Err(Fail::NotNow); // someone else claimed it a moment ago
        }
        let done = self.install(&mut rt, password, "", now())?;
        self.forgive(ip);
        Ok(done)
    }

    /// "I saved it": the app opens.
    pub fn confirm_saved(&self) -> Result<(), Fail> {
        let mut rt = self.rt.write().unwrap();
        if !self.enabled || rt.stage != Stage::Recovery {
            return Err(Fail::NotNow);
        }
        let mut file = rt.file.clone();
        file.stage = "claimed".into();
        file.recovery_confirmed = true;
        file.confirmed_at = now();
        write_json(&self.cfg.data_dir.join("claim.json"), &file).map_err(|_| Fail::Internal)?;
        rt.file = file;
        rt.stage = Stage::Claimed;
        // Tell the front door (Caddy) this server is claimed, so it may serve the live-screen route. Best effort.
        let marker = std::env::var("CLAIMED_MARKER").unwrap_or_else(|_| "/var/lib/vectobots/state/claimed".into());
        let _ = std::fs::write(marker, b"claimed\n");
        Ok(())
    }

    /// While the code is unconfirmed (the page was closed before it was saved): make a fresh one. Signed-in only (the handler checks).
    pub fn new_code_unconfirmed(&self) -> Result<String, Fail> {
        let mut rt = self.rt.write().unwrap();
        if !self.enabled || rt.stage != Stage::Recovery {
            return Err(Fail::NotNow);
        }
        let code = new_recovery_code();
        let mut auth = rt.auth.clone().ok_or(Fail::NotNow)?;
        auth.recovery = make_verifier(normalize_code(&code).as_bytes());
        write_json(&self.cfg.data_dir.join("auth.json"), &auth).map_err(|_| Fail::Internal)?;
        rt.auth = Some(auth);
        Ok(code)
    }

    /// "Forgot password" with the recovery code.
    pub fn forgot(&self, ip: &str, recovery_code: &str, new_password: &str) -> Result<Done, Fail> {
        if !self.enabled || self.stage() != Stage::Claimed {
            return Err(Fail::NotNow);
        }
        self.charge(ip)?;
        let v = self.rt.read().unwrap().auth.as_ref().map(|a| a.recovery.clone());
        let Some(v) = v else { return Err(Fail::NotNow) };
        let norm = normalize_code(recovery_code);
        if norm.len() > 200 || !check_verifier(&v, norm.as_bytes()) {
            return Err(Fail::Wrong);
        }
        let problems = password_problems(new_password);
        if !problems.is_empty() {
            self.refund(ip);
            return Err(Fail::Weak(problems));
        }
        let mut rt = self.rt.write().unwrap();
        if rt.stage != Stage::Claimed {
            self.refund(ip);
            return Err(Fail::NotNow);
        }
        let done = self.install(&mut rt, new_password, "recovery", now())?;
        self.forgive(ip);
        Ok(done)
    }

    /// The console route: a one-time link made by `botd reset-link`.
    pub fn reset_by_link(&self, ip: &str, token: &str, new_password: &str) -> Result<Done, Fail> {
        if !self.enabled || self.stage() == Stage::Unclaimed {
            return Err(Fail::NotNow);
        }
        self.limits.lock().unwrap().begin(ip, now(), false).map_err(Fail::Locked)?;
        let path = self.cfg.data_dir.join("reset-link.json");
        let link: Option<LinkFile> = read_json(&path);
        let got = sha256_hex(token.trim().as_bytes());
        // Always compare, so a missing link and a wrong one cost the same.
        let (want, live) = match &link {
            Some(l) => (l.hash.clone(), l.expires > now()),
            None => ("0".repeat(64), false),
        };
        let hit = same(got.as_bytes(), want.as_bytes()) && link.is_some();
        if !hit || !live {
            if hit && !live {
                let _ = std::fs::remove_file(&path); // expired: gone for good
            }
            return Err(Fail::Wrong);
        }
        let problems = password_problems(new_password);
        if !problems.is_empty() {
            self.refund(ip);
            return Err(Fail::Weak(problems));
        }
        let mut rt = self.rt.write().unwrap();
        // Single use: the file goes away before anything else changes. If it was already taken, this is a loser of a race.
        if std::fs::remove_file(&path).is_err() {
            return Err(Fail::Wrong);
        }
        let done = self.install(&mut rt, new_password, "link", now())?;
        self.forgive(ip);
        Ok(done)
    }

    /// A signed-in owner asks for a new recovery code (the old one is lost). Needs the password again.
    pub fn new_code_signed_in(&self, ip: &str, password: &str) -> Result<String, Fail> {
        if !self.enabled || self.stage() != Stage::Claimed {
            return Err(Fail::NotNow);
        }
        self.charge(ip)?;
        if !self.auth_ok(password.as_bytes()) {
            return Err(Fail::Wrong);
        }
        let mut rt = self.rt.write().unwrap();
        let code = new_recovery_code();
        let mut auth = rt.auth.clone().ok_or(Fail::NotNow)?;
        auth.recovery = make_verifier(normalize_code(&code).as_bytes());
        let mut file = rt.file.clone();
        file.confirmed_at = now();
        file.recovery_checked_at = 0;
        write_json(&self.cfg.data_dir.join("claim.json"), &file).map_err(|_| Fail::Internal)?;
        write_json(&self.cfg.data_dir.join("auth.json"), &auth).map_err(|_| Fail::Internal)?;
        rt.auth = Some(auth);
        rt.file = file;
        drop(rt);
        self.forgive(ip);
        Ok(code)
    }

    /// The owner dismissed the "check your recovery code" reminder.
    pub fn mark_checked(&self) -> Result<(), Fail> {
        let mut rt = self.rt.write().unwrap();
        if !self.enabled || rt.stage != Stage::Claimed {
            return Err(Fail::NotNow);
        }
        let mut file = rt.file.clone();
        file.recovery_checked_at = now();
        write_json(&self.cfg.data_dir.join("claim.json"), &file).map_err(|_| Fail::Internal)?;
        rt.file = file;
        Ok(())
    }

    /// True once a week after the owner confirmed the code, until they dismiss the reminder.
    pub fn recovery_check_due(&self, now: u64) -> bool {
        let rt = self.rt.read().unwrap();
        self.enabled && rt.stage == Stage::Claimed && rt.file.recovery_confirmed && rt.file.recovery_checked_at == 0 && now >= rt.file.confirmed_at + RECHECK_SECS
    }

    /// When the password was last reset and how ("recovery" or "link"), if that was in the last 7 days. After that: never.
    pub fn reset_banner(&self, now: u64) -> Option<(u64, String)> {
        let rt = self.rt.read().unwrap();
        rt.auth.as_ref().filter(|a| a.reset_at > 0 && now < a.reset_at + BANNER_SECS).map(|a| (a.reset_at, if a.reset_by.is_empty() { "recovery".to_string() } else { a.reset_by.clone() }))
    }
}

fn valid_auth(a: &AuthFile) -> bool {
    a.v == 1 && a.password.alg == ALG && a.recovery.alg == ALG && unhex(&a.password.hash).is_some() && unhex(&a.recovery.hash).is_some()
}

fn tighten(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(m) = std::fs::metadata(p) {
        if m.permissions().mode() & 0o077 != 0 {
            let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600));
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The one global the rest of the server talks to

static GLOBAL: OnceLock<Claim> = OnceLock::new();

/// Tests that need a second kind of server (the one global is set once per process) hand this thread its own `Claim`.
#[cfg(test)]
thread_local! {
    static TEST_CLAIM: std::cell::Cell<Option<&'static Claim>> = const { std::cell::Cell::new(None) };
}

pub fn global() -> Option<&'static Claim> {
    #[cfg(test)]
    if let Some(c) = TEST_CLAIM.with(|c| c.get()) {
        return Some(c);
    }
    GLOBAL.get()
}

/// Tests: this thread gets a server whose password is the systemd-style credential `cred` (a login is set).
#[cfg(test)]
pub fn use_credential_for_test(data_dir: &Path, cred: &str) {
    let c: &'static Claim = Box::leak(Box::new(Claim::open(Cfg::from_env(data_dir, cred))));
    TEST_CLAIM.with(|t| t.set(Some(c)));
}

/// Called once at start-up, after the data folder exists.
pub fn init(data_dir: &Path, credential: &str) {
    let c = Claim::open(Cfg::from_env(data_dir, credential));
    if c.enabled() {
        println!(
            "Claim: {}.",
            match c.stage() {
                Stage::Unclaimed => "this server is not claimed yet (only the claim page answers)",
                Stage::Recovery => "the owner has a password but has not confirmed the recovery code yet",
                Stage::Claimed => "claimed",
            }
        );
    }
    if c.enabled() && c.stage() == Stage::Unclaimed && !c.code_file_ok() {
        eprintln!("Claim: no usable claim code hash at {} (CLAIM_HASH_FILE). Until the installer writes one, nobody can claim this server.", c.cfg.hash_file.display());
    }
    let _ = GLOBAL.set(c);
}

/// Before init: should a server with no credential password still be allowed to listen on a public address? Yes, when the claim
/// screen will guard it. (Same rule as `Cfg::enabled`, read straight from the environment.)
pub fn wanted(credential: &str) -> bool {
    let dir = PathBuf::from(std::env::var("DATA_DIR").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "data".into()));
    Cfg::from_env(&dir, credential).enabled()
}

pub fn password_set() -> bool {
    global().map(|c| c.password_set()).unwrap_or(false)
}

pub fn session_secret() -> String {
    global().map(|c| c.session_secret()).unwrap_or_default()
}

pub fn blocking() -> bool {
    global().is_some_and(|c| c.blocking())
}

/// THE password check (see `Claim::auth_ok`). Cheap for the credential password; slow and offloaded for a chosen one.
pub async fn auth_ok_async(input: Vec<u8>) -> bool {
    let Some(c) = global() else { return false };
    if !c.cfg.credential.is_empty() {
        return c.auth_ok(&input);
    }
    use std::sync::atomic::{AtomicUsize, Ordering};
    static WAITING: AtomicUsize = AtomicUsize::new(0);
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(SLOW_RUNNING);
    if WAITING.fetch_add(1, Ordering::SeqCst) >= SLOW_WAITING {
        WAITING.fetch_sub(1, Ordering::SeqCst);
        return false;
    }
    let ok = match SLOTS.acquire().await {
        Ok(_slot) => tokio::task::spawn_blocking(move || c.auth_ok(&input)).await.unwrap_or(false),
        Err(_) => false,
    };
    WAITING.fetch_sub(1, Ordering::SeqCst);
    ok
}

/// The flags the web app reads from `GET /api/settings` (signed-in user only; the caller checks).
pub fn add_flags(settings: &mut Map<String, Value>) {
    let Some(c) = global().filter(|c| c.enabled()) else { return };
    let t = now();
    settings.insert("recovery_check_due".into(), json!(c.recovery_check_due(t)));
    if let Some((at, _)) = c.reset_banner(t) {
        settings.insert("password_reset_at".into(), json!(at));
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// The gate: deny by default

/// What may be answered before the server is claimed (and, for the last block, while its recovery code is still unconfirmed).
/// Everything not named here gets 503. Exact paths only: no prefixes, no patterns.
pub fn allowed(stage: Stage, method: &Method, path: &str) -> bool {
    let read = *method == Method::GET || *method == Method::HEAD;
    let write = *method == Method::POST;
    let always = match path {
        "/healthz" | "/setup-status" | "/claim/status" => read,
        // The claim page, and the one write that does the claiming.
        "/claim" => read || write,
        // What the claim page itself draws.
        "/fonts/inter-latin-opsz-normal.woff2" | "/fonts/geist-mono-latin-wght-normal.woff2" | "/icons/favicon.svg" | "/icons/apple-touch-icon.png" => read,
        _ => false,
    };
    if always {
        return true;
    }
    if stage == Stage::Recovery {
        return match path {
            // Finish the recovery-code step, sign in again if the page was closed, or use a console link.
            "/claim/new-code" | "/claim/saved" | "/logout" | "/claim/reset" => write,
            "/login" => read || write,
            "/reset" => read,
            _ => false,
        };
    }
    false
}

/// The outermost layer. Put it last in the router chain so it wraps every route, the fallback, the public routes and the webhooks.
pub async fn gate(req: Request, next: Next) -> Response {
    let Some(c) = global() else { return next.run(req).await };
    if !c.enabled() {
        return next.run(req).await;
    }
    let stage = c.stage();
    if stage == Stage::Claimed {
        return next.run(req).await;
    }
    if allowed(stage, req.method(), req.uri().path()) {
        return next.run(req).await;
    }
    // Opening the address in a browser lands on the claim page. Nothing else is revealed.
    if req.uri().path() == "/" && (req.method() == Method::GET || req.method() == Method::HEAD) {
        return (StatusCode::SEE_OTHER, [(header::LOCATION, "/claim"), (header::CACHE_CONTROL, "no-store")]).into_response();
    }
    not_set_up()
}

/// The answer to everything that is not allowed yet.
pub fn not_set_up() -> Response {
    (StatusCode::SERVICE_UNAVAILABLE, [(header::CONTENT_TYPE, "text/plain; charset=utf-8"), (header::CACHE_CONTROL, "no-store")], "Not set up yet").into_response()
}

// ---------------------------------------------------------------------------------------------------------------------
// Routes

/// Public routes (they sit outside the sign-in, behind the gate). See the list at the top of this file for who may call each.
pub fn routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/claim", get(page).post(post_claim))
        .route("/forgot", get(page_forgot))
        .route("/reset", get(page_reset))
        .route("/claim/status", get(status))
        .route("/claim/notice", get(notice))
        .route("/claim/new-code", post(post_new_code))
        .route("/claim/saved", post(post_saved))
        .route("/claim/forgot", post(post_forgot))
        .route("/claim/reset", post(post_reset))
        .route("/setup-status", get(setup_status))
}

/// Routes under /api: behind the sign-in, user only (a Bot's token gets 403).
pub fn api_routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route("/account/recovery-checked", post(api_checked))
        .route("/account/recovery-code", post(api_new_code))
}

fn harden(h: &mut HeaderMap) {
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
}

fn reply(status: StatusCode, body: Value) -> Response {
    let mut r = (status, axum::Json(body)).into_response();
    harden(r.headers_mut());
    r
}

fn plain_404() -> Response {
    (StatusCode::NOT_FOUND, "Not found").into_response()
}

/// The server's own claim state, or None when this module is off (then every route here is a plain 404).
fn live() -> Option<&'static Claim> {
    global().filter(|c| c.enabled())
}

fn fail_reply(f: Fail) -> Response {
    match f {
        Fail::Locked(s) => {
            let mut r = reply(StatusCode::TOO_MANY_REQUESTS, json!({ "error": "locked", "retry_after": s }));
            if let Ok(v) = HeaderValue::from_str(&s.to_string()) {
                r.headers_mut().insert(header::RETRY_AFTER, v);
            }
            r
        }
        // Same words and status for a wrong code, a wrong recovery code and a wrong link.
        Fail::Wrong => reply(StatusCode::FORBIDDEN, json!({ "error": "wrong" })),
        Fail::Weak(rules) => reply(StatusCode::UNPROCESSABLE_ENTITY, json!({ "error": "weak", "rules": rules })),
        Fail::NotNow => reply(StatusCode::CONFLICT, json!({ "error": "not_now" })),
        Fail::Internal => reply(StatusCode::INTERNAL_SERVER_ERROR, json!({ "error": "internal" })),
    }
}

/// The client's real address. Behind our own reverse proxy (Caddy connects from this same machine) the proxy's X-Forwarded-For is
/// believed, and ONLY then: a connection from anywhere else cannot choose its own address. We take the LAST entry, the one our proxy
/// itself appended (Caddy replaces what a client sends, so there is normally just one; if a client's own entries are kept, they come first).
/// An IPv4 address in IPv6 clothes is that IPv4 address. None: unknown.
fn client_addr(headers: &HeaderMap, peer: Option<SocketAddr>) -> Option<IpAddr> {
    let mut ip = peer.map(|p| p.ip());
    if ip.is_some_and(|i| i.is_loopback()) {
        if let Some(last) = headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit(',').next()) {
            if let Ok(fwd) = last.trim().parse::<IpAddr>() {
                ip = Some(fwd);
            }
        }
    }
    match ip {
        Some(IpAddr::V6(v)) if v.to_ipv4_mapped().is_some() => v.to_ipv4_mapped().map(IpAddr::V4),
        other => other,
    }
}

/// The lockout bucket for an address. IPv6 counts by its first 64 bits.
fn bucket_of(ip: Option<IpAddr>) -> String {
    match ip {
        Some(IpAddr::V6(v)) => {
            let s = v.segments();
            format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
        }
        Some(v4) => v4.to_string(),
        None => "unknown".into(),
    }
}

fn client_ip(headers: &HeaderMap, peer: Option<SocketAddr>) -> String {
    bucket_of(client_addr(headers, peer))
}

// ---------------------------------------------------------------------------------------------------------------------
// Sign-in guards used by session.rs and main.rs. Everything here does nothing unless this server is in claim mode, so a server with a
// credential password (the owner's live one) behaves exactly as it did before this module existed.

/// Is this server in claim mode (the owner chose the password here)? False for a credential password, CLAIM=off and plain dev servers.
pub fn active() -> bool {
    global().is_some_and(|c| c.enabled)
}

/// One sign-in attempt in claim mode: whose address, and which lockout bucket it was charged to.
pub struct LoginTry {
    bucket: String,
    shown: String,
}

/// A failed web sign-in or Basic attempt. One line on stderr, `claim-login-failed ip=<client-ip>`, for fail2ban (journald, then a filter).
/// The client address is the connection's own, or the one our local proxy reports (see `client_addr`).
pub fn log_failed_login(t: &LoginTry) {
    eprintln!("claim-login-failed ip={}", t.shown);
}

/// Claim mode only. Look at who is calling, and charge one try to their address BEFORE the password is read. Err(seconds): locked, so the
/// password must not be checked at all (the caller still logs it with `log_failed_login`). Ok(None): not claim mode, nothing to do.
pub fn login_guard(headers: &HeaderMap, peer: Option<SocketAddr>) -> Result<Option<LoginTry>, (LoginTry, u64)> {
    let Some(c) = global().filter(|c| c.enabled) else { return Ok(None) };
    let addr = client_addr(headers, peer);
    let t = LoginTry { bucket: bucket_of(addr), shown: addr.map(|a| a.to_string()).unwrap_or_else(|| "unknown".into()) };
    // Per address only: the sign-in is never shut for the owner because somebody else is guessing.
    let r = c.limits.lock().unwrap().begin(&t.bucket, now(), false);
    match r {
        Ok(()) => Ok(Some(t)),
        Err(secs) => Err((t, secs)),
    }
}

/// The password was right: forget this address's failures.
pub fn login_ok(t: &LoginTry) {
    if let Some(c) = global() {
        c.limits.lock().unwrap().ip.remove(&t.bucket);
    }
}

/// A Basic attempt (Basic auth is off in claim mode, so no password is checked): logged for fail2ban, nothing else.
pub fn basic_refused(headers: &HeaderMap, peer: Option<SocketAddr>) {
    if active() {
        let addr = client_addr(headers, peer);
        eprintln!("claim-login-failed ip={}", addr.map(|a| a.to_string()).unwrap_or_else(|| "unknown".into()));
    }
}

/// Parsed JSON body (small, must say it is JSON, so a form on another site cannot post here) plus the caller's address bucket.
struct Posted {
    headers: HeaderMap,
    ip: String,
    body: Value,
}

async fn read_post(req: Request) -> Result<Posted, Response> {
    let peer = req.extensions().get::<ConnectInfo<SocketAddr>>().map(|c| c.0);
    let (parts, body) = req.into_parts();
    let json_type = parts.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).is_some_and(|v| v.to_ascii_lowercase().starts_with("application/json"));
    if !json_type {
        return Err(reply(StatusCode::UNSUPPORTED_MEDIA_TYPE, json!({ "error": "json" })));
    }
    let bytes = axum::body::to_bytes(body, MAX_BODY).await.map_err(|_| reply(StatusCode::PAYLOAD_TOO_LARGE, json!({ "error": "big" })))?;
    let body: Value = serde_json::from_slice(&bytes).map_err(|_| reply(StatusCode::BAD_REQUEST, json!({ "error": "json" })))?;
    let ip = client_ip(&parts.headers, peer);
    Ok(Posted { headers: parts.headers, ip, body })
}

/// A string field, cut short so a huge value cannot be used to burn time.
fn field(v: &Value, k: &str, max: usize) -> String {
    v[k].as_str().unwrap_or("").chars().take(max).collect()
}

/// A signed-in session made by this module (cookie), for the two first-run writes.
fn signed_in(c: &Claim, headers: &HeaderMap) -> bool {
    crate::session::valid(headers, &c.session_secret())
}

fn page_html() -> String {
    let text = match std::env::var("WEB_DIR").ok().filter(|d| !d.is_empty()) {
        Some(dir) => std::fs::read_to_string(PathBuf::from(dir).join("claim.html")).unwrap_or_default(),
        None => include_str!("../../web/claim.html").to_string(),
    };
    crate::product::fill(&text)
}

fn html(body: String) -> Response {
    let mut r = (StatusCode::OK, [(header::CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response();
    harden(r.headers_mut());
    r.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"),
    );
    r
}

fn go(to: &'static str) -> Response {
    (StatusCode::SEE_OTHER, [(header::LOCATION, to), (header::CACHE_CONTROL, "no-store")]).into_response()
}

/// GET /claim. Anyone. Before the claim: the claim screen. After: on to the sign-in page.
async fn page() -> Response {
    let Some(c) = live() else { return plain_404() };
    match c.stage() {
        Stage::Claimed => go("/login"),
        _ => html(page_html()),
    }
}

/// GET /forgot. Anyone. Only once claimed.
async fn page_forgot() -> Response {
    let Some(c) = live() else { return plain_404() };
    if c.stage() == Stage::Claimed { html(page_html()) } else { go("/claim") }
}

/// GET /reset. Anyone (the one-time link is in the part of the address after #, which the browser never sends).
async fn page_reset() -> Response {
    let Some(c) = live() else { return plain_404() };
    if c.stage() == Stage::Unclaimed { go("/claim") } else { html(page_html()) }
}

/// GET /claim/status. Anyone. Only the stage word, nothing else.
async fn status() -> Response {
    let Some(c) = live() else { return plain_404() };
    let s = match c.stage() {
        Stage::Unclaimed => "unclaimed",
        Stage::Recovery => "recovery",
        Stage::Claimed => "ready",
    };
    reply(StatusCode::OK, json!({ "stage": s }))
}

/// GET /claim/notice. Anyone (the sign-in page shows it): whether "Forgot password" exists, and when and how the password was last reset
/// if that was within 7 days (`reset_at` is null otherwise).
async fn notice() -> Response {
    let Some(c) = live() else { return plain_404() };
    // Before sign-in: only that it was reset and when. How it was reset is never sent here (it helps someone who should not be there).
    let at = match c.reset_banner(now()) {
        Some((at, _)) => json!(at),
        None => Value::Null,
    };
    reply(StatusCode::OK, json!({ "forgot": true, "reset_at": at }))
}

/// The sign-in page for this server. The "Forgot password / Use my recovery code" link, its words and the script that shows them (and the
/// reset notice) sit between `<!--claim-->...<!--/claim-->` and `/*claim*/...*/` markers in `web/login.html`. They stay only when claim mode is
/// on. On a server that signs in with the systemd credential password (or has `CLAIM=off`) they are cut out, so that page has no recovery link at all.
pub fn login_html(page: &str) -> String {
    login_html_for(page, active())
}

fn login_html_for(page: &str, on: bool) -> String {
    let mut out = page.to_string();
    for (open, close) in [("<!--claim-->", "<!--/claim-->"), ("/*claim*/", "/*/claim*/")] {
        while let Some(a) = out.find(open) {
            let Some(rel) = out[a..].find(close) else { break };
            let b = a + rel + close.len();
            let inner = out[a + open.len()..a + rel].to_string();
            if on {
                out.replace_range(a..b, &inner);
            } else {
                // Cut the whole line when the block is alone on it, so the page is byte for byte what it was before this feature.
                let ls = out[..a].rfind('\n').map_or(0, |i| i + 1);
                let lead_blank = out[ls..a].bytes().all(|c| c == b' ' || c == b'\t');
                let line_end = out[b..].find('\n').map(|i| b + i);
                let trail_blank = line_end.is_some_and(|e| out[b..e].bytes().all(|c| c == b' ' || c == b'\t'));
                match (lead_blank, trail_blank, line_end) {
                    (true, true, Some(e)) => out.replace_range(ls..e + 1, ""),
                    _ => out.replace_range(a..b, ""),
                }
            }
        }
    }
    out
}

/// Make the answer for a successful claim or reset: sign out everyone else, sign this browser in, show the new recovery code once.
fn done_reply(c: &Claim, headers: &HeaderMap, done: Done, sign_out_all: bool) -> Response {
    if sign_out_all {
        crate::session::end_all();
    }
    let cookie = crate::session::create(headers, &done.secret);
    let mut r = reply(StatusCode::OK, json!({ "ok": true, "recovery_code": done.recovery_code, "stage": if c.stage() == Stage::Claimed { "ready" } else { "recovery" } }));
    r.headers_mut().append(header::SET_COOKIE, cookie);
    r
}

/// POST /claim. Anyone, but only while unclaimed, only with the claim code. Body: {"code", "password"}.
async fn post_claim(req: Request) -> Response {
    let Some(c) = live() else { return plain_404() };
    let p = match read_post(req).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (code, pw) = (field(&p.body, "code", 200), field(&p.body, "password", MAX_PASSWORD + 1));
    let ip = p.ip.clone();
    match tokio::task::spawn_blocking(move || c.try_claim(&ip, &code, &pw)).await {
        Ok(Ok(done)) => done_reply(c, &p.headers, done, false),
        Ok(Err(f)) => fail_reply(f),
        Err(_) => fail_reply(Fail::Internal),
    }
}

/// POST /claim/forgot. Anyone, only once claimed, only with the recovery code. Body: {"code", "password"}.
async fn post_forgot(req: Request) -> Response {
    let Some(c) = live() else { return plain_404() };
    let p = match read_post(req).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (code, pw) = (field(&p.body, "code", 200), field(&p.body, "password", MAX_PASSWORD + 1));
    let ip = p.ip.clone();
    match tokio::task::spawn_blocking(move || c.forgot(&ip, &code, &pw)).await {
        Ok(Ok(done)) => done_reply(c, &p.headers, done, true),
        Ok(Err(f)) => fail_reply(f),
        Err(_) => fail_reply(Fail::Internal),
    }
}

/// POST /claim/reset. Anyone holding a live one-time console link. Body: {"token", "password"}.
async fn post_reset(req: Request) -> Response {
    let Some(c) = live() else { return plain_404() };
    let p = match read_post(req).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let (token, pw) = (field(&p.body, "token", 200), field(&p.body, "password", MAX_PASSWORD + 1));
    let ip = p.ip.clone();
    match tokio::task::spawn_blocking(move || c.reset_by_link(&ip, &token, &pw)).await {
        Ok(Ok(done)) => done_reply(c, &p.headers, done, true),
        Ok(Err(f)) => fail_reply(f),
        Err(_) => fail_reply(Fail::Internal),
    }
}

/// POST /claim/new-code. Signed in (cookie from the claim) and only while the recovery code is unconfirmed: a fresh code, shown once.
async fn post_new_code(req: Request) -> Response {
    let Some(c) = live() else { return plain_404() };
    let p = match read_post(req).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !signed_in(c, &p.headers) {
        return reply(StatusCode::UNAUTHORIZED, json!({ "error": "signin" }));
    }
    match tokio::task::spawn_blocking(move || c.new_code_unconfirmed()).await {
        Ok(Ok(code)) => reply(StatusCode::OK, json!({ "ok": true, "recovery_code": code })),
        Ok(Err(f)) => fail_reply(f),
        Err(_) => fail_reply(Fail::Internal),
    }
}

/// POST /claim/saved. Signed in, only while the recovery code is unconfirmed: "I saved it". The app opens.
async fn post_saved(req: Request) -> Response {
    let Some(c) = live() else { return plain_404() };
    let p = match read_post(req).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    if !signed_in(c, &p.headers) {
        return reply(StatusCode::UNAUTHORIZED, json!({ "error": "signin" }));
    }
    match c.confirm_saved() {
        Ok(()) => reply(StatusCode::OK, json!({ "ok": true })),
        Err(f) => fail_reply(f),
    }
}

/// POST /api/account/recovery-checked. Signed-in user only. The "check your recovery code" reminder is dismissed.
async fn api_checked(req: Request) -> Response {
    let Some(c) = live() else { return plain_404() };
    if req.extensions().get::<crate::Caller>() != Some(&crate::Caller::User) {
        return reply(StatusCode::FORBIDDEN, json!({ "error": "Only the user can do this" }));
    }
    match c.mark_checked() {
        Ok(()) => reply(StatusCode::OK, json!({ "ok": true })),
        Err(f) => fail_reply(f),
    }
}

/// POST /api/account/recovery-code. Signed-in user only, and the password once more. Body: {"password"}. A new recovery code, shown once.
async fn api_new_code(req: Request) -> Response {
    let Some(c) = live() else { return plain_404() };
    if req.extensions().get::<crate::Caller>() != Some(&crate::Caller::User) {
        return reply(StatusCode::FORBIDDEN, json!({ "error": "Only the user can do this" }));
    }
    let p = match read_post(req).await {
        Ok(p) => p,
        Err(r) => return r,
    };
    let pw = field(&p.body, "password", MAX_PASSWORD + 1);
    let ip = p.ip.clone();
    match tokio::task::spawn_blocking(move || c.new_code_signed_in(&ip, &pw)).await {
        Ok(Ok(code)) => reply(StatusCode::OK, json!({ "ok": true, "recovery_code": code })),
        Ok(Err(f)) => fail_reply(f),
        Err(_) => fail_reply(Fail::Internal),
    }
}

/// The word the installer last wrote, or "unknown". Only short lowercase words pass, so nothing like a code or a key can come through.
pub fn read_stage(file: &Path) -> String {
    use std::io::Read;
    let mut buf = Vec::new();
    let Ok(f) = std::fs::File::open(file) else { return "unknown".into() };
    if f.take(64).read_to_end(&mut buf).is_err() {
        return "unknown".into();
    }
    let word = String::from_utf8_lossy(&buf).lines().next().unwrap_or("").trim().to_string();
    let ok = !word.is_empty() && word.len() <= 24 && word.bytes().all(|b| b.is_ascii_lowercase() || b == b'-' || b == b'_') && word.bytes().any(|b| b.is_ascii_lowercase());
    if ok { word } else { "unknown".into() }
}

/// GET /setup-status. Anyone. {"stage": "<word the installer wrote>"}: never anything else.
async fn setup_status() -> Response {
    let Some(c) = live() else { return plain_404() };
    reply(StatusCode::OK, json!({ "stage": read_stage(&c.cfg.stage_file) }))
}

// ---------------------------------------------------------------------------------------------------------------------
// Console: `botd reset-link`

/// Make a one-time reset link token and save its hash. Returns the token (shown once, on the console).
pub fn make_reset_link(data_dir: &Path) -> Result<String, String> {
    let auth: Option<AuthFile> = read_json(&data_dir.join("auth.json"));
    if !auth.as_ref().is_some_and(valid_auth) {
        return Err("This server has no owner password of its own yet. Use the claim code on the claim page first.".into());
    }
    let token = hex(&crate::random_bytes(32));
    let link = LinkFile { hash: sha256_hex(token.as_bytes()), expires: now() + LINK_SECS };
    let path = data_dir.join("reset-link.json");
    // Made by root, read by the service user: the file is given to whoever owns the data folder, on the open temp file BEFORE the rename
    // (fchown). Never chown by path afterwards: a Bot that owns that folder could swap in a link to /etc/shadow in between.
    let owner = {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(data_dir).ok().map(|m| (m.uid(), m.gid()))
    };
    let body = serde_json::to_vec_pretty(&link).map_err(|e| e.to_string())?;
    write_private_for(&path, &body, owner).map_err(|e| format!("Can't write {}: {e} (run this as root or as the user that runs botd)", path.display()))?;
    Ok(token)
}

/// `botd reset-link [--data-dir DIR] [--url https://address]`. Returns Some(exit code) if the first argument was a console command.
pub fn cli() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("reset-link") {
        return None;
    }
    // A console command for a person. A Bot's run has these set, and a Bot's shell is not a terminal. (This is a guard against a mistake;
    // a Bot with a full shell as the same system user is stopped by the approval cards and by running botd as its own user, not by this.)
    if ["BOT_TOKEN", "BOT_ID", "BOT_API"].iter().any(|k| std::env::var_os(k).is_some()) {
        eprintln!("Run this yourself on the screen where you installed it, not from a Bot.");
        return Some(1);
    }
    {
        use std::io::IsTerminal;
        if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) && std::env::var_os("BOTD_RESET_LINK_NO_TTY").is_none() {
            eprintln!("Run this in a terminal on the server (the provider's web console, or ssh -t).");
            return Some(1);
        }
    }
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let dir = flag("--data-dir")
        .or_else(|| std::env::var("DATA_DIR").ok().filter(|v| !v.is_empty()))
        .or_else(|| ["/home/superbot/data", "/var/lib/vectobots/data"].iter().find(|p| Path::new(p).join("auth.json").exists()).map(|p| p.to_string()))
        .unwrap_or_else(|| "data".into());
    if !Path::new(&dir).join("auth.json").exists() {
        eprintln!("No password file in {dir}. Pass the data folder with --data-dir <folder>.");
        return Some(1);
    }
    match make_reset_link(Path::new(&dir)) {
        Ok(token) => {
            let base = flag("--url").or_else(|| std::env::var("PUBLIC_URL").ok().filter(|v| !v.is_empty())).unwrap_or_else(|| "https://<your-address>".into());
            println!("One-time reset link. It works once and stops working in 30 minutes:\n");
            println!("{}/reset#{token}\n", base.trim_end_matches('/'));
            println!("Open it in a browser and choose a new password. Your Bots, notes, files and keys are not touched.");
            Some(0)
        }
        Err(e) => {
            eprintln!("{e}");
            Some(1)
        }
    }
}

#[cfg(test)]
#[path = "claim_tests.rs"]
mod tests;
