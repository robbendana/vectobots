// Sidebar pages and Settings tabs from the feature modules. Each is skipped until its module is merged.
module.exports = (t, H) => {
  const PAGES = [
    ["Waiting on you", /waiting/, "waiting"],
    ["Activity", /activity/, "activity"],
    ["Routines", /routines/, "routines"],
    ["Library", /library|files/, "library"],
    ["Memory", /memory/, "memory"],
  ];
  const TABS = [
    ["General", /^general$/, "general"],
    ["House rules", /house|lanes/, "house-rules"],
    ["Approval rules", /approval|^rules$/, "approval-rules"],
    ["Usage", /usage/, "usage"],
    ["Computer", /computer/, "computer"],
    ["Notifications", /notif/, "notifications"],
  ];

  // The body must show real content or a designed empty state, never a blank area or a failure note.
  async function checkBody(page, sel, label) {
    await H.waitFor(async () => (await page.locator(sel).innerText()).trim().length > 0, { timeout: 8000, what: `${label} to show something` });
    await H.sleep(400); // let live data settle
    const text = (await page.locator(sel).innerText()).trim();
    if (/failed to load|undefined|\[object/i.test(text)) throw new Error(`${label} shows an error: "${text.slice(0, 80)}"`);
    const visible = await page.locator(sel).evaluate((el) => el.getBoundingClientRect().height > 40);
    if (!visible) throw new Error(`${label} body is collapsed`);
    if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error(`${label} scrolls sideways`);
  }

  for (const [name, re, slug] of PAGES) {
    t("pages", name, async ({ newPage }) => {
      const probe = await newPage("desktop");
      await H.openApp(probe);
      const view = (await H.registry(probe)).views.find((v) => re.test(H.norm(v.title)) || re.test(v.id));
      if (!view) H.skip(`${name} page: module not merged yet`);
      for (const size of ["desktop", "phone"]) {
        const page = size === "desktop" ? probe : await newPage("phone");
        await H.openApp(page, `view=${view.id}`);
        await page.waitForSelector("#view:not([hidden])", { timeout: 8000 });
        await checkBody(page, "#view-body", name);
        await H.shot(page, `page-${slug}`);
      }
    });
  }

  for (const [name, re, slug] of TABS) {
    t("settings", `${name} tab`, async ({ newPage }) => {
      const probe = await newPage("desktop");
      await H.openApp(probe);
      const tab = (await H.registry(probe)).tabs.find((x) => re.test(H.norm(x.title)) || re.test(x.id));
      if (!tab) H.skip(`${name} tab: module not merged yet`);
      for (const size of ["desktop", "phone"]) {
        const page = size === "desktop" ? probe : await newPage("phone");
        let body = "#mb-tab-body";
        if (tab.id === "usage") {
          // Spending lives on Costs since 2026-11-17; same checks, clicked through the real screens.
          {
            await H.openApp(page, size === "desktop" ? "" : "view=waiting");
            if (size === "desktop") { await page.click("#nav-more"); await page.locator('[role="menuitem"]', { hasText: "Costs" }).click(); }
            else { await page.click('#tabbar [data-tab="more"]'); await page.click('.more-row[data-more="activity"]'); }
            await page.waitForSelector('[data-act="limit"]', { timeout: 8000 });
            await page.click('[data-act="limit"]');
            body = "#cs-limit-host";
          }
          await page.waitForSelector(body, { timeout: 8000 });
        } else {
          await H.openApp(page, "view=settings");
          await page.waitForSelector(`[data-stab="${tab.id}"]`, { timeout: 8000 });
          await page.click(`[data-stab="${tab.id}"]`);
          await page.waitForSelector(`[data-stab="${tab.id}"].on`, { timeout: 5000 });
        }
        await checkBody(page, body, `${name} tab`);
        await H.shot(page, `settings-${slug}`);
      }
    });
  }
};
