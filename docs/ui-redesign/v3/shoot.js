// Renders still pictures of the prototype into ../mockups-v3. Run: node docs/ui-redesign/v3/shoot.js [name ...]
const { chromium } = require("playwright");
const path = require("path");
const url = "file://" + path.join(__dirname, "index.html");
const out = path.join(__dirname, "..", "mockups-v3");
const DESK = ["today", "today-hands", "today-review", "today-choice", "today-teach", "today-clear", "box", "chat", "chat-ask", "about", "chat-screen", "hands", "hands-control", "library", "review-item", "rules", "settings", "set-you", "set-ai", "set-spend", "set-accounts", "set-notify", "set-safe", "set-computer", "activity", "new-bot", "room", "room-notes", "room-moving"];
const PHONE = ["today", "today-review", "today-clear", "bots", "chat-ask", "about", "library", "room", "settings", "set-ai", "set-safe"];
(async () => {
  const only = process.argv.slice(2);
  require("fs").mkdirSync(out, { recursive: true });
  const browser = await chromium.launch();
  const shot = async (name, phone, opts = {}) => {
    const file = `${phone ? "phone" : "desktop"}-${opts.as || name}.png`;
    if (only.length && !only.some((o) => file.includes(o))) return;
    const page = await browser.newPage({ viewport: opts.vp || (phone ? { width: 390, height: 844 } : { width: 1280, height: 800 }), deviceScaleFactor: 2 });
    page.on("pageerror", (e) => console.log("ERROR", file, e.message));
    await page.goto(`${url}?s=${name}${phone ? "&phone=1" : ""}`);
    await page.waitForTimeout(700);
    await page.screenshot({ path: path.join(out, file) });
    await page.close();
    console.log(file);
  };
  for (const s of DESK) await shot(s, false);
  await shot("today", false, { as: "today-full", vp: { width: 1280, height: 1100 } });
  await shot("room-notes", false, { as: "room-full", vp: { width: 1280, height: 1560 } });
  await shot("room", true, { as: "room-full", vp: { width: 390, height: 1900 } });
  for (const s of PHONE) await shot(s, true);
  await browser.close();
})();
