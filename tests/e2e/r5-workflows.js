// R5.3 automated end-to-end checks: 3 Small-Org starter showcase workflow templates
// (API contract, paused draft-first installation, approval guardrails, desktop + 390px phone + ES).
module.exports = (t, H) => {
  const STARTER_IDS = ["email-triage-drafts", "outreach-follow-up", "meeting-notes-actions"];

  t("r5-workflows", "Small-Org showcase workflows expose draft-first approval templates and install paused on desktop + phone", async ({ newPage }) => {
    const res = await H.api("GET", "/api/routine-templates");
    if (res.status !== 200 || !Array.isArray(res.body)) throw new Error("GET /api/routine-templates failed");
    const starters = res.body.filter((x) => x.category === "starter-org");
    if (starters.length !== 3) throw new Error(`Expected 3 starter-org workflows, found ${starters.length}`);
    for (const id of STARTER_IDS) {
      const tpl = starters.find((x) => x.id === id);
      if (!tpl) throw new Error(`Missing starter workflow ${id}`);
      if (!tpl.approval_gated || tpl.safety !== "draft_approval") throw new Error(`${id} must require draft approval`);
      if (!/NEVER send/i.test(tpl.instruction || "") || !/approval card/i.test(tpl.instruction || "")) {
        throw new Error(`${id} instruction must enforce draft-only approval guardrail`);
      }
    }

    const lead = (await H.api("GET", "/api/bots")).body.find((b) => b.primary);
    const createdIds = [];
    try {
      const page = await newPage("desktop");
      await H.openApp(page);
      await page.evaluate(() => MB.openView("routines"));
      await page.locator('[data-act="templates"]:visible').first().waitFor({ timeout: 8000 });
      await page.locator('[data-act="templates"]:visible').first().click();

      await page.locator(".rt-tpl-h", { hasText: "Starter workflows" }).waitFor({ timeout: 5000 });
      if ((await page.locator(".rt-tpl .rt-tpl-tag").count()) !== 3) {
        throw new Error("Expected 3 Drafts first safety badges inside template picker");
      }

      const addBtn = page.locator('[data-tpl="email-triage-drafts"]');
      await addBtn.click();
      await page.waitForFunction(
        () => document.querySelector('[data-tpl="email-triage-drafts"]')?.textContent.includes("Added"),
        null,
        { timeout: 6000 },
      );
      const meetBtn = page.locator('[data-tpl="meeting-notes-actions"]');
      await meetBtn.click();
      await page.waitForFunction(
        () => document.querySelector('[data-tpl="meeting-notes-actions"]')?.textContent.includes("Added"),
        null,
        { timeout: 6000 },
      );
      await page.locator('.rt-modal [data-close]').first().click();

      const row = page.locator(".rt-row.off", { hasText: "Email triage & smart drafts" }).first();
      await row.waitFor({ timeout: 6000 });
      await page.locator(".rt-row.off", { hasText: "Meeting notes to actions" }).first().waitFor({ timeout: 6000 });
      const rid = await row.getAttribute("data-id");
      if (rid) {
        createdIds.push(rid);
        const runRes = await H.api("POST", `/api/routines/${rid}/run`);
        if (runRes.status !== 200 || !runRes.body?.ok) {
          throw new Error(`POST /api/routines/${rid}/run failed: ${runRes.status}`);
        }
      }
      await H.shot(page, "r5-workflows-desktop");

      // Phone 390px + Spanish layout check.
      const phone = await newPage("phone");
      await phone.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
      await H.openApp(phone);
      await phone.setViewportSize({ width: 390, height: 844 });
      await phone.evaluate(() => MB.openView("routines"));
      await phone.locator('[data-act="templates"]:visible').first().waitFor({ timeout: 8000 });
      await phone.locator('[data-act="templates"]:visible').first().click();
      await phone.locator('[data-tpl="outreach-follow-up"]').waitFor({ timeout: 5000 });
      const overflow = await phone.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
      if (overflow) throw new Error("Phone 390px overflows horizontally in template gallery");
      const btnBox = await phone.locator('[data-tpl="outreach-follow-up"]').boundingBox();
      if (!btnBox || btnBox.height < 43.5) throw new Error(`Phone Add button too small: ${btnBox?.height}px`);
      await H.shot(phone, "r5-workflows-phone-es");
    } finally {
      for (const id of createdIds) await H.api("DELETE", `/api/routines/${id}`).catch(() => {});
      if (lead) {
        for (const r of (await H.api("GET", `/api/bots/${lead.id}/routines`)).body || []) {
          if (["Email triage & smart drafts", "Smart outreach & follow-up", "Meeting notes to actions"].includes(r.name)) {
            await H.api("DELETE", `/api/routines/${r.id}`).catch(() => {});
          }
        }
      }
    }
  });
};
