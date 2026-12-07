// Pictures of the NEW VectoCode screens (Settings in five sections, Ready to build?, Under the hood in four) drawn by the REAL app against the REAL server
// with the pretend GitHub (see scripts/e2e.sh for the variables). No pretend routes. Two sizes at deviceScaleFactor 2: phone 412x915 and laptop 1280x800.
//   E2E_PORT=3177 E2E_DATA=<data folder> node tests/vc-final-shots.js [outdir]      (env ONLY=name,name to take some)
// It seeds one project from the pretend repo (things to decide, a deploy, what the team knows, a key, two open asks, a Max run) and an empty one.
// A key's "Saved, but <service> said no" cannot come from a sandbox with no network, so one row is set to that status straight in the keys file (pictures only).
const fs = require("fs"), path = require("path"), { chromium } = require("playwright");
const H = require("./e2e/helpers");
const OUT = process.argv[2] || "/mnt/project-files/vectocode/settings-rethink/final";
fs.mkdirSync(OUT, { recursive: true });
const ONLY = (process.env.ONLY || "").split(",").filter(Boolean);
const vc = (m, p, b) => H.api(m, `/api/vc/${p}`, b);
const REPO = "acme-test/coaching-site";
const SIZE = { phone: { width: 412, height: 915 }, laptop: { width: 1280, height: 800 } };

async function seed(browser) {
  await H.api("PUT", "/api/settings", { first_run_done: "1" });
  const page = await H.newPage(browser, "desktop");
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
  // The copy's files are saved (as the app saves them) so the deploy below has something to send.
  for (const g of [["add", "-A"], ["-c", "user.name=Roberto", "-c", "user.email=roberto@example.com", "commit", "-qm", "Start the booking page", "--allow-empty"]]) require("child_process").spawnSync("git", g, { cwd: dir });
  for (const p of (await vc("GET", "projects")).body.projects) await vc("DELETE", `projects/${p.id}`);
  // A project's team chat stays when the project is deleted and a new one needs a free name: clear the ones an earlier run of this script left on this test server.
  const gl = (await H.api("GET", "/api/groups")).body; for (const g of Array.isArray(gl) ? gl : gl.groups || []) if (/^(Coaching site|Workshop notes) team( \d)?$/.test(g.name)) await H.api("DELETE", `/api/groups/${g.id}`);
  const main = (await vc("POST", "projects", { name: "Coaching site", repo: REPO })).body;
  const empty = (await vc("POST", "projects", { name: "Workshop notes" })).body;
  const roles = Object.fromEntries((await vc("GET", `projects/${main.id}/roles`)).body.roles.map((r) => [r.role, r.bots]));
  const builder = roles.builder[0], lead = roles.lead[0];
  const bn = async (id) => ((await H.api("GET", "/api/bots")).body.find((b) => b.id === id) || {}).name;
  // The team chat starts once a Lead and one more Bot are on the team: put them there by hand, as a drag would.
  await vc("PUT", `projects/${main.id}/roles/lead`, { bot_id: lead, on: true });
  await vc("PUT", `projects/${main.id}/roles/builder`, { bot_id: builder, on: true });
  await vc("POST", `projects/${main.id}/roles/confirm`);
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
  await vc("PATCH", `projects/${main.id}/settings`, { environment: { network: "limited", allow: ["api.github.com", "fonts.googleapis.com"], vars: [{ name: "SITE_NAME", value: "Coaching site" }], setup_script: "npm install\nnpm run build" }, general: { description: "My coaching site, in English and Spanish." }, memory: { notes: "Keep the tone warm and plain. No jargon." } });
  // Keys: one the app can name and could not test, one the service refused (set in the keys file: no network here), and a Bot that asks for a voice key.
  await vc("PUT", `projects/${main.id}/secrets/OPENAI_API_KEY`, { value: "sk-proj-0123456789abcdef-dummy-never-shown" });
  await vc("PUT", `projects/${main.id}/secrets/FISH_AUDIO_API_KEY`, { value: "0123456789abcdef0123456789abcdef", service: "Fish Audio" });
  const db = path.join(process.env.E2E_DATA, "data", "vectocode-env.sqlite");
  const py = require("child_process").spawnSync("python3", ["-c", "import sqlite3,sys; c=sqlite3.connect(sys.argv[1], timeout=10); c.execute(\"UPDATE secrets SET status='refused' WHERE project_id=? AND name='FISH_AUDIO_API_KEY'\", (sys.argv[2],)); c.commit()", db, main.id]);
  if (py.status) console.log("could not set the refused status:", String(py.stderr));
  const need = H.botctl(builder, "code", "need", "--project", main.id, "--what", "a map key", "--service", "Acme Maps", "--get-url", "https://acme-maps.dev/account/keys");
  if (need.code) console.log("need:", need.out);
  const gid = (await vc("GET", `projects/${main.id}`)).body.group_id;
  await H.api("POST", `/api/groups/${gid}/messages`, { text: `@${await bn(lead)} Please make the Book now button bigger and check it on a phone.` });
  await H.waitFor(async () => ((await H.api("GET", `/api/groups/${gid}`)).body.messages || []).some((m) => m.authorId), { timeout: 45000, what: "the Lead to answer" }).catch(() => console.log("no Lead answer"));
  return { main, empty, gid };
}

