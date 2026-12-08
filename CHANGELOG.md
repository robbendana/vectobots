# Changelog

Format: one entry per accepted release. Newest first.

## [v0.1.1] - 2026-12-08

_Verified across `1,849` Rust workspace tests (`0` failed, `4` ignored), `cargo check --features saas`, `213` static-checked JS files, `4,220` EN/ES translation keys, `0` privacy-check findings (`953` files), and live single-host Linux server proofs (`botctl mcp-bridge` + Antigravity/Codex MCP tools, Xvfb screen startup, and startup job settlement)._

### Fixed
- **MCP Bridge & Subscription Connectors for Antigravity and Codex:** Added `botctl mcp-bridge` stdio-to-HTTP proxy with per-Bot SSRF path validation, `Mcp-Session-Id` persistence, chunked + SSE parsing, and per-Bot isolated `HOME` (`agy-home`) in `adapters/agy.rs` and `-c mcp_servers` overrides in `adapters/codex.rs`, keeping VectoBots apps working across all harnesses while gating subscription connectors via `inherit_apps`.
- **Non-Builtin Connector Permission Inference (`needs_for`):** Applied own-name prefix stripping, `RISKY` word checks (including `"access"`), and `inherit::names_a_write` across official catalog apps so read tools (e.g. Notion search/fetch/query) work smoothly without waving destructive compound tool names through.
- **Voice v2 Live Call Persistence & Animations:** Restored minimize-to-dock / live captions tray navigation (`reopen`, `vb-call-open`, `MB.setCall`, `MB.callMute`, `MB.callEnd`), pulsing `.vc-dots` rings and live `AnalyserNode` audio reactivity with animated Bot faces, Safari/mobile `AudioContext` gesture unlock, mic cleanup, mute deadlock fixes, non-blocking morning briefing generation, TTS error reporting, GCP token client caching, UTF-8 chunker safety, `turns.rs` barge-in stop tracking, and accurate v2 stale call billing.
- **Bot/Job/Provider State Recovery & Screen Startup:** Implemented immediate startup settlement (`requests::F::on_start`) and superseded routine job cleanup (while preserving open approval cards), refreshed stale `stopped`/`failed` states across provider/harness switches and artifact decisions, fixed Xvfb display fallback & lock-free `Screens::ensure`/`reap` concurrency, fixed shell heredoc/comment/subshell tokenization and UTF-8 `skill_hint` slicing, hardened atomic Notion sync batches and hash parity, fixed workflow bridge parking & denial callbacks, and cleaned Door 1/SaaS gating and polling leaks in the web UI.

### Added
- **Open-Source Community Templates:** Added [CONTRIBUTING.md](CONTRIBUTING.md), GitHub issue templates (bug report and feature request), and a pull request template checklist.

## [release-4] - 2026-12-03

_Live deployment verified on commit `a24be5cf` (`G3` + `G4` accepted; `R0`–`R4` live with Voice v2 enabled, `saas: false`, pre-swap backup preserved, and instant rollback ready)._

### Added
- **R1 — Single-Brain Duplex Voice v2 & Official Antigravity (`agy`):** Direct `Google Cloud STT -> Bot Brain -> Chirp 3 HD TTS` pipeline (`server/src/features/voice_v2/`, `web/features/voice-v2.js`) with `<50ms` barge-in, Chief-of-Staff voice orchestration, non-verbal-approval guardrails (`reject_verbal_approval`), and official `agy` CLI harness adapter (`server/src/adapters/agy.rs`) with `PreInvocation`/`PreToolUse` hook translation and `SEC-R1-1..7` + `REL-R1-1..2` hardening.
- **R2 — OS Isolation & SQLite WAL Pool:** Unprivileged `bot-worker` Linux user execution (`worker.rs`), WAL read/write connection pool across `db.rs` and the 5 feature SQLite stores (eliminating global mutex freezes), `review.rs` split into `<=400L` modules, and `Caller::User` route hardening on `/api/events` SSE and Bot model/provider mutations.
- **R3 — VectoCode Isolated Git Worktrees:** Per-task git worktrees (`code_worktree.rs`), structured task briefs (`code_brief.rs`), free automated checks + fresh Reviewer escalation (`code_brief_checks.rs`), and verified GitHub `main` deploy SHA receipts (`code_land.rs`).
- **R4 — Personal Non-Commercial Pruning, Prompt Trim & UI Polish:** Quarantined `seats`, `seat_gate`, `license`, `claim`, `packs`, `packrun`, `slack`, and `openai_bridge` behind optional Cargo `--features saas` (off by default, preserving all 10 DB tables), cut standard 1-on-1 prompt size by `43.8%–46.6%`, added static JS checking (`scripts/js-check.js`), fixed shadowed `busy` keys and EN/ES UI/accessibility violations (`critical=0, serious=0, moderate=0`), and trimmed `botd` release binary to `35,095,288B`.
- **Pre-Launch Hardening & Stage 4 Kit:** Added personal-mode login rate limiting (`429`) and `Sec-Fetch-Site: cross-site` blocking (`403`), cleared all 26 release compiler/manifest warnings down to `0`, updated [README.md](README.md) with David Ondrej MIT attribution and an Owner Run Guide, and added [STAGE4-ROLLOUT.md](docs/STAGE4-ROLLOUT.md), [ROADMAP-R5-R9.md](docs/ROADMAP-R5-R9.md), [AUDIT-PACK.md](docs/reports/AUDIT-PACK.md), and [LAUNCH-audit.md](docs/reports/LAUNCH-audit.md).

