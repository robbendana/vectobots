<p align="center">
  <img src="docs/images/vectobots-hero.png" alt="VectoBots: Open-source self-hosted multi-bot workspace running on your own server" width="640">
</p>

<h1 align="center">VectoBots</h1>

<p align="center">
  <strong>An open-source, self-hosted multi-bot AI workspace running privately on your own server.</strong><br>
  Give your AI teammates their own Linux computer, long-term memory, live voice, plus a coding studio. Built for solo builders and small teams of 5 to 25 people under a Bring-Your-Own-Account (AGY, Claude, Codex) and Bring-Your-Own-Key API model.
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-111111?style=flat-square" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/architecture-BYO%20Account%20%2B%20BYO%20Key-0ea5e9?style=flat-square" alt="Bring Your Own Account and Bring Your Own Key">
  <img src="https://img.shields.io/badge/built%20for-Solo%20Builders%20%26%205--25%20Person%20Teams-22c55e?style=flat-square" alt="Built for solo builders and 5 to 25 person teams">
  <img src="https://img.shields.io/badge/hosting-Self--Hosted%20VPS%20or%20Local-3b82f6?style=flat-square" alt="Self-hosted on your VPS or local machine">
  <img src="https://img.shields.io/badge/engine-Rust%20%2B%20OS%20Sandbox-e8702e?style=flat-square" alt="Built in Rust with OS Sandboxing">
</p>

<p align="center">
  <a href="#why-self-host-a-multi-bot-workspace">Why Self-Host</a> ·
  <a href="#real-use-cases">Use Cases</a> ·
  <a href="#bring-your-own-account-or-any-api-key">BYO Accounts &amp; APIs</a> ·
  <a href="#how-you-stay-in-control">Stay in Control</a> ·
  <a href="#get-started-in-5-minutes">5-Minute Setup</a> ·
  <a href="#for-it-teams-and-developers">Architecture</a> ·
  <a href="#brand-kit">Brand Kit</a>
</p>

> **Open-Source Credit:** VectoBots (`SuperBot`) started from **David Ondrej's** MIT-licensed [SuperBot](https://github.com/davidondrej/superbot) repository ([YouTube walkthrough](https://www.youtube.com/watch?v=7-Tj5qaOUbc)). This release preserves the original MIT notice in [LICENSE](LICENSE) and adds Releases `R0` to `R9` by **Roberto J. Bendana** (see [ROADMAP-R5-R9.md](docs/ROADMAP-R5-R9.md)).

---

## Why Self-Host a Multi-Bot Workspace

Most AI subscriptions keep you stuck inside a single chat box. You copy context in, paste drafts out, and start over when you switch tools. Paid cloud agent platforms also charge per seat, lock you into one provider, and hold your company files on someone else's servers.

VectoBots turns a $5 to $15/month Linux server into your own private multi-bot headquarters. You create named AI teammates with distinct jobs, a shared workspace folder, long-term memory, and direct connections to your real tools.

- **Zero per-seat SaaS markups:** Run one chief-of-staff bot or a full team of specialists for 5 to 25 staff without paying extra subscription markups per user.
- **Zero vendor lock-in:** Assign one teammate to your **AGY** account, another to **Claude** or **Codex**, and route background chores to affordable APIs or local models on your own network.
- **Your client data stays on your server:** Chats, business notes, encrypted passwords, and backups live in your own database under your control.
- **One mobile-friendly command center:** Message bots, take 90-second voice briefings in English or Spanish, review visual dashboards, and tap **Approve** from your phone.

---

## Real Use Cases

Every workflow below uses tools built directly into VectoBots today.

### For Solo Builders &amp; Solopreneurs

Stop jumping between five separate apps and browser tabs just to run a one-person business:

- **Chief-of-Staff Morning Routine:** Wake up to a 90-second spoken briefing in English or Spanish summarizing today's calendar, urgent inbox emails, pending approvals, and what your bots finished overnight. Interrupt mid-sentence to ask follow-ups or assign a task.
- **Ship Websites, Portals &amp; Internal Tools in VectoCode:** Describe a feature or landing page in plain language. Your bot team writes the code in a safe copy, takes desktop and phone screenshots to verify the layout, and waits for one tap before publishing.
- **24/7 Background Research &amp; Nightly Runs:** Schedule daily routines (`cron`) or overnight dream runs so research, competitor notes, and draft updates are waiting in **Today** when you sit down with coffee.
- **Self-Improving Playbooks:** Whenever you edit a bot's draft or repeat a rule twice, VectoBots creates a one-tap **Playbook** rule card so your team matches your personal voice automatically.
- **Voice &amp; Media Production With Your Own Keys:** Generate spoken audio clips (`ElevenLabs`, `Fish Audio`), background music (`Google Lyria`), and images or short videos (`Higgsfield`, `Seedance`) right inside your workspace with upfront price approval.
- **Save &amp; Reuse Proven Bot Setups:** Export any bot's role, schedules, playbooks, plus webhook hooks as a clean **Blueprint** JSON file (secrets automatically scrubbed) to reuse across projects or share with other builders.

