// Pictures of the Group chat, its reply panel and the pinned strip, phone and laptop, normal and larger text, light and dark.
// Usage: E2E_PORT=3171 [SHOT_DIR=dir] node tests/layout/shoot-group.js before|after   (run seed.js first)
const { chromium } = require("playwright");
const H = require("../e2e/helpers");
const detect = require("./detect");
const pre = process.argv[2] || "after";
const DIR = process.env.SHOT_DIR || require("os").tmpdir() + "/group-shots";
(async () => {
  require("fs").mkdirSync(DIR, { recursive: true });
  const g = (await H.api("GET", "/api/groups")).body.find((x) => x.members.length >= 6);
  const d = (await H.api("GET", `/api/groups/${g.id}`)).body;
  const bm = d.messages.filter((m) => m.authorId);
  if (!(d.pins || []).length && bm.length) await H.api("POST", `/api/groups/${g.id}/pin`, { message_id: bm[0].id, pinned: true });
  const br = await chromium.launch();
  for (const [size, vp] of [["ph", { width: 412, height: 915 }], ["lap", { width: 1280, height: 633 }]])
    for (const text of ["mockup", "larger"]) for (const theme of ["light", "dark"]) {
      const p = await H.newPage(br, size === "ph" ? "phone" : "laptop", { viewport: vp, deviceScaleFactor: 1 });
      await p.addInitScript(([t, th]) => { try { localStorage.setItem("mb-text-size", t); localStorage.setItem("mb-theme", th); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} }, [text, theme]);
      await H.openApp(p, `view=group&id=${g.id}`); await p.waitForSelector("#gc-text", { state: "visible" }); await p.waitForTimeout(1200);
      const tag = `${size}-${text}-${theme}`;
      await p.screenshot({ path: `${DIR}/${pre}-group-${tag}.png` });
      const rb = p.locator(".msg-row.bot [data-q-reply]").last(); await rb.scrollIntoViewIfNeeded(); await rb.locator("xpath=ancestor::*[contains(@class,\"msg-row\")]").hover(); await rb.click();
      await p.waitForTimeout(500);
      await p.screenshot({ path: `${DIR}/${pre}-reply-${tag}.png` });
      const st = await p.evaluate(() => { const c = document.querySelector(".q-cards"), t = document.querySelector("#gc-scroll"); return { ir: !!document.querySelector(".q-ir"), cards: c && { op: getComputedStyle(c).opacity, h: Math.round(c.getBoundingClientRect().height) }, thread: t && Math.round(t.getBoundingClientRect().height) }; });
      console.log(tag, JSON.stringify(st), "issues:", (await p.evaluate(detect, { ignore: require("./ignore") })).map((i) => i.kind + ":" + i.el).join(" | "));
      await p.context().close();
    }
  await br.close();
})();
