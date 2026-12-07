// Renders still pictures of the prototype into ../mockups-v2. Run: node docs/ui-redesign/v2/shoot.js [name ...]
const { chromium } = require("playwright");
const path = require("path");
const url = "file://" + path.join(__dirname, "index.html");
const out = path.join(__dirname, "..", "mockups-v2");
const DESK = ["home", "chat", "chat-screen", "control", "hands", "hands-control", "screens", "waiting", "waiting-decision", "waiting-empty", "review", "review-item", "activity", "palette", "details", "routines", "library", "memory", "prefs", "new-bot"];
const PHONE = ["home", "bots", "chat", "hands-chat", "hands-control", "waiting", "waiting-item", "review", "screens"];
(async () => {
  const only = process.argv.slice(2);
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
  await shot("home", false, { as: "home-full", vp: { width: 1280, height: 1130 } });
  for (const s of PHONE) await shot(s, true);
  await browser.close();
})();
