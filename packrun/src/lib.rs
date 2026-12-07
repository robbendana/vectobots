//! packrun: the setup pack format, its checker, and the root helper's rules.
//!
//! * `pack`      reads a pack file and refuses it unless it passes every rule.
//! * `protect`   the protected list and the fixed cleanup commands.
//! * `engine`    the helper: order, lock, approval codes, backups, timers, log.
//! * `runner`    runs the fixed text with a cleared environment (and a recorder for tests).
//! * `sudoers`   the one narrow sudoers file, written from the shipped packs.
//! * `client`    what the app calls to use the helper through `sudo`.
//!
//! The packs in `deploy/packs/*.md` are compiled into the binary. The root-owned program is the
//! single trusted thing: there is no separate hash list.

pub mod client;
pub mod engine;
pub mod pack;
pub mod protect;
pub mod runner;
mod scan;
pub mod sudoers;
pub mod sys;

pub use pack::{Kind, Level, Pack, Risk, Step};

/// Every shipped pack: (id, text). The id is the file name without `.md`.
pub const PACKS: &[(&str, &str)] = &[
    ("server-basics", include_str!("../../deploy/packs/server-basics.md")),
    ("memory-lite", include_str!("../../deploy/packs/memory-lite.md")),
    ("knowledge-work", include_str!("../../deploy/packs/knowledge-work.md")),
    ("desktop", include_str!("../../deploy/packs/desktop.md")),
    ("server-care", include_str!("../../deploy/packs/server-care.md")),
];

/// Read every shipped pack. Fails with the checker's sentences for the first bad pack.
pub fn all_packs() -> Result<Vec<Pack>, String> {
    let mut out = Vec::new();
    for (id, text) in PACKS {
        out.push(pack::parse(id, text).map_err(|e| format!("{id}: {}", e.join(" ")))?);
    }
    Ok(out)
}

/// Check every shipped pack. Returns (pack id, problems) for each one that fails.
pub fn check_all() -> Vec<(String, Vec<String>)> {
    let mut bad: Vec<(String, Vec<String>)> = PACKS
        .iter()
        .filter_map(|(id, text)| pack::parse(id, text).err().map(|e| (id.to_string(), e)))
        .collect();
    let mut seen = std::collections::HashSet::new();
    for (id, _) in PACKS {
        if !seen.insert(*id) {
            bad.push((id.to_string(), vec!["Two packs share the same id.".into()]));
        }
    }
    bad
}

pub fn find(id: &str) -> Option<Pack> {
    PACKS.iter().find(|(i, _)| *i == id).and_then(|(i, t)| pack::parse(i, t).ok())
}

/// The pack as plain text for pasting into another AI, with the honest note on top.
pub fn paste_text(id: &str) -> Option<String> {
    let (_, t) = PACKS.iter().find(|(i, _)| *i == id)?;
    Some(format!(
        "Follow this one step at a time. Ask me before any step marked needs-ok. Never run a never-automatic step: tell me how to do it myself. This copy has no automatic undo and no guard rails.\n\n{t}"
    ))
}

/// JSON list of the shipped packs (what `packrun list` prints).
pub fn list_json() -> Result<String, String> {
    use sys::json_str;
    let items: Vec<String> = all_packs()?
        .iter()
        .map(|p| {
            format!(
                "{{\"id\":{},\"name\":{},\"version\":{},\"level\":{},\"needs\":{},\"time\":{},\"disk\":{},\"cost\":{},\"upkeep\":{},\"steps\":{}}}",
                json_str(&p.id), json_str(&p.name), json_str(&p.version), json_str(p.level.as_str()), json_str(&p.needs),
                json_str(&p.time), json_str(&p.disk), json_str(&p.cost), json_str(&p.upkeep), p.steps.len()
            )
        })
        .collect();
    Ok(format!("[{}]", items.join(",")))
}
