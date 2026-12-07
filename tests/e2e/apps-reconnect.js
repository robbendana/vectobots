// Gmail signed in before Bots could archive, label and trash: Apps shows one plain line and one button, English and Spanish, phone and laptop.
// The server's answer for /api/plugins is replaced by one with a connected "Gmail (Work)" that has no permission to change mail.
module.exports = (t, H) => {
  const withGmail = async (page) => {
    await page.route("**/api/plugins", async (route) => {
      if (route.request().method() !== "GET") return route.continue();
      const res = await route.fetch();
      const body = await res.json();
      body.plugins = [{ id: "gmail-work", name: "Gmail (Work)", url: "https://gmailmcp.googleapis.com/mcp/v1", auth: "oauth", access: {}, app: "google", note: "", label: "Work", account: "me@example.com", connected: true, connectedAt: 1, custom: false, paused: false, needsReconnect: true }];
      body.google = { clientId: "x", secretSet: true };
      body.keyReady = true;
      await route.fulfill({ response: res, json: body });
    });
  };
  for (const [size, lang, re] of [["phone", "en", /Reconnect to let Bots archive, label and trash/], ["phone", "es", /Reconecta para que los Bots archiven, etiqueten/], ["laptop", "en", /Reconnect to let Bots archive, label and trash/]]) {
    t("apps-reconnect", `Apps: a Gmail without the permission to change mail shows one plain line and one button (${size}, ${lang})`, async ({ newPage }) => {
      const page = await newPage(size);
      await page.addInitScript((l) => { try { localStorage.setItem("mb-lang", l); } catch {} }, lang);
      await withGmail(page);
      await H.openApp(page);
      await page.evaluate(() => MB.openApps());
      await page.waitForSelector(".ap-line", { timeout: 15000 });
      const line = await page.locator(".ap-line .ap-reconnect").first().textContent();
      if (!re.test(line)) throw new Error(`the row says "${line}"`);
      if (await page.locator(".ap-line .ap-ls.warn").count()) throw new Error("the row shows a warning state: the connection must still show as on");
      if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error("sideways scroll");
      await H.shot(page, `apps-reconnect-row-${lang}`);
      await page.locator(".ap-line").first().click();
      await page.waitForSelector(".ap-sheet [data-signin]", { timeout: 8000 });
      const btn = page.locator(".ap-sheet [data-signin]").first();
      const text = await btn.textContent();
      if (!re.test(text)) throw new Error(`the button says "${text}"`);
      const h = await btn.evaluate((e) => Math.round(e.getBoundingClientRect().height));
      if (size === "phone" && h < 36) throw new Error(`button only ${h} px high`);
      await H.shot(page, `apps-reconnect-sheet-${lang}`);
    });
  }
};
