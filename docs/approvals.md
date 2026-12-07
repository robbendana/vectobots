# Approvals

Bots stop and ask before actions that leave the computer or can't be undone. You get a card with **Approve** and **Deny**. No answer in 30 minutes counts as Deny.

## How it works

- Claude Code runs every tool call through a pre-tool hook: `botctl review`. The server adds it with `--settings` on each run.
- For browser commands, `botctl review` first reads the page: the URL, the text of the button being clicked, and the focused field when pressing Enter.
- The server decides with plain rules (`server/src/review.rs`):
  - **Allowed:** reading, searching, editing files in the workspace, opening pages, typing into fields, normal shell work.
  - **Asks first:** `git push`; `curl`/`wget` that send data; email programs; `ssh`/`scp`; GitHub changes with `gh`; publishing packages; `sudo` and system changes; deleting folders; desktop app actions; MCP tools that aren't reads; and in the browser: clicking a button whose text means send, post, pay, buy, delete, confirm and the like (English and Spanish), pressing Enter outside a search box, running page scripts, uploads.
  - **Blocked:** reading or changing saved logins, the encryption key, the database, the Bots' own Claude settings, and stopping the server.
- Answers need the browser login. A Bot's own token can't answer a card.
- If the check can't run (server unreachable, bad input), the action is blocked.

## Limits

- Rules, not a model: they catch the common ways to act, not every way. A Bot that writes its own script can get around them. A model-based second check is a possible next step.
- All Bots share one Linux user, so this is a guardrail against mistakes, not a security wall.
- Claude Code and Codex have the hook (Codex through its PreToolUse hooks, see docs/providers.md). Pi is hidden while approvals are on (`REVIEW=off` turns approvals off and shows it again).
- For a stronger lock, also put the hook in Claude Code's managed settings on the server, so no project or user setting can switch it off.
