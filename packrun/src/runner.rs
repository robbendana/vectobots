//! Runs the fixed command text of a step. The real runner uses a cleared environment, a fixed
//! PATH and working folder, and a time limit. The recorder (tests only) just writes down what it
//! was asked to do.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const FIXED_PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
const OUTPUT_CAP: usize = 256 * 1024;

pub struct ShellRun {
    /// "run", "check" or "undo".
    pub label: &'static str,
    pub pack: String,
    pub step: u32,
    pub script: String,
    pub env: Vec<(String, String)>,
    pub timeout: Duration,
}

#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub ok: bool,
    pub code: Option<i32>,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
}

pub trait Runner {
    fn shell(&mut self, r: &ShellRun) -> Outcome;
    fn timer_start(&mut self, unit: &str, secs: u64, args: &[String]) -> Result<(), String>;
    fn timer_stop(&mut self, unit: &str) -> Result<(), String>;
}

fn drain(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        while let Ok(n) = r.read(&mut chunk) {
            if n == 0 {
                break;
            }
            if buf.len() < OUTPUT_CAP {
                buf.extend_from_slice(&chunk[..n.min(OUTPUT_CAP - buf.len())]);
            }
        }
        String::from_utf8_lossy(&buf).into_owned()
    })
}

pub struct RealRunner;

impl Runner for RealRunner {
    fn shell(&mut self, r: &ShellRun) -> Outcome {
        use std::os::unix::process::CommandExt;
        let mut cmd = Command::new("/bin/bash");
        cmd.arg("-c").arg(&r.script);
        cmd.env_clear();
        cmd.env("PATH", FIXED_PATH);
        cmd.env("LANG", "C.UTF-8");
        cmd.env("HOME", "/root");
        cmd.env("DEBIAN_FRONTEND", "noninteractive");
        for (k, v) in &r.env {
            cmd.env(k, v);
        }
        cmd.current_dir("/");
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd.process_group(0);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => return Outcome { stderr: format!("could not start the step: {e}"), ..Default::default() },
        };
        drop(cmd);
        let out = child.stdout.take().map(drain);
        let err = child.stderr.take().map(drain);
        let start = Instant::now();
        let mut timed_out = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break Some(s),
                Ok(None) if start.elapsed() >= r.timeout => {
                    timed_out = true;
                    // Kill the whole process group the step started.
                    let _ = Command::new("/bin/kill").args(["-KILL", "--", &format!("-{}", child.id())]).output();
                    let _ = child.kill();
                    break child.wait().ok();
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                Err(_) => break None,
            }
        };
        let stdout = out.and_then(|h| h.join().ok()).unwrap_or_default();
        let stderr = err.and_then(|h| h.join().ok()).unwrap_or_default();
        Outcome {
            ok: !timed_out && status.is_some_and(|s| s.success()),
            code: status.and_then(|s| s.code()),
            timed_out,
            stdout,
            stderr,
        }
    }

    fn timer_start(&mut self, unit: &str, secs: u64, args: &[String]) -> Result<(), String> {
        let when = if secs.is_multiple_of(60) { format!("{}min", secs / 60) } else { format!("{secs}s") };
        let out = Command::new("/usr/bin/systemd-run")
            .env_clear()
            .env("PATH", FIXED_PATH)
            .arg(format!("--on-active={when}"))
            .arg(format!("--unit={unit}"))
            .arg("--description=VectoBots pack: switch the change back unless it is confirmed")
            .arg("--")
            .args(args)
            .output()
            .map_err(|e| format!("cannot start the safety timer: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!("cannot start the safety timer: {}", String::from_utf8_lossy(&out.stderr).trim()))
        }
    }

    fn timer_stop(&mut self, unit: &str) -> Result<(), String> {
        let out = Command::new("/usr/bin/systemctl")
            .env_clear()
            .env("PATH", FIXED_PATH)
            .arg("stop")
            .arg(format!("{unit}.timer"))
            .output()
            .map_err(|e| format!("cannot stop the safety timer: {e}"))?;
        if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
    }
}

/// Test runner. Records every call and can be told which calls fail.
#[cfg(any(test, feature = "test-hooks"))]
#[derive(Default)]
pub struct Recorder {
    pub events: Vec<String>,
    /// Entries like "run:4", "check:5", "undo:4" or "timer".
    pub fail: Vec<String>,
    /// Where to append the events (used by the test-hook binary).
    pub file: Option<std::path::PathBuf>,
}

#[cfg(any(test, feature = "test-hooks"))]
impl Recorder {
    fn note(&mut self, line: String) {
        if let Some(f) = &self.file {
            use std::io::Write;
            if let Ok(mut h) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
                let _ = writeln!(h, "{line}");
            }
        }
        self.events.push(line);
    }
}

#[cfg(any(test, feature = "test-hooks"))]
impl Runner for Recorder {
    fn shell(&mut self, r: &ShellRun) -> Outcome {
        self.note(format!("shell {} {} step {} timeout {}s: {}", r.label, r.pack, r.step, r.timeout.as_secs(), r.script.replace('\n', " ; ")));
        let failed = self.fail.iter().any(|f| *f == format!("{}:{}", r.label, r.step));
        Outcome { ok: !failed, code: Some(if failed { 1 } else { 0 }), timed_out: false, stdout: "(recorded)\n".into(), stderr: String::new() }
    }

    fn timer_start(&mut self, unit: &str, secs: u64, args: &[String]) -> Result<(), String> {
        self.note(format!("timer-start {unit} {secs}s: {}", args.join(" ")));
        if self.fail.iter().any(|f| f == "timer") { Err("the timer could not start (test)".into()) } else { Ok(()) }
    }

    fn timer_stop(&mut self, unit: &str) -> Result<(), String> {
        self.note(format!("timer-stop {unit}"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(script: &str, secs: u64) -> Outcome {
        RealRunner.shell(&ShellRun {
            label: "run",
            pack: "p".into(),
            step: 1,
            script: script.into(),
            env: vec![("VB_PACK".into(), "p".into())],
            timeout: Duration::from_secs(secs),
        })
    }

    #[test]
    fn environment_is_cleared_and_fixed() {
        // The test process has plenty of variables. The step must see only the fixed few.
        unsafe { std::env::set_var("SECRET_FOR_TEST", "leak") };
        let o = run("env | sort; pwd", 20);
        assert!(o.ok, "{o:?}");
        assert!(!o.stdout.contains("SECRET_FOR_TEST"));
        assert!(o.stdout.contains(&format!("PATH={FIXED_PATH}")));
        assert!(o.stdout.contains("VB_PACK=p"));
        assert!(o.stdout.trim_end().ends_with("/"), "{}", o.stdout);
        let names: Vec<&str> = o.stdout.lines().filter_map(|l| l.split_once('=').map(|x| x.0)).collect();
        for n in names {
            assert!(
                ["PATH", "LANG", "HOME", "DEBIAN_FRONTEND", "VB_PACK", "PWD", "SHLVL", "_", "OLDPWD"].contains(&n),
                "unexpected variable {n}"
            );
        }
    }

    #[test]
    fn failure_and_output_are_reported_separately() {
        let o = run("echo out; echo err >&2; exit 3", 20);
        assert!(!o.ok);
        assert_eq!(o.code, Some(3));
        assert_eq!(o.stdout.trim(), "out");
        assert_eq!(o.stderr.trim(), "err");
    }

    #[test]
    fn time_limit_kills_the_step() {
        let t = Instant::now();
        let o = run("sleep 30 & sleep 30", 1);
        assert!(o.timed_out && !o.ok);
        assert!(t.elapsed() < Duration::from_secs(10));
    }
}
