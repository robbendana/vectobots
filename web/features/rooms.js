// MegaBots feature: rooms. A room is a few Bots with one goal and one lead. This file draws the Rooms section in the
// left column, the room page, the room controls and the New room window, and gives Today the room chip.
// All state lives on the server (/api/rooms). The page reloads on the live event { type: "room" }.
(() => {
  "use strict";
  const { esc } = MB;
  const MEMBERS_MAX = 8; // mirrors the server limit MEMBERS_MAX: only used to stop a pick over the limit

  const S = {
    list: [], // every room the server lists (closed ones too; the column shows the rest)
    cards: {}, // message id -> { roomId, name, frees } for open room cards
    off: false, // the server has no rooms module
    id: null, // the room the page shows
    page: null, // GET /rooms/{id}
    missing: false,
    notesAll: false, how: false,
    menu: false,
    confirm: false, // "Close this room?" is showing
    raise: false, // the raise-the-budget form is open
    reopen: null, // id of the decision being reopened
    choose: null, // message id of a card whose choices are open
    pending: new Set(), // message ids being answered right now
    err: {}, // inline messages by form
    chat: null, // GET /rooms/{id}/chat: { items, more, unread, leadBusyOn, lead } (A2)
    older: [], // earlier chat rows, loaded with "Show earlier"
    sub: null, // null = the sprint page; else one tucked list: chat, jobs, notes, decisions, how
    stick: true, // the chat keeps to its last row
  };
  let host = null; // the page body, while the page is open
  let lastHtml = "";

  const ic = (d) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const I = {
    plus: ic('<path d="M12 5v14M5 12h14"/>'),
    check: ic('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
    more: ic('<circle cx="5.5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="18.5" cy="12" r="1.2"/>'),
    right: ic('<path d="M9 6l6 6-6 6"/>'),
    chev: ic('<path d="M6 9l6 6 6-6"/>'),
    up: ic('<path d="M12 19V6M6 12l6-6 6 6"/>'),
    bolt: ic('<path d="M13 3L5 13.5h6L10 21l8-10.5h-6z"/>'),
    file: ic('<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>'),
    info: ic('<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 8h.01"/>'),
    x: ic('<path d="M6 6l12 12M18 6L6 18"/>'),
    panel: ic('<rect x="3.5" y="5" width="17" height="14" rx="2"/><path d="M14.5 5v14"/>'),
  };
  // A long web address or file name breaks at its dots and slashes, not in the middle of a word.
  const breakable = (t) => String(t == null ? "" : t).split(/(\s+)/).map((w) => (w.length > 24 ? w.replace(/[\/.\-_?&=]/g, "$&\u0000").split("\u0000").map(esc).join("<wbr>") : esc(w))).join("");

  // ---- small helpers -----------------------------------------------------------------
  const live = () => S.list.filter((r) => r.status !== "done");
  const money = (x) => `$${(Number(x) || 0).toFixed(2)}`;
  const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
  const AI = { claude: "Claude", codex: "Codex", pi: "Pi" };
  const aiName = (m) => AI[m.harness] || (MB.harnessName ? MB.harnessName(m.harness) : m.harness) || "";
  const baseName = (p) => String(p || "").split(/[\\/]/).filter(Boolean).pop() || "";
  const owner = () => (MB.me()?.name || "").trim()[0]?.toUpperCase() || "Y";
  const fkey = (s) => String(s).replace(/[^\w-]/g, "_");
  const btn = (label, attrs, cls = "") => `<button ${/\btype=/.test(attrs) ? "" : 'type="button"'} class="mb-btn ${cls}" ${attrs}>${label}</button>`;
  const memberOf = (id) => S.page?.members.find((m) => m.id === id) || MB.bot(id) || null;
  const av = (b, size) => (b ? MB.avatar(b.color, b.shape, size, b.id) : `<span class="rm-me sm">?</span>`);
  const waitingItem = (messageId) => { try { return MB.waiting?.data?.().open.find((i) => i.messageId === messageId) || null; } catch { return null; } };
  const timers = {};
  const soon = (key, fn, ms = 200) => { clearTimeout(timers[key]); timers[key] = setTimeout(fn, ms); };
  const fail = (err) => MB.toast(MB.plain(err?.message) || "That didn't work. Try again.", { kind: "error" });

  // ---- data ---------------------------------------------------------------------------
  async function loadList() {
    try {
      const list = await MB.api("GET", "/api/rooms");
      S.list = Array.isArray(list) ? list : [];
      S.off = false;
    } catch (err) {
      S.list = [];
      S.off = err.status === 404; // no rooms module on this server: the column stays without the section
    }
    try { S.cards = (await MB.api("GET", "/api/rooms/cards")) || {}; } catch { S.cards = {}; }
    paintSide();
    try { MB.waiting?.repaint?.(); } catch { /* Today paints itself later */ }
    if (S.id && MB.state.view === "room") loadPage();
  }

  async function loadPage() {
    const id = S.id;
    if (!id) return;
    try {
      const enc = encodeURIComponent(id);
      const [page, chat] = await Promise.all([MB.api("GET", `/api/rooms/${enc}`), MB.api("GET", `/api/rooms/${enc}/chat?limit=50`).catch(() => null)]);
      if (id !== S.id) return;
      S.page = page;
      S.chat = chat;
      S.missing = false;
      if (chat && chat.unread > 0 && MB.state.view === "room" && !document.hidden) soon("seen", () => markSeen(id), 600);
    } catch (err) {
      if (id !== S.id) return;
      if (err.status === 404) S.missing = true; else console.error(err);
    }
    paint();
  }

  const reload = () => soon("reload", loadList, 150);

  // The owner opened the project: the lead's answers and the events so far are read.
  async function markSeen(id) {
    try { await MB.api("POST", `/api/rooms/${encodeURIComponent(id)}/seen`); } catch { return; }
    const r = S.list.find((x) => x.id === id);
    if (r && r.unread) { r.unread = false; paintSide(); }
  }
  // Earlier rows of the chat, 50 at a time.
  async function loadOlder() {
    const p = S.page, first = (S.older[0] || S.chat?.items?.[0]);
    if (!p || !first) return;
    try {
      const r = await MB.api("GET", `/api/rooms/${encodeURIComponent(p.id)}/chat?limit=50&before=${encodeURIComponent(first.id)}`);
      S.older = [...(r.items || []), ...S.older];
      S.chat.more = !!r.more;
      S.stick = false;
      paint();
    } catch (err) { fail(err); }
  }

  // ---- the left column ----------------------------------------------------------------
  // The line under a sprint's name comes from the server's job counts (`jobs`): "1 needs you" (amber) then "2 working", else
  // "2 working", else "3 of 6 done", else "<Lead> leads". A paused project says "Paused".
  const needsWord = (n) => `${n} ${n === 1 ? "needs" : "need"} you`;
  function sideLine(r) {
    const c = r.jobs || {};
    if (r.status === "paused") return { st: r.stopReason === "owner" ? "idle" : "needs", amber: r.stopReason !== "owner", html: "Paused", text: "Paused" };
    const parts = [], text = [];
    if (c.needsYou > 0) { parts.push(`<span class="rm-amber">${needsWord(c.needsYou)}</span>`); text.push(needsWord(c.needsYou)); }
    if (c.review > 0) { parts.push(`${c.review} to review`); text.push(`${c.review} to review`); }
    if (c.working > 0) { parts.push(`${c.working} working`); text.push(`${c.working} working`); }
    if (parts.length) return { st: c.needsYou > 0 ? "needs" : c.working > 0 ? "working" : "idle", html: parts.join(" · "), text: text.join(" · ") };
    if (c.done > 0) return { st: "idle", html: `${c.done} of ${c.total}`, text: `${c.done} of ${c.total}` };
    const lead = MB.bot(r.lead)?.name || r.leadName;
    return { st: "idle", html: lead ? `${esc(lead)} leads` : "Idle", text: lead ? `${lead} leads` : "Idle" };
  }
  // Up to three small still faces, lead first, then "+2" for the rest (the palette and other small spots).
  function stack(r, size = 22, flat = false, max = 3) {
    const ids = [r.lead, ...(r.members || []).filter((m) => m !== r.lead)];
    const bots = ids.slice(0, max).map((id) => MB.bot(id)).filter(Boolean);
    const extra = Math.max(0, ids.length - max);
    return `<span class="rm-stack ${flat ? "flat" : ""}" style="--s:${size}px">${bots.map((b) => MB.avatarP(b, size, { identity: true })).join("")}${extra ? `<i class="rm-extra">+${extra}</i>` : ""}</span>`;
  }
  // A sprint's cell on the wall: its member faces (still, they say who), the name, one line, and ten pips for the budget used.
  function quilt(r) { return stack(r, 24, false, 1); }
  const pips = (r) => {
    const lit = r.budget > 0 ? Math.min(10, Math.ceil((r.spent || 0) / r.budget * 10 - 1e-9)) : 0;
    return `<span class="rm-pips ${lit >= 8 ? "hot" : ""}" role="img" aria-label="${esc(`${money(r.spent)} of ${money(r.budget)} used`)}">${Array.from({ length: 10 }, (_, k) => `<i class="${k < lit ? "on" : ""}"></i>`).join("")}</span>`;
  };
  // The counts above a sprint's jobs: "2 working · 1 needs you · 3 of 6 done" (from the server's counts, nothing worked out here).
  function countsLine(c) {
    const parts = [];
    if (c.working > 0) parts.push(`${c.working} working`);
    if (c.needsYou > 0) parts.push(needsWord(c.needsYou));
    if (c.review > 0) parts.push(`${c.review} to review`);
    if (c.total > 0) parts.push(`${c.done} of ${c.total} done`);
    return parts.join(" · ");
  }
  // One plain word for the header: Working…, Waiting, Needs you, Done; nothing when idle.
  const stateWord = (p) => {
    const j = p.jobs || {};
    if (p.status === "done") return ["done", "Done"];
    if ((p.cards || []).length || j.needsYou > 0) return ["needs", "Needs you"];
    if (p.status === "paused") return ["wait", "Waiting"];
    if (j.working > 0 || j.review > 0) return ["work", "Working…"];
    return null;
  };
  const stateHtml = (p, cls = "") => { const w = stateWord(p); return w ? `<span class="hstat ${w[0]} ${cls}" role="status">${w[1]}</span>` : ""; };
  let sideHtml = "";
  const same = (h) => h.replace(/\bfb\d+\b/g, "fb");
  function paintSide() {
    const el = document.getElementById("rm-side");
    if (!el) return;
    el.hidden = S.off;
    if (S.off) return;
    const rows = live().map((r, i) => ({ r, i, n: (r.jobs?.needsYou || 0) > 0 || (r.status === "paused" && r.stopReason !== "owner") ? 0 : 1 }))
      .sort((a, b) => (MB.pins ? MB.pins.rank("sprint", a.r.id) - MB.pins.rank("sprint", b.r.id) : 0) || a.n - b.n || a.i - b.i).map((x) => x.r);
    const html = `<div class="rm-label"><span class="eyebrow">Sprints</span><button type="button" class="icon-btn sm" data-rm="new" data-fk="rm-new" title="New Sprint" aria-label="New Sprint">${I.plus}</button></div><div class="rm-wall">${rows.map((r, i) => {
      const L = sideLine(r);
      const lead = MB.bot(r.lead);
      const on = MB.state.view === "room" && S.id === r.id;
      return `<button type="button" class="bot-row cell wide room-row s-${L.st} ${L.st === "idle" ? "rm-idle" : ""} ${on ? "on active" : ""}" data-rid="${esc(r.id)}" data-t="${(r.updatedAt || 0) < 1e12 ? (r.updatedAt || 0) * 1000 : r.updatedAt}" data-fk="rid-${fkey(r.id)}" data-p="${(r.jobs?.total > 0 ? (r.jobs.done || 0) / r.jobs.total : 0).toFixed(2)}" style="--c:${esc(lead?.color || "#9aa0aa")};--i:${i}" title="${esc(r.name)}">${quilt(r)}
        <span class="meta"><span class="name"><span class="ell">${MB.u(r.name)}</span>${r.unread && !on ? `<i class="rm-unread" role="img" aria-label="New in this sprint"></i>` : ""}</span><span class="preview ${L.amber ? "needs" : ""}">${L.html}</span>${pips(r)}</span></button>`;
    }).join("")}</div>`;
    if (same(html) === sideHtml) return;
    const fk = el.contains(document.activeElement) ? document.activeElement.dataset.fk : null;
    sideHtml = same(html);
    el.innerHTML = html;
    if (fk) el.querySelector(`[data-fk="${fk}"]`)?.focus({ preventScroll: true });
  }

  // ---- opening a room -----------------------------------------------------------------
  function resetUi() {
    S.menu = false; S.confirm = false; S.raise = false; S.reopen = null; S.choose = null; S.notesAll = false; S.err = {};
    S.chat = null; S.older = []; S.sub = null; S.stick = true;
  }
  function open(id) {
    if (!id) return;
    id = String(id);
    if (id !== S.id) { S.id = id; S.page = null; S.missing = false; resetUi(); }
    document.querySelector(".app").classList.add("mobile-main");
    const hash = `#view=room&id=${encodeURIComponent(id)}`;
    const already = MB.state.view === "room";
    if (location.hash !== hash) location.hash = hash.slice(1);
    if (already) MB.rerenderView(); // the same page: no hashchange will draw it
  }
  // Back and forward between rooms, or a link to a room.
  addEventListener("hashchange", () => {
    if (MB.state.view !== "room") return;
    const id = idFromHash();
    if (id && id !== S.id) { S.id = id; S.page = null; S.missing = false; resetUi(); MB.rerenderView(); }
  });
  const idFromHash = () => { const m = location.hash.match(/^#view=room&id=([\w-]+)/); return m ? decodeURIComponent(m[1]) : null; };

  // Phone: the back arrow on a room goes to the Bots, not to Today.
  document.addEventListener("click", (e) => {
    if (MB.state.view !== "room" || !e.target.closest("#view [data-mobile-back]")) return;
    e.stopPropagation();
    document.querySelector(".app").classList.remove("mobile-main");
    location.hash = "";
  }, true);

  // ---- the page -----------------------------------------------------------------------
  const budgetPct = (p) => Math.max(0, Math.min(100, p.budget > 0 ? (p.spent / p.budget) * 100 : 0));
  // Money is detail: the limit shows in the header only from 80 percent, as amber text. Below that it is the first row of the "..." menu.
  const budgetHtml = (p, cls = "") => (budgetPct(p) >= 80 ? `<span class="rm-budget hot ${cls}" title="This sprint stops and asks you at ${money(p.budget)}"><span class="mono">${money(p.spent)} of ${money(p.budget)}</span></span>` : "");
  const menuBtn = (p) => (`<button type="button" class="icon-btn" data-rm="menu" data-fk="menu" title="Sprint controls" aria-label="Sprint controls" aria-haspopup="menu" aria-expanded="false">${I.more}</button>`);

  function banner(p) {
    if (p.status === "done") return `<div class="rm-banner">${I.info}<div class="rm-bt"><b>This sprint is closed.</b> No Bot works on it any more. It stays here to read.</div></div>`;
    if (p.status !== "paused") return "";
    const r = p.stopReason;
    let title, text, label;
    if (r === "budget") { title = `This sprint stopped at its ${money(p.budget)} budget.`; text = `${money(p.spent)} spent. Raise the budget to let it carry on, or close the sprint.`; label = "Raise the budget"; }
    else if (r === "notes") { title = `This sprint stopped at ${p.noteCap} notes.`; text = "That is its limit. Raise the limit to let it carry on, or close the sprint."; label = "Raise the note limit"; }
    else if (r === "owner" || !r) { title = "You paused this sprint."; text = "Nothing new reaches its Bots. Notes you send are kept and go out when you resume."; label = "Resume"; }
    else { title = "This sprint is paused."; text = "Nothing new reaches its Bots. Notes you send are kept and go out when you resume."; label = "Resume"; } // only an owner pause says "You paused"
    const fixes = r === "budget" || r === "notes";
    let form = "";
    if (fixes && S.raise) {
      const notes = r === "notes";
      const start = notes ? p.noteCap + 50 : Math.max(p.budget + 2, Math.ceil(p.spent) + 2);
      form = `<form class="rm-raise" data-rm-form="raise" novalidate><label class="rm-fieldline"><span>${notes ? "New note limit" : "New budget in US dollars"}</span>
        <input type="number" inputmode="${notes ? "numeric" : "decimal"}" min="${notes ? p.noteCap + 1 : p.spent.toFixed(2)}" max="${notes ? 10000 : 100000}" step="${notes ? 10 : 0.5}" value="${start}" data-keep="raise" data-fk="raise" aria-label="${notes ? "New note limit" : "New budget in US dollars"}" /></label>
        ${btn("Raise it and carry on", 'type="submit" data-fk="raise-go"', "sm primary")}${btn("Cancel", 'data-rm="raise-cancel" data-fk="raise-cancel"', "sm ghost")}
        ${S.err.raise ? `<span class="rm-err" role="alert">${esc(S.err.raise)}</span>` : ""}</form>`;
    }
    return `<div class="rm-banner warn" role="status">${I.info}<div class="rm-bt"><b>${esc(title)}</b> ${esc(text)}${form}</div>
      ${form ? "" : btn(esc(label), `data-rm="${fixes ? "raise" : "resume"}" data-fk="fix"`, "sm signal")}</div>`;
  }

  function confirmHtml() {
    if (!S.confirm) return "";
    return `<div class="rm-banner" role="alertdialog" aria-label="Close this sprint?" aria-describedby="rm-confirm-text"><div class="rm-bt" id="rm-confirm-text"><b>Close this sprint?</b> Its Bots stop working on it, it leaves your list, and it cannot be opened again.</div>
      ${btn("Keep it open", 'data-rm="close-no" data-fk="close-no"', "sm")}${btn("Close sprint", 'data-rm="close-yes" data-fk="close-yes"', "sm danger")}</div>`;
  }

  function memberChips(p) {
    return `<div class="rm-members">${p.members.map((m) => {
      const b = MB.bot(m.id) || m;
      return `<span class="rm-member">${esc(m.name)}${m.lead ? "<small>leads</small>" : ""}</span>`;
    }).join("")}</div>`;
  }

  // Needs you: the room's open cards, answerable in place like the rows on Today.
  // One card for every question (web/features/cards.js): the row size, with this page's own data-rm controls.
  const needRow = (c) => MB.card(c, { size: "row", hook: "rm", bot: memberOf(c.botId), choose: S.choose === c.messageId, pending: S.pending.has(c.messageId), face: av });


  // Jobs. Every row is a button that opens the job. The status chip and the words come from the server (`status`, `line`); nothing is
  // worked out here except the order: needs you, working, stopped, not started or waiting, done.
  const JOB_ORDER = (j) => (j.status === "needs_you" && !j.parked ? 0 : j.status === "working" || j.status === "review" ? 1 : j.status === "stopped" ? 2 : j.status === "done" ? 4 : 3);
  const chipWord = (j) => String(j.line || "").split(":")[0];
  const chipCls = (j) => (j.parked ? "wait" : { needs_you: "needs", working: "work", review: "work", stopped: "stop", done: "done" }[j.status] || "wait");
  // A job's owner shows the mood of that job (a row about current work), not the Bot's resting face.
  const jobFace = (o, j, size) => (o ? MB.avatarP(o, size, { state: MB.jobMood(j) }) : `<span class="rm-me sm">?</span>`);
  function jobRows(p) {
    const jobs = (p.pieces || []).slice().sort((a, b) => JOB_ORDER(a) - JOB_ORDER(b) || a.n - b.n);
    const row = (j) => {
      const o = MB.bot(j.ownerId) || memberOf(j.ownerId);
      const sub = j.status === "done" && j.result ? `<span class="rm-jsub ell">${MB.u(MB.plainSrc(j.result, true))}</span>` : "";
      return `<button type="button" class="mb-row rm-piece rm-job" data-rm="job" data-job="${j.id}" data-fk="job${j.id}" aria-label="${esc(`Open job ${j.n}: ${j.title}`)}"><span class="rm-jface">${jobFace(o, j, 26)}</span>
        <span class="grow"><span class="rm-title ell"><span class="rm-jn mono">#${j.n}</span>${MB.u(j.title)}</span>${sub}</span>
        <span class="rm-own">${esc(j.owner || o?.name || "")}</span><span class="rm-chip ${chipCls(j)}">${esc(chipWord(j))}</span></button>`;
    };
    // Open jobs first; finished ones sit behind a closed fold at the end of the list.
    const open = jobs.filter((j) => j.status !== "done"), fin = jobs.filter((j) => j.status === "done");
    const fold = fin.length ? `<details class="more rm-fin" ${S.finOpen ? "open" : ""}><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>Show ${fin.length} finished ${fin.length === 1 ? "job" : "jobs"}</span></summary><div class="more-b">${fin.map(row).join("")}</div></details>` : "";
    return open.map(row).join("") + fold;
  }
  function jobsHtml(p) {
    const rows = (p.pieces || []).length ? jobRows(p) : `<div class="mb-row"><div class="mb-sub">No jobs yet. ${esc(p.leadName || "The lead")} plans them first.</div></div>`;
    return `<section><div class="rm-sec"><h2>Jobs</h2><span class="rm-pager mono">${esc(countsLine(p.jobs || {}))}</span></div><div class="d-card rm-card">${rows}</div></section>`;
  }

  function decisionsHtml(p) {
    const rows = p.decisions.length ? p.decisions.map((d) => {
      const b = memberOf(d.byId);
      const form = S.reopen === d.id ? `<form class="rm-reopen" data-rm-form="reopen" novalidate data-did="${d.id}"><input type="text" maxlength="200" placeholder="Why? (optional)" aria-label="Why reopen this?" data-keep="reopen${d.id}" data-fk="reopen${d.id}" autocomplete="off" />
          ${btn("Reopen it", 'type="submit" data-fk="reopen-go"', "sm primary")}${btn("Cancel", 'data-rm="reopen-cancel" data-fk="reopen-cancel"', "sm ghost")}${S.err.reopen ? `<span class="rm-err" role="alert">${esc(S.err.reopen)}</span>` : ""}</form>` : "";
      const right = d.reopenedAt ? `<span class="rm-reopened mono">Reopened</span>` : p.status === "done" ? "" : btn("Reopen", `data-rm="reopen" data-did="${d.id}" data-fk="reopen-${d.id}" aria-label="Reopen: ${esc(d.text)}"`, "sm ghost");
      return `<div class="mb-row rm-decision"><span class="rm-av">${av(b, 20)}</span><div class="grow"><div class="rm-dt">${MB.u(MB.plainSrc(d.text, true))}</div>${d.how ? `<div class="mb-sub">${MB.u(d.how)}</div>` : ""}${form}</div>${right}</div>`;
    }).join("") : `<div class="mb-row"><div class="mb-sub">Nothing decided yet. ${esc(p.leadName || "The lead")} records a decision here when the Bots settle one on their own.</div></div>`;
    return `<section><div class="rm-sec"><h2>Decided without you</h2><span class="rm-pager mono">${p.decisions.length && p.status !== "done" ? "you can reopen any of these" : ""}</span></div><div class="d-card rm-card">${rows}</div></section>`;
  }

  function noteRow(p, n) {
    const from = n.fromId ? av(memberOf(n.fromId), 18) : `<span class="rm-me sm">${esc(owner())}</span>`;
    const to = n.toId ? av(memberOf(n.toId), 18) : n.kind === "decision" ? "" : `<span class="rm-me sm">${esc(owner())}</span>`;
    const who = `${n.fromId ? n.from : "You"}${to ? ` to ${n.toId ? n.to : "you"}` : ""}`;
    const cls = String(n.kind || "").replace(/_/g, "-");
    const file = n.file ? ` <span class="mb-chip mono rm-file">${I.file}${esc(baseName(n.file))}</span>` : "";
    return `<div class="rm-note"><span class="rm-ft" title="${esc(who)}">${from}${to ? `<i aria-hidden="true">${I.right}</i>${to}` : ""}</span><span class="rm-ty t-${esc(cls)}"><span class="rm-sr">${esc(who)}: </span>${esc(n.type || n.kind)}</span><span class="rm-tx">${n.opening ? esc(`Sprint opened. ${p.leadName || "The lead"} writes the plan.`) : breakable(n.text)}${file}</span></div>`;
  }

  function notesHtml(p) {
    const all = p.notes, shown = S.notesAll ? all : all.slice(-4);
    const st = p.stats || {};
    return `<section><div class="rm-sec"><h2>Notes</h2><span class="rm-pager mono">${plural(st.notes || 0, "note", "notes")} · ${plural(st.words || 0, "word", "words")}</span><span class="rm-grow"></span>
        ${all.length > 4 ? `<button type="button" class="rm-more" data-rm="notes" data-fk="notes" aria-expanded="${S.notesAll}">${S.notesAll ? "Show fewer" : "Show all"}${I.chev}</button>` : ""}</div>
      <div class="d-card rm-card rm-notes">${shown.length ? shown.map((n) => noteRow(p, n)).join("") : `<div class="mb-row"><div class="mb-sub">No notes yet.</div></div>`}</div>
</section>`;
  }

  function tellHtml(p) {
    if (p.status === "done") return "";
    const ph = `Write to ${p.leadName || "the lead"}`;
    return MB.attach.composer({ kind: "rooms", id: p.id, cls: "rm-tell", form: 'data-rm-form="tell"', textId: `rm-tell-${esc(p.id)}`, textAttrs: 'data-keep="tell" data-fk="tell"', placeholder: ph, max: 2000, micId: `rm-mic-${esc(p.id)}`, send: 'data-fk="tell-send"' });
  }

  // ---- the chat with the lead (A2) ------------------------------------------------------
  const lineBreaks = (t) => MB.linkify(esc(t)).replace(/\n/g, "<br>");
  function chatCard(it) {
    const k = it.card || {};
    const c = { messageId: k.messageId, botId: it.botId, title: k.title || it.text, options: k.options || [], frees: 0 };
    if (k.open) return `<div class="rm-crow card">${needRow(c)}</div>`;
    const opts = Array.isArray(k.options) ? k.options : [];
    const ans = typeof k.picked === "number" && opts[k.picked] != null ? opts[k.picked] : k.answer;
    const b = memberOf(it.botId);
    return `<div class="rm-crow event"><span class="rm-evface">${b ? MB.avatarP(b, 16, { identity: true }) : ""}</span><span class="rm-evt"><span class="ell">${MB.u(k.title || it.text)}</span>${ans ? `<span class="rm-ans">You: ${esc(ans)}</span>` : `<span class="rm-ans">Closed</span>`}</span></div>`;
  }
  function chatRow(it, p) {
    if (it.kind === "you") { const att = MB.attach.render(it.text, p.lead); const sp = MB.quote ? MB.quote.split(att.text) : { quotes: [], rest: att.text }; att.text = sp.rest; return `<div class="msg-row user rm-crow you"><div class="bubble">${sp.quotes.length ? MB.quote.sentHtml(sp.quotes) : ""}${att.cards}${lineBreaks(att.text)}</div>${MB.meFace(32)}</div>`; }
    if (it.kind === "lead") {
      const b = memberOf(it.botId) || memberOf(p.lead);
      return `<div class="msg-row bot rm-crow lead" data-id="sprint-${esc(String(it.id))}" data-scope="rooms:${esc(p.id)}" data-who="${esc(b?.name || p.leadName || "Lead")}"><span class="mface">${b ? MB.avatarP(b, 30, { identity: true }) : ""}</span><div class="rm-lcol"><div class="bubble">${lineBreaks(MB.plainSrc(it.text, true))}</div><div class="actions rm-acts"><button type="button" title="Read aloud" aria-label="Read aloud" data-act="speak"><svg viewBox="0 0 24 24"><path d="M11 5 6 9H3v6h3l5 4z"/><path class="wave1" d="M15.5 9.5a3.5 3.5 0 0 1 0 5"/><path class="wave2" d="M18.5 7a7 7 0 0 1 0 10"/><rect class="stopsq" x="14.5" y="8.5" width="7" height="7" rx="1"/></svg></button></div></div></div>`;
    }
    if (it.kind === "card") return chatCard(it);
    const b = it.botId ? memberOf(it.botId) : null;
    const go = it.jobId ? ` data-rm="job" data-job="${it.jobId}" data-fk="ev-${esc(it.id)}"` : "";
    const tag = it.jobId ? "button" : "div";
    return `<${tag} ${it.jobId ? 'type="button"' : ""} class="rm-crow event ${it.jobId ? "go" : ""}"${go}><span class="rm-evface">${b ? MB.avatarP(b, 16, { identity: true }) : ""}</span><span class="rm-evt">${esc(it.text)}</span></${tag}>`;
  }
  function chatHtml(p) {
    const items = [...S.older, ...(S.chat?.items || [])];
    const lead = memberOf(p.lead);
    const leadName = p.leadName || lead?.name || "The lead";
    const more = S.chat?.more ? `<button type="button" class="rm-earlier" data-rm="earlier" data-fk="earlier">Show earlier</button>` : "";
    const empty = !items.length ? `<div class="rm-hello"><span class="rm-hface">${lead ? MB.avatarP(lead, 44, { identity: true }) : ""}</span><p><b>${esc(leadName)} leads this sprint.</b> Write here to ask how it is going or to change what matters. ${esc(leadName)} answers in a few lines.</p><p class="rm-goal-s">${MB.u(p.goal)}</p></div>` : "";
    const busy = S.chat?.leadBusyOn && lead ? `<div class="msg-row bot thinking-row rm-crow lead"><span class="mface">${MB.avatarP(lead, 30, { state: "thinking" })}</span><div class="bubble" style="--c:${esc(lead.color)}"><span class="think" role="img" aria-label="${esc(leadName)} is writing"><i></i><i></i><i></i></span></div></div>` : "";
    return `<div class="rm-log" data-rm-log aria-live="polite">${more}${empty}${items.map((it) => chatRow(it, p)).join("")}${busy}</div>`;
  }

  // ---- the sprint page: the goal, what needs you, who is doing what right now, and one line for everything else ----
  const arrow = I.right;
  // One row per Bot: the job it is on and one plain word. Needs you first, then working, stopped, the rest, idle.
  function botRows(p) {
    const jobs = p.pieces || [];
    const busy = !!S.chat?.leadBusyOn;
    const rows = (p.members || []).map((m) => {
      const mine = jobs.filter((j) => j.ownerId === m.id);
      const pick = mine.find((j) => j.status === "needs_you" && !j.parked) || mine.find((j) => j.status === "working" || j.status === "review") || mine.find((j) => j.status === "stopped");
      const waiting = mine.filter((j) => j.status !== "done" && j !== pick);
      let word = "Idle", rank = 4, sub = m.lead ? "Leading the sprint" : "No job yet", cls = "";
      if (pick) {
        sub = `#${pick.n} ${pick.title}`;
        if (pick.status === "needs_you") { word = "Needs you"; rank = 0; cls = "n"; }
        else if (pick.status === "stopped") { word = "Stopped"; rank = 2; }
        else { word = "Working"; rank = 1; }
      } else if (waiting.length) { word = "Waiting"; rank = 3; sub = `#${waiting[0].n} ${waiting[0].title}`; }
      else if (mine.length) { word = "Done"; rank = 3; cls = "ok"; sub = `All ${plural(mine.length, "job", "jobs")} finished`; }
      else if (m.lead && busy) { word = "Working"; rank = 1; sub = "Writing to you"; }
      return { m, pick, word, rank, sub, cls };
    });
    return rows.map((r, i) => ({ ...r, i })).sort((a, b) => a.rank - b.rank || a.i - b.i);
  }
  function rightNow(p) {
    const rows = botRows(p);
    const jobs = p.pieces || [];
    const next = jobs.filter((j) => j.status !== "done" && !rows.some((r) => r.pick === j) && (j.parked || j.status === "not_started" || j.status === "waiting" || !["needs_you", "working", "review", "stopped"].includes(j.status)));
    const fin = jobs.filter((j) => j.status === "done");
    const doneNames = `${fin.slice(0, 2).map((j) => MB.u(j.title)).join(", ")}${fin.length > 2 ? ` +${fin.length - 2}` : ""}`;
    const foot = [next.length ? (next.length === 1 ? MB.t("Up next: 1 job waiting") : MB.t("Up next: {0} jobs waiting", next.length)) : "", fin.length ? MB.t("Done: {0}", doneNames) : ""].filter(Boolean).join(" · ");
    const body = rows.map((r) => {
      const b = MB.bot(r.m.id) || r.m;
      const face = r.pick ? jobFace(b, r.pick, 36) : MB.avatarP(b, 36, { identity: true });
      const inner = `<span class="rm-jface">${face}</span><span class="grow"><span class="rm-who ell">${esc(r.m.name)}</span><span class="rm-jsub ell">${esc(r.sub)}</span></span><span class="rm-st ${r.cls}">${r.word}</span>`;
      return r.pick ? `<button type="button" class="mb-row rm-now rm-job" data-rm="job" data-job="${r.pick.id}" data-fk="now-${esc(r.m.id)}" aria-label="${esc(`${r.m.name}: ${r.sub}. ${r.word}`)}">${inner}</button>` : `<div class="mb-row rm-now">${inner}</div>`;
    }).join("");
    return `<section><div class="rm-sec"><h2>${p.status === "done" ? "The team" : "Right now"}</h2></div><div class="d-card rm-card">${body}${foot ? `<div class="rm-foot">${foot}</div>` : ""}</div></section>`;
  }
  function goalHtml(p) {
    const c = p.jobs || {};
    const pct = c.total > 0 ? Math.round((c.done / c.total) * 100) : 0;
    const clip = (t) => { const raw = (MB.attach?.render ? MB.attach.render(String(t), p.lead).text : String(t)) || String(t); const plain = (MB.quote && MB.quote.split ? MB.quote.split(raw).rest : null) ?? raw; return MB.u(`${plain.slice(0, 220)}${plain.length > 220 ? "…" : ""}`); };
    // The latest exchange: your last line, then the lead's answer (or "is writing" while it works), so you see what you sent land.
    const items = (S.chat?.items || []).filter((it) => it.kind === "you" || it.kind === "lead");
    const last = items.slice(-2);
    const lines = last.map((it) => (it.kind === "you" ? `<p class="rm-said you"><b>You:</b> ${clip(it.text)}</p>` : `<p class="rm-said"><b>${esc(p.leadName || "The lead")}:</b> ${clip(it.text)}</p>`));
    if (last.length && last[last.length - 1].kind === "you" && S.chat?.leadBusyOn) lines.push(`<p class="rm-said wait">${esc(p.leadName || "The lead")} is writing…</p>`);
    const spend = p.budget > 0 ? ` · ${money(p.spent)} of ${money(p.budget)}` : "";
    const prog = c.total > 0 ? `<div class="rm-prog"><i role="img" aria-label="${esc(`${c.done} of ${c.total} jobs done`)}"><u style="width:${pct}%"></u></i><span>${c.done} of ${c.total} jobs done${spend}</span></div>` : `<p class="rm-said">No jobs yet. ${esc(p.leadName || "The lead")} plans them first.${spend ? ` <span class="rm-spend">${spend.slice(3)}</span>` : ""}</p>`;
    return `<section><div class="rm-sec"><h2>Goal</h2></div><p class="rm-goal-t">${breakable(p.goal)}</p>${prog}${lines.join("")}</section>`;
  }
  function needsHtml(p) {
    const cards = p.cards || [];
    const ban = banner(p);
    const stop = p.status === "paused";
    const ownerPause = stop && (p.stopReason === "owner" || !p.stopReason); // you paused it: a notice, not something that needs you
    const n = cards.length + (stop && !ownerPause ? 1 : 0);
    if (!n) return ownerPause ? ban : "";
    return `${ownerPause ? ban : ""}<section><div class="rm-sec near"><h2>Needs you</h2><span class="rm-pager mono">${n}</span></div>${stop && !ownerPause ? ban : ""}${cards.length ? `<div class="d-card rm-card">${cards.map(needRow).join("")}</div>` : ""}</section>`;
  }
  const SUBS = (p) => [
    ["chat", `Conversation with ${p.leadName || "the lead"}`, ""],
    ["jobs", "All jobs", (p.pieces || []).length],
    ["notes", "Notes between Bots", (p.notes || []).length],
    ["decisions", "Decided without you", p.decisions.length],
    ["how", "How sprints work", ""],
  ];
  function moreHtml(p) {
    return `<section><div class="rm-sec"><h2>More</h2></div><div class="d-card rm-card">${SUBS(p).filter(([k, , n]) => n !== 0).map(([k, label, n]) => `<button type="button" class="mb-row rm-morerow" data-rm="sub" data-sub="${k}" data-fk="sub-${k}"><span class="grow">${esc(label)}</span>${n !== "" ? `<span class="rm-pager mono">${n}</span>` : ""}${arrow}</button>`).join("")}</div></section>`;
  }
  function homeHtml(p) {
    return `<div class="rm-home">${confirmHtml()}${p.status === "done" ? banner(p) : ""}${sprintBotsHtml(p)}${goalHtml(p)}${needsHtml(p)}${rightNow(p)}${moreHtml(p)}</div>`;
  }
  function subHtml(p) {
    const k = S.sub, label = (SUBS(p).find((x) => x[0] === k) || [])[1] || "";
    const bar = `<div class="rm-subbar"><button type="button" class="icon-btn" data-rm="home" data-fk="sub-back" aria-label="${esc(MB.t("Back to {0}", p.name))}">${ic('<path d="M15 6l-6 6 6 6"/>')}</button><b class="ell">${esc(label)}</b></div>`;
    let body;
    if (k === "chat") body = chatHtml(p);
    else if (k === "how") body = `<div class="rm-home"><p class="rm-rules">${p.budget > 0 ? `Notes are 40 words at most. Only the Bot a note is sent to reads it. Long work goes in a file. Two rounds of debate, then ${esc(p.leadName || "the lead")} decides. The sprint stops at ${money(p.budget)} and asks you.` : `Notes are 40 words at most. Only the Bot a note is sent to reads it. Long work goes in a file. Two rounds of debate, then ${esc(p.leadName || "the lead")} decides. This sprint has no money limit.`}</p></div>`;
    else body = `<div class="rm-home">${k === "decisions" ? decisionsHtml(p) : k === "notes" ? notesHtml(p) : jobsHtml(p)}</div>`;
    return bar + body;
  }

  // Shown once the Sprint has finished (closed, or with its result), while it has Bots made for it.
  const sprintBotsHtml = (p) => ((p.status === "done" || p.result) && (p.sprintBots || []).length ? sbRender(p) : "");

  function build() {
    if (!S.id) return `<div class="rm-page"><div class="mb-empty"><div class="t">No sprint is open</div><div class="s">Pick a sprint from the left column.</div></div></div>`;
    if (S.missing) return `<div class="rm-page"><div class="mb-empty"><div class="t">This sprint is not here</div><div class="s">It may have been closed. Your open sprints are in the left column.</div></div></div>`;
    const p = S.page;
    if (!p) return `<div class="rm-page"><div class="mb-empty"><div class="s">Loading…</div></div></div>`;
    const sub = S.sub && SUBS(p).some((x) => x[0] === S.sub);
    return `<div class="rm-page rm-split">
      <header class="rm-bar chat-header fade-below" style="--c:${esc(MB.bot(p.lead)?.color || "#5b9dff")}">${MB.chatKit.header({ bot: MB.bot(p.lead), faces: "", facesLabel: p.leadName || "", title: p.name, sub: `${p.leadName || "The lead"} leads`, subClass: "idle", subExtra: stateWord(p)?.[0] === "needs" ? "" : stateHtml(p), actions: `${budgetHtml(p)}${menuBtn(p)}` })}</header>
      <section class="rm-chat" aria-label="${esc(p.name)}">${sub ? subHtml(p) : homeHtml(p)}<div class="composer-wrap rm-compose fade-above">${tellHtml(p)}</div></section>
    </div>`;
  }

  function paint() {
    paintSide();
    if (!host || !host.isConnected || MB.state.view !== "room") { host = null; return; }
    paintHeader();
    const html = build();
    if (S.page) sbWire(host, S.page, () => { reload(); });
    if (html === lastHtml && host.firstChild) return;
    if (MB.quote?.holding(S.page ? `rooms:${S.page.id}` : "")) { MB.quote.whenFree(paint, "rooms"); return; } // words are selected for a reply: a redraw would clear them
    const act = document.activeElement;
    const inside = act && host.contains(act);
    const fk = inside ? act.closest("[data-fk]")?.dataset.fk : null;
    const sel = inside && act.matches("input, textarea") ? [act.selectionStart, act.selectionEnd] : null;
    const vals = {};
    host.querySelectorAll("[data-keep]").forEach((el) => { vals[el.dataset.keep] = el.value; });
    const top = host.scrollTop;
    const log0 = host.querySelector("[data-rm-log]"), side0 = host.querySelector(".rm-home");
    const logTop = log0 ? log0.scrollTop : 0, logH = log0 ? log0.scrollHeight : 0, sideTop = side0 ? side0.scrollTop : 0;
    if (log0) S.stick = log0.scrollHeight - log0.scrollTop - log0.clientHeight < 60;
    lastHtml = html;
    host.innerHTML = html;
    host.scrollTop = top;
    const log = host.querySelector("[data-rm-log]");
    if (log) {
      if (S.stick || !log0) log.scrollTop = log.scrollHeight;
      else log.scrollTop = logTop + Math.max(0, log.scrollHeight - logH) * (S.olderJustLoaded ? 1 : 0);
    }
    S.olderJustLoaded = false;
    if (S.page) MB.quote?.refresh(`rooms:${S.page.id}`);
    const side = host.querySelector(".rm-home");
    if (side) side.scrollTop = sideTop;
    host.querySelectorAll("[data-keep]").forEach((el) => { if (vals[el.dataset.keep] != null) el.value = vals[el.dataset.keep]; });
    host.querySelectorAll("textarea[data-keep]").forEach(grow);
    host.querySelectorAll("form.rm-tell").forEach((f) => { try { MB.mic?.(f.querySelector("textarea"), { button: f.querySelector(".composer-mic"), end: true, form: f }); } catch { /* no voice here */ } });
    if (fk) {
      const el = host.querySelector(`[data-fk="${CSS.escape(fk)}"]`);
      if (el) { el.focus({ preventScroll: true }); if (sel && el.setSelectionRange) try { el.setSelectionRange(sel[0], sel[1]); } catch { /* not a text field */ } }
    }
  }
  const grow = (el) => { el.style.height = "auto"; el.style.height = `${Math.min(el.scrollHeight, 140)}px`; };

  // The phone shows the page's own top bar: the room's name, its budget and the controls. (Desktop draws them in the page.)
  function paintHeader() {
    const p = S.page;
    const title = document.getElementById("view-title"), acts = document.getElementById("view-actions");
    if (!title || !acts) return;
    title.textContent = p ? p.name : "Sprint";
    const html = p ? `${budgetHtml(p, "rm-hbudget")}${menuBtn(p)}` : "";
    if (acts.dataset.rm !== html) { acts.dataset.rm = html; acts.innerHTML = html; }
  }

  // ---- room controls (the quiet menu) -------------------------------------------------
  // The shared menu: a small list under the button on a laptop, a sheet on a phone.
  function openMenu(btn) {
    const p = S.page;
    if (!p) return;
    const anchor = btn || [...document.querySelectorAll('[data-rm="menu"]')].find((b) => b.offsetParent);
    // A closed sprint is already archived: it can only be deleted, for good.
    if (p.status === "done") {
      if (MB.removal) MB.menu(anchor, [{ label: "Delete sprint…", icon: "trash", danger: true, attrs: 'data-rm="delete"', onClick: () => MB.removal.remove("sprint", p.id, p.name) }], { label: "Sprint options" });
      return;
    }
    const go = (w) => () => act(w, btn);
    MB.menu(btn || [...document.querySelectorAll('[data-rm="menu"]')].find((b) => b.offsetParent), [
      { label: "Spent", value: p.budget > 0 ? `${money(p.spent)} of ${money(p.budget)}` : `${money(p.spent)} · no limit`, info: true },
      p.status === "paused" ? { label: "Resume", icon: "play", attrs: 'data-rm="resume"', onClick: go("resume") } : { label: "Pause", icon: "pause", attrs: 'data-rm="pause"', onClick: go("pause") },
      { label: "Edit sprint", icon: "edit", attrs: 'data-rm="edit"', onClick: go("edit") },
      "-",
      { label: "Close sprint", danger: true, attrs: 'data-rm="close"', onClick: go("close") },
    ], { label: "Sprint controls" });
  }
  document.addEventListener("toggle", (e) => { if (e.target.matches?.("details.rm-fin")) S.finOpen = e.target.open; }, true);


  // ---- actions ------------------------------------------------------------------------
  async function patch(body) {
    const p = S.page;
    if (!p) return null;
    const res = await MB.api("PATCH", `/api/rooms/${encodeURIComponent(p.id)}`, body);
    if (S.id === p.id) S.page = res;
    soon("reload", loadList, 100);
    return res;
  }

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
    await loadPage();
    reload();
  }

  async function act(name, t) {
    const p = S.page;
    try {
      switch (name) {
        case "new": return void openDialog(null, t);
        case "menu": return void openMenu(t);
        case "edit": return void openDialog(p, [...document.querySelectorAll('[data-rm="menu"]')].find((b) => b.offsetParent) || null);
        case "pause": await patch({ status: "paused" }); MB.toast("Sprint paused."); break;
        case "resume":
          if (p.stopReason === "budget" || p.stopReason === "notes") return void act("raise");
          await patch({ status: "active" }); MB.toast("Sprint is working again."); break;
        case "close": S.confirm = true; paint(); host?.querySelector('[data-fk="close-no"]')?.focus(); return;
        case "close-no": S.confirm = false; paint(); document.querySelector('[data-rm="menu"]')?.focus(); return;
        case "close-yes":
          S.confirm = false;
          await patch({ status: "done" });
          MB.toast("Sprint closed.");
          if (MB.narrow()) { document.querySelector(".app").classList.remove("mobile-main"); location.hash = ""; } else MB.openView("waiting");
          return;
        case "raise": S.raise = true; S.err.raise = ""; paint(); host?.querySelector('[data-fk="raise"]')?.focus(); return;
        case "raise-cancel": S.raise = false; paint(); host?.querySelector('[data-fk="fix"]')?.focus(); return;
        case "job": MB.jobs?.open?.(+t.dataset.job); return;
        case "sub": S.sub = t.dataset.sub; S.stick = true; paint(); host?.querySelector('[data-fk="sub-back"]')?.focus(); return;
        case "home": { const k = S.sub; S.sub = null; paint(); host?.querySelector(`[data-fk="sub-${k}"]`)?.focus(); return; }
        case "earlier": S.olderJustLoaded = true; await loadOlder(); return;
        case "notes": S.notesAll = !S.notesAll; paint(); return;
        case "reopen": S.reopen = +t.dataset.did; S.err.reopen = ""; paint(); host?.querySelector(`[data-fk="reopen${t.dataset.did}"]`)?.focus(); return;
        case "reopen-cancel": { const d = S.reopen; S.reopen = null; paint(); host?.querySelector(`[data-fk="reopen-${d}"]`)?.focus(); return; }
        case "choose": S.choose = S.choose === +t.dataset.m ? null : +t.dataset.m; paint(); return;
        case "answer": {
          const m = +t.dataset.m;
          const fromChat = [...S.older, ...(S.chat?.items || [])].find((x) => x.kind === "card" && x.card?.messageId === m);
          const c = p.cards.find((x) => x.messageId === m) || (fromChat && { messageId: m, botId: fromChat.botId, options: fromChat.card.options || [] });
          if (c) await answerCard(c, +t.dataset.k);
          return;
        }
        case "open-card": {
          const m = +t.dataset.m;
          const fromChat = [...S.older, ...(S.chat?.items || [])].find((x) => x.kind === "card" && x.card?.messageId === m);
          const c = p.cards.find((x) => x.messageId === m) || (fromChat && { messageId: m, botId: fromChat.botId }), it = c && waitingItem(c.messageId);
          if (it && MB.waiting?.open) MB.waiting.open(it); else if (c) MB.openBot(c.botId);
          return;
        }
        default: return;
      }
      paint();
    } catch (err) { fail(err); paint(); }
  }

  async function submit(form) {
    const p = S.page;
    if (!p) return;
    const kind = form.dataset.rmForm;
    const field = form.querySelector("[data-keep]");
    const val = (field?.value || "").trim();
    try {
      if (kind === "tell") {
        const files = MB.attach.ids("rooms", p.id);
        if ((!val && !files.length) || form.dataset.sending || MB.attach.busy("rooms", p.id)) return;
        form.dataset.sending = "1";
        field.disabled = true;
        const qt = MB.quote ? MB.quote.peek(`rooms:${p.id}`, val.length) : { prefix: "", ok: true };
        if (qt.ok === false) { MB.toast(MB.quote.tooLong, { kind: "error" }); field.disabled = false; delete form.dataset.sending; return; }
        const qtext = qt.prefix + val;
        const r = await MB.api("POST", `/api/rooms/${encodeURIComponent(p.id)}/tell`, files.length ? { text: qtext, files } : { text: qtext });
        MB.quote?.take(`rooms:${p.id}`);
        field.value = "";
        MB.attach.clear("rooms", p.id);
        if (r.held) MB.toast("Kept. It goes out when the sprint resumes.");
        S.stick = true;
        await loadPage();
        delete form.dataset.sending;
        host?.querySelector('[data-fk="tell"]')?.focus();
      } else if (kind === "reopen") {
        const did = +form.dataset.did;
        await MB.api("POST", `/api/rooms/${encodeURIComponent(p.id)}/decisions/${did}/reopen`, { reason: val });
        S.reopen = null;
        MB.toast(`Reopened. ${p.leadName || "The lead"} has it again.`);
        await loadPage();
        host?.querySelector(`[data-fk="reopen-${did}"]`)?.focus();
      } else if (kind === "raise") {
        const n = parseFloat(val);
        const notes = p.stopReason === "notes";
        if (!Number.isFinite(n)) { S.err.raise = "Type a number."; return void paint(); }
        if (!notes && n <= p.spent) { S.err.raise = `That is not more than the ${money(p.spent)} already spent.`; return void paint(); }
        await patch(notes ? { noteCap: Math.round(n), status: "active" } : { budgetUsd: n, status: "active" });
        S.raise = false; S.err.raise = "";
        MB.toast("Sprint is working again.");
        paint();
      }
    } catch (err) {
      if (kind === "tell") { delete form.dataset.sending; if (field) field.disabled = false; fail(err); }
      else { S.err[kind] = MB.plain(err.message) || "That didn't work."; paint(); }
    }
  }

  // Events on the page body (wired once).
  function wire(el) {
    if (el.dataset.rmWired) return; // not "wired": Today keeps its own flag on this same element
    el.dataset.rmWired = "1";
    el.addEventListener("click", (e) => {
      const t = e.target.closest("[data-rm]");
      if (t) act(t.dataset.rm, t);
    });
    el.addEventListener("submit", (e) => { const f = e.target.closest("[data-rm-form]"); if (f) { e.preventDefault(); submit(f); } });
    el.addEventListener("input", (e) => { if (e.target.matches("textarea[data-keep]")) grow(e.target); });
    el.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !e.shiftKey && !e.isComposing && e.target.matches("textarea[data-keep]") && !matchMedia("(pointer: coarse)").matches) {
        e.preventDefault();
        e.target.closest("form").requestSubmit();
      }
    });
  }

  MB.view({
    id: "room", title: "Sprint", order: 40, nav: false, header: false, layout: "full", hideInBox: true,
    render(el) {
      host = el;
      lastHtml = "";
      const hashId = idFromHash();
      if (hashId && hashId !== S.id) { S.id = hashId; S.page = null; S.missing = false; resetUi(); }
      document.getElementById("view-actions").dataset.rm = "";
      wire(el);
      paint();
      loadPage();
    },
  });

  // The phone's top bar carries the room controls outside the page body.
  document.getElementById("view-actions").addEventListener("click", (e) => {
    const t = MB.state.view === "room" && e.target.closest("[data-rm]");
    if (t) act(t.dataset.rm, t);
  });

  // The sidebar and the New sprint plus.
  MB.sidebarPart(paintSide);
  matchMedia("(max-width: 760px)").addEventListener("change", paintSide);
  document.getElementById("rm-side").addEventListener("click", (e) => {
    const row = e.target.closest("[data-rid]");
    if (row) return void open(row.dataset.rid);
    const t = e.target.closest('[data-rm="new"]');
    if (t) openDialog(null, t);
  });
  // A room named in a Bot's chat opens from there.
  document.addEventListener("click", (e) => {
    const t = e.target.closest("[data-room-open]");
    if (t) open(t.dataset.roomOpen);
  });
  MB.command({ id: "new-room", title: "New Sprint", note: "A goal several Bots work on together", run: () => openDialog(null) });

  // Escape closes the small things on the page, one at a time.
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || e.defaultPrevented || dlg || MB.state.view !== "room") return;
    if (document.querySelector(".pol-pal:not([hidden])")) return;
    if (S.sub) { e.preventDefault(); return void act("home"); }
    if (S.confirm) { e.preventDefault(); return void act("close-no"); }
    if (S.reopen != null) { e.preventDefault(); return void act("reopen-cancel"); }
    if (S.raise) { e.preventDefault(); return void act("raise-cancel"); }
  });

  // ---- the New room and Edit room window ----------------------------------------------
  let dlg = null; // { el, room, ret, sel, busy }
  const trapKeys = (e) => {
    if (!dlg) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeDialog(); return; }
    if (e.key !== "Tab") return;
    const f = [...dlg.el.querySelectorAll("button, input, select, textarea, [href]")].filter((x) => !x.disabled && x.offsetParent !== null);
    if (!f.length) return;
    const first = f[0], last = f[f.length - 1];
    if (!dlg.el.contains(document.activeElement)) { e.preventDefault(); first.focus(); }
    else if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus(); }
    else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
  };

  function openDialog(room, ret) {
    if (dlg) return;
    MB.closeMenu?.();
    const bots = MB.bots().filter((b) => !b.hidden || room?.members.some((m) => m.id === b.id));
    const main = MB.bots().find((b) => b.primary);
    const sel = new Set(room ? room.members.map((m) => m.id) : main ? [main.id] : []);
    const el = document.createElement("div");
    el.className = "modal-backdrop";
    el.innerHTML = `<form class="modal rm-modal" role="dialog" aria-modal="true" aria-labelledby="rm-dlg-title" autocomplete="off" novalidate>
      <div class="modal-head"><h3 id="rm-dlg-title">${room ? "Edit Sprint" : "New Sprint"}</h3>
        <button type="button" class="modal-close icon-btn" data-d="close" title="Close" aria-label="Close">${I.x}</button></div>
      <div class="modal-body">
        ${!room && main && MB.team ? `<div class="rm-door"><span class="rm-door-face" aria-hidden="true">${MB.avatarP(main, 32, { identity: true })}</span><div class="grow"><div class="rm-door-t">Let ${esc(main.name)} pick the team</div><div class="hint">Fill in the name and goal, and ${esc(main.name)} proposes the Bots on one card.</div></div><button type="button" class="mb-btn sm" data-d="team" id="rm-team">Pick the team</button></div>` : ""}
        <label class="mb-field">Name<input id="rm-name" autocomplete="sprint-name" maxlength="60" placeholder="e.g. Workshop launch" value="${esc(room?.name || "")}" /></label>
        <label class="mb-field">Goal<textarea data-mic id="rm-goal" maxlength="200" rows="3" placeholder="What should the Bots get done together?">${esc(room?.goal || "")}</textarea>
          <span class="hint">${room ? "A new goal goes to the lead as a note from you." : "One sentence. The lead reads it first."}</span></label>
        <fieldset class="rm-pick"><legend>Bots in the sprint <span class="hint" id="rm-count"></span></legend>
          ${bots.map((b) => `<label class="rm-opt"><input type="checkbox" value="${esc(b.id)}" ${sel.has(b.id) ? "checked" : ""} />${MB.avatarP(b, 22, { identity: true })}<span class="grow ell">${esc(b.name)}</span><small class="mono">${esc(MB.role(b.id) || aiName(b))}</small></label>`).join("")}
        </fieldset>
        <label class="mb-field">Lead<select id="rm-lead"></select><span class="hint">The lead plans the jobs and decides when Bots disagree.</span></label>
        <label class="mb-field">Budget in US dollars<input id="rm-budget" type="number" inputmode="decimal" min="0.01" max="100000" step="0.5" value="${room && room.budget > 0 ? room.budget : ""}" placeholder="No limit" /><span class="hint">Leave it empty for no limit. Otherwise the sprint stops and asks you when it reaches this.</span></label>
        <div class="nb-error" id="rm-error" role="alert" hidden></div>
      </div>
      <div class="modal-foot"><button type="button" class="mb-btn" data-d="close">Cancel</button><button type="submit" class="mb-btn primary" id="rm-go">${room ? "Save" : "Start Sprint"}</button></div></form>`;
    document.body.appendChild(el);
    if (MB.pickSearch) MB.pickSearch(el.querySelector(".rm-pick"), ".rm-opt");
    dlg = { el, room, ret: ret || document.activeElement, sel, busy: false, lead: room?.lead || main?.id || null };
    const form = el.querySelector("form");
    const syncLead = () => {
      dlg.sel = new Set([...form.querySelectorAll('.rm-pick input:checked')].map((i) => i.value));
      const ids = [...dlg.sel];
      if (!ids.includes(dlg.lead)) dlg.lead = ids.includes(main?.id) ? main.id : ids[0] || null;
      form.querySelector("#rm-lead").innerHTML = ids.map((id) => `<option value="${esc(id)}" ${id === dlg.lead ? "selected" : ""}>${esc(MB.bot(id)?.name || "Bot")}</option>`).join("");
      form.querySelector("#rm-count").textContent = `${dlg.sel.size} ${dlg.sel.size === 1 ? "Bot" : "Bots"} picked`;
    };
    syncLead();
    form.addEventListener("change", (e) => {
      if (e.target.matches(".rm-pick input")) {
        if (form.querySelectorAll(".rm-pick input:checked").length > MEMBERS_MAX) { e.target.checked = false; return say(`A Sprint can have ${MEMBERS_MAX} Bots at most.`); }
        say(""); syncLead();
      } else if (e.target.id === "rm-lead") dlg.lead = e.target.value;
    });
    const say = (t) => { const x = form.querySelector("#rm-error"); x.textContent = t; x.hidden = !t; };
    el.addEventListener("mousedown", (e) => { if (e.target === el) closeDialog(); });
    form.addEventListener("click", async (e) => {
      if (e.target.closest("[data-d=close]")) return closeDialog();
      if (!e.target.closest("[data-d=team]") || dlg.busy) return;
      // "Let <main Bot> pick the team": the name and goal go to the main Bot as one message; its chat opens.
      const name = form.querySelector("#rm-name").value.trim(), goal = form.querySelector("#rm-goal").value.trim();
      if (!name) { say("Give the sprint a name."); return void form.querySelector("#rm-name").focus(); }
      if (!goal) { say("Say what the sprint is for."); return void form.querySelector("#rm-goal").focus(); }
      closeDialog(false);
      try { await MB.team.ask(`${name}. Goal: ${goal}`, true); } catch (err) { MB.toast(err.message || "That didn't go through.", { kind: "error" }); }
    });
    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      if (dlg.busy) return;
      const name = form.querySelector("#rm-name").value.trim(), goal = form.querySelector("#rm-goal").value.trim();
      const budgetText = form.querySelector("#rm-budget").value.trim();
      const budget = budgetText === "" ? 0 : parseFloat(budgetText);
      if (!name) { say("Give the sprint a name."); return void form.querySelector("#rm-name").focus(); }
      if (!goal) { say("Say what the sprint is for."); return void form.querySelector("#rm-goal").focus(); }
      if (!dlg.sel.size) return say("Pick at least one Bot.");
      if (!Number.isFinite(budget) || (budget !== 0 && (budget < 0.01 || budget > 100000))) { say("The budget is from $0.01 to $100000, or leave it empty for no limit."); return void form.querySelector("#rm-budget").focus(); }
      const members = [...dlg.sel];
      dlg.busy = true;
      form.querySelector("#rm-go").disabled = true;
      say("");
      try {
        if (!room) {
          const page = await MB.api("POST", "/api/rooms", { name, goal, members, lead: dlg.lead, budgetUsd: budget });
          closeDialog(false);
          S.page = page;
          await loadList();
          open(page.id);
          MB.toast(`Sprint started. ${page.leadName || "The lead"} is planning the jobs.`);
        } else {
          const body = {};
          if (name !== room.name) body.name = name;
          if (goal !== room.goal) body.goal = goal;
          if (budget !== room.budget) body.budgetUsd = budget;
          if (dlg.lead !== room.lead) body.lead = dlg.lead;
          const old = room.members.map((m) => m.id).sort().join();
          if (members.slice().sort().join() !== old) body.members = members;
          if (Object.keys(body).length) await patch(body);
          closeDialog(true);
          if (Object.keys(body).length) MB.toast("Saved.");
          paint();
        }
      } catch (err) {
        say(MB.plain(err.message) || "That didn't work. Try again.");
        if (dlg) { dlg.busy = false; form.querySelector("#rm-go").disabled = false; }
      }
    });
    document.addEventListener("keydown", trapKeys, true);
    (form.querySelector("#rm-name")).focus();
  }

  function closeDialog(refocus = true) {
    if (!dlg) return;
    const { el, ret } = dlg;
    dlg = null;
    document.removeEventListener("keydown", trapKeys, true);
    el.remove();
    if (refocus !== false && ret && ret.isConnected) try { ret.focus(); } catch { /* gone */ }
    else if (refocus !== false) document.querySelector('[data-rm="menu"]')?.focus();
  }

  // ---- live updates and the public face ----------------------------------------------
  MB.on("room", (e) => {
    if (e && e.deleted && e.roomId === S.id) { S.page = null; S.chat = null; S.missing = true; paint(); }
    reload();
  });
  MB.on("job", (e) => { if (S.id && MB.state.view === "room" && (!e || e.projectId === S.id)) soon("page", loadPage, 200); else reload(); });
  MB.on("resync", reload);
  MB.on("waiting", () => { soon("cards", loadList, 250); });
  MB.on("bot", () => soon("paint", paint, 120));
  MB.on("status", (e) => { if (S.page && e?.botId === S.page.lead && MB.state.view === "room") soon("page", loadPage, 250); else soon("paint", paint, 120); });

  // ---- Sprint Bots: Keep or Let go ---------------------------------------------------------------
  // One question about each Bot made for a Sprint. Let go is chosen to begin with; one Done sends every answer.
  // After it, one calm line and a Bring back button for each Bot let go less than 30 days ago.
  // MB.sprintBots.render(sprint) -> html and MB.sprintBots.wire(root, sprint, onChange) let the Finishing card embed this block.
  const SB = {}; // sprint id -> { pick: { botId: "keep" | "go" }, busy, error }
  const sbState = (id) => (SB[id] ||= { pick: {}, busy: false, error: "" });
  const listNames = (a) => (a.length < 2 ? a.join("") : `${a.slice(0, -1).join(", ")} and ${a[a.length - 1]}`);
  function sbSummary(list) {
    const kept = list.filter((b) => b.state === "kept").map((b) => b.name);
    const gone = list.filter((b) => b.state === "let_go").map((b) => b.name);
    const parts = [];
    if (kept.length) parts.push(`Kept ${listNames(kept)}.`);
    if (gone.length) parts.push(`Let go of ${listNames(gone)}, you can bring ${gone.length > 1 ? "them" : "it"} back.`);
    return parts.join(" ");
  }
  function sbRender(sprint) {
    const list = sprint?.sprintBots || [];
    if (!list.length) return "";
    const st = sbState(sprint.id);
    const pending = list.filter((b) => b.state === "pending");
    const back = list.filter((b) => b.state === "let_go");
    const face = (b) => `<span class="sb-face" aria-hidden="true">${MB.avatar(b.color, b.shape, 36, b.id)}</span>`;
    let q = "";
    if (pending.length) {
      const rows = pending.map((b) => {
        const go = (st.pick[b.id] || "go") === "go";
        const seg = (k, label, on) => `<button type="button" role="radio" aria-checked="${on}" class="sb-opt ${on ? "on" : ""}" data-sb="pick" data-bot="${esc(b.id)}" data-k="${k}">${label}</button>`;
        return `<div class="sb-row" role="radiogroup" aria-label="${esc(b.name)}: keep or let go">${face(b)}<span class="sb-name">${esc(b.name)}</span><span class="sb-seg">${seg("keep", "Keep", !go)}${seg("go", "Let go", go)}</span></div>`;
      }).join("");
      q = `<p class="sb-q">${MB.t("Made for this Sprint.")} ${MB.t(pending.length > 1 ? "Keep each one, or let it go?" : "Keep it, or let it go?")} ${MB.t("Letting go is the usual answer.")}</p>${rows}
        <div class="sb-err" role="alert" ${st.error ? "" : "hidden"}>${esc(st.error)}</div>
        <div class="sb-foot"><button type="button" class="mb-btn primary sb-done" data-sb="done" ${st.busy ? "disabled" : ""}>${st.busy ? "Saving…" : "Done"}</button></div>`;
    }
    const sum = list.some((b) => b.state !== "pending") ? `<p class="sb-sum" role="status">${esc(sbSummary(list))}</p>` : "";
    const bring = back.map((b) => `<div class="sb-row sb-back">${face(b)}<span class="sb-name">${esc(b.name)}</span><button type="button" class="mb-btn sb-bring" data-sb="bring" data-bot="${esc(b.id)}" ${st.busy ? "disabled" : ""}>Bring back</button></div>`).join("");
    const err = !pending.length && st.error ? `<div class="sb-err" role="alert">${esc(st.error)}</div>` : "";
    return `<section class="sb-block" data-sprint="${esc(sprint.id)}" aria-label="Sprint Bots"><h2 class="sb-h">Sprint Bots</h2>${q}${sum}${bring}${err}</section>`;
  }
  function sbWire(root, sprint, onChange) {
    if (!root) return;
    root._sbSprint = sprint;
    root._sbChange = onChange;
    if (root.dataset.sbWired) return;
    root.dataset.sbWired = "1";
    root.addEventListener("click", async (e) => {
      const t = e.target.closest("[data-sb]");
      const sp = root._sbSprint;
      if (!t || !sp || !root.contains(t)) return;
      const st = sbState(sp.id);
      const redraw = () => { const el = root.querySelector(`.sb-block[data-sprint="${CSS.escape(sp.id)}"]`); if (el) { const tmp = document.createElement("div"); tmp.innerHTML = sbRender(sp); el.replaceWith(tmp.firstElementChild); } };
      const send = async (method, url, body) => {
        st.busy = true; st.error = ""; redraw();
        try {
          const r = await MB.api(method, url, body);
          if (r?.sprintBots) sp.sprintBots = r.sprintBots;
        } catch (err) { st.error = MB.plain(err?.message) || "That didn't work. Try again."; }
        st.busy = false; redraw();
        try { root._sbChange?.(sp); } catch { /* the page repaints on its own */ }
      };
      if (t.dataset.sb === "pick") { st.pick[t.dataset.bot] = t.dataset.k; redraw(); root.querySelector(`.sb-opt[data-bot="${CSS.escape(t.dataset.bot)}"][data-k="${t.dataset.k}"]`)?.focus(); return; }
      if (t.dataset.sb === "done") {
        const pend = (sp.sprintBots || []).filter((b) => b.state === "pending");
        const keep = pend.filter((b) => st.pick[b.id] === "keep").map((b) => b.id);
        const letGo = pend.filter((b) => st.pick[b.id] !== "keep").map((b) => b.id);
        return void send("POST", `/api/rooms/${encodeURIComponent(sp.id)}/bots`, { keep, letGo });
      }
      if (t.dataset.sb === "bring") return void send("POST", `/api/bots/${encodeURIComponent(t.dataset.bot)}/bring-back`);
    });
  }
  MB.sprintBots = { render: sbRender, wire: sbWire };

  MB.rooms = {
    // The rooms that are not closed, as the server lists them (id, name, goal, status, lead, leadName, members, needs, working, spent, budget).
    list: () => live(),
    open: (id) => open(id),
    // The room an open card belongs to, or null: { id, name, frees }.
    forMessage: (messageId) => { const c = S.cards[messageId]; return c ? { id: c.roomId, name: c.name, frees: c.frees || 0 } : null; },
    byName: (name) => live().find((r) => r.name === name) || null,
    stack: (r, size) => stack(r, size, true),
    start: () => openDialog(null, document.activeElement),
    off: () => S.off,
  };

  loadList();
})();
