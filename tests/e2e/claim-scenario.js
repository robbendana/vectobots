#!/usr/bin/env node
// The claim scenario, in a real browser, against a server with a fresh data folder (see scripts/e2e-claim.sh).
//   fresh data folder -> every route 503 except claim -> wrong code locks out -> right code + weak password rejected -> strong password
//   -> recovery code screen -> app opens -> sign out -> forgot password -> old sessions dead -> console reset link -> nothing else touched.
// Env: E2E_PORT, CLAIM_CODE, DATA_DIR (the server's data folder), BOTD_BIN, SHOTS_DIR (pictures, optional).
const { chromium } = require("playwright");
const fs = require("fs");
const path = require("path");
const crypto = require("crypto");
const { spawnSync } = require("child_process");

const PORT = process.env.E2E_PORT || "3140";
const BASE = `http://127.0.0.1:${PORT}`;
const CODE = process.env.CLAIM_CODE || "K7QM-2WXB-9HTC-4DFN";
const DATA = process.env.DATA_DIR;
const BOTD = process.env.BOTD_BIN;
const SHOTS = process.env.SHOTS_DIR || "";
const BOT = { authorization: "Bearer dev-bot-token-0123456789" };
const STRONG = "marble kettle orbit violet 42";
const STRONG2 = "second harbor lantern quiet 77";
const STRONG3 = "third meadow cobalt river 905";
const SIZES = { phone: { width: 412, height: 915 }, laptop: { width: 1280, height: 633 } };
const TEXTS = { normal: "mockup", larger: "larger" };

