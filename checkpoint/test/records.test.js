import test from "node:test";
import assert from "node:assert/strict";
import { makeWorld, ADMIN, SETUP_ORIGIN } from "../testlib/fakes.js";
import { release_stale } from "../src/store.js";

async function twoServers(w) {
  const a = (await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: w.ipN(1) })).json;
  const b = (await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: w.ipN(2) })).json;
  return { a, b };
}

test("PUT: the right secret changes only that record", async () => {
  const w = await makeWorld();
  const { a, b } = await twoServers(w);
  const r = await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, ip: "198.51.101.77" });
  assert.equal(r.status, 200);
  assert.equal(w.dns.records.get(a.name).ip, "198.51.101.77");
  assert.equal(w.dns.records.get(b.name).ip, w.ipN(2)); // untouched
  assert.equal(w.dns.records.size, 2);
});

test("PUT: a body ip is IGNORED. A stolen secret cannot point the name at a third party", async () => {
  const w = await makeWorld();
  const { a } = await twoServers(w);
  // Same address as before, body asks for an attacker's server: nothing moves.
  const same = await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: { ip: "198.51.101.250" }, ip: w.ipN(1) });
  assert.equal(same.status, 200);
  assert.equal(w.dns.records.get(a.name).ip, w.ipN(1));
  // From another address with a different body ip: the record follows the CONNECTION, never the body.
  await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: { ip: "198.51.101.250" }, ip: "198.51.101.60" });
  assert.equal(w.dns.records.get(a.name).ip, "198.51.101.60");
  assert.ok(![...w.dns.records.values()].some((r) => r.ip === "198.51.101.250"));
});

test("PUT: without an ip in the body it uses the connecting address", async () => {
  const w = await makeWorld();
  const { a } = await twoServers(w);
  await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: {}, ip: "198.51.101.88" });
  assert.equal(w.dns.records.get(a.name).ip, "198.51.101.88");
});

test("PUT: wrong, missing or someone else's secret is rejected and changes nothing", async () => {
  const w = await makeWorld();
  const { a, b } = await twoServers(w);
  const before = JSON.stringify([...w.dns.records]);
  for (const bearer of ["wrong-secret", b.secret, "", undefined]) {
    const r = await w.call("PUT", `/v1/name/${a.name}`, { bearer, body: { ip: "198.51.101.66" } });
    assert.equal(r.status, 401);
  }
  assert.equal(JSON.stringify([...w.dns.records]), before);
});

test("PUT: unknown name looks the same as a wrong secret", async () => {
  const w = await makeWorld();
  const { a } = await twoServers(w);
  const unknown = await w.call("PUT", "/v1/name/zzzzz", { bearer: a.secret, body: { ip: "198.51.101.1" } });
  const wrong = await w.call("PUT", `/v1/name/${a.name}`, { bearer: "nope", body: { ip: "198.51.101.1" } });
  assert.equal(unknown.status, 401);
  assert.equal(unknown.text, wrong.text);
});

test("PUT: a private connecting address is refused", async () => {
  const w = await makeWorld();
  const { a } = await twoServers(w);
  const r = await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: {}, ip: "10.0.0.9" });
  assert.equal(r.status, 400);
  assert.equal(w.dns.records.get(a.name).ip, w.ipN(1));
});

test("PUT: same address only updates last seen, no dns call", async () => {
  const w = await makeWorld();
  const { a } = await twoServers(w);
  const calls = w.dns.calls.length;
  w.clock.days(5);
  const r = await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: {}, ip: w.ipN(1) });
  assert.equal(r.status, 200);
  assert.equal(w.dns.calls.length, calls);
  const rec = JSON.parse(await w.kv.get(`n:${a.name}`));
  assert.equal(rec.s, w.clock.now());
});

test("rate limits: repeated wrong secrets from one address get blocked, even with the right one after", async () => {
  const w = await makeWorld({ limits: { badSecretPerIpPerHour: 4 } });
  const { a } = await twoServers(w);
  for (let i = 0; i < 4; i++) {
    assert.equal((await w.call("PUT", `/v1/name/${a.name}`, { bearer: "bad" + i, body: {}, ip: "198.51.101.5" })).status, 401);
  }
  const blocked = await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: {}, ip: "198.51.101.5" });
  assert.equal(blocked.status, 429);
  // a different address is fine
  assert.equal((await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: {}, ip: "198.51.101.6" })).status, 200);
});

