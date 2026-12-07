# Design: SuperBot (VectoBots & VectoCode)

## 1. Architecture

**Principle:** Rust owns all state, permissions, billing, scheduling, process isolation, and external provider streams; the browser (`web/`) stays a thin, fast reactive view over HTTP + SSE/WebSocket.

```text
+-------------------------------------------------------------------------+
| CLIENT (Android Chrome PWA / Laptop Browser over Private Tailscale)     |
| - Vanilla JS UI (web/app.js + web/features/*) + EN/ES i18n              |
| - Duplex Audio Worklet (16kHz PCM mic + VAD barge-in) + Audio Queue     |
+-------------------------------|-----------------------------------------+
                                | HTTPS (Tailscale) + Cookie Auth / SSE / WS
                                v
+-------------------------------------------------------------------------+
| SERVER CORE: botd (Rust / Axum, Linux user: superbot)                   |
| - Auth, Approval Gate (review.rs), Limits, Billing, Cron, Vault, GitHub |
| - SQLite WAL Pool (app.sqlite + domain DBs; additive migrations only)   |
| - Voice v2 Pipeline: WS -> Google Cloud STT -> Bot Brain -> Chirp 3 TTS |
| - Adapters: claude.rs | codex.rs | pi.rs | agy.rs (R1)                  |
+-------------------------------|-----------------------------------------+
                                | Spawned as restricted Linux user: bot-worker (R2)
                                v
+-------------------------------------------------------------------------+
| SANDBOXED BOT HARNESSES & TOOLS                                         |
| - claude / codex / agy CLI (workspace + assigned VectoCode worktrees)   |
| - Zero OS read on Vault DB, backups, keys/, or server systemd creds     |
+-------------------------------------------------------------------------+
```

**Stack:**
| Area | Choice | Reason |
| --- | --- | --- |
| Backend & CLI | Rust (`botd`, `botctl`, `botupdate`) + `axum` + `tokio` | Existing codebase (`AGENTS.md`: Rust first) |
| Database | SQLite (`rusqlite`, WAL mode, additive-only schema) | Single-file backups & instant rollback compatibility |
| Frontend | Vanilla JS/CSS (`web/`) + lightweight static check (`esbuild` / `tsc --checkJs` in R4) | Fast mobile PWA; preserves existing UI/i18n |
| Live Voice (R1) | Google Cloud Streaming STT + Direct Brain Stream + Chirp 3 HD TTS | Eliminates Gemini Live brain drift, 10-min drops, ~10x cost drop |
| Antigravity (R1) | Official `agy` CLI (`--output-format stream-json`, `--conversation`) | Native compliance + connector inheritance; verified against `agy` docs |
| CI & Packaging | GitHub Actions (`ubuntu-latest`) + systemd/Caddy/Tailscale | Target runtime is Ubuntu 24.04; local dev runs Windows + CI |

**Data model:**
- `app.sqlite`: `bots`, `messages`, `groups`, `rooms`, `huddles`, `usage`, `voice_calls`, `limit_rows`, `limit_ledger`, `mem_*`, `spinups`, `runs`, `vc_*`.
- Separate DBs: `github.sqlite`, `passwords.sqlite` (encrypted via `vault_key`), `vectocode.sqlite`, `vectocode-hood.sqlite`, `vectocode-env.sqlite`.
- Computed (never stored permanently without source rows): monthly/daily spend totals from `usage`/`voice_calls`/`limit_ledger`.
- Money: USD floats currently in legacy schema (new calculations rounded carefully and gated deterministically before calls); **Dates:** `notes::today(app)` / `owner_tz(app)` helper for owner timezone (`America/Mexico_City`).
- **Rule:** Database migrations ONLY ADD tables or columns; never drop or rename.

**Integrations:**

| Service or AI | Reads | Changes | Approval | Cost |
| --- | --- | --- | --- | --- |
| Anthropic / DeepSeek / OpenRouter / Gemini APIs | Chat context, memory | Replies | Monthly API limit + Bot caps | Pay-per-token (logged in `usage`) |
| Claude / ChatGPT Subscriptions | Chat context, repo files | Workspace/worktree files | PreToolUse review card for risky actions | Subscription (tracked) |
| Official `agy` CLI (R1) | Chat context, inherited AGY MCP connectors | Workspace/worktree files, AGY tools | PreToolUse hook mapped to `botctl review` | Owner's Google AI Ultra plan |
| Google Cloud STT + Chirp 3 HD TTS (R1) | Mic audio / Bot reply text | None | Monthly voice cap | ~9 cents per 10-min call |
| GitHub App | Repos, PRs, checks | Work branches, `main` (on Deploy) | Explicit owner approval for `main` push | Free |
| Google Workspace / Notion / Vault | Emails, calendars, Drive, Vault entries | Archive/label, Notion notes | Card required for external sends/deletes/financials | Included |

**Commands:**
- `start`: `cargo run -p botd` (Linux/WSL server)
- `check` (local Windows): `node tests/i18n-unit.js`, `node --test checkpoint/test/*.test.js`, `node --check web/**/*.js`, `python tools/doctor.py .`
- `check` (CI Ubuntu): `cargo test --workspace --no-fail-fast`, `node tests/i18n-unit.js`, `node scripts/i18n-extract.js --check`, `node --test checkpoint/test/*.test.js`, `python3 tools/doctor.py .`
- `e2e`: `scripts/e2e.sh` (Ubuntu + Playwright Chromium + `axe-core` checks)
- `audit`: `cargo audit` (planned in CI) + `git ls-files` secret scan
- `build`: `cargo build --release -p botd` (embeds `BOTD_BUILD_COMMIT` into `/healthz`)

