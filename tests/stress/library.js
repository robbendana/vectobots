#!/usr/bin/env node
// Library viewers: every file kind, opened for real (tiles open in a new tab or download). Fake Bots, own dev server.
const { chromium } = require("playwright"); const { spawn, execFileSync } = require("child_process"); const fs = require("fs"), os = require("os"), path = require("path"), crypto = require("crypto");
const ROOT = path.resolve(__dirname, "..", ".."), PORT = process.env.LIB_PORT || "3196", BASE = `http://127.0.0.1:${PORT}`, OUT = process.env.LIB_OUT || path.join(os.tmpdir(), "lib-out");
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64"); const sleep = (ms) => new Promise((r) => setTimeout(r, ms)); fs.mkdirSync(OUT, { recursive: true });
const issues = []; const log = []; const say = (m) => { console.log(m); log.push(m); };
(async () => {
  const d = fs.mkdtempSync(path.join(os.tmpdir(), "lib-")); for (const x of ["bin", "data", "workspace", "f"]) fs.mkdirSync(d + "/" + x); fs.symlinkSync(ROOT + "/scripts/fake-claude", d + "/bin/claude");
  const srv = spawn(ROOT + "/target/debug/botd", [], { cwd: d, stdio: "ignore", env: { ...process.env, PATH: d + "/bin:" + process.env.PATH, PORT, HOST: "127.0.0.1", AUTH_PASSWORD: "dev", DATA_DIR: d + "/data", WORKSPACE_DIR: d + "/workspace", WEB_DIR: ROOT + "/web", STARTER_BOTS: ROOT + "/deploy/starter-bots.json", USER_NAME: "Rob", BOTD_DEV_BOT_TOKEN: "x", SPEECH_PYTHON: "python3", SPEECH_WORKER: ROOT + "/scripts/fake-speech.py" } });
  for (let i = 0; i < 60; i++) { try { if ((await fetch(BASE + "/healthz")).ok) break; } catch {} await sleep(500); }
  const H = { Authorization: AUTH, "Content-Type": "application/json" };
  await fetch(BASE + "/api/settings", { method: "PUT", headers: H, body: JSON.stringify({ first_run_done: "1" }) });
  const bots = await (await fetch(BASE + "/api/bots", { headers: H })).json();
  const F = d + "/f"; const ff = (args) => execFileSync("ffmpeg", ["-y", "-loglevel", "error", ...args]);
  ff(["-f", "lavfi", "-i", "testsrc=duration=3:size=320x240:rate=15", "-pix_fmt", "yuv420p", F + "/clip.mp4"]); ff(["-f", "lavfi", "-i", "sine=frequency=440:duration=2", F + "/tone.mp3"]); ff(["-f", "lavfi", "-i", "color=c=red:s=64x64", "-frames:v", "1", F + "/ok.png"]);
  const pdf = "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF"; fs.writeFileSync(F + "/doc.pdf", pdf);
  execFileSync("python3", ["-c", `import zipfile;z=zipfile.ZipFile('${F}/word.docx','w');z.writestr('[Content_Types].xml','<Types/>');z.writestr('word/document.xml','<w:document/>');z.close()`]);
  fs.writeFileSync(F + "/data.csv", "a,b\n1,2\n\"x,y\",3\n"); fs.writeFileSync(F + "/notes.md", "# Title\n\n- one\n- two\n"); fs.writeFileSync(F + "/plain.txt", "hello"); fs.writeFileSync(F + "/page.html", "<h1>hi</h1><script>document.title='RAN'</script>"); fs.writeFileSync(F + "/pic.svg", '<svg xmlns="http://www.w3.org/2000/svg" width="50" height="50"><script>document.title="RAN"</script><circle r="20" cx="25" cy="25"/></svg>');
  fs.writeFileSync(F + "/empty.txt", ""); fs.writeFileSync(F + "/corrupt.png", Buffer.concat([Buffer.from("\x89PNG\r\n\x1a\n", "latin1"), crypto.randomBytes(400)])); fs.writeFileSync(F + "/corrupt.mp4", crypto.randomBytes(3000)); fs.writeFileSync(F + "/corrupt.pdf", crypto.randomBytes(1500)); fs.writeFileSync(F + "/big.bin", crypto.randomBytes(6 * 1024 * 1024)); fs.writeFileSync(F + "/archive.zip", Buffer.from("PK\x03\x04junk", "latin1"));
  fs.writeFileSync(F + "/very-long-file-name-" + "x".repeat(120) + ".txt", "long name");
  const names = fs.readdirSync(F);
  for (const n of names) { const r = await fetch(BASE + `/api/bots/${bots[0].id}/files`, { method: "POST", headers: { Authorization: AUTH, "x-filename": encodeURIComponent(n), "Content-Type": "application/octet-stream" }, body: fs.readFileSync(F + "/" + n) }); if (!r.ok) say(`upload ${n}: HTTP ${r.status}`); }
  const files = await (await fetch(BASE + "/api/files", { headers: H })).json().catch(() => null);
  const list = Array.isArray(files) ? files : (files && (files.files || files.items)) || [];
  say(`Uploaded ${names.length} files; library API shows ${list.length}`);
  // 1. Raw HTTP check of every file: type, disposition, nosniff, scripts in html/svg
  const rows = [];
  for (const f of list) { const u = f.url || `/api/files/${f.id}`; const r = await fetch(BASE + u, { headers: { Authorization: AUTH } }).catch(() => null); if (!r) continue; const b = Buffer.from(await r.arrayBuffer()); rows.push({ name: f.name, kind: f.kind, inline: f.inline, status: r.status, type: r.headers.get("content-type"), disp: r.headers.get("content-disposition"), nosniff: r.headers.get("x-content-type-options"), csp: r.headers.get("content-security-policy"), bytes: b.length }); }
  fs.writeFileSync(OUT + "/http-matrix.json", JSON.stringify(rows, null, 1));
  for (const r of rows) { if (r.status !== 200) issues.push({ sev: "high", what: `File ${r.name} returned HTTP ${r.status}` }); if (/html|svg/.test(r.type || "") && r.inline && !r.csp && !/attachment/.test(r.disp || "")) issues.push({ sev: "high", what: `${r.name} is served inline as ${r.type} with no CSP: script inside would run on the app's own address` }); if (!r.nosniff && r.inline) issues.push({ sev: "low", what: `${r.name}: no X-Content-Type-Options header` }); }
  // 2. UI: open every tile and row, laptop + phone, grid + list
  const browser = await chromium.launch();
  for (const kind of ["laptop", "phone"]) {
    const ctx = await browser.newContext({ acceptDownloads: true, viewport: kind === "phone" ? { width: 390, height: 844 } : { width: 1280, height: 633 }, isMobile: kind === "phone", hasTouch: kind === "phone", extraHTTPHeaders: { Authorization: AUTH } });
    await ctx.addInitScript(() => { try { localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} });
    const page = await ctx.newPage(); page.setDefaultTimeout(6000); const errs = []; page.on("pageerror", (e) => errs.push(e.message)); page.on("console", (m) => { if (m.type() === "error") errs.push(m.text().slice(0, 140)); });
    await page.goto(BASE + "/"); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0); await sleep(700);
    await page.evaluate(() => { location.hash = "view=library"; }); await sleep(1500);
    const shot = async (n) => page.screenshot({ path: `${OUT}/${kind}-${n}.png` }).catch(() => {});
    await shot("library-grid");
    const tiles = await page.locator(".mbf-tile").count(); say(`${kind}: ${tiles} tiles`);
    if (tiles < names.length) issues.push({ sev: "med", what: `${kind}: library shows ${tiles} tiles for ${names.length} uploaded files` });
    for (let i = 0; i < tiles; i++) {
      const t = page.locator(".mbf-tile").nth(i); const nm = (await t.locator(".mbf-tile-name").innerText().catch(() => "?")).slice(0, 40);
      const link = t.locator(".mbf-tile-name"); let outcome = "";
      try {
        await link.scrollIntoViewIfNeeded(); const box = await link.boundingBox(); const stuck = await page.evaluate(([x, y]) => { const e = document.elementFromPoint(x, y); return e ? e.className + "" : "none"; }, [box.x + 5, box.y + 5]);
        const pop = ctx.waitForEvent("page", { timeout: 3500 }).catch(() => null); const dl = page.waitForEvent("download", { timeout: 3500 }).catch(() => null);
        await link.click({ timeout: 4000 }); const [p2, d2] = await Promise.all([pop, dl]);
        if (p2) { await p2.waitForLoadState("load", { timeout: 5000 }).catch(() => {}); const title = await p2.title().catch(() => ""); const txt = (await p2.evaluate(() => document.body && document.body.innerText).catch(() => "") || "").slice(0, 50).replace(/\s+/g, " "); outcome = `new tab "${title}" ${txt}`; if (title === "RAN") issues.push({ sev: "critical", what: `${nm}: script inside the file RAN when opened (${kind})` }); if (i < 14) await p2.screenshot({ path: `${OUT}/${kind}-open-${i}.png` }).catch(() => {}); await p2.close(); }
        else if (d2) outcome = `download ${d2.suggestedFilename().slice(0, 30)}`; else { outcome = "NOTHING happened"; issues.push({ sev: "med", what: `${kind}: clicking ${nm} did nothing (no tab, no download)` }); await shot(`nothing-${i}`); }
      } catch (e) { outcome = "FAILED " + e.message.split("\n")[0].slice(0, 80); issues.push({ sev: "med", what: `${kind}: could not click ${nm}: ${outcome}` }); await shot(`fail-${i}`); }
      say(`${kind} tile ${i} ${nm}: ${outcome}`);
      // the app page must still be on Library
      if (!/library/i.test(await page.evaluate(() => (document.getElementById("view-title") || {}).innerText || ""))) issues.push({ sev: "med", what: `${kind}: after opening ${nm} the app left Library` });
    }
    // list layout + tile menu actions (no delete confirm)
    const lay = page.locator('[data-layout]').last(); if (await lay.count()) { await lay.click().catch(() => {}); await sleep(600); await shot("library-list"); }
    const more = page.locator("[data-tile-menu]").first(); if (await more.count()) { await more.click().catch(() => {}); await sleep(500); await shot("tile-menu"); const items = await page.locator(".mbf-menu [role=menuitem], .mbf-menu a").allInnerTexts().catch(() => []); say(`${kind} tile menu items: ${JSON.stringify(items)}`); await page.keyboard.press("Escape"); }
    for (const e of errs) if (!/favicon/.test(e)) issues.push({ sev: "low", what: `${kind}: browser error: ${e}` });
    await ctx.close();
  }
  fs.writeFileSync(OUT + "/library.json", JSON.stringify({ log, issues }, null, 1));
  say(`ISSUES ${issues.length}`); for (const i of issues) say(`ISSUE [${i.sev}] ${i.what}`);
  await browser.close(); srv.kill("SIGKILL");
})().catch((e) => { console.error(e); process.exit(2); });
