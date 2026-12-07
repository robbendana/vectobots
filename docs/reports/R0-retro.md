# Release 0 Retrospective

**Release:** R0 — Foundation & CI (`8c777fc8` -> `main` / `release-0`)
**Date:** 2026-12-01

## Summary (5 lines for the owner)
1. **Clean foundation locked in:** Archived the stale November branch, reset `main` to match live install 29 plus 4 approved fixes, and kept your live bots untouched.
2. **Real security issues caught before moving on:** Independent reviews found and closed local secret-file leaks, unsafe archive sizing, and missing checks on paid or risky approval banners.
3. **Full cloud safety net built:** Every update now runs 1,949 server checks, a release build, dependency audit, Spanish coverage, and 96 browser/speed/accessibility tests automatically on Linux.
4. **Windows-to-Linux feedback loops took extra time:** Because the server only compiles on Linux, each test iteration waited ~13–15 minutes on GitHub Actions (~4 hours total wall time across R0).
5. **Ready for Release 1:** Gate G3 passed cleanly (QA: Pass, Code: Approved, Security: Pass), with 0 escaped defects and small pre-existing items logged cleanly for R2 (`D9`) and R4 (`D10`).

---

## Scorecard
From `python tools/doctor.py . --metrics` (snapshot immediately prior to final G3 acceptance):
- **tasks_done / tasks_total (all releases):** `12 / 26` (`100%` of R0 tasks complete)
- **gate_first_pass_rate / avg_attempts:** `0.92` (`avg_attempts: 1.25`)
- **blocked_open / tier_downgrades:** `0` / `0`
- **Escaped defects (owner-found at G3):** `0`
- **Blocking findings:**
  - Pass 1: blocked on `SEC-R0-1` (High), `SEC-R0-2` (Medium), `SEC-R0-3` (Medium/Low), `CR-R0-1..3`, and unexecuted CI release/audit/E2E gates.
  - Pass 2: blocked on `SEC-R0-3b` (Medium approval-banner edge cases).
  - Final (`28e10ed3`, CI Run `46726288049`): `0` blocking findings across QA (**PASS**), Code (**APPROVE**), and Security (**PASS**).
- **Scope drift:** `0` (all edits stayed inside R0 baseline, cherry-picks, flaky tests, CI, and gate remediation)
- **Sessions used vs budget:** `1 / 1` (none cut)
- **Owner rating:** not given

## What Worked
- **Independent 3-role reviews caught real bugs:** Pass 1 & 2 reviewers surfaced non-trivial vulnerabilities in newly cherry-picked `code_drive` and `waiting` code (`docs/reports/R0-security.md`) that unit smoke tests alone would have missed.
- **Additive-only DB & live-server discipline:** Live production bots remained 100% untouched throughout the reset and 5 remediation passes (`docs/STATUS.md`).
- **Automated full-stack CI gate:** Run `46726288049` verified `1,949` Rust tests + release binary build, `302`-crate audit (`D9`), `3,927` Spanish strings, `77/77` worker checks, `96` Playwright tests, and desktop/phone `axe-core` paint timings (`docs/reports/R0-qa.md`).

## What Hurt
- **No local Linux/Rust build toolchain on Windows:** `R0.fix4` required 4 attempts because Rust compile errors (`waiting.rs`), `i18n-extract --check` (`code_drive.rs`), `cargo audit` (`Cargo.lock`), and Linux E2E issues only surfaced in GitHub Actions (~13–15 min per cycle) (`docs/reports/R0-qa.md` Failed Run Log).
- **New CI smoke script bugs (`e2e-a11y-smoke.js`):** Needed 2 iterations for Node `spawn` `stdio` stream handling and `CARGO_PROFILE_DEV_DEBUG=0` job-level cache reuse (`f577bc55`).
- **Temporary branch checkout drift:** Checked out `handoff-live-2026-12-01` briefly during review/planning inspection, requiring an explicit switch back to `main` before tagging `release-0`.

## Friction Review
- `doctor.py --metrics` counted `friction_notes: 1` from the `- none` placeholder line under `## Friction` in `docs/STATUS.md`; no actual build-system instruction friction occurred (`0` system defects).

## Lesson Candidates (for R1–R4)
1. **Batch small fixes & pre-check strings before pushing to cloud CI:** Verify `scripts/i18n-ignore.json`, `node --check`, and `doctor.py` locally before every push to avoid burning ~15-minute Ubuntu runner cycles.
2. **Keep `CARGO_PROFILE_DEV_DEBUG=0` at job level in CI:** Ensures auxiliary Playwright scripts reuse `target/debug/botd` without triggering a second compile.
3. **Check `git branch --show-current` before closing/tagging any release.**
