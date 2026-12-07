// Profile and chat bubbles: your own messages are a blue bubble with your round face; Bot replies keep the grey bubble. Photo and "about me" live on the server.
const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==", "base64");
const put = (body, type = "application/octet-stream") =>
  fetch(H_BASE() + "/api/profile/photo", { method: "PUT", body, headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "Content-Type": type } });
let H_BASE = () => "";

module.exports = (t, H) => {
  // The opening sequence (menu rows, Bot cells) runs about 800 ms; a picture taken inside it shows greyed rows. Wait it out.
  const shotSettled = async (page, name) => { await H.sleep(1600); return H.shot(page, name); };
  H_BASE = () => H.BASE;
  t("profile", "photo and about me are stored on the server", async () => {
    const bad = await put(Buffer.from("not a picture"));
    if (bad.status !== 400) throw new Error(`A non-picture should be refused (400), got ${bad.status}`);
    const ok = await put(PNG);
    if (!ok.ok) throw new Error(`Photo upload failed: ${ok.status}`);
    const st = (await H.api("GET", "/api/state")).body;
    if (!st.me.photo) throw new Error("state.me.photo is missing after upload");
    const get = await fetch(H.BASE + "/api/profile/photo", { headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64") } });
    if (get.headers.get("content-type") !== "image/png") throw new Error("Photo served with the wrong type");
    const g = await H.api("PUT", "/api/general", { user_about: "Coach in Mexico City" });
    if (!g.ok) throw new Error(`Saving about me failed: ${g.status}`);
    if ((await H.api("GET", "/api/state")).body.me.about !== "Coach in Mexico City") throw new Error("about me not in state.me");
    const long = await H.api("PUT", "/api/general", { user_about: "x".repeat(501) });
    if (long.status !== 400) throw new Error("A 501 character about me should be refused");
  });

  t("profile", "your messages are blue with your face, Bot replies stay grey", async ({ newPage }) => {
    const sizes = ["mockup", "large", "larger"];
    await put(require("fs").readFileSync(require("path").join(__dirname, "..", "fixtures", "sample-profile.jpg")));
    for (const device of ["desktop", "phone"]) {
      for (const size of sizes) {
        const page = await newPage(device);
        await page.addInitScript((s) => { try { localStorage.setItem("mb-text-size", s); } catch {} }, size);
        await H.openApp(page);
        await H.openChat(page, "Do-it-all");
        const word = `bubble-${device}-${size}`;
        await page.fill("#input", word);
        await page.click("#send");
        await page.waitForFunction((w) => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((b) => b.textContent.includes("Echo: " + w)), word, { timeout: 20000 });
        const info = await page.evaluate((w) => {
          const u = [...document.querySelectorAll("#messages .msg-row.user")].find((r) => r.textContent.includes(w));
          const b = [...document.querySelectorAll("#messages .msg-row.bot > .bubble")].find((x) => x.textContent.includes("Echo: " + w));
          return { face: !!u.querySelector(".you-face img"), ub: getComputedStyle(u.querySelector(".bubble")).backgroundColor, bb: getComputedStyle(b).backgroundColor, w: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth };
        }, word);
        if (!info.face) throw new Error(`[${device}/${size}] your photo is not beside your message`);
        if (info.ub === info.bb) throw new Error(`[${device}/${size}] your bubble and the Bot's look the same`);
        if (info.w > info.cw) throw new Error(`[${device}/${size}] the page scrolls sideways`);
        await shotSettled(page, `chat-bubbles-${size}`);
      }
    }
    await H.api("DELETE", "/api/profile/photo");
  });

  t("profile", "no photo: your letter shows; plain replies have no Done card; the header status is one line with no 3-decimal money", async ({ newPage }) => {
    await H.api("DELETE", "/api/profile/photo");
    for (const device of ["desktop", "phone"]) {
      const page = await newPage(device);
      await page.addInitScript(() => { try { localStorage.setItem("mb-text-size", "larger"); } catch {} });
      await H.openApp(page);
      await H.openChat(page, "Do-it-all");
      await page.fill("#input", `plain-${device}`);
      await page.click("#send");
      await page.waitForFunction((w) => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((b) => b.textContent.includes("Echo: " + w)), `plain-${device}`, { timeout: 20000 });
      await H.sleep(1800);
      const r = await page.evaluate((w) => {
        const f = [...document.querySelectorAll("#messages .msg-row.user .you-face")].pop();
        const s = document.querySelector(".chat-header .who-btn .s");
        const lh = parseFloat(getComputedStyle(s).lineHeight) || 20;
        return { initial: f && f.classList.contains("init") && f.textContent.trim(), // Only cards after THIS message: the finish test earlier in a full run leaves its real, legitimate Done cards higher up in the same Bot's chat.
        cards: (() => { const mine = [...document.querySelectorAll("#messages .msg-row.user")].find((r) => r.textContent.includes(w)); return [...document.querySelectorAll("#messages .finish-card:not(.sprint)")].filter((c) => mine && (mine.compareDocumentPosition(c) & Node.DOCUMENT_POSITION_FOLLOWING)).length; })(), text: s.textContent, tall: s.getBoundingClientRect().height / lh };
      }, `plain-${device}`);
      if (!r.initial) throw new Error(`[${device}] no initial letter in your face circle`);
      if (r.cards) throw new Error(`[${device}] a plain reply got a Done card`);
      if (/\$\d*\.\d{3}/.test(r.text)) throw new Error(`[${device}] three-decimal money in the header: ${r.text}`);
      if (r.tall > 1.6) throw new Error(`[${device}] the header status wraps (${r.tall} lines): ${r.text}`);
      await shotSettled(page, "chat-no-photo-larger");
    }
  });

  t("profile", "upload a real photo in Settings: round preview, then it shows on your messages", async ({ newPage }) => {
    const file = require("path").join(__dirname, "..", "fixtures", "sample-profile.jpg");
    await H.api("DELETE", "/api/profile/photo");
    for (const [device, size] of [["phone", "larger"], ["desktop", "large"]]) {
      await H.api("DELETE", "/api/profile/photo");
      await H.api("PUT", "/api/general", { user_about: "Coach and psychologist in Mexico City." });
      const page = await newPage(device);
      await page.addInitScript((s) => { try { localStorage.setItem("mb-text-size", s); } catch {} }, size);
      await H.openApp(page, "view=settings");
      await page.waitForFunction(() => MB.state.view === "settings", null, { timeout: 10000 });
      await page.getByText("General", { exact: true }).first().click();
      await page.waitForSelector("#pf-face .you-face.init", { timeout: 8000 });
      await page.setInputFiles("#st-photo", file);
      await page.waitForSelector("#pf-face .you-face img", { timeout: 8000 });
      await H.waitFor(async () => !!(await H.api("GET", "/api/state")).body.me.photo, { what: "the photo saved" });
      await H.sleep(3500); // the toast and the page settle
      await page.locator("#pf-face").scrollIntoViewIfNeeded();
      await shotSettled(page, `settings-photo-${size}`);
      await H.openApp(page);
      await H.openChat(page, "Do-it-all");
      const word = `photo-${device}`;
      await page.fill("#input", word);
      await page.click("#send");
      await page.waitForFunction((w) => [...document.querySelectorAll("#messages .msg-row.bot .bubble")].some((b) => b.textContent.includes("Echo: " + w)), word, { timeout: 20000 });
      const ok = await page.evaluate(() => { const i = [...document.querySelectorAll("#messages .msg-row.user .you-face img")].pop(); return !!i && i.complete && i.naturalWidth > 100; });
      if (!ok) throw new Error(`[${device}] your photo did not load beside your message`);
      await shotSettled(page, `chat-photo-${size}`);
    }
    await H.api("DELETE", "/api/profile/photo");
  });
};
