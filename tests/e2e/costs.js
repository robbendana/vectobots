// Costs (view "activity"): the quiet skeleton, the three numbers and the plan meter on top, a few latest tasks, and "See all activity"
// (grouped by day, a real search, the Bot and Sprint filters, back to Costs). Also: nothing breaks at any text size.
module.exports = (t, H) => {
  const TEXT = ["mockup", "large", "larger"];
  const seedTask = async () => {
    const b = await H.botByName("Do-it-all");
    if (!b) return null;
    const have = async () => ((await H.api("GET", "/api/tasks?limit=5")).body.items || []).filter((i) => i.status !== "running");
    if (!(await have()).length) {
      await H.sendViaApi(b.id, "Say hello in one short sentence.");
      await H.waitFor(async () => (await have()).length > 0, { timeout: 45000, what: "a finished task" });
    }
    // A plan sign-in that has reported its use (the fake AI does it when asked), so the plan meter is on the page.
    const has = async () => ((await H.api("GET", "/api/limits")).body.accounts || []).length > 0;
    if (!(await has())) { await H.sendViaApi(b.id, "!limits 0.42 0.83"); await H.waitFor(has, { timeout: 20000, what: "a plan-use reading" }); }
    return (await have())[0];
  };

  // Overlap, clipped text and sideways scroll, measured on the page as drawn. Text that is cut with an ellipsis on purpose (.ell, and the two-line .clamp2 of a Sprint name) is allowed.
  const measure = (page) => page.evaluate(() => {
    const root = document.querySelector("#view") || document.body;
    const problems = [];
    if (document.documentElement.scrollWidth > innerWidth + 1) problems.push(`page scrolls sideways (${document.documentElement.scrollWidth} > ${innerWidth})`);
    const rects = [];
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      if (!n.textContent.trim()) continue;
      const el = n.parentElement;
      const cs = getComputedStyle(el);
      if (cs.visibility === "hidden" || cs.display === "none" || el.closest("[aria-hidden=true], .sk, .wd-chip, .clamp2, select, option, script, style, [hidden]") || el.closest("details:not([open]) > :not(summary)")) continue; // text inside a folded list is not on screen
      const r = document.createRange(); r.selectNodeContents(n);
      for (const q of r.getClientRects()) if (q.width > 1 && q.height > 1) rects.push({ x: q.left, y: q.top, r: q.right, b: q.bottom, t: n.textContent.trim().slice(0, 30), el });
    }
    for (const q of rects) if (q.r > innerWidth + 1 || q.x < -1) problems.push(`text off screen: "${q.t}"`);
    for (let i = 0; i < rects.length; i++) for (let j = i + 1; j < rects.length; j++) {
      const a = rects[i], c = rects[j];
      if (a.el === c.el || a.el.contains(c.el) || c.el.contains(a.el)) { if (a.el !== c.el) continue; }
      const w = Math.min(a.r, c.r) - Math.max(a.x, c.x), h = Math.min(a.b, c.b) - Math.max(a.y, c.y);
      if (w > 2 && h > 3 && a.el !== c.el) problems.push(`overlap: "${a.t}" and "${c.t}"`);
    }
    for (const el of root.querySelectorAll("*")) {
      if (el.closest(".sk, .wd-chip, .clamp2, select, .mb-input, svg, .wd-bar, .wd-meter, .face, .mb-avatar, [aria-hidden=true]")) continue;
      const cs = getComputedStyle(el);
      if (!el.textContent.trim() || cs.display === "none" || cs.display === "inline") continue;
      if (el.scrollWidth > el.clientWidth + 1 && cs.overflowX !== "visible") problems.push(`clipped sideways: ${el.className} "${el.textContent.trim().slice(0, 30)}"`);
      if (el.scrollHeight > el.clientHeight + 1 && cs.overflowY !== "visible" && cs.overflowY !== "auto" && cs.overflowY !== "scroll") problems.push(`clipped tall: ${el.className} "${el.textContent.trim().slice(0, 30)}"`);
    }
    return [...new Set(problems)].slice(0, 8);
  });

  t("costs", "Costs: nothing breaks at any text size (no sideways scroll, no overlap, no clipped text) on phone and laptop, on Costs and in All activity", async ({ newPage }) => {
    await seedTask();
    for (const size of ["phone", "laptop"]) {
      for (const text of TEXT) {
        const page = await newPage(size);
        await page.context().addInitScript((v) => { try { localStorage.setItem("mb-text-size", v); } catch {} }, text);
        await H.openApp(page, "view=activity");
        await page.waitForSelector(".wd-fig:not(:has(.sk))", { timeout: 15000 });
        if ((await page.evaluate(() => document.documentElement.getAttribute("data-text"))) !== text) throw new Error(`[${size}] the text size ${text} was not applied`);
        const plan = page.locator(".wd-plan:not(.none)");
        await plan.first().waitFor({ timeout: 15000 });
        const line = (await plan.first().locator(".wd-plabel").innerText()).replace(/\s+/g, " ");
        if (!/^Claude plan: \d+% of this week used(, resets .+)?$/.test(line)) throw new Error(`[${size} ${text}] the plan label should read like "Claude plan: 42% of this week used, resets Wed 1 AM", it reads "${line}"`);
        if (!(await plan.first().locator(".wd-meter.plan > i").count())) throw new Error(`[${size} ${text}] the plan bar should be the striped one`);
        // A plan used by 12 Bots, one with a very long name: the "Used by" line wraps (two lines, then cut) and never makes the page scroll sideways.
        const longUsed = await page.evaluate(() => { const e = document.querySelector(".wd-prow .wd-sname .wd-dim"); if (!e) return false; e.textContent = "Used by Anchor, Do-it-all, Scout, Muse, Researcher, Archivist, Coach Assistant, Newsletter Editor, Calendar Keeper, Invoice Checker, Workshop Planner, Extraordinarily Long Bot Name Here"; return true; });
        if (!longUsed) throw new Error(`[${size} ${text}] the plan row has no "Used by" line`);
        let bad = await measure(page);
        if (bad.length) throw new Error(`[${size} ${text}] Costs: ${bad.join(" | ")}`);
        await H.shot(page, `costs-${text}`);
        await H.costsAll(page);
        await page.waitForSelector(".wd-item", { timeout: 20000 });
        bad = await measure(page);
        if (bad.length) throw new Error(`[${size} ${text}] All activity: ${bad.join(" | ")}`);
        await H.shot(page, `costs-all-${text}`);
        await page.context().close();
      }
    }
  });

  t("costs", "Costs: a quiet skeleton while loading (same boxes, no jump), the numbers fill it, no motion in Calm", async ({ newPage }) => {
    await seedTask();
    for (const size of ["phone", "laptop"]) {
      const page = await newPage(size);
      await page.route(/\/api\/(tasks|usage|limits)(\?|$)/, async (route) => { await new Promise((r) => setTimeout(r, 1500)); route.continue().catch(() => {}); });
      await H.openApp(page, "view=activity");
      await page.waitForSelector(".wd-figs .sk", { timeout: 8000 });
      // The app's own page entrance moves the tiles for a moment, so measure once it has settled (the answers are held back 1.5 s), against the page's own box.
      const box = () => page.evaluate(() => { const e = document.querySelector(".wd-figs .wd-fig").getBoundingClientRect(); const p = document.querySelector(".wd").getBoundingClientRect(); return { x: Math.round(e.left - p.left), y: Math.round(e.top - p.top), w: Math.round(e.width), h: Math.round(e.height) }; });
      await page.waitForTimeout(700);
      const before = await box();
      if (await page.locator(".wd-figs .sk").count() < 3) throw new Error(`[${size}] the three tiles should show placeholders`);
      if (/spinner|Loading/i.test(await page.locator(".wd-figs").innerText())) throw new Error(`[${size}] the skeleton should have no spinner or Loading words`);
      // Only transform and opacity may move: the one sweep is a transform on a pseudo-element, and there is exactly one looping animation here.
      const loops = await page.evaluate(() => [...new Set(document.getAnimations().filter((a) => a.effect?.getComputedTiming().iterations === Infinity && a.effect.target?.closest?.(".act.wd")).map((a) => a.animationName || a.effect.target.className))]);
      if (loops.length !== 1 || loops[0] !== "cs-sweep") throw new Error(`[${size}] the only loop on Costs should be the one slow sweep, found ${JSON.stringify(loops)}`);
      await page.waitForSelector(".wd-figs:not(.loading) .wd-amt.mono", { timeout: 15000 });
      await page.waitForSelector(".wd-figs .sk", { state: "detached", timeout: 15000 }).catch(() => {});
      const after = await box();
      if (before.x !== after.x || before.y !== after.y || before.w !== after.w || Math.abs(before.h - after.h) > 10) throw new Error(`[${size}] the first tile jumped: ${JSON.stringify(before)} then ${JSON.stringify(after)}`);
      await page.context().close();
    }
    // Calm: the sweep stops.
    const calm = await newPage("laptop");
    await calm.context().addInitScript(() => { try { localStorage.setItem("mb-motion", "calm"); } catch {} });
    await calm.route(/\/api\/(tasks|usage|limits)(\?|$)/, async (route) => { await new Promise((r) => setTimeout(r, 1500)); route.continue().catch(() => {}); });
    await H.openApp(calm, "view=activity");
    await calm.waitForSelector(".wd-figs .sk", { timeout: 8000 });
    const name = await calm.evaluate(() => getComputedStyle(document.querySelector(".wd-figs .sk"), "::after").animationName);
    if (name !== "none") throw new Error(`Calm should stop the skeleton's sweep, it runs "${name}"`);
  });

  t("costs", "Costs: the top is the tiles with no task list; Check activity opens Settings > Activity, a list by day with search and filters", async ({ newPage }) => {
    const task = await seedTask();
    if (!task) return;
    for (const size of ["phone", "laptop"]) {
      const page = await newPage(size);
      await H.openApp(page, "view=activity");
      await page.waitForSelector(".wd-fig:not(:has(.sk))", { timeout: 25000 });
      // Stage 2: the latest-tasks teaser is gone from Costs; the only way to the tasks is the quiet "Check activity" link.
      if (await page.locator(".cs-trow").count()) throw new Error(`[${size}] Costs should no longer list latest tasks`);
      if (await page.locator(".wd-item, .wd-day").count()) throw new Error(`[${size}] the long list should not be on top of Costs`);
      for (const label of ["Today", "This week", "This month"]) await page.locator(".wd-fig .eyebrow", { hasText: new RegExp(`^${label}$`, "i") }).waitFor({ timeout: 8000 });
      await page.locator('[data-act="all"]', { hasText: "Check activity" }).click();
      await page.waitForSelector(".act.wd .act-find", { timeout: 15000 });
      if (!(await page.evaluate(() => MB.state.view === "settings"))) throw new Error(`[${size}] Check activity should open Settings`);
      await page.waitForSelector(".wd-day .wd-dayhead h3", { timeout: 20000 });
      await page.locator("[data-botsel]").waitFor({ timeout: 5000 });
      if (!(await page.locator("input[data-q]").count())) throw new Error(`[${size}] All activity needs a search box`);
      // The words this screen adds itself (not the names of Sprints, which are the owner's own).
      const chrome = await page.evaluate(() => [...document.querySelectorAll(".act.wd .wd-back, .act.wd .wd-tools, .act.wd .cs-search")].map((e) => e.innerText + " " + [...e.querySelectorAll("[aria-label],[placeholder]")].map((x) => (x.getAttribute("aria-label") || "") + " " + (x.getAttribute("placeholder") || "")).join(" ") + " " + [...e.querySelectorAll("select")].map((s) => s.options[0]?.text).join(" ")).join(" "));
      if (/\bproject/i.test(chrome)) throw new Error(`[${size}] the word Project is on All activity`);
      // Search: a word from a task's title finds it, nonsense finds nothing, clearing brings the list back.
      const word = (String(task.title).match(/[A-Za-z]{4,}/) || [String(task.title).slice(0, 4)])[0];
      const seen = [];
      page.on("request", (r) => { if (/\/api\/tasks\?/.test(r.url())) seen.push(r.url()); });
      await page.locator("input[data-q]").fill(word.toUpperCase());
      await H.waitFor(() => seen.some((u) => /[?&]q=/.test(u)), { what: `[${size}] the search to reach the server` });
      await page.waitForSelector(".wd-item", { timeout: 10000 });
      const hits = await page.locator(".wd-item .wd-title").allInnerTexts();
      const bot = (await page.evaluate((id) => MB.bot(id)?.name || "", task.botId)).toLowerCase();
      if (!hits.length) throw new Error(`[${size}] searching "${word}" found nothing`);
      await page.locator("input[data-q]").fill("zzzz-no-such-task-xyz");
      await page.getByText("Nothing matches").waitFor({ timeout: 10000 });
      if ((await page.locator("input[data-q]").inputValue()) !== "zzzz-no-such-task-xyz") throw new Error(`[${size}] the search box lost what was typed`);
      await page.locator('[data-act="clear"]').click();
      await page.waitForSelector(".wd-item", { timeout: 10000 });
      if (await page.locator("input[data-q]").inputValue()) throw new Error(`[${size}] Show everything should clear the search`);
      // Search by Bot name works too (server side).
      if (bot) {
        const r = await H.api("GET", `/api/tasks?q=${encodeURIComponent(bot)}&limit=5`);
        if (!(r.body.items || []).length) throw new Error(`[${size}] searching a Bot's name finds none of its tasks`);
      }
      await page.context().close();
    }
  });
};
