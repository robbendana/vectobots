// Package B: the plus menu, pin and the one menu per chat row, and the New Sprint / New Group chat windows with 35 Bots.
// Pictures: E2E_SHOTS (phone and laptop, text sizes, light and dark).
module.exports = (t, H) => {
  const stamp = () => String(Date.now() % 1000000);
  const SIZES = ["desktop", "phone"];
  const VIEW = { desktop: { width: 1280, height: 633 }, phone: { width: 412, height: 915 } };
  const page = async (newPage, size, text) => {
    const p = await newPage(size, { viewport: VIEW[size] });
    await p.addInitScript((x) => { try { localStorage.setItem("mb-text-size", x); } catch {} }, text || "normal");
    return p;
  };
  // On a phone the app opens in a chat; the left list is one Back away.
  const toList = async (p) => { if (await p.locator("[data-mobile-back]").first().isVisible().catch(() => false)) await p.locator("[data-mobile-back]").first().click(); await p.locator("#new-btn").waitFor({ state: "visible", timeout: 8000 }); };
  const theme = (p, th) => p.evaluate((x) => { document.documentElement.dataset.theme = x; }, th);
  const isIn = (r, vp) => r.y >= -0.5 && r.x >= -0.5 && r.y + r.height <= vp.height + 0.5 && r.x + r.width <= vp.width + 0.5;


  // ---- 2. the plus menu --------------------------------------------------------------------
  for (const size of SIZES) {
    t("chatmenus", `the plus opens one menu with the five ways to start (${size})`, async ({ newPage }) => {
      const p = await page(newPage, size, size === "phone" ? "larger" : "large");
      await H.openApp(p);
      await toList(p);
      const plus = p.locator("#new-btn");
      await plus.click();
      const menu = p.getByRole("menu");
      await menu.waitFor({ state: "visible", timeout: 5000 });
      await p.waitForTimeout(400); // the sheet slides in
      const names = (await menu.getByRole("menuitem").allInnerTexts()).map((x) => x.trim());
      const want = ["New chat", "New Bot", "New Group chat", "New doc", "New sheet", "Ask a Bot to write a doc"];
      if (JSON.stringify(names) !== JSON.stringify(want)) throw new Error(`The menu has ${JSON.stringify(names)}`);
      for (const it of await menu.getByRole("menuitem").all()) {
        const b = await it.boundingBox();
        if (b.height < (size === "phone" ? 47.5 : 31.5)) throw new Error(`A row is ${b.height} px tall`);
        if (!isIn(b, VIEW[size])) throw new Error("A row is cut by the screen");
      }
      await H.shot(p, "plus-menu");
      await theme(p, "dark");
      await H.shot(p, "plus-menu-dark");
      await theme(p, "light");
      // Escape closes it and the focus goes back to the plus.
      await p.keyboard.press("Escape");
      await menu.waitFor({ state: "hidden", timeout: 3000 });
      if (!(await p.evaluate(() => document.activeElement?.id === "new-btn"))) throw new Error("The focus did not return to the plus");
      // Each row starts the flow that already exists.
      const flows = [["New Bot", "#nb"], ["New Group chat", "#gc-name"], ["New chat", ".pk-grid"]];
      for (const [label, sel] of flows) {
        await plus.click();
        await p.getByRole("menuitem", { name: label, exact: true }).click();
        await p.locator(sel).first().waitFor({ state: "visible", timeout: 6000 });
        await p.keyboard.press("Escape");
        await p.evaluate(() => { document.querySelector("#nb-close")?.click(); document.querySelector(".modal-backdrop [data-d=close]")?.click(); document.querySelector(".k-dialog [data-a]")?.click(); });
        await p.waitForTimeout(250);
      }
    });
  }

  t("chatmenus", "the plus menu works from the keyboard (desktop)", async ({ newPage }) => {
    const p = await page(newPage, "desktop");
    await H.openApp(p);
    await p.focus("#new-btn");
    await p.keyboard.press("Enter");
    const menu = p.getByRole("menu");
    await menu.waitFor({ state: "visible", timeout: 5000 });
    if (!(await p.evaluate(() => document.activeElement?.getAttribute("role") === "menuitem"))) throw new Error("The first row did not get the focus");
    await p.keyboard.press("ArrowDown");
    await p.keyboard.press("ArrowDown");
    const on = await p.evaluate(() => document.activeElement?.textContent.trim());
    if (on !== "New Group chat") throw new Error(`Two Down presses reached "${on}"`);
    await p.keyboard.press("Enter");
    await p.locator("#gc-name").waitFor({ state: "visible", timeout: 5000 });
    await p.keyboard.press("Escape");
  });

  // ---- 3. pin and one menu per row ---------------------------------------------------------
  const mkGroup = async (label) => {
    const [anchor, scout] = await Promise.all(["Anchor", "Do-it-all"].map((n) => H.botByName(n)));
    const name = `${label} ${stamp()}`;
    const r = await H.api("POST", "/api/groups", { name, lead: anchor.id, members: [anchor.id, scout.id] });
    if (!r.ok) throw new Error(`group: ${r.status} ${JSON.stringify(r.body)}`);
    return { id: r.body.id, name };
  };
  const pins = async () => JSON.parse(((await H.api("GET", "/api/settings")).body || {}).pinned_chats || "[]");
  const order = (p, sel) => p.evaluate((s) => [...document.querySelectorAll(s)].map((e) => e.dataset.gid || e.dataset.id), sel);

  for (const size of SIZES) {
    t("chatmenus", `pin a group chat and a Bot from the row menu; it stays on top after a reload (${size})`, async ({ newPage }) => {
      await H.api("PUT", "/api/settings", { pinned_chats: "[]" });
      const a = await mkGroup("Pin A"), b = await mkGroup("Pin B"); // B is newer, so it is first
      const p = await page(newPage, size, size === "phone" ? "larger" : "normal");
      await H.openApp(p);
      await toList(p);
      await p.locator(`[data-gid="${a.id}"]`).waitFor({ state: "attached", timeout: 10000 });
      let rows = await order(p, "#gc-side .gc-row");
      if (rows.indexOf(b.id) > rows.indexOf(a.id)) throw new Error("The newer group chat should be first before pinning");
      // Open the row menu the way each device does.
      const row = p.locator(`[data-gid="${a.id}"]`);
      if (size === "desktop") {
        // The list redraws when the new group chats arrive; try again when the row is replaced under the mouse.
        for (let k = 0; ; k++) {
          try { await row.scrollIntoViewIfNeeded(); await row.hover(); await p.locator("#row-more").waitFor({ state: "visible", timeout: 3000 }); break; }
          catch (e) { if (k >= 4) throw e; await p.waitForTimeout(500); }
        }
        await H.shot(p, "row-dots");
        await p.locator("#row-more").click();
      } else {
        // A long press: the finger goes down on the row and stays for 700 ms.
        await row.evaluate((el) => { const r = el.getBoundingClientRect(), tc = new Touch({ identifier: 1, target: el, clientX: r.left + 40, clientY: r.top + 20 }); el.dispatchEvent(new TouchEvent("touchstart", { bubbles: true, cancelable: true, touches: [tc], targetTouches: [tc], changedTouches: [tc] })); });
        await p.waitForTimeout(700);
      }
      const menu = p.getByRole("menu");
      await menu.waitFor({ state: "visible", timeout: 5000 });
      const names = (await menu.getByRole("menuitem").allInnerTexts()).map((x) => x.trim());
      if (JSON.stringify(names) !== JSON.stringify(["Pin", "Archive", "Delete…"])) throw new Error(`The row menu has ${JSON.stringify(names)}`);
      for (const it of await menu.getByRole("menuitem").all()) { const bb = await it.boundingBox(); if (bb.height < (size === "phone" ? 47.5 : 31.5)) throw new Error(`A row is ${bb.height} px tall`); }
      await H.shot(p, "row-menu");
      await theme(p, "dark");
      await H.shot(p, "row-menu-dark");
      await theme(p, "light");
      await menu.getByRole("menuitem", { name: "Pin" }).click();
      await H.waitFor(async () => (await pins()).includes(`group:${a.id}`), { what: "the pin to reach the server" });
      rows = await order(p, "#gc-side .gc-row");
      if (rows[0] !== a.id) throw new Error("The pinned group chat is not first");
      if (!(await row.evaluate((e) => e.classList.contains("pinned")))) throw new Error("The pinned row carries no mark");
      await H.shot(p, "pinned-group");
      // A reload keeps it, and so does the other device (a second page).
      await H.openApp(p);
      await toList(p);
      await p.locator(`[data-gid="${a.id}"]`).waitFor({ state: "attached", timeout: 10000 });
      await H.waitFor(async () => (await order(p, "#gc-side .gc-row"))[0] === a.id, { what: "the pin after a reload" });
      const other = await page(newPage, size === "phone" ? "desktop" : "phone");
      await H.openApp(other);
      await H.waitFor(async () => (await order(other, "#gc-side .gc-row"))[0] === a.id, { what: "the pin on the other device" });
      // A Bot: pin the second Bot; it moves to the top of the Chats list (below the main Bot).
      const scout = await H.botByName("Do-it-all");
      const list = await order(p, "#bot-list > .cell");
      const last = list[list.length - 1];
      await p.locator(`#bot-list > [data-id="${last}"]`).dispatchEvent("contextmenu");
      await p.getByRole("menuitem", { name: "Pin" }).click();
      await H.waitFor(async () => (await order(p, "#bot-list > .cell"))[0] === last, { what: "the Bot at the top" });
      if (!(await pins()).includes(`bot:${last}`)) throw new Error("The Bot pin is not on the server");
      void scout;
      // Unpin both.
      await p.locator(`[data-gid="${a.id}"]`).dispatchEvent("contextmenu");
      await p.getByRole("menuitem", { name: "Unpin" }).click();
      await p.locator(`#bot-list > [data-id="${last}"]`).dispatchEvent("contextmenu");
      await p.getByRole("menuitem", { name: "Unpin" }).click();
      await H.waitFor(async () => (await pins()).length === 0, { what: "both unpinned" });
      await H.api("PATCH", `/api/groups/${a.id}`, { status: "archived" });
      await H.api("PATCH", `/api/groups/${b.id}`, { status: "archived" });
    });

    t("chatmenus", `the row menu's Archive (with Undo) and Delete (with the "what stays" line) use the existing flows (${size})`, async ({ newPage }) => {
      const g = await mkGroup("Row menu");
      const p = await page(newPage, size);
      await H.openApp(p);
      const row = p.locator(`[data-gid="${g.id}"]`);
      await row.waitFor({ state: "attached", timeout: 10000 });
      await p.evaluate((id) => document.querySelector(`[data-gid="${id}"]`)?.scrollIntoView({ block: "center" }), g.id); // in a long run the new row sits far down the list; a menu opened from an off-screen row opens off-screen too
      await row.dispatchEvent("contextmenu");
      await p.getByRole("menuitem", { name: "Archive" }).click();
      await H.waitFor(async () => ((await H.api("GET", "/api/groups?archived=1")).body || []).some((x) => x.id === g.id), { what: "the group chat to be archived" });
      if (p.url().includes(g.id)) throw new Error("Archiving a row that is not open opened or kept a chat");
      await p.locator(".mbf-undo-toast").waitFor({ state: "visible", timeout: 5000 });
      await p.locator(".mbf-undo").click();
      await H.waitFor(async () => ((await H.api("GET", "/api/groups")).body || []).some((x) => x.id === g.id), { what: "Undo to bring it back" });
      await p.locator(`[data-gid="${g.id}"]`).dispatchEvent("contextmenu");
      await p.getByRole("menuitem", { name: "Delete…" }).click();
      const d = p.getByRole("dialog");
      await d.waitFor({ state: "visible", timeout: 5000 });
      const said = await d.innerText();
      if (!/Bots keep what they saved in memory/.test(said)) throw new Error(`The question does not say what stays: ${said}`);
      await H.shot(p, "row-delete-question");
      await d.getByRole("button", { name: "Delete" }).click();
      await H.waitFor(async () => !((await H.api("GET", "/api/groups")).body || []).some((x) => x.id === g.id), { what: "the group chat to be deleted" });
    });
  }

  t("chatmenus", "the row menu opens from the keyboard (Shift+F10) and the row says it has a menu (desktop)", async ({ newPage }) => {
    const g = await mkGroup("Key menu");
    const p = await page(newPage, "desktop");
    await H.openApp(p);
    const row = p.locator(`[data-gid="${g.id}"]`);
    await row.waitFor({ state: "attached", timeout: 10000 });
    await H.waitFor(async () => (await row.getAttribute("aria-haspopup")) === "menu", { what: "aria-haspopup on the row" });
    await row.focus();
    await p.keyboard.press("Shift+F10");
    const menu = p.getByRole("menu");
    await menu.waitFor({ state: "visible", timeout: 5000 });
    await p.keyboard.press("ArrowDown");
    const on = await p.evaluate(() => document.activeElement?.textContent.trim());
    if (on !== "Archive") throw new Error(`Down from Pin reached "${on}"`);
    await p.keyboard.press("Escape");
    if (!(await p.evaluate((id) => document.activeElement?.dataset.gid === id, g.id))) throw new Error("The focus did not go back to the row");
    await H.api("PATCH", `/api/groups/${g.id}`, { status: "archived" });
  });

  // ---- 4. the New Sprint and New Group chat windows with 35 Bots -----------------------------
  for (const size of SIZES) {
    for (const text of ["normal", "large", "larger"]) {
      t("chatmenus", `New Sprint and New Group chat scroll inside with 35 Bots, nothing cut (${size}, ${text} text)`, async ({ newPage }) => {
        const p = await page(newPage, size, text);
        await p.route(/\/api\/bots\/fx\d+/, (route) => route.fulfill({ status: 200, contentType: "application/json", body: "{}" })); // the fixture Bots are not on the server
        await H.openApp(p);
        await p.evaluate(() => { const bots = MB.bots(); for (let i = 0; i < 35; i++) bots.push({ id: `fx${i}`, name: `Fixture Bot number ${i}`, color: "#3b82f6", shape: "visor", harness: "claude" }); });
        for (const [who, label] of [["rooms", "New Sprint"], ["groups", "New Group chat"], ["huddles", "New Huddle"]]) {
          await p.evaluate((w) => MB[w].start(), who);
          await p.waitForTimeout(500);
          const r = await p.evaluate(() => {
            const m = [...document.querySelectorAll(".modal-backdrop .modal")].find((x) => x.getBoundingClientRect().height > 0);
            if (!m) return null;
            const rect = (e) => { const b = e.getBoundingClientRect(); return { top: b.top, bottom: b.bottom, left: b.left, right: b.right }; };
            const body = m.querySelector(".modal-body");
            const tiles = [...m.querySelectorAll(".hd-tile, .rm-pick, label")].map(rect);
            return { vw: innerWidth, vh: innerHeight, modal: rect(m), head: rect(m.querySelector(".modal-head")), foot: rect(m.querySelector(".modal-foot")), body: rect(body), scrolls: body.scrollHeight > body.clientHeight + 1 || [...m.querySelectorAll("*")].some((e) => e !== body && e.scrollHeight > e.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(e).overflowY)),
              buttons: [...m.querySelectorAll(".modal-foot button")].map(rect), sideCut: tiles.filter((x) => x.right > m.getBoundingClientRect().right + 0.5 || x.left < m.getBoundingClientRect().left - 0.5).length, sideways: body.scrollWidth > body.clientWidth + 1 };
          });
          if (!r) throw new Error(`${label}: the window did not open`);
          if (r.modal.top < -0.5 || r.modal.bottom > r.vh + 0.5) throw new Error(`${label}: the window is taller than the screen`);
          if (r.head.top < r.modal.top - 0.5 || r.head.bottom > r.body.top + 1) throw new Error(`${label}: the header is not above the list`);
          if (!r.scrolls) throw new Error(`${label}: with 37 Bots nothing scrolls inside the window`);
          for (const bb of r.buttons) if (bb.bottom > r.vh + 0.5 || bb.top < r.body.bottom - 1) throw new Error(`${label}: an action button is not in view below the list`);
          if (r.sideCut) throw new Error(`${label}: ${r.sideCut} tile(s) are cut at the side`);
          if (r.sideways) throw new Error(`${label}: the list scrolls sideways`);
          if (text === "larger" || (text === "normal" && label !== "New Huddle")) await H.shot(p, `window-35-${who}-${text}`);
          if (text === "normal" && label === "New Group chat") { await theme(p, "dark"); await H.shot(p, "window-35-groups-dark"); await theme(p, "light"); }
          await p.evaluate(() => document.querySelector(".modal-backdrop [data-d=close]")?.click());
          await p.keyboard.press("Escape");
          await p.waitForTimeout(250);
        }
      });
    }
  }
};
