// Huddle pictures of the REAL app (real server, fake Claude following a script), at laptop (1280x633 @1.5) and phone (390x844 @2),
// plus two measurements on every state: text smaller than 14px, tap targets smaller than 44px.
// Needs a dev server: PORT=3160 scripts/dev-server.sh     Usage: E2E_PORT=3160 E2E_SHOTS=<dir> node tests/huddles-qa.js
const { chromium } = require("playwright");
const fs = require("fs");
const os = require("os");
const path = require("path");

const PORT = process.env.E2E_PORT || "3160";
const BASE = `http://127.0.0.1:${PORT}`;
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const OUT = process.env.E2E_SHOTS || ".";
fs.mkdirSync(OUT, { recursive: true });
const SCRIPT = path.join(os.tmpdir(), `fake-claude-huddle-${PORT}.json`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const api = async (method, p, body) => {
  const res = await fetch(BASE + p, { method, headers: { Authorization: AUTH, "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined });
  return { ok: res.ok, status: res.status, body: await res.json().catch(() => null) };
};
const waitFor = async (fn, what, timeout = 40000) => { const end = Date.now() + timeout; while (Date.now() < end) { const v = await fn(); if (v) return v; await sleep(200); } throw new Error("Timed out: " + what); };
const wipe = () => { for (const f of fs.readdirSync(os.tmpdir()).filter((x) => x.startsWith(path.basename(SCRIPT) + "."))) try { fs.unlinkSync(path.join(os.tmpdir(), f)); } catch {} };
const script = (o) => { wipe(); fs.writeFileSync(SCRIPT, JSON.stringify(o)); };

const problems = [];
// Text under 14px and tap targets under 44px, among what is visible in the Huddle page, the New Huddle window and the Huddle list.
async function measure(page, label) {
  const r = await page.evaluate(() => {
    const roots = [...document.querySelectorAll("#hd-page, .hd-modal, #hd-side")];
    const vis = (e) => { const r = e.getBoundingClientRect(); const cs = getComputedStyle(e); return r.width > 0 && r.height > 0 && cs.visibility !== "hidden" && cs.display !== "none" && cs.opacity !== "0"; };
    const small = [], tiny = [];
    const desc = (e) => `${e.tagName.toLowerCase()}${e.className && typeof e.className === "string" ? "." + e.className.trim().split(/\s+/).join(".") : ""} "${(e.textContent || e.getAttribute("aria-label") || "").trim().slice(0, 30)}"`;
    for (const root of roots) {
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      const seen = new Set();
      for (let n = walker.nextNode(); n; n = walker.nextNode()) {
        if (!n.textContent.trim()) continue;
        const e = n.parentElement;
        if (!e || seen.has(e) || !vis(e) || e.closest("svg")) continue;
        seen.add(e);
        const fs = parseFloat(getComputedStyle(e).fontSize);
        if (fs < 14) small.push(`${fs}px ${desc(e)}`);
      }
      for (const e of root.querySelectorAll("button, a[href], input, textarea, select, [role=button]")) {
        if (!vis(e)) continue;
        const r = e.getBoundingClientRect();
        // A click lands on the element or its padded label: use the element's own box.
        if (Math.min(r.width, r.height) < 43.5) tiny.push(`${Math.round(r.width)}x${Math.round(r.height)} ${desc(e)}`);
      }
    }
    return { small, tiny };
  });
  for (const s of r.small) problems.push(`[${label}] text ${s}`);
  for (const s of r.tiny) problems.push(`[${label}] target ${s}`);
}

(async () => {
  const bots = (await api("GET", "/api/bots")).body;
  const by = (n) => bots.find((b) => b.name === n);
  if (!by("Scout")) { const r = await api("POST", "/api/bots", { name: "Scout", color: "#b9772f", shape: "bars" }); if (!r.ok) await api("POST", "/api/bots", { name: "Scout" }); }
  const all = (await api("GET", "/api/bots")).body;
  const anchor = all.find((b) => b.name === "Anchor"), scout = all.find((b) => b.name === "Scout"), doit = all.find((b) => b.name === "Do-it-all");
  await api("PUT", "/api/settings", { first_run_done: "1" });
  for (const h of (await api("GET", "/api/huddles")).body || []) await api("PATCH", `/api/huddles/${h.id}`, { status: "archived" }); // start clean
  const browser = await chromium.launch();

  for (const [size, vp, scale, mobile] of [["laptop", { width: 1280, height: 633 }, 1.5, false], ["phone", { width: 390, height: 844 }, 2, true]]) {
    const ctx = await browser.newContext({ viewport: vp, deviceScaleFactor: scale, hasTouch: mobile, isMobile: mobile, extraHTTPHeaders: { Authorization: AUTH } });
    await ctx.addInitScript(() => { try { localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} });
    const page = await ctx.newPage();
    const errors = [];
    page.on("console", (m) => { if (m.type() === "error" && !/favicon/.test(m.location().url || "")) errors.push(m.text()); });
    page.on("pageerror", (e) => errors.push("pageerror: " + e.message));
    const shot = async (name, label = name) => { await sleep(500); await measure(page, `${size} ${label}`); await page.screenshot({ path: path.join(OUT, `${name}-${size}.png`) }); console.log(`${size}: ${name}`); };
    const mk = async (name, ids) => (await api("POST", "/api/huddles", { name, lead: ids[0], members: ids })).body;
    const asked = async (id, text, bots) => { const r = await api("POST", `/api/huddles/${id}/ask`, bots ? { text, bots } : { text }); if (!r.ok) throw new Error(JSON.stringify(r.body)); return r.body.askId; };
    const last = async (id) => (await api("GET", `/api/huddles/${id}`)).body.asks.slice(-1)[0];
    const until = (id, st, ms) => waitFor(async () => { const a = await last(id); return a && st.includes(a.state) ? a : null; }, `${id} ${st}`, ms);
    const open = async (id) => { await page.goto(`${BASE}/#view=huddle&id=${id}`, { waitUntil: "load" }); await page.waitForSelector("#hd-text", { state: "visible", timeout: 15000 }); await sleep(400); };
    const stamp = Date.now() % 100000;

    // The Huddle of the mockup: Anchor leads, Scout and Do-it-all are in it. An earlier decision shows in the strip.
    const A = await mk(`Coaching business`, [anchor.id, scout.id, doit.id]);
    script({ pick: "Scout,Do-it-all", conclude: ["Send it on Thursdays."], answers: { [scout.id]: [{ position: "agrees", line: "Thursday mornings get the most opens." }], [doit.id]: [{ position: "agrees", line: "Thursday fits the schedule." }] } });
    const a0 = await asked(A.id, "What day should the newsletter go out?");
    await until(A.id, ["ready"]);
    await api("POST", `/api/huddles/${A.id}/asks/${a0}/go`, {});
    // The new ask: Scout agrees, Do-it-all disagrees then, after the settle round, agrees if.
    script({
      delayMs: 2600, pick: "Scout,Do-it-all",
      conclude: ["Yes, for new clients from January. Keep current clients at $150 until March.", "Yes, for new clients from January. Current clients stay at $150 until their renewal."],
      answers: {
        [scout.id]: [{ position: "agrees", line: "4 of 6 coaches near you charge more" }],
        [doit.id]: [{ position: "disagrees", line: "2 clients renew in January" }, { position: "agrees-if", line: "Fine if renewals keep $150 until March" }],
      },
    });
    await open(A.id);
    await page.fill("#hd-text", "Should I raise my rate to $180 in January?");
    await page.click("#hd-form .send");
    await until(A.id, ["answering"], 20000);
    await sleep(700);
    await shot("3-asking");
    await until(A.id, ["ready"]);
    await page.locator(".hd-card").waitFor({ state: "visible" });
    await sleep(900); // the card's own entrance
    await shot("4-ready");

    // The list: A has an answer ready; B is asking now.
    const B = await mk(`Newsletter`, [anchor.id, scout.id]);
    script({ delayMs: 6000, pick: "Scout", conclude: ["Start with a short welcome email."], answers: { [scout.id]: [{ position: "agrees", line: "Short is better." }] } });
    await asked(B.id, "How should the first issue start?");
    await until(B.id, ["picking", "answering"], 10000);
    await page.goto(BASE + "/", { waitUntil: "load" });
    await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
    if (mobile) { await page.locator("[data-mobile-back]").first().click(); }
    await sleep(900);
    await shot("1-list");
    // New Huddle window.
    const door = page.locator('[data-hd="new"]:visible').first();
    await door.click();
    await page.waitForSelector("#hd-name", { state: "visible" });
    await page.fill("#hd-name", "Coaching business");
    for (const tile of await page.locator(".hd-tile.on").all()) await tile.click();
    for (const b of [anchor, scout, doit]) await page.locator(`.hd-tile[data-bid="${b.id}"]`).click();
    await shot("2-new-huddle");
    await page.keyboard.press("Escape");
    await until(B.id, ["ready"], 40000);
    await api("PATCH", `/api/huddles/${B.id}`, { status: "archived" });
    // The settle round: only Do-it-all answers again, then the lead writes the answer again.
    script({ conclude: ["Yes, for new clients from January. Current clients stay at $150 until their renewal."], answers: { [doit.id]: [{ position: "agrees-if", line: "Fine if renewals keep $150 until March" }] } });

    // Settle: round 1 (only Do-it-all answers again).
    await open(A.id);
    await page.locator('[data-hd="settle"]').click();
    await page.waitForFunction(() => !document.querySelector('[data-hd="settle"]') && /until their renewal/.test(document.querySelector(".hd-answer")?.textContent || ""), null, { timeout: 40000 });
    await sleep(900);
    await shot("5-settled");
    await page.locator('[data-hd="go"]').click();
    await page.locator(".hd-decided").waitFor({ state: "visible" });
    await sleep(900);
    await shot("6-decided");
    await page.locator('[data-hd="decisions"]').click();
    await sleep(500);
    await shot("8-decisions-list");
    await page.locator('[data-hd="decisions"]').click();

    // A Sprint.
    script({ pick: "Scout,Do-it-all", conclude: ["Launch the new-client page next week. Scout writes it, Do-it-all builds it."] });
    await page.fill("#hd-text", "How do we show the new rate on the site?");
    await page.click("#hd-form .send");
    await page.locator(".hd-card").waitFor({ state: "visible", timeout: 40000 });
    await sleep(900);
    await page.locator('[data-hd="sprint"]').click();
    await page.locator(".hd-decided.sprint").waitFor({ state: "visible", timeout: 15000 });
    await sleep(900);
    await shot("7-sprint");
    const sp = (await last(A.id)).sprintId;

    console.log(`${size}: browser errors: ${errors.length ? errors.join(" | ") : "none"}`);
    if (errors.length) problems.push(`[${size}] browser errors: ${errors.join(" | ")}`);
    await api("PATCH", `/api/huddles/${A.id}`, { status: "archived" });
    if (sp) await api("PATCH", `/api/rooms/${sp}`, { status: "done" });
    await ctx.close();
  }
  await browser.close();
  wipe(); try { fs.unlinkSync(SCRIPT); } catch {}
  console.log(problems.length ? "\nMEASURE PROBLEMS:\n" + [...new Set(problems)].join("\n") : "\nNo text under 14px and no tap target under 44px.");
})().catch((e) => { console.error(e); process.exit(1); });
