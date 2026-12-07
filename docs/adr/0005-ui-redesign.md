# 0005: One design system and one frame for the web app

Date: 2026-11-16. Status: accepted. Layout details were refined the same day by rounds 2 and 3 of the design; the spec holds the current values and `0006-rooms.md` records the round 3 decisions.

## Decision

- The web app keeps its concept (Bots, five pages, Settings, a screen per Bot) and gets one frame: a 264 px left column that folds to a 64 px rail, a 56 px top bar on every screen, and one right-hand panel (Details or Screen).
- All colors, radii and type sizes come from tokens in `web/styles.css`. Feature files use the shared components (`.mb-btn`, `.mb-chip`, `.mb-tabs`, `.mb-row`, `.d-card`, and so on) and no one-off values.
- Phones get a bottom bar: Bots, Waiting, Activity, More.
- Inter ships with the app in `web/fonts/` (OFL), so the look is the same on every device and no request leaves the server.
- The full spec is `docs/ui-redesign-spec.md`, with mockups in `docs/ui-redesign/`.

## Why

- Each module had styled itself: about forty grays, pills for every control, floating buttons that overlapped, and a left column that vanished when a Bot's screen opened.
- Restyling the shared classes changes every module at once and keeps the thin-client rule: no framework, no build step.

## Limits

- Dark theme only. Tokens are named so a light theme can be added later.
- The browser's own confirm boxes stay for now.
