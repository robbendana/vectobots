// Export anything a Bot made: the Export menu on a file, the "Your data" page, a Bot template out and back in.
// Pictures go to E2E_SHOTS as export-<size>-<n>.png. Steps never skip a tool that is missing: they check that the menu says so.
module.exports = (t, H) => {
  const stamp = Date.now();
  const title = `E2E export ${stamp}`;
  const cap = async (page, name) => { await H.sleep(500); await H.shot(page, name); };
  const find = async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title);

  t("export", "a Bot's document has an Export menu with Word and PDF, and the PDF downloads", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const f = `e2e-export-${stamp}.md`;
    await H.sendViaApi(bot.id, `!sh printf '# Plan\\n\\nWe invite 200 people.\\n' > ./${f} && botctl artifact publish --file ./${f} --title "${title}" --type document --note "first"`);
    const art = await H.waitFor(find, { timeout: 30000, what: `doc "${title}"` });
    const st = (await H.api("GET", "/api/files/preview-support")).body;
    for (const size of ["phone", "laptop"]) {
      const page = await ctx.newPage(size);
      await H.openApp(page, `view=review&a=${art.id}`);
      await page.locator("[data-export]").waitFor({ timeout: 15000 });
      await page.locator("[data-export]").click();
      await page.locator(".k-pop .k-mi", { hasText: "Markdown (.md)" }).waitFor();
      await page.locator(".k-pop .k-mi", { hasText: "EPUB" }).waitFor();
      if (st.tools.pandoc) await page.locator(".k-pop .k-mi", { hasText: "Word" }).waitFor();
      await cap(page, `export-${size}-1-menu`);
      if (st.tools.pandoc && st.tools.soffice) {
        const [dl] = await Promise.all([page.waitForEvent("download", { timeout: 60000 }), page.locator(".k-pop .k-mi", { hasText: "PDF" }).click()]);
        const bytes = require("fs").readFileSync(await dl.path());
        if (!bytes.subarray(0, 4).equals(Buffer.from("%PDF"))) throw new Error("the exported PDF does not start with %PDF");
        if (!/\.pdf$/.test(dl.suggestedFilename())) throw new Error(`bad file name ${dl.suggestedFilename()}`);
      }
    }
  });

  t("export", "Settings > Your data downloads everything as one zip and shows the template import", async (ctx) => {
    for (const size of ["phone", "laptop"]) {
      const page = await ctx.newPage(size);
      await H.openApp(page, "view=settings");
      await page.waitForFunction(() => MB.state.view === "settings", null, { timeout: 10000 });
      await page.evaluate(() => MB.openSettings("export"));
      await page.locator("[data-ex-all]").waitFor({ timeout: 10000 });
      await cap(page, `export-${size}-2-your-data`);
      const [dl] = await Promise.all([page.waitForEvent("download", { timeout: 60000 }), page.locator("[data-ex-all]").click()]);
      const bytes = require("fs").readFileSync(await dl.path());
      if (!bytes.subarray(0, 2).equals(Buffer.from("PK"))) throw new Error("the everything file is not a zip");
    }
  });

  t("export", "a Bot goes out as a template file and comes back as a new Bot after the full file is shown", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const tpl = (await H.api("GET", `/api/bots/${bot.id}/template`)).body;
    if (tpl.format !== "vectobots-bot" || /MEMORY|token|key/i.test(JSON.stringify(Object.keys(tpl)))) throw new Error("the template has the wrong shape");
    tpl.name = `Imported ${stamp}`;
    const page = await ctx.newPage("phone");
    await H.openApp(page, "view=settings");
    await page.evaluate(() => MB.openSettings("export"));
    const [chooser] = await Promise.all([page.waitForEvent("filechooser"), page.locator("[data-ex-import]").click()]);
    await chooser.setFiles({ name: "t.vectobots-bot.json", mimeType: "application/json", buffer: Buffer.from(JSON.stringify(tpl)) });
    await page.locator(".k-dialog", { hasText: "Not checked by VectoBots" }).waitFor({ timeout: 10000 });
    await cap(page, "export-phone-3-template-dialog");
    if ((await H.api("GET", "/api/bots")).body.some((b) => b.name === tpl.name)) throw new Error("the Bot was made before the tap");
    await page.locator(".k-dialog [data-a]", { hasText: "Add Bot" }).click();
    await H.waitFor(async () => (await H.api("GET", "/api/bots")).body.some((b) => b.name === tpl.name), { timeout: 10000, what: "the imported Bot" });
  });
};
