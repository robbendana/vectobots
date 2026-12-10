// Journey fixes found by driving the app behind an HTTPS front (the way a Tailscale or Caddy front serves it):
// - a write that a browser marks same-origin is accepted although the front rewrote Host; a cross-site one is still refused;
// - "Add another app" is a stacked form (it once shared a class with Connect a provider, whose side-by-side layout broke it);
// - Boards' four filters fit a phone in Spanish; the AI key names and a main Bot's line are Spanish.
const http = require("http");

module.exports = (t, H) => {
  const rawPost = (path, headers, body) => new Promise((resolve, reject) => {
    const req = http.request({ host: "127.0.0.1", port: Number(H.PORT), path, method: "POST", headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "Content-Type": "application/json", ...headers } }, (res) => {
      let s = ""; res.on("data", (c) => (s += c)); res.on("end", () => resolve({ status: res.statusCode, body: s }));
    });
    req.on("error", reject); req.end(JSON.stringify(body));
  });

  t("journeys", "behind an HTTPS front that rewrites Host: a same-origin write works, a cross-site one is refused", async () => {
    const front = { Host: "100.64.0.5:8080", Origin: "https://app.front.example", "X-Forwarded-Host": "app.front.example", "X-Forwarded-Proto": "https" };
    const title = `Front ${Date.now() % 100000}`;
    const ok = await rawPost("/api/living-memory", { ...front, "Sec-Fetch-Site": "same-origin" }, { kind: "decision", title, summary: "front origin check" });
    if (ok.status !== 201 && ok.status !== 200) throw new Error(`a same-origin write behind the front should work, got ${ok.status} ${ok.body}`);
    const bad = await rawPost("/api/living-memory", { ...front, "Sec-Fetch-Site": "cross-site" }, { kind: "decision", title: `${title} x`, summary: "blocked" });
    if (bad.status !== 403) throw new Error(`a cross-site write must be refused, got ${bad.status}`);
  });

  t("journeys", "Add another app: the fields stack, one per row, and the button has its own row (phone and laptop)", async ({ newPage }) => {
    for (const size of ["laptop", "phone"]) {
      const page = await newPage(size);
      await H.openApp(page);
      await page.evaluate(() => MB.openApps());
      await page.locator("#apps:not([hidden])").waitFor({ timeout: 10000 });
      await page.locator("#apps button", { hasText: /Add another app/ }).first().click();
      const f = page.locator("form[data-address]");
      await f.waitFor({ state: "visible", timeout: 8000 });
      const rows = await f.evaluate((el) => {
        const boxes = [...el.querySelectorAll(":scope > .mb-field:not([hidden]), :scope > .ap-adv, :scope > .ap-acts")].map((e) => e.getBoundingClientRect());
        let overlap = 0;
        for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) if (boxes[i].left < boxes[j].right - 1 && boxes[j].left < boxes[i].right - 1 && boxes[i].top < boxes[j].bottom - 1 && boxes[j].top < boxes[i].bottom - 1) overlap++;
        return { sameRow: boxes.some((b, i) => boxes.some((c, j) => j > i && Math.abs(b.top - c.top) < 6 && b.left !== c.left)), overlap, display: getComputedStyle(el).display };
      });
      if (rows.display === "flex") throw new Error(`${size}: the Add another app form is laid out as a row of boxes (${JSON.stringify(rows)})`);
      if (rows.sameRow || rows.overlap) throw new Error(`${size}: the fields share a row or overlap (${JSON.stringify(rows)})`);
      await page.close();
    }
  });

  t("journeys", "Spanish: Boards' four filters fit a phone, the AI key names and the main Bot's line are Spanish", async ({ newPage }) => {
    const page = await newPage("phone");
    await page.addInitScript(() => { try { localStorage.setItem("mb-lang", "es"); } catch {} });
    await H.openApp(page);
    await page.evaluate(() => MB.openView("review"));
    await page.locator(".rv-tabs").waitFor({ timeout: 10000 });
    const w = await page.evaluate(() => { const e = document.querySelector(".rv-tabs"); return { sw: e.scrollWidth, cw: e.clientWidth }; });
    if (w.sw > w.cw + 1) throw new Error(`Boards' filters are wider than the phone (${w.sw} > ${w.cw}), the last one is cut off`);
    await page.evaluate(() => MB.openBot(MB.bots().find((b) => b.primary).id));
    await page.evaluate(() => document.getElementById("details-btn").click());
    await page.locator("#details .d-role").waitFor({ timeout: 8000 });
    if (!/Tu Bot principal/.test(await page.locator("#details .d-role").innerText())) throw new Error("the main Bot's line should say Tu Bot principal");
    await page.locator("#details .d-frow", { hasText: /Se ejecuta en/ }).first().click();
    await page.locator("#details .aic").first().waitFor({ timeout: 8000 });
    const cards = await page.locator("#details .aic .aic-name").allInnerTexts();
    if (cards.some((x) => /\bkey\b/.test(x))) throw new Error(`an AI card still says key in English: ${cards.join(", ")}`);
    await page.close();
  });
};
