// Whiteboard (Boards): a third kind of board next to Design and Dashboard. A Bot draws a diagram as a small JSON scene,
// the kit (/kit/whiteboard-1.js) draws it inside the sandboxed board frame, and the owner can fix it by hand (Edit, Save).
// This file: the Boards tile, the small picture on a board's card, and the Edit / Save / Cancel part of the review screen.
// If this file is missing, Boards has no Whiteboard tile and nothing else changes.
(() => {
  const esc = (x) => MB.esc(x);
  const t = (s) => (MB.t ? MB.t(s) : s); // every new word goes through t() so a language file can swap it later
  const KIT = "/kit/whiteboard-1.js";

  // ---- the kit, loaded into the app only to draw small pictures ---------------------------------
  let kitP = null;
  const kit = () => (kitP ||= new Promise((res) => {
    if (window.MBWhiteboard) return res(window.MBWhiteboard);
    const s = document.createElement("script");
    s.src = KIT; s.onload = () => res(window.MBWhiteboard || null); s.onerror = () => res(null);
    document.head.appendChild(s);
  }));

  // ---- the Boards tile --------------------------------------------------------------------------
  const ART = `<span class="mk-art mk-wb" aria-hidden="true"><svg viewBox="0 0 120 80" width="100%" height="100%"><rect x="38" y="4" width="44" height="20" rx="3"/><path d="M60 24v12"/><path d="M56 32l4 4 4-4"/><rect x="38" y="36" width="44" height="20" rx="3"/><path d="M50 56l-14 10"/><path d="M70 56l14 10"/><rect x="6" y="62" width="44" height="16" rx="3"/><rect x="70" y="62" width="44" height="16" rx="3"/></svg></span>`;
  function tile() {
    return `<button class="mk-tile" data-mk-new="whiteboard" aria-label="${esc(t("New Whiteboard"))}" data-tip="${esc(t("New Whiteboard"))}" style="--c:var(--text-3);--i:2">${ART}<span class="mk-ic" aria-hidden="true">${MB.ed ? MB.ed.icon("flow") : ""}</span><b>${esc(t("Whiteboard"))}</b><small>${esc(t("A flow, a plan or a map"))}</small></button>`;
  }

  // ---- a small picture of a board, for its card on Boards ---------------------------------------
  const scenes = {}; // artifact id -> { version, scene }
  const asked = {};
  const LINES = `<span class="mk-lines"><i></i><i></i><i></i><i></i></span>`;
  const draw = (k, s) => { try { return k.svg(s, { mini: true }); } catch { return ""; } };
  function fill(id) {
    const c = scenes[id];
    if (!c) return;
    kit().then((k) => {
      if (!k) return;
      const html = draw(k, c.scene);
      if (!html) return;
      document.querySelectorAll(`[data-wbt^="${id}:"]`).forEach((el) => { el.innerHTML = html; el.dataset.done = "1"; });
    });
  }
  // The card's picture. The scene is fetched once per board; until it arrives the card shows the grey lines.
  function thumb(id, version) {
    id = +id;
    if (!asked[id] && !scenes[id]) {
      asked[id] = true;
      MB.api("GET", `/api/artifacts/${id}/whiteboard`).then((r) => { scenes[id] = { version: r.version, scene: r.scene }; fill(id); }).catch(() => { asked[id] = false; });
    } else if (scenes[id] && scenes[id].version !== version && !asked[`v${id}:${version}`]) {
      asked[`v${id}:${version}`] = true; // a newer version than the one drawn: ask again once
      MB.api("GET", `/api/artifacts/${id}/whiteboard`).then((r) => { scenes[id] = { version: r.version, scene: r.scene }; fill(id); }).catch(() => {});
    }
    const have = scenes[id];
    return `<span class="wb-thumb" data-wbt="${id}:${+version || 0}">${have && window.MBWhiteboard ? draw(window.MBWhiteboard, have.scene) || LINES : LINES}</span>`;
  }
  MB.on?.("artifact", (e) => { if (e && e.id) delete scenes[e.id]; });
  kit(); // so a first picture is not waiting for the script

  // ---- the review screen: Edit, Save, Cancel ----------------------------------------------------
  const R = () => MB.review?.wb; // the small door artifacts.js opens for this file
  const S = { key: "", href: "", fr: null, editing: false, dirty: false, canUndo: false, ready: false, busy: false, base: 0, dims: null, timer: 0 };
  const frame = () => document.getElementById("rv-iframe");
  const say = (msg, bad) => MB.toast(msg, bad ? { kind: "error" } : undefined);
  const THEME = () => {
    const d = document.documentElement.getAttribute("data-theme");
    return d === "light" || d === "dark" ? d : matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  };
  // What the app adds to the board frame's address: the app's look, so the board matches it.
  function query() {
    const d = document.documentElement, q = [`theme=${THEME()}`];
    const tx = d.getAttribute("data-text"); if (tx === "large" || tx === "larger") q.push(`text=${tx}`);
    if (d.getAttribute("data-motion") === "calm") q.push("motion=calm");
    return `&${q.join("&")}`;
  }
  const keyNow = () => { const r = R(); return r ? `${r.art()?.id}/${r.version()}` : ""; };
  // A different board, a different version or a new frame: what we know about the frame is forgotten, and Edit is off.
  function reset() {
    clearTimeout(S.timer);
    Object.assign(S, { href: "", editing: false, dirty: false, canUndo: false, ready: false, busy: false, dims: null, timer: 0 });
    host()?.removeAttribute("data-wb-edit"); watch(false);
  }
  function sync() {
    const k = keyNow(), f = frame();
    const moved = k !== S.key || (S.fr && f !== S.fr);
    S.key = k; if (f) S.fr = f;
    if (moved && (S.editing || S.ready || S.busy || S.dims)) reset();
  }
  const host = () => document.querySelector(".bv");
  const isWbNow = () => R()?.art()?.kind === "whiteboard"; // a board is a whiteboard by its kind, never by its type
  const canEdit = () => { const r = R(), a = r?.art(); return !!a && a.kind === "whiteboard" && r.version() === a.currentVersion && a.status !== "rejected"; };

  // The bar: Edit is work, not a verdict, so it sits apart and is never the main button.
  function bar() {
    sync();
    if (!S.editing && !canEdit()) return "";
    if (S.editing) {
      return `<span class="wb-gap" aria-hidden="true"></span><button class="k-btn primary" data-wb="save" ${S.busy || !S.dirty ? "disabled" : ""}>${esc(t("Save"))}</button><button class="k-btn" data-wb="cancel" ${S.busy ? "disabled" : ""}>${esc(t("Cancel"))}</button>`;
    }
    return `<span class="wb-gap" aria-hidden="true"></span><button class="k-btn" data-wb="edit" ${S.ready ? "" : "disabled"}>${esc(t("Edit"))}</button>`;
  }
  function toFrame(m) { const f = frame(); if (f?.contentWindow) f.contentWindow.postMessage({ mb: "wb", ...m }, "*"); }
  function repaint() { R()?.paintBar(); lock(); }

  // While editing, the four buttons are off and say why; the comment pins are hidden by CSS (data-wb-edit).
  const WHY = () => t("Save or Cancel your edit first.");
  function lock() {
    sync();
    const h = host(); if (!h) return;
    h.toggleAttribute("data-wb-edit", S.editing); watch(S.editing);
    const sel = ".bv-decide [data-act], .bv-crow [data-cmt], .bv-crow [data-bvsend], #bv-ver, .bv-cbtn";
    h.querySelectorAll(sel).forEach((b) => {
      if (S.editing) { if (!b.disabled || b.dataset.wbLock) { b.disabled = true; b.dataset.wbLock = "1"; b.dataset.wbTitle ??= b.getAttribute("title") ?? ""; b.title = WHY(); } }
      else if (b.dataset.wbLock) { b.disabled = false; delete b.dataset.wbLock; b.title = b.dataset.wbTitle || ""; if (!b.title) b.removeAttribute("title"); delete b.dataset.wbTitle; }
    });
  }
  // While editing only, and only the open board: the comment list and version list redraw themselves, and must stay off.
  let mo = null;
  function watch(on) {
    if (!on) { mo?.disconnect(); mo = null; return; }
    const h = host(); if (!h || mo) return;
    mo = new MutationObserver(() => { if (S.editing) lock(); });
    mo.observe(h, { childList: true, subtree: true });
  }

  // The frame's size. The picture is the whole frame, so a pin (a share of the frame) stays on its spot on any screen.
  const MAXZ = 1.25; // a small diagram is not blown up past this
  function fit({ wrap, stage, frame: fr }) {
    const d = S.dims;
    const cs = getComputedStyle(wrap), cw = wrap.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight) || 360;
    const put = (el, prop, val) => { if (el.style[prop] !== val) el.style[prop] = val; };
    let w, h;
    if (!d) { w = cw; h = Math.max(240, Math.min(560, cw * 0.7)); }
    else if (S.editing) {
      w = Math.min(cw, Math.max(480, Math.round(d.w))); const full = w * (d.h / d.w) + (d.tb || 0), room = Math.max(280, wrap.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom) - 8);
      h = Math.round(Math.max(Math.min(full, room), Math.min(full, 280)));
    } else { w = Math.min(cw, Math.round(d.w * MAXZ)); h = Math.round(w * (d.h / d.w)); }
    put(fr, "width", `${w}px`); put(fr, "height", `${h}px`); fr.style.transform = "none";
    put(stage, "width", `${w}px`); put(stage, "height", `${h}px`);
    return true;
  }

  // Messages from the board frame. Only the frame of the whiteboard on screen is believed. Only the app's own Edit click turns
  // editing on: the frame may say it stopped, or report dirty / canUndo, never switch editing on by itself.
  addEventListener("message", (e) => {
    const f = frame();
    if (!f || e.source !== f.contentWindow) return;
    const m = e.data;
    if (!m || typeof m !== "object" || typeof m.mb !== "string" || !m.mb.startsWith("wb-") || !isWbNow()) return;
    sync();
    if (m.mb === "wb-size") {
      S.dims = { w: +m.w || 1, h: +m.h || 1, tb: +m.tb || 0 }; S.ready = true;
      R()?.fit(); repaint();
    } else if (m.mb === "wb-state") {
      S.ready = true;
      if (S.editing) { S.editing = !!m.editing; S.dirty = S.editing && !!m.dirty; S.canUndo = S.editing && !!m.canUndo; }
      repaint();
      if (!S.editing) R()?.fit();
    } else if (m.mb === "wb-save" && m.scene && S.busy) { clearTimeout(S.timer); save(m.scene, false); }
  });

  async function save(scene, force) {
    const r = R(), a = r.art();
    try {
      const body = { scene, baseVersion: S.base };
      if (force) body.force = true;
      const out = await MB.api("POST", `/api/artifacts/${a.id}/whiteboard`, body);
      delete scenes[a.id];
      S.editing = false; S.dirty = false; S.busy = false;
      say(t("Saved. It is a new version for you to review."));
      await r.reload();
      sync(); repaint();
    } catch (err) {
      S.busy = false;
      if (err.status === 409) return clash(scene);
      say(err.message || t("Could not save. Your edit is still here."), true);
      repaint();
    }
  }
  // The Bot sent a newer version while you were editing: ask once. Never a silent overwrite.
  function clash(scene) {
    repaint();
    MB.dialog({
      title: t("A newer version came while you were editing"),
      body: `<p class="k-dtext">${esc(t("Keep your edit as the newest, or drop it?"))}</p>`,
      actions: [
        { label: t("Drop mine"), onClick: async () => { toFrame({ cmd: "cancel" }); S.editing = false; S.dirty = false; await R().reload(); sync(); repaint(); } },
        { label: t("Keep mine as the newest"), kind: "primary", onClick: () => { S.busy = true; repaint(); save(scene, true); } },
      ],
    });
  }

  document.addEventListener("click", async (e) => {
    const b = e.target.closest?.("[data-wb]");
    if (!b || MB.state.view !== "review") return;
    sync();
    if (!isWbNow()) return;
    const what = b.dataset.wb;
    if (what === "edit") { if (!isWbNow()) return; S.base = R().art().currentVersion; S.editing = true; S.dirty = false; S.canUndo = false; S.href = location.href; toFrame({ cmd: "edit" }); R().fit(); repaint(); }
    else if (what === "save") {
      if (!S.dirty || S.busy) return;
      S.busy = true; repaint(); toFrame({ cmd: "done" });
      // The frame must answer. If it never does, Save and Cancel come back and the owner is told.
      S.timer = setTimeout(() => { if (!S.busy) return; S.busy = false; say(t("The board did not answer. Your edit is still here. Try Save again."), true); repaint(); }, 5000);
    }
    else if (what === "cancel") {
      if (S.dirty && !(await dropAsk())) return;
      toFrame({ cmd: "cancel" }); S.editing = false; S.dirty = false; S.canUndo = false; R().fit(); repaint();
    }
  });
  // Any way out of an edit with unsaved changes asks first: Back, the side menu, a Bot, a tab. Closing or reloading the page asks too.
  const dropAsk = () => MB.confirm({ title: t("Drop your edit?"), body: t("Your changes to this board will be lost."), ok: t("Drop"), danger: true, cancel: t("Keep editing") });
  let passing = false;
  document.addEventListener("click", async (e) => {
    if (passing) return;
    sync();
    if (!S.editing || !S.dirty || !isWbNow() || MB.state.view !== "review") return;
    const el = e.target.closest?.("button, a, [role=button], [data-view], [data-go], [data-back]");
    if (!el || el.closest(".k-dialog, #toast") || el.disabled) return;
    if (el.closest("[role=menu]") && document.querySelector("[data-rb-menu][aria-expanded=true]")) return; // the board's own ⋯ menu: its items are safe
    if (el.closest(".bv") && !el.matches("[data-back]") && !el.closest("[data-back]")) return; // the board's own controls are handled above
    e.stopPropagation(); e.preventDefault();
    if (!(await dropAsk())) return;
    toFrame({ cmd: "cancel" }); reset(); passing = true;
    try { el.click(); } finally { passing = false; }
  }, true);
  // Back (the phone gesture, the browser button), a typed address, the palette: the address changes. "popstate" comes before the app's own
  // "hashchange" handlers, so while there are unsaved changes the address is put back at once and the app never sees the move; then we ask.
  let asking = false;
  async function leaving() {
    if (asking || !S.editing || !S.href || location.href === S.href) return;
    sync();
    if (!S.editing || !isWbNow() || MB.state.view !== "review") { reset(); return; } // the board is already gone: nothing to protect
    const to = location.href;
    if (!S.dirty) { toFrame({ cmd: "cancel" }); reset(); return; } // nothing typed yet: leaving is fine
    history.replaceState(history.state, "", S.href);
    asking = true;
    await new Promise((r) => setTimeout(r, 80)); // the hashchange that follows closes any dialog that is already open (controls.js), so ask after it
    const drop = await dropAsk();
    asking = false;
    if (!drop) return;
    toFrame({ cmd: "cancel" }); reset();
    location.replace(to);
  }
  // A Bot's chat opened by code (the palette's Bot rows, a notification) changes no address and fires no click: ask here first.
  const openBot0 = MB.openBot;
  if (openBot0) MB.openBot = async function (...a) {
    sync();
    if (S.editing && S.dirty && isWbNow() && MB.state.view === "review") {
      if (!(await dropAsk())) return;
      toFrame({ cmd: "cancel" }); reset();
    }
    return openBot0.apply(this, a);
  };
  addEventListener("popstate", leaving, true);
  addEventListener("hashchange", leaving, true); // a browser that sends no popstate for an address change
  addEventListener("beforeunload", (e) => { if (S.editing && S.dirty) { e.preventDefault(); e.returnValue = ""; } });

  const NOTES = { "Edited by you": "Edited by you" }; // the note the server stores when the owner saves by hand
  const note = (n) => (NOTES[n] ? t(NOTES[n]) : n);
  MB.whiteboard = { tile, thumb, bar, query, fit, note, t, editing: () => (sync(), S.editing && isWbNow()) };
})();
