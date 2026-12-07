// Edit and try again on messages: the pencil, Try again, the "Earlier versions" panel (overlay on a small window, remembered width, Esc, Back).
module.exports = (t, H) => {
  const botAuth = () => ({ headers: { Authorization: "Bearer " + H.BOT_TOKEN }, noAuth: true });
  const rest = async (b) => { await H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((x) => x.id === b.id)?.working, { what: "the Bot to rest" }); };
  const ask = async (b, text) => {
    const sent = await H.api("POST", `/api/bots/${b.id}/messages`, { text });
    await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.role === "bot" && m.text.includes(text)), { what: "the Bot's answer" });
    await rest(b);
    return sent.body.id;
  };
  const msg = async (b, id) => (await H.messages(b.id)).find((m) => m.id === id);

  t("edit and try again", "editing your last message keeps both texts, replaces the answer in place, and leaves no stray tick", async () => {
    const b = await H.botByName("Do-it-all");
    const id = await ask(b, "edit-one");
    const n = (await H.messages(b.id)).length;
    const bad = await H.api("POST", `/api/messages/${id}/edit`, { text: "   " });
    if (bad.status !== 400) throw new Error("empty text should be refused, got " + bad.status);
    for (const [path, body] of [[`/api/messages/${id}/edit`, { text: "sneaky" }], [`/api/messages/${id}/retry`, {}]]) {
      const r = await H.api("POST", path, body, botAuth());
      if (r.status !== 403) throw new Error(`a Bot must get 403 on ${path}, got ${r.status}`);
    }
    if ((await H.api("GET", `/api/messages/${id}/versions`, undefined, botAuth())).status !== 403) throw new Error("a Bot must not read the versions");
    const r = await H.api("POST", `/api/messages/${id}/edit`, { text: "edit-two" });
    if (!r.ok || r.body.text !== "edit-two" || r.body.versions !== 1) throw new Error("edit not saved: " + JSON.stringify(r.body));
    await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.role === "bot" && /Echo:[\s\S]*edit-two/.test(m.text)), { what: "an answer to the new words" });
    await rest(b);
    const list = await H.messages(b.id);
    if (list.length !== n) throw new Error(`the new answer must take the old one's place (had ${n}, now ${list.length})`);
    const v = (await H.api("GET", `/api/messages/${id}/versions`)).body.versions;
    if (v.length !== 2 || v[0].text !== "edit-one" || v[1].text !== "edit-two" || !v[1].current || v[1].at < v[0].at) throw new Error("versions wrong: " + JSON.stringify(v));
    const q = await msg(b, id);
    if ((q.reactions || []).some((x) => x.emoji === "✅")) throw new Error("a stray tick is left on the question");
    const old = list.find((m) => m.role === "bot");
    const no = await H.api("POST", `/api/messages/${old.id}/edit`, { text: "mine" });
    if (no.status !== 400) throw new Error("a Bot message must not be editable, got " + no.status);
    const earlier = list.filter((m) => m.role === "user" && m.typed && m.id !== id)[0];
    if (earlier && (await H.api("POST", `/api/messages/${earlier.id}/edit`, { text: "old news" })).status !== 400) throw new Error("only the last typed message can be edited");
  });

  t("edit and try again", "try again puts a fresh answer in the same bubble, keeps the old one, and a double tap runs once", async () => {
    const b = await H.botByName("Do-it-all");
    const qid = await ask(b, "retry-one");
    const last = (await H.messages(b.id)).filter((m) => m.role === "bot").pop();
    const n = (await H.messages(b.id)).length;
    const [a, c] = await Promise.all([H.api("POST", `/api/messages/${last.id}/retry`, {}), H.api("POST", `/api/messages/${last.id}/retry`, {})]);
    if (!(a.ok ^ c.ok)) throw new Error(`exactly one of two quick taps should run: ${a.status} and ${c.status}`);
    await H.waitFor(async () => ((await H.messages(b.id)).find((m) => m.id === last.id) || {}).versions === 1, { what: "the new answer" });
    await rest(b);
    const after = await H.messages(b.id);
    if (after.length !== n) throw new Error("try again must not add a bubble");
    if (after.find((m) => m.id === last.id).versions !== 1) throw new Error("two runs happened");
    if (((await msg(b, qid)).reactions || []).some((x) => x.emoji === "✅")) throw new Error("a stray tick is left on the question");
    const old = after.find((m) => m.role === "bot" && m.id !== last.id);
    if (old && ![400, 409].includes((await H.api("POST", `/api/messages/${old.id}/retry`, {})).status)) throw new Error("only the last answer can be tried again");
    const vs = (await H.api("GET", `/api/messages/${last.id}/versions`)).body.versions;
    const rm = await H.api("DELETE", `/api/messages/${last.id}/versions/${vs[0].id}`);
    if (!rm.ok || (await H.api("GET", `/api/messages/${last.id}/versions`)).body.versions.length !== 1) throw new Error("the earlier version was not removed");
  });

  const SIZES = [["laptop", "laptop", 1280, 633], ["phone", "phone", 412, 915]];
  for (const [theme, text] of [["light", "normal"], ["light", "larger"], ["dark", "normal"]]) for (const [name, size, w, h] of SIZES) {
    t("edit and try again", `the real screens work at ${name}, ${theme}, ${text} text`, async ({ newPage }) => {
      const page = await newPage(size, { colorScheme: theme });
      await page.setViewportSize({ width: w, height: h });
      await page.addInitScript((tx) => { try { localStorage.removeItem("mb.revisions.width"); if (tx === "larger") localStorage.setItem("mb-text-size", "larger"); else localStorage.removeItem("mb-text-size"); } catch {} }, text);
      await H.openApp(page);
      const b = await H.openChat(page, "Do-it-all");
      const tag = `${theme}-${text}-${name}`;
      const shot = (s) => H.shot(page, `edit-retry-${s}-${theme}-${text}`);
      const id = await ask(b, `pencil-${tag}`);
      await page.evaluate((bid) => MB.openBot(bid), b.id);
      await H.sleep(600);
      const row = page.locator(`#messages .msg-row.user[data-id="${id}"]`);
      await row.scrollIntoViewIfNeeded();
      if (name === "laptop") {
        await row.hover();
        await shot("1-pencil");
        await row.locator(".rev-edit").click();
      } else {
        // A real tap on your own message opens the menu; Edit is a row in it.
        await row.locator(".bubble").tap();
        await page.waitForSelector("#react-picker .rev-pick-edit");
        await shot("1-menu");
        await page.locator("#react-picker .rev-pick-edit").tap();
      }
      await page.waitForSelector("#rev-panel:not([hidden]) #rev-text");
      await H.sleep(300);
      await shot("2-edit-box");
      if ((await page.textContent("#rev-panel h2")) !== "Edit your message") throw new Error("the panel should be titled Edit your message while the box is open");
      if (await page.locator("#rev-panel .rev-row, #rev-panel .rev-none").count()) throw new Error("with no versions yet only the box and its two buttons show");
      if (name === "phone") { const fs = await page.evaluate(() => parseFloat(getComputedStyle(document.getElementById("rev-text")).fontSize)); if (fs < 16) throw new Error("the edit box needs 16px on a phone, got " + fs); }
      // Esc keeps typed words (and says so); with nothing typed it closes.
      await page.fill("#rev-text", `edited-${tag}`);
      await page.keyboard.press("Escape");
      if (!(await page.locator("#rev-panel #rev-text").isVisible()) || (await page.inputValue("#rev-text")) !== `edited-${tag}`) throw new Error("Esc must not throw typed words away");
      await page.fill("#rev-text", `edited-${tag}`);
      await page.keyboard.press("Control+Enter");
      await page.waitForSelector("#rev-panel", { state: "hidden" });
      await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.role === "bot" && m.text.includes(`edited-${tag}`)), { what: "the new answer" });
      await rest(b); await H.sleep(500);
      // The pencil is gone from older messages; the last answer says "Try again" in words.
      const again = page.locator("#messages .msg-row.bot .rev-again").last();
      await again.waitFor({ state: "attached" });
      if (!/Try again/.test(await again.textContent())) throw new Error("Try again must be a word, not only an icon");
      await page.evaluate(() => document.querySelectorAll("#messages .msg-row.bot .actions").forEach((a) => a.style.setProperty("opacity", "1")));
      await again.scrollIntoViewIfNeeded();
      await shot("3-try-again");
      await again.click();
      await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.role === "bot" && m.versions === 1), { what: "the answer tried again" });
      await rest(b); await H.sleep(700);
      // Earlier versions: open from the mark under your message, remove one with one confirm.
      await page.locator(`#messages .msg-row.user[data-id="${id}"] .rev-badge`).click();
      await page.waitForSelector("#rev-panel:not([hidden]) .rev-row");
      await H.sleep(300);
      const title = await page.textContent("#rev-panel h2");
      if (title !== "Earlier versions") throw new Error("the panel title should be Earlier versions, got " + title);
      await shot("4-versions");
      await page.locator("#rev-panel .rev-rm").first().click();
      await page.waitForSelector(".k-dialog");
      await shot("5-remove");
      await page.locator(".k-dialog .k-btn.danger").click();
      await page.waitForFunction(() => !document.querySelector("#rev-panel .rev-rm"));
      // Esc closes it.
      await page.keyboard.press("Escape");
      if (await page.locator("#rev-panel").isVisible()) throw new Error("Esc should close the panel");
      // A chat whose last reply answered a routine has no Try again, and no pencil on the old message.
      await page.evaluate(([bid]) => { const l = messages[bid]; l.push({ id: 99001, botId: bid, role: "routine", text: "Morning report", at: Date.now() }, { id: 99002, botId: bid, role: "bot", text: "Nothing new today.", at: Date.now() }); render(); }, [b.id]);
      await H.sleep(300);
      if (await page.locator("#messages .rev-again").count()) throw new Error("a routine report must not offer Try again");
      if (await page.locator("#messages .rev-edit").count()) throw new Error("an old message must not offer Edit");
      await page.locator("#messages").evaluate((el) => { el.scrollTop = el.scrollHeight; });
      await shot("6-no-try-again");
      // After a card, the answer is below the card.
      await page.evaluate(([bid]) => { const l = messages[bid]; l.push({ id: 99003, botId: bid, role: "bot", text: "", question: { title: "Send it?", options: ["Send", "Do not send"] }, at: Date.now() }, { id: 99004, botId: bid, role: "bot", text: "Sent.", at: Date.now() }); render(); }, [b.id]);
      await H.sleep(300);
      await page.locator("#messages").evaluate((el) => { el.scrollTop = el.scrollHeight; });
      await shot("8-answer-below-card");
      if (name === "laptop") {
        // The panel and About are never open together.
        await page.evaluate((bid) => { messages[bid] = messages[bid].filter((m) => m.id < 99000); render(); }, b.id);
        await page.evaluate(() => openDetails());
        await page.waitForSelector("#details:not([hidden])");
        await page.evaluate(([bid, i]) => MB.revisions.open(bid, i, false), [b.id, id]);
        await page.waitForSelector("#rev-panel:not([hidden])");
        if (!(await page.locator("#details").isHidden())) throw new Error("About must close when the panel opens");
        await H.sleep(300);
        await shot("7-beside-about");
        await page.evaluate(() => openDetails());
        if (await page.locator("#rev-panel").isVisible()) throw new Error("the panel must close when About opens");
      }
    });
  }

  t("edit and try again", "the panel floats over a small window, sits beside a wide one, remembers its width, resets on double-click, closes on Back and when you leave the chat", async ({ newPage }) => {
    const page = await newPage("desktop");
    await page.setViewportSize({ width: 1500, height: 800 });
    await page.addInitScript(() => { try { localStorage.removeItem("mb.revisions.width"); } catch {} });
    await H.openApp(page);
    const b = await H.openChat(page, "Do-it-all");
    await H.sleep(300);
    const id = (await H.messages(b.id)).filter((m) => m.role === "user").pop().id;
    const open = () => page.evaluate(([bid, i]) => MB.revisions.open(bid, i, false), [b.id, id]);
    const wdt = () => page.evaluate(() => document.getElementById("rev-panel").getBoundingClientRect().width);
    await open();
    await page.waitForSelector("#rev-panel:not([hidden])");
    if ((await page.evaluate(() => getComputedStyle(document.getElementById("rev-panel")).position)) === "fixed") throw new Error("a wide window should keep the panel beside the chat");
    if (Math.round(await wdt()) !== 360) throw new Error("the first width should be 360");
    const grip = await page.locator(".rev-grip").boundingBox();
    await page.mouse.move(grip.x + 3, grip.y + 100); await page.mouse.down(); await page.mouse.move(grip.x - 120, grip.y + 100, { steps: 6 }); await page.mouse.up();
    const w2 = await wdt();
    if (w2 < 440) throw new Error("dragging left should widen the panel, got " + w2);
    await page.keyboard.press("Escape");
    await open();
    if (Math.abs((await wdt()) - w2) > 1) throw new Error("the width was not remembered");
    await page.locator(".rev-grip").dblclick();
    if (Math.round(await wdt()) !== 360) throw new Error("double-click should reset to 360");
    // Back closes it.
    await page.goBack();
    await H.sleep(300);
    if (await page.locator("#rev-panel").isVisible()) throw new Error("Back should close the panel");
    // Leaving the chat for a page closes it.
    await open();
    await page.waitForSelector("#rev-panel:not([hidden])");
    await page.evaluate(() => MB.openView("library"));
    await H.sleep(600);
    if (await page.locator("#rev-panel").isVisible()) throw new Error("the panel should close when you leave the chat");
    if ((await page.evaluate(() => MB.state.view)) !== "library") throw new Error("leaving the chat must show the page you chose, not bounce back to the chat");
    await H.openChat(page, "Do-it-all");
    await open();
    await page.setViewportSize({ width: 900, height: 700 });
    await H.sleep(300);
    if ((await page.evaluate(() => getComputedStyle(document.getElementById("rev-panel")).position)) !== "fixed") throw new Error("a small window should float the panel over the chat");
  });

  t("edit and try again", "the edit box hides the Replying-to line and puts it back when saving", async ({ newPage }) => {
    const b = await H.botByName("Do-it-all");
    const line = "Replying to Do-it-all: \u201chello there\u201d\n";
    const sent = await H.api("POST", `/api/bots/${b.id}/messages`, { text: line + "quote-edit" });
    await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.role === "bot" && m.text.includes("quote-edit")), { what: "the Bot's answer" });
    await rest(b);
    const page = await newPage("desktop");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await H.sleep(400);
    await page.evaluate(([bid, i]) => MB.revisions.open(bid, i, true), [b.id, sent.body.id]);
    await page.waitForSelector("#rev-text");
    if ((await page.inputValue("#rev-text")) !== "quote-edit") throw new Error("the box must not show the Replying-to line, got " + (await page.inputValue("#rev-text")));
    await page.fill("#rev-text", "quote-edit-two");
    await page.keyboard.press("Control+Enter");
    await H.waitFor(async () => ((await msg(b, sent.body.id)) || {}).text === line + "quote-edit-two", { what: "the saved words with their quote" });
  });
};
