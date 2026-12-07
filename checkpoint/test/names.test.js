import test from "node:test";
import assert from "node:assert/strict";
import { makeWorld, seededRandom, DOMAIN } from "../testlib/fakes.js";
import { generateLabel, isValidLabel, NAME_RE } from "../src/names.js";
import { isPublicIp } from "../src/ip.js";
import { sha256Hex } from "../src/crypto.js";

test("labels: 5 characters, no vowels, no look-alikes, first is a letter", () => {
  const rnd = seededRandom(42);
  const seen = new Set();
  for (let i = 0; i < 3000; i++) {
    const s = generateLabel(rnd);
    assert.equal(s.length, 5);
    assert.match(s, NAME_RE);
    assert.doesNotMatch(s, /[aeiouylL01]/);
    seen.add(s);
  }
  assert.ok(seen.size > 2990, "almost no repeats in 3000 draws");
  assert.ok(!isValidLabel("ab123") && !isValidLabel("x7k2") && !isValidLabel("X7K2Q") && !isValidLabel("x7k2qq"));
});

test("create: returns name and one-time secret, writes ONE dns record to the asking ip", async () => {
  const w = await makeWorld();
  const id = w.installId();
  const r = await w.call("POST", "/v1/name", { body: { install_id: id, ip_hint: w.ipN(10) }, ip: w.ipN(10) });
  assert.equal(r.status, 201);
  assert.match(r.json.name, NAME_RE);
  assert.equal(r.json.host, `${r.json.name}.${DOMAIN}`);
  assert.ok(r.json.secret.length >= 40);
  assert.equal(w.dns.records.size, 1);
  assert.equal(w.dns.records.get(r.json.name).ip, w.ipN(10));
  assert.deepEqual(w.dns.records.get(r.json.name).type, "A");
});

test("create: names are unique, a collision is retried", async () => {
  // The first 10 name draws (two names) both give "ccccc"; later draws are random.
  let nameDraws = 0;
  const randomBytes = (n) => {
    if (n === 16 && nameDraws < 10) { nameDraws++; return new Uint8Array(16).fill(1); }
    return crypto.getRandomValues(new Uint8Array(n));
  };
  const w = await makeWorld({ randomBytes });
  const a = await w.call("POST", "/v1/name", { body: { install_id: w.installId() } });
  const b = await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: w.ipN(2) });
  assert.equal(a.json.name, "ccccc");
  assert.equal(b.status, 201);
  assert.notEqual(b.json.name, "ccccc");
  assert.equal(w.dns.records.size, 2);
});

test("create: many installs, every name different", async () => {
  const w = await makeWorld({ limits: { namePerIpPerDay: 1000, nameGlobalPerWeek: 1000, nameGlobalPerDay: 1000, namePerNetPerDay: 1000 } });
  const names = new Set();
  for (let i = 0; i < 120; i++) {
    const r = await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: w.ipN(1 + (i % 200)) });
    assert.equal(r.status, 201);
    names.add(r.json.name);
  }
  assert.equal(names.size, 120);
  assert.equal(w.dns.records.size, 120);
});

test("create: a name that is already taken is skipped", async () => {
  const w = await makeWorld({ randomBytes: seededRandom(9) });
  const taken = generateLabel(seededRandom(9));
  await w.kv.put(`n:${taken}`, JSON.stringify({ h: "x", ih: "y", c: 0, s: 0, p: "z" }));
  const r = await w.call("POST", "/v1/name", { body: { install_id: w.installId() } });
  assert.equal(r.status, 201);
  assert.notEqual(r.json.name, taken);
});

test("one name per install id: the second ask is refused and never shows a secret", async () => {
  const w = await makeWorld();
  const id = w.installId();
  const a = await w.call("POST", "/v1/name", { body: { install_id: id } });
  const b = await w.call("POST", "/v1/name", { body: { install_id: id } });
  assert.equal(a.status, 201);
  assert.equal(b.status, 409);
  assert.equal(b.json.secret, undefined);
  assert.ok(!b.text.includes(a.json.secret));
  assert.equal(w.dns.records.size, 1);
});

test("bad input is refused: no install id, short id, private address, no address", async () => {
  const w = await makeWorld();
  assert.equal((await w.call("POST", "/v1/name", { body: {} })).status, 400);
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: "short" } })).status, 400);
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: "10.0.0.5" })).status, 400);
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: "127.0.0.1" })).status, 400);
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: "" })).status, 400);
  assert.equal(w.dns.records.size, 0);
  assert.equal((await w.call("POST", "/v1/name", { body: "not an object" })).status, 400);
});

test("ip_hint is only a hint: the record points at the connecting address", async () => {
  const w = await makeWorld();
  const r = await w.call("POST", "/v1/name", {
    body: { install_id: w.installId(), ip_hint: "198.51.101.9" }, ip: w.ipN(77),
  });
  assert.equal(w.dns.records.get(r.json.name).ip, w.ipN(77));
});

test("a failed dns write rolls back: no half-made name, the install can try again", async () => {
  const w = await makeWorld();
  const id = w.installId();
  w.dns.fail = true;
  const bad = await w.call("POST", "/v1/name", { body: { install_id: id } });
  assert.equal(bad.status, 502);
  w.dns.fail = false;
  const ok = await w.call("POST", "/v1/name", { body: { install_id: id } });
  assert.equal(ok.status, 201);
});

test("storage holds only a hash of the secret, hashed ids, no raw ip", async () => {
  const w = await makeWorld();
  const id = w.installId();
  const r = await w.call("POST", "/v1/name", { body: { install_id: id }, ip: w.ipN(50) });
  const dump = w.kv.dump();
  assert.ok(!dump.includes(r.json.secret));
  assert.ok(!dump.includes(id));
  assert.ok(!dump.includes(w.ipN(50)));
  const rec = JSON.parse(await w.kv.get(`n:${r.json.name}`));
  assert.equal(rec.h, await sha256Hex("secret:" + r.json.secret));
  assert.deepEqual(Object.keys(rec).sort(), ["c", "h", "ih", "p", "s"]);
});

test("rate limit: per ip per day", async () => {
  const w = await makeWorld({ limits: { namePerIpPerDay: 3 } });
  const codes = [];
  for (let i = 0; i < 5; i++) codes.push((await w.call("POST", "/v1/name", { body: { install_id: w.installId() } })).status);
  assert.deepEqual(codes, [201, 201, 201, 429, 429]);
  // another address is not affected
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: w.ipN(99) })).status, 201);
  // next day it works again
  w.clock.days(1);
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: w.installId() } })).status, 201);
});

test("rate limit: global weekly cap protects the certificate limit", async () => {
  const w = await makeWorld({ limits: { nameGlobalPerWeek: 4, namePerIpPerDay: 100 } });
  const codes = [];
  for (let i = 0; i < 6; i++) codes.push((await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: w.ipN(i + 1) })).status);
  assert.deepEqual(codes, [201, 201, 201, 201, 503, 503]);
});

test("public address check", () => {
  for (const ip of ["8.8.8.8", "203.0.114.5", "2606:4700:4700::1111"]) assert.ok(isPublicIp(ip), ip);
  for (const ip of ["10.1.1.1", "192.168.1.1", "172.16.0.1", "127.0.0.1", "169.254.1.1", "0.0.0.0",
    "224.0.0.1", "100.64.0.1", "::1", "fe80::1", "2001:db8::1", "999.1.1.1", "01.2.3.4", "abc", ""]) {
    assert.ok(!isPublicIp(ip), ip);
  }
});
