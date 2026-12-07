#!/usr/bin/env node
// Real contrast measurement from rendered pixels: screenshot each icon button/text box, take the background as the most common colour and the foreground as the pixel farthest from it, compute WCAG ratio. Fake Bots, own server. Env PX_OUT, PX_PORT.
const { chromium } = require("playwright"); const { spawn, execFileSync } = require("child_process"); const fs = require("fs"), os = require("os"), path = require("path");
const ROOT = path.resolve(__dirname, "..", ".."), PORT = process.env.PX_PORT || "3206", BASE = `http://127.0.0.1:${PORT}`, OUT = process.env.PX_OUT || path.join(os.tmpdir(), "px-out");
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64"); const sleep = (ms) => new Promise((r) => setTimeout(r, ms)); fs.mkdirSync(OUT + "/crops", { recursive: true });
const H = { Authorization: AUTH, "Content-Type": "application/json" };
(async () => {
  const d = fs.mkdtempSync(path.join(os.tmpdir(), "px-")); for (const x of ["bin", "data", "workspace"]) fs.mkdirSync(d + "/" + x); fs.symlinkSync(ROOT + "/scripts/fake-claude", d + "/bin/claude");
  const srv = spawn(ROOT + "/target/debug/botd", [], { cwd: d, stdio: "ignore", env: { ...process.env, PATH: d + "/bin:" + process.env.PATH, PORT, HOST: "127.0.0.1", AUTH_PASSWORD: "dev", DATA_DIR: d + "/data", WORKSPACE_DIR: d + "/workspace", WEB_DIR: ROOT + "/web", STARTER_BOTS: ROOT + "/deploy/starter-bots.json", USER_NAME: "Rob", BOTD_DEV_BOT_TOKEN: "x", SPEECH_PYTHON: "python3", SPEECH_WORKER: ROOT + "/scripts/fake-speech.py" } });
  for (let i = 0; i < 60; i++) { try { if ((await fetch(BASE + "/healthz")).ok) break; } catch {} await sleep(500); }
  await fetch(BASE + "/api/settings", { method: "PUT", headers: H, body: JSON.stringify({ first_run_done: "1" }) });
  const bots = await (await fetch(BASE + "/api/bots", { headers: H })).json(); const ids = bots.map((b) => b.id);
  const g = await (await fetch(BASE + "/api/groups", { method: "POST", headers: H, body: JSON.stringify({ name: "Research", lead: ids[0], members: ids }) })).json();
  await fetch(BASE + `/api/bots/${ids[0]}/messages`, { method: "POST", headers: H, body: JSON.stringify({ text: "hello" }) }); await sleep(3000);
  const py = `
import sys,json
from PIL import Image
from collections import Counter
def lin(c):
    c/=255
    return c/12.92 if c<=0.03928 else ((c+0.055)/1.055)**2.4
def L(p): return 0.2126*lin(p[0])+0.7152*lin(p[1])+0.0722*lin(p[2])
def ratio(a,b):
    x,y=L(a),L(b); return (max(x,y)+0.05)/(min(x,y)+0.05)
out=[]
for f in sys.argv[1:]:
    im=Image.open(f).convert('RGB'); px=list(im.get_flattened_data()) if hasattr(im,'get_flattened_data') else list(im.getdata()); bg=Counter(px).most_common(1)[0][0]
    far=max(px,key=lambda p:sum((p[i]-bg[i])**2 for i in range(3)))
    out.append([f,bg,far,round(ratio(bg,far),2)])
print(json.dumps(out))`;
  fs.writeFileSync(OUT + "/ratio.py", py);
  const browser = await chromium.launch(); const rows = []; let k = 0;
  for (const kind of ["laptop", "phone"]) for (const theme of ["light", "dark"]) {
    const phone = kind === "phone"; const ctx = await browser.newContext({ viewport: phone ? { width: 390, height: 844 } : { width: 1280, height: 633 }, isMobile: phone, hasTouch: phone, deviceScaleFactor: 2, extraHTTPHeaders: { Authorization: AUTH } });
    await ctx.addInitScript(([t, x]) => { try { localStorage.setItem("mb.lastSeen", String(Date.now())); localStorage.setItem("mb-theme", t); localStorage.setItem("mb-text-size", x); } catch {} }, [theme, phone ? "large" : "mockup"]);
    const page = await ctx.newPage(); await page.goto(BASE + "/"); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0); await sleep(800);
    const measure = async (screen, sel) => { const els = page.locator(sel); const n = Math.min(await els.count(), 25); const crops = []; for (let i = 0; i < n; i++) { const e = els.nth(i); if (!(await e.isVisible().catch(() => false))) continue; const label = ((await e.getAttribute("aria-label").catch(() => "")) || (await e.getAttribute("title").catch(() => "")) || (await e.innerText().catch(() => "")) || (await e.getAttribute("id").catch(() => "")) || sel).replace(/\s+/g, " ").slice(0, 28); const f = `${OUT}/crops/${++k}.png`; try { await e.screenshot({ path: f, timeout: 3000 }); crops.push([f, label]); } catch {} } if (!crops.length) return; const res = JSON.parse(execFileSync("python3", ["-I", OUT + "/ratio.py", ...crops.map((c) => c[0])]).toString()); res.forEach((r, i) => rows.push({ device: kind, theme, screen, label: crops[i][1], sel, bg: r[1], fg: r[2], ratio: r[3], crop: path.basename(r[0]) })); };
    const go = async (v) => { await page.evaluate((v) => { location.hash = "view=" + v; }, v); await sleep(1200); };
    // Group view (the room chat), its header and composer
    await page.evaluate((id) => { location.hash = "view=group&id=" + id; }, g.id); await sleep(1500); if (!(await page.locator("#view-body, #messages").count())) await go("group");
    for (const [screen, sel] of [["group-header", "#view-header button, #view-header .icon-btn, header button, header .icon-btn, .gc-head button, .gc-head .icon-btn"], ["group-composer", "#composer button, #composer .icon-btn, .composer button, #send, #attach-btn, #mic-btn, .mb-mic"], ["group-icons", "#view-body .icon-btn, #view-body svg"]]) await measure(screen, sel);
    await page.screenshot({ path: `${OUT}/group-${kind}-${theme}.png` });
    // Bot chat composer + header
    await page.evaluate((id) => MB.openBot(id), ids[1]); await sleep(1000);
    for (const [screen, sel] of [["chat-composer", "#composer button, .composer button, #send, #input"], ["chat-header", "#chat-more, #screen-btn, #bot-pill, #model-chip, header .icon-btn"]]) await measure(screen, sel);
    await page.screenshot({ path: `${OUT}/chat-${kind}-${theme}.png` });
    // Memory page and Today
    for (const v of ["memory", "today", "routines", "library", "waiting", "job"]) { await go(v); await measure(v + "-buttons", "#view-body .icon-btn, #view-body button.mb-btn, #view-body button.primary, #view-body .rt-plus"); }
    await ctx.close();
  }
  fs.writeFileSync(OUT + "/pixels.json", JSON.stringify(rows, null, 1)); const bad = rows.filter((r) => r.ratio < 3); console.log(`measured ${rows.length}, under 3:1 = ${bad.length}`); for (const r of bad) console.log(`${r.device}/${r.theme} ${r.screen} "${r.label}" ${r.ratio}:1 fg ${r.fg} on ${r.bg} (${r.crop})`);
  await browser.close(); srv.kill("SIGKILL");
})().catch((e) => { console.error(e); process.exit(2); });
