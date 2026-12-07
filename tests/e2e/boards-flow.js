// The board flow: a waiting board offers Approve and the composer asks for changes; a decided one does not. Back to Boards,
// the comments panel with Open and Done tabs and the Bot's answers, archive and delete from the Boards page's menu, and a
// layout check (no sideways scroll, no overlap, a stage that has room) at both screen sizes and all three text sizes.
const path = require("path");

module.exports = (t, H) => {
  const EX = path.join(H.ROOT, "docs", "examples", "artifacts");
  const art = async (id) => (await H.api("GET", `/api/artifacts/${id}`)).body;
  const comments = async (id) => (await H.api("GET", `/api/artifacts/${id}/comments`)).body || [];
  const idle = (bot) => H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });

  async function publish(bot, title) {
    await idle(bot);
    const local = `e2e-flow-${Date.now()}-${Math.round(Math.random() * 1e6)}.html`;
    await H.sendViaApi(bot.id, `!sh cp "${path.join(EX, "landing-coaching.html")}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type landing-page --note "Flow check" --height 2400 --phone-height 4200`);
    const a = await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((x) => x.title === title), { timeout: 30000, what: `the board ${title}` });
    await idle(bot);
    return a;
  }
  const approve = async (a) => {
    const r = await H.api("POST", `/api/artifacts/${a.id}/decide`, { version: 1, decision: "approve" });
    if (!r.ok) throw new Error(`approve failed: ${r.status}`);
    await H.waitFor(async () => (await art(a.id)).status === "approved", { what: "the board to be approved" });
  };
  const hash = (p) => p.evaluate(() => location.hash);
  const openPanel = async (p) => {
    await p.locator(".bv-cbtn").waitFor({ state: "visible", timeout: 10000 });
    if ((await p.locator(".bv-cbtn").getAttribute("aria-expanded")) !== "true") await p.locator(".bv-cbtn").click();
    await p.locator("#rv-comments").waitFor({ state: "visible", timeout: 5000 });
  };
  const fromBoards = async (p, title) => {
    await H.openApp(p, "view=make");
    await p.locator(".mk-item", { hasText: title }).first().click();
    await p.locator(".bv-top").waitFor({ timeout: 15000 });
  };
  // The Bot's face says "needs you" while a board waits for a verdict, and later checks read the faces: leave none waiting.
  async function clearPending() {
    for (const x of (await H.api("GET", "/api/artifacts")).body || []) if (x.status === "pending") await H.api("DELETE", `/api/artifacts/${x.id}`);
  }

  t("boards-flow", "a waiting board offers Approve and asks for changes, a decided one does not, Back goes to Boards", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const stamp = Date.now();
    try {
      const pend = await publish(bot, `Flow pending ${stamp}`);
      const done = await publish(bot, `Flow approved ${stamp}`);
      await approve(done);
      await idle(bot);
      const p = await ctx.newPage("desktop");

      // (1) Pending and the latest version: Approve on top, the pin button, and the composer asks what to change. Back goes to Boards.
      await fromBoards(p, pend.title);
      await p.locator('.bv-decide [data-act="approve"]').waitFor({ timeout: 10000 });
      await p.locator(".bv-crow [data-cmt]").waitFor({ timeout: 5000 });
      if (!/what to change/.test(await p.getAttribute("#bv-text", "placeholder"))) throw new Error("a waiting board's composer should ask what to change");
      if (!/Boards/.test(await p.locator("[data-back]").innerText())) throw new Error("the back button should say Boards");
      await p.locator("[data-back]").click();
      await H.waitFor(async () => (await hash(p)).includes("view=make"), { what: "Back to land on Boards (#view=make)" });
      await p.locator(".mk-top").waitFor({ timeout: 10000 });

      // (2) Approved: no Approve, the status says approved, and the composer asks the Bot a question instead.
      await fromBoards(p, done.title);
      await p.locator("#rv-iframe").waitFor({ timeout: 10000 });
      if (await p.locator(".bv-decide [data-act]").count()) throw new Error("a decided board has no Approve");
      if (!/approved/i.test(await p.locator("#rv-head").innerText())) throw new Error("the title line should say approved");
      if (!/^Ask /.test(await p.getAttribute("#bv-text", "placeholder"))) throw new Error("a decided board's composer should ask a question");
      // A question goes to the Bot's chat, with the board named; the board stays approved.
      const before = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
      await p.fill("#bv-text", "Can you make a dark version?");
      await p.locator(".bv-crow [data-bvsend]").click();
      await H.waitFor(async () => (await H.messages(bot.id)).some((m) => m.id > before && m.role === "user" && /dark version/.test(m.text) && !/artifact #|botctl/.test(m.text)), { what: "the question in the Bot's chat (plain)" });
      await H.waitFor(async () => (await H.messages(bot.id)).some((m) => m.id > before && m.role === "bot" && new RegExp(`artifact #${done.id}`).test(m.text)), { what: "the Bot to be told which board" });
      if ((await art(done.id)).status !== "approved") throw new Error("a question must not change the decision");
      await H.shot(p, "boards-flow-view");
      await p.locator("[data-back]").click();
      await H.waitFor(async () => (await hash(p)).includes("view=make"), { what: "Back to land on Boards" });
      await idle(bot);
      if (p.errors.length) throw new Error(p.errors.join("\n"));
    } finally { await clearPending(); }
  });

  t("boards-flow", "three comments, one answered: the Open tab lists all three with the answer, Done holds what is done (phone)", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    try {
      const a = await publish(bot, `Flow comments ${Date.now()}`);
      const r = await H.api("POST", `/api/artifacts/${a.id}/comments`, { version: 1, view: "desktop", comments: [{ x: 0.2, y: 0.1, text: "Warmer headline" }, { x: 0.5, y: 0.2, text: "Bigger photo" }, { x: 0.7, y: 0.3, text: "Price in pesos" }] });
      if (!r.ok) throw new Error(`comments failed: ${r.status}`);
      await idle(bot);
      const [c1] = await comments(a.id);
      const ok = H.botctl(bot.id, "artifact", "reply", String(c1.id), "Done, in v2.");
      if (ok.code !== 0) throw new Error(`the Bot's answer failed: ${ok.out}`);
      await idle(bot);
      const p = await ctx.newPage("phone");
      await fromBoards(p, a.title);
      await p.locator("#rv-iframe").waitFor({ timeout: 10000 });
      // On a phone the panel is closed until the Comments button is pressed; the button counts what is open.
      if (await p.locator("#rv-comments").isVisible()) throw new Error("the comments panel should be closed on a phone");
      if ((await p.locator("#rb-n").innerText()).trim() !== "3") throw new Error(`the Comments button should count 3 open: ${await p.locator("#rb-n").innerText()}`);
      await openPanel(p);
      if (!/Open\s*3/.test(await p.locator('[data-ctab="open"]').innerText())) throw new Error("the Open tab should count 3, the same as the button");
      await H.waitFor(async () => (await p.locator("#rv-comments .bv-c").count()) === 3, { what: "three comment rows" });
      const answered = p.locator("#rv-comments .bv-c", { hasText: "Warmer headline" });
      if (!/Done, in v2\./.test(await answered.innerText())) throw new Error("the Bot's answer shows under its comment");
      // A tap on a comment from the other view (Desktop) switches the board to it and selects the pin.
      await answered.locator(".bv-cmain").click();
      await p.locator(".bv-c.sel", { hasText: "Warmer headline" }).waitFor({ timeout: 5000 });
      await H.shot(p, "boards-flow-panel");
      // Mark as done moves it to the Done tab.
      await p.locator(`#rv-comments [data-cclose="${c1.id}"]`).click();
      await H.waitFor(async () => (await p.locator("#rv-comments .bv-c").count()) === 2, { what: "two rows left under Open" });
      await p.locator('[data-ctab="done"]').click();
      await p.locator("#rv-comments .bv-c", { hasText: "Warmer headline" }).waitFor({ timeout: 5000 });
      if (p.errors.length) throw new Error(p.errors.join("\n"));
    } finally { await clearPending(); }
  });

  t("boards-flow", "Boards page: archive, Show archived boards, Bring back, and delete from the card menu", async (ctx) => {
    const bot = await H.botByName("Do-it-all");
    const a = await publish(bot, `Flow archive ${Date.now()}`);
    await approve(a);
    await idle(bot);
    const p = await ctx.newPage("desktop");
    try {
      await H.openApp(p, "view=make");
      const card = () => p.locator(".mk-cell", { hasText: a.title });
      await card().waitFor({ timeout: 10000 });
      await p.locator(`[data-mk-more="${a.id}"]`).click();
      await p.locator(".k-pop .k-mi", { hasText: "Archive" }).click();
      await H.waitFor(async () => (await card().count()) === 0, { what: "the card to leave the grid" });
      if (!(await art(a.id)).archived) throw new Error("the board should be archived on the server");
      if (((await H.api("GET", "/api/artifacts")).body || []).some((x) => x.id === a.id)) throw new Error("an archived board must not be in the normal list");
      if (!((await H.api("GET", "/api/artifacts?archived=1")).body || []).some((x) => x.id === a.id)) throw new Error("?archived=1 should list it");
      await p.locator("[data-mk-archived]", { hasText: "Show archived boards" }).click();
      const row = p.locator(".mk-arow", { hasText: a.title });
      await row.waitFor({ timeout: 10000 });
      await row.locator(`[data-mk-unarch="${a.id}"]`).click();
      await card().waitFor({ timeout: 10000 });
      if ((await art(a.id)).archived) throw new Error("Bring back should unarchive it");
      await H.waitFor(async () => (await p.locator(".mk-arow", { hasText: a.title }).count()) === 0, { what: "the row to leave the archived list" });
      // Delete from the card menu.
      await p.locator(`[data-mk-more="${a.id}"]`).click();
      await p.locator(".k-pop .k-mi", { hasText: "Delete" }).click();
      // Delete asks first, in the app's own dialog, naming the board.
      await p.locator(".k-dialog", { hasText: `Delete ${a.title}?` }).locator("[data-a]", { hasText: /^Delete$/ }).click();
      await H.waitFor(async () => (await card().count()) === 0, { what: "the card to go after Delete" });
      if ((await H.api("GET", `/api/artifacts/${a.id}`)).status !== 404) throw new Error("a deleted board should be gone");
      if (p.errors.length) throw new Error(p.errors.join("\n"));
    } finally { await H.api("DELETE", `/api/artifacts/${a.id}`).catch(() => {}); await clearPending(); }
  });

  // A pending board has the most on screen: the top bar (two thin rows on a phone), the stage and the composer.
  const SIZES = { desktop: { width: 1280, height: 800 }, phone: { width: 390, height: 844 } };
  for (const [name, size] of Object.entries(SIZES)) {
    t("boards-flow", `layout: no sideways scroll, nothing overlaps, the stage has room, at all three text sizes (${name})`, async (ctx) => {
      const bot = await H.botByName("Do-it-all");
      try {
        const a = await publish(bot, `Flow layout ${name} ${Date.now()}`);
        for (const text of ["mockup", "large", "larger"]) {
          const p = await ctx.newPage(name);
          await p.addInitScript((v) => { try { localStorage.setItem("mb-text-size", v); } catch {} }, text);
          await H.openApp(p, `view=review&a=${a.id}`);
          await p.locator(".bv-dock").waitFor({ state: "visible", timeout: 15000 });
          await p.locator("#rv-iframe").waitFor({ timeout: 10000 });
          await H.sleep(600);
          if ((await p.evaluate(() => document.documentElement.getAttribute("data-text"))) !== text) throw new Error(`the text size ${text} was not applied`);
          const m = await p.evaluate(() => {
            const W = innerWidth, Hh = innerHeight, R = (el) => el.getBoundingClientRect();
            const bad = [];
            const visible = (el) => { const r = R(el); return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden"; };
            for (const root of [".bv-top", ".bv-dock"]) {
              const r0 = document.querySelector(root);
              if (!r0) { bad.push(`${root} is missing`); continue; }
              for (const el of [r0, ...r0.querySelectorAll("*")]) {
                if (!visible(el)) continue;
                const r = R(el);
                if (r.right > W + 1 || r.left < -1) bad.push(`${root} ${el.tagName.toLowerCase()}.${String(el.className).split(" ")[0]} runs off the screen (${Math.round(r.left)}..${Math.round(r.right)} of ${W})`);
              }
            }
            const top = R(document.querySelector(".bv-top")), stage = R(document.querySelector(".bv-stage")), dock = R(document.querySelector(".bv-dock"));
            const hit = (x, y) => Math.min(x.right, y.right) - Math.max(x.left, y.left) > 1 && Math.min(x.bottom, y.bottom) - Math.max(x.top, y.top) > 1;
            if (hit(top, stage)) bad.push(`the top bar overlaps the stage (bar bottom ${Math.round(top.bottom)}, stage top ${Math.round(stage.top)})`);
            if (hit(stage, dock)) bad.push(`the dock overlaps the stage (stage bottom ${Math.round(stage.bottom)}, dock top ${Math.round(dock.top)})`);
            if (hit(top, dock)) bad.push("the top bar overlaps the dock");
            return { bad, side: document.documentElement.scrollWidth - W, stageH: stage.height, H: Hh, dockBottom: dock.bottom, topTop: top.top };
          });
          await H.shot(p, `boards-flow-layout-${text}`);
          const problems = [...m.bad];
          if (m.side > 1) problems.push(`the page scrolls sideways by ${m.side}px`);
          if (m.stageH < m.H * 0.6) problems.push(`the stage is only ${Math.round(m.stageH)}px of ${m.H}px (under 60%)`);
          if (m.dockBottom > m.H + 1) problems.push(`the dock is below the screen (${Math.round(m.dockBottom)} of ${m.H})`);
          if (problems.length) throw new Error(`${name}, text size ${text}:\n  - ${problems.join("\n  - ")}`);
          await p.closeAll();
        }
      } finally { await clearPending(); }
    });
  }
};
