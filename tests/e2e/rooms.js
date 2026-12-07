// Rooms: the owner opens a room through the API, a Bot sends a short note with botctl (run by the fake
// Claude Code), a 41-word note is refused, and the room page data shows the note. Server side only: the
// screens come later. Skips with a note until the rooms module is merged.
module.exports = (t, H) => {
  const roomWord = async () => H.botctl((await H.botByName("Do-it-all")).id, "help").out.includes("botctl room note");

  // The Bot runs `botctl` itself: the fake harness runs a `!sh` line and replies with its output.
  async function botSays(bot, command, re) {
    const before = (await H.messages(bot.id)).reduce((m, x) => Math.max(m, x.id), 0);
    await H.sendViaApi(bot.id, `!sh ${command}`);
    return H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.id > before && m.role === "bot" && re.test(m.text)), { timeout: 20000, what: `a reply from ${bot.name} matching ${re}` });
  }

  // The sprint page shows the goal, what needs you, who is doing what, and one line for each tucked list; each list opens and goes back.
  t("rooms", "the sprint page shows its goal and the tucked lists open and close, on a laptop and a phone", async (ctx) => {
    if (!(await roomWord())) H.skip("rooms: module not merged yet");
    const anchor = await H.botByName("Anchor"), doit = await H.botByName("Do-it-all");
    const made = await H.api("POST", "/api/rooms", { name: `E2E page ${Date.now() % 100000}`, goal: "Check the simple page", members: [anchor.id, doit.id], lead: anchor.id, budgetUsd: 3 });
    const id = made.body.id;
    try {
      for (const size of ["laptop", "phone"]) {
        const p = await ctx.newPage(size === "phone" ? "phone" : "laptop");
        await p.goto(`${H.BASE}/#view=room&id=${id}`);
        await p.locator(".rm-home").waitFor({ timeout: 10000 });
        for (const word of ["Goal", "Right now", "More"]) if (!(await p.locator(".rm-home h2", { hasText: word }).count())) throw new Error(`${size}: the page should show ${word}`);
        if (await p.locator(".rm-aside:visible, .rm-strip:visible").count()) throw new Error(`${size}: the old details column or strip is still showing`);
        if (await p.locator('[data-rm="sub"][data-sub="decisions"]').count()) throw new Error(`${size}: a list with nothing in it should not show`);
        for (const [k, label] of [["notes", "Notes between Bots"], ["chat", "Conversation"], ["how", "How sprints work"]]) {
          await p.locator(`[data-rm="sub"][data-sub="${k}"]`).click();
          await p.locator(".rm-subbar b", { hasText: label }).waitFor({ timeout: 5000 });
          await p.locator('.rm-subbar [data-rm="home"]').click();
          await p.locator(".rm-home h2", { hasText: "Goal" }).waitFor({ timeout: 5000 });
        }
        await p.closeAll();
      }
    } finally { await H.api("DELETE", `/api/rooms/${id}`).catch(() => {}); }
  });

  t("rooms", "a Bot sends a note, a 41-word note is refused, the room data shows the note", async () => {
    if (!(await roomWord())) H.skip("rooms: module not merged yet");
    const anchor = await H.botByName("Anchor");
    const doit = await H.botByName("Do-it-all");
    const name = `E2E first ${Date.now() % 100000}`; // the name stays on Today and Costs after the check, so it must not hold the old word "room"
    // The chat API returns only the last 200 messages, so a count of the whole list stops growing on a full chat: count this check's own by id.
    const baseId = (await H.messages(anchor.id)).reduce((m, x) => Math.max(m, x.id), 0);
    const made = await H.api("POST", "/api/rooms", { name, goal: "Check rooms end to end", members: [anchor.id, doit.id], lead: anchor.id, budgetUsd: 3 });
    if (!made.ok) throw new Error(`Creating the room failed: ${made.status} ${JSON.stringify(made.body)}`);
    const id = made.body.id;
    try {
      // The lead got the kickoff note, and only the lead.
      await H.waitFor(async () => (await H.messages(anchor.id)).some((m) => m.role === "room" && m.text.includes(`Room "${name}"`)), { what: "the kickoff note to reach the lead" });
      if ((await H.messages(doit.id)).some((m) => m.role === "room")) throw new Error("The kickoff note woke a Bot that is not the lead");

      // A short note works. The Bot types the command itself.
      const sent = await botSays(doit, `"$BOTCTL" room note ${JSON.stringify(name)} --to Anchor --type ask --text "Which venue is booked?"`, /Sent note #\d+ \(ask\) to Anchor/);
      if (!sent) throw new Error("No confirmation from botctl");

      // 41 words are refused with the plain sentence, and nothing is stored.
      const long = Array(41).fill("word").join(" ");
      await botSays(doit, `"$BOTCTL" room note ${JSON.stringify(name)} --to Anchor --type ask --text "${long}"`, /Too long: 41 words\. A note is 40 words at most\. Put long work in a file and send the path with --file\./);

      // A type that does not exist is refused too.
      await botSays(doit, `"$BOTCTL" room note ${JSON.stringify(name)} --to Anchor --type chat --text "thanks"`, /Unknown note type chat/);

      // The room page data shows the one note, and the reader was woken once (plus the kickoff).
      const page = (await H.api("GET", `/api/rooms/${id}`)).body;
      const asks = page.notes.filter((n) => n.text === "Which venue is booked?");
      if (asks.length !== 1) throw new Error(`Expected the note on the room page once, got ${asks.length}`);
      if (asks[0].from !== "Do-it-all" || asks[0].to !== "Anchor" || asks[0].kind !== "ask") throw new Error(`Wrong note: ${JSON.stringify(asks[0])}`);
      if (page.notes.some((n) => n.text.includes("word word word"))) throw new Error("The refused note was stored");
      if (page.stats.notes !== 2) throw new Error(`Expected 2 notes (kickoff and ask), got ${page.stats.notes}`);
      await H.waitFor(async () => (await H.messages(anchor.id)).filter((m) => m.role === "room" && m.id > baseId).length === 2, { what: "the lead to get exactly two room messages" });
      if ((await H.messages(doit.id)).some((m) => m.role === "room")) throw new Error("A note woke its sender");

      // The runs are counted and paid for: the fake Claude reports a small cost.
      await H.waitFor(async () => { const s = (await H.api("GET", `/api/rooms/${id}`)).body.stats; return s.runs >= 2 && s.spentUsd > 0; }, { timeout: 30000, what: "the room to count its runs and cost" });

      // It is in the list, with the owner's words for the state.
      const list = (await H.api("GET", "/api/rooms")).body;
      const row = list.find((r) => r.id === id);
      if (!row || row.status !== "active" || row.lead !== anchor.id) throw new Error(`The room list is wrong: ${JSON.stringify(row)}`);
    } finally {
      await H.api("PATCH", `/api/rooms/${id}`, { status: "done" });
    }
  });

  t("rooms", "a needs-you note posts a card, and the answer comes back to the asking Bot", async () => {
    if (!(await roomWord())) H.skip("rooms: module not merged yet");
    const anchor = await H.botByName("Anchor");
    const doit = await H.botByName("Do-it-all");
    const name = `E2E ask ${Date.now() % 100000}`;
    const made = await H.api("POST", "/api/rooms", { name, goal: "Check the needs-you card", members: [anchor.id, doit.id], lead: anchor.id, budgetUsd: 3 });
    if (!made.ok) throw new Error(`Creating the room failed: ${made.status}`);
    const id = made.body.id;
    try {
      await botSays(doit, `"$BOTCTL" room note ${JSON.stringify(name)} --type needs-you --text "Book the hall?" --options "Book|Wait"`, /Asked the owner \(note #\d+\)/);
      const cards = await H.waitFor(async () => { const c = (await H.api("GET", "/api/rooms/cards")).body; return Object.keys(c).length ? c : null; }, { what: "the room card to be listed" });
      const [mid, card] = Object.entries(cards)[0];
      if (card.roomId !== id || card.name !== name) throw new Error(`Wrong card entry: ${JSON.stringify(card)}`);
      const waiting = (await H.api("GET", "/api/waiting")).body;
      if (!waiting.open.some((i) => String(i.messageId) === mid)) throw new Error("The card is not on the waiting list");
      // The owner answers it like any card.
      const r = await H.api("POST", `/api/bots/${doit.id}/messages`, { text: "Book", answer: { messageId: Number(mid), option: 0 } });
      if (!r.ok) throw new Error(`Answering failed: ${r.status}`);
      await H.waitFor(async () => (await H.messages(doit.id)).some((m) => m.role === "room" && m.text.includes("[Answer]") && m.text.includes(": Book")), { what: "the answer to reach the asking Bot as a note" });
      // The option label is only kept in the chat. It is not also queued, so the fake Bot never echoes it.
      await H.sleep(1500);
      const echoed = (await H.messages(doit.id)).filter((m) => m.role === "bot" && m.text.includes("Echo: Book"));
      if (echoed.length) throw new Error("The answer also woke the Bot as a plain message");
      const open = (await H.api("GET", "/api/rooms/cards")).body;
      if (open[mid]) throw new Error("The answered card is still listed");
    } finally {
      await H.api("PATCH", `/api/rooms/${id}`, { status: "done" });
    }
  });

  t("rooms", "a typed answer to a needs-you card is the room's answer, and the Bot wakes once", async () => {
    if (!(await roomWord())) H.skip("rooms: module not merged yet");
    const anchor = await H.botByName("Anchor");
    const doit = await H.botByName("Do-it-all");
    const name = `E2E typed ${Date.now() % 100000}`;
    const made = await H.api("POST", "/api/rooms", { name, goal: "Check a typed answer", members: [anchor.id, doit.id], lead: anchor.id, budgetUsd: 3 });
    if (!made.ok) throw new Error(`Creating the room failed: ${made.status}`);
    const id = made.body.id;
    try {
      await botSays(doit, `"$BOTCTL" room note ${JSON.stringify(name)} --type needs-you --text "Which date?" --options "Friday|Saturday"`, /Asked the owner \(note #\d+\)/);
      const cards = await H.waitFor(async () => { const c = (await H.api("GET", "/api/rooms/cards")).body; return Object.keys(c).length ? c : null; }, { what: "the room card to be listed" });
      const [mid] = Object.entries(cards)[0];
      const baseId = (await H.messages(doit.id)).reduce((m, x) => Math.max(m, x.id), 0); // by id: the chat API returns only the last 200 messages
      // A typed answer: a message id and no option.
      const r = await H.api("POST", `/api/bots/${doit.id}/messages`, { text: "Friday the 4th please", answer: { messageId: Number(mid) } });
      if (!r.ok) throw new Error(`Answering failed: ${r.status}`);
      await H.waitFor(async () => (await H.messages(doit.id)).some((m) => m.role === "room" && m.text.includes("[Answer]") && m.text.includes("Friday the 4th please")), { what: "the typed answer to reach the Bot as a note" });
      await H.sleep(1500);
      const msgs = await H.messages(doit.id);
      if (msgs.filter((m) => m.role === "room" && m.id > baseId).length !== 1) throw new Error("The answer made more than one room note");
      if (msgs.some((m) => m.role === "bot" && m.text.includes("Echo: Friday the 4th please"))) throw new Error("The typed answer also woke the Bot as a plain message");
      if ((await H.api("GET", "/api/rooms/cards")).body[mid]) throw new Error("The answered card is still listed");
      const again = await H.api("POST", `/api/bots/${doit.id}/messages`, { text: "Saturday", answer: { messageId: Number(mid) } });
      if (again.status !== 409) throw new Error(`A second answer should be refused, got ${again.status}`);
    } finally {
      await H.api("PATCH", `/api/rooms/${id}`, { status: "done" });
    }
  });

  t("rooms", "a paused room does not run a note, and resuming sends it once", async () => {
    if (!(await roomWord())) H.skip("rooms: module not merged yet");
    const anchor = await H.botByName("Anchor");
    const doit = await H.botByName("Do-it-all");
    const name = `E2E pause ${Date.now() % 100000}`;
    const made = await H.api("POST", "/api/rooms", { name, goal: "Check pause", members: [anchor.id, doit.id], lead: anchor.id, budgetUsd: 3 });
    if (!made.ok) throw new Error(`Creating the room failed: ${made.status}`);
    const id = made.body.id;
    const roomNotes = async () => (await H.messages(anchor.id)).filter((m) => m.role === "room");
    try {
      await H.waitFor(async () => (await roomNotes()).length >= 1, { what: "the kickoff note" });
      await H.sleep(1500); // let the kickoff run finish
      const base = (await roomNotes()).length;
      const p = await H.api("PATCH", `/api/rooms/${id}`, { status: "paused" });
      if (!p.ok) throw new Error(`Pausing failed: ${p.status}`);
      const told = await H.api("POST", `/api/rooms/${id}/tell`, { text: "Keep it under three hours." });
      if (!told.ok || told.body.held !== true) throw new Error(`The tell should be held: ${JSON.stringify(told.body)}`);
      await H.sleep(2000);
      if ((await roomNotes()).length !== base) throw new Error("A paused room delivered a note");
      const back = await H.api("PATCH", `/api/rooms/${id}`, { status: "active" });
      if (!back.ok) throw new Error(`Resuming failed: ${back.status}`);
      await H.waitFor(async () => (await roomNotes()).length === base + 1, { what: "the held note after resume" });
      await H.sleep(1500);
      if ((await roomNotes()).length !== base + 1) throw new Error("The held note was sent more than once");
    } finally {
      await H.api("PATCH", `/api/rooms/${id}`, { status: "done" });
    }
  });
};
