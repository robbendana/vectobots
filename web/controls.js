// VectoBots controls: the one menu and the one dialog every page uses (see controls.css).
// MB.menu(button, items, { title }) opens a menu under the button on a laptop and as a sheet from the bottom on a phone.
// MB.dialog({ title, body, actions }) opens a dialog: centered on a laptop, a sheet on a phone.
// Only one is open at a time: opening one closes the other. Esc, a tap outside, or Back closes it.
(() => {
  const esc = (x) => MB.esc(x);
  let open = null; // { el, scrim, button, onClose }
  const ICONS = {
    down: '<path d="M12 4v11M7.5 11l4.5 4.5 4.5-4.5M5 20h14"/>',
    ext: '<path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5"/>',
    dl: '<path d="M12 4v11M7 10l5 5 5-5M5 20h14"/>',
    ban: '<circle cx="12" cy="12" r="8"/><path d="M6.5 6.5l11 11"/>',
    trash: '<path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 13h9l1-13"/>',
    archive: '<rect x="3.5" y="4.5" width="17" height="4" rx="1"/><path d="M5 8.5V19h14V8.5M10 12.5h4"/>',
    restore: '<path d="M4 12a8 8 0 1 0 2.4-5.7M4 4.5v4h4"/>',
    eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.5"/>',
    eyeoff: '<path d="M4 4l16 16M9.9 5.8A9.7 9.7 0 0 1 12 5.5c6 0 9.5 6.5 9.5 6.5a16 16 0 0 1-3 3.7M6.3 7.3C3.9 9 2.5 12 2.5 12S6 18.5 12 18.5c1.6 0 3-.4 4.2-1"/>',
    csv: '<path d="M6 3.5h8l4 4V20.5H6z"/><path d="M9 12h6M9 15.5h6"/>',
    tick: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
    edit: '<path d="M4 20h4L19 9a2.1 2.1 0 0 0-4-4L4 16z"/>',
    copy: '<rect x="8" y="8" width="12" height="12" rx="1.5"/><path d="M16 8V5.5A1.5 1.5 0 0 0 14.5 4h-9A1.5 1.5 0 0 0 4 5.5v9A1.5 1.5 0 0 0 5.5 16H8"/>',
    pause: '<path d="M9 5v14M15 5v14"/>',
    play: '<path d="M7 5l12 7-12 7z"/>',
    clock: '<circle cx="12" cy="12" r="8"/><path d="M12 8v4l2.5 2.5"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    pin: '<path d="M9 4h6l-1 6 3 3v1.5H7V13l3-3zM12 14.5V21"/>',
    chat: '<path d="M5 5.5h14a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5h-7l-4.5 3.5V16.5H5A1.5 1.5 0 0 1 3.5 15V7A1.5 1.5 0 0 1 5 5.5z"/>',
    stop: '<rect x="6" y="6" width="12" height="12" rx="1.5"/>',
    users: '<circle cx="9" cy="9" r="3"/><path d="M3.5 19a5.5 5.5 0 0 1 11 0M16 6.5a3 3 0 0 1 0 5.5M17.5 19a5 5 0 0 0-2-4"/>',
  };
  const svg = (k) => (ICONS[k] ? `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[k]}</svg>` : "");
  const phone = () => MB.narrow();

  function close(how) {
    if (!open) return;
    const o = open; open = null;
    o.el.remove(); o.scrim.remove();
    o.button?.setAttribute("aria-expanded", "false");
    removeEventListener("keydown", onKey, true);
    removeEventListener("resize", onResize);
    if (how !== "quiet") o.button?.focus?.({ preventScroll: true });
    o.onClose?.();
  }
  function onKey(e) {
    if (!open) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); return; }
    if (open.kind !== "menu" || !["ArrowDown", "ArrowUp"].includes(e.key)) return;
    const items = [...open.el.querySelectorAll("button.k-mi:not(:disabled), a.k-mi")];
    if (!items.length) return;
    const i = items.indexOf(document.activeElement);
    items[(i + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length].focus();
    e.preventDefault();
  }
  const onResize = () => { if (open?.kind === "menu") place(open.el, open.button); };

  // A popover sits under its button, right edges lined up, and moves inside the screen if it would spill out.
  function place(el, button) {
    if (phone()) { el.classList.add("sheet"); el.style.left = el.style.top = ""; return; }
    el.classList.remove("sheet");
    const r = button.getBoundingClientRect(), w = el.offsetWidth, h = el.offsetHeight;
    let left = Math.min(innerWidth - w - 8, Math.max(8, r.right - w));
    let top = r.bottom + 4;
    if (top + h > innerHeight - 8) top = Math.max(8, r.top - h - 4); // no room below: open above
    el.style.left = `${left}px`; el.style.top = `${top}px`;
  }

  function mount(kind, el, button, onClose, dim) {
    close("quiet");
    const scrim = document.createElement("div");
    scrim.className = `k-scrim${dim ? " dim" : ""}`;
    scrim.addEventListener("click", () => close());
    document.body.append(scrim, el);
    open = { kind, el, scrim, button, onClose };
    addEventListener("keydown", onKey, true);
    addEventListener("resize", onResize);
  }

  // items: [{ label, icon, onClick, href, danger, disabled, attrs, value (muted text on the right), checked (a tick on the right), info (a row that only shows a value) }, "-" for a line]
  MB.menu = (button, items, opts = {}) => {
    if (open && open.button === button) { close(); return; } // the same button again closes it
    const el = document.createElement("div");
    el.className = `k-pop${opts.cls ? ` ${opts.cls}` : ""}`;
    el.setAttribute("role", "menu");
    if (opts.label) el.setAttribute("aria-label", opts.label);
    el.innerHTML = (opts.title ? `<div class="k-mtitle">${esc(opts.title)}</div>` : "") + items.map((it, i) => {
      if (it === "-") return `<div class="k-msep" role="separator"></div>`;
      const cls = `k-mi${it.danger ? " danger" : ""}${it.checked ? " on" : ""}`, a = it.attrs || "";
      const inner = it.html ? `<span class="k-mh">${it.html}</span>` : `${svg(it.icon)}<span class="k-ml">${esc(it.label)}</span>${it.value != null ? `<span class="k-mv">${esc(it.value)}</span>` : ""}${it.checked ? `<span class="k-mt">${svg("tick")}</span>` : ""}`;
      if (it.info) return `<div class="${cls} info" role="presentation">${inner}</div>`;
      return it.href ? `<a class="${cls}" role="menuitem" href="${esc(it.href)}" target="_blank" rel="noopener" data-i="${i}" ${a}>${inner}</a>`
        : `<button type="button" class="${cls}" role="${it.checked != null ? "menuitemradio" : "menuitem"}" ${it.checked != null ? `aria-checked="${!!it.checked}"` : ""} data-i="${i}" ${it.disabled ? "disabled" : ""} ${a}>${inner}</button>`;
    }).join("") + `<button type="button" class="k-btn k-mcancel">Cancel</button>`;
    el.addEventListener("click", (e) => {
      const b = e.target.closest("[data-i], .k-mcancel");
      if (!b) return;
      if (b.classList.contains("k-mcancel")) { close(); return; }
      const it = items[+b.dataset.i];
      close("quiet");
      it?.onClick?.(e);
    });
    mount("menu", el, button, opts.onClose);
    button?.setAttribute("aria-expanded", "true");
    place(el, button);
    if (!phone()) (el.querySelector(".k-mi.on:not(.info)") || el.querySelector("button.k-mi:not(:disabled), a.k-mi"))?.focus({ preventScroll: true });
  };

  // body is HTML; actions: [{ label, kind: "primary" | "danger" | "", onClick(dialogEl) -> false keeps it open }]
  MB.dialog = ({ title, body = "", actions = [], onClose }) => {
    const el = document.createElement("div");
    el.className = "k-dialog";
    el.setAttribute("role", "dialog");
    el.setAttribute("aria-modal", "true");
    el.setAttribute("aria-label", title || "");
    el.innerHTML = `${title ? `<h3>${esc(title)}</h3>` : ""}<div class="k-dbody">${body}</div>
      <div class="k-dfoot">${actions.map((a, i) => `<button type="button" class="k-btn ${a.kind || ""}" data-a="${i}">${esc(a.label)}</button>`).join("")}</div>`;
    el.addEventListener("click", async (e) => {
      const b = e.target.closest("[data-a]");
      if (!b) return;
      const r = await actions[+b.dataset.a].onClick?.(el);
      if (r !== false) close("quiet");
    });
    mount("dialog", el, document.activeElement, onClose, true);
    // Focus: the first box to type in; otherwise the safe button (Cancel) when the main action is a danger, so Enter never deletes.
    const danger = actions.some((a) => a.kind === "danger");
    (el.querySelector("textarea, input") || (danger ? el.querySelector("[data-a]:not(.danger)") : null) || el.querySelector("[data-a]:last-child"))?.focus();
    // Tab stays inside the dialog.
    el.addEventListener("keydown", (e) => {
      if (e.key !== "Tab") return;
      const f = [...el.querySelectorAll("button, textarea, input, select, a[href]")].filter((x) => !x.disabled && x.offsetParent);
      if (!f.length) return;
      const i = f.indexOf(document.activeElement);
      if (e.shiftKey && i <= 0) { e.preventDefault(); f[f.length - 1].focus(); }
      else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0].focus(); }
    });
    return el;
  };
  // A yes or no question in the app's own dialog (never the browser's). Resolves true when the person says yes.
  MB.confirm = ({ title, body = "", ok = "OK", danger = false, cancel = "Cancel" }) => new Promise((resolve) => {
    let said = false;
    MB.dialog({ title, body: body ? `<p class="k-dtext">${esc(body)}</p>` : "", onClose: () => { if (!said) resolve(false); },
      actions: [{ label: cancel, onClick: () => { said = true; resolve(false); } }, { label: ok, kind: danger ? "danger" : "primary", onClick: () => { said = true; resolve(true); } }] });
  });
  MB.closeMenu = () => close("quiet");
  MB.menuOpen = () => !!open;
  // A new page or a Back press closes whatever is open.
  addEventListener("hashchange", () => close("quiet"));
})();