### For Small Businesses (5 to 25 People)

Give a lean operations, sales, or delivery team reliable daily help without hiring a full engineering department:

- **Email Triage &amp; Draft Replies:** Connect Google Workspace or Microsoft Outlook so a dedicated bot scans incoming mail, flags what needs attention, and prepares clean draft replies waiting on your **Approve** tap.
- **Lead &amp; Client Follow-Ups (`CRM` + Notion):** Sync two-way with Notion or built-in **CRM** and **Tracker** boards so bots spot stalled leads, prepare tailored follow-up messages, and log meeting decisions and next actions.
- **Bookkeeping &amp; KPI Dashboards (`Books` + `KPI`):** Use built-in **Books**, **KPI**, **Design**, plus **Whiteboard** templates on the **Boards** screen to collect receipts, track weekly numbers, and review visual reports in one place.
- **`n8n`, `Make` &amp; `Zapier` With Human Brakes:** Keep your existing 500+ business automations running, and send tricky decisions to VectoBots over signed webhooks. External workflows pause safely until an owner or manager taps **Approve** on their phone.
- **Shared Password Vault Without Password Exposure:** Save tool logins inside the built-in encrypted **Vault** so bots can log into portals in a real browser session without ever seeing or printing your raw passwords.
- **Cross-Team Huddles &amp; Windows Helper:** Bring multiple bots into one **Group Chat** or **Huddle** to coordinate multi-step jobs, or link the optional Windows helper when a bot needs controlled access to files on an office laptop.

---

## Bring Your Own Account or Any API Key

VectoBots never marks up AI tokens or locks you to one provider. Connect the accounts and encrypted keys you already pay for inside **Settings -> Providers** and **Apps**:

| Connection Type | What You Plug In | Where to Check in App |
| --- | --- | --- |
| **Headless CLI Subscriptions (BYOA)** | **AGY** (Antigravity CLI), **Claude** (Claude Code CLI), **Codex** (ChatGPT / Codex CLI) | **Settings -> AI Accounts** |
| **LLM API Keys (BYOK)** | Anthropic, OpenAI, Google Gemini, DeepSeek, OpenRouter, Groq, Mistral, Together, Cerebras, Fireworks, Perplexity, Vercel AI Gateway, or local Ollama | **Settings -> Providers** |
| **Voice, Image &amp; Video Keys** | **ElevenLabs**, **Fish Audio**, **Google Lyria**, **Higgsfield**, **Seedance** | **Apps -> Voice, music and media** |
| **Web Search &amp; Business Apps** | **Brave Search**, **Tavily**, **Firecrawl**, **Exa**, Google Workspace, Outlook, Notion, GitHub, MCP servers, `n8n` / `Make` / `Zapier` | **Apps** |

<details>
<summary>Diagram: how BYOA accounts, API keys, and your VPS fit together</summary>

<p align="center">
  <img src="docs/images/vectobots-byok-hub.png" alt="VectoBots BYOA and BYOK summary diagram" width="480">
</p>

</details>

---

## How You Stay in Control

Choose an approval mode for the work you’re doing. VectoBots also keeps app access and spending limits visible alongside your workspace:

<table>
  <tr>
    <td width="50%" align="center" valign="top">
      <img src="docs/images/vectobots-command-center.png" alt="VectoBots control screens: Phone Approval Gate, Connected Apps, Live Cost Guardrails" width="360"><br>
      <sub><b>Safety brakes:</b> Phone approvals, per-app rules, and spend caps</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <img src="docs/images/vectobots-studio.png" alt="VectoCode Studio workspace and Boards review canvas" width="360"><br>
      <sub><b>VectoCode &amp; Boards:</b> Isolated builds, visual QA, and one-tap deploy</sub>
    </td>
  </tr>
</table>

