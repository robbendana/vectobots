// The thin strip (laptop): Chats, Group chats, Huddles, Sprints as small icons, one section each, the newest three and a "+N" flyout for the rest.
module.exports = (t, H) => {
  const mine = [], tag = Date.now().toString(36).slice(-4);
  const setup = async () => {
    const bots = (await H.api("GET", "/api/bots")).body.map((b) => b.id);
    const make = async (path, body) => { const r = await H.api("POST", path, body); if (!r.ok) throw new Error(`${path}: ${r.status}`); mine.push([path, r.body.id]); return r.body.id; };
    for (let i = 0; i < 5; i++) await make("/api/groups", { name: `Rail group ${i + 1} ${tag}`, lead: bots[0], members: bots.slice(0, 2 + (i % 3)) });
    for (let i = 0; i < 3; i++) await make("/api/huddles", { name: `Rail huddle ${i + 1} ${tag}`, lead: bots[0], members: bots.slice(0, 3) });
    await make("/api/rooms", { name: `Rail sprint ${tag}`, goal: "Check the strip", members: bots.slice(0, 2), lead: bots[0], budgetUsd: 3 });
  };
  const cleanup = async () => {
    for (const [path, id] of mine.splice(0)) {
      if (path === "/api/rooms") { await H.api("PATCH", `/api/rooms/${id}`, { status: "done" }).catch(() => {}); await H.api("DELETE", `/api/rooms/${id}`).catch(() => {}); }
      else await H.api("PATCH", `${path}/${id}`, { status: "archived" }).catch(() => {});
    }
  };

  t("rail-rows", "thin strip: one logo per kind in order with its count, named, nothing clipped, the list opens the pick", async (ctx) => {
    try {
      await setup();
      const p = await ctx.newPage("laptop");
      await p.goto(H.BASE + "/");
      await p.locator("#menu-pin").waitFor({ timeout: 15000 });
      await p.click("#menu-pin");
      await p.locator(".app.rail").waitFor({ timeout: 3000 });
      await p.locator(".rail-lists .rl-kind").first().waitFor({ timeout: 8000 });
      const r = await p.evaluate(() => {
        const kinds = [...document.querySelectorAll(".rail-lists .rl-kind")].map((k) => ({ kind: k.dataset.kind, badge: k.querySelector(".rl-badge")?.textContent || "", label: k.getAttribute("aria-label") }));
        const bad = [];
        for (const e of document.querySelectorAll(".rail-lists .rl-kind")) {
          const b = e.getBoundingClientRect(), t = e.querySelector(".rl-tile").getBoundingClientRect(), g = e.querySelector(".rl-badge");
          if (b.width < 40 || b.height < 36 || t.width < 30) bad.push(`${e.dataset.kind} is ${Math.round(b.width)}x${Math.round(b.height)}`);
          if (g.scrollWidth > g.clientWidth + 1 || g.getBoundingClientRect().right > b.right + 1) bad.push(`${e.dataset.kind}: the count is clipped`);
          if (!(e.getAttribute("aria-label") || "").trim() || !e.dataset.name) bad.push(`${e.dataset.kind} has no name`);
        }
        const strip = document.querySelector(".rail-lists").getBoundingClientRect(), side = document.querySelector("#sidebar").getBoundingClientRect();
        if (strip.right > side.right + 1) bad.push("the icons run wider than the strip");
        const sc = document.querySelector(".sb-scroll"), foot = document.querySelector(".sb-foot").getBoundingClientRect();
        if (sc.getBoundingClientRect().bottom > foot.top + 1) bad.push("the scrolling list covers the bottom icon row");
        return { kinds, bad, oldVisible: !!document.querySelector(".sb-lower") && getComputedStyle(document.querySelector(".sb-lower")).display !== "none", labels: [...document.querySelectorAll(".rail-lists .rl-mark, .app.rail .rail-sep")].filter((e) => getComputedStyle(e).display !== "none").length };
      });
      if (r.bad.length) throw new Error(r.bad.join("; "));
      if (r.oldVisible) throw new Error("the old rows show in the thin strip");
      if (r.labels) throw new Error("the thin strip should have no section labels or lines");
      if (r.kinds.map((s) => s.kind).join() !== "group,huddle,sprint") throw new Error(`kinds are ${r.kinds.map((s) => s.kind)}, wanted group, huddle, sprint`);
      const count = async (path) => (await H.api("GET", path)).body.filter((x) => x.status !== "archived" && x.status !== "done").length;
      const want = [await count("/api/groups"), await count("/api/huddles"), await count("/api/rooms")];
      r.kinds.forEach((k, i) => { if (k.badge !== String(want[i])) throw new Error(`${k.kind}: the count says ${k.badge}, there are ${want[i]}`); });
      // the list: every Group chat, arrows move, Esc closes and gives the focus back, an outside click closes it, picking opens that chat
      const btn = p.locator('.rl-kind[data-kind="group"]');
      await btn.click();
      const fly = p.locator(".rl-fly");
      await fly.waitFor({ timeout: 2000 });
      if ((await fly.locator(".rl-fi").count()) !== want[0]) throw new Error("the list should hold every Group chat");
      if (!(await fly.locator(".rl-fh").count())) throw new Error("the list needs a small heading");
      if ((await btn.getAttribute("aria-expanded")) !== "true") throw new Error("the icon should say it is open");
      await p.keyboard.press("ArrowDown");
      if (!(await p.evaluate(() => document.activeElement.dataset.name))) throw new Error("ArrowDown should move to another row");
      await p.keyboard.press("Escape");
      if (await fly.count()) throw new Error("Esc should close the list");
      if (!(await btn.evaluate((e) => e === document.activeElement))) throw new Error("Esc should give the focus back to the icon");
      await btn.click();
      await fly.waitFor({ timeout: 2000 });
      await p.mouse.click(700, 300);
      if (await fly.count()) throw new Error("a click outside should close the list");
      await btn.click();
      const pick = fly.locator(".rl-fi").nth(1);
      const id = await pick.getAttribute("data-id");
      await pick.click();
      if (await fly.count()) throw new Error("picking should close the list");
      await p.waitForFunction((g) => location.hash.includes("view=group") && location.hash.includes(g), id, { timeout: 5000 });
      // The strip repaints a moment after the address changes: wait for the ring.
      await p.locator('.rl-kind[data-kind="group"].on').waitFor({ state: "attached", timeout: 4000 }).catch(() => { throw new Error("the open chat's kind should carry the ring"); });
      await p.closeAll();
    } finally { await cleanup(); }
  });
};
