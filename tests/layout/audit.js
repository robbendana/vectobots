// Cross-cutting audit: on every screen in tests/layout/screens.js lists tap targets under 44px (phone only), text under 4.5:1 contrast,
// and visible English words left on a Spanish screen.
// Usage: E2E_PORT=3155 [AUDIT_OUT=dir] [AUDIT_LANG=es] [AUDIT_SIZES=ph,lap] [AUDIT_THEMES=light,dark] [AUDIT_TEXT=mockup] [SWEEP_ONLY=home] node tests/layout/audit.js
const fs = require("fs");
const { chromium } = require("playwright");
const H = require("../e2e/helpers");
const screens = require("./screens");
const OUT = process.env.AUDIT_OUT || "/tmp/audit";
fs.mkdirSync(OUT, { recursive: true });
const pick = (k, all) => (process.env[k] ? process.env[k].split(",") : all);
const LANG = process.env.AUDIT_LANG || "es";
const ONLY = process.env.SWEEP_ONLY ? process.env.SWEEP_ONLY.split(",") : null;
const EN = /\b(the|and|with|your|you|for|from|this|that|are|not|can|will|have|has|to|of|in|on|is|or|new|add|open|close|save|cancel|delete|edit|send|back|next|search|settings|loading|failed|none|all|more|less|show|hide|today|ago|just now|working|waiting|ready|done|undo|retry|copy|paste|share|name|type|message|bot|bots|group|chat|file|files|tell|ask|help|learn|about|set|get|make|use|want|need|like|try|see|view|run|stop|start)\b/i;
function inPage(opts) {
  const out = { tap: [], contrast: [], english: [] };
  const vw = innerWidth, vh = innerHeight;
  const vis = (el) => { for (let e = el; e && e !== document.documentElement; e = e.parentElement) { const s = getComputedStyle(e); if (s.display === "none" || s.visibility === "hidden" || +s.opacity === 0) return false; } const r = el.getBoundingClientRect(); return r.width >= 1 && r.height >= 1 && r.bottom > 0 && r.right > 0 && r.left < vw && r.top < vh; };
  const sel = (el) => `${el.tagName.toLowerCase()}${el.id ? "#" + el.id : ""}${[...el.classList].slice(0, 2).map((c) => "." + c).join("")} "${(el.getAttribute("aria-label") || el.textContent || "").trim().replace(/\s+/g, " ").slice(0, 24)}"`;
  const parse = (c) => { const cm = c.match(/color\(srgb ([^)]+)\)/); if (cm) { const p = cm[1].split(/[ \/]+/).filter(Boolean).map(Number); return { r: p[0] * 255, g: p[1] * 255, b: p[2] * 255, a: p.length > 3 ? p[3] : 1 }; } const m = c.match(/rgba?\(([^)]+)\)/); if (!m) return null; const p = m[1].split(/[ ,\/]+/).filter(Boolean).map(Number); return { r: p[0], g: p[1], b: p[2], a: p.length > 3 ? p[3] : 1 }; };
  const lum = (c) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }; return 0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b); };
  const bgOf = (el) => { let layers = []; for (let e = el; e; e = e.parentElement) { const s = getComputedStyle(e); if (s.backgroundImage !== "none") return null; const c = parse(s.backgroundColor); if (c && c.a > 0) { layers.push(c); if (c.a >= 1) break; } } let base = { r: 255, g: 255, b: 255 }; const bb = parse(getComputedStyle(document.body).backgroundColor); if (bb && bb.a > 0) base = bb; for (let i = layers.length - 1; i >= 0; i--) { const c = layers[i]; base = { r: c.r * c.a + base.r * (1 - c.a), g: c.g * c.a + base.g * (1 - c.a), b: c.b * c.a + base.b * (1 - c.a) }; } return base; };
  if (opts.phone) {
    for (const e of document.querySelectorAll("button,a[href],[role=button],[role=tab],[role=switch],input:not([type=hidden]),select,textarea,summary,[data-tap]")) {
      if (!vis(e) || e.disabled) continue; const r = e.getBoundingClientRect();
      // an element that is only a hit area inside a bigger tappable parent is fine
      if (e.parentElement.closest("button,a[href],[role=button],[role=tab]")) continue;
      if (e.type === "checkbox" || e.type === "radio") { const l = e.closest("label"); if (l) { const lr = l.getBoundingClientRect(); if (lr.height >= 44) continue; } }
      // a hidden ::after that reaches out past the button counts as tap area
      let H = r.height, W = r.width; for (const ps of ["::after", "::before"]) { const a = getComputedStyle(e, ps);
      if (a && a.content !== "none" && a.position === "absolute") { const t = parseFloat(a.top), b = parseFloat(a.bottom), l = parseFloat(a.left), rr = parseFloat(a.right); if (t < 0 || b < 0) H = Math.max(H, r.height + (t < 0 ? -t : 0) + (b < 0 ? -b : 0)); if (l < 0 || rr < 0) W = Math.max(W, r.width + (l < 0 ? -l : 0) + (rr < 0 ? -rr : 0)); const ah = parseFloat(a.height), aw = parseFloat(a.width); if (ah > H) H = ah; if (aw > W) W = aw; } }
      if (H < 43.5 || W < 43.5) out.tap.push({ el: sel(e), w: Math.round(W), h: Math.round(H) });
    }
  }
  const tw = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  const seen = new Set(); let n;
  while ((n = tw.nextNode())) {
    const t = n.textContent.replace(/\s+/g, " ").trim(); if (!t) continue; const el = n.parentElement; if (!el || /^(SCRIPT|STYLE|NOSCRIPT|TITLE)$/.test(el.tagName) || !vis(el)) continue;
    if (el.closest(".face,[data-face],svg,.msg-body,.bubble .md,#messages .md,[data-user-text]")) { /* contrast still checked below; english skipped for user text */ }
    const s = getComputedStyle(el); const fg = parse(s.color); const bg = bgOf(el);
    if (fg && bg) {
      const f = { r: fg.r * fg.a + bg.r * (1 - fg.a), g: fg.g * fg.a + bg.g * (1 - fg.a), b: fg.b * fg.a + bg.b * (1 - fg.a) };
      const L1 = lum(f), L2 = lum(bg), cr = (Math.max(L1, L2) + 0.05) / (Math.min(L1, L2) + 0.05);
      const px = parseFloat(s.fontSize), big = px >= 24 || (px >= 18.66 && +s.fontWeight >= 700);
      if ((opts.lowest ? cr < 6 : cr < (big ? 3 : 4.5)) && !el.closest("button[disabled],[disabled],[aria-disabled=true]")) { const k = sel(el) + cr.toFixed(1); if (!seen.has(k)) { seen.add(k); out.contrast.push({ el: sel(el), ratio: +cr.toFixed(2), fg: s.color, text: t.slice(0, 30) }); } }
    }
    if (opts.lang === "es" && !el.closest(".msg-row,#messages,.gc-msg,.bubble,[data-user-text],.face,svg,code,pre,input,textarea")) {
      const m = t.match(new RegExp(opts.en, "i")); if (m && window.MBI18N && MBI18N.tr(t) === t && /[A-Za-z]{3}/.test(t) && !/[áéíóúñ¿¡]/i.test(t)) out.english.push(t.slice(0, 80));
    }
  }
  out.english = [...new Set(out.english)];
  return out;
}
(async () => {
  const br = await chromium.launch(); const rows = [];
  for (const size of pick("AUDIT_SIZES", ["ph", "lap"])) for (const text of pick("AUDIT_TEXT", ["mockup", "larger"])) for (const theme of pick("AUDIT_THEMES", ["light", "dark"])) {
    const phone = size === "ph";
    const p = await H.newPage(br, phone ? "phone" : "laptop", { viewport: phone ? { width: 412, height: 915 } : { width: 1280, height: 633 }, deviceScaleFactor: 1, serviceWorkers: "block" });
    await p.addInitScript(([t, th, l]) => { try { localStorage.setItem("mb-text-size", t); localStorage.setItem("mb-theme", th); localStorage.setItem("mb-lang", l); localStorage.setItem("mb.lastSeen", String(Date.now())); } catch {} }, [text, theme, LANG]);
    const ctx = { page: p, H, phone, size };
    for (const sc of screens) {
      if (ONLY && !ONLY.some((k) => sc.id.startsWith(k))) continue; if (sc.only && sc.only !== size) continue;
      const tag = `${sc.id}__${size}-${text}-${theme}`;
      try {
        await H.openApp(p); await p.waitForTimeout(400); await sc.go(ctx); await p.waitForTimeout(sc.wait ?? 500);
        const r = await p.evaluate(inPage, { phone, lang: LANG, en: EN.source, lowest: !!process.env.AUDIT_LOWEST });
        rows.push({ tag, screen: sc.id, size, text, theme, ...r });
        for (const s of sc.states || []) { await s.go(ctx); await p.waitForTimeout(350); const r2 = await p.evaluate(inPage, { phone, lang: LANG, en: EN.source, lowest: !!process.env.AUDIT_LOWEST }); rows.push({ tag: tag + "__" + s.id, screen: sc.id + ":" + s.id, size, text, theme, ...r2 }); }
      } catch (e) { rows.push({ tag, screen: sc.id, size, text, theme, error: String(e.message).split("\n")[0], tap: [], contrast: [], english: [] }); }
    }
    await p.context().close();
  }
  await br.close();
  fs.writeFileSync(`${OUT}/audit.json`, JSON.stringify(rows, null, 1));
  const agg = (kind, key) => { const m = new Map(); for (const r of rows) for (const i of r[kind]) { const k = key(i, r); (m.get(k) || m.set(k, new Set()).get(k)).add(r.size + "-" + r.theme); } return [...m.entries()].map(([k, v]) => `${k}  [${[...v].join(" ")}]`).sort(); };
  fs.writeFileSync(`${OUT}/tap.txt`, agg("tap", (i, r) => `${r.screen} | ${i.el.replace(/"[^"]*"/, "")} ${i.w}x${i.h}`).join("\n") + "\n");
  fs.writeFileSync(`${OUT}/contrast.txt`, agg("contrast", (i, r) => `${r.screen} | ${i.el} ${i.ratio} ${i.fg} "${i.text}"`).join("\n") + "\n");
  fs.writeFileSync(`${OUT}/english.txt`, agg("english", (i, r) => `${r.screen} | ${i}`).join("\n") + "\n");
  console.log(`done ${rows.length} runs; errors ${rows.filter((r) => r.error).length}; see ${OUT}`);
})();
