# Apps (connected accounts)

Connected accounts let Bots use your apps (Gmail, Calendar, Drive, Notion, Slack, GitHub...)
through their official MCP servers. You add an account once and sign in once, then choose how
far each Bot may go with it. Open Settings > Connected accounts.

## Access levels

Each account has a level per Bot, plus one for "New Bots" (every Bot without its own):

| Level | The Bot may |
|---|---|
| No access | not use it at all |
| Read only | search, list, read |
| Read and draft | also make drafts you send yourself |
| Read and change | also send, create, edit, delete. Each change still asks you first, unless you answered "Yes, stop asking" for that exact tool (Settings > Rules) |

New accounts start at read and draft for every Bot. A tool counts as reading when its name
starts with get, list, search, read, fetch, find, query, view, describe, lookup, count or
suggest; as a draft when it is create_draft or update_draft; anything else is a change.
botd checks the level twice: in the approval hook (with a plain reason the Bot passes on),
and again in the forwarder, so a Bot can't go around it.

## How it works

- **Sign-in:** botd signs in for you (OAuth with PKCE). For most apps it finds the sign-in
  page itself and registers as "VectoBots". Google needs your own app key (below). Some
  apps (GitHub) take a pasted key instead. PostHog takes a personal API key plus its project id and host (us or eu), all sealed; it has no MCP address, so Bots only read it through `botctl code analytics` (see [vectocode-ship.md](vectocode-ship.md)).
- **Keys stay on the server:** they are kept in `DATA_DIR/plugins.secrets`, encrypted
  (XChaCha20-Poly1305) with the `plugins_key` systemd credential. The plugin list
  (`plugins.json`) holds no secrets. Bots can't read either file.
- **Bots never see keys:** a Bot's Claude Code gets an MCP config pointing at
  `botd /api/mcp/<bot>/<plugin>`. botd checks that the Bot may use that plugin, adds the
  key, and forwards the request. botd refreshes keys before they expire.
- **Approvals still apply:** within a Bot's level, reading and drafts run freely. A change
  goes through the approval rules (Approve / Deny card, "stop asking", batch approvals).
  The forwarder refuses a change that wasn't just allowed that way.
- **Several accounts:** add the same app again with a label ("Work", "Personal"). Each copy
  shows the account it's signed in to, and Bots see them as separate tools
  (`mcp__gmail-work__...`, `mcp__gmail-personal__...`).

## Server setup (once)

1. Create the encryption key:
   `head -c 32 /dev/urandom | sudo systemd-creds encrypt --name=plugins_key - /etc/credstore.encrypted/superbot-plugins.cred`
2. `sudo systemctl edit --full botd`: uncomment the `plugins_key` line.
3. `sudo systemctl edit botd`: add `Environment=PUBLIC_URL=https://<your app's Tailscale address>`.
   Sign-in pages send your browser back to `PUBLIC_URL/oauth/callback`. The address only has
   to work from your own browser; it doesn't have to be public.
4. Restart: `sudo systemctl restart botd`. The log says `Plugins: on.`

If the key is ever lost, plugins need signing in again; nothing else breaks.

## Google (Gmail, Calendar, Drive, Docs, Sheets, Slides)

Step by step, with a task you can give your Bot: [connect-google.md](connect-google.md).

A Google account is one tile on the Apps page ("Google · Work"). One sign-in covers every
service added under that label: botd asks Google for all their scopes at once and gives each
service the same keys. Adding a service later means signing in again once.

Google's own MCP servers need an OAuth client from your Google Cloud project. The Apps
page shows these steps with your exact redirect address:

1. In Google Cloud, signed in as your work account, create a project (e.g. VectoBots).
2. Enable the APIs (gmail, calendar-json, drive, docs, sheets, slides) and the MCP services
   (gmailmcp, calendarmcp, drivemcp, docsmcp, sheetsmcp, slidesmcp). Google may require
   joining the Workspace Developer Preview Program for the MCP services.
3. Google Auth Platform: app name VectoBots. Audience **External**, so regular @gmail.com
   accounts can sign in too, then **Publish app**. Unpublished ("testing") apps lose their
   sign-ins every 7 days. A published personal app shows an "unverified app" screen at
   sign-in; continue past it. (Work-account only? **Internal** works and skips that screen.)
