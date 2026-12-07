import test from "node:test";
import assert from "node:assert/strict";
import { makeWorld, ADMIN, DOMAIN, TEST_PUBLIC } from "../testlib/fakes.js";
import { configFromEnv } from "../src/config.js";
import { release_stale } from "../src/store.js";
import { verifyToken } from "../src/token.js";
import { NAME_RE } from "../src/names.js";

// ---- review point 3: the address contract. The installer's mock must return exactly this. ----

test("contract: POST /v1/name answers exactly {name: bare label, host: full address, secret}", async () => {
  const w = await makeWorld();
  const r = await w.call("POST", "/v1/name", { body: { install_id: w.installId() } });
  assert.equal(r.status, 201);
  assert.deepEqual(Object.keys(r.json).sort(), ["host", "name", "secret"]);
  assert.match(r.json.name, NAME_RE);          // bare label, no dot
  assert.ok(!r.json.name.includes("."));
  assert.equal(r.json.host, `${r.json.name}.${DOMAIN}`); // the full address (has dots)
  assert.ok(r.json.host.includes("."));
  assert.equal(typeof r.json.secret, "string");
});

test("contract: check-in goes to PUT /v1/name/<bare label>; the full host in the path is refused", async () => {
  const w = await makeWorld();
  const a = (await w.call("POST", "/v1/name", { body: { install_id: w.installId() } })).json;
  const ok = await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: {} });
  assert.equal(ok.status, 200);
  assert.deepEqual(ok.json, { ok: true });
  const wrong = await w.call("PUT", `/v1/name/${a.host}`, { bearer: a.secret, body: {} });
  assert.equal(wrong.status, 401); // a host is not a label
});

test("contract: GET /v1/lookup answers exactly {name, host}", async () => {
  const w = await makeWorld();
  const id = w.installId();
  const a = (await w.call("POST", "/v1/name", { body: { install_id: id } })).json;
  const r = await w.call("GET", `/v1/lookup/${id}`);
  assert.deepEqual(r.json, { name: a.name, host: a.host });
});

// ---- review point 5: reset and recovery are OFF by default ----

test("reset flag: default config is OFF, only 1/true/on turns it on", () => {
  assert.equal(configFromEnv({}).resetEmailEnabled, false);
  assert.equal(configFromEnv({ RESET_EMAIL_ENABLED: "0" }).resetEmailEnabled, false);
  assert.equal(configFromEnv({ RESET_EMAIL_ENABLED: "" }).resetEmailEnabled, false);
  assert.equal(configFromEnv({ RESET_EMAIL_ENABLED: "yes please" }).resetEmailEnabled, false);
  assert.equal(configFromEnv({ RESET_EMAIL_ENABLED: "1" }).resetEmailEnabled, true);
  assert.equal(configFromEnv({ RESET_EMAIL_ENABLED: "true" }).resetEmailEnabled, true);
});

test("reset flag off: the three routes are 404 and nothing is mailed or looked up", async () => {
  const w = await makeWorld({ resetEmailEnabled: false });
  const id = w.installId();
  await w.call("POST", "/v1/name", { body: { install_id: id } });
  for (const [path, body] of [
    ["/v1/reset-email", { install_id: id, proof: { kind: "license", key: "LICENSE-KEY-GOOD-1234" } }],
    ["/v1/recovery/start", { install_id: id, email: "a@example.test" }],
    ["/v1/recovery/verify", { install_id: id, email: "a@example.test", code: "123456" }],
  ]) {
    const r = await w.call("POST", path, { body });
    assert.equal(r.status, 404, path);
  }
  assert.equal(w.mail.sent.length, 0);
  assert.equal(w.licenses.asked.length, 0);
});

// ---- should-fix: name quarantine ----

// Always draws the label "ccccc" for the first N name draws.
const stuck = (draws) => {
  let n = 0;
  return (len) => (len === 16 && n++ < draws ? new Uint8Array(16).fill(1) : crypto.getRandomValues(new Uint8Array(len)));
};

test("quarantine: a released name is not given to a new install for 30 days, then it can be", async () => {
  const gen = { stuck: 5 }; // while > 0, name draws all give the label "ccccc" (5 draws per label)
  const randomBytes = (len) => {
    if (len === 16 && gen.stuck > 0) { gen.stuck--; return new Uint8Array(16).fill(1); }
    return crypto.getRandomValues(new Uint8Array(len));
  };
  const w = await makeWorld({ randomBytes });
  const a = (await w.call("POST", "/v1/name", { body: { install_id: w.installId() } })).json;
  assert.equal(a.name, "ccccc");
  w.clock.days(100);
  assert.equal(await release_stale({ ...w.deps }, 90), 1);
  // Day 101: the draw lands on "ccccc" again. It is resting, so another label is used.
  w.clock.days(1);
  gen.stuck = 5;
  const b = (await w.call("POST", "/v1/name", { body: { install_id: w.installId() } })).json;
  assert.notEqual(b.name, "ccccc");
  // Day 131 (31 days after the release): the name may be used again.
  w.clock.days(30);
  gen.stuck = 5;
  const c = (await w.call("POST", "/v1/name", { body: { install_id: w.installId() } })).json;
  assert.equal(c.name, "ccccc");
});

