// Autonomous VectoCode Studio (R9): parallel worktrees, visual QA screenshots/axe,
// Security Diff Audit, single visual approval card (desktop + 390px phone),
// verified Deploy to main + SHA receipt, and clean Rollback.
const REPO = "acme-test/coaching-site";

module.exports = (t, H) => {
  const vc = (m, p, b, o) => H.api(m, `/api/vc/${p}`, b, o);
  const asBot = { noAuth: true, headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } };

  t("r9-studio", "parallel worktrees, visual QA screenshots, security audit, and verified main deploy + rollback (desktop + 390px phone)", async (ctx) => {
    const page = await ctx.newPage("desktop");
    await H.openApp(page, "view=code");

    if ((await H.api("GET", "/api/github/status")).body.state !== "connected") {
      await page.evaluate(() => MB.openApps("github"));
      await page.waitForSelector("#apps:not([hidden]) .gh", { state: "visible", timeout: 10000 });
      await Promise.all([
        page.waitForURL(/github=connected/, { timeout: 20000 }).catch(() => {}),
        page.locator("#apps [data-gh=setup], #apps [data-gh=signin]").first().click(),
      ]);
      await page.waitForSelector("#apps:not([hidden]) .gh-list", { state: "visible", timeout: 20000 });
      await page.evaluate(() => MB.closeApps?.());
    }

    const copies = (await H.api("GET", "/api/code/projects")).body.projects || [];
    if (!copies.find((p) => p.repo === REPO && p.status === "ready")) {
      const cp = await H.api("POST", "/api/code/projects", { repo: REPO });
      if (!cp.ok) throw new Error(`copy repo failed: ${cp.status} ${JSON.stringify(cp.body)}`);
      await H.waitFor(async () => ((await H.api("GET", "/api/code/projects")).body.projects || []).find((p) => p.repo === REPO && p.status === "ready"), {
        timeout: 30000,
        what: "repo copy ready",
      });
    }

    const made = await vc("POST", "projects", { name: `Studio ${Date.now() % 1000000}`, repo: REPO });
    if (!made.ok) throw new Error(`create project failed: ${made.status} ${JSON.stringify(made.body)}`);
    const id = made.body.id;

    try {
      await vc("POST", `projects/${id}/roles/autofill`);
      await vc("POST", `projects/${id}/roles/confirm`);
      const roles = Object.fromEntries(((await vc("GET", `projects/${id}/roles`)).body.roles || []).map((x) => [x.role, x.bots]));
      const lead = (roles.lead && roles.lead[0]) || roles.builder[0];
      const builder = roles.builder[0];

      // 1. Overlapping scopes must be rejected fail-closed with 409 Conflict.
      const overlap = await vc("POST", `projects/${id}/studio/runs`, {
        from: lead,
        title: "Overlapping test",
        goal: "Verify scope guard rejects overlaps",
        tasks: [
          { task_id: "ov-a", goal: "Edit root dir", scope: ["assets"] },
          { task_id: "ov-b", goal: "Edit nested file", scope: ["assets/theme.css"] },
        ],
      }, asBot);
      if (overlap.status !== 409) throw new Error(`Expected 409 on overlapping scopes, got ${overlap.status}: ${JSON.stringify(overlap.body)}`);

      // 2. Launch 2 non-overlapping parallel worktrees, write & commit concurrently, then integrate cleanly.
      const created = await vc("POST", `projects/${id}/studio/runs`, {
        from: lead,
        title: "Refresh coaching hero",
        goal: "Update homepage headline and add responsive studio stylesheet",
        tasks: [
          { task_id: `r9-html-${Date.now() % 10000}`, goal: "Update landing HTML", scope: ["index.html"] },
          { task_id: `r9-css-${Date.now() % 10000}`, goal: "Add responsive studio CSS", scope: ["studio.css"] },
        ],
      }, asBot);
      if (!created.ok) throw new Error(`studio create failed: ${created.status} ${JSON.stringify(created.body)}`);
      const runId = created.body.run.id;
      const tHtml = created.body.run.tasks[0].task_id;
      const tCss = created.body.run.tasks[1].task_id;

      const [w1, w2] = await Promise.all([
        vc("POST", `projects/${id}/build/write`, {
          from: builder,
          task_id: tHtml,
          path: "index.html",
          text: '<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Studio After</title><link rel="stylesheet" href="studio.css"></head><body><main><h1>Coaching Studio Ready</h1><p>Verified layout.</p></main></body></html>\n',
        }, asBot),
        vc("POST", `projects/${id}/build/write`, {
          from: builder,
          task_id: tCss,
          path: "studio.css",
          text: "body { font-family: system-ui, sans-serif; color: #111; background: #fff; margin: 0; padding: 24px; }\n",
        }, asBot),
      ]);
      if (!w1.ok || !w2.ok) throw new Error(`parallel writes failed: ${w1.status}/${w2.status}`);

      const [c1, c2] = await Promise.all([
        vc("POST", `projects/${id}/build/commit`, { from: builder, task_id: tHtml, message: "Update landing markup" }, asBot),
        vc("POST", `projects/${id}/build/commit`, { from: builder, task_id: tCss, message: "Add studio CSS" }, asBot),
      ]);
      if (!c1.ok || !c2.ok) throw new Error(`parallel commits failed: ${c1.status}/${c2.status}`);

      const integrated = await vc("POST", `projects/${id}/studio/runs/${runId}/integrate`, { from: lead }, asBot);
      if (!integrated.ok || integrated.body.run.status !== "integrated") {
        throw new Error(`studio integrate failed: ${integrated.status} ${JSON.stringify(integrated.body)}`);
      }

      // 3. Visual QA screenshots + axe-core + Security Diff Audit -> single approval card.
      const qa = await vc("POST", `projects/${id}/studio/runs/${runId}/qa`, { from: lead }, asBot);
      if (!qa.ok || qa.body.ready !== true || qa.body.run.status !== "qa_ready") {
        throw new Error(`studio qa failed: ${qa.status} ${JSON.stringify(qa.body)}`);
      }
      if (qa.body.run.security?.verdict !== "pass" || qa.body.run.visual?.axe?.blocking !== 0) {
        throw new Error(`unexpected QA/security summary: ${JSON.stringify(qa.body.run)}`);
      }
      for (const shot of ["before-desktop.png", "after-desktop.png", "before-phone.png", "after-phone.png"]) {
        const res = await fetch(`${H.BASE}/api/vc/projects/${id}/studio/runs/${runId}/shots/${shot}`, {
          headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") },
        });
        const buf = await res.arrayBuffer();
        if (res.status !== 200 || buf.byteLength < 1000) throw new Error(`Invalid shot ${shot}: status=${res.status} bytes=${buf.byteLength}`);
      }

      // 4. Bots must never trigger deploy or rollback (403 Forbidden).
      if ((await vc("POST", `projects/${id}/studio/runs/${runId}/deploy`, { confirm: "main" }, asBot)).status !== 403) {
        throw new Error("Bot studio deploy must return 403");
      }
      if ((await vc("POST", `projects/${id}/studio/runs/${runId}/rollback`, { confirm: "rollback" }, asBot)).status !== 403) {
        throw new Error("Bot studio rollback must return 403");
      }

      // 5. Desktop Decide view shows ONE single visual approval card with loaded screenshots.
      await page.evaluate((pid) => { location.hash = `#view=code&id=${encodeURIComponent(pid)}`; }, id);
      const card = page.locator(`[data-studio-card="${runId}"]`);
      await card.waitFor({ state: "visible", timeout: 15000 });
      const extraCards = await page.locator("#vx-abody .vx-dec:not(.vx-st-card)").count();
      if (extraCards !== 0) throw new Error(`Expected single visual approval card without duplicate raw cards, saw ${extraCards} extra cards`);
      const imgsLoaded = await card.evaluate((el) => [...el.querySelectorAll("img")].every((img) => img.complete && img.naturalWidth > 0));
      if (!imgsLoaded) throw new Error("Not all Studio comparison screenshots loaded in Decide card");
      await H.shot(page, "r9-studio-desktop");

      // 6. Phone (390x844): zero horizontal overflow, >= 44px tap targets, one-tap Deploy + Verify SHA + Rollback.
      const phone = await ctx.newPage("phone");
      await H.openApp(phone, `view=code&id=${encodeURIComponent(id)}`);
      await phone.locator('.vx-sw[data-pane="art"]').click();
      const pCard = phone.locator(`[data-studio-card="${runId}"]`);
      await pCard.waitFor({ state: "visible", timeout: 15000 });
      const layout = await pCard.evaluate((el) => {
        const btns = [...el.querySelectorAll("button")].map((b) => Math.round(b.getBoundingClientRect().height));
        return { overflow: document.documentElement.scrollWidth > window.innerWidth, minBtnH: btns.length ? Math.min(...btns) : 0 };
      });
      if (layout.overflow) throw new Error("Phone 390px layout overflowed horizontally on Studio card");
      if (layout.minBtnH < 44) throw new Error(`Phone Studio button tap height ${layout.minBtnH}px < 44px`);

      await pCard.locator('[data-studio="deploy"]').click();
      await pCard.locator('[data-studio="deploy-yes"]').click();
      await pCard.locator(".vx-st-receipt", { hasText: "Deploy verified on main" }).waitFor({ state: "visible", timeout: 15000 });
      const afterDep = (await vc("GET", `projects/${id}/studio/runs/${runId}`)).body.run;
      if (afterDep.status !== "deployed" || !afterDep.deploy_verified || !afterDep.deploy_sha) {
        throw new Error(`Expected verified deploy receipt, got: ${JSON.stringify(afterDep)}`);
      }

      await pCard.locator('[data-studio="rollback"]').click();
      await pCard.locator('[data-studio="rollback-yes"]').click();
      await pCard.locator(".vx-st-receipt", { hasText: "Rollback verified" }).waitFor({ state: "visible", timeout: 15000 });
      const afterRb = (await vc("GET", `projects/${id}/studio/runs/${runId}`)).body.run;
      if (afterRb.status !== "rolled_back" || !afterRb.rollback_verified || !afterRb.rollback_sha) {
        throw new Error(`Expected verified rollback receipt, got: ${JSON.stringify(afterRb)}`);
      }
      await H.shot(phone, "r9-studio-phone");

      // 7. Spanish localization check on 390px phone card with zero horizontal overflow.
      const esPhone = await ctx.newPage("phone");
      await esPhone.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
      await H.openApp(esPhone, `view=code&id=${encodeURIComponent(id)}`);
      await esPhone.locator('.vx-sw[data-pane="art"]').click();
      await esPhone.locator(`[data-studio-card="${runId}"] .vx-rs`, { hasText: "Studio autónomo" }).waitFor({ state: "visible", timeout: 15000 });
      const esOverflow = await esPhone.evaluate(() => document.documentElement.scrollWidth > window.innerWidth);
      if (esOverflow) throw new Error("Phone 390px Studio card overflowed horizontally in Spanish");

      // 8. Unsafe commit triggers qa_blocked, leaves decision_id empty, and refuses deploy (409).
      const blkRun = await vc("POST", `projects/${id}/studio/runs`, {
        from: lead,
        title: "Blocked unsafe build",
        goal: "Verify security diff block prevents deploy card",
        tasks: [
          { task_id: `r9-blk1-${Date.now() % 10000}`, goal: "Safe doc", scope: ["notes.txt"] },
          { task_id: `r9-blk2-${Date.now() % 10000}`, goal: "Unsafe script", scope: ["bad.js"] },
        ],
      }, asBot);
      if (!blkRun.ok) throw new Error(`blocked studio create failed: ${blkRun.status}`);
      const blkId = blkRun.body.run.id;
      const [bt1, bt2] = blkRun.body.run.tasks.map((x) => x.task_id);
      const bw1 = await vc("POST", `projects/${id}/build/write`, { from: builder, task_id: bt1, path: "notes.txt", text: "hi\n" }, asBot);
      const bw2 = await vc("POST", `projects/${id}/build/write`, { from: builder, task_id: bt2, path: "bad.js", text: "eval('unsafe');\n" }, asBot);
      if (!bw1.ok || !bw2.ok) throw new Error(`blocked studio write failed: ${bw1.status}/${bw2.status}`);
      const bc1 = await vc("POST", `projects/${id}/build/commit`, { from: builder, task_id: bt1, message: "Note" }, asBot);
      const bc2 = await vc("POST", `projects/${id}/build/commit`, { from: builder, task_id: bt2, message: "Bad script" }, asBot);
      if (!bc1.ok || !bc2.ok) throw new Error(`blocked studio commit failed: ${bc1.status}/${bc2.status}`);
      const bi = await vc("POST", `projects/${id}/studio/runs/${blkId}/integrate`, { from: lead }, asBot);
      if (!bi.ok) throw new Error(`blocked studio integrate failed: ${bi.status}`);
      const blkQa = await vc("POST", `projects/${id}/studio/runs/${blkId}/qa`, { from: lead }, asBot);
      if (!blkQa.ok || blkQa.body.ready !== false || blkQa.body.run.status !== "qa_blocked" || blkQa.body.run.decision_id) {
        throw new Error(`Expected qa_blocked with empty decision_id, got: ${JSON.stringify(blkQa.body)}`);
      }
      if ((await vc("POST", `projects/${id}/studio/runs/${blkId}/deploy`, { confirm: "main" })).status !== 409) {
        throw new Error("Expected 409 deploying qa_blocked run");
      }

      if (page.errors.length || phone.errors.length || esPhone.errors.length) {
        throw new Error(`Browser console/page errors: desktop=${page.errors.join(";")} phone=${phone.errors.join(";")} es=${esPhone.errors.join(";")}`);
      }
    } finally {
      await H.api("PUT", "/api/settings", { ui_lang: "" }).catch(() => {});
      await vc("DELETE", `projects/${id}`).catch(() => {});
    }
  });
};
