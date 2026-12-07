// Pictures of the REAL Code screen (no pretend routes) from a running dev server that has the pretend GitHub (see scripts/e2e.sh for the variables).
//   E2E_PORT=3141 E2E_DATA=<data folder> node tests/vc-integrated-shots.js [outdir]      (env ONLY=name,name  SIZES=mockup,large,larger  DEVICES=phone,laptop)
// It seeds one project from the pretend repo (a change in the copy, things to decide, chat, what the team knows, a deploy, a Max run) and a second empty one,
// then draws every screen on phone (412x915) and laptop (1280x633) at the three text sizes in light, and once in dark, and lists anything off the type
// scale or weights, cut, too small to tap or scrolling sideways.
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const H = require("./e2e/helpers");
const OUT = process.argv[2] || "/mnt/project-files/vectocode/build-shots/integrated";
fs.mkdirSync(OUT, { recursive: true });
const ONLY = (process.env.ONLY || "").split(",").filter(Boolean);
const TEXTS = (process.env.SIZES || "mockup,large,larger").split(",");
const DEVICES = (process.env.DEVICES || "phone,laptop").split(",");
const vc = (m, p, b) => H.api(m, `/api/vc/${p}`, b);
const REPO = "acme-test/coaching-site";

async function seed(browser) {
  await H.api("PUT", "/api/settings", { first_run_done: "1" }); // a new server would show the first-run flow over everything
  const page = await H.newPage(browser, "laptop");
  await H.openApp(page);
  if ((await H.api("GET", "/api/github/status")).body.state !== "connected") {
    await page.evaluate(() => MB.openApps("github"));
    await page.waitForSelector("#apps:not([hidden]) .gh", { state: "visible", timeout: 10000 });
    await Promise.all([page.waitForURL(/github=connected/, { timeout: 20000 }).catch(() => {}), page.locator("#apps [data-gh=setup], #apps [data-gh=signin]").first().click()]);
    await page.waitForSelector("#apps:not([hidden]) .gh-list", { state: "visible", timeout: 20000 });
  }
  await page.close();
  let c = ((await H.api("GET", "/api/code/projects")).body.projects || []).find((p) => p.repo === REPO);
  if (!c) { await H.api("POST", "/api/code/projects", { repo: REPO }); c = await H.waitFor(async () => ((await H.api("GET", "/api/code/projects")).body.projects || []).find((p) => p.repo === REPO && p.status === "ready"), { timeout: 30000, what: "copy" }); }
  const dir = path.join(process.env.E2E_DATA, "data", "code", c.id, "repo");
  fs.writeFileSync(path.join(dir, "index.html"), "<!doctype html>\n<h1>Coaching site</h1>\n<p>Book a free call with Roberto.</p>\n<a class=\"btn\" href=\"/book\">Book now</a>\n");
  fs.writeFileSync(path.join(dir, "style.css"), "body { font-family: sans-serif; margin: 2rem; }\n.btn { padding: 1rem 2rem; background: #1b1b1b; color: #fff; }\n");
  for (const p of (await vc("GET", "projects")).body.projects) await vc("DELETE", `projects/${p.id}`);
  const main = (await vc("POST", "projects", { name: "Coaching site", repo: REPO })).body;
  const empty = (await vc("POST", "projects", { name: "Workshop notes" })).body;
  const roles = Object.fromEntries((await vc("GET", `projects/${main.id}/roles`)).body.roles.map((r) => [r.role, r.bots]));
  const builder = roles.builder[0], lead = roles.lead[0];
  const bn = async (id) => ((await H.api("GET", "/api/bots")).body.find((b) => b.id === id) || {}).name;
  await vc("POST", `projects/${main.id}/roles/confirm`);
  // One thing approved and a deploy that went out, then new things to decide.
  const dec = (title, ...more) => { const r = H.botctl(builder, "code", "decision", "--project", main.id, "--title", title, ...more); if (r.code) throw new Error(r.out); };
  dec("Make the Book now button bigger", "--kind", "change", "--summary", "The button is easier to tap on a phone.", "--file", "index.html:+2-1", "--file", "style.css:+2-0");
  const first = (await vc("GET", `projects/${main.id}/decisions`)).body.decisions[0];
  await vc("POST", `decisions/${first.id}/approve`, {});
  const d = await vc("POST", `projects/${main.id}/deploy`, { target: "github", confirm: "github" });
  if (!d.ok) console.log("deploy:", d.status, JSON.stringify(d.body));
  dec("A calmer colour set for the blue", "--kind", "design", "--summary", "Three options for the blue. Pick one and the team applies it everywhere.");
  dec("Plan for the booking page", "--kind", "plan", "--summary", "A short page with the calendar first, then what a session costs.", "--preview-url", "https://example.com/plan");
  await vc("POST", `projects/${main.id}/context`, { kind: "md", name: "voice-and-tone.md", text: "# Voice\nWarm, plain, no jargon." });
  await vc("POST", `projects/${main.id}/context`, { kind: "drive", ref: "https://drive.google.com/drive/folders/1AbCdEfGhIjKlMnOp" });
  await vc("PUT", `projects/${main.id}/max`, { on: true, helpers: 3, cap_usd: 30 });
  await vc("POST", `projects/${main.id}/max/start`); await vc("POST", `projects/${main.id}/max/stop-all`);
  await vc("PATCH", `projects/${main.id}/settings`, { environment: { network: "limited", allow: ["api.github.com", "fonts.googleapis.com"], vars: [{ name: "SITE_NAME", value: "Coaching site" }], setup_script: "npm install\nnpm run build" }, general: { description: "My coaching site, in English and Spanish." } });
  await vc("PUT", `projects/${main.id}/secrets/CALENDAR_TOKEN`, { value: "dummy-value-never-shown" });
  // The team chat: the person writes, the Lead answers (the pretend Claude).
  const gid = (await vc("GET", `projects/${main.id}`)).body.group_id;
  await H.api("POST", `/api/groups/${gid}/messages`, { text: `@${await bn(lead)} Please make the Book now button bigger and check it on a phone.` });
  await H.waitFor(async () => ((await H.api("GET", `/api/groups/${gid}`)).body.messages || []).some((m) => m.authorId), { timeout: 45000, what: "the Lead to answer" }).catch(() => console.log("no Lead answer"));
  return { main, empty, gid };
}

