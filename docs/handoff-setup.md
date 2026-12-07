# HANDOFF: Piece B, first-boot installer, cloud-init text, setup page, private mode

Branch: `worktree-agent-a52ee87dd7d11235b` (based on `f7d3ce3`, the combined-install branch). Final base is `origin/claude/final-monday`; every file below is **new**, so the merge cannot conflict.
Docs: `docs/plug-and-play-setup.md` (how it works, contracts, what Rob must do himself).

## Shared files touched

**None.** No edits to `server/src/main.rs`, `web/app.js`, `web/index.html`, `web/styles.css`, `Cargo.toml`. All new:

- `deploy/install.sh`, `deploy/cloud-init.template.yaml`, `deploy/Caddyfile.public`, `deploy/botd.public.service`, `deploy/private-mode.sh`
- `web/setup/index.html`, `web/setup/setup.js`, `web/setup/setup.css` (static, separate from the app; it does not use `web/styles.css`, it copies its tokens so it works hosted on its own)
- `docs/plug-and-play-setup.md`, `docs/handoff-setup.md`
- `tests/plug-and-play/` (`cloud-init.test.js`, `check-shell.sh`, `install-chroot.sh`, `inner-install.sh`, `mock-address.py`, `real-checkpoint-server.mjs`, `shots.js`)

## What the other pieces must do for this to work

1. **App (claim screen, recovery, Settings, License):** read `CLAIM_HASH_FILE` (`/etc/vectobots/claim.hash`, `sha256:<hex>` of the code in capitals with dashes removed), create the file named by **`CLAIMED_MARKER`** (`/var/lib/vectobots/pub/claimed`, not under `STATE_DIR`, so Caddy can read it) when claimed, and start with no web password. Log exactly `claim-login-failed ip=<client ip>` for every failed sign-in (client ip = last `X-Forwarded-For` entry). The unit does not load `auth_password`, any AI key or the address secret. Details in `docs/plug-and-play-setup.md`, "Contracts".
1b. **Setup packs (fail2ban, port 22):** the installer owns `/etc/ssh/sshd_config.d/00-vectobots.conf`, `/etc/fail2ban/jail.d/vectobots-front-door.local` and `/etc/fail2ban/filter.d/vectobots-claim-login.conf`. Packs must merge around them: use other file names, and do not open port 22 when `/etc/vectobots/caddy.env` exists.
2. **Address service:** nothing new to build. The installer, Caddy and the setup page now follow the real contract: `POST /v1/name` gives `{name: bare label, host: full address, secret}`; `PUT /v1/name/<label>` (Bearer secret, empty body, address taken from the connection); `GET /v1/lookup/<install_id>` gives `{name, host}`. The setup page uses `host`. A page opened from `file://` cannot read the lookup (the service answers CORS only to its setup origin), so it falls back to the typed address.
3. **Release pipeline:** publish the files listed in the docs, sign `SHA256SUMS` with the ed25519 key, put the public key in `deploy/install.sh` (`PUBKEY_PEM`) and the installer's sha256 in `web/setup/setup.js` (`CONFIG.installSha256`). Caddy must be in the release (`caddy-linux-<arch>`).
4. **Packrun:** installed from `packrun-linux-<arch>` if the release has it, skipped (and logged) if not.

## Rules checked (REVIEW-REQUEST-RULES, BUTTON-STYLE)

- Buttons: 2rem tall (2.25rem on a phone, 760 and under), 6px corner, inside line, primary is the Bone ink button, no growth on hover, unseen `::after` strip makes the phone tap area 44px. Test `shots.js` fails if any `.btn` has a corner over 8px. The only round things are status dots and the thin progress bar.
- All words are in the `strings` object (`en`, `es`) and a test checks Spanish has every key and the same `{variables}`. No banned product word (also checked by the test).
- New routes: none. The installer calls out (address service) and serves one public read-only file, `/setup-status`, which can only hold a fixed stage word. Nothing in the app was added, so there is no Bot-token test to write; the claim screen and its route belong to the app piece.
- Money: nothing bought or created. Costs are placeholders in the docs.
- Database: nothing.
- Leave-out switch: private mode is a separate script; the setup page is a separate folder. Remove any one without touching the rest.
- Opus review (`OPUS-REVIEW-083b8a3.md`), my points: (3) address contract, (4) secret not readable by the app or Bots, (8) claimed marker where Caddy can read it, Caddy `admin off`, fail2ban fed by botd's line, installer file names told to the lead. All fixed in this branch; the one deliberate residue is `/var/lib/cloud/instances/*/obj.pkl` (root-only, not scrubbed).

