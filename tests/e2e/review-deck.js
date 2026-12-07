// A slide deck or web page handed in for review opens on the Boards screen: the bar, the slide, pins, one composer, Approve at the top,
// Reject / Delete / Download in the ⋯ menu. No separate Comment / Ask for changes / Reject row, no file facts on the page.
const path = require("path");

module.exports = (t, H) => {
  const EX = path.join(H.ROOT, "docs", "examples", "artifacts");
  const findArt = async (title) => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title);
  const waitArt = (title, pred = () => true) => H.waitFor(async () => { const a = await findArt(title); return a && pred(a) ? a : null; }, { timeout: 30000, what: `artifact "${title}"` });
  const noSideways = (p) => p.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1 && document.body.scrollWidth <= innerWidth + 1);

  for (const size of ["laptop", "phone"]) {
    t("review-deck", `a deck opens on the Boards screen: slide fits 16:9, Approve on top, a pin, one composer, menu holds Download and Delete (${size})`, async (ctx) => {
      const page = await ctx.newPage(size);
      await H.api("PUT", "/api/settings", { artifact_undo_ms: "1500" });
      const bot = await H.botByName("Do-it-all");
      const title = `E2E deck ${size} ${Date.now()}`;
      const local = `e2e-deck-${Date.now()}.html`;
      await H.sendViaApi(bot.id, `!sh cp "${path.join(EX, "slides-deck.html")}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type presentation --kind file --note "Deck for review"`);
      const a = await waitArt(title);
      await H.openApp(page, `view=review&a=${a.id}`);
      await page.locator(".bv").waitFor({ timeout: 15000 });
      await page.locator("#rv-iframe").waitFor({ timeout: 15000 });
      if (await page.locator("#rv-tools, .rv-checked, #rv-checked").count()) throw new Error("the old four-button row and the Checked block must not show on a deck");
      if ((await page.locator("#bv-decide [data-act=approve]").count()) !== 1) throw new Error("Approve is the one main button, in the top bar");
      if (await page.locator(".bv-bar .k-seg").count()) throw new Error("a deck has no Desktop/Phone switch");
      if (size === "laptop" && !/Presentation/.test(await page.locator(".bv-sub").innerText())) throw new Error("the sub line should say Presentation");
      const box = await page.locator("#rv-stage").boundingBox();
      if (Math.abs(box.width / box.height - 16 / 9) > 0.06) throw new Error(`the slide must be 16:9, it is ${box.width}x${box.height}`);
      if (!(await noSideways(page))) throw new Error("the review scrolls sideways");
      // A pin on the slide, then the comment goes with Send as one note.
      await page.click("[data-cmt]");
      await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.4);
      await page.locator("#rv-pintext").waitFor({ timeout: 5000 });
      await page.fill("#rv-pintext", "Shorter headline");
      await page.click("[data-pok]");
      await page.locator("#bv-text").waitFor({ timeout: 5000 });
      await H.shot(page, `review-deck-${size}`);
      // The ⋯ menu.
      await page.click("[data-rb-menu]");
      const items = (await page.locator('[role="menu"] [role="menuitem"], .k-menu button, .k-sheet button').allInnerTexts()).join("|");
      if (!/Download/.test(items) || !/Delete/.test(items) || !/Reject/.test(items)) throw new Error(`the menu should hold Download, Reject and Delete: ${items}`);
      await page.keyboard.press("Escape");
      // Send with the pin asks for changes (the pin goes as one note).
      await page.locator(".bv-crow [data-bvsend]").click();
      await waitArt(title, (x) => x.status === "changes");
      await H.api("PUT", "/api/settings", { artifact_undo_ms: null });
    });
  }
  for (const size of ["laptop", "phone"]) {
    t("review-deck", `a deck at all three text sizes: no sideways scroll, Approve and the composer stay on screen, the slide stays 16:9 (${size})`, async (ctx) => {
      const bot = await H.botByName("Do-it-all");
      const title = `E2E deck sizes ${size} ${Date.now()}`;
      const local = `e2e-decks-${Date.now()}.html`;
      await H.sendViaApi(bot.id, `!sh cp "${path.join(EX, "slides-deck.html")}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type presentation --kind file --note "Deck for review"`);
      const a = await waitArt(title);
      for (const text of ["mockup", "large", "larger"]) {
        const p = await ctx.newPage(size);
        await p.addInitScript((v) => { try { localStorage.setItem("mb-text-size", v); } catch {} }, text);
        await H.openApp(p, `view=review&a=${a.id}`);
        await p.locator("#rv-iframe").waitFor({ timeout: 15000 });
        await H.sleep(700);
        const m = await p.evaluate(() => {
          const R = (s) => document.querySelector(s)?.getBoundingClientRect();
          const ap = R("#bv-decide [data-act=approve]"), dock = R("#bv-dock"), st = R("#rv-stage");
          return { side: document.documentElement.scrollWidth > innerWidth + 1, W: innerWidth, H: innerHeight, ap, dock, st };
        });
        const problems = [];
        if (m.side) problems.push("scrolls sideways");
        if (!m.ap || m.ap.right > m.W + 0.5 || m.ap.left < 0) problems.push("Approve is off screen");
        if (!m.dock || m.dock.bottom > m.H + 1) problems.push("the composer is off screen");
        if (!m.st || Math.abs(m.st.width / m.st.height - 16 / 9) > 0.06) problems.push("the slide is not 16:9");
        await H.shot(p, `review-deck-${size}-${text}`);
        await p.close();
        if (problems.length) throw new Error(`${size}, text ${text}: ${problems.join("; ")}`);
      }
    });
  }
  // A PowerPoint is drawn as page pictures on the same screen. Needs soffice and pandoc on the machine (the pages are made by the server).
  const has = (c) => require("child_process").spawnSync("sh", ["-c", `command -v ${c}`]).status === 0;
  for (const size of ["laptop", "phone"]) {
    t("review-deck", `a PowerPoint shows as pages on the Boards screen: Approve on top, no sideways scroll, pages fit the width, Download in the menu (${size})`, { slow: true }, async (ctx) => {
      const sup = (await H.api("GET", "/api/files/preview-support")).body;
      if (!sup.office || !has("soffice") || !has("pandoc")) H.skip("soffice and pandoc are not on this machine");
      const bot = await H.botByName("Do-it-all");
      const title = `E2E pptx ${size} ${Date.now()}`;
      const local = `e2e-pp-${Date.now()}.pptx`;
      await H.sendViaApi(bot.id, `!sh printf '%% Plan\\n\\n# One\\n\\n- a\\n\\n# Two\\n\\n- b\\n' | pandoc -o ./${local} && botctl hand-in ./${local} --title "${title}" --note "Slides"`);
      const a = await waitArt(title);
      const page = await ctx.newPage(size);
      await page.addInitScript(() => { try { localStorage.setItem("mb-text-size", "larger"); } catch {} });
      await H.openApp(page, `view=review&a=${a.id}`);
      await page.locator(".rv-pg img").first().waitFor({ timeout: 90000 });
      if (!(await page.locator(".bv").count()) || (await page.locator("#rv-tools").count())) throw new Error("pages open on the Boards screen");
      if ((await page.locator("#bv-decide [data-act=approve]").count()) !== 1) throw new Error("Approve is in the top bar");
      if (!(await noSideways(page))) throw new Error("scrolls sideways");
      const w = await page.locator(".rv-pg").first().evaluate((e) => e.getBoundingClientRect().width), W = await page.evaluate(() => innerWidth);
      if (w > W) throw new Error(`a page is wider than the screen: ${w} > ${W}`);
      await H.shot(page, `review-pptx-${size}`);
      await page.click("[data-rb-menu]");
      const items = (await page.locator('[role="menu"] [role="menuitem"]').allInnerTexts()).join("|");
      if (!/Download/.test(items)) throw new Error(`the menu should hold Download: ${items}`);
      if (/What changed/.test(items)) throw new Error("a first version has nothing to compare");
    });
  }
  // A file that is not what its name says, on a server that has the tools: the Boards screen shows the plain card, Approve is in the top bar,
  // and the composer takes a note.
  for (const [ext, body] of [["docx", "PK\\003\\004 not really a zip"], ["pdf", "this is not a pdf"]]) {
    t("review-deck", `a broken .${ext} on the Boards screen is the "Can't preview" card; Approve and the composer still work`, async (ctx) => {
      const sup = (await H.api("GET", "/api/files/preview-support")).body;
      if (!sup.office || !has("soffice")) H.skip("soffice is not on this machine");
      const bot = await H.botByName("Do-it-all");
      const title = `E2E broken ${ext} ${Date.now()}`;
      const local = `e2e-bk-${Date.now()}.${ext}`;
      await H.sendViaApi(bot.id, `!sh printf '${body}' > ./${local} && botctl hand-in ./${local} --title "${title}"`);
      const a = await waitArt(title);
      for (const size of ["laptop", "phone"]) {
        const page = await ctx.newPage(size);
        await H.openApp(page, `view=review&a=${a.id}`);
        await page.locator(".bv .rv-filecard", { hasText: /Can.t preview/ }).waitFor({ timeout: 30000 }); // first "Preparing the pages", then the plain card
        if (await page.locator("#rv-tools").count()) throw new Error("no old four-button row");
        if (!(await noSideways(page))) throw new Error("scrolls sideways");
        await H.shot(page, `review-broken-${ext}-${size}`);
        if (size === "phone") {
          await page.fill("#bv-text", "Please send a real file");
          await page.locator(".bv-crow [data-bvsend]").click();
          await H.waitFor(async () => ((await H.api("GET", `/api/artifacts/${a.id}/comments`)).body || []).length >= 1 || (await findArt(title)).status !== "pending", { what: "the note to be sent" });
        } else {
          if ((await page.locator("#bv-decide [data-act=approve]").count()) !== 1) throw new Error("Approve is in the top bar");
        }
      }
    });
  }
  // A Library review queue keeps "1 of N" and the keys, so a PDF, Word or PowerPoint file inside it stays on the old page.
  t("review-deck", "a Word file inside a Library review queue keeps '1 of 2' and the old page", { slow: true }, async (ctx) => {
    const sup = (await H.api("GET", "/api/files/preview-support")).body;
    if (!sup.office || !has("soffice") || !has("pandoc")) H.skip("soffice and pandoc are not on this machine");
    const bot = await H.botByName("Do-it-all");
    const st = Date.now();
    const t1 = `E2E queue docx ${st}`, t2 = `E2E queue txt ${st}`;
    await H.sendViaApi(bot.id, `!sh printf '%% Plan\\n\\n# One\\n' | pandoc -o ./q${st}.docx && botctl hand-in ./q${st}.docx --title "${t1}"`);
    await H.sendViaApi(bot.id, `!sh printf 'hello\\n' > ./q${st}.txt && botctl hand-in ./q${st}.txt --title "${t2}"`);
    const a = await waitArt(t1), b = await waitArt(t2);
    const page = await ctx.newPage("laptop");
    await H.openApp(page, "view=library");
    await page.evaluate(([x, y]) => MB.review.open(x, [x, y]), [a.id, b.id]);
    await page.locator(".rv-qpos", { hasText: "1 of 2" }).waitFor({ timeout: 90000 });
    if (await page.locator(".bv").count()) throw new Error("inside a queue the file stays on the old page");
    await page.locator("#rv-tools").waitFor({ timeout: 5000 });
  });
};
