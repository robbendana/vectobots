// MegaBots feature: Costs (the view id stays "activity"; it was called Work done). The month against the limit, each finished task and what it cost; the steps only on demand.
// The old step-by-step feed is kept behind one quiet link at the bottom ("Other changes").
(() => {
  const { esc } = MB;
  const KEY = "mb.activity.lastVisit";
  const PAGE = 50;
  const KIND_GROUPS = [
    { id: "", label: "Everything", kinds: "" },
    { id: "tasks", label: "Tasks", kinds: "task_started,task_done,task_failed,task_stopped" },
    { id: "approvals", label: "Approvals", kinds: "approval_asked,approved,denied,auto_allowed" },
    { id: "blocked", label: "Blocked", kinds: "blocked" },
    { id: "routines", label: "Routines", kinds: "routine_ran" },
    { id: "handoffs", label: "Handoffs", kinds: "handoff,delegated" },
    { id: "other", label: "Files and memory", kinds: "file,memory,control" },
  ];
  // `state` is the old feed (Other changes). `W` is the Work done list.
  const state = { bot: "", group: "", items: [], more: false, loading: false, away: null, error: "", el: null };
  const W = { mode: "tasks", standalone: false, dayOpen: new Set(), q: "", seq: 0, bot: "", room: "", failed: false, items: [], days: [], more: false, loading: false, loaded: false, error: "", totals: null, open: new Set(), steps: {} };
  const I = {
    x: `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>`,
    chev: `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6"/></svg>`,
    search: `<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5"/><path d="M16 16l4.5 4.5"/></svg>`,
    back: `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 6l-6 6 6 6"/></svg>`,
    right: `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>`,
    arrow: `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6"/></svg>`,
  };

  const read = (k) => { try { return localStorage.getItem(k); } catch { return null; } };
  const write = (k, v) => { try { localStorage.setItem(k, v); } catch {} };
  const { money, duration, costWord } = MB.work;

  function dayLabel(ts) {
    const diff = MB.zone.daysAgo(ts);
    if (diff === 0) return "Today";
    if (diff === 1) return "Yesterday";
    return MB.zone.fmt({ weekday: "short", month: "short", day: "numeric" }, ts);
  }
  // A day as the server names it ("2026-11-17", in the owner's day), from the time a task finished (or started).
  const dayId = (ts) => new Date(ts + MB.work.tzMinutes() * 60000).toISOString().slice(0, 10);
  const when = (it) => it.finishedAt || it.startedAt;
  const face = (b, T, o = {}) => (b ? MB.avatarP(b, T, { identity: true, ...o }) : "");
  const clock = (ts) => MB.zone.clock(ts);

  // One plain empty state: the main Bot's avatar, a title, one sentence and an optional button.
  function empty(title, sentence, button = "") {
    const b = MB.bots().find((x) => x.primary && !x.hidden) || MB.bots().find((x) => !x.hidden);
    const bob = b ? `<span class="bob">${MB.avatarP(b, 72, { still: false, dot: false, big: true, state: "idle" })}</span>` : "";
    return `<div class="mb-empty">${bob}<div class="t">${esc(title)}</div><div class="s">${esc(sentence)}</div>${button}</div>`;
  }

  // ======================================================================== Work done
  async function loadTasks(more) {
    if (W.loading && more) return;
    const seq = ++W.seq; // a newer search or filter makes an older answer stale
    W.loading = true; W.error = "";
    paint(); // the list says it is busy (and keeps what it shows until the new answer arrives)
    try {
      const q = new URLSearchParams({ limit: String(PAGE), offset: String(MB.work.tzMinutes()) });
      if (W.q.trim()) q.set("q", W.q.trim());
      if (W.bot) q.set("bot", W.bot);
      if (W.room) q.set("room", W.room);
      if (W.failed) q.set("failed", "1");
      if (more && W.items.length) q.set("before", W.items[W.items.length - 1].id);
      const r = await MB.api("GET", `/api/tasks?${q}`);
      if (seq !== W.seq) return;
      W.items = more ? W.items.concat(r.items || []) : r.items || [];
      W.days = mergeDays(more ? W.days : [], r.days);
      W.more = !!r.more;
      W.totals = r.totals || W.totals;
      W.loaded = true;
      // Each Bot's own monthly cap (About this Bot), shown beside its spend. Missing module: nothing shows.
      if (!more) { try { W.caps = (await MB.api("GET", "/api/caps")).bots || {}; } catch { W.caps = {}; } }
    } catch { if (seq !== W.seq) return; W.error = "Couldn't load the finished work. Try again."; }
    W.loading = false;
    paint();
  }

  // The last few finished tasks for the top of Costs (a teaser; the whole list is behind "See all activity").
  const TEASE = 5;
  const Tz = { items: null, error: false };
  async function loadTeaser() {
    try {
      const r = await MB.api("GET", `/api/tasks?limit=12&offset=${MB.work.tzMinutes()}`);
      Tz.items = (r.items || []).filter((x) => !x.nothing).slice(0, TEASE); Tz.error = false;
      W.totals = r.totals || W.totals; // the three figures come with this answer
      W.days = mergeDays(W.days, r.days);
    } catch { Tz.error = true; if (!Tz.items) Tz.items = []; }
    paint();
  }

  // The server's total for each day on the page (over all of the day's tasks, not only the rows loaded).
  const mergeDays = (old, next) => { const m = new Map(old.map((d) => [d.day, d])); for (const d of next || []) m.set(d.day, d); return [...m.values()]; };

  // The live event: fetch what is loaded again (at least one page), keep open rows and the scroll place.
  let liveTimer = null;
  async function refreshTasks() {
    if (!here() || W.mode !== "all" || W.loading || !W.loaded) return;
    try {
      // Fetch again as many rows as are on the page (a few more, for new work), page by page.
      const want = Math.max(PAGE, W.items.length + 10);
      let items = [], more = false, totals = null, days = [];
      while (items.length < want) {
        const q = new URLSearchParams({ limit: String(Math.min(200, want - items.length)), offset: String(MB.work.tzMinutes()) });
        if (W.q.trim()) q.set("q", W.q.trim());
        if (W.bot) q.set("bot", W.bot);
        if (W.room) q.set("room", W.room);
        if (W.failed) q.set("failed", "1");
        if (items.length) q.set("before", items[items.length - 1].id);
        const r = await MB.api("GET", `/api/tasks?${q}`);
        items = items.concat(r.items || []); more = !!r.more; totals = r.totals || totals; days = mergeDays(days, r.days);
        if (!r.more || !(r.items || []).length) break;
      }
      W.items = items; W.days = days; W.more = more; W.totals = totals || W.totals; W.error = "";
      loadToday();
      // Open rows show the newest steps (a running task adds more).
      for (const k of W.open) { const it = W.items.find((x) => String(x.id) === k); if (it) loadSteps(it, true); }
    } catch { return; }
    paint();
  }

  async function loadSteps(it, quiet) {
    const k = String(it.id);
    if (!quiet) W.steps[k] = { state: "loading", items: [] };
    if (!quiet) paint();
    try {
      const r = await MB.api("GET", `/api/tasks/${encodeURIComponent(it.ref)}/steps?bot=${encodeURIComponent(it.botId)}`);
      W.steps[k] = { state: "ok", items: r.items || [] };
    } catch { if (!quiet || !W.steps[k]) W.steps[k] = { state: "error", items: [] }; }
    paint();
  }

  const bar = (usd, max) => `<span class="wd-bar" aria-hidden="true"><i style="width:${max > 0 ? Math.max(3, Math.round((usd / max) * 100)) : 0}%"></i></span>`;

  // The month against the limit, as one compact row. "Change limit" opens the Spending controls (the usage module's own
  // section) in place; this page does not copy their logic.
  const S = { data: null, open: false, node: null };
  const whole = (x) => (Number.isInteger(x) ? `$${x}` : money(x));
  const limitTab = () => MB._tabs.find((t) => t.id === "usage");
  async function loadSpend() {
    try { S.data = await MB.api("GET", `/api/usage?offset=${MB.work.tzMinutes()}`); } catch { S.data = null; }
    S.done = true;
    paint();
  }
  // The limit controls open under the figures (the usage module's own section, in place).
  // Paid and covered (design strategy decision 1, mockup Costs): money is what API keys were charged; work on a plan is
  // written "≈$" and dimmer, and is never added to money.
  const approx = (v) => { const m = money(v); return m && !m.startsWith("under") ? "≈" + m : m; };
  const onPlans = (v) => (v >= 0.01 ? `<span class="wd-onplan mono">+ ${approx(v)} on plans</span>` : "");

  function spendRow() {
    return S.open ? `<section class="d-card cs-spend" aria-label="Monthly limit"><div class="sbody cs-limit" id="cs-limit-host"></div></section>` : "";
  }
  // The controls keep their own node across a redraw of this page, so typing a limit is never lost.
  function mountLimit() {
    const host = state.el?.querySelector("#cs-limit-host");
    if (!host) { S.node = null; return; }
    if (!S.node) {
      S.node = document.createElement("div");
      try { limitTab().render(S.node); } catch (err) { console.error(err); S.node.textContent = "This part failed to load."; }
    }
    host.appendChild(S.node);
    MB.hints(host);
  }

  // Three tiles as in the mockup: today, this week, this month. Each shows dollars paid on API keys, with plan use beside it,
  // dimmer. The month carries the 20-block meter against the limit (paid only) and the way in to change it.
  // Quiet placeholder shapes (no spinner): the same boxes as the real figures, so nothing moves when the numbers arrive.
  const sk = (cls) => `<span class="sk ${cls}" aria-hidden="true"></span>`;
  // One bar for the whole page. Money (API keys) is a solid fill; work on a plan is hollow and striped.
  const meterBar = (pct, level, kind, label) =>
    `<div class="wd-meter ${kind} ${level}" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.min(100, Math.round(pct))}" aria-label="${esc(label)}"><i style="width:${Math.min(100, Math.max(0, pct))}%"></i></div>`;

  function figures() {
    const t = W.totals || {}, d = S.data;
    const have = !!W.totals, split = t.todayApiUsd != null; // a server that reports the split (older: the size of all runs)
    const amt = (v) => (have ? `<div class="wd-amt mono num" data-count="${v || 0}">${money(v || 0) || "$0.00"}</div>` : `<div class="wd-amt">${sk("sk-amt")}</div>`);
    const plan = () => ""; // "≈ $x more on plans" is not repeated here: the By Bot legend and the ≈ mark say it
    const head = (label, extra = "") => `<div class="wd-fh"><div class="wd-fl"><div class="eyebrow">${label}</div></div>${extra}</div>`;
    const fig = (label, paid, pl, i) => `<div class="wd-fig" style="--i:${i}">${head(label)}<div class="wd-mrow">${amt(paid)}${plan(pl)}</div></div>`;
    const change = limitTab() && S.done ? `<button type="button" class="mb-btn sm ghost" data-act="limit" aria-expanded="${S.open}">Change limit</button>` : "";
    const monthPaid = d && d.spentUsd != null ? d.spentUsd : split ? t.monthApiUsd : t.monthUsd;
    let month;
    if (!S.done) {
      month = `<div class="wd-fig month" style="--i:2">${head("This month")}<div class="wd-mrow">${amt(monthPaid)}</div><div class="wd-meter sk-meter">${sk("sk-bar")}</div></div>`;
    } else if (d && d.limitUsd > 0) {
      const pct = Math.max(0, d.percent || 0), level = pct >= 95 ? "bad" : pct >= 80 ? "warn" : "";
      const pl = "";
      month = `<div class="wd-fig month" style="--i:2">${head("This month", change)}<div class="wd-mrow">${amt(monthPaid)}<span class="wd-onplan mono">of ${esc(whole(d.limitUsd))} limit</span>${pl}</div>${meterBar(pct, level, "money", `${Math.round(pct)}% of the monthly limit used`)}</div>`;
    } else {
      month = `<div class="wd-fig month" style="--i:2">${head("This month", change)}<div class="wd-mrow">${amt(monthPaid)}${plan(t.monthPlanUsd) || (limitTab() ? `<span class="wd-onplan mono">No monthly limit set</span>` : "")}</div></div>`;
    }
    return `<h1 class="wd-h1">Costs</h1><section class="wd-figs ${have ? "" : "loading"}" aria-label="Money paid on API keys" ${have ? "" : 'aria-busy="true"'}>${fig("Today", split ? t.todayApiUsd : t.todayUsd, t.todayPlanUsd, 0)}${fig("This week", split ? t.weekApiUsd : t.weekUsd, t.weekPlanUsd, 1)}${month}${planTiles()}</section><p class="wd-planline">${MB.learn((U.lim?.accounts || []).some((a) => a.billing === "subscription") ? "plan-usage" : "costs")}</p>${meterKey()}`;
  }
  // What the two kinds of bar mean, once, in words and as the two shapes (only when a plan bar is on the page).
  let hasPlanBar = false;
  const meterKey = () => (hasPlanBar ? `<p class="wd-key"><span class="wd-keyi"><i class="sw money" aria-hidden="true"></i>Solid: money you pay (API keys)</span><span class="wd-keyi"><i class="sw plan" aria-hidden="true"></i>Striped: work on a plan</span></p>` : "");

  // What each Bot cost today, from today's finished tasks (all Bots, whatever the list below is filtered to). The server only
  // totals the month per Bot, so when today does not fit one page of tasks the rows say "this month" instead.
  const T = { byBot: null, complete: false };
  async function loadToday() {
    try {
      const r = await MB.api("GET", `/api/tasks?limit=200&offset=${MB.work.tzMinutes()}`);
      const today = dayId(Date.now()), by = new Map();
      for (const it of r.items || []) if (dayId(when(it)) === today && it.status !== "running" && it.botId) by.set(it.botId, (by.get(it.botId) || 0) + (it.costUsd || 0));
      const last = (r.items || [])[(r.items || []).length - 1];
      T.byBot = [...by].map(([botId, usd]) => ({ botId, usd }));
      T.complete = !r.more || !last || dayId(when(last)) !== today;
    } catch { T.byBot = null; }
    paint();
  }
  // A2: the plan's usage meter (GET /api/limits) and, inside a sprint, "By job" (GET /api/jobs?project=).
  // A reading is only what the sign-in last reported, with the time it said it; a missing figure is "Not reported".
  const U = { lim: null, jobs: null, jobsFor: "" };
  const OLD_MS = 0; // every plan line says when it was last read, so a stale figure never looks current
  const PLAN = { claude: "Claude plan", codex: "ChatGPT plan", agy: "Gemini plan" };
  async function loadLimits() {
    try { U.lim = await MB.api("GET", "/api/limits"); } catch { U.lim = null; }
    try { U.plans = (await MB.api("GET", `/api/usage?offset=${MB.work.tzMinutes()}`)).plans || []; } catch { U.plans = U.plans || []; }
    U.done = true;
    paint();
    MB.refreshLimits?.();
  }
  async function loadJobs() {
    const id = W.room;
    U.jobsFor = id;
    if (!id) { U.jobs = null; return paint(); }
    try {
      const r = await MB.api("GET", `/api/jobs?project=${encodeURIComponent(id)}`);
      if (U.jobsFor === id) U.jobs = Array.isArray(r?.jobs) ? r.jobs : [];
    } catch { if (U.jobsFor === id) U.jobs = null; }
    paint();
  }
  const clockAt = (ms) => MB.zone.clock(ms); // the owner's clock (the Settings time zone), like every time on the page
  function resetsWord(ms) {
    if (!ms) return "";
    return MB.zone.daysAgo(ms) === 0 ? `resets ${clockAt(ms)}` : `resets ${MB.zone.fmt({ weekday: "short" }, ms)} ${clockAt(ms)}`;
  }
  function ago(ms, now) {
    const m = Math.max(0, Math.round((now - ms) / 60000));
    if (m < 1) return MB.t("just now");
    if (m < 60) return `${m} min ago`;
    const h = Math.round(m / 60);
    return h < 48 ? `${h} h ago` : `${Math.round(h / 24)} days ago`;
  }
  // Last 30 days (A2, spec 0.16): spend per day from /api/usage `days`, one small chart, the total in words for a screen reader.
  const shortDay = (d) => { const [y, m, dd] = String(d).split("-").map(Number); return new Date(y, m - 1, dd).toLocaleDateString((window.MBI18N ? MBI18N.locale : "en-US"), { day: "numeric", month: "short" }); };
  function daysHtml() {
    const days = Array.isArray(S.data?.days) ? S.data.days.filter((d) => d && typeof d.costUsd === "number") : [];
    if (days.length < 2) return "";
    const split = days.some((d) => typeof d.paidUsd === "number");
    const paid = (d) => (split ? d.paidUsd || 0 : d.costUsd), plan = (d) => (split ? d.planUsd || 0 : 0);
    const total = days.reduce((n, d) => n + paid(d), 0), covered = days.reduce((n, d) => n + plan(d), 0);
    const peak = Math.max(...days.map(paid)), top = Math.max(...days.map((d) => paid(d) + plan(d)));
    const Wd = 600, Hd = 72, pad = 5, max = Math.max(top, 0.0001), step = (Wd - pad * 2) / (days.length - 1);
    const path = (f) => days.map((d, i) => `${i ? "L" : "M"}${(pad + i * step).toFixed(1)} ${(Hd - pad - (f(d) / max) * (Hd - pad * 2)).toFixed(1)}`).join(" ");
    const line = path(paid), both = path((d) => paid(d) + plan(d));
    const area = `${line} L${(pad + (days.length - 1) * step).toFixed(1)} ${Hd - pad} L${pad} ${Hd - pad} Z`;
    const hits = days.map((d, i) => `<rect x="${(pad + i * step - step / 2).toFixed(1)}" y="0" width="${step.toFixed(1)}" height="${Hd}" class="usg-hit"><title>${esc(shortDay(d.day))}: ${esc(money(paid(d)) || "$0.00")}${plan(d) >= 0.005 ? ` + ≈${esc(money(plan(d)))} on plans` : ""}</title></rect>`).join("");
    const words = `Spend per day for the last 30 days: ${money(total) || "$0.00"} paid on keys in total, the most in one day ${money(peak) || "$0.00"}${covered >= 0.005 ? `; plans covered about ${money(covered)} more` : ""}.`;
    return `<div class="wd-ucard wd-days"><div class="wd-uhead"><span class="wd-uname">Last 30 days</span><span class="wd-uread mono">${esc(money(total) || "$0.00")}${onPlans(covered)}</span></div>
      <svg class="usg-spark wd-spark" viewBox="0 0 ${Wd} ${Hd}" preserveAspectRatio="none" role="img" aria-label="${esc(words)}">${covered >= 0.005 ? `<path d="${both}" class="wd-cline"/>` : ""}<path d="${area}" class="usg-area"/><path d="${line}" class="usg-line"/>${hits}</svg>
      <div class="usg-spark-labels"><span>${esc(shortDay(days[0].day))}</span><span>Peak day ${esc(money(peak) || "$0.00")}</span><span>Today</span></div></div>`;
  }
  // One tile per plan in use, under This month (decision 1): the weekly percent big, the block meter (amber above 85%), and
  // one line with the reset and the 5-hour figure. A plan that reported nothing says so; no percent is ever guessed.
  function planTiles() {
    hasPlanBar = false;
    const L = U.lim;
    if (!L) return U.done ? "" : `<div class="wd-fig wd-plan" style="--i:3"><div class="wd-plabel">${sk("sk-line")}</div><div class="wd-meter sk-meter">${sk("sk-bar")}</div></div>`;
    const subs = (L.accounts || []).filter((a) => a.billing === "subscription");
    if (!subs.length) {
      return Object.values(L.bots || {}).includes("subscription")
        ? `<div class="wd-fig wd-plan none" style="--i:3"><div class="wd-fh"><div class="eyebrow">Your plan</div><span class="wd-pnone mono">no meter yet</span></div></div>` : "";
    }
    const now = L.now || Date.now();
    return subs.map((a, i) => {
      const name = PLAN[a.harness] || "Your plan";
      const ws = (a.windows || []).filter((w) => typeof w.used === "number");
      const week = ws.find((w) => w.key === "seven_day") || ws[ws.length - 1];
      if (!week) return `<div class="wd-fig wd-plan none" style="--i:${3 + i}"><div class="wd-fh"><div class="eyebrow">${esc(name)}</div><span class="wd-pnone mono">no meter reported</span></div></div>`;
      // A window that has reset since the reading is shown as an estimate of about nothing used, never as the old figure.
      const rolled = !!(week.resetsAt && week.resetsAt < now);
      const pct = rolled ? 0 : Math.max(0, Math.min(100, Math.round(week.used * 100)));
      const full = !rolled && (week.status === "rejected" || pct >= 100);
      const level = full ? "bad" : pct > 85 ? "warn" : "";
      hasPlanBar = true;
      const span = week.key === "seven_day" ? "this week" : String(week.label || "this window").toLowerCase();
      const reset = week.resetsAt ? (week.resetsAt < now ? ", reset since the last reading (estimate)" : `, ${resetsWord(week.resetsAt)}`) : "";
      const part = (w) => `${w.key === "five_hour" ? "5-hour window" : esc(String(w.label).replace(/s$/, "").replace(/ /g, "-"))} ${w.resetsAt && w.resetsAt < now ? "reset since the last reading (estimate)" : `${Math.round(w.used * 100)}% used${w.resetsAt ? `, ${esc(resetsWord(w.resetsAt))}` : ""}`}`;
      // A ChatGPT plan that sends no 5-hour window (OpenAI: Pro plans have none) says so.
      const noFive = a.harness === "codex" && !ws.some((w) => w.key === "five_hour") ? "no 5-hour limit reported on this plan" : "";
      const others = [...ws.filter((w) => w !== week).map(part), noFive].filter(Boolean);
      const old = a.readAt && now - a.readAt >= OLD_MS ? `read ${ago(a.readAt, now)}` : "";
      // The last check failed (not signed in, a key instead of the plan): say so, so an old figure is not taken for a current one.
      const bad = (L.checks || []).find((c) => c.harness === a.harness && !c.ok && c.checkedAt > (a.readAt || 0) && now - c.checkedAt < 6 * 3600 * 1000);
      const failed = bad ? (/with a key/.test(bad.note || "") ? "not checked: signed in with a key" : "couldn't check just now") : "";
      // Each piece is its own span, so each one is translated on its own.
      const line = [...others, old, failed].filter(Boolean).map((x, k) => `${k ? " · " : ""}<span>${x}</span>`).join("");
      const plain = full ? `${name}: used up ${span}${reset}` : `${name}: ${pct}% of ${span} used${reset}`;
      const label = full ? `${esc(name)}: <span class="wd-pct mono num">Used up</span> ${esc(span)}${esc(reset)}` : `${esc(name)}: <span class="wd-pct mono num">${pct}%</span> of ${esc(span)} used${esc(reset)}`;
      return `<div class="wd-fig wd-plan ${level}" style="--i:${3 + i}"><div class="wd-plabel">${label}</div>
        ${meterBar(pct, level, "plan", plain)}
        ${line ? `<div class="wd-pline mono">${line}</div>` : ""}</div>`;
    }).join("");
  }
  // The last 30 days: paid per day as a solid line, plan use as a dim dashed layer above it (never added to money).
  function usageHtml() {
    const spark = daysHtml();
    return spark ? `<section class="wd-usage" aria-label="Last 30 days"><div class="wd-ucards">${spark}</div></section>` : "";
  }
  function byJobHtml() {
    if (!W.room || U.jobsFor !== W.room || !U.jobs) return "";
    const rows = U.jobs.filter((j) => j.costUsd > 0).sort((a, b) => b.costUsd - a.costUsd);
    if (!rows.length) return "";
    const max = Math.max(...rows.map((j) => j.costUsd));
    return `<section class="wd-split wd-byjob"><div class="wd-sh"><h2>By job</h2><span class="wd-sub">in this Sprint</span></div>${rows.map((j, i) => {
      const o = MB.bot(j.ownerId);
      return `<button type="button" class="wd-srow link" style="--i:${i};${o ? `--c:${esc(o.color)}` : ""}" data-job="${esc(j.id)}" aria-label="${esc(MB.t("Open job #{0}: {1}, {2}", j.n, j.title, money(j.costUsd) || "$0.00"))}">${o ? `<span class="wd-sav">${face(o, 24)}</span>` : ""}<span class="wd-sname ell"><span class="mono wd-jn">#${esc(j.n)}</span> ${MB.u(j.title)}</span>${bar(j.costUsd, max)}<span class="wd-samt mono">${money(j.costUsd) || "$0.00"}</span></button>`;
    }).join("")}</section>`;
  }
  function splits() {
    const t = W.totals || {};
    // Today per Bot from the server, paid and covered apart (older server: from today's tasks, then the month).
    const split = Array.isArray(t.todayByBot);
    const todayRows = split ? t.todayByBot.map((x) => ({ botId: x.botId, api: x.apiUsd || 0, plan: x.planUsd || 0, usd: (x.apiUsd || 0) + (x.planUsd || 0) })) : T.byBot && T.complete ? T.byBot : null;
    const bots = (todayRows || t.byBot || []).filter((x) => MB.bot(x.botId) && x.usd > 0).sort((a, b) => b.usd - a.usd);
    const rooms = (t.byRoom || []).slice().sort((a, b) => b.usd - a.usd);
    const CS_MIC_I = '<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21"/></svg>';
    // Each list folds shut (the choice is remembered on this device): By Bot opens by default, By Sprint stays tucked away.
    const foldOpen = (k, d) => { try { const v = localStorage.getItem("costs.fold." + k); return v == null ? d : v === "1"; } catch { return d; } };
    const part = (key, title, sub, rows, dflt) => `<details class="wd-split wd-fold" data-fold="${key}" ${foldOpen(key, dflt) ? "open" : ""}><summary class="wd-sh"><span class="wd-chev">${I.chev}</span><h2>${title}</h2><span class="wd-sub">${sub}</span></summary>${rows}</details>`;
    const out = [];
    // One line for all the live voice, across every Bot (it is already inside each Bot's total above): the last row of By Bot.
    const vo = t.voice;
    const voiceRow = vo && (vo.monthUsd > 0 || vo.todayUsd > 0)
      ? `<div class="wd-vrow" style="--i:${bots.length}"><span class="wd-vname" title="${esc(MB.t("Live voice"))}" role="img" aria-label="${esc(MB.t("Live voice"))}">${CS_MIC_I}<span>${esc(MB.t("Voice"))} · ${esc(MB.t("all Bots"))}</span></span>${[["Today", vo.todayUsd], ["This week", vo.weekUsd], ["This month", vo.monthUsd]].map(([k, v]) => `<span class="wd-vcell"><span class="wd-dim">${esc(MB.t(k))}</span><b class="mono">${money(v) || "$0.00"}</b></span>`).join("")}</div>`
      : "";
    if (bots.length) {
      const max = Math.max(...bots.map((x) => x.usd));
      out.push(part("bot", todayRows ? "By Bot, today" : "By Bot", todayRows ? "" : "this month", bots.map((x, i) => {
        const b = MB.bot(x.botId);
        const c = W.caps?.[x.botId];
        const capTag = c && c.capUsd != null ? `<span class="wd-btag ${c.waiting ? "hit" : ""}" title="${c.waiting ? "Paused at its monthly cap" : "Its monthly cap"}">${esc(MB.t(c.waiting ? "Paused · cap {0}" : "cap {0}", money(c.capUsd)))}</span>` : "";
        const api = x.api != null ? x.api : x.usd, plan = x.plan || 0;
        const w = (v) => (max > 0 && v > 0 ? Math.max(3, Math.round((v / max) * 100)) : 0);
        const bars = `<span class="wd-bar" aria-hidden="true">${api > 0 ? `<i style="width:${w(api)}%"></i>` : ""}${plan > 0 ? `<i class="plan" style="width:${w(plan)}%"></i>` : ""}</span>`;
        const amount = api > 0 && plan > 0 ? `${money(api)} <span class="wd-dim">+ plan</span>` : plan > 0 ? `<span class="wd-dim">On a plan</span>` : money(api) || "$0.00";
        // Next to the name: its AI (a chip) and its live voice (a microphone), each with a small meter; the total stays on the right.
        const vUsd = t.voice && t.voice.todayByBot ? Number(t.voice.todayByBot[x.botId]) || 0 : 0;
        // The AI part is what was paid by key (plan work has no dollars of its own), so a plan Bot reads "plan" and never a made-up figure.
        const infApi = Math.max(0, api - vUsd);
        const split2 = todayRows ? MB.costSplit(infApi, vUsd, { meters: true, infNote: plan > 0 ? (infApi > 0 ? "+ plan" : "plan") : "" }) : "";
        return `<div class="wd-srow ${split2 ? "wd-brow" : ""}" style="--c:${esc(b.color)};--i:${i}"><span class="wd-sav">${face(b, 28)}</span><span class="wd-sname ell">${esc(b.name)}${capTag}</span>${split2 ? `<span class="wd-two">${split2}</span>` : ""}${bars}<span class="wd-samt mono">${amount}</span></div>`;
      }).join("") + voiceRow, true));
    } else if (voiceRow) {
      out.push(part("bot", esc(MB.t("Voice")), esc(MB.t("all Bots")), voiceRow, true));
    }
    if (rooms.length) {
      const max = Math.max(...rooms.map((x) => x.usd));
      out.push(part("sprint", "By Sprint", "since it started", rooms.map((x, i) => {
        const open = MB.rooms?.list?.().some((r) => r.id === x.roomId);
        const inner = `<span class="wd-sname ell clamp2" translate="no" title="${esc(x.name)}">${esc(x.name)}</span>${bar(x.usd, max)}<span class="wd-samt mono">${money(x.usd) || "$0.00"}</span>`;
        return open ? `<button type="button" class="wd-srow link" style="--i:${i}" data-room="${esc(x.roomId)}">${inner}</button>` : `<div class="wd-srow" style="--i:${i}">${inner}</div>`;
      }).join(""), false));
    }
    return out.length ? `<div class="wd-splits">${out.join("")}</div>` : "";
  }


  // ======================================================================== Daily spend per Bot (closed by default)
  // The last 14 days, one stacked bar per day. Solid = paid, hatched = on a plan. Built from the finished tasks (each carries its Bot, its cost and whether a plan covered it).
  const D = { loaded: false, loading: false, days: [], table: false, error: false };
  const DAILY_ORDER = ["Anchor", "Do-it-all", "Scout", "Muse", "Relay", "Pip"];
  const ssGet = (k) => { try { return sessionStorage.getItem(k) === "1"; } catch { return false; } };
  const dailyOpen = () => ssGet("costs.daily.open");
  D.table = ssGet("costs.daily.table");
  async function loadDaily() {
    if (D.loading) return;
    D.loading = true;
    try {
      const ids = []; for (let k = 13; k >= 0; k--) ids.push(dayId(Date.now() - k * 86400000));
      const first = ids[0], by = new Map(ids.map((id) => [id, new Map()]));
      let before = null;
      // A Bot on a plan is a flat fee: its work counts as plan use (hatched), whatever size the run is priced at.
      let billing = U.lim?.bots; if (!billing) { try { billing = (await MB.api("GET", "/api/limits")).bots || {}; } catch { billing = {}; } }
      for (let page = 0; page < 6; page++) {
        const q = new URLSearchParams({ limit: "200", offset: String(MB.work.tzMinutes()) });
        if (before) q.set("before", before);
        const r = await MB.api("GET", `/api/tasks?${q}`);
        const items = r.items || [];
        for (const it of items) {
          if (it.status === "running" || !it.botId || !(it.costUsd > 0)) continue;
          const day = by.get(dayId(when(it)));
          if (!day) continue;
          const row = day.get(it.botId) || { paid: 0, plan: 0 };
          if (it.plan || billing[it.botId] === "subscription") row.plan += it.costUsd; else row.paid += it.costUsd;
          day.set(it.botId, row);
        }
        const last = items[items.length - 1];
        if (!r.more || !last || dayId(when(last)) < first) break;
        before = last.id;
      }
      D.days = ids.map((id) => ({ id, bots: by.get(id) }));
      D.error = false;
    } catch { D.error = true; }
    D.loaded = true; D.loading = false;
    painted = ""; paint();
  }
  const dayShort = (id) => { const [y, m, d] = id.split("-").map(Number); return new Date(y, m - 1, d).toLocaleDateString((window.MBI18N && MBI18N.lang === "es") ? "es-MX" : "en-GB", { day: "numeric", month: "short" }); };
  const dayNum = (id) => String(+id.slice(8));
  function dailyBots() {
    const seen = new Set();
    for (const d of D.days) for (const [id] of d.bots) seen.add(id);
    const list = [...seen].map((id) => MB.bot(id)).filter(Boolean);
    const rank = (b) => { const i = DAILY_ORDER.indexOf(b.name); return i < 0 ? DAILY_ORDER.length : i; };
    return list.sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
  }
  const dTotal = (d, id) => { const r = d.bots.get(id); return r ? r.paid + r.plan : 0; };
  const dDay = (d) => [...d.bots.values()].reduce((n, r) => n + r.paid + r.plan, 0);
  function dailyBody() {
    if (!D.loaded) return `<p class="wd-note">${D.loading ? "Loading" : ""}</p>`;
    if (D.error) return `<p class="wd-note bad">Couldn't load the daily spend. Close this row and open it again.</p>`;
    const bots = dailyBots(), days = D.days;
    if (!bots.length) return `<p class="wd-note">No spend in the last 14 days.</p>`;
    const paid = days.reduce((n, d) => n + [...d.bots.values()].reduce((m, r) => m + r.paid, 0), 0);
    const plan = days.reduce((n, d) => n + [...d.bots.values()].reduce((m, r) => m + r.plan, 0), 0);
    const top = days.reduce((a, d) => (dDay(d) > dDay(a) ? d : a), days[0]), max = Math.max(dDay(top), 0.01);
    const words = `Last 14 days: ${money(paid) || "$0.00"} paid, about ${money(plan) || "$0.00"} on plans. Highest day: ${dayShort(top.id)}, ${money(dDay(top)) || "$0.00"}.`;
    const amt = (r) => (r.plan > 0 && r.paid > 0 ? `${money(r.paid)} + ${approx(r.plan)}` : r.plan > 0 ? approx(r.plan) : money(r.paid));
    const legend = `<div class="dleg"><span><i class="dsw"></i>Paid</span><span><i class="dsw hat"></i>On a plan</span></div>`;
    const who = `<div class="dbots">${bots.map((b) => `<span>${face(b, 16)}${esc(b.name)}</span>`).join("")}</div>`;
    const toggle = `<button type="button" class="mb-btn ghost sm dtog" data-act="daily-table" aria-pressed="${D.table}">${D.table ? "Show as chart" : "Show as table"}</button>`;
    if (D.table) {
      const head = `<tr><th scope="col">Date</th>${bots.map((b) => `<th scope="col"><span>${face(b, 16)}${esc(b.name)}</span></th>`).join("")}<th scope="col">Total</th></tr>`;
      const rows = days.slice().reverse().map((d) => `<tr><td>${esc(dayShort(d.id))}</td>${bots.map((b) => { const r = d.bots.get(b.id); return `<td class="${r ? "" : "z"}">${r ? esc(amt(r)) : "-"}</td>`; }).join("")}<td>${esc(dDay(d) > 0 ? money(dDay(d)) : "-")}</td></tr>`).join("");
      return `<div class="dwrap">${toggle}<div class="dtab"><table><caption class="rm-sr">${esc(words)}</caption><thead>${head}</thead><tbody>${rows}</tbody></table></div></div>`;
    }
    const cols = days.map((d, i) => {
      const segs = bots.map((b) => {
        const r = d.bots.get(b.id);
        if (!r) return "";
        const one = (v, cls) => (v > 0 ? `<i class="dseg ${cls}" style="flex-grow:${v.toFixed(4)};--c:${esc(b.color)}"></i>` : "");
        return one(r.paid, "") + one(r.plan, "pl");
      }).join("");
      return `<div class="dcol" data-i="${i}" tabindex="0" aria-label="${esc(`${dayShort(d.id)}: ${money(dDay(d)) || "$0.00"}`)}"><span class="dbar" style="height:${(dDay(d) / max * 100).toFixed(2)}%">${segs}</span></div>`;
    }).join("");
    const xs = [0, 3, 6, 9, 13].map((i) => `<span class="${i === 0 ? "f" : i === 13 ? "l" : ""}" style="${i === 0 ? "left:0" : i === 13 ? "right:0" : `left:${((i + 0.5) / 14 * 100).toFixed(2)}%`}">${esc(i === 0 || i === 13 ? dayShort(days[i].id) : dayNum(days[i].id))}</span>`).join("");
    return `<div class="dwrap">${legend}<div class="dplot" role="img" aria-label="${esc(words)}"><span class="dguide" aria-hidden="true"><span class="dgl">${esc(money(max) || "$0")}</span></span>${cols}</div><div class="dx" aria-hidden="true">${xs}</div>${who}${toggle}</div>`;
  }
  function dailyHtml() {
    return `<details class="more daily" ${dailyOpen() ? "open" : ""}><summary>${I.right}<span>Check daily spend per Bot</span></summary><div class="more-b">${dailyBody()}</div></details>`;
  }
  // The tooltip: the existing menu surface, the date, one row per Bot (face, name, amount), a rule and the total.
  function dailyTip(e, tap) {
    const host = state.el?.querySelector(".dwrap");
    state.el?.querySelectorAll(".dtip").forEach((x) => x.remove());
    state.el?.querySelectorAll(".dcol.is-h").forEach((x) => x.classList.remove("is-h"));
    const col = e && e.target.closest?.(".dcol");
    if (!col || !host || !D.loaded) return;
    const d = D.days[+col.dataset.i], bots = dailyBots().filter((b) => d.bots.get(b.id));
    if (!d) return;
    col.classList.add("is-h");
    const row = (b, r) => `<div class="tr">${face(b, 16)}<span>${esc(b.name)}</span><span class="am mono">${esc(r.plan > 0 && r.paid > 0 ? `${money(r.paid)} + ${approx(r.plan)}` : r.plan > 0 ? approx(r.plan) : money(r.paid))}</span></div>`;
    const tip = document.createElement("div");
    tip.className = "mb-menu dtip"; tip.setAttribute("role", "status");
    tip.innerHTML = `<div class="mh">${esc(dayShort(d.id))}</div>${bots.map((b) => row(b, d.bots.get(b.id))).join("") || `<div class="tr"><span>No spend</span></div>`}<i class="rm-rule"></i><div class="tr tt"><span>Total</span><span class="am mono">${esc(money(dDay(d)) || "$0.00")}</span></div>`;
    host.appendChild(tip);
    const hb = host.getBoundingClientRect(), cb = col.getBoundingClientRect();
    const left = Math.min(Math.max(0, cb.left - hb.left + cb.width / 2 - tip.offsetWidth / 2), hb.width - tip.offsetWidth);
    tip.style.left = `${left}px`; tip.style.top = `${Math.max(0, cb.top - hb.top - tip.offsetHeight - 8)}px`;
  }

  function filters() {
    const bots = MB.bots().filter((b) => !b.hidden);
    const botSelect = `<select class="mb-input act-botsel" data-botsel aria-label="Filter by Bot"><option value="">All Bots</option>${
      bots.map((b) => `<option value="${esc(b.id)}" ${W.bot === b.id ? "selected" : ""}>${esc(b.name)}</option>`).join("")}</select>`;
    const rooms = (MB.rooms?.list?.() || []).filter((r) => r.status !== "done");
    const roomSelect = rooms.length || W.room
      ? `<select class="mb-input act-botsel" data-roomsel aria-label="Filter by Sprint"><option value="">All Sprints</option>${rooms.map((r) => `<option translate="no" value="${esc(r.id)}" ${W.room === r.id ? "selected" : ""}>${esc(r.name)}</option>`).join("")}</select>` : "";
    return `<div class="mb-toolbar act-toolbar wd-tools">${botSelect}${roomSelect}<button type="button" class="wd-toggle ${W.failed ? "on" : ""}" data-act="failed" aria-pressed="${W.failed}">${W.failed ? I.x : ""}Failed only</button></div>`;
  }
  const searchBox = () => `<div class="cs-search"><span class="cs-sicon">${I.search}</span><input type="search" class="mb-input" data-q value="${esc(W.q)}" placeholder="Search tasks, Bots or Sprints" aria-label="Search all activity" autocomplete="off" enterkeyhint="search"></div>`;

  // The reading of a step (the same tidy wording as before): `Started: !tool Bash {...}` becomes a short plain line.
  function toolLine(text) {
    const m = /^(.*?)!tool\s+(\S+)\s*([\s\S]*)$/.exec(text || "");
    if (m) {
      const lead = /^Started:\s*$/.test(m[1].trim()) ? "" : m[1];
      const cmd = /"command"\s*:\s*"((?:[^"\\]|\\.)*)/.exec(m[3]);
      if (cmd) {
        let c = cmd[1];
        try { c = JSON.parse(`"${c}"`); } catch { c = c.replace(/\\n/g, " ").replace(/\\(.)/g, "$1"); }
        return { label: `${lead}Ran a command: `, mono: c.replace(/\s+/g, " ").trim() };
      }
      return { label: `${lead}${MB.toolWords(m[2])}`, mono: "" };
    }
    const j = /^(.*?)\s*(\{\s*"[\s\S]*)$/.exec(text || "");
    if (j) return { label: j[1] ? `${j[1].replace(/:$/, "")}: ` : "", mono: j[2].replace(/\s+/g, " ") };
    return null;
  }

  function stepsHtml(it) {
    const s = W.steps[String(it.id)];
    if (!s || s.state === "loading") return `<div class="wd-note">Loading the steps</div>`;
    if (s.state === "error") return `<div class="wd-note bad">Couldn't load the steps. <button type="button" class="rm-link" data-retry="${it.id}">Try again</button></div>`;
    if (!s.items.length) return `<div class="wd-note">No steps were recorded for this one.</div>`;
    return s.items.map((st) => {
      const tl = toolLine(st.text);
      const body = tl ? `${esc(tl.label)}${tl.mono ? `<span class="mono">${esc(tl.mono)}</span>` : ""}` : esc(st.text);
      return `<div class="wd-step"><span class="wd-stime mono">${clock(st.at)}</span><span class="wd-stxt ell" title="${esc(st.text)}">${body}</span></div>`;
    }).join("");
  }

  function sourceHtml(it) {
    if (it.source === "routine") return `<span>Routine</span>`;
    if (it.source === "bot") return `<span>From another Bot</span>`;
    if (it.source === "huddle") return `<span>Huddle</span>`;
    if (it.source === "group") return `<span>Group chat</span>`;
    if (it.source === "room" && it.room) {
      const room = MB.rooms?.byName?.(it.room);
      return room ? `<button type="button" class="wd-chip" data-room="${esc(room.id)}" title="Open the Sprint"><span class="t">${esc(it.room)}</span></button>` : `<span class="wd-chip plain"><span class="t">${esc(it.room)}</span></span>`;
    }
    return "";
  }

  function taskRow(it) {
    const b = it.botId ? MB.bot(it.botId) : null;
    const key = String(it.id), open = W.open.has(key);
    const title = MB.work.title(it);
    const failed = it.status === "failed", stopped = it.status === "stopped", running = it.status === "running", folded = !!it.nothing;
    const avatar = running && b
      ? `<span class="wd-av working" style="--c:${esc(b.color)}">${face(b, 24)}<i class="live-dot" style="--c:${esc(b.color)}"></i></span>`
      : `<span class="wd-av">${face(b, 24)}</span>`;
    // The row is the face, the task and (if it failed) the failure. Time, duration, source and cost are behind the row's own arrow.
    const parts = [];
    if (failed) parts.push(`<span class="bad">${esc(it.error || "It stopped")}</span>`);
    else if (running) parts.push(`<span>Working now</span>`);
    else if (stopped) parts.push(`<span>Stopped</span>`); // calm: the owner or the budget ended it, it did not fail
    const cost = running ? "" : costWord(it);
    const more = [clock(it.startedAt), !failed && !running && !stopped && !folded && it.ms != null ? duration(it.ms) : "", cost].filter(Boolean).map((x) => `<span class="mono">${esc(x)}</span>`);
    const src = sourceHtml(it);
    if (src) more.splice(1, 0, src);
    const tag = `${avatar}
      <span class="wd-main"><span class="wd-title ${failed ? "failed" : ""} ell">${failed ? `<span class="wd-mark" aria-label="Failed">${I.x}</span>` : ""}${MB.u(title)}</span>${parts.length ? `<span class="wd-src">${parts.join('<span class="dot" aria-hidden="true">·</span>')}</span>` : ""}</span>
      <span class="wd-chev ${folded ? "ghost" : ""}">${I.chev}</span>`;
    if (folded) return `<div class="wd-item"><div class="wd-row static">${tag}</div></div>`;
    return `<div class="wd-item ${open ? "open" : ""}" data-key="${key}">
      <div class="wd-row ${running ? "running" : ""}"><button type="button" class="wd-hit" data-toggle="${key}" aria-expanded="${open}" aria-label="${esc(MB.t(open ? "Hide the rest: {0}" : "Show the rest: {0}", MB.lang === "es" ? String(title).split("\n")[0] : title))}"></button>${tag}</div>
      ${open ? `<div class="wd-steps"><div class="wd-detail">${more.join('<span class="dot" aria-hidden="true">·</span>')}</div>${stepsHtml(it)}</div>` : ""}</div>`;
  }

  function taskList() {
    if (W.error && !W.items.length) {
      return empty("Couldn't load the finished work", "Check your connection, then try again.", `<button class="mb-btn primary" data-act="retry">Try again</button>`);
    }
    if (!W.items.length) {
      if (W.loading || !W.loaded) return `<div class="d-card wd-card cs-skrows" aria-busy="true">${[0, 1, 2, 3].map(() => `<div class="cs-skrow">${sk("sk-av")}<span class="cs-skmain">${sk("sk-line")}${sk("sk-line short")}</span>${sk("sk-cost")}</div>`).join("")}</div>`;
      return W.bot || W.room || W.failed || W.q.trim()
        ? empty("Nothing matches", W.q.trim() ? "No finished work fits this search." : "No finished work fits these filters.", `<button class="mb-btn primary" data-act="clear">Show everything</button>`)
        : empty("No finished work yet", "Once a Bot finishes a task, it shows up here with what it cost.", `<button class="mb-btn primary" data-act="chat">Open a chat</button>`);
    }
    // Days, newest first. A day's total is the server's, over all of the day's tasks (not only the rows loaded); the sum of the
    // rows is only the fallback when the server did not send that day.
    const days = [], server = new Map((W.days || []).map((x) => [x.day, x.usd]));
    for (const it of W.items) {
      const id = dayId(when(it));
      let d = days[days.length - 1];
      if (!d || d.id !== id) { d = { id, label: dayLabel(when(it)), items: [], usd: 0, sum: 0 }; days.push(d); }
      d.items.push(it); d.sum += it.costUsd || 0;
      d.usd = server.has(id) ? server.get(id) : d.sum;
    }
    const today = dayId(Date.now());
    const plural = (n, w) => `${n} ${w}${n === 1 ? "" : "s"}`;
    let html = days.map((d) => {
      const tot = d.usd > 0 && !W.q.trim() ? money(d.usd) : "";
      if (d.id === today) return `<section class="wd-day"><div class="wd-dayhead"><h3>${esc(d.label)}</h3><span class="wd-daytot mono">${tot}</span></div>
        <div class="d-card wd-card">${d.items.map(taskRow).join("")}</div></section>`;
      // Each earlier day is a closed row: "Yesterday · 4 tasks · $2.14".
      return `<details class="more wd-dayfold" data-day="${esc(d.id)}" ${W.dayOpen.has(d.id) || W.q.trim() ? "open" : ""}><summary>${I.right}<span>${esc([d.label, plural(d.items.length, "task"), tot].filter(Boolean).join(" · "))}</span></summary>
        <div class="more-b"><div class="d-card wd-card">${d.items.map(taskRow).join("")}</div></div></details>`;
    }).join("");
    if (W.more) html += `<div class="act-more"><button class="mb-btn" data-act="older" ${W.loading ? "disabled" : ""}>${W.loading ? "Loading" : "Load more"}</button></div>`;
    if (W.error) html += `<div class="act-err">${esc(W.error)}</div>`;
    return html;
  }

  // The last few tasks, as quiet one-line rows. They do not open; "See all activity" is the way to the whole list.
  function teaserRow(it) {
    const b = it.botId ? MB.bot(it.botId) : null;
    const failed = it.status === "failed", running = it.status === "running";
    const sub = [`${dayLabel(when(it))} ${clock(it.startedAt)}`, b ? b.name : "", running ? "Working now" : failed ? "Stopped" : it.status === "stopped" ? "Stopped" : it.ms != null ? duration(it.ms) : ""].filter(Boolean);
    return `<div class="cs-trow"><span class="wd-av">${face(b, 24)}</span><span class="cs-tmain"><span class="cs-ttitle ${failed ? "failed" : ""}">${MB.u(MB.work.title(it))}</span><span class="cs-tsub">${sub.map(esc).join(" · ")}</span></span><span class="wd-cost mono">${esc(running ? "" : costWord(it))}</span></div>`;
  }
  function recent() {
    const rows = Tz.items == null
      ? `<div class="d-card wd-card cs-skrows" aria-busy="true">${[0, 1, 2].map(() => `<div class="cs-skrow">${sk("sk-av")}<span class="cs-skmain">${sk("sk-line")}${sk("sk-line short")}</span>${sk("sk-cost")}</div>`).join("")}</div>`
      : Tz.items.length ? `<div class="d-card wd-card">${Tz.items.map(teaserRow).join("")}</div>` : `<p class="wd-note cs-none">No finished work yet. Once a Bot finishes a task, it shows up here with what it cost.</p>`;
    return `<section class="cs-recent" aria-label="Latest tasks"><div class="wd-sh"><h2>Latest tasks</h2></div>${rows}
      <div class="cs-all"><button type="button" class="mb-btn" data-act="all">See all activity</button></div></section>`;
  }

  // One line per plan sign-in, always shown (a plan has no price per call, so no dollars): the Bots on it, this month's tasks and tokens, and the meter reading when
  // the plan reports one. Added a plan, you get a line; a plan that reported nothing says so.
  function plansHtml() {
    const plans = U.plans || [];
    if (!plans.length) return "";
    const tok = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${(n / 1e3).toFixed(1)}k` : String(n));
    const rows = plans.map((p, i) => {
      const acct = (U.lim?.accounts || []).find((a) => a.harness === p.harness && a.billing === "subscription");
      const ws = (acct?.windows || []).filter((w) => typeof w.used === "number");
      const week = ws.find((w) => w.key === "seven_day") || ws[ws.length - 1];
      const meter = week ? `${Math.round(week.used * 100)}% of ${week.key === "seven_day" ? "this week" : String(week.label || "this window").toLowerCase()} used` : "Plan limit not reported";
      const month = p.tasks ? `${p.tasks} task${p.tasks === 1 ? "" : "s"} · ${tok(p.inputTokens + p.outputTokens)} tokens this month` : "No runs yet this month";
      const bots = p.bots.length ? `Used by ${p.bots.join(", ")}` : "No Bot uses it now";
      return `<div class="wd-srow wd-prow" style="--i:${i}"><span class="wd-sname"><b>${esc(PLAN[p.harness] || p.label)}</b><small class="wd-dim clamp2">${esc(bots)}</small></span><span class="wd-samt wd-pmeta">${esc(month)}<small class="wd-dim">${esc(meter)}</small></span></div>`;
    }).join("");
    return `<div class="wd-splits"><section class="wd-split"><div class="wd-sh"><h2>Plans</h2><span class="wd-sub">usage, not dollars</span></div>${rows}</section></div>`;
  }

  function tasksPage() {
    return `${figures()}${spendRow()}${plansHtml()}${splits()}${dailyHtml()}
      <div class="wd-foot cs-foot"><span class="wd-note">≈ marks an estimate. Plans are a flat fee.</span><button type="button" class="wd-other cs-check" data-act="all">Check activity${I.arrow}</button></div>`;
  }

  // Every finished task, by day, with a real search and the Bot / Sprint filters. Back returns to Costs.
  function allPage() {
    return `${W.standalone ? "" : `<div class="wd-back"><button type="button" class="wd-other" data-act="tasks">${I.back}Costs</button><span class="wd-sub">All activity</span></div>`}<div class="act-find">${searchBox()}${filters()}</div>${byJobHtml()}<div class="wd-list"${W.loading && !W.items.length ? "" : W.loading ? ' aria-busy="true"' : ""}>${taskList()}</div>${W.standalone ? `<div class="wd-foot"><button type="button" class="wd-other" data-act="feed">Show other changes</button></div>` : ""}`;
  }

  // ======================================================================== Other changes (the old feed, unchanged)
  function matches(e) {
    if (state.bot && e.botId !== state.bot) return false;
    const g = KIND_GROUPS.find((x) => x.id === state.group);
    return !g?.kinds || g.kinds.split(",").includes(e.kind);
  }

  async function load(more) {
    if (state.loading) return;
    state.loading = true; state.error = "";
    if (more) paint();
    try {
      const g = KIND_GROUPS.find((x) => x.id === state.group);
      const q = new URLSearchParams({ limit: "50" });
      if (state.bot) q.set("bot", state.bot);
      if (g?.kinds) q.set("kind", g.kinds);
      if (more && state.items.length) q.set("before", state.items[state.items.length - 1].id);
      const r = await MB.api("GET", `/api/activity?${q}`);
      state.items = more ? state.items.concat(r.items) : r.items;
      state.more = r.more;
    } catch (err) {
      state.error = "Couldn't load the timeline. Try again.";
    }
    state.loading = false;
    paint();
  }

  function filtersOld() {
    const bots = MB.bots().filter((b) => !b.hidden);
    const seg = (on) => (on ? 'class="on" aria-pressed="true"' : 'aria-pressed="false"');
    const botSelect = `<select class="mb-input act-botsel" data-botsel aria-label="Filter by Bot"><option value="">All Bots</option>${
      bots.map((b) => `<option value="${esc(b.id)}" ${state.bot === b.id ? "selected" : ""}>${esc(b.name)}</option>`).join("")}</select>`;
    const kindChips = KIND_GROUPS.map((g) => `<button ${seg(state.group === g.id)} data-group="${g.id}">${esc(g.label)}</button>`);
    return `<div class="mb-toolbar act-toolbar">${botSelect}
      <div class="mb-seg act-seg" role="group" aria-label="Filter by kind">${kindChips.join("")}</div></div>`;
  }

  // The sentence and a quiet chip for the right edge, only when the chip adds something.
  function chipFor(it) {
    const cost = /^(.*?) · (\$[\d.,]+)$/.exec(it.text || "");
    if (cost) return { text: cost[1], chip: `<span class="mb-chip mono act-chip" title="What this cost">${esc(cost[2])}</span>` };
    const by = {
      approval_asked: ["Asked you", ""], denied: ["Denied", "bad"], blocked: ["Blocked", "bad"], task_failed: ["Failed", "bad"], task_stopped: ["Stopped", ""],
      routine_ran: ["Routine", ""], file: ["File", ""],
    }[it.kind];
    if (by) return { text: it.text, chip: `<span class="mb-chip act-chip ${by[1]}">${by[0]}</span>` };
    if (it.rule) return { text: it.text, chip: `<span class="mb-chip act-chip" title="Rule that applied">${esc(MB.ruleLabel(it.rule))}</span>` };
    return { text: it.text, chip: "" };
  }

  function row(it) {
    const b = it.botId ? MB.bot(it.botId) : null;
    const av = face(b, 20);
    const name = b ? `<b>${esc(b.name)}</b> ` : "";
    const { text, chip } = chipFor(it);
    const tl = toolLine(text);
    const tag = b ? "button" : "div";
    const body = tl
      ? `<span class="act-text tool ell" title="${esc(it.text)}">${name}${esc(tl.label)}${tl.mono ? `<span class="mono">${esc(tl.mono)}</span>` : ""}</span>`
      : `<span class="act-text" title="${esc(it.text)}">${name}${esc(text)}</span>`;
    return `<${tag} class="mb-row act-row kind-${esc(it.kind)} ${b ? "" : "static"}" ${b ? `data-open="${b.id}"` : ""}>
      <span class="act-time">${clock(it.at)}</span><span class="act-av">${av}</span>
      ${body}${chip}</${tag}>`;
  }

  function list() {
    if (state.error && !state.items.length) {
      return empty("Couldn't load the timeline", "Check your connection, then try again.", `<button class="mb-btn primary" data-act="retry-feed">Try again</button>`);
    }
    if (!state.items.length) {
      if (state.loading) return `<div class="mb-empty"><div class="s">Loading</div></div>`;
      const filtered = state.bot || state.group;
      return filtered
        ? empty("Nothing matches", "No activity fits these filters yet.", `<button class="mb-btn primary" data-act="clear-feed">Show everything</button>`)
        : empty("Nothing has happened yet", "Once a Bot gets to work, what it does shows up here.", `<button class="mb-btn primary" data-act="chat">Open a chat</button>`);
    }
    let html = "", last = "";
    for (const it of state.items) {
      const d = dayLabel(it.at);
      if (d !== last) { if (last) html += `</div>`; html += `<div class="eyebrow act-day">${esc(d)}</div><div class="d-card act-feed">`; last = d; }
      html += row(it);
    }
    html += `</div>`;
    if (state.more) html += `<div class="act-more"><button class="mb-btn" data-act="older-feed" ${state.loading ? "disabled" : ""}>${state.loading ? "Loading" : "Load older"}</button></div>`;
    if (state.error) html += `<div class="act-err">${esc(state.error)}</div>`;
    return html;
  }

  function feedPage() {
    return `<div class="wd-back"><button type="button" class="wd-other" data-act="tasks">${I.back}${W.standalone ? "Activity" : "Costs"}</button><span class="wd-sub">Other changes</span></div>${filtersOld()}<div class="act-list">${list()}</div>`;
  }

  // ======================================================================== the page
  function scrollParent(el) {
    for (let n = el; n && n !== document.body; n = n.parentElement) {
      const o = getComputedStyle(n).overflowY;
      if ((o === "auto" || o === "scroll") && n.scrollHeight > n.clientHeight) return n;
    }
    return null;
  }

  // The page body is shared by every page: this page draws into it only while it is the page on screen (a live event after you left must not repaint it).
  const here = () => !!state.el?.isConnected && (MB.state.view === "activity" || (W.standalone && MB.state.view === "settings"));
  let painted = "";
  function paint(force) {
    if (!here()) return;
    // The mockup's entrance (tiles pop in, meter blocks pop, bars grow) plays once: on the first paint that has the figures.
    const enter = !W.entered && !!W.totals && !!S.data;
    if (enter) W.entered = true;
    const html = `<div class="act wd${enter ? " enter" : ""}">${W.mode === "tasks" ? tasksPage() : W.mode === "all" ? allPage() : feedPage()}</div>`;
    const cmp = html.replace(/\bfb\d+\b/g, "fb"); // every face carries its own clip id
    if (cmp === painted && !force) return;
    // Keep the scroll place, the focused control and the sideways scroll of the filter row across a redraw.
    const sp = scrollParent(state.el), top = sp ? sp.scrollTop : 0;
    const fk = state.el.contains(document.activeElement) ? focusKey(document.activeElement) : "";
    const scrolls = [...state.el.querySelectorAll(".act-seg")].map((x) => x.scrollLeft);
    painted = cmp;
    state.el.innerHTML = html;
    state.el.querySelectorAll(".act-seg").forEach((x, i) => { x.scrollLeft = scrolls[i] || 0; });
    if (sp) sp.scrollTop = top;
    mountLimit();
    countUp();
    if (fk) {
      const f = state.el.querySelector(fk);
      f?.focus({ preventScroll: true });
      if (f && fk === "[data-q]") { const n = f.value.length; try { f.setSelectionRange(n, n); } catch {} }
    }
  }
  // The figures count up over 0.8 s, on entering the page only (the first time they hold real numbers).
  function countUp() {
    if (W.counted || !W.totals) return;
    W.counted = true;
    return; // Part K rule 4: numbers never count up while read; they simply appear (the tiles fade in once).
    const els = [...state.el.querySelectorAll(".wd-amt[data-count]")];
    const t0 = performance.now();
    const tick = (now) => {
      const k = Math.min(1, (now - t0) / 800), e = 1 - Math.pow(1 - k, 3);
      for (const el of els) if (el.isConnected) el.textContent = money(+el.dataset.count * e) || "$0.00";
      if (k < 1) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }
  // A selector that finds the same control again after a redraw.
  function focusKey(el) {
    if (el.matches("[data-toggle]")) return `[data-toggle="${el.dataset.toggle}"]`;
    if (el.matches("[data-act]")) return `[data-act="${el.dataset.act}"]`;
    if (el.matches("[data-q]")) return "[data-q]";
    if (el.matches("[data-botsel]")) return "[data-botsel]";
    if (el.matches("[data-roomsel]")) return "[data-roomsel]";
    if (el.matches("[data-group]")) return `[data-group="${el.dataset.group}"]`;
    if (el.matches("[data-room]")) return `[data-room="${el.dataset.room}"]`;
    if (el.matches("[data-job]")) return `[data-job="${el.dataset.job}"]`;
    return "";
  }

  function toTop() { window.scrollTo?.(0, 0); const sp = scrollParent(state.el); if (sp) sp.scrollTop = 0; }

  async function render(el, standalone) {
    state.el = el; painted = ""; W.standalone = !!standalone; W.dayOpen = new Set();
    state.items = []; state.more = false;
    S.open = !!MB._costsLimit; MB._costsLimit = false; S.node = null;
    W.mode = standalone ? "all" : "tasks"; W.q = ""; W.bot = ""; W.room = ""; W.failed = false; S.done = false; U.done = false; Tz.items = null; W.loaded = false; W.items = []; W.days = []; W.steps = {}; W.open = new Set(); W.counted = false; W.entered = false; T.byBot = null;
    paint();
    if (standalone) loadTasks(false);
    else D.loaded = false;
    if (!standalone && dailyOpen()) loadDaily();
    MB.api("GET", "/api/caps").then((c) => { W.caps = c.bots || {}; paint(); }).catch(() => { W.caps = {}; }); // each Bot's own monthly cap, beside its spend
    if (!standalone) { loadTeaser(); loadSpend(); loadToday(); loadLimits(); }
    U.jobs = null; U.jobsFor = "";
    if (W.room) loadJobs();
    let qTimer = null;
    // A page host that was used before (Costs) can still sit above the one that shows now (Settings > Activity): only the current host answers.
    el.oninput = (e) => {
      if (el !== state.el) return;
      const box = e.target.closest("[data-q]");
      if (!box) return;
      W.q = box.value;
      clearTimeout(qTimer);
      qTimer = setTimeout(() => { W.loaded = false; loadTasks(false); }, 300);
    };
    el.onchange = (e) => {
      if (el !== state.el) return;
      const rsel = e.target.closest("[data-roomsel]");
      if (rsel) { W.room = rsel.value; W.loaded = false; loadTasks(false); loadJobs(); return; }
      const sel = e.target.closest("[data-botsel]");
      if (!sel) return;
      if (W.mode === "all") { W.bot = sel.value; W.loaded = false; loadTasks(false); }
      else { state.bot = sel.value; load(false); }
    };
    // A folded day or the daily chart opens and closes without a redraw losing it ("toggle" does not bubble, so it is caught on the way down).
    if (!el._actBound) { el._actBound = true;
    el.addEventListener("toggle", (e) => {
      const d = e.target;
      if (!(d instanceof HTMLDetailsElement)) return;
      if (d.dataset.day) { d.open ? W.dayOpen.add(d.dataset.day) : W.dayOpen.delete(d.dataset.day); return; }
      if (d.dataset.fold) { try { localStorage.setItem("costs.fold." + d.dataset.fold, d.open ? "1" : "0"); } catch {} painted = ""; return; }
      if (d.classList.contains("daily")) { try { sessionStorage.setItem("costs.daily.open", d.open ? "1" : ""); } catch {} if (d.open && !D.loaded) loadDaily(); painted = ""; }
    }, true);
    el.addEventListener("mouseover", (e) => dailyTip(e));
    el.addEventListener("mouseleave", () => dailyTip(null));
    el.addEventListener("focusin", (e) => dailyTip(e));
    el.addEventListener("click", (e) => { if (e.target.closest(".dcol")) dailyTip(e, true); else if (!e.target.closest(".dtip")) dailyTip(null); });
    }
    el.onclick = (e) => {
      if (el !== state.el) return;
      const t = e.target;
      const room = t.closest("[data-room]"), toggle = t.closest("[data-toggle]"), act = t.closest("[data-act]");
      const retry = t.closest("[data-retry]"), grp = t.closest("[data-group]"), open = t.closest("[data-open]"), job = t.closest("[data-job]");
      if (job) return void MB.jobs?.open?.(+job.dataset.job);
      if (room) return void MB.rooms?.open?.(room.dataset.room);
      if (toggle) {
        const k = toggle.dataset.toggle, it = W.items.find((x) => String(x.id) === k);
        if (W.open.has(k)) W.open.delete(k);
        else { W.open.add(k); if (it && !W.steps[k]) loadSteps(it); }
        return paint();
      }
      if (retry) { const it = W.items.find((x) => String(x.id) === retry.dataset.retry); if (it) loadSteps(it); return; }
      if (grp) { state.group = grp.dataset.group; return void load(false); }
      if (open) return void MB.openBot(open.dataset.open);
      const a = act?.dataset.act;
      if (a === "older") loadTasks(true);
      else if (a === "retry") { W.items = []; W.loaded = false; loadTasks(false); }
      else if (a === "all") MB.openSettings("activity");
      else if (a === "daily-table") { D.table = !D.table; try { sessionStorage.setItem("costs.daily.table", D.table ? "1" : ""); } catch {} paint(true); }
      else if (a === "clear") { W.q = ""; W.bot = ""; W.room = ""; W.failed = false; W.loaded = false; loadTasks(false); loadJobs(); }
      else if (a === "failed") { W.failed = !W.failed; W.loaded = false; paint(); loadTasks(false); }
      else if (a === "feed") { W.mode = "feed"; paint(); if (!state.items.length) load(false); toTop(); }
      else if (a === "tasks") { W.mode = W.standalone ? "all" : "tasks"; paint(); loadTeaser(); toTop(); }
      else if (a === "older-feed") load(true);
      else if (a === "retry-feed") load(false);
      else if (a === "clear-feed") { state.bot = ""; state.group = ""; load(false); }
      else if (a === "chat") { const b = MB.bots()[0]; if (b) MB.openBot(b.id); }
      else if (a === "limit") { S.open = !S.open; if (!S.open) S.node = null; paint(true); }
    };
  }

  MB.on("activity", (e) => {
    if (!here()) return;
    if (W.mode === "tasks" || W.mode === "all") {
      // Only a task starting, finishing or failing changes the list. Steps do not (each refresh reads a lot).
      if (e.kind !== "task_started" && e.kind !== "task_done" && e.kind !== "task_failed" && e.kind !== "task_stopped") return;
      clearTimeout(liveTimer);
      liveTimer = setTimeout(() => { if (W.mode === "all") refreshTasks(); else loadTeaser(); loadToday(); if (e.kind === "task_done" || e.kind === "task_failed" || e.kind === "task_stopped") loadSpend(); }, 900);
      return;
    }
    if (!matches(e) || state.items.some((x) => x.id === e.id)) return;
    state.items.unshift({ id: e.id, botId: e.botId, kind: e.kind, text: e.text, rule: e.rule, ref: e.ref, at: e.at || Date.now() });
    write(KEY, String(Date.now()));
    paint();
  });
  MB.on("bot", () => { if (here()) paint(); });
  MB.on("limits", () => { if (here()) loadLimits(); });
  let jobTimer;
  MB.on("job", () => { if (!here() || !W.room) return; clearTimeout(jobTimer); jobTimer = setTimeout(loadJobs, 800); });
  MB.on("room", () => { if (here()) paint(); });
  document.addEventListener("visibilitychange", () => { if (document.hidden && here()) write(KEY, String(Date.now())); });

  const icon = `<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8"/><path d="M14.6 9.6c-.5-.9-1.4-1.4-2.6-1.4-1.5 0-2.6.8-2.6 1.9 0 2.6 5.4 1.2 5.4 3.9 0 1.1-1.2 1.9-2.8 1.9-1.2 0-2.2-.5-2.7-1.4M12 6.7v1.5M12 15.9v1.4"/></svg>`;
  MB.view({ id: "activity", title: "Costs", order: 20, nav: true, icon, render: (el) => render(el, false) });
  // Activity is a page inside Settings (search, filters, day groups); Costs and Today link to it.
  MB.settingsTab({ id: "activity", title: "Activity", order: 10, page: "activity", words: "activity history finished tasks search failed days log", render: (host) => render(host, true) });
})();
