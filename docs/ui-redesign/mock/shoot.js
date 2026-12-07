// Renders every mockup to a PNG: node docs/ui-redesign/mock/shoot.js
const { chromium } = require("playwright");
const path = require("path");
(async () => {
  const out = path.resolve(__dirname, "..", "mockups");
  const url = "file://" + path.resolve(__dirname, "index.html");
  const browser = await chromium.launch();
  for (const [kind, size] of [["desktop", { width: 1280, height: 800 }], ["phone", { width: 390, height: 844 }]]) {
    const page = await (await browser.newContext({ viewport: size, deviceScaleFactor: 2 })).newPage();
    await page.goto(url + (kind === "phone" ? "?phone=1" : ""));
    const names = await page.evaluate((k) => window.__screens[k], kind);
    for (const n of names) {
      await page.goto(`${url}?s=${n}${kind === "phone" ? "&phone=1" : ""}`);
      await page.waitForTimeout(150);
      await page.screenshot({ path: path.join(out, `${kind}-${n}.png`) });
    }
  }
  await browser.close();
})();
