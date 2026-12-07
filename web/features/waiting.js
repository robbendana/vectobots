// MegaBots feature: Today. The page with id "waiting": a greeting, the box, what needs you (one big
// card per thing, side by side), what waits on others, what is parked, who is working, and what
// happened earlier. Also "teach by answering" after an approval.
(() => {
  const { esc } = MB;
  const S = {
    data: { open: [], others: [], parked: [], counts: { open: 0, others: 0, parked: 0 } },
    loaded: false,
    sel: null, // id of the highlighted card (A and D answer it when focus is not on another card)
    picked: {}, // item id -> the option just chosen (the card plays its leaving sequence)
    busyUntil: 0, // while a card is leaving, the page is not repainted
    today: [], // today's finished tasks (the owner's local day), newest first
    todayUsd: null, // the server's total for today
    shownTotal: null, // the figure on screen (it counts up to the real one)
    seen: null, newIds: new Set(), // finished tasks already shown, and the ones that just arrived
    moreOpen: new Set(), // cards whose "More" menu is open
    detailOpen: new Set(), // cards whose chip line (the command or file) is open in full
    jobsLoaded: false, // the working and review lists have arrived (the All clear row waits for them)
    cards: {}, // message id -> the approval card's question (rule, kind and target live there)
    teach: null, // { botId, bot, messageId, kind, target, words, where }  (words is the server's `teach` sentence)
    handled: new Set(), // approvals this page answered itself (so they are not offered twice)
    activity: null, // last five Activity lines, or null (hidden)
    othersOpen: false, parkedOpen: false,
    since: {}, // bot id -> when this page saw it start working
    pending: new Set(), // item ids being answered right now
    open: new Set(), // compact cards the owner tapped open
    shown: new Set(), // keys of things already on this page, so an update never replays their entrance (see paint)
    jobs: [], // the jobs that are working (GET /api/jobs?status=working), in the server's order
    review: [], // the jobs that are Ready to review (A2), in the server's order
    away: null, // { done, needs, failed, usd, since }  the "While you were away" line (null: hidden)
    recent: [], // the newest finished tasks (for what the away line cost)
  };
  const AWAY_KEY = "mb.today.lastSeen";
  const lsGet = (k) => { try { return localStorage.getItem(k); } catch { return null; } };
  const lsSet = (k, v) => { try { localStorage.setItem(k, v); } catch {} };
  const TEACH_MS = 2 * 60 * 1000; // the teach line stays two minutes
  let teachTimer = null;
  let host = null; // the page body, while the page is open
  let lastHtml = "";
  let hotKey = ""; // which cards show their time left now (a card turns hot while the page is open)

  const openCount = (b) => S.data.open.filter((i) => i.botId === b.id).length;
  const total = () => S.data.counts.open || 0;
  const mainBot = () => MB.bots().find((b) => b.primary && !b.hidden) || MB.bots().find((b) => !b.hidden);
  const byId = (id) => [...S.data.open, ...S.data.others, ...S.data.parked].find((i) => i.id === id);
  const botOf = (it) => MB.bot(it.botId);
  const botName = (it) => it.bot || botOf(it)?.name || "A Bot";

  const ic = (d) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const ICON = `<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4 12l8-7 8 7"/><path d="M6 10.5V19h12v-8.5"/></svg>`;
  const I = {
    check: ic('<path d="M5 12.5l4.5 4.5L19 7.5"/>'),
    back: ic('<path d="M15 6l-6 6 6 6"/>'),
    right: ic('<path d="M9 6l6 6-6 6"/>'),
    up: ic('<path d="M12 19V6M6 12l6-6 6 6"/>'),
    arrow: ic('<path d="M5 12h14M13 6l6 6-6 6"/>'),
    hand: ic('<path d="M5 4l5.5 15 2.2-6.3L19 10.5z"/>'),
    monitor: ic('<rect x="3.5" y="4.5" width="17" height="11.5" rx="1.5"/><path d="M9 20h6M12 16v4"/>'),
    bolt: ic('<path d="M13 3L5 13.5h6L10 21l8-10.5h-6z"/>'),
    info: ic('<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 8h.01"/>'),
    chev: ic('<path d="M9 6l6 6-6 6"/>'),
    doc: ic('<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/><path d="M9 13h6M9 16h4"/>'),
  };

  // ---- time -------------------------------------------------------------------------
  const fmt = (opts, ms) => MB.zone.fmt(opts, ms); // the owner's clock, the same as every other page
  const dayKey = (ms) => fmt({ year: "numeric", month: "2-digit", day: "2-digit" }, ms);
  const clock = (ms) => fmt({ hour: "numeric", minute: "2-digit" }, ms);
  function deadlineText(ms) {
    const now = Date.now();
    const lc = (x) => (window.MBI18N && MBI18N.lang === "es" ? x.toLowerCase() : x); // "Vence hoy 3 p.m.", lower case inside the sentence
    const time = clock(ms).replace(":00 ", " ");
    const k = dayKey(ms);
    if (k === dayKey(now)) return `${lc(MB.t("Today"))} ${time}`;
    if (k === dayKey(now + 86400000)) return `${lc(MB.t("Tomorrow"))} ${time}`;
    if (ms > now && ms < now + 6 * 86400000) return `${fmt({ weekday: "short" }, ms)} ${time}`;
    return `${fmt({ month: "short", day: "numeric" }, ms)} ${time}`;
  }
  function leftText(at) {
    const min = Math.ceil((at - Date.now()) / 60000);
    if (min <= 0) return "Expired";
    if (min <= 1) return "Under a minute left";
    if (min < 60) return `${min} min left`;
    return `${Math.floor(min / 60)} h ${min % 60} min left`;
  }
  function greeting() {
    const h = (parseInt(fmt({ hour: "numeric", hourCycle: "h23" }, Date.now()), 10) || 0) % 24;
    const hello = h < 12 ? "Good morning" : h < 18 ? "Good afternoon" : "Good evening";
    const name = (MB.me()?.name || "").trim().split(/\s+/)[0];
    return `${MB.t(hello)}${name ? `, ${name}` : ""}.`;
  }
  const eyebrow = () => `${fmt({ weekday: "short" }, Date.now())} ${fmt({ day: "numeric" }, Date.now())} ${fmt({ month: "short" }, Date.now())} · ${clock(Date.now())}`;

  // ---- order ------------------------------------------------------------------------
  // 1) blocks a Bot (soonest expiry first), 2) has a deadline or expiry (soonest first),
  // 3) money or job, 4) the rest. Oldest first inside each group.
  function ordered() {
    const when = (i) => Math.min(i.expiresAt || Infinity, i.deadlineAt || Infinity);
    const tier = (i) => (i.blocking ? 0 : when(i) < Infinity ? 1 : i.moneyOrJob ? 2 : 3);
    return [...S.data.open].sort((a, b) => tier(a) - tier(b)
      || ((tier(a) <= 1 ? when(a) - when(b) : 0) || 0) || a.createdAt - b.createdAt || a.id - b.id);
  }
  function current(open) {
    let it = open.find((i) => i.id === S.sel);
    if (!it) { it = open[0]; S.sel = it?.id ?? null; }
    return it;
  }

  // ---- data -------------------------------------------------------------------------
  async function load() {
    let next;
    try { next = await MB.api("GET", "/api/waiting"); } catch (err) { console.error(err); paint(); return; }
    const before = S.data.open;
    S.data = next;
    S.loaded = true;
    await loadCards();
    MB.refresh(); // the nav badge and the Bot dots
    paint();
    detectAnswered(before);
    MB._emit({ type: "waitingData" }); // other pages that show these items (VectoCode's chat) repaint now that the list has arrived
  }
  // The approval card holds the rule line, the kind and the target. The waiting list does not.
  async function loadCards() {
    const need = S.data.open.filter((i) => i.kind === "approval" && i.messageId && !S.cards[i.messageId]);
    const bots = [...new Set(need.map((i) => i.botId))];
    await Promise.all(bots.map(async (id) => {
      try {
        for (const m of await MB.api("GET", `/api/bots/${id}/messages`)) if (m.question?.approval) S.cards[m.id] = m.question;
      } catch {}
    }));
  }
  const tid = (t) => t.id ?? t.startedAt;
  async function loadActivity() {
    if (!MB._views.some((v) => v.id === "activity")) { S.activity = null; return paint(); }
    try {
      const r = await MB.api("GET", `/api/tasks?limit=100&offset=${MB.work.tzMinutes()}`);
      // Today's finished tasks (the owner's local day), newest first; the page shows the last five.
      const today = dayKey(Date.now());
      const all = Array.isArray(r.items)
        ? r.items.filter((t) => t.status !== "running" && (t.finishedAt || t.startedAt) && dayKey(t.finishedAt || t.startedAt) === today)
          .sort((x, y) => (y.finishedAt || y.startedAt) - (x.finishedAt || x.startedAt))
        : null;
      S.recent = Array.isArray(r.items) ? r.items : [];
      S.today = all || [];
      S.todayUsd = typeof r.totals?.todayApiUsd === "number" ? r.totals.todayApiUsd : typeof r.totals?.todayUsd === "number" ? r.totals.todayUsd : null; // the paid figure, the same one Costs shows
      S.activity = all ? all.slice(0, 5) : null;
      // A row that was not there on the last look slides in once; the first look never does.
      const ids = new Set(S.today.map(tid));
      if (S.seen) for (const t of S.activity || []) if (!S.seen.has(tid(t))) S.newIds.add(tid(t));
      S.seen = ids;
    } catch { S.activity = null; }
    paint();
  }
  let actTimer = null;
  const soonActivity = () => { clearTimeout(actTimer); actTimer = setTimeout(loadActivity, 1200); };

  async function act(id, action, btn) {
    if (btn) btn.disabled = true;
    try {
      await MB.api("POST", `/api/waiting/${id}`, { action });
      if (action === "ask_again") MB.toast("Asked again.");
    } catch (err) { MB.toast(err.message || "That didn't work. Try again.", { kind: "error" }); }
    await load();
  }

  // Same path as the buttons on the chat card. The card plays its leaving sequence first: your choice is stamped, the
  // others fade, the card goes, and the Bot's face lights up (MB.answered). Nothing repaints while it plays.
  const LEAVE_MS = 580;
  async function answer(it, k) {
    if (S.pending.has(it.id)) return;
    S.pending.add(it.id);
    clearTeach(); // the line goes away with the next answer
    S.handled.add(it.id);
    const t0 = Date.now(), calm = MB.reduced();
    S.picked[it.id] = k;
    if (!calm) S.busyUntil = t0 + LEAVE_MS;
    paint(true);
    // The chosen button turns green with a check; the others fade (CSS on .answered), then the card leaves.
    const chosen = host?.querySelector(`.wt-card[data-id="${it.id}"] [data-answer="${k}"]`);
    chosen?.classList.add("picked");
    const menu = chosen?.closest(".wt-menu");
    if (menu) menu.hidden = false; // the chosen button may sit in the More list: it shows while it is stamped
    let ok = true;
    try {
      await MB.api("POST", `/api/bots/${it.botId}/messages`, { text: it.options[k], answer: { messageId: it.messageId, option: k } });
    } catch (err) {
      ok = false;
      S.handled.delete(it.id);
      delete S.picked[it.id];
      S.busyUntil = 0;
      MB.toast(/already answered|stopped waiting/i.test(err.message) ? "That was already answered or has expired." : (err.message || "That didn't work. Try again."), { kind: "error" });
    }
    if (ok) MB.answered(it.botId, S.data.open.length <= 1);
    S.pending.delete(it.id);
    if (ok && it.kind === "approval" && k === 0 && it.options[0] === "Approve") await offerTeach(it, S.cards[it.messageId]);
    if (ok && !calm) await new Promise((r) => setTimeout(r, Math.max(0, LEAVE_MS - (Date.now() - t0))));
    S.busyUntil = 0;
    delete S.picked[it.id];
    await load();
  }

  // Approve a thing made for you, from Today. The version comes from the review list, or from the server.
  async function approveReview(it) {
    const aid = artifactId(it);
    if (aid == null || S.pending.has(it.id)) return;
    S.pending.add(it.id);
    S.handled.add(it.id);
    paint();
    try {
      let version = rvInfo(aid)?.version;
      if (version == null) version = (await MB.api("GET", `/api/artifacts/${aid}`))?.currentVersion;
      await MB.api("POST", `/api/artifacts/${aid}/decide`, { version, decision: "approve", comment: "" });
    } catch (err) {
      S.handled.delete(it.id);
      MB.toast(err.message || "That didn't work. Open it and try there.", { kind: "error" });
    }
    S.pending.delete(it.id);
    await load();
  }

  async function openCard(it) {
    await MB.openBot(it.botId);
    setTimeout(() => {
      let el = document.querySelector(`#messages [data-id="${it.messageId}"]`);
      if (!el) { MB.showAllMessages?.(it.botId); el = document.querySelector(`#messages [data-id="${it.messageId}"]`); } // an older message is drawn on demand
      if (el) { el.scrollIntoView({ block: "center", behavior: "smooth" }); el.classList.add("wt-flash"); setTimeout(() => el.classList.remove("wt-flash"), 2000); }
    }, 250);
  }
  // Opens the Bot's chat, with its screen big and control taken (the same button as on the chat card).
  async function takeControl(it) {
    await MB.openBot(it.botId);
    for (let n = 0; n < 15; n++) {
      const b = document.querySelector(`#messages [data-id="${it.messageId}"] .open-screen`) || document.querySelector("#messages .open-screen");
      if (b) return void b.click();
      await new Promise((r) => setTimeout(r, 100));
    }
    location.hash = `screen=${it.botId}`;
  }
  async function watch(botId) {
    await MB.openBot(botId);
    const btn = document.getElementById("screen-btn");
    if (btn && document.getElementById("screen")?.hidden) btn.click();
  }

  // ---- teach by answering -----------------------------------------------------------
  // The server decides when a rule may be offered: the approval card carries `teach`, one plain
  // sentence, only when the card's kind and target name exactly one thing. Without it, nothing is
  // offered. The rule made is this Bot, that kind, that target, never wider.
  async function buildTeach(it, q) {
    if (!q || !q.approval || typeof q.teach !== "string" || !q.teach.trim()) return null;
    if (typeof q.kind !== "string" || typeof q.target !== "string" || !q.target.trim()) return null;
    const target = q.target.trim();
    let d;
    try { d = await MB.api("GET", "/api/rules"); } catch { return null; }
    if ((d.rules || []).some((r) => r.enabled && r.decision === "allow" && r.botId === it.botId && r.kind === q.kind && r.target === target)) return null;
    return { botId: it.botId, bot: botName(it), messageId: it.messageId, kind: q.kind, target, words: q.teach.trim(), where: location.hash };
  }
  async function offerTeach(it, q) {
    const t = await buildTeach(it, q);
    if (t) {
      S.teach = t;
      clearTimeout(teachTimer);
      teachTimer = setTimeout(() => { if (S.teach === t) { clearTeach(); paint(); MB.refresh(); } }, TEACH_MS);
      MB._emit({ type: "waitingData" }); // VectoCode's chat shows the same offer under its banner
    }
    return t;
  }
  function clearTeach() { S.teach = null; clearTimeout(teachTimer); setTimeout(() => MB._emit({ type: "waitingData" }), 0); }
  // The line also goes when the owner leaves the page it was shown on.
  window.addEventListener("hashchange", () => {
    if (S.teach && S.teach.where !== location.hash) { clearTeach(); paint(); MB.refresh(); }
  });
  // An approval that left the list without this page answering it (for example in the chat).
  async function detectAnswered(before) {
    const now = new Set(S.data.open.map((i) => i.id));
    for (const it of before) {
      if (it.kind !== "approval" || !it.messageId || now.has(it.id) || S.handled.has(it.id)) continue;
      S.handled.add(it.id);
      try {
        const m = (await MB.api("GET", `/api/bots/${it.botId}/messages`)).find((x) => x.id === it.messageId);
        const q = m?.question;
        if (!q || q.expired || q.picked !== 0 || q.options?.[0] !== "Approve") continue;
        if (await offerTeach(it, q)) { paint(); MB.refresh(); }
      } catch {}
    }
  }
  const teachHtml = () => {
    const t = S.teach;
    if (!t) return "";
    return `<div class="wt-teach enter" role="group" aria-label="Teach ${esc(t.bot)}">${I.check}
      <span class="q"><b>Done.</b> Always OK for ${esc(t.bot)} to ${esc(t.words)}?</span>
      <button class="mb-btn sm" data-teach="yes">Yes, stop asking</button><button class="mb-btn ghost sm" data-teach="no">Keep asking</button></div>`;
  };
  async function teachAnswer(yes) {
    const t = S.teach;
    if (!t) return;
    if (!yes) { clearTeach(); paint(); return void MB.refresh(); }
    try {
      await MB.api("POST", "/api/rules", { botId: t.botId, kind: t.kind, target: t.target, decision: "allow", note: "Taught by answering" });
      clearTeach();
      MB.toast(`Got it. ${t.bot} won't ask about that again. You can change this in Settings, Rules.`);
    } catch (err) { MB.toast(err.message || "Couldn't save that rule.", { kind: "error" }); }
    paint();
    MB.refresh();
  }
  // Under the receipt in chat.
  MB.messageExtra((m) => (S.teach && m && m.id === S.teach.messageId ? `<div class="msg-row bot wt-teach-row">${teachHtml()}</div>` : ""));
  document.addEventListener("click", (e) => {
    const b = e.target.closest?.("[data-teach]");
    if (b) teachAnswer(b.dataset.teach === "yes");
  });

  // ---- review (the other branch adds MB.review; everything here works without it) ---------
  const rv = () => (typeof MB.review === "object" && MB.review ? MB.review : null);
  const artifactId = (it) => it.artifactId ?? it.artifact_id ?? it.refId ?? null;
  const rvThumb = (id) => { try { return rv()?.thumb?.(id) || null; } catch { return null; } };
  const rvInfo = (id) => { try { return (rv()?.recent?.() || []).find((r) => r.id === id) || null; } catch { return null; } };

  // ---- html -------------------------------------------------------------------------
  // A face that only says which Bot (rows, the picker): the resting face. A needs-you card shows the Bot's live face instead.
  const avatar = (b, size) => (b ? MB.avatarP(b, size, { identity: true }) : "");
  const live = (b, size) => (b ? MB.avatarP(b, size, { dot: false }) : "");
  const VERB = { approval: "wants your OK", question: "has a question", decision: "needs a decision", handoff: "needs your action", login: "needs you to log in",
    playbook: "proposes a Playbook rule", artifact: "made something for you", deadline: "has a deadline", alert: "has a notice", others: "is waiting" };
  const firstLine = (s) => String(s || "").split("\n").find((l) => l.trim()) || "";
  const btn = (label, attrs, cls = "") => `<button class="mb-btn ${cls}" ${attrs}>${label}</button>`;

  // The room a Today item belongs to, when the rooms feature is there and the item is a room card.
  const roomOf = (it) => { try { return it.messageId ? MB.rooms?.forMessage?.(it.messageId) || null : null; } catch { return null; } };
  const jobs = (n) => `Unblocks ${n} ${n === 1 ? "job" : "jobs"}`;
  const roomChip = (rm, it) => `<button type="button" class="mb-chip wt-room" data-room="${esc(rm.id)}" data-fk="room${it.id}" title="Open the sprint"><span class="t" translate="no">${esc(rm.name)}</span></button>`;

  // Time left shows at the top right only when it is close to running out (the "hot" state). The rest of what a card knows about
  // time and what it frees goes on the small context line under the title.
  const HOT_MS = 5 * 60 * 1000;
  const isHot = (it) => (it.kind === "approval" && it.expiresAt && it.expiresAt - Date.now() < HOT_MS)
    || (it.deadlineAt && it.deadlineAt - Date.now() < HOT_MS);
  function rightOf(it) {
    // A Bot that needs you and is still working: a small "working" mark (its working face and the word) before the time or cost.
    const wk = (() => { try { const b = botOf(it); return b ? MB.workMark(b) : ""; } catch { return ""; } })();
    return wk + rightTime(it);
  }
  function rightTime(it) {
    if (it.kind === "approval" && it.expiresAt && isHot(it)) return `<span class="wt-left wt-exp hot mono" data-exp="${it.expiresAt}">${esc(leftText(it.expiresAt))}</span>`;
    if (it.deadlineAt && isHot(it)) {
      const over = it.deadlineAt < Date.now();
      return `<span class="wt-left hot mono" title="${esc(MB.zone.fmt({ dateStyle: "medium", timeStyle: "short" }, it.deadlineAt))}">${over ? MB.t("Overdue") : MB.t("Due {0}", esc(deadlineText(it.deadlineAt)))}</span>`;
    }
    return "";
  }
  function ctxOf(it) {
    let out = "";
    if (it.deadlineAt && !isHot(it)) out += `<span class="wt-left mono" title="${esc(MB.zone.fmt({ dateStyle: "medium", timeStyle: "short" }, it.deadlineAt))}">${MB.t("Due {0}", esc(deadlineText(it.deadlineAt)))}</span>`;
    const rm = roomOf(it);
    if (rm?.frees > 0) out += `<span class="wt-frees">${I.bolt}${jobs(rm.frees)}</span>`;
    return out;
  }

  // The buttons: up to three of equal width in one row, the first one amber. With more than three actions the row is the first two and
  // "More", which opens the rest as a list under the row (Park, "Approve for the session" and the like).
  const action = (label, attrs) => ({ label, attrs });
  function buttons(list, it) {
    if (!list.length) return "";
    const many = list.length > 3, show = many ? list.slice(0, 2) : list, rest = many ? list.slice(2) : [];
    const open = S.moreOpen.has(it.id);
    const row = show.map((a, i) => btn(a.label, a.attrs, i === 0 ? "signal" : "")).join("")
      + (many ? btn(`More${I.chev}`, `data-more="${it.id}" aria-expanded="${open}" aria-haspopup="true"`, "wt-morebtn") : "");
    const menu = many ? `<div class="wt-menu wt-extra" ${open ? "" : "hidden"}>${rest.map((a) => btn(a.label, a.attrs)).join("")}</div>` : "";
    return `<div class="wt-btns wt-extra">${row}</div>${menu}`;
  }
  // ONE chip line for a detail (a command, a file): a single line with an ellipsis. Tapping it shows the whole detail and the rule line.
  const TERM = ic('<path d="M5 7l5 5-5 5M12 18h7"/>');
  function chipLine(it, rule) {
    const detail = it.detail ? String(it.detail).trim() : "";
    if (!detail && !rule) return "";
    return `<details class="more wt-extra wt-fold"><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>Show details</span></summary><div class="more-b">${detail ? `<pre class="approval-detail">${MB.serverText(detail) || esc(detail)}</pre>` : ""}${rule ? `<div class="approval-rule">${I.info}<span>${esc(rule)}</span></div>` : ""}</div></details>`;
  }

  function cardBody(it) {
    const id = `data-id="${it.id}"`;
    const opts = it.answerable ? it.options : [];
    const park = action("Park", `data-act="park" ${id} title="Stop asking about this"`);
    const chat = it.messageId ? action("Open the chat", `data-open ${id}`) : null;
    if (it.kind === "approval" && MB.team?.isTeam(S.cards[it.messageId])) return MB.team.html(S.cards[it.messageId], it.messageId, { bare: true }); // Build my team: its own card
    if (it.kind === "approval") {
      const q = S.cards[it.messageId];
      // "Needs your OK" only repeats "wants your OK": a rule line shows only when it says something more.
      const label = q?.rule ? MB.ruleLabel(q.rule) : "";
      const rule = label && label !== "Needs your OK" ? label : "";
      const list = opts.length ? opts.map((o, k) => action(`${MB.serverText(o) || esc(o)}${k < 2 ? `<kbd>${k ? "D" : "A"}</kbd>` : ""}`, `data-answer="${k}" ${id}`)) : (chat ? [chat] : []);
      return `${chipLine(it, rule)}${buttons([...list, park], it)}`;
    }
    if (it.kind === "nudge" || it.kind === "did") { // A nudge is not a question: the why shows, one row of small answers, nothing to park
      const why = it.detail ? `<p class="mb-sub wt-d wt-extra">${esc(it.detail)}</p>` : "";
      return `${why}<div class="wt-nudge-btns">${opts.map((o, k) => btn(esc(MB.nudgeLabel ? MB.nudgeLabel(o) : o), `data-answer="${k}" ${id}`, "sm")).join("")}</div>`;
    }
    if (it.kind === "playbook") {
      const lines = it.detail ? `<pre class="approval-detail pb-lines">${esc(it.detail)}</pre>` : "";
      const acts = opts.map((o, k) => action(MB.serverText(o) || esc(o), `data-answer="${k}" ${id} translate="no"`));
      return `${lines}${buttons([...acts, park], it)}`;
    }
    if (it.kind === "handoff") {
      const own = opts.map((o, k) => action(MB.serverText(o) || esc(o), `data-answer="${k}" ${id} translate="no"`));
      return `${chipLine(it, "")}${buttons([action(`${I.hand}Take control`, `data-take ${id}`), ...own, park], it)}`;
    }
    if (it.kind === "artifact") {
      const aid = artifactId(it);
      const info = rvInfo(aid);
      // One sentence shows; longer reasoning sits behind "Show details" (closed, not remembered).
      // The server writes "dashboard v1: note" for a review: show the note alone (or "Version 1"), never the kind word.
      const dd = rv() && it.detail ? String(it.detail).replace(/^[a-z]+ v(\d+)(?:: )?/i, (m, n) => (m.includes(":") ? "" : MB.t("Version {0}", n))) : it.detail;
      const long = dd && String(dd).length > 140;
      const detail = dd ? (long ? `<details class="more wt-extra wt-more"><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>Show details</span></summary><div class="more-b"><p class="wt-d" translate="no">${MB.linkify(esc(MB.plainSrc(dd, true)))}</p></div></details>` : `<p class="wt-d wt-extra" translate="no">${MB.linkify(esc(MB.plainSrc(dd, true)))}</p>`) : "";
      if (!rv()) return `${detail}${buttons([chat || action("Mark done", `data-act="done" ${id}`), park], it)}`;
      const src = rvThumb(aid);
      const pv = src
        ? `<button class="wt-pv" data-review ${id} title="Open it"><img src="${esc(src)}" alt="" loading="lazy"></button>`
        : "";
      // Approve goes to the review's own decide call. Changes need a note, so that button opens the review.
      const acts = (aid != null ? [action(`Approve<kbd>A</kbd>`, `data-rvok ${id}`), action("Ask for changes", `data-review ${id}`)] : []).concat(action("Open it", `data-review ${id}`), park);
      const side = `${detail}${info?.stage === "wireframe" ? `<span class="mb-chip">Wireframe</span>` : ""}`;
      return `${pv || side ? `<div class="wt-rev wt-extra ${pv ? "" : "nopv"}">${pv}<div>${side}</div></div>` : ""}${buttons(acts, it)}`;
    }
    if (opts.length) {
      return `${chipLine(it, "")}${buttons([...opts.map((o, k) => action(MB.serverText(o) || esc(o), `data-answer="${k}" ${id} translate="no" title="${esc(o)}"`)), ...(chat ? [chat] : []), park], it)}`;
    }
    return `${chipLine(it, "")}${buttons([chat || action("Mark done", `data-act="done" ${id}`), park], it)}`;
  }

  // One card per thing that needs you (the same card for every question: cards.js draws the shell). The top three are whole; the rest are
  // compact rows under "N more" until tapped. Everything extra is in .wt-extra, which a compact row hides.
  const FULL_CARDS = 3;
  function card(it, i) {
    const b = botOf(it);
    const rm = roomOf(it);
    const rest = i >= FULL_CARDS;
    const q = S.cards[it.messageId];
    const chips = (rm ? roomChip(rm, it) : "") + (MB.askedChip?.(q) || ""); // askedChip: set by features/seats.js ("Asked by Ana")
    return MB.card({ ...it, waitingId: it.id, moneyOrJob: false }, {
      size: i === 0 ? "hero" : "card", key: it.id, bot: b, name: botName(it), i: i + 1, rest, compact: rest && !S.open.has(it.id), open: rest && S.open.has(it.id), sel: S.sel === it.id, picked: S.picked[it.id],
      moreOpen: S.moreOpen.has(it.id), projectShown: !!rm, rule: q?.rule ? MB.ruleLabel(q.rule) : "", right: rightOf(it), ctx: ctxOf(it), chips, face: live(b, 36),
      verbLabel: (it.kind === "nudge" || it.kind === "did") ? (MB.nudgeVerb ? MB.nudgeVerb(it.kind === "did") : (it.kind === "did" ? "did this on its own" : "noticed something")) : VERB[it.kind] || "needs you", body: cardBody(it),
    });
  }


  // ---- While you were away ----------------------------------------------------------
  // One calm line from the lead Bot when something happened since the owner last looked at Today. It stays until "Got it".
  // Nothing is hidden: failed routines are counted in the line, and the line opens the place that matters most.
  async function loadAway() {
    const prev = +lsGet(AWAY_KEY) || 0;
    if (!prev) { lsSet(AWAY_KEY, String(Date.now())); return; }
    let a;
    try { a = await MB.api("GET", `/api/activity/away?since=${prev}`); } catch { return; }
    const sum = (l) => (l || []).reduce((n, x) => n + (x.count || 0), 0);
    const done = sum(a.done), failed = sum(a.failedRoutines), needs = a.approvalsWaiting || 0;
    if (!done && !failed && !needs) { lsSet(AWAY_KEY, String(Date.now())); if (S.away) { S.away = null; paint(); } return; }
    S.away = { done, failed, needs, since: prev };
    paint();
  }
  const awayUsd = () => (S.recent || []).filter((t) => (t.finishedAt || t.startedAt) >= (S.away?.since || 0)).reduce((n, t) => n + (t.costUsd || 0), 0);
  function awayHtml() {
    const a = S.away;
    if (!a) return "";
    const m = mainBot();
    const parts = [];
    if (a.done) parts.push(`${a.done} done`);
    if (a.failed) parts.push(`${a.failed} failed`);
    if (a.needs) parts.push(`${a.needs} ${a.needs === 1 ? "needs" : "need"} you`);
    const usd = awayUsd();
    if (usd >= 0.005) parts.push(MB.work.money(usd));
    const where = a.failed ? "Opens your routines" : a.needs ? "Shows what needs you" : "Opens Costs";
    return `<div class="wt-away mo-enter" data-k="away" role="region" aria-label="While you were away">
      <button type="button" class="wt-away-main" data-away="open" title="${esc(where)}">${m ? `<span class="wt-away-face">${avatar(m, 28)}</span>` : ""}<span class="wt-away-text"><b>While you were away:</b> ${esc(parts.join(", "))}</span>${I.right}</button>
      <button type="button" class="mb-btn sm ghost wt-away-ok" data-away="ok">Got it</button></div>`;
  }
  function awayOpen() {
    const a = S.away;
    if (!a) return;
    if (a.failed && MB._views.some((v) => v.id === "routines")) { dismissAway(); return void MB.openView("routines"); }
    if (a.needs) return void host?.querySelector(".wt-deck, .wt-head")?.scrollIntoView({ block: "start", behavior: MB.reduced() ? "auto" : "smooth" });
    dismissAway();
    MB.openView("activity");
  }
  function dismissAway() { S.away = null; lsSet(AWAY_KEY, String(Date.now())); paint(); }

  // Start tiles: shown with All clear, so a first day is not an empty page. Room is left for a fourth tile (the grid fits what is there).
  const TILE = {
    ask: { c: "var(--signal)", t: "Ask a Bot", s: "Tell a Bot what you need", d: '<path d="M5 6.5h14v9H11l-4 3.5v-3.5H5z"/>' },
    sprint: { c: "#5b9dff", t: "Start a Sprint", s: "A goal several Bots work on", d: '<path d="M13 3L5 13.5h6L10 21l8-10.5h-6z"/>' },
    huddle: { c: "#0ea5e9", t: "Start a Huddle", s: "Ask your Bots one question", d: '<circle cx="9" cy="9" r="3"/><circle cx="16.5" cy="10.5" r="2.5"/><path d="M3.5 19c.5-3 2.7-4.5 5.5-4.5s5 1.5 5.5 4.5M15 15c2.5-.2 4.5.8 5.5 3.5"/>' },
    board: { c: "#3ecf8e", t: "Make a board", s: "A dashboard, design or diagram", d: '<rect x="4" y="4" width="16" height="16" rx="2.5"/><path d="M4 9.5h16M10 9.5V20"/>' },
  };
  function tilesHtml() {
    return `<section class="fd-panel fd-start"><div class="fd-ph static"><span class="fd-pt">Start something</span></div><div class="wt-start" role="group" aria-label="Start something">${Object.entries(TILE).filter(([k]) => k !== "huddle" || !MB.huddles?.off?.()).map(([k, T], i) =>
      `<button type="button" class="wt-stile mo-enter" data-start="${k}" data-k="start${k}" style="--c:${T.c};--i:${i}"><span class="wt-sico">${ic(T.d)}</span><span class="wt-stx"><b>${T.t}</b><small>${T.s}</small></span></button>`).join("")}</div></section>`;
  }
  function startFlow(k) {
    if (k === "ask") return void MB.openPalette();
    if (k === "huddle") return void (MB.huddles?.start ? MB.huddles.start() : MB.openPalette());
    if (k === "board") return void MB.openView("make");
    if (k === "sprint") { const c = MB._commands.find((x) => x.id === "new-room"); if (c) c.run(); else MB.openPalette(); }
  }

  // All clear: nothing needs you and nothing waits for review (the mockup's row; the check draws itself).
  function clearHtml(noTiles) {
    return `<div class="wt-clear mo-enter wt-small"><span class="ok">${ic('<path d="M5 12.5l4.5 4.5L19 7.5"/>')}</span><span class="wt-clear-text"><b class="t">All clear.</b> <span class="s">Nothing needs you.</span></span></div>${noTiles ? "" : tilesHtml()}`;
  }

  function deck() {
    const open = ordered();
    if (!open.length) return teachHtml() + (S.jobsLoaded && !S.review.length ? clearHtml(MB.feed?.has?.()) : "");
    current(open);
    const top = open.slice(0, FULL_CARDS), rest = open.slice(FULL_CARDS);
    return `<div class="wt-head"><h2>Needs you <b class="wt-pager mono">${open.length}</b></h2><span class="grow"></span>
        ${open.length > 1 ? `<span class="wt-keys mono">J K to move, A D to answer</span>` : ""}</div>
      ${teachHtml()}<div class="wt-g wt-g2 wt-cards">${top.map((it, i) => card(it, i)).join("")}</div>
      ${rest.length ? `<div class="wt-head wt-resthead"><h2>${rest.length} more</h2></div><div class="wt-rest">${rest.map((it, i) => card(it, i + FULL_CARDS)).join("")}</div>` : ""}`;
  }

  function sideRow(it, section) {
    const b = botOf(it);
    const sub = [esc(botName(it))];
    if (it.who) sub.push(MB.t("from {0}", MB.u(it.who)));
    if (section === "parked") sub.push(MB.t(it.outcome === "expired" ? "Expired, not done" : "No answer, parked"));
    if (it.deadlineAt) sub.push(it.deadlineAt < Date.now() ? MB.t("Overdue") : MB.t("Due {0}", esc(deadlineText(it.deadlineAt))));
    const acts = section === "others"
      ? btn("Got it", `data-act="done" data-id="${it.id}"`, "sm")
      : (it.outcome === "expired" && it.kind === "approval" ? btn("Ask again", `data-act="ask_again" data-id="${it.id}"`, "sm") : "")
        + btn("Reopen", `data-act="reopen" data-id="${it.id}"`, "sm ghost") + btn("Done", `data-act="done" data-id="${it.id}"`, "sm ghost");
    return `<div class="mb-row wt-qrow" data-id="${it.id}">
      <span class="wt-qmain static">${avatar(b, 22)}<span class="grow"><span class="wt-qtitle">${MB.serverTitle(MB.plainSrc(it.title, true), it.kind === "approval" || it.kind === "proposal")}</span><span class="wt-qsub">${sub.join(" · ")}</span></span></span>
      <div class="wt-qacts">${acts}</div></div>`;
  }
  const disclosure = (key, label, items, open, note = "") => items.length
    ? `<details class="wt-disc" data-disc="${key}" ${open ? "open" : ""}><summary><span>${label}</span><span class="wt-pager mono">${items.length}</span><span class="grow"></span>${I.chev}</summary>
        ${note ? `<div class="mb-sub wt-note">${note}</div>` : ""}<div class="d-card wt-rows" data-k="${key}">${items.map((i) => sideRow(i, key)).join("")}</div></details>` : "";

  // Working now: the jobs that are working (a face, the title, the sprint, how long) and the Bots working on a plain request of yours
  // (a Bot with no job). At most five rows, then "and N more" that opens the first project. The words and the status are the server's.
  const MAX_WORKING = 6;
  let seq = 1; // the next place in the entrance order (set by build)
  const minsText = (since) => {
    const m = Math.floor(Math.max(0, Date.now() - since) / 60000);
    return m < 1 ? "<1 min" : m < 60 ? `${m} min` : `${Math.floor(m / 60)} h`;
  };
  async function loadJobs() {
    try {
      const r = await MB.api("GET", "/api/jobs?status=working,review");
      const all = Array.isArray(r?.jobs) ? r.jobs : [];
      S.jobs = all.filter((j) => j.status === "working");
      S.review = all.filter((j) => j.status === "review");
    } catch { S.jobs = []; S.review = []; }
    S.jobsLoaded = true;
    paint();
  }
  const soonJobs = (() => { let t = null; return () => { clearTimeout(t); t = setTimeout(loadJobs, 200); }; })();
  // A live tile for each working job and each Bot working on a plain request: the face in its live mood, one sentence, what it spent so far.
  // The tile glows softly in the Bot's colour and a line of light runs along its bottom (waiting.css).
  const spendOf = (x) => (typeof x?.costUsd === "number" && isFinite(x.costUsd) ? `<span class="wt-spend mono" title="Spent so far">${esc(MB.work.money(x.costUsd))}</span>` : "");
  function workingRows() {
    const rows = [];
    for (const j of S.jobs) {
      const o = MB.bot(j.ownerId);
      if (!o || o.hidden) continue;
      rows.push(`<button type="button" class="wt-work wt-job wt-tile mo-enter mo-loop s-working__L__" data-job="${j.id}" data-fk="job${j.id}" data-k="job${j.id}" style="--c:${esc(o.color)};--i:__I__" aria-label="${esc(MB.t("Open job: {0}", MB.calmTitle(j.title)))}">
        <span class="wt-thead">${MB.avatarP(o, 36, { state: MB.jobMood(j), dot: false })}<span class="grow"><span class="wt-qtitle" translate="no">${esc(MB.calmTitle(j.title))}</span><span class="wt-qsub" translate="no">${esc(j.line || MB.t("{0} is on it", o.name))}</span></span></span>
        <span class="wt-tfoot"><span class="mb-chip wt-jchip"><span class="t">${j.project ? MB.u(j.project) : "For you"}</span></span><span class="grow"></span>${spendOf(j)}<span class="mono wt-t" data-ago="${j.updatedAt || Date.now()}">${esc(minsText(j.updatedAt || Date.now()))}</span></span></button>`);
    }
    // A Bot working on a plain request: any working Bot that has no working job listed above (it may have another job that is not working).
    for (const b of MB.bots().filter((x) => !x.hidden && MB.botState(x) === "working" && !S.jobs.some((j) => j.ownerId === x.id))) {
      rows.push(`<button type="button" class="wt-work wt-tile mo-enter mo-loop s-working__L__" data-watch="${esc(b.id)}" data-fk="watch${esc(b.id)}" data-k="watch${esc(b.id)}" style="--c:${esc(b.color)};--i:__I__">
        <span class="wt-thead">${MB.avatarP(b, 36, { dot: false })}<span class="grow"><span class="wt-qtitle">Working on your request</span><span class="wt-qsub">${esc(b.name)}</span></span></span>
        <span class="wt-tfoot"><span class="grow"></span>${S.since[b.id] ? `<span class="mono wt-t" data-ago="${S.since[b.id]}">${esc(minsText(S.since[b.id]))}</span>` : ""}<span class="wt-watch">${I.monitor}Watch</span></span></button>`);
    }
    return rows;
  }
  function working() {
    const rows = workingRows();
    if (!rows.length) return "";
    const more = rows.length - MAX_WORKING;
    const first = S.jobs.find((j) => j.projectId);
    const tail = more > 0 ? (first ? `<button type="button" class="mb-row wt-more" data-pj="${esc(first.projectId)}">and ${more} more${I.right}</button>` : `<div class="mb-row wt-more">and ${more} more</div>`) : "";
    return `<section class="wt-working"><div class="wt-head"><h2>Working now</h2></div><div class="wt-g wt-tiles" data-k="working">${rows.slice(0, MAX_WORKING).map((r, i) => r.replace("__I__", String(seq + i)).replace("__L__", S.data.open.length ? " calm" : i < 3 ? " lit" : "")).join("")}</div>${tail}</section>`;
  }
  // Ready to review: a card for each job whose result waits for you, with the real preview picture when the result has one. Tapping opens the
  // job. Approving and asking for changes happen on the result itself (Boards and the Library).
  const resultThumb = (r) => {
    if (!r) return null;
    if (r.thumb) return r.thumb;
    const m = /^a_(\d+)$/.exec(String(r.id || ""));
    return m ? rvThumb(+m[1]) : null;
  };
  // A Ready to review item opens the thing itself (a document reads like a Library file, a design like a board); Back returns to Today. Anything else opens its job.
  function openReady(jobId) {
    const j = S.review.find((x) => x.id === jobId);
    const first = j && ((j.results || []).find((r) => r.state === "review") || (j.results || [])[0]);
    const n = /^a_(\d+)$/.exec(String(first?.id || ""))?.[1];
    if (n && MB.review?.open) return void MB.review.open(+n); // Back returns to Today, where you came from
    MB.jobs?.open?.(jobId);
  }
  function review() {
    const rows = [];
    for (const j of S.review) {
      const o = MB.bot(j.ownerId);
      if (!o || o.hidden) continue;
      const first = (j.results || []).find((r) => r.state === "review") || (j.results || [])[0];
      const what = first ? first.title || String(first.ref || "").split("/").pop() : "";
      const src = resultThumb(first);
      rows.push(`<button type="button" class="wt-rcard mo-enter wt-job" data-job="${j.id}" data-fk="rev${j.id}" data-k="rev${j.id}" style="--c:${esc(o.color)};--i:${seq + rows.length}" aria-label="${esc(MB.t("Open job: {0}", MB.calmTitle(j.title)))}">
        <span class="wt-rpv ${src ? "" : "blank"}">${src ? `<img src="${esc(src)}" alt="" loading="lazy">` : I.doc}</span>
        <span class="wt-rtx"><span class="wt-qtitle" translate="no">${esc(MB.calmTitle(j.title))}</span>${what ? `<span class="wt-qsub ell" translate="no">${esc(MB.plainSrc(what, true))}</span>` : ""}
          <span class="wt-rmeta">${MB.avatarP(o, 22, { identity: true })}<span class="ell">${esc(o.name)}${j.project ? ` · ${MB.u(j.project)}` : ""}</span></span></span></button>`);
    }
    if (!rows.length) return "";
    return `<section class="wt-review"><div class="wt-head"><h2>Ready to review <b class="wt-pager mono">${rows.length}</b></h2></div><div class="wt-g wt-rcards">${rows.join("")}</div></section>`;
  }
  // EXTENSION POINT: another team's "live tiles" strip mounts into this empty container, right after Working now. Nothing here draws into it.
  const liveTiles = () => `<!-- live tiles: mount point (empty on purpose) --><div class="wt-live-tiles" id="wt-live-tiles" data-extension="live-tiles"></div>`;

  // One quiet line: today's spend and the way to the rest. No activity list on Today (finished work lives in Settings, Activity).
  function earlier() {
    const total = S.todayUsd != null ? S.todayUsd : (S.today || []).reduce((n, t) => n + (t.plan ? 0 : t.costUsd || 0), 0);
    const shown = S.shownTotal == null ? total : S.shownTotal;
    return `<div class="wt-spent" data-k="spent"><span class="wt-day mono"><span class="num" data-count="${total}">${esc(MB.work.money(shown) || "$0.00")}</span> spent today</span><button type="button" class="wt-more-link" data-all>Check activity${I.arrow}</button></div>`;
  }

  function build() {
    if (!S.loaded) return `<div class="wt-today"><div class="mb-empty"><div class="s">Loading…</div></div></div>`;
    const m = mainBot();
    seq = Math.min(S.data.open.length, 8) + 1;
    const rv = review();
    seq += S.review.length;
    // Left, wider: Needs you and Ready to review. Right: Working now and Live. On a phone the two are one column in this order.
    return `<div class="wt-today">
      ${awayHtml()}<header class="wt-hero"><div class="wt-line"><h1>${esc(greeting())}</h1><div class="eyebrow" id="wt-eyebrow">${esc(eyebrow())}</div></div>
        <button class="wt-box" data-box data-k="box" aria-label="Ask for anything, or search"><span class="ph">Ask for anything, or search</span>${m ? `<span class="pick">${avatar(m, 22)}${esc(m.name)} picks who</span>` : ""}<span class="send">${I.up}</span></button></header>
      <div class="wt-cols"><div class="wt-colL"><section class="wt-deck">${deck()}</section>${disclosure("others", "Waiting on others", S.data.others, S.othersOpen)}${disclosure("parked", "Parked", S.data.parked, S.parkedOpen, "Bots won't ask about these again.")}${rv}</div>
        <div class="wt-colR">${working()}${liveTiles()}</div></div>
      ${MB.feed?.html() || ""}${MB.feed?.has?.() && !S.data.open.length && S.jobsLoaded && !S.review.length ? tilesHtml() : ""}
      ${earlier()}
    </div>`;
  }

  // Each face carries its own clip id, so two paints of the same page differ only by those numbers: compare without them.
  const same = (h) => h.replace(/\bfb\d+\b/g, "fb");
  // Money counts up over 0.8 s instead of jumping, when the day's figure grows while you are looking.
  function countUp() {
    const el = host?.querySelector(".num[data-count]");
    if (!el) return;
    const to = +el.dataset.count, from = S.shownTotal;
    S.shownTotal = to;
    if (from == null || Math.abs(to - from) < 0.005 || MB.reduced()) { el.textContent = MB.work.money(to) || "$0.00"; return; }
    const t0 = performance.now();
    el.classList.add("tick");
    const tickFn = (now) => {
      const k = Math.min(1, (now - t0) / 800);
      if (!el.isConnected) return;
      el.textContent = MB.work.money(from + (to - from) * (1 - Math.pow(1 - k, 3))) || "$0.00";
      if (k < 1) requestAnimationFrame(tickFn); else el.classList.remove("tick");
    };
    requestAnimationFrame(tickFn);
  }

  function paint(force) {
    if (!host || !host.isConnected || MB.state.view !== "waiting") { host = null; return; } // the page body is shared: only paint while Today is open
    // A card that is leaving plays out first; the page catches up right after.
    if (!force && S.busyUntil > Date.now()) { clearTimeout(paint._t); paint._t = setTimeout(() => paint(), S.busyUntil - Date.now() + 30); return; }
    const html = build();
    const cmp = same(html);
    if (cmp === lastHtml && host.firstChild) return;
    const fk = document.activeElement?.closest?.("[data-fk]")?.dataset.fk;
    const top = host.scrollTop;
    lastHtml = cmp;
    host.innerHTML = html;
    host.scrollTop = top;
    // The entrance motion (a card or a block popping in) runs once for each thing, when the page is first shown. A live update that
    // repaints the page marks what was already here as seen, and the CSS leaves it still.
    host.querySelectorAll("[data-k]").forEach((el) => { if (S.shown.has(el.dataset.k)) el.classList.add("seen"); else S.shown.add(el.dataset.k); });
    if (fk) host.querySelector(`[data-fk="${fk}"]`)?.focus({ preventScroll: true });
    S.newIds.clear();
    countUp();
  }

  // Compact: every card after the first on a phone, after the second on a laptop (CSS shows or hides the parts; this only asks it).
  const isCompact = (c) => c.classList.contains("cmp");
  function toggleOpen(c) {
    const id = +c.dataset.id, on = !S.open.has(id);
    S.open[on ? "add" : "delete"](id);
    c.classList.toggle("open", on);
    c.classList.toggle("cmp", !on && c.dataset.rest === "1");
    c.querySelector("[data-tog]")?.setAttribute("aria-expanded", String(on));
  }

  // Moving between cards only moves the highlight; nothing is redrawn.
  function select(id, scroll = true) {
    S.sel = id;
    host?.querySelectorAll(".wt-card").forEach((c) => c.classList.toggle("sel", +c.dataset.id === id));
    if (scroll) host?.querySelector(`.wt-card[data-id="${id}"]`)?.scrollIntoView({ block: "nearest", behavior: MB.reduced() ? "auto" : "smooth" });
  }
  function step(d) {
    const open = ordered();
    if (open.length < 2) return;
    const i = open.indexOf(current(open));
    select(open[(i + d + open.length) % open.length].id);
  }

  // ---- events -----------------------------------------------------------------------
  function onClick(e) {
    const t = e.target.closest("button, summary");
    // A tap on a compact card (anywhere that is not a control) opens it; so does its small arrow.
    if (!t) { const c = e.target.closest(".wt-card[data-id]"); if (c) { select(+c.dataset.id, false); if (isCompact(c)) toggleOpen(c); } return; }
    if (t.matches("[data-tog]")) { const c = t.closest(".wt-card"); if (c) toggleOpen(c); return; }
    if (t.dataset.more) { // the third button: opens the rest of the actions as a list under the row
      const m = t.closest(".wt-card")?.querySelector(".wt-menu");
      if (m) { m.hidden = !m.hidden; t.setAttribute("aria-expanded", String(!m.hidden)); S.moreOpen[m.hidden ? "delete" : "add"](+t.dataset.more); }
      return;
    }
    if (t.dataset.detail) { // the chip line: the whole command or file under it
      const d = t.nextElementSibling, on = d?.hidden;
      if (d) { d.hidden = !on; t.setAttribute("aria-expanded", String(!!on)); S.detailOpen[on ? "add" : "delete"](+t.dataset.detail); }
      return;
    }
    if (t.dataset.away) return void (t.dataset.away === "ok" ? dismissAway() : awayOpen());
    if (t.dataset.start) return void startFlow(t.dataset.start);
    if (t.matches("[data-box]")) return void MB.openPalette();
    if (t.matches("[data-all]")) return void MB.openSettings("activity");
    if (t.dataset.room) return void MB.rooms?.open?.(t.dataset.room);
    if (t.dataset.job) return void openReady(+t.dataset.job);
    if (t.dataset.pj) return void MB.rooms?.open?.(t.dataset.pj);
    if (t.dataset.watch) return void watch(t.dataset.watch);
    if (t.dataset.deck) return step(+t.dataset.deck);
    const it = t.dataset.id ? byId(+t.dataset.id) : null;
    if (!it) return;
    if (t.matches("[data-sel]")) select(it.id);
    else if (t.dataset.answer != null) answer(it, +t.dataset.answer);
    else if (t.matches("[data-rvok]")) approveReview(it);
    else if (t.matches("[data-take]")) takeControl(it);
    else if (t.matches("[data-open]")) openCard(it);
    else if (t.matches("[data-review]")) { try { const a = artifactId(it); if (rv()?.open && a != null) rv().open(a); else openCard(it); } catch { openCard(it); } }
    else if (t.dataset.act) act(it.id, t.dataset.act, t);
  }

  const typing = (el) => !!el && (/^(input|textarea|select)$/i.test(el.tagName) || el.isContentEditable);
  const modalOpen = () => [...document.querySelectorAll('[aria-modal="true"], .modal')].some((x) => x.offsetParent !== null || x.getClientRects().length);
  document.addEventListener("keydown", (e) => {
    if (MB.state.view !== "waiting" || !host?.isConnected) return;
    if (e.ctrlKey || e.metaKey || e.altKey || e.defaultPrevented || typing(document.activeElement) || modalOpen()) return;
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    const open = ordered();
    const it = open.length ? current(open) : null;
    const onControl = document.activeElement && document.activeElement !== document.body && document.activeElement.closest("button, a, summary");
    if (k === "j" || k === "ArrowRight") { e.preventDefault(); step(1); }
    else if (k === "k" || k === "ArrowLeft") { e.preventDefault(); step(-1); }
    else if (!it) return;
    else if (k === "a" || k === "d") {
      // With focus inside a card, A and D answer that card; otherwise the highlighted one.
      const row = document.activeElement?.closest?.(".wt-card[data-id]");
      const tgt = row ? open.find((x) => x.id === +row.dataset.id) : it;
      if (!tgt) return;
      if (tgt.kind === "approval" && MB.team?.isTeam(S.cards[tgt.messageId])) return; // a team card answers with its own buttons (it carries edits)
      if (tgt.kind === "approval" && tgt.answerable && tgt.options[k === "a" ? 0 : 1]) { e.preventDefault(); answer(tgt, k === "a" ? 0 : 1); }
      else if (k === "a" && tgt.kind === "artifact" && rv() && artifactId(tgt) != null) { e.preventDefault(); approveReview(tgt); }
    }
    else if (/^[1-9]$/.test(k) && it.kind !== "approval" && it.answerable && it.options[+k - 1] != null) { e.preventDefault(); answer(it, +k - 1); }
    else if (k === "Enter" && !onControl && it.messageId) { e.preventDefault(); openCard(it); }
  });

  // ---- the page ---------------------------------------------------------------------
  MB.view({
    id: "waiting", title: "Today", order: 10, icon: ICON, group: "main", layout: "full", header: false,
    badge: () => total() || "",
    subtitle: () => (S.loaded ? (total() ? `${total()} ${total() === 1 ? "needs" : "need"} you` : "All clear") : ""),
    render(el) {
      host = el;
      lastHtml = "";
      S.shown = new Set(); // a new place: everything may arrive once
      paint();
      if (!el.dataset.wired) {
        el.dataset.wired = "1";
        el.addEventListener("click", onClick);
        // A key press on the box field opens the box with that letter already typed (when the box takes a starting text).
        el.addEventListener("keydown", (e) => {
          if (e.target.matches?.("[data-box]") && e.key.length === 1 && e.key !== " " && !e.ctrlKey && !e.metaKey && !e.altKey) { e.preventDefault(); MB.openPalette(e.key); }
        });
        el.addEventListener("toggle", (e) => {
          const d = e.target.closest?.("[data-disc]");
          if (d) S[d.dataset.disc === "others" ? "othersOpen" : "parkedOpen"] = d.open;
        }, true);
      }
      load();
      loadActivity();
      loadJobs();
      loadAway();
    },
  });

  matchMedia("(max-width: 760px)").addEventListener("change", () => { lastHtml = ""; paint(); });
  MB.needs(openCount);
  MB.botRank((b) => (openCount(b) ? 10 : 0));
  MB.on("waiting", load);
  MB.on("room", soonJobs);
  MB.on("job", soonJobs);
  MB.on("resync", soonJobs);
  MB.on("activity", soonActivity);
  MB.on("reviewList", () => paint());
  MB.on("feedData", () => paint());
  MB.on("status", (e) => {
    if (e.working && !S.since[e.botId]) S.since[e.botId] = Date.now();
    if (!e.working) delete S.since[e.botId];
    setTimeout(paint, 30);
  });
  MB.on("bot", () => setTimeout(paint, 30));

  // What other modules and the box can use.
  MB.waiting = {
    data: () => S.data,
    // The open items, most urgent first (the order of the big card and the rows).
    ordered: () => ordered(),
    teachHtml: () => teachHtml(), // the "always OK?" line under an answered approval (VectoCode shows it too)
    repaint: () => paint(),
    answer: (item, k) => answer(item, k),
    // Money or a message sent as the owner: the answer needs the amount, store, recipient and text that Today shows, so a banner or call card gives no Approve for it.
    needsDetail: (it) => {
      if (it.moneyOrJob) return true;
      const opts = Array.isArray(it.options) ? it.options : [];
      if (opts.length > 2) return true;
      if (opts.length && !opts.slice(0, 2).some((o) => /\b(deny|cancel|no|reject|stop|rechazar|cancelar|denegar)\b/i.test(String(o)))) return true;
      const q = S.cards[it.messageId] || {};
      const ak = String(it.approvalKind || q.kind || "").toLowerCase();
      if (/^(pay|send_message|post_public|browser_submit|delete|deploy_prod|push_main|laptop_control|skill_save|other)$/.test(ak)) return true;
      if (Object.prototype.hasOwnProperty.call(it, "approvalKind") && !ak) return true;
      return /pay|spend|buy|purchase|checkout|send|email|mail|message|text|post|dm|tweet|reply|forward|credits?|charged/i.test(`${it.title || ""} ${ak}`) || /amount|\$|recipient|\bto:|credits?|charged|price:/i.test(String(it.detail || ""));
    },
    act: (id, action) => act(id, action),
    open: (item) => openCard(item),
    // Highlights one open card on Today and scrolls to it (the box uses this).
    show(id) {
      S.sel = id; lastHtml = "";
      if (MB.state.view === "waiting") paint(); else MB.openView("waiting");
      setTimeout(() => host?.querySelector(`.wt-card[data-id="${id}"]`)?.scrollIntoView({ block: "nearest" }), 60);
    },
  };

  // Keep the times fresh; if an approval runs out, ask the server what happened.
  setInterval(() => {
    if (!host?.isConnected || MB.state.view !== "waiting") return;
    let expired = false;
    host.querySelectorAll("[data-exp]").forEach((el) => {
      el.textContent = leftText(+el.dataset.exp);
      if (+el.dataset.exp < Date.now()) expired = true;
    });
    host.querySelectorAll("[data-ago]").forEach((el) => (el.textContent = minsText(+el.dataset.ago)));
    const hot = S.data.open.filter(isHot).map((i) => i.id).join();
    if (hot !== hotKey) { hotKey = hot; paint(); }
    const eb = host.querySelector("#wt-eyebrow");
    if (eb) eb.textContent = eyebrow();
    if (expired) load();
  }, 1000);

  load();
})();
