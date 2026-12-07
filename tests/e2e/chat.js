// Core checks that must pass on the foundation alone: login, starter Bots, chat, routines, settings.
module.exports = (t, H) => {
  t("core", "login with Basic auth", async ({ newPage }) => {
    const anon = await H.api("GET", "/api/bots", undefined, { noAuth: true });
    if (anon.status !== 401) throw new Error(`Expected 401 without login, got ${anon.status}`);
    const ok = await H.api("GET", "/api/bots");
    if (ok.status !== 200) throw new Error(`Expected 200 with login, got ${ok.status}`);
    const page = await newPage("desktop");
    await H.openApp(page);
    await H.shot(page, "core-home");
  });

  t("core", "starter Bots Anchor and Do-it-all exist", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor");
    const doit = await H.botByName("Do-it-all");
    if (!anchor) throw new Error("Anchor is missing");
    if (!anchor.primary) throw new Error("Anchor should be the primary Bot");
    if (!doit) throw new Error("Do-it-all is missing");
    const page = await newPage("desktop");
    await H.openApp(page);
    await H.waitFor(async () => (await page.locator("#primary-bot").innerText()).includes("Anchor"), { what: "Anchor in the sidebar" });
    await H.waitFor(async () => (await page.locator("#bot-list").innerText()).includes("Do-it-all"), { what: "Do-it-all in the list" });
  });

  t("core", "chat echo through the fake harness", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await page.fill("#input", "hello");
    await page.press("#input", "Enter");
    await page.waitForFunction(() => [...document.querySelectorAll("#messages .msg-row.user .bubble")].some((b) => b.textContent.trim() === "hello"), null, { timeout: 8000 });
    await page.waitForFunction(() => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((b) => b.textContent.includes("Echo: hello")), null, { timeout: 20000 });
    await H.shot(page, "core-chat-echo");
  });

  t("core", "Settings opens from the gear", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    await page.click("#settings-btn");
    await page.waitForSelector("#view:not([hidden])", { timeout: 5000 });
    const title = await page.locator("#view-title").innerText();
    if (!/settings/i.test(title)) throw new Error(`Expected the Settings page, got "${title}"`);
    const body = (await page.locator("#view-body").innerText()).trim();
    if (!body) throw new Error("Settings body is blank");
    await H.shot(page, "core-settings");
  });

  t("core", "routine replying NOTHING stays silent", { slow: true }, async () => {
    const bot = await H.botByName("Do-it-all");
    const shownBot = async () => (await H.messages(bot.id)).filter((m) => m.role === "bot" && !m.question && m.text);
    const before = (await shownBot()).length;
    const added = H.botctl(bot.id, "routine", "add", "e2e silent check", "* * * * *", "!nothing");
    if (added.code !== 0) throw new Error(`routine add failed: ${added.out}`);
    const routines = async () => (await H.api("GET", `/api/bots/${bot.id}/routines`)).body || [];
    const mine = (await routines()).find((r) => r.name === "e2e silent check");
    if (!mine) throw new Error("The routine was not created");
    try {
      await H.waitFor(async () => (await routines()).find((r) => r.id === mine.id)?.last_run_at, { timeout: 75000, interval: 2000, what: "the routine to run" });
      // Give the Bot a moment to finish its reply, then check nothing new was shown.
      await H.sleep(4000);
      const shown = (await shownBot()).slice(before);
      if (shown.length) throw new Error(`The Bot posted ${shown.length} message(s) for a NOTHING routine: "${shown[0].text.slice(0, 60)}"`);
    } finally {
      H.botctl(bot.id, "routine", "rm", mine.id);
    }
  });

  t("core", "timeline API", async () => {
    const probe = await H.api("GET", "/api/activity?limit=1");
    if (probe.status === 404) H.skip("activity module not merged yet");
    const bot = await H.botByName("Do-it-all");
    await H.sendViaApi(bot.id, "timeline check");
    await H.waitFor(async () => {
      const r = await H.api("GET", `/api/activity?bot=${bot.id}&kind=task_done&limit=5`);
      return r.status === 200 && (r.body.items || []).length > 0;
    }, { timeout: 20000, what: "a task_done row in /api/activity" });
    const r = await H.api("GET", `/api/activity?bot=${bot.id}&limit=50`);
    if ((r.body.items || []).some((i) => i.botId && i.botId !== bot.id)) throw new Error("The Bot filter let another Bot's rows through");
  });
};
