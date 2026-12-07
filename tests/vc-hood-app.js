const { vcTab, hoodPick } = require("./vc-pick");
// The real app (a running dev server) with the pretend VectoCode routes: checks that "Show details" in the project header adds the
// "Under the hood" tab to the Artifacts tabs, and takes pictures of the hook-up.   SHOTS_PORT=3177 node tests/vc-hood-app.js [outdir]
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const vcMock = require("./fixtures/vc-mock"), hoodMock = require("./fixtures/vc-hood-mock");
const PORT = process.env.SHOTS_PORT || "3177", BASE = `http://127.0.0.1:${PORT}`;
const OUT = process.argv[2] || "/mnt/project-files/vectocode/build-shots/hood";
let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };
(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  for (const [size, vp] of [["phone", { width: 412, height: 915 }], ["laptop", { width: 1280, height: 633 }]]) for (const text of ["mockup", "larger"]) {
    const ctx = await browser.newContext({ viewport: vp, extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    const page = await ctx.newPage();
    page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
    await page.addInitScript((t) => { try { if (!sessionStorage.getItem("seeded")) { localStorage.clear(); localStorage.setItem("mb-text-size", t); sessionStorage.setItem("seeded", "1"); } } catch {} }, text);
    await page.goto(BASE + "/");
    await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
    const bots = (await (await page.request.get(BASE + "/api/bots")).json()).map((b) => ({ id: b.id, name: b.name, color: b.color, shape: b.shape }));
    await vcMock.install(page, { bots }); await hoodMock.install(page, {});
    await page.goto(BASE + "/#view=code&id=p1"); await page.reload();
    await page.waitForSelector(".vx-top", { timeout: 15000 });
    if (size === "phone") await page.click('.vx-sw[data-pane="art"]').catch(() => {});
    if (text === "larger") await page.evaluate(() => document.documentElement.setAttribute("data-text", "larger"));
    // Project tabs: six now (Artifacts, Decide, Changes, Preview, Setup, Deploy). On a phone they sit in a dropdown, on a laptop they wrap in view.
    const tabN = (await page.locator(".vx-tab").count());
    ok(tabN === 6, `${size} ${text}: six tabs while details are off (${tabN})`);
    ok((await page.locator('.ch-detsw[aria-checked="false"]').count()) === 1, `${size} ${text}: the Show details switch is in the header`);
    await page.screenshot({ path: path.join(OUT, `app-off-${size}-${text}-light.png`) });
    await page.click(".ch-detsw"); await page.waitForTimeout(300);
    ok((await page.locator(".vx-tab").count()) === 7 && (await page.locator('.vx-tab[data-tab="hood"]').count()) === 1, `${size} ${text}: the Under the hood tab appears`);
    if (size === "phone") {
      ok((await page.locator(".vx-tabdd .ch-dd").count()) === 1 && (await page.locator(".vx-tabdd .ch-dd").isVisible()), `${size} ${text}: the tabs are one dropdown on a phone`);
      await page.click(".vx-tabdd .ch-dd"); await page.click('.vx-tabdd [data-tab="hood"]');
    } else {
      // visible wrapping tabs: every tab on screen, none cut off, nothing scrolling sideways
      const vis = await page.$$eval(".vx-tab", (x) => x.map((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.right <= innerWidth + 1 && r.left >= 0; }));
      ok(vis.every(Boolean) && (await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1)), `${size} ${text}: all seven tabs are in view on a laptop (they wrap)`);
      await page.click('.vx-tab[data-tab="hood"]');
    }
    await page.waitForSelector("#ch-dd"); await page.waitForTimeout(500);
    await page.screenshot({ path: path.join(OUT, `app-on-${size}-${text}-light.png`) });
    await hoodPick(page, "history"); await page.waitForTimeout(500);
    ok((await page.locator("#ch-dd").innerText()).trim() === "History" && (await page.locator("[data-seg]").count()) === 4, `${size} ${text}: a section in the dropdown opens (History, with its four segments)`);
    if (text === "mockup") {
      await page.reload(); await page.waitForSelector(".vx-top");
      ok((await page.locator('.vx-tab[data-tab="hood"]').count()) === 1, `${size}: the switch is remembered after a reload`);
      await page.click(".ch-detsw"); await page.waitForTimeout(300);
      ok((await page.locator(".vx-tab").count()) === 6 && (await page.locator('.vx-tab[data-tab="hood"]').count()) === 0, `${size}: switching off removes the tab`);
    }
    await ctx.close();
  }
  await browser.close(); console.log(fails ? `${fails} FAILED` : "all passed"); process.exit(fails ? 1 : 0);
})();
