const { vcTab, hoodPick } = require("./vc-pick");
// Draws every panel of web/features/code-hood.js against the pretend routes (tests/fixtures/vc-hood-mock.js) and takes pictures.
// No server needed.  node tests/vc-hood-shots.js [outdir]   (env ONLY=name,name SIZES=mockup,large,larger)
// The panel sits in a 440 px column on a laptop (like the Artifacts pane) and fills the screen on a phone.
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const mock = require("./fixtures/vc-hood-mock");
const WEB = path.join(__dirname, "..", "web"), OUT = process.argv[2] || "/mnt/project-files/vectocode/build-shots/hood";
const MIME = { ".css": "text/css", ".js": "text/javascript", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".png": "image/png" };
const CSS = ["styles.css", "faces.css", "sober.css", "controls.css", "standard.css", "features/settings.css", "features/frame.css", "features/finish.css", "features/tidy.css", "features/tidy-chat.css", "features/tidy-home.css", "features/tidy-pages.css", "features/tidy-settings.css", "features/code-hood.css"];
const PAGE = (text, theme) => `<!doctype html><html lang="en" data-text="${text}" data-theme="${theme}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">${CSS.map((c) => `<link rel="stylesheet" href="/${c}">`).join("")}<style>html,body{margin:0;background:var(--bg-1);color:var(--text);font-family:var(--font)}#host{padding:8px 0}@media(min-width:761px){#host{width:440px;border-left:1px solid var(--line);border-right:1px solid var(--line);min-height:100vh;box-sizing:border-box}}</style></head><body><div id="host"></div>
<script>window.MB={esc:s=>String(s??"").replace(/[&<>"']/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c])),toasts:[],toast(t){MB.toasts.push(t)},bot:(id)=>({b2:{name:"Pixel"},b3:{name:"Forge"},b4:{name:"Scout"}}[id]),
api:async(m,p,b)=>{const r=await fetch(p,{method:m,headers:b?{"content-type":"application/json"}:{},body:b?JSON.stringify(b):undefined});const d=await r.json().catch(()=>({}));if(!r.ok)throw Object.assign(new Error(d.error||"HTTP "+r.status),{status:r.status});return d}};</script>
<script src="/features/code-hood.js"></script></body></html>`;

async function open(browser, size, text, theme, o, sub) {
  const ph = size === "phone";
  const ctx = await browser.newContext({ viewport: ph ? { width: 412, height: 915 } : { width: 1280, height: 633 }, deviceScaleFactor: 1, permissions: ["clipboard-read", "clipboard-write"] });
  const page = await ctx.newPage();
  await page.route("http://vc.test/**", async (route) => {
    const u = new URL(route.request().url());
    if (u.pathname.startsWith("/api/")) return route.fallback();
    if (u.pathname === "/") return route.fulfill({ contentType: "text/html", body: PAGE(text, theme) });
    const f = path.join(WEB, u.pathname);
    if (fs.existsSync(f) && fs.statSync(f).isFile()) return route.fulfill({ contentType: MIME[path.extname(f)] || "application/octet-stream", body: fs.readFileSync(f) });
    route.fulfill({ status: 404, body: "" });
  });
  const m = await mock.install(page, o);
  page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
  await page.goto("http://vc.test/");
  // "sub" is the old name of a panel (prs, branches, history, checks, logs, files, terminal, goback, runs): the code that jumps by name (Deploy's "Open the proposal", the hint) lands on its section and segment.
  await page.evaluate((sub) => { const p = { id: "p1", name: "My coaching site" }; if (sub) MB.codeHood.go(p, sub); MB.codeHood.panel(document.getElementById("host"), p); }, sub || "files");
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
      if ([...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()) && !e.closest(".ch-vh")) {
        const r = parseFloat(cs.fontSize) / rem; if (!sc.some((x) => Math.abs(x - r) < .006)) out.push(`size ${r.toFixed(3)} ${e.className || e.tagName}`);
        if (![400, 600, 700].includes(+cs.fontWeight)) out.push(`weight ${cs.fontWeight} ${e.className}`);
        if (e.scrollWidth > e.clientWidth + 1 && cs.overflowX !== "visible" && !e.closest(".ch-pills, textarea, input, pre")) out.push(`cut ${e.className}: ${e.textContent.trim().slice(0, 20)}`);
      }
      if (e.matches("button, input, textarea, select, a.ch-ext") && e.type !== "file") { const b = e.getBoundingClientRect(), min = innerWidth <= 760 ? 47.5 : 43.5; if (b.width && Math.max(b.height, parseFloat(getComputedStyle(e, "::after").height) || 0) < min) out.push(`tap ${Math.round(b.height)} ${e.className || e.tagName}: ${(e.textContent || e.placeholder || "").trim().slice(0, 16)}`); }
      if (e.matches(".mb-btn") && e.getBoundingClientRect().height > 80) out.push("button wraps: " + e.textContent.trim());
      const b = e.getBoundingClientRect(); if (b.width && !e.closest(".ch-vh") && b.right > host.getBoundingClientRect().right + 1 && !e.closest(".ch-pills")) out.push(`past right edge ${e.tagName}.${e.className} ${(e.textContent || "").trim().slice(0, 12)}`);
    });
    const pills = document.querySelector(".ch-pills"); if (pills) { const t = [...pills.children].map((c) => Math.round(c.getBoundingClientRect().top)); if (new Set(t).size > 1) out.push("pills on two rows"); }
    return [...new Set(out)];
  });
  if (bad.length) console.log(`  ISSUES ${label}: ${bad.join(" | ")}`);
  return bad.length;
}
module.exports = { open, audit };

