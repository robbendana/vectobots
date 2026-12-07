// Clean Bot replies: in-app links for files and Boards, short web addresses, and file names in place of paths.
const fs = require("fs");
const os = require("os");
const path = require("path");

module.exports = (t, H) => {
  // The dev server's working folder (scripts/dev-server.sh makes one per run). The newest one is ours.
  const workspace = () => {
    const base = process.env.TMPDIR || os.tmpdir();
    const dirs = fs.readdirSync(base).filter((d) => d.startsWith("megabots-dev.")).map((d) => path.join(base, d, "workspace")).filter((d) => fs.existsSync(d));
    dirs.sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs);
    return dirs[0];
  };
  const count = (html, re) => (html.match(re) || []).length;

  t("reply links", "[Title](file:id) and [Title](board:id) become named links; a long web address shows its host", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const r = await page.evaluate(() => ({
      file: md("Done: [Invoice summary](file:12)"), board: md("See [Landing page](board:7)"),
      url: md("Prices: https://www.hetzner.com/cloud/pricing/details"), short: md("Go to https://a.co"),
      named: md("[Hetzner pricing](https://www.hetzner.com/cloud/pricing/details)"), xss: md("[x<img src=x onerror=alert(1)>](file:3)"),
    }));
    const bad = [];
    if (!/<a class="mb-fl" href="\/api\/files\/12" target="_blank" rel="noopener">.*Invoice summary<\/a>/.test(r.file)) bad.push("file link: " + r.file);
    if (!/<a class="mb-fl" href="#view=review&amp;a=7" >.*Landing page<\/a>/.test(r.board)) bad.push("board link: " + r.board);
    if (!/href="https:\/\/www\.hetzner\.com\/cloud\/pricing\/details"[^>]*>hetzner\.com<\/a>/.test(r.url)) bad.push("long address: " + r.url);
    if (!/>https:\/\/a\.co<\/a>/.test(r.short)) bad.push("short address: " + r.short);
    if (!/>Hetzner pricing<\/a>/.test(r.named)) bad.push("named address: " + r.named);
    if (/<img/.test(r.xss)) bad.push("a link title was not escaped");
    if (bad.length) throw new Error(bad.join("; "));
  });

  t("reply links", "a stray file path shows as the file's name, with the full path behind Show location", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const r = await page.evaluate(() => {
      const p = "/root/Projects/vault/2026-11 Plan.md".replace(/ /g, "_");
      return { plain: md(`Saved it at ${p}.`), code: md("It is in `/home/superbot/Documents/Invoice.pdf` now"), url: md("Open https://example.com/a/b/c.pdf"), date: md("On 11/20/2026 and and/or more") };
    });
    const bad = [];
    if (/>\/root\/Projects/.test(r.plain.replace(/<code>[^<]*<\/code>/g, ""))) bad.push("a path shows in the text: " + r.plain);
    if (count(r.plain, /class="mb-path"/g) !== 1 || !/Show location/.test(r.plain) || !/2026-11_Plan\.md/.test(r.plain)) bad.push("plain path chip: " + r.plain);
    if (!/<\/span>\.<\/p>$/.test(r.plain)) bad.push("the full stop must stay after the chip: " + r.plain);
    if (count(r.code, /class="mb-path"/g) !== 1 || /<code>\/home\/superbot\/Documents\/Invoice\.pdf<\/code> now/.test(r.code)) bad.push("code path chip: " + r.code);
    const cmd = await page.evaluate(() => md("Run `ls /home/rob/Projects/x` to see it"));
    if (count(cmd, /mb-path/g) !== 0 || !cmd.includes("<code>ls /home/rob/Projects/x</code>")) bad.push("a command in code must stay as written: " + cmd);
    if (count(r.url, /mb-path/g) !== 0) bad.push("a web address became a file chip: " + r.url);
    if (count(r.date, /mb-path/g) !== 0) bad.push("a date or and/or became a chip: " + r.date);
    if (bad.length) throw new Error(bad.join("; "));
  });

  t("reply links", "the server turns paths into links: registered file, existing file, nothing for secrets or missing files", async () => {
    const ws = workspace();
    if (!ws) H.skip("no dev working folder found");
    const bot = await H.botByName("Anchor");
    const dir = path.join(ws, "Documents"); fs.mkdirSync(dir, { recursive: true });
    const shared = path.join(dir, "Invoice summary.csv"), loose = path.join(dir, "Loose notes.txt");
    fs.writeFileSync(shared, "a,b\n1,2\n"); fs.writeFileSync(loose, "hello\n"); fs.writeFileSync(path.join(ws, ".env"), "X=1\n");
    const s = H.botctl(bot.id, "share", shared, "Here you go");
    if (!/\[Invoice summary\.csv\]\(file:\d+\)/.test(s.out)) throw new Error("botctl share must print the link to use: " + s.out);
    const id = +/file:(\d+)/.exec(s.out)[1];
    const r = await H.api("POST", "/api/files/links", { paths: [shared, loose, path.join(ws, ".env"), "/nope/missing/file.txt", "/etc/passwd"] });
    if (!r.ok) throw new Error("links lookup failed: " + JSON.stringify(r.body));
    const bad = [];
    if (r.body[shared]?.id !== id) bad.push("the shared file must map to its Library id: " + JSON.stringify(r.body[shared]));
    if (!r.body[loose] || r.body[loose].id) bad.push("an unregistered file maps to a name only: " + JSON.stringify(r.body[loose]));
    for (const p of [path.join(ws, ".env"), "/nope/missing/file.txt", "/etc/passwd"]) if (r.body[p]) bad.push("must not resolve: " + p);
    const open = await fetch(H.BASE + "/api/files/open?path=" + encodeURIComponent(loose), { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    if (open.status !== 200 || (await open.text()) !== "hello\n") bad.push("open by path: " + open.status);
    const nope = await fetch(H.BASE + "/api/files/open?path=" + encodeURIComponent(path.join(ws, ".env")), { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    if (nope.status === 200) bad.push("a secret opened by path");
    const asBot = await H.api("POST", "/api/files/links", { paths: [loose] }, { headers: { Authorization: "Bearer " + H.BOT_TOKEN }, noAuth: true });
    if (asBot.ok) bad.push("a Bot may not use the lookup");
    if (bad.length) throw new Error(bad.join("; "));
  });

  for (const size of ["laptop", "phone"]) {
    t("reply links", `a reply with links and a stray path reads cleanly at ${size}, and the chips resolve in place`, async ({ newPage }) => {
      const ws = workspace();
      if (!ws) H.skip("no dev working folder found");
      const bot = await H.botByName("Anchor");
      const dir = path.join(ws, "Documents"); fs.mkdirSync(dir, { recursive: true });
      const f = path.join(dir, "Quarterly plan.csv"); fs.writeFileSync(f, "q,n\n1,2\n");
      const g = path.join(dir, "Budget_2026.csv"); fs.writeFileSync(g, "q,n\n1,2\n");
      const s = H.botctl(bot.id, "share", f, "Plan"); const id = +/file:(\d+)/.exec(s.out)[1];
      const page = await newPage(size);
      await page.addInitScript(() => { try { localStorage.setItem("mb-text-size", matchMedia("(max-width: 760px)").matches ? "larger" : "large"); } catch {} });
      await H.openApp(page);
      const b = await H.openChat(page, "Anchor");
      const text = `Your plan is ready: [Quarterly plan](file:${id}).\n\nThe budget is at ${g} and the notes are in /home/nobody/Projects/x/notes.md.\n\nPricing: https://www.hetzner.com/cloud/pricing/details`;
      await page.evaluate(([bid, src]) => { messages[bid] = [{ id: 9101, botId: bid, role: "user", text: "Where is the plan?", at: Date.now() - 60000 }, { id: 9102, botId: bid, role: "bot", text: src, at: Date.now() - 30000 }]; render(); }, [b.id, text]);
      await H.waitFor(async () => (await page.locator('#messages .mb-path[data-state="known"]').count()) === 1, { timeout: 8000, what: "the budget file resolves to a link" });
      const m = await page.evaluate(() => ({
        text: document.querySelector("#messages .msg-row.bot .bubble").innerText,
        chips: [...document.querySelectorAll("#messages .mb-fl")].map((a) => a.textContent.trim()),
        locs: document.querySelectorAll("#messages .mb-loc").length, docX: document.documentElement.scrollWidth > innerWidth,
      }));
      const bad = [];
      if (/\/Documents\/|\/home\/nobody/.test(m.text)) bad.push("a path is showing: " + m.text);
      if (!m.chips.includes("Quarterly plan") || !m.chips.includes("Budget_2026.csv") || !m.chips.includes("notes.md")) bad.push("chips: " + m.chips.join("|"));
      if (m.locs !== 1) bad.push(`only the file the app cannot open keeps Show location, got ${m.locs}`);
      if (!/hetzner\.com/.test(m.text) || /pricing\/details/.test(m.text)) bad.push("the web address shows its host only: " + m.text);
      if (m.docX) bad.push("the page scrolls sideways");
      await H.shot(page, `reply-links-${size}`);
      await page.locator("#messages .mb-loc").click();
      if (!(await page.locator("#messages .mb-locpath code").isVisible())) bad.push("Show location does not reveal the path");
      await H.shot(page, `reply-links-location-${size}`);
      if (bad.length) throw new Error(bad.join("; "));
    });
  }

  t("reply links", "Settings > Rules shows the built-in reply rules, read only", async ({ newPage }) => {
    const r = await H.api("GET", "/api/rules/built-in");
    if (!r.ok || !/How you write to the user/.test(r.body.text) || /full path of any file/.test(r.body.text)) throw new Error("built-in rules: " + JSON.stringify(r.body).slice(0, 200));
    const asBot = await H.api("GET", "/api/rules/built-in", undefined, { headers: { Authorization: "Bearer " + H.BOT_TOKEN }, noAuth: true });
    if (asBot.ok) throw new Error("a Bot reached the user's rules view");
    const page = await newPage("desktop");
    await H.openApp(page);
    await page.evaluate(() => MB.openSettings("rules"));
    const btn = page.locator('[data-r="built"]');
    await btn.waitFor({ state: "visible", timeout: 10000 });
    await btn.click();
    await page.locator(".rl-built", { hasText: "Never show file paths" }).waitFor({ state: "visible", timeout: 8000 });
  });
};
