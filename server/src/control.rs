//! Who drives a Bot's screen: the Bot, or the user. The user clicks "Take control" in the
//! web app to sign in, solve a CAPTCHA, or fix something, then "Give back control".
//!
//! While the user has control, the Bot's screen commands are held for a moment, then
//! turned away with "do other work, or `botctl wait-screen`", so the two never fight over
//! the mouse and the Bot keeps working on things that don't need the screen. After the user gives control back, the
//! Bot's next screen command is turned away once with "take a fresh look first", because
//! the page it remembers may have changed.
//!
//! Control is a lease: the web app renews it while the screen is open. If the page goes
//! away (tab closed, phone locked for a long time), control returns to the Bot by itself.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

/// How long control lasts without the web app checking in.
pub const LEASE: Duration = Duration::from_secs(5 * 60);

#[derive(Default)]
pub struct Controls {
    held: Mutex<HashMap<String, Instant>>,
    /// Bots whose screen the user used since the Bot last looked at it.
    changed: Mutex<HashSet<String>>,
    returned: Notify,
}

impl Controls {
    /// The user takes control of a Bot's screen.
    pub fn take(&self, bot_id: &str) {
        self.held.lock().unwrap().insert(bot_id.to_string(), Instant::now());
        self.changed.lock().unwrap().insert(bot_id.to_string());
    }

    /// The user gives control back. False if they didn't have it.
    pub fn give_back(&self, bot_id: &str) -> bool {
        let had = self.held.lock().unwrap().remove(bot_id).is_some();
        self.returned.notify_waiters();
        had
    }

    /// The web app is still open on this screen: renew the lease.
    pub fn renew(&self, bot_id: &str) {
        if let Some(seen) = self.held.lock().unwrap().get_mut(bot_id) {
            *seen = Instant::now();
        }
    }

    /// True while the user has control and the lease is live.
    pub fn held(&self, bot_id: &str) -> bool {
        self.held.lock().unwrap().get(bot_id).is_some_and(|seen| seen.elapsed() < LEASE)
    }

    /// Ends leases nobody renewed. Returns the Bots that got their screen back.
    pub fn expire(&self) -> Vec<String> {
        let mut held = self.held.lock().unwrap();
        let gone: Vec<String> = held.iter().filter(|(_, seen)| seen.elapsed() >= LEASE).map(|(id, _)| id.clone()).collect();
        for id in &gone {
            held.remove(id);
        }
        drop(held);
        if !gone.is_empty() {
            self.returned.notify_waiters();
        }
        gone
    }

    /// Waits until the user gives control back, up to `max`. True if they did.
    pub async fn wait(&self, bot_id: &str, max: Duration) -> bool {
        let start = Instant::now();
        while self.held(bot_id) {
            let left = max.saturating_sub(start.elapsed());
            if left.is_zero() {
                return false;
            }
            // Wake on "given back", or every few seconds to catch an expired lease.
            let _ = tokio::time::timeout(left.min(Duration::from_secs(5)), self.returned.notified()).await;
        }
        true
    }

    /// True once after the user used the screen: the Bot should look before it acts.
    pub fn take_changed(&self, bot_id: &str) -> bool {
        self.changed.lock().unwrap().remove(bot_id)
    }

    /// Forgets a deleted Bot.
    pub fn remove(&self, bot_id: &str) {
        self.give_back(bot_id);
        self.changed.lock().unwrap().remove(bot_id);
    }
}

/// Does this tool call drive the Bot's screen (browser, desktop apps, raw X input)?
pub fn drives_screen(tool: &str, input: &serde_json::Value) -> bool {
    let tool = tool.to_lowercase();
    if tool.starts_with("mcp__") || tool.starts_with("agy:browser") {
        return ["browser", "computer", "desktop", "playwright"].iter().any(|w| tool.contains(w));
    }
    if tool != "bash" {
        return false;
    }
    let cmd = input["command"].as_str().unwrap_or("");
    ["agent-browser", "agent-desktop", "xdotool", "xte ", "wmctrl"].iter().any(|w| cmd.contains(w))
}

/// Commands that only look at the screen. After the user used it, these are the right next step.
pub fn only_looks(input: &serde_json::Value) -> bool {
    let cmd = input["command"].as_str().unwrap_or("");
    let looks = ["snapshot", "screenshot", "get url", "get title", "skills get", "auth list"];
    cmd.split(['&', ';', '|']).filter(|p| p.contains("agent-browser") || p.contains("agent-desktop")).all(|p| looks.iter().any(|w| p.contains(w)))
}

/// What the Bot is told after the user used its screen.
pub const LOOK_FIRST: &str = "The user just used your screen and gave control back. The page may have changed, so this command was not run. Take a fresh `agent-browser snapshot` (or a screenshot), then continue. If you were filling in a form, check it and redo that step.";

/// What the Bot is told while the user has its screen.
pub const IN_CONTROL: &str = "The user has control of your screen right now, so this was not run. Keep going with work that doesn't need the screen (files, email, research). When you need the screen again, run `botctl wait-screen`: it waits until they give it back (up to 9 minutes, so use a 10 minute timeout).";

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn take_and_give_back() {
        let c = Controls::default();
        assert!(!c.held("a"));
        c.take("a");
        assert!(c.held("a") && !c.held("b"));
        assert!(c.give_back("a"));
        assert!(!c.held("a") && !c.give_back("a"));
        assert!(c.take_changed("a"));
        assert!(!c.take_changed("a"), "only once");
    }

    #[tokio::test]
    async fn wait_returns_when_given_back() {
        let c = std::sync::Arc::new(Controls::default());
        c.take("a");
        let c2 = c.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            c2.give_back("a");
        });
        assert!(c.wait("a", Duration::from_secs(5)).await);
        c.take("b");
        assert!(!c.wait("b", Duration::from_millis(30)).await);
    }

    #[test]
    fn spots_screen_commands() {
        let bash = |c: &str| json!({ "command": c });
        assert!(drives_screen("Bash", &bash("agent-browser click @e5")));
        assert!(drives_screen("Bash", &bash("cd x && agent-desktop type 'hi'")));
        assert!(!drives_screen("Bash", &bash("ls -la")));
        assert!(!drives_screen("Read", &json!({ "file_path": "agent-browser" })));
        assert!(drives_screen("mcp__playwright__browser_click", &json!({})));
        assert!(only_looks(&bash("agent-browser snapshot -i")));
        assert!(only_looks(&bash("agent-browser get url && agent-browser screenshot /tmp/a.png")));
        assert!(!only_looks(&bash("agent-browser snapshot && agent-browser click @e2")));
    }
}
