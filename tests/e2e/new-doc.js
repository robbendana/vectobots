// New doc: made from the + menu and from the Library with no Bot work, opens in Edit, typing saves a version; the Download menu has five rows.
// The Doc bar keeps its icons few: the Markdown switch, Download and the heading levels live in menus.
const dxMode = async (page, want) => { await page.locator("#dx-tools [data-dx=more]").click(); const it = page.locator(".k-pop .k-mi", { hasText: /Show (as plain text|formatted)/ }).first(); const t = await it.innerText(); if (want === "md" && !/plain text/.test(t)) { await page.keyboard.press("Escape"); return; } await it.click(); };
const dxHeading = async (page, level) => { await page.locator("[data-dx=fmt][data-f=heading]").click(); await page.locator(".k-pop .k-mi", { hasText: level }).first().click(); };
module.exports = (t, H) => {
  const docs = async () => ((await H.api("GET", "/api/artifacts")).body || []).filter((a) => a.title === "Untitled" && a.kind === "file");
  const spanish = async (ctx, size) => {
    const page = await ctx.newPage(size, { locale: "es-MX" });
    await page.addInitScript(() => {
      try { localStorage.setItem("mb-lang", "es"); } catch { /* keep going */ }
      const set = () => { const h = document.documentElement; if (h && h.lang !== "es") h.lang = "es"; };
      set();
      new MutationObserver(set).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ["lang"] });
    });
    return page;
  };
  const typeAndSave = async (page, words) => {
    await page.locator("#dx-ta").waitFor({ timeout: 15000 });
    await dxMode(page, "md");
    const ta = page.locator("textarea#dx-ta");
    await ta.waitFor();
    await ta.fill(`# Untitled\n\n${words}\n`);
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved" || /Guardado/.test(document.getElementById("dx-st")?.textContent || ""), null, { timeout: 10000 });
  };

  t("new-doc", "New doc from the + menu makes an empty Markdown Doc and opens it in Edit; typing saves a version", async (ctx) => {
    const before = (await docs()).length;
    const page = await ctx.newPage("laptop");
    await H.openApp(page, "view=library");
    await page.locator("#new-btn").click();
    await page.locator('[data-new="doc"]').waitFor();
    if (!(await page.locator('[data-new="askdoc"]').count())) throw new Error("the + menu has no 'Ask a Bot to write a doc'");
    await page.locator('[data-new="doc"]').click();
    await page.locator("#dx-ta").waitFor({ timeout: 15000 });
    const now = await docs();
    if (now.length !== before + 1) throw new Error(`one new Doc expected, got ${now.length - before}`);
    const id = Math.max(...now.map((a) => a.id));
    await typeAndSave(page, "Typed by Rob.");
    const s = (await H.api("GET", `/api/artifacts/${id}/doc`)).body;
    if (s.version !== 2 || !s.text.includes("Typed by Rob.")) throw new Error(`typing should make version 2: ${JSON.stringify(s).slice(0, 200)}`);
  });

  t("new-doc", "Ask a Bot to write a doc fills the main Bot's box and does not send", async (ctx) => {
    const page = await ctx.newPage("laptop");
    await H.openApp(page, "view=library");
    await page.locator("#new-btn").click();
    await page.locator('[data-new="askdoc"]').click();
    await page.waitForFunction(() => document.getElementById("input")?.value.startsWith("Write me a document about "), null, { timeout: 10000 });
  });

  t("new-doc", "the Library has a New doc button that makes one and opens it in Edit (laptop and phone)", async (ctx) => {
    for (const size of ["laptop", "phone"]) {
      const before = (await docs()).length;
      const page = await ctx.newPage(size);
      await H.openApp(page, "view=library");
      await page.locator("#mbf-q").waitFor({ state: "visible", timeout: 15000 });
      if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error(`[${size}] the Library runs off the side`);
      await page.locator("[data-new-doc]").click(); // with Slides, Sheet and the rest in the build it opens a menu of what to start
      if (await page.locator('[data-make="doc"]').count() || (await page.locator("[data-new-doc]").innerText()).trim() === "New") await page.locator('[data-make="doc"]').click();
      await page.locator("#dx-ta").waitFor({ timeout: 15000 });
      if ((await docs()).length !== before + 1) throw new Error(`[${size}] the button should make one Doc`);
    }
  });

  t("new-doc", "Spanish: the + menu and the Library button say it in Spanish", async (ctx) => {
    const page = await spanish(ctx, "laptop");
    await H.openApp(page, "view=library");
    await page.locator("#new-btn").click();
    await page.locator('[data-new="doc"]', { hasText: "Nuevo documento" }).waitFor();
    await page.locator('[data-new="askdoc"]', { hasText: "Pedir a un Bot" }).waitFor();
    await page.keyboard.press("Escape");
    await page.locator("[data-new-doc]", { hasText: /^Nuev[oa]( documento)?$/ }).waitFor();
  });

  t("new-doc", "Download on a Doc: five rows in order, in reading and Edit view; a click asks for that format; missing tools give one plain sentence", async (ctx) => {
    const page = await ctx.newPage("laptop");
    const made = (await H.api("POST", "/api/artifacts/new-doc", { title: "Untitled" })).body;
    await H.openApp(page, `view=review&a=${made.id}`);
    await page.locator("#dx-tools [data-dx=dl]").waitFor({ timeout: 15000 });
    const asked = [];
    await page.route("**/export?format=*", (r) => { asked.push(new URL(r.request().url()).searchParams.get("format")); r.fulfill({ status: 200, headers: { "content-disposition": 'attachment; filename="x.bin"' }, body: "x" }); });
    const rows = async () => (await page.locator(".k-pop [role=menuitem]").allInnerTexts()).map((x) => x.trim()).filter(Boolean);
    const want = ["Word (.docx)", "PDF", "EPUB", "Plain text (.txt)", "Markdown (.md)"];
    const check = async (tag) => {
      if (tag === "edit") { await page.locator("#dx-tools [data-dx=more]").click(); await page.locator(".k-pop .k-mi", { hasText: /^Download/ }).first().click(); } // the edit bar keeps Download in its More menu
      else await page.locator("#dx-tools [data-dx=dl]").dispatchEvent("click");
      await page.locator(".k-pop").waitFor();
      const got = (await rows()).slice(0, 5);
      if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`[${tag}] Download rows: ${JSON.stringify(got)}`);
    };
    await check("reading");
    await page.locator(".k-pop", { hasText: "PDF" }).getByText("PDF", { exact: true }).click();
    await H.waitFor(async () => asked.includes("pdf"), { timeout: 10000, what: "a pdf request" });
    // Edit view: typed words are saved first, so the file is the latest version.
    await page.locator("[data-dx=edit]").click();
    await page.locator("#dx-ta").waitFor();
    await dxMode(page, "md");
    await page.locator("textarea#dx-ta").fill("# Untitled\n\nSaved before download.\n");
    await check("edit");
    await page.locator(".k-pop").getByText("Word (.docx)", { exact: true }).click();
    await H.waitFor(async () => asked.includes("docx"), { timeout: 10000, what: "a docx request" });
    const s = (await H.api("GET", `/api/artifacts/${made.id}/doc`)).body;
    if (!s.text.includes("Saved before download.")) throw new Error("the typed words were not saved before the download");
    await page.locator("[data-dx=done]").dispatchEvent("click");
    await page.locator("#dx-tools [data-dx=edit]").waitFor({ timeout: 15000 });
    // A server without the tools: one plain sentence, no command or path.
    await page.route("**/exports", (r) => r.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ options: [{ id: "original", label: "x", ext: "md" }, { id: "txt", label: "x", ext: "txt" }], missing: [{ id: "docx" }, { id: "pdf" }, { id: "epub" }] }) }));
    await page.locator("#dx-tools [data-dx=dl]").dispatchEvent("click");
    await page.locator(".k-pop", { hasText: "more formats need a tool this server does not have yet" }).waitFor();
    const txt = await page.locator(".k-pop").innerText();
    if (/pandoc|soffice|\/usr|apt |install/i.test(txt)) throw new Error(`the sentence shows a command or path: ${txt}`);
  });

  t("new-doc", "a Bot token cannot make a new doc (403); a bad Bot is 404", async () => {
    const bots = (await H.api("GET", "/api/bots")).body;
    const r = await fetch(`${H.BASE}/api/artifacts/new-doc`, { method: "POST", headers: { Authorization: "Bearer dev-bot-token-0123456789", "Content-Type": "application/json" }, body: "{}" });
    if (r.status !== 403) throw new Error(`a Bot making a doc got ${r.status}, wanted 403`);
    const bad = await H.api("POST", "/api/artifacts/new-doc", { botId: "nope" });
    if (bad.status !== 404) throw new Error(`an unknown Bot got ${bad.status}`);
    const ok = await H.api("POST", "/api/artifacts/new-doc", { botId: bots[0].id, title: "Plan" });
    if (ok.status !== 200 || !ok.body.id) throw new Error(`the owner got ${ok.status}`);
  });
};
