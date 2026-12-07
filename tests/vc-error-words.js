// A VectoCode error keeps the word "project" (EN) and reads right in Spanish; Sprints routes still say "sprint" for "room".
// Needs a dev server (scripts/dev-server.sh).   SHOTS_PORT=3177 node tests/vc-error-words.js
const { chromium } = require("playwright");
const PORT = process.env.SHOTS_PORT || "3177", BASE = `http://127.0.0.1:${PORT}`;
let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };
(async () => {
  const browser = await chromium.launch();
  for (const lang of ["en", "es"]) {
    const ctx = await browser.newContext({ viewport: { width: 412, height: 915 }, extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    const page = await ctx.newPage();
    await page.addInitScript((l) => { try { localStorage.setItem("mb-lang", l); } catch {} }, lang);
    await page.goto(BASE + "/");
    await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
    const sentence = "This project has no repository yet.";
    await page.route("**/api/vc/projects/zz/files/tree", (r) => r.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ error: sentence }) }));
    await page.route("**/api/groups/zz", (r) => r.fulfill({ status: 409, contentType: "application/json", body: JSON.stringify({ error: "This room has a project and a piece in it." }) }));
    const vc = await page.evaluate(() => MB.api("GET", "/api/vc/projects/zz/files/tree").then(() => "ok", (e) => e.message));
    ok(vc === sentence, `${lang}: a VectoCode error keeps "project" (${vc})`);
    const shown = await page.evaluate((m) => MB.t(m), vc);
    ok(lang === "en" ? shown === sentence : shown === "Este proyecto todavía no tiene un repositorio.", `${lang}: shown as ${shown}`);
    // The toast path (an error toast runs the sentence through the owner's words again) leaves "project" alone too.
    ok((await page.evaluate((m) => MB.plain(m), sentence)) === sentence, `${lang}: MB.plain leaves "project" alone`);
    const sp = await page.evaluate(() => MB.api("GET", "/api/groups/zz").then(() => "ok", (e) => e.message));
    ok(sp === "This sprint has a sprint and a job in it.", `${lang}: a Sprints sentence still reads sprint and job (${sp})`);
    await ctx.close();
  }
  await browser.close();
  console.log(fails ? `${fails} FAILED` : "all passed");
  process.exit(fails ? 1 : 0);
})();