const rows = [];
async function step(name, fn) {
  try { await fn(); rows.push({ name, ok: true }); console.log(`PASS  ${name}`); }
  catch (e) { rows.push({ name, ok: false, why: String(e.message || e).split("\n")[0] }); console.log(`FAIL  ${name}  - ${String(e.message || e).split("\n")[0]}`); }
}
const eq = (a, b, what) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: expected ${JSON.stringify(b)}, got ${JSON.stringify(a)}`); };
const yes = (v, what) => { if (!v) throw new Error(what); };

async function raw(method, p, { headers = {}, body } = {}) {
  const res = await fetch(BASE + p, { method, redirect: "manual", headers: { ...(body !== undefined ? { "content-type": "application/json" } : {}), ...headers }, body: body === undefined ? undefined : JSON.stringify(body) });
  const text = await res.text();
  let json = null; try { json = JSON.parse(text); } catch {}
  return { status: res.status, text, json, location: res.headers.get("location") };
}

// Sizes and text for the pictures. Also checks the page for the two things that must never come back: sideways scrolling and round buttons.
async function look(page, state) {
  const bad = [];
  for (const [sname, size] of Object.entries(SIZES)) for (const [tname, tval] of Object.entries(TEXTS)) {
    await page.setViewportSize(size);
    await page.evaluate((v) => document.documentElement.setAttribute("data-text", v), tval);
    await page.waitForTimeout(80);
    const r = await page.evaluate(() => {
      const out = [];
      const w = document.documentElement.clientWidth;
      if (document.documentElement.scrollWidth > w + 1) out.push(`sideways scroll (${document.documentElement.scrollWidth} > ${w})`);
      const card = document.querySelector(".card").getBoundingClientRect();
      for (const el of document.querySelectorAll(".card button, .card a.btn, .card input:not([type=checkbox]), .card .codebox")) {
        const cs = getComputedStyle(el); if (cs.display === "none" || el.closest("[hidden]")) continue;
        const b = el.getBoundingClientRect();
        if (b.right > card.right + 1 || b.left < card.left - 1) out.push(`${el.id || el.className} sticks out of the card`);
        for (const c of ["borderTopLeftRadius", "borderTopRightRadius", "borderBottomLeftRadius", "borderBottomRightRadius"]) if (parseFloat(cs[c]) > 14) out.push(`${el.id || el.className} has a ${cs[c]} corner`);
        if (el.matches("button, a.btn") && parseFloat(cs.borderTopLeftRadius) > 8) out.push(`${el.id || el.className} corner above 8px`);
      }
      const h = [...document.querySelectorAll(".card h1, .card p, .card label")].filter((e) => !e.closest("[hidden]") && e.getBoundingClientRect().width > 0);
      for (const e of h) { if (e.getBoundingClientRect().right > card.right + 1) out.push(`${e.tagName} text runs past the card`); }
      return out;
    });
    r.forEach((m) => bad.push(`${state} ${sname} ${tname}: ${m}`));
    if (SHOTS) await page.screenshot({ path: path.join(SHOTS, `${state}-${sname}-${tname}.png`), fullPage: true });
  }
  await page.setViewportSize(SIZES.laptop);
  await page.evaluate(() => document.documentElement.setAttribute("data-text", "mockup"));
  if (bad.length) throw new Error(bad.slice(0, 4).join(" | "));
}

function filesHash(dir) {
  const out = {};
  const walk = (d) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { const p = path.join(d, e.name); if (e.isDirectory()) walk(p); else out[path.relative(dir, p)] = crypto.createHash("sha256").update(fs.readFileSync(p)).digest("hex"); } };
  walk(dir);
  return out;
}

(async () => {
  if (SHOTS) fs.mkdirSync(SHOTS, { recursive: true });
  const browser = await chromium.launch();
  // The server counts guesses per address. It trusts X-Forwarded-For from a proxy on its own machine, so each person here gets an address.
  const newCtx = async (ip, opts = {}) => browser.newContext({ viewport: SIZES.laptop, colorScheme: "light", acceptDownloads: true, extraHTTPHeaders: { "x-forwarded-for": ip }, ...opts });
  const canaryBefore = {};

  await step("1. fresh data folder: every route answers 503 except the claim page, its assets, health and the install stage", async () => {
    // Things that must be safe before the claim: a database file, Bot memory, a Vault file, an AI key file. Hash them to prove nothing touches them.
    for (const [f, body] of [["memory/anchor/MEMORY.md", "the owner's notes\n"], ["vault/logins.json", "{\"bank\":\"secret\"}\n"], ["library/plan.md", "plan\n"], ["providers.json", "{\"anthropic\":\"sk-pretend\"}\n"]]) {
      fs.mkdirSync(path.dirname(path.join(DATA, f)), { recursive: true }); fs.writeFileSync(path.join(DATA, f), body);
    }
    for (const [k, v] of Object.entries(filesHash(DATA))) if (/^(memory|vault|library|providers)/.test(k)) canaryBefore[k] = v;
    eq(fs.existsSync(path.join(DATA, "auth.json")), false, "no auth.json on a fresh server");
    const closed = [["GET", "/api/state"], ["GET", "/api/bots"], ["GET", "/api/settings"], ["GET", "/api/events"], ["POST", "/api/bots/x/messages"], ["POST", "/api/ask"], ["GET", "/api/files"], ["POST", "/api/artifact/publish"],
      ["GET", "/app.js"], ["GET", "/index.html"], ["GET", "/styles.css"], ["GET", "/login"], ["POST", "/login"], ["GET", "/forgot"], ["GET", "/reset"], ["POST", "/hooks/abc"], ["GET", "/kit/x"], ["GET", "/oauth/callback"], ["GET", "/manifest.webmanifest"], ["GET", "/sw.js"],
      ["GET", "/icons/icon-192.png"], ["GET", "/screen/6900/"], ["POST", "/api/llm/x/v1/messages"], ["POST", "/claim/saved"], ["POST", "/claim/forgot"], ["POST", "/claim/reset"], ["POST", "/claim/new-code"], ["POST", "/logout"]];
    const bad = [];
    for (const [m, p] of closed) for (const h of [{}, BOT, { authorization: "Basic eDpkZXY=" }, { cookie: "mb_session=" + "0".repeat(64) }]) {
      const r = await raw(m, p, { headers: h, body: m === "POST" ? {} : undefined });
      if (r.status !== 503 || r.text !== "Not set up yet") bad.push(`${m} ${p} ${Object.keys(h)[0] || "plain"} -> ${r.status} ${r.text.slice(0, 40)}`);
    }
    eq(bad, [], "routes that answered before the claim");
    const root = await raw("GET", "/");
    eq([root.status, root.location], [303, "/claim"], "the bare address");
    eq((await raw("GET", "/healthz")).status, 200, "health");
    eq((await raw("GET", "/setup-status", { headers: BOT })).json, { stage: "unknown" }, "install stage with no installer file");
    eq((await raw("GET", "/claim/status")).json, { stage: "unclaimed" }, "claim status");
    const page = await raw("GET", "/claim");
    yes(page.status === 200 && page.text.includes("claim-code"), "the claim page is served");
    yes((await raw("GET", "/fonts/inter-latin-opsz-normal.woff2")).status === 200, "the font the claim page uses");
  });

  const ctxA = await newCtx("198.51.100.1");
  const pageA = await ctxA.newPage();
  await step("2. the claim screen: words, sizes, no overflow, no round buttons (412x915 and 1280x633, Normal and Larger)", async () => {
    await pageA.goto(BASE + "/");
    await pageA.waitForURL(/\/claim$/);
    await pageA.waitForSelector("#claim-code");
    eq(await pageA.textContent("h1"), "Set up your server", "title");
    await look(pageA, "1-claim");
  });

  await step("3. a wrong code is one plain answer and five wrong codes lock this address out", async () => {
    for (let i = 0; i < 5; i++) {
      await pageA.fill("#claim-code", `WRONG-CODE-${i}`); await pageA.fill("#claim-pw", STRONG); await pageA.fill("#claim-pw2", STRONG);
      await pageA.click("#claim-go");
      await pageA.waitForFunction(() => !document.getElementById("claim-err").hidden && !document.getElementById("claim-go").disabled);
      yes((await pageA.textContent("#claim-err")).includes("That didn't work"), "generic wrong message");
      yes(!/code|password/i.test((await pageA.textContent("#claim-err")).replace(/Check what you typed/, "")), "the message does not say which part was wrong");
    }
    await pageA.fill("#claim-code", CODE);
    await pageA.click("#claim-go");
    await pageA.waitForFunction(() => /Too many tries/.test(document.getElementById("claim-err").textContent));
    await look(pageA, "2-claim-locked");
    // Even the right code is refused from that address.
    const r = await raw("POST", "/claim", { headers: { "x-forwarded-for": "198.51.100.1" }, body: { code: CODE, password: STRONG } });
    eq(r.status, 429, "the right code while locked out");
    eq((await raw("GET", "/claim/status")).json, { stage: "unclaimed" }, "still unclaimed");
  });

  const ctxB = await newCtx("198.51.100.2");
  const pageB = await ctxB.newPage();
  let code1 = "";
  await step("4. right code with a weak password is rejected in plain words; a strong password claims the server", async () => {
    await pageB.goto(BASE + "/claim");
    await pageB.waitForSelector("#claim-code");
    await pageB.fill("#claim-code", CODE.toLowerCase().replace(/-/g, " "));
    await pageB.fill("#claim-pw", "password123"); await pageB.fill("#claim-pw2", "password123");
    await pageB.click("#claim-go");
    await pageB.waitForFunction(() => /stronger/i.test(document.getElementById("claim-err").textContent));
    const err = await pageB.textContent("#claim-err");
    yes(/common/i.test(err), `weak message names the rule: ${err}`);
    await look(pageB, "3-claim-weak");
    await pageB.fill("#claim-pw", STRONG); await pageB.fill("#claim-pw2", STRONG + "x");
    await pageB.click("#claim-go");
    await pageB.waitForFunction(() => /not the same/.test(document.getElementById("claim-err").textContent));
    await pageB.fill("#claim-pw2", STRONG);
    await pageB.click("#claim-go");
    await pageB.waitForSelector("#v-recovery:not([hidden])");
    code1 = (await pageB.$$eval("#rec-code span", (s) => s.map((x) => x.textContent))).join("-");
    yes(/^([2-9A-HJKMNP-Z]{4}-){5}[2-9A-HJKMNP-Z]{4}$/.test(code1), `recovery code looks right: ${code1}`);
    eq((await raw("GET", "/claim/status")).json, { stage: "recovery" }, "stage after the claim");
  });

  await step("5. recovery code screen: Download works, the button waits for the checkbox, the app is still closed", async () => {
    yes(await pageB.isDisabled("#rec-open"), "Open the app is disabled until 'I saved it'");
    const [dl] = await Promise.all([pageB.waitForEvent("download"), pageB.click("#rec-download")]);
    const text = fs.readFileSync(await dl.path(), "utf8");
    yes(text.includes(code1), "the downloaded file holds the code");
    yes(/Forgot password/.test(text), "and says what to do with it");
    await look(pageB, "4-recovery");
    // Print sheet exists and carries the code in print mode.
    await pageB.emulateMedia({ media: "print" });
    yes((await pageB.textContent("#ps-code")) === code1, "print sheet code");
    yes(await pageB.isVisible("#print-sheet"), "print sheet shows when printing");
    yes(!(await pageB.isVisible("#card")), "and the rest is hidden when printing");
    await pageB.emulateMedia({ media: "screen" });
    // The session exists, but the app stays closed until the code is confirmed.
    const st = await pageB.evaluate(() => fetch("/api/state").then((r) => r.status));
    eq(st, 503, "api while the code is unconfirmed");
    eq((await pageB.evaluate(() => fetch("/").then((r) => r.url))).endsWith("/claim"), true, "the app page leads back to the claim screen");
    eq((await raw("POST", "/claim/saved", { headers: BOT, body: {} })).status, 401, "a Bot cannot confirm");
  });

  await step("5b. the page was closed before the code was saved: a fresh claim page offers a new recovery code, and the old one stops working", async () => {
    await pageB.goto(BASE + "/claim");
    await pageB.waitForSelector("#v-lost:not([hidden])");
    await look(pageB, "4b-lost");
    await pageB.click("#lost-go");
    await pageB.waitForSelector("#v-recovery:not([hidden])");
    const fresh = (await pageB.$$eval("#rec-code span", (s) => s.map((x) => x.textContent))).join("-");
    yes(fresh && fresh !== code1, "a different code");
    code1 = fresh;
  });

  let sessionCookie = "";
  await step("6. 'I saved it' opens the app, signed in", async () => {
    await pageB.check("#rec-saved");
    await pageB.click("#rec-open");
    await pageB.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 30000 });
    sessionCookie = (await ctxB.cookies()).find((c) => c.name === "mb_session")?.value;
    yes(sessionCookie && sessionCookie.length === 64, "session cookie");
    eq((await raw("GET", "/claim/status")).json, { stage: "ready" }, "stage");
    const s = await pageB.evaluate(() => fetch("/api/settings").then((r) => r.json()));
    eq(s.recovery_check_due, false, "the reminder is not due on day one");
  });

  await step("6b. the Vault asks for the password the owner chose (the one check is shared)", async () => {
    const st = await (await ctxB.request.get(BASE + "/api/passwords/status")).json();
    eq(st.ready, true, "the Vault is ready on a claimed server (it needed an app password)");
    eq((await ctxB.request.post(BASE + "/api/passwords/unlock", { data: { password: "not the password at all" } })).status(), 403, "wrong password");
    const good = await ctxB.request.post(BASE + "/api/passwords/unlock", { data: { password: STRONG } });
    eq(good.status(), 200, "the chosen password unlocks");
    yes((await good.json()).grant, "a grant comes back");
    eq((await raw("POST", "/api/passwords/unlock", { headers: BOT, body: { password: STRONG } })).status, 403, "a Bot cannot unlock");
  });

  await step("7. a Bot's token: no claim, no reset, no account routes, no account flags", async () => {
    eq((await raw("POST", "/claim", { headers: BOT, body: { code: CODE, password: STRONG2 } })).status, 409, "claim again");
    for (const p of ["/claim/forgot", "/claim/reset"]) { const r = await raw("POST", p, { headers: BOT, body: { code: "AAAA", token: "x", password: STRONG2 } }); yes([403, 429].includes(r.status), `${p} gave ${r.status}`); }
    for (const p of ["/api/account/recovery-checked", "/api/account/recovery-code"]) eq((await raw("POST", p, { headers: BOT, body: { password: STRONG } })).status, 403, p);
    const s = await raw("GET", "/api/settings", { headers: BOT });
    eq(s.status, 200, "bot reads settings as before");
    yes(!("recovery_check_due" in s.json) && !("password_reset_at" in s.json), "but never the account flags");
    eq((await raw("GET", "/claim/status", { headers: BOT })).json, { stage: "ready" }, "claim status is the stage word only");
    eq((await raw("GET", "/setup-status", { headers: BOT })).json, { stage: "unknown" }, "setup status is the stage word only");
    // And the owner can still log in with the password: a Bot did not change it.
    const ok = await fetch(BASE + "/login", { method: "POST", redirect: "manual", headers: { "content-type": "application/x-www-form-urlencoded", "x-forwarded-for": "198.51.100.9" }, body: "password=" + encodeURIComponent(STRONG) + "&next=%2F" });
    eq([ok.status, (ok.headers.get("set-cookie") || "").startsWith("mb_session=")], [303, true], "password still works after the Bot tries");
  });

  await step("8. sign out; the sign-in page shows 'Forgot password'; the password signs in again", async () => {
    await ctxB.request.post(BASE + "/logout", { maxRedirects: 0 });
    await pageB.goto(BASE + "/");
    await pageB.waitForURL(/\/login/);
    await pageB.waitForSelector("#forgot:not([hidden])");
    eq(await pageB.textContent("#forgot-a"), "Use my recovery code", "link words");
    yes(await pageB.isHidden("#reset-notice"), "no banner before any reset");
    await look(pageB, "5-login");
    await pageB.fill("#password", "wrong password here");
    await pageB.click("button[type=submit]");
    await pageB.waitForSelector("#err:not([hidden])");
    await pageB.fill("#password", STRONG);
    await pageB.click("button[type=submit]");
    await pageB.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 30000 });
    sessionCookie = (await ctxB.cookies()).find((c) => c.name === "mb_session")?.value;
  });

  const oldSession = () => sessionCookie;
  let oldSessionValue = "";
  let code2 = "";
  await step("9. forgot password: wrong code refused; right code + weak refused; right code + strong resets and shows a NEW code", async () => {
    oldSessionValue = oldSession();
    await ctxB.request.post(BASE + "/logout", { maxRedirects: 0 });
    // Another browser (a second device) is signed in too, so we can prove it is signed out by the reset.
    const ctxC = await newCtx("198.51.100.3");
    const pageC = await ctxC.newPage();
    await pageC.goto(BASE + "/login");
    await pageC.fill("#password", STRONG); await pageC.click("button[type=submit]");
    await pageC.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 30000 });
    const deviceC = (await ctxC.cookies()).find((c) => c.name === "mb_session").value;
    eq((await raw("GET", "/api/state", { headers: { cookie: `mb_session=${deviceC}` } })).status, 200, "device C is signed in");

    await pageB.goto(BASE + "/login");
    await pageB.click("#forgot-a");
    await pageB.waitForURL(/\/forgot$/);
    await pageB.waitForSelector("#f-code");
    await look(pageB, "6-forgot");
    await pageB.fill("#f-code", "AAAA-BBBB-CCCC-DDDD"); await pageB.fill("#f-pw", STRONG2); await pageB.fill("#f-pw2", STRONG2);
    await pageB.click("#f-go");
    await pageB.waitForFunction(() => !document.getElementById("f-err").hidden && !document.getElementById("f-go").disabled);
    yes((await pageB.textContent("#f-err")).includes("That didn't work"), "wrong recovery code is the same plain answer");
    await pageB.fill("#f-code", code1); await pageB.fill("#f-pw", "letmein12345"); await pageB.fill("#f-pw2", "letmein12345");
    await pageB.click("#f-go");
    await pageB.waitForFunction(() => /stronger/i.test(document.getElementById("f-err").textContent));
    await pageB.fill("#f-pw", STRONG2); await pageB.fill("#f-pw2", STRONG2);
    await pageB.click("#f-go");
    await pageB.waitForSelector("#v-recovery:not([hidden])");
    code2 = (await pageB.$$eval("#rec-code span", (s) => s.map((x) => x.textContent))).join("-");
    yes(code2 && code2 !== code1, "a NEW recovery code");
    yes((await pageB.textContent("#rec-lead")).includes("password was changed"), "the screen says the password changed");
    await look(pageB, "7-recovery-after-reset");
    // Old sessions are dead (while the new code is still unconfirmed the whole app is closed, and after that it is signed out).
    for (const [who, v] of [["the old session", oldSessionValue], ["the other device", deviceC]]) {
      const r = await raw("GET", "/api/state", { headers: { cookie: `mb_session=${v}` } });
      yes(r.status !== 200, `${who} must not work (got ${r.status})`);
    }
    await pageB.check("#rec-saved"); await pageB.click("#rec-open");
    await pageB.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 30000 });
    for (const [who, v] of [["the old session", oldSessionValue], ["the other device", deviceC]]) {
      const r = await raw("GET", "/api/state", { headers: { cookie: `mb_session=${v}` } });
      eq(r.status, 401, `${who} after the reset`);
    }
    await pageC.reload(); await pageC.waitForURL(/\/login/);
    await ctxC.close();
    // The old recovery code is dead; the old password is dead; the new password works.
    const stale = await raw("POST", "/claim/forgot", { headers: { "x-forwarded-for": "198.51.100.4" }, body: { code: code1, password: STRONG3 } });
    eq(stale.status, 403, "the old recovery code");
    const basic = (pw) => ({ authorization: "Basic " + Buffer.from("x:" + pw).toString("base64") });
    eq((await raw("GET", "/api/state", { headers: basic(STRONG) })).status, 401, "old password");
    // Basic auth is OFF in claim mode (the sign-in page has the lockout): even the right password is refused there.
    eq((await raw("GET", "/api/state", { headers: basic(STRONG2) })).status, 401, "Basic auth is off in claim mode");
    const form = (pw, ip) => fetch(BASE + "/login", { method: "POST", redirect: "manual", headers: { "content-type": "application/x-www-form-urlencoded", "x-forwarded-for": ip }, body: "password=" + encodeURIComponent(pw) + "&next=%2F" });
    const good = await form(STRONG2, "198.51.100.5");
    eq([good.status, (good.headers.get("set-cookie") || "").startsWith("mb_session=")], [303, true], "the new password signs in on the sign-in page");
  });

  await step("10. the sign-in page shows 'The password for this server was reset on <date>.' (for 7 days)", async () => {
    await ctxB.request.post(BASE + "/logout", { maxRedirects: 0 });
    await pageB.goto(BASE + "/login");
    await pageB.waitForSelector("#reset-notice:not([hidden])");
    yes(/^The password for this server was reset on [A-Z][a-z]{2} \d{1,2}, \d{4}\.$/.test((await pageB.textContent("#reset-notice")).trim()), "banner words and date: " + (await pageB.textContent("#reset-notice")));
    await look(pageB, "8-login-banner");
    await pageB.fill("#password", STRONG); await pageB.click("button[type=submit]");
    await pageB.waitForSelector("#err:not([hidden])");
    await pageB.fill("#password", STRONG2); await pageB.click("button[type=submit]");
    await pageB.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 30000 });
    const s = await pageB.evaluate(() => fetch("/api/settings").then((r) => r.json()));
    yes(Number(s.password_reset_at) > 0, "the app gets the banner time in its settings");
  });

  await step("11. console route: `botd reset-link` makes a one-time link that sets a new password without the recovery code", async () => {
    // Not from a Bot's shell (its environment has BOT_* set) and not without a terminal. The test says it is fine to run without one.
    const refused = spawnSync(BOTD, ["reset-link", "--data-dir", DATA], { encoding: "utf8", env: { ...process.env, BOT_TOKEN: "x", BOTD_RESET_LINK_NO_TTY: "1" } });
    eq(refused.status, 1, "refused inside a Bot's environment");
    const notty = spawnSync(BOTD, ["reset-link", "--data-dir", DATA], { encoding: "utf8" });
    eq(notty.status, 1, "refused without a terminal");
    eq(fs.existsSync(path.join(DATA, "reset-link.json")), false, "and made no link");
    const r = spawnSync(BOTD, ["reset-link", "--data-dir", DATA, "--url", BASE], { encoding: "utf8", env: { ...process.env, BOTD_RESET_LINK_NO_TTY: "1" } });
    eq(r.status, 0, "exit code " + r.stderr);
    const link = (r.stdout.match(/https?:\/\/\S+\/reset#[0-9a-f]{64}/) || [])[0];
    yes(link, "link printed: " + r.stdout);
    const ctxD = await newCtx("198.51.100.5");
    const pageD = await ctxD.newPage();
    await pageD.goto(link);
    await pageD.waitForSelector("#f-pw");
    yes(await pageD.isHidden("#f-code"), "no recovery code field on the link screen");
    yes(!link.includes("?"), "the secret is after # so it is never sent to the server");
    await look(pageD, "9-reset-link");
    await pageD.fill("#f-pw", STRONG3); await pageD.fill("#f-pw2", STRONG3);
    await pageD.click("#f-go");
    await pageD.waitForSelector("#v-recovery:not([hidden])");
    await pageD.check("#rec-saved"); await pageD.click("#rec-open");
    await pageD.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 30000 });
    // Single use.
    const again = await raw("POST", "/claim/reset", { headers: { "x-forwarded-for": "198.51.100.6" }, body: { token: link.split("#")[1], password: STRONG } });
    eq(again.status, 403, "the link twice");
    eq(fs.existsSync(path.join(DATA, "reset-link.json")), false, "the link file is gone");
    // The earlier session of the browser that set the password at step 10 is signed out.
    eq((await pageB.evaluate(() => fetch("/api/state").then((r) => r.status))), 401, "other browsers signed out by the reset");
    await ctxD.close();
  });

  await step("12. a reset never touched Bot data, memory, the Library, the Vault or AI keys; the login files are private", async () => {
    const now = filesHash(DATA);
    const bad = Object.entries(canaryBefore).filter(([k, v]) => now[k] !== v).map(([k]) => k);
    eq(bad, [], "files changed by the resets");
    const mode = (f) => (fs.statSync(path.join(DATA, f)).mode & 0o777).toString(8);
    eq([mode("auth.json"), mode("claim.json")], ["600", "600"], "file modes");
    const auth = fs.readFileSync(path.join(DATA, "auth.json"), "utf8");
    yes(![STRONG, STRONG2, STRONG3, code1, code2, CODE].some((s) => auth.includes(s)), "auth.json holds no password or code in plain");
    yes(/pbkdf2-sha256/.test(auth), "salted slow verifier");
  });

  await step("13. wrong content type is refused (a form posted from another site cannot claim or reset)", async () => {
    const res = await fetch(BASE + "/claim/forgot", { method: "POST", headers: { "content-type": "application/x-www-form-urlencoded" }, body: "code=x&password=y" });
    eq(res.status, 415, "form post");
  });

  await step("14. claim mode: Basic auth is off, /login is locked per address, and every failure is one `claim-login-failed ip=` line", async () => {
    const form = (pw, ip, extra = {}) => fetch(BASE + "/login", { method: "POST", redirect: "manual", headers: { "content-type": "application/x-www-form-urlencoded", "x-forwarded-for": ip, ...extra }, body: "password=" + encodeURIComponent(pw) + "&next=%2F" });
    const basic = { authorization: "Basic " + Buffer.from("x:" + STRONG3).toString("base64"), "x-forwarded-for": "198.51.100.61" };
    for (const path_ of ["/api/state", "/"]) {
      const r = await fetch(BASE + path_, { redirect: "manual", headers: basic });
      eq(r.status, 401, `Basic with the RIGHT password on ${path_}`);
      yes(!r.headers.get("www-authenticate"), "no Basic pop-up");
    }
    const codes = [];
    for (let i = 0; i < 6; i++) codes.push((await form("wrong password number " + i, "198.51.100.60", i % 2 ? BOT : {})).status);
    eq(codes, [303, 303, 303, 303, 303, 429], "five tries are answered, the sixth address-locked");
    eq((await form(STRONG3, "198.51.100.60")).status, 429, "even the right password waits while that address is locked");
    const other = await form(STRONG3, "198.51.100.62");
    eq(other.status, 303, "another address is not locked by that guessing");
    yes((other.headers.get("set-cookie") || "").startsWith("mb_session="), "and signs in");
    const log = fs.readFileSync(process.env.SERVER_LOG || "/dev/null", "utf8");
    const lines = log.split("\n").filter((l) => l.startsWith("claim-login-failed ip=198.51.100.60"));
    yes(lines.length >= 6, `six failed tries at 198.51.100.60 are logged (got ${lines.length})`);
    yes(log.split("\n").some((l) => l === "claim-login-failed ip=198.51.100.61"), "a Basic attempt is logged too");
    yes(!log.includes(STRONG3) && !log.includes("wrong password number"), "no password in the log");
  });

  await browser.close();
  const failed = rows.filter((r) => !r.ok);
  console.log(`\nPASS ${rows.length - failed.length}   FAIL ${failed.length}${SHOTS ? `   (pictures: ${SHOTS})` : ""}`);
  process.exit(failed.length ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(2); });
