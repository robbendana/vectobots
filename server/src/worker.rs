//! Unprivileged Linux worker process isolation (`BOT_WORKER_USER`).
//! When unset, commands run as the current user (keeping CI and local dev tests frictionless).
//! When set, resolves UID/GID/home fail-closed, drops supplementary groups and sets PR_SET_NO_NEW_PRIVS.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerSpec {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
    pub home: PathBuf,
}

/// Resolves `BOT_WORKER_USER`. `Ok(None)` when unset or empty; `Err` (fail-closed) when
/// set to an unknown user, `root` (`uid == 0`), or an unsupported OS.
pub fn configured() -> Result<Option<WorkerSpec>, String> {
    let raw = match std::env::var("BOT_WORKER_USER") {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    let name = raw.trim();
    if name.is_empty() {
        return Ok(None);
    }
    lookup_user(name).map(Some)
}

#[cfg(unix)]
fn lookup_user(name: &str) -> Result<WorkerSpec, String> {
    use std::ffi::{CStr, CString};
    if name.contains('\0') {
        return Err("Invalid BOT_WORKER_USER name.".into());
    }
    let cname = CString::new(name).map_err(|_| "Invalid BOT_WORKER_USER name.".to_string())?;
    let mut pwd = unsafe { std::mem::zeroed::<libc::passwd>() };
    let mut buf = vec![0u8; 4096];
    let mut res: *mut libc::passwd = std::ptr::null_mut();
    let rc = unsafe {
        libc::getpwnam_r(
            cname.as_ptr(),
            &mut pwd,
            buf.as_mut_ptr() as *mut libc::c_char,
            buf.len(),
            &mut res,
        )
    };
    if rc != 0 || res.is_null() {
        return Err(format!("BOT_WORKER_USER '{name}' was not found on this system."));
    }
    if pwd.pw_uid == 0 {
        return Err("BOT_WORKER_USER must not resolve to root (uid 0).".into());
    }
    let dir_c = if pwd.pw_dir.is_null() {
        return Err(format!("BOT_WORKER_USER '{name}' has no home directory."));
    } else {
        unsafe { CStr::from_ptr(pwd.pw_dir) }
    };
    let home = PathBuf::from(dir_c.to_string_lossy().as_ref());
    if home.as_os_str().is_empty() {
        return Err(format!("BOT_WORKER_USER '{name}' has an empty home directory."));
    }
    Ok(WorkerSpec {
        name: name.to_string(),
        uid: pwd.pw_uid,
        gid: pwd.pw_gid,
        home,
    })
}

#[cfg(not(unix))]
fn lookup_user(name: &str) -> Result<WorkerSpec, String> {
    Err(format!("BOT_WORKER_USER ('{name}') is only supported on Unix hosts."))
}

#[cfg(unix)]
unsafe fn drop_privileges() -> std::io::Result<()> {
    if unsafe { libc::setgroups(0, std::ptr::null()) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    #[cfg(target_os = "linux")]
    if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Applies UID/GID/home isolation to a `tokio::process::Command`.
#[cfg(unix)]
pub fn apply_tokio(cmd: &mut tokio::process::Command, spec: &WorkerSpec, set_home: bool) {
    cmd.uid(spec.uid).gid(spec.gid);
    cmd.env("USER", &spec.name).env("LOGNAME", &spec.name);
    if set_home {
        cmd.env("HOME", &spec.home);
    }
    unsafe {
        cmd.pre_exec(|| drop_privileges());
    }
}

#[cfg(not(unix))]
pub fn apply_tokio(_cmd: &mut tokio::process::Command, _spec: &WorkerSpec, _set_home: bool) {}

/// Applies UID/GID/home isolation to a `std::process::Command`.
#[allow(dead_code)]
#[cfg(unix)]
pub fn apply_std(cmd: &mut std::process::Command, spec: &WorkerSpec, set_home: bool) {
    use std::os::unix::process::CommandExt;
    cmd.uid(spec.uid).gid(spec.gid);
    cmd.env("USER", &spec.name).env("LOGNAME", &spec.name);
    if set_home {
        cmd.env("HOME", &spec.home);
    }
    unsafe {
        cmd.pre_exec(|| drop_privileges());
    }
}

#[cfg(not(unix))]
pub fn apply_std(_cmd: &mut std::process::Command, _spec: &WorkerSpec, _set_home: bool) {}

/// Maps a symbolic signal name (`"TERM"`, `"KILL"`, `"INT"`) to its Unix signal number.
#[cfg(unix)]
pub fn signal_num(signal: &str) -> Option<i32> {
    match signal.trim().to_ascii_uppercase().as_str() {
        "TERM" | "SIGTERM" => Some(libc::SIGTERM),
        "KILL" | "SIGKILL" => Some(libc::SIGKILL),
        "INT" | "SIGINT" => Some(libc::SIGINT),
        _ => None,
    }
}

/// Sends `signal` to process group `pid` directly via `libc::kill(-(pid), sig)`.
#[cfg(unix)]
pub fn kill_group(pid: u32, signal: &str) {
    if pid == 0 {
        return;
    }
    if let Some(sig) = signal_num(signal)
        && let Ok(pgid) = i32::try_from(pid)
    {
        unsafe {
            libc::kill(-pgid, sig);
        }
    }
}

#[cfg(not(unix))]
pub fn kill_group(pid: u32, signal: &str) {
    let _ = std::process::Command::new("kill")
        .args([format!("-{signal}"), "--".into(), format!("-{pid}")])
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(unix)]
fn chgrp_and_mode(path: &Path, gid: u32, mode: u32) {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    if let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) {
        unsafe {
            libc::chown(cpath.as_ptr(), u32::MAX, gid);
        }
    }
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}

/// When `BOT_WORKER_USER` is set, ensures `path` is group-owned by the worker group and
/// writable (`0o2770` for directories, `0o660` for files).
pub fn share_with_worker(path: &Path, is_dir: bool) {
    #[cfg(unix)]
    if let Ok(Some(spec)) = configured() {
        let mode = if is_dir { 0o2770 } else { 0o660 };
        chgrp_and_mode(path, spec.gid, mode);
    }
    #[cfg(not(unix))]
    let _ = (path, is_dir);
}

/// When `BOT_WORKER_USER` is set, sets `path` to group-read-only (`0o640`) for the worker group.
pub fn chmod_group_readable(path: &Path) {
    #[cfg(unix)]
    if let Ok(Some(spec)) = configured() {
        chgrp_and_mode(path, spec.gid, 0o640);
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn unset_or_blank_returns_none() {
        let _g = ENV_LOCK.lock().unwrap();
        let prev = std::env::var_os("BOT_WORKER_USER");
        unsafe { std::env::remove_var("BOT_WORKER_USER") };
        assert_eq!(configured().unwrap(), None);
        unsafe { std::env::set_var("BOT_WORKER_USER", "   ") };
        assert_eq!(configured().unwrap(), None);
        match prev {
            Some(v) => unsafe { std::env::set_var("BOT_WORKER_USER", v) },
            None => unsafe { std::env::remove_var("BOT_WORKER_USER") },
        }
    }

    #[test]
    fn unknown_and_root_fail_closed() {
        let _g = ENV_LOCK.lock().unwrap();
        let prev = std::env::var_os("BOT_WORKER_USER");
        unsafe { std::env::set_var("BOT_WORKER_USER", "nonexistent-superbot-worker-xyz") };
        assert!(configured().is_err());
        unsafe { std::env::set_var("BOT_WORKER_USER", "root") };
        assert!(configured().is_err());
        match prev {
            Some(v) => unsafe { std::env::set_var("BOT_WORKER_USER", v) },
            None => unsafe { std::env::remove_var("BOT_WORKER_USER") },
        }
    }

    #[cfg(unix)]
    #[test]
    fn signal_names_map_cleanly() {
        assert_eq!(signal_num("TERM"), Some(libc::SIGTERM));
        assert_eq!(signal_num("KILL"), Some(libc::SIGKILL));
        assert_eq!(signal_num("INT"), Some(libc::SIGINT));
        assert_eq!(signal_num("BOGUS"), None);
    }
}
