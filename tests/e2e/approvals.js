// Approval cards: shown, approved from the UI, denied from the UI.
module.exports = (t, H) => {
  const lastCard = (page) => page.locator("#messages .bubble.question").last();

  async function askAndWaitForCard(page, botId, command) {
    const before = await page.locator("#messages .bubble.question").count();
    await H.sendViaApi(botId, `!tool Bash ${JSON.stringify({ command })}`);
    await page.waitForFunction((n) => document.querySelectorAll("#messages .bubble.question").length > n, before, { timeout: 20000 });
    return lastCard(page);
  }

  const botSaid = (page, re) => page.waitForFunction(
    (src) => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((b) => new RegExp(src).test(b.textContent)),
    re, { timeout: 20000 });

  t("approvals", "approval card shows the title, rule and expiry", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const bot = await H.openChat(page, "Do-it-all");
    const card = await askAndWaitForCard(page, bot.id, "git push origin feature");
    try {
      const text = await card.textContent(); // textContent: CSS upper-cases the tag
      if (!text.includes("Needs your approval")) throw new Error("Missing 'Needs your approval'");
      if (!(await card.locator(".approval-rule").textContent()).trim()) throw new Error("The rule line is empty");
      if (!/Expires in/.test(await card.locator(".approval-expires").textContent())) throw new Error("Missing 'Expires in'");
      if ((await card.locator(".option").count()) < 2) throw new Error("Expected at least two options");
      await H.shot(page, "approvals-card");
    } finally {
      // Always answer it, so the Bot isn't left waiting and later checks can run.
      await card.locator('.option[data-k="1"]').click();
      await botSaid(page, "Bash: deny");
    }
  });

  t("approvals", "approving from the UI lets the Bot go ahead", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const bot = await H.openChat(page, "Do-it-all");
    const card = await askAndWaitForCard(page, bot.id, "git push origin approve-me");
    await card.locator('.option[data-k="0"]').click();
    await botSaid(page, "Bash: allow");
    await H.shot(page, "approvals-approved");
  });

  t("approvals", "denying from the UI stops the action", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const bot = await H.openChat(page, "Do-it-all");
    const card = await askAndWaitForCard(page, bot.id, "git push origin deny-me");
    await card.locator('.option[data-k="1"]').click();
    await botSaid(page, "Bash: deny");
    await H.shot(page, "approvals-denied");
  });

  t("approvals", "approval card fits a phone screen", async ({ newPage }) => {
    const page = await newPage("phone");
    await H.openApp(page);
    const bot = await H.openChat(page, "Do-it-all");
    const card = await askAndWaitForCard(page, bot.id, "git push origin phone-check");
    await H.sleep(600); // let the card finish sliding in
    const box = await card.boundingBox();
    if (!box || box.x < 0 || box.x + box.width > 391) throw new Error(`The card overflows the phone width (x=${box && box.x}, width=${box && box.width})`);
    for (const o of await card.locator(".option").all()) {
      const b = await o.boundingBox();
      if (b.height < 36) throw new Error(`Option button is only ${b.height}px tall`);
    }
    await H.shot(page, "approvals-card");
    await card.locator('.option[data-k="1"]').click();
    await botSaid(page, "Bash: deny");
  });
};
