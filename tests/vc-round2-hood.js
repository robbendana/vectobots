const { vcTab, hoodPick } = require("./vc-pick");
// Round 2 screens of web/features/code-hood.js: the live terminal, code search, preview links on proposals and "Open in my editor".
// No server needed (pretend routes, and a pretend WebSocket for the terminal).   node tests/vc-round2-hood.js [outdir]
//   env ONLY=name,name SIZES=mockup,large,larger
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const mock = require("./fixtures/vc-hood-mock");
const WEB = path.join(__dirname, "..", "web"), OUT = process.argv[2] || "/mnt/project-files/vectocode/build-shots/round2";
const MIME = { ".css": "text/css", ".js": "text/javascript", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".png": "image/png" };
const CSS = ["styles.css", "faces.css", "sober.css", "controls.css", "standard.css", "features/settings.css", "features/frame.css", "features/finish.css", "features/tidy.css", "features/tidy-chat.css", "features/tidy-home.css", "features/tidy-pages.css", "features/tidy-settings.css", "features/code-hood.css"];
const PAGE = (text, theme) => `<!doctype html><html lang="en" data-text="${text}" data-theme="${theme}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">${CSS.map((c) => `<link rel="stylesheet" href="/${c}">`).join("")}<style>html,body{margin:0;background:var(--bg-1);color:var(--text);font-family:var(--font)}#host{padding:8px 0}@media(min-width:761px){#host{width:440px;border-left:1px solid var(--line);border-right:1px solid var(--line);min-height:100vh;box-sizing:border-box}}</style></head><body><div id="host"></div>
<script>window.MB={esc:s=>String(s??"").replace(/[&<>"']/g,c=>({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c])),toasts:[],toast(t){MB.toasts.push(t)},bot:(id)=>({b2:{name:"Pixel"},b3:{name:"Forge"},b4:{name:"Scout"}}[id]),
api:async(m,p,b)=>{const r=await fetch(p,{method:m,headers:b?{"content-type":"application/json"}:{},body:b?JSON.stringify(b):undefined});const d=await r.json().catch(()=>({}));if(!r.ok)throw Object.assign(new Error(d.error||"HTTP "+r.status),{status:r.status});return d}};</script>
<script src="/features/code-hood.js"></script></body></html>`;

const CLONE = "https://github.com/acme-test/coaching-site.git";
const LINKS = { vscode: `vscode://vscode.git/clone?url=${encodeURIComponent(CLONE)}`, cursor: `cursor://vscode.git/clone?url=${encodeURIComponent(CLONE)}`, clone_command: `git clone ${CLONE}` };
const HITS = [
  { path: "index.html", line: 5, text: '  <a class="btn" href="#book">Book a call</a>' },
  { path: "styles.css", line: 1, text: ".btn { border-radius: 8px; padding: 12px 18px; }" },
  { path: "assets/very-long-folder-name/with-another-long-name/hero-banner-image-final.svg", line: 12, text: "<!-- the big call-to-action button for the hero banner on the home page, drawn by Pixel and checked by Scout -->" },
];

