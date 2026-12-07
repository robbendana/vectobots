# Releases 5–9 & Open-Source Calling Card Blueprint

_Status: **Approved Strategic Roadmap (Career-First Order + Three-Door Connectors · Locked 2026-12-03)** · Mode: 100% Free, Self-Hosted, Non-Commercial (`saas` stripped from default build)._

---

## 1. Guardrails: Avoiding the Claude Code Trap

Every release below follows four non-negotiable engineering disciplines established in `R0`–`R4`:
1. **One `main` branch + automated CI on every change:** Never stack unmerged branches or laptop-only hotfixes outside CI.
2. **Test the real path, not mocks:** Voice changes require real endpoint calls; security changes require OS-level privilege checks; frontend changes require static JS + i18n + accessible E2E verification.
3. **Solid foundation before new surface area:** Database concurrency, OS privilege boundaries, clean worktrees, and commercial removal came first (`R0`–`R4`).
4. **Autonomous build discipline with strict live/public gates (`D13`):** Owner waived the 2-week waiting window on `2026-12-03` so autonomous CI-verified builds can run for `R5`–`R9` while the owner focuses on job outreach and upskilling. Switching live `:3000` or flipping GitHub visibility to Public remains a hard owner approval gate.

---

## 2. Open-Source Calling Card Strategy & MIT Attribution (Target: `R5`)

### Strategic Fit (Career & Positioning)
- **What this repo is now:** A completely free, non-commercial, self-hosted AI teammate + coding workspace (`VectoBots` with built-in `VectoCode`) that anyone can clone onto their own VPS and hook up to their own Antigravity, Claude, Codex, or API subscriptions.
- **Why open-source now:** With Google's headless Antigravity CLI available, this codebase is a strong **public calling card** for **Small-Org AI Automation / AI Agent Management / Workflow Automation** roles — proving architecture, OS security sandboxing, multi-agent orchestration, and human-in-the-loop approvals in working production code.
- **Single-repo rule (do NOT split VectoCode out):** VectoCode shares SQLite state, GitHub App wiring, worktree guards, and approval cards directly with VectoBots. Publish **one clean unified open-source repo** (`VectoBots`, with VectoCode built in).
- **Explicit stop rule:** Time-box public packaging to **Release 5 (`R5`)** as a finished showcase — do **not** sign up for endless public issue support at the expense of job interviews, outreach, or focused workflow demos.

### Three-Door Connector Architecture (`R5` + `R6`)
Instead of writing and maintaining custom Gmail/Calendar/Drive API wrappers from scratch, self-hosted users connect their real accounts through three clean doors:
1. **Door 1 — Built-In Official MCP Apps + Standard Local Stdio MCP Runner (`R5`):** Keep VectoBots' encrypted **Connected Accounts** system (`Settings > Connected accounts`, per-Bot Read / Draft / Change permissions, `plugins.secrets` never shown to Bots), add a **Guided Setup Catalog** (one-click official MCP templates + 3-minute BYO Google OAuth walkthrough), and support **standard local/community stdio MCP plugins** through the same approval gate.
2. **Door 2 — Inherited Antigravity (`agy`) Connectors (already built in `R1`):** Users on Antigravity automatically inherit Google's official Workspace and Notion connectors with zero extra OAuth setup.
3. **Door 3 — Two-Way `n8n` / `Make` / `Zapier` Bridge (`R6`):** Connect 500+ small-business apps (HubSpot, Airtable, WhatsApp, Shopify, Gmail, Sheets) via signed two-way webhooks + phone **Approval Pause** cards, keeping VectoBots as the memory, reasoning, and human-in-the-loop brain.

### Upstream Attribution & MIT Compliance Checklist (Mandatory Before Public Release)
This repository originated from a clone of **David Ondrej's** MIT-licensed **SuperBot** repository (`davidondrej/superbot`, self-hosted Rust AI teammates):
- **Upstream author & repo:** **David Ondrej** — `https://github.com/davidondrej/superbot` (video `https://www.youtube.com/watch?v=7-Tj5qaOUbc`)
- **Required license & credit steps before switching visibility to Public:**
  1. **Preserve original MIT notice verbatim:** Keep `LICENSE` (`MIT License — Copyright (c) 2026 David Ondrej`) intact, adding a secondary derivative line for subsequent work (`Copyright (c) 2026 Roberto J. Bendana`) while keeping the full MIT permission text unaltered.
  2. **Prominent upstream credit in public `README.md`:** Credit **David Ondrej** and link directly to `https://github.com/davidondrej/superbot` and `https://www.youtube.com/watch?v=7-Tj5qaOUbc` near the top of `README.md`, clearly listing what was added on top (duplex Voice v2, official `agy` CLI adapter, `bot-worker` OS sandboxing, WAL DB pool, VectoCode git worktrees & structured briefs, EN/ES mobile-ready UI).
  3. **Clean public export / history scrub:** Export a fresh public history (or squashed release snapshot) stripped of personal chat context, private notes (`private/`), legacy baseline host/user references, personal defaults, or accidental credentials (`gitleaks` / automated secret scan mandatory before push).
  4. **2-minute video walkthrough:** Record a crisp 2-minute live demo of self-hosted VectoBots + VectoCode + approval guardrails to pair with the public repo and portfolio demos.

---

## 3. Releases 5 Through 9 Specification (Career-First Order)

