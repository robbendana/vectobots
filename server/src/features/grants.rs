//! Grants: short-lived permissions the user gave, so a Bot isn't asked twice.
//! Examples: "approve all like this for this task" (WP6), an approved email draft lets
//! exactly one matching send through (WP7). Kept in memory on purpose: a restart drops
//! every grant, which is the safe direction.

use std::sync::Mutex;

#[derive(Clone, Debug, PartialEq)]
pub enum Scope {
    /// Until the Bot's current task ends.
    Task,
    /// Until this time (ms since epoch).
    Until(i64),
}

#[derive(Clone, Debug)]
pub struct Grant {
    pub bot_id: String,
    /// Action kind, like "send_message" or "push_branch".
    pub kind: String,
    /// What it's limited to (recipients, repo, site host). Empty matches any target.
    pub target: String,
    pub scope: Scope,
    /// Used up after one match.
    pub once: bool,
    /// Shown as "which rule applied", like "Your OK at 14:05 (batch)".
    pub label: String,
}

static GRANTS: Mutex<Vec<Grant>> = Mutex::new(Vec::new());

fn list() -> std::sync::MutexGuard<'static, Vec<Grant>> {
    GRANTS.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn grant(g: Grant) {
    list().push(g);
}

fn live(g: &Grant, now: i64) -> bool {
    match g.scope {
        Scope::Task => true,
        Scope::Until(t) => now < t,
    }
}

/// The label of a live grant that covers this action, using it up if it's one-time.
pub fn take(bot_id: &str, kind: &str, target: &str, now: i64) -> Option<String> {
    let mut l = list();
    l.retain(|g| live(g, now));
    let i = l.iter().position(|g| g.bot_id == bot_id && g.kind == kind && (g.target.is_empty() || g.target == target))?;
    let label = l[i].label.clone();
    if l[i].once {
        l.remove(i);
    }
    Some(label)
}

/// The Bot's task ended: task-scoped grants go away.
pub fn end_task(bot_id: &str) {
    list().retain(|g| !(g.bot_id == bot_id && g.scope == Scope::Task));
}

/// Takes back every grant of one kind, for all Bots (the laptop Stop button).
pub fn revoke_kind(kind: &str) {
    list().retain(|g| g.kind != kind);
}

/// Takes back one Bot's grants of one kind.
pub fn revoke_bot_kind(bot_id: &str, kind: &str) {
    list().retain(|g| !(g.bot_id == bot_id && g.kind == kind));
}

/// Live grants for one Bot (for showing them).
pub fn for_bot(bot_id: &str, now: i64) -> Vec<Grant> {
    list().iter().filter(|g| g.bot_id == bot_id && live(g, now)).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(bot: &str, scope: Scope, once: bool) -> Grant {
        Grant { bot_id: bot.into(), kind: "push_branch".into(), target: "repo".into(), scope, once, label: "x".into() }
    }

    #[test]
    fn once_task_and_expiry() {
        grant(g("t1", Scope::Until(1000), true));
        assert!(take("t1", "push_branch", "other", 0).is_none());
        assert!(take("t1", "push_branch", "repo", 0).is_some());
        assert!(take("t1", "push_branch", "repo", 0).is_none()); // used up
        grant(g("t2", Scope::Until(1000), false));
        assert!(take("t2", "push_branch", "repo", 999).is_some());
        assert!(take("t2", "push_branch", "repo", 1000).is_none()); // expired
        grant(g("t3", Scope::Task, false));
        assert!(take("t3", "push_branch", "repo", 0).is_some());
        end_task("t3");
        assert!(take("t3", "push_branch", "repo", 0).is_none());
    }
}