- **Guarded:** Pauses for approval before risky or external actions, subject to explicit owner rules.
- **Balanced (default):** Handles routine work such as edits, local builds, and searches. Actions such as sending as the owner, posting publicly, or deploying to production still require approval.
- **Full Auto:** Runs without routine approval prompts. Explicit blocks, per-app access limits, isolated seats, and configured spend caps still apply.

Set a workspace default in **Settings → Rules** or choose a mode for an individual bot. The same policy applies across Claude Code, Codex, and Antigravity. App access is separate: giving a bot more autonomy does not give it extra access to a connected app. [See how the modes work](docs/adr/0012-unified-permission-modes.md).

- **Phone Approval Cards:** When an action needs approval, VectoBots shows a card on desktop or phone. A voice response does not grant approval.
- **Simple App Permissions:** Connect Google Workspace, Microsoft Outlook, Notion, GitHub, MCP servers, or `n8n` / `Make` / `Zapier` through one **Apps** screen. Set every teammate to **Off**, **Read**, **Draft**, or **Change**.
- **Hard Spend Limits:** Track daily, weekly, plus monthly AI costs from one screen. Set a monthly dollar ceiling so a busy week never surprises your card.

### Build Dashboards and Websites (VectoCode)

Need a client portal, internal tracker, or landing page? Open **VectoCode** inside the same app instead of juggling separate coding tools:

1. **Describe what you need** in plain English or Spanish.
2. **Your bot team builds and checks a safe copy** by running automated tests and taking desktop plus phone screenshots to catch broken layouts early.
3. **Review and publish in one tap** from a single visual card, or roll back to the previous working version right away if you want changes.

**Boards** (**Design**, **Dashboard**, **Whiteboard**) give your bots one visual shelf for mockups, live charts, and team plans where you can leave comments or approve work.

---

## How Your VPS Hosts Bots With Their Own Computer

Running VectoBots on a **Virtual Private Server (VPS)** gives your AI teammates a real, always-on home instead of living inside temporary browser tabs on your laptop:

- **A virtual Linux desktop per bot (optional):** Enable live Bot screens (`deploy/install-computer.sh`) so each bot gets its own Chrome browser, office suite (`LibreOffice`, `pandoc`, PDF OCR), audio/video tools (`ffmpeg`), and shared sign-in session.
- **Watch live and step in when needed:** Tap **Watch** on any running bot from your phone or desktop. When a site shows a 2FA prompt or CAPTCHA, tap **Take control**, sign in yourself, and tap **Give back** so the bot finishes its job.
- **Private VPS networking:** VectoBots listens only on `127.0.0.1:3000`. Put **Tailscale Serve** in front for private tailnet-only access (zero public ports open) or use **Caddy** (`deploy/Caddyfile.example`) for automatic HTTPS on your own domain.
- **Built-in daily backups:** Your server stores chats, memories, encrypted Vault passwords, and SQLite backups locally on your VPS so you can roll back or migrate anytime.

### Which VPS Size Do You Need

| Setup Tier | Recommended VPS Specs | Typical Cost | Best For |
| --- | --- | --- | --- |
| **Starter (Headless)** | Ubuntu 24.04 or Docker · `2 vCPU · 2–4 GB RAM · 40 GB SSD` (`SCREENS=off`) | ~$5 to $10/mo | Inbox triage, voice briefings, Notion sync, `n8n` / `Make` / `Zapier` bridges, VectoCode |
| **Full Bot Desktops** | Ubuntu 24.04 · `2 vCPU · 8 GB RAM · 80+ GB SSD` (`MAX_SCREENS=3`, `4 GB` swap) | ~$10 to $20/mo | Up to 3 live Bot Chrome browsers streaming simultaneously (`docs/computer.md`) |

---

## Get Started in 5 Minutes

### What You Need First

- One Linux VPS or local machine running Docker or Ubuntu 24.04.
- An AI subscription or API key you already pay for: **AGY**, **Claude**, or **Codex** via headless CLI, plus any LLM, Search, or Voice/Media API key.
- Five minutes to boot the server and walk through the built-in Setup Wizard in your browser.

### Option 1: Fastest Way to Try It (Docker)

1. Pick a sign-in password and generate a random encryption key:
   ```sh
   export AUTH_PASSWORD="choose-a-strong-password"
   export PLUGINS_KEY="$(openssl rand -hex 32)"
   ```
2. Start VectoBots (bound safely to your machine at `127.0.0.1:3000`):
   ```sh
   docker compose -f deploy/compose.yml up -d --build
   ```
