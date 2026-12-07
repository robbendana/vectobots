// The words check (docs/ui-redesign-spec.md 0.15 part 1): the owner reads "sprint" and "job", never "room", "piece" or "project". This loads every
// screen at both sizes, including the dialogs, the menus, the toasts and the command bar, and fails if any visible text, or any title,
// aria-label, placeholder or alt text, holds the whole word room, rooms, piece or pieces in any letter case.
// Ids, classes, data- attributes, addresses and API paths keep the old words on purpose: this reads only what a person can read.
module.exports = (t, H) => {
  const F = require("./jobs-fixture")(H);
  const RE = "\\b(rooms?|pieces?|projects?)\\b";
  // The product's name (docs/ui-redesign-spec.md 0.18): the server's one constant. On screen it is that exact spelling; the old name
  // never shows, and no other spelling of the new one ("Vectobots", "Vecto Bots", "VECTOBOTS").
  const NAME = "(vecto|mega)\\s*bots";

  // What the page shows right now: visible text, then every title, aria-label, placeholder and alt (hidden ones too), and the tab title.
  const scan = (page, product) => page.evaluate(([re, name, product]) => {
    const rx = new RegExp(re, "i"), out = [];
    const nx = new RegExp(name, "gi");
    const badName = (t) => [...String(t).matchAll(nx)].some((m) => m[0] !== product);
    const seen = window.__sawProduct = window.__sawProduct || { n: 0, sprint: 0 };
    const shown = (el) => !!(el.offsetWidth || el.offsetHeight || el.getClientRects().length);
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walk.nextNode()) {
      const n = walk.currentNode, p = n.parentElement;
      // A chat bubble holds what a person or a Bot wrote (a Bot's command line, the CLI's reply): their words, not the app's.
      if (!p || /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|TITLE)$/.test(p.tagName) || !shown(p)) continue;
      if (p.closest(".ch-last")) continue; // the last thing said in a chat (Chats list on the left): their words, not the app's
      if (n.nodeValue.includes(product)) seen.n++;
      if (/\bSprints?\b/.test(n.nodeValue)) seen.sprint++;
      if (badName(n.nodeValue)) out.push(`name in text "${n.nodeValue.trim().slice(0, 90)}"`);
      // The Google setup guide names Google Cloud's own "project" (Google's word, not ours).
      // The GitHub screen (.gh) is VectoCode's own: there a project is a repo, the word Rob approved in the Code design.
      if (p.closest(".bubble, .ap-steps")) continue;
      // On the GitHub screen (.gh) only the word "project" is allowed; "room" and "piece" still fail there.
      const rxHere = p.closest(".gh") ? /\b(rooms?|pieces?)\b/i : rx;
      if (rxHere.test(n.nodeValue)) out.push(`text "${n.nodeValue.trim().slice(0, 90)}"`);
    }
    for (const el of document.querySelectorAll("[title], [aria-label], [placeholder], [alt]")) {
      const rxA = el.closest(".gh") ? /\b(rooms?|pieces?)\b/i : rx;
      for (const a of ["title", "aria-label", "placeholder", "alt"]) { const v = el.getAttribute(a); if (v && rxA.test(v)) out.push(`${a} "${v.slice(0, 90)}"`); if (v && badName(v)) out.push(`name in ${a} "${v.slice(0, 90)}"`); }
    }
    for (const el of document.querySelectorAll("input, textarea")) {
      if (rx.test(el.value || "") && el.type !== "hidden" && el.id !== "rm-lead") out.push(`value "${el.value.slice(0, 90)}"`);
      if (el.type !== "hidden" && badName(el.value || "")) out.push(`name in value "${el.value.slice(0, 90)}"`);
    }
    // "Make" is never a place: not a menu item, tab, heading or button (docs/ui-redesign-spec.md 0.19).
    for (const el of document.querySelectorAll("#nav-main *, #tabbar *, h1, h2, h3, button, [role=tab]")) {
      // A place is a label that is the word alone ("Make", "Make 3"); a button that says what to do ("Make one by hand") is a verb.
      if (shown(el) && /^\s*Make\s*\d*\s*$/.test(el.textContent || "")) out.push(`"Make" as a place word in <${el.tagName.toLowerCase()}> "${(el.textContent || "").trim().slice(0, 60)}"`);
    }
    if (rx.test(document.title)) out.push(`document title "${document.title}"`);
    if (badName(document.title)) out.push(`name in document title "${document.title}"`);
    if (document.title !== product) out.push(`document title "${document.title}" should be "${product}"`);
    return out;
  }, [RE, NAME, product]);

  t("words", "no screen says room or piece, at both sizes", async ({ newPage }) => {
    const p = await F.newProject("E2E words");
    const found = [];
    const product = (await H.api("GET", "/api/state")).body.product;
    if (product !== "VectoBots") throw new Error(`/api/state should carry product "VectoBots", it says ${JSON.stringify(product)}`);
    // A project whose job was stopped (the note limit stands in for the budget: the budget's lowest value is too high for a check), and a routine
    // to hang a trigger on, so the stopped job's screens and the trigger's curl example are read too.
    const sp = await F.newProject("E2E words stop");
    const doit = p.doit;
    const routineName = `e2e words routine ${Date.now() % 100000}`;
    let routine = null;
    try {
      const job = await F.workingJob(p);
      await F.asBot(sp.anchor, sp.name, `piece add ${F.q("Stopped job")} --owner Do-it-all`);
      await F.asBot(sp.doit, sp.name, "piece set 1 --state working");
      const cap = await H.api("PATCH", `/api/rooms/${sp.id}`, { noteCap: 1 });
      if (!cap.ok) throw new Error(`Lowering the note limit failed: ${cap.status}`);
      await H.waitFor(async () => (await H.api("GET", `/api/jobs?project=${sp.id}`)).body.jobs.some((j) => j.status === "stopped"), { what: "the second project's job to stop" });
      const stoppedJob = (await H.api("GET", `/api/jobs?project=${sp.id}`)).body.jobs.find((j) => j.status === "stopped");
      const added = H.botctl(doit.id, "routine", "add", routineName, "@never", "Say hi.");
      if (added.code !== 0) throw new Error(`routine add failed: ${added.out}`);
      routine = ((await H.api("GET", `/api/bots/${doit.id}/routines`)).body || []).find((r) => r.name === routineName);
      // A second job that stays working (the first one gets a card, which makes it needs-you), so Working now has a row.
      await F.asBot(p.anchor, p.name, `piece add ${F.q("Second job")} --owner Do-it-all`);
      await F.asBot(p.doit, p.name, "piece set 2 --state working", `note --type needs-you --piece 1 --text ${F.q("Book the hall?")} --options ${F.q("Book|Wait")}`);
      await F.asBot(p.anchor, p.name, `note --type decision --text ${F.q("Thursday stays.")}`);
      // A card with three long choices on the second job: the job page shows a Choose button that opens them.
      await F.asBot(p.doit, p.name, `note --type needs-you --piece 2 --text ${F.q("Which day for the hall?")} --options ${F.q("Thursday afternoon at the studio|Friday morning at the terrace|Something else entirely")}`);
      const job2 = (await p.jobs()).find((j) => j.n === 2);
      await H.waitFor(async () => (await H.api("GET", `/api/jobs/${job.id}`)).body.cards.length === 1, { what: "the card to be listed" });

      // Two files handed in for review, so the Library has its "To review" row and a file can be opened as "1 of 2".
      const stamp = Date.now(), made = [];
      for (const n of [1, 2]) {
        const title = `Words file ${stamp} ${n}`;
        await H.sendViaApi(p.doit.id, `!sh printf '# Words ${n}\\n\\nA plain page.\\n' > ./words-${stamp}-${n}.txt && botctl hand-in ./words-${stamp}-${n}.txt --title "${title}" --note "A note"`);
        made.push(await H.waitFor(async () => ((await H.api("GET", "/api/artifacts?kind=file")).body || []).find((a) => a.title === title), { timeout: 30000, what: `file ${title}` }));
      }
      try {
      for (const size of ["laptop", "phone"]) {
        await F.asBot(p.doit, p.name, "piece set 2 --state working"); // the first pass pauses and resumes the project, which stops a working job
        const page = await newPage(size);
        const phone = size === "phone";
        const check = async (label) => { for (const hit of await scan(page, product)) found.push(`[${size}] ${label}: ${hit}`); };
        const go = async (hash, ready) => { await page.evaluate((h) => { location.hash = h; }, hash); if (ready) await page.waitForSelector(ready, { timeout: 30000 }); await H.sleep(350); };
        await H.openApp(page);
        await H.sleep(800);
        if ((await page.evaluate(() => MB.product)) !== product) throw new Error(`[${size}] MB.product should be ${product}`);

        // The left column (on a phone it is the Bots tab) and the New sprint window.
        if (phone) { await page.evaluate((id) => MB.openBot(id), p.anchor.id); await page.waitForSelector("#input", { state: "visible" }); await page.locator("[data-mobile-back]").first().click(); await H.sleep(500); } // the Bots tab
        await check("the Bots and Projects column");
        await page.locator('#rm-side [data-rm="new"]').click();
        await page.waitForSelector(".rm-modal");
        await check("New sprint window");
        await page.locator("#rm-go").click(); // no name: the first message
        await check("New sprint window, no name");
        await page.locator("#rm-name").fill("Words check");
        await page.locator("#rm-go").click(); // no goal: the second message
        await check("New sprint window, no goal");
        await page.keyboard.press("Escape");
        await page.waitForSelector(".rm-modal", { state: "detached" });

        // Every page.
        await go("view=waiting", ".wt-today");
        await H.waitFor(async () => (await page.locator(".wt-working .wt-job").count()) > 0, { what: "Working now" });
        await check("Today");
        await go("view=activity");
        await check("Costs");
        await H.costsAll(page);
        await page.locator("select[data-roomsel]").waitFor({ timeout: 10000 }).catch(() => {});
        await check("Costs filters");
        await go("view=library");
        await page.locator(".mbf-review").waitFor({ timeout: 15000 });
        await check("Library, To review row");
        await page.evaluate((ids) => MB.review.open(ids[0], ids), made.map((a) => a.id));
        await page.waitForSelector("#rv-doc .rv-pre", { timeout: 15000 }); // plain text: a Markdown file is an editable Doc and has no review buttons
        await check("a file under review");
        await page.locator('#rv-tools [data-act="changes"]').click();
        await page.waitForSelector("#rv-asktext");
        await check("a file, Ask for changes box");
        await page.keyboard.press("Escape");
        await page.locator("#rv-tools [data-cmt]").click();
        await check("a file, comment mode");
        await go("view=library", ".mbf-lib");
        await check("Library");
        await page.locator("[data-trash]").first().click().catch(() => {});
        await page.waitForSelector(".mbf-trash-head", { timeout: 5000 }).catch(() => {});
        await check("Library, Trash");
        await page.locator("[data-back-lib]").first().click().catch(() => {});
        await go("view=review");
        await check("Review gallery");
        const art = await page.evaluate(() => MB.review && MB.review.recent(1)[0]);
        if (art) { await page.evaluate((id) => MB.review.open(id), art.id); await page.waitForSelector("#rv-iframe", { timeout: 10000 }).catch(() => {}); await check("Review page"); }
        await go("view=make", ".mk-top");
        await check("Boards");
        const board = ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.status !== "deleted" && a.kind !== "file");
        if (board) {
          await go(`view=review&a=${board.id}`, ".bv-top");
          await page.waitForSelector("#bv-dock", { timeout: 10000 });
          await check("a board under review");
          await page.locator(".bv-crow [data-cmt]").click().catch(() => {});
          await check("a board, comment mode");
          await page.locator("[data-rb-menu]").click();
          await page.waitForSelector(".k-pop");
          await check("a board, the ... menu");
          await page.keyboard.press("Escape");
        }
        await go("view=review", ".rv-item, .mb-empty");
        await check("review list");
        await go("view=routines");
        await check("Routines");
        await go("view=memory");
        await check("Memory");
        for (const id of await page.evaluate(() => MB._tabs.map((x) => x.id))) {
          await page.evaluate((x) => MB.openSettings(x), id);
          await H.sleep(300);
          await check(`Settings, ${id}`);
          await page.keyboard.press("Escape");
        }
        await page.evaluate(() => MB.openApps());
        await H.sleep(300);
        await check("Apps");
        // Each app's sheet (Google, Slack, a key app, Add by address), with its steps open.
        // (The Voice and media keys sit in the same window; their "Add key" buttons open a form inside the row, not a sheet, so only the app tiles are taken.)
        // (GitHub's tile only scrolls to its sign-in block on this page, which the Settings loop above already read: no sheet to open.)
        for (const key of await page.evaluate(() => [...document.querySelectorAll("#apps :is(.ap-tile, .ap-line, .ap-ready)[data-open]")].map((x) => x.dataset.open).filter((k) => k !== "new:github"))) {
          await page.locator(`#apps [data-open="${key}"]`).first().click();
          await page.waitForSelector(".ap-sheet");
          await page.evaluate(() => document.querySelectorAll(".ap-sheet details").forEach((d) => (d.open = true)));
          await check(`Apps, ${key}`);
          await page.keyboard.press("Escape");
          await H.waitFor(async () => (await page.locator(".ap-sheet").count()) === 0, { what: "the app's sheet to close" });
        }
        await page.keyboard.press("Escape");
        await page.evaluate(() => MB.openNewBot());
        await page.waitForSelector("#nb-name", { state: "visible" });
        await check("New Bot window");
        await page.locator("#nb-more > summary").click();
        await check("New Bot window, more options");
        await page.keyboard.press("Escape");

        // Every Bot's chat (the kickoff note is there: "Sprint note").
        for (const id of await page.evaluate(() => MB.bots().map((b) => b.id))) {
          await page.evaluate((x) => MB.openBot(x), id);
          await page.waitForSelector("#input", { state: "visible", timeout: 10000 });
          await H.sleep(300);
          await check(`chat ${id}`);
        }

        // The project: the page, the controls, the confirm, the edit window, the notes, the toasts and the banners.
        await go(`view=room&id=${p.id}`, ".rm-page");
        await H.waitFor(async () => (await page.locator(".rm-job").count()) > 0, { what: "the jobs on the project page" });
        await check("project page");
        await page.locator('[data-rm="sub"][data-sub="how"]').click();
        await check("project page, how projects work");
        await page.locator('.rm-subbar [data-rm="home"]').click();
        await page.locator('[data-rm="menu"]:visible').first().click();
        await page.waitForSelector(".k-pop");
        await check("Sprint controls menu");
        await page.locator(".k-pop .k-mi", { hasText: "Edit sprint" }).click();
        await page.waitForSelector(".rm-modal");
        await check("Edit sprint window");
        await page.keyboard.press("Escape");
        await page.waitForSelector(".rm-modal", { state: "detached" });
        await page.locator('[data-rm="menu"]:visible').first().click();
        await page.locator(".k-pop .k-mi", { hasText: "Close sprint" }).click();
        await page.waitForSelector('[role="alertdialog"]');
        await check("Close this sprint?");
        await page.locator('[data-rm="close-no"]').click();
        await page.locator('[data-rm="menu"]:visible').first().click();
        await page.locator(".k-pop .k-mi", { hasText: "Pause" }).click();
        await page.waitForSelector(".rm-banner.warn");
        await check("paused banner and toast");
        await page.locator('[data-rm="resume"]').click();
        await H.waitFor(async () => (await page.locator(".rm-banner.warn").count()) === 0, { what: "the banner to clear" });
        await check("resumed toast");
        await page.locator(".rm-tell textarea").fill("Keep it short.");
        await page.locator(".rm-tell .send").click();
        await check("told the project (toast)");

        // The stopped job: its row on the project page, its page, and the wall cell that says the project is paused.
        await go(`view=room&id=${sp.id}`, ".rm-page");
        await H.waitFor(async () => (await page.locator(".rm-job").count()) > 0, { what: "the stopped project's job row" });
        await check("project page, a stopped job");
        await go(`job/${stoppedJob.id}`, ".jb-page h1");
        await check("job page, a stopped job");

        // The trigger: Add trigger, then the secret window with the curl example.
        await go("view=routines");
        const add = page.locator(`.tg-box[data-rid="${routine.id}"] [data-tg="add"]`);
        await add.waitFor({ timeout: 15000 });
        await add.click();
        await page.waitForSelector(".tg-modal");
        await check("Add trigger window");
        await page.locator('.tg-modal [data-tg="create"]').click();
        await page.waitForSelector("#tg-curl", { timeout: 15000 });
        await check("trigger window with the curl example");
        const curl = await page.locator("#tg-curl").inputValue();
        if (!/X-Trigger-Key/.test(curl)) found.push(`[${size}] the curl example should name the header X-Trigger-Key: ${curl.slice(0, 80)}`);
        await page.locator('.tg-modal [data-tg="done"]').click();
        await page.waitForSelector(".tg-modal", { state: "detached" });
        for (const x of (await H.api("GET", "/api/triggers")).body.filter((x) => x.routineId === routine.id)) H.botctl(doit.id, "trigger", "rm", x.id); // one trigger per size, so each pass makes its own

        // The job page with its choices open.
        await go(`job/${job2.id}`, ".jb-page .rm-need");
        await page.locator('.jb-page [data-jb="choose"]').click();
        await page.waitForSelector(".jb-page .rm-opts .option");
        await check("job page, choices open");
        await page.locator('.jb-page [data-jb="choose"]').click();

        // The job page, a gone job, a toast from the server's own words, and the command bar.
        await go(`job/${job.id}`, ".jb-page h1");
        await check("job page");
        await go("job/99999999", ".jb-page .mb-empty");
        await H.sleep(400); // the browser logs the 404 a moment after the page shows it
        page.errors = page.errors.filter((e) => !/404/.test(e));
        await check("a job that is gone");
        await page.evaluate(() => MB.toast("This room is closed. The piece is not in the room plan.", { kind: "error" }));
        await check("a server sentence in a toast");
        await go("view=waiting", ".wt-today");
        await page.evaluate(() => MB.openPalette());
        await page.waitForSelector(".pol-pal:not([hidden])");
        await check("command bar");
        await page.keyboard.type("sprint");
        await H.sleep(300);
        await check("command bar, typing sprint");
        await page.keyboard.press("Escape");
        if (!(await page.evaluate(() => window.__sawProduct && window.__sawProduct.n > 0))) found.push(`[${size}] the product's name is not shown anywhere`);
        if (!(await page.evaluate(() => window.__sawProduct && window.__sawProduct.sprint > 0))) found.push(`[${size}] the word Sprint is not shown anywhere`);
      }
      } finally { for (const a of made) await H.api("DELETE", `/api/artifacts/${a.id}`); }
    } finally {
      if (routine) { for (const x of (await H.api("GET", "/api/triggers")).body.filter((x) => x.routineId === routine.id)) H.botctl(doit.id, "trigger", "rm", x.id); H.botctl(doit.id, "routine", "rm", routine.id); }
      await p.close(); await sp.close(); await F.clearCards();
    }
    // What a Bot ran or said (the commands this check sent, the CLI's replies) shows as a task title on Today and Costs: that is the
    // owner's own message and the Bot's reply, not the app's words. Dropped here, so what is left is only the app's.
    for (let i = found.length - 1; i >= 0; i--) if (/\$BOTCTL|Added piece|Piece #?\d+ is now|Sent note|Asked the owner|botctl|E2E room \d/i.test(found[i])) found.splice(i, 1);
    if (found.length) throw new Error(`The owner can read the old words in ${found.length} place(s):\n    ${[...new Set(found)].slice(0, 12).join("\n    ")}`);
  });

  // The phone app (PR #10): the sign-in page, the install files and the install hint carry the name too, since a phone keeps the
  // name it was installed with.
  t("words", "the Spaces screens (list, a Space's three tabs, the Add to Space sheet) say no room, piece or project, at both sizes", async ({ newPage }) => {
    const product = (await H.api("GET", "/api/state")).body.product;
    const bot = (await H.api("GET", "/api/bots")).body.find((b) => !b.hidden);
    const sp = (await H.api("POST", "/api/spaces", { name: `Words space ${Date.now() % 100000}` })).body;
    await H.api("POST", `/api/spaces/${sp.id}/items`, { kind: "chat", refId: bot.id });
    await H.api("POST", "/api/memories", { scope: `space:${sp.id}`, kind: "fact", text: "The words check keeps one memory here." });
    const found = [];
    try {
      for (const size of ["laptop", "phone"]) {
        const page = await newPage(size);
        const check = async (label) => { for (const hit of await scan(page, product)) found.push(`[${size}] ${label}: ${hit}`); };
        await H.openApp(page, "view=spaces");
        await page.locator(".spc").waitFor({ state: "visible", timeout: 15000 });
        await check("Spaces list");
        await page.locator(`[data-open="${sp.id}"]`).click();
        for (const tab of ["chats", "files", "memory"]) { await page.locator(`[data-tab="${tab}"]`).click(); await check(`Space ${tab}`); }
        await page.evaluate(([id, n]) => MB.spaces.addDialog("chat", id, n), [bot.id, bot.name]);
        await page.getByRole("dialog").waitFor({ state: "visible", timeout: 8000 });
        await check("Add to Space");
      }
    } finally {
      await H.api("DELETE", `/api/spaces/${sp.id}`); await H.api("DELETE", `/api/spaces/${sp.id}?purge=1`);
    }
    if (found.length) throw new Error(`the Spaces screens say a banned word:\n${found.join("\n")}`);
  });

  t("words", "sign-in page, app manifest and install hint say the product's name, at both sizes", async ({ browser, newPage }) => {
    const product = (await H.api("GET", "/api/state")).body.product;
    const found = [];
    const m = (await H.api("GET", "/manifest.webmanifest", undefined, { noAuth: true })).body;
    if (m.name !== product) found.push(`manifest name "${m.name}"`);
    if (m.short_name !== product) found.push(`manifest short_name "${m.short_name}"`);
    const sw = String((await H.api("GET", "/sw.js", undefined, { noAuth: true })).body);
    if (!sw.includes(`<title>${product}</title>`)) found.push("the offline page's title");
    for (const size of ["laptop", "phone"]) {
      const ctx = await browser.newContext({ viewport: H.SIZES[size], isMobile: size === "phone", hasTouch: size === "phone" });
      const lp = await ctx.newPage();
      try {
        await lp.goto(H.BASE + "/login");
        for (const hit of await scan(lp, product)) found.push(`[${size}] sign-in page: ${hit}`);
        if (!(await lp.evaluate(() => window.__sawProduct.n > 0))) found.push(`[${size}] the sign-in page doesn't show the name`);
      } finally { await ctx.close(); }
      const page = await newPage(size);
      await H.openApp(page);
      await page.evaluate(() => MB.openSettings("device"));
      await page.waitForSelector("[data-signout]");
      for (const [state, set] of [["no prompt", () => {}], ["Install app offered", () => { MB_install.prompt = {}; }], ["installed", () => { MB_install.prompt = null; MB_install.installed = true; }]]) {
        await page.evaluate(`(${set})(); dispatchEvent(new Event("mb-install"))`);
        await H.sleep(150);
        for (const hit of await scan(page, product)) found.push(`[${size}] This device, ${state}: ${hit}`);
      }
    }
    if (found.length) throw new Error(`Wrong or missing name in ${found.length} place(s):\n    ${found.slice(0, 12).join("\n    ")}`);
  });

  // Stage B's screens (spec 0.17): a direct request's job page, its card on Today and in the chat, and Working now, at both sizes.
  t("words", "the direct-request screens say no room or piece, at both sizes", async ({ newPage }) => {
    const product = (await H.api("GET", "/api/state")).body.product;
    const made = await H.api("POST", "/api/bots", { name: `Words worker ${Date.now() % 100000}` });
    const b = made.body, found = [];
    try {
      await H.sendViaApi(b.id, `Check the words\n!tool Bash ${JSON.stringify({ command: "git push origin words-b" })}`);
      let job = null;
      await H.waitFor(async () => { job = ((await H.api("GET", "/api/jobs")).body.jobs || []).find((j) => j.ownerId === b.id); return !!job; }, { what: "the request's job" });
      await H.waitFor(async () => ((await H.api("GET", "/api/cards")).body.cards || []).some((c) => c.jobId === job.id), { what: "its card" });
      for (const size of ["laptop", "phone"]) {
        const page = await newPage(size);
        const check = async (label) => { for (const hit of await scan(page, product)) found.push(`[${size}] ${label}: ${hit}`); };
        await H.openApp(page, "view=waiting");
        await page.waitForSelector(".wt-card", { timeout: 15000 });
        await check("Today, a direct request's card");
        await page.evaluate((id) => { location.hash = `job/${id}`; }, job.id);
        await page.waitForSelector(".jb-page .rm-need", { timeout: 10000 });
        await check("a direct request's job page");
        await page.evaluate((id) => MB.openBot(id), b.id);
        await page.waitForSelector("#messages .bubble.question .cd-job", { timeout: 10000 });
        await check("the chat card with its job chip");
      }
    } finally { await F.clearCards(); await H.api("DELETE", `/api/bots/${b.id}`); }
    for (let i = found.length - 1; i >= 0; i--) if (/\$BOTCTL|botctl|Words worker/i.test(found[i])) found.splice(i, 1);
    if (found.length) throw new Error(`The owner can read the old words in ${found.length} place(s):\n    ${[...new Set(found)].slice(0, 12).join("\n    ")}`);
  });

  t("words", "activity rows say plain words for spending limits and board comments", async ({ newPage }) => {
    const page = await newPage("laptop");
    await H.openApp(page, "view=waiting");
    const got = await page.evaluate(() => [
      MB.work.title({ title: "!limits 0.42 0.83" }),
      MB.work.title({ title: 'Rob left 2 comments on "Job hunt" (artifact 12, v2):\n1. [comment 14] phone view, middle left (25% across, 60% down): Make this number bigger' }),
      MB.work.title({ title: "Rob left 3 comments on Launch board QA [comment 4] desktop view, top left (20% across" }),
      MB.work.title({ title: "Rob left a comment on \"Logo\" (artifact 3, v1):" }),
    ]);
    const want = ["Changed spending limits", "Rob left 2 comments on Job hunt", "Rob left 3 comments on Launch board QA", "Rob left a comment on Logo"];
    if (got.join("|") !== want.join("|")) throw new Error(`activity titles read ${JSON.stringify(got)}`);
  });
};
