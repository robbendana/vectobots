---
project: SuperBot (VectoBots)
mode: A
subagents: yes
tier: standard
autonomy: 2
decider: self
track: personal
stage: launched
release: R9
budget: 0/3
next: monitor v0.1.5 live
updated: 2026-12-10
---

# Status

> The header above is read by agents and `tools/doctor.py`. Keep the key names exactly as they are. `next:` is always one specific step or task ID.

## Gates
- [x] G1 Define approved
- [x] G2 Plan approved
- [x] G4 Launch approved
(R0–R9 live 2026-12-08 on public release `fe304b87`; G3 accepted for R0–R9.)

## Quality dashboard
check: Linux sandbox pass for v0.1.5 (privacy-check 946 server / 961 repo clean, js-check 213, i18n 4,277 EN/ES + unit/voice-lines pass, 78 round selectors clean, checkpoint/doctor/install-selfhost dry-run pass; [skip ci] mode) · e2e: PASS 54/54 targeted/pills/flows/shell (46 non-shell + 8 shell re-run) + 20/20 voice-fixes + 4/4 EN/ES axe 0 violations · audit: R5-R9 unanimous QA/Review/Security PASS/APPROVE (docs/reports/R5..R9-*.md) · coverage: full Rust workspace (1,862 passed/0 failed/4 ignored) + cargo check -p botd --features saas --tests --locked + release botd/botctl · live: v0.1.5 deployed to :3000 (2026-12-10)
Open findings: critical 0 · high 0 (R2.2 `bot-worker` OS isolation & R0 SEC-R0-1 closed) · medium 1 (pre-existing loopback/proxy boundary documented in `docs/STAGE4-ROLLOUT.md`) · low 0 (personal login rate limit & `Sec-Fetch-Site` closed in Option 1 hardening)

## Tasks
> Filled in at stage 2 from docs/plan.md, using the same IDs.

### R0 Foundation & CI
- [x] R0.1 Archive old main and reset local main
- [x] R0.2 Cherry-pick the 4 safe signed fixes
- [x] R0.3 Embed git commit SHA in /healthz
- [x] R0.4 Fix the 2 known flaky server tests
- [x] R0.5 Add AI Build System tools, docs, and CI workflow
- [x] R0.6 Run local Windows checks
- [x] R0.7 Push archive tag and main to GitHub and verify Ubuntu CI
- [x] R0.fix1 Harden code_drive secret filtering and cache isolation
- [x] R0.fix2 Fail closed on archive sizing/extraction and sandbox pandoc
- [x] R0.fix3 Include approvalKind on /api/waiting and fail closed on banners
- [x] R0.fix4 Build/test polish, release build + cargo audit + E2E CI, and gate verification
- [x] R0.fix5 Close SEC-R0-3b approval-banner edge cases
- [x] R0 release gate (reports in docs/reports/)
- [x] R0 accepted (G3)

### R1 True Single-Brain Duplex Voice & Official Antigravity
- [x] R1.1 Probe official agy CLI auth and PreToolUse hook schema
- [x] R1.2 Probe real Google Cloud STT and Chirp 3 HD streaming latency
- [x] R1.3 Add official agy harness adapter (`server/src/adapters/agy.rs`)
- [x] R1.4 Build Rust duplex voice v2 pipeline and Chief-of-Staff voice routing
- [x] R1.5 Add R1 automated E2E coverage in CI
- [x] R1.fix1 Close R1 security & privacy audit findings (`SEC-R1-1`..`SEC-R1-7`)
- [x] R1.fix2 Close R1 reliability & hygiene findings (`REL-R1-1`, `REL-R1-2`, `UX-R1-1`, `BUG-R1-1`, `CODE-R1-1`)
- [x] R1 release gate (reports in docs/reports/)
- [x] R1 accepted (G3)

### R2 OS Security Isolation & Eliminating SQLite Deadlocks
- [x] R2.1 Replace global SQLite Mutexes with WAL read/write connection pool
- [x] R2.2 Isolate Bot processes under unprivileged `bot-worker` Linux user
- [x] R2.3 Shrink `review.rs` to ~400L external side-effect gate and tighten route auth
- [x] R2 release gate (reports in docs/reports/)
- [x] R2 accepted (G3)

