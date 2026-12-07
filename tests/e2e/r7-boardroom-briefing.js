// Boardroom Voice v2 routing, Chirp 3 HD group speech, scheduled morning executive briefing & barge-in.
module.exports = (t, H) => {
  const stamp = () => String(Date.now()).slice(-6);

  t("r7-boardroom-briefing", "boardroom Voice v2 routing, Chirp synthesis, and verbal approval guard", async ({ newPage }) => {
    const origV2 = (await H.api("GET", "/api/voice/v2/status")).body?.engine || "legacy";
    const sRes = await H.api("POST", "/api/bots", { name: `Scout7-${stamp()}` });
    const mRes = await H.api("POST", "/api/bots", { name: `Mila7-${stamp()}` });
    const scout = sRes.body, mila = mRes.body;
    if (!scout?.id || !mila?.id) throw new Error("Failed to create temporary R7 test Bots");
    const grpRes = await H.api("POST", "/api/groups", { name: `R7 Boardroom ${stamp()}`, lead: scout.id, members: [scout.id, mila.id] });
    const grp = grpRes.body;
    let approvalAnswered = false;
    try {
      await H.api("PUT", "/api/voice/v2/settings", { engine: "v2" });

      // 1. Chirp 3 HD per-Bot synthesis endpoint.
      const sayRes = await H.api("POST", "/api/voice/v2/say", { botId: scout.id, text: "Revenue is up 12 percent today." });
      if (!sayRes.ok || sayRes.body?.sampleRate !== 24000 || !sayRes.body?.audio) {
        throw new Error(`Unexpected /api/voice/v2/say response: ${sayRes.status} ${JSON.stringify(sayRes.body)}`);
      }

      // 2. STT endpoint validation & mock pass-through.
      const badStt = await H.api("POST", "/api/voice/v2/stt", { pcmBase64: "not-valid!" });
      if (badStt.status !== 400) throw new Error(`Expected 400 on invalid STT base64, got ${badStt.status}`);
      const clipB64 = Buffer.alloc(640).toString("base64");
      const sttRes = await H.api("POST", "/api/voice/v2/stt", { pcmBase64: clipB64 });
      if (!sttRes.ok || typeof sttRes.body?.transcript !== "string") {
        throw new Error(`Unexpected /api/voice/v2/stt response: ${sttRes.status}`);
      }

      // 3. EN/ES mid-sentence & @all Boardroom routing vs unaddressed phrase preservation.
      const midRoute = await H.api("POST", "/api/voice/v2/boardroom/route", {
        memberIds: [scout.id, mila.id],
        text: `Check the numbers, ${mila.name}, what do you think?`,
      });
      if (!midRoute.ok || !Array.isArray(midRoute.body?.targetIds) || !midRoute.body.targetIds.includes(mila.id)) {
        throw new Error(`Mid-sentence vocative routing failed: ${JSON.stringify(midRoute.body)}`);
      }
      const esAllRoute = await H.api("POST", "/api/voice/v2/boardroom/route", {
        memberIds: [scout.id, mila.id],
        text: "Todos, deme su reporte rapido.",
      });
      if (!esAllRoute.ok || !esAllRoute.body?.isEveryone || esAllRoute.body.targetIds?.length !== 2) {
        throw new Error(`Spanish @all routing failed: ${JSON.stringify(esAllRoute.body)}`);
      }
      const multiRoute = await H.api("POST", "/api/voice/v2/boardroom/route", {
        memberIds: [scout.id, mila.id],
        text: `Hey ${scout.name}, hey ${mila.name}, check this`,
      });
      if (!multiRoute.ok || multiRoute.body?.isEveryone || multiRoute.body.targetIds?.length !== 2) {
        throw new Error(`Multi-Bot specific routing failed: ${JSON.stringify(multiRoute.body)}`);
      }
      const unaddressed = await H.api("POST", "/api/voice/v2/boardroom/route", {
        memberIds: [scout.id, mila.id],
        text: "Wait, everyone thinks that already",
      });
      if (!unaddressed.ok || unaddressed.body?.isEveryone || !Array.isArray(unaddressed.body?.targetIds) || unaddressed.body.targetIds.length !== 0) {
        throw new Error(`Unaddressed sentence misrouted: ${JSON.stringify(unaddressed.body)}`);
      }

      // 4. Open approval card blocks spoken/API verbal approval AND blocks Boardroom VoiceTalk UI approval.
      await H.sendViaApi(scout.id, '!tool Bash {"command":"git push origin r7-guard"}');
      const card = await H.waitFor(async () => {
        const w = await H.api("GET", "/api/waiting");
        return (w.body?.open || []).find((it) => it.kind === "approval" && it.botId === scout.id);
      }, { timeout: 20000, what: "Scout7 approval card" });

      const blockedRoute = await H.api("POST", "/api/voice/v2/boardroom/route", {
        memberIds: [scout.id, mila.id],
        text: "Yes, approve that right now.",
      });
      if (!blockedRoute.body?.approvalBlocked || !blockedRoute.body?.cardId) {
        throw new Error(`Boardroom route failed to block verbal approval: ${JSON.stringify(blockedRoute.body)}`);
      }
      const splitBypass = await H.api("POST", "/api/voice/v2/boardroom/route", {
        memberIds: [mila.id],
        text: "What is that? Approve the card?",
      });
      if (!splitBypass.body?.approvalBlocked) {
        throw new Error(`Multi-sentence question bypass failed to block: ${JSON.stringify(splitBypass.body)}`);
      }
      const grpVoiceBlock = await H.api("POST", `/api/groups/${encodeURIComponent(grp.id)}/messages`, {
        text: "Por favor aprueba el despliegue.",
        voice: true,
      });
      if (grpVoiceBlock.status !== 400) {
        throw new Error(`Expected 400 on spoken group approval, got ${grpVoiceBlock.status}`);
      }

      const page = await newPage("desktop");
      await page.addInitScript(() => {
        window.SpeechRecognition = class {
          start() {}
          stop() {}
        };
      });
      await H.openApp(page);
      await page.evaluate((gid) => { location.hash = `#view=group&id=${encodeURIComponent(gid)}`; }, grp.id);
      await page.locator("#gc-text").waitFor({ state: "visible", timeout: 10000 });
      await page.evaluate((gid) => MB.voiceTalk.start("groups", gid), grp.id);
      await page.waitForSelector(".vt .vt-m", { state: "visible", timeout: 8000 });
      await H.sleep(250);
      const msgBefore = ((await H.api("GET", `/api/groups/${encodeURIComponent(grp.id)}`)).body?.messages || []).length;
      await page.evaluate(() => MB.voiceTalk.sendText("Approve it please."));
      await page.locator(".toast.err, .mb-toast.err, [role='status']").first().waitFor({ state: "visible", timeout: 8000 }).catch(() => {});
      await H.sleep(400);
      const msgAfter = ((await H.api("GET", `/api/groups/${encodeURIComponent(grp.id)}`)).body?.messages || []).length;
      if (msgAfter !== msgBefore) throw new Error("Verbal approval slipped into group chat instead of being blocked");
      await page.evaluate(() => MB.voiceTalk.end());
      if (page.errors.length) throw new Error(`Desktop page errors: ${page.errors.join("; ")}`);
      await page.closeAll();

      // Cleanly answer the test approval card via the real card answer path.
      await H.api("POST", `/api/bots/${encodeURIComponent(scout.id)}/messages`, {
        text: (card.options && card.options[1]) || "Deny",
        answer: { messageId: card.messageId, option: 1 },
      });
      approvalAnswered = true;
    } finally {
      await H.api("PUT", "/api/voice/v2/settings", { engine: origV2 }).catch(() => {});
      if (!approvalAnswered) {
        const open = (await H.api("GET", "/api/waiting")).body?.open || [];
        for (const it of open) {
          if (it.kind === "approval" && it.botId === scout.id) {
            await H.api("POST", `/api/bots/${encodeURIComponent(scout.id)}/messages`, {
              text: (it.options && it.options[1]) || "Deny",
              answer: { messageId: it.messageId, option: 1 },
            }).catch(() => {});
          }
        }
      }
      if (grp?.id) await H.api("PATCH", `/api/groups/${encodeURIComponent(grp.id)}`, { status: "archived" }).catch(() => {});
      await H.api("DELETE", `/api/bots/${encodeURIComponent(scout.id)}`).catch(() => {});
      await H.api("DELETE", `/api/bots/${encodeURIComponent(mila.id)}`).catch(() => {});
    }
  });

  t("r7-boardroom-briefing", "morning briefing Settings EN/ES phone layout, WS playback, and barge-in", async ({ newPage }) => {
    const bots = (await H.api("GET", "/api/bots")).body || [];
    const leadBot = bots.find((b) => b.primary) || bots[0];
    if (!leadBot) throw new Error("No Bot available for morning briefing check");
    const origBrief = (await H.api("GET", "/api/briefing")).body?.settings || { enabled: false, timeHhmm: "08:00", timezone: "America/Mexico_City", botId: leadBot.id };
    const origV2 = (await H.api("GET", "/api/voice/v2/status")).body?.engine || "legacy";

    try {
      await H.api("PUT", "/api/voice/v2/settings", { engine: "v2" });

      // 1. Desktop Voice settings -> Morning briefing save + Generate & Audio chunks.
      const page = await newPage("desktop");
      await H.openApp(page);
      await page.evaluate(() => MB.openSettings("voice"));
      await page.locator("[data-vs-briefing]").waitFor({ state: "visible", timeout: 10000 });
      const badTime = await H.api("PUT", "/api/briefing/settings", { timeHhmm: "99:99" });
      if (badTime.status !== 400) throw new Error(`Expected 400 on invalid briefing time, got ${badTime.status}`);
      await page.locator('[data-vs-br="enabled"]').check();
      await page.locator('[data-vs-br="time"]').fill("07:30");
      await page.locator('[data-vs-br="time"]').dispatchEvent("change");
      await H.waitFor(async () => {
        const r = await H.api("GET", "/api/briefing");
        return r.body?.settings?.enabled === true && r.body?.settings?.timeHhmm === "07:30";
      }, { timeout: 8000, what: "briefing settings to persist" });

      const genRes = await H.api("POST", "/api/briefing/generate", { botId: leadBot.id });
      if (!genRes.ok || !genRes.body?.briefing?.id || (genRes.body.briefing.segments || []).length !== 5) {
        throw new Error(`Expected 5-segment morning briefing, got ${JSON.stringify(genRes.body)}`);
      }
      const seg0Res = await H.api("GET", `/api/briefing/${encodeURIComponent(genRes.body.briefing.id)}/audio?segment=0`);
      if (!seg0Res.ok || seg0Res.body?.total !== 5 || (seg0Res.body?.chunks || []).length !== 1) {
        throw new Error(`Expected single-segment stream response, got ${JSON.stringify(seg0Res.body)}`);
      }
      await page.locator('[data-vs="briefing-play"]').click();
      await H.waitFor(async () => (await page.locator('[data-vs-br-note]').textContent() || "").includes("Latest script ready"), { timeout: 8000, what: "briefing Play button click feedback" });
      await page.evaluate(() => MB.voiceV2.stopBriefing());
      await H.shot(page, "r7-briefing-desktop");

      // 2. Live Voice v2 WS briefing playback (button/state sync) + instant barge-in cancellation.
      await page.evaluate((id) => MB.voiceV2.start(id), leadBot.id);
      await page.waitForSelector(".vc-v2", { state: "visible", timeout: 8000 });
      await page.evaluate(() => MB.voiceV2.playBriefing());
      await H.waitFor(async () => page.evaluate(() => MB.voiceV2.events().some((e) => e.type === "briefing_started")), { timeout: 10000, what: "briefing_started WS frame" });
      await page.waitForFunction(() => document.querySelector('[data-vs="briefing-play"]')?.textContent?.includes("Playing"), null, { timeout: 5000 }).catch(() => {});
      const bGen = await page.evaluate(() => MB.voiceV2.events().find((e) => e.type === "briefing_started")?.gen || 0);
      await page.evaluate(() => MB.voiceV2.sendBargeIn());
      await H.waitFor(async () => page.evaluate((g0) => MB.voiceV2.events().some((e) => e.type === "barge_in_ack" && e.gen > g0), bGen), { timeout: 8000, what: "barge_in_ack after briefing" });
      await page.waitForFunction(() => !document.querySelector('[data-vs="briefing-play"]')?.disabled, null, { timeout: 5000 });
      await page.evaluate(() => MB.voiceV2.stop());
      await H.shot(page, "r7-briefing-ws");
      if (page.errors.length) throw new Error(`Desktop page errors: ${page.errors.join("; ")}`);
      await page.closeAll();

      // 3. Follow-up Q&A dispatch works for questions and rejects empty or verbal approval text.
      const badDisp = await H.api("POST", "/api/briefing/dispatch", { botId: leadBot.id, text: "   " });
      if (badDisp.status !== 400) throw new Error(`Expected 400 for empty dispatch text, got ${badDisp.status}`);
      const verbDisp = await H.api("POST", "/api/briefing/dispatch", { botId: leadBot.id, text: "Por favor aprueba la tarjeta." });
      if (verbDisp.status !== 400) throw new Error(`Expected 400 for verbal approval dispatch text, got ${verbDisp.status}`);
      const okDisp = await H.api("POST", "/api/briefing/dispatch", { botId: leadBot.id, text: "Summarize today's calendar items." });
      if (!okDisp.ok || !okDisp.body?.messageId) throw new Error(`Follow-up dispatch failed: ${JSON.stringify(okDisp.body)}`);

      // 4. 390px Phone EN & ES responsive + 44px touch-target check on Settings -> Voice briefing card.
      for (const lang of ["en", "es"]) {
        const phone = await newPage("phone");
        if (lang === "es") await phone.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
        await H.openApp(phone);
        await phone.evaluate(() => MB.openSettings("voice"));
        await phone.locator("[data-vs-briefing]").waitFor({ state: "visible", timeout: 10000 });
        if (lang === "es") {
          await phone.locator("[data-vs-briefing] .mb-card-head", { hasText: "Resumen matutino" }).waitFor({ timeout: 5000 });
        }
        const metrics = await phone.evaluate(() => {
          const card = document.querySelector("[data-vs-briefing]");
          const ctrl = [...card.querySelectorAll("button, select, input[type='time'], .br-toggle")].map((el) => ({
            tag: el.tagName,
            h: Math.round(el.getBoundingClientRect().height),
            w: Math.round(el.getBoundingClientRect().width),
          }));
          return {
            overflow: document.documentElement.scrollWidth - window.innerWidth,
            ctrl,
          };
        });
        if (metrics.overflow > 1) throw new Error(`Horizontal overflow (${metrics.overflow}px) on ${lang} 390px Voice settings`);
        const small = metrics.ctrl.filter((c) => c.w > 0 && c.h > 0 && c.h < 43.5);
        if (small.length) throw new Error(`Controls under 44px on ${lang} 390px phone: ${JSON.stringify(small)}`);
        await H.shot(phone, `r7-briefing-phone-${lang}`);
        if (phone.errors.length) throw new Error(`Phone (${lang}) page errors: ${phone.errors.join("; ")}`);
        await phone.closeAll();
      }
    } finally {
      await H.api("PUT", "/api/briefing/settings", origBrief).catch(() => {});
      await H.api("PUT", "/api/voice/v2/settings", { engine: origV2 }).catch(() => {});
    }
  });
};
