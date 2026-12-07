#!/usr/bin/env node
// Edge-case and chaos test (Tier 1, fake Bots): human-like gestures, random tapping, offline, slow network, session expiry,
// uploads, API fuzzing and concurrency. Writes a diagnostic report. Env: CHAOS_PORT (3195), CHAOS_OUT, CHAOS_ACTIONS (400), CHAOS_SEED
const { chromium, devices } = require("playwright");
const { spawn } = require("child_process");
const fs = require("fs"), os = require("os"), path = require("path");

const ROOT = path.resolve(__dirname, "..", "..");
const PORT = process.env.CHAOS_PORT || "3195";
const BASE = `http://127.0.0.1:${PORT}`;
const OUT = process.env.CHAOS_OUT || path.join(os.tmpdir(), "chaos-out");
const ACTIONS = Number(process.env.CHAOS_ACTIONS || 400);
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
fs.mkdirSync(OUT + "/shots", { recursive: true });
// The layout checks live in run.js; reuse them as text.
const PAGE_CHECKS = /const PAGE_CHECKS = `([\s\S]*?)`;\n/.exec(fs.readFileSync(path.join(__dirname, "run.js"), "utf8"))[1].replace(/\\\\/g, "\\");
let seed = Number(process.env.CHAOS_SEED || 42);
const rnd = () => { seed = (seed * 1664525 + 1013904223) % 4294967296; return seed / 4294967296; };
const pick = (a) => a[Math.floor(rnd() * a.length)];

const issues = []; // { id, severity, area, title, detail, shot, repro }
let shotN = 0;
const issue = (severity, area, title, detail, shot, repro) => { const key = area + "|" + title; if (issues.find((i) => i.key === key)) { issues.find((i) => i.key === key).count++; return; } issues.push({ key, severity, area, title, detail: String(detail).slice(0, 400), shot, repro: repro || "", count: 1 }); console.log(`ISSUE [${severity}] ${area}: ${title}`); };
async function shot(page, label) { const f = `shots/${String(++shotN).padStart(3, "0")}-${label.replace(/\W+/g, "-").slice(0, 50)}.png`; await page.screenshot({ path: path.join(OUT, f) }).catch(() => {}); return f; }

async function api(method, p, body, opts = {}) {
  const headers = { ...(opts.noAuth ? {} : { Authorization: AUTH }), ...(opts.headers || {}) };
  let payload = body;
  if (body !== undefined && typeof body !== "string" && !Buffer.isBuffer(body)) { payload = JSON.stringify(body); headers["Content-Type"] = "application/json"; }
  try { const res = await fetch(BASE + "/api" + p, { method, headers, body: payload, signal: AbortSignal.timeout(opts.timeout || 20000) }); const t = await res.text(); let j = t; try { j = JSON.parse(t); } catch {} return { ok: res.ok, status: res.status, body: j, text: t }; }
  catch (e) { return { ok: false, status: 0, body: String(e.message), text: "", err: true }; }
}

// ---------------------------------------------------------------- server
let server, dataDir, serverLog = "";
async function startServer() {
  dataDir = fs.mkdtempSync(path.join(os.tmpdir(), "chaos-data-"));
  for (const d of ["bin", "data", "workspace"]) fs.mkdirSync(path.join(dataDir, d));
  fs.symlinkSync(path.join(ROOT, "scripts/fake-claude"), path.join(dataDir, "bin/claude"));
  server = spawn(path.join(ROOT, "target/debug/botd"), [], { cwd: dataDir, stdio: ["ignore", "pipe", "pipe"],
    env: { ...process.env, PATH: `${dataDir}/bin:${process.env.PATH}`, PORT, HOST: "127.0.0.1", AUTH_PASSWORD: "dev", DATA_DIR: dataDir + "/data", WORKSPACE_DIR: dataDir + "/workspace",
      WEB_DIR: path.join(ROOT, "web"), STARTER_BOTS: path.join(ROOT, "deploy/starter-bots.json"), USER_NAME: "Rob", BOTD_DEV_BOT_TOKEN: "dev-bot-token-0123456789", RUN_TIMEOUT_MINUTES: "30",
      SPEECH_PYTHON: "python3", SPEECH_WORKER: path.join(ROOT, "scripts/fake-speech.py"), TZ: "America/Mexico_City" } });
  const grab = (d) => { serverLog += d.toString(); if (serverLog.length > 400000) serverLog = serverLog.slice(-200000); };
  server.stderr.on("data", grab); server.stdout.on("data", grab);
  for (let i = 0; i < 60; i++) { try { if ((await fetch(BASE + "/healthz")).ok) break; } catch {} await sleep(500); }
  await api("PUT", "/settings", { first_run_done: "1" });
}
const stopServer = () => { try { server && server.kill("SIGKILL"); } catch {} try { fs.rmSync(dataDir, { recursive: true, force: true }); } catch {} };
const serverAlive = async () => { try { return (await fetch(BASE + "/healthz", { signal: AbortSignal.timeout(5000) })).ok; } catch { return false; } };
const panics = () => (serverLog.match(/panicked at [^\n]*/g) || []);

