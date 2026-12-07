// The chat redraws only the rows that changed: a Bot event that changes nothing in the chat leaves every row (and the browser's layout) alone,
// and a new message replaces only the tail. Phone size, because that is where a full rebuild froze the page for seconds.
module.exports = (t, H) => {
  // A Bot marks a message with an eyes chip while it works and takes it off when it has answered: wait until the chat has stopped changing by itself.
  async function settle(page) {
    let last = "", same = 0;
    for (let i = 0; i < 40 && same < 3; i++) {
      const now = await page.evaluate(() => document.getElementById("messages").innerHTML.replace(/(id="|url\(#)fb\d+/g, "$1fb").replace(/(<span class="mono"[^>]*>)[^<]*/g, "$1"));
      same = now === last ? same + 1 : 0; last = now;
      await page.waitForTimeout(700);
    }
  }
  t("chat-patch", "a Bot event that changes nothing leaves the chat rows alone; a new message adds to the end", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const page = await newPage("phone");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    for (let i = 0; i < 6; i++) await H.sendViaApi(bot.id, `patch check ${i}`);
    await page.waitForFunction(() => document.querySelectorAll("#messages .msg-row.user").length >= 6, null, { timeout: 20000 });
    await page.waitForFunction(() => document.querySelectorAll("#messages .msg-row.bot").length >= 6, null, { timeout: 30000 });
    await settle(page);
    // Mark every row, then watch what the page does to the chat.
    await page.evaluate(() => {
      const el = document.getElementById("messages");
      [...el.children].forEach((n, i) => { n.__kept = i + 1; n.__html = n.outerHTML; }); window.__old = [...el.children].map((n) => n.outerHTML);
      window.__mut = 0;
      new MutationObserver((r) => { window.__mut += r.length; }).observe(el, { childList: true, subtree: true, attributes: true, characterData: true });
    });
    const kept = await page.evaluate(() => document.getElementById("messages").children.length);
    if (kept < 8) throw new Error(`Expected a chat with rows, got ${kept}`);
    // A real "bot" event from the server that changes nothing the chat shows (the Bot's effort setting).
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "low" });
    await page.waitForTimeout(1200);
    const quiet = await page.evaluate(() => ({ mut: window.__mut, still: [...document.getElementById("messages").children].every((n, i) => n.__kept === i + 1), diff: (() => { const k = [...document.getElementById("messages").children]; const j = k.findIndex((n, i) => n.__kept !== i + 1); return j < 0 ? "" : `at ${j} of ${k.length} OLD ${(window.__old[j] || "").slice(0, 500)} NEW ${k[j].outerHTML.slice(0, 500)}`; })() }));
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "" });
    if (!quiet.still) throw new Error(`A Bot event that changes nothing replaced chat rows ${quiet.diff}`);
    if (quiet.mut > 2) throw new Error(`A Bot event that changes nothing still touched the chat ${quiet.mut} times`);
    // A new message: the old rows stay, the new ones come at the end.
    await H.sendViaApi(bot.id, "patch check last");
    await page.waitForFunction(() => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((b) => b.textContent.includes("Echo: patch check last")), null, { timeout: 30000 });
    const after = await page.evaluate(() => {
      const kids = [...document.getElementById("messages").children];
      const j = kids.findIndex((n) => !n.__kept); return { kept: kids.filter((n) => n.__kept).length, total: kids.length, firstKept: kids[0].__kept === 1, diff: j < 0 ? "" : `OLD ${(window.__old[j] || "").slice(0, 700)} NEW ${kids[j].outerHTML.slice(0, 700)}` };
    });
    if (!after.firstKept || after.kept < Math.floor(kept * 0.9)) throw new Error(`A new message rebuilt the chat: ${after.kept} of ${kept} rows were kept ${after.diff}`);
    if (after.total <= kept) throw new Error("The new message did not show");
    await H.shot(page, "chat-patch-phone");
  });

  // ---- Break attempts: the patched chat must end up exactly as a full redraw would draw it, whatever changed. ----
  const PHONE = "phone";
  async function seed(page, bot, n) {
    for (let i = 0; i < n; i++) await H.sendViaApi(bot.id, `break check ${i}`);
    await page.waitForFunction((k) => document.querySelectorAll("#messages .msg-row.bot").length >= k, n, { timeout: 40000 });
    await settle(page);
  }
  const mark = (page) => page.evaluate(() => { const el = document.getElementById("messages"); [...el.children].forEach((n, i) => { n.__m = i + 1; }); return el.children.length; });
  const kept = (page) => page.evaluate(() => [...document.getElementById("messages").children].filter((n) => n.__m).length);
  // The oracle: what the page shows now, against what a full redraw of the same chat shows (face id numbers and clock words ignored).
  async function oracle(page, what) {
    const r = await page.evaluate(() => {
      const el = document.getElementById("messages");
      const norm = (h) => h.replace(/(id="|url\(#)fb\d+/g, "$1fb").replace(/<time[^>]*>[^<]*<\/time>/g, "").replace(/data-since="[^"]*"/g, "").replace(/(<span class="mono"[^>]*>)[^<]*/g, "$1");
      const patched = norm(el.innerHTML);
      el.innerHTML = "";
      renderChat(true);
      const fresh = norm(el.innerHTML);
      let i = 0; while (i < patched.length && patched[i] === fresh[i]) i++;
      return { same: patched === fresh, at: i, a: patched.slice(Math.max(0, i - 80), i + 160), b: fresh.slice(Math.max(0, i - 80), i + 160) };
    });
    if (!r.same) throw new Error(`${what}: the patched chat differs from a full redraw at ${r.at}: PATCHED ${r.a} | FRESH ${r.b}`);
  }

  t("chat-patch", "react, edit and clear: the right rows change and the rest stay (phone)", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const page = await newPage(PHONE);
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await seed(page, bot, 4);
    const total = await mark(page);
    const msgs = await H.messages(bot.id);
    const firstUser = [...msgs].reverse().find((m) => m.role === "bot");
    const r = await H.api("PUT", `/api/messages/${firstUser.id}/reactions`, { emoji: "\u{1F44D}" });
    if (!r.ok) throw new Error(`react failed: ${r.status}`);
    await page.waitForFunction(() => /\u{1F44D}/u.test(document.getElementById("messages").textContent), null, { timeout: 10000 });
    if ((await kept(page)) < total - 3) throw new Error(`A reaction rebuilt the chat: ${await kept(page)} of ${total} rows kept`);
    await oracle(page, "after a reaction");
    await page.reload(); await H.openApp(page); await H.openChat(page, "Do-it-all"); await page.waitForTimeout(800);
    await mark(page);
    const lastUser = [...(await H.messages(bot.id))].reverse().find((m) => m.role === "user");
    const e = await H.api("POST", `/api/messages/${lastUser.id}/edit`, { text: "edited by the break check" });
    if (!e.ok) throw new Error(`edit failed: ${e.status}`);
    await page.waitForFunction(() => [...document.querySelectorAll("#messages .msg-row.user .bubble")].some((b) => b.textContent.includes("edited by the break check")), null, { timeout: 30000 });
    await page.waitForTimeout(1500);
    await oracle(page, "after an edit");
    await H.api("POST", `/api/bots/${bot.id}/clear`, {});
    await page.waitForFunction(() => document.querySelectorAll("#messages .msg-row").length === 0, null, { timeout: 10000 });
    await oracle(page, "after clearing the chat");
  });

  t("chat-patch", "an approval card: an event does not replace it under the finger, answering it changes only it (phone)", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const page = await newPage(PHONE);
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await seed(page, bot, 2);
    await H.sendViaApi(bot.id, `!tool Bash ${JSON.stringify({ command: "git push origin break-check" })}`);
    await page.waitForSelector("#messages .bubble.question .option", { timeout: 20000 });
    await page.waitForTimeout(800);
    const total = await mark(page);
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "low" });
    await page.waitForTimeout(1200);
    const same = await page.evaluate(() => { const c = document.querySelector("#messages .bubble.question"); return !!c.closest("#messages > *")?.__m; });
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "" });
    if (!same) throw new Error("A Bot event replaced the open card");
    await oracle(page, "with an open card");
    await page.reload(); await H.openApp(page); await H.openChat(page, "Do-it-all");
    await page.waitForSelector("#messages .bubble.question .option", { timeout: 10000 });
    await mark(page);
    await page.locator('#messages .bubble.question .option[data-k="1"]').last().click();
    await page.waitForFunction(() => !document.querySelector("#messages .bubble.question.open .option"), null, { timeout: 20000 });
    await page.waitForTimeout(1500);
    await oracle(page, "after answering the card");
    if (total < 4) throw new Error("test chat too short");
  });

  t("chat-patch", "scrolled up with words typed: an event keeps the place and the words (phone)", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const page = await newPage(PHONE);
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await seed(page, bot, 8);
    await page.fill("#input", "words I was typing");
    await page.evaluate(() => { document.getElementById("messages").scrollTop = 120; });
    await page.waitForTimeout(400);
    const top = await page.evaluate(() => document.getElementById("messages").scrollTop);
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "low" });
    await H.sendViaApi(bot.id, "a new message while reading older ones");
    await page.waitForFunction(() => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((b) => b.textContent.includes("Echo: a new message while reading")), null, { timeout: 30000 });
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "" });
    await page.waitForTimeout(1200);
    const after = await page.evaluate(() => ({ top: document.getElementById("messages").scrollTop, text: document.getElementById("input").value, down: document.getElementById("scroll-down").classList.contains("show") }));
    if (Math.abs(after.top - top) > 4) throw new Error(`The reading place moved: ${top} to ${after.top}`);
    if (after.text !== "words I was typing") throw new Error("The typed words were lost");
    if (!after.down) throw new Error("The jump-down button should show while reading older messages");
    await oracle(page, "scrolled up");
  });

  t("chat-patch", "a Bot streaming a reply: the draft row grows, the rows above stay, and it goes when the reply lands (phone)", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const page = await newPage(PHONE);
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await seed(page, bot, 3);
    const total = await mark(page);
    const live = (o) => page.evaluate((x) => onLive({ data: JSON.stringify(x) }), o);
    await live({ type: "status", botId: bot.id, working: true, status: "Thinking" });
    await page.waitForTimeout(600);
    for (const text of ["First words", "First words and then more words", "First words and then more words, and a last piece"]) { await live({ type: "draft", botId: bot.id, text }); await page.waitForTimeout(250); }
    await page.waitForFunction(() => /last piece/.test(document.querySelector("#messages [data-draft] .bubble")?.textContent || ""), null, { timeout: 5000 });
    if ((await kept(page)) < total - 2) throw new Error(`A streamed draft rebuilt the chat: ${await kept(page)} of ${total} rows kept`);
    await oracle(page, "while streaming");
    await live({ type: "status", botId: bot.id, working: false, status: "" });
    await page.waitForTimeout(900);
    if (await page.locator("#messages [data-draft]").count()) throw new Error("The draft row stayed after the Bot finished");
  });

  t("chat-patch", "laptop size: a Bot event changes nothing and a new message adds only to the end, picture taken", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const page = await newPage("laptop");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await seed(page, bot, 3);
    const total = await mark(page);
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "low" });
    await page.waitForTimeout(1200);
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "" });
    if ((await kept(page)) !== total) throw new Error("A Bot event that changes nothing replaced rows on the laptop");
    await H.sendViaApi(bot.id, "laptop last message");
    await page.waitForFunction(() => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((b) => b.textContent.includes("Echo: laptop last message")), null, { timeout: 30000 });
    await page.waitForTimeout(800);
    if ((await kept(page)) < total - 3) throw new Error("A new message rebuilt the laptop chat");
    await oracle(page, "laptop");
    await H.shot(page, "chat-patch-laptop");
  });

  t("chat-patch", "Spanish: a Bot event that changes nothing still leaves every row alone, and the page equals a full redraw (phone)", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const page = await newPage(PHONE);
    await page.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await seed(page, bot, 4);
    const total = await mark(page);
    const es = await page.evaluate(() => document.documentElement.lang || window.MBI18N?.lang);
    if (!/es/.test(String(es))) throw new Error(`The page is not in Spanish (${es})`);
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "low" });
    await page.waitForTimeout(1500);
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "" });
    const now = await kept(page);
    if (now < total - 1) throw new Error(`In Spanish a Bot event replaced rows: ${now} of ${total} kept`);
    await oracle(page, "in Spanish");
  });

  t("chat-patch", "a chat with a failed-send row (it has a line break between its two pieces) is still patched, not rebuilt (phone)", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const page = await newPage(PHONE);
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await seed(page, bot, 4);
    await page.evaluate((id) => { (failedSends[id] ||= []).push({ id: 987654, text: "this one did not send", at: Date.now(), why: "no network" }); renderChat(true); }, bot.id);
    await page.waitForSelector("#messages .send-fail", { timeout: 5000 });
    await settle(page);
    const total = await mark(page);
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "low" });
    await page.waitForTimeout(1500);
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "" });
    const now = await kept(page);
    if (now < total - 1) throw new Error(`With a failed-send row a Bot event replaced rows: ${now} of ${total} kept`);
    await oracle(page, "with a failed-send row");
  });

  t("chat-patch", "a chat with a room note and its folded reply (a line break between its two pieces) is still patched, not rebuilt (phone)", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const page = await newPage(PHONE);
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await seed(page, bot, 4);
    await page.evaluate((id) => {
      const at = new Date().toISOString();
      messages[id].push({ id: 990000001, botId: id, role: "room", text: "Sprint note: Break check", at }, { id: 990000002, botId: id, role: "bot", held: true, text: "A held reply under the note", at });
      renderChat(true);
    }, bot.id);
    await page.waitForSelector("#messages .rn-held", { state: "attached", timeout: 5000 });
    await settle(page);
    const total = await mark(page);
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "low" });
    await page.waitForTimeout(1500);
    await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "" });
    const now = await kept(page);
    if (now < total - 1) throw new Error(`With a room note and a folded reply a Bot event replaced rows: ${now} of ${total} kept`);
    await oracle(page, "with a room note and a folded reply");
  });
};
