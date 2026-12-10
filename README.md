<p align="center">
  <img src="docs/images/vectobots-hero.png" alt="VectoBots: Open-source self-hosted multi-bot workspace running on your own server" width="680">
</p>

<h1 align="center">VectoBots</h1>

<p align="center">
  <strong>An open-source, self-hosted AI teammate headquarters running privately on your own server.</strong><br>
  Give named AI teammates their own Linux computer, shared memory, live voice calls, and visual review boards. Built for solo builders plus small teams of 5 to 25 people under Bring-Your-Own-Account (AGY, Claude, Codex) and Bring-Your-Own-Key rules.
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-111111?style=flat-square" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/release-v0.1.5-0ea5e9?style=flat-square" alt="VectoBots v0.1.5">
  <img src="https://img.shields.io/badge/accounts-BYO%20Account%20%2B%20BYO%20Key-22c55e?style=flat-square" alt="Bring Your Own Account and Key">
  <img src="https://img.shields.io/badge/voice-4--Mode%20EN%20%2F%20ES-a855f7?style=flat-square" alt="4-Mode Voice in English and Spanish">
  <img src="https://img.shields.io/badge/engine-Rust%20%2B%20OS%20Sandbox-e8702e?style=flat-square" alt="Built in Rust with OS Sandboxing">
</p>

<p align="center">
  <a href="#why-people-self-host-vectobots">Why Self-Host</a> ·
  <a href="#see-vectobots-in-action">Visual Tour</a> ·
  <a href="#real-workflows">Real Workflows</a> ·
  <a href="#bring-your-own-accounts-keys-or-local-models">Accounts &amp; Apps</a> ·
  <a href="#get-started-in-5-minutes">5-Minute Setup</a> ·
  <a href="#for-it-teams-and-developers">Architecture &amp; Safety</a> ·
  <a href="#the-vecto-open-source-suite">Vecto Suite</a> ·
  <a href="#brand-kit">Brand Kit</a>
</p>

> **Open-Source Credit:** VectoBots (`SuperBot`) started from **David Ondrej's** MIT-licensed [SuperBot](https://github.com/davidondrej/superbot) repository ([YouTube walkthrough](https://www.youtube.com/watch?v=7-Tj5qaOUbc)). This release preserves the original MIT notice in [LICENSE](LICENSE) and adds Releases `R0` to `R9` plus updates `v0.1.1` to `v0.1.5` by **Roberto J. Bendana** (see [ROADMAP-R5-R9.md](docs/ROADMAP-R5-R9.md)).

---

## Why People Self-Host VectoBots

Most AI subscriptions keep you stuck inside a single chat box. You copy context in and paste drafts back out every time you switch models. Cloud agent tools also bill per seat and trap your work on someone else's servers while prices change overnight.

VectoBots turns one `$5` to `$20/month` Linux server into your own private office of AI teammates. You create named specialists with distinct jobs, a shared workspace folder, searchable long-term memory, and live connections to the business apps you already use.

| Question | Typical Cloud AI Tools | VectoBots on Your Server |
| :--- | :--- | :--- |
| **Monthly cost** | Extra per-seat markups on top of AI plans | `$0` middleman fees. Bring the subscriptions or keys you already pay for |
| **Provider freedom** | Locked to one vendor per app | Mix **Antigravity (AGY)**, **Claude**, **Codex**, API keys, and local **Ollama** in one office |
| **Live voice** | Separate toy chat with no real workspace access | 4-mode voice engine (`$0` local voice out of the box or BYO Gemini / OpenAI / xAI live keys) |
| **Data ownership** | Chat history plus company docs sit on vendor servers | Conversations, passwords, daily audit logs, and SQLite backups stay on your own machine |
| **Human brakes** | Risky scripts run before you blink | **Guarded / Balanced / Full Auto** Shield pauses outbound actions until you tap **Approve** on your phone |

---

## See VectoBots in Action

