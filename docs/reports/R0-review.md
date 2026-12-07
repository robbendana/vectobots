# Release 0 Code Review

**Date:** 2026-12-01
**Target:** SuperBot (`main` post-R0 baseline `98b04e71` + remediation `R0.fix1`–`R0.fix5`, verified at `28e10ed3`, CI Run `46726288049`)
**Pass 1 Reviewer Verdict:** CHANGES NEEDED (1 blocking High, 2 Medium, 5 Low)
**Pass 2 & Final Code Re-review Verdict (`f577bc55` + `28e10ed3`, CI Run `46726288049`):** **APPROVE** (all 8 findings verified fixed cleanly; `R0.fix5` delta verified with zero new issues; SQLite non-reentrant mutex, additive-only DB, and E2E test integrity verified)

## Findings (Pass 1) & Remediation Status

| ID | Severity | Location | Finding (Pass 1) | Remediation | Status |
| --- | --- | --- | --- | --- | --- |
| CR-R0-1 | High | `server/src/features/code_drive.rs` | `look_local` bypassed `.git`/secret filtering (`protected()`, `"env"` extension, shared User/Bot cache, `vectocode/<id>` root). | Fixed in `R0.fix1` with unit tests (`local_secret_paths_are_blocked_and_cache_is_isolated_per_caller`). | **CLOSED** (`f577bc55`) |
| CR-R0-2 | Medium | `server/src/features/waiting.rs`, `web/features/waiting.js` | `needsDetail` ignored `it.moneyOrJob` and `/api/waiting` lacked server-side `approvalKind`, relying on asynchronous `S.cards` population. | Fixed in `R0.fix3` (+ expanded in `R0.fix5` for `SEC-R0-3b`). | **CLOSED** (`f577bc55` + `28e10ed3`) |
| CR-R0-3 | Medium | `server/src/features/code_drive.rs` | `archive_look` cached partial failure directories if non-empty, `cached_file_look` did not verify non-empty unpacked directory, `zip_bytes`/`tar_bytes` returned `0` on parse error, and `tar` lacked `--no-same-permissions`. | Fixed in `R0.fix2` with unit tests (`corrupt_archive_fails_closed_without_partial_cache`). | **CLOSED** (`f577bc55`) |
| CR-R0-4 | Low | `server/build.rs` | Watched `../.git/HEAD` directly instead of `git rev-parse --git-path` (needed for linked git worktrees). | Fixed in `R0.fix4`. | **CLOSED** (`f577bc55`) |
| CR-R0-5 | Low | `server/tests/trial_mode.rs` | Checked `"ok":true` in `/healthz` but did not assert valid 40-char lowercase hex `"commit"`. | Fixed in `R0.fix4`. | **CLOSED** (`f577bc55`) |
| CR-R0-6 | Low | `server/src/features/code_fixes_tests.rs` | Redundant `coarse` timestamp write immediately overwritten by `prior` before first assertion. | Cleaned up in `R0.fix4`. | **CLOSED** (`f577bc55`) |
| CR-R0-7 | Low | `server/src/features/all_limits.rs` | `dream_monthly_spend_uses_owner_timezone_day` tested live wall clock without a deterministic cross-month boundary case. | Added `dream_month_like` + `dream_monthly_spend_separates_cross_month_boundary_deterministically` in `R0.fix4`. | **CLOSED** (`f577bc55`) |
| CR-R0-8 | Low | `docs/distribution.md` | Referenced the personal repository owner slug. | Scrubbed in `R0.fix4`. | **CLOSED** (`f577bc55`) |

## Architecture & Regression Notes
- All 13 cherry-picks from the 4 approved sets (`tlyifn` R2+F5, `3bvedy`, `gxlnnn`+`1d36de54`, `h8baj5`) stayed strictly scoped.
- Additive-only SQLite guarantee respected (zero schema drops or renames).
- Final delta check verified `R0.fix5` (`28e10ed3`) and CI Run `46726288049` passed all 4 jobs green; verdict **APPROVE** holds for Gate G3.
