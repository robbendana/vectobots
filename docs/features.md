# Feature modules (MegaBots Phase A)

Modules plug into the core through fixed extension points, so each one lives in its own files.

| Layer | Where | How it plugs in |
|---|---|---|
| Server | `server/src/features/<name>.rs` | `impl Feature for F` (routes, public routes, migrate, prompt, hooks). Listed in `features/mod.rs`. |
| botctl | `server/src/cli/<name>.rs` | `HELP` + `run(bot, args, api)`. Listed in `cli/mod.rs`. |
| Web | `web/features/<name>.js` / `.css` | The `MB` registry at the end of `web/app.js`: `MB.view`, `MB.settingsTab`, `MB.card`, `MB.messageExtra`, `MB.detailsSection`, `MB.on`, `MB.composerAttach`, `MB.command`, `MB.botBadge`, `MB.botRank`. Files are embedded in `main.rs` (`WEB_FILES`). |

Visual work for approval (dashboards, pages, plans, logos, documents) is the Review page: see `docs/artifacts.md`.

Shared helpers: `features::activity::log` (timeline line), `features::grants` (short-lived permissions),
`features::settings::{get, set}` (key/value settings), `features::user_only` (user-only endpoints),
`features::from_bot` (the Bot in a `botctl` request), `App::post_card` / `add_waiter` / `take_waiter` (cards that wait).

Core hooks: a card posted or answered, a task started or finished (with a `RunSummary`), usage reported,
a Bot created, and `hold_replies` for routine runs (quiet hours). Routine runs that reply exactly
`NOTHING` stay silent.

Dev and tests: `scripts/dev-server.sh` runs botd with a throwaway data folder and `scripts/fake-claude`
(a stand-in for Claude Code: `!sh <cmd>`, `!tool <Tool> <json>`, `!nothing`, `!fail`, else echo).
