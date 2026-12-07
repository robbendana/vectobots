// P5: a Settings row that costs money or uses the plan says so on one short second line (class s-cost).
// Only costs the code or the spec already states: "Free", "Uses your AI plan", "Paid per use with your key", "A Pro feature", "Up to $0.25 a night".
// Phone and laptop, at all three text sizes: the line is whole (not cut, not sideways) and sits in the row's words column.
const TEXTS = ["mockup", "large", "larger"];

module.exports = (t, H) => {
  const setText = (page, v) => page.evaluate((x) => MB.setTextSize(x), v);
  const costs = (page) => page.evaluate(() => [...document.querySelectorAll("#view .s-cost")].map((e) => {
    const r = e.getBoundingClientRect(), row = e.closest(".mb-row, summary, .d-card") || e.parentElement, t = row.querySelector(".s-t, .d-title")?.firstChild?.textContent.trim() || row.textContent.trim().slice(0, 20);
    const prev = e.previousElementSibling, p = prev && prev.getBoundingClientRect();
    return { row: t, text: e.textContent.trim(), left: Math.round(r.left), right: Math.round(r.right), w: innerWidth, cut: e.scrollWidth > e.clientWidth + 1 || e.scrollHeight > e.clientHeight + 2, size: parseFloat(getComputedStyle(e).fontSize), second: parseFloat(getComputedStyle(document.documentElement).fontSize) * 0.8125, under: !p || r.top >= p.top };
  }));

  for (const size of ["phone", "laptop"]) {
    t("settings-cost", `rows say what they cost, whole at three text sizes (${size})`, async ({ newPage }) => {
      const page = await newPage(size);
      await H.openApp(page);
      const seen = {};
      for (const text of TEXTS) {
        await setText(page, text);
        for (const tab of ["notifications", "computer", "ai-bots"]) {
          await page.evaluate((x) => MB.openSettings(x), tab);
          await H.sleep(900);
          for (const c of await costs(page)) {
            seen[`${tab}:${c.row}`] = c.text;
            if (c.cut) throw new Error(`[${size}/${text}] the cost line of "${c.row}" is cut: "${c.text}"`);
            if (c.left < 0 || c.right > c.w) throw new Error(`[${size}/${text}] the cost line of "${c.row}" leaves the screen`);
            if (!c.under) throw new Error(`[${size}/${text}] the cost line of "${c.row}" is not under its words`);
            if (Math.abs(c.size - c.second) > 0.6) throw new Error(`[${size}/${text}] the cost line of "${c.row}" is ${c.size}px, the second-line size is ${c.second}px`);
          }
          const wide = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1);
          if (wide) throw new Error(`[${size}/${text}] ${tab} scrolls sideways`);
        }
        await H.shot(page, `settings-cost-${size}-${text}`);
      }
      const want = { "notifications:Show notifications": "Free", "notifications:Play a sound when a Bot needs you": "Free", "computer:Temp files": "Free" };
      for (const [k, v] of Object.entries(want)) if (seen[k] !== v) throw new Error(`"${k}" should say "${v}", it says "${seen[k]}"`);
      const ai = Object.entries(seen).filter(([k]) => k.startsWith("ai-bots:"));
      const hasProviders = await page.evaluate(() => MB.bots().some((b) => MB.aiCost(b.id)));
      if (hasProviders && !ai.length) throw new Error("The AI accounts rows do not say whether a Bot uses your plan or pays per use");
      for (const [k, v] of ai) if (!/^(Uses your AI plan|Paid per use with your key|Uses its own settings)$/.test(v)) throw new Error(`${k} says "${v}"`);
    });
  }

  // The nightly thinking line comes from the server's own cap.
  t("settings-cost", "overnight thinking states its nightly cap from the server", async ({ newPage }) => {
    const page = await newPage("laptop");
    await H.openApp(page, "view=memory");
    await page.locator(".mem-tail summary:has(.s-cost)").waitFor({ state: "visible", timeout: 15000 });
    const d = (await H.api("GET", "/api/dream")).body;
    const line = (await page.locator(".mem-tail summary .s-cost").innerText()).trim();
    const want = `Up to $${Number(d.cap).toFixed(2)} a night`;
    if (line !== want) throw new Error(`The line says "${line}", the server cap says "${want}"`);
  });
};