// What a person would call wrong: the page scrolls sideways, a word is cut with dots, text sticks out of its box, a small tap area, English in Spanish mode.
async function audit(page, label, lang) {
  const bad = await page.evaluate(([lng]) => {
    const out = [];
    if (document.documentElement.scrollWidth > innerWidth + 1) out.push("page scrolls sideways");
    const root = document.querySelector(".vx") || document.body;
    root.querySelectorAll("*").forEach((e) => {
      if (!e.getClientRects().length || e.closest("svg")) return;
      const cs = getComputedStyle(e), r = e.getBoundingClientRect();
      if (cs.textOverflow === "ellipsis" && e.scrollWidth > e.clientWidth + 1) out.push(`ellipsis: ${(e.className || e.tagName)} "${e.textContent.trim().slice(0, 24)}"`);
      if (r.width && r.right > innerWidth + 1 && !e.closest(".ch-ddm, .vx-tabs, .vx-strip")) out.push(`past the right edge: ${e.tagName}.${e.className} "${(e.textContent || "").trim().slice(0, 14)}"`);
      if (e.matches(".kx-st") && r.height > 30) out.push(`status wraps: "${e.textContent.trim()}"`);
    });
    if (lng === "es") {
      const EN = /\b(Back to|Save changes|Saved, not tested|Ready to build|Optional|Set up|Paste a key|Spending|Advanced|Keys and apps|What the team knows|Basics|Under the hood|History|Activity|Terminal output|Start terminal|Run one command|Today|All time|By Bot|Network access|Where it runs|Max mode|Helpers|Likely cost|Recent runs|Stop all|Proposals|Versions|Checks|Needed|Working|Open the team|Settings)\b/;
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      for (let n = walker.nextNode(); n; n = walker.nextNode()) { const el = n.parentElement; if (!el || !el.getClientRects().length || /^(SCRIPT|STYLE)$/.test(el.tagName) || el.closest("pre, code, .ch-term")) continue; const s = n.textContent.trim(); if (s && EN.test(s)) out.push(`English in Spanish mode: "${s.slice(0, 40)}"`); }
      for (const el of root.querySelectorAll("[aria-label],[title],[placeholder]")) { if (!el.getClientRects().length) continue; for (const a of ["aria-label", "title", "placeholder"]) { const v = el.getAttribute(a); if (v && EN.test(v)) out.push(`English in ${a} (Spanish mode): "${v.slice(0, 40)}"`); } }
    }
    return [...new Set(out)];
  }, [lang]);
  if (bad.length) console.log(`  ${label}:\n    ${bad.slice(0, 12).join("\n    ")}`);
  return bad.length;
}

