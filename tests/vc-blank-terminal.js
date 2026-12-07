const { vcTab, hoodPick } = require("./vc-pick");
// A blank project (no GitHub repo, not from a starter, no working copy on the server yet) against the real dev server: Under the hood > Terminal >
// Start terminal opens, and `echo hi && pwd` runs. Also the one-command box. Pictures at 2x.   SHOTS_PORT=3177 node tests/vc-blank-terminal.js [outdir]
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const PORT = process.env.SHOTS_PORT || "3177", BASE = `http://127.0.0.1:${PORT}`;
const OUT = process.argv[2] || "/mnt/project-files/vectocode/settings-rethink/final/";
let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };
(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const auth = { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") };
  const browser = await chromium.launch();
  for (const [size, vp] of [["phone", { width: 412, height: 915 }], ["laptop", { width: 1280, height: 800 }]]) {
    const made = await (await fetch(BASE + "/api/vc/projects", { method: "POST", headers: { ...auth, "content-type": "application/json" }, body: JSON.stringify({ name: "Blank " + size }) })).json();
    const ctx = await browser.newContext({ viewport: vp, deviceScaleFactor: 2, colorScheme: "light", extraHTTPHeaders: auth });
    const page = await ctx.newPage();
    page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
    await page.addInitScript(() => { try { if (!sessionStorage.getItem("seeded")) { localStorage.clear(); localStorage.setItem("mb-theme", "light"); sessionStorage.setItem("seeded", "1"); } } catch {} });
    await page.goto(`${BASE}/#view=code&id=${made.id}`);
    await page.waitForSelector(".vx-top", { timeout: 20000 });
    if (await page.locator(".fr-skip").count()) { await page.click(".fr-skip"); await page.waitForTimeout(500); }
    if (size === "phone") await page.click('.vx-sw[data-pane="art"]');
    await page.click(".ch-detsw"); await page.waitForTimeout(300);
    await vcTab(page, "hood"); await page.waitForSelector("#ch-dd");
    await hoodPick(page, "terminal"); await page.waitForTimeout(500);
    await page.click('[data-act="start"]');
    await page.waitForSelector("#ch-li", { timeout: 15000 });
    ok(true, `${size}: Start terminal opened a live terminal on a blank project`);
    await page.fill("#ch-li", "echo hi && pwd"); await page.press("#ch-li", "Enter");
    await page.waitForFunction(() => /local-[0-9a-f]+\/repo/.test(document.querySelector("#ch-term")?.innerText || ""), null, { timeout: 15000 });
    const txt = await page.locator("#ch-term").innerText();
    ok(/\bhi\b/.test(txt) && /\/repo/.test(txt), `${size}: echo hi && pwd printed in the new empty copy`);
    await page.waitForTimeout(400);
    await page.screenshot({ path: path.join(OUT, `13-blank-project-terminal-${size}-light.png`) });
    await page.click('[data-act="stop"]').catch(() => {}); await page.waitForTimeout(300);
    await ctx.close();
    const r = await (await fetch(`${BASE}/api/vc/projects/${made.id}/terminal/run`, { method: "POST", headers: { ...auth, "content-type": "application/json" }, body: JSON.stringify({ cmd: "echo hi" }) })).json();
    ok(String(r.output).trim() === "hi" && r.exit === 0, `${size}: the one-command route runs echo hi (${JSON.stringify(r.output)})`);
  }
  await browser.close();
  console.log(fails ? `${fails} FAILED` : "all passed");
  process.exit(fails ? 1 : 0);
})();
