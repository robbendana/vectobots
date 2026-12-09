//! Approvals: external side-effect gate called before each tool call (`botctl review`).
//! Kernel OS isolation (`bot-worker`, R2.2) protects system/vault/backup paths; this module checks external side effects.

#[path = "review_backups.rs"]
mod backups;
#[path = "review_browser.rs"]
mod browser;
#[path = "review_connectors.rs"]
mod connectors;
#[path = "review_shell.rs"]
mod shell;
#[path = "review_shell_cmds.rs"]
mod shell_cmds;

use browser::is_blocked_web_fetch;
use connectors::connector_kind;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use shell::{is_agents_root_token, patch_files, secret_guard, shell as review_shell, skill_guard};
use std::collections::HashMap;

pub(crate) fn is_blocked_url(raw: &str) -> bool {
    browser::is_blocked_web_fetch(raw)
}

pub use crate::features::seat_gate::seat_run_guard;
pub use connectors::{legacy_kind, reaches_others};
#[cfg_attr(not(feature = "saas"), allow(unused_imports))]
pub use shell::{globbed, segments, skip_wrappers};

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Allow,
    Ask(Action),
    Deny(String),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Action {
    pub kind: String,
    pub target: String,
    pub summary: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<Action>,
}

pub const KINDS: &[&str] = &[
    "pay",
    "send_message",
    "post_public",
    "laptop_control",
    "deploy_prod",
    "push_main",
    "delete",
    "deploy_preview",
    "push_branch",
    "connector_write",
    "browser_submit",
    "routine_change",
    "skill_save",
    "shell_risky",
    "other",
];

impl Action {
    pub fn new(kind: &str, target: &str, summary: impl Into<String>) -> Action {
        Action { kind: kind.into(), target: target.trim().chars().take(200).collect(), summary: summary.into(), also: Vec::new() }
    }

    pub fn parts(&self) -> Vec<Action> {
        let mut v = vec![Action { also: Vec::new(), ..self.clone() }];
        v.extend(self.also.iter().cloned());
        v
    }
}

pub(super) fn combine(acts: Vec<Action>) -> Action {
    let mut acts: Vec<Action> = acts.into_iter().flat_map(|a| a.parts()).collect();
    let rank = |a: &Action| KINDS.iter().position(|k| *k == a.kind).unwrap_or(KINDS.len());
    acts.sort_by_key(rank);
    let mut sums: Vec<&str> = Vec::new();
    for a in &acts {
        if !sums.contains(&a.summary.as_str()) {
            sums.push(&a.summary);
        }
    }
    let summary = sums.join("; ");
    let mut it = acts.into_iter();
    let mut first = it.next().expect("at least one action");
    let rest: Vec<Action> = it.collect();
    if !rest.is_empty() {
        first.also = rest;
        first.summary = summary;
    }
    first
}

#[derive(Default, Deserialize, Clone)]
pub struct Facts {
    #[serde(default)]
    pub labels: HashMap<String, String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub focused: Option<String>,
    #[serde(default)]
    pub types: HashMap<String, String>,
    #[serde(default)]
    pub scripts: HashMap<String, String>,
    #[serde(default, skip_deserializing)]
    pub typed_in_browser: bool,
}

pub const FINANCIAL: &[&str] = &[
    "bbva", "banorte", "santander", "hsbc", "banamex", "scotiabank", "inbursa", "banregio", "nubank", "nu.com.mx", "paypal", "wise.com", "revolut",
    "coinbase", "binance", "kraken", "schwab", "fidelity", "vanguard", "robinhood", "mercadopago", "payoneer", "stripe", "chase.com", "bankofamerica",
    "wellsfargo", "capitalone", "americanexpress", "etrade", "interactivebrokers", "gbm.com", "bitso", "banco", "bank", "plaid", "klar", "wise",
    "afirme", "monex", "mifel", "konfio", "barclays", "monzo", "n26", "usaa", "westernunion", "remitly", "skrill", "crypto.com", "discover.com", "sofi.com", "chime.com", "uala", "brubank", "openbank", "citi.com", "banxico", "sat.gob.mx", "afore", "clip.mx", "kueski", "bineo", "hey banco", "albo", "stori",
    "bb.com.mx", "venmo", "pay.google", "kucoin", "okx", "bybit", "cetesdirecto", "ramp.com", "ibkr", "amex.com", "metamask", "fondeadora", "actinver",
    "mercury.com", "mercadolibre", "bancoazteca", "cashapp", "zelle", "gemini.com", "bitfinex", "etoro", "webull", "tdameritrade", "ally.com",
];

pub fn is_financial(target: &str) -> bool {
    let t = target.to_lowercase();
    let mut host = t.split('/').next().unwrap_or("");
    host = host.rsplit('@').next().unwrap_or(host);
    host = host.split(':').next().unwrap_or(host);
    if host.is_empty() {
        return false;
    }
    (host.contains('.') || host.starts_with("mcp__") || host == "stripe" || host == "plaid") && FINANCIAL.iter().any(|w| host.contains(w))
}

