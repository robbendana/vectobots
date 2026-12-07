#!/usr/bin/env node
// Round 2: tabs, refresh, offline recovery, odd uploads, Library viewers, deletes under open views, odd names, Settings walk, Boards. Fake Bots.
const { chromium, devices } = require("playwright");
const { spawn } = require("child_process");
const fs = require("fs"), os = require("os"), path = require("path");
const ROOT = path.resolve(__dirname, "..", "..");
const PORT = process.env.R2_PORT || "3193";
const BASE = `http://127.0.0.1:${PORT}`;
const OUT = process.env.R2_OUT || path.join(os.tmpdir(), "r2-out");
const ACTIONS = 0;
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

// ---------------------------------------------------------------- report
function report() {
  const order = { critical: 0, high: 1, medium: 2, low: 3 }; issues.sort((a, b) => order[a.severity] - order[b.severity]);
  const lines = [`# Diagnostic report: round 2 edge cases (Tier 1, fake Bots)`, ``, `Build 16abfcf. Monkey actions per device: ${ACTIONS}. Seed ${process.env.CHAOS_SEED || 42}. Issues: ${issues.length} (critical ${issues.filter((i) => i.severity === "critical").length}, high ${issues.filter((i) => i.severity === "high").length}, medium ${issues.filter((i) => i.severity === "medium").length}, low ${issues.filter((i) => i.severity === "low").length}).`, ``];
  issues.forEach((i, n) => lines.push(`## D${n + 1} [${i.severity.toUpperCase()}] ${i.title}`, `Area: ${i.area}. Seen ${i.count} time(s).`, i.detail ? `Detail: ${i.detail}` : "", i.repro ? `How to repeat: ${i.repro}` : "", i.shot ? `Picture: ${i.shot}` : "", ``));
  fs.writeFileSync(path.join(OUT, "DIAGNOSTIC.md"), lines.filter((l) => l !== undefined).join("\n")); fs.writeFileSync(path.join(OUT, "issues.json"), JSON.stringify(issues, null, 1));
  console.log(`REPORT written: ${issues.length} issues -> ${OUT}/DIAGNOSTIC.md`);
}


const { execFileSync } = require("child_process");
const TMP = fs.mkdtempSync(path.join(os.tmpdir(), "r2-files-"));
const f = (name, data) => { const p = path.join(TMP, name); fs.writeFileSync(p, data); return p; };
function makeFiles() {
  const out = {};
  out.empty_txt = f("empty.txt", "");
  out.zero_png = f("zero.png", "");
  out.fake_png = f("fake.png", "this is not an image");
  out.rtl_name = f("تقرير_الميزانية_2026.txt", "مرحبا بالعالم");
  out.emoji_name = f("😀🎉 plan 日本語 " + "x".repeat(80) + ".md", "# Hello\n\nEmoji name file");
  out.svg_script = f("evil.svg", '<svg xmlns="http://www.w3.org/2000/svg" width="200" height="200"><script>window.__svgxss=1</script><rect width="200" height="200" fill="red"/></svg>');
  out.pdf_ok = f("ok.pdf", "%PDF-1.1\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R/Size 4>>\n%%EOF\n");
  out.pdf_corrupt = f("corrupt.pdf", "%PDF-1.4\n garbage garbage \x00\x01\x02");
  out.pdf_empty = f("empty.pdf", "");
  out.csv_big = f("big.csv", "id,name,notes\n" + Array.from({ length: 60000 }, (_, i) => `${i},"Name ${i}","quote "" and, comma and é 😀"`).join("\n"));
  out.csv_odd = f("odd.csv", 'a,b\n"multi\nline",2\n"unterminated,3\n,,,\n' + "x".repeat(20000) + ",1\n");
  out.csv_wide = f("wide.csv", Array.from({ length: 300 }, (_, i) => "col" + i).join(",") + "\n" + Array.from({ length: 300 }, (_, i) => i).join(",") + "\n");
  out.docx_corrupt = f("corrupt.docx", Buffer.from("PK\x03\x04 not really a docx"));
  out.mp4_corrupt = f("corrupt.mp4", crypto_random(200000));
  out.png_corrupt = f("corrupt.png", Buffer.concat([Buffer.from("\x89PNG\r\n\x1a\n"), crypto_random(5000)]));
  out.mp3_corrupt = f("corrupt.mp3", crypto_random(50000));
  try {
    execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=duration=3:size=320x240:rate=15", "-pix_fmt", "yuv420p", path.join(TMP, "ok.mp4")]); out.mp4_ok = path.join(TMP, "ok.mp4");
    execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=3", path.join(TMP, "ok.mp3")]); out.mp3_ok = path.join(TMP, "ok.mp3");
    execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=red:s=6000x6000", "-frames:v", "1", path.join(TMP, "huge.png")]); out.png_huge = path.join(TMP, "huge.png");
    execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=blue:s=64x64", "-frames:v", "1", path.join(TMP, "tiny.png")]); out.png_ok = path.join(TMP, "tiny.png");
  } catch (e) { console.log("ffmpeg step failed:", e.message.split("\n")[0]); }
  try { execFileSync("python3", ["-c", `import zipfile;z=zipfile.ZipFile(r"${TMP}/ok.docx","w");z.writestr("[Content_Types].xml",'<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>');z.writestr("_rels/.rels",'<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>');z.writestr("word/document.xml",'<?xml version="1.0"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body><w:p><w:r><w:t>Hello docx</w:t></w:r></w:p></w:body></w:document>');z.close()`]); out.docx_ok = path.join(TMP, "ok.docx"); } catch (e) { console.log("docx step failed"); }
  return out;
}
function crypto_random(n) { return require("crypto").randomBytes(n); }

