// The request handler. Everything outside the handler (storage, DNS, email, license
// lookup, clock, randomness) is passed in, so tests run with fakes and no network.
import { hmacSha256, secretMatches, sha256Hex, timingSafeEqual, toB64u, utf8 } from "./crypto.js";
import { isPublicIp } from "./ip.js";
import { isValidLabel } from "./names.js";
import { DAY, HOUR, WEEK, MemoryLimiter, hit, isOver } from "./ratelimit.js";
import { netKey } from "./ip.js";
import { checkIn, createName, getByInstall, getByName, installHash, revokeName } from "./store.js";
import { PURPOSE_RECOVERY, PURPOSE_RESET, signToken, verifyToken } from "./token.js";
import { pickLang, t } from "./i18n.js";

// An install id must be a random value of at least 128 bits (22 base64url characters
// or more), so it cannot be guessed. Shorter ones are refused everywhere.
const INSTALL_RE = /^[A-Za-z0-9_-]{22,64}$/;
const EMAIL_RE = /^[^\s@]{1,64}@[^\s@]{1,190}\.[^\s@]{2,}$/;
const MAX_BODY = 4096;
const RECOVERY_PROOF_SECONDS = 2 * 365 * 86400;
const CODE_WINDOW_MS = 10 * 60 * 1000;

const SAME_ANSWER = { ok: true }; // reset and recovery start always answer this

