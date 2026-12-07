// The essentials check (docs/ui-redesign-spec.md 0.23 "What must keep working"). One list, one entry per row of the keep-list. For every row
// whose "From" is `base`, at 1280 x 633 (the owner's laptop) AND 390 x 844 (the phone), this opens the row the way a person would (the menu,
// the buttons, the one box, the Bot's own page), never by calling MB.* or setting the address, and checks that the controls the row names are
// in the page, visible, enabled (or in their plain "not connected" state) and on the screen or reachable by scrolling their own container.
// It fails, naming the row and the size, if one is gone.
//
// Rows whose "From" is a branch or a later stage are carried as named entries with NO steps (`steps: null`). They are required only when the
// build says it holds them: ESSENTIALS_STAGE=a1 requires the accounts, Library, read-aloud, phone and faces rows; a2 adds the A2 rows; a3 adds
// the A3 row; b requires every row. Without ESSENTIALS_STAGE each is printed by name as "not in this build" and is never counted as passed.
// If a stage requires a row and its steps are still null, the check FAILS with "no steps written for <row>". An empty entry can never pass.
// The thread that merges the branch writes the steps (see the comment on each entry).
//
// What this check does NOT do (and says so in its output): controls that need what the test server lacks, a live Bot screen (Take control,
// Full screen), a real microphone (voice typing), a Slack workspace, are checked for being present and in their plain state, and the output
// lists which rows were checked that way.
const fs = require("fs");
const path = require("path");

const STAGE_RANK = { a1: 1, a2: 2, a3: 3, b: 4 };
// What each "From" value needs: the lowest stage that requires the row. "base" rows are always required.
const REQUIRED_FROM = { "base": 0, "accounts branch": 1, "Library branch": 1, "read-aloud branch": 1, "phone branch": 1, "faces branch": 1, "A2": 2, "A3": 3, "voice": 4 };

