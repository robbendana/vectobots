# HANDOFF: checkpoint (address service + password-reset email)

- **Branch:** `worktree-agent-a2b09ad4dcba23568`. **Head:** the commit that last touched this file (`git log -1 -- checkpoint/HANDOFF.md`). Built on the combined-install base (`f7d3ce3`). Nothing outside `checkpoint/` changed, so rebasing onto `claude/final-monday` is a plain re-apply.
- **Shared files touched:** none (no `app.js`, `main.rs`, `index.html`, `styles.css`, no Cargo workspace change).
- **Pictures at 412x915 and 1280x633:** not applicable. There is no screen in this piece. The app's reset screens and banner are a different piece.
- **New routes (now including `GET /v1/lookup/<install_id>`), who may call, tested:** see the table in `README.md`. The admin route refuses a name's own secret (a Bot's/server's token); `PUT` refuses another name's secret.
- **Database changes:** none (a new, separate Cloudflare KV list; nothing existing is altered).
- **New words through t():** the email text is in `src/i18n.js` (English and Spanish, language chosen by `lang`). Spanish needs a native read.
- **Can be left out cleanly:** yes. The folder is self-contained and not wired into `server/`. Delete it, or simply never deploy it.
- **Money:** nothing bought, no account, no API called. The README lists every step that costs money and says "quote first, Rob says OK on the amount".
- **OPUS-REVIEW file:** none existed next to this handoff when it was written.

## Tests

`cd checkpoint && node --test` (Node 22, no network, no packages): 77 tests, all pass. They cover name format and uniqueness (and collision retry), one name per install, wrong/missing/other secrets, one record only changes, the setup-page lookup (by hash, 404s identical, rate limit, 128-bit minimum, CORS), rate limits (per address, weekly cap, wrong secrets, admin guesses, reset, recovery), stale release (and per-run cap, DNS failure), revoke (and ban), CORS, reset token expiry / replay / wrong install / tampering / wrong purpose, same answer for known and unknown, nothing about the email stored, every log line scanned for secrets, addresses, emails, install ids, tokens.

## Changes after the Opus review (083b8a3)

- Contract: `name` = bare label, `host` = full address; PUT takes the label. Locked by a contract test.
- PUT ignores a body `ip` (connecting address only).
- Reset and recovery routes are 404 unless `RESET_EMAIL_ENABLED=1` (off by default). Still NOT safe to turn on: needs a per-server credential on the app side.
- Released names rest 30 days; revoked names are banned for good. Added per-/24 and daily name caps and a `cap_warning` log line. The invite or proof-of-purchase gate is Rob's decision (README lists options).
- Lookup is cheap (no storage on malformed ids, no KV write per call; memory rate limit is best effort).
- `verifyToken` now refuses when no clock is given.

## What is NOT proven

- **Real Cloudflare DNS.** `src/providers/cloudflare-dns.js` is tested only against a pretend fetch written from the API as I remember it (list by name, create, update, delete). Real field names, the zone token scope, propagation time and API rate limits are unverified. Names seen on the real zone file in Cloudflare must be looked at once by hand.
- **Real email.** `src/providers/http-mail.js` is a generic "POST JSON with a key" sender, not matched to any service. No email has ever been sent. Deliverability (SPF, DKIM, DMARC, spam folder) is untested. The email service's own delivery log is not covered by "we store nothing" and must be named in the privacy text.
- **Real Polar.** `src/providers/polar.js` calls two endpoints and expects an answer shape written from memory. Whether Polar returns the buyer email for a license key this way (or at all) is unknown. This is the biggest open risk for layer 2 for Pro buyers; the Free recovery-email path does not depend on it.
- **Let's Encrypt.** The 50 certificates per 7 days limit is handled only by a weekly cap on new names (40 by default). Nothing was issued. Caddy's per-name certificate flow, a higher limit request and a second issuer are not tested. The cap is approximate (calendar weeks, KV not atomic).
- **Workers runtime.** Tests run on Node 22. Ed25519 in WebCrypto is used the same way in Workers, but it was not run there. `wrangler` was not run (not allowed here), so `wrangler.toml` was never parsed by it and the daily timer and KV binding are untested.
- **KV races.** Two simultaneous requests can both pass a limit or both claim one install id. Acceptable for fair use; a Durable Object would be the strict fix.
- **Timing.** Secret checks compare fixed-length hashes in a no-early-exit loop and the reset answer is sent before the slow work. This is by design, not measured.
- **The app side.** Nothing in `server/` calls this yet. The Rust verifier, the 24-hour banner, session sign-out and the "Add a recovery email" screen are the botd builder's work (`TOKEN-FORMAT.md`). The Rust sketch there was not compiled.
- **Load.** Never tried with more than a few hundred fake names.
- **IPv6.** Written and unit-tested, never tried against a real client.
