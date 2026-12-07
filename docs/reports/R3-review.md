# Release 3 Code Review (`R3.1` – `R3.fix1`)

_Date: 2026-12-02 · Range reviewed: `333f0cfe..8d169a52` · Reviewer: Automated Code & Architecture Review_

## Verdict: **PASS** (verified on CI Run `47023430439`, 4/4 jobs green)

Release 3 upgraded VectoCode into an isolated multi-task engineering harness: per-task git worktrees eliminating dirty-tree collisions, lossless SQLite structured task briefs replacing cramped 40-word chat handoffs, free pre-review automated checks with adaptive fresh-session Reviewer escalation, and fail-closed GitHub `main` SHA verification on deploy receipts.

---

## 1. File-Size & Architecture Audit

All **7** new or materially extended Release 3 modules are `<= 333` lines (`<= 400` limit):

| Status | Lines | File | Result |
| --- | ---: | --- | --- |
| New | 237 | `server/src/features/code_worktree.rs` | Pass (`<= 400`) |
| New | 99 | `server/src/features/code_worktree_tests.rs` | Pass (`<= 400`) |
| New | 322 | `server/src/features/code_brief.rs` | Pass (`<= 400`) |
| New | 122 | `server/src/features/code_brief_checks.rs` | Pass (`<= 400`) |
| New | 198 | `server/src/features/code_brief_tests.rs` | Pass (`<= 400`) |
| New | 131 | `server/src/cli/code_brief.rs` | Pass (`<= 400`) |
| Refactored | 333 | `server/src/features/code_land.rs` | Pass (`<= 400`) |

Existing large modules (`code_hood.rs`, `code_build.rs`, `code_env.rs`, `code_tools.rs`, `code.rs`, `groups.rs`, `cli/code.rs`) received minimal, localized changes with backward-compatible wrappers preserving existing route/test signatures.

---

## 2. Design & Quality Highlights

1. **Per-Task Worktree Isolation (`code_worktree.rs`, `code_build.rs`, `code_hood.rs`):**
   - Places active worktrees in sibling `data/code/<copy>/worktrees/<task-id>` folders on `worktree/<task-id>` branches (avoiding `vectocode/` deploy-branch prefix collisions) and keeps independent per-worktree `copy_lock`s so concurrent tasks never contend or block clean `repo/` deploys.
   - `code_hood::worktree_git_config` safely resolves regular `.git` pointer files exclusively inside the same project copy's `.git/worktrees/` tree with matching `commondir == "../.."`, while refusing spoofed external `gitdir` pointers.
2. **Structured Task Briefs & Concise Chat (`code_brief.rs`, `cli/code_brief.rs`, `groups.rs`):**
   - Stores goals, scopes, acceptance checks, risk tiers, real `git diff --numstat` metrics, redacted logs, and validated HTTP(S) preview URLs in a dedicated `WalPool` (`vectocode-briefs.sqlite`), posting `<= 40`-word `groups::post_system_note` summaries into team chat.
   - Zero CLI parsing duplication via submodule inclusion (`#[path = "code_brief.rs"] mod code_brief;` inside `cli/code.rs`).
3. **Adaptive Escalation & Verified Receipts (`code_brief_checks.rs`, `code_land.rs`, `code_tools.rs`):**
   - `run_free_checks` validates committed `HEAD`, clean worktree state, `git diff --check`, and secret scan (`refuse_keys_in_unpushed`) at zero token cost before escalating high-risk, large-diff (`>= 400` lines), or sensitive-path submissions to an isolated fresh Reviewer session (`role = "huddle"`, `kind = "code_review"`).
   - `code_land::verify_main_sha` re-reads GitHub `main` after push and fails closed before marking `deploy_history` `done`.
4. **Additive-Only Database & Clean Build:** Zero `DROP` or `RENAME` SQL statements across `release-0..8d169a52`; all `2,010` Rust tests pass with zero warnings in new Release 3 files.