let bots = [];
async function seedData() {
  for (const [n, c] of [["Scout", "#2bb3d9"], ["Muse", "#9a6b3f"], ["Blip", "#d9534f"]]) await api("POST", "/bots", { name: n, color: c });
  bots = (await api("GET", "/bots")).body; const ids = bots.map((b) => b.id);
  await api("POST", "/groups", { name: "Launch crew", lead: ids[0], members: ids.slice(0, 3) });
  await api("POST", "/huddles", { name: "Pricing question", lead: ids[0], members: ids.slice(0, 3) });
  await api("POST", "/rooms", { name: "Workshop launch", goal: "Fill 40 seats.", members: ids.slice(0, 3), lead: ids[0], budgetUsd: 3 });
  for (const b of bots.slice(0, 2)) await api("POST", `/bots/${b.id}/messages`, { text: "!slow 1200\nWorking for a while." });
  await api("POST", `/bots/${ids[2]}/messages`, { text: `!tool Bash ${JSON.stringify({ command: "git push origin x" })}` });
  await sleep(2500);
}

const NASTY = ["", " ", "a".repeat(5000), "😀🎉👨‍👩‍👧‍👦🏳️‍🌈", "<script>window.__xss=1</script>", "<img src=x onerror=window.__xss=1>", "'; DROP TABLE bots; --", "{{7*7}} ${7*7} %s %n", "‮evil‬ rtl", "Ünïcödé ñandú 日本語 العربية", "null", "../../etc/passwd", "line1\nline2\n\n\nline5", "\u0000nul", "   leading and trailing   ", "Supercalifragilisticexpialidocious".repeat(20)];

// ---------------------------------------------------------------- 1. human monkey
async function newCtx(browser, kind, extra = {}) {
  const dev = kind === "phone" ? { viewport: { width: 390, height: 844 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2, userAgent: devices["iPhone 13"].userAgent } : { viewport: { width: 1280, height: 633 } };
  const ctx = await browser.newContext({ ...dev, extraHTTPHeaders: { Authorization: AUTH }, ...extra });
  await ctx.addInitScript(() => { try { localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} });
  const page = await ctx.newPage(); page.setDefaultTimeout(6000);
  page.log = { errors: [], http: [] };
  page.on("dialog", (d) => d.dismiss().catch(() => {}));
  page.on("console", (m) => { if (m.type() === "error" && !/favicon/.test(m.location().url || "")) page.log.errors.push("console: " + m.text().slice(0, 160)); });
  page.on("pageerror", (e) => page.log.errors.push("pageerror: " + e.message.slice(0, 160)));
  page.on("response", (r) => { if (r.status() >= 400 && r.status() < 500 && !/favicon/.test(r.url()) && r.status() !== 401) page.log.errors.push(`console: HTTP ${r.status()} ${r.request().method()} ${r.url().replace(BASE, "").slice(0, 80)}`); if (r.status() >= 500) page.log.http.push(`${r.status()} ${r.request().method()} ${r.url().replace(BASE, "")}`); });
  page.on("crash", () => issue("critical", "browser", "Page crashed", "renderer crash", null));
  page.kind = kind;
  return { ctx, page };
}
async function load(page) { await page.goto(BASE + "/", { waitUntil: "load" }); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 }); await sleep(500); }

