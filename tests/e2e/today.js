// Today: the "While you were away" line, the start tiles on an empty Today, and no overflow or clipping at any text size.
module.exports = (t, H) => {
  const SIZES = ["mockup", "large", "larger"];
  const empty = async (page) => {
    await page.route("**/api/waiting", (r) => r.fulfill({ json: { open: [], others: [], parked: [], counts: { open: 0, others: 0, parked: 0 } } }));
    await page.route(/\/api\/jobs\?/, (r) => r.fulfill({ json: { jobs: [] } }));
  };
  // Nothing sticks out sideways and no text is cut off inside its box.
  const fits = (page, what) => page.evaluate((w) => {
    const bad = [], FLOOR = (()=>{const d=document.createElement('div');d.style.cssText='position:absolute;visibility:hidden;height:var(--c-h-s)';document.body.append(d);const h=d.getBoundingClientRect().height;d.remove();return h-0.5;})();
    if (document.documentElement.scrollWidth > innerWidth + 1) bad.push("page scrolls sideways");
    for (const el of document.querySelectorAll(".wt-today .wt-stile, .wt-today .wt-away, .wt-today .wt-away *, .wt-today .wt-clear, .wt-today .wt-box")) {
      const r = el.getBoundingClientRect();
      if (r.width && (r.right > innerWidth + 1 || r.left < -1)) bad.push(`${el.className} outside the screen`);
      if (el.matches(".wt-stile, .wt-away-main, .wt-away-ok") && el.offsetHeight < FLOOR) bad.push(`${el.className} under the control height (${el.offsetHeight})`);
      if (el.matches(".wt-stx b, .wt-stx small, .wt-away-text") && el.scrollWidth > el.clientWidth + 1) bad.push(`${el.className} clipped`);
    }
    return bad.length ? `${w}: ${bad.join("; ")}` : "";
  }, what);

  t("today", "empty Today shows four start tiles, big, at every text size, phone and laptop", async ({ newPage }) => {
    for (const size of ["phone", "desktop"]) for (const ts of SIZES) {
      const page = await newPage(size);
      await page.addInitScript((v) => { try { localStorage.setItem("mb-text-size", v); } catch {} }, ts);
      await empty(page);
      await H.openApp(page, "view=waiting");
      await page.waitForSelector(".wt-start .wt-stile", { timeout: 15000 });
      const labels = (await page.locator(".wt-stile b").allInnerTexts()).map((x) => x.trim());
      if (labels.join("|") !== "Ask a Bot|Start a Sprint|Start a Huddle|Make a board") throw new Error(`Tiles should be Ask a Bot, Start a Sprint, Start a Huddle, Make a board; got ${labels}`);
      if (!(await page.locator(".wt-clear .t", { hasText: "All clear" }).count())) throw new Error("All clear should stay");
      const bad = await fits(page, `${size} ${ts}`);
      if (bad) throw new Error(bad);
      await H.sleep(900);
      await H.shot(page, `today-empty-${size}-${ts}`);
    }
  });

  t("today", "start tiles open the existing flows", async ({ newPage }) => {
    const page = await newPage("desktop");
    await empty(page);
    await H.openApp(page, "view=waiting");
    await page.waitForSelector(".wt-stile");
    await page.locator('[data-start="board"]').click();
    await H.waitFor(async () => (await page.evaluate(() => MB.state.view)) === "make", { what: "Boards to open" });
    await page.goBack().catch(() => {});
    await page.evaluate(() => MB.openView("waiting"));
    await page.waitForSelector(".wt-stile");
    await page.locator('[data-start="sprint"]').click();
    await page.waitForSelector("#rm-dlg-title", { timeout: 8000 });
    if (!/Sprint|project/i.test(await page.locator("#rm-dlg-title").innerText().catch(() => "project"))) throw new Error("The Sprint flow should open");
    await page.keyboard.press("Escape");
    await page.evaluate(() => MB.openView("waiting"));
    await page.waitForSelector(".wt-stile");
    await page.locator('[data-start="ask"]').click();
    await page.waitForSelector("#palette:not([hidden]), .palette:not([hidden])", { timeout: 8000 }).catch(() => { throw new Error("Ask a Bot should open the box"); });
  });

  t("today", "the Huddle tile opens the Huddle start screen", async ({ newPage }) => {
    const page = await newPage("desktop");
    await empty(page);
    await H.openApp(page, "view=waiting");
    await page.waitForSelector('[data-start="huddle"]');
    await page.locator('[data-start="huddle"]').click();
    await page.waitForSelector("#hd-dlg-title", { timeout: 8000 }).catch(() => { throw new Error("Start a Huddle should open the Huddle start screen"); });
  });

  t("today", "the away line shows what happened, opens the right place, and Got it remembers", async ({ newPage }) => {
    const bot = (await H.api("GET", "/api/bots")).body.find((b) => !b.hidden);
    const before = Date.now() - 60000;
    await H.sendViaApi(bot.id, "Say hello");
    await H.waitFor(async () => (await H.api("GET", `/api/activity?bot=${bot.id}&kind=task_done&limit=5`)).body.items?.some((i) => i.at >= before), { timeout: 30000, what: "a finished task" });
    for (const size of ["phone", "desktop"]) for (const ts of SIZES) {
      const page = await newPage(size);
      await page.addInitScript(([v, b]) => { try { localStorage.setItem("mb-text-size", v); if (!localStorage.getItem("mb.today.lastSeen")) localStorage.setItem("mb.today.lastSeen", String(b)); } catch {} }, [ts, before]);
      await H.openApp(page, "view=waiting");
      await page.waitForSelector(".wt-away", { timeout: 15000 });
      const txt = (await page.locator(".wt-away-text").innerText()).trim();
      if (!/^While you were away: .*\bdone\b/.test(txt)) throw new Error(`Away line should count what is done: "${txt}"`);
      const bad = await fits(page, `away ${size} ${ts}`);
      if (bad) throw new Error(bad);
      await H.sleep(900);
      await H.shot(page, `today-away-${size}-${ts}`);
      if (ts === "large") {
        await page.locator('[data-away="ok"]').click();
        await H.waitFor(async () => (await page.locator(".wt-away").count()) === 0, { what: "the line to go" });
        await page.reload();
        await page.waitForSelector(".wt-today");
        await H.sleep(1200);
        if (await page.locator(".wt-away").count()) throw new Error("After Got it the line should stay away");
      }
    }
  });
  // A board review with no picture shows no empty box with a file icon; a row never shows a raw command or a server path.
  t("today", "Today: a review card with no thumbnail has no empty picture box, and the activity list never shows a command or a server path", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const now = Date.now();
    for (const size of ["phone", "desktop"]) {
      const page = await newPage(size);
      await page.route("**/api/waiting", (r) => r.fulfill({ json: { open: [{ id: 9001, kind: "artifact", botId: bot.id, title: "Review: Launch board", detail: "A board waits for your look.", options: [], artifactId: 987654, createdAt: now - 60000 }], others: [], parked: [], counts: { open: 1, others: 0, parked: 0 } } }));
      await page.route(/\/api\/tasks\?/, (r) => r.fulfill({ json: { items: [
        { id: 7001, botId: bot.id, title: '!tool Bash {"command":"/home/user/superbot/target/debug/botctl run --x"}', status: "done", startedAt: now - 90000, finishedAt: now - 60000, costUsd: 0.02 },
        { id: 7002, botId: bot.id, title: "/home/user/work/script.sh --go", status: "done", startedAt: now - 50000, finishedAt: now - 40000, costUsd: 0.01 },
        { id: 7003, botId: bot.id, title: "Write the weekly note", status: "done", startedAt: now - 30000, finishedAt: now - 20000, costUsd: 0.01 }], totals: { todayUsd: 0.04 }, more: false } }));
      await H.openApp(page, "view=waiting");
      await page.waitForSelector(".wt-today .wt-card, .wt-today [data-review]", { timeout: 15000 });
      // Stage 2: Today holds no list of finished work, only one spend line and the "Check activity" link; the list is Settings > Activity.
      if (await page.locator(".wt-feed .wt-frow").count()) throw new Error("Today should not list finished work");
      await page.evaluate(() => MB.openSettings("activity"));
      await page.waitForSelector(".act.wd .wd-item", { timeout: 15000 });
      const rows = (await page.locator(".act.wd").innerText());
      if (/\/home\/|botctl|\.sh\b/.test(rows)) throw new Error(`The activity list shows a command or path: ${rows.replace(/\s+/g, " ")}`);
      if (!/Write the weekly note/.test(rows) || !/A task/.test(rows)) throw new Error(`The activity list should show the plain title or "A task": ${rows.replace(/\s+/g, " ")}`);
      if (await page.locator(".wt-pv.blank").count()) throw new Error("A review card with no picture should not draw an empty box");
      await page.evaluate(() => MB.openView("waiting"));
      await H.sleep(600);
      await H.shot(page, `today-review-nothumb-${size}`);
    }
  });
};
