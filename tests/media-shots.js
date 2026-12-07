// Pictures of the Voice, music and media section and its approval card, from the real UI on a dev server.
// Usage: E2E_PORT=3176 MEDIA_MODE=pro|free MEDIA_OUT=dir node tests/media-shots.js
//   pro:  empty section, key saved (with a real approved generation counted), the approval card in a Bot's chat
//   free: the section on the Free plan
// The dev server must run with VECTOBOTS_TEST_BASE_<SERVICE> pointing at tests/media-fake.js, and VECTOBOTS_PLAN=free for the free mode.
const fs = require("fs");
const { chromium } = require("playwright");
const H = require("./e2e/helpers");
const OUT = process.env.MEDIA_OUT || "/tmp/media-shots";
const MODE = process.env.MEDIA_MODE || "pro";
fs.mkdirSync(OUT, { recursive: true });
const BOT_AUTH = { Authorization: "Bearer dev-bot-token-0123456789", "Content-Type": "application/json" };
const SIZES = { ph: { width: 412, height: 915 }, lap: { width: 1280, height: 633 } };
const SIZE_TAG = { ph: "412", lap: "1280" };
const TEXT_TAG = { mockup: "normal", larger: "larger" };

async function section(page) {
  await page.evaluate(() => MB.openSettings("media"));
  await page.waitForSelector(".md", { timeout: 10000 });
  await page.waitForFunction(() => !document.querySelector(".md .mb-hint")?.textContent.startsWith("Loading"), null, { timeout: 5000 }).catch(() => {});
  await page.waitForTimeout(500);
  await page.evaluate(() => document.querySelector("#atab-media")?.scrollIntoView({ block: "start" }));
  await page.waitForTimeout(300);
}

async function shoot(browser, size, text, name, run) {
  const page = await H.newPage(browser, size === "ph" ? "phone" : "laptop", { viewport: SIZES[size], deviceScaleFactor: 1, serviceWorkers: "block" });
  await page.addInitScript((t) => { try { localStorage.setItem("mb-text-size", t); localStorage.setItem("mb-theme", "light"); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} }, text);
  await H.openApp(page);
  await page.waitForTimeout(400);
  await run(page);
  await page.screenshot({ path: `${OUT}/${name}-${SIZE_TAG[size]}-light-${TEXT_TAG[text]}.png` });
  const errs = page.errors.filter((e) => !/Failed to load resource/.test(e));
  if (errs.length) console.log("  page errors:", name, size, text, errs.slice(0, 3));
  await page.closeAll();
}

(async () => {
  await H.api("PUT", "/api/settings", { first_run_done: "1" }); // no first-run sheet over the pictures
  const br = await chromium.launch();
  const all = (fn) => Promise.all([]).then(async () => { for (const size of ["ph", "lap"]) for (const text of ["mockup", "larger"]) await fn(size, text); });
  if (MODE === "free") {
    await all((size, text) => shoot(br, size, text, "media-free", section));
    await br.close();
    return;
  }
  // Empty.
  await all((size, text) => shoot(br, size, text, "media-empty", section));
  // Save two keys through the real form, then a real approved generation so "today" shows a spend.
  const bots = (await H.api("GET", "/api/bots")).body;
  const bot = bots.find((b) => b.name === "Anchor") || bots[0];
  await shoot(br, "lap", "mockup", "media-setup", async (page) => {
    await section(page);
    for (const [id, key] of [["elevenlabs", "xi-demo-key-0123456789abcdef"], ["lyria", "AIza-demo-key-0123456789"]]) {
      await page.locator(`form[data-save="${id}"] input`).fill(key);
      await page.locator(`form[data-save="${id}"] button`).click();
      await page.waitForFunction((i) => !document.querySelector(`form[data-save="${i}"]`), id, { timeout: 8000 });
    }
  });
  // The app is added with nobody on; switch the Bot on at Change (what the user does in Apps).
  const r = await H.api("PATCH", "/api/plugins/media", { access: { [bot.id]: "change", "*": "none" } });
  if (!r.ok) throw new Error("could not switch the Bot on: " + JSON.stringify(r.body));
  // The approval card in the Bot's chat, with its price, before anything is made.
  const asked = fetch(`http://127.0.0.1:${H.PORT}/api/review`, { method: "POST", headers: { ...BOT_AUTH }, body: JSON.stringify({ from: bot.id, tool: "mcp__media__speak", input: { text: "Welcome to the spring workshop. We start at nine, with coffee, and the first session begins at half past nine. ".repeat(8) } }) }).then((x) => x.json());
  for (const size of ["ph", "lap"]) for (const text of ["mockup", "larger"]) {
    await shoot(br, size, text, "media-approval-card", async (page) => {
      await H.openChat(page, bot.name);
      await page.waitForSelector("#messages .bubble.question", { timeout: 15000 });
      await page.waitForTimeout(900);
    });
  }
  // Approve on the real card, then the Bot's call goes through the real forwarder to the fake service.
  const page = await H.newPage(br, "laptop");
  await H.openApp(page);
  await H.openChat(page, bot.name);
  await page.locator('#messages .bubble.question .option[data-k="0"]').last().click();
  console.log("review answer:", JSON.stringify(await asked));
  const mcp = await fetch(`http://127.0.0.1:${H.PORT}/api/mcp/${bot.id}/media`, { method: "POST", headers: BOT_AUTH, body: JSON.stringify({ jsonrpc: "2.0", id: 1, method: "tools/call", params: { name: "speak", arguments: { text: "Welcome to the spring workshop. We start at nine, with coffee, and the first session begins at half past nine. ".repeat(8) } } }) });
  console.log("speak:", mcp.status, (await mcp.text()).slice(0, 300));
  await page.closeAll();
  await all((size, text) => shoot(br, size, text, "media-key-saved", section));
  await br.close();
})().catch((e) => { console.error(e); process.exit(1); });