test("quarantine: if every draw is a resting name the call fails cleanly with nothing half-made", async () => {
  const w = await makeWorld({ randomBytes: stuck(1000) });
  await w.kv.put("q:ccccc", "1", { expirationTtl: 86400 });
  const r = await w.call("POST", "/v1/name", { body: { install_id: w.installId() } });
  assert.equal(r.status, 502);
  assert.equal(w.dns.records.size, 0);
});

test("quarantine: a revoked (banned) name is never given out again", async () => {
  const w = await makeWorld();
  const a = (await w.call("POST", "/v1/name", { body: { install_id: w.installId() } })).json;
  await w.call("DELETE", `/v1/admin/name/${a.name}`, { bearer: ADMIN });
  assert.ok(await w.kv.get(`x:${a.name}`));
  w.clock.days(5000); // years later
  assert.ok(await w.kv.get(`x:${a.name}`), "no expiry");
  const w3 = await makeWorld({ randomBytes: stuck(1000) });
  await w3.kv.put("x:ccccc", "1");
  assert.equal((await w3.call("POST", "/v1/name", { body: { install_id: w3.installId() } })).status, 502);
});

test("quarantine: a revoke with ban=0 also rests for 30 days", async () => {
  const w = await makeWorld();
  const a = (await w.call("POST", "/v1/name", { body: { install_id: w.installId() } })).json;
  await w.call("DELETE", `/v1/admin/name/${a.name}?ban=0`, { bearer: ADMIN });
  assert.ok(await w.kv.get(`q:${a.name}`));
  w.clock.days(31);
  assert.equal(await w.kv.get(`q:${a.name}`), null);
});

// ---- should-fix: harder to exhaust ----

test("name creation: a global daily cap stops a burst, next day it resumes", async () => {
  const w = await makeWorld({ limits: { nameGlobalPerDay: 3, namePerIpPerDay: 100, namePerNetPerDay: 100 } });
  const codes = [];
  for (let i = 0; i < 5; i++) codes.push((await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: `198.51.${110 + i}.9` })).status);
  assert.deepEqual(codes, [201, 201, 201, 503, 503]);
  w.clock.days(1);
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: "198.51.130.9" })).status, 201);
});

test("name creation: one network (/24) cannot take more than its share", async () => {
  const w = await makeWorld({ limits: { namePerNetPerDay: 3, namePerIpPerDay: 100, nameGlobalPerDay: 100 } });
  const codes = [];
  for (let i = 0; i < 5; i++) codes.push((await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: `198.51.101.${10 + i}` })).status);
  assert.deepEqual(codes, [201, 201, 201, 429, 429]);
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: "198.51.102.10" })).status, 201);
});

test("name creation: a warning line is logged when the weekly cap passes 75%", async () => {
  const w = await makeWorld({ limits: { nameGlobalPerWeek: 4, nameGlobalPerDay: 100, namePerIpPerDay: 100, namePerNetPerDay: 100 } });
  for (let i = 0; i < 4; i++) await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: `198.51.${110 + i}.9` });
  assert.ok(w.logs.some((l) => l.includes("cap_warning")));
});

// ---- should-fix: cheap lookup ----

test("lookup: a malformed id costs no storage call, a good one costs one read and no write", async () => {
  const w = await makeWorld();
  const id = w.installId();
  await w.call("POST", "/v1/name", { body: { install_id: id } });
  const r0 = w.kv.reads, w0 = w.kv.writes;
  for (const bad of ["short", "x".repeat(65), "has space in it 0000000000", "%00"]) {
    assert.equal((await w.call("GET", `/v1/lookup/${bad}`)).status, 404);
  }
  assert.equal(w.kv.reads, r0);
  assert.equal(w.kv.writes, w0);
  assert.equal((await w.call("GET", `/v1/lookup/${id}`)).status, 200);
  assert.equal(w.kv.reads, r0 + 1);
  assert.equal(w.kv.writes, w0);
});

// ---- review item 13: the clock is required ----

test("token: verifyToken without a clock does not accept anything", async () => {
  const v = JSON.parse((await import("node:fs")).readFileSync(new URL("../test-vector.json", import.meta.url), "utf8"));
  const r = await verifyToken(v.token, TEST_PUBLIC, { installId: v.install_id, purpose: "reset" });
  assert.equal(r.ok, false);
  assert.equal(r.reason, "no_clock");
});
