// Behaviour checks for the Keys screen (web/features/code-parts.js keysApps) against the pretend routes. node tests/vc-keys-func.js
const { chromium } = require("playwright"); const { open } = require("./vc-parts-shots.js");
let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };
const go = async (b, opts, lang = "en") => { const r = await open(b, "phone", "mockup", "light", { ...opts, lang }, ["settings", {}]); await r.page.click('.sx-item[data-sec="keys"]'); await r.page.waitForTimeout(400); return r; };
(async () => {
  const b = await chromium.launch();
  // asks come first, saved things follow under their own small heading
  let { page, ctx, m } = await go(b, { asks: "two", stripe: true });
  const heads = await page.$$eval(".cp-lab", (l) => l.map((x) => x.textContent));
  ok(heads[0] === "This project asks for" && heads[1] === "In this project", "asks first, then In this project: " + heads.join(" | "));
  const links = await page.$$eval('a.mb-btn[target="_blank"]', (a) => a.map((x) => [x.rel, x.href]));
  ok(links.length === 2 && links.every(([rel]) => /noopener/.test(rel)), "Get one opens in a new tab with noopener");
  const txt = await page.innerText("body");
  ok(txt.includes("fish.audio") && txt.includes("acme-maps.dev"), "the host is shown in plain text");
  ok((txt.match(/A Bot suggested this link/g) || []).length === 1, "the Bot-link note shows once, not on the server's own link");
  // Paste on an ask preselects it: the key is saved under the ask's own name and the ask closes
  await page.click('[data-act="paste-to"][data-ask="voice"]');
  ok(await page.evaluate(() => document.activeElement && document.activeElement.id === "kx-key"), "Paste focuses the paste box");
  await page.fill("#kx-key", "0123456789abcdef0123456789abcdef"); await page.click('[data-act="add"]'); await page.waitForTimeout(500);
  ok((await page.$$('[data-act="paste-to"]')).length === 1, "the answered ask closed, one is left");
  ok(!(await page.content()).includes("0123456789abcdef"), "the key is not in the page");
  await ctx.close();
  // A key that cannot be named offers the open asks as choices
  ({ page, ctx } = await go(b, { asks: "two" }));
  await page.fill("#kx-key", "0123456789abcdef0123456789abcdef"); await page.click('[data-act="add"]'); await page.waitForTimeout(500);
  ok((await page.$$('[data-act="pick"]')).length === 2, "the open asks are offered as choices");
  await ctx.close();
  // No asks: only "In this project"
  ({ page, ctx } = await go(b, { stripe: true }));
  const h2 = await page.$$eval(".cp-lab", (l) => l.map((x) => x.textContent));
  ok(h2.length === 1 && h2[0] === "In this project", "no asks: only In this project");
  await ctx.close();
  // Spanish
  ({ page, ctx } = await go(b, { asks: "two" }, "es"));
  const t2 = await page.innerText("body");
  ok(t2.includes("En este proyecto") && t2.includes("Un Bot sugirió este enlace"), "Spanish headings and note");
  await ctx.close();
  // Commands the team may run: inside folded Advanced only, one row each, and a way to take one back
  ({ page, ctx, m } = await go(b, { stripe: true, cmds: true }));
  ok((await page.$$(".kx-cmds")).length === 0, "the list is not shown while Advanced is folded");
  await page.click('[data-act="adv"]'); await page.waitForTimeout(200);
  const row = await page.innerText(".kx-cmds");
  ok(/Commands the team may run/.test(row) && /npm run voice -- --intro/.test(row) && /your Fish Audio key/.test(row) && /Today/.test(row), "the row shows the command, the key by its plain name and Today");
  ok((await page.getAttribute('[data-act="cmd-rm"]', "aria-label")) === "Take back npm run voice -- --intro", "the remove button has an aria-label");
  ok(/Your terminal, and commands you allow/.test(await page.innerText("body")), "a saved key says where it is used");
  await page.click('[data-act="cmd-rm"]'); await page.waitForTimeout(400);
  ok(m.log.some((r) => r.method === "DELETE" && r.path === "/team/commands/c1"), "removing sends the delete");
  ok((await page.$$(".kx-cmds")).length === 0, "an empty list shows nothing");
  await ctx.close();
  ({ page, ctx } = await go(b, { stripe: true }));
  await page.click('[data-act="adv"]'); await page.waitForTimeout(200);
  ok(!(await page.innerText("body")).includes("Commands the team may run"), "no commands, no heading");
  await ctx.close();
  await b.close();
  console.log(fails ? `FAILED ${fails}` : "all passed"); process.exit(fails ? 1 : 0);
})();
