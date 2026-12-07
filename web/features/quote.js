// Feature: select and reply. Select words in a Bot's message and reply to exactly that text.
// Laptop: a small "Reply" button floats beside the selection. Phone: a Reply strip docks above the message box (Android keeps its own
// Copy bar on the selection, and a page cannot add to it). Each quote is a card above the box; up to 3. A Bot receives the quote as
// lines "Replying to <Name>: “text”" before your words, so no server change is needed; your own bubble shows them as quote cards.
// Group chats: the reply goes to the quoted Bot(s) only, with an "Everyone" switch.
(() => {
  "use strict";
  const { esc } = MB;
  // Every label in one place so it translates in one go.
  const T = { reply: "Reply", replyTo: "Reply to:", said: "said", to: "To", everyone: "Everyone", remove: "Remove quote", about: "About", removeAbout: "Remove the item", jump: "Show in the chat", quoted: "Quoted text", replyToSel: "Reply to selection" };
  const TOTAL = 2000;
  // Per-scope limits: chats keep short quotes (3 of up to 200 characters); another page can register its own (MB.quote.limits("doc:", { cap: 4000, max: 1 })).
  const LIMITS = [];
  const lim = (scope) => LIMITS.find((l) => scope.startsWith(l.prefix)) || { cap: 200, max: 3 }; // a quote is at most 200 characters; quote and typed words together fit the 2000 a message may hold
  const norm = (s) => String(s || "").replace(/[“”]/g, '"').replace(/\s+/g, " ").trim();
  const coarse = () => matchMedia("(pointer: coarse)").matches;
  const ICON = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 14l-5-5 5-5"/><path d="M4 9h10a6 6 0 0 1 6 6v3"/></svg>`;
  const XICON = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>`;

  const chats = new Map(); // scope -> { q: [{ who, authorId, text }], all: bool }
  const st = (scope) => { let s = chats.get(scope); if (!s) chats.set(scope, (s = { q: [], all: false, about: null })); return s; };
  let cur = null, pill = null, dock = null, deferred = new Map(), timer = 0, pointerOnUi = false, down = false, lastSel = 0, flushTimer = 0;

  // ---- reading the selection ----------------------------------------------------------
  function scopeOf(row) {
    if (row.dataset.scope) return row.dataset.scope;
    const host = row.closest("[data-quote-scope]");
    if (host) return host.dataset.quoteScope;
    return row.closest("#messages") && MB.activeBot() ? `bot:${MB.activeBot()}` : "";
  }
  function whoOf(row, scope) {
    if (row.dataset.who) return norm(row.dataset.who).replace(/:/g, " ");
    const f = row.querySelector(".from");
    if (f) { const c = f.cloneNode(true); c.querySelectorAll(".gc-tag").forEach((x) => x.remove()); return norm(c.textContent).replace(/:/g, " "); }
    const id = scope.startsWith("bot:") ? scope.slice(4) : "";
    return (MB.bot(id)?.name || "Bot").replace(/:/g, " ");
  }
  function read() {
    const sel = getSelection();
    if (!sel || !sel.rangeCount || sel.isCollapsed) return null;
    const r = sel.getRangeAt(0);
    const node = r.commonAncestorContainer.nodeType === 1 ? r.commonAncestorContainer : r.commonAncestorContainer.parentElement;
    const bubble = node?.closest(".msg-row.bot:not(.draft-row):not(.thinking-row):not(.work-row) .bubble:not(.question):not(.working-bubble), .vx-m:not(.mine) .vx-mtext, [data-quotable]");
    if (!bubble) return null;
    const row = bubble.matches("[data-quotable]") ? bubble : bubble.closest(".msg-row.bot, .vx-m"), scope = scopeOf(row);
    let text = norm(sel.toString());
    if (!scope || text.length < 2) return null;
    const cap = lim(scope).cap;
    if (text.length > cap) text = text.slice(0, cap).replace(/\s+\S*$/, "") + "…";
    const rects = [...r.getClientRects()].filter((x) => x.width > 1);
    const last = rects[rects.length - 1] || r.getBoundingClientRect();
    return { scope, who: whoOf(row, scope), authorId: row.dataset.author || "", text, bubble, last };
  }

  // ---- the floating button (laptop) and the strip above the box (phone) ------------------
  function hostFor(scope) {
    if (scope.startsWith("groups:")) return document.querySelector(".gc-compose, .vx-compose");
    if (scope.startsWith("bot:")) return document.querySelector("#composer")?.closest(".composer-wrap");
    if (scope.startsWith("huddles:")) return document.querySelector("#hd-page .composer-wrap");
    if (scope.startsWith("rooms:")) return document.querySelector(".rm-compose");
    return document.querySelector(`[data-quote-composer="${CSS.escape(scope)}"]`);
  }
  const boxFor = (scope) => (scope.startsWith("bot:") ? document.querySelector("#input") : hostFor(scope)?.querySelector("textarea"));
  function hide() {
    pill?.remove(); pill = null; dock?.remove(); dock = null;
  }
  // Where the floating button sits: beside the live selection, or beside the bubble when the selection is gone; off screen hides it.
  function place() {
    if (!pill || !cur) return;
    let top, right = cur.bubble.getBoundingClientRect().right;
    const sel = getSelection();
    if (sel && sel.rangeCount && !sel.isCollapsed) { const rs = [...sel.getRangeAt(0).getClientRects()].filter((x) => x.width > 1); const l = rs[rs.length - 1]; if (l) top = l.top; }
    if (top == null) { const b = cur.bubble.getBoundingClientRect(); top = b.bottom - 24; if (!b.width && !b.height) return void hide(); }
    if (top < 56 || top > innerHeight - 56) { pill.style.visibility = "hidden"; return; }
    pill.style.visibility = "";
    const w = pill.offsetWidth;
    let x = right + 10; if (x + w > innerWidth - 8) x = Math.max(8, innerWidth - w - 8);
    pill.style.left = `${x}px`; pill.style.top = `${Math.min(top - 8, innerHeight - 56)}px`;
  }
  // After a redraw the bubble the words came from is a new element: find it again by its text, or let the button go.
  function refind() {
    if (!cur || cur.bubble.isConnected) return !!cur;
    const key = norm(cur.text).replace(/…$/, "").slice(0, 60);
    for (const b of document.querySelectorAll(".msg-row.bot .bubble, .vx-m:not(.mine) .vx-mtext, [data-quotable]")) {
      if (!b.offsetParent) continue;
      const row = b.matches("[data-quotable]") ? b : b.closest(".msg-row.bot, .vx-m");
      if (scopeOf(row) === cur.scope && norm(b.innerText).includes(key)) { cur.bubble = b; return true; }
    }
    cur = null; hide(); return false;
  }
  function show() {
    hide();
    if (!cur || !refind()) return;
    if (coarse()) {
      const host = hostFor(cur.scope);
      if (!host) return;
      dock = document.createElement("div");
      dock.className = "q-dock"; dock.setAttribute("role", "group"); dock.setAttribute("aria-label", T.replyToSel);
      dock.innerHTML = `<span class="q-dq"><b>${esc(T.replyTo)}</b> ${MB.u(cur.text)}</span><button type="button" class="q-go">${ICON}${esc(T.reply)}</button>`;
      host.insertBefore(dock, host.firstChild);
      dock.querySelector(".q-go").addEventListener("click", () => accept());
    } else {
      pill = document.createElement("button");
      pill.type = "button"; pill.id = "q-pill"; pill.className = "q-pill";
      pill.innerHTML = `${ICON}${esc(T.reply)}`;
      document.body.appendChild(pill);
      place();
      pill.addEventListener("click", () => accept());
    }
    // Pressing the button must not clear the selection first.
    for (const el of [pill, dock]) if (el) { el.addEventListener("mousedown", (e) => e.preventDefault()); el.addEventListener("pointerdown", () => { pointerOnUi = true; setTimeout(() => { pointerOnUi = false; }, 700); }); }
  }
  let raf = 0;
  const follow = () => { if (!pill || raf) return; raf = requestAnimationFrame(() => { raf = 0; place(); }); };
  addEventListener("scroll", follow, true); addEventListener("resize", follow);
  function flush() { const fs = [...deferred.values()]; deferred.clear(); for (const f of fs) { try { f(); } catch (e) { console.error(e); } } }
  function release() { clearTimeout(flushTimer); cur = null; hide(); flush(); }
  // Redraws wait while the finger or mouse is down and for 3 seconds after the selection changes; then the chat redraws and the button stays,
  // working from the words already captured (a selection left in a busy chat never freezes it).
  let downAt = 0;
  // scope: the chat that is about to redraw. Words selected in another chat (you switched) are let go, and nothing waits.
  const holding = (scope) => {
    if (!cur) return false;
    if (scope && cur.scope !== scope) { clearTimeout(flushTimer); cur = null; hide(); return false; }
    return (down && Date.now() - downAt < 15000) || Date.now() - lastSel < 3000;
  };
  function later() { clearTimeout(flushTimer); flushTimer = setTimeout(() => { if (down && Date.now() - downAt < 15000) return later(); if (!deferred.size) return; flush(); if (cur) show(); }, 3100); }
  addEventListener("pointerdown", () => { down = true; downAt = Date.now(); }, true);
  addEventListener("pointerup", () => { down = false; }, true);
  addEventListener("pointercancel", () => { down = false; }, true);
  addEventListener("contextmenu", () => { down = false; }, true); addEventListener("blur", () => { down = false; });
  function onSel() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const r = read();
      if (r) { cur = r; lastSel = Date.now(); show(); }
      else if (cur && !pointerOnUi) release();
      pointerOnUi = false;
    }, coarse() ? 160 : 90);
  }
  document.addEventListener("selectionchange", onSel);

  // ---- quotes above the box ------------------------------------------------------------
  function accept(whole) {
    if (!cur) return;
    const s = st(cur.scope), q = { who: cur.who, authorId: cur.authorId, text: cur.text };
    if (!s.q.some((x) => x.text === q.text)) { if (s.q.length >= lim(cur.scope).max) s.q.shift(); s.q.push(q); }
    const scope = cur.scope, range = !whole && getSelection()?.rangeCount ? getSelection().getRangeAt(0).cloneRange() : null, bubble = cur.bubble;
    getSelection()?.removeAllRanges();
    release(); paintCards(scope);
    if (whole || !openInline(scope, range, bubble)) boxFor(scope)?.focus({ preventScroll: true });
  }

  // ---- the small reply box over the message (laptop: under the words; phone: above the keyboard) ----
  // It is only a quick way to fill the real message box: the words go there and the page's own send runs, so limits, To and files all stay the same.
  const MIC = '<svg viewBox="0 0 24 24"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/></svg>';
  const ARROW = '<svg viewBox="0 0 24 24"><path d="M9 14 4 9l5-5"/><path d="M4 9h10a6 6 0 0 1 6 6v3"/></svg>';
  let ir = null, irRange = null;
  function irPlace() {
    if (!ir) return;
    if (coarse()) { ir.style.left = ir.style.top = ""; return; }
    let r = null;
    try { r = irRange && [...irRange.getClientRects()].filter((x) => x.width > 1).pop(); } catch { /* range gone */ }
    if (!r) return;
    if (r.bottom < 56 || r.top > innerHeight - 80) { ir.style.visibility = "hidden"; return; }
    ir.style.visibility = "";
    const w = ir.offsetWidth, h = ir.offsetHeight;
    const left = Math.max(12, Math.min(r.left, innerWidth - w - 12));
    const top = r.bottom + 10 + h > innerHeight - 12 ? Math.max(60, r.top - h - 10) : r.bottom + 10;
    ir.style.left = `${left}px`; ir.style.top = `${top}px`;
  }
  function closeInline() {
    if (!ir) return;
    try { const m = ir.querySelector(".q-ir-in"); if (m?._mic?.stop) m._mic.stop(); } catch { /* not listening */ }
    ir.remove(); ir = null; irRange = null;
    try { CSS.highlights?.delete("q-sel"); } catch { /* no highlight support */ }
  }
  function openInline(scope, range, bubble) {
    closeInline();
    const s = st(scope), target = boxFor(scope);
    if (!target || !s.q.length || !target.form) return false;
    const shown = s.q.slice(-3), group = scope.startsWith("groups:");
    const faces = group && MB.quote.toLine ? MB.quote.toLine(scope) : null;
    const to = group ? `<span>${esc(T.to)}</span> <span>${esc(faces || (s.all ? T.everyone : names(s).join(", ")))}</span>` : ""; // two pieces, so "To" is translated by itself
    ir = document.createElement("form");
    ir.className = "q-ir"; ir.setAttribute("role", "group"); ir.setAttribute("aria-label", T.replyToSel);
    ir.innerHTML = (to ? `<div class="q-ir-to">${to}</div>` : "") +
      shown.map((q) => `<div class="q-ir-q${shown.length > 1 ? " one" : ""}">${MB.u(q.text)}</div>`).join("") +
      `<div class="q-ir-r"><input class="q-ir-in" type="text" enterkeyhint="send" autocomplete="off" placeholder="${esc(T.reply)}" aria-label="${esc(T.reply)}"><button type="button" class="q-ir-b q-ir-mic" aria-label="Voice typing">${MIC}</button><button type="submit" class="q-ir-b q-ir-go" aria-label="${esc(T.reply)}" title="${esc(T.reply)}">${ARROW}</button></div>`;
    document.body.appendChild(ir);
    irRange = range;
    try { if (range && !coarse() && window.Highlight && CSS.highlights) CSS.highlights.set("q-sel", new Highlight(range)); } catch { /* no highlight support */ }
    const input = ir.querySelector(".q-ir-in");
    try { MB.mic?.(input, { button: ir.querySelector(".q-ir-mic"), end: true, form: ir }); } catch { /* no voice here */ }
    if (!ir.querySelector(".q-ir-mic").isConnected || ir.querySelector(".q-ir-mic").hidden) ir.querySelector(".q-ir-mic").remove();
    ir.addEventListener("submit", (e) => {
      e.preventDefault();
      const v = input.value.trim();
      if (!v) { input.focus(); return; }
      target.value = (target.value ? target.value.replace(/\s+$/, "") + " " : "") + v;
      target.dispatchEvent(new Event("input", { bubbles: true }));
      closeInline();
      target.form.requestSubmit();
    });
    ir.addEventListener("keydown", (e) => { if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeInline(); target.focus({ preventScroll: true }); } });
    ir.addEventListener("mousedown", (e) => { if (!e.target.closest("input")) e.preventDefault(); });
    irPlace();
    input.focus({ preventScroll: true });
    return true;
  }
  addEventListener("pointerdown", (e) => { if (ir && !e.target.closest?.(".q-ir, #q-pill, .q-dock")) closeInline(); }, true);
  addEventListener("scroll", () => { if (ir) irPlace(); }, true); addEventListener("resize", () => { if (ir) irPlace(); });
  function names(s) { return [...new Set(s.q.map((x) => x.who))]; }
  function cardsHtml(scope) {
    const s = st(scope);
    const about = s.about ? `<div class="q-card q-about"><span class="q-body"><b>${esc(T.about)}</b><span class="q-t" translate="no">${esc(s.about.title)}</span></span><button type="button" class="q-x" data-q-about-del aria-label="${esc(T.removeAbout)}" title="${esc(T.removeAbout)}">${XICON}</button></div>` : "";
    if (!s.q.length) return about;
    const group = scope.startsWith("groups:");
    const faces = group && MB.quote.toLine ? MB.quote.toLine(scope) : null; // faces tapped in the group: they decide who is asked
    const head = group ? `<div class="q-head"><span class="q-to"><span>${esc(T.to)}</span> <span>${esc(faces || (s.all ? T.everyone : names(s).join(", ")))}</span></span>${faces ? "" : `<button type="button" class="q-all" role="switch" aria-checked="${s.all}" data-q-all>${esc(T.everyone)}<i class="q-sw${s.all ? " on" : ""}"></i></button>`}</div>` : "";
    const cards = s.q.map((q, i) => `<div class="q-card"><button type="button" class="q-body" translate="no" data-q-jump aria-label="${esc(q.who + " " + T.said + ": " + q.text)}" title="${esc(T.jump)}"><b>${esc(q.who)} ${esc(T.said)}</b><span class="q-t">${esc(q.text)}</span></button><button type="button" class="q-x" data-q-del="${i}" aria-label="${esc(T.remove)}" title="${esc(T.remove)}">${XICON}</button></div>`).join("");
    return about + head + cards;
  }
  function paintCards(scope) {
    const host = hostFor(scope);
    if (!host) return;
    let el = host.querySelector(":scope > .q-cards");
    const html = cardsHtml(scope);
    if (!html) { el?.remove(); return; }
    if (!el) { el = document.createElement("div"); el.className = "q-cards"; el.setAttribute("role", "group"); el.setAttribute("aria-label", T.quoted); el.setAttribute("aria-live", "polite"); const dk = host.querySelector(":scope > .q-dock"); host.insertBefore(el, dk ? dk.nextSibling : host.firstChild); }
    el.dataset.scope = scope;
    el.innerHTML = html;
  }
  // The chat on screen changed: show that chat's quotes (or none).
  function refresh(scope) {
    const host = scope && hostFor(scope);
    if (!host) return;
    for (const el of host.querySelectorAll(":scope > .q-cards")) if (el.dataset.scope !== scope) el.remove(); // another chat's quotes in this same box
    paintCards(scope);
  }
  // The Reply icon in a message's row: quotes the whole message (for a keyboard, or a phone where selecting is fiddly).
  document.addEventListener("click", (e) => {
    const b = e.target.closest?.("[data-q-reply]");
    if (!b) return;
    const row = b.closest(".msg-row.bot, .vx-m"), bubble = row?.querySelector(".bubble, .vx-mtext");
    if (!bubble) return;
    const scope = scopeOf(row);
    if (!scope) return;
    let text = norm(bubble.innerText);
    const cap = lim(scope).cap;
    if (text.length > cap) text = text.slice(0, cap).replace(/\s+\S*$/, "") + "…";
    cur = { scope, who: whoOf(row, scope), authorId: row.dataset.author || "", text, bubble, last: bubble.getBoundingClientRect() };
    accept(true); // the whole message: the quote card shows in the message box area at once, no floating panel
  });
  document.addEventListener("click", (e) => {
    const t = e.target.closest?.("[data-q-del],[data-q-all],[data-q-about-del]");
    const cardsEl = e.target.closest?.(".q-cards");
    if (t && cardsEl) {
      const scope = cardsEl.dataset.scope, s = st(scope);
      if (t.hasAttribute("data-q-about-del")) { s.about = null; paintCards(scope); boxFor(scope)?.focus({ preventScroll: true }); return; }
      const del = t.dataset.qDel != null;
      if (del) s.q.splice(Number(t.dataset.qDel), 1); else s.all = !s.all;
      paintCards(scope);
      if (del) boxFor(scope)?.focus({ preventScroll: true }); else document.querySelector(`.q-cards[data-scope="${CSS.escape(scope)}"] [data-q-all]`)?.focus({ preventScroll: true });
      return;
    }
    const j = e.target.closest?.("[data-q-jump]");
    if (j) {
      const c = j.closest(".q-cards");
      if (c) { const i = [...c.querySelectorAll(".q-card")].indexOf(j.closest(".q-card")); jump(st(c.dataset.scope).q[i]?.text, c.dataset.scope); }
      else { const card = j.closest(".q-sent-card"); jump(card?.dataset.qt, ""); }
    }
  });
  // Click a quote: scroll back to the Bot's message and flash it.
  function jump(text, scope) {
    if (!text) return;
    const key = norm(text).replace(/…$/, "").slice(0, 80);
    const hit = [...document.querySelectorAll(".msg-row.bot .bubble, [data-quotable]")].find((b) => b.offsetParent && norm(b.innerText).includes(key));
    if (!hit) return;
    hit.scrollIntoView({ block: "center", behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
    hit.classList.add("q-flash"); setTimeout(() => hit.classList.remove("q-flash"), 1800);
  }
  // Esc in the message box takes the last quote off; Esc anywhere hides the button.
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    if (cur) { getSelection()?.removeAllRanges(); release(); e.preventDefault(); e.stopImmediatePropagation(); return; }
    const ta = e.target;
    if (ta?.tagName !== "TEXTAREA") return;
    const scope = ta.id === "input" ? `bot:${MB.activeBot()}` : ta.closest(".composer-wrap")?.querySelector(":scope > .q-cards")?.dataset.scope;
    if (scope && (st(scope).q.length || st(scope).about)) { if (st(scope).q.length) st(scope).q.pop(); else st(scope).about = null; paintCards(scope); e.preventDefault(); e.stopImmediatePropagation(); } // before the page's own Esc, which would also stop a working Bot
  }, true);

  // ---- sending and showing -------------------------------------------------------------
  // take(scope): the quotes for this send, as { prefix, authors, all }; clears them. peek(scope) leaves them.
  // The Library item a message is about: one line the Bot reads first: About: “Title” (Library <kind>, <id>, <in-app link>).
  const clean = (x, n) => String(x || "").replace(/[“”"\n\r()]/g, " ").replace(/\s+/g, " ").trim().slice(0, n);
  const aboutLine = (a) => `About: “${clean(a.title, 120)}” (Library ${clean(a.kind, 20) || "item"}, ${clean(a.id, 40)}, ${clean(a.link, 120)})\n`;
  const line = (q) => `Replying to ${q.who}: “${q.text}”\n`;
  // typed: the words the person wrote. Where a chat has a size limit the quotes shrink to fit it (one pass, never the typed words);
  // if even short quotes do not fit, fits() says no and the page tells the person before anything is sent.
  const totalOf = (scope) => (scope.startsWith("bot:") ? Infinity : lim(scope).total || TOTAL); // a one-Bot chat has no limit
  function build(scope, s, typed) {
    const qs = s.q.map((x) => ({ ...x }));
    const ab = s.about ? aboutLine(s.about) : "";
    if (!qs.length) return { prefix: ab ? ab + "\n" : "", ok: true };
    const total = totalOf(scope);
    const fixed = ab.length + qs.reduce((n, x) => n + line({ who: x.who, text: "" }).length, 0) + 1 + typed;
    if (fixed + qs.length * 30 > total) return { prefix: "", ok: false };
    const room = Math.floor((total - fixed) / qs.length);
    for (const x of qs) if (x.text.length > room) x.text = x.text.slice(0, Math.max(1, room - 1)) + "…";
    return { prefix: ab + qs.map(line).join("") + "\n", ok: true };
  }
  const fits = (scope, typed) => build(scope, st(scope), typed).ok;
  function peek(scope, typed = 0) { const s = st(scope); const bd = build(scope, s, typed); return { ok: bd.ok, about: s.about ? { ...s.about } : null, items: s.q.map((x) => ({ text: x.text, author: x.who, authorId: x.authorId })), prefix: bd.prefix, authors: [...new Set(s.q.map((x) => x.authorId).filter(Boolean))], all: s.all, count: s.q.length + (s.about ? 1 : 0) }; }
  function take(scope, typed = 0) { const r = peek(scope, typed); const s = st(scope); s.q = []; s.all = false; s.about = null; paintCards(scope); return r; }
  // split(text): the quote lines at the top of a message you sent, and the rest.
  const ABOUT = /^About: “([^“”\n]{1,160})” \(Library ([^,\n]{1,20}), ([^,\n]{1,40}), [^)\n]{0,120}\)(?:\n|[ \t]+|$)/;
  const LINE = /^Replying to ([^:\n]{1,60}): “([^“”\n]*)”(?:\n|[ \t]+|$)/; // a Sprint note flattens the newlines, so a space ends a quote too
  function split(text) {
    text = String(text || "");
    const quotes = []; let rest = text, m;
    if ((m = ABOUT.exec(rest))) { quotes.push({ about: true, who: T.about, text: m[1], kind: m[2], id: m[3] }); rest = rest.slice(m[0].length); }
    while ((m = LINE.exec(rest)) && quotes.length < 6) { quotes.push({ who: m[1], text: m[2] }); rest = rest.slice(m[0].length); }
    if (!quotes.length) return { quotes, rest: text };
    return { quotes, rest: rest.replace(/^\n/, "") };
  }
  function sentHtml(quotes) {
    return quotes.map((q) => q.about ? `<span class="q-sent-card q-sent-about" data-about-id="${esc(q.id)}"><b>${esc(T.about)}</b><span class="q-t">${esc(q.text)}</span></span>` : `<button type="button" class="q-sent-card" data-q-jump data-qt="${esc(q.text)}" aria-label="${esc(q.who + " " + T.said + ": " + q.text)}" title="${esc(T.jump)}"><b>${esc(q.who)} ${esc(T.said)}</b><span class="q-t">${esc(q.text)}</span></button>`).join("");
  }

  // While words are selected the chat must not redraw (a redraw clears the selection). The redraw runs once the selection is let go.
  MB.quote = { setAbout(scope, a) { st(scope).about = a; paintCards(scope); boxFor(scope)?.focus({ preventScroll: true }); }, add(scope, q) { const s = st(scope); s.q.push(q); paintCards(scope); }, fits, tooLong: "Too long with the quotes. Remove a quote or shorten your message.", limits(prefix, o) { LIMITS.push({ prefix, cap: o.cap || 200, max: o.max || 3, total: o.total }); }, T, take, peek, split, sentHtml, refresh, holding, replyButton: () => `<button type="button" title="${esc(T.reply)}" aria-label="${esc(T.reply)}" data-q-reply>${ICON}</button>`, toLine: null, whenFree(fn, key) { deferred.set(key || fn, fn); later(); }, _jump: jump };
})();
