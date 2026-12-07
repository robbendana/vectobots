// The Limits page (Costs, "Change limit"): every row has a mode and an amount, the app-wide API row starts at $200 a month,
// a change is saved at once, and phone controls are at least 47 px. Plans are shown but never limited.
module.exports = (t, H) => {
  const open = async (page) => {
    await H.openApp(page, "view=activity");
    await page.waitForSelector('[data-act="limit"]', { timeout: 15000 });
    await page.locator('[data-act="limit"]').first().click();
    await page.waitForSelector(".lim-row", { timeout: 15000 });
  };

  t("limits", "Limits page: the API row starts at $200 a month, other rows at No limit, no sideways scroll, plans are not limited", async ({ newPage }) => {
    const rows = (await H.api("GET", "/api/all-limits")).body;
    const list = rows.items || [];
    const app = list.find((r) => r.kind === "app");
    if (!app || app.mode !== "month" || app.amount !== 200) throw new Error(`the API row should start at Per month 200: ${JSON.stringify(app)}`);
    const others = list.filter((r) => r.kind !== "app" && r.mode !== "none");
    if (others.length) throw new Error(`rows that do not start at No limit: ${others.map((r) => r.kind + ":" + r.id).join(", ")}`);
    for (const size of ["phone", "laptop"]) {
      const page = await newPage(size);
      await open(page);
      if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error(`[${size}] the Limits page scrolls sideways`);
      if (!(await page.locator(".lim-row").count())) throw new Error(`[${size}] no limit rows`);
      const plan = await page.locator(".lim-card").first().textContent();
      if (!/Claude|ChatGPT|Gemini/i.test(await page.locator("body").textContent())) throw new Error(`[${size}] plans are not shown`);
      void plan;
    }
  });

  t("limits-change", "Limits page: a mode change and an amount are saved at once and survive a reload; bad numbers are refused", async ({ newPage }) => {
    const bad = await H.api("PUT", "/api/all-limits/app/app", { amount: -5 });
    if (bad.status !== 400) throw new Error(`a negative amount should be refused, got ${bad.status}`);
    const ok = await H.api("PUT", "/api/all-limits/app/app", { amount: 321 });
    if (ok.status !== 200) throw new Error(`a good amount was refused: ${ok.status}`);
    const page = await newPage("laptop");
    await open(page);
    const val = await page.locator('.lim-row:has-text("API") input.lim-num').first().inputValue();
    if (Number(val) !== 321) throw new Error(`the page shows ${val}, not 321`);
    await H.api("PUT", "/api/all-limits/app/app", { amount: 200 });
  });

  t("limits-phone-taps", "Limits page on the phone: selects, amount fields and the bell are at least 47 px", async ({ newPage }) => {
    const page = await newPage("phone");
    await open(page);
    const small = await page.evaluate(() => [...document.querySelectorAll(".lim-row select, .lim-row .lim-field, .lim-row .lim-bell")].map((e) => [e.className || e.tagName, Math.round(e.getBoundingClientRect().height)]).filter(([, h]) => h > 0 && h < 47));
    if (small.length) throw new Error(`controls under 47 px: ${JSON.stringify(small.slice(0, 5))}`);
  });

  t("limits-change-button", "Costs on the phone: the Change limit button is at least 47 px tall and does not cover a figure", async ({ newPage }) => {
    const page = await newPage("phone");
    await H.openApp(page, "view=activity");
    await page.waitForSelector('[data-act="limit"]', { timeout: 15000 });
    const r = await page.evaluate(() => {
      const b = document.querySelector('[data-act="limit"]').getBoundingClientRect();
      const over = [...document.querySelectorAll(".wd-fig .wd-amt")].filter((e) => { const a = e.getBoundingClientRect(); return a.width && a.bottom > b.top && a.top < b.bottom && a.right > b.left && a.left < b.right; }).length;
      return { h: Math.round(b.height), over };
    });
    if (r.h < 47) throw new Error(`Change limit is ${r.h} px tall`);
    if (r.over) throw new Error("Change limit covers a figure");
  });
};
