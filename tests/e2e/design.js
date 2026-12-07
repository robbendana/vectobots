// Design: a canvas of artboards. A Bot publishes a scene (botctl artifact publish --kind canvas), the kit draws it in the sandboxed
// frame, and the owner can move, resize and edit it by hand, Save (a new version, "Edited by you"), Cancel, and Export PNG, SVG and PDF.
// Set E2E_DC_SHOTS=<dir> to also write the review pictures (screen-412|1280-light|dark[-larger].png).
// Needs the server part (kind canvas, GET/POST /api/artifacts/{id}/canvas, /kit/design-1.js, features/design.js in WEB_FILES).
const fs = require("fs");
const path = require("path");

module.exports = (t, H) => {
  const SHOTS = process.env.E2E_DC_SHOTS || "";
  const SCENE = JSON.parse(fs.readFileSync(path.join(H.ROOT, "tests", "fixtures", "design-landing.json"), "utf8"));
  const LAYERS = SCENE.artboards.reduce((n, a) => n + a.layers.length, 0);
  const SIZE = { phone: { width: 412, height: 915 }, laptop: { width: 1280, height: 720 } };

  async function open(ctx, size, { theme = "light", text = "mockup", lang = "" } = {}) {
    const extra = { viewport: SIZE[size], hasTouch: size === "phone", isMobile: size === "phone" };
    const p = await ctx.newPage(size === "phone" ? "phone" : "laptop", extra);
    p.size = size;
    await p.context().addInitScript(([th, tx, lg]) => { try { localStorage.setItem("mb-theme", th); localStorage.setItem("mb-text-size", tx); if (lg) localStorage.setItem("mb-lang", lg); } catch { /* none */ } }, [theme, text, lang]);
    return p;
  }
  const art = async (id) => (await H.api("GET", `/api/artifacts/${id}`)).body;
  const canvas = async (id) => (await H.api("GET", `/api/artifacts/${id}/canvas`)).body;
  const fr = (p) => p.frameLocator("#rv-iframe");
  const noSideScroll = (p) => p.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1);
  async function publish(bot, title, scene = SCENE) {
    const local = `e2e-dc-${Date.now()}-${Math.round(Math.random() * 1e6)}.json`;
    fs.mkdirSync(path.join(H.ROOT, "target", "e2e-tmp"), { recursive: true });
    const src = path.join(H.ROOT, "target", "e2e-tmp", local);
    fs.writeFileSync(src, JSON.stringify(scene));
    await H.sendViaApi(bot.id, `!sh cp "${src}" ./${local} && botctl artifact publish --kind canvas --file ./${local} --title "${title}"`);
    return H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title), { timeout: 30000, what: `artifact ${title}` });
  }
  const idle = (bot) => H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });
  async function openBoard(p, id) {
    await H.openApp(p, `view=review&a=${id}`);
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    await fr(p).locator(".dca").first().waitFor({ timeout: 10000 });
    await p.waitForTimeout(300);
  }
  const state = (p) => fr(p).locator("body").evaluate(() => JSON.stringify(window.MBDesignPage.state().work));
  const layerOf = async (p, ab, id) => JSON.parse(await state(p)).artboards.find((a) => a.id === ab).layers.find((l) => l.id === id);
  async function edit(p) {
    await p.locator('[data-dc="edit"]').waitFor({ timeout: 10000 });
    await p.waitForFunction(() => !document.querySelector('[data-dc="edit"]').disabled, null, { timeout: 10000 });
    await p.locator('[data-dc="edit"]').click();
    await fr(p).locator(".dctb").waitFor({ timeout: 10000 });
    await p.waitForTimeout(300);
  }
  async function cornersOk(p) {
    const bad = await p.evaluate(() => [...document.querySelectorAll(".mk button, #mk-sheet button, .bv button, .bv select")].filter((b) => b.offsetParent && !b.matches(".mk-tile, .mk-item")).map((b) => {
      const c = getComputedStyle(b); return ["TopLeft", "TopRight", "BottomLeft", "BottomRight"].map((k) => parseFloat(c[`border${k}Radius`]) || 0).reduce((m, v) => Math.max(m, v), 0) > 8 ? (b.className || b.tagName) : null;
    }).filter(Boolean));
    if (bad.length) throw new Error(`these buttons have a corner above 8px: ${bad.join(", ")}`);
    const inner = await fr(p).locator(".dctb button, .dcpp button").evaluateAll((bs) => bs.filter((b) => b.offsetParent).map((b) => Math.max(...["TopLeft", "TopRight"].map((k) => parseFloat(getComputedStyle(b)[`border${k}Radius`]) || 0))).filter((r) => r > 8));
    if (inner.length) throw new Error("a button in the Design toolbar has a corner above 8px");
  }
  async function shot(p, name, theme, text) {
    if (!SHOTS) return;
    fs.mkdirSync(SHOTS, { recursive: true });
    await p.waitForTimeout(350);
    await p.screenshot({ path: path.join(SHOTS, `${name}-${p.size === "phone" ? 412 : 1280}-${theme}${text === "larger" ? "-larger" : ""}.png`) });
  }

  t("design", "the app serves the Design files and the kit", async () => {
    for (const f of ["features/design.js", "features/design.css"]) {
      const r = await fetch(`${H.BASE}/${f}`, { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
      if (!r.ok) throw new Error(`${f} is not served: add it to WEB_FILES in server/src/main.rs`);
    }
    if (!(await fetch(`${H.BASE}/kit/design-1.js`)).ok) throw new Error("the kit /kit/design-1.js is not served");
  });

  t("design", "Boards: the Design tile, the filter, the sheet and a board's picture (phone and laptop)", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const title = `E2E design ${Date.now()}`;
    const a = await publish(bot, title);
    await idle(bot);
    for (const size of ["phone", "laptop"]) {
      const p = await open(ctx, size);
      await H.openApp(p, "view=make");
      const tiles = await p.locator(".mk-tile").evaluateAll((els) => els.map((e) => e.querySelector("b").textContent)); // the names are hidden on a phone, so read the text, not what shows
      if (tiles[0] !== "Design") throw new Error(`the first New board tile should be Design: ${tiles.join(", ")}`);
      const card = p.locator(".mk-item", { hasText: title });
      await card.waitFor({ timeout: 10000 });
      await card.locator(".dc-thumb svg.dc-mini").waitFor({ timeout: 10000 }); // the small canvas, drawn by the kit
      await p.locator('.mk-chips [data-mk-type="design"]').click(); // Design and Design canvas are one filter now
      if (!(await p.locator(".mk-item", { hasText: title }).count())) throw new Error("the Design filter should keep a design");
      await p.locator('.mk-chips [data-mk-type="dashboard"]').click();
      if (await p.locator(".mk-item", { hasText: title }).count()) throw new Error("the Dashboard filter should hide a design");
      await p.locator('.mk-chips [data-mk-type="all"]').click();
      await p.locator('[data-mk-new="canvas"]').click();
      await p.locator("#mk-h", { hasText: "New design" }).waitFor({ timeout: 5000 });
      if (await p.locator("#mk-sheet .mk-fresh").count()) throw new Error("a Design canvas has no refresh row");
      const sentBody = new Promise((res) => p.on("request", (rq) => { if (rq.method() === "POST" && /\/api\/bots\/[^/]+\/messages$/.test(rq.url())) res(JSON.parse(rq.postData() || "{}")); }));
      await p.fill("#mk-what", "A landing page for my coaching");
      await p.locator("[data-mk-bot]", { hasText: "Do-it-all" }).click();
      await p.click("[data-mk-make]");
      const forBot = (await sentBody).forBot || "";
      if (!/botctl artifact guide canvas/.test(forBot) || !/--kind canvas/.test(forBot)) throw new Error(`the request should name the commands: ${forBot}`);
      await idle(bot);
      if (!(await noSideScroll(p))) throw new Error(`${size}: Boards scrolls sideways`);
      await p.close();
    }
    await H.api("DELETE", `/api/artifacts/${a.id}`);
  });

  t("design", "view: every artboard and layer is drawn, light and dark, no side scroll, Learn more and Export in the bar", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E dc view ${Date.now()}`);
    await idle(bot);
    for (const [size, theme, text] of [["phone", "light", "mockup"], ["phone", "dark", "larger"], ["laptop", "light", "mockup"], ["laptop", "dark", "larger"]]) {
      const p = await open(ctx, size, { theme, text });
      await openBoard(p, a.id);
      if ((await fr(p).locator(".dca").count()) !== SCENE.artboards.length) throw new Error("every artboard should be drawn");
      if ((await fr(p).locator(".dcl").count()) !== LAYERS) throw new Error("every layer should be drawn");
      if (!(await p.locator(".dc-more", { hasText: /Learn more/ }).count())) throw new Error("the bar should have a Learn more link");
      const href = await p.locator(".dc-more").getAttribute("href");
      if (!/robbendana\.github\.io\/VectoBots-Help/.test(href)) throw new Error(`Learn more should go to the help site: ${href}`);
      if (!(await p.locator('[data-dc="export"]').count()) || !(await p.locator('[data-dc="edit"]').count())) throw new Error("the bar should have Edit and Export");
      if (await fr(p).locator(".dctb").count()) throw new Error("the edit tools must stay away until Edit");
      if (!(await noSideScroll(p))) throw new Error(`${size} ${theme}: the review scrolls sideways`);
      await cornersOk(p);
      await shot(p, "view", theme, text);
      await p.close();
    }
    await H.api("DELETE", `/api/artifacts/${a.id}`);
  });

  t("design", "Edit by hand: select, move, resize, change color and words, add shapes and an artboard, keys, Undo and Redo", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E dc edit ${Date.now()}`);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await openBoard(p, a.id);
    await edit(p);
    if ((await p.locator('[data-dc="save"]').isDisabled()) !== true) throw new Error("Save should wait for a change");
    if (await p.locator("[data-act='approve']").count() && (await p.locator("[data-act='approve']").isVisible())) throw new Error("no Approve while editing");
    // move: drag the picture (an ellipse nobody covers)
    const before = await layerOf(p, "home", "pic");
    const bb = await fr(p).locator('[data-l="pic"] .dchit').boundingBox();
    await p.mouse.move(bb.x + bb.width / 2, bb.y + bb.height / 2); await p.mouse.down(); await p.mouse.move(bb.x + bb.width / 2 + 50, bb.y + bb.height / 2 + 30, { steps: 5 }); await p.mouse.up();
    const moved = await layerOf(p, "home", "pic");
    if (moved.x <= before.x || moved.y <= before.y) throw new Error("dragging should move the layer");
    await p.locator('[data-dc="save"]:not([disabled])').waitFor({ timeout: 3000 }).catch(() => { throw new Error("a move should turn Save on"); });
    // resize with a handle
    const h = await fr(p).locator('[data-h="se"]').boundingBox();
    await p.mouse.move(h.x + h.width / 2, h.y + h.height / 2); await p.mouse.down(); await p.mouse.move(h.x + 40, h.y + 40, { steps: 4 }); await p.mouse.up();
    const grown = await layerOf(p, "home", "pic");
    if (grown.w <= before.w) throw new Error("a handle should resize the layer");
    // colors
    await fr(p).locator('[data-sw="fill"][data-v="#236d4b"]').click();
    if ((await layerOf(p, "home", "pic")).fill !== "#236d4b") throw new Error("a swatch should change the fill");
    // words: double-click the heading, type, finish with Ctrl+Enter
    await fr(p).locator('[data-l="h1"] .dchit').dblclick({ force: true, position: { x: 4, y: 4 } });
    await fr(p).locator(".dcta").waitFor({ timeout: 5000 }).catch(async () => { const dbg = await fr(p).locator("body").evaluate(() => JSON.stringify({ta: document.querySelectorAll(".dcta").length, sel: [...document.querySelectorAll("[data-l].sel,[data-l][aria-selected=true],.dcsel")].map(e=>e.getAttribute("data-l")), hits: document.querySelectorAll(".dchit").length})); throw new Error("double-clicking a text layer should open its text box " + dbg); });
    await fr(p).locator(".dcta").fill("Hola, Rob");
    await fr(p).locator(".dcta").press("Control+Enter");
    if ((await layerOf(p, "home", "h1")).text !== "Hola, Rob") throw new Error("typed words should land in the layer");
    if (!/Contrast is (good|low)/.test(await fr(p).locator(".dchint").innerText())) throw new Error("a text layer should show a contrast hint");
    // size and bold
    await fr(p).locator('[data-p="bold"]').click();
    if ((await layerOf(p, "home", "h1")).weight === "bold") throw new Error("Bold should switch off a bold layer");
    // add a box, a circle, a line, text, then an artboard of each preset
    const n0 = JSON.parse(await state(p)).artboards[0].layers.length;
    for (const k of ["rect", "ellipse", "line"]) await fr(p).locator(`[data-c="add"][data-arg="${k}"]`).click();
    await fr(p).locator('[data-c="add"][data-arg="text"]').click();
    await fr(p).locator(".dcta").waitFor({ timeout: 5000 }).catch(() => { throw new Error("adding text should open its text box"); });
    await fr(p).locator(".dcta").press("Escape");
    for (const k of ["phone", "laptop", "free"]) await fr(p).locator(`[data-c="artboard"][data-arg="${k}"]`).click();
    const s1 = JSON.parse(await state(p));
    if (s1.artboards.length !== SCENE.artboards.length + 3) throw new Error("each artboard button should add one");
    if (s1.artboards[0].layers.length !== n0 + 4) throw new Error("each add button should add one layer");
    // keys: arrows move one, Shift ten; duplicate; delete; order
    await fr(p).locator('[data-l="rule"] .dchit').click({ force: true });
    const r0 = await layerOf(p, "home", "rule");
    await p.keyboard.press("ArrowDown"); await p.keyboard.press("Shift+ArrowDown");
    if ((await layerOf(p, "home", "rule")).y !== r0.y + 11) throw new Error("Arrow moves 1, Shift+Arrow moves 10");
    await p.keyboard.press("Control+d");
    if (JSON.parse(await state(p)).artboards[0].layers.length !== n0 + 5) throw new Error("Ctrl+D should duplicate");
    await p.keyboard.press("Delete");
    if (JSON.parse(await state(p)).artboards[0].layers.length !== n0 + 4) throw new Error("Delete should delete");
    // undo everything, then redo one
    for (let i = 0; i < 60 && !(await fr(p).locator('[data-c="undo"]').isDisabled()); i++) await fr(p).locator('[data-c="undo"]').click();
    const back = await layerOf(p, "home", "pic");
    if (back.x !== before.x || back.w !== before.w || JSON.parse(await state(p)).artboards.length !== SCENE.artboards.length) throw new Error("Undo to the start should give the first scene back");
    if (await fr(p).locator('[data-c="redo"]').isDisabled()) throw new Error("after Undo, Redo should be on");
    await fr(p).locator('[data-c="redo"]').click();
    if ((await layerOf(p, "home", "pic")).x === before.x && (await layerOf(p, "home", "pic")).w === before.w) throw new Error("Redo should redo a step");
    await cornersOk(p);
    await shot(p, "edit", "light", "mockup");
    await p.locator('[data-dc="cancel"]').click();
    if (await p.locator(".k-dialog").count()) await p.locator(".k-dialog button", { hasText: /Drop/ }).click();
    await p.close();
    await H.api("DELETE", `/api/artifacts/${a.id}`);
  });

  t("design", "Save makes version 2 'Edited by you'; Cancel with changes asks first; the Bot sees the hand edit", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E dc save ${Date.now()}`);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await openBoard(p, a.id);
    await edit(p);
    await fr(p).locator('[data-c="add"][data-arg="rect"]').click();
    // Cancel asks, and "Keep editing" keeps the work
    await p.locator('[data-dc="cancel"]').click();
    await p.locator(".k-dialog").waitFor({ timeout: 5000 });
    await p.locator(".k-dialog button", { hasText: /Keep editing/ }).click();
    if (!(await fr(p).locator(".dctb").count())) throw new Error("Keep editing should stay in edit mode");
    await p.locator('[data-dc="save"]').click();
    await H.waitFor(async () => (await art(a.id)).versions.length === 2, { timeout: 15000, what: "version 2" });
    const v2 = await art(a.id);
    if (!/Edited by you/.test(v2.versions.find((v) => v.version === 2).note || "")) throw new Error("the note should say Edited by you");
    const sc = await canvas(a.id);
    if (sc.version !== 2 || sc.scene.artboards[0].layers.length !== SCENE.artboards[0].layers.length + 1) throw new Error("version 2 should hold the new box");
    if (await p.locator('[data-dc="save"]').count()) throw new Error("after Save the bar goes back to Edit and Export");
    await p.close();
    await H.api("DELETE", `/api/artifacts/${a.id}`);
  });

  t("design", "Export: PNG, SVG and PDF come out of the menu, for all artboards and for one", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E dc export ${Date.now()}`);
    await idle(bot);
    const p = await open(ctx, "laptop");
    await openBoard(p, a.id);
    await p.waitForFunction(() => !document.querySelector('[data-dc="export"]').disabled, null, { timeout: 10000 });
    const want = { PNG: /\.png$/, SVG: /\.svg$/, PDF: /\.pdf$/ };
    for (const k of Object.keys(want)) {
      await p.locator('[data-dc="export"]').click();
      const menu = p.locator('[role="menu"]');
      await menu.waitFor({ timeout: 5000 });
      const dl = p.waitForEvent("download", { timeout: 20000 });
      await menu.locator("button.k-mi", { hasText: new RegExp(`^${k}$`) }).first().click();
      const d = await dl;
      if (!want[k].test(d.suggestedFilename())) throw new Error(`${k} file has the wrong name: ${d.suggestedFilename()}`);
      const f = await d.path(); const buf = fs.readFileSync(f);
      const ok = k === "PNG" ? buf.slice(1, 4).toString() === "PNG" : k === "PDF" ? buf.slice(0, 5).toString() === "%PDF-" : /<svg/.test(buf.toString("utf8", 0, 400));
      if (!ok) throw new Error(`${k} file is not a ${k}`);
    }
    // one artboard: the menu lists each by name
    await p.locator('[data-dc="export"]').click();
    const names = await p.locator('[role="menu"] .k-mi.info').allInnerTexts();
    if (!names.some((n) => /phone/i.test(n))) throw new Error(`the menu should list each artboard: ${names.join(" | ")}`);
    await p.keyboard.press("Escape");
    await p.close();
    await H.api("DELETE", `/api/artifacts/${a.id}`);
  });

  t("design", "an older Design board (a page) is untouched: no Edit, no Export, no canvas bar", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const title = `E2E dc page ${Date.now()}`;
    const local = `e2e-dc-page-${Date.now()}.html`;
    fs.mkdirSync(path.join(H.ROOT, "target", "e2e-tmp"), { recursive: true });
    const src = path.join(H.ROOT, "target", "e2e-tmp", local);
    fs.writeFileSync(src, "<!doctype html><title>x</title><h1>Hello</h1>");
    await H.sendViaApi(bot.id, `!sh cp "${src}" ./${local} && botctl artifact publish --type mockup --file ./${local} --title "${title}"`);
    const a = await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((x) => x.title === title), { timeout: 30000, what: "the page" });
    await idle(bot);
    const p = await open(ctx, "laptop");
    await H.openApp(p, `view=review&a=${a.id}`);
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    await p.waitForTimeout(500);
    if (await p.locator("[data-dc]").count()) throw new Error("a design page must have no Design buttons");
    await p.close();
    await H.api("DELETE", `/api/artifacts/${a.id}`);
  });

  t("design", "Spanish: the tile, the sheet, the toolbar and the bar speak Spanish", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `E2E dc es ${Date.now()}`);
    await idle(bot);
    const p = await open(ctx, "phone", { lang: "es" });
    await H.openApp(p, "view=make");
    const tiles = await p.locator(".mk-tile b").allInnerTexts();
    if (!tiles.includes("Diseño")) throw new Error(`the Design tile should say Diseño: ${tiles.join(", ")}`);
    await openBoard(p, a.id);
    if (!(await p.locator(".dc-more", { hasText: "Conoce más" }).count())) throw new Error("the link should say Conoce más");
    await edit(p);
    const words = await fr(p).locator(".dctb").innerText();
    for (const w of ["Texto", "Cuadro", "Círculo", "Línea", "Celular"]) if (!words.includes(w)) throw new Error(`the toolbar should say ${w}: ${words}`);
    if (!(await noSideScroll(p))) throw new Error("Spanish phone: the review scrolls sideways");
    await shot(p, "edit-es", "light", "mockup");
    await p.close();
    await H.api("DELETE", `/api/artifacts/${a.id}`);
  });
};
