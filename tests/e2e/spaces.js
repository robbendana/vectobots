// Spaces, end to end: the owner-only routes, a Space's memory handed to a Bot in the Space and never to a Bot outside it,
// and the screens (list, new Space, a Space's Chats / Files / Memory, Add to Space, archive and delete questions).
// Pictures: 412x915 phone and 1280x633 laptop, light theme, Normal and Larger text.
module.exports = (t, H) => {
  const stamp = Date.now().toString(36);
  const VIEW = { phone: { width: 412, height: 915 }, laptop: { width: 1280, height: 633 } };
  const bearer = (path, method = "GET", body) => fetch(H.BASE + path, { method, headers: { Authorization: `Bearer ${H.BOT_TOKEN}`, "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined }).then((r) => r.status);
  const setup = (p, large) => p.addInitScript((l) => { try { localStorage.setItem("mb-text-size", l ? "larger" : "normal"); localStorage.setItem("mb-theme", "light"); } catch { /* none */ } }, large);
  const light = (p) => p.evaluate(() => { document.documentElement.dataset.theme = "light"; });
  const page = async (newPage, kind, large) => {
    const p = await newPage(kind === "phone" ? "phone" : "laptop", { viewport: VIEW[kind], hasTouch: kind === "phone", isMobile: kind === "phone" });
    await setup(p, large);
    return p;
  };
  const shot = (p, name, large) => H.shot(p, `spaces-${name}-${large ? "larger" : "normal"}`);
  const yes = async (p, label) => { const d = p.getByRole("dialog"); await d.waitFor({ state: "visible", timeout: 8000 }); await d.getByRole("button", { name: label }).click(); };

  t("spaces", "a Bot's token reaches none of the Space routes", async () => {
    for (const [m, path, body] of [["GET", "/api/spaces"], ["POST", "/api/spaces", { name: "x" }], ["GET", "/api/spaces/of?kind=chat&ref=x"], ["GET", "/api/spaces/nope"], ["DELETE", "/api/spaces/nope"]]) {
      const s = await bearer(path, m, body);
      if (s !== 403) throw new Error(`${m} ${path} gave ${s} to a Bot, wanted 403`);
    }
  });

  t("spaces", "a Space's memory goes to the Bots in it and to no one else", async () => {
    const [inBot, outBot] = (await H.api("GET", "/api/bots")).body.filter((b) => !b.hidden);
    const word = `spacequokka${stamp}`;
    const sp = await H.api("POST", "/api/spaces", { name: `Recall ${stamp}` });
    if (!sp.ok) throw new Error(`create: ${sp.status}`);
    const sid = sp.body.id;
    const add = await H.api("POST", "/api/memories", { scope: `space:${sid}`, kind: "decision", text: `The ${word} review is every Friday with the whole crew.` });
    if (!add.ok) throw new Error(`memory in a Space: ${add.status} ${JSON.stringify(add.body)}`);
    await H.api("POST", `/api/spaces/${sid}/items`, { kind: "chat", refId: inBot.id });
    const ask = `When is the ${word} review with the crew?`;
    const s1 = await H.sendViaApi(inBot.id, ask);
    const r1 = await H.waitFor(async () => (await H.messages(inBot.id)).find((m) => m.role === "bot" && m.id > s1.id && /Echo/.test(m.text)), { what: "the echo in the Space" });
    if (!/Notes from the Space/.test(r1.text) || !/Do not save them/.test(r1.text) || !r1.text.includes(word)) throw new Error(`the Space's memory was not handed over: ${r1.text}`);
    const s2 = await H.sendViaApi(outBot.id, ask);
    const r2 = await H.waitFor(async () => (await H.messages(outBot.id)).find((m) => m.role === "bot" && m.id > s2.id && /Echo/.test(m.text)), { what: "the echo outside" });
    if (r2.text.includes(`${word} review is every Friday`)) throw new Error("a Bot outside the Space got its memory");
    // The memory shows in the export under the Space's name, and archiving hides the Space from recall but keeps the card.
    const ex = await H.api("GET", "/api/memories/export?format=md");
    if (!String(ex.body).includes(`Space: Recall ${stamp}`)) throw new Error("the export does not name the Space");
    const only = await H.api("GET", `/api/memories/export?format=json&scope=${encodeURIComponent(`space:${sid}`)}`);
    if (!only.ok || only.body.memories.length !== 1 || only.body.memories[0].scope !== `space:${sid}`) throw new Error("the Space's download holds more than the Space");
    await H.api("PUT", `/api/spaces/${sid}`, { archived: true });
    const s3 = await H.sendViaApi(inBot.id, ask);
    const r3 = await H.waitFor(async () => (await H.messages(inBot.id)).find((m) => m.role === "bot" && m.id > s3.id && /Echo/.test(m.text)), { what: "the echo after archive" });
    if (r3.text.includes(`${word} review is every Friday`)) throw new Error("an archived Space still gave its memory");
    const kept = (await H.api("GET", `/api/memories?scope=${encodeURIComponent(`space:${sid}`)}`)).body.memories || [];
    if (kept.length !== 1) throw new Error("archiving dropped the memory");
    // Delete: Trash first, then for good, and the memory goes with it.
    if ((await H.api("DELETE", `/api/spaces/${sid}?purge=1`)).status !== 400) throw new Error("purge before the Trash was allowed");
    await H.api("DELETE", `/api/spaces/${sid}`);
    await H.api("DELETE", `/api/spaces/${sid}?purge=1`);
    const gone = (await H.api("GET", `/api/memories?scope=${encodeURIComponent(`space:${sid}`)}`)).body.memories || [];
    if (gone.length) throw new Error("the memory stayed after the Space was deleted for good");
  });

  for (const kind of ["phone", "laptop"]) {
    for (const large of [false, true]) {
      t("spaces", `the Space screens: list, new, Chats, Files, Memory, Add to Space (${kind}, ${large ? "larger" : "normal"} text)`, async ({ newPage }) => {
        const bot = (await H.api("GET", "/api/bots")).body.find((b) => !b.hidden);
        const name = `Autumn launch ${kind}${large ? "L" : "N"}${stamp}`;
        const p = await page(newPage, kind, large);
        // Spaces open from the Library: a "Files" / "Spaces" strip at the top of the Library, on a laptop and on a phone alike.
        await H.openApp(p, "view=library");
        await p.locator("#mbf-q").waitFor({ state: "visible", timeout: 15000 });
        await light(p);
        const tabs = await p.locator(".mbf-tabs [role=tab]").allInnerTexts();
        if (tabs.join(",") !== "Files,Spaces") throw new Error(`the Library tabs are ${tabs.join(", ")}`);
        if (await p.locator(".mbf-tabs .on").innerText() !== "Files") throw new Error("Files should be the tab on");
        await shot(p, `0-library-files`, large);
        await p.locator(".mbf-tabs").getByRole("tab", { name: "Spaces" }).click();
        await p.locator(".spc").waitFor({ state: "visible", timeout: 15000 });
        if (await p.locator(".mbf-tabs .on").innerText() !== "Spaces") throw new Error("Spaces should be the tab on");
        if (await p.locator(".spc-intro").count() !== 1) throw new Error("the list should carry its one description line");
        await shot(p, `1-list`, large);
        // New Space sheet.
        await p.getByRole("button", { name: "New Space" }).first().click();
        await p.getByRole("dialog").locator("#spc-name-in").fill(name);
        await shot(p, `2-new`, large);
        await yes(p, "Create");
        await p.locator(".spc-title", { hasText: name }).waitFor({ state: "visible", timeout: 8000 });
        // Inside a Space: no repeated description line and no second "Spaces" back link (the Spaces tab above does that).
        if (await p.locator(".spc-intro, .spc-back").count()) throw new Error("a Space still shows the description line or a second Spaces link");
        // Chats: add a Bot's chat.
        await p.getByRole("button", { name: "Add a chat" }).click();
        await p.getByRole("dialog").getByRole("option").first().click();
        await p.locator(".spc-row").first().waitFor({ state: "visible", timeout: 8000 });
        await shot(p, `3-chats`, large);
        // Files tab (empty or with the Library's files).
        await p.locator(".spc-tabs").getByRole("tab", { name: /^Files/ }).click();
        await shot(p, `4-files`, large);
        // Memory tab: add, pin, edit, forget (after a question).
        await p.locator(".spc-tabs").getByRole("tab", { name: /^Memory/ }).click();
        const pair = await p.evaluate(() => { const i = document.querySelector("#spc-new").getBoundingClientRect(), b = document.querySelector('[data-a="mem-add"]').getBoundingClientRect(); return { ih: Math.round(i.height), bh: Math.round(b.height), sameRow: Math.abs(i.top - b.top) < 4, bw: Math.round(b.width), w: innerWidth }; });
        if (pair.ih !== pair.bh || !pair.sameRow || pair.bw > pair.w / 2) throw new Error(`the Remember field and button are not one pair: ${JSON.stringify(pair)}`);
        await p.locator("#spc-new").fill(`Launch memo is due on Friday ${stamp}`);
        await p.getByRole("button", { name: "Remember" }).click();
        await p.locator(".spc-mtext", { hasText: "Launch memo" }).waitFor({ state: "visible", timeout: 8000 });
        await p.getByRole("button", { name: "Pin" }).first().click();
        await p.locator(".spc-pin").waitFor({ state: "visible", timeout: 8000 });
        await shot(p, `5-memory`, large);
        await p.getByRole("button", { name: "Edit" }).first().click();
        await p.locator("#spc-edit").fill(`Launch memo is due on Monday ${stamp}`);
        await p.getByRole("button", { name: "Save" }).click();
        await p.locator(".spc-mtext", { hasText: "on Monday" }).waitFor({ state: "visible", timeout: 8000 });
        await p.getByRole("button", { name: "Forget" }).first().click();
        await yes(p, "Forget");
        await p.locator(".spc-mtext").waitFor({ state: "detached", timeout: 8000 });
        // Add to Space from a chat's menu is the same dialog.
        await p.evaluate(([id, n]) => MB.spaces.addDialog("chat", id, n), [bot.id, bot.name]);
        await p.getByRole("dialog").waitFor({ state: "visible", timeout: 8000 });
        await shot(p, `6-add-to-space`, large);
        await p.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
        // Archive asks first, and the Space moves to Archived.
        await p.getByRole("button", { name: "Space actions" }).click();
        await p.getByRole("menuitem", { name: "Archive" }).click();
        await shot(p, `7-archive-ask`, large);
        await yes(p, "Archive");
        await p.locator(".spc-seg").waitFor({ state: "visible", timeout: 8000 });
        // The Spaces tab, pressed inside a Space, goes back to the list; Files goes to the Library.
        await p.locator(".mbf-tabs").getByRole("tab", { name: "Files" }).click();
        await p.locator("#mbf-q").waitFor({ state: "visible", timeout: 8000 });
        await p.locator(".mbf-tabs").getByRole("tab", { name: "Spaces" }).click();
        await p.locator(".spc-seg").waitFor({ state: "visible", timeout: 8000 });
        await p.getByRole("tab", { name: "Archived" }).click();
        await p.locator(".spc-name", { hasText: name }).waitFor({ state: "visible", timeout: 8000 });
        // Corners: nothing on the screen is a pill.
        const round = await p.evaluate(() => [...document.querySelectorAll(".spc button, .spc a, .k-dialog button")].filter((e) => parseFloat(getComputedStyle(e).borderTopLeftRadius) > 14).map((e) => e.className));
        if (round.length) throw new Error(`round buttons: ${round.join(", ")}`);
        // Clean up: Trash, then for good.
        const id = (await H.api("GET", "/api/spaces?archived=1")).body.spaces.find((s) => s.name === name)?.id;
        if (id) { await H.api("DELETE", `/api/spaces/${id}`); await H.api("DELETE", `/api/spaces/${id}?purge=1`); }
      });
    }
  }
};
