#!/usr/bin/env node
// Tier 2b: refresh / offline / second tab in the MIDDLE of a real reply, on the TEST COPY only (port 3200). Declines nothing needed: prompts are plain text, no commands.
const { chromium } = require("playwright"); const fs = require("fs"), os = require("os"), path = require("path");
const BASE = process.env.T2_URL || "http://127.0.0.1:3200"; if (!/^http:\/\/(127\.0\.0\.1|localhost):3200/.test(BASE)) { console.error("Refusing: test copy on port 3200 only."); process.exit(64); }
const OUT = process.env.T2_OUT || path.join(os.tmpdir(), "tier2b-out"); fs.mkdirSync(OUT, { recursive: true }); const AUTH = "Basic " + Buffer.from("x:dev").toString("base64"); const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const MAXMSG = Number(process.env.T2_MAX_MESSAGES || 12); let sent = 0; const log = []; const issues = []; const say = (m) => { console.log(m); log.push(m); };
async function api(method, p, body) { const r = await fetch(BASE + "/api" + p, { method, headers: { Authorization: AUTH, ...(body ? { "Content-Type": "application/json" } : {}) }, body: body ? JSON.stringify(body) : undefined, signal: AbortSignal.timeout(30000) }).catch(() => null); if (!r) return { ok: false, body: null }; const t = await r.text(); let j = t; try { j = JSON.parse(t); } catch {} return { ok: r.ok, status: r.status, body: j }; }
const msgs = async (b) => { const r = (await api("GET", `/bots/${b.id}/messages`)).body; return Array.isArray(r) ? r : []; };
(async () => {
  const bots = (await api("GET", "/bots")).body.filter((b) => !/^anchor$/i.test(b.name)); const pick = bots.slice(0, 2); say("Bots: " + pick.map((b) => b.name).join(", "));
  const browser = await chromium.launch();
  for (const kind of ["laptop", "phone"]) {
    const phone = kind === "phone"; const ctx = await browser.newContext({ viewport: phone ? { width: 390, height: 844 } : { width: 1280, height: 633 }, isMobile: phone, hasTouch: phone, extraHTTPHeaders: { Authorization: AUTH } });
    await ctx.addInitScript(() => { try { localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} });
    const page = await ctx.newPage(); page.setDefaultTimeout(8000); const errs = []; page.on("pageerror", (e) => errs.push(e.message)); page.on("console", (m) => { if (m.type() === "error" && !/favicon|ERR_INTERNET|net::/.test(m.text())) errs.push(m.text().slice(0, 140)); });
    const open = async (b) => { await page.goto(BASE + "/"); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 20000 }); await page.evaluate((id) => MB.openBot(id), b.id); await sleep(900); };
    const shot = (n) => page.screenshot({ path: `${OUT}/${kind}-${n}.png` }).catch(() => {});
    const b = pick[0]; const base = (await msgs(b)).length; if (sent >= MAXMSG) break; sent++;
    await open(b); const q = `Write a short paragraph (about 80 words) on why rest helps coaches. Marker ${kind}-${Date.now() % 1000}.`;
    await api("POST", `/bots/${b.id}/messages`, { text: q }); await sleep(2500); await shot("1-working");
    // A. refresh mid-reply
    await page.reload(); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0); await page.evaluate((id) => MB.openBot(id), b.id); await sleep(1000); await shot("2-after-reload");
    const working = await page.evaluate((id) => { const x = MB.bots().find((y) => y.id === id); return x && (x.state || x.status || x.working); }, b.id); say(`${kind}: bot state after reload mid-reply = ${JSON.stringify(working)}`);
    // B. offline 8 s mid-reply, then back
    await ctx.setOffline(true); await sleep(8000); await shot("3-offline"); await ctx.setOffline(false); await sleep(2500); await shot("4-back-online");
    // C. second tab on same Bot
    const p2 = await ctx.newPage(); await p2.goto(BASE + "/"); await p2.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0); await p2.evaluate((id) => MB.openBot(id), b.id); await sleep(1200); await p2.screenshot({ path: `${OUT}/${kind}-5-second-tab.png` });
    // wait for reply
    const t0 = Date.now(); let m = []; while (Date.now() - t0 < 180000) { m = await msgs(b); if (m.length > base + 1 && !m.slice(base).every((x) => x.role === "user")) { await sleep(3000); m = await msgs(b); break; } await sleep(3000); }
    const fresh = m.slice(base); const botMsgs = fresh.filter((x) => x.role === "bot"); const userMsgs = fresh.filter((x) => x.role === "user");
    say(`${kind}: after the run: ${userMsgs.length} user msg, ${botMsgs.length} bot msg, reply in ${Math.round((Date.now() - t0) / 1000)} s`);
    if (userMsgs.length !== 1) issues.push(`${kind}: user message count ${userMsgs.length} (expected 1) after reload/offline/second tab`);
    if (!botMsgs.length) issues.push(`${kind}: no bot reply arrived`); const texts = botMsgs.map((x) => x.text); if (new Set(texts).size !== texts.length) issues.push(`${kind}: duplicate bot reply text`);
    // do both tabs show the reply once?
    for (const [nm, pg] of [["tab1", page], ["tab2", p2]]) { await pg.evaluate((id) => MB.openBot(id), b.id).catch(() => {}); await sleep(1500); const cnt = await pg.evaluate((mk) => [...document.querySelectorAll("#messages .bubble, #messages .msg")].filter((e) => e.innerText.includes(mk)).length, q.split("Marker ")[1].replace(".", "")); say(`${kind} ${nm}: bubbles containing my marker = ${cnt}`); if (cnt !== 1) issues.push(`${kind} ${nm}: my message appears ${cnt} times`); const botCnt = await pg.evaluate(() => document.querySelectorAll("#messages .msg-row.bot, #messages .bubble.bot, #messages [data-role=bot]").length); say(`${kind} ${nm}: bot bubbles visible = ${botCnt}`); }
    await shot("6-final-tab1"); await p2.screenshot({ path: `${OUT}/${kind}-7-final-tab2.png` });
    // D. refresh while typing a draft
    await open(b); await page.fill("#input", "draft not sent yet"); await page.reload(); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0); await page.evaluate((id) => MB.openBot(id), b.id); await sleep(800); const dv = await page.inputValue("#input").catch(() => ""); say(`${kind}: draft after reload = "${dv}"`); if (dv !== "draft not sent yet") issues.push(`${kind}: unsent draft is lost on refresh ("${dv}")`);
    for (const e of errs) issues.push(`${kind}: browser error ${e}`); await ctx.close();
  }
  fs.writeFileSync(OUT + "/tier2b.json", JSON.stringify({ log, issues, sent }, null, 1)); say(`Messages sent: ${sent}. ISSUES ${issues.length}`); issues.forEach((i) => say("ISSUE " + i)); await browser.close();
})().catch((e) => { console.error(e); process.exit(2); });