export function createApp(deps) {
  const { kv, dns, licenses, mail, now, randomBytes, log, config: cfg } = deps;
  const L = cfg.limits;
  const lookupLimiter = new MemoryLimiter();

  const json = (status, body, extra = {}) =>
    new Response(JSON.stringify(body), {
      status,
      headers: { "content-type": "application/json", "cache-control": "no-store", ...extra },
    });

  function cors(request, path) {
    const origin = request.headers.get("origin");
    if (!origin || !cfg.setupOrigin || origin !== cfg.setupOrigin || path.startsWith("/v1/admin/")) return {};
    return {
      "access-control-allow-origin": origin,
      "access-control-allow-methods": "GET, POST, PUT, OPTIONS",
      "access-control-allow-headers": "authorization, content-type",
      "access-control-max-age": "600",
      vary: "origin",
    };
  }

  async function readJson(request) {
    const len = Number(request.headers.get("content-length") || 0);
    if (len > MAX_BODY) return null;
    const text = await request.text();
    if (text.length > MAX_BODY) return null;
    try {
      const v = JSON.parse(text);
      return v && typeof v === "object" && !Array.isArray(v) ? v : null;
    } catch {
      return null;
    }
  }

  const bearer = (request) => {
    const m = /^Bearer (.{1,200})$/.exec(request.headers.get("authorization") || "");
    return m ? m[1] : null;
  };

  const clientIp = (request) => request.headers.get("cf-connecting-ip") || "";
  const ipKey = async (ip) => (await sha256Hex("ip:" + ip)).slice(0, 16);

  async function seeInstall(installId) {
    const rec = await getByInstall(kv, await installHash(installId));
    return rec && rec.name ? rec : null;
  }

  // ---------- POST /v1/name ----------
  async function postName(request, ip) {
    const body = await readJson(request);
    if (!body || typeof body.install_id !== "string" || !INSTALL_RE.test(body.install_id)) {
      return json(400, { error: "bad_request" });
    }
    if (!isPublicIp(ip)) return json(400, { error: "bad_address" });
    const k = await ipKey(ip);
    if (!(await hit(kv, `name:ip:${k}`, L.namePerIpPerDay, DAY, now())).ok) {
      return json(429, { error: "too_many_requests" });
    }
    if (body.ip_hint && body.ip_hint !== ip) log("ip_hint_differs"); // we always trust the connection
    const existing = await getByInstall(kv, await installHash(body.install_id));
    if (existing && existing.revoked) return json(403, { error: "revoked" });
    if (existing) return json(409, { error: "already_registered" }); // never repeats the secret
    if (!(await hit(kv, `name:net:${await sha256Hex("net:" + netKey(ip))}`, L.namePerNetPerDay, DAY, now())).ok) {
      return json(429, { error: "too_many_requests" });
    }
    if (!(await hit(kv, "name:day", L.nameGlobalPerDay, DAY, now())).ok) {
      log("global_day_cap");
      return json(503, { error: "busy_try_later" });
    }
    const week = await hit(kv, "name:all", L.nameGlobalPerWeek, WEEK, now());
    if (!week.ok) {
      log("global_cap");
      return json(503, { error: "busy_try_later" });
    }
    if (week.count >= Math.ceil(L.nameGlobalPerWeek * 0.75)) log("cap_warning", { count: week.count }); // alert on this
    try {
      const { name, secret } = await createName({ kv, dns, randomBytes, now }, body.install_id, ip);
      log("name_created", { name });
      return json(201, { name, host: `${name}.${cfg.customerDomain}`, secret });
    } catch (e) {
      log("name_failed", { reason: String(e.message) });
      return json(502, { error: "could_not_create" });
    }
  }

  // ---------- GET /v1/lookup/<install_id> ----------
  // The setup page asks "what is my server's name?". Looks up by hash only.
  // Returns the (public) name, never the secret. Unknown, revoked and malformed all give 404.
  // Cheap on purpose: a malformed id costs no storage call at all, the limiter lives in this
  // worker's memory (no KV write per request), and a hit costs exactly one KV read.
  // The memory limiter is best effort per worker instance; put a Cloudflare rate-limit rule
  // in front for a hard limit (README). Ids are 128-bit random, so guessing is not the risk.
  async function getLookup(installId, ip) {
    if (!INSTALL_RE.test(installId)) return json(404, { error: "not_found" });
    if (!lookupLimiter.hit(ip, L.lookupPerIpPerHour, HOUR, now())) {
      return json(429, { error: "too_many_requests" });
    }
    const inst = await seeInstall(installId);
    if (!inst) return json(404, { error: "not_found" });
    return json(200, { name: inst.name, host: `${inst.name}.${cfg.customerDomain}` });
  }

  // ---------- PUT /v1/name/<name> ----------
  async function putName(request, name, ip) {
    const k = await ipKey(ip);
    if (await isOver(kv, `badsecret:${k}`, L.badSecretPerIpPerHour, HOUR, now())) {
      return json(429, { error: "too_many_requests" });
    }
    const presented = bearer(request);
    const rec = isValidLabel(name) ? await getByName(kv, name) : null;
    // Same work and same answer whether the name exists or the secret is wrong.
    const ok = presented ? await secretMatches(presented, rec ? rec.h : "0".repeat(64)) : false;
    if (!rec || !ok) {
      await hit(kv, `badsecret:${k}`, L.badSecretPerIpPerHour, HOUR, now());
      return json(401, { error: "unauthorized" });
    }
    if (!(await hit(kv, `put:${name}`, L.putPerNamePerHour, HOUR, now())).ok) {
      return json(429, { error: "too_many_requests" });
    }
    // Only the address that is asking may be written. A body "ip" is ignored on purpose, so a
    // stolen secret cannot point the name at a third party's server.
    if (!isPublicIp(ip)) return json(400, { error: "bad_address" });
    const newIp = ip;
    try {
      await checkIn({ kv, dns, now }, name, rec, newIp);
    } catch (e) {
      log("checkin_failed", { name, reason: String(e.message) });
      return json(502, { error: "could_not_update" });
    }
    return json(200, { ok: true });
  }

  // ---------- DELETE /v1/admin/name/<name> ----------
  async function deleteAdmin(request, name, ip, url) {
    const k = await ipKey(ip);
    if (await isOver(kv, `adminfail:${k}`, L.adminFailPerIpPerHour, HOUR, now())) {
      return json(429, { error: "too_many_requests" });
    }
    const presented = bearer(request);
    const ok =
      cfg.adminSecret.length >= 20 && presented !== null && timingSafeEqual(presented, cfg.adminSecret);
    if (!ok) {
      await hit(kv, `adminfail:${k}`, L.adminFailPerIpPerHour, HOUR, now());
      return json(401, { error: "unauthorized" });
    }
    if (!isValidLabel(name)) return json(404, { error: "not_found" });
    const ban = url.searchParams.get("ban") !== "0";
    try {
      const done = await revokeName({ kv, dns }, name, ban, cfg.quarantineDays);
      log(done ? "revoked" : "revoke_unknown", { name });
      return done ? json(200, { ok: true }) : json(404, { error: "not_found" });
    } catch (e) {
      log("revoke_failed", { name, reason: String(e.message) });
      return json(502, { error: "could_not_update" });
    }
  }

  // ---------- reset email ----------
  async function sendResetEmail(installId, proof, lang) {
    const inst = await seeInstall(installId);
    if (!inst) return;
    let email = null;
    if (proof && proof.kind === "license" && typeof proof.key === "string") {
      email = await licenses.emailFor(proof.key);
    } else if (proof && proof.kind === "recovery" && typeof proof.token === "string") {
      const v = await verifyToken(proof.token, cfg.publicKey, {
        installId, purpose: PURPOSE_RECOVERY, nowSec: Math.floor(now() / 1000),
      });
      if (v.ok && typeof v.payload.em === "string") email = v.payload.em;
    }
    if (!email || !EMAIL_RE.test(email)) return;
    const iat = Math.floor(now() / 1000);
    const token = await signToken(
      { p: PURPOSE_RESET, sub: installId, jti: toB64u(randomBytes(16)), iat, exp: iat + cfg.resetMinutes * 60 },
      cfg.signingSeed,
    );
    const link = `https://${inst.name}.${cfg.customerDomain}/reset#token=${token}`;
    const vars = { product: cfg.productName, minutes: cfg.resetMinutes, link };
    await mail.send({ to: email, subject: t(lang, "reset_subject", vars), text: t(lang, "reset_body", vars) });
    log("reset_sent");
  }

  async function postResetEmail(request, ip, ctx) {
    const body = await readJson(request);
    if (!body || typeof body.install_id !== "string" || !INSTALL_RE.test(body.install_id) ||
        !body.proof || typeof body.proof !== "object") {
      return json(400, { error: "bad_request" });
    }
    const k = await ipKey(ip);
    const ih = await installHash(body.install_id);
    // Counted on every request, whatever happens next, so a "too many" answer
    // tells nobody whether an email exists.
    const checks = [
      hit(kv, `reset:ip:${k}`, L.resetPerIpPerHour, HOUR, now()),
      hit(kv, `reset:inst:h:${ih}`, L.resetPerInstallPerHour, HOUR, now()),
      hit(kv, `reset:inst:d:${ih}`, L.resetPerInstallPerDay, DAY, now()),
    ];
    if ((await Promise.all(checks)).some((r) => !r.ok)) return json(429, { error: "too_many_requests" });
    // The slow work runs after we answer, so timing does not give the answer away either.
    const work = sendResetEmail(body.install_id, body.proof, pickLang(body.lang)).catch(() => log("reset_failed"));
    ctx.waitUntil(work);
    return json(202, SAME_ANSWER);
  }

  // ---------- recovery email (Free users): prove an address, get a proof ----------
  async function codeFor(installId, email, windowIdx) {
    const key = await crypto.subtle.digest("SHA-256", utf8("recovery-code-v1:" + cfg.signingSeed));
    const mac = await hmacSha256(new Uint8Array(key), `${installId}|${email.toLowerCase()}|${windowIdx}`);
    const n = ((mac[0] << 24) | (mac[1] << 16) | (mac[2] << 8) | mac[3]) >>> 0;
    return String(n % 1000000).padStart(6, "0");
  }

  async function postRecoveryStart(request, ip, ctx) {
    const body = await readJson(request);
    if (!body || typeof body.install_id !== "string" || !INSTALL_RE.test(body.install_id) ||
        typeof body.email !== "string" || !EMAIL_RE.test(body.email) || body.email.length > 254) {
      return json(400, { error: "bad_request" });
    }
    const k = await ipKey(ip);
    const ih = await installHash(body.install_id);
    const r = await Promise.all([
      hit(kv, `rcvstart:ip:${k}`, L.recoveryStartPerIpPerHour, HOUR, now()),
      hit(kv, `rcvstart:inst:${ih}`, L.recoveryStartPerInstallPerDay, DAY, now()),
    ]);
    if (r.some((x) => !x.ok)) return json(429, { error: "too_many_requests" });
    const lang = pickLang(body.lang);
    const work = (async () => {
      if (!(await seeInstall(body.install_id))) return;
      const code = await codeFor(body.install_id, body.email, Math.floor(now() / CODE_WINDOW_MS));
      const vars = { product: cfg.productName, code };
      await mail.send({ to: body.email, subject: t(lang, "code_subject", vars), text: t(lang, "code_body", vars) });
    })().catch(() => log("recovery_failed"));
    ctx.waitUntil(work);
    return json(202, SAME_ANSWER);
  }

  async function postRecoveryVerify(request) {
    const body = await readJson(request);
    if (!body || typeof body.install_id !== "string" || !INSTALL_RE.test(body.install_id) ||
        typeof body.email !== "string" || !EMAIL_RE.test(body.email) || typeof body.code !== "string" ||
        !/^\d{6}$/.test(body.code)) {
      return json(400, { error: "bad_request" });
    }
    const ih = await installHash(body.install_id);
    if (!(await hit(kv, `rcvverify:${ih}`, L.recoveryVerifyPerInstallPerHour, HOUR, now())).ok) {
      return json(429, { error: "too_many_requests" });
    }
    const w = Math.floor(now() / CODE_WINDOW_MS);
    const good =
      (await seeInstall(body.install_id)) &&
      (timingSafeEqual(body.code, await codeFor(body.install_id, body.email, w)) ||
        timingSafeEqual(body.code, await codeFor(body.install_id, body.email, w - 1)));
    if (!good) return json(400, { error: "invalid_code" });
    const iat = Math.floor(now() / 1000);
    const proof = await signToken(
      { p: PURPOSE_RECOVERY, sub: body.install_id, em: body.email, iat, exp: iat + RECOVERY_PROOF_SECONDS },
      cfg.signingSeed,
    );
    return json(200, { proof }); // the app keeps this next to the email on its own server
  }

  // ---------- router ----------
  async function handle(request, ctx = { waitUntil() {} }) {
    const url = new URL(request.url);
    const path = url.pathname.replace(/\/+$/, "") || "/";
    const method = request.method;
    const headers = cors(request, path);
    const finish = (res) => {
      for (const [h, v] of Object.entries(headers)) res.headers.set(h, v);
      return res;
    };
    try {
      if (method === "OPTIONS") {
        return finish(new Response(null, { status: Object.keys(headers).length ? 204 : 403, headers: { "cache-control": "no-store" } }));
      }
      const ip = clientIp(request);
      let m;
      if (method === "GET" && path === "/v1/health") return finish(json(200, { ok: true }));
      if (method === "POST" && path === "/v1/name") return finish(await postName(request, ip));
      if (method === "GET" && (m = /^\/v1\/lookup\/([^/]+)$/.exec(path))) return finish(await getLookup(m[1], ip));
      if (method === "PUT" && (m = /^\/v1\/name\/([^/]+)$/.exec(path))) return finish(await putName(request, m[1], ip));
      if (method === "DELETE" && (m = /^\/v1\/admin\/name\/([^/]+)$/.exec(path))) {
        return finish(await deleteAdmin(request, m[1], ip, url));
      }
      // Reset and recovery stay OFF (404) until the app side binds them to a per-server credential.
      const resetOn = cfg.resetEmailEnabled === true;
      if (resetOn && method === "POST" && path === "/v1/reset-email") return finish(await postResetEmail(request, ip, ctx));
      if (resetOn && method === "POST" && path === "/v1/recovery/start") return finish(await postRecoveryStart(request, ip, ctx));
      if (resetOn && method === "POST" && path === "/v1/recovery/verify") return finish(await postRecoveryVerify(request));
      return finish(json(404, { error: "not_found" }));
    } catch (e) {
      log("error", { reason: String(e && e.message) });
      return finish(json(500, { error: "server_error" }));
    }
  }

  return { handle };
}
