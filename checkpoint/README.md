# Checkpoint (address service and password-reset email)

A tiny Cloudflare Worker, plain JavaScript, no build step. It does two jobs for new servers:

1. **Gives each server its own secure name** like `x7k2q.<customer-domain>` and writes one DNS record for it. (Plan: plug-and-play setup, section 3 option A and section 6 "address service".)
2. **Sends the password-reset email** (layer 2 in section 12) with a signed link that the server can check by itself.

**Status: built and tested with fakes only. Nothing is deployed. No account, domain, email service or Polar setup exists. Nothing in this folder spends money.** Real Cloudflare, real email and real Polar are NOT proven (see `HANDOFF.md`).

Run the tests (no network, no install needed, Node 20 or newer):

```
cd checkpoint
node --test
```

## What it does (plain)

| Who calls | What | Rule |
|---|---|---|
| A new server (installer) | `POST /v1/name` with its install id | Gets a random name and a one-time secret. One name per install id. Points the name at the address that asked. |
| That server, now and then | `PUT /v1/name/<name>` with `Authorization: Bearer <secret>` | Changes only that name's address, and counts as "still alive". |
| The setup page (browser) | `GET /v1/lookup/<install_id>` | Returns `{name, host}` so the page can find the server's address, or 404. Never the secret. |
| The server's app (**OFF by default**) | `POST /v1/reset-email` | "Send my reset link." Always answers the same. |
| The server's app (**OFF by default**) | `POST /v1/recovery/start`, then `/v1/recovery/verify` | Proves a recovery email once. |
| Rob only | `DELETE /v1/admin/name/<name>` with the admin secret | Takes a name down (phishing). |
| Nobody | the daily timer | Frees names silent for 90 days. |

### Who may call each route (and what is tested)

| Route | Who may call | Test |
|---|---|---|
| `POST /v1/name` | Any new server (see "Name creation is open" below). Limits: 5 a day per address, 8 a day per /24 network, 12 a day and 40 a week overall (under Let's Encrypt's 50). | `names.test.js`, `review-fixes.test.js` |
| `GET /v1/lookup/<install_id>` | Anyone who knows the install id. It must be a random value of at least 128 bits (22 or more base64url characters); shorter is refused, so it cannot be guessed. Only the hash is stored, so lookup is by hash. Unknown, revoked and malformed all answer the same 404. Returns only the public name. Cheap: a malformed id costs no storage call, a good one one read and no write. The 400 per address per hour limit is counted in the worker's memory (best effort); add a Cloudflare rate-limit rule in front for a hard limit. | `lookup.test.js`, `review-fixes.test.js` |
| `PUT /v1/name/<name>` | Only the holder of that name's secret. Another name's secret (a Bot's or server's token) is refused. **The record always follows the address of the connection; a body `ip` is ignored**, so a stolen secret cannot point the name at a third party. Check-ins must come from the server itself (a root-only timer), never from a Bot. | `records.test.js` "a body ip is IGNORED", "wrong, missing or someone else's secret" |
| `DELETE /v1/admin/name/<name>` | Only the admin secret. A server's own secret is refused. Guessing is rate limited. | `records.test.js` "who may call? Only the admin secret" |
| `POST /v1/reset-email`, `/v1/recovery/*` | **Disabled (404) unless `RESET_EMAIL_ENABLED=1`.** Off until the app side binds them to a per-server credential that Bots cannot read (an install id is not secret: anyone who knows it could trigger these). When on: any registered server with a license key or recovery proof, rate limited, same answer always. | `reset.test.js` (flag on), `review-fixes.test.js` (flag off) |
| `GET /v1/health` | Anyone. Returns `{ok:true}`, nothing else. | `records.test.js` |

### The address contract (installer, setup page and checkpoint must all use exactly this)

```
POST /v1/name   {"install_id": "<22+ random chars>"}
  201 -> {"name": "x7k2q", "host": "x7k2q.<customer-domain>", "secret": "<one time>"}
GET  /v1/lookup/<install_id>
  200 -> {"name": "x7k2q", "host": "x7k2q.<customer-domain>"}     404 -> {"error":"not_found"}
PUT  /v1/name/x7k2q      Authorization: Bearer <secret>            (the bare label, never the host)
  200 -> {"ok": true}     401 -> {"error":"unauthorized"}
```

