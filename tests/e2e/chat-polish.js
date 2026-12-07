// Chat polish: drafts per Bot, tables and nested lists, failed sends, Stop in the box, Try again, the Copy tick, screen reader basics.
module.exports = (t, H) => {
  const TABLE = "Here is the comparison:\n\n| Option | Cost | Speed |\n|---|---|---|\n| Plan A | $10 | Fast |\n| Plan B | $25 | Faster |\n\nSteps:\n\n- Pick a plan\n  - Check the budget\n  - Check the deadline\n- Send the order\n  1. Confirm email\n  2. Pay\n\nTell me which one.";

  t("chat polish", "a pipe table draws as a real table and nested bullets indent one level", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const r = await page.evaluate((src) => {
      const d = document.createElement("div"); d.innerHTML = md(src);
      return {
        tables: d.querySelectorAll("table").length, ths: [...d.querySelectorAll("th")].map((x) => x.textContent), rows: d.querySelectorAll("tbody tr").length,
        cell: d.querySelector("tbody tr td")?.textContent, wrap: !!d.querySelector(".md-table > table"),
        nested: d.querySelectorAll("ul > li > ul > li").length, nestedOl: d.querySelectorAll("ul > li > ol > li").length, raw: /\|---|(^|>)\s*- |1\. Confirm/.test(d.textContent),
        pipesLeft: /\|/.test(d.textContent),
      };
    }, TABLE);
    const bad = [];
    if (r.tables !== 1) bad.push(`expected 1 table, got ${r.tables}`);
    if (r.ths.join() !== "Option,Cost,Speed") bad.push("header cells: " + r.ths.join());
    if (r.rows !== 2 || r.cell !== "Plan A") bad.push(`rows ${r.rows}, first cell ${r.cell}`);
    if (!r.wrap) bad.push("the table is not inside a .md-table scroller");
    if (r.nested !== 2) bad.push(`expected 2 nested bullets, got ${r.nested}`);
    if (r.nestedOl !== 2) bad.push(`expected 2 nested numbers, got ${r.nestedOl}`);
    if (r.pipesLeft) bad.push("raw pipes still show");
    if (r.raw) bad.push("raw '- ' or '1.' characters still show");
    if (bad.length) throw new Error(bad.join("; "));
  });

  t("chat polish", "a routine line shows the routine's name only; a one-line confirmation is a quiet line with no buttons", async ({ newPage }) => {
    const page = await newPage("phone");
    await H.openApp(page);
    const r = await page.evaluate(() => {
      const rt = renderMessageBody({ id: 9001, role: "routine", text: "Morning brief: Read the news and write me five lines about what changed overnight, in plain words." });
      const note = renderMessageBody({ id: 9002, role: "bot", text: "Added to notes/ideas.md." });
      const long = renderMessageBody({ id: 9003, role: "bot", text: "Added to the list. Here is what I found while looking at it, which is more than a quiet line." + " more".repeat(20) });
      const plain = renderMessageBody({ id: 9004, role: "bot", text: "Sure, here you go." });
      const prevBot = { id: 9000, role: "bot", text: "Done with the first part." }, prevUser = { id: 9010, role: "user", text: "Please add that" };
      const note2 = renderMessageBody({ id: 9002, role: "bot", text: "Added to notes/ideas.md." }, prevBot);
      const first = renderMessageBody({ id: 9005, role: "bot", text: "Updated notes/ideas.md." }, prevUser);
      const dropped = ["Done.", "Deleted notes/a.md.", "Removed from the list."].map((t) => renderMessageBody({ id: 9006, role: "bot", text: t }, prevBot));
      return { rt, note: note2, first, dropped, long, plain };
    });
    const bad = [];
    if (!r.rt.includes("Routine · Morning brief<")) bad.push("routine line is not the name alone: " + r.rt);
    if (!/quiet-note/.test(r.note) || /class="actions"|msg-row/.test(r.note)) bad.push("the note is not one quiet line: " + r.note);
    if (/quiet-note/.test(r.first) || !/msg-row/.test(r.first)) bad.push("a first reply to the owner became a quiet line");
    if (r.dropped.some((x) => /quiet-note/.test(x))) bad.push("Done, Deleted or Removed from became a quiet line");
    if (/quiet-note/.test(r.long)) bad.push("a long message became a quiet line");
    if (/quiet-note/.test(r.plain)) bad.push("an ordinary reply became a quiet line");
    if (bad.length) throw new Error(bad.join("; "));
  });

  t("chat polish", "ordinary text, code and a lone pipe are left alone", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const r = await page.evaluate(() => ({
      pipe: md("Use a | b to choose").includes("<table"), plain: md("Just text\nand more"), list: md("- a\n- b"), code: md("```\n| x | y |\n|---|---|\n```").includes("<pre>"), codeTable: md("```\n| x | y |\n|---|---|\n```").includes("<table"),
      xss: md("| <img src=x onerror=alert(1)> | b |\n|---|---|\n| <b>x</b> | y |").includes("<img"),
      mixed: md("Steps:\n- one\n- two"),
    }));
    if (r.pipe) throw new Error("a lone pipe became a table");
    if (r.plain !== "<p>Just text<br>and more</p>") throw new Error("plain text changed: " + r.plain);
    if (r.list !== "<ul><li>a</li><li>b</li></ul>") throw new Error("a flat list changed: " + r.list);
    if (!r.code || r.codeTable) throw new Error("a code block must stay a code block");
    if (r.xss) throw new Error("table cells are not escaped");
    if (r.mixed !== "<p>Steps:</p><ul><li>one</li><li>two</li></ul>") throw new Error("text then list: " + r.mixed);
  });

  t("chat polish", "a Bot's words show plain: commands, long paths, ids, stack lines and odd characters are gone, code folds behind one line", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const html = await page.evaluate(() => mdBot("Done! I ran `botctl artifact publish --id 15` and saved it (id 3fa9c2d1e7). \u200bSee C:\\\\Users\\\\rob\\\\notes\\\\plan.md or web/app.js.\n```bash\ncargo test --all\n```\n    at run (/srv/app/main.js:12:5)\nAll good."));
    const shown = html.replace(/<details[\s\S]*?<\/details>/g, "");
    for (const bad of ["botctl", "--id", "3fa9c2d1e7", "C:", "web/", "main.js:12", "\u200b", "cargo"]) if (shown.includes(bad)) throw new Error(`"${bad}" still shows outside the fold: ${html}`);
    if (!shown.includes("cut-mark") || (shown.match(/cut-mark" /g) || []).length < 1) throw new Error("a cut must leave a small mark: " + html);
    if (!html.includes("Show full text") || (html.match(/<details/g) || []).length !== 1) throw new Error("one fold per bubble, 'Show full text': " + html);
    const full = html.slice(html.indexOf("<details"));
    if (!full.includes("botctl") || !full.includes("cargo test")) throw new Error("the fold must show the message exactly as the Bot wrote it: " + full);
    if (!shown.includes("plan.md") || !shown.includes("app.js") || !shown.includes("All good.")) throw new Error("the plain words were lost: " + html);
    const lineOnly = await page.evaluate(() => MB.plainSrc("Done: `botctl artifact publish --id 15` (id 3fa9c2d1e7).", true));
    if (lineOnly !== "Done: …") throw new Error("a one-line place shows one mark, no hole: " + lineOnly);
    const solo = await page.evaluate(() => MB.plainSrc("I ran `git push --force` and it worked.", true));
    if (solo !== "I ran … and it worked.") throw new Error("a backticked command must leave its mark: " + solo);
    const onlyHtml = await page.evaluate(() => mdBot("```\ncargo test\n```"));
    if (!onlyHtml.includes("Show full text")) throw new Error("a technical-only message still has its fold: " + onlyHtml);
    const onlyTech = await page.evaluate(() => MB.plainSrc("```\ncargo test\n```", true));
    if (onlyTech !== "A Bot sent technical detail.") throw new Error("only technical: " + onlyTech);
    const keep = await page.evaluate(() => plainSrc("$ 1,500 MXN por sesión. Order A1B2C3D4, see vectocode.com/es/index.html and 1/2.5."));
    if (keep !== "$ 1,500 MXN por sesión. Order A1B2C3D4, see vectocode.com/es/index.html and 1/2.5.") throw new Error("real words were changed: " + keep);
  });

  for (const size of ["laptop", "phone"]) {
    t("chat polish", `the table and nested list look right at ${size}`, async ({ newPage }) => {
      const page = await newPage(size);
      await page.addInitScript(() => { try { localStorage.setItem("mb-text-size", matchMedia("(max-width: 760px)").matches ? "larger" : "large"); } catch {} });
      await H.openApp(page);
      const b = await H.openChat(page, "Anchor");
      await page.evaluate(([id, src]) => { messages[id] = [{ id: 9001, botId: id, role: "user", text: "Compare the plans", at: Date.now() - 60000 }, { id: 9002, botId: id, role: "bot", text: src, at: Date.now() - 30000 }]; render(); }, [b.id, TABLE]);
      await H.sleep(400);
      const m = await page.evaluate(() => { const w = document.querySelector("#messages .md-table"), bub = w.closest(".bubble"); return { scroll: w.scrollWidth, client: w.clientWidth, bub: bub.getBoundingClientRect().right, view: innerWidth, docX: document.documentElement.scrollWidth > innerWidth }; });
      if (m.bub > m.view + 1 || m.docX) throw new Error("the table pushes the page wider than the screen");
      await H.shot(page, `chat-polish-table-${size}`);
    });
  }

  t("chat polish", "unsent text is kept per Bot, restored after switching and after a reload", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    await page.evaluate(() => localStorage.clear());
    await page.reload(); await H.openApp(page);
    const a = await H.openChat(page, "Anchor");
    await page.fill("#input", "draft for Anchor");
    const d = await H.openChat(page, "Do-it-all");
    if ((await page.inputValue("#input")) !== "") throw new Error("Do-it-all's box shows another Bot's draft: " + (await page.inputValue("#input")));
    await page.fill("#input", "draft for Do-it-all");
    await H.openChat(page, "Anchor");
    if ((await page.inputValue("#input")) !== "draft for Anchor") throw new Error("Anchor's draft was not restored");
    await page.reload(); await H.openApp(page);
    await page.waitForFunction((id) => activeId === id, a.id);
    await page.waitForFunction(() => document.getElementById("input").value === "draft for Anchor", null, { timeout: 5000 });
    await H.openChat(page, "Do-it-all");
    if ((await page.inputValue("#input")) !== "draft for Do-it-all") throw new Error("Do-it-all's draft did not survive the reload");
    // Sending clears it.
    await page.fill("#input", "polish-send-1");
    await page.press("#input", "Enter");
    await H.waitFor(async () => (await H.messages(d.id)).some((m) => /Echo: polish-send-1/.test(m.text || "")), { what: "the echo" });
    await H.openChat(page, "Anchor"); await H.openChat(page, "Do-it-all");
    if ((await page.inputValue("#input")) !== "") throw new Error("a sent message came back as a draft");
  });

  t("chat polish", "a message the server refuses shows Not sent on its bubble, and Tap to retry sends it", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const b = await H.openChat(page, "Do-it-all");
    let fail = true;
    const tag = "polish-offline-" + Date.now();
    await page.route(`**/api/bots/${b.id}/messages`, (route) => (route.request().method() === "POST" && fail ? route.abort("connectionfailed") : route.continue()));
    await page.fill("#input", tag);
    await page.press("#input", "Enter");
    await page.waitForSelector(".msg-row.user.failed", { timeout: 5000 });
    const txt = await page.locator(".send-fail").innerText();
    if (!/Not sent/.test(txt)) throw new Error("no 'Not sent' line: " + txt);
    if ((await page.locator(".msg-row.user.failed .bubble").innerText()) !== tag) throw new Error("the failed bubble lost its text");
    if ((await H.messages(b.id)).some((m) => m.text === tag)) throw new Error("the server has it already");
    await H.shot(page, "chat-polish-failed-send");
    page.errors.length = 0; // the refused sends above print a network error in the console on purpose
    fail = false;
    await page.click(".sf-retry");
    await H.waitFor(async () => (await H.messages(b.id)).some((m) => (m.text || "").includes("Echo: " + tag)), { what: "the retried message to arrive" });
    await page.waitForFunction(() => !document.querySelector(".msg-row.user.failed"), null, { timeout: 5000 });
    // Remove drops it without sending.
    fail = true;
    await page.fill("#input", tag + "-2"); await page.press("#input", "Enter");
    await page.waitForSelector(".sf-drop"); await page.click(".sf-drop");
    await page.waitForFunction(() => !document.querySelector(".msg-row.user.failed"), null, { timeout: 5000 });
    page.errors.length = 0;
  });

  t("chat polish", "Send becomes Stop while the Bot works, Esc stops, and typing turns it back into Send", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const b = await H.openChat(page, "Do-it-all");
    let stops = 0;
    await page.route(`**/api/bots/${b.id}/stop`, (route) => { stops++; route.fulfill({ status: 200, contentType: "application/json", body: "{}" }); });
    const mode = () => page.evaluate(() => document.getElementById("send").dataset.mode);
    if ((await mode()) === "stop") throw new Error("Stop shows while the Bot is idle");
    await page.evaluate((id) => { bot(id).working = true; bot(id).status = "Working"; render(true); }, b.id);
    if ((await mode()) !== "stop") throw new Error("Send did not become Stop");
    if ((await page.getAttribute("#send", "aria-label")) !== "Stop") throw new Error("the Stop button has no label");
    await H.shot(page, "chat-polish-stop-button");
    await page.press("#input", "Enter"); // Enter on an empty box must not stop the run
    await H.sleep(300);
    if (stops) throw new Error("Enter on an empty box stopped the run");
    await page.fill("#input", "next thing");
    if ((await mode()) !== "send") throw new Error("typing should turn Stop back into Send");
    await page.fill("#input", "");
    if ((await mode()) !== "stop") throw new Error("an empty box should show Stop again");
    await page.click("#send");
    await H.waitFor(async () => stops === 1, { what: "the Stop click to reach the server" });
    await page.press("#input", "Escape");
    await H.waitFor(async () => stops === 2, { what: "Esc to stop the run" });
    await page.evaluate((id) => { bot(id).working = false; render(true); }, b.id);
    await page.press("#input", "Escape");
    await H.sleep(300);
    if (stops !== 2) throw new Error("Esc stopped a Bot that was not working");
  });

  t("chat polish", "Try again shows only on the last failed Bot reply, and sends the last message again", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const b = await H.openChat(page, "Do-it-all");
    const sent = [];
    await page.route(`**/api/bots/${b.id}/messages`, (route) => { if (route.request().method() === "POST") { sent.push(route.request().postDataJSON().text); return route.fulfill({ status: 200, contentType: "application/json", body: "{}" }); } return route.continue(); });
    const setup = (extra = []) => page.evaluate(([id, extra]) => {
      messages[id] = [{ id: 9101, botId: id, role: "user", text: "polish-retry-me", at: Date.now() - 60000 }, { id: 9102, botId: id, role: "bot", text: "Something went wrong.", error: true, at: Date.now() - 30000 }, ...extra]; render();
    }, [b.id, extra]);
    await setup();
    if ((await page.locator('#messages [data-act="retry"]').count()) !== 1) throw new Error("no Try again on a failed reply");
    await H.shot(page, "chat-polish-try-again");
    await page.click('#messages [data-act="retry"]');
    await H.waitFor(async () => sent.length === 1, { what: "the resend" });
    if (sent[0] !== "polish-retry-me") throw new Error("it sent the wrong text: " + sent[0]);
    // A good reply, a stopped run, or a failure that is no longer last has no Try again.
    await page.evaluate((id) => { messages[id][1] = { ...messages[id][1], error: false, text: "All fine." }; render(); }, b.id);
    if (await page.locator('#messages [data-act="retry"]').count()) throw new Error("Try again shows on a good reply");
    await setup([{ id: 9103, botId: b.id, role: "user", text: "later", at: Date.now() - 10000 }]);
    if (await page.locator('#messages [data-act="retry"]').count()) throw new Error("Try again shows after you wrote again");
    await page.evaluate((id) => { messages[id] = [{ id: 9101, botId: id, role: "user", text: "x", at: Date.now() - 60000 }, { id: 9102, botId: id, role: "bot", text: "Stopped.", error: true, stopped: true, at: Date.now() - 30000 }]; render(); }, b.id);
    if (await page.locator('#messages [data-act="retry"]').count()) throw new Error("Try again shows on a run you stopped yourself");
  });

  t("chat polish", "Copy shows a tick for a second, and the list is a log with a polite announcer", async ({ newPage, browser }) => {
    const page = await newPage("desktop", { permissions: ["clipboard-read", "clipboard-write"] });
    await H.openApp(page);
    const b = await H.openChat(page, "Do-it-all");
    await page.evaluate((id) => { messages[id] = [{ id: 9201, botId: id, role: "user", text: "hi", at: Date.now() - 60000 }, { id: 9202, botId: id, role: "bot", text: "polish copy me", at: Date.now() - 30000 }]; render(); }, b.id);
    const btn = page.locator('#messages [data-act="copy"]').first();
    await btn.click();
    await page.waitForSelector('#messages [data-act="copy"].copied', { timeout: 2000 });
    if ((await page.locator('#messages [data-act="copy"]').first().getAttribute("aria-label")) !== "Copied") throw new Error("the Copy button does not say Copied");
    await H.shot(page, "chat-polish-copy-tick");
    await page.waitForFunction(() => !document.querySelector('#messages [data-act="copy"].copied'), null, { timeout: 3000 });
    if ((await page.evaluate(() => navigator.clipboard.readText())) !== "polish copy me") throw new Error("nothing was copied");
    const sr = await page.evaluate(() => ({ role: document.getElementById("messages").getAttribute("role"), live: document.getElementById("messages").getAttribute("aria-live"), ann: document.getElementById("sr-live")?.getAttribute("aria-live") }));
    if (sr.role !== "log" || sr.live !== "off" || sr.ann !== "polite") throw new Error("screen reader markup is wrong: " + JSON.stringify(sr));
    // A finished Bot message is announced once; streamed drafts are not.
    await page.evaluate((id) => { drafts[id] = "half an ans"; render(true); }, b.id);
    if (/half/.test(await page.locator("#sr-live").innerText())) throw new Error("a streamed draft was announced");
    await H.sendViaApi(b.id, "polish-announce");
    await page.waitForFunction(() => /Echo: polish-announce/.test(document.getElementById("sr-live").textContent), null, { timeout: 15000 });
    const labels = await page.evaluate(() => [...document.querySelectorAll("#messages .actions button")].filter((x) => !x.getAttribute("aria-label")).length);
    if (labels) throw new Error(`${labels} action buttons have no label`);
  });

  t("chat polish", "a long chat draws its latest 200 messages, and a card pointing at an older one still finds it", async ({ newPage }) => {
    const page = await newPage("desktop");
    await H.openApp(page);
    const b = await H.openChat(page, "Do-it-all");
    // 260 messages arrive through the live stream, the way a tab left open collects them.
    const r = await page.evaluate(async (id) => {
      for (let i = 0; i < 260; i++) onLive({ data: JSON.stringify({ type: "message", message: { id: 900000 + i, botId: id, role: "bot", text: "Live line " + i, at: Date.now() } }) });
      await new Promise((r) => setTimeout(r, 600));
      const drawn = document.querySelectorAll("#messages [data-id]").length;
      const earlier = document.querySelector("[data-earlier]")?.textContent || "";
      const old = !!document.querySelector('#messages [data-id="900005"]');
      await MB.openBot(id); MB.showAllMessages(id); // what a Today card does before looking for its message
      await new Promise((r) => setTimeout(r, 300));
      return { drawn, earlier, old, after: !!document.querySelector('#messages [data-id="900005"]') };
    }, b.id);
    if (r.drawn > 205) throw new Error(`the chat drew ${r.drawn} messages, expected about 200`);
    if (!/Show earlier messages/.test(r.earlier)) throw new Error("no Show earlier button: " + r.earlier);
    if (r.old) throw new Error("message 5 should be outside the window");
    if (!r.after) throw new Error("after showAllMessages, message 5 is still not drawn");
  });
};
