#!/usr/bin/env node
// Boards (new board sheets, submit edge cases, open boards) and Costs (click everything), laptop + phone, fake Bots.
const { chromium } = require("playwright"); const { spawn } = require("child_process"); const fs = require("fs"), os = require("os"), path = require("path");
const ROOT = path.resolve(__dirname, "..", ".."), PORT = process.env.BC_PORT || "3197", BASE = `http://127.0.0.1:${PORT}`, OUT = process.env.BC_OUT || path.join(os.tmpdir(), "bc-out");
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64"); const sleep = (ms) => new Promise((r) => setTimeout(r, ms)); fs.mkdirSync(OUT, { recursive: true });
const PAGE_CHECKS = /const PAGE_CHECKS = `([\s\S]*?)`;\n/.exec(fs.readFileSync(path.join(__dirname, "run.js"), "utf8"))[1].replace(/\\\\/g, "\\");
const issues = []; const log = []; const say = (m) => { console.log(m); log.push(m); };
(async () => {
  const d = fs.mkdtempSync(path.join(os.tmpdir(), "bc-")); for (const x of ["bin", "data", "workspace"]) fs.mkdirSync(d + "/" + x); fs.symlinkSync(ROOT + "/scripts/fake-claude", d + "/bin/claude");
  const srv = spawn(ROOT + "/target/debug/botd", [], { cwd: d, stdio: "ignore", env: { ...process.env, PATH: d + "/bin:" + process.env.PATH, PORT, HOST: "127.0.0.1", AUTH_PASSWORD: "dev", DATA_DIR: d + "/data", WORKSPACE_DIR: d + "/workspace", WEB_DIR: ROOT + "/web", STARTER_BOTS: ROOT + "/deploy/starter-bots.json", USER_NAME: "Rob", BOTD_DEV_BOT_TOKEN: "x", SPEECH_PYTHON: "python3", SPEECH_WORKER: ROOT + "/scripts/fake-speech.py" } });
  for (let i = 0; i < 60; i++) { try { if ((await fetch(BASE + "/healthz")).ok) break; } catch {} await sleep(500); }
  await fetch(BASE + "/api/settings", { method: "PUT", headers: { Authorization: AUTH, "Content-Type": "application/json" }, body: JSON.stringify({ first_run_done: "1" }) });
  const browser = await chromium.launch(); let n = 0;
  for (const kind of ["laptop", "phone"]) for (const theme of ["light", "dark"]) {
    const phone = kind === "phone";
    const ctx = await browser.newContext({ viewport: phone ? { width: 390, height: 844 } : { width: 1280, height: 633 }, isMobile: phone, hasTouch: phone, extraHTTPHeaders: { Authorization: AUTH } });
    await ctx.addInitScript((t) => { try { localStorage.setItem("mb.lastSeen", String(Date.now())); localStorage.setItem("mb-theme", t); } catch {} }, theme);
    const page = await ctx.newPage(); page.setDefaultTimeout(4000); const errs = []; page.on("pageerror", (e) => errs.push(e.message)); page.on("console", (m) => { if (m.type() === "error" && !/favicon|404/.test(m.text())) errs.push(m.text().slice(0, 140)); }); page.on("dialog", (x) => x.dismiss().catch(() => {}));
    await page.goto(BASE + "/"); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0); await sleep(700);
    const tag = `${kind}/${theme}`;
    const snap = async (name) => { const res = await page.evaluate(`(${PAGE_CHECKS})(${phone})`).catch(() => []); const f = `${String(++n).padStart(3, "0")}-${name}-${kind}-${theme}.png`; await page.screenshot({ path: `${OUT}/${f}` }).catch(() => {}); for (const r of res) issues.push({ sev: "low", tag, what: `${name}: ${r.check} ${r.sel || ""} ${r.detail || ""}`.slice(0, 200), shot: f }); return f; };
    const go = async (v) => { await page.evaluate((v) => { location.hash = "view=" + v; }, v); await sleep(1200); };
    const sheetOpen = async () => (await page.locator(".mk-win:visible").count()) > 0;
    // ---- Boards
    await go("make"); await snap("boards-home");
    for (const type of ["Design board", "Dashboard"]) {
      const card = page.locator(type === "Dashboard" ? "[data-mk-new=data]" : "[data-mk-new=design]").first();
      if (!(await card.count())) { issues.push({ sev: "med", tag, what: `Boards: no "${type}" card found` }); continue; }
      await card.click().catch((e) => issues.push({ sev: "med", tag, what: `Boards: ${type} card not clickable: ${e.message.split("\n")[0].slice(0, 80)}` })); await sleep(700);
      if (!(await sheetOpen())) { issues.push({ sev: "med", tag, what: `Boards: ${type} did not open a sheet` }); continue; }
      await snap(`sheet-${type.split(" ")[0]}`);
      // Escape
      await page.keyboard.press("Escape"); await sleep(500); const escClosed = !(await sheetOpen()); say(`${tag} ${type}: Escape closes sheet = ${escClosed}`); if (!escClosed) issues.push({ sev: "med", tag, what: `Boards: Escape does not close the ${type} sheet` });
      // scrim tap
      if (!escClosed) { await page.mouse.click(phone ? 195 : 1200, phone ? 30 : 300); await sleep(500); const sc = !(await sheetOpen()); say(`${tag} ${type}: scrim tap closes = ${sc}`); if (!sc) issues.push({ sev: "med", tag, what: `Boards: tapping outside does not close the ${type} sheet` }); if (!sc) await page.evaluate(() => document.querySelector("[data-mk-close]")?.click()); await sleep(400); }
      // empty submit
      await card.click().catch(() => {}); await sleep(600);
      const ask = page.locator(".mk-win button", { hasText: /Ask the Bot|Build|Create/ }).first();
      if (await ask.count()) { await ask.click().catch(() => {}); await sleep(700); const still = await sheetOpen(); const err = await page.locator(".mk-win").innerText().catch(() => ""); say(`${tag} ${type}: empty submit -> sheet still open=${still}`); await snap(`sheet-empty-submit-${type.split(" ")[0]}`); if (!still) issues.push({ sev: "med", tag, what: `Boards: ${type} submitted with an empty request (sheet closed, no message)` }); }
      // long + odd text, double click submit
      const ta = page.locator(".mk-win textarea").first(); if (await ta.count()) { await ta.fill(("Offer العربية 🎉 ").repeat(150).slice(0, 2000)); await snap(`sheet-long-${type.split(" ")[0]}`); if (await ask.count()) { await ask.dblclick().catch(() => {}); await sleep(2500); } }
      await sleep(500); if (await sheetOpen()) { await page.keyboard.press("Escape"); await sleep(400); }
      await go("make"); await snap(`boards-after-${type.split(" ")[0]}`);
    }
    const boards = await page.evaluate(async () => { try { const r = await fetch("/api/artifacts"); const j = await r.json(); return Array.isArray(j) ? j.length : (j.items || j.artifacts || []).length; } catch { return -1; } }); say(`${tag}: boards listed by API after double submit = ${boards}`);
    const cards = await page.locator("#view-body [data-live-open]").count(); say(`${tag}: board cards in UI = ${cards}`);
    const first = page.locator("#view-body [data-live-open]").first(); if (await first.count()) { await first.click().catch(() => {}); await sleep(1500); await snap("board-open"); await page.keyboard.press("Escape"); await sleep(400); }
    // ---- Costs
    const costsView = await page.evaluate(() => (document.querySelector("#nav-main [title=Costs]") || {}).dataset?.view || "spend"); say(`${tag}: Costs view id = ${costsView}`); const COST = costsView; await go(COST); await snap("costs-home"); const ctext = (await page.locator("#view-body").innerText().catch(() => "")).replace(/\s+/g, " "); say(`${tag} Costs text: ${ctext.slice(0, 260)}`);
    const btns = await page.locator("#view-body button:visible, #view-body a:visible, #view-body summary:visible, #view-body select:visible").count(); say(`${tag}: Costs clickable = ${btns}`);
    for (let i = 0; i < Math.min(btns, 14); i++) { const b = page.locator("#view-body button:visible, #view-body a:visible, #view-body summary:visible").nth(i); const lab = ((await b.innerText().catch(() => "")) || (await b.getAttribute("aria-label").catch(() => "")) || "?").replace(/\s+/g, " ").slice(0, 30); try { await b.click({ timeout: 2500 }); await sleep(500); await snap(`costs-click-${i}`); if (await sheetOpen()) { await page.keyboard.press("Escape"); await sleep(300); } } catch (e) { issues.push({ sev: "low", tag, what: `Costs: could not click "${lab}": ${e.message.split("\n")[0].slice(0, 70)}` }); } await go(COST); }
    for (const e of errs) issues.push({ sev: "low", tag, what: "browser error: " + e }); await ctx.close();
  }
  fs.writeFileSync(OUT + "/boards-costs.json", JSON.stringify({ log, issues }, null, 1)); say(`ISSUES ${issues.length}`); for (const i of issues) say(`ISSUE [${i.sev}] ${i.tag} ${i.what}`);
  await browser.close(); srv.kill("SIGKILL");
})().catch((e) => { console.error(e); process.exit(2); });
