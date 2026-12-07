// Editable Sheets: type in a cell, a Bot changes cells, you keep them or put them back; select cells and ask the Bot; export .xlsx.
module.exports = (t, H) => {
  const stamp = Date.now(), title = `E2E sheet ${stamp}`;
  let sheet;
  const doitall = () => H.botByName("Do-it-all");
  const find = async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title);
  const state = async () => (await H.api("GET", `/api/artifacts/${sheet.id}/sheet`)).body;
  const asBot = { noAuth: true, headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } };

  t("sheets", "a Bot's CSV file opens as a Sheet you can edit; typing in a cell saves a new version", async (ctx) => {
    const bot = await doitall();
    const f = `e2e-sheet-${stamp}.csv`;
    await H.sendViaApi(bot.id, `!sh printf 'Name,Seats,Note\\nAnna,200,hi\\nBen,50,\\n' > ./${f} && botctl hand-in ./${f} --title "${title}" --note "first"`);
    sheet = await H.waitFor(find, { timeout: 30000, what: `sheet "${title}"` });
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${sheet.id}`);
    await page.locator("#sx-tools [data-sx=edit]").waitFor({ timeout: 15000 });
    if (await page.locator(".bv-decide .k-btn").isVisible().catch(() => false)) throw new Error("a Sheet should show no Approve");
    if (await page.locator(".bv-cbtn").isVisible().catch(() => false)) throw new Error("a Sheet should show no Comments button");
    await page.locator("[data-sx=edit]").click();
    await page.locator('#sx-body td[data-r="1"][data-c="1"]').click();
    await page.locator("#sx-in").fill("250");
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.getElementById("sx-st")?.textContent === "Saved", null, { timeout: 10000 });
    const s = await state();
    if (s.version !== 2 || s.rows[1][1] !== "250") throw new Error(`typing should make version 2 with 250, got ${JSON.stringify(s).slice(0, 200)}`);
    await page.locator("[data-sx=done]").click();
    await page.locator('#sx-body td[data-r="1"][data-c="1"]', { hasText: "250" }).waitFor({ timeout: 15000 });
  });

  // Moving a row or column inside a total keeps the total over the same block; a single reference follows the moved line.
  t("sheets", "moving a row or column keeps the total over the same block and a single reference follows its line", async (ctx) => {
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${sheet.id}`);
    await page.locator("[data-sx=edit]").waitFor({ timeout: 15000 });
    const r = await page.evaluate(() => {
      const sw = MB.sx.swapRefs;
      return [sw("=SUM(A2:A4)", "row", 1, 3), sw("=SUM(A2:A4)", "row", 2, 3), sw("=SUM(A2:A3)", "row", 1, 2), sw("=SUM(A1:C1)", "col", 0, 2), sw("=B3/B10", "row", 2, 3), sw("=A1+C1", "col", 0, 2), sw("=SUM(B2:B5)", "row", 4, 5), sw("=SUM(B2:D2)", "col", 3, 4)];
    });
    const want = ["=SUM(A2:A4)", "=SUM(A2:A4)", "=SUM(A2:A3)", "=SUM(A1:C1)", "=B4/B10", "=C1+A1", "=SUM(B2:B4)", "=SUM(B2:C2)"];
    if (JSON.stringify(r) !== JSON.stringify(want)) throw new Error(`swapped references: ${JSON.stringify(r)}`);
  });

  t("sheets", "a Bot's cell change shows Keep and Put back; Put back returns the old words as a new version", async (ctx) => {
    const bot = await doitall();
    const v = (await state()).version;
    await H.sendViaApi(bot.id, `!sh botctl sheet set --id ${sheet.id} --base ${v} --set "B2=300" --set "C3=late" --note "bigger"`);
    await H.waitFor(async () => (await state()).marks.length === 2, { timeout: 30000, what: "two changes waiting" });
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${sheet.id}`);
    await page.locator("#sx-bar").waitFor({ timeout: 15000 });
    await page.locator('#sx-body td.sx-chg[data-r="1"][data-c="1"]', { hasText: "300" }).waitFor();
    await page.locator("[data-sx=toggle]").click();
    await page.locator("#sx-list li", { hasText: "250" }).waitFor();
    await page.locator('#sx-list [data-sx=putback][data-i="0"]').click();
    await H.waitFor(async () => { const s = await state(); return s.marks.length === 1 && s.rows[1][1] === "250" && s.rows[2][2] === "late"; }, { timeout: 15000, what: "one change put back" });
    await H.api("POST", `/api/artifacts/${sheet.id}/sheet/keep`, {});
    const s = await state();
    if (s.marks.length || s.rows[2][2] !== "late") throw new Error("Keep should clear the marks and leave the cells");
  });

  t("sheets", "select cells and Ask sends the cells and the request to the Bot", async (ctx) => {
    const bot = await doitall();
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${sheet.id}`);
    await page.locator("#sx-body").waitFor({ timeout: 15000 });
    await page.locator('#sx-body td[data-r="1"][data-c="0"]').click();
    await page.locator('#sx-body td[data-r="2"][data-c="1"]').click({ modifiers: ["Shift"] });
    await page.locator(".sx-range", { hasText: "A2:B3" }).waitFor();
    await page.locator("[data-sx=ask]").click();
    await page.locator("#sx-in2").fill("Make the seats double");
    await page.locator("[data-sx=send]").click();
    await H.waitFor(async () => (await H.messages(bot.id)).some((m) => m.role === "user" && /cells A2:B3/.test(m.text || "") && /botctl sheet set/.test(m.text || "") && /Make the seats double/.test(m.text || "")), { timeout: 15000, what: "the request in the Bot's chat" });
  });

  t("sheets", "Keep and Put back refuse an answer for a change the screen did not show", async () => {
    const bot = await doitall();
    const v = (await state()).version;
    await H.sendViaApi(bot.id, `!sh botctl sheet set --id ${sheet.id} --base ${v} --set "A3=Benito"`);
    await H.waitFor(async () => (await state()).marks.length === 1, { timeout: 30000, what: "a change waiting" });
    for (const [p, body] of [["keep", { index: 0, cell: "A9", new: "x" }], ["putback", { count: 5 }]]) {
      const r = await H.api("POST", `/api/artifacts/${sheet.id}/sheet/${p}`, body);
      if (r.status !== 409) throw new Error(`${p} with a stale picture should be 409, got ${r.status}`);
    }
    if ((await state()).marks.length !== 1) throw new Error("a refused answer must leave the change waiting");
    await H.api("POST", `/api/artifacts/${sheet.id}/sheet/keep`, { count: 1 });
    if ((await state()).marks.length) throw new Error("Keep all with the right count should work");
  });

  t("sheets", "reading: a column letter sorts, a press on a cell goes back to the file's order; kept words of another sheet are never lost", async (ctx) => {
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${sheet.id}`);
    await page.locator("#sx-body").waitFor({ timeout: 15000 });
    await page.evaluate(() => localStorage.setItem("mb.sheets.unsaved.99999", JSON.stringify({ id: 99999, rows: [["x"]], base: 1, session: "s" })));
    const first = () => page.locator('#sx-body tr:nth-child(2) td[data-c="0"]').innerText();
    const before = await first();
    await page.locator('[data-sx-col="0"]').click();
    await page.locator('[data-sx-col="0"][aria-sort="ascending"]').waitFor();
    await page.locator('[data-sx-col="0"]').click();
    await page.locator('[data-sx-col="0"][aria-sort="descending"]').waitFor();
    if ((await first()) === before) throw new Error("descending should change the first data row");
    await page.locator('#sx-body td[data-r="1"][data-c="0"]').click();
    await page.locator('[data-sx-col="0"][aria-sort="none"]').waitFor();
    if ((await first()) !== before) throw new Error("a press on a cell should bring back the file's order");
    await page.locator("[data-sx=edit]").click();
    await page.locator('#sx-body td[data-r="1"][data-c="1"]').click();
    await page.locator("#sx-in").fill("777");
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => document.getElementById("sx-st")?.textContent === "Saved", null, { timeout: 10000 });
    if (!(await page.evaluate(() => localStorage.getItem("mb.sheets.unsaved.99999")))) throw new Error("typing in one sheet must not remove words kept for another");
    await page.evaluate(() => localStorage.removeItem("mb.sheets.unsaved.99999"));
  });

  t("sheets", "pinned lines stay in order when scrolled and the typing box floats without moving a column", async (ctx) => {
    const s0 = await state(), rows = [];
    for (let r = 0; r < 60; r++) rows.push(Array.from({ length: 14 }, (_, c) => (r === 0 ? `H${c}` : c === 0 ? `row${r}` : String(r * c))));
    await H.api("POST", `/api/artifacts/${sheet.id}/sheet/save`, { rows, base: s0.version, session: "pins" });
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${sheet.id}`);
    await page.locator("[data-sx=edit]").waitFor({ timeout: 20000 }); await page.locator("[data-sx=edit]").click(); await H.sleep(400);
    const menu = async (re) => { await page.locator('#sx-body td[data-r="1"][data-c="1"]').click(); await page.locator("[data-sx=more]").click(); await page.locator(".k-pop .k-mi", { hasText: re }).first().click(); await H.sleep(500); };
    await menu(/^Freeze top row$/); await menu(/^Freeze first column$/);
    const wrap = page.locator(".sx-wrap").first();
    const at = (x, y) => page.evaluate(([x, y]) => { const r = document.querySelector(".sx-wrap").getBoundingClientRect(), e = document.elementFromPoint(r.left + x, r.top + y), c = e && e.closest("td,th"); return c ? (c.textContent || "").trim().slice(0, 6) : "?"; }, [x, y]);
    for (const [top, left] of [[300, 0], [0, 230], [300, 230]]) {
      await wrap.evaluate((w, [t, l]) => { w.scrollTop = t; w.scrollLeft = l; }, [top, left]); await H.sleep(250);
      const got = [await at(10, 10), await at(10, 47), await at(80, 10), await at(80, 47)];
      if (got[0] !== "Row" && got[0] !== "" ) throw new Error(`corner lost at ${top}/${left}: ${got}`);
      if (got[1] !== "1") throw new Error(`pinned row's number lost at ${top}/${left}: ${got}`);
      if (got[2] !== "A") throw new Error(`letter A lost at ${top}/${left}: ${got}`);
      if (got[3] !== "H0") throw new Error(`A1 lost at ${top}/${left}: ${got}`);
    }
    await wrap.evaluate((w) => { w.scrollTop = 0; w.scrollLeft = 0; });
    const geo = () => page.evaluate(() => { const g = (c) => document.querySelector(`#sx-body td[data-r="6"][data-c="${c}"]`).getBoundingClientRect(); return `${Math.round(g(1).left)}/${Math.round(g(1).width)}/${Math.round(g(2).left)}`; });
    const before = await geo();
    await page.locator('#sx-body td[data-r="6"][data-c="1"]').dblclick(); await H.sleep(250);
    await page.keyboard.type("a long text typed in here"); await H.sleep(200);
    if ((await geo()) !== before) throw new Error("typing must not move any column");
    await page.keyboard.press("Escape"); await H.sleep(250);
    if ((await geo()) !== before) throw new Error("leaving a cell must not move any column");
    await menu(/^Unfreeze top row$/); await menu(/^Unfreeze first column$/);
    await H.api("POST", `/api/artifacts/${sheet.id}/sheet/save`, { rows: s0.rows, base: (await state()).version, session: "pins" });
  });

  t("sheets", "words kept on another screen never replace a newer cell; the cells left alone are saved and the clash is told", async (ctx) => {
    const s0 = await state(), oldB = s0.rows[1][1], oldC = s0.rows[1][2];
    const mine = s0.rows.map((r) => r.slice());
    await H.api("POST", `/api/artifacts/${sheet.id}/sheet/save`, { rows: (() => { const x = s0.rows.map((r) => r.slice()); x[1][1] = "from-laptop"; return x; })(), base: s0.version, session: "laptop" });
    mine[1][1] = "from-phone"; mine[1][2] = "phone-note";
    const page = await ctx.newPage("desktop");
    await page.addInitScript(([id, rows, base, edits]) => { try { if (!localStorage.getItem("mb.t-seeded")) { localStorage.setItem("mb.t-seeded", "1"); localStorage.setItem("mb.sheets.unsaved." + id, JSON.stringify({ id, rows, base, session: "phone", edits })); } } catch {} }, [sheet.id, mine, s0.version, { "1,1": { r: 1, c: 1, was: oldB, new: "from-phone" }, "1,2": { r: 1, c: 2, was: oldC, new: "phone-note" } }]);
    await H.openApp(page, `view=review&a=${sheet.id}`);
    await H.waitFor(async () => (await state()).rows[1][2] === "phone-note", { timeout: 15000, what: "the untouched cell saved" });
    const s = await state();
    if (s.rows[1][1] !== "from-laptop") throw new Error(`the newer cell must stay, got ${s.rows[1][1]}`);
    await page.waitForFunction((id) => !localStorage.getItem("mb.sheets.unsaved." + id), sheet.id, { timeout: 10000 });
    await page.locator("#sx-clash").waitFor({ timeout: 10000 }); // the clashing words are held and asked about, never thrown away
    if (!/B2/.test(await page.locator("#sx-clash").innerText())) throw new Error("the line names the cell");
    await page.locator('[data-sx="dropclash"]').click();
    await page.locator("#sx-clash").waitFor({ state: "detached" });
    if ((await state()).rows[1][1] !== "from-laptop") throw new Error("Discard must leave the newer cell");
  });

  t("sheets", "held words come back with Use my words; Back with an open cell keeps what was typed", async (ctx) => {
    const s0 = await state();
    const page = await ctx.newPage("desktop");
    await page.addInitScript(([id]) => { try { if (!localStorage.getItem("mb.t-seeded2")) { localStorage.setItem("mb.t-seeded2", "1"); localStorage.setItem("mb.sheets.clash." + id, JSON.stringify([{ r: 1, c: 1, was: "x", new: "mine-again" }])); } } catch {} }, [sheet.id]);
    await H.openApp(page, `view=review&a=${sheet.id}`);
    await page.locator("#sx-clash").waitFor({ timeout: 15000 });
    await page.locator('[data-sx="useclash"]').click();
    await H.waitFor(async () => (await state()).rows[1][1] === "mine-again", { timeout: 10000, what: "Use my words saved" });
    await page.locator("[data-sx=edit]").click();
    await page.locator('#sx-body td[data-r="1"][data-c="2"]').click();
    await page.locator("#sx-in").fill("half typed");
    await page.evaluate(() => { location.hash = "#other"; });
    await H.waitFor(async () => (await state()).rows[1][2] === "half typed", { timeout: 10000, what: "words in the open cell survive Back" });
    void s0;
  });

  t("sheets", "a Sheet exports as a real .xlsx file", async () => {
    const res = await fetch(`${H.BASE}/api/artifacts/${sheet.id}/sheet.xlsx`, { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    const b = Buffer.from(await res.arrayBuffer());
    if (!res.ok || b.slice(0, 2).toString() !== "PK") throw new Error(`expected a zip, got ${res.status}`);
    if (!/spreadsheetml/.test(res.headers.get("content-type") || "")) throw new Error("wrong content type");
    require("fs").writeFileSync(require("path").join(require("os").tmpdir(), `sheet-${stamp}.xlsx`), b);
  });

  t("sheets", "only the owner uses the screen routes and only the Sheet's own Bot changes cells", async () => {
    for (const [m, p, body] of [["GET", `/api/artifacts/${sheet.id}/sheet`], ["POST", `/api/artifacts/${sheet.id}/sheet/save`, { rows: [["x"]], base: 1 }], ["POST", `/api/artifacts/${sheet.id}/sheet/keep`, {}], ["POST", `/api/artifacts/${sheet.id}/sheet/putback`, {}], ["POST", `/api/artifacts/${sheet.id}/sheet/change`, { range: "A1", instruction: "x" }], ["GET", `/api/artifacts/${sheet.id}/sheet.xlsx`]]) {
      const r = await H.api(m, p, body, asBot);
      if (r.status !== 403) throw new Error(`${m} ${p} with a Bot's token should be 403, got ${r.status}`);
    }
    const other = (await H.api("GET", "/api/bots")).body.find((b) => b.id !== sheet.botId && b.name !== "Do-it-all") || (await H.api("GET", "/api/bots")).body.find((b) => b.id !== (sheet.botId || sheet.bot_id));
    if (other) {
      const r = H.botctl(other.id, "sheet", "set", "--id", String(sheet.id), "--base", "1", "--set", "A1=hijack");
      if (r.code === 0) throw new Error(`another Bot must not change the Sheet: ${r.out}`);
    }
    const bad = H.botctl((await doitall()).id, "sheet", "set", "--id", String(sheet.id), "--base", "1", "--set", "ZZZZ9=x");
    const nobase = H.botctl((await doitall()).id, "sheet", "set", "--id", String(sheet.id), "--set", "A1=x");
    if (nobase.code === 0) throw new Error("a change without --base should be refused");
    if (bad.code === 0) throw new Error("a cell outside the sheet should be refused");
    const show = H.botctl((await doitall()).id, "sheet", "show", "--id", String(sheet.id), "--range", "A1:B2");
    if (!/A1: Name/.test(show.out)) throw new Error(`sheet show should list cells, got ${show.out}`);
  });
};
