// MegaBots feature: viewers. In-app viewers for the file sheet that files.js opens (#mbf-pv): pictures with zoom, video and sound,
// spreadsheets (CSV, TSV, ODS) as a read-only grid, and EPUB books. Client only: no server route, no library.
// files.js calls MB.viewers.open() for the kinds listed in MB.viewers.handles(). Leave this file out and files.js behaves as before.
(() => {
  const MB_ = 1024 * 1024;
  const MAX_FILE = 25 * MB_;      // the upload limit: a bigger file is not opened here
  const MAX_INFLATED = 50 * MB_;  // zip-bomb guard: bytes ACTUALLY unpacked while one chapter or sheet is shown, every read counted (a re-read counts again)
  const MAX_UNPACKED = 200 * MB_; // zip-bomb guard: all declared unpacked bytes of one archive together
  const MAX_ENTRIES = 20000;      // zip-bomb guard: number of entries
  const MAX_CSV_ROWS = 100000, MAX_CSV_COLS = 1000, MAX_CSV_CELLS = 2000000;
  const ROWS_STEP = 500;
  const EXTS = { image: ["png", "jpg", "jpeg", "webp", "gif", "svg", "heic", "heif"], ods: ["ods"], epub: ["epub"] };
  const HANDLES = ["image", "video", "audio", "csv", "ods", "epub"];
  const IMG_MIME = { png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", webp: "image/webp", gif: "image/gif", svg: "image/svg+xml", heic: "image/heic", heif: "image/heif" };
  const MEDIA_MIME = { mp4: "video/mp4", webm: "video/webm", mov: "video/quicktime", m4v: "video/mp4", mp3: "audio/mpeg", wav: "audio/wav", m4a: "audio/mp4", ogg: "audio/ogg", aac: "audio/aac" };
  const ext = (n) => (String(n).split(".").pop() || "").toLowerCase();

  // ---- Words (English and Spanish) ----
  const T = {
    en: {
      loading: "Loading...", cantOpen: "This file can't be opened here. Use Download.", tooBig: "This file is too big to open here. Use Download.",
      zoomIn: "Zoom in", zoomOut: "Zoom out", fit: "Fit", fitLabel: "Fit to the window", actual: "100%", actualLabel: "Actual size", zoomNow: "Zoom {n}%",
      imgFail: "This browser can't show this picture. Use Download to save it.",
      mediaFail: "This browser can't play this {ext} file. Use Download to save it and open it in another app.",
      videoNoPic: "This browser plays the sound but can't show the picture. Use Download to save it.",
      close: "Close", chapterFail: "This chapter can't be opened. Try another one.",
      showMore: "Show more", rows: "{n} rows", rows1: "{n} row", rowsCut: "Showing the first {n} of {m} rows.", emptySheet: "This sheet is empty.", sheets: "Sheets",
      prev: "Previous", next: "Next", chapters: "Chapters", chapterOf: "Chapter {n} of {m}", chapterN: "Chapter {n}", noChapters: "This book has no chapters to show.",
      imgGone: "[picture]",
    },
    es: {
      loading: "Cargando...", cantOpen: "Este archivo no se puede abrir aquí. Usa Descargar.", tooBig: "Este archivo es muy grande para abrirlo aquí. Usa Descargar.",
      zoomIn: "Acercar", zoomOut: "Alejar", fit: "Ajustar", fitLabel: "Ajustar a la ventana", actual: "100%", actualLabel: "Tamaño real", zoomNow: "Zoom {n}%",
      imgFail: "Este navegador no puede mostrar esta imagen. Usa Descargar para guardarla.",
      mediaFail: "Este navegador no puede reproducir este archivo {ext}. Usa Descargar para guardarlo y abrirlo en otra app.",
      videoNoPic: "Este navegador reproduce el sonido pero no puede mostrar la imagen. Usa Descargar para guardarlo.",
      close: "Cerrar", chapterFail: "Este capítulo no se puede abrir. Prueba con otro.",
      showMore: "Mostrar más", rows: "{n} filas", rows1: "{n} fila", rowsCut: "Mostrando las primeras {n} de {m} filas.", emptySheet: "Esta hoja está vacía.", sheets: "Hojas",
      prev: "Anterior", next: "Siguiente", chapters: "Capítulos", chapterOf: "Capítulo {n} de {m}", chapterN: "Capítulo {n}", noChapters: "Este libro no tiene capítulos para mostrar.",
      imgGone: "[imagen]",
    },
  };
  const lang = () => { let l = ""; try { l = MB.lang || document.documentElement.lang || navigator.language || "en"; } catch { /* en */ } return String(l).toLowerCase().startsWith("es") ? "es" : "en"; };
  const t = (k, v) => { const s = T[lang()][k] ?? T.en[k] ?? k; return v ? s.replace(/\{(\w+)\}/g, (m, x) => (v[x] ?? m)) : s; };

  // ---- Small DOM helpers ----
  const num = (n) => Number(n).toLocaleString(lang() === "es" ? "es-MX" : "en-US");
  const bigErr = () => Object.assign(new Error("big"), { big: true });
  const h = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const button = (text, label, cls = "mb-btn sm") => { const b = h("button", cls, text); b.type = "button"; if (label) b.setAttribute("aria-label", label); b.classList.add("vw-tap"); return b; };

  // ---- What is open now, so the sheet can let go of everything when it closes ----
  let live = null;
  let lastStats = { unpacked: 0, reads: 0 }; // for the tests: what the last opened book really unpacked
  const newLive = () => { cleanup(); live = { urls: [], undo: [], zip: null }; return live; };
  function cleanup() {
    document.querySelectorAll("#mbf-pv video, #mbf-pv audio").forEach((m) => { try { m.pause(); m.removeAttribute("src"); m.load(); } catch { /* gone */ } });
    if (!live) return;
    for (const u of live.urls) { try { URL.revokeObjectURL(u); } catch { /* already */ } }
    for (const f of live.undo) { try { f(); } catch { /* already */ } }
    live = null;
  }
  const blobUrl = (data, type) => { const u = URL.createObjectURL(new Blob([data], { type })); live?.urls.push(u); return u; };
  // An SVG must never get a blob: link of the app's own address (opened in a tab, its script would run as the app). A data: link has no origin.
  const dataUrl = (data, type) => new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(r.result); r.onerror = no; r.readAsDataURL(new Blob([data], { type })); });
  const fail = (b, text) => { b.className = "mbf-pv-b vw-b"; const p = h("p", "vw-msg", text); p.setAttribute("role", "status"); b.replaceChildren(p); };

  async function fetchBuf(href, cap = MAX_FILE) {
    const r = await fetch(href, { credentials: "same-origin" });
    if (!r.ok) throw new Error("http");
    if (+r.headers.get("content-length") > cap) { r.body?.cancel?.(); throw bigErr(); }
    const buf = await r.arrayBuffer();
    if (buf.byteLength > cap) throw bigErr();
    return buf;
  }

  // ================= Pictures =================
  async function image(ctx) {
    const { b, href, name } = ctx, e = ext(name);
    const buf = await fetchBuf(href);
    if (!ctx.isOpen()) return;
    const url = e === "svg" ? await dataUrl(buf, "image/svg+xml") : blobUrl(buf, IMG_MIME[e] || "image/png"); // always through <img>; an SVG as a data: link (no origin), so it can never run a script
    if (!ctx.isOpen()) return;
    b.className = "mbf-pv-b vw-b";
    const bar = h("div", "vw-bar");
    const out = button("−", t("zoomOut")), inn = button("+", t("zoomIn")), fit = button(t("fit"), t("fitLabel")), one = button(t("actual"), t("actualLabel"));
    const read = h("span", "vw-read"); read.setAttribute("aria-live", "polite");
    bar.append(out, inn, fit, one, read);
    const stage = h("div", "vw-stage"); stage.tabIndex = 0; stage.setAttribute("role", "img"); stage.setAttribute("aria-label", name);
    const img = h("img", "vw-img"); img.alt = ""; img.draggable = false; img.decoding = "async";
    stage.append(img);
    b.replaceChildren(bar, stage);
    await new Promise((ok, no) => { img.onload = ok; img.onerror = no; img.src = url; });
    if (!ctx.isOpen()) return;
    const nw = img.naturalWidth || 800, nh = img.naturalHeight || 600;
    img.style.width = `${nw}px`; img.style.height = `${nh}px`;
    let s = 1, tx = 0, ty = 0, fitS = 1, atFit = true;
    const box = () => ({ w: stage.clientWidth, h: stage.clientHeight });
    const maxS = () => Math.max(fitS * 12, 8);
    const clampPan = () => {
      const { w, h: hh } = box(), iw = nw * s, ih = nh * s;
      tx = iw <= w ? (w - iw) / 2 : Math.min(0, Math.max(w - iw, tx));
      ty = ih <= hh ? (hh - ih) / 2 : Math.min(0, Math.max(hh - ih, ty));
    };
    const apply = () => {
      clampPan();
      img.style.transform = `translate(${tx}px, ${ty}px) scale(${s})`;
      atFit = Math.abs(s - fitS) < 0.002;
      read.textContent = `${Math.round(s * 100)}%`; read.setAttribute("aria-label", t("zoomNow", { n: Math.round(s * 100) }));
      out.disabled = s <= fitS * 1.001; inn.disabled = s >= maxS() * 0.999;
      stage.classList.toggle("zoomed", !atFit);
    };
    const zoomAt = (ns, cx, cy) => {
      ns = Math.min(maxS(), Math.max(fitS, ns));
      tx = cx - (cx - tx) * (ns / s); ty = cy - (cy - ty) * (ns / s); s = ns; apply();
    };
    const mid = () => ({ x: stage.clientWidth / 2, y: stage.clientHeight / 2 });
    const toFit = () => { const { w, h: hh } = box(); fitS = Math.min(1, w / nw, hh / nh) || 1; s = fitS; tx = ty = 0; apply(); };
    const toActual = (cx, cy) => { const m = mid(); zoomAt(1, cx ?? m.x, cy ?? m.y); };
    const rel = (ev) => { const r = stage.getBoundingClientRect(); return { x: ev.clientX - r.left, y: ev.clientY - r.top }; };
    const step = (f) => { const m = mid(); zoomAt(s * f, m.x, m.y); };
    out.onclick = () => step(1 / 1.5); inn.onclick = () => step(1.5); fit.onclick = toFit; one.onclick = () => toActual();
    toFit();
    // Fit again when the window changes (rotate the phone), but keep a zoom the person chose.
    const ro = new ResizeObserver(() => { if (atFit) toFit(); else { fitS = Math.min(1, stage.clientWidth / nw, stage.clientHeight / nh) || 1; s = Math.max(s, fitS); apply(); } });
    ro.observe(stage); live.undo.push(() => ro.disconnect());

    let lastToggle = 0;
    const toggleAt = (p) => { const now = Date.now(); if (now - lastToggle < 450) return; lastToggle = now; if (atFit) zoomAt(Math.max(1, fitS * 2.5), p.x, p.y); else toFit(); };
    stage.addEventListener("dblclick", (ev) => { ev.preventDefault(); toggleAt(rel(ev)); });
    stage.addEventListener("wheel", (ev) => {
      ev.preventDefault();
      const dy = ev.deltaMode === 1 ? ev.deltaY * 33 : ev.deltaY, p = rel(ev);
      zoomAt(s * Math.exp(-dy * (ev.ctrlKey ? 0.01 : 0.002)), p.x, p.y);
    }, { passive: false });

    // Touch and mouse through pointer events: one finger or the mouse pans a zoomed picture, two fingers pinch.
    const ptrs = new Map(); let drag = null, pinch = null, tap = null;
    const dist = () => { const [a, c] = [...ptrs.values()]; return Math.hypot(a.x - c.x, a.y - c.y) || 1; };
    const center = () => { const [a, c] = [...ptrs.values()]; return { x: (a.x + c.x) / 2, y: (a.y + c.y) / 2 }; };
    stage.addEventListener("pointerdown", (ev) => {
      if (ev.pointerType === "mouse" && ev.button) return;
      try { stage.setPointerCapture(ev.pointerId); } catch { /* not capturable */ }
      ptrs.set(ev.pointerId, rel(ev));
      if (ptrs.size === 1) { drag = { p: rel(ev), tx, ty, moved: false }; pinch = null; }
      else if (ptrs.size === 2) { const c = center(); pinch = { d: dist(), s, c, tx, ty }; drag = null; }
    });
    stage.addEventListener("pointermove", (ev) => {
      if (!ptrs.has(ev.pointerId)) return;
      ptrs.set(ev.pointerId, rel(ev));
      if (pinch && ptrs.size >= 2) {
        const ns = Math.min(maxS(), Math.max(fitS, pinch.s * dist() / pinch.d)), c = center();
        const px = (pinch.c.x - pinch.tx) / pinch.s, py = (pinch.c.y - pinch.ty) / pinch.s;
        s = ns; tx = c.x - px * ns; ty = c.y - py * ns; apply();
      } else if (drag) {
        const p = rel(ev), dx = p.x - drag.p.x, dy = p.y - drag.p.y;
        if (Math.abs(dx) + Math.abs(dy) > 4) drag.moved = true;
        if (!atFit) { tx = drag.tx + dx; ty = drag.ty + dy; apply(); }
      }
    });
    const up = (ev) => {
      if (!ptrs.has(ev.pointerId)) return;
      const wasDrag = drag, p = rel(ev);
      ptrs.delete(ev.pointerId);
      if (ptrs.size < 2) pinch = null;
      if (ptrs.size === 1) { const [only] = ptrs.values(); drag = { p: only, tx, ty, moved: true }; } else if (!ptrs.size) drag = null;
      // Two quick taps with a finger zoom in or back out (a mouse uses dblclick).
      if (ev.type === "pointerup" && ev.pointerType !== "mouse" && wasDrag && !wasDrag.moved && !ptrs.size) {
        const now = Date.now();
        if (tap && now - tap.at < 350 && Math.hypot(p.x - tap.x, p.y - tap.y) < 40) { tap = null; toggleAt(p); } else tap = { at: now, x: p.x, y: p.y };
      }
    };
    stage.addEventListener("pointerup", up); stage.addEventListener("pointercancel", up);
    // Keys: + - 0 and the arrows. Escape belongs to files.js.
    const key = (ev) => {
      if (!ctx.isOpen() || ev.ctrlKey || ev.metaKey || ev.altKey || /^(INPUT|SELECT|TEXTAREA)$/.test(ev.target?.tagName || "")) return;
      const k = ev.key, pan = 60;
      if (k === "+" || k === "=") step(1.25);
      else if (k === "-" || k === "_") step(1 / 1.25);
      else if (k === "0") toFit();
      else if (k === "1") toActual();
      else if (k === "ArrowLeft") { tx += pan; apply(); } else if (k === "ArrowRight") { tx -= pan; apply(); }
      else if (k === "ArrowUp") { ty += pan; apply(); } else if (k === "ArrowDown") { ty -= pan; apply(); }
      else return;
      ev.preventDefault();
    };
    window.addEventListener("keydown", key); live.undo.push(() => window.removeEventListener("keydown", key));
  }

  // ================= Video and sound =================
  function media(ctx) {
    const { b, href, name, kind } = ctx, e = ext(name);
    b.className = "mbf-pv-b vw-b vw-media";
    const m = h(kind === "video" ? "video" : "audio", "vw-player"); m.controls = true; m.preload = "metadata";
    if (kind === "video") { m.playsInline = true; m.setAttribute("playsinline", ""); }
    const note = h("p", "vw-msg vw-note"); note.hidden = true; note.setAttribute("role", "status");
    const broken = () => { m.hidden = true; try { m.pause(); } catch { /* none */ } note.textContent = t("mediaFail", { ext: e ? `.${e}` : "" }); note.hidden = false; };
    m.addEventListener("error", broken);
    if (kind === "video") m.addEventListener("loadedmetadata", () => { if (!m.videoWidth) { note.textContent = t("videoNoPic"); note.hidden = false; } });
    b.replaceChildren(m, note);
    m.src = href;
  }

  // ================= Tables (CSV, TSV, ODS) =================
  // RFC 4180: quoted fields may hold the separator, doubled quotes and line breaks. A line with nothing on it is skipped.
  // A file past the caps (rows, columns, cells) stops the parse at once and throws the "too big" error: no hang.
  function parseCsv(text, sep) {
    if (text.charCodeAt(0) === 0xFEFF) text = text.slice(1);
    const rows = []; let row = [], f = "", q = false, quoted = false, i = 0, cells = 0;
    const n = text.length;
    const endField = () => { row.push(f); f = ""; quoted = false; if (row.length > MAX_CSV_COLS || ++cells > MAX_CSV_CELLS) throw bigErr(); };
    const endRow = () => { endField(); if (!(row.length === 1 && row[0] === "" && !quoted)) { rows.push(row); if (rows.length > MAX_CSV_ROWS) throw bigErr(); } row = []; };
    for (; i < n; i++) {
      const c = text[i];
      if (q) {
        if (c === '"') { if (text[i + 1] === '"') { f += '"'; i++; } else q = false; } else f += c;
      } else if (c === '"' && f === "") { q = true; quoted = true; }
      else if (c === sep) endField();
      else if (c === "\n") endRow();
      else if (c === "\r") { if (text[i + 1] === "\n") i++; endRow(); }
      else f += c;
    }
    if (f !== "" || row.length || quoted) endRow();
    return rows;
  }

  // sheets: [{ name, rows: string[][] }]. The first row is the header: it stays at the top, and the first column stays at the left.
  function grid(ctx, sheets) {
    const { b } = ctx;
    b.className = "mbf-pv-b vw-b";
    b.replaceChildren();
    let cur = 0;
    const tabs = h("div", "vw-tabs"); tabs.setAttribute("role", "group"); tabs.setAttribute("aria-label", t("sheets"));
    const wrap = h("div", "vw-grid"); wrap.tabIndex = 0;
    const foot = h("div", "vw-foot"); const count = h("span", "vw-count"); count.setAttribute("aria-live", "polite");
    const more = button(t("showMore"), null); more.hidden = true;
    foot.append(count, more);
    let shown = ROWS_STEP, tbody = null;
    let cols = 1;
    const addRows = (from, to) => {
      const rows = sheets[cur].rows;
      for (let i = from; i < to && i < rows.length; i++) {
        const tr = document.createElement("tr"), r = rows[i];
        for (let c = 0; c < cols; c++) tr.append(h("td", "", r[c] ?? ""));
        tbody.append(tr);
      }
    };
    const draw = () => {
      const rows = sheets[cur].rows; shown = ROWS_STEP;
      wrap.replaceChildren(); wrap.scrollTo?.(0, 0);
      if (!rows.length) { wrap.append(h("p", "vw-msg", t("emptySheet"))); count.textContent = ""; more.hidden = true; return; }
      cols = 1; for (const r of rows) if (r.length > cols) cols = r.length;
      const table = document.createElement("table"), thead = document.createElement("thead"), htr = document.createElement("tr");
      for (let c = 0; c < cols; c++) { const th = h("th", "", rows[0][c] ?? ""); th.scope = "col"; htr.append(th); }
      thead.append(htr); tbody = document.createElement("tbody"); table.append(thead, tbody); wrap.append(table);
      addRows(1, 1 + shown); status();
    };
    const status = () => {
      const total = Math.max(0, sheets[cur].rows.length - 1), n = Math.min(shown, total);
      count.textContent = n >= total ? t(total === 1 ? "rows1" : "rows", { n: num(total) }) : t("rowsCut", { n: num(n), m: num(total) });
      more.hidden = n >= total;
    };
    more.onclick = () => {
      const from = 1 + shown; shown += ROWS_STEP; addRows(from, 1 + shown); status();
    };
    if (sheets.length > 1) {
      sheets.forEach((s, i) => {
        const tb = button(s.name || `${i + 1}`, null, "mb-btn sm" + (i ? "" : " on")); tb.setAttribute("aria-pressed", String(!i)); tb.dataset.sheet = i;
        tb.onclick = () => { cur = i; tabs.querySelectorAll("button").forEach((x, j) => { x.classList.toggle("on", j === i); x.setAttribute("aria-pressed", String(j === i)); }); draw(); };
        tabs.append(tb);
      });
      b.append(tabs);
    }
    b.append(wrap, foot);
    draw();
  }

  async function csv(ctx) {
    // When Sheets is in the same build, a CSV or TSV opens there, not in a second grid. Checked at run time so either piece can be left out.
    if (typeof MB.sheets?.openFile === "function") {
      const from = ctx.from || null;
      ctx.el.querySelector("[data-pv-close]")?.click(); // closes this sheet (files.js closePv)
      MB.sheets.openFile(ctx.href, ctx.name, from);
      return;
    }
    const buf = await fetchBuf(ctx.href);
    if (!ctx.isOpen()) return;
    const text = new TextDecoder("utf-8").decode(buf);
    grid(ctx, [{ name: "", rows: parseCsv(text, ext(ctx.name) === "tsv" ? "\t" : ",") }]);
  }

  // ================= Zip reader (for ODS and EPUB) =================
  async function inflate(data, limit) {
    if (typeof DecompressionStream !== "function") throw new Error("nodecomp");
    const ds = new DecompressionStream("deflate-raw"), w = ds.writable.getWriter(), r = ds.readable.getReader();
    w.write(data).catch(() => {}); w.close().catch(() => {});
    const parts = []; let n = 0;
    for (;;) {
      const { done, value } = await r.read();
      if (done) break;
      n += value.length;
      if (n > limit) { r.cancel().catch(() => {}); w.abort().catch(() => {}); throw bigErr(); }
      parts.push(value);
    }
    const out = new Uint8Array(n); let o = 0;
    for (const p of parts) { out.set(p, o); o += p.length; }
    return out;
  }
  async function openZip(buf) {
    const u8 = new Uint8Array(buf), dv = new DataView(buf);
    if (u8.length > MAX_FILE) throw bigErr();
    if (u8.length < 22) throw new Error("zip");
    let eocd = -1;
    for (let i = u8.length - 22, stop = Math.max(0, u8.length - 22 - 65535); i >= stop; i--) if (dv.getUint32(i, true) === 0x06054b50) { eocd = i; break; }
    if (eocd < 0) throw new Error("zip");
    const count = dv.getUint16(eocd + 10, true), cdOff = dv.getUint32(eocd + 16, true);
    if (count === 0xFFFF || cdOff === 0xFFFFFFFF) throw new Error("zip64");
    if (count > MAX_ENTRIES) throw bigErr();
    const dec = new TextDecoder("utf-8"), entries = new Map(); let p = cdOff, declared = 0;
    for (let i = 0; i < count; i++) {
      if (p + 46 > u8.length || dv.getUint32(p, true) !== 0x02014b50) throw new Error("zip");
      const flags = dv.getUint16(p + 8, true), method = dv.getUint16(p + 10, true), csize = dv.getUint32(p + 20, true), usize = dv.getUint32(p + 24, true);
      const nl = dv.getUint16(p + 28, true), el = dv.getUint16(p + 30, true), cl = dv.getUint16(p + 32, true), lho = dv.getUint32(p + 42, true);
      if (p + 46 + nl > u8.length) throw new Error("zip");
      declared += usize; if (declared > MAX_UNPACKED) throw bigErr();
      entries.set(dec.decode(u8.subarray(p + 46, p + 46 + nl)), { flags, method, csize, usize, lho });
      p += 46 + nl + el + cl;
    }
    const stats = lastStats = { unpacked: 0, reads: 0 };
    return {
      resetBudget: () => { stats.unpacked = 0; }, // each chapter shown has its own budget; the bomb is stopped by one read per picture
      has: (n) => entries.has(n),
      names: () => [...entries.keys()],
      async read(name) {
        const e = entries.get(name);
        if (!e || (e.flags & 1)) throw new Error("entry");
        if (stats.unpacked + e.usize > MAX_INFLATED) throw bigErr(); // the running total (every read counts, re-reads too) would pass the cap
        if (e.lho + 30 > u8.length || dv.getUint32(e.lho, true) !== 0x04034b50) throw new Error("zip");
        const start = e.lho + 30 + dv.getUint16(e.lho + 26, true) + dv.getUint16(e.lho + 28, true);
        if (start + e.csize > u8.length) throw new Error("zip");
        const raw = u8.subarray(start, start + e.csize);
        let out;
        if (e.method === 0) { if (e.csize !== e.usize) throw new Error("zip"); out = raw.slice(); }
        else if (e.method === 8) { out = await inflate(raw, e.usize); if (out.length !== e.usize) throw new Error("zip"); }
        else throw new Error("method");
        stats.unpacked += out.length; stats.reads++;
        return out;
      },
    };
  }
  const utf8 = (u8) => new TextDecoder("utf-8").decode(u8);
  const xml = (text) => {
    const d = new DOMParser().parseFromString(text, "application/xml");
    if (d.getElementsByTagName("parsererror").length) throw new Error("xml");
    return d;
  };

  // ================= ODS =================
  const NS_TABLE = "urn:oasis:names:tc:opendocument:xmlns:table:1.0", NS_TEXT = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
  const REP_CELL = 40, REP_ROW = 100, REP_BLANK_ROWS = 50, MAX_ROWS = 100000, MAX_COLS = 1000, MAX_CELLS = 2000000;
  function odsText(node) {
    let s = "";
    for (const c of node.childNodes) {
      if (c.nodeType === 3) s += c.data;
      else if (c.nodeType === 1) {
        if (c.namespaceURI === NS_TEXT && c.localName === "s") s += " ".repeat(Math.min(100, +c.getAttributeNS(NS_TEXT, "c") || 1));
        else if (c.namespaceURI === NS_TEXT && c.localName === "tab") s += "\t";
        else if (c.namespaceURI === NS_TEXT && c.localName === "line-break") s += "\n";
        else s += odsText(c);
      }
    }
    return s;
  }
  function odsSheet(tableEl) {
    const rows = []; let pendingBlank = 0, cells = 0;
    const rowCells = (tr) => {
      const out = [];
      for (const c of tr.children) {
        if (c.namespaceURI !== NS_TABLE || (c.localName !== "table-cell" && c.localName !== "covered-table-cell")) continue;
        const rep = Math.max(1, +c.getAttributeNS(NS_TABLE, "number-columns-repeated") || 1);
        let text = "";
        if (c.localName === "table-cell") {
          const ps = [...c.children].filter((x) => x.namespaceURI === NS_TEXT && x.localName === "p");
          text = ps.map(odsText).join("\n");
        }
        for (let i = 0; i < Math.min(rep, REP_CELL); i++) { if (out.length >= MAX_COLS) { if (text !== "") throw bigErr(); break; } out.push(text); } // a long run of repeats is cut, trailing blanks are dropped below; real content past the column cap is "too big"
      }
      while (out.length && out[out.length - 1] === "") out.pop();
      return out;
    };
    const walk = (parent) => {
      for (const c of parent.children) {
        if (rows.length >= MAX_ROWS || cells >= MAX_CELLS) { if (c.localName === "table-row" && c.textContent.trim()) throw bigErr(); continue; }
        if (c.namespaceURI !== NS_TABLE) continue;
        if (c.localName === "table-row") {
          const rep = Math.max(1, +c.getAttributeNS(NS_TABLE, "number-rows-repeated") || 1), r = rowCells(c);
          if (!r.length) { pendingBlank += rep; continue; }
          for (let i = 0; i < Math.min(pendingBlank, REP_BLANK_ROWS); i++) rows.push([]);
          pendingBlank = 0;
          for (let i = 0; i < Math.min(rep, REP_ROW); i++) { if (rows.length >= MAX_ROWS) throw bigErr(); rows.push(r); cells += r.length; }
        } else if (/^table-(header-rows|row-group|rows)$/.test(c.localName)) walk(c);
      }
    };
    walk(tableEl);
    return rows; // blank rows at the end were never added
  }
  async function ods(ctx) {
    const buf = await fetchBuf(ctx.href);
    if (!ctx.isOpen()) return;
    const zip = await openZip(buf);
    const doc = xml(utf8(await zip.read("content.xml")));
    const sheets = [...doc.getElementsByTagNameNS(NS_TABLE, "table")]
      .filter((x) => x.parentNode && x.parentNode.localName === "spreadsheet")
      .map((x, i) => ({ name: x.getAttributeNS(NS_TABLE, "name") || `${i + 1}`, rows: odsSheet(x) }));
    if (!sheets.length) throw new Error("none");
    grid(ctx, sheets);
  }

  // ================= EPUB =================
  const TAGS = new Set("p h1 h2 h3 h4 h5 h6 ul ol li em strong i b blockquote br hr a img figure figcaption table thead tbody tfoot tr td th caption span div pre code sup sub".split(" "));
  const DROP = new Set("script style iframe object embed link form input button select textarea svg math audio video source track template meta title head noscript base frame frameset applet canvas param".split(" "));
  const BLOCKISH = new Set("section article aside header footer main nav dl dt dd center details summary address fieldset".split(" "));
  const dirOf = (p) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/") + 1) : "");
  const joinPath = (base, rel) => {
    const out = [];
    for (const seg of (base + rel).split("/")) { if (seg === "..") out.pop(); else if (seg && seg !== ".") out.push(seg); }
    return out.join("/");
  };
  const un = (s) => { try { return decodeURIComponent(s); } catch { return s; } };
  const scheme = (u) => { const m = /^([a-z][a-z0-9+.-]*):/i.exec(String(u).replace(/[\u0000- \u007f-\u009f]/g, "")); return m ? m[1].toLowerCase() : ""; };

  async function epub(ctx) {
    const buf = await fetchBuf(ctx.href);
    if (!ctx.isOpen()) return;
    const zip = await openZip(buf), { b } = ctx;
    const container = xml(utf8(await zip.read("META-INF/container.xml")));
    const rootPath = container.getElementsByTagName("rootfile")[0]?.getAttribute("full-path");
    if (!rootPath) throw new Error("opf");
    const opf = xml(utf8(await zip.read(rootPath))), base = dirOf(rootPath);
    const manifest = new Map();
    for (const it of opf.getElementsByTagName("item")) manifest.set(it.getAttribute("id"), { href: joinPath(base, un(it.getAttribute("href") || "")), type: it.getAttribute("media-type") || "", props: it.getAttribute("properties") || "" });
    const spine = [...opf.getElementsByTagName("itemref")].map((r) => manifest.get(r.getAttribute("idref"))).filter((x) => x && /x?html/i.test(x.type) && zip.has(x.href));
    if (!spine.length) throw new Error("none");
    const index = new Map(spine.map((s, i) => [s.href, i]));
    // Chapter names from the table of contents when there is one.
    const names = new Map();
    try {
      const navItem = [...manifest.values()].find((x) => /\bnav\b/.test(x.props)), ncxItem = [...manifest.values()].find((x) => /ncx/.test(x.type));
      if (navItem && zip.has(navItem.href)) {
        const nd = new DOMParser().parseFromString(utf8(await zip.read(navItem.href)), "application/xhtml+xml");
        for (const a of nd.getElementsByTagName("a")) { const hr = (a.getAttribute("href") || "").split("#")[0]; const p = joinPath(dirOf(navItem.href), un(hr)); if (hr && !names.has(p)) names.set(p, a.textContent.replace(/\s+/g, " ").trim()); }
      } else if (ncxItem && zip.has(ncxItem.href)) {
        const nd = xml(utf8(await zip.read(ncxItem.href)));
        for (const np of nd.getElementsByTagName("navPoint")) { const src = (np.getElementsByTagName("content")[0]?.getAttribute("src") || "").split("#")[0]; const p = joinPath(dirOf(ncxItem.href), un(src)); const lab = np.getElementsByTagName("text")[0]?.textContent.replace(/\s+/g, " ").trim(); if (src && lab && !names.has(p)) names.set(p, lab); }
      }
    } catch { /* names fall back to Chapter N */ }

    b.className = "mbf-pv-b vw-b";
    const bar = h("div", "vw-bar");
    const prev = button(t("prev"), null), next = button(t("next"), null);
    const pick = h("select", "mb-input vw-pick vw-tap"); pick.setAttribute("aria-label", t("chapters"));
    spine.forEach((s, i) => pick.append(new Option((names.get(s.href) || t("chapterN", { n: i + 1 })).slice(0, 80), String(i))));
    const pos = h("span", "vw-read"); pos.setAttribute("aria-live", "polite");
    const pickw = h("span", "vw-pickw"); pickw.append(pick);
    pickw.addEventListener("click", (e) => { if (e.target === pickw) { pick.focus(); try { pick.showPicker?.(); } catch { /* not allowed here */ } } }); // the unseen strip above and below opens the list too
    bar.append(prev, pickw, next, pos);
    const page = h("div", "vw-chapter"); page.tabIndex = 0;
    const warn = h("p", "vw-msg vw-warn"); warn.hidden = true; warn.setAttribute("role", "status");
    b.replaceChildren(bar, warn, page);
    let at = -1, token = 0, reqId = 0, chapUrls = [];
    const freeChap = () => { for (const u of chapUrls) { try { URL.revokeObjectURL(u); } catch { /* gone */ } } chapUrls = []; };
    live.undo.push(() => { token++; reqId++; freeChap(); }); // on close: an image still loading must not keep a blob URL nobody frees

    // Copy only what is on the allow-list. Nothing from the book's own markup is ever inserted: every element here is made by us.
    function build(src, chPath, out, pending, st) {
      for (const n of src.childNodes) {
        if (++st.n > 200000 || st.depth > 120) return;
        if (n.nodeType === 3) { out.appendChild(document.createTextNode(n.data)); continue; }
        if (n.nodeType !== 1) continue;
        const tag = n.localName.toLowerCase();
        if (tag === "svg") { // a cover is often an <svg> around one <image>: keep the picture, drop the rest
          for (const im of n.getElementsByTagName("image")) { const hr = im.getAttribute("href") || im.getAttribute("xlink:href"); if (hr) { const e = h("img"); e.alt = ""; pending.push({ el: e, src: hr, ch: chPath }); out.appendChild(e); } }
          continue;
        }
        if (DROP.has(tag)) continue;
        if (!TAGS.has(tag)) {
          if (BLOCKISH.has(tag)) { const d = h("div"); st.depth++; build(n, chPath, d, pending, st); st.depth--; out.appendChild(d); } else build(n, chPath, out, pending, st);
          continue;
        }
        const el = document.createElement(tag);
        const id = n.getAttribute("id"); if (id) el.setAttribute("data-vw-id", id.slice(0, 200));
        if (tag === "a") {
          const href = (n.getAttribute("href") || "").trim(), sc = scheme(href);
          if (/^(https?|mailto)$/.test(sc)) { el.setAttribute("href", href); el.target = "_blank"; el.rel = "noopener noreferrer"; }
          else if (!sc && href.startsWith("#")) { el.setAttribute("data-vw-frag", href.slice(1)); el.tabIndex = 0; el.setAttribute("role", "link"); }
          else if (!sc && href) {
            const [pth, frag = ""] = href.split("#"), full = joinPath(dirOf(chPath), un(pth));
            if (index.has(full)) { el.setAttribute("data-vw-ch", String(index.get(full))); el.setAttribute("data-vw-frag", frag); el.tabIndex = 0; el.setAttribute("role", "link"); }
          }
        } else if (tag === "img") {
          const s = (n.getAttribute("src") || "").trim(); el.setAttribute("alt", (n.getAttribute("alt") || "").slice(0, 500));
          if (s) pending.push({ el, src: s, ch: chPath });
        } else if (tag === "td" || tag === "th") {
          for (const a of ["colspan", "rowspan"]) { const v = parseInt(n.getAttribute(a), 10); if (v > 0 && v < 100) el.setAttribute(a, String(v)); }
        }
        st.depth++; build(n, chPath, el, pending, st); st.depth--;
        out.appendChild(el);
      }
    }
    async function loadImages(list, my) {
      let count = 0;
      const seen = new Map(); // picture path -> its one link for this chapter (read once, reused; freed with the chapter), or null when it could not be read
      for (const { el, src, ch } of list) {
        if (my !== token || !ctx.isOpen()) return;
        if (++count > 100) { el.replaceWith(document.createTextNode(t("imgGone"))); continue; }
        try {
          const sc = scheme(src);
          if (sc === "data") { if (/^data:image\/(png|jpeg|gif|webp);base64,/i.test(src) && src.length < 2.8 * MB_) el.src = src; else throw 0; continue; }
          if (sc) throw 0; // pictures from the web are not fetched
          const [pth] = src.split("#"), full = joinPath(dirOf(ch), un(pth)), type = IMG_MIME[ext(full)];
          if (!type || !zip.has(full)) throw 0;
          if (seen.has(full)) { const u = seen.get(full); if (!u) throw 0; el.src = u; continue; }
          seen.set(full, null); // a failed read is not tried again for this chapter
          if (type === "image/svg+xml") { const u = await dataUrl(await zip.read(full), type); if (my !== token) return; seen.set(full, u); el.src = u; continue; }
          const u = URL.createObjectURL(new Blob([await zip.read(full)], { type })); chapUrls.push(u);
          if (my !== token || !ctx.isOpen()) { URL.revokeObjectURL(u); return; }
          seen.set(full, u); el.src = u;
        } catch { el.replaceWith(document.createTextNode(el.alt ? `[${el.alt}]` : t("imgGone"))); }
      }
    }
    async function show(i, frag) {
      i = Math.max(0, Math.min(spine.length - 1, i));
      zip.resetBudget();
      const r = ++reqId, ch = spine[i];
      let box, pending;
      try { // read and rebuild first; the chapter number, picture and page change only when this worked
        const text = utf8(await zip.read(ch.href));
        let doc = new DOMParser().parseFromString(text, "application/xhtml+xml");
        if (doc.getElementsByTagName("parsererror").length) doc = new DOMParser().parseFromString(text, "text/html");
        if (r !== reqId) return;
        box = h("div", "vw-ch"); pending = [];
        build(doc.body || doc.documentElement, ch.href, box, pending, { n: 0, depth: 0 });
      } catch (err) {
        if (r !== reqId || !ctx.isOpen()) return;
        if (at < 0) throw err; // the first chapter failed: the whole book can't be opened
        warn.textContent = err?.big ? t("tooBig") : t("chapterFail"); warn.hidden = false; pick.value = String(at);
        return;
      }
      warn.hidden = true;
      const my = ++token; freeChap(); at = i;
      pick.value = String(i); prev.disabled = i === 0; next.disabled = i === spine.length - 1; pos.textContent = t("chapterOf", { n: i + 1, m: spine.length });
      page.replaceChildren(box); page.scrollTop = 0;
      const target = frag && [...page.querySelectorAll("[data-vw-id]")].find((x) => x.getAttribute("data-vw-id") === frag);
      if (target) target.scrollIntoView({ block: "start" });
      loadImages(pending, my);
    }
    prev.onclick = () => show(at - 1); next.onclick = () => show(at + 1);
    pick.onchange = () => show(+pick.value);
    const follow = (a) => {
      const f = a.getAttribute("data-vw-frag") || "";
      if (a.hasAttribute("data-vw-ch")) return show(+a.getAttribute("data-vw-ch"), f);
      const target = [...page.querySelectorAll("[data-vw-id]")].find((x) => x.getAttribute("data-vw-id") === f);
      if (target) target.scrollIntoView({ block: "start" });
    };
    page.addEventListener("click", (e) => { const a = e.target.closest?.("a[data-vw-frag], a[data-vw-ch]"); if (a && page.contains(a)) { e.preventDefault(); follow(a); } });
    page.addEventListener("keydown", (e) => { if (e.key === "Enter") { const a = e.target.closest?.("a[data-vw-frag], a[data-vw-ch]"); if (a) { e.preventDefault(); follow(a); } } });
    ctx.listen?.(ctx.el, "epub");
    await show(0);
  }

  // ================= Entry points =================
  const kindOf = (name) => Object.keys(EXTS).find((k) => EXTS[k].includes(ext(name)));
  // One header row: the name (cut with three dots), Listen and Download as they are, and the usual X at the top right.
  function header(ctx) {
    const hd = ctx.el.querySelector(".mbf-pv-h"); if (!hd) return;
    const nm = hd.querySelector(".mbf-pv-t"); if (nm && ctx.name) nm.title = ctx.name;
    const c = hd.querySelector("[data-pv-close]"); if (!c || c.classList.contains("vw-x")) return;
    c.className = "icon-btn vw-x"; c.setAttribute("aria-label", t("close")); c.title = t("close");
    c.innerHTML = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  }
  // PDF, Markdown and text open in the same sheet without passing through open(): they get the same X.
  const sheetX = () => { const el = document.getElementById("mbf-pv"); if (el) header({ el }); };
  const watchSheet = () => new MutationObserver((ms) => { for (const m of ms) for (const n of m.addedNodes) if (n.id === "mbf-pv") sheetX(); }).observe(document.body, { childList: true });
  if (document.body) watchSheet(); else document.addEventListener("DOMContentLoaded", watchSheet, { once: true });
  // The chapter chooser is a select, which cannot carry an unseen strip itself: its wrapper does (phone only), above and below, so the list is not covered.
  async function open(ctx) {
    newLive();
    ctx.el.classList.add("vw-on");
    header(ctx);
    const b = ctx.b;
    try {
      if (ctx.kind === "image") await image(ctx);
      else if (ctx.kind === "video" || ctx.kind === "audio") media(ctx);
      else if (ctx.kind === "csv") await csv(ctx);
      else if (ctx.kind === "ods") await ods(ctx);
      else if (ctx.kind === "epub") await epub(ctx);
    } catch (err) {
      if (!ctx.isOpen()) return;
      fail(b, err?.big ? t("tooBig") : ctx.kind === "image" ? t("imgFail") : t("cantOpen"));
    }
  }
  MB.viewers = { handles: (k) => HANDLES.includes(k), kindOf, open, cleanup, parseCsv, t, _stats: () => ({ ...lastStats }) };
})();