async function monkey(browser, kind) {
  const { ctx, page } = await newCtx(browser, kind); await load(page);
  const trail = []; let blank = 0;
  for (let i = 0; i < ACTIONS; i++) {
    const before = page.log.errors.length, hb = page.log.http.length; let act = "";
    try {
      const targets = await page.evaluate(() => {
        const els = [...document.querySelectorAll("button, a[href], [role=button], [role=tab], [role=menuitem], summary, select, input:not([type=hidden]), textarea, [data-id], .bot-row, .wt-tile")];
        return els.map((e) => { const r = e.getBoundingClientRect(); const s = getComputedStyle(e); const ok = r.width > 2 && r.height > 2 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth && s.visibility !== "hidden" && s.display !== "none" && !e.disabled; const ext = e.tagName === "A" && /^https?:/.test(e.getAttribute("href") || "") && !e.href.startsWith(location.origin); const dl = e.hasAttribute("download"); return ok && !ext && !dl ? { x: Math.min(Math.max(r.left + r.width / 2, 1), innerWidth - 1), y: Math.min(Math.max(r.top + r.height / 2, 1), innerHeight - 1), tag: e.tagName.toLowerCase(), label: (e.getAttribute("aria-label") || e.title || e.textContent || e.id || "").trim().replace(/\s+/g, " ").slice(0, 30), type: e.type || "" } : null; }).filter(Boolean);
      });
      const r = rnd();
      if (!targets.length || r < 0.04) { act = "back"; await page.goBack({ timeout: 3000 }).catch(() => {}); }
      else if (r < 0.07) { act = "escape"; await page.keyboard.press("Escape"); }
      else if (r < 0.11) { act = "scroll"; await page.mouse.wheel(0, pick([-800, 600, 1500])); }
      else if (r < 0.13) { act = "reload"; await page.reload({ waitUntil: "load" }).catch(() => {}); }
      else if (r < 0.15) { act = "rotate"; const v = page.viewportSize(); await page.setViewportSize({ width: v.height, height: v.width }); }
      else {
        const t = pick(targets); act = `${t.tag}:${t.label}`;
        if ((t.tag === "input" || t.tag === "textarea") && !/checkbox|radio|file|button|submit/.test(t.type)) { await page.mouse.click(t.x, t.y); await page.keyboard.type(pick(NASTY).slice(0, 400), { delay: 0 }); if (rnd() < 0.5) await page.keyboard.press("Enter"); act += " (typed)"; }
        else if (t.tag === "select") { act += " (select)"; await page.mouse.click(t.x, t.y); }
        else {
          const k = rnd();
          if (page.kind === "phone") { if (k < 0.15) { await page.touchscreen.tap(t.x, t.y); await page.touchscreen.tap(t.x, t.y); act += " (double tap)"; } else if (k < 0.2) { await page.mouse.move(t.x, t.y); await page.mouse.down(); await sleep(700); await page.mouse.up(); act += " (long press)"; } else await page.touchscreen.tap(t.x, t.y); }
          else { if (k < 0.15) { await page.mouse.dblclick(t.x, t.y); act += " (dblclick)"; } else if (k < 0.2) { await page.mouse.click(t.x, t.y, { button: "right" }); act += " (right click)"; } else if (k < 0.25) { for (let q = 0; q < 6; q++) await page.mouse.click(t.x, t.y); act += " (6 rapid clicks)"; } else await page.mouse.click(t.x, t.y); }
        }
      }
      trail.push(act); if (trail.length > 12) trail.shift();
      await sleep(120 + Math.floor(rnd() * 250));
      await Promise.race([page.evaluate(() => 1), sleep(6000).then(() => { throw new Error("frozen"); })]);
      const body = await page.evaluate(() => (document.body.innerText || "").trim().length);
      if (body < 15) { if (++blank >= 2) { const f = await shot(page, `${kind}-blank`); issue("critical", "monkey-" + kind, "Screen went blank", "page text is empty after: " + trail.join(" > "), f, trail.join(" > ")); await load(page); blank = 0; } } else blank = 0;
      for (const e of page.log.errors.slice(before)) { const f = await shot(page, `${kind}-error`); issue(/pageerror/.test(e) ? "high" : "medium", "monkey-" + kind, "Browser error: " + e.slice(0, 90), e, f, trail.join(" > ")); }
      for (const h of page.log.http.slice(hb)) { const f = await shot(page, `${kind}-5xx`); issue("high", "monkey-" + kind, "Server error " + h, h, f, trail.join(" > ")); }
      if (i % 40 === 39) { const res = await page.evaluate(`(${PAGE_CHECKS})(${page.kind === "phone"})`).catch(() => []); const bad = res.filter((x) => /page-hscroll|window-off-screen|rows-overlap|ring-/.test(x.check)); for (const b of bad.slice(0, 3)) { const f = await shot(page, `${kind}-layout`); issue("medium", "layout-" + kind, `${b.check} on ${b.sel}`, b.detail, f, trail.join(" > ")); } }
      if (page.url() && !page.url().startsWith(BASE)) { issue("medium", "monkey-" + kind, "Left the app", page.url(), null, trail.join(" > ")); await load(page); }
    } catch (e) {
      const f = await shot(page, `${kind}-stuck`);
      issue(/frozen/.test(e.message) ? "critical" : "medium", "monkey-" + kind, /frozen/.test(e.message) ? "Page froze (no answer in 6 s)" : "Action failed: " + String(e.message).split("\n")[0].slice(0, 80), String(e.message).split("\n")[0], f, trail.join(" > "));
      try { await load(page); } catch {}
    }
    if (i % 50 === 49) { console.log(`monkey ${kind}: ${i + 1}/${ACTIONS}`); if (!(await serverAlive())) { issue("critical", "server", "Server stopped answering during tapping", "healthz failed", null, trail.join(" > ")); return; } }
  }
  await ctx.close();
}