## Results (this machine, Nov 22 2026)

| Command | Result |
|---|---|
| `node tests/plug-and-play/cloud-init.test.js` | 16 passed, 0 failed |
| `bash tests/plug-and-play/check-shell.sh` | 5 scripts: `bash -n` and shellcheck 0.11.0 clean |
| `bash tests/plug-and-play/install-chroot.sh` (Ubuntu 24.04 chroot, against the REAL address-service handler) | 119 passed, 0 failed |
| `CHECKPOINT=mock bash tests/plug-and-play/install-chroot.sh` (same, against the stand-in) | 119 passed, 0 failed |
| `node tests/plug-and-play/shots.js <folder>` | 11 behaviour checks ok (incl. claim code not in storage, `host` used from the lookup); layout check clean (390 and 412 phone, 1280 laptop, EN and ES; also 125% text for EN) |

Pictures: in the build session's scratchpad folder `shots-b/` (not committed): `<lang>-<phone|phone412|phone412-larger|laptop|laptop-larger>-<screen>.png`, light theme. 390x844 and 1280x633 were asked for in the brief; 412x915 added for the review rules. I looked at the phone and laptop sets and fixed a wrapped claim code, an indented Back button and two primary buttons on one screen. The author must not review their own pictures: please send them to the reviewer.

## NOT proven (needs a real server)

- Real systemd: `systemd-creds encrypt` and `LoadCredentialEncrypted` (a shim wrote a marked file in tests), unit ordering, restart behaviour.
- Real firewall: the `ufw` rules (a shim recorded the commands), including that 22 stays closed and that blocking `169.254.169.254` does not break the next cloud-init boot on some providers.
- Real certificates, both authorities. Whether `issuer zerossl` needs a contact email is not verified. **No real Caddy was run**: `deploy/Caddyfile.public` has never been through `caddy validate`; the test used a stand-in. Run `caddy validate` on it first on the Hetzner test server.
- `fail2ban` reading botd's journal in a real run (the filter regex was checked with `fail2ban-regex` on sample lines only; botd's `claim-login-failed` line is the app piece's to write).
- The check-in timer and its `LoadCredentialEncrypted` for a root oneshot unit under real systemd (the script itself was run by hand in the chroot against the real handler).
- `CLAIMED_MARKER` readable by the real Caddy user (tested with `runuser` in the chroot; the real unit sandbox is untested) and Caddy's `file` matcher and `admin off` (no real Caddy was run).
- A repeated first-boot with the same `install_id` gets 409 and no secret: the installer stops with `failed_name`; a new setup text is the fix.
- The "is the address ready" check is shimmed in tests (no real https in a chroot).
- Private mode: Tailscale's `--auth-key=file:` option, MagicDNS and HTTPS certificates (the owner must turn these on in the Tailscale admin console), `tailscale serve`. Shims only.
- The setup page was not tried in Firefox or Safari, nor against a real address service; the status polling was tested only against mocked responses in Chromium.
- Provider guides (Hetzner, DigitalOcean, Vultr) are written without a real signup; they are short steps with a "report a problem" note and a date placeholder that a person must set.
- Nobody has timed it. The page says "about 15 minutes once your server account is approved" and "an estimate, not a promise".
- Public-IP detection uses the server's own route; if a provider hides the public address behind NAT the checkpoint must check it (plan: it only points a name at the address that asked).
- Known gap: the installer does not install screens and browsers (`deploy/install-computer.sh` stays a separate step), so Bot computers are not ready after first boot.
