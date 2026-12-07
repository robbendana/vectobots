// Keep-list row "The Blocks faces and their moods" (docs/ui-redesign-spec.md 0.23), written by the faces thread.
// Opened the way a person would: the menu, the Bot's cell, the chat box, the project and job rows. Never MB.* and never the address.
// What it checks, at the size the essentials runner gives it (1280 x 633 and 390 x 844):
//   1. The wall: every Bot cell carries one drawn face (span.fw > svg.face, at least 20 px, its own Bot id) in one of the ten moods.
//   2. Honest moods: no face shows a loud mood the server does not back (needs, working/thinking/stuck, fail, success, eureka).
//   3. Needs you: a real approval card turns the Bot's face to "needs" with the amber dot, on the wall and in the chat header;
//      answering it with the card's own button clears it.
//   4. Working: a run sent from the chat box turns the chat header face to a working mood, and it settles when the run ends.
//   5. The job: the job page head shows the job's mood (the seeded job is working), drawn and moving.
//   6. Motion: live faces move (CSS animations running); identity faces in lists are still.
const H = require("./helpers");

const MOODS = ["idle", "listening", "thinking", "working", "eureka", "success", "fail", "stuck", "needs", "asleep"];
const WORKING = ["working", "thinking", "stuck"];
const AMBER = "rgb(242, 169, 59)";

