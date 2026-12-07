//! Setting the helper up once so it is always there: a copy in its own folder, started hidden at every Windows sign-in,
//! restarted if it stops. Nothing here needs administrator rights (it is the user's own startup task).

use std::path::PathBuf;

pub const TASK: &str = "VectoBots Helper";

/// `%LOCALAPPDATA%\VectoBots\Helper`
pub fn dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"))).unwrap_or_else(|| PathBuf::from(".")).join("VectoBots").join("Helper")
}

pub fn exe_path() -> PathBuf {
    dir().join("laptop-helper.exe")
}

/// Is this process the installed copy (the only one that may replace itself)?
pub fn is_installed_copy() -> bool {
    std::env::current_exe().ok().is_some_and(|p| same(&p, &exe_path()))
}

fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// A setup file is the helper with `\nVECTOBOTS-SETUP:<server>|<code>\n` added at its end. Returns (server, code) when this program has it.
pub fn embedded_setup() -> Option<(String, String)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(std::env::current_exe().ok()?).ok()?;
    let len = f.metadata().ok()?.len();
    let n = len.min(600);
    f.seek(SeekFrom::Start(len - n)).ok()?;
    let mut tail = Vec::new();
    f.take(n).read_to_end(&mut tail).ok()?;
    parse_trailer(&tail)
}

pub fn parse_trailer(tail: &[u8]) -> Option<(String, String)> {
    let text = String::from_utf8_lossy(tail);
    let at = text.rfind("\nVECTOBOTS-SETUP:")?;
    let rest = text[at + "\nVECTOBOTS-SETUP:".len()..].trim_end_matches(['\n', '\r']);
    let (server, code) = rest.split_once('|')?;
    (!server.is_empty() && !code.is_empty() && !code.contains('\n')).then(|| (server.to_string(), code.to_string()))
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The startup task: at this user's sign-in, hidden, no time limit, not stopped on battery, restarted every minute if it fails.
pub fn task_xml(exe: &str, user: &str) -> String {
    let (exe, user) = (xml_escape(exe), xml_escape(user));
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Lets the Bots you chose use this computer. Starts by itself when you sign in.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <Hidden>true</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <RestartOnFailure><Interval>PT1M</Interval><Count>999</Count></RestartOnFailure>
  </Settings>
  <Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>run --background</Arguments></Exec></Actions>
</Task>
"#
    )
}

#[cfg(windows)]
mod real {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED: u32 = 0x0000_0008;

    fn quiet(cmd: &str) -> Command {
        let mut c = Command::new(cmd);
        c.creation_flags(NO_WINDOW);
        c
    }

    /// Starts the installed helper hidden and leaves it running on its own.
    pub fn start_background(exe: &std::path::Path) -> Result<(), String> {
        Command::new(exe).args(["run", "--background"]).creation_flags(NO_WINDOW | DETACHED).spawn().map(|_| ()).map_err(|e| format!("Couldn't start the helper: {e}"))
    }

    /// Copies this program into the helper folder (moving an older copy aside, even while it runs) and registers the startup task.
    /// Returns a plain sentence for what was done.
    pub fn setup() -> Result<String, String> {
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        let target = exe_path();
        std::fs::create_dir_all(dir()).map_err(|e| format!("Couldn't make {}: {e}", dir().display()))?;
        if !same(&me, &target) {
            // An older helper may be running from the target: ask it to go, then move its file aside (a running file can be renamed).
            let _ = quiet("taskkill").args(["/F", "/IM", "laptop-helper.exe"]).status();
            std::thread::sleep(std::time::Duration::from_millis(800));
            let old = target.with_extension("old");
            let _ = std::fs::remove_file(&old);
            if target.exists() {
                let _ = std::fs::rename(&target, &old);
            }
            std::fs::copy(&me, &target).map_err(|e| format!("Couldn't copy the helper: {e}"))?;
        }
        let user = format!("{}\\{}", std::env::var("USERDOMAIN").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default());
        let xml = task_xml(&target.display().to_string(), &user);
        let file = std::env::temp_dir().join("vectobots-helper-task.xml");
        // Task Scheduler wants UTF-16 with a byte order mark.
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(xml.encode_utf16().flat_map(|u| u.to_le_bytes()));
        std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
        let made = quiet("schtasks").args(["/Create", "/F", "/TN", TASK, "/XML"]).arg(&file).status().is_ok_and(|s| s.success());
        let _ = std::fs::remove_file(&file);
        let how = if made {
            "starts by itself when you sign in to Windows"
        } else {
            // Fallback: the per-user Run list. Same effect, no restart if it stops.
            let cmd = format!("\"{}\" run --background", target.display());
            let ok = quiet("reg").args(["add", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "VectoBotsHelper", "/t", "REG_SZ", "/d", &cmd, "/f"]).status().is_ok_and(|s| s.success());
            if !ok {
                return Err("Couldn't set the helper to start when you sign in.".into());
            }
            "starts by itself when you sign in to Windows (without automatic restart)"
        };
        start_background(&target)?;
        Ok(format!("The helper is set up and {how}."))
    }

    pub fn remove() -> String {
        let _ = quiet("schtasks").args(["/Delete", "/F", "/TN", TASK]).status();
        let _ = quiet("reg").args(["delete", r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "/v", "VectoBotsHelper", "/f"]).status();
        let _ = quiet("taskkill").args(["/F", "/IM", "laptop-helper.exe"]).status();
        "The helper no longer starts by itself and has been stopped. Its folder is left in place.".into()
    }

    /// Replaces the installed file with `bytes`, starts the new one and ends this process.
    pub fn swap_and_restart(bytes: &[u8]) -> Result<(), String> {
        let exe = exe_path();
        let new = exe.with_extension("new");
        let old = exe.with_extension("old");
        std::fs::write(&new, bytes).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&old);
        std::fs::rename(&exe, &old).map_err(|e| e.to_string())?;
        if let Err(e) = std::fs::rename(&new, &exe) {
            let _ = std::fs::rename(&old, &exe); // put the working one back
            return Err(e.to_string());
        }
        start_background(&exe)?;
        std::process::exit(0);
    }
}
#[cfg(windows)]
pub use real::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setup_file_carries_its_server_and_code() {
        let mut f = vec![1u8; 300];
        f.extend_from_slice(b"\nVECTOBOTS-SETUP:https://a.example|ABCD-2345\n");
        assert_eq!(parse_trailer(&f), Some(("https://a.example".into(), "ABCD-2345".into())));
        assert_eq!(parse_trailer(&[1u8; 300]), None);
    }

    #[test]
    fn the_startup_task_is_hidden_unlimited_and_restarts() {
        let x = task_xml(r"C:\Users\Ana & Co\AppData\Local\VectoBots\Helper\laptop-helper.exe", r"PC\ana");
        assert!(x.contains("<LogonTrigger>") && x.contains("<Hidden>true</Hidden>") && x.contains("PT0S") && x.contains("<RestartOnFailure>"));
        assert!(x.contains("LeastPrivilege"), "never asks for administrator rights");
        assert!(x.contains("Ana &amp; Co"), "paths are escaped");
        assert!(x.contains("<Arguments>run --background</Arguments>"));
    }
}
