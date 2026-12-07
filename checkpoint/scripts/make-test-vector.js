#!/usr/bin/env node
// Writes test-vector.json: one valid reset token made with a TEST-ONLY key (32 bytes of 7),
// so the app builder can prove their verifier in Rust against the same bytes.
// This key signs nothing real. Run:  node scripts/make-test-vector.js
import { writeFileSync } from "node:fs";
import { toB64u } from "../src/crypto.js";
import { PURPOSE_RESET, publicKeyFromSeed, signToken } from "../src/token.js";

const seed = toB64u(new Uint8Array(32).fill(7));
const iat = 1767225600; // 2026-01-01T00:00:00Z
const payload = {
  p: PURPOSE_RESET,
  sub: "install-00000001-abcdefgh",
  jti: toB64u(new Uint8Array(16).fill(3)),
  iat,
  exp: iat + 1800,
};
const vector = {
  note: "TEST ONLY. Public key and token made from a throwaway key. Valid from iat to exp.",
  public_key: await publicKeyFromSeed(seed),
  install_id: payload.sub,
  now_ok: iat + 60,
  now_expired: iat + 1800,
  token: await signToken(payload, seed),
};
writeFileSync(new URL("../test-vector.json", import.meta.url), JSON.stringify(vector, null, 2) + "\n");
console.log("wrote test-vector.json");
