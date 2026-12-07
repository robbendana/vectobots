// Before / after pictures of the screens that hold buttons (BUTTON-STYLE.md), real app, light theme, normal text, phone 412x915 and laptop 1280x633.
// Usage: E2E_PORT=3191 PREFIX=before OUT=<folder> node tests/layout/button-shots.js
// Run tests/layout/seed.js first (the Bots), this script adds a file and a board to review and a followed topic.
const fs = require("fs");
const os = require("os");
const path = require("path");
const { chromium } = require("playwright");
const H = require("../e2e/helpers");
const TEXTS = (process.env.TEXTS || "normal:mockup,larger:larger").split(",").map((x) => x.split(":"));
const PREFIX = process.env.PREFIX || "after", OUT = process.env.OUT || "/tmp/button-shots";
fs.mkdirSync(OUT, { recursive: true });
const EX = path.join(H.ROOT, "docs", "examples", "artifacts");
const hash = (c, h) => c.page.evaluate((x) => { location.hash = x; }, h);
const view = (c, v) => c.page.evaluate((x) => MB.openView(x), v);
const settings = (id) => (c) => c.page.evaluate((t) => MB.openSettings(t), id);
const chat = (name) => (c) => H.openChat(c.page, name);

async function publish(bot, title, type, file) {
  const local = `btn-${Date.now()}-${Math.round(Math.random() * 1e5)}.html`;
  await H.sendViaApi(bot.id, `!sh cp "${path.join(EX, file)}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type ${type} --note "First cut"`);
  return H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title), { timeout: 40000, what: title });
}

(async () => {
  const bot = await H.botByName("Anchor");
  const have = async (t) => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === t);
  const board = (await have("Button check board")) || (await publish(bot, "Button check board", "landing-page", "landing-coaching.html"));
  const dash = (await have("Button check dashboard")) || (await publish(bot, "Button check dashboard", "dashboard", "dashboard-practice.html"));
  const br = await chromium.launch();
  const attachFile = path.join(os.tmpdir(), "button-check-notes.txt"); fs.writeFileSync(attachFile, "notes");
  const SCREENS = [
    ["chat", chat("Anchor")],
    ["sprint-attach", async (c) => { const r = (await H.api("GET", "/api/rooms")).body[0]; await c.page.evaluate((i) => MB.rooms.open(i), r.id); await c.page.waitForSelector(".rm-tell textarea", { timeout: 15000 });
      const [fc] = await Promise.all([c.page.waitForEvent("filechooser", { timeout: 8000 }), c.page.locator(".rm-tell [data-att-add]").first().click()]); await fc.setFiles(attachFile); await c.page.waitForSelector(".att-chip:not(.att-busy)", { timeout: 10000 }); }],
    ["chat-quote", async (c) => { await chat("Anchor")(c); await H.sendViaApi(bot.id, "Please say something I can quote back to you in the next message."); await c.page.waitForTimeout(2500);
      await c.page.evaluate(() => { const b = [...document.querySelectorAll("#messages .msg-row.bot .bubble")].pop(); const w = document.createTreeWalker(b, NodeFilter.SHOW_TEXT); const n = w.nextNode(); const r = document.createRange(); r.setStart(n, 0); r.setEnd(n, Math.min(14, n.length)); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }); await c.page.waitForTimeout(700); }],
    ["chat-react", async (c) => { await chat("Anchor")(c); await c.page.waitForTimeout(600);
      const row = () => c.page.locator("#messages .msg-row.bot").last();
      await row().locator('[data-act="react"]').click(); await c.page.click('#react-picker [data-pick="\u{1F389}"]'); await c.page.waitForTimeout(500);
      await row().locator('[data-act="react"]').click(); await c.page.waitForSelector("#react-picker"); await c.page.waitForTimeout(400); }],
    ["chat-own-reaction", async (c) => { await chat("Anchor")(c); await c.page.waitForTimeout(600); const u = c.page.locator("#messages .msg-row.user").last(); if (c.phone) await u.locator(".bubble").click(); else { await u.hover(); await u.locator(".react-add").click(); } await c.page.click('#react-picker [data-pick="\u2764\uFE0F"]'); await c.page.waitForTimeout(500); }],
    ["call-row", async (c) => { const b = await H.botByName("Anchor"); await c.page.evaluate((id) => MB.setCall({ botId: id, name: "Anchor", since: Date.now() - 5000, muted: false }), b.id); }],
    ["library", (c) => view(c, "library")],
    ["review-board", (c) => c.H.openApp(c.page, `view=review&a=${board.id}`)],
    ["review-dashboard", (c) => c.H.openApp(c.page, `view=review&a=${dash.id}`)],
    ["today-feed", (c) => view(c, "waiting")],
    ["today-follow", async (c) => { await view(c, "waiting"); await c.page.locator("[data-fd=follow]").first().click({ timeout: 8000 }).catch(() => {}); await c.page.waitForTimeout(500); }],
    ["make", (c) => view(c, "make")],
    ["memory", (c) => view(c, "memory")],
    ["activity", (c) => view(c, "activity")],
    ["sprint", async (c) => { const r = (await H.api("GET", "/api/rooms")).body[0]; await c.page.evaluate((i) => MB.rooms.open(i), r.id); await c.page.waitForSelector(".rm-home", { timeout: 15000 }); }],
    ["settings-accounts", settings("accounts")], ["settings-voice", settings("voice")], ["settings-ai-bots", settings("ai-bots")], ["settings-general", settings("general")], ["settings-rules", settings("rules")],
    ["new-bot-window", (c) => c.page.evaluate(() => MB.openNewBot())],
    ["home", async () => {}],
  ];
  const ONLY = process.env.ONLY ? process.env.ONLY.split(",") : null;
  for (const size of ["ph", "lap"]) {
    const phone = size === "ph";
    const p = await H.newPage(br, phone ? "phone" : "laptop", { viewport: phone ? { width: 412, height: 915 } : { width: 1280, height: 633 }, deviceScaleFactor: 1 });
    for (const [tname, tval] of TEXTS) {
    await p.addInitScript((tv) => { try { localStorage.setItem("mb-text-size", tv); localStorage.setItem("mb-theme", "light"); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} }, tval);
    for (const [id, go] of SCREENS) {
      if (ONLY && !ONLY.includes(id)) continue;
      try { await H.openApp(p); await p.waitForTimeout(400); await go({ page: p, H, phone }); await p.waitForTimeout(900); await p.screenshot({ path: `${OUT}/${PREFIX}-${id}-${size === "ph" ? "412" : "1280"}-${tname}.png` }); console.log("shot", id, size); }
      catch (e) { console.log("FAILED", id, size, String(e.message).split("\n")[0]); }
    }
    }
    await p.context().close();
  }
  await br.close();
})().catch((e) => { console.error(e); process.exit(1); });
