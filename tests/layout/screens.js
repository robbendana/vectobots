// The screens the sweep visits. Each: { id, go(ctx), scope?, states?: [{id, go}], only?: "ph"|"lap" }.
// A screen that needs data finds it through the API; run tests/layout/seed.js first.
const api = (H, p) => H.api("GET", p).then((r) => r.body);
const hash = (ctx, h) => ctx.page.evaluate((x) => { location.hash = x; }, h);
const view = async (ctx, id) => { await ctx.page.evaluate((v) => MB.openView ? MB.openView(v) : (location.hash = "view=" + v), id); };
const keyboard = async (ctx, sel) => { // a phone keyboard takes about 40% of the screen height
  if (!ctx.phone) return; await ctx.page.setViewportSize({ width: 412, height: 560 }); await ctx.page.locator(sel).first().focus().catch(() => {}); };
const settings = (id) => ({ id: `settings-${id}`, go: (c) => c.page.evaluate((t) => MB.openSettings(t), id) });
// A stand-in for voxl's page (voxl 0.3.5 toolbar markup: #tools fixed top right holding #fs-btn), with a remote window whose own close X sits in the picture's top right corner.
const VOXL_MOCK = `<!doctype html><meta charset=utf-8><body style="margin:0;background:#2d3b4e;height:100vh;font:13px sans-serif">
<div style="position:absolute;left:6%;top:0;right:0;bottom:20%;background:#f3f3f3"><div style="height:26px;background:#dde;display:flex;align-items:center;padding:0 8px">Document<span style="margin-left:auto;font-weight:700;color:#900">X</span></div></div>
<div id="tools" class="show" style="position:fixed;top:8px;right:8px;display:flex;gap:2px;padding:2px;z-index:3;background:#fffe;border:1.5px solid #ccc;border-radius:12px"><button id="files-btn" style="width:28px;height:28px">F</button><button id="fs-btn" aria-label="Toggle fullscreen" style="width:28px;height:28px">[]</button></div></body>`;
const computer = async (c) => {
  await c.page.route(/\/api\/bots\/[^/]+\/screen$/, (r) => r.fulfill({ json: { url: "/screen/6901/?token=x", control: false } }));
  await c.page.route(/\/screen\/6901\//, (r) => r.fulfill({ contentType: "text/html", body: VOXL_MOCK }));
  await c.H.openChat(c.page, "Anchor");
  await c.page.evaluate(() => document.getElementById("screen-btn")?.click());
  await c.page.waitForSelector("#screen:not([hidden])", { timeout: 5000 });
  await c.page.waitForTimeout(600);
};
const TABS =["text-size", "activity", "general", "ai-bots", "notifications", "rules", "house-rules", "usage", "computer", "github", "voice", "accounts", "laptop", "vault", "archived", "device"];
module.exports = [
  { id: "home", go: async () => {} },
  // Every other Bot is at work, one with a long name and a long status ("Searching..."): the line of light along a working row must stay inside it.
  // (rows that need you are shown calm here: while any Bot needs you the page hides the working line on purpose)
  { id: "home-working", wait: 900, go: async (c) => {
    await c.page.route(/\/api\/state(\?|$)/, async (r) => { const res = await r.fetch(); const j = await res.json();
      j.bots.forEach((b, i) => { if (i % 2 === 1 || /Newsletter/.test(b.name)) { b.working = true; b.status = "Searching the web for venues and prices"; } });
      r.fulfill({ response: res, json: j }); });
    await c.page.reload(); await c.page.waitForSelector(".cell.lrow", { state: "attached", timeout: 15000 });
    await c.page.evaluate(() => { document.querySelector(".app")?.classList.remove("mobile-main"); const calm = () => document.querySelectorAll(".sidebar .cell.s-needs").forEach((e) => e.classList.remove("s-needs")); calm(); new MutationObserver(calm).observe(document.body, { subtree: true, attributes: true, attributeFilter: ["class"], childList: true }); }); } },
  { id: "home-left-list", only: "ph", go: async (c) => { await c.page.evaluate(() => document.querySelector(".app")?.classList.remove("mobile-main")); } },
  ...["waiting", "activity", "library", "make", "memory", "notes", "code", "routines"].map((v) => ({ id: `page-${v}`, go: (c) => view(c, v) })),
  { id: "chat-bot-anchor", go: (c) => c.H.openChat(c.page, "Anchor"), states: [{ id: "keyboard", go: (c) => keyboard(c, "#input") }] },
  { id: "chat-bot-long-name", go: (c) => c.H.openChat(c.page, "Newsletter Editor and Scheduler") },
  { id: "group-6", go: async (c) => { const g = (await api(c.H, "/api/groups")).find((x) => x.members.length >= 6); await c.H.openApp(c.page, `view=group&id=${g.id}`); await c.page.waitForSelector("#gc-text", { state: "visible", timeout: 15000 }); }, wait: 1200,
    states: [{ id: "keyboard", go: (c) => keyboard(c, "#gc-text") },
      { id: "pinned", go: async (c) => { const g = (await api(c.H, "/api/groups")).find((x) => x.members.length >= 6); const d = await api(c.H, `/api/groups/${g.id}`); const m = d.messages.find((x) => x.authorId); if (m && !(d.pins || []).length) await c.H.api("POST", `/api/groups/${g.id}/pin`, { message_id: m.id, pinned: true }); await c.page.reload(); await c.page.waitForSelector("#gc-text", { state: "visible", timeout: 15000 }); await c.page.waitForTimeout(800); } },
      { id: "reply", go: async (c) => { const b = c.page.locator(".msg-row.bot [data-q-reply]").last(); await b.scrollIntoViewIfNeeded(); await b.locator("xpath=ancestor::*[contains(@class,'msg-row')]").hover(); await b.click(); } }, { id: "ask-menu", go: async (c) => { await c.page.setViewportSize(c.phone ? { width: 412, height: 915 } : { width: 1280, height: 633 }); await c.page.locator('[data-gc="menu"]').click().catch(() => {}); } }] },
  { id: "group-4", go: async (c) => { const g = (await api(c.H, "/api/groups")).find((x) => x.members.length === 4); await c.H.openApp(c.page, `view=group&id=${g.id}`); await c.page.waitForSelector("#gc-text", { state: "visible", timeout: 15000 }); }, wait: 1200 },
  { id: "huddle", go: async (c) => { const h = (await api(c.H, "/api/huddles"))[0]; await c.H.openApp(c.page, `view=huddle&id=${h.id}`); await c.page.waitForSelector("#hd-text", { state: "visible", timeout: 15000 }); }, wait: 1200,
    states: [{ id: "keyboard", go: (c) => keyboard(c, "#hd-text") }] },
  { id: "sprint", go: async (c) => { const r = (await api(c.H, "/api/rooms"))[0]; await c.page.evaluate((i) => MB.rooms.open(i), r.id); await c.page.waitForSelector(".rm-home", { timeout: 15000 }); }, wait: 1000 },
  { id: "new-group-window", go: (c) => c.page.evaluate(() => MB.groups.start()) },
  { id: "new-bot-window", go: (c) => c.page.evaluate(() => MB.newBot?.()) },
  { id: "chat-reaction-picker", go: async (c) => { await c.H.openChat(c.page, "Anchor"); await c.page.waitForTimeout(600);
    const row = () => c.page.locator("#messages .msg-row.bot").last(); await row().locator('[data-act="react"]').click(); await c.page.click('#react-picker [data-pick="\u{1F389}"]'); await c.page.waitForTimeout(400); await row().locator('[data-act="react"]').click(); await c.page.waitForSelector("#react-picker"); } },
  { id: "chat-own-reaction", go: async (c) => { await c.H.openChat(c.page, "Anchor"); await c.page.waitForTimeout(600); const u = c.page.locator("#messages .msg-row.user").last(); if (c.phone) await u.locator(".bubble").click(); else { await u.hover(); await u.locator(".react-add").click(); } await c.page.click('#react-picker [data-pick="\u2764\uFE0F"]'); await c.page.waitForTimeout(500); } },
  { id: "chat-quote", go: async (c) => { await c.H.openChat(c.page, "Anchor"); await c.page.waitForTimeout(600);
    await c.page.evaluate(() => { const b = [...document.querySelectorAll("#messages .msg-row.bot .bubble")].pop(); const w = document.createTreeWalker(b, NodeFilter.SHOW_TEXT); const n = w.nextNode(); const r = document.createRange(); r.setStart(n, 0); r.setEnd(n, Math.min(14, n.length)); const s = getSelection(); s.removeAllRanges(); s.addRange(r); }); await c.page.waitForTimeout(700); } },
  { id: "call-row", go: async (c) => { const b = await c.H.botByName("Anchor"); await c.page.evaluate((id) => MB.setCall({ botId: id, name: "Anchor", since: Date.now() - 5000, muted: false }), b.id); } },
  { id: "sprint-attach", go: async (c) => { const r = (await api(c.H, "/api/rooms"))[0]; await c.page.evaluate((i) => MB.rooms.open(i), r.id); await c.page.waitForSelector(".rm-tell textarea", { timeout: 15000 });
    const f = require("path").join(require("os").tmpdir(), "layout-attach.txt"); require("fs").writeFileSync(f, "notes");
    const [fc] = await Promise.all([c.page.waitForEvent("filechooser", { timeout: 8000 }), c.page.locator(".rm-tell [data-att-add]").first().click()]); await fc.setFiles(f); await c.page.waitForSelector(".att-chip:not(.att-busy)", { timeout: 10000 }); } },
  { id: "review-first-artifact", go: async (c) => { const a = (await api(c.H, "/api/artifacts"))[0]; if (!a) throw new Error("no artifact"); await c.H.openApp(c.page, `view=review&a=${a.id}`); await c.page.waitForTimeout(800); } },
  { id: "today-follow-sheet", go: async (c) => { await view(c, "waiting"); await c.page.locator("[data-fd=follow]").first().click({ timeout: 8000 }); await c.page.waitForTimeout(500); } },
  { id: "first-run", go: async (c) => { await c.H.openApp(c.page, "firstrun"); await c.page.waitForTimeout(800); } },
  ...TABS.map(settings),
  { id: "settings-overview", go: (c) => c.page.evaluate(() => MB.openSettings()) },
  { id: "computer-window", go: computer },
  { id: "bot-about", go: async (c) => { await c.H.openChat(c.page, "Anchor"); await c.page.evaluate(() => document.getElementById("bot-pill").click()); } },
];
