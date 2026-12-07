#!/usr/bin/env node
// Automated repository privacy and credential hygiene check.
// Scans tracked and non-ignored files for private repo references, non-example
// Tailscale hostnames, local OS user paths, real API/GitHub/AWS/Slack/Notion
// token prefixes, and optional local private terms (private/privacy-terms.txt).
"use strict";

const { execFileSync } = require("child_process");
const fs = require("fs");
const path = require("path");

const ROOT = path.resolve(__dirname, "..");
const BINARY_EXT = new Set([
  ".png", ".jpg", ".jpeg", ".gif", ".webp", ".ico", ".woff", ".woff2",
  ".ttf", ".eot", ".wasm", ".exe", ".zip", ".gz", ".tar", ".pdf", ".mp3", ".wav"
]);

function loadLocalPrivateTerms() {
  const terms = [];
  const termsFile = path.join(ROOT, "private", "privacy-terms.txt");
  if (fs.existsSync(termsFile)) {
    const raw = fs.readFileSync(termsFile, "utf8");
    for (const line of raw.split(/\r?\n/)) {
      const t = line.trim();
      if (t && !t.startsWith("#")) terms.push(t.toLowerCase());
    }
  }
  if (process.env.PRIVACY_EXTRA_TERMS) {
    for (const part of process.env.PRIVACY_EXTRA_TERMS.split(",")) {
      const t = part.trim();
      if (t) terms.push(t.toLowerCase());
    }
  }
  return terms;
}

const PRIVATE_TERMS = loadLocalPrivateTerms();
const PRIVATE_REPO_RE = new RegExp(["superbot", "rb", "private"].join("-"), "i");
const TS_NET_RE = /\b([a-z0-9-]+(?:\.[a-z0-9-]+)*\.ts\.net)\b/gi;
const SAFE_TS_NET_RE = /(?:^|\.)(?:example\.ts\.net|tail1234\.ts\.net|tailnet\.ts\.net)$/i;

const WIN_USER_RE = /(?:[A-Za-z]:[/\\]Users[/\\]|file:\/\/\/[A-Za-z]:\/Users\/)(?!\.\.\.)(?!Ana\b)[A-Za-z0-9._-]{2,}/i;
const MAC_USER_RE = /(?:^|[^A-Za-z0-9_])\/Users\/(?!\.\.\.)[A-Za-z0-9._-]{2,}\//;
const SYNTHETIC_TOKEN_RE = /^(?:.*(?:abcdef|123456|012345|TESTKEY|VERY-SECRET|EXAMPLE|dummy-never-shown))/i;
const SECRET_PATTERNS = [
  { name: "Anthropic live key", re: /sk-ant-api03-([A-Za-z0-9_-]{16,})/g },
  { name: "OpenAI API key", re: /\bsk-(?:proj-)?([A-Za-z0-9_-]{24,})/g },
  { name: "Google API key", re: /AIzaSy([A-Za-z0-9_-]{25,})/g },
  { name: "GitHub classic token", re: /ghp_([A-Za-z0-9]{20,})/g },
  { name: "GitHub fine-grained token", re: /github_pat_([A-Za-z0-9_]{20,})/g },
  { name: "Slack token", re: /\bxox[baprs]-([A-Za-z0-9-]{10,})/g },
  { name: "Notion token", re: /\b(?:ntn_|secret_)([A-Za-z0-9]{20,})/g },
  { name: "AWS access key", re: /\bAKIA([0-9A-Z]{16})/g },
];

const raw = execFileSync("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard"], {
  cwd: ROOT,
  encoding: "buffer",
});
const files = raw.toString("utf8").split("\0").filter(Boolean);

const hits = [];
let scanned = 0;

for (const rel of files) {
  const ext = path.extname(rel).toLowerCase();
  if (BINARY_EXT.has(ext)) continue;

  const full = path.join(ROOT, rel);
  let buf;
  try {
    buf = fs.readFileSync(full);
  } catch {
    continue;
  }
  if (buf.includes(0)) continue;

  scanned += 1;
  const lines = buf.toString("utf8").split(/\r?\n/);
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    const lower = line.toLowerCase();
    for (const term of PRIVATE_TERMS) {
      if (lower.includes(term)) hits.push(`${rel}:${i + 1}: private string (${term})`);
    }
    if (PRIVATE_REPO_RE.test(line)) {
      hits.push(`${rel}:${i + 1}: private repository name reference`);
    }
    TS_NET_RE.lastIndex = 0;
    let tm;
    while ((tm = TS_NET_RE.exec(line)) !== null) {
      if (!SAFE_TS_NET_RE.test(tm[1])) {
        hits.push(`${rel}:${i + 1}: non-example Tailscale hostname (${tm[1]})`);
      }
    }
    if (WIN_USER_RE.test(line)) hits.push(`${rel}:${i + 1}: Windows local user path`);
    if (MAC_USER_RE.test(line)) hits.push(`${rel}:${i + 1}: macOS local user path`);
    for (const { name, re } of SECRET_PATTERNS) {
      re.lastIndex = 0;
      let m;
      while ((m = re.exec(line)) !== null) {
        if (!SYNTHETIC_TOKEN_RE.test(m[1])) hits.push(`${rel}:${i + 1}: ${name}`);
      }
    }
  }
}

if (hits.length) {
  console.error(`privacy-check: FAILED (${hits.length} finding(s) across ${scanned} files):`);
  for (const h of hits) console.error("  " + h);
  process.exit(1);
}

console.log(`privacy-check: ${scanned} files clean (0 findings)`);
