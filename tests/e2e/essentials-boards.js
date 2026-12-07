// The A3 Boards row of the essentials check (docs/ui-redesign-spec.md 0.23). essentials.js requires this file for that row; the function opens
// the row by clicks, the way a person would, at whatever size the page has (the check runs it at both sizes). The full Boards tests are in boards.js.
// Boards are made by a Bot through botctl (as boards.js does); everything after that is clicks: the menu or tab, New board, the board's tile,
// the top bar (Approve, Comments, the ⋯ menu), a pin and the Bot's answer, Undo, Reject from the menu, the Rejected filter, Restore.
const path = require("path");

module.exports = (H) => {
  const EX = path.join(H.ROOT, "docs", "examples", "artifacts");
  const art = async (id) => (await H.api("GET", `/api/artifacts/${id}`)).body;
  const comments = async (id) => (await H.api("GET", `/api/artifacts/${id}/comments`)).body || [];
  const idle = (bot) => H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });

  async function publish(bot, file, title, type, extra = "") {
    const local = `ess-board-${Date.now()}-${Math.round(Math.random() * 1e6)}.html`;
    await H.sendViaApi(bot.id, `!sh cp "${path.join(EX, file)}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type ${type} --note "For the essentials check"${extra}`);
    return H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title), { timeout: 30000, what: `the board ${title}` });
  }

  async function boards(r) {
    const { page } = r;
    const bot = r.shared.doit;
    const stamp = `${Date.now() % 1000000}-${r.size}`;
    const design = `Ess design ${stamp}`, dash = `Ess dashboard ${stamp}`;
    const made = [];
    try {
      await idle(bot);
      const a = await publish(bot, "landing-coaching.html", design, "landing-page", " --height 2400 --phone-height 4200");
      made.push(a);
      const d = await publish(bot, "live-dashboard.html", dash, "dashboard");
      made.push(d);
      await idle(bot);
      const push = (data) => { const x = H.botctl(bot.id, "artifact", "data", String(d.id), "--json", JSON.stringify(data)); if (x.code !== 0) throw new Error(`data push failed: ${x.out}`); };
      push({ headline: { value: "13", label: "jobs found" }, trend: [3, 5, 8, 13], found: 13, strong: 5, applied: 1, interviews: 0, posts: [] });

      // Boards in the menu (phone: the Boards tab), then New board: Design, then Dashboard; the sheet opens and closes (nothing is sent).
      const toBoards = async () => { await r.toTab("make", "make"); await page.locator(".mk-top").waitFor({ state: "visible", timeout: 15000 }); };
      if (r.phone) await r.toBots(); // the bottom bar shows on the tab pages
      if (r.phone) await r.need("the Boards tab", page.locator('#tabbar [data-tab="make"]'));
      else await r.need("Boards in the menu", page.locator('.mb-nav-item[data-view="make"]'));
      await toBoards();
      const kinds = (await page.locator(".mk-tile b").allInnerTexts()).map((x) => x.trim());
      if (kinds[0] !== "Design board" || kinds[1] !== "Dashboard") throw new Error(`New board should offer Design board, then Dashboard; it offers: ${kinds.join(", ") || "nothing"}`);
      await r.need("New board: Design", page.locator('[data-mk-new="design"]'));
      await (await r.need("New board: Dashboard", page.locator('[data-mk-new="data"]'))).click();
      await r.need("the New dashboard box", page.locator("#mk-what"));
      await r.need("Ask the Bot", page.locator("[data-mk-make]"));
      await (await r.need("Close the New board sheet", page.locator('button[data-mk-close]'))).click();
      await page.locator("#mk-sheet .mk-win").waitFor({ state: "detached", timeout: 8000 });

      // The live dashboard: open it from Your boards; new data reaches the open page in place. Then Approve it.
      await (await r.need(`${dash} in Your boards`, page.locator(".mk-item", { hasText: dash }), { timeout: 20000 })).click();
      await page.waitForSelector("#rv-iframe", { timeout: 15000 });
      const frameOf = () => page.frames().find((f) => f.url().includes(`/api/artifacts/${d.id}/v/`));
      const frame = await H.waitFor(frameOf, { what: "the dashboard frame" });
      await frame.waitForFunction(() => document.getElementById("found")?.textContent === "13", null, { timeout: 15000 }).catch(() => { throw new Error("the first live data never reached the open dashboard"); });
      await frame.evaluate(() => { window.__same = 1; });
      push({ found: 21, strong: 6, applied: 2, interviews: 1, trend: [3, 5, 8, 13, 21], posts: [] });
      await frame.waitForFunction(() => document.getElementById("found")?.textContent === "21" && window.__same === 1, null, { timeout: 15000 }).catch(() => { throw new Error("new data did not refresh the open dashboard in place"); });
      await (await r.need("Approve (dashboard)", page.locator('.bv-decide [data-act="approve"]'))).click();
      await H.waitFor(async () => (await art(d.id)).status === "approved", { what: "the dashboard to be approved" });

      // The design board: Approve, Comments and the ⋯ menu on top, the pin button and the composer below.
      await toBoards();
      await (await r.need(`${design} in Your boards`, page.locator(".mk-item", { hasText: design }))).click();
      await page.waitForSelector("#rv-iframe", { timeout: 15000 });
      await r.need("Approve", page.locator('.bv-decide [data-act="approve"]'));
      await r.need("Comments", page.locator(".bv-cbtn"));
      await r.need("the ⋯ menu", page.locator("[data-rb-menu]"));
      await r.need("Pin a comment", page.locator(".bv-crow [data-cmt]"));
      await r.need("the message box", page.locator("#bv-text"));

      // A pin on the board is sent as one note; the Bot's answer shows under it.
      const pin = async (fx, fy, text) => {
        await (await r.need("Pin a comment", page.locator(".bv-crow [data-cmt]"))).click();
        const box = await page.locator("#rv-pins").boundingBox();
        await page.locator("#rv-pins").click({ position: { x: box.width * fx, y: Math.min(box.height * fy, 300) } });
        await page.fill("#rv-pintext", text);
        await page.click("[data-pok]");
      };
      await pin(0.3, 0.1, "Make the headline warmer");
      await (await r.need("Send 1", page.locator(".bv-crow [data-bvsend]", { hasText: "Ask for changes" }))).click();
      await H.waitFor(async () => (await art(a.id)).status === "changes", { what: "Send to ask for changes" });
      const [c1] = await H.waitFor(async () => { const c = await comments(a.id); return c.length ? c : null; }, { what: "the pin to be saved" });
      await idle(bot);
      const said = H.botctl(bot.id, "artifact", "reply", String(c1.id), "Done. Warmer words in v2.");
      if (said.code !== 0) throw new Error(`the Bot's answer failed: ${said.out}`);
      // The comments panel (closed on a phone): the answer shows under its comment, and a tap on the pin selects that row.
      await page.locator(".bv-cbtn").waitFor({ state: "visible", timeout: 10000 });
      if ((await page.locator(".bv-cbtn").getAttribute("aria-expanded")) !== "true") await page.locator(".bv-cbtn").click();
      await H.waitFor(async () => /Warmer words in v2/.test(await page.locator("#rv-comments").innerText()), { what: "the Bot's answer in the comments" });
      if (r.phone) await page.locator(".bv-cbtn").click(); // the sheet covers the lower board on a phone
      await page.locator(`.rv-pin[data-pin="c${c1.id}"]`).click();
      await r.need("the Bot's answer on the chosen comment", page.locator(".bv-c.sel", { hasText: "Warmer words" }));
      if (r.phone) await page.locator(".bv-cbtn").click();
      // The Bot publishes v2, so the board is ready to review again.
      await idle(bot);
      const v2 = `ess-board-v2-${Date.now()}.html`;
      await H.sendViaApi(bot.id, `!sh cp "${path.join(EX, "landing-coaching.html")}" ./${v2} && botctl artifact publish --file ./${v2} --title "${design}" --type landing-page --note "Warmer" --id ${a.id}`);
      await H.waitFor(async () => (await art(a.id)).currentVersion === 2, { timeout: 30000, what: "v2" });
      await (await r.need("Approve on v2", page.locator('.bv-decide [data-act="approve"]'), { timeout: 15000 }));
      await idle(bot);

      // Undo on a verdict: Send with a new pin asks for changes, then Undo on the toast; the board is ready to review again.
      await pin(0.5, 0.1, "Undo me");
      await (await r.need("Send 1 (v2)", page.locator(".bv-crow [data-bvsend]", { hasText: "Ask for changes" }))).click();
      await H.waitFor(async () => (await art(a.id)).status === "changes", { what: "the board to ask for changes" });
      await (await r.need("Undo", page.locator("#toast [data-undo]"))).click();
      await H.waitFor(async () => (await art(a.id)).status === "pending", { what: "Undo to put the board back to review" });
      await H.waitFor(async () => (await comments(a.id)).length === 1, { what: "Undo to take back the pin sent with the verdict" });
      await page.locator("#toast").waitFor({ state: "hidden", timeout: 20000 }).catch(() => {});

      // Reject from the ⋯ menu with a note, then find it under Rejected and Restore it.
      await (await r.need("the ⋯ menu", page.locator("[data-rb-menu]"))).click();
      await (await r.need("Reject this version", page.locator(".k-pop .k-mi", { hasText: "Reject this version" }))).click();
      await (await r.need("the note box", page.locator("#bv-why"))).fill("Not the direction I want.");
      await (await r.need("Reject (send)", page.locator(".k-dialog [data-a]", { hasText: "Reject" }))).click();
      await H.waitFor(async () => (await art(a.id)).status === "rejected", { what: "the board to be rejected" });
      // The toast with Undo sits over the filter tabs for a few seconds: let it go, as a person would.
      await page.locator("#toast").waitFor({ state: "hidden", timeout: 20000 }).catch(() => {});
      // Back goes to Boards, where a rejected board no longer shows; the Rejected filter of the reviews list still has it.
      await (await r.need("Back to Boards", page.locator("[data-back]", { hasText: "Boards" }).first())).click();
      await page.locator(".mk-top").waitFor({ state: "visible", timeout: 15000 });
      await page.evaluate(() => { location.hash = "#view=review"; });
      await (await r.need("the Rejected filter", page.locator("[data-filter='rejected']"))).click();
      await (await r.need(`${design} under Rejected`, page.locator(".rv-item", { hasText: design }))).click();
      await page.waitForSelector("#rv-iframe", { timeout: 15000 });
      await (await r.need("the ⋯ menu (rejected)", page.locator("[data-rb-menu]"))).click();
      await (await r.need("Restore", page.locator(".k-pop .k-mi", { hasText: "Restore" }))).click();
      await H.waitFor(async () => (await art(a.id)).status === "pending", { what: "Restore to make the board ready to review" });
      await H.waitFor(() => page.locator('.bv-decide [data-act="approve"]').isEnabled(), { what: "Approve to work after Restore" });
    } finally {
      // The boards were made for this check: take them away, so none is left waiting for a verdict.
      for (const x of made) await H.api("DELETE", `/api/artifacts/${x.id}`).catch(() => {});
    }
  }

  return { boards };
};