| Release | Theme | Concrete Outcome |
| --- | --- | --- |
| **R5** | **Open-Source Calling Card, Three-Door Connectors & Small-Org Starter Pack** | Public-ready MIT snapshot with David Ondrej attribution, 5-min VPS setup, BYO CLI wizard, Connector Catalog + Stdio MCP runner, and 3 built-in small-org showcase workflows |
| **R6** | **Universal Workflow Bridge (`n8n` / `Make` / `Zapier`) & Portable Agent Mesh** | Signed two-way `n8n` / `Make` / `Zapier` bridge with phone Approval Pause callbacks + one-click zero-secret Bot Blueprint Export/Import |
| **R7** | **Boardroom Voice & Morning Executive Briefings** | Group/Huddle/VectoCode duplex calls + 90s spoken Morning Executive Briefing with instant barge-in Q&A |
| **R8** | **Living Memory & Self-Improving Playbooks** | Two-way Notion Org Shared Memory sync + one-tap reusable Playbooks learned from repeated owner edits |
| **R9** | **Autonomous VectoCode Studio** | Parallel Lead -> Builder worktrees -> Visual QA screenshots -> Security diff audit -> single visual approval card |

### R5 — Open-Source Calling Card, Three-Door Connectors & Small-Org Starter Pack
- **Architecture:** Clean non-commercial core (`saas` quarantined off), repeatable Linux/Docker bootstrap (`install.sh` / `compose.yml` respecting `bot-worker` user isolation), interactive BYO CLI/provider setup (`agy`, `claude`, `codex`, `deepseek`, Gemini voice/STT), Three-Door Connector Catalog + Standard Local Stdio MCP Runner routed through `review.rs` access levels.
- **Small-Org Starter Pack (Doubles as S-Tier Career Demos):** Pre-packaged, read-first/draft-first templates with mandatory owner approval cards:
  1. *Email Triage & Smart Drafts* (classify -> summarize -> draft reply -> owner confirms).
  2. *Smart Outreach & Follow-Up Tracker* (Notion/Sheets read -> tailored follow-up draft -> owner confirms).
  3. *Meeting Notes to Actions* (transcript -> decisions/tasks synced + recap draft -> owner confirms).
- **Verification Gate:** Fresh Ubuntu CI bootstrap/smoke passes cleanly; stdio MCP permission levels enforced; clean `gitleaks`/privacy scrub & zero commercial UI remnants.

### R6 — Universal Workflow Bridge (`n8n` / `Make` / `Zapier`) & Portable Agent Mesh
- **Architecture:** Signed inbound/outbound webhook + MCP bridge so `n8n`, `Make`, and `Zapier` hand ambiguous reasoning tasks to a self-hosted VectoBot — and **pause cleanly for a phone approval card** whenever external emails, writes, or spend are involved, firing the callback only after explicit owner approval.
- **Portable Bot Blueprints:** Export and import any teammate setup (role prompt, playbooks, tool permissions, workflow hooks — **never** secrets or private memory) as one shareable JSON/Markdown bundle so anyone on a small team can adopt proven workflows immediately.
- **Verification Gate:** End-to-end signed webhook round-trip (`n8n`/`Make`/`Zapier` -> VectoBot approval card -> callback execution) with replay protection and zero leaked credentials in blueprint exports.

### R7 — Boardroom Voice & Morning Executive Briefings
- **Architecture:** Extend `voice_v2` duplex STT -> Brain -> Chirp 3 HD pipeline beyond 1-on-1 calls into **Group Chats**, **Huddles**, and **VectoCode team reviews** with strict speaker attribution, per-Bot Chirp 3 HD voices, and verbal-approval blocks preserved.
- **Morning Executive Briefing:** Scheduled 90-second spoken rundown covering today's calendar, flagged inbox items, pending approval cards, and overnight Bot activity — fully interruptible so you can ask questions or dispatch work by voice.
- **Verification Gate:** Automated multi-participant voice routing + briefing unit/E2E tests pass cleanly, plus real EN/ES live briefing check before G3 sign-off.

### R8 — Living Memory & Self-Improving Playbooks
- **Architecture:** Upgrade static `MEMORY.md` / vector recall into structured **Decision Records**, **Entity Notes**, and safe bidirectional **Notion Org Shared Memory** sync (strictly obeying Index-first write ordering and human confirmation on canonical edits).
- **Self-Improving Playbooks:** Whenever the owner edits a Bot draft or corrects behavior twice, the Bot proposes a concise **Playbook rule card** in Today; one tap promotes it into persistent Bot behavior, eliminating repetitive prompting.
- **Verification Gate:** Zero silent overwrites of canonical Notion pages, strict Index-first ordering verified in integration tests, and clean Playbook promotion/undo E2E flow.

### R9 — Autonomous VectoCode Studio
- **Architecture:** Upgrade single-Builder worktree tasks into an end-to-end phone-first studio: **Lead Bot** scopes parallel isolated worktrees -> **Builder Bot(s)** implement -> **Visual QA Bot** captures real desktop + 390px phone screenshots + accessibility checks -> **Security Reviewer** audits the diff.
- **Single Visual Approval Card:** Owner receives **one clean review card** containing before/after screenshots, automated test pass counts, exact diff summary, and one-tap **Deploy to `main` + Verify SHA** or **Rollback**.
- **Verification Gate:** Multi-task parallel build with real Playwright screenshot verification and verified `main` rollback on a staging repository.
