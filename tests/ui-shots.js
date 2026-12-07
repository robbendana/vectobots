// Fills a running dev server with demo data, then screenshots every screen at each size
// (Today, the box empty and with text, the About sheet, the phone bar, the pages, and the Settings overview and pages).
// Run it through scripts/ui-shots.sh (which starts and stops the server). Env: SHOTS_PORT, SHOTS_OUT, SHOTS_SIZES, SHOTS_SEED_ONLY=1 (make the demo data and stop),
// SHOTS_DSF (pixel density: a number, or "auto" for 1.5 on a laptop and 2 on a phone; default 1), SHOTS_LANG (es = take the pictures in Spanish).
const { spawnSync } = require("child_process");
const fs = require("fs");
const os = require("os");
const path = require("path");
const { chromium } = require("playwright");

const PORT = process.env.SHOTS_PORT || "3150";
const BASE = `http://127.0.0.1:${PORT}`;
const OUT = process.env.SHOTS_OUT || path.join(process.env.TMPDIR || os.tmpdir(), "megabots-ui-shots");
const DSF = process.env.SHOTS_DSF || "1";
const dsfFor = (w) => (DSF === "auto" ? (w <= 760 ? 2 : 1.5) : Number(DSF) || 1);
const SIZES = (process.env.SHOTS_SIZES || "1280x800,390x844").split(",").map((s) => s.trim().split("x").map(Number));
const BOTCTL = path.join(__dirname, "..", "target", "debug", "botctl");
const AUTH = "Basic " + Buffer.from("x:dev").toString("base64");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const notes = [];
const note = (m) => { notes.push(m); console.log("  note: " + m); };

// JSON request as the signed-in user. Returns { ok, status, body }.
async function api(method, p, body, headers = {}) {
  const isJson = body !== undefined && typeof body !== "string" && !Buffer.isBuffer(body);
  const res = await fetch(BASE + "/api" + p, {
    method, headers: { Authorization: AUTH, ...(isJson ? { "Content-Type": "application/json" } : {}), ...headers },
    body: body === undefined ? undefined : isJson ? JSON.stringify(body) : body,
  });
  const text = await res.text();
  let parsed = text; try { parsed = JSON.parse(text); } catch {}
  return { ok: res.ok, status: res.status, body: parsed };
}
// Run the Bot CLI as a Bot.
function botctl(botId, ...args) {
  const r = spawnSync(BOTCTL, args, { encoding: "utf8", timeout: 60000,
    env: { ...process.env, BOT_API: BASE, BOT_TOKEN: "dev-bot-token-0123456789", BOT_ID: botId } });
  return { code: r.status, out: ((r.stdout || "") + (r.stderr || "")).trim() };
}
// Run one demo-data step; a failure is printed as a note and never stops the run.
async function step(what, fn) {
  try { const r = await fn(); if (r === false) note(`skipped ${what}`); else console.log(`  ok: ${what}`); }
  catch (e) { note(`skipped ${what}: ${String(e.message).split("\n")[0]}`); }
}
const must = (r, what) => { if (!r.ok) throw new Error(`${what} -> ${r.status} ${JSON.stringify(r.body).slice(0, 120)}`); return r.body; };
const cli = (id, what, ...args) => { const r = botctl(id, ...args); if (r.code !== 0) throw new Error(`${what}: ${r.out.slice(0, 120)}`); return r.out; };

