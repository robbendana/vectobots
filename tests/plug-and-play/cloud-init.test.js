// Tests for the setup page's cloud-init generator (web/setup/setup.js). Run: node tests/plug-and-play/cloud-init.test.js
// No packages needed. Uses python3 + PyYAML to parse the output when they exist, else a small structural check.
"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const crypto = require("node:crypto");
const { spawnSync } = require("node:child_process");

const root = path.resolve(__dirname, "..", "..");
const S = require(path.join(root, "web/setup/setup.js"));
let passed = 0, failed = 0;
const queue = [];
function test(name, fn) { queue.push([name, fn]); }

const hexSha = (s) => crypto.createHash("sha256").update(s).digest("hex");
const code = S.randomCode((b) => crypto.randomFillSync(b));
const claimHash = hexSha(S.normalizeCode(code));
const installSha = hexSha("pretend install.sh");
const base = {
  releaseUrl: "https://release.example.test/v1", checkpointUrl: "https://checkpoint.example.test",
  installSha256: installSha, installId: "0123456789abcdef0123456789abcdef", claimHash,
};
const out = S.buildCloudInit(base);

test("template file and the copy inside setup.js are identical", () => {
  assert.equal(fs.readFileSync(path.join(root, "deploy/cloud-init.template.yaml"), "utf8"), S.TEMPLATE);
});
test("no placeholder is left in the output", () => assert.ok(!/\{\{|\}\}/.test(out)));
test("no AI key field: no such input, no such word in the output or the generator", () => {
  assert.ok(!/api[_-]?key|anthropic|openai|sk-ant|secret|password/i.test(out.replace(/NO AI key and NO password/, "")));
  const src = fs.readFileSync(path.join(root, "web/setup/setup.js"), "utf8");
  const gen = src.slice(src.indexOf("function buildCloudInit"), src.indexOf("// Random characters"));
  assert.ok(!/aiKey|ai_key|apiKey|anthropic/i.test(gen));
  // Even if a caller tries to pass one, it cannot appear.
  const sneaky = S.buildCloudInit({ ...base, aiKey: "sk-ant-SHOULD-NEVER-APPEAR", apiKey: "sk-ant-NOPE", ANTHROPIC_API_KEY: "sk-ant-NOPE2" });
  assert.ok(!/SHOULD-NEVER|NOPE/.test(sneaky));
  assert.equal(sneaky, out);
});
test("the claim code never appears; only its hash does", () => {
  const plain = S.normalizeCode(code);
  for (const text of [out]) {
    assert.ok(!text.includes(code) && !text.includes(plain));
    assert.ok(text.includes("CLAIM_HASH='sha256:" + claimHash + "'"));
  }
  assert.throws(() => S.buildCloudInit({ ...base, claimHash: code }), /claim code hash/);
  assert.throws(() => S.buildCloudInit({ ...base, claimHash: undefined }), /claim code hash/);
});
test("the installer checksum is pinned in the text, and checked before it runs", () => {
  assert.ok(out.includes(installSha + "  /root/vectobots-install.sh"));
  assert.ok(out.indexOf("sha256sum -c") < out.indexOf("bash /root/vectobots-install.sh"));
  assert.throws(() => S.buildCloudInit({ ...base, installSha256: "abc" }), /fingerprint/);
});
test("no license key anywhere: not in the text, not an input, not on the page (the one place for a key is the Plan page in the app)", () => {
  assert.ok(!/licen[sc]e/i.test(out) && !out.includes("LICENSE_KEY"));
  assert.ok(!/licen[sc]e/i.test(S.TEMPLATE));
  // Even if a caller passes one, it cannot appear.
  assert.equal(S.buildCloudInit({ ...base, licenseKey: "LK-test_0123456789" }), out);
  assert.ok(!/licen[sc]e|licencia/i.test(JSON.stringify(S.strings)));
  assert.ok(!/licen[sc]e|licencia/i.test(fs.readFileSync(path.join(root, "web/setup/index.html"), "utf8")));
});
test("minimum version line (rollback guard): one marked line, only when asked for", () => {
  assert.ok(!out.includes("MIN_VERSION") && !out.includes("MIN-VERSION-LINE"));
  const v = S.buildCloudInit({ ...base, minVersion: "1.2.0" });
  assert.equal(v.split("\n").filter((l) => l.includes("MIN-VERSION-LINE")).length, 1);
  assert.ok(v.includes("MIN_VERSION='1.2.0'"));
  for (const bad of ["1.2.x", "1;id", "v1"]) assert.throws(() => S.buildCloudInit({ ...base, minVersion: bad }), /minimum version/);
  const r = parseYaml(v);
  if (!r.unavailable) assert.ok(r.doc.write_files[0].content.includes("MIN_VERSION='1.2.0'"));
});
test("bad values cannot inject into the text", () => {
  assert.throws(() => S.buildCloudInit({ ...base, releaseUrl: "https://a.test/'; id; '" }));
  assert.throws(() => S.buildCloudInit({ ...base, releaseUrl: "http://evil.test/x" }), /release URL/);
  assert.throws(() => S.buildCloudInit({ ...base, releaseUrl: "<release-url>" }), /release URL/);
  assert.throws(() => S.buildCloudInit({ ...base, installId: "x" }), /install id/);
  assert.ok(S.buildCloudInit({ ...base, releaseUrl: "http://127.0.0.1:8099/r/" }).includes("RELEASE_URL='http://127.0.0.1:8099/r'"));
});
function parseYaml(text) {
  const py = "import sys,yaml,json; print(json.dumps(yaml.safe_load(sys.stdin.read())))";
  const r = spawnSync("python3", ["-I", "-c", py], { input: text, encoding: "utf8" });
  if (r.status !== 0) return { unavailable: /No module named/.test(r.stderr), err: r.stderr };
  return { doc: JSON.parse(r.stdout) };
}
test("output is valid YAML (python3 PyYAML) with the expected shape", () => {
  for (const text of [out]) {
    assert.ok(text.startsWith("#cloud-config\n"));
    const r = parseYaml(text);
    if (r.unavailable) { // fallback: tiny structural check
      assert.ok(/^write_files:\n/m.test(text) && /^runcmd:\n/m.test(text) && !/\t/.test(text)); continue;
    }
    assert.ok(r.doc, r.err);
    const wf = r.doc.write_files[0];
    assert.equal(wf.path, "/etc/vectobots/install.env");
    assert.equal(wf.permissions, "0600");
    assert.ok(wf.content.includes("RELEASE_URL='https://release.example.test/v1'"));
    assert.ok(wf.content.includes("CLAIM_HASH='sha256:" + claimHash + "'"));
    assert.equal(r.doc.runcmd.length, 1);
    assert.ok(r.doc.runcmd[0].includes("sha256sum -c"));
  }
});
test("install.env lines are the exact shape deploy/install.sh reads", () => {
  const r = parseYaml(out);
  if (r.unavailable) return;
  const re = /^[ \t]*([A-Z_]+)='([^']*)'[ \t]*(#.*)?$/;
  const got = {};
  for (const l of r.doc.write_files[0].content.split("\n").filter(Boolean)) { const m = re.exec(l); assert.ok(m, "line not readable: " + l); got[m[1]] = m[2]; }
  assert.deepEqual(Object.keys(got).sort(), ["CHECKPOINT_URL", "CLAIM_HASH", "INSTALL_ID", "RELEASE_URL"]);
});
test("claim code: 16 characters in 4 groups of 4, only readable characters, no ambiguous ones, no bias to one letter", () => {
  const seen = new Set();
  for (let i = 0; i < 300; i++) {
    const c = S.randomCode((b) => crypto.randomFillSync(b));
    assert.match(c, /^([2-9A-HJKMNP-Z]{4}-){3}[2-9A-HJKMNP-Z]{4}$/);
    assert.ok(!/[01OIL]/.test(c));
    for (const ch of c.replace(/-/g, "")) seen.add(ch);
  }
  assert.equal(seen.size, 31);
  assert.equal(S.ALPHABET.length, 31);
  // about 80 bits: 16 characters of 31 symbols
  assert.ok(Math.floor(16 * Math.log2(31)) >= 79);
});
test("pure-JS sha256 equals Node's, and WebCrypto path agrees", async () => {
  for (const s of ["", "abc", "x".repeat(55), "x".repeat(56), "x".repeat(64), "ñandú ✓", code]) {
    assert.equal(Buffer.from(S.sha256Bytes(new TextEncoder().encode(s))).toString("hex"), hexSha(s));
  }
  assert.equal(await S.sha256Hex("abc"), hexSha("abc"));
});
test("link hash: lang is read; junk is ignored", () => {
  assert.deepEqual(S.parseHash("#lang=es"), { lang: "es" });
  assert.deepEqual(S.parseHash(""), {});
  assert.deepEqual(S.parseHash("#%E0%A4%A"), {});
});
test("status words: only known stage words are accepted", () => {
  assert.equal(S.readStage({ stage: "certificate" }), "certificate");
  assert.equal(S.readStage({ stage: "failed_verify" }), "failed_verify");
  assert.equal(S.readStage({ stage: "<script>" }), "");
  assert.equal(S.readStage(null), "");
  assert.equal(S.readStage({ stage: 5 }), "");
});
test("Spanish is complete: same keys, same {variables}, no banned product word", () => {
  const flat = (o, p = "") => Object.entries(o).flatMap(([k, v]) => (Array.isArray(v) ? v.map((x, i) => [p + k + "." + i, x]) : typeof v === "object" ? flat(v, p + k + ".") : [[p + k, v]]));
  const en = Object.fromEntries(flat(S.strings.en)), es = Object.fromEntries(flat(S.strings.es));
  assert.deepEqual(Object.keys(es).sort(), Object.keys(en).sort());
  const vars = (s) => (String(s).match(/\{\w+\}/g) || []).sort().join();
  for (const k of Object.keys(en)) assert.equal(vars(es[k]), vars(en[k]), "variables differ in " + k);
  assert.ok(!new RegExp("gr" + "ok", "i").test(JSON.stringify(S.strings)));
  assert.ok(/about 15 minutes once your server account is approved/i.test(S.strings.en.lead) && /estimate, not a promise/.test(S.strings.en.lead));
});
test("setup page has no outside requests and no analytics", () => {
  const files = ["index.html", "setup.js", "setup.css"].map((f) => fs.readFileSync(path.join(root, "web/setup", f), "utf8"));
  const all = files.join("\n");
  assert.ok(!/<script[^>]+src="https?:/.test(all) && !/<link[^>]+href="https?:/.test(all) && !/@import|url\(https?:/.test(all));
  assert.ok(!/google-analytics|gtag|plausible|segment|mixpanel|posthog|sendBeacon/i.test(all));
  assert.ok(!/border-radius:\s*(9{3}|50%)|--r-full/.test(files[2].replace(/\.dot[^}]*\}/, "")), "no pill corners");
});

(async () => {
  for (const [name, fn] of queue) {
    try { await fn(); passed++; console.log("ok   - " + name); }
    catch (e) { failed++; console.log("FAIL - " + name + "\n       " + (e && e.message)); }
  }
  console.log("\n" + passed + " passed, " + failed + " failed");
  process.exit(failed ? 1 : 0);
})();
