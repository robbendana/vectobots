# Release 4 Security Review (`R4.1` – `R4.3`)

_Date: 2026-12-02 · Range reviewed: `b03efa99..dcc3b912` · Reviewer: Automated Security & Stage 4 Audit_

## Verdict: **PASS** (`0` Critical, `0` Open High Findings)

Release 4 reduced the server's default compiled attack surface by unmounting parked multi-user and billing routes under personal builds (`default = []`), preserved all authentication, sandbox, approval, and database guarantees across `release-0..HEAD`, and cleared dependency and accessibility checks cleanly.

---

## 1. Security Control Matrix

| Control Area | Verdict | Evidence |
| --- | --- | --- |
| **Attack surface reduction (`R4.1`)** | **PASS** | Default build excludes `/api/license`, `/api/seats`, `claim`, `slack`, `packs`, `packrun`, and `openai_bridge` handlers (`:3199` returns `404` on `/api/license` & `/api/seats`, `/api/state` returns `"saas": false`). Password authentication (`PASSWORD`, `session::login`) remains active and enforced whenever `auth_password` is configured. |
| **No-secret / privacy & brand hygiene (`release-0..HEAD`)** | **PASS** | Stage 4 diff grep across `release-0..HEAD` confirms zero real IPs, private hostnames, local user paths, tokens, or unattributed trademarks introduced in code or reports; `tools/doctor.py .` exits `0 FAIL` (`1 WARN` intentional `AGENTS.md` rule placeholder). |
| **Prompt safety preservation (`R4.2`)** | **PASS** | All core security boundaries remain present on every 1-on-1 turn: `rules.rs` (5 owner approval categories: spend, external sends as owner, OTPs, permanent deletes, financial apps), `drafts.rs` (mandatory draft approval), `files.rs` (`inbox/` + never share secrets), `websearch.rs` (untrusted page text rule + no PII in queries). |
| **Additive-only SQLite guarantee (`release-0..HEAD`)** | **PASS** | Diff inspection over `release-0..HEAD` (`server/src/`) shows zero `DROP TABLE`, `DROP COLUMN`, or `RENAME` DDL statements; `saas_off::preserve_saas_tables` keeps all 10 SaaS schemas via `CREATE TABLE IF NOT EXISTS` verified by unit test. |
| **Dependency & static JS checks (`R4.3`)** | **PASS** | `cargo audit` PASS (`1,596` advisories, `3` allowed baseline warnings, `0` unignored); `scripts/js-check.js` PASS across `203` JS files; CI enforces `cargo check -p botd --features saas --tests`. |
| **Personal sign-in & CSRF hardening (Option 1)** | **PASS** | Default self-hosted build enforces per-address fixed-window login throttling (`saas_off::claim::login_guard`, 10 failures / 15 min -> `429` + `Retry-After`, trusting `X-Forwarded-For` rightmost entry only from loopback proxies) and refuses browser `Sec-Fetch-Site: cross-site` (`403`) on `POST /login`, `POST /logout`, and user-authenticated state-changing routes in `main.rs::auth` without affecting `GET`/`HEAD`/`OPTIONS`, CLI/scripts, or Bot Bearer calls. Verified by 4 new Rust unit tests, `1,815` default + `1,906` `--features saas` Rust tests, and `23/23` `credential-mode.expected` parity. |
| **Production isolation** | **PASS** | Live `botd.service:3000` (`PID 175300`) verified `active (running)` since `2026-12-01` and untouched throughout `R0..R4` and Option 1 hardening. |

---

## 2. Stage 4 Open Findings Summary (Pre-Launch Posture)

- **Critical:** `0`
- **High:** `0` (`R2.2` `bot-worker` OS isolation and `R0 SEC-R0-1` closed)
- **Medium:** `1` (pre-existing loopback/reverse-proxy trust boundary — formal verification steps documented in `docs/STAGE4-ROLLOUT.md` §2.1; desktop `nested-interactive` closed in `R4.3`)
- **Low:** `0` (personal-mode sign-in rate limiting & `Sec-Fetch-Site` cross-site defense closed in Option 1 hardening; `page-has-heading-one` closed in `R4.3`)
