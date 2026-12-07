# R5 Security & Privacy Review Report

- **Date:** 2026-12-03
- **Verified Commit / CI Run:** `9f828e7b` — Ubuntu CI Run `47166999313` (**4/4 GREEN**)
- **Verdict:** **PASS** (both High findings and Medium ID mismatch resolved & verified)

## Security & Privacy Verification Summary
1. **Public-Release Privacy Hygiene (`R5.1`):**
   - `node scripts/privacy-check.js`: **900 files clean (0 findings)** — zero real server IPs, Tailscale hostnames, emails, tokens, or local user paths in tracked files.
   - Live server (`:3000`) and private repository visibility remain completely untouched.
2. **Self-Host Bootstrap & Docker Compose (`R5.1`):**
   - `deploy/install-selfhost.sh`: binds `HOST=127.0.0.1`, sets `BOT_WORKER_USER=bot-worker` + `systemd-creds` encryption for `plugins_key` & `auth_password`.
   - `deploy/compose.yml` & `deploy/Dockerfile.selfhost` (fixed in `9f828e7b`): now pass `AUTH_PASSWORD`, `PLUGINS_KEY`, `BOT_WORKER_USER: "bot-worker"`, `cap_add: [SETUID, SETGID, KILL]`, and `setcap cap_setuid,cap_setgid,cap_kill=ep /opt/superbot/bin/botd` alongside host loopback port binding (`127.0.0.1:3000:3000`).
3. **Local Stdio MCP Sandbox (`R5.2`):**
   - Strictly allowlisted executables (`npx`, `uvx`, `node`, `python3`, `python`, `docker` or safe `/usr/bin`/`/usr/local/bin`/`/opt/` paths), blocked shells & loader/secret env vars (`LD_PRELOAD`, `PATH`, `BOTD_TOKEN`, `PLUGINS_KEY`), `env_clear()`, `worker::apply_tokio` drop, and sealed secret storage in `plugins.secrets`.
   - **[HIGH — Closed in `9f828e7b`]** `mcp_stdio::handle` now checks `plugin.paused` & live store state and rejects paged `tools/list` before spawning `run_rpc`; `verify_stdio_tools` fails closed on unreadable tool lists; `mcp_stdio_tests` proves `StatusCode::FORBIDDEN` while paused.
   - **[MEDIUM — Closed in `9f828e7b`]** `slug_id` + `Plugins::add_stdio` enforce `valid_id(id)` (`<= 40` chars, no `__`), guaranteeing `plugins_gate` and `custom_change_gate` enforcement.
4. **Setup Wizard & Small-Org Workflows (`R5.2`–`R5.3`):**
   - `setup_wizard.rs` routes enforce `user_only(caller)?` and return booleans/labels only (zero credentials).
   - `routines.rs` Small-Org showcase templates install paused (`enabled = false`) and carry explicit `NEVER send` / approval-card boundaries verified in Rust tests and `r5-workflows.js`.
5. **Dependency Audit:** `cargo audit` CI job passed in `12s`.
