// Bots that act on their own (spec 2.6): the dial, nudges on Today, the skills list with Remove, and a Bot changing a setting with a card and Undo.
// Pictures (light, 412x915 and 1280x633, Normal and Larger text) go to E2E_PROACTIVE_SHOTS, default the shot folder.
module.exports = (t, H) => {
  const fs = require("fs");
  const os = require("os");
  const path = require("path");
  const OUT = process.env.E2E_PROACTIVE_SHOTS || "";
  const VIEWS = { phone: { width: 412, height: 915 }, laptop: { width: 1280, height: 633 } };
  const size = (p, text) => p.addInitScript((x) => { try { localStorage.setItem("mb-text-size", x); } catch {} }, text);
  const snap = async (p, name) => { if (OUT) { fs.mkdirSync(OUT, { recursive: true }); await p.screenshot({ path: path.join(OUT, `${name}.png`) }); } };
  const skillsDir = path.join(process.env.SKILLS_CLAUDE_DIR || path.join(os.homedir(), ".claude", "skills"));
  const dialRow = async (p) => { await p.evaluate(() => document.getElementById("details-btn").click()); await H.openFold(p, "proactive"); };
  const level = async (id) => (await H.api("GET", "/api/proactivity")).body.bots.find((b) => b.botId === id)?.level;

  t("proactive", "the dial: the server refuses a nudge until the owner turns it, and a Bot cannot turn it", async () => {
    const anchor = await H.botByName("Anchor");
    await H.api("PUT", "/api/settings", { quiet_start: "00:00", quiet_end: "00:00" });
    await H.api("PUT", `/api/bots/${anchor.id}/proactivity`, { level: "suggest" });
    const nudgeCards = async () => (await H.messages(anchor.id)).filter((m) => m.question?.nudge && m.question.title === "Your invoice is due");
    await H.sendViaApi(anchor.id, '!sh "$BOTCTL" nudge "Your invoice is due" --why Friday');
    await H.sleep(4000);
    if ((await nudgeCards()).length) throw new Error("a nudge at Suggest should be refused");
    // A Bot's token cannot turn the dial (it is the owner's).
    const res = await fetch(`${H.BASE}/api/bots/${anchor.id}/proactivity`, { method: "PUT", headers: { Authorization: `Bearer ${H.BOT_TOKEN}`, "Content-Type": "application/json" }, body: JSON.stringify({ level: "act_first" }) });
    if (res.status !== 403) throw new Error(`a Bot turning its own dial should be 403, got ${res.status}`);
    if ((await level(anchor.id)) !== "suggest") throw new Error("the dial moved");
    await H.api("PUT", `/api/bots/${anchor.id}/proactivity`, { level: "check_in" });
    await H.sendViaApi(anchor.id, '!sh "$BOTCTL" nudge "Your invoice is due" --why "It is Friday"');
    const card = await H.waitFor(async () => (await nudgeCards())[0], { what: "the nudge card" });
    if (card.question.options.join("|") !== "Useful|Not now|Less like this") throw new Error(`the answers: ${card.question.options}`);
    const w = (await H.api("GET", "/api/waiting")).body?.open || [];
    if (!w.some((i) => i.title === "Your invoice is due")) throw new Error("the nudge should wait on Today");
    await H.api("PUT", `/api/bots/${anchor.id}/proactivity`, { level: "suggest" });
  });

  for (const [view, vp] of Object.entries(VIEWS)) for (const text of ["normal", "larger"]) {
    t("proactive", `${view}, ${text} text: the dial row sets Check in and the skills list removes a skill`, async ({ newPage }) => {
      const anchor = await H.botByName("Anchor");
      await H.api("PUT", `/api/bots/${anchor.id}/proactivity`, { level: "suggest" });
      const name = `e2e-skill-${view}-${text}`;
      fs.mkdirSync(path.join(skillsDir, name), { recursive: true });
      fs.writeFileSync(path.join(skillsDir, name, "SKILL.md"), "---\nname: x\ndescription: Summarize a PDF into five lines\n---\n");
      try {
        const page = await newPage(view === "phone" ? "phone" : "desktop", { viewport: vp });
        await size(page, text);
        await H.openApp(page);
        await dialRow(page);
        await page.locator('[data-pa-level="check_in"]').waitFor({ state: "visible", timeout: 10000 });
        await page.locator('[data-pa-level="act_first"]').scrollIntoViewIfNeeded();
        await snap(page, `dial-${view}-${text}`);
        await page.locator('[data-pa-level="check_in"]').click();
        await H.waitFor(async () => (await level(anchor.id)) === "check_in", { what: "the dial to move" });
        await H.waitFor(async () => (await page.locator('[data-fold="proactive"] .d-fv').innerText()) === "Check in", { what: "the row to say Check in" });
        if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error("the page scrolls sideways");
        await page.locator('#details [data-dfold="more"]').click();
        const rm = page.locator(`[data-skill-rm="claude/${name}"]`);
        await rm.waitFor({ state: "attached", timeout: 10000 });
        await rm.scrollIntoViewIfNeeded();
        await snap(page, `skills-${view}-${text}`);
        await rm.click();
        await page.getByRole("dialog").getByRole("button", { name: "Remove" }).click();
        await H.waitFor(() => !fs.existsSync(path.join(skillsDir, name)), { what: "the skill folder to be put away" });
        if (!fs.existsSync(path.join(path.dirname(skillsDir), "skills-removed"))) throw new Error("removed skills should be put aside, not erased");
        const errs = (page.errors || []).filter((e) => !/favicon|Failed to load resource/.test(e));
        if (errs.length) throw new Error(`page errors: ${errs.join("; ")}`);
      } finally {
        fs.rmSync(path.join(skillsDir, name), { recursive: true, force: true });
        await H.api("PUT", `/api/bots/${anchor.id}/proactivity`, { level: "suggest" });
      }
    });
  }

  for (const [view, vp] of Object.entries(VIEWS)) {
    t("proactive", `${view}: a Bot asks to change quiet hours, the card shows from and to, Approve changes it and Undo puts it back`, async ({ newPage }) => {
      const anchor = await H.botByName("Anchor");
      await H.api("PUT", "/api/settings", { quiet_start: "22:00" });
      await H.sendViaApi(anchor.id, '!sh "$BOTCTL" settings set quiet_start 21:00 --why "you go to bed early"');
      const page = await newPage(view === "phone" ? "phone" : "desktop", { viewport: vp });
      await H.openApp(page);
      await page.evaluate((id) => MB.openBot?.(id), anchor.id);
      const ask = await H.waitFor(async () => (await H.messages(anchor.id)).findLast((m) => m.question?.kind === "setting" && m.question.picked == null), { timeout: 20000, what: "the approval card" });
      if (ask.question.title !== "Anchor wants quiet hours to start at 9:00 PM instead of 10:00 PM.") throw new Error(`the card should say from and to on its face: ${ask.question.title}`);
      await snap(page, `setting-ask-${view}`);
      await H.api("POST", `/api/bots/${anchor.id}/messages`, { text: "Approve", answer: { messageId: ask.id, option: 0 } });
      await H.waitFor(async () => (await H.api("GET", "/api/settings")).body.quiet_start === "21:00", { what: "the setting to change" });
      const undo = page.locator("[data-setting-undo]").last();
      await undo.waitFor({ state: "visible", timeout: 15000 });
      await snap(page, `setting-undo-${view}`);
      await undo.click();
      await H.waitFor(async () => (await H.api("GET", "/api/settings")).body.quiet_start === "22:00", { what: "Undo to put it back" });
    });
  }
  for (const [view, vp] of Object.entries(VIEWS)) {
    t("proactive", `${view}: a nudge says what the Bot noticed with small buttons, and Less like this offers to turn it down`, async ({ newPage }) => {
      const who = view === "phone" ? "Scout" : "Muse";
      if (!(await H.botByName(who))) await H.api("POST", "/api/bots", { name: who });
      const anchor = await H.botByName(who);
      await H.api("PUT", "/api/settings", { quiet_start: "00:00", quiet_end: "00:00" });
      await H.api("PUT", `/api/bots/${anchor.id}/proactivity`, { level: "act_first" });
      try {
        const has = async (title) => (await H.messages(anchor.id)).some((m) => m.question?.nudge && m.question.title === title);
        const line = `Your ${view} invoice is due Friday`, did = `Tidied the ${view} draft`;
        await H.sendViaApi(anchor.id, `!sh "$BOTCTL" nudge "${line}" --why "It is the last day to pay without a fee"`);
        await H.waitFor(() => has(line), { what: "the nudge card", timeout: 30000 });
        await H.sendViaApi(anchor.id, `!sh "$BOTCTL" nudge --did "${did}"`);
        await H.waitFor(() => has(did), { what: "the did card", timeout: 30000 });
        const page = await newPage(view === "phone" ? "phone" : "desktop", { viewport: vp });
        await H.openApp(page);
        await page.evaluate((id) => MB.openBot?.(id), anchor.id);
        await page.locator(".pa-nudge .pa-btns").first().waitFor({ state: "visible", timeout: 15000 });
        if (await page.locator(".pa-nudge").getByText("Type your own").count()) throw new Error("a nudge must not offer Type your own");
        await snap(page, `nudge-${view}`);
        await page.locator("[data-nudge-pick]", { hasText: "Less like this" }).last().click();
        await page.locator(".pa-suggest").waitFor({ state: "visible", timeout: 10000 });
        await snap(page, `nudge-less-${view}`);
        await page.evaluate(() => MB.openView("waiting"));
        await page.locator(".wt-nudge-btns").first().waitFor({ state: "visible", timeout: 15000 });
        await H.sleep(1200);
        await snap(page, `nudge-today-${view}`);
      } finally {
        await H.api("PUT", `/api/bots/${anchor.id}/proactivity`, { level: "suggest" });
        await H.api("PUT", "/api/settings", { quiet_start: "22:00", quiet_end: "07:30" });
      }
    });
  }
};
