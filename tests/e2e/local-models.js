// Local models: a fake Ollama server (/api/tags), the "Local model" choice in Add a plan or key, Test with the memory words, Save.
// Also: a Bot's token must never reach the routes, and a bad address is refused.
const http = require("http");

module.exports = (t, H) => {
  const fake = () => new Promise((resolve) => {
    const GB = 1024 ** 3;
    const s = http.createServer((req, res) => {
      if (req.url === "/api/tags") {
        res.setHeader("content-type", "application/json");
        return res.end(JSON.stringify({ models: [{ name: "tiny-model:1b", size: 1 * GB }, { name: "huge-model:405b", size: 900 * GB }] }));
      }
      res.statusCode = 404; res.end("{}");
    }).listen(0, "127.0.0.1", () => resolve(s));
  });
  const SHOTS = process.env.LM_SHOTS || "";
  const fs = require("fs");
  const shotTo = async (page, name) => { if (!SHOTS) return; fs.mkdirSync(SHOTS, { recursive: true }); await page.evaluate(() => document.querySelector(".lm-acts")?.scrollIntoView({ block: "end" })); await page.waitForTimeout(500); await page.screenshot({ path: `${SHOTS}/${name}.png` }); };
  const botCall = (method, p, body) => fetch(H.BASE + p, { method, headers: { Authorization: `Bearer ${H.BOT_TOKEN}`, "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined });

  t("local-models", "a Bot's token cannot read, save, test or remove the local model address", async () => {
    for (const [m, p, b] of [["GET", "/api/providers/local"], ["PUT", "/api/providers/local", { url: "http://localhost:11434" }], ["POST", "/api/providers/local/test", { url: "http://localhost:11434" }], ["DELETE", "/api/providers/local"]]) {
      const r = await botCall(m, p, b);
      if (r.status !== 403) throw new Error(`${m} ${p} with a Bot's token should be 403, got ${r.status}`);
    }
    const r = await botCall("PUT", "/api/settings", { local_model_url: "http://localhost:1" });
    if (r.status === 200) throw new Error("A Bot must not set settings");
    const s = await H.api("PUT", "/api/settings", { local_model_url: "http://localhost:1" });
    if (s.status !== 400) throw new Error(`The settings route must refuse the local model address, got ${s.status}`);
    const g = await H.api("GET", "/api/providers/local");
    if (g.body.url) throw new Error(`Nothing should be saved yet, got ${g.body.url}`);
  });

  t("local-models", "bad addresses are refused: not http, a password in it, the cloud metadata range", async () => {
    for (const url of ["ftp://localhost:11434", "http://user:pw@localhost:11434", "http://169.254.169.254/latest", "http://0xa9fea9fe", "nonsense"]) {
      const r = await H.api("PUT", "/api/providers/local", { url });
      if (r.status !== 400) throw new Error(`${url} should be refused, got ${r.status}`);
    }
  });

  t("local-models", "the Local model sheet tests an address, shows the models with a memory word, and saves", async ({ newPage }) => {
    const srv = await fake();
    const addr = `http://127.0.0.1:${srv.address().port}`;
    try {
      const WORD = { mockup: "normal", larger: "larger" }; // "mockup" is the app's own name for Normal text size; it never goes into a file name
      for (const [size, vp, text] of [["laptop", { width: 1280, height: 633 }, "mockup"], ["phone", { width: 412, height: 915 }, "mockup"], ["laptop", { width: 1280, height: 633 }, "larger"], ["phone", { width: 412, height: 915 }, "larger"]]) {
        const word = WORD[text];
        const page = await newPage(size);
        await page.setViewportSize(vp);
        await page.addInitScript((tx) => { try { localStorage.setItem("mb-text-size", tx); localStorage.removeItem("lm-warned"); } catch {} }, text);
        await H.openApp(page);
        if (!(await page.evaluate(() => MB.providers().some((p) => p.local)))) H.skip("this server has no local model provider");
        await page.evaluate(() => MB.openNewBot());
        await H.newBotByHand(page);
        await page.locator("[data-ai-add]").click();
        await page.locator('[data-aia="local"]').waitFor({ state: "visible", timeout: 8000 });
        // Before one is set up, the Local model card is not in the picker (it is only here, in Add a plan or key).
        if (await page.locator(".aic", { hasText: "Local model" }).count()) throw new Error("the Local model card shows in the picker before one was set up");
        await shotTo(page, `pick-${size}-${word}`);
        await page.locator('[data-aia="local"]').click();
        await page.locator("#lm-url").waitFor({ state: "visible" });
        if (!/Local models run on your own computer, can be slow/.test(await page.locator(".lm-warn").innerText())) throw new Error("The warning is missing before saving");
        if ((await page.inputValue("#lm-url")) !== "http://localhost:11434") throw new Error("The default address should be http://localhost:11434");
        await page.fill("#lm-url", addr);
        await page.locator('[data-lm="test"]').click();
        await page.locator(".lm-list li").first().waitFor({ state: "visible", timeout: 10000 });
        const rows = await page.locator(".lm-list li").allInnerTexts();
        if (rows.length !== 2) throw new Error(`Expected 2 models, got ${rows.length}`);
        if (!/tiny-model:1b/.test(rows[0]) || !/(Fits comfortably|Tight)/.test(rows[0])) throw new Error(`Small model should fit or be tight: ${rows[0]}`);
        if (!/huge-model:405b[\s\S]*Will not fit/.test(rows[1])) throw new Error(`A 900 GB model should not fit: ${rows[1]}`);
        if (/server's computer|which is the one running the model/.test(await page.locator(".lm-res").innerText())) throw new Error("the sheet still carries the memory-check sentence");
        // BUTTON-STYLE: nothing in the sheet has a corner above 14px except the existing choice cards.
        const big = await page.evaluate(() => [...document.querySelectorAll("#aia-body button, #aia-body input, .lm-v, .lm-warn")].filter((e) => parseFloat(getComputedStyle(e).borderTopLeftRadius) > 14).map((e) => e.className || e.tagName));
        if (big.length) throw new Error(`Rounded too much: ${big.join(", ")}`);
        if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error("The sheet scrolls sideways");
        await shotTo(page, `sheet-${size}-${word}`);
        // Save it (every size): the card then shows in the pickers, with its money line (never the word Free).
        await page.locator('[data-lm="save"]').click();
        await H.waitFor(async () => (await H.api("GET", "/api/providers/local")).body.url === addr, { what: "the saved address" });
        await H.waitFor(async () => (await H.api("GET", "/api/providers")).body.find((x) => x.id === "local")?.ready, { what: "the local provider to be ready" });
        const p = (await H.api("GET", "/api/providers")).body.find((x) => x.id === "local");
        if (!p || !p.ready || !p.local || p.apiKey) throw new Error(`Local provider should be ready and not an API-key one: ${JSON.stringify(p)}`);
        await H.api("PUT", "/api/providers/local", { url: addr }); // idempotent
        await page.reload();
        await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0);
        await page.evaluate(() => MB.openNewBot());
        await H.newBotByHand(page); // the AI choice sits under the fold of the New Bot window
        await page.locator(".aic", { hasText: "Local model" }).first().waitFor({ state: "visible", timeout: 8000 });
        const card = await page.locator(".aic", { hasText: "Local model" }).first().textContent(); // the phone hides the money line on its two-line cards
        if (!/Runs on your own computer\. No AI bill\./.test(card) || /\bFree\b/.test(card)) throw new Error(`the Local model card says: ${card}`);
        await page.evaluate(() => document.querySelector(".aic-grid")?.scrollIntoView({ block: "center" }));
        await page.waitForTimeout(400);
        if (SHOTS) await page.screenshot({ path: `${SHOTS}/picker-newbot-${size}-${word}.png` });
        // Bot details: the same card in the picker there.
        await page.evaluate(() => MB.closeNewBot?.());
        await page.goto(H.BASE + "/");
        await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0);
        await H.openChat(page, "Do-it-all");
        await page.evaluate(() => document.getElementById("details-btn").click());
        await H.openFold(page, "runs");
        await page.locator("#d-ai .aic", { hasText: "Local model" }).first().waitFor({ state: "visible", timeout: 8000 });
        await page.evaluate(() => document.querySelector("#d-ai")?.scrollIntoView({ block: "center" }));
        await page.waitForTimeout(400);
        if (SHOTS) await page.screenshot({ path: `${SHOTS}/picker-details-${size}-${word}.png` });
        if (size === "phone" && text === "mockup") {
          // Switching a Bot to it shows the warning once (the page calls this after a switch).
          await page.evaluate(() => { localStorage.removeItem("lm-warned"); MB.localModels.warnOnce("local", "Rex"); });
          if (!/weaker at using tools and files/.test(await page.locator("#toast").innerText())) throw new Error("The switch warning should show");
          await shotTo(page, "switch-warning-phone-normal");
          await page.evaluate(() => { document.getElementById("toast").hidden = true; MB.localModels.warnOnce("local", "Rex"); });
          if (!(await page.locator("#toast").isHidden())) throw new Error("The switch warning should show only once");
        }
        await H.api("DELETE", "/api/providers/local");
        await page.context().close();
      }
    } finally { srv.close(); await H.api("DELETE", "/api/providers/local").catch(() => {}); }
  });
};
