// Pictures of the REAL Code screen for starter templates and the host cards, from a running dev server (scripts/dev-server.sh).
//   E2E_PORT=3177 node tests/vc-templates-shots.js [outdir]      (env SIZES=mockup,larger  DEVICES=phone,laptop  ONLY=name,name)
// It starts two projects from templates, then draws: New project (with and without a template picked), To decide, Changes, Preview,
// the Deploy sheet with the three "Set up with Bots" cards (before and after one is prepared) and each starter on its own, at 412x915 and 1280x633.
// The dev server is a throwaway one with a throwaway data folder. Never run this against a server that holds real projects: it deletes the Code projects.
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const H = require("./e2e/helpers");
const OUT = process.argv[2] || path.join(require("os").tmpdir(), "vc-templates-shots");
fs.mkdirSync(OUT, { recursive: true });
const ONLY = (process.env.ONLY || "").split(",").filter(Boolean);
const TEXTS = (process.env.SIZES || "mockup,larger").split(",");
const DEVICES = (process.env.DEVICES || "phone,laptop").split(",");
const vc = (m, p, b) => H.api(m, `/api/vc/${p}`, b);
const VIEW = { phone: { width: 412, height: 915 }, laptop: { width: 1280, height: 633 } };
const AUTH = { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") };

(async () => {
  await H.api("PUT", "/api/settings", { first_run_done: "1" });
  if (!process.env.KEEP) for (const p of (await vc("GET", "projects")).body.projects) await vc("DELETE", `projects/${p.id}`);
  const crm = (await vc("POST", "templates/crm/start", { name: "Client CRM" })).body.project;
  const books = (await vc("POST", "templates/books/start", { name: "Income and expenses" })).body.project;
  const browser = await chromium.launch();
  const open = async (p, id) => { await p.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); }); await p.locator(`[data-vc="open"][data-id="${id}"]`).click(); await p.locator(".vx-role").first().waitFor({ state: "attached", timeout: 10000 }); await p.waitForTimeout(600); };
  const art = async (p, d, tab, id) => { await open(p, id); if (d === "phone") { await p.click('[data-vc="pane"][data-pane="art"]'); await p.waitForTimeout(300); } else if (await p.locator(".vx-faces-col").count()) await p.click('.vx-fold[data-vc="fold"]'); const dd = p.locator(".vx-tabdd .ch-dd"); if (await dd.isVisible().catch(() => false)) { await dd.click(); await p.locator(`.vx-tabdd [data-tab="${tab}"]`).click(); } else await p.locator(`.vx-tab[data-tab="${tab}"]`).click(); };
  const pickCurrency = async (scope) => { const g = scope.locator("#gate button.primary, #gate button").first(); if (await g.isVisible().catch(() => false)) await g.click(); };
  const SCREENS = [
    ["new-templates", async (p) => { await p.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); }); await p.locator('[data-vc="new"]').first().click(); await p.locator("[data-tpl]").first().waitFor(); }],
    ["new-template-picked", async (p) => { await p.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); }); await p.locator('[data-vc="new"]').first().click(); await p.locator('[data-tpl="books"]').click(); await p.waitForTimeout(200); }],
    ["to-decide-starter", async (p, d) => { await art(p, d, "decide", crm.id); await p.locator(".vx-dec").first().waitFor(); }],
    ["changes-starter", async (p, d) => { await art(p, d, "changes", crm.id); await p.locator('[data-vc="file"]').first().waitFor(); }],
    ["preview-starter", async (p, d) => { await art(p, d, "preview", crm.id); const f = p.frameLocator(".vx-frame iframe"); await f.locator("h1").waitFor(); await pickCurrency(f); await p.waitForTimeout(500); }],
    ["to-decide-after-prepare", async (p, d, fresh) => { await art(p, d, "decide", fresh.id); await p.locator(".vx-dec", { hasText: "Prepare for Netlify" }).waitFor(); }],
  ];
  const STAND = [["crm", "crm"], ["tracker", null], ["books", "books"], ["kpi", null]];
  const tracker = (await vc("POST", "templates/tracker/start", { name: "Client tracker" })).body.project;
  const kpi = (await vc("POST", "templates/kpi/start", { name: "KPI dashboard" })).body.project;
  const ids = { crm: crm.id, tracker: tracker.id, books: books.id, kpi: kpi.id };
  for (const dev of DEVICES) {
    const mk = async (text, theme) => {
      const ctx = await browser.newContext({ viewport: VIEW[dev], deviceScaleFactor: 1, hasTouch: dev === "phone", isMobile: dev === "phone", extraHTTPHeaders: AUTH });
      const page = await ctx.newPage(); page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
      await H.openApp(page, "view=code");
      await page.evaluate(([t, th]) => { MB.setTextSize(t); document.documentElement.dataset.theme = th; }, [text, theme]);
      return { ctx, page };
    };
    for (const [name, go] of SCREENS) {
      if (ONLY.length && !ONLY.includes(name)) continue;
      for (const text of TEXTS) {
        // These two need a project nobody has prepared yet, made before the page opens so the list shows it.
        let fresh = null;
        // A project that already has a build setup (package.json), so Prepare is not offered. Needs DATA_DIR of the dev server.
        if (name === "deploy-framework") {
          fresh = (await vc("POST", "templates/tracker/start", { name: "Framework site" })).body.project;
          const repo = path.join(process.env.DATA_DIR, "code", `local-${fresh.id}`, "repo"), cp = require("child_process");
          fs.writeFileSync(path.join(repo, "package.json"), '{"name":"site","scripts":{"build":"vite build"}}\n');
          cp.execFileSync("git", ["-C", repo, "add", "package.json"]); cp.execFileSync("git", ["-C", repo, "-c", "user.name=x", "-c", "user.email=x@x", "commit", "-qm", "add package.json"]);
        }
        if (/after-prepare/.test(name)) { fresh = (await vc("POST", "templates/books/start", { name: "Income and expenses" })).body.project; if (name.startsWith("to-decide")) await vc("POST", `projects/${fresh.id}/host-plans/netlify/prepare`, {}); }
        const { ctx, page } = await mk(text, "light");
        try { await go(page, dev, fresh); await page.waitForTimeout(400); await page.screenshot({ path: path.join(OUT, `${name}-${dev}-${text === "mockup" ? "normal" : text}-light.png`) }); }
        catch (e) { console.log(`FAILED ${name} ${dev} ${text}: ${String(e.message).split("\n")[0]}`); await page.screenshot({ path: path.join(OUT, `FAILED-${name}-${dev}-${text}.png`) }).catch(() => {}); }
        await ctx.close();
      }
    }
    // Each starter on its own page (as it runs when opened directly), English light, and one Spanish in dark.
    for (const [tid] of STAND) {
      if (ONLY.length && !ONLY.includes("standalone")) continue;
      for (const [lang, scheme] of [["en", "light"], ["es", "dark"]]) {
        if (lang === "es" && tid !== "books" && tid !== "kpi") continue;
        const ctx = await browser.newContext({ viewport: VIEW[dev], deviceScaleFactor: 1, colorScheme: scheme, extraHTTPHeaders: AUTH });
        const page = await ctx.newPage(); page.on("pageerror", (e) => console.log("PAGE ERROR", tid, e.message));
        page.on("request", (r) => { const u = new URL(r.url()); if (u.origin !== H.BASE) console.log("OUTSIDE REQUEST", r.url()); });
        await page.goto(`${H.BASE}/api/vc/projects/${ids[tid]}/preview/files/index.html?lang=${lang}`);
        await page.waitForTimeout(400);
        await pickCurrency(page); await page.waitForTimeout(300);
        await page.screenshot({ path: path.join(OUT, `app-${tid}-${dev}-${lang}-${scheme}.png`) });
        await ctx.close();
      }
    }
  }
  await browser.close();
})();
