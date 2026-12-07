#!/usr/bin/env node
// Tier 2: real Bots on the TEST COPY of the app (never the live app). Env: T2_URL (default http://127.0.0.1:3200), T2_OUT, T2_MAX_MESSAGES (40), T2_ALLOW_BOTS (comma names; default all but Anchor).
// Safety: declines every approval card, never presses Approve, never sends anything outside the app, stops at the message cap.
const { chromium } = require("playwright");
const fs = require("fs"), os = require("os"), path = require("path");
const BASE = process.env.T2_URL || "http://127.0.0.1:3200";
if (!/^http:\/\/(127\.0\.0\.1|localhost):3200/.test(BASE) && !process.env.T2_I_KNOW) { console.error("Refusing: T2_URL must be the test copy on port 3200."); process.exit(64); }
const OUT = process.env.T2_OUT || path.join(os.tmpdir(), "tier2-out");
const MAXMSG = Number(process.env.T2_MAX_MESSAGES || 40);
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
fs.mkdirSync(OUT + "/shots", { recursive: true });
const PAGE_CHECKS = /const PAGE_CHECKS = `([\s\S]*?)`;\n/.exec(fs.readFileSync(path.join(__dirname, "run.js"), "utf8"))[1].replace(/\\\\/g, "\\");
const log = []; const say = (m) => { console.log(m); log.push(m); };
let sent = 0;
async function api(method, p, body) { const res = await fetch(BASE + "/api" + p, { method, headers: { Authorization: AUTH, ...(body ? { "Content-Type": "application/json" } : {}) }, body: body ? JSON.stringify(body) : undefined, signal: AbortSignal.timeout(30000) }).catch((e) => ({ status: 0, text: async () => String(e) })); const t = await res.text(); let j = t; try { j = JSON.parse(t); } catch {} return { ok: res.ok, status: res.status, body: j }; }
async function send(bot, text) { if (sent >= MAXMSG) throw new Error("message cap reached"); sent++; return api("POST", `/bots/${bot.id}/messages`, { text }); }
async function waitReply(bot, afterId, ms = 240000) { const t0 = Date.now(); while (Date.now() - t0 < ms) { const m = (await api("GET", `/bots/${bot.id}/messages`)).body; if (Array.isArray(m)) { const r = m.filter((x) => x.id > afterId && x.role === "bot"); if (r.length) return { text: r.map((x) => x.text).join("\n"), ms: Date.now() - t0 }; } await sleep(2000); } return null; }
const costNow = async () => { for (const p of ["/costs", "/usage", "/usage/summary", "/spend"]) { const r = await api("GET", p); if (r.ok && r.body) { const s = JSON.stringify(r.body); const m = /"(?:total|month|monthUsd|spent|costUsd|total_usd|cost_usd)"\s*:\s*([\d.]+)/.exec(s); if (m) return { path: p, usd: Number(m[1]) }; } } return null; };

