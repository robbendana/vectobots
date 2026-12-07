# R5 Code & Architecture Review Report

- **Date:** 2026-12-03
- **Verified Commit / CI Run:** `9f828e7b` — Ubuntu CI Run `47166999313` (**4/4 GREEN**)
- **Verdict:** **APPROVE**

## Architecture & Standards Checks
1. **Rust-First & Harness Agnosticism:** Backend setup readiness (`setup_wizard.rs`), local stdio MCP execution (`mcp_stdio.rs`), and Small-Org workflow catalog (`routines.rs`) live in `server/` with zero harness leakage into UI.
2. **Module Size (`<= 400` lines):**
   - `server/src/features/mcp_stdio.rs`: **399 lines** (`<= 400`)
   - `server/src/features/mcp_stdio_tests.rs`: **162 lines**
   - `server/src/features/setup_wizard.rs`: **240 lines** (`<= 400`)
3. **Additive-Only SQLite:** Zero schema drops, renames, or destructive alters; stdio configurations use `data/mcp-stdio.json` and sealed `plugins.secrets`.
4. **Forkable CSS Design System:** `web/tokens.css` provides `--vb-*` dark/light semantic tokens with `<= 14px` radii; `web/styles.css`, `web/login.html`, and `web/setup/index.html` reference `var(--vb-..., fallback)` cleanly (`no-pills-grep.js`: 74 allowlisted, 0 violations).

## Findings Resolved in `9f828e7b`
- **[HIGH — Resolved]** `mcp_stdio::handle` now checks `plugin.paused` (reloading live store state) and rejects paged `tools/list` before spawning `run_rpc`, matching `Plugins::forward`.
- **[HIGH — Resolved]** `mcp_stdio::slug_id` normalizes underscores/invalid chars to `-` and caps full IDs at `<= 40` chars, while `Plugins::add_stdio` enforces `valid_id(id)` so `split_tool`, `plugins_gate`, and `custom_change_gate` match identically.
- **[HIGH — Resolved]** Eliminated theme token shadowing across `web/styles.css`, `web/login.html`, and `web/tokens.css` (`--vb-accent: var(--vb-bone)`).
- **[LOW — Noted for cleanup]** Pre-existing `"Grok Bot"` comments in `server/src/plugins.rs` and broader `accounts.js` size left untouched cleanly as non-blocking R5 notes.
