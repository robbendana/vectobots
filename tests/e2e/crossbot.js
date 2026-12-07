// Cross-Bot lines ("Anchor asked Scout") and one-line tool use ("Looked at 3 files", folded behind "Show details").
module.exports = (t, H) => {
  // Two Bots, a chat for Anchor with one question that Anchor sent to Scout, and five tool lines of one run.
  async function setup(page) {
    await H.openApp(page);
    for (const n of ["Anchor", "Scout"]) if (!(await H.botByName(n))) await H.api("POST", "/api/bots", { name: n });
    const [a, s] = await Promise.all([H.botByName("Anchor"), H.botByName("Scout")]);
    await H.openChat(page, "Anchor");
    await page.evaluate(([aid, sid]) => {
      const n = Date.now();
      messages[aid] = [{ id: 9101, botId: aid, role: "user", text: "Find the deadline", at: n - 90000 }, { id: 9102, botId: aid, role: "bot", text: "Done. The deadline is Friday.", at: n - 30000 }];
      messages[sid] = [{ id: 9103, botId: sid, role: "peer", fromBot: aid, text: "When is the deadline?", at: n - 80000 }];
      toolSteps[aid] = [
        { ref: "9101", label: "Reading: notes/plan.md", at: n - 85000 }, { ref: "9101", label: "Reading: notes/dates.md", at: n - 84000 },
        { ref: "9101", label: "Reading: notes/team.md", at: n - 83000 }, { ref: "9101", label: "Searching: deadline", at: n - 82000 },
        { ref: "9101", label: "Running: ls -la /home/secret", at: n - 81000 },
      ];
      render(true);
    }, [a.id, s.id]);
    await H.sleep(300);
    return { a, s };
  }
  const textOf = (page, sel) => page.evaluate((s) => [...document.querySelectorAll(s)].map((e) => e.innerText.replace(/\s+/g, " ").trim()), sel);

  t("cross-bot", "one quiet line says who asked whom, with the other Bot's face, and tapping opens that Bot", async ({ newPage }) => {
    const page = await newPage("desktop");
    const { a, s } = await setup(page);
    const lines = await textOf(page, "#messages .xbot-line");
    if (lines.length !== 1 || lines[0] !== "Anchor asked Scout") throw new Error("expected one line 'Anchor asked Scout', got " + JSON.stringify(lines));
    if (!(await page.locator("#messages .xbot-line .xb-face .fw").count())) throw new Error("the line has no face of the other Bot");
    await page.locator("#messages .xbot-line .xb-link").click();
    await H.sleep(500);
    if ((await page.evaluate(() => activeId)) !== s.id) throw new Error("tapping the line did not open Scout's chat");
    await page.evaluate(([aid, sid]) => { messages[sid] = [{ id: 9103, botId: sid, role: "peer", fromBot: aid, text: "When is the deadline?", at: Date.now() - 80000 }]; render(true); }, [a.id, s.id]);
    await H.sleep(300);
    const from = await textOf(page, "#messages .peer .from");
    if (!from.length || from[0] !== "From Anchor") throw new Error("the received question does not say 'From Anchor': " + JSON.stringify(from));
    await page.locator("#messages .peer .from .xb-link").click();
    await H.sleep(500);
    if ((await page.evaluate(() => activeId)) !== a.id) throw new Error("tapping 'From Anchor' did not open Anchor");
  });

  t("cross-bot", "tool use is one plain line, grouped, with no path or command in the first layer", async ({ newPage }) => {
    const page = await newPage("desktop");
    await setup(page);
    const say = await textOf(page, "#messages .tool-line .tl-say");
    if (say.length !== 1 || say[0] !== "Looked at 3 files, searched, ran 1 step") throw new Error("the line reads " + JSON.stringify(say));
    const seen = await page.evaluate(() => {
      const l = document.querySelector("#messages .tool-line"), body = l.querySelector(".tl-body");
      return { first: [...l.children].filter((c) => c !== body).map((c) => c.innerText).join(" "), hidden: body.hidden, vis: body.offsetParent !== null };
    });
    if (/notes\/|ls -la|secret|\.md/.test(seen.first)) throw new Error("a path or command shows in the first layer: " + seen.first);
    if (!seen.hidden || seen.vis) throw new Error("the details are not folded");
  });

  t("cross-bot", "the sentence opens the plain list, and shuts again", async ({ newPage }) => {
    const page = await newPage("desktop");
    await setup(page);
    const btn = page.locator("#messages .tool-line .tl-fold");
    if ((await btn.innerText()).trim() !== "Looked at 3 files, searched, ran 1 step") throw new Error("the sentence itself is not the fold line");
    const w = await btn.evaluate((b) => getComputedStyle(b).fontWeight);
    if (w !== "400") throw new Error("the fold line is not weight 400: " + w);
    await btn.click();
    await H.sleep(200);
    const rows = await textOf(page, "#messages .tool-line .tl-body li");
    if (rows.length !== 5 || !rows.includes("Reading: notes/plan.md")) throw new Error("details: " + JSON.stringify(rows));
    if ((await page.locator("#messages .tool-line .tl-fold").getAttribute("aria-expanded")) !== "true") throw new Error("aria-expanded is not true");
    await H.shot(page, "crossbot-open");
    await page.locator("#messages .tool-line .tl-fold").click();
    await H.sleep(200);
    if (await page.locator("#messages .tool-line .tl-body").isVisible()) throw new Error("details did not close");
  });

  t("cross-bot", "while the Bot is still working the group has no fold yet", async ({ newPage }) => {
    const page = await newPage("desktop");
    const { a } = await setup(page);
    await page.evaluate((id) => { bot(id).working = true; render(true); }, a.id);
    await H.sleep(300);
    const r = await page.evaluate(() => ({ live: document.querySelectorAll("#messages .tool-line.live").length, fold: document.querySelectorAll("#messages .tool-line .tl-fold").length }));
    await page.evaluate((id) => { bot(id).working = false; render(true); }, a.id);
    if (r.live !== 1 || r.fold !== 0) throw new Error("live " + r.live + ", folds " + r.fold);
  });

  t("cross-bot", "the tool lines come from the server, kept per Bot", async () => {
    const a = await H.botByName("Anchor");
    if (!a) H.skip("no Anchor");
    const r = await H.api("GET", `/api/tool-steps?bot=${a.id}`);
    if (!r.ok || !Array.isArray(r.body.items)) throw new Error("GET /api/tool-steps gave " + r.status);
  });

  for (const size of ["phone", "laptop"]) {
    for (const ts of ["mockup", "large", "larger"]) {
      t("cross-bot", `nothing is cut or sideways, tap height met: ${size}, text ${ts}`, async ({ newPage }) => {
        const page = await newPage(size);
        await page.addInitScript((v) => { try { localStorage.setItem("mb-text-size", v); } catch {} }, ts);
        await setup(page);
        await H.shot(page, `crossbot-closed-${ts}`);
        await page.locator("#messages .tool-line .tl-fold").click();
        await H.sleep(250);
        const m = await page.evaluate(() => {
          const out = [];
          for (const e of document.querySelectorAll("#messages .xbot-line, #messages .xbot-line *, #messages .tool-line, #messages .tool-line *")) {
            const r = e.getBoundingClientRect();
            if (e.hidden || !r.width) continue;
            if (r.right > innerWidth + 1 || r.left < -1) out.push(e.className || e.tagName);
          }
          const x = document.querySelector("#messages .xb-link").getBoundingClientRect(), f = document.querySelector("#messages .tl-fold").getBoundingClientRect();
          return { out, docX: document.documentElement.scrollWidth > innerWidth, xh: x.height, fh: f.height, phone: innerWidth <= 760 };
        });
        if (m.out.length || m.docX) throw new Error("overflow: " + m.out.join(",") + (m.docX ? " (page scrolls sideways)" : ""));
        const min = m.phone ? 47.5 : 43.5;
        if (m.xh < min || m.fh < min) throw new Error(`tap height ${m.xh.toFixed(1)} / ${m.fh.toFixed(1)}, need ${min}`);
        await H.shot(page, `crossbot-open-${ts}`);
        if (ts === "mockup") { await page.evaluate(() => { document.documentElement.dataset.theme = "dark"; }); await H.sleep(200); await H.shot(page, "crossbot-open-dark"); }
      });
    }
  }
};
