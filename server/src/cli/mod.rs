//! `botctl` subcommands from feature modules. Each module has its own file here:
//! `pub const HELP` (lines for `botctl help`) and `run`, which returns None when the
//! arguments aren't its command. Shared by the `botctl` binary only.

pub mod artifacts;
pub mod bridge;
pub mod code;
pub mod drafts;
pub mod files;
pub mod groups;
pub mod guide;
pub mod huddles;
pub mod jobs;
pub mod lanes;
pub mod laptop;
pub mod live;
pub mod memory;
pub mod notes;
pub mod proactive;
pub mod rooms;
pub mod routines;
pub mod rules;
pub mod settings;
pub mod triggers;
pub mod usage;
pub mod waiting;
pub mod web;

/// Calls botd: `api(method, path, body)` returns the response body or an error message.
/// The Bot's token is added for you.
pub type Api<'a> = &'a dyn Fn(&str, &str, Option<String>) -> Result<String, String>;

type Runner = fn(&str, &[&str], Api) -> Option<Result<String, String>>;

const ALL: &[(&str, Runner)] = &[
    (lanes::HELP, lanes::run),
    (memory::HELP, memory::run),
    (notes::HELP, notes::run),
    (waiting::HELP, waiting::run),
    (rooms::HELP, rooms::run),
    (huddles::HELP, huddles::run),
    (groups::HELP, groups::run),
    (guide::HELP, guide::run),
    (jobs::HELP, jobs::run),
    (routines::HELP, routines::run),
    (triggers::HELP, triggers::run),
    (bridge::HELP, bridge::run),
    (rules::HELP, rules::run),
    (drafts::HELP, drafts::run),
    (usage::HELP, usage::run),
    (proactive::HELP, proactive::run),
    (settings::HELP, settings::run),
    (files::HELP, files::run),
    (live::HELP, live::run),
    (artifacts::HELP, artifacts::run),
    (laptop::HELP, laptop::run),
    (code::HELP, code::run),
    (web::HELP, web::run),
];

/// Runs a module's subcommand for Bot `bot`, or None if no module knows `args`.
pub fn run(bot: &str, args: &[&str], api: Api) -> Option<Result<String, String>> {
    ALL.iter().find_map(|(_, r)| r(bot, args, api))
}

/// Every module's help lines.
pub fn help() -> String {
    ALL.iter().map(|(h, _)| *h).filter(|h| !h.is_empty()).map(|h| format!("{}\n", h.trim_end())).collect()
}
