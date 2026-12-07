// New Bot flow (fix plan N1 to N4): one short create sheet, the Bot's first chat asks what it is for and sets itself up from the answer,
// and the Bot settings page is a short list. Phone and laptop, at the normal and the Larger text size.
module.exports = (t, H) => {
  const TEXT = { normal: "mockup", larger: "larger" };
  const sideways = (page) => page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1 || document.querySelector("#nb-form").scrollWidth > document.querySelector("#nb-form").clientWidth + 1);
  const setText = (page, id) => page.evaluate((v) => MB.setTextSize(v), id);
  const clear = async (names) => { for (const b of (await H.api("GET", "/api/bots")).body) if (names.test(b.name)) await H.api("DELETE", `/api/bots/${b.id}`); };

  for (const size of ["laptop", "phone"]) {
    for (const [textName, text] of Object.entries(TEXT)) {
      t("newbot", `the create sheet shows only the look, a name and Create; More options holds the rest (${size}, ${textName} text)`, async ({ newPage }) => {
        const page = await newPage(size);
        await H.openApp(page);
        await setText(page, text);
        await page.evaluate(() => { for (const p of MB.providers()) p.ready = true; });
        await page.evaluate(() => MB.openNewBot());
        await page.locator("#nb-name").waitFor({ state: "visible", timeout: 10000 });
        for (const sel of ["#nb-preview", "#nb-shapes", "#nb-colors", "#nb-name", "#nb-create", "#nb-more > summary"]) if (!(await page.locator(sel).isVisible())) throw new Error(`${sel} should show on the short sheet`);
        for (const sel of ["#nb-ai", "#nb-harness", "#nb-tempers", "#ln-nb-fields"]) if (await page.locator(sel).isVisible()) throw new Error(`${sel} should be tucked under More options`);
        if (await sideways(page)) throw new Error("The create sheet scrolls sideways");
        await page.waitForTimeout(700); // the sheet slides in first
        const box = await page.locator("#nb-create").boundingBox(), vp = page.viewportSize();
        if (box.y + box.height > vp.height + 1) throw new Error("Create is below the screen");
        await H.shot(page, `newbot-sheet-${size}-${textName}`);
        await page.locator("#nb-more > summary").click();
        await page.locator("#nb-tempers").waitFor({ state: "visible", timeout: 5000 });
        if (await sideways(page)) throw new Error("More options makes the sheet scroll sideways");
        await H.shot(page, `newbot-more-${size}-${textName}`);
        await page.keyboard.press("Escape");
        await page.locator("#nb-form").waitFor({ state: "hidden", timeout: 5000 });
      });
    }
  }

  t("newbot", "with no AI ready, More options opens by itself so the choice is seen", async ({ newPage }) => {
    const page = await newPage("laptop");
    await H.openApp(page);
    await page.evaluate(() => { for (const p of MB.providers()) p.ready = false; MB.openNewBot(); });
    await page.locator("#nb-name").waitFor({ state: "visible", timeout: 10000 });
    if (!(await page.locator("#nb-more").evaluate((d) => d.open))) throw new Error("With no AI ready, More options should be open");
  });

  t("newbot", "Create opens the chat: the Bot says hello, asks What do you want me for? with four choices, and a choice sets up its job", async ({ newPage }) => {
    const name = `Setup ${Date.now() % 100000}`;
    try {
      const page = await newPage("laptop");
      await H.openApp(page);
      await page.evaluate(() => MB.openNewBot());
      await H.newBotByHand(page, { more: false });
      await page.fill("#nb-name", name);
      await page.locator("#nb-create").click();
      await page.locator("#nb-form").waitFor({ state: "hidden", timeout: 10000 });
      const card = page.locator(".bubble.question .option");
      await card.first().waitFor({ state: "visible", timeout: 10000 });
      const opts = (await card.allInnerTexts()).map((x) => x.replace(/^[A-F]\s*/, "").trim());
      if (opts.length !== 4) throw new Error(`The first question should have 4 choices, got ${opts.length}: ${opts.join(" | ")}`);
      if (!/What do you want me for\?/.test(await page.locator(".bubble.question h4").first().innerText())) throw new Error("The first question should be What do you want me for?");
      const body = await page.locator("#messages").innerText();
      if (!new RegExp(`Hi, I'm ${name}`).test(body)) throw new Error("The Bot should introduce itself by name");
      if (/\/home|\/opt|\.md\b/.test(body)) throw new Error("The first chat should have no file paths");
      await H.shot(page, "newbot-first-chat-laptop");
      const bot = await H.botByName(name);
      if ((await H.api("GET", `/api/bots/${bot.id}/profile`)).body.title) throw new Error("The job should wait for the answer");
      await card.first().click();
      await H.waitFor(async () => (await H.api("GET", `/api/bots/${bot.id}/profile`)).body.title === "Inbox and calendar", { what: "the job to be saved from the answer" });
      await H.waitFor(async () => (await H.messages(bot.id)).some((m) => m.role === "bot" && !m.question && m.text), { timeout: 30000, what: "the Bot's reply to the answer" });
      // The Bot's own Bot settings page shows the job it set up.
      await page.evaluate(() => document.getElementById("details-btn").click());
      await page.locator("#details .d-job").waitFor({ state: "visible", timeout: 10000 });
      if (!/Inbox and calendar/.test(await page.locator("#details .d-job").innerText())) throw new Error("Bot settings should show the new job");
    } finally { await clear(new RegExp(`^${name}$`)); }
  });

  t("newbot", "words typed in the chat answer the first question too; a Bot made without the window never asks", async ({ newPage }) => {
    const a = `Typed ${Date.now() % 100000}`, b = `Quiet ${Date.now() % 100000}`;
    try {
      const made = (await H.api("POST", "/api/bots", { name: a, intro: true })).body;
      const quiet = (await H.api("POST", "/api/bots", { name: b })).body;
      if ((await H.messages(quiet.id)).length) throw new Error("A Bot made without the window should start with an empty chat");
      const first = await H.messages(made.id);
      if (first.length !== 1 || first[0].question?.title !== "What do you want me for?" || first[0].question.options.length !== 4) throw new Error("A Bot made with intro should start with the one question");
      await H.sendViaApi(made.id, "I need help with my taxes");
      await H.waitFor(async () => (await H.messages(made.id)).some((m) => m.role === "bot" && !m.question && m.text), { timeout: 30000, what: "a reply to the typed answer" });
      if ((await H.api("GET", `/api/bots/${made.id}/profile`)).body.title) throw new Error("A typed answer is no listed job, so the profile should wait for the Bot");
      const card = (await H.messages(made.id)).find((m) => m.question?.setup);
      if (!(card.question.picked >= 4) || card.question.answer !== "I need help with my taxes") throw new Error("A typed answer should close the first card as answered");
    } finally { await clear(new RegExp(`^(${a}|${b})$`)); }
  });

  for (const [size, textName] of [["laptop", "normal"], ["phone", "normal"], ["phone", "larger"]]) {
    t("newbot", `Bot settings is one short list; Delete and Hide sit in the ... menu and Delete asks first (${size}, ${textName} text)`, async ({ newPage }) => {
      const name = `Settings ${Date.now() % 100000}`;
      try {
        const made = (await H.api("POST", "/api/bots", { name })).body;
        const page = await newPage(size, { colorScheme: textName === "larger" ? "dark" : "light" });
        await H.openApp(page);
        await setText(page, TEXT[textName]);
        await page.evaluate((id) => MB.openBot(id), made.id);
        await page.evaluate(() => document.getElementById("details-btn").click());
        await page.locator("#details .d-list").waitFor({ state: "visible", timeout: 10000 });
        const rows = (await page.locator("#details .d-frow .d-fl").allInnerTexts()).map((x) => x.trim());
        const want = ["Runs on", "Library", "Computer", "Apps", "Routines", "On its own", "Notifications", "More"];
        if (rows.join("|") !== want.join("|")) throw new Error(`Bot settings rows should be ${want.join(", ")}, got ${rows.join(", ")}`);
        if (await page.locator("#d-delete, #d-hide").count()) throw new Error("Delete and Hide should be in the ... menu, not on the page");
        await H.shot(page, `bot-settings-${size}-${textName}`);
        await H.openFold(page, "routines");
        await page.locator('#details [data-prefill="Set up a routine to "]').waitFor({ state: "visible", timeout: 5000 });
        await H.openFold(page, "notify");
        await page.locator('#details [data-pol-notify]').waitFor({ state: "visible", timeout: 5000 });
        await H.shot(page, `bot-settings-open-${size}-${textName}`);
        await page.locator("#d-menu").click();
        await H.shot(page, `bot-settings-menu-${size}-${textName}`);
        await page.keyboard.press("Escape");
        await H.botMenuItem(page, /^Delete$/);
        await page.locator(".k-dialog [data-a]", { hasText: /^Cancel$/ }).click();
        if (!(await H.api("GET", "/api/bots")).body.some((x) => x.id === made.id)) throw new Error("Cancel should keep the Bot");
        await H.botMenuItem(page, /^Delete$/);
        await page.locator(".k-dialog [data-a]", { hasText: /^Delete$/ }).click();
        await H.waitFor(async () => !(await H.api("GET", "/api/bots")).body.some((x) => x.id === made.id), { what: "the Bot to be deleted after the confirm" });
        if (await sideways(page).catch(() => false)) throw new Error("Bot settings scrolls sideways");
      } finally { await clear(new RegExp(`^${name}$`)); }
    });
  }
};