// ---------------------------------------------------------------- demo data
async function seed(browser) {
  let bots = must(await api("GET", "/bots"), "list bots");
  const byName = (n) => bots.find((b) => b.name === n);
  const anchor = byName("Anchor") || bots.find((b) => b.primary) || bots[0];
  if (!anchor) throw new Error("no Bots found");

  // Two more Bots, each with a lane and a short soul.
  const people = [
    ["Scout", "Researcher", "Finds facts and compares options", "You are Scout. Look things up carefully and say how sure you are.", "#2bb3d9"],
    ["Muse", "Writer", "Posts, newsletters and drafts", "You are Muse. Write warm, plain sentences. Short paragraphs.", "#9a6b3f"],
  ];
  for (const [name, title, owns, soul, color] of people) {
    await step(`Bot ${name}`, async () => {
      // A fixed colour, so the pictures do not change from run to run (the server picks a random one otherwise).
      let b = byName(name) || must(await api("POST", "/bots", { name, color }), "create bot");
      const p = await api("PUT", `/bots/${b.id}/profile`, { title, owns, does: owns, doesnt: "Spend money or send anything without asking" });
      if (!p.ok) note(`no lane for ${name} (${p.status})`);
      const s = await api("PUT", `/bots/${b.id}/soul`, { soul });
      if (!s.ok) note(`no soul for ${name} (${s.status})`);
    });
  }
  bots = must(await api("GET", "/bots"), "list bots");
  const scout = byName("Scout");

  // Approval rules (Settings).
  for (const [kind, target, decision, note_] of [["push_branch", "github.com/example/*", "allow", "Branch pushes to example repos are fine"], ["send_message", "*@example.com", "ask", "Check before emailing anyone"]]) {
    await step(`rule ${kind}`, async () => must(await api("POST", "/rules", { kind, target, decision, note: note_ }), "rule"));
  }

  // Memory: Anchor lines, a dated journal line, one shared line, one pinned.
  await step("memory", async () => {
    cli(anchor.id, "remember", "remember", "Rob is a coach in Mexico City and likes short answers.");
    cli(anchor.id, "remember", "remember", "Never email clients without a draft first.");
    cli(anchor.id, "journal", "journal", "Sorted the inbox and listed three follow-ups for Friday.");
    cli(anchor.id, "remember", "remember shared", "Our website is example.com.", "--shared");
  });
  await step("pinned memory line", async () => {
    const sc = must(await api("GET", `/memory/scope/${anchor.id}`), "scope");
    const first = (sc.profile || [])[0];
    const raw = first && (first.raw || first.line);
    if (!raw) throw new Error("no raw line to pin");
    must(await api("PUT", `/memory/scope/${anchor.id}/profile`, { op: "pin", raw, pinned: true }), "pin");
  });

  // Waiting list: one approval comes from the chat below; the rest from botctl.
  await step("waiting items", async () => {
    cli(anchor.id, "waiting", "waiting", "add", "Pick a date for the spring workshop", "--detail", "Two options: April 12 or April 26.", "--deadline", "in 3 hours");
    cli(anchor.id, "waiting", "waiting", "add", "Approve the newsletter draft", "--blocking", "--deadline", "tomorrow 5pm");
    cli(anchor.id, "waiting", "waiting", "add", "Renew the example.com domain", "--money", "--deadline", "2020-01-02");
    cli(anchor.id, "waiting", "waiting", "others", "Sam at example.com", "Send the signed form back", "--deadline", "Fri 9am");
    const list = must(await api("GET", "/waiting"), "waiting list");
    const items = Array.isArray(list) ? list : list.items || list.open || [];
    const target = items.find((i) => /newsletter/.test(i.title || ""));
    if (target) must(await api("POST", `/waiting/${target.id}`, { action: "park" }), "park");
    else note("could not park a waiting item (list shape unknown)");
  });

  // Routines: three for Anchor (one paused, one urgent), one for Scout, one event trigger.
  const routineIds = {};
  await step("routines", async () => {
    const add = (id, name, cron, what) => {
      cli(id, "routine " + name, "routine", "add", name, cron, what);
      const list = botctl(id, "routines").out; // find the id of the one we just made
      return list;
    };
    add(anchor.id, "Morning briefing", "30 7 * * *", "Give me a short briefing for today.");
    add(anchor.id, "Weekly review", "0 16 * * 5", "Summarise what got done this week.");
    add(anchor.id, "Inbox sweep", "0 9 * * 1-5", "Check for anything that needs me.");
    if (scout) add(scout.id, "Market watch", "*/30 * * * *", "Look for news about coaching tools and report only if something matters.");
    const rs = must(await api("GET", "/routines"), "routines");
    const all = Array.isArray(rs) ? rs : rs.routines || [];
    for (const r of all) routineIds[r.name] = r.id;
  });
  await step("pause + urgent routine", async () => {
    cli(anchor.id, "pause", "routine", "pause", routineIds["Inbox sweep"]);
    cli(anchor.id, "urgent", "routine", "urgent", routineIds["Morning briefing"], "on");
  });
  await step("event trigger", async () => cli(anchor.id, "trigger", "trigger", "add", routineIds["Weekly review"], "webhook"));

  // Library: four small files uploaded through the chat attach route.
  await step("library files", async () => {
    const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64");
    const pdf = Buffer.from("%PDF-1.1\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R/Size 4>>\n%%EOF\n");
    const files = [["workshop-outline.pdf", pdf, anchor], ["meeting-notes.md", "# Meeting notes\n\n- Plan the spring workshop\n- Draft the newsletter\n", anchor], ["logo.png", png, scout || anchor], ["ideas.txt", "Ideas for next month:\nA short video\nA reader survey\n", scout || anchor]];
    for (const [name, data, bot] of files) must(await api("POST", `/bots/${bot.id}/files`, typeof data === "string" ? Buffer.from(data) : data, { "x-filename": name, "Content-Type": "application/octet-stream" }), "upload " + name);
  });

  // A project: three Bots, jobs in every state, a few typed notes, one decision, one Needs you card, a file a note links to
  // and a little spend. A Bot can change a job only while it runs a message (from the owner or from this project), so each
  // Bot is given its commands as an owner message with !sh lines, and we wait for its reply.
  await step("project", async () => {
    const scoutBot = byName("Scout"), muse = byName("Muse");
    if (!scoutBot || !muse) return false;
    const name = "Workshop launch";
    const made = must(await api("POST", "/rooms", { name, goal: "Fill 40 seats for the Dec 4 workshop.", members: [anchor.id, scoutBot.id, muse.id], lead: anchor.id, budgetUsd: 3 }), "create project");
    await sleep(2500); // the lead answers the kickoff note first
    const q = (x) => JSON.stringify(x);
    // Runs the commands as that Bot, in one owner message; waits for its reply.
    const asBot = async (bot, ...cmds) => {
      const sent = must(await api("POST", `/bots/${bot.id}/messages`, { text: cmds.map((c) => { const [word, ...rest] = c.split(" "); return `!sh "$BOTCTL" room ${word} ${q(name)} ${rest.join(" ")}`; }).join("\n") }), "send commands");
      const last = sent.id ?? 0; // the reply to this message comes after it
      for (let i = 0; i < 80; i++) {
        const msgs = (await api("GET", `/bots/${bot.id}/messages`)).body;
        const mine = msgs.filter((m) => m.id > last && m.role === "bot" && !/^Echo: /.test(m.text)); // a run for an earlier note may still be answering
        if (mine.length) return mine.map((m) => m.text).join("\n");
        await sleep(500);
      }
      throw new Error(`${bot.name} did not answer`);
    };
    const out = await asBot(anchor, ...[["Find a venue", "Scout"], ["Write the newsletter", "Muse"], ["Build the sign-up page", "Anchor"], ["Draft three posts", "Muse"], ["Budget sheet", "Scout"]].map(([t, w]) => `piece add ${q(t)} --owner ${w}`),
      "piece set 3 --state waiting --waits-on 1", "piece set 4 --state waiting --waits-on 1");
    if (!/#5/.test(out)) note(`project jobs: ${out.slice(0, 160)}`);
    const noteId = (out) => (/note #(\d+)/.exec(out) || [])[1];
    const ask = noteId(await asBot(muse, "piece set 2 --state working",
      `note --to Scout --type ask --text ${q("Is the date still Dec 4?")}`));
    if (!ask) note("project: the ask note id was not found, so the answer has no link");
    await asBot(scoutBot, `note --to Muse --type answer${ask ? " --re " + ask : ""} --text ${q("Yes. Dec 4, both venues.")}`,
      `piece set 5 --state done --result ${q("budget sheet in the Library")}`,
      `note --to Anchor --type done --piece 5 --text ${q("Two venues fit the budget.")} --result ${q("budget sheet in the Library")}`,
      `note --type needs-you --piece 1 --text ${q("Choose the venue for the workshop")} --options ${q("Roma Norte studio|Condesa terrace|Something else")}`);
    const prop = noteId(await asBot(muse, `note --to Anchor --type proposal --piece 2 --text ${q("Send the newsletter Thursday at 9 AM.")} --file docs/newsletter-draft.md`));
    if (!prop) note("project: the proposal note id was not found, so the objection and decision have no link");
    await asBot(anchor, `note --type objection${prop ? " --re " + prop : ""} --text ${q("The sign-up page cannot go live until the venue is set.")}`);
    await asBot(anchor, `note --type decision${prop ? " --re " + prop : ""} --text ${q("Thursday stays. The newsletter waits for the venue.")}`);
    must(await api("POST", `/rooms/${made.id}/tell`, { text: "Keep the whole thing under three hours." }), "tell");
    await sleep(2500); // the Bots answer the notes they were sent, which counts as a little spend
  });

  // Chat with Anchor: a few echoed messages, one answered approval card, one pending approval card.
  await step("chat with Anchor", async () => {
    const say = async (text) => must(await api("POST", `/bots/${anchor.id}/messages`, { text }), "send");
    const cards = async () => (must(await api("GET", `/bots/${anchor.id}/messages`), "messages")).length;
    for (const t of ["Hi Anchor, what is on my plate today?", "Please remind me about the workshop on Friday.", "Thanks, that is all for now."]) { await say(t); await sleep(1200); }
    // Answer the first approval card in a real page (the card buttons are the only way), leave the second pending.
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    const page = await ctx.newPage();
    try {
      await page.goto(BASE + "/", { waitUntil: "load" });
      await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
      await page.evaluate((id) => MB.openBot(id), anchor.id);
      await say(`!tool Bash ${JSON.stringify({ command: "git push origin demo-branch" })}`);
      await page.waitForSelector("#messages .bubble.question .option", { timeout: 60000 });
      await page.locator("#messages .bubble.question .option").first().click();
      await sleep(2000);
      await say(`!tool Bash ${JSON.stringify({ command: "git push origin demo-pending" })}`);
      await page.waitForFunction(() => [...document.querySelectorAll("#messages .bubble.question")].length >= 2, null, { timeout: 60000 });
    } finally { await ctx.close(); }
    void cards;
  });

  // Work done: a failed task (the fake Claude reports an error for "!fail") and a routine that found nothing new, three runs in a row.
  // Each demo run takes a moment and costs a believable amount (the screenshot script sets FAKE_CLAUDE_DEMO=1).
  await step("a failed task and a routine with nothing new", async () => {
    if (scout) must(await api("POST", `/bots/${scout.id}/messages`, { text: "Compare the two venue quotes !fail" }), "send");
    cli(anchor.id, "routine inbox check", "routine", "add", "Inbox check", "0 9 * * *", "Check the inbox for anything new !nothing");
    const rs = must(await api("GET", "/routines"), "routines");
    const mine = (Array.isArray(rs) ? rs : rs.routines || []).find((r) => r.name === "Inbox check");
    if (!mine) throw new Error("routine not found");
    for (let i = 0; i < 3; i++) { must(await api("POST", `/routines/${mine.id}/run`), "run routine"); await sleep(2600); }
    for (let i = 0; i < 40; i++) { // wait until nothing is still running
      const r = must(await api("GET", "/tasks?limit=50"), "tasks");
      if (!r.items.some((t) => t.status === "running")) break;
      await sleep(1000);
    }
  });
}

// ---------------------------------------------------------------- screenshots
const results = [];
async function capture(page, name, w, fn) {
  const label = `${name}-${w}`;
  const errBefore = page.errors.length;
  try {
    // A hard 40 second cap per screenshot, so one stuck screen cannot stall the run.
    let timer;
    await Promise.race([fn(), new Promise((_, rej) => { timer = setTimeout(() => rej(new Error("timed out after 40 s")), 40000); })]).finally(() => clearTimeout(timer));
    await sleep(500);
    await page.screenshot({ path: path.join(OUT, `${label}.png`), timeout: 15000 });
    results.push({ label, ok: true, errors: page.errors.slice(errBefore) });
    console.log(`  PASS ${label}`);
  } catch (e) {
    results.push({ label, ok: false, why: String(e.message).split("\n")[0], errors: page.errors.slice(errBefore) });
    console.log(`  FAIL ${label}: ${String(e.message).split("\n")[0]}`);
  }
}

async function shootSize(browser, w, h, anchorId) {
  const phone = w <= 760;
  const ctx = await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: dsfFor(w), isMobile: phone, hasTouch: phone, extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
  if (process.env.SHOTS_LANG) await ctx.addInitScript((l) => { try { localStorage.setItem("mb-lang", l); } catch {} }, process.env.SHOTS_LANG); // SHOTS_LANG=es takes the pictures in Spanish
  const page = await ctx.newPage();
  page.errors = [];
  page.setDefaultTimeout(8000);
  page.on("dialog", (d) => d.dismiss().catch(() => {})); // a stray alert or confirm must never freeze a run
  page.on("console", (m) => { if (m.type() === "error" && !/favicon/.test(m.location().url || "")) page.errors.push(`console: ${m.text()}`); });
  page.on("pageerror", (e) => page.errors.push(`pageerror: ${e.message}`));
  const cap = (name, fn) => capture(page, name, w, fn);

  // Load the app fresh (also used to clear any open pane or screen between captures).
  const fresh = async () => {
    await page.goto(BASE + "/", { waitUntil: "load" });
    await page.waitForFunction(() => typeof MB !== "undefined" && MB.bots().length > 0, null, { timeout: 15000 });
    await sleep(800);
  };
  await fresh();
  const hash = async (view) => { await page.evaluate((v) => { location.hash = "view=" + v; }, view); await sleep(900); };
  const views = await page.evaluate(() => MB._views.map((v) => v.id));
  const openChat = async () => {
    await page.evaluate(() => { location.hash = ""; });
    await page.evaluate((id) => MB.openBot(id), anchorId);
    await page.waitForSelector("#input", { state: "visible", timeout: 10000 });
    await sleep(700);
    await page.evaluate(() => { const m = document.getElementById("messages"); if (m) m.scrollTop = m.scrollHeight; });
  };
  // Click by id; if something covers the button, fall back to a plain DOM click.
  const clickId = async (id) => { try { await page.click("#" + id, { timeout: 3000 }); } catch { await page.evaluate((i) => document.getElementById(i).click(), id); } };
  const closeOverlays = async () => { await page.keyboard.press("Escape").catch(() => {}); await sleep(200); };

  // Today (the page with id "waiting"), then the shell: the box, the About sheet, the phone bar.
  await cap("today", async () => {
    if (!views.includes("waiting")) throw new Error(`no view called "waiting" in MB._views (have: ${views.join(", ")})`);
    await hash("waiting");
    await sleep(600);
  });
  await cap("box-empty", async () => { await hash("waiting"); await page.keyboard.press("Control+K"); await sleep(700); });
  await closeOverlays();
  await cap("box-word", async () => {
    await hash("waiting");
    await page.keyboard.press("Control+K");
    await page.keyboard.type("memory", { delay: 15 });
    await sleep(600);
  });
  await closeOverlays();
  await cap("box-typed", async () => {
    await hash("waiting");
    await page.keyboard.press("Control+K");
    await page.keyboard.type("draft the newsletter for Thursday", { delay: 15 });
    await sleep(600);
  });
  await closeOverlays();
  await cap("chat", openChat);
  // The quiet "Done in ..." line under a Bot's last reply of a finished task.
  await cap("chat-done-line", async () => {
    await openChat();
    const found = await page.evaluate(() => { const l = [...document.querySelectorAll("#messages .task-line")].pop(); if (l) l.scrollIntoView({ block: "center" }); return !!l; });
    if (!found) throw new Error("no finished-task line in the chat");
    await sleep(400);
  });
  await cap("about", async () => { await openChat(); await page.evaluate(() => document.getElementById("details-btn").click()); await sleep(900); });
  await cap("about-bottom", async () => { await page.evaluate(() => { const b = document.querySelector("#details .d-body"); if (b) b.scrollTop = b.scrollHeight; }); await sleep(400); });
  await cap("chat-screen", async () => { await openChat(); await clickId("screen-btn"); await sleep(900); });
  await fresh().catch(() => {});
  for (const v of ["activity", "routines", "library", "memory"]) {
    await cap(v, async () => {
      if (!views.includes(v)) throw new Error(`no view called "${v}" in MB._views (have: ${views.join(", ")})`);
      await hash(v);
    });
  }
  // The names used for the before and after pictures: Costs, and the Bot wall (the Bots tab on a phone).
  await cap("costs", async () => { await hash("activity"); await sleep(900); });
  await cap("bots", async () => {
    await hash("waiting");
    if (phone) { await openChat(); await page.locator("[data-mobile-back]").first().click(); }
    await sleep(900);
  });
  // Work done with one row opened (one that has steps), and Today scrolled to "Earlier today".
  await cap("activity-open", async () => {
    await hash("activity");
    const id = await page.evaluate(async () => {
      const r = await MB.api("GET", "/api/tasks?limit=50");
      const t = r.items.find((x) => x.steps > 0 && x.status === "done" && !x.nothing) || r.items.find((x) => x.status === "done" && !x.nothing);
      return t ? t.id : null;
    });
    if (!id) throw new Error("no task to open");
    await page.locator(`[data-toggle="${id}"]`).click();
    await page.waitForSelector(".wd-item.open .wd-steps .wd-step, .wd-item.open .wd-note", { timeout: 5000 });
    await page.locator(".wd-item.open").scrollIntoViewIfNeeded();
    await sleep(500);
  });
  await cap("today-earlier", async () => {
    await hash("waiting");
    await sleep(1200);
    if (!await page.evaluate(() => { const f = document.querySelector(".wt-feed"); if (f) f.scrollIntoView({ block: "end" }); return !!f; })) throw new Error("no Earlier today section on Today");
    await sleep(500);
  });
  await cap("memory-anchor", async () => { await hash("memory"); await page.getByRole("tab", { name: "Anchor", exact: true }).first().click(); await sleep(800); });

  // Settings: the overview, then each page (all five at the wide size, one at the phone size).
  const overview = async () => { await hash("settings"); await page.evaluate(() => MB.openSettings()); await sleep(1500); };
  await cap("settings-overview", overview);
  for (const id of phone ? ["ai"] : ["you", "ai", "may", "notify", "computer"]) {
    await cap(`settings-${id}`, async () => {
      await overview();
      await page.click(`.orow[data-page="${id}"]:not(.sub)`);
      await sleep(1500);
    });
  }

  // Spending moved to the top of Costs (Change limit opens its controls), sign-ins to the Apps window, and on the phone
  // the owner's picture opens a menu. A chat shows its finished steps folded into one chip.
  await cap("costs-limit", async () => { await hash("activity"); await page.click('[data-act="limit"]'); await sleep(1000); });
  await cap("apps", async () => { await hash("waiting"); await page.evaluate(() => MB.openApps()); await sleep(1000); });
  await closeOverlays();
  if (phone) {
    await cap("phone-menu", async () => { await hash("waiting"); await page.click('#tabbar [data-tab="more"]'); await sleep(500); });
    await closeOverlays();
  }
  await cap("chat-steps", async () => {
    await openChat();
    const found = await page.evaluate(() => { const c = document.querySelector(".steps-chip"); if (c) c.scrollIntoView({ block: "center" }); return !!c; });
    if (!found) throw new Error("no folded steps chip in the chat");
    await sleep(400);
  });
  await cap("chat-steps-open", async () => {
    await page.click(".steps-chip");
    await page.evaluate(() => document.querySelector(".steps-chip")?.scrollIntoView({ block: "start" }));
    await sleep(500);
  });

  await cap("new-bot", async () => { await openChat(); await clickId("new-btn"); await sleep(800); });
  await closeOverlays();
  await closeOverlays();

  // Projects: the left column, Today with the project chip and Working now, the project page (and its whole length), a job page, the box,
  // and the New project window. (The ids and the view name keep the old word room; the names of the pictures say project and job.)
  const roomId = await page.evaluate(() => MB.rooms?.list?.()[0]?.id || null);
  await cap("sidebar-projects", async () => {
    await openChat();
    if (phone) { await page.locator("[data-mobile-back]").first().click(); await sleep(800); }
  });
  if (roomId) {
    await cap("today-working", async () => { await hash("waiting"); await page.waitForSelector(".wt-working .wt-job", { timeout: 8000 }).catch(() => {}); await page.evaluate(() => document.querySelector(".wt-working")?.scrollIntoView({ block: "center" })); await sleep(900); });
    await cap("today-project", async () => {
      await hash("waiting");
      await page.evaluate(() => { const it = MB.waiting.data().open.find((i) => MB.rooms.forMessage(i.messageId)); if (it) MB.waiting.show(it.id); });
      await sleep(700);
    });
    await cap("project", async () => { await page.evaluate((id) => MB.rooms.open(id), roomId); await sleep(1200); });
    await cap("project-full", async () => {
      // The page scrolls inside the window, so grow the window to its full length for one picture.
      const need = await page.evaluate(() => { const b = document.getElementById("view-body"); return b.scrollHeight + (document.querySelector(".app").offsetHeight - b.clientHeight); });
      await page.setViewportSize({ width: w, height: Math.min(Math.max(need, h), 4000) });
      await sleep(600);
    });
    await page.setViewportSize({ width: w, height: h });
    await cap("project-notes-all", async () => { await page.evaluate(() => { document.querySelector('#view-body [data-rm="notes"]')?.click(); }); await sleep(500); });
    const jobIds = await page.evaluate(async (id) => { const r = await MB.api("GET", `/api/jobs?project=${id}`); return (r.jobs || []).map((j) => ({ id: j.id, status: j.status })); }, roomId);
    const pick = (st) => jobIds.find((j) => j.status === st)?.id;
    for (const [name, st] of [["job-working", "working"], ["job-needs-you", "needs_you"], ["job-done", "done"]]) {
      const id = pick(st);
      if (id) await cap(name, async () => { await page.evaluate((x) => { location.hash = `job/${x}`; }, id); await page.waitForSelector(".jb-page h1", { timeout: 8000 }).catch(() => {}); await sleep(900); });
      else note(`no ${st} job to shoot`);
    }
    await cap("box-projects", async () => { await hash("waiting"); await page.keyboard.press("Control+K"); await page.keyboard.type("work", { delay: 15 }); await sleep(600); });
    await closeOverlays();
  } else note("no project to shoot: the projects module is missing or the demo project was not made");
  await cap("new-project", async () => { await hash("waiting"); await page.evaluate(() => MB._commands.find((c) => c.id === "new-room").run()); await sleep(700); });
  await closeOverlays();
  if (phone) {
    // The bottom bar: Today, Bots, Library. The Bots tab is the Bot list.
    await cap("phone-bar", async () => { await openChat(); await page.locator("[data-mobile-back]").first().click(); await sleep(800); });
  }
  // Hover a Bot's cell (the poke), then answer a card and catch the leaving sequence part way. Last, because it answers a real card.
  if (!phone) {
    await cap("bots-hover", async () => { await hash("waiting"); await page.hover("#bot-list .bot-row"); await sleep(250); });
  }
  await cap("today-answering", async () => {
    await hash("waiting");
    // Ask for a fresh approval first, so there is a card to answer at every size.
    await api("POST", `/bots/${anchorId}/messages`, { text: '!tool Bash {"command":"git push origin shots-answer"}' });
    const btn = page.locator('.wt-card [data-answer="1"], .wt-next [data-answer="1"]').first();
    await btn.waitFor({ timeout: 20000 });
    await btn.click();
    await sleep(260);
  });
  const errors = page.errors.length;
  await ctx.close();
  return errors;
}

(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  console.log("Creating demo data...");
  let anchorId;
  try {
    await seed(browser);
  } catch (e) { note(`demo data stopped early: ${e.message}`); }
  try { const bots = must(await api("GET", "/bots"), "bots"); anchorId = (bots.find((b) => b.name === "Anchor") || bots[0]).id; }
  catch (e) { console.error("Cannot reach the server: " + e.message); process.exit(2); }
  if (process.env.SHOTS_SEED_ONLY) { await browser.close(); console.log("Demo data made. Nothing shot (SHOTS_SEED_ONLY)."); process.exit(0); }
  for (const [w, h] of SIZES) { console.log(`Screenshots at ${w}x${h}...`); await shootSize(browser, w, h, anchorId); }
  await browser.close();

  const failed = results.filter((r) => !r.ok);
  console.log(`\nSummary: ${results.length - failed.length}/${results.length} screenshots saved to ${OUT}`);
  for (const f of failed) console.log(`  FAILED ${f.label}: ${f.why}`);
  const noisy = results.filter((r) => r.errors.length);
  console.log(noisy.length ? "Console and page errors:" : "No console or page errors.");
  for (const r of noisy) for (const e of [...new Set(r.errors)]) console.log(`  ${r.label}: ${e.slice(0, 200)}`);
  if (notes.length) { console.log("Demo data notes:"); notes.forEach((n) => console.log("  " + n)); }
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
