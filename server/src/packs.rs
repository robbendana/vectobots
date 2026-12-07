//! Setup packs, for the app. A thin wrapper over the `packrun` crate, so the app and the root
//! helper read packs with the very same parser and checker. This module runs nothing by itself:
//! the app plans with `pack_plan`, then calls the helper through `helper()` (sudo, one fixed
//! step at a time, with a one-time approval code for steps that need an OK).
//! Plan: setup-packs plan; helper rules: setup-packs-admin-helper plan. Developer notes:
//! docs/packs.md. No route and no database change here.
#![allow(dead_code)]

pub use packrun::client::Client;
pub use packrun::{Kind, Level, Pack, Risk};

/// One pack card, as the app shows it before anything runs.
#[derive(Debug, Clone)]
pub struct PackInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub level: Level,
    pub needs: String,
    pub time: String,
    pub disk: String,
    pub cost: String,
    pub upkeep: String,
    pub steps: usize,
}

/// One step of a plan: what the person is told, and whether it will stop and ask.
#[derive(Debug, Clone)]
pub struct PlanStep {
    pub number: u32,
    pub title: String,
    pub risk: Risk,
    pub kind: Kind,
    /// The sentence shown to the person.
    pub ask: String,
    /// True when the step stops and asks for an Allow tap (and a one-time code).
    pub needs_ok: bool,
    /// True when the person does it by hand and the helper only checks.
    pub by_hand: bool,
    /// Minutes the person has to confirm "I can still connect", for firewall and login steps.
    pub confirm_minutes: Option<u64>,
    /// The exact commands, for "Show exactly what will run".
    pub run: Option<String>,
    pub undo: Option<String>,
}

/// The plan screen: what will change, how long, disk, cost, and which steps ask.
#[derive(Debug, Clone)]
pub struct PackPlan {
    pub info: PackInfo,
    pub intro: String,
    pub steps: Vec<PlanStep>,
    pub asks_count: usize,
}

fn info(p: &Pack) -> PackInfo {
    PackInfo {
        id: p.id.clone(),
        name: p.name.clone(),
        version: p.version.clone(),
        level: p.level,
        needs: p.needs.clone(),
        time: p.time.clone(),
        disk: p.disk.clone(),
        cost: p.cost.clone(),
        upkeep: p.upkeep.clone(),
        steps: p.steps.len(),
    }
}

/// Every shipped pack, for the Packs page.
pub fn list() -> Vec<PackInfo> {
    packrun::all_packs().map(|v| v.iter().map(info).collect()).unwrap_or_default()
}

/// Check every shipped pack. Returns (pack id, problems) for each one that fails. Empty is good.
pub fn check_all() -> Vec<(String, Vec<String>)> {
    packrun::check_all()
}

/// The plan for one pack, or None if there is no such pack (or it fails its own checks).
pub fn pack_plan(name: &str) -> Option<PackPlan> {
    let p = packrun::find(name)?;
    let steps: Vec<PlanStep> = p
        .steps
        .iter()
        .map(|s| PlanStep {
            number: s.number,
            title: s.title.clone(),
            risk: s.risk,
            kind: s.kind,
            ask: s.ask.clone(),
            needs_ok: s.risk == Risk::NeedsOk,
            by_hand: s.risk == Risk::NeverAutomatic,
            confirm_minutes: s.confirm_within.map(|c| c / 60),
            run: s.run.clone(),
            undo: s.undo.clone(),
        })
        .collect();
    let asks_count = steps.iter().filter(|s| s.needs_ok || s.by_hand).count();
    Some(PackPlan { info: info(&p), intro: p.intro.clone(), steps, asks_count })
}

/// The pack as text to paste into another AI, with the honest note on top.
pub fn paste_text(name: &str) -> Option<String> {
    packrun::paste_text(name)
}

/// The helper, called through sudo as the app's own limited user. Blocking: use `spawn_blocking`.
/// For a needs-ok step: `approve` when the person taps Allow, then `step` with the code.
pub fn helper() -> Client {
    Client::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shipped_pack_passes_the_checker() {
        let bad = check_all();
        assert!(bad.is_empty(), "{bad:#?}");
        assert_eq!(list().len(), 5);
    }

    #[test]
    fn plan_says_which_steps_ask() {
        let p = pack_plan("server-basics").unwrap();
        assert_eq!(p.info.level, Level::Free);
        assert_eq!(p.steps.len(), 7);
        let fw = p.steps.iter().find(|s| s.confirm_minutes.is_some()).unwrap();
        assert_eq!(fw.confirm_minutes, Some(5));
        assert!(fw.needs_ok);
        assert!(p.steps.iter().any(|s| s.by_hand));
        assert_eq!(p.asks_count, 5);
        assert!(pack_plan("nope").is_none());
    }

    #[test]
    fn the_member_pack_is_marked() {
        assert_eq!(pack_plan("desktop").unwrap().info.level, Level::Member);
    }
}
