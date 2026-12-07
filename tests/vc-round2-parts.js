// Round 2 screens of web/features/code-parts.js: Keys and apps > Advanced with Preview / Live / Both, "It needs this" cards, Deploy with a connected Vercel.
// No server needed.   node tests/vc-round2-parts.js [outdir]    (env ONLY=name,name SIZES=mockup,large,larger)
const fs = require("fs"), path = require("path");
const { chromium } = require("playwright");
const { open, audit } = require("./vc-parts-shots");
const OUT = process.argv[2] || "/mnt/project-files/vectocode/build-shots/round2";
let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };
const SHOTS = [
  ["env-scope", ["settings", { section: "keys" }], {}, async (p) => { await p.click('[data-act="adv"]'); await p.waitForTimeout(300); }],
  ["env-scope-empty", ["settings", { section: "keys" }], { empty: true }, async (p) => { await p.click('[data-act="adv"]'); await p.waitForTimeout(300); }],
  ["needs-apps", ["needsApps"], {}, async () => {}],
  ["needs-apps-vercel-on", ["needsApps"], { vercelOn: true }, async () => {}],
  ["needs-apps-none", ["needsApps"], { noApps: true }, async () => {}],
  ["needs-apps-error", ["needsApps"], { fail: /needs-apps/ }, async () => {}],
  ["needs-apps-loading", ["needsApps"], { slow: 3000 }, async () => {}],
  ["deploy-vercel-on", ["deploy"], { vercelOn: true }, async () => {}],
  ["deploy-vercel-off", ["deploy"], {}, async (p) => { await p.click('[data-act="target"][data-id="vercel"]'); await p.waitForTimeout(300); }],
];
(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  const only = process.env.ONLY && process.env.ONLY.split(","), sizes = process.env.SIZES ? process.env.SIZES.split(",") : ["mockup", "large", "larger"];
  let issues = 0;
  for (const [name, call, o, go] of SHOTS) {
    if ((only && !only.includes(name)) || process.env.SKIPSHOTS) continue;
    for (const size of ["phone", "laptop"]) for (const text of sizes) for (const theme of ["light", "dark"]) {
      if (theme === "dark" && text !== "larger") continue;
      if (/loading|none|error|empty/.test(name) && text === "large") continue;
      const { ctx, page } = await open(browser, size, text, theme, o, call);
      await go(page); await page.waitForTimeout(200);
      issues += await audit(page, `${name} ${size} ${text} ${theme}`);
      await page.screenshot({ path: path.join(OUT, `parts-${name}-${size}-${text}-${theme}.png`), fullPage: true });
      await ctx.close();
    }
  }
  if (!only) {
    // Keys and apps > Advanced: the old Environment rows (settings and keys), each with where it is used.
    let t = await open(browser, "laptop", "mockup", "light", {}, ["settings", { section: "keys" }]), p = t.page;
    await p.click('[data-act="adv"]'); await p.waitForTimeout(300);
    const sc = await p.locator('select.cp-scope[data-kind="var"]').evaluateAll((a) => a.map((x) => x.value));
    ok(sc.join() === "both,preview", `settings show where they are used (${sc})`);
    const ss = await p.locator('select.cp-scope[data-kind="secret"]').evaluateAll((a) => a.map((x) => x.selectedOptions[0].textContent.trim()));
    ok(ss.includes("Live"), `a key shows where it is used in words (${ss})`);
    await p.selectOption('select.cp-scope[data-kind="var"] >> nth=0', "live"); await p.waitForTimeout(300);
    const patch = t.m.log.filter((l) => l.method === "PATCH").pop();
    ok(patch && patch.body.environment.vars[0].scope === "live" && patch.body.environment.vars[1].scope === "preview", "changing a setting's place PATCHes the settings with its scope");
    await p.click('[data-act="kind"][data-k="var"]'); await p.fill("#kx-name", "NEW_ONE"); await p.fill("#kx-val", "x"); await p.click('[data-act="name-add"]'); await p.waitForTimeout(300);
    await p.selectOption('select.cp-scope[data-n="NEW_ONE"]', "live"); await p.waitForTimeout(300);
    ok(t.m.log.filter((l) => l.method === "PATCH").pop().body.environment.vars.find((v) => v.name === "NEW_ONE").scope === "live", "a new setting can be given its place");
    await p.click('[data-act="kind"][data-k="key"]'); await p.fill("#kx-name", "STRIPE_KEY"); await p.fill("#kx-val", "sk_test_hidden"); await p.click('[data-act="name-add"]'); await p.waitForTimeout(300);
    await p.selectOption('select.cp-scope[data-n="STRIPE_KEY"]', "preview"); await p.waitForTimeout(300);
    const put = t.m.log.filter((l) => l.method === "PUT" && l.path === "/secrets/STRIPE_KEY");
    ok(put.length === 2 && put[0].body.value === "<hidden>" && put[1].body.scope === "preview" && !("value" in put[1].body), "a key is saved once with its value hidden, then its place changes with no value sent");
    ok(!(await p.locator("body").innerText()).includes("sk_test_hidden"), "the key's value is not on the page");
    await t.ctx.close();

    t = await open(browser, "laptop", "mockup", "light", {}, ["needsApps"]); p = t.page;
    const cards = await p.locator(".cp-app").allInnerTexts();
    ok(cards.length === 4, "needs-apps: four cards");
    const find = (id) => p.locator(`.cp-app[data-app="${id}"]`);
    ok((await find("posthog").innerText()).includes("Not connected") && !(await find("posthog").innerText()).includes("Coming soon") && (await find("posthog").locator('button[data-act="apps"]').count()) === 1, "posthog: Not connected, no Coming soon, a Connect in Apps button")
    ok((await find("supabase").locator('button[data-act="apps"]').count()) === 1, "supabase: Connect in Apps button");
    ok((await find("vercel").locator('button[data-act="apps"]').count()) === 1, "vercel (off): Connect in Apps button");
    await find("linear").locator("button").click();
    ok(await p.evaluate(() => window.__apps === 1), "Connect in Apps opens Apps");
    await t.ctx.close();
    t = await open(browser, "laptop", "mockup", "light", { vercelOn: true }, ["needsApps"]); p = t.page;
    ok((await p.locator('.cp-app[data-app="vercel"]').innerText()).includes("Connected") && (await p.locator('.cp-app[data-app="vercel"] button').count()) === 0, "vercel (on): Connected, no button");
    await t.ctx.close();
    t = await open(browser, "laptop", "mockup", "light", { vercelOn: true, vercelNoGit: true }, ["deploy"]); p = t.page;
    ok(await p.locator('[data-act="ask"]').isDisabled(), "deploy: Vercel without GitHub does not enable the Deploy button");
    ok(/Sign in with GitHub in Apps first\. Nothing goes out/.test(await p.locator(".cp").innerText()), "deploy: says plainly why it cannot send yet");
    await t.ctx.close();
    t = await open(browser, "laptop", "mockup", "light", { vercelOn: true }, ["deploy"]); p = t.page;
    ok(!(await p.locator('[data-act="ask"]').isDisabled()) && /Deploy to Vercel \(preview\)/.test(await p.locator('[data-act="ask"]').innerText()), "deploy: a connected Vercel with GitHub deploys a preview");
    ok((await p.locator('[data-act="prod-ask"]').count()) === 1, "deploy: going live is a separate button");
    await p.locator('[data-act="prod-ask"]').click();
    ok((await p.locator(".cp-confirm", { hasText: "Put it live on your main address (production)?" }).count()) === 1 && (await p.locator('[data-act="go"]').count()) === 0, "deploy: production has its own confirm card, apart from the preview one");
    await t.ctx.close();
  }
  await browser.close();
  console.log(fails ? `${fails} FAILED` : "all behaviour checks passed", "| screens with issues:", issues);
  process.exit(fails ? 1 : 0);
})();
