// MegaBots feature: the job page. One job of a project: who owns it and how it is going, what needs you (answered in place, like the
// rows on Today), what it made, the last notes about it and the decisions made on it. The page is the view "job", the address is
// "#job/<id>", and the data is GET /api/jobs/{id} (docs/jobs-contract.md). It reloads on the live events "room" and "waiting".
// The status and the words under the title come from the server; the face's mood comes from MB.jobMood (the one mapping).
(() => {
  "use strict";
  const { esc } = MB;

  const S = {
    id: null, // the job the page shows
    data: null, // GET /api/jobs/{id}
    events: [], // GET /api/jobs/{id}/a2: what happened, oldest first (A2)
    eventsAll: false,
    busy: "", // "stop" or "resume" while it is being sent
    missing: false, // the server says there is no such job (or the address is not a job number)
    failed: false, // the job could not be loaded (not a 404): the page offers Try again, and the next live event or resync tries by itself
    focusHead: false, // a job was just opened: its heading takes focus once it is drawn
    notesAll: false,
    reopen: null, // id of the decision being reopened
    choose: null, // message id of a card whose choices are open
    pending: new Set(), // message ids being answered right now
    err: "",
  };
  let host = null; // the page body, while the page is open
  let lastHtml = "";
  const timers = {};
  const soon = (key, fn, ms = 200) => { clearTimeout(timers[key]); timers[key] = setTimeout(fn, ms); };

  const ic = (d) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const I = {
    back: ic('<path d="M15 6l-6 6 6 6"/>'),
    chev: ic('<path d="M6 9l6 6 6-6"/>'),
    right: ic('<path d="M9 6l6 6-6 6"/>'),
    file: ic('<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>'),
  };
  const btn = (label, attrs, cls = "") => `<button ${/\btype=/.test(attrs) ? "" : 'type="button"'} class="mb-btn ${cls}" ${attrs}>${label}</button>`;
  const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
  const baseName = (p) => String(p || "").split(/[\\/]/).filter(Boolean).pop() || "";
  const fail = (err) => MB.toast(MB.plain(err?.message) || "That didn't work. Try again.", { kind: "error" });
  // The job number in the address: whole digits only (#job/12abc is not job 12), and 0 is no job. null when the address is not a job's.
  const idFromHash = () => { const m = location.hash.match(/^#job\/(\d+)$/); return m && +m[1] > 0 ? +m[1] : null; };
  const memberOf = (id) => (id ? MB.bot(id) : null);
  const waitingItem = (messageId) => { try { return MB.waiting?.data?.().open.find((i) => i.messageId === messageId) || null; } catch { return null; } };

  // "Changed 5 min ago": the time the server last changed the job.
  function ago(ms) {
    if (!ms) return "";
    const s = Math.max(0, (Date.now() - ms) / 1000);
    if (s < 60) return MB.t("just now");
    if (s < 3600) return MB.t("{0} min ago", Math.floor(s / 60));
    if (s < 86400) return MB.t("{0} h ago", Math.floor(s / 3600));
    return MB.when(ms);
  }
  // The chip: the server's words for the status ("Done: the result" shows "Done"; the result has its own line).
  const chipWord = (j) => String(j.line || "").split(":")[0];
  const chipCls = (j) => (j.parked ? "wait" : { needs_you: "needs", working: "work", review: "work", stopped: "stop", done: "done" }[j.status] || "wait");

  // ---- data ---------------------------------------------------------------------------
  async function load() {
    const id = S.id;
    if (!id) return;
    try {
      const [data, a2] = await Promise.all([MB.api("GET", `/api/jobs/${id}`), MB.api("GET", `/api/jobs/${id}/a2`).catch(() => null)]);
      if (id !== S.id) return;
      S.data = data;
      S.events = Array.isArray(a2?.events) ? a2.events : [];
      S.missing = false;
      S.failed = false;
    } catch (err) {
      if (id !== S.id) return;
      if (err.status === 404) { S.missing = true; S.failed = false; } else S.failed = true; // a page already drawn stays; with none, Try again shows
    }
    paint();
  }
  const reload = () => { if (MB.state.view === "job") soon("reload", load, 150); };

  // ---- opening a job ------------------------------------------------------------------
  function resetUi() { S.eventsAll = false; S.busy = ""; S.notesAll = false; S.reopen = null; S.choose = null; S.err = ""; S.failed = false; S.focusHead = true; }
  function open(id) {
    id = +id;
    if (!id) return;
    if (id !== S.id) { S.id = id; S.data = null; S.missing = false; resetUi(); }
    document.querySelector(".app").classList.add("mobile-main");
    const hash = `#job/${id}`;
    const already = MB.state.view === "job";
    if (location.hash !== hash) location.hash = hash.slice(1);
    if (already) MB.rerenderView(); // the same page: no hashchange will draw it
  }
  // Back and forward between jobs, or a link to a job.
  addEventListener("hashchange", () => {
    if (MB.state.view !== "job") return;
    const id = idFromHash();
    if (id !== S.id) { S.id = id; S.data = null; S.missing = !id; resetUi(); MB.rerenderView(); }
  });
  // Back goes to the job's project (or to Today when the job has none). On a phone the top bar's arrow does the same.
  function back() {
    const pid = S.data?.job?.projectId;
    if (pid && MB.rooms?.open) MB.rooms.open(pid); else MB.openView("waiting");
  }
  document.addEventListener("click", (e) => {
    if (MB.state.view !== "job" || !e.target.closest("#view [data-mobile-back]")) return;
    e.stopPropagation();
    back();
  }, true);

  // ---- the page -----------------------------------------------------------------------
  function head(d) {
    const j = d.job;
    const o = memberOf(j.ownerId);
    const face = o ? MB.avatarP(o, 56, { state: MB.jobMood(j), still: false, big: true }) : "";
    const proj = j.projectId ? `<button type="button" class="mb-chip jb-proj" data-jb="project" data-fk="proj" title="Open the sprint"><span class="t">${MB.t("#{0} in {1}", esc(j.n), MB.u(j.project))}</span></button>` : `<span class="mb-chip jb-proj plain" title="A direct request, no sprint">For you</span>`;
    return `<div class="jb-head"><span class="jb-face">${face}</span>
      <div class="jb-hm"><div class="jb-who mono">${esc(j.owner || o?.name || "")}</div><h1 tabindex="-1">${MB.u(j.title)}</h1>
        <div class="jb-chips">${proj}<span class="rm-chip ${chipCls(j)}">${esc(chipWord(j))}</span><span class="jb-ch">${MB.t("Changed {0}", esc(ago(j.updatedAt)))}</span></div></div></div>`;
  }

  // The work strip (A2): the line ("Paused until 3:40 PM"), what it cost so far, and Stop or Resume.
  const money = (n) => (n < 0.01 && n > 0 ? "under $0.01" : `$${n.toFixed(2)}`);
  const canStop = (j) => j.status !== "done" && !(j.status === "stopped" && j.stopReason !== "limit") && !j.parked;
  function workHtml(d) {
    const j = d.job;
    const bits = [];
    if (j.costUsd != null) bits.push(`<span class="jb-cost mono" title="What this job's runs would cost at API prices">${esc(money(j.costUsd))}${j.runs > 0 ? ` · ${esc(plural(j.runs, "run", "runs"))}` : ""}</span>`);
    else if (j.runs > 0) bits.push(`<span class="jb-cost mono">${esc(plural(j.runs, "run", "runs"))}</span>`);
    const paused = j.status === "stopped" && j.stopReason === "limit" && j.line ? `<span class="jb-paused">${esc(j.line)}</span>` : "";
    const closed = d.projectStatus === "done";
    let action = "";
    if (!closed && j.status === "stopped") action = btn(S.busy === "resume" ? "Resuming…" : "Resume", `data-jb="resume" data-fk="resume" ${S.busy ? "disabled" : ""}`, "sm primary");
    else if (!closed && canStop(j)) action = btn(S.busy === "stop" ? "Stopping…" : "Stop", `data-jb="stop" data-fk="stop" ${S.busy ? "disabled" : ""}`, "sm ghost");
    if (!bits.length && !paused && !action) return "";
    return `<div class="jb-work">${paused}${bits.join("")}<span class="rm-grow"></span>${action}</div>`;
  }

  // The checklist the owner Bot keeps (botctl room check). Hidden when there is none.
  function checklistHtml(d) {
    const list = d.job.checklist || [];
    if (!list.length) return "";
    const done = list.filter((c) => c.done).length;
    const tick = ic('<path d="M5 12.5l4.5 4.5L19 7.5"/>');
    const rows = list.map((c) => `<li class="jb-check ${c.done ? "done" : ""}"><span class="jb-box" aria-hidden="true">${c.done ? tick : ""}</span><span class="jb-ctext">${esc(c.text)}</span><span class="rm-sr">${c.done ? " (done)" : " (to do)"}</span></li>`).join("");
    return `<section class="jb-sec"><div class="rm-sec"><h2>Checklist</h2><span class="rm-pager mono">${done} of ${list.length} done</span></div><ol class="d-card rm-card jb-checks">${rows}</ol></section>`;
  }

  // What happened: the job's quiet events, the last five with Show all. Hidden when there are none.
  function clock(ms) { // the owner's clock (the Settings time zone)
    const t = MB.zone.clock(ms);
    return MB.zone.daysAgo(ms) === 0 ? t : `${MB.zone.fmt({ month: "short", day: "numeric" }, ms)}, ${t}`;
  }
  function eventsHtml() {
    const all = S.events || [];
    if (!all.length) return "";
    const shown = S.eventsAll ? all : all.slice(-5);
    const rows = shown.map((e) => `<li class="jb-ev k-${esc(String(e.kind || "").replace(/[^\w-]/g, ""))}"><span class="jb-dot" aria-hidden="true"></span><span class="jb-evt">${MB.u(e.text)}</span><time class="jb-evw mono" datetime="${new Date(e.at).toISOString()}">${esc(clock(e.at))}</time></li>`).join("");
    const more = all.length > 5 ? `<button type="button" class="rm-more" data-jb="events" data-fk="events" aria-expanded="${S.eventsAll}">${S.eventsAll ? "Show fewer" : `Show all ${all.length}`}${I.chev}</button>` : "";
    return `<section class="jb-sec"><div class="rm-sec"><h2>What happened</h2><span class="rm-grow"></span>${more}</div><ol class="d-card rm-card jb-evs">${rows}</ol></section>`;
  }

  // Needs you: this job's open cards, answerable in place like the rows on Today.
  // One card for every question (web/features/cards.js): the row size, with this page's own data-jb controls.
  const needRow = (c) => MB.card(c, { size: "row", hook: "jb", bot: memberOf(c.botId), choose: S.choose === c.messageId, pending: S.pending.has(c.messageId), noJob: true });

  const needsHtml = (d) => (d.cards || []).length
    ? `<section class="jb-sec"><div class="rm-sec near"><h2>Needs you</h2><span class="rm-pager mono">${d.cards.length}</span></div><div class="d-card rm-card">${d.cards.map(needRow).join("")}</div></section>` : "";

  // Results: the result line, then the files the job made (each opens in the Library).
  function resultsHtml(d) {
    const j = d.job;
    const files = (j.results || []).map((r) => `<button type="button" class="mb-row jb-file" data-jb="file" data-fk="file${esc(String(r.id).replace(/[^\w-]/g, "_"))}" title="Open the Library">${I.file}<span class="grow"><span class="jb-fname ell">${MB.u(r.title || baseName(r.ref))}</span><span class="jb-fsub mono ell">${esc(r.ref || "")}</span></span>${r.state === "review" ? `<span class="rm-chip work">Ready to review</span>` : r.state === "rejected" ? `<span class="rm-chip stop">Rejected</span>` : ""}<span class="jb-fgo">${I.right}</span></button>`).join("");
    const line = j.result ? `<div class="mb-row jb-result"><p>${MB.u(MB.plainSrc(j.result, true))}</p></div>` : "";
    if (!line && !files) return ""; // hide what is empty (A2)
    const body = line + files;
    return `<section class="jb-sec"><div class="rm-sec"><h2>Results</h2></div><div class="d-card rm-card">${body}</div></section>`;
  }

  // Notes: the last four, with Show all.
  function noteRow(n) {
    const from = n.fromId ? memberOf(n.fromId) : null;
    const to = n.toId ? memberOf(n.toId) : null;
    const face = (b) => (b ? MB.avatarP(b, 18, { identity: true }) : `<span class="rm-me sm">${esc((MB.me()?.name || "Y")[0].toUpperCase())}</span>`);
    const who = `${n.fromId ? n.from : "You"}${n.toId || n.kind !== "decision" ? ` to ${n.toId ? n.to : "you"}` : ""}`;
    const cls = String(n.kind || "").replace(/_/g, "-");
    const file = n.file ? ` <span class="mb-chip mono rm-file">${I.file}${esc(baseName(n.file))}</span>` : "";
    const hasTo = !!(n.toId || n.kind !== "decision");
    return `<div class="rm-note"><span class="rm-ft" title="${esc(who)}">${face(from)}${hasTo ? `<i aria-hidden="true">${I.right}</i>${face(to)}` : ""}</span><span class="rm-ty t-${esc(cls)}"><span class="rm-sr">${esc(who)}: </span>${esc(n.type || n.kind)}</span><span class="rm-tx">${MB.u(n.text)}${file}</span></div>`;
  }
  function notesHtml(d) {
    const all = d.notes || [], shown = S.notesAll ? all : all.slice(-4);
    if (!all.length) return ""; // hide what is empty (A2)
    return `<section class="jb-sec"><div class="rm-sec"><h2>Notes</h2><span class="rm-pager mono">${all.length ? plural(all.length, "note", "notes") : ""}</span><span class="rm-grow"></span>
        ${all.length > 4 ? `<button type="button" class="rm-more" data-jb="notes" data-fk="notes" aria-expanded="${S.notesAll}">${S.notesAll ? "Show fewer" : "Show all"}${I.chev}</button>` : ""}</div>
      <div class="d-card rm-card rm-notes">${shown.length ? shown.map(noteRow).join("") : `<div class="mb-row"><div class="mb-sub">No notes yet.</div></div>`}</div></section>`;
  }

  // Decisions made on this job, each with Reopen.
  function decisionsHtml(d) {
    const list = d.decisions || [];
    if (!list.length) return "";
    const rows = list.map((x) => {
      const b = memberOf(x.byId);
      const form = S.reopen === x.id ? `<form class="rm-reopen" data-jb-form="reopen" novalidate data-did="${x.id}"><input type="text" maxlength="200" placeholder="Why? (optional)" aria-label="Why reopen this?" data-keep="reopen${x.id}" data-fk="reopen${x.id}" autocomplete="off" />
          ${btn("Reopen it", 'type="submit" data-fk="reopen-go"', "sm primary")}${btn("Cancel", 'data-jb="reopen-cancel" data-fk="reopen-cancel"', "sm ghost")}${S.err ? `<span class="rm-err" role="alert">${esc(S.err)}</span>` : ""}</form>` : "";
      const right = x.reopenedAt ? `<span class="rm-reopened mono">Reopened</span>` : d.projectStatus === "done" ? "" : btn("Reopen", `data-jb="reopen" data-did="${x.id}" data-fk="reopen-${x.id}" aria-label="${esc(`Reopen: ${x.text}`)}"`, "sm ghost");
      return `<div class="mb-row rm-decision"><span class="rm-av">${b ? MB.avatarP(b, 20, { identity: true }) : ""}</span><div class="grow"><div class="rm-dt">${MB.u(MB.plainSrc(x.text, true))}</div>${x.how ? `<div class="mb-sub">${MB.u(x.how)}</div>` : ""}${form}</div>${right}</div>`;
    }).join("");
    return `<section class="jb-sec"><div class="rm-sec"><h2>Decided without you</h2><span class="rm-pager mono">${d.projectStatus === "done" ? "" : "you can reopen any of these"}</span></div><div class="d-card rm-card">${rows}</div></section>`;
  }

  function build() {
    if (S.missing) return `<div class="jb-page"><div class="mb-empty"><div class="t" tabindex="-1">This job isn't here.</div><div class="s">It may have been removed, or its sprint was closed a while ago.</div>${btn("Back to Today", 'data-jb="today" data-fk="today"', "primary")}</div></div>`;
    if (!S.id) return `<div class="jb-page"><div class="mb-empty"><div class="t">No job is open</div><div class="s">Pick a job from a sprint.</div></div></div>`;
    const d = S.data;
    if (!d && S.failed) return `<div class="jb-page"><div class="mb-empty"><div class="t" tabindex="-1">Couldn't load this job.</div><div class="s">Check your connection, then try again.</div>${btn("Try again", 'data-jb="retry" data-fk="retry"', "primary")}</div></div>`;
    if (!d) return `<div class="jb-page"><div class="mb-empty"><div class="s">Loading…</div></div></div>`;
    const j = d.job;
    return `<div class="jb-page">
      <header class="jb-bar"><button type="button" class="icon-btn" data-jb="back" data-fk="back" title="Back to the sprint" aria-label="Back to the sprint">${I.back}</button><span class="jb-crumb ell">${j.project ? MB.u(j.project) : "Today"}</span></header>
      <div class="jb-body">${head(d)}${workHtml(d)}${needsHtml(d)}${resultsHtml(d)}${checklistHtml(d)}${eventsHtml()}${notesHtml(d)}${decisionsHtml(d)}</div></div>`;
  }

  // Each face carries its own clip id, so two paints of the same page differ only by those numbers: compare without them.
  const same = (h) => h.replace(/\bfb\d+\b/g, "fb");
  function paint() {
    if (!host || !host.isConnected || MB.state.view !== "job") { host = null; return; }
    paintHeader();
    const html = build();
    if (same(html) === lastHtml && host.firstChild) return;
    const act = document.activeElement;
    const inside = act && host.contains(act);
    const fk = inside ? act.closest("[data-fk]")?.dataset.fk : null;
    const sel = inside && act.matches("input, textarea") ? [act.selectionStart, act.selectionEnd] : null;
    const vals = {};
    host.querySelectorAll("[data-keep]").forEach((el) => { vals[el.dataset.keep] = el.value; });
    const top = host.scrollTop;
    lastHtml = same(html);
    host.innerHTML = html;
    host.scrollTop = top;
    host.querySelectorAll("[data-keep]").forEach((el) => { if (vals[el.dataset.keep] != null) el.value = vals[el.dataset.keep]; });
    if (S.focusHead && !fk) { // a job was just opened: focus its heading (not BODY), once
      const h = host.querySelector(".jb-hm h1, .mb-empty .t");
      if (h) { h.focus({ preventScroll: true }); S.focusHead = false; }
    }
    if (fk) {
      const el = host.querySelector(`[data-fk="${CSS.escape(fk)}"]`);
      if (el) { el.focus({ preventScroll: true }); if (sel && el.setSelectionRange) try { el.setSelectionRange(sel[0], sel[1]); } catch { /* not a text field */ } }
    }
  }
  // The phone's top bar carries the job's title (the page draws its own bar on a laptop).
  function paintHeader() {
    const title = document.getElementById("view-title");
    if (title) title.textContent = S.data?.job?.project || "Job"; // the page's own heading carries the job's title: show it once
  }

  // ---- actions ------------------------------------------------------------------------
  async function answerCard(c, k) {
    if (S.pending.has(c.messageId)) return;
    S.pending.add(c.messageId);
    S.choose = null;
    paint();
    try {
      const it = waitingItem(c.messageId);
      if (it?.answerable && MB.waiting?.answer) await MB.waiting.answer(it, k);
      else await MB.api("POST", `/api/bots/${c.botId}/messages`, { text: c.options[k], answer: { messageId: c.messageId, option: k } });
    } catch (err) { fail(/already answered|stopped waiting/i.test(err.message) ? new Error("That was already answered or has expired.") : err); }
    S.pending.delete(c.messageId);
    await load();
  }

  async function act(name, t) {
    const d = S.data;
    S.focusHead = name === "retry"; // the owner has acted: leave focus where they put it (Try again removes its own button, so the heading takes it)
    try {
      switch (name) {
        case "retry": S.failed = false; paint(); load(); return;
        case "back": return back();
        case "today": return void MB.openView("waiting");
        case "project": if (d?.job?.projectId) MB.rooms?.open?.(d.job.projectId); return;
        case "file": return void MB.openView("library");
        case "notes": S.notesAll = !S.notesAll; break;
        case "events": S.eventsAll = !S.eventsAll; break;
        case "stop":
        case "resume": {
          if (!d || S.busy) return;
          S.busy = name; paint();
          try {
            await MB.api("POST", `/api/jobs/${d.job.id}/${name}`);
            MB.toast(name === "stop" ? `Stopped #${d.job.n}. Its notes wait until you resume it.` : `#${d.job.n} is working again.`);
          } finally { S.busy = ""; }
          await load();
          host?.querySelector(`[data-fk="${name === "stop" ? "resume" : "stop"}"]`)?.focus();
          return;
        }
        case "reopen": S.reopen = +t.dataset.did; S.err = ""; paint(); host?.querySelector(`[data-fk="reopen${t.dataset.did}"]`)?.focus(); return;
        case "reopen-cancel": { const x = S.reopen; S.reopen = null; paint(); host?.querySelector(`[data-fk="reopen-${x}"]`)?.focus(); return; }
        case "choose": S.choose = S.choose === +t.dataset.m ? null : +t.dataset.m; break;
        case "answer": { const c = d?.cards.find((x) => x.messageId === +t.dataset.m); if (c) await answerCard(c, +t.dataset.k); return; }
        case "open-card": {
          const c = d?.cards.find((x) => x.messageId === +t.dataset.m), it = c && waitingItem(c.messageId);
          if (it && MB.waiting?.open) MB.waiting.open(it); else if (c) MB.openBot(c.botId);
          return;
        }
        default: return;
      }
      paint();
    } catch (err) { fail(err); paint(); }
  }

  async function submit(form) {
    const d = S.data;
    if (!d || form.dataset.jbForm !== "reopen") return;
    const did = +form.dataset.did;
    const val = (form.querySelector("[data-keep]")?.value || "").trim();
    try {
      await MB.api("POST", `/api/rooms/${encodeURIComponent(d.job.projectId)}/decisions/${did}/reopen`, { reason: val });
      S.reopen = null; S.err = "";
      MB.toast(`Reopened. ${MB.bot(d.lead)?.name || "The lead"} has it again.`);
      await load();
      host?.querySelector(`[data-fk="reopen-${did}"]`)?.focus();
    } catch (err) { S.err = MB.plain(err.message) || "That didn't work."; paint(); }
  }

  function wire(el) {
    if (el.dataset.jbWired) return; // Today and the sprint page keep their own flags on this same element
    el.dataset.jbWired = "1";
    el.addEventListener("click", (e) => {
      if (MB.state.view !== "job") return;
      const t = e.target.closest("[data-jb]");
      if (t) act(t.dataset.jb, t);
    });
    el.addEventListener("submit", (e) => { const f = e.target.closest("[data-jb-form]"); if (f && MB.state.view === "job") { e.preventDefault(); submit(f); } });
  }

  MB.view({
    id: "job", title: "Job", order: 41, nav: false, header: false, layout: "full", hideInBox: true,
    render(el) {
      host = el;
      lastHtml = "";
      const hashId = idFromHash();
      if (hashId !== S.id) { S.id = hashId; S.data = null; S.missing = false; resetUi(); }
      S.missing = S.missing || !hashId; // a bad address (#job/0, #job/12abc) is a job that is not here
      S.focusHead = true;
      wire(el);
      paint();
      load();
    },
  });

  // Escape closes the reopen form.
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || e.defaultPrevented || MB.state.view !== "job" || S.reopen == null) return;
    if (document.querySelector(".pol-pal:not([hidden]), .modal-backdrop")) return;
    e.preventDefault();
    act("reopen-cancel");
  });

  MB.on("room", reload);
  MB.on("job", (e) => { if (e && +e.jobId === S.id) reload(); });
  MB.on("waiting", reload);
  MB.on("resync", reload);
  MB.on("bot", () => { if (MB.state.view === "job") soon("paint", paint, 120); });

  MB.jobs = {
    open: (id) => open(id),
    // The job the page shows, as the server sent it (or null).
    current: () => S.data,
  };
})();
