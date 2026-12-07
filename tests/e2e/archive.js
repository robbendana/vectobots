// Archive and delete (item #33): group chats, Huddles, Sprints, Clear chat, and the Settings "Archived" page.
// Pictures: phone and laptop, light and dark, large text.
module.exports = (t, H) => {
  const stamp = () => String(Date.now() % 1000000);
  const textSize = (p) => p.addInitScript(() => { try { localStorage.setItem("mb-text-size", matchMedia("(max-width: 760px)").matches ? "larger" : "large"); } catch {} });
  const theme = (p, th) => p.evaluate((x) => { document.documentElement.dataset.theme = x; }, th);
  async function bots() {
    const need = { Scout: { color: "#2f7fb9", shape: "bars" }, Muse: { color: "#7a5bd6", shape: "dots" } };
    for (const [name, look] of Object.entries(need)) if (!(await H.botByName(name))) await H.api("POST", "/api/bots", { name, ...look });
    const [anchor, scout, muse] = await Promise.all(["Anchor", "Scout", "Muse"].map((n) => H.botByName(n)));
    if (!anchor || !scout || !muse) throw new Error("Anchor, Scout and Muse are needed");
    return { anchor, scout, muse };
  }
  const mkGroup = async (label, { anchor, scout }) => {
    const name = `${label} ${stamp()}`;
    const r = await H.api("POST", "/api/groups", { name, lead: anchor.id, members: [anchor.id, scout.id] });
    if (!r.ok) throw new Error(`group: ${r.status} ${JSON.stringify(r.body)}`);
    return { id: r.body.id, name };
  };
  const mkHuddle = async (label, { anchor, scout }) => {
    const name = `${label} ${stamp()}`;
    const r = await H.api("POST", "/api/huddles", { name, lead: anchor.id, members: [anchor.id, scout.id] });
    if (!r.ok) throw new Error(`huddle: ${r.status} ${JSON.stringify(r.body)}`);
    return { id: r.body.id, name };
  };
  const ids = async (path) => ((await H.api("GET", path)).body || []).map((x) => x.id);
  const settingsArchived = async (p) => { await p.evaluate(() => MB.openSettings("archived")); await p.locator(".ar-card").waitFor({ state: "visible", timeout: 10000 }); };
  const confirmYes = async (p, label) => { const d = p.getByRole("dialog"); await d.waitFor({ state: "visible", timeout: 8000 }); await d.getByRole("button", { name: label }).click(); };

  for (const size of ["desktop", "phone"]) {
    t("archive", `a group chat: Archive with Undo, bring back from Settings, Delete after a question (${size})`, async ({ newPage }) => {
      const b = await bots();
      const g = await mkGroup("Archive me", b);
      const page = await newPage(size);
      await textSize(page);
      await H.openApp(page, `view=group&id=${g.id}`);
      await page.waitForSelector("#gc-text", { state: "visible", timeout: 15000 });
      // Archive from the chat's menu.
      await page.locator('[data-gc="menu"]').click();
      await H.shot(page, "archive-group-menu");
      await page.getByRole("menuitem", { name: "Archive" }).click();
      await H.waitFor(async () => (await ids("/api/groups?archived=1")).includes(g.id) && !(await ids("/api/groups")).includes(g.id), { what: "the chat to be archived" });
      await page.locator(".mbf-undo-toast").waitFor({ state: "visible", timeout: 5000 });
      await H.shot(page, "archive-group-undo");
      // Undo puts it back at once.
      await page.locator(".mbf-undo").click();
      await H.waitFor(async () => (await ids("/api/groups")).includes(g.id), { what: "Undo to bring it back" });
      // Archive again by the API; it shows on the Archived page.
      await H.api("PATCH", `/api/groups/${g.id}`, { status: "archived" });
      await H.openApp(page);
      await settingsArchived(page);
      await page.locator(`.ar-row[data-id="${g.id}"]`).waitFor({ state: "visible", timeout: 8000 });
      await H.shot(page, "archive-settings-light");
      await theme(page, "dark");
      await H.shot(page, "archive-settings-dark");
      await theme(page, "light");
      // Bring back, then archive and delete from the page.
      await page.locator(`.ar-row[data-id="${g.id}"] [data-ar="back"]`).click();
      await H.waitFor(async () => (await ids("/api/groups")).includes(g.id), { what: "bring back" });
      await H.api("PATCH", `/api/groups/${g.id}`, { status: "archived" });
      await page.locator(`.ar-row[data-id="${g.id}"] [data-ar="delete"]`).waitFor({ state: "visible", timeout: 8000 });
      await page.locator(`.ar-row[data-id="${g.id}"] [data-ar="delete"]`).click();
      await page.getByRole("dialog").waitFor({ state: "visible", timeout: 8000 });
      const said = await page.getByRole("dialog").innerText();
      if (!/for good/.test(said) || !/Costs stay in Costs/.test(said)) throw new Error("The delete question does not say what stays: " + said);
      await H.shot(page, "archive-delete-confirm-light");
      await theme(page, "dark");
      await H.shot(page, "archive-delete-confirm-dark");
      await theme(page, "light");
      // No: nothing happens.
      await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
      if (!(await ids("/api/groups?archived=1")).includes(g.id)) throw new Error("Cancel must keep the chat");
      await page.locator(`.ar-row[data-id="${g.id}"] [data-ar="delete"]`).click();
      await confirmYes(page, "Delete");
      await H.waitFor(async () => (await H.api("GET", `/api/groups/${g.id}`)).status === 404, { what: "the chat to be deleted" });
    });
  }

  t("archive", "a Huddle: Archive and Delete from its menu, a closed Sprint: Delete", async ({ newPage }) => {
    const b = await bots();
    const h = await mkHuddle("Huddle gone", b);
    const page = await newPage("desktop");
    await textSize(page);
    await H.openApp(page, `view=huddle&id=${h.id}`);
    await page.locator('[data-hd="menu"]').waitFor({ state: "visible", timeout: 15000 });
    await page.locator('[data-hd="menu"]').click();
    await H.shot(page, "archive-huddle-menu");
    await page.getByRole("menuitem", { name: "Archive" }).click();
    await H.waitFor(async () => (await ids("/api/huddles?archived=1")).includes(h.id), { what: "the Huddle to be archived" });
    // The page leaves the Huddle only when its own answer comes back; wait for that before bringing it back (under load it can land late).
    await H.waitFor(async () => page.evaluate(() => !document.querySelector('[data-hd="menu"]')), { what: "the page to leave the archived Huddle" });
    await H.api("PATCH", `/api/huddles/${h.id}`, { status: "active" });
    await H.waitFor(async () => page.evaluate((id) => (MB.huddles.list() || []).some((x) => x.id === id), h.id), { what: "the Huddle in the list" });
    await page.evaluate((id) => MB.huddles.open(id), h.id);
    await page.locator('[data-hd="menu"]').waitFor({ state: "visible", timeout: 15000 });
    await page.locator('[data-hd="menu"]').click();
    await page.getByRole("menuitem", { name: /Delete/ }).click();
    await confirmYes(page, "Delete");
    await H.waitFor(async () => (await H.api("GET", `/api/huddles/${h.id}`)).status === 404, { what: "the Huddle to be deleted" });
    // A Sprint can only be deleted once it is closed.
    const name = `Sprint gone ${stamp()}`;
    const r = await H.api("POST", "/api/rooms", { name, goal: "Nothing to do", lead: b.anchor.id, members: [b.anchor.id, b.scout.id], budgetUsd: 1 });
    if (!r.ok) throw new Error(`sprint: ${r.status} ${JSON.stringify(r.body)}`);
    const refused = await H.api("DELETE", `/api/rooms/${r.body.id}`);
    if (refused.status !== 409) throw new Error(`an open sprint must refuse delete, got ${refused.status}`);
    await H.api("PATCH", `/api/rooms/${r.body.id}`, { status: "done" });
    await H.openApp(page, `view=room&id=${r.body.id}`).catch(() => {});
    await page.evaluate((id) => MB.rooms.open(id), r.body.id);
    await page.locator('[data-rm="menu"]:visible').first().click();
    await page.getByRole("menuitem", { name: /Delete sprint/ }).click();
    await H.shot(page, "archive-sprint-confirm");
    await confirmYes(page, "Delete");
    await H.waitFor(async () => (await H.api("GET", `/api/rooms/${r.body.id}`)).status === 404, { what: "the sprint to be deleted" });
  });

  t("archive", "Clear chat removes the messages and keeps the Bot", async ({ newPage }) => {
    const name = `Clearable ${stamp()}`;
    const made = await H.api("POST", "/api/bots", { name, color: "#3f8f6b", shape: "bars" });
    if (!made.ok) throw new Error(`bot: ${made.status}`);
    const id = made.body.id;
    await H.api("POST", `/api/bots/${id}/messages`, { text: "hello" });
    await H.waitFor(async () => (await H.messages(id)).length >= 1, { what: "a message" });
    const page = await newPage("phone");
    await textSize(page);
    await H.openApp(page);
    await page.evaluate((x) => MB.openBot(x), id);
    await page.locator("#chat-more").waitFor({ state: "visible", timeout: 15000 });
    await page.locator("#chat-more").click();
    await H.shot(page, "archive-clear-menu");
    await page.getByRole("menuitem", { name: "Clear chat" }).click();
    const said = await page.getByRole("dialog").innerText();
    if (!/keeps its memory/.test(said)) throw new Error("The question does not say the Bot keeps its memory: " + said);
    await H.shot(page, "archive-clear-confirm");
    await confirmYes(page, "Clear chat");
    await H.waitFor(async () => (await H.messages(id)).length === 0, { what: "the chat to be empty" });
    if (!(await H.botByName(name))) throw new Error("The Bot must stay");
    // The Bot's delete question tells the truth.
    await H.api("DELETE", `/api/bots/${id}`);
  });
};
