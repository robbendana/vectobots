const fs = require("fs");
const path = require("path");
const os = require("os");
const { execFileSync } = require("child_process");
const { vcTab, hoodPick } = require("../vc-pick");
// One walk through the real path of "Deploy to the main line", at laptop and phone size, against the real dev server and a bare git repo
// on disk that stands in for GitHub (the pretend GitHub's git folder, GITHUB_GIT_URL, set by scripts/e2e.sh):
//   empty repo -> the Builder saves a first file -> Deploy (main line) -> someone pushes on GitHub -> Get the latest
//   -> the Builder saves again while GitHub moves -> "Bring it in and deploy" -> Go back -> a Bot cannot deploy.
// Pictures: E2E_SHOTS (walk-*). Each step throws a plain message when it is wrong.
module.exports = (t, H) => {
  const vc = (m, p, b, o) => H.api(m, `/api/vc/${p}`, b, o);
  const asBot = { noAuth: true, headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } };
  const git = (cwd, ...a) => execFileSync("git", ["-c", "user.name=Someone", "-c", "user.email=someone@example.com", ...a], { cwd, env: { ...process.env, GIT_CONFIG_GLOBAL: "/dev/null" }, stdio: "pipe" }).toString().trim();
  const step = (n, msg) => new Error(`Step ${n}: ${msg}`);
  const REPO_HTML = (s) => `<h1>${s}</h1>\n`;

  async function signIn(page) {
    if ((await H.api("GET", "/api/github/status")).body.state === "connected") return;
    await page.evaluate(() => MB.openApps("github"));
    await page.waitForSelector("#apps:not([hidden]) .gh", { state: "visible", timeout: 10000 });
    await Promise.all([page.waitForURL(/github=connected/, { timeout: 20000 }).catch(() => {}), page.locator("#apps [data-gh=setup], #apps [data-gh=signin]").first().click()]);
    await page.waitForSelector("#apps:not([hidden]) .gh-list", { state: "visible", timeout: 20000 });
    await page.evaluate(() => MB.closeApps?.());
  }
  const open = async (page, id) => {
    await page.goto("about:blank");   // going to the same address would not load it again
    await H.openApp(page, "view=code");   // a fresh load: the project list is read when the screen opens, and the project was made through the API
    await page.locator(".vx").first().waitFor({ timeout: 10000 });
    const row = page.locator(`[data-vc="open"][data-id="${id}"]`);
    await page.locator(".vx-role").or(row).first().waitFor({ state: "attached", timeout: 10000 }).catch(async (e) => { await H.shot(page, "walk-debug-open"); console.log("DEBUG", await page.evaluate(() => document.querySelector("#view-body")?.innerText.slice(0, 300) + " | " + location.href)); throw e; });
    if (await row.isVisible()) await row.click();   // after a reload the app may already have the project open
    await page.locator(".vx-role").first().waitFor({ state: "attached", timeout: 10000 });
  };
  // On a phone the Project pane (where Deploy and Under the hood live) is one tap on the bottom bar.
  const projectPane = async (page) => { const sw = page.locator('[data-vc="pane"][data-pane="art"]'); if (await sw.isVisible().catch(() => false)) await sw.click(); };
  const deployTab = async (page) => { await projectPane(page); await vcTab(page, "deploy"); await page.locator("#vx-abody .cp-h").first().waitFor({ timeout: 8000 }); };
  let lastPic = "start";
  const look = async (page, loc, name) => { lastPic = name; await loc.scrollIntoViewIfNeeded().catch(() => {}); await page.waitForTimeout(300); await H.shot(page, name); };
  const versions = async (page) => {
    await projectPane(page);
    await vcTab(page, "hood");
    await hoodPick(page, "history");
    await page.locator("#ch-sg-branches").click();
    await page.locator('[data-act="latest"]').waitFor({ timeout: 8000 });
  };

  for (const size of ["laptop", "phone"]) {
    t("code-walk", `walk: empty repo, first save, Deploy, Get the latest, Bring it in, Go back (${size})`, async (ctx) => {
      if (!process.env.GITHUB_GIT_URL) H.skip("GITHUB_GIT_URL is not set (run through scripts/e2e.sh)");
      if (!process.env.E2E_DATA) H.skip("E2E_DATA is not set (run through scripts/e2e.sh)");
      const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "walk-"));
      const name = `walk${size}${Date.now() % 1000000}`, REPO = `acme-test/${name}`;
      const bare = path.join(new URL(process.env.GITHUB_GIT_URL).pathname, "acme-test", `${name}.git`);
      const mainSha = () => git(bare, "rev-parse", "main");
      const onGitHub = (file) => { try { return git(bare, "show", `main:${file}`); } catch { return null; } };
      const someone = (file, text, msg) => {   // another person's change, pushed straight to GitHub's main from their own clone
        const c = path.join(tmp, `scratch-${Math.random().toString(36).slice(2, 8)}`);
        git(tmp, "clone", "--quiet", bare, c);
        fs.writeFileSync(path.join(c, file), text);
        git(c, "add", ".");
        git(c, "commit", "--quiet", "-m", msg);
        git(c, "push", "--quiet", "origin", "HEAD:main");
      };
      let id = "", page0 = null; lastPic = "start";
      try {
        // 1. A project attached to a brand-new EMPTY repo.
        fs.mkdirSync(path.dirname(bare), { recursive: true });
        git(path.dirname(bare), "init", "--quiet", "--bare", "-b", "main", bare);
        let empty = ""; try { empty = git(bare, "rev-parse", "--verify", "main"); } catch { /* no commits: expected */ }
        if (empty) throw step(1, "the pretend GitHub repo should start with no commits");
        const page = page0 = await ctx.newPage(size);
        await H.openApp(page, "view=code");
        await page.locator(".vx").first().waitFor({ timeout: 10000 });
        await signIn(page);
        const made = await vc("POST", "projects", { name: `Walk ${name}`, repo: REPO });
        if (!made.ok) throw step(1, `the project was not made: ${made.status} ${JSON.stringify(made.body)}`);
        id = made.body.id;
        await H.api("POST", "/api/github/refresh");
        const copied = await H.api("POST", "/api/code/projects", { repo: REPO });
        if (!copied.ok) throw step(1, `the copy of the empty repo was refused: ${copied.status} ${JSON.stringify(copied.body)}`);
        const copy = await H.waitFor(async () => ((await H.api("GET", "/api/code/projects")).body.projects || []).find((p) => p.repo === REPO && p.status === "ready"), { timeout: 30000, what: "the copy of the empty repo to be ready" }).catch((e) => { throw step(1, String(e.message || e)); });
        const copyDir = path.join(process.env.E2E_DATA, "data", "code", copy.id, "repo");
        const builder = ((await vc("GET", `projects/${id}/roles`)).body.roles || []).find((r) => r.role === "builder")?.bots?.[0];
        if (!builder) throw step(1, "the project has no Builder");
        await vc("POST", `projects/${id}/roles/confirm`);

        // 2. The Builder saves a first file, through the real Bot route.
        const w1 = await vc("POST", `projects/${id}/build/write`, { from: builder, path: "index.html", text: REPO_HTML("First page") }, asBot);
        if (!w1.ok) throw step(2, `the Builder's first save (write) was refused on an empty repo: ${w1.status} ${JSON.stringify(w1.body)}`);
        const c1 = await vc("POST", `projects/${id}/build/commit`, { from: builder, message: "First page" }, asBot);
        if (!c1.ok) throw step(2, `the Builder's first save (commit) was refused on an empty repo: ${c1.status} ${JSON.stringify(c1.body)}`);

        // The owner approves the Builder's change (Deploy waits for one approval).
        const dec = H.botctl(builder, "code", "decision", "--project", `Walk ${name}`, "--title", "First page", "--kind", "change", "--file", "index.html:+1-0");
        if (dec.code !== 0) throw step(3, `botctl code decision: ${dec.out}`);
        const did = (await vc("GET", `projects/${id}/decisions`)).body.decisions[0].id;
        const ok = await vc("POST", `decisions/${did}/approve`, {});
        if (!ok.ok) throw step(3, `the owner's approval failed: ${ok.status} ${JSON.stringify(ok.body)}`);

        // 3. Deploy sheet: the main line is the default; one tap puts the file on GitHub's main line.
        await open(page, id);
        await deployTab(page);
        const way = page.locator('#vx-abody [data-act="way"][data-id="main"]');
        await way.waitFor({ timeout: 8000 });
        if ((await way.getAttribute("aria-checked")) !== "true") throw step(3, "the main line is not the chosen way by default");
        const needs = (await vc("GET", `projects/${id}/deploy`)).body.needs || [];
        if (needs.length) throw step(3, `Deploy is held back by: ${JSON.stringify(needs)}`);
        await look(page, way, `walk-3-deploy-sheet`);
        await page.locator('#vx-abody [data-act="ask"]:not([disabled])').click();
        await page.locator('#vx-abody [data-act="go"]').click();
        await page.locator("#vx-abody .cp-next", { hasText: "It is on GitHub's main line." }).waitFor({ timeout: 20000 }).catch(async () => { throw step(3, `the sheet never said it is on GitHub's main line. It shows: ${(await page.locator("#vx-abody").innerText()).slice(0, 400)}`); });
        if (!(onGitHub("index.html") || "").includes("First page")) throw step(3, "GitHub's main line does not hold the Builder's file");
        await look(page, page.locator("#vx-abody .cp-next"), `walk-3-on-main`);
        const sha1 = mainSha();

        // Dark and Spanish pictures of the sheet (once, at laptop size).
        if (size === "laptop") {
          await page.evaluate(() => { document.documentElement.dataset.theme = "dark"; });
          await look(page, page.locator("#vx-abody .cp-next"), `walk-3-on-main-dark`);
          await page.evaluate(() => { delete document.documentElement.dataset.theme; localStorage.setItem("mb-lang", "es"); });
          await open(page, id);
          await deployTab(page);
          await page.locator("#vx-abody", { hasText: "línea principal" }).waitFor({ timeout: 8000 }).catch(() => { throw step(3, "the Spanish Deploy sheet does not say línea principal"); });
          await look(page, page.locator("#vx-abody .cp-h").first(), `walk-3-deploy-sheet-es`);
          await page.evaluate(() => localStorage.removeItem("mb-lang"));
        }

        // 4. Someone adds a file on GitHub; the owner taps Get the latest.
        someone("about.html", REPO_HTML("About"), "About page");
        await page.evaluate((p) => MB.codeHood.setOn({ id: p }, true), id);
        await open(page, id);
        await versions(page);
        const latest = page.locator('[data-act="latest"]');
        await look(page, latest, `walk-4-get-latest-button`);
        await latest.click();
        await page.locator(".ch-status", { hasText: /new change/ }).waitFor({ timeout: 20000 }).catch(async () => { throw step(4, `Get the latest did not say changes arrived. The screen shows: ${(await page.locator(".ch-seggroup").innerText()).slice(0, 400)}`); });
        if (!fs.existsSync(path.join(copyDir, "about.html"))) throw step(4, "the file from GitHub is not in the copy after Get the latest");
        await look(page, page.locator(".ch-status").first(), `walk-4-get-latest-result`);

        // 5. The Builder saves again while GitHub's main line moves; Deploy asks to bring it in.
        const w2 = await vc("POST", `projects/${id}/build/write`, { from: builder, path: "contact.html", text: REPO_HTML("Contact") }, asBot);
        if (!w2.ok) throw step(5, `the Builder's second save (write) was refused: ${w2.status} ${JSON.stringify(w2.body)}`);
        const c2 = await vc("POST", `projects/${id}/build/commit`, { from: builder, message: "Contact page" }, asBot);
        if (!c2.ok) throw step(5, `the Builder's second save (commit) was refused: ${c2.status} ${JSON.stringify(c2.body)}`);
        someone("news.html", REPO_HTML("News"), "News page");
        const old = mainSha();
        await open(page, id);
        await deployTab(page);
        await page.locator('#vx-abody [data-act="ask"]:not([disabled])').click();
        await page.locator('#vx-abody [data-act="go"]').click();
        const bring = page.locator('#vx-abody [data-act="bring"]');
        await bring.waitFor({ timeout: 20000 }).catch(async () => { throw step(5, `the sheet did not offer "Bring it in and deploy". It shows: ${(await page.locator("#vx-abody").innerText()).slice(0, 500)}`); });
        if (!/Bring it in and deploy/.test(await bring.innerText())) throw step(5, "the bring-in button has other words");
        if (mainSha() !== old) throw step(5, "GitHub's main line moved before the owner chose");
        page.errors.length = 0;   // the 409 is the answer "GitHub moved on", shown in words
        await look(page, bring, `walk-5-bring-in-choice`);
        await bring.click();
        await page.locator("#vx-abody .cp-next", { hasText: "It is on GitHub's main line." }).waitFor({ timeout: 20000 }).catch(async () => { throw step(5, `bringing it in did not land. The sheet shows: ${(await page.locator("#vx-abody").innerText()).slice(0, 500)}`); });
        try { git(bare, "merge-base", "--is-ancestor", old, "main"); } catch { throw step(5, "GitHub's old main commit is not an ancestor of the new one"); }
        if (mainSha() === old) throw step(5, "GitHub's main line did not move");
        for (const f of ["index.html", "about.html", "news.html", "contact.html"]) if (onGitHub(f) === null) throw step(5, `${f} is missing on GitHub's main line after bringing it in`);
        await look(page, page.locator("#vx-abody .cp-next"), `walk-5-brought-in`);
        const sha2 = mainSha();

        // 6. Go back to the earlier version: lands on main as a new change, no step on GitHub.
        await versions(page);
        const goBtns = page.locator('[data-act="go"]');
        await goBtns.first().waitFor({ timeout: 8000 });
        if ((await goBtns.count()) < 2) throw step(6, `Go back lists ${await goBtns.count()} earlier version(s), expected two`);
        await look(page, goBtns.nth(1), `walk-6-go-back-list`);
        await goBtns.nth(1).click();
        await page.locator('[data-act="go-yes"]').click();
        await page.locator(".ch-status", { hasText: "Done. The earlier version is now on GitHub's main line." }).waitFor({ timeout: 20000 }).catch(async () => { throw step(6, `Go back did not finish. The screen shows: ${(await page.locator(".ch-seggroup").innerText()).slice(0, 500)}`); });
        const sha3 = mainSha();
        if (sha3 === sha2) throw step(6, "GitHub's main line did not move after Go back");
        try { git(bare, "merge-base", "--is-ancestor", sha2, "main"); } catch { throw step(6, "Go back did not land on top of what was on GitHub's main line"); }
        if (onGitHub("contact.html") !== null) throw step(6, "the Go back version still has the later page");
        if (!(onGitHub("index.html") || "").includes("First page")) throw step(6, "the Go back version lost the first page");
        void sha1;
        await look(page, page.locator(".ch-status").first(), `walk-6-went-back`);

        // 7. A Bot cannot deploy.
        const botDeploy = await vc("POST", `projects/${id}/deploy`, { target: "github", confirm: "github" }, asBot);
        if (botDeploy.status !== 403) throw step(7, `a Bot's deploy should be 403, got ${botDeploy.status} ${JSON.stringify(botDeploy.body)}`);
      } catch (e) {
        try { await H.shot(page0, "walk-debug-failed"); } catch { /* no page yet */ }
        e.message = `[last picture: ${lastPic}] ${e.message}`; throw e;
      } finally {
        if (id) await vc("DELETE", `projects/${id}`).catch(() => {});
        try { fs.rmSync(tmp, { recursive: true, force: true }); fs.rmSync(bare, { recursive: true, force: true }); } catch { /* scratch */ }
      }
    });
  }
};
