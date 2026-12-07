// Emoji reactions: you can put an emoji on any message, and the Bot reacts to yours (👀 while it works, ✅ when done).
module.exports = (t, H) => {
  const settled = async (page, name) => { await H.sleep(1500); return H.shot(page, name); };
  const reactionsOf = async (botId, id) => ((await H.api("GET", `/api/bots/${botId}/messages`)).body.find((m) => m.id === id) || {}).reactions || [];
  const has = (rs, emoji, who) => rs.some((r) => r.emoji === emoji && r.by.includes(who));

  t("reactions", "you and a Bot can react; bad emoji are refused; a second tap takes it off", async () => {
    const b = await H.botByName("Do-it-all");
    const sent = await H.api("POST", `/api/bots/${b.id}/messages`, { text: "react-api" });
    const id = sent.body.id;
    await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.role === "bot" && /Echo: react-api/.test(m.text)), { what: "the Bot's answer" });
    await H.sleep(300);
    const after = await reactionsOf(b.id, id);
    if (after.length) throw new Error("an answered message should carry no Bot reaction, got " + JSON.stringify(after));
    // Your own reaction never starts a run or costs anything.
    const before = (await H.api("GET", `/api/bots/${b.id}/messages`)).body.length;
    await H.api("PUT", `/api/messages/${id}/reactions`, { emoji: "🙏" });
    await H.sleep(1500);
    const st = (await H.api("GET", "/api/state")).body;
    if ((await H.api("GET", `/api/bots/${b.id}/messages`)).body.length !== before) throw new Error("a reaction added a message");
    if ((st.bots || []).find((x) => x.id === b.id)?.working) throw new Error("a reaction started a run");
    await H.api("PUT", `/api/messages/${id}/reactions`, { emoji: "🙏" });
    for (const bad of ["", "hi", "👍👍👍👍👍👍👍👍👍", "1"]) {
      const r = await H.api("PUT", `/api/messages/${id}/reactions`, { emoji: bad });
      if (r.status !== 400) throw new Error(`"${bad}" should be refused, got ${r.status}`);
    }
    const on = await H.api("PUT", `/api/messages/${id}/reactions`, { emoji: "👍" });
    if (!has(on.body.reactions, "👍", "you")) throw new Error("your 👍 was not saved");
    const off = await H.api("PUT", `/api/messages/${id}/reactions`, { emoji: "👍" });
    if (has(off.body.reactions, "👍", "you")) throw new Error("tapping again should take your 👍 off");
    const bot = await H.api("PUT", `/api/messages/${id}/reactions`, { emoji: "🎉", from: b.id }, { headers: { Authorization: "Bearer " + H.BOT_TOKEN }, noAuth: true });
    if (!has(bot.body.reactions, "🎉", b.id)) throw new Error("the Bot's 🎉 was not saved");
    const nobody = await H.api("PUT", `/api/messages/99999999/reactions`, { emoji: "👍" });
    if (nobody.status !== 404) throw new Error("a missing message should be 404");
  });

  t("reactions", "the Bot shows 👀 while it works, takes it off when it answers, keeps ✅ only with no answer, ⚠️ on failure", async () => {
    const b = await H.botByName("Do-it-all");
    const sent = await H.api("POST", `/api/bots/${b.id}/messages`, { text: "!slow 3" });
    const id = sent.body.id;
    await H.waitFor(async () => has(await reactionsOf(b.id, id), "👀", b.id), { what: "👀 while working" });
    await H.waitFor(async () => (await reactionsOf(b.id, id)).length === 0, { timeout: 20000, what: "👀 coming off with nothing in its place" });
    const quiet = await H.api("POST", `/api/bots/${b.id}/messages`, { text: "!silent" });
    await H.waitFor(async () => { const r = await reactionsOf(b.id, quiet.body.id); return has(r, "✅", b.id) && !has(r, "👀", b.id); }, { timeout: 20000, what: "✅ when there is no answer bubble" });
    const failed = await H.api("POST", `/api/bots/${b.id}/messages`, { text: "!fail" });
    await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.error && m.id > failed.body.id), { timeout: 20000, what: "the error line for a failed run" });
    if (has(await reactionsOf(b.id, failed.body.id), "⚠️", b.id)) throw new Error("no ⚠️ under your message after a failed run: the error line says it");
  });

  t("reactions", "pick an emoji from the row under your message and the Bot's reply, at every text size", async ({ newPage }) => {
    const b0 = await H.botByName("Do-it-all");
    for (const device of ["desktop", "phone"]) {
      for (const size of ["mockup", "large", "larger"]) {
        const page = await newPage(device);
        await page.addInitScript((s) => { try { localStorage.setItem("mb-text-size", s); } catch {} }, size);
        await H.openApp(page);
        await H.openChat(page, "Do-it-all");
        const word = `${size}-${device}-react`;
        await page.fill("#input", word);
        await page.click("#send");
        await page.waitForFunction((w) => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((b) => b.textContent.includes("Echo: " + w)), word, { timeout: 20000 });
        const userRow = page.locator("#messages .msg-row.user", { hasText: word });
        const touch = await page.evaluate(() => matchMedia("(hover: none)").matches);
        if (touch) await userRow.locator(".bubble").click(); else { await userRow.hover(); await userRow.locator(".react-add").click(); }
        await page.waitForSelector("#react-picker", { timeout: 4000 });
        const box = await page.evaluate(() => { const r = document.querySelector("#react-picker").getBoundingClientRect(); return { l: r.left, r: r.right, w: document.documentElement.clientWidth }; });
        if (box.l < 0 || box.r > box.w) throw new Error(`[${device}/${size}] the picker runs off the screen`);
        await settled(page, `reactions-picker-${size}`);
        await page.click('#react-picker [data-pick="❤️"]');
        await page.waitForSelector('#messages .react-row.user .react-chip.mine[data-react="❤️"]', { timeout: 5000 });
        // And on the Bot's reply.
        const botRow = page.locator("#messages .msg-row.bot", { hasText: "Echo: " + word }).last();
        await botRow.locator('[data-act="react"]').click();
        await page.click('#react-picker [data-pick="🎉"]');
        await page.waitForSelector('#messages .msg-row.bot .react-row.bot .react-chip.mine[data-react="🎉"]', { timeout: 5000 });
        const info = await page.evaluate(() => ({ w: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth, h: [...document.querySelectorAll(".react-chip")].map((c) => c.offsetHeight) }));
        if (info.w > info.cw) throw new Error(`[${device}/${size}] the page scrolls sideways`);
        if (info.h.some((h) => h < 24)) throw new Error(`[${device}/${size}] a chip is too small to read`);
        await page.locator("#messages").evaluate((el) => { el.scrollTop = el.scrollHeight; });
        await settled(page, `reactions-${size}`);
        // Tap your chip again and it goes.
        await page.click('#messages .react-row.user .react-chip.mine[data-react="❤️"]');
        await H.waitFor(async () => !has(await reactionsOf(b0.id, +(await userRow.getAttribute("data-id"))), "❤️", "you"), { what: "your ❤️ taken off" });
      }
    }
  });

  t("reactions", "the working state (👀) is clear at a glance", async ({ newPage }) => {
    const b = await H.botByName("Do-it-all");
    for (const device of ["desktop", "phone"]) {
      const page = await newPage(device);
      await page.addInitScript((s) => { try { localStorage.setItem("mb-text-size", s); } catch {} }, device === "phone" ? "larger" : "large");
      await H.openApp(page);
      await H.openChat(page, "Do-it-all");
      await page.fill("#input", `!slow 4`);
      await page.click("#send");
      await page.waitForSelector('#messages .react-row.user .react-chip[data-react="👀"]', { timeout: 8000 });
      await settled(page, `reactions-working-${device === "phone" ? "larger" : "large"}`);
      await page.waitForSelector('#messages .react-row.user .react-chip[data-react="👀"]', { state: "detached", timeout: 20000 });
      void b;
      // A message with no answer bubble keeps the ✅; a failure shows ⚠️.
      for (const [text, emoji, shotName] of [["!silent", "✅", "handoff"], ["!fail", "⚠️", "failure"]]) {
        await page.fill("#input", text);
        await page.click("#send");
        if (emoji === "⚠️") { await page.waitForSelector("#messages .msg-row.bot > .bubble.error, #messages .msg-row.bot.error > .bubble", { timeout: 20000 }); if (await page.locator('#messages .react-chip[data-react="⚠️"]').count()) throw new Error(`[${device}] ⚠️ must not show under your message`); }
        else await page.waitForSelector(`#messages .react-row.user .react-chip[data-react="${emoji}"]`, { timeout: 20000 });
        await page.locator("#messages").evaluate((el) => { el.scrollTop = el.scrollHeight; });
        await H.sleep(1500);
        const seen = await page.evaluate(() => {
          const s = document.querySelector(".chat-header .who-btn .s"), lh = parseFloat(getComputedStyle(s).lineHeight) || 20;
          return {
            filler: [...document.querySelectorAll("#messages .msg-row.bot > .bubble")].filter((b) => b.textContent.trim() === "Done.").length,
            lines: [...document.querySelectorAll("#messages .task-line.failed")].map((x) => x.textContent),
            red: document.querySelectorAll("#messages .msg-row.bot > .bubble.error, #messages .msg-row.bot.error > .bubble").length,
            head: s.textContent, tall: s.getBoundingClientRect().height / lh,
          };
        });
        if (seen.filler) throw new Error(`[${device}] a bare "Done." bubble sits next to the ✅`);
        if (emoji === "⚠️") {
          if (!/^Failed\b/.test(seen.head)) {
            // "Needs you" outranks "Failed" by design, so say what is still open: it names the earlier check that left it behind.
            const open = ((await H.api("GET", "/api/waiting")).body?.open || []).map((w) => `${w.kind}: ${w.title}`).join(" | ");
            throw new Error(`[${device}] the failed header should start with "Failed", got: ${seen.head}. Still open on Today: ${open || "nothing"}`);
          }
          if (seen.tall > 1.6) throw new Error(`[${device}] the failed header wraps (${seen.tall} lines): ${seen.head}`);
          if (seen.lines.some((x) => /Stopped|Fake failure/.test(x))) throw new Error(`[${device}] the red line repeats the failure: ${seen.lines.join(" | ")}`);
        }
        await settled(page, `reactions-${shotName}-${device === "phone" ? "larger" : "large"}`);
      }
      // Icons on a phone are at least 44 px to touch.
      if (device === "phone") {
        const small = await page.evaluate(() => [...document.querySelectorAll("#messages .actions button")].map((x) => { const r = x.getBoundingClientRect(); return Math.min(r.width, r.height); }).filter((n) => n > 0 && n < 44));
        if (small.length) throw new Error("a reply icon is under 44 px: " + small.join(","));
      }
    }
  });
};
