// Package FIXUI: nothing covers a Bot face in the left list.
module.exports = (t, H) => {
  const VIEW = { desktop: { width: 1280, height: 633 }, phone: { width: 412, height: 915 } };
  const open = async (newPage, size, text, thin) => {
    const p = await newPage(size, { viewport: VIEW[size] });
    await p.addInitScript(([x, th]) => { try { localStorage.setItem("mb-text-size", x); if (th) localStorage.setItem("vb-menu", "thin"); } catch {} }, [text || "normal", !!thin]);
    return p;
  };
  const hit = (a, b) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;
  const faceBox = (row) => { const f = row.querySelector("svg.face, .still, .fw"); if (!f) return null; const r = f.getBoundingClientRect(); return { x: r.x, y: r.y, width: r.width, height: r.height }; };

  for (const thin of [true, false]) {
    t("fixui", `the row dots never cover a Bot face: ${thin ? "thin left list shows no dots, the menu stays on right-click" : "wide left list keeps them at the right edge, beside the face"}`, async ({ newPage }) => {
      const p = await open(newPage, "desktop", "normal", thin);
      await H.openApp(p);
      await p.locator(".bot-row.cell").first().waitFor({ state: "visible", timeout: 10000 });
      if ((await p.locator(".app.rail").count()) !== (thin ? 1 : 0)) throw new Error(`the left list is ${thin ? "not thin" : "thin"}`);
      const rows = p.locator(".bot-row.cell:visible");
      const n = Math.min(await rows.count(), 4);
      if (n < 2) throw new Error("fewer than two rows to look at");
      let shown = 0;
      for (let i = 0; i < n; i++) {
        const row = rows.nth(i);
        await row.scrollIntoViewIfNeeded();
        await row.hover();
        await p.waitForTimeout(350);
        const m = await p.evaluate((k) => {
          const row = [...document.querySelectorAll(".bot-row.cell")].filter((e) => e.getClientRects().length)[k];
          const d = document.querySelector("#row-more");
          const f = row.querySelector("svg.face, .still, .fw");
          const fr = f?.getBoundingClientRect();
          const visible = !!d && !d.hidden && getComputedStyle(d).display !== "none";
          const dr = visible ? d.getBoundingClientRect() : null;
          return { visible, dr: dr && { x: dr.x, y: dr.y, width: dr.width, height: dr.height }, fr: fr && { x: fr.x, y: fr.y, width: fr.width, height: fr.height } };
        }, i);
        if (thin && m.visible) throw new Error("the dots are drawn in the thin left list");
        if (m.visible) {
          shown++;
          if (m.fr && hit(m.dr, m.fr)) throw new Error(`the dots overlap the face of row ${i} by ${Math.round(Math.min(m.dr.x + m.dr.width, m.fr.x + m.fr.width) - Math.max(m.dr.x, m.fr.x))} px across`);
        }
      }
      if (!thin && !shown) throw new Error("the wide left list shows no dots on hover");
      if (thin) {
        // The menu is still reachable from the row itself.
        await rows.nth(1).click({ button: "right" });
        await p.locator('.k-pop [data-row="delete"], .k-pop .k-mi').first().waitFor({ state: "visible", timeout: 4000 });
      }
    });
  }
};
