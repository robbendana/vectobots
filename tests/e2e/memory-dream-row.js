// The "Overnight thinking (all Bots)" row at the top of Memory: first, open, honest cost words, and off until the owner turns it on.
module.exports = (t, H) => {
  for (const size of ["phone", "laptop"]) {
    t("memory-dream-row", `${size}: the overnight thinking row is first and open, shows the cost line, and fits at every text size`, { slow: true }, async (ctx) => {
      const d = (await H.api("GET", "/api/dream")).body;
      if (d.on) throw new Error("dreaming must stay off");
      for (const ts of ["mockup", "large", "larger"]) {
        const page = await ctx.newPage(size);
        await page.context().addInitScript((v) => { try { localStorage.setItem("mb-text-size", v); localStorage.setItem("mb-motion", "calm"); } catch {} }, ts);
        await H.openApp(page, "view=memory");
        const row = page.locator("details[data-dream-row]");
        await row.waitFor({ state: "visible", timeout: 15000 });
        const r = await page.evaluate(() => {
          const el = document.querySelector("details[data-dream-row]");
          const card = document.querySelector(".mem-card");
          const de = document.documentElement;
          const btns = [...el.querySelectorAll(".mem-tail-acts .mb-btn")].map((b) => b.getBoundingClientRect().height);
          return {
            open: el.open, title: el.querySelector("summary").childNodes[0].textContent.trim(), cost: el.querySelector(".s-cost")?.textContent || "",
            body: el.textContent, above: !card || el.getBoundingClientRect().top < card.getBoundingClientRect().top,
            toggle: el.querySelector('[data-dream="toggle"]')?.textContent.trim(),
            overflowX: de.scrollWidth > de.clientWidth + 1, runsOff: [...el.querySelectorAll("*")].filter((e) => e.getBoundingClientRect().right > innerWidth + 0.5).length, minBtn: Math.min(...btns),
          };
        });
        if (!r.open) throw new Error(`${size}/${ts}: the row should be open`);
        if (r.title !== "Overnight thinking (all Bots)") throw new Error(`${size}/${ts}: wrong title "${r.title}"`);
        if (!r.above) throw new Error(`${size}/${ts}: the row is not at the top of Memory`);
        if (!/^Up to \$\d+\.\d\d a night$/.test(r.cost)) throw new Error(`${size}/${ts}: cost line missing or changed: "${r.cost}"`);
        if (!r.body.includes("Learn more")) throw new Error(`${size}/${ts}: the Learn more link is missing`);
        if (!/One limit of \$\d+\.\d\d a day for all runs\./.test(r.body) || /never spends more than/.test(r.body)) throw new Error(`${size}/${ts}: wrong cost words`);
        if (r.toggle !== "Turn on") throw new Error(`${size}/${ts}: the switch must start off, it says "${r.toggle}"`);
        if (r.overflowX || r.runsOff) throw new Error(`${size}/${ts}: the row runs off the screen (${JSON.stringify({ x: r.overflowX, n: r.runsOff })})`);
        if (r.minBtn < 40) throw new Error(`${size}/${ts}: a button is too small (${r.minBtn}px)`);
        await H.shot(page, `memory-dream-row-${ts}`);
        await page.close();
      }
      if ((await H.api("GET", "/api/dream")).body.on) throw new Error("opening Memory turned dreaming on");
    });
  }
};
