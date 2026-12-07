// Two menus in the left list.
//  1. The plus in the Chats title opens ONE menu: New chat, New Bot, New Group chat, New Huddle, New Sprint. Every row starts a flow that
//     already exists (the New Bot window, the Group chat, Huddle and Sprint windows, the Bot picker).
//  2. Each chat row has ONE menu: Pin, Archive, Delete. Three dots on a laptop (on hover and on focus), a long press on a phone, and the
//     Menu key or Shift+F10 from the keyboard. Archive and Delete are the existing flows (archive.js: Undo toast, the "what stays" line).
// Pinned chats sit at the top of their section. The list of pins is one setting on the server ("pinned_chats"), so it is the same on the
// phone and the laptop and survives a reload.
(() => {
  "use strict";
  const $ = (id) => document.getElementById(id);
  const side = $("sidebar");
  if (!side) return;

  const T = {
    en: {
      newChat: "New chat",
      newBot: "New Bot",
      newGroup: "New Group chat",
      newHuddle: "New Huddle",
      askDoc: "Ask a Bot to write a doc",
      newSprint: "New Sprint",
      newMenu: "New",
      cantPin: "Couldn't pin that.",
      unpinned: "Unpinned {name}.",
      pinned: "Pinned {name} to the top.",
      cantDo: "Couldn't do that.",
      archivedUndo: "Archived {name}",
      archivedDone: "Archived {name}.",
      closeQ: "Close {name}?",
      closeBody: "Its Bots stop working on it, it leaves your list, and it cannot be opened again. What it made stays in the Library and Boards.",
      closeOk: "Close sprint",
      sprintClosed: "Sprint closed.",
      unpin: "Unpin",
      pin: "Pin",
      show: "Show",
      closeDots: "Close…",
      archive: "Archive",
      deleteDots: "Delete…",
      editBot: "Edit Bot",
      optionsFor: "Options for {name}",
      pinnedTop: "Pinned to the top",
    },
    es: {
      newChat: "Nuevo chat",
      newBot: "Nuevo Bot",
      newGroup: "Nuevo chat de grupo",
      newHuddle: "Nuevo Huddle",
      askDoc: "Pedir a un Bot que escriba un documento",
      newSprint: "Nuevo Sprint",
      newMenu: "Nuevo",
      cantPin: "No se pudo fijar.",
      unpinned: "Se quitó {name} de los fijados.",
      pinned: "{name} se fijó arriba.",
      cantDo: "No se pudo hacer.",
      archivedUndo: "{name} se archivó",
      archivedDone: "{name} se archivó.",
      closeQ: "¿Cerrar {name}?",
      closeBody: "Sus Bots dejan de trabajar en él, sale de tu lista y no se puede volver a abrir. Lo que hizo se queda en la Biblioteca y en los Tableros.",
      closeOk: "Cerrar sprint",
      sprintClosed: "Sprint cerrado.",
      unpin: "Quitar de fijados",
      pin: "Fijar",
      show: "Mostrar",
      closeDots: "Cerrar…",
      archive: "Archivar",
      deleteDots: "Eliminar…",
      editBot: "Editar Bot",
      optionsFor: "Opciones de {name}",
      pinnedTop: "Fijado arriba",
    },
  };

  // ---- Words. t(key, vars) picks Spanish when the page language starts with "es" (same as features/accounts.js). Callers escape any vars they pass in. ----
  const lang = () => {
    let l = "";
    try { l = (MB.lang || document.documentElement.lang || navigator.language || "en"); } catch { /* keep en */ }
    return String(l).toLowerCase().startsWith("es") ? "es" : "en";
  };
  const t = (key, vars) => {
    const s = (T[lang()][key] ?? T.en[key] ?? key);
    return vars ? s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] ?? m)) : s;
  };

  // ---- pins -----------------------------------------------------------------------------
  const KEY = "pinned_chats", MAX = 60;
  let pinned = []; // ["bot:ID", "group:ID", "huddle:ID", "sprint:ID"], the newest pin first
  const pk = (kind, id) => `${kind}:${id}`;
  MB.pins = {
    has: (kind, id) => pinned.includes(pk(kind, id)),
    // 0, 1, 2 ... for a pinned chat (the newest first), a big number for the rest: sort by it first and the rest of the order is kept.
    rank: (kind, id) => { const i = pinned.indexOf(pk(kind, id)); return i < 0 ? 1e6 : i; },
    list: () => [...pinned],
  };
  const read = (v) => { try { const a = JSON.parse(v || "[]"); return Array.isArray(a) ? a.filter((x) => typeof x === "string").slice(0, MAX) : []; } catch { return []; } };
  const repaint = () => { try { MB.renderSidebar(); } catch (err) { console.error(err); } };
  async function load() {
    try {
      const s = await MB.api("GET", "/api/settings");
      const next = read(s[KEY]);
      if (JSON.stringify(next) !== JSON.stringify(pinned)) { pinned = next; repaint(); }
    } catch { /* no settings yet: nothing is pinned */ }
  }
  async function setPinned(next) {
    const before = pinned;
    pinned = next.slice(0, MAX);
    repaint();
    try { await MB.api("PUT", "/api/settings", { [KEY]: JSON.stringify(pinned) }); }
    catch (e) { pinned = before; repaint(); MB.toast((e && e.message) || t("cantPin"), { kind: "error" }); }
  }
  const togglePin = (kind, id, name) => {
    const k = pk(kind, id);
    if (pinned.includes(k)) { setPinned(pinned.filter((x) => x !== k)); MB.toast(t("unpinned", { name })); }
    else { setPinned([k, ...pinned]); MB.toast(t("pinned", { name })); }
  };
  MB.on("settings", load);
  MB.on("resync", load);
  // A pin of a chat that is gone is simply never shown, and comes back if the chat does.

  // ---- the plus menu ----------------------------------------------------------------------
  // Huddle and Sprint are hidden from this menu (Rob, Nov 25): each keeps its own + in the left list. Set to false to bring them back.
  const HIDE_FROM_PLUS = true;
  const plus = $("new-btn");
  if (plus) { plus.title = t("newMenu"); plus.setAttribute("aria-label", t("newMenu")); } // the button's words come from index.html in English; say them in the page language
  plus?.addEventListener("click", () => {
    const items = [
      { label: t("newChat"), attrs: 'data-new="chat"', onClick: () => (MB.pickBot ? MB.pickBot() : MB.openNewBot()) },
      { label: t("newBot"), attrs: 'data-new="bot"', onClick: () => MB.openNewBot() },
    ];
    if (MB.groups?.start && !MB.groups.off?.()) items.push({ label: t("newGroup"), attrs: 'data-new="group"', onClick: () => MB.groups.start() });
    if (!HIDE_FROM_PLUS && MB.huddles?.start && !MB.huddles.off?.()) items.push({ label: t("newHuddle"), attrs: 'data-new="huddle"', onClick: () => MB.huddles.start() });
    if (!HIDE_FROM_PLUS && MB.rooms?.start && !MB.rooms.off?.()) items.push({ label: t("newSprint"), attrs: 'data-new="sprint"', onClick: () => MB.rooms.start() });
    if (MB.makeNew) items.push(...MB.makeNew.items()); // New doc, and whatever else was added to the list (Sheet, Slides...)
    if (MB.docs?.writeMe) items.push({ label: t("askDoc"), attrs: 'data-new="askdoc"', onClick: () => MB.docs.writeMe() });
    MB.menu(plus, items, { label: t("newMenu"), cls: "k-newmenu" });
  });

  // ---- one menu per chat row --------------------------------------------------------------
  // What a row is: the main Bot has no menu (it cannot be archived or deleted), the others have Pin, Archive and Delete.
  function infoOf(row) {
    if (!row || !row.matches?.(".bot-row.cell")) return null;
    const active = row.classList.contains("active");
    if (row.dataset.gid) { const g = MB.groups?.list?.().find((x) => x.id === row.dataset.gid); return { kind: "group", id: row.dataset.gid, name: g?.name || row.title, active }; }
    if (row.dataset.hid) { const h = MB.huddles?.list?.().find((x) => x.id === row.dataset.hid); return { kind: "huddle", id: row.dataset.hid, name: h?.name || row.title, active }; }
    if (row.dataset.rid) { const r = MB.rooms?.list?.().find((x) => x.id === row.dataset.rid); return { kind: "sprint", id: row.dataset.rid, name: r?.name || row.title, active }; }
    if (row.dataset.id && !row.closest("#sb-recent")) {
      const b = MB.bot(row.dataset.id);
      if (!b || b.primary) return null;
      return { kind: "bot", id: b.id, name: b.name, active, hidden: !!b.hidden };
    }
    return null;
  }
  const fail = (e) => MB.toast((e && e.message) || t("cantDo"), { kind: "error" });

  async function archive(x) {
    if (x.kind === "bot") {
      // A Bot is archived by hiding it: it moves to "Hidden Bots" and keeps everything. Undo puts it back.
      try { await MB.api("PATCH", `/api/bots/${encodeURIComponent(x.id)}`, { hidden: true }); } catch (e) { return void fail(e); }
      const undo = async () => { try { await MB.api("PATCH", `/api/bots/${encodeURIComponent(x.id)}`, { hidden: false }); } catch (e) { fail(e); } };
      if (MB.undoToast) MB.undoToast(t("archivedUndo", { name: x.name }), undo); else MB.toast(t("archivedDone", { name: x.name }));
      return;
    }
    if (x.kind === "sprint") {
      // A Sprint is archived by closing it (the same words as the Sprint page's own question).
      const ok = await MB.confirm({ title: t("closeQ", { name: x.name }), body: t("closeBody"), ok: t("closeOk"), danger: true });
      if (!ok) return;
      try { await MB.api("PATCH", `/api/rooms/${encodeURIComponent(x.id)}`, { status: "done" }); } catch (e) { return void fail(e); }
      MB.toast(t("sprintClosed"));
      if (x.active) MB.removal?.leave();
      return;
    }
    await MB.removal?.archive(x.kind, x.id, x.name, { stay: !x.active });
  }
  async function remove(x) {
    if (x.kind === "bot") return void MB.deleteBot(x.id);
    await MB.removal?.remove(x.kind, x.id, x.name, { stay: !x.active });
  }

  function openRowMenu(row) {
    const x = infoOf(row);
    if (!x) return false;
    const on = MB.pins.has(x.kind, x.id);
    const items = [];
    if (x.kind === "bot" && MB.editBot) items.push({ label: t("editBot"), icon: "edit", attrs: 'data-row="edit"', onClick: () => MB.editBot(x.id) });
    if (!(x.kind === "bot" && x.hidden)) items.push({ label: on ? t("unpin") : t("pin"), icon: "pin", attrs: 'data-row="pin"', onClick: () => togglePin(x.kind, x.id, x.name) });
    if (x.kind === "bot" && x.hidden) items.push({ label: t("show"), icon: "eye", attrs: 'data-row="show"', onClick: () => MB.api("PATCH", `/api/bots/${encodeURIComponent(x.id)}`, { hidden: false }).catch(fail) });
    else items.push({ label: x.kind === "sprint" ? t("closeDots") : t("archive"), icon: "archive", attrs: 'data-row="archive"', onClick: () => archive(x) });
    items.push({ label: t("deleteDots"), icon: "trash", danger: true, attrs: 'data-row="delete"', onClick: () => remove(x) });
    // The list may have been drawn again while the menu was open: put the focus back on the same chat's new row.
    const sel = row.dataset.gid ? `[data-gid="${CSS.escape(row.dataset.gid)}"]` : row.dataset.hid ? `[data-hid="${CSS.escape(row.dataset.hid)}"]` : row.dataset.rid ? `[data-rid="${CSS.escape(row.dataset.rid)}"]` : `[data-id="${CSS.escape(row.dataset.id)}"]`;
    const back = () => { if (!document.activeElement || document.activeElement === document.body) side.querySelector(`.bot-row.cell${sel}`)?.focus({ preventScroll: true }); };
    MB.menu(row, items, { label: t("optionsFor", { name: x.name }), cls: "k-rowmenu", onClose: () => setTimeout(back, 0) });
    return true;
  }

  // Laptop: a three-dots button follows the row under the pointer or the keyboard focus. It is one button for the whole list, so a redraw of
  // the rows never takes it away.
  const dots = document.createElement("button");
  dots.type = "button";
  dots.id = "row-more";
  dots.className = "icon-btn sm row-more";
  dots.hidden = true;
  dots.setAttribute("aria-haspopup", "menu");
  dots.innerHTML = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="5.5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="18.5" cy="12" r="1.2"/></svg>';
  document.body.append(dots);
  let target = null, hideTimer = 0;
  const show = (row) => {
    if (MB.narrow() || !infoOf(row) || row.closest(".app.rail")) return;
    clearTimeout(hideTimer);
    target = row;
    const r = row.getBoundingClientRect(), box = side.getBoundingClientRect();
    if (r.bottom < box.top || r.top > box.bottom) return void hide();
    dots.hidden = false;
    dots.setAttribute("aria-label", t("optionsFor", { name: infoOf(row).name }));
    dots.style.top = `${Math.round(r.top + (r.height - dots.offsetHeight) / 2)}px`;
    dots.style.left = `${Math.round(Math.min(r.right, box.right) - dots.offsetWidth - 8)}px`;
  };
  const hide = () => { clearTimeout(hideTimer); hideTimer = 0; dots.hidden = true; target = null; };
  const soon = () => { clearTimeout(hideTimer); hideTimer = setTimeout(() => { if (document.activeElement !== dots && !dots.matches(":hover")) hide(); }, 250); };
  side.addEventListener("pointerover", (e) => { if (e.pointerType === "touch") return; const row = e.target.closest?.(".bot-row.cell"); if (row && row !== target) show(row); else if (row) clearTimeout(hideTimer); });
  side.addEventListener("pointerleave", soon);
  dots.addEventListener("pointerleave", soon);
  dots.addEventListener("pointerenter", () => clearTimeout(hideTimer));
  side.addEventListener("focusin", (e) => { const row = e.target.closest?.(".bot-row.cell"); if (row) show(row); });
  side.addEventListener("focusout", (e) => { if (e.relatedTarget !== dots) soon(); });
  dots.addEventListener("focusout", soon);
  side.querySelector(".sb-scroll")?.addEventListener("scroll", hide, { passive: true });
  addEventListener("resize", hide);
  dots.addEventListener("click", () => { if (target) openRowMenu(target); });
  dots.addEventListener("keydown", (e) => { if (e.key === "Escape") { const t = target; hide(); t?.focus(); } });

  // Right-click, the Menu key, Shift+F10 and a long press open the same menu from the row itself.
  side.addEventListener("contextmenu", (e) => {
    const row = e.target.closest?.(".bot-row.cell");
    if (!row || !infoOf(row)) return;
    e.preventDefault();
    if (Date.now() - longAt < 700) return; // the long-press timer already opened it
    openRowMenu(row);
  });
  side.addEventListener("keydown", (e) => {
    const row = e.target.closest?.(".bot-row.cell");
    if (!row || e.target !== row) return;
    if (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) { if (openRowMenu(row)) e.preventDefault(); }
  });
  let press = null, longAt = 0;
  side.addEventListener("touchstart", (e) => {
    const row = e.target.closest?.(".bot-row.cell");
    if (!row || !infoOf(row) || e.touches.length !== 1) return;
    const t = e.touches[0];
    press = { x: t.clientX, y: t.clientY, row, timer: setTimeout(() => { press = null; if (openRowMenu(row)) { row._noClick = longAt = Date.now(); if (navigator.vibrate) try { navigator.vibrate(10); } catch { /* not allowed */ } } }, 500) };
  }, { passive: true });
  const cancel = () => { if (press) { clearTimeout(press.timer); press = null; } };
  side.addEventListener("touchmove", (e) => { const t = e.touches[0]; if (press && Math.hypot(t.clientX - press.x, t.clientY - press.y) > 8) cancel(); }, { passive: true });
  side.addEventListener("touchend", cancel);
  side.addEventListener("touchcancel", cancel);
  // The finger that opened the menu must not also open the chat under it.
  side.addEventListener("click", (e) => { const row = e.target.closest?.(".bot-row.cell"); if (row && row._noClick && Date.now() - row._noClick < 900) { e.preventDefault(); e.stopImmediatePropagation(); row._noClick = 0; } }, true);

  // ---- a pinned row says so ---------------------------------------------------------------
  // The rows are drawn by other files, so the mark is put on after each drawing: a class (the pin glyph is style), and a word for a screen reader.
  let queued = false;
  function mark() {
    queued = false;
    for (const row of side.querySelectorAll(".bot-row.cell")) {
      const x = infoOf(row);
      const on = !!x && !(x.kind === "bot" && x.hidden) && MB.pins.has(x.kind, x.id);
      if (row.classList.contains("pinned") !== on) row.classList.toggle("pinned", on);
      if (x) {
        row.setAttribute("aria-haspopup", "menu");
        row.setAttribute("aria-keyshortcuts", "Shift+F10");
      }
      const lbl = row.getAttribute("data-pinlabel");
      if (on && lbl == null) { row.setAttribute("data-pinlabel", "1"); row.setAttribute("aria-description", t("pinnedTop")); }
      else if (!on && lbl != null) { row.removeAttribute("data-pinlabel"); row.removeAttribute("aria-description"); }
    }
  }
  const later = () => { if (!queued) { queued = true; requestAnimationFrame(mark); } };
  new MutationObserver(later).observe(side, { childList: true, subtree: true });
  MB.sidebarPart(later);

  load();
})();
