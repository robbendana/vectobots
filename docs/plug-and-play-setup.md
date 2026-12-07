# Plug-and-play setup (first-boot installer, setup page, private mode)

For developers and for Rob. Plain on purpose. Plan: `plans/2026-11-19-plug-and-play-setup.md` (approved Nov 19, sections 3 to 6 and 12).
The older, terminal-only way is still `docs/personalbots-setup.md` (it is the "advanced steps").

**Nothing here has been run on a real server.** It was tested in a Ubuntu 24.04 chroot with the real scripts and mocks (see "What was tested" below). Nothing was bought, no account was made, no DNS was changed.

## How it fits together

1. The buyer opens the **setup page** (`web/setup/`, static, no server). They pick a size and a company, the page makes a **claim code** in the browser and a **setup text** (cloud-init, `deploy/cloud-init.template.yaml`). The AI key is never part of it.
2. They create a server at their company and paste the text once.
3. On first boot, cloud-init writes `/etc/vectobots/install.env` and runs **`deploy/install.sh`**, fetched from the release, after checking the sha256 pinned in the text.
4. `install.sh` locks the server down, downloads the finished program, **verifies a signed list**, installs, asks the **address service** for a name, starts the app (claim screen), then starts **Caddy** (`deploy/Caddyfile.public`) so the padlock is only requested after the claim screen is up.
5. The setup page watches `https://<name>/setup-status` (a stage word, nothing else) and says "ready".
6. The owner opens the address, enters the claim code, picks a password, adds the AI key in Settings.

`deploy/private-mode.sh` (Settings, tucked) moves the front door to Tailscale and back.

## Files

| File | What it is |
|---|---|
| `deploy/install.sh` | Fixed first-boot installer (root, Ubuntu 22.04 and 24.04). Idempotent. |
| `deploy/cloud-init.template.yaml` | The text the setup page fills. Must match the copy inside `web/setup/setup.js` (a test checks). |
| `deploy/Caddyfile.public` | Public front door: automatic HTTPS, two certificate authorities, security headers, `/setup-status`, 80 to 443, Caddy's admin interface off (`admin off`). |
| `deploy/botd.public.service` | systemd unit for the public setup (no web password, no AI key, and NOT the address secret). |
| `deploy/private-mode.sh` | `on` (Tailscale key on stdin) / `off` / `status`. |
| `web/setup/` | The setup page (`index.html`, `setup.js`, `setup.css`). English and Spanish. Works from `file://`. |
| `tests/plug-and-play/` | All tests (below). |

## The release (what the installer downloads)