// ---------------------------------------------------------------- 2. gestures and states
async function scenarios(browser) {
  // Double-tap send: one message or two?
  for (const kind of ["laptop", "phone"]) {
    const { ctx, page } = await newCtx(browser, kind); await load(page);
    await page.evaluate((id) => MB.openBot(id), bots[2].id); await page.waitForSelector("#input", { state: "visible" });
    const marker = "Double send " + Date.now();
    await page.fill("#input", marker); const send = page.locator("#send");
    if (kind === "phone") { const b = await send.boundingBox(); await page.touchscreen.tap(b.x + b.width / 2, b.y + b.height / 2); await page.touchscreen.tap(b.x + b.width / 2, b.y + b.height / 2); } else await send.dblclick();
    await sleep(2500);
    const msgs = (await api("GET", `/bots/${bots[2].id}/messages`)).body.filter((m) => m.role === "user" && (m.text || "").includes(marker));
    if (msgs.length > 1) issue("medium", "gestures-" + kind, "Double tap on Send sends the message twice", `${msgs.length} copies`, await shot(page, kind + "-double-send"), "Type a message, tap Send twice quickly");
    // Offline send
    await ctx.setOffline(true); await page.fill("#input", "Offline message"); await page.keyboard.press("Enter"); await sleep(2500);
    const f1 = await shot(page, kind + "-offline");
    const text1 = await page.evaluate(() => document.body.innerText);
    if (!/not sent|offline|retry|try again|no connection/i.test(text1)) issue("high", "offline-" + kind, "Sending while offline shows no clear 'not sent' or offline notice", "no text matched", f1, "Go offline, type, send");
    await ctx.setOffline(false); await sleep(3000);
    const text2 = await page.evaluate(() => document.body.innerText);
    if (!(await page.evaluate(() => typeof MB !== "undefined"))) issue("critical", "offline-" + kind, "App is dead after coming back online", "", await shot(page, kind + "-online-dead"));
    // Offline load (service worker or error page)
    await ctx.setOffline(true); await page.reload().catch(() => {}); await sleep(1500);
    const off = await page.evaluate(() => (document.body.innerText || "").trim().length).catch(() => 0);
    if (off < 15) issue("medium", "offline-" + kind, "Reloading the app while offline shows a blank page (no offline message)", "", await shot(page, kind + "-offline-reload"), "Go offline, reload");
    await ctx.setOffline(false);
    // Slow network
    const cdp = await ctx.newCDPSession(page); await cdp.send("Network.enable"); await cdp.send("Network.emulateNetworkConditions", { offline: false, latency: 800, downloadThroughput: 50 * 1024, uploadThroughput: 20 * 1024 });
    const t0 = Date.now(); await page.goto(BASE + "/", { waitUntil: "load", timeout: 60000 }).catch(() => {}); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 60000 }).catch(() => {});
    const dt = Date.now() - t0; const f2 = await shot(page, kind + "-slow-network");
    if (dt > 25000) issue("medium", "network-" + kind, `Slow connection (50 KB/s, 800 ms): app takes ${Math.round(dt / 1000)} s to show Bots`, "", f2, "Throttle to slow 3G and open the app");
    await cdp.send("Network.emulateNetworkConditions", { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
    // Rapid switching between Bots and views
    await load(page); const views = await page.evaluate(() => MB._views.map((v) => v.id).filter((v) => !/^(room|huddle|job|group|make)$/.test(v)));
    for (let i = 0; i < 60; i++) { if (rnd() < 0.5) await page.evaluate((id) => MB.openBot(id), pick(bots).id); else await page.evaluate((v) => { location.hash = "view=" + v; }, pick(views)); if (i % 3 === 0) await sleep(30); }
    await sleep(1200); const bodyLen = await page.evaluate(() => (document.body.innerText || "").trim().length); const errs = page.log.errors.splice(0);
    if (bodyLen < 15) issue("critical", "switching-" + kind, "Rapid switching between Bots and views leaves a blank screen", "", await shot(page, kind + "-switch-blank"));
    for (const e of errs) issue("medium", "switching-" + kind, "Error while switching rapidly: " + e.slice(0, 80), e, await shot(page, kind + "-switch-err"));
    // Back button through history
    for (let i = 0; i < 15; i++) await page.goBack({ timeout: 2000 }).catch(() => {});
    if (!page.url().startsWith(BASE)) issue("medium", "back-" + kind, "Back button leaves the app (no stable first screen)", page.url(), await shot(page, kind + "-back-exit"));
    // Keyboard-only (laptop): tab through and check focus stays visible and inside
    if (kind === "laptop") { await load(page); let lost = 0, invisible = 0; for (let i = 0; i < 90; i++) { await page.keyboard.press("Tab"); const st = await page.evaluate(() => { const a = document.activeElement; if (!a || a === document.body) return "none"; const s = getComputedStyle(a); const hasRing = (s.outlineStyle !== "none" && parseFloat(s.outlineWidth) > 0) || s.boxShadow !== "none"; return hasRing ? "ok" : "noring"; }); if (st === "none") lost++; if (st === "noring") invisible++; } if (invisible > 20) issue("medium", "keyboard", `Keyboard focus is not visible on ${invisible} of 90 Tab stops`, "", await shot(page, "keyboard-focus"), "Press Tab repeatedly"); if (lost > 30) issue("low", "keyboard", `Focus drops to the page on ${lost} of 90 Tab presses`, "", null); }
    // Rotate with a dialog open
    await load(page); await page.locator("#new-btn").click({ timeout: 3000 }).catch(() => {}); const v = page.viewportSize(); await page.setViewportSize({ width: v.height, height: v.width }); await sleep(500);
    const lay = await page.evaluate(`(${PAGE_CHECKS})(${kind === "phone"})`); const bad = lay.filter((x) => /window-off-screen|page-hscroll/.test(x.check)); if (bad.length) issue("medium", "rotate-" + kind, "A dialog does not fit after rotating the screen", bad[0].detail, await shot(page, kind + "-rotate-dialog"), "Open New Bot, rotate");
    await ctx.close();
  }
  // Session expiry: every request answers 401 mid-use
  for (const kind of ["laptop", "phone"]) {
    const { ctx, page } = await newCtx(browser, kind); await load(page);
    await page.route("**/api/**", (r) => r.fulfill({ status: 401, body: "Unauthorized" }));
    await page.evaluate((id) => MB.openBot(id), bots[0].id).catch(() => {}); await page.fill("#input", "Hello after expiry").catch(() => {}); await page.keyboard.press("Enter"); await sleep(3000);
    const t = await page.evaluate(() => document.body.innerText).catch(() => "");
    const f = await shot(page, kind + "-session-expired");
    if (!/sign in|log in|session|expired|password|unauthori/i.test(t)) issue("high", "session-" + kind, "When the session expires nothing tells the user to sign in again", "no sign-in or expiry text after 401 on every call", f, "Make the server answer 401, then send a message");
    await ctx.close();
  }
  // Huge text typed into the box, and a very long paste
  { const { ctx, page } = await newCtx(browser, "phone"); await load(page); await page.evaluate((id) => MB.openBot(id), bots[0].id); await page.waitForSelector("#input", { state: "visible" });
    await page.fill("#input", ("Línea larga con emoji 😀 y palabra " + "x".repeat(300) + "\n").repeat(60)); await sleep(500);
    const h = await page.evaluate(() => { const c = document.getElementById("composer").getBoundingClientRect(); const i = document.getElementById("input").getBoundingClientRect(); return { top: c.top, ch: c.height, ih: i.height, vh: innerHeight }; });
    if (h.ch > h.vh * 0.5) issue("medium", "composer", `A long message makes the box take ${Math.round(h.ch / h.vh * 100)}% of the phone screen`, JSON.stringify(h), await shot(page, "phone-composer-huge"), "Paste a long text into the box on a phone");
    await page.keyboard.press("Enter"); await sleep(1500); await shot(page, "phone-huge-message-sent"); await ctx.close(); }
}

