// Sign-in that lasts, the installable app, and the live line healing itself.
module.exports = (t, H) => {
  // A browser with no saved password: the way a phone opens the app.
  const fresh = async (browser, size, state) => {
    const ctx = await browser.newContext({ viewport: H.SIZES[size], deviceScaleFactor: 1, isMobile: size === "phone", hasTouch: size === "phone", storageState: state });
    const page = await ctx.newPage();
    page.errors = []; page.size = size;
    page.on("pageerror", (e) => page.errors.push(e.message));
    return { ctx, page };
  };

  for (const size of ["phone", "desktop"]) t("signin", `sign in once, stay signed in, sign out (${size})`, async ({ browser }) => {
    const { ctx, page } = await fresh(browser, size);
    try {
      await page.goto(H.BASE + "/");
      if (!page.url().includes("/login")) throw new Error(`Expected the sign-in page, got ${page.url()}`);
      await H.shot(page, "signin-page");
      await page.fill("#password", "wrong");
      await page.click("button[type=submit]");
      await page.waitForSelector("#err:not([hidden])", { timeout: 10000 });
      await H.shot(page, "signin-wrong");
      await page.fill("#password", "dev");
      await page.click("button[type=submit]");
      await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
      const c = (await ctx.cookies()).find((x) => x.name === "mb_session");
      if (!c) throw new Error("No session cookie");
      if (!c.httpOnly) throw new Error("Session cookie must be HttpOnly");
      const days = (c.expires * 1000 - Date.now()) / 864e5;
      if (days < 390) throw new Error(`Session lasts only ${days.toFixed(0)} days`);
      if (page.errors.length) throw new Error(page.errors[0]);

      // Close the browser and open it again: still signed in.
      const state = await ctx.storageState();
      const again = await fresh(browser, size, state);
      try {
        await again.page.goto(H.BASE + "/");
        if (again.page.url().includes("/login")) throw new Error("Asked to sign in again after reopening");
        await again.page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
      } finally { await again.ctx.close(); }

      // Sign out from Settings > You > This device.
      await page.evaluate(() => MB.openSettings("device"));
      await page.waitForSelector("[data-signout]", { timeout: 10000 });
      await H.shot(page, "signin-this-device");
      await page.click("[data-signout]");
      await page.waitForURL(/\/login/, { timeout: 10000 });
      const st = await page.evaluate(() => fetch("/api/state").then((r) => r.status));
      if (st !== 401) throw new Error(`After sign out /api/state gave ${st}`);
      // The old cookie no longer works anywhere.
      const old = await fresh(browser, size, state);
      try {
        await old.page.goto(H.BASE + "/");
        if (!old.page.url().includes("/login")) throw new Error("A signed-out session still worked");
      } finally { await old.ctx.close(); }
    } finally { await ctx.close(); }
  });

  t("signin", "phone can install the app", async ({ browser }) => {
    for (const p of ["/manifest.webmanifest", "/sw.js", "/icons/icon-192.png", "/icons/icon-512.png", "/icons/maskable-512.png", "/login"]) {
      const r = await H.api("GET", p, undefined, { noAuth: true });
      if (r.status !== 200) throw new Error(`${p} gave ${r.status} without sign-in`);
    }
    const m = (await H.api("GET", "/manifest.webmanifest", undefined, { noAuth: true })).body;
    // A phone keeps the name it was installed with, so every install surface must say the product name.
    const NAME = (await H.api("GET", "/api/state")).body.product;
    const login = (await H.api("GET", "/login", undefined, { noAuth: true })).body;
    const index = (await H.api("GET", "/")).body;
    if (m.name !== NAME || m.short_name !== NAME) throw new Error(`Manifest says ${m.name} / ${m.short_name}, not ${NAME}`);
    if (!String(login).includes(`<b>${NAME}</b>`)) throw new Error("Sign-in page doesn't say " + NAME);
    if (!String(index).includes(`apple-mobile-web-app-title" content="${NAME}"`)) throw new Error("Home screen title isn't " + NAME);
    if (m.display !== "standalone" || !m.icons.some((i) => i.sizes === "512x512") || !m.icons.some((i) => i.sizes === "192x192")) throw new Error("Manifest is missing what Chrome needs");
    const page = await (async () => { const { page } = await fresh(browser, "phone"); return page; })();
    try {
      await page.goto(H.BASE + "/login");
      await page.fill("#password", "dev");
      await page.click("button[type=submit]");
      await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
      await page.waitForFunction(() => navigator.serviceWorker.controller || navigator.serviceWorker.ready.then(() => true), null, { timeout: 10000 });
      // Ask Chrome itself whether the page can be installed.
      const cdp = await page.context().newCDPSession(page);
      const r = await H.waitFor(async () => {
        const x = await cdp.send("Page.getInstallabilityErrors");
        return x.installabilityErrors.length === 0 ? x : null;
      }, { timeout: 10000, what: "no installability errors" }).catch(async () => cdp.send("Page.getInstallabilityErrors"));
      if (r.installabilityErrors.length) throw new Error("Chrome says: " + r.installabilityErrors.map((e) => e.errorId).join(", "));
    } finally { await page.context().close(); }
  });

  t("signin", "live line comes back after the phone goes offline", async ({ newPage }) => {
    const page = await newPage("phone");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await page.context().setOffline(true);
    await H.sleep(1500);
    await page.context().setOffline(false);
    const b = await H.botByName("Do-it-all");
    await H.sendViaApi(b.id, "after the drop");
    await H.waitFor(async () => (await page.locator("#messages").innerText()).includes("after the drop"), { timeout: 20000, what: "the message to arrive live after reconnecting" });
    // Coming back must not move you: open Settings, drop the line, and you are still in Settings after it heals.
    await page.evaluate(() => MB.openSettings("device"));
    await page.waitForSelector("[data-signout]");
    await page.evaluate(() => { window.__opens = 0; const O = EventSource; window.EventSource = class extends O { constructor(...a) { super(...a); window.__opens++; } }; });
    await page.context().setOffline(true);
    await page.evaluate(() => dispatchEvent(new Event("online"))); // reopen now, while the network is down
    await H.sleep(800);
    await page.context().setOffline(false);
    await page.evaluate(() => dispatchEvent(new Event("online")));
    await H.waitFor(async () => (await page.evaluate(() => window.__opens)) >= 2, { what: "the line to reopen" });
    await H.sleep(1500); // the resync after the reopen
    if (!(await page.locator("[data-signout]").isVisible())) throw new Error("Reconnecting moved you off the page you were on");
    // Requests made while offline. A reopen now resyncs the page (it did not on the first reopen before), so such a request can be
    // on its way when the line drops again; the Library's list logs that as "TypeError: Failed to fetch".
    page.errors = page.errors.filter((e) => !/ERR_INTERNET_DISCONNECTED|TypeError: Failed to fetch/.test(e));
  });
};
