# Current state: SuperBot (VectoBots & VectoCode)

_Review date: 2026-12-01. Branch evaluated: `handoff-live-2026-12-01` (`8c777fc8`, parent `1a8a891c` = live install 29). Read-only inspection; zero files changed during review._

> **Owner summary:** Your app already works well for daily chats, memory, Google tools, and coding — and all 4 live Bots and their data are intact. However, the live voice system has never passed a real call because it routes through a separate AI brain instead of each Bot's own brain, and the codebase carries heavy unused multi-user selling features, a brittle safety parser, and a database lock hazard. We recommend a phased in-place refactor (Releases 0 to 4) rather than rebuilding from scratch, preserving every Bot, memory, and database table.

## What it is today
Self-hosted Rust workspace (`server`, `laptop-helper`, `packrun`) plus a vanilla JS/CSS web app (`web/`) and a small Cloudflare helper worker (`checkpoint/`). Connects to Claude Code, Codex, Pi, Google Gemini Live, GitHub App, Google Workspace, Notion, and Windows laptop control over Tailscale.

## Size and shape

| Measure | Value |
| --- | --- |
| Server Rust files | 195 `.rs` files + 16 embedded templates (122,378 lines across 69 feature modules) |
| Web frontend files | 141 files in `web/features/` (33,963 lines) + `web/app.js` (3,962 lines) + `web/i18n/es.js` (4,400 lines) |
| Top 5 largest files | `rooms.rs` (4,677), `web/i18n/es.js` (4,400), `web/app.js` (3,962), `code_hood.rs` (3,781), `code_env.rs` (3,277) |
| Data stores | SQLite (`app.sqlite`, `github.sqlite`, `passwords.sqlite`, `vectocode*.sqlite`) + `bots/`, `artifacts/`, `code/`, `USER.md` |
| Tests | 1,925 Rust tests (`server` 1,817, `packrun` 86, `laptop-helper` 22); 92 registered Playwright E2E specs; 7 Cloudflare worker tests; Linux required for `server`/`packrun`/E2E |

## Features that exist
- 1-on-1 customizable Bots with persistent memory (`USER.md`, Markdown notes, vector recall), Group chats, Huddles, and Sprints.
- Live 1-on-1 voice (`voice.rs` / `voice.js`) using Gemini Live ephemeral WebSockets, plus walkie-talkie (`voicetalk.js`).
- VectoCode coding projects with Lead + Builder roles, GitHub integration, preview frames, and `main` deploy.
- Today feed, approval cards, Vault logins, Windows laptop helper, Costs/Limits tracking, and connected MCP apps.

## Problems

### Blocking the main use case
1. **Voice uses a separate brain:** Gemini Live handles speech and calls `ask_bot` as a tool, causing 8–101s waits, 10-minute WebSocket disconnects, card repeats, stale stopped jobs, and a `bot` vs. `status` SSE mismatch (`voice.js`). Voice runs set `typed = false`, blocking Chief-of-Staff team spin-ups.
2. **No Antigravity adapter yet:** Only `claude`, `codex`, and `pi` adapters exist in `server/src/adapters/`.
3. **Stale `main` & unmerged queue:** `origin/main` sits 2 weeks behind live (`f7d3ce38`), while 240+ branches sit unmerged.

### Quality
1. **Single-mutex SQLite hazard:** `app.db` uses one non-reentrant `Mutex` (`db.rs`), plus 5 separate static mutexes across `code*`/`github`/`passwords`.
2. **2,532-line regex safety parser (`review.rs`):** Causes false approval popups while all Bots share one Linux user (`superbot`).
3. **2 known flaky Rust tests:** Git `index.lock` coarse-mtime race and dream monthly cap UTC vs. owner timezone mismatch.
4. **Zero CI automation:** No `.github/workflows/` exists yet; `web/` has no syntax/bundle gate prior to Playwright.

### UX and scope
1. **Unused multi-user bloat & UI clutter:** `seats`, `license`, `claim`, `slack`, `packs` add thousands of lines and extra menus.
2. **22 unconditional `prompt()` injections:** Every Bot turn receives instructions for unrelated features (`runner.rs`).
3. **40-word VectoCode team chat limit:** Forces coding teams through short group-chat bubbles while sharing one mutable repo copy.

## Security snapshot

| Finding | Severity | Where |
| --- | --- | --- |
| Possible unrotated legacy Google API key referenced in history transcripts (owner confirmed deleted 2026-11-30; log verification) | High (verify rotation) | `HANDOFF-2026-12-01.md` §5.3 |
| All Bots execute shell commands under the shared `superbot` Linux user (OS access to data/backups) | High | `HANDOFF-2026-12-01.md` §6.1, `seat_gate.rs` |
| Loopback server without configured password grants `Caller::User` to unauthenticated local requests | Medium | `server/src/main.rs:138-141` |
| `GET /api/events` SSE stream lacks `user_only`; Bots can observe global messages/cards | Medium | `server/src/main.rs:298, 918` |
| `PATCH /api/bots/{id}` allows a Bot token to alter its own model/provider/effort | Medium | `server/src/main.rs:1311-1343` |
| Inconsistent `Sec-Fetch-Site` check across non-VectoCode API endpoints; credential login uses global backoff | Low | `server/src/main.rs:465`, `session.rs:231` |
| Tracked `.env*` secrets scan across 960 files | Clean (0 real secrets) | `.gitignore`, `git ls-files` |

## Recommended approach
**Refactor in place across 5 small releases (`R0 -> R4`)**, starting from live commit `8c777fc8`. Rebuilding from scratch would throw away working memory, Vault, GitHub App, and 1,925 tests; incremental releases protect every live Bot and allow verified rollbacks at every step.

## What's worth reusing

| Code | Reuse? | How |
| --- | --- | --- |
| `adapters/` + `runner.rs` + `providers.rs` | Yes | Extend `adapters/` with `agy.rs`; pin billing provider |
| `memory.rs`, `recall.rs`, `notes.rs`, `passwords.rs`, `github.rs` | Yes | Keep intact; migrate `db.rs` to WAL read/write pool in R2 |
| `voice.rs` & `voice.js` | Reference only | Replace Gemini Live two-brain loop with Rust STT -> Brain -> Chirp 3 HD TTS (`voice_v2`) |
| `review.rs` | Refactor | Replace bash regex guards with `bot-worker` Linux user in R2; keep ~400L external side-effect gate |
| `seats.rs`, `license.rs`, `claim.rs`, `slack.rs`, `packs.rs` | Quarantine | Keep behind `#[cfg(feature = "saas")]` (off by default); keep DB tables intact |