### 1. Visual Review Boards & Live Bot Computers (`v0.1.2`–`v0.1.4`)

Your bots do their work behind the scenes and put finished mockups, KPI dashboards, whiteboards, plus PDFs alongside web previews on one clean visual shelf for you to check.

<p align="center">
  <img src="docs/images/vectobots-boards-screens.png" alt="VectoBots Visual Review Boards with numbered comment pins alongside desktop Chrome and 720x1280 vertical phone virtual screens" width="760">
</p>

- **Pin-Bubble Reviews on Boards:** Drop numbered comment pins directly onto any spot on a dashboard, webpage mockup, or office preview. Add notes by voice or text, batch feedback together, then tap **Approve** or **Ask for changes**.
- **Up to 10 Live Bot Desktops (`720x1280` Phone & `1280x800` Desktop):** Open a bot's real Linux Chrome window in widescreen desktop view or portrait phone mode with an on-screen touch keyboard. Tap **Watch** to check progress, then tap **Take control** when a portal asks for 2FA before tapping **Give back**.

### 2. Universal Live Voice & Morning Briefings (`v0.1.3`–`v0.1.5`)

Speak to your team hands-free from your phone or laptop while walking outside or commuting, with instant interruption (`<50ms` barge-in) in English or Spanish.

<p align="center">
  <img src="docs/images/vectobots-voice-engines.png" alt="Universal Live Voice architecture: Gemini 4 Live, OpenAI Realtime, xAI Realtime, Free Local Voice, and Google Cloud Chirp v2 with a Voice Never Auto-Approves safety lock" width="760">
</p>

- **4-Mode Voice Engine (`Auto` / `Live Key` / `Free Local` / `Google Cloud Chirp v2`):** Works for **`$0` out of the box** using local continuous speech recognition plus turn-by-turn streaming audio (`piper` / browser voices). Add a personal **Gemini 4 Live**, **OpenAI Realtime**, or **xAI Realtime** key in Settings for instant duplex calls.
- **Same Brain as Chat:** Call replies always read straight from your bot's real chat context (`status` SSE sync and filtered transcripts), never generic filler.
- **Voice Never Auto-Approves:** Speaking an order starts a draft. Outbound emails, public messages, and money actions always wait for your tap on screen.

### 3. Hard Safety Brakes, 3 Permission Modes & Live Plan Quotas (`v0.1.2`–`v0.1.5`)

Giving bots real tools only works when your safety limits sit right up front. Switch cleanly between the three permission modes ([ADR 0012](docs/adr/0012-unified-permission-modes.md)) right inside the chat prompt bar, inside Bot Details, or globally under **Settings -> Rules**:

<p align="center">
  <img src="docs/images/vectobots-command-center.png" alt="VectoBots Phone Approval Gate, Connected Apps switches, and Live Cost Guardrails with subscription quota meters" width="760">
</p>

| Permission Mode | What Runs Automatically | What Pauses for Your Tap Approval | What Never Turns Off |
| :--- | :--- | :--- | :--- |
| **Guarded** | Routine reads inside the workspace | Changes, sends, posts, deletes, deploys, app writes, and payments | Explicit **Never allow** block rules, per-app ceilings, and encrypted **Vault** locks |
| **Balanced** *(Default)* | Routine file edits, local searches, non-destructive reads, and preview tasks | Sending emails or posts as you, live pushes, permanent deletes, browser form submits, and paid tools | Hard **Never allow** blocks, daily/monthly spend caps, and **Vault** secret protection |
| **Full Auto** | Every allowed workspace tool across **AGY**, **Claude**, plus **Codex** (`full_auto`) | Only blocked if an explicit spend cap or `"Never allow"` rule hits | `"Never allow"` rules, app ceilings (`Off`/`Read`/`Draft`), seat limits, and encrypted **Vault** locks |