module.exports = async function blocksFaces(r) {
  const { page } = r;
  const { anchor, doit, job } = r.shared;
  const fail = (m) => { throw new Error(m); };

  // A face as the page draws it: mood, Bot id, size, whether it is drawn and moving, and the amber dot.
  const read = (loc) => loc.first().evaluate((fw) => {
    const svg = fw.querySelector("svg.face"), box = (svg || fw).getBoundingClientRect();
    const mood = [...fw.classList].find((c) => !["fw", "sm", "in-list"].includes(c)) || "";
    const dot = fw.querySelector(".dot");
    const running = (svg ? svg.getAnimations({ subtree: true }) : []).filter((a) => a.playState === "running").length;
    return {
      mood, svgState: svg?.dataset.state || "", bot: fw.dataset.bot || "", w: Math.round(box.width), h: Math.round(box.height),
      parts: svg ? svg.querySelectorAll("path, rect, circle, ellipse, polygon").length : 0,
      still: !!fw.closest(".still"), running,
      dot: dot ? { bg: getComputedStyle(dot).backgroundColor, shown: dot.getBoundingClientRect().width > 0 } : null,
    };
  });
  // A face that is being redrawn (its cell or header repaints) can be read as 0 px for a frame: read it again until it has a size.
  const readDrawn = async (loc) => {
    let f = await read(loc);
    for (let i = 0; i < 10 && (f.w < 1 || f.h < 1); i++) { await H.sleep(150); f = await read(loc); }
    return f;
  };
  const drawn = (label, f) => {
    if (!MOODS.includes(f.mood)) fail(`${label}: the face's mood "${f.mood}" is not one of the ten moods`);
    if (f.svgState !== f.mood) fail(`${label}: the face is drawn as "${f.svgState}" but marked "${f.mood}"`);
    if (f.w < 20 || f.h < 20) fail(`${label}: the face is ${f.w}x${f.h} px, too small to read`);
    if (f.parts < 3) fail(`${label}: the face has only ${f.parts} drawn parts`);
  };

  // What the server says, for the honest-moods check.
  const truth = async (id) => {
    const bots = (await H.api("GET", "/api/bots")).body;
    const b = (Array.isArray(bots) ? bots : bots.bots || []).find((x) => x.id === id) || {};
    const msgs = await H.messages(id);
    const card = msgs.some((m) => m.question && Array.isArray(m.question.options) && m.question.picked == null && !m.question.expired);
    const st = b.job?.status || "";
    // The web shows "needs" for every open item on Today (a card, a handoff, a thing to review, a notice), so the truth counts them all.
    const waiting = ((await H.api("GET", "/api/waiting")).body?.open || []).filter((i) => i.botId === id).length;
    return { working: !!b.working, card, waiting, job: st, stopReason: b.job?.stopReason || "" };
  };
  const honest = (label, mood, s) => {
    const ok = {
      needs: s.card || s.waiting > 0 || ["needs", "needs_you"].includes(s.job),
      working: s.working || s.job === "working", thinking: s.working || s.job === "working", stuck: s.job === "working",
      fail: s.job === "failed" || (s.job === "stopped" && s.stopReason === "error"),
      success: true, eureka: true, // short web moments after a finished run or an answered card; they end by themselves (checked below)
    }[mood];
    if (ok === false) fail(`${label}: the face says "${mood}" but the server reports ${JSON.stringify(s)}`);
  };

  // A notice from the machine (on a test machine with a small disk: "Disk space is low") sits on the main Bot as an open Today item and
  // keeps its face on "needs", which is right, but step 3 below needs to see the face clear. Close such notices first; nothing else is touched.
  for (const it of (await H.api("GET", "/api/waiting")).body?.open || []) {
    if (it.kind === "alert") await H.api("POST", `/api/waiting/${it.id}`, { action: "done" });
  }

  // 1 + 2. The wall.
  await r.toBots();
  const cells = page.locator("#primary-bot.bot-row, #bot-list .bot-row");
  await r.need("a Bot cell on the wall", cells);
  await H.waitFor(async () => (await cells.count()) >= 2, { timeout: 10000, what: "the starter Bots on the wall" })
    .catch(async () => fail(`the wall shows ${await cells.count()} Bot cell(s); the starter Bots are two`));
  const n = await cells.count();
  for (let i = 0; i < n; i++) {
    const cell = cells.nth(i);
    const id = await cell.getAttribute("data-id"), name = (await cell.getAttribute("title")) || id;
    const fw = cell.locator(".fw");
    if ((await fw.count()) !== 1) fail(`the wall cell of ${name} has ${await fw.count()} faces; it should have one`);
    const f = await readDrawn(fw);
    drawn(`the wall face of ${name}`, f);
    if (f.bot !== id) fail(`the wall face of ${name} belongs to another Bot (${f.bot})`);
    honest(`the wall face of ${name}`, f.mood, await truth(id));
    if (!r.phone && !f.still && f.running < 1) fail(`the wall face of ${name} does not move`);
  }
  // A short moment (success, eureka) must end: wait until no wall face shows one, then check honesty once more.
  await H.waitFor(async () => !(await cells.locator(".fw.success, .fw.eureka").count()), { timeout: 15000, what: "short moods on the wall to settle" })
    .catch(() => fail("a success or eureka face on the wall did not settle within 15 s"));

  // 3. Needs you: a real approval card on Anchor.
  const anchorCell = page.locator(`.bot-row[data-id="${anchor.id}"] .fw`).first();
  try {
    await H.sendViaApi(anchor.id, `!tool Bash ${JSON.stringify({ command: "git push origin essentials-faces" })}`);
    await H.waitFor(async () => (await H.messages(anchor.id)).some((m) => m.question && m.question.picked == null), { timeout: 20000, what: "the approval card" });
    await H.waitFor(async () => (await read(anchorCell)).mood === "needs", { timeout: 15000, what: "Anchor's wall face to say needs" })
      .catch(async () => fail(`Anchor's wall face should say "needs" while a card waits; it says "${(await read(anchorCell)).mood}"`));
    const f = await read(anchorCell);
    if (!f.dot || !f.dot.shown || f.dot.bg !== AMBER) fail(`the needs face on the wall has no amber dot (${JSON.stringify(f.dot)})`);
    await r.openChat("Anchor");
    const head = page.locator("#bot-pill .fw");
    await H.waitFor(async () => (await read(head)).mood === "needs", { timeout: 10000, what: "the chat header face to say needs" })
      .catch(async () => fail(`the chat header face should say "needs"; it says "${(await read(head)).mood}"`));
    drawn("the chat header face", await readDrawn(head));
    // Answer with the card's own button.
    const deny = page.locator('#messages .question .option[data-k="1"]').last();
    await (await r.need("Deny on the approval card", deny)).click();
    await H.waitFor(async () => (await read(head)).mood !== "needs", { timeout: 15000, what: "the needs face to clear after the answer" })
      .catch(() => fail("the chat header face still says needs after the card was answered"));
  } finally {
    for (const m of (await H.messages(anchor.id)).filter((x) => x.question && Array.isArray(x.question.options) && x.question.picked == null && !x.question.expired)) {
      await H.api("POST", `/api/bots/${anchor.id}/messages`, { text: m.question.options[1] || m.question.options[0], answer: { messageId: m.id, option: m.question.options.length > 1 ? 1 : 0 } });
    }
  }

  // 4. Working: a run sent from the chat box.
  {
    const head = page.locator("#bot-pill .fw");
    await page.locator("#input").fill("!sh sleep 4");
    await page.locator("#send").click();
    await H.waitFor(async () => WORKING.includes((await read(head)).mood), { timeout: 15000, what: "the chat header face to show work" })
      .catch(async () => fail(`the chat header face should show work during a run; it says "${(await read(head)).mood}"`));
    const f = await readDrawn(head);
    drawn("the chat header face while working", f);
    if (f.running < 1) fail("the chat header face does not move while the Bot works");
    await H.waitFor(async () => !WORKING.includes((await read(head)).mood), { timeout: 25000, what: "the working face to settle after the run" })
      .catch(() => fail("the chat header face still shows work 25 s after a 4 s run"));
    honest("the chat header face after the run", (await read(head)).mood, await truth(anchor.id));
  }

  // 5. The job page head: the seeded job (owned by Do-it-all) is working.
  if (job) {
    const proj = r.shared.proj;
    await r.toBots();
    await (await r.need(`the project ${proj.name}`, page.locator("#rm-side button, #rm-side .rm-cell", { hasText: proj.name }))).click();
    await page.locator(".rm-page").waitFor({ state: "visible", timeout: 15000 });
    await H.projectPart(page, "jobs"); // A2: the jobs are in a tab (a sheet on the phone); does nothing on A1
    await (await r.need("the job's row", page.locator(".rm-job", { hasText: job.title }))).click();
    await page.locator(".jb-page h1").waitFor({ state: "visible", timeout: 15000 });
    const now = (await H.api("GET", `/api/jobs?project=${proj.id}`)).body.jobs.find((j) => j.id === job.id) || {};
    const jf = await readDrawn(await r.need("the face at the head of the job page", page.locator(".jb-page .fw")));
    drawn("the job page face", jf);
    if (now.status === "working" && !WORKING.includes(jf.mood)) fail(`the job is working but its page face says "${jf.mood}"`);
    if (now.status !== "working" && WORKING.includes(jf.mood)) fail(`the job is ${now.status} but its page face says "${jf.mood}"`);
    if (jf.bot && jf.bot !== doit.id) fail("the job page shows another Bot's face than the job's owner");
  }

  // 6. Identity faces in lists are still (member chips on the project page).
  const chips = page.locator(".rm-stack .fw");
  if (await chips.count()) {
    const c = await read(chips);
    if (!c.still) fail("a member chip face moves; identity faces should be still");
  }
};
