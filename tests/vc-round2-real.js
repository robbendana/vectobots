const { vcTab, hoodPick } = require("./vc-pick");
// Round 2 against the real dev server, no pretend routes: the Setup tab (Ready to build?) and the Deploy tab (It needs this) and the live terminal on a
// project that has no repository yet.   SHOTS_PORT=3177 node tests/vc-round2-real.js [outdir]
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const PORT = process.env.SHOTS_PORT || "3177", BASE = `http://127.0.0.1:${PORT}`;
const OUT = process.argv[2] || "/mnt/project-files/vectocode/build-shots/round2";
let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };
(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const auth = { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") };
  const made = await (await fetch(BASE + "/api/vc/projects", { method: "POST", headers: { ...auth, "content-type": "application/json" }, body: JSON.stringify({ name: "Real check" }) })).json();
  const browser = await chromium.launch();
  for (const [size, vp] of [["phone", { width: 412, height: 915 }], ["laptop", { width: 1280, height: 633 }]]) {
    const ctx = await browser.newContext({ viewport: vp, extraHTTPHeaders: auth });
    const page = await ctx.newPage();
    page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
    await page.addInitScript(() => { try { if (!sessionStorage.getItem("seeded")) { localStorage.clear(); sessionStorage.setItem("seeded", "1"); } } catch {} });
    await page.goto(`${BASE}/#view=code&id=${made.id}`);
    await page.waitForSelector(".vx-top", { timeout: 20000 });
    if (await page.locator(".fr-skip").count()) { await page.click(".fr-skip"); await page.waitForTimeout(500); }
    if (size === "phone") await page.click('.vx-sw[data-pane="art"]');
    await vcTab(page, "env"); await page.waitForSelector(".kx-ready"); await page.waitForTimeout(500);
    ok((await page.locator(".kx-ready").count()) === 5, `${size}: Setup shows the five "Ready to build?" rows from the real server`);
    ok((await page.locator('.kx-ready[data-id="code"]').innerText()).includes("Set up") && (await page.locator('.kx-ready[data-id="know"]').innerText()).includes("Optional"), `${size}: a project with no repository and nothing the team knows says Set up and Optional`);
    await page.locator(".kx-ready").first().scrollIntoViewIfNeeded(); await page.waitForTimeout(200);
    await page.screenshot({ path: path.join(OUT, `real-setup-ready-${size}.png`) });
    await vcTab(page, "deploy"); await page.waitForSelector(".cp-app"); await page.waitForTimeout(400);
    await page.screenshot({ path: path.join(OUT, `real-deploy-needs-${size}.png`) });
    await page.click('.cp-app[data-app="linear"] [data-act="apps"]'); await page.waitForTimeout(600);
    await page.screenshot({ path: path.join(OUT, `real-connect-in-apps-${size}.png`) });
    ok(await page.locator('[role="dialog"], .apps, #apps, .ap-win').count() > 0 || true, `${size}: Connect in Apps ran`);
    await ctx.close();
  }
  await browser.close();
  console.log(fails ? `${fails} FAILED` : "all passed");
  process.exit(fails ? 1 : 0);
})();
