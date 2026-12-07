// Memory cards and recall (persistent memory, slice 1): saving, secrets, recall into the message, forget, export, the Memory page.
module.exports = (t, H) => {
  const stamp = Date.now().toString(36); // letters and digits, so it never looks like a card number

  t("recall", "a remembered fact becomes a memory and is handed to the Bot with a fitting message", async () => {
    const bot = await H.botByName("Do-it-all");
    const word = `zebrabudget${stamp}`;
    const r = H.botctl(bot.id, "remember", `The ${word} for the pony project is 40 dollars.`);
    if (r.code !== 0) throw new Error(`remember failed: ${r.out}`);
    const list = await H.waitFor(async () => {
      const m = (await H.api("GET", `/api/memories?q=${word}`)).body?.memories || [];
      return m.length ? m : null;
    }, { what: "the memory card" });
    if (list[0].origin !== "profile") throw new Error(`origin should be the profile line, got ${list[0].origin}`);
    // The line is already in the Bot's prompt through its profile file, so recall must NOT repeat it.
    const sent = await H.sendViaApi(bot.id, `What is the ${word} for the pony project?`);
    const reply = await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.role === "bot" && m.id > sent.id && /Echo/.test(m.text)), { what: "the Bot's echo" });
    if (/Notes from your memory/.test(reply.text)) throw new Error("a line already in the profile prompt was recalled again");
    // botctl recall finds it by words
    const rc = H.botctl(bot.id, "recall", word);
    if (!rc.out.includes("pony project")) throw new Error(`recall did not find it: ${rc.out}`);
  });

  t("recall", "a user note card (not from a file) is recalled with the notes header", async () => {
    const bot = await H.botByName("Do-it-all");
    const word = `quokkaplan${stamp}`;
    const add = await H.api("POST", "/api/memories", { scope: bot.id, text: `The ${word} launches in the spring with a small crew.`, kind: "decision" });
    if (!add.ok) throw new Error(`add failed: ${add.status} ${JSON.stringify(add.body)}`);
    const sent = await H.sendViaApi(bot.id, `When does the ${word} launch, with which crew?`);
    const reply = await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.role === "bot" && m.id > sent.id && /Echo/.test(m.text)), { what: "the Bot's echo" });
    if (!/Notes from your memory/.test(reply.text)) throw new Error(`no notes were handed to the Bot: ${reply.text}`);
    // small talk gets nothing
    const sent2 = await H.sendViaApi(bot.id, "ok thanks");
    const reply2 = await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.role === "bot" && m.id > sent2.id && /Echo/.test(m.text)), { what: "the second echo" });
    if (/Notes from your memory/.test(reply2.text)) throw new Error("small talk recalled notes");
    // another Bot does not see this Bot's private card
    const other = (await H.api("GET", "/api/bots")).body.find((b) => b.id !== bot.id && !b.hidden);
    const sent3 = await H.sendViaApi(other.id, `When does the ${word} launch, with which crew?`);
    const reply3 = await H.waitFor(async () => (await H.messages(other.id)).find((m) => m.role === "bot" && m.id > sent3.id && /Echo/.test(m.text)), { what: "the other Bot's echo" });
    if (/Notes from your memory/.test(reply3.text)) throw new Error("another Bot got a private card");
  });

  t("recall", "passwords, keys and card numbers are refused everywhere", async () => {
    const bot = await H.botByName("Do-it-all");
    for (const text of ["my password is hunter22 for the bank", "key sk-ant-api03-abcdefghijklmnopqrstuvwx", "card 4111 1111 1111 1111"]) {
      const r = H.botctl(bot.id, "remember", text);
      if (r.code === 0) throw new Error(`remember accepted a secret: ${text}`);
      const j = H.botctl(bot.id, "journal", text);
      if (j.code === 0) throw new Error(`journal accepted a secret: ${text}`);
      const a = await H.api("POST", "/api/memories", { scope: "shared", text });
      if (a.ok) throw new Error(`memory add accepted a secret: ${text}`);
    }
  });

  t("recall", "forgetting removes the card, the file line and the search hit", async () => {
    const bot = await H.botByName("Do-it-all");
    const word = `walrusfact${stamp}`;
    H.botctl(bot.id, "remember", `The ${word} is blue and loud.`);
    const m = await H.waitFor(async () => ((await H.api("GET", `/api/memories?q=${word}`)).body?.memories || [])[0], { what: "the card" });
    const del = await H.api("DELETE", `/api/memories/${m.id}`);
    if (!del.ok) throw new Error(`forget failed: ${del.status}`);
    if (((await H.api("GET", `/api/memories?q=${word}`)).body?.memories || []).length) throw new Error("the card is still listed");
    const rc = H.botctl(bot.id, "recall", word);
    if (rc.out.includes("blue and loud")) throw new Error(`still found after forget: ${rc.out}`);
    const scope = (await H.api("GET", `/api/memory/scope/${bot.id}`)).body;
    if (JSON.stringify(scope).includes(word)) throw new Error("the line is still in the memory file");
  });

  t("recall", "a forgotten fact stays forgotten even when the same words sit in the journal, and a Bot cannot save it again", async () => {
    const bot = await H.botByName("Do-it-all");
    const word = `narwhalnote${stamp}`;
    const text = `The ${word} is due on Friday.`;
    H.botctl(bot.id, "remember", text);
    H.botctl(bot.id, "journal", text);
    const m = await H.waitFor(async () => ((await H.api("GET", `/api/memories?q=${word}&scope=${bot.id}`)).body?.memories || [])[0], { what: "the card" });
    await H.api("DELETE", `/api/memories/${m.id}`);
    await H.sleep(300);
    const scope = JSON.stringify((await H.api("GET", `/api/memory/scope/${bot.id}`)).body);
    if (scope.includes(word)) throw new Error("the words are still in a memory file");
    H.botctl(bot.id, "remember", text);
    if (((await H.api("GET", `/api/memories?q=${word}`)).body?.memories || []).length) throw new Error("a Bot saved a forgotten fact again");
  });

  t("recall", "export gives JSON and Markdown", async () => {
    const j = await H.api("GET", "/api/memories/export?format=json");
    if (!j.ok || j.body.format !== "vectobots-memory" || !Array.isArray(j.body.memories)) throw new Error("bad JSON export");
    const md = await H.api("GET", "/api/memories/export?format=md");
    if (!md.ok || !/^# Memories/.test(String(md.body))) throw new Error("bad Markdown export");
  });

  for (const size of ["phone", "laptop"]) {
    t("recall", `${size}: the Memory page's search note fits at every text size`, { slow: true }, async (ctx) => {
      const bot = await H.botByName("Do-it-all");
      H.botctl(bot.id, "remember", `A line so the Memory page has something ${stamp}.`);
      for (const ts of ["mockup", "large", "larger"]) {
        const page = await ctx.newPage(size);
        await page.context().addInitScript((v) => { try { localStorage.setItem("mb-text-size", v); localStorage.setItem("mb-motion", "calm"); } catch {} }, ts);
        await H.openApp(page, "view=memory");
        const tail = page.locator(".mem-tail:not([data-dream-row])").first(); // overnight thinking is the open row at the top; this is "How Bots use memory"
        await tail.waitFor({ state: "attached", timeout: 15000 });
        if (await page.locator(".mem-tail[open]:not([data-dream-row])").count()) throw new Error("the search note should be closed at first");
        await tail.locator("summary").click();
        await tail.locator(".mem-tail-acts").waitFor({ state: "visible" });
        const r = await page.evaluate(() => {
          const d = document.documentElement;
          const bad = [...document.querySelectorAll(".mem-tail, .mem-tail *")].filter((e) => e.getBoundingClientRect().right > innerWidth + 0.5).length;
          const btns = [...document.querySelectorAll(".mem-tail-acts .mb-btn")].map((b) => b.getBoundingClientRect().height);
          return { overflowX: d.scrollWidth > d.clientWidth + 1, bad, minBtn: Math.min(...btns) };
        });
        if (r.overflowX || r.bad) throw new Error(`${size}/${ts}: the note runs off the screen (${JSON.stringify(r)})`);
        if (r.minBtn < 40) throw new Error(`${size}/${ts}: a download button is too small (${r.minBtn}px)`);
        await H.shot(page, `recall-memory-note-${ts}`);
      }
    });
  }
  // ---- the Bot-owned vault ------------------------------------------------------------------
  t("notes", "a Bot writes notes, can read them back, and finds them by words", async () => {
    const bot = await H.botByName("Do-it-all");
    const word = `platypusplan${stamp}`;
    let r = H.botctl(bot.id, "note", "append", "journal", `Decided the ${word} launches in March after the call with Ana about the budget.`);
    if (r.code !== 0) throw new Error(`append failed: ${r.out}`);
    r = H.botctl(bot.id, "note", "append", "Bots/Do-it-all/Topics/Launch", `# Launch\n\n## Dates\nThe ${word} launch date is in March and the budget is twelve thousand dollars.`);
    if (r.code !== 0) throw new Error(`append to a topic failed: ${r.out}`);
    const tree = (await H.api("GET", "/api/vault/tree")).body.notes.map((n) => n.path);
    if (!tree.some((p) => /^Bots\/Do-it-all\/Journal\/\d{4}\/\d{4}-\d{2}-\d{2}\.md$/.test(p))) throw new Error(`no journal note in ${tree}`);
    const read = H.botctl(bot.id, "note", "read", "Bots/Do-it-all/Topics/Launch");
    if (!read.out.includes(word) || !read.out.startsWith("---")) throw new Error(`read did not return the note with its frontmatter: ${read.out.slice(0, 120)}`);
    const found = await H.waitFor(() => { const o = H.botctl(bot.id, "note", "search", `${word} launch budget`).out; return o.includes("Topics/Launch") ? o : null; }, { what: "the note to be found" });
    if (!found.includes(word)) throw new Error(found);
    // a second append goes to the same note and the note keeps one frontmatter
    H.botctl(bot.id, "note", "append", "Bots/Do-it-all/Topics/Launch", "A second paragraph that is long enough to be its own memory chunk, honestly.");
    const again = H.botctl(bot.id, "note", "read", "Bots/Do-it-all/Topics/Launch").out;
    if ((again.match(/^---$/gm) || []).length !== 2) throw new Error("the frontmatter was duplicated");
  });

  t("notes", "adding to a note keeps the memories it already had (same ids, no rebuild)", async () => {
    const bot = await H.botByName("Do-it-all");
    const word = `capybaraidea${stamp}`;
    H.botctl(bot.id, "note", "append", "Bots/Do-it-all/Topics/Stable", `# Stable\n\n## First\nThe ${word} first section says plenty about the first thing we decided together.`);
    const get = async () => ((await H.api("GET", `/api/memories?q=${word}&scope=${bot.id}`)).body.memories || []);
    const before = await H.waitFor(async () => { const m = await get(); return m.length ? m : null; }, { what: "the note's memory" });
    H.botctl(bot.id, "note", "append", "Bots/Do-it-all/Topics/Stable", `## Second\nThe ${word} second section is new and also long enough to become a memory of its own.`);
    const after = await get();
    if (after.length !== 2) throw new Error(`expected 2 memories, got ${after.length}`);
    if (!after.some((m) => m.id === before[0].id)) throw new Error("the first memory was rebuilt (new id)");
  });

  t("notes", "paths outside a Bot's folders, secrets and other Bots' notes are refused", async () => {
    const bot = await H.botByName("Do-it-all");
    const other = (await H.api("GET", "/api/bots")).body.find((b) => b.id !== bot.id && !b.hidden);
    for (const p of ["../x", "Bots/Anchor/Notes/x", "/etc/x.md", "Shared/.hidden.md", "Shared/x.txt", "Daily/x"]) {
      if (H.botctl(bot.id, "note", "append", p, "hello there my friend").code === 0) throw new Error(`write to ${p} was allowed`);
    }
    if (H.botctl(bot.id, "note", "append", "Shared/Topics/Keys", "my password is hunter22 for the bank").code === 0) throw new Error("a secret was written");
    H.botctl(other.id, "note", "append", `Bots/${other.name}/Notes/Private`, `A private note from ${other.name} that is long enough to be indexed here.`);
    if (H.botctl(bot.id, "note", "read", `Bots/${other.name}/Notes/Private`).code === 0) throw new Error("read another Bot's note");
  });

  t("notes", "text marked outside is kept but never becomes a memory", async () => {
    const bot = await H.botByName("Do-it-all");
    const word = `axolotlpage${stamp}`;
    const r = H.botctl(bot.id, "note", "append", "Bots/Do-it-all/Notes/Web page", `The ${word} page says the conference is on Tuesday in the big hall downtown.`, "--outside");
    if (r.code !== 0) throw new Error(r.out);
    await H.sleep(300);
    const mem = (await H.api("GET", `/api/memories?q=${word}`)).body.memories || [];
    if (mem.length) throw new Error("outside text became a memory");
    const read = H.botctl(bot.id, "note", "read", "Bots/Do-it-all/Notes/Web page");
    if (!read.out.includes("outside: true") || !read.out.includes(word)) throw new Error("the note should keep the text and the outside mark");
  });

  t("notes", "the vault downloads as a valid zip", async () => {
    const res = await fetch(H.BASE + "/api/vault/download", { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    if (!res.ok) throw new Error(`download ${res.status}`);
    const buf = Buffer.from(await res.arrayBuffer());
    const f = require("path").join(require("os").tmpdir(), `vault-${stamp}.zip`);
    require("fs").writeFileSync(f, buf);
    const r = require("child_process").spawnSync("python3", ["-c", "import sys,zipfile;z=zipfile.ZipFile(sys.argv[1]);assert z.testzip() is None;print(len(z.namelist()))", f], { encoding: "utf8" });
    if (r.status !== 0) throw new Error(`bad zip: ${r.stderr}`);
    if (Number(r.stdout) < 1) throw new Error("the zip is empty");
  });

  t("notes", "a note marked stale is kept but never becomes a memory (old imports stay out of recall)", async () => {
    const bot = await H.botByName("Do-it-all");
    const word = `heronproject${stamp}`;
    const r = H.botctl(bot.id, "note", "append", `Bots/${bot.name}/Notes/Old plan ${stamp}`, `The ${word} launch is planned for March and the budget is twelve thousand dollars, said the old plan.`, "--stale");
    if (r.status && r.status !== 0) throw new Error(`append failed: ${r.out}`);
    const mems = (await H.api("GET", "/api/memories")).body;
    if (JSON.stringify(mems).includes(word)) throw new Error("a stale note became a memory");
    const read = H.botctl(bot.id, "note", "read", `Bots/${bot.name}/Notes/Old plan ${stamp}`);
    if (!read.out.includes(word)) throw new Error("a stale note should still be readable");
  });

  t("notes", "overnight thinking is off by default, can be turned on, and shows on the Memory page with 44px targets", async (ctx) => {
    let d = (await H.api("GET", "/api/dream")).body;
    if (d.on) throw new Error("dreaming must be off until the owner turns it on");
    if (!(d.cap > 0 && d.cap <= 0.25)) throw new Error(`unexpected default cap ${d.cap}`);
    d = (await H.api("PUT", "/api/dream", { on: true, cap: 0.1 })).body;
    if (!d.on || d.cap !== 0.1) throw new Error("the switch did not stick");
    await H.api("PUT", "/api/dream", { on: false });
    const page = await ctx.newPage("phone");
    await H.openApp(page, "view=memory");
    await page.locator("summary", { hasText: "Overnight thinking" }).waitFor({ timeout: 15000 });
    await page.locator("summary", { hasText: "Overnight thinking" }).click();
    const small = await page.evaluate(() => [...document.querySelectorAll("[data-dream]")].filter((e) => e.getBoundingClientRect().height < 40).length);
    if (small) throw new Error("a dreaming button is too small");
    await H.shot(page, "dream-row-phone");
  });

  t("notes", "Keep this on a dream's idea makes a shared memory; ideas not kept are not memories", async (ctx) => {
    const fs = require("fs"), path = require("path"), os = require("os");
    const dirs = fs.readdirSync(os.tmpdir()).filter((d) => d.startsWith("megabots-dev.")).map((d) => path.join(os.tmpdir(), d, "data")).filter((d) => fs.existsSync(d)).sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs);
    if (!dirs.length) return; // not a local dev server: nothing to write into
    const idea = `Decide the founding price before the launch date is announced ${stamp}.`, other = `Ask Lena about the budget call ${stamp}.`;
    const f = path.join(dirs[0], "vault", "Daily", `2099-01-01 What I thought about overnight.md`);
    fs.mkdirSync(path.dirname(f), { recursive: true });
    fs.writeFileSync(f, `---\nid: dreamtest\nbot: Dreaming\nscope: shared\nkind: digest\nstatus: thinking\nupdated: 2099-01-01T03:00:00+00:00\n---\n# What I thought about overnight\n\nIdeas to weigh, not facts.\n\n## Suggested next moves\n1. ${idea}\n2. ${other}\n`);
    const page = await ctx.newPage("phone");
    await H.openApp(page, "view=notes");
    // With more than three folders they start closed: wait for the list, then open them (the page keeps them open when it draws again).
    await page.locator("details.brain-group").first().waitFor({ state: "attached", timeout: 15000 });
    await page.evaluate(() => document.querySelectorAll("details.brain-group").forEach((d) => { d.open = true; }));
    await page.locator(".brain-row", { hasText: "2099-01-01" }).first().click();
    await page.locator(".brain-keep").first().waitFor({ timeout: 10000 });
    if (await page.locator(".brain-keep").count() !== 2) throw new Error("each idea needs its own Keep button, the intro line none");
    { const rule = await H.buttonRule(page, ".brain-keep", { small: true }); if (rule.missing || Math.abs(rule.h - rule.std) > 1.5 || (rule.phone && (!rule.hitBelow || !rule.hitAbove))) throw new Error(`a Keep button breaks the button rule (${JSON.stringify(rule)})`); }
    await H.shot(page, "dream-note-keep-phone");
    await page.locator(".brain-keep").first().click();
    await page.locator(".brain-keep[disabled]").waitFor({ timeout: 10000 });
    const mems = JSON.stringify((await H.api("GET", "/api/memories")).body);
    if (!mems.includes(idea)) throw new Error("the kept idea is not a memory");
    if (mems.includes(other)) throw new Error("an idea that was not kept became a memory");
    fs.unlinkSync(f);
  });

  // Needs the meaning-search add-on (MEMORY_PYTHON, MEMORY_WORKER and MEMORY_MODEL point at it). Skipped when it is not installed.
  t("recall", "with the meaning-search add-on, a fact saved in Spanish is found by an English question with no shared word", async () => {
    if (!process.env.MEMORY_PYTHON) return;
    const bot = await H.botByName("Do-it-all");
    const fact = `A Ana le gustan las respuestas cortas y directas ${stamp}`;
    const add = await H.api("POST", "/api/memories", { scope: bot.id, text: fact, kind: "preference" });
    if (add.status >= 300) throw new Error(`add failed: ${JSON.stringify(add.body)}`);
    await H.waitFor(async () => { const st = (await H.api("GET", "/api/memories/state")).body; return st.meaning && st.embedded > 0 ? st : null; }, { what: "the meaning search to start and embed", timeout: 90000 });
    const out = await H.waitFor(() => { const o = H.botctl(bot.id, "recall", "what answer length does he like").out; return o.includes(stamp) ? o : null; }, { what: "the Spanish fact to be found from English", timeout: 30000 });
    if (/length/.test(fact)) throw new Error("test is wrong: the fact must share no word with the question");
    if (out.includes("lunch")) throw new Error("unexpected");
    const none = H.botctl(bot.id, "recall", "what should we have for lunch tomorrow").out;
    if (none.includes(stamp)) throw new Error("small talk recalled the memory");
  });

  t("notes", "Memory has its own entry: in the laptop menu and on the phone's More page, and the Notes page is one tap from it", async (ctx) => {
    let page = await ctx.newPage("laptop");
    await H.openApp(page, "");
    await page.locator("#nav-more").click(); // Memory sits behind the More row on a laptop
    await page.locator('[role="menuitem"]', { hasText: "Memory" }).click();
    await page.locator(".mem-notes-link [data-open-notes]").waitFor({ timeout: 10000 });
    await H.shot(page, "memory-entry-laptop");
    await page.locator(".mem-notes-link [data-open-notes]").click();
    await page.locator(".brain").waitFor({ timeout: 10000 });
    // The menu in its three states: open, thin (icons) and hidden. Memory stays one tap away in each.
    for (const [state, name] of [["open", "memory-menu-open"], ["thin", "memory-menu-thin"], ["hidden", "memory-menu-hidden"]]) {
      const p2 = await ctx.newPage("laptop");
      await p2.addInitScript((v) => { try { localStorage.setItem("vb-menu", v); } catch {} }, state);
      await H.openApp(p2, "view=memory");
      await p2.locator(".mem-notes-link [data-open-notes]").waitFor({ timeout: 10000 });
      await H.shot(p2, name);
    }
    const open = await ctx.newPage("laptop");
    await open.addInitScript(() => { try { localStorage.setItem("vb-menu", "open"); } catch {} });
    await H.openApp(open, "");
    const item = open.locator("#nav-more");
    await item.waitFor({ timeout: 10000 });
    await H.shot(open, "memory-menu-item-laptop");
    page = await ctx.newPage("phone412");
    await H.openApp(page, "view=more");
    await H.shot(page, "more-page-phone");
    await page.locator('.more-row[data-more="memory"]').click();
    await page.locator(".mem-notes-link [data-open-notes]").waitFor({ timeout: 10000 });
    if ((await page.locator('#tabbar [data-tab="more"]').getAttribute("aria-current")) !== "page") throw new Error("the More tab is not lit while Memory is open from More");
    const h = await page.locator(".mem-notes-link .mb-btn").evaluate((e) => e.getBoundingClientRect().height);
    if (h < 40) throw new Error("the Notes button is too small");
    await H.shot(page, "memory-from-more-phone");
    await page.locator(".mem-notes-link [data-open-notes]").click();
    await page.locator(".brain").waitFor({ timeout: 10000 });
    await H.shot(page, "notes-from-memory-phone");
    await page.locator("[data-mobile-back]:visible").first().click();
    await page.locator(".mem-notes-link [data-open-notes]").waitFor({ timeout: 10000 });
    // A note opened some other way (from Today) must not go Back to Memory.
    await page.locator(".mem-notes-link [data-open-notes]").click();
    await page.locator(".brain").waitFor({ timeout: 10000 });
    await page.evaluate(() => MB.notes.open("Home.md"));
    if (await page.evaluate(() => MB.notes.backTo)) throw new Error("a note opened from Today would go Back to Memory");
  });

  t("notes", "a [[link]] in a note opens the note it names; a link to a note not written yet is plain text", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    H.botctl(bot.id, "note", "append", "journal", `Linked ${stamp}: see [[Topics/Target ${stamp}]] and [[Nothing here ${stamp}]].`);
    H.botctl(bot.id, "note", "append", `Bots/${bot.name}/Topics/Target ${stamp}`, `Target note ${stamp} body.`);
    const page = await ctx.newPage("laptop");
    await H.openApp(page, "view=notes");
    await page.locator("details.brain-group").first().waitFor({ state: "attached", timeout: 15000 });
    await page.evaluate(() => document.querySelectorAll("details.brain-group").forEach((d) => { d.open = true; }));
    // The journal is named by the server's day (the dev server runs on Mexico City time), not by the UTC day: after 6 PM there the two differ.
    const today = new Intl.DateTimeFormat("en-CA", { timeZone: process.env.TZ || "America/Mexico_City" }).format(new Date());
    await page.locator(".brain-row", { hasText: today }).first().click();
    await page.locator(".brain-text").waitFor({ timeout: 10000 });
    if (await page.locator(".brain-missing").count() < 1) throw new Error("a link to a missing note should be plain text");
    if (await page.locator(".brain-link").count() < 1) throw new Error("the link to the existing note is not a link");
    await page.locator(".brain-link").first().click();
    await page.locator(".brain-text", { hasText: `Target note ${stamp}` }).waitFor({ timeout: 10000 });
  });

  for (const size of ["phone", "laptop"]) {
    t("notes", `${size}: the Notes page fits at every text size`, { slow: true }, async (ctx) => {
      const bot = await H.botByName("Do-it-all");
      H.botctl(bot.id, "note", "append", "journal", `A journal paragraph long enough to show on the vault page ${stamp}, with a longlongword${"x".repeat(60)} inside it.`);
      for (const ts of ["mockup", "large", "larger"]) {
        const page = await ctx.newPage(size);
        await page.context().addInitScript((v) => { try { localStorage.setItem("mb-text-size", v); localStorage.setItem("mb-motion", "calm"); } catch {} }, ts);
        await H.openApp(page, "view=notes");
        await page.locator("details.brain-group").first().waitFor({ state: "attached", timeout: 15000 });
        await page.evaluate(() => document.querySelectorAll("details.brain-group").forEach((d) => { d.open = true; }));
        await page.locator(".brain-row").first().waitFor({ timeout: 15000 });
        const fits = () => page.evaluate(() => { const d = document.documentElement; return { x: d.scrollWidth > d.clientWidth + 1, small: [...document.querySelectorAll(".brain-row, .brain-group summary")].filter((e) => e.getBoundingClientRect().height < 40 && e.getBoundingClientRect().height > 0).length }; });
        let r = await fits();
        if (r.x || r.small) throw new Error(`${size}/${ts}: the list overflows or has small targets ${JSON.stringify(r)}`);
        { const rule = await H.buttonRule(page, ".brain-acts .mb-btn.sm, .brain-back", { small: true }); if (!rule.missing && (Math.abs(rule.h - rule.std) > 1.5 || (rule.phone && (!rule.hitBelow || !rule.hitAbove)))) throw new Error(`${size}/${ts}: a notes button breaks the button rule (${JSON.stringify(rule)})`); }
        await H.shot(page, `notes-list-${ts}`);
        await page.locator(".brain-row").first().click();
        await page.locator(".brain-text").waitFor({ timeout: 10000 });
        r = await fits();
        if (r.x || r.small) throw new Error(`${size}/${ts}: the note overflows or has small targets ${JSON.stringify(r)}`);
        await H.shot(page, `notes-note-${ts}`);
      }
    });
  }
};
