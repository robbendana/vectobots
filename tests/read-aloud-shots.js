// Read aloud in group chats, Huddles and Sprints: makes one of each on a dev server, then takes a picture of each at the laptop (1280 x 633)
// and phone (412 x 915) sizes, light and dark, at all three text sizes, and one with the speaker playing.
// Needs a dev server (PORT=3160 scripts/dev-server.sh). Usage: E2E_PORT=3160 E2E_SHOTS=<dir> node tests/read-aloud-shots.js
const fs = require("fs");
const os = require("os");
const path = require("path");
const { chromium } = require("playwright");
const H = require("./e2e/helpers");
const F = require("./e2e/jobs-fixture")(H);
const out = process.env.E2E_SHOTS || ".";
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const SCRIPT = path.join(os.tmpdir(), `fake-claude-group-${H.PORT}.json`);

(async () => {
  // The Bots: Anchor (lead), Scout, Muse.
  for (const [name, look] of [["Scout", { color: "#b9772f", shape: "bars" }], ["Muse", { color: "#7a5bd6", shape: "dots" }]]) {
    if (!(await H.botByName(name))) { const r = await H.api("POST", "/api/bots", { name, ...look }); if (!r.ok) await H.api("POST", "/api/bots", { name }); }
  }
  const [anchor, scout, muse] = await Promise.all(["Anchor", "Scout", "Muse"].map((n) => H.botByName(n)));

  // 1. A group chat: each Bot answers once; one long answer is cut with "Read more".
  const long = Array.from({ length: 12 }, (_, i) => `This is sentence number ${i + 1} of the plan we talked about.`).join(" ");
  for (const f of fs.readdirSync(os.tmpdir())) if (f.startsWith(path.basename(SCRIPT))) try { fs.unlinkSync(path.join(os.tmpdir(), f)); } catch {}
  fs.writeFileSync(SCRIPT, JSON.stringify({ says: {
    [anchor.id]: ["Short answer: yes, raise the rate for new clients from January."],
    [scout.id]: ["Four of six coaches near you already charge more."],
    [muse.id]: [long],
  } }));
  const g = await H.api("POST", "/api/groups", { name: "Coaching business", lead: anchor.id, members: [anchor.id, scout.id, muse.id] });
  if (!g.ok) throw new Error("group: " + JSON.stringify(g.body));
  await H.api("POST", `/api/groups/${g.body.id}/messages`, { text: "@all Should I raise my rate to $180 in January?" });
  await H.waitFor(async () => { const d = (await H.api("GET", `/api/groups/${g.body.id}`)).body; return d.messages.filter((m) => m.authorId).length >= 3; }, { timeout: 60000, what: "three Bot lines" });

  // 2. A Sprint with the lead answering the owner.
  const w = await F.newProject("Workshop launch", { budgetUsd: 8 });
  await H.api("PATCH", `/api/rooms/${w.id}`, { goal: "Run a one-day coaching workshop in March for 20 people." });
  await F.asBot(w.anchor, w.name, `piece add ${F.q("Find a venue")} --owner Do-it-all`);
  const told = await H.api("POST", `/api/rooms/${w.id}/tell`, { text: "How is the venue search going?" });
  await H.sleep(1500);
  await F.asBot(w.anchor, w.name, `note --to owner --type answer --re ${told.body.id ?? told.body.noteId} --text ${F.q("Do-it-all is comparing three venues now. I will bring you the shortlist this afternoon.")}`);

  // 3. A Huddle, answered by pretend server replies (the Rust side of Huddles is not on the dev server).
  const now = Date.now();
  const ask = (o) => ({ id: 7, text: "Should I raise my rate to $180 in January?", state: "ready", round: 0, askedIds: [scout.id, muse.id], answers: [], leadAnswer: "", costUsd: 0.06, startedAt: now - 52000, readyAt: now - 12000, canSettle: true, decisionId: null, sprintId: null, ...o });
  const A = [
    { botId: scout.id, name: "Scout", position: "agrees", line: "4 of 6 coaches near you charge more", round: 0 },
    { botId: muse.id, name: "Muse", position: "disagrees", line: "2 clients renew in January", round: 0 },
  ];
  const ANSWER = "Yes, for new clients from January. Keep current clients at $150 until March.";
  let scene = "ready";
  const members = [anchor.id, scout.id, muse.id];
  const summary = () => ({ id: "h1", name: "Coaching business", leadId: anchor.id, leadName: "Anchor", members, status: "active", decisions: 0, open: scene === "ready" ? 1 : 0, working: false, updatedAt: now });
  const detail = () => ({ ...summary(), decisions: [], asks: [scene === "ready" ? ask({ answers: A, leadAnswer: ANSWER }) : ask({ state: "decided", answers: A, leadAnswer: ANSWER, decisionId: 3, canSettle: false })] });

  const SIZES = [["laptop", { width: 1280, height: 633 }, 1.5], ["phone", { width: 412, height: 915 }, 2]];
  const browser = await chromium.launch();
  const failures = [];
  for (const [size, vp, scale] of SIZES) for (const theme of ["light", "dark"]) for (const text of ["mockup", "large", "larger"]) {
    const ctx = await browser.newContext({ viewport: vp, deviceScaleFactor: scale, extraHTTPHeaders: { Authorization: AUTH }, hasTouch: size === "phone", isMobile: size === "phone" });
    await ctx.addInitScript(([t, x]) => { try { localStorage.setItem("mb.lastSeen", String(Date.now())); localStorage.setItem("mb-theme", t); localStorage.setItem("mb-text-size", x); } catch {} }, [theme, text]);
    const page = await ctx.newPage();
    const errs = [];
    page.on("pageerror", (e) => errs.push(String(e)));
    await page.route("**/api/huddles**", async (route) => {
      const req = route.request(), u = new URL(req.url()), p = u.pathname.replace(/^\/api\/huddles\/?/, "");
      const json = (b) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(b) });
      if (req.method() === "GET" && !p) return json([summary()]);
      if (req.method() === "GET") return json(detail());
      return json({});
    });
    await H.openApp(page);
    if (await page.locator(".fr-skip").count()) { await page.click(".fr-skip"); await H.sleep(400); }
    await page.waitForFunction(() => document.body.classList.contains("mb-speech"), null, { timeout: 8000 }).catch(() => failures.push(`${size} ${theme} ${text}: the voice is not on (body.mb-speech)`));
    const shot = async (name, playing) => {
      await H.sleep(700);
      await page.screenshot({ path: `${out}/${name}-${size}-${theme}-${text}${playing ? "-playing" : ""}.png` });
    };
    const speaker = (sel) => page.locator(sel).first();
    const playCheck = async (name, sel) => {
      if (text !== "mockup" || theme !== "light") return;
      const b = speaker(sel);
      await b.scrollIntoViewIfNeeded();
      await b.click();
      const ok = await page.waitForFunction((s) => { const e = document.querySelector(s); return e && (e.classList.contains("playing") || e.classList.contains("loading")); }, sel, { timeout: 8000 }).then(() => true, () => false);
      if (!ok) failures.push(`${name} ${size}: the speaker did not turn into a stop button`);
      await shot(name, true);
      await b.click();
      const stopped = await page.waitForFunction((s) => { const e = document.querySelector(s); return e && !e.classList.contains("playing") && !e.classList.contains("loading"); }, sel, { timeout: 8000 }).then(() => true, () => false);
      if (!stopped) failures.push(`${name} ${size}: a second tap did not stop it`);
    };

    // Group chat
    await page.evaluate((id) => MB.groups.open(id), g.body.id);
    await page.waitForSelector("#gc-thread .gc-msg.bot", { timeout: 15000 });
    await H.sleep(300);
    const gsel = '#gc-thread .gc-msg.bot [data-act="speak"]';
    const n = await page.locator(gsel).count();
    if (n < 3) failures.push(`group ${size}: expected 3 speakers, found ${n}`);
    await shot("group");
    await playCheck("group", gsel);

    // Huddle
    for (const sc of ["ready", "decided"]) {
      scene = sc;
      await page.evaluate(() => { location.hash = ""; });
      await H.sleep(150);
      await page.evaluate(() => MB.huddles.open("h1"));
      await page.waitForSelector(".hd-head", { timeout: 8000 });
      await H.sleep(300);
      if (sc === "ready") { await page.evaluate(() => document.querySelectorAll(".hd-said").forEach((d) => (d.open = true))); await shot("huddle"); await playCheck("huddle", ".hd-say"); }
      else await shot("huddle-decided");
    }
    scene = "ready";

    // Sprint
    await page.evaluate((id) => MB.rooms.open(id), w.id);
    await H.projectPart(page, "chat");
    await page.waitForSelector(".rm-crow.lead", { timeout: 15000 });
    await H.sleep(300);
    await shot("sprint");
    await playCheck("sprint", '.rm-crow.lead [data-act="speak"]');
    if (errs.length) failures.push(`${size} ${theme} ${text}: page errors: ${errs.slice(0, 2).join(" | ")}`);
    await ctx.close();
  }
  await browser.close();
  console.log(failures.length ? "FAILURES:\n" + failures.join("\n") : "ok: every screen, size, theme and text size");
  process.exit(failures.length ? 1 : 0);
})().catch((e) => { console.error(e); process.exit(1); });
