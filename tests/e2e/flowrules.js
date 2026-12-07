// The flow rules (docs/design-strategy.md, "Flow rules"), the ones a machine can check. Permanent: no screen counts as done until these pass.
//   Rule 6: nothing breaks at any text size. Every screen, at the phone and the laptop size, at all three text sizes: nothing overlaps,
//           nothing bleeds out of its box, nothing is cut off, the page never scrolls sideways.
//   Rule 8: one way to each place, and the same places on the phone and the laptop. The phone's bottom bar is Today, Bots, Library, Boards and
//           More; More holds Costs, Apps, Vault and Settings; nothing repeats it and nothing important hides behind the owner's initial.
//   Rule 2: back goes back to where you came from (a page opened from More goes back to More).
// Rules 1, 3, 4, 5 and 7 are about what a screen shows; they are checked by the review loop's pictures (see the QA loop in the hand-off).
const H = require("./helpers");

const TEXT = ["mockup", "large", "larger"];

// Runs inside the page. Returns a list of plain sentences, one per problem. `where` names the screen.
const CHECK = () => {
  const out = [];
  const vw = document.documentElement.clientWidth;
  if (document.documentElement.scrollWidth > vw + 1) out.push(`the page scrolls sideways (${document.documentElement.scrollWidth} px wide in a ${vw} px window)`);
  const shown = (el) => {
    const r = el.getBoundingClientRect(), cs = getComputedStyle(el);
    if (r.width < 2 || r.height < 2 || cs.visibility === "hidden" || cs.display === "none" || +cs.opacity < 0.05) return false;
    for (let p = el; p && p !== document.body; p = p.parentElement) { if (p.hidden || getComputedStyle(p).display === "none") return false; }
    return true;
  };
  const name = (el) => {
    const t = (el.getAttribute("aria-label") || el.textContent || "").replace(/\s+/g, " ").trim().slice(0, 28);
    return `<${el.tagName.toLowerCase()}${el.className && typeof el.className === "string" ? "." + el.className.trim().split(/\s+/)[0] : ""}> "${t}"`;
  };
  const decor = (el) => !!el.closest("[aria-hidden='true'], .poster, .ch-poster, .face, .fw, svg, .mo-loop, .quilt, #nb-frame, iframe, canvas");
  // Anything inside a box that scrolls on purpose is allowed to run past its edge.
  const scrolls = (el) => { for (let p = el.parentElement; p; p = p.parentElement) { const o = getComputedStyle(p).overflowX; if (o === "auto" || o === "scroll") return true; } return false; };

  // 1. Text cut off or bleeding out of its own box.
  for (const el of document.querySelectorAll("button, a, label, h1, h2, h3, b, small, span, p, div")) {
    if (!shown(el) || decor(el)) continue;
    const cs = getComputedStyle(el);
    const clipsX = ["hidden", "clip"].includes(cs.overflowX), clipsY = ["hidden", "clip"].includes(cs.overflowY);
    if (!clipsX && !clipsY) continue;
    if (cs.webkitLineClamp && cs.webkitLineClamp !== "none") continue; // a deliberate "...": names and previews
    if (!el.textContent.trim()) continue;
    const ellipsis = cs.textOverflow === "ellipsis";
    // Words the app itself wrote (menu names, buttons, tabs) are never allowed a "..."; a name or a line a person or a Bot wrote may end in one.
    const isLabel = el.matches(".mb-nav-title, .pt-lab, .ft-lab, .mb-btn, .mb-seg *, .mb-tabs *, [role=tab], [role=radio], .more-row *") || !!el.closest(".mb-btn, .mb-seg, .mb-tabs, [role=tab], .tabbar, .more-row, .nav-group, .foot-places");
    if (clipsX && el.scrollWidth > el.clientWidth + 1 && (!ellipsis || isLabel)) out.push(`text is cut off sideways in ${name(el)} (${el.scrollWidth} px of text in ${el.clientWidth} px)`);
    if (clipsY && el.scrollHeight > el.clientHeight + 2 && isLabel) out.push(`text is cut off at the bottom in ${name(el)} (${el.scrollHeight} px of text in ${el.clientHeight} px)`);
  }
  // 2. Neighbours that overlap: buttons, tiles, cards and chips next to each other must not sit on top of one another.
  const sel = "button, .mb-btn, [role=tab], [role=radio], .d-card, .mb-card, .wt-card, .more-row, .mb-chip, .cell, .mb-seg > *, .mb-tabs > *, .tile, [class*=tile]";
  const seen = new Set();
  for (const el of document.querySelectorAll(sel)) {
    if (seen.has(el) || !shown(el) || decor(el)) continue;
    const par = el.parentElement;
    if (!par || seen.has(par)) continue;
    seen.add(par);
    const kids = [...par.children].filter((k) => k.matches(sel) && shown(k) && !decor(k) && !["absolute", "fixed", "sticky"].includes(getComputedStyle(k).position) && !scrolls(k));
    for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) {
      const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect();
      const w = Math.min(a.right, b.right) - Math.max(a.left, b.left), h = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
      if (w > 3 && h > 3) out.push(`${name(kids[i])} and ${name(kids[j])} overlap by ${Math.round(w)} x ${Math.round(h)} px`);
    }
  }
  // 3. A button or tile must not run off the screen's edge.
  for (const el of document.querySelectorAll("button, .mb-btn, [role=tab], .more-row")) {
    if (!shown(el) || decor(el) || scrolls(el)) continue;
    const r = el.getBoundingClientRect();
    if (r.right > vw + 1 || r.left < -1) out.push(`${name(el)} runs off the edge of the screen (${Math.round(r.left)} to ${Math.round(r.right)} px in a ${vw} px window)`);
  }
  return [...new Set(out)];
};

