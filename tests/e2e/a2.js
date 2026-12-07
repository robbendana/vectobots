// A2 (spec 0.16 and 0.22): the project chat with the lead Bot, the job page's checklist, cost, Stop and Resume, Today's
// "Ready to review", Costs (plan limits, the last 30 days, By job), the AI picker, and "Build my team" (the door, the team
// card, Deny, and Approve with the owner's edits). Runs last: the team check makes Bots and a project.
module.exports = (t, H) => {
  const F = require("./jobs-fixture")(H);
  const fs = require("fs");
  const os = require("os");
  const path = require("path");
  const sideways = (page) => page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);

  t("a2", "the owner writes in a project and the lead's answer shows in the chat", async ({ newPage }) => {
    const p = await F.newProject("A2 chat");
    try {
      const page = await newPage("desktop");
      await H.openApp(page, `view=room&id=${p.id}`);
      await page.waitForSelector(".rm-chat .rm-compose textarea", { timeout: 15000 });
      await H.projectPart(page, "chat"); // the conversation with the lead is one line under More
      const box = page.locator(".rm-chat .rm-compose textarea");
      if (!/^Write to /.test(await box.getAttribute("placeholder"))) throw new Error("The box should say Write to <lead>");
      await box.fill("Is the venue booked?");
      await page.locator(".rm-chat .rm-compose .send").click();
      await H.waitFor(async () => (await page.locator(".rm-crow.you", { hasText: "Is the venue booked?" }).count()) === 1, { what: "the owner's bubble in the chat" });
      const mine = (await H.api("GET", `/api/rooms/${p.id}/chat?limit=50`)).body.items.filter((x) => x.kind === "you").pop();
      await F.asBot(p.anchor, p.name, `note --to owner --type answer --re ${mine.noteId} --text ${F.q("Yes, the hall is booked for Friday.")}`);
      await H.waitFor(async () => (await page.locator(".rm-crow.lead", { hasText: "the hall is booked for Friday" }).count()) === 1, { timeout: 15000, what: "the lead's answer in the chat" });
      // The phone: the chat full screen, the Jobs strip opens the sheet, no sideways scroll.
      const phone = await newPage("phone");
      await H.openApp(phone, `view=room&id=${p.id}`);
      await phone.waitForSelector(".rm-home", { timeout: 15000 });
      if (await sideways(phone)) throw new Error("The project page scrolls sideways on a phone");
      await phone.locator('[data-rm="sub"][data-sub="notes"]').click();
      await phone.waitForSelector(".rm-subbar", { timeout: 5000 });
      await H.shot(phone, "a2-project-sheet");
      await phone.locator('.rm-subbar [data-rm="home"]').click();
      await H.waitFor(async () => (await phone.locator(".rm-subbar").count()) === 0, { what: "the list to close" });
      // The Projects column still shows on the phone's Bots tab.
      await phone.evaluate((id) => MB.openBot(id), p.anchor.id);
      await phone.waitForSelector("#input", { state: "visible" });
      await phone.locator("[data-mobile-back]").first().click();
      await phone.locator('#rm-side [data-rm="new"]').waitFor({ state: "visible", timeout: 5000 });
    } finally { await p.close(); await F.clearCards(); }
  });

  t("a2", "the job page shows the checklist, the cost, Stop and Resume, and a finished job shows in the chat", async ({ newPage }) => {
    const p = await F.newProject("A2 job");
    try {
      await F.asBot(p.anchor, p.name, `piece add ${F.q("Print the flyers")} --owner Do-it-all`);
      await F.asBot(p.doit, p.name, "piece set 1 --state working", `check --job 1 add ${F.q("Pick the paper")}`, `check --job 1 add ${F.q("Send to print")}`, "check --job 1 done 1");
      await F.asBot(p.anchor, p.name, `note --to Do-it-all --type ask --piece 1 --text ${F.q("How is it going?")}`); // a run tied to the job: a cost
      const job = await H.waitFor(async () => (await p.jobs()).find((j) => j.n === 1 && j.runs > 0), { timeout: 30000, what: "a run on the job" });
      const page = await newPage("desktop");
      await H.openApp(page, `job/${job.id}`);
      await page.waitForSelector(".jb-checks", { timeout: 15000 });
      if ((await page.locator(".jb-check.done").count()) !== 1 || (await page.locator(".jb-check").count()) !== 2) throw new Error("The checklist should show 2 items, 1 ticked");
      if (!/1 of 2 done/.test(await page.locator(".jb-sec .rm-pager", { hasText: "done" }).innerText())) throw new Error("The checklist should say 1 of 2 done");
      if (!/1 run/.test(await page.locator(".jb-work").innerText())) throw new Error("The work line should count the run");
      // Stop, then Resume.
      await page.locator('[data-jb="stop"]').click();
      await page.waitForSelector('[data-jb="resume"]', { timeout: 10000 });
      if ((await p.jobs()).find((j) => j.n === 1).status !== "stopped") throw new Error("Stop should store stopped");
      await page.locator('[data-jb="resume"]').click();
      await page.waitForSelector('[data-jb="stop"]', { timeout: 10000 });
      if ((await p.jobs()).find((j) => j.n === 1).status !== "working") throw new Error("Resume should store working");
      await H.waitFor(async () => (await page.locator(".jb-ev").count()) > 0, { what: "What happened on the job page" });
      // Done: the event shows in the project chat.
      await F.asBot(p.doit, p.name, "piece set 1 --state done");
      await H.openApp(page, `view=room&id=${p.id}`);
      await H.projectPart(page, "chat");
      await H.waitFor(async () => (await page.locator(".rm-crow.event", { hasText: /finished #1/ }).count()) > 0, { timeout: 15000, what: "the finished line in the chat" });
      const phone = await newPage("phone");
      await H.openApp(phone, `job/${job.id}`);
      await phone.waitForSelector(".jb-checks", { timeout: 15000 });
      if (await sideways(phone)) throw new Error("The job page scrolls sideways on a phone");
    } finally { await p.close(); await F.clearCards(); }
  });

  t("a2", "Costs shows the closed daily spend row, and By job inside a project", async ({ newPage }) => {
    const p = await F.newProject("A2 costs");
    try {
      await F.asBot(p.anchor, p.name, `piece add ${F.q("Write the invite")} --owner Do-it-all`);
      await F.asBot(p.anchor, p.name, `note --to Do-it-all --type ask --piece 1 --text ${F.q("Start please.")}`);
      await H.waitFor(async () => (await p.jobs()).some((j) => j.costUsd > 0 || j.runs > 0), { timeout: 30000, what: "a run on the job" });
      for (const size of ["desktop", "phone"]) {
        const page = await newPage(size);
        await H.openApp(page, "view=activity");
        await page.waitForSelector(".wd-figs .wd-fig", { timeout: 15000 });
        // Stage 2: the 30-day sparkline is gone; "Check daily spend per Bot" is a closed row that opens the 14-day chart, which has a text alternative.
        const daily = page.locator("details.more.daily");
        if (!(await daily.count()) || (await daily.evaluate((d) => d.open))) throw new Error("Costs should show the daily spend row, closed");
        if (!/Check daily spend per Bot/.test(await daily.locator("summary").innerText())) throw new Error("The row should read Check daily spend per Bot");
        await daily.locator("summary").click();
        await page.waitForSelector(".daily svg[role=img], .daily [role=img]", { timeout: 15000 });
        if (!/14 days|Spend per day/i.test((await page.locator(".daily [role=img]").first().getAttribute("aria-label")) || "")) throw new Error("The chart should carry its summary in words");
        if (await sideways(page)) throw new Error(`Costs scrolls sideways (${size})`);
        await H.costsAll(page);
        await page.selectOption("select[data-roomsel]", p.id);
        const costed = (await p.jobs()).some((j) => j.costUsd > 0);
        if (costed) await page.waitForSelector(`.wd-byjob [data-job]`, { timeout: 10000 });
        await H.shot(page, "a2-costs");
      }
    } finally { await p.close(); await F.clearCards(); }
  });

  t("a2", "Bot details offer the AI providers and say how a Bot is billed", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const b = await H.openChat(page, "Do-it-all");
    const providers = await page.evaluate(() => MB.providers().map((p) => p.id));
    if (!providers.length) H.skip("this server lists no AI providers");
    await page.evaluate(() => document.getElementById("details-btn").click());
    // Design strategy decision 10 (approved Nov 17): the AI is chosen on cards, "plan" or "key" with what it means for money.
    // The select stays in the page, hidden, in step with the cards (other code and checks drive it).
    await H.openFold(page, "runs");
    await page.waitForSelector("#d-provider", { state: "attached", timeout: 10000 });
    const opts = await page.locator("#d-provider option").allInnerTexts();
    if (!opts.length) throw new Error("The AI menu should list the ready providers");
    const sub = await page.locator("#d-ai").innerText();
    if (!/No extra cost|Pay per use|Uses its own settings/.test(sub)) throw new Error(`Runs on should say how it is billed, got: ${sub}`);
    if (!(await H.botByName("Do-it-all")).provider) throw new Error(`${b.name} should carry its provider`);
  });

  t("a2", "Build my team: Deny makes nothing, Approve makes the edited team and opens its project", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor");
    const page = await newPage("desktop");
    await H.openApp(page);
    // A team card, proposed the way the main Bot does it.
    const stamp = Date.now() % 100000;
    const team = (names) => ({
      for: "The workshop", project: { name: `Workshop ${stamp}`, goal: "Run the workshop", lead: names[1] },
      bots: names.map((n, i) => ({ name: n, role: `Role ${i + 1} <b>x</b>`, lane: "One lane", soul: "Plain.", why_new: "No existing Bot fits." })),
    });
    const propose = async (names) => {
      const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "team-")), "team.json");
      fs.writeFileSync(file, JSON.stringify(team(names)));
      const before = (await H.messages(anchor.id)).map((m) => m.id);
      await H.sendViaApi(anchor.id, `!sh "$BOTCTL" bot team --file ${file}`);
      return H.waitFor(async () => (await H.messages(anchor.id)).find((m) => !before.includes(m.id) && m.question?.kind === "team"), { timeout: 30000, what: "the team card" });
    };

    // Deny makes nothing.
    const n1 = [`Ana${stamp}`, `Ben${stamp}`];
    let card = await propose(n1);
    await page.evaluate((id) => MB.openBot(id), anchor.id);
    await page.waitForSelector(`.tm-card[data-tm-mid="${card.id}"]`, { timeout: 15000 });
    if ((await page.locator(`.tm-card[data-tm-mid="${card.id}"] .tm-role`, { hasText: "<b>x</b>" }).count()) !== 2) throw new Error("A role holding markup should show as text");
    await page.locator(`.tm-card[data-tm-mid="${card.id}"] [data-tm="deny"]`).click();
    await H.waitFor(async () => (await H.messages(anchor.id)).find((m) => m.id === card.id)?.question?.picked === 1, { what: "the card to be denied" });
    await H.sleep(800);
    for (const n of n1) if (await H.botByName(n)) throw new Error("Deny should make no Bot");

    // Approve with edits: rename one, leave one out, the lead falls back to the main Bot.
    const n2 = [`Cid${stamp}`, `Dee${stamp}`, `Eve${stamp}`];
    card = await propose(n2);
    await page.evaluate((id) => MB.openBot(id), anchor.id);
    const sel = `.tm-card[data-tm-mid="${card.id}"]`;
    await page.waitForSelector(sel, { timeout: 15000 });
    if ((await page.locator(`${sel} .tm-what`).innerText()).trim() !== "Creates 3 Bots and the sprint") throw new Error("The card should say what Approve creates");
    await page.locator(`${sel} .tm-name[data-key="b1"]`).fill(`Cyd${stamp}`);
    await page.locator(`${sel} [data-tm="remove"][data-key="b2"]`).click();
    if ((await page.locator(`${sel} .tm-what`).innerText()).trim() !== "Creates 2 Bots and the sprint") throw new Error("Leaving a Bot out should change the count");
    const faces = card.question.team.bots.map((b) => ({ color: b.color, shape: b.shape }));
    await page.locator(`${sel} [data-tm="approve"]`).click();
    const made = await H.waitFor(async () => H.botByName(`Cyd${stamp}`), { timeout: 20000, what: "the renamed Bot to be made" });
    if (await H.botByName(`Dee${stamp}`)) throw new Error("The Bot left out should not be made");
    const eve = await H.waitFor(async () => H.botByName(`Eve${stamp}`), { what: "the third Bot" });
    if (made.color !== faces[0].color || made.shape !== faces[0].shape || eve.color !== faces[2].color) throw new Error("A made Bot should look exactly as its row did on the card");
    await H.waitFor(async () => (await page.evaluate(() => MB.state.view)) === "room", { timeout: 15000, what: "the new project to open" });
    const rooms = (await H.api("GET", "/api/rooms")).body;
    const room = (rooms.rooms || rooms).find((r) => r.name === `Workshop ${stamp}`);
    if (!room || room.lead !== anchor.id) throw new Error("The project should be made, led by the main Bot once its lead was left out");
    await H.api("PATCH", `/api/rooms/${room.id}`, { status: "done" });
    for (const b of [made, eve]) await H.api("PATCH", `/api/bots/${b.id}`, { hidden: true });
  });

  t("a2", "the team card keeps Approve in reach on a phone", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor");
    const stamp = Date.now() % 100000;
    const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "team-")), "team.json");
    fs.writeFileSync(file, JSON.stringify({ for: "A phone check", project: { name: `Phone ${stamp}`, goal: "Fit the card" }, bots: ["F", "G", "H", "I"].map((x) => ({ name: `${x}${stamp}`, role: "A role", lane: "A lane", soul: "Plain.", why_new: "No existing Bot fits." })) }));
    const before = (await H.messages(anchor.id)).map((m) => m.id);
    await H.sendViaApi(anchor.id, `!sh "$BOTCTL" bot team --file ${file}`);
    const card = await H.waitFor(async () => (await H.messages(anchor.id)).find((m) => !before.includes(m.id) && m.question?.kind === "team"), { timeout: 30000, what: "the team card" });
    try {
      const phone = await newPage("phone");
      await H.openApp(phone, "view=waiting");
      await phone.waitForSelector(".wt-card .tm-card", { timeout: 15000 });
      if (await sideways(phone)) throw new Error("Today scrolls sideways with a team card");
      const go = phone.locator(".wt-card .tm-card [data-tm=approve]");
      const box = await go.boundingBox();
      if (!box || box.y + box.height > 844) throw new Error("Approve should be in view on a phone");
      await H.shot(phone, "a2-team-today");
    } finally {
      await H.api("POST", `/api/lanes/team/${card.id}`, { approve: false });
    }
  });

  t("a2", "a monthly cap per Bot: set it in About this Bot, the Bot waits calmly at the cap, one card raises it by an exact amount", async ({ newPage }) => {
    const stamp = Date.now() % 100000;
    const made = await H.api("POST", "/api/bots", { name: `Capper${stamp}`, harness: "claude" });
    if (!made.ok) throw new Error(`could not make a Bot: ${JSON.stringify(made.body)}`);
    const b = made.body;
    const main = (await H.api("GET", "/api/bots")).body.find((x) => x.primary);
    try {
      const page = await newPage("desktop");
      await H.openApp(page);
      await H.openChat(page, b.name);
      await page.evaluate(() => document.getElementById("details-btn").click());
      await H.openFold(page, "more");
      await page.waitForSelector("#d-cap", { timeout: 10000 });
      if (!/no cap/.test(await page.locator(".d-cap").innerText())) throw new Error("A new Bot has no cap");
      await page.fill("#d-cap", "25");
      await page.locator("#d-cap").press("Tab");
      await H.waitFor(async () => /of \$25\.00 this month/.test(await page.locator(".d-cap").innerText()), { what: "the cap line" });
      if ((await H.api("GET", "/api/caps")).body.bots[b.id].capUsd !== 25) throw new Error("The cap should be saved");
      // A Bot cannot set its own cap.
      const self = await H.api("PUT", `/api/bots/${b.id}/cap`, { capUsd: 0 });
      if (self.ok) throw new Error("A cap of $0 should be refused");
      // At the cap: the fake run costs $0.0012, so a one-cent cap is reached after nine runs.
      await H.api("PUT", `/api/bots/${b.id}/cap`, { capUsd: 0.01 });
      for (let i = 0; i < 9; i++) {
        await H.sendViaApi(b.id, `run ${i}`);
        await H.waitFor(async () => (await H.messages(b.id)).filter((m) => m.role === "bot" && !m.error).length >= i + 1, { timeout: 20000, what: `run ${i}` });
      }
      const before = (await H.messages(main.id)).map((m) => m.id);
      await H.sendViaApi(b.id, "one more");
      const card = await H.waitFor(async () => (await H.messages(main.id)).find((m) => !before.includes(m.id) && m.question?.capBot === b.id), { timeout: 20000, what: "the cap card" });
      if (!/Bot cap/.test(card.question.detail)) throw new Error(`The card should name the Bot cap: ${card.question.detail}`);
      if (card.question.options[0] !== "Raise the cap to $2.00") throw new Error(`The card should offer an exact amount: ${card.question.options[0]}`);
      const stop = (await H.messages(b.id)).find((m) => m.role === "bot" && m.error);
      if (!stop || !stop.stopped) throw new Error("The Bot's chat should say it paused, calmly (a stop, not a failure)");
      await H.sendViaApi(b.id, "and another");
      await H.sleep(800);
      if ((await H.messages(main.id)).filter((m) => !before.includes(m.id) && m.question?.capBot === b.id).length !== 1) throw new Error("One card per Bot");
      await page.evaluate(() => document.getElementById("details-btn").click());
      await H.openChat(page, main.name);
      await page.locator(".option", { hasText: "Raise the cap to $2.00" }).click();
      await H.waitFor(async () => (await H.messages(b.id)).filter((m) => m.role === "bot" && !m.error).length >= 11, { timeout: 30000, what: "what waited to run after the raise" });
      if ((await H.api("GET", "/api/caps")).body.bots[b.id].capUsd !== 2) throw new Error("The raise should save the exact amount");
      await H.openChat(page, b.name);
      await page.evaluate(() => document.getElementById("details-btn").click());
      await H.openFold(page, "more");
      await page.waitForSelector(".d-cap");
      await H.shot(page, "a2-bot-cap");
      // Costs shows the cap beside the Bot's spend.
      const costs = await newPage("desktop");
      await H.openApp(costs, "view=activity");
      await H.waitFor(async () => (await costs.locator(".wd-srow", { hasText: b.name }).locator(".wd-btag").count()) === 1, { timeout: 15000, what: "the cap beside the Bot on Costs" });
      if (!/cap \$2\.00/.test(await costs.locator(".wd-srow", { hasText: b.name }).locator(".wd-btag").innerText())) throw new Error("Costs should show the Bot's cap");
      await page.locator("#d-cap-off").click();
      await H.waitFor(async () => (await H.api("GET", "/api/caps")).body.bots[b.id].capUsd == null, { what: "No cap to remove the cap" });
    } finally {
      await H.api("DELETE", `/api/bots/${b.id}`);
    }
  });

  t("a2", "Costs as in the mockup: tiles show money paid on keys, plan use as On a plan on the Bot rows, hollow bars for plan Bots", async ({ newPage }) => {
    const d = await H.botByName("Do-it-all");
    await H.sendViaApi(d.id, "a run on the plan");
    await H.waitFor(async () => {
      const t = (await H.api("GET", `/api/tasks?limit=1&offset=0`)).body.totals || {};
      return (t.todayPlanUsd || 0) > 0;
    }, { timeout: 20000, what: "plan use today" });
    const t = (await H.api("GET", `/api/tasks?limit=1&offset=0`)).body.totals;
    const row = (t.todayByBot || []).find((x) => x.botId === d.id);
    if (!(row && row.planUsd > 0)) throw new Error(`Do-it-all's plan use should be in todayByBot: ${JSON.stringify(t.todayByBot)}`);
    const u = (await H.api("GET", `/api/usage?offset=0`)).body;
    if (Math.abs((u.spentUsd || 0) - (t.monthApiUsd || 0)) > 1e-9) throw new Error(`The monthly limit counts money on keys only: spent ${u.spentUsd}, keys ${t.monthApiUsd}`);
    for (const size of ["desktop", "phone"]) {
      const page = await newPage(size);
      await H.openApp(page, "view=activity");
      await page.waitForSelector(".wd-figs .wd-fig", { timeout: 15000 });
      // Stage 2 (tuck): the "+ ≈$ on plans" line under the tiles is detail. The tiles say the money; plan use is on the per-Bot rows (hollow bars) and in the daily chart.
      const today = (await page.locator(".wd-fig").first().innerText()).replace(/\s+/g, " ");
      if (/on plans/.test(today)) throw new Error(`The Today tile should not carry the "on plans" line any more: ${today}`);
      if (await page.locator(".wd-cap, .wd-paid").count()) throw new Error("The old caption and paid strip should be gone");
      const bar = page.locator(".wd-srow:not(.wd-prow)", { hasText: "Do-it-all" }).locator(".wd-bar i.plan");
      // The per-Bot rows draw after the tiles (a second request); in a long run with many Bots that can take a moment, so wait as a person would.
      await H.waitFor(async () => (await bar.count()) > 0, { timeout: 15000, what: "Do-it-all's bar to be hollow (on a plan)" });
      { const amt = await page.locator(".wd-srow:not(.wd-prow)", { hasText: "Do-it-all" }).locator(".wd-samt").innerText(); /* Review item 10: a sub-cent figure reads "under $0.01", never "≈<$0.01" */ if (!/On a plan|≈|under \$0\.01/.test(amt) || /≈\s*</.test(amt)) throw new Error(`Do-it-all's figure should say On a plan: ${amt}`); }
      if (size === "phone") {
        // Fable's review (PR 27, item 10): the three totals are ONE compact row on the phone, no tall tiles. Same three figures, side by side, short.
        // A live update can redraw this page at any moment, and a tile measured in that instant has no size. Measure once the tiles are drawn.
        const measure = () => page.locator(".wd-figs > .wd-fig").evaluateAll((els) => els.slice(0, 3).map((e) => { const r = e.getBoundingClientRect(); return { left: Math.round(r.left), top: Math.round(r.top), h: Math.round(r.height) }; }));
        await H.waitFor(async () => { const b = await measure(); return b.length === 3 && b.every((x) => x.h > 0); }, { timeout: 10000, what: "the three totals to be drawn" }).catch(() => {});
        const boxes = await measure();
        if (boxes.length !== 3) throw new Error(`The phone should show three totals: ${JSON.stringify(boxes)}`);
        if (new Set(boxes.map((b) => b.left)).size !== 3 || new Set(boxes.map((b) => b.top)).size !== 1) throw new Error(`On the phone the three totals are one row, side by side: ${JSON.stringify(boxes)}`);
        if (Math.max(...boxes.map((b) => b.h)) > 190) throw new Error(`On the phone the totals row is compact (no tall tiles): ${JSON.stringify(boxes)}`);
      }
      if (await sideways(page)) throw new Error(`Costs scrolls sideways (${size})`);
      await H.shot(page, "a2-costs-mockup");
    }
  });

  // Sprint Bots: a Sprint's new Bots are marked, the team card says why each is new, and when the Sprint is closed one
  // question per Bot (Keep or Let go, Let go first) is sent in one request. A let-go Bot can be brought back.
  t("a2", "Sprint Bots: why each is new, Keep or Let go (Let go first), Done sends all, Bring back, fits phone and laptop at the largest text", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor");
    const stamp = Date.now() % 100000;
    const names = [`Nova${stamp}`, `Atlas${stamp}`, `Quill-the-extremely-patient-long-named-helper-${stamp}`];
    const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "team-")), "team.json");
    // Without why_new the Sprint's team is refused, in a plain sentence, and no card is posted.
    const body = { for: "Sprint Bots", project: { name: `Bots ${stamp}`, goal: "Check Keep or Let go", lead: "Anchor" }, bots: names.map((n, i) => ({ name: n, role: `Sprint role ${stamp} ${i}`, lane: `Sprint lane ${stamp} ${i}`, soul: "Plain." })) };
    fs.writeFileSync(file, JSON.stringify(body));
    const before0 = (await H.messages(anchor.id)).map((m) => m.id);
    await H.sendViaApi(anchor.id, `!sh "$BOTCTL" bot team --file ${file}`);
    await H.waitFor(async () => (await H.messages(anchor.id)).find((m) => !before0.includes(m.id) && m.role === "bot" && /why_new/.test(m.text)), { timeout: 30000, what: "the refusal that asks for why_new" });
    if ((await H.messages(anchor.id)).some((m) => !before0.includes(m.id) && m.question?.kind === "team")) throw new Error("A Sprint team with no why_new should not reach the owner");
    // With it, the card carries the line.
    body.bots.forEach((b) => { b.why_new = "No existing Bot does this job."; });
    fs.writeFileSync(file, JSON.stringify(body));
    const before = (await H.messages(anchor.id)).map((m) => m.id);
    await H.sendViaApi(anchor.id, `!sh "$BOTCTL" bot team --file ${file}`);
    const card = await H.waitFor(async () => (await H.messages(anchor.id)).find((m) => !before.includes(m.id) && m.question?.kind === "team"), { timeout: 30000, what: "the team card" });
    if (card.question.team.bots[0].whyNew !== "No existing Bot does this job.") throw new Error("The card should carry the why_new line");
    const ap = await H.api("POST", `/api/lanes/team/${card.id}`, { approve: true });
    if (!ap.ok) throw new Error(`Approve failed: ${JSON.stringify(ap.body)}`);
    const rooms = async () => { const r = (await H.api("GET", "/api/rooms")).body; return r.rooms || r; };
    const room = await H.waitFor(async () => (await rooms()).find((r) => r.name === `Bots ${stamp}`), { timeout: 20000, what: "the Sprint to open" });
    const bots = await H.waitFor(async () => { const l = (await H.api("GET", "/api/bots")).body; const f = names.map((n) => l.find((b) => b.name === n)); return f.every(Boolean) ? f : null; }, { what: "the Sprint Bots" });
    if (!bots.every((b) => b.sprintId === room.id)) throw new Error("Bots made for a Sprint should carry its id");
    if ((await H.api("GET", "/api/bots")).body.find((b) => b.primary).sprintId) throw new Error("The main Bot is not a Sprint Bot");
    try {
      // Not finished yet: no question.
      const open = await newPage("desktop");
      await H.openApp(open, `view=room&id=${room.id}`);
      await open.waitForSelector(".rm-chat", { timeout: 15000 });
      if (await open.locator(".sb-block").count()) throw new Error("The Sprint Bots question should wait for the Sprint to finish");
      await H.api("PATCH", `/api/rooms/${room.id}`, { status: "done" });
      for (const [size, text] of [["desktop", "mockup"], ["phone", "mockup"], ["desktop", "larger"], ["phone", "larger"]]) {
        const page = await newPage(size);
        await H.openApp(page, `view=room&id=${room.id}`);
        await page.evaluate((v) => MB.setTextSize(v), text);
        await page.waitForSelector(".sb-block .sb-row", { timeout: 15000 });
        const rows = await page.locator(".sb-block .sb-row").count();
        if (rows !== 3) throw new Error(`Expected a row for each of 3 Sprint Bots, got ${rows}`);
        // Let go is chosen to begin with.
        const on = await page.locator(".sb-opt.on").allInnerTexts();
        if (on.length !== 3 || on.some((x) => x.trim() !== "Let go")) throw new Error(`Let go should be chosen first: ${on}`);
        const fit = await page.evaluate(() => {
          const block = document.querySelector(".sb-block").getBoundingClientRect();
          const bad = [], FLOOR = (()=>{const d=document.createElement('div');d.style.cssText='position:absolute;visibility:hidden;height:var(--c-h-s)';document.body.append(d);const h=d.getBoundingClientRect().height;d.remove();return h-0.5;})();
          for (const el of document.querySelectorAll(".sb-block .sb-opt, .sb-block .sb-done, .sb-block .sb-name, .sb-block .sb-face")) {
            const r = el.getBoundingClientRect();
            if (r.left < block.left - 0.5 || r.right > block.right + 0.5) bad.push(`${el.className} sticks out`);
            if (el.scrollWidth > el.clientWidth + 1 && !el.classList.contains("sb-face")) bad.push(`${el.className} is cut off`);
            if (el.matches(".sb-opt, .sb-done") && r.height < FLOOR) bad.push(`${el.className} is ${Math.round(r.height)}px tall, under the control height`);
          }
          const names = [...document.querySelectorAll(".sb-name")].map((e) => e.getBoundingClientRect());
          const opts = [...document.querySelectorAll(".sb-seg")].map((e) => e.getBoundingClientRect());
          names.forEach((n, i) => { const o = opts[i]; if (o && n.left < o.right && n.right > o.left && n.top < o.bottom && n.bottom > o.top) bad.push("a name overlaps its buttons"); });
          return { bad, sideways: document.documentElement.scrollWidth > innerWidth + 1 };
        });
        if (fit.bad.length) throw new Error(`Sprint Bots (${size}, ${text}): ${fit.bad.join("; ")}`);
        if (fit.sideways) throw new Error(`The Sprint page scrolls sideways (${size}, ${text})`);
        await H.shot(page, `sprint-bots-${text}`);
        if (text === "larger") await page.evaluate(() => MB.setTextSize("mockup"));
      }
      // Keep the first, let go of the other two, with one Done.
      const page = await newPage("desktop");
      await H.openApp(page, `view=room&id=${room.id}`);
      await page.waitForSelector(".sb-block .sb-row", { timeout: 15000 });
      await page.locator(`.sb-row:has-text("${names[0]}") .sb-opt[data-k=keep]`).click();
      if ((await page.locator(`.sb-row:has-text("${names[0]}") .sb-opt.on`).innerText()).trim() !== "Keep") throw new Error("Keep should show as chosen");
      await page.locator(".sb-done").click();
      await H.waitFor(async () => (await page.locator(".sb-sum").count()) === 1, { what: "the summary line" });
      const sum = (await page.locator(".sb-sum").innerText()).trim();
      if (sum !== `Kept ${names[0]}. Let go of ${names[1]} and ${names[2]}, you can bring them back.`) throw new Error(`The summary is wrong: ${sum}`);
      if ((await page.locator(".sb-bring").count()) !== 2) throw new Error("Each Bot let go should have a Bring back button");
      const list = (await H.api("GET", "/api/bots")).body;
      const get = (n) => list.find((b) => b.name === n);
      if (get(names[0]).hidden || !get(names[1]).hidden || !get(names[2]).hidden) throw new Error("Keep leaves the Bot; Let go hides it");
      if (!get(names[1]).letGoAt || get(names[0]).sprintChoice !== "kept") throw new Error("The Bot JSON should carry the answer");
      await H.shot(page, "sprint-bots-answered");
      // Already answered: asking again is refused. Bring one back; the other stays let go.
      const again = await H.api("POST", `/api/rooms/${room.id}/bots`, { keep: [get(names[1]).id] });
      if (again.status !== 409) throw new Error(`A second answer should be refused, got ${again.status}`);
      await page.locator(`.sb-row:has-text("${names[1]}") .sb-bring`).click();
      await H.waitFor(async () => !(await H.botByName(names[1]))?.hidden, { what: "the Bot to come back" });
      if (!(await H.botByName(names[2])).hidden) throw new Error("The other Bot should stay let go");
    } finally {
      for (const b of bots) await H.api("PATCH", `/api/bots/${b.id}`, { hidden: true });
    }
  });
};
