// The laptop shell: the open / thin menu with its pin, names on hover in the thin strip, drag handles on side panes, and the live-call mark.
// It decorates what app.js draws; it never draws chats, Bots or pages itself. Laptop only (761 px and up); the phone keeps its bottom tabs.
(() => {
  "use strict";
  const { esc } = MB;
  const $ = (id) => document.getElementById(id);
  const app = document.querySelector(".app");
  const sidebar = $("sidebar");
  if (!app || !sidebar) return;
  const wide = matchMedia("(min-width: 761px)");
  const store = {
    get(k) { try { return localStorage.getItem(k); } catch { return null; } },
    set(k, v) { try { localStorage.setItem(k, v); } catch { /* private window */ } },
  };

  // ---- the menu: open by default in the main app; the choice is remembered on this device ----
  const MKEY = "vb-menu";
  const isThin = () => store.get(MKEY) === "thin";
  MB.menuThin = isThin;
  // While the Code page is open the strip is thin (layout rule 1 for VectoCode). The person's own choice is never written; leaving Code gives it back.
  let codeOpen = false, wasCode = false;
  const inCode = () => MB.state.view === "code";
  function enforceCode() {
    const now = inCode();
    if (now && wide.matches) {
      const want = !codeOpen;
      if (app.classList.contains("rail") !== want) app.classList.toggle("rail", want);
    } else if (wasCode && !now) {
      codeOpen = false;
      MB.syncRail?.();
    }
    wasCode = now;
  }
  const pin = document.createElement("button");
  pin.type = "button";
  pin.id = "menu-pin";
  pin.className = "icon-btn sm menu-pin";
  pin.innerHTML = '<svg class="i mp-open" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 6l-6 6 6 6"/></svg><svg class="i mp-shut" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>';
  $("search-btn")?.after(pin);
  function paintPin() {
    const thin = app.classList.contains("rail");
    pin.setAttribute("aria-label", thin ? "Open the menu" : "Make menu thin");
    pin.setAttribute("aria-pressed", String(thin));
    pin.title = thin ? "Open the menu" : "Make menu thin";
  }
  pin.addEventListener("click", () => {
    // In Code the strip is thin by default; the pin opens it for this visit only and never changes the choice kept for the rest of the app.
    if (inCode() && wide.matches) { codeOpen = !codeOpen; enforceCode(); paintPin(); hideTip(); return; }
    store.set(MKEY, isThin() ? "open" : "thin");
    MB.syncRail?.();
    paintPin();
    hideTip();
  });
  new MutationObserver(() => { enforceCode(); paintPin(); }).observe(app, { attributes: true, attributeFilter: ["class"] });
  const vtitle = $("view-title"); if (vtitle) new MutationObserver(enforceCode).observe(vtitle, { childList: true, characterData: true, subtree: true });
  paintPin();

  // ---- hidden: the whole menu goes away (more room for documents). A 44 px strip keeps one button to bring it back; the state before is remembered. ----
  const PKEY = "vb-menu-prev";
  const EYE_PANEL = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="3.5" y="4.5" width="17" height="15" rx="2.5"/><path d="M9.5 4.5v15"/></svg>';
  const strip = document.createElement("div");
  strip.className = "menu-strip";
  strip.id = "menu-strip";
  strip.innerHTML = `<button type="button" class="icon-btn sm" id="menu-show" title="Show the menu" aria-label="Show the menu">${EYE_PANEL}<span class="show-dot" aria-hidden="true"></span></button>
    <span class="show-label" id="menu-show-word" aria-hidden="true">Menu</span>
    <button type="button" class="strip-call" id="strip-call" hidden title="Return to the call" aria-label="Return to the call"><span class="mc-ico"></span></button>`;
  app.prepend(strip);
  const hide = document.createElement("button");
  hide.type = "button";
  hide.id = "menu-hide";
  hide.className = "menu-hide";
  hide.title = "Hide the menu";
  hide.setAttribute("aria-label", "Hide the menu");
  hide.innerHTML = EYE_PANEL;
  sidebar.appendChild(hide);
  function setMenu(state) {
    if (state === "hidden") { const cur = store.get(MKEY); store.set(PKEY, cur === "thin" ? "thin" : "open"); }
    store.set(MKEY, state);
    MB.syncRail?.();
    hideTip();
    (state === "hidden" ? $("menu-show") : state === "thin" ? $("menu-pin") : $("menu-hide"))?.focus({ preventScroll: true });
  }
  hide.addEventListener("click", () => setMenu("hidden"));
  $("menu-show-word").addEventListener("click", () => $("menu-show").click()); // the word beside the icon is part of the same button to a mouse
  $("menu-show").addEventListener("click", () => setMenu(store.get(PKEY) === "thin" ? "thin" : "open"));
  // While the menu is hidden, two things must stay visible: that something waits for Rob (a dot on Show) and that a call is open (the phone tile under Show).
  const showBtn = $("menu-show");
  let dotQ = false;
  function paintDot() {
    dotQ = false;
    const need = !!document.querySelector("#mb-nav .mb-nav-badge, #wall-box .cell.s-needs, #wall-box .cell.s-failed");
    if (showBtn.classList.contains("has-need") !== need) {
      showBtn.classList.toggle("has-need", need);
      showBtn.setAttribute("aria-label", need ? "Show the menu, something needs you" : "Show the menu");
    }
  }
  const askDot = () => { if (!dotQ) { dotQ = true; requestAnimationFrame(paintDot); } };
  for (const id of ["mb-nav", "wall-box"]) { const n = $(id); if (n) new MutationObserver(askDot).observe(n, { childList: true, subtree: true, attributes: true, attributeFilter: ["class"] }); }
  paintDot();
  addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key === "\\" && wide.matches) { e.preventDefault(); if (store.get(MKEY) === "hidden") $("menu-show").click(); else hide.click(); }
  });

  // ---- names on hover: only while the menu is thin ----
  let tip = null;
  let bare = null; // the button whose browser tip is held back while our own name tag shows (two tags at once looked doubled)
  function hideTip() { tip?.remove(); tip = null; if (bare?.el.isConnected && !bare.el.title) bare.el.title = bare.title; bare = null; }
  sidebar.addEventListener("mouseover", (e) => {
    if (!app.classList.contains("rail")) return;
    const t = e.target.closest("button, [data-id]");
    if (!t || !sidebar.contains(t)) return;
    const name = t.getAttribute("aria-label") || t.getAttribute("data-name") || t.querySelector(".name")?.textContent || t.querySelector(".mb-nav-title")?.textContent || t.title;
    if (!name) return;
    hideTip();
    if (t.title) { bare = { el: t, title: t.title }; t.removeAttribute("title"); }
    tip = document.createElement("div");
    tip.className = "sb-tip";
    tip.setAttribute("role", "presentation");
    tip.textContent = name.trim();
    document.body.appendChild(tip);
    const r = t.getBoundingClientRect();
    tip.style.left = `${r.right + 8}px`;
    tip.style.top = `${r.top + r.height / 2 - tip.offsetHeight / 2}px`;
  });
  sidebar.addEventListener("mouseout", (e) => { if (!e.relatedTarget || !sidebar.contains(e.relatedTarget)) hideTip(); });
  sidebar.addEventListener("click", hideTip);
  addEventListener("keydown", (e) => { if (e.key === "Escape") hideTip(); });

  // ---- drag handles on side panes ----
  const MIN = 300, MAX = 660;
  // The widest a pane may be: the real room, which is the window minus the menu minus 360 px for the chat (and the 24 px of gaps), never over 660.
  const maxFor = (pane) => {
    const sb = app.classList.contains("menu-hidden") ? $("menu-strip") : document.querySelector(".sidebar");
    const menu = sb && sb.offsetWidth ? sb.getBoundingClientRect().right : 0;
    return Math.max(MIN, Math.min(MAX, Math.floor(innerWidth - menu - 24 - 360 - (pane._reserve ? pane._reserve() : 0))));
  };
  const clamp = (pane, w) => Math.max(MIN, Math.min(maxFor(pane), Math.round(w)));
  function applyWidth(pane, w) {
    const host = pane._grid || pane;
    pane.setAttribute("data-w", "");
    host.style.setProperty("--pw", `${w}px`);
    pane._grip?.setAttribute("aria-valuenow", String(w));
  }
  function addGrip(pane, key, o = {}) {
    if (!pane || pane._grip) return;
    pane._grid = o.grid || null;
    pane._reserve = o.reserve || null; // width of other panes beside it (the Team pane on the Code page), so the chat keeps its 360 px
    pane.classList.add("pane-host");
    const grip = document.createElement("div");
    grip.className = "pane-grip";
    grip.setAttribute("role", "separator");
    grip.setAttribute("aria-orientation", "vertical");
    grip.setAttribute("aria-label", `Resize ${o.label || "panel"}`);
    grip.tabIndex = 0;
    grip.setAttribute("aria-valuemin", String(MIN));
    grip.setAttribute("aria-valuemax", String(MAX));
    pane.prepend(grip);
    pane._grip = grip;
    const sk = `vb-pane-${key}`;
    const saved = Number(store.get(sk));
    if (saved >= MIN) applyWidth(pane, clamp(pane, saved)); else grip.setAttribute("aria-valuenow", String(Math.round(pane.getBoundingClientRect().width) || 340));
    const cur = () => Math.round(pane.getBoundingClientRect().width);
    const set = (w, keep) => { w = clamp(pane, w); applyWidth(pane, w); if (keep) store.set(sk, String(w)); };
    grip.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      const x0 = e.clientX, w0 = cur();
      grip.setPointerCapture(e.pointerId);
      grip.classList.add("drag");
      document.body.classList.add("pane-drag");
      const move = (ev) => set(w0 + (x0 - ev.clientX));
      const up = () => {
        grip.removeEventListener("pointermove", move);
        grip.removeEventListener("pointerup", up);
        grip.removeEventListener("pointercancel", up);
        grip.classList.remove("drag");
        document.body.classList.remove("pane-drag");
        set(cur(), true);
      };
      grip.addEventListener("pointermove", move);
      grip.addEventListener("pointerup", up);
      grip.addEventListener("pointercancel", up);
    });
    grip.addEventListener("keydown", (e) => {
      const step = e.shiftKey ? 48 : 16;
      if (e.key === "ArrowLeft") { e.preventDefault(); set(cur() + step, true); }
      else if (e.key === "ArrowRight") { e.preventDefault(); set(cur() - step, true); }
      else if (e.key === "Home") { e.preventDefault(); set(MIN, true); }
      else if (e.key === "End") { e.preventDefault(); set(maxFor(pane), true); }
    });
    grip.addEventListener("dblclick", () => {
      pane.removeAttribute("data-w");
      (pane._grid || pane).style.removeProperty("--pw");
      try { localStorage.removeItem(sk); } catch { /* fine */ }
    });
  }
  // For pages drawn later (the Artifacts pane of Code): MB.paneGrip(pane, key, { label, grid }) gives the pane the same drag handle, arrow keys and remembered width.
  MB.paneGrip = (pane, key, o) => addGrip(pane, key, o);
  addGrip($("screen"), "screen", { label: "Bot screen" });
  addGrip($("details"), "about", { label: "About panel" });
  // Panes that are drawn later (a board's comment panel, a file's review rail) get their handle when they appear.
  function scan(root) {
    if (!wide.matches) return;
    const bv = root.querySelector?.(".bv-panel");
    if (bv) addGrip(bv, "board-panel", { label: "comments" });
    const rv = root.querySelector?.(".rv-rail");
    if (rv && rv.closest(".rv-layout")) addGrip(rv, "review", { label: "review panel", grid: rv.closest(".rv-layout") });
  }
  new MutationObserver((list) => { for (const m of list) for (const n of m.addedNodes) if (n.nodeType === 1) scan(n); }).observe(document.body, { childList: true, subtree: true });
  scan(document.body);
  // A remembered width is clamped again whenever the window or the menu changes size.
  const reclamp = () => {
    for (const p of document.querySelectorAll(".pane-host[data-w]")) {
      const w = parseInt((p._grid || p).style.getPropertyValue("--pw"), 10);
      if (w && clamp(p, w) !== w) applyWidth(p, clamp(p, w));
    }
  };
  addEventListener("resize", reclamp);
  MB.paneReclamp = reclamp;
  const appEl = document.querySelector(".app");
  if (appEl) new MutationObserver(reclamp).observe(appEl, { attributes: true, attributeFilter: ["class"] });

  // ---- a live call ----
  // The voice work calls MB.setCall({ botId, name, since }) when a call starts and MB.setCall(null) when it ends. The menu shows it in three
  // places: a green dot on the Bot's face (thin strip), a green row at the top of the open menu, and a green bar above the tabs on a phone.
  // Clicking any of them asks the call screen to open: document gets a "vb-call-open" event with { botId }.
  const PHONE = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9.5"/><path d="M7 10.5v3M9.5 8.5v7M12 6.5v11M14.5 8.5v7M17 10.5v3"/></svg>';
  const MIC = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="3.5" width="6" height="11" rx="3"/><path d="M5.5 11.5a6.5 6.5 0 0013 0M12 18v3"/></svg>';
  const MIC_OFF = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="3.5" width="6" height="11" rx="3"/><path d="M5.5 11.5a6.5 6.5 0 0013 0M12 18v3M4 4l16 16"/></svg>';
  const HANG = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M3.5 14.5c5-4.5 12-4.5 17 0l-2 2.5-3-1.5v-2.2a10 10 0 00-7 0v2.2L5.5 17z"/></svg>';
  // One call block, in the open menu (above Apps / Vault / Settings is the layout's place for it; at the top of the list it is the first thing seen) and above the phone tabs:
  // the face, the name, the time and a live level; Mute and Hang up are their own buttons. The thin strip keeps one phone tile.
  const callBlock = (cls) => {
    const d = document.createElement("div");
    d.className = cls;
    d.hidden = true;
    d.setAttribute("role", "group");
    d.innerHTML = `<button type="button" class="mc-open"><span class="mc-ico">${PHONE}</span><span class="mc-face"></span><span class="mc-tt"><span class="mc-t"></span><span class="mc-sub"><span class="mc-time mono"></span><span class="mc-lvl" aria-hidden="true"><u></u></span></span></span></button>
      <button type="button" class="mc-b mc-mute" aria-label="Mute" aria-pressed="false" title="Mute">${MIC}</button>
      <button type="button" class="mc-b mc-end" aria-label="Hang up" title="Hang up">${HANG}</button>`;
    return d;
  };
  const row = callBlock("menu-call");
  $("mb-nav")?.prepend(row);
  const bar = callBlock("phone-call");
  $("tabbar")?.before(bar);
  const stripCall = $("strip-call");
  stripCall.querySelector(".mc-ico").innerHTML = PHONE;
  let call = null, tick = 0, unbinds = [];
  const clock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
  const setText = (el, t) => { if (el && el.textContent !== t) el.textContent = t; };
  const setAttr = (el, k, v) => { if (el.getAttribute(k) !== v) el.setAttribute(k, v); };
  // The cell of the Bot in the call, if it is in the list (a hidden Bot or an unknown id has none, and that is fine).
  const callCells = () => (call && call.botId ? [...document.querySelectorAll(`.cell[data-id="${CSS.escape(call.botId)}"]`)] : []);
  function paintCall() {
    row.hidden = bar.hidden = !call;
    stripCall.hidden = !call;
    const mine = new Set(callCells());
    document.querySelectorAll(".cell.in-call").forEach((c) => { if (!mine.has(c)) c.classList.remove("in-call"); });
    if (!call) return;
    const label = `Call with ${call.name || "a Bot"}`;
    const s = Math.max(0, (Date.now() - (call.since || Date.now())) / 1000);
    const bot = call.botId && MB.bots ? MB.bots().find((b) => b.id === call.botId) : null;
    for (const el of [row, bar]) {
      setText(el.querySelector(".mc-t"), call.name || "A Bot");
      setText(el.querySelector(".mc-time"), clock(s));
      const open = el.querySelector(".mc-open");
      setAttr(open, "aria-label", `${label}, ${clock(s)}. Return to the call`);
      setAttr(open, "title", label);
      const face = el.querySelector(".mc-face");
      const key = bot ? `${bot.id}|${bot.color}|${bot.shape}` : "";
      if (face.dataset.k !== key) { face.dataset.k = key; face.innerHTML = bot && MB.faceHtml ? MB.faceHtml(bot, 30, "idle", { still: true, dot: false, fixed: true }) : ""; }
      el.classList.toggle("has-face", !!bot);
      const m = el.querySelector(".mc-mute");
      m.setAttribute("aria-pressed", String(!!call.muted));
      setAttr(m, "aria-label", call.muted ? "Unmute microphone" : "Mute");
      setAttr(m, "title", call.muted ? "Unmute microphone" : "Mute");
      const want = call.muted ? "off" : "on";
      if (m.dataset.m !== want) { m.dataset.m = want; m.innerHTML = call.muted ? MIC_OFF : MIC; }
    }
    mine.forEach((c) => { if (!c.classList.contains("in-call")) c.classList.add("in-call"); });
  }
  MB.setCall = (c) => {
    const was = !!call;
    call = c && typeof c === "object" ? { botId: c.botId || "", name: c.name || "", since: c.since || Date.now(), muted: !!c.muted } : null;
    clearInterval(tick);
    if (call) tick = setInterval(paintCall, 1000);
    if (call && !was && MB.bindCallLevel) unbinds = [row, bar].map((el) => MB.bindCallLevel(el.querySelector(".mc-lvl")));
    if (!call) { unbinds.forEach((u) => u && u()); unbinds = []; }
    paintCall();
  };
  MB.getCall = () => call;
  const openCall = () => { if (call) document.dispatchEvent(new CustomEvent("vb-call-open", { detail: { botId: call.botId } })); };
  stripCall.addEventListener("click", openCall);
  for (const el of [row, bar]) {
    el.querySelector(".mc-open").addEventListener("click", openCall);
    // A group talk answers first; with none on, the one-Bot call does.
    el.querySelector(".mc-mute").addEventListener("click", () => { if (!(MB.talkMute && MB.talkMute())) MB.callMute?.(); });
    el.querySelector(".mc-end").addEventListener("click", () => { if (!(MB.talkEnd && MB.talkEnd())) MB.callEnd?.(); });
  }
  // The Bot list redraws itself; keep the dot on the right face. Watches only the Bot lists (never the call row, whose text we write),
  // repaints at most once a frame, and only when a matching cell is missing its mark, so it can never feed itself.
  let queued = false;
  const lists = $("wall-box");
  if (lists) new MutationObserver(() => {
    if (queued || !call) return;
    if (!callCells().some((c) => !c.classList.contains("in-call"))) return;
    queued = true;
    requestAnimationFrame(() => { queued = false; paintCall(); });
  }).observe(lists, { childList: true, subtree: true });

  // ---- Code: where VectoCode lives. Rob (Nov 22): the row is named VectoCode; (Nov 23) its icon is the standard code sign </>; visible at the very TOP of the left list, above Chats, on the laptop (open and thin) and on the phone's Bots page. The page is a short note until it is built. ----
  // Rob (Nov 23, later): the plain, standard code sign every app uses, </> (left chevron, slash, right chevron), nothing custom.
  // The same drawing is MB.CODE_ICON_PATHS, which features/code.js reuses, so the two can never drift apart.
  const CODE_ICON_PATHS = '<rect x="3.5" y="4" width="17" height="16" rx="3.5"/><path d="m9.2 10-2 2 2 2"/><path d="m14.8 10 2 2-2 2"/><path d="m12.9 9-1.8 6"/>';
  MB.CODE_ICON_PATHS = CODE_ICON_PATHS;
  const CODE_ICON = `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${CODE_ICON_PATHS}</svg>`;
  // The VectoCode page itself (the view with id "code") is drawn by features/code.js.
  const codeRow = document.createElement("button");
  codeRow.type = "button";
  codeRow.id = "code-row";
  codeRow.className = "code-row";
  codeRow.setAttribute("aria-label", "VectoCode");
  codeRow.title = "VectoCode";
  codeRow.innerHTML = `<span class="cr-ico">${CODE_ICON}</span><span class="cr-t">VectoCode</span>`;
  $("mb-nav")?.prepend(codeRow);
  codeRow.addEventListener("click", () => MB.openView("code"));
  const paintCode = () => codeRow.classList.toggle("active", MB.state.view === "code");
  const vt = $("view-title"); if (vt) new MutationObserver(paintCode).observe(vt, { childList: true, characterData: true, subtree: true });
  new MutationObserver(paintCode).observe(app, { attributes: true, attributeFilter: ["class"] });
  paintCode();
})();