- **One Gate Across Every AI:** Every connected CLI routes tool calls through VectoBots' single `PreToolUse` approval check, so permission rules behave identically across Antigravity, Claude, and Codex.
- **Live 5-Hour & Weekly Subscription Meters:** VectoBots polls official CLI usage across **Antigravity (`agy usage --json`)**, **Claude**, plus **Codex / ChatGPT** so you see remaining 5-hour percentages alongside weekly reset countdowns before a job hits a wall.
- **Hard Spend Caps:** Track daily, weekly, plus monthly dollar limits across every API key and bot in one view.

---

## Real Workflows

Every workflow below runs on tools already built into VectoBots today.

### For Solo Builders & Solopreneurs

Stop bouncing across ten browser tabs to hold one solo business together:

- **Chief-of-Staff Morning Briefings:** Wake up to a 90-second spoken summary in English or Spanish covering today's calendar, inbox fires, pending approvals, and finished overnight jobs. Interrupt mid-sentence to adjust priorities.
- **24/7 Background Research & Nightly Runs:** Put recurring routines on a timezone-aware schedule (`cron`) so competitor trackers alongside daily research land in **Today** before your first coffee.
- **Self-Improving Playbooks:** Edit a bot draft or repeat a preference twice, and VectoBots proposes a saved **Playbook** rule card so your bots match how you actually write.
- **Shared Cross-Bot Memory (`Living Memory`):** Store key facts and decisions once in isolated SQLite memory paired with Index-first two-way **Notion** sync so every bot stays aligned.
- **Audio, Image & Video Generation With Cost Previews:** Generate clean spoken voiceovers (`ElevenLabs`, `Fish Audio`), music (`Google Lyria`), and visuals or short clips (`Higgsfield`, `Seedance`) right inside chat after confirming exact price caps.
- **Exportable Team Blueprints:** Save any bot's persona alongside its schedules plus playbooks and webhook hooks into one shareable JSON **Blueprint** with all secrets automatically stripped.

### For Small Businesses (5 to 25 People)

Give your operations alongside delivery and sales staff steady daily coverage without extra per-seat billing:

- **Email Triage & Draft Replies:** Connect Google Workspace or Microsoft Outlook so an inbox specialist flags urgent client threads and drafts clean answers paused for human **Approve**.
- **Client Follow-Ups & Trackers (`CRM` + Notion):** Sync two-way with Notion or built-in **CRM** boards so bots spot stalled deals, prepare outreach drafts, log call notes, and surface meeting next steps.
- **Visual Books & KPI Boards:** Track receipts, weekly metrics, whiteboards, plus HTML reports inside **Boards** where teammates pin comments onto exact numbers or layouts.
- **`n8n`, `Make` & `Zapier` With Human Approval Pause:** Keep your existing 500+ business automations working while routing high-stakes steps to VectoBots over signed webhooks. Workflows hold safely until a manager taps **Approve** on their phone.
- **Encrypted Credential Vault:** Store portal logins in VectoBots' encrypted **Vault** so bots sign into web tools inside their virtual Chrome desktop without ever printing or reading raw passwords in chat prompts.
- **Multi-Bot Huddles & Optional Windows Helper:** Pull several specialists into one **Group Chat** or **Huddle** for complex reviews, or link the Windows helper when bots need scoped access to office desktop files.

---

## Bring Your Own Accounts, Keys, or Local Models

VectoBots never marks up tokens or forces one vendor. Connect what you already pay for inside **Settings -> Providers** and **Apps**:

<p align="center">
  <img src="docs/images/vectobots-byok-hub.png" alt="VectoBots BYOA headless CLIs, BYOK encrypted API keys, and private VPS server hub" width="660">
</p>

