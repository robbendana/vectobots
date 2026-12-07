// Chat finishing moment, "I'll remember" chip, and the Sprint finish card. Each is checked at both screen widths and all three text sizes.
module.exports = (t, H) => {
  const SIZES = ["mockup", "large", "larger"];
  const view = (size) => (size === "phone" ? ["phone", "desktop"] : ["desktop"]);
  const noSideways = (page, what) => page.evaluate(() => {
    const m = document.getElementById("messages");
    return document.documentElement.scrollWidth <= innerWidth + 1 && m.scrollWidth <= m.clientWidth + 1;
  }).then((ok) => { if (!ok) throw new Error(`${what} scrolls sideways`); });
  const inView = async (page, loc, what) => {
    await loc.scrollIntoViewIfNeeded();
    const b = await loc.boundingBox();
    const vw = page.viewportSize().width;
    if (!b || b.x < -1 || b.x + b.width > vw + 1) throw new Error(`${what} is not fully in view (${JSON.stringify(b)})`);
    return b;
  };
  const stamp = Date.now().toString(36);
  const line = `Finish check ${stamp} likes tea.`;

  t("finish", "a finished task ends on one result card with time and cost, and the Bot's saved line shows I'll remember with Undo, at every text size", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    await H.sendViaApi(bot.id, `!sh botctl remember "${line}"; mkdir -p out; echo made > out/finish-report.txt; botctl share out/finish-report.txt`); // it also shares a file, so it counts as a job and ends on the green card
    await H.waitFor(async () => {
      const r = await H.api("GET", `/api/memory/saved/${bot.id}`);
      return r.ok && r.body.some((x) => x.text === line);
    }, { what: "the saved line to be listed by the server", timeout: 30000 });
    const saved = (await H.api("GET", `/api/memory/saved/${bot.id}`)).body.find((x) => x.text === line);
    if (!saved.msg || !saved.raw || !saved.scope) throw new Error(`The saved line lacks its message, text or scope: ${JSON.stringify(saved)}`);
    for (const dev of ["phone", "desktop"]) {
      for (const size of SIZES) {
        const page = await newPage(dev);
        await page.addInitScript((s) => { try { localStorage.setItem("mb-text-size", s); } catch {} }, size);
        await H.openApp(page);
        await H.openChat(page, "Do-it-all");
        const chip = page.locator(".remember-chip", { hasText: line }).first();
        await chip.waitFor({ state: "visible", timeout: 15000 });
        if (!(await chip.innerText()).includes("I'll remember:")) throw new Error("The chip should start with I'll remember:");
        await inView(page, chip, "the chip");
        const undo = chip.locator("[data-undo-memory]");
        const ub = await inView(page, undo, "Undo");
        if (ub.height < 43) throw new Error(`Undo is only ${ub.height}px tall`);
        const card = page.locator(".finish-card:not(.sprint)").last();
        await card.waitFor({ state: "visible", timeout: 15000 });
        const meta = (await card.locator(".fc-meta").innerText()).trim();
        if (!/^Done( in .+)?( · .+)?$/.test(meta)) throw new Error(`The card should read "Done in <time> · <cost>", got "${meta}"`);
        await inView(page, card, "the finish card");
        await noSideways(page, `Chat at ${size} on ${dev}`);
        // Calm turns the burst off.
        const calm = await page.evaluate(() => {
          document.documentElement.setAttribute("data-motion", "calm");
          const b = document.querySelector(".fc-badge");
          const x = document.createElement("span"); x.className = "fc-burst"; b.appendChild(x);
          const d = getComputedStyle(x).display; x.remove();
          document.documentElement.removeAttribute("data-motion");
          return d;
        });
        if (calm !== "none") throw new Error("The burst should be off in Calm");
        await H.shot(page, `chat-finish-${size}`);
        await page.close();
      }
    }
    // Undo takes the line back for good.
    const page = await newPage("desktop");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    const chip = page.locator(".remember-chip", { hasText: line }).first();
    await chip.waitFor({ state: "visible", timeout: 15000 });
    await chip.locator("[data-undo-memory]").click();
    await page.locator(".remember-chip", { hasText: line }).waitFor({ state: "detached", timeout: 8000 });
    const after = (await H.api("GET", `/api/memory/saved/${bot.id}`)).body;
    if (after.some((x) => x.text === line)) throw new Error("The server still lists the line after Undo");
  });

  t("finish", "a finished Sprint shows one card: result, time, cost, and the Keep / Let go block with Let go chosen", async ({ newPage }) => {
    const bot = await H.botByName("Do-it-all");
    const sprint = (state) => ({ id: "r1", name: "Launch week", goal: "Ship", status: "done", createdAt: 1000000, updatedAt: 1125000, spent: 0.42, result: { fileId: null, name: "", summary: "The plan is ready." },
      sprintBots: [{ id: "x1", name: "Ada the researcher with a long name", color: "#3b82f6", shape: "visor", state, bringBackUntil: Date.now() + 86400000 }, { id: "x2", name: "Bo", color: "#ef4444", shape: "ring", state: "pending", bringBackUntil: 0 }] });
    for (const dev of ["phone", "desktop"]) {
      for (const size of SIZES) {
        const page = await newPage(dev);
        await page.addInitScript((s) => { try { localStorage.setItem("mb-text-size", s); } catch {} }, size);
        let state = "pending";
        // The lead's finish message is added to the real chat, and the Sprint is served from stubs.
        await page.route(`**/api/bots/${bot.id}/messages`, async (r) => {
          if (r.request().method() !== "GET") return r.continue();
          const real = await (await r.fetch()).json();
          const list = Array.isArray(real) ? real : real.items || [];
          list.push({ id: 987654321, botId: bot.id, role: "bot", text: "The sprint Launch week is done. The plan is ready.", at: 1125000 });
          r.fulfill({ json: list });
        });
        await page.route("**/api/rooms", (r) => (r.request().method() === "GET" ? r.fulfill({ json: [sprint(state)] }) : r.continue()));
        await page.route("**/api/rooms/r1", (r) => r.fulfill({ json: sprint(state) }));
        await page.route("**/api/rooms/r1/bots", (r) => { state = "let_go"; r.fulfill({ json: { ok: true, sprintBots: sprint("let_go").sprintBots.map((b) => ({ ...b, state: b.id === "x2" ? "kept" : "let_go" })) } }); });
        await H.openApp(page);
        await H.openChat(page, "Do-it-all");
        const sc = page.locator(".finish-card.sprint");
        await sc.waitFor({ state: "visible", timeout: 15000 });
        if ((await page.locator(".finish-card.sprint").count()) !== 1) throw new Error("There should be exactly one Sprint card");
        const txt = await sc.innerText();
        if (!txt.includes("Sprint done: Launch week") || !txt.includes("Done in 2 min · $0.42") || !txt.includes("The plan is ready.")) throw new Error(`Sprint card words wrong: ${txt}`);
        if (/project|room|30 days/i.test(txt)) throw new Error("The card must say Sprint, never Project, Room or 30 days");
        const on = await sc.locator(".sb-opt.on").allInnerTexts();
        if (on.join() !== "Let go,Let go") throw new Error(`Let go should be the default for every Sprint Bot, got ${on}`);
        await sc.locator('.sb-row[aria-label^="Bo"] [data-k="keep"], .sb-row:has(.sb-name:text-is("Bo")) [data-k="keep"]').first().click();
        if ((await sc.locator('.sb-row:has(.sb-name:text-is("Bo")) .sb-opt.on').innerText()) !== "Keep") throw new Error("Keep did not stick");
        for (const b of await sc.locator("[data-k]").all()) { const bb = await inView(page, b, "a Keep or Let go button"); if (bb.height < (await page.evaluate(() => (()=>{const d=document.createElement('div');d.style.cssText='position:absolute;visibility:hidden;height:var(--c-h-s)';document.body.append(d);const h=d.getBoundingClientRect().height;d.remove();return h-0.5;})()))) throw new Error("A choice is under the control height"); }
        const cb = await inView(page, sc.locator('[data-sb="done"]'), "Done");
        if (cb.height < (await page.evaluate(() => (()=>{const d=document.createElement('div');d.style.cssText='position:absolute;visibility:hidden;height:var(--c-h-s)';document.body.append(d);const h=d.getBoundingClientRect().height;d.remove();return h-0.5;})()))) throw new Error("Done is under the control height");
        await noSideways(page, `The Sprint card at ${size} on ${dev}`);
        await H.shot(page, `chat-sprint-${size}`);
        if (size === "larger" && dev === "phone") {
          await sc.locator('[data-sb="done"]').click();
          await sc.locator(".sb-sum").waitFor({ state: "visible", timeout: 8000 });
        }
        await page.close();
      }
    }
  });

};
