//! Tests for claim.rs. Pure logic runs on its own `Claim` in a temp folder. The HTTP scenario at the bottom starts a small real
//! server (the claim routes behind the real gate) and talks to it over a socket, once, because the gate reads the one global.

use super::*;
use axum::routing::{any, get};

fn tmp() -> PathBuf {
    let d = std::env::temp_dir().join(format!("mb-claim-{}", crate::short_id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

const CODE: &str = "K7QM-2WXB-9HTC-4DFN";
const STRONG: &str = "marble kettle orbit violet 42";
const STRONG2: &str = "second harbor lantern quiet 77";

fn cfg(dir: &Path, credential: &str, mode: Option<&str>) -> Cfg {
    let hash = dir.join("claim.hash");
    if !hash.exists() {
        std::fs::write(&hash, format!("{}\n", sha256_hex(normalize_code(CODE).as_bytes()))).unwrap();
    }
    Cfg { data_dir: dir.to_path_buf(), credential: credential.into(), mode: mode.map(String::from), hash_file: hash, stage_file: dir.join("install-stage") }
}

fn fresh() -> (PathBuf, Claim) {
    let d = tmp();
    let c = Claim::open(cfg(&d, "", Some("on")));
    (d, c)
}

fn all_files(dir: &Path) -> std::collections::BTreeMap<String, String> {
    fn walk(base: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.insert(p.strip_prefix(base).unwrap().display().to_string(), sha256_hex(&std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Default::default();
    walk(dir, dir, &mut out);
    out
}

#[test]
fn pbkdf2_matches_the_published_test_vectors() {
    assert_eq!(hex(&pbkdf2(b"password", b"salt", 1)), "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b");
    assert_eq!(hex(&pbkdf2(b"password", b"salt", 2)), "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43");
    assert_eq!(hex(&pbkdf2(b"password", b"salt", 4096)), "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a");
}

#[test]
fn verifier_is_salted_and_checks() {
    let a = make_verifier(b"hello there friend");
    let b = make_verifier(b"hello there friend");
    assert_ne!(a.salt, b.salt, "every verifier has its own salt");
    assert_ne!(a.hash, b.hash);
    assert!(check_verifier(&a, b"hello there friend"));
    assert!(!check_verifier(&a, b"hello there friend!"));
    assert!(!check_verifier(&a, b""));
    let mut broken = a.clone();
    broken.hash = "zz".into();
    assert!(!check_verifier(&broken, b"hello there friend"));
    broken = a.clone();
    broken.alg = "md5".into();
    assert!(!check_verifier(&broken, b"hello there friend"));
}

#[test]
fn recovery_codes_are_readable_and_random() {
    let mut seen = std::collections::HashSet::new();
    for _ in 0..60 {
        let c = new_recovery_code();
        let groups: Vec<&str> = c.split('-').collect();
        assert_eq!(groups.len(), 6, "6 groups of 4 (24 characters): {c}");
        assert_eq!(normalize_code(&c).len(), 24);
        for g in &groups {
            assert_eq!(g.len(), 4);
            assert!(g.bytes().all(|b| ALPHABET.contains(&b)), "{c}");
        }
        for bad in ['0', 'O', '1', 'I', 'L', 'l', 'o'] {
            assert!(!c.contains(bad), "ambiguous letter {bad} in {c}");
        }
        assert!(seen.insert(c));
    }
}

#[test]
fn codes_are_read_the_same_whatever_was_typed() {
    assert_eq!(normalize_code(" k7qm-2wxb 9htc\t-4dfn\n"), "K7QM2WXB9HTC4DFN");
    assert_eq!(normalize_code("K7QM2WXB9HTC4DFN"), normalize_code("k7qm - 2wxb - 9htc - 4dfn"));
}

#[test]
fn password_rule() {
    let bad = |p: &str| !password_problems(p).is_empty();
    assert!(bad(""));
    assert!(bad("short1"));
    assert!(bad("        "));
    assert!(bad("password"));
    assert!(bad("Password123"));
    assert!(bad("password2024!"));
    assert!(bad("Qwertyuiop1"));
    assert!(bad("1234567890"));
    assert!(bad("aaaaaaaaaaaa"));
    assert!(bad("abcdefghijkl"));
    assert!(bad("VectoBots-2026"));
    assert!(bad("my-superbot-pass"));
    assert!(bad(&"x".repeat(200)));
    assert!(bad("passwordpassword"));
    assert!(password_problems("short").contains(&"short"));
    assert!(password_problems("password123").contains(&"common"));
    assert!(password_problems("aaaaaaaaaaaa").contains(&"simple"));
    assert!(!bad(STRONG));
    assert!(!bad("correct horse battery staple"));
    assert!(!bad("T7#kd9!Lm2@q"));
    assert!(!bad("tengo una contraseña larga"));
    // Exactly the minimum length, mixed.
    assert!(!bad("jx7-Qm2-pL9"));
    assert!(bad("jx7-Qm2-p"));
}

#[test]
fn lockout_backs_off_and_remembers() {
    let mut l = Limits::new();
    let t = 1_000_000;
    // Four tries are free.
    for i in 0..4 {
        assert!(l.begin("1.1.1.1", t + i, true).is_ok());
    }
    // The fifth is checked, then the address is shut for 30 seconds.
    assert!(l.begin("1.1.1.1", t + 4, true).is_ok());
    assert_eq!(l.begin("1.1.1.1", t + 5, true), Err(29));
    // Another address is unaffected.
    assert!(l.begin("2.2.2.2", t + 5, true).is_ok());
    // After the wait, the next failure doubles it.
    assert!(l.begin("1.1.1.1", t + 40, true).is_ok());
    assert_eq!(l.begin("1.1.1.1", t + 41, true), Err(59));
    // Backoff is capped.
    assert_eq!(lock_secs(100, 4, 30, 3600), 3600);
    assert_eq!(lock_secs(5, 4, 30, 3600), 30);
    assert_eq!(lock_secs(6, 4, 30, 3600), 60);
    assert_eq!(lock_secs(4, 4, 30, 3600), 0);
    assert!(l.global.fails >= 7);
    // A right answer clears everything.
    l.success("1.1.1.1");
    assert_eq!(l.global.fails, 0);
    assert!(l.begin("1.1.1.1", t + 50, true).is_ok());
}

#[test]
fn many_addresses_hit_the_global_lock() {
    let mut l = Limits::new();
    l.global_free = 15;
    let t = 5_000_000;
    let mut locked = 0;
    for i in 0..40u64 {
        // A different address each time, so no address bucket ever fills.
        if l.begin(&format!("10.0.{}.{}", i / 200, i % 200), t + i, true).is_err() {
            locked += 1;
        }
    }
    assert!(locked >= 20, "after the free tries the whole server slows down ({locked} refused)");
}

#[test]
fn refund_gives_the_try_back() {
    let mut l = Limits::new();
    let t = 100;
    for _ in 0..4 {
        l.begin("a", t, true).unwrap();
    }
    l.begin("a", t, true).unwrap(); // fifth: locks
    l.refund("a");
    assert!(l.begin("a", t + 1, true).is_ok(), "a refunded try does not count");
}

#[test]
fn credential_password_wins_and_nothing_changes_for_it() {
    let dir = tmp();
    // Even with CLAIM=on, a claim state and an auth.json lying around, the credential decides.
    std::fs::write(dir.join("auth.json"), b"{}").unwrap();
    let c = Claim::open(cfg(&dir, "rob-live-password", Some("on")));
    assert!(!c.enabled(), "a credential password turns the whole claim module off");
    assert!(!c.blocking());
    assert!(c.password_set());
    assert!(c.auth_ok(b"rob-live-password"));
    assert!(!c.auth_ok(b"anything-else"));
    assert!(!c.auth_ok(b""));
    assert_eq!(c.session_secret(), "rob-live-password", "sessions keep their tags, so nobody is signed out");
    assert_eq!(c.stage(), Stage::Claimed);
    assert!(matches!(c.try_claim("1.1.1.1", CODE, STRONG), Err(Fail::NotNow)));
    assert!(matches!(c.forgot("1.1.1.1", "x", STRONG), Err(Fail::NotNow)));
    assert!(!c.recovery_check_due(u64::MAX / 2));
    assert!(c.reset_banner(now()).is_none());
}

#[test]
fn when_it_is_on_and_off() {
    let dir = tmp();
    let mk = |cred: &str, mode: Option<&str>| Cfg { data_dir: dir.clone(), credential: cred.into(), mode: mode.map(String::from), hash_file: dir.join("none.hash"), stage_file: dir.join("s") };
    // A plain server with no password and no claim files (a dev machine, or an old install without a password): untouched.
    assert!(!mk("", None).enabled());
    assert!(!mk("", Some("off")).enabled());
    assert!(mk("", Some("on")).enabled());
    assert!(!mk("pw", Some("on")).enabled());
    assert!(!mk("pw", None).enabled());
    // A server the installer prepared (a claim code hash is on disk) turns it on by default.
    std::fs::write(dir.join("none.hash"), "x").unwrap();
    assert!(mk("", None).enabled());
    assert!(!mk("", Some("off")).enabled(), "CLAIM=off always wins");
    assert!(!mk("pw", None).enabled());
    // After the claim, the files keep it on at the next start without the env.
    std::fs::remove_file(dir.join("none.hash")).unwrap();
    assert!(!mk("", None).enabled());
    std::fs::write(dir.join("auth.json"), "{}").unwrap();
    assert!(mk("", None).enabled());
}

#[test]
fn off_means_an_old_open_server_stays_open() {
    let dir = tmp();
    let c = Claim::open(Cfg { data_dir: dir.clone(), credential: String::new(), mode: Some("off".into()), hash_file: dir.join("h"), stage_file: dir.join("s") });
    assert!(!c.enabled() && !c.blocking() && !c.password_set());
    assert!(!c.auth_ok(b"anything"));
    assert!(!dir.join("claim.json").exists() && !dir.join("auth.json").exists(), "off writes nothing");
}

#[test]
fn unclaimed_has_no_password_and_no_user() {
    let (_d, c) = fresh();
    assert_eq!(c.stage(), Stage::Unclaimed);
    assert!(c.blocking());
    assert!(!c.password_set());
    assert!(!c.auth_ok(STRONG.as_bytes()));
    assert!(!c.auth_ok(b""));
}

#[test]
fn claim_code_file_forms() {
    let (d, c) = fresh();
    let h = sha256_hex(normalize_code(CODE).as_bytes());
    assert!(c.code_ok(CODE));
    assert!(c.code_ok("k7qm 2wxb 9htc 4dfn"));
    assert!(!c.code_ok("K7QM-2WXB-9HTC-4DFM"));
    assert!(!c.code_ok(""));
    std::fs::write(d.join("claim.hash"), h.to_uppercase()).unwrap();
    assert!(c.code_ok(CODE), "upper-case hex and no newline are fine");
    std::fs::write(d.join("claim.hash"), format!("sha256:{h}\n")).unwrap();
    assert!(c.code_ok(CODE), "the installer writes sha256:<hex>");
    std::fs::write(d.join("claim.hash"), "short").unwrap();
    assert!(!c.code_ok(CODE), "a broken file means nobody can claim");
    std::fs::remove_file(d.join("claim.hash")).unwrap();
    assert!(!c.code_ok(CODE) && !c.code_ok(""), "a missing file too (and an empty code never matches)");
}

#[test]
fn full_claim_lifecycle() {
    let (d, c) = fresh();
    // Wrong code: one answer, no hint.
    assert_eq!(c.try_claim("9.9.9.9", "WRONG-CODE", STRONG).unwrap_err(), Fail::Wrong);
    assert_eq!(c.try_claim("9.9.9.9", "WRONG-CODE", "weak").unwrap_err(), Fail::Wrong, "a weak password with a wrong code is NOT told apart");
    // Right code, weak password: told why, and the try is given back.
    assert!(matches!(c.try_claim("9.9.9.9", CODE, "password123").unwrap_err(), Fail::Weak(_)));
    assert_eq!(c.stage(), Stage::Unclaimed);
    assert!(!d.join("auth.json").exists());
    // Right code, strong password.
    let done = c.try_claim("9.9.9.9", CODE, STRONG).unwrap();
    assert_eq!(c.stage(), Stage::Recovery);
    assert!(c.blocking(), "the app stays closed until the recovery code is confirmed");
    assert!(c.password_set() && c.auth_ok(STRONG.as_bytes()) && !c.auth_ok(b"nope") && !c.auth_ok(CODE.as_bytes()));
    assert_eq!(done.recovery_code.split('-').count(), 6);
    // Files: private, and no secret in plain.
    use std::os::unix::fs::PermissionsExt;
    for f in ["auth.json", "claim.json"] {
        assert_eq!(std::fs::metadata(d.join(f)).unwrap().permissions().mode() & 0o777, 0o600, "{f} is 0600");
    }
    let auth_text = std::fs::read_to_string(d.join("auth.json")).unwrap();
    assert!(!auth_text.contains(STRONG) && !auth_text.contains(&done.recovery_code) && !auth_text.contains(&normalize_code(&done.recovery_code)));
    assert!(auth_text.contains("pbkdf2-sha256") && auth_text.contains("salt"));
    // A second claim is refused, whatever the code.
    assert_eq!(c.try_claim("8.8.8.8", CODE, STRONG2).unwrap_err(), Fail::NotNow);
    // Restart before the recovery code is confirmed: still closed.
    let again = Claim::open(cfg(&d, "", Some("on")));
    assert_eq!(again.stage(), Stage::Recovery);
    assert!(again.auth_ok(STRONG.as_bytes()));
    // A fresh code while unconfirmed replaces the old one.
    let newer = again.new_code_unconfirmed().unwrap();
    assert_ne!(newer, done.recovery_code);
    // Confirm: the app opens, and it stays open after a restart.
    again.confirm_saved().unwrap();
    assert_eq!(again.stage(), Stage::Claimed);
    assert!(!again.blocking());
    assert_eq!(Claim::open(cfg(&d, "", Some("on"))).stage(), Stage::Claimed);
    assert_eq!(again.confirm_saved().unwrap_err(), Fail::NotNow);
    assert_eq!(again.new_code_unconfirmed().unwrap_err(), Fail::NotNow);
    // The reminder: not at first, due after a week, gone once dismissed.
    let t = now();
    assert!(!again.recovery_check_due(t + 6 * 86400));
    assert!(again.recovery_check_due(t + 8 * 86400));
    again.mark_checked().unwrap();
    assert!(!again.recovery_check_due(t + 90 * 86400));
    assert!(again.reset_banner(t).is_none());
}

#[test]
fn lockout_applies_to_the_claim_and_a_right_code_is_refused_while_locked() {
    let (_d, c) = fresh();
    for i in 0..5 {
        let r = c.try_claim("7.7.7.7", &format!("GUESS-{i}"), STRONG).unwrap_err();
        assert_eq!(r, Fail::Wrong, "try {i}");
    }
    assert!(matches!(c.try_claim("7.7.7.7", "GUESS-6", STRONG).unwrap_err(), Fail::Locked(_)));
    assert!(matches!(c.try_claim("7.7.7.7", CODE, STRONG).unwrap_err(), Fail::Locked(_)), "even the right code waits");
    assert_eq!(c.stage(), Stage::Unclaimed);
    // The owner on another connection is not locked out.
    assert!(c.try_claim("6.6.6.6", CODE, STRONG).is_ok());
}

#[test]
fn a_flood_of_parallel_guesses_is_stopped_before_it_is_checked() {
    let (_d, c) = fresh();
    let c = std::sync::Arc::new(c);
    let handles: Vec<_> = (0..64)
        .map(|i| {
            let c = c.clone();
            std::thread::spawn(move || c.try_claim("5.5.5.5", &format!("GUESS-{i}"), STRONG).unwrap_err())
        })
        .collect();
    let results: Vec<Fail> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let checked = results.iter().filter(|r| **r == Fail::Wrong).count();
    assert_eq!(checked, 5, "only five guesses from one address ever reach the code check, however many arrive at once");
    assert_eq!(results.iter().filter(|r| matches!(r, Fail::Locked(_))).count(), 59);
}

#[test]
fn forgot_password_with_the_recovery_code() {
    let (d, c) = fresh();
    let first = c.try_claim("1.1.1.1", CODE, STRONG).unwrap();
    c.confirm_saved().unwrap();
    let secret_before = c.session_secret();
    // Wrong code: refused, and the password is untouched.
    assert_eq!(c.forgot("2.2.2.2", "AAAA-BBBB", STRONG2).unwrap_err(), Fail::Wrong);
    assert!(c.auth_ok(STRONG.as_bytes()));
    // The claim code is not a recovery code.
    assert_eq!(c.forgot("2.2.2.2", CODE, STRONG2).unwrap_err(), Fail::Wrong);
    // Right code, weak new password: told why, nothing changed, the code still works.
    assert!(matches!(c.forgot("2.2.2.2", &first.recovery_code, "weakweak").unwrap_err(), Fail::Weak(_)));
    assert!(c.auth_ok(STRONG.as_bytes()));
    // Right code (typed loosely), strong password.
    let typed = first.recovery_code.to_lowercase().replace('-', " ");
    let second = c.forgot("2.2.2.2", &typed, STRONG2).unwrap();
    assert!(c.auth_ok(STRONG2.as_bytes()) && !c.auth_ok(STRONG.as_bytes()));
    assert_ne!(c.session_secret(), secret_before, "a new password ends every old session");
    assert_ne!(second.recovery_code, first.recovery_code);
    // The old recovery code is dead; the new one needs confirming first (the app is closed until then).
    assert_eq!(c.stage(), Stage::Recovery);
    assert_eq!(c.forgot("3.3.3.3", &first.recovery_code, "yet another long pass 9").unwrap_err(), Fail::NotNow, "not while the new code is unconfirmed");
    c.confirm_saved().unwrap();
    assert_eq!(c.forgot("3.3.3.3", &first.recovery_code, "yet another long pass 9").unwrap_err(), Fail::Wrong, "the old recovery code is dead");
    let third = c.forgot("3.3.3.3", &second.recovery_code, "yet another long pass 9").unwrap();
    assert_ne!(third.recovery_code, second.recovery_code);
    // The banner shows for 7 days after a reset, then never.
    let t = now();
    assert_eq!(c.reset_banner(t).map(|b| b.1), Some("recovery".to_string()), "reset with the recovery code");
    assert!(c.reset_banner(t + 25 * 3600).is_some(), "it was 24 hours before; now it stays");
    assert!(c.reset_banner(t + 6 * 24 * 3600).is_some());
    assert!(c.reset_banner(t + 8 * 24 * 3600).is_none());
    assert!(c.reset_banner(t + 365 * 24 * 3600).is_none(), "never again");
    // And survives a restart.
    assert!(Claim::open(cfg(&d, "", Some("on"))).reset_banner(t).is_some());
}

#[test]
fn recovery_code_attempts_are_locked_out_too() {
    let (_d, c) = fresh();
    c.try_claim("1.1.1.1", CODE, STRONG).unwrap();
    c.confirm_saved().unwrap();
    for i in 0..5 {
        assert_eq!(c.forgot("4.4.4.4", &format!("AAAA-{i}"), STRONG2).unwrap_err(), Fail::Wrong);
    }
    assert!(matches!(c.forgot("4.4.4.4", "AAAA-6", STRONG2).unwrap_err(), Fail::Locked(_)));
}

#[test]
fn console_reset_link_works_once_for_thirty_minutes() {
    let (d, c) = fresh();
    // No password yet: no link can be made.
    assert!(make_reset_link(&d).is_err());
    let first = c.try_claim("1.1.1.1", CODE, STRONG).unwrap();
    c.confirm_saved().unwrap();
    let token = make_reset_link(&d).unwrap();
    assert_eq!(token.len(), 64);
    let link = std::fs::read_to_string(d.join("reset-link.json")).unwrap();
    assert!(!link.contains(&token), "only the hash of the link is kept");
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(d.join("reset-link.json")).unwrap().permissions().mode() & 0o777, 0o600);
    // Wrong token, weak password: refused, the link stays valid.
    assert_eq!(c.reset_by_link("1.1.1.1", "nope", STRONG2).unwrap_err(), Fail::Wrong);
    assert!(matches!(c.reset_by_link("1.1.1.1", &token, "weak").unwrap_err(), Fail::Weak(_)));
    assert!(c.auth_ok(STRONG.as_bytes()));
    // Right token: works, and only once.
    let second = c.reset_by_link("1.1.1.1", &token, STRONG2).unwrap();
    assert!(c.auth_ok(STRONG2.as_bytes()) && !c.auth_ok(STRONG.as_bytes()));
    assert_ne!(second.recovery_code, first.recovery_code);
    assert!(!d.join("reset-link.json").exists());
    assert_eq!(c.reset_by_link("1.1.1.1", &token, "a different long pass 55").unwrap_err(), Fail::Wrong);
    assert_eq!(c.reset_banner(now()).map(|b| b.1), Some("link".to_string()), "reset with the console link says so");
    // An expired link is dead and removed.
    let token2 = make_reset_link(&d).unwrap();
    write_json(&d.join("reset-link.json"), &LinkFile { hash: sha256_hex(token2.as_bytes()), expires: now() - 1 }).unwrap();
    assert_eq!(c.reset_by_link("1.1.1.1", &token2, "a different long pass 55").unwrap_err(), Fail::Wrong);
    assert!(!d.join("reset-link.json").exists());
    // The link lasts 30 minutes.
    let token3 = make_reset_link(&d).unwrap();
    let l: LinkFile = read_json(&d.join("reset-link.json")).unwrap();
    assert!((l.expires - now()) as i64 <= 1800 && l.expires > now() + 1790, "30 minutes");
    // A link cannot be used before the claim.
    let (_d2, fresh_c) = fresh();
    assert_eq!(fresh_c.reset_by_link("1.1.1.1", &token3, STRONG2).unwrap_err(), Fail::NotNow);
}

#[test]
fn a_reset_touches_only_the_login_files() {
    let (d, c) = fresh();
    // Things a reset must never touch: a database, Bot memory, the Library, the Vault, AI keys, settings.
    for (name, body) in [
        ("app.sqlite", "SQLite format 3 pretend database"),
        ("memory/anchor/MEMORY.md", "the owner's notes"),
        ("library/plan.md", "a Library file"),
        ("vault/logins.json", "{\"bank\":\"secret\"}"),
        ("providers.json", "{\"anthropic\":\"sk-pretend\"}"),
        ("workspace/file.txt", "work"),
    ] {
        let p = d.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    }
    let first = c.try_claim("1.1.1.1", CODE, STRONG).unwrap();
    c.confirm_saved().unwrap();
    let before = all_files(&d);
    // Both reset routes.
    c.forgot("1.1.1.1", &first.recovery_code, STRONG2).unwrap();
    c.confirm_saved().unwrap();
    let token = make_reset_link(&d).unwrap();
    c.reset_by_link("1.1.1.1", &token, "third harbor lantern quiet 88").unwrap();
    let after = all_files(&d);
    let changed: Vec<&String> = after.keys().filter(|k| before.get(*k) != after.get(*k)).chain(before.keys().filter(|k| !after.contains_key(*k))).collect();
    let allowed = ["auth.json", "claim.json", "reset-link.json"];
    for f in &changed {
        assert!(allowed.contains(&f.as_str()), "a reset changed {f}");
    }
    assert!(changed.iter().any(|f| f.as_str() == "auth.json"));
    for name in ["app.sqlite", "memory/anchor/MEMORY.md", "library/plan.md", "vault/logins.json", "providers.json", "workspace/file.txt"] {
        assert_eq!(before.get(name), after.get(name), "{name} must be byte for byte the same");
    }
}

#[test]
fn signed_in_owner_can_make_a_new_recovery_code_with_the_password() {
    let (_d, c) = fresh();
    let first = c.try_claim("1.1.1.1", CODE, STRONG).unwrap();
    assert_eq!(c.new_code_signed_in("1.1.1.1", STRONG).unwrap_err(), Fail::NotNow, "not before the first code is confirmed");
    c.confirm_saved().unwrap();
    assert_eq!(c.new_code_signed_in("1.1.1.1", "wrong password here").unwrap_err(), Fail::Wrong);
    let second = c.new_code_signed_in("1.1.1.1", STRONG).unwrap();
    assert_ne!(second, first.recovery_code);
    assert_eq!(c.forgot("2.2.2.2", &first.recovery_code, STRONG2).unwrap_err(), Fail::Wrong, "the old code stopped working");
    assert!(c.forgot("2.2.2.2", &second, STRONG2).is_ok());
}

#[test]
fn state_files_decide_the_stage() {
    let d = tmp();
    // A damaged auth.json counts as unclaimed (the claim code can set it up again), never as open.
    std::fs::write(d.join("auth.json"), "not json").unwrap();
    let c = Claim::open(cfg(&d, "", Some("on")));
    assert_eq!(c.stage(), Stage::Unclaimed);
    assert!(!c.password_set());
    assert!(c.try_claim("1.1.1.1", CODE, STRONG).is_ok(), "and a claim replaces it");
    // auth.json with no claim.json: claimed (the owner has a password).
    c.confirm_saved().unwrap();
    std::fs::remove_file(d.join("claim.json")).unwrap();
    let c2 = Claim::open(cfg(&d, "", Some("on")));
    assert_eq!(c2.stage(), Stage::Claimed);
    assert!(c2.auth_ok(STRONG.as_bytes()));
    // A claim.json that says "claimed" with no auth.json is NOT claimed: auth.json decides.
    std::fs::remove_file(d.join("auth.json")).unwrap();
    std::fs::write(d.join("claim.json"), r#"{"v":1,"stage":"claimed","recovery_confirmed":true}"#).unwrap();
    assert_eq!(Claim::open(cfg(&d, "", Some("on"))).stage(), Stage::Unclaimed);
    // Loose permissions on auth.json are tightened at start.
    let (d3, c3) = fresh();
    c3.try_claim("1.1.1.1", CODE, STRONG).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(d3.join("auth.json"), std::fs::Permissions::from_mode(0o644)).unwrap();
    Claim::open(cfg(&d3, "", Some("on")));
    assert_eq!(std::fs::metadata(d3.join("auth.json")).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn install_stage_only_ever_shows_a_short_word() {
    let d = tmp();
    let f = d.join("install-stage");
    assert_eq!(read_stage(&f), "unknown", "no file");
    for (text, want) in [
        ("installing\n", "installing"),
        ("waiting-for-claim", "waiting-for-claim"),
        ("ready_to_claim\nextra line with a secret", "ready_to_claim"),
        ("", "unknown"),
        ("\n\n", "unknown"),
        // Anything that could carry a secret is refused, not cut.
        ("K7QM-2WXB-9HTC-4DFN", "unknown"),
        ("k7qm2wxb9htc4dfn", "unknown"),
        (&"a".repeat(25), "unknown"),
        (&"ab12".repeat(16), "unknown"),
        ("0123456789abcdef", "unknown"),
        ("Installing", "unknown"),
        ("installing now", "unknown"),
        ("sk-ant-api03-xxxx", "unknown"),
        ("token=abc", "unknown"),
        ("<script>", "unknown"),
        ("12345", "unknown"),
    ] {
        std::fs::write(&f, text).unwrap();
        assert_eq!(read_stage(&f), want, "for {text:?}");
    }
    // A file holding the claim hash or the claim code (the likeliest mix-up) shows nothing.
    std::fs::write(&f, sha256_hex(b"x")).unwrap();
    assert_eq!(read_stage(&f), "unknown");
    std::fs::write(&f, CODE).unwrap();
    assert_eq!(read_stage(&f), "unknown");
    // A huge file is read only at its start.
    std::fs::write(&f, "installing".repeat(100_000)).unwrap();
    assert_eq!(read_stage(&f), "unknown");
}

#[test]
fn the_gate_allow_list_is_exact() {
    use axum::http::Method as M;
    let un = Stage::Unclaimed;
    let rec = Stage::Recovery;
    // What an unclaimed server answers.
    for (m, p) in [
        (M::GET, "/claim"), (M::HEAD, "/claim"), (M::POST, "/claim"), (M::GET, "/claim/status"), (M::GET, "/healthz"), (M::GET, "/setup-status"),
        (M::GET, "/fonts/inter-latin-opsz-normal.woff2"), (M::GET, "/icons/favicon.svg"),
    ] {
        assert!(allowed(un, &m, p), "{m} {p} should be allowed before the claim");
    }
    // Everything else is refused, for every method, including anything that looks close.
    let paths = [
        "/", "/index.html", "/app.js", "/login", "/logout", "/api/state", "/api/events", "/api/bots", "/api/settings", "/api/claim", "/api/account/recovery-code",
        "/claim/", "/claim/new-code", "/claim/saved", "/claim/forgot", "/claim/reset", "/claim/notice", "//claim", "/CLAIM", "/claim%2Fstatus", "/claim/status/", "/claim/status/x",
        "/claim.html", "/forgot", "/reset", "/healthz/", "/healthz/x", "/setup-status/", "/oauth/callback", "/hooks/abc", "/hooks/abc/github", "/kit/x", "/llm/b/v1/messages",
        "/mcp/b/p", "/screen/6900/", "/files/abc", "/api/files/abc", "/api/artifacts/1", "/api/bots/x/messages", "/manifest.webmanifest", "/sw.js", "/icons/icon-192.png",
        "/fonts/other.woff2", "/fonts/", "/icons/", "/claim/../api/state", "/.", "", "*",
    ];
    for p in paths {
        for m in [M::GET, M::POST, M::PUT, M::PATCH, M::DELETE, M::HEAD, M::OPTIONS] {
            let want_un = matches!((m.as_str(), p), ("GET" | "HEAD" | "POST", "/claim"));
            // None of these are on the list (the ones that are, are checked above).
            assert_eq!(allowed(un, &m, p), want_un, "{m} {p} before the claim");
        }
    }
    // POST on the read-only ones is refused.
    for p in ["/claim/status", "/healthz", "/setup-status", "/icons/favicon.svg"] {
        assert!(!allowed(un, &M::POST, p));
    }
    // CONNECT, TRACE and odd methods.
    assert!(!allowed(un, &M::TRACE, "/claim"));
    assert!(!allowed(un, &Method::from_bytes(b"BREW").unwrap(), "/claim"));
    // The recovery step adds exactly these, and nothing else.
    for (m, p) in [(M::POST, "/claim/new-code"), (M::POST, "/claim/saved"), (M::POST, "/logout"), (M::POST, "/claim/reset"), (M::GET, "/login"), (M::POST, "/login"), (M::GET, "/reset")] {
        assert!(allowed(rec, &m, p), "{m} {p} in the recovery step");
        assert!(!allowed(un, &m, p), "{m} {p} before the claim");
    }
    for p in ["/", "/api/state", "/hooks/x", "/claim/forgot", "/forgot", "/api/account/recovery-code", "/api/settings"] {
        for m in [M::GET, M::POST, M::PUT, M::DELETE] {
            assert!(!allowed(rec, &m, p), "{m} {p} must stay closed in the recovery step");
        }
    }
}

#[test]
fn client_address_buckets() {
    let mut h = HeaderMap::new();
    let peer = |s: &str| Some(s.parse::<SocketAddr>().unwrap());
    // Direct connection: the socket's address; a forged header is ignored.
    h.insert("x-forwarded-for", HeaderValue::from_static("1.2.3.4"));
    assert_eq!(client_ip(&h, peer("203.0.113.9:5555")), "203.0.113.9");
    // Behind our own proxy on the same machine: the last (proxy-added) entry.
    assert_eq!(client_ip(&h, peer("127.0.0.1:5555")), "1.2.3.4");
    h.insert("x-forwarded-for", HeaderValue::from_static("6.6.6.6, 198.51.100.7"));
    assert_eq!(client_ip(&h, peer("127.0.0.1:5555")), "198.51.100.7", "what the client sent first cannot pick its bucket");
    h.insert("x-forwarded-for", HeaderValue::from_static("garbage"));
    assert_eq!(client_ip(&h, peer("127.0.0.1:5555")), "127.0.0.1");
    // An IPv4 address that arrives in IPv6 clothes is still that IPv4 address (not one shared bucket).
    assert_eq!(client_ip(&HeaderMap::new(), peer("[::ffff:203.0.113.9]:1")), "203.0.113.9");
    // IPv6 counts by its first 64 bits.
    assert_eq!(client_ip(&HeaderMap::new(), peer("[2001:db8:1:2:aaaa:bbbb:cccc:dddd]:1")), client_ip(&HeaderMap::new(), peer("[2001:db8:1:2::9]:1")));
    assert_eq!(client_ip(&HeaderMap::new(), None), "unknown");
    // The address that goes in the fail2ban line is the real one, not the /64 bucket.
    assert_eq!(client_addr(&HeaderMap::new(), peer("[2001:db8:1:2:aaaa:bbbb:cccc:dddd]:1")).unwrap().to_string(), "2001:db8:1:2:aaaa:bbbb:cccc:dddd");
    let mut h = HeaderMap::new();
    h.insert("x-forwarded-for", "203.0.113.50".parse().unwrap());
    assert_eq!(client_addr(&h, peer("198.51.100.1:1")).unwrap().to_string(), "198.51.100.1", "only our own local proxy is believed");
    assert_eq!(client_addr(&h, peer("127.0.0.1:1")).unwrap().to_string(), "203.0.113.50");
}

#[test]
fn guessers_on_other_addresses_cannot_lock_the_owner_out() {
    let (d, c) = fresh();
    c.try_claim("1.1.1.1", CODE, STRONG).unwrap();
    c.confirm_saved().unwrap();
    // Many addresses guess recovery codes. Each is locked on its own; the server as a whole is not.
    for i in 0..60 {
        let _ = c.forgot(&format!("10.1.0.{i}"), "AAAA-BBBB", STRONG2);
    }
    assert_eq!(c.forgot("10.9.9.9", "AAAA-BBBB", STRONG2).unwrap_err(), Fail::Wrong, "a new address is still answered, not locked");
    // And the console link works too.
    let token = make_reset_link(&d).unwrap();
    assert!(c.reset_by_link("10.9.9.11", &token, STRONG2).is_ok());
}

#[test]
fn the_server_wide_ceiling_is_very_high_and_still_exists() {
    assert!(GLOBAL_FREE >= 1000 && GLOBAL_CAP <= 300, "a flood from thousands of addresses is slowed, a few guessers do nothing to the owner");
    let mut l = Limits::new();
    l.global_free = 3;
    let t = 9_000_000;
    for i in 0..3 {
        assert!(l.begin(&format!("20.0.0.{i}"), t, true).is_ok());
    }
    assert!(l.begin("20.0.0.9", t, true).is_ok(), "the fourth is checked, then the whole server waits");
    assert!(l.begin("20.0.0.10", t + 1, true).is_err());
    // The console link and the sign-in are not counted in it at all.
    assert!(l.begin("20.0.0.11", t + 1, false).is_ok());
    // It forgets after an idle hour.
    assert!(l.begin("20.0.0.12", t + 4000, true).is_ok());
}

#[test]
fn reset_link_is_given_to_the_data_folder_owner_without_following_links() {
    let d = tmp();
    let c = Claim::open(cfg(&d, "", Some("on")));
    c.try_claim("1.1.1.1", CODE, STRONG).unwrap();
    c.confirm_saved().unwrap();
    // A Bot that owns the folder plants a link where the reset file will go, pointing at something precious.
    let victim = d.join("victim.txt");
    std::fs::write(&victim, "keep me").unwrap();
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::os::unix::fs::symlink(&victim, d.join("reset-link.json")).unwrap();
    let before = std::fs::metadata(&victim).unwrap();
    let token = make_reset_link(&d).unwrap();
    let after = std::fs::metadata(&victim).unwrap();
    assert_eq!((before.uid(), before.mode(), std::fs::read_to_string(&victim).unwrap()), (after.uid(), after.mode(), "keep me".to_string()), "the link target was not touched");
    let made = std::fs::symlink_metadata(d.join("reset-link.json")).unwrap();
    assert!(made.is_file() && !made.file_type().is_symlink(), "the link was replaced by a real file");
    assert_eq!(made.mode() & 0o777, 0o600);
    assert!(!std::fs::read_to_string(d.join("reset-link.json")).unwrap().contains(&token), "only the hash is stored");
    assert!(std::fs::read_dir(&d).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")), "no temp file is left");
    // As root, the file goes to the folder's owner (set on the open file before the rename).
    if std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(1) == 0 {
        let d2 = tmp();
        let c2 = Claim::open(cfg(&d2, "", Some("on")));
        c2.try_claim("1.1.1.1", CODE, STRONG).unwrap();
        std::os::unix::fs::chown(&d2, Some(54321), Some(54321)).unwrap();
        make_reset_link(&d2).unwrap();
        let m = std::fs::metadata(d2.join("reset-link.json")).unwrap();
        assert_eq!((m.uid(), m.gid(), m.mode() & 0o777), (54321, 54321, 0o600));
        // And a planted link to a root-owned file is still left alone.
        let v2 = tmp().join("shadow");
        std::fs::write(&v2, "root:x").unwrap();
        std::fs::remove_file(d2.join("reset-link.json")).unwrap();
        std::os::unix::fs::symlink(&v2, d2.join("reset-link.json")).unwrap();
        make_reset_link(&d2).unwrap();
        assert_eq!(std::fs::metadata(&v2).unwrap().uid(), 0, "root's file did not change hands");
    }
}

#[test]
fn flags_for_the_settings_json() {
    // Not initialised or off: nothing is added.
    let mut m = Map::new();
    add_flags(&mut m);
    assert!(m.is_empty());
    // After a reset the app gets the time as one number (not a list).
    let (_d, c) = fresh();
    let first = c.try_claim("9.9.9.9", CODE, STRONG).unwrap();
    c.confirm_saved().unwrap();
    c.forgot("9.9.9.9", &first.recovery_code, STRONG2).unwrap();
    let c: &'static Claim = Box::leak(Box::new(c));
    TEST_CLAIM.with(|t| t.set(Some(c)));
    add_flags(&mut m);
    assert!(m["password_reset_at"].as_u64().unwrap() > 0, "{:?}", m.get("password_reset_at"));
}

// ---------------------------------------------------------------------------------------------------------------------
// One real server, one socket, the whole story. The global is set exactly once, here.

async fn serve_for_test(dir: &Path) -> String {
    // A stand-in for the real app: a secret page, an API, a webhook, a file, and the "sign-in" that marks Bots by header.
    async fn mark(mut req: Request, next: Next) -> Response {
        let c = if req.headers().get("x-test-caller").is_some_and(|v| v == "bot") { crate::Caller::Bot } else { crate::Caller::User };
        req.extensions_mut().insert(c);
        next.run(req).await
    }
    let api = Router::new().route("/state", get(|| async { "SECRET STATE" })).merge(api_routes());
    let app = Router::new()
        .nest("/api", api.layer(axum::middleware::from_fn(mark)))
        .route("/healthz", get(|| async { "ok" }))
        .route("/login", get(|| async { "login page" }).post(crate::session::login))
        .route("/logout", any(|| async { "bye" }))
        .route("/hooks/{id}", any(|| async { "hook ran" }))
        .route("/files/{id}", any(|| async { "SECRET FILE" }))
        .route("/fonts/inter-latin-opsz-normal.woff2", get(|| async { "font" }))
        .merge(routes())
        .fallback(any(|| async { "SECRET APP" }))
        .layer(axum::middleware::from_fn(gate));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap() });
    let _ = dir;
    format!("http://{addr}")
}

struct Http {
    base: String,
    c: reqwest::Client,
}

struct Reply {
    status: u16,
    body: String,
    cookie: Option<String>,
    location: Option<String>,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
}

impl Http {
    async fn go(&self, method: &str, path: &str, ip: &str, headers: &[(&str, &str)], body: Option<Value>) -> Reply {
        let mut r = self.c.request(method.parse().unwrap(), format!("{}{path}", self.base)).header("x-forwarded-for", ip);
        for (k, v) in headers {
            r = r.header(*k, *v);
        }
        if let Some(b) = body {
            r = r.header("content-type", "application/json").body(b.to_string());
        }
        let resp = r.send().await.unwrap();
        let status = resp.status().as_u16();
        let cookie = resp.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find(|v| v.starts_with("mb_session=") && !v.contains("Max-Age=0")).map(|v| v.split(';').next().unwrap().to_string());
        let location = resp.headers().get("location").and_then(|v| v.to_str().ok()).map(String::from);
        Reply { status, body: resp.text().await.unwrap_or_default(), cookie, location }
    }
}

const BOT: (&str, &str) = ("authorization", "Bearer dev-bot-token-0123456789");
const AS_BOT: (&str, &str) = ("x-test-caller", "bot");

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_whole_story_over_a_socket() {
    let d = tmp();
    crate::session::init(&d);
    std::fs::write(d.join("install-stage"), "waiting-for-claim\n").unwrap();
    let c = Claim::open(cfg(&d, "", Some("on")));
    assert!(GLOBAL.set(c).is_ok(), "only this test sets the global");
    let base = serve_for_test(&d).await;
    let h = Http { base, c: reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy().build().unwrap() };

    // 1. Unclaimed: every route but the claim page, health and the install stage says "Not set up yet". A Bot's token changes nothing.
    let closed = [
        ("GET", "/api/state"), ("POST", "/api/state"), ("GET", "/api/events"), ("GET", "/api/settings"), ("GET", "/api/account/recovery-code"),
        ("POST", "/api/account/recovery-code"), ("POST", "/api/account/recovery-checked"), ("POST", "/hooks/abc"), ("GET", "/hooks/abc"), ("GET", "/files/abc"),
        ("GET", "/app.js"), ("GET", "/index.html"), ("GET", "/login"), ("POST", "/login"), ("POST", "/logout"), ("GET", "/forgot"), ("GET", "/reset"),
        ("POST", "/claim/forgot"), ("POST", "/claim/reset"), ("POST", "/claim/saved"), ("POST", "/claim/new-code"), ("GET", "/claim/notice"), ("PUT", "/claim"),
        ("DELETE", "/claim"), ("GET", "//claim"), ("GET", "/claim/"), ("GET", "/oauth/callback"), ("GET", "/kit/x"), ("GET", "/fonts/other.woff2"),
    ];
    for (m, p) in closed {
        for hdrs in [vec![], vec![BOT], vec![BOT, AS_BOT], vec![("authorization", "Basic eDpkZXY=")], vec![("cookie", "mb_session=00")]] {
            let body = if m == "POST" || m == "PUT" { Some(json!({})) } else { None };
            let r = h.go(m, p, "9.9.9.1", &hdrs, body).await;
            assert_eq!(r.status, 503, "{m} {p} {hdrs:?} must be closed before the claim, got {} {}", r.status, r.body);
            assert_eq!(r.body, "Not set up yet", "{m} {p}");
        }
    }
    let r = h.go("GET", "/", "9.9.9.1", &[BOT], None).await;
    assert_eq!((r.status, r.location.as_deref()), (303, Some("/claim")), "the bare address leads to the claim page");
    // What is open: health, the install stage, the page, the stage word.
    assert_eq!(h.go("GET", "/healthz", "9.9.9.1", &[], None).await.body, "ok");
    let r = h.go("GET", "/setup-status", "9.9.9.1", &[BOT], None).await;
    assert_eq!((r.status, r.json()), (200, json!({ "stage": "waiting-for-claim" })));
    std::fs::write(d.join("install-stage"), CODE).unwrap();
    assert_eq!(h.go("GET", "/setup-status", "9.9.9.1", &[], None).await.json(), json!({ "stage": "unknown" }), "a secret in that file does not come out");
    std::fs::remove_file(d.join("install-stage")).unwrap();
    assert_eq!(h.go("GET", "/setup-status", "9.9.9.1", &[], None).await.json(), json!({ "stage": "unknown" }));
    let r = h.go("GET", "/claim", "9.9.9.1", &[], None).await;
    assert_eq!(r.status, 200);
    assert!(r.body.contains("claim-code"), "the claim page");
    assert!(!r.body.contains("{{product}}"), "the name is filled in");
    assert_eq!(h.go("GET", "/claim/status", "9.9.9.1", &[BOT], None).await.json(), json!({ "stage": "unclaimed" }));
    assert_eq!(h.go("GET", "/fonts/inter-latin-opsz-normal.woff2", "9.9.9.1", &[], None).await.body, "font");

    // 2. Rules for the body.
    let r = h.c.post(format!("{}/claim", h.base)).body("code=x").send().await.unwrap();
    assert_eq!(r.status().as_u16(), 415, "a plain form post from another site is refused");
    let r = h.c.post(format!("{}/claim", h.base)).header("content-type", "application/json").body("x".repeat(40_000)).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 413);
    let r = h.c.post(format!("{}/claim", h.base)).header("content-type", "application/json").body("{nope").send().await.unwrap();
    assert_eq!(r.status().as_u16(), 400);

    // 3. A Bot cannot claim. A wrong code is one answer, counted, then locked.
    for i in 0..5 {
        let r = h.go("POST", "/claim", "9.9.9.2", &[BOT, AS_BOT], Some(json!({ "code": format!("WRONG-{i}"), "password": STRONG }))).await;
        assert_eq!((r.status, r.json()), (403, json!({ "error": "wrong" })));
        assert!(r.cookie.is_none());
    }
    let r = h.go("POST", "/claim", "9.9.9.2", &[BOT], Some(json!({ "code": "WRONG-6", "password": STRONG }))).await;
    assert_eq!(r.status, 429);
    assert!(r.json()["retry_after"].as_u64().unwrap() > 0);
    let r = h.go("POST", "/claim", "9.9.9.2", &[], Some(json!({ "code": CODE, "password": STRONG }))).await;
    assert_eq!(r.status, 429, "the right code is also refused while locked out");
    assert_eq!(h.go("GET", "/claim/status", "9.9.9.3", &[], None).await.json()["stage"], "unclaimed");

    // 4. The owner, from somewhere else: right code, weak password, then a strong one.
    let r = h.go("POST", "/claim", "9.9.9.3", &[], Some(json!({ "code": CODE, "password": "password123" }))).await;
    assert_eq!(r.status, 422);
    assert!(r.json()["rules"].as_array().unwrap().iter().any(|x| x == "common"));
    assert!(r.cookie.is_none());
    let r = h.go("POST", "/claim", "9.9.9.3", &[], Some(json!({ "code": CODE, "password": STRONG }))).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let first_code = r.json()["recovery_code"].as_str().unwrap().to_string();
    assert_eq!(first_code.split('-').count(), 6);
    let cookie = r.cookie.clone().expect("signed in");
    assert!(!r.body.contains(STRONG));

    // 5. The recovery step: the app is still closed, for everyone.
    for (m, p) in [("GET", "/api/state"), ("POST", "/hooks/x"), ("GET", "/files/1"), ("GET", "/forgot"), ("POST", "/claim/forgot"), ("GET", "/app.js")] {
        for hdrs in [vec![("cookie", cookie.as_str())], vec![BOT]] {
            let r = h.go(m, p, "9.9.9.3", &hdrs, if m == "POST" { Some(json!({})) } else { None }).await;
            assert_eq!(r.status, 503, "{m} {p} is closed until the recovery code is confirmed");
        }
    }
    assert_eq!(h.go("GET", "/claim/status", "9.9.9.3", &[], None).await.json()["stage"], "recovery");
    assert_eq!(h.go("GET", "/login", "9.9.9.3", &[], None).await.body, "login page");
    assert_eq!(h.go("POST", "/claim", "9.9.9.4", &[], Some(json!({ "code": CODE, "password": STRONG2 }))).await.status, 409, "no second claim");
    // Not signed in, or a Bot: cannot confirm or ask for a new code.
    assert_eq!(h.go("POST", "/claim/saved", "9.9.9.3", &[], Some(json!({}))).await.status, 401);
    assert_eq!(h.go("POST", "/claim/saved", "9.9.9.3", &[BOT, AS_BOT], Some(json!({}))).await.status, 401);
    assert_eq!(h.go("POST", "/claim/new-code", "9.9.9.3", &[BOT], Some(json!({}))).await.status, 401);
    // Signed in: a fresh code while unconfirmed, then confirm.
    let r = h.go("POST", "/claim/new-code", "9.9.9.3", &[("cookie", &cookie)], Some(json!({}))).await;
    assert_eq!(r.status, 200);
    let code2 = r.json()["recovery_code"].as_str().unwrap().to_string();
    assert_ne!(code2, first_code);
    assert_eq!(h.go("POST", "/claim/saved", "9.9.9.3", &[("cookie", &cookie)], Some(json!({}))).await.status, 200);

    // 6. Open: the app answers (the real server then runs its own sign-in).
    assert_eq!(h.go("GET", "/api/state", "9.9.9.3", &[], None).await.body, "SECRET STATE");
    assert_eq!(h.go("GET", "/claim/status", "9.9.9.3", &[BOT], None).await.json()["stage"], "ready");
    let r = h.go("GET", "/claim", "9.9.9.3", &[], None).await;
    assert_eq!((r.status, r.location.as_deref()), (303, Some("/login")));
    assert_eq!(h.go("POST", "/claim", "9.9.9.5", &[BOT], Some(json!({ "code": CODE, "password": STRONG2 }))).await.status, 409, "nobody can claim twice");
    assert_eq!(h.go("POST", "/claim/saved", "9.9.9.3", &[("cookie", &cookie)], Some(json!({}))).await.status, 409);
    assert_eq!(h.go("GET", "/claim/notice", "9.9.9.3", &[], None).await.json(), json!({ "forgot": true, "reset_at": null }));

    // 7. Account routes: user only. A Bot's token is refused; the user's session works.
    for p in ["/api/account/recovery-checked", "/api/account/recovery-code"] {
        let r = h.go("POST", p, "9.9.9.3", &[BOT, AS_BOT], Some(json!({ "password": STRONG }))).await;
        assert_eq!(r.status, 403, "a Bot cannot call {p}");
    }
    let r = h.go("POST", "/api/account/recovery-code", "9.9.9.3", &[], Some(json!({ "password": "not the password" }))).await;
    assert_eq!(r.status, 403);
    let r = h.go("POST", "/api/account/recovery-code", "9.9.9.3", &[], Some(json!({ "password": STRONG }))).await;
    assert_eq!(r.status, 200);
    let live_code = r.json()["recovery_code"].as_str().unwrap().to_string();
    assert_eq!(h.go("POST", "/api/account/recovery-checked", "9.9.9.3", &[], Some(json!({}))).await.status, 200);

    // 8. A Bot cannot reset: no recovery code, no link, no change.
    for (p, b) in [("/claim/forgot", json!({ "code": "", "password": STRONG2 })), ("/claim/forgot", json!({ "password": STRONG2 })), ("/claim/reset", json!({ "token": "", "password": STRONG2 })), ("/claim/reset", json!({ "password": STRONG2 }))] {
        let r = h.go("POST", p, "9.9.9.6", &[BOT, AS_BOT], Some(b)).await;
        assert!(r.status == 403 || r.status == 429, "{p}: {}", r.status);
        assert!(r.cookie.is_none());
    }
    assert!(global().unwrap().auth_ok(STRONG.as_bytes()), "the password is still the owner's");

    // 9. Forgot password: wrong code refused; right code resets, everyone is signed out, banner shows.
    let r = h.go("POST", "/claim/forgot", "9.9.9.7", &[], Some(json!({ "code": "AAAA-BBBB-CCCC", "password": STRONG2 }))).await;
    assert_eq!((r.status, r.json()), (403, json!({ "error": "wrong" })));
    let old_secret = global().unwrap().session_secret();
    let r = h.go("POST", "/claim/forgot", "9.9.9.7", &[], Some(json!({ "code": live_code, "password": STRONG2 }))).await;
    assert_eq!(r.status, 200, "{}", r.body);
    let new_cookie = r.cookie.clone().unwrap();
    let new_code = r.json()["recovery_code"].as_str().unwrap().to_string();
    assert_ne!(new_code, live_code);
    assert_ne!(global().unwrap().session_secret(), old_secret);
    assert!(!crate::session::valid(&cookie_headers(&cookie), &global().unwrap().session_secret()), "the old session is dead");
    assert!(crate::session::valid(&cookie_headers(&new_cookie), &global().unwrap().session_secret()));
    assert!(global().unwrap().auth_ok(STRONG2.as_bytes()) && !global().unwrap().auth_ok(STRONG.as_bytes()));
    assert_eq!(h.go("GET", "/api/state", "9.9.9.7", &[], None).await.status, 503, "closed again until the new code is confirmed");
    assert_eq!(h.go("POST", "/claim/saved", "9.9.9.7", &[("cookie", &new_cookie)], Some(json!({}))).await.status, 200);
    let n = h.go("GET", "/claim/notice", "9.9.9.7", &[], None).await.json();
    assert!(n["reset_at"].as_u64().unwrap() > 0, "the banner shows");
    assert!(n.get("reset_by").is_none(), "the method is never sent before sign-in");

    // 10. The console link, over the socket: once.
    let token = make_reset_link(&d).unwrap();
    let r = h.go("POST", "/claim/reset", "9.9.9.8", &[], Some(json!({ "token": "bad", "password": STRONG }))).await;
    assert_eq!(r.status, 403);
    let r = h.go("POST", "/claim/reset", "9.9.9.8", &[], Some(json!({ "token": token, "password": STRONG }))).await;
    assert_eq!(r.status, 200, "{}", r.body);
    assert!(global().unwrap().auth_ok(STRONG.as_bytes()));
    let r = h.go("POST", "/claim/reset", "9.9.9.8", &[], Some(json!({ "token": token, "password": STRONG2 }))).await;
    assert_eq!(r.status, 403, "the link works once");
    assert!(global().unwrap().auth_ok(STRONG.as_bytes()), "and the second try changed nothing");

    // 11. The REAL sign-in handler in claim mode: a try is charged before the password is read, per address, a Bot's token changes nothing.
    let login = |ip: &'static str, pw: &'static str, hdrs: Vec<(&'static str, &'static str)>| {
        let h = &h;
        async move {
            let mut r = h.c.post(format!("{}/login", h.base)).header("x-forwarded-for", ip).header("content-type", "application/x-www-form-urlencoded");
            for (k, v) in hdrs {
                r = r.header(k, v);
            }
            let resp = r.body(format!("password={pw}&next=%2F")).send().await.unwrap();
            let status = resp.status().as_u16();
            let loc = resp.headers().get("location").and_then(|v| v.to_str().ok()).map(String::from);
            let cookie = resp.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).any(|v| v.starts_with("mb_session=") && !v.contains("Max-Age=0"));
            (status, loc, cookie)
        }
    };
    for i in 0..5 {
        let (st, loc, cookie) = login("9.9.30.1", "wrong+password+here", if i % 2 == 0 { vec![BOT] } else { vec![BOT, AS_BOT] }).await;
        assert_eq!((st, loc.as_deref(), cookie), (303, Some("/login?e=1&next=/"), false), "a wrong password (with a Bot's token) is just a failure");
    }
    let (st, _, cookie) = login("9.9.30.1", "wrong+password+here", vec![BOT]).await;
    assert_eq!((st, cookie), (429, false), "the sixth try from that address is refused without a check");
    let (st, _, cookie) = login("9.9.30.1", "marble+kettle+orbit+violet+42", vec![]).await;
    assert_eq!((st, cookie), (429, false), "even the right password waits while that address is locked");
    let (st, loc, cookie) = login("9.9.30.2", "marble+kettle+orbit+violet+42", vec![]).await;
    assert_eq!((st, loc.as_deref(), cookie), (303, Some("/"), true), "the owner, from another address, is not locked by someone else's guessing");
}

fn cookie_headers(cookie: &str) -> HeaderMap {
    let mut h = HeaderMap::new();
    h.insert(header::COOKIE, HeaderValue::from_str(cookie).unwrap());
    h
}

// ---------------------------------------------------------------------------------------------------------------------
// The sign-in page and the claim routes on a server that signs in with the systemd credential password (the live server).

#[test]
fn login_page_has_the_recovery_link_only_when_claim_mode_is_on() {
    let page = include_str!("../../web/login.html");
    let words = ["Use my recovery code", "Forgot password", "Usar mi código de recuperación", "/forgot", "/claim/notice", "reset-notice", "The password for this server was changed"];
    let off = login_html_for(page, false);
    for w in words {
        assert!(!off.contains(w), "claim mode is off, but the page still has {w:?}");
    }
    assert!(!off.contains("<!--claim-->") && !off.contains("/*claim*/"), "no marker is left over");
    assert!(off.contains("<form") && off.contains("Sign in") && off.contains("name=\"password\""), "the sign-in form itself stays");
    let on = login_html_for(page, true);
    for w in ["Use my recovery code", "Forgot password", "/forgot", "/claim/notice", "reset-notice", "The password for this server was reset on"] {
        assert!(on.contains(w), "claim mode is on, the page needs {w:?}");
    }
    assert!(!on.contains("<!--claim-->") && !on.contains("/*claim*/") && !on.contains("<!--/claim-->") && !on.contains("/*/claim*/"), "markers are removed");
    // The banner words and the 7-day rule come from here and the server: no "24 hours" is left in the page.
    assert!(!on.contains("24 hours") && !on.contains("for 24"));
}

/// The real sign-in page handler and the real claim routes, behind the real gate, once for a claim-mode server (the control) and once for a
/// credential-password server (no claim files). Runs on one thread, so this test can have its own `Claim` next to the one global.
#[tokio::test]
async fn credential_server_shows_no_recovery_link_and_every_claim_route_refuses() {
    use axum::routing::get;
    let use_claim = |claim: Claim| {
        let claim: &'static Claim = Box::leak(Box::new(claim));
        TEST_CLAIM.with(|c| c.set(Some(claim)));
    };
    async fn serve() -> String {
        let app = Router::new().route("/login", get(crate::session::login_page)).merge(routes()).layer(axum::middleware::from_fn(gate));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap() });
        format!("http://{addr}")
    }
    let d = tmp();
    crate::session::init(&d);
    let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy().build().unwrap();

    // Control: a claimed server in claim mode shows the link (so the checks below can fail).
    let (_cd, claimed) = fresh();
    let done = claimed.try_claim("9.9.9.9", CODE, STRONG).unwrap();
    assert!(!done.recovery_code.is_empty());
    claimed.confirm_saved().unwrap();
    use_claim(claimed);
    let base = serve().await;
    let r = http.get(format!("{base}/login")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    assert!(r.text().await.unwrap().contains("Use my recovery code"), "the control server does show the link");

    // The credential server: a systemd password and none of the claim files.
    let cred = Claim::open(cfg(&d, "rob-live-credential-password", None));
    assert!(!cred.enabled() && cred.password_set());
    use_claim(cred);
    let base = serve().await;
    let r = http.get(format!("{base}/login")).send().await.unwrap();
    assert_eq!(r.status().as_u16(), 200);
    let page = r.text().await.unwrap();
    assert!(page.contains("name=\"password\"") && page.contains("Sign in"), "it is still the sign-in page");
    for w in ["Use my recovery code", "recovery code", "Forgot password", "Usar mi código", "/forgot", "/claim/notice", "reset-notice"] {
        assert!(!page.contains(w), "the credential server's sign-in page must not contain {w:?}");
    }
    // Every claim route refuses with a plain 404: no form, no page, no data, whatever the caller sends.
    let body = json!({ "code": CODE, "token": "x", "password": STRONG });
    for p in ["/claim/forgot", "/claim/reset", "/claim", "/claim/new-code", "/claim/saved"] {
        for hdrs in [vec![], vec![BOT], vec![BOT, AS_BOT]] {
            let mut r = http.post(format!("{base}{p}")).header("content-type", "application/json").body(body.to_string());
            for (k, v) in hdrs {
                r = r.header(k, v);
            }
            let r = r.send().await.unwrap();
            let status = r.status().as_u16();
            let text = r.text().await.unwrap();
            assert!(status == 404 || status == 403, "POST {p} answered {status} on a credential server");
            assert!(!text.contains("recovery_code") && !text.contains("<form"), "POST {p} gave a form or a code");
        }
    }
    for p in ["/claim", "/forgot", "/reset", "/claim/status", "/claim/notice", "/setup-status"] {
        let r = http.get(format!("{base}{p}")).send().await.unwrap();
        let status = r.status().as_u16();
        let text = r.text().await.unwrap();
        assert!(status == 404 || status == 403, "GET {p} answered {status} on a credential server");
        assert!(!text.contains("<form") && !text.contains("claim-code"), "GET {p} gave a form");
    }
    assert!(!d.join("auth.json").exists() && !d.join("claim.json").exists() && !d.join("reset-link.json").exists(), "nothing was written");
}

#[test]
fn the_sign_in_page_with_claim_off_is_byte_for_byte_the_page_from_before() {
    // The page of the last commit before the claim module (70d58d1), kept as a fixture.
    let before = include_str!("../tests-data/login-before-claim.html");
    let page = include_str!("../../web/login.html");
    assert_eq!(login_html_for(page, false), before, "credential servers must get the same page as before");
    assert!(login_html_for(page, true).contains("id=\"forgot\""));
}
