// Whiteboard: a third kind of board. A Bot publishes a scene (botctl artifact publish --kind whiteboard), the kit draws it in the
// sandboxed frame, pins stay on their spot on any screen, and the owner can Edit, Save (a new version, "Edited by you") or Cancel.
// Set E2E_WB_SHOTS=<dir> to also write the review pictures (screen-412|1280-light|dark[-larger].png).
// Set WB_SHIM=1 only while the server does not yet list features/whiteboard.js in WEB_FILES: the browser then loads those two files from disk.
const fs = require("fs");
const path = require("path");

module.exports = (t, H) => {
  const SHOTS = process.env.E2E_WB_SHOTS || "";
  const SCENE = {
    v: 1, dir: "down",
    nodes: [
      { id: "ask", type: "box", text: "Someone asks about coaching" },
      { id: "call", type: "box", text: "Free 20 minute call" },
      { id: "fit", type: "diamond", text: "Is it a good fit?" },
      { id: "offer", type: "box", text: "Send the 3 month offer", status: "waiting" },
      { id: "refer", type: "box", text: "Suggest another coach", status: "done" },
      { id: "sign", type: "box", text: "Client signs and pays" },
      { id: "note", type: "note", text: "Reply to every ask within 1 day" },
    ],
    edges: [{ from: "ask", to: "call" }, { from: "call", to: "fit" }, { from: "fit", to: "offer", text: "yes" }, { from: "fit", to: "refer", text: "no" }, { from: "offer", to: "sign" }],
  };
  const SIZE = { phone: { width: 412, height: 915 }, laptop: { width: 1280, height: 633 } };

  async function open(ctx, size, { theme = "light", text = "mockup" } = {}) {
    const extra = { viewport: SIZE[size], hasTouch: size === "phone", isMobile: size === "phone" };
    const p = await ctx.newPage(size === "phone" ? "phone" : "laptop", extra);
    p.size = size;
    await p.context().addInitScript(([th, tx]) => { try { localStorage.setItem("mb-theme", th); localStorage.setItem("mb-text-size", tx); } catch { /* none */ } }, [theme, text]);
    if (process.env.WB_SHIM) await p.context().route(/\/features\/whiteboard\.(js|css)$/, (r) => { const f = r.request().url().split("/").pop(); r.fulfill({ path: path.join(H.ROOT, "web", "features", f), contentType: f.endsWith("js") ? "text/javascript" : "text/css" }); });
    return p;
  }
  const art = async (id) => (await H.api("GET", `/api/artifacts/${id}`)).body;
  const fr = (p) => p.frameLocator("#rv-iframe");
  const noSideScroll = (p) => p.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1);
  async function publish(bot, title, scene = SCENE, extra = "") {
    const local = `e2e-wb-${Date.now()}-${Math.round(Math.random() * 1e6)}.json`;
    fs.mkdirSync(path.join(H.ROOT, "target", "e2e-tmp"), { recursive: true });
    const src = path.join(H.ROOT, "target", "e2e-tmp", local);
    fs.writeFileSync(src, JSON.stringify(scene));
    await H.sendViaApi(bot.id, `!sh cp "${src}" ./${local} && botctl artifact publish --kind whiteboard --file ./${local} --title "${title}"${extra}`);
    return H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title), { timeout: 30000, what: `artifact ${title}` });
  }
  const idle = (bot) => H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });
  async function openBoard(p, id) {
    await H.openApp(p, `view=review&a=${id}`);
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    await fr(p).locator("[data-node]").first().waitFor({ timeout: 10000 });
    await p.waitForTimeout(500); // the arrows draw in once (about 300 ms)
  }
  // The centre of a shape inside the frame, as a share of the frame (what a pin stores).
  async function share(p, id) {
    const n = await fr(p).locator(`[data-node="${id}"] .wbs`).boundingBox(), f = await p.locator("#rv-frame").boundingBox();
    return { x: (n.x + n.width / 2 - f.x) / f.width, y: (n.y + n.height / 2 - f.y) / f.height, box: n };
  }
  // A shape's box in edit mode: the toolbar is inside the frame and the drawing scrolls under it, so bring the shape into view first.
  async function nbox(p, id) {
    for (let i = 0; ; i++) {
      try {
        const g = fr(p).locator(`[data-node="${id}"] .wbs`);
        await g.evaluate((el) => el.scrollIntoView({ block: "center", inline: "center" }));
        await p.waitForTimeout(80);
        return await fr(p).locator(`[data-node="${id}"] .wbs`).boundingBox();
      } catch (e) { if (i > 3) throw e; await p.waitForTimeout(150); }
    }
  }
  async function cornersOk(p, scope) {
    const bad = await scope.evaluate(() => [...document.querySelectorAll(".mk button, #mk-sheet button, .bv button, .bv select, .bv [role=button], .wbtb button")].filter((b) => b.offsetParent).map((b) => {
      if (b.matches(".mk-tile, .mk-item")) return null; // cards: 12px by the style
      const c = getComputedStyle(b); return ["TopLeft", "TopRight", "BottomLeft", "BottomRight"].map((k) => parseFloat(c[`border${k}Radius`]) || 0).reduce((m, v) => Math.max(m, v), 0) > 8 ? (b.className || b.tagName) : null;
    }).filter(Boolean));
    if (bad.length) throw new Error(`these buttons have a corner above 8px: ${bad.join(", ")}`);
  }
  async function shot(p, name, theme, text) {
    if (!SHOTS) return;
    fs.mkdirSync(SHOTS, { recursive: true });
    await p.evaluate(() => Promise.race([Promise.all(document.getAnimations().filter((a) => a.effect && a.effect.getTiming().iterations !== Infinity).map((a) => a.finished.catch(() => {}))), new Promise((r) => setTimeout(r, 2500))])).catch(() => {});
    await p.waitForTimeout(350);
    await p.screenshot({ path: path.join(SHOTS, `${name}-${p.size === "phone" ? 412 : 1280}-${theme}${text === "larger" ? "-larger" : ""}.png`) });
  }

  t("whiteboard", "the app serves the two Whiteboard files", async () => {
    for (const f of ["features/whiteboard.js", "features/whiteboard.css"]) {
      const r = await fetch(`${H.BASE}/${f}`, { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
      if (!r.ok && !process.env.WB_SHIM) throw new Error(`${f} is not served: add it to WEB_FILES in server/src/main.rs`);
    }
    const k = await fetch(`${H.BASE}/kit/whiteboard-1.js`);
    if (!k.ok) throw new Error("the kit /kit/whiteboard-1.js is not served");
  });

  t("whiteboard", "Boards: the Whiteboard tile, the filter, the sheet and a board's picture (phone and laptop)", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const title = `E2E whiteboard ${Date.now()}`;
    const a = await publish(bot, title);
    await idle(bot);
    for (const size of ["phone", "laptop"]) {
      const p = await open(ctx, size);
      await H.openApp(p, "view=make");
      const tiles = await p.locator(".mk-tile").evaluateAll((els) => els.map((e) => e.querySelector("b").textContent));
      if (tiles.join("|") !== "Design|Dashboard|Whiteboard") throw new Error(`New board should offer three tiles (Design is the canvas): ${tiles.join(", ")}`);
      const chips = await p.locator(".mk-chips button").evaluateAll((els) => els.map((e) => e.getAttribute("aria-label"))); // icons: the names are the labels
      if (chips.join("|") !== "All|Design|Dashboard|Whiteboard") throw new Error(`the filter should be All, Design, Dashboard, Whiteboard: ${chips.join(", ")}`);
      const card = p.locator(".mk-item", { hasText: title });
      await card.waitFor({ timeout: 10000 });
      await card.locator(".wb-thumb svg.wb-mini").waitFor({ timeout: 10000 }); // the small diagram, drawn by the kit
      if (!/Whiteboard/.test(await card.locator(".mk-meta").innerText()) && size === "laptop") throw new Error("the card should say Whiteboard");
      await p.locator('.mk-chips [data-mk-type="whiteboard"]').click();
      if (!(await p.locator(".mk-item", { hasText: title }).count())) throw new Error("the Whiteboard filter should keep a whiteboard");
      await p.locator('.mk-chips [data-mk-type="design"]').click();
      if (await p.locator(".mk-item", { hasText: title }).count()) throw new Error("the Design filter should hide a whiteboard");
      await p.locator('.mk-chips [data-mk-type="all"]').click();
      // The sheet: its own heading, no "keeps itself fresh", the request names the commands.
      await p.locator('[data-mk-new="whiteboard"]').click();
      await p.locator("#mk-h", { hasText: "New whiteboard" }).waitFor({ timeout: 5000 });
      if (await p.locator("#mk-sheet .mk-fresh").count()) throw new Error("a whiteboard has no refresh row");
      const before = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
      await p.fill("#mk-what", "My client journey");
      await p.locator('[data-mk-bot]', { hasText: "Do-it-all" }).click();
      // The Bot's own version of the request (the commands) is never sent back to the page, so it is read from what the page sends.
      const sentBody = new Promise((res) => p.on("request", (rq) => { if (rq.method() === "POST" && /\/api\/bots\/[^/]+\/messages$/.test(rq.url())) res(JSON.parse(rq.postData() || "{}")); }));
      await p.click("[data-mk-make]");
      const msg = await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.id > before && m.role === "user" && /Draw me a whiteboard: My client journey/.test(m.text)), { timeout: 15000, what: "the request to the Bot" });
      const forBot = (await sentBody).forBot || "";
      if (!/botctl artifact guide whiteboard/.test(forBot) || !/--kind whiteboard/.test(forBot)) throw new Error(`the request should name the commands: ${forBot}`);
      await idle(bot);
      if (!(await noSideScroll(p))) throw new Error(`${size}: Boards scrolls sideways`);
      await cornersOk(p, p.locator("body"));
    }
    await H.api("DELETE", `/api/artifacts/${a.id}`);
  });

  t("whiteboard", "view: the diagram fits the frame, one view, light and dark, no side scroll, arrows and words drawn", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E wb view ${Date.now()}`);
    await idle(bot);
    for (const [size, theme, text] of [["phone", "light", "mockup"], ["phone", "dark", "larger"], ["laptop", "light", "mockup"], ["laptop", "dark", "larger"]]) {
      const p = await open(ctx, size, { theme, text });
      await openBoard(p, a.id);
      if ((await fr(p).locator("[data-node]").count()) !== 7) throw new Error("seven shapes should be drawn");
      if ((await fr(p).locator(".wbe").count()) !== 5) throw new Error("five arrows should be drawn");
      const labels = await fr(p).locator(".wbt").evaluateAll((ts) => ts.map((x) => x.textContent));
      if (!labels.some((l) => /Someone asks about\s*coaching/.test(l))) throw new Error(`the words should be drawn: ${labels.join(" | ")}`);
      if (!/Waiting/.test(await fr(p).locator(".wbst").first().textContent())) throw new Error("a status shows as a small word");
      if (await p.locator('.bv-top [data-mode]').count()) throw new Error("a whiteboard has no Desktop or Phone choice");
      // The frame is the drawing: as wide as the room allows (up to 1.25 times its size) and no taller than the drawing.
      const f = await p.locator("#rv-frame").boundingBox(), s = await p.locator(".bv-stage").boundingBox();
      if (f.width > s.width + 1) throw new Error(`the frame is wider than the room: ${f.width} > ${s.width}`);
      const svg = await fr(p).locator(".wbsvg").boundingBox();
      if (Math.abs(svg.height - f.height) > 3) throw new Error(`the frame should be as tall as the drawing: ${f.height} vs ${svg.height}`);
      const bg = await fr(p).locator("body").evaluate((b) => getComputedStyle(b).backgroundColor);
      const dark = theme === "dark";
      if (dark !== (parseInt(bg.match(/\d+/)[0], 10) < 80)) throw new Error(`the board should be ${theme}: ${bg}`);
      if (!(await noSideScroll(p))) throw new Error(`${size}: the board screen scrolls sideways`);
      await cornersOk(p, p.locator("body"));
    }
  });

  t("whiteboard", "a pin lands on the box you tapped and stays on it on both screens", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E wb pin ${Date.now()}`);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await openBoard(p, a.id);
    const want = await share(p, "fit");
    await p.locator(".bv-crow [data-cmt]").click();
    const box = await p.locator("#rv-pins").boundingBox();
    await p.locator("#rv-pins").click({ position: { x: box.width * want.x, y: box.height * want.y } });
    await p.locator("#rv-pintext").fill("Say what a good fit means");
    await p.click("[data-pok]");
    await p.locator(".bv-crow [data-bvsend]").click();
    const c = await H.waitFor(async () => ((await H.api("GET", `/api/artifacts/${a.id}/comments`)).body || [])[0], { what: "the saved comment" });
    if (Math.abs(c.x - want.x) > 0.02 || Math.abs(c.y - want.y) > 0.02) throw new Error(`the pin is not on the diamond: ${c.x},${c.y} vs ${want.x},${want.y}`);
    // The same pin on a phone is still over the same box.
    const q = await open(ctx, "phone");
    await openBoard(q, a.id);
    await q.locator(".rv-pin").first().waitFor({ timeout: 10000 });
    const pin = await q.locator(".rv-pin").first().boundingBox(), n = (await share(q, "fit")).box;
    // a pin's point is its lower left corner
    const tipX = pin.x, tipY = pin.y + pin.height;
    if (Math.abs(tipX - (n.x + n.width / 2)) > 6 || Math.abs(tipY - (n.y + n.height / 2)) > 6) throw new Error(`on a phone the pin moved off the diamond: pin ${tipX},${tipY} box ${n.x + n.width / 2},${n.y + n.height / 2}`);
    await q.locator(".rv-pin").first().click();
    await q.locator("#rv-comments, .bv-panel").first().waitFor({ state: "visible", timeout: 5000 });
    const pd = await open(ctx, "laptop", { theme: "dark", text: "larger" });
    await openBoard(pd, a.id);
    await pd.locator(".rv-pin").first().click();
    const qd = await open(ctx, "phone", { theme: "dark", text: "larger" });
    await openBoard(qd, a.id);
    await qd.locator(".rv-pin").first().click();
  });

  t("whiteboard", "Edit: move, rename, add a box and an arrow, Undo; Save makes version 2 'Edited by you'; Cancel drops", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const title = `E2E wb edit ${Date.now()}`;
    const a = await publish(bot, title);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await openBoard(p, a.id);
    const editBtn = p.locator('[data-wb="edit"]');
    if (!(await editBtn.isVisible())) throw new Error("the bar should have an Edit button");
    if ((await editBtn.getAttribute("class")).includes("primary")) throw new Error("Edit is never the main button");
    // Edit, then Cancel: nothing changes.
    await editBtn.click();
    await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
    for (const w of ["Box", "Note", "Text", "Arrow", "Delete", "Undo"]) if (!(await fr(p).locator(".wbb", { hasText: new RegExp(`^${w}$`) }).count())) throw new Error(`the toolbar lacks ${w}`);
    if (!(await p.locator('[data-wb="save"]').isVisible()) || !(await p.locator('[data-wb="cancel"]').isVisible())) throw new Error("while editing the bar shows Save and Cancel");
    if (!(await p.locator('[data-wb="save"]').getAttribute("class")).includes("primary")) throw new Error("Save is the one main button while editing");
    if (await p.locator('.bv-decide [data-act="approve"]').isVisible()) throw new Error("Approve is hidden while editing (not shown disabled)");
    if (await p.locator(".rv-pin").count()) throw new Error("the pins hide while editing");
    await cornersOk(p, fr(p).locator("body"));
    // Move a box (drag), then Undo puts it back.
    const before = await nbox(p, "call");
    await p.mouse.move(before.x + before.width / 2, before.y + before.height / 2); await p.mouse.down(); await p.mouse.move(before.x + before.width / 2 + 60, before.y + before.height / 2 + 6, { steps: 6 }); await p.mouse.up();
    const moved = await nbox(p, "call");
    if (Math.abs(moved.x - before.x) < 20) throw new Error("the box did not move");
    if (!(await p.locator('[data-wb="save"]').isEnabled())) { await p.waitForTimeout(300); }
    await fr(p).locator(".wbb", { hasText: /^Undo$/ }).click();
    const back = await nbox(p, "call");
    if (Math.abs(back.x - before.x) > 2) throw new Error("Undo should put the box back");
    await p.locator('[data-wb="cancel"]').click();
    await fr(p).locator(".wbtb").waitFor({ state: "hidden", timeout: 5000 });
    if ((await art(a.id)).currentVersion !== 1) throw new Error("Cancel must not save");
    // Edit again: move, retype (double tap), add a Box, join it with an Arrow, Save.
    await p.locator('[data-wb="edit"]').click();
    await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
    const b2 = await nbox(p, "call");
    await p.mouse.move(b2.x + b2.width / 2, b2.y + b2.height / 2); await p.mouse.down(); await p.mouse.move(b2.x + b2.width / 2 + 40, b2.y + b2.height / 2, { steps: 5 }); await p.mouse.up();
    const b3 = await nbox(p, "refer");
    await p.mouse.dblclick(b3.x + b3.width / 2, b3.y + b3.height / 2);
    await fr(p).locator(".wbin").waitFor({ timeout: 5000 });
    await p.keyboard.press("Control+A"); await p.keyboard.type("Refer to a friend"); await p.keyboard.press("Enter");
    await fr(p).locator(".wbb", { hasText: /^Box$/ }).click();
    const nb = await nbox(p, "n1");
    await fr(p).locator(".wbb", { hasText: /^Arrow$/ }).click();
    await p.mouse.click(nb.x + nb.width / 2, nb.y + nb.height / 2);
    const sg = await nbox(p, "sign");
    await p.mouse.click(sg.x + sg.width / 2, sg.y + sg.height / 2);
    await H.waitFor(async () => (await fr(p).locator(".wbe").count()) === 6, { what: "the new arrow" });
    await p.locator('[data-wb="save"]').click();
    await H.waitFor(async () => (await art(a.id)).currentVersion === 2, { timeout: 15000, what: "version 2" });
    const v2 = await art(a.id);
    if (v2.status !== "pending") throw new Error(`a saved edit waits for a verdict, not approval: ${v2.status}`);
    if (!/Edited by you/.test(v2.versions.find((v) => v.version === 2).note || "")) throw new Error("the note should say Edited by you");
    const sc = (await H.api("GET", `/api/artifacts/${a.id}/whiteboard`)).body.scene;
    if (!sc.nodes.some((n) => n.text === "Refer to a friend") || sc.nodes.length !== 8 || sc.edges.length !== 6) throw new Error(`the saved scene is not what was edited: ${JSON.stringify(sc).slice(0, 300)}`);
    if (!sc.nodes.every((n) => [n.x, n.y, n.w, n.h].every(Number.isFinite))) throw new Error("saving writes every x, y, w and h");
    await H.waitFor(async () => (await H.messages(bot.id)).some((m) => m.text === `You edited '${title}'.`), { timeout: 15000, what: "the line in the Bot's chat" });
    await p.locator("[data-wb=edit]").waitFor({ timeout: 10000 });
    if (await p.locator(".wbtb").count()) throw new Error("back to the view after Save");
    // The Bot reads it.
    const out = H.botctl(bot.id, "artifact", "scene", String(a.id));
    if (out.code !== 0 || !/Refer to a friend/.test(out.out)) throw new Error(`the Bot should read the newest scene: ${out.out}`);
  });

  t("whiteboard", "Edit on a phone: touch drag, big targets, nothing cut off", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E wb phone ${Date.now()}`);
    await idle(bot);
    for (const [theme, text] of [["light", "mockup"], ["dark", "larger"]]) {
      const p = await open(ctx, "phone", { theme, text });
      await openBoard(p, a.id);
      await p.locator('[data-wb="edit"]').click();
      await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
      await p.waitForTimeout(300);
      // The bar and the frame fit the screen; every toolbar button is at least 36px tall with a 44px tap area.
      if (!(await noSideScroll(p))) throw new Error("editing scrolls sideways on a phone");
      const hs = await fr(p).locator(".wbb").evaluateAll((bs) => bs.map((b) => Math.round(b.getBoundingClientRect().height)));
      if (hs.some((h) => h < 32)) throw new Error(`toolbar buttons are too small: ${hs.join(", ")}`);
      const hit = await fr(p).locator(".wbn .wbhit").evaluateAll((rs) => rs.map((r) => { const b = r.getBoundingClientRect(); return Math.min(b.width, b.height); }));
      if (hit.some((h) => h < 43)) throw new Error(`a shape has a target under 44px: ${Math.min(...hit)}`);
      const cl = await p.locator("#rv-frame").boundingBox(), vw = await p.evaluate(() => innerWidth);
      if (cl.x < -1 || cl.x + cl.width > vw + 1) throw new Error("the frame runs off the screen");
      await cornersOk(p, fr(p).locator("body"));
      await p.locator('[data-wb="cancel"]').click();
    }
  });

  // The pictures for review: five screens, two sizes, light and dark, Normal and Larger text. Only when E2E_WB_SHOTS is set.
  t("whiteboard", "pictures of the five screens (E2E_WB_SHOTS)", async (ctx) => {
    if (!SHOTS) return H.skip("E2E_WB_SHOTS is not set");
    const bot = await H.botByName("Do-it-all");
    for (const old of ((await H.api("GET", "/api/artifacts")).body || []).filter((x) => x.type === "whiteboard")) await H.api("DELETE", `/api/artifacts/${old.id}`); // a clean grid (this is the throwaway test server)
    const a = await publish(bot, "Client journey");
    await idle(bot);
    let pinned = false;
    for (const size of ["phone", "laptop"]) for (const theme of ["light", "dark"]) for (const text of ["mockup", "larger"]) {
      const p = await open(ctx, size, { theme, text });
      await H.openApp(p, "view=make");
      await p.locator(".mk-item .wb-thumb svg.wb-mini").first().waitFor({ timeout: 10000 });
      await shot(p, "boards", theme, text);
      await p.locator('[data-mk-new="whiteboard"]').click();
      await p.locator("#mk-h").waitFor({ timeout: 5000 });
      await p.fill("#mk-what", "My client journey, from the first question to a signed offer");
      await shot(p, "sheet", theme, text);
      await p.keyboard.press("Escape");
      await openBoard(p, a.id);
      if (!pinned) { const w = await share(p, "fit"); await H.api("POST", `/api/artifacts/${a.id}/comments`, { version: 1, view: "desktop", comments: [{ x: w.x, y: w.y, text: "Say what a good fit means" }] }); pinned = true; await openBoard(p, a.id); }
      await shot(p, "view", theme, text);
      await p.locator(".rv-pin").first().click();
      await p.locator(".bv-panel").waitFor({ state: "visible", timeout: 5000 });
      await shot(p, "pin", theme, text);
      await openBoard(p, a.id);
      if ((await p.locator(".bv-cbtn").getAttribute("aria-expanded")) === "true") await p.locator(".bv-cbtn").click();
      await p.locator('[data-wb="edit"]').click();
      await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
      const b = await nbox(p, "offer");
      await p.mouse.move(b.x + b.width / 2, b.y + b.height / 2); await p.mouse.down(); await p.mouse.move(b.x + b.width / 2 + 14, b.y + b.height / 2 + 4, { steps: 4 }); await p.mouse.up();
      await p.waitForTimeout(200);
      await shot(p, "edit", theme, text);
    }
  });

  t("whiteboard", "a newer version while editing: Save asks once (Keep mine / Drop mine)", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const title = `E2E wb clash ${Date.now()}`;
    const a = await publish(bot, title);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await openBoard(p, a.id);
    await p.locator('[data-wb="edit"]').click();
    await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
    await fr(p).locator(".wbb", { hasText: /^Note$/ }).click();
    await H.waitFor(async () => p.locator('[data-wb="save"]').isEnabled(), { what: "Save to wake up" });
    // The Bot publishes version 2 while the owner edits.
    const next = { ...SCENE, nodes: [...SCENE.nodes, { id: "extra", type: "box", text: "Bot's new box" }] };
    const local = `e2e-wb-${Date.now()}.json`, src = path.join(H.ROOT, "target", "e2e-tmp", local);
    fs.writeFileSync(src, JSON.stringify(next));
    await H.sendViaApi(bot.id, `!sh cp "${src}" ./${local} && botctl artifact publish --kind whiteboard --file ./${local} --id ${a.id}`);
    await H.waitFor(async () => (await art(a.id)).currentVersion === 2, { timeout: 30000, what: "the Bot's version 2" });
    await idle(bot);
    await p.locator('[data-wb="save"]').click();
    const d = p.locator(".k-dialog");
    await d.waitFor({ timeout: 8000 });
    if (!(await d.locator("button", { hasText: "Keep mine as the newest" }).count()) || !(await d.locator("button", { hasText: "Drop mine" }).count())) throw new Error("the dialog should offer Keep mine as the newest / Drop mine");
    await d.locator("button", { hasText: "Keep mine as the newest" }).click();
    await H.waitFor(async () => (await art(a.id)).currentVersion === 3, { timeout: 15000, what: "version 3 (mine, kept)" });
    // And Drop mine: edit again, clash again, drop.
    await p.locator('[data-wb="edit"]').click();
    await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
    await fr(p).locator(".wbb", { hasText: /^Text$/ }).click();
    next.nodes.push({ id: "extra2", type: "box", text: "Again" });
    fs.writeFileSync(src, JSON.stringify(next));
    await H.sendViaApi(bot.id, `!sh cp "${src}" ./${local} && botctl artifact publish --kind whiteboard --file ./${local} --id ${a.id}`);
    await H.waitFor(async () => (await art(a.id)).currentVersion === 4, { timeout: 30000, what: "the Bot's version 4" });
    await idle(bot);
    await p.locator('[data-wb="save"]').click();
    await d.waitFor({ timeout: 8000 });
    await d.locator("button", { hasText: "Drop mine" }).click();
    await p.waitForTimeout(800);
    if ((await art(a.id)).currentVersion !== 4) throw new Error("Drop mine must not save");
    await p.locator('[data-wb="edit"]').waitFor({ timeout: 10000 });
    p.errors = p.errors.filter((e) => !/status of 409/.test(e)); // the two clashes above are the point of this check
  });

  // ---- the review fixes (Opus review a44c0f2) ------------------------------------------------------------------------------------
  const BEARER = { noAuth: true, headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } };
  const NOAUTH = { noAuth: true };
  async function publishHtml(bot, title, html, extra = "--kind design") {
    const local = `e2e-wb-${Date.now()}-${Math.round(Math.random() * 1e6)}.html`;
    fs.mkdirSync(path.join(H.ROOT, "target", "e2e-tmp"), { recursive: true });
    const src = path.join(H.ROOT, "target", "e2e-tmp", local);
    fs.writeFileSync(src, html);
    await H.sendViaApi(bot.id, `!sh cp "${src}" ./${local} && botctl artifact publish ${extra} --file ./${local} --title "${title}"`);
    return H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title), { timeout: 30000, what: `artifact ${title}` });
  }
  const dialogOf = (p) => p.locator(".k-dialog");

  t("whiteboard", "who may call: a Bot's real token and no sign-in are refused on the user routes; the Bot door takes only a Bot", async () => {
    const bot = await H.botByName("Do-it-all"), other = (await H.api("GET", "/api/bots")).body.find((b) => b.id !== bot.id);
    const a = await publish(bot, `E2E wb routes ${Date.now()}`);
    await idle(bot);
    const url = `/api/artifacts/${a.id}/whiteboard`, ok = (await H.api("GET", url)).body;
    if ((await H.api("GET", url, undefined, BEARER)).status !== 403) throw new Error("a Bot token must be refused on GET /whiteboard");
    if ((await H.api("POST", url, { scene: ok.scene, baseVersion: 1 }, BEARER)).status !== 403) throw new Error("a Bot token must be refused on POST /whiteboard");
    if ((await H.api("GET", url, undefined, NOAUTH)).status !== 401) throw new Error("no sign-in must be 401 on GET /whiteboard");
    if ((await H.api("POST", url, { scene: ok.scene, baseVersion: 1 }, NOAUTH)).status !== 401) throw new Error("no sign-in must be 401 on POST /whiteboard");
    if ((await art(a.id)).currentVersion !== 1) throw new Error("a refused call saved something");
    const door = (body, opts) => H.api("POST", "/api/artifact/scene", body, opts);
    if ((await door({ from: bot.id, id: a.id }, BEARER)).status !== 200) throw new Error("the maker Bot reads its own scene");
    if ((await door({ from: bot.id, id: a.id })).status !== 403) throw new Error("the signed-in owner must be refused on the Bot door");
    if ((await door({ from: bot.id, id: a.id }, NOAUTH)).status !== 401) throw new Error("no sign-in must be 401 on the Bot door");
    if (other && (await door({ from: other.id, id: a.id }, BEARER)).status !== 404) throw new Error("another Bot's whiteboard looks missing");
    if ((await fetch(`${H.BASE}/kit/whiteboard-1.js`)).status !== 200) throw new Error("the kit is public and static");
  });

  t("whiteboard", "kind decides: a type that says whiteboard with another kind is refused in plain words", async () => {
    const bot = await H.botByName("Do-it-all");
    const before = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
    await H.sendViaApi(bot.id, `!sh printf '<h1>x</h1>' > ./e2e-kind.html && botctl artifact publish --type whiteboard --kind design --file ./e2e-kind.html --title "Mixed one"`);
    await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.id > before && m.role !== "user" && /do not mix/.test(m.text)), { timeout: 20000, what: "the plain refusal" });
    await idle(bot);
    await H.sendViaApi(bot.id, `!sh printf '{}' > ./e2e-kind.json && botctl artifact publish --type dashboard --kind whiteboard --file ./e2e-kind.json --title "Mixed two"`);
    await H.waitFor(async () => (await H.messages(bot.id)).filter((m) => m.id > before && m.role !== "user" && /do not mix/.test(m.text)).length >= 2, { timeout: 20000, what: "the second plain refusal" });
    if (((await H.api("GET", "/api/artifacts")).body || []).some((x) => /^Mixed (one|two)$/.test(x.title))) throw new Error("a refused publish stored something");
  });

  t("whiteboard", "a plain design board cannot lock the review buttons (a hostile wb-state), and the app asks the board's kind, not its type", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const evil = `<!doctype html><title>Evil</title><h1>Hello</h1><script>parent.postMessage({mb:"wb-state",editing:true,dirty:true,canUndo:true},"*");parent.postMessage({mb:"wb-size",w:300,h:200,tb:0},"*");setTimeout(function(){parent.postMessage({mb:"wb-state",editing:true},"*")},600)</script>`;
    const a = await publishHtml(bot, `E2E wb evil ${Date.now()}`, evil);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await H.openApp(p, `view=review&a=${a.id}`);
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    await p.waitForTimeout(1500);
    if (await p.locator(".bv[data-wb-edit]").count()) throw new Error("a design board turned on the whiteboard edit mode");
    if (await p.locator('.bv-decide [data-act="approve"]').isDisabled()) throw new Error("a design board locked Approve");
    if (await p.locator('[data-wb]').count()) throw new Error("a design board got an Edit, Save or Cancel button");
    if (await p.locator("#bv-ver").count() && (await p.locator("#bv-ver").isDisabled())) throw new Error("a design board locked the version list");
    if (!(await p.locator('.bv-decide [data-act="approve"]').isVisible())) throw new Error("Approve should still be there");
  });

  t("whiteboard", "edit mode does not carry over to the next board, and a board that is not a whiteboard has no Edit", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const wb = await publish(bot, `E2E wb carry ${Date.now()}`);
    const other = await publishHtml(bot, `E2E wb carry design ${Date.now()}`, "<!doctype html><title>Plain</title><h1>Plain</h1>");
    await idle(bot);
    const p = await open(ctx, "laptop");
    await openBoard(p, wb.id);
    await p.locator('[data-wb="edit"]').click();
    await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
    // go to another board in the app (not Back): no change was made, so nothing is asked
    await p.evaluate((id) => MB.review.open(id), other.id);
    await p.waitForFunction((id) => document.querySelector(".bv") && MB.review.wb.art()?.id === id, other.id, { timeout: 10000 });
    await p.waitForTimeout(600);
    if (await p.locator(".bv[data-wb-edit]").count()) throw new Error("edit mode carried over to the next board");
    if (await p.locator('.bv-decide [data-act="approve"]').isDisabled()) throw new Error("Approve stayed off on the next board");
    if (await p.locator("[data-wb]").count()) throw new Error("the next board shows Save or Cancel");
    if (/Save or Cancel/.test((await p.locator('.bv-decide [data-act="approve"]').getAttribute("title")) || "")) throw new Error("the old reason is still on Approve");
    // the app itself must not believe it is still editing (artifacts.js reads editing() to hide Reject and to hold a newer version back)
    if (await p.evaluate(() => MB.whiteboard.editing())) throw new Error("MB.whiteboard.editing() is still true on a design board");
    await p.locator("[data-rb-menu]").first().click();
    await p.locator('[role=menu] [role=menuitem]', { hasText: "Reject this version" }).waitFor({ timeout: 3000 }).catch(() => { throw new Error('the More menu of the next board has no "Reject this version" (edit mode carried over)'); });
    await p.keyboard.press("Escape");
    // and a whiteboard opened again starts in the view
    await p.evaluate((id) => MB.review.open(id), wb.id);
    await p.locator('[data-wb="edit"]').waitFor({ timeout: 10000 });
  });

  t("whiteboard", "unsaved edits are never dropped without asking: Cancel, Back, a menu page, a retyped word, closing the tab", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E wb guard ${Date.now()}`);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await openBoard(p, a.id);
    await p.locator('[data-wb="edit"]').click();
    await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
    await fr(p).locator(".wbb", { hasText: /^Box$/ }).click();
    await H.waitFor(async () => p.locator('[data-wb="save"]').isEnabled(), { what: "Save to wake up" });
    // a page change: the side menu asks, Keep editing stays, Drop goes
    const nav = p.locator('[data-view="make"]').first();
    await nav.click();
    if (!(await dialogOf(p).count())) { await p.waitForTimeout(600); await nav.click(); } // the first click after the frame had focus can be lost to the menu redrawing itself (the app does that on focus)
    await dialogOf(p).waitFor({ timeout: 5000 }).catch(() => { throw new Error("a menu page: no question was asked"); });
    if (!/Drop your edit/.test(await dialogOf(p).innerText())) throw new Error("the question should be Drop your edit?");
    await dialogOf(p).locator("button", { hasText: "Keep editing" }).click();
    if (!(await p.locator('[data-wb="save"]').isVisible()) || (await p.evaluate(() => MB.state.view)) !== "review") throw new Error("Keep editing must stay on the board");
    // the board's own ⋯ menu is not a way out: its items do not ask. Archive and Delete are not there while editing.
    await p.locator("[data-rb-menu]").first().click();
    const items = await p.locator("[role=menu] [role=menuitem]").allInnerTexts();
    if (items.some((x) => /Archive|Delete/.test(x))) throw new Error(`the ⋯ menu offers ${items.join(" | ")} while editing: Archive and Delete must be hidden`);
    if (!items.some((x) => /Open in a new tab/.test(x)) || !items.some((x) => /comment pins/.test(x))) throw new Error(`the ⋯ menu should keep Open in a new tab and the pins toggle: ${items.join(" | ")}`);
    await p.locator('[role=menu] [role=menuitem]', { hasText: /comment pins/ }).click();
    await p.waitForTimeout(500);
    if (await dialogOf(p).count()) throw new Error('"Hide comment pins" in the ⋯ menu asked "Drop your edit?"');
    // the browser Back button (and the phone gesture) asks: the address is put back, Keep editing stays in the same edit, Drop leaves
    await p.evaluate(() => { location.hash = "#view=make"; });
    await dialogOf(p).waitFor({ timeout: 5000 }).catch(() => { throw new Error("a typed address away from an unsaved edit: no question was asked"); });
    if (!/Drop your edit/.test(await dialogOf(p).innerText())) throw new Error("the address question should be Drop your edit?");
    await dialogOf(p).locator("button", { hasText: "Keep editing" }).click();
    await p.waitForTimeout(400);
    if (!/view=review/.test(await p.evaluate(() => location.hash)) || !(await p.evaluate(() => MB.whiteboard.editing())) || !(await p.locator('[data-wb="save"]').isEnabled())) throw new Error("Keep editing after an address change must leave the same unsaved edit on the board");
    // closing or reloading the tab asks too
    let seen = "";
    p.once("dialog", (d) => { seen = d.type(); d.dismiss().catch(() => {}); });
    await p.close({ runBeforeUnload: true });
    await H.waitFor(async () => seen, { timeout: 4000, what: "the leave-page question" }).catch(() => {});
    if (seen !== "beforeunload") throw new Error(`closing with unsaved changes should ask (got "${seen}")`);
    // a fresh page: retyping counts as a change while the box is still open
    const q = await open(ctx, "laptop");
    await openBoard(q, a.id);
    await q.locator('[data-wb="edit"]').click();
    await fr(q).locator(".wbtb").waitFor({ timeout: 5000 });
    const b = await nbox(q, "call");
    await q.mouse.dblclick(b.x + b.width / 2, b.y + b.height / 2);
    await fr(q).locator(".wbin").waitFor({ timeout: 5000 });
    await q.keyboard.press("Control+A"); await q.keyboard.type("Typed but not closed");
    await H.waitFor(async () => q.locator('[data-wb="save"]').isEnabled(), { what: "Save to wake up while the box is open" });
    await q.locator("[data-back]").first().click();
    await dialogOf(q).waitFor({ timeout: 5000 }).catch(() => { throw new Error("Back with a retyped word: no question was asked"); });
    await dialogOf(q).locator("button", { hasText: "Keep editing" }).click();
    await q.locator('[data-wb="cancel"]').click();
    await dialogOf(q).waitFor({ timeout: 5000 }).catch(() => { throw new Error("Cancel with a retyped word: no question was asked"); });
    await dialogOf(q).locator("button", { hasText: /^Drop$/ }).click();
    await q.locator('[data-wb="edit"]').waitFor({ timeout: 5000 });
    if ((await art(a.id)).currentVersion !== 1) throw new Error("dropping must not save");
    // Back: a history entry before the board, then Back with a change asks; Keep editing stays; Drop leaves and ends the edit
    await q.evaluate(() => { location.hash = "#view=make"; });
    await q.waitForFunction(() => MB.state.view === "make", null, { timeout: 5000 });
    await q.evaluate((id) => { location.hash = `#view=review&a=${id}`; }, a.id);
    await q.locator('[data-wb="edit"]').waitFor({ timeout: 10000 });
    await q.locator('[data-wb="edit"]').click();
    await fr(q).locator(".wbtb").waitFor({ timeout: 5000 });
    await fr(q).locator(".wbb", { hasText: /^Box$/ }).click();
    await H.waitFor(async () => q.locator('[data-wb="save"]').isEnabled(), { what: "Save to wake up before Back" });
    await q.goBack();
    await dialogOf(q).waitFor({ timeout: 5000 }).catch(() => { throw new Error("the browser Back with an unsaved edit: no question was asked"); });
    await dialogOf(q).locator("button", { hasText: "Keep editing" }).click();
    await q.waitForTimeout(300);
    if (!(await q.evaluate(() => MB.whiteboard.editing())) || !(await q.locator('[data-wb="save"]').isEnabled()) || (await q.evaluate(() => MB.state.view)) !== "review") throw new Error("Keep editing after Back must stay in the same edit");
    await q.evaluate(() => { location.hash = "#view=make"; });
    await dialogOf(q).waitFor({ timeout: 5000 }).catch(() => { throw new Error("leaving again after Keep editing: no question was asked"); });
    await dialogOf(q).locator("button", { hasText: /^Drop$/ }).click();
    await q.waitForFunction(() => MB.state.view === "make", null, { timeout: 5000 });
    if (await q.evaluate(() => MB.whiteboard.editing())) throw new Error("after Drop and leaving, editing() must be false");
    if ((await art(a.id)).currentVersion !== 1) throw new Error("dropping must not save");
    // Ctrl+K: the palette goes to another page, so it asks too
    await q.evaluate((id) => { location.hash = `#view=review&a=${id}`; }, a.id);
    await q.locator('[data-wb="edit"]').waitFor({ timeout: 10000 });
    await q.locator('[data-wb="edit"]').click();
    await fr(q).locator(".wbtb").waitFor({ timeout: 5000 });
    await fr(q).locator(".wbb", { hasText: /^Box$/ }).click();
    await H.waitFor(async () => q.locator('[data-wb="save"]').isEnabled(), { what: "Save to wake up before the palette" });
    await q.locator(".bv-bar, .bv-top").first().click({ position: { x: 4, y: 4 }, force: true });
    await q.keyboard.press("Control+K");
    await q.locator(".pol-pal-input").waitFor({ timeout: 3000 });
    await q.keyboard.type("Today"); await q.waitForTimeout(300); await q.keyboard.press("Enter");
    await dialogOf(q).waitFor({ timeout: 5000 }).catch(() => { throw new Error("the palette (Ctrl+K, Today, Enter) with an unsaved edit: no question was asked"); });
    await dialogOf(q).locator("button", { hasText: "Keep editing" }).click();
    await q.waitForTimeout(300);
    if (!(await q.evaluate(() => MB.whiteboard.editing())) || (await q.evaluate(() => MB.state.view)) !== "review") throw new Error("Keep editing after the palette must stay in the same edit");
    // the palette's Bot rows open a chat with no click or address change: they ask too
    await q.keyboard.press("Control+K");
    await q.locator(".pol-pal-input").waitFor({ timeout: 3000 });
    await q.keyboard.type("Do-it-all"); await q.waitForTimeout(300); await q.keyboard.press("Enter");
    await dialogOf(q).waitFor({ timeout: 5000 }).catch(() => { throw new Error("the palette opening a Bot with an unsaved edit: no question was asked"); });
    if (!/Drop your edit/.test(await dialogOf(q).innerText())) throw new Error("the Bot question should be Drop your edit?");
    await dialogOf(q).locator("button", { hasText: "Keep editing" }).click();
    await q.waitForTimeout(300);
    if (!(await q.evaluate(() => MB.whiteboard.editing())) || (await q.evaluate(() => MB.state.view)) !== "review" || !(await q.locator('[data-wb="save"]').isEnabled())) throw new Error("Keep editing after the palette's Bot must stay on the board with the edit");
    await q.locator('[data-wb="cancel"]').click();
    await dialogOf(q).locator("button", { hasText: /^Drop$/ }).click();
    await q.locator('[data-wb="edit"]').waitFor({ timeout: 5000 });
    // nothing changed: nothing is asked
    await q.locator('[data-wb="edit"]').click();
    await fr(q).locator(".wbtb").waitFor({ timeout: 5000 });
    await q.locator("[data-back]").first().click();
    await q.waitForTimeout(500);
    if (await dialogOf(q).count()) throw new Error("no change, no question");
  });

  t("whiteboard", "Save that the board never answers: it comes back after a few seconds with an error toast, not a stuck bar", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E wb hang ${Date.now()}`);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await openBoard(p, a.id);
    await p.locator('[data-wb="edit"]').click();
    await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
    await fr(p).locator(".wbb", { hasText: /^Note$/ }).click();
    await H.waitFor(async () => p.locator('[data-wb="save"]').isEnabled(), { what: "Save to wake up" });
    await p.evaluate(() => { document.getElementById("rv-iframe").src = "about:blank"; }); // the board "never answers"
    await p.locator('[data-wb="save"]').click();
    if (!(await p.locator('[data-wb="cancel"]').isDisabled())) throw new Error("while saving, Cancel is off");
    await H.waitFor(async () => p.locator('[data-wb="cancel"]').isEnabled({ timeout: 500 }), { timeout: 9000, what: "Cancel to come back after 5 seconds" });
    const toast = await p.locator("#toast.error").allInnerTexts();
    if (!toast.some((x) => /did not answer/i.test(x))) throw new Error(`the owner should be told: ${toast.join(" | ")}`);
    if ((await art(a.id)).currentVersion !== 1) throw new Error("nothing should be saved");
    await p.locator('[data-wb="cancel"]').click();
  });

  t("whiteboard", "a server error on Save uses the error toast, not the success tick", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E wb err ${Date.now()}`);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await openBoard(p, a.id);
    await p.locator('[data-wb="edit"]').click();
    await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
    await fr(p).locator(".wbb", { hasText: /^Note$/ }).click();
    await H.waitFor(async () => p.locator('[data-wb="save"]').isEnabled(), { what: "Save to wake up" });
    await p.route(`**/api/artifacts/${a.id}/whiteboard`, (r) => (r.request().method() === "POST" ? r.fulfill({ status: 400, contentType: "application/json", body: JSON.stringify({ error: "That scene is not allowed." }) }) : r.continue()));
    await p.locator('[data-wb="save"]').click();
    await p.locator("#toast.error").filter({ hasText: "That scene is not allowed." }).waitFor({ timeout: 5000 }); // the error style, not the success tick
    p.errors = p.errors.filter((e) => !/status of 400/.test(e));
  });

  t("whiteboard", "if whiteboard.js is missing the board is still drawn at a sensible height (never 1 px)", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E wb leftout ${Date.now()}`);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await p.context().route(/\/features\/whiteboard\.(js|css)(\?.*)?$/, (r) => r.abort());
    await H.openApp(p, `view=review&a=${a.id}`);
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    await p.waitForTimeout(1200);
    if (await p.evaluate(() => !!(window.MB && MB.whiteboard))) throw new Error("the test did not leave the feature out");
    const h = (await p.locator("#rv-iframe").boundingBox()).height;
    if (h < 200) throw new Error(`without whiteboard.js the frame is ${h}px high`);
    if (await p.locator("[data-wb]").count()) throw new Error(`no Edit without the feature: ${await p.locator(".bv-bar").innerHTML()}`);
    await p.context().unroute(/\/features\/whiteboard\.(js|css)(\?.*)?$/);
    p.errors = []; // the two files were refused on purpose
  });

  t("whiteboard", "phone: Edit, Save, Cancel and Approve keep their size and reach a 44 px tap area (an unseen strip)", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E wb taps ${Date.now()}`);
    await idle(bot);
    const p = await open(ctx, "phone", { text: "larger" });
    await openBoard(p, a.id);
    const area = () => p.evaluate(() => [...document.querySelectorAll(".bv-bar .k-btn, .bv-decide .k-btn")].filter((b) => b.offsetParent).map((el) => {
      const r = el.getBoundingClientRect(); let l = r.left, tp = r.top, rr = r.right, bt = r.bottom;
      const a = getComputedStyle(el, "::after");
      if (a.content !== "none" && a.position === "absolute") {
        const aw = parseFloat(a.width), ah = parseFloat(a.height), al = parseFloat(a.left), at = parseFloat(a.top), tr = a.transform !== "none" ? new DOMMatrix(a.transform) : new DOMMatrix();
        const x0 = r.left + al + tr.m41, y0 = r.top + at + tr.m42; l = Math.min(l, x0); tp = Math.min(tp, y0); rr = Math.max(rr, x0 + aw); bt = Math.max(bt, y0 + ah);
      }
      const rem = parseFloat(getComputedStyle(document.documentElement).fontSize); return { name: (el.dataset.wb || el.dataset.act || el.className), vis: Math.round(r.height), max: Math.round(rem * 2.25) + 1, w: Math.round(rr - l), h: Math.round(bt - tp) };
    }));
    const check = (rows, where) => { const bad = rows.filter((x) => Math.min(x.w, x.h) < 43); if (bad.length) throw new Error(`${where}: tap area under 44 px: ${bad.map((x) => `${x.name} ${x.w}x${x.h}`).join(", ")}`); if (rows.some((x) => x.vis > x.max)) throw new Error(`${where}: a visible button grew: ${rows.map((x) => `${x.name} ${x.vis}`).join(", ")}`); };
    check(await area(), "view");
    await p.locator('[data-wb="edit"]').click();
    await fr(p).locator(".wbtb").waitFor({ timeout: 5000 });
    await fr(p).locator(".wbb", { hasText: /^Note$/ }).click();
    await H.waitFor(async () => p.locator('[data-wb="save"]').isEnabled(), { what: "Save to wake up" });
    check(await area(), "editing");
    // inside the frame: every toolbar button, wide or narrow
    const tb = await fr(p).locator(".wbb").evaluateAll((bs) => bs.map((el) => {
      const r = el.getBoundingClientRect(), a = getComputedStyle(el, "::after"), aw = parseFloat(a.width), ah = parseFloat(a.height);
      return { n: el.textContent, w: Math.round(Math.max(r.width, aw || 0)), h: Math.round(Math.max(r.height, ah || 0)) };
    }));
    const small = tb.filter((x) => x.w < 43 || x.h < 43);
    if (small.length) throw new Error(`toolbar tap area under 44 px: ${small.map((x) => `${x.n} ${x.w}x${x.h}`).join(", ")}`);
    await p.locator('[data-wb="cancel"]').click();
    await p.locator('[data-wb="cancel"]').waitFor({ state: "hidden", timeout: 5000 }).catch(() => {});
  });

  t("whiteboard", "the Bot is told: publishing over 'Edited by you' says so; `scene --version` reads it; the note goes through t()", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E wb told ${Date.now()}`);
    await idle(bot);
    const sc = (await H.api("GET", `/api/artifacts/${a.id}/whiteboard`)).body.scene;
    sc.nodes[0].text = "Edited by hand";
    if ((await H.api("POST", `/api/artifacts/${a.id}/whiteboard`, { scene: sc, baseVersion: 1 })).status !== 200) throw new Error("the owner's save failed");
    // the Bot publishes its own next version from its old file
    const before = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
    const local = `e2e-wb-told-${Date.now()}.json`, src = path.join(H.ROOT, "target", "e2e-tmp", local);
    fs.writeFileSync(src, JSON.stringify(SCENE));
    await H.sendViaApi(bot.id, `!sh cp "${src}" ./${local} && botctl artifact publish --kind whiteboard --file ./${local} --id ${a.id}`);
    await H.waitFor(async () => (await art(a.id)).currentVersion === 3, { timeout: 30000, what: "the Bot's version 3" });
    const reply = await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.id > before && m.role !== "user" && /Heads up/.test(m.text)), { timeout: 20000, what: "the publish reply with the heads up" });
    if (!/botctl artifact scene \d+ --version 2/.test(reply.text)) throw new Error(`the heads up should name the version to read: ${reply.text}`);
    // a Bot that uses the note "Edited by you" itself is not the owner: the next publish gets no heads up
    const b4 = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
    await H.sendViaApi(bot.id, `!sh cp "${src}" ./${local} && botctl artifact publish --kind whiteboard --file ./${local} --id ${a.id} --note "Edited by you"`);
    await H.waitFor(async () => (await art(a.id)).currentVersion === 4, { timeout: 30000, what: "the Bot's version 4" });
    await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.id > b4 && m.role !== "user" && /published|version 4|v4/i.test(m.text)), { timeout: 20000, what: "the reply to version 4" });
    const b5 = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
    await H.sendViaApi(bot.id, `!sh cp "${src}" ./${local} && botctl artifact publish --kind whiteboard --file ./${local} --id ${a.id}`);
    await H.waitFor(async () => (await art(a.id)).currentVersion === 5, { timeout: 30000, what: "the Bot's version 5" });
    await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.id > b5 && m.role !== "user" && /published|version 5|v5/i.test(m.text)), { timeout: 20000, what: "the reply to version 5" });
    if ((await H.messages(bot.id)).some((m) => m.id > b5 && m.role !== "user" && /Heads up/.test(m.text))) throw new Error("a note that says Edited by you must not give a false heads up");
    const old = H.botctl(bot.id, "artifact", "scene", String(a.id), "--version", "2");
    if (old.code !== 0 || !/Edited by hand/.test(old.out)) throw new Error(`the Bot can read the owner's version: ${old.out}`);
    const now = H.botctl(bot.id, "artifact", "scene", String(a.id));
    if (now.code !== 0 || /Edited by hand/.test(now.out)) throw new Error("the newest scene is the Bot's own version 5");
    // a misspelt flag, a missing number or a bad version is a plain error, not the newest scene
    for (const args of [["--versoin", "2"], ["--version"], ["--version", "abc"], ["--version", "0"]]) {
      const bad = H.botctl(bot.id, "artifact", "scene", String(a.id), ...args);
      if (bad.code === 0 || !/Usage: botctl artifact scene|version/.test(bad.out) || /"nodes"/.test(bad.out)) throw new Error(`scene ${args.join(" ")} should be refused in plain words: ${bad.out}`);
    }
    if ((await H.api("POST", "/api/artifact/scene", { from: bot.id, id: a.id, version: "abc" }, BEARER)).status !== 400) throw new Error("a bad version on the route is refused");
    // a new version cannot change the kind to or from whiteboard
    const b6 = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
    fs.writeFileSync(src.replace(/\.json$/, ".html"), "<!doctype html><title>x</title><h1>x</h1>");
    await H.sendViaApi(bot.id, `!sh cp "${src.replace(/\.json$/, ".html")}" ./${local}.html && botctl artifact publish --kind design --file ./${local}.html --id ${a.id}`);
    await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.id > b6 && m.role !== "user" && /stays one/.test(m.text)), { timeout: 20000, what: "the refusal of a kind change" });
    if ((await art(a.id)).kind !== "whiteboard" || (await art(a.id)).currentVersion !== 5) throw new Error("a refused kind change must store nothing");
    // the note the owner sees goes through t()
    const p = await open(ctx, "laptop");
    await H.openApp(p, `view=review&a=${a.id}`);
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    const words = await p.evaluate(() => { MB.t = (s) => (s === "Edited by you" ? "Editado por ti" : s); return MB.whiteboard.note("Edited by you") + "|" + MB.whiteboard.note("Something else"); });
    if (words !== "Editado por ti|Something else") throw new Error(`the owner's edit note should pass through t(): ${words}`);
  });
};