module.exports = (t) => {
  // Rule 8 and rule 2, on the phone.
  t("flow rules", "phone: five places on the bar, More holds four, nothing repeats them, back goes back to More", async (ctx) => {
    const page = await ctx.newPage("phone");
    await H.openApp(page, "view=waiting");
    await page.waitForSelector("#tabbar [data-tab]", { state: "visible", timeout: 10000 });
    const tabs = await page.$$eval("#tabbar [data-tab]", (bs) => bs.map((b) => b.dataset.tab));
    if (tabs.join(",") !== "waiting,bots,library,make,more") throw new Error(`the phone's bar is ${tabs.join(", ")}, not Today, Bots, Library, Boards, More`);
    for (const sel of ["[data-phone-apps]", "[data-phone-menu]", "[data-owner-menu]", "#phone-menu"]) {
      if (await page.locator(sel).count()) throw new Error(`${sel} is still on the phone: the places are only on the bar and on More`);
    }
    await page.locator('#tabbar [data-tab="more"]').click();
    await page.waitForSelector(".more-row", { state: "visible", timeout: 10000 });
    const tiles = await page.$$eval(".more-row", (bs) => bs.map((b) => b.dataset.more));
    if (tiles.join(",") !== "activity,apps,memory,vault,settings") throw new Error(`More holds ${tiles.join(", ")}, not Costs, Apps, Memory, Vault, Settings`);
    // Each tile is at least 48 px tall and wide (a thumb), and the bar's tabs are too.
    const small = await page.$$eval(".more-row, #tabbar [data-tab]", (bs) => bs.filter((b) => { const r = b.getBoundingClientRect(); return r.height < 48 || r.width < 48; }).map((b) => b.className || b.dataset.tab));
    if (small.length) throw new Error(`too small to tap: ${small.join(", ")}`);
    // Costs: back to More.
    await page.locator('.more-row[data-more="activity"]').click();
    await H.waitFor(() => page.evaluate(() => MB.state.view === "activity"), { what: "Costs to open" });
    await page.locator("#view .mobile-back").first().click();
    await H.waitFor(() => page.evaluate(() => MB.state.view === "more"), { what: "back to return to More" });
    // Settings: the overview first, then More.
    await page.locator('.more-row[data-more="settings"]').click();
    await H.waitFor(() => page.evaluate(() => MB.state.view === "settings"), { what: "Settings to open" });
    await page.locator("#view .mobile-back").first().click();
    await H.waitFor(() => page.evaluate(() => MB.state.view === "more"), { what: "back from Settings to return to More" });
    // Apps and Vault open the window; closing it leaves More underneath.
    await page.locator('.more-row[data-more="apps"]').click();
    await page.waitForSelector("#apps:not([hidden])", { timeout: 8000 });
    await page.keyboard.press("Escape");
    await page.waitForSelector("#apps", { state: "hidden", timeout: 8000 });
    await page.locator('.more-row[data-more="vault"]').click();
    await page.waitForSelector("#vault:not([hidden]) .vt, #vault:not([hidden]) .vt-empty, #vault:not([hidden]) .mb-empty", { state: "attached", timeout: 8000 });
    await page.keyboard.press("Escape");
    if (await page.evaluate(() => MB.state.view) !== "more") throw new Error("closing Apps did not leave the More page showing");
  });

  // Rule 8, on the laptop: the same places in the side menu, none of them twice.
  t("flow rules", "laptop: the same places in the side menu, once each", async (ctx) => {
    const page = await ctx.newPage("laptop");
    await H.openApp(page, "view=waiting");
    await page.waitForSelector("#nav-main .mb-nav-item", { state: "visible", timeout: 10000 });
    const places = await page.$$eval("#nav-main .mb-nav-item:not([hidden]) .mb-nav-title", (bs) => bs.filter((b) => b.offsetParent).map((b) => b.textContent.trim()));
    if (places.join(",") !== "Today,Library,Boards,More") throw new Error(`the side menu rows are ${places.join(", ")}, not Today, Library, Boards, More`);
    // Costs and Memory sit behind the three-dot More row (so the Bots below get the room).
    await page.locator("#nav-more").click();
    const tucked = await page.$$eval('.k-menu [role="menuitem"] .k-ml, [role="menu"] [role="menuitem"] .k-ml', (bs) => bs.map((b) => b.textContent.trim()));
    if (tucked.join(",") !== "Costs,Memory") throw new Error(`the More row holds ${tucked.join(", ")}, not Costs, Memory`);
    await page.keyboard.press("Escape");
    // The spend line left this column on Nov 21 2026: it shows only from 80% of the monthly limit, and the seeded spend is far under that.
    if (await page.locator("#sb-spend .sb-spend").isVisible()) throw new Error("the spend line shows in the left column although spending is far under the limit");
    const foot = await page.$$eval("#foot-places .foot-tile:not([hidden]) .ft-lab", (bs) => bs.map((b) => b.textContent.trim()));
    if (foot.join(",") !== "Apps,Vault,Settings") throw new Error(`the strip by the owner's name holds ${foot.join(", ")}, not Apps, Vault, Settings`);
    await page.locator("#vault-btn").click();
    await page.waitForSelector("#vault:not([hidden]) .vt, #vault:not([hidden]) .vt-empty, #vault:not([hidden]) .mb-empty", { state: "attached", timeout: 8000 });
    await page.keyboard.press("Escape");
    // There is no Bots row across the top any more: the Chats list in the left panel is the one place the Bots live, even at the largest text.
    await page.evaluate(() => MB.setTextSize("larger"));
    await page.waitForTimeout(500);
    if (await page.locator("#bots-row").isVisible()) throw new Error("the Bots row should be gone from the top of the page");
    const seen = await page.locator("#primary-bot:not([data-fold]), #bot-list .cell:not([data-fold])").count();
    const total = (await H.api("GET", "/api/bots")).body.length;
    if (seen < Math.min(3, total)) throw new Error(`only ${seen} of ${total} Bots are in the Chats list at the largest text`);
    if (!(await page.locator("#new-btn").isVisible())) throw new Error("the Chats title should carry a + for a new Bot");
    await page.evaluate(() => MB.setTextSize("mockup"));
    if (await page.locator("#tabbar").isVisible()) throw new Error("the phone's bottom bar shows on a laptop");
    for (const [sel, view] of [["more:Costs", "activity"], ["#settings-btn", "settings"]]) {
      if (sel.startsWith("more:")) { await page.locator("#nav-more").click(); await page.locator('[role="menuitem"]', { hasText: sel.slice(5) }).click(); } else await page.locator(sel).click();
      await H.waitFor(() => page.evaluate((v) => MB.state.view === v, view), { what: `${view} to open` });
    }
    await page.locator("#apps-btn").click();
    await page.waitForSelector("#apps:not([hidden])", { timeout: 8000 });
  });

  // The Library draws once when it opens (no flicker).
  t("flow rules", "the Library draws at most twice when it opens (loading, then the files), never three times", async (ctx) => {
    const page = await ctx.newPage("phone");
    await H.openApp(page, "view=waiting");
    await page.evaluate(() => {
      window.__draws = 0;
      new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.nodeType === 1 && (n.classList?.contains("mbf-lib") || n.querySelector?.(".mbf-lib"))) window.__draws++; }).observe(document.getElementById("view-body"), { childList: true, subtree: true });
      MB.openView("library");
    });
    await page.waitForTimeout(2500);
    const n = await page.evaluate(() => window.__draws);
    if (n > 2) throw new Error(`the Library drew itself ${n} times`);
  });

  // The chat's top fade appears once the chat is scrolled.
  t("flow rules", "chat: text melts under the bar and above the box at every scroll position, and the scroll-down button toggles once each way", async (ctx) => {
    const page = await ctx.newPage("laptop");
    await H.openApp(page);
    const b = await H.openChat(page, "Anchor");
    for (let i = 0; i < 14; i++) await H.api("POST", `/api/bots/${b.id}/messages`, { text: `Filler line ${i} to make the chat long enough to scroll. `.repeat(3) }).catch(() => {});
    await page.waitForTimeout(800);
    await page.evaluate(() => { const m = document.getElementById("messages"); m.scrollTop = 200; m.dispatchEvent(new Event("scroll")); });
    // The mask was replaced (stage 2) by a solid strip with a skirt: the header's ::after gradient over the thread, and the composer's ::before above the box.
    const sk = await page.evaluate(() => {
      const m = document.getElementById("messages"), h = document.querySelector(".chat-header"), c = document.querySelector(".composer-wrap");
      const a = getComputedStyle(h, "::after"), b = getComputedStyle(c, "::before");
      return { mask: getComputedStyle(m).maskImage, top: parseFloat(a.height) > 20 && /gradient/.test(a.backgroundImage), bottom: parseFloat(b.height) > 10 && /gradient/.test(b.backgroundImage), pad: parseFloat(getComputedStyle(m).paddingTop) > 20 };
    });
    if (!sk.top || !sk.bottom) throw new Error(`the strip's skirt or the composer's fade is missing: ${JSON.stringify(sk)}`);
    if (sk.mask !== "none" && sk.mask) throw new Error("the thread still has a mask: the skirt does the fade now");
    // At every scroll position (top, middle, bottom) the skirt is there, because it belongs to the strip, not to the scroll.
    for (const at of [0, 0.5, 1]) {
      const r = await page.evaluate((f) => { const m = document.getElementById("messages"); m.scrollTop = (m.scrollHeight - m.clientHeight) * f; m.dispatchEvent(new Event("scroll")); return parseFloat(getComputedStyle(document.querySelector(".chat-header"), "::after").height); }, at);
      if (!(r > 20)) throw new Error(`no skirt under the header at scroll position ${at}`);
    }
    // The scroll-down button comes in once when you leave the bottom and goes once when you return: no flicker across the 80 px line.
    const toggles = await page.evaluate(async () => {
      const m = document.getElementById("messages"), btn = document.getElementById("scroll-down"); let n = 0, last = btn.classList.contains("show");
      const step = async (d) => { m.scrollTop = m.scrollHeight - m.clientHeight - d; m.dispatchEvent(new Event("scroll")); await new Promise((r) => setTimeout(r, 30)); const s = btn.classList.contains("show"); if (s !== last) { n++; last = s; } };
      for (let d = 40; d <= 140; d += 2) await step(d);
      for (let d = 140; d >= 40; d -= 2) await step(d);
      return n;
    });
    if (toggles !== 2) throw new Error(`the scroll-down button toggled ${toggles} times across the 80 px line, it should be 2 (in once, out once)`);
  });

  // The status under the Bot's name on a phone at Larger, for every state with money today: the sentence is on the first line, cut with "...",
  // the money is shown whole on the line under it (two lines at most), also at 360 px wide. (The text is put in by the test so it is the same every run.)
  for (const [cls, width, words] of [["needs", 390, "Waiting for your approval of the new invoice template and the three emails below it\u2026"], ["working", 390, "Writing the new invoice template and the three emails that go below it\u2026"], ["done", 360, "Finished the new invoice template and the three emails that go below it"], ["needs", 360, "Waiting for your approval of the new invoice template and the three emails below it\u2026"]]) {
    t("flow rules", `phone ${width}px, Larger: a long "${cls}" status keeps a readable sentence (cut with ...) and the money is whole`, async (ctx) => {
      const page = await ctx.newPage("phone");
      await page.setViewportSize({ width, height: 844 });
      await page.context().addInitScript(() => { try { localStorage.setItem("mb-text-size", "larger"); } catch {} });
      await H.openApp(page);
      await H.openChat(page, "Anchor");
      await page.waitForSelector(".chat-header .who-btn .s", { state: "attached" });
      const r = await page.evaluate(([c, w]) => {
        const s = document.querySelector(".chat-header .who-btn .s");
        s.className = "s " + c;
        s.innerHTML = `<span class="st">${w}</span><span class="cost"><span class="sep">\u00b7</span><span>$128.40 today</span></span>`;
        const wb = s.closest(".wb").getBoundingClientRect(), co = s.querySelector(".cost").getBoundingClientRect(), st = s.querySelector(".st");
        const lh = parseFloat(getComputedStyle(s).lineHeight);
        return { lines: Math.round(s.getBoundingClientRect().height / lh), stW: st.getBoundingClientRect().width, cut: st.scrollWidth > st.clientWidth, costInside: co.left >= wb.left - 0.5 && co.right <= wb.right + 0.5 && co.right <= innerWidth, moneyBelow: co.top >= st.getBoundingClientRect().bottom - 1, size: getComputedStyle(document.documentElement).fontSize };
      }, [cls, words]);
      if (r.size !== "20px") throw new Error(`the text size is not Larger (${r.size})`);
      if (r.lines !== 2) throw new Error(`the status is ${r.lines} lines, it must be two (sentence, then money)`);
      if (r.stW < 100) throw new Error(`the sentence is only ${Math.round(r.stW)}px wide, it must stay readable`);
      if (!r.cut) throw new Error("a long sentence should be cut with an ellipsis, it was not");
      if (!r.moneyBelow) throw new Error("the money must sit on the line under the sentence");
      if (!r.costInside) throw new Error("the money must sit whole inside the name block and the screen");
    });
  }

  // Rule 6: every screen, both sizes, all three text sizes.
  for (const size of ["phone", "laptop"]) {
    t("flow rules", `${size}: nothing breaks at any text size`, { slow: true }, async (ctx) => {
      const page = await ctx.newPage(size);
      await page.context().addInitScript(() => { try { localStorage.setItem("mb-motion", "calm"); } catch {} });
      await H.openApp(page, "view=waiting");
      const screens = [
        ["Today", async () => page.evaluate(() => MB.openView("waiting"))],
        ["Library", async () => page.evaluate(() => MB.openView("library"))],
        ["Boards", async () => page.evaluate(() => MB.openView("make"))],
        ["Costs", async () => page.evaluate(() => MB.openView("activity"))],
        ["Settings", async () => page.evaluate(() => MB.openSettings())],
        ["More", async () => page.evaluate(() => MB.openView("more"))],
        ["Apps", async () => page.evaluate(() => MB.openApps())],
        ["New Bot", async () => page.evaluate(() => MB.openNewBot())],
        ["a Bot's chat", async () => { const b = (await H.botByName("Anchor")) || (await H.api("GET", "/api/bots")).body[0]; await page.evaluate((id) => MB.openBot(id), b.id); }],
      ];
      const problems = [];
      for (const text of TEXT) {
        await page.evaluate((x) => MB.setTextSize(x), text);
        for (const [label, go] of screens) {
          await page.keyboard.press("Escape").catch(() => {});
          await page.evaluate(() => { MB.closeApps?.(); document.querySelectorAll(".modal-backdrop:not([hidden]) [data-close], #nb-cancel, .nb-cancel").forEach((b) => b.click()); }).catch(() => {});
          await go();
          await page.waitForTimeout(900);
          const found = await page.evaluate(CHECK);
          for (const f of found.slice(0, 6)) problems.push(`[${size}, text ${text}] ${label}: ${f}`);
          if (found.length) { try { await H.shot(page, `FLOW-${label.replace(/\W+/g, "-")}-${text}`); } catch { /* bonus */ } }
        }
      }
      if (problems.length) throw new Error(`${problems.length} layout problem(s):\n    ${problems.join("\n    ")}`);
    });
  }
};
