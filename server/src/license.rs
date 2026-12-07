//! The license check and the Free / Pro mode (spec 2.11, ADR 0010).
//!
//! Everything here works from the data folder alone (`DATA_DIR/license/`), with the time passed in, so it is
//! pure to test. `features/membership.rs` wires it to the app (sleeping Bots, the routes, the daily question).
//!
//! Who is Pro, in this order:
//!  1. `VECTOBOTS_PLAN` (env) or `DATA_DIR/plan.json` `{"plan": ...}`: `free` (testing), `pro` (forced on), `owner`.
//!  2. The owner's own server: `owner` in install.json. Set once for a data folder that existed before this
//!     code did (Rob's server), so nobody is ever locked out of their own install.
//!  3. A signed pass of plan `final` (no expiry).
//!  4. A signed pass that matches this install and this key, not expired, clock not set back.
//!  5. Bonus Pro months earned by invites (only while the invite switch is on).
//!  6. The 14-day trial (30 days for a friend who came by an invite), no key needed.
//!  Otherwise Free: one Bot awake, nothing deleted.
//!
//! No heavier locks (ADR 0010 point 8). No usage data leaves the server: the daily question sends only the key,
//! the install id and the version.

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const DAY: i64 = 86_400_000;
pub const TRIAL_DAYS: i64 = 14;
pub const INVITE_TRIAL_DAYS: i64 = 30;
/// A pass is good for this long after the checkpoint issued it.
pub const PASS_DAYS: i64 = 14;
/// A clock more than this far behind the latest time the server has seen counts the pass as expired.
pub const CLOCK_SLACK: i64 = 48 * 3_600_000;
/// Invite rewards: at most this many Pro months a year, each 30 days.
pub const REWARD_MAX_PER_YEAR: usize = 3;
pub const REWARD_MONTH: i64 = 30 * DAY;
pub const DEFAULT_CHECKPOINT: &str = "https://updates.vectobots.com/v1/pass";

/// The public key the checkpoint's passes are checked against. Set at build time:
/// `VECTOBOTS_LICENSE_PUBKEY=<64 hex> cargo build --release`. Without it, no pass can verify (the trial and
/// the owner mode still work) and the Plan page says the key is not set up.
const PUBKEY_HEX: Option<&str> = option_env!("VECTOBOTS_LICENSE_PUBKEY");
#[cfg(test)]
pub const TEST_SEED: [u8; 32] = [7; 32];

static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> std::sync::MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

fn pubkey() -> Option<VerifyingKey> {
    #[cfg(test)]
    {
        return Some(SigningKey::from_bytes(&TEST_SEED).verifying_key());
    }
    #[allow(unreachable_code)]
    PUBKEY_HEX.and_then(unhex).and_then(|b| <[u8; 32]>::try_from(b).ok()).and_then(|b| VerifyingKey::from_bytes(&b).ok())
}

pub fn pubkey_set() -> bool {
    pubkey().is_some()
}

// ---- the files ----

fn folder(dir: &Path) -> PathBuf {
    dir.join("license")
}

/// Everything this server remembers about its own license. One small file, written whole and renamed into place.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Install {
    pub install_id: String,
    pub first_seen: i64,
    /// The latest time this server has seen (the clock guard).
    #[serde(default)]
    pub last_seen: i64,
    /// This is the owner's own server (never locked out).
    #[serde(default)]
    pub owner: bool,
    /// The trial is longer for a friend who came by an invite.
    #[serde(default)]
    pub trial_days: i64,
    /// The invite code this install came with (a friend's), if any.
    #[serde(default)]
    pub invited_by: Option<String>,
    /// Pro until this time, earned by invites.
    #[serde(default)]
    pub bonus_until: i64,
    /// When each reward month was granted (the yearly cap counts these).
    #[serde(default)]
    pub rewards: Vec<i64>,
    /// This owner's own invite code (made when the invite switch is on).
    #[serde(default)]
    pub invite_code: Option<String>,
    /// Founding spots left, as the checkpoint last said (shown only when the counter switch is on).
    #[serde(default)]
    pub founding_left: Option<u32>,
    /// The reward total the license server last reported (only the increase is granted).
    #[serde(default)]
    pub rewards_seen: u32,
    /// The newest pass time seen: an older pass cannot reset the clock guard.
    #[serde(default)]
    pub max_issued_at: i64,
    #[serde(default)]
    pub last_check_at: i64,
    #[serde(default)]
    pub last_check_ok: bool,
    #[serde(default)]
    pub last_error: Option<String>,
}

