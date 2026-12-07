//! Tests for the license check. A child of `license`.

use super::*;

const T0: i64 = 1_800_000_000_000;

fn dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("lic-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sk() -> SigningKey {
    SigningKey::from_bytes(&TEST_SEED)
}

fn pass_for(i: &Install, key: &str, plan: &str, issued: i64) -> PassFile {
    let expires = if plan == "final" { 0 } else { issued + PASS_DAYS * DAY };
    sign_pass(&sk(), &Pass { key_hash: key_hash(key), install_id: i.install_id.clone(), plan: plan.into(), issued_at: issued, expires_at: expires })
}

fn ev(now: i64, i: &Install, pass: Option<PassFile>, key: Option<&str>) -> Status {
    evaluate(Path::new("/nowhere"), now, None, Some(i.clone()), pass, key.map(String::from))
}

fn fresh() -> Install {
    new_install(T0, false)
}

#[test]
fn a_new_install_has_fourteen_days_of_pro_then_sleeps_on_day_fifteen() {
    let i = fresh();
    let s = ev(T0 + 3_600_000, &i, None, None);
    assert!(s.pro && s.why == Why::Trial && s.trial_days_left == Some(14));
    assert!(ev(T0 + 13 * DAY, &i, None, None).pro);
    assert_eq!(ev(T0 + 13 * DAY, &i, None, None).trial_days_left, Some(1));
    let day15 = ev(T0 + 14 * DAY + 1, &i, None, None);
    assert!(!day15.pro && day15.why == Why::TrialEnded && day15.plan == "free");
}

#[test]
fn a_good_pass_is_pro_until_it_expires_then_free() {
    let i = fresh();
    let late = T0 + 40 * DAY;
    let p = pass_for(&i, "VECTO-AAAA-1111", "monthly", late);
    let s = ev(late + DAY, &i, Some(p.clone()), Some("VECTO-AAAA-1111"));
    assert!(s.pro && s.why == Why::Member && s.plan == "monthly");
    let gone = ev(late + 15 * DAY, &i, Some(p), Some("VECTO-AAAA-1111"));
    assert!(!gone.pro && gone.why == Why::PassEnded);
}

#[test]
fn a_forged_or_wrong_pass_counts_as_no_pass() {
    let i = fresh();
    let late = T0 + 40 * DAY;
    // Signed by somebody else's key.
    let other = SigningKey::from_bytes(&[9; 32]);
    let bad = sign_pass(&other, &Pass { key_hash: key_hash("K-1234567890"), install_id: i.install_id.clone(), plan: "yearly".into(), issued_at: late, expires_at: late + DAY * 300 });
    assert!(!ev(late, &i, Some(bad), Some("K-1234567890")).pro);
    // Edited after signing: the payload says a later expiry.
    let mut edited = pass_for(&i, "K-1234567890", "monthly", late);
    let mut p: Pass = serde_json::from_slice(&B64.decode(&edited.payload).unwrap()).unwrap();
    p.expires_at += 3000 * DAY;
    edited.payload = B64.encode(serde_json::to_vec(&p).unwrap());
    assert!(!ev(late + 20 * DAY, &i, Some(edited), Some("K-1234567890")).pro);
    // A good pass for another server, and for another key.
    let mut j = i.clone();
    j.install_id = "other".into();
    assert!(!ev(late, &i, Some(pass_for(&j, "K-1234567890", "monthly", late)), Some("K-1234567890")).pro);
    assert!(!ev(late, &i, Some(pass_for(&i, "K-1234567890", "monthly", late)), Some("K-0000000000")).pro);
    assert!(!ev(late, &i, Some(pass_for(&i, "K-1234567890", "monthly", late)), None).pro);
}

#[test]
fn a_clock_set_back_counts_the_pass_and_the_trial_as_expired() {
    let mut i = fresh();
    let late = T0 + 40 * DAY;
    let p = pass_for(&i, "K-1234567890", "yearly", late);
    i.last_seen = late + 10 * DAY;
    // The clock says day 41 but the server has seen day 50: more than 48 hours behind.
    let s = ev(late + DAY, &i, Some(p.clone()), Some("K-1234567890"));
    assert!(!s.pro && s.clock_behind);
    // Within the 48-hour slack it is fine.
    i.last_seen = late + DAY + 3_600_000;
    assert!(ev(late + DAY, &i, Some(p), Some("K-1234567890")).pro);
    // Setting the clock back also does not bring the trial back.
    let mut t = fresh();
    t.last_seen = T0 + 30 * DAY;
    assert!(!ev(T0 + DAY, &t, None, None).pro);
}

