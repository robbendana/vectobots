// Slides: a Markdown deck (type "presentation") opens as slides you can edit, present and download.
module.exports = (t, H) => {
  const stamp = Date.now(), title = `E2E deck ${stamp}`;
  let deck;
  const doitall = () => H.botByName("Do-it-all");
  const find = async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title);
  const state = async () => (await H.api("GET", `/api/artifacts/${deck.id}/doc`)).body;

  t("slides", "a deck made by a Bot opens as slides; Edit changes a slide and saves a new version", async (ctx) => {
    const bot = await doitall();
    const f = `e2e-deck-${stamp}.md`;
    await H.sendViaApi(bot.id, `!sh printf '# Launch plan\\n\\n---\\n\\n# Who we invite\\n\\n- 50 people first\\n- Then 200\\n\\n---\\n\\n# Costs\\n\\nWe watch spend daily.\\n' > ./${f} && botctl artifact publish --file ./${f} --title "${title}" --type presentation --note "first"`);
    deck = await H.waitFor(find, { timeout: 30000, what: `deck "${title}"` });
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${deck.id}`);
    await page.locator(".sl-thumb").first().waitFor({ timeout: 15000 });
    if ((await page.locator(".sl-thumb").count()) !== 3) throw new Error("the deck has three slides");
    await H.shot?.(page, "slides-read-laptop");
    await page.locator(".sl-thumb").nth(1).click();
    await page.locator(".sl-stage h2", { hasText: "Who we invite" }).waitFor();
    await page.locator("[data-sl=edit]").click();
    await page.locator("#sl-words").fill("- 25 people first\n- Then 200");
    await page.waitForFunction(() => document.getElementById("sl-st")?.textContent === "Saved", null, { timeout: 10000 });
    const s = await state();
    if (s.version !== 2 || !s.text.includes("25 people first") || (s.text.match(/\n---\n/g) || []).length !== 2) throw new Error(`typing should make version 2 with two cuts, got ${JSON.stringify(s).slice(0, 300)}`);
    await page.locator("[data-sl=add]").click();
    await page.locator("#sl-title").fill("Questions");
    await page.waitForFunction(() => document.getElementById("sl-st")?.textContent === "Saved", null, { timeout: 10000 });
    if (!(await state()).text.includes("# Questions")) throw new Error("the new slide is saved");
  });

  t("slides", "Present opens full screen; arrow keys move; Esc leaves", async (ctx) => {
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${deck.id}`);
    await page.locator("[data-sl=present]").click();
    await page.locator(".sl-present .sl-slide h2", { hasText: "Launch plan" }).waitFor();
    await page.keyboard.press("ArrowRight");
    await page.locator(".sl-present .sl-slide h2", { hasText: "Who we invite" }).waitFor();
    await H.shot?.(page, "slides-present-laptop");
    await page.keyboard.press("Escape");
    await page.locator(".sl-present").waitFor({ state: "detached" });
  });

  t("slides", "a deck downloads as PowerPoint and PDF when the server has the tools", async () => {
    const r = await H.api("GET", `/api/artifacts/${deck.id}/v/${(await state()).version}/exports`);
    const ids = [...(r.body.options || []), ...(r.body.missing || [])].map((o) => o.id);
    for (const want of ["pptx", "pdf"]) if (!ids.includes(want)) throw new Error(`${want} should be offered, got ${ids}`);
    if ((r.body.options || []).some((o) => o.id === "docx")) throw new Error("a deck is not a Word file");
  });

  t("slides", "the PowerPoint and the PDF of a deck are real files with every slide", async () => {
    const v = (await state()).version, get = async (f) => { const r = await fetch(`${H.BASE}/api/artifacts/${deck.id}/v/${v}/export?format=${f}`, { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } }); if (!r.ok) throw new Error(`${f}: HTTP ${r.status}`); return Buffer.from(await r.arrayBuffer()); };
    const ppt = await get("pptx"), pdf = await get("pdf"), g = await get("gslides");
    if (ppt.slice(0, 2).toString() !== "PK" || g.length !== ppt.length) throw new Error("the PowerPoint should be an Office file, and the Google Slides file the same file");
    if (pdf.slice(0, 4).toString() !== "%PDF") throw new Error("the PDF should be a PDF");
    if ((pdf.toString("latin1").match(/\/Type\s*\/Page[^s]/g) || []).length < 4) throw new Error("the PDF should have a page for each of the 4 slides");
  });

  t("slides", "on a phone the deck shows one slide and a row of small ones", async (ctx) => {
    const page = await ctx.newPage("phone");
    await H.openApp(page, `view=review&a=${deck.id}`);
    await page.locator(".sl-stage").waitFor({ timeout: 15000 });
    const over = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
    if (over) throw new Error("the deck page scrolls sideways on a phone");
    await H.shot?.(page, "slides-read-phone");
  });

  t("slides", "a blank deck and a blank sheet can be started with no Bot, and open ready", async (ctx) => {
    const d = (await H.api("POST", "/api/artifacts/new-file", { type: "slides", title: `Blank deck ${stamp}` })).body;
    const sh = (await H.api("POST", "/api/artifacts/new-file", { type: "sheet", title: `Blank sheet ${stamp}` })).body;
    if (!d?.id || !sh?.id) throw new Error(`new-file should return ids, got ${JSON.stringify([d, sh])}`);
    if ((await H.api("POST", "/api/artifacts/new-file", { type: "movie" })).status !== 400) throw new Error("an unknown type is refused");
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${d.id}`);
    await page.locator(".sl-thumb").nth(1).waitFor({ timeout: 15000 });
    const x = (await H.api("GET", `/api/artifacts/${sh.id}/v/1/exports`)).body;
    const ids = (x.options || []).map((o) => o.id);
    for (const want of ["xlsx", "gsheets", "csv"]) if (!ids.includes(want)) throw new Error(`a sheet should offer ${want}, got ${ids}`);
  });

  t("slides", "Data: a sheet shows a Chart you can switch and save as a picture; a blank whiteboard starts with no Bot", async (ctx) => {
    const d = (await H.api("POST", "/api/artifacts/new-file", { type: "data", title: `Data ${stamp}` })).body;
    const w = (await H.api("POST", "/api/artifacts/new-file", { type: "whiteboard", title: `Board ${stamp}` }));
    if (w.status !== 200 && w.status !== 201) throw new Error(`a whiteboard should start, got ${w.status} ${JSON.stringify(w.body)}`);
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${d.id}`);
    await page.locator("[data-dt=toggle]").click();
    await page.locator("#dt-box .dt-svg rect").first().waitFor({ timeout: 10000 });
    const bars = await page.locator("#dt-box .dt-svg rect").count();
    if (bars < 10) throw new Error(`2 series x 5 months should be about 10 bars, got ${bars}`);
    await H.shot?.(page, "data-chart-laptop");
    await page.locator("[data-dt=lines]").click();
    await page.locator("#dt-box polyline").first().waitFor();
    await page.locator("[data-dt=pie]").click();
    await page.locator("#dt-box path").first().waitFor();
    const dl = page.waitForEvent("download", { timeout: 10000 });
    await page.locator("[data-dt=png]").click();
    if (!(await dl).suggestedFilename().endsWith(".png")) throw new Error("the picture should be a PNG");
    await H.openApp(page, `view=review&a=${w.body.id}`);
    await page.locator("#rv-stage iframe, #rv-stage .wb, .rv-stage").first().waitFor({ timeout: 15000 });
  });

  // The + menu offers Doc and Sheet only (Slides, Data and Whiteboard are behind flags); a Slides deck is still made by a Bot or the file route and opens ready to type.
  t("slides", "the New menu has Doc and Sheet, not Slides; a deck made by the file route opens ready to type", async (ctx) => {
    const page = await ctx.newPage("laptop");
    await H.openApp(page, "view=library");
    await page.locator("#new-btn").click();
    for (const id of ["doc", "sheet"]) await page.locator(`[data-new="${id}"]`).waitFor({ timeout: 10000 });
    if (await page.locator('[data-new="slides"]').count()) throw new Error("Slides is behind a flag and should not be in the New menu");
    await H.shot?.(page, "make-new-menu-laptop");
    await page.keyboard.press("Escape");
    const d = (await H.api("POST", "/api/artifacts/new-file", { type: "slides", title: `Typed ${stamp}` })).body;
    await H.openApp(page, `view=review&a=${d.id}`);
    await page.locator("[data-sl=edit]").click();
    await page.locator("#sl-title").waitFor({ timeout: 15000 });
    await page.locator("#sl-words").fill("- typed by hand");
    await page.waitForFunction(() => document.getElementById("sl-st")?.textContent === "Saved", null, { timeout: 10000 });
  });

  t("slides", "pictures and speaker notes: shown on the slide, notes in Present (N), both exported to PowerPoint; a picture from outside is dropped", async (ctx) => {
    const auth = { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") };
    const d = (await H.api("POST", "/api/artifacts/new-file", { type: "slides", title: `Pics ${stamp}` })).body;
    const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64");
    const up = await fetch(`${H.BASE}/api/artifacts/${d.id}/slide-image`, { method: "POST", headers: { ...auth, "Content-Type": "application/octet-stream" }, body: png });
    const { url } = await up.json();
    if (!up.ok || !/\/img\/[0-9a-f]+\.png$/.test(url)) throw new Error(`upload should answer a picture address, got ${up.status} ${url}`);
    const bad = await fetch(`${H.BASE}/api/artifacts/${d.id}/slide-image`, { method: "POST", headers: { ...auth }, body: Buffer.from("<svg onload=alert(1)>") });
    if (bad.status !== 400) throw new Error("a non-picture is refused");
    const text = `# Title\n\n---\n\n# With picture\n\n- one point\n\n![logo](${url})\n\n![evil](/etc/passwd)\n\n::: notes\nSay hello first.\n:::\n`;
    const s = (await H.api("GET", `/api/artifacts/${d.id}/doc`)).body;
    await H.api("POST", `/api/artifacts/${d.id}/doc/save`, { text, base: s.version, session: "t1" });
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${d.id}`);
    await page.locator(".sl-thumb").nth(1).click();
    await page.locator(`.sl-stage img[src="${url}"]`).waitFor({ timeout: 10000 });
    await page.locator(".sl-notes", { hasText: "Say hello first." }).waitFor();
    await H.shot?.(page, "slides-picture-laptop");
    await page.locator("[data-sl=present]").click();
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("n");
    await page.locator(".sl-pnotes", { hasText: "Say hello first." }).waitFor();
    await H.shot?.(page, "slides-notes-present-laptop");
    await page.keyboard.press("Escape");
    const v = (await H.api("GET", `/api/artifacts/${d.id}/doc`)).body.version;
    const r = await fetch(`${H.BASE}/api/artifacts/${d.id}/v/${v}/export?format=pptx`, { headers: auth });
    const z = Buffer.from(await r.arrayBuffer()).toString("latin1");
    if (!r.ok || !z.includes("ppt/media/") || !z.includes("notesSlides/")) throw new Error(`the PowerPoint should hold the picture and the notes (HTTP ${r.status}, media ${z.includes("ppt/media/")}, notes ${z.includes("notesSlides/")})`);
    if (z.includes("passwd")) throw new Error("an outside picture must not reach the file");
  });
};
