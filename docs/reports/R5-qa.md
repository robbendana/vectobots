# R5 QA Gate Report

- **Date:** 2026-12-03
- **Verified Commit / CI Run:** `9f828e7b` — Ubuntu CI Run `47166999313` (**4/4 GREEN**: `audit` 12s, `checks` 29s, `rust` 14m30s, `e2e` 37m50s)
- **Live Production Status:** Untouched (`:3000` remains on approved R4 `a24be5cf`; GitHub repo remains `private`).
- **Verdict:** **PASS** (after closing all R5 blocker findings in `9f828e7b`)

## Scope Verified (`R5.1`–`R5.3`)
1. **R5.1 Self-Host Bootstrap, Privacy Hygiene & MIT Attribution:**
   - `LICENSE` preserves upstream MIT copyright (`David Ondrej`) + derivative line; `README.md` credits David Ondrej and documents `R0`–`R5`.
   - `deploy/install-selfhost.sh`, `deploy/Dockerfile.selfhost`, and `deploy/compose.yml` checked; `scripts/privacy-check.js` passed **900 files with 0 findings**.
2. **R5.2 Guided Setup Wizard, Three-Door Connector Catalog & Local Stdio MCP:**
   - `server/src/features/setup_wizard.rs` (240L) + `server/src/features/mcp_stdio.rs` (399L) + `mcp_stdio_tests.rs` + `server/src/plugins.rs` passed all Rust workspace + `--features saas` tests.
   - Forkable `web/tokens.css` (198L) + approved non-breaking AAA UI improvements wired into `web/styles.css`, `web/login.html`, `web/claim.html`, `web/seat.html`, `web/setup/index.html`, and `web/index.html`.
   - Playwright `firstrun`, `r5-connectors`, and `e2e-a11y-smoke.js` passed cleanly on desktop and 390px phone in EN and ES (`checks` verified all 3,993+ strings translated).
3. **R5.3 Small-Org AI Automation Starter Pack (3 Showcase Workflows):**
   - `server/src/features/routines.rs` exposes 5 `core` + 3 `starter-org` templates (`email-triage-drafts`, `outreach-follow-up`, `meeting-notes-actions`), all paused on add and explicitly gated by `draft_approval`.
   - `tests/e2e/r5-workflows.js` verified API schema, desktop + 390px ES modal fit, `>= 44px`/`48px` Add button tap targets, UI installation of `email-triage-drafts` and `meeting-notes-actions`, `POST /api/routines/{id}/run`, and clean teardown.

## Initial Audit Findings & Verified Closure (`9f828e7b`)
- **[HIGH — Closed]** Paused stdio MCP plugins + paged `tools/list` now rejected at entry of `mcp_stdio::handle` (`mcp_stdio.rs`), with E2E/integration test coverage in `mcp_stdio_tests.rs`.
- **[MEDIUM — Closed]** `web/styles.css`, `web/login.html`, and `web/setup/index.html` now consume `--vb-*` variables from `web/tokens.css` with zero pill-radius regressions (`74` allowlisted in `no-pills-grep.js`).
- **[MEDIUM — Closed]** Added missing Spanish translations (`setup_wizard.rs` details, `mcp_stdio.rs` errors, `OpenRouter`) in `web/i18n/es.js`; wrapped server detail probes with `tr(...)` in `firstrun.js`.
- **[LOW — Closed]** `.fr-chip` min-height `44px`, swatch `role="radio"` + `aria-checked`, empty `bot_id` trimming in `routines::use_template`, and `tests/e2e/r5-workflows.js` expanded to test `meeting-notes-actions` UI install and `POST /api/routines/{id}/run`.

## Open Items & Owner Sign-Off
- `- [ ] R5 accepted (G3)` remains open for owner sign-off (building autonomously through R9 per D13).