#[test]
fn the_final_key_has_no_expiry_and_ignores_the_clock() {
    let mut i = fresh();
    i.last_seen = T0 + 9000 * DAY;
    let p = pass_for(&i, "K-FINAL-0000", "final", T0);
    let s = ev(T0 + 5000 * DAY, &i, Some(p), Some("K-FINAL-0000"));
    assert!(s.pro && s.why == Why::Final);
}

#[test]
fn the_owners_own_server_stays_pro_for_ever() {
    let mut i = fresh();
    i.owner = true;
    i.last_seen = T0 + 9000 * DAY;
    assert!(ev(T0 + 100 * DAY, &i, None, None).pro);
    // The plain switches.
    let f = |w: &str| evaluate(Path::new("/x"), T0 + 99 * DAY, Some(w), Some(fresh()), None, None);
    assert!(f("owner").pro && f("pro").pro && !f("free").pro);
}

#[test]
fn an_existing_data_folder_becomes_the_owners_and_a_new_one_starts_a_trial() {
    let old = dir();
    assert!(ensure_install(&old, T0, true).owner);
    let new = dir();
    let i = ensure_install(&new, T0, false);
    assert!(!i.owner && i.first_seen == T0 && !i.install_id.is_empty());
    // Asked twice, it stays the same install.
    assert_eq!(ensure_install(&new, T0 + DAY, true).install_id, i.install_id);
    assert!(!ensure_install(&new, T0 + DAY, true).owner);
    assert!(status(&old, T0 + 9000 * DAY).pro);
    assert!(status(&new, T0 + DAY).pro && !status(&new, T0 + 15 * DAY).pro);
}

#[test]
fn a_pass_is_stored_only_for_this_server_and_this_key() {
    let d = dir();
    let i = ensure_install(&d, T0, false);
    assert!(save_pass(&d, &pass_for(&i, "K-1234567890", "monthly", T0)).is_err(), "no key saved yet");
    save_key(&d, "K-1234567890").unwrap();
    assert!(save_pass(&d, &pass_for(&i, "K-1234567890", "monthly", T0)).is_ok());
    assert!(save_pass(&d, &pass_for(&i, "K-9999999999", "monthly", T0)).is_err());
    let mut other = i.clone();
    other.install_id = "someone-else".into();
    assert!(save_pass(&d, &pass_for(&other, "K-1234567890", "monthly", T0)).is_err());
    // Through the real files, past the trial.
    let s = status(&d, T0 + 5 * DAY);
    assert!(s.pro && s.why == Why::Member, "{s:?}");
    // 15 days on, the pass has run out and so has the trial.
    assert!(!status(&d, T0 + 20 * DAY).pro);
    remove_key(&d);
    assert!(!status(&d, T0 + 5 * DAY).why.eq(&Why::Member));
}

#[test]
fn the_clock_mark_only_moves_forward() {
    let d = dir();
    ensure_install(&d, T0, false);
    touch(&d, T0 + 10 * DAY);
    touch(&d, T0 + DAY);
    assert_eq!(read_install(&d).unwrap().last_seen, T0 + 10 * DAY);
}

#[test]
fn invite_rewards_are_capped_at_three_a_year_and_stack_months() {
    let mut i = fresh();
    for n in 0..3 {
        assert!(grant_reward(&mut i, T0 + n * DAY));
    }
    assert!(!grant_reward(&mut i, T0 + 4 * DAY), "a fourth in the year is refused");
    assert_eq!(i.bonus_until, T0 + 3 * REWARD_MONTH, "months stack from the first grant");
    // A year later one more is possible again.
    assert!(grant_reward(&mut i, T0 + 400 * DAY));
    // A reward is Pro while it lasts, then Free (past the trial).
    let mut j = fresh();
    j.first_seen = T0 - 100 * DAY;
    grant_reward(&mut j, T0);
    assert!(ev(T0 + 10 * DAY, &j, None, None).pro);
    assert!(!ev(T0 + 31 * DAY, &j, None, None).pro);
}

