// Extra pictures: a phone Group chat with the keyboard open (reply card shown), and a laptop one-Bot chat with a quote card.
// Usage: E2E_PORT=3171 SHOT_DIR=dir node tests/layout/shoot-extra.js   (run seed.js and shoot-group.js first)
const { chromium } = require("playwright");
const H = require("../e2e/helpers");
const DIR = process.env.SHOT_DIR || require("os").tmpdir() + "/group-shots";
(async () => {
  const g = (await H.api("GET", "/api/groups")).body.find((x) => x.members.length >= 6);
  const br = await chromium.launch();
  const init = ([t, th]) => { try { localStorage.setItem("mb-text-size", t); localStorage.setItem("mb-theme", th); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} };
  for (const text of ["mockup", "larger"]) {
    const name = text === "mockup" ? "normal" : "larger";
    let p = await H.newPage(br, "phone", { viewport: { width: 412, height: 915 }, deviceScaleFactor: 1 });
    await p.addInitScript(init, [text, "light"]);
    await H.openApp(p, `view=group&id=${g.id}`); await p.waitForSelector("#gc-text", { state: "visible" }); await p.waitForTimeout(1000);
    const rb = p.locator(".msg-row.bot [data-q-reply]").last(); await rb.scrollIntoViewIfNeeded(); await rb.click(); await p.waitForTimeout(300);
    await p.setViewportSize({ width: 412, height: 560 }); await p.evaluate(() => { const t = document.querySelector("#gc-text"); t.disabled = false; t.focus(); }); await p.waitForTimeout(400);
    await p.screenshot({ path: `${DIR}/after-reply-keyboard-phone-${name}-light.png` });
    await p.context().close();
    p = await H.newPage(br, "laptop", { viewport: { width: 1280, height: 633 }, deviceScaleFactor: 1 });
    await p.addInitScript(init, [text, "light"]);
    await H.openApp(p); await H.openChat(p, "Do-it-all"); if (!(await p.locator(".msg-row.bot .bubble").count())) { await p.fill("#input", "Say hello in two sentences."); await p.click("#send"); await p.waitForSelector(".msg-row.bot .bubble", { timeout: 30000 }); } await p.waitForTimeout(1500);
    const b = p.locator(".msg-row.bot [data-q-reply]").last();
    if (await b.count()) { await b.scrollIntoViewIfNeeded(); await b.locator("xpath=ancestor::*[contains(@class,'msg-row')]").hover(); await b.click(); await p.waitForTimeout(400); }
    await p.screenshot({ path: `${DIR}/after-onebot-quote-laptop-${name}-light.png` });
    console.log(name, "quote cards:", await p.locator(".q-cards .q-card").count());
    await p.context().close();
  }
  await br.close();
})();
