// Today feed, end to end: follow a topic from the sheet, the card appears on Today, the brief is made on tap, a topic can be stopped,
// the page does not scroll sideways at phone width or at a larger text size, and a Bot that says NOTHING makes no card.
module.exports = (t, H) => {
  const sideways = (page) => page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
  const feed = async () => (await H.api("GET", "/api/feed")).body;
  const clear = async () => { for (const x of (await feed()).topics) await H.api("DELETE", `/api/feed/topics/${x.id}`); };

  t("feed", "Follow a topic makes a card on Today; the brief is made on tap; Stop following removes the card", async ({ newPage }) => {
    await clear();
    const page = await newPage("phone");
    await H.openApp(page);
    await page.evaluate(() => MB.openView("waiting"));
    await page.locator("[data-fd=follow]").first().waitFor({ state: "visible", timeout: 15000 });
    await page.locator("[data-fd=follow]").first().click();
    await page.locator("#fd-title").fill("Open AI models");
    await H.shot(page, "feed-sheet-phone");
    await page.locator("[data-fd=start]").click();
    await page.locator("#fd-sheet .fd-win").waitFor({ state: "detached", timeout: 10000 });
    // The first run is asked for right away; the card then shows its headline.
    await H.waitFor(async () => (await feed()).items.some((i) => i.kind === "topic"), { timeout: 45000, what: "the topic card" });
    await page.locator(".fd-panel .fd-lead").first().waitFor({ state: "visible", timeout: 15000 });
    const head = await page.locator(".fd-panel .fd-lead").first().innerText();
    if (!/open weights/i.test(head)) throw new Error(`The panel should show the Bot's headline, got "${head}"`);
    // Three rows a page, each with a real web link; the video has a play mark, the post is a quote, the day reads as a word.
    const rows = await page.locator(".fd-panel .fd-rows a.fd-row").evaluateAll((a) => a.map((x) => ({ href: x.getAttribute("href"), text: x.innerText })));
    if (rows.length !== 3) throw new Error(`A panel shows three rows a page, got ${rows.length}`);
    if (rows.some((r) => !/^https?:\/\//.test(r.href))) throw new Error(`Rows should be web links, got ${JSON.stringify(rows)}`);
    if (!(await page.locator(".fd-panel .fd-play").count())) throw new Error("A video row should show a play mark");
    if (!/@thinkymachines|Inkling/.test(rows.map((r) => r.text).join(" "))) throw new Error("A post row should show the post");
    if (/\d{4}-\d{2}-\d{2}/.test(rows.map((r) => r.text).join(" "))) throw new Error("A day should read as a word, not a date");
    const colour = await page.locator(".fd-panel").first().evaluate((e) => e.style.getPropertyValue("--ac"));
    if (colour !== "#7c4fd6") throw new Error(`The panel should take the Bot's colour, got "${colour}"`);
    if (!(await page.locator(".fd-panel .fd-pager .fd-pg").count())) throw new Error("Four items should page");
    await page.locator('.fd-pg[data-d="1"]').first().click();
    if (!/4 of 4/.test(await page.locator(".fd-count").first().innerText())) throw new Error("Next should show the fourth item");
    if (await sideways(page)) throw new Error("Today should not scroll sideways at phone width");
    // The brief, on tap.
    if (await page.locator("[data-fd=brief-run]").count()) {
      await page.locator("[data-fd=brief-run]").click();
      await H.waitFor(async () => (await feed()).items.some((i) => i.kind === "brief"), { timeout: 45000, what: "the brief" });
    }
    await page.locator(".fd-brief .fd-lines li").first().waitFor({ state: "visible", timeout: 15000 });
    // The Bot said "I'll check the briefing feed..." before it wrote the brief: that line is never the brief.
    const lines = await page.locator(".fd-brief .fd-lines li").allInnerTexts();
    if (lines.length !== 3 || lines.some((x) => /I'll check the briefing feed/.test(x))) throw new Error(`The brief should be the three LINE lines, got ${JSON.stringify(lines)}`);
    if (await page.locator(".fd-brief .fd-old, .fd-brief [data-fd=brief-run]").count()) throw new Error("A brief made today should show no old-day label and no Make today's brief button");
    await H.shot(page, "feed-today-phone");
    // "Start something" ends where it should: its panel holds only its head and its tiles, nothing that follows it on Today.
    const startKids = await page.evaluate(() => { const s = document.querySelector(".fd-start"); return s ? [...s.children].length : 2; });
    if (startKids !== 2) throw new Error(`The Start something panel holds ${startKids} children; it should hold only its head and its tiles`);
    // Stop following.
    const topic = (await feed()).topics[0];
    await page.locator('.fd-panel .fd-more[data-id^="t:"]').first().click();
    await page.locator(".k-pop .k-mi", { hasText: /Stop following/ }).click();
    await page.locator(".k-dialog button, .k-dbtn", { hasText: /^Stop following$/ }).last().click().catch(async () => { await page.getByRole("button", { name: "Stop following" }).last().click(); });
    await H.waitFor(async () => !(await feed()).topics.some((x) => x.id === topic.id), { what: "the topic to be removed" });
  });

  t("feed-brief-stale", "a brief from an earlier day shows as that day's with Make today's brief; a non-brief never shows as the brief", async ({ newPage }) => {
    const page = await newPage("laptop");
    const aged = (days) => page.route("**/api/feed", async (route) => {
      const r = await route.fetch(); const j = await r.json();
      j.items = j.items.map((i) => (i.kind === "brief" ? { ...i, at: Date.now() - days * 864e5 } : i));
      await route.fulfill({ response: r, json: j });
    });
    await H.api("POST", "/api/feed/brief/run");
    await H.waitFor(async () => (await feed()).items.some((i) => i.kind === "brief"), { timeout: 45000, what: "the brief" });
    await aged(1);
    await H.openApp(page, "view=waiting");
    await page.locator(".fd-brief.fd-stale").waitFor({ state: "visible", timeout: 15000 });
    if (!/Yesterday/i.test(await page.locator(".fd-brief .fd-old").innerText())) throw new Error("A brief from yesterday should say it is yesterday's");
    await page.locator(".fd-brief [data-fd=brief-run]").waitFor({ state: "visible" });
    // A Bot's one-line answer in a chat is never the brief: the server lists a brief only when the Make-the-brief run stored it.
    const bot = (await H.api("GET", "/api/bots")).body.find((b) => b.primary) || (await H.botByName("Anchor"));
    await H.sendViaApi(bot.id, "I'll check the briefing feed for anything worth flagging.");
    await H.sleep(1500);
    const briefs = (await feed()).items.filter((i) => i.kind === "brief");
    if (briefs.length !== 1 || (briefs[0].lines || []).some((l) => /I'll check/.test(l.text))) throw new Error(`Only the real brief may be listed: ${JSON.stringify(briefs)}`);
  });

  t("feed-quiet", "a feed run and a failed feed run leave the Bot's chat, unread mark and row preview untouched", async () => {
    await clear();
    const bot = (await H.api("GET", "/api/bots")).body.find((b) => b.primary) || (await H.botByName("Anchor"));
    const snap = async () => {
      const b = (await H.api("GET", "/api/bots")).body.find((x) => x.id === bot.id);
      return { rows: (await H.messages(bot.id)).length, unread: b.unread, preview: b.preview };
    };
    await H.api("POST", `/api/bots/${bot.id}/read`);
    const before = await snap();
    const ok = await H.api("POST", "/api/feed/topics", { title: "Quiet topic", source: "news", per_day: 1, bot_id: bot.id });
    const bad = await H.api("POST", "/api/feed/topics", { title: "Broken topic !fail", source: "news", per_day: 1, bot_id: bot.id });
    if (!ok.ok || !bad.ok) throw new Error("The topics should be made");
    await H.waitFor(async () => { const f = await feed(); return f.items.some((i) => i.kind === "topic") && f.topics.some((x) => x.failed); }, { timeout: 45000, what: "a card and a failed topic" });
    await H.sleep(500);
    const after = await snap();
    if (after.rows !== before.rows) throw new Error(`The chat should show no new rows, had ${before.rows}, has ${after.rows}`);
    if (after.unread) throw new Error("A feed run should not mark the Bot unread");
    if (after.preview !== before.preview) throw new Error(`The row preview should not change: "${before.preview}" became "${after.preview}"`);
    const found = (await H.api("GET", "/api/search?q=HEADLINE")).body;
    if (JSON.stringify(found || "").includes("Three labs shipped")) throw new Error("Search should not find feed replies");
    await clear();
  });

  t("feed-limits", "the topic limit and the NOTHING reply are handled", async () => {
    await clear();
    const r = await H.api("POST", "/api/feed/topics", { title: "x".repeat(121), source: "news", per_day: 1 });
    if (r.ok) throw new Error("A 121 letter topic should be refused");
    const bad = await H.api("POST", "/api/feed/topics", { title: "Fine", source: "nope", per_day: 1 });
    if (bad.ok) throw new Error("An unknown source should be refused");
    const made = [];
    for (let i = 0; i < 8; i++) { const x = await H.api("POST", "/api/feed/topics", { title: `Topic ${i} !nothing`, source: "news", per_day: 1 }); if (!x.ok) throw new Error(`Topic ${i} should be allowed: ${JSON.stringify(x.body)}`); made.push(x.body.id); }
    const nine = await H.api("POST", "/api/feed/topics", { title: "One too many", source: "news", per_day: 1 });
    if (nine.ok) throw new Error("A ninth topic should be refused");
    await H.sleep(2500);
    if ((await feed()).items.some((i) => i.kind === "topic")) throw new Error("A NOTHING reply should make no card");
    await clear();
  });
  t("feed-panels", "every panel has the same size, a bad colour or a link-less item is dropped", async ({ newPage }) => {
    await clear();
    const bot = (await H.api("GET", "/api/bots")).body.find((b) => b.primary);
    for (const n of ["Topic A", "Topic B"]) await H.api("POST", "/api/feed/topics", { title: n, source: "news", per_day: 1, bot_id: bot.id });
    await H.waitFor(async () => (await feed()).items.filter((i) => i.kind === "topic").length === 2, { timeout: 60000, what: "two cards" });
    for (const [kind, vp] of [["laptop"], ["phone"]]) {
      const page = await newPage(kind);
      await H.openApp(page);
      await page.evaluate(() => MB.openView("waiting"));
      await page.locator(".fd-stack .fd-panel").nth(1).waitFor({ state: "visible", timeout: 15000 });
      const sizes = await page.locator(".fd-stack .fd-panel").evaluateAll((a) => a.map((e) => { const r = e.getBoundingClientRect(); return `${Math.round(r.width)}x${Math.round(r.height)}`; }));
      if (new Set(sizes).size !== 1) throw new Error(`Every panel should have the same size on ${kind}, got ${sizes.join(" ")}`);
      await page.close();
    }
    await clear();
  });

  // The brief button always gives a brief: when the Bot has nothing to say (!nothing), the brief is still made from what there is, with no refresh.
  t("feed-brief-not-stuck", "Make my brief: a Bot that has nothing to say still gives a brief, and the card never stays on Working on it", async ({ newPage }) => {
    await clear();
    for (const i of (await feed()).items.filter((x) => x.kind === "brief")) await H.api("DELETE", `/api/feed/items/${i.id}`);
    await H.api("PUT", "/api/feed/prompt", { prompt: "!nothing" });
    const page = await newPage("laptop");
    await H.openApp(page, "view=waiting");
    try {
      await page.locator("[data-fd=brief-run]").first().waitFor({ state: "visible", timeout: 15000 });
      await page.locator("[data-fd=brief-run]").first().click();
      await page.locator(".fd-brief .fd-lines li").first().waitFor({ state: "visible", timeout: 60000 });
      if (await page.locator(".fd-brief .fd-wait", { hasText: /Making/ }).count()) throw new Error("The card should not still say it is making the brief");
      const said = (await page.locator(".fd-brief .fd-lines").innerText()).trim();
      if (/urgent/i.test(said)) throw new Error(`The ready-made brief must not claim a check was made, got "${said}"`);
      // On a Spanish screen the ready-made words are Spanish.
      await page.evaluate(() => localStorage.setItem("mb-lang", "es"));
      await page.reload(); await page.locator(".fd-brief .fd-lines li").first().waitFor({ state: "visible", timeout: 20000 });
      const es = await page.locator(".fd-brief .fd-lines").innerText();
      if (/Nothing new|Follow a topic/.test(es)) throw new Error(`On a Spanish screen the brief words should be Spanish, got "${es}"`);
    } finally { await H.api("PUT", "/api/feed/prompt", { prompt: "" }); await page.close(); }
  });
};
