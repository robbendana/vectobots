// GitHub for Code: set up, sign in, pick a project, refresh, start a project, sign out. Runs against a pretend GitHub (scripts/fake-github.js).
module.exports = (t, H) => {
  const gh = (m, p, b, o) => H.api(m, `/api/${p}`, b, o);

  t("github", "a Bot cannot touch GitHub sign-in, and nothing leaks in the status", async () => {
    const asBot = { noAuth: true, headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } };
    for (const [m, p, b] of [["GET", "github/status"], ["POST", "github/setup", { origin: "https://x.example" }], ["POST", "github/refresh"], ["GET", "github/repos"], ["GET", "code/projects"], ["POST", "code/projects", { repo: "a/b" }], ["POST", "code/projects/abcdefabcdef/push", { branch: "x" }]]) {
      const r = await gh(m, p, b, asBot);
      if (r.status !== 403) throw new Error(`a Bot's ${m} /api/${p} should be 403, got ${r.status}`);
    }
    const s = await gh("GET", "github/status");
    if (!s.ok || !["not_set_up", "needs_sign_in", "connected"].includes(s.body.state)) throw new Error(`odd status ${JSON.stringify(s.body)}`);
    if (/secret|ghu_|BEGIN/.test(JSON.stringify(s.body))) throw new Error("the status shows a secret");
  });

  for (const size of ["laptop", "phone"]) {
    t("github", `sign in, pick a project, start it, sign out (${size})`, async ({ newPage }) => {
      const page = await newPage(size);
      await H.openApp(page);
      await page.evaluate(() => MB.openApps("github"));
      await page.waitForSelector("#apps:not([hidden]) .gh", { state: "visible", timeout: 10000 });
      const first = await page.locator("#apps .gh").innerText();
      if (!/Connect GitHub/.test(first) || !/Sign in with GitHub/.test(first)) throw new Error(`first screen: ${first}`);
      await H.shot(page, `github-connect-${size}`);
      // The whole trip through the pretend GitHub, then back to the app.
      await Promise.all([page.waitForURL(/github=connected/, { timeout: 20000 }).catch(() => {}), page.locator("#apps [data-gh=setup], #apps [data-gh=signin]").first().click()]);
      await page.waitForSelector("#apps:not([hidden]) .gh-list", { state: "visible", timeout: 20000 });
      const rows = await page.locator("#apps .gh-row").count();
      if (rows !== 5) throw new Error(`expected 5 projects, saw ${rows}`);
      const text = await page.locator("#apps .gh").innerText();
      if (!/acme-test/.test(text) || !/Private/.test(text) || !/Choose more on GitHub/.test(text)) throw new Error(`list text: ${text}`);
      // Nothing cut or sideways.
      const over = await page.evaluate(() => { const b = document.querySelector("#apps-body"); return b.scrollWidth - b.clientWidth; });
      if (over > 1) throw new Error(`the page scrolls sideways by ${over}px`);
      await H.shot(page, `github-all-${size}`);
      await page.evaluate(() => { document.documentElement.dataset.theme = "dark"; });
      await H.shot(page, `github-all-dark-${size}`);
      await page.evaluate(() => { document.documentElement.dataset.theme = "light"; });
      await H.shot(page, `github-pick-${size}`);
      // Every text size, light and dark: nothing sideways, and on a phone every tap is 48 px.
      for (const text of ["large", "larger"]) {
        await page.evaluate((x) => MB.setTextSize(x), text);
        await H.sleep(300);
        const over2 = await page.evaluate(() => { const b = document.querySelector("#apps-body"); return b.scrollWidth - b.clientWidth; });
        if (over2 > 1) throw new Error(`at ${text} text the page scrolls sideways by ${over2}px`);
        if (size === "phone") {
          for (const el of await page.locator("#apps .gh .mb-btn, #apps .gh .gh-search").all()) { const bb = await el.boundingBox(); if (bb && bb.height < 47.5) throw new Error(`a tap is ${bb.height}px tall at ${text} text`); }
        }
        await H.shot(page, `github-pick-${text}-${size}`);
      }
      await page.evaluate(() => { document.documentElement.dataset.theme = "dark"; });
      await H.shot(page, `github-pick-dark-${size}`);
      await page.evaluate(() => { document.documentElement.dataset.theme = "light"; MB.setTextSize("mockup"); });
      // Search narrows the list and keeps the caret.
      await page.locator("#gh-q").click();
      await page.keyboard.type("blog");
      await H.waitFor(async () => (await page.locator("#apps .gh-row").count()) === 1, { what: "search to leave one project" });
      if (!(await page.locator("#gh-q").evaluate((n) => n === document.activeElement))) throw new Error("the search box lost focus");
      await page.locator("#gh-q").fill("");
      await H.waitFor(async () => (await page.locator("#apps .gh-row").count()) === 5, { what: "the full list back" });
      // Start a project: a question first, then it copies and says ready.
      await page.locator("#apps [data-gh=pick][data-repo='acme-test/coaching-site']").click();
      await page.waitForSelector("#apps .gh-confirm", { state: "visible" });
      await H.shot(page, `github-start-${size}`);
      await page.locator("#apps [data-gh=start]").click();
      await H.waitFor(async () => /Project ready/.test(await page.locator("#apps .gh").innerText()), { timeout: 20000, what: "the project to be ready" });
      await H.shot(page, `github-ready-${size}`);
      const list = (await gh("GET", "code/projects")).body.projects;
      if (list.length !== 1 || list[0].status !== "ready") throw new Error(`projects: ${JSON.stringify(list)}`);
      // Refresh, then clean up: remove the project and sign out.
      await page.locator("#apps [data-gh=refresh]").click();
      await H.waitFor(async () => (await page.locator("#apps .gh-row").count()) === 5, { what: "refresh to finish" });
      for (const p of list) if (!(await gh("DELETE", `code/projects/${p.id}`)).ok) throw new Error("could not remove the project");
      await page.locator("#apps [data-gh=out]").click();
      await H.waitFor(async () => /Sign in with GitHub/.test(await page.locator("#apps .gh").innerText()), { what: "the sign-in screen after signing out" });
      if ((await gh("GET", "github/status")).body.state !== "needs_sign_in") throw new Error("signing out should keep the App and forget the person");
    });
  }

  // A long list: only the 5 newest show, "Show all N" opens the rest in a box that scrolls, search reaches every repo.
  for (const size of ["laptop", "phone"]) {
    t("github", `a long list shows 5, then Show all, search and none-found (${size})`, async ({ newPage }) => {
      const page = await newPage(size);
      const many = (n) => Array.from({ length: n }, (_, i) => ({ full_name: `acme-test/repo-${String(i).padStart(2, "0")}`, private: i % 2 === 0, default_branch: "main", pushed_at: `2026-11-${String(28 - i).padStart(2, "0")}T10:00:00Z` }));
      let list = many(12).reverse(); // oldest first on purpose: the page must sort newest first itself
      await page.route("**/api/github/repos", (route) => route.fulfill({ contentType: "application/json", body: JSON.stringify({ repos: list }) }));
      let projs = []; // started projects, so the test can say which repos have one
      await page.route("**/api/code/projects", (route) => route.request().method() === "GET" ? route.fulfill({ contentType: "application/json", body: JSON.stringify({ projects: projs }) }) : route.continue());
      await H.openApp(page);
      await page.evaluate(() => MB.openApps("github"));
      await page.waitForSelector("#apps:not([hidden]) .gh", { state: "visible", timeout: 10000 });
      await Promise.all([page.waitForURL(/github=connected/, { timeout: 20000 }).catch(() => {}), page.locator("#apps [data-gh=setup], #apps [data-gh=signin]").first().click()]);
      await page.waitForSelector("#apps:not([hidden]) .gh-list", { state: "visible", timeout: 20000 });
      const rows = () => page.locator("#apps .gh-row").count();
      const names = () => page.locator("#apps .gh-row .s-t").allInnerTexts();
      if ((await rows()) !== 5) throw new Error(`expected 5 rows, saw ${await rows()}`);
      if ((await names())[0] !== "repo-00" || (await names())[4] !== "repo-04") throw new Error(`not newest first: ${await names()}`);
      const more = page.locator("#apps [data-gh=more]");
      if (!/^Show all 12$/.test((await more.innerText()).trim())) throw new Error(`control says: ${await more.innerText()}`);
      if ((await more.getAttribute("aria-expanded")) !== "false") throw new Error("aria-expanded should start false");
      await page.evaluate(() => { const g = document.querySelector("#apps .gh"); if (g) g.scrollIntoView({ block: "start" }); });
      await H.shot(page, `github-short-${size}`);
      if (await page.locator("#apps .gh-box").count()) throw new Error("the 5 should not sit in a scroll box");
      // Open all: 12 rows in a box with its own scroll and a fixed height; the window does not grow; focus stays on the button.
      await more.click();
      await H.waitFor(async () => (await rows()) === 12, { what: "all 12 rows" });
      const box = await page.locator("#apps .gh-box").evaluate((n) => ({ ch: n.clientHeight, sh: n.scrollHeight, oy: getComputedStyle(n).overflowY }));
      if (box.oy !== "auto" || box.sh <= box.ch + 1 || box.ch > (size === "phone" ? 361 : 345)) throw new Error(`box not bounded: ${JSON.stringify(box)}`);
      if (!/^Show fewer$/.test((await more.innerText()).trim()) || (await more.getAttribute("aria-expanded")) !== "true") throw new Error("control should say Show fewer, expanded");
      if (!(await more.evaluate((n) => n === document.activeElement))) throw new Error("focus was lost on expand");
      const over = await page.evaluate(() => { const b = document.querySelector("#apps-body"); return b.scrollWidth - b.clientWidth; });
      if (over > 1) throw new Error(`the page scrolls sideways by ${over}px`);
      await H.shot(page, `github-all-${size}`);
      await page.evaluate(() => { document.documentElement.dataset.theme = "dark"; });
      await H.shot(page, `github-all-dark-${size}`);
      await page.evaluate(() => { document.documentElement.dataset.theme = "light"; });
      await more.click();
      await H.waitFor(async () => (await rows()) === 5, { what: "folded back to 5" });
      // A repo outside the 5 that has a started project stays in view while folded, so a failed copy can be retried.
      projs = [{ id: "abcdefabcdef", repo: "acme-test/repo-09", status: "failed", error: "no room" }];
      await page.locator("#apps [data-gh=refresh]").click();
      await H.waitFor(async () => (await rows()) === 6, { what: "the started project's repo to show with the 5" });
      if (!(await names()).includes("repo-09") || !/Could not copy/.test(await page.locator("#apps .gh").innerText())) throw new Error(`started repo not shown: ${await names()}`);
      if (!/^Show all 12$/.test((await more.innerText()).trim())) throw new Error("the count should stay the total");
      projs = [];
      await page.locator("#apps [data-gh=refresh]").click();
      await H.waitFor(async () => (await rows()) === 5, { what: "back to the 5 once the project is gone" });
      // Search reaches a repo outside the 5, in the bounded box; the control hides while searching.
      await page.locator("#gh-q").click();
      await page.keyboard.type("repo-1");
      await H.waitFor(async () => (await rows()) === 2, { what: "repo-10 and repo-11" });
      if (!(await page.locator("#apps .gh-box").count())) throw new Error("search results should sit in the bounded box");
      if (await page.locator("#apps [data-gh=more]").count()) throw new Error("no Show all while searching");
      await page.evaluate(() => { const g = document.querySelector("#apps .gh"); if (g) g.scrollIntoView({ block: "start" }); });
      await H.shot(page, `github-search-${size}`);
      await page.locator("#gh-q").fill("zzz-nothing");
      await H.waitFor(async () => /No project by that name/.test(await page.locator("#apps .gh").innerText()), { what: "the none-found line" });
      if (await rows()) throw new Error("rows should be empty when nothing matches");
      await page.locator("#gh-q").fill("");
      await H.waitFor(async () => (await rows()) === 5, { what: "back to the 5" });
      // 6 repos: the control appears and says 6; on a phone it is a real tap target.
      list = many(6);
      await page.locator("#apps [data-gh=refresh]").click();
      await H.waitFor(async () => /^Show all 6$/.test(((await page.locator("#apps [data-gh=more]").innerText().catch(() => "")) || "").trim()) && (await rows()) === 5, { what: "Show all 6 with 5 rows" });
      if (size === "phone") { const bb = await page.locator("#apps [data-gh=more]").boundingBox(); if (!bb || bb.height < 44) throw new Error(`Show all is ${bb && bb.height}px tall`); }
      // The same short list in Spanish: the button is translated.
      await page.evaluate(() => localStorage.setItem("mb-lang", "es"));
      await page.reload();
      await H.openApp(page);
      await page.evaluate(() => MB.openApps("github"));
      await H.waitFor(async () => /^Ver todo \(6\)$/.test(((await page.locator("#apps [data-gh=more]").innerText().catch(() => "")) || "").trim()), { what: "the Spanish Show all" });
      await page.evaluate(() => { const g = document.querySelector("#apps .gh"); if (g) g.scrollIntoView({ block: "start" }); });
      await H.shot(page, `github-short-es-${size}`);
      await page.evaluate(() => localStorage.removeItem("mb-lang"));
      await page.reload();
      await H.openApp(page);
      await page.evaluate(() => MB.openApps("github"));
      await page.waitForSelector("#apps:not([hidden]) .gh-list", { state: "visible", timeout: 20000 });
      // 5 or fewer: no control.
      list = many(5);
      await page.locator("#apps [data-gh=refresh]").click();
      await H.waitFor(async () => (await page.locator("#apps [data-gh=more]").count()) === 0 && (await rows()) === 5, { what: "no control for 5 repos" });
      await page.locator("#apps [data-gh=out]").click();
      await H.waitFor(async () => /Sign in with GitHub/.test(await page.locator("#apps .gh").innerText()), { what: "the sign-in screen after signing out" });
    });
  }
};
