// The A2 rows of the essentials check (docs/ui-redesign-spec.md 0.23). essentials.js requires this file for its two A2 rows; each
// function opens its row by clicks, the way a person would, at whatever size the page has (the check runs it at both sizes).
module.exports = (H) => {
  const F = require("./jobs-fixture")(H);
  // "More AI providers per Bot": New Bot ("Make one by hand") and About this Bot, "Runs on", both offer a choice of AI.
  async function providers(r) {
    const { page } = r;
    // Design strategy decision 10 (approved Nov 17): the AI is chosen on cards, not in a select. More than one card is offered
    // (the ones not set up say so); the select stays in the page, hidden, in step with the cards.
    const many = async (label, cards) => {
      const n = await cards.count();
      if (n < 2) throw new Error(`${label} offers ${n} AI to choose from; it should offer more than one (the ones not set up show as such)`);
    };
    await r.toBots();
    await (await r.need("New", page.locator("#new-btn"))).click(); await page.getByRole("menuitem", { name: "New Bot", exact: true }).click(); // the plus opens a menu; New Bot is one row
    await H.newBotByHand(page);
    await r.need("The AI cards in New Bot", page.locator("#nb-ai .aic").first());
    await many("Runs on in New Bot", page.locator("#nb-ai .aic"));
    await (await r.need("Close New Bot", page.locator("#nb-close"))).click();
    await page.locator("#nb-form").waitFor({ state: "hidden", timeout: 8000 });
    await r.openAbout("Do-it-all");
    await H.openFold(page, "runs");
    await r.need("The AI cards in About this Bot", page.locator("#d-ai .aic").first());
    await many("Runs on in About this Bot", page.locator("#d-ai .aic"));
    await r.closeAbout();
  }

  // "The 30-day view of spending": Costs shows Last 30 days, a line of spend per day, beside the plan limits when they are known.
  async function days(r) {
    const { page } = r;
    await r.toCosts();
    const card = await r.need("Last 30 days", page.locator(".wd-days"), { timeout: 15000 });
    await r.text("Last 30 days", card.locator(".wd-uname"), /^Last 30 days$/);
    const spark = await r.need("the line of spend per day", card.locator(".wd-spark"));
    const label = (await spark.getAttribute("aria-label")) || "";
    if (!/^Spend per day for the last 30 days: \$/.test(label)) throw new Error(`the 30-day line does not say what it shows ("${label}")`);
  }

  // Opens the seeded project from the left column, as a person would.
  async function openProject(r) {
    const { page } = r;
    const { proj } = r.shared;
    await r.toBots();
    const row = page.locator("#rm-side button, #rm-side .rm-cell", { hasText: proj.name });
    await (await r.need(`the project ${proj.name} in the left column`, row)).click();
    await page.locator(".rm-page").waitFor({ state: "visible", timeout: 15000 });
  }

  // "Projects: the chat with the lead, Jobs, Decisions and Notes".
  async function projectChat(r) {
    const { page } = r;
    await openProject(r);
    await r.need("the box to write to the lead", page.locator('.rm-tell textarea[data-keep="tell"]'));
    await r.need("the send button (project chat)", page.locator('.rm-tell [type="submit"]'));
    for (const [part, label] of [["jobs", "All jobs"], ["decisions", "Decided without you"], ["notes", "Notes between Bots"]]) {
      await H.projectPart(page, part);
      await r.need(`the ${label} list`, page.locator(".rm-subbar b", { hasText: label }));
    }
    await H.projectPart(page, "jobs");
    await r.need("the seeded job in Jobs", page.locator(".rm-job", { hasText: r.shared.job.title }));
  }

  // "Job statuses, checklist, cost and runs, Stop and Resume": the seeded job is working, so Stop shows; Stop then Resume.
  async function jobPage(r) {
    const { page } = r;
    const { proj, doit, job } = r.shared;
    // A checklist shows once the job has one: the Bot doing the job writes it, as a Bot does.
    const d = (await H.api("GET", `/api/jobs/${job.id}`)).body;
    if (!(d.job?.checklist || d.checklist || []).length) await F.asBot(doit, proj.name, `check --job 1 add ${F.q("Read the brief")}`, `check --job 1 add ${F.q("Write the note")}`, "check --job 1 done 1");
    await openProject(r);
    await H.projectPart(page, "jobs");
    await (await r.need("the job's row", page.locator(".rm-job", { hasText: r.shared.job.title }))).click();
    await page.locator(".jb-page h1").waitFor({ state: "visible", timeout: 15000 });
    await r.need("the job's status", page.locator(".jb-chips .rm-chip").first());
    await r.need("cost and runs", page.locator(".jb-cost"));
    await r.need("the checklist", page.locator(".jb-checks"));
    await (await r.need("Stop", page.locator('[data-jb="stop"]'))).click();
    await (await r.need("Resume", page.locator('[data-jb="resume"]'), { timeout: 15000 })).click();
    await r.need("Stop again, after Resume", page.locator('[data-jb="stop"]'), { timeout: 15000 });
  }

  // "Plan limits (usage meter)": a sign-in that reported its plan use shows a card with a bar per window on Costs.
  async function planLimits(r) {
    const { page } = r;
    const has = async () => ((await H.api("GET", "/api/limits")).body.accounts || []).length > 0;
    if (!(await has())) {
      // The fake AI reports plan use the way Claude Code does when a message asks it to (a subscription sign-in).
      await H.sendViaApi(r.shared.doit.id, "!limits 0.42 0.83");
      await H.waitFor(has, { timeout: 15000, what: "a plan-use reading" });
    }
    await r.toCosts();
    // Design strategy decision 1: the plan's reading is a tile under This month (percent, block meter, reset and 5-hour line).
    const card = await r.need("the plan tile", page.locator(".wd-plan:not(.none)"), { timeout: 15000 });
    await r.need("the plan's block meter", card.locator(".wd-meter.plan"));
    await r.text("the plan's week in percent", card.locator(".wd-pct"), /^\d+%$|^Used up$/);
    await r.text("the other window of the plan", card.locator(".wd-pline"), /5-hour window \d+% used, resets/);
  }

  // "Build my team: ask, edit, Approve or Deny": the New sprint window has its door. Nothing is sent, so no card is made here;
  // asking, editing, Approve and Deny are run end to end by the a2 checks.
  async function buildTeam(r) {
    const { page } = r;
    await r.toBots();
    await r.toBots();
    await (await r.need("New sprint", page.getByRole("button", { name: "New sprint" }).first())).click();
    await r.need("Pick the team (new project)", page.locator("#rm-team"));
    await page.keyboard.press("Escape");
    r.presence("Build my team: the doors are opened and filled, not sent; asking, editing, Approve and Deny run end to end in the a2 checks");
  }

  return { providers, days, projectChat, jobPage, planLimits, buildTeam };
};
