// R8.1 + R8.2 automated end-to-end checks:
// Living Memory (Decision Records + Entity Notes), Index-first Notion sync & conflict fail-closed + Today cards,
// and Self-Improving Playbooks (2 edits -> inline 5-line proposal in Today -> one-tap Promote -> Undo), EN + ES phone layout.

module.exports = (t, H) => {
  t("r8-memory-playbooks", "living memory CRUD, Index-first Notion sync gating, and conflict fail-closed", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    await page.evaluate(() => MB.memory.show("shared"));
    await page.waitForSelector('#lm-card[data-lm-ready="1"] #lm-form', { timeout: 15000 });

    // 1. Register Notion Index right in UI (#ns-register-form) and create Decision Record + Entity Note.
    await page.locator('#ns-register-form input[name="pageId"]').fill("idx-r8");
    await page.locator('#ns-register-form input[name="title"]').fill("Org Shared Memory Index");
    await page.locator('#ns-register-form button[type="submit"]').click();
    await page.waitForFunction(() => document.querySelector("#ns-card")?.textContent?.includes("Notion Index ready"), null, { timeout: 10000 });

    await page.locator('#lm-form input[name="title"]').fill("R8 Index Order Rule");
    await page.locator('#lm-form input[name="summary"]').fill("Always update Index page before syncing sub-pages.");
    await page.locator('#lm-form input[name="rationale"]').fill("Prevents broken workspace navigation.");
    await page.locator('#lm-form button[type="submit"]').click();
    await page.waitForSelector('#lm-card [data-lm-id]', { timeout: 10000 });

    await page.locator('[data-lm-kind="entity"]').click();
    await page.waitForSelector('[data-lm-kind="entity"][aria-selected="true"]', { timeout: 10000 });
    await page.locator('#lm-form input[name="title"]').fill("Notion Shared Memory");
    await page.locator('#lm-form input[name="summary"]').fill("Canonical operating layer.");
    await page.locator('#lm-form button[type="submit"]').click();
    await page.waitForFunction(() => document.querySelector("#lm-card")?.textContent?.includes("Notion Shared Memory"), null, { timeout: 10000 });

    // 2. Pull linked subpage, propose sync, verify out-of-order fails 409 Conflict, and approve via Today card (HTTP 200).
    const pull1 = await H.api("POST", "/api/notion-sync/pull", {
      pages: [
        { pageId: "idx-r8", role: "index", title: "Org Shared Memory Index", content: "# Index v1" },
        { pageId: "sub-r8", role: "subpage", title: "R8 Index Order Rule", content: "# R8 Index Order Rule\nv1", localSlug: "r8-index-order-rule" },
      ],
    });
    if (pull1.status !== 200 || pull1.body.synced !== 2) throw new Error(`Pull failed: ${JSON.stringify(pull1)}`);

    const prop1 = await H.api("POST", "/api/notion-sync/propose", {
      indexPageId: "idx-r8",
      recordSlugs: ["r8-index-order-rule"],
      indexSummary: "Index includes R8 Index Order Rule",
    });
    if (prop1.status !== 200 || (prop1.body.opIds || []).length !== 2) throw new Error(`Propose failed: ${JSON.stringify(prop1)}`);
    const subOp = prop1.body.opIds[1];

    const outOfOrder = await H.api("POST", `/api/notion-sync/ops/${subOp}/apply`, {});
    if (outOfOrder.status !== 409) throw new Error(`Expected 409 when applying subpage before Index, got ${outOfOrder.status}`);

    const cardsBefore = (await H.api("GET", "/api/cards")).body?.cards || [];
    const syncCard = cardsBefore.find((c) => (c.title || "").includes("Approve Notion Index-first sync"));
    if (!syncCard) throw new Error("Expected Notion sync approval card in GET /api/cards");
    const approveRes = await H.api("POST", `/api/bots/${syncCard.botId}/messages`, {
      text: "Approve sync",
      answer: { messageId: syncCard.messageId, option: 0 },
    });
    if (!approveRes.ok) throw new Error(`Today sync card answer must succeed, got ${approveRes.status}: ${JSON.stringify(approveRes)}`);

    const stateAfterSync = await H.api("GET", "/api/notion-sync/state");
    if ((stateAfterSync.body.pendingOps || []).length !== 0) throw new Error(`Expected pendingOps cleared after Approve sync: ${JSON.stringify(stateAfterSync.body)}`);

    // 3. Two-way conflict test: dirty local + drifted remote -> conflict card -> real HTTP 200 answer clears conflict.
    const decList = await H.api("GET", "/api/living-memory?kind=decision");
    await H.api("PUT", `/api/living-memory/${decList.body.records[0].id}`, { summary: "Local edited v2" });
    const pullConflict = await H.api("POST", "/api/notion-sync/pull", {
      pages: [{ pageId: "sub-r8", role: "subpage", title: "R8 Index Order Rule", content: "# Remote drifted v2", localSlug: "r8-index-order-rule" }],
    });
    if (!pullConflict.body.conflicts?.includes("sub-r8")) throw new Error(`Expected pull conflict on sub-r8: ${JSON.stringify(pullConflict.body)}`);

    const conflictCards = (await H.api("GET", "/api/cards")).body?.cards || [];
    const conflictCard = conflictCards.find((c) => (c.title || "").includes("Notion sync conflict"));
    if (!conflictCard) throw new Error("Expected Notion sync conflict approval card in GET /api/cards");
    const keepNotionRes = await H.api("POST", `/api/bots/${conflictCard.botId}/messages`, {
      text: "Keep Notion",
      answer: { messageId: conflictCard.messageId, option: 1 },
    });
    if (!keepNotionRes.ok) throw new Error(`Conflict card answer must succeed, got ${keepNotionRes.status}: ${JSON.stringify(keepNotionRes)}`);
    const stateResolved = await H.api("GET", "/api/notion-sync/state");
    if (stateResolved.body.conflicts !== 0) throw new Error(`Expected 0 conflicts after Keep Notion: ${JSON.stringify(stateResolved.body)}`);

    await page.reload();
    await H.openApp(page);
    await page.evaluate(() => MB.memory.show("shared"));
    await page.waitForSelector("#ns-card", { timeout: 10000 });
    await H.shot(page, "r8-living-memory-desktop");
  });

  t("r8-memory-playbooks", "repeated owner edits surface inline 5-line Playbook proposal card in Today with one-tap Promote and Undo", async ({ newPage }) => {
    const bots = await H.api("GET", "/api/bots");
    const bot = (bots.body || []).find((b) => !b.hidden) || bots.body[0];
    if (!bot) throw new Error("No Bot found for Playbook E2E");

    // 1. Two matching owner edits trigger concise 5-line Playbook rule proposal in Today.
    const c1 = await H.api("POST", "/api/playbooks/corrections", {
      botId: bot.id,
      before: "Dear colleague, I hope your week is going well and I am writing at considerable length regarding updates.",
      after: "Hi, quick update on this week.",
    });
    if (c1.status !== 200 || c1.body.proposal) throw new Error(`Single edit should not propose yet: ${JSON.stringify(c1)}`);

    const c2 = await H.api("POST", "/api/playbooks/corrections", {
      botId: bot.id,
      before: "Good afternoon, I wanted to follow up extensively with a very long introductory paragraph before getting to the point.",
      after: "Quick Friday check-in.",
    });
    const rule = c2.body?.proposal;
    if (!rule || rule.status !== "proposed") throw new Error(`Second edit should create proposed rule: ${JSON.stringify(c2)}`);

    const cardsRes = await H.api("GET", "/api/cards");
    const proposalCard = (cardsRes.body?.cards || []).find((c) => c.kind === "playbook" && (c.title || "").includes("Playbook rule proposal"));
    if (!proposalCard) throw new Error(`Expected kind='playbook' proposal card in GET /api/cards: ${JSON.stringify(cardsRes.body)}`);
    if ((proposalCard.detail || "").split("\n").length !== 5) {
      throw new Error(`Expected 5-line Playbook proposal detail, got: ${JSON.stringify(proposalCard.detail)}`);
    }

    // 2. Verify Today displays the 5-line Playbook rule inline with proper label (not "New sprint"), and click Promote rule strictly in Today.
    const phone = await newPage("phone");
    await H.openApp(phone);
    await phone.evaluate(() => MB.openView("waiting"));
    await phone.waitForFunction(() => document.body.textContent.includes("Playbook rule proposal"), null, { timeout: 15000 });
    const compactCard = phone.locator(".wt-card.cmp").filter({ hasText: "Playbook rule proposal" });
    if ((await compactCard.count()) > 0 && await compactCard.first().isVisible()) {
      await compactCard.first().click();
    }
    await phone.waitForSelector(".pb-lines", { timeout: 15000 });
    const inlineCheck = await phone.evaluate(() => ({
      lines: document.querySelector(".pb-lines")?.textContent || "",
      hasPlaybookBadge: document.body.textContent.includes("Playbook rule"),
      hasSprintMislabel: document.body.textContent.includes("New sprint"),
    }));
    if (!inlineCheck.lines.includes("Rule:") || !inlineCheck.hasPlaybookBadge || inlineCheck.hasSprintMislabel) {
      throw new Error(`Unexpected Playbook Today card rendering: ${JSON.stringify(inlineCheck)}`);
    }
    await phone.getByRole("button", { name: "Promote rule" }).first().click();
    await phone.waitForFunction(() => !document.querySelector(".pb-lines"), null, { timeout: 10000 });

    // 3. Open Spanish 390px phone page, inspect Bot Playbooks card, check overflow & 44px touch targets, then Undo.
    const esPhone = await newPage("phone", { locale: "es-MX" });
    await esPhone.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
    await H.openApp(esPhone);
    await esPhone.evaluate((id) => MB.memory.show(id), bot.id);
    await esPhone.waitForSelector("#pb-card [data-pb-undo]", { timeout: 15000 });

    const metrics = await esPhone.evaluate(() => {
      const undo = document.querySelector("#pb-card [data-pb-undo]");
      const rect = undo ? undo.getBoundingClientRect() : { height: 0 };
      const overflow = document.documentElement.scrollWidth > window.innerWidth + 1;
      const hasEs = document.body.textContent.includes("Manual auto-mejorable") && undo?.textContent?.trim() === "Deshacer";
      return { height: rect.height, overflow, hasEs };
    });
    if (metrics.overflow) throw new Error("Horizontal overflow detected on 390px phone Playbooks view");
    if (metrics.height < 44) throw new Error(`Phone Undo button below 44px touch target: ${metrics.height}`);
    if (!metrics.hasEs) throw new Error(`Missing Spanish translation on Playbooks phone card: ${JSON.stringify(metrics)}`);
    await H.shot(esPhone, "r8-playbooks-es-phone");

    await esPhone.locator("#pb-card [data-pb-undo]").first().click();
    await esPhone.waitForFunction(() => !document.querySelector("#pb-card [data-pb-undo]"), null, { timeout: 10000 });
  });
};
