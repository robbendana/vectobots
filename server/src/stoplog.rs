//! A note for the next start about why botd stopped. A stop (a restart, an install) reaches botd as SIGTERM from systemd, which says
//! nothing about who asked. While the asking program (`systemctl restart`, `apt`, `needrestart`, an install script, a login) is
//! usually still running at that moment, this lists the few programs that start restarts, from /proc (Linux only), so the journal
//! shows them. Only a program's name, pid and parent are written, never its arguments.

use std::path::Path;

/// Programs that start or cause a restart. Nothing else is listed.
const WATCHED: [&str; 12] = ["systemctl", "service", "apt", "apt-get", "dpkg", "needrestart", "unattended-upgr", "botupdate", "sudo", "sshd", "install.sh", "update"];

/// One line: what was running when the stop arrived, with its parent. Empty when nothing watched was running.
pub fn who_was_running() -> String {
    #[cfg(target_os = "linux")]
    {
        let me = std::process::id();
        let mut found: Vec<String> = Vec::new();
        let Ok(dir) = std::fs::read_dir("/proc") else { return String::new() };
        for e in dir.flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
            if pid == me {
                continue;
            }
            let comm = std::fs::read_to_string(e.path().join("comm")).unwrap_or_default().trim().to_string();
            if !WATCHED.iter().any(|w| comm == *w || comm.starts_with(w)) {
                continue;
            }
            // Only the program's name, never its arguments: a short password typed after `-p` would pass a secret filter.
            let ppid = std::fs::read_to_string(e.path().join("stat")).ok().and_then(|s| s.rsplit_once(')').and_then(|(_, rest)| rest.split_whitespace().nth(1).and_then(|p| p.parse::<u32>().ok())));
            let parent = ppid.map(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).unwrap_or_default().trim().to_string()).filter(|c| !c.is_empty()).map(|c| format!(" (started by {c})")).unwrap_or_default();
            found.push(format!("{comm} (pid {pid}){parent}"));
            if found.len() >= 8 {
                break;
            }
        }
        found.join(" | ")
    }
    #[cfg(not(target_os = "linux"))]
    {
        String::new()
    }
}

/// Called when SIGTERM or SIGINT arrives: prints the line and keeps it for the next start.
pub fn record_stop(data_dir: &Path, signal: &str, up_secs: u64) {
    let who = who_was_running();
    let line = format!("Stop asked ({signal}) after {up_secs} s up. Running at that moment: {}", if who.is_empty() { "none of the programs that start restarts".to_string() } else { who });
    println!("{line}");
    let _ = std::fs::write(data_dir.join("last-stop.txt"), format!("{} {line}\n", crate::db::now()));
}

/// Called at start: prints how the last run ended, from the note `record_stop` left (none means it did not end with a stop: a crash or a kill).
pub fn say_last_stop(data_dir: &Path) {
    let file = data_dir.join("last-stop.txt");
    match std::fs::read_to_string(&file) {
        Ok(t) => {
            println!("Last stop: {}", t.trim());
            let _ = std::fs::remove_file(&file);
        }
        Err(_) => println!("Last stop: no note (the last run did not end with a stop request: a crash or a kill)."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_is_written_read_once_and_cleared() {
        let d = std::env::temp_dir().join(format!("stoplog-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(&d).unwrap();
        record_stop(&d, "SIGTERM", 12);
        let t = std::fs::read_to_string(d.join("last-stop.txt")).unwrap();
        assert!(t.contains("Stop asked (SIGTERM) after 12 s up."), "{t}");
        say_last_stop(&d);
        assert!(!d.join("last-stop.txt").exists(), "read once");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_running_watched_program_is_listed_with_its_start_and_other_programs_are_not() {
        // A child named like one of the watched programs: `sleep` is not watched, a copy of it named `systemctl` is.
        let d = std::env::temp_dir().join(format!("stoplog-w-{}-{}", std::process::id(), crate::short_id()));
        std::fs::create_dir_all(&d).unwrap();
        let fake = d.join("systemctl");
        std::fs::copy("/bin/sleep", &fake).unwrap();
        let mut child = std::process::Command::new(&fake).arg("5").spawn().unwrap();
        let child_pid = child.id();
        let mut other = std::process::Command::new("/bin/sleep").arg("5").spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        let who = who_was_running();
        let _ = child.kill();
        let _ = other.kill();
        let _ = std::fs::remove_dir_all(&d);
        assert!(who.contains(&format!("systemctl (pid {}", child_pid)), "{who}");
        assert!(!who.contains("sleep (pid"), "{who}");
        assert!(!who.contains("systemctl: "), "arguments are never listed: {who}");
        assert!(!who.contains("sleep:"), "{who}");
    }
}
