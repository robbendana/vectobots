# HANDOFF: plug-and-play setup + setup packs (spec 2.11)

Branch `claude/project-thread-xl3yqy`, built on `claude/final-monday` 70d58d1. Install nothing on Rob's server: this is code, tests and plain steps only.

## What is in it
| Piece | Where | Detail doc |
|---|---|---|
| `packrun` root helper + 5 packs (Server basics, Memory, Knowledge work, Desktop, Server care) | `packrun/`, `deploy/packs/`, `deploy/install-packrun.sh`, `server/src/packs.rs` | docs/handoff-packs.md, docs/packs.md |
| First-boot installer, public front door, cloud-init, setup page, Private mode | `deploy/install.sh`, `Caddyfile.public`, `botd.public.service`, `cloud-init.template.yaml`, `private-mode.sh`, `web/setup/` | docs/handoff-setup.md, docs/plug-and-play-setup.md |
| Claim screen, password, recovery code, reset-link | `server/src/claim.rs`, `web/claim.html`, edits in main.rs, session.rs, settings.rs, passwords.rs, login.html | docs/handoff-claim.md, docs/lost-password.md |
| Address service + reset email (Cloudflare Worker, not deployed) | `checkpoint/` | checkpoint/HANDOFF.md, TOKEN-FORMAT.md |

## Shared files touched
Cargo.toml (member), Cargo.lock (adds packrun only), server/Cargo.toml (1 line), server/src/main.rs, session.rs, features/settings.rs, features/passwords.rs, web/login.html. Everything else is new files.

## Safety for Rob's live server
The claim feature is OFF when the systemd `auth_password` credential is set (Rob's live server) and when no claim files exist. A test covers it. `CLAIM=off` turns it off.

## Packs stay OFF on public servers (Monday)
`deploy/install.sh` puts the `packrun` program on disk but never runs `install-packrun.sh`, so no sudoers file exists and no pack can run on a public server. Packs only come on with an explicit flag on a server with no Bots.

## Install check on Rob's server
After the install on Rob's server, the sign-in page looks and works as before and /claim is closed.

## Fable's calls (applied in one commit after 206dd5e)
Desktop pack disk text "About 6 GB with the Bots' tools (1.5 GB for the desktop alone)."; no license-key line anywhere (setup page, setup text, installer; one place for a key: the Plan page in the app); claim code 16 characters (four groups of four), recovery code 24 (six groups of four), about 80 and 120 bits; sign-in banner for 7 days then never, with the exact wording "The password for this server was reset on <date>." How it was reset shows only after sign-in. Spanish date: 22 nov 2026.; the sign-in page of a credential-password server has no recovery link and no claim script (cut out by botd, proven by a Rust test and by `scripts/e2e-credential.sh`); "the server's console" became "the screen where you installed it"; ADR 0011 for the JavaScript address service; IPv4-only names noted as intentional, `-4` locked in by a chroot test.

## Review
Opus 5.5 extra-high, three passes: /mnt/project-files/plug-and-play/OPUS-REVIEW-083b8a3.md (8 must-changes, all fixed), OPUS-REVIEW-900027e.md (1 new must: IPv6-only names, fixed with curl -4), OPUS-REVIEW-6c3506b.md = **ACCEPT**. Code head 6c3506b; later commits are docs only.

## Tests (after Fable's calls; the Fable-calls commit)
`cargo test -p botd claim` 32 passed (two new: login page link only in claim mode, credential server refuses every claim route), `cargo test -p packrun` 86 passed (38+8+29+10+1), checkpoint `node --test` 77/77, cloud-init 16/16, shellcheck clean on 5 scripts, installer in an Ubuntu 24.04 chroot against the real checkpoint handler 119/119 (now checks no license key is written and `-4` on every address-service call), scripts/e2e-claim.sh 16/16 (banner wording checked in a real browser) plus credential-mode PASS (23 requests byte-identical, plus the sign-in page has no recovery link and POST /claim/forgot, /claim/reset, /claim refuse with 404). Earlier full run on 6c3506b: cargo test all green (botd 692, packrun 86, botctl 51, laptop-helper 17); that full suite was not re-run after this commit, only the listed ones.

## Carried should-changes (Opus: none blocks Monday)
fail2ban match `_COMM=botd`; /login lockout overflow bucket and "busy" counted as wrong password; install-packrun.sh parent-folder check (packs ship OFF: no sudoers file is written unless an explicit flag is passed, so do not run it on a server that has Bots); python3-systemd on 22.04; dead /setup-status route in botd; claim code never retired; install-packrun.sh not in shellcheck.

## NOT proven (needs a real VM or Rob's accounts)
Real systemd, real firewall and the 5-minute revert timer, real Caddy and certificates, Ubuntu 22.04, Hetzner/other provider guides, real Cloudflare DNS/email/Polar, signing key (placeholder in installer refuses to install until set), the 15-minute claim, the full existing browser suite (60 min) not re-run (tests/tap-targets.js came in from final-monday untouched), Not built: botd runner/Settings > Packs page (no UI for packs yet), email reset layer in botd (token format ready in checkpoint/TOKEN-FORMAT.md), cleanup "remove one package".

## Not included (needs Rob)
The address service in `checkpoint/` needs Rob's Cloudflare account, and nobody puts it online without his OK (docs/adr/0011-checkpoint-in-javascript.md). Also needs Rob: second domain, email service, Hetzner test server, Let's Encrypt limit request, signing key.

## Rob must do himself (nothing is bought; each needs his OK on the exact amount)
Second domain, email service, Cloudflare account, a Hetzner test server, Let's Encrypt limit request, signing key. Steps in docs/plug-and-play-setup.md and checkpoint/README.md.

## Pictures
/mnt/project-files/plug-and-play/shots/ (setup-page: 412 and 1280, normal and larger; claim: claim, recovery, lost code, locked, login banner, reset link, 412x915 and 1280x633). Not shown to the author's own eye beyond builders' fixes.

## Opus check of the Fable-call commit (c08cf9e)
Accepted with one must-change: the credential server's sign-in page was not byte-identical (3 CSS lines, 3 blank lines). Fixed in the next commit: markers cut whole lines, and a Rust test compares the claim-off page with the page from 70d58d1 (server/tests-data/login-before-claim.html). Report: /mnt/project-files/plug-and-play/OPUS-REVIEW-c08cf9e.md. Open question for Fable: the public reset notice shows when and how for 7 days.