(async () => {
  const browser = await chromium.launch();
  const { main, empty } = await seed(browser);
  const settle = (p, ms = 700) => p.waitForTimeout(ms);
  async function open(p, project, pane) {
    await p.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); });
    await p.locator(`[data-vc="open"][data-id="${project.id}"]`).click();
    await p.locator(".vx-role").first().waitFor({ state: "attached", timeout: 10000 });
    await settle(p, 800);
    if (pane) { await p.click(`[data-vc="pane"][data-pane="${pane}"]`).catch(() => {}); await settle(p, 300); }
  }
  // The project's pane on a laptop shows beside the chat; the menu folds the team so the pane has room.
  async function projectPane(p, dev, tab) {
    await open(p, main, dev === "phone" ? "art" : null);
    if (dev === "laptop" && (await p.locator(".vx-faces-col").count()) === 0) await p.click('[data-vc="fold"]').catch(() => {});
    await p.click(dev === "phone" ? ".vx-tabdd .ch-dd" : `.vx-tab[data-tab="${tab}"]`).catch(() => {});
    if (dev === "phone") { await p.locator(`.vx-tabdd [data-tab="${tab}"]`).click(); }
    await settle(p, 900);
  }
  const hoodOn = (p) => p.evaluate((id) => localStorage.setItem(`vb-vx-hood-${id}`, "on"), main.id);
  async function settings(p, dev, section) {
    await open(p, main, dev === "phone" ? "chat" : null);
    await p.click('[data-vc="settings"]'); await p.locator(".sx").waitFor();
    if (section) { await p.click(`.sx-item[data-sec="${section}"]`); await settle(p, 900); } else await settle(p, 500);
  }
  // The pretend Limited network setting needs a helper this machine does not have, so a live shell only starts with Full. The live pictures use Full; every other picture has the Limited seeded above.
  async function hood(p, dev, section, seg, net = "limited") {
    await vc("PATCH", `projects/${main.id}/settings`, { environment: { network: net } });
    await hoodOn(p);
    await open(p, main, dev === "phone" ? "art" : null);
    if (dev === "laptop" && (await p.locator(".vx-faces-col").count()) === 0) await p.click('[data-vc="fold"]').catch(() => {});
    if (dev === "phone") { await p.click(".vx-tabdd .ch-dd"); await p.locator('.vx-tabdd [data-tab="hood"]').click(); } else await p.click('.vx-tab[data-tab="hood"]');
    await p.locator("#ch-dd").waitFor(); await settle(p, 500);
    if (section) { await p.click("#ch-dd"); await p.click(`#ch-pl-${section}`); await settle(p, 600); }
    if (seg) { await p.click(`[data-seg="${seg}"]`); await settle(p, 700); }
  }
  const SHOTS = [
    // [file, device, theme, lang, drive]
    ["01-settings-sections-phone-light", "phone", "light", "en", (p, d) => settings(p, d)],
    ["02-keys-laptop-light", "laptop", "light", "en", (p, d) => settings(p, d, "keys")],
    ["02-keys-laptop-dark", "laptop", "dark", "en", (p, d) => settings(p, d, "keys")],
    ["02-keys-phone-light", "phone", "light", "en", (p, d) => settings(p, d, "keys")],
    ["02-keys-phone-light-es", "phone", "light", "es", (p, d) => settings(p, d, "keys")],
    ["03-team-knows-phone-light", "phone", "light", "en", (p, d) => settings(p, d, "know")],
    ["03-team-knows-laptop-light", "laptop", "light", "en", (p, d) => settings(p, d, "know")],
    ["04-spending-max-phone-light", "phone", "light", "en", async (p, d) => { await settings(p, d, "spend"); await p.locator(".cp-lab", { hasText: /^Max mode$/ }).evaluate((e, ph) => { e.style.scrollMarginTop = ph ? "66px" : "12px"; e.scrollIntoView({ block: "start" }); }, d === "phone"); }],
    ["04-spending-max-laptop-light", "laptop", "light", "en", async (p, d) => { await settings(p, d, "spend"); await p.locator(".cp-lab", { hasText: /^Max mode$/ }).evaluate((e, ph) => { e.style.scrollMarginTop = ph ? "66px" : "12px"; e.scrollIntoView({ block: "start" }); }, d === "phone"); }],
    ["04-spending-top-phone-light", "phone", "light", "en", (p, d) => settings(p, d, "spend")],
    ["05-advanced-phone-light", "phone", "light", "en", (p, d) => settings(p, d, "adv")],
    ["06-ready-laptop-light", "laptop", "light", "en", (p, d) => projectPane(p, d, "env")],
    ["06-ready-phone-light", "phone", "light", "en", (p, d) => projectPane(p, d, "env")],
    ["06-ready-phone-light-es", "phone", "light", "es", (p, d) => projectPane(p, d, "env")],
    ["06-ready-laptop-dark", "laptop", "dark", "en", (p, d) => projectPane(p, d, "env")],
    ["07-hood-menu-laptop-light", "laptop", "light", "en", async (p, d) => { await hood(p, d); await p.click("#ch-dd"); await settle(p, 300); }],
    ["07-hood-menu-phone-dark", "phone", "dark", "en", async (p, d) => { await hood(p, d); await p.click("#ch-dd"); await settle(p, 300); }],
    ["08-terminal-idle-laptop-light", "laptop", "light", "en", (p, d) => hood(p, d, "terminal")],
    ["08-terminal-idle-phone-light", "phone", "light", "en", (p, d) => hood(p, d, "terminal")],
    ["08-terminal-live-laptop-light", "laptop", "light", "en", async (p, d) => { await hood(p, d, "terminal", null, "full"); await live(p); }],
    ["08-terminal-live-phone-light", "phone", "light", "en", async (p, d) => { await hood(p, d, "terminal", null, "full"); await live(p); }],
    ["10-deploy-places-phone-light", "phone", "light", "en", async (p, d) => { await projectPane(p, d, "deploy"); await p.locator(".cp-pick").first().scrollIntoViewIfNeeded(); await settle(p, 300); }],
    ["10-deploy-places-phone-light-es", "phone", "light", "es", async (p, d) => { await projectPane(p, d, "deploy"); await p.locator(".cp-pick").first().scrollIntoViewIfNeeded(); await settle(p, 300); }],
    ["10-deploy-places-laptop-dark", "laptop", "dark", "en", async (p, d) => { await projectPane(p, d, "deploy"); await p.locator(".cp-pick").last().evaluate((e) => e.scrollIntoView({ block: "end" })); await settle(p, 300); }],
    ["09-history-proposals-laptop-light", "laptop", "light", "en", (p, d) => hood(p, d, "history", "prs")],
    ["09-history-changes-laptop-light", "laptop", "light", "en", (p, d) => hood(p, d, "history", "history")],
    ["09-history-versions-laptop-light", "laptop", "light", "en", (p, d) => hood(p, d, "history", "branches")],
    ["09-history-checks-laptop-light", "laptop", "light", "en", (p, d) => hood(p, d, "history", "checks")],
    ["09-activity-phone-light", "phone", "light", "en", (p, d) => hood(p, d, "activity")],
  ];
  async function live(p) {
    await p.click('[data-act="start"]');
    await p.locator("#ch-li").waitFor({ timeout: 15000 });
    await p.fill("#ch-li", "echo hello from the real terminal && pwd"); await p.keyboard.press("Enter");
    await p.waitForFunction(() => /^hello from the real terminal\s*$/m.test((document.querySelector("#ch-term") || {}).textContent || ""), null, { timeout: 15000 }).catch(() => console.log("  the live terminal did not echo the command"));
    await p.evaluate(() => { for (let e = document.querySelector("#ch-lf"); e; e = e.parentElement) if (e.scrollHeight > e.clientHeight + 2 && /auto|scroll/.test(getComputedStyle(e).overflowY)) e.scrollTop = e.scrollHeight; }); // the pane scrolls: end of it, so the last button is whole await settle(p, 500);
  }
  let issues = 0;
  for (const [name, dev, theme, lang, drive] of SHOTS) {
    if (ONLY.length && !ONLY.some((o) => name.startsWith(o))) continue;
    const ctx = await browser.newContext({ viewport: SIZE[dev], deviceScaleFactor: 2, hasTouch: dev === "phone", isMobile: dev === "phone", locale: lang === "es" ? "es-MX" : "en-US", extraHTTPHeaders: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    await ctx.addInitScript(([lg, th]) => { try { localStorage.setItem("mb-lang", lg); localStorage.setItem("mb-theme", th); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} }, [lang, theme]);
    const page = await ctx.newPage();
    page.on("pageerror", (e) => console.log("PAGE ERROR", name, e.message));
    await H.openApp(page, "view=code");
    await page.evaluate(([th, lg]) => { document.documentElement.dataset.theme = th; }, [theme, lang]);
    try {
      await drive(page, dev);
      await page.mouse.move(0, 0); await settle(page, 400);
      issues += await audit(page, name, lang);
      await page.screenshot({ path: path.join(OUT, name + ".png") });
    } catch (e) { console.log(`FAILED ${name}: ${String(e.message).split("\n")[0]}`); await page.screenshot({ path: path.join(OUT, `FAILED-${name}.png`) }).catch(() => {}); issues++; }
    await ctx.close();
  }
  await browser.close();
  console.log("done, pictures with something to look at:", issues);
})();
