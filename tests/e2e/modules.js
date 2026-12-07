// Deeper checks for individual modules. Each skips with a clear note until the module is merged.
const { spawn } = require("child_process");

module.exports = (t, H) => {
  const doitall = () => H.botByName("Do-it-all");
  const helpHas = async (word) => H.botctl((await doitall()).id, "help").out.toLowerCase().includes(word);
  const findView = async (page, re) => (await H.registry(page)).views.find((v) => re.test(H.norm(v.title)) || re.test(v.id));

  t("modules", "Waiting on you: badge rises with a new approval", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const view = await findView(page, /waiting/);
    if (!view) H.skip("waiting: module not merged yet");
    const bot = await H.openChat(page, "Do-it-all");
    // The badge counts every open item, and so a notice from the machine too. A test machine with a small disk raises "Disk space is low"
    // about a minute after the server starts; when that landed during this check the badge could not come back to where it began
    // (seen Nov 17 2026: the approval was answered, the badge stayed one up). Count the badge without such notices.
    const notices = async () => ((await H.api("GET", "/api/waiting")).body?.open || []).filter((i) => i.kind === "alert").length;
    const shown = () => page.evaluate((id) => Number(document.querySelector(`#mb-nav [data-view="${id}"] .mb-nav-badge`)?.textContent) || 0, view.id);
    const badge = async () => { const n = await notices(); return (await shown()) - n; };
    const before = await badge();
    await H.sendViaApi(bot.id, `!tool Bash ${JSON.stringify({ command: "git push origin badge-check" })}`);
    await H.waitFor(async () => (await badge()) > before, { timeout: 15000, what: "the waiting badge to go up" });
    await H.openApp(page, `view=${view.id}`);
    await H.waitFor(async () => /git push origin badge-check/.test(await page.locator("#view-body").textContent()), { what: "the approval row on the waiting page" }); // the command sits in the closed Show details fold
    await H.shot(page, "modules-waiting-row");
    await H.openChat(page, "Do-it-all");
    await page.locator("#messages .bubble.question").last().locator('.option[data-k="1"]').click();
    await H.waitFor(async () => (await badge()) <= before, { timeout: 15000, what: "the badge to go back down" });
  });

  t("modules", "Draft card: Send, Edit and Discard", async ({ newPage }) => {
    if (!(await helpHas("draft"))) H.skip("drafts: module not merged yet");
    const page = await newPage("desktop");
    await H.openApp(page);
    const bot = await H.openChat(page, "Do-it-all");
    const child = spawn(H.ROOT + "/target/debug/botctl",
      ["draft", "email", "--to", "lena@example.com", "--subject", "E2E check", "--body", "Hello from the e2e test."],
      { env: { ...process.env, BOT_API: H.BASE, BOT_TOKEN: "dev-bot-token-0123456789", BOT_ID: bot.id }, stdio: "ignore" });
    try {
      const card = page.locator("#messages .bubble.question", { hasText: "E2E check" }).last();
      await card.waitFor({ timeout: 15000 });
      for (const label of ["Send", "Edit", "Discard"]) {
        if (!(await card.getByRole("button", { name: label, exact: false }).count())) throw new Error(`Draft card has no ${label} button`);
      }
      await H.shot(page, "modules-draft-card");
      await card.getByRole("button", { name: "Discard" }).first().click();
      // Discard asks first, in the app's own dialog (never the browser's).
      await page.locator(".k-dialog", { hasText: "Discard this draft?" }).locator("[data-a]", { hasText: "Discard" }).click();
      await H.waitFor(async () => /discarded/i.test(await page.locator("#messages").innerText()), { what: "the card to say Discarded" });
    } finally { child.kill(); }
  });

  t("modules", "Memory: botctl remember shows on the Memory page", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const view = await findView(page, /memory/);
    if (!view) H.skip("memory: module not merged yet");
    if (!(await helpHas("remember"))) H.skip("memory: botctl remember not merged yet");
    const bot = await doitall();
    const line = `E2E likes tea ${Date.now().toString(36)}`; // letters, not a long run of digits: Memory refuses anything that looks like a card number
    const r = H.botctl(bot.id, "remember", line);
    if (r.code !== 0) throw new Error(`botctl remember failed: ${r.out}`);
    await H.openApp(page, `view=${view.id}`);
    // A plain remember goes to the Bot's own profile, so open its tab.
    await page.locator("#view-body").getByRole("tab", { name: bot.name, exact: true }).first().click();
    await H.waitFor(async () => (await page.locator("#view-body").innerText()).includes(line), { timeout: 10000, what: "the remembered line on the Memory page" });
    await H.shot(page, "modules-memory-line");
  });

  t("modules", "Webhook: wrong key gets 401", async () => {
    if (!(await helpHas("trigger"))) H.skip("triggers: module not merged yet");
    const bot = await doitall();
    const added = H.botctl(bot.id, "routine", "add", "e2e webhook check", "@never", "Say hi.");
    if (added.code !== 0) throw new Error(`routine add failed: ${added.out}`);
    const routine = ((await H.api("GET", `/api/bots/${bot.id}/routines`)).body || []).find((r) => r.name === "e2e webhook check");
    if (!routine) throw new Error("routine not created");
    let triggerId;
    try {
      const out = H.botctl(bot.id, "trigger", "add", routine.id, "webhook");
      if (out.code !== 0) throw new Error(`trigger add failed: ${out.out}`);
      triggerId = out.out.match(/\/hooks\/([\w-]+)/)?.[1];
      if (!triggerId) throw new Error("No hook URL in the trigger add output");
      const secret = out.out.match(/(?:secret|key)\W+([A-Za-z0-9_-]{16,})/i)?.[1];
      const post = (key) => H.api("POST", `/hooks/${triggerId}`, { hello: "world" }, { noAuth: true, headers: key ? { "X-MegaBots-Key": key } : {} });
      if ((await post("wrong-key-wrong-key")).status !== 401) throw new Error("A wrong key should get 401");
      if ((await post(null)).status !== 401) throw new Error("A missing key should get 401");
      if (secret) {
        const good = await post(secret);
        if (good.status >= 300) throw new Error(`The right key should be accepted, got ${good.status}`);
      }
    } finally {
      if (triggerId) H.botctl(bot.id, "trigger", "rm", triggerId);
      H.botctl(bot.id, "routine", "rm", routine.id);
    }
  });
  t("modules", "Anchor creates a Bot with its own soul and memory", async ({ newPage }) => {
    if (!(await helpHas("bot create"))) H.skip("lanes: module not merged yet");
    const fs = require("fs"), os = require("os"), path = require("path");
    const anchor = await H.botByName("Anchor");
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "e2e-soul-"));
    const name = `Muse${Date.now() % 100000}`;
    fs.writeFileSync(path.join(dir, "SOUL.md"), `# ${name}\nWarm, curious writer. Short sentences.\n`);
    fs.writeFileSync(path.join(dir, "MEMORY.md"), "- Rob writes in English and Spanish.\n");
    const page = await newPage("desktop");
    await H.openApp(page);
    await H.openChat(page, "Anchor");
    const child = spawn(H.ROOT + "/target/debug/botctl",
      ["bot", "create", name, "--title", "Writer", "--owns", "Posts and newsletters", "--soul-file", path.join(dir, "SOUL.md"), "--memory-file", path.join(dir, "MEMORY.md")],
      { env: { ...process.env, BOT_API: H.BASE, BOT_TOKEN: "dev-bot-token-0123456789", BOT_ID: anchor.id }, stdio: "ignore" });
    try {
      const card = page.locator("#messages .tm-bot", { hasText: name }).last();
      await card.waitFor({ timeout: 15000 });
      await H.shot(page, "modules-create-bot-card");
      await card.locator(".tm-go").click(); // the drafted-Bot card: "Create Bot"
      await H.waitFor(async () => !!(await H.botByName(name)), { timeout: 15000, what: `the new Bot ${name}` });
      const nb = await H.botByName(name);
      const soul = await H.api("GET", `/api/bots/${nb.id}/soul`);
      if (!JSON.stringify(soul.body).includes("Warm, curious writer")) throw new Error("The new Bot's soul wasn't saved");
      await H.waitFor(async () => (await page.locator("#bot-list").innerText()).includes(name), { what: "the new Bot in the sidebar" });
    } finally { child.kill(); fs.rmSync(dir, { recursive: true, force: true }); }
  });
};