### R3 World-Class VectoCode Harness
- [x] R3.1 Isolate VectoCode tasks in per-task git worktrees
- [x] R3.2 Replace 40-word group chat handoffs with structured task briefs
- [x] R3.3 Adaptive team escalation and verified GitHub deploy receipts
- [x] R3 release gate (reports in docs/reports/)
- [x] R3 accepted (G3)

### R4 Prune SaaS Bloat, Trim Prompts, & UI Polish Pass
- [x] R4.1 Quarantine parked multi-user/selling modules behind Cargo `saas` feature flag
- [x] R4.2 Make feature `prompt()` injections strictly contextual
- [x] R4.3 Add static JS checks, polish EN/ES UI, and run full QA/security gate
- [x] R4 release gate (reports in docs/reports/)
- [x] R4 accepted (G3)

### R5 Calling Card, Three-Door Connectors & Small-Org Starter Pack
- [x] R5.1 Public-Release Privacy Scrub, MIT Attribution & 5-Min Self-Host Bootstrap
- [x] R5.2 Guided Setup Wizard, Three-Door Connector Catalog & Local Stdio MCP Runner
- [x] R5.3 Small-Org AI Automation Starter Pack (3 Built-In Showcase Workflows)
- [x] R5 release gate (reports in docs/reports/)
- [x] R5 accepted (G3)

### R6 Universal Workflow Bridge (`n8n` / `Make` / `Zapier`) & Portable Agent Mesh
- [x] R6.1 Two-Way Signed `n8n` / `Make` / `Zapier` Bridge with Phone Approval Pause
- [x] R6.2 Portable Bot Blueprint Export & Import with Zero-Secret Scrubbing
- [x] R6 release gate (reports in docs/reports/)
- [x] R6 accepted (G3)

### R7 Boardroom Voice & Morning Executive Briefings
- [x] R7.1 Boardroom Voice: Group, Huddle & VectoCode Duplex Voice v2
- [x] R7.2 Scheduled 90-Second Spoken Morning Executive Briefing with Barge-In
- [x] R7 release gate (reports in docs/reports/)
- [x] R7 accepted (G3)

### R8 Living Memory & Self-Improving Playbooks
- [x] R8.1 Structured Living Memory & Safe Index-First Two-Way Notion Sync
- [x] R8.2 Self-Improving Playbooks from Repeated Owner Edits
- [x] R8 release gate (reports in docs/reports/)
- [x] R8 accepted (G3)

### R9 Autonomous VectoCode Studio
- [x] R9.1 Parallel Lead -> Builder Isolated Worktree Orchestration
- [x] R9.2 Visual QA Screenshots, Security Diff Audit & Single Visual Approval Card
- [x] R9 release gate (reports in docs/reports/)
- [x] R9 accepted (G3)

## Blocked
- none

## Decided for you (autonomy 3, not yet reported)
- none

## Noticed (for later)
- Windows lacks Rust/Linux build toolchain (`server` and `packrun` use Unix APIs) and global `typescript` package (`scripts/i18n-extract.js --check` runs in Ubuntu CI).
- `AGENTS.md` line 11 keeps an intentional example placeholder in its privacy rule.
- `SEC-R0-4` (Closed in `R2.2`): `"browser"`, `".gemini"`, `".config"` blocked in `code_drive::is_blocked_local_path` (top-level `bot_dir`) alongside `bot-worker` OS isolation.

## Friction
One line each time a system instruction was unclear, missing or contradictory (reviewed in the retro).
- none

