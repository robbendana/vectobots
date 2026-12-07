# 0007: Sign-in that lasts, and an installable phone app

## Problem
- Phones forget the browser's Basic auth pop-up whenever the browser closes, so the user signed in again every time.
- Chrome on Android only offered "Add shortcut": there was no manifest or icons, and Basic auth blocked the files the phone needs.
- The live updates line (Server-Sent Events) died silently when the phone slept, with no way back except a reload.

## Decision
- A sign-in page (`/login`) and a long-lived session cookie (`mb_session`: HttpOnly, SameSite=Lax, Secure on HTTPS,
  400 days, renewed on every visit). Sessions are kept in `DATA_DIR/sessions.json` as SHA-256 hashes, so a restart
  keeps everyone signed in. A new password ends every session. "Sign out" lives in Settings > You > This device.
- Basic auth still works for scripts, but no longer triggers the pop-up. A browser that still sends it gets a session
  the first time it opens the app. After "Sign out", a remembered Basic login is ignored (`mb_out` cookie).
- Public without sign-in: `/login`, `/logout`, `/manifest.webmanifest`, `/sw.js`, `/icons/*`, `/fonts/*`.
- The service worker only handles page loads, to show a calm "can't reach your server" page. It caches nothing.
- The server sends a named `ping` event every 15 s. The web app (`web/pwa.js`) reopens the line when it hears nothing
  for 40 s, when the page comes back to the front, and when the network comes back, then reloads its state.
