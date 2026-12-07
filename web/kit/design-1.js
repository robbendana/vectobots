/* Design kit (MIT). Draws a Bot's design (JSON in <script type="application/json" id="scene">) as artboards on one canvas.
   Runs inside the sandboxed board frame: no network, no same-origin. Words are only ever set as text, never as HTML.
   The app can also load this file to draw thumbnails: window.MBDesign = { layout(scene), svg(scene, opts), exportSvg(scene, artboardId), clean(scene) }.
   Edit mode starts when the app posts { mb: "dc", cmd: "edit" }; see the messages at the end of this file.
   Scene: { v:1, artboards:[{ id, name, x, y, w, h, fill?, layers:[{ id, type: text|rect|ellipse|line|image, x, y, w, h, ... }] }] }.
   A line runs corner to corner of its box; a box thinner than 13 units is drawn flat (horizontal or vertical) through its middle. */
(function () {
  "use strict";
  const NS = "http://www.w3.org/2000/svg";
  const MAX_AB = 12, MAX_LAYERS = 150, MAX_TEXT = 400, GAP = 80, PAD = 48, TITLE = 26;
  const INK = "#1c1b19", PAPER = "#ffffff", SOFT = "#edebe6", FONT = "Inter, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif";
  const SWATCH = ["#1c1b19", "#55524c", "#ffffff", "#edebe6", "#c9c5bb", "#2c2b28", "#236d4b", "#b4453a", "#2d5f9a", "#b7791f"];
  const PRESETS = { phone: [390, 844], laptop: [1280, 800], free: [600, 400] };

  // ---- words (Spanish-ready: English is the key; the app sends ?lang=es when it has Spanish) ----
  const WORDS = { es: {
    "Text": "Texto", "Box": "Cuadro", "Circle": "Círculo", "Line": "Línea", "Artboard": "Mesa", "Phone": "Celular", "Laptop": "Laptop", "Free size": "Tamaño libre",
    "Undo": "Deshacer", "Redo": "Rehacer", "Duplicate": "Duplicar", "Delete": "Borrar", "Forward": "Adelante", "Back": "Atrás", "Fit": "Ajustar",
    "Fill": "Relleno", "Outline": "Borde", "Words": "Texto", "Size": "Tamaño", "Bold": "Negrita", "Align": "Alinear", "Left": "Izquierda", "Center": "Centro", "Right": "Derecha",
    "Opacity": "Opacidad", "Corner": "Esquina", "Name": "Nombre", "Width": "Ancho", "Height": "Alto", "None": "Ninguno", "Custom color": "Color a elegir",
    "Contrast is good": "El contraste es bueno", "Contrast is low": "El contraste es bajo", "Zoom in": "Acercar", "Zoom out": "Alejar", "Add": "Agregar", "Edit tools": "Herramientas de edición",
    "Image": "Imagen", "Change the words": "Cambiar el texto", "Nothing on this canvas yet.": "Aún no hay nada en este lienzo.",
    "This canvas is full. Split it in two designs.": "Este lienzo está lleno. Divídelo en dos diseños.", "Design": "Diseño", "Artboard {0}": "Mesa {0}",
    "Move": "Mover", "Properties": "Propiedades", "Color": "Color"
  } };
  const query = (function () { const o = {}; (location.search || "").replace(/^\?/, "").split("&").forEach(function (p) { const i = p.indexOf("="); if (p) o[decodeURIComponent(i < 0 ? p : p.slice(0, i))] = i < 0 ? "" : decodeURIComponent(p.slice(i + 1)); }); return o; })();
  function t(s, a) { const d = WORDS[query.lang]; let r = (d && d[s]) || s; if (a !== undefined) r = r.replace("{0}", a); return r; }

  // ---- reading the scene --------------------------------------------------------------------
  const TYPES = { text: 1, rect: 1, ellipse: 1, line: 1, image: 1 };
  function num(v, lo, hi) { v = +v; return isFinite(v) ? Math.max(lo, Math.min(hi, v)) : null; }
  function col(v) { return typeof v === "string" && (v === "none" || /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.test(v)) ? v : null; }
  function cleanLayer(l) {
    if (!l || typeof l.id !== "string") return null;
    const c = { id: l.id, type: TYPES[l.type] ? l.type : "rect" };
    c.x = num(l.x, -1e5, 1e5) || 0; c.y = num(l.y, -1e5, 1e5) || 0;
    c.w = num(l.w, 8, 4000) || 100; c.h = num(l.h, 8, 4000) || 40;
    if (c.type === "text") c.text = String(l.text == null ? "" : l.text).slice(0, MAX_TEXT);
    ["fill", "stroke", "color"].forEach(function (k) { const v = col(l[k]); if (v) c[k] = v; });
    const sw = num(l.strokeWidth, 0, 40), sz = num(l.size, 8, 200), r = num(l.radius, 0, 500), op = num(l.opacity, 0, 1);
    if (sw != null) c.strokeWidth = sw; if (sz != null) c.size = sz; if (r != null) c.radius = r; if (op != null) c.opacity = op;
    if (l.weight === "bold" || l.weight === "normal") c.weight = l.weight;
    if (l.align === "left" || l.align === "center" || l.align === "right") c.align = l.align;
    if (typeof l.src === "string") c.src = l.src.slice(0, 40);
    if (typeof l.name === "string") c.name = l.name.slice(0, 60);
    return c;
  }
  // A tolerant copy: the server has already checked the scene, so this only guards the drawing.
  function clean(scene) {
    const out = { v: 1, artboards: [] }, seen = {};
    const abs = scene && Array.isArray(scene.artboards) ? scene.artboards : [];
    abs.forEach(function (a, i) {
      if (!a || typeof a.id !== "string" || seen[a.id] || out.artboards.length >= MAX_AB) return;
      seen[a.id] = 1;
      const c = { id: a.id, name: String(a.name == null ? "" : a.name).slice(0, 60) || t("Artboard {0}", out.artboards.length + 1), x: num(a.x, -1e5, 1e5) || 0, y: num(a.y, -1e5, 1e5) || 0, w: num(a.w, 120, 4000) || 600, h: num(a.h, 120, 4000) || 400, layers: [] };
      const f = col(a.fill); if (f) c.fill = f;
      const ls = {}; (Array.isArray(a.layers) ? a.layers : []).forEach(function (l) { const k = cleanLayer(l); if (k && !ls[k.id] && c.layers.length < MAX_LAYERS) { ls[k.id] = 1; c.layers.push(k); } });
      out.artboards.push(c);
    });
    return out;
  }

  // ---- measuring text without a browser: the same numbers everywhere, so the app and the frame agree ----
  const NARROW = "il.,;:'!|ftjrI ()[]/\\-", WIDE = "mwMW@%";
  function cw(ch) { return NARROW.indexOf(ch) >= 0 ? (ch === " " ? 0.28 : 0.32) : WIDE.indexOf(ch) >= 0 ? 0.85 : ch >= "A" && ch <= "Z" ? 0.66 : ch >= "0" && ch <= "9" ? 0.58 : 0.55; }
  function textW(s, fs, bold) { let w = 0; for (let i = 0; i < s.length; i++) w += cw(s.charAt(i)); return w * fs * (bold ? 1.06 : 1); }
  function wrap(text, maxW, fs, bold) {
    const out = [];
    String(text).split("\n").forEach(function (para) {
      const words = para.split(/\s+/).filter(Boolean); let cur = "";
      if (!words.length) { out.push(""); return; }
      words.forEach(function (wd) {
        while (textW(wd, fs, bold) > maxW && wd.length > 1) {
          let k = wd.length; while (k > 1 && textW(wd.slice(0, k), fs, bold) > maxW) k--;
          if (cur) { out.push(cur); cur = ""; }
          out.push(wd.slice(0, k)); wd = wd.slice(k);
        }
        const tryS = cur ? cur + " " + wd : wd;
        if (textW(tryS, fs, bold) <= maxW || !cur) cur = tryS; else { out.push(cur); cur = wd; }
      });
      out.push(cur);
    });
    return out;
  }
  function lineH(l) { return (l.size || 16) * 1.3; }
  function textLines(l) { return wrap(l.text || "", l.w, l.size || 16, l.weight === "bold"); }
  function textNeed(l) { return Math.ceil(textLines(l).length * lineH(l)); }

  // ---- layout: where the artboards sit ------------------------------------------------------
  function layout(scene) {
    const s = clean(scene);
    if (!s.artboards.length) return { scene: s, bounds: { x: 0, y: 0, w: 320, h: 200 }, box: { x: -PAD, y: -PAD, w: 320 + 2 * PAD, h: 200 + 2 * PAD } };
    let x0 = 1e9, y0 = 1e9, x1 = -1e9, y1 = -1e9;
    s.artboards.forEach(function (a) { x0 = Math.min(x0, a.x); y0 = Math.min(y0, a.y - TITLE); x1 = Math.max(x1, a.x + a.w); y1 = Math.max(y1, a.y + a.h); });
    const b = { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
    return { scene: s, bounds: b, box: { x: b.x - PAD, y: b.y - PAD, w: b.w + 2 * PAD, h: b.h + 2 * PAD } };
  }

  // ---- drawing ------------------------------------------------------------------------------
  function el(name, attrs, parent) { const e = document.createElementNS(NS, name); if (attrs) for (const k in attrs) if (attrs[k] != null) e.setAttribute(k, attrs[k]); if (parent) parent.appendChild(e); return e; }
  function f1(n) { return Math.round(n * 10) / 10; }
  function drawLayer(l, parent, o) {
    const g = el("g", { "class": "dcl " + l.type, "data-l": l.id }, parent);
    if (o.edit) el("rect", { "class": "dchit", x: f1(l.x), y: f1(l.y), width: f1(l.w), height: f1(l.h) }, g);
    if (l.opacity != null && l.opacity < 1) g.setAttribute("opacity", l.opacity);
    const fill = l.fill || (l.type === "line" ? "none" : l.type === "text" ? "none" : SOFT), stroke = l.stroke || (l.type === "line" ? INK : "none");
    const sw = l.strokeWidth != null ? l.strokeWidth : l.type === "line" ? 2 : stroke !== "none" ? 1 : 0;
    if (l.type === "rect") el("rect", { x: f1(l.x), y: f1(l.y), width: f1(l.w), height: f1(l.h), rx: Math.min(l.radius || 0, l.w / 2, l.h / 2), fill: fill, stroke: stroke, "stroke-width": sw }, g);
    else if (l.type === "ellipse") el("ellipse", { cx: f1(l.x + l.w / 2), cy: f1(l.y + l.h / 2), rx: f1(l.w / 2), ry: f1(l.h / 2), fill: fill, stroke: stroke, "stroke-width": sw }, g);
    else if (l.type === "line") {
      let x1 = l.x, y1 = l.y, x2 = l.x + l.w, y2 = l.y + l.h;
      if (l.h <= 12) { y1 = y2 = l.y + l.h / 2; } else if (l.w <= 12) { x1 = x2 = l.x + l.w / 2; }
      el("line", { x1: f1(x1), y1: f1(y1), x2: f1(x2), y2: f1(y2), stroke: stroke === "none" ? INK : stroke, "stroke-width": sw || 2, "stroke-linecap": "round" }, g);
    } else if (l.type === "image") { // a Library picture is not reachable from the frame: a plain grey place-holder with a cross
      el("rect", { x: f1(l.x), y: f1(l.y), width: f1(l.w), height: f1(l.h), fill: "#e6e3dc", stroke: "#c9c5bb", "stroke-width": 1 }, g);
      el("path", { d: "M" + l.x + " " + l.y + "L" + (l.x + l.w) + " " + (l.y + l.h) + "M" + (l.x + l.w) + " " + l.y + "L" + l.x + " " + (l.y + l.h), stroke: "#c9c5bb", "stroke-width": 1, fill: "none" }, g);
    } else { // text
      const fs = l.size || 16, lh = lineH(l), bold = l.weight === "bold", lines = wrap(l.text || "", l.w, fs, bold);
      if (o.mini) { lines.slice(0, 6).forEach(function (ln, i) { if (!ln) return; const w = Math.min(l.w, textW(ln, fs, bold)); const x = l.align === "center" ? l.x + (l.w - w) / 2 : l.align === "right" ? l.x + l.w - w : l.x; el("rect", { x: f1(x), y: f1(l.y + i * lh + lh * 0.3), width: f1(w), height: f1(Math.max(2, fs * 0.45)), fill: l.color || INK, opacity: 0.7 }, g); }); return g; }
      const anchor = l.align === "center" ? "middle" : l.align === "right" ? "end" : "start", ax = l.align === "center" ? l.x + l.w / 2 : l.align === "right" ? l.x + l.w : l.x;
      const tx = el("text", { "font-family": FONT, "font-size": fs, "font-weight": bold ? 700 : 400, fill: l.color || INK, "text-anchor": anchor, "xml:space": "preserve" }, g);
      lines.forEach(function (ln, i) { const s = el("tspan", { x: f1(ax), y: f1(l.y + i * lh + fs * 1.02) }, tx); s.textContent = ln || " "; });
    }
    return g;
  }
  function drawArtboard(a, parent, o) {
    const g = el("g", { "class": "dca", "data-a": a.id, transform: "translate(" + f1(a.x) + " " + f1(a.y) + ")" }, parent);
    const cid = "dcc-" + (o.pre || "") + a.id;
    const cp = el("clipPath", { id: cid }, g); el("rect", { x: 0, y: 0, width: a.w, height: a.h }, cp);
    el("rect", { "class": "dcab", x: 0, y: 0, width: a.w, height: a.h, fill: a.fill && a.fill !== "none" ? a.fill : PAPER }, g);
    const inner = el("g", { "clip-path": "url(#" + cid + ")" }, g);
    a.layers.forEach(function (l) { drawLayer(l, inner, o); });
    if (o.titles) { const ti = el("text", { "class": "dcti", "data-abt": a.id, x: 0, y: -8, "font-family": FONT, "font-size": 13, "font-weight": 600 }, g); ti.textContent = a.name; }
    return g;
  }
  function drawScene(scene, o) {
    o = o || {};
    const lay = layout(scene), svg = el("svg", { "class": o.mini ? "dc-mini" : "dcsvg" });
    const box = o.artboard ? (function () { const a = lay.scene.artboards.filter(function (x) { return x.id === o.artboard; })[0]; return a ? { x: 0, y: 0, w: a.w, h: a.h } : lay.box; })() : lay.box;
    svg.setAttribute("viewBox", [f1(box.x), f1(box.y), f1(box.w), f1(box.h)].join(" "));
    svg.setAttribute("preserveAspectRatio", "xMidYMid meet");
    const root = el("g", null, svg);
    if (o.artboard) {
      const a = lay.scene.artboards.filter(function (x) { return x.id === o.artboard; })[0];
      if (a) { const c = Object.assign({}, a, { x: 0, y: 0 }); drawArtboard(c, root, { pre: o.pre, mini: o.mini }); }
    } else lay.scene.artboards.forEach(function (a) { drawArtboard(a, root, { pre: o.pre, mini: o.mini, titles: o.titles, edit: o.edit }); });
    return { svg: svg, lay: lay, box: box };
  }
  function svgString(scene, opts) {
    opts = opts || {};
    const d = drawScene(scene, { mini: !!opts.mini, artboard: opts.artboard, pre: "m" });
    return new XMLSerializer().serializeToString(d.svg);
  }
  // A stand-alone .svg file: a size, a background, no app styles.
  function exportSvg(scene, artboard) {
    const d = drawScene(scene, { artboard: artboard || null, pre: "x" }), svg = d.svg;
    svg.setAttribute("width", Math.ceil(d.box.w)); svg.setAttribute("height", Math.ceil(d.box.h));
    if (!artboard) { const bg = el("rect", { x: f1(d.box.x), y: f1(d.box.y), width: f1(d.box.w), height: f1(d.box.h), fill: "#f1efea" }); svg.insertBefore(bg, svg.firstChild); }
    return '<?xml version="1.0" encoding="UTF-8"?>\n' + new XMLSerializer().serializeToString(svg);
  }

  // ---- export: PNG and PDF are drawn from the same svg ----------------------------------------
  function toCanvas(svgText, w, h, scale) {
    return new Promise(function (res, rej) {
      const k = Math.min(scale, 8000 / Math.max(w, h)), img = new Image();
      img.onload = function () {
        try { const c = document.createElement("canvas"); c.width = Math.max(1, Math.round(w * k)); c.height = Math.max(1, Math.round(h * k)); const x = c.getContext("2d"); x.fillStyle = "#ffffff"; x.fillRect(0, 0, c.width, c.height); x.drawImage(img, 0, 0, c.width, c.height); res(c); } catch (e) { rej(e); }
      };
      img.onerror = function () { rej(new Error("draw")); };
      img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svgText);
    });
  }
  function blobOf(c, type, q) { return new Promise(function (res, rej) { c.toBlob(function (b) { b ? res(b) : rej(new Error("blob")); }, type, q); }); }
  function bytes(b) { return b.arrayBuffer ? b.arrayBuffer() : new Promise(function (res) { const r = new FileReader(); r.onload = function () { res(r.result); }; r.readAsArrayBuffer(b); }); }
  // One JPEG per artboard inside a plain PDF (every page is the artboard's size in points).
  function buildPdf(pages) {
    const enc = new TextEncoder(), chunks = [], offs = []; let len = 0;
    function put(x) { const u = typeof x === "string" ? enc.encode(x) : x; chunks.push(u); len += u.length; }
    function obj(n, body) { offs[n] = len; put(n + " 0 obj\n" + body + "\nendobj\n"); }
    put("%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");
    const n = pages.length; let next = 3 + n * 3; const kids = [];
    obj(1, "<< /Type /Catalog /Pages 2 0 R >>");
    pages.forEach(function (p, i) { kids.push((3 + i * 3) + " 0 R"); });
    obj(2, "<< /Type /Pages /Kids [" + kids.join(" ") + "] /Count " + n + " >>");
    pages.forEach(function (p, i) {
      const pg = 3 + i * 3, ct = pg + 1, im = pg + 2, cs = "q " + p.w + " 0 0 " + p.h + " 0 0 cm /Im0 Do Q";
      obj(pg, "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 " + p.w + " " + p.h + "] /Resources << /XObject << /Im0 " + im + " 0 R >> >> /Contents " + ct + " 0 R >>");
      obj(ct, "<< /Length " + cs.length + " >>\nstream\n" + cs + "\nendstream");
      offs[im] = len; put(im + " 0 obj\n<< /Type /XObject /Subtype /Image /Width " + p.pw + " /Height " + p.ph + " /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length " + p.jpg.length + " >>\nstream\n"); put(p.jpg); put("\nendstream\nendobj\n");
    });
    const xref = len; put("xref\n0 " + next + "\n0000000000 65535 f \n");
    for (let i = 1; i < next; i++) put(("0000000000" + offs[i]).slice(-10) + " 00000 n \n");
    put("trailer\n<< /Size " + next + " /Root 1 0 R >>\nstartxref\n" + xref + "\n%%EOF\n");
    const out = new Uint8Array(len); let o = 0; chunks.forEach(function (c) { out.set(c, o); o += c.length; });
    return out;
  }
  function safe(s) { return String(s || "design").replace(/[^\w\-]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 40) || "design"; }
  function makeFile(scene, kind, abId, title) {
    const lay = layout(scene), abs = lay.scene.artboards, one = abId ? abs.filter(function (a) { return a.id === abId; })[0] : null;
    if (abId && !one) return Promise.reject(new Error("artboard"));
    const base = safe(title) + (one ? "-" + safe(one.name) : "");
    if (kind === "svg") return Promise.resolve({ name: base + ".svg", mime: "image/svg+xml", buf: new TextEncoder().encode(exportSvg(scene, abId)).buffer });
    if (kind === "png") {
      const box = one ? { w: one.w, h: one.h } : lay.box;
      return toCanvas(exportSvg(scene, abId), box.w, box.h, 2).then(function (c) { return blobOf(c, "image/png"); }).then(bytes).then(function (buf) { return { name: base + ".png", mime: "image/png", buf: buf }; });
    }
    const list = one ? [one] : abs;
    if (!list.length) return Promise.reject(new Error("empty"));
    return list.reduce(function (p, a) {
      return p.then(function (acc) {
        return toCanvas(exportSvg(scene, a.id), a.w, a.h, 2).then(function (c) { return blobOf(c, "image/jpeg", 0.92).then(bytes).then(function (b) { acc.push({ w: Math.round(a.w), h: Math.round(a.h), pw: c.width, ph: c.height, jpg: new Uint8Array(b) }); return acc; }); });
      });
    }, Promise.resolve([])).then(function (pages) { return { name: base + ".pdf", mime: "application/pdf", buf: buildPdf(pages).buffer }; });
  }

  // ---- colour help --------------------------------------------------------------------------
  function rgb(h) { if (!h || h === "none") return null; let s = h.replace("#", ""); if (s.length === 3) s = s.replace(/./g, "$&$&"); const n = parseInt(s, 16); return [(n >> 16) & 255, (n >> 8) & 255, n & 255]; }
  function lum(c) { const a = c.map(function (v) { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }); return 0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2]; }
  function ratio(a, b) { const x = rgb(a), y = rgb(b); if (!x || !y) return 21; const l1 = lum(x), l2 = lum(y); return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05); }
  function hex6(h) { if (!h || h === "none") return "#ffffff"; if (h.length === 4) return "#" + h[1] + h[1] + h[2] + h[2] + h[3] + h[3]; return h.toLowerCase(); }

  // ---- the page: theme, styles ---------------------------------------------------------------
  const CSS = [
    ":root{--paper:#faf9f6;--well:#efede8;--ink:#1c1b19;--ink2:#55524c;--ink3:#63605a;--line:rgba(28,27,25,.14);--line3:rgba(28,27,25,.26);--hover:rgba(28,27,25,.04);--active:rgba(28,27,25,.07);--bone:#1c1b19;--onbone:#faf9f6;--ok:#236d4b;--danger:#b4453a;--font:Inter,system-ui,-apple-system,'Segoe UI',Roboto,sans-serif}",
    ":root[data-theme=dark]{--paper:#141413;--well:#1a1a18;--ink:#edebe6;--ink2:#b3b0a8;--ink3:#99968e;--line:rgba(255,250,240,.12);--line3:rgba(255,250,240,.2);--hover:rgba(255,250,240,.05);--active:rgba(255,250,240,.09);--bone:#edebe6;--onbone:#161614;--ok:#6fbf95;--danger:#e0867c}",
    ":root[data-text=large]{font-size:112.5%}:root[data-text=larger]{font-size:125%}",
    "html,body{margin:0;background:var(--paper);color:var(--ink);font-family:var(--font);-webkit-text-size-adjust:100%}",
    "#dc{display:flex;flex-direction:column;min-height:100vh}#dc.edit{height:100vh;min-height:0}",
    ".dccv{position:relative;flex:1 1 auto;min-height:0;overflow:visible;background:var(--well)}.edit .dccv{overflow:auto;overscroll-behavior:contain}",
    ".dcsvg{display:block;overflow:visible;user-select:none;-webkit-user-select:none}#dc:not(.edit) .dcsvg{width:100%;height:auto}",
    ".dcti{fill:var(--ink2)}.dcab{stroke:var(--line3);stroke-width:1;vector-effect:non-scaling-stroke}",
    ".dchit{fill:transparent;stroke:transparent;pointer-events:all}",
    ".edit .dcl{cursor:grab}.edit .dcti{cursor:grab}.edit .dcsvg{touch-action:none}",
    ".dcsel{fill:none;stroke:#2f6fd0;stroke-width:1.5;vector-effect:non-scaling-stroke;pointer-events:none}",
    ".dch{fill:#ffffff;stroke:#2f6fd0;stroke-width:1.5;vector-effect:non-scaling-stroke}",
    ".dcempty{margin:0;padding:48px 16px;text-align:center;color:var(--ink3);font:400 .9375rem/1.4 var(--font)}",
    ".dctb,.dcpp{flex:none;display:flex;flex-wrap:wrap;align-items:center;gap:6px;padding:8px;box-shadow:inset 0 -1px 0 var(--line);background:var(--paper)}",
    ".dcpp{padding-top:6px;padding-bottom:6px;min-height:2.25rem}.dcpp:empty{display:none}",
    ".dcgrp{display:inline-flex;align-items:center;gap:4px;flex-wrap:wrap}.dcgrp+.dcgrp{margin-left:6px;padding-left:10px;box-shadow:inset 1px 0 0 var(--line)}",
    ".dclab{color:var(--ink3);font:600 .75rem/1 var(--font);padding:0 2px}",
    // BUTTON-STYLE.md: 6px corner, 2rem tall, 1px inside line, no pill
    ".dcb{position:relative;height:2rem;min-height:0;padding:0 .625rem;display:inline-flex;align-items:center;justify-content:center;border:0;border-radius:6px;background:transparent;color:var(--ink);font:600 .8125rem/1 var(--font);cursor:pointer;box-shadow:inset 0 0 0 1px var(--line)}",
    ".dcb:hover:not(:disabled){background:var(--hover);box-shadow:inset 0 0 0 1px var(--line3)}.dcb:active:not(:disabled){background:var(--active);transform:translateY(1px)}",
    ".dcb.on{background:var(--active);box-shadow:inset 0 0 0 1px var(--line3)}.dcb:disabled{color:var(--ink3);opacity:.55;cursor:default}",
    ".dcb:focus-visible,.dcin:focus-visible{outline:0;box-shadow:0 0 0 2px var(--paper),0 0 0 4px var(--ink)}",
    ".dcb.sq{width:2rem;padding:0}.dcb svg{width:16px;height:16px;fill:none;stroke:currentColor;stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}",
    ".dcin{height:2rem;box-sizing:border-box;width:4.25rem;padding:0 .5rem;border:0;border-radius:6px;background:var(--paper);color:var(--ink);font:400 .875rem var(--font);box-shadow:inset 0 0 0 1px var(--line3)}.dcin.wide{width:9rem}",
    ".dcsw{width:1.375rem;height:1.375rem;padding:0;border:0;border-radius:4px;cursor:pointer;box-shadow:inset 0 0 0 1px var(--line3)}.dcsw.on{box-shadow:0 0 0 2px var(--paper),0 0 0 3.5px var(--ink)}",
    ".dcsw.none{background:linear-gradient(135deg,transparent 45%,var(--danger) 46% 54%,transparent 55%),var(--paper)}",
    "input.dccol{width:1.625rem;height:1.625rem;padding:0;border:0;background:none;cursor:pointer}",
    ".dcrng{width:5rem;accent-color:var(--ink)}",
    ".dchint{font:600 .75rem/1 var(--font);color:var(--ink3);padding:0 4px}.dchint.low{color:var(--danger)}.dchint.good{color:var(--ok)}",
    "@media (max-width:760px){.dctb,.dcpp{gap:4px;padding:6px}.dcb{height:2.25rem;padding:0 .5rem}.dcb.sq{width:2.25rem}.dcb::after{content:'';position:absolute;top:-4px;bottom:-4px;left:50%;width:max(100%,44px);transform:translateX(-50%)}.dcin{height:2.25rem}.dcgrp+.dcgrp{margin-left:0;padding-left:0;box-shadow:none}.dctb,.dcpp{flex-wrap:nowrap;overflow-x:auto;-webkit-overflow-scrolling:touch;scrollbar-width:none}.dcgrp{flex-wrap:nowrap;flex:none}.dcmsg{display:none}.dclab{white-space:nowrap}}",
    ".dcmsg{flex:1 1 6rem;min-width:0;color:var(--ink3);font:400 .8125rem/1.3 var(--font);padding:0 2px}",
    ".dcta{position:absolute;box-sizing:border-box;margin:0;padding:0;border:0;border-radius:2px;resize:none;overflow:hidden;background:rgba(255,255,255,.92);outline:2px solid var(--ink);font-family:" + FONT + ";white-space:pre-wrap;line-height:1.3}",
  ].join("\n");

  function theme() { if (query.theme === "light" || query.theme === "dark") return query.theme; return matchMedia && matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light"; }
  const ICO = {
    undo: '<path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 0 12h-3"/>', redo: '<path d="M15 14l5-5-5-5"/><path d="M20 9H10a6 6 0 0 0 0 12h3"/>',
    dup: '<rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V6a2 2 0 0 1 2-2h8"/>', del: '<path d="M4 7h16"/><path d="M9 7V4h6v3"/><path d="M6 7l1 13h10l1-13"/>',
    up: '<path d="M12 19V5"/><path d="M6 11l6-6 6 6"/>', down: '<path d="M12 5v14"/><path d="M6 13l6 6 6-6"/>', plus: '<path d="M12 5v14M5 12h14"/>', minus: '<path d="M5 12h14"/>'
  };

  // ---- the page: view, edit ------------------------------------------------------------------
  function start() {
    const host = document.getElementById("dc"), sceneEl = document.getElementById("scene");
    if (!host || !sceneEl) return; // loaded by the app only for MBDesign
    const root = document.documentElement;
    root.setAttribute("data-theme", theme());
    if (query.text === "large" || query.text === "larger") root.setAttribute("data-text", query.text);
    if (!document.querySelector("meta[name=viewport]")) { const mv = document.createElement("meta"); mv.name = "viewport"; mv.content = "width=device-width, initial-scale=1"; document.head.appendChild(mv); }
    const st = document.createElement("style"); st.textContent = CSS; document.head.appendChild(st);
    try { const lk = document.createElement("link"); lk.rel = "stylesheet"; lk.href = "/kit/inter.css"; document.head.appendChild(lk); } catch (e) { /* the system font is fine */ }
    try { matchMedia("(prefers-color-scheme: dark)").addEventListener("change", function () { if (!query.theme) root.setAttribute("data-theme", theme()); }); } catch (e) { /* old browser */ }

    let raw = {}; try { raw = JSON.parse(sceneEl.textContent || "{}"); } catch (e) { raw = {}; }
    const title = (document.title || "").trim();
    let viewScene = clean(raw), work = null, base = "", hist = [], redo = [];
    let editing = false, autofit = true, sel = null, zoom = 1, box = null, drag = null, taEl = null, lastPress = null, pendingEdit = false, openedAt = 0, counter = 0, cv, tb, pp, msgEl, svgEl, ovEl;

    function post(m, tr) { if (window.parent !== window) { try { window.parent.postMessage(m, "*", tr); } catch (e) { /* no parent */ } } }
    const J = function (o) { return JSON.stringify(o); };
    function dirty() { return editing && (J(work) !== base || typing()); }
    function typing() { if (!taEl || !taEl._for) return false; const l = layerOf(taEl._for.a, taEl._for.l); return !!l && taEl.value.slice(0, MAX_TEXT) !== (l.text || ""); }
    function abList() { return (editing ? work : viewScene).artboards.map(function (a) { return { id: a.id, name: a.name }; }); }
    function sendState() { post({ mb: "dc-state", editing: editing, dirty: dirty(), canUndo: editing && hist.length > 0, artboards: abList(), title: title }); }
    function abOf(id) { return work.artboards.filter(function (a) { return a.id === id; })[0]; }
    function layerOf(aid, lid) { const a = abOf(aid); return a ? a.layers.filter(function (l) { return l.id === lid; })[0] : null; }
    function uid(p, used) { let n = ++counter; while (used["" + p + n]) n = ++counter; return p + n; }
    function ids(a) { const o = {}; a.layers.forEach(function (l) { o[l.id] = 1; }); return o; }
    function say(s) { if (msgEl) { msgEl.textContent = s || ""; if (s) setTimeout(function () { if (msgEl && msgEl.textContent === s) msgEl.textContent = ""; }, 3500); } }

    // ---- history: every change keeps a copy, so Undo is exact
    function change(fn) { const before = J(work); fn(); if (J(work) !== before) { hist.push(before); if (hist.length > 100) hist.shift(); redo = []; } render(); refresh(); }
    function undo() { if (!hist.length) return; redo.push(J(work)); work = JSON.parse(hist.pop()); fixSel(); render(); refresh(); }
    function redoIt() { if (!redo.length) return; hist.push(J(work)); work = JSON.parse(redo.pop()); fixSel(); render(); refresh(); }
    function fixSel() { if (sel && (!abOf(sel.a) || (sel.l && !layerOf(sel.a, sel.l)))) sel = null; }

    // ---- view / world
    function worldBox() { const lay = layout(editing ? work : viewScene); const b = lay.box; return { x: b.x, y: b.y, w: Math.max(b.w, 320), h: Math.max(b.h, 240) }; }
    function render() {
      const d = drawScene(editing ? work : viewScene, { titles: true, edit: editing, pre: "p" });
      box = worldBox();
      const svg = d.svg; svg.setAttribute("viewBox", [f1(box.x), f1(box.y), f1(box.w), f1(box.h)].join(" "));
      if (editing) { svg.setAttribute("width", Math.round(box.w * zoom)); svg.setAttribute("height", Math.round(box.h * zoom)); }
      else svg.setAttribute("aria-label", title || t("Design"));
      svg.setAttribute("role", "img");
      if (editing) drawSel(svg);
      if (svgEl && svgEl.parentNode) svgEl.parentNode.replaceChild(svg, svgEl); else cv.insertBefore(svg, cv.firstChild);
      svgEl = svg;
      const empty = cv.querySelector(".dcempty"); if (empty) empty.remove();
      if (!(editing ? work : viewScene).artboards.length) { const p = document.createElement("p"); p.className = "dcempty"; p.textContent = t("Nothing on this canvas yet."); cv.appendChild(p); }
    }
    function selBox() {
      if (!sel) return null; const a = abOf(sel.a); if (!a) return null;
      if (!sel.l) return { x: a.x, y: a.y, w: a.w, h: a.h, ab: true, a: a };
      const l = layerOf(sel.a, sel.l); return l ? { x: a.x + l.x, y: a.y + l.y, w: l.w, h: l.h, l: l, a: a } : null;
    }
    const HANDLES = [["nw", 0, 0], ["n", .5, 0], ["ne", 1, 0], ["e", 1, .5], ["se", 1, 1], ["s", .5, 1], ["sw", 0, 1], ["w", 0, .5]];
    function drawSel(svg) {
      const b = selBox(); if (!b) return;
      const g = el("g", { "class": "dcov" }, svg), hs = (editing && matchMedia("(max-width:760px)").matches ? 12 : 9) / zoom;
      el("rect", { "class": "dcsel" + (b.ab ? " ab" : ""), x: f1(b.x), y: f1(b.y), width: f1(b.w), height: f1(b.h) }, g);
      HANDLES.forEach(function (h) { el("rect", { "class": "dch", "data-h": h[0], x: f1(b.x + b.w * h[1] - hs / 2), y: f1(b.y + b.h * h[2] - hs / 2), width: f1(hs), height: f1(hs), style: "cursor:" + h[0] + "-resize" }, g); });
    }

    // ---- toolbar
    function btn(parent, label, cmd, opts) {
      opts = opts || {};
      const b = document.createElement("button"); b.type = "button"; b.className = "dcb" + (opts.icon ? " sq" : ""); b.setAttribute("data-c", cmd); if (opts.arg) b.setAttribute("data-arg", opts.arg);
      if (opts.icon) { b.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true">' + ICO[opts.icon] + "</svg>"; b.setAttribute("aria-label", label); b.title = label; } else b.textContent = label;
      parent.appendChild(b); return b;
    }
    function grp(parent, label) { const g = document.createElement("span"); g.className = "dcgrp"; g.setAttribute("role", "group"); if (label) { const s = document.createElement("span"); s.className = "dclab"; s.textContent = label; g.appendChild(s); g.setAttribute("aria-label", label); } parent.appendChild(g); return g; }
    function buildToolbar() {
      tb = document.createElement("div"); tb.className = "dctb"; tb.setAttribute("role", "toolbar"); tb.setAttribute("aria-label", t("Edit tools"));
      let g = grp(tb, t("Add")); ["text", "rect", "ellipse", "line"].forEach(function (k) { btn(g, k === "text" ? t("Text") : k === "rect" ? t("Box") : k === "ellipse" ? t("Circle") : t("Line"), "add", { arg: k }); });
      g = grp(tb, t("Artboard")); [["phone", "Phone"], ["laptop", "Laptop"], ["free", "Free size"]].forEach(function (p) { btn(g, t(p[1]), "artboard", { arg: p[0] }); });
      g = grp(tb); btn(g, t("Undo"), "undo", { icon: "undo" }); btn(g, t("Redo"), "redo", { icon: "redo" }); btn(g, t("Duplicate"), "dup", { icon: "dup" }); btn(g, t("Delete"), "del", { icon: "del" });
      btn(g, t("Forward"), "fwd", { icon: "up" }); btn(g, t("Back"), "bwd", { icon: "down" });
      g = grp(tb); btn(g, t("Zoom out"), "zout", { icon: "minus" }); const zl = document.createElement("span"); zl.className = "dclab"; zl.id = "dczl"; g.appendChild(zl); btn(g, t("Zoom in"), "zin", { icon: "plus" }); btn(g, t("Fit"), "fit");
      msgEl = document.createElement("span"); msgEl.className = "dcmsg"; msgEl.setAttribute("role", "status"); tb.appendChild(msgEl);
      pp = document.createElement("div"); pp.className = "dcpp"; pp.setAttribute("aria-label", t("Properties"));
      host.insertBefore(tb, cv); host.insertBefore(pp, cv);
      tb.addEventListener("click", function (ev) { const b = ev.target.closest("[data-c]"); if (b && !b.disabled) act(b.getAttribute("data-c"), b.getAttribute("data-arg")); });
      pp.addEventListener("click", ppClick); pp.addEventListener("input", ppInput); pp.addEventListener("change", ppInput);
    }
    function refresh() {
      if (!tb) return;
      const b = selBox(), ac = work ? work.artboards.length : 0;
      const dis = function (c, v) { const e = tb.querySelector('[data-c="' + c + '"]'); if (e) e.disabled = !!v; };
      dis("undo", !hist.length); dis("redo", !redo.length); dis("dup", !sel); dis("del", !sel); dis("fwd", !sel || !sel.l); dis("bwd", !sel || !sel.l);
      tb.querySelectorAll('[data-c="artboard"]').forEach(function (e) { e.disabled = ac >= MAX_AB; });
      const zl = document.getElementById("dczl"); if (zl) zl.textContent = Math.round(zoom * 100) + "%";
      paintProps(b); sendState();
    }
    function swatches(kind, cur, allowNone) {
      let h = "";
      if (allowNone) h += '<button type="button" class="dcsw none' + (cur === "none" ? " on" : "") + '" data-sw="' + kind + '" data-v="none" aria-label="' + t("None") + '" title="' + t("None") + '"></button>';
      SWATCH.forEach(function (c) { h += '<button type="button" class="dcsw' + (cur && cur !== "none" && hex6(cur) === c ? " on" : "") + '" data-sw="' + kind + '" data-v="' + c + '" style="background:' + c + '" aria-label="' + c + '" title="' + c + '"></button>'; });
      h += '<input type="color" class="dccol" data-col="' + kind + '" value="' + hex6(cur) + '" aria-label="' + t("Custom color") + '" title="' + t("Custom color") + '">';
      return h;
    }
    function numIn(key, label, val, min, max, step) { return '<label class="dclab">' + label + ' <input class="dcin" type="number" data-n="' + key + '" value="' + (Math.round(val * 100) / 100) + '" min="' + min + '" max="' + max + '" step="' + (step || 1) + '"></label>'; }
    function paintProps(b) {
      if (!pp) return;
      if (document.activeElement && pp.contains(document.activeElement) && document.activeElement.matches("input[type=number],input[type=text]")) return; // do not steal focus while typing
      if (!b) { pp.innerHTML = ""; return; }
      let h = "";
      if (b.ab) {
        const a = b.a;
        h += '<span class="dcgrp"><label class="dclab">' + t("Name") + ' <input class="dcin wide" type="text" data-n="name" maxlength="60" value="' + escA(a.name) + '"></label></span>';
        h += '<span class="dcgrp"><span class="dclab">' + t("Fill") + '</span>' + swatches("fill", a.fill || PAPER, false) + "</span>";
        h += '<span class="dcgrp">' + numIn("w", t("Width"), a.w, 120, 4000) + numIn("h", t("Height"), a.h, 120, 4000) + "</span>";
      } else {
        const l = b.l;
        if (l.type === "text") {
          h += '<span class="dcgrp"><span class="dclab">' + t("Color") + '</span>' + swatches("color", l.color || INK, false) + "</span>";
          h += '<span class="dcgrp">' + numIn("size", t("Size"), l.size || 16, 8, 200) + '<button type="button" class="dcb' + (l.weight === "bold" ? " on" : "") + '" data-p="bold" aria-pressed="' + (l.weight === "bold") + '">' + t("Bold") + "</button>";
          ["left", "center", "right"].forEach(function (k) { h += '<button type="button" class="dcb' + ((l.align || "left") === k ? " on" : "") + '" data-p="align" data-v="' + k + '" aria-pressed="' + ((l.align || "left") === k) + '">' + t(k === "left" ? "Left" : k === "center" ? "Center" : "Right") + "</button>"; });
          h += "</span>";
          const bg = bgOf(b.a, l), r = ratio(l.color || INK, bg), big = (l.size || 16) >= 24 || ((l.size || 16) >= 19 && l.weight === "bold"), ok = r >= (big ? 3 : 4.5);
          h += '<span class="dchint ' + (ok ? "good" : "low") + '" role="status">' + (ok ? t("Contrast is good") : t("Contrast is low")) + " · " + (Math.round(r * 10) / 10) + ":1</span>";
        } else if (l.type === "line") {
          h += '<span class="dcgrp"><span class="dclab">' + t("Outline") + '</span>' + swatches("stroke", l.stroke || INK, false) + "</span>" + '<span class="dcgrp">' + numIn("strokeWidth", t("Size"), l.strokeWidth != null ? l.strokeWidth : 2, 0, 40) + "</span>";
        } else if (l.type !== "image") {
          h += '<span class="dcgrp"><span class="dclab">' + t("Fill") + '</span>' + swatches("fill", l.fill || SOFT, true) + "</span>";
          h += '<span class="dcgrp"><span class="dclab">' + t("Outline") + '</span>' + swatches("stroke", l.stroke || "none", true) + "</span>";
          if (l.type === "rect") h += '<span class="dcgrp">' + numIn("radius", t("Corner"), l.radius || 0, 0, 500) + "</span>";
        }
        h += '<span class="dcgrp"><label class="dclab">' + t("Opacity") + ' <input class="dcrng" type="range" data-n="opacity" min="0" max="1" step="0.05" value="' + (l.opacity != null ? l.opacity : 1) + '"></label></span>';
        h += '<span class="dcgrp">' + numIn("w", t("Width"), l.w, 8, 4000) + numIn("h", t("Height"), l.h, 8, 4000) + "</span>";
      }
      pp.innerHTML = h;
    }
    function escA(s) { return String(s).replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;"); }
    // the colour a text sits on: the top box under its middle, or the artboard
    function bgOf(a, tl) {
      const cx = tl.x + tl.w / 2, cy = tl.y + tl.h / 2; let bg = a.fill && a.fill !== "none" ? a.fill : PAPER;
      for (let i = 0; i < a.layers.length; i++) { const l = a.layers[i]; if (l === tl) break; if ((l.type === "rect" || l.type === "ellipse") && l.fill !== "none" && cx >= l.x && cx <= l.x + l.w && cy >= l.y && cy <= l.y + l.h) bg = l.fill || SOFT; }
      return bg;
    }
    function target() { if (!sel) return null; return sel.l ? layerOf(sel.a, sel.l) : abOf(sel.a); }
    function setProp(k, v, merge) {
      const o = target(); if (!o) return;
      change(function () {
        if (v === null || v === undefined) delete o[k]; else o[k] = v;
        if (o.w !== undefined && sel.l) { o.w = Math.max(8, o.w); o.h = Math.max(8, o.h); }
        if (sel.l && o.type === "text" && (k === "size" || k === "weight")) o.h = Math.max(o.h, textNeed(o));
      });
    }
    function ppClick(ev) {
      const s = ev.target.closest("[data-sw]"), p = ev.target.closest("[data-p]");
      if (s) { const k = s.getAttribute("data-sw"), v = s.getAttribute("data-v"); setProp(k, v); }
      else if (p) { const o = target(); if (!o) return; if (p.getAttribute("data-p") === "bold") setProp("weight", o.weight === "bold" ? "normal" : "bold"); else setProp("align", p.getAttribute("data-v")); }
    }
    function ppInput(ev) {
      const c = ev.target.getAttribute("data-col"), n = ev.target.getAttribute("data-n");
      if (c) { setProp(c, ev.target.value); return; }
      if (!n) return;
      const o = target(); if (!o) return;
      if (n === "name") { if (ev.type === "change") setProp("name", ev.target.value.trim().slice(0, 60) || o.name); return; }
      if (ev.type !== "change" && n !== "opacity") return; // a typed number counts when you leave the box
      const ab = !sel.l, lim = { w: ab ? [120, 4000] : [8, 4000], h: ab ? [120, 4000] : [8, 4000], size: [8, 200], strokeWidth: [0, 40], radius: [0, 500], opacity: [0, 1] }[n];
      let v = parseFloat(ev.target.value); if (!isFinite(v)) { refresh(); return; }
      v = Math.max(lim[0], Math.min(lim[1], v)); setProp(n, n === "opacity" ? Math.round(v * 100) / 100 : Math.round(v));
    }

    // ---- acting
    function selArtboard() { return (sel && abOf(sel.a)) || work.artboards[0] || null; }
    function act(c, arg) {
      if (c === "undo") return undo(); if (c === "redo") return redoIt();
      if (c === "zin") return setZoom(zoom * 1.25); if (c === "zout") return setZoom(zoom / 1.25); if (c === "fit") return fitZoom();
      if (c === "add") return addLayer(arg); if (c === "artboard") return addArtboard(arg);
      if (c === "dup") return dup(); if (c === "del") return del();
      if (c === "fwd" || c === "bwd") return order(c === "fwd" ? 1 : -1);
    }
    function addArtboard(kind) {
      if (work.artboards.length >= MAX_AB) { say(t("This canvas is full. Split it in two designs.")); return; }
      const p = PRESETS[kind] || PRESETS.free; let x = 0, y = 0;
      if (work.artboards.length) { x = Math.max.apply(null, work.artboards.map(function (a) { return a.x + a.w; })) + GAP; y = Math.min.apply(null, work.artboards.map(function (a) { return a.y; })); }
      const used = {}; work.artboards.forEach(function (a) { used[a.id] = 1; });
      const id = uid("a", used), n = work.artboards.length + 1;
      change(function () { work.artboards.push({ id: id, name: t(kind === "phone" ? "Phone" : kind === "laptop" ? "Laptop" : "Free size") + " " + n, x: x, y: y, w: p[0], h: p[1], layers: [] }); sel = { a: id, l: null }; });
      keepVisible();
    }
    function addLayer(kind) {
      let a = selArtboard();
      if (!a) { addArtboard("laptop"); a = work.artboards[0]; }
      if (a.layers.length >= MAX_LAYERS) { say(t("This canvas is full. Split it in two designs.")); return; }
      const dim = { text: [Math.min(240, a.w - 20), 32], rect: [Math.min(160, a.w - 20), 100], ellipse: [Math.min(120, a.w - 20), 120], line: [Math.min(160, a.w - 20), 8] }[kind];
      const w = Math.max(8, dim[0]), h = dim[1], id = uid("l", ids(a));
      const l = { id: id, type: kind, x: Math.round(Math.max(0, (a.w - w) / 2)), y: Math.round(Math.max(0, Math.min(a.h - h, a.h / 2 - h / 2 + a.layers.length * 12 % 80))), w: w, h: h };
      if (kind === "text") { l.text = t("Text"); l.size = 20; }
      const aid = a.id;
      change(function () { abOf(aid).layers.push(l); sel = { a: aid, l: id }; });
      keepVisible();
      if (kind === "text") setTimeout(retype, 0);
    }
    function dup() {
      const b = selBox(); if (!b) return;
      if (b.ab) { if (work.artboards.length >= MAX_AB) { say(t("This canvas is full. Split it in two designs.")); return; } const used = {}; work.artboards.forEach(function (a) { used[a.id] = 1; }); const nid = uid("a", used), c = JSON.parse(J(b.a)); c.id = nid; c.name = (c.name + " 2").slice(0, 60); c.x = Math.max.apply(null, work.artboards.map(function (a) { return a.x + a.w; })) + GAP; c.y = b.a.y; change(function () { work.artboards.push(c); sel = { a: nid, l: null }; }); keepVisible(); return; }
      const a = b.a; if (a.layers.length >= MAX_LAYERS) { say(t("This canvas is full. Split it in two designs.")); return; }
      const nid = uid("l", ids(a)), c = JSON.parse(J(b.l)); c.id = nid; c.x += 16; c.y += 16;
      change(function () { a.layers.push(c); sel = { a: a.id, l: nid }; });
    }
    function del() {
      if (!sel) return; const aid = sel.a, lid = sel.l;
      change(function () { if (lid) { const a = abOf(aid); a.layers = a.layers.filter(function (l) { return l.id !== lid; }); sel = { a: aid, l: null }; } else { work.artboards = work.artboards.filter(function (a) { return a.id !== aid; }); sel = null; } });
    }
    function order(dir) {
      if (!sel || !sel.l) return; const a = abOf(sel.a), i = a.layers.findIndex(function (l) { return l.id === sel.l; }), j = i + dir;
      if (j < 0 || j >= a.layers.length) return;
      change(function () { const x = a.layers[i]; a.layers[i] = a.layers[j]; a.layers[j] = x; });
    }
    function nudge(dx, dy) {
      const o = target(); if (!o) return;
      change(function () { o.x = Math.round(Math.max(-1e5, Math.min(1e5, o.x + dx))); o.y = Math.round(Math.max(-1e5, Math.min(1e5, o.y + dy))); });
    }
    // ---- zoom
    function setZoom(z, keepCenter) {
      const ow = cv.scrollWidth, oh = cv.scrollHeight, cx = (cv.scrollLeft + cv.clientWidth / 2) / (ow || 1), cy = (cv.scrollTop + cv.clientHeight / 2) / (oh || 1);
      autofit = false; zoom = Math.max(0.1, Math.min(4, z)); render(); refresh();
      cv.scrollLeft = cx * cv.scrollWidth - cv.clientWidth / 2; cv.scrollTop = cy * cv.scrollHeight - cv.clientHeight / 2;
    }
    function fitZoom(manual) {
      if (manual !== false) autofit = true;
      const b = worldBox(), pw = cv.clientWidth - 16, ph = cv.clientHeight - 16, a = work && work.artboards.length ? selArtboard() : null;
      if (a && matchMedia("(max-width:760px)").matches && work.artboards.length > 1) { // a phone: fit the artboard you are on, not the whole canvas
        zoom = Math.max(0.1, Math.min(2, pw / (a.w + 32))); render(); refresh(); cv.scrollLeft = Math.max(0, (a.x - 16 - box.x) * zoom); cv.scrollTop = Math.max(0, (a.y - TITLE - box.y) * zoom); return;
      }
      zoom = Math.max(0.1, Math.min(2, pw / b.w, ph / b.h)); render(); refresh(); cv.scrollLeft = 0; cv.scrollTop = 0;
    }
    function keepVisible() {
      const b = selBox(); if (!b || !cv) return;
      const x = (b.x - box.x) * zoom, y = (b.y - box.y) * zoom, w = b.w * zoom, h = b.h * zoom;
      if (x < cv.scrollLeft || x + w > cv.scrollLeft + cv.clientWidth) cv.scrollLeft = x + w / 2 - cv.clientWidth / 2;
      if (y < cv.scrollTop || y + h > cv.scrollTop + cv.clientHeight) cv.scrollTop = y + h / 2 - cv.clientHeight / 2;
    }

    // ---- pointer: select, move, resize, pan
    function world(ev) { const r = svgEl.getBoundingClientRect(); return { x: box.x + (ev.clientX - r.left) / zoom, y: box.y + (ev.clientY - r.top) / zoom }; }
    function onDown(ev) {
      if (!editing || ev.button > 0) return;
      if (taEl) commitText();
      const now = Date.now();
      // A second press on the selected text layer, in the same spot, is a double press (mouse or finger): the words open when the press ends.
      // This is checked first, because the first press has already drawn the handles, and a handle can sit right under the second one.
      if (sel && sel.l && lastPress && lastPress.id === sel.l && now - lastPress.at < 450 && Math.abs(ev.clientX - lastPress.x) < 10 && Math.abs(ev.clientY - lastPress.y) < 10) {
        const lo = layerOf(sel.a, sel.l);
        if (lo && lo.type === "text") { lastPress = null; drag = null; pendingEdit = true; return cap(ev); }
      }
      const tg = ev.target, h = tg.closest && tg.closest("[data-h]");
      if (h && sel) { const b = selBox(); drag = { kind: "resize", h: h.getAttribute("data-h"), sx: ev.clientX, sy: ev.clientY, b: { x: b.x, y: b.y, w: b.w, h: b.h }, before: J(work), moved: false, pid: ev.pointerId }; return cap(ev); }
      const l = tg.closest && tg.closest("[data-l]"), ti = tg.closest && tg.closest("[data-abt]"), a = tg.closest && tg.closest("[data-a]");
      if (l && a) { sel = { a: a.getAttribute("data-a"), l: l.getAttribute("data-l") }; const o = layerOf(sel.a, sel.l); drag = { kind: "move", sx: ev.clientX, sy: ev.clientY, ox: o.x, oy: o.y, before: J(work), moved: false, pid: ev.pointerId }; }
      else if (ti || a) { sel = { a: (ti || a).getAttribute(ti ? "data-abt" : "data-a"), l: null }; const o = abOf(sel.a); drag = { kind: "move", sx: ev.clientX, sy: ev.clientY, ox: o.x, oy: o.y, before: J(work), moved: false, pid: ev.pointerId }; }
      else { sel = null; drag = { kind: "pan", sx: ev.clientX, sy: ev.clientY, l: cv.scrollLeft, t: cv.scrollTop, pid: ev.pointerId }; }
      render(); refresh(); cap(ev);
      lastPress = l && sel && sel.l ? { id: sel.l, at: now, x: ev.clientX, y: ev.clientY } : null;
    }
    function cap(ev) { try { cv.setPointerCapture(ev.pointerId); } catch (e) { /* fine */ } ev.preventDefault(); }
    function onMove(ev) {
      if (!drag) return;
      if (drag.kind === "pan") { cv.scrollLeft = drag.l - (ev.clientX - drag.sx); cv.scrollTop = drag.t - (ev.clientY - drag.sy); return; }
      const dx = (ev.clientX - drag.sx) / zoom, dy = (ev.clientY - drag.sy) / zoom;
      if (!drag.moved && Math.abs(dx * zoom) + Math.abs(dy * zoom) < 4) return;
      drag.moved = true; lastPress = null; const o = target(); if (!o) return;
      if (drag.kind === "move") { o.x = Math.round(drag.ox + dx); o.y = Math.round(drag.oy + dy); }
      else {
        const b = drag.b, hh = drag.h; let x = b.x, y = b.y, w = b.w, h = b.h; const min = sel.l ? 8 : 120;
        if (hh.indexOf("e") >= 0) w = Math.max(min, b.w + dx); if (hh.indexOf("s") >= 0) h = Math.max(min, b.h + dy);
        if (hh.indexOf("w") >= 0) { w = Math.max(min, b.w - dx); x = b.x + b.w - w; } if (hh.indexOf("n") >= 0) { h = Math.max(min, b.h - dy); y = b.y + b.h - h; }
        const a = abOf(sel.a);
        o.w = Math.min(4000, Math.round(w)); o.h = Math.min(4000, Math.round(h));
        if (sel.l) { o.x = Math.round(x - a.x); o.y = Math.round(y - a.y); } else { o.x = Math.round(x); o.y = Math.round(y); }
      }
      if (!drag.raf) drag.raf = requestAnimationFrame(function () { if (drag) drag.raf = 0; render(); });
      ev.preventDefault();
    }
    function onUp() {
      if (pendingEdit) { pendingEdit = false; setTimeout(retype, 0); return; } // after the press has fully ended, so nothing takes the focus back
      if (!drag) return; const d = drag; drag = null; if (d.raf) cancelAnimationFrame(d.raf);
      if (d.kind !== "pan" && d.moved) { if (J(work) !== d.before) { hist.push(d.before); redo = []; } }
      render(); refresh();
    }
    // ---- typing in a text layer: a plain text area over it (never an editable HTML element)
    function retype() {
      if (!editing || !sel || !sel.l) return; const l = layerOf(sel.a, sel.l), a = abOf(sel.a); if (!l || l.type !== "text") return;
      if (taEl && taEl._for && taEl._for.a === sel.a && taEl._for.l === sel.l) { taEl.focus(); return; } // already open on this layer (a double press can ask twice)
      commitText();
      const ta = document.createElement("textarea"); ta.className = "dcta"; ta.maxLength = MAX_TEXT; ta.value = l.text || ""; ta.setAttribute("aria-label", t("Change the words"));
      const left = (a.x + l.x - box.x) * zoom, top = (a.y + l.y - box.y) * zoom;
      ta.style.left = left + "px"; ta.style.top = top + "px"; ta.style.width = Math.max(60, l.w * zoom) + "px"; ta.style.height = Math.max(24, Math.max(l.h, textNeed(l)) * zoom) + "px";
      ta.style.fontSize = (l.size || 16) * zoom + "px"; ta.style.fontWeight = l.weight === "bold" ? 700 : 400; ta.style.color = l.color || INK; ta.style.textAlign = l.align || "left";
      ta._for = { a: sel.a, l: sel.l }; cv.appendChild(ta); taEl = ta; openedAt = Date.now(); ta.focus(); ta.select();
      ta.addEventListener("keydown", function (ev) { if (ev.key === "Escape") { ev.preventDefault(); ev.stopPropagation(); closeText(); sendState(); } else if (ev.key === "Enter" && (ev.ctrlKey || ev.metaKey)) { ev.preventDefault(); commitText(); } ev.stopPropagation(); });
      ta.addEventListener("blur", function () { setTimeout(function () { if (taEl === ta) commitText(); }, 0); }); // only this box: a late blur of an older box must not close the new one
      ta.addEventListener("input", sendState);
    }
    function closeText() { if (taEl) { const x = taEl; taEl = null; if (x.parentNode) x.parentNode.removeChild(x); } }
    function commitText() {
      if (!taEl) return; const ta = taEl, f = ta._for, v = ta.value.slice(0, MAX_TEXT); taEl = null; if (ta.parentNode) ta.parentNode.removeChild(ta);
      const l = layerOf(f.a, f.l); if (!l || v === (l.text || "")) { sendState(); return; }
      change(function () { l.text = v; l.h = Math.max(l.h, textNeed(l)); });
    }
    // ---- keys
    document.addEventListener("keydown", function (ev) {
      if (!editing) return; const k = ev.key, mod = ev.ctrlKey || ev.metaKey, tag = (ev.target && ev.target.tagName) || "";
      if (taEl) return;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      if (k === "Escape") { if (sel) { sel = null; render(); refresh(); } return; }
      if (mod && (k === "z" || k === "Z")) { ev.preventDefault(); ev.shiftKey ? redoIt() : undo(); return; }
      if (mod && (k === "y" || k === "Y")) { ev.preventDefault(); redoIt(); return; }
      if (mod && (k === "d" || k === "D")) { ev.preventDefault(); dup(); return; }
      if (mod && (k === "=" || k === "+")) { ev.preventDefault(); setZoom(zoom * 1.25); return; }
      if (mod && k === "-") { ev.preventDefault(); setZoom(zoom / 1.25); return; }
      if (mod && k === "0") { ev.preventDefault(); fitZoom(); return; }
      if (mod) return;
      if (k === "Delete" || k === "Backspace") { if (sel) { ev.preventDefault(); del(); } return; }
      if (k === "Enter") { if (sel && sel.l && tag !== "BUTTON") { ev.preventDefault(); retype(); } return; }
      if (k === "[") { ev.preventDefault(); order(-1); return; } if (k === "]") { ev.preventDefault(); order(1); return; }
      if (/^Arrow(Left|Right|Up|Down)$/.test(k) && sel) { ev.preventDefault(); const d = ev.shiftKey ? 10 : 1; nudge(k === "ArrowLeft" ? -d : k === "ArrowRight" ? d : 0, k === "ArrowUp" ? -d : k === "ArrowDown" ? d : 0); return; }
      if (tag === "BUTTON") return;
      const add = { t: "text", r: "rect", o: "ellipse", l: "line" }[k.toLowerCase()]; if (add && !ev.shiftKey) { ev.preventDefault(); addLayer(add); }
    });

    // ---- entering and leaving edit mode
    function enter() {
      if (editing) return;
      work = JSON.parse(J(viewScene)); base = J(work); hist = []; redo = []; sel = null; editing = true; zoom = 1; autofit = true;
      host.className = "edit"; if (!tb) { buildToolbar(); } tb.style.display = ""; pp.style.display = "";
      render(); fitZoom(); refresh();
      post({ mb: "dc-size", w: f1(box.w), h: f1(box.h), tb: tb.offsetHeight });
    }
    function leave(keepNew) {
      commitText(); closeText();
      if (keepNew) viewScene = work;
      editing = false; sel = null; hist = []; redo = []; drag = null; host.className = ""; if (tb) { tb.style.display = "none"; pp.style.display = "none"; }
      render(); post({ mb: "dc-size", w: f1(box.w), h: f1(box.h), tb: 0 }); sendState();
    }
    function exportNow(kind, ab) {
      makeFile(viewScene, kind, ab || null, title).then(function (f) { post({ mb: "dc-file", name: f.name, mime: f.mime, buf: f.buf }, [f.buf]); }).catch(function () { post({ mb: "dc-file-error", kind: kind }); });
    }
    addEventListener("message", function (ev) {
      if (ev.source !== window.parent) return;
      const m = ev.data; if (!m || m.mb !== "dc") return;
      if (m.cmd === "edit") enter();
      else if (m.cmd === "cancel") { if (editing) leave(false); }
      else if (m.cmd === "done") { if (!editing) return; commitText(); post({ mb: "dc-save", scene: JSON.parse(J(work)) }); }
      else if (m.cmd === "saved") { if (editing) leave(true); }
      else if (m.cmd === "export") { if (!editing && (m.kind === "png" || m.kind === "svg" || m.kind === "pdf")) exportNow(m.kind, typeof m.ab === "string" ? m.ab : null); }
    });

    // ---- build the page
    host.innerHTML = ""; cv = document.createElement("div"); cv.className = "dccv"; host.appendChild(cv);
    cv.addEventListener("pointerdown", onDown); cv.addEventListener("pointermove", onMove); cv.addEventListener("pointerup", onUp);
    cv.addEventListener("pointercancel", function () { pendingEdit = false; if (drag && drag.kind !== "pan" && drag.before) { work = JSON.parse(drag.before); } drag = null; render(); refresh(); });
    // A real double click arrives as two presses (handled in onDown). This is the fallback for a browser that sends it as one gesture; it never re-opens a box that just opened.
    cv.addEventListener("dblclick", function (ev) {
      if (!editing || taEl || Date.now() - openedAt < 700) return;
      const hit = (document.elementsFromPoint ? document.elementsFromPoint(ev.clientX, ev.clientY) : [ev.target]).filter(function (e) { return e.closest && e.closest("[data-l]"); })[0];
      if (hit && sel && sel.l) { const lo = layerOf(sel.a, sel.l); if (lo && lo.type === "text") retype(); }
    });
    cv.addEventListener("wheel", function (ev) { if (editing && (ev.ctrlKey || ev.metaKey)) { ev.preventDefault(); setZoom(zoom * (ev.deltaY < 0 ? 1.1 : 1 / 1.1)); } }, { passive: false });
    addEventListener("resize", function () { if (editing && autofit && !drag) fitZoom(false); });
    window.MBDesignPage = { enter: enter, state: function () { return { editing: editing, work: work, sel: sel, zoom: zoom }; } }; // a test door for the page itself (no network, no effect on the app)
    render(); post({ mb: "dc-size", w: f1(box.w), h: f1(box.h), tb: 0 }); sendState();
  }

  window.MBDesign = { layout: layout, svg: svgString, clean: clean, exportSvg: exportSvg, file: makeFile };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start); else start();
})();
