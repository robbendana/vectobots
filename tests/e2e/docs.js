// Editable Docs: type in a Doc, a Bot changes one passage, you keep it or put it back.
// The Doc bar keeps its icons few: the Markdown switch, Download and the heading levels live in menus.
const dxMode = async (page, want) => { await page.locator("#dx-tools [data-dx=more]").click(); const it = page.locator(".k-pop .k-mi", { hasText: /Show (as plain text|formatted)/ }).first(); const t = await it.innerText(); if (want === "md" && !/plain text/.test(t)) { await page.keyboard.press("Escape"); return; } await it.click(); };
const dxHeading = async (page, level) => { await page.locator("[data-dx=fmt][data-f=heading]").click(); await page.locator(".k-pop .k-mi", { hasText: level }).first().click(); };
module.exports = (t, H) => {
  const stamp = Date.now(), title = `E2E doc ${stamp}`;
  let doc;
  const doitall = () => H.botByName("Do-it-all");
  const find = async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === title);
  const state = async () => (await H.api("GET", `/api/artifacts/${doc.id}/doc`)).body;

  t("docs", "a Bot's Markdown file opens as a Doc you can edit; typing saves a new version", async (ctx) => {
    const bot = await doitall();
    const f = `e2e-doc-${stamp}.md`;
    await H.sendViaApi(bot.id, `!sh printf '# Plan\\n\\nWe invite 200 people. Then we watch cost.\\n' > ./${f} && botctl artifact publish --file ./${f} --title "${title}" --type document --note "first"`);
    doc = await H.waitFor(find, { timeout: 30000, what: `doc "${title}"` });
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${doc.id}`);
    await page.locator("#dx-tools [data-dx=edit]").waitFor({ timeout: 15000 });
    if (await page.locator("#rv-actions").isVisible()) throw new Error("a Doc should show no Approve, Comment or Reject");
    const st = ((await find()) || {}).status;
    if (st === "pending") throw new Error("opening a Doc should take it out of the review queue");
    await page.locator("[data-dx=edit]").click();
    await page.locator("#dx-ta.dx-rich").waitFor();
    await dxMode(page); // the plain Markdown box, for typing exact Markdown
    const ta = page.locator("textarea#dx-ta");
    await ta.waitFor();
    await ta.fill("# Launch plan\n\nWe invite 200 people. Then we watch cost.\n");
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved", null, { timeout: 10000 });
    const s = await state();
    if (s.version !== 2 || !s.text.startsWith("# Launch plan")) throw new Error(`typing should make version 2, got ${JSON.stringify(s).slice(0, 200)}`);
    await page.locator("[data-dx=done]").click();
    await page.locator("#rv-doc h1", { hasText: "Launch plan" }).waitFor({ timeout: 15000 });
  });

  t("docs", "a Bot's one-passage change shows Keep and Put back; Put back returns the old words as a new version", async (ctx) => {
    const bot = await doitall();
    await H.sendViaApi(bot.id, `!sh botctl doc replace --id ${doc.id} --old "200 people" --new "50 people" --note "smaller start"`);
    await H.waitFor(async () => (await state()).marks.length === 1, { timeout: 30000, what: "one change waiting" });
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${doc.id}`);
    await page.locator("#dx-bar").waitFor({ timeout: 15000 });
    await page.locator("#rv-doc .dx-ins", { hasText: "50 people" }).waitFor();
    await page.locator("[data-dx=toggle]").click();
    await page.locator("#dx-list li", { hasText: "200 people" }).waitFor();
    await page.locator("#dx-bar .dx-barrow [data-dx=putback]").click();
    await H.waitFor(async () => { const s = await state(); return s.marks.length === 0 && s.text.includes("200 people") && s.version === 4; }, { timeout: 15000, what: "put back as version 4" });
    if (await page.locator("#dx-bar").count()) { await page.waitForFunction(() => !document.getElementById("dx-bar"), null, { timeout: 10000 }); }
  });

  t("docs", "Keep clears the change and leaves the text", async () => {
    const bot = await doitall();
    await H.sendViaApi(bot.id, `!sh botctl doc replace --id ${doc.id} --old "200 people" --new "60 people"`);
    await H.waitFor(async () => (await state()).marks.length === 1, { timeout: 30000, what: "a change waiting" });
    await H.api("POST", `/api/artifacts/${doc.id}/doc/keep`, {});
    const s = await state();
    if (s.marks.length || !s.text.includes("60 people")) throw new Error("Keep should clear the marks and keep the text");
  });

  t("docs", "Edit has format buttons that put Markdown around the selected words", async (ctx) => {
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${doc.id}`);
    await page.locator("[data-dx=edit]").click();
    await dxMode(page);
    const ta = page.locator("textarea#dx-ta");
    await ta.waitFor();
    await ta.fill("alpha beta");
    await ta.evaluate((e) => { e.focus(); e.setSelectionRange(0, 5); });
    await page.locator("[data-dx=fmt][data-f=bold]").click();
    if ((await ta.inputValue()) !== "**alpha** beta") throw new Error(`bold should wrap the selection, got ${await ta.inputValue()}`);
    await ta.evaluate((e) => { e.focus(); e.setSelectionRange(0, 0); });
    await page.locator("[data-dx=fmt][data-f=list]").click();
    if (!(await ta.inputValue()).startsWith("- **alpha**")) throw new Error("list should put a dash at the start of the line");
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved", null, { timeout: 10000 });
  });

  t("docs", "words typed offline are kept when you leave the Doc and are saved when the network is back", async (ctx) => {
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${doc.id}`);
    await page.locator("[data-dx=edit]").click();
    await dxMode(page);
    const ta = page.locator("textarea#dx-ta");
    await ta.waitFor();
    await page.context().setOffline(true);
    const words = `typed offline ${Date.now()}`;
    await ta.fill(words);
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent.startsWith("Not saved"), null, { timeout: 15000 });
    await page.evaluate(() => { location.hash = "#away"; }); // leave the Doc inside the app: the box goes away
    await H.sleep(300);
    const kept = await page.evaluate((id) => { try { return JSON.parse(localStorage.getItem(`mb.docs.unsaved.${id}`) || "null"); } catch { return null; } }, doc.id);
    if (!kept || !kept.text.includes("typed offline")) throw new Error("the unsaved words should be kept outside the box");
    await page.context().setOffline(false);
    page.errors = page.errors.filter((e) => !/ERR_INTERNET_DISCONNECTED|Failed to fetch/.test(e)); // going offline on purpose is not a page error
    await H.waitFor(async () => (await state()).text.includes(words), { timeout: 20000, what: "the kept words saved" });
    await page.waitForFunction((id) => !localStorage.getItem(`mb.docs.unsaved.${id}`), doc.id, { timeout: 10000 });
    await H.openApp(page, `view=review&a=${doc.id}`);
    await page.locator("[data-dx=edit]").click();
    await dxMode(page);
    const ta2 = page.locator("textarea#dx-ta"); await ta2.waitFor();
    await ta2.fill("one line"); await ta2.evaluate((e) => { e.focus(); e.setSelectionRange(0, 0); });
    await dxHeading(page, "Heading 2");
    await dxHeading(page, "Normal text");
    if ((await ta2.inputValue()) !== "one line") throw new Error("a second Heading tap should take the marker off");
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved", null, { timeout: 10000 });
  });

  t("docs", "Edit shows the formatted page (no ## or **) and saves it back as Markdown; a table opens as plain Markdown", async (ctx) => {
    const bot = await doitall();
    const ttl2 = `E2E rich ${Date.now()}`, f = `e2e-rich-${Date.now()}.md`;
    await H.sendViaApi(bot.id, `!sh printf '# Title\\n\\nHello **bold** and *it*.\\n\\n- one\\n- two\\n\\n1. a\\n2. b\\n' > ./${f} && botctl artifact publish --file ./${f} --title "${ttl2}" --type document --note "rich" > /dev/null`);
    const d = await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === ttl2), { timeout: 30000, what: ttl2 });
    const st = async () => (await H.api("GET", `/api/artifacts/${d.id}/doc`)).body;
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${d.id}`);
    await page.locator("[data-dx=edit]").click();
    const box = page.locator("div#dx-ta.dx-rich"); await box.waitFor();
    const shown = await box.innerText();
    if (/##|\*\*|^# /m.test(shown)) throw new Error(`Edit should show formatting, not marks: ${shown.slice(0, 80)}`);
    if (!(await box.locator("h1", { hasText: "Title" }).count()) || !(await box.locator("strong", { hasText: "bold" }).count())) throw new Error("the heading and bold words should show as formatted");
    // bold the word Hello with the B button
    await box.evaluate((e) => { const w = document.createTreeWalker(e, NodeFilter.SHOW_TEXT); let n; while ((n = w.nextNode())) { const i = n.nodeValue.indexOf("Hello"); if (i >= 0) { const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + 5); const s = getSelection(); s.removeAllRanges(); s.addRange(r); e.focus(); break; } } });
    await page.locator("[data-dx=fmt][data-f=bold]").click();
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved", null, { timeout: 10000 });
    let s = await st();
    if (!s.text.includes("**Hello** **bold**") && !s.text.includes("**Hello** ")) throw new Error(`bold should save as Markdown: ${JSON.stringify(s.text)}`);
    // type at the end of the first paragraph
    await box.evaluate((e) => { const p = e.querySelector("p"); const r = document.createRange(); r.selectNodeContents(p); r.collapse(false); const sl = getSelection(); sl.removeAllRanges(); sl.addRange(r); e.focus(); });
    await page.keyboard.type(" More words.");
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved", null, { timeout: 10000 });
    s = await st();
    for (const need of ["# Title", "More words.", "- one", "- two", "1. a", "2. b", "*it*"]) if (!s.text.includes(need)) throw new Error(`saved Markdown lost "${need}": ${JSON.stringify(s.text)}`);
    // Heading on the paragraph, and again to take it off
    await dxHeading(page, "Heading 2");
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved", null, { timeout: 10000 });
    if (!/^## .*Hello/m.test((await st()).text)) throw new Error("Heading should make a ## line");
    await dxHeading(page, "Normal text");
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved", null, { timeout: 10000 });
    if (/^## .*Hello/m.test((await st()).text)) throw new Error("a second Heading tap should take it off");
    await page.locator("[data-dx=done]").click();
    await page.locator("#rv-doc strong", { hasText: "Hello" }).waitFor({ timeout: 15000 });
    // A table cannot be written back exactly: the Doc opens as plain Markdown
    const t3 = `E2E table ${Date.now()}`, f3 = `e2e-table-${Date.now()}.md`;
    await H.sendViaApi(bot.id, `!sh printf '# T\\n\\n| a | b |\\n|---|---|\\n| 1 | 2 |\\n' > ./${f3} && botctl artifact publish --file ./${f3} --title "${t3}" --type document --note "t" > /dev/null`);
    const d3 = await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === t3), { timeout: 30000, what: t3 });
    await H.openApp(page, `view=review&a=${d3.id}`);
    await page.locator("[data-dx=edit]").click();
    await page.locator("textarea#dx-ta").waitFor({ timeout: 10000 });
    if (!(await page.locator("#dx-note").innerText()).includes("opens as plain text")) throw new Error("the plain-Markdown note should show for a Doc with a table");
  });

  t("docs", "a Bot can read the Doc and add words under a passage; you can Put them back; Ask works with nothing selected", async (ctx) => {
    const bot = await doitall();
    const ttl4 = `E2E add ${Date.now()}`, f4 = `e2e-add-${Date.now()}.md`;
    await H.sendViaApi(bot.id, `!sh printf '# Notes\\n\\nFirst paragraph here.\\n\\nSecond paragraph here.\\n' > ./${f4} && botctl artifact publish --file ./${f4} --title "${ttl4}" --type document --note "n" > /dev/null`);
    const d = await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === ttl4), { timeout: 30000, what: ttl4 });
    const st = async () => (await H.api("GET", `/api/artifacts/${d.id}/doc`)).body;
    await H.sendViaApi(bot.id, `!sh botctl doc insert --id ${d.id} --after "First paragraph" --text "A new paragraph the Bot added." --note "adds one" > /dev/null`);
    await H.waitFor(async () => (await st()).marks.length === 1, { timeout: 30000, what: "an added paragraph waiting" });
    let s = await st();
    if (!s.text.includes("First paragraph here.\n\nA new paragraph the Bot added.\n\nSecond")) throw new Error(`the words should land under the passage: ${JSON.stringify(s.text)}`);
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${d.id}`);
    await page.locator("#dx-bar").waitFor({ timeout: 15000 });
    await page.locator("#dx-bar .dx-barrow [data-dx=putback]").click();
    await H.waitFor(async () => !(await st()).text.includes("A new paragraph"), { timeout: 15000, what: "the added words put back" });
    // Ask with nothing selected
    await H.openApp(page, `view=review&a=${d.id}`);
    await page.locator("[data-dx=ask]").click();
    await page.locator("#dx-in").fill("Add a short closing line");
    await page.locator("[data-dx=send]").click();
    await page.locator("#dx-wait:not([hidden])").waitFor({ timeout: 10000 });
  });

  t("docs", "kept words are never silent: a Doc that moved on asks Keep or Discard and nothing is overwritten", async (ctx) => {
    const page = await ctx.newPage("desktop");
    const cause = async (words) => { // type offline, leave, change the Doc from elsewhere, come back online
      await H.openApp(page, `view=review&a=${doc.id}`);
      await page.locator("[data-dx=edit]").click();
      await dxMode(page);
      const ta = page.locator("textarea#dx-ta"); await ta.waitFor();
      await page.context().setOffline(true);
      await ta.fill(words);
      await page.waitForFunction(() => document.getElementById("dx-st")?.textContent.startsWith("Not saved"), null, { timeout: 15000 });
      await page.evaluate(() => { location.hash = "#away"; });
      await H.sleep(300);
      const s0 = await state();
      await H.api("POST", `/api/artifacts/${doc.id}/doc/save`, { text: `newer words ${Date.now()}`, base: s0.version, session: `other${Date.now()}` });
      await page.context().setOffline(false);
      page.errors = page.errors.filter((e) => !/ERR_INTERNET_DISCONNECTED|Failed to fetch/.test(e));
      await H.sleep(800);
    };
    await cause("my kept words A");
    const newer = (await state()).text;
    if (!newer.startsWith("newer words")) throw new Error("the other screen's words should be the Doc's text");
    await H.openApp(page, `view=review&a=${doc.id}`);
    await page.locator("#dx-kept").waitFor({ timeout: 10000 });
    if (!(await page.locator("#dx-kept").innerText()).includes("unsaved words from")) throw new Error("the notice should say there are unsaved words");
    if ((await state()).text !== newer) throw new Error("nothing may be overwritten before Rob picks");
    await page.locator("[data-dx=edit]").click(); // Edit is held until he picks
    await H.sleep(300);
    if (await page.locator("textarea#dx-ta").count()) throw new Error("Edit should wait for Keep or Discard");
    await page.locator("[data-dx=keptdrop]").click();
    await page.locator("#dx-kept").waitFor({ state: "detached" });
    if ((await state()).text !== newer) throw new Error("Discard must leave the Doc as it is");
    await cause("my kept words B");
    await H.openApp(page, `view=review&a=${doc.id}`);
    await page.locator("[data-dx=keptkeep]").click();
    const box = page.locator("#dx-ta"); await box.waitFor();
    if ((await box.evaluate((e) => (e.tagName === "TEXTAREA" ? e.value : e.innerText).trim())) !== "my kept words B") throw new Error("Keep should put his kept words in the box");
    await H.waitFor(async () => (await state()).text.trim() === "my kept words B", { timeout: 15000, what: "kept words saved after Keep" });
  });

  t("docs", "the formatted editor: list and code keep their words, a Bot's typical Docs open formatted, Docs it cannot write back open plain", async (ctx) => {
    const page = await ctx.newPage("desktop");
    await H.openApp(page, `view=review&a=${doc.id}`);
    // Which Markdown opens formatted? Typical Bot Docs should; anything it would rewrite or drop should not.
    const typical = [
      "# Launch plan\n\nThis plan covers the first month.\n\n## Who comes first\n\n- The founding group joins first.\n- We watch cost per person.\n",
      "# Notes\n\n**Date:** Monday\n**Client:** Ana\n\nShort paragraph with a [link](https://example.com) and `code`.\n",
      "## Steps\n\n1. Open the app\n2. Pick a Bot\n3. Ask\n\n> A quote line\n",
      "# Report\n\n- **Name:** value one\n- **Other:** value two\n\nDone.\n",
      "# Plan\n\nText.\n\n---\n\nMore text with *italic* and **bold**.\n",
      "# Code\n\n```\nline one\nline two\n```\n\nAfter.\n",
      "# A\n\n- one\n  - nested\n- two\n",
      "# Weekly\n\nSee the plan.\n\n## Risks\n\nCost may rise.\n\n## Next\n\n- Ask Rob\n",
      "Just a paragraph with no heading.\n\nAnd another.\n",
      "# Tabla\n\n| a | b |\n|---|---|\n| 1 | 2 |\n",
    ];
    const must = ["| a | b |\n|---|---|\n| 1 | 2 |\n", "##### five\n", "* star\n* bullets\n", "5. start at five\n6. next\n"];
    const res = await page.evaluate(([typ, bad]) => ({ typ: typ.map((m) => MB.docs.holds(m)), bad: bad.map((m) => MB.docs.holds(m)) }), [typical, must]);
    const ok = res.typ.filter(Boolean).length;
    console.log(`        typical Bot Docs that open formatted: ${ok} of ${typical.length} (the table one is expected to open as plain text)`);
    if (ok < 9) throw new Error(`typical Docs should open formatted: ${JSON.stringify(res.typ)}`);
    if (res.bad.some(Boolean)) throw new Error(`Docs the editor would rewrite must open as plain text: ${JSON.stringify(res.bad)}`);
    // A waiting Bot change needs the blank lines to come back exactly: such a Doc opens plain
    const ex = await page.evaluate(() => [MB.docs.holds("Steps:\n- one\n", false), MB.docs.holds("Steps:\n- one\n", true), MB.docs.holds("Steps:\n\n- one\n", true)]);
    if (!ex[0] || ex[1] || !ex[2]) throw new Error(`exact check wrong: ${JSON.stringify(ex)}`);
    // Done with nothing typed leaves the editor
    await page.locator("[data-dx=edit]").click();
    await page.locator("div#dx-ta.dx-rich").waitFor();
    await page.locator("[data-dx=done]").click();
    await page.waitForFunction(() => !document.getElementById("dx-ta") && document.getElementById("dx-tools")?.querySelector("[data-dx=edit]"), null, { timeout: 10000 });
    // List button: a paragraph becomes a bullet and keeps its words; a second tap puts it back
    const f = `e2e-list-${Date.now()}.md`, ttl = `E2E list ${Date.now()}`, bot = await doitall();
    await H.sendViaApi(bot.id, `!sh printf '# L\\n\\nPara one\\n\\n\\140\\140\\140\\nline1\\n\\140\\140\\140\\n' > ./${f} && botctl artifact publish --file ./${f} --title "${ttl}" --type document --note "n" > /dev/null`);
    const d = await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).find((a) => a.title === ttl), { timeout: 30000, what: ttl });
    const st = async () => (await H.api("GET", `/api/artifacts/${d.id}/doc`)).body;
    await H.openApp(page, `view=review&a=${d.id}`);
    await page.locator("[data-dx=edit]").click();
    const box = page.locator("div#dx-ta.dx-rich"); await box.waitFor();
    await box.evaluate((e) => { const p = Array.from(e.querySelectorAll("p")).find((x) => x.textContent.includes("Para one")); const r = document.createRange(); r.selectNodeContents(p); r.collapse(false); const s = getSelection(); s.removeAllRanges(); s.addRange(r); e.focus(); });
    await page.locator("[data-dx=fmt][data-f=list]").click();
    await page.keyboard.type(" and more");
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved", null, { timeout: 10000 });
    let s = await st();
    if (!s.text.includes("- Para one and more")) throw new Error(`List should write a bullet and keep the words: ${JSON.stringify(s.text)}`);
    await page.locator("[data-dx=fmt][data-f=list]").click();
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved", null, { timeout: 10000 });
    s = await st();
    if (!s.text.includes("\n\nPara one and more") || s.text.includes("- Para one")) throw new Error(`a second List tap should make it a paragraph again: ${JSON.stringify(s.text)}`);
    // Enter in a code block keeps both lines
    await box.evaluate((e) => { const pre = e.querySelector("pre"); const r = document.createRange(); r.selectNodeContents(pre); r.collapse(false); const sl = getSelection(); sl.removeAllRanges(); sl.addRange(r); e.focus(); });
    await page.keyboard.press("Enter"); await page.keyboard.type("line2");
    await page.waitForFunction(() => document.getElementById("dx-st")?.textContent === "Saved", null, { timeout: 10000 });
    s = await st();
    if (!s.text.includes("line1\nline2")) throw new Error(`Enter in a code block should keep the lines apart: ${JSON.stringify(s.text)}`);
  });

  // Pictures for Rob (only when DOCS_SHOTS is set): phone and laptop, normal and Larger text.
  if (process.env.DOCS_SHOTS) for (const size of ["laptop", "phone"]) for (const scale of ["", "larger"]) {
    t("docs", `pictures of a Doc (${size}${scale ? ", Larger text" : ""})`, async ({ newPage }) => {
      const bot = await doitall();
      const before = Math.max(0, ...((await H.api("GET", "/api/artifacts")).body || []).map((a) => a.id));
      const ttl = "Launch plan", f = `shot-${size}${scale}-${Date.now()}.md`;
      await H.sendViaApi(bot.id, `!sh printf '# Launch plan\\n\\nThis plan covers the first month after launch. It is short on purpose, so we can change it as we learn.\\n\\n## Who comes first\\n\\nThe founding group joins first. We will invite 200 people to the first week and watch the cost per person closely.\\n\\n## What we check each week\\n\\n- How many people finished setup in 15 minutes.\\n- What each person costs us in AI usage.\\n- Which questions they ask support.\\n' > ./${f} && botctl artifact publish --file ./${f} --title "${ttl}" --type document --note "First draft" > /dev/null`);
      const d = await H.waitFor(async () => ((await H.api("GET", "/api/artifacts")).body || []).filter((a) => a.title === ttl && a.id > before).sort((x, y) => y.id - x.id)[0], { timeout: 30000, what: ttl });
      const p = await newPage(size);
      await p.setViewportSize(size === "phone" ? { width: 412, height: 915 } : { width: 1280, height: 633 });
      const open = async (fresh) => { await H.openApp(p, `view=review&a=${d.id}`); if (fresh) { await p.reload(); } if (scale) await p.evaluate(() => MB.setTextSize("larger")); await p.locator("#dx-tools").waitFor({ timeout: 15000 }); await H.sleep(400); };
      const tag = `docs-${size}${scale ? "-larger" : ""}`;
      await open(); await H.shot(p, `${tag}-1-open`);
      // select words: the select-and-reply strip (phone) or button (laptop) appears
      await p.evaluate(() => { const art = document.getElementById("rv-doc"), w = document.createTreeWalker(art, NodeFilter.SHOW_TEXT); let n; while ((n = w.nextNode())) { const i = n.nodeValue.indexOf("We will invite 200"); if (i >= 0) { n.parentElement.scrollIntoView({ block: "center" }); const r = document.createRange(); r.setStart(n, i); r.setEnd(n, n.nodeValue.length); const s = getSelection(); s.removeAllRanges(); s.addRange(r); break; } } });
      await H.sleep(700); await H.shot(p, `${tag}-2-select`);
      const go = p.locator(".q-go, #q-pill").first();
      if (await go.count()) { await go.click(); await H.sleep(300); }
      await p.locator("#dx-in").fill("Start smaller: 50 people, then add 50 each week. Keep cost under 2 dollars per person");
      await H.shot(p, `${tag}-3-ask`);
      await p.locator("[data-dx=send]").click(); await H.sleep(500); await H.shot(p, `${tag}-3b-working`); // the Bot is on it, with Stop
      if (await p.locator("[data-dx=stop]").isVisible()) await p.locator("[data-dx=stop]").click(); await H.sleep(300); await H.shot(p, `${tag}-3c-stopped`);  // Stop: the box is free again
      await H.sendViaApi(bot.id, `!sh botctl doc replace --id ${d.id} --old "200 people to the first week and watch the cost per person closely" --new "50 people to the first week, then add 50 more each week, and keep the cost per person under 2 dollars" --note "Smaller first invite" > /dev/null`);
      await H.waitFor(async () => ((await H.api("GET", `/api/artifacts/${d.id}/doc`)).body || {}).marks?.length === 1, { timeout: 30000, what: "a change" });
      await open(true); await H.shot(p, `${tag}-4-change`);
      await p.locator("[data-dx=toggle]").click(); await H.sleep(300); await H.shot(p, `${tag}-5-list`);
      await p.locator("#dx-tools [data-dx=edit]").click(); await H.sleep(400); await H.shot(p, `${tag}-6-edit`);
      await p.locator("#dx-tools").scrollIntoViewIfNeeded();
      // a bolded word with B pressed
      await p.locator("#dx-ta").evaluate((e) => { const w = document.createTreeWalker(e, NodeFilter.SHOW_TEXT); let n; while ((n = w.nextNode())) { const i = n.nodeValue.indexOf("founding"); if (i >= 0) { const r = document.createRange(); r.setStart(n, i); r.setEnd(n, i + 8); const sl = getSelection(); sl.removeAllRanges(); sl.addRange(r); e.focus(); break; } } });
      await p.locator("[data-dx=fmt][data-f=bold]").click(); await H.sleep(300); await H.shot(p, `${tag}-7-format`);
      if ((await p.locator("[data-dx=fmt][data-f=bold]").getAttribute("aria-pressed")) !== "true") throw new Error("B should show as pressed with the caret in bold words");
      // Offline: the words are kept and the bar says so. Then the phone keyboard: a short window.
      await p.context().setOffline(true);
      await p.locator("#dx-ta").click(); await p.keyboard.press("Control+End"); await p.keyboard.type(" Still typing offline.");
      await p.waitForFunction(() => document.getElementById("dx-st")?.textContent.startsWith("Not saved"), null, { timeout: 15000 });
      await H.shot(p, `${tag}-8-not-saved`);
      if (size === "phone") { const h = scale ? 480 : 520; await p.setViewportSize({ width: 412, height: h }); await p.locator("#dx-ta").click(); await H.sleep(300); await H.shot(p, `${tag}-9-keyboard`); await p.setViewportSize({ width: 412, height: 915 }); }
      await p.context().setOffline(false); await H.sleep(800); p.errors = p.errors.filter((e) => !/ERR_INTERNET_DISCONNECTED|Failed to fetch/.test(e));
      const wide = await p.evaluate(() => document.documentElement.scrollWidth > innerWidth + 1); if (wide) throw new Error("the Edit bar makes the page scroll sideways");
    });
  }
};