// The phone keyboard. Android (with interactive-widget=resizes-content) shrinks the page itself; iPhone Safari does not,
// it lays the keyboard over the page. --kb is the height the keyboard covers at the bottom, so the app, sheets and
// dialogs end above it and the box being typed in stays in sight. 0 when no keyboard is open.
(function () {
  const vv = window.visualViewport;
  if (!vv) return;
  const root = document.documentElement;
  let last = -1;
  const update = () => {
    if ((vv.scale || 1) > 1.01) return; // pinch zoom also shrinks the visual viewport; that is not a keyboard
    const kb = Math.max(0, Math.round(window.innerHeight - vv.height - vv.offsetTop));
    const v = kb > 80 ? kb : 0; // small changes are the browser's own bars, not a keyboard
    if (v === last) return;
    last = v;
    root.style.setProperty("--kb", `${v}px`);
    root.classList.toggle("kb-open", v > 0);
    if (v > 0) {
      const f = document.activeElement;
      if (f && f.matches?.("input, textarea, [contenteditable]")) requestAnimationFrame(() => f.scrollIntoView({ block: "nearest" }));
    }
  };
  vv.addEventListener("resize", update);
  vv.addEventListener("scroll", update);
  update();
})();

// Learn more: the one small link under a feature that opens its help article. The articles live on the public help site, whose
// address is set in this one place (HELP_BASE). Change it here when the site moves to its own domain. Spanish readers get /es/.
(() => {
  const HELP_BASE = "https://robbendana.github.io/VectoBots-Help"; // the public help site; one place to change when it gets its own domain
  MB.helpBase = HELP_BASE;
  MB.helpUrl = (topic) => `${HELP_BASE}/${window.MBI18N && MBI18N.lang === "es" ? "es/" : ""}${topic ? encodeURIComponent(topic) + "/" : ""}`; // no topic = the help site's front page
  // MB.learn("quiet-hours") -> the link, as HTML to place under a row. The words go through the page's own translation.
  MB.learn = (topic) => `<a class="k-learn" href="${MB.esc(MB.helpUrl(topic))}" target="_blank" rel="noopener">Learn more</a>`;
})();