// Anything off the type scale or weights, cut, too small to tap, or sideways.
async function audit(page, label, size) {
  const bad = await page.evaluate((phone) => {
    const out = [], rem = parseFloat(getComputedStyle(document.documentElement).fontSize), sc = [12, 13, 14, 16, 18, 20, 24, 30].map((x) => x / 16);
    const root = document.querySelector(".vx, .vx-host") || document.body;
    if (document.documentElement.scrollWidth > innerWidth + 1) out.push("page scrolls sideways");
    root.querySelectorAll("*").forEach((e) => {
      if (!e.offsetParent && getComputedStyle(e).position !== "fixed") return;
      const cs = getComputedStyle(e), r = e.getBoundingClientRect();
      if ([...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim()) && !e.closest("code,pre,svg,.face,.mface,[class*=face]")) {
        const q = parseFloat(cs.fontSize) / rem, w = +cs.fontWeight;
        if (!sc.some((x) => Math.abs(x - q) < 0.006) && Math.abs(q - 1.1875) > 0.006) out.push(`size ${q.toFixed(3)}rem: ${(e.className || e.tagName).toString().slice(0, 40)} "${e.textContent.trim().slice(0, 20)}"`);
        if (![400, 600, 700].includes(w)) out.push(`weight ${w}: ${(e.className || e.tagName).toString().slice(0, 40)}`);
      }
      if (/^(BUTTON|INPUT|SELECT|TEXTAREA)$/.test(e.tagName) && r.height && Math.max(r.height, parseFloat(getComputedStyle(e, "::after").height) || 0) < (phone ? 47.5 : 43.5) && !/icon-btn|cp-x|cp-dot|cp-sw|vx-dot|vx-radio|vx-mic|composer|send|vt-/.test(e.className) && !e.closest(".composer") && e.type !== "file" && e.type !== "hidden") out.push(`tap ${Math.round(r.height)}px: ${(e.className || e.tagName).toString().slice(0, 40)} "${(e.textContent || "").trim().slice(0, 16)}"`);
      if (e.scrollWidth - e.clientWidth > 1 && /^(vx-|cp)/.test(String(e.className)) && !/vx-rfaces|vx-dface/.test(String(e.className)) && cs.overflowX !== "auto" && cs.overflowX !== "scroll" && cs.overflowX !== "hidden") out.push(`sideways: ${e.className}`);
      if (cs.textOverflow === "ellipsis" && e.scrollWidth > e.clientWidth + 1) out.push(`ellipsis: ${(e.className || e.tagName)} "${e.textContent.trim().slice(0, 24)}"`);
    });
    return [...new Set(out)];
  }, size === "phone");
  if (bad.length) console.log(`  ${label}:\n    ${bad.slice(0, 12).join("\n    ")}`);
}