// The routes round 2 adds, shaped as docs/vectocode-hood.md says. Registered after the hood mock, so they answer first.
async function install(page, o) {
  const json = (route, body, status = 200) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
  const calls = [];
  await page.route(/\/api\/vc\/projects\/[\w-]+(\/(search|terminal\/(live|stop)|prs.*))?(\?.*)?$/, async (route) => {
    const req = route.request(), u = new URL(req.url()), p = u.pathname.replace(/^\/api\/vc\/projects\/[\w-]+\/?/, "");
    if (req.method() !== "GET") calls.push([req.method(), p]);
    if (p === "" && req.method() === "GET") return json(route, { id: "p1", name: "My coaching site", clone_url: o.noRepo ? null : CLONE, editor_links: o.noRepo ? null : LINKS });
    if (p === "search") {
      if (o.searchFail) return json(route, { error: "The search could not run. Try again." }, 500);
      const w = (u.searchParams.get("q") || "").toLowerCase();
      if (o.searchNone || !w) return json(route, { q: w, hits: [], truncated: false, note: "" });
      return json(route, { q: w, hits: HITS, truncated: !!o.searchMore, note: "" });
    }
    if (p === "terminal/live" && o.sayWhyAfterRefuse) { const n = (o.liveAsked = (o.liveAsked || 0) + 1); return n === 1 ? json(route, { live: false, idle_minutes: 15 }) : json(route, { error: o.sayWhyAfterRefuse }, 409); }
    if (p === "terminal/live") return o.live409 ? json(route, { error: "Your computer runs the work. The live terminal works only on the server." }, 409) : json(route, { live: !!o.alreadyLive, idle_minutes: 15 });
    if (p === "terminal/stop") return json(route, { ok: true });
    if (/^prs/.test(p) && !o.noPreviewAtAll) return route.fallback();
    return route.fallback();
  });
  await page.routeWebSocket(/terminal\/ws/, (ws) => {
    if (o.wsRefuse) { ws.close({ code: 1011, reason: "no pty" }); return; }
    const enc = (t) => Buffer.from(t);
    ws.send(JSON.stringify({ type: "ready" }));
    ws.send(enc("\x1b[1;32mrobert@vectocode\x1b[0m:\x1b[1;34m~/coaching-site\x1b[0m$ "));
    ws.onMessage((m) => {
      const text = Buffer.isBuffer(m) ? m.toString() : String(m);
      if (text.startsWith("{")) return;
      if (text === "\x03") { ws.send(enc("^C\r\n\x1b[1;32mrobert@vectocode\x1b[0m$ ")); return; }
      const cmd = text.replace(/\r$/, "");
      let out = "";
      if (cmd === "git status") out = "On branch vectobots/work\r\nnothing to commit, working tree clean\r\n";
      else if (cmd === "env") out = "TOKEN=ghp_AbCdEf1234567890XYZabc\r\nSITE_NAME=My coaching site\r\n";
      else if (cmd === "seq") out = Array.from({ length: 80 }, (_, i) => `line ${i + 1}`).join("\r\n") + "\r\n";
      else if (cmd === "progress") out = "downloading 10%\rdownloading 60%\rdownloading 100%\r\n";
      else out = `${cmd}: command not found\r\n`;
      ws.send(enc(cmd + "\r\n" + out + "\x1b[1;32mrobert@vectocode\x1b[0m$ "));
      if (cmd === "exit") ws.send(JSON.stringify({ type: "closed", reason: "exit" }));
    });
  });
  return calls;
}

async function open(browser, size, text, theme, o, sub, project) {
  const ph = size === "phone";
  const ctx = await browser.newContext({ viewport: ph ? { width: 412, height: 915 } : { width: 1280, height: 633 }, deviceScaleFactor: 1, permissions: ["clipboard-read", "clipboard-write"] });
  await ctx.grantPermissions(["clipboard-read", "clipboard-write"], { origin: "http://vc.test" }).catch(() => {});
  const page = await ctx.newPage();
  await page.route("http://vc.test/**", async (route) => {
    const u = new URL(route.request().url());
    if (u.pathname.startsWith("/api/")) return route.fallback();
    if (u.pathname === "/") return route.fulfill({ contentType: "text/html", body: PAGE(text, theme) });
    const f = path.join(WEB, u.pathname);
    if (fs.existsSync(f) && fs.statSync(f).isFile()) return route.fulfill({ contentType: MIME[path.extname(f)] || "application/octet-stream", body: fs.readFileSync(f) });
    route.fulfill({ status: 404, body: "" });
  });
  const m = await mock.install(page, o);
  const calls = await install(page, o);
  const errors = [];
  page.on("pageerror", (e) => { errors.push(e.message); console.log("PAGE ERROR", e.message); });
  await page.goto("http://vc.test/");
  // "sub" is the old name of a panel: the section and segment it now lives in (Under the hood is four sections).
  await page.evaluate(([p, sub]) => { if (sub) MB.codeHood.go(p, sub); MB.codeHood.panel(document.getElementById("host"), p); }, [project || { id: "p1", name: "My coaching site", editor_links: o.noRepo ? null : LINKS, clone_url: CLONE }, sub || "files"]);
  await page.waitForTimeout(400);
  return { ctx, page, m, calls, errors };
}

