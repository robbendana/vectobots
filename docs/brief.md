# Brief: SuperBot (VectoBots & VectoCode)

_2026-12-01 · Profiles: web-app, ai-agent-app · Track: personal · Autonomy: 2_

## The idea (owner's words)
My own personal, self-hosted replacement for commercial AI teammates: a team of customizable Bots with their own computer and persistent memory that I can talk to in live two-way voice (as sounding boards and advisors, plus a Chief of Staff that orchestrates the whole bot team to get work done) and build software with in VectoCode.

## Users and devices
- **Owner only** (single-owner personal system; bilingual English and Spanish).
- **Devices:** Android phone (installed web app on mobile Chrome) and Windows laptop (web browser + Windows laptop helper).

## The one main job
Talk naturally (by live voice or chat) with customizable AI teammates that think with their own real brain, remember your context over time, coordinate across specialists, and safely execute real coding and app tasks under your approval guardrails.

## Must-haves (owner-ranked)
1. **True single-brain live voice (two-way duplex):** Natural real-time speech where each Bot answers straight from its own brain, memory, and instructions (both as a 1-on-1 advisor/sounding board and as a Chief of Staff orchestrating multi-bot work), spoken back in Google Cloud Chirp 3 HD voices with instant cut-in and no 10-minute drop.
2. **Direct official Antigravity support:** Route Bot runs directly through the official Antigravity tool (`agy`) on the owner's plan so Bots inherit Antigravity connectors natively under Google's terms (no unofficial wrappers or scraping).
3. **Zero data loss:** Preserve all 4 live Bots, 4,000+ chat messages, persistent memory (`USER.md`, notes, recall), 26 GitHub repo links, 2 VectoCode projects, Vault entries, and spending limits via additive-only database changes.
4. **Reliable VectoCode:** Coding team (Lead + Builder, escalating only for risky changes) using isolated git worktrees, clear deploy receipts, and GitHub `main` deploys.
5. **Stronger server safety & zero freezes:** Isolate Bot shell execution as an unprivileged Linux worker user (`bot-worker`) and remove SQLite single-mutex deadlocks.
6. **Simpler daily interface & lower token waste:** Hide parked multi-user/selling features and trim unconditional prompt bloat so daily screens feel clean and fast.

## Wishes (everything else mentioned)
- Smoother group/Huddle spoken sessions reusing the unified voice pipeline.
- Cleaner Costs and Limits tracking across every Bot and feature.

## What already exists
- Live production server running install 29 (`1a8a891c` / `handoff-live-2026-12-01`) on Ubuntu Linux (2 CPU cores, 8 GB RAM), reached privately over Tailscale.
- Full Rust backend (`botd`, `botctl`, `botupdate`) + vanilla JS web app, with 4 live Bots, Vault, Google Workspace connectors, Notion, GitHub App, and Windows laptop helper already in daily use.

## Constraints
- Budget: Stay within the owner's configured monthly API limit and cloud voice pricing (target ~9 cents per 10-minute call on Google Cloud STT + Chirp 3 HD).
- Privacy & safety: Self-hosted on one private server over Tailscale; ask before spending, external sending, permanent deletes, or financial actions; never touch live server without explicit approval.
- Languages: Full English and Spanish UI and voice support.
- Owner's development machine: Windows 11 laptop (~203 GB free disk) + Ubuntu Linux server via GitHub.

## Success in a month
You tap Call on your phone or laptop, have a smooth 15+ minute bilingual conversation with your Bot's real brain in a Chirp 3 HD voice, ask your Chief of Staff to coordinate a task across your Bots, review any risky action on a clear approval card, and ship VectoCode changes reliably without hangs, lost data, or surprise bills.

---

## Scope

**The product in one sentence:** A personal, self-hosted AI teammate hub where customizable Bots remember your work, advise you and coordinate tasks in natural two-way live voice, and build software cleanly while keeping your data and approvals under lock and key.

### In

| # | Item | Why it's in |
| --- | --- | --- |
| 1 | Clean foundation reset, 4 safe waiting fixes, `/healthz` commit tag, flaky test fixes, CI | Replaces stale `main` and stops merge/test noise before refactoring |
| 2 | Direct duplex live voice (Google Cloud STT + Bot's real brain + Chirp 3 HD TTS) | Core daily feature; replaces broken two-brain voice and 10-min drops |
| 3 | Voice Chief-of-Staff team coordination + 1-on-1 sounding-board calls | Lets owner brainstorm and trigger multi-bot work safely by voice |
| 4 | Official Antigravity (`agy`) harness adapter inheriting AGY connectors | Core requested provider path compliant with Google terms |
| 5 | Existing Bots, 1-on-1 chats, persistent memory (`USER.md`, notes, recall) | Preserves the owner's accumulated data and daily workflow |
| 6 | OS isolation (`bot-worker` Linux user), leaner approval gate, SQLite WAL pool | Fixes root security risk and eliminates single-mutex server freezes |
| 7 | VectoCode isolated git worktrees, structured handoffs, verified deploy receipts | Stops dirty working-copy collisions and wasted team tokens |
| 8 | Today feed, connected apps (Google/Notion/GitHub), Vault, laptop helper, Costs/Limits | Daily personal tools that stay working throughout |
| 9 | Quarantine parked selling/multi-user features, trim prompt bloat, UI polish pass | Simplifies bloated UI and cuts per-turn token waste |

### Out (for now)

| Item | Why | Stand-in (what covers it for now) |
| --- | --- | --- |
| Multi-user seats, invites, licensing, Stripe checkout, first-run claim | Single-owner personal goal (`HANDOFF-2026-12-01.md` §5.2) | Quarantined behind Cargo feature flag (`saas`, off by default); DB tables preserved |
| Slack DM bridge & setup packs | Unused on live personal server | Quarantined behind `saas` flag; web app + PWA handles all channels |
| Local on-device Whisper/TTS models on the server | Server has 2 CPU cores / 8 GB RAM — insufficient next to Chrome screens | Cloud Google STT + Chirp 3 HD TTS |
| Gmail trash via Google MCP elicitation (`1uxt4i`) | Unsigned PR requiring Google project scope verification | Archive/label works in Gmail; revisit only if needed later |
| Render & Railway deploy targets, VectoCode "Work on my laptop" | Parked in handoff | GitHub `main` push + Vercel project deploy |

### Fixed screens, pages or pieces
1. **Left Rail & Chats** (1-on-1 customizable Bots, Group chats, Huddles, Sprints)
2. **Live Voice Call Overlay / Screen** (1-on-1 sounding board + Chief of Staff coordination + safety card banner)
3. **Today** (daily brief, waiting approvals, activity feed)
4. **VectoCode** (Team chat, Worktree changes/diff, Artifacts/Boards, Preview & Deploy)
5. **Memory, Apps & Settings** (Notes/Recall/USER.md, Google/Notion/GitHub/Antigravity, Vault, Laptop helper, Costs & Limits)

### Scope rules
1. **Fixed structure.** A new screen or feature needs an approved change request.
2. **Ideas go through `change-request`.** They're written down, costed and approved before building.
3. **Each release ships working.** No half-built screens or live pushes without Gate G3 verification.
4. **Additive data only.** Never drop or rename SQLite tables or columns (`AGENTS.md`).
5. **Real-path voice proof.** Never sign off voice work without a real live audio call against Google and the Bot's real brain.
