const { vcTab, hoodPick } = require("../vc-pick");
// The real server against a pretend Vercel and a pretend PostHog (scripts/fake-ship.js) and the pretend GitHub: Deploy to Vercel (a preview only after
// the person's confirm tap, production only after its own confirm, never a Bot), go back by promoting, the rollback card's real facts, and the
// read-only `botctl code analytics`. Needs a plugins key: run it as   E2E_PLUGIN_KEY=1 E2E_ONLY=code-ship scripts/e2e.sh
// (without the key the check says so and skips). The fake Vercel checks the token itself, so a wrong token would show as a refusal.
const REPO = "acme-test/coaching-site";

module.exports = (t, H) => {
  const vc = (m, p, b, o) => H.api(m, `/api/vc/${p}`, b, o);
  const asBot = { noAuth: true, headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } };
  const ship = () => {
    if (!process.env.E2E_SHIP) H.skip("E2E_SHIP is not set (run through scripts/e2e.sh)");
    return JSON.parse(process.env.E2E_SHIP);
  };
  const calls = async (url) => (await (await fetch(`${url}/__calls`)).json());
  const post = (url, p) => fetch(`${url}${p}`, { method: "POST" });

  t("code-ship", "Vercel: a preview goes only after the confirm tap, production needs its own, a Bot is refused, go back promotes, and the token never shows", async (ctx) => {
    const fake = ship();
    const keyReady = (await H.api("GET", "/api/plugins")).body.keyReady;
    if (!keyReady) H.skip("no plugins key on this server (set E2E_PLUGIN_KEY=1 with scripts/e2e.sh)");
    await post(fake.vercel, "/__reset");
    // GitHub (pretend) signed in and the repo copied, as the Code checks do.
    const page = await ctx.newPage("laptop");
    await H.openApp(page, "view=code");
    if ((await H.api("GET", "/api/github/status")).body.state !== "connected") {
      await page.evaluate(() => MB.openApps("github"));
      await page.waitForSelector("#apps:not([hidden]) .gh", { state: "visible", timeout: 10000 });
      await Promise.all([page.waitForURL(/github=connected/, { timeout: 20000 }).catch(() => {}), page.locator("#apps [data-gh=setup], #apps [data-gh=signin]").first().click()]);
      await page.waitForSelector("#apps:not([hidden]) .gh-list", { state: "visible", timeout: 20000 });
      await page.evaluate(() => MB.closeApps?.());
    }
    const copies = (await H.api("GET", "/api/code/projects")).body.projects || [];
    if (!copies.find((p) => p.repo === REPO && p.status === "ready")) {
      const r = await H.api("POST", "/api/code/projects", { repo: REPO });
      if (!r.ok) throw new Error(`copy: ${r.status} ${JSON.stringify(r.body)}`);
      await H.waitFor(async () => ((await H.api("GET", "/api/code/projects")).body.projects || []).find((p) => p.repo === REPO && p.status === "ready"), { timeout: 30000, what: "the repo copy to be ready" });
    }
    // Vercel is "connected" the way a key plugin is: a second Vercel account with a pasted token (no browser sign-in needed).
    await H.api("DELETE", "/api/plugins/vercel-e2e");
    let r = await H.api("POST", "/api/plugins", { catalog: "vercel", label: "e2e" });
    if (!r.ok && !/already added/.test(JSON.stringify(r.body))) throw new Error(`add vercel: ${r.status} ${JSON.stringify(r.body)}`);
    r = await H.api("POST", "/api/plugins/vercel-e2e/key", { key: fake.token });
    if (!r.ok && /signs in with a button/.test(JSON.stringify(r.body))) throw new H.Skip("Vercel signs in with a button in this build, so a pasted test token cannot connect it; the Vercel deploy flow is covered by the server tests (code_ship_tests) against a pretend Vercel");
    if (!r.ok) throw new Error(`vercel key: ${r.status} ${JSON.stringify(r.body)}`);
    if (JSON.stringify(r.body).includes(fake.token)) throw new Error("the token came back from the plugins list");

    const made = await vc("POST", "projects", { name: `Ship ${Date.now() % 1000000}`, repo: REPO });
    if (!made.ok) throw new Error(`create ${made.status} ${JSON.stringify(made.body)}`);
    const id = made.body.id;
    try {
      await vc("POST", `projects/${id}/roles/autofill`);
      await vc("POST", `projects/${id}/roles/confirm`);
      const roles = Object.fromEntries(((await vc("GET", `projects/${id}/roles`)).body.roles || []).map((x) => [x.role, x.bots]));
      const builder = roles.builder[0];
      const d = H.botctl(builder, "code", "decision", "--project", id, "--title", "A change to ship", "--kind", "change");
      if (d.code !== 0) throw new Error(`decision: ${d.out}`);
      const did = (await vc("GET", `projects/${id}/decisions`)).body.decisions[0].id;
      await vc("POST", `decisions/${did}/approve`, {});

      const g = (await vc("GET", `projects/${id}/deploy`)).body;
      const vt = g.targets.find((x) => x.id === "vercel");
      if (!vt || !vt.connected || vt.can_deploy !== true) throw new Error(`vercel target: ${JSON.stringify(vt)}`);

      // A Bot, no confirm, a wrong confirm: nothing is sent.
      if ((await vc("POST", `projects/${id}/deploy`, { target: "vercel", confirm: "vercel" }, asBot)).status !== 403) throw new Error("a Bot's Vercel deploy must be 403");
      if ((await vc("POST", `projects/${id}/deploy`, { target: "vercel" })).status !== 400) throw new Error("no confirm must be 400");
      if ((await vc("POST", `projects/${id}/deploy`, { target: "vercel", confirm: "vercel", environment: "production" })).status !== 400) throw new Error("production without its own confirm must be 400");
      if ((await calls(fake.vercel)).length) throw new Error("Vercel heard something before the person's tap");

      // The preview.
      const sent = await vc("POST", `projects/${id}/deploy`, { target: "vercel", confirm: "vercel" });
      if (!sent.ok) throw new Error(`deploy: ${sent.status} ${JSON.stringify(sent.body)}`);
      const preview = sent.body;
      if (preview.live !== false || preview.note !== `Sent to Vercel. Preview: ${preview.url}. Not live on your main address until you promote it.`) throw new Error(`note: ${JSON.stringify(preview)}`);
      if (!/^https:\/\/coaching-site-1\.vercel\.app$/.test(preview.url)) throw new Error(`url: ${preview.url}`);
      const heard = await calls(fake.vercel);
      const create = heard.find((c) => c.method === "POST" && c.path.startsWith("/v13/deployments"));
      if (!create || !/^vectocode\//.test(create.body.gitSource.ref) || "target" in create.body) throw new Error(`create call: ${JSON.stringify(create)}`);
      if (JSON.stringify([sent.body, (await vc("GET", `projects/${id}/deploy`)).body, (await vc("GET", `projects/${id}/deploy/history`)).body]).includes(fake.token)) throw new Error("the token showed in an answer");
      const row = (await vc("GET", `projects/${id}/deploy`)).body.history[0];
      if (row.target !== "vercel" || row.status !== "done" || row.live !== false || row.deployment.state !== "QUEUED") throw new Error(`history: ${JSON.stringify(row)}`);

      // Its state, asked of Vercel.
      await post(fake.vercel, `/__ready/${preview.deployment.id}`);
      const st = (await vc("GET", `projects/${id}/deploy/vercel/${row.id}`)).body;
      if (st.ready !== true || st.deployment.state !== "READY") throw new Error(`status: ${JSON.stringify(st)}`);
      if ((await vc("GET", `projects/${id}/deploy/vercel/${row.id}`, undefined, asBot)).status !== 403) throw new Error("a Bot must not use the status check");

      // Production, with its own confirm.
      const prod = await vc("POST", `projects/${id}/deploy`, { target: "vercel", confirm: "vercel", environment: "production", confirm_production: "production" });
      if (!prod.ok || prod.body.live !== true) throw new Error(`production: ${prod.status} ${JSON.stringify(prod.body)}`);
      await post(fake.vercel, `/__ready/${prod.body.deployment.id}`);

      // The Deploy tab shows what Vercel made, and "Make it live" asks first (its card shows Vercel's own facts). Nothing is promoted by looking.
      await page.evaluate(() => { location.hash = "#view=code"; MB.openView("code"); });
      await page.locator(`[data-vc="open"][data-id="${id}"]`).click();
      await page.locator(".vx-role").first().waitFor({ state: "attached", timeout: 10000 });
      await vcTab(page, "deploy");
      await page.locator("#vx-abody .cp-row", { hasText: "vercel" }).first().waitFor({ timeout: 8000 });
      const tab = await page.locator("#vx-abody").innerText();
      if (!/preview/.test(tab) || !/coaching-site-1\.vercel\.app/.test(tab) || !/Make it live/.test(tab)) throw new Error(`the Deploy tab lacks the Vercel history: ${tab}`);
      await page.locator('#vx-abody [data-act="promo"]').first().click();
      await page.locator("#vx-abody .cp-confirm", { hasText: "live on your main address?" }).waitFor({ timeout: 8000 });
      await page.locator('#vx-abody [data-act="promo-go"]:not([disabled])').waitFor({ timeout: 8000 });
      await page.locator('#vx-abody [data-act="promo-cancel"]').click();
      if ((await calls(fake.vercel)).some((c) => c.path.includes("/promote/"))) throw new Error("looking at the card promoted something");
      // A Bot cannot even propose going back to a Vercel deploy: making a site live is the person's own tap.
      const note = H.botctl(builder, "code", "propose", "--type", "rollback", "--title", "Go back to the preview", "--history", row.id, "--project", id);
      if (note.code === 0) throw new Error("a Bot's go-back card on a Vercel deploy must be refused");
      if ((await vc("POST", `projects/${id}/deploy/rollback`, { history_id: row.id }, asBot)).status !== 403) throw new Error("a Bot must not go back");
      if ((await vc("POST", `projects/${id}/deploy/rollback`, { history_id: row.id })).status !== 400) throw new Error("going back without the production confirm must be 400");
      const back = await vc("POST", `projects/${id}/deploy/rollback`, { history_id: row.id, confirm: "production" });
      if (!back.ok || back.body.live !== true) throw new Error(`go back: ${back.status} ${JSON.stringify(back.body)}`);
      const promote = (await calls(fake.vercel)).find((c) => c.path === `/v10/projects/prj_fake/promote/${preview.deployment.id}`);
      if (!promote) throw new Error("Vercel was not asked to promote the earlier deployment");
      const live = (await vc("GET", `projects/${id}/deploy`)).body.history.filter((h) => h.live);
      if (live.length !== 1 || live[0].deployment.id !== preview.deployment.id) throw new Error(`live rows: ${JSON.stringify(live)}`);
    } finally {
      await vc("DELETE", `projects/${id}`);
      await H.api("DELETE", "/api/plugins/vercel-e2e");
    }
  });

  t("code-ship", "PostHog: connected with a key, project id and host; a Bot reads events, pages and a funnel with botctl and nothing else", async () => {
    const fake = ship();
    if (!(await H.api("GET", "/api/plugins")).body.keyReady) H.skip("no plugins key on this server (set E2E_PLUGIN_KEY=1 with scripts/e2e.sh)");
    await post(fake.posthog, "/__reset");
    await H.api("DELETE", "/api/plugins/posthog");
    let r = await H.api("POST", "/api/plugins", { catalog: "posthog" });
    if (!r.ok && !/already added/.test(JSON.stringify(r.body))) throw new Error(`add posthog: ${r.status} ${JSON.stringify(r.body)}`);
    if ((await H.api("POST", "/api/plugins/posthog/key", { key: fake.key })).status !== 400) throw new Error("a key without a project id must be refused");
    r = await H.api("POST", "/api/plugins/posthog/key", { key: fake.key, project_id: fake.project, host: "eu" });
    if (!r.ok) throw new Error(`posthog key: ${r.status} ${JSON.stringify(r.body)}`);
    if (JSON.stringify(r.body).includes(fake.key)) throw new Error("the key came back from the plugins list");
    const made = await vc("POST", "projects", { name: `Stats ${Date.now() % 1000000}` });
    const id = made.body.id;
    try {
      await vc("POST", `projects/${id}/roles/autofill`);
      const builder = (((await vc("GET", `projects/${id}/roles`)).body.roles || []).find((x) => x.role === "builder") || {}).bots?.[0];
      const run = (...a) => H.botctl(builder, "code", "analytics", ...a, "--project", id);
      let o = run("events", "--days", "30");
      if (o.code !== 0 || !/Last 30 days: 1234 events, 800 page views, 150 visitors\./.test(o.out)) throw new Error(`events: ${o.out}`);
      o = run("pages");
      if (o.code !== 0 || !/\/pricing {2}120 views/.test(o.out)) throw new Error(`pages: ${o.out}`);
      o = run("funnel", "--steps", "$pageview,signup,purchase");
      if (o.code !== 0 || !/signup {2}500 people {2}50(\.0)?%/.test(o.out)) throw new Error(`funnel: ${o.out}`);
      o = run("funnel", "--steps", "only_one");
      if (o.code === 0) throw new Error("a one-step funnel should be refused");
      if (/phx_/.test(o.out)) throw new Error("the key showed in an error");
      const heard = await calls(fake.posthog);
      if (heard.length !== 3 || !heard.every((c) => c.method === "POST" && c.path === `/api/projects/${fake.project}/query/` && ["HogQLQuery", "FunnelsQuery"].includes(c.body.query.kind))) throw new Error(`PostHog heard: ${JSON.stringify(heard)}`);
      if (heard.some((c) => /insert|update|delete|drop|;/i.test(c.body.query.query || ""))) throw new Error("a write-looking query was sent");
    } finally {
      await vc("DELETE", `projects/${id}`);
      await H.api("DELETE", "/api/plugins/posthog");
    }
  });
};
