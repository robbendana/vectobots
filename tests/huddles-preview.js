// Huddles preview: serves the Huddle screens against FAKE /api/huddles answers (the Rust server for Huddles is built in parallel), and takes
// pictures of each state at the laptop (1280 x 633, scale 1.5) and phone (390 x 844, scale 2) sizes.
// Needs a dev server (PORT=3141 scripts/dev-server.sh) for everything else (Bots, speech, the page itself).
// Usage: E2E_PORT=3141 E2E_SHOTS=<dir> node tests/huddles-preview.js
const { chromium } = require("playwright");

const PORT = process.env.E2E_PORT || "3141";
const BASE = `http://127.0.0.1:${PORT}`;
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const OUT = process.env.E2E_SHOTS || ".";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const api = async (method, p, body) => {
  const res = await fetch(BASE + p, { method, headers: { Authorization: AUTH, "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined });
  return { ok: res.ok, status: res.status, body: await res.json().catch(() => null) };
};

(async () => {
  // The three Bots of the picture: Anchor (lead), Scout, Do-it-all.
  let bots = (await api("GET", "/api/bots")).body;
  if (!bots.find((b) => b.name === "Scout")) {
    const r = await api("POST", "/api/bots", { name: "Scout", color: "#b9772f", shape: "bars" });
    if (!r.ok) await api("POST", "/api/bots", { name: "Scout" });
    bots = (await api("GET", "/api/bots")).body;
  }
  const by = (n) => bots.find((b) => b.name === n);
  const anchor = by("Anchor"), scout = by("Scout"), doit = by("Do-it-all");
  const now = Date.now();
  const members = [anchor.id, scout.id, doit.id];

  const ask = (o) => ({ id: 7, text: "Should I raise my rate to $180 in January?", state: "ready", round: 0, askedIds: [scout.id, doit.id], answers: [], leadAnswer: "", costUsd: 0.06, startedAt: now - 52000, readyAt: now - 12000, canSettle: true, decisionId: null, sprintId: null, ...o });
  const A = [
    { botId: scout.id, name: "Scout", position: "agrees", line: "4 of 6 coaches near you charge more", round: 0 },
    { botId: doit.id, name: "Do-it-all", position: "disagrees", line: "2 clients renew in January", round: 0 },
  ];
  const ANSWER = "Yes, for new clients from January. Keep current clients at $150 until March.";
  const older = [
    ask({ id: 5, text: "Which day should the newsletter go out?", state: "decided", leadAnswer: "Thursdays, at 9 in the morning.", answers: A, canSettle: false, decisionId: 1, startedAt: now - 9e7, readyAt: now - 9e7 + 30000 }),
    ask({ id: 6, text: "Do I need a second landing page for the workshop?", state: "decided", leadAnswer: "No. One page with two buttons is enough.", answers: A, canSettle: false, decisionId: 2, startedAt: now - 5e7, readyAt: now - 5e7 + 30000 }),
  ];
  const scenes = {
    empty: { asks: [] },
    picking: { asks: [ask({ state: "picking", askedIds: [], readyAt: null })] },
    answering: { asks: [ask({ state: "answering", answers: [A[0]], readyAt: null })] },
    concluding: { asks: [ask({ state: "concluding", answers: A, readyAt: null })] },
    ready: { asks: [...older, ask({ answers: A, leadAnswer: ANSWER })] },
    settled: { asks: [ask({ round: 1, canSettle: false, answers: [A[0], { ...A[1], position: "agrees_if", line: "Fine if current clients keep $150 until March", round: 1 }], leadAnswer: ANSWER })] },
    decided: { asks: [...older, ask({ state: "decided", answers: A, leadAnswer: ANSWER, decisionId: 3, canSettle: false })] },
    sprint: { asks: [...older, ask({ state: "sprint", answers: A, leadAnswer: ANSWER, sprintId: "sprint-1", canSettle: false })] },
  };
  const decisions = [
    { id: 3, text: "Newsletter goes out on Thursdays", askId: 5, at: now - 2 * 864e5 },
    { id: 2, text: "One landing page with two buttons", askId: 6, at: now - 3 * 864e5 },
    { id: 1, text: "Keep my coaching rate until March", askId: 4, at: now - 6 * 864e5 },
  ];
  let scene = "ready";
  const summary = () => ({ id: "h1", name: "Coaching business", leadId: anchor.id, leadName: "Anchor", members, status: "active", decisions: decisions.length, open: scene === "ready" || scene === "settled" ? 1 : 0, working: ["picking", "answering", "concluding"].includes(scene), updatedAt: now });
  const detail = () => ({ ...summary(), decisions: scene === "empty" ? [] : decisions, asks: scenes[scene].asks });
  const calls = [];

  const browser = await chromium.launch();
  for (const [size, vp, scale] of [["laptop", { width: 1280, height: 633 }, 1.5], ["phone", { width: 390, height: 844 }, 2]]) {
    const ctx = await browser.newContext({ viewport: vp, deviceScaleFactor: scale, extraHTTPHeaders: { Authorization: AUTH }, hasTouch: size === "phone", isMobile: size === "phone" });
    const own = new URL(BASE).origin;
    await ctx.route((u) => /^https?:$/.test(u.protocol) && u.origin !== own, (route) => { const h = { ...route.request().headers() }; delete h.authorization; route.continue({ headers: h }).catch(() => {}); });
    const page = await ctx.newPage();
    const errs = [];
    page.on("pageerror", (e) => errs.push(String(e)));
    page.on("console", (m) => { if (m.type() === "error" && !/favicon|Failed to load resource/.test(m.text())) errs.push(m.text()); });
    await page.route("**/api/huddles**", async (route) => {
      const req = route.request(), u = new URL(req.url()), path = u.pathname.replace(/^\/api\/huddles\/?/, ""), m = req.method();
      const json = (b, s = 200) => route.fulfill({ status: s, contentType: "application/json", body: JSON.stringify(b) });
      if (m !== "GET") calls.push(`${m} ${u.pathname} ${req.postData() || ""}`);
      if (m === "GET" && !path) return json(scene === "none" ? [] : [summary()]);
      if (m === "GET") return json(detail());
      if (m === "POST" && !path) return json({ ...summary(), name: JSON.parse(req.postData()).name }, 201);
      if (/\/ask$/.test(path)) { scene = "picking"; return json({ askId: 8 }); }
      if (/\/go$/.test(path)) { scene = "decided"; return json({ decisionId: 3 }); }
      if (/\/settle$/.test(path)) { scene = "settled"; return json({}); }
      if (/\/sprint$/.test(path)) { scene = "sprint"; return json({ sprintId: "sprint-1" }); }
      return json({});
    });
    await page.goto(BASE + "/", { waitUntil: "load" });
    await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0 && MB.huddles, null, { timeout: 15000 });
    await sleep(900);
    if (await page.locator(".fr-skip").count()) { await page.click(".fr-skip"); await sleep(500); }
    const shot = async (name) => { await sleep(500); await page.screenshot({ path: `${OUT}/${size}-${name}.png` }); };
    const openScene = async (name, hash) => {
      scene = name;
      await page.evaluate(() => { location.hash = ""; });
      await sleep(150);
      await page.evaluate(() => MB.huddles.open("h1"));
      await page.waitForSelector(".hd-head", { timeout: 8000 });
      await sleep(400);
    };

    // The list under the Sprints (laptop: the left column; phone: the Bots screen) and the New Huddle door.
    scene = "ready";
    if (size === "phone") { await page.click('#tabbar [data-tab="bots"]'); await sleep(400); }
    await page.evaluate(() => MB._emit({ type: "huddle", huddleId: "h1" }));
    await page.waitForSelector(".hd-row", { timeout: 8000 });
    await page.evaluate(() => { document.getElementById("hd-side").scrollIntoView({ block: "center" }); });
    await shot("list");
    await page.click(".hd-door");
    await page.waitForSelector(".hd-modal");
    await page.fill("#hd-name", "Coaching business");
    await page.click(`.hd-tile >> nth=1`);
    await shot("new-huddle");
    await page.keyboard.press("Escape");

    for (const name of ["empty", "picking", "answering", "concluding", "ready", "settled", "decided", "sprint"]) {
      await openScene(name);
      await shot(name);
    }
    // The decisions list, the "ask only these" chooser, the older ask opened.
    await openScene("ready");
    await page.click('[data-hd="decisions"]');
    await shot("decisions");
    await page.click('[data-hd="decisions"]');
    await page.click('[data-hd="old"] >> nth=0');
    await page.evaluate(() => { document.getElementById("hd-scroll").scrollTop = 0; });
    await shot("older-ask");
    await page.click(".hd-pk >> nth=1");
    await shot("pick-faces");

    // Checks on the card state: nothing overflows sideways, tap targets are 44 px, text is 14 px or more, and at most 3 loops run.
    await openScene("ready");
    const audit = await page.evaluate(() => {
      const out = { small: [], tiny: [], loops: 0, overflow: [] };
      const page = document.getElementById("hd-page");
      page.querySelectorAll("button, textarea, a").forEach((b) => { const r = b.getBoundingClientRect(); if (r.width && r.height && (r.height < 43.5 || r.width < 43.5) && getComputedStyle(b).display !== "none" && !b.closest(".hd-back:not(:visible)")) out.small.push(`${b.className || b.tagName} ${Math.round(r.width)}x${Math.round(r.height)}`); });
      const w = document.createTreeWalker(page, NodeFilter.SHOW_TEXT);
      while (w.nextNode()) { const n = w.currentNode; if (!n.nodeValue.trim() || !n.parentElement.offsetParent) continue; const f = parseFloat(getComputedStyle(n.parentElement).fontSize); if (f < 14) out.tiny.push(`${n.nodeValue.trim().slice(0, 30)} ${f}`); }
      out.loops = document.getAnimations().filter((a) => a.effect && a.effect.target && page.contains(a.effect.target) && a.effect.getComputedTiming().iterations === Infinity && a.playState === "running").length;
      document.querySelectorAll(".hd-page *").forEach((e) => { const r = e.getBoundingClientRect(); if (r.right > innerWidth + 1 || r.left < -1) out.overflow.push(e.className || e.tagName); });
      if (page.scrollWidth > page.clientWidth + 1) out.overflow.push("page " + page.scrollWidth);
      return out;
    });
    console.log(size, "audit", JSON.stringify(audit));
    // The buttons call the server, the page follows its answer, and a live event refreshes it.
    await openScene("ready");
    await page.click('[data-hd="go"]');
    await page.waitForSelector(".hd-decided");
    await openScene("ready");
    await page.click('[data-hd="settle"]');
    await page.waitForSelector(".hd-card", { timeout: 5000 }).catch(() => {});
    await openScene("ready");
    await page.click('[data-hd="sprint"]');
    await page.waitForSelector(".hd-decided.sprint");
    scene = "decided";
    await page.evaluate(() => MB._emit({ type: "huddle", huddleId: "h1" }));
    await sleep(500);
    await openScene("decided");
    await page.fill("#hd-text", "What should the next question be?");
    await page.click(".hd-pk >> nth=1");
    await page.click("#hd-form .send");
    await page.waitForSelector(".hd-work");
    if (errs.length) console.log(size, "console errors:", errs.slice(0, 5));
    await ctx.close();
    console.log(size, "ok");
  }
  console.log(calls.join("\n"));
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
