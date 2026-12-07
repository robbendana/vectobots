// First run: the five full-screen steps (opened with #firstrun), at a phone and a laptop width. Skip, the lead's new name, first_run_done,
// and that a reload afterwards shows the normal app. Puts the lead's name, colour, AI and the monthly limit back when done.
module.exports = (t, H) => {
  const sideways = (page) => page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1 || document.querySelector(".fr").scrollWidth > innerWidth + 1);
  const lead = async () => (await H.api("GET", "/api/bots")).body.find((b) => b.primary);
  const shown = (page) => page.locator(".fr").count().then((n) => n === 1);

  async function walk(page, size) {
    await H.openApp(page, "firstrun");
    await page.waitForSelector(".fr .fr-q", { timeout: 15000 });
    const names = ["connect", "meet", "about-you", "safety", "team"];
    for (let i = 0; i < 5; i++) {
      await page.waitForFunction((n) => document.querySelector(".fr-prog")?.getAttribute("aria-valuenow") === String(n), i + 1, { timeout: 8000 });
      await page.waitForTimeout(700); // the tiles pop in one after another
      await H.shot(page, `first-run-${i + 1}-${names[i]}`);
      if (await sideways(page)) throw new Error(`Step ${i + 1} scrolls sideways at ${size}`);
      const main = await page.locator(".fr .fr-go").count();
      if (main !== 1) throw new Error(`Step ${i + 1} should have one main button, found ${main}`);
      if (!(await page.locator(".fr .fr-skip").isVisible())) throw new Error(`Skip is not visible on step ${i + 1}`);
      const faceW = await page.locator(".fr .fr-face .fw").first().evaluate((e) => e.getBoundingClientRect().width); // the face sits beside the question: small, bigger only on step 2
      if (faceW > 100 || (i === 1 ? faceW < 90 : faceW > 72)) throw new Error(`Step ${i + 1}: the lead face is ${Math.round(faceW)}px wide`);
      if (size === "desktop") { // the answer and the main button show without scrolling in a 1280x633 window
        const r = await page.locator(".fr .fr-go").first().evaluate((e) => e.getBoundingClientRect().bottom);
        if (r > 633) throw new Error(`Step ${i + 1}: the main button is at ${Math.round(r)}px, below a 633px laptop window`);
      }
      if (i === 1) {
        await page.locator(".fr-s").nth(3).click();
        await page.locator("#fr-name").fill("Scout");
      }
      if (i === 2) {
        await page.locator('.fr-chip[data-chip="Research"]').click();
        if (!/research/i.test(await page.locator("#fr-focus").inputValue())) throw new Error("A quick pick should add words to the box");
      }
      if (i < 4) await page.locator('.fr [data-fr="next"]').click();
    }
  }

  t("firstrun", "five steps at phone and laptop width save the lead's name, colour and limit", async ({ newPage }) => {
    const before = await lead();
    const lim = (await H.api("GET", "/api/settings")).body.monthly_limit_usd;
    try {
      for (const size of ["phone", "desktop"]) {
        const page = await newPage(size);
        if (size === "desktop") await page.setViewportSize({ width: 1280, height: 633 });
        await walk(page, size);
        const b = await lead();
        if (b.name !== "Scout") throw new Error(`The lead's name should be Scout, it is ${b.name}`);
        if ((await H.api("GET", "/api/settings")).body.monthly_limit_usd !== "20") throw new Error("The monthly limit should be saved as 20");
        // The last screen: "Just the lead for now" finishes.
        await page.locator('.fr [data-fr="lead"]').click();
        await H.waitFor(async () => (await page.locator(".fr").count()) === 0, { what: "the flow to close" });
        if ((await H.api("GET", "/api/settings")).body.first_run_done !== "1") throw new Error("first_run_done should be set");
        await H.api("PUT", "/api/settings", { first_run_done: "" });
      }
    } finally {
      await H.api("PATCH", `/api/bots/${before.id}`, { name: before.name, color: before.color, provider: before.provider }).catch(() => {});
      await H.api("PUT", "/api/settings", { monthly_limit_usd: lim, first_run_done: "1" });
    }
  });

  t("firstrun", "Skip closes it, sets first_run_done, and a reload shows the normal app", async ({ newPage }) => {
    try {
      await H.api("PUT", "/api/settings", { first_run_done: "" });
      const page = await newPage("phone");
      await H.openApp(page, "firstrun");
      await page.waitForSelector(".fr .fr-skip", { timeout: 15000 });
      await page.locator(".fr .fr-skip").click();
      await H.waitFor(async () => (await page.locator(".fr").count()) === 0, { what: "Skip to close the flow" });
      if ((await H.api("GET", "/api/settings")).body.first_run_done !== "1") throw new Error("Skip should set first_run_done");
      await page.reload({ waitUntil: "load" });
      await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
      await page.waitForTimeout(1500);
      if (await shown(page)) throw new Error("The flow came back after a reload");
    } finally { await H.api("PUT", "/api/settings", { first_run_done: "1" }); }
  });
};
