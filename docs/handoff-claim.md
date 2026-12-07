# HANDOFF: first-run claim, password setup and recovery (Piece C)

Branch: `worktree-agent-ac69e20e2f2b930ab` (not pushed). Built on `claude/final-monday` (merged in, clean).
Head: see `git log -1` on the branch (the commit that adds this file).

## What it is

`server/src/claim.rs` (module) with state machine Unclaimed -> (Recovery) -> Claimed, stored in `DATA_DIR/claim.json`
(0600, atomic). A deny-by-default gate is the outermost layer: while the server is not set up, only the claim page,
its assets, `POST /claim`, health and `GET /setup-status` answer. Everything else is 503 "Not set up yet". A Bot token
does NOT bypass it. Login is a PBKDF2-HMAC-SHA256 verifier in `DATA_DIR/auth.json` (0600) via one `auth_ok(input)`.
Codes: a claim code is 16 characters in four groups of four and a recovery code is 24 characters in six groups of four, from 31 symbols with no look-alikes: about 80 bits and 120 bits (the sign-in lockout, not length alone, stops guessing).
Recovery: shown once (Download, Print, "I saved it"). Forgot password: recovery code + new
password -> every session signed out, new recovery code, and for 7 days (then never) the sign-in page says "The password for this server was reset on <date>." How it was reset shows only after sign-in. Spanish date: 22 nov 2026..
`botd reset-link` is the console route (one time, 30 minutes, hash stored). Docs for the owner: `docs/lost-password.md`.

## Switch