## [release-0] - 2026-12-01

### Added
- Embedded build-time git commit SHA in `/healthz` via `server/build.rs` and `server/src/update.rs`, verified by `server/tests/trial_mode.rs`.
- AI Build System docs (`docs/STATUS.md`, `docs/brief.md`, `docs/current-state.md`, `docs/spec.md`, `docs/design.md`, `docs/distribution.md`, `docs/plan.md`, `docs/decisions.md`, `docs/reports/`), `tools/`, `SECURITY.md`, and 4-job Ubuntu CI (`.github/workflows/ci.yml`: `rust` workspace tests + release build, `cargo audit`, `checks` i18n/checkpoint/bookkeeping, and `e2e` Playwright + `scripts/e2e-a11y-smoke.js`).
- Cherry-picked signed fixes: `tlyifn` R2 (provider pinned per job) + F5 (deploy refusal reason in Activity), `3bvedy` phone left-bar DOM diffing + `patchChat` check, `gxlnnn` + `1d36de54` approval safety, and `h8baj5` VectoCode chat attachments.

### Changed
- Archived old Nov 18 branch at tag `archive/main-2026-11-18` (`f7d3ce38`) and reset `main` onto the live install 29 baseline (`8c777fc8`) with the live server untouched.
- Recorded owner decisions `D1`–`D10` in [docs/decisions.md](docs/decisions.md) (personal track, direct Chirp 3 HD voice + official `agy` in R1, 5,000 MXN Cloud voice credit separation `D8`, `.cargo/audit.toml` R2 crypto deferral `D9`, and R4 desktop sidebar accessibility deferral `D10`).

### Fixed
- Coarse mtime race in `drop_lock_made_since` for killed git runs (`server/src/features/code_hood.rs`).
- Owner-timezone month-end mismatch and deterministic cross-month boundary tests for dream monthly spend (`server/src/features/all_limits.rs`).
- Worktree-safe git path watching in `server/build.rs` and test isolation/assertions in `tests/e2e/updates.js`, `tests/e2e/code.js`, and `tests/e2e/attach.js`.

### Security
- **Closed `SEC-R0-1` (High) & `SEC-R0-2` (Medium) in `server/src/features/code_drive.rs`:** removed `"env"` look mapping, enforced canonical local secret/protected path blocking (`403`), narrowed project attachment root to `vectocode/{project-id}/context`, isolated `drive-cache` into `user/` vs `bot/` scopes, failed closed on unparseable/partial archives (`zip_bytes`/`tar_bytes`, `tar --no-same-permissions`, non-empty unpack checks), and added `--sandbox` to `pandoc`.
- **Closed `SEC-R0-3` & `SEC-R0-3b` (Medium) in `server/src/features/waiting.rs` & `web/features/waiting.js`:** exposed `approvalKind` on `/api/waiting`, detected `q["credits"]` and `credits`/`charged`/`price:` strings, and blocked quick banner approval on `laptop_control`, `skill_save`, `other`, `>2` option cards, and missing Deny options.
- **Dependencies:** patched `url` to `2.5.9` and `form_urlencoded` to `1.2.3` (`RUSTSEC-2026-0592`); pre-existing breaking crypto advisories tracked for R2 (`D9`).

### Gate Reports
- [QA Report](docs/reports/R0-qa.md) — **PASS** (`1,949` Rust tests + release build, `96` Playwright E2E, `a11y-smoke`, `3,927` Spanish strings, `77/77` checkpoint tests)
- [Code Review](docs/reports/R0-review.md) — **APPROVE** (`CR-R0-1`–`CR-R0-8` closed)
- [Security Review](docs/reports/R0-security.md) — **PASS** (`SEC-R0-1`–`SEC-R0-3b` closed, `cargo audit` clean under `D9`)
- [Retrospective](docs/reports/R0-retro.md)
