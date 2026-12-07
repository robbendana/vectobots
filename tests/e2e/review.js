// Checks added after the design review of the Blocks build: the entrance motion never replays the Bot wall, a stop is not a failure,
// "Done" clears, the chosen button is marked, the wall keeps its order while a card is answered, a failed Bot is not a resting cell,
// faces show in the chat, Bots sleep after 12 quiet hours, the temper picker, and the phone header. They run at the owner's real
// sizes: "laptop" is 1280x633 and "phone" is 390x844.
module.exports = (t, H) => {
  const cellOf = (page, id) => page.locator(`#bot-list .bot-row[data-id="${id}"]`);
  const mkBot = async (name) => { const r = await H.api("POST", "/api/bots", { name }); if (!r.ok) throw new Error(`Could not make ${name}: ${r.status}`); return r.body; };
  const del = (id) => H.api("DELETE", `/api/bots/${id}`);
  const mood = (page, id) => page.evaluate((i) => MB.moodOf(MB.bot(i)), id);
  const running = (page, sel, names) => page.evaluate(([s, n]) => [...document.querySelectorAll(s)].flatMap((e) => e.getAnimations({ subtree: true })).filter((a) => n.includes(a.animationName) && a.playState === "running").length, [sel, names]);

  t("review", "B1: a change of place never makes the Bot wall pop in again", async ({ newPage }) => {
    for (const size of ["laptop", "phone"]) {
      const page = await newPage(size);
      await H.openApp(page, "view=waiting");
      await H.sleep(2200); // the first-load arrival is over
      const wall = "#bot-list, #primary-bot";
      for (const hash of ["view=activity", "view=library", "view=waiting"]) {
        await page.evaluate((h) => { location.hash = h; }, hash);
        for (const ms of [30, 150, 350]) {
          await H.sleep(ms);
          const n = await running(page, wall, ["pop", "view", "chase", "chase2"]);
          if (n) throw new Error(`[${size}] ${hash}: ${n} entrance animation(s) are running on the Bot wall`);
        }
      }
      const a = await H.botByName("Anchor");
      await page.evaluate((id) => MB.openBot(id), a.id);
      for (const ms of [30, 150, 350]) {
        await H.sleep(ms);
        const n = await running(page, wall, ["pop", "view", "chase", "chase2"]);
        if (n) throw new Error(`[${size}] opening a chat: ${n} entrance animation(s) are running on the Bot wall`);
      }
    }
  });

  t("review", "B2: Stop is not a failure, a real failure shows fail and Last run failed, a new run clears Done", async ({ newPage }) => {
    const b = await mkBot("Stop check");
    try {
      const page = await newPage("laptop");
      // The live stream must be connected before the first run: an event that comes earlier is lost to this page.
      const live = page.waitForResponse((r) => r.url().endsWith("/api/events"), { timeout: 20000 });
      await H.openApp(page, "view=waiting");
      await live;
      // A finished run leaves "Done".
      await H.sendViaApi(b.id, "hello");
      await H.waitFor(() => page.evaluate((i) => !!MB.doneLine(i), b.id), { timeout: 15000, what: "a Done line after a finished run" });
      // A new run clears it, and Stop is not a failure.
      await H.sendViaApi(b.id, "!sh sleep 20");
      await H.waitFor(() => page.evaluate((i) => MB.bot(i).working, b.id), { what: "the run to start" });
      if (await page.evaluate((i) => !!MB.doneLine(i), b.id)) throw new Error("A new run should clear the old Done line");
      await H.api("POST", `/api/bots/${b.id}/stop`);
      await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.error && /^Stopped\.?$/.test(m.text.trim())), { what: "the Stopped. message" });
      await H.waitFor(() => page.evaluate((i) => !MB.bot(i).working, b.id), { what: "the Bot to stop" });
      // The page has taken the stop in when the server lists the run as stopped (Today no longer lists finished runs; Settings > Activity does, checked below).
      const stoppedTasks = async () => ((await H.api("GET", `/api/tasks?bot=${b.id}`)).body.items || []).filter((i) => i.status === "stopped" && /sleep 20/.test(i.title || ""));
      await H.waitFor(async () => (await stoppedTasks()).length > 0, { timeout: 20000, what: "the stopped run in the task list" });
      if ((await mood(page, b.id)) !== "idle") throw new Error(`A stop by the owner should show the idle face, it shows ${await mood(page, b.id)}`);
      if (await page.evaluate((i) => !!MB.doneLine(i), b.id)) throw new Error("A stop must not leave a Done line");
      const cell = cellOf(page, b.id);
      if (/Done|failed/i.test(await cell.locator(".preview").innerText().catch(() => ""))) throw new Error("A stopped Bot's cell should say nothing about Done or failure");
      // WHICH face is drawn on the cell (not only that one is): the resting one.
      const wallFace = await cell.locator(".face").first().getAttribute("data-state");
      if (wallFace !== "idle") throw new Error(`The stopped Bot's cell should draw the idle face, it draws ${wallFace}`);
      // Settings > Activity: the run reads Stopped, calm, never Failed.
      const stopped = await stoppedTasks();
      if (stopped.length !== 1) throw new Error(`the server should list one stopped run, it lists ${stopped.length}`);
      await H.costsAll(page);
      const key = String(stopped[0].id);
      await H.waitFor(() => page.evaluate((k) => !!document.querySelector(`.wd-item[data-key="${k}"]`), key), { timeout: 20000, what: "the stopped run in Activity" });
      const row = await page.evaluate((k) => { const r = document.querySelector(`.wd-item[data-key="${k}"]`); return { text: r.querySelector(".wd-src")?.textContent.trim(), bad: !!r.querySelector(".wd-title.failed, .wd-src .bad") }; }, key);
      if (row.text !== "Stopped" || row.bad) throw new Error(`Activity should say Stopped, calm, for a run the owner stopped, it says ${JSON.stringify(row)}`);
      // The chat: the face beside "Stopped." is the idle one, not fail.
      await page.evaluate((i) => MB.openBot(i), b.id);
      // The owner's stop is shown once: the "Stopped after" run line stands in for the "Stopped." bubble.
      await page.waitForSelector("#messages .bubble.error, #messages .task-line", { timeout: 10000 });
      const chatFace = await page.evaluate(() => { const r = [...document.querySelectorAll("#messages .msg-row.bot")].find((x) => x.querySelector(".bubble.error, .task-line")); return r?.querySelector(".mface .face")?.getAttribute("data-state") ?? null; });
      if (chatFace !== "idle" && !(chatFace === null && await page.evaluate(() => !document.querySelector("#messages .bubble.error")))) throw new Error(`The face beside Stopped. should be idle, it is ${chatFace}`);
      // Costs, Only failed: the stopped run is not listed. The Bot filter keeps the list to this Bot.
      const onlyFailed = async () => {
        await page.evaluate(() => MB.openView("activity"));
        await H.costsAll(page);
        await page.waitForSelector('[data-act="failed"]', { timeout: 15000 });
        await page.locator("select[data-botsel]").selectOption({ label: "Stop check" });
        if ((await page.locator('[data-act="failed"]').getAttribute("aria-pressed")) !== "true") await page.locator('[data-act="failed"]').click();
        await H.waitFor(() => page.evaluate(() => document.querySelector('[data-act="failed"]')?.getAttribute("aria-pressed") === "true" && !/Loading/.test(document.querySelector(".act.wd")?.innerText || "Loading") && !document.querySelector(".wd-item.running") && !document.querySelector(".wd-list[aria-busy]")), { timeout: 20000, what: "the Only failed list" });
        const titles = await page.locator(".wd-item .wd-title").allInnerTexts();
        await page.locator('[data-act="failed"]').click(); // leave the toggle off for what follows
        return titles.map((x) => x.trim());
      };
      const failedNow = await onlyFailed();
      if (failedNow.some((x) => /sleep 20/.test(x))) throw new Error(`Only failed lists a run the owner stopped: ${JSON.stringify(failedNow)}`);
      await page.evaluate(() => MB.openView("waiting"));
      // A real failure: fail face, a wide cell, one line, never amber.
      await H.sendViaApi(b.id, "that !fail");
      await H.waitFor(async () => (await mood(page, b.id)) === "fail", { timeout: 15000, what: "the fail face after a failed run" });
      await H.waitFor(async () => (await cell.locator(".preview").innerText().catch(() => "")).trim() === "Last run failed", { what: "the line Last run failed" });
      const cls = await cell.evaluate((el) => el.className);
      if (!/\bs-failed\b/.test(cls) || /\brest\b/.test(cls)) throw new Error(`A failed Bot is not a resting cell: ${cls}`);
      const col = await cell.locator(".preview").evaluate((el) => getComputedStyle(el).color);
      const amber = await page.evaluate(() => { const d = document.createElement("i"); d.style.color = "var(--signal)"; document.body.appendChild(d); const c = getComputedStyle(d).color; d.remove(); return c; });
      if (col === amber) throw new Error("Last run failed must not be amber");
      const failFace = await cell.locator(".face").first().getAttribute("data-state");
      if (failFace !== "fail") throw new Error(`A failed Bot's cell should draw the fail face, it draws ${failFace}`);
      // Costs, Only failed: the real failure is listed, the stopped run still is not.
      await H.waitFor(async () => (await onlyFailed()).some((x) => /that !fail/.test(x)), { timeout: 20000, what: "the failed run in Only failed" });
      const listed = await onlyFailed();
      if (listed.some((x) => /sleep 20/.test(x))) throw new Error(`Only failed lists the stopped run too: ${JSON.stringify(listed)}`);
      await page.evaluate(() => MB.openView("waiting"));
      // An error message always shows its face, even right after another Bot message.
      const replies = async () => (await H.messages(b.id)).filter((m) => m.role === "bot").length;
      let n = await replies();
      await H.sendViaApi(b.id, "hello again");
      await H.waitFor(async () => (await replies()) > n, { timeout: 20000, what: "the reply to hello again" });
      n = await replies();
      await H.sendViaApi(b.id, "again !fail");
      await H.waitFor(async () => (await replies()) > n, { timeout: 20000, what: "the reply to again !fail" });
      await page.evaluate((i) => MB.openBot(i), b.id);
      await page.waitForSelector("#messages .bubble.error", { timeout: 10000 });
      const bare = await page.evaluate(() => [...document.querySelectorAll("#messages .msg-row.bot")].filter((r) => r.querySelector(".bubble.error") && !r.querySelector(".mface")).length);
      if (bare) throw new Error("An error message should always show the Bot's face");
      await page.evaluate(() => MB.openBot(MB.bots().find((x) => x.primary).id)); // looking at another Bot, so this one can be unread next
      // Opening the chat cleared the fail; a reply while another chat is open marks the cell unread (no dot).
      await H.waitFor(async () => (await mood(page, b.id)) !== "fail", { what: "opening the chat to clear the fail" });
      await H.sendViaApi(b.id, "one more");
      await H.waitFor(async () => (await cellOf(page, b.id).evaluate((c) => c.classList.contains("unread"))) === true, { timeout: 15000, what: "the unread mark on the cell" });
      if ((await cellOf(page, b.id).locator(".un-dot").count()) !== 0) throw new Error("an idle Bot should show no dot");
    } finally { await H.sleep(500); await del(b.id); }
  });

  // One decision for face, cell and words: a Bot with a working job whose last run failed shows the fail face, a failed cell and "Last run failed" (not "working").
  t("review", "B2: a Bot with a working job and a failed run shows the fail face, a failed cell and Last run failed, at both sizes", async ({ newPage }) => {
    const F = require("./jobs-fixture")(H);
    const b = await mkBot("Failjobcheck");
    const anchor = await H.botByName("Anchor");
    const name = `E2E failjob ${Date.now() % 100000}`;
    let projectId = null;
    try {
      const made = await H.api("POST", "/api/rooms", { name, goal: "Check a failed run on a Bot that has a working job", members: [anchor.id, b.id], lead: anchor.id, budgetUsd: 3 });
      if (!made.ok) throw new Error(`Creating the project failed: ${made.status}`);
      projectId = made.body.id;
      await H.waitFor(async () => (await H.messages(anchor.id)).some((m) => m.role === "room" && m.text.includes(name)), { what: "the kickoff note to reach the lead" });
      await H.waitFor(async () => (await H.api("GET", "/api/bots")).body.find((x) => x.id === anchor.id)?.working === false, { timeout: 30000, what: "the lead to finish the kickoff run" });
      await F.asBot(anchor, name, `piece add ${F.q("Fail job")} --owner Failjobcheck`);
      await F.asBot(b, name, "piece set 1 --state working");
      await H.waitFor(async () => (await H.api("GET", "/api/bots")).body.find((x) => x.id === b.id)?.job?.status === "working", { what: "the Bot's job to be working" });
      const sizes = ["laptop", "phone"], pages = [];
      for (const size of sizes) {
        const page = await newPage(size);
        await H.openApp(page, "view=waiting");
        if (size === "phone") { await page.evaluate((i) => MB.openBot(i), anchor.id); await page.waitForSelector("#input", { state: "visible" }); await page.locator("[data-mobile-back]").first().click(); }
        pages.push(page);
      }
      await H.sendViaApi(b.id, "that !fail");
      for (const page of pages) {
        const size = page.size, cell = cellOf(page, b.id);
        await H.waitFor(async () => (await mood(page, b.id)) === "fail", { timeout: 30000, what: `[${size}] the fail face on a Bot with a working job` });
        await H.waitFor(async () => (await cell.locator(".preview").innerText().catch(() => "")).trim() === "Last run failed", { timeout: 15000, what: `[${size}] the line Last run failed` });
        const cls = await cell.evaluate((el) => el.className);
        if (!/\bs-failed\b/.test(cls) || /\bs-working\b/.test(cls)) throw new Error(`[${size}] the cell state should be failed, not working: ${cls}`);
        if (!/\bs-failed\b/.test(cls) || /\brest\b/.test(cls)) throw new Error(`[${size}] a failed Bot is a wide cell, not a resting one: ${cls}`);
        const face = await cell.locator(".face").first().getAttribute("data-state");
        if (face !== "fail") throw new Error(`[${size}] the cell should draw the fail face, it draws ${face}`);
        await cell.locator(".preview").waitFor({ state: "visible", timeout: 5000 });
        const job = await page.evaluate((i) => MB.bot(i).job?.status, b.id);
        if (job !== "working") throw new Error(`[${size}] the job itself is still working, the page says ${job}`);
      }
    } finally {
      if (projectId) await H.api("PATCH", `/api/rooms/${projectId}`, { status: "done" });
      await F.clearCards();
      await del(b.id);
    }
  });

  t("review", "S1: the chosen button is marked when a card is answered, by key and by click", async ({ newPage }) => {
    const b = await mkBot("Picked check"); // its own Bot, so a card left open does not hold up the starter Bots
    try {
      for (const how of ["key", "click"]) {
        const page = await newPage("laptop");
        await H.openApp(page, "view=waiting");
        await H.sendViaApi(b.id, `!tool Bash ${JSON.stringify({ command: `git push origin picked-${how}` })}`);
        await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.question && m.question.picked == null), { timeout: 20000, what: "the card" });
        await page.waitForSelector(".wt-card [data-answer]", { timeout: 20000 });
        const first = page.locator(".wt-card", { hasText: "Picked check" }).first(); // the card of this Bot, whatever order the others are in
        await first.waitFor({ timeout: 10000 });
        const want = how === "key" ? "0" : "1";
        if (how === "key") { await first.locator('[data-answer="0"]').focus(); await page.keyboard.press("a"); } // with focus inside a card, A answers that card
        else await first.locator('[data-answer="1"]').click();
        const picked = await page.waitForSelector(".wt-card.answered [data-answer].picked", { timeout: 15000 }).then((h) => h.getAttribute("data-answer")); // the marked button shows as soon as the answer is taken; a busy machine may be slow to draw it
        if (!(await page.locator(".wt-card.answered", { hasText: "Picked check" }).count())) throw new Error(`By ${how}: the answered card is not this Bot's`);
        if (picked !== want) throw new Error(`By ${how}: the marked button should be option ${want}, it was ${picked}`);
        const bg = await page.locator(".wt-card.answered .picked").first().evaluate((el) => getComputedStyle(el).backgroundColor);
        if (!/rgb\(\s*\d+,\s*\d+,\s*\d+\)/.test(bg)) throw new Error("The chosen button should have a solid colour");
        await H.waitFor(async () => (await page.locator(".wt-card", { hasText: "Picked check" }).count()) === 0, { timeout: 15000, what: "the answered card to leave Today" });
      }
    } finally { await del(b.id); }
  });

  t("review", "S2: the wall keeps its order while a card is answered, and untouched cells stay the same nodes", async ({ newPage }) => {
    const bots = [await mkBot("Order A"), await mkBot("Order B"), await mkBot("Order C")];
    try {
      const page = await newPage("laptop");
      await H.openApp(page, "view=waiting");
      const [a, b, c] = bots;
      await H.sendViaApi(c.id, `!tool Bash ${JSON.stringify({ command: "git push origin order-check" })}`);
      await H.waitFor(async () => (await mood(page, c.id)) === "needs", { timeout: 20000, what: "the needs face on Order C" });
      const ids = bots.map((x) => x.id);
      await page.evaluate((ids) => {
        window.__nodes = Object.fromEntries(ids.map((i) => [i, document.querySelector(`#bot-list .bot-row[data-id="${i}"]`)]));
        window.__orders = [];
        const list = document.getElementById("bot-list");
        const snap = () => window.__orders.push([...list.children].map((e) => e.dataset.id));
        snap();
        new MutationObserver(snap).observe(list, { childList: true });
      }, ids);
      const card = (await H.messages(c.id)).find((m) => m.question && m.question.picked == null);
      await H.api("POST", `/api/bots/${c.id}/messages`, { text: "Deny", answer: { messageId: card.id, option: 1 } });
      await H.waitFor(async () => (await mood(page, c.id)) !== "needs", { what: "the card to be answered" });
      await H.sleep(1200);
      const { orders, same } = await page.evaluate((ids) => ({ orders: window.__orders, same: ids.map((i) => window.__nodes[i] === document.querySelector(`#bot-list .bot-row[data-id="${i}"]`)) }), ids);
      const final = orders[orders.length - 1].filter((i) => ids.includes(i));
      const dist = (o) => { const f = o.filter((i) => ids.includes(i)); let n = 0; for (let x = 0; x < f.length; x++) for (let y = x + 1; y < f.length; y++) if (final.indexOf(f[x]) > final.indexOf(f[y])) n++; return n; };
      const start = dist(orders[0]);
      for (const o of orders) if (dist(o) > start) throw new Error(`The wall was in a worse order part way: ${JSON.stringify(orders)}`);
      // The two cells that did not change are the very same nodes (their faces never restarted).
      const untouched = ids.filter((i) => i !== c.id);
      if (untouched.some((i) => !same[ids.indexOf(i)])) throw new Error("An untouched cell was rebuilt");
      void a; void b;
    } finally { for (const x of bots) await del(x.id); }
  });

  t("review", "S8: a Bot with no activity sleeps after 12 hours; a Bot made now, or opened, is awake", async ({ newPage }) => {
    const b = await mkBot("Sleeper check");
    try {
      const page = await newPage("laptop");
      await page.addInitScript(() => { const real = Date.now.bind(Date); Date.now = () => real() + 13 * 3600e3; }); // 13 hours later
      await H.openApp(page, "view=waiting");
      await H.waitFor(async () => (await mood(page, b.id)) === "asleep", { timeout: 15000, what: "a Bot that never had a message to sleep" });
      await page.evaluate((i) => MB.openBot(i), b.id);
      await H.waitFor(async () => (await mood(page, b.id)) !== "asleep", { what: "opening its chat to wake it" });
      const made = await page.evaluate(async () => { const r = await MB.api("POST", "/api/bots", { name: "Fresh check" }); return r.id; });
      try {
        await H.waitFor(() => page.evaluate((i) => !!MB.bot(i), made), { what: "the new Bot to arrive" });
        if ((await mood(page, made)) === "asleep") throw new Error("A Bot the page just saw being made should be awake");
      } finally { await del(made); }
    } finally { await del(b.id); }
  });

  t("review", "S9: each temper plays its move once on the preview face, keeps focus, and its label fits", async ({ newPage }) => {
    const b = await mkBot("Temper check");
    try {
      for (const size of ["laptop", "phone"]) {
        const page = await newPage(size);
        await H.openApp(page);
        await page.evaluate((i) => MB.openBot(i), b.id);
        await page.waitForSelector("#input", { state: "visible" });
        await page.evaluate(() => document.getElementById("details-btn").click());
        await H.openFold(page, "more");
        await page.waitForSelector(".tp-btn");
        const cut = await page.evaluate(() => [...document.querySelectorAll("#details .tp-btn > span:last-child")].filter((s) => s.scrollWidth > s.clientWidth + 0.5).map((s) => s.textContent));
        if (cut.length) throw new Error(`[${size}] temper labels are cut: ${cut.join(", ")}`);
        const btn = page.locator('#details .tp-btn[data-temper-set="eager"]');
        await btn.hover();
        await H.waitFor(() => page.evaluate(() => !!document.querySelector("#details .d-head .fw.poking")), { timeout: 2000, what: "the preview face to play the move" });
        const poke = await page.evaluate(() => document.querySelector("#details .d-head .fw.poking").style.getPropertyValue("--poke"));
        if (poke !== "poke-hop") throw new Error(`[${size}] eager should play poke-hop, got ${poke}`);
        await btn.click();
        await H.waitFor(() => page.evaluate(() => document.activeElement?.dataset?.temperSet === "eager"), { what: "focus to stay on the temper just picked" });
      }
    } finally { await del(b.id); }
  });

  t("review", "S12: the phone chat header has the Bot's face, one status line with no money in it, and the faint poster inside its clip box", async ({ newPage }) => {
    const page = await newPage("phone");
    const a = await H.botByName("Anchor");
    await H.openApp(page);
    await page.evaluate((i) => MB.openBot(i), a.id);
    await page.waitForSelector("#input", { state: "visible" });
    const r = await page.evaluate(() => {
      const q = (s) => document.querySelector(s), cs = (e) => (e ? getComputedStyle(e) : null);
      const root = parseFloat(getComputedStyle(document.documentElement).fontSize), s = q(".who-btn .s"), n = q(".who-btn .n"), f = q(".who-btn .fw, .who-btn .face"), box = (e) => (e ? e.getBoundingClientRect() : null);
      return { poster: q(".chat-header .clip #ch-poster svg") ? "yes" : "none", posterOpacity: q("#ch-poster") ? +cs(q("#ch-poster")).opacity : 0, face: f ? Math.round(box(f).width) : 0, name: +(parseFloat(cs(n).fontSize) / root).toFixed(4), weight: cs(n).fontWeight,
        status: s ? { display: cs(s).display, size: +(parseFloat(cs(s).fontSize) / root).toFixed(4), cut: s.scrollWidth > s.clientWidth + 1 } : null,
        cost: [...document.querySelectorAll(".who-btn .s .cost")].map((e) => ({ display: getComputedStyle(e).display, cut: e.scrollWidth > e.clientWidth + 1 })),
        sideways: document.documentElement.scrollWidth > innerWidth };
    });
    // Rob approved keeping the faint Bot poster in the header (Nov 19); it sits in the strip's clip box at 9 percent (6 in light), never in the fade.
    // Rob asked (Nov 24) for the ghost face behind the header to go: the header holds no poster any more.
    if (r.poster === "yes" && r.posterOpacity > 0.1) throw new Error(`The chat header should hold no Bot poster, or only a faint one: ${JSON.stringify([r.poster, r.posterOpacity])}`);
    if (r.face < 36) throw new Error(`The Bot's face in the phone chat header should be 38 px, it is ${r.face}`);
    if (r.name !== 1.1875 || r.weight !== "600") throw new Error(`The name should be 1.1875 rem (19 px), weight 600 (the sober look): ${JSON.stringify(r)}`);
    if (r.status && r.status.display !== "none" && r.status.size !== 0.8438) throw new Error(`The status line should be .84375 rem (13.5 px): ${JSON.stringify(r.status)}`);
    if (r.cost.length) throw new Error("Money is detail: the chat header shows status only; spend is the first row of the ... menu");
    if (r.sideways) throw new Error("The phone chat header made the page scroll sideways");
  });

  // Design strategy decision 1 (approved by Rob, Nov 17): "Drop the caption 'At API prices. On a subscription you are not
  // charged this.'" The figures are now money paid, so the caption would be wrong; plan use is written ≈$ beside them.
  t("review", "Costs: no 'At API prices' caption; the figures are money paid, whole, at both sizes", async ({ newPage }) => {
    for (const size of ["laptop", "phone"]) {
      const page = await newPage(size);
      await H.openApp(page, "view=activity");
      await page.waitForSelector(".wd-figs", { timeout: 10000 });
      if (await page.locator(".wd-cap").count()) throw new Error(`[${size}] the old caption is back`);
      if (/At API prices/.test(await page.locator(".wd").innerText())) throw new Error(`[${size}] "At API prices" should not be on Costs`);
      const cut = await page.evaluate(() => [...document.querySelectorAll(".wd-amt, .wd-onplan")].some((e) => e.scrollWidth > e.clientWidth + 0.5 || e.getBoundingClientRect().right > innerWidth));
      if (cut) throw new Error(`[${size}] a figure is cut`);
      await H.shot(page, "costs-no-caption");
    }
  });

  t("review", "N8: the laptop search and New Bot buttons have a 40 px hit area, and the wall does not cover it", async ({ newPage }) => {
    const page = await newPage("laptop");
    await H.openApp(page);
    await H.sleep(800);
    const bad = await page.evaluate(() => ["search-btn", "new-btn"].flatMap((id) => {
      const e = document.getElementById(id), b = e.getBoundingClientRect(), out = [];
      if (b.width > 32 || b.height > 32) out.push(`${id} icon grew to ${Math.round(b.width)}x${Math.round(b.height)}`);
      for (const [dx, dy] of [[19, 0], [-19, 0], [0, 19], [0, -19]]) { const hit = document.elementFromPoint(b.left + b.width / 2 + dx, b.top + b.height / 2 + dy); if (hit !== e && !e.contains(hit)) out.push(`${id}: ${dx},${dy} hits ${hit && (hit.id || hit.className)}`); }
      return out;
    }));
    if (bad.length) throw new Error(bad.join("; "));
  });
};