| Connection Layer | Supported Accounts, Keys & Tools | Where to Set Up |
| :--- | :--- | :--- |
| **Headless CLI Subscriptions (BYOA)** | **AGY** (Antigravity CLI), **Claude** (Claude Code CLI), **Codex** (ChatGPT / Codex CLI) with live 5h & weekly quota meters | **Settings -> AI Accounts** |
| **LLM API Keys (BYOK)** | Anthropic, OpenAI, Google Gemini, DeepSeek, OpenRouter, Groq, Mistral, Together, Cerebras, Fireworks, Perplexity, Vercel AI Gateway, or local Ollama | **Settings -> Providers** |
| **Voice Engines (4 Modes)** | **Free Local Voice (`$0`)**, **Gemini 4 Live**, **OpenAI Realtime**, **xAI Realtime**, and **Google Cloud Chirp v2** | **Settings -> Voice** |
| **Voice, Music & Media Keys** | **ElevenLabs**, **Fish Audio**, **Google Lyria**, **Higgsfield**, **Seedance** | **Apps -> Voice, music and media** |
| **Three-Door Connected Apps** | Built-in **Google Workspace**, **Outlook**, **Notion**, **GitHub**, standard **MCP** stdio servers (`botctl mcp-bridge`), inherited AGY plugins, plus signed `n8n` / `Make` / `Zapier` webhooks | **Apps** |

> **Per-App Write Guard (`v0.1.5`):** Assign each teammate **Off**, **Read**, **Draft**, or **Change** access per connected app. Even when an AI harness uses normalized underscore tool names (for example Codex calling Notion updates), single-use write passes match cleanly and block unapproved writes.

---

## How Your VPS Hosts Bots With Their Own Computer

Running VectoBots on a **Virtual Private Server (VPS)** gives your AI team an always-on home instead of living inside temporary laptop browser tabs:

- **Isolated Virtual Linux Desktops (`docs/computer.md`):** Run `deploy/install-computer.sh` so bots get Linux Chrome browsers (up to `MAX_SCREENS=10` configurable), `LibreOffice`, `pandoc`, OCR tools, and `ffmpeg` media export.
- **Take Control Anytime:** When a site needs 2FA or human input, tap **Take control** right on your phone portrait view (`720x1280`) or desktop view, sign in safely, verify the screen, and hand control back.
- **Private Networking Only:** `botd` binds strictly to `127.0.0.1:3000` with zero public ports exposed. Place **Tailscale Serve** in front for private tailnet access or **Caddy** (`deploy/Caddyfile.example`) for automatic HTTPS on your domain.
- **Safe Additive Data & Daily Backups:** Conversations, Shared Memory entries, encrypted Vault logins, and daily SQLite WAL backups stay local to your server.

### Which VPS Size Fits Your Setup

| Setup Tier | Recommended Server Specs | Typical Cost | Best For |
| :--- | :--- | :--- | :--- |
| **Starter (Headless)** | Ubuntu 24.04 or Docker · `2 vCPU · 2 to 4 GB RAM · 40 GB SSD` (`SCREENS=off`) | ~$5 to $10/mo | Inbox triage, voice briefings, Notion sync, `n8n` / `Make` / `Zapier` bridges |
| **Standard Bot Computers** | Ubuntu 24.04 · `2 to 4 vCPU · 8 GB RAM · 80+ GB SSD` (`MAX_SCREENS=3`, `4 GB` swap) | ~$10 to $20/mo | 2 to 3 live Bot Chrome browsers streaming concurrently in desktop or phone portrait view |
| **Multi-Bot Heavy Host** | Ubuntu 24.04 · `4+ vCPU · 16 GB RAM · 160 GB SSD` (`MAX_SCREENS=10`) | ~$24 to $40/mo | High-concurrency teams running multiple live browser sessions side by side |

---

## Get Started in 5 Minutes

### What You Need First

- One Linux server or local machine running Docker or Ubuntu 24.04.
- Any AI subscription or API key you already use (**AGY**, **Claude**, **Codex**, an LLM API key, or local **Ollama**).
- Five minutes to boot the server and walk through the built-in Setup Wizard.

### Option 1: Fastest Way to Try Locally or in Docker

1. Pick a sign-in password and generate a random encryption key:
   ```sh
   export AUTH_PASSWORD="choose-a-strong-password"
   export PLUGINS_KEY="$(openssl rand -hex 32)"
   ```