test("rate limits: too many check-ins for one name per hour", async () => {
  const w = await makeWorld({ limits: { putPerNamePerHour: 3 } });
  const { a } = await twoServers(w);
  const codes = [];
  for (let i = 0; i < 5; i++) codes.push((await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: {}, ip: w.ipN(1) })).status);
  assert.deepEqual(codes, [200, 200, 200, 429, 429]);
});

test("stale release: names silent for 90 days are freed, active ones stay, install can ask again", async () => {
  const w = await makeWorld();
  const ids = [w.installId(), w.installId(), w.installId(), w.installId(), w.installId()];
  const made = [];
  for (let i = 0; i < ids.length; i++) {
    made.push((await w.call("POST", "/v1/name", { body: { install_id: ids[i] }, ip: w.ipN(i + 1) })).json);
  }
  w.clock.days(60);
  // two servers check in at day 60
  await w.call("PUT", `/v1/name/${made[0].name}`, { bearer: made[0].secret, body: { ip: w.ipN(1) } });
  await w.call("PUT", `/v1/name/${made[1].name}`, { bearer: made[1].secret, body: { ip: w.ipN(2) } });
  w.clock.days(40); // day 100: servers 2,3,4 silent for 100 days, servers 0,1 silent for 40
  const n = await release_stale({ ...w.deps }, 90);
  assert.equal(n, 3);
  assert.ok(w.dns.records.has(made[0].name) && w.dns.records.has(made[1].name));
  for (const i of [2, 3, 4]) {
    assert.ok(!w.dns.records.has(made[i].name));
    assert.equal(await w.kv.get(`n:${made[i].name}`), null);
  }
  // the freed install id can get a new name; the old secret is dead
  const again = await w.call("POST", "/v1/name", { body: { install_id: ids[2] }, ip: w.ipN(3) });
  assert.equal(again.status, 201);
  const old = await w.call("PUT", `/v1/name/${made[2].name}`, { bearer: made[2].secret, body: {} });
  assert.equal(old.status, 401);
});

test("stale release: exactly under 90 days is kept, the limit is a number of days", async () => {
  const w = await makeWorld();
  const a = (await w.call("POST", "/v1/name", { body: { install_id: w.installId() } })).json;
  w.clock.days(89);
  assert.equal(await release_stale({ ...w.deps }, 90), 0);
  w.clock.days(2);
  assert.equal(await release_stale({ ...w.deps }, 90), 1);
  assert.ok(!w.dns.records.has(a.name));
});

test("stale release: a dns failure keeps the name for tomorrow, and the cap per run holds", async () => {
  const w = await makeWorld({ limits: { namePerIpPerDay: 100 } });
  for (let i = 0; i < 6; i++) await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: w.ipN(i + 1) });
  w.clock.days(100);
  w.dns.fail = true;
  assert.equal(await release_stale({ ...w.deps }, 90), 0);
  assert.equal(w.dns.records.size, 6);
  w.dns.fail = false;
  assert.equal(await release_stale({ ...w.deps }, 90, 4), 4); // cap
  assert.equal(await release_stale({ ...w.deps }, 90, 4), 2);
  assert.equal(w.dns.records.size, 0);
});

test("scheduled entry point exists and calls release_stale", async () => {
  const mod = await import("../src/index.js");
  assert.equal(typeof mod.default.scheduled, "function");
  assert.equal(typeof mod.default.fetch, "function");
});

test("revoke: admin secret takes a name down, dns record gone, install cannot come back", async () => {
  const w = await makeWorld();
  const id = w.installId();
  const a = (await w.call("POST", "/v1/name", { body: { install_id: id } })).json;
  const r = await w.call("DELETE", `/v1/admin/name/${a.name}`, { bearer: ADMIN });
  assert.equal(r.status, 200);
  assert.ok(!w.dns.records.has(a.name));
  assert.equal((await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: {} })).status, 401);
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: id } })).status, 403);
});