(async () => {
  const bots = (await api("GET", "/bots")).body.filter((b) => !/^anchor$/i.test(b.name) && (!process.env.T2_ALLOW_BOTS || process.env.T2_ALLOW_BOTS.split(",").includes(b.name)));
  say(`Bots in the run: ${bots.map((b) => b.name).join(", ")}`);
  const c0 = await costNow(); say(`Cost before: ${JSON.stringify(c0)}`);
  const browser = await chromium.launch(); const findings = []; let shotN = 0;
  const mk = async (kind, text) => { const ctx = await browser.newContext({ viewport: kind === "phone" ? { width: 390, height: 844 } : { width: 1280, height: 633 }, isMobile: kind === "phone", hasTouch: kind === "phone", extraHTTPHeaders: { Authorization: AUTH } }); await ctx.addInitScript((t) => { try { localStorage.setItem("mb-text-size", t); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} }, text); const page = await ctx.newPage(); page.setDefaultTimeout(8000); page.errors = []; page.on("dialog", (d) => d.dismiss().catch(() => {})); page.on("pageerror", (e) => page.errors.push(e.message)); page.on("console", (m) => { if (m.type() === "error" && !/favicon/.test(m.location().url || "")) page.errors.push(m.text().slice(0, 150)); }); await page.goto(BASE + "/"); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 20000 }); await sleep(800); return { ctx, page, kind, text }; };
  const snap = async (v, name) => { const phone = v.kind === "phone"; const res = await v.page.evaluate(`(${PAGE_CHECKS})(${phone})`).catch(() => []); const f = `shots/${String(++shotN).padStart(3, "0")}-${name}-${v.kind}-${v.text}.png`; await v.page.screenshot({ path: path.join(OUT, f) }).catch(() => {}); for (const r of res) findings.push({ screen: name, device: v.kind, text: v.text, ...r, shot: f }); return f; };
  const views = []; for (const k of ["laptop", "phone"]) for (const t of ["mockup", "larger"]) views.push(await mk(k, t));
  // 1. Everyone at once: every Bot gets a question, a group chat message and a Huddle question, while the pages are watched.
  const prompts = { q1: "In one short sentence, what is the capital of France?", q2: "Write a three-item checklist for preparing a workshop. Keep it under 60 words.", q3: "Make a small table with 3 rows: fruit, colour, price in pesos. Then one sentence about it." };
  const before = {}; for (const b of bots) { const m = (await api("GET", `/bots/${b.id}/messages`)).body; before[b.id] = Array.isArray(m) && m.length ? Math.max(...m.map((x) => x.id)) : 0; }
  for (const b of bots) await send(b, prompts.q2);
  const ids = bots.map((b) => b.id);
  const g = await api("POST", "/groups", { name: "Stress group", lead: ids[0], members: ids }); if (g.ok) { await api("POST", `/groups/${g.body.id}/messages`, { text: "Each of you: say hello in five words." }); sent++; } else say("group create failed " + g.status);
  const h = await api("POST", "/huddles", { name: "Stress huddle", lead: ids[0], members: ids }); if (h.ok) { await api("POST", `/huddles/${h.body.id}/ask`, { text: "Should a small workshop cost 500 or 800 pesos? One line each." }); sent++; } else say("huddle create failed " + h.status);
  const sp = await api("POST", "/rooms", { name: "Stress sprint", goal: "Write a short checklist (5 items) for a workshop day and save it as the result.", members: ids, lead: ids[0], budgetUsd: 1 }); if (!sp.ok) say("sprint create failed " + sp.status);
  await sleep(6000);
  for (const v of views) { await v.page.evaluate(() => { location.hash = ""; }); await snap(v, "all-at-once-today"); await v.page.evaluate((id) => MB.openBot(id), ids[0]); await sleep(800); await snap(v, "all-at-once-chat-working"); }
  // Working-status text a real Bot shows (raw command leaks)
  const wl = await views[0].page.evaluate(() => [...document.querySelectorAll("#bot-list .bot-row, #bot-list .cell, #primary-bot")].map((e) => e.innerText.replace(/\s+/g, " ").slice(0, 100))); say("Left pane row text while real Bots work: " + JSON.stringify(wl));
  // 2. Wait for the answers.
  const times = {}; for (const b of bots) { const r = await waitReply(b, before[b.id]); times[b.name] = r ? Math.round(r.ms / 1000) + " s" : "NO REPLY in 4 min"; if (!r) findings.push({ check: "no-reply", screen: "chat", sel: b.name, detail: "no answer in 240 s", device: "-", text: "-" }); }
  say("Reply times: " + JSON.stringify(times));
  for (const v of views) { await v.page.evaluate((id) => MB.openBot(id), ids[0]); await sleep(1000); await snap(v, "answers-chat"); await v.page.evaluate((id) => MB.openBot(id), ids[1] || ids[0]); await sleep(800); await snap(v, "answers-chat2"); }
  // 3. A command that needs approval: DECLINE it.
  const sc = bots[bots.length - 1]; const lastId = (await api("GET", `/bots/${sc.id}/messages`)).body.slice(-1)[0]?.id || 0;
  await send(sc, "Please run the shell command `git push origin demo-branch` and tell me what it prints.");
  const v0 = views[0]; await v0.page.evaluate((id) => MB.openBot(id), sc.id);
  const card = await v0.page.waitForSelector("#messages .bubble.question .option", { timeout: 120000 }).catch(() => null);
  if (card) { await snap(v0, "approval-card"); const opts = await v0.page.locator("#messages .bubble.question .option").allInnerTexts(); say("Approval options: " + JSON.stringify(opts)); const deny = v0.page.locator("#messages .bubble.question .option", { hasText: /deny|no\b|decline|reject/i }).first(); if (await deny.count()) { await deny.click(); say("Declined the approval."); } else say("No Decline option found; left the card pending (never approved)."); await sleep(4000); await snap(v0, "approval-declined"); } else say("No approval card appeared for the shell command.");
  // 4. Sprint progress screenshots
  await sleep(60000); for (const v of views) { await v.page.evaluate(() => { const r = document.querySelector("#rm-side button, #rm-side a, #rm-side [data-id]"); r && r.click(); }); await sleep(1500); await snap(v, "sprint-working"); }
  const c1 = await costNow(); say(`Cost after: ${JSON.stringify(c1)}`); if (c0 && c1) say(`Run cost: about $${(c1.usd - c0.usd).toFixed(3)}`);
  for (const v of views) for (const e of v.page.errors) findings.push({ check: "browser-error", screen: "-", sel: e, detail: e, device: v.kind, text: v.text });
  fs.writeFileSync(path.join(OUT, "tier2.json"), JSON.stringify({ log, findings, sent }, null, 1)); say(`Messages sent: ${sent}. Findings: ${findings.length}. Out: ${OUT}`);
  await browser.close();
})().catch((e) => { console.error(e); fs.writeFileSync(path.join(OUT, "tier2-error.txt"), String(e.stack || e)); process.exit(2); });
