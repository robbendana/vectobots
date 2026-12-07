// Pictures of the project space line in the "Where it runs" card (ok / near / over; English and Spanish; phone and laptop; light and dark).
// node tests/vc-space-shots.js [outdir]   No server needed.
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const { open, audit } = require("./vc-parts-shots");
const OUT = process.argv[2] || "/mnt/project-files/vectocode/build-shots/space";
(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch(); let issues = 0;
  for (const [state, mb] of [["ok", 1300], ["near", 4300], ["over", 5300]])
    for (const size of ["phone", "laptop"]) for (const lang of ["en", "es"]) for (const theme of ["light", "dark"]) for (const text of ["mockup", "larger"]) {
      const { ctx, page } = await open(browser, size, text, theme, { spaceMb: mb, lang }, ["runsOn", {}]);
      const seen = await page.innerText("#host");
      if (!/(1\.3|4\.2|5\.2) GB|\d+(\.\d)? GB/.test(seen)) console.log("  MISSING meter text", state, size, lang);
      issues += await audit(page, `${state} ${size} ${lang} ${theme} ${text}`);
      await page.screenshot({ path: path.join(OUT, `space-${state}-${size}-${lang}-${text}-${theme}.png`), fullPage: true });
      await ctx.close();
    }
  await browser.close(); console.log("done, screens with issues:", issues);
})();
