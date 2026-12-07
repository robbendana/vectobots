// MegaBots feature: memory. Register with the MB registry (see app.js, "MB: feature registry").
// Sidebar page "Memory": a Shared tab and one tab per Bot, each with Profile and Journal as editable
// lists, conflict flags, and a search box over past chats and memory.
(() => {
  const st = { scope: "shared", data: null, q: "", found: null, editing: null, allJournal: false, pendingDelete: null, loading: false };
  let root = null;
  let searchTimer = null;

  const esc = (x) => MB.esc(x);

  const T = {
    en: {
      overnight: "Overnight thinking (all Bots)",
      upTo: "Up to ${cap} a night",
      oneSwitch: "One switch for every Bot. Once a night your Bots\' notes are thought over, and you get a short note in Today.",
      sent: "Sent to {provider}. One limit of ${cap} a day for all runs. {nokey}Last 30 days: ${month}.",
      aiCompany: "the AI company",
      noKey: "No key yet, so this cannot run. ",
      undoLast: "Undo the last one",
      undone: "Undone.",
    },
    es: {
      overnight: "Reflexión nocturna (todos los Bots)",
      upTo: "Hasta ${cap} por noche",
      oneSwitch: "Un solo interruptor para todos los Bots. Una vez por noche se piensa en las notas de tus Bots y recibes una nota corta en Hoy.",
      sent: "Se envía a {provider}. Un solo límite de ${cap} al día para todas las ejecuciones. {nokey}Últimos 30 días: ${month}.",
      aiCompany: "la empresa de IA",
      noKey: "Aún no hay clave, así que no puede funcionar. ",
      undoLast: "Deshacer el último",
      undone: "Deshecho.",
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
  const SUBS = {
    shared: {
      profile: "Lasting facts about you that every Bot knows.",
      journal: "A dated log of things every Bot should know happened.",
    },
    bot: {
      profile: "Its job, your rules for it, and lasting facts about its work.",
      journal: "A dated log of what it did and what is still pending.",
    },
  };

  function scopes() {
    return [{ id: "shared", name: "Shared" }, ...MB.bots().filter((b) => !b.hidden).map((b) => ({ id: b.id, name: b.name, bot: b }))];
  }

  async function load() {
    if (!root) return;
    st.loading = true;
    try {
      st.data = await MB.api("GET", `/api/memory/scope/${encodeURIComponent(st.scope)}`);
      try { st.mstate = await MB.api("GET", "/api/memories/state"); } catch { st.mstate = null; }
      try { st.dream = await MB.api("GET", "/api/dream"); } catch { st.dream = null; }
    } catch (err) {
      st.data = null;
      st.error = err.message || "Couldn't load memory.";
    }
    st.loading = false;
    paint();
  }

  function render(el) {
    root = el;
    el.innerHTML = `<div class="mem">
      <div class="mb-toolbar mem-toolbar">
        <label class="mb-search mem-search">${ICON.search}<input id="mem-q" type="search" placeholder="Search past chats and memory" autocomplete="off" aria-label="Search past chats and memory"></label>
      </div>
      <div class="mem-notes-link"><button type="button" class="mb-btn" data-open-notes>The notes your Bots keep</button></div>
      <div id="mem-found"></div>
      <div class="mb-tabs mem-tabs" id="mem-tabs" role="tablist"></div>
      <div id="mem-body"></div>
    </div>`;
    const q = el.querySelector("#mem-q");
    q.value = st.q;
    q.addEventListener("input", () => {
      st.q = q.value;
      clearTimeout(searchTimer);
      searchTimer = setTimeout(search, 250);
    });
    el.addEventListener("toggle", (e) => { if (e.target.matches?.("details[data-dream-row]")) st.dreamOpen = e.target.open; }, true);
    el.addEventListener("click", onClick);
    el.addEventListener("keydown", onKey);
    paintTabs();
    paintFound();
    load();
    if (st.q) search();
  }

  async function search() {
    const q = st.q.trim();
    if (q.length < 2) { st.found = null; paintFound(); return; }
    try {
      const r = await MB.api("GET", `/api/search?q=${encodeURIComponent(q)}`);
      if (q !== st.q.trim()) return;
      st.found = r;
    } catch (err) {
      st.found = { error: err.message || "Search didn't work. Try again." };
    }
    paintFound();
  }

  function hl(text, words) {
    let h = esc(text);
    for (const w of words || []) {
      if (!w) continue;
      h = h.replace(new RegExp(`(${w.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")})`, "gi"), "<mark>$1</mark>");
    }
    return h;
  }

  function paintFound() {
    const el = root?.querySelector("#mem-found");
    if (!el) return;
    const f = st.found;
    if (!f) { el.innerHTML = ""; return; }
    if (f.error) { el.innerHTML = `<div class="d-card mem-card"><div class="mb-row"><span class="mb-sub">${esc(f.error)}</span></div></div>`; return; }
    const words = f.words || [];
    const chats = f.chats.map((h) => `<button class="mb-row mem-hit" data-open-bot="${esc(h.botId)}">
        <span class="mem-hit-top"><b>${esc(h.botName)}</b><span class="mb-sub">${esc(h.who)} · <span class="mem-mono">${dateLabel(h.date)}</span></span></span>
        <span class="mem-hit-text">${hl(h.snippet, words)}</span></button>`).join("");
    const mem = f.memory.map((h) => `<button class="mb-row mem-hit" data-goto="${esc(h.scope)}">
        <span class="mem-hit-top"><b>${esc(h.name)}</b><span class="mb-sub">${h.part === "journal" ? "Journal" : "Profile"}</span></span>
        <span class="mem-hit-text">${hl(h.text, words)}</span></button>`).join("");
    el.innerHTML = `<div class="d-card mem-card mem-results">
      <div class="mb-card-head">Past chats<span class="mb-sub">${f.chats.length ? `${f.chats.length} found` : ""}</span></div>
      ${chats || `<div class="mb-row"><span class="mb-sub">No past messages match "${esc(f.q)}".</span></div>`}
      ${f.memory.length ? `<div class="mb-card-head mem-card-sep">In memory<span class="mb-sub">${f.memory.length} found</span></div>${mem}` : ""}
    </div>`;
  }

  function paintTabs() {
    const el = root?.querySelector("#mem-tabs");
    if (!el) return;
    el.innerHTML = scopes().map((s) => `<button role="tab" data-scope="${esc(s.id)}" class="${s.id === st.scope ? "on" : ""}">${esc(s.name)}</button>`).join("");
  }

  // "2026-11-16" -> "16 Nov" (with the year when it is not this year). Anything else is shown as it is.
  function dateLabel(d) {
    const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(d || "");
    if (!m) return d ? esc(d) : "";
    const dt = new Date(+m[1], +m[2] - 1, +m[3]);
    const opt = { day: "numeric", month: "short" };
    if (+m[1] !== +MB.zone.day(Date.now()).slice(0, 4)) opt.year = "numeric";
    return esc(dt.toLocaleDateString((window.MBI18N ? MBI18N.locale : "en-US"), opt));
  }

  // A Bot's name with its small avatar when the name belongs to one of your Bots.
  function whoHtml(name) {
    const b = MB.bots().find((x) => x.name === name);
    return b ? `<span class="mem-who">${MB.avatarP(b, 18, { identity: true })}${esc(name)}</span>` : `<span class="mem-who">${esc(name)}</span>`;
  }

  function profileRow(e) {
    const editing = st.editing === e.raw;
    // The two lines the server writes itself (a fresh Profile): shown in the chosen language. Anything else is as written.
    const stockLine = (x) => { const m = /^Name: (.+)$/.exec(x); return m ? MB.t("Name: {0}", m[1]) : x; };
    if (e.kind === "heading") {
      return `<div class="mb-row mem-heading"><span class="grow" translate="no">${esc(MB.t(e.text))}</span>
        <div class="mb-hover-acts"><button class="icon-btn sm" data-act="edit" data-raw="${esc(e.raw)}" title="Edit" aria-label="Edit heading">${ICON.edit}</button></div></div>`;
    }
    if (editing) return editRow(e.raw, e.text);
    const sup = !!e.superseded;
    const meta = [e.date && `Learned <span class="mem-mono">${dateLabel(e.date)}</span>`, e.who && `by ${whoHtml(e.who)}`].filter(Boolean).join(" ");
    const src = e.msg && e.msgBot ? `<button class="mem-link" data-open-bot="${esc(e.msgBot)}">from this chat</button>` : "";
    return `<div class="mb-row mem-row ${sup ? "sup" : ""} ${e.pinned ? "pinned" : ""}">
      <div class="grow">
        <div class="mem-text">${esc(stockLine(e.text))}</div>
        <div class="mb-sub mem-meta">${meta}${meta && src ? " · " : ""}${src}${sup ? ` <span class="mb-chip warn">Superseded ${dateLabel(e.superseded)}</span>` : ""}</div>
      </div>
      ${e.pinned ? `<span class="mem-pin" title="Pinned">${ICON.pin}</span>` : ""}
      <div class="mb-hover-acts ${st.pendingDelete === e.raw ? "show" : ""}">
        ${sup ? "" : `<button class="icon-btn sm ${e.pinned ? "on" : ""}" data-act="pin" data-raw="${esc(e.raw)}" title="${e.pinned ? "Unpin" : "Pin so it never changes"}" aria-label="${e.pinned ? "Unpin" : "Pin"}">${ICON.pin}</button>`}
        <button class="icon-btn sm" data-act="edit" data-raw="${esc(e.raw)}" title="Edit" aria-label="Edit line">${ICON.edit}</button>
        ${delBtn(e.raw)}
      </div></div>`;
  }

  function journalRow(e) {
    if (st.editing === e.raw) return editRow(e.raw, e.text);
    return `<div class="mb-row mem-row">
      <div class="grow">
        <div class="mem-text">${esc(e.text)}</div>
        <div class="mb-sub mem-meta"><span class="mem-mono">${esc(e.time)}</span>${e.who ? ` · ${whoHtml(e.who)}` : ""}</div>
      </div>
      <div class="mb-hover-acts ${st.pendingDelete === e.raw ? "show" : ""}">
        <button class="icon-btn sm" data-act="edit" data-raw="${esc(e.raw)}" title="Edit" aria-label="Edit line">${ICON.edit}</button>
        ${delBtn(e.raw)}
      </div></div>`;
  }

  function delBtn(raw) {
    const sure = st.pendingDelete === raw;
    return sure
      ? `<button class="mb-btn danger sm" data-act="delete" data-raw="${esc(raw)}" aria-label="Confirm delete">Sure?</button>`
      : `<button class="icon-btn sm" data-act="delete" data-raw="${esc(raw)}" title="Delete" aria-label="Delete line">${ICON.trash}</button>`;
  }

  function editRow(raw, text) {
    return `<div class="mb-row mem-row editing"><div class="grow">
      <textarea class="mem-edit mb-input" rows="2" maxlength="600" aria-label="Edit line">${esc(text)}</textarea>
      <div class="mem-edit-actions"><button class="mb-btn primary sm" data-act="save" data-raw="${esc(raw)}">Save</button>
      <button class="mb-btn sm" data-act="cancel">Cancel</button></div></div></div>`;
  }

  function addForm(part, placeholder) {
    return `<form class="mb-row mem-add" data-part="${part}">
      <input class="mb-input" type="text" maxlength="${part === "profile" ? 400 : 600}" placeholder="${esc(placeholder)}" aria-label="${esc(placeholder)}" required>
      <button class="mb-btn primary" type="submit">Add</button></form>`;
  }

  function paint() {
    paintTabs();
    const el = root?.querySelector("#mem-body");
    if (!el) return;
    const d = st.data;
    if (!d) {
      el.innerHTML = st.error
        ? `<div class="mb-empty"><div class="bob">${ICON.brain}</div><div class="t">Memory didn't load</div><div class="s">${esc(st.error)}</div><button class="mb-btn" data-act="reload">Try again</button></div>`
        : `<div class="mb-empty"><div class="s">Loading memory...</div></div>`;
      return;
    }
    const shared = d.scope === "shared";
    const sub = shared ? SUBS.shared : SUBS.bot;
    const conflicts = (d.conflicts || []).map((c) => `<div class="d-card mem-conflict">
      <div class="mb-card-head"><span class="mb-chip warn">Conflict</span> Two facts don't agree. Which one is right?</div>
      <div class="mem-conflict-cols">
        <div><div class="mb-sub">Old${c.oldDate ? ` <span class="mem-mono">${dateLabel(c.oldDate)}</span>` : ""}</div>${esc(c.old)}</div>
        <div><div class="mb-sub">New${c.newDate ? ` <span class="mem-mono">${dateLabel(c.newDate)}</span>` : ""}</div>${esc(c.new)}</div>
      </div>
      <div class="mem-conflict-actions">
        <button class="mb-btn primary sm" data-act="conflict" data-id="${c.id}" data-keep="new">Keep new</button>
        <button class="mb-btn sm" data-act="conflict" data-id="${c.id}" data-keep="old">Keep old</button>
      </div></div>`).join("");

    const prof = d.profile.length
      ? d.profile.map(profileRow).join("")
      : `<div class="mb-empty mem-empty"><div class="bob">${ICON.brain}</div><div class="t">Nothing here yet</div><div class="s">Bots add lines as they learn, or you can add one below.</div></div>`;
    const jShown = st.allJournal ? d.journal : d.journal.slice(0, 15);
    const jour = d.journal.length
      ? jShown.map(journalRow).join("") + (d.journal.length > 15 ? `<button class="mb-btn ghost sm mem-more" data-act="more">${st.allJournal ? "Show fewer" : `Show all ${d.journal.length}`}</button>` : "")
      : `<div class="mb-empty mem-empty"><div class="bob">${ICON.brain}</div><div class="t">No journal lines yet</div><div class="s">They appear as work gets done, or you can add one below.</div></div>`;

    el.innerHTML = `${dreamTail()}${conflicts}
      <section class="d-card mem-card">
        <div class="mb-card-head">Profile<span class="mb-sub">${esc(sub.profile)}</span><span class="spacer"></span><button class="icon-btn sm" data-act="focus" data-part="profile" title="Add a line" aria-label="Add a line to Profile">${ICON.plus}</button></div>
        <div class="mem-list">${prof}</div>
        ${addForm("profile", shared ? "Add a fact about you" : `Add a fact or rule for ${d.name}`)}
      </section>
      <section class="d-card mem-card">
        <div class="mb-card-head">Journal<span class="mb-sub">${esc(sub.journal)}</span><span class="spacer"></span><button class="icon-btn sm" data-act="focus" data-part="journal" title="Add a line" aria-label="Add a line to Journal">${ICON.plus}</button></div>
        <div class="mem-list">${jour}</div>
        ${addForm("journal", "Add a journal line")}
      </section>
      <div id="mem-living"></div>${searchTail()}`;
    MB.livingMemory?.mount(el.querySelector("#mem-living"), st.scope);
  }

  // Extra detail stays tucked away: one quiet row, closed by default. How memory is found, and the way out with it.
  function searchTail() {
    const m = st.mstate;
    if (!m) return "";
    return `<details class="mem-tail"><summary>How Bots use memory</summary>
      <div class="mem-tail-body">
        <p>${MB.learn("")}</p>
        <div class="mem-tail-acts"><a class="mb-btn sm" href="/api/memories/export?format=md" download="memory.md">Download as text</a>
        <a class="mb-btn sm" href="/api/memories/export?format=json" download="memory.json">Download for backup</a>
        <button class="mb-btn sm" type="button" data-open-notes>Open the notes</button></div>
      </div></details>`;
  }

  // Overnight thinking: one row at the top of Memory, kept open. The switch starts from the saved setting (off until the owner turns it on).
  function dreamTail() {
    const d = st.dream;
    if (!d) return "";
    const last = d.last;
    const when = last?.at ? new Date(last.at).toLocaleString((window.MBI18N ? MBI18N.locale : "en-US"), { day: "numeric", month: "short", hour: "numeric", minute: "2-digit" }) : "";
    const line = d.running ? "Thinking now..."
      : !last ? "Nothing yet."
      : last.outcome === "done" ? `Last: ${when}. ${last.note || ""} Cost $${(last.cost || 0).toFixed(3)}.`
      : last.outcome === "skipped" ? `Last night was skipped. ${last.note || ""}`
      : `Last try did not finish. ${last.note || ""}`;
    return `<details class="mem-tail" data-dream-row ${st.dreamOpen === false ? "" : "open"}><summary>${esc(t("overnight"))}<small class="s-cost">${esc(t("upTo", { cap: Number(d.cap).toFixed(2) }))}</small></summary>
      <div class="mem-tail-body">
        <p class="mb-sub">${esc(t("sent", { provider: d.provider || t("aiCompany"), model: d.model, cap: Number(d.cap).toFixed(2), nokey: d.hasKey ? "" : t("noKey"), month: Number(d.monthCost || 0).toFixed(2) }))}</p>
        <p class="mb-sub">${esc(line)} ${MB.learn("overnight-thinking")}</p>
        <div class="mem-tail-acts">
          <button class="mb-btn sm" type="button" data-dream="toggle">${d.on ? "Turn off" : "Turn on"}</button>
          <button class="mb-btn sm" type="button" data-dream="run" ${d.running || !d.hasKey ? "disabled" : ""}>Think now</button>
          ${last?.path ? `<button class="mb-btn sm" type="button" data-dream="open" data-path="${esc(last.path)}">Read the last one</button>` : ""}
          ${d.undo ? `<button class="mb-btn sm" type="button" data-dream="undo">${esc(t("undoLast"))}</button>` : ""}
        </div>
      </div></details>`;
  }

  async function act(fn, ok) {
    try {
      await fn();
      if (ok) MB.toast(ok);
    } catch (err) {
      MB.toast(err.message || "That didn't work. Try again.");
    }
    st.pendingDelete = null;
    await load();
  }

  const put = (part, body) => MB.api("PUT", `/api/memory/scope/${encodeURIComponent(st.scope)}/${part}`, body);
  const partOf = (raw) => (st.data?.journal.some((j) => j.raw === raw) ? "journal" : "profile");

  function onClick(e) {
    const dr = e.target.closest("[data-dream]");
    if (dr) {
      const k = dr.dataset.dream;
      if (k === "open") { MB.notes?.open(dr.dataset.path, "memory"); return; }
      (async () => {
        try {
          if (k === "toggle") { st.dream = await MB.api("PUT", "/api/dream", { on: !st.dream.on }); MB.toast(st.dream.on ? "Overnight thinking is on. It runs after 3 AM." : "Overnight thinking is off."); }
          if (k === "undo") { const r = await MB.api("POST", "/api/dream/undo", { id: st.dream.undo.dreamId }); MB.toast(r.message || t("undone")); st.dream = await MB.api("GET", "/api/dream"); }
          if (k === "run") { await MB.api("POST", "/api/dream/run"); MB.toast("Thinking. This takes a minute or two."); st.dream = { ...st.dream, running: true }; setTimeout(load, 20000); setTimeout(load, 60000); }
        } catch (err) { MB.toast(err.message || "That didn't work. Try again."); }
        paint();
      })();
      return;
    }
    if (e.target.closest("[data-open-notes]")) { if (MB.notes) MB.notes.backTo = "memory"; MB.openView("notes"); return; }
    const open = e.target.closest("[data-open-bot]");
    if (open) { MB.openBot(open.dataset.openBot); return; }
    const go = e.target.closest("[data-goto]");
    if (go) { st.scope = go.dataset.goto; st.editing = null; st.allJournal = false; load(); root.querySelector("#mem-body")?.scrollIntoView({ behavior: "smooth" }); return; }
    const tab = e.target.closest("[data-scope]");
    if (tab) { st.scope = tab.dataset.scope; st.editing = null; st.pendingDelete = null; st.allJournal = false; st.data = null; st.error = null; paint(); load(); return; }
    const b = e.target.closest("[data-act]");
    if (!b) return;
    const raw = b.dataset.raw;
    switch (b.dataset.act) {
      case "edit": st.editing = raw; paint(); root.querySelector(".mem-edit")?.focus(); break;
      case "cancel": st.editing = null; paint(); break;
      case "save": {
        const text = root.querySelector(".mem-edit")?.value.trim();
        if (!text) { MB.toast("The line can't be empty. Use delete instead."); break; }
        st.editing = null;
        act(() => put(partOf(raw), { op: "edit", raw, text }), "Saved.");
        break;
      }
      case "pin": {
        const row = st.data.profile.find((x) => x.raw === raw);
        act(() => put("profile", { op: "pin", raw, pinned: !row?.pinned }), row?.pinned ? "Unpinned." : "Pinned. It will never change on its own.");
        break;
      }
      case "delete":
        if (st.pendingDelete !== raw) {
          st.pendingDelete = raw; paint();
          setTimeout(() => { if (st.pendingDelete === raw) { st.pendingDelete = null; paint(); } }, 3500);
        } else {
          act(() => put(partOf(raw), { op: "delete", raw }), "Deleted.");
        }
        break;
      case "conflict":
        act(() => MB.api("POST", `/api/memory/conflict/${b.dataset.id}`, { keep: b.dataset.keep }), b.dataset.keep === "new" ? "Kept the new fact." : "Kept the old fact.");
        break;
      case "more": st.allJournal = !st.allJournal; paint(); break;
      case "reload": st.error = null; load(); break;
      case "focus": root.querySelector(`.mem-add[data-part="${b.dataset.part}"] input`)?.focus(); break;
    }
  }

  function onKey(e) {
    if (e.key === "Escape" && st.editing) { st.editing = null; paint(); }
    if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && e.target.classList.contains("mem-edit")) {
      root.querySelector('[data-act="save"]')?.click();
    }
  }

  document.addEventListener("submit", (e) => {
    const f = e.target.closest?.(".mem-add");
    if (!f || !root?.contains(f)) return;
    e.preventDefault();
    const input = f.querySelector("input");
    const text = input.value.trim();
    if (!text) return;
    input.value = "";
    act(() => put(f.dataset.part, { op: "add", text }), "Added.");
  });

  const ICON = {
    search: `<svg viewBox="0 0 24 24" aria-hidden="true" width="15" height="15"><circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/></svg>`,
    plus: `<svg viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg>`,
    brain: `<svg viewBox="0 0 24 24" width="40" height="40" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M9.5 4A3.5 3.5 0 006 7.5v.3A3.5 3.5 0 004.5 11a3.5 3.5 0 001.2 2.6A3.5 3.5 0 009 19a3 3 0 003 1V5a3 3 0 00-2.5-1zM14.5 4A3.5 3.5 0 0118 7.5v.3A3.5 3.5 0 0119.5 11a3.5 3.5 0 01-1.2 2.6A3.5 3.5 0 0115 19a3 3 0 01-3 1V5a3 3 0 012.5-1z"/></svg>`,
    edit: `<svg viewBox="0 0 24 24"><path d="M4 20l1-4L16.5 4.5a2.1 2.1 0 013 3L8 19l-4 1z"/></svg>`,
    trash: `<svg viewBox="0 0 24 24"><path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13"/></svg>`,
    pin: `<svg viewBox="0 0 24 24"><path d="M9 3h6l-1 6 3 3H7l3-3-1-6zM12 12v8"/></svg>`,
  };

  // Opens Memory on one scope: "shared" or a Bot's id (the About sheet's "All N" uses this).
  MB.memory = {
    show(scope) {
      st.scope = scopes().some((x) => x.id === scope) ? scope : "shared";
      Object.assign(st, { editing: null, pendingDelete: null, allJournal: false, data: null, error: null });
      if (MB.state.view === "memory" && root?.isConnected) { paintTabs(); paint(); load(); }
      else MB.openView("memory"); // render() paints the tabs and loads st.scope
    },
  };

  MB.on("memory", () => {
    if (MB.state.view !== "memory" || !root?.isConnected) return;
    if (st.editing || document.activeElement?.closest?.(".mem-add, #lm-form, #ns-register-form")) return;
    load();
  });
  MB.on("bot", () => { if (MB.state.view === "memory" && root?.isConnected) paintTabs(); });

  MB.view({
    id: "memory",
    title: "Memory",
    order: 50,
    nav: true,
    group: "main",
    icon: `<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M9.5 4A3.5 3.5 0 006 7.5v.3A3.5 3.5 0 004.5 11a3.5 3.5 0 001.2 2.6A3.5 3.5 0 009 19a3 3 0 003 1V5a3 3 0 00-2.5-1zM14.5 4A3.5 3.5 0 0118 7.5v.3A3.5 3.5 0 0119.5 11a3.5 3.5 0 01-1.2 2.6A3.5 3.5 0 0115 19a3 3 0 01-3 1V5a3 3 0 012.5-1z"/></svg>`,
    render,
  });
})();
