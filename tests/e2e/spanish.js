// The Spanish interface (Settings > General > Language). With Spanish chosen (or Automatic and a Spanish browser) the app speaks Spanish: no screen shows English UI text,
// at both sizes, and the choice can be changed in Settings. A Bot's token can't change the language the Bots are told.
module.exports = (t, H) => {
  // A page in Spanish: the language is set explicitly ("es", or "auto" to follow a Spanish browser). Nothing chosen means English.
  const inLang = async (newPage, size, pref) => {
    const page = await newPage(size, { locale: "es-MX" });
    await page.addInitScript((p) => { try { if (p && !localStorage.getItem("mb-lang")) localStorage.setItem("mb-lang", p); } catch {} }, pref);
    return page;
  };
  // English words that never sit in a Spanish sentence. A text with two of them, or a lone one from the short list, was not translated.
  const EN = /\b(the|and|your|you|with|this|that|from|not|yet|are|have|will|was|can't|don't|it's|please|nothing|add|none|open|close|save|delete|cancel|settings|sign|loading|today|yesterday|tomorrow|working|stopped|wants|needs|ago|just now|this month|this week)\b/gi;
  const scan = (page) => page.evaluate((src) => {
    const rx = new RegExp(src, "gi"), out = [];
    const shown = (el) => !!(el.offsetWidth || el.offsetHeight || el.getClientRects().length);
    const bad = (s) => { const w = (s.match(rx) || []).map((x) => x.toLowerCase()); return new Set(w).size >= 2 || (w.length && s.trim().split(/\s+/).length <= 3 && w.length >= 1); };
    const w = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (w.nextNode()) {
      const n = w.currentNode, p = n.parentElement;
      if (!p || /^(SCRIPT|STYLE|NOSCRIPT|TEMPLATE|TITLE|CODE|PRE|TEXTAREA)$/.test(p.tagName) || !shown(p)) continue;
      if (p.closest(".bubble, [translate=no], .ch-last, .ln-peek, .ap-steps, .xterm, .md-body")) continue;
      const s = n.nodeValue.replace(/\s+/g, " ").trim();
      if (s && bad(s)) out.push(`text "${s.slice(0, 80)}" in ${p.tagName.toLowerCase()}.${(p.className || "").toString().split(" ")[0]} < ${(p.parentElement && p.parentElement.className || "").toString().split(" ")[0]}`);
    }
    for (const el of document.querySelectorAll("[title], [aria-label], [placeholder]")) {
      if (el.closest("[translate=no]")) continue; // a file name or a Bot's own words are never translated, in text or in a tooltip
      for (const a of ["title", "aria-label", "placeholder"]) { const v = el.getAttribute(a); if (v && /^Mostrar el resto: /.test(v)) continue; /* a translated prefix plus a Bot's own question, which is never translated */ if (v && bad(v)) out.push(`${a} "${v.slice(0, 80)}"`); }
    }
    return out;
  }, EN.source);

  t("spanish", "the app speaks Spanish when it is set to Spanish (or Automatic in a Spanish browser), and Settings can change it", async ({ newPage }) => {
    const found = [];
    for (const size of ["laptop", "phone"]) {
      const page = await inLang(newPage, size, "auto");
      await H.openApp(page);
      await H.sleep(1200);
      if ((await page.evaluate(() => document.documentElement.lang)) !== "es-MX") throw new Error(`[${size}] <html lang> should be es-MX`);
      if ((await page.evaluate(() => MB.lang)) !== "es") throw new Error(`[${size}] MB.lang should be "es"`);
      const go = async (hash) => { await page.evaluate((h) => { location.hash = h; }, hash); await H.sleep(900); };
      for (const hash of ["view=waiting", "view=activity", "view=library", "view=make", "view=more", "view=settings", "view=memory", "view=routines"]) {
        await go(hash);
        for (const hit of await scan(page)) found.push(`[${size}] ${hash}: ${hit}`);
      }
      // Every Settings page, and a Bot's chat with its details.
      for (const id of await page.evaluate(() => MB._tabs.map((x) => x.id))) {
        await page.evaluate((i) => MB.openSettings(i), id); await H.sleep(700);
        for (const hit of await scan(page)) found.push(`[${size}] settings/${id}: ${hit}`);
      }
      await page.evaluate(() => MB.openBot(MB.bots()[0].id)); await H.sleep(900);
      for (const hit of await scan(page)) found.push(`[${size}] a Bot's chat: ${hit}`);
      await page.close().catch(() => {});
    }
    if (found.length) throw new Error(`English left on screen:\n  ${[...new Set(found)].slice(0, 40).join("\n  ")}`);

    // What a Bot or a person wrote is never translated; text added in a microtask after another change still is; numbers survive.
    {
      const page = await inLang(newPage, "laptop", "es");
      await H.openApp(page);
      await H.sleep(800);
      const r = await page.evaluate(async () => {
        const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
        const host = document.createElement("div");
        host.innerHTML = '<div class="msg-row bot"><div class="bubble"><p>Done. Settings. Review of Q3 budget</p><ul><li>Research</li></ul></div></div><div class="mem-text">Owner of a coaching business</div><div class="bubble question ask"><h4>Delete Research?</h4><button class="option"><span class="o-text">Settings</span></button></div><span class="preview ch-last"><span translate="no">Message 29. Review before</span></span><span class="hd-answer">Keep it short</span>';
        document.body.appendChild(host);
        const a = document.createElement("div"); a.textContent = "Settings"; document.body.appendChild(a);
        let b;
        Promise.resolve().then(() => { b = document.createElement("div"); b.textContent = "Library"; document.body.appendChild(b); });
        await wait(300);
        const out = { ask: host.querySelector(".ask").textContent, last: host.querySelector(".ch-last").textContent, hd: host.querySelector(".hd-answer").textContent, bubble: host.querySelector(".bubble").textContent, mem: host.querySelector(".mem-text").textContent, a: a.textContent, b: b.textContent, n: MBI18N.tr("Show earlier messages (12)") };
        host.remove(); a.remove(); b.remove();
        return out;
      });
      if (r.bubble !== "Done. Settings. Review of Q3 budgetResearch") throw new Error(`A Bot's message was changed: ${JSON.stringify(r.bubble)}`);
      if (r.ask !== "Delete Research?Settings" || r.last !== "Message 29. Review before" || r.hd !== "Keep it short") throw new Error(`A Bot's question, a chat line or an answer was changed: ${JSON.stringify([r.ask, r.last, r.hd])}`);
      if (r.mem !== "Owner of a coaching business") throw new Error(`A memory was changed: ${JSON.stringify(r.mem)}`);
      if (r.a !== "Configuración" || r.b !== "Biblioteca") throw new Error(`New text was missed: ${JSON.stringify([r.a, r.b])}`);
      if (!/12/.test(r.n) || /English|\(\)/.test(r.n)) throw new Error(`A number was lost: ${r.n}`);
      await page.close().catch(() => {});
    }

    // Our words next to a Bot's or a person's: ours is Spanish, theirs stays as written.
    {
      const page = await inLang(newPage, "laptop", "es");
      await H.openApp(page);
      await H.sleep(800);
      const r = await page.evaluate(async () => {
        const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
        const host = document.createElement("div");
        const bot = MB.bots()[0];
        const q = { id: 9001, waitingId: 9001, kind: "question", title: "Delete Research?", options: ["Settings", "Keep it short"], answerable: true, botId: bot.id, bot: bot.name, detail: "Notes for Today", messageId: null };
        let card = "";
        try { card = MB.card(q, { size: "card", key: 9001, bot, name: bot.name, i: 1, body: undefined }); } catch (e) { card = `<div>${e.message}</div>`; }
        host.innerHTML = [
          `<div class="work-row"><span class="wsay">Working…</span><span class="wsay"><span translate="no">Working on Q3</span>…</span></div>`,
          `<span class="preview ch-last" id="t-last">${MB.t("You: {0}", MB.u("Notes"))}</span>`,
          `<div id="t-md">${MB.md("| Today | Notes |\n|---|---|\n| Settings | Library |")}</div>`,
          `<div id="t-card">${card}</div>`,
          `<article class="rv-doc md mbf-pv-doc" translate="no" id="t-doc">${MB.review?.mdPage ? MB.review.mdPage("# Notes\n\n- Research\n- Settings\n\n| Today | Library |\n|---|---|\n| Notes | Settings |") : "<p>Notes</p>"}</article>`,
          `<div class="brain-row"><span class="grow">${MB.u("Research")}</span></div><div class="brain-text" translate="no"><p>Settings</p></div>`,
        ].join("");
        document.body.appendChild(host);
        await wait(300);
        const out = {
          wsay: [...host.querySelectorAll(".wsay")].map((x) => x.textContent),
          last: host.querySelector("#t-last").textContent,
          md: [...host.querySelectorAll("#t-md td, #t-md th")].map((x) => x.textContent),
          opts: [...host.querySelectorAll("#t-card .option, #t-card [data-answer]")].map((x) => x.textContent.replace(/\s+/g, " ").trim()),
          detail: host.querySelector("#t-card .wt-d")?.textContent || "",
          doc: host.querySelector("#t-doc").textContent.replace(/\s+/g, " ").trim(),
          brain: host.querySelector(".brain-row").textContent + "|" + host.querySelector(".brain-text").textContent,
        };
        host.remove();
        return out;
      });
      if (r.wsay[0] !== "Trabajando…" || r.wsay[1] !== "Working on Q3…") throw new Error(`The working line: ${JSON.stringify(r.wsay)}`);
      if (r.last !== "Tú: Notes") throw new Error(`The chat list should read "Tú: Notes": ${JSON.stringify(r.last)}`);
      if (r.md.join("|") !== "Today|Notes|Settings|Library") throw new Error(`A table was changed: ${JSON.stringify(r.md)}`);
      if (r.opts.length && !(r.opts.some((x) => /^.*Settings$/.test(x)) && r.opts.some((x) => /Keep it short/.test(x)))) throw new Error(`A Bot's option was changed: ${JSON.stringify(r.opts)}`);
      if (r.detail && r.detail !== "Notes for Today") throw new Error(`A card's note was changed: ${JSON.stringify(r.detail)}`);
      if (/Investigación|Configuración|Hoy|Biblioteca|Notas/.test(r.doc) || !/Research/.test(r.doc)) throw new Error(`A file preview was changed: ${r.doc}`);
      if (r.brain !== "Research|Settings") throw new Error(`A note line was changed: ${r.brain}`);
      await page.close().catch(() => {});
    }

    // A real working Bot: our status words are Spanish.
    {
      const page = await inLang(newPage, "laptop", "es");
      await H.openApp(page);
      await H.sleep(600);
      const id = await page.evaluate(() => MB.bots()[0].id);
      await H.sendViaApi(id, "!slow 10");
      await page.evaluate((i) => MB.openBot(i), id);
      await H.waitFor(async () => (await page.evaluate(() => !!document.querySelector(".work-row .wsay"))), { what: "the working line" });
      const say = await page.evaluate(() => document.querySelector(".work-row .wsay").textContent);
      if (/^Working/.test(say)) throw new Error(`The working line is English: ${say}`);
      await page.close().catch(() => {});
    }

    // Notes with real data: the buttons around a note are Spanish, the note is left as written.
    {
      const bot = await H.botByName("Do-it-all");
      const r = H.botctl(bot.id, "note", "append", "Bots/Do-it-all/Topics/Research", "# Research\n\nSettings and Today stay as written.");
      if (r.code !== 0) throw new Error(`could not make a note: ${r.out}`);
      const page = await inLang(newPage, "laptop", "es");
      await H.openApp(page, "view=notes");
      await page.waitForSelector(".brain-row", { timeout: 20000 });
      await page.locator(".brain-row", { hasText: "Research" }).first().click(); // not the first row: earlier suites leave their own notes on top
      await page.waitForSelector(".brain-back", { timeout: 10000 });
      await H.sleep(500);
      const back = await page.evaluate(() => document.querySelector(".brain-back").textContent.trim());
      if (back !== "Volver a las notas") throw new Error(`The Notes button should be Spanish: ${back}`);
      const txt = await page.evaluate(() => document.querySelector(".brain-text").textContent);
      if (!/Settings and Today stay as written/.test(txt)) throw new Error(`A note was changed: ${txt}`);
      await page.close().catch(() => {});
    }

    // The switch: Settings > You > Language. English again, kept on this device, and the server is told.
    const page = await inLang(newPage, "laptop", "es");
    await H.openApp(page, "view=settings");
    await page.waitForSelector("#st-lang", { timeout: 20000 });
    await page.selectOption("#st-lang", "en");
    await page.waitForFunction(() => document.documentElement.lang === "en", null, { timeout: 15000 });
    if ((await page.evaluate(() => localStorage.getItem("mb-lang"))) !== "en") throw new Error("the choice should be kept on this device");
    await H.waitFor(async () => (await H.api("GET", "/api/settings")).body.ui_lang === "en", { what: "the server to hear English" });
    await page.evaluate(() => { localStorage.setItem("mb-lang", "es"); });
    await page.reload();
    await H.sleep(500);
    if ((await page.evaluate(() => MB.lang)) !== "es") throw new Error("a stored es should win over the browser");
    await page.close().catch(() => {});
  });

  t("spanish", "with no language chosen the app stays English, even in a Spanish browser, and writes nothing to the server", async ({ newPage }) => {
    const before = (await H.api("GET", "/api/settings")).body.ui_lang || "";
    const page = await newPage("laptop", { locale: "es-MX" });
    await page.addInitScript(() => { try { localStorage.removeItem("mb-lang"); } catch {} });
    await H.openApp(page, "view=settings");
    await H.sleep(800);
    if ((await page.evaluate(() => MB.lang)) !== "en" || (await page.evaluate(() => document.documentElement.lang)) !== "en") throw new Error("nothing chosen should be English");
    await H.waitFor(async () => (await page.evaluate(() => !!document.querySelector("#st-lang"))), { what: "the language picker" }).catch(() => {});
    if (await page.evaluate(() => !!document.querySelector("#st-lang"))) {
      const opts = await page.evaluate(() => [...document.querySelectorAll("#st-lang option")].map((o) => `${o.value}:${o.selected}`).join(","));
      if (opts !== "auto:false,en:true,es:false") throw new Error(`Language choices: ${opts}`);
    }
    await page.evaluate(() => MBI18N.sync());
    await H.sleep(500);
    if (((await H.api("GET", "/api/settings")).body.ui_lang || "") !== before) throw new Error("the implicit English must not be written to the server");
    await page.close().catch(() => {});
  });

  t("spanish", "in English the word layer changes nothing: the page is byte-identical with and without i18n.js", async ({ newPage }) => {
    // Without the word layer: the same API, doing nothing.
    const STUB = String.raw`window.MBI18N={lang:"en",pref:"en",browser:function(){return "en"},add:function(){},tr:function(x){return x},walk:function(){},ready:function(){},set:function(){},sync:function(){return Promise.resolve()},locale:"en-US",t:function(en){var v=[].slice.call(arguments,1);return String(en).replace(/\{(\d+)\}/g,function(_,i){return v[+i]==null?"":v[+i]})}};`; // String.raw: in a plain quoted string the backslashes of the {0} pattern were dropped, so the stub never filled a hole and any page with one (a "Review needed: {0}" line) differed
    const grab = async (stub) => {
      const page = await newPage("laptop", { locale: "es-MX" });
      await page.addInitScript(() => { try { localStorage.setItem("mb-lang", "en"); localStorage.setItem("mb-text-size", "mockup"); } catch {} });
      if (stub) await page.route(/\/i18n\.js(\?.*)?$/, (r) => r.fulfill({ contentType: "application/javascript", body: STUB }));
      await H.openApp(page, "view=more");
      await H.sleep(1500);
      const snap = () => page.evaluate(() => document.body.innerHTML.replace(/\s+/g, " ").replace(/\b(fb)\d+\b/g, "$1#").replace(/data-since="\d+"/g, "data-since=#").replace(/>\d+:\d\d</g, ">#<").replace(/\bs-(working|done|idle)\b/g, "s-#").replace(/\b(wall-box) more\b/g, "$1").replace(/ has-need\b/g, "").replace(/(aria-label="Show the menu)[^"]*"/g, "$1\"")); // a Bot's live state (working, just done, idle) moves on its own between the two draws // clock ids and live timers differ on every draw, whatever the language
      let html = await snap(); // a Bot that is busy right now moves on by itself: wait until the page holds still, so both draws start from the same state
      for (let k = 0, same = 0; k < 40 && same < 3; k++) { await H.sleep(1000); const h2 = await snap(); same = h2 === html ? same + 1 : 0; html = h2; }
      const dialogs = await page.evaluate(() => [alert, confirm, prompt].map((f) => /\[native code\]/.test(Function.prototype.toString.call(f))).join());
      await page.close().catch(() => {});
      return { html, dialogs };
    };
    await grab(false); // a first look lets the Bots that were busy at start-up finish, so the two draws below see the same settled page
    await H.sleep(5000);
    const a = await grab(false), b = await grab(true);
    if (a.html !== b.html) {
      let i = 0; while (i < a.html.length && a.html[i] === b.html[i]) i++;
      throw new Error(`English page differs with i18n.js at ${i}: ${JSON.stringify(a.html.slice(i - 60, i + 80))} vs ${JSON.stringify(b.html.slice(i - 60, i + 80))}`);
    }
    if (a.dialogs !== "true,true,true") throw new Error(`alert/confirm/prompt were wrapped in English: ${a.dialogs}`);
  });

  t("spanish", "the server's fixed card text is translated from its shape; a Bot's words never are", async ({ newPage }) => {
    const page = await inLang(newPage, "laptop", "es");
    await H.openApp(page);
    await H.sleep(600);
    const r = await page.evaluate(() => {
      const plain = (h) => (h == null ? null : h.replace(/<[^>]+>/g, ""));
      return {
        limit: plain(MB.serverTitle("Codex usage limit reached")),
        spend: plain(MB.serverTitle("Spending is at 80% of your monthly limit")),
        disk: plain(MB.serverTitle("Disk space is low")),
        cap: plain(MB.serverText("Bot cap: $4.10 of $5.00 this month, at API prices. Its work waits; nothing failed. Raise the cap to $8.00 to carry on now, or keep it paused until next month.")),
        opt: plain(MB.serverText("Raise the cap to $8.00")),
        jobs: plain(MB.serverText("3 jobs start again at 4:30 PM, one at a time. Hold them to start them yourself.")),
        bot: MB.serverText("Raise the cap to carry on"),
        botTitle: plain(MB.serverTitle("Disk space is low for my laptop")),
      };
    });
    const bad = [];
    if (r.limit !== "Se alcanzó el límite de uso de Codex") bad.push(["limit", r.limit]);
    if (!/^Tu gasto ya va en 80%/.test(r.spend)) bad.push(["spend", r.spend]);
    if (r.disk !== "Queda poco espacio en el disco") bad.push(["disk", r.disk]);
    if (!/^Tope del Bot: \$4\.10 de \$5\.00/.test(r.cap) || !/\$8\.00/.test(r.cap)) bad.push(["cap", r.cap]);
    if (r.opt !== "Subir el tope a $8.00") bad.push(["opt", r.opt]);
    if (!/^3 trabajos se reanudan a las 4:30 PM/.test(r.jobs)) bad.push(["jobs", r.jobs]);
    if (r.bot !== null || r.botTitle !== "Disk space is low for my laptop") bad.push(["bot", [r.bot, r.botTitle]]);
    if (bad.length) throw new Error(`Server text: ${JSON.stringify(bad)}`);
    await page.close().catch(() => {});
  });

  t("spanish", "only the owner sets the language the Bots are told", async () => {
    const asBot = { noAuth: true, headers: { Authorization: `Bearer ${H.BOT_TOKEN}` } };
    const r = await H.api("PUT", "/api/settings", { ui_lang: "es" }, asBot);
    if (r.status < 400) throw new Error(`A Bot changed ui_lang: ${r.status}`);
    const ok = await H.api("PUT", "/api/settings", { ui_lang: "es" });
    if (!ok.ok || ok.body.ui_lang !== "es") throw new Error("the owner could not set ui_lang");
  });
};
