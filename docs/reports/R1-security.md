# Release 1 Security Review (`R1.1` – `R1.fix2`)

_Date: 2026-12-02 · Range reviewed: `release-0..53f092e0` · Reviewer: Automated Security Audit + Live Verification_

## Verdict: **PASS** (`0` Critical, `0` Open R1 High/Medium findings; all `SEC-R1-*` closed in `53f092e0`)

Pre-existing architectural items (`R0` shared Linux OS user, `/api/events` SSE caller check, `PATCH /api/bots/{id}` self-mutation, `SEC-R0-4` `bot_dir/browser` path block, and desktop `nested-interactive` a11y) remain scheduled for **Release 2** (`R2.2`, `R2.3`) and **Release 4** (`R4.3`).

---

## 1. Security Control Verification

| Control Area | Verdict | Evidence |
| --- | --- | --- |
| **Voice v2 approval safety** (can voice ever approve spend, external sends, deletes, or financial actions?) | **PASS** | Architecturally impossible: `voice_v2` exposes no card-pick/approve HTTP route, no WebSocket approval message, and no UI Approve button. Verbal approval attempts trigger `approval_blocked` in both single-chunk and multi-chunk flush (`turns.rs`), leaving approval cards untouched in Today. |
| **`agy` environment isolation (`STRIPPED_ENV`)** | **PASS** | API keys, cloud metadata overrides, and `CREDENTIALS_DIRECTORY` stripped in `adapters::run`, `adapters::output` (`agy models`), and `warm::spawn_warm` (`adapters/mod.rs`, `adapters/warm.rs`). |
| **`agy` hooks, secrets & OAuth credential protection** | **PASS** | `SECRET_PATHS`, `SEAT_RUN_BLOCKED`, `globbed()`, and `touches_agents_root()` block `.agents/*`, `.gemini/*`, `.config/antigravity`, `plugin-secrets.json`, `cd .agents && ...`, and versioned `python*` scripts, verified with unit tests in `review.rs`. |
| **`agy` command/flag injection & symlink safety** | **PASS** | `--print=<prompt>` + `safe_flag_val` rejecting leading `-`; `cli/agy.rs` fails closed on missing/conflicting/NUL parameters; `agy` shell commands restricted to `--version` and `models`; `agy.rs` uses symlink-safe atomic writes (`0o600`) and rejects workspace `.agents/mcp_config.json` unconditionally. |
| **`WebFetch` local/SSRF blocklist** | **PASS** | Parsed via `url::Url` (`review.rs`); restricts scheme to `http`/`https` and blocks loopback, unspecified, link-local, private IPs, userinfo bypasses, `localhost`, and `metadata.google.internal`. |
| **Additive-only SQLite migrations** | **PASS** | `release-0..53f092e0` adds only `ALTER TABLE voice_calls ADD COLUMN` statements (`voice_v2/mod.rs`). Zero `DROP` or `RENAME` DDL statements. |
| **Public repo privacy & trademark scan** | **PASS** | Full diff scan (`release-0..53f092e0`): `0` `"Grok"` references, `0` local user paths (`/Users/...`, `C:\Users\...`), `0` real API/private keys, `0` real cloud account IDs or dollar balances (`SEC-R1-3` redacted in `docs/decisions.md` `Q4` and test fixtures anonymized). |

---

## 2. R1 Security Findings Resolved in `53f092e0`

| ID | Severity | Finding | Resolution & Verification |
| --- | --- | --- | --- |
| `SEC-R1-1` | High | `~/.config/antigravity/` and `plugin-secrets.json` (official `agy` Linux OAuth/keyring store) omitted from `SECRET_PATHS` / `SEAT_RUN_BLOCKED` / `globbed()`. | **Closed.** Added `.config/antigravity`, `plugin-secrets.json`, and `.config/antig*` wildcard check (`review.rs`); regression tests pass. |
| `SEC-R1-2` | High | `cd .agents && truncate -s 0 h*` and versioned `python3.12` bypassed `touches_agents_root`. | **Closed.** Denied `cd`/`pushd` into `.agents` root outright (preserving `.agents/skills`) and matched `prog.starts_with(p)` for versioned interpreters; regression tests pass. |
| `SEC-R1-3` | Medium | `docs/decisions.md` (`Q4`) included real GCP project ID, billing ID, exact credit balances, SA name, and city; unit test fixtures included personal project names. | **Closed.** Redacted all real GCP identifiers/balances in `docs/decisions.md`; replaced fixtures in `gcp.rs` and `turns.rs` with generic names (`AcmeApp`, `NorthStar`). |
| `SEC-R1-4` | Medium | Untrusted repo `.agents/mcp_config.json` accepted when `inherit_apps == true`. | **Closed.** Rejected workspace `.agents/mcp_config.json` unconditionally in `adapters/agy.rs`; unit test passes. |
| `SEC-R1-5` | Medium | `WebFetch` substring SSRF check bypassed by userinfo URLs, hex/short IPs, IPv6-mapped loopback, metadata hosts, and non-HTTP schemes. | **Closed.** Replaced with `url::Url` parsing (`is_blocked_web_fetch` in `review.rs`); 9 SSRF test cases pass. |
| `SEC-R1-6` | Low | `prepare_system` in `agy.rs` truncated `agy-system.txt` without symlink protection or atomic rename. | **Closed.** Added `atomic_write` helper with symlink check and `0o600` temp-file rename (`agy.rs`). |
| `SEC-R1-7` | Low | `agy` CLI guard used a narrow flag denylist rather than an allowlist. | **Closed.** Restricted to strictly `agy --version` and `agy models`; unit tests pass. |