async function upload(botId, p) { const data = fs.readFileSync(p); const name = path.basename(p); return api("POST", `/bots/${botId}/files`, data, { headers: { "x-filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, timeout: 120000 }); }

const layoutIssues = async (page, kind, area, label, repro) => { const res = await page.evaluate(`(${PAGE_CHECKS})(${kind === "phone"})`).catch(() => []); const bad = res.filter((x) => /page-hscroll|window-off-screen|rows-overlap|off-screen-x|text-cut-x/.test(x.check) && !/rm-sr|sr-only/.test(x.sel)); for (const b of bad.slice(0, 2)) issue("medium", area + "-" + kind, `${label}: ${b.check} on ${b.sel}`, b.detail, await shot(page, `${area}-${kind}-layout`), repro); };
const errsOf = async (page, area, label, repro, kind) => { for (const e of page.log.errors.splice(0)) issue("medium", area + "-" + kind, `${label}: ${e.slice(0, 80)}`, e, await shot(page, `${area}-${kind}-err`), repro); for (const h of page.log.http.splice(0)) issue("high", area + "-" + kind, `${label}: server ${h}`, h, await shot(page, `${area}-${kind}-5xx`), repro); };

(async () => {
  await startServer(); process.on("exit", stopServer); await seedData();
  const browser = await chromium.launch(); const files = makeFiles(); const ids = bots.map((b) => b.id);
  try {
    // ------------------------------------------------ A. two tabs, refresh mid-reply, history, offline recovery
    { const { ctx, page: A } = await newCtx(browser, "laptop"); await load(A); const B = await ctx.newPage(); B.log = { errors: [], http: [] }; B.on("pageerror", (e) => B.log.errors.push("pageerror: " + e.message.slice(0, 120))); await B.goto(BASE + "/"); await B.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0); B.kind = "laptop";
      const bid = ids[3] || ids[2]; for (const p of [A, B]) { await p.evaluate((id) => MB.openBot(id), bid); await p.waitForSelector("#input", { state: "visible" }); }
      const tag = "Two tabs " + Date.now(); await A.fill("#input", "!slow 15\n" + tag); await A.keyboard.press("Enter"); await sleep(3000);
      const seenB = await B.evaluate((t) => document.body.innerText.includes(t), tag); if (!seenB) issue("medium", "tabs", "A message sent in one tab does not show in the other tab within 3 s", "", await shot(B, "tab-B-missing"), "Open the same chat in two tabs, send in one");
      await A.reload({ waitUntil: "load" }); await A.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0).catch(() => {}); await A.evaluate((id) => MB.openBot(id), bid); await sleep(18000);
      const txtA = await A.evaluate(() => document.body.innerText); const copies = (txtA.match(new RegExp(tag, "g")) || []).length; if (copies > 1) issue("medium", "tabs", `After a refresh mid-reply the message shows ${copies} times`, "", await shot(A, "refresh-dup"), "Send, refresh while the Bot works");
      if (!/Echo:|Slow done/.test(txtA)) issue("high", "tabs", "After a refresh mid-reply the final answer never appears", txtA.slice(-200), await shot(A, "refresh-lost"), "Send a slow message, refresh, wait");
      // offline mid reply then online
      const tag2 = "Offline mid " + Date.now(); await A.fill("#input", "!slow 8\n" + tag2); await A.keyboard.press("Enter"); await sleep(1500); await ctx.setOffline(true); await sleep(11000); await ctx.setOffline(false); await sleep(8000);
      const t2 = await A.evaluate(() => document.body.innerText); if (!/Slow done/.test(t2.split(tag2).pop() || "")) issue("high", "offline", "After going offline during a reply and back online, the finished answer does not appear without a refresh", "", await shot(A, "offline-mid-reply"), "Send a slow message, go offline 10 s, come back");
      for (let i = 0; i < 12; i++) { await A.goBack({ timeout: 1500 }).catch(() => {}); } for (let i = 0; i < 12; i++) { await A.goForward({ timeout: 1500 }).catch(() => {}); } const bl = await A.evaluate(() => (document.body.innerText || "").trim().length); if (bl < 15) issue("critical", "history", "Back and forward history leaves a blank screen", "", await shot(A, "history-blank"));
      await errsOf(A, "tabs", "tabs test", "", "laptop"); await ctx.close(); }
    // ------------------------------------------------ B. uploads and Library viewers
    for (const kind of ["laptop", "phone"]) {
      const { ctx, page } = await newCtx(browser, kind); await load(page); await page.evaluate((id) => MB.openBot(id), ids[0]); await page.waitForSelector("#input", { state: "visible" });
      const attachBtn = page.locator('button[aria-label*="ttach" i], #attach, .attach-btn').first();
      for (const key of ["empty_txt", "zero_png", "fake_png", "rtl_name", "emoji_name", "svg_script", "pdf_corrupt", "mp4_corrupt", "png_huge", "csv_big"]) { if (!files[key]) continue; try { const [fc] = await Promise.all([page.waitForEvent("filechooser", { timeout: 3000 }), attachBtn.click({ timeout: 3000 })]); await fc.setFiles(files[key]); await sleep(1500); await errsOf(page, "composer-upload", key, "Attach " + path.basename(files[key]) + " in the chat box", kind); await layoutIssues(page, kind, "composer-upload", key, "Attach " + path.basename(files[key])); const bubble = await shot(page, `${kind}-attach-${key}`); const t = await page.evaluate(() => document.body.innerText); if (/undefined|NaN|\[object/.test(t)) issue("medium", "composer-upload-" + kind, `Attaching ${key} shows broken text (undefined/NaN)`, "", bubble); await page.fill("#input", "").catch(() => {}); await page.evaluate(() => { document.querySelectorAll(".chip .x, [data-remove], .att-remove").forEach((b) => b.click()); }); } catch (e) { issue("medium", "composer-upload-" + kind, `Attach flow not reachable for ${key}: ${String(e.message).split("\n")[0].slice(0, 70)}`, "", await shot(page, `${kind}-attach-fail`)); } }
      // upload everything through the API, then open each in the Library
      const results = {}; for (const [k, p] of Object.entries(files)) { const r = await upload(ids[0], p); results[k] = r.status; if (r.status >= 500) issue("high", "upload-api", `Upload of ${k} answers ${r.status}`, JSON.stringify(r.body).slice(0, 120), null); }
      await page.evaluate(() => { location.hash = "view=library"; }); await sleep(2000); await shot(page, `${kind}-library-all`); await layoutIssues(page, kind, "library", "Library with every odd file", "Upload odd files, open Library");
      const tiles = await page.locator("[data-file]").count();
      for (let i = 0; i < Math.min(tiles, 30); i++) { try { await page.evaluate(() => { location.hash = "view=library"; }); await sleep(500); const t = page.locator("[data-file]").nth(i); const name = ((await t.innerText().catch(() => "")) || "").replace(/\s+/g, " ").slice(0, 40); await t.click({ timeout: 3000 }); await sleep(1600); const f = await shot(page, `${kind}-viewer-${i}`); const text = await page.evaluate(() => document.body.innerText); await errsOf(page, "library-viewer", name, "Open " + name + " in the Library", kind); await layoutIssues(page, kind, "library-viewer", name, "Open " + name); if (/undefined|NaN|\[object Object\]/.test(text)) issue("medium", "library-viewer-" + kind, `Viewer for ${name} shows broken text`, "", f); if (text.trim().length < 15) issue("high", "library-viewer-" + kind, `Viewer for ${name} is blank`, "", f, "Open " + name); await page.keyboard.press("Escape"); await sleep(300); const stuck = await page.evaluate(() => !!document.querySelector("#view:not([hidden]), .viewer:not([hidden]), .rv-wrap")); const closeBtn = page.locator('button[aria-label="Close"], #view-back, .mobile-back, [data-close]').first(); if (await closeBtn.count()) await closeBtn.click({ timeout: 1500 }).catch(() => {}); await sleep(300); } catch (e) { issue("medium", "library-viewer-" + kind, "A Library tile could not be opened or closed: " + String(e.message).split("\n")[0].slice(0, 70), "", await shot(page, `${kind}-viewer-stuck`)); } }
      const svgXss = await page.evaluate(() => window.__svgxss); if (svgXss) issue("critical", "library-viewer-" + kind, "A script inside an uploaded SVG ran in the app page", "", null);
      fs.writeFileSync(path.join(OUT, `upload-status-${kind}.json`), JSON.stringify(results, null, 1)); await ctx.close();
    }
    // ------------------------------------------------ C. deleting things other views use
    { const { ctx, page } = await newCtx(browser, "laptop"); await load(page); const b = (await api("POST", "/bots", { name: "Doomed", color: "#445566" })).body; const g = (await api("POST", "/groups", { name: "Doomed group", lead: b.id, members: [b.id, ids[0]] })).body; const h = (await api("POST", "/huddles", { name: "Doomed huddle", lead: b.id, members: [b.id, ids[0]] })).body;
      await page.evaluate((id) => MB.openBot(id), b.id); await page.waitForSelector("#input", { state: "visible" }); await api("DELETE", `/bots/${b.id}`); await sleep(4000); await page.fill("#input", "Anyone there?").catch(() => {}); await page.keyboard.press("Enter"); await sleep(2500);
      const txt = await page.evaluate(() => document.body.innerText); const f1 = await shot(page, "deleted-bot-open"); if (!/no longer|deleted|removed|gone|not found|couldn.t/i.test(txt)) issue("high", "delete", "A Bot deleted elsewhere stays open in the chat with no notice; sending then fails silently", txt.slice(-120), f1, "Open a Bot's chat, delete it from another tab, send a message");
      await errsOf(page, "delete", "Bot deleted while open", "Delete Bot in another tab", "laptop");
      for (const [kind, id] of [["groups", g && g.id], ["huddles", h && h.id]]) if (id) { await load(page); const hash = await page.evaluate(() => location.hash); await page.evaluate(({ kind, id }) => { location.hash = (kind === "groups" ? "group=" : "huddle=") + id; }, { kind, id }); await sleep(1000); await api("DELETE", `/${kind}/${id}`); await sleep(3500); const tt = await page.evaluate(() => document.body.innerText); if (tt.trim().length < 15) issue("high", "delete", `A ${kind.slice(0, -1)} deleted elsewhere leaves a blank screen`, "", await shot(page, `deleted-${kind}`)); await errsOf(page, "delete", `${kind} deleted while open`, "", "laptop"); }
      await ctx.close(); }
    // ------------------------------------------------ D. odd names: long, emoji, right-to-left; rapid repeats
    for (const kind of ["laptop", "phone"]) { const names = ["א".repeat(5) + " " + "مرحبا بك في الفريق", "😀".repeat(40), "N".repeat(400), "Ünï " + "wörd".repeat(60)]; const made = []; for (const n of names) { const r = await api("POST", "/bots", { name: n, color: "#778899" }); if (r.status >= 500) issue("high", "names", "Server error creating a Bot with name " + n.slice(0, 20), "", null); else if (r.ok) made.push(r.body.id); await api("POST", "/groups", { name: n, lead: ids[0], members: ids.slice(0, 2) }); await api("POST", "/huddles", { name: n, lead: ids[0], members: ids.slice(0, 2) }); await api("POST", "/rooms", { name: n, goal: n, lead: ids[0], members: ids.slice(0, 2), budgetUsd: 1 }); }
      const { ctx, page } = await newCtx(browser, kind); await load(page); await sleep(1200); await shot(page, `${kind}-odd-names-today`); await layoutIssues(page, kind, "names", "Odd names on Today", "Create Bots/groups with RTL, emoji and 400-character names");
      for (const v of ["library", "memory", "waiting", "activity"]) { await page.evaluate((v) => { location.hash = "view=" + v; }, v); await sleep(700); await layoutIssues(page, kind, "names", "Odd names on " + v, ""); }
      for (const id of made) { await page.evaluate((id) => MB.openBot(id), id); await sleep(500); await layoutIssues(page, kind, "names", "Odd Bot name in chat header", ""); await shot(page, `${kind}-odd-name-chat`); }
      await ctx.close(); }
    { const g = (await api("GET", "/groups")).body; const gl = Array.isArray(g) ? g : g.groups || []; if (gl[0]) { const r = await Promise.all(Array.from({ length: 80 }, (_, i) => api("POST", `/groups/${gl[0].id}/messages`, { text: "rapid " + i }))); const bad = r.filter((x) => x.status >= 500 || x.err); if (bad.length) issue("high", "api", `${bad.length} of 80 rapid group messages failed with a server error`, "", null); const dd = await Promise.all([api("DELETE", `/groups/${gl[0].id}`), api("DELETE", `/groups/${gl[0].id}`), api("PATCH", `/groups/${gl[0].id}`, { name: "x" })]); if (dd.some((x) => x.status >= 500)) issue("high", "api", "Deleting a group twice at once (or patching it while deleting) gives a server error", JSON.stringify(dd.map((x) => x.status)), null); } }
    // ------------------------------------------------ E. Settings walk and Boards/Library-from-Board
    for (const kind of ["laptop", "phone"]) { const { ctx, page } = await newCtx(browser, kind); await load(page); await page.evaluate(() => { location.hash = "view=settings"; }); await sleep(1000); const n = await page.locator("#view-body button:visible, #view-body select:visible, #view-body input:visible").count(); let clicked = 0;
      for (let i = 0; i < Math.min(n, 60); i++) { const el = page.locator("#view-body button:visible, #view-body select:visible, #view-body input:visible").nth(i); const label = ((await el.innerText().catch(() => "")) + (await el.getAttribute("aria-label").catch(() => "") || "")).toLowerCase(); if (/delete|remove|sign out|log out|reset|erase|clear|wipe|disconnect/.test(label)) continue; try { const tag = await el.evaluate((e) => e.tagName); if (tag === "SELECT") { const o = await el.locator("option").allInnerTexts(); await el.selectOption({ index: Math.floor(rnd() * o.length) }); } else if (tag === "INPUT" && !/checkbox|radio/.test(await el.getAttribute("type").catch(() => "") || "")) { await el.fill(pick(NASTY).slice(0, 100)); } else await el.click({ timeout: 1500 }); clicked++; await sleep(150); } catch {} await errsOf(page, "settings", "Settings control " + label.slice(0, 20), "Click every control in Settings", kind); }
      await shot(page, `${kind}-settings-after`); await layoutIssues(page, kind, "settings", "Settings after clicking everything", ""); console.log(kind, "settings controls clicked:", clicked);
      // Boards + Library from a Board
      await page.evaluate(() => { location.hash = "view=make"; }); await sleep(1000); await shot(page, `${kind}-boards`); await layoutIssues(page, kind, "boards", "Boards view", ""); const newB = page.locator('button:has-text("New board"), button:has-text("New"), [data-new-board]').first(); if (await newB.count()) { await newB.click({ timeout: 2000 }).catch(() => {}); await sleep(900); await shot(page, `${kind}-board-new`); await layoutIssues(page, kind, "boards", "New board window", "Open Boards, New board"); await page.keyboard.press("Escape"); }
      const libTab = page.locator('#tabbar [data-tab], #nav-main a, #nav-main button', { hasText: /Library/ }).first(); if (await libTab.count()) { await libTab.click().catch(() => {}); await sleep(900); const tl = await page.evaluate(() => (document.getElementById("view-title") || {}).innerText || ""); if (!/Library/i.test(tl)) issue("high", "boards-library", "Tapping Library while in Boards does not open Library (stuck)", "title: " + tl, await shot(page, `${kind}-library-stuck`), "Open Boards, then tap Library"); const back = page.locator('#nav-main a, #nav-main button, #tabbar [data-tab]', { hasText: /Boards/ }).first(); if (await back.count()) { await back.click().catch(() => {}); await sleep(900); const t2 = await page.evaluate(() => (document.getElementById("view-title") || {}).innerText || ""); if (!/Board/i.test(t2)) issue("medium", "boards-library", "Tapping Boards after Library does not return to Boards", "title: " + t2, await shot(page, `${kind}-boards-stuck`)); } }
      await ctx.close(); }
  } catch (e) { issue("critical", "harness", "Round 2 stopped: " + String(e.message).split("\n")[0], e.stack || "", null); }
  for (const p of panics().slice(0, 10)) issue("critical", "server", "Server panic: " + p.slice(0, 100), p, null);
  if (!(await serverAlive())) issue("critical", "server", "Server not answering after round 2", "", null);
  await browser.close(); report(); stopServer(); process.exit(0);
})().catch((e) => { console.error(e); stopServer(); process.exit(2); });