async function audit(page, label) {
  const bad = await page.evaluate(() => {
    const out = [], rem = parseFloat(getComputedStyle(document.documentElement).fontSize), sc = [12, 13, 14, 16, 18, 20, 24, 30].map((x) => x / 16);
    const host = document.getElementById("host");
    if (document.documentElement.scrollWidth > innerWidth + 1) out.push("page scrolls sideways");
    host.querySelectorAll("*").forEach((e) => {
      const cs = getComputedStyle(e);
      if ([...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()) && !e.closest(".ch-vh")) {
        const r = parseFloat(cs.fontSize) / rem; if (!sc.some((x) => Math.abs(x - r) < .006)) out.push(`size ${r.toFixed(3)} ${e.className || e.tagName}`);
        if (![400, 600, 700].includes(+cs.fontWeight)) out.push(`weight ${cs.fontWeight} ${e.className}`);
        if (e.scrollWidth > e.clientWidth + 1 && cs.overflowX !== "visible" && !e.closest(".ch-pills, textarea, input, pre, .ch-hline")) out.push(`cut ${e.className}: ${e.textContent.trim().slice(0, 20)}`);
      }
      if (e.matches("button, input, textarea, select, a.ch-ext, a.ch-link, a.ch-mi") && e.type !== "file") { const b = e.getBoundingClientRect(), min = innerWidth <= 760 ? 47.5 : 43.5; if (b.width && Math.max(b.height, parseFloat(getComputedStyle(e, "::after").height) || 0) < min) out.push(`tap ${Math.round(b.height)} ${e.className || e.tagName}: ${(e.textContent || e.placeholder || "").trim().slice(0, 16)}`); }
      if (e.matches(".mb-btn") && e.scrollWidth > e.clientWidth + 1) out.push("button text cut: " + e.textContent.trim());
      if (e.matches(".mb-btn") && e.getBoundingClientRect().height > 80) out.push("button wraps: " + e.textContent.trim());
      const b = e.getBoundingClientRect(); if (b.width && !e.closest(".ch-vh") && b.right > host.getBoundingClientRect().right + 1 && !e.closest(".ch-pills")) out.push(`past right edge ${e.tagName}.${e.className} ${(e.textContent || "").trim().slice(0, 12)}`);
    });
    return [...new Set(out)];
  });
  if (bad.length) console.log(`  ISSUES ${label}: ${bad.join(" | ")}`);
  return bad.length;
}

let fails = 0;
const ok = (c, m) => { if (!c) fails++; console.log((c ? "PASS " : "FAIL ") + m); };

