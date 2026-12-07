// Fair-use counters kept in KV with an expiry. KV is not atomic, so a burst can
// slip a few extra requests through. That is fine for fair use, not for money.
const MIN_TTL = 60; // KV needs at least 60 seconds

export async function hit(kv, key, limit, windowSec, nowMs) {
  const w = Math.floor(nowMs / 1000 / windowSec);
  const k = `rl:${key}:${w}`;
  const cur = parseInt((await kv.get(k)) ?? "0", 10) || 0;
  if (cur >= limit) return { ok: false, count: cur };
  await kv.put(k, String(cur + 1), { expirationTtl: Math.max(MIN_TTL, windowSec * 2) });
  return { ok: true, count: cur + 1 };
}

export async function isOver(kv, key, limit, windowSec, nowMs) {
  const w = Math.floor(nowMs / 1000 / windowSec);
  const cur = parseInt((await kv.get(`rl:${key}:${w}`)) ?? "0", 10) || 0;
  return cur >= limit;
}

// Counts kept in this worker's memory only (no storage call). Best effort: each worker
// instance counts for itself, and counts vanish when the instance is replaced.
export class MemoryLimiter {
  constructor() { this.m = new Map(); }
  hit(key, limit, windowSec, nowMs) {
    const w = Math.floor(nowMs / 1000 / windowSec);
    const e = this.m.get(key);
    if (!e || e.w !== w) {
      if (this.m.size > 5000) this.m.clear();
      this.m.set(key, { w, n: 1 });
      return true;
    }
    if (e.n >= limit) return false;
    e.n++;
    return true;
  }
}

export const HOUR = 3600;
export const DAY = 86400;
export const WEEK = 7 * 86400;