if (require.main === module) (async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  const SCREENS = ["prs", "branches", "history", "checks", "logs", "files", "terminal", "goback", "runs"];
  const only = process.env.ONLY && process.env.ONLY.split(","), sizes = process.env.SIZES ? process.env.SIZES.split(",") : ["mockup", "large", "larger"];
  let issues = 0;
  for (const sub of SCREENS) {
    if (only && !only.includes(sub)) continue;
    for (const size of ["phone", "laptop"]) for (const text of sizes) for (const theme of ["light", "dark"]) {
      if (theme === "dark" && text !== "larger") continue;
      const { ctx, page } = await open(browser, size, text, theme, {}, sub);
      issues += await audit(page, `${sub} ${size} ${text} ${theme}`);
      await page.screenshot({ path: path.join(OUT, `${sub}-${size}-${text}-${theme}.png`), fullPage: true });
      await ctx.close();
    }
  }
  // the second screens: one proposal, an open diff, a confirm step, an editor, the empty, the loading and the error state
  const extra = [
    ["prs-one", "prs", {}, async (p) => { await p.click('[data-act="open"]'); await p.waitForTimeout(400); await p.click('[data-act="pfile"]'); }],
    ["prs-confirm", "prs", {}, async (p) => { await p.click('[data-act="open"]'); await p.waitForTimeout(400); await p.click('[data-act="merge"]'); }],
    ["prs-blocked", "prs", { blockMerge: "Checks are still running. Wait for them to finish." }, async (p) => { await p.click('[data-act="open"]'); await p.waitForTimeout(400); }],
    ["history-confirm", "history", {}, async (p) => { await p.click('[data-act="revert"]'); }],
    ["files-edit", "files", {}, async (p) => { await p.click('[data-act="open"][data-p="index.html"]'); await p.waitForTimeout(300); await p.fill("#ch-ed", "<h1>Changed</h1>\n"); await p.click('[data-act="save"]'); }],
    ["terminal-run", "terminal", {}, async (p) => { await p.click('[data-act="fold"]'); await p.fill("#ch-cmd", "git status"); await p.click('[data-act="run"]'); await p.waitForTimeout(400); }],
    ["goback-confirm", "goback", {}, async (p) => { await p.click('[data-act="go"]'); }],
    ["goback-blocked", "goback", { noRollback: "The server could not find the files of this version." }, async () => {}],
    ["empty-prs", "prs", { empty: true }, async () => {}], ["empty-history", "history", { empty: true }, async () => {}], ["empty-terminal", "terminal", { empty: true }, async () => {}], ["empty-runs", "runs", { empty: true }, async () => {}],
    ["error-checks", "checks", { fail: /^checks/ }, async () => {}], ["error-runs", "runs", { fail: /^runs/ }, async () => {}],
    ["loading-prs", "prs", { slow: 4000 }, async () => {}],
  ];
  const wantExtra = !only || only.includes("extra");
  if (wantExtra) for (const [name, sub, o, go] of extra) for (const size of ["phone", "laptop"]) for (const text of sizes) for (const theme of ["light", "dark"]) {
    if (theme === "dark" && text !== "larger") continue;
    if (/^(empty|error|loading)/.test(name) && text === "large") continue;
    const { ctx, page } = await open(browser, size, text, theme, o, sub);
    await go(page); await page.waitForTimeout(300);
    issues += await audit(page, `${name} ${size} ${text} ${theme}`);
    await page.screenshot({ path: path.join(OUT, `${name}-${size}-${text}-${theme}.png`), fullPage: true });
    await ctx.close();
  }
  await browser.close(); console.log("done, screens with issues:", issues);
})();