3. Check that it is running, then open `http://127.0.0.1:3000` in your browser to finish the Guided Setup Wizard:
   ```sh
   curl -sf http://127.0.0.1:3000/healthz
   ```

### Option 2: Best for Daily Business Use (Ubuntu 24.04 VPS)

This script sets up a dedicated system account, locks bots inside an isolated Linux sandbox (`bot-worker`), encrypts your passwords with `systemd`, and starts the app cleanly on your server:

```sh
git clone https://github.com/robbendana/vectobots.git
cd vectobots
sudo bash deploy/install-selfhost.sh
```

Next, put private HTTPS access in front of `http://127.0.0.1:3000` using [deploy/Caddyfile.example](deploy/Caddyfile.example) or `tailscale serve` so you and your phone connect privately from anywhere. To give bots live virtual desktops and Chrome browsers on your Ubuntu VPS, run `sudo bash deploy/install-computer.sh superbot` (see [docs/computer.md](docs/computer.md)).

<details>
<summary>Option 3: Build directly from Rust source (for developers)</summary>

```sh
cp .env.example .env
# Edit .env (set AUTH_PASSWORD, USER_NAME, DEFAULT_HARNESS=agy or claude)
CARGO_INCREMENTAL=0 cargo build --release -p botd
set -a; . ./.env; set +a
./target/release/botd
```

Outputs `target/release/botd` and `target/release/botctl` with the git commit SHA compiled into `/healthz`. Multi-user commercial modules stay quarantined behind `--features saas` and are excluded from default personal builds.

</details>

---

## For IT Teams and Developers

Minimal zero-trust layout on your server:

`Phone / Browser` → `Tailscale / Caddy HTTPS` → `Rust Core (botd)` → `OS Sandbox (bot-worker)`

### What to Check Right After Install

| Check | How to Check | What Passing Looks Like |
| --- | --- | --- |
| **1. Server health** | Run `curl -sf http://127.0.0.1:3000/healthz` | Returns `"ok": true`, compiled git commit SHA, and `"saas": false` |
| **2. Approval brakes** | Ask a bot to draft an email or webhook call | An **Approve / Deny** card waits in **Today** before any external step runs |
| **3. Bot isolation** | Run `id bot-worker` on your Linux host | Bot CLIs and shell runs execute unprivileged with zero access to Vault secrets |
| **4. Safe rollback** | Inspect SQLite migrations (`ADD COLUMN` only) | Rolling back to an earlier `botd` binary works cleanly on existing data |

<details>
<summary>Architecture Diagram, Flowcharts, R0–R9 Release Scorecard &amp; Test Commands</summary>

<p align="center">
  <img src="docs/images/vectobots-architecture-map.png" alt="VectoBots security architecture: Devices to Private HTTPS Proxy to Rust botd core to bot-worker OS sandbox" width="520">
</p>

```mermaid
flowchart TD
    client["Phone PWA & Desktop Browser (EN / ES)"] -->|"HTTPS (Tailscale Serve / Caddy)"| proxy["Loopback Reverse Proxy (127.0.0.1:3000)"]
    proxy -->|"Cookie Auth + Sec-Fetch-Site Check"| server["botd Core (Rust / Axum, user: superbot)"]
    server --> db["SQLite WAL Pool (Additive Migrations Only)"]
    server --> voice["Voice v2 Pipeline (Google STT -> Brain -> Chirp 3 TTS)"]
    server --> gate["Approval Gate (review.rs + PreToolUse)"]
    gate -->|"Spawn as unprivileged Linux user"| worker["bot-worker OS Sandbox (No read on Vault / Keys / Creds)"]
    worker --> adapters["Headless CLIs & BYOK APIs: AGY | Claude | Codex | Any LLM / Media API"]
    worker --> doors["Three-Door Connectors: Stdio/Official MCP | Inherited AGY | n8n / Make / Zapier"]
```

```mermaid
flowchart LR
    trigger["Owner Request or Signed Webhook"] --> worktree["Isolated Worktree or Bot Run (bot-worker)"]
    worktree --> checks["Automated Checks + Playwright Visual QA + Security Diff Audit"]
    checks --> card["Single Approval Card on Phone / Desktop (Voice Blocked)"]
    card -->|"Tap Approve"| deploy["Execute Action or SHA-Pinned Deploy to main"]
    deploy -->|"Instant Safety Net"| rollback["One-Command Binary Rollback (Additive SQLite)"]
```

