// Phone layout: the Bot list, one chat at a time, and the back arrow.
// Note: on load the app reopens the last chat (it sets mobile-main), so the list is reached with the back arrow.
module.exports = (t, H) => {
  t("phone", "list, open a chat, back arrow returns to the list", async ({ newPage }) => {
    const page = await newPage("phone");
    await H.openApp(page);
    const app = page.locator(".app");
    const inChat = () => app.evaluate((el) => el.classList.contains("mobile-main"));
    await page.waitForSelector("#input", { state: "visible", timeout: 10000 });
    await page.locator("[data-mobile-back]").first().click();
    await page.waitForSelector("#bot-list .bot-row", { state: "visible", timeout: 10000 });
    if (await inChat()) throw new Error("Back should show the Bot list");
    await H.shot(page, "phone-list");
    // Open a chat from the list.
    await page.locator("#bot-list .bot-row", { hasText: "Do-it-all" }).click();
    await page.waitForSelector("#input", { state: "visible", timeout: 10000 });
    if (!(await inChat())) throw new Error("Opening a Bot should show the chat pane");
    if (await page.locator("#bot-list").isVisible()) throw new Error("The list should be hidden while a chat is open");
    await H.shot(page, "phone-chat");
    // Back again.
    const back = page.locator("[data-mobile-back]").first();
    const box = await back.boundingBox();
    if (!box || box.height < 36) throw new Error("The back arrow is too small to tap");
    await back.click();
    await page.waitForSelector("#bot-list .bot-row", { state: "visible", timeout: 5000 });
    if (await inChat()) throw new Error("Back should return to the list");
  });

  t("phone", "the keyboard (iPhone style, laid over the page) never covers the box being typed in: chat, a window, a dialog sheet, also when Safari has scrolled the page", async ({ newPage }) => {
    const page = await newPage("phone");
    // A stand-in for iPhone Safari: the keyboard covers the bottom 336 px and the page does not shrink. Only visualViewport reports it.
    await page.addInitScript(() => {
      const t = new EventTarget(); let h = innerHeight, top = 0;
      Object.defineProperty(t, "height", { get: () => h }); Object.defineProperty(t, "offsetTop", { get: () => top }); Object.defineProperty(t, "width", { get: () => innerWidth });
      Object.defineProperty(window, "visualViewport", { value: t, configurable: true });
      // on: the keyboard is up; scrolled: Safari has also moved the visible part down by 60 px (the keyboard then covers 60 px less of the page's bottom edge).
      window.__kb = (on, scrolled = 0) => { top = on ? scrolled : 0; h = on ? innerHeight - 336 : innerHeight; t.dispatchEvent(new Event("resize")); };
    });
    await H.openApp(page);
    await page.waitForSelector("#input", { state: "visible", timeout: 10000 });
    const covered = (what) => page.evaluate((w) => { const b = document.activeElement.getBoundingClientRect(), top = innerHeight - 336; return b.bottom > top + 1 || b.top < 0 ? `${w}: the box ends at ${Math.round(b.bottom)}px, the keyboard starts at ${top}px` : ""; }, what);
    await page.locator("#input").focus();
    await page.evaluate(() => window.__kb(true)); await H.sleep(400);
    const a = await covered("chat box"); if (a) throw new Error(a);
    await page.evaluate(() => { document.activeElement.blur(); window.__kb(false); });
    await H.waitFor(async () => (await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--kb").trim())) === "0px", { what: "--kb back to 0 when the keyboard closes" });
    await page.evaluate(() => MB.openNewBot());
    const box = page.locator(".modal textarea:visible, .modal input:visible").first();
    await box.waitFor({ state: "visible", timeout: 10000 });
    await box.focus();
    await page.evaluate(() => window.__kb(true)); await H.sleep(400);
    const b = await covered("New Bot window"); if (b) throw new Error(b);
    await H.shot(page, "phone-keyboard-window");
    // A dialog sheet with a box (the shared MB.dialog), with Safari's scroll as well: --kb takes the scroll off.
    await page.keyboard.press("Escape"); await page.evaluate(() => { document.activeElement?.blur(); window.__kb(false); }); await H.sleep(300);
    await page.evaluate(() => MB.dialog({ title: "Why?", body: '<textarea id="kbt" class="k-field" rows="3"></textarea>', actions: [{ label: "Cancel" }, { label: "OK" }] }));
    await page.locator("#kbt").waitFor({ state: "visible", timeout: 5000 });
    await page.locator("#kbt").focus();
    await page.evaluate(() => window.__kb(true, 60)); await H.sleep(400);
    const kb = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--kb").trim());
    if (kb !== "276px") throw new Error(`--kb should be 336 - 60 = 276px when Safari has scrolled 60 px, got ${kb}`);
    const c = await page.evaluate(() => { const d = document.querySelector(".k-dialog").getBoundingClientRect(); return Math.round(innerHeight - d.bottom); });
    if (Math.abs(c - 276) > 1) throw new Error(`the dialog sheet should end 276 px above the bottom edge (above the keyboard), it ends ${c} px above`);
    await H.shot(page, "phone-keyboard-dialog");
  });

  t("phone", "no sideways scrolling on the chat or the list", async ({ newPage }) => {
    const page = await newPage("phone");
    await H.openApp(page);
    const wide = () => page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
    await page.waitForSelector("#input", { state: "visible" });
    if (await wide()) throw new Error("The chat scrolls sideways");
    await page.locator("[data-mobile-back]").first().click();
    await page.waitForSelector("#bot-list .bot-row", { state: "visible" });
    if (await wide()) throw new Error("The Bot list scrolls sideways");
  });
  // Text size (Settings, You): kept per device, phone default Large, laptop default Mockup size.
  const rootPx = (page) => page.evaluate(() => parseFloat(getComputedStyle(document.documentElement).fontSize));
  const openYou = async (page) => {
    await H.openApp(page, "view=settings");
    await page.waitForFunction(() => MB.state.view === "settings", null, { timeout: 10000 });
    await page.evaluate(() => { MB._settingsTab = "you"; MB.rerenderView(); });
    await page.waitForSelector("[data-text-size]", { state: "visible", timeout: 10000 });
  };
  t("phone", "text size: phone opens on Large, Larger and Mockup size apply at once and Larger survives a reload", async ({ newPage }) => {
    const page = await newPage("phone");
    await openYou(page);
    if ((await rootPx(page)) !== 18) throw new Error("A phone with nothing stored should open at Large (18 px)");
    if ((await page.locator("[data-text-size=large]").getAttribute("aria-checked")) !== "true") throw new Error("Large should be marked as chosen");
    for (const id of ["mockup", "large", "larger"]) {
      const b = await page.locator(`[data-text-size=${id}]`).boundingBox();
      if (!b || b.height < 48) throw new Error(`The ${id} choice is under 48 px tall`);
    }
    await page.locator("[data-text-size=larger]").click();
    if ((await rootPx(page)) !== 20) throw new Error("Larger should set the root to 20 px at once");
    if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1)) throw new Error("Settings scrolls sideways at Larger");
    await page.reload({ waitUntil: "load" });
    if ((await rootPx(page)) !== 20) throw new Error("Larger did not survive a reload");
    await openYou(page);
    if ((await page.locator("[data-text-size=larger]").getAttribute("aria-checked")) !== "true") throw new Error("Larger should still be marked after a reload");
    await page.locator("[data-text-size=mockup]").click();
    if ((await rootPx(page)) !== 16) throw new Error("Mockup size should restore 16 px");
    await page.reload({ waitUntil: "load" });
    if ((await rootPx(page)) !== 16) throw new Error("Mockup size did not survive a reload");
  });

  t("phone", "text size: the laptop opens on Mockup size", async ({ newPage }) => {
    const page = await newPage("desktop");
    await openYou(page);
    if ((await rootPx(page)) !== 16) throw new Error("A laptop with nothing stored should open at Mockup size (16 px)");
    if ((await page.locator("[data-text-size=mockup]").getAttribute("aria-checked")) !== "true") throw new Error("Mockup size should be marked as chosen");
    await page.locator("[data-text-size=large]").click();
    if ((await rootPx(page)) !== 18) throw new Error("Large should set the root to 18 px");
  });

  // Motion (Settings, You, under Text size): Lively by default, Calm kept per device, reduced motion means Calm.
  const motion = (page) => page.evaluate(() => document.documentElement.getAttribute("data-motion"));
  // Loops that keep running outside a Bot face (a face keeps its own working motion in Calm).
  const loopsOutsideFaces = (page) => page.evaluate(() => document.getAnimations()
    .filter((a) => a.playState === "running" && a.effect && a.effect.getTiming().iterations === Infinity && a.effect.target && !a.effect.target.closest("svg.face, .fw"))
    .map((a) => `${a.animationName || "animation"} on ${a.effect.target.className || a.effect.target.tagName}${a.effect.pseudoElement || ""}`));
  t("phone", "motion: Lively by default, Calm applies at once, survives a reload and stops every loop but the faces", async ({ newPage }) => {
    // Do-it-all, not Anchor: an earlier check can leave an approval waiting on Anchor, and a Bot that needs you shows as "Needs you", never as working.
    const anchor = await H.botByName("Do-it-all");
    const page = await newPage("desktop");
    await openYou(page);
    if ((await motion(page)) !== "lively") throw new Error(`A normal browser with nothing stored should open Lively, it has "${await motion(page)}"`);
    if ((await page.locator("[data-motion-pick=lively]").getAttribute("aria-checked")) !== "true") throw new Error("Lively should be marked as chosen");
    // One Bot working, so the wall has its glow and running light. Sent only now: opening the page under load can use up a short window.
    const sentAt = Date.now();
    await H.sendViaApi(anchor.id, "!slow 40");
    await H.waitFor(async () => (await page.locator("#bot-list .cell.s-working, #primary-bot .cell.s-working, .cell.s-working").count()) > 0, { timeout: 20000, what: "a working Bot on the wall" });
    if (!(await loopsOutsideFaces(page)).length) throw new Error("In Lively the working Bot's cell should glow (a loop outside the face); nothing loops, so the Calm check below proves nothing");
    await page.locator("[data-motion-pick=calm]").click();
    if ((await motion(page)) !== "calm") throw new Error("Calm should set data-motion=calm at once");
    for (const id of ["lively", "calm"]) {
      const b = await page.locator(`[data-motion-pick=${id}]`).boundingBox();
      if (!b || b.height < 40) throw new Error(`The ${id} choice is under 40 px tall on the laptop`);
    }
    await page.reload({ waitUntil: "load" });
    if ((await motion(page)) !== "calm") throw new Error("Calm did not survive a reload");
    await H.waitFor(async () => (await page.locator(".cell.s-working").count()) > 0, { timeout: 20000, what: "the working Bot after the reload" });
    await page.waitForTimeout(1200);
    let left = await loopsOutsideFaces(page);
    if (left.length) throw new Error(`In Calm these still loop outside a face on the Bots wall: ${left.join("; ")}`);
    const faces = await page.evaluate(() => document.getAnimations().filter((a) => a.playState === "running" && a.effect?.target?.closest?.(".fw.working")).length);
    if (!faces) throw new Error("In Calm the working Bot's face should keep moving");
    await page.evaluate(() => { location.hash = "view=waiting"; });
    await page.waitForFunction(() => MB.state.view === "waiting", null, { timeout: 10000 });
    await page.waitForTimeout(1200);
    left = await loopsOutsideFaces(page);
    if (left.length) throw new Error(`In Calm these still loop outside a face on Today: ${left.join("; ")}`);
    await openYou(page);
    if ((await page.locator("[data-motion-pick=calm]").getAttribute("aria-checked")) !== "true") throw new Error("Calm should still be marked after a reload");
    await page.locator("[data-motion-pick=lively]").click();
    if ((await motion(page)) !== "lively") throw new Error("Lively should come back at once");
    // The Bot is busy for 40 s; later checks may send to it and wait for a reply, so let the short job end first.
    await page.waitForTimeout(Math.max(0, sentAt + 42000 - Date.now()));
  });

  t("phone", "motion: with reduced motion asked by the system and nothing stored, the page is Calm", async ({ newPage }) => {
    const page = await newPage("phone", { reducedMotion: "reduce" });
    await H.openApp(page);
    if ((await motion(page)) !== "calm") throw new Error(`Reduced motion should open Calm, the page has "${await motion(page)}"`);
    await page.emulateMedia({ reducedMotion: "no-preference" });
    await H.waitFor(async () => (await motion(page)) === "lively", { timeout: 5000, what: "the page to follow the system back to Lively (nothing is stored)" });
  });

  // The model and effort (stage 2): detail on demand. They sit as two rows in the chat's "..." menu, on the phone and the laptop alike; no chips above the box, no selects in view.
  const pickViaMenu = async (page, id) => {
    await page.locator("#chat-more").click();
    const menu = page.locator(".k-pop.k-chatmenu");
    await menu.waitFor({ state: "visible", timeout: 3000 });
    await menu.locator(`[data-pick="${id}"]`).click();
    const sheet = page.locator(".k-pop.k-picker");
    await sheet.waitFor({ state: "visible", timeout: 3000 });
    return sheet;
  };
  t("phone", "model and effort: two rows in the chat's ... menu, a sheet changes the choice, the next run uses it", async ({ newPage }) => {
    const doit = await H.botByName("Do-it-all");
    const page = await newPage("phone");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await page.waitForFunction(() => document.querySelector("#effort-select").options.length > 1, null, { timeout: 15000 });
    if (await page.locator("#model-chips").isVisible()) throw new Error("The model and effort chips show above the box");
    if (await page.locator("#model-select").isVisible()) throw new Error("A model select shows in the chat");
    await page.locator("#chat-more").click();
    const menu = page.locator(".k-pop.k-chatmenu");
    await menu.waitFor({ state: "visible", timeout: 3000 });
    for (const id of ["model-select", "effort-select"]) {
      const row = menu.locator(`[data-pick="${id}"]`);
      const b = await row.boundingBox();
      if (!b || b.height < 44) throw new Error(`${id} row is under 44 px tall`);
      const want = await page.locator("#" + id).evaluate((s) => s.selectedOptions[0].textContent);
      if (!(await row.innerText()).includes(want)) throw new Error(`The row for ${id} does not show the current value "${want}"`);
    }
    if (!/Spent today/.test(await menu.innerText())) throw new Error("The menu should start with Spent today");
    await page.keyboard.press("Escape");
    await menu.waitFor({ state: "detached", timeout: 3000 });
    const sheet = await pickViaMenu(page, "effort-select");
    if (!(await sheet.evaluate((el) => el.classList.contains("sheet")))) throw new Error("On a phone the choices open as a sheet from the bottom");
    const rows = sheet.locator(".k-mi");
    for (let i = 0; i < await rows.count(); i++) { const b = await rows.nth(i).boundingBox(); if (!b || b.height < 48) throw new Error("A row in the sheet is under 48 px tall"); }
    if ((await sheet.locator(".k-mi.on").count()) !== 1) throw new Error("The sheet should mark the current choice");
    await sheet.locator(".k-mi", { hasText: /^High$/ }).click();
    await sheet.waitFor({ state: "detached", timeout: 3000 });
    if ((await page.locator("#effort-select").inputValue()) !== "high") throw new Error("Choosing High in the sheet did not change the effort select");
    await H.waitFor(async () => (await H.botByName("Do-it-all")).effort === "high", { what: "the Bot to keep effort high" });
    if (!(await page.evaluate(() => document.activeElement?.id === "input"))) throw new Error("The message box should have the focus back after a choice");
    // The next run is started with that effort (the stand-in AI prints its own --effort argument).
    await page.locator("#input").fill("!sh tr '\\0' '\\n' < /proc/$PPID/cmdline | grep -a -x -A1 -e --effort");
    await page.locator("#send").click();
    // The chat cuts "--effort" to a small mark and keeps the exact words in its "Show full text" fold, so read textContent (a line break leaves no space).
    await H.waitFor(async () => /--effort\s*high/.test(await page.locator("#messages").evaluate((el) => el.textContent)), { timeout: 30000, what: "the next run to be started with --effort high" });
    await H.api("PATCH", `/api/bots/${doit.id}`, { effort: doit.effort || null });
  });

  t("phone", "model and effort: the laptop has the same two rows in the ... menu and no chips or selects in view", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    await H.openChat(page, "Do-it-all");
    await page.waitForFunction(() => document.querySelector("#effort-select").options.length > 1, null, { timeout: 15000 });
    if (await page.locator("#model-chips").isVisible()) throw new Error("The phone chips show on the laptop");
    if (await page.locator("#model-select").isVisible()) throw new Error("The model select shows on the laptop: it moved into the ... menu");
    const sheet = await pickViaMenu(page, "model-select");
    if (await sheet.evaluate((el) => el.classList.contains("sheet"))) throw new Error("On a laptop the choices open as a small list under the button, not a sheet");
    await page.keyboard.press("Escape");
    await sheet.waitFor({ state: "detached", timeout: 3000 });
  });

  t("phone", "every control has a tap area of at least 44 px (tests/tap-targets.js, 412 x 915)", async () => {
    const r = require("child_process").spawnSync("node", [require("path").join(__dirname, "..", "tap-targets.js")], { encoding: "utf8", env: { ...process.env, SHOTS_PORT: process.env.E2E_PORT || "3112" }, timeout: 240000 });
    if (r.status !== 0) throw new Error("controls under 44 px: " + (r.stdout || r.stderr || "").split("\n").filter((l) => l.startsWith("| `")).slice(0, 5).join(" ; "));
  });
};
