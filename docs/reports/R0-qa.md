# Release 0 QA Report

**Date:** 2026-12-01
**Target:** SuperBot (`main` baseline `98b04e71` + remediation `R0.fix1`–`R0.fix5`, verified at `28e10ed3`, CI Run `46726288049`)
**Pass 1 QA Verdict:** BLOCKED (Playwright E2E, `axe-core` / `<2s` paint check, release build, and `cargo audit` had not yet executed in CI; stale `README.md` noted)
**Pass 2 & Final QA Verdict (`28e10ed3`, CI Run `46726288049`):** **PASS** (0 R0 Critical/High blockers, 0 weakened tests; 1 pre-existing Medium desktop `nested-interactive` a11y item + 1 Low `page-has-heading-one` item surfaced for `R4.3`).

## Checks Matrix

| Check | Pass 1 (`98b04e71`) | Pass 2 (`f577bc55`, Run `46718178673`) | Final (`28e10ed3`, Run `46726288049`) |
| --- | --- | --- | --- |
| `cargo test --workspace --no-fail-fast` | PASS: **1,944 passed, 0 failed, 4 pre-existing ignored** | **PASS:** **1,948 passed, 0 failed, 4 pre-existing ignored** (+4 tests) | **PASS:** **1,949 passed, 0 failed, 4 pre-existing ignored** (+ `money_detection_catches_credits_and_price_fallbacks`) |
| `cargo build --release -p botd` | Not run | **PASS** | **PASS** |
| `cargo audit` | Not run | **PASS:** 302 crates, 0 unignored vulns (`url 2.5.9`; 3 breaking crypto advisories + 2 unmaintained notices deferred per `D9`) | **PASS:** 302 crates, 0 unignored vulns |
| `node tests/i18n-unit.js` | PASS | **PASS** | **PASS** |
| `node scripts/i18n-extract.js --check` | PASS (3,927 strings) | **PASS** (3,927 strings) | **PASS** (3,927 strings) |
| `node --test checkpoint/test/*.test.js` | PASS (77/77) | **PASS** (77/77) | **PASS** (77/77) |
| `python tools/doctor.py .` | PASS (`0 FAIL, 1 WARN`) | **PASS** (`0 FAIL, 1 WARN` intentional example in `AGENTS.md`) | **PASS** (`0 FAIL, 1 WARN`) |
| Playwright E2E (`E2E_FAST=1`, 10 R0 suites) | NOT RUN | **PASS:** `96 PASS, 0 FAIL, 1 SKIP` (slow 75s routine skipped by `E2E_FAST=1`) | **PASS:** `96 PASS, 0 FAIL, 1 SKIP` (+5 new `SEC-R0-3b` banner-refusal cases in `code.js`) |
| Browser `axe-core`, overflow & `<2s` paint (`scripts/e2e-a11y-smoke.js`) | NOT RUN | **PASS:** Desktop `648ms`, Phone `504ms` (`overflow=false`, `critical=0`, `errors=0`) | **PASS:** Desktop `624ms`, Phone `468ms` (`overflow=false`, `critical=0`, `errors=0`; pre-existing `serious:nested-interactive(1)` desktop, `moderate:page-has-heading-one(1)` both) |

## Remaining QA Notes
- **Pre-existing Medium a11y (track for `R4.3`, surface at G3):** Desktop sidebar header wraps `<button id="new-btn">` inside `<div class="sb-label" role="button" tabindex="0">` (`web/index.html:140-149`, `web/features/frame.js:90-112`, `serious:nested-interactive(1)`). Also note `moderate:page-has-heading-one(1)` (Low). Tighten `scripts/e2e-a11y-smoke.js` to fail on `serious > 0` once fixed in `R4.3`.
- Pass 1 noted `README.md` still reflects upstream baseline notes; scheduled for personal self-hosted runbook refresh in R4 (`docs/distribution.md`).
- Final QA delta check confirmed `PASS` holds on `28e10ed3` / CI Run `46726288049` (ready for Gate G3).

## Failed Run Log — Fix Pass Attempt 1 (CI Run `46705549870` on `ef4d7be6`)
- `checks`: failed in `i18n-extract.js --check` due to 1 modified error message in `code_drive.rs` (`This server could not check the size...`).
- `rust`: failed compiling `botd` test target due to `E0308` type mismatch in `server/src/features/waiting.rs:892` (`Some(&q.to_string())` vs `Some(&q)`); release build skipped.
- `audit`: failed on 4 pre-existing advisories (`url 2.5.8`, `rsa 0.9.10`, `crypto-bigint 0.5.5`, `curve25519-dalek 4.1.3`) + 2 unmaintained warnings (`chrono`, `chrono-tz`).
- `e2e`: `PASS 93, FAIL 4, SKIP 1` (`updates` expected mocked `feeba67` instead of live `/healthz` commit `ef4d7be`; `code` team drag matched 2 `.vx-chip` nodes; `limits` saw 2 non-app `room:` rows left by `attach`; `spanish texts` from the 1 `code_drive.rs` string). `e2e-a11y-smoke.js` did not run because `scripts/e2e.sh` exited with code 1.
- Fix Pass Attempt 2 addresses all of these cleanly (`waiting.rs`, `code_drive.rs`, `updates.js`, `code.js`, `attach.js`, `url 2.5.9`, `.cargo/audit.toml`, `D9`).