`name` is the bare label (no dots). `host` is the full address (use this for the URL, the certificate and the setup page). The check-in path takes the label. A host in the path answers 401. `test/review-fixes.test.js` ("contract") locks this; the installer's mock must return exactly these shapes.

The install id must be a random value of at least 128 bits (22 or more base64url characters). The installer should make it with a proper random source and keep it private to the server and the setup page.

Names look like `x7k2q`: 5 characters, no vowels (no accidental words), no `0 1 l i o`. About 14 million names.

Nothing but the one-time `secret` at creation is ever returned. Logs hold only an event word, a status and the (public) name; addresses, emails, tokens and keys are scrubbed, and a test checks every log line.

### Names are not handed out again quickly

A name freed by the 90-day clean-up, or by `DELETE ...?ban=0`, rests in quarantine for 30 days (`QUARANTINE_DAYS`) before a new install can get it. A name revoked as phishing (`DELETE`, the default) is banned for good. This keeps old bookmarks and phishing reports from pointing at a new owner. (Opus asked for a tombstone forever on all of them; 30 days for released names was the decision. It is one number to change.)

### Name creation is open: a decision for Rob

`POST /v1/name` has no proof that the caller is a real buyer or user. We limit it (per address, per /24, 12 a day, 40 a week, and a `cap_warning` log line at 75% of the week), but a few addresses can still use up the weekly cap and block honest installs for a while. Each name also uses a Let's Encrypt slot and puts a host on our domain. Options, simplest first:

1. **Alerting only** (built): watch for the `cap_warning` and `global_cap` log lines. Cheapest, but it only tells us.
2. **Cloudflare Turnstile** (free human check) on the setup page, with the checkpoint verifying the token. Stops simple scripts. Small build.
3. **Invite or launch codes** during the first weeks: the setup page sends a code the checkpoint knows. Strong, manual work.
4. **Proof of purchase** (Pro): the license key is checked at Polar before a name is issued. Strongest, but Free users get no name unless Free has its own gate (plan section 6 promises Free a name).
5. **Setup-page token** issued by our own site per visit and checked by the checkpoint (what Opus suggested next to the /24 limit).

My suggestion: 1 now, 2 plus 3 at launch. Rob decides; nothing is turned on.

## What we store (put this in the privacy text)

In one KV list, per server: a hash of the secret, a hash of the install id, the day it was created, the day it last checked in, and a short hash of its address. Short-lived counters (kept 1 hour to 2 weeks) for fair use, keyed by a short hash of the caller's address. The address itself lives only in the public DNS record that is the purpose of the service.

**Email addresses are never stored.** For a reset, the address is looked up (Polar) or arrives inside the server's own proof, is used for that one message, and is dropped. The email service we pick will keep its own delivery log: that must be named in the privacy text once chosen.

Suggested privacy sentence (plain, translate with the app): "To send a password reset link we look up your purchase email at our payment company, or use the recovery email you gave your own server, only at the moment we send it. We do not keep it. Our email provider keeps a delivery record of the message for [days to fill in]."

## The steps Rob must do himself

Nothing below has been done. Each step that costs money needs Rob's OK on the exact amount first. Costs are unknown: fill them in when quoted.

