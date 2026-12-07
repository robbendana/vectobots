// Shared bits for the Doc and Sheet editors: one icon set, one icon button, and the name shown on long-press (phone) or hover (laptop).
// Original line icons, drawn here. docs.js, sheets.js and data.js use MB.ed.btn(...). The editors and Boards need this file: keep it with them.
(() => {
  "use strict";
  const P = {
    undo: '<path d="M9 14L4 9l5-5"/><path d="M4 9h10a6 6 0 010 12h-3"/>',
    redo: '<path d="M15 14l5-5-5-5"/><path d="M20 9H10a6 6 0 000 12h3"/>',
    bold: '<path d="M7 4.5h6a3.5 3.5 0 010 7H7z"/><path d="M7 11.5h7a3.5 3.5 0 010 8H7z"/>',
    italic: '<path d="M9.5 4.5h6"/><path d="M8.5 19.5h6"/><path d="M13.5 4.5l-3 15"/>',
    heading: '<path d="M6 4.5v15"/><path d="M18 4.5v15"/><path d="M6 12h12"/>',
    ul: '<path d="M9 6h11"/><path d="M9 12h11"/><path d="M9 18h11"/><path d="M4.5 6h.01"/><path d="M4.5 12h.01"/><path d="M4.5 18h.01"/>',
    ol: '<path d="M10 6h10"/><path d="M10 12h10"/><path d="M10 18h10"/><path d="M4 5l1.5-1v5"/><path d="M4 14.5c.3-.9 2.8-1 2.8.4 0 1-2.8 1.8-2.8 3.1h3"/>',
    link: '<path d="M10 14a4 4 0 005.7 0l3-3a4 4 0 00-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 00-5.7 0l-3 3a4 4 0 005.7 5.7l1-1"/>',
    find: '<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l5 5"/>',
    code: '<path d="M8 8l-4 4 4 4"/><path d="M16 8l4 4-4 4"/><path d="M13.5 5.5l-3 13"/>',
    download: '<path d="M12 4v11"/><path d="M7.5 11L12 15.5 16.5 11"/><path d="M5 19.5h14"/>',
    check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
    pencil: '<path d="M4 20l1-4L16.5 4.5a2.1 2.1 0 013 3L8 19z"/><path d="M14.5 6.5l3 3"/>',
    ask: '<path d="M5 5h14a1 1 0 011 1v9a1 1 0 01-1 1h-7l-4.5 3.5V16H5a1 1 0 01-1-1V6a1 1 0 011-1z"/>',
    rowplus: '<path d="M4 7h16"/><path d="M4 12h9"/><path d="M4 17h9"/><path d="M18 14v6"/><path d="M15 17h6"/>',
    colplus: '<path d="M7 4v16"/><path d="M12 4v9"/><path d="M17 4v9"/><path d="M14.5 18h6"/><path d="M17.5 15v6"/>',
    chart: '<path d="M5 20V10"/><path d="M12 20V4"/><path d="M19 20v-7"/>',
    close: '<path d="M6 6l12 12"/><path d="M18 6L6 18"/>',
    up: '<path d="M6 14l6-6 6 6"/>',
    down: '<path d="M6 10l6 6 6-6"/>',
    strike: '<path d="M4.5 12h15"/><path d="M16.5 7.5C16 5.8 14.3 4.8 12 4.8c-2.4 0-4 1.2-4 3 0 1.6 1.2 2.4 4 3.2"/><path d="M8 16.2c.4 1.7 2 3 4.3 3 2.5 0 4.2-1.2 4.2-3.1"/>',
    checklist: '<rect x="3.5" y="4.5" width="5" height="5" rx="1"/><path d="M4.8 7l1.2 1.2 2-2.4"/><path d="M12 7h8"/><rect x="3.5" y="14.5" width="5" height="5" rx="1"/><path d="M12 17h8"/>',
    quote: '<path d="M6 6.5v11"/><path d="M10.5 8h9"/><path d="M10.5 12h9"/><path d="M10.5 16h6"/>',
    codeblock: '<rect x="3.5" y="5" width="17" height="14" rx="2"/><path d="M9.5 10l-2 2 2 2"/><path d="M14.5 10l2 2-2 2"/>',
    hr: '<path d="M4 12h16"/><path d="M7 6.5h4"/><path d="M13 6.5h4"/><path d="M7 17.5h4"/><path d="M13 17.5h4"/>',
    table: '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M4 10h16"/><path d="M4 14.5h16"/><path d="M10 5v14"/>',
    outline: '<path d="M4 6h16"/><path d="M8 11.5h12"/><path d="M12 17h8"/>',
    focus: '<path d="M4 9V4h5"/><path d="M20 9V4h-5"/><path d="M4 15v5h5"/><path d="M20 15v5h-5"/>',
    print: '<path d="M7 9V4h10v5"/><rect x="4" y="9" width="16" height="8" rx="2"/><path d="M7 14h10v6H7z"/>',
    more: '<path d="M5 12h.01" stroke-width="3"/><path d="M12 12h.01" stroke-width="3"/><path d="M19 12h.01" stroke-width="3"/>',
    textcolor: '<path d="M7 17l5-12 5 12"/><path d="M8.8 13h6.4"/><path d="M5 20.5h14" stroke-width="2.6"/>',
    fillcolor: '<path d="M5 12l6-6 7 7-6 6z"/><path d="M11 6L9 4"/><path d="M19 15.5s1.5 2 1.5 3a1.5 1.5 0 01-3 0c0-1 1.5-3 1.5-3z"/>',
    align: '<path d="M4 6h16"/><path d="M4 11h10"/><path d="M4 16h16"/><path d="M4 21h10"/>',
    wrap: '<path d="M4 6h16"/><path d="M4 12h12a3 3 0 010 6h-4"/><path d="M14 15.5l-2.5 2.5 2.5 2.5"/><path d="M4 18h4"/>',
    numfmt: '<path d="M5 8l2-1.5v10"/><path d="M10.5 8.5c1-1.8 4.5-1.8 4.5.3 0 2-4.5 3.5-4.5 6.7H15.5"/><path d="M18 17.5h.01" stroke-width="3"/>',
    sigma: '<path d="M17.5 5h-11l6 7-6 7h11"/>',
    filter: '<path d="M4 5.5h16l-6 7v5.5l-4 2v-7.5z"/>',
    sort: '<path d="M8 5v14"/><path d="M4.5 15.5L8 19l3.5-3.5"/><path d="M16 19V5"/><path d="M12.5 8.5L16 5l3.5 3.5"/>',
    freeze: '<rect x="4" y="5" width="16" height="14" rx="2"/><path d="M4 10h16" stroke-width="2.8"/><path d="M10 10v9"/>',
    rowminus: '<path d="M4 7h16"/><path d="M4 12h9"/><path d="M4 17h9"/><path d="M15 17h6"/>',
    colminus: '<path d="M7 4v16"/><path d="M12 4v9"/><path d="M17 4v9"/><path d="M14.5 18h6"/>',
    grid: '<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/>',
    design: '<rect x="4" y="5" width="16" height="11" rx="2"/><path d="M9 20h6"/><path d="M12 16v4"/>',
    flow: '<rect x="9" y="3.5" width="6" height="4.5" rx="1"/><rect x="3.5" y="16" width="6" height="4.5" rx="1"/><rect x="14.5" y="16" width="6" height="4.5" rx="1"/><path d="M12 8v4M6.5 16v-4h11v4"/>',
  };
  const icon = (k) => `<svg class="i" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${P[k] || ""}</svg>`;
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));
  // An icon button. attrs: extra attributes as a string, e.g. 'data-dx="undo"'. The name is the title (laptop hover), the aria-label, and the long-press note (phone).
  const btn = (key, name, attrs = "", cls = "") => `<button type="button" class="k-ibtn ed-b ${cls}" ${attrs} title="${esc(name)}" aria-label="${esc(name)}" data-tip="${esc(name)}">${icon(key)}</button>`;
  // Long-press on a touch screen shows the name; a plain tap still does its job. (Laptop shows the title on hover.)
  let timer = 0, held = false;
  const stop = () => { clearTimeout(timer); timer = 0; };
  document.addEventListener("touchstart", (e) => {
    const b = e.target.closest?.("[data-tip]"); if (!b || !b.closest(".ed-bar, .ed-tipzone")) return;
    held = false; stop(); timer = setTimeout(() => { held = true; MB.toast?.(b.dataset.tip); }, 450);
  }, { passive: true });
  for (const ev of ["touchend", "touchmove", "touchcancel", "scroll"]) document.addEventListener(ev, stop, { passive: true, capture: true });
  document.addEventListener("click", (e) => { if (held) { held = false; if (e.target.closest?.("[data-tip]")) { e.preventDefault(); e.stopImmediatePropagation(); } } }, true);
  document.addEventListener("contextmenu", (e) => { if (e.target.closest?.(".ed-bar [data-tip], .ed-tipzone [data-tip]")) e.preventDefault(); });
  MB.ed = { icon, btn, esc };
})();

