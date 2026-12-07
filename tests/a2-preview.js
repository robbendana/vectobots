// A2 preview: makes a project with jobs, a chat with the lead, a checklist and a cost, then takes pictures of the
// project chat, the job page and Today at the laptop (1280 x 633, scale 1.5) and phone (390 x 844) sizes.
// Needs a dev server (scripts/dev-server.sh). Usage: E2E_PORT=3131 E2E_SHOTS=<dir> node tests/a2-preview.js
const { chromium } = require("playwright");
const H = require("./e2e/helpers");
const F = require("./e2e/jobs-fixture")(H);

(async () => {
  const p = await F.newProject("Course launch", { budgetUsd: 5 });
  await F.asBot(p.anchor, p.name, `piece add ${F.q("Write the welcome email")} --owner Do-it-all`, `piece add ${F.q("Pick the launch date")} --owner Anchor`, `piece add ${F.q("Draft the sales page")} --owner Do-it-all`);
  await F.asBot(p.doit, p.name, "piece set 1 --state working", `check --job 1 add ${F.q("Outline the three points")}`, `check --job 1 add ${F.q("Write the first draft")}`, `check --job 1 add ${F.q("Check the links")}`, "check --job 1 done 1");
  const told = await H.api("POST", `/api/rooms/${p.id}/tell`, { text: "How is the welcome email going? I want it out before Friday." });
  if (!told.ok) throw new Error(`tell failed: ${JSON.stringify(told.body)}`);
  const noteId = told.body.id ?? told.body.noteId;
  await H.sleep(1500);
  await F.asBot(p.anchor, p.name, `note --to owner --type answer --re ${noteId} --text ${F.q("It is on track. Do-it-all has the outline done and is writing the draft now. It will be ready for you to review on Thursday, so Friday works.")}`);
  const jobs = await p.jobs();
  const job = jobs.find((j) => j.n === 1);
  const browser = await chromium.launch();
  const out = process.env.E2E_SHOTS || ".";
  for (const [size, vp, scale] of [["laptop", { width: 1280, height: 633 }, 1.5], ["phone", { width: 390, height: 844 }, 2]]) {
    const ctx = await browser.newContext({ viewport: vp, deviceScaleFactor: scale, httpCredentials: { username: "x", password: "dev" } });
    const page = await ctx.newPage();
    await H.openApp(page);
    await page.evaluate((id) => MB.rooms.open(id), p.id);
    await page.click('[data-rm="sub"][data-sub="chat"]');
    await page.waitForSelector(".rm-log .rm-crow.lead", { timeout: 15000 });
    await H.sleep(600);
    await page.screenshot({ path: `${out}/a2-project-chat-${size}.png` });
    await page.evaluate((id) => MB.jobs.open(id), job.id);
    await page.waitForSelector(".jb-checks", { timeout: 15000 });
    await H.sleep(400);
    await page.screenshot({ path: `${out}/a2-job-${size}.png` });
    await ctx.close();
  }
  await browser.close();
  console.log("ok", p.id, job.id);
})().catch((e) => { console.error(e); process.exit(1); });
