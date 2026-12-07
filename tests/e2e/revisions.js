// Revisions: files belong to the Library and boards to Boards, Back goes where you came from, and a file's side panel folds away.
module.exports = (t, H) => {
  const doitall = () => H.botByName("Do-it-all");
  const findArt = async (title) => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title);
  const waitArt = (title) => H.waitFor(async () => findArt(title), { timeout: 30000, what: `artifact "${title}"` });
  const stamp = Date.now();
  const mdTitle = `E2E rev md ${stamp}`, boardTitle = `E2E rev board ${stamp}`;
  let md, board;

  t("revisions", "a Markdown file labelled as a mockup is a file, and Boards does not list it", async (ctx) => {
    const bot = await doitall();
    const f = `e2e-rev-${stamp}.md`, h = `e2e-rev-${stamp}.html`;
    await H.sendViaApi(bot.id, `!sh printf '# Notes\\nsome words\\n' > ./${f} && botctl artifact publish --file ./${f} --title "${mdTitle}" --type mockup --note "notes"`);
    await H.sendViaApi(bot.id, `!sh printf '<html><body><h1>Board</h1></body></html>' > ./${h} && botctl artifact publish --file ./${h} --title "${boardTitle}" --type mockup --note "board"`);
    md = await waitArt(mdTitle); board = await waitArt(boardTitle);
    if (md.kind !== "file") throw new Error(`a .md should be a file, got kind "${md.kind}"`);
    if (board.kind !== "design") throw new Error(`an html mockup should be a design board, got "${board.kind}"`);
    const page = await ctx.newPage("desktop");
    await H.openApp(page, "view=make");
    await page.locator("#view-body .mk-item", { hasText: boardTitle }).first().waitFor({ timeout: 15000 });
    if (await page.locator("#view-body .mk-item", { hasText: mdTitle }).count()) throw new Error("Boards lists a Markdown file");
    await H.openApp(page, "view=library");
    await page.locator("#view-body", { hasText: mdTitle }).first().waitFor({ timeout: 15000 });
  });

  t("revisions", "Back goes to the page the file or board was opened from", async (ctx) => {
    const page = await ctx.newPage("desktop");
    const back = async () => (await page.locator(".rv-back span, .bv-back span").first().textContent()).trim();
    // A file opened from Today goes back to Today; from nowhere (a link), to the Library.
    await H.openApp(page, "view=waiting");
    await page.evaluate((id) => MB.review.open(id), md.id);
    await page.locator(".rv-file").waitFor({ timeout: 15000 });
    const from = await page.evaluate(() => MB._allViews().find((v) => v.id === "waiting")?.title);
    if ((await back()) !== from) throw new Error(`a file opened from ${from} says Back to "${await back()}"`);
    await page.locator("[data-back]").first().click();
    await page.waitForFunction(() => MB.state.view === "waiting", null, { timeout: 10000 });
    await H.openApp(page, `view=review&a=${md.id}`);
    await page.locator(".rv-file").waitFor({ timeout: 15000 });
    if ((await back()) !== "Library") throw new Error(`a file opened by link says Back to "${await back()}"`);
    await page.locator("[data-back]").first().click();
    await page.waitForFunction(() => MB.state.view === "library", null, { timeout: 10000 });
    // A board opened from Boards goes back to Boards.
    await H.openApp(page, "view=make");
    await page.locator("#view-body .mk-item", { hasText: boardTitle }).first().click();
    await page.locator(".bv-back").waitFor({ timeout: 15000 });
    if ((await back()) !== "Boards") throw new Error(`a board says Back to "${await back()}"`);
    await page.locator(".bv-back").click();
    await page.waitForFunction(() => MB.state.view === "make", null, { timeout: 10000 });
  });

  t("revisions", "a file's side panel folds away on a laptop and comes back", async (ctx) => {
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${md.id}`);
    await page.locator(".rv-file .rv-rail").waitFor({ timeout: 15000 });
    const rail = page.locator(".rv-file .rv-rail");
    if (!(await rail.isVisible())) throw new Error("the panel should start open");
    if (!(await page.locator(".rv-file .rv-rail [data-rail-fold]").isVisible())) throw new Error("the hide button should sit inside the panel's own header");
    if (await page.locator("[data-rail-toggle]").count()) throw new Error("the old Hide panel button in the bar should be gone");
    if (!(await page.locator(".rv-file .rv-rail #rv-del-slot [data-del]").count())) throw new Error("Delete should sit at the bottom of the panel");
    await page.locator(".rv-file .rv-rail [data-rail-fold]").click();
    if (await rail.isVisible()) throw new Error("the panel is still showing after Hide panel");
    const w = await page.locator(".rv-file .rv-stage-wrap").evaluate((e) => e.getBoundingClientRect().width);
    if (w < 800) throw new Error(`the file should use the freed space, it is ${w}px wide`);
    await H.shot(page, "revisions-panel-hidden-desktop");
    await page.reload(); // remembered on this device
    await page.locator(".rv-file").waitFor({ timeout: 15000 });
    if (await page.locator(".rv-file .rv-rail").isVisible()) throw new Error("the choice was not remembered");
    if (!(await page.locator(".rv-file .rv-strip").isVisible())) throw new Error("the labelled strip should show while the panel is hidden");
    await page.locator(".rv-file .rv-strip").click();
    if (!(await page.locator(".rv-file .rv-rail").isVisible())) throw new Error("Show panel did not bring it back");
    await H.shot(page, "revisions-panel-shown-desktop");
    // Pressing Comment while it is hidden brings it back. A Markdown file is an editable Doc with no Comment button, so this is tried on a text file.
    await page.locator(".rv-file .rv-rail [data-rail-fold]").click();
    const bot = await doitall(), txtTitle = `E2E rev txt ${stamp}`;
    await H.sendViaApi(bot.id, `!sh printf 'some words\\n' > ./e2e-rev-${stamp}.txt && botctl hand-in ./e2e-rev-${stamp}.txt --title "${txtTitle}" --note "notes"`);
    const txt = await waitArt(txtTitle);
    try {
      await H.openApp(page, `view=review&a=${txt.id}`);
      await page.locator(".rv-file #rv-doc .rv-pre").waitFor({ timeout: 15000 });
      if (await page.locator(".rv-file .rv-rail").isVisible()) throw new Error("the hidden panel should stay hidden on the next file");
      await page.locator("#rv-tools [data-cmt]").click();
      if (!(await page.locator(".rv-file .rv-rail").isVisible())) throw new Error("Comment should show the panel again");
    } finally { await H.api("DELETE", `/api/artifacts/${txt.id}`); }
    const ph = await ctx.newPage("phone");
    await H.openApp(ph, `view=review&a=${md.id}`);
    await ph.locator(".rv-file").waitFor({ timeout: 15000 });
    if (await ph.locator(".rv-rail [data-rail-fold]").isVisible()) throw new Error("the fold button should not show on a phone");
  });
  // A Bot's link to a Markdown file (as in a Sprint note) opens a readable page in the app, never raw text in a tab.
  for (const size of ["desktop", "phone"]) t("revisions", `a chat link to a .md opens it as a readable page (${size})`, async (ctx) => {
    const bot = await doitall();
    const body = "# Venue plan\n\nShort intro with **bold** text.\n\n| Item | Cost | Owner | Notes |\n|---|---|---|---|\n| Hall | 1200 | Maya | Deposit due on the first of the month, nothing else |\n\n```js\nconst veryLongLine = 'x'.repeat(200) + 'y'.repeat(200);\n```\n";
    const up = await fetch(`${H.BASE}/api/bots/${bot.id}/files`, { method: "POST", headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "X-Filename": encodeURIComponent(`venue-${stamp}.md`), "Content-Type": "application/octet-stream" }, body });
    if (up.status !== 201) throw new Error(`upload gave ${up.status}`);
    const id = (await up.json()).id;
    const page = await ctx.newPage(size);
    await H.openApp(page, "view=library");
    await page.evaluate(([id, name]) => { const d = document.createElement("div"); d.id = "e2e-link"; d.style.cssText = "position:fixed;top:60px;left:10px;z-index:5;background:#fff;padding:8px"; d.innerHTML = MB.md(`[${name}](file:${id})`); document.body.appendChild(d); }, [id, `venue-${stamp}.md`]);
    await page.locator("#e2e-link a.mb-fl").click();
    await page.locator("#mbf-pv .rv-doc h1").waitFor({ timeout: 10000 });
    const m = await page.evaluate(() => {
      const b = document.querySelector("#mbf-pv .mbf-pv-b"), doc = document.querySelector("#mbf-pv .rv-doc");
      return { font: parseFloat(getComputedStyle(doc).fontSize), tables: doc.querySelectorAll("table").length, pageOver: document.documentElement.scrollWidth > innerWidth + 1, bodyOver: b.scrollWidth > b.clientWidth + 1, docW: doc.getBoundingClientRect().width, win: innerWidth };
    });
    if (m.font < 16) throw new Error(`text is ${m.font}px`);
    if (!m.tables) throw new Error("the table was not drawn");
    if (m.pageOver) throw new Error("the page scrolls sideways");
    await H.shot(page, `revisions-md-viewer-${size}`);
    // Listen reads the page aloud with the Bot voice; a second tap stops it. (The dev server's fake voice answers with a tone.)
    const listen = page.locator("#mbf-pv .mb-listen");
    await listen.waitFor({ timeout: 10000 });
    const made = page.waitForResponse((res) => res.url().endsWith("/api/speech") && res.request().method() === "POST", { timeout: 20000 });
    await listen.click();
    if ((await made).status() !== 200) throw new Error("Listen: the server could not make speech");
    await page.waitForFunction(() => /Stop/.test(document.querySelector("#mbf-pv .mb-listen")?.textContent || ""), null, { timeout: 10000 }).catch(() => { throw new Error("Listen did not turn into Stop"); });
    await H.shot(page, `revisions-listen-${size}`);
    await listen.click();
    await page.waitForFunction(() => /Listen/.test(document.querySelector("#mbf-pv .mb-listen")?.textContent || ""), null, { timeout: 10000 }).catch(() => { throw new Error("a second tap did not stop Listen"); });
    await page.keyboard.press("Escape");
  });
  // A PDF opens in the app as pages (a phone browser can't show one in a tab), from a chat link and from the Library.
  for (const size of ["desktop", "phone"]) t("revisions", `a PDF opens in the app as pages (${size})`, async (ctx) => {
    const bot = await doitall();
    const pdf = Buffer.from(`%PDF-1.4
1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj
2 0 obj<</Type/Pages/Kids[3 0 R 5 0 R]/Count 2>>endobj
3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R/Resources<</Font<</F1 7 0 R>>>>>>endobj
4 0 obj<</Length 66>>stream
BT /F1 36 Tf 72 700 Td (Venue contract page one) Tj ET
endstream
endobj
5 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 6 0 R/Resources<</Font<</F1 7 0 R>>>>>>endobj
6 0 obj<</Length 66>>stream
BT /F1 36 Tf 72 700 Td (Venue contract page two) Tj ET
endstream
endobj
7 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj
trailer<</Root 1 0 R/Size 8>>
%%EOF`);
    const up = await fetch(`${H.BASE}/api/bots/${bot.id}/files`, { method: "POST", headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "X-Filename": encodeURIComponent(`contract-${stamp}.pdf`), "Content-Type": "application/octet-stream" }, body: pdf });
    if (up.status !== 201) throw new Error(`upload gave ${up.status}`);
    const id = (await up.json()).id;
    const page = await ctx.newPage(size);
    await H.openApp(page, "view=library");
    await page.evaluate(([id, name]) => { const d = document.createElement("div"); d.id = "e2e-link"; d.style.cssText = "position:fixed;top:60px;left:10px;z-index:5;background:#fff;padding:8px"; d.innerHTML = MB.md(`[${name}](file:${id})`); document.body.appendChild(d); }, [id, `contract-${stamp}.pdf`]);
    await page.locator("#e2e-link a.mb-fl").click();
    await page.locator("#mbf-pv .mbf-pdf-page canvas").first().waitFor({ timeout: 20000 });
    await page.waitForFunction(() => document.querySelectorAll("#mbf-pv .mbf-pdf-page canvas").length === 2, null, { timeout: 20000 });
    const m = await page.evaluate(() => ({ pageOver: document.documentElement.scrollWidth > innerWidth + 1, w: document.querySelector("#mbf-pv .mbf-pdf-page canvas").getBoundingClientRect().width, win: innerWidth }));
    if (m.pageOver) throw new Error("the page scrolls sideways");
    if (m.w < Math.min(m.win, 800) * 0.8) throw new Error(`the PDF page is only ${m.w}px wide in a ${m.win}px window`);
    await H.shot(page, `revisions-pdf-viewer-${size}`);
    // The safety options are always passed to pdf.js (CVE-2024-4367): what getDocument was last given.
    const o = await page.evaluate(() => MB.pdfLastOptions);
    if (o.isEvalSupported !== false || o.enableXfa !== false) throw new Error(`pdf.js was opened without the safety options: ${JSON.stringify({ e: o.isEvalSupported, x: o.enableXfa })}`);
  });
  // A long PDF does not keep every page in memory: pages far from the screen are let go and drawn again when they come back.
  t("revisions", "a 40-page PDF keeps only the pages near the screen drawn (phone)", async (ctx) => {
    const bot = await doitall(), N = 40;
    let o = "1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[" + Array.from({ length: N }, (_, k) => `${10 + k * 2} 0 R`).join(" ") + `]/Count ${N}>>endobj\n7 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\n`;
    for (let k = 0; k < N; k++) { const c = `BT /F1 36 Tf 72 700 Td (Page number ${k + 1}) Tj ET`; o += `${10 + k * 2} 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents ${11 + k * 2} 0 R/Resources<</Font<</F1 7 0 R>>>>>>endobj\n${11 + k * 2} 0 obj<</Length ${c.length}>>stream\n${c}\nendstream\nendobj\n`; }
    const pdf = Buffer.from(`%PDF-1.4\n${o}trailer<</Root 1 0 R/Size 100>>\n%%EOF`);
    const up = await fetch(`${H.BASE}/api/bots/${bot.id}/files`, { method: "POST", headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "X-Filename": encodeURIComponent(`long-${stamp}.pdf`), "Content-Type": "application/octet-stream" }, body: pdf });
    if (up.status !== 201) throw new Error(`upload gave ${up.status}`);
    const id = (await up.json()).id;
    const page = await ctx.newPage("phone");
    await H.openApp(page, "view=library");
    await page.evaluate(([id, name]) => { const d = document.createElement("div"); d.id = "e2e-link"; d.style.cssText = "position:fixed;top:60px;left:10px;z-index:5;background:#fff;padding:8px"; d.innerHTML = MB.md(`[${name}](file:${id})`); document.body.appendChild(d); }, [id, `long-${stamp}.pdf`]);
    await page.locator("#e2e-link a.mb-fl").click();
    await page.locator("#mbf-pv .mbf-pdf-page canvas").first().waitFor({ timeout: 20000 });
    const drawn = () => page.evaluate(() => [...document.querySelectorAll("#mbf-pv .mbf-pdf-page canvas")].filter((c) => c.width > 0).length);
    for (const y of [3000, 8000, 14000, 20000]) { await page.evaluate((y) => { document.querySelector("#mbf-pv .mbf-pv-b").scrollTop = y; }, y); await H.sleep(900); }
    const n = await drawn();
    if (n >= 20 || n < 1) throw new Error(`${n} pages are drawn at once in a 40-page PDF`);
    await page.evaluate(() => { document.querySelector("#mbf-pv .mbf-pv-b").scrollTop = 0; }); await H.sleep(1200);
    if (!(await page.locator("#mbf-pv .mbf-pdf-page[data-page='1'] canvas").count())) throw new Error("page 1 was not drawn again when it came back");
  });
};