2. Start VectoBots (listening privately at `127.0.0.1:3000`):
   ```sh
   docker compose -f deploy/compose.yml up -d --build
   ```
3. Check server health, then open `http://127.0.0.1:3000` to finish the Guided Setup Wizard:
   ```sh
   curl -sf http://127.0.0.1:3000/healthz
   ```

### Option 2: Recommended Daily Server Setup (Ubuntu 24.04 VPS)

This script creates isolated Linux accounts while sandboxing AI workers under `bot-worker`, sealing credentials with `systemd` before starting the service:

```sh
git clone https://github.com/robbendana/vectobots.git
cd vectobots
sudo bash deploy/install-selfhost.sh
```

Next, add private HTTPS via `tailscale serve` or [deploy/Caddyfile.example](deploy/Caddyfile.example) so desktop and mobile connect privately from anywhere. To turn on live virtual Bot Chrome desktops, run `sudo bash deploy/install-computer.sh superbot` (full walkthrough in [docs/computer.md](docs/computer.md)).

<details>
<summary>Option 3: Build directly from Rust source</summary>

```sh
cp .env.example .env
# Edit .env (set AUTH_PASSWORD, USER_NAME, DEFAULT_HARNESS=agy or claude)
CARGO_INCREMENTAL=0 cargo build --release -p botd
set -a; . ./.env; set +a
./target/release/botd
```

Produces `target/release/botd` and `target/release/botctl` with the git commit SHA baked into `/healthz`. Commercial multi-user billing code stays behind optional `--features saas` and off by default.

</details>

---

## For IT Teams and Developers

Zero-trust boundary flow from your phone down to unprivileged tool runs:

<p align="center">
  <img src="docs/images/vectobots-system-flow.png" alt="VectoBots End-to-End Architecture from Your Devices through Tailscale/Caddy HTTPS, Rust botd core, and bot-worker OS Sandbox to AI CLIs and Connected Apps" width="760">
</p>

Every outbound message, webhook trigger, or browser action follows one inspectable safety loop:

<p align="center">
  <img src="docs/images/vectobots-approval-loop.png" alt="How Every Bot Action Stays Under Your Control: Trigger -> Sandboxed Run -> Shield Check -> Phone Approval (Voice Blocked) -> Safe Action + Instant Rollback" width="760">
</p>

### 4 Quick Checks After Installing

| Check | Command or Step | Healthy Result |
| :--- | :--- | :--- |
| **1. Health endpoint** | `curl -sf http://127.0.0.1:3000/healthz` | Returns `"ok": true` alongside the compiled commit SHA |
| **2. Approval brakes** | Ask a bot to draft an email or trigger a write call | **Approve / Deny** card waits in **Today** before any external write runs |
| **3. Worker sandbox** | `id bot-worker` on Linux | Unprivileged worker runs CLIs and shell tools with zero access to Vault keys |
| **4. Safe rollback** | Inspect SQLite changes (`ADD COLUMN` / `CREATE TABLE` only) | Swapping back an earlier `botd` binary works cleanly on newer database files |

<details>
<summary>Security Architecture Map, Release History (`R0`–`R9` + `v0.1.1`–`v0.1.5`) &amp; Verification Commands</summary>

<p align="center">
  <img src="docs/images/vectobots-architecture-map.png" alt="VectoBots security architecture diagram: Devices to Private HTTPS Proxy to Rust botd core to bot-worker OS sandbox" width="560">
</p>

