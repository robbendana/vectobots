#!/usr/bin/env node
// Make the signing key for reset links, on Rob's own computer.
//
//   node scripts/gen-keys.js seed reset-public-key.txt | npx wrangler secret put RESET_SIGNING_KEY
//
// The SEED goes to the pipe (straight into Cloudflare's secret store, never a file and
// never the screen). The PUBLIC key is written to reset-public-key.txt: that one is safe
// to share and goes into the app (see TOKEN-FORMAT.md).
//
//   node scripts/gen-keys.js public     (reads a seed on stdin, prints the public key)
import { writeFileSync } from "node:fs";
import { toB64u } from "../src/crypto.js";
import { publicKeyFromSeed } from "../src/token.js";

const [mode, outFile] = process.argv.slice(2);
if (mode === "seed" && outFile) {
  const seed = toB64u(crypto.getRandomValues(new Uint8Array(32)));
  writeFileSync(outFile, (await publicKeyFromSeed(seed)) + "\n");
  process.stdout.write(seed);
} else if (mode === "public") {
  let input = "";
  for await (const chunk of process.stdin) input += chunk;
  process.stdout.write((await publicKeyFromSeed(input.trim())) + "\n");
} else {
  console.error("usage: gen-keys.js seed <public-key-file> | gen-keys.js public (seed on stdin)");
  process.exit(2);
}
