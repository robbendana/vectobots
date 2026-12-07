# 0010: How VectoBots is sold, and the license check

Date: 2026-11-18. Status: accepted. Prices confirmed by Rob Nov 18 (Pro $12 a month, $129 a year, founding
50 at $99 a year). **Built Nov 22-23 in `server/src/license.rs` and `features/membership.rs` (see docs/license.md).**
Changes from the first draft: every install also gets a 14-day Pro trial with no key (day 15 is Free); a data
folder that already existed when this code first ran is the owner's own server and stays Pro for ever; the
yearly invite-reward cap and the founding switch are in the code but off.

## Decision

- VectoBots is sold as a **membership** (monthly or yearly), with a **free version** that keeps
  one Bot awake. A payment company that is the merchant of record takes the money and issues
  the license keys. Today that is Polar.
- There is **no central account, no user database of ours, no Supabase, no sign-in with a
  third party, and no billing code inside the app**. The owner signs in to their own server with
  their own password (ADR 0007). The license key identifies the purchase, not the person.
- The rule behind every choice: **work is only owed while money comes in.** There is no "for
  life" promise. Only the newest version is supported.
- **Nobody is ever locked out of their data.** The worst state is the free version.

## The license check (contract for builders)

New module `server/src/license.rs`. Two states only: `Member` and `Free`.

1. **Pass.** A small signed file in `DATA_DIR/license/`. Fields: a hash of the key, the install
   id, the plan, `issued_at`, `expires_at`. Signed with Ed25519. The public key is compiled into
   `botd`. The private key lives only in the checkpoint. A pass that fails the signature check
   counts as no pass.
2. **Daily question.** Once a day `botd` sends `{key, install_id, version}` to
   `https://updates.vectobots.com/v1/pass`. It sends nothing else, ever. No usage data.
   - Paid: the checkpoint returns a fresh pass that is good for 14 days.
   - Not paid: it returns `unpaid` and no pass.
   - Network error: keep the current pass until it expires. A server that is offline for a few
     days stays a member.
3. **Dropping to free.** When the pass has expired and no new one arrived, the app sets itself
   to `Free`. No restart, no data change.
4. **Clock guard.** `botd` stores the latest time it has seen. If the clock is more than 48 hours
   behind that mark, the pass counts as expired until a fresh one arrives.
5. **One key, one live server plus one spare.** The checkpoint enforces this with the payment
   company's activation limit. Settings has "Move to a new server", which frees the old slot.
6. **The app never talks to the payment company.** Only the checkpoint does. Changing the
   payment company later must not need any change on a buyer's server.
7. **Final key.** A pass with plan `final` has no expiry and unlocks everything. It exists so the
   owner can keep the written promise: if VectoBots ever shuts down, one final key is published.
8. **No heavier locks.** No obfuscation, no hardware fingerprint, no remote off switch. A skilled
   person can alter a program that runs on their own server. That is accepted. They get no
   updates, no fixes and no help.

The checkpoint is one small stateless service. It holds the signing key and the payment
company token as secrets. It keeps no list of customers: the payment company is the only
record of who has paid.

## Free and member modes

- **Free:** exactly one Bot is awake. The owner chooses which one. Every other Bot is **asleep**:
  no runs, no scheduled work, no proactive messages, no Huddles. Asleep Bots stay visible,
  greyed, with one button: "Wake the team".
- **Nothing is deleted when a membership ends.** Bots, their memory, the Library, Boards and all
  files stay in place. Reading and exporting always work in both states.
- **Rejoining** wakes every Bot exactly as it was.
- Which feature needs a membership comes from **one capability table** in the server: feature,
  needs member (yes or no), and the least cores, memory and disk. The same table drives the
  "Members only" chip and the "Needs a bigger server" chip, and the website reads it too, so the
  app and the website cannot disagree.
- No countdowns and no warnings about deletion. One honest line is enough.

## Updates

- Every server, free or member, gets the monthly update by itself, so only one version is ever in use. Member features stay asleep on a free server. `botd` asks the checkpoint for the newest signed
  release, checks the signature, swaps the program and keeps the previous one for a one-tap undo.
- Buyers always receive a finished program. They never build from source.

## Build order (after the MVP)

1. One-line installer for a fresh Ubuntu server. It measures cores, memory and disk.
2. The license check above, with tests: good pass, expired pass, forged pass, clock set back,
   offline for several days, a second and a third server on one key.
3. Free and member modes, with tests: ending a membership keeps all data, rejoining restores it.
4. Updates that install themselves, with undo.
5. Help and documentation pages, on the website and in the app, readable by the buyer's Bots.
   No feature ships without its page.
6. Support Bot on the seller's own VectoBots: "Report a problem" makes a ticket, a Bot sorts it
   and drafts the reply, a person approves every send. Money, refunds, privacy and upset
   people go straight to the person.
7. Health page (storage, memory, processor, biggest files) and the server-size chips.
8. Payment company setup: a monthly product, a yearly product, the founding price.
9. Website: landing page, terms, privacy, the final-key promise.

During the founding wave the installer needs a key. The free version opens to everyone after
the founding 50, by letting the installer run without one.

## Why

- Rob has a day job. He cannot sell something that is paid once and then needs work for years.
  A membership ties the income to the work.
- A free version costs the seller nothing here, because each user rents their own server and
  pays for their own AI.
- The reason to stay a member is the buyer's own team and what it has learned, not fear of
  losing data.
- Heavy copy protection costs build time, annoys honest buyers, and is still broken by the few
  who would never have paid.

## Not building

Central accounts. A user database. Supabase. Billing inside the app. Usage tracking. Heavy copy
protection. Anything that locks a person out of their own data.

The plain-words version for Rob, with prices, server sizes and the landing page, is in the
project files: `plans/2026-11-18-business-model.md`.
