// Draws every part of web/features/code-parts.js against the pretend routes (tests/fixtures/vc-parts-mock.js) and takes pictures.
// No server needed.  node tests/vc-parts-shots.js [outdir]   (env ONLY=name,name SIZES=mockup,large,larger)
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const mock = require("./fixtures/vc-parts-mock");
const WEB = path.join(__dirname, "..", "web"), OUT = process.argv[2] || "/mnt/project-files/vectocode/build-shots/code-parts";
const MIME = { ".css": "text/css", ".js": "text/javascript", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".png": "image/png" };
const CSS = ["styles.css", "faces.css", "sober.css", "controls.css", "standard.css", "features/settings.css", "features/frame.css", "features/finish.css", "features/tidy.css", "features/tidy-chat.css", "features/tidy-home.css", "features/tidy-pages.css", "features/tidy-settings.css", "features/code-parts.css"];
const PAGE = (text, theme, lang) => `<!doctype html><html lang="${lang || "en"}" data-text="${text}" data-theme="${theme}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">${CSS.map((c) => `<link rel="stylesheet" href="/${c}">`).join("")}<style>html,body{margin:0;background:var(--bg-1);color:var(--text);font-family:var(--font)}#host{padding:20px 14px}@media(min-width:761px){#host{padding:20px 28px}}</style></head><body><div id="host"></div>
<script>window.MB={esc:s=>String(s??"").replace(/[&<>"']/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c])),toast(){},openApps(){window.__apps=1},
api:async(m,p,b)=>{const r=await fetch(p,{method:m,headers:b?{"content-type":"application/json"}:{},body:b?JSON.stringify(b):undefined});const d=await r.json().catch(()=>({}));if(!r.ok)throw Object.assign(new Error(d.error||"HTTP "+r.status),{status:r.status,code:d.code,keys:d.keys});return d}};</script>
<script src="/features/code-parts.js"></script></body></html>`;

async function open(browser, size, text, theme, o, call) {
  const ph = size === "phone";
  const ctx = await browser.newContext({ viewport: ph ? { width: 412, height: 915 } : { width: 1280, height: 633 }, deviceScaleFactor: +process.env.DSF || 1 });
  const page = await ctx.newPage();
  await page.route("http://vc.test/**", async (route) => {
    const u = new URL(route.request().url());
    if (u.pathname.startsWith("/api/")) return route.fallback();
    if (u.pathname === "/") return route.fulfill({ contentType: "text/html", body: PAGE(text, theme, o && o.lang) });
    const f = path.join(WEB, u.pathname);
    if (fs.existsSync(f) && fs.statSync(f).isFile()) return route.fulfill({ contentType: MIME[path.extname(f)] || "application/octet-stream", body: fs.readFileSync(f) });
    route.fulfill({ status: 404, body: "" });
  });
  const m = await mock.install(page, o);
  page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
  await page.goto("http://vc.test/");
  // "record" stands for a function: go(id, info) and onView(view) push what they were told onto window.__go / window.__views; window.__ctl keeps what the part returned (Settings: back()).
  await page.evaluate(([fn, opts]) => {
    opts = { ...opts }; window.__go = []; window.__views = [];
    if (opts.go === "record") opts.go = (id, info) => window.__go.push([id, info]);
    if (opts.onView === "record") opts.onView = (v) => window.__views.push(v);
    window.__ctl = MB.codeParts[fn](document.getElementById("host"), { id: "p1", name: "My coaching site", color: "#7c5cff" }, opts);
  }, [call[0], call[1] || {}]);
  await page.waitForTimeout(500);
  return { ctx, page, m };
}
// Reports anything off the type scale or weights, too small to tap, cut, or scrolling sideways.
async function audit(page, label) {
  const bad = await page.evaluate(() => {
    const out = [], rem = parseFloat(getComputedStyle(document.documentElement).fontSize), sc = [12, 13, 14, 16, 18, 20, 24, 30].map((x) => x / 16);
    const host = document.getElementById("host");
    if (document.documentElement.scrollWidth > innerWidth + 1) out.push("page scrolls sideways");
    host.querySelectorAll("*").forEach((e) => {
      const cs = getComputedStyle(e);
      if ([...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) {
        const r = parseFloat(cs.fontSize) / rem; if (!/code|mono/i.test(cs.fontFamily) && !sc.some((x) => Math.abs(x - r) < .006)) out.push(`size ${r.toFixed(3)} ${e.className || e.tagName}`);
        if (![400, 600, 700].includes(+cs.fontWeight)) out.push(`weight ${cs.fontWeight} ${e.className}`);
        if (e.scrollWidth > e.clientWidth + 1 && cs.overflowX !== "visible" && !e.closest(".cp-tabs, textarea, input")) out.push(`cut ${e.className}: ${e.textContent.trim().slice(0, 20)}`);
      }
      if (e.matches("button, input, textarea") && e.type !== "file") { const b = e.getBoundingClientRect(), min = innerWidth <= 760 ? 47.5 : 43.5; if (b.width && Math.max(b.height, parseFloat(getComputedStyle(e, "::after").height) || 0) < min) out.push(`tap ${Math.round(b.height)} ${e.className || e.tagName}: ${(e.textContent || e.placeholder || "").trim().slice(0, 16)}`); }
      if (e.matches(".mb-btn") && e.getBoundingClientRect().height > 70) out.push("button wraps: " + e.textContent.trim());
      const b = e.getBoundingClientRect(); if (b.width && b.right > innerWidth + 1 && !e.closest(".cp-tabs")) out.push(`past right edge ${e.tagName}.${e.className} ${(e.textContent||'').trim().slice(0,12)}`);
    });
    const tabs = document.querySelector(".cp-tabs"); if (tabs) { const t = [...tabs.children].map((c) => Math.round(c.getBoundingClientRect().top)); if (new Set(t).size > 1) out.push("tabs on two rows"); }
    return [...new Set(out)];
  });
  if (bad.length) console.log(`  ISSUES ${label}: ${bad.join(" | ")}`);
  return bad.length;
}
module.exports = { open, audit };
if (require.main === module) (async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  // [picture name, part, options]. Settings is the five sections (on a phone a section opens by name; with none it shows the list); the rest are parts on their own.
  const SCREENS = [["settings-list", "settings", {}], ["settings-basics", "settings", { section: "basics" }], ["settings-keys", "settings", { section: "keys" }], ["settings-know", "settings", { section: "know" }], ["settings-spend", "settings", { section: "spend" }], ["settings-adv", "settings", { section: "adv" }],
    ["ready", "ready", {}], ["deploy", "deploy", {}], ["runs-on", "runsOn", {}], ["context", "context", {}], ["max", "max", {}], ["spend", "spend", {}], ["network", "network", {}], ["keys", "keysApps", {}]];
  const only = process.env.ONLY && process.env.ONLY.split(","), sizes = process.env.SIZES ? process.env.SIZES.split(",") : ["mockup", "large", "larger"];
  let issues = 0;
  for (const [name, fn, opts] of SCREENS) {
    if (only && !only.includes(name)) continue;
    for (const size of ["phone", "laptop"]) for (const text of sizes) for (const theme of ["light", "dark"]) {
      if (theme === "dark" && text !== "larger") continue;
      const { ctx, page } = await open(browser, size, text, theme, {}, [fn, opts]);
      issues += await audit(page, `${name} ${size} ${text} ${theme}`);
      await page.screenshot({ path: path.join(OUT, `${name}-${size}-${text}-${theme}.png`), fullPage: true });
      await ctx.close();
    }
  }
  await browser.close(); console.log("done, screens with issues:", issues);
})();