#[test]
fn reward_months_from_the_checkpoint_count_only_while_the_invite_switch_is_on() {
    let d = dir();
    ensure_install(&d, T0, false);
    let reply = |n| Reply { status: "unpaid".into(), pass: None, founding_left: Some(7), reward_months: Some(n) };
    // An unpaid answer is an error line, and grants nothing.
    assert!(apply_reply(&d, T0, reply(2)).is_err());
    assert_eq!(read_install(&d).unwrap().bonus_until, 0);
    assert_eq!(read_install(&d).unwrap().founding_left, Some(7));
    // The switch, through the file.
    std::fs::write(d.join("license").join("switches.json"), br#"{"invites": true}"#).unwrap();
    let i = read_install(&d).unwrap();
    save_key(&d, "K-1234567890").unwrap();
    let paid = |n| Reply { status: "paid".into(), pass: Some(pass_for(&i, "K-1234567890", "monthly", T0)), founding_left: None, reward_months: Some(n) };
    assert!(apply_reply(&d, T0, paid(2)).is_ok());
    assert_eq!(read_install(&d).unwrap().rewards.len(), 2);
}

#[test]
fn switches_start_off_and_checkout_links_come_only_from_the_build_never_from_a_file() {
    let d = dir();
    let s = switches(&d);
    assert!(!s.founding && !s.invites && s.checkout.monthly.is_none());
    // A file (a Bot could write one) cannot set a checkout link.
    std::fs::create_dir_all(d.join("license")).unwrap();
    std::fs::write(d.join("license").join("switches.json"), br#"{"founding": true, "checkout":{"monthly":"https://buy.polar.sh/polar_cl_fake","yearly":"https://evil.example/pay"}}"#).unwrap();
    let s = switches(&d);
    assert!(s.founding, "the file may still turn things on");
    assert!(s.checkout.monthly.is_none() && s.checkout.yearly.is_none() && s.checkout.founding.is_none());
    // What a build may carry: https Polar links only, no placeholder, no user info.
    assert_eq!(clean_link(Some("https://buy.polar.sh/polar_cl_real")).as_deref(), Some("https://buy.polar.sh/polar_cl_real"));
    for bad in ["https://buy.polar.sh/PLACEHOLDER-monthly", "http://buy.polar.sh/x", "https://evil.example/pay", "https://polar.sh.evil.example/x", "https://u:p@buy.polar.sh/x", "nope"] {
        assert!(clean_link(Some(bad)).is_none(), "{bad}");
    }
    assert!(clean_link(None).is_none());
}

#[test]
fn the_feature_table_has_unique_ids_and_the_gate_refuses_with_402() {
    let mut ids: Vec<_> = FEATURES.iter().map(|f| f.0).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), FEATURES.len());
    let d = dir();
    ensure_install(&d, crate::db::now(), false);
    // Trial: everything passes.
    assert!(require(&d, "huddles").is_ok());
    // Free (the trial ended long ago): refused, free things still pass.
    update_install(&d, T0, |i| i.first_seen = 1_000_000);
    let e = require(&d, "huddles").unwrap_err();
    assert_eq!(e.0, axum::http::StatusCode::PAYMENT_REQUIRED);
    assert!(e.1.contains("Huddles"));
    assert!(require(&d, "memory").is_ok());
}

#[test]
fn key_and_invite_shapes() {
    assert!(valid_key_shape("VECTO-AAAA-1111") && !valid_key_shape("short") && !valid_key_shape("has space in it") && !valid_key_shape(&"x".repeat(200)));
    let c = new_invite_code();
    assert!(valid_invite_shape(&c), "{c}");
    assert!(!valid_invite_shape("V-abcdefgh") && !valid_invite_shape("X-ABCDEFGH"));
}

#[test]
fn a_lost_install_file_never_turns_the_owner_into_a_trial() {
    // A data folder with a database but no install.json: the next write keeps it the owner's.
    let d = dir();
    std::fs::write(d.join("app.sqlite"), b"x").unwrap();
    update_install(&d, T0, |i| i.rewards_seen = 0);
    assert!(read_install(&d).unwrap().owner);
    // Fresh start on an empty folder, then an old database is copied in: the oldest Bot decides at the next start.
    let n = dir();
    ensure_install(&n, T0, false);
    note_oldest_bot(&n, T0, Some(OWNER_CUTOFF + 1));
    assert!(!read_install(&n).unwrap().owner, "a Bot made after the cutoff does not make an owner");
    note_oldest_bot(&n, T0, Some(OWNER_CUTOFF - 1));
    assert!(read_install(&n).unwrap().owner);
}

