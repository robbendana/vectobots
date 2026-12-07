// Name book kept in KV. What is stored per name (and nothing else):
//   n:<name>     {h: hash of the secret, ih: hash of install id, c: created, s: last seen, p: short hash of the ip}
//   i:<ih>       {name}  or  {revoked:true}   (one name per install id)
// No email, no raw IP, no raw install id, no raw secret. The only record of the
// address itself is the DNS record (that is the whole point of the service).
import { sha256Hex, toB64u, hashSecret } from "./crypto.js";
import { generateLabel } from "./names.js";

export const installHash = (installId) => sha256Hex("install:" + installId);
export const ipShort = async (ip) => (await sha256Hex("ip:" + ip)).slice(0, 16);

export async function getByName(kv, name) {
  const raw = await kv.get(`n:${name}`);
  return raw ? JSON.parse(raw) : null;
}

export async function getByInstall(kv, ih) {
  const raw = await kv.get(`i:${ih}`);
  return raw ? JSON.parse(raw) : null;
}

const putName = (kv, name, rec) =>
  kv.put(`n:${name}`, JSON.stringify(rec), { metadata: { s: rec.s } });

// Returns {name, secret} or throws Error("name_space_busy") / the dns error (after rollback).
export async function createName({ kv, dns, randomBytes, now }, installId, ip) {
  const ih = await installHash(installId);
  let name = null;
  for (let i = 0; i < 8 && !name; i++) {
    const candidate = generateLabel(randomBytes);
    // Skip names in use, in quarantine (q:, 30 days after a release) or banned for good (x:).
    const taken = (await kv.get(`n:${candidate}`)) || (await kv.get(`q:${candidate}`)) || (await kv.get(`x:${candidate}`));
    if (!taken) name = candidate;
  }
  if (!name) throw new Error("name_space_busy");
  const secret = toB64u(randomBytes(32));
  const t = now();
  await putName(kv, name, { h: await hashSecret(secret), ih, c: t, s: t, p: await ipShort(ip) });
  await kv.put(`i:${ih}`, JSON.stringify({ name }));
  try {
    await dns.upsert(name, ip);
  } catch (e) {
    await kv.delete(`n:${name}`);
    await kv.delete(`i:${ih}`);
    throw e;
  }
  return { name, secret };
}

// Update last seen and (only if it changed) point this one record at a new address.
export async function checkIn({ kv, dns, now }, name, rec, ip) {
  const p = await ipShort(ip);
  if (p !== rec.p) await dns.upsert(name, ip); // touches only <name>.<domain>
  await putName(kv, name, { ...rec, s: now(), p });
}

export const QUARANTINE_DAYS = 30;

// Take a name down. A name is never handed to a new install right away:
//   ban=true   revoked (phishing): the name is banned for good (x:) and so is the install id.
//   ban=false  released: the name rests in quarantine (q:) for quarantineDays, then may be reused.
// Old bookmarks and reports must not land on a new owner in the meantime.
export async function revokeName({ kv, dns }, name, ban = true, quarantineDays = QUARANTINE_DAYS) {
  const rec = await getByName(kv, name);
  if (!rec) return false;
  await dns.remove(name);
  if (ban) {
    await kv.put(`x:${name}`, "1"); // no expiry
    await kv.put(`i:${rec.ih}`, JSON.stringify({ revoked: true }));
  } else {
    await kv.put(`q:${name}`, "1", { expirationTtl: Math.max(60, Math.round(quarantineDays * 86400)) });
    await kv.delete(`i:${rec.ih}`);
  }
  await kv.delete(`n:${name}`);
  return true;
}

// Release names that have not checked in for staleDays. Returns how many were released.
export async function release_stale({ kv, dns, now, log }, staleDays = 90, maxReleases = 100, quarantineDays = QUARANTINE_DAYS) {
  const cutoff = now() - staleDays * 86400 * 1000;
  let cursor;
  let released = 0;
  do {
    const page = await kv.list({ prefix: "n:", cursor });
    for (const k of page.keys) {
      if (released >= maxReleases) return released;
      let s = k.metadata && k.metadata.s;
      if (s === undefined) {
        const rec = await getByName(kv, k.name.slice(2));
        s = rec ? rec.s : undefined;
      }
      if (s === undefined || s > cutoff) continue;
      const name = k.name.slice(2);
      try {
        // A stale name frees its install id, so that server can ask for a new name later.
        if (await revokeName({ kv, dns }, name, false, quarantineDays)) {
          released++;
          if (log) log("released", { name });
        }
      } catch {
        if (log) log("release_failed", { name }); // DNS error: try again tomorrow
      }
    }
    cursor = page.list_complete ? undefined : page.cursor;
  } while (cursor);
  return released;
}
