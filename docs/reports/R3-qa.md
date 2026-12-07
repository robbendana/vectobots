# Release 3 QA Report — VectoCode Worktrees, Structured Briefs & Verified Deploy Receipts

- **Commit:** `8d169a52` (`R3.1` `ff642041`, `R3.2` `1238118c`, `R3.3` `b4839b38`, `R3.fix1` `8d169a52`)
- **Date:** 2026-12-02
- **CI Verification:** GitHub Actions Run `47023430439` — **4/4 jobs green** (`checks` 11s, `audit` 10s, `e2e` 13m1s, `rust` 12m44s)
- **Target Scope:** Isolated test instance only (`<test-server>:3199`); live production `botd.service:3000` (`PID 175300`) verified untouched.

---

## 1. Automated Verification Summary (CI Run `47023430439` on `8d169a52`)

| Job | Scope | Result | Measured Output |
| :--- | :--- | :--- | :--- |
| **`rust`** | Full workspace test suite + release build (`botd`) | **PASS** | **2,010 passed, 0 failed, 4 ignored** (`75` + `1785` + `40` + `2` + `22` + `38` + `0` + `8` + `29` + `10` + `1` + `0`) + release `botd` build clean |
| **`checks`** | `tests/i18n-unit.js`, `scripts/i18n-extract.js --check`, `checkpoint/test/*.test.js`, `tools/doctor.py .` | **PASS** | i18n unit checks pass; **3,967 texts found, all have Spanish**; **77/77** Cloudflare checkpoint worker tests pass; **Doctor: 0 FAIL, 1 WARN** (`AGENTS.md` example placeholder) |
| **`audit`** | `cargo audit` against RustSec advisory DB | **PASS** | Loaded **1,596 security advisories**; **3 allowed warnings**, **0 unignored errors** (baseline `D9` notices allowed under `.cargo/audit.toml`) |
| **`e2e`** | Playwright R0 + R1 UI flows + `scripts/e2e-a11y-smoke.js` | **PASS** | **`PASS 100  FAIL 0  SKIP 1`** across `chat, approvals, phone, code, attach, voicetalk, updates, limits, spanish, sidebar-patch, r1-flows` |

### Browser Accessibility & First-Paint Smoke (`scripts/e2e-a11y-smoke.js`)
- **Desktop (`1280px`):** `paint=744ms`, `nav=1616ms`, `overflow=false (1280/1280)`, `errors=0`, `axe={"critical":0,"serious":1,"moderate":1,"minor":0}` (`serious:nested-interactive(1)`, `moderate:page-has-heading-one(1)` — tracked to `R4.3`).
- **Phone (`390px`):** `paint=608ms`, `nav=1499ms`, `overflow=false (390/390)`, `errors=0`, `axe={"critical":0,"serious":0,"moderate":1,"minor":0}` (`moderate:page-has-heading-one(1)` — tracked to `R4.3`).

---

## 2. Targeted Release 3 Verification (`<test-server>:3199` Isolated Copy)

- **`R3.1` Per-Task Git Worktrees (`ff642041`):**
  - Parallel tasks (`task-a`, `task-b`) write concurrently to the same path inside isolated sibling `worktrees/<task-id>` directories (`worktree/<task-id>` branches) with independent per-worktree `copy_lock`s while `repo/` remains clean.
  - Deploying committed `task-a` succeeds cleanly while uncommitted changes sit in `worktrees/task-b` (zero dirty-working-tree deploy refusals).
  - Targeted suites passed: `features::code_worktree` (3), `features::code_build` (41), `features::code_land` (27), `features::code_hood::tests` (39), `cli::code::tests` (18), `features::code_tools` (14).
- **`R3.2` Structured Task Briefs (`1238118c`):**
  - Added `/vc/projects/{id}/briefs` (`list`, `open`, `show`, `submit`) and `botctl code brief` CLI storing lossless goals, scopes, acceptance checks, risk tiers, real `numstat` diffs, redacted test logs, and validated preview links in `vectocode-briefs.sqlite`, while posting `<= 40`-word plain summaries to team chat.
  - Targeted suites passed: `features::code_brief` (2), `features::code_build` (41), `features::groups` (60), `cli::code::tests` (18).
- **`R3.3` Free Checks, Adaptive Escalation & Verified Receipts (`b4839b38` + `8d169a52`):**
  - End-to-end R3 acceptance test (`r3_end_to_end_worktree_brief_checks_preview_approve_and_verified_main_sha`) passed on a lean `1 Lead + 1 Builder` team with zero separate AI Reviewer, automated `git diff --check` + secret scan, static Preview verification, owner card approval, and verified remote `main` SHA receipt.
  - High-risk escalation verified (`needs_review` records standalone `huddle`/`code_review` session for Reviewer); fail-closed `verify_main_sha` test verified mismatched remote SHA refuses completion.
  - Release `botd` + `botctl` build (`7m31s`) deployed to `:3199/healthz` (`8d169a52`, `voice_v2 ready: true`). Live `botd.service:3000` (`PID 175300`) verified `active` and untouched.

---

## 3. Gate Verdict

- **Automated R3 Gate:** **PASS**
- **Owner Live Sign-off (G3):** **OPEN** (`- [ ] R3 accepted (G3)` left unchecked for owner morning review before any promotion to live `:3000`).
