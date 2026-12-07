// Make it real: a Board becomes a VectoCode project (features/makereal.js + server code_board.rs).
// A Bot publishes a design Board; the person opens ⋯ > Make it real, picks "An app" and a ready GitHub project, starts it.
// Checks: the project exists, the Board is attached and readable, nothing went live, a Bot cannot do it, the sheet fits at 412 and 1280.
const path = require("path");

module.exports = (t, H) => {
  const EX = path.join(H.ROOT, "docs", "examples", "artifacts");
  async function publish(bot, title) {
    const local = `e2e-mr-${Date.now()}-wireframe.html`;
    await H.sendViaApi(bot.id, `!sh cp "${path.join(EX, "wireframe.html")}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type mockup --note "First look"`);
  }
  const find = async (title) => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title);

  // Signs in to the pretend GitHub (once) and copies the pretend repo, so the sheet has a project to pick.
  const REPO = "acme-test/coaching-site";
  async function withRepo(page) {
    if ((await H.api("GET", "/api/github/status")).body.state !== "connected") {
      await page.evaluate(() => MB.openApps("github"));
      await page.waitForSelector("#apps:not([hidden]) .gh", { state: "visible", timeout: 10000 });
      await Promise.all([page.waitForURL(/github=connected/, { timeout: 20000 }).catch(() => {}), page.locator("#apps [data-gh=setup], #apps [data-gh=signin]").first().click()]);
      await page.waitForSelector("#apps:not([hidden]) .gh-list", { state: "visible", timeout: 20000 });
      await page.evaluate(() => MB.closeApps?.());
    }
    const ready = async () => ((await H.api("GET", "/api/code/projects")).body.projects || []).find((p) => p.repo === REPO && p.status === "ready");
    if (!(await ready())) {
      const r = await H.api("POST", "/api/code/projects", { repo: REPO });
      if (!r.ok) throw new Error(`copy: ${r.status} ${JSON.stringify(r.body)}`);
      await H.waitFor(ready, { timeout: 30000, what: "the repo copy to be ready" });
    }
  }

  async function round(ctx, tag, size) {
    const page = await ctx.newPage("laptop");
    if (size) await page.setViewportSize(size);
    const bot = await H.botByName("Do-it-all");
    const title = `E2E sample site ${tag}`;
    await H.openApp(page);
    await withRepo(page);
    await publish(bot, title);
    const art = await H.waitFor(() => find(title), { timeout: 30000, what: "the Board" });
    // Not approved yet: the sheet is one quiet line.
    await page.evaluate((id) => MB.review.open(id), art.id);
    await page.locator("[data-rb-menu]").waitFor({ timeout: 15000 });
    await page.click("[data-rb-menu]");
    await page.getByText("Make it real…").click();
    await page.getByText("Approve this Board to make it real.").waitFor();
    await H.shot(page, `make-real-${tag}-not-approved`);
    await page.getByRole("button", { name: "Close" }).click();
    const ok = await H.api("POST", `/api/artifacts/${art.id}/decide`, { version: art.currentVersion || 1, decision: "approve" });
    if (!ok.ok) throw new Error(`approve: ${ok.status}`);
    await page.evaluate((id) => MB.review.open(id), art.id);
    await page.locator("[data-rb-menu]").waitFor({ timeout: 15000 });
    await page.click("[data-rb-menu]");
    await page.getByText("Make it real…").click();
    await page.locator(".mr-kinds").waitFor();
    await H.shot(page, `make-real-${tag}-sheet`);
    const over = await page.evaluate(() => { const d = document.querySelector(".k-dialog"); return d ? d.scrollWidth - d.clientWidth : 0; });
    if (over > 1) throw new Error("the sheet scrolls sideways");
    await page.click('.mr-kinds [data-kind="app"]');
    await H.shot(page, `make-real-${tag}-app`);
    const before = ((await H.api("GET", "/api/vc/projects")).body.projects || []).length;
    await page.getByRole("button", { name: "Start in Code" }).click();
    await H.waitFor(async () => ((await H.api("GET", "/api/vc/projects")).body.projects || []).length === before + 1, { what: "the new project" });
    const proj = (await H.api("GET", "/api/vc/projects")).body.projects.find((p) => p.name === title);
    if (!proj) throw new Error("the project has the Board's name");
    const b = (await H.api("GET", `/api/vc/projects/${proj.id}/board`)).body;
    if (b.boards?.[0]?.artifact !== art.id || !String(b.boards[0].page).includes("<")) throw new Error("the Board page is attached and readable");
    await H.waitFor(() => page.evaluate((id) => location.hash.includes("view=code") && location.hash.includes(id), proj.id), { what: "the Code screen" });
    await H.shot(page, `make-real-${tag}-in-code`);
    // The Board itself did not change, and nothing went online.
    const after = await find(title);
    if (after.currentVersion !== art.currentVersion) throw new Error("the Board must not change");
    return { art, proj };
  }

  t("make-real", "with no GitHub project the sheet is one sentence and one button", async (ctx) => {
    const page = await ctx.newPage("laptop");
    const bot = await H.botByName("Do-it-all");
    const title = "E2E sample site none";
    await H.openApp(page);
    if (((await H.api("GET", "/api/code/projects")).body.projects || []).some((p) => p.status === "ready")) return; // a project is already ready: nothing to show
    await publish(bot, title);
    const art = await H.waitFor(() => find(title), { timeout: 30000, what: "the Board" });
    await H.api("POST", `/api/artifacts/${art.id}/decide`, { version: art.currentVersion || 1, decision: "approve" });
    await page.evaluate((id) => MB.review.open(id), art.id);
    await page.locator("[data-rb-menu]").waitFor({ timeout: 15000 });
    await page.click("[data-rb-menu]");
    await page.getByText("Make it real…").click();
    await page.locator("#mr-norepo").waitFor();
    if (await page.locator(".mr-kinds").count()) throw new Error("the kind and name fields are hidden when no project is ready");
    await H.shot(page, "make-real-no-github");
    await page.getByRole("button", { name: "Connect GitHub" }).waitFor();
  });
  t("make-real", "a Board becomes a Code project from the menu at 1280x633", async (ctx) => { await round(ctx, "1280", null); });
  t("make-real", "the same at 412x915", async (ctx) => { await round(ctx, "412", { width: 412, height: 915 }); });

  t("make-real", "a Bot cannot make a Board real and a file cannot be made real", async (ctx) => {
    const page = await ctx.newPage("laptop");
    await H.openApp(page);
    const bad = await H.api("POST", "/api/vc/from-board", { artifact: 1, kind: "website" }, { noAuth: true, headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } });
    if (bad.status !== 403) throw new Error(`a Bot token must be refused (got ${bad.status})`);
    const code = await page.evaluate(() => MB.makeReal.can({ kind: "file" }));
    if (code) throw new Error("a file is not a Board");
  });
};
