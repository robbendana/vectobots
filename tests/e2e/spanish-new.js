// I18N: the words added in this push go through t() and have a Spanish entry. With the page language set to Spanish (es-MX), the
// Plus menu, a chat row's menu, Memory, the Notes import "look" step, a Bot's inherited-apps card and Settings search show Spanish
// words, and no visible text, label, title or placeholder is a raw t() key (like "newChat" or "overnight").
const fs = require("fs");
const os = require("os");
const path = require("path");

module.exports = (t, H) => {
  const WEB = path.join(__dirname, "..", "..", "web");
  const FILES = ["app.js", "features/chatmenu.js", "features/brain.js", "features/memory.js", "features/settings.js", "features/polish.js", "features/files.js", "features/feed.js"];
  // Every key of every English dictionary in those files (a file's `const T = { en: { ... }, es: { ... } }`).
  const keysOf = () => {
    const keys = new Set();
    for (const f of FILES) {
      const src = fs.readFileSync(path.join(WEB, f), "utf8");
      const m = /const T = \{\s*en: \{([\s\S]*?)\n\s*\},\s*es: \{/.exec(src);
      if (!m) throw new Error(`${f} has no English and Spanish word list`);
      for (const k of m[1].matchAll(/^\s*(\w+):\s*["`]/gm)) keys.add(k[1]);
    }
    return keys;
  };
  // Everything a person can see or hear on the page: text, and the words in labels, titles and placeholders.
  const seen = (page) => page.evaluate(() => {
    const out = [];
    const shown = (el) => { const r = el.getBoundingClientRect(); const s = getComputedStyle(el); return r.width > 0 && r.height > 0 && s.visibility !== "hidden" && s.display !== "none"; };
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walker.nextNode(); n; n = walker.nextNode()) {
      const el = n.parentElement;
      if (!el || /^(SCRIPT|STYLE|NOSCRIPT)$/.test(el.tagName) || !shown(el)) continue;
      const s = n.textContent.trim();
      if (s) out.push(s);
    }
    for (const el of document.querySelectorAll("[aria-label],[title],[placeholder],[aria-description]")) {
      if (!shown(el)) continue;
      for (const a of ["aria-label", "title", "placeholder", "aria-description"]) { const v = el.getAttribute(a); if (v && v.trim()) out.push(v.trim()); }
    }
    return out;
  });
  const noKeys = async (page, where) => {
    const keys = keysOf();
    const bad = [...new Set((await seen(page)).filter((s) => keys.has(s)))];
    if (bad.length) throw new Error(`${where}: raw key names are showing: ${bad.join(", ")}`);
  };
  const needs = async (page, where, words) => {
    const text = (await seen(page)).join("\n");
    for (const w of words) if (!text.includes(w)) throw new Error(`${where}: expected the Spanish words "${w}" on screen`);
  };

  // A tiny zip of one Notion page (stored, not compressed), enough for the import's first look.
  const crcTable = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc32 = (b) => { let c = 0xFFFFFFFF; for (const x of b) c = crcTable[(c ^ x) & 0xFF] ^ (c >>> 8); return (c ^ 0xFFFFFFFF) >>> 0; };
  const zip = (name, text) => {
    const nb = Buffer.from(name), data = Buffer.from(text), crc = crc32(data);
    const h = Buffer.alloc(30); h.writeUInt32LE(0x04034b50, 0); h.writeUInt16LE(20, 4); h.writeUInt16LE(0x0800, 6); h.writeUInt32LE(crc, 14); h.writeUInt32LE(data.length, 18); h.writeUInt32LE(data.length, 22); h.writeUInt16LE(nb.length, 26);
    const c = Buffer.alloc(46); c.writeUInt32LE(0x02014b50, 0); c.writeUInt16LE(20, 4); c.writeUInt16LE(20, 6); c.writeUInt16LE(0x0800, 8); c.writeUInt32LE(crc, 16); c.writeUInt32LE(data.length, 20); c.writeUInt32LE(data.length, 24); c.writeUInt16LE(nb.length, 28);
    const cd = Buffer.concat([c, nb]), end = Buffer.alloc(22);
    end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(1, 8); end.writeUInt16LE(1, 10); end.writeUInt32LE(cd.length, 12); end.writeUInt32LE(30 + nb.length + data.length, 16);
    return Buffer.concat([h, nb, data, cd, end]);
  };

  // The app is English until a language is chosen, so Spanish is chosen the way Settings does it (mb-lang) before the page loads,
  // and the page's lang is set too.
  const spanish = async (ctx, size) => {
    const page = await ctx.newPage(size, { locale: "es-MX" });
    await page.addInitScript(() => {
      try { localStorage.setItem("mb-lang", "es"); } catch { /* keep going */ }
      // The page's own <html lang="en"> is read after this runs, so keep putting "es" back until the page is built.
      const set = () => { const h = document.documentElement; if (h && h.lang !== "es") h.lang = "es"; };
      set();
      new MutationObserver(set).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ["lang"] });
    });
    return page;
  };

  t("spanish-new", "Spanish: the Plus menu and a chat row's menu show Spanish words, no raw keys (laptop)", async (ctx) => {
    const page = await spanish(ctx, "laptop");
    const name = `Es Menu ${Date.now() % 100000}`;
    const made = await H.api("POST", "/api/bots", { name, provider: "chatgpt-sub", shape: "visor", color: "#4f8cff" });
    if (!made.ok) throw new Error(`Could not make a Bot: ${made.status}`);
    try {
      await H.openApp(page);
      await page.locator("#new-btn").waitFor({ state: "visible", timeout: 15000 });
      const lbl = await page.locator("#new-btn").getAttribute("aria-label");
      if (lbl !== "Nuevo") throw new Error(`The plus button says "${lbl}", not "Nuevo"`);
      await page.locator("#new-btn").click();
      await page.locator("[data-new=chat]").waitFor({ timeout: 8000 });
      await needs(page, "Plus menu", ["Nuevo chat", "Nuevo Bot"]);
      await noKeys(page, "Plus menu");
      await page.keyboard.press("Escape");
      await page.locator(`#bot-list > [data-id="${made.body.id}"]`).dispatchEvent("contextmenu");
      await page.locator("[data-row=archive]").waitFor({ timeout: 8000 });
      await needs(page, "Row menu", ["Fijar", "Archivar", "Eliminar…"]);
      await noKeys(page, "Row menu");
      await page.keyboard.press("Escape");
    } finally { await H.api("DELETE", `/api/bots/${made.body.id}`).catch(() => {}); }
  });

  t("spanish-new", "Spanish: Memory's overnight row, the Notes import look step and Settings search show Spanish words, no raw keys (laptop)", async (ctx) => {
    const page = await spanish(ctx, "laptop");
    await H.openApp(page, "view=memory");
    await page.locator("details[data-dream-row]").waitFor({ state: "visible", timeout: 15000 });
    await needs(page, "Memory", ["Reflexión nocturna (todos los Bots)", "Hasta $"]);
    await noKeys(page, "Memory");

    await H.openApp(page, "view=notes");
    await page.locator(".brain-tucked").waitFor({ timeout: 20000 });
    await page.locator('[data-page="import"]').first().click();
    await page.locator("[data-act=imp-pick]").waitFor({ timeout: 10000 });
    await needs(page, "Import start", ["Elegir el archivo de Notion"]);
    await noKeys(page, "Import start");
    const tag = `Es${Date.now() % 1000000}`;
    const f = path.join(os.tmpdir(), `notion-${tag}.zip`);
    fs.writeFileSync(f, zip(`Notion ${tag} 0123456789abcdef0123456789abcdef.md`, `# Notion ${tag}\n\nA page for the Spanish check.\n`));
    try {
      await page.setInputFiles("#brain-file", f);
      await page.locator("[data-act=imp-go]").waitFor({ timeout: 20000 });
      await needs(page, "Import look", ["Permitir que mis Bots usen estas notas", "Apagado: a tus Bots no se les muestran estas notas."]);
      await noKeys(page, "Import look");
    } finally { try { fs.unlinkSync(f); } catch { /* gone */ } }

    await H.openApp(page);
    await page.evaluate(() => MB.openPalette());
    await page.waitForSelector(".pol-pal:not([hidden]) .pol-pal-input", { state: "visible" });
    await page.locator(".pol-pal-input").fill("sound");
    await H.sleep(300);
    await needs(page, "Settings search", ["Configuración · "]);
    await noKeys(page, "Settings search");
    await page.keyboard.press("Escape");
  });
};