1. **Cloudflare account** (free plan is enough to start). Go to the Cloudflare website, sign up, turn on two-step sign-in. Workers free plan limits: check the current page; the daily timer and a few thousand calls a day fit. A paid Workers plan is only needed if traffic grows (price: `<quote first>`).
2. **A second domain** just for customer names (never the main brand domain: a name used for phishing must not hurt the main site, and customer names get cookie isolation from it). Ask the seller for the exact price per year and bring it to Rob: `<price per year, to quote>`. Rob says OK on that amount before anything is bought. Then add the domain to the same Cloudflare account (Add a site, free plan) and, if it was bought elsewhere, change its name servers as Cloudflare shows. Note the **Zone ID** (on the domain's overview page). Then:
   - Ask Let's Encrypt for a higher certificate limit early (their rate-limit form). Default is 50 new certificates per domain per 7 days.
   - Apply to the Public Suffix List for the domain (cookie isolation between customers). It does not lift the 50 cap.
3. **Make the KV store.** In a terminal in this folder: `npx wrangler login` then `npx wrangler kv namespace create STORE`. Copy the `id` it prints into `wrangler.toml` (replace `<kv-namespace-id>`). Free tier is fine to start.
4. **Make the DNS token with the smallest power.** Cloudflare dashboard, My Profile, API Tokens, Create Token, Create Custom Token. Permissions: **Zone, DNS, Edit**. Zone Resources: **Include, Specific zone, your customer domain only**. Nothing else (no Zone Settings, no account level). Copy it once.
5. **Pick the email service.** Candidates to quote (prices NOT checked): Cloudflare's own email sending (if available on your plan), Resend, Postmark, Amazon SES, Brevo. Ask each for the monthly price at about 100 to 1,000 emails a month. Bring the quote to Rob: `<service, price per month>`. Send from the **main** domain, not the customer domain, and add the SPF, DKIM and DMARC records the service shows, or mail lands in spam. Then fill `MAIL_API_URL` and `MAIL_FROM` in `wrangler.toml`, and adjust `src/providers/http-mail.js` to that service's body shape (it is one small function).
6. **Polar.** After the Polar account exists, make an organization access token that can only **read** customers and license keys. Put the organization id in `POLAR_ORG_ID` and the API address in `POLAR_API_BASE`. Check `src/providers/polar.js` against Polar's real answers first (it was written from memory).
7. **Set the secrets** (typed into Cloudflare, never into any file). Run each, paste when asked:
   ```
   npx wrangler secret put CF_DNS_TOKEN
   npx wrangler secret put ADMIN_SECRET        # make a long random one, keep it in the password manager
   npx wrangler secret put POLAR_TOKEN
   npx wrangler secret put MAIL_API_KEY
   node scripts/gen-keys.js seed reset-public-key.txt | npx wrangler secret put RESET_SIGNING_KEY
   ```
   The last line makes the signing key and sends it straight to Cloudflare. It writes only the **public** key into `reset-public-key.txt`; that file is safe to share and goes to the app builder (`TOKEN-FORMAT.md`).
8. **Go live** (needs Rob's OK; this is the production step). Uncomment `routes` in `wrangler.toml` with the checkpoint host name, fill `CUSTOMER_DOMAIN`, `CF_ZONE_ID`, `SETUP_PAGE_ORIGIN`, then `npx wrangler deploy`.
9. **Smoke test** (replace the placeholders):
   ```
   curl https://<checkpoint-host>/v1/health
   curl -X POST https://<checkpoint-host>/v1/name -H 'content-type: application/json' -d '{"install_id":"test-install-0000000001"}'
   ```
   Then check one A record appeared in the customer domain's DNS page. Take it down with the admin route:
   `curl -X DELETE -H "Authorization: Bearer <admin-secret>" https://<checkpoint-host>/v1/admin/name/<name>`.

## Settings

All in `wrangler.toml` (`[vars]`), none secret. `RESET_EMAIL_ENABLED` defaults to off (`"0"`): leave it off until the app binds reset and recovery to a per-server credential. Limits default in `src/config.js`: 5 names per address per day, 8 per /24 network per day, 12 per day and 40 per week overall, 60 check-ins per name per hour, 20 wrong secrets per address per hour, 10 admin guesses per hour, 3 reset asks per server per hour. Names are released after 90 days without a check-in (`STALE_DAYS`).

## Files

- `src/app.js` the routes. `src/store.js` names, check-in, revoke, `release_stale()`.
- `src/providers/` Cloudflare DNS, Polar, generic email sender (the real ones). Fakes live in `testlib/fakes.js`.
- `src/token.js` signs and verifies the reset link and recovery proof. `TOKEN-FORMAT.md` is the spec for the app.
- `scripts/gen-keys.js`, `scripts/make-test-vector.js`, `test-vector.json` (made with a throwaway test key).

## Known limits (honest)

- KV is not atomic: two requests at the same instant can both pass a limit or both claim one install id. Fine for fair use. Strict one-name-per-install would need a Durable Object (later, if abuse shows up).
- An install that loses its secret cannot get a new one by itself (a second ask answers 409). Rob can free it with `DELETE ...?ban=0`. A "Move" feature is a later item in the plan.
- IPv6 is supported (one AAAA record instead of an A record), but only when the server connects over IPv6. IPv4-only names are intentional for now: the installer keeps `curl -4`, so every name points at an A record. A later checkpoint change will keep one record per address type (A and AAAA).
- Spanish email text needs a native read.
