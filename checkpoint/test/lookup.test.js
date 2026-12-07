import test from "node:test";
import assert from "node:assert/strict";
import { makeWorld, ADMIN, DOMAIN, SETUP_ORIGIN } from "../testlib/fakes.js";

test("lookup: returns the name for a known install id, and never the secret", async () => {
  const w = await makeWorld();
  const id = w.installId();
  const a = (await w.call("POST", "/v1/name", { body: { install_id: id } })).json;
  const r = await w.call("GET", `/v1/lookup/${id}`, { ip: w.ipN(9) });
  assert.equal(r.status, 200);
  assert.deepEqual(r.json, { name: a.name, host: `${a.name}.${DOMAIN}` });
  assert.ok(!r.text.includes(a.secret));
  assert.equal(r.json.secret, undefined);
});

test("lookup: unknown, malformed, too short and revoked all give the same 404", async () => {
  const w = await makeWorld();
  const id = w.installId();
  const a = (await w.call("POST", "/v1/name", { body: { install_id: id } })).json;
  const unknown = await w.call("GET", "/v1/lookup/never-registered-0000000000");
  const short = await w.call("GET", "/v1/lookup/short-id-1234567890"); // 20 chars, under 128 bits
  const weird = await w.call("GET", "/v1/lookup/%00%2e%2e");
  await w.call("DELETE", `/v1/admin/name/${a.name}`, { bearer: ADMIN });
  const revoked = await w.call("GET", `/v1/lookup/${id}`);
  for (const r of [unknown, short, weird, revoked]) {
    assert.equal(r.status, 404);
    assert.equal(r.text, unknown.text);
  }
});

test("lookup: ids under 128 bits are refused at creation too", async () => {
  const w = await makeWorld();
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: "a".repeat(21) } })).status, 400);
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: "a".repeat(22) } })).status, 201);
});

test("lookup: stored by hash only, so the raw id is not in storage", async () => {
  const w = await makeWorld();
  const id = w.installId();
  await w.call("POST", "/v1/name", { body: { install_id: id } });
  assert.ok(!w.kv.dump().includes(id));
});

test("lookup: rate limited per address, other addresses unaffected, resets next hour", async () => {
  const w = await makeWorld({ limits: { lookupPerIpPerHour: 3 } });
  const id = w.installId();
  await w.call("POST", "/v1/name", { body: { install_id: id } });
  const codes = [];
  for (let i = 0; i < 5; i++) codes.push((await w.call("GET", `/v1/lookup/${id}`, { ip: w.ipN(40) })).status);
  assert.deepEqual(codes, [200, 200, 200, 429, 429]);
  assert.equal((await w.call("GET", `/v1/lookup/${id}`, { ip: w.ipN(41) })).status, 200);
  w.clock.advance(3600 * 1000);
  assert.equal((await w.call("GET", `/v1/lookup/${id}`, { ip: w.ipN(40) })).status, 200);
});

test("lookup: guessing unknown ids counts against the limit too", async () => {
  const w = await makeWorld({ limits: { lookupPerIpPerHour: 2 } });
  const codes = [];
  for (let i = 0; i < 3; i++) codes.push((await w.call("GET", `/v1/lookup/guess-number-${i}-0000000000`)).status);
  assert.deepEqual(codes, [404, 404, 429]);
});

test("lookup: CORS only for the setup page origin", async () => {
  const w = await makeWorld();
  const id = w.installId();
  await w.call("POST", "/v1/name", { body: { install_id: id } });
  const ok = await w.call("GET", `/v1/lookup/${id}`, { headers: { origin: SETUP_ORIGIN } });
  assert.equal(ok.headers.get("access-control-allow-origin"), SETUP_ORIGIN);
  const evil = await w.call("GET", `/v1/lookup/${id}`, { headers: { origin: "https://evil.example.test" } });
  assert.equal(evil.headers.get("access-control-allow-origin"), null);
  const pre = await w.call("OPTIONS", `/v1/lookup/${id}`, { headers: { origin: SETUP_ORIGIN } });
  assert.match(pre.headers.get("access-control-allow-methods"), /GET/);
});
