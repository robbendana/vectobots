// Projects and jobs on screen (docs/jobs-contract.md v3): the job page opens from a project and shows its note and its file result,
// a needs-you card is answered from the job page, Today's "Working now" lists a working job and opens it, a live update does not replay
// the entrance of what is already on Today, and a Bot's face and the words on its cell agree (a job stopped by a limit is calm: never the fail face, and the cell says Sprint paused, visibly).
module.exports = (t, H) => {
  const F = require("./jobs-fixture")(H);
  const view = (page) => page.evaluate(() => MB.state.view);

  t("jobs", "the job page opens from a project, with its note and its file result", async ({ newPage }) => {
    const p = await F.newProject("E2E jobs");
    try {
      const job = await F.workingJob(p);
      const page = await newPage("desktop");
      await H.openApp(page, `view=room&id=${p.id}`);
      await H.projectPart(page, "jobs");
      const row = page.locator(`.rm-job[data-job="${job.id}"]`);
      await row.waitFor({ timeout: 15000 });
      if ((await page.locator(".rm-sec h2", { hasText: /^Jobs$/ }).count()) !== 1) throw new Error("The project page should have one Jobs section");
      if ((await row.locator(".rm-chip").innerText()).trim() !== "Working") throw new Error("The job row should say Working (the server's words)");
      if ((await page.locator(".rm-sec .rm-pager", { hasText: /1 working/ }).count()) < 1) throw new Error("The Jobs header should count what is working");
      await row.click();
      await page.waitForSelector(".jb-page h1", { timeout: 10000 });
      if ((await page.locator(".jb-page h1").innerText()).trim() !== job.title) throw new Error("The job page should show the job's title");
      if ((await view(page)) !== "job") throw new Error("The view should be job");
      if (await page.evaluate(() => location.hash) !== `#job/${job.id}`) throw new Error("The address should be #job/<id>");
      const proj = (await page.locator(".jb-proj").innerText()).trim();
      if (proj !== `#1 in ${p.name}`) throw new Error(`The project chip should read "#1 in ${p.name}", got "${proj}"`);
      if ((await page.locator(".jb-head .rm-chip").innerText()).trim() !== "Working") throw new Error("The status chip should say Working");
      if (!/Changed .+ ago|Changed just now/.test(await page.locator(".jb-ch").innerText())) throw new Error("The head should say when the job changed");
      await H.waitFor(async () => (await page.locator(".jb-page .rm-note", { hasText: "Send it Thursday." }).count()) === 1, { what: "the note on the job page" });
      if ((await page.locator(".jb-file", { hasText: "invite.md" }).count()) !== 1) throw new Error("The job page should list the file the note links to");
      if ((await page.locator(".jb-page", { hasText: /Nothing made yet/ }).count()) !== 0) throw new Error("A job with a file should not say Nothing made yet.");
      for (const bad of ["The plan", "No plan", "Composer"]) if ((await page.locator(".jb-page", { hasText: bad }).count()) !== 0) throw new Error(`The job page should not show ${bad}`);
      await H.shot(page, "job-page");
      // The file opens in the Library.
      await page.locator(".jb-file").click();
      await H.waitFor(async () => (await view(page)) === "library", { what: "the Library to open from the file row" });
      // The chip opens the project, and the back arrow goes to the project too.
      await page.evaluate((id) => MB.jobs.open(id), job.id);
      await page.waitForSelector(".jb-page h1");
      await page.locator(".jb-proj").click();
      await H.waitFor(async () => (await view(page)) === "room", { what: "the project to open from the chip" });
      await page.evaluate((id) => MB.jobs.open(id), job.id);
      await page.waitForSelector(".jb-page h1");
      await page.locator('[data-jb="back"]').click();
      await H.waitFor(async () => (await view(page)) === "room", { what: "the project to open from the back arrow" });
      // The phone shows the job full screen, with no sideways scroll.
      const phone = await newPage("phone");
      await H.openApp(phone, `job/${job.id}`);
      await phone.waitForSelector(".jb-page h1", { timeout: 10000 });
      if (await phone.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error("The job page scrolls sideways on a phone");
      await H.shot(phone, "job-page");
    } finally { await p.close(); await F.clearCards(); }
  });

  t("jobs", "a job that is gone says so, with a way back to Today", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page, "job/99999999");
    await page.waitForSelector(".jb-page .mb-empty .t", { timeout: 10000 });
    if ((await page.locator(".jb-page .mb-empty .t").innerText()).trim() !== "This job isn't here.") throw new Error("A missing job should say This job isn't here.");
    // The browser logs the 404 itself; that one line is the answer being checked, not an error.
    page.errors = page.errors.filter((e) => !/404/.test(e));
    await page.getByRole("button", { name: "Back to Today" }).click();
    await H.waitFor(async () => (await view(page)) === "waiting", { what: "Today after Back to Today" });
  });

  t("jobs", "a needs-you card is answered from the job page", async ({ newPage }) => {
    const p = await F.newProject("E2E ask job");
    try {
      const job = await F.workingJob(p);
      await F.asBot(p.doit, p.name, `note --type needs-you --piece 1 --text ${F.q("Book the hall?")} --options ${F.q("Book|Wait")}`);
      const cards = await H.waitFor(async () => { const c = (await H.api("GET", `/api/jobs/${job.id}`)).body.cards; return c.length ? c : null; }, { what: "the card on the job" });
      const mid = cards[0].messageId;
      const page = await newPage("desktop");
      await H.openApp(page, `job/${job.id}`);
      await page.waitForSelector(".jb-page .rm-need", { timeout: 15000 });
      if ((await page.locator(".jb-page .rm-need").innerText()).indexOf("Book the hall?") < 0) throw new Error("The card's question should show");
      await H.shot(page, "job-page-needs");
      await page.locator('.jb-page .rm-need [data-jb="answer"][data-k="0"]').click();
      await H.waitFor(async () => (await H.messages(p.doit.id)).some((m) => m.role === "room" && m.text.includes("[Answer]") && m.text.includes(": Book")), { what: "the answer to reach the asking Bot" });
      await H.waitFor(async () => (await page.locator(".jb-page .rm-need").count()) === 0, { what: "the card to leave the job page" });
      if ((await H.api("GET", "/api/rooms/cards")).body[mid]) throw new Error("The answered card is still listed");
    } finally { await p.close(); await F.clearCards(); }
  });

  t("jobs", "Working now lists a working job and opens it; a Bot on a plain request has a row too", async ({ newPage }) => {
    const p = await F.newProject("E2E working");
    const w = await H.api("POST", "/api/bots", { name: "Plain worker" });
    try {
      const job = await F.workingJob(p);
      const page = await newPage("desktop");
      await H.openApp(page, "view=waiting");
      const row = page.locator(`.wt-working .wt-job[data-job="${job.id}"]`);
      await row.waitFor({ timeout: 15000 });
      const text = await row.innerText();
      if (!text.includes(job.title) || !text.includes(p.name) || !/\d+ min|<1 min/.test(text)) throw new Error(`The row should have the title, the project and the time: ${text}`);
      // One mount point; only the Boards feature's live strip may fill it (A3).
      if ((await page.locator(".wt-live-tiles").count()) !== 1 || !(await page.locator(".wt-live-tiles").evaluate((el) => [...el.children].every((c) => c.classList.contains("lv-strip"))))) throw new Error("The live tiles extension point should be one container that only the live strip fills");
      // After the box and Needs you, before Earlier today.
      // (On a laptop Working now is in the right column; the order in the page is still Needs you, Working now, Earlier today.)
      const order = await page.evaluate(() => ["wt-deck", "wt-working", "wt-earlier"].map((c) => document.querySelector(`.wt-today .${c}`)).map((e, i, all) => (e && all[i - 1] ? !!(all[i - 1].compareDocumentPosition(e) & Node.DOCUMENT_POSITION_FOLLOWING) : true)));
      if (!order.every(Boolean)) throw new Error(`Working now should sit between Needs you and Earlier today: ${order.join(", ")}`);
      // A Bot working on a plain request (no job) reads "Working on your request".
      await H.sendViaApi(w.body.id, "!sh sleep 6");
      const brow = page.locator(`.wt-working .wt-work[data-watch="${w.body.id}"]`);
      await brow.waitFor({ timeout: 15000 });
      if (!(await brow.innerText()).includes("Working on your request")) throw new Error("A Bot with no job should read Working on your request");
      await H.shot(page, "today-working-now");
      await row.click();
      await page.waitForSelector(".jb-page h1", { timeout: 10000 });
      if ((await page.locator(".jb-page h1").innerText()).trim() !== job.title) throw new Error("The row should open the job");
    } finally {
      await H.sleep(6500); // let the run end before the Bot goes
      await H.api("DELETE", `/api/bots/${w.body.id}`);
      await p.close();
      await F.clearCards();
    }
  });

  t("jobs", "at most six rows, then and N more, which opens the first project", async ({ newPage }) => {
    const p = await F.newProject("E2E many");
    try {
      const titles = Array.from({ length: 8 }, (_, i) => `Many job ${i + 1}`);
      await F.asBot(p.anchor, p.name, ...titles.map((x) => `piece add ${F.q(x)} --owner Do-it-all`));
      await F.asBot(p.doit, p.name, ...titles.map((_, i) => `piece set ${i + 1} --state working`));
      const page = await newPage("desktop");
      await H.openApp(page, "view=waiting");
      await page.locator(".wt-working .wt-job").first().waitFor({ timeout: 15000 });
      const n = await page.locator(".wt-working .wt-work").count();
      if (n !== 6) throw new Error(`Working now should show six rows, showed ${n}`);
      const more = page.locator(".wt-working .wt-more");
      const total = (await H.api("GET", "/api/jobs?status=working")).body.jobs.length + (await page.locator(".wt-working [data-watch]").count());
      if (!(await more.innerText()).includes(`and ${total - 6} more`)) throw new Error(`The tail should say and ${total - 6} more, got ${await more.innerText()}`);
      await more.click();
      await H.waitFor(async () => (await view(page)) === "room", { what: "the first project to open" });
    } finally { await p.close(); await F.clearCards(); }
  });

  t("jobs", "a live update does not replay the entrance of what is already on Today", async ({ newPage }) => {
    const anchor = await H.botByName("Anchor");
    const page = await newPage("desktop");
    await H.openApp(page, "view=waiting");
    await page.waitForSelector(".wt-today");
    await H.sleep(1500);
    await page.evaluate(() => document.body.classList.add("swap")); // inside the entrance window, as just after arriving
    const before = await page.locator(".wt-card").count();
    await H.sendViaApi(anchor.id, `!tool Bash ${JSON.stringify({ command: "git push origin live-update-check" })}`);
    await H.waitFor(async () => (await page.locator(".wt-card").count()) > before, { what: "a new card on Today" });
    const names = await page.evaluate(() => [...document.querySelectorAll(".wt-card")].map((c) => ({ k: c.dataset.k, seen: c.classList.contains("seen"), anim: getComputedStyle(c).animationName })));
    const old = names.filter((x) => x.seen);
    if (old.length < before || old.some((x) => x.anim !== "none")) throw new Error(`Cards already shown should stay still: ${JSON.stringify(names)}`);
    await page.evaluate(() => document.body.classList.remove("swap"));
    // Leave the card the way it was found: deny it.
    const q = (await H.messages(anchor.id)).filter((m) => m.question && m.question.picked == null).pop();
    if (q) await H.api("POST", `/api/bots/${anchor.id}/messages`, { text: "Deny", answer: { messageId: q.id, option: 1 } });
  });

  // The note limit stops a project the same way the budget does (the budget's lowest value is too high for a check): stopReason "notes".
  t("jobs", "face and words agree: a job stopped by a limit never wins over a working one, and alone it is calm and says paused", async ({ newPage }) => {
    const a = await F.newProject("E2E stopped");
    const b = await F.newProject("E2E going");
    try {
      await F.asBot(a.anchor, a.name, `piece add ${F.q("Stuck job")} --owner Do-it-all`);
      await F.asBot(a.doit, a.name, "piece set 1 --state working");
      await F.asBot(b.anchor, b.name, `piece add ${F.q("Going job")} --owner Do-it-all`);
      await F.asBot(b.doit, b.name, "piece set 1 --state working");
      const r = await H.api("PATCH", `/api/rooms/${a.id}`, { noteCap: 1 });
      if (!r.ok) throw new Error(`Lowering the note limit failed: ${r.status} ${JSON.stringify(r.body)}`);
      await H.waitFor(async () => (await H.api("GET", `/api/jobs?project=${a.id}`)).body.jobs.some((j) => j.status === "stopped" && j.stopReason === "notes"), { what: "the first project to stop" });
      const doit = await H.botByName("Do-it-all");
      if (doit.job?.title !== "Going job" || doit.job.status !== "working") throw new Error(`The most urgent job should be the working one: ${JSON.stringify(doit.job)}`);
      const page = await newPage("desktop");
      await H.openApp(page);
      const cell = page.locator(`#bot-list .bot-row[data-id="${doit.id}"]`);
      await H.waitFor(async () => (await page.evaluate((id) => MB.moodOf(MB.bot(id)), doit.id)) === "working", { what: "the face to show working" });
      const line = (await cell.locator(".preview").innerText()).trim();
      if (line !== "Going job") throw new Error(`The cell's line should name the working job, got "${line}"`);
      await H.shot(page, "face-and-words-working");
      // Now the working job's project closes: the stopped job is the only one left. Calm face, and the line says the project is paused.
      await b.close();
      await H.waitFor(async () => (await H.botByName("Do-it-all"))?.job?.stopReason === "notes", { what: "the stopped job to be the only one left" });
      await H.waitFor(async () => (await cell.locator(".preview").innerText().catch(() => "")).trim() === "Sprint paused", { what: "the line Sprint paused" });
      // The line is VISIBLE, not only present: innerText of a hidden element still returns its text. A paused Bot is not a resting cell.
      await cell.locator(".preview").waitFor({ state: "visible", timeout: 5000 });
      const box = await cell.locator(".preview").boundingBox();
      if (!box || box.width < 20 || box.height < 8) throw new Error(`The line Sprint paused should take room on the cell, its box is ${JSON.stringify(box)}`);
      if (/\brest\b/.test(await cell.evaluate((el) => el.className))) throw new Error("A Bot whose project is paused is not a resting cell");
      // The same on a phone.
      const phone = await newPage("phone");
      await H.openApp(phone);
      await phone.evaluate((id) => MB.openBot(id), doit.id); // a phone opens on a chat; its back arrow shows the Bots tab with the wall
      await phone.waitForSelector("#input", { state: "visible" });
      await phone.locator("[data-mobile-back]").first().click();
      const pcell = phone.locator(`#bot-list .bot-row[data-id="${doit.id}"]`);
      await pcell.locator(".preview").waitFor({ state: "visible", timeout: 15000 });
      if ((await pcell.locator(".preview").innerText()).trim() !== "Sprint paused") throw new Error("On a phone the cell should say Sprint paused too");
      const mood = await page.evaluate((id) => MB.moodOf(MB.bot(id)), doit.id);
      if (mood === "fail") throw new Error("A job stopped by a limit must not show the fail face");
      if (await cell.locator(".fw.fail").count()) throw new Error("A job stopped by a limit must not draw the fail face");
      await H.shot(page, "face-and-words-paused");
    } finally { await a.close(); await b.close(); await F.clearCards(); }
  });
};