**Risks (which become R1 probe tasks):**
1. **Official `agy` headless auth & `PreToolUse` hook contract on Linux:** `agy` CLI docs state OAuth subscription tokens use D-Bus Secret Service on Linux (can fail with locked keyring under headless `systemd`) and `PreToolUse` uses `{toolCall: {name, args}}` instead of Claude's `tool_input`. **Probe R1.1** before building full `agy.rs`.
2. **Real-path duplex latency & barge-in with Google STT + Brain + Chirp 3 HD TTS:** Must verify end-to-end latency (<2.5s first audio), <50ms barge-in flush, and zero stuck `status` events on a real call with real Google endpoints (never `FAKE_WS` alone). **Probe R1.2**.

## 2. Testing and QA

| Layer | Covers | Tool |
| --- | --- | --- |
| Unit & Integration (Rust) | DB invariants, limits, `review.rs`, `voice_v2` chunker/barge-in, `agy` NDJSON parser, `update.rs` | `cargo test --workspace` (Linux CI) |
| Worker & i18n (JS) | Cloudflare `checkpoint`, EN/ES key parity & untranslated string check | `node --test`, `tests/i18n-unit.js`, `scripts/i18n-extract.js --check` |
| End-to-End & Accessibility | Core user flows at desktop & 390px phone widths, keyboard & axe checks | `scripts/e2e.sh` (Playwright) |
| Real-Path Voice Gate (R1+) | Real mic/audio -> Google STT -> real Bot brain -> Chirp 3 TTS (EN & ES, 15+ min call) | Manual + instrumented real-call check on test copy |

Coverage target: >=80% on newly refactored modules (`voice_v2`, `adapters/agy`, OS sandbox wrapper, `review.rs` core, `worktrees`). Fakes: scripted adapter/STT/TTS mocks for deterministic unit/CI tests; real endpoints strictly required before any voice G3 sign-off.

QA checklist: Android phone (390px) + desktop browser · light & dark themes · keyboard navigation · no serious accessibility violations · <2s first paint · keyboard stays closed during voice calls.

## 3. Security

**Assets:** Encrypted Vault entries (`passwords.sqlite` + `vault_key`), API keys (`keys/`, systemd creds), OAuth tokens (Google/GitHub/Claude/Codex/AGY), `/home/superbot/backups`, `app.sqlite` Bot memories/chats, owner financial/email access.
**Entry points:** Axum HTTP/SSE/WS endpoints, `/hooks/*` webhooks, Bot-spawned shell/CLI subprocesses, MCP plugin tools, browser `web/` UI.
**Trust boundaries:** (1) Owner browser over Tailscale (`Caller::User`) vs. public webhook/login endpoints; (2) `botd` (`superbot` service owner) vs. spawned Bot harnesses & scripts (`bot-worker` user in R2); (3) Untrusted external text (web pages, emails, repo files) read by Bots vs. tool execution gate.

| # | Threat | Control | Verified by |
| --- | --- | --- | --- |
| T1 | Bot script reads `passwords.sqlite`, `keys/`, or deletes backups | Run Bot harnesses/shells as unprivileged Linux user `bot-worker` with strict OS permissions (R2) | Red-team OS permission test in R2 |
| T2 | Exposed legacy API key in older transcripts (`HANDOFF` §5.3) | Owner verified deletion on 2026-11-30; confirm active Google AI Studio keys only & document in `decisions.md` | Checked in R0 (`D7`) |
| T3 | Bot approves its own risky card or escalates its own AI provider/spend | Separate `Caller::Bot` vs `Caller::User`; block voice auto-approval; lock `PATCH /api/bots/{id}` provider/model changes to `Caller::User` (R2) | Unit tests in `main.rs` & `review.rs` |
| T4 | Prompt injection inside emails/repos triggers external sends/spending | Treat external content as data; mandatory `PreToolUse` / `botctl review` card for spend, send-as-owner, permanent deletes, `main` push | `aetherflow_contract.rs` + `review` tests |
| T5 | Bot token eavesdrops on all chats/approvals via `/api/events` or unauthenticated loopback | Restrict `/api/events` SSE to `Caller::User` (R2) and tighten `Sec-Fetch-Site` checks | Route auth unit tests in R2 |
| T6 | Runaway API/voice spend | Deterministic `all_limits` monthly/daily caps checked before every LLM/voice/dream run | `all_limits.rs` & `dream_tests.rs` |
| T7 | Secret leaked to git history or `/healthz`/UI | `.gitignore` rules, `git ls-files` check, secret redactor (`code_hood.rs`), encrypted creds only | CI check + pre-commit secret check |

**Controls:** Session cookie (`HttpOnly; SameSite=Lax`) or HTTP Basic behind Tailscale; schema/length validation on all routes & tool arguments; zero plaintext secrets in repo; nightly + pre-install backups in `/home/superbot/backups` never deleted; rate limiting on login & burst loops.

**Privacy:**

| Data | Stored where | Kept how long | Shared with |
| --- | --- | --- | --- |
| Chats, memories, `USER.md` | Server `app.sqlite` & `bots/` | Until deleted by owner | Active AI provider for that Bot's turn only |
| Live voice audio | Streamed transiently | Not persisted permanently (transcript saved in `app.sqlite`) | Google Cloud STT & Chirp 3 HD TTS |
| Vault passwords | `passwords.sqlite` (encrypted via `vault_key`) | Until deleted by owner | Typed directly into browser login pages; never shown to Bots |

**Severity policy:** Default AI Build System rules (`stages/3-build.md`).
