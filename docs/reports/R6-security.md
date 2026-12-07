# R6 Security & Privacy Review Report

- **Date:** 2026-12-03
- **Verified Commit / CI Run:** `a4ae91a4` — Ubuntu CI Run `47184252816` (**4/4 GREEN**)
- **Verdict:** **PASS** (1 Critical, 1 High, and all 4 Low security findings from initial audit closed & verified)

## Security & Privacy Controls Verified
1. **Webhook Signature & Replay Defense (`/hooks/{id}/bridge`):**
   - Constant-time HMAC-SHA256 (`hmac::Mac::verify_slice`) checked **before** `b.enabled` and replay state (`workflow_bridge.rs`), eliminating any unauthenticated pause-state oracle (`401` on invalid signature even when paused).
   - Overflow-safe `MAX_SKEW_SECS = 300` timestamp check (`ts < now_s - MAX_SKEW_SECS || ts > now_s + MAX_SKEW_SECS`, verified against `i64::MIN` without panic), atomic nonce table uniqueness (`NONCE_TTL_SECS = 600`), 64KB body cap (`DefaultBodyLimit::max` + handler check), and zero `hmac_key` leakage across list/run/SSE endpoints.
2. **SSRF, DNS-Rebinding & Redirect Protection (`review_browser.rs`, `workflow_bridge_net.rs`):**
   - **[HIGH — Closed in `a4ae91a4`]** Expanded `is_blocked_web_fetch` to reject userinfo (`user:pass@`), `.local` domains, `0.0.0.0/8`, `192.0.0.0/24`, `198.18.0.0/15`, `240.0.0.0/4`, `fec0::/10`, NAT64 `64:ff9b::/96`, 6to4 `2002::/16`, Teredo `2001::/32`, and IPv4-compatible IPv6 addresses.
   - Outbound delivery (`post_signed_webhook`) validates scheme (`https` outside `cfg!(test)` loopback) and allowlist host/subdomains, resolves DNS via `plugins::resolve_public` (rejecting any private/loopback DNS result), and pins the validated IP via `reqwest` `.no_proxy().resolve(&bare_host, addr)` with `.redirect(Policy::none())`.
3. **RBAC & Approval Pause Integrity:**
   - Bridge creation, pause/resume, deletion, run history, and Bot Blueprint export/import enforce `user_only(caller)?` (`403` for `Caller::Bot`). `GET /api/bridges` restricts `Caller::Bot` to `?bot_id=<id>`, and `POST /api/bridges/{id}/trigger-outbound` enforces `from == b.bot_id`, `!paused`, and `review_shell_cmds.rs` human approval via `botctl bridge trigger`.
   - Approval answers in `runner.rs` require `by_user = true` and single pick; `on_approval_answered` atomically updates `WHERE id = ? AND status = 'awaiting_approval'` to prevent duplicate callback delivery; `delete_bridge` purges associated `workflow_runs` and `workflow_nonces`.
4. **Blueprint Zero-Secret & Rule Safety (`blueprints.rs`, `blueprints_tests.rs`):**
   - **[CRITICAL — Closed in `a4ae91a4`]** Mapped `"deny"` -> `"block"`, accepted only `"ask" | "block"`, excluded `is_never` kinds, and verified via `rules::precheck` that imported destructive rules return `Res::Block` (never silent `Res::Allow`).
   - Word-boundary `scrub_secrets` redacts API keys, webhook secrets, GitHub/Slack/GitLab/GCP tokens, and case-insensitive `Bearer `/`Basic ` headers; exports include `nosniff`, `private, no-store`, `no-referrer`; imported routines start paused (`enabled = false`).
5. **XSS & Public-Repo Privacy Hygiene:**
   - Door 3 UI escapes all rendered data via `esc(...)`.
   - `node scripts/privacy-check.js`: **910 files clean (0 findings)**; `cargo audit`: CI green (`14s`). Live server (`:3000`) and private GitHub visibility remain untouched.
