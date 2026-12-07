// Artifacts: a Bot publishes visual work, the user reviews it on the Review page.
// Uses the sample files in docs/examples/artifacts/ and the fake Claude Code (`!sh ...`).
const path = require("path");
const fs = require("fs");

module.exports = (t, H) => {
  const EX = path.join(H.ROOT, "docs", "examples", "artifacts");
  const TOKEN = "dev-bot-token-0123456789";
  const doitall = () => H.botByName("Do-it-all");
  // The number waiting for review (Review has no menu item any more; MB.review.recent() has the list).

  // The Bot copies a sample into its working folder and publishes it (cwd of the fake Claude is the workspace).
  async function publish(bot, file, title, type, note, id) {
    const local = `e2e-${Date.now()}-${path.basename(file)}`;
    const cmd = `cp "${path.join(EX, file)}" ./${local} && botctl artifact publish --file ./${local} --title "${title}" --type ${type} --note "${note}"${id ? ` --id ${id}` : ""}`;
    await H.sendViaApi(bot.id, `!sh ${cmd}`);
    return local;
  }
  const findArt = async (title) => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title);
  const waitArt = (title, pred = () => true) => H.waitFor(async () => { const a = await findArt(title); return a && pred(a) ? a : null; }, { timeout: 30000, what: `artifact "${title}"` });
  const reviewItems = async (title) => ((await H.api("GET", "/api/waiting")).body.open || []).filter((i) => i.kind === "artifact" && i.title === `Review: ${title}`);
  const frameOf = (page) => page.frames().find((f) => f.url().includes("/api/artifacts/"));

  // The whole review round, at one screen size.
  async function round(ctx, size) {
    const page = await ctx.newPage(size);
    const bot = await doitall();
    const title = `E2E practice dashboard ${size}`;
    await H.openApp(page);
    await publish(bot, "dashboard-practice.html", title, "dashboard", "First cut with the 2026 numbers");
    const art = await waitArt(title);
    if (art.status !== "pending" || art.currentVersion !== 1 || art.type !== "dashboard") throw new Error("new artifact should be pending v1 dashboard");
    // The page's list picks up the new one (found by id: a count can stand still late in a long run, when the list is full).
    await page.evaluate(() => { window.__ev = []; for (const t of ["artifact", "message", "resync", "reviewList"]) MB.on(t, () => window.__ev.push(t)); });
    try {
      await H.waitFor(() => page.evaluate((id) => MB.review.recent(500).some((a) => a.id === id && a.status === "pending"), art.id), { what: "the new review to show in the page's list" });
    } catch (err) {
      const seen = await page.evaluate(async (id) => {
        const ping = await Promise.race([fetch("/api/artifacts").then((r) => `status ${r.status}`, (e) => `error ${e}`), new Promise((r) => setTimeout(() => r("no answer in 5 s"), 5000))]);
        const res = performance.getEntriesByType("resource").slice(-8).map((x) => `${x.initiatorType} ${x.name.replace(location.origin, "")} ${Math.round(x.duration)}ms`);
        return { ev: window.__ev, n: MB.review.recent(500).length, has: MB.review.recent(500).find((a) => a.id === id) || null, ping, hash: location.hash, view: MB.state.view, res };
      }, art.id);
      throw new Error(`${err.message}; seen ${JSON.stringify(seen)}; page errors ${JSON.stringify(page.errors.slice(-5))}`);
    }
    if ((await reviewItems(title)).length !== 1) throw new Error("expected exactly one waiting item for the artifact");

    // Waiting item shows and opens the review page.
    await H.openApp(page, "view=waiting");
    // Today shows it as the big card or as a row; both have an "Open" button that opens the review.
    const item = page.locator("#view-body .wt-card, #view-body .wt-qrow", { hasText: `Review: ${title}` }).first();
    await item.waitFor({ timeout: 10000 });
    await H.shot(page, "review-07-waiting-item");
    // With four actions the row shows two buttons and "More"; "Open it" then sits in the closed More menu, so click a visible one.
    await item.locator("[data-review]:visible").last().click();
    await page.waitForSelector("#rv-iframe", { timeout: 10000 });

    // Gallery
    await H.openApp(page, "view=review");
    await page.locator(".rv-item", { hasText: title }).waitFor({ timeout: 10000 });
    await H.sleep(2500); // let the thumbnails draw
    await H.shot(page, "review-01-gallery");
    await page.locator(".rv-item", { hasText: title }).click();

    // Detail: the preview is a sandboxed frame without allow-same-origin.
    await page.waitForSelector("#rv-iframe", { timeout: 10000 });
    const sandbox = await page.getAttribute("#rv-iframe", "sandbox");
    if (/same-origin/.test(sandbox) || !/allow-scripts/.test(sandbox)) throw new Error(`bad sandbox attribute: ${sandbox}`);
    if (await page.getAttribute("#rv-iframe", "srcdoc")) throw new Error("the frame must not use srcdoc");
    const frame = await H.waitFor(() => frameOf(page), { what: "the preview frame" });
    await frame.waitForSelector("h1", { timeout: 15000 });
    await frame.waitForFunction(() => window.Chart && document.querySelectorAll("#kpis > div").length === 5, null, { timeout: 20000 }).catch(() => {
      throw new Error("the dashboard did not finish drawing (is the CDN reachable?)");
    });
    await H.sleep(900); // let the charts animate
    await H.shot(page, "review-02-detail-desktop-mode");

    // The page in the frame can't reach the app.
    const probe = await frame.evaluate(async () => {
      const r = {};
      try { r.parentDoc = !!window.parent.document.body; } catch (e) { r.parentDoc = "blocked"; }
      try { void localStorage.length; r.storage = "open"; } catch (e) { r.storage = "blocked"; }
      try { r.cookie = document.cookie === "" ? "empty" : "has"; } catch (e) { r.cookie = "blocked"; }
      try { const x = await fetch("/api/state"); r.fetch = "reached " + x.status; } catch (e) { r.fetch = "blocked"; }
      try { r.top = !!window.top.MB; } catch (e) { r.top = "blocked"; }
      return r;
    });
    page.errors = page.errors.filter((e) => !/Content Security Policy|Refused to/.test(e)); // the probe's blocked fetch is the point
    if (probe.parentDoc !== "blocked" || probe.top !== "blocked" || probe.fetch !== "blocked" || probe.storage !== "blocked") throw new Error(`the sandbox leaks: ${JSON.stringify(probe)}`);

    // Phone toggle: a 390 px wide frame.
    await page.getByRole("button", { name: "Phone", exact: true }).click();
    await H.waitFor(async () => (await page.locator("#rv-frame").evaluate((el) => el.offsetWidth)) === 390, { what: "a 390 px frame" });
    await (await H.waitFor(() => frameOf(page))).waitForSelector("h1", { timeout: 15000 });
    await H.sleep(900);
    await H.shot(page, "review-03-phone-mode");
    await page.getByRole("button", { name: "Desktop", exact: true }).click();

    // Asking for changes needs words: Send with an empty box changes nothing. The words go in the one composer.
    await page.locator(".bv-crow [data-bvsend]").click();
    await H.sleep(500);
    if ((await findArt(title)).status !== "pending") throw new Error("an empty comment must not change the status");
    await page.fill("#bv-text", "Show revenue per client, and make the KPI numbers bigger.");
    await H.shot(page, "review-04-request-changes");
    await page.locator(".bv-crow [data-bvsend]").click();
    await waitArt(title, (a) => a.status === "changes");
    // The Bot got the comment as a new message.
    await H.waitFor(async () => (await H.messages(bot.id)).some((m) => m.role === "user" && m.text.startsWith("You asked for changes on") && m.text.includes(title) && m.text.includes("Show revenue per client") && !/botctl|artifact \d/.test(m.text)), { what: "the Bot to get the comment (a plain card in the chat)" });
    await H.waitFor(async () => (await reviewItems(title)).length === 0, { what: "the waiting item to close" });

    // The Bot publishes v2. The open page follows to the new version.
    await H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });
    await publish(bot, "dashboard-practice.html", title, "dashboard", "Revenue per client added, bigger KPIs", art.id);
    const v2 = await waitArt(title, (a) => a.currentVersion === 2);
    if (v2.status !== "pending") throw new Error("v2 should be pending again");
    // The page follows to v2, and the version list offers both versions.
    await page.locator('#bv-ver option[value="1"]').waitFor({ state: "attached", timeout: 10000 });
    await H.waitFor(async () => (await reviewItems(title)).length === 1, { what: "a new waiting item for v2" });
    await H.waitFor(async () => (await page.locator("#bv-ver").inputValue()) === "2", { what: "the page to show v2" });
    await (await H.waitFor(() => frameOf(page))).waitForSelector("h1", { timeout: 15000 });
    await H.sleep(900);
    await H.shot(page, "review-05-version-history");

    // v1 can't be decided any more.
    const old = await H.api("POST", `/api/artifacts/${art.id}/decide`, { version: 1, decision: "approve" });
    if (old.status !== 409) throw new Error(`deciding an old version should be refused, got ${old.status}`);

    // Approve v2.
    await page.getByRole("button", { name: "Approve", exact: true }).click();
    await waitArt(title, (a) => a.status === "approved");
    // A decided board says so under its title, and Approve goes away.
    await H.waitFor(async () => /approved/i.test(await page.locator("#rv-head").innerText()), { what: "the page to say approved" });
    if (await page.locator(".bv-decide [data-act]").count()) throw new Error("after a decision the board has no Approve");
    await H.waitFor(async () => (await reviewItems(title)).length === 0, { what: "the waiting item to close" });
    await H.waitFor(async () => (await H.messages(bot.id)).some((m) => m.text.includes(`approved artifact ${art.id} "${title}" v2`)), { what: "the Bot to hear about the approval" });
    await H.shot(page, "review-06-approved");

    // The chat card
    await H.openChat(page, "Do-it-all");
    const card = page.locator("#messages .mb-card", { hasText: title }).last();
    await card.waitFor({ timeout: 10000 });
    if (!(await card.getByRole("button", { name: "Open review" }).count())) throw new Error("the card has no Open review button");
    await card.scrollIntoViewIfNeeded();
    await H.shot(page, "review-08-chat-card");
    await card.getByRole("button", { name: "Open review" }).click();
    await page.waitForSelector("#rv-iframe", { timeout: 10000 });
    return art;
  }

  t("artifacts", "Review round at 1280x800: publish, phone toggle, changes, v2, approve", { slow: false }, async (ctx) => { await round(ctx, "desktop"); });
  t("artifacts", "Review round at 390x844: list, detail, changes, v2, approve", async (ctx) => { await round(ctx, "phone"); });

  t("artifacts", "The raw URL is sandboxed, and only the user can use it", async () => {
    const art = ((await H.api("GET", "/api/artifacts")).body || []).find((a) => /^E2E practice dashboard/.test(a.title));
    if (!art) H.skip("run the review round first");
    const res = await fetch(`${H.BASE}/api/artifacts/${art.id}/v/1`, { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    const csp = res.headers.get("content-security-policy") || "";
    if (res.status !== 200) throw new Error(`raw URL gave ${res.status}`);
    for (const must of ["sandbox allow-scripts", "connect-src 'none'", "default-src 'none'", "frame-ancestors 'self'"]) if (!csp.includes(must)) throw new Error(`CSP lacks "${must}": ${csp}`);
    if (/allow-same-origin/.test(csp)) throw new Error("CSP must never allow same-origin");
    if (/(img|media)-src[^;]*https:/.test(csp)) throw new Error(`a page could send data out in a picture's address: ${csp}`);
    if (res.headers.get("x-content-type-options") !== "nosniff") throw new Error("nosniff is missing");
    if (!/no-store/.test(res.headers.get("cache-control") || "")) throw new Error("the response must not be cached");
    if (!/^text\/html/.test(res.headers.get("content-type") || "")) throw new Error("wrong content type");
    // A Bot's token is refused on every user-only endpoint.
    const bot = { Authorization: `Bearer ${TOKEN}` };
    for (const [m, p, body] of [["GET", `/api/artifacts/${art.id}/v/1`], ["GET", "/api/artifacts"], ["GET", `/api/artifacts/${art.id}`], ["POST", `/api/artifacts/${art.id}/decide`, { version: 2, decision: "approve" }]]) {
      const r = await fetch(H.BASE + p, { method: m, headers: { ...bot, "Content-Type": "application/json" }, body: body ? JSON.stringify(body) : undefined });
      if (r.status !== 403) throw new Error(`${m} ${p} should be 403 for a Bot, got ${r.status}`);
    }
    // No login, no content.
    const anon = await fetch(`${H.BASE}/api/artifacts/${art.id}/v/1`);
    if (anon.status !== 401) throw new Error(`anonymous access should be 401, got ${anon.status}`);
  });

  t("artifacts", "botctl: guide, list, and the safety checks", async () => {
    const bot = await doitall();
    const g = H.botctl(bot.id, "artifact", "guide", "dashboard");
    if (g.code !== 0 || !/As of/.test(g.out) || !/sortable table/.test(g.out)) throw new Error(`guide failed: ${g.out.slice(0, 200)}`);
    if (!/artifact/.test(H.botctl(bot.id, "help").out)) throw new Error("botctl help doesn't list artifact commands");
    const l = H.botctl(bot.id, "artifact", "list");
    if (l.code !== 0 || !/E2E practice dashboard/.test(l.out)) throw new Error(`list failed: ${l.out}`);
    const out = H.botctl(bot.id, "artifact", "publish", "--file", "/etc/passwd", "--title", "x");
    if (out.code === 0 || !/outside|secrets|not found/i.test(out.out)) throw new Error(`a file outside the working folder must be refused: ${out.out}`);
    // Inside the workspace, through the fake Claude: wrong type of file, too big, secret.
    await H.sendViaApi(bot.id, `!sh printf 'MZ' > tool-e2e.exe; botctl artifact publish --file tool-e2e.exe --title Bad; head -c 5300000 /dev/zero | tr '\\0' 'a' > big-e2e.html; botctl artifact publish --file big-e2e.html --title Big; echo KEY=1 > .env; botctl artifact publish --file .env --title Secret; rm -f tool-e2e.exe big-e2e.html .env`);
    const reply = await H.waitFor(async () => (await H.messages(bot.id)).find((m) => m.role === "bot" && /over 5 MB/.test(m.text)), { timeout: 40000, what: "the Bot's report of the checks" });
    if (!/html, svg, md, png/.test(reply.text)) throw new Error("the wrong file type should be refused with the list of formats");
    if (!/secrets/.test(reply.text)) throw new Error("a secret file should be refused");
    if (await findArt("Bad") || await findArt("Big") || await findArt("Secret")) throw new Error("a refused file must not create an artifact");
  });

  // Each sample is published, opened on the Review page, and photographed from the raw URL.
  const SAMPLES = [
    ["landing-coaching.html", "Coaching landing page", "landing-page", "sample-landing"],
    ["kanban-relaunch.html", "Website relaunch board", "kanban", "sample-kanban"],
    ["logo-options.svg", "Logo options", "logo", "sample-logo"],
    ["dashboard-practice.html", "Sample practice dashboard", "dashboard", "sample-dashboard"],
  ];
  t("artifacts", "The sample artifacts publish and render (landing page, board, logo, dashboard)", async (ctx) => {
    const bot = await doitall();
    for (const size of ["desktop", "phone"]) {
      const page = await ctx.newPage(size);
      await H.openApp(page);
      for (const [file, title, type, shotName] of SAMPLES) {
        let art = await findArt(title);
        if (!art) {
          await H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });
          await publish(bot, file, title, type, "Sample for the design review");
          art = await waitArt(title);
        }
        await page.goto(`${H.BASE}/api/artifacts/${art.id}/v/1`, { waitUntil: "load" });
        await H.sleep(1500); // CDN scripts, fonts, charts
        const n = await page.evaluate(() => document.body.innerText.trim().length + document.querySelectorAll("svg, img, canvas").length);
        if (n < 1) throw new Error(`${title} rendered empty`);
        await page.screenshot({ path: path.join(H.shotDir, `${shotName}-${size}.png`), fullPage: true });
      }
      // The same sample in the Review page.
      await H.openApp(page, `view=review&a=${(await findArt("Logo options")).id}`);
      await page.waitForSelector("#rv-iframe", { timeout: 10000 });
      await H.sleep(800);
      await H.shot(page, "review-09-logo-in-review");
    }
  });

  t("artifacts", "Markdown artifacts show as a page", async (ctx) => {
    const bot = await doitall();
    await H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });
    await H.sendViaApi(bot.id, `!sh printf '# Plan for Q1\\n\\n- **Goal:** more booked calls\\n- Review in <script>alert(1)</script> January\\n' > plan-e2e.md; botctl artifact publish --file plan-e2e.md --title "E2E markdown plan" --type document; rm -f plan-e2e.md`);
    const art = await waitArt("E2E markdown plan");
    const res = await fetch(`${H.BASE}/api/artifacts/${art.id}/v/1`, { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    const html = await res.text();
    if (!/text\/html/.test(res.headers.get("content-type")) || /<script>alert\(1\)<\/script>/.test(html)) throw new Error("markdown must be wrapped and escaped");
    const page = await ctx.newPage("desktop");
    await page.goto(`${H.BASE}/api/artifacts/${art.id}/v/1`, { waitUntil: "load" });
    await H.waitFor(async () => /Plan for Q1/.test(await page.innerText("body")), { what: "the markdown text" });
  });
  // Wireframe stage: approving it tells the Bot to build the polished version.
  t("artifacts", "Wireframe first, then the polished version as a new version", async (ctx) => {
    const bot = await doitall();
    const title = "E2E wireframe landing page";
    await H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });
    await H.sendViaApi(bot.id, `!sh botctl artifact template wireframe --out wf-e2e-${Date.now()}.html >/dev/null; f=$(ls -t wf-e2e-*.html | head -1); botctl artifact publish --file $f --title "${title}" --type landing-page --stage wireframe --note "Layout only"`);
    const art = await waitArt(title);
    if (art.stage !== "wireframe") throw new Error("the artifact should be a wireframe");
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${art.id}`);
    await page.locator(".rv-wire").first().waitFor({ timeout: 10000 });
    await H.shot(page, "review-10-wireframe");
    await page.getByRole("button", { name: "Approve", exact: true }).click();
    await H.waitFor(async () => (await H.messages(bot.id)).some((m) => m.role === "user" && m.text.startsWith("You approved the layout of") && !/--stage|botctl/.test(m.text)), { what: "a plain card for the approved layout" });
    // The Bot (the fake one echoes its prompt) is told to build the polished version.
    await H.waitFor(async () => (await H.messages(bot.id)).some((m) => m.role === "bot" && m.text.includes("approved the wireframe") && m.text.includes(`--id ${art.id} --stage final`)), { what: "the Bot to be told to build the polished version" });
    await H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });
    await H.sendViaApi(bot.id, `!sh cp ${path.join(EX, "landing-coaching.html")} ./final-e2e.html && botctl artifact publish --id ${art.id} --file ./final-e2e.html --stage final --note "Polished"`);
    const v2 = await waitArt(title, (a) => a.currentVersion === 2);
    if (v2.stage !== "final" || v2.status !== "pending") throw new Error("v2 should be a pending final version");
    const full = (await H.api("GET", `/api/artifacts/${art.id}`)).body;
    if (full.versions[0].stage !== "wireframe" || full.versions[1].stage !== "final") throw new Error("stages are kept per version");
  });

  // The design kit loads inside the sandboxed frame (an empty origin), and needs no login.
  t("artifacts", "The /kit files load without a login, and inside the sandboxed preview", async (ctx) => {
    for (const f of ["tailwind-3.4.17.js", "chart-4.4.1.umd.min.js", "lucide-0.468.0.min.js", "inter-latin-variable.woff2", "inter.css"]) {
      const r = await fetch(`${H.BASE}/kit/${f}`);
      if (r.status !== 200) throw new Error(`/kit/${f} gave ${r.status} without a login`);
      if (!/max-age=31536000/.test(r.headers.get("cache-control") || "")) throw new Error(`/kit/${f} has no long cache`);
    }
    if ((await fetch(`${H.BASE}/kit/../../etc/passwd`, { redirect: "manual" })).status === 200 || (await fetch(`${H.BASE}/kit/nope.js`)).status !== 404) throw new Error("only listed kit files may be served");
    const art = await findArt("Sample practice dashboard") || await findArt("E2E practice dashboard desktop");
    if (!art) H.skip("no dashboard artifact yet");
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${art.id}`);
    const frame = await H.waitFor(() => frameOf(page), { what: "the preview frame" });
    await frame.waitForFunction(() => window.tailwind && window.Chart, null, { timeout: 15000 }).catch(() => { throw new Error("kit scripts did not load in the sandboxed frame"); });
    const font = await frame.evaluate(async () => { await document.fonts.load("16px Inter"); return document.fonts.check("16px Inter"); });
    if (!font) throw new Error("the Inter font from /kit did not load in the sandboxed frame");
  });

  // A preview picture: the Bot sends a screenshot with the page; other pages get it through MB.review.
  t("artifacts", "A preview picture shows through MB.review, and Review is not in the menu", async (ctx) => {
    const bot = await doitall();
    const title = "E2E preview dashboard";
    const page = await ctx.newPage("desktop");
    await H.openApp(page);
    // A small real PNG made with a Playwright screenshot.
    // Made in a separate blank page, so the app's live timers don't run against a replaced document.
    const scratch = await page.context().newPage();
    await scratch.setContent('<body style="margin:0;background:#2f72e4;color:#fff;font:24px sans-serif;width:240px;height:150px">Preview</body>');
    const png = (await scratch.screenshot({ clip: { x: 0, y: 0, width: 240, height: 150 } })).toString("base64");
    await scratch.close();
    await H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });
    const local = `e2e-prev-${Date.now()}`;
    await H.sendViaApi(bot.id, `!sh printf %s '${png}' | base64 -d > ${local}.png; cp "${path.join(EX, "dashboard-practice.html")}" ./${local}.html && botctl artifact publish --file ./${local}.html --preview ./${local}.png --title "${title}" --type dashboard --note "With a picture"`);
    const art = await waitArt(title);
    if (art.preview !== true || art.thumb !== `/api/artifacts/${art.id}/v/1/preview`) throw new Error(`the list should say there is a preview: ${JSON.stringify([art.preview, art.thumb])}`);
    await H.waitFor(() => page.evaluate((id) => MB.review.recent().some((a) => a.id === id), art.id), { what: "MB.review.recent to list it" });
    const info = await page.evaluate(async (id) => {
      const thumb = MB.review.thumb(id);
      const r = MB.review.recent(100).find((a) => a.id === id);
      const img = await new Promise((res) => { const i = new Image(); i.onload = () => res([i.naturalWidth, i.naturalHeight]); i.onerror = () => res(null); i.src = thumb; });
      return { thumb, r, img, none: MB.review.thumb(99999999) };
    }, art.id);
    if (info.thumb !== art.thumb) throw new Error(`thumb() should return the preview URL, got ${info.thumb}`);
    if (!info.img || info.img[0] !== 240) throw new Error(`the preview did not load as an image: ${JSON.stringify(info.img)}`);
    if (info.none !== null) throw new Error("thumb() of an unknown artifact should be null");
    if (info.r.title !== title || info.r.status !== "pending" || info.r.version !== 1 || info.r.botId !== bot.id || info.r.type !== "dashboard" || info.r.thumb !== art.thumb) throw new Error(`bad recent() row: ${JSON.stringify(info.r)}`);
    // The route: an image, user only.
    const res = await fetch(`${H.BASE}${art.thumb}`, { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    if (res.status !== 200 || res.headers.get("content-type") !== "image/png" || res.headers.get("x-content-type-options") !== "nosniff" || !/max-age=86400/.test(res.headers.get("cache-control") || "")) throw new Error("bad preview response headers");
    if ((await fetch(`${H.BASE}${art.thumb}`, { headers: { Authorization: `Bearer ${TOKEN}` } })).status !== 403) throw new Error("a Bot must not read previews");
    // An artifact without a preview has no thumb (the HTML file isn't an image); an image artifact uses its own file.
    const other = ((await H.api("GET", "/api/artifacts")).body || []).find((a) => /^E2E practice dashboard/.test(a.title));
    if (other && (other.preview !== false || other.thumb !== null || (await page.evaluate((id) => MB.review.thumb(id), other.id)) !== null)) throw new Error("no preview means no thumb for html");
    // open() shows the detail page.
    await page.evaluate((id) => MB.review.open(id), art.id);
    await page.waitForSelector("#rv-iframe", { timeout: 10000 });
    if (!/E2E preview dashboard/.test(await page.locator("#rv-head").innerText())) throw new Error("open() should show that artifact");
    if (await page.locator('#mb-nav [data-view="review"]').count()) throw new Error("Review must not be in the menu");
    // The deep link still works, and so does the gallery URL.
    await H.openApp(page, "view=review");
    await page.locator(".rv-item", { hasText: title }).waitFor({ timeout: 10000 });
  });

  // ---- Delete, Undo and the Trash ----
  const BASIC = "Basic " + Buffer.from("x:dev").toString("base64");
  const upload = async (bot, name) => {
    const r = await fetch(`${H.BASE}/api/bots/${bot.id}/files`, { method: "POST", headers: { Authorization: BASIC, "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body: "e2e file for the trash test" });
    if (r.status !== 201) throw new Error(`upload gave ${r.status}`);
    return r.json();
  };
  const libFiles = async (q = "") => (await H.api("GET", `/api/files${q}`)).body;
  const idle = (bot) => H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" });

  // Grid tiles keep Delete in a small menu; list rows show the trash icon.
  const pressDelete = async (row) => {
    // A tile's actions open in the shared menu; a list row has its own Delete button.
    const more = row.locator("[data-tile-menu]");
    if (await more.count()) { await more.click(); await row.page().locator(".k-pop .k-mi", { hasText: "Delete" }).click(); }
    else await row.locator("[data-del]").click();
  };

  for (const size of ["desktop", "phone"]) {
    t("artifacts", `Library: delete a file with a confirm, Undo, then restore from the Trash (${size})`, async (ctx) => {
      const bot = await doitall();
      const name = `e2e-trash-${size}.txt`;
      const f = await upload(bot, name);
      await idle(bot);
      const page = await ctx.newPage(size);
      await H.openApp(page, "view=library");
      const row = page.locator("[data-file]", { hasText: name });
      await row.waitFor({ timeout: 10000 });
      // Confirm first; Cancel keeps it.
      // In the list the question opens in the row; in the grid a card is too small for it, so it opens as a dialog.
      const ask = async () => {
        await pressDelete(row);
        return Promise.race([
          page.locator(".mbf-confirm", { hasText: `Delete ${name}?` }).waitFor({ timeout: 5000 }).then(() => false),
          page.getByRole("dialog").filter({ hasText: `Delete ${name}?` }).waitFor({ timeout: 5000 }).then(() => true),
        ]);
      };
      const answer = (dlg, yes) => (dlg ? page.getByRole("dialog").getByRole("button", { name: yes ? "Delete" : "Cancel", exact: true }) : page.locator(yes ? "[data-del-yes]" : "[data-del-no]")).click();
      let dlg = await ask();
      if ((await libFiles()).every((x) => x.id !== f.id)) throw new Error("nothing is deleted before the confirm");
      await H.shot(page, "trash-01-confirm");
      await answer(dlg, false);
      await row.waitFor({ timeout: 5000 });
      // Delete for real: the row goes, the toast offers Undo.
      dlg = await ask();
      await answer(dlg, true);
      await page.locator("[data-file]", { hasText: name }).waitFor({ state: "detached", timeout: 10000 });
      const toast = page.locator("#toast", { hasText: `Deleted ${name}` });
      await toast.locator("[data-undo]").waitFor({ timeout: 5000 });
      if ((await libFiles()).some((x) => x.id === f.id)) throw new Error("a deleted file must leave the list");
      if (!(await libFiles("?trash=1")).some((x) => x.id === f.id)) throw new Error("a deleted file must be in the Trash");
      if ((await H.api("GET", `/api/files/${f.id}`)).status !== 404) throw new Error("a deleted file must not download");
      await H.sleep(500);
      await H.shot(page, "trash-02-undo-toast");
      // Undo brings it back.
      await toast.locator("[data-undo]").click();
      await page.locator("[data-file]", { hasText: name }).waitFor({ timeout: 10000 });
      if (!(await libFiles()).some((x) => x.id === f.id)) throw new Error("Undo must bring the file back");
      // Delete again, then restore from the Trash.
      await answer(await ask(), true);
      await page.locator("[data-file]", { hasText: name }).waitFor({ state: "detached", timeout: 10000 });
      await page.locator("[data-trash]").click();
      const trow = page.locator(".mbf-trash-row", { hasText: name });
      await trow.waitFor({ timeout: 10000 });
      if (!/Gone for good/.test(await trow.innerText())) throw new Error("the Trash must say when it is gone for good");
      await H.sleep(500);
      await H.shot(page, "trash-03-trash-list");
      await trow.locator("[data-restore]").click();
      await page.locator(".mbf-trash-row", { hasText: name }).waitFor({ state: "detached", timeout: 10000 });
      if (!(await libFiles()).some((x) => x.id === f.id)) throw new Error("Restore must bring the file back");
      await page.locator("[data-back-lib]").click();
      await page.locator("[data-file]", { hasText: name }).waitFor({ timeout: 10000 });
    });

    t("artifacts", `Library: grid by default, an image tile shows its picture, the grid/list switch is remembered (${size})`, async (ctx) => {
      const bot = await doitall();
      const name = `e2e-pic-${size}.png`;
      const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==", "base64");
      const r = await fetch(`${H.BASE}/api/bots/${bot.id}/files`, { method: "POST", headers: { Authorization: BASIC, "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body: png });
      if (r.status !== 201) throw new Error(`upload gave ${r.status}`);
      const txt = `e2e-note-${size}.md`;
      const up = await fetch(`${H.BASE}/api/bots/${bot.id}/files`, { method: "POST", headers: { Authorization: BASIC, "X-Filename": encodeURIComponent(txt), "Content-Type": "application/octet-stream" }, body: "# Hello tile\nsecond line" });
      if (up.status !== 201) throw new Error(`upload gave ${up.status}`);
      const page = await ctx.newPage(size);
      await H.openApp(page, "view=library");
      await page.evaluate(() => { try { localStorage.removeItem("mb.library.layout"); } catch {} });
      await page.reload();
      const tile = page.locator(".mbf-tile", { hasText: name });
      await tile.waitFor({ timeout: 10000 });
      await H.waitFor(() => tile.locator("img").evaluate((i) => i.complete && i.naturalWidth > 0), { what: "the picture to load in its tile" });
      // Text previews load when their tile comes into view (lazy), so bring it there.
      await page.locator(".mbf-tile", { hasText: txt }).scrollIntoViewIfNeeded();
      await page.locator(".mbf-tile", { hasText: txt }).locator("pre").waitFor({ timeout: 10000 });
      await H.waitFor(async () => /Hello tile/.test(await page.locator(".mbf-tile", { hasText: txt }).locator("pre").innerText()), { what: "the text preview" });
      if ((await page.locator(".mbf-grid").count()) !== 1) throw new Error("the grid must be the default");
      await H.shot(page, "library-grid");
      await page.locator('[data-layout="list"]').click();
      await page.locator(".mbf-lib-row", { hasText: name }).waitFor({ timeout: 5000 });
      if (await page.locator(".mbf-tile").count()) throw new Error("list mode must not show tiles");
      await page.reload();
      await page.locator(".mbf-lib-row", { hasText: name }).waitFor({ timeout: 10000 });
      await H.shot(page, "library-list");
      await page.locator('[data-layout="grid"]').click();
      await page.locator(".mbf-tile", { hasText: name }).waitFor({ timeout: 5000 });
      // The head preview refuses non-text files.
      const files = (await libFiles()).filter((x) => x.name === name);
      if ((await H.api("GET", `/api/files/${files[0].id}?head=1`)).status !== 404) throw new Error("head=1 must be 404 for a picture");
    });
  }

  t("artifacts", "Review: delete from the page, the waiting item closes, Undo restores it", async (ctx) => {
    const bot = await doitall();
    const title = "E2E delete me";
    await idle(bot);
    await publish(bot, "dashboard-practice.html", title, "dashboard", "Something to delete");
    const art = await waitArt(title);
    await H.waitFor(async () => (await reviewItems(title)).length === 1, { what: "the waiting item" });
    await idle(bot);
    const before = (await H.messages(bot.id)).length;
    for (const size of ["desktop", "phone"]) {
      const page = await ctx.newPage(size);
      await H.openApp(page, `view=review&a=${art.id}`);
      await page.waitForSelector("#rv-iframe", { timeout: 10000 });
      // Delete is in the ⋯ menu of the top bar, and asks first in the app's own dialog.
      const askDelete = async () => {
        await page.locator("[data-rb-menu]").click();
        await page.locator(".k-pop .k-mi", { hasText: /^Delete/ }).click();
        await page.locator(".k-dialog", { hasText: `Delete ${title}?` }).waitFor({ timeout: 5000 });
      };
      await askDelete();
      if (!(await findArt(title))) throw new Error("nothing is deleted before the confirm");
      await H.shot(page, "trash-04-review-confirm");
      await page.locator(".k-dialog [data-a]", { hasText: "Cancel" }).click();
      await page.locator(".k-dialog").waitFor({ state: "detached", timeout: 5000 });
      if (!(await findArt(title))) throw new Error("Cancel must not delete");
      await askDelete();
      await page.locator(".k-dialog [data-a]", { hasText: /^Delete$/ }).click();
      await H.waitFor(() => page.evaluate(() => location.hash.startsWith("#view=make")), { what: "to land on Boards" });
      const toast = page.locator("#toast", { hasText: `Deleted ${title}` });
      await toast.locator("[data-undo]").waitFor({ timeout: 5000 });
      if (await findArt(title)) throw new Error("a deleted artifact must leave the list");
      await H.waitFor(async () => (await reviewItems(title)).length === 0, { what: "the waiting item to close" });
      if (await page.evaluate((id) => MB.review.recent(500).some((a) => a.id === id), art.id)) throw new Error("MB.review.recent must not list a deleted artifact");
      if ((await H.api("GET", `/api/artifacts/${art.id}/v/1`)).status !== 404) throw new Error("a deleted artifact must not be served");
      if ((await H.api("POST", `/api/artifacts/${art.id}/decide`, { version: 1, decision: "approve" })).status !== 409) throw new Error("deciding a deleted artifact should be refused");
      if ((await H.messages(bot.id)).length !== before) throw new Error("the Bot must not be told about a delete");
      await H.sleep(500);
      await H.shot(page, "trash-05-review-deleted-toast");
      // The Trash lists it; Undo brings it back and re-opens the waiting item.
      await toast.locator("[data-undo]").click();
      await waitArt(title);
      await H.waitFor(async () => (await reviewItems(title)).length === 1, { what: "the waiting item to come back" });
      // Second time round: delete by API, restore from the Trash page.
      await H.api("DELETE", `/api/artifacts/${art.id}`);
      await H.openApp(page, "view=library");
      await page.locator("[data-trash]").click();
      const trow = page.locator(".mbf-trash-row", { hasText: title });
      await trow.waitFor({ timeout: 10000 });
      await trow.locator("[data-restore]").click();
      await waitArt(title);
      await H.waitFor(async () => (await reviewItems(title)).length === 1, { what: "the waiting item after restore" });
    }
  });

  t("artifacts", "A Bot cannot delete or restore files or review items", async () => {
    const bot = await doitall();
    const f = await upload(bot, "e2e-bot-cannot-delete.txt");
    const art = ((await H.api("GET", "/api/artifacts")).body || [])[0];
    const hdr = { Authorization: `Bearer ${TOKEN}` };
    const calls = [["DELETE", `/api/files/${f.id}`], ["POST", `/api/files/${f.id}/restore`]];
    if (art) calls.push(["DELETE", `/api/artifacts/${art.id}`], ["POST", `/api/artifacts/${art.id}/restore`]);
    for (const [m, p] of calls) {
      const r = await fetch(H.BASE + p, { method: m, headers: hdr });
      if (r.status !== 403) throw new Error(`${m} ${p} should be 403 for a Bot, got ${r.status}`);
    }
    if (!(await libFiles()).some((x) => x.id === f.id)) throw new Error("the Bot's call deleted something");
  });

  // A3: a Bot hands in files for review (botctl hand-in); the API shows them as results to review.
  t("artifacts", "botctl hand-in: a .md and a .docx wait for review with kind, state and measured facts", async () => {
    const bot = await doitall();
    const stamp = Date.now();
    const md = `e2e-handin-${stamp}.md`, docx = `e2e-handin-${stamp}.docx`;
    await H.sendViaApi(bot.id, `!sh printf '# Plan\\nthree words here [a](https://example.test)\\n' > ./${md} && botctl hand-in ./${md} --title "E2E hand-in md ${stamp}" --note "A short plan"`);
    await H.sendViaApi(bot.id, `!sh printf 'PK\\003\\004 not really a zip' > ./${docx} && botctl hand-in ./${docx} --title "E2E hand-in docx ${stamp}"`);
    const m = await waitArt(`E2E hand-in md ${stamp}`);
    const d = await waitArt(`E2E hand-in docx ${stamp}`);
    for (const a of [m, d]) {
      if (a.kind !== "file" || a.state !== "review" || a.status !== "pending") throw new Error(`expected a file in review, got ${JSON.stringify(a)}`);
      if (a.version !== 1 || a.versions !== 1 || a.openComments !== 0) throw new Error("version fields are wrong");
    }
    const texts = (a) => a.checked.map((c) => c.text);
    if (!m.checked.every((c) => c.ok) || !texts(m).includes("opens fine") || !texts(m).includes("1 link") || !texts(m).some((x) => /words$/.test(x))) throw new Error(`bad md facts: ${JSON.stringify(m.checked)}`);
    if (!texts(d).includes("opens fine") || texts(d).some((x) => /Plan|zip|words/.test(x))) throw new Error(`bad docx facts: ${JSON.stringify(d.checked)}`);
    const rev = (await H.api("GET", "/api/artifacts?kind=file&state=review&order=oldest")).body;
    if (!rev.some((a) => a.id === m.id) || !rev.some((a) => a.id === d.id)) throw new Error("the filter did not list the hand-ins");
    if (rev.findIndex((a) => a.id === m.id) > rev.findIndex((a) => a.id === d.id)) throw new Error("order=oldest should put the first hand-in first");
    // The .docx only downloads.
    const raw = await fetch(H.BASE + `/api/artifacts/${d.id}/v/1`, { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    if (!/^attachment/.test(raw.headers.get("content-disposition") || "")) throw new Error("a .docx must be sent as an attachment");
  });

  // ---- A3: the Library's "To review" row and the review of files, one after another (spec 0.20) ----
  const art = async (id) => (await H.api("GET", `/api/artifacts/${id}`)).body;
  const comments = async (id) => (await H.api("GET", `/api/artifacts/${id}/comments`)).body || [];
  const botIdle = (bot) => H.waitFor(async () => !(await H.api("GET", "/api/state")).body.bots.find((b) => b.id === bot.id)?.working, { timeout: 30000, what: "the Bot to be idle" }).catch(() => {});
  const PNG1 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
  const SHOTS = process.env.E2E_LIBRARY_SHOTS || "";
  const lshot = async (page, name) => { if (SHOTS) { try { require("fs").mkdirSync(SHOTS, { recursive: true }); await page.screenshot({ path: path.join(SHOTS, `${name}-${page.size}.png`) }); } catch (e) { console.error(`  (shot failed: ${e.message})`); } } };
  const setDelays = (note, undo) => H.api("PUT", "/api/settings", { artifact_note_delay_ms: note == null ? null : String(note), artifact_undo_ms: undo == null ? null : String(undo) });
  const fileResults = async (state) => ((await H.api("GET", `/api/artifacts?kind=file${state ? `&state=${state}` : ""}&order=oldest`)).body || []);
  // Nothing from earlier checks may wait in the row: they are put in the Trash (the Bot is not told).
  async function clearWaiting() { for (const a of await fileResults("review")) await H.api("DELETE", `/api/artifacts/${a.id}`); }
  async function handIn(bot, stamp, name, make, title) {
    await H.sendViaApi(bot.id, `!sh ${make} ./${name} && botctl hand-in ./${name} --title "${title}" --note "Note ZZ-BOT-CLAIM ${stamp}"`);
    return waitArt(title);
  }
  const markdownMake = (stamp) => `printf '# Review plan ${stamp}\\n\\nLine one has **bold** words.\\n\\n- item a\\n- item b\\n\\nLine two with [a link](https://example.test).\\n' >`;
  // A Markdown file is an editable Doc (no Approve, Comment or Reject), so the checks of those buttons hand in plain text.
  const textMake = (stamp) => `printf 'Review plan ${stamp}\\n\\nLine one has some words.\\n\\nLine two has a few more words.\\n' >`;
  const TEXT_PAGE = "#rv-doc .rv-pre";
  const msgsAbout = async (bot, title) => (await H.messages(bot.id)).filter((m) => m.role === "user" && m.text.includes(title) && /You approved|You asked for changes|You said no/.test(m.text));
  const noSideways = (p) => p.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1 && document.body.scrollWidth <= innerWidth + 1);
  async function three(bot, stamp) {
    const t = [`E2E review md ${stamp}`, `E2E review png ${stamp}`, `E2E review zip ${stamp}`];
    const out = [];
    out.push(await handIn(bot, stamp, `e2e-r-${stamp}.md`, markdownMake(stamp), t[0]));
    out.push(await handIn(bot, stamp, `e2e-r-${stamp}.png`, `printf '%s' ${PNG1} | base64 -d >`, t[1]));
    out.push(await handIn(bot, stamp, `e2e-r-${stamp}.zip`, `printf 'PK\\003\\004 not really a zip' >`, t[2]));
    return { titles: t, arts: out };
  }

  t("artifacts", "Library review: To review · 3, reviewed with keys only (A, H with a comment, X), ends on All reviewed (laptop)", async (ctx) => {
    const page = await ctx.newPage("laptop");
    const bot = await doitall();
    const stamp = Date.now();
    await clearWaiting();
    await setDelays(2500, 20000);
    try {
      const { titles, arts } = await three(bot, stamp);
      const before = await Promise.all(arts.map((a) => msgsAbout(bot, a.title)));
      await H.openApp(page, "view=library");
      await page.locator(".mbf-review .mbf-rtitle", { hasText: "To review · 3" }).waitFor({ timeout: 15000 });
      const names = await page.locator(".mbf-review .mbf-tile-name").allInnerTexts();
      if (JSON.stringify(names) !== JSON.stringify(titles)) throw new Error(`the row should list the oldest first: ${names.join(" | ")}`);
      // Every tile of a result has its state mark (amber dot); the filters row has To review, Approved, All, and the sprint filter says "sprint".
      if ((await page.locator('.mbf-review .mbf-state.review').count()) !== 3) throw new Error("each waiting tile needs the amber mark");
      const filters = (await page.locator(".mbf-states button").allInnerTexts()).map((x) => x.replace(/\s+\d+$/, "").trim());
      if (JSON.stringify(filters.slice(0, 3)) !== JSON.stringify(["To review", "Approved", "All"]) || filters.length > 4) throw new Error(`filters are ${filters.join(", ")}`);
      await lshot(page, "library-01-to-review");
      // The same list as the one MB.review gives to other pages.
      const q = await page.evaluate(() => MB.review.queue().map((f) => f.title));
      if (JSON.stringify(q) !== JSON.stringify(titles)) throw new Error("the row and MB.review.queue() must be the same list");

      // Open the first one: "1 of 3", the Checked line is only what the server measured.
      await page.locator(".mbf-review .mbf-tile-name").first().click();
      await page.locator("#rv-doc h1").waitFor({ timeout: 10000 });
      if (!/^1 of 3$/.test((await page.locator(".rv-qpos").innerText()).trim())) throw new Error("the header should say 1 of 3");
      if ((await page.locator("#rv-tools .rv-tb").allInnerTexts()).map((x) => x.trim()).join("|") !== "Comment|Approve|Ask for changes|Reject") throw new Error("the four buttons are wrong");
      if (!(await page.locator(".rv-keys.s-hint").count())) throw new Error("the keys hint should show once");
      const summary = (await page.locator("#rv-checked .rv-chdet summary").innerText()).toLowerCase();
      if (!/checked\s+opens fine/.test(summary)) throw new Error(`Checked should say only "opens fine" until opened: ${summary}`);
      await page.locator("#rv-checked .rv-chdet summary").click();
      const facts = (await page.locator("#rv-checked .rv-chmore .rv-fact").allInnerTexts()).map((x) => x.trim().toLowerCase());
      const server = (await art(arts[0].id)).versions[0].checked.map((c) => String(c.text).toLowerCase());
      if (JSON.stringify(facts) !== JSON.stringify(server)) throw new Error(`Checked must show the server's facts only: ${facts.join(" | ")} vs ${server.join(" | ")}`);
      const checkedText = await page.locator("#rv-checked .rv-chdet").innerText();
      if (/ZZ-BOT-CLAIM|Review plan/.test(checkedText)) throw new Error("text from the Bot or the file is shown as a measured fact");
      const note = await page.locator("#rv-checked .rv-bnote").innerText();
      if (!/ZZ-BOT-CLAIM/.test(note) || !/note/i.test(note)) throw new Error("the Bot's note should show beside Checked, marked as the Bot's");
      if (!/Line one has/.test(await page.locator("#rv-doc").innerText())) throw new Error("the .md should show as a page");
      await lshot(page, "library-03-review-md");

      // Keys only: A approves, and the next file slides in.
      await page.keyboard.press("a");
      await page.locator(".rv-qpos", { hasText: "2 of 3" }).waitFor({ timeout: 10000 });
      if (!(await page.locator("#toast [data-undo]").count())) throw new Error("an Undo toast should follow a verdict");
      await page.locator(".rv-img").waitFor({ timeout: 5000 });
      // H opens its one box; type the comment; Enter sends.
      await page.keyboard.press("h");
      await page.locator("#rv-asktext").waitFor({ timeout: 5000 });
      await page.keyboard.type("Make it bigger");
      await page.keyboard.press("Enter");
      await page.locator(".rv-qpos", { hasText: "3 of 3" }).waitFor({ timeout: 10000 });
      // The .docx is a card with Open and Download, never a blank frame, and takes a verdict.
      await page.locator(".rv-filecard").waitFor({ timeout: 5000 });
      const btns = (await page.locator(".rv-filecard .mb-btn").allInnerTexts()).map((x) => x.trim());
      if (btns.join("|") !== "Open|Download") throw new Error(`the card should offer Open and Download: ${btns.join("|")}`);
      if ((await page.locator(".rv-filecard [data-export]").count()) !== 0) throw new Error("a .zip has no conversions, so no Download as…");
      await lshot(page, "library-04-docx-card");
      await page.keyboard.press("x");
      await page.locator("#rv-asktext").waitFor({ timeout: 5000 });
      await page.keyboard.press("Enter"); // the reason is optional
      await page.locator(".rv-done h2", { hasText: "All reviewed" }).waitFor({ timeout: 10000 });
      await lshot(page, "library-05-all-reviewed");

      const states = await Promise.all(arts.map(async (a) => (await art(a.id)).state));
      if (states.join(",") !== "approved,changes,rejected") throw new Error(`verdicts are ${states.join(",")}`);
      const ch = (await comments(arts[1].id));
      void ch;
      // The Library behind has no amber row, and the three show their marks.
      await page.locator(".rv-done [data-back]").click();
      await page.locator(".mbf-lib").waitFor({ timeout: 10000 });
      await H.waitFor(async () => (await page.locator(".mbf-review").count()) === 0, { what: "the amber row to go" });
      // At most one note per file reaches the Bot, after the hold.
      await H.sleep(5500);
      for (const [i, a] of arts.entries()) {
        const n = (await msgsAbout(bot, a.title)).length - before[i].length;
        if (n > 1) throw new Error(`${a.title}: ${n} notes reached the Bot`);
      }
      const asked = await msgsAbout(bot, arts[1].title);
      if (!asked.some((m) => /Make it bigger/.test(m.text))) throw new Error("the change request should reach the Bot after the hold");
    } finally { await setDelays(null, null); await clearWaiting(); await botIdle(bot); }
  });

  t("artifacts", "Library review: Undo within the window takes the verdict back and nothing reaches the Bot", async (ctx) => {
    const page = await ctx.newPage("laptop");
    const bot = await doitall();
    const stamp = Date.now() + 1;
    await clearWaiting();
    await setDelays(4000, 20000);
    try {
      const a = await handIn(bot, stamp, `e2e-u-${stamp}.txt`, textMake(stamp), `E2E undo text ${stamp}`);
      await H.openApp(page, `view=review&a=${a.id}`);
      await page.locator(TEXT_PAGE).waitFor({ timeout: 10000 });
      if (await page.locator(".rv-qpos").count()) throw new Error("a file opened alone has no \"1 of N\"");
      await page.keyboard.press("a");
      await H.waitFor(async () => (await art(a.id)).state === "approved", { what: "the verdict" });
      await page.locator("#toast [data-undo]").click();
      await H.waitFor(async () => (await art(a.id)).state === "review", { what: "Undo to put it back to review" });
      await H.sleep(5000);
      if ((await msgsAbout(bot, a.title)).length) throw new Error("an undone verdict must not reach the Bot");
      // Reject then Restore from the Rejected filter.
      await H.openApp(page, "view=library");
      await page.locator(".mbf-review .mbf-tile-name", { hasText: a.title }).click();
      await page.locator(TEXT_PAGE).waitFor({ timeout: 10000 });
      await page.keyboard.press("x");
      await page.keyboard.press("Enter");
      await H.waitFor(async () => (await art(a.id)).state === "rejected", { what: "the rejection" });
      await H.openApp(page, "view=library");
      await page.locator('.mbf-states button', { hasText: "Rejected" }).click();
      await page.locator(`.mbf-result [data-rrestore="${a.id}"]`).click();
      await H.waitFor(async () => (await art(a.id)).state === "review", { what: "Restore" });
    } finally { await setDelays(null, null); await clearWaiting(); await botIdle(bot); }
  });

  t("artifacts", "Library review: a file that cannot be shown (.zip) is a card with Open and Download, takes a whole-file comment, and pins on a text use page p1", async (ctx) => {
    const page = await ctx.newPage("laptop");
    const bot = await doitall();
    const stamp = Date.now() + 2;
    await clearWaiting();
    try {
      const d = await handIn(bot, stamp, `e2e-c-${stamp}.zip`, `printf 'PK\\003\\004 not really a zip' >`, `E2E card zip ${stamp}`);
      const m = await handIn(bot, stamp, `e2e-c-${stamp}.txt`, textMake(stamp), `E2E pin text ${stamp}`);
      await H.openApp(page, `view=review&a=${d.id}`);
      await page.locator(".rv-filecard").waitFor({ timeout: 10000 });
      const hrefs = await page.locator(".rv-filecard .mb-btn").evaluateAll((l) => l.map((a) => a.getAttribute("href")));
      if (!hrefs.every((h) => /\/api\/artifacts\/\d+\/v\/1/.test(h))) throw new Error(`Open/Download links are wrong: ${hrefs}`);
      if ((await page.locator(".rv-filecard [data-export]").count()) !== 0) throw new Error("a .zip card has no conversions, so no Download as…");
      await page.keyboard.press("c");
      await page.locator("[data-cwhole]").click();
      await page.fill("#rv-pintext", "Check the second table");
      await page.click("[data-pok]");
      await page.locator("[data-csend]", { hasText: "Send 1 comment" }).click();
      await H.waitFor(async () => (await comments(d.id)).length === 1, { what: "the whole-file comment" });
      const [c] = await comments(d.id);
      if (c.x !== null || c.y !== null || c.view !== "p1") throw new Error(`a whole-file comment is x/y null on p1: ${JSON.stringify(c)}`);
      // Sending ends comment mode in the page a moment after the server has the comment. Wait for that, then start it again, so Esc is tested the same way every time.
      await page.locator("[data-csend]").waitFor({ state: "detached", timeout: 5000 });
      await page.keyboard.press("c");
      await page.locator('[data-cmt][aria-pressed="true"]').waitFor({ timeout: 5000 });
      await page.keyboard.press("Escape"); // leaves comment mode first
      if (!/view=review/.test(page.url())) throw new Error("Esc should first leave comment mode");
      // A pin on a page of plain text.
      await H.openApp(page, `view=review&a=${m.id}`);
      await page.locator(TEXT_PAGE).waitFor({ timeout: 10000 });
      await page.click("[data-cmt]");
      const box = await page.locator("#rv-pins").boundingBox();
      await page.locator("#rv-pins").click({ position: { x: box.width * 0.4, y: Math.min(box.height * 0.3, 300) } });
      await page.fill("#rv-pintext", "Say it shorter");
      await page.click("[data-pok]");
      await page.click("[data-csend]");
      await H.waitFor(async () => (await comments(m.id)).length === 1, { what: "the pin" });
      const [pc] = await comments(m.id);
      if (pc.view !== "p1" || pc.x == null) throw new Error(`a pin on a text is on page p1: ${JSON.stringify(pc)}`);
      await page.locator(`.rv-pin[data-pin="c${pc.id}"]`).click();
      await lshot(page, "library-02-pin-md");
      await page.keyboard.press("Escape");
      await page.keyboard.press("Escape");
      await page.waitForFunction(() => location.hash === "#view=library", null, { timeout: 5000 });
    } finally { await clearWaiting(); await botIdle(bot); }
  });

  // ---- Voice typing on the review comment boxes (a fake SpeechRecognition stands in for the microphone) ----
  const FAKE_SR = `(() => {
    window.__srLive = new Set();
    window.__srStay = false;
    window.SpeechRecognition = class {
      start() {
        window.__srLive.add(this);
        setTimeout(() => {
          this.onresult && this.onresult({ resultIndex: 0, results: [Object.assign([{ transcript: "hello from the mic" }], { isFinal: true })] });
          if (!window.__srStay) { window.__srLive.delete(this); this.onend && this.onend(); }
        }, 30);
      }
      stop() { window.__srLive.delete(this); setTimeout(() => this.onend && this.onend(), 5); }
      abort() { this.stop(); }
    };
    window.webkitSpeechRecognition = window.SpeechRecognition;
  })();`;
  const NO_SR = `Object.defineProperty(window, "SpeechRecognition", { value: undefined, configurable: true }); Object.defineProperty(window, "webkitSpeechRecognition", { value: undefined, configurable: true });`;
  for (const size of ["laptop", "phone"]) {
    t("artifacts", `Voice typing on the review boxes: pin box, Ask for changes box, one mic at a time, hidden without speech, composer unchanged (${size})`, async (ctx) => {
      const page = await ctx.newPage(size);
      const bot = await doitall();
      const stamp = Date.now() + (size === "phone" ? 21 : 20);
      const minSize = size === "phone" ? 36 : 24;
      await clearWaiting();
      try {
        const m = await handIn(bot, stamp, `e2e-mic-${stamp}.txt`, textMake(stamp), `E2E mic text ${stamp}`);
        await page.addInitScript(FAKE_SR);
        await H.openApp(page, `view=review&a=${m.id}`);
        await page.locator(TEXT_PAGE).waitFor({ timeout: 10000 });
        const sized = async (mic, what) => {
          const b = await mic.boundingBox();
          if (!b || b.width < minSize - 0.5 || b.height < minSize - 0.5) throw new Error(`${what}: the mic is ${b && b.width}x${b && b.height}, it must be at least ${minSize}`);
          if ((await mic.getAttribute("aria-label")) !== "Voice typing" || (await mic.getAttribute("aria-pressed")) !== "false") throw new Error(`${what}: the mic needs aria-label "Voice typing" and aria-pressed false`);
        };
        // A pin box: the mic is inside the bubble, takes words at the end of what is there, and keeps the bubble open.
        await page.click("[data-cmt]");
        const box = await page.locator("#rv-pins").boundingBox();
        await page.locator("#rv-pins").click({ position: { x: box.width * 0.4, y: Math.min(box.height * 0.3, 300) } });
        const pinText = page.locator("#rv-pintext");
        await pinText.waitFor({ timeout: 5000 });
        const pinMic = page.locator(".rv-pbub .mb-mic");
        await pinMic.waitFor({ timeout: 5000 });
        await sized(pinMic, "pin box");
        await pinText.fill("Start");
        await pinMic.click();
        await H.waitFor(async () => (await pinText.inputValue()) === "Start hello from the mic", { what: "the words in the pin box" });
        await H.waitFor(async () => (await pinMic.getAttribute("aria-pressed")) === "false", { what: "the mic to stop" });
        if (!(await pinText.isVisible())) throw new Error("pressing the mic closed the pin box");
        await page.click("[data-pok]");
        await page.locator("[data-csend]", { hasText: "Send 1 comment" }).click();
        await H.waitFor(async () => (await comments(m.id)).some((c) => c.text === "Start hello from the mic"), { what: "the spoken comment to be saved" });
        // The Ask for changes box: the mic is there, and keys A/C/H/X are ignored while it has focus.
        await page.locator('#rv-tools [data-act="changes"], #rv-bar [data-act="changes"], [data-act="changes"]').first().click();
        const ask = page.locator("#rv-asktext");
        await ask.waitFor({ timeout: 5000 });
        const askMic = page.locator(".rv-askbox .mb-mic");
        await askMic.waitFor({ timeout: 5000 });
        await sized(askMic, "Ask for changes box");
        await askMic.focus();
        await page.keyboard.press("a");
        await page.keyboard.press("x");
        await H.sleep(400);
        if ((await art(m.id)).state !== "review") throw new Error("a key pressed on the mic acted as a shortcut");
        if (!(await ask.isVisible())) throw new Error("a key pressed on the mic changed the screen");
        await askMic.click();
        await H.waitFor(async () => (await ask.inputValue()) === "hello from the mic", { what: "the words in the Ask for changes box" });
        // Only one mic listens at a time; a box that leaves the page stops its mic.
        await page.evaluate(() => {
          window.__srStay = true;
          const d = document.createElement("div");
          d.id = "mic-probe";
          d.innerHTML = '<textarea data-mic id="mp1"></textarea><input data-mic id="mp2" type="text">';
          document.body.appendChild(d);
        });
        const m1 = page.locator("#mp1 ~ .mb-mic"), m2 = page.locator("#mp2 ~ .mb-mic");
        await m1.waitFor({ timeout: 5000 });
        await m2.waitFor({ timeout: 5000 });
        await m1.click();
        await H.waitFor(async () => (await m1.getAttribute("aria-pressed")) === "true", { what: "the first mic to listen" });
        await m2.click();
        await H.waitFor(async () => (await m2.getAttribute("aria-pressed")) === "true" && (await m1.getAttribute("aria-pressed")) === "false", { what: "the second mic to take over" });
        if ((await page.evaluate(() => window.__srLive.size)) !== 1) throw new Error("two mics are listening at once");
        await page.evaluate(() => document.getElementById("mic-probe").remove());
        await H.waitFor(async () => (await page.evaluate(() => window.__srLive.size)) === 0, { what: "the removed box to stop its mic" });
        await page.evaluate(() => { window.__srStay = false; });
        // The chat composer uses the same engine and still works.
        await H.openChat(page, bot.name);
        await page.locator("#input").fill("");
        await page.click(".composer-mic");
        await H.waitFor(async () => (await page.inputValue("#input")) === "hello from the mic", { what: "the words in the composer" });
        await H.waitFor(async () => (await page.getAttribute(".composer-mic", "aria-pressed")) === "false", { what: "the composer mic to stop" });
        // Without speech in the browser, no mic is drawn at all.
        const bare = await ctx.newPage(size);
        await bare.addInitScript(NO_SR);
        await H.openApp(bare, `view=review&a=${m.id}`);
        await bare.locator(TEXT_PAGE).waitFor({ timeout: 10000 });
        await bare.click("[data-cmt]");
        const b2 = await bare.locator("#rv-pins").boundingBox();
        await bare.locator("#rv-pins").click({ position: { x: b2.width * 0.75, y: Math.min(b2.height * 0.3, 300) } });
        await bare.locator("#rv-pintext").waitFor({ timeout: 5000 });
        await H.sleep(300);
        if (await bare.locator(".mb-mic").count()) throw new Error("a mic was drawn in a browser without speech recognition");
        if (!(await bare.locator(".composer-mic").evaluate((e) => e.hidden || getComputedStyle(e).display === "none"))) throw new Error("the composer mic should be hidden without speech recognition");
      } finally { await clearWaiting(); await botIdle(bot); }
    });
  }

  for (const size of ["laptop", "phone"]) {
    t("artifacts", `Library review: no sideways scroll, and the buttons never cover the last line (${size})`, async (ctx) => {
      const page = await ctx.newPage(size);
      const bot = await doitall();
      const stamp = Date.now() + (size === "phone" ? 4 : 3);
      await clearWaiting();
      try {
        const long = `printf '# Long ${stamp}\\n\\n' > ./e2e-l-${stamp}.txt; for i in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30; do printf 'Paragraph %s has some words to make the page long enough to scroll on a phone.\\n\\n' $i >> ./e2e-l-${stamp}.txt; done; printf 'THE LAST LINE\\n' >>`;
        const m = await handIn(bot, stamp, `e2e-l-${stamp}.txt`, long.replace(/>>$/, ">>"), `E2E long text ${stamp}`);
        const d = await handIn(bot, stamp, `e2e-l-${stamp}.docx`, `printf 'PK\\003\\004 not really a zip' >`, `E2E long docx ${stamp}`);
        await H.openApp(page, "view=library");
        await page.locator(".mbf-review .mbf-tile-name", { hasText: m.title }).waitFor({ timeout: 15000 });
        if (!(await noSideways(page))) throw new Error("the Library scrolls sideways");
        await lshot(page, "library-01-to-review-sized");
        await page.locator(".mbf-review .mbf-tile-name", { hasText: m.title }).click();
        await page.locator("#rv-doc", { hasText: "THE LAST LINE" }).waitFor({ timeout: 10000 });
        if (!(await noSideways(page))) throw new Error("the review scrolls sideways");
        await lshot(page, "library-06-review-top");
        // At the end of the page, the last box of the page is above the four buttons.
        const r = await page.evaluate(() => {
          const body = document.getElementById("view-body"); body.scrollTop = body.scrollHeight;
          return new Promise((res) => setTimeout(() => {
            const bar = document.getElementById("rv-tools").getBoundingClientRect();
            const last = [...document.querySelectorAll(".rv-detail .rv-layout > *, .rv-rail > *")].map((e) => e.getBoundingClientRect().bottom);
            const stage = document.getElementById("rv-stage").getBoundingClientRect().bottom;
            res({ barTop: bar.top, barBottom: bar.bottom, barH: bar.height, innerH: innerHeight, lastBottom: Math.max(...last, stage), sticky: getComputedStyle(document.getElementById("rv-tools")).position });
          }, 300));
        });
        if (size === "phone") {
          if (r.sticky !== "sticky" || Math.round(r.barH) < 48) throw new Error(`the phone bar should be a 48 px sticky bar: ${JSON.stringify(r)}`);
          if (r.lastBottom > r.barTop + 1) throw new Error(`the bar covers the last line: ${JSON.stringify(r)}`);
          if (r.barBottom > r.innerH + 1) throw new Error(`the bar is off the screen: ${JSON.stringify(r)}`);
          await lshot(page, "library-07-review-end");
          // Swipe left goes to the next file.
          await page.evaluate(() => { document.getElementById("view-body").scrollTop = 0; });
        }
        // The .docx card at this size.
        await page.evaluate((id) => MB.review.open(id), d.id);
        await page.locator(".rv-filecard").waitFor({ timeout: 10000 });
        if (!(await noSideways(page))) throw new Error("the card page scrolls sideways");
        await lshot(page, "library-04-docx-card-sized");
      } finally { await clearWaiting(); await botIdle(bot); }
    });
  }

  t("artifacts", "Library review: a phone swipe goes to the next file, 1 of 2 and back", async (ctx) => {
    const page = await ctx.newPage("phone");
    const bot = await doitall();
    const stamp = Date.now() + 5;
    await clearWaiting();
    try {
      await handIn(bot, stamp, `e2e-s1-${stamp}.md`, markdownMake(stamp), `E2E swipe one ${stamp}`);
      await handIn(bot, stamp, `e2e-s2-${stamp}.md`, markdownMake(stamp), `E2E swipe two ${stamp}`);
      await H.openApp(page, "view=library");
      await page.locator(".mbf-review .mbf-tile-name").first().click();
      await page.locator(".rv-qpos", { hasText: "1 of 2" }).waitFor({ timeout: 10000 });
      const swipe = (dx) => page.evaluate(async (dx) => {
        const el = document.getElementById("rv-stage-wrap"), r = el.getBoundingClientRect();
        const mk = (type, x) => { const t = new Touch({ identifier: 1, target: el, clientX: x, clientY: r.top + 40 }); return new TouchEvent(type, { bubbles: true, cancelable: true, touches: type === "touchend" ? [] : [t], changedTouches: [t], targetTouches: type === "touchend" ? [] : [t] }); };
        const x0 = r.left + r.width / 2;
        el.dispatchEvent(mk("touchstart", x0)); el.dispatchEvent(mk("touchend", x0 + dx));
      }, dx);
      await swipe(-150);
      await page.locator(".rv-qpos", { hasText: "2 of 2" }).waitFor({ timeout: 5000 });
      await swipe(150);
      await page.locator(".rv-qpos", { hasText: "1 of 2" }).waitFor({ timeout: 5000 });
    } finally { await clearWaiting(); await botIdle(bot); }
  });

  // ---- Office files and PDFs as pages (needs soffice and poppler on the server; the fallback needs nothing) ----
  const setPreview = (v) => H.api("PUT", "/api/settings", { preview_tools: v });
  const NO_PREVIEW = "Can't preview this file. Open it or download it.";
  const hasCmd = (c) => require("child_process").spawnSync("sh", ["-c", `command -v ${c}`]).status === 0;
  // A real two-page .docx made with LibreOffice from a little web page (page one, a page break, page two).
  function makeDocx(name, lines) {
    const dir = fs.mkdtempSync(path.join(require("os").tmpdir(), "mb-docx-"));
    const html = path.join(dir, "src.html");
    fs.writeFileSync(html, `<html><body><h1>Quarterly plan</h1>${lines.map((l) => `<p>${l}</p>`).join("")}<p style="page-break-before:always">Page two starts here.</p><p>The budget is on this page.</p></body></html>`);
    const r = require("child_process").spawnSync("soffice", ["--headless", "--norestore", `-env:UserInstallation=file://${dir}/profile`, "--convert-to", "docx:MS Word 2007 XML", "--outdir", dir, html], { timeout: 90000 });
    const out = path.join(dir, "src.docx");
    if (r.status !== 0 || !fs.existsSync(out)) throw new Error("could not make a .docx with soffice");
    const final = path.join(dir, name);
    fs.renameSync(out, final);
    return final;
  }

  t("artifacts", "Library review: with previews off, a .docx shows \"Can't preview this file\", Download once, and Approve still works", async (ctx) => {
    const page = await ctx.newPage("laptop");
    const bot = await doitall();
    const stamp = Date.now() + 11;
    await clearWaiting();
    await setDelays(2500, 20000);
    await setPreview("off");
    try {
      const sup = (await H.api("GET", "/api/files/preview-support")).body;
      if (sup.pdf || sup.office || sup.epub || sup.diff || (sup.formats || []).length) throw new Error(`previews should be off: ${JSON.stringify(sup)}`);
      const d = await handIn(bot, stamp, `e2e-np-${stamp}.docx`, `printf 'PK\\003\\004 not really a zip' >`, `E2E no preview ${stamp}`);
      const r = (await H.api("GET", `/api/artifacts/${d.id}/v/1/pages`)).body;
      if (r.state !== "unavailable") throw new Error(`pages should be unavailable: ${JSON.stringify(r)}`);
      await H.openApp(page, `view=review&a=${d.id}`);
      await page.locator(".rv-filecard").waitFor({ timeout: 10000 });
      if (!(await page.locator(".rv-filecard .rv-fnote").innerText()).includes(NO_PREVIEW)) throw new Error("the card should say it can't preview the file");
      if ((await page.locator('a[download]').count()) !== 1) throw new Error("Download should show once");
      const btns = (await page.locator(".rv-filecard .mb-btn").allInnerTexts()).map((x) => x.trim());
      if (btns.join("|") !== "Open|Download|Download as…") throw new Error(`a .docx card should offer Open, Download and Download as…: ${btns.join("|")}`);
      if ((await page.locator('.rv-filecard a[download]').count()) !== 1) throw new Error("the plain Download link must stay");
      await page.locator(".rv-filecard [data-export]").click();
      await page.locator('.k-pop[role="menu"]').first().waitFor({ timeout: 5000 });
      await page.keyboard.press("Escape");
      await lshot(page, "09-no-preview");
      await page.locator('#rv-tools [data-act="approve"]').click();
      await H.waitFor(async () => (await art(d.id)).state === "approved", { what: "Approve on a file without preview" });
    } finally { await setPreview(null); await setDelays(null, null); await clearWaiting(); await botIdle(bot); }
  });

  t("artifacts", "Library review: a .docx shows as pages (laptop), a pin on page 2 is saved as p2, What changed lists the new lines, Approve works", { slow: true }, async (ctx) => {
    const sup = (await H.api("GET", "/api/files/preview-support")).body;
    if (!sup.office || !hasCmd("soffice")) H.skip("soffice and pdftoppm are not on this machine");
    const page = await ctx.newPage("laptop");
    const bot = await doitall();
    const stamp = Date.now() + 12;
    const title = `E2E docx pages ${stamp}`;
    await clearWaiting();
    await setDelays(2500, 20000);
    try {
      const v1 = makeDocx(`plan-${stamp}.docx`, ["The first draft says apples.", "This line stays."]);
      const v2 = makeDocx(`plan2-${stamp}.docx`, ["The second draft says oranges.", "This line stays."]);
      const d = await handIn(bot, stamp, `e2e-dp-${stamp}.docx`, `cp ${v1}`, title);
      await H.openApp(page, `view=review&a=${d.id}`);
      await page.locator(".rv-pg img").first().waitFor({ timeout: 90000 });
      if ((await page.locator(".rv-pg img").count()) !== 2) throw new Error("the .docx should show 2 pages");
      if (await page.locator(".rv-filecard").count()) throw new Error("a converted file must not show the card");
      const ok = await page.locator(".rv-pg img").evaluateAll((l) => l.every((i) => i.complete && i.naturalWidth > 100));
      if (!ok) throw new Error("the page pictures did not load");
      if (!(await page.locator(".rv-pgno").first().innerText()).includes("Page 1 of 2")) throw new Error("pages should be numbered");
      if (!(await page.locator(".bv").count()) || (await page.locator("#rv-tools").count())) throw new Error("pages open on the Boards screen, without the old four-button row");
      // Pages take a pin on their own spot.
      await page.click("[data-cmt]");
      const second = page.locator('.rv-pins[data-page="2"]');
      await second.scrollIntoViewIfNeeded();
      const box = await second.boundingBox();
      await second.click({ position: { x: box.width * 0.3, y: box.height * 0.2 } });
      await page.fill("#rv-pintext", "Check this budget line");
      await page.click("[data-pok]");
      await page.locator(".bv-crow [data-bvsend]").click();
      await H.waitFor(async () => (await comments(d.id)).length === 1, { what: "the pin on page 2" });
      const [c] = await comments(d.id);
      if (c.view !== "p2" || !(c.x > 0 && c.x < 1 && c.y > 0 && c.y < 1)) throw new Error(`a pin on page 2 is view p2 with x/y shares: ${JSON.stringify(c)}`);
      await page.locator(`.rv-pins[data-page="2"] .rv-pin[data-pin="c${c.id}"]`).waitFor({ timeout: 5000 });
      if (await page.locator('.rv-pins[data-page="1"] .rv-pin').count()) throw new Error("the pin belongs on page 2 only");
      await lshot(page, "08-docx-pages");
      // A new version: What changed lists the text that is new and the text that went.
      await H.sendViaApi(bot.id, `!sh cp ${v2} ./e2e-dp2-${stamp}.docx && botctl hand-in ./e2e-dp2-${stamp}.docx --id ${d.id} --note "Second draft"`);
      await H.waitFor(async () => (await art(d.id)).currentVersion === 2, { timeout: 30000, what: "version 2" });
      await H.openApp(page, `view=review&a=${d.id}`);
      await page.locator(".rv-pg img").first().waitFor({ timeout: 90000 });
      await page.click("[data-rb-menu]"); // What changed is in the ⋯ menu on the Boards screen
      await page.getByText("Compare with the last version", { exact: true }).click();
      await page.locator(".rv-difflist li.add").first().waitFor({ timeout: 60000 });
      const added = (await page.locator(".rv-difflist li.add").allInnerTexts()).join(" "), gone = (await page.locator(".rv-difflist li.del").allInnerTexts()).join(" ");
      if (!/oranges/.test(added) || !/apples/.test(gone)) throw new Error(`What changed: added "${added}", removed "${gone}"`);
      if (/stays/.test(added + gone)) throw new Error("a line that did not change is listed");
      await page.locator(".k-dfoot button", { hasText: "Close" }).click();
      await page.locator('#bv-decide [data-act="approve"]').click();
      await H.waitFor(async () => (await art(d.id)).state === "approved", { what: "Approve on the pages" });
    } finally { await setDelays(null, null); await clearWaiting(); await botIdle(bot); }
  });

  t("artifacts", "Library review: a .docx shows as pages on a phone without scrolling sideways", { slow: true }, async (ctx) => {
    const sup = (await H.api("GET", "/api/files/preview-support")).body;
    if (!sup.office || !hasCmd("soffice")) H.skip("soffice and pdftoppm are not on this machine");
    const page = await ctx.newPage("phone");
    const bot = await doitall();
    const stamp = Date.now() + 13;
    await clearWaiting();
    try {
      const v1 = makeDocx(`phone-${stamp}.docx`, ["Short and sweet."]);
      const d = await handIn(bot, stamp, `e2e-ph-${stamp}.docx`, `cp ${v1}`, `E2E docx phone ${stamp}`);
      await H.openApp(page, `view=review&a=${d.id}`);
      await page.locator(".rv-pg img").first().waitFor({ timeout: 90000 });
      if (!(await noSideways(page))) throw new Error("the pages scroll sideways on a phone");
      const w = await page.locator(".rv-pg").first().evaluate((e) => e.getBoundingClientRect().width);
      if (w < 300 || w > 390) throw new Error(`a page should fill the phone width, it is ${w}`);
      await lshot(page, "08-docx-pages");
    } finally { await clearWaiting(); await botIdle(bot); }
  });

  // A .csv opens as a table, view first: edge to edge, one quiet line, Review one tap away. Sort keeps the sorted column in view and a pin follows its row.
  t("artifacts", "Library review: a .csv opens as a Sheet that reads edge to edge; a column letter sorts and keeps its column in view", async (ctx) => {
    const page = await ctx.newPage("phone");
    const bot = await doitall();
    const stamp = Date.now() + 21;
    await clearWaiting();
    try {
      const rows = ["Vega Florist,$640,North,Ana,Call first", "Jaramillo Realty,$2101,South,Luis,Call first", "Quintero Bakery,$522,East,Marta,Call first", "Lara Pharmacy,$983.5,West,Ana,Call first", "Befana Studio,$2754,North,Luis,Call first"];
      const d = await handIn(bot, stamp, `e2e-s-${stamp}.csv`, `printf 'Client,Revenue,Region,Owner,Notes\\n${rows.join("\\n")}\\n' >`, `E2E sheet ${stamp}`);
      await page.addInitScript(() => { try { localStorage.setItem("mb-text-size", "larger"); } catch {} });
      await H.openApp(page, `view=review&a=${d.id}`);
      await page.locator(".sx-grid").waitFor({ timeout: 10000 });
      if (!(await noSideways(page))) throw new Error("the page scrolls sideways");
      const box = await page.locator("#sx-wrap").boundingBox();
      if (box.x !== 0 || Math.round(box.width) !== 390) throw new Error(`the table runs edge to edge, it is ${JSON.stringify(box)}`);
      await page.click('[data-sx-col="1"]');
      const geo = await page.evaluate(() => { const th = document.querySelector('[data-sx-col="1"]').getBoundingClientRect(), f = document.querySelector(".sx-corner").getBoundingClientRect(), w = document.getElementById("sx-wrap").getBoundingClientRect(); return { l: th.left, r: th.right, fr: f.right, wr: w.right }; });
      if (geo.l < geo.fr - 1 || geo.r > geo.wr + 1) throw new Error(`the sorted column is cut off or under the pinned column: ${JSON.stringify(geo)}`);
      const first = (await page.locator('.sx-grid tbody tr:nth-child(2) td:nth-child(3)').innerText()).trim();
      if (first !== "$522") throw new Error(`sorted ascending starts at $522, not ${first}`);
      await lshot(page, "09-sheet-sorted");
      if (page.errors.length) throw new Error(page.errors.join(" | "));
    } finally { await page.goto("about:blank").catch(() => {}); await clearWaiting(); await botIdle(bot); }
  });
};
