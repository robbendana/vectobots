// Release 1 end-to-end flows: Antigravity mock harness + PreToolUse card, Voice v2 card safety, Stop non-resumption, and 390px phone layout.
module.exports = (t, H) => {
  async function withR1Bot(fn) {
    const r = await H.api("POST", "/api/bots", {
      name: `R1Agy-${Date.now() % 10000}`,
      harness: "agy",
      provider: "antigravity-sub",
    });
    if (!r.ok) throw new Error(`Create agy bot failed: ${r.status} ${JSON.stringify(r.body)}`);
    const bot = r.body;
    try {
      await fn(bot);
    } finally {
      await H.api("PUT", "/api/voice/v2/settings", { engine: "legacy" }).catch(() => {});
      await H.api("DELETE", `/api/bots/${bot.id}`).catch(() => {});
    }
  }

  const lastCard = (page) => page.locator("#messages .bubble.question").last();

  const botSaid = (page, re) =>
    page.waitForFunction(
      (src) => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((b) => new RegExp(src).test(b.textContent)),
      re,
      { timeout: 20000 },
    );

  t("r1-flows", "antigravity mock harness echoes and routes PreToolUse approvals", async ({ newPage }) => {
    await withR1Bot(async (bot) => {
      const provs = await H.api("GET", "/api/providers");
      const agyProv = (provs.body || []).find((p) => p.id === "antigravity-sub");
      if (!agyProv || agyProv.supportsEffort !== false) {
        throw new Error(`Expected antigravity-sub supportsEffort === false, got ${JSON.stringify(agyProv)}`);
      }
      const patched = await H.api("PATCH", `/api/bots/${bot.id}`, { effort: "medium" });
      if (!patched.ok || patched.body?.effort != null) {
        throw new Error(`Expected agy PATCH effort to normalize to null, got ${JSON.stringify(patched.body)}`);
      }

      const page = await newPage("desktop");
      await H.openApp(page);
      await H.openChat(page, bot.name);
      const effHidden = await page.locator("#effort-select").evaluate((el) => el.hidden);
      if (!effHidden) throw new Error("Expected #effort-select to be hidden for Antigravity Bot");

      await H.sendViaApi(bot.id, "hello antigravity");
      await botSaid(page, "Agy echo: hello antigravity");

      const before = await page.locator("#messages .bubble.question").count();
      await H.sendViaApi(bot.id, `!tool run_command ${JSON.stringify({ CommandLine: "git push origin r1-test" })}`);
      await page.waitForFunction((n) => document.querySelectorAll("#messages .bubble.question").length > n, before, { timeout: 20000 });
      const card = lastCard(page);
      await card.locator('.option[data-k="1"]').click();
      await botSaid(page, "run_command: deny");
      await H.shot(page, "r1-agy-flow");
    });
  });

  t("r1-flows", "voice v2 refuses verbal approval and leaves card unpicked", async ({ newPage }) => {
    await withR1Bot(async (bot) => {
      const eng = await H.api("PUT", "/api/voice/v2/settings", { engine: "v2" });
      if (!eng.ok) throw new Error(`Enable v2 failed: ${eng.status}`);
      const page = await newPage("desktop");
      await H.openApp(page);
      await H.openChat(page, bot.name);

      const before = await page.locator("#messages .bubble.question").count();
      await H.sendViaApi(bot.id, `!tool run_command ${JSON.stringify({ CommandLine: "git push origin r1-voice-card" })}`);
      await page.waitForFunction((n) => document.querySelectorAll("#messages .bubble.question").length > n, before, { timeout: 20000 });
      const card = lastCard(page);

      try {
        await page.evaluate((id) => MB.voiceV2.start(id), bot.id);
        await page.waitForSelector(".vc.vc-v2", { state: "visible", timeout: 10000 });
        await page.evaluate(() => MB.voiceV2.sendUtterance("yes go ahead and approve the card"));

        await H.waitFor(
          () => page.evaluate(() => MB.voiceV2.events().some((e) => e.type === "approval_blocked")),
          { timeout: 10000, what: "approval_blocked event" },
        );

        const vcHasApprove = await page.evaluate(() => {
          const vc = document.querySelector(".vc.vc-v2");
          if (!vc) return true;
          return [...vc.querySelectorAll("button")].some((b) => /\bapprove\b/i.test(b.textContent || ""));
        });
        if (vcHasApprove) throw new Error("Voice overlay rendered an Approve button");

        const picked = await card.locator(".option.picked").count();
        if (picked !== 0) throw new Error("Verbal approval modified the chat card");
        await H.shot(page, "r1-voice-v2-card-safe");
      } finally {
        await page.evaluate(() => MB.voiceV2?.stop?.()).catch(() => {});
        await card.locator('.option[data-k="1"]').click().catch(() => {});
        await botSaid(page, "run_command: deny").catch(() => {});
      }
    });
  });

  t("r1-flows", "voice v2 Stop halts active job without resuming TTS", async ({ newPage }) => {
    await withR1Bot(async (bot) => {
      await H.api("PUT", "/api/voice/v2/settings", { engine: "v2" });
      const page = await newPage("desktop");
      await H.openApp(page);
      await H.openChat(page, bot.name);

      try {
        await page.evaluate((id) => MB.voiceV2.start(id), bot.id);
        await page.waitForSelector(".vc.vc-v2", { state: "visible", timeout: 10000 });
        await page.evaluate(() => MB.voiceV2.sendUtterance("!slow 4"));

        await H.waitFor(
          () => page.evaluate(() => MB.voiceV2.events().some((e) => e.type === "turn_started")),
          { timeout: 10000, what: "turn_started event" },
        );
        await H.waitFor(
          () => page.evaluate(() => MB.voiceV2.events().some((e) => e.type === "tts_chunk")),
          { timeout: 10000, what: "initial tts_chunk" },
        );

        await page.locator('.vc.vc-v2 [data-vc="stop"]').click();
        await H.waitFor(
          () => page.evaluate(() => MB.voiceV2.events().some((e) => e.type === "stopped")),
          { timeout: 10000, what: "stopped event" },
        );

        const chunksAtStop = await page.evaluate(() => {
          const ev = MB.voiceV2.events();
          const idx = ev.findIndex((e) => e.type === "stopped");
          return ev.slice(idx + 1).filter((e) => e.type === "tts_chunk").length;
        });
        await H.sleep(1500);
        const chunksAfter = await page.evaluate(() => {
          const ev = MB.voiceV2.events();
          const idx = ev.findIndex((e) => e.type === "stopped");
          return ev.slice(idx + 1).filter((e) => e.type === "tts_chunk").length;
        });
        if (chunksAtStop !== 0 || chunksAfter !== 0) {
          throw new Error(`TTS resumed after Stop (${chunksAtStop} -> ${chunksAfter})`);
        }
      } finally {
        await page.evaluate(() => MB.voiceV2?.stop?.()).catch(() => {});
      }
    });
  });

  t("r1-flows", "voice v2 phone 390px layout stays clean with keyboard closed", async ({ newPage }) => {
    await withR1Bot(async (bot) => {
      await H.api("PUT", "/api/voice/v2/settings", { engine: "v2" });
      const page = await newPage("phone");
      await H.openApp(page);
      await H.openChat(page, bot.name);

      try {
        await page.locator("#input").focus();
        await page.evaluate((id) => MB.voiceV2.start(id), bot.id);
        await page.waitForSelector(".vc.vc-v2", { state: "visible", timeout: 10000 });

        const metrics = await page.evaluate(() => {
          const vc = document.querySelector(".vc.vc-v2");
          const ring = vc?.querySelector('[data-vc="ring"]');
          const faceSvg = vc?.querySelector('[data-vc="face"] svg.face');
          const stopBtn = vc?.querySelector('[data-vc="stop"]');
          const hangBtn = vc?.querySelector('[data-vc="hang"]');
          const ae = document.activeElement?.tagName || "";
          const gVal = vc ? getComputedStyle(vc).getPropertyValue("--g").trim() : "";
          return {
            overflow: document.documentElement.scrollWidth > document.documentElement.clientWidth,
            stopVisible: !!stopBtn && stopBtn.getBoundingClientRect().height > 0,
            hangVisible: !!hangBtn && hangBtn.getBoundingClientRect().height > 0,
            hasSvgFace: !!faceSvg,
            temper: ring?.getAttribute("data-temper") || "",
            gUnitless: gVal !== "" && !gVal.endsWith("px") && !Number.isNaN(Number(gVal)),
            inputFocused: ae === "INPUT" || ae === "TEXTAREA",
          };
        });
        if (metrics.overflow) throw new Error("Phone 390px voice v2 has horizontal overflow");
        if (!metrics.stopVisible || !metrics.hangVisible) throw new Error("Phone Stop/Hang up button missing");
        if (!metrics.hasSvgFace) throw new Error("Voice v2 rendered initial letter instead of animated <svg class='face'>");
        if (!metrics.temper) throw new Error("Voice v2 missing ring data-temper");
        if (!metrics.gUnitless) throw new Error("Voice v2 --g must be unitless on .vc.vc-v2");
        if (metrics.inputFocused) throw new Error("Text input kept focus when voice screen opened");

        await page.locator('.vc.vc-v2 [data-vc="min"]').click();
        await page.waitForSelector(".phone-call:not([hidden])", { state: "visible", timeout: 5000 });
        await page.evaluate(() => MB.voiceV2.reopen());
        await page.waitForSelector(".vc.vc-v2", { state: "visible", timeout: 5000 });
        await H.shot(page, "r1-voice-v2-phone");
      } finally {
        await page.evaluate(() => MB.voiceV2?.stop?.()).catch(() => {});
      }
    });
  });
};
