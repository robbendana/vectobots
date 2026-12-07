// Select and reply: select words in a Bot's message, reply to exactly that text. Bot chat (laptop and phone) and a group chat.
const fs = require("fs");
const os = require("os");
const path = require("path");

module.exports = (t, H) => {
  // Selects the words `needle` inside the last Bot bubble that holds them, the way dragging would.
  const select = (page, needle) => page.evaluate((n) => {
    const bubbles = [...document.querySelectorAll(".msg-row.bot .bubble")].filter((b) => b.textContent.includes(n));
    const b = bubbles[bubbles.length - 1], w = document.createTreeWalker(b, NodeFilter.SHOW_TEXT);
    for (let node; (node = w.nextNode());) {
      const i = node.textContent.indexOf(n);
      if (i < 0) continue;
      const r = document.createRange(); r.setStart(node, i); r.setEnd(node, i + n.length);
      b.scrollIntoView({ block: "center" }); const s = getSelection(); s.removeAllRanges(); s.addRange(r); return true;
    }
    return false;
  }, needle);
  // Select, then press Reply. A live redraw of the chat (a late status line, a reaction) drops a selection made in the same moment, by design,
  // so when the button does not appear the words are selected again; a person would do the same. Gives up after five tries with the plain timeout error.
  const pick = async (page, needle) => {
    for (let i = 0; i < 5; i++) {
      await select(page, needle);
      if (await page.waitForSelector("#q-pill", { timeout: 2500 }).then(() => true, () => false)) return void (await page.click("#q-pill"));
      await H.sleep(600);
    }
    throw new Error(`the Reply button never appeared for "${needle}"`);
  };
  const LONG = "I checked the March invoices. The export rounds tax per line, the sheet rounds it once per invoice. I can make the export match the sheet.";
  const KEY = "The export rounds tax per line, the sheet rounds it once per invoice.";

  for (const device of ["desktop", "phone"]) {
    t("select and reply", `a Bot chat on the ${device}: select, Reply, quote card, send, quote in the bubble, the Bot reads it`, async ({ newPage }) => {
      const page = await newPage(device);
      await H.openApp(page);
      const b = await H.openChat(page, "Do-it-all");
      await page.fill("#input", LONG); await page.click("#send");
      await page.waitForFunction((w) => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((x) => x.textContent.includes(w)), "Echo: I checked", { timeout: 20000 });
      await H.sleep(1500); // the chat redraws a few times as the Bot finishes
      if (!(await select(page, KEY))) throw new Error("could not select");
      const btn = device === "phone" ? ".q-dock .q-go" : "#q-pill";
      await page.waitForSelector(btn, { timeout: 3000 });
      if (device === "phone" && await page.locator("#q-pill").count()) throw new Error("the phone shows the floating button too");
      if (device !== "phone" && await page.locator(".q-dock").count()) throw new Error("the laptop shows the strip");
      const box = await page.locator(btn).boundingBox();
      if (box.x < 0 || box.x + box.width > page.viewportSize().width) throw new Error("the Reply button is off the screen");
      if (device === "phone" && box.height < 44) throw new Error(`the Reply button is ${box.height}px tall`);
      await H.shot(page, `select-reply-${device}-select`);
      await page.click(btn);
      await page.waitForSelector(".q-cards .q-card", { timeout: 3000 });
      const card = await page.locator(".q-cards .q-card .q-t").innerText();
      if (card.replace(/\s+/g, " ") !== KEY) throw new Error("the quote card says: " + card);
      if (await page.locator(".q-pill, .q-dock").count()) throw new Error("the button stays after tapping it");
      await page.waitForSelector(".q-ir .q-ir-in", { state: "visible", timeout: 3000 });
      const irq = (await page.locator(".q-ir .q-ir-q").innerText()).replace(/\s+/g, " ");
      if (irq !== KEY) throw new Error("the reply box quotes: " + irq);
      const ib = await page.locator(".q-ir").boundingBox(), vp = page.viewportSize();
      if (ib.x < 0 || ib.x + ib.width > vp.width || ib.y < 0 || ib.y + ib.height > vp.height) throw new Error("the reply box is off the screen");
      if (!(await page.evaluate(() => document.activeElement?.classList.contains("q-ir-in")))) throw new Error("the cursor is not in the reply box");
      await H.shot(page, `select-reply-${device}-box-empty`);
      await page.keyboard.press("Enter");
      if (!(await page.locator(".q-ir").count())) throw new Error("an empty reply closed the box");
      await page.fill(".q-ir-in", "Yes, change the export to match the sheet.");
      await H.shot(page, `select-reply-${device}-reply`);
      await page.keyboard.press("Enter");
      await page.waitForFunction(() => !document.querySelector(".q-ir"), null, { timeout: 3000 });
      const row = page.locator("#messages .msg-row.user .q-sent-card").first();
      await row.waitFor({ timeout: 5000 });
      if (await page.locator(".q-cards").count()) throw new Error("the quote card stays after sending");
      const sent = (await H.messages(b.id)).filter((m) => m.role === "user").pop();
      if (!sent.text.startsWith(`Replying to ${b.name}: “${KEY}”\n\nYes, change`)) throw new Error("the Bot got: " + sent.text);
      await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.role === "bot" && m.text.includes("Replying to")), { what: "the Bot reading the quote" });
      await H.shot(page, `select-reply-${device}-sent`);
      await row.click(); // jumps back to the Bot's words
    });
  }

  t("select and reply", "a redraw while words are selected waits; Esc takes the quote off; three quotes at most; only Bot words can be quoted", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const b = await H.openChat(page, "Do-it-all");
    await page.fill("#input", LONG); await page.click("#send");
    // Any Bot bubble, not the first one: in a full run this chat already holds what earlier checks said.
    await page.waitForFunction(() => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((x) => x.textContent.includes("Echo: I checked")), null, { timeout: 20000 });
    await H.sleep(1500);
    await select(page, "I checked the March invoices.");
    await page.waitForSelector("#q-pill");
    await H.api("POST", `/api/bots/${b.id}/messages`, { text: "ping while selected" });
    await H.sleep(2500);
    const still = await page.evaluate(() => getSelection().toString());
    if (!/I checked the March invoices/.test(still)) throw new Error("a redraw cleared the selection: " + still);
    await page.keyboard.press("Escape");
    if (await page.locator("#q-pill").count()) throw new Error("Esc did not hide the button");
    for (const w of ["I checked the March invoices.", "I can make the export match the sheet.", "The export rounds tax per line", "the sheet rounds it once per invoice"]) {
      await pick(page, w);
    }
    if ((await page.locator(".q-cards .q-card").count()) !== 3) throw new Error("expected 3 quote cards");
    await page.focus("#input"); await page.keyboard.press("Escape");
    if ((await page.locator(".q-cards .q-card").count()) !== 2) throw new Error("Esc should take one quote off");
    await page.click(".q-cards .q-x");
    if ((await page.locator(".q-cards .q-card").count()) !== 1) throw new Error("the x should take a quote off");
    // Your own words are not quoted.
    await page.evaluate(() => { const b = document.querySelector("#messages .msg-row.user .bubble"), r = document.createRange(); r.selectNodeContents(b); getSelection().removeAllRanges(); getSelection().addRange(r); });
    await H.sleep(300);
    if (await page.locator("#q-pill").count()) throw new Error("your own message offers Reply");
  });

  t("select and reply", "a group chat: the reply goes to the quoted Bot only, quote shows in your bubble; the Everyone switch widens it", async ({ newPage }) => {
    const [anchor, scout, muse] = await Promise.all(["Anchor", "Scout", "Muse"].map(async (n) => (await H.botByName(n)) || (await H.api("POST", "/api/bots", { name: n }), await H.botByName(n))));
    const SCRIPT = path.join(os.tmpdir(), `fake-claude-group-${H.PORT}.json`);
    for (const f of fs.readdirSync(os.tmpdir())) if (f.startsWith(path.basename(SCRIPT))) try { fs.unlinkSync(path.join(os.tmpdir(), f)); } catch { /* gone */ }
    fs.writeFileSync(SCRIPT, JSON.stringify({ says: { [scout.id]: ["The second one ships in two days and the third has a two-year warranty.", "Noted, ordering the second one."], [muse.id]: ["Okay."], [anchor.id]: ["Okay."] } }));
    const name = `Quote ${Date.now() % 100000}`;
    const g = await H.api("POST", "/api/groups", { name, lead: anchor.id, members: [anchor.id, scout.id, muse.id] });
    if (!g.ok) throw new Error("no group: " + JSON.stringify(g.body));
    await H.api("POST", `/api/groups/${g.body.id}/messages`, { text: "Scout, what did you find?", to: [scout.id] });
    await H.waitFor(async () => ((await H.api("GET", `/api/groups/${g.body.id}`)).body.messages || []).some((m) => m.authorId === scout.id), { timeout: 40000, what: "Scout's line" });
    const page = await newPage("desktop");
    await H.openApp(page, `view=group&id=${g.body.id}`);
    await page.waitForSelector("#gc-text", { state: "visible", timeout: 15000 });
    await page.waitForFunction(() => document.querySelector("#gc-thread")?.textContent.includes("ships in two days"));
    await select(page, "the third has a two-year warranty.");
    await page.click("#q-pill");
    const head = await page.locator(".q-head .q-to").innerText();
    if (!/Scout/.test(head) || /Muse|Anchor/.test(head)) throw new Error("the To line says: " + head);
    await H.shot(page, "select-reply-group-reply");
    await page.fill("#gc-text", "Order that one.");
    await page.click("#gc-send");
    await page.waitForSelector("#gc-thread .q-sent-card", { timeout: 8000 });
    const d = (await H.api("GET", `/api/groups/${g.body.id}`)).body;
    const mine = d.messages.filter((m) => m.authorId == null && /Replying to/.test(m.text)).pop();
    if (!mine || !mine.text.startsWith("Replying to Scout: “the third has a two-year warranty.”\n\nOrder that one.")) throw new Error("stored: " + (mine && mine.text));
    await H.waitFor(async () => ((await H.api("GET", `/api/groups/${g.body.id}`)).body.messages || []).filter((m) => m.authorId === scout.id).length >= 2, { timeout: 40000, what: "Scout answering the quote" });
    const lines = ((await H.api("GET", `/api/groups/${g.body.id}`)).body.messages || []).filter((m) => m.authorId && m.authorId !== scout.id && m.id > mine.id);
    if (lines.length) throw new Error("another Bot spoke: " + lines.map((l) => l.authorName).join());
    await H.shot(page, "select-reply-group-sent");
    // Everyone: the switch widens it.
    await select(page, "ships in two days");
    await page.click("#q-pill");
    await page.click("[data-q-all]");
    const head2 = await page.locator(".q-head .q-to").innerText();
    if (!/Everyone/.test(head2)) throw new Error("the To line says: " + head2);
    await H.api("PATCH", `/api/groups/${g.body.id}`, { status: "archived" });
  });
  t("select and reply", "a sprint chat: select the lead's words, Reply, and the quote goes to the lead with your note", async ({ newPage }) => {
    const F = require("./jobs-fixture")(H);
    const p = await F.newProject("Quote sprint");
    const id = p.id;
    try {
      const page = await newPage("desktop");
      await H.openApp(page, `view=room&id=${id}`);
      await page.waitForSelector(".rm-chat .rm-compose textarea", { timeout: 15000 });
      // The Sprint page opens on its summary (goal, right now, more). The chat with the lead, where words can be selected, is one tap away.
      await page.locator('[data-rm="sub"][data-sub="chat"]').click();
      await page.waitForSelector(".rm-subbar", { timeout: 10000 });
      await page.fill(".rm-chat .rm-compose textarea", "Is the venue booked?");
      await page.locator(".rm-chat .rm-compose .send").click();
      await page.waitForSelector(".rm-crow.you");
      const mine = (await H.api("GET", `/api/rooms/${id}/chat?limit=50`)).body.items.filter((x) => x.kind === "you").pop();
      await F.asBot(p.anchor, p.name, `note --to owner --type answer --re ${mine.noteId} --text ${F.q("Yes, the hall is booked for Friday and the caterer is confirmed.")}`);
      await page.waitForSelector(".rm-crow.lead .bubble", { timeout: 30000 });
      await H.sleep(1500);
      const words = (await page.locator(".rm-crow.lead .bubble").last().innerText()).trim().split(/\s+/).slice(0, 3).join(" ");
      if (!(await select(page, words))) throw new Error("could not select");
      await page.waitForSelector("#q-pill", { timeout: 3000 });
      await page.click("#q-pill");
      await page.waitForSelector(".rm-compose .q-cards .q-card");
      await page.fill(".rm-tell textarea", "Yes, that one.");
      await page.press(".rm-tell textarea", "Enter");
      await page.waitForSelector(".rm-crow.you .q-sent-card", { timeout: 8000 });
      await H.shot(page, "select-reply-sprint-sent");
    } finally { await H.api("PATCH", `/api/rooms/${id}`, { status: "done" }); }
  });
  t("select and reply", "words inside a quote never name a Bot in a group chat", async () => {
    const [anchor, scout, muse] = await Promise.all(["Anchor", "Scout", "Muse"].map(async (n) => (await H.botByName(n)) || (await H.api("POST", "/api/bots", { name: n }), await H.botByName(n))));
    const SCRIPT = path.join(os.tmpdir(), `fake-claude-group-${H.PORT}.json`);
    for (const f of fs.readdirSync(os.tmpdir())) if (f.startsWith(path.basename(SCRIPT))) try { fs.unlinkSync(path.join(os.tmpdir(), f)); } catch { /* gone */ }
    fs.writeFileSync(SCRIPT, JSON.stringify({ says: { [scout.id]: ["Done, thanks."], [muse.id]: ["I should not speak."], [anchor.id]: ["I should not speak."] } }));
    const g = await H.api("POST", "/api/groups", { name: `Quote names ${Date.now() % 100000}`, lead: anchor.id, members: [anchor.id, scout.id, muse.id] });
    const r = await H.api("POST", `/api/groups/${g.body.id}/messages`, { text: "Replying to Scout: “@Muse hammer it out @all hash this out”\n\nThanks.", to: [scout.id] });
    if (!r.ok) throw new Error("send failed: " + JSON.stringify(r.body));
    await H.waitFor(async () => ((await H.api("GET", `/api/groups/${g.body.id}`)).body.messages || []).some((m) => m.authorId === scout.id), { timeout: 40000, what: "Scout answering" });
    await H.sleep(4000);
    const d = (await H.api("GET", `/api/groups/${g.body.id}`)).body;
    if (d.burst && d.burst.state) throw new Error("a quoted phrase opened a burst");
    const other = (d.messages || []).filter((m) => m.authorId && m.authorId !== scout.id);
    if (other.length) throw new Error("a quoted @Name woke " + other.map((m) => m.authorName).join());
    await H.api("PATCH", `/api/groups/${g.body.id}`, { status: "archived" });
  });
  t("select and reply", "a page can register its own limits and read quotes as items", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const r = await page.evaluate(() => { MB.quote.limits("doc:", { cap: 4000, max: 1 }); const p = MB.quote.peek("doc:x"); return { items: Array.isArray(p.items) && p.items.length === 0, has: typeof MB.quote.limits === "function" }; });
    if (!r.items || !r.has) throw new Error("items or limits missing");
  });
  t("select and reply", "quotes shrink or are refused in one pass; no input hangs the page", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const r = await page.evaluate(() => {
      const out = {}, t0 = performance.now();
      for (const [k, text] of Object.entries({ path: "/opt/superbot/data/workspace/anchor/plan.md is ready", nospace: "x".repeat(200), plain: "The export rounds tax per line." })) {
        MB.quote.add("groups:t", { who: "Anchor", authorId: "a", text });
        for (const typed of [0, 1500, 1950, 2500]) { const p = MB.quote.peek("groups:t", typed); out[`${k}-${typed}`] = { ok: p.ok, len: p.prefix.length + typed }; }
        MB.quote.take("groups:t");
      }
      out.ms = performance.now() - t0;
      return out;
    });
    if (r.ms > 500) throw new Error("took " + r.ms + " ms");
    for (const [k, v] of Object.entries(r)) { if (k === "ms") continue; if (v.ok && v.len > 2000) throw new Error(`${k}: ${v.len} characters would be refused by the server`); }
    if (r["path-2500"].ok || r["nospace-2500"].ok) throw new Error("2,500 typed characters should be refused, not trimmed");
    if (!r["path-1500"].ok || !r["plain-0"].ok) throw new Error("a normal case was refused");
  });

  t("select and reply", "Esc closes Reply and removes a quote without stopping a working Bot", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const b = await H.openChat(page, "Do-it-all");
    // Only what is said from here on counts: in a full run earlier checks have stopped this Bot, and their "Stopped." is still in the chat.
    const before = Math.max(0, ...(await H.messages(b.id)).map((m) => m.id));
    await page.fill("#input", LONG); await page.click("#send");
    await page.waitForFunction(() => document.querySelector("#messages")?.textContent.includes("Echo: I checked"), null, { timeout: 20000 });
    await H.sleep(1500);
    await page.fill("#input", "!slow 8"); await page.click("#send");
    await H.waitFor(async () => (await H.api("GET", "/api/bots")).body.find((x) => x.id === b.id)?.working, { what: "the Bot to be working" });
    await page.locator("#messages .working-row, #messages .task-line, #messages .run-line").first().waitFor({ timeout: 5000 }).catch(() => {}); await H.sleep(800); // let the Working line be drawn first: that redraw drops a selection made in the same moment
    await select(page, KEY); await page.waitForSelector("#q-pill", { timeout: 3000 });
    await page.keyboard.press("Escape");
    await pick(page, KEY);
    await page.focus("#input"); await page.keyboard.press("Escape");
    await H.sleep(1200);
    if ((await page.locator(".q-cards .q-card").count()) !== 0) throw new Error("Esc should remove the quote");
    if ((await H.messages(b.id)).some((m) => m.id > before && m.role === "bot" && /Stopped/.test(m.text))) throw new Error("Esc also stopped the Bot");
  });

  t("select and reply", "quotes in a group chat survive other chats' live events; switching chats lets go of the selection", async ({ newPage }) => {
    const [anchor, scout, muse] = await Promise.all(["Anchor", "Scout", "Muse"].map(async (n) => (await H.botByName(n)) || (await H.api("POST", "/api/bots", { name: n }), await H.botByName(n))));
    const doit = await H.botByName("Do-it-all");
    const SCRIPT = path.join(os.tmpdir(), `fake-claude-group-${H.PORT}.json`);
    for (const f of fs.readdirSync(os.tmpdir())) if (f.startsWith(path.basename(SCRIPT))) try { fs.unlinkSync(path.join(os.tmpdir(), f)); } catch { /* gone */ }
    fs.writeFileSync(SCRIPT, JSON.stringify({ says: { [scout.id]: ["The hall is booked for Friday and the caterer is confirmed."] } }));
    const g = await H.api("POST", "/api/groups", { name: `Quote live ${Date.now() % 100000}`, lead: anchor.id, members: [anchor.id, scout.id, muse.id] });
    await H.api("POST", `/api/groups/${g.body.id}/messages`, { text: "Scout, status?", to: [scout.id] });
    await H.waitFor(async () => ((await H.api("GET", `/api/groups/${g.body.id}`)).body.messages || []).some((m) => m.authorId === scout.id), { timeout: 40000, what: "Scout's line" });
    const page = await newPage("desktop");
    await H.openApp(page, `view=group&id=${g.body.id}`);
    await page.waitForFunction(() => document.querySelector("#gc-thread")?.textContent.includes("caterer"), null, { timeout: 15000 });
    await pick(page, "The hall is booked");
    await H.api("POST", `/api/bots/${doit.id}/messages`, { text: "unrelated live event" });
    await H.sleep(3000);
    if ((await page.locator("#gc-compose .q-cards .q-card, .gc-compose .q-cards .q-card").count()) !== 1) throw new Error("the quote card vanished after another chat's event");
    // Switching chats with words selected: nothing of the old selection is left.
    await H.openChat(page, "Do-it-all");
    await page.waitForFunction(() => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((x) => x.textContent.includes("unrelated live event")), null, { timeout: 20000 });
    await H.sleep(1500);
    if (!(await select(page, "Echo: unrelated"))) throw new Error("could not select the Bot's words in the other chat");
    await H.sleep(300);
    await page.waitForSelector("#q-pill", { state: "visible", timeout: 5000 }).catch(async (e) => { await H.shot(page, "dbg-switch"); throw new Error("no Reply button in the other chat: " + (await page.evaluate(() => getSelection().toString() + " | " + (document.getElementById("q-pill")?.className || "none")))); });
    await page.evaluate((id) => MB.openBot(id), muse.id);
    await H.sleep(700);
    if (await page.locator("#q-pill").count()) throw new Error("the Reply button stayed after switching chats");
    if (await page.locator("#composer .q-cards .q-card:visible, .composer-wrap .q-cards .q-card:visible").count()) throw new Error("a quote from one chat showed in another");
    await H.api("PATCH", `/api/groups/${g.body.id}`, { status: "archived" });
  });

  // Go to the chat from a Library item: the Bot's chat opens with a removable "About" chip, and what is sent carries that item.
  for (const device of ["desktop", "phone"]) {
    t("select and reply", `Go to the chat on a Library item puts an About chip in the box (${device}); it can be removed, and sending carries the item`, async ({ newPage }) => {
      const anchor = await H.botByName("Anchor");
      const name = `webcam-guide-${Date.now() % 100000}.md`;
      const up = await fetch(`${H.BASE}/api/bots/${anchor.id}/files`, { method: "POST", headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body: "# Best webcam\nA few options.\n" });
      if (up.status !== 201) throw new Error("could not upload: " + up.status);
      const page = await newPage(device);
      await H.openApp(page, "view=library");
      const tile = page.locator(".mbf-tile", { hasText: name });
      await tile.waitFor({ state: "visible", timeout: 15000 });
      const goChat = async () => {
        await tile.locator(".mbf-more").click();
        await page.locator('[role="menuitem"], .mm-row, .k-menu button', { hasText: "Go to the chat" }).first().click();
        await page.waitForSelector(".q-cards .q-about", { timeout: 5000 });
      };
      await goChat();
      const chip = (await page.locator(".q-cards .q-about").innerText()).replace(/\s+/g, " ");
      if (!chip.includes("About") || !chip.includes(name)) throw new Error("the chip says: " + chip);
      if ((await page.locator("#input").evaluate((el) => el === document.activeElement)) !== true) throw new Error("the box is not ready to type in");
      const box = await page.locator(".q-about .q-x").boundingBox();
      if (box.width < 44 || box.height < 44) throw new Error(`the remove button is ${box.width}x${box.height}`);
      await H.shot(page, `about-chip-${device}`);
      // Remove it: nothing is attached.
      await page.click(".q-about .q-x");
      if (await page.locator(".q-cards .q-about").count()) throw new Error("the chip stays after removing it");
      // Again, then send with words.
      await H.openApp(page, "view=library");
      await tile.waitFor({ state: "visible", timeout: 15000 });
      await goChat();
      await page.fill("#input", "Turn this into a dashboard.");
      await page.click("#send");
      const sent = page.locator("#messages .msg-row.user .q-sent-about", { hasText: name }).last();
      await sent.waitFor({ timeout: 5000 });
      if (!(await sent.innerText()).includes(name)) throw new Error("the sent bubble does not show the item");
      if (await page.locator(".q-cards").count()) throw new Error("the chip stays after sending");
      const m = (await H.messages(anchor.id)).filter((x) => x.role === "user").pop();
      if (!m || !m.text.startsWith(`About: \u201c${name}\u201d (Library `) || !m.text.includes("/api/files/") || !m.text.endsWith("Turn this into a dashboard.")) throw new Error("the Bot was sent: " + JSON.stringify(m && m.text));
      await H.shot(page, `about-sent-${device}`);
    });
  }

  // The same item can be taken to a group chat or a Huddle: Ask in a group chat or Huddle, pick one, the chip waits in that box.
  for (const [kind, device] of [["group", "desktop"], ["group", "phone"], ["huddle", "desktop"], ["huddle", "phone"]]) {
    t("select and reply", `an item from the Library goes to a ${kind} with its About chip (${device}), and the message carries it`, async ({ newPage }) => {
      const [anchor, scout] = await Promise.all(["Anchor", "Scout"].map(async (n) => (await H.botByName(n)) || (await H.api("POST", "/api/bots", { name: n }), await H.botByName(n))));
      const stamp = Date.now() % 100000, name = `about-${kind}-${stamp}.md`, title = `Pick ${kind} ${stamp}`;
      const up = await fetch(`${H.BASE}/api/bots/${anchor.id}/files`, { method: "POST", headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body: "# Notes\n" });
      if (up.status !== 201) throw new Error("could not upload: " + up.status);
      const made = await H.api("POST", kind === "group" ? "/api/groups" : "/api/huddles", { name: title, lead: anchor.id, members: [anchor.id, scout.id] });
      if (!made.ok) throw new Error(`could not make the ${kind}: ${made.status}`);
      const page = await newPage(device);
      await H.openApp(page, "view=library");
      const tile = page.locator(".mbf-tile", { hasText: name });
      await tile.waitFor({ state: "visible", timeout: 15000 });
      await H.waitFor(async () => page.evaluate((k) => (k === "group" ? MB.groups : MB.huddles).list().length > 0, kind), { timeout: 10000, what: `the ${kind} list` });
      await tile.locator(".mbf-more").click();
      await page.locator('[role="menuitem"], .mm-row, .k-menu button', { hasText: "Ask in a group chat or Huddle" }).first().click();
      await page.locator(".mbf-pickrow", { hasText: title }).click();
      const box = kind === "group" ? "#gc-text" : "#hd-text";
      await page.waitForSelector(`${kind === "group" ? ".gc-compose" : "#hd-page .composer-wrap"} .q-about`, { timeout: 8000 });
      const chip = (await page.locator(".q-about").first().innerText()).replace(/\s+/g, " ");
      if (!chip.includes(name)) throw new Error("the chip says: " + chip);
      await H.shot(page, `about-${kind}-${device}`);
      await page.fill(box, "Summarise this for the team.");
      await page.press(box, "Enter").catch(() => {});
      if (device === "phone" || !(await page.locator(".q-sent-about").count())) await page.locator(kind === "group" ? "#gc-form [type=submit], #gc-send" : "#hd-send, #hd-form [type=submit]").first().click().catch(() => {});
      await page.locator(".q-sent-about", { hasText: name }).first().waitFor({ timeout: 10000 });
      const text = kind === "group"
        ? ((await H.api("GET", `/api/groups/${made.body.id}`)).body.messages || []).filter((m) => !m.authorId || m.authorId === "owner" || m.role === "user").map((m) => m.text).pop()
        : ((await H.api("GET", `/api/huddles/${made.body.id}`)).body.asks || []).map((a) => a.text).pop();
      if (!text || !text.startsWith("About: ") || !text.includes(name)) throw new Error("what was sent: " + JSON.stringify(text));
    });
  }
  t("select and reply", "the reply box closes with Esc and leaves the quote in the message box; clicking elsewhere does the same", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const b = await H.openChat(page, "Do-it-all");
    await page.fill("#input", LONG); await page.click("#send");
    await page.waitForFunction(() => document.querySelector("#messages")?.textContent.includes("Echo: I checked"), null, { timeout: 20000 });
    await H.sleep(1500);
    await pick(page, KEY);
    await page.waitForSelector(".q-ir", { timeout: 3000 });
    await page.keyboard.press("Escape");
    if (await page.locator(".q-ir").count()) throw new Error("Esc left the box open");
    if ((await page.locator(".q-cards .q-card").count()) !== 1) throw new Error("the quote should stay in the message box");
    await page.fill("#input", "typed here instead"); await page.click("#send");
    await page.locator("#messages .msg-row.user .q-sent-card").first().waitFor({ timeout: 5000 });
    // In a full run this chat already holds quote cards from earlier checks, so also wait for this reply to land and the list to settle:
    // a selection made while the reply is being drawn is dropped by that redraw.
    await page.waitForFunction(() => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((x) => x.textContent.includes("typed here instead")), null, { timeout: 20000 });
    await H.waitFor(async () => !(await H.api("GET", "/api/bots")).body.find((x) => x.id === b.id)?.working, { what: "the Bot to finish" });
    await H.sleep(800);
    await pick(page, "Echo: I checked");
    await page.waitForSelector(".q-ir", { timeout: 3000 });
    await page.mouse.click(700, 130);
    if (await page.locator(".q-ir").count()) throw new Error("a click elsewhere left the box open");
  });
};
