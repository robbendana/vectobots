//! The real binary, built with the test hooks, run against a throwaway folder.
//! (`cargo test` turns the hooks on for this binary only. A release build never has them.)

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_packrun");

fn root(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("packrun-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("etc")).unwrap();
    fs::write(d.join("etc/os-release"), "ID=ubuntu\nVERSION_ID=\"24.04\"\n").unwrap();
    d
}

fn run(root: &PathBuf, args: &[&str], stdin: Option<&str>, env: &[(&str, &str)]) -> Output {
    let mut c = Command::new(BIN);
    c.args(args).env_clear().env("VB_PACKRUN_TEST_ROOT", root).env("SUDO_USER", "superbot");
    for (k, v) in env {
        c.env(k, v);
    }
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    c.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut ch = c.spawn().unwrap();
    if let (Some(t), Some(mut si)) = (stdin, ch.stdin.take()) {
        si.write_all(t.as_bytes()).unwrap();
    }
    ch.wait_with_output().unwrap()
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap()
}
fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).to_string()
}
fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).to_string()
}

#[test]
fn it_never_accepts_command_text() {
    let r = root("text");
    for args in [
        vec!["server-basics", "1", "run", "extra"],
        vec!["server-basics", "1", "run;id"],
        vec!["server-basics", "1;id", "run"],
        vec!["server-basics", "1 ", "run"],
        vec!["server-basics", "-1", "run"],
        vec!["server-basics", "1", "exec"],
        vec!["rm -rf /", "1", "run"],
        vec!["../etc", "1", "run"],
        vec!["Server-Basics", "1", "run"],
        vec!["sh", "-c", "id"],
        vec!["server-basics", "1"],
        vec!["status"],
        vec!["status", "server-basics", "extra"],
        vec!["approve", "server-basics", "2"],
        vec!["approve", "server-basics", "2", "check"],
        vec!["confirm", "server-basics"],
        vec![],
    ] {
        let o = run(&r, &args, None, &[]);
        assert_eq!(code(&o), 1, "{args:?} -> {}", err(&o));
    }
    assert!(!r.join("recorder.log").exists(), "nothing may have run");
}

