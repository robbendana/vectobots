// Fakes for tests: no network, no Cloudflare, no email service, no Polar.
import { createApp } from "../src/app.js";
import { limitsFrom } from "../src/config.js";
import { toB64u } from "../src/crypto.js";
import { makeLogger } from "../src/log.js";
import { isValidLabel } from "../src/names.js";
import { recordType } from "../src/ip.js";
import { publicKeyFromSeed } from "../src/token.js";

// A fixed TEST-ONLY key (32 bytes of 7). It signs nothing real.
export const TEST_SEED = toB64u(new Uint8Array(32).fill(7));
export const TEST_PUBLIC = await publicKeyFromSeed(TEST_SEED);
export const ADMIN = "test-admin-secret-0123456789abcdef";
export const DOMAIN = "customers.example.test";
export const SETUP_ORIGIN = "https://setup.example.test";

export class Clock {
  constructor(t = Date.UTC(2026, 0, 1)) { this.t = t; }
  now = () => this.t;
  advance(ms) { this.t += ms; }
  days(d) { this.t += d * 86400 * 1000; }
}

export class FakeKV {
  constructor(clock) { this.clock = clock; this.m = new Map(); this.reads = 0; this.writes = 0; }
  #live(k) {
    const e = this.m.get(k);
    if (!e) return null;
    if (e.exp && e.exp <= this.clock.now()) { this.m.delete(k); return null; }
    return e;
  }
  async get(k) { this.reads++; return this.#live(k)?.value ?? null; }
  async put(k, value, opts = {}) {
    this.writes++;
    this.m.set(k, {
      value: String(value),
      metadata: opts.metadata,
      exp: opts.expirationTtl ? this.clock.now() + opts.expirationTtl * 1000 : 0,
    });
  }
  async delete(k) { this.m.delete(k); }
  async list({ prefix = "", cursor } = {}) {
    // The cursor is the last key given, so deleting while paging is safe (like real KV).
    const keys = [...this.m.keys()].filter((k) => k.startsWith(prefix) && this.#live(k) && (!cursor || k > cursor)).sort();
    const slice = keys.slice(0, 3); // tiny pages so paging is exercised
    const more = keys.length > 3;
    return {
      keys: slice.map((name) => ({ name, metadata: this.m.get(name).metadata })),
      list_complete: !more,
      cursor: more ? slice[slice.length - 1] : undefined,
    };
  }
  dump() { return JSON.stringify([...this.m.entries()]); }
}

export class FakeDns {
  constructor() { this.records = new Map(); this.calls = []; this.fail = false; }
  async upsert(name, ip) {
    this.calls.push(["upsert", name]);
    if (!isValidLabel(name)) throw new Error("bad_name");
    if (this.fail) throw new Error("dns_down");
    this.records.set(name, { type: recordType(ip), ip });
  }
  async remove(name) {
    this.calls.push(["remove", name]);
    if (this.fail) throw new Error("dns_down");
    this.records.delete(name);
  }
}

export class FakeLicenses {
  constructor(map = {}) { this.map = map; this.asked = []; }
  async emailFor(key) { this.asked.push(key); return this.map[key] ?? null; }
}

export class FakeMail {
  constructor() { this.sent = []; this.fail = false; }
  async send(m) {
    if (this.fail) throw new Error("mail_down");
    this.sent.push(m);
  }
}

// Seeded, repeatable "random" so name tests can force a collision when they want to.
export function seededRandom(seed = 1) {
  let s = seed >>> 0;
  return (n) => {
    const out = new Uint8Array(n);
    for (let i = 0; i < n; i++) {
      s = (Math.imul(s, 1664525) + 1013904223) >>> 0;
      out[i] = s >>> 24;
    }
    return out;
  };
}

export async function makeWorld(overrides = {}) {
  const clock = new Clock();
  const kv = new FakeKV(clock);
  const dns = new FakeDns();
  const licenses = new FakeLicenses({ "LICENSE-KEY-GOOD-1234": "buyer@example.test" });
  const mail = new FakeMail();
  const logs = [];
  const deps = {
    kv, dns, licenses, mail,
    now: clock.now,
    randomBytes: overrides.randomBytes || ((n) => crypto.getRandomValues(new Uint8Array(n))),
    log: makeLogger((l) => logs.push(l)),
    config: {
      customerDomain: DOMAIN,
      setupOrigin: SETUP_ORIGIN,
      productName: "TestBots",
      adminSecret: ADMIN,
      signingSeed: TEST_SEED,
      publicKey: TEST_PUBLIC,
      staleDays: 90,
      maxReleasesPerRun: 100,
      resetMinutes: 30,
      resetEmailEnabled: overrides.resetEmailEnabled ?? true, // tests turn the flag on
      quarantineDays: 30,
      limits: { ...limitsFrom(), ...(overrides.limits || {}) },
    },
  };
  const app = createApp(deps);
  const pending = [];
  const ctx = { waitUntil: (p) => pending.push(p) };
  const flush = async () => { await Promise.all(pending.splice(0)); };

  async function call(method, path, { body, ip = "203.0.114.10", bearer, headers = {} } = {}) {
    const h = { ...headers };
    if (ip) h["cf-connecting-ip"] = ip;
    if (bearer) h.authorization = `Bearer ${bearer}`;
    if (body !== undefined) h["content-type"] = "application/json";
    const res = await app.handle(
      new Request("https://checkpoint.example.test" + path, {
        method, headers: h, body: body === undefined ? undefined : JSON.stringify(body),
      }),
      ctx,
    );
    const text = await res.text();
    await flush();
    let json = null;
    try { json = JSON.parse(text); } catch { /* not json */ }
    return { status: res.status, json, text, headers: res.headers };
  }

  let n = 0;
  const installId = () => `install-${String(++n).padStart(8, "0")}-abcdefgh`;
  const ipN = (i) => `203.0.114.${i}`; // 203.0.113.x is a documentation range, so we use 114
  return { clock, kv, dns, licenses, mail, logs, deps, app, call, flush, installId, ipN };
}
