// Pictures of the Spanish app: 412x915 phone and 1280x633 laptop, light, Normal and Larger text.
//   PORT=3160 OUT=/some/dir node tests/i18n-shots.js   (a dev server must be running: scripts/dev-server.sh)
const { chromium } = require("playwright");
const PORT = process.env.PORT || "3160", OUT = process.env.OUT || "/tmp/i18n-shots";
require("fs").mkdirSync(OUT, { recursive: true });
const SIZES = { phone: { width: 412, height: 915 }, laptop: { width: 1280, height: 633 } };
const TEXT = { normal: "mockup", larger: "larger" };
const PAGES = [["today", "view=waiting"], ["library", "view=library"], ["more", "view=more"], ["settings-you", "settings:general"], ["settings-apps", "settings:accounts"], ["costs", "view=activity"], ["chat", "bot"], ["boards", "view=make"]];
(async () => {
  const browser = await chromium.launch();
  for (const [sn, vp] of Object.entries(SIZES)) for (const [tn, tv] of Object.entries(TEXT)) {
    const ctx = await browser.newContext({ viewport: vp, deviceScaleFactor: 2, locale: "es-MX", isMobile: sn === "phone", hasTouch: sn === "phone", extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    await ctx.addInitScript((tv) => { try { localStorage.setItem("mb-lang", "es"); localStorage.setItem("mb-text-size", tv); localStorage.setItem("mb-theme", "light"); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} }, tv);
    const page = await ctx.newPage();
    await page.goto(`http://127.0.0.1:${PORT}/`, { waitUntil: "load" });
    await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 20000 });
    for (const [name, where] of PAGES) {
      await page.keyboard.press("Escape");
      if (where === "bot") await page.evaluate(() => MB.openBot(MB.bots()[0].id));
      else if (where.startsWith("settings:")) await page.evaluate((id) => MB.openSettings(id), where.slice(9));
      else await page.evaluate((h) => { location.hash = h; }, where);
      await page.waitForTimeout(1100);
      await page.screenshot({ path: `${OUT}/${name}-${sn}-${tn}.png` });
    }
    await ctx.close();
  }
  await browser.close();
})();
