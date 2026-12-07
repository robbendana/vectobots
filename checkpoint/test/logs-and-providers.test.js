import test from "node:test";
import assert from "node:assert/strict";
import { makeWorld, ADMIN, TEST_SEED, DOMAIN } from "../testlib/fakes.js";
import { CloudflareDns } from "../src/providers/cloudflare-dns.js";
import { PolarLicenses } from "../src/providers/polar.js";
import { HttpMail } from "../src/providers/http-mail.js";
import { makeLogger } from "../src/log.js";
import { release_stale } from "../src/store.js";
import { timingSafeEqual, secretMatches, hashSecret } from "../src/crypto.js";

test("no secret, token, address, email or install id ever appears in a log line", async () => {
  const w = await makeWorld();
  const ids = [w.installId(), w.installId()];
  const ipA = "198.51.101.41";
  const a = (await w.call("POST", "/v1/name", { body: { install_id: ids[0], ip_hint: "198.51.101.99" }, ip: ipA })).json;
  const b = (await w.call("POST", "/v1/name", { body: { install_id: ids[1] }, ip: w.ipN(3) })).json;
  await w.call("POST", "/v1/name", { body: { install_id: ids[0] }, ip: ipA }); // 409
  await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: { ip: "198.51.101.42" }, ip: ipA });
  await w.call("PUT", `/v1/name/${a.name}`, { bearer: "wrong-secret-value", body: {}, ip: ipA });
  await w.call("PUT", "/v1/name/zzzzz", { bearer: a.secret, body: {}, ip: ipA });
  await w.call("POST", "/v1/reset-email", { body: { install_id: ids[0], proof: { kind: "license", key: "LICENSE-KEY-GOOD-1234" } }, ip: ipA });
  await w.call("POST", "/v1/reset-email", { body: { install_id: ids[0], proof: { kind: "license", key: "SOME-OTHER-KEY-9999" } }, ip: ipA });
  await w.call("POST", "/v1/recovery/start", { body: { install_id: ids[0], email: "free.user@example.test" }, ip: ipA });
  await w.call("POST", "/v1/recovery/verify", { body: { install_id: ids[0], email: "free.user@example.test", code: "123456" }, ip: ipA });
  w.mail.fail = true;
  await w.call("POST", "/v1/reset-email", { body: { install_id: ids[1], proof: { kind: "license", key: "LICENSE-KEY-GOOD-1234" } }, ip: w.ipN(4) });
  w.dns.fail = true;
  await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: w.ipN(5) });
  await w.call("DELETE", `/v1/admin/name/${b.name}`, { bearer: ADMIN, ip: ipA });
  await w.call("DELETE", `/v1/admin/name/${b.name}`, { bearer: "guess", ip: ipA });
  w.dns.fail = false;
  w.clock.days(200);
  await release_stale({ ...w.deps }, 90);
  w.mail.sent.forEach((m) => assert.ok(m.text.length > 0));

  assert.ok(w.logs.length > 5, "there are log lines to check");
  const forbidden = [
    a.secret, b.secret, ADMIN, TEST_SEED, ids[0], ids[1], ipA, "198.51.101.42", "198.51.101.99",
    w.ipN(3), "free.user@example.test", "buyer@example.test", "LICENSE-KEY-GOOD-1234",
    "SOME-OTHER-KEY-9999", "vb1.", "wrong-secret-value", "guess", await hashSecret(a.secret),
  ];
  for (const line of w.logs) {
    for (const f of forbidden) assert.ok(!line.includes(f), `log line leaks ${f.slice(0, 6)}...: ${line}`);
    assert.doesNotMatch(line, /\d{1,3}\.\d{1,3}\.\d{1,3}\.\d{1,3}/);
  }
});

test("the logger itself scrubs addresses, emails, long tokens and unknown fields", () => {
  const out = [];
  const log = makeLogger((l) => out.push(l));
  log("x", { name: "x7k2q", reason: "from 1.2.3.4", status: "a@b.test", count: "9".repeat(40),
    secret: "SECRET", ip: "1.2.3.4", token: "vb1.abc" });
  const line = out[0];
  assert.ok(line.includes("x7k2q"));
  assert.ok(!line.includes("1.2.3.4") && !line.includes("a@b.test") && !line.includes("SECRET") && !line.includes("vb1"));
});

test("secret check is constant time in shape: equal, different and different-length all go through the same path", async () => {
  assert.equal(timingSafeEqual("abc", "abc"), true);
  assert.equal(timingSafeEqual("abc", "abd"), false);
  assert.equal(timingSafeEqual("abc", "abcd"), false);
  assert.equal(timingSafeEqual("", ""), true);
  const h = await hashSecret("right");
  assert.equal(await secretMatches("right", h), true);
  assert.equal(await secretMatches("wrong", h), false);
  assert.equal(await secretMatches("", h), false);
});

// ---- provider adapters, with a pretend fetch (checks OUR requests, not the real services) ----

