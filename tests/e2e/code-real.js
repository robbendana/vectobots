const { vcTab, hoodPick } = require("../vc-pick");
// The Code screen against the REAL server (no pretend routes): projects with and without a repo, the six roles, the Builder rule, To decide items made
// with `botctl code decision`, Settings (five sections), keys that are never shown, Deploy (needs, then GitHub only after the confirm tap), Where it
// runs, What the team knows, Max mode, the team chat and Talk to the Lead. Runs after tests/e2e/code.js (which uses tests/fixtures/vc-mock.js).
// GitHub is the pretend one (scripts/fake-github.js) and E2E_DATA (set by scripts/e2e.sh) is the server's data folder, so a change can be made in the repo copy.
const fs = require("fs");
const path = require("path");
const os = require("os");

const FAKE_SPEECH = `(() => {
  window.__sr = null;
  window.SpeechRecognition = class { start() { window.__sr = this; } stop() { setTimeout(() => this.onend && this.onend(), 5); } abort() { this.stop(); } };
  window.webkitSpeechRecognition = window.SpeechRecognition;
  window.__say = (t) => window.__sr && window.__sr.onresult({ resultIndex: 0, results: [Object.assign([{ transcript: t }], { isFinal: true })] });
  const syn = { speaking: false, pending: false, speak(u) { u.onstart && u.onstart(); setTimeout(() => u.onend && u.onend(), 200); }, cancel() {}, getVoices() { return []; }, addEventListener() {} };
  Object.defineProperty(window, "speechSynthesis", { value: syn });
  window.SpeechSynthesisUtterance = class { constructor(t) { this.text = t; } };
})();`;

