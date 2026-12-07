# Free, Pro and the license (how it works)

Spec 2.11, ADR 0010. Code: `server/src/license.rs` (the decision, pure and tested), `features/membership.rs`
(sleeping Bots, the routes, the daily question), `license_cli.rs` (`botd license ...`).

## Who is Pro

In this order: `VECTOBOTS_PLAN` env or `DATA_DIR/plan.json` (`free`, `pro`, `owner`) > the owner's own server
(`owner` in `DATA_DIR/license/install.json`) > a signed pass of plan `final` > a signed pass for this install and
key that has not expired and whose clock is not set back > bonus months from invites > the 14-day trial (30 days
for a friend who came by an invite). Otherwise Free.

- **Trial:** every new install, no key. Day 15 is Free. Nothing is deleted.
- **Owner's server:** a data folder that already held `app.sqlite` the first time this code ran is marked owner
  (Rob's server). It never drops to Free. `botd license show` says `plan: owner`.
- **Free:** one Bot awake (the owner picks; default the main Bot). A message to another Bot is saved and waits;
  it runs when the team wakes. Pro features answer HTTP 402 "X is part of Pro." Reading and exporting always work.
- **Clock guard:** if the clock is more than 48 hours behind the latest time the server saw, the pass and the
  trial count as expired until a fresh pass arrives. A final pass ignores the clock.
- **Daily question:** every 24 hours (1 hour after a failure) `botd` sends `{key, install_id, version}` (and the
  invite code if any) to `VECTOBOTS_CHECKPOINT` (default `https://updates.vectobots.com/v1/pass`) and nothing else.
  Network trouble keeps the current pass until it expires (14 days).

## Files in `DATA_DIR/license/` (all written whole, mode 0600)

`install.json` (install id, first seen, last seen, owner flag, invite state), `key` (the license key, never shown
back except the last four), `pass.json` (the signed pass), `switches.json` (optional, below).

## Switches (all OFF by default; nothing changes for anyone until Rob turns them on)

`DATA_DIR/license/switches.json`:
```json
{ "founding": false, "founding_counter": false, "invites": false }
```
- `founding`: the founding price ($99 a year) is offered in the upgrade sheet. (The installer's "needs a key during
  the founding wave" rule is the installer's, not the app's.)
- `founding_counter`: shows "N of 50 spots left" (the number comes from the license server's answer). Rob turns it
  on after 50 members.
- `invites`: one invite code per owner; a friend who redeems it in the first 3 days gets a 30-day trial; the owner
  gets +1 Pro month (30 days) for each month the license server reports (it reports one when the friend's first
  payment has cleared and 30 days have passed), at most 3 a year. Nothing for free signups. Free months never count
  toward the founding 50 (the license server counts payments, the app never does).
- Checkout links are NOT in this file (a Bot could write it). They are compiled in: build with `VECTOBOTS_CHECKOUT_MONTHLY=<link> VECTOBOTS_CHECKOUT_YEARLY=<link> VECTOBOTS_CHECKOUT_FOUNDING=<link> cargo build --release`. Only `https://` Polar links (polar.sh) without "PLACEHOLDER" count; otherwise the app shows "Checkout opens soon". A `checkout` field in the file is ignored. Env `VECTOBOTS_FOUNDING=on`, `VECTOBOTS_INVITES=on` also work.

## Build and test without Polar

- `botd license keygen` makes the key pair. Build with `VECTOBOTS_LICENSE_PUBKEY=<public hex> cargo build --release`
  (without it no pass can verify; the trial and owner mode still work).
- `botd license sign - <install-id> <key> monthly 14 > DATA_DIR/license/pass.json` makes a pass by hand
  (also `yearly`, `founding`, `final`). Put the same key text in `DATA_DIR/license/key`. No network needed.
- `VECTOBOTS_CHECKPOINT=http://127.0.0.1:PORT/v1/pass` points the daily question at a local fake server.
- `VECTOBOTS_PLAN=free botd` shows Free; `botd license show` prints the state.

## The license server (not built here)

It is one small stateless service (ADR 0010): it holds the private key and the Polar token, checks the key with
Polar, and answers `{"status":"paid","pass":{payload,sig},"founding_left":N,"reward_months":M}` or
`{"status":"unpaid"}`; `POST /v1/release` with `{"status":"released"}` frees an activation slot. It is the only
place that knows who paid.

## Pass format (for whoever builds the license server)

`pass.json` is `{"payload": "<base64url, no padding, of the JSON below>", "sig": "<base64url, no padding>"}`.
- `sig` is the Ed25519 signature over the **payload string itself** (the base64url text, not the decoded JSON).
- Payload JSON: `{"key_hash": <lowercase hex SHA-256 of the key, trimmed>, "install_id": <from the app's question>, "plan": "monthly"|"yearly"|"founding"|"final", "issued_at": <ms since 1970>, "expires_at": <ms; issued_at + 14 days; 0 for final>}`.
- All times are **milliseconds**. The signature must be made with the key whose public half was compiled into the build.
- `botd license sign - <install-id> <key> monthly 14` (private key on stdin) prints a correct example.
- A fresh pass's `issued_at` also resets the app's clock guard, so the license server's clock must be right.
- Reply fields: `status` ("paid" | "unpaid" | "released"), `pass`, `founding_left`, and `reward_months`, a RUNNING TOTAL of invite months this key's owner has earned (the app grants only the increase). The license server cannot yet tell which owner invited whom: the daily question does not carry the owner's own invite code. Sending it needs Rob's OK, so invites stay switched off.

## Owner rule, exactly

A server is the owner's if any of these holds: `owner` in install.json; `VECTOBOTS_PLAN=owner|pro` in the environment; or its oldest Bot was made before 2026-11-23 (checked at every start and every ten minutes, so a restored database or a lost install.json heals). In TEST builds only, a data folder that merely holds a database also counts. In a shipped build deleting `license/install.json` buys nothing. `plan.json` can force `free` only (`pro` and `owner` from a file work in test builds only, since a Bot could write one). A leftover `plan.json` with `free` does not switch off an owner's server (only `VECTOBOTS_PLAN=free` does).

## Known and open (Rob decides)
- DECIDED Nov 22 (coordinator, Rob can overrule): deleting `install.json` no longer grants Pro in shipped builds; `plan.json` pro/owner work in test builds only. `VECTOBOTS_PLAN=pro|owner` in the environment still works (the owner's own belt). Bots are blocked from reading the license key, pass, install file and switches (review.rs SECRET_PATHS).
- Bots are blocked by the command review from touching `license/key`, `pass.json`, `install.json`, `switches.json`. A Bot with a raw shell outside the review is not stopped by the operating system (same Unix user). Checkout links are compiled into the build, not read from a file.
- Server error lines (key note and key errors) are English in the Spanish UI.
- `redeem` accepts any well-formed invite code; invites are off.