## Log
Newest first. Tasks: `date · <id> · task · gate: pass · attempts: <n> · check: <real result>`. Other steps: `date · step · playbook · result`. `doctor --heal` archives lines beyond 30.
- 2026-12-09 · v0.1.4 release · release · Switched Realtime Gemini Live voice to `gemini-4-live` and moved Voice Provider key card directly under Voice Engine; fixed `.screen-bar` button/label overlap, `[hidden]` CSS specificity on `#screen-size`/`#screen-full`/`#screen-kbd-btn`, and `9:16` portrait bounds; made `#screen-kbd` opt-in via `#screen-kbd-btn`; raised default `MAX_SCREENS` to `10` with slot-skip retry, explicit `ScreenErr::StartFailed`, dynamic `?reorient=1` on open/resize, and isolated `scripts/e2e.sh` `SCREEN_BASE=200` cleanup; verified 1,859 Rust workspace tests (0 failed, 4 ignored), `--features saas --tests`, 213 JS, 4,277 EN/ES keys, 961 files 0 privacy findings, 45/45 targeted+pills & 7/7 r1-flows E2E, and 4/4 EN/ES axe 0 violations
- 2026-12-09 · v0.1.3 release · release · Shipped Universal Live Voice (ADR 0013): BYO Realtime keys (Gemini Live, OpenAI Realtime, xAI Realtime) with browser subprotocol auth & single-brain `ask_bot`/`hand_off` routing, zero-key Free Local Streaming Voice (`local.rs`, `SpeechRecognition` + sentence-by-sentence `local_tts` / `piper`, `$0.00` billing, verbal approval & Stop guards), 4-mode Voice Engine picker (`auto`/`realtime`/`local`/`v2`), and full EN/ES parity; verified 1,859 Rust workspace tests (0 failed, 4 ignored), `--features saas --tests`, 213 JS, 4,277 EN/ES keys, 961 files 0 privacy findings, 45/45 targeted+pills E2E, and 4/4 EN/ES axe 0 violations
- 2026-12-09 · v0.1.2 release · release · Shipped unified 3-mode permissions (`Guarded`/`Balanced`/`Full Auto` + prompt-box `#perm-btn`, ADR 0012), Gemini subscription usage tracking, mobile portrait `720x1280` screen + XTest keyboard bar, Antigravity combined model/effort fix + startup self-heal + tool/MCP isolation, connector inheritance defaults, Voice v2 SVG face/glow/dock/gesture fixes, and ADR 0013 proposal; verified 1,854 Rust workspace tests (0 failed, 4 ignored), `--features saas --tests`, 213 JS, 4,259 EN/ES keys, 960 files 0 privacy findings, 43/43 targeted+pills E2E, and 4/4 EN/ES axe 0 violations
- 2026-12-08 · v0.1.1 live patch + 4/4 public CI green · deploy · Restored script execute bits (`29` files), bumped `serde_json` to `1.0.157`, fixed `web/features/living-memory.js` draft preservation on load; verified 3/3 local `r8-memory-playbooks` runs and 4/4 green GitHub CI on public `robbendana/vectobots` commit `0d0941f`; rebuilt release binaries locally on server (`--locked`, `botd` 37M / `botctl` 1.3M), backed up bin + data (`data-20261209-0154-patch-preswap.tar.gz`, 672M gzip -t OK), installed & verified live (`/healthz` ok, `active`, unauthenticated `/api/state` 401, DB `PRAGMA integrity_check` ok)
- 2026-12-08 · v0.1.1 bug-fix release · release · Fixed agy/codex MCP bridge & inherit_apps HOME isolation, non-builtin plugin permission inference, Voice v2 minimize/dock/captions/ring animations & audio/briefing/billing fixes, startup job settlement (`requests::F::on_start`) & state refresh, Xvfb display fallback & lock-free screen ensure/reap, shell review heredoc/UTF-8 slicing, and frontend Door 1/SaaS/polling fixes; verified 1,849 Rust workspace tests (0 failed, 4 ignored), `cargo check --features saas`, 213 JS files, 4,220 EN/ES keys, 953 files 0 privacy findings; deployed & verified live on server (`/healthz` ok, DB integrity ok, Xvfb clean, piece 347 settled, agy & codex live MCP tool probes clean); published open-source `v0.1.1` on `robbendana/vectobots` (`14fbe09885a1e9a24eaebf79a78a55f4b15688a2`, release + resolved issue #1) + added `CONTRIBUTING.md` and `.github` issue/PR templates
- 2026-12-08 · R5-R9 live rollout (G3 + G4 approved) · deploy · Built fe304b87 locally on server (saas off), passed BOTD_TRIAL=1 copy check (ok, 4 bots / 4,236 messages / 26 repos), saved unique pre-swap backups, swapped live :3000 (ActiveState=active, NRestarts=0, login GET 200, CSRF 403, /api/seats & /api/license 401, DB integrity ok)
- 2026-12-04 · R9 gate · release · Isolated Ubuntu verification green on c7e077f4 / 6da4e786 (`[skip ci]` Option 1; 1,839 Rust + saas + build, 213 JS, 4,215 EN/ES, 77 checkpoint, 111/111 18-group CI E2E, 4/4 EN/ES axe 0 violations); docs/reports/R9-qa.md PASS, R9-review.md APPROVE, R9-security.md PASS; R5-R9 wave ready for G3; live :3000 untouched
- 2026-12-04 · R9.2 · task · gate: pass · attempts: 2 · check: Isolated sandbox green on c7e077f4 / 6da4e786 (code_studio_audit.rs 196L + code_studio_qa.rs 276L + studio-visual-qa.js + code-studio.js single card, fail-closed diff audit & Reviewer sign-off, SHA-pinned deploy & rollback, EN/ES 390px + 1280x800 E2E)
- 2026-12-04 · R9.1 · task · gate: pass · attempts: 2 · check: Isolated sandbox green on c7e077f4 (code_studio.rs 390L + code_brief_checks.rs 149L + code_worktree.rs 250L parallel worktrees, scope overlap & studio-* guards, base_sha checks, clean merge-tree integration)
- 2026-12-03 · R8 gate · release · Isolated Ubuntu verification green on 9359b184 (`[skip ci]` Option 1; 1,836 Rust + saas + build, 210 JS, 4,101 EN/ES, 110/110 CI E2E on 7c61f5f3 + 13/13 regression E2E + 4/4 a11y 0 violations on 9359b184); docs/reports/R8-qa.md PASS, R8-review.md APPROVE, R8-security.md PASS; live :3000 untouched
- 2026-12-03 · R8.2 · task · gate: pass · attempts: 2 · check: Isolated sandbox green on 9359b184 (playbooks.rs 345L + playbooks_classify.rs 91L + drafts.rs 382L + memory.rs + runner.rs owner_card, inline 5-line Today playbook card + VERB.playbook + Promote/Undo E2E)
- 2026-12-03 · R8.1 · task · gate: pass · attempts: 2 · check: Isolated sandbox green on 9359b184 (living_memory.rs 390L cross-Bot 403 isolation + notion_sync.rs 366L + notion_sync_apply.rs 280L Index-first & batch pre-flight + living-memory.js 343L + E2E pass)
- 2026-12-03 · R7 gate · release · CI Run 47211059901 4/4 green on ca2ec9f3 (closed Boardroom warm-turn TTL reaper & isolation, 1.2s Outlook live enrichment, call-mode mb-briefing-state sync, huddles spoken guard, sentence-level info-question & vocative broadcast guards); docs/reports/R7-qa.md PASS, R7-review.md APPROVE, R7-security.md PASS; G3 owner sign-off + live audio check pending (continuing autonomous R8-R9 build)
- 2026-12-03 · R7.2 · task · gate: pass · attempts: 3 · check: CI Run 47211059901 4/4 green on ca2ec9f3 (briefing.rs 373L + briefing_live.rs 54L Outlook live enrichment + session.rs 294L streaming/barge-in + voice-v2.js/voice.js EN/ES Settings & Call-mode sync + r7-boardroom-briefing E2E)
- 2026-12-03 · R7.1 · task · gate: pass · attempts: 3 · check: CI Run 47211059901 4/4 green on ca2ec9f3 (boardroom.rs 220L + state.rs 398L + voice_v2/mod.rs 344L + groups_voice.rs + huddles.rs/huddles.js + voicetalk.js Chirp 3 HD per-Bot voices, EN/ES addressing & verbal approval guard)
- 2026-12-03 · R6 gate · release · CI Run 47184252816 4/4 green on a4ae91a4 (closed Critical blueprint rule allow-fallthrough & High DNS/SSRF/detached-card/botctl-bridge findings); docs/reports/R6-qa.md PASS, R6-review.md APPROVE, R6-security.md PASS; G3 owner sign-off pending (continuing autonomous R7-R9 CI build)
- 2026-12-03 · R6.2 · task · gate: pass · attempts: 2 · check: CI Run 47184252816 4/4 green on a4ae91a4 (blueprints.rs word-boundary secret scrub, nosniff/no-store/no-referrer headers, block/ask rule import + precheck verified, Door 3 UI + r6-bridge roundtrip)
- 2026-12-03 · R6.1 · task · gate: pass · attempts: 3 · check: CI Run 47184252816 4/4 green on a4ae91a4 (workflow_bridge.rs 391L + workflow_bridge_net.rs 99L HMAC/replay/DNS-pinned SSRF/detached Today Pause + cli/bridge.rs gated by review_shell_cmds + Door 3 EN/ES phone Approve/Deny E2E)
- 2026-12-03 · R5 gate · release · CI Run 47166999313 4/4 green on 9f828e7b (closed paused-stdio call bypass, slug_id <= 40L normalization, tokens.css single-source inheritance, compose AUTH_PASSWORD + bot-worker caps, ES translations, and expanded r5-workflows); docs/reports/R5-qa.md PASS, R5-review.md APPROVE, R5-security.md PASS; G3 owner sign-off pending (continuing autonomous R6-R9 CI build)
- 2026-12-03 · R5.3 · task · gate: pass · attempts: 3 · check: CI Run 47166999313 4/4 green on 9f828e7b (3 Small-Org draft-first starter workflows, 44px/48px Templates mobile targets, EN/ES + r5-workflows E2E, refreshed README.md)
- 2026-12-03 · R5.2 · task · gate: pass · attempts: 2 · check: CI Run 47148278699 4/4 green on b10bd090 (checks 26s, e2e 13m26s incl. firstrun/r5-connectors + a11y, rust 14m1s incl. mcp_stdio & setup_wizard + saas + release, audit 13s; forkable web/tokens.css & approved AAA UI improvements verified)
- 2026-12-03 · R5.1 · task · gate: pass · attempts: 1 · check: CI Run 47131875128 4/4 green on 58eeb777 (privacy-check 893 files 0 findings, install-selfhost.sh dry-run pass, Dockerfile.selfhost & compose.yml, LICENSE MIT credit, Rust + SaaS + audit + E2E green); dual AAA UI Audit completed in docs/reports/AAA-UI-AUDIT.md
- 2026-12-03 · Plan R5–R9 locked (D13) · stage-2-design · owner approved Career-First R5–R9 sequence (moving n8n/Make/Zapier Bridge + Blueprints to R6) and Three-Door Connector Architecture (official MCP catalog + stdio MCP runner + agy inheritance + workflow bridge), pruned older server backups to KEEP=3 (76 GB free disk, live a24be5cf healthy), and waived 2-week wait for autonomous CI-verified R5–R9 builds (next: R5.1; live deploys & Public flip remain strict owner gates)
- 2026-12-03 · Stage 4 live rollout (G3 + G4 approved) · launch.md · owner approved temp-cache reclaim (72 GB free, backups untouched), GitHub push, and live switch; pre-swap backups data-20261203-1405-r4-preswap.tar.gz (739M, gzip -t OK) & bin.bak-20261203-1405 preserved; encrypted GCP voice SA credential added; live :3000 swapped to a24be5cf (ActiveState=active, NRestarts=0); 5/5 smoke checks PASS (/healthz commit=a24be5cf, auth /api/seats & /api/license 404, CSRF 403, saas=false, Voice v2 enabled & ready=true, 4 bots / 4,130 messages / 26 repos intact); temp :3199 copy retired; 2-week live usage window started
- 2026-12-03 · Stage 4 pre-launch audit · pre-launch-audit.md · CI Run 47044243531 4/4 green on a24be5cf; live probes PASS (bot-worker DENIED_PASSWORDS/KEYS/BACKUPS/BIN, CSRF POST /login & /logout 403, /api/seats & /api/license 404, daily & pre-install backup gzip -t OK); README run guide + AUDIT-PACK.md + LAUNCH-audit.md written (verdict: ready with accepted risks; awaiting owner G3/G4 sign-off & >=65 GB temp-cache reclaim OK); live :3000 untouched
- 2026-12-02 · Option 1 hardening · pre-launch · closed Low security finding (personal-mode login rate limit + Sec-Fetch-Site 403 on mutations/login/logout), cleared all 26 botd release/manifest warnings (0 warnings, 35,095,288B), added docs/STAGE4-ROLLOUT.md & docs/ROADMAP-R5-R9.md (MIT David Ondrej attribution); 1,815 default + 1,906 --features saas Rust + 77 checkpoint + js-check 203 + i18n 3,967 + no-pills + doctor 0 FAIL; live :3000 untouched
- 2026-12-02 · R4 gate · release · CI Run 47035487006 4/4 green on dcc3b912 (1,811 default Rust + 1,902 --features saas in R4.1 + 100/101 E2E 1 skipped + EN/ES axe serious=0/moderate=0 + js-check 203 JS files + i18n 3,967 + cargo-audit); isolated :3199 deployed (35,129,080B vs 36,918,904B R3); live :3000 untouched; G3/G4 open for owner
- 2026-12-02 · R4.3 · task · gate: pass · attempts: 1 · check: CI Run 47035487006 4/4 green (js-check 203 JS + no-pills-grep + i18n 3,967 + E2E 100/101 + EN/ES a11y critical=0/serious=0/moderate=0 + doctor 0 FAIL)
- 2026-12-02 · R4.2 · task · gate: pass · attempts: 2 · check: prompt_tests primary 9831B (-43.8% from 17500B) & standard 7076B (-46.6% from 13247B) + botd bin 1586 passed/0 failed/4 ignored + i18n-extract & doctor pass
- 2026-12-02 · R4.1 · task · gate: pass · attempts: 2 · check: default workspace 1,810 passed/0 failed/4 ignored + --features saas 1,902 passed/0 failed/4 ignored + preserve_saas_tables keeps all 10 tables + i18n-extract & doctor pass
- 2026-12-02 · R3 gate · release · CI Run 47023430439 4/4 green on 8d169a52 (2,010 Rust + 100/101 E2E 1 skipped + 77 checkpoint + i18n 3,967 + cargo-audit + a11y smoke pass); release deployed on isolated :3199; R3-qa/review/security reports written; live botd:3000 untouched; G3 open for owner
- 2026-12-02 · R3.fix1 · task · gate: pass · attempts: 1 · check: added 17 R3 Spanish translations to web/i18n/es.js; i18n-extract (3,967 texts), i18n-unit, CI Run 47023430439 4/4 green, and :3199 healthz pass
- 2026-12-02 · R3.3 · task · gate: pass · attempts: 2 · check: added code_brief_checks.rs (122L) free checks + fresh Reviewer huddle escalation, fail-closed code_land::verify_main_sha + SHA receipt in code_env::land_on_main, and lean brief clearance in code_tools; code_brief (3), code_land (28), code_worktree (3), code_build (41), code_env (43), code_tools (14), cli::code (19) pass on test server
- 2026-12-02 · R3.2 · task · gate: pass · attempts: 2 · check: added code_brief.rs (313L) + code_brief_tests.rs (111L) + cli/code_brief.rs (119L), vc_task_briefs SQLite table, groups::post_system_note (<=40 words), and team_chat_note updates; features::code_brief (2), code_build (41), groups (60), cli::code::tests (18) pass on test server
- 2026-12-02 · R3.1 · task · gate: pass · attempts: 2 · check: added code_worktree.rs (237L) + code_worktree_tests.rs (100L), worktree_git_config check in code_hood::plain_config, and --task wiring across code_build/code_land/code_env/code_tools/cli::code; features::code_worktree (3), code_build (41), code_land (27), code_hood::tests (39), cli::code::tests (18), code_tools (14) pass on test server
- 2026-12-02 · R2 gate · release · CI Run 47013238971 4/4 green on f24359f7; 2,001 Rust + 100/101 E2E (1 skipped, 0 fail) + 77 checkpoint + cargo-audit + a11y smoke pass; R2-qa/review/security reports written; live botd:3000 untouched; G3 open for owner
