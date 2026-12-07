// Signed out: one banner, the page stays, the unsent message stays, and the banner leaves once signed in again.
module.exports = (t, H) => {
  t("signedout", "a signed-out answer shows a banner and keeps the unsent message", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await page.fill("#input", "half written thought");
    const url = page.url();
    // The server says "signed out" for the sign-in check until we let it through.
    let out = true;
    await page.route("**/api/state", (r) => (out ? r.fulfill({ status: 401, body: "{}" }) : r.continue()));
    await page.evaluate(() => window.MB_signedOut());
    await page.waitForSelector(".mb-out");
    if (page.url() !== url) throw new Error("The page left to the sign-in page");
    if ((await page.inputValue("#input")) !== "half written thought") throw new Error("The unsent message was lost");
    const href = await page.getAttribute(".mb-out a", "href");
    if (!href.startsWith("/login?next=")) throw new Error("The banner link is wrong: " + href);
    if ((await page.locator(".mb-out").count()) !== 1) throw new Error("More than one banner");
    // The banner is a row of its own above the top bar and pushes the app down: it does not cover anything, and the page still fits the window.
    const lay = await page.evaluate(() => { const b = document.querySelector(".mb-out").getBoundingClientRect(), a = document.querySelector(".app").getBoundingClientRect(); return { pos: getComputedStyle(document.querySelector(".mb-out")).position, bBottom: Math.round(b.bottom), bTop: Math.round(b.top), aTop: Math.round(a.top), aBottom: Math.round(a.bottom), vh: innerHeight, scroll: document.documentElement.scrollHeight }; });
    if (lay.pos === "fixed" || lay.bTop !== 0 || lay.aTop < lay.bBottom - 1) throw new Error(`the banner overlaps the app: ${JSON.stringify(lay)}`);
    if (lay.aBottom > lay.vh + 1 || lay.scroll > lay.vh + 1) throw new Error(`the app no longer fits the window under the banner: ${JSON.stringify(lay)}`);
    if ((await page.getAttribute(".mb-out a", "target")) !== "_blank") throw new Error("in a browser tab the banner link should open a new tab");
    await H.shot(page, "signedout-banner");
    out = false; // signed in again in the other tab
    await page.evaluate(() => dispatchEvent(new Event("focus")));
    await H.waitFor(async () => (await page.locator(".mb-out").count()) === 0, { what: "the banner to go away" });
    if ((await page.inputValue("#input")) !== "half written thought") throw new Error("The unsent message was lost after sign-in");
  });

  t("signedout", "in a home-screen app, Sign in again signs in in the same window and the unsent message is saved first", async ({ newPage }) => {
    const page = await newPage("phone", { serviceWorkers: "block" }); // the app's service worker would answer the sign-in page itself
    await page.addInitScript(() => { Object.defineProperty(navigator, "standalone", { value: true }); });
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await page.fill("#input", "typed in the app window");
    await page.evaluate(() => window.MB_signedOut());
    await page.waitForSelector(".mb-out");
    if (await page.getAttribute(".mb-out a", "target")) throw new Error("in a home-screen app the banner link must not open a new tab");
    await page.route("**/login**", (r) => r.fulfill({ status: 200, contentType: "text/html", body: "<title>login</title>" }));
    await page.evaluate(() => localStorage.clear());
    const to = page.waitForURL(/\/login\?next=/, { timeout: 8000 });
    await page.locator(".mb-out a").click();
    await to;
    const kept = await page.evaluate(() => Object.entries(localStorage).filter(([k]) => k.startsWith("mb-draft:")).map(([, v]) => v));
    if (!kept.includes("typed in the app window")) throw new Error(`the unsent message was not saved before leaving: ${JSON.stringify(kept)}`);
  });

  t("signedout", "the sign-in check answers 401 when signed out and gives a Bot's token nothing", async () => {
    const anon = await H.api("GET", "/api/session", undefined, { noAuth: true });
    if (anon.status !== 401) throw new Error(`signed out should be 401, got ${anon.status}`);
    const bot = await fetch(H.BASE + "/api/session", { headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } });
    if (bot.status !== 204 || (await bot.text()) !== "") throw new Error(`a Bot's token should get an empty 204, got ${bot.status}`);
  });
};
