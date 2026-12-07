const { vcTab, hoodPick } = require("../vc-pick");
// The Code screen (features/code.js): the project list, New project, the Team column with six roles (drag, Choose, the Builder rule, Looks good),
// the Team chat, the right pane, titled Project (Artifacts, Decide, Changes, Preview, Setup, Deploy) and the phone's one-pane switch.
// The /api/vc routes do not need to exist: every check answers them with tests/fixtures/vc-mock.js.
const vcMock = require("../fixtures/vc-mock");

module.exports = (t, H) => {
  async function openCode(ctx, size, opts = {}) {
    const page = await ctx.newPage(size, { serviceWorkers: "block" }); // the pretend routes must see every request, so no service worker
    await H.openApp(page);
    const bots = await page.evaluate(() => MB.bots().filter((b) => !b.hidden).slice(0, 5).map((b) => ({ id: b.id, name: b.name, color: b.color, shape: b.shape })));
    if (bots.length < 5) { for (let i = 0; bots.length < 5; i++) bots.push({ ...bots[i % Math.max(1, bots.length)] }); }
    const mock = await vcMock.install(page, { bots, ...opts });
    await page.evaluate(() => MB.openView("code"));
    return { page, mock, bots };
  }
  const openProject = async (page) => {
    await page.locator('[data-vc="open"][data-id="p1"]').click();
    await page.locator(".vx-role").first().waitFor({ state: "attached", timeout: 8000 });
  };
  const noSideways = async (page, what) => {
    const over = await page.evaluate(() => [...document.querySelectorAll(".vx-pagein, .vx-team, .vx-tbody, .vx-chat, .vx-scroll, .vx-abody, .vx-top, .vx-steps")].filter((e) => e.scrollWidth - e.clientWidth > 1).map((e) => e.className));
    if (over.length) throw new Error(`${what}: scrolls sideways: ${over.join(", ")}`);
  };

  t("code", "the shell: the Code view opens, the strip is thin while it is open and the person's own choice comes back", async (ctx) => {
    const { page } = await openCode(ctx, "laptop");
    await page.locator(".vx-page").waitFor({ timeout: 8000 });
    await page.waitForFunction(() => document.querySelector(".app").classList.contains("rail"), null, { timeout: 4000 });
    if (await page.evaluate(() => MB.menuThin())) throw new Error("the stored choice must not change");
    await page.click("#menu-pin"); // opens the strip for this visit only
    await page.waitForFunction(() => !document.querySelector(".app").classList.contains("rail"));
    if (await page.evaluate(() => MB.menuThin())) throw new Error("opening the strip in Code must not be saved");
    await page.evaluate(() => MB.openView("waiting"));
    await page.waitForFunction(() => !document.querySelector(".app").classList.contains("rail"), null, { timeout: 4000 }); // the person's choice (open) is back
    await page.closeAll();
  });

  t("code", "project list, empty and error states, and New project with a repo picker", async (ctx) => {
    let r = await openCode(ctx, "laptop", { projects: "none" });
    await r.page.locator(".vx-state", { hasText: "No projects yet" }).waitFor({ timeout: 8000 });
    await r.page.closeAll();
    r = await openCode(ctx, "laptop", { projects: "error" });
    await r.page.locator(".vx-error", { hasText: "Could not load" }).waitFor({ timeout: 8000 });
    r.page.errors.length = 0; // the 500 is the point of this state
    await r.page.closeAll();
    r = await openCode(ctx, "laptop");
    const { page, mock } = r;
    await page.locator(".vx-prow").first().waitFor({ timeout: 8000 });
    if ((await page.locator(".vx-prow").count()) !== 2) throw new Error("two projects expected");
    await page.click('[data-vc="new"]');
    await page.locator("#vx-newname").waitFor();
    await page.locator('[data-vc="repo"][data-repo="acme-test/blog"]').waitFor();
    await page.click("#vx-create");
    await page.locator(".vx-err", { hasText: "Give the project a name" }).waitFor();
    await page.fill("#vx-newname", "Blog helper");
    await page.click('[data-vc="repo"][data-repo="acme-test/blog"]');
    await page.click("#vx-create");
    await H.waitFor(() => mock.calls.find((c) => c[0] === "POST" && c[1] === "projects"), { what: "the create call" });
    const body = mock.calls.find((c) => c[0] === "POST" && c[1] === "projects")[2];
    if (body.name !== "Blog helper" || body.repo !== "acme-test/blog") throw new Error(`wrong body ${JSON.stringify(body)}`);
    await page.locator(".vx-role").first().waitFor({ state: "attached", timeout: 8000 });
    await page.closeAll();
  });

  t("code", "team: six roles, Choose menu, drag a Bot onto a job, the Builder rule in plain red words, Auto-fill and Looks good", async (ctx) => {
    const { page, mock, bots } = await openCode(ctx, "laptop");
    await openProject(page);
    if ((await page.locator(".vx-role").count()) !== 6) throw new Error("six roles expected");
    for (const w of ["Lead", "Designer", "Builder", "Reviewer", "Tester", "Red Team"]) if (!(await page.locator(".vx-role .vx-rt", { hasText: new RegExp(`^${w}$`) }).count())) throw new Error(`no ${w}`);
    if (!(await page.locator(".vx-look", { hasText: "Looks good" }).isVisible())) throw new Error("the Looks good card should show until confirmed");
    // Choose (keyboard and tap): give the Builder's Bot the Reviewer job -> the plain red sentence.
    const builder = mock.state.roles.builder[0], builderName = bots.find((b) => b.id === builder).name;
    await page.locator('[data-vc="choose"][data-role="reviewer"]').click();
    await page.locator(".k-pop .k-mi", { hasText: builderName }).first().click();
    const rule = page.locator(".vx-rule");
    await rule.first().waitFor({ timeout: 5000 });
    if (!/cannot also check its own work/i.test(await rule.first().innerText())) throw new Error("the Builder rule sentence is missing");
    page.errors.length = 0; // the 409 is the rule, answered in words
    // Drag a Bot from the tray onto the Tester job.
    const other = bots.find((b) => !mock.state.roles.tester.includes(b.id) && b.id !== builder);
    if (other) {
    await page.locator(`.vx-chip[data-bot="${other.id}"]`).first().dragTo(page.locator('.vx-role[data-role="tester"]'));
    await H.waitFor(() => mock.calls.find((c) => c[1].endsWith("/roles/tester") && c[2].bot_id === other.id && c[2].on), { what: "the drag to send a role call" });
    }
    // Auto-fill and Looks good.
    await page.locator('[data-vc="autofill"]').click();
    await H.waitFor(() => mock.calls.find((c) => c[1].endsWith("/roles/autofill")), { what: "auto-fill" });
    await H.waitFor(async () => !(await page.locator(".vx-rule").count()) || true, { what: "settle" });
    mock.state.roles.reviewer = [bots[3].id];
    await page.locator('[data-vc="autofill"]').click();
    await page.waitForTimeout(400);
    await page.locator('[data-vc="confirm"]:not([disabled])').click();
    await H.waitFor(() => mock.calls.find((c) => c[1].endsWith("/roles/confirm")), { what: "Looks good" });
    await page.locator(".vx-look").waitFor({ state: "detached", timeout: 5000 });
    // Hide the Team pane (a labelled strip stays) and open it again from the strip.
    await page.click('.vx-team [data-vc="fold"]');
    await page.locator(".vx-tstrip").waitFor({ state: "visible" });
    await page.click(".vx-tstrip");
    await page.locator(".vx-rolelist").waitFor();
    await page.closeAll();
  });

  t("code", "To decide: Approve, Ask for changes needs a note, Reject; the diff has + and - signs; Preview frame; parts fall back plainly", async (ctx) => {
    const { page, mock } = await openCode(ctx, "laptop");
    await openProject(page);
    await page.locator(".vx-dec").first().waitFor({ timeout: 8000 });
    if ((await page.locator(".vx-dec").count()) !== 3) throw new Error("three things to decide expected");
    // Ask for changes: a note is required.
    await page.locator('.vx-dec [data-vc="ask"]').first().click();
    await page.locator('.vx-dec [data-vc="send-act"]').click();
    await page.locator(".vx-dec .vx-err", { hasText: "Write what should change" }).waitFor();
    await page.fill("textarea.vx-note", "Make the button bigger");
    await page.locator('.vx-dec [data-vc="send-act"]').click();
    await H.waitFor(() => mock.calls.find((c) => c[1].endsWith("/changes") && c[2].note === "Make the button bigger"), { what: "the changes call" });
    await H.waitFor(async () => (await page.locator(".vx-dec").count()) === 2, { what: "the card to leave the list" });
    await page.locator('.vx-dec [data-vc="approve"]').first().click();
    await H.waitFor(() => mock.calls.find((c) => c[1].endsWith("/approve")), { what: "approve" });
    await page.locator('.vx-dec [data-vc="reject"]').first().click();
    await page.locator('.vx-dec [data-vc="send-act"]').click();
    await H.waitFor(() => mock.calls.find((c) => c[1].endsWith("/reject")), { what: "reject" });
    await page.locator(".vx-state", { hasText: /Nothing is waiting on you|Nothing to decide/ }).or(page.locator(".vx-h3", { hasText: "Nothing is waiting on you" })).first().waitFor({ timeout: 5000 });
    // Changes: signs, not only colours.
    await vcTab(page, "changes");
    await page.locator('[data-vc="file"]').first().click();
    await page.locator(".vx-dl.add .vx-sg", { hasText: "+" }).first().waitFor();
    await page.locator(".vx-dl.del .vx-sg", { hasText: "−" }).first().waitFor();
    await noSideways(page, "changes");
    // Preview: a frame with a phone / laptop toggle.
    await vcTab(page, "preview");
    await page.locator(".vx-frame iframe").waitFor();
    await page.click('[data-vc="pvw"][data-w="phone"]');
    await page.locator(".vx-frame.phone").waitFor();
    // Blocking service workers puts a script in every frame, and the preview frame is sandboxed (no same-origin), so that script reports itself. Not the app's error.
    for (let i = page.errors.length - 1; i >= 0; i--) if (/serviceWorker.*sandboxed/.test(page.errors[i])) page.errors.splice(i, 1);
    // Setup (Ready to build?) and Deploy: the parts, or the plain note when a part is not loaded.
    for (const tab of ["env", "deploy"]) {
      await vcTab(page, tab);
      await page.waitForTimeout(300);
      const txt = await page.locator("#vx-abody").innerText();
      if (!txt.trim()) throw new Error(`the ${tab} tab is empty`);
    }
    // Tabs stay on one row.
    const rows = await page.evaluate(() => new Set([...document.querySelectorAll(".vx-tab")].map((b) => Math.round(b.getBoundingClientRect().top))).size);
    if (rows !== 1) throw new Error("the tabs must stay on one row");
    // Setup and Deploy are now drawn by code-parts.js, which asks routes this pretend server does not answer (tests/e2e/code-real.js covers them for real): those 404s are expected here.
    for (let i = page.errors.length - 1; i >= 0; i--) if (/serviceWorker.*sandboxed|status of 404/.test(page.errors[i])) page.errors.splice(i, 1);
    await page.closeAll();
  });

  t("code", "the Artifacts handle resizes with the arrow keys and the width is kept", async (ctx) => {
    const { page } = await openCode(ctx, "laptop");
    await openProject(page);
    const grip = page.locator("#vx-art .pane-grip");
    await grip.waitFor({ timeout: 5000 });
    const width = () => page.evaluate(() => Math.round(document.getElementById("vx-art").getBoundingClientRect().width));
    const w0 = await width();
    await grip.focus();
    for (let i = 0; i < 6; i++) await page.keyboard.press("ArrowLeft");
    const w1 = await width();
    if (!(w1 > w0 + 40 && w1 <= 662)) throw new Error(`the pane should grow: ${w0} -> ${w1}`);
    for (let i = 0; i < 80; i++) await page.keyboard.press("ArrowRight");
    if ((await width()) < 298) throw new Error("the pane went under 300");
    await page.closeAll();
  });

  t("code", "team chat: messages from the group, the shared composer sends, the Talk button shows with the voice build", async (ctx) => {
    const { page, mock } = await openCode(ctx, "laptop");
    await openProject(page);
    await page.locator(".vx-m").first().waitFor({ timeout: 8000 });
    if (!(await page.locator("#vx-mic").count())) throw new Error("the dictation mic is missing from the composer");
    if (await page.evaluate(() => !!MB.voiceTalk) && !(await page.locator('[data-vc="talk"]').count())) throw new Error("Talk to the Lead should show");
    await page.fill("#vx-text", "Please add a Sessions page");
    await page.keyboard.press("Enter");
    await H.waitFor(() => mock.calls.find((c) => c[1] === "groups/g1/messages" && /Sessions page/.test(c[2].text)), { what: "the message to be sent" });
    await page.locator(".vx-bubble", { hasText: "Sessions page" }).waitFor({ timeout: 8000 });
    await page.closeAll();
  });

  t("code", "team chat: every message has the same row as the normal chat (Reply, Copy, Read aloud, React), and Reply, React and Read aloud work", async (ctx) => {
    const { page, mock } = await openCode(ctx, "phone");
    const puts = [];
    await page.route(/\/api\/groups\/g1\/messages\/\d+\/reactions/, async (route) => { puts.push(JSON.parse(route.request().postData() || "{}")); await route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ ok: true }) }); });
    mock.state.messages.push({ id: 5, kind: "msg", authorId: mock.state.bots[0].id, authorName: mock.state.bots[0].name, text: "I can do that. Want the button to open the booking page?" });
    await openProject(page);
    await page.locator(".vx-m").first().waitFor({ timeout: 8000 });
    const botRow = page.locator(".vx-m:not(.mine)").first();
    const titles = await botRow.locator(".vx-acts button").evaluateAll((bs) => bs.map((b) => b.getAttribute("title") || b.getAttribute("aria-label")));
    if (!/Repl/i.test(titles[0] || "") || titles[1] !== "Copy" || titles[2] !== "Read aloud" || !/React/i.test(titles[3] || "")) throw new Error("row order should be Reply, Copy, Read aloud, React; got " + JSON.stringify(titles));
    // The owner's own message has Copy and React too.
    await page.locator(".vx-m.mine .vx-acts").first().waitFor({ timeout: 8000 });
    // tap sizes on the phone: at least 44 px
    const sizes = await botRow.locator(".vx-acts button").evaluateAll((bs) => bs.map((b) => Math.round(Math.min(b.getBoundingClientRect().width, b.getBoundingClientRect().height))));
    if (sizes.some((n) => n < 44)) throw new Error("tap targets too small: " + sizes.join(","));
    // React
    await botRow.locator('[data-act="react"]').click();
    await page.locator("#react-picker [data-pick]").first().click();
    await H.waitFor(() => puts.length, { what: "the reaction to be sent to the group" });
    // Reply: quotes the whole message, and the next send carries the quote and goes to that Bot
    await botRow.locator("[data-q-reply]").click();
    await page.locator(".vx-compose .q-cards .q-card").first().waitFor({ timeout: 4000 });
    await page.fill("#vx-text", "Yes please");
    await page.locator("#vx-send").click(); // on a phone Enter is a new line
    await H.waitFor(() => mock.calls.find((c) => c[1] === "groups/g1/messages" && /Yes please/.test(c[2].text)), { what: "the reply to be sent" });
    const sent = mock.calls.find((c) => c[1] === "groups/g1/messages" && /Yes please/.test(c[2].text))[2];
    if (!/^Replying to /.test(sent.text)) throw new Error("the quote line should lead the message: " + sent.text);
    await page.closeAll();
  });

  t("code", "team chat: a code block has its own box with Copy, and a changed file's name is a tap that opens its change", async (ctx) => {
    const { page, mock } = await openCode(ctx, "laptop");
    mock.state.messages.push({ id: 6, kind: "msg", authorId: mock.state.bots[0].id, authorName: mock.state.bots[0].name, text: "Run this:\n```bash\nnpm test\n```\nI changed index.html for the button." });
    await openProject(page);
    await page.locator(".vx-codebox pre code").waitFor({ timeout: 8000 });
    if ((await page.locator(".vx-codebox pre code").textContent()) !== "npm test") throw new Error("the code block should hold the command only");
    await page.locator('[data-vc="copycode"]').first().waitFor();
    const link = page.locator(".vx-flink").first();
    await link.waitFor({ timeout: 8000 });
    await link.click();
    await page.locator(".vx-diff").first().waitFor({ timeout: 8000 });
    await page.closeAll();
  });

  t("code", "Group chats list: the project's team chat shows as a link to VectoCode (no copy of the chat there)", async (ctx) => {
    const { page } = await openCode(ctx, "laptop");
    await page.route(/\/api\/groups$/, async (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify([{ id: "g1", name: "My coaching site", leadId: "x", members: ["x", "y"], status: "open", messages: [], updatedAt: Date.now(), unread: 0 }]) }));
    await page.evaluate(() => MB.groups && MB.groups.list && 0);
    await page.reload();
    await H.openApp(page);
    await page.waitForFunction(() => document.querySelector('#gc-side [data-gid="g1"] .gc-vclink'), null, { timeout: 8000 });
    await page.locator('#gc-side [data-gid="g1"]').click();
    await page.waitForFunction(() => /view=code&id=p1/.test(location.hash), null, { timeout: 4000 });
    await page.closeAll();
  });

  t("code", "team chat: words the owner spoke are sent with the voice mark (the quick reply), typed words are not", async (ctx) => {
    const { page, mock } = await openCode(ctx, "laptop");
    await openProject(page);
    await page.locator(".vx-m").first().waitFor({ timeout: 8000 });
    // The talk sets __mbVoiceOut to the words it just put in the composer; the send marks exactly those words.
    await page.fill("#vx-text", "Scout, what is up?");
    await page.evaluate(() => { window.__mbVoiceOut = "Scout, what is up?"; });
    await page.keyboard.press("Enter");
    await H.waitFor(() => mock.calls.find((c) => c[1] === "groups/g1/messages" && /what is up/.test(c[2].text)), { what: "the spoken message to be sent" });
    const spoken = mock.calls.find((c) => c[1] === "groups/g1/messages" && /what is up/.test(c[2].text))[2];
    if (spoken.voice !== true) throw new Error("a spoken line must carry voice: true, got " + JSON.stringify(spoken));
    await page.evaluate(() => { window.__mbVoiceOut = ""; });
    await page.fill("#vx-text", "A typed line");
    await page.keyboard.press("Enter");
    await H.waitFor(() => mock.calls.find((c) => c[1] === "groups/g1/messages" && /typed line/.test(c[2].text)), { what: "the typed message to be sent" });
    const typed = mock.calls.find((c) => c[1] === "groups/g1/messages" && /typed line/.test(c[2].text))[2];
    if (typed.voice) throw new Error("a typed line must not carry the voice mark, got " + JSON.stringify(typed));
    await page.closeAll();
  });

  t("code", "laptop: the six tabs (Artifacts first) sit on one row and none is cut at the three text sizes, and \"Needs you\" stays on one line in the Team column", async (ctx) => {
    const { page } = await openCode(ctx, "laptop");
    await openProject(page);
    // Make every Bot "need you" (the state the Team column words as "Needs you"), then draw the column again.
    await page.evaluate(() => { MB.botState = () => "needs"; });
    await page.click('.vx-team [data-vc="fold"]'); await page.click(".vx-tstrip");
    await page.locator(".vx-rstat.need").first().waitFor({ timeout: 6000 });
    for (const size of ["mockup", "large", "larger"]) {
      await page.evaluate((s) => MB.setTextSize(s), size);
      await page.waitForTimeout(200);
      const r = await page.evaluate(() => {
        const box = document.querySelector("#vx-tabs"), b = box.getBoundingClientRect();
        const tabs = [...box.querySelectorAll(".vx-tab")].map((e) => { const r = e.getBoundingClientRect(); return { n: e.dataset.tab, t: Math.round(r.top), l: r.left, r: r.right }; });
        const stat = [...document.querySelectorAll(".vx-rstat.need")].map((e) => Math.round(e.getBoundingClientRect().height));
        const line = parseFloat(getComputedStyle(document.querySelector(".vx-rstat")).lineHeight) || 0;
        return { rows: new Set(tabs.map((x) => x.t)).size, cut: tabs.filter((x) => x.r > b.right - 1 || x.l < b.left).map((x) => x.n), n: tabs.length, scrolls: box.scrollWidth - box.clientWidth > 1, stat, line, labels: [...box.querySelectorAll(".vx-tab")].map((e) => e.textContent.replace(/\d+$/, "").trim()) };
      });
      if (r.n !== 6 || r.rows !== 1) throw new Error(`${size}: the tabs must be one row of six: ${JSON.stringify(r)}`);
      if (r.cut.length || r.scrolls) throw new Error(`${size}: a tab is cut: ${JSON.stringify(r)}`);
      if (!r.labels.includes("Deploy")) throw new Error(`${size}: no Deploy tab: ${r.labels}`);
      if (r.labels[0] !== "Artifacts") throw new Error(`${size}: Artifacts must be the first tab: ${r.labels}`);
      if (!r.stat.length || r.stat.some((h) => h > (r.line || 24) * 1.5)) throw new Error(`${size}: "Needs you" wraps: ${JSON.stringify(r.stat)}`);
    }
    await page.evaluate(() => MB.setTextSize("mockup"));
    await page.closeAll();
  });

  t("code", "To decide: a merge or undo card shows what the server read (GitHub's title, branches, files, checks; the commit's own subject), never the Bot's file count, and says so when it cannot read", async (ctx) => {
    const { page, mock } = await openCode(ctx, "laptop", { cards: true });
    await openProject(page);
    const card = page.locator(".vx-dec", { hasText: "Totally safe tiny tweak" });
    await card.locator(".vx-facts").waitFor({ timeout: 6000 });
    const txt = await card.innerText();
    for (const want of ["Make the header calmer", "vectocode/header into main", "3 files", "Passing"]) if (!txt.includes(want)) throw new Error(`the merge card lacks "${want}": ${txt}`);
    if (/\b1 file\b/.test(txt)) throw new Error("the Bot's own file list must not be shown as a count");
    const undo = await page.locator(".vx-dec", { hasText: "Harmless cleanup" }).innerText();
    if (!undo.includes("Add the Book a call button") || !undo.includes("2 files")) throw new Error(`the undo card lacks the commit's own subject: ${undo}`);
    // A card with the Bot's own file list shows no count of it either.
    const calls0 = mock.state.factsCalls;
    await card.locator('[data-vc="approve"]').click();
    await card.locator(".vx-confirm").waitFor();
    await H.waitFor(() => mock.state.factsCalls > calls0, { what: "the facts to be read again when Approve is tapped" });
    // The facts are read fresh each time: a changed title shows after the list is read again.
    mock.state.factsTitle = "A different title now"; mock.state.factsChecks = "failing";
    await card.locator('[data-vc="approve-no"]').click();
    await vcTab(page, "changes");
    await vcTab(page, "decide");
    await page.locator(".vx-dec", { hasText: "Totally safe tiny tweak" }).locator(".vx-fact dd", { hasText: "A different title now" }).waitFor({ timeout: 6000 });
    await page.locator(".vx-dec", { hasText: "Totally safe tiny tweak" }).locator(".vx-fact dd", { hasText: "Failing: build" }).waitFor({ timeout: 6000 });
    // GitHub cannot be read: a plain sentence, and no made-up title or number.
    mock.state.factsMode = "down";
    await vcTab(page, "changes");
    await vcTab(page, "decide");
    const bad = page.locator(".vx-dec", { hasText: "Totally safe tiny tweak" }).locator(".vx-factbad");
    await bad.waitFor({ timeout: 6000 });
    if (!(await bad.innerText()).includes("Could not read it. Check before you approve.")) throw new Error("the could-not-read sentence is missing");
    if (await page.locator(".vx-dec", { hasText: "Totally safe tiny tweak" }).locator(".vx-fact").count()) throw new Error("no facts may show when they could not be read");
    // The server answering with an error says the same.
    mock.state.factsMode = "error";
    const factsErrs = [0, 1].map(() => page.waitForResponse((r) => /\/api\/vc\/decisions\/[^/]+\/facts/.test(r.url()) && r.status() === 500));
    await vcTab(page, "changes");
    await vcTab(page, "decide");
    await Promise.all(factsErrs);
    await page.locator(".vx-dec", { hasText: "Harmless cleanup" }).locator(".vx-factbad", { hasText: "Check before you approve" }).waitFor({ timeout: 6000 });
    await page.waitForTimeout(50);
    page.errors.length = 0; // the 500 is the point of this state
    await page.closeAll();
  });

  t("code", "phone: one pane at a time with a bottom switch, taps are 48 px, nothing scrolls sideways at any text size", async (ctx) => {
    const { page } = await openCode(ctx, "phone");
    await openProject(page);
    await page.locator(".vx-switch").waitFor({ state: "visible" });
    const shown = () => page.evaluate(() => ["vx-team", "vx-chat", "vx-artifacts"].filter((c) => { const e = document.querySelector("." + c); return e && e.offsetParent; }));
    if ((await shown()).join() !== "vx-chat") throw new Error("only the chat should show first");
    for (const [pane, cls] of [["team", "vx-team"], ["art", "vx-artifacts"], ["chat", "vx-chat"]]) {
      await page.click(`[data-vc="pane"][data-pane="${pane}"]`);
      if ((await shown()).join() !== cls) throw new Error(`pane ${pane}: ${await shown()}`);
      for (const size of ["mockup", "large", "larger"]) {
        await page.evaluate((s) => MB.setTextSize(s), size);
        await page.waitForTimeout(150);
        await noSideways(page, `${pane} at ${size}`);
        const small = await page.evaluate(() => [...document.querySelectorAll(".vx .mb-btn, .vx-sw, .vx-tab, .vx-choose, .vx-chip")].filter((b) => b.offsetParent && Math.max(b.getBoundingClientRect().height, parseFloat(getComputedStyle(b, "::after").height) || 0) < 47.5).map((b) => b.className));
        if (small.length) throw new Error(`taps under 48 px at ${size}: ${small.slice(0, 3).join(", ")}`);
      }
    }
    await page.evaluate(() => MB.setTextSize("mockup"));
    await page.closeAll();
  });

  t("code", "the Artifacts tab updates by itself when a Bot publishes something (an event, and the poll as a back-up), without leaving the tab", async (ctx) => {
    const { page } = await openCode(ctx, "laptop");
    let list = [];
    await page.route("**/api/artifacts?project=*", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(list) }));
    await page.locator('[data-vc="open"][data-id="p1"]').click();
    await page.locator(".vx-role").first().waitFor({ state: "attached", timeout: 8000 });
    await page.locator("#vx-tab-files").click(); await page.waitForFunction(() => document.querySelector("#vx-abody")?.dataset.tab === "files", null, { timeout: 8000 }); await page.waitForTimeout(1200); // the empty Artifacts tab is drawn
    const row = (id) => page.locator(`.vx-art[data-id="${id}"]`);
    // 1. a Bot publishes; the server's live event arrives
    list = [{ id: 11, title: "Landing page draft", kind: "file", state: "review", updatedAt: Date.now() }];
    await page.evaluate(() => MB._emit({ type: "artifact" }));
    await row(11).waitFor({ timeout: 8000 });
    // 2. another one with no event: the 6 second poll finds it
    list = [{ id: 12, title: "Pricing sheet", kind: "file", state: "review", updatedAt: Date.now() }, ...list];
    await row(12).waitFor({ timeout: 15000 });
    if ((await page.locator(".vx-art").count()) !== 2) throw new Error("both published things should be listed");
    await page.closeAll();
  });

  async function boardPane(ctx) {
    const { page, mock } = await openCode(ctx, "laptop");
    const item = { id: 11, title: "Visual Concept", kind: "board", state: "review", currentVersion: 1, versions: [{ version: 1, created: Date.now() }], updatedAt: Date.now(), projectId: "p1" };
    const posts = [];
    await page.route("**/api/artifacts?project=*", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify([item]) }));
    await page.route(/\/api\/artifacts\/11\/decide$/, async (route) => { posts.push(JSON.parse(route.request().postData() || "{}")); await route.fulfill({ status: 200, contentType: "application/json", body: "{}" }); });
    await page.route(/\/api\/artifacts\/11\/v\/1/, (route) => route.fulfill({ status: 200, contentType: "text/html", body: "<h1>Lantern Run</h1>" }));
    await page.route(/\/api\/artifacts\/11(\/comments)?(\?.*)?$/, (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(/comments/.test(route.request().url()) ? [] : item) }));
    await openProject(page);
    await page.locator("#vx-tab-files").click();
    await page.locator('[data-vc="openart"][data-id="11"]').waitFor({ timeout: 8000 });
    await page.locator('[data-vc="openart"][data-id="11"]').click();
    await page.locator(".vx-view iframe").waitFor({ timeout: 8000 });
    return { page, posts };
  }
  t("code", "a board opens inside the project pane: the tabs stay, Back returns to the list", async (ctx) => {
    const { page } = await boardPane(ctx);
    if (await page.evaluate(() => MB.state.view) !== "code") throw new Error("the board must open inside VectoCode, not on the review page");
    if (!(await page.locator("#vx-tab-files").isVisible())) throw new Error("the project tabs must stay while a board is open");
    await page.locator("#vx-tab-changes").click(); await page.locator("#vx-tab-files").click(); // another tab and back: the board is still the board
    await page.locator(".vx-view iframe").waitFor({ timeout: 8000 });
    await page.locator('[data-vc="vback"]').click();
    await page.locator('[data-vc="openart"][data-id="11"]').waitFor({ timeout: 8000 });
    await page.waitForTimeout(800); page.errors.length = 0; // the pretend board has a bare page: its own console noise is not what this checks
    await page.closeAll();
  });

  t("code", "a board in the pane: Approve and Ask for changes send the decision from there", async (ctx) => {
    const { page, posts } = await boardPane(ctx);
    await page.locator('[data-vc="vchanges"]').click(); // no note: it asks for one first
    await page.locator(".vx-err").waitFor({ timeout: 4000 });
    await page.fill("#vx-vnote", "Make the fox bigger");
    await page.locator('[data-vc="vchanges"]').click();
    await H.waitFor(() => posts.find((p) => p.decision === "changes" && /fox bigger/.test(p.comment)), { what: "the change request to be sent" });
    await page.waitForTimeout(800); page.errors.length = 0; // the pretend board's frame may log after the click
    await page.closeAll();
  });

  t("code", "the full review of a board opened from the pane: Back returns to that project on the same tab, not to Boards", async (ctx) => {
    const { page } = await boardPane(ctx);
    await page.locator('[data-vc="vfull"]').click();
    await page.waitForFunction(() => MB.state.view === "review", null, { timeout: 8000 });
    await page.locator("[data-back]").first().click();
    await page.waitForFunction(() => MB.state.view === "code" && /id=p1/.test(location.hash), null, { timeout: 8000 });
    await page.locator(".vx-role").first().waitFor({ state: "attached", timeout: 8000 });
    const tab = await page.evaluate(() => document.querySelector("#vx-abody")?.dataset.tab);
    if (tab !== "files") throw new Error(`Back should return to the Artifacts tab, got ${tab}`);
    await page.locator('[data-vc="openart"][data-id="11"]').waitFor({ timeout: 8000 }); // the list itself must load, not stay on "Looking for what the Bots made"
    page.errors.length = 0; // the pretend board's frame has no page of its own: its own console noise is not what this checks
    await page.closeAll();
  });

  t("code", "an approval from this project's Bot shows in the VectoCode chat, names the Bot, Approve answers it there and the always-OK offer shows under it", async (ctx) => {
    const { page, mock } = await openCode(ctx, "phone");
    const lead = mock.state.roles.lead[0];
    const mk = (id, title, mid) => ({ id, kind: "approval", botId: lead, bot: "Anchor", title, answerable: true, options: ["Approve", "Deny"], messageId: mid });
    const open = [mk("w1", "Run script: add-audio-key.sh", 77), mk("w2", "Use the Gemini key", 78)];
    const posts = [];
    await page.route("**/api/waiting", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ open, others: [], parked: [], counts: { open: open.length, others: 0, parked: 0 } }) }));
    await page.route("**/api/rules", (route) => route.request().method() === "GET" ? route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ rules: [] }) }) : route.fallback());
    await page.route(new RegExp(`/api/bots/${lead}/messages$`), async (route) => {
      if (route.request().method() !== "POST") return route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify([{ id: 77, role: "bot", text: "", question: { approval: true, kind: "run", target: "add-audio-key.sh", teach: "run add-audio-key.sh", options: ["Approve", "Deny"] } }]) });
      posts.push(JSON.parse(route.request().postData() || "{}")); await route.fulfill({ status: 200, contentType: "application/json", body: "{}" });
    });
    await openProject(page);
    await page.evaluate(() => MB._emit({ type: "waiting" }));
    await page.locator('[data-vc="wans"][data-k="0"]').waitFor({ timeout: 8000 });
    const said = await page.locator("#vx-wait").innerText();
    if (!/2 things need your OK/.test(said) || !/Anchor: /.test(said)) throw new Error(`with several waiting the banner should count them and name the Bot: ${said}`);
    const box = await page.locator('[data-vc="wans"][data-k="0"]').boundingBox();
    if (!box || box.height < 46) throw new Error(`the Approve tap is ${box && box.height}px tall (phone rule: 47)`);
    open.shift(); // the server drops the first one once it is answered
    await page.locator('[data-vc="wans"][data-k="0"]').click();
    await H.waitFor(() => posts.find((p) => p.answer && p.answer.option === 0), { what: "the approval to be answered from VectoCode" });
    await page.locator('#vx-wait [data-teach="yes"]').waitFor({ timeout: 8000 }); // "Always OK for Anchor to run add-audio-key.sh?"
    await page.closeAll();
  });

  t("code", "a spend or send-as-Rob approval gets no Approve in the banner (Open only), and a failed answer brings the approval back", async (ctx) => {
    const { page, mock } = await openCode(ctx, "phone");
    const lead = mock.state.roles.lead[0];
    const mk = (id, title, mid, extra = {}) => ({ id, kind: "approval", botId: lead, bot: "Anchor", title, answerable: true, options: ["Approve", "Deny"], messageId: mid, ...extra });
    let open = [mk("s1", "Pay for something", 81)];
    await page.route("**/api/waiting", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ open, others: [], parked: [], counts: { open: open.length, others: 0, parked: 0 } }) }));
    await page.route("**/api/rules", (route) => route.request().method() === "GET" ? route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ rules: [] }) }) : route.fallback());
    let fail = true;
    await page.route(new RegExp(`/api/bots/${lead}/messages$`), async (route) => {
      if (route.request().method() !== "POST") return route.fallback();
      if (fail) return route.fulfill({ status: 500, contentType: "application/json", body: JSON.stringify({ error: "nope" }) });
      await route.fulfill({ status: 200, contentType: "application/json", body: "{}" });
    });
    await openProject(page);
    await page.evaluate(() => MB._emit({ type: "waiting" }));
    await page.locator('[data-vc="wopen"]').waitFor({ timeout: 8000 });
    if (await page.locator('[data-vc="wans"]').count()) throw new Error("a spend approval shows Approve in the banner");
    for (const [id, title, extra] of [
      ["n1", "Needs confirmation", { approvalKind: "pay" }],
      ["n2", "Needs confirmation", { approvalKind: "send_message" }],
      ["n3", "Needs confirmation", { moneyOrJob: true }],
      ["n4", "Needs confirmation", { approvalKind: null }],
      ["n5", "Needs confirmation", { approvalKind: "laptop_control", options: ["Approve all like this for this task", "Approve all like this for 30 min", "Deny"] }],
      ["n6", "Needs confirmation", { approvalKind: "skill_save" }],
      ["n7", "Generate clip. This uses your ElevenLabs credits.", { approvalKind: "connector_write" }],
      ["n8", "Needs confirmation", { approvalKind: "connector_write", detail: "Price: not known" }],
      ["n9", "Needs confirmation", { approvalKind: "shell_risky", options: ["Approve", "Approve all for 30 min", "Deny"] }],
    ]) {
      open = [mk(id, title, 83, extra)];
      await page.evaluate(() => MB._emit({ type: "waiting" }));
      await page.locator('[data-vc="wopen"]').waitFor({ timeout: 8000 });
      if (await page.locator('[data-vc="wans"]').count()) throw new Error(`high-impact approval (${id}) shows Approve in the banner`);
    }
    open = [mk("s2", "Run script: add-audio-key.sh", 82, { approvalKind: "shell_risky" })];
    await page.evaluate(() => MB._emit({ type: "waiting" }));
    await page.locator('[data-vc="wans"][data-k="0"]').waitFor({ timeout: 8000 });
    await page.locator('[data-vc="wans"][data-k="0"]').click(); // the server fails: it must come back
    await page.waitForTimeout(1500);
    await page.locator('[data-vc="wans"][data-k="0"]').waitFor({ timeout: 8000 });
    page.errors.length = 0; // the 500 was made on purpose
    await page.closeAll();
  });

  t("code", "the To decide tab does not redraw on the 6 second poll when nothing changed (the cursor and the keyboard stay)", async (ctx) => {
    const { page } = await openCode(ctx, "laptop");
    await openProject(page);
    await page.locator("#vx-tab-decide").click();
    await page.waitForFunction(() => document.querySelector("#vx-abody")?.dataset.tab === "decide" && document.querySelector("#vx-abody").children.length, null, { timeout: 8000 });
    await page.waitForTimeout(1500);
    await page.evaluate(() => { document.querySelector("#vx-abody").firstElementChild.dataset.keep = "1"; });
    await page.waitForTimeout(7500); // one poll
    if (!(await page.evaluate(() => document.querySelector("#vx-abody").firstElementChild?.dataset.keep === "1"))) throw new Error("the panel was drawn again with nothing new");
    await page.closeAll();
  });
};
