/* Whiteboard kit (MIT). Draws a Bot's scene (JSON in <script type="application/json" id="scene">) as an SVG diagram.
   Runs inside the sandboxed board frame: no network, no same-origin. Labels are only ever set as text, never as HTML.
   The app can also load this file to draw thumbnails: window.MBWhiteboard = { layout(scene), svg(scene, { mini }) }.
   Edit mode starts when the app posts { mb: "wb", cmd: "edit" }; see the messages at the end of this file. */
(function () {
  "use strict";
  var NS = "http://www.w3.org/2000/svg";
  var MAX_NODES = 60, MAX_EDGES = 120, MAX_TEXT = 200;
  var FS = 14, LH = 17, SFS = 11.5, SLH = 14, PADX = 14, PADY = 10, GAP_X = 48, GAP_Y = 56, PAD = 40;

  // ---- words (Spanish-ready: English is the key; the app sends ?lang=es when it has Spanish) ----
  var WORDS = { es: {
    "Box": "Cuadro", "Note": "Nota", "Text": "Texto", "Arrow": "Flecha", "Delete": "Borrar", "Undo": "Deshacer",
    "Done": "Listo", "Waiting": "En espera", "Problem": "Problema",
    "Nothing on this board yet.": "Aún no hay nada en esta pizarra.",
    "Tap a box, then another.": "Toca un cuadro y luego otro.",
    "This board is full. Split it in two boards.": "Esta pizarra está llena. Divídela en dos pizarras.",
    "Edit tools": "Herramientas de edición", "Whiteboard": "Pizarra", "Change the words": "Cambiar el texto"
  } };
  var query = (function () { var o = {}; (location.search || "").replace(/^\?/, "").split("&").forEach(function (p) { var i = p.indexOf("="); if (p) o[decodeURIComponent(i < 0 ? p : p.slice(0, i))] = i < 0 ? "" : decodeURIComponent(p.slice(i + 1)); }); return o; })();
  function t(s) { var d = WORDS[query.lang]; return (d && d[s]) || s; }

  // ---- reading the scene --------------------------------------------------------------------
  var TYPES = { box: 1, diamond: 1, note: 1, text: 1 }, STATUSES = { none: 1, done: 1, waiting: 1, problem: 1 };
  function num(v, lo, hi) { v = +v; return isFinite(v) ? Math.max(lo, Math.min(hi, v)) : null; }
  // A tolerant copy: the server has already checked the scene, so this only guards the drawing.
  function clean(scene) {
    var out = { v: 1, dir: scene && scene.dir === "right" ? "right" : "down", nodes: [], edges: [] }, seen = {};
    var ns = scene && Array.isArray(scene.nodes) ? scene.nodes : [], es = scene && Array.isArray(scene.edges) ? scene.edges : [];
    ns.forEach(function (n) {
      if (!n || typeof n.id !== "string" || seen[n.id] || out.nodes.length >= MAX_NODES) return;
      seen[n.id] = 1;
      var c = { id: n.id, type: TYPES[n.type] ? n.type : "box", text: String(n.text == null ? "" : n.text).trim().slice(0, MAX_TEXT), status: STATUSES[n.status] ? n.status : "none" };
      var x = num(n.x, -1e5, 1e5), y = num(n.y, -1e5, 1e5), w = num(n.w, 24, 800), h = num(n.h, 24, 800);
      if (x != null && y != null) { c.x = x; c.y = y; }
      if (w != null) c.w = w; if (h != null) c.h = h;
      out.nodes.push(c);
    });
    var eseen = {};
    es.forEach(function (e, i) {
      if (!e || !seen[e.from] || !seen[e.to] || e.from === e.to || out.edges.length >= MAX_EDGES) return;
      var id = typeof e.id === "string" && e.id && !eseen[e.id] ? e.id : "e" + (i + 1) + "_";
      while (eseen[id]) id += "_";
      eseen[id] = 1;
      var c = { id: id, from: e.from, to: e.to }; if (e.text) c.text = String(e.text).trim().slice(0, MAX_TEXT);
      out.edges.push(c);
    });
    return out;
  }

  // ---- measuring text without a browser: the same numbers everywhere, so the app and the frame agree ----
  var NARROW = "il.,;:'!|ftjrI ()[]/\\-", WIDE = "mwMW@%";
  function cw(ch) { return NARROW.indexOf(ch) >= 0 ? (ch === " " ? .28 : .32) : WIDE.indexOf(ch) >= 0 ? .85 : ch >= "A" && ch <= "Z" ? .66 : ch >= "0" && ch <= "9" ? .58 : .55; }
  function textW(s, fs) { var w = 0; for (var i = 0; i < s.length; i++) w += cw(s.charAt(i)); return w * fs; }
  function wrap(text, maxW, fs) {
    var words = String(text).split(/\s+/).filter(Boolean), lines = [], cur = "";
    if (!words.length) return [""];
    words.forEach(function (wd) {
      while (textW(wd, fs) > maxW && wd.length > 1) { // a word longer than the line is cut
        var k = wd.length; while (k > 1 && textW(wd.slice(0, k), fs) > maxW) k--;
        if (cur) { lines.push(cur); cur = ""; }
        lines.push(wd.slice(0, k)); wd = wd.slice(k);
      }
      var tryIt = cur ? cur + " " + wd : wd;
      if (cur && textW(tryIt, fs) > maxW) { lines.push(cur); cur = wd; } else cur = tryIt;
    });
    if (cur) lines.push(cur);
    return lines;
  }
  function statusWord(s) { return s === "done" ? t("Done") : s === "waiting" ? t("Waiting") : s === "problem" ? t("Problem") : ""; }

  // Size of one node (its own w and h win; a box grows only if its words do not fit).
  function measure(n, f) {
    var fs = FS * f, lh = LH * f, hasSt = n.status && n.status !== "none", stH = hasSt ? SLH * f + 3 : 0, inner, lines, tw = 0, th, w = n.w, h = n.h;
    if (n.type === "diamond") inner = w ? Math.max(20, w / 2 - 8) : 112 * f;
    else if (n.type === "text") inner = (w || 240) - 12;
    else inner = (w || 208) - 2 * PADX;
    lines = wrap(n.text, inner, fs);
    lines.forEach(function (l) { tw = Math.max(tw, textW(l, fs)); });
    if (hasSt) tw = Math.max(tw, textW(statusWord(n.status), SFS * f));
    th = lines.length * lh + stH;
    if (n.type === "diamond") { w = w || Math.max(112, 2 * tw + 16); h = Math.max(h || 0, Math.max(h ? 0 : 76, 2 * th + 12)); }
    else if (n.type === "text") { w = w || Math.max(40, tw + 12); h = Math.max(h || 0, th + 8); }
    else { w = w || Math.max(96, Math.min(208, tw + 2 * PADX)); h = Math.max(h || 0, h ? th + 8 : Math.max(48, th + 2 * PADY)); }
    return { w: Math.round(w), h: Math.round(h), lines: lines, th: th, stH: stH };
  }

  // ---- layout: nodes that have x and y stay put; the rest are placed in layers along dir --------
  function layout(scene, opts) {
    var f = (opts && opts.f) || 1, sc = clean(scene), dir = sc.dir, nodes = sc.nodes.map(function (n) {
      var m = measure(n, f), c = { id: n.id, type: n.type, text: n.text, status: n.status, w: m.w, h: m.h, lines: m.lines, th: m.th, placed: n.x != null };
      if (c.placed) { c.x = n.x; c.y = n.y; }
      return c;
    });
    var idx = {}; nodes.forEach(function (n, i) { idx[n.id] = i; });
    var free = nodes.filter(function (n) { return !n.placed; });
    if (free.length) placeFree(free, sc.edges, dir, nodes.some(function (n) { return n.placed; }), nodes);
    var edges = sc.edges.map(function (e) { return { id: e.id, from: e.from, to: e.to, text: e.text || "" }; });
    return { v: 1, dir: dir, nodes: nodes, edges: edges, byId: function (id) { return nodes[idx[id]]; }, bounds: boundsOf(nodes), f: f };
  }
  function placeFree(free, edges, dir, hasFixed, all) {
    var ix = {}; free.forEach(function (n, i) { ix[n.id] = i; });
    var out = free.map(function () { return []; }), inn = free.map(function () { return []; });
    edges.forEach(function (e) { if (ix[e.from] != null && ix[e.to] != null) { out[ix[e.from]].push(ix[e.to]); inn[ix[e.to]].push(ix[e.from]); } });
    var state = free.map(function () { return 0; }), back = {};
    function dfs(u) { state[u] = 1; out[u].forEach(function (v) { if (state[v] === 1) back[u + ">" + v] = 1; else if (state[v] === 0) dfs(v); }); state[u] = 2; }
    free.forEach(function (n, i) { if (!inn[i].length && !state[i]) dfs(i); });
    free.forEach(function (n, i) { if (!state[i]) dfs(i); });
    var rank = free.map(function () { return 0; });
    for (var it = 0; it < free.length; it++) {
      var ch = false;
      free.forEach(function (n, u) { out[u].forEach(function (v) { if (!back[u + ">" + v] && rank[v] < rank[u] + 1) { rank[v] = rank[u] + 1; ch = true; } }); });
      if (!ch) break;
    }
    var maxR = 0; rank.forEach(function (r, i) { if (out[i].length || inn[i].length) maxR = Math.max(maxR, r); });
    var linked = false; free.forEach(function (n, i) { if (out[i].length || inn[i].length) linked = true; });
    if (linked) { var lone = maxR + 1, any = false; free.forEach(function (n, i) { if (!out[i].length && !inn[i].length) { rank[i] = lone; any = true; } }); if (any) maxR = lone; }
    else { maxR = 0; }
    var rows = []; for (var r = 0; r <= maxR; r++) rows.push([]);
    free.forEach(function (n, i) { rows[rank[i]].push(i); });
    var pos = {}; rows.forEach(function (row) { row.forEach(function (i, k) { pos[i] = k; }); });
    for (var pass = 0; pass < 3; pass++) {
      for (var rr = 1; rr <= maxR; rr++) {
        var bc = {}; rows[rr].forEach(function (i) { var ps = inn[i].filter(function (p) { return rank[p] === rr - 1 && !back[p + ">" + i]; }); bc[i] = ps.length ? ps.reduce(function (s, p) { return s + pos[p]; }, 0) / ps.length : pos[i]; });
        rows[rr].sort(function (a, b) { return bc[a] - bc[b] || pos[a] - pos[b]; });
        rows[rr].forEach(function (i, k) { pos[i] = k; });
      }
    }
    var down = dir !== "right", gapA = down ? GAP_Y : GAP_X + 24, gapC = down ? GAP_X : GAP_Y - 16, a = 0, mid = {};
    var cs = function (n) { return down ? n.w : n.h; };
    rows.forEach(function (row, r) {
      var thick = 0, total = -gapC;
      row.forEach(function (i) { var n = free[i]; thick = Math.max(thick, down ? n.h : n.w); total += cs(n) + gapC; });
      // sit under the parents when there are some, keeping the order and a gap between neighbours
      var want = row.map(function (i) { var ps = inn[i].filter(function (p) { return rank[p] < r && mid[p] != null && !back[p + ">" + i]; }); return ps.length ? ps.reduce(function (s, p) { return s + mid[p]; }, 0) / ps.length : null; });
      var centres = [], c = -total / 2;
      if (want.some(function (w) { return w != null; })) {
        var prevEnd = -Infinity, known = want.filter(function (w) { return w != null; }), fallback = known.reduce(function (s, w) { return s + w; }, 0) / known.length;
        row.forEach(function (i, k) { var w = want[k] != null ? want[k] : (centres.length ? centres[k - 1] + cs(free[row[k - 1]]) / 2 + gapC + cs(free[i]) / 2 : fallback); var left = Math.max(w - cs(free[i]) / 2, prevEnd + gapC); centres.push(left + cs(free[i]) / 2); prevEnd = left + cs(free[i]); });
        var dev = 0, cnt = 0; want.forEach(function (w, k) { if (w != null) { dev += w - centres[k]; cnt++; } }); var sh = cnt ? dev / cnt : 0;
        centres = centres.map(function (x) { return x + sh; });
      } else row.forEach(function (i) { centres.push(c + cs(free[i]) / 2); c += cs(free[i]) + gapC; });
      row.forEach(function (i, k) {
        var n = free[i], as = down ? n.h : n.w, aa = a + (thick - as) / 2, cc = centres[k] - cs(n) / 2; mid[i] = centres[k];
        n.x = Math.round(down ? cc : aa); n.y = Math.round(down ? aa : cc);
      });
      a += thick + gapA;
    });
    var fb = boundsOf(free), fixed = all.filter(function (n) { return n.placed; });
    var dx = 0, dy = 0;
    if (hasFixed) { var xb = boundsOf(fixed); if (down) { dx = xb.x - fb.x; dy = xb.y + xb.h + GAP_Y - fb.y; } else { dx = xb.x + xb.w + GAP_X - fb.x; dy = xb.y - fb.y; } }
    free.forEach(function (n) { n.x += Math.round(dx); n.y += Math.round(dy); });
  }
  function boundsOf(nodes) {
    if (!nodes.length) return { x: 0, y: 0, w: 0, h: 0 };
    var x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    nodes.forEach(function (n) { x0 = Math.min(x0, n.x); y0 = Math.min(y0, n.y); x1 = Math.max(x1, n.x + n.w); y1 = Math.max(y1, n.y + n.h); });
    return { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
  }

  // ---- arrows: a straight line between two nodes, clipped to their edges, with a small head ------------
  function clip(n, dx, dy) { // distance from the centre along (dx,dy) (unit) to the edge of the shape
    var hw = n.w / 2, hh = n.h / 2, ax = Math.abs(dx), ay = Math.abs(dy);
    if (n.type === "diamond") return 1 / (ax / hw + ay / hh);
    return Math.min(ax ? hw / ax : Infinity, ay ? hh / ay : Infinity);
  }
  function route(a, b, shift) {
    var ax = a.x + a.w / 2, ay = a.y + a.h / 2, bx = b.x + b.w / 2, by = b.y + b.h / 2, dx = bx - ax, dy = by - ay, len = Math.sqrt(dx * dx + dy * dy);
    if (len < 1) return null;
    var ux = dx / len, uy = dy / len, px = -uy * shift, py = ux * shift;
    var s = clip(a, ux, uy), e = clip(b, -ux, -uy);
    if (s + e >= len - 6) return null; // touching or overlapping: no arrow
    var x1 = ax + ux * s + px, y1 = ay + uy * s + py, x2 = bx - ux * e + px, y2 = by - uy * e + py, hl = 9;
    var bx0 = x2 - ux * hl, by0 = y2 - uy * hl;
    return { x1: x1, y1: y1, x2: bx0, y2: by0, head: [x2, y2, bx0 + -uy * 3.8, by0 + ux * 3.8, bx0 - -uy * 3.8, by0 - ux * 3.8], mx: (x1 + x2) / 2, my: (y1 + y2) / 2, len: Math.sqrt((bx0 - x1) * (bx0 - x1) + (by0 - y1) * (by0 - y1)) };
  }
  function routes(lay) {
    var pair = {}; lay.edges.forEach(function (e) { pair[e.from + ">" + e.to] = 1; });
    return lay.edges.map(function (e) {
      var a = lay.byId(e.from), b = lay.byId(e.to);
      if (!a || !b) return null;
      var both = pair[e.to + ">" + e.from], shift = both ? (e.from < e.to ? 7 : -7) : 0;
      return route(a, b, shift);
    });
  }

  // ---- drawing -------------------------------------------------------------------------------
  function el(name, attrs, parent) {
    var e = document.createElementNS(NS, name);
    for (var k in attrs) if (attrs.hasOwnProperty(k)) e.setAttribute(k, attrs[k]);
    if (parent) parent.appendChild(e);
    return e;
  }
  function f1(n) { return Math.round(n * 100) / 100; }
  // opts: { mini, vb: [x,y,w,h], edit, sel: {kind,id}, from: id, animate, pad: hit padding in units }
  function draw(lay, opts) {
    opts = opts || {};
    var b = lay.bounds, pad = opts.mini ? 10 : PAD;
    var vb = opts.vb || (lay.nodes.length ? [b.x - pad, b.y - pad, b.w + 2 * pad, b.h + 2 * pad] : [0, 0, 320, 160]);
    var svg = el("svg", { "class": opts.mini ? "wb-mini" : "wbsvg", viewBox: vb.map(f1).join(" "), preserveAspectRatio: "xMidYMin meet", xmlns: NS });
    if (opts.mini) svg.setAttribute("aria-hidden", "true"); else { svg.setAttribute("role", "img"); svg.setAttribute("aria-label", opts.label || t("Whiteboard")); }
    var gE = el("g", { "class": "wbedges" }, svg), gN = el("g", { "class": "wbnodes" }, svg), rs = routes(lay);
    lay.edges.forEach(function (e, i) {
      var r = rs[i]; if (!r) return;
      var sel = opts.sel && opts.sel.kind === "edge" && opts.sel.id === e.id;
      var g = el("g", { "class": "wbe" + (sel ? " sel" : ""), "data-edge": e.id }, gE);
      if (opts.edit) el("line", { "class": "wbhit", x1: f1(r.x1), y1: f1(r.y1), x2: f1(r.x2), y2: f1(r.y2), "stroke-width": f1(Math.max(14, opts.pad ? opts.pad * 2 : 0)) }, g);
      var ln = el("line", { "class": "wbl", x1: f1(r.x1), y1: f1(r.y1), x2: f1(r.x2), y2: f1(r.y2) }, g);
      var hd = el("polygon", { "class": "wbh", points: r.head.map(f1).join(" ") }, g);
      if (opts.animate) { ln.setAttribute("style", "--len:" + Math.ceil(r.len) + "px;stroke-dasharray:" + Math.ceil(r.len) + "px"); ln.setAttribute("class", "wbl draw"); hd.setAttribute("class", "wbh fade"); }
      if (e.text && !opts.mini) {
        var tx = el("text", { "class": "wbet", x: f1(r.mx), y: f1(r.my), "text-anchor": "middle", "dominant-baseline": "central" }, g);
        tx.textContent = e.text;
      }
    });
    lay.nodes.forEach(function (n) {
      var sel = opts.sel && opts.sel.kind === "node" && opts.sel.id === n.id, from = opts.from === n.id;
      var g = el("g", { "class": "wbn " + n.type + (n.status !== "none" ? " st-" + n.status : "") + (sel ? " sel" : "") + (from ? " from" : ""), "data-node": n.id }, gN);
      if (opts.edit) { // an invisible bigger target, so a thumb can hit a small box
        el("rect", { "class": "wbhit", x: f1(n.x), y: f1(n.y), width: f1(n.w), height: f1(n.h) }, g);
      }
      var cx = n.x + n.w / 2, cy = n.y + n.h / 2;
      if (n.type === "diamond") el("polygon", { "class": "wbs", points: [cx, n.y, n.x + n.w, cy, cx, n.y + n.h, n.x, cy].map(f1).join(" ") }, g);
      else if (n.type === "text") el("rect", { "class": "wbs", x: n.x, y: n.y, width: n.w, height: n.h, rx: 6 }, g);
      else el("rect", { "class": "wbs", x: n.x, y: n.y, width: n.w, height: n.h, rx: 6 }, g);
      if (opts.mini) {
        el("line", { "class": "wbm", x1: f1(n.x + n.w * .2), x2: f1(n.x + n.w * .8), y1: f1(cy), y2: f1(cy) }, g);
        return;
      }
      var f = lay.f || 1, lh = LH * f, top = n.y + (n.h - n.th) / 2;
      var tx = el("text", { "class": "wbt", "text-anchor": "middle" }, g);
      n.lines.forEach(function (line, i) { var s = el("tspan", { x: f1(cx), y: f1(top + i * lh + lh * .76) }, tx); s.textContent = line; });
      if (n.status !== "none") {
        var st = el("text", { "class": "wbst", "text-anchor": "middle", x: f1(cx), y: f1(top + n.lines.length * lh + SLH * f * .78 + 2), style: "font-size:" + f1(SFS * f) + "px" }, g);
        st.textContent = statusWord(n.status);
      }
    });
    return svg;
  }
  function svgString(scene, opts) {
    opts = opts || {};
    var lay = layout(scene, { f: 1 });
    var s = draw(lay, { mini: !!opts.mini, label: opts.label });
    return new XMLSerializer().serializeToString(s);
  }

  // ---- the page: theme, styles ---------------------------------------------------------------
  var CSS = [
    ":root{--paper:#faf9f6;--ink:#1c1b19;--ink2:#55524c;--ink3:#63605a;--line:rgba(28,27,25,.14);--line3:rgba(28,27,25,.26);--shape:#ffffff;--bone:#edebe6;--hover:rgba(28,27,25,.04);--active:rgba(28,27,25,.07);--ok:#236d46;--signal:#86560a;--danger:#b0362e;--font:'Inter Variable',Inter,ui-sans-serif,system-ui,-apple-system,'Segoe UI',Roboto,sans-serif;color-scheme:light}",
    ":root[data-theme=dark]{--paper:#141413;--ink:#edebe6;--ink2:#b3b0a8;--ink3:#99968e;--line:rgba(255,250,240,.12);--line3:rgba(255,250,240,.2);--shape:#1a1a18;--bone:#2c2b28;--hover:rgba(255,250,240,.05);--active:rgba(255,250,240,.08);--ok:#62ba8c;--signal:#e2a33c;--danger:#e96c62;color-scheme:dark}",
    ":root[data-text=large]{font-size:112.5%}:root[data-text=larger]{font-size:125%}",
    "html,body{margin:0;background:var(--paper);color:var(--ink);font-family:var(--font);-webkit-text-size-adjust:100%}",
    "#wb{display:flex;flex-direction:column;min-height:100vh}#wb.edit{height:100vh;min-height:0}",
    ".wbcv{position:relative;flex:1 1 auto;min-height:0;overflow:visible}.edit .wbcv{overflow:auto;overscroll-behavior:contain}",
    ".wbsvg{display:block;width:100%;height:auto;overflow:visible;user-select:none;-webkit-user-select:none}",
    ".wbs{fill:var(--shape);stroke:var(--ink2);stroke-width:1;vector-effect:non-scaling-stroke}",
    ".wbn.note .wbs{fill:var(--bone)}",
    ".wbn.text .wbs{fill:none;stroke:none}",
    ".wbn.st-done .wbs{fill:color-mix(in srgb,var(--ok) 12%,var(--shape))}.wbn.st-done.note .wbs{fill:color-mix(in srgb,var(--ok) 12%,var(--bone))}",
    ".wbn.st-waiting .wbs{fill:color-mix(in srgb,var(--signal) 13%,var(--shape))}.wbn.st-waiting.note .wbs{fill:color-mix(in srgb,var(--signal) 13%,var(--bone))}",
    ".wbn.st-problem .wbs{fill:color-mix(in srgb,var(--danger) 11%,var(--shape))}.wbn.st-problem.note .wbs{fill:color-mix(in srgb,var(--danger) 11%,var(--bone))}",
    ".wbn.sel .wbs{stroke:var(--ink);stroke-width:2}.wbn.text.sel .wbs{stroke:var(--ink)}.wbn.from .wbs{stroke:var(--ink);stroke-width:2;stroke-dasharray:5 3}",
    ".wbt{fill:var(--ink);font:400 14px var(--font);pointer-events:none}.wbst{fill:var(--ink3);font:600 11.5px var(--font);pointer-events:none;letter-spacing:.01em}",
    ".wbl{stroke:var(--ink2);stroke-width:calc(var(--u,1px)*1.25);fill:none;stroke-linecap:butt}.wbh{fill:var(--ink2)}",
    ".wbe.sel .wbl{stroke:var(--ink);stroke-width:calc(var(--u,1px)*2)}.wbe.sel .wbh{fill:var(--ink)}",
    ".wbet{fill:var(--ink2);font:600 12px var(--font);paint-order:stroke;stroke:var(--paper);stroke-width:5px;stroke-linejoin:round;pointer-events:none}",
    ".wbhit{fill:transparent;stroke:transparent;pointer-events:all}.wbe .wbhit{fill:none}",
    ".edit .wbn{cursor:grab;touch-action:none}.edit .wbe{cursor:pointer;touch-action:none}.edit .wbn.dragging{cursor:grabbing}",
    ".wbl.draw{stroke-dashoffset:0;animation:wbdraw .3s ease-out both}.wbh.fade{animation:wbfade .3s ease-out both}",
    "@keyframes wbdraw{from{stroke-dashoffset:var(--len)}to{stroke-dashoffset:0}}@keyframes wbfade{0%,60%{opacity:0}100%{opacity:1}}",
    "@media (prefers-reduced-motion:reduce){.wbl.draw,.wbh.fade{animation:none}}",
    ".nomo .wbl.draw,.nomo .wbh.fade{animation:none}",
    ".wbempty{margin:0;padding:48px 16px;text-align:center;color:var(--ink3);font:400 .9375rem/1.4 var(--font)}",
    // the edit toolbar: BUTTON-STYLE.md (6px corner, 2rem tall, 1px inside line, no pill)
    ".wbtb{flex:none;display:flex;flex-wrap:wrap;align-items:center;gap:6px;padding:8px;box-shadow:inset 0 -1px 0 var(--line);background:var(--paper)}",
    ".wbb{position:relative;height:2rem;min-height:0;padding:0 .75rem;display:inline-flex;align-items:center;justify-content:center;border:0;border-radius:6px;background:transparent;color:var(--ink);font:600 .875rem/1 var(--font);box-shadow:inset 0 0 0 1px var(--line);cursor:pointer;white-space:nowrap;touch-action:manipulation;-webkit-tap-highlight-color:transparent}",
    ".wbb:hover:not(:disabled){background:var(--hover);box-shadow:inset 0 0 0 1px var(--line3)}.wbb:active:not(:disabled){background:var(--active);transform:translateY(1px)}",
    ".wbb.on{background:var(--active);box-shadow:inset 0 0 0 1px var(--line3);color:var(--ink)}.wbb:disabled{color:var(--ink3);opacity:.55;box-shadow:inset 0 0 0 1px var(--line);cursor:default}",
    ".wbb:focus-visible{outline:0;box-shadow:0 0 0 2px var(--paper),0 0 0 4px var(--ink)}",
    "@media (max-width:760px){.wbtb{gap:4px;padding:8px 6px}.wbb{height:2.25rem;padding:0 .5rem}.wbb::after{content:'';position:absolute;top:-4px;bottom:-4px;left:50%;width:max(100%,44px);transform:translateX(-50%)}}",
    ".wbmsg{flex:1 1 8rem;min-width:0;color:var(--ink3);font:400 .8125rem/1.3 var(--font);padding:0 2px}",
    ".wbin{position:absolute;box-sizing:border-box;height:2.25rem;padding:0 .625rem;border:0;border-radius:8px;background:var(--paper);color:var(--ink);font:400 16px var(--font);box-shadow:inset 0 0 0 2px var(--ink);outline:0;text-align:center}"
  ].join("\n");

  function theme() { if (query.theme === "light" || query.theme === "dark") return query.theme; return matchMedia && matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light"; }

  // ---- the page: view, edit ------------------------------------------------------------------
  function start() {
    var host = document.getElementById("wb"), sceneEl = document.getElementById("scene");
    if (!host || !sceneEl) return; // loaded by the app only for MBWhiteboard
    var root = document.documentElement;
    root.setAttribute("data-theme", theme());
    if (query.text === "large" || query.text === "larger") root.setAttribute("data-text", query.text);
    var calm = query.motion === "calm";
    if (calm) root.className += " nomo";
    if (!document.querySelector("meta[name=viewport]")) { var mv = document.createElement("meta"); mv.name = "viewport"; mv.content = "width=device-width, initial-scale=1"; document.head.appendChild(mv); }
    var st = document.createElement("style"); st.textContent = CSS; document.head.appendChild(st);
    try { var lk = document.createElement("link"); lk.rel = "stylesheet"; lk.href = "/kit/inter.css"; document.head.appendChild(lk); } catch (e) { /* the system font is fine */ }
    if (matchMedia) { try { matchMedia("(prefers-color-scheme: dark)").addEventListener("change", function () { if (!query.theme) { root.setAttribute("data-theme", theme()); } }); } catch (e) { /* old browser */ } }

    var raw = {}; try { raw = JSON.parse(sceneEl.textContent || "{}"); } catch (e) { raw = {}; }
    var f = query.text === "larger" ? 1.15 : query.text === "large" ? 1.07 : 1;
    var title = (document.title || "").trim();

    // The working scene: every node has x, y, w, h (a saved board keeps what the app drew).
    var work = null, base = null; // work = current, base = what it was when editing began
    function settled(scene) { var lay = layout(scene, { f: f }); return { v: 1, dir: lay.dir, nodes: lay.nodes.map(function (n) { var o = { id: n.id, type: n.type, text: n.text, x: n.x, y: n.y, w: n.w, h: n.h, status: n.status }; return o; }), edges: lay.edges.map(function (e) { var o = { id: e.id, from: e.from, to: e.to }; if (e.text) o.text = e.text; return o; }) }; }
    var viewScene = raw;
    var editing = false, history = [], sel = null, arrowMode = false, arrowFrom = null, animated = false, frozen = null;
    var cv, tb, msgEl, svgEl, btns = {}, inputEl = null, lastSize = "";

    function post(m) { if (window.parent !== window) { try { window.parent.postMessage(m, "*"); } catch (e) { /* no parent */ } } }
    // Words typed into the open box count as a change at once (not only after the box is closed), so Cancel and Back ask first.
    function typing() {
      if (!inputEl || !inputEl._for) return false;
      var tg = inputEl._for, o = tg.kind === "node" ? nodeOf(tg.id) : edgeOf(tg.id), v = inputEl.value.trim().slice(0, MAX_TEXT);
      return !!o && v !== (o.text || "") && !(tg.kind === "node" && !v);
    }
    function dirty() { return editing && (JSON.stringify(work) !== JSON.stringify(base) || typing()); }
    function sendState() { post({ mb: "wb-state", editing: editing, dirty: dirty(), canUndo: editing && history.length > 0 }); }

    // the view box: view mode fits the drawing + 40 padding; edit mode adds room to grow
    function viewBox(lay) {
      var b = lay.bounds;
      if (!lay.nodes.length) return [0, 0, 320, editing ? 240 : 160];
      if (!editing) return [b.x - PAD, b.y - PAD, b.w + 2 * PAD, b.h + 2 * PAD];
      var w = b.w + 2 * PAD + 60, h = b.h + 2 * PAD + 80;
      return [b.x - PAD, b.y - PAD, Math.max(w, 300), Math.max(h, 240)];
    }
    function scaleNow() { var w = cv ? cv.clientWidth : 0, vb = lastVb; return vb && w ? w / vb[2] : 1; }
    var lastVb = null;
    function render() {
      var scene = editing ? work : viewScene, lay = layout(scene, { f: f });
      var vb = frozen || viewBox(lay); lastVb = vb;
      if (!cv) { cv = document.createElement("div"); cv.className = "wbcv"; host.appendChild(cv); wire(); }
      var sc = scaleNow(), pad = editing && sc ? Math.max(0, (44 / sc - 0) / 2) : 0;
      var svg = draw(lay, { vb: vb, label: title, edit: editing, sel: sel, from: arrowFrom, pad: 0, animate: !editing && !animated && !calm && lay.edges.length > 0 });
      if (editing && sc) { // grow the touch target of a small shape to about 44 px on screen
        [].forEach.call(svg.querySelectorAll(".wbn .wbhit"), function (r) {
          var wpx = +r.getAttribute("width") * sc, hpx = +r.getAttribute("height") * sc, gx = Math.max(0, (44 - wpx) / 2 / sc), gy = Math.max(0, (44 - hpx) / 2 / sc);
          r.setAttribute("x", +r.getAttribute("x") - gx); r.setAttribute("y", +r.getAttribute("y") - gy); r.setAttribute("width", +r.getAttribute("width") + 2 * gx); r.setAttribute("height", +r.getAttribute("height") + 2 * gy);
        });
        [].forEach.call(svg.querySelectorAll(".wbe .wbhit"), function (l) { l.setAttribute("stroke-width", Math.max(14, 44 / sc)); });
      }
      if (!editing && !animated && lay.edges.length) animated = true;
      var keep = inputEl; if (keep) cv.removeChild(keep);
      if (svgEl && svgEl.parentNode === cv) cv.replaceChild(svg, svgEl); else cv.appendChild(svg);
      svgEl = svg; if (keep) cv.appendChild(keep);
      var sc2 = scaleNow(); svg.style.setProperty("--u", f1(1 / (sc2 || 1)) + "px"); if (!editing) { svg.style.maxWidth = f1(vb[2] * 1.25) + "px"; svg.style.margin = "0 auto"; }
      var old = host.querySelector(".wbempty"); if (old) old.remove();
      if (!lay.nodes.length) { var p = document.createElement("p"); p.className = "wbempty"; p.textContent = t("Nothing on this board yet."); cv.insertBefore(p, svg); svg.style.display = editing ? "block" : "none"; if (!editing) p.style.padding = "48px 16px"; }
      lay.pad = pad; currentLay = lay;
      announceSize(vb);
    }
    var currentLay = null;
    function announceSize(vb) {
      var key = vb.map(f1).join(",") + "|" + (tb ? tb.offsetHeight : 0);
      if (key === lastSize) return; lastSize = key;
      post({ mb: "wb-size", w: f1(vb[2]), h: f1(vb[3]), tb: tb ? tb.offsetHeight : 0, empty: !(currentLay && currentLay.nodes.length) });
    }
    addEventListener("resize", function () { render(); });

    // ---- editing ----------------------------------------------------------------------------
    function snap() { return JSON.stringify(work); }
    function pushHistory(s) { history.push(s); if (history.length > 100) history.shift(); }
    function change(fn) { pushHistory(snap()); fn(); frozen = null; render(); refresh(); }
    function uid(prefix, list) { var n = 1, ids = {}; list.forEach(function (x) { ids[x.id] = 1; }); while (ids[prefix + n]) n++; return prefix + n; }
    function say(s) { if (msgEl) msgEl.textContent = s || ""; if (s && s !== t("Tap a box, then another.")) setTimeout(function () { if (msgEl && msgEl.textContent === s) msgEl.textContent = arrowMode ? t("Tap a box, then another.") : ""; }, 4000); }
    function addNode(type) {
      if (work.nodes.length >= MAX_NODES) return say(t("This board is full. Split it in two boards."));
      var n = { id: uid("n", work.nodes), type: type, text: t(type === "note" ? "Note" : type === "text" ? "Text" : "Box"), status: "none" };
      var m = measure({ type: type, text: n.text, status: "none" }, f); n.w = m.w; n.h = m.h;
      // the middle of what you see, nudged away from any shape already there
      var vb = lastVb, sc = scaleNow(), cx = vb[0] + (cv.scrollLeft + cv.clientWidth / 2) / sc, cy = vb[1] + (cv.scrollTop + Math.min(cv.clientHeight, cv.scrollHeight) / 2) / sc;
      n.x = Math.round(cx - n.w / 2); n.y = Math.round(cy - n.h / 2);
      function hit(o) { return n.x < o.x + o.w + 12 && n.x + n.w + 12 > o.x && n.y < o.y + o.h + 12 && n.y + n.h + 12 > o.y; }
      for (var k = 0; k < 40 && work.nodes.some(hit); k++) { n.y += 28; if (k % 4 === 3) { n.y -= 112; n.x += n.w + 24; } }
      change(function () { work.nodes.push(n); sel = { kind: "node", id: n.id }; });
      keepVisible(n.id);
    }
    function keepVisible(id) {
      var g = svgEl && svgEl.querySelector('[data-node="' + id + '"]'); if (!g || !g.getBoundingClientRect) return;
      var r = g.getBoundingClientRect(), c = cv.getBoundingClientRect();
      if (r.bottom > c.bottom) cv.scrollTop += r.bottom - c.bottom + 12; if (r.top < c.top) cv.scrollTop -= c.top - r.top + 12;
    }
    function addEdge(a, b) {
      if (a === b) return;
      if (work.edges.some(function (e) { return e.from === a && e.to === b; })) return say("");
      if (work.edges.length >= MAX_EDGES) return say(t("This board is full. Split it in two boards."));
      change(function () { var e = { id: uid("e", work.edges), from: a, to: b }; work.edges.push(e); sel = { kind: "edge", id: e.id }; });
    }
    function del() {
      if (!sel) return;
      change(function () {
        if (sel.kind === "node") { work.nodes = work.nodes.filter(function (n) { return n.id !== sel.id; }); work.edges = work.edges.filter(function (e) { return e.from !== sel.id && e.to !== sel.id; }); }
        else work.edges = work.edges.filter(function (e) { return e.id !== sel.id; });
        sel = null;
      });
    }
    function undo() {
      if (!history.length) return;
      work = JSON.parse(history.pop()); sel = null; arrowFrom = null; frozen = null; render(); refresh();
    }
    function nodeOf(id) { for (var i = 0; i < work.nodes.length; i++) if (work.nodes[i].id === id) return work.nodes[i]; return null; }
    function edgeOf(id) { for (var i = 0; i < work.edges.length; i++) if (work.edges[i].id === id) return work.edges[i]; return null; }

    function refresh() {
      if (!editing) return;
      btns.del.disabled = !sel; btns.undo.disabled = !history.length;
      ["box", "note", "text"].forEach(function (k) { btns[k].disabled = false; });
      btns.arrow.classList.toggle("on", arrowMode); btns.arrow.setAttribute("aria-pressed", String(arrowMode));
      if (arrowMode) say(t("Tap a box, then another.")); else if (msgEl && msgEl.textContent === t("Tap a box, then another.")) msgEl.textContent = "";
      sendState();
    }
    function setArrow(on) { arrowMode = on; arrowFrom = null; if (on) sel = null; render(); refresh(); }

    function buildToolbar() {
      tb = document.createElement("div"); tb.className = "wbtb"; tb.setAttribute("role", "toolbar"); tb.setAttribute("aria-label", t("Edit tools"));
      function mk(key, label, fn) { var b = document.createElement("button"); b.type = "button"; b.className = "wbb"; b.textContent = t(label); b.addEventListener("click", fn); tb.appendChild(b); btns[key] = b; return b; }
      mk("box", "Box", function () { addNode("box"); }); mk("note", "Note", function () { addNode("note"); }); mk("text", "Text", function () { addNode("text"); });
      mk("arrow", "Arrow", function () { setArrow(!arrowMode); }).setAttribute("aria-pressed", "false");
      mk("del", "Delete", del); mk("undo", "Undo", undo);
      msgEl = document.createElement("span"); msgEl.className = "wbmsg"; msgEl.setAttribute("role", "status"); tb.appendChild(msgEl);
      host.insertBefore(tb, host.firstChild);
    }

    // pointer: tap selects, a drag moves, a second tap (or Enter) retypes
    var drag = null, lastTap = { id: "", at: 0 };
    function toUnits(ev) {
      var r = svgEl.getBoundingClientRect(), sc = r.width / lastVb[2];
      return { x: lastVb[0] + (ev.clientX - r.left) / sc, y: lastVb[1] + (ev.clientY - r.top) / sc };
    }
    function wire() {
      cv.addEventListener("pointerdown", function (ev) {
        if (!editing || ev.button > 0 || (ev.target.closest && ev.target.closest("input"))) return;
        var g = ev.target.closest && ev.target.closest("[data-node]"), eg = ev.target.closest && ev.target.closest("[data-edge]");
        commitInput();
        if (g) {
          var id = g.getAttribute("data-node"), n = nodeOf(id); if (!n) return;
          drag = { id: id, kind: "node", sx: ev.clientX, sy: ev.clientY, ox: n.x, oy: n.y, moved: false, before: snap(), pid: ev.pointerId };
          try { cv.setPointerCapture(ev.pointerId); } catch (e) { /* ok */ }
        } else if (eg) { drag = { id: eg.getAttribute("data-edge"), kind: "edge", sx: ev.clientX, sy: ev.clientY, moved: false }; }
        else { drag = null; if (sel || arrowFrom) { sel = null; arrowFrom = null; render(); refresh(); } }
      });
      cv.addEventListener("pointermove", function (ev) {
        if (!drag || drag.kind !== "node") return;
        var sc = scaleNow(), dx = (ev.clientX - drag.sx) / sc, dy = (ev.clientY - drag.sy) / sc;
        if (!drag.moved && Math.abs(dx * sc) + Math.abs(dy * sc) < 5) return;
        if (arrowMode) return;
        if (!drag.moved) { drag.moved = true; frozen = lastVb; }
        var n = nodeOf(drag.id), vb = lastVb;
        n.x = Math.round(Math.max(vb[0] + 2, Math.min(vb[0] + vb[2] - n.w - 2, drag.ox + dx)));
        n.y = Math.round(Math.max(vb[1] + 2, Math.min(vb[1] + vb[3] - n.h - 2, drag.oy + dy)));
        if (!drag.raf) drag.raf = requestAnimationFrame(function () { drag && (drag.raf = 0); sel = { kind: "node", id: drag.id }; render(); });
        ev.preventDefault();
      });
      function up(ev) {
        if (!drag) return;
        var d = drag; drag = null;
        if (d.raf) cancelAnimationFrame(d.raf);
        try { cv.releasePointerCapture(d.pid); } catch (e) { /* ok */ }
        if (d.kind === "edge") { if (!d.moved && Math.abs(ev.clientX - d.sx) + Math.abs(ev.clientY - d.sy) < 8) { sel = { kind: "edge", id: d.id }; arrowFrom = null; render(); refresh(); var now = Date.now(); if (lastTap.id === "e" + d.id && now - lastTap.at < 400) retype(); lastTap = { id: "e" + d.id, at: now }; } return; }
        if (d.moved) { var n = nodeOf(d.id); if (n && (n.x !== d.ox || n.y !== d.oy)) { pushHistory(d.before); } frozen = null; sel = { kind: "node", id: d.id }; render(); refresh(); return; }
        // a tap
        if (arrowMode) {
          if (!arrowFrom) { arrowFrom = d.id; render(); say(t("Tap a box, then another.")); }
          else if (arrowFrom === d.id) { arrowFrom = null; render(); }
          else { var a = arrowFrom; arrowFrom = null; addEdge(a, d.id); }
          return;
        }
        var now2 = Date.now();
        sel = { kind: "node", id: d.id }; render(); refresh();
        if (lastTap.id === d.id && now2 - lastTap.at < 400) { lastTap = { id: "", at: 0 }; retype(); } else lastTap = { id: d.id, at: now2 };
      }
      cv.addEventListener("pointerup", up); cv.addEventListener("pointercancel", function () { if (drag) { var d = drag; drag = null; if (d.kind === "node" && d.moved) { var n = nodeOf(d.id); if (n) { n.x = d.ox; n.y = d.oy; } frozen = null; render(); } } });
    }

    // retype: a plain input over the shape (never an editable HTML element)
    function retype() {
      if (!sel || !editing) return;
      var isNode = sel.kind === "node", obj = isNode ? nodeOf(sel.id) : edgeOf(sel.id); if (!obj) return;
      var g = svgEl.querySelector((isNode ? '[data-node="' : '[data-edge="') + sel.id + '"] ' + (isNode ? ".wbs" : ".wbl"));
      if (!g) return;
      commitInput();
      var r = g.getBoundingClientRect(), c = cv.getBoundingClientRect();
      var inp = document.createElement("input"); inp.type = "text"; inp.className = "wbin"; inp.maxLength = MAX_TEXT; inp.value = obj.text || ""; inp.setAttribute("aria-label", t("Change the words"));
      var w = Math.max(r.width, 160), left = r.left - c.left + cv.scrollLeft + (r.width - w) / 2, top = r.top - c.top + cv.scrollTop + r.height / 2 - 18;
      left = Math.max(4, Math.min(left, cv.scrollWidth - w - 4));
      inp.style.left = left + "px"; inp.style.top = Math.max(4, top) + "px"; inp.style.width = w + "px";
      cv.appendChild(inp); inputEl = inp; inp.focus(); inp.select();
      inp.addEventListener("keydown", function (ev) { if (ev.key === "Enter") { ev.preventDefault(); commitInput(); } else if (ev.key === "Escape") { ev.preventDefault(); ev.stopPropagation(); closeInput(); sendState(); } ev.stopPropagation(); });
      inp.addEventListener("blur", function () { setTimeout(commitInput, 0); });
      inp.addEventListener("input", sendState);
      inp._for = { kind: sel.kind, id: sel.id };
    }
    function closeInput() { if (inputEl) { var i = inputEl; inputEl = null; if (i.parentNode) i.parentNode.removeChild(i); } }
    function commitInput() {
      if (!inputEl) return;
      var inp = inputEl, v = inp.value.trim().slice(0, MAX_TEXT), tgt = inp._for; inputEl = null;
      if (inp.parentNode) inp.parentNode.removeChild(inp);
      var obj = tgt.kind === "node" ? nodeOf(tgt.id) : edgeOf(tgt.id);
      if (!obj || v === (obj.text || "")) return;
      if (tgt.kind === "node" && !v) return; // a shape keeps its words
      change(function () {
        if (tgt.kind === "node") { obj.text = v; var m = measure({ type: obj.type, text: v, status: obj.status, w: obj.w }, f); obj.h = Math.max(obj.h, m.h); if (obj.type === "text") { obj.w = Math.max(obj.w, m.w); } }
        else if (v) obj.text = v; else delete obj.text;
      });
    }
    document.addEventListener("keydown", function (ev) {
      if (!editing || inputEl) return;
      var k = ev.key;
      if (k === "Escape") { if (arrowMode) setArrow(false); else if (sel) { sel = null; render(); refresh(); } return; }
      if (k === "Delete" || k === "Backspace") { if (sel) { ev.preventDefault(); del(); } return; }
      if (k === "Enter") { if (sel && document.activeElement && document.activeElement.tagName !== "BUTTON") { ev.preventDefault(); retype(); } return; }
      if (k === "z" && (ev.ctrlKey || ev.metaKey)) { ev.preventDefault(); undo(); return; }
      if (sel && sel.kind === "node" && /^Arrow(Left|Right|Up|Down)$/.test(k)) {
        ev.preventDefault();
        var n = nodeOf(sel.id), d = ev.shiftKey ? 1 : 10, before = snap(), ox = n.x, oy = n.y;
        if (k === "ArrowLeft") n.x -= d; else if (k === "ArrowRight") n.x += d; else if (k === "ArrowUp") n.y -= d; else n.y += d;
        if (n.x !== ox || n.y !== oy) { pushHistory(before); frozen = lastVb; var vb = lastVb; n.x = Math.max(vb[0] + 2, Math.min(vb[0] + vb[2] - n.w - 2, n.x)); n.y = Math.max(vb[1] + 2, Math.min(vb[1] + vb[3] - n.h - 2, n.y)); render(); frozen = null; sendState(); keepVisible(n.id); if (!nudgeT) nudgeT = 0; clearTimeout(nudgeT); nudgeT = setTimeout(function () { frozen = null; render(); refresh(); }, 600); }
      }
    });
    var nudgeT = 0;

    function enter() {
      if (editing) return;
      work = settled(viewScene); base = JSON.parse(JSON.stringify(work)); history = []; sel = null; arrowMode = false; arrowFrom = null; frozen = null; editing = true;
      host.className = "edit"; if (!tb) buildToolbar(); tb.style.display = "";
      render(); refresh(); announceSize(lastVb);
      post({ mb: "wb-size", w: f1(lastVb[2]), h: f1(lastVb[3]), tb: tb.offsetHeight });
    }
    function leave(keepNew) {
      commitInput(); closeInput();
      if (keepNew) viewScene = work;
      editing = false; sel = null; arrowMode = false; arrowFrom = null; frozen = null; history = [];
      host.className = ""; if (tb) tb.style.display = "none";
      animated = true; lastSize = ""; render(); sendState();
    }
    addEventListener("message", function (ev) {
      if (ev.source !== window.parent) return;
      var m = ev.data; if (!m || m.mb !== "wb") return;
      if (m.cmd === "edit") enter();
      else if (m.cmd === "cancel") { if (editing) leave(false); }
      else if (m.cmd === "done") { if (!editing) return; commitInput(); post({ mb: "wb-save", scene: JSON.parse(JSON.stringify(work)) }); }
      else if (m.cmd === "saved") { if (editing) leave(true); }
    });
    // a test door for the page itself (no network, no effect on the app)
    window.MBWhiteboardPage = { enter: enter, state: function () { return { editing: editing, work: work, sel: sel }; } };

    render();
    sendState();
  }

  window.MBWhiteboard = { layout: layout, svg: svgString, clean: clean };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", start); else start();
})();