A folder at `<release-url>` holding: `install.sh`, `SHA256SUMS`, `SHA256SUMS.sig`, and for `<arch>` = `x86_64` or `aarch64`: `botd-linux-<arch>`, `botctl-linux-<arch>`, `caddy-linux-<arch>`, optional `packrun-linux-<arch>`, plus `starter-bots.json`, `Caddyfile.public`, `botd.public.service`, `VERSION`.
Caddy is shipped in our release (taken from Caddy's own release page by the release pipeline), so every program the installer puts on a server is under our signature.

Signature: ed25519 over the `SHA256SUMS` file, raw 64 byte signature, checked with `openssl pkeyutl -verify -rawin` (OpenSSL 3, already on Ubuntu 22.04 and 24.04; nothing to install).

```sh
# once, on a trusted offline machine (the private half never goes in the repo):
openssl genpkey -algorithm ed25519 -out release-signing.key
openssl pkey -in release-signing.key -pubout            # paste the PUBLIC half into PUBKEY_PEM in deploy/install.sh
# every release:
sha256sum botd-linux-* botctl-linux-* caddy-linux-* packrun-linux-* starter-bots.json Caddyfile.public botd.public.service VERSION > SHA256SUMS
openssl pkeyutl -sign -inkey release-signing.key -rawin -in SHA256SUMS -out SHA256SUMS.sig
sha256sum install.sh        # this value goes in CONFIG.installSha256 of web/setup/setup.js
```

While `PUBKEY_PEM` is the placeholder the installer refuses to install anything. There is no switch to skip verification. Tests use a copy of the script with a test key.

## Contracts with the other pieces

**Address service** (the checkpoint, `checkpoint/src/app.js`). This is its real shape; the installer, Caddy and the setup page all follow it, and the main test runs the real handler (see "What was tested"):
- `POST <checkpoint-url>/v1/name` with `{install_id, ip_hint}`, reply 201 `{name, host, secret}`. `name` is the **bare short label** (`x7k2q`), `host` is the **full address** (`x7k2q.<customer-domain>`), `secret` is shown once. A repeat for the same `install_id` is 409 and never repeats the secret.
- The installer keeps the label in `/var/lib/vectobots/name`, the full address in `/var/lib/vectobots/host`. Caddy (`VECTOBOTS_NAME`), `PUBLIC_URL` and the status check all use the **host**; the PUT path uses the **label**. Both are checked against strict patterns before use.
- `PUT <checkpoint-url>/v1/name/<label>`, header `Authorization: Bearer <secret>`, empty body `{}`. The service points the name at the address the request comes from, so the installer sends no IP. It is called once by the installer after the app answers locally, then every 6 hours by the check-in timer (below).
- If the service cannot be reached or answers badly the installer stops with a plain sentence. It never guesses a name.
- `GET <checkpoint-url>/v1/lookup/<install_id>` returns `{name, host}` (404 until assigned). The setup page makes `install_id` itself, puts it in the setup text, and then looks the address up; it uses `host`. The service answers CORS only to its configured setup origin, so from a page opened as a plain file (`file://`) the lookup is blocked by the browser and the page falls back to asking the owner to type the address shown on the server console.
- If a first-boot run is repeated with the same `install_id` after the first name was made, the service answers 409 and the installer cannot get the secret again. It stops with a plain sentence (`failed_name`); the fix is a new setup text (a new `install_id`).

**The address secret and who can read it.** Bots run as the same user as the app, so anything the app can read, a Bot can read. The secret is therefore **not** given to the app: it lives only in `/etc/credstore.encrypted/vectobots-name-secret.cred` (root, 0600, in a 0700 folder) and is loaded only by the root unit `vectobots-checkin.service` (`LoadCredentialEncrypted=name_secret:...`), run every 6 hours (3 minutes after boot, then each 6 hours) by `vectobots-checkin.timer` through `/usr/local/lib/vectobots/checkin.sh`. The script writes the Bearer header into the unit's private runtime folder, never onto a command line. `install_id` is root-only 0600 too.

**The app** (another builder owns the claim screen, recovery and Settings, License). The installer hands over, through the unit's environment:
- `CLAIM_HASH_FILE=/etc/vectobots/claim.hash`, root-owned, group `superbot`, mode 0640. One line: `sha256:<hex>` of the claim code with dashes and spaces removed, in capitals. The code is 16 characters in four groups of four (`XXXX-XXXX-XXXX-XXXX`) from `23456789ABCDEFGHJKMNPQRSTUVWXYZ` (about 80 bits). The recovery code the app makes is 24 characters in six groups of four (about 120 bits).
- `STATE_DIR=/var/lib/vectobots/state` (owned by `superbot`).
- `CLAIMED_MARKER=/var/lib/vectobots/pub/claimed`. When the claim succeeds the app creates this file. Its folder `/var/lib/vectobots/pub` is 0755 and owned by `superbot`, so the Caddy user can read the marker; Caddy uses it to stop showing the claim-only routes (`@screen` uses `file { root /var/lib/vectobots/pub; try_files claimed }`). After the marker exists the installer never touches `claim.hash` again.
- `INBOX_DIR=/var/lib/vectobots/inbox` (owned by `superbot`). It is empty at install. There is no license key in the setup text and the installer writes none: the one place for a key is the Plan page in the app (planned; no key entry exists yet).
- Encrypted credential `plugins_key` (`LoadCredentialEncrypted`). No `name_secret`, no `auth_password` and no AI key credential: the web password starts unset.
- Failed sign-ins: botd writes one line per failure, `claim-login-failed ip=<client address>`, to its journal. The address is the last entry of `X-Forwarded-For` (Caddy sets it). The guard below reads exactly that line.
- The recovery file path is the app's; the installer does not make one.
- Size: `SERVER_SIZE=lite|recommended|studio`, `SCREENS=on|off`, `MAX_SCREENS` in `botd.service.d/10-install.conf`. (`botd` clamps `MAX_SCREENS` to 1 or more, so a small server gets `SCREENS=off`.)
- The public status file is `/var/lib/vectobots/setup-status/status.json`, served at `/setup-status` with `Access-Control-Allow-Origin: *`. It holds only `{"stage":"<word>"}`. Words: `starting hardening downloading verifying installing naming starting_app certificate ready`, or `failed failed_verify failed_name failed_certificate`.

## Safety rules the installer follows (plan section 5)

- Hardening runs before anything is open: firewall allows only 80 and 443 (443 also UDP). SSH (22) is **closed**; the server company's web console is the way in. Password login for SSH is off and the `root` and `superbot` passwords are locked. `fail2ban` guards sign-in guessing (needs real-server testing). Automatic security updates on.
- **File names the installer owns** (other setup packs must merge around them, not overwrite them): `/etc/ssh/sshd_config.d/00-vectobots.conf` (password login off), `/etc/fail2ban/jail.d/vectobots-front-door.local` (the `sshd` jail and the `vectobots-claim-login` jail on botd's journal), `/etc/fail2ban/filter.d/vectobots-claim-login.conf` (regex `claim-login-failed ip=<HOST>`). A pack that adds its own jail or filter uses other file names. A pack that opens port 22 must skip that when `/etc/vectobots/caddy.env` exists (that file marks a public front-door install, where SSH stays closed).
- **Rollback guard:** if the setup text carries `MIN_VERSION`, the installer refuses a release whose `VERSION` is older (a signed but old release cannot be replayed).
- Claim code: the setup page makes it and only its SHA-256 goes into the setup text. If an expert runs the installer by hand with no hash, the installer makes a code and writes it **only to `/dev/console`** (the screen where you installed it), as the same 16-character shape. It is never in `/var/log/vectobots-install.log`, cloud-init output or any file.
- The AI key is never written anywhere by the installer.
- After first boot the cloud metadata address `169.254.169.254` is blocked (outgoing firewall rule) and the first-boot text left on disk by cloud-init is emptied, so the claim fingerprint in it cannot be read later.
- There is no license key line in the setup text or on the setup page (removed on purpose). An old setup text that still has a `LICENSE_KEY` line is read and ignored.
- Address names are IPv4 only for now, on purpose: the installer and the check-in script call the address service with `curl -4`, so the name is one A record. A later address-service change will keep one record per address type (A and AAAA). A chroot test checks the `-4`.

## What Rob must do himself

Nothing below is done. Amounts are placeholders until quoted. Each paid step needs Rob's OK on the exact amount.

1. **Second domain** for customer addresses (not the marketing site). Ask for the exact price first: `<domain-price>`. Rob says OK. Turn on registrar lock and two-step sign-in. It is a permanent dependency: renew for years.
2. **Transactional email service** (for the password reset link, plan section 12 layer 2). Get the exact price first: `<email-service-price>`. Rob says OK before any sign-up.
3. **Cloudflare account** for the address service (the checkpoint) and its DNS zone for the second domain. Free tier first; quote anything paid.
4. **Hetzner test server** to run the installer for real once (real systemd, firewall, certificate, console). Show Rob the exact euro amount first: `<hetzner-test-amount>` for the size and hours, with Rob's OK, then create it and delete it after. Use a fresh project.
5. **Let's Encrypt rate-limit request** (50 new certificates per domain per week) as soon as the second domain exists; also apply to the Public Suffix List for cookie isolation between customers. Keep launches under 50 a week until answered. Caddy's second authority is the fallback.
6. **Signing key**: create the ed25519 key pair on an offline machine (commands above). Keep the private half off the repo and off the server; make an encrypted backup; put only the public half in `deploy/install.sh`. Losing it means a new key and a new installer release.

Also needed before launch, not mine to build: the Polar email link (`<site>/setup#key=...`), host the setup page on the marketing site and fill `CONFIG` in `web/setup/setup.js` (`releaseUrl`, `checkpointUrl`, `installSha256`, `docsUrl`, `reportUrl`, `guideDate`), time the whole path on real servers with a non-technical tester, and have a person check each provider guide and set its date.

## What was tested, and what was not

Run from the repo root (needs root and the test rootfs for the third one):

```sh
node tests/plug-and-play/cloud-init.test.js                     # the generator
bash tests/plug-and-play/check-shell.sh                         # bash -n and shellcheck
bash tests/plug-and-play/install-chroot.sh                      # installer + private mode in a Ubuntu 24.04 chroot
NODE_PATH=<playwright modules> node tests/plug-and-play/shots.js <folder>   # page screenshots and checks
```

```sh
CHECKPOINT=mock bash tests/plug-and-play/install-chroot.sh      # same run against the hand-written stand-in (mock-address.py)
```

By default the chroot run talks to the **real** address-service handler (`checkpoint/src/app.js`, `createApp`, with its own test fakes, through `tests/plug-and-play/real-checkpoint-server.mjs`), so the installer's parse of `{name, host, secret}` and its PUT lines are proven against what the service really answers. The mock now returns the same shape and is kept only for a second opinion.

Tested: setup text content and shape; signature failure, tampered file and a release older than `MIN_VERSION` stop before install; a good run; a second run changes nothing; the claim code and address secret are in no log or plain file; the app user cannot read the secret; the root check-in script gets 200 from the service and a wrong secret gets 401; the unit does not load the secret and points `CLAIMED_MARKER` at the folder the Caddy user can read; the fail2ban regex catches botd's exact line (IPv4 and IPv6) and nothing else; the Caddyfile has `admin off`; the cloud-init copies (`user-data.txt`, `scripts/runcmd`, `instance-data-sensitive.json`) are emptied; the metadata block rule is written after the install; private mode on and off with the key never on a command line; the page's behaviour and look at 390 and 1280 wide in both languages.

**Not testable without a real VM** (written, not proven): real systemd (the `systemd-creds` encryption and `LoadCredentialEncrypted`, unit start order), the real firewall (`ufw` rules actually blocking), a real certificate from either authority (and whether the second authority needs a contact email), Caddy accepting `deploy/Caddyfile.public` (a real Caddy was not run; only a stand-in that checks the name arrives; the `file` matcher form of the claimed route and `admin off` in particular need `caddy validate`), `fail2ban` reading botd's journal in a real run (the regex was checked with `fail2ban-regex` on sample lines only), the check-in timer under real systemd (`LoadCredentialEncrypted` for a root oneshot unit), the claimed marker being readable by the real Caddy user under the real unit sandbox, cloud-init copies that cannot be reached by the installer (`/var/lib/cloud/instances/*/obj.pkl` may still hold the setup text; it is root-only and is not scrubbed),  cloud-init behaviour on the next boot with the metadata address blocked (some providers may need it), each company's cloud-init box and screens, Tailscale's `file:` key option and MagicDNS/HTTPS certificate settings, and the 15-minute figure (to be timed before shown as measured).
