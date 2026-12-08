// MegaBots feature: polish. Voice typing, the Cmd-K box, browser notifications,
// the per-Bot "Notify me" switch, and "Type your own" on option cards.
// Every part checks its browser API first and does nothing (or hides itself) when it is missing.
(() => {
  "use strict";

  const $ = (id) => document.getElementById(id);
  const esc = (s) => MB.esc(s);

  const T = {
    en: {
      free: "Free",
      settingsNote: "Settings · {page}",
    },
    es: {
      free: "Gratis",
      settingsNote: "Configuración · {page}",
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

  // localStorage can throw in private windows or with blocked site data. Reads fall back, writes are skipped.
  const store = {
    get(key, fallback) {
      try { const v = localStorage.getItem(key); return v == null ? fallback : v; } catch { return fallback; }
    },
    set(key, value) {
      try { localStorage.setItem(key, value); } catch { /* keep going without saving */ }
    },
  };

  // ---------------------------------------------------------------------------
  // 1. Voice typing (mic button in the composer)
  // ---------------------------------------------------------------------------
  const SR = window.SpeechRecognition || window.webkitSpeechRecognition;
  const VOICE_LANGS = { "en-US": "English", "es-MX": "Español" };

  function voiceLang() {
    const saved = store.get("mb.voiceLang", "");
    if (VOICE_LANGS[saved]) return saved;
    return (window.MBI18N ? MBI18N.lang === "es" : /^es\b/i.test(navigator.language || "")) ? "es-MX" : "en-US";
  }

  const MIC_ICON = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/></svg>';
  let listening = null; // the one mic that is listening: { el, stop, abort }

  const stopListening = (hard) => {
    if (!listening) return;
    const l = listening;
    if (hard) l.abort(); else l.stop();
  };

  // MB.mic(el, opts): voice typing for one text box. One engine for the chat composer and every box marked data-mic.
  //   opts.button: a mic button that already exists (the composer's). Without it a button is made inside the box, bottom right.
  //   opts.end: add the words at the end of the text (the composer) instead of at the caret.
  //   opts.form: a form whose submit stops listening and drops what is pending.
  function mic(el, opts = {}) {
    if (!el || el._mic) return el && el._mic;
    let btn = opts.button;
    if (!SR) { if (btn) btn.hidden = true; return null; }
    if (!btn) {
      const wrap = document.createElement("span");
      wrap.className = "mb-mic-wrap" + (el.tagName === "TEXTAREA" ? "" : " one");
      const cs = getComputedStyle(el);
      wrap.style.marginBottom = cs.marginBottom;
      if (cs.flexGrow !== "0") wrap.style.flex = "1 1 0";
      el.style.marginBottom = "0";
      const had = document.activeElement === el; // moving the box into its wrapper would drop its focus
      const [s0, s1] = [el.selectionStart, el.selectionEnd];
      el.parentNode.insertBefore(wrap, el);
      wrap.appendChild(el);
      if (had) { el.focus(); try { el.setSelectionRange(s0, s1); } catch { /* not a text box */ } }
      btn = document.createElement("button");
      btn.type = "button";
      btn.className = "icon-btn mb-mic";
      btn.innerHTML = MIC_ICON;
      wrap.appendChild(btn);
      el.classList.add("mb-mic-pad");
      btn.addEventListener("mousedown", (e) => e.preventDefault()); // keep the caret and focus in the box
    }
    btn.setAttribute("aria-label", "Voice typing");
    btn.setAttribute("aria-pressed", "false");
    let rec = null, recording = false, discard = false, pre = "", post = "", live = null;
    const endLive = () => { const l = live; live = null; try { l && l.end(""); } catch { /* gone */ } if (l) finish(); };
    const self = { el, stop: () => { if (live) return endLive(); try { rec && rec.stop(); } catch { /* already stopped */ } }, abort: () => { discard = true; if (live) return endLive(); try { rec && rec.abort(); } catch { /* ignore */ } if (rec) finish(); } };
    // When the browser's own speech recognition is blocked (the installed phone app does this), the same words are written down through
    // Gemini Live, the way a one-Bot call hears you. Whole sentences arrive; each one is added after what was there.
    let starting = false;
    async function dictateLive() {
      if (starting || live) return; // a second tap while it connects must not open a second microphone
      if (!(MB.voice && MB.voice.listen)) return MB.toast("Microphone access is blocked. Allow it in your browser settings.", 5000);
      let acc = pre; starting = true;
      try {
        live = await MB.voice.listen((t) => {
          acc += (acc && !/\s$/.test(acc) ? " " : "") + String(t).trim();
          el.value = acc + post; el.dispatchEvent(new Event("input", { bubbles: true }));
          try { el.setSelectionRange(acc.length, acc.length); } catch { /* not a text box */ }
        }, (why) => { MB.toast(why, { kind: "error", ms: 6000 }); endLive(); });
        setState(true); listening = self;
      } catch (e) { live = null; MB.toast((e && e.message) || "Microphone access is blocked. Allow it in your browser settings.", 5000); }
      finally { starting = false; }
    }

    const setState = (on) => {
      recording = on;
      btn.classList.toggle("recording", on);
      btn.setAttribute("aria-pressed", on ? "true" : "false");
      btn.title = on ? "Stop voice typing" : "Voice typing";
    };
    function finish() { el.classList.remove("pol-interim"); setState(false); rec = null; if (listening === self) listening = null; }

    btn.addEventListener("click", () => {
      if (recording) { self.stop(); return; }
      stopListening(false); // only one mic listens at a time
      try {
        rec = new SR();
        rec.lang = voiceLang();
        rec.continuous = true;
        rec.interimResults = true;
        const v = el.value;
        if (opts.end) { pre = v.trim() ? v.replace(/\s+$/, "") + " " : ""; post = ""; }
        else {
          const s = el.selectionStart ?? v.length, e = el.selectionEnd ?? s;
          pre = v.slice(0, s); post = v.slice(e);
          if (pre && !/\s$/.test(pre)) pre += " ";
          if (post && !/^\s/.test(post)) post = " " + post;
        }
        discard = false;
        const mine = rec;
        mine.onresult = (e) => {
          if (discard || rec !== mine) return;
          let text = "";
          let interim = false;
          for (let i = 0; i < e.results.length; i++) {
            text += e.results[i][0].transcript;
            if (!e.results[i].isFinal) interim = true;
          }
          let head = pre + text.replace(/^\s+/, "");
          let all = head + post;
          if (el.maxLength > 0 && all.length > el.maxLength) { all = all.slice(0, el.maxLength); head = head.slice(0, el.maxLength); }
          el.value = all;
          try { el.setSelectionRange(head.length, head.length); } catch { /* not a text box */ }
          el.dispatchEvent(new Event("input", { bubbles: true })); // grows the box, lights Send / Add, runs counters
          el.classList.toggle("pol-interim", interim); // dim text while it may still change
        };
        mine.onerror = (e) => {
          const blocked = e.error === "not-allowed" || e.error === "service-not-allowed";
          if (blocked) dictateLive();
          else if (e.error !== "no-speech" && e.error !== "aborted") MB.toast("Voice typing stopped. Try again.", 4000);
        };
        mine.onend = () => { if (rec === mine) finish(); };
        setState(true);
        listening = self;
        mine.start();
      } catch {
        finish();
        MB.toast("Voice typing isn't available in this browser.");
      }
    });

    // Sending stops listening and drops anything still pending.
    if (opts.form) opts.form.addEventListener("submit", () => { if (recording) self.abort(); });
    el._mic = { btn, self };
    return el._mic;
  }
  MB.mic = mic;

  // Boxes marked data-mic get a mic, also those painted later. A box that leaves the page stops the mic.
  function scanMic(root) {
    if (!SR || !root || root.nodeType !== 1) return;
    if (root.matches("[data-mic]")) mic(root);
    root.querySelectorAll("[data-mic]").forEach((n) => mic(n));
  }
  function setupVoice() {
    const btn = document.querySelector(".composer-mic");
    const input = $("input");
    if (btn && input) mic(input, { button: btn, end: true, form: $("composer") });
    if (!SR) return;
    scanMic(document.body);
    new MutationObserver((list) => {
      for (const m of list) m.addedNodes.forEach(scanMic);
      if (listening && !listening.el.isConnected) listening.abort();
    }).observe(document.body, { childList: true, subtree: true });
    addEventListener("hashchange", () => stopListening(true));
    addEventListener("pagehide", () => stopListening(true));
  }

  // ---------------------------------------------------------------------------
  // 2. The box (Cmd-K / Ctrl-K): ask for anything, or search. One field for giving a job, finding a Bot,
  //    jumping to a page and running a command.
  // ---------------------------------------------------------------------------
  let pal = null;
  let palItems = [];
  let palActive = 0;
  let palReturn = null;

  const GROUPS = ["Needs you", "Bots", "Places", "Do"];
  const TABS = ["Bots", "Places", "Do"]; // the three buttons across the top
  let palTab = null; // which of the three is picked while the box is empty
  const ICONS = {
    search: '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5"/><path d="M20 20l-4.2-4.2"/></svg>',
    gear: '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="3"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1"/></svg>',
    bolt: '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M13 3L5 13.5h6L10 21l8-10.5h-6z"/></svg>',
    plus: '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14"/></svg>',
    page: '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M7 3.5h7l4 4V20a.5.5 0 0 1-.5.5h-10A.5.5 0 0 1 7 20z"/></svg>',
  };

  // The same icon as the left column (it has one for each standard page), else the page's own, else a plain page.
  function pageIcon(v) {
    const nav = typeof NAV_ICONS !== "undefined" ? NAV_ICONS[v.id] : "";
    if (nav) return `<span class="pal-ico">${nav}</span>`;
    return v.icon ? `<span class="pal-ico">${v.icon}</span>` : ICONS.page;
  }

  // Plain names for the pages the box lists under Places.
  const PLACES = {
    waiting: ["Today", "What needs you"],
    library: ["Library", "Everything your Bots made or keep"],
    activity: ["Costs", "What each task cost, and your monthly limit"],
    routines: ["Routines", "What runs on its own"],
    memory: ["What your Bots know", "Memory"],
  };
  const KINDS = {
    approval: "Approval", question: "Question", handoff: "Needs your action", login: "Login needed",
    decision: "Decision", deadline: "Deadline", alert: "Notice", artifact: "Review",
  };

  // The last few places, newest first: "bot:<id>" or "view:<id>". Kept in this browser only.
  const RECENT_KEY = "mb.recent";
  const recents = () => { try { const a = JSON.parse(store.get(RECENT_KEY, "[]")); return Array.isArray(a) ? a.filter((x) => typeof x === "string") : []; } catch { return []; } };
  function remember(key) {
    if (!key) return;
    store.set(RECENT_KEY, JSON.stringify([key, ...recents().filter((k) => k !== key)].slice(0, 8)));
  }
  const here = () => (MB.state.view && MB.state.view !== "settings" ? `view:${MB.state.view}` : !MB.state.view && MB.activeBot() ? `bot:${MB.activeBot()}` : "");
  addEventListener("hashchange", () => setTimeout(() => remember(here()), 0));
  document.addEventListener("click", (e) => { const r = e.target.closest && e.target.closest(".bot-row[data-id]"); if (r) remember(`bot:${r.dataset.id}`); }, true);
  const openBot0 = MB.openBot;
  MB.openBot = function (id) { remember(`bot:${id}`); return openBot0.call(this, id); };

  const mainBot = () => MB.bots().find((b) => b.primary && !b.hidden) || MB.bots().find((b) => !b.hidden) || MB.bots()[0];

  // If the text starts with a Bot's name, the message goes to that Bot (without the name). Else to the main Bot.
  function target(raw) {
    const text = raw.trim();
    const bots = MB.bots().slice().sort((a, b) => (b.name || "").length - (a.name || "").length);
    for (const b of bots) {
      const n = (b.name || "").trim();
      if (!n || b.hidden || text.length <= n.length || text.slice(0, n.length).toLowerCase() !== n.toLowerCase()) continue;
      const rest = text.slice(n.length);
      if (!/^[\s:,.—-]/.test(rest)) continue; // "Anchorage" is not "Anchor"
      const msg = rest.replace(/^[\s:,.—-]+/, "");
      if (msg) return { bot: b, text: msg, named: true };
    }
    const m = mainBot();
    return m ? { bot: m, text, named: false } : null;
  }

  async function tell(t) {
    try {
      await MB.api("POST", `/api/bots/${t.bot.id}/messages`, { text: t.text });
    } catch (err) { MB.toast(err.message || "Couldn't send that.", { kind: "error" }); return; }
    MB.openBot(t.bot.id);
  }

  function paletteAll() {
    const items = [];
    const open = (MB.waiting && MB.waiting.data && MB.waiting.data()?.open) || [];
    for (const it of open.slice(0, 8)) {
      const b = MB.bot(it.botId);
      items.push({ group: "Needs you", label: it.title || "Something needs you", note: KINDS[it.kind] || "", icon: b ? MB.avatarP(b, 20, { identity: true }) : ICONS.page,
        run: () => (MB.waiting.show ? MB.waiting.show(it.id) : MB.openView("waiting")) });
    }
    for (const b of MB.bots()) {
      items.push({ key: `bot:${b.id}`, group: "Bots", label: b.name || "Bot", note: b.hidden ? "Archived" : (MB.role ? MB.role(b.id) : ""), icon: MB.avatarP(b, 20, { identity: true }), run: () => MB.openBot(b.id) });
    }
    // Sprints that are open, when that feature is there. They are places too.
    let rooms = [];
    try { rooms = MB.rooms?.list?.() || []; } catch { rooms = []; }
    for (const r of rooms) {
      const n = (r.members || []).length;
      items.push({ group: "Places", label: r.name, note: `Sprint · ${r.leadName || "A Bot"} leads · ${n} ${n === 1 ? "Bot" : "Bots"}`, kw: "sprint", icon: MB.rooms.stack(r, 16), run: () => MB.rooms.open(r.id) });
    }
    // Today and Library first, then every other registered page (including the ones with nav: false, except those that hide from the box).
    const views = MB._views.filter((v) => !v.hideInBox && (!v.saasOnly || MB.saas === true)).sort((a, b) => (b.id === "waiting") - (a.id === "waiting") || (b.id === "library") - (a.id === "library"));
    for (const v of views) {
      const [label, note] = PLACES[v.id] || [v.title, ""];
      items.push({ key: `view:${v.id}`, group: "Places", label, note, kw: v.id === "activity" ? "costs work done activity cost spend spending limit monthly budget money" : v.id === "routines" ? "routines schedule schedules scheduled" : v.title, icon: pageIcon(v), run: () => MB.openView(v.id) });
    }
    items.push({ group: "Places", label: "Settings", icon: ICONS.gear, run: () => MB.openSettings() });
    // Apps and the Vault: two separate windows.
    if (MB.appsTabs && MB.appsTabs().length) {
      items.push({ group: "Places", label: "Apps", note: "Connected accounts", icon: ICONS.page, run: () => MB.openApps(),
        kw: `apps accounts connected sign in connectors ${MB.appsTabs().map((t) => `${t.title} ${t.words || ""}`).join(" ")}` });
    }
    items.push({ group: "Places", label: "Vault", note: "Your passwords", icon: ICONS.gear, run: () => MB.openVault(),
      kw: "vault saved logins passwords sign in sites keys 1password csv import export" });
    // Each Settings page, and each part inside a page, found by its name or by the words it carries.
    for (const p of MB.settingsPages ? MB.settingsPages() : []) {
      if (p.id === "vault") continue; // the Vault has its own row above
      p.tabs.forEach((t, i) => {
        const label = i === 0 ? p.title : t.heading || t.title;
        items.push({ group: "Places", label, alt: t.title, note: i === 0 ? "Settings" : `Settings · ${p.title}`, icon: ICONS.gear, run: () => MB.openSettings(t.id),
          kw: [i === 0 ? p.lead : "", t.words || ""].join(" ") });
      });
    }
    // Single settings rows: found by name or plain words, never listed under the Places button. Open the page with the row lit.
    for (const r of MB.settingsRows ? MB.settingsRows() : []) {
      const tab = MB._tabs.find((t) => t.id === r.tab), pg = tab && (MB.settingsPages().find((p) => p.tabs.includes(tab))?.title || (tab.page === "spend" ? "Costs" : tab.title));
      if (tab) items.push({ group: "Places", search: true, label: r.label, note: t("settingsNote", { page: pg }), icon: ICONS.gear, kw: r.words, run: () => MB.openSettingsRow(r.tab, r.label) });
    }
    for (const c of MB._commands) items.push({ group: "Do", label: c.title, note: c.note || "", icon: /^new-/.test(c.id) ? ICONS.plus : ICONS.bolt, run: () => c.run() });
    return items;
  }

  // The short start: what needs you, then the last few places. With one of the three buttons picked: that whole group.
  function paletteStart() {
    const all = paletteAll();
    if (palTab) return all.filter((it) => it.group === palTab && !it.search);
    const need = all.filter((it) => it.group === "Needs you").slice(0, 4);
    const byKey = new Map(all.filter((it) => it.key).map((it) => [it.key, it]));
    const last = recents().map((k) => byKey.get(k)).filter(Boolean).slice(0, 4).map((it) => ({ ...it, group: "Last places" }));
    return [...need, ...last];
  }

  function paletteFiltered(query) {
    const q = query.trim().toLowerCase();
    if (!q) return paletteStart();
    const all = paletteAll();
    const score = (it) => {
      if (!q) return 0;
      // A Settings part can also be found by its old name ("Rules", "Usage"), which counts like its label.
      const tx = window.MBI18N ? MBI18N.tr : (x) => x; // a Spanish reader types Spanish: both languages find it
      const ls = [it.label, it.alt, tx(it.label)].filter(Boolean).map((x) => x.toLowerCase());
      return ls.some((l) => l.startsWith(q)) ? 0 : ls.some((l) => l.includes(q)) ? 1 : `${it.note || ""} ${it.kw || ""} ${tx(it.note || "")} ${tx(it.kw || "")}`.toLowerCase().includes(q) ? (it.search ? 1.5 : 2) : -1; // a single setting row beats the page that only carries the word
    };
    const rows = GROUPS.flatMap((g) => all.filter((it) => it.group === g).map((it) => ({ it, s: score(it) }))
      .filter((x) => x.s >= 0).sort((a, b) => a.s - b.s || (b.it.search ? 1 : 0) - (a.it.search ? 1 : 0)).map((x) => x.it)); // on a tie a single setting leads the page that only carries the word
    const t = q ? target(query) : null;
    if (t) {
      const row = { group: "", tell: true, label: `Tell ${t.bot.name}: “${t.text}”`,
        note: t.named ? `Goes straight to ${t.bot.name}` : `${t.bot.name} picks who does it`, icon: MB.avatarP(t.bot, 20, { identity: true }), run: () => tell(t) };
      // The Tell row leads for a sentence, for a Bot's name plus words, or when nothing else matches. A word or two that
      // matches something (a Bot, a place, an open item) shows the matches first, so a short word never starts a run by accident.
      const words = q.split(/\s+/).filter(Boolean).length;
      // A long row name typed out in full (a setting such as "Play a sound when a Bot needs you") is a search, not a sentence for a Bot.
      const typedName = rows.some((it) => it.search && it.label.toLowerCase().startsWith(q));
      if (t.named || (words >= 3 && !typedName) || !rows.length) rows.unshift(row); else { row.last = true; rows.push(row); }
    }
    return rows;
  }

  function buildPalette() {
    pal = document.createElement("div");
    pal.className = "pol-pal";
    pal.hidden = true;
    pal.innerHTML = `<div class="palette" role="dialog" aria-modal="true" aria-label="Ask or search">
      <div class="pal-in">${ICONS.search}<input data-mic class="pol-pal-input" type="text" placeholder="Ask for anything, or search" aria-label="Ask for anything, or search" autocomplete="off" spellcheck="false" /><kbd>Esc</kbd></div>
      <div class="pol-pal-tabs" role="tablist" aria-label="Look in">${TABS.map((t) => `<button type="button" class="pol-pal-tab" role="tab" data-ptab="${t}" aria-selected="false">${t}</button>`).join("")}</div>
      <div class="pal-list pol-pal-list" role="listbox"></div>
      <div class="pal-foot"><span><kbd>↑</kbd><kbd>↓</kbd>move</span><span><kbd>Enter</kbd>open or send</span><span class="spacer"></span><span>Start with a Bot's name to talk to that Bot</span></div>
    </div>`;
    document.body.appendChild(pal);
    const inp = pal.querySelector(".pol-pal-input");
    const list = pal.querySelector(".pol-pal-list");
    pal.addEventListener("mousedown", (e) => { if (e.target === pal) closePalette(); });
    inp.addEventListener("input", () => { palActive = 0; if (inp.value) palTab = null; renderPalette(); });
    pal.querySelector(".pol-pal-tabs").addEventListener("click", (e) => {
      const b = e.target.closest("[data-ptab]");
      if (!b) return;
      palTab = palTab === b.dataset.ptab && !inp.value ? null : b.dataset.ptab;
      inp.value = "";
      palActive = 0;
      renderPalette();
      inp.focus();
    });
    // Left and right on a tab button move between the three buttons.
    pal.querySelector(".pol-pal-tabs").addEventListener("keydown", (e) => {
      const dir = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
      if (!dir) return;
      e.preventDefault();
      const bs = [...pal.querySelectorAll(".pol-pal-tab")];
      bs[(bs.indexOf(document.activeElement) + dir + bs.length) % bs.length].focus();
    });
    inp.addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown") { e.preventDefault(); movePalette(1); }
      else if (e.key === "ArrowUp") { e.preventDefault(); movePalette(-1); }
      else if (e.key === "Enter") { e.preventDefault(); if (!e.isComposing) runPalette(palActive); }
      else if (e.key === "Escape") { e.preventDefault(); closePalette(); }
    });
    list.addEventListener("click", (e) => {
      const row = e.target.closest("[data-i]");
      if (row) runPalette(+row.dataset.i);
    });
    // mousemove, not mouseover: a list that scrolls under a resting pointer must not change the selected row.
    list.addEventListener("mousemove", (e) => {
      const row = e.target.closest("[data-i]");
      if (row && +row.dataset.i !== palActive) { palActive = +row.dataset.i; paintPalette(); }
    });
  }

  function renderPalette() {
    const inp = pal.querySelector(".pol-pal-input");
    const list = pal.querySelector(".pol-pal-list");
    palItems = paletteFiltered(inp.value);
    if (palActive >= palItems.length) palActive = 0;
    pal.querySelectorAll(".pol-pal-tab").forEach((b) => {
      const on = !inp.value && b.dataset.ptab === palTab;
      b.classList.toggle("on", on);
      b.setAttribute("aria-selected", String(on));
    });
    if (!palItems.length) {
      list.innerHTML = inp.value.trim()
        ? `<div class="pol-pal-empty">Nothing matches "${esc(inp.value.trim())}". Try a Bot name or a page.</div>`
        : `<div class="pol-pal-empty">Nothing needs you right now. Pick Bots, Places or Do, or type.</div>`;
      return;
    }
    let last = "";
    list.innerHTML = palItems.map((it, i) => {
      const head = it.group && it.group !== last ? `<div class="eyebrow" role="presentation">${esc(it.group)}</div>` : "";
      if (it.group) last = it.group;
      return `${head}<button type="button" class="pal-row pol-pal-row ${it.tell ? "tell" : ""} ${it.last ? "tell-last" : ""} ${i === palActive ? "on" : ""}" role="option" aria-selected="${i === palActive}" data-i="${i}">
        ${it.icon}<span class="grow ell">${esc(it.label)}${it.note ? `<small>${esc(it.note)}</small>` : ""}</span>${i === palActive ? "<kbd>Enter</kbd>" : ""}</button>`;
    }).join("");
  }

  // scroll is true only for the arrow keys. A mouse hover must never scroll the list: the scroll moves a new row
  // under the pointer, which hovers it, which scrolls again, and the whole list runs away (the flicker in Rob's video).
  function paintPalette(scroll) {
    pal.querySelectorAll(".pal-row").forEach((r, i) => {
      const on = i === palActive;
      r.classList.toggle("on", on);
      r.setAttribute("aria-selected", on ? "true" : "false");
      r.querySelector("kbd")?.remove();
      if (on) { r.insertAdjacentHTML("beforeend", "<kbd>Enter</kbd>"); if (scroll) r.scrollIntoView({ block: "nearest" }); }
    });
  }

  function movePalette(step) {
    if (!palItems.length) return;
    palActive = (palActive + step + palItems.length) % palItems.length;
    paintPalette(true);
  }

  function runPalette(i) {
    const it = palItems[i];
    closePalette();
    if (!it) return;
    try {
      Promise.resolve(it.run()).catch((err) => { console.error(err); MB.toast("That didn't work. Try again.", { kind: "error" }); });
    } catch (err) {
      console.error(err);
      MB.toast("That didn't work. Try again.", { kind: "error" });
    }
  }

  // prefill: optional starting text (Today's field passes the first key pressed).
  function openPalette(prefill) {
    if (!pal) buildPalette();
    if (pal.hidden) palReturn = document.activeElement;
    pal.hidden = false;
    const inp = pal.querySelector(".pol-pal-input");
    inp.value = typeof prefill === "string" ? prefill : "";
    palTab = null;
    remember(here());
    palActive = 0;
    renderPalette();
    inp.focus();
    inp.setSelectionRange(inp.value.length, inp.value.length);
  }

  function closePalette() {
    if (!pal || pal.hidden) return;
    pal.hidden = true;
    if (palReturn && typeof palReturn.focus === "function") { try { palReturn.focus(); } catch { /* gone */ } }
    palReturn = null;
  }

  MB._openPalette = openPalette;
  // The open items change while the box is open (an answer from somewhere else): redraw the rows.
  MB.on("waiting", () => { if (pal && !pal.hidden) setTimeout(() => { if (!pal.hidden) renderPalette(); }, 400); });

  document.addEventListener("keydown", (e) => {
    const mod = e.metaKey || e.ctrlKey;
    if (!mod || e.altKey || e.shiftKey) return;
    const key = e.key.toLowerCase();
    if (key === "k") {
      e.preventDefault();
      if (pal && !pal.hidden) closePalette(); else openPalette();
    } else if (key === ",") {
      e.preventDefault();
      closePalette();
      MB.openSettings();
    }
  });

  // ---------------------------------------------------------------------------
  // 3. Browser notifications, and the short beep
  // ---------------------------------------------------------------------------
  const notified = new Set(); // message ids already handled, so a re-sent card pings once

  const canNotify = () => "Notification" in window;
  const notifyAllowed = () => canNotify() && Notification.permission === "granted";
  // localStorage "mb.mute.<botId>" = "1" means this Bot's notifications are off.
  const muted = (botId) => store.get(`mb.mute.${botId}`, "0") === "1";
  const soundOn = () => store.get("mb.sound", "0") === "1";

  function playBeep() {
    try {
      const Ctx = window.AudioContext || window.webkitAudioContext;
      if (!Ctx) return;
      const ctx = new Ctx();
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.type = "sine";
      osc.frequency.value = 880;
      gain.gain.setValueAtTime(0.0001, ctx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.15, ctx.currentTime + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + 0.25);
      osc.connect(gain).connect(ctx.destination);
      osc.start();
      osc.stop(ctx.currentTime + 0.27);
      osc.onended = () => { ctx.close().catch(() => {}); };
    } catch { /* no audio: stay silent */ }
  }

  function notifyBody(m) {
    const q = m.question;
    let text = q ? (q.title || m.text || "") : (m.text || "");
    text = String(MB.plainSrc ? MB.plainSrc(String(text), true) : text).replace(/```[\s\S]*?```/g, " ").replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/[*_`#>~]/g, "").replace(/\s+/g, " ").trim();
    if (q && q.approval) text = `Needs your approval: ${text}`;
    if (!text) text = "Sent you a new message.";
    return text.length > 140 ? text.slice(0, 139) + "…" : text;
  }

  MB.on("message", (e) => {
    const m = e && e.message;
    if (!m || e.held || m.role !== "bot") return; // skip held routine runs and user messages
    if (!document.hidden) return; // only when the tab is hidden
    if (notified.has(m.id)) return;
    notified.add(m.id);
    if (notified.size > 300) notified.clear();
    if (muted(m.botId)) return;
    if (soundOn()) playBeep();
    if (!notifyAllowed()) return; // never ask here; the Settings button asks
    if (push.on) return; // the server's push shows this one, even with the app closed
    const b = e.bot || MB.bot(m.botId);
    try {
      const n = new Notification(b && b.name ? b.name : "A Bot", { body: notifyBody(m), tag: m.botId });
      n.onclick = () => { try { window.focus(); } catch { /* ignore */ } MB.openBot(m.botId); n.close(); };
    } catch { /* some browsers need a service worker for notifications: degrade quietly */ }
  });

  // ---- Pings from the server (Web Push), which arrive even when the app is closed ----
  // `push.on` is true once this browser is saved on the server. `push.text` says why not, in plain words.
  const push = { on: false, text: "", busy: false };
  const pushSupported = () => "serviceWorker" in navigator && "PushManager" in window && window.isSecureContext;
  const mutedList = () => (MB.bots() || []).filter((b) => muted(b.id)).map((b) => b.id);
  const keyBytes = (t) => { const p = "=".repeat((4 - (t.length % 4)) % 4); return Uint8Array.from(atob((t + p).replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0)); };
  const sameKey = (a, b) => !!a && !!b && a.byteLength === b.byteLength && new Uint8Array(a).every((v, i) => v === b[i]);

  async function pushSync(redraw) {
    if (push.busy) return;
    push.busy = true;
    try {
      if (!pushSupported()) { push.on = false; push.text = "This browser can't receive pings when it is closed. On a phone, install the app first."; return; }
      if (!notifyAllowed()) { push.on = false; push.text = ""; return; }
      const reg = await Promise.race([navigator.serviceWorker.ready, new Promise((_, no) => setTimeout(() => no(new Error("slow")), 8000))]);
      const { key } = await MB.api("GET", "/api/push/key");
      const want = keyBytes(key);
      let sub = await reg.pushManager.getSubscription();
      if (sub && !sameKey(sub.options && sub.options.applicationServerKey, want)) { await sub.unsubscribe(); sub = null; } // the server's key changed
      if (!sub) sub = await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: want });
      await MB.api("POST", "/api/push/subscribe", { subscription: sub.toJSON(), muted: mutedList() });
      push.on = true;
      push.text = "On. You get pings even when the app is closed.";
    } catch (err) {
      push.on = false;
      push.text = "Could not turn on pings when the app is closed. " + (err && err.message ? err.message : "");
    } finally {
      push.busy = false;
      if (redraw) redraw();
    }
  }

  async function pushTest() {
    try {
      const reg = await navigator.serviceWorker.ready;
      const sub = await reg.pushManager.getSubscription();
      if (!sub) { await pushSync(); return "This device is not set up yet."; }
      const r = await MB.api("POST", "/api/push/test", { endpoint: sub.endpoint });
      if (r.ok) return "Sent. It should show up in a few seconds.";
      return r.error || "The test did not go through.";
    } catch (err) { return "The test did not go through. " + (err && err.message ? err.message : ""); }
  }

  // The Bot's face as a small picture on the server, so a ping shows the real face while the app is closed.
  const facePng = (b) => new Promise((resolve, reject) => {
    const src = Faces.svg(b.shape, b.color, 192, { state: "idle", seed: b.id }).replace("<svg ", '<svg xmlns="http://www.w3.org/2000/svg" ');
    const img = new Image();
    img.onload = () => { const c = document.createElement("canvas"); c.width = c.height = 192; c.getContext("2d").drawImage(img, 0, 0, 192, 192); c.toBlob((x) => (x ? resolve(x) : reject(new Error("no picture"))), "image/png"); };
    img.onerror = () => reject(new Error("face"));
    img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(src);
  });
  let faceBusy = false;
  async function syncFaces() {
    if (faceBusy || !window.Faces || !notifyAllowed()) return;
    faceBusy = true;
    try {
      for (const b of MB.bots() || []) {
        const key = `${b.shape}|${b.color}|1`;
        if (store.get(`mb.face.${b.id}`, "") === key) continue;
        try {
          const png = await facePng(b);
          await fetch(`/api/push/face/${encodeURIComponent(b.id)}`, { method: "PUT", headers: { "content-type": "image/png" }, body: png });
          store.set(`mb.face.${b.id}`, key);
        } catch { /* try again next time */ }
      }
    } finally { faceBusy = false; }
  }
  setTimeout(syncFaces, 4000);
  MB.on("bot", () => setTimeout(syncFaces, 1500));

  // Takes a Bot's pings off the lock screen once you are looking at its chat.
  const closePings = (botId) => {
    if (!botId || !("serviceWorker" in navigator)) return;
    navigator.serviceWorker.ready.then((r) => r.active && r.active.postMessage({ type: "mb-close", tag: botId })).catch(() => {});
  };
  const chatShowing = () => !document.hidden && !MB.state.view; // the chat itself is on screen, not Today, Library or another page
  const closeActive = () => {
    if (chatShowing()) { try { closePings(MB.activeBot()); } catch { /* ignore */ } }
    const m = !document.hidden && location.hash.match(/^#view=(group|huddle)&id=([\w-]+)/); // a Group chat or Huddle page is open
    if (m) closePings(`${m[1]}:${decodeURIComponent(m[2])}`);
  };
  addEventListener("focus", closeActive);
  addEventListener("hashchange", closeActive);
  document.addEventListener("visibilitychange", closeActive);
  MB.on("message", (e) => { if (e && e.message && chatShowing() && e.message.botId === MB.activeBot()) closePings(e.message.botId); });
  { const o = MB.openBot; MB.openBot = function (id) { closePings(id); return o.apply(this, arguments); }; }

  // Opens the Bot when a ping is tapped while the app is already open.
  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.addEventListener("message", (e) => {
      if (e.data && e.data.type === "mb-open-hash" && /^#(bot|view)=/.test(e.data.hash || "")) location.hash = e.data.hash;
      // The service worker from before this update may still be the one running for a moment: its message names the Bot.
      else if (e.data && e.data.type === "mb-open-bot" && e.data.bot) { try { MB.openBot(e.data.bot); } catch { /* ignore */ } }
    });
  }
  // Keep the server's record fresh each time the app opens (the browser may have renewed its address).
  setTimeout(() => pushSync(), 2500);

  // Asks for permission. Works with both the promise and the older callback form.
  function askPermission() {
    return new Promise((resolve) => {
      try {
        const p = Notification.requestPermission(resolve);
        if (p && typeof p.then === "function") p.then(resolve, () => resolve("default"));
      } catch { resolve("default"); }
    });
  }

  // ---------------------------------------------------------------------------
  // 4. Settings > Notifications
  // ---------------------------------------------------------------------------
  function renderNotificationsTab(el) {
    if (notifyAllowed() && !push.on && !push.text && !push.busy) pushSync(() => { if (el.isConnected) renderNotificationsTab(el); });
    const perm = canNotify() ? Notification.permission : "unsupported";
    const permText = {
      granted: "On. You get a ping when a Bot writes to you and you are not looking at the app.",
      denied: "Blocked. Allow notifications for this site in your browser settings.",
      default: "Off. Turn on to get a ping when a Bot writes to you.",
      unsupported: "This browser doesn't support notifications.",
    }[perm] || "";
    const sound = soundOn();
    const lang = voiceLang();
    el.innerHTML = `
      <div class="d-card">
        <div class="mb-card-head">In this browser</div>
        <div class="mb-row srow">
          <div class="grow"><div class="s-t">Show notifications</div><div class="mb-sub">${esc(permText)}</div><div class="mb-sub s-cost">${esc(t("free"))}</div></div>
          <div class="s-acts">
          ${perm === "default" ? `<button type="button" class="mb-btn sm primary" data-pol="ask">Turn on</button>` : ""}
          ${perm === "granted" ? `<span class="mb-chip ok">On</span>` : ""}
          ${perm === "denied" ? `<span class="mb-chip bad">Blocked</span>` : ""}
          </div>
        </div>
        ${perm === "granted" ? `<div class="mb-row srow">
          <div class="grow"><div class="s-t">Pings when the app is closed</div><div class="mb-sub" data-pol-pushtext>${esc(push.text || "Checking…")}</div><div class="mb-sub s-cost">${esc(t("free"))}</div></div>
          <div class="s-acts">${push.on ? `<button type="button" class="mb-btn sm" data-pol="test">Send a test</button>` : `<button type="button" class="mb-btn sm primary" data-pol="retry">Try again</button>`}</div>
        </div>` : ""}
        <div class="mb-row srow">
          <div class="grow"><div class="s-t">Play a sound when a Bot needs you</div><div class="mb-sub s-cost">${esc(t("free"))}</div></div>
          <button type="button" class="switch ${sound ? "on" : ""}" role="switch" aria-checked="${sound}" aria-label="Play a sound" data-pol="sound"><span></span></button>
        </div>
      </div>
      <div class="d-card">
        <div class="mb-card-head">Voice typing</div>
        ${SR ? `<div class="mb-row srow">
          <div class="grow"><div class="s-t">Language</div><div class="mb-sub s-cost">${esc(t("free"))}</div></div>
          <div class="s-acts"><select class="mb-input s-select" data-pol="lang" aria-label="Voice typing language">${Object.entries(VOICE_LANGS).map(([k, v]) => `<option value="${k}" ${k === lang ? "selected" : ""}>${esc(v)}</option>`).join("")}</select></div>
        </div>` : `<div class="mb-row srow"><div class="grow"><div class="s-t">Voice typing isn't supported in this browser.</div></div></div>`}
      </div>`;
    // Assigned (not added) so re-renders never stack handlers.
    el.onclick = async (e) => {
      const b = e.target.closest("[data-pol]");
      if (!b) return;
      if (b.dataset.pol === "ask") {
        const result = await askPermission();
        if (result === "granted") { MB.toast("Notifications are on."); await pushSync(); }
        else if (result === "denied") MB.toast("Notifications are blocked in your browser settings.", 5000);
        renderNotificationsTab(el);
      } else if (b.dataset.pol === "retry") {
        push.text = "Checking…"; renderNotificationsTab(el);
        await pushSync(); renderNotificationsTab(el);
      } else if (b.dataset.pol === "test") {
        b.disabled = true;
        const t = el.querySelector("[data-pol-pushtext]");
        if (t) t.textContent = "Sending…";
        const msg = await pushTest();
        const t2 = el.querySelector("[data-pol-pushtext]");
        if (t2) t2.textContent = msg;
        b.disabled = false;
      } else if (b.dataset.pol === "sound") {
        const on = soundOn();
        store.set("mb.sound", on ? "0" : "1");
        b.classList.toggle("on", !on);
        b.setAttribute("aria-checked", String(!on));
        if (!on) playBeep(); // the click counts as the user gesture browsers need
        MB.toast(on ? "Sound is off." : "Sound is on.");
      }
    };
    el.onchange = (e) => {
      if (e.target.dataset.pol === "lang" && VOICE_LANGS[e.target.value]) { store.set("mb.voiceLang", e.target.value); MB.toast("Saved."); }
    };
  }

  // The overview sentence: what is on in this browser.
  function notifySummary() {
    const perm = canNotify() ? Notification.permission : "unsupported";
    const where = { granted: push.on ? "Notifications on, also when the app is closed" : "Browser notifications on", denied: "Browser notifications are blocked", default: "Browser notifications off", unsupported: "Browser notifications not supported here" }[perm];
    return `${where}${SR ? ` · voice typing in ${VOICE_LANGS[voiceLang()]}` : ""}`;
  }
  MB.settingsTab({ id: "notifications", title: "Notifications", order: 15, page: "notify", words: "browser notifications sound voice typing language microphone", summary: notifySummary,
    render: renderNotificationsTab });

  // ---------------------------------------------------------------------------
  // 5. Per-Bot "Notify me" switch in the info pane
  // ---------------------------------------------------------------------------
  function renderNotifySection(el, bot) {
    const on = !muted(bot.id);
    let sub;
    if (!notifyAllowed()) sub = "Turn on browser notifications in Settings first.";
    else sub = on ? "Ping me when this Bot writes to me and I am not looking at the app." : "Off for this Bot.";
    el.innerHTML = `<div class="d-section"><span>Notifications</span></div>
      <div class="d-card"><div class="d-item pol-notify-row">
        <div class="d-text"><div>Notify me</div><div class="d-sub">${esc(sub)}</div></div>
        <button type="button" class="switch ${on ? "on" : ""}" role="switch" aria-checked="${on}" aria-label="Notify me about ${esc(bot.name || "this Bot")}" data-pol-notify><span></span></button>
      </div></div>`;
    el.querySelector("[data-pol-notify]").addEventListener("click", (e) => {
      e.stopPropagation(); // the details panel re-opens the chat on every button click; this switch doesn't need that
      store.set(`mb.mute.${bot.id}`, on ? "1" : "0");
      renderNotifySection(el, bot);
      pushSync();
    });
  }

  MB.detailsSection({ id: "notify", order: 90, render: renderNotifySection });

  // ---------------------------------------------------------------------------
  // 6. "Type your own" under non-approval choice cards
  // ---------------------------------------------------------------------------
  MB.messageExtra((m) => {
    const q = m && m.question;
    if (!q || !Array.isArray(q.options) || !q.options.length) return "";
    if (q.nudge || q.approval || q.handoff || q.loginForm || q.draft || q.picked != null) return "";
    return `<div class="msg-row bot pol-own-row"><button type="button" class="pol-own" data-pol-own>Type your own</button></div>`;
  });

  $("messages").addEventListener("click", (e) => {
    if (!e.target.closest("[data-pol-own]")) return;
    const input = $("input");
    if (input) input.focus();
  });

  setupVoice();
})();
