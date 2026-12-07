// P1: the search box also finds single settings, by name or by the plain words people use, and opens the page with the row lit.
// Phone (390x844) and laptop (1280x633). Every row in the list (MB.settingsRows) is opened, so a renamed row cannot slip out of search.
// Two rows only exist in some browsers (push pings need a granted permission, voice typing needs speech recognition): they are found, not lit.
const SOMETIMES = new Set(["Pings when the app is closed", "Language"]);

module.exports = (t, H) => {
  const ask = async (page, q) => {
    await page.evaluate(() => MB.openPalette());
    await page.waitForSelector(".pol-pal:not([hidden]) .pol-pal-input", { state: "visible" });
    await page.locator(".pol-pal-input").fill(q);
    await H.sleep(250);
  };
  const rowsText = (page) => page.locator(".pol-pal-list .pol-pal-row:not(.tell)").allInnerTexts();

  for (const size of ["phone", "laptop"]) {
    t("settings-search", `plain words find the right setting first (${size})`, async ({ newPage }) => {
      const page = await newPage(size);
      await H.openApp(page);
      const want = { dark: "Look", limit: "Monthly limit", password: "Signed in", notifications: "Show notifications", sound: "Play a sound", timezone: "Time zone", "do not disturb": "Quiet from", "clean up": "Temp files", font: "Text size" };
      for (const [q, label] of Object.entries(want)) {
        await ask(page, q);
        const rows = await rowsText(page);
        if (!rows.some((r) => r.trim().startsWith(label))) throw new Error(`Searching "${q}" does not list "${label}": ${rows.slice(0, 6).join(" | ").replace(/\n/g, " / ")}`);
        await page.keyboard.press("Escape");
      }
      // The three buttons stay short: single settings are found by typing, not listed under Places.
      await page.evaluate(() => MB.openPalette());
      await page.locator(".pol-pal-tab", { hasText: "Places" }).click();
      const places = (await rowsText(page)).join("\n");
      if (/Show notifications|Monthly limit/.test(places)) throw new Error("The Places button lists single settings; they should only show when you type");
      await page.keyboard.press("Escape");
    });

    t("settings-search", `every setting row opens its page with the row lit (${size})`, async ({ newPage }) => {
      const page = await newPage(size);
      await H.openApp(page);
      const rows = await page.evaluate(() => MB.settingsRows());
      if (rows.length < 15) throw new Error(`Only ${rows.length} settings rows are searchable`);
      const bad = [];
      for (const r of rows) {
        await ask(page, r.label);
        const first = ((await rowsText(page))[0] || "").trim();
        if (!first.startsWith(r.label)) { bad.push(`"${r.label}" is not the first result (got "${first.split("\n")[0]}")`); await page.keyboard.press("Escape"); continue; }
        await page.keyboard.press("Enter");
        if (SOMETIMES.has(r.label)) continue;
        // The row of the last search can still be lit for a moment: wait for the one that was asked for.
        const lit = await H.waitFor(async () => page.evaluate((lbl) => {
          const e = [...document.querySelectorAll(".st-found")].find((x) => x.textContent.toLowerCase().includes(lbl));
          if (!e) return null;
          const b = e.getBoundingClientRect();
          return { text: e.textContent.trim().replace(/\s+/g, " "), top: b.top, bottom: b.bottom, left: b.left, right: b.right, w: innerWidth, h: innerHeight };
        }, r.label.toLowerCase().replace(/[’']/g, "").slice(0, 6)), { timeout: 6000, what: `"${r.label}" to be lit` }).catch(() => null);
        if (!lit) { bad.push(`"${r.label}" opens but nothing is lit`); continue; }
        if (!lit.text.toLowerCase().includes(r.label.toLowerCase().replace(/[’']/g, "").slice(0, 6))) bad.push(`"${r.label}" lit the wrong row: ${lit.text.slice(0, 50)}`);
        if (lit.bottom < 0 || lit.top > lit.h || lit.left < -1 || lit.right > lit.w + 1) bad.push(`"${r.label}" is lit but out of sight`);
      }
      if (bad.length) throw new Error(bad.join("; "));
      await H.shot(page, `settings-search-${size}`);
    });
  }
};
