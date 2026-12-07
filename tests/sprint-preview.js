// Sprint page preview: makes a sprint in three states (working normally, stopped with a question, finished) and takes pictures at the laptop and phone sizes, at normal and larger text.
// Needs a dev server (scripts/dev-server.sh). Usage: E2E_PORT=3150 E2E_SHOTS=<dir> node tests/sprint-preview.js
const { chromium } = require("playwright");
const H = require("./e2e/helpers");
const F = require("./e2e/jobs-fixture")(H);
const out = process.env.E2E_SHOTS || ".";

(async () => {
  const goal = "Run a one-day coaching workshop in March for 20 people: venue, sign-up page, newsletter and three promo posts.";
  // 1. Working normally.
  const w = await F.newProject("Workshop launch", { budgetUsd: 8 });
  await H.api("PATCH", `/api/rooms/${w.id}`, { goal });
  await F.asBot(w.anchor, w.name, `piece add ${F.q("Find a venue")} --owner Do-it-all`, `piece add ${F.q("Write the newsletter")} --owner Do-it-all`, `piece add ${F.q("Build the sign-up page")} --owner Anchor`, `piece add ${F.q("Budget sheet")} --owner Anchor`);
  await F.asBot(w.doit, w.name, "piece set 1 --state working");
  await F.asBot(w.anchor, w.name, "piece set 4 --state done");
  const told = await H.api("POST", `/api/rooms/${w.id}/tell`, { text: "How is the venue search going?" });
  await H.sleep(1500);
  await F.asBot(w.anchor, w.name, `note --to owner --type answer --re ${told.body.id ?? told.body.noteId} --text ${F.q("Do-it-all is comparing three venues now. I will bring you the shortlist this afternoon.")}`);
  // 2. Stopped at its budget with a question open.
  const s = await F.newProject("Venue and budget", { budgetUsd: 3 });
  await H.api("PATCH", `/api/rooms/${s.id}`, { goal });
  await F.asBot(s.anchor, s.name, `piece add ${F.q("Find a venue")} --owner Do-it-all`, `piece add ${F.q("Write the newsletter")} --owner Do-it-all`);
  await F.asBot(s.doit, s.name, "piece set 1 --state working", `note --type needs-you --piece 1 --text ${F.q("Choose the venue for the workshop")} --options ${F.q("Casa Roma|Hotel Centro|Wait")}`);
  // 3. Finished.
  const d = await F.newProject("Newsletter sprint", { budgetUsd: 3 });
  await H.api("PATCH", `/api/rooms/${d.id}`, { goal: "Write and send the March newsletter." });
  await F.asBot(d.anchor, d.name, `piece add ${F.q("Write the newsletter")} --owner Do-it-all`);
  await F.asBot(d.doit, d.name, "piece set 1 --state done");
  await H.api("PATCH", `/api/rooms/${d.id}`, { status: "done" });
  const browser = await chromium.launch();
  for (const [label, id] of [["working", w.id], ["stopped", s.id], ["done", d.id]]) {
    for (const [size, vp, scale] of [["laptop", { width: 1280, height: 900 }, 1.5], ["phone", { width: 390, height: 1100 }, 2]]) {
      for (const text of ["normal", "larger"]) {
        const ctx = await browser.newContext({ viewport: vp, deviceScaleFactor: scale, extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
        await ctx.addInitScript((t) => { try { localStorage.setItem("mb.lastSeen", String(Date.now())); if (t === "larger") { localStorage.setItem("mb-text-size", "larger"); } } catch {} }, text);
        const page = await ctx.newPage();
        await H.openApp(page);
        if (text === "larger") await page.evaluate(() => { try { MB.setTextSize?.("larger"); } catch {} });
        await page.evaluate((i) => MB.rooms.open(i), id);
        await page.waitForSelector(".rm-home", { timeout: 15000 });
        await H.sleep(900);
        await page.screenshot({ path: `${out}/sprint-${label}-${size}-${text}.png` });
        await ctx.close();
      }
    }
  }
  await browser.close();
  console.log("ok", w.id, s.id, d.id);
})().catch((e) => { console.error(e); process.exit(1); });