// ---------------------------------------------------------------- 3. API edge cases
async function apiFuzz() {
  const ids = bots.map((b) => b.id); const fiveXX = [];
  const note = (r, what) => { if (r.status >= 500 || r.err) fiveXX.push(`${what} -> ${r.status || r.body}`); };
  const gets = ["/bots", "/groups", "/huddles", "/rooms", "/rules", "/settings", "/waiting", "/tasks?limit=5", "/routines", "/memory/scope/" + ids[0], "/caps", "/files", "/boards", "/costs", "/usage", "/apps", "/vault", "/search?q=test", "/nope", "/bots/doesnotexist", "/bots/doesnotexist/messages", "/groups/zzz", "/huddles/zzz", "/rooms/zzz"];
  for (const g of gets) { const r = await api("GET", g); note(r, "GET " + g); if (r.status === 200 && /panicked|stack backtrace/.test(r.text)) fiveXX.push("GET " + g + " leaks a panic"); }
  for (const g of gets.slice(0, 6)) { const r = await api("GET", g, undefined, { noAuth: true }); if (r.status !== 401) issue("critical", "api-auth", `GET ${g} without sign-in answers ${r.status}, not 401`, "", null); }
  const wrongAuth = await api("GET", "/bots", undefined, { noAuth: true, headers: { Authorization: "Basic " + Buffer.from("x:wrong").toString("base64") } }); if (wrongAuth.status !== 401) issue("critical", "api-auth", `Wrong password answers ${wrongAuth.status}`, "", null);
  const bodies = [{}, [], null, "garbage{", { name: null }, { name: "" }, { name: "a".repeat(100000) }, { name: "x", color: "not-a-color" }, { name: NASTY[4] }, { name: "\u0000" }, { text: NASTY[2] }, { members: "nope" }, { members: [], lead: "x" }, { budgetUsd: -5 }, { budgetUsd: 1e308 }, { budgetUsd: "free" }, { lead: ids[0], members: [ids[0], ids[0], ids[0]] }];
  for (const p of ["/bots", "/groups", "/huddles", "/rooms", "/rules", "/waiting", "/routines", `/bots/${ids[0]}/messages`, `/bots/${ids[0]}/profile`, "/settings"]) for (const b of bodies) { const r = await api(p === "/settings" || p.endsWith("/profile") ? "PUT" : "POST", p, typeof b === "string" ? b : b === null ? "null" : b); note(r, `${p} ${JSON.stringify(b).slice(0, 40)}`); }
  for (const m of ["DELETE", "PATCH", "PUT"]) for (const p of ["/bots", "/healthz", "/bots/" + ids[0]]) { const r = await api(m, p, {}); note(r, `${m} ${p}`); }
  // 1 MB and 20 MB bodies
  note(await api("POST", `/bots/${ids[0]}/messages`, { text: "m".repeat(1_000_000) }), "1 MB message");
  note(await api("POST", `/bots/${ids[0]}/messages`, { text: "m".repeat(20_000_000) }, { timeout: 60000 }), "20 MB message");
  // Uploads
  const up = async (name, data, label) => { const r = await api("POST", `/bots/${ids[0]}/files`, data, { headers: { "x-filename": name, "Content-Type": "application/octet-stream" }, timeout: 120000 }); note(r, "upload " + label); return r; };
  await up("empty.txt", Buffer.alloc(0), "empty file");
  await up("../../evil.txt", Buffer.from("x"), "path traversal name");
  const trav = await up("..%2F..%2Fevil.txt", Buffer.from("x"), "encoded traversal");
  await up("ünï 日本語 😀.pdf", Buffer.from("%PDF-1.1\n%%EOF"), "unicode name");
  await up("a".repeat(400) + ".txt", Buffer.from("x"), "400-char name");
  await up("fake.png", Buffer.from("this is not a png"), "text named png");
  const big = await up("big.bin", Buffer.alloc(60 * 1024 * 1024, 1), "60 MB file"); if (big.status === 200 || big.status === 201) issue("medium", "upload", "A 60 MB upload is accepted with no size limit message", "", null, "Upload a very large file");
  const huge = await up("huge.bin", Buffer.alloc(300 * 1024 * 1024, 1), "300 MB file"); if (huge.status === 200 || huge.status === 201) issue("high", "upload", "A 300 MB upload is accepted (no size limit: disk can fill)", "", null);
  if (fs.existsSync(path.join(os.tmpdir(), "evil.txt")) || fs.existsSync(path.join(dataDir, "evil.txt"))) issue("critical", "upload", "File name with ../ escapes the upload folder", "", null);
  // Concurrency
  const par = await Promise.all(Array.from({ length: 60 }, (_, i) => api("POST", `/bots/${ids[1]}/messages`, { text: "parallel " + i }))); par.forEach((r, i) => note(r, "parallel msg " + i));
  const created = await Promise.all(Array.from({ length: 20 }, (_, i) => api("POST", "/bots", { name: "Parallel " + i, color: "#123456" }))); created.forEach((r, i) => note(r, "parallel bot " + i));
  const names = (await api("GET", "/bots")).body.map((b) => b.name); if (new Set(names).size !== names.length) issue("low", "api", "Two Bots can have the same name (no duplicate check)", "", null);
  for (const c of created) if (c.ok && c.body && c.body.id) await api("DELETE", `/bots/${c.body.id}`);
  for (const f of fiveXX.slice(0, 25)) issue("high", "api", "Server error on bad or odd input: " + f.slice(0, 90), f, null);
  if (!(await serverAlive())) issue("critical", "api", "Server stopped answering after the API tests", "", null);
  for (const p of panics().slice(0, 10)) issue("critical", "server", "Server panic: " + p.slice(0, 100), p, null);
}

