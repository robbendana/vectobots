// Settings > Computer > App freezes: a posted report shows as one row, Details opens, Clear asks first and then empties the list.
module.exports = (t, H) => {
  for (const size of ["desktop", "phone"]) {
    t("freezes", `App freezes page lists a report, opens Details, and Clear asks first (${size})`, async ({ newPage }) => {
      await H.api("DELETE", "/api/stalls");
      const page = await newPage(size);
      await H.openApp(page);
      // Posted from the page (the owner), as the recorder does. A Bot's call is not saved.
      await H.api("DELETE", "/api/stalls");
      const bot = await H.api("POST", "/api/stall", { stalledMs: 9000 }, { noAuth: true, headers: { Authorization: "Bearer " + H.BOT_TOKEN } });
      if (!bot.ok || (await H.api("GET", "/api/stalls")).body.stalls.length) throw new Error("a Bot's report was saved");
      const ok = await page.evaluate(async () => (await fetch("/api/stall", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify({ stalledMs: 7000, openCalls: ["render"], userMarks: ["tap Chats"], slow: ["longtask 7000ms"], lastMarks: ["event status"], page: "#chats" }) })).ok);
      if (!ok) throw new Error("post failed");
      await page.waitForFunction(() => MB._tabs.some((x) => x.id === "freezes"), null, { timeout: 15000 });
      await page.evaluate(() => MB.openSettings("freezes"));
      const row = page.locator(".fz-row").first();
      await row.waitFor({ state: "visible", timeout: 10000 });
      const title = await row.locator(".s-t").innerText();
      if (!/Stuck for 7 seconds/.test(title)) throw new Error(`row title: ${title}`);
      await row.locator("[data-fz-tog]").click();
      if (!(await row.locator(".fz-pre").isVisible())) throw new Error("Details did not open");
      await H.shot(page, `freezes-${size}`);
      await page.locator("[data-fz-clear]").click();
      const d = page.getByRole("dialog");
      await d.waitFor({ state: "visible", timeout: 8000 });
      await d.getByRole("button", { name: "Cancel" }).click().catch(async () => { await page.keyboard.press("Escape"); });
      if ((await H.api("GET", "/api/stalls")).body.stalls.length < 1) throw new Error("Cancel still cleared the reports");
      await page.locator("[data-fz-clear]").click();
      await d.waitFor({ state: "visible", timeout: 8000 });
      await d.getByRole("button", { name: "Clear" }).click();
      await page.locator(".fz-row").waitFor({ state: "detached", timeout: 8000 });
      if ((await H.api("GET", "/api/stalls")).body.stalls.length) throw new Error("Clear did not empty the list");
      if (page.errors.length) throw new Error(page.errors.join("; "));
    });
  }
};
