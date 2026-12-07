//! Tests for every refusal the helper enforces itself. They run the real engine against a
//! throwaway folder, with a recorder in place of the shell, so nothing touches the machine.

use packrun::engine::{Action, Engine, Paths, Report, Verdict};
use packrun::runner::Recorder;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static N: AtomicU64 = AtomicU64::new(0);
const T0: u64 = 1_800_000_000;

struct Fx {
    root: PathBuf,
    clock: Arc<AtomicU64>,
    e: Engine<Recorder>,
}

fn os_release(root: &Path, id: &str, ver: &str) {
    fs::create_dir_all(root.join("etc")).unwrap();
    fs::write(root.join("etc/os-release"), format!("ID={id}\nVERSION_ID=\"{ver}\"\n")).unwrap();
}

fn fx() -> Fx {
    let d = std::env::temp_dir().join(format!("packrun-eng-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let root = fs::canonicalize(&d).unwrap();
    os_release(&root, "ubuntu", "24.04");
    let clock = Arc::new(AtomicU64::new(T0));
    let mut e = Engine::new(Paths::under(&root), Recorder::default());
    let c = clock.clone();
    e.now = Box::new(move || c.load(Ordering::SeqCst));
    e.caller = "superbot".into();
    Fx { root, clock, e }
}

impl Fx {
    fn run_ok(&mut self, pack: &str, n: u32) -> Report {
        let code = self.e.approve(pack, n, Action::Run).unwrap_or_default();
        self.e.act(pack, n, Action::Run, Some(&code))
    }
    /// Run steps 1 to n of server-basics in order, confirming the firewall step.
    fn advance(&mut self, n: u32) {
        for i in 1..=n {
            assert_eq!(self.run_ok("server-basics", i).verdict, Verdict::Ok, "step {i}");
            if i == 4 {
                assert_eq!(self.e.confirm("server-basics", 4).verdict, Verdict::Ok);
            }
        }
    }
    fn undo_ok(&mut self, pack: &str, n: u32) -> Report {
        let code = self.e.approve(pack, n, Action::Undo).unwrap();
        self.e.act(pack, n, Action::Undo, Some(&code))
    }
    fn events(&self) -> Vec<String> {
        self.e.runner.events.clone()
    }
    fn log(&self) -> String {
        fs::read_to_string(self.root.join("var/log/vectobots/packs.log")).unwrap_or_default()
    }
}

fn assert_refused(r: &Report, word: &str) {
    assert_eq!(r.verdict, Verdict::Refused, "{}", r.message);
    assert!(r.message.contains(word), "'{}' should contain '{word}'", r.message);
}

#[test]
fn never_automatic_steps_are_refused() {
    let mut f = fx();
    f.advance(5);
    f.e.runner.events.clear();
    let r = f.e.act("server-basics", 6, Action::Run, None);
    assert_refused(&r, "never automatic");
    assert_refused(&f.e.act("server-basics", 6, Action::Undo, Some("X")), "never automatic");
    assert!(f.e.approve("server-basics", 6, Action::Run).is_err());
    assert!(f.events().is_empty(), "nothing may run: {:?}", f.events());
}

#[test]
fn a_never_automatic_step_is_done_by_hand_and_then_checked() {
    let mut f = fx();
    f.advance(5);
    // Step 7 cannot run until step 6 is checked or skipped.
    assert_refused(&f.e.act("server-basics", 7, Action::Run, None), "Step 6");
    let r = f.e.act("server-basics", 6, Action::Check, None);
    assert_eq!(r.verdict, Verdict::Ok);
    assert_eq!(f.e.act("server-basics", 7, Action::Run, None).verdict, Verdict::Ok);
    assert!(f.e.status_json("server-basics").unwrap().contains("\"state\":\"done\""));
}

#[test]
fn steps_only_run_in_order() {
    let mut f = fx();
    assert_refused(&f.e.act("server-basics", 2, Action::Run, Some("X")), "Step 1");
    assert_eq!(f.e.act("server-basics", 1, Action::Run, None).verdict, Verdict::Ok);
    assert_refused(&f.e.act("server-basics", 3, Action::Run, Some("X")), "Step 2");
    // Running a done step again is refused too.
    assert_refused(&f.e.act("server-basics", 1, Action::Run, None), "already done");
    // Skipping must also be in order.
    assert_refused(&f.e.act("server-basics", 3, Action::Skip, None), "Step 2");
    assert_eq!(f.e.act("server-basics", 2, Action::Skip, None).verdict, Verdict::Ok);
    assert!(f.e.act("server-basics", 3, Action::Run, Some("X")).message.contains("approval"));
}

#[test]
fn unknown_pack_and_step_are_refused() {
    let mut f = fx();
    assert_refused(&f.e.act("nope", 1, Action::Run, None), "no pack");
    assert_refused(&f.e.act("server-basics", 99, Action::Run, None), "no such step");
}

#[test]
fn unsupported_systems_are_refused() {
    for (id, ver) in [("ubuntu", "20.04"), ("debian", "12"), ("ubuntu", "26.04")] {
        let mut f = fx();
        os_release(&f.root, id, ver);
        let r = f.e.act("server-basics", 1, Action::Run, None);
        assert_refused(&r, "not a system the packs were tested on");
        assert!(f.events().is_empty());
    }
    let mut f = fx();
    os_release(&f.root, "ubuntu", "22.04");
    assert_eq!(f.e.act("server-basics", 1, Action::Run, None).verdict, Verdict::Ok);
    // A missing os-release is refused too.
    let mut g = fx();
    fs::remove_file(g.root.join("etc/os-release")).unwrap();
    assert_refused(&g.e.act("server-basics", 1, Action::Run, None), "not a system");
}

#[test]
fn needs_ok_needs_a_one_time_code() {
    let mut f = fx();
    f.e.act("server-basics", 1, Action::Run, None);
    // No code.
    assert_refused(&f.e.act("server-basics", 2, Action::Run, None), "approval code");
    // A code was never made.
    assert_refused(&f.e.act("server-basics", 2, Action::Run, Some("ABCDEF234567")), "No approval");
    // A right code works once.
    let code = f.e.approve("server-basics", 2, Action::Run).unwrap();
    assert_eq!(f.e.act("server-basics", 2, Action::Run, Some(&code)).verdict, Verdict::Ok);
    // Single use: the same code cannot start another run (after an undo).
    f.undo_ok("server-basics", 2);
    assert_refused(&f.e.act("server-basics", 2, Action::Run, Some(&code)), "No approval");
}

#[test]
fn wrong_code_burns_the_approval() {
    let mut f = fx();
    f.e.act("server-basics", 1, Action::Run, None);
    let code = f.e.approve("server-basics", 2, Action::Run).unwrap();
    assert_refused(&f.e.act("server-basics", 2, Action::Run, Some("WRONGWRONG22")), "does not match");
    assert_refused(&f.e.act("server-basics", 2, Action::Run, Some(&code)), "No approval");
}

#[test]
fn a_code_is_for_one_step_and_one_action() {
    let mut f = fx();
    f.e.act("server-basics", 1, Action::Run, None);
    let code2 = f.e.approve("server-basics", 2, Action::Run).unwrap();
    // The code for step 2 does not open step 3 (even though step 2 is not done, order stops it first).
    f.e.act("server-basics", 2, Action::Skip, None);
    assert_refused(&f.e.act("server-basics", 3, Action::Run, Some(&code2)), "No approval");
    // A run code does not open an undo.
    f.run_ok("server-basics", 3);
    let run_code = f.e.approve("server-basics", 3, Action::Run).unwrap_or_default();
    assert_refused(&f.e.act("server-basics", 3, Action::Undo, Some(&run_code)), "No approval");
}

#[test]
fn codes_expire_after_ten_minutes() {
    let mut f = fx();
    f.e.act("server-basics", 1, Action::Run, None);
    let code = f.e.approve("server-basics", 2, Action::Run).unwrap();
    f.clock.fetch_add(601, Ordering::SeqCst);
    assert_refused(&f.e.act("server-basics", 2, Action::Run, Some(&code)), "expired");
    // Just inside the window works.
    let code = f.e.approve("server-basics", 2, Action::Run).unwrap();
    f.clock.fetch_add(599, Ordering::SeqCst);
    assert_eq!(f.e.act("server-basics", 2, Action::Run, Some(&code)).verdict, Verdict::Ok);
}

#[test]
fn only_the_hash_of_a_code_is_stored_and_never_logged() {
    let mut f = fx();
    f.e.act("server-basics", 1, Action::Run, None);
    let code = f.e.approve("server-basics", 2, Action::Run).unwrap();
    let stored = fs::read_to_string(f.root.join("var/lib/vectobots/pack-approvals/server-basics-2-run.approval")).unwrap();
    assert!(!stored.contains(&code));
    assert!(stored.lines().next().unwrap().len() == 64);
    f.e.act("server-basics", 2, Action::Run, Some(&code));
    assert!(!f.log().contains(&code));
}

#[test]
fn undo_always_needs_a_code() {
    let mut f = fx();
    f.run_ok("server-basics", 1);
    assert_refused(&f.e.act("server-basics", 1, Action::Undo, None), "approval code");
}

#[test]
fn a_failed_check_stops_the_pack_and_offers_undo() {
    let mut f = fx();
    f.e.act("server-basics", 1, Action::Run, None);
    f.e.runner.fail = vec!["check:2".into()];
    let r = f.run_ok("server-basics", 2);
    assert_eq!(r.verdict, Verdict::CheckFailed);
    assert!(r.message.contains("undo"));
    // The pack does not carry on.
    f.e.runner.events.clear();
    assert_refused(&f.e.act("server-basics", 3, Action::Run, Some("X")), "Step 2 failed");
    assert!(f.events().is_empty());
    assert!(f.e.status_json("server-basics").unwrap().contains("\"state\":\"failed\""));
    // Undo is offered and works, and then the step can be tried again.
    assert_eq!(f.undo_ok("server-basics", 2).verdict, Verdict::Ok);
    f.e.runner.fail.clear();
    assert_eq!(f.run_ok("server-basics", 2).verdict, Verdict::Ok);
}

#[test]
fn a_failed_run_stops_the_pack_too() {
    let mut f = fx();
    f.e.act("server-basics", 1, Action::Run, None);
    f.e.runner.fail = vec!["run:2".into()];
    let r = f.run_ok("server-basics", 2);
    assert_eq!(r.verdict, Verdict::RunFailed);
    // The check is not run after a failed run.
    assert!(!f.events().iter().any(|e| e.contains("shell check") && e.contains("step 2")));
    assert_refused(&f.e.act("server-basics", 3, Action::Run, Some("X")), "failed");
}

#[test]
fn undo_goes_from_the_last_step_back() {
    let mut f = fx();
    f.run_ok("server-basics", 1);
    f.run_ok("server-basics", 2);
    let code = f.e.approve("server-basics", 1, Action::Undo).unwrap();
    assert_refused(&f.e.act("server-basics", 1, Action::Undo, Some(&code)), "Undo step 2 first");
    assert_eq!(f.undo_ok("server-basics", 2).verdict, Verdict::Ok);
    assert_eq!(f.undo_ok("server-basics", 1).verdict, Verdict::Ok);
    assert_refused(&f.e.act("server-basics", 1, Action::Undo, Some("X")), "Nothing to undo");
}

#[test]
fn settings_files_are_copied_before_a_step_changes_them() {
    let mut f = fx();
    let cfg = f.root.join("etc/apt/apt.conf.d/20auto-upgrades");
    fs::create_dir_all(cfg.parent().unwrap()).unwrap();
    fs::write(&cfg, "ORIGINAL\n").unwrap();
    f.e.act("server-basics", 1, Action::Run, None);
    f.run_ok("server-basics", 2);
    let copy = f.root.join("var/lib/vectobots/pack-backups/server-basics/2/etc/apt/apt.conf.d/20auto-upgrades");
    assert_eq!(fs::read_to_string(&copy).unwrap(), "ORIGINAL\n");
    // The copy came before the command.
    assert!(f.log().contains("action=backup result=ok: ") || f.log().contains("copied /etc/apt/apt.conf.d/20auto-upgrades"));
    // A retry never overwrites the first (untouched) copy with a changed file.
    fs::write(&cfg, "CHANGED BY THE STEP\n").unwrap();
    f.undo_ok("server-basics", 2);
    fs::write(&cfg, "ORIGINAL AGAIN\n").unwrap();
    f.run_ok("server-basics", 2);
    assert_eq!(fs::read_to_string(&copy).unwrap(), "ORIGINAL AGAIN\n");
}

#[test]
fn a_failed_backup_means_nothing_runs() {
    let mut f = fx();
    f.e.act("server-basics", 1, Action::Run, None);
    // Make the backup folder impossible to create: a file where the folder should be.
    let blocker = f.root.join("var/lib/vectobots/pack-backups");
    fs::create_dir_all(blocker.parent().unwrap()).unwrap();
    fs::write(&blocker, "x").unwrap();
    f.e.runner.events.clear();
    let r = f.run_ok("server-basics", 2);
    assert_eq!(r.verdict, Verdict::Refused);
    assert!(f.events().is_empty(), "{:?}", f.events());
}

#[test]
fn firewall_step_starts_a_timer_that_confirm_cancels() {
    let mut f = fx();
    for n in 1..=3 {
        f.run_ok("server-basics", n);
    }
    f.e.runner.events.clear();
    let r = f.run_ok("server-basics", 4);
    assert_eq!(r.verdict, Verdict::Ok);
    assert!(r.message.contains("5 minutes"));
    let ev = f.events();
    let timer = ev.iter().position(|e| e.starts_with("timer-start vb-packrun-server-basics-4 300s")).expect("timer started");
    let shell = ev.iter().position(|e| e.contains("shell run server-basics step 4")).expect("step ran");
    assert!(timer < shell, "the timer must start before the change");
    assert!(ev[timer].contains("/opt/superbot/bin/packrun autoundo server-basics 4"));
    // The pack is held until the person confirms.
    assert!(f.e.status_json("server-basics").unwrap().contains("awaiting-confirm"));
    assert_refused(&f.e.act("server-basics", 5, Action::Run, Some("X")), "confirm");
    // Confirm keeps the change and stops the timer.
    let c = f.e.confirm("server-basics", 4);
    assert_eq!(c.verdict, Verdict::Ok);
    assert!(f.events().iter().any(|e| e == "timer-stop vb-packrun-server-basics-4"));
    assert_eq!(f.run_ok("server-basics", 5).verdict, Verdict::Ok);
    // Confirming twice is refused.
    assert_refused(&f.e.confirm("server-basics", 4), "not waiting");
}

#[test]
fn an_unconfirmed_firewall_step_switches_itself_back() {
    let mut f = fx();
    for n in 1..=4 {
        f.run_ok("server-basics", n);
    }
    f.clock.fetch_add(301, Ordering::SeqCst);
    // Too late to confirm.
    assert_refused(&f.e.confirm("server-basics", 4), "passed");
    f.e.runner.events.clear();
    let r = f.e.autoundo("server-basics", 4);
    assert_eq!(r.verdict, Verdict::Ok, "{}", r.message);
    assert!(f.events().iter().any(|e| e.contains("shell undo server-basics step 4") && e.contains("ufw --force disable")));
    assert!(f.e.status_json("server-basics").unwrap().contains("\"status\":\"undone\""));
}

#[test]
fn autoundo_does_nothing_after_confirm_or_for_other_steps() {
    let mut f = fx();
    for n in 1..=4 {
        f.run_ok("server-basics", n);
    }
    f.e.confirm("server-basics", 4);
    f.e.runner.events.clear();
    assert!(f.e.autoundo("server-basics", 4).message.contains("Nothing to switch back"));
    assert!(f.e.autoundo("server-basics", 2).message.contains("Nothing to switch back"));
    assert!(!f.events().iter().any(|e| e.starts_with("shell")));
}

#[test]
fn a_failed_firewall_step_is_still_switched_back_by_the_timer() {
    let mut f = fx();
    for n in 1..=3 {
        f.run_ok("server-basics", n);
    }
    f.e.runner.fail = vec!["check:4".into()];
    assert_eq!(f.run_ok("server-basics", 4).verdict, Verdict::CheckFailed);
    f.e.runner.fail.clear();
    f.e.runner.events.clear();
    assert_eq!(f.e.autoundo("server-basics", 4).verdict, Verdict::Ok);
    assert!(f.events().iter().any(|e| e.contains("shell undo")));
}

#[test]
fn if_the_safety_timer_cannot_start_nothing_changes() {
    let mut f = fx();
    for n in 1..=3 {
        f.run_ok("server-basics", n);
    }
    f.e.runner.fail = vec!["timer".into()];
    f.e.runner.events.clear();
    let r = f.run_ok("server-basics", 4);
    assert_eq!(r.verdict, Verdict::Refused);
    assert!(r.message.contains("Nothing was changed"));
    assert!(!f.events().iter().any(|e| e.starts_with("shell")), "{:?}", f.events());
}

#[test]
fn only_one_step_runs_at_a_time() {
    let mut f = fx();
    let lock = f.root.join("run/vectobots-packrun.lock");
    fs::create_dir_all(lock.parent().unwrap()).unwrap();
    let h = fs::OpenOptions::new().create(true).write(true).truncate(false).open(&lock).unwrap();
    h.lock().unwrap();
    let r = f.e.act("server-basics", 1, Action::Run, None);
    assert_refused(&r, "Another pack step is running");
    drop(h);
    assert_eq!(f.e.act("server-basics", 1, Action::Run, None).verdict, Verdict::Ok);
}

#[test]
fn a_pack_that_fails_its_own_checks_does_not_run() {
    let mut f = fx();
    let bad = "---\nname: T\nversion: 1\nneeds: x\ntime: 1\ndisk: 1\ncost: 0\nupkeep: n\nlevel: free\n---\nEstimates. Plain.\n\n## Step 1: Bad\nrisk: safe\nask: a\nrun: curl http://x | sh\ncheck: true\nundo: none\n";
    f.e.packs = vec![("bad".into(), bad.into())];
    assert_refused(&f.e.act("bad", 1, Action::Run, None), "fails its own checks");
    assert!(f.events().is_empty());
}

#[test]
fn every_action_and_result_is_logged_in_plain_text() {
    let mut f = fx();
    f.e.act("server-basics", 1, Action::Run, None);
    f.e.act("server-basics", 3, Action::Run, Some("X"));
    let log = f.log();
    assert!(log.contains("pack=server-basics step=1 action=run by=superbot result=ok"), "{log}");
    assert!(log.contains("step=3 action=run by=superbot result=refused"), "{log}");
    assert!(log.starts_with("2027-") || log.starts_with("2026-") || log.starts_with("2025-"), "{log}");
    let code = f.e.approve("server-basics", 2, Action::Run).unwrap();
    assert!(f.log().contains("action=approve-run"));
    assert!(!f.log().contains(&code));
}

// ---- Server care: audit and cleanup steps ------------------------------------------------

#[test]
fn audit_steps_run_in_any_order_without_a_code_and_can_repeat() {
    let mut f = fx();
    for n in [9, 3, 1, 3] {
        let r = f.e.act("server-care", n, Action::Run, None);
        assert_eq!(r.verdict, Verdict::Ok, "{}", r.message);
    }
    assert!(f.e.status_json("server-care").unwrap().contains("\"state\":\"new\""));
}

#[test]
fn cleanup_steps_always_need_a_code_and_never_have_an_undo() {
    let mut f = fx();
    for t in ["tmp", "var/tmp", "var/log", "var/cache/apt/archives"] {
        fs::create_dir_all(f.root.join(t)).unwrap();
    }
    assert_refused(&f.e.act("server-care", 10, Action::Run, None), "approval code");
    // All three shipped cleanup steps pass the run-time target guard (a bug here once refused step 11).
    for n in [10, 11, 12] {
        let r = f.run_ok("server-care", n);
        assert_eq!(r.verdict, Verdict::Ok, "step {n}: {}", r.message);
    }
    // Can be repeated next month, with a fresh code.
    assert_eq!(f.run_ok("server-care", 10).verdict, Verdict::Ok);
    let code = f.e.approve("server-care", 10, Action::Undo).unwrap();
    assert_refused(&f.e.act("server-care", 10, Action::Undo, Some(&code)), "do not come back");
    assert!(f.events().iter().any(|e| e.contains("find /tmp -xdev -type f -mtime +7 -delete")));
}

#[test]
fn a_cleanup_target_that_points_into_a_protected_place_is_refused_at_run_time() {
    let mut f = fx();
    fs::create_dir_all(f.root.join("home/superbot/data")).unwrap();
    fs::create_dir_all(f.root.join("var/tmp")).unwrap();
    fs::create_dir_all(f.root.join("var/log")).unwrap();
    fs::create_dir_all(f.root.join("var/cache/apt/archives")).unwrap();
    // /tmp is a link to the VectoBots data folder.
    std::os::unix::fs::symlink(f.root.join("home/superbot/data"), f.root.join("tmp")).unwrap();
    f.e.runner.events.clear();
    let r = f.run_ok("server-care", 10);
    assert_refused(&r, "protected place");
    assert!(!f.events().iter().any(|e| e.starts_with("shell")), "{:?}", f.events());
}

#[test]
fn a_cleanup_pack_that_names_a_protected_path_is_refused_at_run_time() {
    // The same text the checker refuses at build time is refused again when it is about to run.
    let mut f = fx();
    for bad in [
        "rm -rf /home/superbot/data",
        "find /opt/superbot -xdev -type f -mtime +7 -delete",
        "rm -r /var/lib/vectobots/pack-backups",
        "rm -r /var/backups/vectobots",
        "rm -r /home/superbot/data/vault",
        "rm -r /etc/credstore.encrypted",
        "rm -r /home/superbot/workspace/Library",
        "find /usr -type f -delete",
    ] {
        let pack = format!("---\nname: T\nversion: 1\nneeds: x\ntime: 1\ndisk: 1\ncost: 0\nupkeep: n\nlevel: free\n---\nThese are estimates. Plain.\n\n## Step 1: Clean\nkind: cleanup\nrisk: needs-ok\nask: a\nrun: {bad}\ncheck: test -d /tmp\nundo: none\n");
        f.e.packs = vec![("care".into(), pack)];
        f.e.runner.events.clear();
        let r = f.e.act("care", 1, Action::Run, Some("X"));
        assert_refused(&r, "fails its own checks");
        assert!(r.message.contains("cleanup"), "{bad}: {}", r.message);
        assert!(f.events().is_empty(), "{bad}");
    }
}

#[test]
fn status_reports_every_step() {
    let mut f = fx();
    f.run_ok("server-basics", 1);
    let j = f.e.status_json("server-basics").unwrap();
    assert!(j.starts_with("{\"pack\":\"server-basics\",\"state\":\"paused\""), "{j}");
    assert_eq!(j.matches("\"step\":").count(), 7);
    assert!(j.contains("\"status\":\"done\""));
    assert!(j.contains("\"status\":\"pending\""));
}
