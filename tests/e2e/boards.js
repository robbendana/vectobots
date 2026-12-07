// Boards review: one bar on top, the board, a comments panel (at the side on a laptop, a half sheet on a phone) and
// one composer under the board. Pins are drawn by the app over the frame; pinned comments collect as "Not sent yet"
// and go to the Bot with Send, as one note that asks for changes (with Undo). Approve is the one main button; Reject
// and Delete are in the ⋯ menu. The Bot answers under each comment. Reject starts no run; Restore brings it back.
const path = require("path");

module.exports = (t, H) => {
  const EX = path.join(H.ROOT, "docs", "examples", "artifacts");

  // The shared page: it sends the sign-in header with every request. The app now answers a page with no sign-in by sending
  // the browser to /login, not with an HTTP Basic challenge, so a context with only httpCredentials never signs in.
  const page = (ctx, size) => ctx.newPage(size);
  const noSideScroll = (p) => p.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1);
  const art = async (id) => (await H.api("GET", `/api/artifacts/${id}`)).body;
  const comments = async (id) => (await H.api("GET", `/api/artifacts/${id}/comments`)).body || [];
  // The comments panel: closed until the comment button is pressed, on every device. Open it the way a person taps.
  async function openPanel(p) {
    const btn = p.locator(".bv-cbtn");
    await btn.waitFor({ timeout: 10000 });
    if ((await btn.getAttribute("aria-expanded")) !== "true") await btn.click();
    await p.locator("#rv-comments").waitFor({ state: "visible", timeout: 5000 });
  }
  async function closePanel(p) {
    const btn = p.locator(".bv-cbtn");
    if ((await btn.getAttribute("aria-expanded")) === "true") await btn.click();
    await p.locator("#rv-comments").waitFor({ state: "hidden", timeout: 5000 });
  }
  async function tab(p, which) { await openPanel(p); await p.locator(`[data-ctab="${which}"]`).click(); }
  async function menuItem(p, label) {
    await p.locator("[data-rb-menu]").click();
    await p.locator(".k-pop .k-mi", { hasText: label }).click();
  }
  const idle = (bot) => H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });

  async function publish(bot, title, extra = "") {
    const local = `e2e-board-${Date.now()}-${Math.round(Math.random() * 1e6)}.html`;
    await H.sendViaApi(bot.id, `!sh cp "${path.join(EX, "landing-coaching.html")}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type landing-page --note "First cut"${extra}`);
    return H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title), { timeout: 30000, what: `artifact ${title}` });
  }
  // A tap on the board at a share of its width and height (the pin layer is over the frame).
  async function tapBoard(p, fx, fy) {
    const box = await p.locator("#rv-pins").boundingBox();
    await p.locator("#rv-pins").click({ position: { x: box.width * fx, y: Math.min(box.height * fy, 400) } });
  }
  // The pin button in the composer, a tap on the board, the comment, Add.
  async function addPin(p, fx, fy, text) {
    await p.locator(".bv-crow [data-cmt]").click();
    await tapBoard(p, fx, fy);
    await p.locator("#rv-pintext").waitFor({ timeout: 5000 });
    await p.fill("#rv-pintext", text);
    await p.click("[data-pok]");
    await p.locator("#bv-text").waitFor({ timeout: 5000 }); // back to the plain composer
  }
  const sendBtn = (p) => p.locator(".bv-crow [data-bvsend]");
  // Every control in the top bar and the composer is one size: 32 px on a laptop, 36 px on a phone (more with Larger text).
  async function controlHeights(p) {
    return p.evaluate(() => [...document.querySelectorAll(".bv-top .k-btn:not(.sm), .bv-top .k-ibtn, .bv-top .k-select, .bv-crow .k-ibtn, .bv-crow .k-send, .bv-crow .k-btn")]
      .filter((b) => b.offsetParent).map((b) => Math.round(b.getBoundingClientRect().height)));
  }

  t("boards", "comment pins, one note, the Bot's answers, reject and restore (desktop)", async (ctx) => {
    const p = await page(ctx, "desktop");
    const bot = await H.botByName("Do-it-all");
    const other = ((await H.api("GET", "/api/bots")).body || []).find((b) => b.id !== bot.id);
    const title = `E2E board ${Date.now()}`;
    const a = await publish(bot, title, " --height 2400 --phone-height 4200");
    const v1 = (await art(a.id)).versions.find((v) => v.version === 1);
    if (v1.height !== 2400 || v1.phoneHeight !== 4200) throw new Error(`the heights were not kept: ${JSON.stringify(v1)}`);
    await idle(bot);

    // Boards is in the menu, right after Library, and the board is in "Your boards". No Library row.
    await H.openApp(p, "view=library");
    const menu = await p.locator("#nav-main .mb-nav-title").allInnerTexts();
    const li = menu.indexOf("Library");
    if (li < 0 || menu[li + 1] !== "Boards") throw new Error(`the menu should have Boards right after Library: ${menu.join(", ")}`);
    if (await p.locator(".lv-librow").count()) throw new Error("the Library must not have a Boards row");
    await p.click('#nav-main [data-view="make"]');
    await p.locator(".mk-item", { hasText: title }).waitFor({ timeout: 10000 });
    const kinds = await p.locator(".mk-tile b").allInnerTexts();
    if (kinds[0] !== "Design" || kinds[1] !== "Dashboard") throw new Error(`New board should offer Design, then Dashboard: ${kinds.join(", ")}`);
    if (/\bMake\b/.test(await p.locator(".mk-top, .lv-lbl").allInnerTexts().then((x) => x.join(" ")))) throw new Error("\"Make\" must not be a place word");

    // One bar: Back, the title, Desktop or Phone, the version, Comments, ⋯ and Approve. The frame is drawn at the page's height.
    await H.openApp(p, `view=review&a=${a.id}`);
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    for (const sel of ["[data-back]", '.bv-top [data-mode="desktop"]', ".bv-cbtn", "[data-rb-menu]", '.bv-decide [data-act="approve"]']) {
      if (!(await p.locator(sel).first().isVisible())) throw new Error(`the top bar is missing ${sel}`);
    }
    if ((await p.locator(".bv-top").evaluate((el) => el.getBoundingClientRect().height)) > 60) throw new Error("a laptop has one bar on top, not two");
    const hs = await controlHeights(p);
    if (!hs.length || hs.some((h) => h !== hs[0])) throw new Error(`the controls should all be one height: ${hs.join(", ")}`);
    if ((await p.getAttribute("#rv-iframe", "scrolling")) !== "no") throw new Error("a frame with a known height must not scroll inside");
    if ((await p.locator("#rv-frame").evaluate((el) => el.offsetHeight)) !== 2400) throw new Error("the frame is not drawn at the page's height");
    if (!/Tell Do-it-all what to change/.test(await p.getAttribute("#bv-text", "placeholder"))) throw new Error("the composer should say what it is for");

    // Two pins collect under "Not sent yet". Approve with pins not sent is held back; Send makes ONE note that asks for changes.
    await addPin(p, 0.3, 0.25, "Make the headline warmer");
    await addPin(p, 0.75, 0.6, "Price in pesos too");
    await sendBtn(p).filter({ hasText: "Ask for changes" }).filter({ hasText: "2" }).waitFor({ timeout: 5000 });
    if ((await p.locator(".rv-pin.draft").count()) !== 2) throw new Error("two draft pins should show");
    await openPanel(p);
    await p.locator(".bv-c.draft", { hasText: "Price in pesos too" }).waitFor({ timeout: 5000 });
    // The panel sits beside the board; it never covers it.
    const [stage, panel] = await Promise.all([p.locator(".bv-stage").boundingBox(), p.locator(".bv-panel").boundingBox()]);
    if (stage.x + stage.width > panel.x + 1) throw new Error("the comments panel must not cover the board on a laptop");
    await H.shot(p, "boards-01-two-drafts");
    // A draft can be removed and added again.
    await p.locator(".bv-c.draft", { hasText: "Price in pesos too" }).locator("[data-dremove]").click();
    if ((await p.locator(".rv-pin.draft").count()) !== 1) throw new Error("Remove should take the draft pin away");
    await addPin(p, 0.75, 0.6, "Price in pesos too");
    await p.locator('.bv-decide [data-act="approve"]').click();
    await p.locator("#toast", { hasText: "not sent yet" }).waitFor({ timeout: 5000 });
    if ((await art(a.id)).status !== "pending") throw new Error("Approve with comments not sent must not decide");
    const before = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
    await sendBtn(p).click();
    await H.waitFor(async () => (await art(a.id)).status === "changes", { what: "Send to ask for changes" });
    await H.waitFor(async () => (await p.locator(".rv-pin:not(.draft)").count()) === 2, { what: "two sent pins" });
    const note = await H.waitFor(async () => { const n = (await H.messages(bot.id)).filter((m) => m.id > before && m.role === "user" && /Make the headline warmer/.test(m.text)); return n.length ? n : null; }, { timeout: 25000, what: "one note for the Bot (after the 10 second hold)" });
    if (note.length !== 1 || !/Price in pesos too/.test(note[0].text)) throw new Error(`the comments should arrive as one note: ${JSON.stringify(note.map((m) => m.text))}`);
    // The chat shows a plain card: no numbers, no commands. The Bot (the fake one echoes its prompt) got the spot and how to answer.
    if (/% across|botctl|\[comment/.test(note[0].text)) throw new Error(`the chat must not show the Bot's instructions: ${note[0].text}`);
    const told = await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.id > note[0].id && m.role === "bot" && /botctl artifact reply/.test(m.text)), { timeout: 25000, what: "the Bot's own version of the note" });
    if (!/\d+% across, \d+% down/.test(told.text)) throw new Error("the Bot should get the spot in words");
    if (await p.locator(".bv-decide [data-act]").count()) throw new Error("a decided board has no Approve");

    // A comment is at most 500 characters, and a batch can't be empty.
    if ((await H.api("POST", `/api/artifacts/${a.id}/comments`, { version: 1, view: "desktop", comments: [{ text: "x".repeat(501) }] })).status !== 400) throw new Error("a 501-character comment must be refused");
    if ((await H.api("POST", `/api/artifacts/${a.id}/comments`, { version: 1, view: "desktop", comments: [] })).status !== 400) throw new Error("an empty batch must be refused");
    if ((await H.api("POST", `/api/artifacts/${a.id}/comments`, { version: 1, view: "tablet", comments: [{ text: "x" }] })).status !== 400) throw new Error("an unknown view must be refused");

    // The Bot answers under each comment; only the maker Bot, at most 60 words.
    await idle(bot);
    const c1 = (await comments(a.id)).find((c) => /warmer/.test(c.text));
    const ok = H.botctl(bot.id, "artifact", "reply", String(c1.id), "Done. Warmer words in v2.");
    if (ok.code !== 0) throw new Error(`the maker Bot's answer failed: ${ok.out}`);
    if (other) {
      const no = H.botctl(other.id, "artifact", "reply", String(c1.id), "Not mine to answer.");
      if (no.code === 0 || !/another Bot/.test(no.out)) throw new Error(`another Bot must not answer: ${no.out}`);
    }
    const long = H.botctl(bot.id, "artifact", "reply", String(c1.id), Array(61).fill("word").join(" "));
    if (long.code === 0) throw new Error("an answer over 60 words must be refused");
    // A tap on the pin opens its row in the panel, with the Bot's answer under it.
    await H.waitFor(async () => /Warmer words in v2/.test(await p.locator("#rv-comments").innerText()), { what: "the answer in the Comments panel" });
    await p.locator(`.rv-pin[data-pin="c${c1.id}"]`).click();
    await p.locator(".bv-c.sel", { hasText: "Warmer words in v2" }).waitFor({ timeout: 5000 });
    await H.shot(p, "boards-02-answer-under-pin");

    // Mark as done moves it to Done and folds its pin away; Open again brings it back.
    await p.locator(`#rv-comments [data-cclose="${c1.id}"]`).click();
    await H.waitFor(async () => (await p.locator(`.rv-pin[data-pin="c${c1.id}"]`).count()) === 0, { what: "the done pin to fold away" });
    if (!(await comments(a.id)).find((c) => c.id === c1.id).closed) throw new Error("Mark as done should close the comment");
    await tab(p, "done");
    await p.locator(`#rv-comments [data-pin="c${c1.id}"], #rv-comments [data-cid="${c1.id}"]`).first().click();
    await p.locator(`#rv-comments [data-cclose="${c1.id}"]`, { hasText: "Open again" }).click();
    await p.locator(`.rv-pin[data-pin="c${c1.id}"]`).waitFor({ timeout: 5000 });
    await tab(p, "open");

    // v2: the old pins turn grey and stay where they were. The new version is ready to review again.
    await idle(bot);
    const local = `e2e-board-v2-${Date.now()}.html`;
    await H.sendViaApi(bot.id, `!sh cp "${path.join(EX, "landing-coaching.html")}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type landing-page --note "Warmer" --id ${a.id} --height 2400`);
    await H.waitFor(async () => (await art(a.id)).currentVersion === 2, { timeout: 30000, what: "v2" });
    await H.waitFor(async () => (await p.locator(".rv-pin.old").count()) === 2, { what: "two grey pins from v1" });
    await p.locator('.bv-decide [data-act="approve"]').waitFor({ timeout: 10000 });
    await H.shot(p, "boards-03-v2-grey-pins");

    // Undo: a typed note sent with Send asks for changes; Undo on the toast takes it back. Nothing reaches the Bot.
    await idle(bot);
    const before1 = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
    await p.fill("#bv-text", "Undo me");
    await sendBtn(p).click();
    await H.waitFor(async () => (await art(a.id)).status === "changes", { what: "status changes before the undo" });
    await p.locator("#toast [data-undo]").click();
    await H.waitFor(async () => (await art(a.id)).status === "pending", { what: "the undo to put the board back to review" });
    await p.locator('.bv-decide [data-act="approve"]').waitFor({ timeout: 10000 });
    await H.sleep(11000); // past the 10 second hold
    if ((await H.messages(bot.id)).filter((m) => m.id > before1).some((m) => m.role === "user")) throw new Error("an undone verdict must not reach the Bot");

    // Reject is in the ⋯ menu and asks first. No run starts, the board leaves "Your boards", and Restore brings it back.
    await idle(bot);
    const before3 = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
    // A pin not sent yet is dropped by Reject (the dialog says so), and nothing is left to send afterwards.
    await addPin(p, 0.4, 0.4, "Dropped by Reject");
    // The ⋯ menu: Esc closes it and gives the focus back to its button; Hide comment pins hides the sent pins.
    await p.locator("[data-rb-menu]").click();
    await p.locator(".k-pop").waitFor({ timeout: 5000 });
    await p.keyboard.press("Escape");
    await p.locator(".k-pop").waitFor({ state: "detached", timeout: 5000 });
    if (!(await p.evaluate(() => document.activeElement?.matches("[data-rb-menu]")))) throw new Error("Esc should give the focus back to the ⋯ button");
    await menuItem(p, "Hide comment pins");
    await H.waitFor(async () => (await p.locator(".rv-pin:not(.draft)").count()) === 0, { what: "Hide comment pins to hide the sent pins" });
    await menuItem(p, "Show comment pins");
    await H.waitFor(async () => (await p.locator(".rv-pin:not(.draft)").count()) > 0, { what: "Show comment pins to bring them back" });
    await menuItem(p, "Reject this version");
    await p.locator(".k-dialog", { hasText: "not sent will be dropped" }).waitFor({ timeout: 5000 });
    await p.fill("#bv-why", "Not the direction I want.");
    await p.locator(".k-dialog [data-a]", { hasText: "Reject" }).click();
    await H.waitFor(async () => (await art(a.id)).status === "rejected", { what: "status rejected" });
    await H.sleep(11500); // past the 10 second hold: still nothing for the Bot
    const after = (await H.messages(bot.id)).filter((m) => m.id > before3);
    if (after.length) throw new Error(`Reject must not start a run: ${JSON.stringify(after.map((m) => m.text))}`);
    if ((await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working) throw new Error("Reject must not wake the Bot");
    if (await p.locator(".bv-decide [data-act]").count()) throw new Error("a rejected board has no Approve");
    if (await p.locator(".bv-crow [data-cmt]").count()) throw new Error("a rejected board takes no new pins");
    if (await p.locator(".rv-pin.draft").count()) throw new Error("Reject should drop the pins not sent");
    if (/\d/.test(await sendBtn(p).innerText())) throw new Error("after Reject nothing is left to send");
    const late = await H.api("POST", `/api/artifacts/${a.id}/comments`, { version: 2, view: "desktop", comments: [{ text: "One more thing" }] });
    if (late.status !== 409) throw new Error(`a comment on a rejected board must be refused, got ${late.status}`);
    await H.shot(p, "boards-04-rejected");
    await H.openApp(p, "view=make");
    await p.locator(".mk-top").waitFor({ timeout: 10000 });
    await H.sleep(500);
    if (await p.locator(".mk-item", { hasText: title }).count()) throw new Error("a rejected board must leave Your boards");
    await H.openApp(p, "view=review");
    await p.getByRole("button", { name: /^Rejected/ }).click();
    await p.locator(".rv-item", { hasText: title }).click();
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    await menuItem(p, "Restore");
    await H.waitFor(async () => (await art(a.id)).status === "pending", { what: "Restore to make it ready to review" });
    await H.waitFor(() => p.locator('.bv-decide [data-act="approve"]').isEnabled(), { what: "Approve to work after Restore" });
    if (p.errors.length) throw new Error(p.errors.join("\n"));
    await p.closeAll();
  });

  t("boards", "the bars, pins, comments sheet and menu on a phone", async (ctx) => {
    const p = await page(ctx, "phone");
    const bot = await H.botByName("Do-it-all");
    await idle(bot);
    const title = `E2E phone board ${Date.now()}`;
    const a = await publish(bot, title, " --height 2400 --phone-height 4200");
    await H.openApp(p, `view=review&a=${a.id}`);
    await p.waitForSelector("#rv-iframe", { timeout: 10000 });
    if ((await p.locator("#rv-frame").evaluate((el) => el.offsetHeight)) !== 4200) throw new Error("the phone frame should be drawn at the phone height");
    // The board gets most of the screen: the two thin bars and the composer take at most a quarter of it.
    const stageH = await p.locator(".bv-stage").evaluate((el) => el.getBoundingClientRect().height);
    if (stageH < 844 * 0.7) throw new Error(`the board should get most of the phone screen, it gets ${Math.round(stageH)} px`);
    const hs = await controlHeights(p);
    if (!hs.length || hs.some((h) => Math.abs(h - hs[0]) > 2 || h < 36)) throw new Error(`phone controls should all be one height, at least 36 px: ${hs.join(", ")}`);
    if (!(await noSideScroll(p))) throw new Error("the review page scrolls sideways on a phone");
    await addPin(p, 0.5, 0.1, "Shorter title on the phone");
    await sendBtn(p).filter({ hasText: "Ask for changes" }).filter({ hasText: "1" }).waitFor({ timeout: 5000 });
    // The comments sheet covers only the lower part of the screen; the board stays above it.
    await openPanel(p);
    const sheet = await p.locator(".bv-panel").boundingBox();
    if (sheet.y < 844 * 0.35) throw new Error("the comments sheet should leave the board visible above it");
    await H.shot(p, "boards-05-phone");
    await closePanel(p);
    await sendBtn(p).click();
    await H.waitFor(async () => (await comments(a.id)).some((c) => c.view === "phone" && /Shorter title/.test(c.text)), { what: "the phone comment" });
    // A comment made on the laptop shows in the list on the phone, tagged Desktop.
    const lap = await H.api("POST", `/api/artifacts/${a.id}/comments`, { version: 1, view: "desktop", comments: [{ x: 0.2, y: 0.1, text: "From the laptop" }] });
    if (!lap.ok) throw new Error("the laptop comment failed");
    await openPanel(p);
    await H.waitFor(async () => /From the laptop/.test(await p.locator("#rv-comments").innerText()), { what: "the laptop comment in the phone list" });
    if (!/Desktop/.test(await p.locator(".bv-c", { hasText: "From the laptop" }).innerText())) throw new Error("the laptop comment should be tagged Desktop");
    await closePanel(p);
    // The ⋯ menu is a sheet from the bottom on a phone, with Cancel.
    await p.locator("[data-rb-menu]").click();
    const pop = p.locator(".k-pop.sheet");
    await pop.waitFor({ timeout: 5000 });
    await H.sleep(400); // the sheet slides up
    const pb = await pop.boundingBox();
    if (Math.abs(pb.y + pb.height - 844) > 2 || pb.width < 380) throw new Error("the menu should be a full-width sheet at the bottom on a phone");
    await pop.locator(".k-mcancel").click();
    await pop.waitFor({ state: "detached", timeout: 5000 });
    if (p.errors.length) throw new Error(p.errors.join("\n"));
    await p.closeAll();
    await clearPending();
  });

  // D0 (Nov 20): a board must hold still while it is looked at and captured. Capture tools resize the window, change focus and take many
  // pictures; none of that may reload the board's page, move its frame, or change a single pixel of it. Checked on a laptop and a phone,
  // light and dark, at 1x, 1.25x and 1.5x pixel scale.
  for (const [size, theme, dpr] of [["laptop", "dark", 1], ["laptop", "light", 1.25], ["laptop", "dark", 1.5], ["phone", "light", 2]]) {
    t("boards", `a board holds still while it is captured (${size}, ${theme}, ${dpr}x)`, async (ctx) => {
      const crypto = require("crypto");
      const bot = await H.botByName("Do-it-all");
      const art = await publish(bot, `E2E still ${size} ${theme} ${dpr}`);
      const p = await ctx.newPage(size, { colorScheme: theme, deviceScaleFactor: dpr });
      await p.addInitScript((th) => { try { localStorage.setItem("mb-theme", th); } catch { /* no storage */ } }, theme);
      await p.goto(`${H.BASE}/#view=review&a=${art.id}`);
      await p.locator("#rv-iframe").waitFor({ timeout: 15000 });
      await p.waitForTimeout(1500);
      await p.evaluate(() => {
        window.__still = { loads: 0, swaps: 0 };
        const f = document.getElementById("rv-iframe"); f.__keep = true; f.addEventListener("load", () => window.__still.loads++);
        new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.nodeType === 1 && (n.id === "rv-iframe" || n.querySelector?.("#rv-iframe"))) window.__still.swaps++; })
          .observe(document.getElementById("rv-stage-wrap"), { childList: true, subtree: true });
      });
      const shotHash = async () => crypto.createHash("md5").update(await p.locator("#rv-stage").screenshot()).digest("hex");
      const first = await shotHash();
      // What a capture tool does: blur and focus, page hidden and shown, a burst of window resizes, then many pictures.
      await p.evaluate(() => { dispatchEvent(new Event("blur")); document.dispatchEvent(new Event("visibilitychange")); dispatchEvent(new Event("focus")); });
      const vp = p.viewportSize();
      for (const dh of [1, 40, 400, 0]) { await p.setViewportSize({ width: vp.width, height: vp.height + dh }); await p.waitForTimeout(150); }
      await p.setViewportSize(vp);
      await p.waitForTimeout(600);
      const seen = new Set([first]);
      for (let i = 0; i < 12; i++) { seen.add(await shotHash()); await p.waitForTimeout(120); }
      const s = await p.evaluate(() => ({ ...window.__still, same: document.getElementById("rv-iframe")?.__keep === true }));
      if (!s.same || s.swaps || s.loads) throw new Error(`the board's page was rebuilt while it was captured (kept ${s.same}, rebuilt ${s.swaps}, reloaded ${s.loads})`);
      if (seen.size > 1) { await H.shot(p, `board-still-${size}-${theme}`); throw new Error(`the board's pixels changed between pictures (${seen.size} different pictures of 13)`); }
      await p.closeAll();
      await H.api("DELETE", `/api/artifacts/${art.id}`);
    });
  }

  // The review checks leave boards waiting for a verdict, and a waiting board makes its Bot's face say "needs you".
  // The jobs checks that run next read Do-it-all's face, so the boards still waiting go to the Trash here.
  async function clearPending() {
    for (const x of (await H.api("GET", "/api/artifacts")).body || []) {
      if (x.status === "pending") await H.api("DELETE", `/api/artifacts/${x.id}`);
    }
    await H.waitFor(async () => !((await H.api("GET", "/api/artifacts")).body || []).some((x) => x.status === "pending"), { what: "no board left waiting" });
  }
};
