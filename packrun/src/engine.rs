//! The helper's rules (admin helper plan, "Rules the helper enforces itself").
//!
//! Everything here assumes the caller already checked it is root. The engine takes a pack id, a
//! step number and an action. It never takes command text: the text comes from the shipped
//! pack and is checked again before every action.

use crate::pack::{self, Kind, Pack, Risk, Step};
use crate::protect;
use crate::runner::{Outcome, Runner, ShellRun};
use crate::sys::{iso, json_str, now, os_supported, random_code};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Where the root-owned helper is installed.
pub const BIN_PATH: &str = "/opt/superbot/bin/packrun";
/// A one-time approval code is good for 10 minutes, for one step and one action.
pub const APPROVAL_SECS: u64 = 600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Run,
    Check,
    Undo,
    Skip,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Run => "run",
            Action::Check => "check",
            Action::Undo => "undo",
            Action::Skip => "skip",
        }
    }
    pub fn parse(s: &str) -> Option<Action> {
        Some(match s {
            "run" => Action::Run,
            "check" => Action::Check,
            "undo" => Action::Undo,
            "skip" => Action::Skip,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Ok,
    Refused,
    RunFailed,
    CheckFailed,
    TimedOut,
}

impl Verdict {
    /// The exit code `packrun` ends with.
    pub fn exit_code(self) -> i32 {
        match self {
            Verdict::Ok => 0,
            Verdict::Refused => 1,
            Verdict::RunFailed => 2,
            Verdict::CheckFailed => 3,
            Verdict::TimedOut => 4,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Report {
    pub verdict: Verdict,
    /// One plain sentence for the person.
    pub message: String,
    /// What the step printed (for audit steps, the JSON the app shows).
    pub output: String,
}

impl Report {
    fn refused(m: impl Into<String>) -> Report {
        Report { verdict: Verdict::Refused, message: m.into(), output: String::new() }
    }
    fn ok(m: impl Into<String>, output: String) -> Report {
        Report { verdict: Verdict::Ok, message: m.into(), output }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Done,
    Skipped,
    Failed,
    Awaiting,
    Undone,
    /// A repeatable (audit or cleanup) step that has run.
    Ran,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Done => "done",
            Status::Skipped => "skipped",
            Status::Failed => "failed",
            Status::Awaiting => "awaiting-confirm",
            Status::Undone => "undone",
            Status::Ran => "ran",
        }
    }
    fn parse(s: &str) -> Option<Status> {
        Some(match s {
            "done" => Status::Done,
            "skipped" => Status::Skipped,
            "failed" => Status::Failed,
            "awaiting-confirm" => Status::Awaiting,
            "undone" => Status::Undone,
            "ran" => Status::Ran,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StepState {
    pub status: Status,
    pub at: u64,
    pub deadline: u64,
}

/// Every path the helper uses, under one root. The real root is "/".
#[derive(Debug, Clone)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    pub fn system() -> Paths {
        Paths { root: PathBuf::from("/") }
    }
    /// Test use: every path moves under `root`.
    pub fn under(root: &Path) -> Paths {
        Paths { root: root.to_path_buf() }
    }
    pub fn p(&self, abs: &str) -> PathBuf {
        self.root.join(abs.trim_start_matches('/'))
    }
    pub fn state_dir(&self) -> PathBuf { self.p("/var/lib/vectobots/pack-state") }
    pub fn backups_dir(&self) -> PathBuf { self.p("/var/lib/vectobots/pack-backups") }
    pub fn results_dir(&self) -> PathBuf { self.p("/var/lib/vectobots/pack-results") }
    pub fn approvals_dir(&self) -> PathBuf { self.p("/var/lib/vectobots/pack-approvals") }
    pub fn log_file(&self) -> PathBuf { self.p("/var/log/vectobots/packs.log") }
    pub fn lock_file(&self) -> PathBuf { self.p("/run/vectobots-packrun.lock") }
    pub fn os_release(&self) -> PathBuf { self.p("/etc/os-release") }
}

pub struct Engine<R: Runner> {
    pub paths: Paths,
    pub runner: R,
    /// (id, text) of every pack. The real list is `crate::PACKS`.
    pub packs: Vec<(String, String)>,
    pub now: Box<dyn Fn() -> u64>,
    /// Who asked, for the log (the user behind `sudo`).
    pub caller: String,
}

fn hash_code(label: &str, code: &str) -> String {
    let mut h = Sha256::new();
    h.update(label.as_bytes());
    h.update([0]);
    h.update(code.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn timer_unit(pack: &str, step: u32) -> String {
    format!("vb-packrun-{pack}-{step}")
}

impl<R: Runner> Engine<R> {
    pub fn new(paths: Paths, runner: R) -> Engine<R> {
        let packs = crate::PACKS.iter().map(|(i, t)| (i.to_string(), t.to_string())).collect();
        Engine { paths, runner, packs, now: Box::new(now), caller: "unknown".into() }
    }

    // ---- logging ----------------------------------------------------------------------

    fn log(&self, line: &str) {
        let f = self.paths.log_file();
        if let Some(d) = f.parent() {
            let _ = fs::create_dir_all(d);
        }
        if let Ok(mut h) = fs::OpenOptions::new().create(true).append(true).open(&f) {
            let _ = writeln!(h, "{} {}", iso((self.now)()), line.replace('\n', " "));
        }
    }

    fn log_action(&self, pack: &str, step: &str, action: &str, result: &str) {
        self.log(&format!("pack={pack} step={step} action={action} by={} result={result}", self.caller));
    }

    // ---- packs, os, lock ----------------------------------------------------------------

    /// Find a pack, and check it again every time. A pack that fails its own rules does not run.
    fn load_pack(&self, id: &str) -> Result<Pack, String> {
        let (_, text) = self.packs.iter().find(|(i, _)| i == id).ok_or_else(|| format!("There is no pack called '{id}'."))?;
        pack::parse(id, text).map_err(|e| format!("This pack fails its own checks and will not run: {}", e.join(" ")))
    }

    fn check_os(&self) -> Result<(), String> {
        let t = fs::read_to_string(self.paths.os_release()).unwrap_or_default();
        os_supported(&t)
    }

    fn lock(&self) -> Result<fs::File, String> {
        let f = self.paths.lock_file();
        if let Some(d) = f.parent() {
            let _ = fs::create_dir_all(d);
        }
        let h = fs::OpenOptions::new().create(true).write(true).truncate(false).open(&f).map_err(|e| format!("cannot open the lock file: {e}"))?;
        h.try_lock().map_err(|_| "Another pack step is running. Wait until it finishes.".to_string())?;
        Ok(h)
    }

    // ---- state --------------------------------------------------------------------------

    fn state_file(&self, pack: &str) -> PathBuf {
        self.paths.state_dir().join(format!("{pack}.state"))
    }

    fn load_state(&self, pack: &str) -> BTreeMap<u32, StepState> {
        let mut m = BTreeMap::new();
        for l in fs::read_to_string(self.state_file(pack)).unwrap_or_default().lines() {
            let f: Vec<&str> = l.split_whitespace().collect();
            if let [n, s, at, dl] = f[..] {
                if let (Ok(n), Some(s), Ok(at), Ok(dl)) = (n.parse(), Status::parse(s), at.parse(), dl.parse()) {
                    m.insert(n, StepState { status: s, at, deadline: dl });
                }
            }
        }
        m
    }

    fn save_state(&self, pack: &str, st: &BTreeMap<u32, StepState>) -> Result<(), String> {
        let f = self.state_file(pack);
        fs::create_dir_all(f.parent().unwrap_or(Path::new("/"))).map_err(|e| format!("cannot save progress: {e}"))?;
        let text: String = st.iter().map(|(n, s)| format!("{n} {} {} {}\n", s.status.as_str(), s.at, s.deadline)).collect();
        let tmp = f.with_extension("tmp");
        fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, &f)).map_err(|e| format!("cannot save progress: {e}"))
    }

    fn set(&self, pack: &str, st: &mut BTreeMap<u32, StepState>, n: u32, status: Status, deadline: u64) -> Result<(), String> {
        st.insert(n, StepState { status, at: (self.now)(), deadline });
        self.save_state(pack, st)
    }

    // ---- approval codes -----------------------------------------------------------------

    fn approval_label(pack: &str, step: u32, action: Action) -> String {
        format!("{pack}:{step}:{}", action.as_str())
    }

    fn approval_file(&self, pack: &str, step: u32, action: Action) -> PathBuf {
        self.paths.approvals_dir().join(format!("{pack}-{step}-{}.approval", action.as_str()))
    }

    /// Does this action need a one-time code?
    pub fn needs_code(step: &Step, action: Action) -> bool {
        match action {
            Action::Run => step.risk == Risk::NeedsOk,
            Action::Undo => true,
            Action::Check | Action::Skip => false,
        }
    }

    /// Make a one-time code for one step and one action. Only the hash is stored.
    pub fn approve(&mut self, pack_id: &str, n: u32, action: Action) -> Result<String, String> {
        let r = self.approve_inner(pack_id, n, action);
        match &r {
            Ok(_) => self.log_action(pack_id, &n.to_string(), &format!("approve-{}", action.as_str()), "code made (valid 10 minutes, one use)"),
            Err(e) => self.log_action(pack_id, &n.to_string(), &format!("approve-{}", action.as_str()), &format!("refused: {e}")),
        }
        r
    }

    fn approve_inner(&mut self, pack_id: &str, n: u32, action: Action) -> Result<String, String> {
        let pack = self.load_pack(pack_id)?;
        let step = pack.step(n).ok_or("There is no such step.")?;
        if step.risk == Risk::NeverAutomatic {
            return Err("This step is never automatic. You do it by hand.".into());
        }
        if !Self::needs_code(step, action) {
            return Err("This action needs no approval code.".into());
        }
        self.check_os()?;
        let code = random_code()?;
        let expires = (self.now)() + APPROVAL_SECS;
        let f = self.approval_file(pack_id, n, action);
        fs::create_dir_all(f.parent().unwrap_or(Path::new("/"))).map_err(|e| format!("cannot store the code: {e}"))?;
        fs::write(&f, format!("{}\n{expires}\n", hash_code(&Self::approval_label(pack_id, n, action), &code)))
            .map_err(|e| format!("cannot store the code: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&f, fs::Permissions::from_mode(0o600));
        }
        Ok(code)
    }

    /// Use up a code. Any try burns the stored code, right or wrong.
    fn consume_code(&self, pack: &str, n: u32, action: Action, code: Option<&str>) -> Result<(), String> {
        let code = code.map(str::trim).filter(|c| !c.is_empty()).ok_or("This step needs a one-time approval code from the Allow tap.")?;
        let f = self.approval_file(pack, n, action);
        let stored = fs::read_to_string(&f).map_err(|_| "No approval is waiting for this step. Tap Allow again.".to_string())?;
        let _ = fs::remove_file(&f);
        let mut it = stored.lines();
        let (hash, expires) = (it.next().unwrap_or(""), it.next().and_then(|e| e.parse::<u64>().ok()).unwrap_or(0));
        if (self.now)() > expires {
            return Err("The approval has expired (10 minutes). Tap Allow again.".into());
        }
        if hash != hash_code(&Self::approval_label(pack, n, action), code) {
            return Err("The approval code does not match. Tap Allow again.".into());
        }
        Ok(())
    }

    // ---- the actions -------------------------------------------------------------------

    /// Run, check, undo or skip one step. Refusals come back as a Report with verdict Refused.
    pub fn act(&mut self, pack_id: &str, n: u32, action: Action, code: Option<&str>) -> Report {
        let r = self.act_inner(pack_id, n, action, code).unwrap_or_else(Report::refused);
        let result = match r.verdict {
            Verdict::Ok => format!("ok: {}", r.message),
            Verdict::Refused => format!("refused: {}", r.message),
            _ => format!("failed: {}", r.message),
        };
        self.log_action(pack_id, &n.to_string(), action.as_str(), &result);
        r
    }

    fn script(text: &str) -> String {
        format!("set -eu\n{text}\n")
    }

    fn shell(&mut self, pack: &Pack, step: &Step, label: &'static str, text: &str) -> Outcome {
        let paths = &self.paths;
        let env = vec![
            ("VB_PACK".to_string(), pack.id.clone()),
            ("VB_STEP".to_string(), step.number.to_string()),
            ("VB_RESULT_DIR".to_string(), paths.results_dir().join(&pack.id).display().to_string()),
            ("VB_BACKUP_DIR".to_string(), paths.backups_dir().join(&pack.id).join(step.number.to_string()).display().to_string()),
        ];
        let _ = fs::create_dir_all(paths.results_dir().join(&pack.id));
        let r = ShellRun {
            label,
            pack: pack.id.clone(),
            step: step.number,
            script: Self::script(text),
            env,
            timeout: Duration::from_secs(step.time_limit),
        };
        self.runner.shell(&r)
    }

    fn act_inner(&mut self, pack_id: &str, n: u32, action: Action, code: Option<&str>) -> Result<Report, String> {
        let pack = self.load_pack(pack_id)?;
        let step = pack.step(n).ok_or("There is no such step in this pack.")?.clone();
        self.check_os()?;
        let _lock = self.lock()?;
        let mut st = self.load_state(pack_id);
        let status = st.get(&n).map(|s| s.status);
        let repeatable = step.kind.repeatable();

        // Steps run in order: every earlier in-order step must be done or skipped.
        let earlier_ok = |st: &BTreeMap<u32, StepState>| -> Result<(), String> {
            for p in pack.steps.iter().filter(|p| p.number < n && !p.kind.repeatable()) {
                match st.get(&p.number).map(|s| s.status) {
                    Some(Status::Done) | Some(Status::Skipped) => {}
                    Some(Status::Awaiting) => {
                        return Err(format!("Step {} is waiting for you to confirm you can still connect. Confirm it first.", p.number));
                    }
                    Some(Status::Failed) => return Err(format!("Step {} failed. Try it again or undo it first.", p.number)),
                    _ => return Err(format!("Step {} is not done yet. Steps run in order.", p.number)),
                }
            }
            Ok(())
        };

        match action {
            Action::Run => {
                if step.risk == Risk::NeverAutomatic {
                    return Err("This step is never automatic. You do it by hand, and the check can then confirm it.".into());
                }
                if !repeatable {
                    earlier_ok(&st)?;
                    if matches!(status, Some(Status::Done) | Some(Status::Awaiting)) {
                        return Err("This step is already done. Undo it first to run it again.".into());
                    }
                }
                // Check the text again, right before running it.
                if step.kind == Kind::Cleanup {
                    self.cleanup_targets_ok(&step)?;
                }
                if Self::needs_code(&step, action) {
                    self.consume_code(pack_id, n, action, code)?;
                }
                self.backup_files(&pack, &step)?;
                let unit = timer_unit(pack_id, n);
                if let Some(secs) = step.confirm_within {
                    // The timer starts first. If it cannot start, nothing changes.
                    let args = vec![BIN_PATH.to_string(), "autoundo".into(), pack_id.to_string(), n.to_string()];
                    let _ = self.runner.timer_stop(&unit); // a timer left from a failed try
                    self.runner.timer_start(&unit, secs, &args).map_err(|e| format!("{e} Nothing was changed."))?;
                }
                let run = step.run.clone().ok_or("This step has no command.")?;
                let o = self.shell(&pack, &step, "run", &run);
                if !o.ok {
                    if !repeatable {
                        self.set(pack_id, &mut st, n, Status::Failed, 0)?;
                    }
                    let stop = if repeatable { "" } else { " The pack stopped here. You can undo it." };
                    let (verdict, message) = if o.timed_out {
                        (Verdict::TimedOut, format!("The step ran past its time limit ({} s) and was stopped.{stop}", step.time_limit))
                    } else {
                        (Verdict::RunFailed, format!("The step failed (exit {}).{stop} {}", o.code.map_or("?".into(), |c| c.to_string()), tail(&o.stderr)))
                    };
                    return Ok(Report { verdict, message, output: o.stdout });
                }
                if let Some(check) = step.check.clone() {
                    let c = self.shell(&pack, &step, "check", &check);
                    if !c.ok {
                        if !repeatable {
                            self.set(pack_id, &mut st, n, Status::Failed, 0)?;
                        }
                        return Ok(Report {
                            verdict: Verdict::CheckFailed,
                            message: format!(
                                "The step ran, but its check did not pass.{} {}",
                                if repeatable { "" } else { " The pack stopped here. You can undo it." },
                                tail(&c.stderr)
                            ),
                            output: o.stdout,
                        });
                    }
                }
                if let Some(secs) = step.confirm_within {
                    let deadline = (self.now)() + secs;
                    self.set(pack_id, &mut st, n, Status::Awaiting, deadline)?;
                    return Ok(Report::ok(
                        format!("Done. Confirm within {} minutes that you can still connect, or it switches back by itself.", secs / 60),
                        o.stdout,
                    ));
                }
                self.set(pack_id, &mut st, n, if repeatable { Status::Ran } else { Status::Done }, 0)?;
                Ok(Report::ok("Done, and the check passed.", o.stdout))
            }
            Action::Check => {
                let check = step.check.clone().ok_or("This step has no check.")?;
                let o = self.shell(&pack, &step, "check", &check);
                if !o.ok {
                    return Ok(Report { verdict: Verdict::CheckFailed, message: format!("The check did not pass. {}", tail(&o.stderr)), output: o.stdout });
                }
                if step.risk == Risk::NeverAutomatic && status != Some(Status::Done) {
                    earlier_ok(&st)?;
                    self.set(pack_id, &mut st, n, Status::Done, 0)?;
                }
                Ok(Report::ok("The check passed.", o.stdout))
            }
            Action::Skip => {
                if repeatable {
                    return Err("This step is not part of the order. There is nothing to skip.".into());
                }
                earlier_ok(&st)?;
                if matches!(status, Some(Status::Done) | Some(Status::Awaiting)) {
                    return Err("This step is already done.".into());
                }
                self.set(pack_id, &mut st, n, Status::Skipped, 0)?;
                Ok(Report::ok("Skipped.", String::new()))
            }
            Action::Undo => {
                if step.risk == Risk::NeverAutomatic {
                    return Err("This step is never automatic. You undo it by hand.".into());
                }
                if !repeatable {
                    if !matches!(status, Some(Status::Done) | Some(Status::Failed) | Some(Status::Awaiting)) {
                        return Err("Nothing to undo: this step has not been run.".into());
                    }
                    for p in pack.steps.iter().filter(|p| p.number > n && !p.kind.repeatable()) {
                        if matches!(st.get(&p.number).map(|s| s.status), Some(Status::Done) | Some(Status::Awaiting) | Some(Status::Failed)) {
                            return Err(format!("Undo step {} first. Steps are undone from the last one back.", p.number));
                        }
                    }
                }
                let Some(undo) = step.undo.clone() else {
                    if repeatable {
                        return Err("This step has no undo. Deleted files do not come back.".into());
                    }
                    self.consume_code(pack_id, n, action, code)?;
                    self.set(pack_id, &mut st, n, Status::Undone, 0)?;
                    return Ok(Report::ok("Nothing needed undoing for this step. It is marked as not done.", String::new()));
                };
                self.consume_code(pack_id, n, action, code)?;
                let o = self.shell(&pack, &step, "undo", &undo);
                if !o.ok {
                    return Ok(Report {
                        verdict: if o.timed_out { Verdict::TimedOut } else { Verdict::RunFailed },
                        message: format!("The undo did not finish. {}", tail(&o.stderr)),
                        output: o.stdout,
                    });
                }
                let _ = fs::remove_file(self.backup_marker(&pack, &step));
                if step.confirm_within.is_some() {
                    let _ = self.runner.timer_stop(&timer_unit(pack_id, n));
                }
                self.set(pack_id, &mut st, n, Status::Undone, 0)?;
                Ok(Report::ok("Undone.", o.stdout))
            }
        }
    }

    /// "I can still connect": keeps the change and cancels the safety timer.
    pub fn confirm(&mut self, pack_id: &str, n: u32) -> Report {
        let r = self.confirm_inner(pack_id, n).unwrap_or_else(Report::refused);
        self.log_action(pack_id, &n.to_string(), "confirm", &format!("{:?}: {}", r.verdict, r.message));
        r
    }

    fn confirm_inner(&mut self, pack_id: &str, n: u32) -> Result<Report, String> {
        let pack = self.load_pack(pack_id)?;
        let step = pack.step(n).ok_or("There is no such step in this pack.")?.clone();
        self.check_os()?;
        let _lock = self.lock()?;
        let mut st = self.load_state(pack_id);
        let s = st.get(&n).copied();
        if step.confirm_within.is_none() || s.map(|s| s.status) != Some(Status::Awaiting) {
            return Err("This step is not waiting for a confirmation.".into());
        }
        if (self.now)() > s.map_or(0, |s| s.deadline) {
            return Err("The time to confirm has passed. The change is being switched back.".into());
        }
        self.runner.timer_stop(&timer_unit(pack_id, n)).map_err(|e| format!("The step is fine but the safety timer would not stop: {e}"))?;
        self.set(pack_id, &mut st, n, Status::Done, 0)?;
        Ok(Report::ok("Confirmed. The change stays.", String::new()))
    }

    /// Called by the system timer, never by the app. Switches a lock-out step back if it was
    /// not confirmed. Needs no approval: the person approved the step that started the timer.
    pub fn autoundo(&mut self, pack_id: &str, n: u32) -> Report {
        let r = self.autoundo_inner(pack_id, n).unwrap_or_else(Report::refused);
        self.log_action(pack_id, &n.to_string(), "auto-undo", &format!("{:?}: {}", r.verdict, r.message));
        r
    }

    fn autoundo_inner(&mut self, pack_id: &str, n: u32) -> Result<Report, String> {
        let pack = self.load_pack(pack_id)?;
        let step = pack.step(n).ok_or("There is no such step in this pack.")?.clone();
        // No supported-system check here: switching back must always be able to happen.
        let mut waited = 0;
        let _lock = loop {
            match self.lock() {
                Ok(l) => break l,
                Err(e) if waited >= 120 => return Err(e),
                Err(_) => {
                    waited += 2;
                    std::thread::sleep(Duration::from_secs(2));
                }
            }
        };
        let mut st = self.load_state(pack_id);
        let status = st.get(&n).map(|s| s.status);
        if step.confirm_within.is_none() || !matches!(status, Some(Status::Awaiting) | Some(Status::Failed)) {
            return Ok(Report::ok("Nothing to switch back.", String::new()));
        }
        let undo = step.undo.clone().ok_or("This step has no undo to switch back with.")?;
        let o = self.shell(&pack, &step, "undo", &undo);
        if !o.ok {
            return Ok(Report { verdict: Verdict::RunFailed, message: format!("Switching back did not finish. {}", tail(&o.stderr)), output: o.stdout });
        }
        let _ = fs::remove_file(self.backup_marker(&pack, &step));
        self.set(pack_id, &mut st, n, Status::Undone, 0)?;
        Ok(Report::ok("Not confirmed in time, so the change was switched back.", o.stdout))
    }

    // ---- backups and the run-time cleanup guard ----------------------------------------

    fn backup_dir(&self, pack: &Pack, step: &Step) -> PathBuf {
        self.paths.backups_dir().join(&pack.id).join(step.number.to_string())
    }

    fn backup_marker(&self, pack: &Pack, step: &Step) -> PathBuf {
        self.backup_dir(pack, step).join(".complete")
    }

    /// Copy each settings file the step will touch. Kept on a retry, so the first copy (the
    /// untouched original) is never overwritten by a half-changed file.
    fn backup_files(&mut self, pack: &Pack, step: &Step) -> Result<(), String> {
        if step.backup.is_empty() || self.backup_marker(pack, step).exists() {
            return Ok(());
        }
        let dir = self.backup_dir(pack, step);
        fs::create_dir_all(&dir).map_err(|e| format!("cannot make the backup folder: {e}"))?;
        for f in &step.backup {
            let src = self.paths.p(f);
            if src.is_file() {
                let dst = dir.join(f.trim_start_matches('/'));
                fs::create_dir_all(dst.parent().unwrap_or(&dir)).map_err(|e| format!("cannot copy {f}: {e}"))?;
                fs::copy(&src, &dst).map_err(|e| format!("cannot copy {f} before changing it: {e}. Nothing was changed."))?;
                self.log_action(&pack.id, &step.number.to_string(), "backup", &format!("copied {f}"));
            } else {
                self.log_action(&pack.id, &step.number.to_string(), "backup", &format!("{f} does not exist yet"));
            }
        }
        fs::write(self.backup_marker(pack, step), "").map_err(|e| format!("cannot finish the backup: {e}"))
    }

    /// Run-time guard for cleanup steps: the fixed target folders must still be what they say.
    /// A symlink from a target into a protected place is refused.
    fn cleanup_targets_ok(&self, step: &Step) -> Result<(), String> {
        let text = step.run.clone().unwrap_or_default();
        if let Some(e) = protect::check_cleanup_text(&text, false).into_iter().next() {
            return Err(format!("Refused: {e}."));
        }
        for t in protect::targets_named(&text) {
            let real = fs::canonicalize(self.paths.p(&t)).map_err(|e| format!("Refused: cannot resolve the cleanup folder {t}: {e}"))?;
            let rel = real.strip_prefix(&self.paths.root).unwrap_or(&real).to_path_buf();
            let rel = format!("/{}", rel.display());
            if let Some(why) = protect::protected_reason(&rel) {
                return Err(format!("Refused: {t} points at a protected place ({why}): {rel}."));
            }
        }
        Ok(())
    }

    // ---- reports for the app -----------------------------------------------------------

    /// JSON: where a pack stands, step by step.
    pub fn status_json(&self, pack_id: &str) -> Result<String, String> {
        let pack = self.load_pack(pack_id)?;
        let st = self.load_state(pack_id);
        let mut steps = Vec::new();
        for s in &pack.steps {
            let e = st.get(&s.number);
            steps.push(format!(
                "{{\"step\":{},\"title\":{},\"risk\":{},\"kind\":{},\"status\":{},\"at\":{},\"confirm_deadline\":{}}}",
                s.number,
                json_str(&s.title),
                json_str(s.risk.as_str()),
                json_str(s.kind.as_str()),
                json_str(e.map_or("pending", |e| e.status.as_str())),
                e.map_or(0, |e| e.at),
                e.map_or(0, |e| e.deadline)
            ));
        }
        let ordered: Vec<&Step> = pack.steps.iter().filter(|s| !s.kind.repeatable()).collect();
        let stat = |s: &Step| st.get(&s.number).map(|e| e.status);
        let state = if ordered.iter().any(|s| stat(s) == Some(Status::Awaiting)) {
            "awaiting-confirm"
        } else if ordered.iter().any(|s| stat(s) == Some(Status::Failed)) {
            "failed"
        } else if !ordered.is_empty() && ordered.iter().all(|s| matches!(stat(s), Some(Status::Done) | Some(Status::Skipped))) {
            "done"
        } else if ordered.iter().any(|s| matches!(stat(s), Some(Status::Done) | Some(Status::Skipped))) {
            "paused"
        } else {
            "new"
        };
        Ok(format!("{{\"pack\":{},\"state\":{},\"steps\":[{}]}}", json_str(pack_id), json_str(state), steps.join(",")))
    }
}

/// The last few lines of a step's error text, for the one-sentence report.
fn tail(s: &str) -> String {
    let lines: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let last = lines[lines.len().saturating_sub(3)..].join(" ");
    let cut = last.len().saturating_sub(300);
    let start = (cut..=last.len()).find(|i| last.is_char_boundary(*i)).unwrap_or(0);
    last[start..].to_string()
}