// ======== Free and Pro (to leave it out, delete from here to the end of the file; and the block at the end of shell.css) ========
// MegaBots feature: Free and Pro (the web side). One small Pro badge for locked things, one upgrade sheet, the Plan page in Settings,
// a one-line plan strip in the left column, and the asleep Bots greyed in the list. Everything comes from GET /api/license.
// The server decides what is Pro (402 "X is part of Pro."); this file only shows it kindly. Every visible word is in T (English and Mexican Spanish).
// To leave it out: delete this marked block, the marked block at the end of shell.css, and the Plan line in app.js SET_PAGES.
(() => {
  "use strict";
  const esc = (x) => MB.esc(x);

  const T = {
    en: {
      pro: "Pro", plan: "Plan", planLead: "What you have today, and what Pro adds.",
      // plan in plain words
      planTrial: "Pro trial: {n} left", planTrialToday: "Pro trial: last day", dayOne: "1 day", dayMany: "{n} days",
      planPro: "Pro", planFounding: "Founding member", planFinal: "Final key", planOwner: "Owner: this is your own server", planFree: "Free", planReward: "Pro (invite bonus)",
      freeLine: "On Free the team sleeps with one Bot awake, and nothing is deleted. Wake the team any time with Pro.",
      proLine: "The whole team is awake. If Pro ever ends, one Bot stays awake and nothing is deleted.",
      trialLine: "Every part of Pro is on during the trial. After it, one Bot stays awake and nothing is deleted.",
      ownerLine: "Everything is on. No key needed here.", ownOnly: "This is your own server. Everything is on.",
      // strip
      stripTrial: "Pro trial: {n} left", stripFree: "Free plan. {bot} is awake, the others sleep.", wake: "Wake the team", asleep: "Asleep",
      // the seven lines on the sheet
      f1: "The whole team awake, not one Bot", f2: "Huddles and Sprints", f3: "Routines on a schedule, and Bots that watch for things",
      f4: "Overnight thinking and Boards that refresh by themselves", f5: "Your Bot can see your screen and use a browser",
      f6: "More than one AI sign-in, email account and calendar", f7: "Picture, video and voice services, and your own apps",
      // sheet
      sheetTitle: "Pro", sheetLead: "Pro keeps the whole team working while you are away.", adds: "What Pro adds",
      monthly: "Monthly", yearly: "Yearly", founding: "Founding member", perMonth: "{p} a month", perYear: "{p} a year", foundingNote: "Locked while you stay",
      checkoutSoon: "Checkout opens soon", pay: "Choose", haveKey: "I have a key", keyPh: "Paste your key", saveKey: "Use this key", saving: "Checking...",
      keyDone: "Key saved.", close: "Close", freeStays: "Free stays free. Nothing is deleted if you do not upgrade.",
      // plan page
      yourPlan: "Your plan", key: "License key", keyEnds: "Ends in {n}", noKey: "No key on this server", removeKey: "Remove key",
      removeAsk: "Remove the key?", removeBody: "This server goes back to the trial or Free. Nothing is deleted.", removeYes: "Remove key",
      cancel: "Cancel", removed: "Key removed.",
      move: "Move to a new server", moveSub: "Frees this key so it works on your new server.", moveBtn: "Move", moveAsk: "Move the key to a new server?",
      moveBody: "This server lets go of the key. Enter it on the new server to continue.", moveDone: "Done. The key is free to use on your new server.",
      awake: "Bot that stays awake on Free", awakeSub: "The other Bots sleep on Free. Nothing is deleted.", awakeSaved: "Saved.",
      invite: "Invite link", inviteSub: "A friend who joins gets a 30-day trial.", copy: "Copy", copied: "Copied", makeInvite: "Make a code",
      foundingLeft: "Founding places left: {n}", foundingLeftSub: "Founding members keep their price while they stay.",
      wrong: "Something went wrong. Try again.",
    },
    es: {
      pro: "Pro", plan: "Plan", planLead: "Lo que tienes hoy y lo que agrega Pro.",
      planTrial: "Prueba de Pro: faltan {n}", planTrialToday: "Prueba de Pro: último día", dayOne: "1 día", dayMany: "{n} días",
      planPro: "Pro", planFounding: "Miembro fundador", planFinal: "Clave final", planOwner: "Dueño: este es tu propio servidor", planFree: "Gratis", planReward: "Pro (bono por invitar)",
      freeLine: "En Gratis el equipo duerme y queda un Bot despierto. No se borra nada. Despierta al equipo cuando quieras con Pro.",
      proLine: "Todo el equipo está despierto. Si Pro termina, queda un Bot despierto y no se borra nada.",
      trialLine: "Durante la prueba todo Pro está activo. Después queda un Bot despierto y no se borra nada.",
      ownerLine: "Todo está activo. Aquí no hace falta clave.", ownOnly: "Este es tu propio servidor. Todo está activo.",
      stripTrial: "Prueba de Pro: faltan {n}", stripFree: "Plan Gratis. {bot} está despierto, los demás duermen.", wake: "Despertar al equipo", asleep: "Dormido",
      f1: "Todo el equipo despierto, no solo un Bot", f2: "Huddles y Sprints", f3: "Rutinas con horario y Bots que vigilan",
      f4: "Pensar de noche y Tableros que se actualizan solos", f5: "Tu Bot puede ver tu pantalla y usar un navegador",
      f6: "Más de un inicio de sesión de IA, cuenta de correo y calendario", f7: "Servicios de imagen, video y voz, y tus propias apps",
      sheetTitle: "Pro", sheetLead: "Pro mantiene a todo el equipo trabajando mientras no estás.", adds: "Lo que agrega Pro",
      monthly: "Mensual", yearly: "Anual", founding: "Miembro fundador", perMonth: "{p} al mes", perYear: "{p} al año", foundingNote: "Se mantiene mientras sigas",
      checkoutSoon: "El pago abre pronto", pay: "Elegir", haveKey: "Tengo una clave", keyPh: "Pega tu clave", saveKey: "Usar esta clave", saving: "Revisando...",
      keyDone: "Clave guardada.", close: "Cerrar", freeStays: "Gratis sigue siendo gratis. Si no actualizas, no se borra nada.",
      yourPlan: "Tu plan", key: "Clave de licencia", keyEnds: "Termina en {n}", noKey: "Sin clave en este servidor", removeKey: "Quitar clave",
      removeAsk: "¿Quitar la clave?", removeBody: "Este servidor vuelve a la prueba o a Gratis. No se borra nada.", removeYes: "Quitar clave",
      cancel: "Cancelar", removed: "Clave quitada.",
      move: "Mover a un servidor nuevo", moveSub: "Libera esta clave para usarla en tu servidor nuevo.", moveBtn: "Mover", moveAsk: "¿Mover la clave a un servidor nuevo?",
      moveBody: "Este servidor suelta la clave. Escríbela en el servidor nuevo para seguir.", moveDone: "Listo. La clave está libre para tu servidor nuevo.",
      awake: "Bot que sigue despierto en Gratis", awakeSub: "Los demás Bots duermen en Gratis. No se borra nada.", awakeSaved: "Guardado.",
      invite: "Enlace de invitación", inviteSub: "Quien se una recibe 30 días de prueba.", copy: "Copiar", copied: "Copiado", makeInvite: "Crear un código",
      foundingLeft: "Lugares fundadores disponibles: {n}", foundingLeftSub: "Los miembros fundadores conservan su precio mientras sigan.",
      wrong: "Algo salió mal. Inténtalo de nuevo.",
    },
  };
  const lang = () => {
    let l = "";
    try { l = (MB.lang || document.documentElement.lang || navigator.language || "en"); } catch { /* keep en */ }
    return String(l).toLowerCase().startsWith("es") ? "es" : "en";
  };
  const t = (key, vars) => {
    const s = (T[lang()][key] ?? T.en[key] ?? key);
    return vars ? s.replace(/\{(\w+)\}/g, (m, k) => (vars[k] ?? m)) : s;
  };
  // The sheet lists seven plain lines (not the server's feature list). Which line a locked control belongs to:
  const LINE_OF = { team: "f1", huddles: "f2", sprints: "f2", away: "f3", watchers: "f3", dreaming: "f4", board_refresh: "f4", screen: "f5", keys: "f6", more_mail: "f6", media: "f7", custom_apps: "f7" };

  let lic = null; // the last GET /api/license
  let sheet = null;
  const money = (n, cur) => { try { return new Intl.NumberFormat(lang() === "es" ? "es-MX" : "en-US", { style: "currency", currency: cur || "USD", maximumFractionDigits: 0 }).format(n); } catch { return `$${n}`; } };
  const isOwner = () => !!lic && lic.plan === "owner";
  const isLocked = () => !!lic && lic.pro === false;
  const days = (n) => (n === 1 ? t("dayOne") : t("dayMany", { n }));

  // The plan in plain words.
  function planWords(l) {
    switch (l.plan) {
      case "trial": return (l.trialDaysLeft ?? 0) <= 0 ? t("planTrialToday") : t("planTrial", { n: days(l.trialDaysLeft) });
      case "founding": return t("planFounding");
      case "final": return t("planFinal");
      case "owner": return t("planOwner");
      case "reward": return t("planReward");
      case "monthly": case "yearly": return t("planPro");
      default: return l.pro ? t("planPro") : t("planFree");
    }
  }

  // ---- load and share ----
  let loading = null;
  function load() {
    if (MB.saas !== true) return Promise.resolve(null);
    loading ||= MB.api("GET", "/api/license").then((l) => { lic = l; return l; }).catch(() => lic).finally(() => { loading = null; });
    return loading.then((l) => { paint(); return l; });
  }

  // ---- the Pro badge ----
  // A badge sits on a locked control, only on Free. Controls are found by what they do (a table below), so no other file changes.
  const badge = () => `<span class="pro-badge" data-pro-badge>${esc(t("pro"))}</span>`;
  const LOCKS = [
    ['[data-hd="new"]', "huddles"],
    ['[data-rm="new"]', "sprints"],
    ['[data-tg="add"]', "watchers"],
    ['.ap-tile.add', "custom_apps"], // the tile already says Pro itself, so it takes no second badge (the tap still opens the sheet)
  ];
  const NO_BADGE = new Set([".ap-tile.add"]);
  const lockSel = LOCKS.map((x) => x[0]).join(",");
  const featOf = (el) => LOCKS.find(([s]) => el.matches(s))?.[1] || null;
  function decorate(root) {
    const on = isLocked();
    decorateRoutine(root);
    for (const b of (root || document).querySelectorAll("[data-pro-badge]")) if (!on) b.remove();
    if (!on) return;
    for (const el of (root || document).querySelectorAll(lockSel)) {
      if (NO_BADGE.has(LOCKS.find(([s]) => el.matches(s))?.[0])) continue;
      if (el.querySelector(":scope > [data-pro-badge]")) continue;
      el.insertAdjacentHTML("beforeend", badge());
      el.dataset.pro = featOf(el) || "";
    }
  }
  // The routine form: the Pro badge sits on the schedule choice (the "When" line), not on New routine. "Only when triggered" is free, so the badge hides for it.
  function decorateRoutine(root) {
    for (const sel of (root || document).querySelectorAll('.rt-form select[name="kind"]')) {
      const field = sel.closest(".mb-field");
      if (!field) continue;
      let b = field.querySelector(":scope > .pro-badge");
      if (!isLocked()) { b?.remove(); continue; }
      if (!b) {
        b = Object.assign(document.createElement("span"), { className: "pro-badge", textContent: t("pro") });
        field.firstChild.after(b);
        sel.addEventListener("change", () => { b.hidden = sel.value === "never"; });
      }
      b.hidden = sel.value === "never";
    }
  }
  // A tap on a locked control opens the sheet instead of failing. Captured first, so the control's own handler never runs.
  document.addEventListener("click", (e) => {
    if (!isLocked()) return;
    const el = e.target.closest?.(lockSel);
    if (!el) return;
    e.preventDefault(); e.stopImmediatePropagation();
    openSheet(featOf(el));
  }, true);
  // The asleep Bots: the "Wake the team" line opens the sheet. The row itself still opens the chat (reading always works; a message waits).
  document.addEventListener("click", (e) => {
    const row = e.target.closest?.(".cell.asleep .lc-wake");
    if (!row || !isLocked()) return;
    e.preventDefault(); e.stopImmediatePropagation();
    openSheet("team");
  }, true);

  // ---- the upgrade sheet ----
  function openSheet(featureId) {
    if (sheet && sheet.isConnected) return;
    const l = lic;
    const here = LINE_OF[featureId] || "";
    const lines = ["f1", "f2", "f3", "f4", "f5", "f6", "f7"];
    const p = l?.prices || { monthly: 12, yearly: 129, founding: 99, currency: "USD" };
    const co = l?.checkout || {};
    const showFounding = !!l?.switches?.founding;
    const plan = (id, name, price, note, main) => {
      const url = co[id];
      const ok = typeof url === "string" && /^https:\/\//.test(url);
      return `<div class="lc-plan"><div class="lc-pt"><b>${esc(name)}</b><span>${esc(price)}${note ? ` <i>${esc(note)}</i>` : ""}</span></div>
        ${ok ? `<a class="k-btn${main ? " primary" : ""}" href="${esc(url)}" target="_blank" rel="noopener noreferrer">${esc(t("pay"))}</a>` : `<button type="button" class="k-btn${main ? " primary" : ""}" disabled>${esc(t("checkoutSoon"))}</button>`}</div>`;
    };
    const body = `<p class="lc-lead">${esc(t("sheetLead"))}</p>
      <div class="lc-sec"><div class="lc-h">${esc(t("adds"))}</div><ul class="lc-feats">${lines.map((k) => `<li${k === here ? ' class="here"' : ""}>${esc(t(k))}</li>`).join("")}</ul></div>
      <div class="lc-plans">${plan("monthly", t("monthly"), t("perMonth", { p: money(p.monthly, p.currency) }))}${plan("yearly", t("yearly"), t("perYear", { p: money(p.yearly, p.currency) }), "", true)}${showFounding ? plan("founding", t("founding"), t("perYear", { p: money(p.founding, p.currency) }), t("foundingNote")) : ""}</div>
      <form class="lc-key" data-lc-key><label for="lc-key-in">${esc(t("haveKey"))}</label>
        <div class="lc-row"><input class="mb-input" id="lc-key-in" type="text" autocomplete="off" autocapitalize="off" spellcheck="false" placeholder="${esc(t("keyPh"))}" /><button type="submit" class="k-btn lc-keybtn">${esc(t("saveKey"))}</button></div>
        <p class="lc-msg" data-lc-msg role="status" aria-live="polite"></p></form>
      <p class="lc-fine">${esc(t("freeStays"))}</p>`;
    sheet = MB.dialog({ title: t("sheetTitle"), body, actions: [{ label: t("close"), kind: "quiet" }] });
    sheet.classList.add("lc-sheet");
    const form = sheet.querySelector("[data-lc-key]"), msg = form.querySelector("[data-lc-msg]");
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      const key = form.querySelector("input").value.trim();
      if (!key) return;
      const btn = form.querySelector("button"); btn.disabled = true; msg.className = "lc-msg"; msg.textContent = t("saving");
      try {
        const r = await MB.api("POST", "/api/license/key", { key });
        lic = { ...lic, ...r }; delete lic.note; paint(); announce();
        msg.textContent = r.note || t("keyDone");
        setTimeout(() => { if (sheet?.isConnected) MB.closeMenu(); }, 900);
      } catch (err) { msg.className = "lc-msg bad"; msg.textContent = err.message || t("wrong"); btn.disabled = false; }
    });
  }
  const announce = () => { try { MB._emit({ type: "licenseView" }); } catch { /* no listeners */ } };

  // One central hook: any request the server refuses with 402 ("X is part of Pro.") opens the sheet.
  // window.fetch is the one place every call (api() and the features' own fetches) passes through.
  const realFetch = window.fetch.bind(window);
  // A background read never pops the sheet by itself; it opens for a request the owner just asked for (any write, or a read within 3 s of a tap or key).
  let lastSheet = 0, lastTap = 0;
  for (const ev of ["click", "keydown"]) document.addEventListener(ev, () => { lastTap = Date.now(); }, true);
  window.fetch = async (...a) => {
    const res = await realFetch(...a);
    if (res.status === 402) {
      const url = String(typeof a[0] === "string" ? a[0] : a[0]?.url || "");
      const method = String(a[1]?.method || (typeof a[0] === "object" && a[0]?.method) || "GET").toUpperCase();
      if (!url.includes("/api/license") && (method !== "GET" || Date.now() - lastTap < 3000) && Date.now() - lastSheet > 1500) {
        lastSheet = Date.now();
        load().then(() => openSheet(null));
      }
    }
    return res;
  };

  // ---- the strip in the left column ----
  let strip = null;
  function paintStrip() {
    if (!strip) {
      strip = document.createElement("button");
      strip.type = "button"; strip.id = "lic-strip"; strip.className = "lic-strip"; strip.hidden = true;
      strip.addEventListener("click", () => openSheet(null));
      const foot = document.querySelector(".sb-foot");
      if (foot) foot.parentNode.insertBefore(strip, foot);
      else return;
    }
    let html = "";
    if (isOwner()) html = "";
    else if (lic && lic.plan === "trial" && lic.pro) html = `<span class="lic-t">${esc(t("stripTrial", { n: days(Math.max(lic.trialDaysLeft ?? 0, 1)) }))}</span>`;
    else if (lic && lic.pro === false) html = `<span class="lic-t">${esc(t("stripFree", { bot: (MB.bots?.() || []).find((b) => b.id === lic.awakeBot)?.name || "" }))}</span><b class="lic-go">${esc(t("wake"))}</b>`;
    if (strip._h !== html) { strip._h = html; strip.innerHTML = html; }
    strip.hidden = !html;
    strip.dataset.short = lic && lic.plan === "trial" && lic.pro && !isOwner() ? t("pro") : ""; // the narrow rail shows only this short mark, never the sentence
    strip.setAttribute("aria-label", html ? strip.textContent : "");
    strip.title = html ? strip.textContent : ""; // the narrow rail shows a short mark; hovering shows the whole sentence
  }

  // ---- asleep Bots ----
  function paintAsleep() {
    const ids = new Set(isLocked() ? lic.asleep || [] : []);
    for (const row of document.querySelectorAll("#sidebar .cell[data-id]")) {
      const sleeping = ids.has(row.dataset.id);
      row.classList.toggle("asleep", sleeping);
      const pv = row.querySelector(".preview");
      if (!pv) continue;
      if (sleeping) {
        if (pv.dataset.lcWas === undefined) pv.dataset.lcWas = pv.textContent;
        if (!pv.querySelector(".lc-wake")) pv.innerHTML = `<span class="lc-zz">${esc(t("asleep"))}</span> <b class="lc-wake">${esc(t("wake"))}</b>`;
      } else if (pv.dataset.lcWas !== undefined) { pv.textContent = pv.dataset.lcWas; delete pv.dataset.lcWas; }
    }
  }

  function paint() { paintStrip(); paintAsleep(); decorate(); }
  MB.sidebarPart(paint);
  // Pages draw controls later; decorate whatever appears. The badge insert is guarded, so this cannot loop.
  let soon = 0;
  new MutationObserver(() => { if (!soon) soon = setTimeout(() => { soon = 0; try { decorate(); } catch { /* ignore */ } }, 60); }).observe(document.body, { childList: true, subtree: true });

  MB.on("state", () => { if (MB.saas === true) load(); });
  MB.on("license", () => load());
  MB.on("resync", () => load());
  setInterval(() => load(), 10 * 60 * 1000);

  MB.license = { get: () => lic, isPro: () => (MB.saas === true ? !!lic?.pro : true), load, open: openSheet, badge };

  // ---- the Plan page ----
  const row = (title, sub, ctl) => `<div class="mb-row srow"><div class="grow"><div class="s-t">${esc(title)}</div>${sub ? `<div class="mb-sub">${esc(sub)}</div>` : ""}</div><div class="s-acts">${ctl}</div></div>`;
  let planEl = null;
  function drawPlan() {
    const el = planEl;
    if (!el || !el.isConnected || !lic) return;
    const l = lic;
    if (l.plan === "owner") { el.innerHTML = `<div class="d-card"><div class="mb-row srow"><div class="grow"><div class="s-t" data-lc-plan>${esc(t("ownOnly"))}</div></div></div></div>`; return; }
    const line = l.plan === "trial" ? t("trialLine") : l.plan === "owner" ? t("ownerLine") : l.pro ? t("proLine") : t("freeLine");
    const bots = (MB.bots() || []).filter((b) => !b.hidden || b.id === l.awakeBot);
    const cards = [];
    cards.push(`<div class="d-card"><div class="mb-card-head">${esc(t("yourPlan"))}</div>
      <div class="mb-row srow"><div class="grow"><div class="s-t" data-lc-plan>${esc(planWords(l))}</div><div class="mb-sub">${esc(line)}</div></div>
        ${l.pro ? "" : `<div class="s-acts"><button type="button" class="mb-btn primary" data-lc="open">${esc(t("wake"))}</button></div>`}</div>
      ${l.hasKey ? row(t("key"), t("keyEnds", { n: l.keyLast4 || "" }), `<button type="button" class="mb-btn" data-lc="remove">${esc(t("removeKey"))}</button>`)
        : row(t("key"), t("noKey"), l.pro && l.plan !== "owner" ? "" : `<button type="button" class="mb-btn" data-lc="open">${esc(t("haveKey"))}</button>`)}
      ${l.hasKey ? row(t("move"), t("moveSub"), `<button type="button" class="mb-btn" data-lc="move">${esc(t("moveBtn"))}</button>`) : ""}
    </div>`);
    if (bots.length > 1) cards.push(`<div class="d-card">${row(t("awake"), t("awakeSub"),
      `<select class="mb-input s-select" data-lc="awake" aria-label="${esc(t("awake"))}">${bots.map((b) => `<option value="${esc(b.id)}"${b.id === l.awakeBot ? " selected" : ""}>${esc(b.name)}</option>`).join("")}</select>`)}</div>`);
    if (l.switches?.invites) cards.push(`<div class="d-card">${row(t("invite"), t("inviteSub"), l.inviteCode
      ? `<code class="lc-code">${esc(l.inviteCode)}</code><button type="button" class="mb-btn" data-lc="copy" data-v="${esc(l.inviteCode)}">${esc(t("copy"))}</button>`
      : `<button type="button" class="mb-btn" data-lc="invite">${esc(t("makeInvite"))}</button>`)}</div>`);
    if (l.switches?.foundingCounter && l.foundingLeft != null) cards.push(`<div class="d-card">${row(t("foundingLeft", { n: l.foundingLeft }), t("foundingLeftSub"), "")}</div>`);
    el.innerHTML = cards.join("");
  }
  const fail = (err) => MB.toast(MB.plain ? MB.plain(err?.message) || t("wrong") : (err?.message || t("wrong")), { kind: "error" });
  try { const pg = SET_PAGES.find((x) => x.id === "plan"); if (pg) { pg.title = t("plan"); pg.lead = t("planLead"); } } catch { /* page list not there */ }
  MB.settingsTab({
    id: "plan", title: t("plan"), order: 5, page: "plan", words: "plan pro free trial key license upgrade founding invite awake sleep move server",
    async summary() { const l = await load(); return l ? planWords(l) : ""; },
    async render(el) {
      planEl = el;
      await load();
      drawPlan();
      if (el._lc) return;
      el._lc = true;
      MB.on("licenseView", drawPlan);
      MB.on("license", () => setTimeout(drawPlan, 0));
      el.addEventListener("click", async (e) => {
        const b = e.target.closest("[data-lc]");
        if (!b) return;
        const act = b.dataset.lc;
        try {
          if (act === "open") openSheet(null);
          else if (act === "copy") { await navigator.clipboard.writeText(b.dataset.v); b.textContent = t("copied"); setTimeout(() => { b.textContent = t("copy"); }, 1500); }
          else if (act === "invite") { await MB.api("POST", "/api/license/invite"); await load(); drawPlan(); }
          else if (act === "remove") {
            if (await MB.confirm({ title: t("removeAsk"), body: t("removeBody"), ok: t("removeYes"), danger: true, cancel: t("cancel") })) {
              lic = { ...lic, ...(await MB.api("DELETE", "/api/license/key")) }; paint(); drawPlan(); MB.toast(t("removed"));
            }
          } else if (act === "move") {
            if (await MB.confirm({ title: t("moveAsk"), body: t("moveBody"), ok: t("moveBtn"), cancel: t("cancel") })) {
              await MB.api("POST", "/api/license/move"); await load(); drawPlan(); MB.toast(t("moveDone"));
            }
          }
        } catch (err) { fail(err); }
      });
      el.addEventListener("change", async (e) => {
        const s = e.target.closest('select[data-lc="awake"]');
        if (!s) return;
        try { await MB.api("PUT", "/api/license/awake", { botId: s.value }); await load(); drawPlan(); MB.toast(t("awakeSaved")); } catch (err) { fail(err); await load(); drawPlan(); }
      });
    },
  });

  if (MB.saas === true) load();
})();
