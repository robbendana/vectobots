// Design (Boards): a canvas of artboards (phone, laptop, free size). A Bot lays out screens and graphics as a small JSON scene,
// the kit (/kit/design-1.js) draws it inside the sandboxed board frame, and the owner can move, resize and edit it by hand (Edit, Save).
// This file: the Boards tile, the small picture on a board's card, and the Edit / Save / Cancel / Export part of the review screen.
// If this file is missing, Boards has no Design tile and nothing else changes. Boards of kind "canvas" only; the older "design" pages are untouched.
(() => {
  const esc = (x) => MB.esc(x);
  const t = (s) => (MB.t ? MB.t(s) : s); // every new word goes through t() so a language file can swap it later
  const KIT = "/kit/design-1.js";
  const HELP = "https://robbendana.github.io/VectoBots-Help/";

  // ---- the kit, loaded into the app only to draw small pictures ---------------------------------
  let kitP = null;
  const kit = () => (kitP ||= new Promise((res) => {
    if (window.MBDesign) return res(window.MBDesign);
    const s = document.createElement("script");
    s.src = KIT; s.onload = () => res(window.MBDesign || null); s.onerror = () => res(null);
    document.head.appendChild(s);
  }));

  // ---- the Boards tile --------------------------------------------------------------------------
  const ART = `<span class="mk-art mk-dc" aria-hidden="true"><svg viewBox="0 0 120 80" width="100%" height="100%"><rect x="6" y="14" width="26" height="52" rx="3"/><rect x="40" y="8" width="74" height="46" rx="3"/><path d="M48 20h30"/><path d="M48 28h46"/><rect x="48" y="38" width="22" height="10" rx="2"/><path d="M40 66h74"/></svg></span>`;
  function tile() {
    return `<button class="mk-tile" data-mk-new="canvas" aria-label="${esc(t("New Design"))}" data-tip="${esc(t("New Design"))}" style="--c:var(--text-3);--i:3">${ART}<span class="mk-ic" aria-hidden="true">${MB.ed ? MB.ed.icon("design") : ""}</span><b>${esc(t("Design"))}</b><small>${esc(t("Screens and graphics on one canvas"))}</small></button>`;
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
      document.querySelectorAll(`[data-dct^="${id}:"]`).forEach((el) => { el.innerHTML = html; el.dataset.done = "1"; });
    });
  }
  function thumb(id, version) {
    id = +id;
    if (!asked[id] && !scenes[id]) {
      asked[id] = true;
      MB.api("GET", `/api/artifacts/${id}/canvas`).then((r) => { scenes[id] = { version: r.version, scene: r.scene }; fill(id); }).catch(() => { asked[id] = false; });
    } else if (scenes[id] && scenes[id].version !== version && !asked[`v${id}:${version}`]) {
      asked[`v${id}:${version}`] = true; // a newer version than the one drawn: ask again once
      MB.api("GET", `/api/artifacts/${id}/canvas`).then((r) => { scenes[id] = { version: r.version, scene: r.scene }; fill(id); }).catch(() => {});
    }
    const have = scenes[id];
    return `<span class="dc-thumb" data-dct="${id}:${+version || 0}">${have && window.MBDesign ? draw(window.MBDesign, have.scene) || LINES : LINES}</span>`;
  }
  MB.on?.("artifact", (e) => { if (e && e.id) delete scenes[e.id]; });
  kit(); // so a first picture is not waiting for the script

  // ---- the review screen: Edit, Save, Cancel, Export --------------------------------------------
  const R = () => MB.review?.wb; // the small door artifacts.js opens for this file (shared with Whiteboard)
  const S = { key: "", href: "", fr: null, editing: false, dirty: false, canUndo: false, ready: false, busy: false, base: 0, dims: null, timer: 0, abs: [], title: "" };
  const frame = () => document.getElementById("rv-iframe");
  const say = (msg, bad) => MB.toast(msg, bad ? { kind: "error" } : undefined);
  const THEME = () => {
    const d = document.documentElement.getAttribute("data-theme");
    return d === "light" || d === "dark" ? d : matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
  };
  // What the app adds to the board frame's address: the app's look and language, so the board matches it.
  function query() {
    const d = document.documentElement, q = [`theme=${THEME()}`];
    const tx = d.getAttribute("data-text"); if (tx === "large" || tx === "larger") q.push(`text=${tx}`);
    if (d.getAttribute("data-motion") === "calm") q.push("motion=calm");
    if (window.MBI18N && MBI18N.lang === "es") q.push("lang=es");
    return `&${q.join("&")}`;
  }
  const keyNow = () => { const r = R(); return r ? `${r.art()?.id}/${r.version()}` : ""; };
  function reset() {
    clearTimeout(S.timer);
    Object.assign(S, { href: "", editing: false, dirty: false, canUndo: false, ready: false, busy: false, dims: null, timer: 0, abs: [] });
    host()?.removeAttribute("data-dc-edit"); watch(false);
  }
  function sync() {
    const k = keyNow(), f = frame();
    const moved = k !== S.key || (S.fr && f !== S.fr);
    S.key = k; if (f) S.fr = f;
    if (moved && (S.editing || S.ready || S.busy || S.dims)) reset();
  }
  const host = () => document.querySelector(".bv");
  const isNow = () => R()?.art()?.kind === "canvas"; // a board is a Design by its kind, never by its type (older "design" pages stay pages)
  const canEdit = () => { const r = R(), a = r?.art(); return !!a && a.kind === "canvas" && r.version() === a.currentVersion && a.status !== "rejected"; };

  // The bar: Edit is work, not a verdict, so it sits apart and is never the main button. Export waits for a saved version.
  function bar() {
    sync();
    if (!isNow()) return "";
    const more = `<a class="dc-more" href="${HELP}" target="_blank" rel="noopener noreferrer">${esc(t("Learn more"))}</a>`;
    if (S.editing) {
      return `<span class="dc-gap" aria-hidden="true"></span><button class="k-btn primary" data-dc="save" ${S.busy || !S.dirty ? "disabled" : ""}>${esc(t("Save"))}</button><button class="k-btn" data-dc="cancel" ${S.busy ? "disabled" : ""}>${esc(t("Cancel"))}</button>${more}`;
    }
    return `<span class="dc-gap" aria-hidden="true"></span>${canEdit() ? `<button class="k-btn" data-dc="edit" ${S.ready ? "" : "disabled"}>${esc(t("Edit"))}</button>` : ""}<button class="k-btn" data-dc="export" aria-haspopup="menu" ${S.ready ? "" : "disabled"}>${esc(t("Export"))}</button>${more}`;
  }
  function toFrame(m) { const f = frame(); if (f?.contentWindow) f.contentWindow.postMessage({ mb: "dc", ...m }, "*"); }
  function repaint() { R()?.paintBar(); lock(); }

  // While editing, the four buttons are off and say why; the comment pins are hidden by CSS (data-dc-edit).
  const WHY = () => t("Save or Cancel your edit first.");
  function lock() {
    sync();
    const h = host(); if (!h) return;
    h.toggleAttribute("data-dc-edit", S.editing); watch(S.editing);
    const sel = ".bv-decide [data-act], .bv-crow [data-cmt], .bv-crow [data-bvsend], #bv-ver, .bv-cbtn";
    h.querySelectorAll(sel).forEach((b) => {
      if (S.editing) { if (!b.disabled || b.dataset.dcLock) { b.disabled = true; b.dataset.dcLock = "1"; b.dataset.dcTitle ??= b.getAttribute("title") ?? ""; b.title = WHY(); } }
      else if (b.dataset.dcLock) { b.disabled = false; delete b.dataset.dcLock; b.title = b.dataset.dcTitle || ""; if (!b.title) b.removeAttribute("title"); delete b.dataset.dcTitle; }
    });
  }
  let mo = null;
  function watch(on) {
    if (!on) { mo?.disconnect(); mo = null; return; }
    const h = host(); if (!h || mo) return;
    mo = new MutationObserver(() => { if (S.editing) lock(); });
    mo.observe(h, { childList: true, subtree: true });
  }

  // The frame's size. Looking: the whole canvas, its own shape. Editing: all the room there is, because a canvas needs it.
  const MAXZ = 1.25;
  function fit({ wrap, stage, frame: fr }) {
    const d = S.dims;
    const cs = getComputedStyle(wrap), cw = wrap.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight) || 360;
    const put = (el, prop, val) => { if (el.style[prop] !== val) el.style[prop] = val; };
    let w, h;
    if (!d) { w = cw; h = Math.max(240, Math.min(560, cw * 0.7)); }
    else if (S.editing) {
      const room = wrap.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom) - 8;
      w = cw; h = Math.round(Math.max(420, Math.min(room > 0 ? room : 640, 900)));
    } else { w = Math.min(cw, Math.round(d.w * MAXZ)); h = Math.max(120, Math.round(w * (d.h / d.w))); }
    put(fr, "width", `${w}px`); put(fr, "height", `${h}px`); fr.style.transform = "none";
    put(stage, "width", `${w}px`); put(stage, "height", `${h}px`);
    return true;
  }

  // A file the frame made (PNG, SVG, PDF): the app saves it, because the frame itself may not download.
  function download(m) {
    try {
      const url = URL.createObjectURL(new Blob([m.buf], { type: m.mime || "application/octet-stream" }));
      const a = document.createElement("a"); a.href = url; a.download = String(m.name || "design").replace(/[\\/:*?"<>|]+/g, "-"); a.rel = "noopener";
      document.body.appendChild(a); a.click(); a.remove(); setTimeout(() => URL.revokeObjectURL(url), 4000);
    } catch { say(t("Could not make that file."), true); }
  }

  // Messages from the board frame. Only the frame of the Design on screen is believed. Only the app's own Edit click turns
  // editing on: the frame may say it stopped, or report dirty / canUndo, never switch editing on by itself.
  addEventListener("message", (e) => {
    const f = frame();
    if (!f || e.source !== f.contentWindow) return;
    const m = e.data;
    if (!m || typeof m !== "object" || typeof m.mb !== "string" || !m.mb.startsWith("dc-") || !isNow()) return;
    sync();
    if (m.mb === "dc-size") {
      S.dims = { w: +m.w || 1, h: +m.h || 1, tb: +m.tb || 0 }; S.ready = true;
      R()?.fit(); repaint();
    } else if (m.mb === "dc-state") {
      S.ready = true;
      if (Array.isArray(m.abs ?? m.artboards)) S.abs = (m.abs ?? m.artboards).filter((a) => a && typeof a.id === "string").slice(0, 12).map((a) => ({ id: a.id, name: String(a.name || "").slice(0, 60) }));
      if (typeof m.title === "string") S.title = m.title;
      if (S.editing) { S.editing = !!m.editing; S.dirty = S.editing && !!m.dirty; S.canUndo = S.editing && !!m.canUndo; }
      repaint();
      if (!S.editing) R()?.fit();
    } else if (m.mb === "dc-save" && m.scene && S.busy) { clearTimeout(S.timer); save(m.scene, false); }
    else if (m.mb === "dc-file" && m.buf instanceof ArrayBuffer && !S.editing) download(m);
    else if (m.mb === "dc-file-error") say(t("Could not make that file."), true);
  });

  async function save(scene, force) {
    const r = R(), a = r.art();
    try {
      const body = { scene, baseVersion: S.base };
      if (force) body.force = true;
      await MB.api("POST", `/api/artifacts/${a.id}/canvas`, body);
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

  // Export: PNG, SVG or PDF, of every artboard together or of one artboard. The frame draws the file from the scene it shows.
  function exportMenu(btn) {
    const ask = (kind, ab) => () => toFrame({ cmd: "export", kind, ab });
    const items = [{ label: t("All artboards"), info: true }, ...["png", "svg", "pdf"].map((k) => ({ label: k.toUpperCase(), icon: "down", onClick: ask(k) }))];
    if (S.abs.length > 1) S.abs.forEach((a) => { items.push("-", { label: a.name, info: true }, ...["png", "svg", "pdf"].map((k) => ({ label: k.toUpperCase(), icon: "down", onClick: ask(k, a.id) }))); });
    MB.menu(btn, items, { label: t("Export") });
  }

  document.addEventListener("click", async (e) => {
    const b = e.target.closest?.("[data-dc]");
    if (!b || MB.state.view !== "review") return;
    sync();
    if (!isNow()) return;
    const what = b.dataset.dc;
    if (what === "edit") { S.base = R().art().currentVersion; S.editing = true; S.dirty = false; S.canUndo = false; S.href = location.href; toFrame({ cmd: "edit" }); R().fit(); repaint(); }
    else if (what === "export") { if (S.ready && !S.editing) exportMenu(b); }
    else if (what === "save") {
      if (!S.dirty || S.busy) return;
      S.busy = true; repaint(); toFrame({ cmd: "done" });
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
    if (!S.editing || !S.dirty || !isNow() || MB.state.view !== "review") return;
    const el = e.target.closest?.("button, a, [role=button], [data-view], [data-go], [data-back]");
    if (!el || el.closest(".k-dialog, #toast") || el.disabled) return;
    if (el.closest("[role=menu]") && document.querySelector("[data-rb-menu][aria-expanded=true]")) return;
    if (el.closest(".bv") && !el.matches("[data-back]") && !el.closest("[data-back]")) return;
    e.stopPropagation(); e.preventDefault();
    if (!(await dropAsk())) return;
    toFrame({ cmd: "cancel" }); reset(); passing = true;
    try { el.click(); } finally { passing = false; }
  }, true);
  let asking = false;
  async function leaving() {
    if (asking || !S.editing || !S.href || location.href === S.href) return;
    sync();
    if (!S.editing || !isNow() || MB.state.view !== "review") { reset(); return; }
    const to = location.href;
    if (!S.dirty) { toFrame({ cmd: "cancel" }); reset(); return; }
    history.replaceState(history.state, "", S.href);
    asking = true;
    await new Promise((r) => setTimeout(r, 80));
    const drop = await dropAsk();
    asking = false;
    if (!drop) return;
    toFrame({ cmd: "cancel" }); reset();
    location.replace(to);
  }
  // A Bot's chat opened by code changes no address and fires no click: ask here first. Chains with Whiteboard's own wrapper.
  const openBot0 = MB.openBot;
  if (openBot0) MB.openBot = async function (...a) {
    sync();
    if (S.editing && S.dirty && isNow() && MB.state.view === "review") {
      if (!(await dropAsk())) return;
      toFrame({ cmd: "cancel" }); reset();
    }
    return openBot0.apply(this, a);
  };
  addEventListener("popstate", leaving, true);
  addEventListener("hashchange", leaving, true);
  addEventListener("beforeunload", (e) => { if (S.editing && S.dirty) { e.preventDefault(); e.returnValue = ""; } });

  const NOTES = { "Edited by you": "Edited by you" }; // the note the server stores when the owner saves by hand
  const note = (n) => (NOTES[n] ? t(NOTES[n]) : n);
  MB.design = { tile, thumb, bar, query, fit, note, t, editing: () => (sync(), S.editing && isNow()) };
})();