`CLAIM=off` turns it all off. Default: on only when there is no credential password AND (a claim hash file,
`claim.json` or `auth.json` exists). `CLAIM=on` forces it on. A systemd credential password always wins and the
claim module stays off (a test proves Rob's live server is unchanged).

## Shared files touched (small edits, review these)

- `server/src/main.rs`: `mod claim;`, `claim::cli()` first line of main, `claim::init`, route merges, `claim::gate`
  as outermost layer, `into_make_service_with_connect_info`, `auth()` uses `claim::*`, public-listen refusal skips when claim is wanted.
- `server/src/session.rs`: login uses `claim::password_set / auth_ok_async / session_secret`; new `end_all()`.
- `server/src/features/settings.rs`: `list` adds `recovery_check_due` and `password_reset_at` for the User only.
- `server/src/features/passwords.rs` (Vault): `ready/unlock/status` use claim functions (vault unlock still needs the same password).
- `web/login.html`: reset banner, "Forgot password? Use my recovery code" link. Both are between `claim` markers that botd cuts out of the page when claim mode is off, so a credential-password server's sign-in page has no recovery link at all (a test and `scripts/e2e-credential.sh` check it).
- New: `web/claim.html`, `docs/lost-password.md`, `scripts/e2e-claim.sh`, `tests/e2e/claim-scenario.js`, `server/src/claim_tests.rs`.
- No new crates (PBKDF2 from existing `hmac` + `sha2`).

## Routes and who may call them

Public (behind the gate): GET `/claim`, `/forgot`, `/reset` (pages); GET `/claim/status`, `/claim/notice`, `/setup-status`;
POST `/claim`, `/claim/forgot`, `/claim/reset` (all need a code/link, rate limited). Signed-in session only: POST `/claim/new-code`, `/claim/saved`.
User only (Bot token gets 403): POST `/api/account/recovery-checked`, `/api/account/recovery-code`.
`/setup-status` returns only `{"stage":"..."}` (from `/var/lib/vectobots/install-stage`, else "unknown").

## Proven (commands run)

- `cargo test --offline -p botd`: botctl 51 passed, botd 686 passed (28 are new claim tests), 0 failed, 4 ignored.
- `scripts/e2e-claim.sh`: 15 steps PASS, 0 FAIL (real browser: claim, weak password, recovery code, sign out, login, forgot, reset, console link, Bot-token refusals, sideways scroll and button-corner checks).
- Pictures (412x915 and 1280x633, light, Normal and Larger text): `/tmp/claude-0/-home-user/62ffb9a9-ebe4-5380-95ae-1474533a6be7/scratchpad/shots-c/`. Viewed several, fixed the recovery grid wrap.

## NOT proven / honest limits

- The existing browser suite `scripts/e2e.sh` was NOT re-run on this branch (the Rust suite was).
- Release-build timing of 600,000 PBKDF2 rounds is not measured. Tests and e2e use debug (20,000 rounds).
- Lockout is in memory: a restart clears it. A flood can lock the global bucket (denial of service for claim/forgot; the console link still works, and restart clears it).
- `botd reset-link` refuses inside a Bot environment or without a terminal, but that is only mistake protection:
  a Bot with a full shell as the same OS user could run it. Real defence is to run botd as its own user.
- The weak-password answer reveals that the code was right (inherent). No Unicode normalization of passwords.
- The pre-existing login page uses fixed pixel sizes, so "Larger text" does not scale it (not this piece).
- No translation mechanism exists in the repo: `claim.html` has its own small English/Spanish dictionary.
- Layer 2 (email reset) is NOT built, as instructed. Provider wording in `docs/lost-password.md` is placeholders.
- Not seen with my own eyes: every picture (I viewed claim, recovery, lost, locked, login-banner; the rest passed the automatic overlap checks).

## For the installer builder

- Write the claim hash as sha256 hex of the code uppercased with spaces and dashes removed, to `/etc/vectobots/claim.hash` (or `CLAIM_HASH_FILE`).
  Use a long random code (20+ characters from 23456789ABCDEFGHJKMNPQRSTUVWXYZ).
- Write the stage word to `/var/lib/vectobots/install-stage` (or `INSTALL_STAGE_FILE`).
- The Caddy example routes `/screen/<port>/` straight to local voxl, bypassing botd. Do not expose that on an unclaimed server.
- No `OPUS-REVIEW` file is present for this piece.

## Round 2: answers to the Opus review (OPUS-REVIEW-083b8a3.md)

- Must-change 6 (login guessing): FIXED, claim mode only. Basic auth is off; `/login` charges a per-address try before the password is read
  (4 free, then 30 s doubling to 1 h) and answers 429 when locked; every failed web sign-in or Basic attempt logs one line
  `claim-login-failed ip=<client-ip>` to stderr (fail2ban filter in `docs/lost-password.md`). The client address is the connection's own;
  `X-Forwarded-For` is believed only when the connection comes from this machine (our Caddy), and we take the LAST entry (the one the proxy
  added), not the first: with Caddy's default (it replaces what a client sends) both are the same, and the last cannot be spoofed if a proxy ever appends.
  The installer's fail2ban filter must match that line (install.sh is not my file).
- Must-change 7 (reset-link as root): FIXED. `fchown` on the open temp file before the rename; the rename never follows a planted link. Test with a planted symlink (and, when run as root, an owner check).
- Should-change 2 (global lockout): FIXED. The per-address bucket is the guard; the server-wide bucket is only a ceiling (1000 tries, then 30 s up to 5 min) and the sign-in and console link are not counted in it.
- Should-change 8 (license key): DONE by removal. The license key line is gone from the setup page, the setup text and the installer. The one place for a key is the Plan page in the app (planned; no key entry exists yet).
- Credential-path proof: `scripts/e2e-credential.sh` starts the real botd with a credential password and no claim files, drives the real
  `auth()`, `/login` and Basic over a socket (23 answers), and diffs them with `tests/e2e/credential-mode.expected`, which was recorded from a
  build of commit 70d58d1 (before the claim module). `scripts/e2e-claim.sh` runs it at the end (skip with `E2E_SKIP_CREDENTIAL=1`).
- Not touched here (other pieces): items 1-5 and 8 of must-change, should-change 1, 3-7, 9, 10, 12-14. Should-change 11 (retire the claim code): NOT done. Refusing a claim when `claim.json` says claimed would leave a server with a lost `auth.json` with no way back (`botd reset-link` needs a valid `auth.json`); that needs a console "unclaim" design first.