| Milestone | Highlight | Concrete Delivery |
| :--- | :--- | :--- |
| **`v0.1.5`** | Unified App Write Passes &amp; Live Voice Sync | Normalized Codex/ChatGPT underscore MCP write approvals and bridged live voice to real Bot brain replies via `status` SSE events inside a focused multi-bot core (`f21cfef8`) |
| **`v0.1.4`** | `gemini-4-live` &amp; Mobile Screens | Switched Gemini Realtime default to `gemini-4-live`, raised `MAX_SCREENS` default to `10` with slot-collision recovery, and added dynamic desktop/portrait orientation toggles (`#screen-kbd`) |
| **`v0.1.3`** | Universal Live Voice ([ADR 0013](docs/adr/0013-universal-live-voice-proposal.md)) | Added 4-mode Voice Engine (**Gemini Live**, **OpenAI Realtime**, **xAI Realtime**, **`$0` Free Local Voice**, plus **Chirp v2**) with PCM16 streaming, barge-in, animated faces, and spend rollups |
| **`v0.1.2`** | Unified Shield &amp; Quota Meters ([ADR 0012](docs/adr/0012-unified-permission-modes.md)) | Unified **Guarded / Balanced / Full Auto** modes inside the chat composer, polled `agy usage --json` plus Claude/Codex 5h/weekly quota bars, and shipped mobile `720x1280` vertical screens |
| **`v0.1.1`** | Cross-Harness MCP &amp; Voice v2 Fixes | Added `botctl mcp-bridge` + isolated `agy-home` and Codex `-c mcp_servers` app connectors with per-harness write guards and Safari/mobile voice audio unlocks |
| **`R0`–`R9`** | Core OS Sandbox, Boards, Living Memory &amp; Bridges | Shipped Rust `botd` core, SQLite WAL pool, unprivileged `bot-worker` isolation, 90s EN/ES briefings, two-way `n8n` / `Make` / `Zapier` webhooks, Living Memory + Notion sync, and visual **Boards** |

Current release verification suite (`f21cfef8`) passes **`1,468` Rust workspace tests** (`0` failed, `4` ignored), **`cargo check -p botd --features saas --tests --locked`**, **`199` static-checked JS files**, **`3,832` EN/ES translation strings**, **`902` privacy-clean repo files (`0` findings)**, **`77` Playwright E2E checks** (`43 + 2 + 32` across desktop and `390px` phone with `0` failed), **`tests/voice-fixes.js` voice regression**, and **`4/4` EN/ES `axe-core` accessibility audits with `0` violations and `0` horizontal overflow**:

```sh
# Rust workspace + saas feature compile check + dependency audit
cargo test --workspace --locked
cargo check -p botd --features saas --tests --locked
cargo audit

# JS static checks, EN/ES i18n parity, checkpoint tests, privacy scan, bookkeeping
node scripts/js-check.js
node tests/i18n-unit.js
node scripts/i18n-extract.js --check
node --test checkpoint/test/*.test.js
node tests/voice-fixes.js phone
node scripts/privacy-check.js
python3 tools/doctor.py .

# Playwright E2E + EN/ES accessibility smoke (Linux + Chromium)
scripts/e2e.sh
node scripts/e2e-a11y-smoke.js
```

</details>

---

## The Vecto Open-Source Suite

VectoBots belongs to an ecosystem of free, MIT-licensed tools built around bring-your-own AI intelligence with zero vendor markups:

<p align="center">
  <img src="docs/images/vectobots-suite-roadmap.png" alt="The Vecto Open-Source Suite: VectoBots (Live), VectoCheck (Live), VectoSpec (Live), and VectoCode (Coming Next, AI Coding Harness)" width="760">
</p>

