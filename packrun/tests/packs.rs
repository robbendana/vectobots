//! The shipped packs must pass the checker, and say what the plan says they say.

use packrun::{Kind, Level, Risk};
use std::process::Command;

#[test]
fn every_shipped_pack_passes_the_checker() {
    let bad = packrun::check_all();
    assert!(bad.is_empty(), "{bad:#?}");
    assert_eq!(packrun::PACKS.len(), 5);
}

#[test]
fn the_compiled_in_packs_are_the_files_in_deploy_packs() {
    let dir = format!("{}/../deploy/packs", env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().trim_end_matches(".md").to_string())
        .collect();
    files.sort();
    let mut ids: Vec<String> = packrun::PACKS.iter().map(|(i, _)| i.to_string()).collect();
    ids.sort();
    assert_eq!(files, ids, "every file in deploy/packs must be compiled in, and the other way round");
    for (id, text) in packrun::PACKS {
        assert_eq!(&std::fs::read_to_string(format!("{dir}/{id}.md")).unwrap(), text);
    }
}

#[test]
fn levels_match_the_plan() {
    let lv = |id: &str| packrun::find(id).unwrap().level;
    assert_eq!(lv("server-basics"), Level::Free);
    assert_eq!(lv("memory-lite"), Level::Free);
    assert_eq!(lv("knowledge-work"), Level::Free);
    assert_eq!(lv("server-care"), Level::Free);
    assert_eq!(lv("desktop"), Level::Member);
}

#[test]
fn server_basics_does_what_the_brief_says() {
    let p = packrun::find("server-basics").unwrap();
    let all: String = p.steps.iter().filter_map(|s| s.run.clone()).collect::<Vec<_>>().join("\n");
    for w in ["ufw allow 22/tcp", "ufw allow 80/tcp", "ufw allow 443/tcp", "ufw default deny incoming", "fail2ban", "unattended-upgrades", "tail -n +8"] {
        assert!(all.contains(w), "missing {w}");
    }
    // Password login off is never automatic, and has no command of its own.
    let pw = p.steps.iter().find(|s| s.title.contains("password login")).unwrap();
    assert_eq!(pw.risk, Risk::NeverAutomatic);
    assert!(pw.run.is_none());
    // The firewall step has the lock-out guard.
    let fw = p.steps.iter().find(|s| s.title.contains("Close unused doors")).unwrap();
    assert_eq!(fw.risk, Risk::NeedsOk);
    assert_eq!(fw.confirm_within, Some(300));
}

#[test]
fn server_care_audit_steps_only_look_and_cleanup_steps_ask() {
    let p = packrun::find("server-care").unwrap();
    let audits: Vec<_> = p.steps.iter().filter(|s| s.kind == Kind::Audit).collect();
    let cleanups: Vec<_> = p.steps.iter().filter(|s| s.kind == Kind::Cleanup).collect();
    assert_eq!(audits.len(), 9);
    assert_eq!(cleanups.len(), 3);
    assert!(audits.iter().all(|s| s.risk == Risk::Safe && s.undo.is_none()));
    assert!(cleanups.iter().all(|s| s.risk == Risk::NeedsOk));
    assert!(cleanups.iter().all(|s| s.ask.contains("do not come back")));
}

#[test]
fn desktop_wraps_the_existing_installer() {
    let p = packrun::find("desktop").unwrap();
    assert!(p.steps.iter().any(|s| s.run.as_deref().is_some_and(|r| r.contains("install-computer.sh"))));
    assert!(std::path::Path::new(&format!("{}/../deploy/install-computer.sh", env!("CARGO_MANIFEST_DIR"))).exists());
}

#[test]
fn ask_lines_are_short_plain_and_free_of_private_details() {
    for (id, text) in packrun::PACKS {
        let p = packrun::find(id).unwrap();
        for s in &p.steps {
            assert!(s.ask.len() <= 400, "{id} step {}: ask too long", s.number);
        }
        let low = text.to_lowercase();
        assert!(!low.contains(&["gr", "ok"].concat()), "{id}"); // the product never uses that name
        assert!(!text.contains("/Users/"), "{id}");
        // No real addresses or domains: only placeholders.
        assert!(!regex_like_ip(text), "{id} has something that looks like an IP address");
        assert!(p.intro.to_lowercase().contains("estimate"), "{id}");
    }
}

fn regex_like_ip(t: &str) -> bool {
    t.split(|c: char| !(c.is_ascii_digit() || c == '.')).any(|w| {
        let parts: Vec<&str> = w.split('.').collect();
        parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u16>().is_ok_and(|n| n <= 255))
    })
}

/// Every command text in every pack must at least be valid shell.
#[test]
fn every_command_text_is_valid_shell() {
    if !std::path::Path::new("/bin/bash").exists() {
        return;
    }
    for (id, _) in packrun::PACKS {
        let p = packrun::find(id).unwrap();
        for s in &p.steps {
            for (what, text) in [("run", &s.run), ("check", &s.check), ("undo", &s.undo)] {
                let Some(text) = text else { continue };
                let out = Command::new("/bin/bash").arg("-n").arg("-c").arg(format!("set -eu\n{text}\n")).output().unwrap();
                assert!(out.status.success(), "{id} step {} {what}: {}", s.number, String::from_utf8_lossy(&out.stderr));
            }
        }
    }
}

#[test]
fn the_paste_fallback_has_the_honest_note() {
    let t = packrun::paste_text("memory-lite").unwrap();
    assert!(t.starts_with("Follow this one step at a time."));
    assert!(t.contains("no automatic undo"));
    assert!(t.contains("## Step 1:"));
}

#[test]
fn list_json_lists_all_five() {
    let j = packrun::list_json().unwrap();
    for id in ["server-basics", "memory-lite", "knowledge-work", "desktop", "server-care"] {
        assert!(j.contains(&format!("\"id\":\"{id}\"")), "{id}");
    }
    assert!(j.contains("\"level\":\"member\""));
}