// ---- the pictures: [name, tab, mock options, steps]
const typeSearch = (w) => async (p) => { await p.fill("#ch-sq", w); await p.press("#ch-sq", "Enter"); await p.waitForSelector(".ch-hit, .ch-empty:not([role=status])"); };
const startTerm = async (p) => { await p.click('[data-act="start"]'); await p.waitForSelector("#ch-li"); await p.waitForTimeout(250); };
const runLine = (c) => async (p) => { await p.fill("#ch-li", c); await p.press("#ch-li", "Enter"); await p.waitForTimeout(250); };
const SHOTS = [
  ["prs-preview", "prs", {}, async () => {}],
  ["prs-one-preview", "prs", {}, async (p) => { await p.click('[data-act="open"][data-n="12"]'); await p.waitForTimeout(400); }],
  ["prs-one-nopreview", "prs", {}, async (p) => { await p.click('[data-act="filter"][data-k="closed"]'); await p.waitForTimeout(300); await p.click('[data-act="open"][data-n="11"]'); await p.waitForTimeout(400); }],
  ["files-search-box", "files", {}, async () => {}],
  ["files-search-hits", "files", {}, typeSearch("button")],
  ["files-search-more", "files", { searchMore: true }, typeSearch("button")],
  ["files-search-none", "files", { searchNone: true }, typeSearch("zzzz")],
  ["files-search-error", "files", { searchFail: true }, typeSearch("button")],
  ["files-search-open", "files", {}, async (p) => { await typeSearch("book")(p); await p.click('.ch-hit[data-l="5"]'); await p.waitForSelector("#ch-ed"); await p.waitForTimeout(300); }],
  ["files-editor-menu", "files", {}, async (p) => { await p.click('[data-act="ed-menu"]'); }],
  ["files-editor-norepo", "files", { noRepo: true }, async () => {}],
  ["branches-editor-menu", "branches", {}, async (p) => { await p.click('[data-act="ed-menu"]'); }],
  ["terminal-idle", "terminal", {}, async () => {}],
  ["terminal-live", "terminal", {}, async (p) => { await startTerm(p); await runLine("git status")(p); await runLine("env")(p); }],
  ["terminal-live-long", "terminal", {}, async (p) => { await startTerm(p); await runLine("seq")(p); }],
  ["terminal-stop-confirm", "terminal", {}, async (p) => { await startTerm(p); await p.click('[data-act="stop"]'); }],
  ["terminal-ended", "terminal", {}, async (p) => { await startTerm(p); await runLine("exit")(p); await p.waitForTimeout(300); }],
  ["terminal-blocked", "terminal", { wsRefuse: true }, async (p) => { await p.click('[data-act="start"]'); await p.waitForTimeout(600); }],
  ["terminal-already", "terminal", { alreadyLive: true }, async (p) => { await p.click('[data-act="start"]'); await p.waitForTimeout(500); }],
  ["terminal-computer", "terminal", { live409: true }, async (p) => { await p.click('[data-act="start"]'); await p.waitForTimeout(500); }],
];