// ---------------------------------------------------------------- report
function report() {
  const order = { critical: 0, high: 1, medium: 2, low: 3 }; issues.sort((a, b) => order[a.severity] - order[b.severity]);
  const lines = [`# Diagnostic report: edge-case and chaos test (Tier 1, fake Bots)`, ``, `Build 16abfcf. Monkey actions per device: ${ACTIONS}. Seed ${process.env.CHAOS_SEED || 42}. Issues: ${issues.length} (critical ${issues.filter((i) => i.severity === "critical").length}, high ${issues.filter((i) => i.severity === "high").length}, medium ${issues.filter((i) => i.severity === "medium").length}, low ${issues.filter((i) => i.severity === "low").length}).`, ``];
  issues.forEach((i, n) => lines.push(`## D${n + 1} [${i.severity.toUpperCase()}] ${i.title}`, `Area: ${i.area}. Seen ${i.count} time(s).`, i.detail ? `Detail: ${i.detail}` : "", i.repro ? `How to repeat: ${i.repro}` : "", i.shot ? `Picture: ${i.shot}` : "", ``));
  fs.writeFileSync(path.join(OUT, "DIAGNOSTIC.md"), lines.filter((l) => l !== undefined).join("\n")); fs.writeFileSync(path.join(OUT, "issues.json"), JSON.stringify(issues, null, 1));
  console.log(`REPORT written: ${issues.length} issues -> ${OUT}/DIAGNOSTIC.md`);
}

(async () => {
  await startServer(); process.on("exit", stopServer); await seedData();
  const browser = await chromium.launch();
  const only = process.env.CHAOS_ONLY || "monkey,scenarios,api";
  try {
    if (only.includes("api")) await apiFuzz();
    if (only.includes("scenarios")) await scenarios(browser);
    if (only.includes("monkey")) { await monkey(browser, "laptop"); await monkey(browser, "phone"); }
    for (const p of panics().slice(0, 10)) issue("critical", "server", "Server panic: " + p.slice(0, 100), p, null);
  } catch (e) { issue("critical", "harness", "Test run stopped: " + String(e.message).split("\n")[0], e.stack || "", null); }
  await browser.close(); report(); stopServer(); process.exit(0);
})().catch((e) => { console.error(e); stopServer(); process.exit(2); });
