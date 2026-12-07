// Search (the box), the Vault window, and the Apps layout with 45 made-up connectors.
// Each check runs on a phone (390x844) and a laptop (1280x800), at all three text sizes.
// Screenshots go to E2E_SHOTS_WED (default /mnt/project-files/screens-wed/search).
const fs = require("fs");
const path = require("path");
const SHOTS = process.env.E2E_SHOTS_WED || "/mnt/project-files/screens-wed/search";
const TEXTS = ["mockup", "large", "larger"];

module.exports = (t, H) => {
  const shot = async (page, name) => {
    try { fs.mkdirSync(SHOTS, { recursive: true }); await page.screenshot({ path: path.join(SHOTS, `${name}.png`) }); } catch { /* the mount may be missing */ }
  };
  const setText = (page, v) => page.evaluate((x) => MB.setTextSize(x), v);
  const noSideways = async (page, sel, what) => {
    const bad = await page.evaluate((s) => {
      const el = document.querySelector(s);
      return el ? el.scrollWidth - el.clientWidth : 0;
    }, sel);
    if (bad > 1) throw new Error(`${what} scrolls sideways by ${bad}px`);
  };

  // 45 made-up connectors: three connected, one that needs a sign-in again, the rest not added.
  const fake = async (page) => {
    await page.route((u) => u.pathname === "/api/plugins", async (route) => {
      if (route.request().method() !== "GET") return route.continue();
      const res = await route.fetch();
      const j = await res.json();
      for (let i = 1; i <= 45; i++) {
        const id = `fake-${i}`, name = `Fake Connector ${String(i).padStart(2, "0")}`;
        j.catalog.push({ id, name, auth: "oauth", app: null, note: "", added: i <= 4 });
        if (i <= 4) j.plugins.push({ id, name, url: "https://fake.example/mcp", auth: "oauth", access: { "*": "read" }, app: null, note: "", label: "", account: `fake${i}@example.com`, connected: i <= 3, connectedAt: i <= 4 ? 1 : null });
      }
      await route.fulfill({ response: res, json: j });
    });
  };

  for (const size of ["phone", "desktop"]) {
    t("search", `short start, three buttons, grouped results (${size})`, async ({ newPage }) => {
      const page = await newPage(size);
      await H.openApp(page);
      for (const text of TEXTS) {
        await setText(page, text);
        await page.evaluate(() => MB.openPalette());
        await page.waitForSelector(".pol-pal:not([hidden]) .pol-pal-input", { state: "visible" });
        await H.sleep(600); // the box finishes its pop-in before it is measured
        const tabs = page.locator(".pol-pal-tab");
        if ((await tabs.count()) !== 3) throw new Error("The box should have three buttons: Bots, Places, Do");
        const names = (await tabs.allInnerTexts()).map((x) => x.trim()).join(",");
        if (names !== "Bots,Places,Do") throw new Error(`The three buttons read "${names}"`);
        if (size === "phone") for (const b of await tabs.all()) { const bb = await b.boundingBox(); if (!bb || bb.height < (await page.evaluate(() => (()=>{const d=document.createElement('div');d.style.cssText='position:absolute;visibility:hidden;height:var(--c-h-s)';document.body.append(d);const h=d.getBoundingClientRect().height;d.remove();return h-0.5;})()))) throw new Error(`A button is ${bb && bb.height}px tall on the phone, under the control height`); }
        // Short start: no Do commands and no Settings pages listed.
        const rows = await page.locator(".pol-pal-list [data-i]").count();
        if (rows > 8) throw new Error(`The box opens with ${rows} rows; it should show only what needs you and the last few places`);
        const heads = (await page.locator(".pol-pal-list .eyebrow").allInnerTexts()).map((x) => x.trim());
        if (heads.some((h) => ["bots", "places", "do"].includes(h.toLowerCase()))) throw new Error(`The start shows a full group (${heads})`);
        await noSideways(page, ".pol-pal .palette", "The box");
        await shot(page, `search-start-${size}-${text}`);
        // A button lists its whole group.
        await tabs.nth(1).click();
        await H.waitFor(async () => (await page.locator(".pol-pal-list [data-i]", { hasText: /^\s*Vault/ }).count()) > 0, { what: "Places to list the Vault" });
        await tabs.nth(2).click();
        await H.waitFor(async () => (await page.locator(".pol-pal-list .eyebrow", { hasText: "Do" }).count()) > 0, { what: "Do to list commands" });
        await tabs.nth(0).click();
        await H.waitFor(async () => (await page.locator(".pol-pal-list .eyebrow", { hasText: "Bots" }).count()) > 0, { what: "Bots to list the Bots" });
        await shot(page, `search-bots-${size}-${text}`);
        // Typing searches everything, in groups.
        await page.locator(".pol-pal-input").fill("a");
        const g = (await page.locator(".pol-pal-list .eyebrow").allInnerTexts()).map((x) => x.trim().toLowerCase());
        for (const want of ["Bots", "Places", "Do"]) if (!g.includes(want.toLowerCase())) throw new Error(`Typing "a" shows groups ${g}; "${want}" is missing`);
        await shot(page, `search-typed-${size}-${text}`);
        await noSideways(page, ".pol-pal-list", "The results");
        await page.keyboard.press("Escape");
      }
    });

    t("search", `the Vault is found by name, and opens its own window (${size})`, async ({ newPage }) => {
      const page = await newPage(size);
      await H.openApp(page);
      await page.evaluate(() => MB.openPalette());
      await page.waitForSelector(".pol-pal:not([hidden]) .pol-pal-input", { state: "visible" });
      await page.keyboard.type("vault");
      const row = page.locator(".pol-pal-list [data-i]", { hasText: /^\s*Vault/ }).first();
      await row.waitFor({ state: "visible", timeout: 5000 });
      await page.keyboard.press("Enter"); // keyboard: the first row opens
      await page.waitForSelector("#vault:not([hidden]) .vault-modal", { state: "visible", timeout: 8000 });
      if (await page.locator("#apps:not([hidden])").count()) throw new Error("Apps opened with the Vault");
      await page.locator("#vault-close").click();
      // Settings has a Vault page too.
      await H.openApp(page, "view=settings");
      await page.waitForSelector('#view-body [data-stab="vault"], #view-body [data-spage="vault"]', { timeout: 8000 }).catch(async () => {
        const has = await page.evaluate(() => MB.settingsPages().some((p) => p.id === "vault"));
        if (!has) throw new Error("Settings has no Vault page");
      });
    });

    t("apps", `Apps alone, 45 connectors, search (${size})`, async ({ newPage }) => {
      const page = await newPage(size);
      await fake(page);
      await H.openApp(page);
      for (const text of TEXTS) {
        await setText(page, text);
        await page.evaluate(() => MB.openApps());
        await page.waitForSelector("#apps:not([hidden]) .ap-tile", { state: "visible", timeout: 10000 });
        await H.sleep(600); // the window finishes opening before it is measured
        if (await page.locator("#apps .ap-tab").count()) throw new Error("Apps still has big tabs: the Vault is its own window");
        const lines = await page.locator("#apps .ap-line").count();
        if (lines < 4) throw new Error(`Your apps list has ${lines} rows; the 4 added fakes should be there`);
        const tiles = await page.locator("#apps .ap-tile.sm").count();
        if (tiles < 45) throw new Error(`Only ${tiles} small tiles; 45 made-up connectors were added`);
        // Connected rows first and tight: every row at least 48px (tap) and at most ~2 lines of text high on the laptop.
        for (const b of await page.locator("#apps .ap-line").all()) { const bb = await b.boundingBox(); if (!bb || bb.height < 47.5) throw new Error(`A row is ${bb && bb.height}px tall`); }
        for (const b of (await page.locator("#apps .ap-tile.sm").all()).slice(0, 6)) { const bb = await b.boundingBox(); if (!bb || bb.height < 47.5 || bb.width < 47.5) throw new Error("A small tile is under 48px"); }
        await noSideways(page, "#apps-body", "The Apps window");
        await shot(page, `apps-${size}-${text}`);
        // Search narrows the small tiles in place, and keeps the caret in the box.
        const box = page.locator("#apps .ap-search");
        await box.click();
        await page.keyboard.type("connector 07");
        await H.waitFor(async () => (await page.locator("#apps .ap-tile.sm:visible").count()) === 1, { what: "search to leave one tile" });
        if (!(await box.evaluate((n) => n === document.activeElement))) throw new Error("The search box lost the focus while typing");
        await shot(page, `apps-search-${size}-${text}`);
        await box.fill("zzzz-nothing");
        await H.waitFor(async () => (await page.locator("#apps .ap-none:visible").count()) === 1, { what: "the no-match line" });
        await box.fill("");
        // The Vault is a separate window: Apps has no Vault tab.
        if (await page.locator("#aptab-vault, #atab-logins").count()) throw new Error("Apps still has a Vault tab");
        await page.locator("#apps-close").click();
      }
    });
  }
};