- **VectoBots (This Repo, Live):** Self-hosted multi-bot headquarters for daily briefings, ops, visual review boards, voice calls, and automated workflows.
- **[VectoCheck](https://github.com/robbendana/vectocheck) (Live):** Deterministic policy plus safety guardrails that check AI outputs before actions execute.
- **[VectoSpec](https://github.com/robbendana/vectospec) (Live):** Structured AI build contracts plus specification templates.
- **VectoCode (Coming Next, Standalone Repo):** An open-source, local-first **AI coding harness** built as a modular Rust workspace (`vectocode-core`, server, and native Tauri v2 desktop + Phone Companion) with isolated worktree tasks, multi-mode voice steering, interactive previews, and your own AI subscriptions.

---

## Documentation &amp; License

- [Project Plan (`R0`–`R9`)](docs/plan.md): Goals alongside acceptance checks and release status.
- [Architecture &amp; Threat Model](docs/design.md): System boundaries plus SQLite layout and `T1`–`T7` security controls.
- [Permission Modes ADR (`0012`)](docs/adr/0012-unified-permission-modes.md) &amp; [Universal Live Voice ADR (`0013`)](docs/adr/0013-universal-live-voice-proposal.md).
- [Bot Computers Guide](docs/computer.md): Live virtual Chrome screens with phone portrait mode and control handoffs.
- [Stage 4 Rollout Kit](docs/STAGE4-ROLLOUT.md): Pre-flight checks, timestamped backups, atomic swaps, and instant rollback.
- [Audit Pack](docs/reports/AUDIT-PACK.md) &amp; [R9 Gate Reports](docs/reports/R9-qa.md): Verified QA alongside code review and security reports.
- [Contributing](CONTRIBUTING.md), [Security Policy](SECURITY.md), &amp; [Changelog](CHANGELOG.md).
- **MIT License:** Free to self-host, modify, study, adapt, or fork under [LICENSE](LICENSE).

---

## Brand Kit

Official VectoBots icons, wordmarks, social banners, and color specs live in [docs/brand-kit/](docs/brand-kit/README.md) in **SVG**, **PNG**, plus **JPG** formats under the same MIT License.

| Asset | SVG | PNG | JPG |
| :--- | --- | --- | --- |
| **App Icon (Full Color)** | [SVG](docs/brand-kit/vectobots-icon.svg) | [PNG](docs/brand-kit/vectobots-icon-512.png) | [JPG](docs/brand-kit/vectobots-icon-512.jpg) |
| **App Icon (Monochrome Dark)** | [SVG](docs/brand-kit/vectobots-icon-monochrome-dark.svg) | [PNG](docs/brand-kit/vectobots-icon-monochrome-dark.png) | [JPG](docs/brand-kit/vectobots-icon-monochrome-dark.jpg) |
| **App Icon (Monochrome Light)** | [SVG](docs/brand-kit/vectobots-icon-monochrome-light.svg) | [PNG](docs/brand-kit/vectobots-icon-monochrome-light.png) | [JPG](docs/brand-kit/vectobots-icon-monochrome-light.jpg) |
| **Wordmark (Dark)** | [SVG](docs/brand-kit/vectobots-wordmark-dark.svg) | [PNG](docs/brand-kit/vectobots-wordmark-dark.png) | [JPG](docs/brand-kit/vectobots-wordmark-dark.jpg) |
| **Wordmark (Light)** | [SVG](docs/brand-kit/vectobots-wordmark-light.svg) | [PNG](docs/brand-kit/vectobots-wordmark-light.png) | [JPG](docs/brand-kit/vectobots-wordmark-light.jpg) |
| **Brand Palette Sheet** | [SVG](docs/brand-kit/vectobots-brand-palette.svg) | [PNG](docs/brand-kit/vectobots-brand-palette.png) | [JPG](docs/brand-kit/vectobots-brand-palette.jpg) |
| **Press &amp; Blog Hero Banner** | · | [PNG](docs/brand-kit/vectobots-social-card.png) | [JPG](docs/brand-kit/vectobots-social-card.jpg) |

<details>
<summary>Preview wordmarks &amp; brand palette</summary>

<table>
  <tr>
    <td width="33%" align="center"><img src="docs/brand-kit/vectobots-wordmark-dark.png" alt="VectoBots dark wordmark" width="180"></td>
    <td width="33%" align="center"><img src="docs/brand-kit/vectobots-wordmark-light.png" alt="VectoBots light wordmark" width="180"></td>
    <td width="33%" align="center"><img src="docs/brand-kit/vectobots-brand-palette.png" alt="VectoBots brand palette sheet" width="180"></td>
  </tr>
</table>

</details>
