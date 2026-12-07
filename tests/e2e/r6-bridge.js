// R6.1 + R6.2 automated end-to-end checks:
// Door 3 Bridges (n8n / Make / Zapier), signed HMAC + replay + SSRF guard,
// Today Approval Pause tap on 390px phone, and zero-secret Bot Blueprint export/import.
const crypto = require("crypto");

module.exports = (t, H) => {
  const BASE = `http://127.0.0.1:${process.env.E2E_PORT || process.env.PORT || "3112"}`;

  function signBody(secret, ts, nonce, bodyStr) {
    const h = crypto.createHmac("sha256", secret).update(`${ts}.${nonce}.${bodyStr}`).digest("hex");
    return `sha256=${h}`;
  }

  t("r6-bridge", "Door 3 signed bridge, Approval Pause on phone, and zero-secret Blueprint roundtrip", async ({ newPage }) => {
    let bridgeId = "";
    let bridgePath = "";
    let bridgeSecret = "";
    let clonedBotId = "";

    const botsRes = await H.api("GET", "/api/bots");
    const leadBot = (botsRes.body || []).find((b) => b.primary) || (botsRes.body || [])[0];
    if (!leadBot) throw new Error("No Bot available for r6-bridge test");

    try {
      // 1. Desktop Door 3: create an n8n bridge and verify secret + starters render.
      const page = await newPage("desktop");
      await H.openApp(page);
      await page.evaluate(() => MB.openApps());
      await page.waitForSelector('.vb-door-tab[data-door="door3"]', { timeout: 15000 });
      await page.locator('.vb-door-tab[data-door="door3"]').click();
      await page.waitForSelector("[data-bridge-form]", { timeout: 10000 });

      await page.locator('[data-bf="name"]').fill("E2E n8n Sync Bridge");
      await page.locator('[data-bf="platform"]').selectOption("n8n");
      await page.locator('[data-bridge-submit]').click();

      await page.waitForSelector("[data-bridge-secret]", { timeout: 10000 });
      bridgeSecret = (await page.locator("[data-bridge-secret]").textContent() || "").trim();
      const endpointText = (await page.locator("[data-bridge-endpoint]").textContent() || "").trim();
      if (!bridgeSecret.startsWith("whsec_")) throw new Error(`Expected whsec_ secret, got: ${bridgeSecret}`);
      bridgePath = new URL(endpointText).pathname;

      const listRes = await H.api("GET", "/api/bridges");
      const created = (listRes.body?.bridges || []).find((b) => b.path === bridgePath);
      if (!created) throw new Error(`Created bridge not found in GET /api/bridges (${bridgePath})`);
      bridgeId = created.id;
      if (JSON.stringify(listRes.body).includes(bridgeSecret)) {
        throw new Error("GET /api/bridges leaked hmac_key secret");
      }

      if ((await page.locator("[data-starter-copy]").count()) < 3) {
        throw new Error("Expected 3 starter templates (n8n, Make, Zapier) in Door 3");
      }
      await H.shot(page, "r6-door3-bridges");

      // 2. Webhook security & Approval Pause contract.
      const ts = Math.floor(Date.now() / 1000);
      const okPayload = JSON.stringify({
        external_run_id: "exec-r6-101",
        title: "Approve n8n customer sync",
        summary: "Sync 4 new CRM leads after human check.",
        risky: true,
      });

      const badRes = await fetch(BASE + bridgePath, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-SuperBot-Timestamp": String(ts),
          "X-SuperBot-Nonce": "nonce-r6-bad-01",
          "X-SuperBot-Signature": "sha256=" + "0".repeat(64),
        },
        body: okPayload,
      });
      if (badRes.status !== 401) throw new Error(`Expected 401 for bad HMAC, got ${badRes.status}`);

      const ssrfPayload = JSON.stringify({
        title: "Blocked callback test",
        callback_url: "http://169.254.169.254/latest/meta-data",
      });
      const ssrfRes = await fetch(BASE + bridgePath, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-SuperBot-Timestamp": String(ts),
          "X-SuperBot-Nonce": "nonce-r6-ssrf-01",
          "X-SuperBot-Signature": signBody(bridgeSecret, ts, "nonce-r6-ssrf-01", ssrfPayload),
        },
        body: ssrfPayload,
      });
      if (ssrfRes.status !== 400) throw new Error(`Expected 400 for metadata SSRF callback, got ${ssrfRes.status}`);

      const okNonce = "nonce-r6-ok-01";
      const okSig = signBody(bridgeSecret, ts, okNonce, okPayload);
      const okRes = await fetch(BASE + bridgePath, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-SuperBot-Timestamp": String(ts),
          "X-SuperBot-Nonce": okNonce,
          "X-SuperBot-Signature": okSig,
        },
        body: okPayload,
      });
      if (okRes.status !== 202) throw new Error(`Expected 202 awaiting_approval, got ${okRes.status}`);

      const replayRes = await fetch(BASE + bridgePath, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-SuperBot-Timestamp": String(ts),
          "X-SuperBot-Nonce": okNonce,
          "X-SuperBot-Signature": okSig,
        },
        body: okPayload,
      });
      if (replayRes.status !== 401) throw new Error(`Expected 401 on replayed nonce, got ${replayRes.status}`);

      // 3. Phone (390px) Door 3 responsive check + Today Approval Pause resolution.
      const phone = await newPage("phone");
      await H.openApp(phone);
      await phone.setViewportSize({ width: 390, height: 844 });
      await phone.evaluate(() => MB.openApps());
      await phone.waitForSelector('.vb-door-tab[data-door="door3"]', { timeout: 15000 });
      await phone.locator('.vb-door-tab[data-door="door3"]').click();
      await phone.waitForSelector("[data-bridge-submit]", { timeout: 10000 });
      const doorOverflow = await phone.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
      if (doorOverflow) throw new Error("Door 3 overflows horizontally on 390px phone");
      const btnBox = await phone.locator("[data-bridge-submit]").boundingBox();
      if (!btnBox || btnBox.height < 43.5) throw new Error(`Phone Create bridge button too small: ${btnBox?.height}px`);

      await phone.evaluate(() => { MB.closeApps?.(); MB.openView("waiting"); });
      const card = phone.locator(".wt-card", { hasText: "Approve n8n customer sync" }).first();
      await card.waitFor({ timeout: 15000 });
      const approveBtn = card.locator('[data-answer="0"]').first();
      if (!(await approveBtn.isVisible().catch(() => false))) await card.click();
      await approveBtn.waitFor({ timeout: 5000 });
      const todayOverflow = await phone.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1);
      if (todayOverflow) throw new Error("Today Approval Pause card overflows horizontally on 390px phone");
      await H.shot(phone, "r6-approval-pause-phone");

      await approveBtn.click();
      await H.waitFor(async () => {
        const rr = await H.api("GET", `/api/bridges/runs?bridge_id=${encodeURIComponent(bridgeId)}`);
        return (rr.body?.runs || []).some((r) => r.status === "completed" && r.decision === "approved");
      }, { timeout: 15000, what: "bridge run to transition to completed after phone approval" });

      // 3b. Second signed webhook -> tap Deny on Today -> verify denied/halted status.
      const denyNonce = "nonce-r6-deny-02";
      const denyPayload = JSON.stringify({
        external_run_id: "exec-r6-102",
        title: "Approve n8n second check",
        summary: "Second check to verify Deny halts workflow.",
        risky: true,
      });
      const denyHook = await fetch(BASE + bridgePath, {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "X-SuperBot-Timestamp": String(ts),
          "X-SuperBot-Nonce": denyNonce,
          "X-SuperBot-Signature": signBody(bridgeSecret, ts, denyNonce, denyPayload),
        },
        body: denyPayload,
      });
      if (denyHook.status !== 202) throw new Error(`Expected 202 for second pause run, got ${denyHook.status}`);
      const denyCard = phone.locator(".wt-card", { hasText: "Approve n8n second check" }).first();
      await denyCard.waitFor({ timeout: 15000 });
      const denyBtn = denyCard.locator('[data-answer="1"]').first();
      if (!(await denyBtn.isVisible().catch(() => false))) await denyCard.click();
      await denyBtn.click();
      await H.waitFor(async () => {
        const rr = await H.api("GET", `/api/bridges/runs?bridge_id=${encodeURIComponent(bridgeId)}`);
        return (rr.body?.runs || []).some((r) => r.externalRunId === "exec-r6-102" && r.status === "denied" && r.decision === "denied");
      }, { timeout: 15000, what: "second bridge run to transition to denied after phone Deny tap" });

      // 3c. Spanish (es) 390px phone Door 3 check.
      const phoneEs = await newPage("phone");
      await phoneEs.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
      await H.openApp(phoneEs);
      await phoneEs.setViewportSize({ width: 390, height: 844 });
      await phoneEs.evaluate(() => MB.openApps());
      await phoneEs.waitForSelector('.vb-door-tab[data-door="door3"]', { timeout: 15000 });
      await phoneEs.locator('.vb-door-tab[data-door="door3"]').click();
      await phoneEs.locator(".vb-door-card h5", { hasText: "Puentes de automatización" }).waitFor({ timeout: 8000 });
      if (await phoneEs.evaluate(() => document.documentElement.scrollWidth > window.innerWidth + 1)) {
        throw new Error("Spanish Door 3 overflows horizontally on 390px phone");
      }
      const esBtnBox = await phoneEs.locator("[data-bp-import-go]").boundingBox();
      if (!esBtnBox || esBtnBox.height < 43.5) throw new Error(`Spanish Import button too small on phone: ${esBtnBox?.height}px`);

      // 4. Zero-secret Blueprint export + UI import with paused routines.
      const bpRes = await H.api("GET", `/api/bots/${encodeURIComponent(leadBot.id)}/blueprint`);
      if (bpRes.status !== 200 || bpRes.body?.format !== "vectobots-blueprint" || bpRes.body?.version !== 2) {
        throw new Error(`Invalid blueprint export response: ${bpRes.status}`);
      }
      if (JSON.stringify(bpRes.body).includes(bridgeSecret)) {
        throw new Error("Blueprint export leaked bridge webhook secret");
      }
      const mdRes = await fetch(`${BASE}/api/bots/${encodeURIComponent(leadBot.id)}/blueprint?format=md`, {
        headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") },
      });
      if (mdRes.status !== 200 || !(await mdRes.text()).includes("# Bot Blueprint:")) {
        throw new Error("Markdown blueprint export failed");
      }

      const sampleBp = {
        ...bpRes.body,
        name: "R6 Blueprint Clone",
        routines: [{ name: "Cloned triage", cron: "0 9 * * 1-5", instruction: "Draft replies only; never send." }],
      };
      const bpBox = page.locator("[data-bp-import-text]");
      await bpBox.fill(JSON.stringify(sampleBp));
      await page.locator("[data-bp-import-go]").click();
      await page.waitForSelector("[data-bp-status], .vb-door-stack .st-error", { timeout: 10000 });
      const bpErrCount = await page.locator(".vb-door-stack .st-error").count();
      if (bpErrCount) {
        throw new Error(`Blueprint import UI error: ${await page.locator(".vb-door-stack .st-error").first().textContent()}`);
      }

      const afterBots = await H.api("GET", "/api/bots");
      const cloned = (afterBots.body || []).find((b) => b.name === "R6 Blueprint Clone");
      if (!cloned) throw new Error("Cloned Bot from Blueprint import not found");
      clonedBotId = cloned.id;
      const clonedRoutines = (await H.api("GET", `/api/bots/${encodeURIComponent(clonedBotId)}/routines`)).body || [];
      if (clonedRoutines.length !== 1 || clonedRoutines[0].enabled !== false) {
        throw new Error("Imported blueprint routine must start paused");
      }
    } finally {
      if (bridgeId) await H.api("DELETE", `/api/bridges/${encodeURIComponent(bridgeId)}`).catch(() => {});
      if (clonedBotId) await H.api("DELETE", `/api/bots/${encodeURIComponent(clonedBotId)}`).catch(() => {});
    }
  });
};