/// The install as saved (or a fresh unsaved one). Reads only; never writes.
pub fn install(dir: &Path) -> Install {
    read_install(dir).unwrap_or_else(|| new_install(crate::db::now(), false))
}

fn read_install(dir: &Path) -> Option<Install> {
    serde_json::from_slice(&std::fs::read(folder(dir).join("install.json")).ok()?).ok()
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    use std::io::Write;
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(&tmp)?.write_all(bytes)?;
    std::fs::rename(&tmp, path)
}

fn save_install(dir: &Path, i: &Install) {
    let _ = write_atomic(&folder(dir).join("install.json"), serde_json::to_vec_pretty(i).unwrap_or_default().as_slice());
}

/// Reads, changes and saves the install file under the lock.
pub fn update_install<R>(dir: &Path, now: i64, f: impl FnOnce(&mut Install) -> R) -> R {
    let _g = lock();
    // A missing or unreadable file is never turned into "not the owner": a data folder with a database is the owner's.
    let mut i = read_install(dir).unwrap_or_else(|| new_install(now, data_is_owner(dir)));
    let r = f(&mut i);
    save_install(dir, &i);
    r
}

fn new_install(now: i64, owner: bool) -> Install {
    Install { install_id: crate::random_bytes(12).iter().map(|b| format!("{b:02x}")).collect(), first_seen: now, last_seen: now, owner, trial_days: TRIAL_DAYS, ..Default::default() }
}

/// A data folder that merely holds a database is the owner's only in test builds. In a shipped build the owner is
/// decided by the age of the oldest Bot (`note_oldest_bot`), so deleting `license/install.json` buys nothing.
pub fn owner_from_data(had_data: bool, test_build: bool) -> bool {
    had_data && test_build
}

fn data_is_owner(dir: &Path) -> bool {
    owner_from_data(dir.join("app.sqlite").exists(), cfg!(debug_assertions))
}

/// Called once at start, BEFORE the database is opened. `had_data` says the data folder already held a
/// database: such a server is the owner's own and stays Pro forever. A new folder starts the 14-day trial.
pub fn ensure_install(dir: &Path, now: i64, had_data: bool) -> Install {
    let _g = lock();
    if let Some(i) = read_install(dir) {
        return i;
    }
    let i = new_install(now, owner_from_data(had_data, cfg!(debug_assertions)));
    save_install(dir, &i);
    i
}

/// Bots made before this date belong to a server that existed before the license code did: the owner's own.
pub const OWNER_CUTOFF: i64 = 1795392000000;

/// Called at every start, after the database opens. A server whose oldest Bot is older than the cutoff is the owner's,
/// even when its `license/` folder was lost or the program first started on an empty folder before the data was copied in.
pub fn note_oldest_bot(dir: &Path, now: i64, oldest_bot_ms: Option<i64>) {
    let Some(t) = oldest_bot_ms else { return };
    if t < OWNER_CUTOFF {
        update_install(dir, now, |i| i.owner = true);
    }
    // The oldest Bot is the install's real age: deleting install.json does not start a fresh trial.
    if read_install(dir).is_none_or(|i| t < i.first_seen) {
        update_install(dir, now, |i| i.first_seen = i.first_seen.min(t));
    }
}

