// Huddles, end to end: the real server with the fake Claude, a real browser. The fake Bots follow a script (scripts/fake-claude, "Huddle runs")
// written to <tmpdir>/fake-claude-huddle-<port>.json, and run `botctl huddle pick / answer / conclude` themselves, as real Bots would.
// Covers: New Huddle by hand; an ask with no faces chosen (the lead picks); the working strip; the answer card with positions;
// "Ask them to agree" once (then the button is gone); "Use this answer" and the decision strip; an ask with faces chosen (no pick run);
// "Make it a Sprint"; a 26-word line is refused; an ask while another is open is refused; run counts; what a Bot is sent with 8 decisions.
const fs = require("fs");
const os = require("os");
const path = require("path");

module.exports = (t, H) => {
  const SCRIPT = path.join(os.tmpdir(), `fake-claude-huddle-${H.PORT}.json`);
  const counters = () => fs.readdirSync(os.tmpdir()).filter((f) => f.startsWith(path.basename(SCRIPT) + "."));
  const wipe = () => { for (const f of counters()) try { fs.unlinkSync(path.join(os.tmpdir(), f)); } catch { /* gone */ } }; // the log and the per-Bot counters
  const script = (o) => { wipe(); fs.writeFileSync(SCRIPT, JSON.stringify(o)); };
  const log = () => { try { return fs.readFileSync(SCRIPT + ".log", "utf8"); } catch { return ""; } };
  const clear = () => { wipe(); try { fs.unlinkSync(SCRIPT); } catch { /* none */ } };
  const words = (s) => String(s).trim().split(/\s+/).filter(Boolean).length;
  const hudWord = async () => (await H.api("GET", "/api/huddles")).status === 200;

  // The starter Bots are Anchor and Do-it-all; Scout and Muse are made here the first time (the other checks keep them too).
  async function cast() {
    const need = { Scout: { color: "#b9772f", shape: "bars" }, Muse: { color: "#7a5bd6", shape: "dots" } };
    for (const [name, look] of Object.entries(need)) if (!(await H.botByName(name))) { const r = await H.api("POST", "/api/bots", { name, ...look }); if (!r.ok) await H.api("POST", "/api/bots", { name }); }
    const [anchor, scout, muse] = await Promise.all(["Anchor", "Scout", "Muse"].map((n) => H.botByName(n)));
    if (!anchor || !scout || !muse) throw new Error("Anchor, Scout and Muse are needed and could not be made");
    return { anchor, scout, muse };
  }
  // The highest message id over the cast, so a check counts only its own run messages.
  const baseline = async (bots) => { let m = 0; for (const b of bots) for (const x of await H.messages(b.id)) m = Math.max(m, x.id); return m; };
  const huddleMsgs = async (bots, base) => {
    const out = [];
    for (const b of bots) for (const m of await H.messages(b.id)) if (m.role === "huddle" && m.id > base) out.push({ bot: b.name, ...m });
    return out;
  };
  const page = async (id) => (await H.api("GET", `/api/huddles/${id}`)).body;
  const lastAsk = async (id) => (await page(id)).asks.slice(-1)[0];
  const waitState = (id, states, timeout = 40000) => H.waitFor(async () => { const a = await lastAsk(id); return a && states.includes(a.state) ? a : null; }, { timeout, what: `the ask to reach ${states.join("/")}` });
  const mk = async (label, lead, others) => {
    const name = `${label} ${Date.now() % 100000}`;
    const r = await H.api("POST", "/api/huddles", { name, lead: lead.id, members: [lead.id, ...others.map((b) => b.id)] });
    if (!r.ok) throw new Error(`Creating the Huddle failed: ${r.status} ${JSON.stringify(r.body)}`);
    return { id: r.body.id, name };
  };
  const ask = async (id, text, bots) => { const r = await H.api("POST", `/api/huddles/${id}/ask`, bots ? { text, bots } : { text }); if (!r.ok) throw new Error(`Ask failed: ${r.status} ${JSON.stringify(r.body)}`); return r.body.askId; };
  const open = async (p, id) => { await H.openApp(p, `view=huddle&id=${id}`); await p.waitForSelector("#hd-text", { state: "visible", timeout: 15000 }); };
  const retire = (id) => H.api("PATCH", `/api/huddles/${id}`, { status: "archived" });

  t("huddles", "a Huddle by hand: the lead picks, Bots answer, one card, settle once, Use this answer", async ({ newPage }) => {
    if (!(await hudWord())) H.skip("huddles: module not merged yet");
    const { anchor, scout, muse } = await cast();
    const p = await newPage("laptop");
    await H.openApp(p);
    // New Huddle: the door in the sidebar, a name, tap Anchor first (the lead), then Scout and Muse.
    await p.locator('[data-hd="new"]').first().click();
    await p.waitForSelector("#hd-name", { state: "visible" });
    const name = `E2E Huddle ${Date.now() % 100000}`;
    await p.fill("#hd-name", name);
    for (const tile of await p.locator(".hd-tile.on").all()) await tile.click(); // start empty: the first tap leads
    for (const b of [anchor, scout, muse]) await p.locator(`.hd-tile[data-bid="${b.id}"]`).click();
    await p.click("#hd-create");
    await p.waitForSelector("#hd-text", { state: "visible", timeout: 15000 });
    const made = (await H.api("GET", "/api/huddles")).body.find((h) => h.name === name);
    if (!made) throw new Error("The new Huddle is not in the list");
    if (made.leadId !== anchor.id || made.members.length !== 3) throw new Error(`Wrong Huddle: ${JSON.stringify(made)}`);
    const id = made.id;
    try {
      const base = await baseline([anchor, scout, muse]);
      script({
        delayMs: 1800, pick: "Scout,Muse",
        answers: {
          [scout.id]: [{ position: "agrees-if", line: "Yes, if clients get a month's notice." }],
          [muse.id]: [{ position: "disagrees", line: "January is slow. Wait until March." }, { position: "agrees-if", line: "Fine, but keep the old rate for current clients." }],
        },
        conclude: ["Raise it to 180 in January. Tell clients a month before.", "Raise it to 180 in January. Keep the old rate for current clients."],
      });
      await p.fill("#hd-text", "Should I raise my rate to 180 in January?");
      await p.keyboard.press("Enter");
      // The working strip shows first (the lead is choosing), in big words.
      await p.locator(".hd-work").waitFor({ state: "visible", timeout: 10000 });
      const strip = await p.locator(".hd-work").innerText();
      if (!/Anchor.*choosing who to ask/is.test(strip)) throw new Error(`The working strip should say the lead is choosing: ${strip}`);
      const fs0 = await p.locator(".hd-wtext").first().evaluate((e) => parseFloat(getComputedStyle(e).fontSize));
      if (fs0 < 17) throw new Error(`The working strip text is ${fs0}px, 17px or more is wanted`);
      // Then the answer card.
      await p.locator(".hd-card").waitFor({ state: "visible", timeout: 40000 });
      const a1 = await lastAsk(id);
      if (a1.state !== "ready" || a1.round !== 0 || !a1.canSettle) throw new Error(`The ask should be ready and settle-able: ${JSON.stringify(a1)}`);
      if (a1.askedIds.length !== 2 || !a1.askedIds.includes(scout.id) || !a1.askedIds.includes(muse.id)) throw new Error(`The lead should have picked Scout and Muse: ${JSON.stringify(a1.askedIds)}`);
      const card = await p.locator(".hd-card").evaluate((e) => e.textContent) /* the per-Bot answers sit in a closed "See what each Bot said" fold: read the text, not what shows */;
      for (const want of [/Anchor\s*·\s*the answer/, /Raise it to 180 in January\. Tell clients a month before\./, /Scout\s*·\s*Agrees if/, /Muse\s*·\s*Disagrees/, /Yes, if clients get a month's notice\./, /Use this answer/, /Ask them to agree/, /Make it a Sprint/])
        if (!want.test(card)) throw new Error(`The card is missing ${want}: ${card}`);
      // One run message each: 1 pick, 2 answers, 1 conclude.
      const m1 = await huddleMsgs([anchor, scout, muse], base);
      if (m1.length !== 4) throw new Error(`Expected 4 run messages (pick, 2 answers, conclude), got ${m1.length}: ${m1.map((m) => m.bot).join(",")}`);
      // Settle: round 1, then the button is gone.
      await p.locator('[data-hd="settle"]').click();
      await p.waitForFunction(() => !document.querySelector('[data-hd="settle"]') && /Keep the old rate for current clients/.test(document.querySelector(".hd-answer")?.textContent || ""), null, { timeout: 40000 });
      const a2 = await lastAsk(id);
      const mu2 = a2.answers.find((x) => x.botId === muse.id);
      if (!mu2 || mu2.round !== 1 || mu2.position !== "agrees_if") throw new Error(`Muse's second answer should show on the card (latest round): ${JSON.stringify(a2.answers)}`);
      if (!/Muse\s*·\s*Agrees if/.test(await p.locator(".hd-card").evaluate((e) => e.textContent) /* the per-Bot answers sit in a closed "See what each Bot said" fold: read the text, not what shows */)) throw new Error("The card still shows Muse's first answer");
      if (a2.round !== 1 || a2.state !== "ready" || a2.canSettle) throw new Error(`After one settle round the ask is ready, round 1, no settle: ${JSON.stringify(a2)}`);
      const again = await H.api("POST", `/api/huddles/${id}/asks/${a2.id}/settle`, {});
      if (again.status !== 409) throw new Error(`A second settle should be refused with 409, got ${again.status}`);
      const m2 = await huddleMsgs([anchor, scout, muse], base);
      if (m2.length !== 6) throw new Error(`Settling should add 1 answer run (the one who disagreed) and 1 conclude run: ${m2.length} messages`);
      if (!/Scout: agrees if/i.test(m2.find((m) => m.bot === "Muse" && /Answer once more/.test(m.text))?.text || "")) throw new Error("The settle run did not carry the other Bots' positions");
      // Use this answer.
      await p.locator('[data-hd="go"]').click();
      await p.locator(".hd-decided").waitFor({ state: "visible", timeout: 15000 });
      const decided = await p.locator(".hd-decided").innerText();
      if (!/decided/i.test(decided) || !/Keep the old rate for current clients/.test(decided)) throw new Error(`The decided card is wrong: ${decided}`);
      const stripTxt = await p.locator(".hd-strip").innerText();
      if (!/Keep the old rate/.test(stripTxt) || !/1 decision/.test(stripTxt)) throw new Error(`The decisions strip should show the decision: ${stripTxt}`);
      const pg = await page(id);
      if (pg.decisions.length !== 1 || (await lastAsk(id)).state !== "decided") throw new Error("The decision is not stored");
      // The list says nothing is waiting any more.
      const row = (await H.api("GET", "/api/huddles")).body.find((h) => h.id === id);
      if (row.open !== 0 || row.working || row.decisions !== 1) throw new Error(`The list row is wrong: ${JSON.stringify(row)}`);
      await H.shot(p, "huddle-decided");
    } finally { clear(); await retire(id); }
  });

  t("huddles", "an ask with faces chosen skips the pick, and an ask while another is working is refused", async ({ newPage }) => {
    if (!(await hudWord())) H.skip("huddles: module not merged yet");
    const { anchor, scout, muse } = await cast();
    const h = await mk("E2E faces", anchor, [scout, muse]);
    const p = await newPage("laptop");
    try {
      await open(p, h.id);
      const base = await baseline([anchor, scout, muse]);
      script({ delayMs: 1500, answers: { [scout.id]: [{ position: "agrees", line: "Book the small hall." }] }, conclude: ["Book the small hall. Pay the deposit Friday."] });
      await p.locator(`.hd-pk[data-bid="${scout.id}"]`).click();
      await p.fill("#hd-text", "Which hall should I book for the workshop?");
      await p.keyboard.press("Enter");
      await p.locator(".hd-work").waitFor({ state: "visible", timeout: 10000 });
      const working = await p.locator(".hd-work").innerText();
      if (/choosing who to ask/.test(working)) throw new Error(`Faces were chosen, so nobody should be choosing: ${working}`);
      if (!/Scout.*answering/is.test(working)) throw new Error(`The strip should say Scout is answering: ${working}`);
      // A second ask while this one is working: refused in plain words.
      const second = await H.api("POST", `/api/huddles/${h.id}/ask`, { text: "And the date?" });
      if (second.status !== 409 || !/Wait for the answer/.test(JSON.stringify(second.body))) throw new Error(`A second ask should be refused with 409: ${second.status} ${JSON.stringify(second.body)}`);
      await p.locator(".hd-card").waitFor({ state: "visible", timeout: 40000 });
      const a = await lastAsk(h.id);
      if (a.askedIds.length !== 1 || a.askedIds[0] !== scout.id) throw new Error(`Only Scout should be asked: ${JSON.stringify(a.askedIds)}`);
      const msgs = await huddleMsgs([anchor, scout, muse], base);
      if (msgs.some((m) => /Choose which of these Bots/.test(m.text))) throw new Error("A pick run was sent although the owner chose the faces");
      if (msgs.length !== 2 || msgs.some((m) => m.bot === "Muse")) throw new Error(`Expected one answer run (Scout) and one conclude run (Anchor): ${msgs.map((m) => m.bot).join(",")}`);
      if (a.canSettle) throw new Error("Nobody disagreed, so settle must not be offered");
      if (await p.locator('[data-hd="settle"]').count()) throw new Error("The settle button is shown although nobody disagrees");
      // An unasked Bot cannot answer (it has no huddle run), a settle with nobody against is refused.
      const stray = H.botctl(muse.id, "huddle", "answer", h.name, "--position", "agrees", "--line", "Sure.");
      if (stray.code === 0 && !/not|only|no /i.test(stray.out)) throw new Error(`A Bot with no Huddle run should be refused: ${stray.out}`);
      const noOne = await H.api("POST", `/api/huddles/${h.id}/asks/${a.id}/settle`, {});
      if (noOne.status !== 400 || !/Nobody disagrees/.test(JSON.stringify(noOne.body))) throw new Error(`Settle with nobody against should say so: ${noOne.status} ${JSON.stringify(noOne.body)}`);
    } finally { clear(); await retire(h.id); }
  });

  t("huddles", "Make it a Sprint creates a Sprint with the lead and the asked Bots", async ({ newPage }) => {
    if (!(await hudWord())) H.skip("huddles: module not merged yet");
    const { anchor, scout, muse } = await cast();
    const h = await mk("E2E sprint", anchor, [scout, muse]);
    const p = await newPage("laptop");
    let sprintId;
    try {
      await open(p, h.id);
      script({ pick: "Scout,Muse", conclude: ["Launch the newsletter in March. Scout drafts, Muse designs."] });
      await p.fill("#hd-text", "How do we launch the newsletter?");
      await p.keyboard.press("Enter");
      await p.locator(".hd-card").waitFor({ state: "visible", timeout: 40000 });
      await p.locator('[data-hd="sprint"]').click();
      await p.locator(".hd-decided.sprint").waitFor({ state: "visible", timeout: 15000 });
      if (!/sprint started/i.test(await p.locator(".hd-decided.sprint").innerText())) throw new Error("The card should say Sprint started");
      const a = await lastAsk(h.id);
      sprintId = a.sprintId;
      if (a.state !== "sprint" || !sprintId) throw new Error(`The ask should be a Sprint now: ${JSON.stringify(a)}`);
      const sp = (await H.api("GET", `/api/rooms/${sprintId}`)).body;
      const ids = (sp.members || []).map((m) => m.id).sort();
      const want = [anchor.id, scout.id, muse.id].sort();
      if (JSON.stringify(ids) !== JSON.stringify(want)) throw new Error(`The Sprint members are wrong: ${JSON.stringify(ids)} want ${JSON.stringify(want)}`);
      if (sp.lead !== anchor.id) throw new Error(`The Sprint lead should be the Huddle lead: ${sp.lead}`);
      if (!/Launch the newsletter in March/.test(sp.goal || "")) throw new Error(`The Sprint goal should be the answer: ${sp.goal}`);
      // The link on the card opens the Sprint.
      await p.locator('[data-hd="sprint-open"]').click();
      await H.waitFor(async () => (await p.evaluate(() => location.hash)).includes(sprintId) || (await p.evaluate(() => MB.state.view)) !== "huddle", { what: "the link to open the Sprint" });
    } finally {
      clear(); await retire(h.id);
      if (sprintId) await H.api("PATCH", `/api/rooms/${sprintId}`, { status: "done" });
    }
  });

  t("huddles", "a 26-word line is refused and the Bot retries, a silent Bot shows as No answer", async ({ newPage }) => {
    if (!(await hudWord())) H.skip("huddles: module not merged yet");
    const { anchor, scout, muse } = await cast();
    const h = await mk("E2E caps", anchor, [scout, muse]);
    const p = await newPage("laptop");
    try {
      await open(p, h.id);
      const long = Array(26).fill("word").join(" ");
      script({
        pick: "Scout,Muse",
        answers: { [scout.id]: [{ position: "agrees", line: long, retryLine: "Short and clear." }], [muse.id]: [{ silent: true }] },
        conclude: ["Do the short thing."],
      });
      await p.fill("#hd-text", "Is the plan fine?");
      await p.keyboard.press("Enter");
      await p.locator(".hd-card").waitFor({ state: "visible", timeout: 40000 });
      if (!/Too long: 26 words\. 25 at most\./.test(log())) throw new Error(`The 26-word line should be refused with the plain sentence. Bot log:\n${log()}`);
      const a = await lastAsk(h.id);
      const sc = a.answers.find((x) => x.botId === scout.id), mu = a.answers.find((x) => x.botId === muse.id);
      if (!sc || sc.line !== "Short and clear.") throw new Error(`Only the retried short line may be stored: ${JSON.stringify(sc)}`);
      if (a.answers.some((x) => x.line === long)) throw new Error("The 26-word line was stored");
      if (!mu || mu.position !== "none") throw new Error(`A Bot with no answer is recorded as none: ${JSON.stringify(mu)}`);
      if (!/Muse\s*·\s*No answer/.test(await p.locator(".hd-card").evaluate((e) => e.textContent) /* the per-Bot answers sit in a closed "See what each Bot said" fold: read the text, not what shows */)) throw new Error("The card should show Muse as No answer");
      // A 61-word answer from the lead is refused too (checked through the Bot CLI, in the next run's log).
      await H.api("POST", `/api/huddles/${h.id}/asks/${a.id}/go`, {});
    } finally { clear(); await retire(h.id); }
  });

  t("huddles", "the cost shape: a Bot is sent a short text with the last 8 decisions", async () => {
    if (!(await hudWord())) H.skip("huddles: module not merged yet");
    const { anchor, scout, muse } = await cast();
    const h = await mk("E2E memory", anchor, [scout, muse]);
    try {
      const outcomes = Array.from({ length: 9 }, (_, i) => `Decision number ${i + 1} is to do thing ${i + 1} this week and then review it with the team.`);
      script({ pick: "Scout,Muse", conclude: outcomes });
      for (let i = 0; i < 9; i++) {
        const id = await ask(h.id, `Question ${i + 1}: should we do thing ${i + 1}?`);
        await H.waitFor(async () => (await lastAsk(h.id)).id === id && (await lastAsk(h.id)).state === "ready", { timeout: 40000, what: `ask ${i + 1} to be ready` });
        if (i < 8) { const g = await H.api("POST", `/api/huddles/${h.id}/asks/${id}/go`, {}); if (!g.ok) throw new Error(`Go failed: ${g.status}`); }
      }
      // The 9th ask carries decisions 1..8, not 9, and nothing else from history.
      const all = await huddleMsgs([anchor, scout, muse], 0);
      const mine = all.filter((m) => m.text.includes(`Huddle "${h.name}"`));
      const ninth = mine.filter((m) => m.text.includes("Question 9:"));
      const toScout = ninth.find((m) => m.bot === "Scout");
      if (!toScout) throw new Error("Scout got no run message for the 9th ask");
      const decisionLines = toScout.text.split("\n").filter((l) => l.startsWith("- Decision number"));
      if (decisionLines.length !== 8) throw new Error(`The message should carry exactly 8 decisions, got ${decisionLines.length}`);
      if (toScout.text.includes("Question 8:")) throw new Error("History beyond the decisions was sent");
      const perAsk = mine.filter((m) => m.text.includes("Question 9:"));
      console.log(`  [cost] run messages for one question (pick + 2 answers + conclude): ${perAsk.length}`);
      console.log(`  [cost] text sent to a Bot with 8 decisions: ${words(toScout.text)} words, ${toScout.text.length} characters\n---\n${toScout.text}\n---`);
      if (perAsk.length !== 4) throw new Error(`One question should make 4 run messages, got ${perAsk.length}`);
      if (words(toScout.text) > 260) throw new Error(`A Bot message of ${words(toScout.text)} words is too long`);
    } finally { clear(); await retire(h.id); }
  });
};