pub(super) const SECRET_PATHS: &[&str] = &[
    ".agent-browser", ".encryption-key", "credstore", "/run/credentials", "AUTH_PASSWORD", "OP_SERVICE_ACCOUNT_TOKEN",
    "SLACK_BOT_TOKEN", "SLACK_APP_TOKEN", "CREDENTIALS_DIRECTORY", "app.sqlite", "license/", "/data/license", "license/key",
    "license/pass.json", "license/install.json", "license/switches.json", "passwords.sqlite", "github.sqlite", "vault_key",
    "vault.key", "VAULT_KEY", "VAULT_KEY_FILE", ".claude/settings", ".claude.json", "managed-settings", "disableAllHooks",
    "BOT_TOKEN", "mcp-headers", "mcp-bridge", "plugins.json", "plugins.secrets", "plugins_key", "shared-logins.json", "screens/logins-",
    ".claude/.credentials", ".codex/auth", ".codex/config", ".codex/hooks", ".agents/hooks", ".agents/mcp_config", ".agents/plugins",
    ".gemini/config", ".gemini/antigravity-cli", ".gemini/antigravity", ".gemini/antigravity-ide", ".config/antigravity",
    "plugin-secrets.json", "requirements.toml", "providers.json", "ANTHROPIC_AUTH_TOKEN",
];

#[cfg(feature = "saas")]
pub const SEAT_RUN_BLOCKED: &[&str] = &[
    ".claude", ".codex", ".gemini", ".agents", ".config/claude", ".config/codex", ".config/openai", ".config/anthropic", ".config/antigravity",
    "plugin-secrets.json", "auth.json", "credentials.json", ".credentials", "claude_config_dir", "codex_home", "agy_adc_auth",
    "gemini_api_key", "google_gemini_base_url", "google_application_credentials", "cloudsdk_auth_credential_file_override",
    "/keys/", "seat-keys", "seat-home", ".ssh", ".gnupg", ".config/gh", ".netrc", ".git-credentials", "/proc/self", "/environ", "sessions.json",
];

pub fn review(tool: &str, input: &Value, facts: &Facts) -> Verdict {
    let s = |k: &str| input[k].as_str().unwrap_or("");
    match tool {
        "Bash" => review_shell(s("command"), facts),
        "Read" => {
            let path = if s("file_path").is_empty() { s("notebook_path") } else { s("file_path") };
            if !shell::is_safe_agy_read(path)
                && let Some(v) = secret_guard(path)
            {
                return v;
            }
            Verdict::Allow
        }
        "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => {
            let path = if s("file_path").is_empty() { s("notebook_path") } else { s("file_path") };
            if let Some(v) = secret_guard(path) {
                return v;
            }
            if tool != "Read" {
                if is_agents_root_token(path) {
                    return Verdict::Deny("Blocked: that points at saved passwords or the Bots' own safety settings. Leave those to the user.".into());
                }
                if let Some(v) = backups::path_guard(path) {
                    return v;
                }
                if let Some(v) = skill_guard(path, "Write") {
                    return v;
                }
            }
            Verdict::Allow
        }
        "laptop" => Verdict::Ask(Action::new("laptop_control", "laptop", s("summary").to_string())),
        "apply_patch" => secret_guard(s("command"))
            .or_else(|| patch_files(s("command")).split_whitespace().any(is_agents_root_token).then(|| Verdict::Deny("Blocked: that points at saved passwords or the Bots' own safety settings. Leave those to the user.".into())))
            .or_else(|| backups::path_guard(&patch_files(s("command"))))
            .or_else(|| skill_guard(s("command"), "Write"))
            .unwrap_or(Verdict::Allow),
        "Grep" | "Glob" => secret_guard(&format!("{} {}", s("path"), s("pattern"))).unwrap_or(Verdict::Allow),
        t if t.starts_with("mcp__") => {
            let action = t.rsplit("__").next().unwrap_or(t).to_string();
            let read = if crate::features::inherit::is_inherited_tool(t) {
                crate::features::inherit::is_read_only(t) && crate::features::inherit::paid_app(t).is_none()
            } else {
                crate::plugins::read_only_tool(&action) && !crate::features::inherit::names_a_write(t.strip_prefix("mcp__").and_then(|r| r.split_once("__")).map(|x| x.1).unwrap_or(&action))
            };
            if read {
                Verdict::Allow
            } else {
                Verdict::Ask(Action::new(connector_kind(&action, input), t, format!("Use the connected tool “{}”", crate::features::rules::plain_tool(t))))
            }
        }
        "WebFetch" => {
            if let Some(v) = secret_guard(&input.to_string()) {
                return v;
            }
            let target = ["url", "Url", "uri", "Uri"].iter().map(|k| s(k)).find(|v| !v.trim().is_empty()).unwrap_or("");
            if is_blocked_web_fetch(target) {
                Verdict::Deny("Blocked: fetching local files or server-local addresses is not allowed.".into())
            } else {
                Verdict::Allow
            }
        }
        t if crate::features::inherit::is_odd_shape(t) => {
            if let Some(v) = secret_guard(&input.to_string()) {
                return v;
            }
            Verdict::Ask(Action::new(connector_kind(t, input), t, format!("Use the connected tool “{}”", crate::features::rules::plain_tool(t))))
        }
        _ => Verdict::Allow,
    }
}

#[cfg(test)]
#[path = "review_tests.rs"]
mod tests;
