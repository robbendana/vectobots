// Edit Bot: one editor for a Bot's face, name, job and personality. It opens from the chat header's three dots (first row), from the Bot's face and
// name in the header, and from the left list's row menu. The main Bot has no Archive, Delete or new job.
module.exports = (t, H) => {
  const SIZES = ["desktop", "phone"];
  const mk = async (name, extra = {}) => {
    const made = await H.api("POST", "/api/bots", { name, color: "#3f8f6b", shape: "bars", ...extra });
    if (!made.ok) throw new Error(`Could not make the test Bot: ${made.status}`);
    return made.body.id;
  };
  const items = async (p) => (await p.getByRole("menu").getByRole("menuitem").allInnerTexts()).map((x) => x.replace(/\s+/g, " ").trim());
  const openMore = async (p) => { await p.locator("#chat-more").click(); await p.getByRole("menu").waitFor({ state: "visible", timeout: 5000 }); };
  const dlgOf = (p) => p.getByRole("dialog");

  for (const size of SIZES) {
    t("edit-bot", `the three dots list Edit Bot first, then the rest, with Share, Archive and Delete under a divider (${size})`, async ({ newPage }) => {
      const name = `Editable ${String(Date.now() % 1000000)}`;
      const id = await mk(name);
      try {
        const p = await newPage(size);
        await H.openApp(p);
        await H.openChat(p, name);
        await openMore(p);
        const list = await items(p);
        if (list[0] !== "Edit Bot") throw new Error(`First row is ${JSON.stringify(list[0])}; rows: ${JSON.stringify(list)}`);
        for (const want of ["Model", "Change AI", "Clear chat", `Archive ${name}`, "Delete"]) if (!list.some((x) => x.startsWith(want))) throw new Error(`Missing ${want}: ${JSON.stringify(list)}`);
        if (list.indexOf("Delete") < list.indexOf("Clear chat") || list.findIndex((x) => x.startsWith("Archive")) < list.indexOf("Clear chat")) throw new Error("Archive and Delete should sit below the rest");
        if (!(await p.locator('[data-bot="archive"]').evaluate((el) => !!el.previousElementSibling))) throw new Error("no divider");
        await H.shot(p, "edit-bot-menu");
        await p.keyboard.press("Escape");
      } finally { await H.api("DELETE", `/api/bots/${id}`).catch(() => {}); }
    });

    t("edit-bot", `the main Bot's menu has no Archive, Delete or new job (${size})`, async ({ newPage }) => {
      const main = (await H.api("GET", "/api/bots")).body.find((b) => b.primary);
      const p = await newPage(size);
      await H.openApp(p);
      await H.openChat(p, main.name);
      await openMore(p);
      const list = await items(p);
      if (list[0] !== "Edit Bot") throw new Error(`First row is ${JSON.stringify(list[0])}`);
      if (list.some((x) => /^Archive|^Delete|new job/i.test(x))) throw new Error(`The main Bot shows ${JSON.stringify(list)}`);
      await p.getByRole("menuitem", { name: "Edit Bot" }).click();
      const d = dlgOf(p);
      await d.waitFor({ state: "visible", timeout: 5000 });
      if (await d.locator("#eb-job").count()) throw new Error("The main Bot has a job field");
      if (!(await d.locator("#eb-name").count()) || !(await d.locator("[data-eb-temper]").count())) throw new Error("The editor lacks a name or personality");
    });

    t("edit-bot", `the Bot's face and name in the header open the same editor, with a title and a focus ring (${size})`, async ({ newPage }) => {
      const name = `Faced ${String(Date.now() % 1000000)}`;
      const id = await mk(name);
      try {
        const p = await newPage(size);
        await H.openApp(p);
        await H.openChat(p, name);
        const pill = p.locator("#bot-pill");
        if ((await pill.getAttribute("title")) !== "Edit Bot") throw new Error(`Title is ${await pill.getAttribute("title")}`);
        if (await pill.evaluate((el) => el.tagName) !== "BUTTON") throw new Error("The face and name are not a button");
        for (const target of [".fw", ".wb .n"]) {
          await pill.locator(target).first().click();
          const d = dlgOf(p);
          await d.waitFor({ state: "visible", timeout: 5000 });
          if (!(await d.innerText()).includes("Edit Bot")) throw new Error("Not the Edit Bot window");
          if ((await d.locator("#eb-name").inputValue()) !== name) throw new Error("The name field is not the Bot's name");
          await p.keyboard.press("Escape");
          await d.waitFor({ state: "hidden", timeout: 3000 });
        }
        await pill.focus();
        await p.keyboard.press("Tab"); await p.keyboard.press("Shift+Tab");
        const ring = await pill.evaluate((el) => { const c = getComputedStyle(el); return c.outlineStyle !== "none" && parseFloat(c.outlineWidth) > 0 || c.boxShadow !== "none"; });
        if (!ring) throw new Error("No focus ring on the face and name");
        await p.keyboard.press("Enter");
        await dlgOf(p).waitFor({ state: "visible", timeout: 5000 });
        await p.keyboard.press("Escape");
        await H.shot(p, "edit-bot-header");
      } finally { await H.api("DELETE", `/api/bots/${id}`).catch(() => {}); }
    });

    t("edit-bot", `saving face, colour, name and personality works; memory and the chat stay (${size})`, async ({ newPage }) => {
      const name = `Changed ${String(Date.now() % 1000000)}`;
      const id = await mk(name);
      try {
        const p = await newPage(size);
        await H.openApp(p);
        await H.openChat(p, name);
        await p.locator("#bot-pill").click();
        const d = dlgOf(p);
        await d.waitFor({ state: "visible", timeout: 5000 });
        await H.shot(p, "edit-bot-editor");
        await d.locator('[data-lk-shape="ring"]').click();
        await d.locator('[data-lk-color="#a855f7"], [data-lk-color]:nth-child(3)').first().click();
        await d.locator("#eb-name").fill(`${name} II`);
        await d.locator('[data-eb-temper="playful"]').click();
        if ((await d.locator('[data-eb-temper="playful"]').getAttribute("aria-pressed")) !== "true") throw new Error("The personality pick did not stick");
        await d.getByRole("button", { name: "Save" }).click();
        await d.waitFor({ state: "hidden", timeout: 8000 });
        await H.waitFor(async () => (await H.api("GET", "/api/bots")).body.find((b) => b.id === id)?.name === `${name} II`, { what: "the new name" });
        const b = (await H.api("GET", "/api/bots")).body.find((x) => x.id === id);
        if (b.shape !== "ring" || b.temper !== "playful" || b.color === "#3f8f6b") throw new Error(`Saved ${JSON.stringify({ shape: b.shape, temper: b.temper, color: b.color })}`);
        if (!(await p.locator("#bot-pill .n").innerText()).includes(`${name} II`)) throw new Error("The header kept the old name");
        // Following the shape again clears the personality.
        await p.locator("#bot-pill").click();
        await d.waitFor({ state: "visible", timeout: 5000 });
        await d.locator("[data-eb-follow]").click();
        await d.getByRole("button", { name: "Save" }).click();
        await d.waitFor({ state: "hidden", timeout: 8000 });
        await H.waitFor(async () => !(await H.api("GET", "/api/bots")).body.find((x) => x.id === id)?.temper, { what: "the personality to clear" });
        // A Bot with a job field: a job asks first; Cancel changes nothing.
        await p.locator("#bot-pill").click();
        await d.waitFor({ state: "visible", timeout: 5000 });
        await d.locator("#eb-job").fill("Watch my calendar");
        await d.getByRole("button", { name: "Save" }).click();
        const ask = p.getByRole("dialog").filter({ hasText: "keeps its memory" });
        await ask.waitFor({ state: "visible", timeout: 5000 });
        await ask.getByRole("button", { name: "Cancel" }).click();
        await H.sleep(300);
        const after = (await H.api("GET", "/api/bots")).body.find((x) => x.id === id);
        if (after.name !== `${name} II`) throw new Error("Cancel on the rework changed the Bot");
      } finally { await H.api("DELETE", `/api/bots/${id}`).catch(() => {}); }
    });

    t("edit-bot", `the left list's row menu has Edit Bot (${size})`, async ({ newPage }) => {
      const name = `Rowed ${String(Date.now() % 1000000)}`;
      const id = await mk(name);
      try {
        const p = await newPage(size);
        await H.openApp(p);
        // The left list shows five Bots and puts the rest behind "All Bots" (they are hidden, on purpose). After a long run the new Bot is not in the five,
        // but the Bot whose chat is open always is: open its chat first, so its row is there.
        await H.openChat(p, name);
        if (size === "phone") { if (await p.locator("[data-mobile-back]").first().isVisible().catch(() => false)) await p.locator("[data-mobile-back]").first().click(); }
        const row = p.locator(`.bot-row.cell[data-id="${id}"]`);
        await row.waitFor({ state: "visible", timeout: 8000 });
        if (size === "phone") await row.click({ button: "right" }).catch(() => {}); else { await row.hover(); await p.locator("#row-more").waitFor({ state: "visible", timeout: 5000 }); await p.locator("#row-more").click(); }
        if (size === "phone" && !(await p.getByRole("menu").isVisible().catch(() => false))) await row.dispatchEvent("contextmenu");
        await p.getByRole("menu").waitFor({ state: "visible", timeout: 5000 });
        await p.getByRole("menuitem", { name: "Edit Bot" }).click();
        const d = dlgOf(p);
        await d.waitFor({ state: "visible", timeout: 5000 });
        if ((await d.locator("#eb-name").inputValue()) !== name) throw new Error("It opened for another Bot");
      } finally { await H.api("DELETE", `/api/bots/${id}`).catch(() => {}); }
    });
  }

  t("edit-bot", "Spanish: the menu row, the header title and the editor speak Spanish", async ({ newPage }) => {
    const p = await newPage("desktop", { locale: "es-MX" });
    await p.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
    await H.openApp(p);
    const main = (await H.api("GET", "/api/bots")).body.find((b) => b.primary);
    await H.openChat(p, main.name);
    if ((await p.locator("#bot-pill").getAttribute("title")) !== "Editar Bot") throw new Error(`Title is ${await p.locator("#bot-pill").getAttribute("title")}`);
    await openMore(p);
    if ((await items(p))[0] !== "Editar Bot") throw new Error(`First row is ${(await items(p))[0]}`);
    await p.getByRole("menuitem", { name: "Editar Bot" }).click();
    const d = dlgOf(p);
    await d.waitFor({ state: "visible", timeout: 5000 });
    const text = await d.innerText();
    for (const want of ["Cara y color", "Nombre", "Personalidad", "Guardar"]) if (!text.includes(want)) throw new Error(`No "${want}" in ${JSON.stringify(text)}`);
    await H.shot(p, "edit-bot-editor-es");
  });
};