#[test]
fn a_leftover_plan_file_saying_free_does_not_switch_off_the_owner() {
    let d = dir();
    ensure_install(&d, crate::db::now(), true);
    std::fs::write(d.join("plan.json"), br#"{"plan":"free"}"#).unwrap();
    assert!(is_pro_dir(&d));
    // A server that is not the owner's still honours it (that is how Free is tested).
    let n = dir();
    ensure_install(&n, crate::db::now(), false);
    std::fs::write(n.join("plan.json"), br#"{"plan":"free"}"#).unwrap();
    assert!(!is_pro_dir(&n));
}

#[test]
fn a_fresh_pass_clears_a_clock_guard_left_by_a_forward_jump() {
    let d = dir();
    let now = crate::db::now();
    let i = ensure_install(&d, now - 40 * DAY, false);
    save_key(&d, "K-1234567890").unwrap();
    // The clock once ran 10 days ahead, then was corrected: the mark is in the future and the trial is long over.
    update_install(&d, now, |i| i.last_seen = now + 10 * DAY);
    assert!(!status(&d, now).pro && status(&d, now).clock_behind);
    let pass = pass_for(&i, "K-1234567890", "monthly", now);
    let r = Reply { status: "paid".into(), pass: Some(pass), founding_left: None, reward_months: None };
    assert!(apply_reply(&d, now, r).is_ok());
    assert!(status(&d, now).pro, "{:?}", status(&d, now));
}

#[test]
fn reward_months_are_a_running_total_and_only_the_increase_counts() {
    let d = dir();
    ensure_install(&d, T0, false);
    std::fs::write(d.join("license").join("switches.json"), br#"{"invites": true}"#).unwrap();
    let i = read_install(&d).unwrap();
    save_key(&d, "K-1234567890").unwrap();
    let paid = |n| Reply { status: "paid".into(), pass: Some(pass_for(&i, "K-1234567890", "monthly", T0)), founding_left: None, reward_months: Some(n) };
    for total in [1, 1, 1, 2, 2] {
        apply_reply(&d, T0, paid(total)).unwrap();
    }
    assert_eq!(read_install(&d).unwrap().rewards.len(), 2, "asked five times, granted two");
}

#[test]
fn the_license_server_address_is_parsed_not_prefix_matched() {
    for ok in ["https://updates.vectobots.com/v1/pass", "http://127.0.0.1:8787/v1/pass"] {
        assert!(checkpoint_ok(ok), "{ok}");
    }
    for bad in ["http://127.0.0.1.example.com/", "http://127.0.0.1@example.com/", "http://example.com/", "https://u:p@example.com/", "ftp://x", "nope"] {
        assert!(!checkpoint_ok(bad), "{bad}");
    }
}

#[test]
fn a_database_with_no_install_file_reads_as_the_owners_and_an_old_pass_cannot_reset_the_clock() {
    let d = dir();
    std::fs::write(d.join("app.sqlite"), b"x").unwrap();
    std::fs::write(d.join("plan.json"), br#"{"plan":"free"}"#).unwrap();
    let s = status(&d, T0);
    assert!(s.pro && s.why == Why::Owner, "{s:?}");
    assert!(!d.join("license").exists(), "reading wrote nothing");
    // An older pass than the newest seen does not move the clock mark back.
    let n = dir();
    let i = ensure_install(&n, T0 - 40 * DAY, false);
    save_key(&n, "K-1234567890").unwrap();
    let reply = |at| Reply { status: "paid".into(), pass: Some(pass_for(&i, "K-1234567890", "monthly", at)), founding_left: None, reward_months: None };
    apply_reply(&n, T0, reply(T0)).unwrap();
    update_install(&n, T0, |i| i.last_seen = T0 + 20 * DAY);
    apply_reply(&n, T0, reply(T0 - 5 * DAY)).unwrap();
    assert_eq!(read_install(&n).unwrap().last_seen, T0 + 20 * DAY, "an old pass resets nothing");
}

#[test]
fn in_a_shipped_build_a_database_alone_is_not_the_owner_but_an_old_bot_is() {
    assert!(owner_from_data(true, true));
    assert!(!owner_from_data(true, false), "deleting install.json buys nothing in a shipped build");
    assert!(!owner_from_data(false, true));
    // The age rule works in every build: it is how the owner's own server is recognised.
    let d = dir();
    ensure_install(&d, T0, false);
    note_oldest_bot(&d, T0, Some(OWNER_CUTOFF - 1));
    assert!(status(&d, T0 + 9000 * DAY).pro);
}

#[test]
fn deleting_the_install_file_does_not_start_a_fresh_trial() {
    let d = dir();
    let now = crate::db::now();
    ensure_install(&d, now - 30 * DAY, false);
    let oldest_bot = now - 30 * DAY;
    std::fs::remove_file(d.join("license").join("install.json")).unwrap();
    // A shipped-build restart: a fresh file, then the oldest Bot says how old the server really is.
    ensure_install(&d, now, false);
    note_oldest_bot(&d, now, Some(oldest_bot.max(OWNER_CUTOFF)));
    assert_eq!(read_install(&d).unwrap().first_seen, oldest_bot.max(OWNER_CUTOFF).min(now));
}
