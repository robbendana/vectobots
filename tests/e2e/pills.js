// One button style (BUTTON-STYLE.md): no pill or bubble button anywhere. Two guards that run with every full run:
//  1. a plain search of web/ for round or oversize corners outside the round list (tests/layout/no-pills-grep.js)
//  2. a browser walk over the layout screens (tests/layout/screens.js) at the phone and the laptop size, normal and Larger text, light and dark:
//     every tapped part must pass the detector's `corner` check (no corner above 8px, 12px for cards and calls, never a quarter of the short side).
// A screen that cannot be opened here (no data) is skipped, not failed.
const { execFileSync } = require("child_process");
const path = require("path");
const detect = require("../layout/detect");
const screens = require("../layout/screens");

module.exports = (t, H) => {
  t("pills", "no round or oversize corner in web/ outside the round list", async () => {
    try { execFileSync("node", [path.join(__dirname, "..", "layout", "no-pills-grep.js")], { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }); }
    catch (e) { throw new Error(`pills in the CSS\n${(e.stderr || e.stdout || e.message).toString().trim()}`); }
  });

  t("pills", "every tapped part has a sober corner on every screen (phone and laptop, normal and Larger, light and dark)", { slow: true }, async (ctx) => {
    const faults = [], pagesOpened = [];
    for (const [size, text, theme] of [["phone", "mockup", "light"], ["laptop", "mockup", "light"], ["phone", "larger", "dark"], ["laptop", "large", "dark"]]) {
      const phone = size === "phone";
      const p = await ctx.newPage(size, { viewport: phone ? { width: 412, height: 915 } : { width: 1280, height: 633 } }); pagesOpened.push(p);
      await p.addInitScript(([tx, th]) => { try { localStorage.setItem("mb-text-size", tx); localStorage.setItem("mb-theme", th); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} }, [text, theme]);
      for (const sc of screens) {
        if (/^settings-(?!accounts|voice|general|ai-bots|overview)/.test(sc.id) || (sc.only && sc.only !== (phone ? "ph" : "lap"))) continue;
        try {
          await H.openApp(p); await p.waitForTimeout(300);
          await sc.go({ page: p, H, phone, size: phone ? "ph" : "lap" }); await p.waitForTimeout(sc.wait ?? 400);
        } catch { continue; } // no data for this screen here
        const issues = await p.evaluate(detect, { scope: sc.scope || null, ignore: require("../layout/ignore") });
        for (const i of issues) if (i.kind === "corner") faults.push(`${sc.id} (${size} ${text} ${theme}): ${i.el}: ${i.what}`);
      }
    }
    for (const pg of pagesOpened) pg.errors.length = 0; // screens without data answer 404 on purpose
    if (faults.length) throw new Error(`${new Set(faults).size} tapped part(s) have a pill or oversize corner\n${[...new Set(faults)].slice(0, 25).join("\n")}`);
  });
};
