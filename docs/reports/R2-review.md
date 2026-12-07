# Release 2 Code Review (`R2.1` – `R2.3.fix1`)

_Date: 2026-12-02 · Range reviewed: `53f092e0..f24359f7` · Reviewer: Automated Code & Architecture Review_

## Verdict: **PASS** (verified on CI Run `47013238971`, 4/4 jobs green)

Release 2 eliminated global SQLite mutex contention with lazy WAL read/write pools, enforced OS-level worker isolation under `bot-worker`, hardened SSE and Bot mutation routes, and broke the monolithic `server/src/review.rs` (`2,733` lines) down into focused modules all `<= 400` lines.

---

## 1. File-Size & Architecture Audit

All **11** new or refactored Release 2 source and test modules are `<= 400` lines (`max: 375` lines):

| Status | Lines | File | Result |
| --- | ---: | --- | --- |
| New | 343 | `server/src/sqlite_pool.rs` | Pass (`<= 400`) |
| New | 234 | `server/src/worker.rs` | Pass (`<= 400`) |
| Refactored | 212 | `server/src/review.rs` (down from 2,733L) | Pass (`<= 400`) |
| New | 146 | `server/src/review_backups.rs` | Pass (`<= 400`) |
| New | 174 | `server/src/review_browser.rs` | Pass (`<= 400`) |
| New | 221 | `server/src/review_connectors.rs` | Pass (`<= 400`) |
| New | 375 | `server/src/review_shell.rs` | Pass (`<= 400`) |
| New | 328 | `server/src/review_shell_cmds.rs` | Pass (`<= 400`) |
| Extracted | 213 | `server/src/features/seat_gate.rs` | Pass (`<= 400`) |
| New | 230 | `server/src/review_tests.rs` | Pass (`<= 400`) |
| New | 224 | `server/src/review_shell_tests.rs` | Pass (`<= 400`) |

**Non-blocking size note:** Wiring `worker` support into `server/src/adapters/agy.rs` (`R2.2`) bumped it from `398` to `405` lines; tracked as a minor follow-up trim without blocking Release 2. Monolithic `server/src/main.rs` (`2,704` lines) was touched minimally for route auth and test visibility (`pub(super) fn test_app`).

---

## 2. Design & Quality Highlights

1. **Lazy WAL Connection Pool (`sqlite_pool.rs`):** Avoided file-descriptor exhaustion (`EMFILE`) in test worlds by opening readers lazily on demand up to `max_readers` with `busy_timeout`, paired with bounded MRU eviction (`MAX_CACHED_POOLS = 12`) and dead-path pruning in `PoolRegistry`. Pure-read handlers across `code.rs`, `github.rs`, `code_env.rs`, `code_hood.rs`, and `passwords.rs` cleanly moved off the serialized writer mutex.
2. **Kernel-Enforced Worker Isolation (`worker.rs`):** Fails closed at startup when `BOT_WORKER_USER` is configured improperly (`worker::configured()`), separates `superbot`-owned DBs/keys (`0711` traverse / `0700` files) from `bot-worker` shared workspaces (`2770`), and isolates harness/terminal/script spawns (`adapters/mod.rs`, `adapters/warm.rs`, `adapters/agy.rs`, `features/live.rs`, `features/code_hood.rs`) via `CAP_SETUID`, `CAP_SETGID`, and `CAP_KILL`.
3. **Modular Review Gate (`review*.rs`) & Route Auth (`main.rs`):**
   - Preserved deterministic side-effect checks (spend, send-as-owner, permanent delete, remote push/deploy, SSRF `WebFetch`, `.agents`/secret protections, and skills-shadow/backup guards in `review_backups.rs`), quote- and heredoc-aware redirect scanning, safe `/tmp` & loop-variable expansion, and inline script obfuscation checks.
   - Restricted `/api/events` SSE and `PATCH /api/bots/{id}` (`provider`, `harness`, `model`, `effort`) to `Caller::User`, backed by `route_auth_tests` (`2` pass).
4. **Additive-Only Database Rule:** Zero `DROP` or `RENAME` DDL statements across `release-0..f24359f7`.
