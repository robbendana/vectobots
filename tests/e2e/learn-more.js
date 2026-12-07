// Learn more: every link in Settings points at the one help address, is listed in docs/help/topics.txt (the articles are in the help repository), and the long explainers are gone.
const fs = require("fs");
const path = require("path");
const TOPICS = fs.readFileSync(path.join(__dirname, "..", "..", "docs", "help", "topics.txt"), "utf8").split(/\s+/).filter(Boolean);
module.exports = (t, H) => {
  for (const size of ["desktop", "phone"]) {
    t("learn-more", `Settings pages show Learn more links that match an article in both languages (${size})`, async ({ newPage }) => {
      const page = await newPage(size);
      await H.openApp(page);
      const base = await page.evaluate(() => MB.helpBase);
      const tabs = await page.evaluate(() => MB._tabs.map((x) => x.id));
      const seen = new Set();
      for (const id of tabs) {
        await page.evaluate((i) => MB.openSettings(i), id);
        await H.sleep(900);
        const links = await page.evaluate(() => [...document.querySelectorAll("#view a.k-learn")].map((a) => a.getAttribute("href")));
        for (const href of links) {
          if (!href.startsWith(base + "/")) throw new Error(`${id}: link ${href} is not on the help address`);
          seen.add(href.slice(base.length + 1).replace(/\/$/, ""));
        }
        // No explainer longer than two short lines under a row.
        const long = await page.evaluate(() => [...document.querySelectorAll("#view .mb-sub, #view .s-hint")].filter((e) => e.childElementCount === 0 && e.textContent.trim().length > 70 && !/^(Used by|No Bot uses)/.test(e.textContent.trim())).map((e) => e.textContent.trim().slice(0, 60)));
        if (long.length && !["activity", "vault", "plan"].includes(id)) throw new Error(`${id}: long explainer left: ${long[0]}`);
      }
      if (seen.size < 8) throw new Error(`only ${seen.size} topics linked`);
      for (const topic of seen) if (!TOPICS.includes(topic)) throw new Error(`no help article listed for ${topic}`);
      // The Spanish page sends readers to /es/. Set through the browser's own storage only, so the shared test server keeps its language.
      const es = await newPage(size);
      await es.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
      await H.openApp(es);
      await es.evaluate(() => MB.openSettings("general"));
      await H.sleep(900);
      const hrefs = await es.evaluate(() => [...document.querySelectorAll("#view a.k-learn")].map((a) => a.getAttribute("href")));
      if (!hrefs.length || hrefs.some((h) => !h.includes("/es/"))) throw new Error(`Spanish links: ${hrefs.join(", ")}`);
      const label = await es.evaluate(() => document.querySelector("#view a.k-learn").textContent.trim());
      if (label !== "Conoce más") throw new Error(`Spanish label: ${label}`);
      if (page.errors.length) throw new Error(page.errors.join("; "));
    });
  }
};
