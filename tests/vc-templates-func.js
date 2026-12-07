// Behaviour checks for starter templates and the host cards, against a running dev server (scripts/dev-server.sh).
//   E2E_PORT=3177 node tests/vc-templates-func.js          (prints PASS or FAIL for each line, exit 1 if any FAIL)
// It makes its own projects and leaves the others alone.
const { chromium } = require("playwright");
const H = require("./e2e/helpers");
let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };
const vc = (m, p, b, o) => H.api(m, `/api/vc/${p}`, b, o);
const bot = { noAuth: true, headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } };

(async () => {
  await H.api("PUT", "/api/settings", { first_run_done: "1" });
  // Who may call: a Bot's token gets 403 on every route, and nothing is made.
  const before = (await vc("GET", "projects")).body.projects.length;
  ok((await vc("POST", "templates/crm/start", { name: "From a Bot" }, bot)).status === 403, "a Bot cannot start a project from a template (403)");
  ok((await vc("GET", "templates", undefined, bot)).status === 403, "a Bot cannot list the templates (403)");
  ok((await vc("GET", "projects")).body.projects.length === before, "no project was made by the Bot");
  ok((await vc("POST", "templates/shop/start", { name: "X" })).status === 404, "an unknown template is 404");

  const made = {};
  for (const id of ["crm", "tracker", "books", "kpi"]) { const r = await vc("POST", `templates/${id}/start`, { name: `Test ${id}` }); made[id] = r.body.project && r.body.project.id; ok(r.status === 200 && r.body.branch === "vectocode-work", `${id}: project made, files on the working branch`); }
  ok((await vc("POST", `projects/${made.crm}/host-plans/netlify/prepare`, {}, bot)).status === 403, "a Bot cannot prepare a host file (403)");
  ok((await vc("GET", `projects/${made.crm}/host-plans`, undefined, bot)).status === 403, "a Bot cannot read the host cards (403)");

  const browser = await chromium.launch();
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 633 }, extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
  const page = await ctx.newPage();
  const outside = []; page.on("request", (r) => { if (new URL(r.url()).origin !== H.BASE) outside.push(r.url()); });
  page.on("pageerror", (e) => { ok(false, "page error: " + e.message); });
  await H.openApp(page, "view=code");

  // New project: the four starters, one sentence each, one choice at a time.
  await page.locator('[data-vc="new"]').first().click();
  await page.locator("[data-tpl]").first().waitFor();
  ok((await page.locator("[data-tpl]").count()) === 4, "New project lists four templates");
  ok((await page.locator("[data-tpl] .vx-rs").allInnerTexts()).every((s) => s.length > 20), "each has one plain sentence");
  await page.locator('[data-tpl="books"]').click();
  ok((await page.locator('[data-tpl="books"]').getAttribute("aria-checked")) === "true" && (await page.locator('[data-vc="repo"][data-repo=""]').getAttribute("aria-checked")) === "false", "picking a template unchecks Start empty");
  await page.locator('[data-vc="repo"][data-repo=""]').click();
  ok((await page.locator('[data-tpl="books"]').getAttribute("aria-checked")) === "false", "picking Start empty unchecks the template");
  await page.locator('[data-tpl="kpi"]').click();
  await page.fill("#vx-newname", "My numbers");
  await page.click("#vx-create");
  await page.locator(".vx-role").first().waitFor({ state: "attached", timeout: 15000 });
  const mine = (await vc("GET", "projects")).body.projects.find((p) => p.name === "My numbers");
  ok(!!mine, "Create project from a template opens the new project");
  const dec = (await vc("GET", `projects/${mine.id}/decisions`)).body.decisions;
  ok(dec.length === 1 && dec[0].title === "Starter files: KPI dashboard" && dec[0].status === "pending", "a Change card waits in To decide");

  // The deploy sheet: no Set up with Bots cards any more (Netlify is not offered; Railway and Render say "Not yet").
  await page.setViewportSize({ width: 1280, height: 900 });
  if (await page.locator(".vx-faces-col").count()) await page.click('[data-vc="fold"]').catch(() => {});
  await page.click('.vx-tab[data-tab="deploy"]');
  await page.locator(".cp-pick").first().waitFor();
  ok((await page.locator(".ct-card").count()) === 0 && !/Netlify/.test(await page.locator("body").innerText()), "the Deploy sheet shows no Set up with Bots cards and never says Netlify");
  const gh0 = (await vc("GET", `projects/${mine.id}/deploy`)).body.targets.find((x) => x.id === "github");
  ok(gh0 && gh0.can_connect === false && !/connect/i.test(gh0.note), "no Connect in Apps for a project with no repo");
  const rows = await page.locator(".cp-pick").allInnerTexts();
  const ghRow = rows.find((r) => /GitHub/.test(r)) || "", vcRow = rows.find((r) => /Vercel/.test(r)) || "";
  ok(!!ghRow && !/connect/i.test(ghRow) && ghRow.includes("This project is not on GitHub yet"), "the visible GitHub row shows the honest note, not 'Connect first in Apps'");
  ok(!/connect it first|connect first/i.test(vcRow), "the visible Vercel row does not say to connect it first");
  // The server still prepares a setup file when asked directly (no screen offers it).
  ok((await vc("POST", `projects/${mine.id}/host-plans/netlify/prepare`, { lang: "en" })).status === 200, "the setup file can still be prepared through the server");
  const dec2 = (await vc("GET", `projects/${mine.id}/decisions`)).body.decisions;
  ok(dec2.some((d) => d.title === "Prepare for Netlify" && d.status === "pending" && d.kind === "change"), "the setup file is a Change card in To decide");
  const g = await vc("GET", `projects/${mine.id}/deploy`);
  ok(g.body.targets.map((t) => t.id).filter((i) => i !== "practice").join() === "github,vercel,railway,render" && g.body.targets.filter((t) => t.not_yet === true && t.can_deploy === false).length === 2, "the deploy list is GitHub, Vercel, Railway, Render, the last two marked not yet");
  // Reject means nothing changed: the file is taken back out.
  const nd = dec2.find((d) => d.title === "Prepare for Netlify");
  ok((await vc("POST", `decisions/${nd.id}/reject`, {})).status === 200, "Reject goes through");
  const after = (await vc("GET", `projects/${mine.id}/changes`)).body;
  ok(!JSON.stringify(after).includes("netlify.toml"), "Reject took netlify.toml back out of Changes");
  ok((await vc("POST", `projects/${mine.id}/deploy`, { target: "railway", confirm: "railway" })).status === 409, "Deploy to Railway is refused (409): nothing is sent");
  ok(outside.length === 0, "no request left this server: " + outside.join(", "));

  // Each starter runs on its own: no errors, sample data marked, Spanish, escaped, no sideways scroll at phone width.
  await ctx.close();
  const c2 = await browser.newContext({ viewport: { width: 412, height: 915 }, extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
  const url = (id, q = "") => `${H.BASE}/api/vc/projects/${made[id]}/preview/files/index.html${q}`;
  for (const id of ["crm", "tracker", "books", "kpi"]) {
    const p = await c2.newPage(); const errs = []; const ext = [];
    p.on("pageerror", (e) => errs.push(e.message)); p.on("request", (r) => { if (new URL(r.url()).origin !== H.BASE) ext.push(r.url()); });
    await p.goto(url(id));
    const gate = p.locator("#gate button.primary"); if (await gate.isVisible().catch(() => false)) await gate.click();
    await p.waitForTimeout(300);
    ok((await p.locator("h1").innerText()).length > 3 && (await p.locator(".chip", { hasText: "Sample" }).count()) > 0, `${id}: runs and marks its sample data`);
    ok(await p.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), `${id}: no sideways scroll at 412`);
    ok(errs.length === 0 && ext.length === 0, `${id}: no errors, no outside requests ${errs.join(";")}${ext.join(";")}`);
    await p.goto(url(id, "?lang=es"));
    const g2 = p.locator("#gate button.primary"); if (await g2.isVisible().catch(() => false)) await g2.click();
    ok(/[áéíóúñ]|Ingresos|Panel|Seguimiento|CRM/.test(await p.locator("h1").innerText()) && (await p.locator("html").getAttribute("lang")) === "es", `${id}: Spanish with ?lang=es`);
    await p.close();
  }
  // KPI: clearing the sample data keeps a number the person typed.
  const k = await c2.newPage();
  await k.goto(url("kpi"));
  await k.click('[data-a="addv"]'); await k.fill('input[name="v"]', "777"); await k.click('#fv button[type="submit"]');
  await k.click("#sample button");
  ok((await k.locator("#view").innerText()).includes("Sales") && (await k.locator("#view").innerText()).includes("777"), "kpi: clearing the sample data keeps the person's own number");
  ok(!(await k.locator("#view").innerText()).includes("New clients"), "kpi: the untouched sample measures are cleared");
  // CRM: a name with markup is shown as text, and CSV text comes back in.
  const p = await c2.newPage();
  await p.goto(url("crm")); await p.locator("#gate button.primary").click();
  await p.click('[data-a="new"]'); await p.fill('input[name="name"]', '<img src=x onerror="window.__x=1"> Eve');
  await p.click('#f button[type="submit"]');
  ok((await p.locator("#view img").count()) === 0 && !(await p.evaluate(() => window.__x)), "crm: typed markup is escaped");
  ok((await p.locator("#view td", { hasText: "<img src=x" }).count()) > 0, "crm: it shows as plain text");
  await p.locator("#csv summary").click();
  await p.click('#csv [data-a="show"]');
  const csv = await p.inputValue("#csv textarea");
  ok(csv.startsWith("﻿name,company,email") && csv.includes("Ana Torres"), "crm: CSV text has the columns and the rows");
  await p.fill("#csv textarea", "name,company,stage,value,next_followup\nZoe Test,Acme,proposal,\"1,500.50\",2030-01-31\n=cmd|' /C calc'!A0,Evil,lead,,\n");
  await p.click('#csv [data-a="paste"]');
  ok((await p.locator("#view td", { hasText: "Zoe Test" }).count()) > 0, "crm: pasted CSV adds a contact");
  await c2.close(); await browser.close();
  console.log(fails ? `${fails} FAILED` : "all passed");
  process.exit(fails ? 1 : 0);
})();
