// Drafted Bot summary: the lead's draft comes back as one filled-in card (Name, Title, What it owns, Personality, What it should know),
// editable in place, with Create Bot and Not now. Also the quiet "Sprint Bot" tag on the wall and in the chat header.
module.exports = (t, H) => {
  const fs = require("fs");
  const os = require("os");
  const path = require("path");
  const sideways = (page) => page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
  const LABELS = ["Name", "Title", "What it owns", "Personality", "What it should know"];

  // The lead proposes one Bot, the way it does: `botctl bot create`. Returns the card.
  async function propose(anchor, name) {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "draft-"));
    fs.writeFileSync(path.join(dir, "soul.md"), "Warm, brief and plain. <b>Never</b> pushy.");
    fs.writeFileSync(path.join(dir, "mem.md"), "The newsletter goes out on Fridays.");
    const before = (await H.messages(anchor.id)).map((m) => m.id);
    await H.sendViaApi(anchor.id, `!sh "$BOTCTL" bot create ${name} --title Writer --owns "Posts and newsletters" --soul-file ${dir}/soul.md --memory-file ${dir}/mem.md`);
    return H.waitFor(async () => (await H.messages(anchor.id)).find((m) => !before.includes(m.id) && m.question?.kind === "bot"), { timeout: 30000, what: "the drafted Bot card" });
  }

  t("draft-summary", "a drafted Bot shows one filled-in card; edits are kept; Create Bot makes it; Not now makes nothing", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor");
    const page = await newPage("desktop");
    await H.openApp(page);
    const stamp = Date.now() % 100000;
    // Not now first.
    let card = await propose(anchor, `Noa${stamp}`);
    await page.evaluate((id) => MB.openBot(id), anchor.id);
    let sel = `.tm-bot[data-tm-mid="${card.id}"]`;
    await page.waitForSelector(sel, { timeout: 15000 });
    await page.locator(`${sel} [data-tm="deny"]`).click();
    await H.waitFor(async () => (await H.messages(anchor.id)).find((m) => m.id === card.id)?.question?.picked === 1, { what: "the card to be answered with Not now" });
    await H.sleep(600);
    if (await H.botByName(`Noa${stamp}`)) throw new Error("Not now should make no Bot");
    // Create Bot with edits.
    card = await propose(anchor, `Mia${stamp}`);
    sel = `.tm-bot[data-tm-mid="${card.id}"]`;
    await page.waitForSelector(sel, { timeout: 15000 });
    const labels = await page.locator(`${sel} .tm-k`).allInnerTexts();
    if (labels.join("|").toLowerCase() !== LABELS.join("|").toLowerCase()) throw new Error(`The card should show exactly ${LABELS.join(", ")}, got ${labels.join(", ")}`);
    const vals = await page.locator(`${sel} .tm-f`).evaluateAll((els) => els.map((e) => e.value));
    if (vals.some((v) => !v.trim())) throw new Error(`Every field should be filled in, got ${JSON.stringify(vals)}`);
    if (vals[0] !== `Mia${stamp}` || vals[1] !== "Writer" || !/Never/.test(vals[3])) throw new Error(`The fields should hold the draft, got ${JSON.stringify(vals)}`);
    if ((await page.locator(`${sel} .tm-go`).innerText()).trim() !== "Create Bot") throw new Error("The main button should say Create Bot");
    if ((await page.locator(`${sel} [data-tm="deny"]`).innerText()).trim() !== "Not now") throw new Error("The quiet button should say Not now");
    await H.shot(page, "draft-summary-card");
    await page.locator(`${sel} .tm-f[data-key="owns"]`).fill("Newsletters only");
    await page.locator(`${sel} .tm-f[data-key="soul"]`).fill("Calm. <script>x</script>");
    await page.locator(`${sel} .tm-go`).click();
    const made = await H.waitFor(async () => H.botByName(`Mia${stamp}`), { timeout: 20000, what: "the drafted Bot to be made" });
    const soul = (await H.api("GET", `/api/bots/${made.id}/soul`)).body;
    if (!JSON.stringify(soul).includes("Calm. <script>x</script>")) throw new Error(`The edited Personality should be saved as text, got ${JSON.stringify(soul)}`);
    const prof = JSON.stringify((await H.api("GET", `/api/bots/${made.id}/profile`)).body);
    if (!/Newsletters only/.test(prof) || !/Writer/.test(prof)) throw new Error(`The edited lane and title should be saved, got ${prof}`);
    await H.api("PATCH", `/api/bots/${made.id}`, { hidden: true });
  });

  t("draft-summary", "the card fits a phone and a laptop at the largest text size", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor");
    const stamp = Date.now() % 100000;
    const card = await propose(anchor, `Fit${stamp}`);
    try {
      for (const size of ["phone", "desktop"]) {
        const page = await newPage(size);
        await H.openApp(page);
        for (const text of ["default", "larger"]) {
          await page.evaluate((x) => MB.setTextSize(x === "default" ? "mockup" : x), text);
          await page.evaluate((id) => MB.openBot(id), anchor.id);
          const sel = `.tm-bot[data-tm-mid="${card.id}"]`;
          await page.waitForSelector(sel, { timeout: 15000 });
          await page.evaluate((s) => document.querySelector(s).scrollIntoView({ block: "end" }), sel);
          await page.waitForTimeout(500);
          if (await sideways(page)) throw new Error(`The card scrolls sideways (${size}, ${text})`);
          const over = await page.locator(`${sel} .tm-f, ${sel} .tm-btns .mb-btn`).evaluateAll((els) => els.filter((e) => { const r = e.getBoundingClientRect(); return r.left < -1 || r.right > innerWidth + 1; }).length);
          if (over) throw new Error(`${over} parts of the card sit outside the screen (${size}, ${text})`);
          await H.shot(page, `draft-summary-${text}`);
        }
      }
    } finally {
      await H.api("POST", `/api/lanes/bot/${card.id}`, { approve: false });
      await H.api("PUT", "/api/settings", { text_size: "mockup" }).catch(() => {});
    }
  });

  t("draft-summary", "a Sprint Bot that is not kept shows a quiet tag on its cell and in its chat header", async ({ newPage }) => {
    const sprint = async (page) => page.route("**/api/state", async (route) => {
      const res = await route.fetch();
      const body = await res.json();
      for (const b of body.bots) {
        if (b.name === "Do-it-all") { b.sprintId = "sp1"; b.sprintChoice = null; }
        if (b.name === "Anchor") { b.sprintId = "sp1"; b.sprintChoice = "kept"; }
      }
      await route.fulfill({ response: res, json: body });
    });
    for (const size of ["phone", "desktop"]) {
      const page = await newPage(size);
      await sprint(page);
      await H.openApp(page);
      if (size === "phone") await page.evaluate(() => MB.setTextSize("larger"));
      await page.waitForSelector(".cell .sb-tag", { state: "attached", timeout: 10000 }).catch(() => {});
      const cells = await page.evaluate(() => [...document.querySelectorAll(".cell")].map((c) => ({ name: c.querySelector(".name")?.innerText.trim(), tag: !!c.querySelector(".sb-tag"), tagText: c.querySelector(".sb-tag")?.textContent })));
      const doit = cells.find((c) => /Do-it-all/.test(c.name || ""));
      if (!doit || !doit.tag || doit.tagText !== "Sprint Bot") throw new Error(`A pending Sprint Bot's cell should carry the tag (${size})`);
      if (cells.find((c) => /Anchor/.test(c.name || ""))?.tag) throw new Error("A kept Sprint Bot should have no tag");
      if (cells.filter((c) => c.tag).length !== 1) throw new Error("Only the pending Sprint Bot should carry the tag");
      const look = await page.evaluate(() => { const e = document.querySelector(".cell .sb-tag"), cs = getComputedStyle(e), p = getComputedStyle(document.querySelector(".cell .preview")); return { anim: cs.animationName, trans: cs.transitionDuration, color: cs.color, muted: getComputedStyle(document.documentElement).getPropertyValue("--text-3").trim(), h: e.getBoundingClientRect().height, lh: parseFloat(cs.lineHeight), p: p.color }; });
      if (look.anim !== "none") throw new Error("The tag should not move");
      if (look.h > look.lh * 1.5) throw new Error("The tag should stay on one line");
      if (size === "phone") { await page.locator("[data-mobile-back]").first().click().catch(() => {}); await page.waitForTimeout(700); }
      await H.shot(page, `sprint-tag-wall`);
      if (await sideways(page)) throw new Error(`The wall scrolls sideways with the tag (${size})`);
      await page.evaluate(() => MB.openBot(MB.bots().find((b) => b.name === "Do-it-all").id));
      await page.waitForSelector("#bot-pill .sb-tag", { timeout: 10000 });
      if (await sideways(page)) throw new Error(`The chat header scrolls sideways with the tag (${size})`);
      await page.waitForTimeout(900);
      await H.shot(page, `sprint-tag-header`);
      await page.evaluate(() => MB.setTextSize("mockup"));
    }
  });
};
