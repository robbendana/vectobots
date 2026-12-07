// The brain's three extras: Undo for dreams, archive notes by score, import from Notion. API rules and the screens.
// The Undo checks need a fake model: run `node scripts/fake-model.js 3254` and start the checks with MB_DREAM_URL=http://127.0.0.1:3254
// (the dev server reads it). Without it those checks say so and skip; dreaming itself stays off.
const fs = require("fs"), path = require("path"), os = require("os");

module.exports = (t, H) => {
  const stamp = Date.now().toString(36);
  // The data folder of THE server under test (other servers may run on this machine): found through the process listening on our port.
  const dataDir = () => {
    for (const pid of fs.readdirSync("/proc").filter((d) => /^\d+$/.test(d))) {
      try {
        const env = fs.readFileSync(`/proc/${pid}/environ`, "utf8").split("\0");
        if (env.includes(`PORT=${H.PORT}`) && env.some((e) => e.startsWith("DATA_DIR="))) return env.find((e) => e.startsWith("DATA_DIR=")).slice(9);
      } catch { /* not ours to read */ }
    }
    return null;
  };
  const vault = () => { const d = dataDir(); if (!d) H.skip("not a local dev server: nothing to write into"); return path.join(d, "vault"); };
  const old = (days) => new Date(Date.now() - days * 86400000).toISOString();
  const writeNote = (rel, text, days) => {
    const f = path.join(vault(), rel);
    fs.mkdirSync(path.dirname(f), { recursive: true });
    fs.writeFileSync(f, `---\nid: e2e${stamp}\nbot: Test\nscope: shared\nkind: note\ncreated: ${old(days)}\nupdated: ${old(days)}\n---\n# ${path.basename(rel, ".md")}\n\n${text}\n`);
    return f;
  };
  const sizes = ["mockup", "large", "larger"];
  const setSize = (page, ts) => page.context().addInitScript((v) => { try { localStorage.setItem("mb-text-size", v); localStorage.setItem("mb-motion", "calm"); } catch {} }, ts);
  const fits = (page, sel) => page.evaluate((s) => { const d = document.documentElement; return { x: d.scrollWidth > d.clientWidth + 1, small: [...document.querySelectorAll(s)].filter((e) => { const r = e.getBoundingClientRect(); return r.height > 0 && r.height < (e.matches(".mb-btn") ? 30 : 40); }).length }; }, sel);

  // ---- a small zip writer (stored files) for the import checks
  const crcTable = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc32 = (b) => { let c = 0xFFFFFFFF; for (const x of b) c = crcTable[(c ^ x) & 0xFF] ^ (c >>> 8); return (c ^ 0xFFFFFFFF) >>> 0; };
  function zip(files) {
    const out = [], cd = []; let off = 0;
    for (const [name, text] of files) {
      const nb = Buffer.from(name), data = Buffer.from(text), crc = crc32(data);
      const h = Buffer.alloc(30); h.writeUInt32LE(0x04034b50, 0); h.writeUInt16LE(20, 4); h.writeUInt16LE(0x0800, 6); h.writeUInt32LE(crc, 14); h.writeUInt32LE(data.length, 18); h.writeUInt32LE(data.length, 22); h.writeUInt16LE(nb.length, 26);
      out.push(h, nb, data);
      const c = Buffer.alloc(46); c.writeUInt32LE(0x02014b50, 0); c.writeUInt16LE(20, 4); c.writeUInt16LE(20, 6); c.writeUInt16LE(0x0800, 8); c.writeUInt32LE(crc, 16); c.writeUInt32LE(data.length, 20); c.writeUInt32LE(data.length, 24); c.writeUInt16LE(nb.length, 28); c.writeUInt32LE(off, 42);
      cd.push(c, nb);
      off += 30 + nb.length + data.length;
    }
    const cdBuf = Buffer.concat(cd), end = Buffer.alloc(22);
    end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(files.length, 8); end.writeUInt16LE(files.length, 10); end.writeUInt32LE(cdBuf.length, 12); end.writeUInt32LE(off, 16);
    return Buffer.concat([...out, cdBuf, end]);
  }
  const ID = "0123456789abcdef0123456789abcdef", ID2 = "fedcba9876543210fedcba9876543210";
  const exportZip = (tag) => zip([
    [`Notion ${tag} ${ID}.md`, `# Notion ${tag}\n\nAll the pages for ${tag} live under this one.\n`],
    [`Notion ${tag} ${ID}/Launch plan ${ID2}.md`, `# Launch plan\n\nThe founding price is ninety nine dollars. See [Pricing](Launch%20plan%20${ID2}/Pricing%20${ID}.md).\n\n![shot](Launch%20plan/shot.png)\n`],
    [`Notion ${tag} ${ID}/Launch plan ${ID2}/Pricing ${ID}.md`, "# Pricing\n\nNinety nine dollars for the first fifty buyers, decided on Friday.\n"],
    [`Notion ${tag} ${ID}/Launch plan ${ID2}/shot.png`, "PNG"],
    [`Notion ${tag} ${ID}/Ideas ${ID2}/Podcast ${ID}.md`, "# Podcast\n\nA weekly podcast about coaching for people who change careers.\n"],
    [`Notion ${tag} ${ID}/Ideas ${ID2}/Workshop ${ID}.md`, "# Workshop\n\nA two day workshop for teams who want better feedback habits.\n"],
  ]);
  const upload = async (qs, name, buf) => {
    const res = await fetch(`${H.BASE}/api/vault/import/notion${qs}`, { method: "POST", headers: { Authorization: "Basic " + Buffer.from("x:dev").toString("base64"), "X-Filename": encodeURIComponent(name), "Content-Type": "application/octet-stream" }, body: buf });
    const text = await res.text(); let body = text; try { body = JSON.parse(text); } catch {}
    return { status: res.status, ok: res.ok, body };
  };

  // ---------------------------------------------------------------- archive by score

  t("brain-tools", "old unused notes are suggested, nothing moves until accepted, moved notes can be restored", async () => {
    const a = writeNote(`Projects/Old${stamp}/Workshop.md`, "An old plan about a workshop that nobody has used for many months and months.", 200);
    const b = writeNote(`Projects/Old${stamp}/Podcast.md`, "An old idea about a podcast that nobody has used for many months and months.", 200);
    const fresh = writeNote(`Projects/Old${stamp}/Fresh.md`, "A note written today that is certainly still in use by somebody here.", 1);
    const s0 = (await H.api("GET", "/api/vault/archive/suggestions")).body.notes.map((n) => n.path);
    for (const p of [`Projects/Old${stamp}/Workshop.md`, `Projects/Old${stamp}/Podcast.md`]) if (!s0.includes(p)) throw new Error(`${p} should be suggested: ${s0}`);
    if (s0.includes(`Projects/Old${stamp}/Fresh.md`)) throw new Error("a fresh note was suggested");
    if (!fs.existsSync(a) || !fs.existsSync(b)) throw new Error("suggesting moved a note");
    // Keep one: it is not suggested again.
    const kept = await H.api("POST", "/api/vault/archive/keep", { paths: [`Projects/Old${stamp}/Podcast.md`] });
    if (!kept.ok) throw new Error("keep failed");
    const s1 = (await H.api("GET", "/api/vault/archive/suggestions")).body.notes.map((n) => n.path);
    if (s1.includes(`Projects/Old${stamp}/Podcast.md`)) throw new Error("a kept note came back");
    const r = await H.api("POST", "/api/vault/archive", { paths: [`Projects/Old${stamp}/Workshop.md`] });
    if (r.body.moved !== 1) throw new Error(`move failed: ${JSON.stringify(r.body)}`);
    if (fs.existsSync(a)) throw new Error("the note is still in its old place");
    const arch = path.join(vault(), "Archive", `Projects/Old${stamp}/Workshop.md`);
    if (!fs.existsSync(arch) || !fs.readFileSync(arch, "utf8").includes("nobody has used")) throw new Error("the text is not kept in the Archive");
    if (!(await H.api("GET", "/api/vault/archived")).body.notes.some((n) => n.from === `Projects/Old${stamp}/Workshop.md`)) throw new Error("the Archive list misses it");
    // A note in its old place blocks the restore; nothing is overwritten.
    fs.writeFileSync(a, "SOMETHING ELSE");
    const no = await H.api("POST", "/api/vault/restore", { path: `Archive/Projects/Old${stamp}/Workshop.md` });
    if (no.ok || fs.readFileSync(a, "utf8") !== "SOMETHING ELSE") throw new Error("a restore overwrote or did not refuse");
    fs.unlinkSync(a);
    const ok = await H.api("POST", "/api/vault/restore", { path: `Archive/Projects/Old${stamp}/Workshop.md` });
    if (!ok.ok || !fs.existsSync(a) || fs.existsSync(arch)) throw new Error(`restore failed: ${JSON.stringify(ok.body)}`);
    // A Bot cannot use the owner's tools.
    const asBot = await H.api("POST", "/api/vault/archive", { paths: ["Projects/x.md"] }, { headers: { Authorization: "Bearer dev-bot-token-0123456789" }, noAuth: true });
    if (asBot.status !== 403) throw new Error(`a Bot's archive should be 403, got ${asBot.status}`);
    fs.unlinkSync(a); fs.unlinkSync(b); fs.unlinkSync(fresh);
  });

  for (const size of ["phone", "laptop"]) {
    t("brain-tools", `${size}: the Archive page fits at every text size and its buttons are big enough`, { slow: true }, async (ctx) => {
      writeNote(`Projects/Shelf${stamp}/Old one.md`, "An old plan nobody has used for many months and months and months, with a longlongword" + "x".repeat(50), 200);
      writeNote(`Projects/Shelf${stamp}/Old two.md`, "Another old plan nobody has used for many months and months and months here.", 150);
      for (const ts of sizes) {
        const page = await ctx.newPage(size);
        await setSize(page, ts);
        await H.openApp(page, "view=notes");
        await page.locator(".brain-suggest").waitFor({ timeout: 20000 });
        let r = await fits(page, ".brain-suggest .mb-btn, .brain-tucked .brain-row, .brain-acts .mb-btn");
        if (r.x || r.small) throw new Error(`${size}/${ts}: the Notes page overflows or has small targets ${JSON.stringify(r)}`);
        { const rule = await H.buttonRule(page, ".brain-suggest .mb-btn"); // a button keeps the standard height; the 44 px tap area is unseen
          if (rule.h > rule.std + 14 || rule.h < rule.std - 1) throw new Error(`${size}/${ts}: the suggestion button is ${rule.h} px tall, the standard is ${rule.std}`);
          if (rule.phone && !(rule.hitBelow && rule.hitAbove)) throw new Error(`${size}/${ts}: the suggestion button's tap area does not reach 44 px`); }
        await H.shot(page, `archive-notes-${ts}`);
        await page.locator(".brain-suggest .mb-btn").click();
        await page.locator(".brain-pick").first().waitFor({ timeout: 10000 });
        await page.locator("[data-act=arch-all]").click();
        r = await fits(page, ".brain-pick, .brain-note .mb-btn, .brain-back");
        if (r.x || r.small) throw new Error(`${size}/${ts}: the Archive page overflows or has small targets ${JSON.stringify(r)}`);
        await H.shot(page, `archive-suggest-${ts}`);
      }
      // Accept on the screen, then restore one from the list.
      const page = await ctx.newPage(size);
      await H.openApp(page, "view=notes");
      await page.locator(".brain-suggest .mb-btn").click();
      await page.locator("[data-act=arch-all]").click();
      await page.locator("[data-act=arch-go]").click();
      await page.locator(".brain-open", { hasText: "Old one" }).waitFor({ timeout: 15000 });
      await H.shot(page, "archive-list-mockup");
      await page.locator("[data-act=restore]").first().click();
      await page.waitForFunction(() => document.querySelectorAll("[data-act=restore]").length === 1, null, { timeout: 15000 });
      for (const f of ["Old one", "Old two"]) { for (const base of [path.join(vault(), "Projects", `Shelf${stamp}`), path.join(vault(), "Archive", "Projects", `Shelf${stamp}`)]) fs.rmSync(path.join(base, f + ".md"), { force: true }); }
    });
  }

  // ---------------------------------------------------------------- Notion import

  t("brain-tools", "a Notion export is imported with clean names, folders kept, images skipped, and nothing overwritten", async () => {
    const tag = `T${stamp}`;
    const z = exportZip(tag);
    const look = await upload("?dry=1", "export.zip", z);
    if (!look.ok || look.body.pages !== 5 || look.body.images !== 1) throw new Error(`first look wrong: ${JSON.stringify(look.body)}`);
    if (fs.existsSync(path.join(vault(), "Areas", "Notion", `Notion ${tag}.md`))) throw new Error("a first look wrote a note");
    const done = await upload("", "export.zip", z);
    if (!done.ok || done.body.pages !== 5) throw new Error(`import wrong: ${JSON.stringify(done.body)}`);
    const dir = path.join(vault(), "Areas", "Notion");
    const plan = fs.readFileSync(path.join(dir, `Notion ${tag}`, "Launch plan.md"), "utf8");
    if (!/\[\[Areas\/Notion\/Notion T[a-z0-9]+\/Launch plan\/Pricing\]\]/.test(plan) || /shot\.png/.test(plan) || !/Images are not imported/.test(plan)) throw new Error(`the page was not converted: ${plan}`);
    if (!fs.existsSync(path.join(dir, `Notion ${tag}`, "Ideas", "Podcast.md"))) throw new Error("the folder structure was not kept");
    if (fs.readdirSync(path.join(dir, `Notion ${tag}`)).some((n) => /[0-9a-f]{32}/.test(n))) throw new Error("a Notion id is still in a name");
    // The same file again adds nothing; a note that exists is never changed.
    fs.writeFileSync(path.join(dir, `Notion ${tag}`, "Ideas", "Podcast.md"), "MY OWN TEXT");
    const again = await upload("", "export.zip", z);
    if (again.body.pages !== 1 || again.body.alreadyThere !== 4) throw new Error(`a second import should add only the changed page as a copy: ${JSON.stringify(again.body)}`);
    if (fs.readFileSync(path.join(dir, `Notion ${tag}`, "Ideas", "Podcast.md"), "utf8") !== "MY OWN TEXT") throw new Error("an existing note was overwritten");
    if (!fs.existsSync(path.join(dir, `Notion ${tag}`, "Ideas", "Podcast (2).md"))) throw new Error("the different page was not kept as (2)");
    if ((await upload("", "bad.zip", Buffer.from("this is not a zip file, only words, long enough to look like one"))).status !== 400) throw new Error("a bad file should be refused plainly");
    const hist = (await H.api("GET", "/api/vault/import/history")).body.imports;
    if (!hist.length || hist[0].result.pages !== 1) throw new Error("the history is missing");
  });

  for (const size of ["phone", "laptop"]) {
    t("brain-tools", `${size}: the Import page, its picture and the result fit at every text size`, { slow: true }, async (ctx) => {
      for (const ts of sizes) {
        const page = await ctx.newPage(size);
        await setSize(page, ts);
        await H.openApp(page, "view=notes");
        await page.locator(".brain-tucked").waitFor({ timeout: 20000 });
        await page.locator('[data-page="import"]').first().click();
        await page.locator("[data-act=imp-pick]").waitFor({ timeout: 10000 });
        let r = await fits(page, ".brain-note .mb-btn, .brain-check");
        if (r.x || r.small) throw new Error(`${size}/${ts}: the Import page overflows or has small targets ${JSON.stringify(r)}`);
        await H.shot(page, `import-start-${ts}`);
        const tag = `P${ts}${size}${stamp}`;
        const f = path.join(os.tmpdir(), `notion-${tag}.zip`);
        fs.writeFileSync(f, exportZip(tag));
        await page.setInputFiles("#brain-file", f);
        await page.locator("[data-act=imp-go]").waitFor({ timeout: 20000 });
        r = await fits(page, ".brain-note .mb-btn");
        if (r.x || r.small) throw new Error(`${size}/${ts}: the first look overflows or has small targets ${JSON.stringify(r)}`);
        await H.shot(page, `import-look-${ts}`);
        await page.locator("[data-act=imp-go]").click();
        await page.locator(".brain-note > .brain-pic").waitFor({ timeout: 30000 });
        await page.locator("[data-act=imp-again]").waitFor({ timeout: 30000 });
        r = await fits(page, ".brain-note .mb-btn");
        if (r.x || r.small) throw new Error(`${size}/${ts}: the result overflows or has small targets ${JSON.stringify(r)}`);
        await H.shot(page, `import-done-${ts}`);
        // "Let my Bots use these notes" must not stay ticked after Import another or after Cancel.
        const f2 = path.join(os.tmpdir(), `notion-${tag}-b.zip`), f3 = path.join(os.tmpdir(), `notion-${tag}-c.zip`);
        fs.writeFileSync(f2, exportZip(`${tag}b`)); fs.writeFileSync(f3, exportZip(`${tag}c`));
        await page.locator("[data-act=imp-again]").click();
        await page.setInputFiles("#brain-file", f2);
        await page.locator("[data-imp=bots]").waitFor({ timeout: 20000 });
        if (await page.locator("[data-imp=bots]").isChecked()) throw new Error(`${size}/${ts}: the Bots box stayed ticked after Import another`);
        await page.locator("[data-imp=bots]").check();
        await page.locator("[data-act=imp-cancel]").click();
        await page.setInputFiles("#brain-file", f3);
        await page.locator("[data-imp=bots]").waitFor({ timeout: 20000 });
        if (await page.locator("[data-imp=bots]").isChecked()) throw new Error(`${size}/${ts}: the Bots box stayed ticked after Cancel`);
        for (const x of [f, f2, f3]) fs.unlinkSync(x);
      }
    });
  }

  // ---------------------------------------------------------------- Undo for dreams

  t("brain-tools", "a dream's morning note and Today card have Undo, and one tap puts the earlier state back", async (ctx) => {
    if (!process.env.MB_DREAM_URL) H.skip("needs the fake model: node scripts/fake-model.js 3254 and MB_DREAM_URL=http://127.0.0.1:3254");
    if ((await H.api("GET", "/api/dream")).body.on) throw new Error("dreaming must stay off");
    const bot = await H.botByName("Do-it-all");
    H.botctl(bot.id, "note", "append", `Projects/Dream${stamp}/Pricing`, "The founding price is ninety nine dollars a year for the first fifty buyers, decided on Friday.");
    H.botctl(bot.id, "note", "append", `Projects/Dream${stamp}/Plan`, "The launch is planned for March, after the build in public starts on Monday.");
    const run = async () => { await H.api("POST", "/api/dream/run"); return H.waitFor(async () => { const d = (await H.api("GET", "/api/dream")).body; return !d.running && d.last?.outcome ? d : null; }, { what: "the dream to finish", timeout: 60000 }); };
    const d1 = await run();
    if (d1.last.outcome !== "done" || !d1.undo) throw new Error(`the dream did not finish with Undo ready: ${JSON.stringify(d1.last)}`);
    const note = path.join(vault(), d1.last.path);
    const text1 = fs.readFileSync(note, "utf8");
    const phone = await ctx.newPage("phone");
    await H.openApp(phone, "view=waiting");
    await phone.locator(".fd-dream").waitFor({ timeout: 20000 });
    if ((await phone.locator('.fd-dream [data-fd="dream-undo"]').count()) !== 1) throw new Error("the Today card has no Undo");
    // A button, not a row: the standard height, and a 44 px tap area through an unseen ::after.
    for (const sel of ['.fd-dream [data-fd="dream-undo"]', ".fd-dream .fd-btns .mb-btn"]) {
      const rule = await H.buttonRule(phone, sel);
      if (rule.missing) throw new Error(`no ${sel} on the dream card`);
      if (Math.abs(rule.h - rule.std) > 1 && rule.h < rule.std) throw new Error(`a dream button is ${rule.h} px tall, the standard is ${rule.std}`);
      if (rule.h > rule.std + 14) throw new Error(`a dream button grew to ${rule.h} px (standard ${rule.std})`);
      if (rule.phone && !(rule.hitBelow && rule.hitAbove)) throw new Error("a dream button's tap area does not reach 44 px");
    }
    await H.shot(phone, "dream-today-undo");
    // A second dream the same night rewrites the note; Undo brings the first one back.
    const d2 = await run();
    const text2 = fs.readFileSync(note, "utf8");
    if (text2 === text1) throw new Error("the second dream did not change the note");
    await phone.evaluate((p) => MB.notes.open(p), d2.last.path);
    await phone.locator('[data-act="undo-dream"]').waitFor({ timeout: 15000 });
    await H.shot(phone, "dream-note-undo");
    await phone.locator('[data-act="undo-dream"]').click();
    await H.waitFor(async () => fs.readFileSync(note, "utf8") === text1, { what: "the earlier text to come back" });
    // Undo the first one too: the note moves to the Archive and the card goes.
    const u = await H.api("POST", "/api/dream/undo", {});
    if (!u.ok) throw new Error(`second undo failed: ${JSON.stringify(u.body)}`);
    if (fs.existsSync(note) || !fs.existsSync(path.join(vault(), "Archive", d1.last.path))) throw new Error("the first dream's note should move to the Archive, not vanish");
    if ((await H.api("POST", "/api/dream/undo", {})).ok) throw new Error("there is nothing left to undo");
    if ((await H.api("GET", "/api/dream")).body.on) throw new Error("dreaming must stay off");
  });
};