module.exports = (t, H) => {
  const vc = (m, p, b, o) => H.api(m, `/api/vc/${p}`, b, o);
  const asBot = { noAuth: true, headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } };
  const stamp = () => String(Date.now() % 1000000);
  const REPO = "acme-test/coaching-site";

  async function openCode(ctx, size, hash = "view=code") {
    const page = await ctx.newPage(size);
    await H.openApp(page, hash);
    if (!hash) await page.evaluate(() => MB.openView("code"));
    await page.locator(".vx").first().waitFor({ timeout: 10000 });
    return page;
  }
  // The project tabs: in view on a laptop, one dropdown on a phone.
  async function vcTab(page, id) {
    const dd = page.locator(".vx-tabdd .ch-dd");
    if (await dd.isVisible().catch(() => false)) { await dd.click(); await page.locator(`.vx-tabdd [data-tab="${id}"]`).click(); }
    else await page.locator(`.vx-tab[data-tab="${id}"]`).click();
  }
  // A project made through the screen. repo "" is "Start empty".
  async function createInScreen(page, name, repo = "") {
    await page.locator('[data-vc="new"]').first().click();
    await page.fill("#vx-newname", name);
    await page.locator(`[data-vc="repo"][data-repo="${repo}"]`).waitFor({ timeout: 8000 });
    await page.click(`[data-vc="repo"][data-repo="${repo}"]`);
    await page.click("#vx-create");
    await page.locator(".vx-role").first().waitFor({ state: "attached", timeout: 10000 });
    const p = (await vc("GET", "projects")).body.projects.find((x) => x.name === name);
    if (!p) throw new Error(`the project ${name} was not made`);
    return p;
  }
  const roleBots = async (id) => Object.fromEntries(((await vc("GET", `projects/${id}/roles`)).body.roles || []).map((r) => [r.role, r.bots]));
  const botName = async (id) => ((await H.api("GET", "/api/bots")).body.find((b) => b.id === id) || {}).name;
  const reopen = async (page, id) => { await page.evaluate((x) => { location.hash = "#view=code"; MB.openView("code"); }, id); await page.locator(`[data-vc="open"][data-id="${id}"]`).click(); await page.locator(".vx-role").first().waitFor({ state: "attached", timeout: 10000 }); };

  // Signs in to the pretend GitHub (once) and copies the pretend repo, so a project can start from it.
  let copyId = null;
  async function withRepo(page) {
    if ((await H.api("GET", "/api/github/status")).body.state !== "connected") {
      await page.evaluate(() => MB.openApps("github"));
      await page.waitForSelector("#apps:not([hidden]) .gh", { state: "visible", timeout: 10000 });
      await Promise.all([page.waitForURL(/github=connected/, { timeout: 20000 }).catch(() => {}), page.locator("#apps [data-gh=setup], #apps [data-gh=signin]").first().click()]);
      await page.waitForSelector("#apps:not([hidden]) .gh-list", { state: "visible", timeout: 20000 });
      await page.evaluate(() => MB.closeApps?.());
    }
    const list = (await H.api("GET", "/api/code/projects")).body.projects || [];
    let c = list.find((p) => p.repo === REPO && p.status === "ready");
    if (!c) {
      const r = await H.api("POST", "/api/code/projects", { repo: REPO });
      if (!r.ok) throw new Error(`copy: ${r.status} ${JSON.stringify(r.body)}`);
      c = await H.waitFor(async () => ((await H.api("GET", "/api/code/projects")).body.projects || []).find((p) => p.repo === REPO && p.status === "ready"), { timeout: 30000, what: "the repo copy to be ready" });
    }
    copyId = c.id;
    return c;
  }
  const copyDir = () => {
    if (!process.env.E2E_DATA) H.skip("E2E_DATA is not set (run through scripts/e2e.sh)");
    return path.join(process.env.E2E_DATA, "data", "code", copyId, "repo");
  };

  async function decide(botId, project, title, ...more) {
    const r = H.botctl(botId, "code", "decision", "--project", project, "--title", title, ...more);
    if (r.code !== 0) throw new Error(`botctl code decision: ${r.out}`);
  }

  t("code-real", "a Bot cannot approve, reject, deploy or change roles; only the person's calls work", async () => {
    const made = await vc("POST", "projects", { name: `Rules ${stamp()}` });
    if (!made.ok) throw new Error(`create ${made.status} ${JSON.stringify(made.body)}`);
    const id = made.body.id, roles = await roleBots(id), builder = roles.builder[0];
    await decide(builder, id, "Check the rules");
    const did = (await vc("GET", `projects/${id}/decisions`)).body.decisions[0].id;
    for (const [m, p, b] of [["POST", `projects/${id}/roles/autofill`], ["POST", `projects/${id}/roles/confirm`], ["PUT", `projects/${id}/roles/tester`, { bot_id: builder, on: true }], ["POST", `decisions/${did}/approve`, {}], ["POST", `decisions/${did}/reject`, {}], ["POST", `projects/${id}/deploy`, { target: "github", confirm: "github" }], ["GET", `projects/${id}/deploy`], ["PUT", `projects/${id}/secrets/TOKEN_X`, { value: "nope" }], ["POST", `projects/${id}/max/stop-all`], ["POST", `projects`, { name: "x" }]]) {
      const r = await vc(m, p, b, asBot);
      if (r.status !== 403) throw new Error(`a Bot's ${m} ${p} should be 403, got ${r.status}`);
    }
    if ((await vc("POST", `projects/${id}/deploy`, { target: "github", confirm: "github" }, asBot)).body?.error !== "Only you can deploy.") throw new Error("the Bot's deploy answer should say who can deploy");
    // The second lock: a write that comes from a page of another site is refused (Origin or Sec-Fetch-Site), the app's own page works,
    // and a plain program with neither header (botctl, curl) is allowed.
    const from = (h) => vc("POST", `decisions/${did}/approve`, {}, { headers: h });
    for (const h of [{ Origin: "https://evil.example" }, { "Sec-Fetch-Site": "cross-site" }, { Origin: "null" }]) {
      const x = await from(h);
      if (x.status !== 403 || !/another site/.test(x.body.error || "")) throw new Error(`a write from ${JSON.stringify(h)} should be 403, got ${x.status} ${JSON.stringify(x.body)}`);
    }
    if ((await vc("GET", `projects/${id}/decisions`, undefined, { headers: { Origin: "https://evil.example" } })).status !== 200) throw new Error("a plain read is not blocked by the lock");
    // as_bot is gone: naming the Builder changes nothing, the person's own tap decides (and the card says "user").
    const r = await vc("POST", `decisions/${did}/approve`, { as_bot: builder }, { headers: { Origin: H.BASE, "Sec-Fetch-Site": "same-origin" } });
    if (r.status !== 200 || r.body.decided_by !== "user") throw new Error(`the person's own tap: ${r.status} ${JSON.stringify(r.body)}`);
    await vc("DELETE", `projects/${id}`);
  });

  t("code-real", "new project with no repo, auto-fill, the Builder rule, drag and Choose, Looks good", async (ctx) => {
    const page = await openCode(ctx, "laptop");
    const name = `Empty ${stamp()}`;
    await page.locator(".vx-state, .vx-prow").first().waitFor({ timeout: 10000 });
    const p = await createInScreen(page, name);
    if (p.repo !== null && p.repo !== "") throw new Error(`a project with no repo has repo ${p.repo}`);
    await page.locator(".vx-role").first().waitFor({ state: "attached" });
    if ((await page.locator(".vx-role").count()) !== 6) throw new Error("six roles expected");
    for (const w of ["Lead", "Designer", "Builder", "Reviewer", "Tester", "Red Team"]) if (!(await page.locator(".vx-role .vx-rt", { hasText: new RegExp(`^${w}$`) }).count())) throw new Error(`no ${w}`);
    if (!(await page.locator(".vx-look", { hasText: "Looks good" }).isVisible())) throw new Error("the Looks good card should show until confirmed");
    // Auto-fill (made by the server when the project was made; the button runs it again and keeps what is there).
    const before = await roleBots(p.id);
    if (Object.values(before).some((b) => !b.length)) throw new Error(`auto-fill left a job empty: ${JSON.stringify(before)}`);
    const auto = page.waitForResponse((r) => /roles\/autofill/.test(r.url()) && r.status() === 200);
    await page.locator('[data-vc="autofill"]').click(); await auto;
    // Choose: the Builder's Bot as Reviewer is refused in plain words.
    const builder = before.builder[0], builderName = await botName(builder);
    await page.locator('[data-vc="choose"][data-role="reviewer"]').click();
    await page.locator(".k-pop .k-mi", { hasText: builderName }).first().click();
    await page.locator(".vx-rule").first().waitFor({ timeout: 6000 });
    const rule = await page.locator(".vx-rule").first().innerText();
    if (!/Builder cannot check its own work/.test(rule)) throw new Error(`the rule sentence: ${rule}`);
    page.errors.length = 0; // the 409 is the rule, answered in words
    if ((await roleBots(p.id)).reviewer.includes(builder)) throw new Error("the Builder became its own Reviewer");
    // Drag the Builder's chip onto Red Team: refused the same way.
    await page.locator(`.vx-chip[data-bot="${builder}"]`).dragTo(page.locator('.vx-role[data-role="red_team"]'));
    await H.waitFor(async () => !(await roleBots(p.id)).red_team.includes(builder), { what: "Red Team to stay without the Builder" });
    await page.waitForTimeout(500); page.errors.length = 0;
    // Drag another Bot onto Tester: allowed.
    const other = (await H.api("GET", "/api/bots")).body.find((b) => !b.hidden && b.id !== builder);
    await page.locator(`.vx-chip[data-bot="${other.id}"]`).dragTo(page.locator('.vx-role[data-role="tester"]'));
    await H.waitFor(async () => (await roleBots(p.id)).tester.includes(other.id), { what: "the dragged Bot to hold the Tester job" });
    // Looks good, then a change clears it.
    await page.locator('[data-vc="confirm"]:not([disabled])').click();
    await page.locator(".vx-look").waitFor({ state: "detached", timeout: 6000 });
    if (!(await vc("GET", `projects/${p.id}/roles`)).body.confirmed) throw new Error("Looks good was not saved");
    await page.locator('[data-vc="choose"][data-role="designer"]').click();
    await page.locator(".k-pop .k-mi").first().click();
    await page.waitForTimeout(600);
    // The list shows the project and where it stands; fold the team to faces and back.
    await page.click('.vx-team [data-vc="fold"]'); await page.locator(".vx-tstrip").waitFor({ state: "visible" });
    await page.click(".vx-tstrip"); await page.locator(".vx-rolelist").waitFor();
    await vc("DELETE", `projects/${p.id}`);
  });

  t("code-real", "To decide: items from botctl, Approve, Ask for changes (a note is needed), Reject, the count in the list", async (ctx) => {
    const page = await openCode(ctx, "laptop");
    const name = `Decide ${stamp()}`;
    const p = await createInScreen(page, name);
    const builder = (await roleBots(p.id)).builder[0];
    await decide(builder, name, "Make the button bigger", "--kind", "change", "--summary", "The Book now button is easier to tap.", "--file", "index.html:+3-1", "--file", "style.css:+8-2");
    await decide(builder, name, "A calmer colour set", "--kind", "design", "--summary", "Three options for the blue.");
    await decide(builder, name, "Plan for the booking page", "--kind", "plan");
    await reopen(page, p.id);
    await page.locator(".vx-dec").first().waitFor({ timeout: 10000 });
    if ((await page.locator(".vx-dec").count()) !== 3) throw new Error("three things to decide expected");
    // The Bot's own file list is a claim, not a fact: the card shows no count of files (a count comes only from git or GitHub).
    if (await page.locator(".vx-dec", { hasText: "Make the button bigger" }).locator("text=/\\d+ files?/").count()) throw new Error("a card must not show the Bot's own file count");
    // Ask for changes needs a note.
    const card = (title) => page.locator(".vx-dec", { hasText: title });
    await card("A calmer colour set").locator('[data-vc="ask"]').click();
    await card("A calmer colour set").locator('[data-vc="send-act"]').click();
    await page.locator(".vx-dec .vx-err", { hasText: "Write what should change" }).waitFor();
    await page.fill("textarea.vx-note", "Make the blue a little darker");
    await card("A calmer colour set").locator('[data-vc="send-act"]').click();
    await H.waitFor(async () => (await vc("GET", `projects/${p.id}/decisions`)).body.decisions.some((d) => d.title === "A calmer colour set" && d.status === "changes" && d.note === "Make the blue a little darker"), { what: "the changes to be saved" });
    await H.waitFor(async () => (await page.locator(".vx-dec").count()) === 2, { what: "the card to leave the list" });
    await card("Make the button bigger").locator('[data-vc="approve"]').click();
    await H.waitFor(async () => (await vc("GET", `projects/${p.id}/decisions`)).body.decisions.some((d) => d.title === "Make the button bigger" && d.status === "approved" && d.decided_by), { what: "Approve to be saved" });
    await card("Plan for the booking page").locator('[data-vc="reject"]').click();
    await card("Plan for the booking page").locator('[data-vc="send-act"]').click();
    await H.waitFor(async () => (await vc("GET", `projects/${p.id}/decisions`)).body.decisions.some((d) => d.title === "Plan for the booking page" && d.status === "rejected"), { what: "Reject to be saved" });
    await page.locator(".vx-state, .vx-h3", { hasText: /Nothing/ }).first().waitFor({ timeout: 6000 });
    // The list: nothing waits any more.
    await page.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); });
    await page.locator(".vx-prow", { hasText: name }).waitFor({ timeout: 8000 });
    if (/to decide/.test(await page.locator(".vx-prow", { hasText: name }).innerText())) throw new Error("the list still counts things to decide");
    await vc("DELETE", `projects/${p.id}`);
  });

  t("code-real", "a project from a repo: Changes with + and - signs, Preview of the page, Choose in New project lists the copy", async (ctx) => {
    const page = await openCode(ctx, "laptop");
    await withRepo(page);
    const dir = copyDir();
    const index = path.join(dir, "index.html"), was = fs.readFileSync(index, "utf8");
    fs.writeFileSync(index, "<h1>Coaching site</h1>\n<p>Book a free call</p>\n");
    try {
      const name = `Repo ${stamp()}`;
      await page.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); });
      const p = await createInScreen(page, name, REPO);
      if (p.repo !== REPO) throw new Error(`the project repo is ${p.repo}`);
      await vcTab(page, "changes");
      await page.locator('[data-vc="file"]').first().click();
      await page.locator(".vx-dl.add .vx-sg", { hasText: "+" }).first().waitFor({ timeout: 8000 });
      await page.locator(".vx-dl.add", { hasText: "Book a free call" }).first().waitFor();
      await vcTab(page, "preview");
      const frame = page.frameLocator(".vx-frame iframe");
      await frame.locator("h1", { hasText: "Coaching site" }).waitFor({ timeout: 10000 });
      await page.click('[data-vc="pvw"][data-w="phone"]');
      await page.locator(".vx-frame.phone").waitFor();
      await vc("DELETE", `projects/${p.id}`);
    } finally { fs.writeFileSync(index, was); }
  });

  t("code-real", "Settings: the five sections, a saved name, a key whose value is never shown", async (ctx) => {
    const page = await openCode(ctx, "laptop");
    const name = `Settings ${stamp()}`;
    const p = await createInScreen(page, name);
    await page.locator('[data-vc="settings"]').click();
    await page.locator(".sx").waitFor({ timeout: 8000 });
    const secs = await page.locator(".sx-item .sx-w").allInnerTexts();
    if (secs.join() !== "Basics,Keys and apps,What the team knows,Spending,Advanced") throw new Error(`sections: ${secs}`);
    if ((await page.locator(".sx-back").count()) !== 0 || (await page.locator(".vx-iback").count()) !== 1) throw new Error("there must be one back arrow, in the page header");
    // Basics: the name, what it is for and the colour are saved through the settings route.
    await page.fill("#cp-name", `${name} renamed`);
    await page.fill("#cp-desc", "A site for my coaching");
    await page.locator('.cp-dot[aria-label="Teal"]').click();
    await page.locator('[data-act="save-gen"]:not([disabled])').click();
    await H.waitFor(async () => { const g = (await vc("GET", `projects/${p.id}/settings`)).body.general; return g.name === `${name} renamed` && g.description === "A site for my coaching" && g.color === "#2bb3d9"; }, { what: "Basics to be saved" });
    // What the team knows: the notes (and the files and folders under them).
    await page.click('.sx-item[data-sec="know"]');
    await page.fill("#cp-notes", "Always say Book a free call");
    await page.locator('[data-act="save-mem"]:not([disabled])').click();
    await H.waitFor(async () => (await vc("GET", `projects/${p.id}/settings`)).body.memory.notes === "Always say Book a free call", { what: "the notes to be saved" });
    await page.locator(".sx-body .cp-card, .sx-body .cp-btns.cp-three").first().waitFor();
    // Keys and apps > Advanced: a setting and a key by name. Network access (the terminal obeys it) is in Settings > Advanced; the setup script is not on the screen (nothing reads it).
    await page.click('.sx-item[data-sec="keys"]');
    await page.locator("#kx-key").waitFor();
    await page.click('[data-act="adv"]');
    await page.locator("#kx-name").waitFor();
    // The name box hints by kind: a key (a token is a secret) says API_TOKEN, a setting says SITE_NAME.
    if ((await page.locator("#kx-name").getAttribute("placeholder")) !== "Name, like API_TOKEN") throw new Error("the key name box hint is wrong");
    await page.click('[data-act="kind"][data-k="var"]');
    if ((await page.locator("#kx-name").getAttribute("placeholder")) !== "Name, like SITE_NAME") throw new Error("the setting name box needs its own hint");
    await page.fill("#kx-name", "site_name"); await page.fill("#kx-val", "My Site");
    await page.locator('[data-act="name-add"]').click();
    await page.locator(".kx-arow", { hasText: "SITE_NAME" }).first().waitFor();
    for (const gone of ["Setup script", "Bots use secrets without seeing them", "Bots do not get them yet"]) if ((await page.locator(".sx").innerText()).includes(gone)) throw new Error(`"${gone}" must not be on the screen`);
    const SECRET = `s3cr3t-${stamp()}-value`;
    await page.click('[data-act="kind"][data-k="key"]');
    await page.fill("#kx-name", "api_token"); await page.fill("#kx-val", SECRET);
    if ((await page.locator("#kx-val").getAttribute("type")) !== "password") throw new Error("the key box must be a password box");
    await page.locator('[data-act="name-add"]').click();
    await page.locator(".cp-status", { hasText: "Saved" }).first().waitFor({ timeout: 6000 });
    await page.locator(".kx-arow", { hasText: "API_TOKEN" }).waitFor();
    // The value is nowhere: not on the page, not in the boxes, not in what the server returns, not in storage.
    const dom = await page.evaluate(() => document.documentElement.outerHTML + [...document.querySelectorAll("input,textarea")].map((e) => e.value).join(" "));
    if (dom.includes(SECRET)) throw new Error("the key value is on the page");
    const store = await page.evaluate(() => JSON.stringify(localStorage) + JSON.stringify(sessionStorage));
    if (store.includes(SECRET)) throw new Error("the key value is in browser storage");
    for (const route of ["settings", "secrets", "keys", "deploy", "usage", ""]) { if (JSON.stringify((await vc("GET", `projects/${p.id}/${route}`)).body).includes(SECRET)) throw new Error(`/${route} returns the key`); }
    const st = (await vc("GET", `projects/${p.id}/settings`)).body.environment;
    if (!st.secrets.some((k) => k.name === "API_TOKEN") || st.secrets.some((k) => "value" in k)) throw new Error(`secrets: ${JSON.stringify(st.secrets)}`);
    if (!st.vars.some((v) => v.name === "SITE_NAME")) throw new Error(`env: ${JSON.stringify(st)}`);
    await page.locator('[data-act="rm"][data-n="API_TOKEN"]').click();
    await page.locator('[data-act="rm-yes"]').click();
    await H.waitFor(async () => !(await vc("GET", `projects/${p.id}/secrets`)).body.secrets.length, { what: "the key to be removed" });
    // Spending (the figures and Max mode) and Advanced (Where it runs, Network access).
    await page.click('.sx-item[data-sec="spend"]');
    await page.locator(".cp-t", { hasText: "Today" }).waitFor();
    await page.locator(".cp-t", { hasText: "Likely cost" }).waitFor();
    await page.click('.sx-item[data-sec="adv"]');
    await page.locator('[data-act="where"][data-k="server"]').waitFor();
    await page.locator('[data-act="net"][data-k="limited"]').waitFor();
    await vc("DELETE", `projects/${p.id}`);
  });

  t("code-real", "Where it runs, What the team knows (text file, photo, Drive folder) and Max mode, from the Ready to build? list, Settings and the Max button", async (ctx) => {
    const page = await openCode(ctx, "laptop");
    const p = await createInScreen(page, `Parts ${stamp()}`);
    // Setup is "Ready to build?"; its rows open the right place: What the team knows opens that Settings section.
    await vcTab(page, "env");
    await page.locator("#vx-abody .cp-h", { hasText: "Ready to build?" }).waitFor({ timeout: 8000 });
    if ((await page.locator("#vx-abody .kx-ready").count()) !== 5) throw new Error("five rows expected in Ready to build?");
    await page.locator('#vx-abody .kx-ready[data-id="know"]').click();
    await page.locator('.sx-item.on[data-sec="know"]').waitFor({ timeout: 8000 });
    // Context
    const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYGD4DwABBAEAHnOcQAAAAABJRU5ErkJggg==", "base64");
    await page.setInputFiles(".sx-body #cp-md", { name: "notes.md", mimeType: "text/markdown", buffer: Buffer.from("# Voice\nWarm and plain.") });
    await page.locator(".sx-body .cp-t", { hasText: "notes.md" }).waitFor({ timeout: 8000 });
    await page.setInputFiles(".sx-body #cp-photo", { name: "logo.png", mimeType: "image/png", buffer: png });
    await page.locator(".sx-body .cp-t", { hasText: "logo.png" }).waitFor({ timeout: 8000 });
    await page.locator('.sx-body [data-act="drive"]').click();
    await page.fill(".sx-body #cp-drive", "https://drive.google.com/drive/folders/1AbCdEfGhIj");
    await page.locator('.sx-body [data-act="drive-add"]').click();
    await H.waitFor(async () => (await vc("GET", `projects/${p.id}/context`)).body.items.length === 3, { what: "three things the team knows" });
    const items = (await vc("GET", `projects/${p.id}/context`)).body.items;
    if (items.map((i) => i.kind).sort().join() !== "drive,md,photo") throw new Error(`kinds: ${items.map((i) => i.kind)}`);
    await page.locator('.sx-body [data-act="rm"]').first().click();
    await page.locator('.sx-body [data-act="rm-yes"]').first().click();
    await H.waitFor(async () => (await vc("GET", `projects/${p.id}/context`)).body.items.length === 2, { what: "an item to be removed" });
    // A photo that is not a photo is refused by the server.
    const bad = await vc("POST", `projects/${p.id}/context`, { kind: "photo", name: "x.png", data_base64: Buffer.from("not a picture").toString("base64") });
    if (bad.status !== 400) throw new Error(`a fake photo should be 400, got ${bad.status}`);
    // Where it runs and Network access are in Settings > Advanced.
    await page.click('.sx-item[data-sec="adv"]');
    // Where it runs: "On my computer" says Not yet and cannot be tapped; the server refuses it too and nothing changes.
    const later = page.locator(".sx-body .cp-later");
    await later.waitFor({ timeout: 6000 });
    if (!(await later.isDisabled()) || !(await later.innerText()).includes("Not yet")) throw new Error("On my computer must say Not yet and be off");
    const put = await vc("PUT", `projects/${p.id}/runs-on`, { where: "computer" });
    if (put.status !== 409) throw new Error(`the server must refuse the computer, got ${put.status}`);
    if (!(await page.locator(".sx-body").innerText()).includes("kept on the server until you deploy")) throw new Error("the true saving sentence is missing");
    if ((await vc("GET", `projects/${p.id}/runs-on`)).body.where !== "server") throw new Error("it moved to the computer");
    // Max mode from the Max button: off by default, so Start waits.
    // The composer's Max button opens Settings on Spending, where Max mode lives (no separate dialog).
    await page.locator('[data-vc="back"]').click();
    await page.locator('[data-vc="max"]').click();
    await page.locator('.sx-item.on[data-sec="spend"]').waitFor({ timeout: 8000 });
    await page.locator('.sx-body [data-act="on"]').waitFor({ timeout: 8000 });
    await page.locator('.sx-body [data-act="start"][disabled]').waitFor();
    await page.locator('.sx-body [data-act="on"]').click();
    await page.locator('.sx-body [data-act="helpers"][data-n="3"]').click();
    await H.waitFor(async () => { const m = (await vc("GET", `projects/${p.id}/max`)).body; return m.on && m.helpers === 3; }, { what: "Max mode to be saved" });
    const est = (await vc("GET", `projects/${p.id}/max/estimate?helpers=3`)).body;
    if (!(est.estimate_usd_high > est.estimate_usd_low) || est.helpers !== 3) throw new Error(`estimate ${JSON.stringify(est)}`);
    await page.locator(".sx-body .cp-fig", { hasText: " to $" }).first().waitFor();
    // The cap is under the highest estimate: Start is off and says why.
    await page.fill("#cp-cap", "1");
    await page.locator('.sx-body .cp-why', { hasText: "above your cap" }).waitFor({ timeout: 6000 });
    await page.locator('.sx-body [data-act="start"][disabled]').waitFor();
    await page.fill("#cp-cap", "50");
    await H.waitFor(async () => (await vc("GET", `projects/${p.id}/max`)).body.cap_usd === 50, { what: "the cap to be saved" });
    if (est.disk_ok) {
      await page.locator('.sx-body [data-act="start"]:not([disabled])').click();
      await page.locator(".sx-body .cp-status", { hasText: "Started" }).waitFor({ timeout: 6000 });
      const runs = (await vc("GET", `projects/${p.id}/max/runs`)).body.runs;
      if (runs.length !== 1 || runs[0].status !== "running" || runs[0].helpers !== 3) throw new Error(`runs ${JSON.stringify(runs)}`);
      const g = (await H.api("GET", `/api/groups/${(await vc("GET", `projects/${p.id}`)).body.group_id}`)).body;
      if (!JSON.stringify(g.messages).includes("3 helpers")) throw new Error("the team chat was not asked to use 3 helpers");
      await page.locator('.sx-body [data-act="stop"]').click();
      await page.locator(".sx-body .cp-status", { hasText: "Stopped" }).waitFor({ timeout: 6000 });
      if ((await vc("GET", `projects/${p.id}/max/runs`)).body.runs[0].status !== "stopped") throw new Error("the run was not marked stopped");
    }
    await vc("DELETE", `projects/${p.id}`);
  });

  t("code-real", "Deploy: nothing goes out while something is needed; GitHub goes out only after the confirm tap", async (ctx) => {
    const page = await openCode(ctx, "laptop");
    await withRepo(page);
    const name = `Deploy ${stamp()}`;
    await page.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); });
    const p = await createInScreen(page, name, REPO);
    const builder = (await roleBots(p.id)).builder[0];
    const posts = [];
    page.on("request", (r) => { if (r.method() === "POST" && /\/deploy$/.test(r.url())) posts.push(r.url()); });
    // A project's Deploy goes straight to GitHub's main line unless the owner chooses a copy. This test checks the copy way (a branch the owner merges).
    if ((await vc("GET", `projects/${p.id}/deploy`)).body.way !== "main") throw new Error("the main line should be the default way");
    if ((await vc("PUT", `projects/${p.id}/deploy/way`, { way: "copy" }, asBot)).status !== 403) throw new Error("a Bot must not choose how a deploy goes");
    await vc("PUT", `projects/${p.id}/deploy/way`, { way: "copy" });
    await vcTab(page, "deploy");
    await page.locator("#vx-abody .cp-h", { hasText: "Deploy" }).waitFor({ timeout: 8000 });
    const needs = await page.locator("#vx-abody .cp-plain").allInnerTexts();
    if (needs.length < 2 || !needs.some((x) => /Looks good/.test(x))) throw new Error(`needs: ${needs}`);
    if (!(await page.locator('#vx-abody [data-act="ask"]').isDisabled())) throw new Error("Deploy must be off while something is needed");
    await page.locator('#vx-abody [data-act="target"]', { hasText: "Vercel" }).locator("text=Connect first").waitFor();
    // The server refuses too, even with the confirm.
    const early = await vc("POST", `projects/${p.id}/deploy`, { target: "github", confirm: "github" });
    if (early.status !== 409) throw new Error(`an early deploy should be 409, got ${early.status}`);
    const noConfirm = await vc("POST", `projects/${p.id}/deploy`, { target: "github" });
    if (noConfirm.status !== 400) throw new Error(`a deploy without the confirm should be 400, got ${noConfirm.status}`);
    // Confirm the team, make one change, approve it.
    await page.locator('[data-vc="confirm"]:not([disabled])').click();
    await page.locator(".vx-look").waitFor({ state: "detached", timeout: 6000 });
    await decide(builder, name, "Bigger Book now button", "--kind", "change", "--file", "index.html:+1-0");
    await reopen(page, p.id);
    await page.locator('.vx-dec [data-vc="approve"]').first().click();
    await H.waitFor(async () => !(await vc("GET", `projects/${p.id}/deploy`)).body.needs.length, { what: "nothing to be needed" });
    await vcTab(page, "deploy");
    await page.locator('#vx-abody [data-act="ask"]:not([disabled])').waitFor({ timeout: 8000 });
    await page.locator('#vx-abody .cp-ok', { hasText: "Nothing is needed" }).waitFor();
    const label = await page.locator('#vx-abody [data-act="ask"]').innerText();
    if (label.trim() !== "Deploy to GitHub") throw new Error(`the button says ${label}`);
    // The first tap only asks. Cancel. Nothing went out.
    await page.locator('#vx-abody [data-act="ask"]').click();
    await page.locator("#vx-abody .cp-confirm", { hasText: "Deploy to GitHub now?" }).waitFor();
    await page.locator('#vx-abody [data-act="cancel"]').click();
    await page.waitForTimeout(500);
    if (posts.length || (await vc("GET", `projects/${p.id}/deploy`)).body.history.length) throw new Error("something went out before the confirm tap");
    // Ask again and confirm.
    await page.locator('#vx-abody [data-act="ask"]').click();
    await page.locator('#vx-abody [data-act="go"]').click();
    await H.waitFor(async () => (await vc("GET", `projects/${p.id}/deploy`)).body.history.some((h) => h.status === "done"), { what: "the deploy to finish", timeout: 30000 });
    if (posts.length !== 1) throw new Error(`one deploy call expected, saw ${posts.length}`);
    await page.locator("#vx-abody .cp-status", { hasText: "Sent to GitHub" }).waitFor({ timeout: 8000 });
    const h = (await vc("GET", `projects/${p.id}/deploy`)).body.history[0];
    if (h.target !== "github" || !/vectocode\//.test(h.url)) throw new Error(`history ${JSON.stringify(h)}`);
    // Sent is not live: the tab says so with the branch, and the next steps are plain taps (open the proposal, then merge).
    const next = page.locator("#vx-abody .cp-next");
    await next.waitFor({ timeout: 8000 });
    const nt = await next.innerText();
    if (!nt.includes(`Sent as ${h.branch}. It is not live yet.`) || !/Open the proposal/.test(nt) || !/tap Merge/.test(nt)) throw new Error(`the next step is missing: ${nt}`);
    if (!h.branch || h.live !== false || !/compare\//.test(h.proposal_url || "")) throw new Error(`history: ${JSON.stringify(h)}`);
    // Put it online: the practice host only pretends. Private by default; "anyone with the link" needs a second tap.
    await page.locator('#vx-abody [data-act="target"]', { hasText: "Practice host" }).click();
    await page.locator('#vx-abody [data-act="aud"]', { hasText: "Only you" }).waitFor({ timeout: 8000 });
    await page.locator('#vx-abody [data-act="aud"]', { hasText: "Anyone with the link" }).click();
    await page.locator("#vx-abody", { hasText: "again to confirm" }).waitFor({ timeout: 8000 });
    if ((await vc("GET", `projects/${p.id}/deploy`)).body.audience !== "only_you") throw new Error("one tap must not open it to anyone");
    await H.shot(page, "put-it-online-ask");
    await page.locator('#vx-abody [data-act="ask"]').click();
    await page.locator('#vx-abody [data-act="go"]').click();
    await page.locator("#vx-abody .cp-status", { hasText: "Practice run done. Nothing went online" }).waitFor({ timeout: 15000 });
    const ph = (await vc("GET", `projects/${p.id}/deploy`)).body.history[0];
    if (ph.target !== "practice" || !/\.invalid$/.test(ph.practice_url) || ph.url !== "") throw new Error(`practice history ${JSON.stringify(ph)}`);
    await H.shot(page, "put-it-online-done");
    await page.locator('#vx-abody [data-act="target"]', { hasText: "GitHub" }).click();
    // The button turns Show details on and opens the Proposals screen with the form for that branch.
    await page.locator('#vx-abody [data-act="proposal"]').click();
    await page.locator(".ch-ddl", { hasText: "History" }).waitFor({ timeout: 8000 });
    await page.locator("#ch-sg-prs[aria-selected='true']").waitFor({ timeout: 8000 });
    await page.locator("#ch-nh").waitFor({ timeout: 8000 });
    if ((await page.locator("#ch-nh").inputValue()) !== h.branch) throw new Error("the form must start with the sent branch");
    await vcTab(page, "deploy");
    await page.locator("#vx-abody .cp-pill", { hasText: "done" }).first().waitFor();
    if (/\b1[0-9]{12}\b/.test(await page.locator("#vx-abody").innerText())) throw new Error("a raw time shows in the history");
    await vc("DELETE", `projects/${p.id}`);
  });

  t("code-real", "team chat: a message sent from the screen reaches the group; Talk to the Lead shows the Lead's replies", async (ctx) => {
    const page = await ctx.newPage("laptop");
    await page.addInitScript(FAKE_SPEECH);
    await H.openApp(page, "view=code");
    const name = `Chat ${stamp()}`;
    const p = await createInScreen(page, name);
    const gid = (await vc("GET", `projects/${p.id}`)).body.group_id;
    if (!gid) throw new Error("the project has no team chat (two Bots are needed)");
    const lead = (await roleBots(p.id)).lead[0];
    // The pretend Claude answers in the team chat as scripted (scripts/fake-claude): the Lead says one plain line, every time it is asked.
    const SCRIPT = path.join(os.tmpdir(), `fake-claude-group-${H.PORT}.json`);
    fs.writeFileSync(SCRIPT, JSON.stringify({ says: { [lead]: Array(8).fill("Ready when you are.") } }));
    for (const f of fs.readdirSync(os.tmpdir())) if (f.startsWith(`fake-claude-group-${H.PORT}.json.`)) fs.rmSync(path.join(os.tmpdir(), f), { force: true });
    await page.locator("#vx-text").waitFor();
    await page.fill("#vx-text", "Please add a Sessions page");
    await page.keyboard.press("Enter");
    await page.locator(".vx-bubble", { hasText: "Sessions page" }).waitFor({ timeout: 10000 });
    if (!JSON.stringify((await H.api("GET", `/api/groups/${gid}`)).body.messages).includes("Sessions page")) throw new Error("the group did not get the message");
    // Talk to the Lead: a reply written by the Lead shows in the talk screen.
    const talk = page.locator('[data-vc="talk"]');
    await talk.waitFor({ timeout: 5000 });
    if (!/Talk to /.test(await talk.innerText())) throw new Error("the button should name the Lead");
    await talk.click();
    await page.locator(".vt").waitFor({ state: "visible", timeout: 6000 });
    await H.sleep(2000);
    // Say something to the Lead out loud (the pretend microphone); the Lead's own reply comes back through the team chat group.
    await page.evaluate((n) => window.__say(`${n}, hello there`), await botName(lead));
    await H.waitFor(async () => JSON.stringify((await H.api("GET", `/api/groups/${gid}`)).body.messages).includes("hello there"), { what: "the spoken words to reach the team chat" });
    await page.locator(".vt .vc-cap p.bot").first().waitFor({ timeout: 60000 });
    const said = await page.locator(".vt .vc-cap p.bot").first().innerText();
    if (!said.toLowerCase().includes((await botName(lead)).toLowerCase()) || !said.includes("Ready when you are")) throw new Error(`the reply should be the Lead's: ${said}`);
    fs.rmSync(SCRIPT, { force: true });
    for (const f of fs.readdirSync(os.tmpdir())) if (f.startsWith(`fake-claude-group-${H.PORT}.json.`)) fs.rmSync(path.join(os.tmpdir(), f), { force: true });
    await page.click('[data-vt="end"]');
    await page.locator(".vt").waitFor({ state: "detached", timeout: 4000 });
    await vc("DELETE", `projects/${p.id}`);
  });

  t("code-real", "phone: Settings is one tap from the project, the Artifacts tabs draw the real parts, nothing scrolls sideways", async (ctx) => {
    const page = await openCode(ctx, "phone");
    const p = await createInScreen(page, `Phone ${stamp()}`);
    const wide = async (what) => { const over = await page.evaluate(() => [...document.querySelectorAll(".vx-pagein, .vx-team, .vx-chat, .vx-artifacts, .vx-abody, .cp")].filter((e) => e.offsetParent && e.scrollWidth - e.clientWidth > 1).map((e) => e.className)); if (over.length) throw new Error(`${what}: scrolls sideways: ${over}`); };
    await page.click('[data-vc="pane"][data-pane="art"]');
    // On a phone the project tabs are one dropdown: Setup is the Ready to build? list, Deploy is the Deploy tab.
    for (const [tab, h] of [["env", "Ready to build?"], ["deploy", "Deploy"]]) {
      await vcTab(page, tab);
      await page.locator("#vx-abody .cp").first().waitFor({ timeout: 8000 });
      await page.locator("#vx-abody .cp-h", { hasText: h }).first().waitFor();
      await wide(tab);
    }
    // Settings: on a phone the top bar's arrow is the only one (the page's own is hidden): inside a section it goes back to the list of sections; from the list it goes back to the project.
    await page.click('[data-vc="settings"]');
    await page.locator(".sx[data-view='list']").waitFor({ timeout: 8000 });
    if ((await page.locator(".vx-iback").count()) !== 1 || (await page.locator(".sx-back").count()) !== 0) throw new Error("one back arrow only");
    for (const sec of ["basics", "keys", "know", "spend", "adv"]) {
      await page.click(`.sx-item[data-sec="${sec}"]`);
      await page.locator(".sx[data-view='sec']").waitFor();
      await page.waitForTimeout(400);
      if ((await page.locator(".vx-iback").count()) !== 1 || (await page.locator(".sx-back").count()) !== 0) throw new Error(`${sec}: one back arrow only`);
      for (const size of ["mockup", "larger"]) { await page.evaluate((s) => MB.setTextSize(s), size); await page.waitForTimeout(100); await wide(`${sec} at ${size}`); }
      await page.click("#view .view-header .mobile-back");
      await page.locator(".sx[data-view='list']").waitFor({ timeout: 4000 });
    }
    await page.evaluate(() => MB.setTextSize("mockup"));
    await page.click("#view .view-header .mobile-back");
    await page.locator(".vx-switch").waitFor({ state: "visible" });
    await vc("DELETE", `projects/${p.id}`);
  });

  t("code-real", "clean up: the test projects, the repo copy and the pretend GitHub sign-in are removed", async () => {
    for (const p of (await vc("GET", "projects")).body.projects || []) if (/^(Rules|Empty|Decide|Repo|Settings|Parts|Deploy|Chat|Phone) /.test(p.name)) await vc("DELETE", `projects/${p.id}`);
    // Each project's team chat is a group of its own and outlives the project (each check deletes its project, so only the groups are left): remove them too, or they stay in the left list, with the Lead's last words, for every check after this one.
    for (const g of (await H.api("GET", "/api/groups")).body || []) if (/^(Rules|Empty|Decide|Repo|Settings|Parts|Deploy|Chat|Phone) \d+ team$/.test(g.name)) await H.api("DELETE", `/api/groups/${g.id}`);
    for (const c of (await H.api("GET", "/api/code/projects")).body.projects || []) await H.api("DELETE", `/api/code/projects/${c.id}`);
    await H.api("POST", "/api/github/disconnect").catch(() => {});
  });
};
