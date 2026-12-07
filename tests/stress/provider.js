#!/usr/bin/env node
// Provider-switch flow test: change a Bot's AI (API key / plan) from About this Bot and from Settings, on laptop and phone.
// Records each step (taps, what the screen says, errors) and takes pictures. Env: PV_URL (start own dev server when unset), PV_OUT.
const { chromium } = require("playwright");
const { spawn } = require("child_process");
const fs = require("fs"), os = require("os"), path = require("path");
const ROOT = path.resolve(__dirname, "..", "..");
const own = !process.env.PV_URL; const PORT = process.env.PV_PORT || "3194"; const BASE = process.env.PV_URL || `http://127.0.0.1:${PORT}`;
const OUT = process.env.PV_OUT || path.join(os.tmpdir(), "provider-out"); fs.mkdirSync(OUT + "/shots", { recursive: true });
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64"); const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let server, dataDir; const steps = []; let n = 0;
async function api(m, p, b) { const r = await fetch(BASE + "/api" + p, { method: m, headers: { Authorization: AUTH, ...(b ? { "Content-Type": "application/json" } : {}) }, body: b ? JSON.stringify(b) : undefined }); const t = await r.text(); let j = t; try { j = JSON.parse(t); } catch {} return { ok: r.ok, status: r.status, body: j }; }
(async () => {
  if (own) { dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "pv-data-")); for (const d of ["bin", "data", "workspace"]) fs.mkdirSync(path.join(dataDir, d)); fs.symlinkSync(path.join(ROOT, "scripts/fake-claude"), path.join(dataDir, "bin/claude"));
    server = spawn(path.join(ROOT, "target/debug/botd"), [], { cwd: dataDir, stdio: "ignore", env: { ...process.env, PATH: `${dataDir}/bin:${process.env.PATH}`, PORT, HOST: "127.0.0.1", AUTH_PASSWORD: "dev", DATA_DIR: dataDir + "/data", WORKSPACE_DIR: dataDir + "/workspace", WEB_DIR: path.join(ROOT, "web"), STARTER_BOTS: path.join(ROOT, "deploy/starter-bots.json"), USER_NAME: "Rob", BOTD_DEV_BOT_TOKEN: "dev-bot-token-0123456789", SPEECH_PYTHON: "python3", SPEECH_WORKER: path.join(ROOT, "scripts/fake-speech.py") } });
    for (let i = 0; i < 60; i++) { try { if ((await fetch(BASE + "/healthz")).ok) break; } catch {} await sleep(500); } await api("PUT", "/settings", { first_run_done: "1" }); }
  const provs = await api("GET", "/providers"); const provList = Array.isArray(provs.body) ? provs.body : provs.body.providers || [];
  steps.push({ step: "providers the server offers", info: JSON.stringify(provList.map((p) => ({ id: p.id, name: p.name, ready: p.ready ?? p.configured ?? p.available, why: p.note || p.hint || p.reason }))).slice(0, 900) });
  const browser = await chromium.launch(); const bots = (await api("GET", "/bots")).body; const bot = bots[bots.length - 1];
  for (const kind of ["laptop", "phone"]) {
    const ctx = await browser.newContext({ viewport: kind === "phone" ? { width: 390, height: 844 } : { width: 1280, height: 633 }, isMobile: kind === "phone", hasTouch: kind === "phone", extraHTTPHeaders: { Authorization: AUTH } });
    await ctx.addInitScript(() => localStorage.setItem("mb.lastSeen", String(Date.now()))); const page = await ctx.newPage(); page.setDefaultTimeout(5000); const errs = []; page.on("console", (m) => { if (m.type() === "error") errs.push(m.text().slice(0, 120)); }); page.on("dialog", (d) => d.dismiss());
    const snap = async (label) => { const f = `shots/${String(++n).padStart(2, "0")}-${kind}-${label}.png`; await page.screenshot({ path: path.join(OUT, f) }).catch(() => {}); return f; };
    const text = async (sel) => (await page.locator(sel).first().innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 400);
    const rec = async (step, info, extra = {}) => { steps.push({ device: kind, step, info, shot: await snap(step.replace(/\W+/g, "-").slice(0, 30)), errors: errs.splice(0), ...extra }); console.log(kind, "|", step, "|", info.slice(0, 140)); };
    await page.goto(BASE + "/"); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0); await sleep(800);
    // Path A: About this Bot > Runs on
    let taps = 0; await page.evaluate((id) => MB.openBot(id), bot.id); await page.waitForSelector("#bot-pill", { state: "visible" }); await page.locator("#bot-pill").click(); taps++; await sleep(900);
    const sec = page.locator("#d-ai, .aic-wrap").first(); const has = await sec.count();
    if (!has) { await rec("About this Bot: no 'Runs on' picker found", await text("#details"), { taps, problem: true }); }
    else { await sec.scrollIntoViewIfNeeded(); await rec("About this Bot: Runs on section", await text("#d-ai, .aic-wrap"), { taps });
      const tiers = await page.locator(".aic-wrap button, .aic-wrap [role=radio], .aic-wrap [data-pick]").evaluateAll((els) => els.map((e) => ({ t: e.innerText.replace(/\s+/g, " ").slice(0, 60), h: Math.round(e.getBoundingClientRect().height), dis: e.disabled || e.getAttribute("aria-disabled") === "true" })));
      steps.push({ device: kind, step: "picker buttons", info: JSON.stringify(tiers) });
      for (let i = 0; i < Math.min(tiers.length, 8); i++) { const b = page.locator(".aic-wrap button, .aic-wrap [role=radio], .aic-wrap [data-pick]").nth(i); const label = tiers[i].t; if (!label || /^(back|cancel)$/i.test(label)) continue; try { await b.scrollIntoViewIfNeeded(); await b.click(); taps++; await sleep(900); await rec(`click "${label}"`, await text(".aic-confirm, .aic-wrap"), { taps }); const conf = page.locator(".aic-confirm button").first(); if (await conf.count()) { const cl = (await conf.innerText()).slice(0, 30); await rec(`confirm shown (button "${cl}")`, await text(".aic-confirm"), { taps }); const cancel = page.locator(".aic-confirm button", { hasText: /cancel|keep|back|no/i }).first(); if (await cancel.count()) await cancel.click(); } await sleep(300); const modal = await page.locator(".modal-backdrop:not([hidden]) [aria-label=Close], .modal-backdrop:not([hidden]) .icon-btn").first(); if (await modal.count()) { await modal.click().catch(() => {}); await sleep(400); } const still = await page.locator("#d-close, #details.open, #details:not([hidden])").count(); if (!still) { await page.locator("#bot-pill").click().catch(() => {}); await sleep(700); } } catch (e) { await rec(`click "${label}" FAILED`, String(e.message).split("\n")[0], { problem: true }); } } }
    // Path B: Settings > Which AI each Bot uses
    await page.evaluate(() => { location.hash = "view=settings"; }); await sleep(900);
    const sel = page.locator(`select[data-k="provider"][data-bot="${bot.id}"], select[aria-label^="AI for"]`).first();
    if (!(await sel.count()) || !(await sel.isVisible())) { await rec("Settings: no AI picker visible without opening a section", await text("#view-body"), { problem: true }); }
    else { await sel.scrollIntoViewIfNeeded(); const opts = await sel.locator("option").allInnerTexts(); await rec("Settings: AI picker", "options: " + opts.join(" | ")); for (const o of opts.slice(0, 6)) { await sel.selectOption({ label: o }).catch(() => {}); await sleep(900); await rec(`Settings: choose "${o}"`, await text("#view-body") + " || toast: " + (await text(".toast, #toast, [role=status]"))); } }
    await ctx.close();
  }
  await browser.close(); fs.writeFileSync(path.join(OUT, "provider-flow.json"), JSON.stringify(steps, null, 1)); if (server) { server.kill("SIGKILL"); fs.rmSync(dataDir, { recursive: true, force: true }); } console.log("done", steps.length, "steps ->", OUT);
})().catch((e) => { console.error(e); try { server && server.kill("SIGKILL"); } catch {} process.exit(2); });
