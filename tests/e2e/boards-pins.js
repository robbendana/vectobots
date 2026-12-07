// A comment pin is anchored to the content of the board, not to the screen: when the board scrolls (up, down, left, right) the pin
// moves with its spot, hides while the spot is out of view and comes back with it. The page is not given a height, so the frame scrolls inside.
const path = require("path");

module.exports = (t, H) => {
  const FIX = path.join(H.ROOT, "tests", "fixtures", "pin-anchor.html");
  const idle = (bot) => H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });
  async function publish(bot, title) {
    const local = `e2e-pin-${Date.now()}-${Math.round(Math.random() * 1e6)}.html`;
    await H.sendViaApi(bot.id, `!sh cp "${FIX}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type landing-page --note "Pins"`);
    return H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title), { timeout: 30000, what: `artifact ${title}` });
  }
  const board = (p) => p.frames().find((f) => f !== p.mainFrame() && /\/api\/artifacts\//.test(f.url()));
  // Where the anchor is on the screen: its place in the page, scaled by how big the frame is drawn.
  async function anchorBox(p, fr) {
    const ib = await p.locator("#rv-iframe").boundingBox();
    const m = await fr.evaluate(() => { const r = document.getElementById("anchor").getBoundingClientRect(); return { l: r.left, t: r.top, w: r.width, h: r.height, iw: innerWidth, sy: scrollY, sx: scrollX }; });
    const k = ib.width / m.iw;
    return { left: ib.x + m.l * k, top: ib.y + m.t * k, w: m.w * k, h: m.h * k, sx: m.sx, sy: m.sy };
  }
  const scrollTo = async (fr, x, y) => { await fr.evaluate(([a, b]) => scrollTo(a, b), [x, y]); await new Promise((r) => setTimeout(r, 350)); };
  const pinBox = (p) => p.locator('.rv-pin:not(.draft)').first().boundingBox();

  for (const size of ["laptop", "phone"]) {
    t("boards-pins", `a pin stays on its spot while the board scrolls (${size})`, async (ctx) => {
      const p = await ctx.newPage(size);
      const bot = await H.botByName("Do-it-all");
      await idle(bot);
      const a = await publish(bot, `E2E pin board ${size} ${Date.now()}`);
      await idle(bot);
      await H.openApp(p, `view=review&a=${a.id}`);
      await p.waitForSelector("#rv-iframe", { timeout: 10000 });
      if ((await p.getAttribute("#rv-iframe", "scrolling")) === "no") throw new Error("this board has no height, so its frame should scroll inside");
      await H.waitFor(async () => !!board(p) && !!(await board(p).evaluate(() => document.getElementById("anchor")).catch(() => null)), { what: "the board to load" });
      const fr = board(p);
      await new Promise((r) => setTimeout(r, 800)); // the page's first report of its size
      // Scroll so the anchor is in view, pin it.
      await scrollTo(fr, 500, 1300);
      let ab = await anchorBox(p, fr);
      await p.locator(".bv-crow [data-cmt]").click();
      const cx = ab.left + ab.w / 2, cy = ab.top + ab.h / 2;
      await p.mouse.click(cx, cy);
      await p.locator("#rv-pintext").waitFor({ timeout: 5000 });
      await p.fill("#rv-pintext", "On the red box");
      await p.click("[data-pok]");
      await p.locator("#bv-text").waitFor({ timeout: 5000 });
      await new Promise((r) => setTimeout(r, 500)); // the pin pops in
      let pb = await p.locator(".rv-pin.draft").first().boundingBox();
      // Where it landed: the pin's corner is on the tap.
      if (Math.abs(pb.x + pb.width / 2 - cx) > 18) throw new Error(`the pin should land on the tap, x is ${Math.round(pb.x + pb.width / 2 - cx)} px off`);
      const rel = { dx: pb.x - ab.left, dy: pb.y - ab.top };
      const check = async (what) => {
        const a2 = await anchorBox(p, fr), pb2 = await p.locator(".rv-pin.draft").first().boundingBox();
        const dx = pb2.x - a2.left, dy = pb2.y - a2.top;
        if (Math.abs(dx - rel.dx) > 3 || Math.abs(dy - rel.dy) > 3) throw new Error(`${what}: the pin moved off its spot by ${Math.round(dx - rel.dx)}, ${Math.round(dy - rel.dy)} px`);
      };
      // Down, up, left and right: it follows.
      await scrollTo(fr, 500, 1400); await check("scrolled down 100 px");
      await scrollTo(fr, 500, 1200); await check("scrolled up 100 px");
      await scrollTo(fr, 600, 1200); await check("scrolled right 120 px");
      await scrollTo(fr, 420, 1250); await check("scrolled left 100 px");
      await H.shot(p, `boards-pins-${size}-on-spot`);
      // Away from its spot it is hidden, back at the spot it is shown again where it was.
      await scrollTo(fr, 0, 0);
      if (await p.locator(".rv-pin.draft").first().isVisible()) throw new Error("a pin whose spot is out of view should be hidden");
      await scrollTo(fr, 500, 1300);
      if (!(await p.locator(".rv-pin.draft").first().isVisible())) throw new Error("the pin should come back with its spot");
      await check("scrolled back");
      // The pin button is on, so the pin layer covers the page: a wheel on it still scrolls the page, and a new pin lands on the page, not the screen.
      if (size === "laptop") {
        await p.locator(".bv-crow [data-cmt]").click();
        const box = await p.locator("#rv-pins").boundingBox();
        await p.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
        const before = (await anchorBox(p, fr)).sy;
        await p.mouse.wheel(0, 240);
        await H.waitFor(async () => (await anchorBox(p, fr)).sy > before + 150, { what: "the wheel on the pin layer to scroll the board" });
        await p.locator(".bv-crow [data-cmt]").click(); // off again
      }
    });
  }

  // A board published with a height is drawn full length and the column scrolls. With the pin button on, a wheel must still scroll the column.
  t("boards-pins", "a board with a height still scrolls with the pin button on (laptop)", async (ctx) => {
    const p = await ctx.newPage("laptop");
    const bot = await H.botByName("Do-it-all");
    await idle(bot);
    const title = `E2E tall pin board ${Date.now()}`;
    const local = `e2e-tall-${Date.now()}.html`;
    await H.sendViaApi(bot.id, `!sh cp "${FIX}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type landing-page --note "Tall" --height 3200`);
    const a = await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((x) => x.title === title), { timeout: 30000, what: "the tall board" });
    await idle(bot);
    await H.openApp(p, `view=review&a=${a.id}`);
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    if ((await p.getAttribute("#rv-iframe", "scrolling")) !== "no") throw new Error("a board with a height is drawn full length");
    await new Promise((r) => setTimeout(r, 800));
    await p.locator(".bv-crow [data-cmt]").click();
    const box = await p.locator("#rv-pins").boundingBox();
    await p.evaluate(() => { window.__wheelPrevented = null; addEventListener("wheel", (e) => { window.__wheelPrevented = e.defaultPrevented; }); });
    await p.mouse.move(box.x + box.width / 2, Math.min(box.y + 200, 500));
    await p.mouse.wheel(0, 300);
    await new Promise((r) => setTimeout(r, 300));
    if ((await p.evaluate(() => window.__wheelPrevented)) !== false) throw new Error("the pin layer must not swallow the wheel on a board that scrolls in the column");
  });

  // A pin made in the Desktop view is not drawn in the Phone view (it would point at something else); its comment stays in the list.
  t("boards-pins", "a Desktop pin is not drawn on the Phone view, and the settings route refuses page_pins_from", async (ctx) => {
    const r = await H.api("PUT", "/api/settings", { page_pins_from: "1" });
    if (r.status < 400) throw new Error("the settings route must refuse a write to page_pins_from");
    const p = await ctx.newPage("laptop");
    const bot = await H.botByName("Do-it-all");
    await idle(bot);
    const a = await publish(bot, `E2E view pin ${Date.now()}`);
    await idle(bot);
    await H.openApp(p, `view=review&a=${a.id}`);
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    await new Promise((r2) => setTimeout(r2, 900));
    await p.locator(".bv-crow [data-cmt]").click();
    const box = await p.locator("#rv-pins").boundingBox();
    await p.mouse.click(box.x + box.width / 3, box.y + Math.min(200, box.height / 2));
    await p.locator("#rv-pintext").waitFor({ timeout: 5000 });
    await p.fill("#rv-pintext", "Desktop only");
    await p.click("[data-pok]");
    await p.locator(".rv-pin.draft").first().waitFor({ timeout: 5000 });
    await p.locator('.bv-top [data-mode="phone"]').click();
    await new Promise((r2) => setTimeout(r2, 600));
    if (await p.locator(".rv-pin").count()) throw new Error("a Desktop pin must not be drawn on the Phone view");
  });
};
