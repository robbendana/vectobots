// Feature: editable Sheets. A CSV or TSV sheet in the Library that you and its Bot both edit. It works like editable Docs (docs.js):
// - Edit: tap a cell, type, Enter. One Edit session is one version. Saves by itself.
// - Select cells, then "Ask <Bot>": the Bot changes those cells in place. Each change shows tinted, with Keep and Put back (all of them, or one by one).
// It draws inside the sheet page in artifacts.js and never adds a second review panel or Versions list.
// To leave it out: remove the two lines in index.html. The sheet then opens in the old read-only table.
(() => {
  "use strict";
  const { esc } = MB;
  // Every label in one place so it translates in one go. {n}, {bot} and {range} are filled in.
  const T = { edit: "Edit", done: "Done", saving: "Saving", saved: "Saved", notSaved: "Not saved. Trying again", send: "Send", ph: "What should change?", keep: "Keep", putBack: "Put back",
    keepAll: "Keep all", putBackAll: "Put back all", show: "Show changes", hide: "Hide changes", changesOne: "1 change from {bot}", changesMany: "{n} changes from {bot}", working: "{bot} is changing this", stop: "Stop",
    collided: "Your words for {cells} were not saved: those cells changed since.", useMine: "Use my words", discard: "Discard", clashSheet: "In {sheet}.", keptWords: "Your earlier words were kept. Saving them now.", merged: "The sheet changed while you typed. Both are kept.", theBot: "The Bot", skipped: "{n} of its changes did not fit your cells and were left out.", noChange: "{bot} did not change the sheet. See the chat.",
    failed: "Could not do that", updated: "This sheet was updated", selectFirst: "Select the cells to change first.", was: "Before", now: "Now", ask: "Ask {bot}", to: "To {bot}", cells: "Cells {range}",
    addRow: "Add row", addCol: "Add column", undo: "Undo", redo: "Redo", find: "Find", clear: "Clear selection", rows: "{n} rows, {c} columns", empty: "This sheet is empty.", tooMany: "Select fewer cells (400 at most).", more: "Only the first {n} rows are shown.", download: "Download Excel", row: "Row", tooBig: "This sheet is too big to edit here. You can still read it and download it.", cannotSave: "Not saved:", grid: "Sheet, {n} rows and {c} columns. Tap a cell to select it." };
  const fill = (s, o) => s.replace(/\{(\w+)\}/g, (_, k) => o[k]);
  const $ = (id) => document.getElementById(id);
  const MAX_CELL = 4000, MAX_ASK = 400, SHOW_ROWS = 500, MAX_ROWS = 5000, MAX_COLS = 100;
  let cur = null; // { key, id, version, botId, format, rows, marks }
  let sel = null; // { r1, c1, r2, c2 } (counted from 0)
  let anchor = null; // the cell a range grows from
  let wait = null; // { id, botId, since, seen, timer }
  let listOpen = false;
  let redrawing = false; // the page is being drawn again: the open cell keeps its words and stays open
  // the sorted column must not sit under the pinned row numbers
  const clearPinned = (c) => { const wr = $("sx-wrap"), th = document.querySelector(`[data-sx-col="${c}"]`), co = document.querySelector(".sx-corner"); if (!wr || !th || !co) return; const d = th.getBoundingClientRect().left - co.getBoundingClientRect().right; if (d < 0) wr.scrollLeft += d; else { const o = th.getBoundingClientRect().right - wr.getBoundingClientRect().right; if (o > 0) wr.scrollLeft += o; } };
  let sortCol = -1, sortDir = 1; // reading order only: Edit and selecting go back to the file's order
  const view = { filter: null }; // a filter shows fewer rows for now; it is not saved
  let editing = null; // { id, base, session, timer, dirty, cell: { r, c } | null }

  // Words not yet saved are kept outside the page (and across a reload) until the server has them.
  // One slot for each sheet, so words kept for one sheet are never lost by typing in another.
  const KEEP = "mb.sheets.unsaved.";
  const stashed = (id) => { try { return JSON.parse(localStorage.getItem(KEEP + id) || "null"); } catch { return null; } };
  const stash = (id, o) => { try { if (o) localStorage.setItem(KEEP + id, JSON.stringify(o)); else localStorage.removeItem(KEEP + id); } catch { /* storage may be blocked */ } };
  const keptIds = () => { try { return Object.keys(localStorage).filter((k) => k.startsWith(KEEP)).map((k) => k.slice(KEEP.length)); } catch { return []; } };
  const flushing = new Set();
  // Words that could not be laid on a cell that changed since are held, never thrown away: the person chooses (Use my words / Discard).
  const CLASH = "mb.sheets.clash.";
  const clashed = (id) => { try { return JSON.parse(localStorage.getItem(CLASH + id) || "[]"); } catch { return []; } };
  const holdClash = (id, list) => { try { const all = [...clashed(id).filter((o) => !list.some((e) => e.r === o.r && e.c === o.c)), ...list]; if (all.length) localStorage.setItem(CLASH + id, JSON.stringify(all)); else localStorage.removeItem(CLASH + id); } catch { /* storage may be blocked */ } };
  // Each typed cell is kept as { r, c, was, new }: what the cell held when the typing began, and what was typed. Kept words are laid
  // back onto the newest sheet by cell, so an older copy never replaces a cell that changed since (that cell is reported instead).
  function rec(ed, r, c, was, now) {
    const k = `${r},${c}`, e = (ed.edits[k] ||= { r, c, was, new: now });
    e.new = now;
    if (e.new === e.was) delete ed.edits[k];
  }
  function reconcile(p, serverRows) {
    const rows = serverRows.map((r) => r.slice()), skipped = [];
    for (const e of Object.values(p.edits || {})) {
      const here = rows[e.r]?.[e.c] ?? "";
      if (here === e.new) continue;
      if (here === e.was) { while (rows.length <= e.r) rows.push([]); const w = Math.max(e.c + 1, ...rows.map((x) => x.length)); rows.forEach((x) => { while (x.length < w) x.push(""); }); rows[e.r][e.c] = e.new; }
      else skipped.push(e);
    }
    return { rows, skipped };
  }
  const told = (sk, id) => { if (!sk.length) return; holdClash(id, sk.map(({ r, c, was, new: n }) => ({ r, c, was, new: n }))); paintClash(); };
  // Kept words are sent with the version they started from. The server merges cell by cell against that version, so a cell
  // typed elsewhere since stays as it is and only cells left untouched here take the newer words; nothing newer is replaced.
  async function flush(only) {
    for (const id of only ? [String(only)] : keptIds()) {
      const p = stashed(id); if (!p || flushing.has(id)) continue;
      if (editing && String(editing.id) === id) continue; // being typed in right now: its own save sends it
      flushing.add(id);
      try {
        let send = { rows: p.rows, base: p.base }, skipped = [];
        const s = await MB.api("GET", `/api/artifacts/${p.id}/sheet`);
        if (s.editable === false) continue;
        if (editing && String(editing.id) === id) continue; // Edit was tapped while this was reading: its own save sends the words
        if (JSON.stringify(stashed(id)) !== JSON.stringify(p)) continue; // the words changed meanwhile: the next round sends the newest
        if (s.version !== p.base && p.edits && !p.struct) { const m = reconcile(p, s.rows); send = { rows: m.rows, base: s.version }; skipped = m.skipped; } // newer words are never replaced
        const r = await MB.api("POST", `/api/artifacts/${p.id}/sheet/save`, { ...send, session: p.session });
        const now = stashed(id); if (now && JSON.stringify(now.rows) === JSON.stringify(p.rows)) stash(id, null);
        told(skipped, p.id);
        if (cur && cur.id === p.id && !editing) { cur.version = r.version; cur.rows = r.rows; cur.marks = r.marks || []; paintAll(); }
      } catch (e) { if (e?.status === 404) stash(id, null); /* the sheet is gone */ } finally { flushing.delete(id); }
    }
  }
  const botName = (id) => MB.bot?.(id)?.name || T.theBot;
  const isSheetKey = (k) => /^f\d+\/\d+\/sheet$/.test(k);
  const colName = (c) => { let s = ""; for (;;) { s = String.fromCharCode(65 + (c % 26)) + s; if (c < 26) break; c = Math.floor(c / 26) - 1; } return s; };
  const addr = (r, c) => `${colName(c)}${r + 1}`;
  const width = () => cur.rows.reduce((m, r) => Math.max(m, r.length), 0);
  const cell = (r, c) => cur.rows[r]?.[c] ?? "";
  const NUM = /^\s*[-+]?\$?\s*\d[\d,]*(\.\d+)?\s*%?\s*$/;
  const range = () => (sel ? (sel.r1 === sel.r2 && sel.c1 === sel.c2 ? addr(sel.r1, sel.c1) : `${addr(sel.r1, sel.c1)}:${addr(sel.r2, sel.c2)}`) : "");

  function paintClash() {
    document.getElementById("sx-clash")?.remove();
    const doc = $("rv-doc"); if (!doc || !cur) return;
    const list = clashed(cur.id); if (!list.length) return;
    const cells = list.slice(0, 4).map((e) => `${addr(e.r, e.c)} "${e.new}"`).join(", ") + (list.length > 4 ? ", …" : "");
    doc.insertAdjacentHTML("afterbegin", `<div class="dx-wait sx-clash" id="sx-clash" role="alert"><span>${esc(fill(T.collided, { cells }))}</span><button type="button" class="k-btn" data-sx="useclash">${esc(T.useMine)}</button><button type="button" class="k-btn danger" data-sx="dropclash">${esc(T.discard)}</button></div>`);
  }
  async function useClash() {
    if (!cur || editing) return;
    const list = clashed(cur.id); if (!list.length) return;
    const rows = cur.rows.map((r) => r.slice());
    for (const e of list) { while (rows.length <= e.r) rows.push([]); const w = Math.max(e.c + 1, ...rows.map((x) => x.length)); rows.forEach((x) => { while (x.length < w) x.push(""); }); rows[e.r][e.c] = e.new; }
    try {
      const r = await MB.api("POST", `/api/artifacts/${cur.id}/sheet/save`, { rows, base: cur.version, session: `c${Date.now().toString(36)}` });
      try { localStorage.removeItem(CLASH + cur.id); } catch { /* ignore */ }
      cur.version = r.version; cur.rows = r.rows; cur.marks = r.marks || []; paintAll();
    } catch (e) { MB.toast(e?.message || T.failed); }
  }
  function dropClash() { if (!cur) return; try { localStorage.removeItem(CLASH + cur.id); } catch { /* ignore */ } paintClash(); }
  async function sync(key, tries = 0) {
    const art = $("rv-doc");
    if (!isSheetKey(key) || !art || art.dataset.sx === key) return;
    if (art.textContent.trim() === "Loading…") { if (tries < 25) setTimeout(() => sync(key, tries + 1), 200); return; }
    const [, id, ver] = key.match(/^f(\d+)\/(\d+)\//);
    let s;
    try { s = await MB.api("GET", `/api/artifacts/${id}/sheet`); } catch { return; } // not csv or tsv: the old read-only table stays
    if ($("rv-doc") !== art || +ver !== s.version) return; // an older version is view only; Show history restores it
    if (s.editable === false) { art.dataset.sx = key; if (!art.querySelector(".sx-big")) art.insertAdjacentHTML("afterbegin", `<p class="mb-sub sx-big" role="note">${esc(T.tooBig)}</p>`); return; } // the old read-only table stays, with the reason where Edit would be
    art.dataset.sx = key;
    const was = cur && cur.id === +id && editing ? editing : null; // the Bot finished while you were typing: you stay in Edit
    const local = was?.dirty ? cur.rows : null;
    cur = { key, id: +id, version: s.version, botId: s.botId, format: s.format, rows: s.rows, marks: s.marks || [], style: s.style && typeof s.style === "object" ? s.style : {} };
    if (was) { editing = was; was.hist = []; was.hi = 0; if (local) { cur.rows = local; clearTimeout(was.timer); was.timer = setTimeout(save, 300); } else was.base = s.version; }
    else { sel = null; anchor = null; editing = null; }
    if (wait && wait.id === cur.id && cur.version > wait.since) stopWait();
    document.querySelector(".rv-sheetp")?.classList.add("sx-on"); // a Sheet has no Approve, Comment or Reject: you edit it, and Keep or Put back answers a change
    art.classList.add("sx-doc");
    paintAll();
    if (document.querySelector('.rv-status[data-status="pending"], .bv-st[data-status="pending"]') && !cur.marks.length) setTimeout(redraw, 0); // opening took it out of review: the header's mark follows
    if (stashed(cur.id)) flush(cur.id);
  }
  MB.on("fileStage", (e) => sync(e.key));
  MB.on("status", (e) => { if (wait && e.botId === wait.botId && e.working) wait.seen = true; if (wait && wait.seen && e.botId === wait.botId && !e.working) { const w = wait; stopWait(); refreshLater(w); } });
  async function refreshLater(w) {
    if (editing?.cell) redrawing = true; // the box is rebuilt with what was typed in it
    try { await redraw(); } finally { redrawing = false; }
    setTimeout(() => { if (cur && cur.id === w.id && cur.version <= w.since) MB.toast(fill(T.noChange, { bot: botName(w.botId) })); }, 600);
  }
  async function redraw() { await MB.review?.refreshOpen?.(); MB.review?.reload?.(); }


  // ---- how the Sheet looks: kept beside the CSV (cur.style), so the CSV stays plain for Bots ----------------------------------
  // style = { cw: {col: px}, rh: {row: px}, fr: frozen rows, fc: frozen columns, hr: [hidden rows], hc: [hidden cols], mg: [[r1,c1,r2,c2]], cells: {"r,c": {b,i,col,bg,al,w,nf,bd}} }
  const styleOf = () => (cur.style ||= {});
  const cst = (r, c) => cur.style?.cells?.[`${r},${c}`] || null;
  let styleT = 0, stylePending = null;
  const sendStyle = async (o) => { for (let i = 0; i < 3; i++) { try { await MB.api("POST", `/api/artifacts/${o.id}/sheet/style`, { style: o.S || {} }); return; } catch (e) { if (i === 2) MB.toast(e?.message || T.failed); else await new Promise((r) => setTimeout(r, 1500)); } } };
  function saveStyle() {
    const id = cur?.id, S = cur?.style; if (!id) return;
    if (stylePending && stylePending.id !== id) { clearTimeout(styleT); sendStyle(stylePending); }
    clearTimeout(styleT); stylePending = { id, S };
    styleT = setTimeout(() => { const o = stylePending; stylePending = null; if (o) sendStyle(o); }, 500);
  }
  function setStyle(patch, box) { // patch: { b: 1, col: "#c00", al: null (removes) ... } on the chosen cells
    const b = box || sel; if (!b || !cur) return;
    const cells = (styleOf().cells ||= {});
    for (let r = b.r1; r <= b.r2; r++) for (let c = b.c1; c <= b.c2; c++) {
      const k = `${r},${c}`, o = { ...(cells[k] || {}) };
      for (const [p, v] of Object.entries(patch)) { if (v == null || v === false || v === "") delete o[p]; else o[p] = v; }
      if (Object.keys(o).length) cells[k] = o; else delete cells[k];
    }
    saveStyle(); paintAll();
  }
  const allHave = (prop) => { if (!sel) return false; for (let r = sel.r1; r <= sel.r2; r++) for (let c = sel.c1; c <= sel.c2; c++) if (!cst(r, c)?.[prop]) return false; return true; };
  const rowShown = (r) => !(cur?.style?.hr || []).includes(r) && !(view.filter && r > 0 && !view.filter.ok.has(String(cur.rows[r]?.[view.filter.c] ?? "")));
  const hiddenR = () => new Set(cur?.style?.hr || []), hiddenC = () => new Set(cur?.style?.hc || []);
  const mergeAt = (r, c) => { for (const [r1, c1, r2, c2] of cur.style?.mg || []) { if (r === r1 && c === c1) return { head: true, rs: r2 - r1 + 1, cs: c2 - c1 + 1 }; if (r >= r1 && r <= r2 && c >= c1 && c <= c2) return { covered: true }; } return null; };
  // numbers shown the way the format says; the cell keeps its plain value
  const FORMATS = ["", "num", "cur", "pct", "date"];
  function formatted(text, nf) {
    if (!nf || text === "") return text;
    const n = typeof text === "number" ? text : (() => { const l = MB.sx.literal(text); return typeof l === "number" ? l : null; })();
    const loc = MB.lang || document.documentElement.lang || undefined;
    try {
      if (nf === "date") { const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(text).trim()); if (!m) return text; return new Date(+m[1], +m[2] - 1, +m[3]).toLocaleDateString(loc, { year: "numeric", month: "short", day: "numeric" }); }
      if (n == null) return text;
      if (nf === "num") return n.toLocaleString(loc, { minimumFractionDigits: 2, maximumFractionDigits: 2 });
      if (nf === "cur") return n.toLocaleString(loc, { style: "currency", currency: "USD" });
      if (nf === "pct") return (n * 100).toLocaleString(loc, { maximumFractionDigits: 2 }) + "%";
    } catch { /* an unknown locale shows the plain value */ }
    return text;
  }
  const NUMRE = /^\s*-?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?\s*$/i;
  let calcK = null; // the calculator for the rows now on the page
  const disp = (r, c) => { const t = calcK ? calcK.shown(r, c) : cell(r, c); return formatted(t, cst(r, c)?.nf); };
  const HEX = /^#[0-9a-fA-F]{3,8}$/, px = (v, lo, hi) => { const n = Number(v); return Number.isFinite(n) ? Math.max(lo, Math.min(hi, Math.round(n))) : 0; };
  const cellStyleAttr = (r, c) => {
    const o0 = cst(r, c), o = o0 && { ...o0, col: HEX.test(o0.col || "") ? o0.col : null, bg: HEX.test(o0.bg || "") ? o0.bg : null }; const S = cur.style || {}; let st = "";
    const w = px(S.cw?.[c], 0, 800); if (w) st += `width:${w}px;min-width:${w}px;max-width:${w}px;`;
    if (o) {
      if (o.b) st += "font-weight:700;"; if (o.i) st += "font-style:italic;";
      if (o.col) st += `color:${o.col};`; else if (o.bg) st += "color:#1b1c1f;"; if (o.bg) st += `background:${o.bg};`;
      if (o.al) st += `text-align:${o.al === "l" ? "left" : o.al === "r" ? "right" : "center"};`;
      if (o.w) st += "white-space:normal;word-break:break-word;";
      if (o.bd) st += "border:1px solid var(--text-2);";
    }
    return st ? ` style="${st}"` : "";
  };
  // Freeze: the first rows and columns stay in view. The place they stick at is measured after the page is drawn.
  function applyFreeze() {
    const S = cur?.style || {}, wr = $("sx-wrap"); if (!wr) return;
    const head = wr.querySelector("thead th"), hh = head ? head.getBoundingClientRect().height : 32;
    const corner = wr.querySelector(".sx-corner"), rw = corner ? corner.getBoundingClientRect().width : 40;
    const fr = S.fr || 0, fc = S.fc || 0;
    let top = hh; const rows = Array.from(wr.querySelectorAll("#sx-body tr"));
    let shownIdx = 0;
    for (const tr of rows) {
      const r = +tr.querySelector("th.sx-row")?.dataset.sxRow; if (r >= fr) break;
      tr.querySelectorAll("td, th").forEach((x) => { x.classList.add("sx-fz"); x.style.top = `${top}px`; });
      top += tr.getBoundingClientRect().height; shownIdx++;
    }
    if (fc) {
      let left = rw; const first = wr.querySelector("#sx-body tr"); if (!first) return;
      const cols = Array.from(wr.querySelectorAll("thead th.sx-col")).filter((th) => +th.dataset.sxCol < fc);
      for (const th of cols) {
        const c = +th.dataset.sxCol, wdt = th.getBoundingClientRect().width;
        wr.querySelectorAll(`[data-sx-col="${c}"], #sx-body td[data-c="${c}"]`).forEach((x) => { if (x.tagName === "TD" && x.style.top) x.classList.add("sx-fzx"); x.classList.add("sx-fz", "sx-fzc"); x.style.left = `${left}px`; });
        left += wdt;
      }
    }
  }
  // Drag a column's right edge or a row's bottom edge to change its size.
  function wireResize() {
    const wr = $("sx-wrap"); if (!wr) return;
    wr.addEventListener("pointerdown", (e) => {
      const h = e.target.closest?.(".sx-rz"); if (!h || !editing) return;
      e.preventDefault(); e.stopPropagation(); commit();
      const isCol = h.dataset.rz === "c", i = +h.dataset.i, host = h.parentElement, start = isCol ? e.clientX : e.clientY, size0 = isCol ? host.getBoundingClientRect().width : host.getBoundingClientRect().height;
      const S = styleOf(); h.setPointerCapture?.(e.pointerId);
      const apply = (v) => {
        if (isCol) { (S.cw ||= {})[i] = v; wr.querySelectorAll(`[data-sx-col="${i}"], #sx-body td[data-c="${i}"]`).forEach((x) => { x.style.width = x.style.minWidth = x.style.maxWidth = `${v}px`; }); }
        else { (S.rh ||= {})[i] = v; const tr = host.closest("tr"); tr.style.height = `${v}px`; tr.querySelectorAll("td, th").forEach((x) => { x.style.height = `${v}px`; }); }
      };
      const mv = (ev) => { const d = (isCol ? ev.clientX : ev.clientY) - start; apply(Math.round(Math.max(isCol ? 36 : 24, Math.min(isCol ? 800 : 400, size0 + d)))); };
      const up = () => { h.removeEventListener("pointermove", mv); h.removeEventListener("pointerup", up); h.removeEventListener("pointercancel", up); saveStyle(); applyFreeze(); };
      h.addEventListener("pointermove", mv); h.addEventListener("pointerup", up); h.addEventListener("pointercancel", up);
    });
    wr.addEventListener("dblclick", (e) => { // a double tap on the edge sizes the column to its words
      const h = e.target.closest?.(".sx-rz[data-rz=c]"); if (!h || !editing) return; e.preventDefault(); e.stopPropagation();
      const c = +h.dataset.i; let best = 60; wr.querySelectorAll(`#sx-body td[data-c="${c}"]`).forEach((td) => { const t = td.textContent; best = Math.max(best, Math.min(500, Math.ceil(t.length * 8.2) + 28)); });
      (styleOf().cw ||= {})[c] = best; saveStyle(); paintAll();
    }, true);
  }

  // ---- the grid ------------------------------------------------------------------------------
  const markAt = (r, c) => cur.marks.findIndex((m) => m.r === r && m.c === c);
  function paintAll() {
    const doc = $("rv-doc"); if (!doc || !cur) return;
    const inp0 = $("sx-in"), pending = inp0 ? (inp0.value !== inp0.defaultValue ? inp0.value : null) : (editing?.cell && editing.text != null ? editing.text : null); // words typed in the open cell and not yet entered
    const keepX = $("sx-wrap")?.scrollLeft || 0, keepY = $("sx-wrap")?.scrollTop || 0;
    redrawing = true; // the page is rebuilt below: a box removed in the process must not enter its words (they are put back in it)
    const w = width(), shown = Math.min(cur.rows.length, SHOW_ROWS);
    calcK = MB.sx.calc(cur.rows); const hidR = hiddenR(), hidC = hiddenC(), S = cur.style || {};
    const numeric = Array.from({ length: w }, (_, c) => { const vals = cur.rows.slice(1).map((r, i) => calcK.shown(i + 1, c)).filter((x) => x.trim()); return vals.length > 0 && vals.every((x) => NUM.test(x)); });
    const order = Array.from({ length: sortCol >= 0 ? cur.rows.length : Math.min(cur.rows.length, SHOW_ROWS) }, (_, i) => i);
    if (sortCol >= 0 && sortCol < w) {
      const c = sortCol, blank = (r) => String(cur.rows[r][c] ?? "").trim() === "";
      const cmp = numeric[c] ? (a, b) => parseFloat(String(cur.rows[a][c]).replace(/[$,%\s]/g, "")) - parseFloat(String(cur.rows[b][c]).replace(/[$,%\s]/g, "")) : (a, b) => String(cur.rows[a][c] ?? "").localeCompare(String(cur.rows[b][c] ?? ""), undefined, { numeric: true, sensitivity: "base" });
      const rest = order.slice(1).sort((a, b) => (blank(a) - blank(b)) || sortDir * cmp(a, b)); // empty cells stay last
      order.splice(1, order.length, ...rest);
    }
    order.length = Math.min(order.length, SHOW_ROWS);
    const th0 = (c) => `<th scope="col" class="sx-col" data-sx-col="${c}"${cellStyleAttrH(c)} aria-sort="${sortCol === c ? (sortDir > 0 ? "ascending" : "descending") : "none"}">${colName(c)}<span class="sx-arr" aria-hidden="true">${sortCol === c ? (sortDir > 0 ? "▲" : "▼") : ""}</span>${editing ? `<i class="sx-rz" data-rz="c" data-i="${c}"></i>` : ""}</th>`;
    const cellStyleAttrH = (c) => { const w = px(S.cw?.[c], 0, 800); return w ? ` style="width:${w}px;min-width:${w}px;max-width:${w}px"` : ""; };
    const head = `<tr><th class="sx-corner" scope="col"><span class="sr-only">${esc(T.row)}</span></th>${Array.from({ length: w }, (_, c) => (hidC.has(c) ? "" : th0(c))).join("")}</tr>`;
    const body = order.filter((r) => !hidR.has(r) && !(view.filter && !view.filter.ok.has(String(cur.rows[r][view.filter.c] ?? "")) && r > 0)).map((r) => [cur.rows[r], r]).map(([row, r]) => `<tr${px(S.rh?.[r], 0, 400) ? ` style="height:${px(S.rh[r], 0, 400)}px"` : ""}><th scope="row" class="sx-row" data-sx-row="${r}"${px(S.rh?.[r], 0, 400) ? ` style="height:${px(S.rh[r], 0, 400)}px"` : ""}>${r + 1}${editing ? `<i class="sx-rz" data-rz="r" data-i="${r}"></i>` : ""}</th>${Array.from({ length: w }, (_, c) => {
      if (hidC.has(c)) return "";
      const mg = mergeAt(r, c); if (mg?.covered) return "";
      const m = markAt(r, c), o = cst(r, c);
      return `<td data-r="${r}" data-c="${c}"${mg?.head ? ` rowspan="${mg.rs}" colspan="${mg.cs}"` : ""} class="${numeric[c] && r > 0 && !o?.al ? "sx-n " : ""}${r === 0 ? "sx-h " : ""}${calcK.isFormula(r, c) ? "sx-fx " : ""}${m >= 0 ? "sx-chg" : ""}"${cellStyleAttr(r, c)}${m >= 0 ? ` title="${esc(T.was)}: ${esc(cur.marks[m].old || "—")}"` : ""}>${esc(disp(r, c))}</td>`;
    }).join("")}</tr>`).join("");
    const hadStatus = $("sx-st")?.textContent || "", findOpen = finder?.isOpen?.(), findQ = $("ed-q")?.value || "";
    doc.innerHTML = `<div class="sx-tools ed-bar" id="sx-tools" role="group"></div><div id="sx-findhost" class="sx-findhost">${MB.ed.find.html()}</div><div class="sx-fbar" id="sx-fbar"><span class="sx-fn" id="sx-fn"></span><span class="sx-fxl" aria-hidden="true">ƒ</span><input id="sx-fx" class="sx-fx" type="text" autocomplete="off" spellcheck="false" aria-label="${esc(X.formula)}" disabled></div>
      <div class="sx-wrap" id="sx-wrap" tabindex="0" role="region" aria-label="${esc(fill(T.grid, { n: cur.rows.length, c: w }))}"><table class="sx-grid"><thead>${head}</thead><tbody id="sx-body">${body}</tbody></table></div>
      ${cur.rows.length ? "" : `<p class="mb-sub sx-empty">${esc(T.empty)}</p>`}${cur.rows.length > shown ? `<p class="mb-sub sx-more">${esc(fill(T.more, { n: shown }))}</p>` : ""}<div class="ed-foot" id="sx-statusbar" data-had="${esc(hadStatus)}"></div><div id="sx-foot"></div>`;
    finder = MB.ed.find.wire($("sx-findhost"), findApi());
    if (findOpen) { $("ed-find").hidden = false; $("ed-q").value = findQ; finder.refresh(); }
    const wr = $("sx-wrap"); wr.scrollLeft = keepX; wr.scrollTop = keepY;
    wireResize(); applyFreeze();
    paintTools(); paintSel(); paintBar(); paintAsk(); paintClash();
    if (editing?.cell) { startCell(editing.cell.r, editing.cell.c, true); if (pending != null && $("sx-in")) { $("sx-in").value = pending; editing.text = pending; } }
    redrawing = false;
  }
  function paintSel() {
    document.querySelectorAll("#sx-body .sx-sel, #sx-body .sx-cur").forEach((x) => x.classList.remove("sx-sel", "sx-cur"));
    if (sel) for (let r = sel.r1; r <= sel.r2; r++) for (let c = sel.c1; c <= sel.c2; c++) document.querySelector(`#sx-body td[data-r="${r}"][data-c="${c}"]`)?.classList.add("sx-sel");
    if (anchor) document.querySelector(`#sx-body td[data-r="${anchor.r}"][data-c="${anchor.c}"]`)?.classList.add("sx-cur");
    paintTools(); paintFxBar();
    paintAsk();
  }
  const status = (t) => { const s = $("sx-st"); if (s) s.textContent = t; };
  function paintTools() {
    const t = $("sx-tools"); if (!t || !cur) return;
    const on = !!editing, bot = botName(cur.botId), E = MB.ed;
    t.className = "sx-tools ed-bar";
    t.innerHTML = `${on ? `<span class="ed-g">${E.btn("rowplus", T.addRow, 'data-sx="addrow"')}${E.btn("colplus", T.addCol, 'data-sx="addcol"')}</span><span class="ed-sep" aria-hidden="true"></span><span class="ed-g">${E.btn("undo", T.undo, 'data-sx="undo"')}${E.btn("redo", T.redo, 'data-sx="redo"')}</span><span class="ed-sep" aria-hidden="true"></span><span class="ed-g">${E.btn("bold", X.bold, 'data-sx="bold"')}${E.btn("italic", X.italic, 'data-sx="italic"')}${E.btn("textcolor", X.textColor, 'data-sx="tcol" aria-haspopup="menu"')}${E.btn("fillcolor", X.fillColor, 'data-sx="fcol" aria-haspopup="menu"')}${E.btn("align", X.align, 'data-sx="align" aria-haspopup="menu"')}${E.btn("wrap", X.wrap, 'data-sx="wrap"')}${E.btn("numfmt", X.format, 'data-sx="nfmt" aria-haspopup="menu"')}</span><span class="ed-sep" aria-hidden="true"></span>` : ""}<span class="ed-g">${E.btn("find", T.find, 'data-sx="find"')}${on ? E.btn("more", X.more, 'data-sx="more" aria-haspopup="menu"') : ""}<span class="sx-grow ed-g" aria-hidden="true"></span><a class="k-ibtn ed-b" data-sx="xlsx" href="/api/artifacts/${cur.id}/sheet.xlsx" download title="${esc(T.download)}" aria-label="${esc(T.download)}" data-tip="${esc(T.download)}">${E.icon("download")}</a></span><span class="ed-gap"></span>${sel ? E.btn("ask", fill(T.ask, { bot }), 'data-sx="ask"') : ""}${on ? E.btn("check", T.done, 'data-sx="done"', "done") : E.btn("pencil", T.edit, 'data-sx="edit"')}`;
    MB._emit({ type: "sheetTools", id: cur.id }); // data.js adds its Chart button here
    paintFoot();
  }
  // The bottom line: what is saved, which cells are chosen, how big the sheet is.
  function paintFoot() {
    const f = $("sx-statusbar"); if (!f || !cur) return;
    const sp = $("sx-st"), had = sp ? sp.textContent : f.dataset.had || "";
    f.innerHTML = `<span class="dx-st" id="sx-st" role="status">${esc(had)}</span>${sel ? `<span class="sx-range" aria-live="polite">${esc(range())}</span>` : ""}${statsText() ? `<span class="sx-stats" aria-live="polite">${esc(statsText())}</span>` : ""}${view.filter ? `<span class="sx-chipf">${esc(tr("filtered"))} ${colName(view.filter.c)}</span>` : ""}<span class="sx-size">${esc(fill(MB.t(T.rows), { n: cur.rows.length, c: width() }))}</span>`;
  }
  // ---- Undo and Redo: each cell entered or cleared, and each added row or column, is one step.
  const note = (op) => { if (!editing) return; const h = (editing.hist ||= []); h.length = Math.min(h.length, editing.hi ?? h.length); h.push(op); if (h.length > 300) h.shift(); editing.hi = h.length; };
  function setCell(r, c, v) { while (cur.rows.length <= r) cur.rows.push(Array(Math.max(width(), 1)).fill("")); rec(editing, r, c, cell(r, c), v); { const w = Math.max(width(), c + 1); cur.rows.forEach((x) => { while (x.length < w) x.push(""); }); } cur.rows[r][c] = v; const i = markAt(r, c); if (i >= 0) cur.marks.splice(i, 1); }
  function step(back) {
    if (!editing) return; commit();
    const h = editing.hist || [], i = back ? (editing.hi ?? 0) - 1 : (editing.hi ?? 0); if (i < 0 || i >= h.length) return;
    const op = h[i]; editing.hi = back ? i : i + 1;
    if (op.snap) { const to = back ? op.snap : op.after; cur.rows = to.rows.map((r) => r.slice()); cur.style = JSON.parse(JSON.stringify(to.style)); saveStyle(); editing.edits = {}; }
    else if (op.cells) for (const x of back ? [...op.cells].reverse() : op.cells) setCell(x.r, x.c, back ? x.o : x.n);
    else if (op.t === "row") { if (back) cur.rows.pop(); else cur.rows.push(Array(Math.max(width(), 1)).fill("")); }
    else if (op.t === "col") { if (back) cur.rows.forEach((r) => r.pop()); else cur.rows.forEach((r) => r.push("")); }
    typed(); paintAll();
  }
  // ---- Find: every cell that holds the words is tinted; Next and Previous move between them.
  let finder = null, hitList = [];
  const findApi = () => ({
    clear() { hitList = []; document.querySelectorAll("#sx-body .sx-hit, #sx-body .sx-hitc").forEach((x) => x.classList.remove("sx-hit", "sx-hitc")); },
    search(q) {
      this.clear(); if (!q || !cur) return 0; const n = q.toLowerCase();
      cur.rows.forEach((row, r) => row.forEach((v, c) => { if (String(v ?? "").toLowerCase().includes(n)) hitList.push({ r, c }); }));
      for (const h of hitList) document.querySelector(`#sx-body td[data-r="${h.r}"][data-c="${h.c}"]`)?.classList.add("sx-hit");
      return hitList.length;
    },
    show(i) {
      document.querySelectorAll("#sx-body .sx-hitc").forEach((x) => x.classList.remove("sx-hitc"));
      const h = hitList[i]; if (!h) return;
      const td = document.querySelector(`#sx-body td[data-r="${h.r}"][data-c="${h.c}"]`); td?.classList.add("sx-hitc"); td?.scrollIntoView({ block: "center", inline: "center" });
    },
  });


  // ---- the richer Sheet: labels, formats, the formula bar, structure, copy and paste, fill ---------------------------------------------
  const X = { bold: "Bold", italic: "Italic", textColor: "Text colour", fillColor: "Fill colour", align: "Align", alLeft: "Left", alCenter: "Centre", alRight: "Right", wrap: "Wrap text", format: "Number format",
    fmtPlain: "Plain", fmtNum: "Number", fmtCur: "Currency", fmtPct: "Percent", fmtDate: "Date", more: "More",
    cBlack: "Black", cRed: "Red", cOrange: "Orange", cGreen: "Green", cBlue: "Blue", cPurple: "Purple", cGrey: "Grey", cYellow: "Yellow", cNone: "No colour",
    insRowAbove: "Insert row above", insRowBelow: "Insert row below", insColLeft: "Insert column left", insColRight: "Insert column right", delRows: "Delete rows", delCols: "Delete columns",
    moveRowUp: "Move row up", moveRowDown: "Move row down", moveColLeft: "Move column left", moveColRight: "Move column right",
    hideRows: "Hide rows", hideCols: "Hide columns", showHidden: "Show hidden rows and columns", freezeRow: "Freeze top row", unfreezeRow: "Unfreeze top row", freezeCol: "Freeze first column", unfreezeCol: "Unfreeze first column",
    sortAZ: "Sort A to Z", sortZA: "Sort Z to A", filter: "Filter this column", clearFilter: "Clear filter", merge: "Merge cells", unmerge: "Unmerge cells", borders: "Borders", noBorders: "Remove borders", clearFmt: "Clear formatting",
    fillDown: "Fill down", fillRight: "Fill right", replace: "Find and replace", findWhat: "Find", replaceWith: "Replace with", replaceAll: "Replace all", cancel: "Cancel", replaced: "{n} replaced", apply: "Apply",
    sum: "Sum", avg: "Average", count: "Count", filtered: "Filtered", hiddenN: "{n} hidden", hiddenIn: "Some of those rows or columns are hidden or filtered out. Show them first.", settleFirst: "Keep or put back the Bot's changes first.", formula: "Formula", tooMuch: "That would make the sheet too big.", tooLong: "Choose which values to show:", pasted: "Pasted",
  };
  const COLORS = [["cBlack", "#1b1c1f"], ["cRed", "#c0392b"], ["cOrange", "#c9701a"], ["cGreen", "#236d46"], ["cBlue", "#2457b8"], ["cPurple", "#6b3fa0"], ["cGrey", "#6f6c64"]];
  const FILLS = [["cYellow", "#fff3b0"], ["cGreen", "#cfe8d6"], ["cBlue", "#cfe0f7"], ["cRed", "#f6d0cb"], ["cOrange", "#fadfc2"], ["cGrey", "#e4e2dc"]];
  const sw = (hex) => `<span class="sx-sw" style="background:${hex}" aria-hidden="true"></span>`;
  const tr = (k) => MB.t ? MB.t(X[k]) : X[k];
  const label = (k) => X[k];

  // Every change of the grid's shape is one step in Undo: the cells and the look before and after. Bot changes waiting for an answer stop it.
  const snapshot = () => ({ rows: cur.rows.map((r) => r.slice()), style: JSON.parse(JSON.stringify(cur.style || {})) });
  function structural(fn) {
    if (!editing || !cur) return false;
    if (cur.marks.length || wait) { MB.toast(X.settleFirst); return false; }
    commit(); const before = snapshot();
    try { fn(); } catch (e) { cur.rows = before.rows; cur.style = before.style; MB.toast(e?.message || T.failed); return false; }
    note({ snap: before, after: snapshot() }); editing.edits = {}; editing.struct = true;
    typed(); saveStyle(); paintAll(); return true;
  }
  const mapIdx = (i, at, by) => (by > 0 ? (i >= at ? i + by : i) : (i === at ? null : i > at ? i - 1 : i));
  function shiftStyle(kind, at, by) { // the look moves with the rows and columns
    const S = cur.style || {}; if (!Object.keys(S).length) return;
    const cells = {}; for (const [k, v] of Object.entries(S.cells || {})) { let [r, c] = k.split(",").map(Number); if (kind === "row") r = mapIdx(r, at, by); else c = mapIdx(c, at, by); if (r != null && c != null) cells[`${r},${c}`] = v; }
    if (S.cells) S.cells = cells;
    const key = kind === "row" ? "rh" : "cw"; if (S[key]) { const o = {}; for (const [k, v] of Object.entries(S[key])) { const i = mapIdx(+k, at, by); if (i != null) o[i] = v; } S[key] = o; }
    const hk = kind === "row" ? "hr" : "hc"; if (S[hk]) S[hk] = S[hk].map((i) => mapIdx(i, at, by)).filter((i) => i != null);
    if (S.mg) S.mg = S.mg.map(([r1, c1, r2, c2]) => { const a = kind === "row" ? [mapIdx(r1, at, by), mapIdx(r2, at, by)] : [mapIdx(c1, at, by), mapIdx(c2, at, by)]; if (a[0] == null || a[1] == null) return null; return kind === "row" ? [a[0], c1, a[1], c2] : [r1, a[0], r2, a[1]]; }).filter(Boolean);
  }
  const fixFormulas = (kind, at, by) => { cur.rows.forEach((row) => row.forEach((v, c) => { if (typeof v === "string" && v.startsWith("=")) row[c] = MB.sx.shiftRefs(v, kind, at, by); })); };
  function insertRow(at) { structural(() => { if (cur.rows.length >= MAX_ROWS) throw new Error(X.tooMuch); const w = Math.max(width(), 1); cur.rows.splice(at, 0, Array(w).fill("")); fixFormulas("row", at, 1); shiftStyle("row", at, 1); }); if (cur) { select(at, anchor?.c ?? 0, false); } }
  function insertCol(at) { structural(() => { if (width() >= MAX_COLS) throw new Error(X.tooMuch); cur.rows.forEach((r) => { while (r.length < width()) r.push(""); r.splice(at, 0, ""); }); fixFormulas("col", at, 1); shiftStyle("col", at, 1); }); if (cur) select(anchor?.r ?? 0, at, false); }
  function deleteRows() {
    if (!sel) return; const { r1, r2 } = sel;
    structural(() => { for (let r = r2; r >= r1; r--) { cur.rows.splice(r, 1); fixFormulas("row", r, -1); shiftStyle("row", r, -1); } if (!cur.rows.length) cur.rows.push([""]); });
    if (cur) select(Math.min(r1, cur.rows.length - 1), anchor?.c ?? 0, false);
  }
  function deleteCols() {
    if (!sel) return; const { c1, c2 } = sel;
    structural(() => { for (let c = c2; c >= c1; c--) { cur.rows.forEach((r) => r.splice(c, 1)); fixFormulas("col", c, -1); shiftStyle("col", c, -1); } if (width() === 0) cur.rows.forEach((r) => r.push("")); });
    if (cur) select(anchor?.r ?? 0, Math.min(c1, width() - 1), false);
  }
  function moveRow(d) { if (!sel || sel.r1 !== sel.r2) return; const r = sel.r1, t = r + d; if (t < 0 || t >= cur.rows.length) return; structural(() => { [cur.rows[r], cur.rows[t]] = [cur.rows[t], cur.rows[r]]; cur.rows = cur.rows.map((row) => row.map((v) => swapIn(v, "row", r, t))); const cells = cur.style?.cells; if (cells) { const a = {}, b = {}; for (const [k, v] of Object.entries(cells)) { const [rr, cc] = k.split(",").map(Number); if (rr === r) a[cc] = v; if (rr === t) b[cc] = v; } for (const k of Object.keys(cells)) { const rr = +k.split(",")[0]; if (rr === r || rr === t) delete cells[k]; } for (const [cc, v] of Object.entries(a)) cells[`${t},${cc}`] = v; for (const [cc, v] of Object.entries(b)) cells[`${r},${cc}`] = v; } }); select(t, anchor?.c ?? 0, false); }
  function moveCol(d) { if (!sel || sel.c1 !== sel.c2) return; const c = sel.c1, t = c + d; if (t < 0 || t >= width()) return; structural(() => { cur.rows.forEach((row) => { [row[c], row[t]] = [row[t], row[c]]; }); cur.rows = cur.rows.map((row) => row.map((v) => swapIn(v, "col", c, t))); const cells = cur.style?.cells; if (cells) { const a = {}, b = {}; for (const [k, v] of Object.entries(cells)) { const [rr, cc] = k.split(",").map(Number); if (cc === c) a[rr] = v; if (cc === t) b[rr] = v; } for (const k of Object.keys(cells)) { const cc = +k.split(",")[1]; if (cc === c || cc === t) delete cells[k]; } for (const [rr, v] of Object.entries(a)) cells[`${rr},${t}`] = v; for (const [rr, v] of Object.entries(b)) cells[`${rr},${c}`] = v; } const cw = cur.style?.cw; if (cw) { const x = cw[c], y = cw[t]; delete cw[c]; delete cw[t]; if (x != null) cw[t] = x; if (y != null) cw[c] = y; } }); select(anchor?.r ?? 0, t, false); }
  function sortRows(dir) { // a real sort of the file: the first row stays the header
    if (!anchor || cur.rows.length < 3) return; const c = anchor.c;
    structural(() => {
      const idx = cur.rows.map((_, i) => i).slice(1), K = MB.sx.calc(cur.rows);
      const val = (i) => { const v = K.value(i, c); return v; }, blank = (i) => { const v = val(i); return v == null || v === ""; };
      idx.sort((a, b) => (blank(a) - blank(b)) || dir * ((x, y) => (typeof x === "number" && typeof y === "number" ? x - y : String(x ?? "").localeCompare(String(y ?? ""), undefined, { numeric: true, sensitivity: "base" })))(val(a), val(b)));
      const rows = [cur.rows[0], ...idx.map((i, k) => cur.rows[i].map((v) => carry(v, k + 1 - i, 0)))], map = new Map([[0, 0], ...idx.map((i, k) => [i, k + 1])]);
      const cells = cur.style?.cells; if (cells) { const o = {}; for (const [k, v] of Object.entries(cells)) { const [r, cc] = k.split(",").map(Number); o[`${map.has(r) ? map.get(r) : r},${cc}`] = v; } cur.style.cells = o; }
      if (cur.style) { const rh = {}; for (const [k, v] of Object.entries(cur.style.rh || {})) rh[map.has(+k) ? map.get(+k) : +k] = v; if (cur.style.rh) cur.style.rh = rh; if (cur.style.hr) cur.style.hr = cur.style.hr.map((r) => (map.has(r) ? map.get(r) : r)); if (cur.style.mg) cur.style.mg = cur.style.mg.filter(([r1]) => r1 < 1 ? true : false); }
      cur.rows = rows;
    });
  }
  function toggleStyleKey(key, val) { const S = styleOf(); S[key] = S[key] === val ? 0 : val; saveStyle(); paintAll(); }
  const PROPS_ALL = ["b", "i", "col", "bg", "al", "w", "nf", "bd"];
  function mergeCells() {
    if (!sel || (sel.r1 === sel.r2 && sel.c1 === sel.c2)) return;
    const S = styleOf(), mg = (S.mg ||= []), b = sel;
    S.mg = mg.filter(([r1, c1, r2, c2]) => r2 < b.r1 || r1 > b.r2 || c2 < b.c1 || c1 > b.c2);
    const cells = []; for (let r = b.r1; r <= b.r2; r++) for (let c = b.c1; c <= b.c2; c++) if ((r !== b.r1 || c !== b.c1) && cell(r, c) !== "") cells.push({ r, c, o: cell(r, c), n: "" });
    if (cells.length) { commit(); note({ cells }); for (const x of cells) setCell(x.r, x.c, ""); typed(); }
    S.mg.push([b.r1, b.c1, b.r2, b.c2]); saveStyle(); paintAll();
  }
  function unmergeCells() { if (!sel) return; const S = styleOf(); S.mg = (S.mg || []).filter(([r1, c1, r2, c2]) => r2 < sel.r1 || r1 > sel.r2 || c2 < sel.c1 || c1 > sel.c2); saveStyle(); paintAll(); }
  // The cells' words, as typed: many at once (paste, fill, replace) are one step of Undo.
  function applyCells(list) {
    const cells = []; for (const x of list) { if (x.r >= MAX_ROWS || x.c >= MAX_COLS || (x.r < cur.rows.length && !rowShown(x.r))) continue; const o = cell(x.r, x.c); if (o !== x.n) cells.push({ r: x.r, c: x.c, o, n: x.n }); }
    if (!cells.length) return 0; commit(); note({ cells });
    for (const x of cells) setCell(x.r, x.c, x.n);
    typed(); paintAll(); return cells.length;
  }
  // A formula copied down or across keeps its shape: cell names without a dollar sign move with it.
  const moveRel = (f, dr, dc) => MB.sx.mapFormula(f, (m, d1, cl, d2, rw, e1, cl2, e2, rw2) => { const mv = (d1, cl, d2, rw) => { let c = MB.sx.colNum(cl), r = parseInt(rw, 10) - 1; if (!d1) c += dc; if (!d2) r += dr; if (c < 0 || r < 0) return null; return d1 + MB.sx.colName(c) + d2 + (r + 1); }; const a = mv(d1, cl, d2, rw); if (a == null) return "#REF!"; if (cl2 == null) return a; const b = mv(e1, cl2, e2, rw2); return b == null ? "#REF!" : a + ":" + b; });
  const swapIn = (v, kind, a, b) => (typeof v === "string" && v.startsWith("=") ? MB.sx.swapRefs(v, kind, a, b) : v);
  const carry = (v, dr, dc) => (typeof v === "string" && v.startsWith("=") ? moveRel(v, dr, dc) : v);
  function fillTo(dir, toR, toC) { // copy the first row (down) or first column (right) of the chosen cells over the rest
    if (!sel) return; const out = [], b = sel;
    if (dir === "down") { const last = Math.max(toR, b.r2); for (let c = b.c1; c <= b.c2; c++) for (let r = b.r1 + 1; r <= last; r++) { const sr = b.r1; out.push({ r, c, n: carry(cell(sr, c), r - sr, 0) }); } }
    else { const last = Math.max(toC, b.c2); for (let r = b.r1; r <= b.r2; r++) for (let c = b.c1 + 1; c <= last; c++) { const sc = b.c1; out.push({ r, c, n: carry(cell(r, sc), 0, c - sc) }); } }
    if (applyCells(out)) { sel = dir === "down" ? { ...b, r2: Math.max(toR, b.r2) } : { ...b, c2: Math.max(toC, b.c2) }; paintSel(); }
  }
  let clip = null; // { text, r, c }: the last copy from this sheet, so formulas can move with their paste
  const tsv = (b) => { const rows = []; for (let r = b.r1; r <= b.r2; r++) { const o = []; for (let c = b.c1; c <= b.c2; c++) o.push(cell(r, c).replace(/\t/g, " ")); rows.push(o.join("\t")); } return rows.join("\n"); };
  document.addEventListener("copy", (e) => { if (!cur || !sel || !okTarget(e)) return; const t = tsv(sel); e.clipboardData.setData("text/plain", t); clip = { text: t, r: sel.r1, c: sel.c1 }; e.preventDefault(); });
  document.addEventListener("cut", (e) => { if (!cur || !sel || !editing || !okTarget(e)) return; e.preventDefault(); const hcs = hiddenC(); for (let r = sel.r1; r <= sel.r2; r++) if (!rowShown(r)) { MB.toast(X.hiddenIn); return; } for (let c = sel.c1; c <= sel.c2; c++) if (hcs.has(c)) { MB.toast(X.hiddenIn); return; } const t = tsv(sel); e.clipboardData.setData("text/plain", t); clip = { text: t, r: sel.r1, c: sel.c1 }; const out = []; for (let r = sel.r1; r <= sel.r2; r++) for (let c = sel.c1; c <= sel.c2; c++) out.push({ r, c, n: "" }); applyCells(out); });
  document.addEventListener("paste", (e) => {
    if (!cur || !anchor || !editing) return;
    const text = e.clipboardData?.getData("text/plain"); if (text == null || text === "") return;
    if (e.target?.id === "sx-in") { if (!/[\t\n]/.test(text.replace(/\n$/, ""))) return; commit(); } // many cells at once come in as cells; one value is typed in the open box
    else if (!okTarget(e)) return;
    e.preventDefault();
    const lines = text.replace(/\r\n?/g, "\n").replace(/\n$/, "").split("\n").map((l) => l.split("\t")), same = clip && clip.text === text.replace(/\r\n?/g, "\n").replace(/\n$/, "");
    const r0 = anchor.r, c0 = anchor.c, out = [];
    for (let r = r0; r < r0 + lines.length && r < cur.rows.length; r++) if (!rowShown(r)) { MB.toast(X.hiddenIn); return; } const hcs = hiddenC(); for (let j = 0; j < Math.max(...lines.map((l) => l.length)); j++) if (hcs.has(c0 + j)) { MB.toast(X.hiddenIn); return; } // a hidden row would silently swallow a line
    lines.forEach((row, i) => row.forEach((v, j) => out.push({ r: r0 + i, c: c0 + j, n: same ? carry(v, r0 - clip.r, c0 - clip.c) : v.slice(0, MAX_CELL) })));
    if (applyCells(out)) { sel = { r1: r0, c1: c0, r2: r0 + lines.length - 1, c2: c0 + Math.max(...lines.map((l) => l.length)) - 1 }; paintSel(); status(X.pasted); }
  });
  function okTarget(e) { const t = e.target; if (t.closest?.("input, textarea, [contenteditable]")) return false; return document.activeElement === document.body || !!$("sx-wrap")?.contains(document.activeElement) || t === document.body; }
  // The Sum, Average and Count of the chosen cells (numbers only), shown at the bottom.
  function statsText() {
    if (!sel || !calcK || (sel.r1 === sel.r2 && sel.c1 === sel.c2)) return "";
    let n = 0, sum = 0, cnt = 0; for (let r = sel.r1; r <= sel.r2; r++) for (let c = sel.c1; c <= sel.c2; c++) { const v = calcK.value(r, c); if (v != null && v !== "") cnt++; if (typeof v === "number") { n++; sum += v; } }
    if (!cnt) return ""; const f = (x) => (Math.round(x * 1e6) / 1e6).toLocaleString();
    return n ? `${tr("sum")} ${f(sum)} · ${tr("avg")} ${f(sum / n)} · ${tr("count")} ${cnt}` : `${tr("count")} ${cnt}`;
  }
  // The formula bar: the words of the chosen cell, as typed. Typing here changes that cell.
  function paintFxBar() {
    const bar = $("sx-fbar"); if (!bar) return;
    const nm = $("sx-fn"), inp = $("sx-fx"); if (!nm || !inp) return;
    nm.textContent = anchor ? addr(anchor.r, anchor.c) : ""; inp.disabled = !editing || !anchor;
    if (document.activeElement !== inp) inp.value = anchor ? cell(anchor.r, anchor.c) : "";
  }
  document.addEventListener("keydown", (e) => {
    if (e.target?.id !== "sx-fx" || !cur) return;
    if (e.key === "Enter" && anchor && editing) { e.preventDefault(); const v = e.target.value, { r, c } = anchor; commitValue(r, c, v); e.target.blur(); }
    else if (e.key === "Escape") { e.preventDefault(); e.target.value = anchor ? cell(anchor.r, anchor.c) : ""; e.target.blur(); }
  });
  document.addEventListener("focusin", (e) => { if (e.target?.id === "sx-fx" && editing?.cell) commit(); });
  function commitValue(r, c, v) { const was = cell(r, c); if (v === was) return; applyCells([{ r, c, n: v }]); }
  // Find and replace
  function replaceDialog() {
    const body = `<div class="sx-rep"><label class="mb-sub" for="sx-rf">${esc(X.findWhat)}</label><input id="sx-rf" class="k-field" type="text" autocomplete="off"><label class="mb-sub" for="sx-rw">${esc(X.replaceWith)}</label><input id="sx-rw" class="k-field" type="text" autocomplete="off"></div>`;
    MB.dialog({ title: X.replace, body, actions: [{ label: X.cancel }, { label: X.replaceAll, kind: "primary", onClick: (el) => {
      const f = el.querySelector("#sx-rf").value, w = el.querySelector("#sx-rw").value; if (!f) return false;
      const re = new RegExp(f.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), "gi"), out = [];
      cur.rows.forEach((row, r) => row.forEach((v, c) => { if (typeof v === "string" && v && !(v.startsWith("=")) && re.test(v)) { re.lastIndex = 0; out.push({ r, c, n: v.replace(re, () => w) }); } re.lastIndex = 0; }));
      const n = applyCells(out); MB.toast(fill(MB.t ? MB.t(X.replaced) : X.replaced, { n }));
    } }] });
  }
  function filterDialog() {
    if (!anchor) return; const c = anchor.c, vals = [...new Set(cur.rows.slice(1).map((r) => String(r[c] ?? "")))].slice(0, 200), on = view.filter && view.filter.c === c ? view.filter.ok : null;
    const body = `<p class="mb-sub">${esc(X.tooLong)}</p><div class="sx-flist">${vals.map((v, i) => `<label class="sx-fi"><input type="checkbox" data-v="${i}" ${!on || on.has(v) ? "checked" : ""}> <span>${esc(v === "" ? "—" : v)}</span></label>`).join("")}</div>`;
    MB.dialog({ title: X.filter, body, actions: [{ label: X.cancel }, { label: X.apply, kind: "primary", onClick: (el) => { const ok = new Set(); el.querySelectorAll("[data-v]").forEach((x) => { if (x.checked) ok.add(vals[+x.dataset.v]); }); view.filter = ok.size === vals.length ? null : { c, ok }; paintAll(); } }] });
  }

  // ---- the bar's menus ---------------------------------------------------------------------------------------------------
  function colorMenu(btn, prop, list, noneKey) {
    const items = list.map(([k, hex]) => ({ html: `${sw(hex)}<span class="k-ml">${esc(X[k])}</span>`, onClick: () => setStyle({ [prop]: hex }) }));
    items.push("-", { label: X[noneKey], onClick: () => setStyle({ [prop]: null }) });
    MB.menu(btn, items, { label: prop === "col" ? X.textColor : X.fillColor });
  }
  function alignMenu(btn) { const cur0 = sel ? cst(sel.r1, sel.c1)?.al : null; MB.menu(btn, [["l", "alLeft"], ["c", "alCenter"], ["r", "alRight"]].map(([v, k]) => ({ label: X[k], checked: cur0 === v, onClick: () => setStyle({ al: cur0 === v ? null : v }) })), { label: X.align }); }
  function formatMenu(btn) { const cur0 = (sel && cst(sel.r1, sel.c1)?.nf) || ""; MB.menu(btn, [["", "fmtPlain"], ["num", "fmtNum"], ["cur", "fmtCur"], ["pct", "fmtPct"], ["date", "fmtDate"]].map(([v, k]) => ({ label: X[k], checked: cur0 === v, onClick: () => setStyle({ nf: v || null }) })), { label: X.format }); }
  function moreMenu(btn) {
    const S = cur.style || {}, one = sel && sel.r1 === sel.r2, oneC = sel && sel.c1 === sel.c2, many = sel && !(one && oneC), hid = (S.hr?.length || 0) + (S.hc?.length || 0);
    const merged = sel && (S.mg || []).some(([r1, c1, r2, c2]) => !(r2 < sel.r1 || r1 > sel.r2 || c2 < sel.c1 || c1 > sel.c2));
    const on = !!editing && !!sel, nz = (k, fn, o = {}) => ({ label: X[k], onClick: fn, disabled: !on, ...o });
    const items = [
      nz("insRowAbove", () => insertRow(sel.r1)), nz("insRowBelow", () => insertRow(sel.r2 + 1)), nz("insColLeft", () => insertCol(sel.c1)), nz("insColRight", () => insertCol(sel.c2 + 1)),
      nz("delRows", deleteRows), nz("delCols", deleteCols), "-",
      { label: X.moveRowUp, disabled: !on || !one, onClick: () => moveRow(-1) }, { label: X.moveRowDown, disabled: !on || !one, onClick: () => moveRow(1) }, { label: X.moveColLeft, disabled: !on || !oneC && sel?.c1 !== sel?.c2, onClick: () => moveCol(-1) }, { label: X.moveColRight, disabled: !on || sel?.c1 !== sel?.c2, onClick: () => moveCol(1) }, "-",
      { label: S.fr ? X.unfreezeRow : X.freezeRow, disabled: !editing, onClick: () => toggleStyleKey("fr", 1) }, { label: S.fc ? X.unfreezeCol : X.freezeCol, disabled: !editing, onClick: () => toggleStyleKey("fc", 1) },
      nz("hideRows", () => { const S2 = styleOf(); const set = new Set(S2.hr || []); for (let r = sel.r1; r <= sel.r2; r++) set.add(r); S2.hr = [...set]; saveStyle(); paintAll(); }), nz("hideCols", () => { const S2 = styleOf(); const set = new Set(S2.hc || []); for (let c = sel.c1; c <= sel.c2; c++) set.add(c); S2.hc = [...set]; saveStyle(); paintAll(); }),
      { label: X.showHidden, disabled: !editing || !hid, onClick: () => { const S2 = styleOf(); delete S2.hr; delete S2.hc; saveStyle(); paintAll(); } }, "-",
      nz("sortAZ", () => sortRows(1)), nz("sortZA", () => sortRows(-1)), { label: view.filter ? X.clearFilter : X.filter, disabled: !anchor, onClick: () => { if (view.filter) { view.filter = null; paintAll(); } else filterDialog(); } }, "-",
      { label: merged ? X.unmerge : X.merge, disabled: !on || (!merged && !many), onClick: merged ? unmergeCells : mergeCells },
      { label: allHave("bd") ? X.noBorders : X.borders, disabled: !on, onClick: () => setStyle({ bd: allHave("bd") ? null : 1 }) },
      { label: X.wrap, disabled: !on, checked: allHave("w") && !!sel, onClick: () => setStyle({ w: allHave("w") ? null : 1 }) },
      nz("clearFmt", () => setStyle(Object.fromEntries(PROPS_ALL.map((k) => [k, null])))), "-",
      { label: X.fillDown, disabled: !on || sel.r1 === sel.r2, onClick: () => fillTo("down", sel.r2, 0) }, { label: X.fillRight, disabled: !on || sel.c1 === sel.c2, onClick: () => fillTo("right", 0, sel.c2) }, { label: X.replace, disabled: !editing, onClick: replaceDialog },
    ];
    MB.menu(btn, items, { label: X.more });
  }

  // ---- selecting and typing --------------------------------------------------------------------
  function select(r, c, extend) {
    if (extend && anchor) sel = { r1: Math.min(anchor.r, r), c1: Math.min(anchor.c, c), r2: Math.max(anchor.r, r), c2: Math.max(anchor.c, c) };
    else { anchor = { r, c }; sel = { r1: r, c1: c, r2: r, c2: c }; }
    paintSel();
  }
  function startCell(r, c, quiet) {
    const td = document.querySelector(`#sx-body td[data-r="${r}"][data-c="${c}"]`); if (!td || !editing) return;
    editing.cell = { r, c }; editing.text = null;
    td.classList.add("sx-editing");
    const held = td.textContent; // the cell keeps its own width while the box floats over it
    td.innerHTML = `<span class="sx-hold">${esc(held)}</span><input class="sx-in" id="sx-in" type="text" value="${esc(cell(r, c))}" aria-label="${esc(addr(r, c))}" autocomplete="off" spellcheck="true" maxlength="4000">`;
    const inp = $("sx-in"); inp.focus({ preventScroll: true }); if (!quiet) inp.select();
    inp.addEventListener("keydown", (e) => {
      if (e.key === "Enter") { e.preventDefault(); commit(); move(e.shiftKey ? -1 : 1, 0); }
      else if (e.key === "Tab") { e.preventDefault(); commit(); move(0, e.shiftKey ? -1 : 1); }
      else if (e.key === "Escape") { e.preventDefault(); cancelCell(); }
    });
    inp.addEventListener("input", () => { if (editing) editing.text = inp.value; const fx = $("sx-fx"); if (fx) fx.value = inp.value; });
    inp.addEventListener("blur", () => { if (!redrawing && editing?.cell?.r === r && editing.cell.c === c) commit(); });
  }
  function cancelCell() {
    if (!editing?.cell) return;
    const { r, c } = editing.cell; editing.cell = null;
    const td = document.querySelector(`#sx-body td[data-r="${r}"][data-c="${c}"]`); if (td) { td.classList.remove("sx-editing"); td.textContent = cell(r, c); }
  }
  function commit() {
    const e = editing?.cell; if (!e) return;
    const inp = $("sx-in"); if (!inp) { editing.cell = null; return; }
    const { r, c } = e, v = inp.value; editing.cell = null;
    const td = inp.closest("td"); td.classList.remove("sx-editing"); td.textContent = disp(r, c) === "" && v !== "" ? v : (v.startsWith("=") ? v : formatted(v, cst(r, c)?.nf));
    if (v === cell(r, c)) { td.textContent = disp(r, c); return; }
    while (cur.rows.length <= r) cur.rows.push(Array(width()).fill(""));
    note({ cells: [{ r, c, o: cell(r, c), n: v }] });
    rec(editing, r, c, cell(r, c), v);
    cur.rows[r][c] = v;
    const i = markAt(r, c); if (i >= 0) { cur.marks.splice(i, 1); td.classList.remove("sx-chg"); td.removeAttribute("title"); paintBar(); } // typing over a change answers it
    refreshFormulas();
    typed();
  }
  // after a cell changes, every formula cell is read again
  function refreshFormulas() {
    calcK = MB.sx.calc(cur.rows);
    document.querySelectorAll("#sx-body td").forEach((td) => { if (td.classList.contains("sx-editing")) return; const r = +td.dataset.r, c = +td.dataset.c; const isF = calcK.isFormula(r, c); td.classList.toggle("sx-fx", isF); const t = disp(r, c); if (td.textContent !== t) td.textContent = t; });
    paintFoot(); paintFxBar();
  }
  function move(dr, dc) {
    if (!anchor) return;
    const r = Math.max(0, Math.min(cur.rows.length - 1, anchor.r + dr)), c = Math.max(0, Math.min(width() - 1, anchor.c + dc));
    select(r, c, false);
    if (editing) startCell(r, c);
    document.querySelector(`#sx-body td[data-r="${r}"][data-c="${c}"]`)?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  function startEdit() {
    if (!cur) return;
    editing = { id: cur.id, base: cur.version, session: `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`, timer: 0, dirty: false, cell: null, edits: {} };
    const wasSorted = sortCol >= 0; sortCol = -1; // typing happens in the order of the file
    const kept = stashed(cur.id); // words kept from before (the network dropped, the app was closed): Edit opens with them, never over them
    if (kept?.rows) {
      if (kept.base !== cur.version && kept.edits && !kept.struct) { const m = reconcile(kept, cur.rows); cur.rows = m.rows; Object.assign(editing, { base: cur.version, session: kept.session, dirty: true, edits: Object.fromEntries(Object.entries(kept.edits).filter(([, e]) => !m.skipped.includes(e))) }); told(m.skipped, cur.id); }
      else { cur.rows = kept.rows; Object.assign(editing, { base: kept.base, session: kept.session, dirty: true, edits: kept.edits || {} }); }
      paintAll(); status(T.keptWords); editing.timer = setTimeout(save, 600);
    } else if (wasSorted) paintAll();
    if (!sel && cur.rows.length) select(0, 0, false);
    paintTools();
    if (anchor) startCell(anchor.r, anchor.c);
  }
  function addRow() { if (cur.rows.length >= MAX_ROWS) return; commit(); note({ t: "row" }); cur.rows.push(Array(Math.max(width(), 1)).fill("")); paintAll(); select(cur.rows.length - 1, 0, false); startCell(cur.rows.length - 1, 0); }
  function addCol() { if (width() >= MAX_COLS) return; commit(); note({ t: "col" }); const w = width(); if (!cur.rows.length) cur.rows.push([""]); else cur.rows.forEach((r) => { while (r.length <= w) r.push(""); }); paintAll(); select(anchor?.r ?? 0, w, false); startCell(anchor?.r ?? 0, w); typed(); }

  // ---- saving: the server never refuses typing. If the Bot changed cells meanwhile it carries them into yours and says so.
  function typed() {
    if (!editing) return;
    editing.dirty = true;
    stash(editing.id, { id: editing.id, rows: cur.rows, base: editing.base, session: editing.session, edits: editing.edits, struct: !!editing.struct });
    status(T.saving); finder?.refresh(); clearTimeout(editing.timer); editing.timer = setTimeout(save, 900);
  }
  async function save(final) {
    const ed = editing; if (!ed) return true;
    clearTimeout(ed.timer);
    if (!ed.dirty) return true;
    const sent = JSON.stringify(cur.rows);
    try {
      const r = await MB.api("POST", `/api/artifacts/${ed.id}/sheet/save`, { rows: cur.rows, base: ed.base, session: ed.session });
      if (editing !== ed) { if (JSON.stringify(stashed(ed.id)?.rows) === sent) stash(ed.id, null); else flush(ed.id); return true; }
      cur.version = r.version; cur.marks = r.marks || [];
      if (JSON.stringify(cur.rows) === sent) { ed.base = r.version; ed.dirty = false; ed.edits = {}; ed.struct = false; stash(ed.id, null); if (r.merged) { cur.rows = r.rows; ed.hist = []; ed.hi = 0; paintAll(); } else paintBar(); }
      else { if (!r.merged) ed.base = r.version; ed.dirty = true; ed.timer = setTimeout(save, 600); }
      status(r.merged ? T.merged + (r.skipped ? " " + fill(T.skipped, { n: r.skipped }) : "") : T.saved);
      return true;
    } catch (e) {
      if (editing !== ed) return false;
      if (e?.status >= 400 && e.status < 500 && e.status !== 408 && e.status !== 429) { status(`${T.cannotSave} ${e.status === 413 ? T.tooBig : e.message}`); return false; } // the server said no: trying again would not change that. The words stay kept.
      status(T.notSaved); if (!final) ed.timer = setTimeout(save, 4000); return false;
    }
  }
  async function finishEdit() {
    if (!editing) return;
    commit();
    if (!(await save(true))) return;
    editing = null;
    paintAll();
    redraw();
  }

  // ---- changes waiting for Keep or Put back --------------------------------------------------------
  function paintBar() {
    $("sx-bar")?.remove();
    if (!cur?.marks.length) return;
    const open = listOpen;
    const bar = document.createElement("div"); bar.id = "sx-bar"; bar.className = "dx-bar sx-bar"; bar.setAttribute("role", "group");
    bar.innerHTML = `<div class="dx-barrow"><span class="dx-bl">${esc(fill(cur.marks.length === 1 ? T.changesOne : T.changesMany, { n: cur.marks.length, bot: botName(cur.botId) }))}</span><button type="button" class="k-btn" data-sx="toggle" aria-expanded="${open}">${esc(open ? T.hide : T.show)}</button>
      <button type="button" class="k-btn" data-sx="putback" data-n="${cur.marks.length}">${esc(T.putBackAll)}</button><button type="button" class="k-btn primary" data-sx="keep" data-n="${cur.marks.length}">${esc(T.keepAll)}</button></div>
      <ol class="dx-list" id="sx-list"${open ? "" : " hidden"}>${cur.marks.map((m, i) => `<li><div class="dx-was"><b>${esc(m.cell)}</b> <b>${esc(T.was)}</b> <del>${esc(m.old || "—")}</del></div><div class="dx-now"><b>${esc(T.now)}</b> <ins>${esc(m.new || "—")}</ins></div>
        <div class="dx-li"><button type="button" class="k-btn" data-sx="putback" data-i="${i}">${esc(T.putBack)}</button><button type="button" class="k-btn" data-sx="keep" data-i="${i}">${esc(T.keep)}</button></div></li>`).join("")}</ol>`;
    $("sx-foot")?.appendChild(bar);
  }
  async function act(kind, i, n) {
    if (!cur) return;
    const m = i == null ? null : cur.marks[i];
    try { await MB.api("POST", `/api/artifacts/${cur.id}/sheet/${kind}`, i == null ? { count: n } : { index: i, cell: m?.cell, new: m?.new }); } catch (e) { MB.toast(e?.message || T.failed, { kind: "error" }); }
    redraw();
  }

  // ---- Ask the Bot: the request box ------------------------------------------------------------------
  let askOpen = false;
  function paintAsk() {
    const old = $("sx-in2"), hadFocus = !!old && document.activeElement === old, had = old?.value || ""; // words already typed in the request box survive a redraw
    $("sx-ask")?.remove();
    if (!cur || !(askOpen && sel) && !wait) return;
    const host = document.createElement("div"); host.id = "sx-ask"; host.className = "sx-ask";
    host.innerHTML = `${wait ? `<div class="dx-wait" id="sx-wait"><span>${esc(fill(T.working, { bot: botName(wait.botId) }))}</span><button type="button" class="k-btn" data-sx="stop">${esc(T.stop)}</button></div>` : ""}
      ${askOpen && sel ? `<div class="sx-askhead"><span>${esc(fill(T.to, { bot: botName(cur.botId) }))}</span><span class="sx-chip">${esc(fill(T.cells, { range: range() }))}</span><button type="button" class="k-btn" data-sx="clear" aria-label="${esc(T.clear)}">&times;</button></div>
      <div class="dx-row"><textarea id="sx-in2" class="k-field" data-mic rows="3" maxlength="2000" placeholder="${esc(T.ph)}" aria-label="${esc(T.ph)}"></textarea><button type="button" class="k-btn primary" data-sx="send">${esc(T.send)}</button></div>` : ""}`;
    document.body.appendChild(host);
    if (had && $("sx-in2")) { $("sx-in2").value = had; if (hadFocus) { $("sx-in2").focus({ preventScroll: true }); $("sx-in2").setSelectionRange(had.length, had.length); } }
    if (askOpen && sel && !wait && !had) $("sx-in2")?.focus({ preventScroll: true });
  }
  function stopWait() { if (wait) clearTimeout(wait.timer); wait = null; paintAsk(); }
  async function send() {
    const ta = $("sx-in2"), text = ta?.value.trim();
    if (!sel) { MB.toast(T.selectFirst); return; }
    if ((sel.r2 - sel.r1 + 1) * (sel.c2 - sel.c1 + 1) > MAX_ASK) { MB.toast(T.tooMany); return; }
    if (!text) { ta?.focus(); return; }
    try {
      await MB.api("POST", `/api/artifacts/${cur.id}/sheet/change`, { range: range(), instruction: text });
      askOpen = false;
      wait = { id: cur.id, botId: cur.botId, since: cur.version, seen: !!MB.bot?.(cur.botId)?.working, timer: setTimeout(stopWait, 180000) };
      paintAsk();
    } catch (e) { MB.toast(e?.message || T.failed, { kind: "error" }); }
  }

  // ---- clicks and keys -------------------------------------------------------------------------------
  let dragging = false;
  document.addEventListener("pointerdown", (e) => {
    const td = e.target.closest?.("#sx-body td"); if (!td || !cur) return;
    const r = +td.dataset.r, c = +td.dataset.c;
    if (e.target.closest(".sx-in")) return;
    if (editing) { commit(); if (e.shiftKey && anchor) { select(r, c, true); return; } select(r, c, false); startCell(r, c); return; }
    if (sortCol >= 0) { sortCol = -1; paintAll(); } // a range means the file's rows, so the sort goes first
    select(r, c, e.shiftKey);
    $("sx-wrap")?.focus({ preventScroll: true }); // the arrow keys work after a press, wherever the focus was
    dragging = e.pointerType === "mouse" && !e.shiftKey;
  });
  // A press on a cell must not move the focus (to the page) after the cell's box has taken it, or the box closes at once.
  document.addEventListener("mousedown", (e) => { if (e.target.closest?.("#sx-body td") && !e.target.closest(".sx-in")) e.preventDefault(); });
  document.addEventListener("pointerover", (e) => { if (!dragging) return; const td = e.target.closest?.("#sx-body td"); if (td) { sel = { r1: Math.min(anchor.r, +td.dataset.r), c1: Math.min(anchor.c, +td.dataset.c), r2: Math.max(anchor.r, +td.dataset.r), c2: Math.max(anchor.c, +td.dataset.c) }; paintSel(); } });
  document.addEventListener("pointerup", () => { dragging = false; });
  document.addEventListener("dblclick", (e) => { const td = e.target.closest?.("#sx-body td"); if (td && cur && !editing) { startEdit(); startCell(+td.dataset.r, +td.dataset.c); } });
  document.addEventListener("keydown", (e) => {
    if (!cur || !$("sx-wrap") || e.target.closest?.("input, textarea, [contenteditable]")) return;
    if (document.activeElement !== document.body && !$("sx-wrap").contains(document.activeElement)) return; // not while a button, menu or the chat has the keys
    const k = e.key;
    if (k === "ArrowDown" || k === "ArrowUp" || k === "ArrowLeft" || k === "ArrowRight") {
      e.preventDefault();
      const dr = k === "ArrowDown" ? 1 : k === "ArrowUp" ? -1 : 0, dc = k === "ArrowRight" ? 1 : k === "ArrowLeft" ? -1 : 0;
      if (e.shiftKey && anchor && sel) { const r = Math.max(0, Math.min(cur.rows.length - 1, (dr > 0 ? sel.r2 : dr < 0 ? sel.r1 : sel.r2) + dr)), c = Math.max(0, Math.min(width() - 1, (dc > 0 ? sel.c2 : dc < 0 ? sel.c1 : sel.c2) + dc)); select(r, c, true); }
      else move(dr, dc);
    } else if ((k === "Enter" || k === "F2") && editing && anchor) { e.preventDefault(); startCell(anchor.r, anchor.c); }
    else if (k.length === 1 && editing && anchor && !e.ctrlKey && !e.metaKey && !e.altKey) { startCell(anchor.r, anchor.c, true); const i = $("sx-in"); if (i) i.value = ""; }
    else if ((k === "Delete" || k === "Backspace") && editing && sel) { e.preventDefault(); const gone = []; for (let r = sel.r1; r <= sel.r2; r++) for (let c = sel.c1; c <= sel.c2; c++) if (rowShown(r) && cell(r, c) !== "") { gone.push({ r, c, o: cell(r, c), n: "" }); rec(editing, r, c, cell(r, c), ""); cur.rows[r][c] = ""; const i = markAt(r, c); if (i >= 0) cur.marks.splice(i, 1); } if (gone.length) note({ cells: gone }); typed(); paintAll(); }
    else if (k === "Escape" && sel) { sel = null; anchor = null; askOpen = false; paintSel(); }
  });
  document.addEventListener("keydown", (e) => { // Ctrl or Cmd: Z undo, Shift+Z or Y redo, F find (not while a cell or the Find box has the keys)
    if (!cur || !$("sx-wrap") || !(e.ctrlKey || e.metaKey) || e.altKey) return;
    const t = e.target, cellIn = t.id === "sx-in";
    if (!cellIn && t.closest?.("input, textarea, [contenteditable]")) return; // another box keeps its own keys
    const k = e.key.toLowerCase();
    if (k === "f") { e.preventDefault(); commit(); finder?.open(); return; }
    if (!editing || (k !== "z" && k !== "y")) return;
    if (cellIn && t.value !== t.defaultValue) return; // words typed in the open cell: the box's own undo
    e.preventDefault(); step(k === "y" ? false : !e.shiftKey ? true : false);
  });
  document.addEventListener("mousedown", (e) => { if (e.target.closest?.("#sx-tools [data-sx=undo], #sx-tools [data-sx=redo]")) e.preventDefault(); });
  document.addEventListener("click", (e) => {
    const h = e.target.closest?.("[data-sx-col],[data-sx-row]");
    if (h && cur) {
      if (h.dataset.sxCol != null && !editing && !askOpen) { const c = +h.dataset.sxCol; if (sortCol === c && sortDir < 0) sortCol = -1; else { sortDir = sortCol === c ? -1 : 1; sortCol = c; } sel = null; anchor = null; paintAll(); clearPinned(c); return; }
      if (h.dataset.sxCol != null) { const c = +h.dataset.sxCol; anchor = { r: 0, c }; sel = { r1: 0, c1: c, r2: Math.max(0, cur.rows.length - 1), c2: c }; }
      else { const r = +h.dataset.sxRow; anchor = { r, c: 0 }; sel = { r1: r, c1: 0, r2: r, c2: Math.max(0, width() - 1) }; }
      paintSel(); return;
    }
    const b = e.target.closest?.("[data-sx]"); if (!b || b.tagName === "A") return;
    const k = b.dataset.sx, i = b.dataset.i == null ? null : +b.dataset.i;
    if (k === "edit") startEdit(); else if (k === "done") finishEdit(); else if (k === "addrow") addRow(); else if (k === "addcol") addCol(); else if (k === "bold") setStyle({ b: allHave("b") ? null : 1 }); else if (k === "italic") setStyle({ i: allHave("i") ? null : 1 }); else if (k === "wrap") setStyle({ w: allHave("w") ? null : 1 }); else if (k === "tcol") colorMenu(b, "col", COLORS, "cNone"); else if (k === "fcol") colorMenu(b, "bg", FILLS, "cNone"); else if (k === "align") alignMenu(b); else if (k === "nfmt") formatMenu(b); else if (k === "more") moreMenu(b);
    else if (k === "undo") step(true); else if (k === "redo") step(false); else if (k === "find") (finder?.isOpen() ? finder.close() : finder?.open());
    else if (k === "keep") act("keep", i, +b.dataset.n); else if (k === "putback") act("putback", i, +b.dataset.n);
    else if (k === "ask") { if ((sel.r2 - sel.r1 + 1) * (sel.c2 - sel.c1 + 1) > MAX_ASK) MB.toast(T.tooMany); else { askOpen = true; paintAsk(); } }
    else if (k === "clear") { sel = null; anchor = null; askOpen = false; paintSel(); }
    else if (k === "send") send(); else if (k === "stop") stopWait(); else if (k === "useclash") useClash(); else if (k === "dropclash") dropClash();
    else if (k === "toggle") { const l = $("sx-list"), o = l.hidden; l.hidden = !o; listOpen = o; b.textContent = o ? T.hide : T.show; b.setAttribute("aria-expanded", String(o)); }
  });
  window.addEventListener("online", () => { if (editing?.dirty) save(); else flush(); });
  window.addEventListener("pagehide", () => { if (editing?.cell) commit(); });
  window.addEventListener("beforeunload", (e) => { if (editing?.cell) commit(); if (editing?.dirty || keptIds().length) { e.preventDefault(); e.returnValue = ""; } });
  window.addEventListener("hashchange", () => { if (editing) { commit(); editing = null; } askOpen = false; sel = null; $("sx-ask")?.remove(); flush(); });
  // A second screen: when this one comes back into view, a newer version of the open sheet is drawn.
  let freshAt = 0;
  async function freshen() {
    if (document.visibilityState === "hidden" || editing || !cur || !$("sx-wrap") || Date.now() - freshAt < 1500) return;
    freshAt = Date.now();
    try { const s = await MB.api("GET", `/api/artifacts/${cur.id}/sheet`); if (s.version > cur.version) { MB.toast(T.updated); redraw(); } } catch { /* offline: nothing to refresh */ }
  }
  document.addEventListener("visibilitychange", freshen);
  window.addEventListener("focus", freshen);
  flush();
  MB.sheets = Object.assign(MB.sheets || {}, { rows: () => cur?.rows || null, id: () => cur?.id || null }); // read-only door for the Chart view (data.js)
})();
