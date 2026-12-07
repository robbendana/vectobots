// The left bar is redrawn on every Bot event. It must leave alone everything that did not change (the Bot rows, the place list, the tab
// bar, the footer tiles), because a rebuild makes the browser measure the whole bar again, and it must still follow every real change.
module.exports = (t, H) => {
  const MARK = () => {
    const kids = (sel) => [...document.querySelectorAll(sel)];
    const all = [...kids("#primary-bot"), ...kids("#bot-list > *"), ...kids("#nav-main > *"), ...kids("#foot-places > *"), ...kids("#tabbar > *")];
    all.forEach((n, i) => { n.__side = i + 1; });
    window.__sideMut = 0;
    new MutationObserver((rs) => { for (const r of rs) if (r.type === "childList") { const n = r.addedNodes.length + r.removedNodes.length; window.__sideMut += n; if (n) { const k = (r.target.id ? "#" + r.target.id : "") + "." + String(r.target.className || r.target.nodeName).slice(0, 40); (window.__sideWhere ||= {})[k] = ((window.__sideWhere ||= {})[k] || 0) + n; } } }).observe(document.getElementById("sidebar"), { subtree: true, childList: true });
    return all.length;
  };
  const KEPT = () => ({ kept: [...document.querySelectorAll("#primary-bot, #bot-list > *, #nav-main > *, #foot-places > *, #tabbar > *")].filter((n) => n.__side).length, mut: window.__sideMut, where: JSON.stringify(window.__sideWhere || {}) });
  async function events(bot, page, n = 3) {
    for (let i = 0; i < n; i++) { await H.api("PATCH", `/api/bots/${bot.id}`, { effort: i % 2 ? "" : "low" }); await page.waitForTimeout(900); }
  }
  for (const size of ["phone", "desktop"]) {
    t("sidebar-patch", `a Bot event leaves the Bot rows, the place list, the tab bar and the footer tiles alone (${size})`, async ({ newPage }) => {
      const bot = await H.botByName("Do-it-all");
      const page = await newPage(size);
      await H.openApp(page);
      await H.openChat(page, "Do-it-all");
      await page.waitForTimeout(2500);
      const total = await page.evaluate(MARK);
      if (total < 8) throw new Error(`Expected a left bar with rows, got ${total}`);
      await events(bot, page);
      const r = await page.evaluate(KEPT);
      if (r.kept < total || r.mut) throw new Error(`A Bot event rebuilt the left bar: ${r.kept} of ${total} nodes kept, ${r.mut} nodes added or removed (${r.where})`);
    });
  }
  t("sidebar-patch", "the left bar still follows real changes: a new Bot, a new name, a deleted Bot, and the open page (laptop)", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    const count = () => page.evaluate(() => ({ n: document.querySelector("#sb-chats-label .eyebrow, .sb-label .eyebrow")?.dataset.n, all: document.getElementById("bots-all")?.getAttribute("aria-label"), rows: document.querySelectorAll("#bot-list > *, #primary-bot").length }));
    await page.waitForTimeout(2000);
    const c0 = await count();
    const stamp = Date.now() % 100000;
    const made = (await H.api("POST", "/api/bots", { name: `SidePatch${stamp}`, color: "#3f8f6b", shape: "bars" })).body;
    await page.waitForFunction((nm) => [...document.querySelectorAll("#bot-list .name, #bot-list .cell")].some((e) => e.textContent.includes(nm)) || document.getElementById("hidden-list")?.textContent.includes(nm), `SidePatch${stamp}`, { timeout: 15000 });
    const c1 = await count();
    if (c0.n === c1.n && c0.all === c1.all) throw new Error(`A new Bot did not change the counts: ${JSON.stringify(c0)} -> ${JSON.stringify(c1)}`);
    await H.api("PATCH", `/api/bots/${made.id}`, { name: `SideRen${stamp}` });
    await page.waitForFunction((nm) => document.querySelector("#sidebar")?.textContent.includes(nm), `SideRen${stamp}`, { timeout: 15000 });
    if (await page.evaluate((nm) => document.querySelector("#sidebar").textContent.includes(nm), `SidePatch${stamp}`)) throw new Error("The old name is still in the left bar after a rename");
    await H.api("DELETE", `/api/bots/${made.id}`);
    await page.waitForFunction((nm) => !document.querySelector("#sidebar")?.textContent.includes(nm), `SideRen${stamp}`, { timeout: 15000 });
    const c2 = await count();
    if (c2.all !== c0.all) throw new Error(`After deleting it the count is ${JSON.stringify(c2)}, expected ${JSON.stringify(c0)}`);
    // The open page is shown in the place list: pick Library, then go back to the chat.
    await page.click('#nav-main [data-view="library"]');
    await page.waitForFunction(() => document.querySelector('#nav-main [data-view="library"]')?.classList.contains("active"), null, { timeout: 8000 });
    await H.openChat(page, "Do-it-all");
    await page.waitForFunction(() => !document.querySelector('#nav-main [data-view="library"]')?.classList.contains("active"), null, { timeout: 8000 });
  });
  t("sidebar-patch", "a Group chat and a Huddle in the left bar are left alone by a Bot event, and follow the lead Bot's new colour (laptop)", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor") || (await H.api("POST", "/api/bots", { name: "Anchor" })).body;
    const scout = await H.botByName("Scout") || (await H.api("POST", "/api/bots", { name: "Scout" })).body;
    const stamp = Date.now() % 100000;
    const g = (await H.api("POST", "/api/groups", { name: `SideGc${stamp}`, lead: anchor.id, members: [anchor.id, scout.id] })).body;
    const h = (await H.api("POST", "/api/huddles", { name: `SideHd${stamp}`, lead: anchor.id, members: [anchor.id, scout.id] })).body;
    const page = await newPage("desktop");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await page.waitForFunction(([a, b]) => document.getElementById("gc-side")?.textContent.includes(a) && document.getElementById("hd-side")?.textContent.includes(b), [`SideGc${stamp}`, `SideHd${stamp}`], { timeout: 20000 });
    await page.waitForTimeout(1500);
    const rowsHtml = () => page.evaluate(() => [...document.querySelectorAll("#gc-side .room-row, #hd-side .room-row")].map((n) => n.outerHTML.replace(/\bfb\d+\b/g, "fb")));
    const marked = await page.evaluate(() => { const all = [...document.querySelectorAll("#gc-side, #hd-side, #gc-side *, #hd-side *")]; all.forEach((n) => { n.__sd = 1; }); window.__sdMut = 0; for (const id of ["gc-side", "hd-side"]) new MutationObserver((rs) => { for (const r of rs) if (r.type === "childList") window.__sdMut += r.addedNodes.length + r.removedNodes.length; }).observe(document.getElementById(id), { subtree: true, childList: true }); return all.length; });
    const before = await rowsHtml();
    if (before.length < 2) throw new Error(`Expected a Group chat row and a Huddle row, got ${before.length}`);
    await events(anchor, page);
    const keptNow = await page.evaluate(() => ({ kept: [...document.querySelectorAll("#gc-side *, #hd-side *")].filter((n) => n.__sd).length, mut: window.__sdMut }));
    if (keptNow.mut) throw new Error(`A Bot event rebuilt the Group chat or Huddle list: ${keptNow.mut} nodes added or removed`);
    // A real change to a Bot in the list shows in it.
    const was = anchor.color || "#4b6cb7";
    await H.api("PATCH", `/api/bots/${anchor.id}`, { color: was === "#b45f3b" ? "#3f8f6b" : "#b45f3b" });
    await page.waitForFunction((b) => JSON.stringify(b) !== JSON.stringify([...document.querySelectorAll("#gc-side .room-row, #hd-side .room-row")].map((n) => n.outerHTML.replace(/\bfb\d+\b/g, "fb"))), before, { timeout: 15000 });
    await H.api("PATCH", `/api/bots/${anchor.id}`, { color: was });
    await H.api("DELETE", `/api/groups/${g.id}`).catch(() => {});
    await H.api("DELETE", `/api/huddles/${h.id}`).catch(() => {});
  });
  t("sidebar-patch", "Spanish: a Bot event leaves the left bar alone and its words stay Spanish (phone)", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const page = await newPage("phone");
    await page.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await page.waitForTimeout(2500);
    const words = () => page.evaluate(() => document.getElementById("tabbar").textContent);
    const w0 = await words();
    if (/Today/.test(w0) || !/Hoy/.test(w0)) throw new Error(`The tab bar is not in Spanish: ${w0}`);
    const total = await page.evaluate(MARK);
    await events(bot, page);
    const r = await page.evaluate(KEPT);
    if (r.kept < total || r.mut) throw new Error(`In Spanish a Bot event rebuilt the left bar: ${r.kept} of ${total} kept, ${r.mut} nodes added or removed (${r.where})`);
    const w1 = await words();
    if (w1 !== w0) throw new Error(`The tab bar words changed: ${w0} -> ${w1}`);
  });
};
