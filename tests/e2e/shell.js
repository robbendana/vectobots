// The laptop shell (features/shell.js): the pin, the stacked places, drag handles on a side pane, and the live-call mark (without VectoCode).
module.exports = (t, H) => {
  const wait = (p, ms) => p.waitForTimeout(ms);

  t("shell", "the pin makes the menu thin and open again, the choice survives a reload, and VectoCode is removed", async (ctx) => {
    const p = await ctx.newPage("laptop");
    await p.goto(H.BASE + "/");
    await p.locator("#menu-pin").waitFor({ timeout: 15000 });
    if (await p.locator(".app.rail").count()) throw new Error("the menu should start open on a laptop");
    if (await p.locator("#code-row").count()) throw new Error("VectoCode (#code-row) should not appear in pure VectoBots");
    const first = await p.evaluate(() => document.querySelector("#nav-main")?.firstElementChild?.dataset?.view || document.querySelector("#nav-main button")?.textContent?.trim() || "");
    if (!first) throw new Error("expected a primary navigation row inside #nav-main");
    // Apps, Vault and Settings are one compact row of icons in the open menu; each is named by its tooltip and label.
    for (const w of ["Apps", "Vault", "Settings"]) {
      const tile = p.locator(`.foot-tile[aria-label="${w}"]`);
      if (!(await tile.isVisible()) || (await tile.getAttribute("title")) !== w) throw new Error(`${w} should be an icon in the open menu's bottom row, named by its tooltip`);
    }
    await p.click("#menu-pin");
    await p.locator(".app.rail").waitFor({ timeout: 3000 });
    await p.reload();
    await p.locator(".app.rail").waitFor({ timeout: 10000 });
    await p.click("#menu-pin");
    await p.waitForFunction(() => !document.querySelector(".app.rail"));
    await p.closeAll();
  });

  t("shell", "a call with an unknown or empty Bot id never freezes the page", async (ctx) => {
    const p = await ctx.newPage("laptop");
    await p.goto(H.BASE + "/");
    await p.locator("#menu-pin").waitFor({ timeout: 15000 });
    for (const botId of ["", "no-such-bot"]) {
      await p.evaluate((id) => MB.setCall({ botId: id, name: "Nobody", since: Date.now() }), botId);
      await wait(p, 1500);
      const alive = await Promise.race([p.evaluate(() => document.querySelector(".menu-call .mc-t").textContent), new Promise((r) => setTimeout(() => r(null), 4000))]);
      if (alive !== "Nobody") throw new Error(`the page stopped answering or the call row is wrong for botId "${botId}": ${alive}`);
      if (await p.locator(".cell.in-call").count()) throw new Error("no cell should be marked for an unknown Bot");
    }
    const id = await p.evaluate(() => document.querySelector(".cell[data-id]").dataset.id);
    await p.evaluate((b) => MB.setCall({ botId: b, name: "Anchor", since: Date.now() }), id);
    await p.locator(".cell.in-call").first().waitFor({ timeout: 3000 });
    await p.evaluate(() => MB.setCall(null));
    await wait(p, 300);
    if (await p.locator(".cell.in-call").count() || !(await p.locator(".menu-call").isHidden())) throw new Error("ending the call should clear the row and the dot");
    await p.closeAll();
  });

  t("shell", "a side pane has a drag handle: arrows resize it within 300 to 660 px and the width is kept", async (ctx) => {
    const p = await ctx.newPage("laptop");
    await p.goto(H.BASE + "/");
    await p.locator("#screen-btn").waitFor({ timeout: 15000 });
    await p.click("#screen-btn");
    p.errors.length = 0; // the server has no screen to show, so the picture request is answered "not found" (the panel says Screens are off)
    const grip = p.locator("#screen .pane-grip");
    await grip.waitFor({ timeout: 5000 });
    const width = () => p.evaluate(() => Math.round(document.getElementById("screen").getBoundingClientRect().width));
    await grip.focus();
    for (let i = 0; i < 40; i++) await p.keyboard.press("ArrowLeft");
    const big = await width();
    if (big > 662) throw new Error(`the pane went past 660: ${big}`);
    for (let i = 0; i < 60; i++) await p.keyboard.press("ArrowRight");
    const small = await width();
    if (small < 298) throw new Error(`the pane went under 300: ${small}`);
    await p.reload();
    await p.click("#screen-btn").catch(() => {});
    await p.locator("#screen").waitFor({ state: "visible", timeout: 5000 });
    await wait(p, 300);
    const kept = await width();
    if (Math.abs(kept - small) > 2) throw new Error(`the width should be kept: ${small} then ${kept}`);
    p.errors.length = 0;
    await p.closeAll();
  });

  t("shell", "the docked Screen never pushes the page wider: at 1280 and 1024, menu open and thin, default, widest and narrowest", async (ctx) => {
    const p = await ctx.newPage("laptop");
    for (const width of [1280, 1024]) for (const menu of ["open", "thin"]) {
      await p.setViewportSize({ width, height: 633 });
      await p.goto(H.BASE + "/");
      await p.evaluate((m) => { localStorage.setItem("vb-menu", m); localStorage.removeItem("vb-pane-screen"); }, menu);
      await p.reload();
      await p.locator("#screen-btn").waitFor({ timeout: 15000 });
      if (!(await p.locator("#screen").isVisible())) await p.click("#screen-btn");
      await p.locator("#screen .pane-grip").waitFor({ timeout: 5000 });
      p.errors.length = 0;
      const look = (what) => p.evaluate(({ what, width, menu }) => {
        const s = document.getElementById("screen").getBoundingClientRect(), c = document.querySelector(".chat").getBoundingClientRect();
        const x = document.getElementById("screen-close").getBoundingClientRect();
        const wide = document.documentElement.scrollWidth - innerWidth;
        const bad = [];
        if (wide > 1) bad.push(`the page is ${wide}px wider than the window`);
        if (x.right > innerWidth || x.left < 0) bad.push("the Screen's close button is outside the window");
        if (innerWidth - s.right > 14) bad.push(`a blank band of ${Math.round(innerWidth - s.right)}px to the right of the Screen`);
        if (c.width < 358) bad.push(`the chat is only ${Math.round(c.width)}px`);
        return bad.length ? `${width} ${menu} ${what}: ${bad.join("; ")}` : "";
      }, { what, width, menu });
      const found = [await look("default")];
      await p.locator("#screen .pane-grip").focus();
      await p.keyboard.press("End"); await wait(p, 200); found.push(await look("widest"));
      await p.keyboard.press("Home"); await wait(p, 200); found.push(await look("narrowest"));
      const bad = found.filter(Boolean);
      if (bad.length) throw new Error(bad.join(" | "));
    }
    p.errors.length = 0; // the server has no screen to show: the picture request is answered "not found"
    await p.closeAll();
  });

  t("shell", "the menu can be hidden: a 44 px strip keeps one Show button, the choice survives a reload, Show brings back the state before, no sideways scroll", async (ctx) => {
    const p = await ctx.newPage("laptop");
    await p.goto(H.BASE + "/");
    await p.evaluate(() => { localStorage.setItem("vb-menu", "thin"); });
    await p.reload();
    await p.locator("#menu-hide").waitFor({ state: "attached", timeout: 15000 });
    await p.locator(".app.rail").waitFor({ timeout: 5000 });
    await p.hover(".sidebar");
    await p.click("#menu-hide");
    await p.locator(".app.menu-hidden").waitFor({ timeout: 3000 });
    const look = await p.evaluate(() => ({ sb: getComputedStyle(document.getElementById("sidebar")).display, strip: Math.round(document.getElementById("menu-strip").getBoundingClientRect().width), wide: document.documentElement.scrollWidth - innerWidth, focus: document.activeElement.id }));
    if (look.sb !== "none") throw new Error("the menu should be gone");
    if (look.strip !== 44) throw new Error(`the strip should be 44 px, found ${look.strip}`);
    if (look.wide > 1) throw new Error(`the page is ${look.wide}px wider than the window`);
    if (look.focus !== "menu-show") throw new Error(`focus should move to the Show button, found ${look.focus}`);
    await p.reload();
    await p.locator(".app.menu-hidden").waitFor({ timeout: 10000 });
    await p.click("#menu-show");
    await p.locator(".app.rail").waitFor({ timeout: 3000 });
    if (await p.locator(".app.menu-hidden").count()) throw new Error("Show should bring the menu back");
    await p.click("#menu-pin");
    await p.waitForFunction(() => !document.querySelector(".app.rail"));
    await p.closeAll();
    const ph = await ctx.newPage("phone");
    await ph.goto(H.BASE + "/");
    await ph.evaluate(() => { localStorage.setItem("vb-menu", "hidden"); });
    await ph.reload();
    await ph.locator("#mb-nav").waitFor({ state: "visible", timeout: 15000 });
    if (await ph.locator("#code-row").count()) throw new Error("VectoCode (#code-row) should stay absent on phone");
    if (await ph.locator(".menu-strip").isVisible()) throw new Error("a phone never hides its menu");
    await ph.closeAll();
  });

  t("shell", "a hidden menu still shows a live call (phone tile under Show) and that something needs you (a dot on Show); the hide handle is always seen, flat, 18 x 40, with the panel icon, and the header has no second hide button", async (ctx) => {
    const p = await ctx.newPage("laptop");
    await p.goto(H.BASE + "/");
    await p.evaluate(() => { localStorage.setItem("vb-menu", "open"); });
    await p.reload();
    await p.locator("#menu-hide").waitFor({ state: "attached", timeout: 15000 });
    // the hide tab: beside the menu, not on a row; the same icon as Show
    const tab = await p.evaluate(() => { const t = document.getElementById("menu-hide").getBoundingClientRect(), s = document.getElementById("sidebar").getBoundingClientRect(); return { w: Math.round(t.width), h: Math.round(t.height), over: Math.round(s.right - t.left), same: document.getElementById("menu-hide").innerHTML === document.getElementById("menu-show").innerHTML.replace(/<span class="show-dot"[^>]*><\/span>/, "") }; });
    if (tab.w < 18 || tab.h < 40) throw new Error(`the hide handle should be at least 18 x 40, found ${tab.w} x ${tab.h}`);
    if (tab.over > 12) throw new Error(`the hide handle lies ${tab.over}px on the menu's rows; it belongs on the seam`);
    const flat = await p.evaluate(() => { const c = getComputedStyle(document.getElementById("menu-hide")); return { op: c.opacity, bg: c.backgroundColor }; });
    if (flat.op !== "1") throw new Error("the hide handle must be seen without hovering the menu");
    if (flat.bg !== "rgba(0, 0, 0, 0)") throw new Error(`the hide handle must have no tile, found ${flat.bg}`);
    if (await p.locator("#menu-hide-head").count()) throw new Error("the header must not carry a second hide button");
    if (!tab.same) throw new Error("the hide tab and the Show button should use the same panel icon");
    await p.click("#menu-hide");
    await p.locator(".app.menu-hidden").waitFor({ timeout: 3000 });
    // a live call: the phone tile
    const id = (await H.botByName("Anchor")).id;
    if (await p.locator("#strip-call").isVisible()) throw new Error("no call, no tile");
    await p.evaluate((b) => MB.setCall({ botId: b, name: "Anchor", since: Date.now() }), id);
    await p.locator("#strip-call").waitFor({ state: "visible", timeout: 3000 });
    const box = await p.locator("#strip-call").boundingBox();
    if (Math.round(box.width) < 44 || Math.round(box.height) < 44) throw new Error(`the call tile should be 44 x 44, found ${box.width} x ${box.height}`);
    if (!(await p.locator("#strip-call").getAttribute("aria-label"))) throw new Error("the call tile needs a spoken name");
    await p.evaluate(() => MB.setCall(null));
    await p.locator("#strip-call").waitFor({ state: "hidden", timeout: 3000 });
    // something waits: a dot on Show
    await p.evaluate(() => { document.querySelectorAll("#mb-nav .mb-nav-badge").forEach((b) => b.remove()); document.querySelectorAll(".cell.s-needs, .cell.s-failed").forEach((c) => c.classList.remove("s-needs", "s-failed")); });
    await p.waitForFunction(() => !document.getElementById("menu-show").classList.contains("has-need"), null, { timeout: 3000 });
    await p.evaluate(() => { const c = document.querySelector("#wall-box .cell[data-id]"); if (c) c.classList.add("s-needs"); });
    await p.waitForFunction(() => document.getElementById("menu-show").classList.contains("has-need") && /needs you/.test(document.getElementById("menu-show").getAttribute("aria-label")), null, { timeout: 3000 });
    await p.closeAll();
  });

  t("shell", "the call row has the face, the name whole, the time, Mute and Hang up (laptop and phone), and the buttons reach the call", async (ctx) => {
    for (const size of ["laptop", "phone"]) {
      const p = await ctx.newPage(size);
      await p.goto(H.BASE + "/");
      await p.locator("#menu-pin, #mb-nav").first().waitFor({ state: "attached", timeout: 15000 });
      const id = (await H.botByName("Anchor")).id;
      const sel = size === "laptop" ? ".menu-call" : ".phone-call";
      await p.waitForFunction(() => MB.bots().length > 0, null, { timeout: 15000 }); // the face needs the Bot list
      await p.evaluate((b) => { window.__c = { mute: 0, end: 0 }; MB.callMute = () => { window.__c.mute++; }; MB.callEnd = () => { window.__c.end++; }; MB.setCall({ botId: b, name: "Anchor", since: Date.now() - 5000, muted: false }); }, id);
      await p.locator(sel).waitFor({ state: "visible", timeout: 3000 });
      const info = await p.evaluate((sel) => {
        const q = document.querySelector(sel), t = q.querySelector(".mc-t");
        return { name: t.textContent, cut: t.scrollWidth > t.clientWidth, face: !!q.querySelector(".mc-face svg, .mc-face img, .mc-face *"), time: q.querySelector(".mc-time").textContent, btns: [...q.querySelectorAll(".mc-b")].map((b) => { const r = b.getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)]; }) };
      }, sel);
      if (info.name !== "Anchor" || info.cut) throw new Error(`${size}: the name should show whole, found "${info.name}" cut=${info.cut}`);
      if (!info.face) throw new Error(`${size}: the call row should show the Bot's face`);
      if (!/^\d+:\d\d$/.test(info.time)) throw new Error(`${size}: the time looks wrong: ${info.time}`);
      const need = size === "laptop" ? [40, 44] : [48, 48];
      if (info.btns.length !== 2 || info.btns.some(([w, h]) => w < need[0] || h < need[1])) throw new Error(`${size}: Mute and Hang up should be at least ${need.join(" x ")}, found ${JSON.stringify(info.btns)}`);
      await p.click(`${sel} .mc-mute`);
      await p.click(`${sel} .mc-end`);
      const n = await p.evaluate(() => window.__c);
      if (n.mute !== 1 || n.end !== 1) throw new Error(`${size}: Mute and Hang up should each reach the call once: ${JSON.stringify(n)}`);
      await p.evaluate(() => MB.setCall({ botId: "x", name: "Anchor", since: Date.now(), muted: true }));
      if ((await p.locator(`${sel} .mc-mute`).getAttribute("aria-pressed")) !== "true") throw new Error(`${size}: a muted call should show Mute pressed`);
      await p.closeAll();
    }
  });

  t("shell", "the phone shows the Bots page cleanly and the Return bar for a call", async (ctx) => {
    const p = await ctx.newPage("phone");
    await p.goto(H.BASE + "/");
    await p.locator("#mb-nav").waitFor({ state: "visible", timeout: 15000 });
    if (await p.locator("#code-row").count()) throw new Error("VectoCode (#code-row) should stay absent on phone Bots page");
    const id = (await H.botByName("Anchor")).id;
    await p.evaluate((b) => MB.setCall({ botId: b, name: "Anchor", since: Date.now() }), id);
    await p.locator(".phone-call").waitFor({ state: "visible", timeout: 3000 });
    if (await p.locator(".menu-pin").isVisible()) throw new Error("the pin is a laptop control");
    await p.closeAll();
  });
};