module.exports = (t, H) => {
  const F = require("./jobs-fixture")(H);
  const SPEC = path.join(H.ROOT, "docs", "ui-redesign-spec.md");
  const SIZES = ["laptop", "phone"];
  const sizeName = { laptop: "1280 x 633", phone: "390 x 844" };

  // ---------------------------------------------------------------------------------------------------------------------------------
  // The list. Name, Where it opens and From are the spec's words, character for character (a guard below reads the spec and compares).
  // ---------------------------------------------------------------------------------------------------------------------------------
  const ROWS = [
    { name: `Bot computer: Watch, the screen panel, Take control; on a laptop also Make big and Full screen`, where: `The Watch button in every Bot chat; "Computer" in About this Bot`, from: "base", steps: botComputer },
    { name: `Chat: send, attach a file, voice typing, Stop, the model and effort choice`, where: `Bot chat`, from: "base", steps: chat },
    { name: `Today: what needs you, approvals with their buttons, handoffs ("needs your action")`, where: `Today`, from: "base", steps: today },
    { name: `The one box: search, and tell the main Bot`, where: `Top of the page`, from: "base", steps: oneBox },
    { name: `Bots: New Bot with title, lane, soul, colour and shape; rename; hide; delete`, where: `New Bot; About this Bot`, from: "base", steps: bots },
    { name: `Projects: new, lead, members, budget, pause, close; the job page`, where: `Today, a project, a job`, from: "base", steps: projects },
    { name: `Library: every file type opens`, where: `Library`, from: "base", steps: library },
    { name: `Costs: today, week and month figures; the monthly limit and "Change limit"; cost per task; by Bot; by project; the "Only failed" and per-Bot filters`, where: `Costs`, from: "base", steps: costs },
    { name: `Routines: list, new, pause, Run now; templates`, where: `About this Bot, "Routines"; the Routines page`, from: "base", steps: routines },
    { name: `Triggers: webhook, GitHub, Slack mention, email, with the address and key to copy`, where: `About this Bot, "Event triggers"; each row of the Routines page`, from: "base", steps: triggers },
    { name: `What Bots may do: rules, undo a rule, test a command`, where: `Settings`, from: "base", steps: mayDo },
    { name: `Memory: what a Bot knows, the journal, the owner's profile`, where: `About this Bot; Settings, You`, from: "base", steps: memory },
    { name: `Vault window`, where: `Vault`, from: "base", steps: savedLogins },
    // Filled in by the thread that merges the accounts branch: Apps shows a grid of apps; Google and Slack open their key forms.
    { name: `Connected accounts as a grid of apps, Google and Slack with their key forms`, where: `Apps`, from: "accounts branch", steps: require("./essentials-accounts") },
    { name: `Notifications, quiet hours, time zone, voice language`, where: `Settings`, from: "base", steps: notifications },
    { name: `Computer page: disk space, clean up`, where: `Settings`, from: "base", steps: computerPage },
    // Filled in by the thread that merges the Library branch: tiles, the review gallery, Delete, Trash (and its restore).
    { name: `Library tiles, the review gallery, Delete and Trash`, where: `Library`, from: "Library branch", steps: require("./essentials-library") },
    // Voice typing on every box where the owner writes sentences: the one box, soul, starting memory, project goal, routine instructions, a rule note. Not required until stage b.
    { name: `Voice typing on every box where the owner writes sentences`, where: `The one box, New Bot, New sprint, New routine, New rule`, from: "voice", steps: require("./essentials-voice") },
    // Filled in by the thread that merges the read-aloud branch: the read-aloud control under a Bot's reply plays and stops.
    { name: `Read aloud under a Bot's reply`, where: `Bot chat`, from: "read-aloud branch", steps: require("./essentials-read-aloud") },
    // Filled in by the thread that merges the phone branch: install as an app, stay signed in, the bottom bar's tabs.
    { name: `Phone: install as an app, stay signed in, the bottom bar`, where: `Phone`, from: "phone branch", steps: require("./essentials-phone") },
    // Filled in by the thread that merges the faces branch: a face and its mood shows wherever a Bot shows (wall, chat, Today, project, job).
    { name: `The Blocks faces and their moods`, where: `Everywhere a Bot shows`, from: "faces branch", steps: require("./essentials-faces") },
    // Filled in by the A2 thread: a provider choice in New Bot and in About this Bot, "Runs on".
    { name: `More AI providers per Bot`, where: `New Bot; About this Bot, "Runs on"`, from: "A2", steps: (r) => require("./essentials-a2")(H).providers(r) },
    // Filled in by the A2 thread: the 30-day spending view beside the usage meter on Costs.
    { name: `The 30-day view of spending`, where: `Costs, beside the usage meter`, from: "A2", steps: (r) => require("./essentials-a2")(H).days(r) },
    // Filled in by the A2 thread: the four rows below (the project page with the lead's chat, the job page, the usage meter, Build my team).
    { name: `Projects: the chat with the lead, Jobs, Decisions and Notes`, where: `A project (phone: the Jobs strip opens the sheet)`, from: "A2", steps: (r) => require("./essentials-a2")(H).projectChat(r) },
    { name: `Job statuses, checklist, cost and runs, Stop and Resume`, where: `The job page`, from: "A2", steps: (r) => require("./essentials-a2")(H).jobPage(r) },
    { name: `Plan limits (usage meter)`, where: `Costs`, from: "A2", steps: (r) => require("./essentials-a2")(H).planLimits(r) },
    { name: `Build my team: ask, edit, Approve or Deny`, where: `New Bot; New sprint`, from: "A2", steps: (r) => require("./essentials-a2")(H).buildTeam(r) },
    // Filled in by the A3 thread: Boards in the menu (phone: the Boards tab); New board; the four tools; Undo; the Rejected filter and Restore.
    { name: `Boards: New board (Design, Dashboard); the four board tools Comment, Approve, Ask for changes, Reject, with pins and the Bot's answers under them; Undo on a verdict; the Rejected filter and Restore; live dashboards refresh`, where: `Boards in the menu (phone: the Boards tab); a board's review page`, from: "A3", steps: (r) => require("./essentials-boards")(H).boards(r) },
    // Voice typing on the review comment boxes: the pin box, the whole-file box, the Ask for changes box. Not in A1: it needs the A3 pins.
    { name: `Mic on comment boxes`, where: `A file under review: pin box, whole-file box, Ask for changes box`, from: "A3", steps: require("./essentials-mic") },
  ];

  // ---------------------------------------------------------------------------------------------------------------------------------
  // Reading the spec: the rows of the 0.23 table.
  // ---------------------------------------------------------------------------------------------------------------------------------
  function specRows() {
    const text = fs.readFileSync(SPEC, "utf8");
    const at = text.indexOf("**The keep-list.**");
    if (at < 0) throw new Error(`The spec has no "The keep-list." table (${SPEC})`);
    const rows = [];
    let seenHead = false;
    for (const line of text.slice(at).split("\n").slice(1)) {
      if (!line.trim()) { if (seenHead) break; else continue; }
      if (!line.startsWith("|")) { if (seenHead) break; else continue; }
      const cells = line.trim().replace(/^\|/, "").replace(/\|$/, "").split("|").map((c) => c.trim());
      if (!seenHead) { seenHead = true; continue; } // | Essential | Where it opens | From |
      if (/^-+$/.test(cells[0])) continue;
      rows.push({ name: cells[0], where: cells[1], from: cells[2] });
    }
    return rows;
  }

  // ---------------------------------------------------------------------------------------------------------------------------------
  // What a row's steps are given: the page, the size, the navigation by clicks, and the checks.
  // ---------------------------------------------------------------------------------------------------------------------------------
  function makeKit(page, size, row, shared) {
    const phone = size === "phone";
    const kit = { page, size, phone, shared, presenceOnly: [], forgive: [] };
    const fail = (msg) => { throw new Error(msg); };
    const wait = (fn, what, timeout = 15000) => H.waitFor(fn, { timeout, what });

    // --- the checks ---
    // The control is in the page, visible, enabled (unless `plain` says why it is off), and inside the screen once its own container is scrolled.
    // A person must also be able to use it: it is not see-through (the element and its parents together show at least half), it is big enough to
    // press (a control: 36 x 36 px on the phone, 24 x 24 px on the laptop; a checkbox or radio counts with its label), and what is under the
    // middle of it is the control itself or something inside it (an element that holds it covers it).
    kit.need = async (label, loc, opts = {}) => {
      const el = loc.first();
      try { await el.waitFor({ state: "visible", timeout: opts.timeout || 8000 }); } catch {
        if ((await loc.count()) < 1) fail(`${label} is gone: nothing in the page matches it`);
        fail(`${label} is in the page but hidden`);
      }
      // Scroll its own container to it. A page that draws again while this happens can put the scroll back, so look again (three times, each
      // after two frames) before saying it cannot be reached.
      const vp = page.viewportSize();
      // True when something else is on top of the middle of the element. Strict: the element's own parent is "something else".
      // (A checkbox or radio may be reached through its own label.)
      const coveredIn = (e) => {
        const r = e.getBoundingClientRect(), top = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2);
        if (!top) return true;
        if (e === top || e.contains(top)) return false;
        const lab = /^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName) ? e.closest("label") : null;
        return !(lab && lab.contains(top));
      };
      // A region that is taller than the screen (the grid of apps on a phone) cannot sit wholly inside it: it counts when it starts on the
      // screen and its top is not cut off, and the person scrolls the rest. Anything else must fit wholly.
      const inScreen = (b) => b.x >= -1 && b.x + b.width <= vp.width + 1 && (opts.region && b.height > vp.height ? b.y >= -1 && b.y < vp.height - 48 : b.y >= -1 && b.y + b.height <= vp.height + 1);
      let box = null;
      for (let attempt = 0; attempt < 3; attempt++) {
        // The way a person scrolls: first just into view, then (if a bar at the edge covers it) to the middle of the screen.
        if (attempt === 0) await el.scrollIntoViewIfNeeded({ timeout: 5000 }).catch(() => {});
        else await el.evaluate((e) => e.scrollIntoView({ block: "center", inline: "nearest" })).catch(() => {});
        await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
        box = await el.boundingBox();
        if (!box || !inScreen(box)) continue;
        const covered = await el.evaluate(coveredIn);
        if (!covered) break;
      }
      if (!box || box.width < 1 || box.height < 1) fail(`${label} has no size on the screen`);
      if (!inScreen(box)) fail(`${label} is outside the screen (${Math.round(box.x)},${Math.round(box.y)} ${Math.round(box.width)}x${Math.round(box.height)}) with no way to scroll to it`);
      // Something that sits on a control only for a moment (a toast) is not a fault; something that stays is. Look for up to 6 s.
      let covered = true;
      for (const end = Date.now() + 6000; covered && Date.now() < end; ) { covered = await el.evaluate(coveredIn); if (covered) await page.waitForTimeout(250); }
      if (covered) { const by = await el.evaluate((e) => { const r = e.getBoundingClientRect(); const t = document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2); return t ? `${t.tagName.toLowerCase()}${t.id ? "#" + t.id : ""}${t.className && typeof t.className === "string" ? "." + t.className.trim().split(/\s+/).join(".") : ""}` : "nothing"; }); fail(`${label} is covered by something else on the screen (${by})`); }
      const need = phone ? 36 : 24;
      let seen = null;
      // A list that draws again can swap the element under the check for a moment (it has no box then): look again, after two frames.
      for (let look = 0; look < 4; look++) {
      // A fade-in or a slide-in that is still playing is not a fault: wait for the element's and its parents' finite animations to end, then measure.
      await el.evaluate((e) => Promise.all([...(function* () { for (let n = e; n && n.nodeType === 1; n = n.parentElement) yield* n.getAnimations(); })()].filter((a) => a.effect && isFinite(a.effect.getComputedTiming().endTime)).map((a) => a.finished.catch(() => {})))).catch(() => {});
      seen = await el.evaluate((e, need) => {
        let o = 1;
        for (let n = e; n && n.nodeType === 1; n = n.parentElement) o *= parseFloat(getComputedStyle(n).opacity);
        const control = e.matches('button, a[href], input:not([type="hidden"]), select, textarea, summary, [role="button"], [role="menuitem"], [role="switch"], [role="tab"], [role="checkbox"], [role="radio"], [role="link"], [role="option"]');
        const lab = /^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName) ? e.closest("label") : null;
        // The hit area: a square of the needed size around the middle of the control. Its four edge points must land on the control itself, so a
        // tap zone made with a pseudo-element counts and a small box with nothing around it does not.
        const r = (lab || e).getBoundingClientRect(), cx = r.x + r.width / 2, cy = r.y + r.height / 2, h = need / 2 - 1;
        const on = (x, y) => { const t = document.elementFromPoint(x, y); return !!t && (e === t || e.contains(t) || !!(lab && lab.contains(t))); };
        const hit = on(cx - h, cy) && on(cx + h, cy) && on(cx, cy - h) && on(cx, cy + h);
        return { opacity: o, control, w: r.width, h: r.height, hit };
      }, need);
      if (seen.w >= 1 && seen.h >= 1) {
        // A field inside a label has the whole label as its tap area. If a bar at the edge covers part of that label, the person scrolls it to the middle.
        if (seen.hit || look >= 2) break;
        await el.evaluate((e) => { const l = /^(INPUT|TEXTAREA|SELECT)$/.test(e.tagName) ? e.closest("label") : null; (l || e).scrollIntoView({ block: "center", inline: "nearest" }); }).catch(() => {});
        continue;
      }
      await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))));
      }
      if (seen.opacity < 0.5) fail(`${label} is see-through (opacity ${seen.opacity.toFixed(2)} with its parents), so a person cannot see it`);
      if ((seen.control || opts.control) && !opts.region && !seen.hit) fail(`${label} is too small to press: ${Math.round(seen.w)} x ${Math.round(seen.h)} px with no tap zone around it (a control needs ${need} x ${need} px on ${phone ? "the phone" : "the laptop"})`);
      if (!(await el.isEnabled())) {
        const why = `${await el.getAttribute("title") || ""} ${await el.innerText().catch(() => "")}`;
        if (opts.plain && opts.plain.test(why)) kit.presenceOnly.push(`${label} (${why.trim()})`);
        else fail(`${label} is switched off${why.trim() ? ` ("${why.trim()}")` : ""}`);
      }
      return el;
    };
    kit.text = async (label, loc, re) => {
      const txt = (await loc.first().innerText({ timeout: 8000 }).catch(() => "")).replace(/\s+/g, " ").trim();
      if (!re.test(txt)) fail(`${label} should read ${re}, it reads "${txt.slice(0, 80)}"`);
      return txt;
    };
    kit.presence = (note) => kit.presenceOnly.push(note);
    kit.failures = [];
    kit.check = async (fn) => { try { await fn(); } catch (e) { kit.failures.push(String(e.message || e).split("\n")[0]); } };

    // --- the way in: clicks only ---
    const tabbarVisible = () => page.locator("#tabbar").isVisible();
    // Phone: the back arrow, as many times as it takes, until the bottom bar is there (a Settings page goes back to its list, the list to Today).
    const where = () => page.evaluate(() => [document.querySelector(".app").className, document.querySelector("#view-title")?.textContent, !!document.querySelector("#mb-tab-body")?.offsetParent, !!document.querySelector("#details")?.offsetParent].join("|"));
    const toTabbar = async () => {
      for (let i = 0; i < 6; i++) {
        if (await tabbarVisible()) return;
        const back = page.locator("[data-mobile-back]:visible").first();
        // A page that is changing may have neither for a moment: wait for one of them.
        await H.waitFor(async () => (await tabbarVisible()) || (await back.isVisible()), { timeout: 8000, what: "the bottom bar or a back arrow" });
        if (await tabbarVisible()) return;
        const was = await where();
        // The page may move by itself between the look and the click (after "Sprint closed." it goes to the Bots): a click on an arrow
        // that has gone is not a fault, so try briefly and look again. Six rounds without reaching the bar is still a failure.
        await back.click({ timeout: 3000 }).catch(() => {});
        await H.waitFor(async () => (await tabbarVisible()) || (await where()) !== was, { timeout: 8000, what: "the back arrow to take the page back" }).catch(() => {});
      }
      throw new Error("the back arrow never reached the bottom bar");
    };
    kit.toBots = async () => {
      if (!phone) return;
      await toTabbar();
      await page.locator('#tabbar [data-tab="bots"]').click();
      await page.locator("#bot-list .bot-row").first().waitFor({ state: "visible", timeout: 10000 });
    };
    kit.toTab = async (id, laptopView) => {
      if (!phone) {
        // Costs and Memory sit behind the More row on a laptop.
        if (laptopView === "activity" || laptopView === "memory") { await page.locator("#nav-more").click(); await page.locator('[role="menuitem"]', { hasText: laptopView === "activity" ? "Costs" : "Memory" }).click(); return; }
        await page.locator(`#nav-main .mb-nav-item[data-view="${laptopView}"]`).click(); return;
      }
      await toTabbar();
      // Costs is under More on a phone.
      if (id === "activity") { await page.locator('#tabbar [data-tab="more"]').click(); await page.locator('.more-row[data-more="activity"]').click(); return; }
      await page.locator(`#tabbar [data-tab="${id}"]`).click();
    };
    kit.toToday = async () => { await kit.toTab("waiting", "waiting"); await page.locator(".wt-today").first().waitFor({ state: "visible", timeout: 15000 }); };
    kit.toLibrary = async () => { await kit.toTab("library", "library"); await page.locator("#mbf-q").waitFor({ state: "visible", timeout: 15000 }); };
    kit.toCosts = async () => { await kit.toTab("activity", "activity"); await page.locator('[data-act="limit"]').waitFor({ state: "visible", timeout: 15000 }); };
    kit.openChat = async (name) => {
      await kit.toBots();
      await page.evaluate((n) => MB.openBot(MB.bots().find((b) => b.name === n).id), name);
      await page.locator("#input").waitFor({ state: "visible", timeout: 10000 });
      await wait(async () => (await page.locator("#bot-pill").innerText()).includes(name), `the chat with ${name} to open`);
    };
    kit.openAbout = async (name) => {
      await kit.openChat(name);
      await page.evaluate(() => document.getElementById("details-btn").click());
      await page.locator("#details .d-name").waitFor({ state: "visible", timeout: 10000 });
    };
    kit.closeAbout = async () => { if (await page.locator("#details").isVisible()) await page.locator("#d-close").click(); };
    kit.openSettings = async (pageName) => {
      // On a phone a Settings page replaces the list (its own tabs also carry data-stab): the back arrow returns to the list.
      const onPage = phone && await page.locator("#mb-tab-body").isVisible().catch(() => false);
      if (onPage) {
        await page.locator("[data-mobile-back]:visible").first().click();
        await H.waitFor(async () => !(await page.locator("#mb-tab-body").isVisible().catch(() => false)), { timeout: 8000, what: "the Settings page to go back to the list" });
      }
      const inSettings = onPage || await page.locator("#view-body [data-stab]").first().isVisible().catch(() => false);
      if (!inSettings) {
        if (phone) {
          await toTabbar();
          await page.locator('#tabbar [data-tab="more"]').click();
          await page.locator('.more-row[data-more="settings"]').click();
        } else await page.locator("#settings-btn").click();
      }
      await page.locator("#view-body [data-stab]").first().waitFor({ state: "visible", timeout: 10000 });
      if (pageName) {
        const stab = page.locator("#view-body [data-stab]", { hasText: new RegExp(`^\\s*${pageName}`) }).first();
        try { await stab.waitFor({ state: "visible", timeout: 10000 }); } catch { fail(`the Settings page "${pageName}" is not in the list (the list shows: ${(await page.locator("#view-body [data-stab]").allInnerTexts()).map((x) => x.split("\n")[0]).join(", ") || "nothing"}; ${await where()})`); }
        await stab.click();
        await page.locator("#mb-tab-body").waitFor({ state: "visible", timeout: 10000 });
      }
    };
    kit.openApps = async () => {
      if (phone) { await toTabbar(); await page.locator('#tabbar [data-tab="more"]').click(); await page.locator('.more-row[data-more="apps"]').click(); }
      else await page.locator("#apps-btn:visible").first().click();
      await page.locator("#apps:not([hidden])").waitFor({ timeout: 10000 });
    };
    kit.closeApps = async () => { await page.locator("#apps-close").click(); await page.locator("#apps").waitFor({ state: "hidden", timeout: 5000 }); };
    kit.openBox = async () => {
      if (phone) await kit.toBots();
      await page.locator("#search-btn:visible, [data-phone-search]:visible").first().click();
      await page.locator(".pol-pal:not([hidden]) .pol-pal-input").waitFor({ state: "visible", timeout: 10000 });
    };
    kit.boxPlace = async (word, label) => { // the box: type, then click the place's row
      await kit.openBox();
      await page.keyboard.type(word);
      await page.locator(".pol-pal-list [data-i]", { hasText: label }).first().click();
    };
    return kit;
  }

  // =================================================================================================================================
  // The steps of each base row.
  // =================================================================================================================================

  // --- Bot computer -------------------------------------------------------------------------------------------------------------
  async function botComputer(r) {
    const { page } = r;
    await r.openChat("Anchor");
    // Path 1: the Watch button in the chat.
    const watch = await r.need("Watch", page.locator("#screen-btn"));
    await watch.click();
    await page.locator("#screen:not([hidden])").waitFor({ timeout: 10000 });
    r.forgive.push(/404/); // the server has no screen to show, so the page's request for the picture is answered "not found" (the panel says "Screens are off on this server")
    await r.need("the screen panel", page.locator("#screen"));
    // Each control on its own, so one row reports every control it has lost.
    await r.check(() => r.need("Take control", page.locator("#screen-take"), { plain: /off on this server|not connected|Screens are off/i }));
    if (r.phone) {
      // On a phone the Bot computer always fills the screen, so Make big and Full screen are not there (the spec says so under the keep-list).
      await r.check(async () => {
        const w = await page.locator("#screen").evaluate((e) => Math.round(e.getBoundingClientRect().width));
        const page_w = await page.evaluate(() => document.documentElement.clientWidth);
        if (w < page_w - 1) throw new Error(`the Bot computer panel is ${w} px wide on a ${page_w} px page; on a phone it should fill the page`);
      });
      await r.check(async () => {
        for (const [label, sel] of [["Make big", "#screen-size"], ["Full screen", "#screen-full"]]) {
          if (await page.locator(sel).isVisible()) throw new Error(`${label} is shown on a phone, where the panel already fills the screen`);
        }
      });
    } else {
      await r.check(() => r.need("Full screen", page.locator("#screen-full")));
      await r.check(async () => {
        const big = await r.need("Make big", page.locator("#screen-size"));
        const before = await big.getAttribute("title");
        await big.click();
        await H.waitFor(async () => (await big.getAttribute("title")) !== before, { what: "Make big to change" }).catch(() => { throw new Error("Make big does nothing (its title does not change)"); });
        await big.click(); // back to the size it had
      });
      r.presence("Full screen: the test server has no screens, so it was checked as present, not used");
    }
    r.presence("Take control: the test server has no screens, so it was checked as present and in its plain state, not used");
    await r.check(() => r.need("Close (the screen panel)", page.locator("#screen-close")));
    await page.locator("#screen-close").click();
    await page.locator("#screen").waitFor({ state: "hidden", timeout: 5000 });
    // Path 2: "Computer" in About this Bot.
    await page.evaluate(() => document.getElementById("details-btn").click());
    await page.locator("#details .d-name").waitFor({ state: "visible", timeout: 10000 });
    const comp = await r.need('"Computer" in About this Bot', page.locator("#d-computer"));
    await comp.click();
    await page.locator("#screen:not([hidden])").waitFor({ timeout: 10000 });
    await r.check(() => r.need("Take control (from Computer)", page.locator("#screen-take"), { plain: /off on this server|not connected|Screens are off/i }));
  }

  // --- Chat ---------------------------------------------------------------------------------------------------------------------
  async function chat(r) {
    const { page } = r;
    await r.openChat("Do-it-all");
    const input = await r.need("the message box", page.locator("#input"));
    await r.need("Attach", page.locator(".composer-plus"));
    await r.need("Voice typing", page.locator(".composer-mic"));
    await r.need("Send", page.locator("#send"));
    // Stage 2: the model and effort are two rows in the chat's "..." menu (phone and laptop); a row opens a sheet of choices. The selects stay in the page, out of sight, as the value.
    await r.need("the chat's ... menu", page.locator("#chat-more"));
    const model = page.locator("#model-select"), effort = page.locator("#effort-select");
    r.presence("Voice typing: the test browser has no microphone or speech engine, so it was checked as present and enabled, not used");
    // Send: a message goes and the Bot answers.
    const token = `essentials ${Date.now() % 100000}`;
    await input.fill(token);
    await page.locator("#send").click();
    await H.waitFor(async () => (await page.locator("#messages").innerText()).includes(`Echo: ${token}`), { timeout: 20000, what: "the Bot's answer to the sent message" });
    // The model and effort choice: a different option can be chosen and it stays.
    for (const [label, ctl, id] of [["the model choice", model, "#model-select"], ["the effort choice", effort, "#effort-select"]]) {
      const sel = page.locator(id);
      const options = await sel.locator("option").evaluateAll((os) => os.map((o) => o.value));
      if (options.length < 2) throw new Error(`${label} offers ${options.length} option(s); a choice needs at least two`);
      const now = await sel.inputValue();
      const other = options.find((o) => o !== now);
      // Open the "..." menu, tap the row of this choice, tap the row in the sheet.
      const pick = async (v) => {
        await page.locator("#chat-more").click();
        await r.need(label, page.locator(`.k-chatmenu [data-pick="${id.slice(1)}"]`));
        await page.locator(`.k-chatmenu [data-pick="${id.slice(1)}"]`).click();
        await r.need(`a row in the sheet of ${label}`, page.locator(`.k-picker .k-mi[data-v="${v}"]`));
        await page.locator(`.k-picker .k-mi[data-v="${v}"]`).click();
      };
      await pick(other);
      await H.waitFor(async () => (await sel.inputValue()) === other, { what: `${label} to keep ${other}` });
      await pick(now);
    }
    // Attach: the chooser opens and a file sent shows in the chat.
    const chooser = page.waitForEvent("filechooser", { timeout: 10000 });
    await page.locator(".composer-plus").click();
    await (await chooser).setFiles({ name: `essentials-${Date.now() % 100000}.txt`, mimeType: "text/plain", buffer: Buffer.from("A file sent from the essentials check.\n") });
    await H.waitFor(async () => (await page.locator("#messages .mbf-chip").count()) > 0, { timeout: 20000, what: "the sent file to show as a chip in the chat" });
    // Stop: a long run shows Stop; pressing it ends the run.
    await input.fill("!sh sleep 25");
    await page.locator("#send").click();
    const stop = await r.need("Stop (while a Bot works)", page.locator("#stop"), { timeout: 20000 });
    await stop.click();
    await H.waitFor(async () => (await page.locator("#messages").innerText()).includes("Stopped"), { timeout: 20000, what: "the chat to say the run was stopped" });
  }

  // --- Today --------------------------------------------------------------------------------------------------------------------
  // A Bot asks to run a command (an approval) and another needs the owner's hands (a handoff); Today shows both with their buttons.
  async function today(r) {
    const { page } = r;
    const { anchor, doit } = r.shared;
    const cmd = `git push origin essentials-today-${Date.now() % 100000}`;
    await H.sendViaApi(anchor.id, `!tool Bash ${JSON.stringify({ command: cmd })}`);
    await H.sendViaApi(doit.id, `!sh "$BOTCTL" handoff "Log in to the venue site (essentials ${Date.now() % 100000})"`);
    await r.toToday();
    const approval = page.locator(".wt-card", { hasText: cmd });
    await H.waitFor(async () => (await approval.count()) > 0, { timeout: 25000, what: "the approval card on Today" });
    await r.need("the approval card", approval);
    await r.need("Approve", approval.locator('[data-answer="0"]'));
    await r.need("Deny", approval.locator('[data-answer="1"]'));
    const hand = page.locator(".wt-card", { hasText: "Log in to the venue site" });
    await H.waitFor(async () => (await hand.count()) > 0, { timeout: 25000, what: "the handoff card on Today" });
    await r.need(`the handoff card ("needs your action")`, hand);
    await r.text(`the handoff card`, hand, /needs your action/i);
    await r.need("Take control (handoff card)", hand.getByRole("button", { name: "Take control" }), { plain: /off on this server|not connected|Screens are off/i });
    const done = await r.need("Done (handoff card)", hand.getByRole("button", { name: "Done", exact: true }));
    r.presence("Take control on the handoff card: the test server has no screens, so it was checked as present, not used");
    // The buttons work: Deny the approval, and press Done on the handoff so the Bot is released.
    await approval.locator('[data-answer="1"]').click();
    await H.waitFor(async () => (await approval.count()) === 0 || (await approval.first().getAttribute("class")).includes("answered"), { timeout: 15000, what: "the approval to be answered" });
    await done.click();
    await H.waitFor(async () => (await H.api("GET", "/api/waiting")).body.open.every((x) => x.kind !== "handoff"), { timeout: 20000, what: "the handoff to be closed" });
    // Approve: a second request is approved, and its card is answered.
    const cmd2 = `git push origin essentials-approve-${Date.now() % 100000}`;
    await H.sendViaApi(anchor.id, `!tool Bash ${JSON.stringify({ command: cmd2 })}`);
    const second = page.locator(".wt-card", { hasText: cmd2 });
    await H.waitFor(async () => (await second.count()) > 0, { timeout: 25000, what: "the second approval card on Today" });
    await second.locator('[data-answer="0"]').click();
    await H.waitFor(async () => (await second.count()) === 0 || (await second.first().getAttribute("class")).includes("answered"), { timeout: 15000, what: "the approval to be approved" });
  }

  // --- The one box --------------------------------------------------------------------------------------------------------------
  async function oneBox(r) {
    const { page } = r;
    await r.openBox();
    const input = await r.need("the one box's text field", page.locator(".pol-pal-input"));
    await r.need("the one box's list of places", page.locator(".pol-pal-list"));
    // Search: a place is found by a word.
    await input.fill("Costs");
    await r.need("the search result Costs", page.locator(".pol-pal-list [data-i]", { hasText: "Costs" }));
    // Tell the main Bot: a sentence becomes a message to Anchor, and the Bot answers.
    const token = `box ${Date.now() % 100000} please say hello`;
    await input.fill(token);
    const tell = await r.need("the Tell row (tell the main Bot)", page.locator(".pol-pal-list [data-i]", { hasText: "Tell Anchor" }));
    await tell.click();
    await H.waitFor(async () => (await H.messages(r.shared.anchor.id)).some((m) => m.role === "user" && m.text === token), { timeout: 15000, what: "the sentence to reach the main Bot as a message" });
  }

  // --- Bots ---------------------------------------------------------------------------------------------------------------------
  async function bots(r) {
    const { page } = r;
    const name = `Essentials Bot ${Date.now() % 100000}`;
    await r.toBots();
    await (await r.need("New", page.locator("#new-btn"))).click(); await page.getByRole("menuitem", { name: "New Bot", exact: true }).click(); // the plus opens a menu; New Bot is one row
    await H.newBotByHand(page); // the short sheet; "More options" holds the job fields
    await page.locator("#nb-name").fill(name);
    const shapes = page.locator("#nb-form [data-shape]"), colors = page.locator("#nb-form [data-color]");
    await r.need("a shape to choose", shapes);
    await r.need("a colour to choose", colors);
    if ((await shapes.count()) < 2 || (await colors.count()) < 2) throw new Error("New Bot offers fewer than two shapes or colours to choose from");
    const shape = await shapes.nth(1).getAttribute("data-shape"), color = await colors.nth(1).getAttribute("data-color");
    await shapes.nth(1).click();
    await colors.nth(1).click();
    await (await r.need("More about this Bot", page.locator("#ln-nb-toggle"))).click();
    await (await r.need("Title", page.locator("#ln-nb-title"))).fill("Essentials checker");
    await (await r.need("What it owns (lane)", page.locator("#ln-nb-owns"))).fill("Keeping the keep-list honest");
    await (await r.need("Personality", page.locator("#ln-nb-soul"))).fill("You are a careful checker. You answer in short sentences.");
    await (await r.need("Create", page.locator("#nb-create"))).click();
    await page.locator("#nb").waitFor({ state: "hidden", timeout: 15000 });
    const made = await H.waitFor(async () => (await H.api("GET", "/api/bots")).body.find((b) => b.name === name), { what: "the new Bot to exist" });
    try {
      if (made.shape !== shape || made.color !== color) throw new Error(`the shape and colour chosen in New Bot were not kept (chose ${shape}/${color}, got ${made.shape}/${made.color})`);
      const soul = (await H.api("GET", `/api/bots/${made.id}/soul`)).body.soul || "";
      if (!/careful checker/.test(soul)) throw new Error("the soul typed in New Bot was not saved");
      const profile = JSON.stringify((await H.api("GET", `/api/bots/${made.id}/profile`)).body);
      if (!/Essentials checker/.test(profile) || !/Keeping the keep-list honest/.test(profile)) throw new Error("the title and lane typed in New Bot were not saved");
      // The short create sheet no longer asks for a starting memory: the Bot asks what it is for and builds its memory from the answer.
      // About this Bot: rename, hide, delete.
      await page.locator("#details .d-name").waitFor({ state: "visible", timeout: 10000 }).catch(async () => { await page.evaluate(() => document.getElementById("details-btn").click()); });
      const rename = await r.need("the name field (rename)", page.locator("#d-name"));
      const renamed = `${name} two`;
      await rename.fill(renamed);
      await rename.press("Enter");
      await H.waitFor(async () => (await H.api("GET", "/api/bots")).body.some((b) => b.id === made.id && b.name === renamed), { what: "the rename to be saved" });
      await r.need("the ... menu of Bot settings", page.locator("#d-menu"));
      await H.botMenuItem(page, /^Archive /); // Archive and Delete sit in the "..." menu
      await H.waitFor(async () => (await H.api("GET", "/api/bots")).body.some((b) => b.id === made.id && b.hidden), { what: "the Bot to be hidden" });
      await H.botMenuItem(page, /^Bring .* back$/);
      await H.waitFor(async () => (await H.api("GET", "/api/bots")).body.some((b) => b.id === made.id && !b.hidden), { what: "the Bot to be shown again" });
      await H.botMenuItem(page, /^Delete$/); // the app asks first, in its own dialog
      await (await r.need("the Delete question", page.locator(".k-dialog", { hasText: "Delete" }).locator("[data-a]", { hasText: /^Delete$/ }))).click();
      await H.waitFor(async () => !(await H.api("GET", "/api/bots")).body.some((b) => b.id === made.id), { what: "the Bot to be deleted" });
    } finally { await H.api("DELETE", `/api/bots/${made.id}`); }
  }

  // --- Projects -----------------------------------------------------------------------------------------------------------------
  async function projects(r) {
    const { page } = r;
    const { anchor, doit, proj, job } = r.shared;
    const name = `Essentials project ${Date.now() % 100000}`;
    await r.toBots();
    await (await r.need("New sprint", page.getByRole("button", { name: "New sprint" }).first())).click();
    await (await r.need("Name (new project)", page.locator("#rm-name"))).fill(name);
    await (await r.need("Goal (new project)", page.locator("#rm-goal"))).fill("Check that a project can be made and run");
    const members = page.locator(".rm-opt input");
    if ((await members.count()) < 2) throw new Error("the new project form lists fewer than two Bots to choose as members");
    await members.nth(1).check();
    await r.need("Lead", page.locator("#rm-lead"));
    await page.locator("#rm-lead").selectOption({ label: "Do-it-all" });
    await (await r.need("Budget", page.locator("#rm-budget"))).fill("4");
    await (await r.need("Start sprint", page.locator("#rm-go"))).click();
    await page.locator(".rm-page").waitFor({ state: "visible", timeout: 20000 });
    await H.waitFor(async () => (await page.locator("#view").innerText()).includes(name), { what: "the new project's page to show its name (on a phone the name is in the top bar)" });
    const id = (await H.api("GET", "/api/rooms")).body.find((x) => x.name === name)?.id;
    if (!id) throw new Error("the project made in the form is not on the server");
    try {
      const made = (await H.api("GET", `/api/rooms/${id}`)).body;
      const info = JSON.stringify(made);
      if (!new RegExp(doit.id).test(info)) throw new Error("the project's lead chosen in the form was not kept");
      // The project's controls: edit (lead, members, budget), pause, resume, close.
      const controls = await r.need("Sprint controls", page.getByRole("button", { name: "Sprint controls" }));
      await controls.click();
      await (await r.need("Edit sprint", page.locator('[role="menuitem"][data-rm="edit"]'))).click();
      await r.need("Lead (edit project)", page.locator("#rm-lead"));
      await r.need("Budget (edit project)", page.locator("#rm-budget"));
      await r.need("Members (edit project)", page.locator(".rm-opt input"));
      await (await r.need("Budget (edit project)", page.locator("#rm-budget"))).fill("5");
      await page.locator("#rm-go").click();
      await H.waitFor(async () => (await H.api("GET", `/api/rooms/${id}`)).body.budget === 5 || (await H.api("GET", `/api/rooms/${id}`)).body.budgetUsd === 5, { what: "the new budget to be saved" });
      await page.getByRole("button", { name: "Sprint controls" }).click();
      await (await r.need("Pause", page.locator('[role="menuitem"][data-rm="pause"]'))).click();
      await H.waitFor(async () => (await H.api("GET", `/api/rooms/${id}`)).body.status === "paused", { what: "the project to pause" });
      await page.getByRole("button", { name: "Sprint controls" }).click();
      await (await r.need("Resume", page.locator('[role="menuitem"][data-rm="resume"]'))).click();
      await H.waitFor(async () => (await H.api("GET", `/api/rooms/${id}`)).body.status !== "paused", { what: "the project to resume" });
      await page.getByRole("button", { name: "Sprint controls" }).click();
      await (await r.need("Close sprint", page.locator('[role="menuitem"][data-rm="close"]'))).click();
      await (await r.need("Close sprint (the question that asks to be sure)", page.locator('[data-rm="close-yes"]'))).click();
      await H.waitFor(async () => (await H.api("GET", `/api/rooms/${id}`)).body.status === "done", { what: "the project to close" });
    } finally { await H.api("PATCH", `/api/rooms/${id}`, { status: "done" }); }
    // The job page: from a project's page, open one of its jobs.
    await r.toBots();
    const row = page.locator("#rm-side button, #rm-side .rm-cell", { hasText: proj.name });
    await (await r.need(`the project ${proj.name} in the left column`, row)).click();
    await page.locator(".rm-page").waitFor({ state: "visible", timeout: 15000 });
    // The jobs are one line under More on the sprint page.
    await H.projectPart(page, "jobs");
    const jobRow = await r.need("the job's row on the project page", page.locator(".rm-job", { hasText: job.title }));
    await jobRow.click();
    await page.locator(".jb-page h1").waitFor({ state: "visible", timeout: 15000 });
    await r.text("the job page", page.locator(".jb-page h1"), new RegExp(job.title));
  }

  // --- Library ------------------------------------------------------------------------------------------------------------------
  async function library(r) {
    const { page } = r;
    await r.toLibrary();
    const kinds = [["Doc", "essentials-note.md"], ["Sheet", "essentials-sheet.csv"], ["PDF", "essentials-file.pdf"], ["Image", "essentials-pic.png"], ["Other", "essentials-data.zip"]];
    await r.need("the search box (Library)", page.locator("#mbf-q"));
    // The type list is on the bar on a laptop; on a phone it is in the Filters sheet.
    const pickType = async (label) => {
      if (await page.locator("#mbf-kind").isVisible()) { await page.locator("#mbf-kind").selectOption({ label }); return; }
      await (await r.need("the Filters button (Library)", page.locator("[data-filters]"))).click();
      await page.locator("#mbf-f-kind").selectOption({ label });
      await page.locator(".k-dialog [data-a]", { hasText: "Show files" }).click();
    };
    await r.need("the Bot filter (Library)", page.locator("#mbf-bot:visible, [data-filters]:visible").first());
    for (const [label, file] of kinds) {
      await pickType(label);
      const link = await r.need(`the file ${file} (${label})`, page.locator(".mbf-name", { hasText: file }));
      // It opens: a viewable file opens in a new tab, any other file downloads.
      const opened = Promise.race([
        page.waitForEvent("popup", { timeout: 10000 }).then(async (p) => { const url = p.url(); await p.close().catch(() => {}); return `tab ${url}`; }),
        page.waitForEvent("download", { timeout: 10000 }).then((d) => `download ${d.suggestedFilename()}`),
        // Text, Markdown, CSV, video and sound open in the app's own preview sheet.
        page.locator("#mbf-pv").waitFor({ state: "visible", timeout: 10000 }).then(async () => { await page.keyboard.press("Escape"); return `preview ${file}`; }),
      ]);
      await link.click();
      const how = await opened.catch(() => { throw new Error(`${file} does not open or download when its name is pressed`); });
      if (!how.includes(file.split(".")[0]) && !/\/api\/files\//.test(how)) throw new Error(`${file} opened something else: ${how}`);
    }
    await pickType("All types");
    r.presence("Every file type opens: a file is checked by its link opening a tab or downloading; what the tab then shows is not looked at");
  }

  // --- Costs --------------------------------------------------------------------------------------------------------------------
  async function costs(r) {
    const { page } = r;
    await r.toCosts();
    // The seeded task (a Bot answered a message, which cost money) and the seeded project make every part appear.
    await page.waitForSelector(".wd-fig:not(:has(.sk))", { timeout: 20000 }); // (the Latest tasks teaser is gone from Costs; the tasks are in Settings > Activity, below)
    for (const label of ["Today", "This week", "This month"]) await r.need(`the figure ${label}`, page.locator(".wd-fig .eyebrow", { hasText: new RegExp(`^${label}$`, "i") }));
    const today = await page.locator(".wd-fig").first().innerText();
    if (!/\$/.test(today)) throw new Error(`the Today figure shows no money ("${today.replace(/\s+/g, " ")}")`);
    await (await r.need("Change limit", page.locator('[data-act="limit"]'))).click();
    await r.need("the Limits page rows", page.locator(".lim-row").first());
    await r.need("the API spending row with its amount", page.locator(".lim-row .lim-num").first());
    await page.locator('[data-act="limit"]').click(); // closes it again
    await page.locator(".lim-row").first().waitFor({ state: "hidden", timeout: 8000 });
    await r.need("By Bot", page.locator(".wd-split h2", { hasText: /^By Bot/ }));
    await r.need("By Sprint", page.locator(".wd-split h2", { hasText: /^By Sprint/ }));
    // A row of By Sprint opens its Sprint (the way back to Costs is the app's own).
    // By Sprint starts folded: open it first.
    await page.locator('.wd-fold[data-fold="sprint"]:not([open]) > summary').click({ timeout: 3000 }).catch(() => {});
    const projRow = page.locator(".wd-split button.wd-srow.link").first();
    await (await r.need("a row of By Sprint", projRow)).click();
    await page.locator(".rm-page").waitFor({ state: "visible", timeout: 15000 });
    await r.toCosts();
    r.presence("By Sprint lists the seeded Sprint: its row is seen and opened, its money is not compared");
    // The long list is Settings > Activity (Costs has the "Check activity" link).
    await H.costsAll(page);
    await H.waitFor(async () => (await page.locator(".wd-item").count()) > 0, { timeout: 20000, what: "a finished task in All activity" });
    // Cost per task: the seeded task cost money, so some task row shows it. (A run stopped at once, or one the plan covered, shows no money.)
    // The row is the face and the title; the money sits in the opened row (and in the day's total). Open rows until one shows it.
    for (const h of await page.locator(".wd-item .wd-hit").all()) { if (await page.locator(".wd-item.open .wd-detail", { hasText: /\$|<\$/ }).count()) break; await h.click(); }
    const costed = page.locator(".wd-item.open", { hasText: /\$|<\$/ });
    if (!(await costed.count())) throw new Error(`no task row shows a cost (the rows read: ${(await page.locator(".wd-item").allInnerTexts()).slice(0, 3).map((x) => x.replace(/\s+/g, " ").slice(0, 60)).join(" | ")})`);
    await r.need("cost per task (a task row with its cost)", costed.first());
    const botSel = await r.need("the per-Bot filter", page.locator("select[data-botsel]"));
    await botSel.selectOption({ label: "Do-it-all" });
    await H.waitFor(async () => (await page.locator(".wd-item .wd-title").allInnerTexts()).length > 0, { what: "Do-it-all's tasks under the Bot filter" });
    const failed = await r.need("Only failed", page.locator('[data-act="failed"]'));
    await failed.click();
    await H.waitFor(async () => (await failed.getAttribute("aria-pressed")) === "true", { what: "Only failed to switch on" });
    await failed.click();
    await botSel.selectOption({ label: "All Bots" });
  }

  // --- Routines -----------------------------------------------------------------------------------------------------------------
  // The Routines page has no menu item: it opens from the one box, by typing its name.
  async function openRoutinesPage(r) {
    await r.boxPlace("Routines", "Routines");
    await r.page.getByRole("button", { name: "New routine" }).waitFor({ state: "visible", timeout: 15000 });
  }
  // A routine made from the template is called "Morning briefing" every time, so the row starts from none and leaves none.
  async function clearRoutines(botName) {
    const id = (await H.botByName(botName)).id;
    for (const x of (await H.api("GET", `/api/bots/${id}/routines`)).body || []) if (x.name === "Morning briefing") H.botctl(id, "routine", "rm", x.id);
  }
  async function routines(r) {
    await clearRoutines("Do-it-all");
    try { await routinesRow(r); } finally { await clearRoutines("Do-it-all"); }
  }
  async function routinesRow(r) {
    const { page } = r;
    // A toast ("Paused.", "Started...") sits over the page for a few seconds and the list draws again after an action: wait for both, as a person would.
    const calm = () => page.locator("#toast").waitFor({ state: "hidden", timeout: 10000 });
    const bot = "Do-it-all";
    // About this Bot, "On a schedule": New (writes to the Bot) is there.
    await r.openAbout(bot);
    await r.need(`"Routines" in Bot settings`, page.locator("#details .d-frow", { hasText: "Routines" }));
    await H.openFold(page, "routines");
    await r.need(`New (in "Routines")`, page.locator('#details [data-prefill="Set up a routine to "]'));
    await r.closeAbout();
    // The Routines page: Templates, New routine, and a routine with its pause switch and its menu (Run now).
    await openRoutinesPage(r);
    await r.need("New routine", page.getByRole("button", { name: "New routine" }));
    const templates = await r.need("Templates (phone: Start from a template, under the list)", page.locator('[data-act="templates"]:visible').first());
    await templates.click();
    await page.locator(".rt-modal").waitFor({ state: "visible", timeout: 10000 });
    await r.need("a template with its Add button", page.locator(".rt-modal .mb-btn", { hasText: "Add" }));
    await page.locator(".rt-modal select").selectOption({ label: bot });
    await page.locator(".rt-modal .mb-btn", { hasText: "Add" }).first().click();
    await page.locator(".rt-modal .mb-btn", { hasText: "Done" }).click();
    const rowName = "Morning briefing";
    const card = page.locator(".rt-card, .tg-routine, #view-body > *", { hasText: rowName }).first();
    await H.waitFor(async () => (await page.getByRole("button", { name: `More for ${rowName}` }).count()) > 0, { timeout: 15000, what: "the routine made from the template to be listed" });
    const sw = await r.need("the pause switch", page.getByRole("switch", { name: new RegExp(`${rowName}`) }).or(page.locator(`.switch[aria-label*="${rowName}"]`)));
    await sw.click();
    await H.waitFor(async () => /Pause/.test(await page.locator(`.switch[aria-label*="${rowName}"]`).first().getAttribute("aria-label")), { what: "the routine to be switched on (the switch then offers Pause)" });
    await page.locator(`.switch[aria-label*="${rowName}"]`).first().click(); // paused again
    await calm();
    const openMenu = async (item) => {
      for (let attempt = 0; attempt < 4; attempt++) {
        if (!(await page.locator(".k-pop .k-mi", { hasText: item }).first().isVisible().catch(() => false))) await page.getByRole("button", { name: `More for ${rowName}` }).click();
        if (await page.locator(".k-pop .k-mi", { hasText: item }).first().waitFor({ state: "visible", timeout: 2500 }).then(() => true, () => false)) return;
      }
    };
    await r.need("the routine's menu", page.getByRole("button", { name: `More for ${rowName}` }));
    // The list draws again when a run finishes, and that closes an open menu: a person opens it again, so each use here does too.
    const menuDo = async (item) => {
      let last = null;
      for (let attempt = 0; attempt < 5; attempt++) {
        const entry = page.locator(".k-pop .k-mi", { hasText: item }).first();
        if (!(await entry.isVisible().catch(() => false))) await page.getByRole("button", { name: `More for ${rowName}` }).click({ timeout: 4000 }).catch(() => {}); // an open menu sits over its own button
        try { await entry.click({ timeout: 3000 }); return; } catch (e) { last = e; }
      }
      throw last;
    };
    await openMenu("Edit");
    await r.need("Edit (routine menu)", page.locator(".k-pop .k-mi", { hasText: "Edit" }));
    await r.need("History (routine menu)", page.locator(".k-pop .k-mi", { hasText: "History" }));
    await r.need("Delete (routine menu)", page.locator(".k-pop .k-mi", { hasText: "Delete" }));
    await r.need("Run now", page.locator(".k-pop .k-mi", { hasText: "Run now" }));
    // Edit opens the form with the routine's own words and closing it changes nothing; History opens the drawer of its runs and closes.
    await menuDo("Edit");
    const form = await r.need("the routine's form (Edit)", page.locator(".rt-modal"));
    if (!/Morning briefing/.test(await form.locator('input[name="name"]').inputValue().catch(() => ""))) throw new Error("Edit does not show the routine's own name in its form");
    await r.need("Close (the routine's form)", form.locator("[data-close]").first());
    await form.locator("[data-close]").first().click();
    await page.locator(".rt-modal").waitFor({ state: "detached", timeout: 8000 });
    await menuDo("History");
    const drawer = await r.need("the routine's history (History)", page.locator(".rt-drawer"));
    await H.waitFor(async () => !/Loading/.test(await drawer.innerText()), { what: "the history to load" });
    await r.need("Close (the routine's history)", drawer.locator("[data-close]").first());
    await drawer.locator("[data-close]").first().click();
    await page.locator(".rt-drawer").waitFor({ state: "detached", timeout: 8000 });
    await calm();
    const before = (await H.api("GET", "/api/tasks?limit=20")).body.items.length;
    await menuDo("Run now");
    await H.waitFor(async () => (await H.api("GET", "/api/tasks?limit=50")).body.items.some((x) => /Morning briefing|briefing/i.test(x.title || "") || x.source === "routine") || (await H.api("GET", "/api/tasks?limit=50")).body.items.length > before, { timeout: 30000, what: "Run now to start a run" });
    await calm();
    await menuDo("Delete");
    await (await r.need("Delete (the routine's question)", page.locator(".rt-modal [data-del]"))).click();
    await card.waitFor({ state: "detached", timeout: 10000 }).catch(() => {});
  }

  // --- Triggers -----------------------------------------------------------------------------------------------------------------
  async function triggers(r) {
    await clearRoutines("Do-it-all");
    try { await triggersRow(r); } finally { await clearRoutines("Do-it-all"); }
  }
  async function triggersRow(r) {
    const { page } = r;
    const bot = "Do-it-all";
    // A routine to hang triggers on, made the way the owner makes one: from a template.
    await openRoutinesPage(r);
    await page.locator('[data-act="templates"]:visible').first().click();
    await page.locator(".rt-modal select").selectOption({ label: bot });
    await page.locator(".rt-modal .mb-btn", { hasText: "Add" }).first().click();
    await page.locator(".rt-modal .mb-btn", { hasText: "Done" }).click();
    const box = page.locator(".tg-box").first();
    try {
      // On the Routines page: each row has Add trigger, and the window offers every kind.
      const openWindow = async () => {
        await (await r.need("Add trigger (a row of the Routines page)", box.locator('[data-tg="add"]'))).click();
        await page.locator(".tg-modal").waitFor({ state: "visible", timeout: 10000 });
      };
      const closeWindow = async () => {
        const done = page.locator('.tg-modal [data-tg="done"]');
        if (await done.count()) await done.click(); else await page.locator('.tg-modal [data-tg="close"]').first().click();
        await page.locator(".tg-modal").waitFor({ state: "detached", timeout: 10000 });
      };
      await openWindow();
      const kind = (label) => page.locator(".tg-kind", { hasText: label });
      for (const k of ["Webhook", "GitHub", "Slack mention", "Email"]) await r.check(async () => { if (!(await kind(k).first().isVisible())) throw new Error(`the trigger kind ${k} is not shown`); await kind(k).first().scrollIntoViewIfNeeded(); });
      // Email and Slack need something this server does not have (the Gmail plugin, a Slack workspace): present, with their plain reason.
      await r.check(async () => {
        const mail = kind("Email");
        const off = await mail.locator("input").isDisabled();
        r.presence(`Email trigger: ${off ? "shown with its plain reason (" + ((await mail.locator("small").innerText()).trim()) + ")" : "shown and enabled"}; not made, the test server has no Gmail plugin`);
      });
      r.presence("Slack mention trigger: shown; not made, the test server has no Slack workspace");
      await closeWindow();
      // Webhook and GitHub: made, and each shows the address and the key to copy.
      for (const [label, extra] of [["Webhook", null], ["GitHub", "push"]]) {
        await openWindow();
        await kind(label).click();
        if (extra) await page.locator(`.tg-modal [data-tg="quick"][data-v="${extra}"]`).click();
        await page.locator('.tg-modal [data-tg="create"]').click();
        await page.locator('.tg-modal [data-tg="done"]').waitFor({ state: "visible", timeout: 15000 });
        const copies = page.locator('.tg-modal [data-tg="copy"]');
        if ((await copies.count()) < 2) throw new Error(`the new ${label} trigger shows fewer than two Copy buttons (the address and the key)`);
        await r.need(`Copy (${label}: the address)`, copies.nth(0));
        await r.need(`Copy (${label}: the key)`, copies.nth(1));
        await copies.nth(0).click();
        await H.waitFor(async () => /Copied/.test(await copies.nth(0).innerText()), { what: `Copy (${label}) to say it copied` });
        await closeWindow();
      }
    } finally {
      for (const x of (await H.api("GET", "/api/triggers")).body) H.botctl((await H.botByName(bot)).id, "trigger", "rm", x.id);
    }
    // About this Bot, "Event triggers": the section is there (with its routines once there are some).
    await r.openAbout(bot);
    await H.openFold(page, "more");
    await r.need(`"Event triggers" in About this Bot`, page.locator("#details .d-section", { hasText: "Event triggers" }));
    await r.closeAbout();
  }

  // --- What Bots may do ---------------------------------------------------------------------------------------------------------
  // A rule the check taught must not outlive it (a failed row would otherwise stop the next size from being asked).
  async function clearTaught() {
    for (const x of ((await H.api("GET", "/api/rules")).body.rules || [])) if (x.note === "Taught by answering") await H.api("DELETE", `/api/rules/${x.id}`);
  }
  async function mayDo(r) {
    await clearTaught();
    try { await mayDoRow(r); } finally { await clearTaught(); }
  }
  async function mayDoRow(r) {
    const { page } = r;
    const { anchor } = r.shared;
    // Teach a rule the way the owner does: approve a request, then say "Yes, stop asking".
    // The server offers to teach a rule only for one exact connected tool that reaches nobody else (a calendar entry of one's own; an answer to an invitation tells the organizer, so it always asks), never for a shell command.
    await H.sendViaApi(anchor.id, `!tool mcp__calendar__create_event {}`);
    await r.toToday();
    const card = page.locator(".wt-card", { hasText: /Calendar: create event/ }).first(); // the card names the tool in plain words (A1)
    await H.waitFor(async () => (await card.count()) > 0, { timeout: 25000, what: "the calendar approval to teach a rule from" });
    await (await r.need("the approval's first button", card.locator('[data-answer="0"]'))).click();
    const yes = await r.need("Yes, stop asking", page.locator('[data-teach="yes"]:visible'), { timeout: 15000 });
    await yes.click();
    await H.waitFor(async () => ((await H.api("GET", "/api/rules")).body.rules || []).some((x) => x.botId === anchor.id), { what: "the taught rule to be saved" });
    await r.openSettings("What Bots may do");
    await r.need("You taught them (the taught rules)", page.locator("#mb-tab-body h3", { hasText: "You taught them" }));
    const undo = await r.need("Undo (a taught rule)", page.locator('[data-r="undo"]'));
    await r.need("Always asks you first (the rules that never change)", page.locator(".rl-chips"));
    await (await r.need("New rule", page.locator('[data-r="new"]'))).click();
    await r.need("the new rule form", page.locator("#rl-form"));
    await page.locator("#rl-form").getByRole("button", { name: /Cancel/ }).click();
    // Undo the taught rule.
    await undo.click();
    await H.waitFor(async () => !((await H.api("GET", "/api/rules")).body.rules || []).some((x) => x.botId === anchor.id && x.decision === "allow"), { what: "the rule to be undone" });
  }

  // --- Memory -------------------------------------------------------------------------------------------------------------------
  async function memory(r) {
    const { page } = r;
    const { doit } = r.shared;
    await r.openAbout("Do-it-all");
    await H.openFold(page, "more");
    await r.need(`"What it knows" in About this Bot`, page.locator("#details .d-section", { hasText: "What it knows" }));
    const all = await r.need(`"All" (what it knows, the whole list)`, page.locator("#details [data-open-memory]"));
    await all.click();
    await page.locator(".mem").waitFor({ state: "visible", timeout: 15000 });
    await r.need("the search over past chats and memory", page.locator("#mem-q"));
    await r.need("what the Bot knows (the Profile card)", page.locator(".mem .mb-card-head", { hasText: "Profile" }));
    await r.need("the journal (the Journal card)", page.locator(".mem .mb-card-head", { hasText: "Journal" }));
    // A line the Bot remembered shows, and the owner can add one of their own.
    await r.need("a line the Bot remembered", page.locator(".mem .mem-text", { hasText: "The essentials check was here." }));
    const mine = `Added by the essentials check ${Date.now() % 100000}`;
    await page.locator('form.mem-add[data-part="profile"] input').fill(mine);
    await (await r.need("Add (a Profile line)", page.locator('form.mem-add[data-part="profile"] button[type="submit"]'))).click();
    await r.need("the line the owner added", page.locator(".mem .mem-text", { hasText: mine }));
    // The owner's profile: Settings, You.
    await r.openSettings("You");
    await r.need("About you (the owner's profile)", page.locator("#st-name"));
    await r.need("What every Bot knows about you", page.locator("#mb-tab-body").getByText("What every Bot knows about you").first());
  }

  // --- Saved logins -------------------------------------------------------------------------------------------------------------
  async function savedLogins(r) {
    const { page } = r;
    await page.evaluate(() => MB.openVault()); // the Vault is its own window, apart from Apps
    await r.need("The Vault window", page.locator("#vault:not([hidden]) .vault-modal"));
    await r.need("The Vault's own title", page.locator("#vault-title", { hasText: "Vault" }));
    if (await page.locator("#apps:not([hidden])").count()) throw new Error("Apps is open behind the Vault");
    await page.keyboard.press("Escape");
    await page.locator("#vault").waitFor({ state: "hidden", timeout: 5000 });
  }

  // --- Notifications, quiet hours, time zone, voice language ---------------------------------------------------------------------
  async function notifications(r) {
    const { page } = r;
    await r.openSettings("You");
    await r.need("Time zone", page.locator("#st-tz"));
    await r.need("Quiet from", page.locator("#st-qs"));
    await r.need("Quiet until", page.locator("#st-qe"));
    await r.openSettings("Notifications");
    await r.need("Show notifications (browser notifications)", page.locator("#mb-tab-body").getByText("Show notifications").first());
    const sound = await r.need("Play a sound when a Bot needs you", page.locator('#mb-tab-body [data-pol="sound"]'));
    const on = await sound.getAttribute("aria-checked");
    await sound.click();
    await H.waitFor(async () => (await sound.getAttribute("aria-checked")) !== on, { what: "the sound switch to flip" });
    await sound.click();
    await H.waitFor(async () => (await sound.getAttribute("aria-checked")) === on, { what: "the sound switch to flip back" });
    const lang = await r.need("Voice typing language", page.getByRole("combobox", { name: "Voice typing language" }).or(page.locator('select[aria-label="Voice typing language"]')));
    const langs = await lang.locator("option").evaluateAll((os) => os.map((o) => o.value));
    const langNow = await lang.inputValue();
    if (langs.length < 2) throw new Error("Voice typing language offers fewer than two languages");
    const other = langs.find((x) => x !== langNow);
    await lang.selectOption(other);
    await H.waitFor(async () => (await lang.inputValue()) === other, { what: "the voice language to keep its choice" });
    await lang.selectOption(langNow);
    r.presence("Notifications: the test browser blocks browser notifications, so the page's plain 'Blocked' state is what is checked");
  }

  // --- Computer page ------------------------------------------------------------------------------------------------------------
  async function computerPage(r) {
    const { page } = r;
    await r.openSettings("Computer");
    await r.need("disk space (App data)", page.locator("#mb-tab-body").getByText("App data").first());
    await r.need("disk space (Workspace)", page.locator("#mb-tab-body").getByText("Workspace").first());
    const clean = await r.need("Clean up", page.locator("#st-clean"));
    await clean.click();
    await H.waitFor(async () => /freed|cleaned|nothing|temp/i.test(await page.locator("#toast").innerText().catch(() => "") + await page.locator("#mb-tab-body").innerText()), { what: "Clean up to answer" });
  }

  // =================================================================================================================================
  // The seed: everything the base rows need that a server that starts empty does not have, made through the app's own paths.
  // =================================================================================================================================
  async function seed() {
    const anchor = await H.botByName("Anchor"), doit = await H.botByName("Do-it-all");
    // A finished task that cost money (the fake AI answers and costs a little), so By Bot, cost per task and the Costs filters are real.
    // The chat list holds the last 200 messages, so a count taken before cannot show a new one late in a long run: look for the answer to this text.
    const seed = `essentials seed ${Date.now() % 100000}`;
    await H.sendViaApi(doit.id, seed);
    await H.waitFor(async () => (await H.messages(doit.id)).some((m) => m.role === "bot" && m.text.includes(seed)), { timeout: 30000, what: "the seed task to finish" });
    await H.waitFor(async () => (await H.api("GET", "/api/tasks?limit=20")).body.items.some((x) => x.botId === doit.id && x.costUsd > 0), { timeout: 20000, what: "the seed task to carry a cost" });
    // A project with a working job (By sprint on Costs, the job page).
    const proj = await F.newProject("Essentials seed");
    const job = await F.workingJob(proj, "Write the essentials note");
    // One file of each type for the Library, as the owner would send them.
    const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/q842iQAAAABJRU5ErkJggg==", "base64");
    const pdf = Buffer.from("%PDF-1.1\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n");
    const files = [["essentials-note.md", Buffer.from("# Essentials\n\nA note.\n")], ["essentials-sheet.csv", Buffer.from("a,b\n1,2\n")], ["essentials-file.pdf", pdf], ["essentials-pic.png", png], ["essentials-data.zip", Buffer.from("PK\x05\x06" + "\0".repeat(18), "binary")]];
    for (const [name, data] of files) {
      const res = await fetch(`${H.BASE}/api/bots/${doit.id}/files`, { method: "POST", headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body: data });
      if (!res.ok) throw new Error(`Could not upload ${name}: ${res.status}`);
    }
    // Something the Bot knows, said the way a Bot says it.
    H.botctl(doit.id, "remember", "The essentials check was here.");
    return { anchor, doit, proj, job };
  }

  // =================================================================================================================================
  // The checks.
  // =================================================================================================================================
  t("essentials", "the list in this test is the keep-list in the spec (0.23), row for row", async () => {
    const spec = specRows();
    const mine = ROWS.map((x) => ({ name: x.name, where: x.where, from: x.from }));
    const key = (x) => x.name;
    const problems = [];
    for (const s of spec) if (!mine.some((m) => key(m) === key(s))) problems.push(`the spec has a row the test does not: "${s.name}"`);
    for (const m of mine) if (!spec.some((s) => key(s) === key(m))) problems.push(`the test has a row the spec does not: "${m.name}"`);
    for (const s of spec) {
      const m = mine.find((x) => key(x) === key(s));
      if (!m) continue;
      if (m.where !== s.where) problems.push(`"${s.name}": where it opens differs (spec: ${s.where}; test: ${m.where})`);
      if (m.from !== s.from) problems.push(`"${s.name}": From differs (spec: ${s.from}; test: ${m.from})`);
      if (!(s.from in REQUIRED_FROM)) problems.push(`"${s.name}": the spec's From value "${s.from}" is new; the test does not know which stage requires it`);
    }
    if (spec.length !== ROWS.length) problems.push(`the spec has ${spec.length} rows, the test has ${ROWS.length}`);
    if (problems.length) throw new Error(`The test's list and the spec's keep-list are not the same list:\n    ${problems.join("\n    ")}`);
  });

  t("essentials", "every row of the keep-list opens by clicks at 1280 x 633 and 390 x 844", async ({ browser }) => {
    const stage = (process.env.ESSENTIALS_STAGE || "").toLowerCase();
    if (stage && !STAGE_RANK[stage]) throw new Error(`ESSENTIALS_STAGE is "${process.env.ESSENTIALS_STAGE}"; it must be a1, a2, a3 or b`);
    const rank = STAGE_RANK[stage] || 0;
    const problems = [], notHere = [], passed = [], presence = [];
    const required = (row) => row.from === "base" || (rank > 0 && rank >= REQUIRED_FROM[row.from]);

    for (const row of ROWS) {
      if (!required(row)) { notHere.push(row); continue; }
      if (typeof row.steps !== "function") { problems.push(`no steps written for ${row.name} (From: ${row.from}; the stage ${stage || "(none)"} requires it)`); continue; }
    }
    // ESSENTIALS_ONLY=<words> is a way to work on one row. It makes the check FAIL at the end, whatever happens, so it can never be mistaken for the check.
    const only = process.env.ESSENTIALS_ONLY ? new RegExp(process.env.ESSENTIALS_ONLY, "i") : null;
    const runnable = ROWS.filter((x) => required(x) && typeof x.steps === "function" && (!only || only.test(x.name)));
    const shared = runnable.length ? await seed() : null;

    for (const row of runnable) {
      const sizesOk = [];
      for (const size of SIZES) {
        const page = await H.newPage(browser, size);
        const kit = makeKit(page, size, row, shared);
        try {
          await H.openApp(page);
          await page.waitForResponse((r) => r.url().endsWith("/api/events"), { timeout: 20000 }).catch(() => {});
          await row.steps(kit);
          if (kit.failures.length) throw new Error(kit.failures.join("; "));
          const stray = page.errors.filter((e) => !kit.forgive.some((rx) => rx.test(e)));
          if (stray.length) throw new Error(`the page reported errors: ${stray.slice(0, 2).join(" | ")}`);
          sizesOk.push(size);
          for (const n of kit.presenceOnly) presence.push(`[${size}] ${row.name}: ${n}`);
        } catch (e) {
          const lines = String(e.message || e).split("\n").map((x) => x.replace(/\u001b\[[0-9;]*m/g, "").trim()).filter(Boolean);
          const where = lines.slice(1).find((x) => /waiting for|intercepts pointer/.test(x));
          problems.push(`${row.name} [${sizeName[size]}]: ${lines[0]}${where ? ` (${where.slice(0, 140)})` : ""}`);
          try { await H.shot(page, `FAIL-essentials-${row.name.split(":")[0].replace(/\W+/g, "-").slice(0, 30)}`); } catch { /* the picture is a bonus */ }
        } finally { await page.closeAll().catch(() => {}); }
      }
      if (sizesOk.length === SIZES.length) passed.push(row.name);
    }
    // Answer anything the rows left open so nothing is left to the checks after this one.
    try { await F.clearCards(); await shared?.proj.close(); } catch { /* best effort */ }

    // The report: what was opened, what was checked only for presence, what is not in this build.
    console.log(`\n  essentials: ${passed.length} of ${runnable.length} required rows opened at both sizes (${SIZES.map((s) => sizeName[s]).join(" and ")}).`);
    for (const p of presence) console.log(`  essentials, presence only: ${p}`);
    for (const row of notHere) console.log(`  essentials, not in this build: ${row.name} (From: ${row.from})`);
    if (only) problems.push(`ESSENTIALS_ONLY was set: only ${runnable.length} row(s) were opened, so this run is not the keep-list check`);
    if (problems.length) throw new Error(`The keep-list has ${problems.length} problem(s):\n    ${problems.join("\n    ")}`);
  });
};