| Release | Focus | Concrete Outcome |
| --- | --- | --- |
| **R0** | Foundation &amp; CI | Embedded commit SHA in `/healthz`, deterministic limit/git fixes, fail-closed archive &amp; approval banner hardening, 4-job Ubuntu CI |
| **R1** | Duplex Voice v2 &amp; **AGY** | Direct `Google Cloud STT -> Bot Brain -> Chirp 3 HD TTS` pipeline (`<50ms` barge-in), verbal-approval block, official Antigravity (**AGY**) adapter |
| **R2** | OS Sandbox &amp; SQLite WAL | Unprivileged `bot-worker` Linux user isolation, concurrent WAL read/write connection pool, modular `review.rs` gate, `Caller::User` route auth |
| **R3** | VectoCode Worktrees | Per-task isolated git worktrees, structured task briefs, automated free checks with Reviewer escalation, verified `main` SHA deploy receipts |
| **R4** | Pure Self-Host Core | Multi-user commercial modules quarantined behind `--features saas` (off by default), `-43.8%` to `-46.6%` prompt trim, static JS checks, EN/ES a11y polish |
| **R5** | Open-Source &amp; Connectors | 5-minute Ubuntu/Docker bootstrap, Guided Setup Wizard, Three-Door Connector Catalog + local stdio MCP runner, 3 small-org starter workflows |
| **R6** | Workflow Bridge &amp; Blueprints | Signed two-way `n8n` / `Make` / `Zapier` webhooks with replay protection and phone Approval Pause, zero-secret Bot Blueprint export/import |
| **R7** | Boardroom Voice &amp; Briefings | Multi-bot Group chats and Huddles plus VectoCode duplex voice with per-bot Chirp 3 HD voices plus scheduled 90-second interruptible morning briefings |
| **R8** | Living Memory &amp; Playbooks | Cross-bot isolated Decision/Entity memory, Index-first two-way Notion sync, and automatic Playbook proposals learned from repeated owner edits |
| **R9** | VectoCode Studio | Parallel Lead-to-Builder worktree orchestration, Playwright desktop/mobile Visual QA screenshots, security diff audit, single visual approval card |

Verified across `1,839` Rust workspace tests (plus `--features saas` check and `cargo audit`), `213` static-checked JS files, `4,215` EN/ES translation keys, `77` checkpoint worker tests, `111` Playwright E2E checks (desktop + 390px phone), `4/4` EN/ES `axe-core` accessibility audits with `0` violations, and `0` privacy-check findings:

```sh
# Rust workspace + optional saas compile check + dependency audit (Linux / Ubuntu)
cargo test --workspace --no-fail-fast
cargo check -p botd --features saas --tests
cargo audit

# JS hygiene, EN/ES i18n parity, worker tests, privacy scan, and bookkeeping (cross-platform)
node scripts/js-check.js
node tests/i18n-unit.js
node scripts/i18n-extract.js --check
node --test checkpoint/test/*.test.js
node scripts/privacy-check.js
python3 tools/doctor.py .

# Playwright E2E + EN/ES accessibility smoke (Ubuntu + Chromium)
scripts/e2e.sh
node scripts/e2e-a11y-smoke.js
```

</details>

---

## Documentation &amp; License

- [Project Plan (`R0`–`R9`)](docs/plan.md): Goals, acceptance checks, and release status.
- [Architecture &amp; Threat Model](docs/design.md): System diagram, SQLite schema, and `T1`–`T7` security controls.
- [Releases 5–9 &amp; Calling Card Roadmap](docs/ROADMAP-R5-R9.md): Three-Door Connector design and open-source strategy.
- [Stage 4 Rollout Kit](docs/STAGE4-ROLLOUT.md): Pre-flight checks, timestamped backups, atomic binary swap, and instant rollback.
- [Audit Pack](docs/reports/AUDIT-PACK.md) &amp; [R9 Gate Reports](docs/reports/R9-qa.md): Evidence across QA, Code Review, and Security audits.
- [Security Policy](SECURITY.md) &amp; [Changelog](CHANGELOG.md).
- **MIT License:** See [LICENSE](LICENSE).

---

## Brand Kit

Official logos, wordmarks, social banners, and color specs live in [docs/brand-kit/](docs/brand-kit/README.md) in **SVG**, **PNG**, plus **JPG** formats under the same MIT License.

| Asset | SVG | PNG | JPG |
| --- | --- | --- | --- |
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
