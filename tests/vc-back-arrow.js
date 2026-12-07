// One back arrow in VectoCode Settings on a phone (412 wide): the top bar's arrow goes section -> Settings list -> project; Settings draws none of its own.
// On a laptop Settings keeps its own arrow. Needs a dev server: E2E_PORT=3177 node tests/vc-back-arrow.js (a project must exist, e.g. after tests/vc-final-shots.js).
const { chromium } = require("playwright");
const H = require("./e2e/helpers");
let bad = 0;
const ok = (c, m) => { console.log((c ? "PASS " : "FAIL ") + m); if (!c) bad++; };
(async () => {
  const browser = await chromium.launch();
  const ps = (await H.api("GET", "/api/vc/projects")).body.projects || [];
  if (!ps.length) { console.log("SKIP no project"); return void (await browser.close()); }
  for (const [dev, w, h] of [["phone", 412, 915], ["laptop", 1280, 800]]) {
    const page = await H.newPage(browser, dev === "phone" ? "mobile" : "desktop");
    await page.setViewportSize({ width: w, height: h });
    await H.openApp(page);
    await page.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); });
    await page.locator(`[data-vc="open"][data-id="${ps[0].id}"]`).click();
    await page.locator(".vx-role").first().waitFor({ state: "attached", timeout: 10000 });
    if (dev === "phone") await page.click('[data-vc="pane"][data-pane="chat"]').catch(() => {});
    await page.click('[data-vc="settings"]'); await page.locator(".sx").waitFor();
    const vis = (sel) => page.locator(sel).filter({ visible: true }).count();
    const own = () => vis("#vx-sback"), top = () => vis("#view .view-header .mobile-back");
    if (dev === "phone") {
      ok((await own()) === 0 && (await top()) === 1, "phone, Settings list: only the top bar arrow shows");
      await page.click('.sx-item[data-sec="keys"]'); await page.waitForTimeout(400);
      ok((await own()) === 0 && (await top()) === 1, "phone, inside a section: only the top bar arrow shows");
      await page.click("#view .view-header .mobile-back"); await page.waitForTimeout(400);
      ok((await page.locator(".sx-item").filter({ visible: true }).count()) >= 5 && (await vis(".sx h2, .vx-h1")) > 0, "back from a section goes to the Settings list");
      await page.click("#view .view-header .mobile-back"); await page.waitForTimeout(500);
      ok((await page.locator(".sx").count()) === 0 && (await page.locator(".vx-role").count()) > 0, "back from the Settings list goes to the project");
    } else {
      ok((await own()) === 1, "laptop: Settings keeps its own arrow");
      await page.click("#vx-sback"); await page.waitForTimeout(500);
      ok((await page.locator(".sx").count()) === 0, "laptop: its arrow goes back to the project");
    }
    await page.close();
  }
  await browser.close();
  console.log(bad ? "FAILED" : "all passed"); process.exit(bad ? 1 : 0);
})();
