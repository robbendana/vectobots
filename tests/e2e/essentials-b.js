// The stage B rows of the essentials check (docs/ui-redesign-spec.md 0.23). essentials.js requires this file for its B rows; each function
// opens its row by clicks, the way a person would, at whatever size the page has (the check runs it at both sizes). Each makes its own
// request to its own Bot, so a row never depends on what another row answered.
module.exports = (H) => {
  const tool = (cmd) => `!tool Bash ${JSON.stringify({ command: cmd })}`;
  const newBot = async (label) => {
    const r = await H.api("POST", "/api/bots", { name: `${label} ${Date.now() % 100000}` });
    if (!r.ok) throw new Error(`Could not make a Bot for the check: ${r.status}`);
    return r.body;
  };
  const jobOf = async (botId) => {
    let job = null;
    await H.waitFor(async () => { job = ((await H.api("GET", "/api/jobs")).body.jobs || []).find((j) => j.ownerId === botId) || null; return !!job; }, { what: "the request's job" });
    return job;
  };
  const cardOf = async (jobId) => {
    let card = null;
    await H.waitFor(async () => { card = ((await H.api("GET", "/api/cards")).body.cards || []).find((c) => c.jobId === jobId) || null; return !!card; }, { what: "the request's card" });
    return card;
  };
  // A request whose job waits on an approval card.
  async function asking(label, branch) {
    const b = await newBot(label);
    await H.sendViaApi(b.id, `${label}\n${tool(`git push origin ${branch}`)}`);
    const job = await jobOf(b.id);
    const card = await cardOf(job.id);
    return { b, job, card };
  }

  // "Requests become jobs": ask a Bot for work; it shows under Working now as For you; the row opens the job, which ends Done with its cost.
  async function requests(r) {
    const { page } = r;
    const b = await newBot("Essentials request");
    await H.sendViaApi(b.id, `Tidy the essentials notes\n${tool("ls")}\n!sh sleep 6`);
    const job = await jobOf(b.id);
    await r.toToday();
    const row = await r.need("the request's row under Working now", page.locator(`.wt-working .wt-job[data-job="${job.id}"]`), { timeout: 15000 });
    await r.text("For you on the Working now row", row.locator(".wt-jchip"), /^For you$/);
    await row.click();
    await page.locator(".jb-page h1").waitFor({ state: "visible", timeout: 10000 });
    await r.text("For you on the job page", page.locator(".jb-page .jb-proj"), /^For you$/);
    await H.waitFor(async () => /Done/.test(await page.locator(".jb-page .jb-chips").innerText().catch(() => "")), { timeout: 20000, what: "the job page to say Done" });
    await r.need("the job's cost", page.locator(".jb-page .jb-cost"), { timeout: 10000 });
  }

  // "One card for every question": the same card on Today, the job page and the chat, each naming its job; the name opens the job.
  async function oneCard(r) {
    const { page } = r;
    const { b, card } = await asking("Essentials card", `essentials-card-${r.size}`);
    await r.toToday();
    const today = await r.need("the card on Today", page.locator(`.wt-card[data-id="${card.waitingId}"]`), { timeout: 15000 });
    await r.need("Approve on the Today card", today.locator('[data-answer="0"]'));
    // A compact card (not the first) shows its chips once it is tapped open, as a person would.
    if (await today.evaluate((el) => el.classList.contains("cmp"))) await (await r.need("the card's title", today.locator("h3"))).click();
    const chip = await r.need("the job's name on the Today card", today.locator(".cd-job"));
    await r.text("the job's name on the Today card", chip, /^For you$/);
    await chip.click();
    await page.locator(".jb-page h1").waitFor({ state: "visible", timeout: 10000 });
    const row = await r.need("the card on the job page", page.locator(".jb-page .rm-need"));
    await r.need("the card's answer on the job page", row.locator('[data-jb="answer"], [data-jb="choose"]'));
    await r.openChat(b.name);
    const ask = await r.need("the card in the chat", page.locator(`#messages .bubble.question[data-id="${card.messageId}"]`), { timeout: 10000 });
    await r.need("the job's name in the chat", ask.locator(".cd-job"), { timeout: 10000 });
    await r.need("Approve in the chat", ask.locator('.option[data-k="0"]'));
    // Leave nothing open for the checks after this one.
    await H.api("POST", `/api/bots/${b.id}/messages`, { text: card.options[0], answer: { messageId: card.messageId, option: 0 } });
  }

  // "An answer in one place answers the card everywhere": approve on Today; the card leaves Today and the chat, and the job goes on to Done.
  async function answerOnce(r) {
    const { page } = r;
    const { b, job, card } = await asking("Essentials answer", `essentials-answer-${r.size}`);
    await r.toToday();
    const today = await r.need("the card on Today", page.locator(`.wt-card[data-id="${card.waitingId}"]`), { timeout: 15000 });
    await (await r.need("Approve on the Today card", today.locator('[data-answer="0"]'))).click();
    await H.waitFor(async () => (await page.locator(`.wt-card[data-id="${card.waitingId}"]:not(.answered)`).count()) === 0, { timeout: 10000, what: "the card to leave Today" });
    await H.waitFor(async () => (await H.api("GET", `/api/jobs/${job.id}`)).body.job?.status === "done", { timeout: 20000, what: "the job to go on to Done" });
    await r.openChat(b.name);
    // An answered approval folds into the run's steps: the chat no longer asks.
    await H.waitFor(async () => (await page.locator(`#messages .bubble.question[data-id="${card.messageId}"]:not(.done):visible`).count()) === 0, { timeout: 10000, what: "the chat to stop asking" });
    await r.need("the chat's box (the Bot's chat is open)", page.locator("#input"));
    const left = ((await H.api("GET", "/api/cards")).body.cards || []).filter((c) => c.messageId === card.messageId);
    if (left.length) throw new Error("the answered card is still listed as open");
  }

  return { requests, oneCard, answerOnce };
};
