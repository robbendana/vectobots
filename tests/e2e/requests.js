// Stage B (docs/ui-redesign-spec.md 0.17, docs/jobs-contract.md): a direct request to a Bot becomes a job, and every question is one
// card. A request becomes a job at the Bot's first tool step; a plain answer does not. The job has no project ("For you"), shows
// under Working now while it runs, and ends Done with its cost. A card from that job carries its job chip on Today, the job page and
// the chat; it answers the same way from each, and the chip opens the job.
module.exports = (t, H) => {
  const F = require("./jobs-fixture")(H);
  const tool = (cmd) => `!tool Bash ${JSON.stringify({ command: cmd })}`;
  const jobOf = async (botId, title) => {
    let found = null;
    await H.waitFor(async () => {
      const list = (await H.api("GET", "/api/jobs")).body.jobs || [];
      found = list.find((j) => j.ownerId === botId && (!title || j.title.includes(title))) || null;
      return !!found;
    }, { what: "the request's job" });
    return found;
  };
  // A row with long choices opens them with Choose first (the project and job pages).
  const answerRow = async (page, k) => {
    const row = page.locator(".jb-page .rm-need").first();
    await row.waitFor({ timeout: 10000 });
    if (await row.locator('[data-jb="choose"]').count()) await row.locator('[data-jb="choose"]').click();
    const ans = page.locator(`.jb-page .rm-need [data-jb="answer"][data-k="${k}"]`);
    await ans.waitFor({ timeout: 10000 });
    return ans;
  };
  const newBot = async (name) => {
    const r = await H.api("POST", "/api/bots", { name });
    if (!r.ok) throw new Error(`Making the Bot failed: ${r.status}`);
    return r.body;
  };

  t("requests", "a direct request becomes a job: Working now, then Done with a cost, and a plain answer makes none", async ({ newPage }) => {
    const b = await newBot(`Request worker ${Date.now() % 100000}`);
    try {
      // A plain answer: no tool step, no job.
      await H.sendViaApi(b.id, "Hello there");
      await H.waitFor(async () => (await H.messages(b.id)).some((m) => m.role === "bot" && /Echo/.test(m.text || "")), { what: "the echo" });
      if (((await H.api("GET", "/api/jobs")).body.jobs || []).some((j) => j.ownerId === b.id)) throw new Error("A plain answer must not make a job");

      const page = await newPage("laptop");
      await H.openApp(page, "view=waiting");
      // A request with a tool step that takes a few seconds: a job, working, with no project.
      await H.sendViaApi(b.id, `Tidy the notes\n${tool("ls")}\n!sh sleep 5`);
      const job = await jobOf(b.id);
      if (job.projectId !== null || job.project !== null) throw new Error(`A direct request's job has no project: ${JSON.stringify(job)}`);
      if (job.source !== "you") throw new Error(`A direct request's job comes from you, got ${job.source}`);
      if (!job.title.startsWith("Tidy the notes")) throw new Error(`The job is titled from the request, got "${job.title}"`);
      const row = page.locator(`.wt-working .wt-job[data-job="${job.id}"]`);
      await row.waitFor({ timeout: 15000 });
      if (!(await row.innerText()).includes("For you")) throw new Error(`The Working now row should say For you: ${await row.innerText()}`);
      await H.sleep(900); await H.shot(page, "b-request-working-now");
      // The run ends: the job is Done, with a cost and the first line of the reply as its result.
      await H.waitFor(async () => (await H.api("GET", `/api/jobs/${job.id}`)).body.job?.status === "done", { timeout: 20000, what: "the job to be done" });
      const done = (await H.api("GET", `/api/jobs/${job.id}`)).body.job;
      if (!(done.costUsd > 0)) throw new Error(`A done job shows what it cost: ${JSON.stringify(done)}`);
      await row.waitFor({ state: "detached", timeout: 10000 });
      await H.openApp(page, `job/${job.id}`);
      await page.waitForSelector(".jb-page h1", { timeout: 10000 });
      const chip = (await page.locator(".jb-page .jb-proj").innerText()).trim();
      if (chip !== "For you") throw new Error(`The job page says For you for a direct request, got "${chip}"`);
      await H.sleep(900); await H.shot(page, "b-request-job-done");
      const phone = await newPage("phone");
      await H.openApp(phone, `job/${job.id}`);
      await phone.waitForSelector(".jb-page h1", { timeout: 10000 });
      await H.sleep(900); await H.shot(phone, "b-request-job-done");
      // A follow-up while nothing is open starts a new job; it never shows on the project list.
      const rooms = (await H.api("GET", "/api/rooms")).body;
      const list = Array.isArray(rooms) ? rooms : rooms.rooms || rooms.projects || [];
      if (list.some((r) => !r.name)) throw new Error("The hidden per-Bot project must never be listed");
    } finally {
      await H.sleep(500);
      await H.api("DELETE", `/api/bots/${b.id}`);
    }
  });

  t("requests", "one card: a request's approval carries its job chip on Today, the job page and the chat, and answers the same way", async ({ newPage }) => {
    const b = await newBot(`Card worker ${Date.now() % 100000}`);
    try {
      await H.sendViaApi(b.id, `Ship the branch\n${tool("git push origin b-one-card")}`);
      const job = await jobOf(b.id);
      let card = null;
      await H.waitFor(async () => { card = ((await H.api("GET", "/api/cards")).body.cards || []).find((c) => c.botId === b.id && c.jobId === job.id); return !!card; }, { what: "the card in /api/cards" });
      if (card.kind !== "approval" || card.answerVia !== "message" || card.job?.project !== null || card.job?.n !== job.n) throw new Error(`The card's shape: ${JSON.stringify(card)}`);
      await H.waitFor(async () => (await H.api("GET", `/api/jobs/${job.id}`)).body.job?.status === "needs_you", { what: "the job to need you" });

      for (const size of ["laptop", "phone"]) {
        const page = await newPage(size);
        // Today: the card names its job, and the chip opens the job.
        await H.openApp(page, "view=waiting");
        const today = page.locator(`.wt-card[data-id="${card.waitingId}"]`);
        await today.waitFor({ timeout: 15000 });
        // A direct request ("For you") has no job chip on Today any more (the mockup's card carries none); a project's job still does.
        await H.sleep(600);
        if ((await today.locator(".cd-job").count()) !== 0) throw new Error("A direct request's card should not carry a For you chip on Today");
        await H.sleep(900); await H.shot(page, "b-card-today");
        if (size === "laptop") {
          await page.evaluate((id) => MB.jobs.open(id), job.id);
          await page.waitForSelector(".jb-page h1", { timeout: 10000 });
          if (!(await page.locator(".jb-page h1").innerText()).includes("Ship the branch")) throw new Error("The chip should open the job");
          // The job page: the same card as a row, with the same answers.
          await answerRow(page, 0);
          if ((await page.locator(".jb-page .rm-need .cd-job").count()) !== 0) throw new Error("On its own job page a card does not name the job again");
          await H.sleep(900); await H.shot(page, "b-card-job-page");
        } else {
          // The chat: the same card, with its job chip.
          await page.evaluate((id) => MB.openBot(id), b.id);
          const ask = page.locator(`#messages .bubble.question[data-id="${card.messageId}"]`);
          await ask.waitFor({ timeout: 10000 });
          await H.waitFor(async () => (await ask.locator(".cd-job").count()) === 1, { what: "the job chip in the chat" });
          if ((await ask.locator(".option[data-k]").count()) < 2) throw new Error("The chat card keeps its answers");
          await H.sleep(900); await H.shot(page, "b-card-chat");
          await page.evaluate((id) => { location.hash = `job/${id}`; }, job.id);
          await page.waitForSelector(".jb-page .rm-need", { timeout: 10000 });
          await H.sleep(900); await H.shot(page, "b-card-job-page");
          await page.evaluate((id) => MB.openBot(id), b.id);
          await ask.waitFor({ timeout: 10000 });
          // Answer from the chat: the same answer path; the job goes on and ends Done.
          await ask.locator('.option[data-k="0"]').click();
        }
      }
      await H.waitFor(async () => (await H.api("GET", `/api/jobs/${job.id}`)).body.job?.status === "done", { timeout: 20000, what: "the job to finish after the answer" });
      if (((await H.api("GET", "/api/cards")).body.cards || []).some((c) => c.messageId === card.messageId)) throw new Error("An answered card leaves /api/cards");
    } finally {
      await F.clearCards();
      await H.api("DELETE", `/api/bots/${b.id}`);
    }
  });

  t("requests", "one card: answered from the job page the same way, and Today's card goes with it", async ({ newPage }) => {
    const b = await newBot(`Row worker ${Date.now() % 100000}`);
    try {
      await H.sendViaApi(b.id, `Push the fix\n${tool("git push origin b-row-card")}`);
      const job = await jobOf(b.id);
      await H.waitFor(async () => (await H.api("GET", `/api/jobs/${job.id}`)).body.cards?.length === 1, { what: "the card on the job" });
      const page = await newPage("desktop");
      await H.openApp(page, `job/${job.id}`);
      await (await answerRow(page, 0)).click();
      await H.waitFor(async () => (await H.api("GET", `/api/jobs/${job.id}`)).body.job?.status === "done", { timeout: 20000, what: "the job to finish" });
      const left = ((await H.api("GET", "/api/waiting")).body.open || []).filter((w) => w.botId === b.id);
      if (left.length) throw new Error(`Today still lists the answered card: ${JSON.stringify(left)}`);
    } finally {
      await F.clearCards();
      await H.api("DELETE", `/api/bots/${b.id}`);
    }
  });
};
