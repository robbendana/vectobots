// Behaviour checks for web/features/code-parts.js against the pretend routes. node tests/vc-parts-func.js
// The five Settings sections (Basics, Keys and apps, What the team knows, Spending, Advanced), "Ready to build?", Deploy, Where it runs, Max mode, the phone arrow.
const { chromium } = require("playwright"); const { open } = require("./vc-parts-shots.js");
const OUT = "/mnt/project-files/vectocode/build-shots/code-parts/";
let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };
const txt = (page, sel) => page.locator(sel).allInnerTexts();
(async () => {
  const b = await chromium.launch();

  // ---- Settings: the five sections (laptop shows the list beside the section) ----
  let { page, m } = await open(b, "laptop", "mockup", "light", { asks: "two" }, ["settings", { section: "keys", onView: "record" }]);
  ok((await page.locator(".sx-item").count()) === 5, "five sections");
  ok(JSON.stringify(await page.locator(".sx-item .sx-name, .sx-item .sx-lab").allInnerTexts()).includes("Keys and apps") || (await page.locator(".sx-item", { hasText: "Keys and apps" }).count()) === 1, "Keys and apps is a section");
  ok((await page.locator(".sx-item", { hasText: "What the team knows" }).count()) === 1 && (await page.locator(".sx-item", { hasText: "Spending" }).count()) === 1 && (await page.locator(".sx-item", { hasText: "Advanced" }).count()) === 1 && (await page.locator(".sx-item", { hasText: "Basics" }).count()) === 1, "Basics, What the team knows, Spending and Advanced are sections");
  ok((await page.locator(".sx-back").count()) === 0, "no second arrow beside the section title");
  ok((await page.locator(".sx-item", { hasText: "Keys and apps" }).innerText()).includes("2"), "the Keys and apps row counts the open asks (2)");
  ok(await page.evaluate(() => window.__ctl.back()) === false, "on a laptop the page's arrow is not taken by Settings (back() says no)");
  // A key typed by name goes to the sealed store once, never into the page; a plain setting is shown.
  await page.click('[data-act="adv"]'); await page.waitForTimeout(200);
  await page.fill("#kx-name", "api_token"); await page.fill("#kx-val", "TOPSECRET123");
  await page.click('[data-act="name-add"]'); await page.waitForTimeout(500);
  ok(m.log.some((r) => r.method === "PUT" && r.path === "/secrets/API_TOKEN" && r.body.value === "<hidden>"), "secret sent once");
  ok(!(await page.content()).includes("TOPSECRET123"), "value not in the page after save");
  ok((await page.locator(".cp-status", { hasText: "Saved" }).count()) === 1, "one Saved mark after adding a key");
  ok((await page.locator(".kx-arow", { hasText: "API_TOKEN" }).count()) === 1, "the new key is listed by name");
  ok((await page.inputValue("#kx-val")) === "", "value box emptied");
  await page.click('[data-act="rm"][data-n="API_TOKEN"]');
  ok(!m.log.some((r) => r.method === "DELETE" && r.path === "/secrets/API_TOKEN"), "nothing removed before the confirm tap");
  await page.click('[data-act="rm-yes"]'); await page.waitForTimeout(300);
  ok(m.log.some((r) => r.method === "DELETE" && r.path === "/secrets/API_TOKEN"), "secret removed after confirm");
  await page.click('[data-act="kind"][data-k="var"]'); await page.fill("#kx-name", "bad name"); await page.fill("#kx-val", "x"); await page.click('[data-act="name-add"]');
  ok((await page.locator(".cp-msg").count()) === 1, "bad setting name shows a sentence");
  await page.fill("#kx-name", "site_mode"); await page.click('[data-act="name-add"]'); await page.waitForTimeout(400);
  ok(m.state.settings.environment.vars.some((v) => v.name === "SITE_MODE" && v.value === "x"), "a plain setting is saved with the project's settings");
  ok((await page.locator(".kx-arow", { hasText: "SITE_MODE" }).count()) === 1 && (await page.locator(".kx-arow", { hasText: "SITE_MODE" }).innerText()).includes("x"), "a plain setting shows its value");
  // The old rows are still there: where a key is used can be changed.
  await page.selectOption('select.cp-scope[data-n="SITE_NAME"]', "preview"); await page.waitForTimeout(300);
  ok(m.state.settings.environment.vars.find((v) => v.name === "SITE_NAME").scope === "preview", "where a setting is used can be changed");
  await page.close();

  // ---- Advanced: Where it runs, then Network access (the old Setup content) ----
  ({ page, m } = await open(b, "laptop", "mockup", "light", {}, ["settings", { section: "adv" }]));
  ok((await page.locator(".cp-lab", { hasText: "Where it runs" }).count()) === 1 && (await page.locator(".cp-lab", { hasText: "Network access" }).count()) === 1, "Advanced holds Where it runs and Network access");
  ok(await page.locator(".cp-later").isDisabled(), "On my computer cannot be chosen yet");
  await page.click('[data-act="net"][data-k="full"]'); await page.waitForTimeout(300);
  ok((await page.locator("#cp-site").count()) === 0, "allow list hidden on Full");
  ok(m.log.some((r) => r.method === "PATCH" && r.body && r.body.environment && r.body.environment.network === "full"), "Full is saved through the settings route");
  await page.click('[data-act="net"][data-k="limited"]'); await page.waitForTimeout(300); await page.fill("#cp-site", "https://Example.com/x"); await page.click('[data-act="site-add"]'); await page.waitForTimeout(300);
  ok(m.state.settings.environment.allow.includes("example.com"), "host added clean");
  await page.close();

  // ---- Basics: loads and saves through the settings route ----
  ({ page, m } = await open(b, "laptop", "mockup", "light", {}, ["settings", { section: "basics" }]));
  ok((await page.inputValue("#cp-name")) === "My coaching site", "Basics loads the name");
  ok((await page.locator("#cp-desc").getAttribute("maxlength")) === "500", "the description box stops at the server's limit (500)");
  await page.fill("#cp-name", "New name"); await page.click('[data-act="save-gen"]'); await page.waitForTimeout(400);
  ok(m.state.settings.general.name === "New name", "General saved");
  await page.close();

  // ---- What the team knows: the notes, memory and files, saved through the same routes ----
  ({ page, m } = await open(b, "laptop", "mockup", "light", {}, ["settings", { section: "know" }]));
  await page.fill("#cp-notes", "Warm and plain."); await page.click('[data-act="save-mem"]'); await page.waitForTimeout(400);
  ok(m.state.settings.memory.notes === "Warm and plain.", "notes saved");
  const rows0 = await page.locator(".cp-row .cp-grow", { hasText: "Remove" }).count() + await page.locator('[data-act="rm"]').count();
  ok(rows0 === 4, "the files and folders the team knows are listed");
  await page.click('[data-act="rm"][data-id="c2"]'); await page.waitForTimeout(300);
  ok(!m.log.some((r) => r.method === "DELETE" && r.path.startsWith("/context/")), "a first tap on Remove asks first and sends nothing");
  ok((await page.locator(".cp-row").count()) >= 4 && (await page.locator('[data-act="rm-yes"]').count()) === 1, "the question has a Remove and a Keep");
  await page.click('[data-act="rm-yes"]'); await page.waitForTimeout(400);
  ok(m.log.some((r) => r.method === "DELETE" && r.path === "/context/c2"), "context item removed after the second tap");
  ok((await page.locator('[data-act="rm"]').count()) === 3, "three items left");
  await page.click('[data-act="drive"]'); await page.fill("#cp-drive", "https://drive.google.com/x"); await page.click('[data-act="drive-add"]'); await page.waitForTimeout(400);
  ok(m.log.some((r) => r.method === "POST" && r.body && r.body.kind === "drive"), "drive folder added");
  await page.close();

  // ---- Spending: the figures, then Max mode under its own small heading ----
  ({ page, m } = await open(b, "laptop", "mockup", "light", {}, ["settings", { section: "spend" }]));
  ok((await page.locator(".cp-lab", { hasText: /^Max mode$/ }).count()) === 1, "Spending has a small Max mode heading");
  ok((await page.locator('[data-act="on"]').count()) === 1 && (await page.locator('[data-act="helpers"]').count()) === 4 && (await page.locator("#cp-cap").count()) === 1, "Max mode: the switch, four Helpers and Most it may spend");
  ok((await page.locator(".cp-t", { hasText: "Likely cost" }).count()) === 1, "Likely cost is shown");
  ok((await page.locator('[data-act="start"]').count()) === 1 && (await page.locator('[data-act="stop"]').count()) === 1 && (await page.locator(".cp-lab", { hasText: "Recent runs" }).count()) === 1, "Start, Stop all and Recent runs are there");
  ok((await page.locator("#cp-cap").count()) === 1, "one cap box (no second Spending cap)");
  await page.click('[data-act="helpers"][data-n="2"]'); await page.waitForTimeout(300);
  ok(m.log.some((r) => r.method === "PUT" && r.path === "/max" && r.body.helpers === 2), "Helpers saved through the Max route");
  await page.fill("#cp-cap", "12"); await page.waitForTimeout(900);
  ok(m.log.some((r) => r.method === "PUT" && r.path === "/max" && r.body.cap_usd === 12), "the most it may spend is saved through the Max route");
  ok((await txt(page, ".cp-row")).some((x) => /Anchor/.test(x)) || (await page.content()).includes("Anchor"), "spending by Bot is listed");
  await page.close();

  // ---- Deploy ----
  ({ page, m } = await open(b, "phone", "mockup", "light", { needs: ["Confirm the team roles"] }, ["deploy"]));
  ok(await page.locator('[data-act="ask"]').isDisabled(), "deploy disabled while something is needed");
  await page.screenshot({ path: OUT + "deploy-needs-phone-mockup-light.png", fullPage: true });
  await page.close();
  ({ page, m } = await open(b, "phone", "mockup", "light", {}, ["deploy"]));
  await page.click('[data-act="ask"]');
  ok(!m.log.some((r) => r.method === "POST" && r.path === "/deploy"), "nothing sent before the confirm tap");
  await page.screenshot({ path: OUT + "deploy-confirm-phone-mockup-light.png", fullPage: true });
  await page.click('[data-act="go"]'); await page.waitForTimeout(400);
  const post = m.log.find((r) => r.method === "POST" && r.path === "/deploy");
  ok(post && post.body.confirm === "github" && post.body.target === "github", "deploy sent with confirm after the tap");
  await page.close();

  // ---- Deploy: a key value found in the work. Nothing is sent; one quiet "Send anyway" sends again for exactly those keys. ----
  ({ page, m } = await open(b, "phone", "mockup", "light", { keyFound: "files" }, ["deploy"]));
  await page.click('[data-act="ask"]'); await page.click('[data-act="go"]'); await page.waitForTimeout(400);
  ok((await page.locator(".cp-msg").allInnerTexts()).join(" ").includes("Nothing was sent. Your Fish Audio key is written in run.sh. Take it out, or send anyway."), "a key in the files: the plain sentence names the key and the file");
  ok((await page.locator('[data-act="anyway"]').count()) === 1 && (await page.locator('[data-act="anyway"]').innerText()) === "Send anyway", "one quiet Send anyway button");
  ok(!(await page.locator('[data-act="anyway"]').getAttribute("class")).includes("primary"), "Send anyway is not the main button");
  ok(m.log.filter((r) => r.method === "POST" && r.path === "/deploy").length === 1, "nothing more is sent until Send anyway is tapped");
  await page.screenshot({ path: OUT + "deploy-key-found-phone-mockup-light.png", fullPage: true });
  await page.click('[data-act="anyway"]'); await page.waitForTimeout(400);
  const again = m.log.filter((r) => r.method === "POST" && r.path === "/deploy")[1];
  ok(again && again.body.target === "github" && JSON.stringify(again.body.allow_keys) === JSON.stringify(["FISH_AUDIO_API_KEY"]), "Send anyway sends again naming exactly those keys");
  ok((await page.locator('[data-act="anyway"]').count()) === 0 && (await page.locator(".cp-status").count()) === 1, "after it goes, the button is gone and Sent shows");
  await page.close();
  ({ page, m } = await open(b, "phone", "mockup", "light", { keyFound: "step" }, ["deploy"]));
  await page.click('[data-act="ask"]'); await page.click('[data-act="go"]'); await page.waitForTimeout(400);
  ok((await page.locator(".cp-msg").allInnerTexts()).join(" ").includes("An earlier saved step still holds your Fish Audio key (a step of your work). Sending now would send that step too."), "a key only in an earlier step: a different plain sentence");
  await page.close();
  ({ page, m } = await open(b, "phone", "mockup", "light", { keyFound: "files", lang: "es" }, ["deploy"]));
  await page.click('[data-act="ask"]'); await page.click('[data-act="go"]'); await page.waitForTimeout(400);
  ok((await page.locator('[data-act="anyway"]').innerText()) === "Enviar de todos modos", "Spanish: Enviar de todos modos");
  ok((await page.locator(".cp-msg").allInnerTexts()).join(" ").includes("No se envió nada. Tu clave de Fish Audio está escrita en run.sh. Quítala, o envía de todos modos."), "Spanish: the key sentence");
  await page.screenshot({ path: OUT + "deploy-key-found-phone-mockup-light-es.png", fullPage: true });
  await page.close();

  // ---- Deploy: straight to GitHub's main line (the default), the choice kept per project, and what happens when GitHub's main moved ----
  ({ page, m } = await open(b, "phone", "mockup", "light", { landing: true }, ["deploy"]));
  ok((await page.locator('[data-act="way"][aria-checked="true"]').innerText()).includes("Straight to the main line") && (await page.locator('[data-act="way"]').count()) === 2, "the main line is chosen by default, the copy is the quiet second choice");
  ok(await page.locator('[data-act="way"]').first().evaluate((e) => e.getBoundingClientRect().height >= 47), "the choice rows are at least 47px tall on a phone");
  ok((await page.locator('[data-act="way"]').first().innerText()).includes("If your site is linked to GitHub, it goes live.") && (await page.locator('[data-act="way"]').nth(1).innerText()).includes("As a copy, I finish it on GitHub") && !(await page.locator('[data-act="way"]').nth(1).innerText()).includes("merge"), "the main-line row says it goes live when the site is linked; the copy row has no merge word");
  await page.click('[data-act="ask"]');
  ok((await page.locator(".cp-confirm .cp-sub").innerText()).includes("GitHub's main line"), "the confirm line says the work goes onto GitHub's main line");
  await page.click('[data-act="go"]'); await page.waitForTimeout(400);
  ok((await page.locator(".cp-next .cp-t").innerText()) === "It is on GitHub's main line.", "after a landing the sheet says it is on GitHub's main line");
  const landText = await page.locator("#vx-abody, .cp").first().innerText();
  ok(!/branch|push|fast-forward|commit/i.test(landText), "no git words on the sheet after a landing");
  ok((await page.locator(".cp-next .mb-btn").count()) === 1 && (await page.locator(".cp-next .mb-btn").innerText()) === "Open on GitHub", "one link to GitHub");
  await page.close();
  ({ page, m } = await open(b, "phone", "mockup", "light", { landing: true }, ["deploy"]));
  await page.click('[data-act="way"][data-id="copy"]'); await page.waitForTimeout(300);
  ok(m.log.some((r) => r.method === "PUT" && r.path === "/deploy/way" && r.body.way === "copy"), "choosing the copy way is saved for the project");
  await page.close();
  ({ page, m } = await open(b, "phone", "mockup", "light", { githubMoved: "moved" }, ["deploy"]));
  await page.click('[data-act="ask"]'); await page.click('[data-act="go"]'); await page.waitForTimeout(400);
  ok((await page.locator(".cp-confirm .cp-t").innerText()).includes("Nothing was sent."), "GitHub's main moved: the plain sentence says nothing was sent");
  ok((await page.locator('[data-act="bring"]').innerText()) === "Bring it in and deploy" && (await page.locator('[data-act="copy-once"]').innerText()) === "Send as a copy instead", "one clear choice, with the copy as the other way");
  ok(m.log.filter((r) => r.method === "POST" && r.path === "/deploy").length === 1, "nothing more is sent until the person chooses");
  await page.click('[data-act="bring"]'); await page.waitForTimeout(400);
  const brought = m.log.filter((r) => r.method === "POST" && r.path === "/deploy")[1];
  ok(brought && brought.body.bring_in === true && !brought.body.way, "Bring it in sends again asking to bring it in");
  ok((await page.locator(".cp-next .cp-t").innerText()) === "It is on GitHub's main line.", "after bringing it in it is on the main line");
  await page.close();
  ({ page, m } = await open(b, "phone", "mockup", "light", { githubMoved: "clash" }, ["deploy"]));
  await page.click('[data-act="ask"]'); await page.click('[data-act="go"]'); await page.waitForTimeout(400);
  ok((await page.locator('[data-act="bring"]').count()) === 0 && (await page.locator('[data-act="copy-once"]').innerText()) === "Send as a copy instead", "a clash offers only the copy");
  await page.click('[data-act="copy-once"]'); await page.waitForTimeout(400);
  const asCopy = m.log.filter((r) => r.method === "POST" && r.path === "/deploy")[1];
  ok(asCopy && asCopy.body.way === "copy" && !asCopy.body.bring_in, "the copy is sent as a copy, this one time");
  ok((await page.locator(".cp-next").innerText()).includes("vectocode/site-1"), "the copy shows the old next steps");
  await page.close();
  ({ page, m } = await open(b, "phone", "mockup", "light", { githubMoved: "refused", lang: "es" }, ["deploy"]));
  await page.click('[data-act="ask"]'); await page.click('[data-act="go"]'); await page.waitForTimeout(400);
  ok((await page.locator('[data-act="copy-once"]').innerText()) === "Mejor enviarlo como copia", "Spanish: send as a copy instead");
  await page.close();

  // ---- Max mode on its own (the part the composer's Max button now reaches through Spending) ----
  ({ page, m } = await open(b, "laptop", "mockup", "light", { diskMb: 1000 }, ["max"]));
  ok(await page.locator('[data-act="start"]').isDisabled(), "Start disabled with low disk");
  await page.screenshot({ path: OUT + "max-lowdisk-laptop-mockup-light.png", fullPage: true });
  await page.click('[data-act="stop"]'); await page.waitForTimeout(300);
  ok(m.log.some((r) => r.path === "/max/stop-all"), "Stop all sent");
  await page.close();

  // ---- Spending figures: an error has Try again; loading and empty states ----
  ({ page, m } = await open(b, "phone", "mockup", "light", { fail: /usage/ }, ["spend"]));
  ok((await page.locator('[data-act="retry"]').count()) === 1, "error state with Try again");
  await page.screenshot({ path: OUT + "usage-error-phone-mockup-light.png", fullPage: true });
  await page.close();
  ({ page, m } = await open(b, "phone", "mockup", "light", { empty: true }, ["context"]));
  await page.screenshot({ path: OUT + "context-empty-phone-mockup-light.png", fullPage: true });
  await page.close();
  ({ page, m } = await open(b, "phone", "mockup", "light", { slow: 1500 }, ["spend"]));
  await page.screenshot({ path: OUT + "usage-loading-phone-mockup-light.png", fullPage: true });
  await page.close();

  // ---- Ready to build?: every row from real data ----
  ({ page, m } = await open(b, "laptop", "mockup", "light", { asks: "two", vercelOn: false }, ["ready", { go: "record" }]));
  ok((await page.locator(".kx-ready").count()) === 5, "five rows in Ready to build?");
  const ID = { "Team": "team", "Keys and apps": "keys", "What the team knows": "know", "Code home": "code", "Where it goes live": "live" };
  const rowOf = (name) => page.locator(`.kx-ready[data-id="${ID[name]}"]`);
  ok((await rowOf("Team").locator(".kx-check").count()) === 1, "Team: a check when the team is confirmed (the same source as Looks good)");
  ok((await rowOf("Keys and apps").innerText()).includes("2 needed") && (await rowOf("Keys and apps").locator(".kx-st.need").count()) === 1, "Keys and apps: the count of open asks, in the signal colour");
  ok((await rowOf("What the team knows").locator(".kx-check").count()) === 1, "What the team knows: a check when a note or file exists");
  ok((await rowOf("Code home").locator(".kx-check").count()) === 1, "Code home: a check when a repository is connected");
  ok((await rowOf("Where it goes live").innerText()).includes("Set up") && (await rowOf("Where it goes live").locator(".kx-st.need").count()) === 1, "Where it goes live: Set up, in the signal colour, with no host connected");
  await rowOf("Where it goes live").click(); await rowOf("Keys and apps").click(); await rowOf("Team").click();
  ok(JSON.stringify((await page.evaluate(() => window.__go)).map((x) => x[0])) === JSON.stringify(["live", "keys", "team"]), "each row hands its own place to the app (Deploy tab, Settings section, team pane)");
  await page.close();
  ({ page, m } = await open(b, "laptop", "mockup", "light", { empty: true, noRepo: true, unconfirmed: true, noApps: true }, ["ready", { go: "record" }]));
  ok((await rowOf("Team").innerText()).includes("Set up") && (await rowOf("Team").locator(".kx-check").count()) === 0, "Team: Set up while the team is not confirmed");
  ok((await rowOf("Keys and apps").locator(".kx-check").count()) === 1, "Keys and apps: a check when nothing is asked for");
  ok((await rowOf("What the team knows").innerText()).includes("Optional") && (await rowOf("What the team knows").locator(".kx-quiet").count()) === 1 && (await rowOf("What the team knows").locator(".kx-st.need").count()) === 0, "What the team knows: a quiet Optional (never the signal colour) with no note or file");
  ok((await rowOf("Code home").innerText()).includes("Set up"), "Code home: Set up with no repository");
  await page.close();
  ({ page, m } = await open(b, "laptop", "mockup", "light", { vercelOn: true }, ["ready", {}]));
  ok((await rowOf("Where it goes live").locator(".kx-check").count()) === 1, "Where it goes live: a check once a deploy target is connected");
  await page.close();

  // ---- Settings on a phone: one list, one arrow ----
  ({ page, m } = await open(b, "phone", "mockup", "light", { asks: "two" }, ["settings", { onView: "record" }]));
  ok((await page.locator(".sx").getAttribute("data-view")) === "list", "phone: Settings opens on the list of sections");
  ok(await page.evaluate(() => window.__ctl.back()) === false, "phone: from the list the page's arrow goes to the project (back() says no)");
  await page.click('.sx-item[data-sec="keys"]'); await page.waitForTimeout(300);
  ok((await page.locator(".sx").getAttribute("data-view")) === "sec" && JSON.stringify(await page.evaluate(() => window.__views)).includes('"sec"'), "phone: a section opens and tells the page");
  ok((await page.locator(".sx-back").count()) === 0, "phone: no second arrow beside the section title");
  ok(await page.evaluate(() => window.__ctl.back()) === true && (await page.locator(".sx").getAttribute("data-view")) === "list", "phone: inside a section the page's arrow goes back to the list");
  ok(await page.evaluate(() => window.__ctl.back()) === false, "phone: then it goes to the project");
  await page.close();

  // ---- Keys on a phone: the status sits on its own line, left aligned, nothing wraps mid-phrase (English and Spanish) ----
  for (const lang of ["en", "es"]) {
    ({ page, m } = await open(b, "phone", "mockup", "light", { lang, asks: "two" }, ["keysApps", {}]));
    await page.click('[data-act="adv"]');
    await page.fill("#kx-name", "FISH_AUDIO_API_KEY"); await page.fill("#kx-val", "nope"); await page.click('[data-act="name-add"]'); await page.waitForTimeout(500);
    const want = lang === "es" ? "Guardada, pero Fish Audio la rechazó" : "Saved, but Fish Audio said no";
    const st = page.locator(".kx-st", { hasText: want });
    ok((await st.count()) === 1, `phone ${lang}: the refused key says "${want}"`);
    const g = await page.evaluate(() => [...document.querySelectorAll(".kx-row")].map((row) => {
      const q = (s) => row.querySelector(s), t = q(".cp-t"), st = q(".kx-st"), u = q(".kx-used");
      if (!t || !st) return null;
      const rt = t.getBoundingClientRect(), rs = st.getBoundingClientRect(), ru = u ? u.getBoundingClientRect() : rt, lines = Math.round(rs.height / parseFloat(getComputedStyle(st).lineHeight || 18));
      return { name: t.textContent.trim().slice(0, 24), below: rs.top >= Math.max(rt.bottom, ru.bottom) - 1, left: Math.abs(rs.left - rt.left) < 30, lines, whole: window.innerWidth >= rs.right };
    }).filter(Boolean));
    ok(g.length >= 3 && g.every((x) => x.below), `phone ${lang}: every row's status is under its name and where-used line (${g.length} rows)`);
    ok(g.every((x) => x.lines <= 1 && x.whole), `phone ${lang}: no status wraps or runs off the screen`);
    ok(g.every((x) => x.left), `phone ${lang}: statuses are left aligned with the name`);
    await page.screenshot({ path: OUT + `keys-status-phone-${lang}.png`, fullPage: true });
    await page.close();
  }

  // ---- Spanish: nothing left in English in these screens ----
  const EN = /\b(Ready to build|Keys and apps|What the team knows|Spending|Advanced|Basics|Set up|Optional|Max mode|Helpers|Likely cost|Recent runs|Network access|Where it runs|Paste a key|Saved|Working|Needed|Settings)\b/;
  for (const [name, fn, opts] of [["ready", "ready", {}], ["basics", "settings", { section: "basics" }], ["keys", "settings", { section: "keys" }], ["know", "settings", { section: "know" }], ["spend", "settings", { section: "spend" }], ["adv", "settings", { section: "adv" }]]) {
    ({ page, m } = await open(b, "laptop", "mockup", "light", { lang: "es", asks: "two" }, [fn, opts]));
    const words = await page.evaluate(() => { const out = []; const w = document.createTreeWalker(document.getElementById("host"), NodeFilter.SHOW_TEXT); for (let n = w.nextNode(); n; n = w.nextNode()) { const s = n.textContent.trim(); if (s && n.parentElement.getClientRects().length) out.push(s); } document.querySelectorAll("#host [aria-label],#host [title],#host [placeholder]").forEach((e) => ["aria-label", "title", "placeholder"].forEach((a) => { const v = e.getAttribute(a); if (v) out.push(v); })); return out; });
    const english = words.filter((x) => EN.test(x));
    ok(english.length === 0, `Spanish ${name}: nothing left in English${english.length ? " -> " + english.slice(0, 4).join(" | ") : ""}`);
    await page.close();
  }
  ({ page, m } = await open(b, "laptop", "mockup", "light", { lang: "es", asks: "two" }, ["ready", {}]));
  ok((await txt(page, ".cp-h"))[0] === "¿Listo para crear?", "Spanish: the checklist title is ¿Listo para crear?");
  await page.close();

  await b.close();
  console.log(fails ? `${fails} FAILED` : "all passed");
  process.exit(fails ? 1 : 0);
})();