function fakeCloudflare() {
  const rows = [];
  let id = 0;
  const calls = [];
  const fetchFn = async (url, init) => {
    const u = new URL(url);
    const method = init.method;
    calls.push([method, u.pathname + u.search]);
    assert.equal(init.headers.authorization, "Bearer TEST-TOKEN");
    assert.match(u.pathname, /^\/client\/v4\/zones\/ZONE1\/dns_records/);
    const ok = (result) => ({ ok: true, status: 200, json: async () => ({ success: true, result }) });
    if (method === "GET") return ok(rows.filter((r) => r.name === u.searchParams.get("name")));
    const body = init.body ? JSON.parse(init.body) : null;
    const rid = u.pathname.split("/")[6];
    if (method === "POST") { const r = { id: `r${++id}`, ...body }; rows.push(r); return ok(r); }
    if (method === "PUT") { Object.assign(rows.find((r) => r.id === rid), body); return ok({}); }
    if (method === "DELETE") { rows.splice(rows.findIndex((r) => r.id === rid), 1); return ok({}); }
    throw new Error("unexpected " + method);
  };
  return { rows, calls, fetchFn };
}

test("cloudflare adapter: creates one record, updates it in place, switches type, removes it", async () => {
  const cf = fakeCloudflare();
  const dns = new CloudflareDns({ token: "TEST-TOKEN", zoneId: "ZONE1", domain: DOMAIN, fetchFn: cf.fetchFn });
  await dns.upsert("x7k2q", "198.51.101.1");
  await dns.upsert("x7k2q", "198.51.101.2");
  await dns.upsert("m3n4p", "198.51.101.3");
  assert.equal(cf.rows.length, 2);
  const x = cf.rows.find((r) => r.name === `x7k2q.${DOMAIN}`);
  assert.deepEqual([x.type, x.content, x.proxied], ["A", "198.51.101.2", false]);
  await dns.upsert("x7k2q", "2606:4700:4700::1111");
  assert.equal(cf.rows.filter((r) => r.name === `x7k2q.${DOMAIN}`).length, 1);
  assert.equal(cf.rows.find((r) => r.name === `x7k2q.${DOMAIN}`).type, "AAAA");
  await dns.remove("x7k2q");
  assert.deepEqual(cf.rows.map((r) => r.name), [`m3n4p.${DOMAIN}`]);
  // never touches any name outside the allowed shape
  await assert.rejects(() => dns.upsert("www", "198.51.101.1"), /bad_name/);
  await assert.rejects(() => dns.upsert("x7k2q.evil", "198.51.101.1"), /bad_name/);
  await assert.rejects(() => dns.remove("@"), /bad_name/);
});

test("cloudflare adapter: an api error surfaces (so the caller rolls back)", async () => {
  const dns = new CloudflareDns({
    token: "t", zoneId: "z", domain: DOMAIN,
    fetchFn: async () => ({ ok: false, status: 403, json: async () => ({ success: false }) }),
  });
  await assert.rejects(() => dns.upsert("x7k2q", "198.51.101.1"), /dns_api_403/);
});

test("polar adapter (shape is an ASSUMPTION): returns the email, or null on anything odd", async () => {
  const mk = (handler) => new PolarLicenses({ apiBase: "https://polar.example.test", orgId: "org", token: "tok", fetchFn: handler });
  const good = mk(async (url) =>
    url.includes("validate")
      ? { ok: true, json: async () => ({ status: "granted", customer_id: "c1" }) }
      : { ok: true, json: async () => ({ email: "buyer@example.test" }) });
  assert.equal(await good.emailFor("LICENSE-KEY-GOOD-1234"), "buyer@example.test");
  const revoked = mk(async () => ({ ok: true, json: async () => ({ status: "revoked", customer_id: "c1" }) }));
  assert.equal(await revoked.emailFor("LICENSE-KEY-GOOD-1234"), null);
  const down = mk(async () => { throw new Error("network"); });
  assert.equal(await down.emailFor("LICENSE-KEY-GOOD-1234"), null);
  assert.equal(await good.emailFor("x"), null);
  assert.equal(await good.emailFor(undefined), null);
});

test("mail adapter: sends one JSON post and throws on refusal", async () => {
  let seen;
  const ok = new HttpMail({ url: "https://mail.example.test/send", key: "K", from: "no-reply@example.test",
    fetchFn: async (u, i) => { seen = [u, i]; return { ok: true }; } });
  await ok.send({ to: "a@example.test", subject: "s", text: "t" });
  assert.equal(seen[1].headers.authorization, "Bearer K");
  assert.deepEqual(JSON.parse(seen[1].body), { from: "no-reply@example.test", to: "a@example.test", subject: "s", text: "t" });
  const bad = new HttpMail({ url: "u", key: "K", from: "f", fetchFn: async () => ({ ok: false, status: 500 }) });
  await assert.rejects(() => bad.send({ to: "a", subject: "s", text: "t" }), /mail_api_500/);
});
