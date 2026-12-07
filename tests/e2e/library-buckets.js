// P8: the Library groups its files under Today, Yesterday, Last 7 days, This month and Older, and the groups follow the Bot and type filters.
// The ages are made up in the browser (the file list is rewritten on its way in); nothing on the server changes. Phone and laptop, three text sizes.
const BASIC = "Basic " + Buffer.from("x:dev").toString("base64");
const TEXTS = ["mockup", "large", "larger"];
const DAY = 86400000;
const WANT = ["Today", "Yesterday", "Last 7 days", "This month", "Older"];

module.exports = (t, H) => {
  const setText = (page, v) => page.evaluate((x) => MB.setTextSize(x), v);
  async function upload(botId, name) {
    const res = await fetch(`${H.BASE}/api/bots/${botId}/files`, { method: "POST", headers: { Authorization: BASIC, "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body: "# Bucket check\n" });
    if (res.status !== 201) throw new Error(`Could not upload ${name}: ${res.status}`);
  }
  // The five files made for this check, by name, get these ages (in days). Everything else keeps its real age.
  const AGES = { today: 0, yesterday: 1, week: 3, month: 12, older: 90 };
  const fake = (page, stamp) => page.route((u) => u.pathname === "/api/files", async (route) => {
    if (route.request().method() !== "GET" || route.request().url().includes("trash")) return route.continue();
    const res = await route.fetch();
    const j = await res.json();
    for (const f of j) for (const [k, d] of Object.entries(AGES)) if (f.name === `bucket-${k}-${stamp}.md`) f.at = Date.now() - d * DAY - 60000;
    await route.fulfill({ response: res, json: j });
  });

  for (const size of ["phone", "laptop"]) {
    t("library-buckets", `files sit under date headings, newest group first, at three text sizes (${size})`, async ({ newPage }) => {
      const anchor = await H.botByName("Anchor");
      const stamp = `${Date.now() % 1000000}-${size}`;
      for (const k of Object.keys(AGES)) await upload(anchor.id, `bucket-${k}-${stamp}.md`);
      const page = await newPage(size);
      await fake(page, stamp);
      await H.openApp(page, "view=library");
      await page.locator("#mbf-q").waitFor({ state: "visible", timeout: 15000 });
      await page.locator("#mbf-q").fill(`-${stamp}`);
      for (const layout of ["grid", "list"]) {
        await page.locator(`[data-layout="${layout}"]`).click();
        for (const text of TEXTS) {
          await setText(page, text);
          await H.sleep(300);
          const heads = await page.locator(".mbf-bucket").allInnerTexts();
          if (heads.join(",") !== WANT.join(",")) throw new Error(`[${size}/${layout}/${text}] the headings read "${heads.join(", ")}", expected "${WANT.join(", ")}"`);
          // Each heading holds exactly its own file.
          for (const k of Object.keys(AGES)) {
            const h = WANT[Object.keys(AGES).indexOf(k)];
            const inside = await page.evaluate(({ h, k, stamp }) => {
              const head = document.querySelector(`.mbf-bucket[data-bucket="${h}"]`);
              const box = head?.nextElementSibling;
              return !!box && box.textContent.includes(`bucket-${k}-${stamp}.md`) && box.querySelectorAll(".mbf-tile, .mbf-lib-row").length === 1;
            }, { h, k, stamp });
            if (!inside) throw new Error(`[${size}/${layout}/${text}] "${h}" does not hold just bucket-${k}`);
          }
          const sideways = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
          if (sideways) throw new Error(`[${size}/${layout}/${text}] the Library scrolls sideways`);
          // A heading starts on the same left edge as the other Library labels, and is whole.
          const bad = await page.evaluate(() => [...document.querySelectorAll(".mbf-bucket")].filter((e) => e.scrollWidth > e.clientWidth + 1 || e.getBoundingClientRect().right > innerWidth).length);
          if (bad) throw new Error(`[${size}/${layout}/${text}] a date heading is cut`);
        }
        await H.shot(page, `library-buckets-${size}-${layout}`);
      }
      // A filter keeps the groups it still has: a type that matches nothing here leaves none; the Bot filter keeps them.
      await setText(page, "mockup");
      if (size === "laptop") {
        await page.locator("#mbf-bot").selectOption({ label: "Anchor" });
        if ((await page.locator(".mbf-bucket").count()) !== 5) throw new Error("The Bot filter lost date groups it should keep");
        await page.locator("#mbf-kind").selectOption({ label: "Image" });
        if ((await page.locator(".mbf-bucket").count()) !== 0) throw new Error("A type with no files still shows date headings");
      }
    });
  }
  // These files would otherwise stay on Anchor's list for every check after this one (the Spanish checks read their names as English on screen).
  t("library-buckets", "clean up: the files made for these checks are moved to the Trash", async () => {
    for (const f of (await H.api("GET", "/api/files")).body || []) if (/^bucket-(today|yesterday|week|month|older)-/.test(f.name)) await H.api("DELETE", `/api/files/${f.id}`);
  });
};
