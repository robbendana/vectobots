// Layout detector: runs INSIDE a page and lists things that are cut, covered, overlapping or off the screen.
// Exported as a function body string so a test can call page.evaluate(DETECT, options).
// Kinds: hscroll (page scrolls sideways), offscreen (box leaves the screen sideways), cut (text or box cut with no ellipsis),
//        covered (a button, input or text is hidden under something that is not its own), overlap (two boxes share space).
module.exports = function detect(opts) {
  const o = Object.assign({ ellipsis: false, minOverlap: 0.2, scope: null }, opts || {});
  const out = [];
  const vw = document.documentElement.clientWidth, vh = window.innerHeight;
  const root = o.scope ? document.querySelector(o.scope) : document.body;
  if (!root) return [{ kind: "noscope", where: o.scope }];
  const sel = (el) => {
    if (el.id) return `#${el.id}`;
    const c = [...el.classList].slice(0, 3).join(".");
    const t = (el.getAttribute("aria-label") || el.getAttribute("title") || el.getAttribute("data-gc") || el.getAttribute("data-view") || el.textContent || "").trim().replace(/\s+/g, " ").slice(0, 28);
    return `${el.tagName.toLowerCase()}${c ? "." + c : ""}${t ? ` "${t}"` : ""}`;
  };
  const cs = new Map();
  const style = (el) => { let s = cs.get(el); if (!s) { s = getComputedStyle(el); cs.set(el, s); } return s; };
  const closedDetails = (e) => { for (let d = e.parentElement; d; d = d.parentElement) if (d.tagName === "DETAILS" && !d.open) { const sm = d.querySelector(":scope > summary"); if (!(sm && (sm === e || sm.contains(e)))) return true; } return false; };
  const hidden = (el) => { if (closedDetails(el)) return true; for (let e = el; e && e !== document.documentElement; e = e.parentElement) { const s = style(e); if (s.display === "none" || s.visibility === "hidden" || +s.opacity === 0 || e.hasAttribute("hidden") || e.getAttribute("aria-hidden") === "true" && e.matches(".sr-only")) return true; } return false; };
  const clipOf = (el) => {
    let r = el.getBoundingClientRect(); let L = r.left, T = r.top, R = r.right, B = r.bottom;
    for (let e = el.parentElement; e && e !== document.documentElement; e = e.parentElement) {
      const s = style(e);
      if (s.position === "fixed") break;
      if (s.overflowX !== "visible" || s.overflowY !== "visible") {
        const q = e.getBoundingClientRect();
        if (s.overflowX !== "visible") { L = Math.max(L, q.left); R = Math.min(R, q.right); }
        if (s.overflowY !== "visible") { T = Math.max(T, q.top); B = Math.min(B, q.bottom); }
      }
    }
    L = Math.max(L, 0); T = Math.max(T, 0); R = Math.min(R, vw); B = Math.min(B, vh);
    return R - L > 0 && B - T > 0 ? { L, T, R, B } : null;
  };
  const scrollsSideways = (el) => { for (let e = el.parentElement; e; e = e.parentElement) { const s = style(e); if ((s.overflowX === "auto" || s.overflowX === "scroll") && e.scrollWidth > e.clientWidth + 1) return true; } return false; };
  if (document.documentElement.scrollWidth > vw + 1) out.push({ kind: "hscroll", what: `page is ${document.documentElement.scrollWidth}px wide on a ${vw}px screen` });
  const all = [...root.querySelectorAll("*")].filter((e) => !/^(SCRIPT|STYLE|LINK|META|NOSCRIPT|PATH|G|DEFS|USE|CIRCLE|RECT|LINE|POLYGON|POLYLINE|ELLIPSE|CLIPPATH|MASK|TITLE|STOP|LINEARGRADIENT|RADIALGRADIENT|FILTER|FE[A-Z]+|ANIMATE|ANIMATETRANSFORM|SET|TSPAN)$/i.test(e.tagName) && !hidden(e));
  const face = (e) => e.closest(".face,[data-face],svg.face,.bot-face,.mface");
  // offscreen sideways, cut text
  for (const e of all) {
    if (e.closest("[data-layout-ok]")) continue;
    const r = e.getBoundingClientRect(); if (r.width < 1 || r.height < 1) continue;
    const s = style(e);
    if (s.position !== "fixed" && !scrollsSideways(e) && (r.right > vw + 1.5 || r.left < -1.5) && !e.closest("svg") && !(o.ignore || []).some((r) => e.closest(r))) out.push({ kind: "offscreen", el: sel(e), what: `box ${Math.round(r.left)}..${Math.round(r.right)} on a ${vw}px screen` });
    const hasText = [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
    if (hasText && (s.overflowX === "hidden" || s.overflowX === "clip") && e.scrollWidth > e.clientWidth + 1 && !face(e)) {
      if (s.textOverflow === "ellipsis") { if (o.ellipsis) out.push({ kind: "ellipsis", el: sel(e), what: `ends in ... (${e.scrollWidth}px of ${e.clientWidth}px)` }); }
      else out.push({ kind: "cut", el: sel(e), what: `text ${e.scrollWidth}px in a ${e.clientWidth}px box, cut with no ellipsis` });
    }
    if (hasText && (s.overflowY === "hidden" || s.overflowY === "clip") && e.scrollHeight > e.clientHeight + 2 && !s.webkitLineClamp && !/-webkit-box/.test(s.display) && s.maxHeight === "none" && !face(e)) out.push({ kind: "cut", el: sel(e), what: `text ${e.scrollHeight}px tall in a ${e.clientHeight}px box` });
    if (hasText && (s.overflowX === "hidden") && s.whiteSpace !== "nowrap" === false && s.textOverflow !== "ellipsis" && e.scrollWidth > e.clientWidth + 1) { /* already counted */ }
  }
  // the things we test for covering and overlap: controls, text leaves, faces, images
  const isLeaf = (e) => {
    if (e.matches("button,a[href],input,textarea,select,[role=button],[role=tab],[role=switch],[role=radio],svg,img,canvas,.face")) return true;
    if (e.closest("button,a[href],[role=button],[role=tab],svg,.face")) return false;
    return [...e.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
  };
  const leaves = all.filter((e) => isLeaf(e) && !e.closest("svg:not(:scope)") ).map((e) => ({ e, c: clipOf(e) })).filter((x) => x.c && (x.c.R - x.c.L) >= 4 && (x.c.B - x.c.T) >= 4);
  // What is really on the screen: a box counts when at least one of five points on it hits the box itself (or something inside it).
  const modal = [...document.querySelectorAll("dialog[open],[role=dialog],.sheet,.mb-sheet,.k-sheet,.k-pop,.modal,.overlay,.k-scrim")].filter((m) => !hidden(m) && style(m).position === "fixed").pop();
  const inModal = (e) => !modal || modal.contains(e) || e.contains(modal) === false && false;
  const spots = (c) => [[.5, .5], [.15, .5], [.85, .5], [.5, .2], [.5, .8]].map(([fx, fy]) => [c.L + (c.R - c.L) * fx, c.T + (c.B - c.T) * fy]);
  const live = [];
  for (const L of leaves) {
    if (L.e.closest("[data-layout-ok]")) continue;
    if (modal && !modal.contains(L.e)) continue;
    let ok = 0, cover = null;
    const pts = spots(L.c);
    for (const [x, y] of pts) { const h = document.elementFromPoint(x, y); if (!h) continue; if (h === L.e || L.e.contains(h) || h.contains(L.e)) ok++; else cover = cover || h; }
    L.ok = ok; L.cover = cover; L.n = pts.length;
    if (ok > 0) live.push(L);
    else if (cover && L.e.matches("button,a[href],input,textarea,select,[role=button],[role=tab]")) {
      // fully hidden: fine behind a page or a sheet, a fault when a small box sits on it
      const q = cover.getBoundingClientRect();
      if (q.width * q.height < 0.35 * vw * vh && style(cover).position !== "fixed") out.push({ kind: "covered", el: sel(L.e), what: `all hidden under ${sel(cover)}` });
    }
    if (ok > 0 && ok < pts.length && cover && L.e.matches("button,a[href],input,textarea,select,[role=button],[role=tab],p,span,div,h1,h2,h3,h4,label,b,strong") && !cover.contains(L.e)) {
      const cs2 = style(cover);
      if (cs2.pointerEvents !== "none") out.push({ kind: "covered", el: sel(L.e), what: `${pts.length - ok} of ${pts.length} points are under ${sel(cover)}` });
    }
  }
  const rel = (a, b) => a.contains(b) || b.contains(a);
  const seen = new Set();
  for (let i = 0; i < live.length; i++) for (let j = i + 1; j < live.length; j++) {
    const A = live[i], B = live[j];
    if (rel(A.e, B.e)) continue;
    const w = Math.min(A.c.R, B.c.R) - Math.max(A.c.L, B.c.L), h = Math.min(A.c.B, B.c.B) - Math.max(A.c.T, B.c.T);
    if (w <= 2 || h <= 2) continue;
    const small = Math.min((A.c.R - A.c.L) * (A.c.B - A.c.T), (B.c.R - B.c.L) * (B.c.B - B.c.T));
    if ((w * h) / small < o.minOverlap) continue;
    if (face(A.e) && face(B.e)) continue;
    // a button sitting on top of a tile or picture by design (a three dots over a tile) is listed in ignore.js
    if (o.ignore && o.ignore.some((r) => (A.e.closest(r) || B.e.closest(r)))) continue;
    const key = sel(A.e) + "|" + sel(B.e); if (seen.has(key)) continue; seen.add(key);
    out.push({ kind: "overlap", el: sel(A.e), what: `shares ${Math.round(w)}x${Math.round(h)}px with ${sel(B.e)}` });
  }
  // Open lists: every <option> needs its own solid background (Chrome paints a white list under a transparent one) and readable text on it.
  const parse = (c) => { const m = c.match(/rgba?\(([^)]+)\)/); if (!m) return null; const v = m[1].split(/[ ,\/]+/).filter(Boolean).map(Number); return { r: v[0], g: v[1], b: v[2], a: v.length > 3 ? v[3] : 1 }; };
  // BUTTON-STYLE.md: nothing you tap has a corner above 8px (6px is the style); a card (a title with a second line of text, or a title with a picture 40px or larger) and the message box (.wt-box, .composer) may have 12px;
  // call controls 12px. A corner is never more than a quarter of the part's shorter side (a part under 24px high gets 3px), and 40 percent or more is a pill: flagged.
  // Round on purpose (the ROUND list): Bot faces, Rob's picture, status dots, spinners, review pins, the small on/off switch, the send disc.
  const ROUND = ".face,.fw,.you-face,.me,.switch,.rv-pin,.k-pin,.spin,[class*=dot],[class*=spin],.mbf-state";
  const CALL = ".vc-ico,.vc-bar,.vc-dock,.vc-dock-open,.vc-dock-b,.mc-b,.mc-b-wrap,.vc-btn,.vc-min";
  const px = (v) => { const n = parseFloat(v); return Number.isFinite(n) ? n : 0; };
  const radOf = (raw, w, h) => raw.includes("%") ? (parseFloat(raw) / 100) * Math.min(w, h) : px(raw);
  // Lines of text inside a part: distinct rows of its text nodes.
  const textRows = (b) => { const tops = new Set(); const wk = document.createTreeWalker(b, NodeFilter.SHOW_TEXT); for (let n; (n = wk.nextNode());) { if (!n.textContent.trim()) continue; const rg = document.createRange(); rg.selectNodeContents(n); for (const q of rg.getClientRects()) if (q.height > 2) tops.add(Math.round(q.top / 6)); } return tops.size; };
  const bigPicture = (b) => [...b.querySelectorAll("img,video,canvas,svg.face,.fw,.face,.pv,[class*=thumb]")].some((x) => { const q = x.getBoundingClientRect(); return q.width >= 40 && q.height >= 40; });
  const TAP = "button,a[href],[role=button],[role=tab],summary,select,label.k-chip,label.ap-opt,label.rm-opt";
  const cornerOut = (b, what, rad, w, h, card, call, pseudo) => {
    const short = Math.min(w, h);
    const limit = call || card ? 12.5 : 8.5;
    const why = [];
    if (rad > limit) why.push(`above ${Math.floor(limit)}px`);
    if (!card && rad > 0.25 * short + 0.5) why.push(`more than a quarter of its ${Math.round(short)}px short side`);
    if (rad >= 0.4 * short && rad > 3) why.push("a pill");
    if (why.length) out.push({ kind: "corner", el: sel(b) + (pseudo ? pseudo : ""), what: `${Math.round(w)}x${Math.round(h)} ${what} with a ${Math.round(rad)}px corner (${why.join(", ")})` });
  };
  for (const b of root.querySelectorAll(TAP)) {
    if (hidden(b) || b.closest("[data-layout-ok]") || b.matches(ROUND) || (o.ignore || []).some((r) => b.closest(r) && !/mbf-more/.test(r))) continue;
    const r = b.getBoundingClientRect(); if (r.width < 14 || r.height < 14) continue;
    const st = getComputedStyle(b);
    const card = (textRows(b) >= 2 && !b.matches("select")) || bigPicture(b) || b.matches(".wt-box,.composer");
    const call = !!b.closest(CALL);
    // all four corners
    const rad = Math.max(...["TopLeft", "TopRight", "BottomLeft", "BottomRight"].map((k) => radOf(st["border" + k + "Radius"], r.width, r.height)));
    cornerOut(b, "button", rad, r.width, r.height, card, call, "");
    // a shape drawn by ::before or ::after (a chip drawn behind its words) that has a fill or a line
    for (const ps of ["::before", "::after"]) {
      const pc = getComputedStyle(b, ps); if (pc.content === "none" || pc.content === "normal" || pc.display === "none" || pc.position !== "absolute") continue;
      const filled = (parse(pc.backgroundColor) || { a: 0 }).a > 0.05 || (pc.boxShadow !== "none" && /inset/.test(pc.boxShadow)) || px(pc.borderTopWidth) > 0;
      if (!filled) continue;
      const w = pc.width.endsWith("px") && pc.width !== "auto" ? px(pc.width) : r.width - px(pc.left) - px(pc.right), h = pc.height.endsWith("px") && pc.height !== "auto" ? px(pc.height) : r.height - px(pc.top) - px(pc.bottom);
      if (w < 8 || h < 8) continue;
      const prad = Math.max(...["TopLeft", "TopRight", "BottomLeft", "BottomRight"].map((k) => radOf(pc["border" + k + "Radius"], w, h)));
      cornerOut(b, "shape", prad, w, h, false, call, ps);
    }
  }

  // Open lists: every <option> needs its own solid background (Chrome paints a white list under a transparent one) and readable text on it.
  const lum = ({ r, g, b }) => { const f = (x) => { x /= 255; return x <= .03928 ? x / 12.92 : Math.pow((x + .055) / 1.055, 2.4); }; return .2126 * f(r) + .7152 * f(g) + .0722 * f(b); };
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + .05) / (Math.min(x, y) + .05); };
  for (const sl of root.querySelectorAll("select")) {
    if (hidden(sl)) continue;
    const op = sl.querySelector("option"); if (!op) continue;
    const os = getComputedStyle(op), bg = parse(os.backgroundColor), fg = parse(os.color);
    if (!bg || bg.a < 0.95) { out.push({ kind: "menu-contrast", el: sel(sl), what: `its list has no solid background (${os.backgroundColor}); the browser paints it white` }); continue; }
    const rr = ratio(bg, fg); if (rr < 4.5) out.push({ kind: "menu-contrast", el: sel(sl), what: `list text ${os.color} on ${os.backgroundColor} is only ${rr.toFixed(1)}:1` });
  }
  // Clipped faces and focus rings: a face (or a button's 2 px focus ring) that sticks out of, or touches the edge of, a box that clips it.
  // The scrolling direction is not tested (a row that scrolls sideways may clip at its ends); top and bottom are always tested.
  const clipper = (e) => { for (let a = e.parentElement; a && a !== document.body; a = a.parentElement) { const s = style(a); if (s.overflowY !== "visible" || s.overflowX !== "visible") return a; } return null; };
  const seenClip = new Set();
  for (const e of root.querySelectorAll("button,a[href],[role=button],.fw,.still")) {
    if (hidden(e) || e.closest("[data-layout-ok]")) continue;
    const a = clipper(e); if (!a) continue;
    const sa = style(a); if (sa.position === "fixed" && false) continue;
    const r = e.getBoundingClientRect(), q = a.getBoundingClientRect(); if (r.width < 1 || r.height < 1) continue;
    const isFace = e.matches(".fw,.still"), need = isFace ? 0 : 2;
    const vertical = sa.overflowY !== "visible";
    if (!vertical) continue;
    if (r.top < q.top + need - 0.5 || r.bottom > q.bottom - need + 0.5) {
      if (a.scrollHeight > a.clientHeight + 1) continue; // a list that scrolls up and down hides its own ends by design
      const key = sel(e) + "|" + sel(a); if (seenClip.has(key)) continue; seenClip.add(key);
      out.push({ kind: isFace ? "face-cut" : "ring-clipped", el: sel(e), what: `${Math.round(Math.max(q.top + need - r.top, r.bottom - (q.bottom - need)))}px short of room inside ${sel(a)}` });
    }
  }
  return out;
};
