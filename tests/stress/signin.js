#!/usr/bin/env node
// Plan sign-in dialog, driven only as far as the LINK step. Never opens the link, never types a code, always cancels.
// Env: SI_URL (default http://127.0.0.1:3200; any other port is refused unless SI_FAKE=1 for a fake-Bot dev server), SI_OUT.
const { chromium } = require("playwright"); const fs = require("fs"), os = require("os"), path = require("path");
const BASE = process.env.SI_URL || "http://127.0.0.1:3200"; if (!/^http:\/\/(127\.0\.0\.1|localhost):\d+/.test(BASE) || (!/:3200/.test(BASE) && !process.env.SI_FAKE)) { console.error("Refusing: test copy on 3200 only."); process.exit(64); }
const OUT = process.env.SI_OUT || path.join(os.tmpdir(), "signin-out"); fs.mkdirSync(OUT, { recursive: true }); const AUTH = "Basic " + Buffer.from("x:dev").toString("base64"); const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const PAGE_CHECKS = /const PAGE_CHECKS = `([\s\S]*?)`;\n/.exec(fs.readFileSync(path.join(__dirname, "run.js"), "utf8"))[1].replace(/\\\\/g, "\\");
const ALLOWED = /^https:\/\/(claude\.com|claude\.ai|console\.anthropic\.com|platform\.claude\.com|auth\.openai\.com)\//;
const log = []; const issues = []; const say = (m) => { console.log(m); log.push(m); }; let n = 0;
async function api(method, p) { const r = await fetch(BASE + "/api" + p, { method, headers: { Authorization: AUTH }, signal: AbortSignal.timeout(20000) }).catch(() => null); if (!r) return { status: 0 }; const t = await r.text(); let j = t; try { j = JSON.parse(t); } catch {} return { status: r.status, body: j }; }
(async () => {
  const provs = (await api("GET", "/providers")).body; const plans = provs.filter((p) => !p.apiKey && ["claude", "codex"].includes(p.harness)); say("Plan providers: " + plans.map((p) => `${p.id}(${p.ready ? "ready" : p.signedIn === false ? "sign-in needed" : "not ready"})`).join(", "));
  const browser = await chromium.launch();
  for (const kind of ["laptop", "phone"]) for (const theme of ["light", "dark"]) {
    const phone = kind === "phone"; const tag = `${kind}/${theme}`;
    const ctx = await browser.newContext({ viewport: phone ? { width: 390, height: 844 } : { width: 1280, height: 633 }, isMobile: phone, hasTouch: phone, extraHTTPHeaders: { Authorization: AUTH } });
    await ctx.addInitScript((t) => { try { localStorage.setItem("mb.lastSeen", String(Date.now())); localStorage.setItem("mb-theme", t); } catch {} }, theme);
    const page = await ctx.newPage(); page.setDefaultTimeout(6000); const errs = []; page.on("pageerror", (e) => errs.push(e.message)); page.on("console", (m) => { if (m.type() === "error" && !/favicon|404/.test(m.text())) errs.push(m.text().slice(0, 140)); }); page.on("popup", (p) => { issues.push({ sev: "high", tag, what: "a new tab opened by itself (the link must not open without a tap)" }); p.close().catch(() => {}); });
    await page.goto(BASE + "/"); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0); await sleep(800);
    const shot = async (name) => { const res = await page.evaluate(`(${PAGE_CHECKS})(${phone})`).catch(() => []); const f = `${String(++n).padStart(2, "0")}-${name}-${kind}-${theme}.png`; await page.screenshot({ path: `${OUT}/${f}` }).catch(() => {}); for (const r of res) issues.push({ sev: "low", tag, what: `${name}: ${r.check} ${r.sel || ""} ${r.detail || ""}`.slice(0, 190), shot: f }); return f; };
    const dlg = () => page.locator("#ai-add:visible"); const aia = (a) => page.locator(`#ai-add [data-aia="${a}"]`).first();
    const openDlg = async () => { await page.evaluate(() => { const b = MB.bots()[0]; MB.openBot(b.id); }); await sleep(700); await page.evaluate(() => openAiAdd("d")); await sleep(500); };
    await openDlg(); if (!(await dlg().count())) { issues.push({ sev: "med", tag, what: "provider dialog did not open" }); await ctx.close(); continue; }
    await shot("dialog-pick");
    // Key vs plan choice, then the plan list
    if (await aia("plan").count()) { await aia("plan").click(); await sleep(500); } await shot("plan-list");
    const rows = await page.locator("#ai-add .aia-plan").allInnerTexts(); say(`${tag}: plan rows: ${JSON.stringify(rows.map((r) => r.replace(/\s+/g, " ")))}`);
    for (const pr of plans) {
      const start = page.locator(`#ai-add [data-aia="plan-start"][data-aia-id="${pr.id}"]`); if (!(await start.count())) { issues.push({ sev: "med", tag, what: `no Sign in button for ${pr.id}` }); continue; }
      const t0 = Date.now(); await start.click(); await sleep(600); await shot(`starting-${pr.id}`);
      const link = page.locator("#ai-add .aia-open"); const got = await link.waitFor({ state: "visible", timeout: 30000 }).then(() => true).catch(() => false);
      say(`${tag} ${pr.id}: link step ${got ? "reached in " + Math.round((Date.now() - t0) / 1000) + " s" : "NOT reached in 30 s; message: " + (await page.locator("#aia-msg").innerText().catch(() => ""))}`);
      if (!got) { issues.push({ sev: "med", tag, what: `${pr.id}: no sign-in link within 30 s` }); await shot(`nolink-${pr.id}`); const b = aia("plan-back"); if (await b.count()) await b.click(); await sleep(500); continue; }
      const href = await link.getAttribute("href"); const hostOk = ALLOWED.test(href || ""); say(`${tag} ${pr.id}: link host ${hostOk ? "allowed" : "NOT ALLOWED: " + (href || "").slice(0, 50)}`); if (!hostOk) issues.push({ sev: "high", tag, what: `${pr.id}: unexpected link host` });
      const box = await link.boundingBox(); const vp = page.viewportSize(); if (!box || box.x < 0 || box.x + box.width > vp.width + 1 || box.y + box.height > vp.height) issues.push({ sev: "med", tag, what: `${pr.id}: "Open sign-in page" button not fully on screen (${box ? Math.round(box.x) + ".." + Math.round(box.x + box.width) + " x, y " + Math.round(box.y) : "none"})` });
      say(`${tag} ${pr.id}: steps text: ${(await page.locator("#ai-add .aia-steps").innerText().catch(() => "")).replace(/\s+/g, " ").slice(0, 200)}`);
      await shot(`link-step-${pr.id}`);
      // A. second tap on Sign in is not possible; Back cancels
      await aia("plan-back").click(); await sleep(1500); const st = (await api("GET", `/providers/${pr.id}/signin/status`)).body; say(`${tag} ${pr.id}: status after Back = ${JSON.stringify(st).slice(0, 100)}`); await shot(`after-back-${pr.id}`);
      if (st && st.status === "waiting") issues.push({ sev: "high", tag, what: `${pr.id}: sign-in still waiting after Back (login process may keep running)` });
      // B. start again, reload mid-wait, then Escape-close path
      await start.click().catch(() => {}); await link.waitFor({ state: "visible", timeout: 30000 }).catch(() => {}); await page.reload(); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0); await sleep(1500);
      const st2 = (await api("GET", `/providers/${pr.id}/signin/status`)).body; say(`${tag} ${pr.id}: status after reload mid-wait = ${JSON.stringify(st2).slice(0, 100)}`);
      await openDlg(); if (await aia("plan").count()) await aia("plan").click(); await sleep(400); await shot(`reopened-after-reload-${pr.id}`);
      // C. Start then Escape closes the dialog and cancels
      await start.click().catch(() => {}); await link.waitFor({ state: "visible", timeout: 30000 }).catch(() => {}); await page.keyboard.press("Escape"); await sleep(1500); const st3 = (await api("GET", `/providers/${pr.id}/signin/status`)).body; say(`${tag} ${pr.id}: status after Escape = ${JSON.stringify(st3).slice(0, 100)}`);
      if (await dlg().count()) { issues.push({ sev: "med", tag, what: "Escape did not close the sign-in dialog" }); }
      if (st3 && st3.status === "waiting") issues.push({ sev: "high", tag, what: `${pr.id}: still waiting after Escape (login process left running)` });
      await openDlg(); if (await aia("plan").count()) await aia("plan").click(); await sleep(400);
    }
    if (await dlg().count()) await page.keyboard.press("Escape");
    for (const e of errs) issues.push({ sev: "low", tag, what: "browser error: " + e }); await ctx.close();
  }
  // Final: nothing left waiting
  for (const pr of plans) { const s = (await api("GET", `/providers/${pr.id}/signin/status`)).body; say(`final ${pr.id}: ${JSON.stringify(s).slice(0, 90)}`); if (s && s.status === "waiting") await api("POST", `/providers/${pr.id}/signin/cancel`); }
  fs.writeFileSync(OUT + "/signin.json", JSON.stringify({ log, issues }, null, 1)); say(`ISSUES ${issues.length}`); issues.filter((i) => i.sev !== "low").forEach((i) => say(`ISSUE [${i.sev}] ${i.tag} ${i.what}`)); say(`(+${issues.filter((i) => i.sev === "low").length} low-priority layout flags in signin.json)`);
  await browser.close();
})().catch((e) => { console.error(e); process.exit(2); });
