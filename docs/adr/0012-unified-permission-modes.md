# ADR 0012: Unified 3-Mode Permission Architecture

## Context

Previously, VectoBots spread execution permissions across multiple independent mechanisms:

1. An unexposed background toggle (`auto_mode`) stored in `settings` with no dedicated UI mode selector.
2. Hardcoded per-category gates in `review_call` (`plugins_gate`, `custom_change_gate`, `builtin::paid_gate`) evaluated before rule matching.
3. Harness-specific gaps, notably Antigravity (`agy`) running without `--dangerously-skip-permissions` (causing headless auto-denials on `read_file` outside `cwd`), `.gemini/antigravity-cli` blocking `Read` on generated MCP tool schemas/brain artifacts, and Antigravity UI/plan tools (`enter_plan_mode`, `exit_plan_mode`) surfacing approval cards instead of normalizing to `TodoWrite`.

Users experienced repeated approval prompts on routine tasks and had no clear way to choose between strict step-by-step confirmation, everyday autonomy, or full unattended execution.

## Decision

Consolidate VectoBots approvals into one monotonic 3-mode policy (`PermissionMode`):

- **Guarded (`guarded`)**: Asks before risky or external operations (changes, sends, posts, deletes, pushes, deploys, connected-app modifications, browser submits, and payments) unless an explicit owner allow rule matches. Always enforced for isolated `seat` runs.
- **Balanced (`balanced`, production default)**: Handles routine file edits, builds, searches, planning tools, preview deploys, scratch `/tmp` cleanup, and non-destructive connected-app writes automatically. Still pauses for approval on sending as the owner, public posts, production deploys or `main` pushes, permanent deletes outside scratch, paid tools/purchases, financial sites (look-only), laptop control, and unreviewed custom-URL app changes.
- **Full Auto (`full_auto`)**: Displays zero approval cards across all harnesses (`claude`, `codex`, `agy`), built-in tools, connected apps, custom apps, and paid tools (while still enforcing daily spend/media caps). Explicitly configured `"Never allow"` (`block`) rules, per-app access ceilings (`Off`/`Read`/`Draft`), seat isolation, and built-in secret/safety guards (Vault credentials, tokens, OAuth files, internal metadata URLs, `.agents` hooks) remain strictly enforced.

Storage uses the existing `settings` key-value table with zero destructive schema changes:

- Global default: `permission_mode` (`guarded` | `balanced` | `full_auto`), kept synchronized with `auto_mode` (`0` vs `1`) for backward compatibility.
- Per-Bot switch: `permission_mode_<bot_id>`, exposed on Bot payloads as resolved `permissionMode` and optional `permissionOverride`, configurable directly inside the chat prompt box (`#perm-btn`, matching desktop and mobile sheets), inside Bot Details, or globally in Settings -> Rules.

Every harness (`claude`, `codex`, `agy`) bypasses its own interactive CLI prompt (`--dangerously-skip-permissions` / `--dangerously-bypass-approvals-and-sandbox`) and funnels every tool call through VectoBots's single `PreToolUse` (`botctl review`) gate so the three modes behave uniformly regardless of provider or subscription.

## Consequences

- One predictable control surface in Settings -> Rules and per-Bot Details replaces scattered implicit defaults.
- Existing databases and tests remain compatible without schema migrations (`auto_mode` and `AUTO_MODE_DEFAULT=0` continue mapping cleanly to `balanced` / `guarded`).
- Antigravity bots can read their own generated `agy-home/.gemini/antigravity-cli/mcp/` schemas and `brain/` artifacts read-only without exposing OAuth/credential files.
