# Release 2 Security Review (`R2.1` – `R2.3.fix1`)

_Date: 2026-12-02 · Range reviewed: `53f092e0..f24359f7` · Reviewer: Automated Security Audit + Live OS Break-in Verification_

## Verdict: **PASS** (`0` Critical, `0` Open High Findings)

All Release 2 security objectives (`R2.2` OS worker isolation, `SEC-R0-4` `code_drive` blocking, `R2.3` `/api/events` SSE + Bot self-escalation lock, and modular `review.rs` gate preservation) are implemented, unit-tested in CI Run `47013238971`, and verified live on isolated `<test-server>:3199`.

---

## 1. Security Control Matrix

| Control Area | Verdict | Evidence |
| --- | --- | --- |
| **`bot-worker` OS privilege boundary (`R2.2`)** | **PASS** | `server/src/worker.rs` (`configured()` fail-closed startup + UID/GID drop via `CAP_SETUID`/`CAP_SETGID`/`CAP_KILL` in `deploy/botd*.service`). Live red-team probe via VectoCode `/terminal/run` proved `WHOAMI=bot-worker`, **Permission denied** reading `passwords.sqlite`, `github.sqlite`, `app.sqlite`, `app.sqlite-wal`, `secrets/vault.key`, `/etc/credstore.encrypted`, and **Permission denied** writing `/home/superbot/backups` or `/opt/superbot/bin`, while workspace RW succeeded (`EXIT=0`). |
| **`SEC-R0-4` `code_drive` local path hardening (`R2.2`)** | **PASS** | `is_blocked_local_path` in `code_drive.rs` blocks `"browser"`, `".gemini"`, and `".config"` under `bot_dir` alongside `bot-worker` filesystem permissions (`code_drive::tests` `12` pass). |
| **Route authentication hardening (`R2.3`)** | **PASS** | `/api/events` SSE requires `Caller::User` (`user_only(caller)?`); `PATCH /api/bots/{id}` (`update_bot`) refuses `Caller::Bot` mutations on `"provider"`, `"harness"`, `"model"`, and `"effort"` (`main.rs::route_auth_tests` `2` pass). |
| **External side-effect gate & skills/backup integrity (`R2.3` + `R2.3.fix1`)** | **PASS** | Modularized `review*.rs` keeps deterministic approval cards and blocks secret/hook/skills-shadow tampering (`aetherflow_contract` 110 pass, `gate_tests` 1 pass, `break_table_every_promise_attacked` 1 pass, `review::tests` 34 pass, `features::skills::tests` 18 pass). |
| **Dependency vulnerabilities (`cargo audit`)** | **PASS** | CI Run `47013238971` loaded `1,596` advisories with `0` unignored errors (baseline `D9` advisories tracked in `.cargo/audit.toml`). |
| **Additive-only SQLite & public-repo privacy** | **PASS** | Diff scan (`release-0..f24359f7`): `0` `DROP`/`RENAME` migrations, `0` private hostnames, `0` `"Grok"` brand leaks, `0` tokens or local developer paths. |

---

## 2. Tracked Non-Blocking Items

| Severity | Item | Disposition |
| --- | --- | --- |
| Medium | Pre-existing loopback trust when reverse proxy is absent | Tracked for deployment hardening (`STAGE-4` deploy checklist verifies proxy boundary) |
| Medium | Pre-existing desktop `axe-core` `serious:nested-interactive(1)` (`D10`) | Deferred by owner to **`R4.3`** UI polish pass |
| Low | Pre-existing login rate-limit / `Sec-Fetch-Site` polish & `page-has-heading-one(1)` | Tracked for **`R4.3`** |
| Low | Accepted baseline transitive crypto advisories (`RUSTSEC-2026-0387`, `0620`, `2023-0071`) | Tracked under `D9` via `.cargo/audit.toml` |
