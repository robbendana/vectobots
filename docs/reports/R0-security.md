# Release 0 Security Review

**Date:** 2026-12-01
**Target:** SuperBot (`main` post-R0 baseline `98b04e71` + remediation `R0.fix1`–`R0.fix5`, verified at `28e10ed3`, CI Run `46726288049`)
**Pass 1 Reviewer Verdict:** BLOCKED (1 new High, 2 Medium/Low in new R0 attachment/approval code)
**Pass 2 Security Re-review (`f577bc55`, CI Run `46718178673`):** `SEC-R0-1`, `SEC-R0-2`, `cargo audit`/`D9`, and privacy/trademark checks **CLOSED / PASS**. Surfaced 1 remaining Medium item (`SEC-R0-3b`) plus 1 Low R2 note (`SEC-R0-4`).
**Final Security Re-review Verdict (`28e10ed3`, CI Run `46726288049`):** **PASS** (`SEC-R0-3b` verified **CLOSED** across Rust unit + Playwright E2E + green CI; zero privacy/trademark leaks; only pre-existing R2-tracked items and `SEC-R0-4` remain deferred).

## Automated Scans (Pass 1 & CI Run 46726288049)
- `gitleaks` on `8c777fc8..98b04e71`: clean (`0` leaks detected); full diff `8c777fc8..28e10ed3` privacy/trademark scan clean (`0` leaks).
- `cargo audit` (CI Run `46726288049` on `28e10ed3`): **PASS** — scanned 302 crates, `0` unignored vulnerabilities (`url 2.5.9` + `form_urlencoded 1.2.3` verified fixing `RUSTSEC-2026-0592`). The 3 pre-existing breaking crypto advisories (`RUSTSEC-2023-0071` `rsa 0.9.10`, `RUSTSEC-2026-0387` `crypto-bigint 0.5.5`, `RUSTSEC-2026-0620` `curve25519-dalek 4.1.3`) + 2 unmaintained notices (`chrono`, `chrono-tz`) remain deferred to Release 2 via `.cargo/audit.toml` and owner-approved `D9`.
- `semgrep`: not installed/run locally on Windows.

## Findings & Remediation Status

| ID | Severity | Location | Finding | Remediation | Status |
| --- | --- | --- | --- | --- | --- |
| SEC-R0-1 | High | `server/src/features/code_drive.rs` | `look_local` lacked `code_hood::protected`/`.git`/secret checks and `look_kind` mapped `"env"` as `"text"`; `video_get` included `vectocode/{project-id}` root; `drive-cache` was shared across callers. | `R0.fix1`: removed `"env"`, added canonical `is_blocked_local_path` returning `403`, narrowed root to `context`, isolated `user/` vs `bot/` caches, verified by unit test. | **CLOSED** (`f577bc55`) |
| SEC-R0-2 | Medium | `server/src/features/code_drive.rs` | Unparseable archive sizing defaulted to `0`, `tar` lacked `--no-same-permissions`, partial extractions could cache, `pandoc` lacked `--sandbox`. | `R0.fix2`: fail-closed optional `zip_bytes`/`tar_bytes`, `--no-same-permissions`, delete `&out` + `retry: true` on failure, non-empty cache check, `pandoc --sandbox`, verified by unit test. | **CLOSED** (`f577bc55`) |
| SEC-R0-3 | Medium/Low | `server/src/features/waiting.rs`, `web/features/waiting.js` | `/api/waiting` omitted `approvalKind`, relying on partial client fetches while ignoring `moneyOrJob`. | `R0.fix3`: added `approvalKind` in `waiting::item_json` and fail-closed `needsDetail`. | **CLOSED** (`f577bc55`) |
| SEC-R0-3b | Medium | `server/src/features/waiting.rs`, `web/features/waiting.js` | 3-option `laptop_control` sliced off `Deny` in `.slice(0, 2)` putting a 30-min grant in the secondary button slot; paid `credits`/`Price: not known` approvals and `skill_save`/`other` still exposed quick Approve. | `R0.fix5`: mark `q["credits"]` and `credits`/`charged`/`price:` in `waiting.rs`; block `laptop_control`, `skill_save`, `other`, `>2` options, and missing Deny options in `MB.waiting.needsDetail`; add unit + E2E tests. | **CLOSED** (`28e10ed3`, CI Run `46726288049`) |
| SEC-R0-4 | Low (R2) | `server/src/features/code_drive.rs` | `is_blocked_local_path` should also block `browser` Chromium profile dir (`server/src/screen.rs:240`) before R2 isolates `bot-worker`. | Tracked in `docs/STATUS.md` for `R2.2`. | Deferred to R2 (Low) |
| SEC-PRE-1..3 | High / Medium (Pre-existing R2 scope) | Server process model, `review.rs`, `/api/events`, Bot `PATCH` | Inherited from `handoff-live-2026-12-01` baseline (`docs/current-state.md` §4): shared OS user until R2 `bot-worker`, `/api/events` & Bot self-mutation hardening scheduled in R2.3. | Tracked cleanly in R2 (`R2.2`, `R2.3`). | Deferred to R2 (pre-existing) |

## Re-run Gate
- **Cleared:** Ubuntu CI Run `46726288049` passed all 4 jobs green on `28e10ed3`, and independent Security Re-review confirmed final verdict **PASS** for Gate G3.
