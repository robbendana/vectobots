// Group chats, end to end: the real server with the fake Claude, a real browser. The fake Bots follow a script (scripts/fake-claude, "Group chat runs")
// written to <tmpdir>/fake-claude-group-<port>.json: { says: { <botId>: ["line", "!pass", ...] } }, and run `botctl group say / pass` themselves.
// Covers: the list on the Bots screen; New Group chat by hand (name, 2 Bots, lead); a message to a named Bot (the face strip, every Bot can be asked);
// pin and unpin and the pinned strip; a clipped message with "Read more"; the paused banner with Resume.
const fs = require("fs");
const os = require("os");
const path = require("path");

module.exports = (t, H) => {
  const SCRIPT = path.join(os.tmpdir(), `fake-claude-group-${H.PORT}.json`);
  const wipe = () => { for (const f of fs.readdirSync(os.tmpdir())) if (f.startsWith(path.basename(SCRIPT))) try { fs.unlinkSync(path.join(os.tmpdir(), f)); } catch { /* gone */ } };
  const script = (o) => { wipe(); fs.writeFileSync(SCRIPT, JSON.stringify(o)); };
  const grpWord = async () => (await H.api("GET", "/api/groups")).status === 200;

  async function cast() {
    const need = { Scout: { color: "#b9772f", shape: "bars" }, Muse: { color: "#7a5bd6", shape: "dots" } };
    for (const [name, look] of Object.entries(need)) if (!(await H.botByName(name))) { const r = await H.api("POST", "/api/bots", { name, ...look }); if (!r.ok) await H.api("POST", "/api/bots", { name }); }
    const [anchor, scout, muse] = await Promise.all(["Anchor", "Scout", "Muse"].map((n) => H.botByName(n)));
    if (!anchor || !scout || !muse) throw new Error("Anchor, Scout and Muse are needed and could not be made");
    return { anchor, scout, muse };
  }
  const mk = async (label, lead, others) => {
    const name = `${label} ${Date.now() % 100000}`;
    const r = await H.api("POST", "/api/groups", { name, lead: lead.id, members: [lead.id, ...others.map((b) => b.id)] });
    if (!r.ok) throw new Error(`Creating the Group chat failed: ${r.status} ${JSON.stringify(r.body)}`);
    return { id: r.body.id, name };
  };
  const detail = async (id) => (await H.api("GET", `/api/groups/${id}`)).body;
  // Archive the chat, then wait until no Bot is still running: a run that ends later would put activity into the next check (Today's away line).
  const retire = async (id) => {
    await H.api("PATCH", `/api/groups/${id}`, { status: "archived" });
    await H.waitFor(async () => !((await H.api("GET", "/api/bots")).body || []).some((b) => b.working), { timeout: 30000, what: "the Bots to be quiet" }).catch(() => {});
  };
  // The flow actions live in the "Turn into" menu in the top bar: open it, then press the row.
  const turn = async (p, name) => { await p.locator('[data-gc="menu"]').click(); await p.getByRole("menuitem", { name }).click(); };
  const rowOff = async (p, name) => { await p.locator('[data-gc="menu"]').click(); const off = await p.getByRole("menuitem", { name }).isDisabled(); await p.keyboard.press("Escape"); return off; };
  const open = async (p, id) => { await H.openApp(p, `view=group&id=${id}`); await p.waitForSelector("#gc-text", { state: "visible", timeout: 15000 }); };
  const botLines = async (id, n) => H.waitFor(async () => { const d = await detail(id); const m = d.messages.filter((x) => x.authorId); return m.length >= n ? m : null; }, { timeout: 40000, what: `${n} Bot lines` });

  t("groups", "the list and New Group chat by hand: name, two Bots, a lead", async ({ newPage }) => {
    if (!(await grpWord())) H.skip("groups: module not on this server");
    const { anchor, scout, muse } = await cast();
    const p = await newPage("laptop");
    await H.openApp(p);
    if (!(await p.locator("#gc-side .eyebrow").innerText()).match(/Group chats/i)) throw new Error("The Group chats section is missing");
    await p.locator('[data-gc="new"]').first().click();
    await p.waitForSelector("#gc-name", { state: "visible" });
    const name = `E2E Group ${Date.now() % 100000}`;
    await p.fill("#gc-name", name);
    for (const b of [scout, muse]) await p.locator(`.gc-tile[data-bid="${b.id}"]`).click();
    await p.locator(`#gc-leads [data-lead="${muse.id}"]`).click();
    await p.click("#gc-create");
    await p.waitForSelector("#gc-text", { state: "visible", timeout: 15000 });
    const made = (await H.api("GET", "/api/groups")).body.find((g) => g.name === name);
    if (!made) throw new Error("The new Group chat is not in the list");
    if (made.leadId !== muse.id || made.members.length !== 2) throw new Error(`Wrong chat: ${JSON.stringify(made)}`);
    try {
      // The text box is drawn at once; the header is drawn when the chat's own data has arrived, a moment later on a busy server.
      await H.waitFor(async () => (await p.locator("#gc-head").innerText()).includes(name), { timeout: 10000, what: "the header to show the chat name" });
      await p.goBack().catch(() => {});
      await H.openApp(p);
      const row = p.locator(`.gc-row[data-gid="${made.id}"]`);
      await row.waitFor({ state: "visible", timeout: 10000 });
      if (!(await row.innerText()).includes(name)) throw new Error("The row should show the name");
    } finally { await retire(made.id); }
  });

  t("groups", "a message to a named Bot: the face strip, every Bot can be asked, the lead answers when nobody is named", async ({ newPage }) => {
    if (!(await grpWord())) H.skip("groups: module not on this server");
    const { anchor, scout, muse } = await cast();
    const g = await mk("E2E say", anchor, [scout, muse]);
    try {
      script({ says: { [scout.id]: ["Friday works for me."], [anchor.id]: ["Noted."] } });
      const p = await newPage("laptop");
      await open(p, g.id);
      await p.locator(`[data-gc="ask"][data-bid="${scout.id}"]`).click();
      await p.fill("#gc-text", "Which day is best?");
      await p.keyboard.press("Enter");
      await p.locator("#gc-thread .gc-msg.bot", { hasText: "Friday works for me." }).waitFor({ state: "visible", timeout: 40000 });
      const d = await detail(g.id);
      const mine = d.messages.find((m) => m.text === "Which day is best?");
      if (!mine || mine.authorId) throw new Error("The owner message is missing or has an author");
      if (!/scout/i.test(await p.locator("#gc-thread .gc-msg.bot").first().innerText())) throw new Error("A Bot line should show the Bot name");
      // Nobody tapped: the lead answers.
      await p.fill("#gc-text", "Anything else?");
      await p.keyboard.press("Enter");
      await p.locator("#gc-thread .gc-msg.bot", { hasText: "Noted." }).waitFor({ state: "visible", timeout: 40000 });
      // A 4th face is blocked with a short notice. Make a 4th member first.
      const g2 = await H.api("POST", "/api/bots", { name: `E2E Fourth ${Date.now() % 100000}` });
      const four = g2.body;
      const gx = await H.api("POST", "/api/groups", { name: `E2E four ${Date.now() % 100000}`, lead: anchor.id, members: [anchor.id, scout.id, muse.id, four.id] });
      if (!gx.ok) throw new Error(`Four-Bot chat failed: ${gx.status}`);
      try {
        await open(p, gx.body.id);
        for (const b of [anchor, scout, muse, four]) await p.locator(`[data-gc="ask"][data-bid="${b.id}"]`).click();
        if ((await p.locator(".gc-ask.on").count()) !== 4) throw new Error("Every Bot in the chat can be asked: all 4 faces should be on");
        if ((await p.locator(".gc-hint.warn").count()) !== 0) throw new Error("No notice: there is no limit of 3 any more");
      } finally { await retire(gx.body.id); }
    } finally { wipe(); await retire(g.id); }
  });

  t("groups", "@mentions: the @ list, chips, @all asks everyone, nobody tagged still goes to the lead", async ({ newPage }) => {
    if (!(await grpWord())) H.skip("groups: module not on this server");
    const { anchor, scout, muse } = await cast();
    const g = await mk("E2E at", anchor, [scout, muse]);
    try {
      script({ says: { [anchor.id]: ["Lead here.", "Lead again."], [scout.id]: ["Scout short take."], [muse.id]: ["Muse short take."] } });
      for (const size of ["phone", "laptop"]) {
        const p = await newPage(size);
        await open(p, g.id);
        if ((await p.locator("#gc-text").getAttribute("placeholder")) !== "Type @all or @ a Bot's name") throw new Error("The box should hint at @all");
        await p.locator("#gc-text").click();
        await p.keyboard.type("@");
        await p.locator(".gc-at").waitFor({ state: "visible", timeout: 5000 });
        if ((await p.locator(".gc-at-row").count()) !== 4) throw new Error("The @ list should show all plus the 3 Bots");
        await H.shot(p, `groups-at-list`);
        await p.keyboard.type("sc");
        if ((await p.locator(".gc-at-row").count()) !== 1) throw new Error("Typing narrows the list");
        await p.keyboard.press("Enter");
        if (!/^@Scout $/.test(await p.inputValue("#gc-text"))) throw new Error(`Enter should write the name: ${await p.inputValue("#gc-text")}`);
        if ((await p.locator(".gc-at").count()) !== 0) throw new Error("The list closes after a pick");
        if ((await p.locator(".gc-ask.on").count()) !== 1) throw new Error("The mentioned Bot shows as a chip");
        await p.keyboard.type("and @");
        await p.locator(".gc-at-row", { hasText: "Muse" }).click();
        if ((await p.locator(".gc-ask.on").count()) !== 2) throw new Error("Two chips for two mentions");
        await H.shot(p, `groups-at-chips`);
        await p.fill("#gc-text", "");
        await p.locator('[data-gc="all"]').click();
        if (!/^@all $/.test(await p.inputValue("#gc-text"))) throw new Error("The @all chip writes @all");
        if ((await p.locator(".gc-ask.on:not(.gc-all)").count()) !== 3) throw new Error("@all turns every Bot on");
        await H.shot(p, `groups-at-all`);
        await p.locator('[data-gc="all"]').click();
        if (await p.inputValue("#gc-text") !== "") throw new Error("Pressing the @all chip again takes it out");
      }
      const p = await newPage("laptop");
      await open(p, g.id);
      await p.fill("#gc-text", "@all is Friday ok?");
      await p.keyboard.press("Enter");
      await botLines(g.id, 3);
      const d = await detail(g.id);
      const who = new Set(d.messages.filter((m) => m.authorId).map((m) => m.authorId));
      if (!(who.has(anchor.id) && who.has(scout.id) && who.has(muse.id))) throw new Error("Everyone should answer an @all message");
      await H.shot(p, `groups-at-all-replies`);
      // Nobody tagged: only the lead answers, as before.
      const before = d.messages.filter((m) => m.authorId).length;
      await p.fill("#gc-text", "Anything else?");
      await p.keyboard.press("Enter");
      await p.locator("#gc-thread .gc-msg.bot", { hasText: "Lead again." }).waitFor({ state: "visible", timeout: 40000 });
      const after = (await detail(g.id)).messages.filter((m) => m.authorId);
      if (after.length !== before + 1 || after[after.length - 1].authorId !== anchor.id) throw new Error("Nobody tagged: the lead alone answers");
    } finally { wipe(); await retire(g.id); }
  });

  t("groups", "read aloud: a speaker under each Bot line plays the whole message, a second tap stops it", async ({ newPage }) => {
    if (!(await grpWord())) H.skip("groups: module not on this server");
    const { anchor, scout, muse } = await cast();
    const g = await mk("E2E read aloud", anchor, [scout, muse]);
    try {
      const longSentences = Array.from({ length: 12 }, (_, i) => `This is sentence number ${i} of the long plan we discussed.`).join(" ");
      script({ says: { [anchor.id]: [longSentences] } });
      const p = await newPage("laptop");
      await open(p, g.id);
      await p.fill("#gc-text", "Read this to me");
      await p.keyboard.press("Enter");
      const msg = p.locator("#gc-thread .gc-msg.bot", { has: p.getByRole("button", { name: "Read more" }) });
      await msg.waitFor({ state: "visible", timeout: 40000 });
      const speak = msg.locator('[data-act="speak"]');
      if ((await speak.count()) !== 1) throw new Error("A Bot's message in a group chat should have one Read aloud button");
      if ((await p.locator('#gc-thread .gc-msg.user [data-act="speak"]').count()) !== 0) throw new Error("Your own messages should not have a Read aloud button");
      // The whole message goes to the voice (the one on screen is cut), without the name above it.
      const made = p.waitForRequest((r) => r.url().endsWith("/api/speech") && r.method() === "POST", { timeout: 20000 });
      await speak.click();
      const body = (await made).postDataJSON();
      if (!/sentence number 0/.test(body.text) || /^Anchor\b/.test(body.text)) throw new Error(`The first piece sent to the voice is wrong: ${body.text}`);
      await p.waitForFunction(() => document.querySelector('#gc-thread [data-act="speak"].playing, #gc-thread [data-act="speak"].loading'), null, { timeout: 10000 });
      await msg.locator('[data-act="speak"]').click();
      await p.waitForFunction(() => !document.querySelector('[data-act="speak"].playing, [data-act="speak"].loading'), null, { timeout: 10000 });
    } finally { await retire(g.id); }
  });

  t("groups", "pin and unpin: the pinned strip, then a clipped message with Read more", async ({ newPage }) => {
    if (!(await grpWord())) H.skip("groups: module not on this server");
    const { anchor, scout, muse } = await cast();
    const g = await mk("E2E pin", anchor, [scout, muse]);
    try {
      const longSentences = Array.from({ length: 12 }, (_, i) => `This is sentence number ${i} of the long plan we discussed.`).join(" ");
      script({ says: { [anchor.id]: ["Plan agreed for Friday.", longSentences] } });
      const p = await newPage("laptop");
      await open(p, g.id);
      await p.fill("#gc-text", "First topic");
      await p.keyboard.press("Enter");
      await p.locator("#gc-thread .gc-msg.bot", { hasText: "Plan agreed for Friday." }).waitFor({ state: "visible", timeout: 40000 });
      await p.locator("#gc-thread .gc-msg.bot", { hasText: "Plan agreed for Friday." }).getByRole("button", { name: "Message options" }).click(); await p.getByRole("menuitem", { name: "Pin" }).click();
      await p.locator(".gc-pinbox").waitFor({ state: "visible", timeout: 10000 });
      if (!/Plan agreed for Friday/.test(await p.locator(".gc-pinbox").innerText())) throw new Error("The pinned strip should show the message");
      if ((await detail(g.id)).pins.length !== 1) throw new Error("The server should hold 1 pin");
      await p.locator(".gc-pinbox").getByRole("button", { name: "Unpin" }).click();
      await p.locator(".gc-pinbox").waitFor({ state: "detached", timeout: 10000 });
      await p.locator("#gc-thread .gc-msg.bot", { hasText: "Plan agreed for Friday." }).getByRole("button", { name: "Message options" }).click(); await p.getByRole("menuitem", { name: "Pin" }).click();
      await p.locator(".gc-pinbox").waitFor({ state: "visible", timeout: 10000 });
      // The clipped message.
      await p.fill("#gc-text", "Second topic");
      await p.keyboard.press("Enter");
      const clipped = p.locator("#gc-thread .gc-msg.bot", { has: p.getByRole("button", { name: "Read more" }) });
      await clipped.waitFor({ state: "visible", timeout: 40000 });
      if (/sentence number 11/.test(await clipped.innerText())) throw new Error("The clipped message should not show its end");
      await clipped.getByRole("button", { name: "Read more" }).click();
      await p.waitForFunction(() => /sentence number 11/.test(document.querySelector("#gc-thread").innerText), null, { timeout: 5000 });
      await p.getByRole("button", { name: "Show less" }).click();
    } finally { wipe(); await retire(g.id); }
  });

  t("groups", "paused: the banner says why, the box is off, Resume brings it back", async ({ newPage }) => {
    if (!(await grpWord())) H.skip("groups: module not on this server");
    const { anchor, scout, muse } = await cast();
    const g = await mk("E2E pause", anchor, [scout, muse]);
    try {
      const p = await newPage("phone");
      await open(p, g.id);
      await turn(p, "Pause");
      await p.locator(".gc-banner").waitFor({ state: "visible", timeout: 10000 });
      if (!(await p.locator("#gc-text").isDisabled())) throw new Error("The box should be off while paused");
      await p.locator('[data-gc="resume"]').click();
      await p.locator(".gc-banner").waitFor({ state: "detached", timeout: 10000 });
      if ((await detail(g.id)).status !== "active") throw new Error("The chat should be active again");
      if (await p.locator("#gc-text").isDisabled()) throw new Error("The box should be on again");
    } finally { await retire(g.id); }
  });
  t("groups", "a burst: the live line while it runs, Stop ends it with no summary", async ({ newPage }) => {
    if (!(await grpWord())) H.skip("groups: module not on this server");
    const { anchor, scout, muse } = await cast();
    const g = await mk("E2E burst", anchor, [scout, muse]);
    try {
      script({ delay: 3, says: { [anchor.id]: ["Scout, Friday or Monday?", "Fine by me."], [scout.id]: ["Friday works."] } });
      const p = await newPage("phone");
      await open(p, g.id);
      await turn(p, "Let the Bots discuss");
      const line = p.locator(".gc-burst .gc-bline");
      await line.waitFor({ state: "visible", timeout: 15000 });
      if (!/\d+ of 6 messages, \$[\d.]+$/.test(await line.innerText())) throw new Error(`The burst line is wrong: ${await line.innerText()}`);
      if (!(await rowOff(p, "Let the Bots discuss"))) throw new Error("The burst button should be off while a burst is open");
      await p.locator('[data-gc="burst-stop"]').click();
      await p.locator(".gc-burst:not(.ended) .gc-bstop").waitFor({ state: "detached", timeout: 15000 });
      const d = await detail(g.id);
      if (!d.burst || d.burst.state !== "ended" || d.burst.endReason !== "owner") throw new Error(`The burst should be ended by the owner: ${JSON.stringify(d.burst)}`);
      if (d.messages.some((m) => m.summary)) throw new Error("A stopped burst should have no summary");
      if (!/Burst stopped/.test(await p.locator("#gc-thread .gc-system").last().innerText())) throw new Error("The thread should end with the server's Burst stopped line");
      if (await rowOff(p, "Let the Bots discuss")) throw new Error("The burst button should be on again");
    } finally { wipe(); await retire(g.id); }
  });

  t("groups", "a burst that runs out: the summary shows as its own pinned-style line", async ({ newPage }) => {
    if (!(await grpWord())) H.skip("groups: module not on this server");
    const { anchor, scout, muse } = await cast();
    const g = await mk("E2E sum", anchor, [scout, muse]);
    try {
      script({ says: { [anchor.id]: ["Scout, Friday?", "Fine by me.", "Agreed: Friday. Open: venue."], [scout.id]: ["Friday works.", "Yes, Friday."] } });
      const p = await newPage("laptop");
      await open(p, g.id);
      await turn(p, "Let the Bots discuss");
      await p.locator("#gc-thread .gc-summary").waitFor({ state: "visible", timeout: 60000 });
      if (!/Agreed: Friday/.test(await p.locator("#gc-thread .gc-summary").innerText())) throw new Error("The summary should show its text");
      if ((await p.locator("#gc-thread .gc-msg.bot").count()) < 2) throw new Error("Talk-only burst lines should look like normal Bot messages");
    } finally { wipe(); await retire(g.id); }
  });

  t("groups", "the flow buttons: Make it a Huddle opens the Huddle; Make it a Sprint says it was proposed", async ({ newPage }) => {
    if (!(await grpWord())) H.skip("groups: module not on this server");
    const { anchor, scout, muse } = await cast();
    const g = await mk("E2E flow", anchor, [scout, muse]);
    try {
      script({ says: { [anchor.id]: ["Noted."] } });
      const p = await newPage("laptop");
      await open(p, g.id);
      await p.fill("#gc-text", "Should we move the launch to Friday?");
      await p.keyboard.press("Enter");
      await p.locator("#gc-thread .gc-msg.bot", { hasText: "Noted." }).waitFor({ state: "visible", timeout: 40000 });
      await turn(p, "Make it a Sprint");
      const note = p.locator(".gc-flownote");
      await note.waitFor({ state: "visible", timeout: 15000 });
      if (!/proposed/.test(await note.innerText())) throw new Error(`The note should say the Sprint was proposed: ${await note.innerText()}`);
      if (!/Anchor/.test(await note.innerText())) throw new Error("The note should name the lead's chat");
      // The proposal is a real approval card in the lead's chat. Find it by the link, then say no, so it does not count as waiting for the next checks.
      await p.locator('[data-gc="card-open"]').click();
      const card = p.locator("#messages .bubble.question", { hasText: "Start a project" }).last();
      await card.waitFor({ state: "visible", timeout: 15000 });
      await card.locator('.option[data-k="1"]').click();
      await H.waitFor(async () => (await H.api("GET", "/api/activity/away?since=0")).body.approvalsWaiting === 0, { timeout: 15000, what: "the approval cards to be answered" });
      await open(p, g.id);
      await turn(p, "Make it a Huddle");
      await p.waitForFunction(() => /view=huddle&id=/.test(location.hash), null, { timeout: 15000 });
    } finally { wipe(); await retire(g.id); }
  });
};
