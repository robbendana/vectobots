# Token format (for the botd builder)

The checkpoint signs two kinds of token with one **ed25519** key. The app (`botd`) checks them **offline** with only the **public** key (32 bytes, base64url, printed to `reset-public-key.txt` when Rob makes the key). The app never calls the checkpoint to check a token.

## Layout

```
vb1.<payload>.<signature>
```

- `payload`: base64url (no padding) of UTF-8 JSON.
- `signature`: base64url (no padding) of the 64-byte ed25519 signature.
- The signed bytes are the ASCII text of everything before the last dot: `vb1.<payload>` (so split at the last `.`).

Payload fields:

| Field | Meaning |
|---|---|
| `v` | Always `1`. Reject anything else. |
| `p` | Purpose: `"reset"` (password reset link) or `"rcv"` (recovery email proof). |
| `sub` | The install id the token is for. Must equal this server's install id. |
| `jti` | Random id, base64url of 16 bytes. Used for single use. (`rcv` tokens have none; they are not single use.) |
| `iat`, `exp` | Seconds since 1970. Reset tokens: `exp = iat + 1800` (30 minutes). |
| `em` | Only in `rcv`: the recovery email address the server proved. |

## What the app must check, in this order

1. Three parts, first part is exactly `vb1`. Token no longer than 2048 characters.
2. Signature valid over `vb1.<payload>` with the public key.
3. `v == 1`, `p == "reset"`.
4. `sub` equals this server's install id.
5. `now < exp` (use the server clock; allow no extra grace). The clock is required: a verifier with no clock must refuse the token (the JS reference answers `no_clock`).
6. `jti` not seen before. Then **store the `jti`** (until `exp` passes, then it can be dropped) so a second use fails. This is the single-use rule and it lives in the app, not in the checkpoint.

Any failure: show the same plain "This link is not valid or has expired" message. After a good reset, per the plan (section 12): sign out old sessions, show the 24-hour banner, change the web login only, never touch AI keys.

## Where the link points

`https://<name>.<customer-domain>/reset#token=<token>`

The token is after `#`, so it never reaches a web server log. The page reads it from `location.hash` and posts it to the app's own reset route.

## The app's calls to the checkpoint

**These routes are switched OFF (404) in the checkpoint by default** (`RESET_EMAIL_ENABLED`). An install id is not secret, so until the app calls them with a per-server credential that Bots cannot read, anyone who knows an install id could request a reset link for that server. Do not turn them on before that exists.

The app stores its own install id and the secret from `POST /v1/name` (encrypted credentials, never plain text).

- **Reset with a license key** (Pro): `POST /v1/reset-email` with `{"install_id":"...","proof":{"kind":"license","key":"<license key>"},"lang":"en"}`.
- **Free users, once at setup, "Add a recovery email":**
  1. `POST /v1/recovery/start` with `{"install_id":"...","email":"...","lang":"en"}` (a 6 digit code is mailed; valid about 10 to 20 minutes).
  2. `POST /v1/recovery/verify` with `{"install_id":"...","email":"...","code":"123456"}` returns `{"proof":"vb1...."}`. **Keep the proof on the server** (it contains the address).
  3. Later reset: `POST /v1/reset-email` with `{"install_id":"...","proof":{"kind":"recovery","token":"<proof>"}}`.
- `/v1/reset-email` and `/v1/recovery/start` **always answer `202 {"ok":true}`** for a well-formed request, whether or not an email exists. Do not expect to learn anything from the answer. `429` means slow down. Words for the screen: "If we can send it, a link is on its way."

## Rust sketch (not compiled here)

```rust
// ed25519-dalek 2.x, base64 with URL_SAFE_NO_PAD
let (signed, sig_b64) = token.rsplit_once('.').ok_or(Bad)?;       // signed = "vb1.<payload>"
let mut parts = signed.splitn(2, '.');
if parts.next() != Some("vb1") { return Err(Bad); }
let payload_b64 = parts.next().ok_or(Bad)?;
let sig = Signature::from_slice(&URL_SAFE_NO_PAD.decode(sig_b64)?)?;
verifying_key.verify_strict(signed.as_bytes(), &sig)?;
let p: Payload = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload_b64)?)?;
// then steps 3 to 6 above
```

A JavaScript reference is `verifyToken()` in `src/token.js` (tested).

## Test vector

`test-vector.json` holds a token made with a **throwaway test key** and its public key. The Rust verifier must accept it when "now" is `now_ok`, reject it as expired at `now_expired`, and reject it for any other install id. Rebuild it with `node scripts/make-test-vector.js` (ed25519 is deterministic, so the file does not change).

## Keys

- The seed (private) lives only in Cloudflare's secret store (`RESET_SIGNING_KEY`). Never in a file or a chat.
- To rotate: make a new key, ship the new public key in an app update **before** switching the secret, and for a while accept both public keys in the app.