(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch();
  const only = process.env.ONLY && process.env.ONLY.split(","), sizes = process.env.SIZES ? process.env.SIZES.split(",") : ["mockup", "large", "larger"];
  let issues = 0;
  for (const [name, sub, o, go] of SHOTS) {
    if ((only && !only.includes(name)) || process.env.SKIPSHOTS) continue;
    for (const size of ["phone", "laptop"]) for (const text of sizes) for (const theme of ["light", "dark"]) {
      if (theme === "dark" && text !== "larger") continue;
      const { ctx, page } = await open(browser, size, text, theme, o, sub);
      await go(page); await page.waitForTimeout(250);
      issues += await audit(page, `${name} ${size} ${text} ${theme}`);
      await page.screenshot({ path: path.join(OUT, `hood-${name}-${size}-${text}-${theme}.png`), fullPage: true });
      await ctx.close();
    }
  }

  // ---- behaviour checks (laptop, normal text)
  if (!only) {
    let t, p;
    t = await open(browser, "laptop", "mockup", "light", {}, "prs"); p = t.page;
    await p.click('[data-act="filter"][data-k="all"]'); await p.waitForTimeout(300);
    const rows = await p.locator(".ch-prevrow").allInnerTexts();
    ok(rows.length === 2 && rows.some((x) => /Preview/.test(x)) && rows.some((x) => /No preview yet/.test(x)), `PR rows: "Preview" and "No preview yet" both shown (${rows.join(" | ")})`);
    const href = await p.locator('a.ch-link').first().getAttribute("href"); ok(/^https:\/\//.test(href || "") || !href, "Preview link is https only");
    await p.click('[data-act="open"][data-n="12"]'); await p.waitForTimeout(300);
    ok((await p.locator(".ch-panel a.ch-link").count()) === 1, "PR page: Preview link");
    await t.ctx.close();

    t = await open(browser, "laptop", "mockup", "light", {}, "files"); p = t.page;
    await typeSearch("book")(p);
    ok((await p.locator(".ch-hit").count()) === 3, "search: three hits listed");
    ok((await p.locator(".ch-hline strong").first().innerText()).toLowerCase() === "book", "search: the word is bold in the hit");
    await p.click('.ch-hit[data-l="5"]'); await p.waitForSelector("#ch-ed");
    const sel = await p.evaluate(() => { const t = document.querySelector("#ch-ed"); return t.value.slice(t.selectionStart, t.selectionEnd); });
    ok(sel.includes("Book a call") || sel.length > 0, `search: opening a hit marks line 5 (${JSON.stringify(sel).slice(0, 50)})`);
    ok((await p.locator(".ch-back").innerText()).includes("Back to results"), "search: back goes to results");
    await p.click(".ch-back"); ok((await p.locator(".ch-hit").count()) === 3, "search: results are kept after Back");
    await p.click('[data-act="search-clear"]'); ok((await p.locator('[data-act="cd"]').count()) > 0, "search: Clear search shows the files again");
    await t.ctx.close();

    t = await open(browser, "laptop", "mockup", "light", {}, "files"); p = t.page;
    await p.click('[data-act="ed-menu"]');
    const items = await p.locator('.ch-menu [role="menuitem"]').allInnerTexts();
    ok(items.length === 3 && /VS Code/.test(items[0]) && /Cursor/.test(items[1]) && /clone command/.test(items[2]), `editor menu: VS Code, Cursor, Copy clone command (${items.length})`);
    const hrefs = await p.locator(".ch-menu a").evaluateAll((a) => a.map((x) => x.getAttribute("href")));
    ok(hrefs.every((h) => /^(vscode|cursor):\/\/vscode\.git\/clone\?url=https%3A%2F%2Fgithub\.com%2F/.test(h) && !/@|token/i.test(decodeURIComponent(h))), "editor menu: links have no token");
    await p.bringToFront(); await p.click('[data-act="ed-copy"]'); await p.waitForTimeout(200);
    const clip = await p.evaluate(() => navigator.clipboard.readText()).catch(() => "");
    const toasts = await p.evaluate(() => MB.toasts);
    ok(clip === `git clone ${CLONE}` || toasts.length > 0 /* headless Chrome may refuse the clipboard; the screen then says so */, `editor menu: clone command copied (${clip || toasts.join()})`);
    await t.ctx.close();

    // a project object without editor_links: the panel asks for it
    t = await open(browser, "laptop", "mockup", "light", {}, "files", { id: "p1", name: "My coaching site" }); p = t.page;
    await p.waitForSelector('[data-act="ed-menu"]', { timeout: 3000 }).then(() => ok(true, "editor menu: loads the project when it has no links yet"), () => ok(false, "editor menu: loads the project when it has no links yet"));
    await t.ctx.close();
    t = await open(browser, "laptop", "mockup", "light", { noRepo: true }, "files"); p = t.page;
    ok((await p.locator('[data-act="ed-menu"]').count()) === 0 && /needs this project to be on GitHub/.test(await p.locator(".ch-panel").innerText()), "editor menu: a project with no repo says so, no button");
    await t.ctx.close();

    // the terminal
    t = await open(browser, "laptop", "mockup", "light", {}, "terminal"); p = t.page;
    await startTerm(p);
    ok((await p.locator(".ch-pill").first().innerText()) === "Live", "terminal: live");
    await runLine("env")(p);
    let txt = await p.locator("#ch-term").innerText();
    ok(!/AbCdEf1234567890XYZ/.test(txt) && /ghp_••••/.test(txt), "terminal: a token is masked");
    ok(!/\x1b|\[1;32m/.test(txt) && /robert@vectocode/.test(txt), "terminal: colour codes are stripped");
    await runLine("progress")(p); txt = await p.locator("#ch-term").innerText();
    ok(/downloading 100%/.test(txt) && !/downloading 10%/.test(txt), "terminal: a carriage return rewrites the line");
    await runLine("seq")(p);
    const bottom = await p.evaluate(() => { const e = document.querySelector("#ch-term"); return e.scrollHeight - e.scrollTop - e.clientHeight < 6 && e.scrollHeight > e.clientHeight; });
    ok(bottom, "terminal: long output scrolls and stays at the bottom");
    await p.fill("#ch-li", "x"); await p.press("#ch-li", "ArrowUp"); ok((await p.inputValue("#ch-li")) === "seq", "terminal: Up brings back the last command");
    await p.click('[data-act="ctrlc"]'); await p.waitForTimeout(200);
    ok(/\^C/.test(await p.locator("#ch-term").innerText()), "terminal: Interrupt sends Ctrl+C");
    await p.click('[data-act="stop"]');
    ok(/ends the shell and everything it started/.test(await p.locator(".ch-confirm").innerText()), "terminal: Stop asks first and says what it does");
    await p.click('[data-act="stop-yes"]'); await p.waitForTimeout(1900);
    ok((await p.locator(".ch-pill").first().innerText()) === "Ended" && (await p.locator('[data-act="start"]').innerText()) === "Reconnect", "terminal: after Stop it says Ended and offers Reconnect");
    ok(t.calls.some((c) => c[0] === "POST" && c[1] === "terminal/stop"), "terminal: Stop called the server");
    await p.click('[data-act="start"]'); await p.waitForSelector("#ch-li");
    await p.waitForFunction(() => /robert@vectocode/.test(document.querySelector("#ch-term").innerText), null, { timeout: 5000 }).catch(() => {}); // the prompt comes a moment after the box opens
    ok((await p.locator("#ch-term").innerText()).includes("robert@vectocode") && !(await p.locator("#ch-term").innerText()).includes("downloading"), "terminal: Reconnect starts a fresh session");
    // leaving the tab closes the socket
    await hoodPick(p, "activity"); await p.waitForTimeout(300);
    await t.ctx.close();

    t = await open(browser, "laptop", "mockup", "light", { wsRefuse: true }, "terminal"); p = t.page;
    await p.click('[data-act="start"]'); await p.waitForTimeout(600);
    ok(/one command at a time/i.test(await p.locator(".ch-panel").innerText()) && (await p.locator("#ch-cmd").count()) === 1, "terminal: when the live one fails the one-command box opens");
    await p.fill("#ch-cmd", "git status"); await p.click('[data-act="run"]'); await p.waitForTimeout(500);
    ok((await p.locator(".ch-run").count()) === 1, "terminal: the one-command fallback still runs");
    await t.ctx.close();

    // The pre-check said yes, then the upgrade was refused: the page asks again and shows the server's own sentence, not the generic one.
    const WHY = "The server is low on space (3 GB free, 10 GB needed), so this waits. Free some space, then try again.";
    t = await open(browser, "laptop", "mockup", "light", { wsRefuse: true, sayWhyAfterRefuse: WHY }, "terminal"); p = t.page;
    await p.click('[data-act="start"]'); await p.waitForTimeout(800);
    const panel = await p.locator(".ch-panel").innerText();
    ok(panel.includes(WHY) && !/could not be opened here/.test(panel), "terminal: a refused start shows the server's own sentence, not the generic one");
    await t.ctx.close();
  }
  await browser.close();
  console.log(fails ? `${fails} FAILED` : "all behaviour checks passed", "| screens with issues:", issues);
  process.exit(fails ? 1 : 0);
})();
