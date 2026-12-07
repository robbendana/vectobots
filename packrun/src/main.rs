//! packrun: the root helper for setup packs.
//!
//!   packrun list
//!   packrun status <pack>
//!   packrun approve <pack> <step> <run|undo>     prints a one-time code
//!   packrun <pack> <step> <run|check|undo|skip>  reads the code from stdin when one is needed
//!   packrun confirm <pack> <step>
//!   packrun autoundo <pack> <step>               used by the safety timer only
//!   packrun sudoers <user>                       used by deploy/install-packrun.sh
//!   packrun check-packs                          checks every shipped pack
//!
//! It never accepts command text. Exit codes: 0 ok, 1 refused, 2 step failed, 3 check failed,
//! 4 time limit.

use packrun::engine::{Action, Engine, Paths, Report, Verdict};
use packrun::runner::Runner;
use std::io::{IsTerminal, Read};

const USAGE: &str = "Usage: packrun list | status <pack> | approve <pack> <step> <run|undo> | <pack> <step> <run|check|undo|skip> | confirm <pack> <step>";

fn refuse(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(1);
}

fn plain_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn step_no(s: &str) -> u32 {
    if s.is_empty() || s.len() > 3 || !s.chars().all(|c| c.is_ascii_digit()) {
        refuse("The step must be a number.");
    }
    s.parse().unwrap_or_else(|_| refuse("The step must be a number."))
}

fn read_code() -> Option<String> {
    let mut stdin = std::io::stdin();
    if stdin.is_terminal() {
        return None;
    }
    let mut buf = String::new();
    let _ = (&mut stdin).take(80).read_to_string(&mut buf);
    buf.lines().next().map(|l| l.trim().to_string()).filter(|l| !l.is_empty())
}

fn finish(r: Report) -> ! {
    print!("{}", r.output);
    eprintln!("{}", r.message);
    std::process::exit(r.verdict.exit_code());
}

fn dispatch<R: Runner>(e: &mut Engine<R>, args: &[String]) -> i32 {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a[..] {
        ["status", pack] if plain_id(pack) => match e.status_json(pack) {
            Ok(j) => {
                println!("{j}");
                0
            }
            Err(m) => refuse(&m),
        },
        ["approve", pack, step, action] if plain_id(pack) => {
            let action = match Action::parse(action) {
                Some(a @ (Action::Run | Action::Undo)) => a,
                _ => refuse("Approvals are for run or undo only."),
            };
            match e.approve(pack, step_no(step), action) {
                Ok(code) => {
                    println!("{code}");
                    0
                }
                Err(m) => refuse(&m),
            }
        }
        ["confirm", pack, step] if plain_id(pack) => finish(e.confirm(pack, step_no(step))),
        ["autoundo", pack, step] if plain_id(pack) => finish(e.autoundo(pack, step_no(step))),
        [pack, step, action] if plain_id(pack) => {
            let Some(action) = Action::parse(action) else { refuse(USAGE) };
            let n = step_no(step);
            let code = if matches!(action, Action::Run | Action::Undo) { read_code() } else { None };
            finish(e.act(pack, n, action, code.as_deref()))
        }
        _ => refuse(USAGE),
    }
}

#[cfg(feature = "test-hooks")]
fn test_now() -> u64 {
    std::env::var("VB_PACKRUN_TEST_NOW").ok().and_then(|v| v.parse().ok()).unwrap_or_else(packrun::sys::now)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("packrun {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let caller = std::env::var("SUDO_USER").ok().filter(|u| plain_id(u) || u.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or_else(|| "root".into());

    // Test hooks: compiled in only with the `test-hooks` feature, never in a release build.
    #[cfg(feature = "test-hooks")]
    if let Ok(root) = std::env::var("VB_PACKRUN_TEST_ROOT") {
        let root = std::path::PathBuf::from(root);
        let mut rec = packrun::runner::Recorder { file: Some(root.join("recorder.log")), ..Default::default() };
        rec.fail = std::env::var("VB_PACKRUN_TEST_FAIL").unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(String::from).collect();
        let mut e = Engine::new(Paths::under(&root), rec);
        e.caller = caller;
        e.now = Box::new(test_now);
        std::process::exit(run_command(&mut e, &args));
    }

    if !packrun::sys::is_root() {
        refuse("packrun runs as root only. The app calls it through sudo.");
    }
    let mut e = Engine::new(Paths::system(), packrun::runner::RealRunner);
    e.caller = caller;
    std::process::exit(run_command(&mut e, &args));
}

fn run_command<R: Runner>(e: &mut Engine<R>, args: &[String]) -> i32 {
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["list"] => match packrun::list_json() {
            Ok(j) => {
                println!("{j}");
                0
            }
            Err(m) => refuse(&m),
        },
        ["sudoers", user] => match packrun::sudoers::sudoers(user) {
            Ok(t) => {
                print!("{t}");
                0
            }
            Err(m) => refuse(&m),
        },
        ["check-packs"] => {
            let bad = packrun::check_all();
            for (id, errs) in &bad {
                eprintln!("{id}: {}", errs.join(" | "));
            }
            if bad.is_empty() {
                println!("All {} packs pass the checker.", packrun::PACKS.len());
                0
            } else {
                Verdict::Refused.exit_code()
            }
        }
        _ => dispatch(e, args),
    }
}
