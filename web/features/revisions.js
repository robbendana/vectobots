// Feature: edit and try again. Edit the last message you typed (pencil on a laptop; on a phone tap your message and pick Edit).
// "Try again" sits under the last answer. Both save the old words, and both open one side panel: "Earlier versions".
// The panel sits beside the chat on a wide window, floats over it on a small one, remembers its width, and closes with Esc.
(() => {
  "use strict";
  const { esc } = MB;
  // Every label in one place so it translates in one go.
  const T = {
    edit: "Edit", again: "Try again", title: "Earlier versions", editTitle: "Edit your message", yours: "Your message", save: "Save and ask again", cancel: "Cancel", close: "Close", version: "Version {n}", now: "Current",
    remove: "Remove", removeAsk: "Remove this earlier version?", removeBody: "It cannot be brought back.", removeRead: "Your Bot has already read it.", keep: "Earlier versions are kept until you remove them or clear the chat.",
    none: "No earlier versions yet.", edited: "edited", resize: "Resize the panel", resizeHint: "Drag to resize. Double-click to reset.", closeEsc: "Close (Esc)", saveFail: "Couldn't save that.", againFail: "Couldn't try again.", removeFail: "Couldn't remove it.", keptWords: "Your changes are still here. Press Save, or Cancel to drop them.",
  };
  const PENCIL = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 20h4L19 9l-4-4L4 16z"/><path d="M13.5 6.5l4 4"/></svg>`;
  const REDO = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.6-5.9M20 4v4.5h-4.5"/></svg>`;
  const STACK = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4l8 4-8 4-8-4z"/><path d="M4 12l8 4 8-4M4 16l8 4 8-4"/></svg>`;
  const KEY = "mb.revisions.width", MIN = 280, MAX = 720, DEF = 360;
  const get = (k) => { try { return localStorage.getItem(k); } catch { return null; } };
  const put = (k, v) => { try { localStorage.setItem(k, v); } catch {} };

  let editHead = "", editShown = "", panel = null, forId = 0, forBot = "", editing = false, opener = null, pushed = false, busy = false;

  const chat = (botId) => (MB.chatMessages ? MB.chatMessages(botId) : []);
  const find = (botId, id) => chat(botId).find((m) => m.id === id);
  const width = () => Math.min(MAX, Math.max(MIN, +get(KEY) || DEF));
  const fmt = (at) => (MB.zone ? MB.zone.fmt({ month: "short", day: "numeric", hour: "numeric", minute: "2-digit" }, at) : new Date(at).toLocaleString());
  const plain = (m) => m.role === "bot" && !m.question && !m.held;

  // The same rule the server keeps: the turn is the message you typed and the bubbles its own run wrote (the server sends the list);
  // nothing after them but plain lines of the Bot.
  function lastTurn(botId) {
    const t = MB.bot(botId)?.turn;
    if (!t) return null;
    const list = chat(botId), ask = list.find((m) => m.id === t.ask);
    if (!ask || ask.role !== "user" || !ask.typed || ask.question) return null;
    let at = list.indexOf(ask);
    const replies = [];
    for (const id of t.replies) {
      const i = list.findIndex((m) => m.id === id);
      if (i <= at) return null;
      replies.push(list[i]);
      at = i;
    }
    if (list.slice(list.indexOf(ask) + 1, at + 1).some((m) => m.role === "user" || m.question)) return null; // nothing you wrote, and no card, inside the turn
    if (list.slice(at + 1).some((m) => m.role !== "bot" || m.question)) return null;
    return { ask, replies };
  }
  const idle = (botId) => !MB.bot(botId)?.working;
  const canEdit = (m) => m.role === "user" && idle(m.botId) && lastTurn(m.botId)?.ask === m;
  const canAgain = (m) => plain(m) && !m.error && !!m.text && idle(m.botId) && lastTurn(m.botId)?.replies.slice(-1)[0] === m;

  const api = {
    // Beside your own message: the pencil shows on hover (laptop) when this is the last message you typed.
    editButton: (m) => `${canEdit(m) ? `<button type="button" class="k-ibtn rev-edit" data-rev="edit" aria-label="${T.edit}" title="${T.edit}">${PENCIL}</button>` : ""}${m.versions ? `<button type="button" class="k-btn sm quiet rev-badge" data-rev="versions" title="${T.title}">${T.edited}</button>` : ""}`,
    // In the row under a Bot reply.
    botButtons: (m) => `${canAgain(m) ? `<button type="button" class="k-btn sm quiet rev-again" data-rev="again">${REDO}<span>${T.again}</span></button>` : ""}${m.versions ? `<button type="button" class="k-ibtn rev-versions" data-rev="versions" title="${T.title}" aria-label="${T.title}">${STACK}</button>` : ""}`,
    // On a touch screen: one more row in the menu that opens on your own message.
    pickerEdit: (id, scope) => { const m = scope ? null : find(MB.activeBot(), id); return m && canEdit(m) ? `<button type="button" class="k-mi rev-pick-edit" data-rev="pick-edit" data-id="${id}">${PENCIL}<span>${T.edit}</span></button>` : ""; },
    open: (botId, id, edit) => openFor(botId, id, !!edit),
    close: () => close(),
  };
  MB.revisions = api;

  // ---- the panel --------------------------------------------------------------------------
  function ensure() {
    if (panel) return panel;
    panel = document.createElement("aside");
    panel.id = "rev-panel";
    panel.setAttribute("role", "dialog");
    panel.setAttribute("aria-label", T.title);
    panel.hidden = true;
    (document.querySelector(".app") || document.body).appendChild(panel);
    const grip = document.createElement("div");
    grip.className = "rev-grip";
    grip.tabIndex = 0;
    grip.setAttribute("role", "separator");
    grip.setAttribute("aria-label", T.resize);
    grip.title = T.resizeHint;
    panel.appendChild(grip);
    let w = 0;
    grip.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      grip.setPointerCapture(e.pointerId);
      const move = (ev) => { w = clamp(innerWidth - ev.clientX); panel.style.setProperty("--rev-w", `${w}px`); };
      const up = () => { grip.removeEventListener("pointermove", move); grip.removeEventListener("pointerup", up); if (w) put(KEY, String(w)); };
      grip.addEventListener("pointermove", move);
      grip.addEventListener("pointerup", up);
    });
    grip.addEventListener("dblclick", () => { put(KEY, String(DEF)); panel.style.setProperty("--rev-w", `${DEF}px`); });
    grip.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
      e.preventDefault();
      const v = clamp(width() + (e.key === "ArrowLeft" ? 16 : -16));
      put(KEY, String(v)); panel.style.setProperty("--rev-w", `${v}px`);
    });
    const body = document.createElement("div");
    body.className = "rev-body";
    panel.appendChild(body);
    return panel;
  }
  const clamp = (v) => Math.min(MAX, Math.max(MIN, Math.round(v)));
  const body = () => ensure().querySelector(".rev-body");
  const text = () => document.getElementById("rev-text");

  async function openFor(botId, id, edit) {
    ensure();
    if (panel.hidden) opener = document.activeElement;
    MB.closeAbout?.(); // one side window at a time
    forId = id; forBot = botId; editing = edit; busy = false;
    panel.style.setProperty("--rev-w", `${width()}px`);
    panel.hidden = false;
    if (!pushed) { try { history.pushState({ rev: 1 }, ""); pushed = true; } catch {} }
    await paint();
  }

  async function paint() {
    const m = find(forBot, forId);
    if (!m) return close();
    let list;
    try { list = (await MB.api("GET", `/api/messages/${forId}/versions`)).versions; } catch { list = [{ n: 1, text: m.text, at: m.at, current: true }]; }
    if (panel.hidden) return;
    const mine = m.role === "user", can = mine ? canEdit(m) : false;
    if (editing && !can) editing = false;
    if (editing) { const sp = MB.quote ? MB.quote.split(m.text) : { quotes: [], rest: m.text }; editHead = sp.quotes.length ? m.text.slice(0, m.text.length - sp.rest.length) : ""; editShown = sp.rest; } // the "Replying to" lines are not shown in the box; they are put back when saving
    const who = mine ? T.yours : MB.bot(m.botId)?.name || "";
    const shown = editing ? list.filter((v) => !v.current) : list;
    const rows = shown.slice().reverse().map((v) => `<li class="rev-row${v.current ? " current" : ""}"><div class="rev-meta"><b>${v.current ? T.now : T.version.replace("{n}", v.n)}</b><span>${esc(fmt(v.at))}</span></div><div class="rev-text" translate="no">${esc(v.text).replace(/\n/g, "<br>")}</div>${v.current ? "" : `<button type="button" class="k-btn sm danger rev-rm" data-rev="remove" data-v="${v.id}">${T.remove}</button>`}</li>`).join("");
    body().innerHTML = `<header class="rev-head"><div><h2>${editing ? T.editTitle : T.title}</h2><p class="rev-who">${esc(who)}</p></div><button type="button" class="k-ibtn rev-x" data-rev="close" aria-label="${T.close}" title="${T.closeEsc}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg></button></header>
      ${editing ? `<div class="rev-edit-box"><textarea id="rev-text" class="k-field" rows="6" aria-label="${T.edit}">${esc(editShown)}</textarea><div class="rev-actions"><button type="button" class="k-btn primary" data-rev="save">${T.save}</button><button type="button" class="k-btn" data-rev="cancel">${T.cancel}</button></div></div>`
        : can ? `<div class="rev-actions"><button type="button" class="k-btn" data-rev="start">${PENCIL}<span>${T.edit}</span></button></div>`
        : canAgain(m) ? `<div class="rev-actions"><button type="button" class="k-btn" data-rev="again-now">${REDO}<span>${T.again}</span></button></div>` : ""}
      ${editing && list.length < 2 ? "" : `${list.length > 1 ? "" : `<p class="rev-none">${T.none}</p>`}${editing ? `<h3 class="rev-sub">${T.title}</h3>` : ""}<ol class="rev-list">${rows}</ol><p class="rev-note">${T.keep}</p>`}`;
    const t = text();
    if (t) { t.focus(); t.setSelectionRange(t.value.length, t.value.length); } else body().querySelector(".rev-x")?.focus({ preventScroll: true });
  }

  function close(fromBack) {
    if (!panel || panel.hidden) return;
    panel.hidden = true;
    forId = 0; editing = false;
    if (pushed) { pushed = false; if (!fromBack && history.state && history.state.rev) { try { history.back(); } catch {} } }
    if (opener && document.contains(opener)) opener.focus({ preventScroll: true });
    opener = null;
  }

  async function post(path, fail) {
    if (busy) return false;
    busy = true;
    try { await MB.api("POST", path.url, path.body || {}); return true; } catch (err) { MB.toast(err.message || fail, { kind: "error" }); return false; } finally { busy = false; }
  }
  async function save() {
    const t = text();
    const v = t ? t.value.trim() : "";
    if (!v) return;
    const m = find(forBot, forId);
    if (m && editHead + v === m.text) { editing = false; return void paint(); }
    document.querySelectorAll("#rev-panel [data-rev=save]").forEach((b) => (b.disabled = true));
    if (await post({ url: `/api/messages/${forId}/edit`, body: { text: editHead + v } }, T.saveFail)) close(); else document.querySelectorAll("#rev-panel [data-rev=save]").forEach((b) => (b.disabled = false)); // keep the box and the typed words
  }
  async function again(id) {
    document.querySelectorAll(`[data-rev=again], [data-rev=again-now]`).forEach((b) => (b.disabled = true));
    if (await post({ url: `/api/messages/${id}/retry` }, T.againFail)) { if (panel && !panel.hidden) close(); }
    else document.querySelectorAll(`[data-rev=again], [data-rev=again-now]`).forEach((b) => (b.disabled = false));
  }
  async function remove(vid) {
    if (!(await MB.confirm({ title: T.removeAsk, body: (find(forBot, forId)?.role === "user" ? `${T.removeBody} ${T.removeRead}` : T.removeBody), ok: T.remove, danger: true }))) return;
    try { await MB.api("DELETE", `/api/messages/${forId}/versions/${vid}`); } catch (err) { MB.toast(err.message || T.removeFail, { kind: "error" }); }
    paint();
  }

  // ---- clicks and keys --------------------------------------------------------------------
  document.addEventListener("click", (e) => {
    const b = e.target.closest("[data-rev]");
    if (!b || b.disabled) return;
    const act = b.dataset.rev, row = b.closest(".msg-row");
    if (act === "close") return close();
    if (act === "cancel") { editing = false; return void paint(); }
    if (act === "start") { editing = true; return void paint(); }
    if (act === "save") return void save();
    if (act === "again-now") return void again(forId);
    if (act === "remove") return void remove(+b.dataset.v);
    if (act === "pick-edit") { document.getElementById("react-picker")?.remove(); return void openFor(MB.activeBot(), +b.dataset.id, true); }
    if (!row) return;
    const id = +row.dataset.id, botId = MB.activeBot();
    if (act === "edit") return void openFor(botId, id, true);
    if (act === "versions") return void openFor(botId, id, false);
    if (act === "again") return void again(id);
  });
  // Esc closes the panel, but only when nothing sits on top of it (a menu, a picker, a question).
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && panel && !panel.hidden) {
      if (document.querySelector("#react-picker, .k-dialog, .k-menu, .mb-menu")) return;
      // Typed words are never thrown away by Esc: it only leaves the box and says so. Cancel drops them.
      if (editing && text() && text().value !== editShown) { e.stopImmediatePropagation(); e.preventDefault(); text().blur(); MB.toast(T.keptWords); return; }
      e.stopImmediatePropagation(); e.preventDefault(); close(); return;
    }
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && e.target.id === "rev-text") { e.preventDefault(); save(); }
  }, true);
  // The phone's Back button closes it.
  addEventListener("popstate", () => { if (pushed) { pushed = false; close(true); } });
  // Another page or another chat opens: the panel belongs to the one you left.
  MB.on?.("open", () => close());
  const view = document.getElementById("view");
  if (view) new MutationObserver(() => { if (!view.hidden) close(); }).observe(view, { attributes: true, attributeFilter: ["hidden"] });
  // A change from the server (the new words, the new answer) redraws an open panel.
  MB.on?.("message", (e) => { if (panel && !panel.hidden && e.message && e.message.botId === forBot && !editing) paint(); });
})();
