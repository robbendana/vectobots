// Signed tokens (ed25519). Format is written in ../TOKEN-FORMAT.md.
//   vb1.<payload, base64url JSON>.<signature, base64url>
// The signature covers the ASCII text "vb1.<payload>" (everything before the last dot).
// verifyToken() needs only the public key, so the app can check offline.
import { fromB64u, toB64u, utf8 } from "./crypto.js";

export const TOKEN_PREFIX = "vb1";
export const PURPOSE_RESET = "reset";
export const PURPOSE_RECOVERY = "rcv";

// PKCS8 wrapper for a raw 32-byte ed25519 seed.
const PKCS8_HEAD = new Uint8Array([
  0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
]);

const b64ToBytes = (s) => fromB64u(s.replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, ""));

async function privateKey(seedB64) {
  const seed = b64ToBytes(seedB64);
  if (seed.length !== 32) throw new Error("signing key must be a 32 byte seed");
  const pkcs8 = new Uint8Array(PKCS8_HEAD.length + 32);
  pkcs8.set(PKCS8_HEAD);
  pkcs8.set(seed, PKCS8_HEAD.length);
  return crypto.subtle.importKey("pkcs8", pkcs8, { name: "Ed25519" }, false, ["sign"]);
}

async function publicKey(pubB64) {
  const raw = b64ToBytes(pubB64);
  if (raw.length !== 32) throw new Error("public key must be 32 bytes");
  return crypto.subtle.importKey("raw", raw, { name: "Ed25519" }, false, ["verify"]);
}

// payload: {p, sub, jti, iat, exp, ...extra}. Returns the token string.
export async function signToken(payload, seedB64) {
  const body = toB64u(utf8(JSON.stringify({ v: 1, ...payload })));
  const head = `${TOKEN_PREFIX}.${body}`;
  const sig = new Uint8Array(await crypto.subtle.sign("Ed25519", await privateKey(seedB64), utf8(head)));
  return `${head}.${toB64u(sig)}`;
}

// Returns {ok:true, payload} or {ok:false, reason}.
// opts: {installId, purpose, nowSec, isUsed(jti), markUsed(jti)}
// Reasons: malformed, bad_signature, wrong_purpose, wrong_install, expired, replayed.
export async function verifyToken(token, publicKeyB64, opts) {
  try {
    if (typeof token !== "string" || token.length > 2048) return { ok: false, reason: "malformed" };
    const parts = token.split(".");
    if (parts.length !== 3 || parts[0] !== TOKEN_PREFIX) return { ok: false, reason: "malformed" };
    const [, body, sig] = parts;
    const good = await crypto.subtle.verify(
      "Ed25519", await publicKey(publicKeyB64), fromB64u(sig), utf8(`${parts[0]}.${body}`));
    if (!good) return { ok: false, reason: "bad_signature" };
    const payload = JSON.parse(new TextDecoder().decode(fromB64u(body)));
    if (payload.v !== 1) return { ok: false, reason: "malformed" };
    if (opts.purpose && payload.p !== opts.purpose) return { ok: false, reason: "wrong_purpose" };
    if (opts.installId !== undefined && payload.sub !== opts.installId) {
      return { ok: false, reason: "wrong_install" };
    }
    // The clock is required: without it a token would never expire.
    if (!Number.isFinite(opts.nowSec)) return { ok: false, reason: "no_clock" };
    if (!Number.isFinite(payload.exp) || opts.nowSec >= payload.exp) return { ok: false, reason: "expired" };
    if (opts.isUsed && (await opts.isUsed(payload.jti))) return { ok: false, reason: "replayed" };
    if (opts.markUsed) await opts.markUsed(payload.jti, payload.exp);
    return { ok: true, payload };
  } catch {
    return { ok: false, reason: "malformed" };
  }
}

// Public key (base64url) for a seed. Used by scripts/gen-keys.js and tests.
export async function publicKeyFromSeed(seedB64) {
  const jwk = await crypto.subtle.exportKey(
    "jwk",
    await crypto.subtle.importKey(
      "pkcs8",
      (() => {
        const seed = b64ToBytes(seedB64);
        const k = new Uint8Array(PKCS8_HEAD.length + 32);
        k.set(PKCS8_HEAD);
        k.set(seed, PKCS8_HEAD.length);
        return k;
      })(),
      { name: "Ed25519" },
      true,
      ["sign"],
    ),
  );
  return jwk.x; // already base64url of the 32 byte public key
}