#[test]
fn a_safe_step_runs_and_the_helper_logs_it() {
    let r = root("safe");
    let o = run(&r, &["server-basics", "1", "run"], None, &[]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert_eq!(out(&o), "(recorded)\n");
    let rec = fs::read_to_string(r.join("recorder.log")).unwrap();
    assert!(rec.contains("shell run server-basics step 1"));
    assert!(rec.contains("shell check server-basics step 1"));
    let log = fs::read_to_string(r.join("var/log/vectobots/packs.log")).unwrap();
    assert!(log.contains("pack=server-basics step=1 action=run by=superbot result=ok"));
}

#[test]
fn a_needs_ok_step_uses_a_code_made_by_approve_and_given_on_stdin() {
    let r = root("code");
    run(&r, &["server-basics", "1", "run"], None, &[]);
    assert_eq!(code(&run(&r, &["server-basics", "2", "run"], None, &[])), 1);
    let a = run(&r, &["approve", "server-basics", "2", "run"], None, &[]);
    assert_eq!(code(&a), 0, "{}", err(&a));
    let c = out(&a).trim().to_string();
    assert_eq!(c.len(), 12);
    // Wrong code: refused.
    assert_eq!(code(&run(&r, &["server-basics", "2", "run"], Some("WRONGWRONG22\n"), &[])), 1);
    // The wrong try burned it. Make a new one and use it.
    let c = out(&run(&r, &["approve", "server-basics", "2", "run"], None, &[])).trim().to_string();
    let o = run(&r, &["server-basics", "2", "run"], Some(&format!("{c}\n")), &[]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    // The code is in no log and no process argument.
    let log = fs::read_to_string(r.join("var/log/vectobots/packs.log")).unwrap();
    assert!(!log.contains(&c));
}

#[test]
fn exit_codes_tell_the_app_what_happened() {
    let r = root("exit");
    run(&r, &["server-basics", "1", "run"], None, &[]);
    let a = out(&run(&r, &["approve", "server-basics", "2", "run"], None, &[])).trim().to_string();
    let o = run(&r, &["server-basics", "2", "run"], Some(&a), &[("VB_PACKRUN_TEST_FAIL", "check:2")]);
    assert_eq!(code(&o), 3, "{}", err(&o));
    let a = out(&run(&r, &["approve", "server-basics", "2", "undo"], None, &[])).trim().to_string();
    assert_eq!(code(&run(&r, &["server-basics", "2", "undo"], Some(&a), &[])), 0);
    let a = out(&run(&r, &["approve", "server-basics", "2", "run"], None, &[])).trim().to_string();
    assert_eq!(code(&run(&r, &["server-basics", "2", "run"], Some(&a), &[("VB_PACKRUN_TEST_FAIL", "run:2")])), 2);
}

#[test]
fn unsupported_systems_are_refused_by_the_binary() {
    let r = root("os");
    fs::write(r.join("etc/os-release"), "ID=debian\nVERSION_ID=\"12\"\n").unwrap();
    let o = run(&r, &["server-basics", "1", "run"], None, &[]);
    assert_eq!(code(&o), 1);
    assert!(err(&o).contains("not a system the packs were tested on"));
}

#[test]
fn firewall_step_confirm_flow_through_the_binary() {
    let r = root("fw");
    let step = |n: &str, act: &str, env: &[(&str, &str)]| {
        let a = out(&run(&r, &["approve", "server-basics", n, act], None, env)).trim().to_string();
        run(&r, &["server-basics", n, act], Some(&a), env)
    };
    for n in ["1"] {
        assert_eq!(code(&run(&r, &["server-basics", n, "run"], None, &[])), 0);
    }
    for n in ["2", "3", "4"] {
        assert_eq!(code(&step(n, "run", &[("VB_PACKRUN_TEST_NOW", "1800000000")])), 0);
    }
    let rec = fs::read_to_string(r.join("recorder.log")).unwrap();
    assert!(rec.contains("timer-start vb-packrun-server-basics-4 300s: /opt/superbot/bin/packrun autoundo server-basics 4"));
    // Too late to confirm (the test clock is past the deadline).
    let o = run(&r, &["confirm", "server-basics", "4"], None, &[("VB_PACKRUN_TEST_NOW", "1800000400")]);
    assert_eq!(code(&o), 1);
    // In time: confirm works.
    let o = run(&r, &["confirm", "server-basics", "4"], None, &[("VB_PACKRUN_TEST_NOW", "1800000100")]);
    assert_eq!(code(&o), 0, "{}", err(&o));
    assert!(fs::read_to_string(r.join("recorder.log")).unwrap().contains("timer-stop vb-packrun-server-basics-4"));
}

#[test]
fn list_status_and_sudoers_print_what_the_app_needs() {
    let r = root("list");
    let l = out(&run(&r, &["list"], None, &[]));
    assert!(l.starts_with('[') && l.contains("\"id\":\"server-care\""));
    let s = out(&run(&r, &["status", "server-basics"], None, &[]));
    assert!(s.contains("\"state\":\"new\""));
    let su = out(&run(&r, &["sudoers", "superbot"], None, &[]));
    assert!(su.contains("superbot ALL=(root) NOPASSWD: VECTOBOTS_PACKS"));
    assert!(!su.contains('*'));
    assert_eq!(code(&run(&r, &["sudoers", "bad user"], None, &[])), 1);
    let c = run(&r, &["check-packs"], None, &[]);
    assert_eq!(code(&c), 0);
    assert!(out(&c).contains("All 5 packs pass the checker."));
}

#[test]
fn it_refuses_to_run_as_a_normal_user() {
    // Only meaningful when the tests run as root, so we can drop to an ordinary user.
    let is_root = fs::read_to_string("/proc/self/status").unwrap().lines().any(|l| l.starts_with("Uid:\t0\t0"));
    let have = Command::new("setpriv").arg("--version").output().is_ok();
    if !is_root || !have {
        eprintln!("skipped: needs root and setpriv");
        return;
    }
    // No VB_PACKRUN_TEST_ROOT here: this is the real path, as the real binary would take it.
    let o = Command::new("setpriv")
        .args(["--reuid=65534", "--regid=65534", "--clear-groups", BIN, "list"])
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stderr).contains("runs as root only"));
    assert!(o.stdout.is_empty());
}
