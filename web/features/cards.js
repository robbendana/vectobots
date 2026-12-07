// One card for every question (spec 0.17, part 2). Whatever asks the owner something (an approval, a question, a hand-over, a draft,
// a sprint's question, a sign-in, a thing made for review) is drawn by MB.card(card, { size }) and answered through MB.cards.send.
// The data is GET /api/cards (one shape, see server/src/features/cards.rs). Sizes:
//   row   one line with buttons (a sprint page, a job page)
//   card  title, detail, buttons (Today, after the first)
//   hero  Today's first card (the same as card, never compact)
// A card names its job ("#2 in Launch plan", or "For you" for a direct request) and the chip opens the job. A result waiting for
// review is one card that only opens it: the review tools stay on the board or the file.
//
// MB.card(c) with a `match` function still registers a custom chat card (the older use, see app.js); with a card it draws one.
(() => {
  const { esc } = MB;
  const S = { list: [], byMsg: new Map(), byWait: new Map(), loaded: false, timer: null };

  // ---- data -------------------------------------------------------------------------
  async function load() {
    let d;
    try { d = await MB.api("GET", "/api/cards"); } catch { return S.list; }
    S.list = d?.cards || [];
    S.byMsg = new Map(S.list.filter((c) => c.messageId != null).map((c) => [c.messageId, c]));
    S.byWait = new Map(S.list.filter((c) => c.waitingId != null).map((c) => [c.waitingId, c]));
    S.loaded = true;
    // A chat card drawn before its job was known gets its chip now.
    if (S.list.some((c) => c.job && c.messageId != null && document.querySelector(`#messages .bubble.question[data-id="${c.messageId}"]:not(.answered) .ask-head:not(:has(.cd-job))`))) MB.rerenderChat?.();
    return S.list;
  }
  const soon = () => { clearTimeout(S.timer); S.timer = setTimeout(load, 150); };
  ["waiting", "room", "job"].forEach((t) => MB.on(t, soon));
  load();

  // ---- words ------------------------------------------------------------------------
  const KIND = {
    approval: "Approval", proposal: "New sprint", playbook: "Playbook rule", handoff: "Needs your action", login: "Sign in", question: "Question", decision: "Decision",
    draft: "Draft", needs_you: "Question", alert: "Notice", deadline: "Deadline", review: "Review", artifact: "Review",
  };
  const VERB = {
    approval: "wants your OK", proposal: "wants to start a sprint", playbook: "proposes a Playbook rule", question: "has a question", needs_you: "has a question", decision: "needs a decision",
    handoff: "needs your action", login: "needs you to sign in", draft: "wrote a draft for you", artifact: "made something for you",
    review: "made something for you", deadline: "has a deadline", alert: "has a notice", others: "is waiting",
  };
  const kindName = (k) => KIND[k] || "Needs you";
  const verb = (k) => VERB[k] || "needs you";
  const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
  const btn = (label, attrs, cls = "") => `<button type="button" class="mb-btn ${cls}" ${attrs}>${label}</button>`;
  const ic = (d) => `<svg class="i" viewBox="0 0 24 24" aria-hidden="true">${d}</svg>`;
  const I = {
    hand: ic('<path d="M18 11V6a2 2 0 0 0-4 0v5M14 10V4a2 2 0 0 0-4 0v6M10 10.5V6a2 2 0 0 0-4 0v8l-1.5-1.5a2 2 0 0 0-3 2.6L6 20a6 6 0 0 0 5 2h2a6 6 0 0 0 6-6v-5a2 2 0 0 0-4 0"/>'),
    info: ic('<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>'),
    bolt: ic('<path d="M13 2 4 14h7l-1 8 9-12h-7z"/>'),
    chev: ic('<path d="m6 9 6 6 6-6"/>'),
    doc: ic('<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/>'),
  };

  // The card as one plain object, from GET /api/cards or from a Today item, a sprint's card or a job's card (whichever the host has).
  function norm(x) {
    const extra = (x.messageId != null && S.byMsg.get(x.messageId)) || (x.waitingId != null && S.byWait.get(x.waitingId)) || {};
    const c = { ...extra, ...x };
    c.kind = extra.kind && (x.kind === "question" || x.kind === "decision" || x.kind == null) ? extra.kind : x.kind || extra.kind || "question";
    c.options = Array.isArray(x.options) ? x.options : Array.isArray(extra.options) ? extra.options : [];
    c.job = x.job || extra.job || null;
    c.jobId = x.jobId ?? extra.jobId ?? null;
    c.answerVia = x.answerVia || extra.answerVia || (c.messageId != null ? "message" : "waiting");
    return c;
  }
  // The job chip: "#2 in Launch plan", or "For you" for a direct request. It opens the job.
  // short: the host shows the sprint chip next to it, so a sprint's job is just "#2".
  function jobChip(c, short) {
    if (c.jobId == null || !c.job) return "";
    const t = c.job.project ? (short ? esc(`#${c.job.n}`) : MB.t("#{0} in {1}", esc(c.job.n), MB.u(c.job.project))) : "For you";
    return `<button type="button" class="mb-chip cd-job" data-cd="job" data-job="${c.jobId}" title="${esc(MB.t("Open the job: {0}", c.job.title || ""))}"><span class="t">${t}</span></button>`;
  }

  // The chip for a chat card, by its message (app.js askCard).
  const chipFor = (messageId) => { const c = S.byMsg.get(messageId); return c ? jobChip(c) : ""; };

  // ---- row --------------------------------------------------------------------------
  // One line: face, title, who and what, then the answers. `hook` keeps the host's own data attribute ("rm", "jb") on the
  // controls, so the host's click handler and its tests stay as they are. opts: { hook, choose (open the long choices),
  // pending, bot (the Bot or member), face(b, size), noJob (on the job's own page) }.
  function row(x, o = {}) {
    const c = norm(x);
    const h = o.hook ? `data-${o.hook}` : "data-cd";
    const b = o.bot || MB.bot(c.botId);
    const sub = [esc(c.bot || b?.name || "A Bot"), esc(kindName(c.kind))];
    if (c.frees > 0) sub.push(`<em>Unblocks ${plural(c.frees, "job", "jobs")}</em>`);
    const opts = c.kind === "review" || c.kind === "handoff" || c.kind === "login" || c.answerVia === "draft" ? [] : c.options;
    const id = `data-m="${c.messageId}"`;
    const long = opts.length > 2 || opts.some((t) => String(t).length > 16);
    let acts;
    if (!opts.length) acts = btn("Open", `${h}="open-card" ${id}`, "sm");
    else if (!long) acts = opts.map((t, k) => btn(MB.serverText(t) ?? MB.u(t), `${h}="answer" data-k="${k}" ${id}`, k ? "sm ghost" : "sm")).join("");
    else acts = btn("Choose", `${h}="choose" ${id} aria-expanded="${!!o.choose}"`, "sm");
    const choices = o.choose && long
      ? `<div class="opts rm-opts">${opts.map((t, k) => `<button type="button" class="option" ${h}="answer" data-k="${k}" ${id}><span class="key">${k < 9 ? k + 1 : ""}</span><span class="o-text">${MB.serverText(t) ?? MB.u(t)}</span></button>`).join("")}</div>` : "";
    const face = b ? (o.face ? o.face(b, 22) : MB.avatarP(b, 22, { state: "needs" })) : "";
    return `<div class="mb-row wt-qrow rm-need cd cd-row ${o.pending ? "done" : ""}" data-kind="${esc(c.kind)}">
      <button type="button" class="wt-qmain" ${h}="open-card" ${id} data-fk="card${c.messageId}" title="Open the chat">${face}<span class="grow"><span class="wt-qtitle ell">${MB.serverTitle(MB.plainSrc(c.title, true), c.kind === "approval" || c.kind === "proposal")}</span><span class="wt-qsub ell">${sub.join(" · ")}</span></span></button>
      <div class="wt-qacts">${acts}</div>${choices}${!o.noJob && jobChip(c) ? `<div class="cd-jobline">${jobChip(c)}</div>` : ""}</div>`;
  }

  // ---- card and hero ------------------------------------------------------------------
  // The whole card: the Bot's live face, what it wants, the kind, the question, the choices. opts: { key (the host's id for
  // data-id, Today's item id), compact, open, sel, picked (the option just chosen), moreOpen, rule (label), right (HTML on the
  // right of the tags), chips (more HTML chips), thumb (a picture for a review), face (HTML), kindLabel, verbLabel,
  // body (the host's own HTML for the body) }. Buttons carry data-answer, data-act,
  // data-open, data-take and data-review as before, so Today's keys (A, D, J, K) and handlers work on them.
  function body(c, o) {
    const id = `data-id="${o.key}"`;
    const opts = c.answerable === false ? [] : c.options;
    const park = `<button class="mb-btn ghost" data-act="park" ${id} title="Stop asking about this">Park</button>`;
    const chat = c.messageId != null ? `<button class="mb-btn ghost" data-open ${id}>Open the chat</button>` : "";
    const dtext = c.detail ? MB.plainSrc(c.detail, true) : "";
    const note = dtext ? MB.serverText(dtext) : null; // the server's own fixed note is translated; a Bot's words never are
    const detail = c.detail && c.kind !== "approval" && c.kind !== "proposal" ? (note ? `<p class="wt-d wt-extra">${note}</p>` : `<p class="wt-d wt-extra" translate="no">${esc(dtext)}</p>`) : "";
    if (c.kind === "approval" || c.kind === "proposal") {
      const label = o.rule ?? (c.rule ? MB.ruleLabel(c.rule) : "");
      // "Needs your OK" only repeats "wants your OK": a rule line shows only when it says something more.
      const rule = label && label !== "Needs your OK" ? `<div class="approval-rule wt-extra">${I.info}<span>${esc(label)}</span></div>` : "";
      const more = opts.slice(2).map((t, i) => `<button class="mb-link" data-answer="${i + 2}" ${id}>${esc(t)}</button>`).join("");
      const main = opts.length
        ? `${btn(`${esc(opts[0])}<kbd>A</kbd>`, `data-answer="0" ${id}`, "signal")}${opts[1] ? btn(`${esc(opts[1])}<kbd>D</kbd>`, `data-answer="1" ${id}`) : ""}`
        : chat.replace("ghost", "signal");
      // The wider choices (approve for the whole session and the like) sit behind a small "More".
      const moreD = more ? `<details class="wt-moreD wt-extra" data-moreid="${o.key}" ${o.moreOpen ? "open" : ""}><summary>More</summary><div class="wt-more">${more}</div></details>` : "";
      return `${c.detail || rule ? `<details class="more wt-extra wt-fold"><summary><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg><span>Show details</span></summary><div class="more-b">${c.detail ? `<pre class="approval-detail">${note ?? esc(dtext)}</pre>` : ""}${rule}</div></details>` : ""}
        <div class="wt-btns">${main}${park}</div>${moreD}`;
    }
    if (c.kind === "handoff") {
      const own = opts.map((t, k) => btn(MB.u(t), `data-answer="${k}" ${id}`)).join("");
      return `<p class="wt-d wt-extra"${dtext ? ' translate="no"' : ""}>${esc(dtext || `${c.bot || MB.bot(c.botId)?.name || "The Bot"} stopped because it needs your action.`)}</p>
        <div class="wt-btns">${btn(`${I.hand}Take control`, `data-take ${id}`, "signal")}${own}${park}</div>`;
    }
    // A thing made for review: it only opens. Comment, Approve, Ask for changes and Reject live where it opens.
    if (c.kind === "review" || c.kind === "artifact") {
      const pv = o.thumb
        ? `<button class="wt-pv" data-review ${id} title="Open it"><img src="${esc(o.thumb)}" alt="" loading="lazy"></button>`
        : "";
      return `${pv || detail ? `<div class="wt-rev wt-extra ${pv ? "" : "nopv"}">${pv}<div>${detail}</div></div>` : ""}
        <div class="wt-btns">${btn("Open it", `data-review ${id}`, "signal")}${c.waitingId != null ? park : ""}</div>`;
    }
    // A draft (an email or a message the Bot wrote for you): Send, or open it in the chat to edit; Discard.
    if (c.answerVia === "draft") {
      return `${detail}<div class="wt-btns">${btn("Send<kbd>A</kbd>", `data-cd="draft" data-do="send" ${id}`, "signal")}${btn("Edit in the chat", `data-open ${id}`)}${btn("Discard<kbd>D</kbd>", `data-cd="draft" data-do="discard" ${id}`, "ghost")}</div>`;
    }
    if (c.kind === "login") return `${detail}<div class="wt-btns">${chat.replace("ghost", "signal")}${park}</div>`;
    if (opts.length) {
      return `${detail}<div class="opts">${opts.map((t, k) => { const so = MB.serverText(t); return `<button class="option" ${so ? "" : 'translate="no"'} data-answer="${k}" ${id} title="${esc(t)}"><span class="key">${k < 9 ? k + 1 : ""}</span><span class="o-text">${so ?? esc(t)}</span></button>`; }).join("")}</div>
        <div class="wt-btns">${chat}${park}</div>`;
    }
    const main = c.messageId != null ? chat.replace("ghost", "signal") : btn("Mark done", `data-act="done" ${id}`, "signal");
    return `${detail}<div class="wt-btns">${main}${park}</div>`;
  }

  // The card as Today draws it: the Bot's face, "Name what it wants" on one line, the cost at the right (only when the item carries one),
  // the question as the title, then the host's body (a chip line, the buttons). A faint poster of the Bot sits behind the top right corner.
  // The small context line (project, what it unblocks) shows under the title only when there is something to say.
  function full(x, o = {}) {
    const c = norm(x);
    const b = o.bot || MB.bot(c.botId);
    const name = o.name || c.bot || b?.name || "A Bot";
    const key = o.key ?? c.waitingId ?? c.id;
    const oo = { ...o, key };
    const jc = c.job?.project ? jobChip(c, !!o.projectShown) : "";
    const ctx = (o.ctx || "") + (o.chips || "") + jc + (c.moneyOrJob || c.money ? `<span class="mb-chip">Money or job</span>` : "") + (c.parked ? `<span class="mb-chip">Parked</span>` : "");
    const cost = typeof c.costUsd === "number" && isFinite(c.costUsd) ? MB.work.money(c.costUsd) : "";
    const compact = o.size !== "hero" && o.compact;
    return `<article class="wt-card mo-enter cd cd-${o.size === "hero" ? "hero mo-loop" : "card"} ${compact ? "cmp" : ""} ${o.open ? "open" : ""} ${o.sel ? "sel" : ""} ${o.picked != null ? "answered" : ""} ${c.parked ? "parked" : ""}" data-id="${key}" data-k="c${key}" data-i="${o.i ?? 0}" data-rest="${o.rest ? 1 : 0}" data-kind="${esc(c.kind)}" style="--c:${esc(b?.color || "#888")};--i:${o.i ?? 0}">
      ${b ? `<span class="poster mo-loop" aria-hidden="true">${MB.poster(b, 190)}</span>` : ""}
      <div class="wt-top">${o.face ?? (b ? MB.avatarP(b, 36, { dot: false }) : "")}<span class="wt-who"><b>${esc(name)}</b> <span>${esc(o.verbLabel || verb(c.kind))}</span></span>${o.right || ""}${cost ? `<span class="wt-cost mono" title="What this Bot has spent">${esc(cost)}</span>` : ""}<button type="button" class="wt-tog" data-tog aria-expanded="${!!o.open}" aria-label="Show the whole card" title="Show the whole card">${I.chev}</button></div>
      <h3>${MB.serverTitle(MB.plainSrc(c.title, true), c.kind === "approval" || c.kind === "proposal")}</h3>${ctx ? `<div class="wt-ctx wt-extra">${ctx}</div>` : ""}${o.body ?? body(c, oo)}</article>`;
  }

  // ---- answering ----------------------------------------------------------------------
  // The one way an answer goes back, whatever drew the card. k is the option's place; text a typed answer.
  async function send(x, k, text) {
    const c = norm(x);
    switch (c.answerVia) {
      case "draft": return MB.api("POST", `/api/bots/${c.botId}/drafts/${c.messageId}/${k === 0 || k === "send" ? "send" : "discard"}`, {});
      case "waiting": return MB.api("POST", `/api/waiting/${c.waitingId}`, { action: k === "park" ? "park" : "done" });
      case "open": return open(c);
      default: return MB.api("POST", `/api/bots/${c.botId}/messages`, { text: text ?? c.options[k], answer: { messageId: c.messageId, option: text == null ? k : null } });
    }
  }
  // Opening a card goes to its job when it has one; else to the thing it asks about (a review), else to the chat.
  async function open(x) {
    const c = norm(x);
    if (c.answerVia === "open" && c.ref && MB.review?.open) return MB.review.open(c.ref);
    if (c.jobId != null && MB.jobs?.open) return MB.jobs.open(c.jobId);
    return MB.openBot(c.botId);
  }

  document.addEventListener("click", async (e) => {
    const t = e.target.closest?.("[data-cd]");
    if (!t) return;
    if (t.dataset.cd === "job") { e.preventDefault(); e.stopPropagation(); return void MB.jobs?.open?.(+t.dataset.job); }
    if (t.dataset.cd === "draft") {
      const card = S.list.find((c) => String(c.waitingId ?? c.id) === t.dataset.id || String(c.messageId) === t.dataset.m || c.id === `m${t.dataset.id}` || `m${c.messageId}` === t.dataset.id);
      if (!card) return;
      t.disabled = true;
      t.closest(".cd")?.classList.add("answered");
      t.classList.add("picked");
      try { await send(card, t.dataset.do); MB.answered?.(card.botId, S.list.length <= 1); } catch (err) { MB.toast(err.message || "That didn't work. Try again.", { kind: "error" }); }
      await load();
      MB.waiting?.reload?.();
    }
  }, true);

  // ---- MB.card ------------------------------------------------------------------------
  const register = MB.card.bind(MB);
  MB.card = function (c, o = {}) {
    if (c && typeof c.match === "function") return register(c);
    return o.size === "row" ? row(c, o) : full(c, o);
  };
  MB.cards = { load, all: () => S.list, byMessage: (m) => S.byMsg.get(m) || null, byWaiting: (w) => S.byWait.get(w) || null, send, open, kindName, verb, norm, chip: chipFor };
  // Tidy: the answer buttons of a card are equal columns across the card, one line each. When a label does not fit its column (measured, not counted) the row gets class "long" and shows one full-width column.
  // Only nodes that are ADDED are looked at (never the whole page), and a row is measured again when its width changes.
  const fitRow = (r) => {
    r.classList.remove("long");
    if ([...r.children].some((b) => b.scrollWidth > b.clientWidth + 1)) r.classList.add("long");
  };
  const ro = typeof ResizeObserver === "function" ? new ResizeObserver((es) => es.forEach((e) => fitRow(e.target))) : null;
  const mark = (root) => {
    const rows = root.matches?.(".wt-btns, .hd-two") ? [root] : [...(root.querySelectorAll?.(".wt-btns, .hd-two") || [])];
    rows.forEach((r) => { if (r.dataset.l) return; r.dataset.l = "1"; fitRow(r); ro?.observe(r); });
  };
  new MutationObserver((recs) => { for (const m of recs) for (const n of m.addedNodes) if (n.nodeType === 1) mark(n); }).observe(document.documentElement, { childList: true, subtree: true });
  mark(document.documentElement);
})();
