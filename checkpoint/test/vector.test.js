import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { verifyToken } from "../src/token.js";

const v = JSON.parse(readFileSync(new URL("../test-vector.json", import.meta.url), "utf8"));

test("the published test vector verifies with only the public key (same bytes the Rust app must accept)", async () => {
  const ok = await verifyToken(v.token, v.public_key, { installId: v.install_id, purpose: "reset", nowSec: v.now_ok });
  assert.equal(ok.ok, true);
  assert.equal(ok.payload.sub, v.install_id);
  const late = await verifyToken(v.token, v.public_key, { installId: v.install_id, purpose: "reset", nowSec: v.now_expired });
  assert.equal(late.reason, "expired");
  const wrong = await verifyToken(v.token, v.public_key, { installId: "other-install-00000000", purpose: "reset", nowSec: v.now_ok });
  assert.equal(wrong.reason, "wrong_install");
});

test("token layout: three dot parts, signature is 64 bytes, payload fields as documented", () => {
  const [prefix, body, sig] = v.token.split(".");
  assert.equal(prefix, "vb1");
  assert.equal(Buffer.from(sig, "base64url").length, 64);
  const p = JSON.parse(Buffer.from(body, "base64url"));
  assert.deepEqual(Object.keys(p).sort(), ["exp", "iat", "jti", "p", "sub", "v"]);
  assert.equal(p.exp - p.iat, 1800);
  assert.equal(Buffer.from(v.public_key, "base64url").length, 32);
});