(async () => {
  const browser = await chromium.launch();
  const { main, empty } = await seed(browser);
  const SCREENS = [
    ["list", async (p) => { await p.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); }); await p.locator(".vx-prow").first().waitFor(); }],
    ["new", async (p) => { await p.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); }); await p.locator('[data-vc="new"]').first().click(); await p.locator('[data-vc="repo"]').nth(1).waitFor(); }],
    ["three-pane-team-open", async (p, d) => { await project(p, d, "team", { shut: false }); }],
    ["three-pane-team-collapsed", async (p, d) => { await project(p, d, "chat", { shut: true }); }],
    ["art-to-decide", async (p, d) => { await project(p, d, "art"); await goTab(p, "decide"); await p.locator(".vx-dec").first().waitFor(); }],
    ["art-changes", async (p, d) => { await project(p, d, "art"); await goTab(p, "changes"); await p.locator('[data-vc="file"]').first().click(); await p.locator(".vx-dl").first().waitFor(); }],
    ["art-preview", async (p, d) => { await project(p, d, "art"); await goTab(p, "preview"); await p.frameLocator(".vx-frame iframe").locator("h1").waitFor(); }],
    ["art-ready", async (p, d) => { await project(p, d, "art"); await goTab(p, "env"); await p.locator("#vx-abody .cp-h", { hasText: "Ready to build?" }).waitFor(); await p.waitForTimeout(500); }],
    ["art-deploy", async (p, d) => { await project(p, d, "art"); await goTab(p, "deploy"); await p.locator("#vx-abody .cp-h", { hasText: "Deploy" }).waitFor(); await p.waitForTimeout(400); }],
    ...["basics", "keys", "know", "spend", "adv"].map((sec) => [`settings-${sec}`, async (p, d) => { await project(p, d, "chat"); await p.click('[data-vc="settings"]'); await p.locator(".sx[data-view='list']").waitFor(); await p.click(`.sx-item[data-sec="${sec}"]`); await p.locator(".sx-body").waitFor(); await p.waitForTimeout(900); }]),
    ["max-mode", async (p, d) => { await project(p, d, "chat"); await p.click('[data-vc="max"]'); await p.locator('.sx-body [data-act="start"]').waitFor(); await p.waitForTimeout(700); }],
  ];
  // On a phone the project tabs are one dropdown; on a laptop they are visible tabs.
  async function goTab(p, id) {
    const dd = p.locator(".vx-tabdd .ch-dd");
    if (await dd.isVisible().catch(() => false)) { await dd.click(); await p.locator(`.vx-tabdd [data-tab="${id}"]`).click(); }
    else await p.locator(`.vx-tab[data-tab="${id}"]`).click();
  }
  async function project(p, d, pane, o = {}) {
    await p.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); });
    await p.locator(`[data-vc="open"][data-id="${main.id}"]`).click();
    await p.locator(".vx-role").first().waitFor({ state: "attached", timeout: 10000 });
    await p.waitForTimeout(800);
    if (d === "phone") { await p.click(`[data-vc="pane"][data-pane="${pane}"]`); await p.waitForTimeout(300); }
    else if (o.shut != null) { const isShut = await p.locator(".vx-faces-col").count(); if (!!isShut !== o.shut) await p.click('.vx-fold[data-vc="fold"]'); await p.waitForTimeout(300); }
    else if (await p.locator(".vx-faces-col").count()) await p.click('.vx-fold[data-vc="fold"]');
  }
  for (const dev of DEVICES) {
    for (const [name, go] of SCREENS) {
      if (ONLY.length && !ONLY.includes(name)) continue;
      for (const text of TEXTS) for (const theme of text === "mockup" ? ["light", "dark"] : ["light"]) {
        const ctx = await browser.newContext({ viewport: dev === "phone" ? { width: 412, height: 915 } : { width: 1280, height: 633 }, deviceScaleFactor: 1, hasTouch: dev === "phone", isMobile: dev === "phone", extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
        const page = await ctx.newPage();
        page.on("pageerror", (e) => console.log("PAGE ERROR", e.message));
        await H.openApp(page, "view=code");
        await page.evaluate(([t, th]) => { MB.setTextSize(t); document.documentElement.dataset.theme = th; }, [text, theme]);
        try {
          await go(page, dev);
          await page.waitForTimeout(500);
          const file = path.join(OUT, `${name}-${dev}-${text === "mockup" ? "normal" : text}-${theme}.png`);
          await page.screenshot({ path: file });
          await audit(page, `${name} ${dev} ${text} ${theme}`, dev);
        } catch (e) { console.log(`FAILED ${name} ${dev} ${text} ${theme}: ${String(e.message).split("\n")[0]}`); await page.screenshot({ path: path.join(OUT, `FAILED-${name}-${dev}-${text}-${theme}.png`) }).catch(() => {}); }
        await ctx.close();
      }
    }
  }
  await browser.close();
})();