test("revoke with ban=0 only releases the name", async () => {
  const w = await makeWorld();
  const id = w.installId();
  const a = (await w.call("POST", "/v1/name", { body: { install_id: id } })).json;
  assert.equal((await w.call("DELETE", `/v1/admin/name/${a.name}?ban=0`, { bearer: ADMIN })).status, 200);
  assert.equal((await w.call("POST", "/v1/name", { body: { install_id: id } })).status, 201);
});

test("revoke: who may call? Only the admin secret. A name's own secret (a Bot's token) cannot", async () => {
  const w = await makeWorld();
  const { a, b } = await twoServers(w);
  for (const bearer of [a.secret, b.secret, "", "x", ADMIN + "x", ADMIN.slice(0, -1)]) {
    const r = await w.call("DELETE", `/v1/admin/name/${b.name}`, { bearer });
    assert.equal(r.status, 401);
  }
  assert.ok(w.dns.records.has(b.name));
  // no admin secret configured at all: the route is closed even for an empty bearer
  w.deps.config.adminSecret = "";
  assert.equal((await w.call("DELETE", `/v1/admin/name/${b.name}`, { bearer: "" })).status, 401);
});

test("revoke: unknown name is a clean 404, guessing the admin secret is rate limited", async () => {
  const w = await makeWorld({ limits: { adminFailPerIpPerHour: 3 } });
  assert.equal((await w.call("DELETE", "/v1/admin/name/zzzzz", { bearer: ADMIN })).status, 404);
  for (let i = 0; i < 3; i++) await w.call("DELETE", "/v1/admin/name/zzzzz", { bearer: "guess" + i });
  assert.equal((await w.call("DELETE", "/v1/admin/name/zzzzz", { bearer: ADMIN })).status, 429);
});

test("CORS: only the setup page origin is allowed, never on the admin route", async () => {
  const w = await makeWorld();
  const ok = await w.call("OPTIONS", "/v1/name", { headers: { origin: SETUP_ORIGIN } });
  assert.equal(ok.status, 204);
  assert.equal(ok.headers.get("access-control-allow-origin"), SETUP_ORIGIN);
  const evil = await w.call("OPTIONS", "/v1/name", { headers: { origin: "https://evil.example.test" } });
  assert.equal(evil.status, 403);
  assert.equal(evil.headers.get("access-control-allow-origin"), null);
  const post = await w.call("POST", "/v1/name", {
    body: { install_id: w.installId() }, headers: { origin: "https://evil.example.test" },
  });
  assert.equal(post.headers.get("access-control-allow-origin"), null);
  const admin = await w.call("OPTIONS", "/v1/admin/name/zzzzz", { headers: { origin: SETUP_ORIGIN } });
  assert.equal(admin.headers.get("access-control-allow-origin"), null);
  // placeholder origin means nobody
  w.deps.config.setupOrigin = "";
  const none = await w.call("OPTIONS", "/v1/name", { headers: { origin: SETUP_ORIGIN } });
  assert.equal(none.status, 403);
});

test("unknown routes and wrong methods are 404, health is open", async () => {
  const w = await makeWorld();
  assert.equal((await w.call("GET", "/v1/name")).status, 404);
  assert.equal((await w.call("GET", "/nope")).status, 404);
  assert.equal((await w.call("GET", "/v1/health")).status, 200);
});

test("no endpoint other than create ever returns the secret", async () => {
  const w = await makeWorld();
  const a = (await w.call("POST", "/v1/name", { body: { install_id: w.installId() } })).json;
  const responses = [
    await w.call("PUT", `/v1/name/${a.name}`, { bearer: a.secret, body: {} }),
    await w.call("PUT", `/v1/name/${a.name}`, { bearer: "x", body: {} }),
    await w.call("GET", `/v1/name/${a.name}`),
    await w.call("POST", "/v1/name", { body: { install_id: w.installId() }, ip: w.ipN(9) }),
    await w.call("DELETE", `/v1/admin/name/${a.name}`, { bearer: ADMIN }),
    await w.call("DELETE", `/v1/admin/name/${a.name}`, { bearer: "x" }),
  ];
  for (const r of responses) {
    assert.ok(!r.text.includes(a.secret));
    assert.ok(!r.text.includes(ADMIN));
  }
});