// ---- switches (all off by default) ----

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Switches {
    /// The founding wave: the founding price is offered and the install needs a key (the installer's rule).
    #[serde(default)]
    pub founding: bool,
    /// Show "N of 50 founding spots left" (Rob turns this on after 50 members).
    #[serde(default)]
    pub founding_counter: bool,
    /// Invite links and rewards.
    #[serde(default)]
    pub invites: bool,
    /// Polar checkout links. None means "checkout opens soon" in the app.
    #[serde(default)]
    pub checkout: Checkout,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Checkout {
    pub monthly: Option<String>,
    pub yearly: Option<String>,
    pub founding: Option<String>,
}

/// The checkout links are compiled into the program at build time (`VECTOBOTS_CHECKOUT_MONTHLY`, `_YEARLY`, `_FOUNDING`),
/// never read from a file: a Bot runs as the same Unix user and could otherwise write a fake link and take a payment.
const LINK_MONTHLY: Option<&str> = option_env!("VECTOBOTS_CHECKOUT_MONTHLY");
const LINK_YEARLY: Option<&str> = option_env!("VECTOBOTS_CHECKOUT_YEARLY");
const LINK_FOUNDING: Option<&str> = option_env!("VECTOBOTS_CHECKOUT_FOUNDING");

/// A usable link: https, a Polar address, and not a placeholder.
pub fn clean_link(u: Option<&str>) -> Option<String> {
    let u = u?.trim();
    let url = reqwest::Url::parse(u).ok()?;
    let host = url.host_str()?;
    (url.scheme() == "https" && url.username().is_empty() && (host == "polar.sh" || host.ends_with(".polar.sh")) && !u.to_uppercase().contains("PLACEHOLDER")).then(|| u.to_string())
}

/// `DATA_DIR/license/switches.json` may only turn things ON or OFF (founding, founding_counter, invites), with
/// `VECTOBOTS_FOUNDING=on` and `VECTOBOTS_INVITES=on` over it. A `checkout` field in the file is ignored.
pub fn switches(dir: &Path) -> Switches {
    let mut s: Switches = std::fs::read(folder(dir).join("switches.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let on = |k: &str| std::env::var(k).is_ok_and(|v| matches!(v.trim().to_lowercase().as_str(), "on" | "1" | "true" | "yes"));
    s.founding |= on("VECTOBOTS_FOUNDING");
    s.invites |= on("VECTOBOTS_INVITES");
    s.checkout = Checkout { monthly: clean_link(LINK_MONTHLY), yearly: clean_link(LINK_YEARLY), founding: clean_link(LINK_FOUNDING) };
    s
}

// ---- keys and passes ----

pub fn key_hash(key: &str) -> String {
    hex(&Sha256::digest(key.trim().as_bytes()))
}

pub fn read_key(dir: &Path) -> Option<String> {
    std::fs::read_to_string(folder(dir).join("key")).ok().map(|k| k.trim().to_string()).filter(|k| !k.is_empty())
}

pub fn save_key(dir: &Path, key: &str) -> std::io::Result<()> {
    let _g = lock();
    write_atomic(&folder(dir).join("key"), key.trim().as_bytes())
}

pub fn remove_key(dir: &Path) {
    let _g = lock();
    let _ = std::fs::remove_file(folder(dir).join("key"));
    let _ = std::fs::remove_file(folder(dir).join("pass.json"));
}

/// A key is a short run of letters, digits and dashes (Polar keys look like `VECTO-XXXX-XXXX`).
pub fn valid_key_shape(k: &str) -> bool {
    let k = k.trim();
    (8..=128).contains(&k.len()) && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PassFile {
    pub payload: String,
    pub sig: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pass {
    pub key_hash: String,
    pub install_id: String,
    /// "monthly", "yearly", "founding" or "final".
    pub plan: String,
    pub issued_at: i64,
    /// 0 for a final pass.
    pub expires_at: i64,
}

/// Signs a pass (the checkpoint does this; tests and `botd license sign` use it).
pub fn sign_pass(sk: &SigningKey, p: &Pass) -> PassFile {
    let payload = B64.encode(serde_json::to_vec(p).unwrap());
    let sig = B64.encode(sk.sign(payload.as_bytes()).to_bytes());
    PassFile { payload, sig }
}

/// The pass if its signature is good. A forged or damaged pass is no pass.
pub fn verify_pass(f: &PassFile) -> Option<Pass> {
    let vk = pubkey()?;
    let sig = Signature::from_slice(&B64.decode(&f.sig).ok()?).ok()?;
    vk.verify(f.payload.as_bytes(), &sig).ok()?;
    serde_json::from_slice(&B64.decode(&f.payload).ok()?).ok()
}

pub fn read_pass(dir: &Path) -> Option<PassFile> {
    serde_json::from_slice(&std::fs::read(folder(dir).join("pass.json")).ok()?).ok()
}

/// Stores a pass the checkpoint sent, but only a good one for this install and key.
pub fn save_pass(dir: &Path, f: &PassFile) -> Result<Pass, &'static str> {
    let _g = lock();
    let p = verify_pass(f).ok_or("That pass did not check out.")?;
    let i = read_install(dir).ok_or("This server has no install id yet.")?;
    if p.install_id != i.install_id {
        return Err("That pass is for another server.");
    }
    if read_key(dir).map(|k| key_hash(&k)).as_deref() != Some(p.key_hash.as_str()) {
        return Err("That pass is for another key.");
    }
    let _ = write_atomic(&folder(dir).join("pass.json"), serde_json::to_vec(f).unwrap_or_default().as_slice());
    Ok(p)
}

// ---- the decision ----

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    Owner,
    Forced,
    Final,
    Member,
    Reward,
    Trial,
    /// Free because the trial is over and there is no pass.
    TrialEnded,
    /// Free because a pass ran out (or the clock was set back).
    PassEnded,
    /// Free by `VECTOBOTS_PLAN=free`.
    ForcedFree,
}

#[derive(Clone, Debug, Serialize)]
pub struct Status {
    pub pro: bool,
    pub why: Why,
    /// "owner", "final", "founding", "monthly", "yearly", "trial", "reward", "free".
    pub plan: String,
    pub trial_ends_at: Option<i64>,
    pub trial_days_left: Option<i64>,
    pub pass_expires_at: Option<i64>,
    pub clock_behind: bool,
}

fn word(s: &str) -> Option<&'static str> {
    match s.trim().to_lowercase().as_str() {
        "free" => Some("free"),
        "pro" => Some("pro"),
        "owner" => Some("owner"),
        _ => None,
    }
}

/// The environment always wins. A leftover `plan.json` saying `free` does not switch off the owner's own server.
fn forced(dir: &Path, install: Option<&Install>) -> Option<&'static str> {
    std::env::var("VECTOBOTS_PLAN").ok().as_deref().and_then(word).or_else(|| {
        let from_file = std::fs::read(dir.join("plan.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["plan"].as_str().and_then(word));
        match from_file {
            Some("free") if install.is_some_and(|i| i.owner) => None,
            // A file may only force Free in a shipped build; "pro" and "owner" from a file are for tests (a Bot could write one).
            Some("pro" | "owner") if !cfg!(debug_assertions) => None,
            f => f,
        }
    })
}

/// Tests only: this data folder is a plain (not the owner's) server forced to Free.
#[cfg(test)]
pub fn force_free_for_test(dir: &Path) {
    ensure_install(dir, crate::db::now(), false);
    std::fs::write(dir.join("plan.json"), br#"{"plan":"free"}"#).unwrap();
}

pub fn is_pro_dir(dir: &Path) -> bool {
    status(dir, crate::db::now()).pro
}

pub fn status(dir: &Path, now: i64) -> Status {
    // No install file next to a database: the owner's server that has not started on this code yet (or lost the file).
    let i = read_install(dir).or_else(|| data_is_owner(dir).then(|| new_install(now, true)));
    evaluate(dir, now, forced(dir, i.as_ref()), i, read_pass(dir), read_key(dir))
}

pub fn evaluate(_dir: &Path, now: i64, forced: Option<&str>, install: Option<Install>, pass: Option<PassFile>, key: Option<String>) -> Status {
    let st = |pro: bool, why: Why, plan: &str| Status { pro, why, plan: plan.into(), trial_ends_at: None, trial_days_left: None, pass_expires_at: None, clock_behind: false };
    match forced {
        Some("free") => return st(false, Why::ForcedFree, "free"),
        Some("pro") => return st(true, Why::Forced, "owner"),
        Some("owner") => return st(true, Why::Owner, "owner"),
        _ => {}
    }
    // No install file (not started yet, or a bare test folder): a trial that starts now.
    let i = install.unwrap_or_else(|| new_install(now, false));
    if i.owner {
        return st(true, Why::Owner, "owner");
    }
    let behind = now + CLOCK_SLACK < i.last_seen;
    let pass = pass.and_then(|f| verify_pass(&f)).filter(|p| p.install_id == i.install_id && key.as_deref().map(key_hash).as_deref() == Some(p.key_hash.as_str()));
    if let Some(p) = &pass
        && p.plan == "final"
    {
        return st(true, Why::Final, "final");
    }
    let mut out = st(false, Why::TrialEnded, "free");
    out.clock_behind = behind;
    let trial_days = if i.trial_days > 0 { i.trial_days } else { TRIAL_DAYS };
    let trial_end = i.first_seen + trial_days * DAY;
    out.trial_ends_at = Some(trial_end);
    if let Some(p) = &pass {
        out.pass_expires_at = Some(p.expires_at);
        if !behind && p.expires_at > now {
            out.pro = true;
            out.why = Why::Member;
            out.plan = p.plan.clone();
            return out;
        }
    }
    if !behind && i.bonus_until > now {
        out.pro = true;
        out.why = Why::Reward;
        out.plan = "reward".into();
        return out;
    }
    if !behind && now < trial_end {
        out.pro = true;
        out.why = Why::Trial;
        out.plan = "trial".into();
        out.trial_days_left = Some((trial_end - now + DAY - 1) / DAY);
        return out;
    }
    out.why = if pass.is_some() { Why::PassEnded } else if behind { Why::PassEnded } else { Why::TrialEnded };
    out
}

/// Moves the clock-guard mark forward (never back). Writes at most every five minutes.
pub fn touch(dir: &Path, now: i64) {
    let _g = lock();
    let Some(mut i) = read_install(dir) else { return };
    if now > i.last_seen + 300_000 {
        i.last_seen = now;
        save_install(dir, &i);
    }
}

// ---- invites (behind the switch) ----

/// One more Pro month for the inviter, if the yearly cap allows. True when it was granted.
pub fn grant_reward(i: &mut Install, now: i64) -> bool {
    i.rewards.retain(|t| now - t < 365 * DAY);
    if i.rewards.len() >= REWARD_MAX_PER_YEAR {
        return false;
    }
    i.rewards.push(now);
    i.bonus_until = i.bonus_until.max(now) + REWARD_MONTH;
    true
}

/// A friend's invite code shape (what this server makes): `V-` and eight letters or digits.
pub fn valid_invite_shape(c: &str) -> bool {
    c.len() == 10 && c.starts_with("V-") && c[2..].chars().all(|x| x.is_ascii_uppercase() || x.is_ascii_digit())
}

pub fn new_invite_code() -> String {
    const A: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    format!("V-{}", crate::random_bytes(8).iter().map(|b| A[*b as usize % A.len()] as char).collect::<String>())
}

// ---- the checkpoint ----

#[derive(Debug, Deserialize)]
pub struct Reply {
    pub status: String,
    #[serde(default)]
    pub pass: Option<PassFile>,
    #[serde(default)]
    pub founding_left: Option<u32>,
    /// Pro months this install's owner earned from invites (only applied while the invite switch is on).
    #[serde(default)]
    /// A running total of reward months this owner has earned (the license server is stateless, so it repeats it).
    pub reward_months: Option<u32>,
}

pub fn checkpoint_url() -> String {
    std::env::var("VECTOBOTS_CHECKPOINT").ok().filter(|u| checkpoint_ok(u)).unwrap_or_else(|| DEFAULT_CHECKPOINT.into())
}

/// https anywhere, or plain http only to this machine (a local test server). The host is parsed, not prefix-matched.
pub fn checkpoint_ok(u: &str) -> bool {
    reqwest::Url::parse(u).is_ok_and(|u| u.username().is_empty() && u.password().is_none() && (u.scheme() == "https" || (u.scheme() == "http" && u.host_str() == Some("127.0.0.1"))))
}

/// The daily question: only the key, the install id and the version are sent.
pub async fn ask_checkpoint(url: &str, key: &str, install_id: &str, invite: Option<&str>) -> Result<Reply, String> {
    let c = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e| e.to_string())?;
    let mut body = json!({ "key": key, "install_id": install_id, "version": env!("CARGO_PKG_VERSION") });
    if let Some(code) = invite {
        body["invite"] = json!(code);
    }
    let r = c.post(url).json(&body).send().await.map_err(|_| "Could not reach the license server.".to_string())?;
    if !r.status().is_success() {
        return Err(if r.status().is_server_error() { format!("Could not reach the license server (it answered {}).", r.status().as_u16()) } else { format!("The license server answered {}.", r.status().as_u16()) });
    }
    r.json::<Reply>().await.map_err(|_| "Could not reach the license server (its answer was not understood).".to_string())
}

/// Applies a reply to this install: stores a good pass, remembers the counter, applies reward months.
/// Returns a short plain line for the Plan page, or an error line.
pub fn apply_reply(dir: &Path, now: i64, r: Reply) -> Result<String, String> {
    let sw = switches(dir);
    let mut msg = Ok("Checked.".to_string());
    let mut fresh_pass: Option<Pass> = None;
    match r.status.as_str() {
        "paid" => match r.pass {
            Some(f) => match save_pass(dir, &f) {
                Err(e) => msg = Err(e.to_string()),
                Ok(p) => {
                    fresh_pass = Some(p);
                    msg = Ok("Your membership is active.".into());
                }
            },
            None => msg = Err("The license server said paid but sent no pass.".into()),
        },
        "unpaid" => msg = Err("That key is not an active membership.".into()),
        _ => msg = Err("The license server's answer was not understood.".into()),
    }
    let ok = msg.is_ok();
    update_install(dir, now, |i| {
        i.last_check_at = now;
        i.last_check_ok = ok;
        i.last_error = msg.as_ref().err().cloned();
        i.founding_left = r.founding_left;
        // A fresh, verified pass carries the license server's own signed time: it clears a clock guard that a
        // one-time clock jump left behind. A clock really set back still meets the guard on the next pass.
        if let Some(p) = &fresh_pass
            && p.issued_at > i.max_issued_at
        {
            i.last_seen = p.issued_at;
            i.max_issued_at = p.issued_at;
        }
        if sw.invites && ok {
            let total = r.reward_months.unwrap_or(0);
            for _ in i.rewards_seen..total.min(i.rewards_seen + REWARD_MAX_PER_YEAR as u32) {
                grant_reward(i, now);
            }
            i.rewards_seen = i.rewards_seen.max(total);
        }
    });
    msg
}

// ---- the one capability table (the website reads the same list) ----

/// (id, plain label, needs Pro). The same table drives the Pro badge, the upgrade sheet and every gate.
pub const FEATURES: &[(&str, &str, bool)] = &[
    ("one_bot", "One Bot that answers when you write to it", false),
    ("own_key", "One API key of your own", false),
    ("one_mail", "One email and one calendar, used when you ask", false),
    ("files", "Real office files, video made in code", false),
    ("by_hand", "Designs and Dashboards, refreshed by hand", false),
    ("memory", "Memory cards, recall and the Vault", false),
    ("export", "Export of everything", false),
    ("team", "The whole team awake", true),
    ("away", "Work while you are away", true),
    ("parallel", "Many jobs at once", true),
    ("huddles", "Huddles", true),
    ("sprints", "Sprints", true),
    ("keys", "Several keys and plan sign-in", true),
    ("more_mail", "More email accounts and calendars", true),
    ("watchers", "Bots that watch and act", true),
    ("screen", "Screen and browser", true),
    ("media", "Paid media services", true),
    ("review", "Versions and review", true),
    ("dreaming", "Nightly dreaming", true),
    ("board_refresh", "Scheduled Board refresh", true),
    ("custom_apps", "Your own apps by address", true),
];

pub fn needs_pro(id: &str) -> Option<bool> {
    FEATURES.iter().find(|f| f.0 == id).map(|f| f.2)
}

pub fn features_json() -> Value {
    json!(FEATURES.iter().map(|(id, label, pro)| json!({ "id": id, "label": label, "pro": pro })).collect::<Vec<_>>())
}

/// The refusal for a Pro feature on Free. 402 so the page can open the upgrade sheet.
pub fn refusal(id: &str) -> crate::ApiError {
    let label = FEATURES.iter().find(|f| f.0 == id).map(|f| f.1).unwrap_or("This");
    crate::ApiError(axum::http::StatusCode::PAYMENT_REQUIRED, format!("{label} is part of Pro."))
}

/// Ok on Pro; the 402 refusal on Free. An unknown id is a mistake in the code and fails the test that lists them.
pub fn require(dir: &Path, id: &str) -> Result<(), crate::ApiError> {
    debug_assert!(needs_pro(id).is_some(), "unknown feature id {id}");
    if needs_pro(id) != Some(true) || is_pro_dir(dir) { Ok(()) } else { Err(refusal(id)) }
}

#[cfg(test)]
#[path = "license_tests.rs"]
mod tests;