// ---- Find: one small bar for both editors. The editor says how to search and how to show a match; this draws the bar and moves between matches.
(() => {
  "use strict";
  const { btn, esc } = MB.ed;
  const html = () => `<div class="ed-find" id="ed-find" role="search" hidden><input id="ed-q" class="k-field" type="search" autocomplete="off" autocapitalize="off" spellcheck="false" placeholder="Find" aria-label="Find"><span class="ed-n" id="ed-n" role="status" aria-live="polite"></span>${btn("up", "Previous", 'data-ed="prev"')}${btn("down", "Next", 'data-ed="next"')}${btn("close", "Close find", 'data-ed="fclose"')}</div>`;
  // api: { search(q) -> number of matches (and marks them), show(i) -> bring match i into view, clear() -> take the marks off }
  function wire(root, api) {
    let n = 0, i = -1;
    const q = () => root.querySelector("#ed-q"), lab = () => root.querySelector("#ed-n");
    const paint = () => { const l = lab(); if (l) l.textContent = !q()?.value ? "" : n ? `${i + 1} / ${n}` : "0"; };
    const run = () => { n = q().value ? api.search(q().value) : (api.clear(), 0); i = n ? 0 : -1; if (n) api.show(i); paint(); };
    const go = (d) => { if (!n) return; i = (i + d + n) % n; api.show(i); paint(); };
    const open = () => { const f = root.querySelector("#ed-find"); f.hidden = false; q().focus(); q().select(); if (q().value) run(); };
    const close = () => { const f = root.querySelector("#ed-find"); if (f) f.hidden = true; api.clear(); n = 0; i = -1; paint(); };
    root.addEventListener("input", (e) => { if (e.target.id === "ed-q") run(); });
    root.addEventListener("keydown", (e) => { if (e.target.id !== "ed-q") return; if (e.key === "Enter") { e.preventDefault(); go(e.shiftKey ? -1 : 1); } else if (e.key === "Escape") { e.preventDefault(); close(); } });
    root.addEventListener("click", (e) => { const b = e.target.closest("[data-ed]"); if (!b) return; if (b.dataset.ed === "next") go(1); else if (b.dataset.ed === "prev") go(-1); else if (b.dataset.ed === "fclose") close(); });
    return { open, close, refresh: () => { if (!root.querySelector("#ed-find")?.hidden && q()?.value) { const keep = i; n = api.search(q().value); i = n ? Math.min(Math.max(keep, 0), n - 1) : -1; paint(); } }, isOpen: () => !root.querySelector("#ed-find")?.hidden };
  }
  MB.ed.find = { html, wire };
})();