4. Clients: create a **Web application** client (tick "Use this client for an AI-powered
   agent" if shown) with redirect URI `PUBLIC_URL/oauth/callback`.
5. Paste the client ID and secret on the Apps window, then add Gmail, Calendar and Drive
   once per account, each with a label.

Scopes requested (Google's recommended set): Gmail read + compose, Calendar read-only and
free/busy, Drive read + files the app creates, Docs/Sheets/Slides read and edit, plus
`openid email` to show which account is connected.

## Presets

| Plugin | Server | Sign-in |
|---|---|---|
| Gmail, Calendar, Drive, Docs, Sheets, Slides | `https://<x>mcp.googleapis.com/mcp/v1` | Google app key |
| Notion | `https://mcp.notion.com/mcp` | Sign in |
| Slack | `https://mcp.slack.com/mcp` | Slack app key |
| GitHub | `https://api.githubcopilot.com/mcp/` | Personal access token |
| Vercel | `https://mcp.vercel.com` | Sign in |
| Canva | `https://mcp.canva.com/mcp` | Sign in |
| Supabase | `https://mcp.supabase.com/mcp` | Sign in |
| Linear | `https://mcp.linear.app/mcp` | Sign in |
| Asana | `https://mcp.asana.com/v2/mcp` | Sign in |
| Stripe | `https://mcp.stripe.com` | Sign in |

Anything else: "Add another app" with its https address (`GET /api/plugins/probe?url=` finds its
name and whether it signs in, wants a key, or neither).

## The Apps screen list

Each catalog entry says `group` (mail, talk, notes, money, plan, make, customers, research, build,
numbers), `effort` (tap, key, guided), `minutes`, `pack` (builder), `status` (available or soon),
`soon` and `rank` (build order, lower first). "Soon" apps show but can't be added yet ("Not ready yet").
Soon: Microsoft OneDrive, Apple iCloud, Figma (Figma only lets approved apps connect). Addresses are
from the checked list in the launch plan; Microsoft and Apple have none yet.

Available but `untested: true` (set up from published facts, no real sign-in tried yet): Firecrawl,
PostHog, Buffer, Higgsfield (all one tap, found by discovery plus dynamic registration; Firecrawl's
consent also asks which team) and HubSpot (guided: no dynamic registration, the customer makes an MCP
connector in their HubSpot and pastes the client ID and secret via `POST /api/plugin-apps/hubspot`;
sign-in addresses come from discovery, not a preset, because the facts list none). The view also
returns `hubspot: {clientId, secretSet}`. Remove an id from `untested()` in `plugins.rs` once a real
sign-in worked.

## Plan (Free / Pro) and "Tell me when"

`plugins::is_pro(dir)` is the single switch the license work will drive: env `VECTOBOTS_PLAN`
(`free` or `pro`), else `DATA_DIR/plan.json` `{"plan":"free"|"pro"}`, else Pro (no license system yet,
so self-hosters lose nothing). The view returns `pro` from it. On Free, adding an app by address is refused
("Adding your own apps is part of Pro"); every app from the list, including one email and one
calendar, stays open.

`POST /api/plugins/interest {id}` (user only) records "tell me when" for a coming-soon app (ids with
status soon only; others are refused). It keeps per-app counts, one per owner, with a timestamp and no
personal data, in `DATA_DIR/app-interest.json`. The view returns `interest: [ids]` this owner tapped.

## Added apps (Add another app)

Not reviewed by us, so the server is strict and the web can't loosen it:

- Starts with one Bot (the `bot` the owner names) at read only; nobody else. Raising it is the owner's choice.
- Public https names only: no IP addresses, `localhost`, `.local`, `.internal`, user names in the address.
  Names that resolve to private addresses are refused each time they're used.
- No redirects to another host (calls and sign-in). The key goes only to the address it was added for.
- A tool not clearly read-only is a change, and a "read" name that also says send, delete, write... too.
  A change always shows the Approve / Deny card: no "stop asking", no batch OK. Sending and posting
  can never be "stop asking" for any app.
- The tool list is remembered the first time. If it changes, the app pauses (`paused: true`) and
  calls are refused until the owner calls `POST /api/plugins/{id}/approve-tools`.
- Pro only: on Free the server refuses to add one (see Plan below). The view's `pro` says which.

## Slack

Slack's MCP server (`https://mcp.slack.com/mcp`) signs in as you with your own Slack app
(the one Bots chat through, `deploy/slack-app-manifest.yaml`). Add the redirect address
`PUBLIC_URL/oauth/callback` and the user scopes from that manifest, then paste the app's
client ID and secret under Slack app key. Slack only allows internal or Marketplace apps
to use its MCP server. Not tested against Slack yet.

Not done yet: apps whose servers only run as a local command.

## Email and calendar card, and Outlook

The top of the Apps page has an "Email and calendar" card (`web/features/mail.js`): Apple (soon), Google (Gmail + Google Calendar)
or Microsoft (Outlook mail + calendar). There is no shared VectoBots Google or Microsoft app: the user makes their own once
(Google: see connect-google.md; Microsoft: an Entra app registration, platform "Mobile and desktop applications" with custom redirect `PUBLIC_URL/oauth/callback` and "Allow public client flows" set to Yes (no client secret), delegated
Graph permissions Mail.Read, Mail.ReadWrite, Mail.Send, Calendars.ReadWrite, offline_access, openid, profile, email; the secret stays
optional in the form) and saves its client ID (and secret) with `POST /api/plugin-apps/microsoft {clientId, clientSecret}`
(user only). Then one Connect button adds and signs in Gmail + Calendar together, or Outlook.

Outlook is a built-in app (`server/src/builtin/outlook.rs`, id `outlook`, address `builtin:outlook`), answered by botd through
Microsoft Graph with the user's own token. Tools: `search_mail`, `read_mail`, `list_events`, `search_events` (Read);
`create_draft_email` (Draft); `send_email`, `create_event`, `update_event`, `delete_event`, `respond_to_event` (Change: always ask,
and sending can never be "stop asking"). The same holds in every app: anything that reaches another person (send, reply, forward, invitations, an event with guests or a meeting being changed or cancelled, `respond_to_event`, share, post, direct messages, calls, campaigns, assigning a task to someone) always asks and offers no "stop asking" (`review::reaches_others`). Mail and event text is returned after a note saying it is data, not instructions.

Free: one email app (Gmail or Outlook) and one calendar (Google Calendar or Outlook), refused in `Plugins::add` through
`builtin::outlook::mail_limit_ok`. Pro: no limit, extra accounts by label.

Used only when asked: no routine, trigger or feed prompt opens email or calendar on its own. The Today brief opens them only if the
owner's own brief words ask for it. Every email or calendar app is described to Bots with "open it only when the user asks".

Dev and tests only (debug builds): `VECTOBOTS_TEST_BASE_GRAPH` and `VECTOBOTS_TEST_BASE_MSLOGIN` point Graph and the Microsoft
sign-in at a fake local server. Release builds ignore them.
