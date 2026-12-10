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

  t("r1-flows", "settings voice renders 4 engine modes and 3 ready realtime providers", async ({ newPage }) => {
    const orig = (await H.api("GET", "/api/voice/v2/status")).body?.engine || "auto";
    const page = await newPage("desktop");
    await H.openApp(page);
    try {
      await page.evaluate(() => MB.openSettings("voice"));
      await page.locator('input[name="vs-engine"][value="local"]').waitFor({ state: "visible", timeout: 8000 });
      const info = await page.evaluate(() => ({
        engines: [...document.querySelectorAll('input[name="vs-engine"]')].map((x) => x.value),
        providers: ["gemini", "openai", "xai"].map((id) => {
          const row = document.querySelector(`[data-prov="${id}"]`);
          const radio = document.querySelector(`input[name="vs-prov"][value="${id}"]`);
          return { id, exists: !!row, enabled: !!radio && !radio.disabled, off: row?.classList.contains("off") };
        }),
      }));
      for (const mode of ["auto", "realtime", "local", "v2"]) {
        if (!info.engines.includes(mode)) throw new Error(`Missing voice engine radio: ${mode}`);
      }
      for (const p of info.providers) {
        if (!p.exists || !p.enabled || p.off) throw new Error(`Realtime provider not enabled in Settings: ${JSON.stringify(p)}`);
      }
      await page.locator('input[name="vs-engine"][value="local"]').check();
      await H.waitFor(
        () => page.locator('[data-vs-eff]').textContent().then((s) => /Free local voice/.test(s || "")).catch(() => false),
        { timeout: 6000, what: "Settings Voice active indicator updates to Free local voice" },
      );
      await H.shot(page, "r1-voice-settings-4modes");
    } finally {
      await H.api("PUT", "/api/voice/v2/settings", { engine: orig }).catch(() => {});
    }
  });

  t("r1-flows", "free local voice starts via call button without keys, streams local_tts, and honors Stop and card safety", async ({ newPage }) => {
    const orig = (await H.api("GET", "/api/voice/v2/status")).body?.engine || "auto";
    await withR1Bot(async (bot) => {
      const eng = await H.api("PUT", "/api/voice/v2/settings", { engine: "local" });
      if (!eng.ok) throw new Error(`Enable local voice failed: ${eng.status}`);
      const page = await newPage("desktop");
      await H.openApp(page);
      await H.openChat(page, bot.name);
      let card = null;

      try {
        await page.evaluate((id) => MB.voice.call(id), bot.id);
        await page.waitForSelector(".vc.vc-v2", { state: "visible", timeout: 10000 });
        await H.waitFor(
          () => page.evaluate(() => MB.voiceV2.events().some((e) => e.type === "ready" && e.mode === "local")),
          { timeout: 8000, what: "local voice ready frame" },
        );
        const ui = await page.evaluate(() => ({
          badge: document.querySelector(".vc.vc-v2 .vc-live span")?.textContent?.trim() || "",
          hasFace: !!document.querySelector('.vc.vc-v2 [data-vc="face"] svg.face'),
        }));
        if (ui.badge !== "Local voice") throw new Error(`Expected Local voice header badge, got "${ui.badge}"`);
        if (!ui.hasFace) throw new Error("Local voice overlay missing animated <svg class='face'>");

        await page.evaluate(() => MB.voiceV2.sendLocalUtterance("hello local mode", "en-US"));
        await H.waitFor(
          () => page.evaluate(() => MB.voiceV2.events().some((e) => e.type === "local_tts" && /hello local mode/i.test(e.text || ""))),
          { timeout: 12000, what: "local_tts sentence event" },
        );

        await page.evaluate(() => MB.voiceV2.sendLocalUtterance("!slow 4", "en-US"));
        await H.waitFor(
          () => page.evaluate(() => MB.voiceV2.events().filter((e) => e.type === "turn_started").length >= 2),
          { timeout: 10000, what: "second turn_started for slow local turn" },
        );
        await page.locator('.vc.vc-v2 [data-vc="stop"]').click();
        await H.waitFor(
          () => page.evaluate(() => MB.voiceV2.events().some((e) => e.type === "stopped")),
          { timeout: 6000, what: "stopped frame on local voice Stop" },
        );
        await H.sleep(1200);
        const afterStop = await page.evaluate(() => {
          const ev = MB.voiceV2.events();
          const idx = ev.findIndex((e) => e.type === "stopped");
          return ev.slice(idx + 1).filter((e) => e.type === "local_tts").length;
        });
        if (afterStop !== 0) throw new Error(`Local voice resumed emitting local_tts after Stop (${afterStop})`);

        await page.evaluate(() => MB.voiceV2.minimise());
        const before = await page.locator("#messages .bubble.question").count();
        await H.sendViaApi(bot.id, `!tool run_command ${JSON.stringify({ CommandLine: "git push origin r1-local-voice" })}`);
        await page.waitForFunction((n) => document.querySelectorAll("#messages .bubble.question").length > n, before, { timeout: 20000 });
        card = lastCard(page);

        await page.evaluate(() => MB.voiceV2.reopen());
        await page.waitForSelector(".vc.vc-v2", { state: "visible", timeout: 5000 });
        await page.evaluate(() => MB.voiceV2.sendLocalUtterance("yes approve that card", "en-US"));
        await H.waitFor(
          () => page.evaluate(() => MB.voiceV2.events().some((e) => e.type === "approval_blocked")),
          { timeout: 8000, what: "approval_blocked in local voice" },
        );
        if ((await card.locator(".option.picked").count()) !== 0) throw new Error("Local voice verbal approval modified card");
        await H.shot(page, "r1-voice-local-flow");
      } finally {
        await page.evaluate(() => MB.voiceV2?.stop?.()).catch(() => {});
        if (card) await card.locator('.option[data-k="1"]').click().catch(() => {});
        await botSaid(page, "run_command: deny").catch(() => {});
        await H.api("PUT", "/api/voice/v2/settings", { engine: orig }).catch(() => {});
      }
    });
  });

  t("r1-flows", "screen bar buttons never overlap on desktop side-pane, desktop big view, or 390px phone", async ({ newPage }) => {
    const assertScreenBarClean = async (page, label) => {
      const res = await page.evaluate(() => {
        const bar = document.querySelector(".screen-bar");
        if (!bar) return { err: "Missing .screen-bar" };
        const br = bar.getBoundingClientRect();
        const items = [];
        for (const el of bar.querySelectorAll("#screen-who, button")) {
          const cs = getComputedStyle(el);
          if (el.hidden || cs.display === "none" || cs.visibility === "hidden") continue;
          const r = el.getBoundingClientRect();
          if (r.width === 0 || r.height === 0) continue;
          items.push({ id: el.id || el.className, r: { left: r.left, right: r.right, top: r.top, bottom: r.bottom } });
          const lbl = el.querySelector(".sc-lbl");
          if (lbl && getComputedStyle(lbl).display !== "none") {
            const lr = lbl.getBoundingClientRect();
            if (lr.right > r.right + 1 || lr.left < r.left - 1) {
              return { err: `Label inside ${el.id} overflows button bounds (${Math.round(lr.left)}..${Math.round(lr.right)} vs ${Math.round(r.left)}..${Math.round(r.right)})` };
            }
          }
        }
        for (const it of items) {
          if (it.r.left < br.left - 1 || it.r.right > br.right + 1 || it.r.top < br.top - 1 || it.r.bottom > br.bottom + 1) {
            return { err: `${it.id} clips outside .screen-bar (${Math.round(it.r.left)}..${Math.round(it.r.right)} vs ${Math.round(br.left)}..${Math.round(br.right)})` };
          }
        }
        for (let i = 0; i < items.length; i++) {
          for (let j = i + 1; j < items.length; j++) {
            const a = items[i].r, b = items[j].r;
            if (a.right > b.left + 1 && b.right > a.left + 1 && a.bottom > b.top + 1 && b.bottom > a.top + 1) {
              return { err: `${items[i].id} overlaps ${items[j].id}` };
            }
          }
        }
        return { ok: true, count: items.length };
      });
      if (!res.ok) throw new Error(`${label}: ${res.err}`);
    };

    await withR1Bot(async (bot) => {
      const setupScreenRoutes = async (page) => {
        let taken = false;
        let orient = "landscape";
        const inputs = [];
        await page.route(`**/api/bots/${bot.id}/screen**`, async (route) => {
          const req = route.request();
          if (req.url().includes("/screen/input") && req.method() === "POST") {
            inputs.push(req.postDataJSON() || {});
            return route.fulfill({ json: { ok: true } });
          }
          if (req.url().includes("/screen/orientation") && req.method() === "POST") {
            const body = req.postDataJSON() || {};
            if (body.orientation === "portrait" || body.orientation === "landscape") orient = body.orientation;
            return route.fulfill({ json: { url: "about:blank", control: taken, orientation: orient, size: orient === "portrait" ? "720x1280" : "1280x800" } });
          }
          const u = new URL(req.url());
          const qOrient = u.searchParams.get("orientation");
          if (u.searchParams.get("reorient") === "1" && (qOrient === "portrait" || qOrient === "landscape")) orient = qOrient;
          return route.fulfill({ json: { url: "about:blank", control: taken, orientation: orient, size: orient === "portrait" ? "720x1280" : "1280x800" } });
        });
        await page.route(`**/api/bots/${bot.id}/control`, async (route) => {
          const body = route.request().postDataJSON() || {};
          taken = !!body.take;
          return route.fulfill({ json: { ...bot, control: taken } });
        });
        return { inputs };
      };

      const p1 = await newPage("desktop");
      await setupScreenRoutes(p1);
      await H.openApp(p1);
      await H.openChat(p1, bot.name);
      await p1.locator("#screen-btn").click();
      await p1.locator("#screen:not([hidden])").waitFor({ state: "visible", timeout: 8000 });
      await assertScreenBarClean(p1, "desktop side-pane (watching)");

      await p1.locator("#screen-take").click();
      await p1.locator("#screen-kbd-btn:not([hidden])").waitFor({ state: "visible", timeout: 5000 });
      await assertScreenBarClean(p1, "desktop side-pane (in control)");
      await H.shot(p1, "r1-screen-desktop-side");

      await p1.locator("#screen-size").click();
      await p1.locator(".app.screen-big").waitFor({ state: "visible", timeout: 5000 });
      await assertScreenBarClean(p1, "desktop big view (landscape)");
      await p1.locator("#screen-orient").click();
      await p1.locator("#screen.portrait").waitFor({ state: "visible", timeout: 5000 });
      await assertScreenBarClean(p1, "desktop big view (portrait)");
      await H.shot(p1, "r1-screen-desktop-big");

      const p2 = await newPage("phone");
      const phoneScr = await setupScreenRoutes(p2);
      await H.openApp(p2);
      await H.openChat(p2, bot.name);
      await p2.locator("#screen-btn").click();
      await p2.locator("#screen:not([hidden])").waitFor({ state: "visible", timeout: 8000 });
      await p2.locator("#screen.portrait").waitFor({ state: "visible", timeout: 5000 });
      const sizeHiddenOnPhone = await p2.locator("#screen-size").evaluate((el) => getComputedStyle(el).display === "none");
      if (!sizeHiddenOnPhone) throw new Error("Phone #screen-size must stay hidden");
      await p2.locator("#screen-take").click();
      await p2.locator("#screen-kbd-btn:not([hidden])").waitFor({ state: "visible", timeout: 5000 });
      const kbdHiddenInit = await p2.locator("#screen-kbd").evaluate((el) => el.hidden);
      if (!kbdHiddenInit) throw new Error("Phone #screen-kbd should stay hidden until Keyboard button is tapped");
      await assertScreenBarClean(p2, "phone 390px (in control)");
      await p2.locator("#screen-kbd-btn").click();
      await p2.locator("#screen-kbd:not([hidden])").waitFor({ state: "visible", timeout: 3000 });
      await p2.locator("#screen-kbd-in").fill("hello world");
      await p2.locator("#screen-kbd-send").click();
      await H.waitFor(() => phoneScr.inputs.some((x) => x.text === "hello world"), { timeout: 3000, what: "screen keyboard send text" });
      await H.shot(p2, "r1-screen-phone");
      await p2.locator("#screen-kbd-btn").click();
      await p2.locator("#screen-kbd[hidden]").waitFor({ state: "attached", timeout: 3000 });
      await p2.locator("#screen-close").click();
      await p2.locator("#screen[hidden]").waitFor({ state: "attached", timeout: 3000 });
    });
  });
};
