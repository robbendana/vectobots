# R6 Code & Architecture Review Report

- **Date:** 2026-12-03
- **Verified Commit / CI Run:** `a4ae91a4` — Ubuntu CI Run `47184252816` (**4/4 GREEN**)
- **Verdict:** **APPROVE** (Critical and High architecture findings from initial review resolved cleanly in `a4ae91a4`)

## Architecture & Standards Checks
1. **Rust-First & Harness Agnosticism (`AGENTS.md`):** Signing, replay prevention, SSRF/DNS validation, approval pause dispatch, secret scrubbing, blueprint cloning, and `botctl bridge` CLI live cleanly in Rust; Door 3 UI in `web/features/accounts.js` is a thin presentation layer.
2. **Module Sizes (`<= 400` lines):**
   - `server/src/features/workflow_bridge.rs`: **391 lines** (`<= 400`)
   - `server/src/features/workflow_bridge_net.rs`: **99 lines** (`<= 160`)
   - `server/src/features/blueprints.rs`: **296 lines** (`<= 400`)
   - `server/src/cli/bridge.rs`: **63 lines** (`<= 100`)
3. **Additive-Only SQLite & Zero Trademarks:** Strictly `CREATE TABLE IF NOT EXISTS` (`workflow_bridges`, `workflow_nonces`, `workflow_runs`, `workflow_runs_msg` index) with zero drops/renames and zero "Grok" mentions.
4. **UI Tokens & Radii:** Door 3 CSS uses `var(--r-p)` / `var(--r-f)` tokens (`no-pills-grep.js`: `74` allowlisted, `0` violations) and `>= 44px`/`48px` tap targets.

## Findings Resolved in `a4ae91a4`
- **[CRITICAL — Resolved]** Fixed `import_blueprint_doc` rule decision mapping (`"deny"` -> `"block"`, allowing only `"ask" | "block"`, rejecting `"allow"` and invalid strings), aligned `target <= 120` / `note <= 200` / control-char guards with `rules.rs`, and emitted `{ "type": "rules" }`. Verified in `blueprints_tests.rs` via `rules::precheck` returning `Err(_)` (proven `Res::Block`).
- **[HIGH — Resolved]** Added `"detached": true` to bridge approval cards so unrelated Bot runs completing never expire pending bridge approvals via `runner::expire_run_cards`, and implemented `on_card_answered("expired")` + `on_waiting_changed` sync.
- **[MEDIUM — Resolved]** Fixed `connectorHints` stdio detection (`url.starts_with("stdio://")`), added word-boundary & case-insensitive scheme matching in `scrub_secrets` (verified `"task-manager"` stays intact), aligned profile clipping to `FIELD_MAX = 600`, added download security headers (`nosniff`, `private, no-store`, `no-referrer`), cleaned `workflow_runs` in `delete_bridge`, and added Door 3 focus preservation (`door3Focused` / `bridgesDirty` / `bridgesLoading`).
