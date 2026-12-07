# R6 QA Gate Report

- **Date:** 2026-12-03
- **Verified Commit / CI Run:** `a4ae91a4` — Ubuntu CI Run `47184252816` (**4/4 GREEN**: `audit` 14s, `checks` 26s, `rust` 12m35s, `e2e` 11m22s)
- **Live Production Status:** Untouched (`:3000` remains on approved R4 `a24be5cf`; GitHub repo remains `private`).
- **Verdict:** **PASS** (initial QA Gate blockers from `005d1434` closed and verified in `a4ae91a4`)

## Scope Verified (`R6.1`–`R6.2`)
1. **R6.1 Two-Way Signed `n8n` / `Make` / `Zapier` Bridge with Phone Approval Pause:**
   - `POST /hooks/{id}/bridge` enforces 64KB limit, constant-time HMAC-SHA256 (`X-SuperBot-Timestamp`, `X-SuperBot-Nonce`, `X-SuperBot-Signature`), `±300s` replay window, DB nonce uniqueness, `"detached": true` Approval Pause cards in **Today**, optional `prompt`/`task` dispatch as untrusted external data on approval or non-risky execution, atomic single-fire transitions (`WHERE status = 'awaiting_approval'`), lifecycle cleanup on `expired` / `waiting_changed`, and signed resume/halt callbacks.
   - Bots can inspect their own bridges (`botctl bridge list`) and send outbound signed webhooks (`botctl bridge trigger <id> <url>`) strictly gated by `review_shell_cmds.rs` (`send_message`, `workflow-bridge`) and ownership (`v["from"] == b.bot_id`), tested in `cli::bridge::tests`, `review_shell_tests`, and `workflow_bridge_tests`.
2. **R6.2 Portable Bot Blueprint Export & Import with Zero-Secret Scrubbing:**
   - `GET /api/bots/{id}/blueprint` (`?format=json` & `?format=md` with `nosniff`, `no-store`, `no-referrer` headers) exports role, soul, rules, paused routines, Stdio/MCP connector hints (`url.starts_with("stdio://")`), and bridge hints with word-boundary `scrub_secrets` (zero API keys, bearer/basic tokens, webhook secrets, chat logs, or memories).
   - `POST /api/bots/blueprint/import` creates a deduplicated Bot with paused routines (`enabled = false`), mapped safe rules (`ask`/`block` only, `is_never` excluded), and starter JSON blueprints (`n8n`, `Make`, `Zapier`) with HMAC header placeholders.
3. **Door 3 UI, Mobile & E2E (`tests/e2e/r6-bridge.js`):**
   - Tested desktop Door 3 bridge creation + one-time `whsec_...` secret, bad signature (`401`), SSRF metadata callback (`400`), valid webhook (`202`), nonce replay (`401`), 390px phone Today **Approve** (`completed`) + **Deny** (`denied`) taps, Spanish (`es`) 390px phone Door 3 (`0` horizontal overflow, `>= 44px`/`48px` tap targets), and JSON/MD Blueprint export + UI import round-trip.

## Findings Closed in `a4ae91a4`
- **[HIGH — Closed]** Added `server/src/cli/bridge.rs` (`botctl bridge list | trigger`), Bot `?bot_id=` scoping & ownership enforcement in `workflow_bridge.rs`, and `review_shell_cmds.rs` approval gate (`workflow-bridge`).
- **[HIGH — Closed]** Wired `inbound_hook` optional `prompt`/`task` execution (`enqueue_bridge_prompt` with untrusted-data framing) + structured resume/halt callbacks on both Pause Approve and non-risky paths.
- **[MEDIUM — Closed]** Added end-to-end `Deny` halt tests in both `workflow_bridge_tests.rs` and `tests/e2e/r6-bridge.js`, Spanish Door 3 phone E2E coverage, complete `es.js` error strings, `"Custom Webhook"` / `r.decision` UI translation, and `on_card_answered` (`"expired"`) + `on_waiting_changed` lifecycle sync.

## Open Items & Owner Sign-Off
- `- [ ] R6 accepted (G3)` remains open for owner sign-off (continuing autonomous CI build into R7).
