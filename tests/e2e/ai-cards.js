// AI cards (design strategy decision 10): New Bot and About this Bot choose the AI on cards (plan / key), then Smartest, Balanced or Fastest.
module.exports = (t, H) => {
  // Show a part in view, after its pop-in has finished, so the picture shows it.
  const look = async (page, sel) => { await page.evaluate((q) => document.querySelector(q)?.scrollIntoView({ block: "center" }), sel); await page.waitForTimeout(900); };
  const sideways = (page) => page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
  const readyId = async (page) => page.evaluate(() => (MB.providers().find((p) => p.ready && !p.apiKey && p.harness !== "pi") || MB.providers().find((p) => p.ready))?.id);

  t("ai-cards", "New Bot shows AI cards with plan and key marks; choosing a card and Balanced sets the Bot's AI and model", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    if (!(await page.evaluate(() => MB.providers().length))) H.skip("this server lists no AI providers");
    await page.evaluate(() => MB.openNewBot());
    await H.newBotByHand(page);
    await page.waitForSelector("#nb-ai .aic", { state: "visible", timeout: 10000 });
    const cards = await page.locator("#nb-ai .aic:not(.add)").evaluateAll((els) => els.map((e) => ({ h: e.offsetHeight, mark: (e.className.match(/\b(plan|key|own)\b/) || [])[0], money: e.querySelector(".aic-money")?.textContent, text: e.innerText, off: e.classList.contains("off") })));
    if (cards.length < 1) throw new Error(`New Bot should show a card per ready AI, got ${cards.length}`);
    for (const c of cards) {
      if (c.h < 52) throw new Error(`An AI card is ${Math.round(c.h)}px tall; it should be at least 52`);
      if (!/^(plan|key|own)$/.test(c.mark)) throw new Error(`An AI card should be a plan, key or own card, got ${c.mark}`);
      if (c.mark === "plan" && !/No extra cost/.test(c.money)) throw new Error(`A plan card should say No extra cost, got ${c.money}`);
      if (c.mark === "key" && !/Pay per use/.test(c.money)) throw new Error(`A key card should say Pay per use, got ${c.money}`);
      if (/server|real dollars/i.test(c.text)) throw new Error(`An AI card says server or real dollars: ${c.text}`);
      if (/subscription|API/i.test(c.text)) throw new Error(`An AI card still says subscription or API: ${c.text}`);
    }
    if (!cards.some((c) => c.mark === "plan")) throw new Error("There should be a plan card");
    if (!/Which AI should think for this Bot\?/.test(await page.locator("#nb-ai-l").innerText())) throw new Error("New Bot should ask which AI should think for this Bot");
    if (await page.locator("#nb-create").isDisabled()) throw new Error("Create Bot should look ready, not disabled");
    const id = await readyId(page);
    await page.locator(`#nb-ai [data-ai="${id}"]`).click();
    await page.waitForSelector("#nb-ai .aic-tier", { timeout: 10000 });
    const tiers = await page.locator("#nb-ai .aic-tier").allInnerTexts();
    if (!tiers.includes("Balanced")) throw new Error(`The chosen AI should offer Balanced, got ${tiers.join(", ")}`);
    await page.evaluate(() => { document.querySelector("#nb .modal-body").scrollTop = 0; });
    await page.waitForTimeout(600);
    await H.shot(page, "ai-cards-newbot-top");
    await look(page, "#nb-ai .aic-tiers");
    await H.shot(page, "ai-cards-newbot-desktop");
    const name = `Cards ${Date.now() % 100000}`;
    await page.fill("#nb-name", name);
    await page.locator("#nb-ai .aic-tier", { hasText: "Balanced" }).click();
    const model = await page.locator("#nb-ai .aic-tier.on").getAttribute("data-ai-tier");
    await page.locator("#nb-create").click();
    await H.waitFor(async () => !!(await H.botByName(name)), { what: "the new Bot" });
    const b = await H.botByName(name);
    if (b.provider !== id) throw new Error(`The Bot should run on ${id}, got ${b.provider}`);
    if (b.model !== model) throw new Error(`The Bot should carry the Balanced model ${model}, got ${b.model}`);
    await H.api("DELETE", `/api/bots/${b.id}`);
  });

  t("ai-cards", "New Bot shows only ready AIs (never OpenRouter or Pi) and the Add a plan or key card last", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    if (!(await page.evaluate(() => MB.providers().length))) H.skip("this server lists no AI providers");
    // Even when OpenRouter and Pi are ready, they are not shown.
    await page.evaluate(() => { for (const p of MB.providers()) if (/openrouter|pi/.test(p.id) || p.harness === "pi") p.ready = true; });
    await page.evaluate(() => MB.openNewBot());
    await H.newBotByHand(page);
    await page.locator("#nb-ai .aic.add").waitFor({ state: "visible", timeout: 10000 });
    const seen = await page.evaluate(() => {
      const ids = [...document.querySelectorAll("#nb-ai .aic")].map((e) => e.dataset.ai || e.dataset.aiSetup || e.dataset.aiOff || (e.hasAttribute("data-ai-add") ? "ADD" : "?"));
      return { ids, ready: MB.providers().filter((p) => p.ready && p.id !== "openrouter" && p.id !== "pi" && p.harness !== "pi").map((p) => p.id), last: document.querySelector("#nb-ai .aic-grid").lastElementChild.hasAttribute("data-ai-add"), text: document.querySelector("#nb-ai").innerText };
    });
    if (!seen.last) throw new Error("The Add a plan or key card should be the last card");
    if (seen.ids.some((x) => /openrouter|^pi$/.test(x))) throw new Error(`OpenRouter or Pi is shown: ${seen.ids}`);
    if (/not set up|needs a key|not connected/i.test(seen.text)) throw new Error(`A card says an AI is not set up: ${seen.text}`);
    const shown = seen.ids.filter((x) => x !== "ADD").sort().join(",");
    const every = await page.evaluate(() => MB.providers().filter((p) => p.id !== "openrouter" && p.id !== "pi" && p.harness !== "pi" && !(p.local && !p.localSet)).map((p) => p.id).sort().join(","));
    if (shown !== every) throw new Error(`The cards should be every AI except OpenRouter, Pi and a Local model not set up yet (${every}), got ${shown}`);
    if (seen.ids.includes("?")) throw new Error(`A card is neither ready nor a setup card: ${seen.ids}`);
    const opts = await page.locator("#nb-harness option").evaluateAll((os) => os.map((o) => o.value));
    if (opts.some((v) => /openrouter|^pi$/.test(v))) throw new Error(`The plain select lists OpenRouter or Pi: ${opts}`);
    // With none ready, every AI shows as a setup card (Sign in or Add key) and Create Bot is still possible.
    await page.evaluate(() => { for (const p of MB.providers()) { p.ready = false; if (p.plan) p.signedIn = false; } MB.openNewBot(); });
    await H.newBotByHand(page);
    const setups = await page.locator("#nb-ai [data-ai-setup]").count();
    if (setups < 1 || (await page.locator("#nb-ai [data-ai]").count()) !== 0) throw new Error(`With none ready the cards should all be setup cards, got ${setups} setup cards`);
    if (await page.locator("#nb-create").isDisabled()) throw new Error("Create Bot should stay possible with no ready AI");
  });

  t("ai-cards", "Add a plan or key: key path, plan path and removing a key work at every text size, phone and laptop (server stubbed)", async ({ newPage }) => {
    for (const size of ["phone", "desktop"]) {
      for (const text of ["mockup", "larger"]) {
        const page = await newPage(size);
        await page.addInitScript((v) => { try { localStorage.setItem("mb-text-size", v); } catch {} }, text);
        await H.openApp(page);
        if (!(await page.evaluate(() => MB.providers().some((p) => p.apiKey && p.id !== "openrouter")))) H.skip("no key AI on this server");
        const calls = [];
        await page.evaluate(() => { for (const p of MB.providers()) p.keysInApp = true; }); // stub: the server has its encryption key
        let list = await page.evaluate(() => JSON.parse(JSON.stringify(MB.providers())));
        const secret = "sk-test-SECRET-123456";
        await page.route("**/api/providers/*/key", async (route) => {
          const req = route.request(), id = decodeURIComponent(req.url().split("/providers/")[1].split("/")[0]);
          calls.push({ m: req.method(), id, body: req.postData() });
          if (req.method() === "PUT" && !/good/.test(req.postData() || "")) return route.fulfill({ status: 400, contentType: "application/json", body: JSON.stringify({ error: "That key was not accepted. Check it and try again." }) });
          list = list.map((p) => (p.id === id ? { ...p, ready: req.method() === "PUT", keySource: req.method() === "PUT" ? "app" : null } : p));
          return route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ ok: true, providers: list }) });
        });
        await page.route("**/api/providers", (route) => (route.request().method() === "GET" ? route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(list) }) : route.continue()));
        await page.evaluate(() => MB.openNewBot());
        await H.newBotByHand(page);
        await page.locator("#nb-ai .aic.add").scrollIntoViewIfNeeded();
        await page.locator("#nb-ai .aic.add").click();
        const dlg = page.locator("#ai-add");
        await dlg.waitFor({ state: "visible" });
        await page.waitForTimeout(500); // the pop-in
        const fits = async (what) => {
          await page.waitForTimeout(150);
          const r = await page.evaluate(() => {
            const m = document.querySelector("#ai-add .modal").getBoundingClientRect(), out = [], FLOOR = (()=>{const d=document.createElement('div');d.style.cssText='position:absolute;visibility:hidden;height:var(--c-h-s)';document.body.append(d);const h=d.getBoundingClientRect().height;d.remove();return h-0.5;})();
            if (document.documentElement.scrollWidth > innerWidth + 1) out.push("the page scrolls sideways");
            if (m.left < -1 || m.right > innerWidth + 1 || m.top < -1 || m.bottom > innerHeight + 1) out.push(`the dialog is outside the screen ${JSON.stringify([m.left, m.top, m.right, m.bottom])}`);
            const body = document.querySelector("#aia-body");
            if (body.scrollWidth > body.clientWidth + 1) out.push("the dialog body is wider than itself");
            for (const e of document.querySelectorAll("#ai-add button, #ai-add input")) {
              const b = e.getBoundingClientRect(); if (!b.width) continue;
              if (b.height < FLOOR) out.push(`${e.textContent.trim() || e.id} is ${Math.round(b.height)}px tall, under the control height`);
              if (e.scrollWidth > e.clientWidth + 1 && e.tagName === "BUTTON") out.push(`${e.textContent.trim()} cuts its text`);
            }
            const boxes = [...document.querySelectorAll("#ai-add .modal-body > *, #ai-add .modal-head, #ai-add .modal-foot")].filter((e) => e.offsetHeight).map((e) => [e.className || e.id, e.getBoundingClientRect()]);
            if (body.scrollHeight <= body.clientHeight + 1) for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) { const a = boxes[i][1], c = boxes[j][1]; if (a.left < c.right - 1 && c.left < a.right - 1 && a.top < c.bottom - 1 && c.top < a.bottom - 1) out.push(`${boxes[i][0]} overlaps ${boxes[j][0]}`); }
            return out;
          });
          if (r.length) throw new Error(`${size}/${text} ${what}: ${r.join("; ")}`);
        };
        await fits("choices");
        await H.shot(page, `ai-add-choices-${text}`);
        // The key path now lives in Settings > AI accounts (paste any key): the next test follows it. Here the choice must hand over to it.
        await dlg.locator('[data-aia="key"]').click();
        await dlg.waitFor({ state: "hidden" });
        await page.locator("#ap-key").waitFor({ state: "visible", timeout: 8000 });
        await H.shot(page, `ai-add-to-settings-${text}`);
        await page.locator("[data-ap-back]").click();
        await page.locator("#nb-name").waitFor({ state: "visible", timeout: 8000 });
        await page.locator("#nb-ai .aic.add").scrollIntoViewIfNeeded();
        await page.locator("#nb-ai .aic.add").click();
        await dlg.waitFor({ state: "visible" });
        // Plan path: Check again picks up a plan that became ready.
        await dlg.locator('[data-aia="plan"]').click();
        const plan = list.find((p) => !p.apiKey && /^(claude|codex)$/.test(p.harness) && p.id !== "pi");
        if (!plan) H.skip("no plan AI on this server");
        // The plan is not signed in: stub the sign-in routes (never a real login).
        list = list.map((p) => (p.id === plan.id ? { ...p, ready: false, plan: true, signedIn: false } : p));
        await page.evaluate((id) => { const p = MB.providers().find((x) => x.id === id); Object.assign(p, { ready: false, plan: true, signedIn: false }); }, plan.id);
        let signed = false;
        await page.route("**/api/providers/*/signin", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ url: "https://claude.com/cai/oauth/authorize?x=1", deviceCode: null, needsCode: plan.harness === "claude" }) }));
        await page.route("**/api/providers/*/signin/status", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ status: signed ? "done" : "waiting" }) }));
        await page.route("**/api/providers/*/signin/cancel", (route) => route.fulfill({ status: 200, contentType: "application/json", body: "{}" }));
        await dlg.locator('[data-aia="back"]').click();
        await dlg.locator('[data-aia="plan"]').click();
        if (!/Choose a plan to sign in to/.test(await dlg.innerText())) throw new Error("The plan path should list the plans to sign in to");
        if (/claude login|codex login/.test(await dlg.innerText())) throw new Error("The plan path should not tell the owner to run commands on the server");
        await fits("plan");
        await H.shot(page, `ai-add-plan-${text}`);
        await dlg.locator(`[data-aia="plan-start"][data-aia-id="${plan.id}"]`).click();
        await dlg.locator(".aia-open").waitFor({ state: "visible" });
        if (!/^https:\/\//.test((await dlg.locator(".aia-open").getAttribute("href")) || "")) throw new Error("The sign-in link should be an https link");
        await fits("plan sign-in");
        await H.shot(page, `ai-add-signin-${text}`);
        await dlg.locator('[data-aia="plan-back"]').click();
        await dlg.locator(`[data-aia="plan-start"][data-aia-id="${plan.id}"]`).click();
        await dlg.locator(".aia-open").waitFor({ state: "visible" });
        // The plan becomes signed in: the dialog notices by itself and closes.
        list = list.map((p) => (p.id === plan.id ? { ...p, ready: true, signedIn: true } : p));
        signed = true;
        await dlg.waitFor({ state: "hidden", timeout: 8000 });
        if (plan && !(await page.locator(`#nb-ai [data-ai="${plan.id}"]`).count())) throw new Error("A plan that became ready should appear as a card");
        await page.close();
        // keysInApp false: no key path, only the guided card, and it still fits.
        const off = await newPage(size);
        await H.openApp(off);
        await off.evaluate(() => { for (const p of MB.providers()) p.keysInApp = false; MB.openNewBot(); });
        await H.newBotByHand(off);
        await off.locator("#nb-ai .aic.add").scrollIntoViewIfNeeded();
        await off.locator("#nb-ai .aic.add").click();
        const odlg = off.locator("#ai-add");
        await odlg.waitFor({ state: "visible" });
        await off.waitForTimeout(500);
        // The plan path is always there; the key path, with no key storage in the app, shows the server steps.
        if (!(await odlg.locator('[data-aia="plan"]').count())) throw new Error("The plan path should always be offered");
        await odlg.locator('[data-aia="key"]').click();
        await off.waitForTimeout(300);
        const txt = await odlg.innerText();
        if (!/systemd-creds/.test(txt) || !(await odlg.locator('[data-aia="check"]').count())) throw new Error("With keys in the app off, the guided card should show the server command and Check again");
        if (await odlg.locator('#aia-key, [data-aia="save"]').count()) throw new Error("With keys in the app off, the key box must not be shown");
        if (/never shown again/.test(txt)) throw new Error("The old safer-on-the-server line should be gone");
        await off.close();
      }
    }
  });

  t("ai-cards", "ChatGPT plan tiers use the fixed names Astra, Sol and Terra", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    await page.route("**/api/providers/chatgpt-sub/models", (route) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify([{ id: "x-terra-1", label: "Terra" }, { id: "x-sol-2", label: "Sol" }, { id: "x-astra-3", label: "Astra" }]) }));
    const ok = await page.evaluate(() => { const p = MB.provider("chatgpt-sub"); if (!p) return false; p.ready = true; return true; });
    if (!ok) H.skip("this server has no ChatGPT plan");
    await page.evaluate(() => MB.openNewBot());
    await H.newBotByHand(page);
    await page.locator('#nb-ai [data-ai="chatgpt-sub"]').click();
    await page.waitForSelector("#nb-ai .aic-tier", { timeout: 10000 });
    const tiers = await page.locator("#nb-ai .aic-tier").evaluateAll((els) => els.map((e) => [e.textContent.trim(), e.dataset.aiTier]));
    if (JSON.stringify(tiers) !== JSON.stringify([["Smartest", "x-astra-3"], ["Balanced", "x-sol-2"], ["Fastest", "x-terra-1"]])) throw new Error(`Wrong tiers: ${JSON.stringify(tiers)}`);
    await page.locator("#nb-ai .aic-tier", { hasText: "Smartest" }).click();
    if (!/Astra 6\.2/.test(await page.locator("#nb-ai .aic-model").innerText())) throw new Error("The model should read Astra 6.2");
  });

  t("ai-cards", "About this Bot shows the cards, says the conversation starts fresh before a change, and the phone does not scroll sideways", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    if (!(await page.evaluate(() => MB.providers().length))) H.skip("this server lists no AI providers");
    const b = await H.openChat(page, "Do-it-all");
    await page.evaluate(() => document.getElementById("details-btn").click());
    await H.openFold(page, "runs");
    await page.waitForSelector("#d-ai .aic", { timeout: 10000 });
    const other = await page.evaluate((cur) => MB.providers().find((p) => p.ready && p.id !== cur)?.id, b.provider);
    if (other) {
      await page.locator(`#d-ai [data-ai="${other}"]`).click();
      await page.waitForSelector(".aic-confirm", { timeout: 5000 });
      if (!/Its current conversation starts fresh\. Its memory stays\./.test(await page.locator(".aic-confirm").innerText())) throw new Error("The change should say the conversation starts fresh and memory stays");
      if ((await H.botByName("Do-it-all")).provider !== b.provider) throw new Error("The AI changed before the owner said Switch");
      await look(page, ".aic-confirm");
      await H.shot(page, "ai-cards-about-confirm");
      await page.locator("[data-ai-keep]").click();
    }
    await look(page, "#d-ai");
    await H.shot(page, "ai-cards-about-desktop");
    const phone = await newPage("phone");
    await H.openApp(phone);
    await phone.evaluate(() => MB.openNewBot());
    await H.newBotByHand(phone);
    await phone.waitForSelector("#nb-ai .aic", { state: "visible", timeout: 10000 });
    const rows = await phone.locator("#nb-ai .aic").evaluateAll((els) => new Set(els.map((e) => Math.round(e.getBoundingClientRect().top))).size === els.length);
    if (!rows) throw new Error("On a phone the AI cards should stack one per row");
    if (await sideways(phone)) throw new Error("New Bot scrolls sideways on a phone");
    await phone.waitForTimeout(600);
    await H.shot(phone, "ai-cards-newbot-phone-top");
    await look(phone, "#nb-ai .aic-grid");
    await H.shot(phone, "ai-cards-newbot-phone");
    await phone.evaluate(() => document.getElementById("nb-close").click());
    await H.openChat(phone, "Do-it-all");
    await phone.evaluate(() => document.getElementById("details-btn").click());
    await H.openFold(phone, "runs");
    await phone.waitForSelector("#d-ai .aic", { timeout: 10000 });
    if (await sideways(phone)) throw new Error("About this Bot scrolls sideways on a phone");
    await look(phone, "#d-ai");
    await H.shot(phone, "ai-cards-about-phone");
  });

  t("ai-cards", "Add a plan or key, key choice: one flow into Settings > AI accounts (paste any key) and back to the Bot (server stubbed)", async ({ newPage }) => {
    for (const size of ["phone", "desktop"]) for (const from of ["bot", "new"]) {
      const page = await newPage(size);
      await H.openApp(page);
      let list = await page.evaluate(() => JSON.parse(JSON.stringify(MB.providers())).map((p) => ({ ...p, keysInApp: true })));
      const key = list.find((p) => p.apiKey && !p.ready && p.id !== "openrouter");
      if (!key) H.skip("no key AI that is not ready on this server");
      await page.evaluate(() => { for (const p of MB.providers()) p.keysInApp = true; });
      let posted = null;
      await page.route("**/api/providers", (route) => (route.request().method() === "GET" ? route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(list) }) : route.continue()));
      await page.route("**/api/providers/connect", (route) => {
        posted = route.request().postData();
        list = list.map((p) => (p.id === key.id ? { ...p, ready: true, keySource: "app" } : p));
        return route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify({ id: key.id, label: key.label, models: 3, tested: true }) });
      });
      const bot = await page.evaluate(() => MB.bots().find((b) => b.primary)?.id || MB.bots()[0].id);
      if (from === "bot") {
        await page.evaluate((id) => MB.openBot(id), bot);
        await page.evaluate(() => document.getElementById("details-btn").click());
        await page.locator("#details .d-frow", { hasText: "Runs on" }).first().click();
        await page.locator("#details [data-ai-add]").click();
      } else {
        await page.evaluate(() => MB.openNewBot());
        await page.fill("#nb-name", "Flow Bot");
        await H.newBotByHand(page);
        await page.locator("#nb-ai .aic.add").scrollIntoViewIfNeeded();
        await page.locator("#nb-ai .aic.add").click();
      }
      await page.locator('#ai-add [data-aia="key"]').click();
      await page.locator("#ap-key").waitFor({ state: "visible", timeout: 8000 });
      if (!(await page.evaluate(() => MB.state.view === "settings"))) throw new Error(`${size}/${from}: the key choice should open Settings`);
      await page.fill("#ap-key", "sk-test-flow-1234567890");
      await page.locator(".apk-form button[type=submit]").click();
      await H.waitFor(async () => posted, { what: "the key to be sent to connect" });
      if (JSON.parse(posted).key !== "sk-test-flow-1234567890") throw new Error("the pasted key was not sent");
      if (from === "bot") {
        await page.locator("#details [data-ai-go]").waitFor({ state: "visible", timeout: 8000 });
      } else {
        await page.locator("#nb-name").waitFor({ state: "visible", timeout: 8000 });
        if ((await page.locator("#nb-name").inputValue()) !== "Flow Bot") throw new Error("the New Bot name should be kept");
        if ((await page.locator(`#nb-ai [data-ai="${key.id}"]`).getAttribute("aria-pressed")) !== "true") throw new Error("the new AI should be the chosen one in New Bot");
      }
      const html = await page.evaluate(() => document.documentElement.outerHTML + [...document.querySelectorAll("input")].map((i) => i.value).join(" "));
      if (/sk-test-flow-1234567890/.test(html)) throw new Error("the key is still in the page after connecting");
      await page.close();
    }
  });
};
