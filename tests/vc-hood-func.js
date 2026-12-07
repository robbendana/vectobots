// Behaviour checks for web/features/code-hood.js against the pretend routes. node tests/vc-hood-func.js
const { chromium } = require("playwright"); const { open } = require("./vc-hood-shots.js");
let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };
const wrote = (h, method, re) => h.calls.some((c) => c[0] === method && re.test(c[1]));
(async () => {
  const b = await chromium.launch();
  let { page, m, ctx } = await open(b, "laptop", "mockup", "light", {}, "prs");

  // four sections behind one dropdown (icon and word each); the nine old panels sit inside them
  ok((await page.locator(".ch-dd").count()) === 1 && (await page.locator(".ch-pl").count()) === 4, "one dropdown with four sections");
  ok(JSON.stringify(await page.$$eval(".ch-pl", (x) => x.map((e) => e.textContent.trim()))) === JSON.stringify(["Files", "Terminal", "History", "Activity"]), "the sections are Files, Terminal, History, Activity");
  ok((await page.locator(".ch-pl svg").count()) === 4, "each section has an icon with its word");
  ok((await page.locator("[data-seg]").count()) === 4 && JSON.stringify(await page.$$eval("[data-seg]", (x) => x.map((e) => e.dataset.seg))) === JSON.stringify(["prs", "history", "branches", "checks"]), "History holds Proposals, Changes, Versions and Checks");

  // Merge: a confirm step names the proposal; nothing is written before Yes
  await page.click('[data-act="open"]'); await page.waitForSelector('[data-act="merge"]');
  await page.click('[data-act="merge"]');
  ok((await page.textContent(".ch-cf-t")).includes("#12") && (await page.textContent(".ch-cf-t")).includes("Add the Book a call button"), "merge confirm names the proposal");
  ok(!wrote(m, "POST", /merge/), "nothing merged before Yes");
  await page.click('[data-act="cf-no"]');
  ok(!wrote(m, "POST", /merge/) && (await page.locator('[data-act="merge"]').count()) === 1, "Cancel leaves it alone");
  await page.click('[data-act="method"][data-k="rebase"]'); await page.click('[data-act="merge"]'); await page.click('[data-act="merge-yes"]'); await page.waitForTimeout(400);
  const mc = m.calls.find((c) => /merge$/.test(c[1]));
  ok(mc && mc[2].confirm === 12 && mc[2].method === "rebase" && !mc[2].override, "merge sent with number and method, no override");
  ok((await page.textContent(".ch-status")).includes("Merged #12"), "merged notice shown");
  await ctx.close();

  // Merge not allowed: the button is disabled with the server's plain reason
  ({ page, m, ctx } = await open(b, "phone", "mockup", "light", { blockMerge: "Checks are still running. Wait for them to finish." }, "prs"));
  await page.click('[data-act="open"]'); await page.waitForSelector(".ch-why");
  ok(await page.locator('[data-act="merge"]').isDisabled(), "merge disabled when the server says no");
  ok((await page.textContent(".ch-why")).includes("Checks are still running"), "the reason is in plain words");
  await ctx.close();

  // Revert: confirm names the commit, then a revert is sent
  ({ page, m, ctx } = await open(b, "laptop", "mockup", "light", {}, "history"));
  await page.click('[data-act="revert"]');
  ok((await page.textContent(".ch-cf-t")).includes("Add the Book a call button") && !wrote(m, "POST", /revert/), "revert confirm names the change, nothing sent yet");
  await page.click('[data-act="revert-yes"]'); await page.waitForTimeout(400);
  const rc = m.calls.find((c) => /revert$/.test(c[1]));
  ok(rc && rc[2].sha === "a1b2c3d4e5f6", "revert sent for that commit");
  await ctx.close();

  // Files: save needs a confirm naming the file, sends base_sha; a stale file asks for a reload
  ({ page, m, ctx } = await open(b, "laptop", "mockup", "light", {}, "files"));
  await page.click('[data-act="open"][data-p="index.html"]'); await page.waitForSelector("#ch-ed");
  ok(await page.locator('[data-act="save"]').isDisabled(), "Save is off until something changes");
  await page.fill("#ch-ed", "<h1>New</h1>\n"); await page.click('[data-act="save"]');
  ok((await page.textContent(".ch-cf-t")).includes("index.html") && !wrote(m, "PUT", /write/), "save confirm names the file");
  await page.click('[data-act="save-yes"]'); await page.waitForTimeout(400);
  const wc = m.calls.find((c) => /write$/.test(c[1]));
  ok(wc && wc[2].path === "index.html" && /^sha-/.test(wc[2].base_sha), "write sent with the path and base_sha");
  await page.click('[data-act="close"]'); await page.click('[data-act="open"][data-p="logo.png"]'); await page.waitForTimeout(300);
  ok((await page.textContent(".ch-panel")).includes("not a text file"), "a picture is refused plainly");
  await ctx.close();
  ({ page, m, ctx } = await open(b, "laptop", "mockup", "light", { staleFile: true }, "files"));
  await page.click('[data-act="open"][data-p="index.html"]'); await page.waitForSelector("#ch-ed");
  await page.fill("#ch-ed", "x"); await page.click('[data-act="save"]'); await page.click('[data-act="save-yes"]'); await page.waitForTimeout(400);
  ok((await page.textContent(".ch-msg")).includes("This file changed. Reload it.") && (await page.locator('[data-act="reload-file"]').count()) === 1, "stale file: sentence and a Reload button");
  await ctx.close();

  // Rollback: confirm names the version; disabled with a reason when the server says no
  ({ page, m, ctx } = await open(b, "laptop", "mockup", "light", {}, "goback"));
  await page.click('[data-act="go"]');
  ok((await page.textContent(".ch-cf-t")).startsWith("Go back to the GitHub version") && !wrote(m, "POST", /rollback/), "rollback confirm names the version");
  await page.click('[data-act="go-yes"]'); await page.waitForTimeout(400);
  ok(m.calls.some((c) => /rollback$/.test(c[1]) && c[2].history_id === "h2"), "rollback sent for that version");
  await ctx.close();
  ({ page, m, ctx } = await open(b, "laptop", "mockup", "light", { noRollback: "The server could not find the files of this version." }, "goback"));
  ok(await page.locator('[data-act="go"][data-id="h2"]').isDisabled() && (await page.textContent(".ch-why")).includes("could not find"), "rollback disabled with the reason");
  await ctx.close();

  // Logs: tokens are hidden, copy works, no secret anywhere
  ({ page, m, ctx } = await open(b, "laptop", "mockup", "light", {}, "logs"));
  const html = await page.content();
  ok(!html.includes("ghp_AbCdEf1234567890XYZ") && html.includes("ghp_••••"), "a token in a log line is masked");
  await page.click('[data-act="kind"][data-k="run"]'); await page.waitForTimeout(300);
  ok((await page.textContent(".ch-pre")).includes("Forge started a task"), "Run log shows");
  await ctx.close();

  // Terminal: one command, output block, history
  ({ page, m, ctx } = await open(b, "laptop", "mockup", "light", {}, "terminal"));
  await page.click('[data-act="fold"]');
  ok(await page.locator('[data-act="run"]').isDisabled(), "Run is off with no command");
  await page.fill("#ch-cmd", "git status"); await page.press("#ch-cmd", "Enter"); await page.waitForTimeout(400);
  ok((await page.textContent(".ch-run")).includes("nothing to commit") && m.calls.some((c) => c[1] === "terminal/run" && c[2].cmd === "git status"), "command ran and the output shows");
  ok((await page.textContent(".ch-run")).includes("Network access is None"), "the server's honest note shows");
  await ctx.close();

  // Branch name check happens before anything is sent
  ({ page, m, ctx } = await open(b, "laptop", "mockup", "light", {}, "branches"));
  await page.fill("#ch-bn", "bad name!"); await page.click('[data-act="make"]');
  ok((await page.locator(".ch-msg").count()) === 1 && !wrote(m, "POST", /git\/branch/), "a bad branch name shows a sentence and sends nothing");
  await page.fill("#ch-bn", "try-new-header"); await page.click('[data-act="make"]'); await page.waitForTimeout(400);
  ok(wrote(m, "POST", /git\/branch/), "a good name is sent");
  await ctx.close();

  // Empty and error states
  ({ page, ctx } = await open(b, "phone", "mockup", "light", { empty: true }, "prs"));
  ok((await page.textContent(".ch-empty b")).includes("No open proposals"), "empty state for proposals");
  await ctx.close();
  ({ page, ctx } = await open(b, "phone", "mockup", "light", { fail: /^checks/ }, "checks"));
  ok((await page.locator('[data-act="retry"]').count()) === 1, "error state has Try again");
  await ctx.close();

  // The switch is remembered per project and the tabs() list has the contract's shape
  ({ page, ctx } = await open(b, "laptop", "mockup", "light", {}, "prs"));
  const r = await page.evaluate(() => {
    const el = document.createElement("div"); document.body.appendChild(el); let seen = null;
    MB.codeHood.switch(el, { id: "px" }, (on) => { seen = on; });
    const before = MB.codeHood.on({ id: "px" }); el.querySelector(".ch-detsw").click();
    const after = MB.codeHood.on({ id: "px" }), other = MB.codeHood.on({ id: "py" });
    const t = MB.codeHood.tabs({ id: "px" });
    return { before, after, other, seen, label: el.textContent.trim(), on: el.querySelector(".ch-detsw").getAttribute("aria-checked"), shape: t.every((x) => x.id && x.label && typeof x.draw === "function"), n: t.length };
  });
  ok(!r.before && r.after && !r.other && r.seen === true && r.on === "true" && r.label === "Show details", "Show details: on, remembered for that project only");
  ok(r.shape && r.n === 4, "tabs(project) gives four {id,label,draw}");
  await ctx.close();

  // Deep links by the old names still land on the right segment: the hint, Deploy's "Open the proposal", any code that jumps by name
  const LANDS = { prs: ["history", "prs"], history: ["history", "history"], branches: ["history", "branches"], goback: ["history", "branches"], checks: ["history", "checks"], logs: ["activity", "logs"], runs: ["activity", "runs"], files: ["files", null], terminal: ["terminal", null] };
  for (const [name, [sec, seg]] of Object.entries(LANDS)) {
    ({ page, ctx } = await open(b, "laptop", "mockup", "light", {}, name));
    const got = await page.evaluate(() => ({ sec: document.querySelector(".ch-pl[aria-selected='true']").dataset.id, seg: (document.querySelector("[data-seg][aria-selected='true']") || {}).dataset ? document.querySelector("[data-seg][aria-selected='true']").dataset.seg : null, goback: !!document.querySelector('[data-act="go"]') }));
    ok(got.sec === sec && got.seg === seg, `jump by name "${name}" lands on ${sec}${seg ? " > " + seg : ""}`);
    if (name === "goback") ok(got.goback, "goback: the list of versions to go back to is under Versions");
    await ctx.close();
  }
  ({ page, ctx } = await open(b, "laptop", "mockup", "light", {}, "terminal"));
  const opened = await page.evaluate(() => { const p = { id: "p9" }; const before = MB.codeHood.go(p, "nonsense"); const ok1 = MB.codeHood.go(p, "checks"); MB.codeHood.openProposal(p, "bot/x"); return [before, ok1]; });
  ok(opened[0] === false && opened[1] === true, "go(project, name) says no to a name it does not know and yes to one it does");
  await ctx.close();
  ({ page, ctx } = await open(b, "laptop", "mockup", "light", {}, "prs"));
  await page.click("#ch-dd"); await page.click("#ch-pl-activity"); await page.waitForTimeout(300);
  ok((await page.locator("[data-seg]").count()) === 2 && (await page.locator('[data-seg="logs"]').count()) === 1, "Activity holds Log and Cost");
  await ctx.close();

  await b.close(); console.log(fails ? `${fails} FAILED` : "all passed"); process.exit(fails ? 1 : 0);
})();
