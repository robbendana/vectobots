# Release 4 Code Review (`R4.1` – `R4.3`)

_Date: 2026-12-02 · Range reviewed: `b03efa99..dcc3b912` · Reviewer: Automated Code & Architecture Review_

## Verdict: **PASS** (verified on CI Run `47035487006`, 4/4 jobs green)

Release 4 quarantined parked multi-user/billing SaaS modules behind Cargo's optional `saas` feature (`default = []`), cut standard 1-on-1 chat system prompt overhead by **43.8%–46.6%** via contextual injection, added static TypeScript `checkJs` linting across 203 JS files, eliminated all remaining desktop/mobile accessibility violations (`critical=0, serious=0, moderate=0`), and resolved Spanish activity template holes.

---

## 1. File-Size & Architecture Audit

All **4** new or refactored Release 4 files stay well below the `400`-line limit:

| Status | Lines | File | Result |
| --- | ---: | --- | --- |
| New | 176 | `server/src/saas_off.rs` | Pass (`<= 400`) |
| New | 86 | `server/src/features/prompt_tests.rs` | Pass (`<= 400`) |
| New | 69 | `scripts/js-check.js` | Pass (`<= 400`) |
| Updated | 185 | `scripts/e2e-a11y-smoke.js` | Pass (`<= 400`) |

Zero new Cargo dependencies added (`packrun` made optional under `saas = ["dep:packrun"]`).

---

## 2. Design & Bugs Caught During Review

1. **Cargo `saas` Feature Gating & DB Preservation (`server/Cargo.toml`, `saas_off.rs`, `main.rs`, `features/mod.rs`):**
   - `claim`, `license`, `license_cli`, `openai_bridge`, `packs`, `slack`, `seat_gate`, `seats`, `membership`, and `packrun` compile only when `--features saas` is passed; `features::limits` (the 5h/weekly subscription usage meter) stays enabled in personal mode.
   - Fixed a subtle ownership semantic bug caught by `artifacts` tests: `saas_off::seats::may_publish_over` returns `true` for the single owner (non-seat runs own all artifacts), allowing normal artifact revisions to publish while keeping seat restrictions under `--features saas`.
   - `saas_off::preserve_saas_tables` runs in `features::migrate` so all 10 SaaS SQLite tables (`seats`, `seat_*`, `license_waiting`) remain intact on disk with zero `DROP` or `RENAME` statements.
   - `web/app.js` exposes `MB.saas = state.saas === true`, hides `["seats", "seatteam", "plan"]` from Settings and quick-search, and short-circuits `/api/license` / `/api/seats` polling in `web/features/shell.js` and `web/features/seats.js` to avoid 404 console errors.
2. **Contextual Prompt Injection & Shared Query Helpers (`features/artifacts.rs`, `routines.rs`, `prompt_tests.rs`):**
   - Added shared helpers `artifacts::has_for_bot` and `routines::has_for_bot` reused across `artifacts.rs`, `live.rs`, `board_comments.rs`, `routines.rs`, and `triggers.rs` so dormant modules omit heavy boilerplate on idle 1-on-1 chats while activating automatically when a Bot has artifacts or routines.
   - Preserved `lanes.rs`, `memory.rs`, `proactive.rs`, all safety rules, and all `botctl` command names.
3. **Real Bugs Caught & Fixed in `R4.3`:**
   - **Shadowed keys (`web/seat.js:16,45`):** `js-check.js` `TS1117` caught a duplicate `busy:` key in both EN and ES message maps where the rate-limit message overwrote the busy-queue notice (`t("busy")`).
   - **Pill corner violation (`web/features/voice.css:288`):** `no-pills-grep.js` caught `.vc-v2 .vc-hold { border-radius: 999px }` (`BUTTON-STYLE.md` violation); changed to `var(--r-c, 12px)`.
   - **Accessibility (`web/features/frame.js`, `frame.css`, `tidy.css`, `tidy-home.css`, `web/index.html`):** Moved interactive `role="button"`/`tabindex="0"`/`aria-expanded` off parent `.sb-label`/`.rm-label` containers onto sibling `.eyebrow` spans (closing `serious:nested-interactive(1)`) and added `<h1 class="sr-only" id="chat-heading">{{product}}</h1>` in the chat header (closing `moderate:page-has-heading-one(1)`).
   - **Spanish templates (`server/src/main.rs:1374`, `web/i18n/es.js`, `tests/i18n-unit.js`):** Replaced dynamic `({})` actor hole with explicit `(by you)` and `(by a Bot)` variants and verified Spanish lookups in `i18n-unit.js`.
