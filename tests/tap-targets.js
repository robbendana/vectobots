// Measures the real tap area of every control on a phone (412 x 915) and lists the ones under 44 px.
// Needs a seeded dev server: scripts/dev-server.sh, then SHOTS_SEED_ONLY=1 node tests/ui-shots.js.
// Env: SHOTS_PORT (3150), TAP_MIN (44), TAP_SHOT_DIR (save a picture of each screen). Prints one line per control, grouped by selector.
const { chromium } = require("playwright");
const PORT = process.env.SHOTS_PORT || "3150";
const BASE = `http://127.0.0.1:${PORT}`;
const MIN = Number(process.env.TAP_MIN || 44);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// Runs in the page: every visible control, its box, and its invisible ::after tap area when it has one.
function measure(min) {
  const sel = 'button, a[href], input:not([type=hidden]), select, textarea, summary, [role=button], [role=tab], [role=switch], [data-act], label.switch';
  const out = [];
  const seen = new Set();
  const name = (el) => {
    const id = el.id ? "#" + el.id : "";
    const cls = [...el.classList].slice(0, 3).map((c) => "." + c).join("");
    const data = [...el.attributes].filter((a) => /^data-(act|tab|page|rm|view|toggle)/.test(a.name)).slice(0, 1).map((a) => `[${a.name}]`).join("");
    return el.tagName.toLowerCase() + id + cls + data;
  };
  for (const el of document.querySelectorAll(sel)) {
    const cs = getComputedStyle(el);
    if (cs.visibility === "hidden" || cs.display === "none" || cs.pointerEvents === "none") continue;
    const r = el.getBoundingClientRect();
    if (r.width < 2 || r.height < 2) continue;
    if (r.bottom < 0 || r.top > innerHeight * 3) continue;
    let l = r.left, t = r.top, rr = r.right, b = r.bottom;
    // An invisible tap area drawn by ::before or ::after counts too (its used box: left, top, width, height, transform).
    for (const which of ["::before", "::after"]) {
      const a = getComputedStyle(el, which);
      if (a.content === "none" || a.position !== "absolute" || a.pointerEvents === "none") continue;
      const aw = parseFloat(a.width), ah = parseFloat(a.height), al = parseFloat(a.left), at = parseFloat(a.top);
      if (!(aw > 0 && ah > 0 && Number.isFinite(al) && Number.isFinite(at))) continue;
      const tr = a.transform && a.transform !== "none" ? new DOMMatrix(a.transform) : new DOMMatrix();
      const bl = parseFloat(cs.borderLeftWidth) || 0, bt = parseFloat(cs.borderTopWidth) || 0;
      const x0 = r.left + bl + al + tr.m41, y0 = r.top + bt + at + tr.m42;
      l = Math.min(l, x0); t = Math.min(t, y0); rr = Math.max(rr, x0 + aw); b = Math.max(b, y0 + ah);
    }
    const w = Math.round((rr - l) * 10) / 10, h = Math.round((b - t) * 10) / 10;
    if (Math.min(w, h) >= min) continue;
    const key = name(el) + "|" + w + "x" + h;
    if (seen.has(key)) continue;
    seen.add(key);
    out.push({ sel: name(el), w, h, text: (el.getAttribute("aria-label") || el.textContent || el.title || "").trim().slice(0, 24) });
  }
  return out;
}

(async () => {
  const browser = await chromium.launch();
  const ctx = await browser.newContext({ viewport: { width: 412, height: 915 }, deviceScaleFactor: 2, isMobile: true, hasTouch: true, extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
  const page = await ctx.newPage();
  page.setDefaultTimeout(6000);
  page.on("dialog", (d) => d.dismiss().catch(() => {}));
  const all = new Map();
  const grab = async (screen) => {
    for (const m of await page.evaluate(measure, MIN)) { const k = m.sel + "|" + m.w + "x" + m.h; if (!all.has(k)) all.set(k, { ...m, screens: [screen] }); else all.get(k).screens.push(screen); }
    if (process.env.TAP_SHOT_DIR) await page.screenshot({ path: `${process.env.TAP_SHOT_DIR}/tap-${screen}.png` }).catch(() => {});
  };
  const fresh = async () => { await page.goto(BASE + "/", { waitUntil: "load" }); await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 }); await sleep(800); };
  await fresh();
  const views = await page.evaluate(() => MB._views.map((v) => v.id));
  const anchor = await page.evaluate(() => (MB.bots().find((b) => b.primary) || MB.bots()[0]).id);
  for (const v of views) { await page.evaluate((x) => { location.hash = "view=" + x; }, v); await sleep(900); await grab("view-" + v); }
  await page.evaluate(() => { location.hash = ""; });
  await page.evaluate((id) => MB.openBot(id), anchor); await sleep(1200); await grab("chat");
  await page.evaluate(() => document.getElementById("details-btn").click()).catch(() => {}); await sleep(900); await grab("about");
  await page.keyboard.press("Escape").catch(() => {});
  await fresh(); await page.evaluate(() => MB.openSettings()).catch(() => {}); await sleep(1200); await grab("settings");
  for (const id of ["you", "ai", "may", "notify", "computer"]) { await page.click(`.orow[data-page="${id}"]:not(.sub)`).catch(() => {}); await sleep(1000); await grab("settings-" + id); await fresh(); await page.evaluate(() => MB.openSettings()).catch(() => {}); await sleep(1000); }
  await fresh(); await page.evaluate(() => MB.openApps()).catch(() => {}); await sleep(1000); await grab("apps");
  await fresh(); await page.click('#tabbar [data-tab="more"]').catch(() => {}); await sleep(600); await grab("more-menu");
  const rows = [...all.values()].sort((a, b) => Math.min(a.w, a.h) - Math.min(b.w, b.h));
  console.log("| Control | Text | Size (px) | Screens |\n|---|---|---|---|");
  for (const r of rows) console.log(`| \`${r.sel}\` | ${r.text.replace(/\|/g, "/")} | ${r.w} x ${r.h} | ${[...new Set(r.screens)].slice(0, 3).join(", ")} |`);
  console.log(`\n${rows.length} control(s) under ${MIN} px`);
  await browser.close();
  process.exit(rows.length ? 1 : 0); // a control under the minimum fails the phone checks
})();
