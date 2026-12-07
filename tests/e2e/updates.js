// The Install button (Settings > Computer > Updates), at a laptop and a phone width. The checks write the helper's status file into the
// dev server's update folder (E2E_UPDATE_DIR, set by scripts/e2e.sh) and look at the page. Nothing installs: the "helper" is this file.
const fs = require("fs");
const path = require("path");

module.exports = (t, H) => {
  const DIR = process.env.E2E_UPDATE_DIR;
  const GOOD = "feeba6753f6a69181cf6b2c8f18e664197341225";
  const OLD = "1111111111111111111111111111111111111111";
  const PREV = "2222222222222222222222222222222222222222";
  const steps = (states) => ["Getting the new version", "Building it", "Trying it on a copy of your data", "Backing up your data", "Installing it", "Checking that it works"]
    .map((text, i) => ({ id: ["download", "build", "test", "backup", "install", "health"][i], text, state: states[i] || "todo" }));
  const base = (over) => ({ state: "idle", updatedAt: 1, current: OLD, available: null, steps: [], ...over });
  const ready = { commit: GOOD, title: "Tidy pass and freeze fixes", notes: ["Tidier screens", "Fewer phone freezes"], notIncluded: ["Voice calls"], signed: "abc1234" + "0".repeat(33) };

  const need = () => { if (!DIR) H.skip("E2E_UPDATE_DIR is not set (run through scripts/e2e.sh)"); };
  const status = (s) => { fs.mkdirSync(path.join(DIR, "inbox"), { recursive: true }); fs.writeFileSync(path.join(DIR, "status.json"), JSON.stringify(s)); };
  const clear = () => { for (const f of ["status.json", "inbox/request.json"]) fs.rmSync(path.join(DIR, f), { force: true }); };
  const sideways = (page) => page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);

  async function open(page) {
    await H.openApp(page);
    await page.evaluate(() => MB.openSettings("updates"));
    await page.locator(".up").waitFor({ state: "visible", timeout: 10000 });
    await page.waitForFunction(() => !/Loading\.\.\./.test(document.querySelector(".up")?.innerText || "Loading..."), null, { timeout: 10000 });
  }
  // How many Bots are working comes from the live app, not from the status file: the check sets it in the answer.
  const bots = (page, n) => page.route("**/api/update", async (route) => {
    if (route.request().method() !== "GET") return route.continue();
    try {
      const r = await route.fetch();
      const j = await r.json();
      j.busyBots = n;
      await route.fulfill({ response: r, json: j });
    } catch (_) {}
  });
  const text = (page) => page.locator(".up").innerText();

  for (const size of ["laptop", "phone"]) {
    t("updates", `not set up says so calmly (${size})`, async (ctx) => {
      need(); clear();
      const page = await ctx.newPage(size);
      await open(page);
      const s = await text(page);
      if (!/isn't set up on this server yet/.test(s)) throw new Error(`Expected the not-set-up line, saw: ${s}`);
      if (await page.locator('[data-up="install"]').count()) throw new Error("An Install button shows although nothing is set up");
      await page.waitForTimeout(800); await H.shot(page, "updates-not-set-up");
    });

    t("updates", `a ready version lists what is and is not in it; Cancel does nothing; the confirm drops one request (${size})`, async (ctx) => {
      need(); clear(); status(base({ available: ready }));
      const page = await ctx.newPage(size);
      await open(page);
      const s = await text(page);
      for (const w of ["Tidy pass and freeze fixes", "What's in it", "Tidier screens", "What's not in it", "Voice calls", "Reviewed version abc1234"]) if (!s.includes(w)) throw new Error(`Missing "${w}" in: ${s}`);
      if (await sideways(page)) throw new Error(`The page scrolls sideways at ${size}`);
      await page.waitForTimeout(800); await H.shot(page, "updates-ready");
      await page.locator('[data-up="install"]').click();
      await page.locator(".st-confirm").waitFor({ state: "visible" });
      const c = await page.locator(".st-confirm").innerText();
      if (!/Install version abc1234\?/.test(c) || !/backed up first/.test(c) || !/off for several minutes/.test(c)) throw new Error(`Confirm text is off: ${c}`);
      await page.waitForTimeout(800); await H.shot(page, "updates-confirm");
      await page.locator('[data-up="no"]').click();
      await page.waitForTimeout(400);
      if (fs.existsSync(path.join(DIR, "inbox", "request.json"))) throw new Error("Cancel still dropped a request");
      if (!(await page.locator('[data-up="install"]').isVisible())) throw new Error("Install did not come back after Cancel");
      await page.locator('[data-up="install"]').click();
      await page.locator('[data-up="yes"]').click();
      const req = await H.waitFor(() => { try { return JSON.parse(fs.readFileSync(path.join(DIR, "inbox", "request.json"), "utf8")); } catch { return null; } }, { what: "the request file" });
      if (req.action !== "install" || req.commit !== GOOD) throw new Error(`Wrong request: ${JSON.stringify(req)}`);
    });

    t("updates", `the busy title is the update's name, and a go-back says the date (${size})`, async (ctx) => {
      need(); clear(); status(base({ state: "installing", target: GOOD, available: ready, steps: steps(["done", "doing"]) }));
      const page = await ctx.newPage(size);
      await open(page);
      let s = await text(page);
      if (!s.includes("Installing: Tidy pass and freeze fixes")) throw new Error(`Busy title: ${s}`);
      status(base({ state: "installing", target: GOOD, previous: PREV, previousAt: Date.parse("2026-11-21T12:00:00Z") / 1000, steps: [{ id: "install", text: "Going back to the earlier version", state: "doing" }] }));
      await open(page);
      s = await text(page);
      if (!/Going back to the version from Nov 2[01]/.test(s) || /Installing:/.test(s)) throw new Error(`Go-back title: ${s}`);
    });

    t("updates", `after a failure that was not the version's fault the button says Try again and the did-not-work line stays away (${size})`, async (ctx) => {
      need(); clear(); status(base({ state: "failed", target: GOOD, available: ready, code: "no_connection", message: "x" }));
      let page = await ctx.newPage(size);
      await open(page);
      let b = await page.locator('[data-up="install"]');
      if ((await b.innerText()) !== "Try again" || /primary/.test(await b.getAttribute("class"))) throw new Error("Try again is not a standard button");
      if ((await text(page)).includes("did not work.")) throw new Error("The did-not-work line shows for a connection problem");
      await page.close();
      status(base({ state: "rolled_back", target: GOOD, available: ready, code: "rolled_back", message: "x" }));
      page = await ctx.newPage(size);
      await open(page);
      if (!(await text(page)).includes("This is the version that did not work.")) throw new Error("The did-not-work line is missing after a rollback");
      await page.close();
    });

    t("updates", `while it installs the six steps show in plain words (${size})`, async (ctx) => {
      need(); clear(); status(base({ state: "installing", target: GOOD, steps: steps(["done", "done", "doing"]) }));
      const page = await ctx.newPage(size);
      await open(page);
      const s = await text(page);
      for (const w of ["Installing the new version", "Getting the new version", "Building it", "Trying it on a copy of your data", "Backing up your data", "Installing it", "Checking that it works"]) if (!s.includes(w)) throw new Error(`Missing "${w}"`);
      if (await page.locator(".up-step.doing").count() !== 1 || await page.locator(".up-step.done").count() !== 2) throw new Error("The step states are not drawn");
      if (await page.locator('[data-up="install"]').count()) throw new Error("Install shows while installing");
      await page.waitForTimeout(800); await H.shot(page, "updates-installing");
      // The page follows the helper: the file moves on and the page changes without a reload.
      status(base({ state: "installing", target: GOOD, steps: steps(["done", "done", "done", "done", "doing"]) }));
      await page.waitForFunction(() => document.querySelectorAll(".up-step.done").length === 4, null, { timeout: 12000 });
    });

    t("updates", `a rolled back install is told calmly and Go back shows only when it can (${size})`, async (ctx) => {
      need(); clear();
      const msg = "Something was wrong, so the app went back to the version you had. Nothing was lost.";
      status(base({ state: "rolled_back", target: GOOD, message: msg, available: ready, steps: steps(["done", "done", "done", "done", "done", "failed"]) }));
      const page = await ctx.newPage(size);
      await open(page);
      if (!(await text(page)).includes(msg)) throw new Error("The message is missing");
      if (await page.locator('[data-up="undo"]').count()) throw new Error("Go back shows without an earlier version");
      await page.waitForTimeout(800); await H.shot(page, "updates-rolled-back");
      status(base({ state: "done", target: GOOD, current: GOOD, message: "Version feeba67 is installed.", previous: PREV }));
      await page.waitForSelector('[data-up="undo"]', { timeout: 12000 });
      await page.waitForTimeout(800); await H.shot(page, "updates-done-undo");
      await page.locator('[data-up="undo"]').click();
      await page.locator('[data-up="yes"]').click();
      const req = await H.waitFor(() => { try { return JSON.parse(fs.readFileSync(path.join(DIR, "inbox", "request.json"), "utf8")); } catch { return null; } }, { what: "the undo request" });
      if (req.action !== "undo") throw new Error(`Wrong request: ${JSON.stringify(req)}`);
    });
  }


  const MIN = "The app is off for about";
  t("updates", "honest times: measured when known, \"several minutes\" when not", async (ctx) => {
    need(); clear(); status(base({ available: ready, lastBuildSecs: 540, lastOffSecs: 150 }));
    const page = await ctx.newPage("laptop");
    await open(page);
    const s = await text(page);
    if (!s.includes("Getting it ready takes about 9 minutes. The app keeps working meanwhile.")) throw new Error(`Build time missing: ${s}`);
    await page.locator('[data-up="install"]').click();
    const c = await page.locator(".st-confirm").innerText();
    if (!c.includes(`${MIN} 3 minutes while it backs up and restarts.`)) throw new Error(`Off time missing: ${c}`);
    status(base({ available: ready }));
    await page.reload(); await open(page);
    const u = await text(page);
    if (!u.includes("Getting it ready takes several minutes.")) throw new Error(`Unknown build time not honest: ${u}`);
  });

  t("updates", "result sentences come from the code; rolled back says Nothing was lost, rolled back with data does not; unknown code falls back to the message", async (ctx) => {
    need(); clear();
    const page = await ctx.newPage("laptop");
    status(base({ state: "rolled_back", code: "rolled_back", message: "server words", target: GOOD, available: ready }));
    await open(page);
    let s = await text(page);
    if (!s.includes("went back to the version you had. Nothing was lost.") || s.includes("server words")) throw new Error(`rolled_back: ${s}`);
    status(base({ state: "rolled_back", code: "rolled_back_data", message: "server words", target: GOOD, available: ready }));
    await page.waitForFunction(() => /put back from the backup/.test(document.querySelector(".up").innerText), null, { timeout: 12000 });
    s = await text(page);
    if (/Nothing was lost/.test(s) || !/separate folder/.test(s)) throw new Error(`rolled_back_data: ${s}`);
    status(base({ state: "failed", code: "brand_new_code", message: "A sentence the server wrote.", target: GOOD, available: ready }));
    await page.waitForFunction(() => /A sentence the server wrote\./.test(document.querySelector(".up").innerText), null, { timeout: 12000 });
    status(base({ state: "failed", code: "failed", target: GOOD, available: ready }));
    await page.waitForFunction(() => /Tell your lead Bot/.test(document.querySelector(".up").innerText), null, { timeout: 12000 });
  });

  t("updates", "the go-back row names the date of the earlier version, and Bots lines are whole sentences", async (ctx) => {
    need(); clear();
    const at = Math.floor(Date.UTC(2026, 10, 21, 18, 0, 0) / 1000);
    status(base({ current: GOOD, previous: PREV, previousAt: at, checkedAt: 1 }));
    const page = await ctx.newPage("laptop", { timezoneId: "America/Mexico_City", locale: "en-US" });
    await open(page);
    const b = await page.locator('[data-up="undo"]').innerText();
    if (b !== "Go back to the version from Nov 21") throw new Error(`Go back says: ${b}`);
    status(base({ current: GOOD, previous: PREV, checkedAt: 1 }));
    await page.waitForFunction(() => /earlier version/.test(document.querySelector('[data-up="undo"]')?.innerText || ""), null, { timeout: 12000 });
    // Bots lines: 0, 1, many
    for (const [n, want] of [[0, null], [1, "1 Bot is working right now. Its task stops at the restart; ask it again after."], [3, "3 Bots are working right now. Their tasks stop at the restart; ask them again after."]]) {
      status(base({ available: ready }));
      await page.unrouteAll(); await bots(page, n);
      await page.reload(); await page.evaluate(() => MB.openSettings("updates")); await page.locator('[data-up="install"]').click();
      const c = await page.locator(".st-confirm").innerText();
      if (want ? !c.includes(want) : /working right now/.test(c)) throw new Error(`Bots line for ${n}: ${c}`);
    }
  });

  t("updates", "a long title and five long notes do not overflow (phone and laptop)", async (ctx) => {
    need(); clear();
    const long = "Everything-in-one-very-long-name-without-spaces-".repeat(3);
    const notes = Array.from({ length: 5 }, (_, i) => `Note ${i + 1}: ${"a long sentence about a change that wraps over several lines. ".repeat(3)}${long}`);
    status(base({ available: { ...ready, title: `A very long title ${long}`, notes, notIncluded: notes.slice(0, 2) } }));
    for (const size of ["phone", "laptop"]) {
      const page = await ctx.newPage(size);
      await open(page);
      if (await sideways(page)) throw new Error(`The page scrolls sideways at ${size}`);
      const over = await page.evaluate(() => [...document.querySelectorAll(".up *")].filter((e) => e.getBoundingClientRect().right > document.querySelector(".up").getBoundingClientRect().right + 1).length);
      if (over) throw new Error(`${over} elements stick out of the page at ${size}`);
    }
  });

  // Pictures for the design review: 412 x 915 phone and 1280 x 633 laptop, light, three text sizes, long title and five long notes.
  t("updates", "pictures: ready, installing, rolled back, up to date at three text sizes", async (ctx) => {
    need(); clear();
    const notes = Array.from({ length: 5 }, (_, i) => `Note ${i + 1}: a change that is written as a whole sentence and wraps on a phone, so you can see the room around it`);
    const states = {
      ready: base({ available: { ...ready, title: "Tidy pass, freeze fixes and a much longer title to see it wrap", notes, notIncluded: ["Voice calls", "Slack changes"] }, lastBuildSecs: 540, lastOffSecs: 150, previous: PREV, previousAt: 1795000000, current: OLD }),
      installing: base({ state: "installing", target: GOOD, steps: steps(["done", "done", "doing"]) }),
      "rolled-back": base({ state: "rolled_back", code: "rolled_back_data", target: GOOD, available: ready, steps: steps(["done", "done", "done", "done", "done", "failed"]) }),
      "up-to-date": base({ current: GOOD, checkedAt: 1, previous: PREV, previousAt: 1795000000 }),
    };
    for (const size of ["phone", "laptop"]) {
      const page = await ctx.newPage(size);
      if (size === "phone") await page.setViewportSize({ width: 412, height: 915 });
      await bots(page, 2);
      await H.openApp(page);
      await page.evaluate(() => MB.setTheme && MB.setTheme("light"));
      for (const text of ["mockup", "large", "larger"]) {
        await page.evaluate((v) => MB.setTextSize(v), text);
        for (const [name, st] of Object.entries(states)) {
          status(st);
          await page.evaluate(() => MB.openSettings("updates"));
          await page.locator(".up").waitFor({ state: "visible" });
          await page.waitForFunction((n) => n !== "installing" || document.querySelector(".up-step"), name, { timeout: 8000 });
          await page.waitForTimeout(600);
          await page.evaluate(() => document.querySelector(".up").closest("section, .st-sec, .sbody > *")?.scrollIntoView({ block: "start" }) || document.querySelector(".up").scrollIntoView({ block: "start" }));
          if (await sideways(page)) throw new Error(`Sideways scroll: ${size} ${text} ${name}`);
          await H.shot(page, `updates-${name}-${text === "mockup" ? "normal" : text}`);
          if (name === "ready") { await page.locator('[data-up="install"]').click(); await page.waitForTimeout(400); await page.evaluate(() => document.querySelector(".st-confirm")?.scrollIntoView({ block: "nearest" })); await page.waitForTimeout(300); await H.shot(page, `updates-confirm-${text === "mockup" ? "normal" : text}`); await page.locator('[data-up="no"]').click(); }
        }
      }
    }
  });

  t("updates", "tidy: only the seven text sizes and weights 400/600/700, words on one left edge with the cards above", async (ctx) => {
    need(); clear(); status(base({ available: ready, state: "idle", previous: PREV, previousAt: 1795000000 }));
    for (const size of ["phone", "laptop"]) {
      const page = await ctx.newPage(size);
      await open(page);
      const bad = await page.evaluate(() => {
        const rem = parseFloat(getComputedStyle(document.documentElement).fontSize), ok = [12, 13, 14, 16, 18, 20, 24, 30].map((x) => x / 16), out = [];
        document.querySelectorAll(".up *").forEach((e) => {
          if (![...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim())) return;
          const cs = getComputedStyle(e), r = parseFloat(cs.fontSize) / rem;
          if (!ok.some((x) => Math.abs(x - r) < .006) || ![400, 600, 700].includes(+cs.fontWeight)) out.push(`${e.className || e.tagName} ${r.toFixed(3)} w${cs.fontWeight}`);
        });
        return out;
      });
      if (bad.length) throw new Error(`Off the scale at ${size}: ${[...new Set(bad)].join("; ")}`);
      // The words in the Updates card start where the words in the cards above start (card edge + 14).
      const edge = await page.evaluate(() => { const c = document.querySelector(".up .d-card"), t = c.querySelector(".up-title"); return t.getBoundingClientRect().left - c.getBoundingClientRect().left; });
      if (Math.abs(edge - 15) > 1.5) throw new Error(`Words start ${edge}px inside the card at ${size}, wanted 14 plus the line`);
    }
  });

  t("updates", "up to date shows the version and Check now (laptop, larger text)", async (ctx) => {
    need(); clear(); status(base({ current: GOOD, checkedAt: 1 }));
    const h = (await H.api("GET", "/healthz")).body;
    const wantVer = (h && h.commit) ? String(h.commit).slice(0, 7) : "feeba67";
    const page = await ctx.newPage("laptop");
    await H.openApp(page);
    await page.evaluate(() => { MB.setTextSize("larger"); MB.openSettings("updates"); });
    await page.locator(".up").waitFor({ state: "visible" });
    const s = await text(page);
    if (!/You have the newest approved version/.test(s) || !s.includes(wantVer)) throw new Error(`Saw: ${s}`);
    await page.waitForTimeout(800); await H.shot(page, "updates-up-to-date-larger");
    await page.evaluate(() => MB.setTextSize("mockup"));
    await page.locator('[data-up="check"]').click();
    const req = await H.waitFor(() => { try { return JSON.parse(fs.readFileSync(path.join(DIR, "inbox", "request.json"), "utf8")); } catch { return null; } }, { what: "the check request" });
    if (req.action !== "check") throw new Error(`Wrong request: ${JSON.stringify(req)}`);
  });

  t("updates", "a Bot cannot ask for an install, and a never-install version is refused", async () => {
    need(); clear(); status(base({ available: ready }));
    const bots = (await H.api("GET", "/api/bots")).body;
    const r = await fetch(`http://127.0.0.1:${process.env.E2E_PORT || "3112"}/api/update/install`, {
      method: "POST", headers: { Authorization: "Bearer dev-bot-token-0123456789", "Content-Type": "application/json" }, body: JSON.stringify({ commit: GOOD, from: bots[0].id }),
    });
    if (r.status !== 403) throw new Error(`A Bot got ${r.status}, wanted 403`);
    const b = await H.api("POST", "/api/update/install", { commit: "4904148" + "0".repeat(33) });
    if (b.status !== 400) throw new Error(`A never-install version got ${b.status}, wanted 400`);
    if (fs.existsSync(path.join(DIR, "inbox", "request.json"))) throw new Error("A request was dropped");
    clear();
  });
};
