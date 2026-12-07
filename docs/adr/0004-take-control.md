# 0004: Taking control of a Bot's screen is a server-side lease

Date: 2026-11-16. Status: accepted.

## Decision

- "Take control" is state on the server, not just a see-through shield in the page. `botd` remembers who drives each screen.
- While the user has control, the Bot's screen commands are held 30 seconds in the approval hook (`botctl review`), then turned away so the Bot keeps doing work that doesn't need the screen. `botctl wait-screen` waits until control comes back. After control comes back, the Bot's next screen command is refused once, telling it to take a fresh snapshot.
- Control is a lease the open page renews every 20 seconds. It ends on Give back, on closing the screen or tab, or 5 minutes after the page stops checking in.
- Giving control back answers a waiting handoff card with "Done".
- The viewer has three sizes: beside the chat, big (covers the app), and browser full screen. Phones always get big. Take control and Give back sit in one pill under the screen.

## Why

- Before, "Take over" only removed a shield in the browser. The Bot kept clicking and typing on the same screen while the user worked on it.
- After the user acts, the Bot's remembered element refs are stale; a forced fresh look prevents wrong clicks.
- A lease means a closed tab never leaves a Bot paused forever.

## Limits

- Pausing uses the approval hook, so it covers harnesses with a pre-tool hook (Claude Code today).
- A Bot that drives the screen through its own script can get around the pause, like any rule in `review.rs`.
