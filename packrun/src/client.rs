//! What the app calls. It runs the helper through `sudo`, as the app's own limited user.
//! Blocking: call it from `spawn_blocking`. Nothing here accepts command text. The caller
//! gives a pack id, a step number and an action, and for approved steps the one-time code.

use crate::engine::{Action, BIN_PATH};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

#[derive(Debug, Clone)]
pub struct Client {
    /// The sudo program. Tests point this at a fake.
    pub sudo: PathBuf,
    pub bin: PathBuf,
}

impl Default for Client {
    fn default() -> Client {
        Client { sudo: PathBuf::from("/usr/bin/sudo"), bin: PathBuf::from(BIN_PATH) }
    }
}

#[derive(Debug, Clone)]
pub struct Reply {
    /// The helper's exit code: 0 ok, 1 refused, 2 step failed, 3 check failed, 4 time limit.
    pub code: i32,
    /// What the step printed (JSON for audit steps).
    pub stdout: String,
    /// The helper's own plain sentence.
    pub stderr: String,
}

fn plain(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

impl Client {
    fn call(&self, args: &[String], stdin: Option<&str>) -> Result<Reply, String> {
        let mut cmd = Command::new(&self.sudo);
        cmd.arg("-n").arg(&self.bin).args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd.stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() });
        let mut child = cmd.spawn().map_err(|e| format!("cannot start the helper: {e}"))?;
        if let (Some(text), Some(mut si)) = (stdin, child.stdin.take()) {
            let _ = si.write_all(format!("{text}\n").as_bytes());
        }
        let out = child.wait_with_output().map_err(|e| format!("the helper did not finish: {e}"))?;
        Ok(Reply {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        })
    }

    /// Ask for a one-time approval code for one step (when the person taps Allow).
    pub fn approve(&self, pack: &str, step: u32, action: Action) -> Result<String, String> {
        if !plain(pack) || !matches!(action, Action::Run | Action::Undo) {
            return Err("bad pack or action".into());
        }
        let r = self.call(&["approve".into(), pack.into(), step.to_string(), action.as_str().into()], None)?;
        if r.code == 0 { Ok(r.stdout.trim().to_string()) } else { Err(r.stderr) }
    }

    /// Run, check, undo or skip one step. `code` is the approval code, when the step needs one.
    pub fn step(&self, pack: &str, step: u32, action: Action, code: Option<&str>) -> Result<Reply, String> {
        if !plain(pack) {
            return Err("bad pack".into());
        }
        if code.is_some_and(|c| c.is_empty() || c.len() > 40 || !c.chars().all(|c| c.is_ascii_alphanumeric())) {
            return Err("bad approval code".into());
        }
        self.call(&[pack.into(), step.to_string(), action.as_str().into()], code)
    }

    /// "I can still connect."
    pub fn confirm(&self, pack: &str, step: u32) -> Result<Reply, String> {
        if !plain(pack) {
            return Err("bad pack".into());
        }
        self.call(&["confirm".into(), pack.into(), step.to_string()], None)
    }

    /// JSON: where the pack stands.
    pub fn status(&self, pack: &str) -> Result<String, String> {
        if !plain(pack) {
            return Err("bad pack".into());
        }
        let r = self.call(&["status".into(), pack.into()], None)?;
        if r.code == 0 { Ok(r.stdout) } else { Err(r.stderr) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// A fake `sudo` that records its arguments and stdin, then answers.
    fn fake(dir: &std::path::Path) -> Client {
        let p = dir.join("sudo");
        std::fs::write(&p, format!("#!/bin/sh\nprintf '%s\\n' \"$*\" > {d}/args\ncat > {d}/stdin\necho CODE123\n", d = dir.display())).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        Client { sudo: p, bin: PathBuf::from(BIN_PATH) }
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("packrun-client-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn approve_and_run_use_exact_arguments_and_code_on_stdin() {
        let d = tmp("a");
        let c = fake(&d);
        assert_eq!(c.approve("server-basics", 4, Action::Run).unwrap(), "CODE123");
        assert_eq!(std::fs::read_to_string(d.join("args")).unwrap().trim(), format!("-n {BIN_PATH} approve server-basics 4 run"));
        c.step("server-basics", 4, Action::Run, Some("ABC234")).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("args")).unwrap().trim(), format!("-n {BIN_PATH} server-basics 4 run"));
        assert_eq!(std::fs::read_to_string(d.join("stdin")).unwrap().trim(), "ABC234");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn bad_input_never_reaches_sudo() {
        let d = tmp("b");
        let c = fake(&d);
        assert!(c.step("a b", 1, Action::Run, None).is_err());
        assert!(c.step("x;rm", 1, Action::Run, None).is_err());
        assert!(c.step("x", 1, Action::Run, Some("a b")).is_err());
        assert!(c.approve("x", 1, Action::Check).is_err());
        assert!(c.status("../x").is_err());
        assert!(!d.join("args").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
