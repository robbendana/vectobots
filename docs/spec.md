# Spec: SuperBot (VectoBots & VectoCode)

> Covers all In items from `docs/brief.md` for personal daily use.

## Navigation
- **Desktop:** Left rail with Primary (Chief of Staff) Bot on top, customizable Bots, Group chats, Huddles, Sprints, and quick places (`Today`, `VectoCode`, `Costs & Limits`, `Memory`, `Apps`, `Vault`, `Settings`).
- **Phone (390px+):** Bottom navigation tabs (`Chats`, `Today`, `Code`, `More`) with 47px touch targets and compact swipe-free layouts. Parked multi-user and selling menus are hidden from all navigation.

## Core Screens

### 1. Chats & 1-on-1 Bots
- **Shows:** Streamed Bot replies, tool activity, attached files, and inline approval cards from `app.sqlite`.
- **Actions:** Send message, attach files/images, edit or retry a turn, stop a running turn, switch Bot model/provider/effort, tap `Call` to enter live voice.
- **Empty state:** First-chat prompt guiding the owner to pick the Bot's role and AI provider.
- **Errors:** Clear plain-English message with Retry when a provider or limit blocks a run; never silently drops a failed turn.

### 2. Live Voice Call Screen (Duplex 1-on-1 & Chief of Staff)
- **Shows:** Active Bot avatar, live listening/speaking state, bilingual captions (toggleable), and any pending approval banner.
- **Actions:** Speak naturally in English or Spanish; interrupt mid-sentence to cut off Bot speech immediately; switch Bots or ask the Chief of Staff to coordinate team work; mute or hang up. Keyboard stays closed on mobile during calls.
- **Empty state:** Brief ready indicator showing microphone active and chosen Chirp 3 HD voice.
- **Errors:** Honest spoken and on-screen status if STT, brain, or TTS disconnects; risky actions (spend, send as owner, permanent delete, financial login) NEVER get an inline one-tap Approve inside the call screen — owner reviews full details in chat/Today.

### 3. Today & Approvals
- **Shows:** Daily brief, active waiting cards (approvals, delegated tasks, VectoCode decisions), and timeline feed.
- **Actions:** Review full recipient/amount/diff details on risky cards and Approve/Decline; trigger morning brief; check running jobs.
- **Empty state:** Calm "Nothing waiting for you" confirmation.
- **Errors:** Failed approval submissions restore the card cleanly so the owner can retry.

### 4. VectoCode
- **Shows:** Project list and 3-pane workspace (`Team` Lead + Builder + optional escalated Reviewer, `Team Chat` with code boxes & attachments, `Changes / Artifacts / Preview / Deploy`).
- **Actions:** Create or attach a task in an isolated git worktree, review diffs/boards/previews, and push approved builds to GitHub `main`.
- **Empty state:** Simple picker to link a GitHub repository or start a project.
- **Errors:** Blocked deploys record exact plain-English refusal reasons in Activity and keep working trees clean.

### 5. Memory, Apps, Vault, Costs & Limits
- **Shows:** `USER.md`, Bot Markdown notes, vector recall, connected apps (Google Workspace, Notion, GitHub, Antigravity), encrypted Vault logins, Windows laptop helper status, and live monthly spend vs. limits.
- **Actions:** Edit/forget memories, connect/disconnect apps, check remaining monthly budget, and use the Install / Go Back button when updates are staged.
- **Empty state:** Helpful link to connect an account or set a limit.
- **Errors:** Missing keys or reached spending caps explain calmly how to top up or adjust the cap without losing queued state.

## Key Flows (End-to-End Test Journeys)
1. **1-on-1 Sounding Board Call:** Tap `Call` on a Bot -> ask an open question in English or Spanish -> receive advice straight from that Bot's real brain and memory in its Chirp 3 HD voice -> interrupt mid-sentence -> Bot stops speaking immediately with zero leftover summary.
2. **Chief of Staff Voice Orchestration:** On a voice call with the Chief of Staff Bot -> ask it to coordinate specialists or run a task -> Bot triggers multi-bot work within budget -> if a risky action arises, an approval card appears in Today/chat (announced once, never auto-approved by voice).
3. **Direct Antigravity (`agy`) Run:** Assign a Bot to the official Antigravity adapter -> send a request -> `agy` executes directly with inherited AGY connectors -> `PreToolUse` hook routes risky external side effects to an owner approval card.
4. **VectoCode Worktree Build & Safe Deploy:** Request a change in VectoCode -> Builder edits inside an isolated git worktree -> automated checks pass -> owner approves on-screen -> verified commit lands on GitHub `main` with an exact deploy receipt.
5. **Spend Limit & Clean Stop:** Hit a configured monthly cap or tap `Stop` mid-run -> work halts immediately, usage records under the exact provider that started the job, and the stopped task is never silently resumed on the next question.

## AI Behavior

| The AI can… | Examples | Approval |
| --- | --- | --- |
| Read | Read chats, Bot memory/notes, VectoCode worktrees, connected app read tools, AGY inherited read connectors | none |
| Do right away (undoable) | Save memory notes, write/commit inside VectoCode worktrees, run safe checks, start Chief-of-Staff team research within caps | none, logged |
| Suggest | Spend money, send/post/email as owner, permanent deletes, financial site viewing, git push to `main`, creating new Bots | approve or decline card (with full details on Today/chat) |
| Never | Auto-approve cards by voice, access Vault/system secrets directly, overwrite backups, drop DB tables | n/a |

## Accessibility and Devices
- Minimum supported width 390px (Android Chrome PWA) plus desktop browsers (light and dark themes).
- Phone touch targets >=47px (`44px+` minimum everywhere); full keyboard navigation and clear focus outlines; high text contrast; screen-reader labels on call controls and cards.

## Copy, Tone and Look
- Languages: English and Spanish (`web/i18n/es.js` covers every visible string).
- Voice & tone: Calm, plain, jargon-free everyday language for the owner; honest about uncertainties and actual tool checks.
- Visual polish: Single coherent component style, uncluttered personal navigation (parked SaaS menus hidden), crisp spacing and zero horizontal overflow on mobile.
