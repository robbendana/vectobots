// MegaBots feature: Spending page in Settings. This month against the limit, the limit, and what each Bot spent.
(() => {
  const { esc } = MB;
  let el = null, data = null, error = "", timer = null, caps = {}, lims = [];

  const money = (x) => (x > 0 && x < 0.01 ? "under $0.01" : `$${x.toFixed(2)}`);
  const whole = (x) => (Number.isInteger(x) ? `$${x}` : money(x));
  const tokens = (n) => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${(n / 1e3).toFixed(1)}k` : String(n));
  const monthName = (m) => { const [y, mo] = m.split("-").map(Number); return new Date(y, mo - 1, 1).toLocaleDateString((window.MBI18N ? MBI18N.locale : "en-US"), { month: "long", year: "numeric" }); };
    const url = () => `/api/usage?offset=${MB.work.tzMinutes()}`;

  async function load() {
    try {
      data = await MB.api("GET", url());
      try { data.planCheck = (await MB.api("GET", "/api/settings")).plan_check !== "off"; } catch { /* on by default */ }
      error = "";
      // Each Bot's own monthly cap (set in About this Bot), when the caps module is there.
      try { caps = (await MB.api("GET", "/api/caps")).bots || {}; } catch { caps = {}; }
      await loadLimits();
    } catch { error = "Couldn't load spending. Try again."; }
    paint();
  }

  // Every limit in the app, one list (server: /api/all-limits). Each has a number and an on/off switch.
  async function loadLimits() {
    try { lims = (await MB.api("GET", "/api/all-limits")).items || []; } catch { lims = []; }
  }
  const LIM_LABEL = { "app/app": "API spending, all Bots", "voice/day": "Live voice", "voicemin/call": "Length of a call", "media/day": "Pictures, music and video", "dream/night": "Overnight thinking", "spinup/day": "Bots starting sprints and chats alone" };
  const LIM_SECTION = { all: "Everything", bots: "Each Bot", chats: "Group chats", sprints: "Sprints", code: "Max mode in VectoCode" };
  const MODE_WORD = (l, m) => (m === "none" ? "No limit" : m === "month" ? "Per month" : l.kind === "voicemin" ? "Each call" : l.kind === "max" ? "Per run" : "Total");
  const BELL = '<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9a6 6 0 0 1 12 0c0 6 2 7 2 7H4s2-1 2-7"/><path d="M10 19a2 2 0 0 0 4 0"/></svg>';
  const limName = (l) => (LIM_LABEL[`${l.kind}/${l.id}`] ? MB.t(LIM_LABEL[`${l.kind}/${l.id}`]) : l.label);
  const limMoney = (l, v) => (l.unit === "min" ? `${Math.round(v)} ${MB.t("min")}` : whole(v));
  function limRow(l) {
    const key = `${l.kind}|${l.id}`, id = "lim-" + key.replace(/[^a-z0-9]/gi, "_"), on = l.mode !== "none";
    const when = l.mode === "month" ? MB.t("this month") : MB.t("in total");
    let sub;
    if (l.unit === "min") sub = on ? MB.t("Calls end after {0}", limMoney(l, l.amount)) : MB.t("No limit. A call runs until you hang up, up to about 19 hours.");
    else if (!on) sub = l.spent > 0 ? MB.t("No limit. {0} used this month", l.spent < 0.01 ? MB.t("Under $0.01") : money(l.spent)) : MB.t("No limit");
    else sub = MB.t("{0} of {1} {2}", l.spent < 0.01 && l.spent > 0 ? MB.t("Under $0.01") : money(l.spent || 0), limMoney(l, l.amount), when);
    const opts = l.modes.map((m) => `<option value="${m}"${m === l.mode ? " selected" : ""}>${esc(MB.t(MODE_WORD(l, m)))}</option>`).join("");
    const amt = on ? `<span class="lim-field">${l.unit === "min" ? "" : '<span class="lim-unit">$</span>'}<input id="${id}" class="lim-num" type="number" inputmode="decimal" min="0" step="any" value="${esc(String(l.amount ?? ""))}" data-lim="${esc(key)}" aria-label="${esc(limName(l))}">${l.unit === "min" ? `<span class="lim-unit">${esc(MB.t("min"))}</span>` : ""}</span>` : "";
    const bell = on && l.unit !== "min" ? `<button type="button" class="icon-btn lim-bell${l.notice ? " on" : ""}" aria-pressed="${l.notice}" aria-label="${esc(MB.t("Notice at 75%"))}: ${esc(limName(l))}" title="${esc(MB.t("Notice at 75%"))}" data-limbell="${esc(key)}">${BELL}</button>` : "";
    return `<div class="mb-row srow lim-row${on ? "" : " off"}"><div class="grow"><div class="s-t">${esc(limName(l))}</div><div class="mb-sub s-data">${esc(sub.charAt(0).toUpperCase() + sub.slice(1))}</div></div>
      <div class="s-acts lim-acts"><select class="lim-mode s-select" data-limmode="${esc(key)}" aria-label="${esc(limName(l))}">${opts}</select>${amt}${bell}</div></div>`;
  }
  // Plans and subscriptions (Claude, ChatGPT, Gemini): usage only, never a limit.
  function planRows() {
    return (data?.plans || []).map((p) => {
      const tok = p.inputTokens + p.outputTokens;
      const month = p.tasks ? MB.t("{0} tasks · {1} tokens this month", p.tasks, tokens(tok)) : MB.t("No runs yet this month");
      return `<div class="mb-row srow lim-row"><div class="grow"><div class="s-t">${esc(p.label)}</div><div class="mb-sub s-data">${esc(month)}</div></div><div class="s-acts"><span class="mb-chip">${esc(MB.t("No limit"))}</span></div></div>`;
    }).join("");
  }
  function limitsHtml() {
    const order = ["all", "bots", "chats", "sprints", "code"];
    const plans = planRows();
    return order.map((sec) => {
      const rows = lims.filter((l) => l.section === sec);
      if (!rows.length) return "";
      return `<div class="lim-sec mb-sub">${esc(MB.t(LIM_SECTION[sec]))}</div>${rows.map(limRow).join("")}`;
    }).join("") + (plans ? `<div class="lim-sec mb-sub">${esc(MB.t("Plans and subscriptions: usage only"))}</div>${plans}` : "");
  }
  async function limChange(key, body) {
    const [kind, id] = key.split("|");
    try {
      await MB.api("PUT", `/api/all-limits/${encodeURIComponent(kind)}/${encodeURIComponent(id)}`, body);
      await load();
    } catch (e) { MB.toast(e?.message || MB.t("Couldn't save the limit. Try again."), { kind: "error" }); await loadLimits(); paint(); }
  }

  const shortDay = (d) => { const [y, m, dd] = d.split("-").map(Number); return new Date(y, m - 1, dd).toLocaleDateString((window.MBI18N ? MBI18N.locale : "en-US"), { day: "numeric", month: "short" }); };

  function sparkline(days) {
    const W = 600, H = 90, pad = 6;
    const max = Math.max(...days.map((d) => d.costUsd), 0.0001);
    const step = (W - pad * 2) / (days.length - 1);
    const pts = days.map((d, i) => [pad + i * step, H - pad - (d.costUsd / max) * (H - pad * 2)]);
    const line = pts.map((p, i) => `${i ? "L" : "M"}${p[0].toFixed(1)} ${p[1].toFixed(1)}`).join(" ");
    const area = `${line} L${pts[pts.length - 1][0].toFixed(1)} ${H - pad} L${pts[0][0].toFixed(1)} ${H - pad} Z`;
    const total = days.reduce((n, d) => n + d.costUsd, 0);
    const dots = pts.map((p, i) => `<rect x="${(p[0] - step / 2).toFixed(1)}" y="0" width="${step.toFixed(1)}" height="${H}" class="usg-hit"><title>${esc(days[i].day)}: ${money(days[i].costUsd)}</title></rect>`).join("");
    return `<svg class="usg-spark" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" role="img" aria-label="Spend per day for the last 30 days, ${money(total)} in total">
      <path d="${area}" class="usg-area"/><path d="${line}" class="usg-line"/>${dots}</svg>
      <div class="usg-spark-labels"><span>${esc(shortDay(days[0].day))}</span><span>Peak day ${money(Math.max(...days.map((d) => d.costUsd)))}</span><span>Today</span></div>`;
  }

  // "· cap $20" or "· paused at its $20 cap": the Bot's own cap, from About this Bot.
  const capWords = (id) => {
    const c = id && caps[id];
    if (!c || c.capUsd == null) return "";
    return c.waiting ? ` · paused at its ${money(c.capUsd)} cap` : ` · cap ${money(c.capUsd)}`;
  };

  function paint() {
    if (!el?.isConnected) return;
    if (!data) {
      el.innerHTML = error
        ? `<div class="mb-empty"><div class="t">Spending didn't load</div><div class="s">${esc(error)}</div><button class="mb-btn primary" data-usg="retry">Try again</button></div>`
        : `<div class="mb-empty"><div class="s">Loading...</div></div>`;
      return;
    }
    const pct = Math.max(0, data.percent || 0);
    const level = pct >= 95 ? "bad" : pct >= 80 ? "warn" : "";
    const used = data.bots.filter((b) => b.tasks > 0);
    const metric = (b) => (b.costUsd > 0 ? b.costUsd : 0);
    const maxCost = Math.max(...used.map(metric), 0);
    const maxTok = Math.max(...used.map((b) => b.inputTokens + b.outputTokens), 0);
    const share = (b) => {
      const v = maxCost > 0 ? metric(b) / maxCost : maxTok > 0 ? (b.inputTokens + b.outputTokens) / maxTok : 0;
      return Math.max(2, Math.round(v * 100));
    };
    const [zy, zm, zd] = MB.zone.day(Date.now()).split("-").map(Number), daysInMonth = new Date(zy, zm, 0).getDate(); // the owner's month
    const pace = data.spentUsd > 0 ? (data.spentUsd / zd) * daysInMonth : 0;
    const rows = used.map((b) => {
      const tok = b.inputTokens + b.outputTokens;
      const cost = b.costUsd > 0 ? money(b.costUsd) : tok > 0 ? "Plan" : "$0.00";
      const bot = b.botId ? MB.bot(b.botId) : null;
      return `<div class="mb-row srow">${bot ? MB.avatarP(bot, 24, { identity: true }) : ""}
        <div class="grow"><div class="s-t">${esc(b.name)}</div><div class="mb-sub s-data">${b.tasks} task${b.tasks === 1 ? "" : "s"} · ${tokens(tok)} tokens${capWords(b.botId)}</div>${b.botId ? `<div class="mb-sub s-data">${MB.costSplit(b.thinkingUsd || 0, b.voiceUsd || 0, { meters: true })}</div>` : ""}</div>
        <span class="s-meter" style="--c:${esc(bot?.color || "var(--text-3)")}"><i style="width:${share(b)}%"></i></span><span class="s-amt">${cost}</span></div>`;
    }).join("");
    // One line per plan sign-in. A plan has no price per call: it shows its runs and tokens this month, and the Bots on it.
    const planRows = (data.plans || []).map((p) => {
      const tok = p.inputTokens + p.outputTokens;
      const bots = p.bots.length ? `Used by ${p.bots.join(", ")}` : "No Bot uses it now";
      const month = p.tasks ? `${p.tasks} task${p.tasks === 1 ? "" : "s"} · ${tokens(tok)} tokens this month` : "No runs yet this month";
      const amt = p.estimateUsd >= 0.01 ? MB.t("~{0} est.", money(p.estimateUsd)) : MB.t("Plan");
      return `<div class="mb-row srow"><div class="grow"><div class="s-t">${esc(p.label)}</div><div class="mb-sub s-data">${esc(month)}</div><div class="mb-sub s-data">${esc(bots)}</div></div><span class="s-amt">${esc(amt)}</span></div>`;
    }).join("");
    const vc = data.voice || { calls: 0 };
    const voiceAll = vc.totalUsd != null ? vc.totalUsd : vc.costUsd;
    const voiceRow = vc.calls || voiceAll > 0 ? `<div class="mb-row srow"><div class="grow"><div class="s-t">${esc(MB.t("Voice, all Bots"))}</div><div class="mb-sub s-data">${vc.calls} call${vc.calls === 1 ? "" : "s"} · ${Math.max(1, Math.round(vc.minutes))} min this month</div></div><span class="s-amt">${money(voiceAll)}</span></div>` : "";
    const line = [pace > data.spentUsd ? `On pace for about ${money(pace)} by the end of the month.` : data.spentUsd > 0 ? "" : "Nothing spent yet this month.",
      data.planTokens ? `${tokens(data.planTokens)} tokens were covered by your plan (no cost reported).` : ""].filter(Boolean).join(" ");
    el.innerHTML = `<div class="d-card usg-box">
        <div class="usg-big"><b class="mono">${money(data.spentUsd)}</b><span>${esc(MB.t("of {0} in {1}", whole(data.limitUsd), monthName(data.month)))}</span><span class="spacer"></span><span class="mono">${pct.toFixed(0)}%</span></div>
        <div class="s-meter wide ${level}" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.min(100, Math.round(pct))}" aria-label="Share of the monthly limit used"><i style="width:${Math.min(100, pct)}%"></i></div>
        ${line ? `<div class="mb-sub usg-pace">${esc(line)}</div>` : ""}
        ${level ? `<div class="usg-warn ${level}">${pct >= 100 ? esc(MB.t("Over the limit.")) + " " + esc(MB.t("Paid AI work is paused. Raise the limit below.")) : (pct >= 95 ? "Almost at the limit." : "Past 80% of the limit.") + " Bots keep working. Raise the limit below or slow down."}</div>` : ""}
      </div>
      <div class="d-card lim-card">
        <div class="mb-card-head">${esc(MB.t("Limits"))}</div>
        ${lims.length ? limitsHtml() : `<div class="mb-row srow"><div class="grow"><div class="s-t">${esc(MB.t("Limits didn't load"))}</div></div></div>`}
        <div class="mb-row srow"><div class="grow"><div class="s-t">Check my Claude plan every 5 minutes</div>${MB.learn("plan-usage")}</div>
          <div class="s-acts"><button type="button" class="switch ${data.planCheck === false ? "" : "on"}" role="switch" aria-checked="${data.planCheck !== false}" aria-label="Check my Claude plan every 5 minutes" data-usg="plancheck"><span></span></button></div></div>
      </div>
      ${planRows ? `<h3 class="mb-section-title">Plans</h3><div class="d-card">${planRows}</div>` : ""}
      ${voiceRow ? `<h3 class="mb-section-title">Voice</h3><div class="d-card">${voiceRow}</div>` : ""}
      <h3 class="mb-section-title">By Bot</h3>
      <div class="d-card">${used.length ? rows : `<div class="mb-row srow"><div class="grow"><div class="s-t">No spending yet this month</div></div></div>`}</div>
      <h3 class="mb-section-title">Last 30 days</h3>
      <div class="d-card usg-chart">${sparkline(data.days)}</div>`;
  }

  // The small Claude plan check (server setting plan_check; on unless "off").
  async function togglePlanCheck(b) {
    const on = b.getAttribute("aria-checked") !== "true";
    b.setAttribute("aria-checked", String(on)); b.classList.toggle("on", on);
    try {
      await MB.api("PUT", "/api/settings", { plan_check: on ? "on" : "off" });
      if (data) data.planCheck = on;
    } catch { b.setAttribute("aria-checked", String(!on)); b.classList.toggle("on", !on); MB.toast("Couldn't save. Try again.", { kind: "error" }); }
  }

  // A live event redraws the page, unless the limit is being typed.
  function later() { clearTimeout(timer); timer = setTimeout(() => el?.isConnected && !el.contains(document.activeElement?.closest?.(".lim-field")) && load(), 800); }
  MB.on("activity", (e) => { if (e.kind === "task_done" || e.kind === "task_failed" || e.kind === "task_stopped") later(); });
  MB.on("settings", later);
  MB.on("limits", later);

  MB.settingsTab({
    id: "usage", title: "Usage", order: 30, page: "spend",
    words: "spending usage limit monthly budget cost money dollars tokens warning",
    async summary() {
      const d = await MB.api("GET", url());
      const pct = d.percent || 0;
      return { text: d.limitUsd > 0 ? `Limit ${whole(d.limitUsd)} ${d.limitMode === "total" ? "in total" : "a month"}, ${money(d.spentUsd)} used${pct >= 80 ? ` (${Math.round(pct)}%)` : ""}` : `No limit, ${money(d.spentUsd)} used this month`, needs: pct >= 80 };
    },
    render(host) {
      el = host; data = null; error = "";
      host.onclick = (e) => {
        const bell = e.target.closest("[data-limbell]");
        if (bell) return limChange(bell.dataset.limbell, { notice: bell.getAttribute("aria-pressed") !== "true" });
        const b = e.target.closest("[data-usg]");
        if (!b) return;
        if (b.dataset.usg === "retry") load();
        else if (b.dataset.usg === "plancheck") togglePlanCheck(b);
      };
      host.onchange = (e) => {
        const sel = e.target.closest?.("[data-limmode]");
        if (sel) return limChange(sel.dataset.limmode, { mode: sel.value });
        const f = e.target.closest?.("[data-lim]");
        if (!f) return;
        const n = Number(f.value);
        if (f.value.trim() === "" || !Number.isFinite(n) || n <= 0) { MB.toast(MB.t("Enter a number above 0."), { kind: "error" }); paint(); return; }
        limChange(f.dataset.lim, { amount: n });
      };
      host.onkeydown = (e) => { if (e.key === "Enter" && e.target.closest?.("[data-lim]")) { e.preventDefault(); e.target.blur(); } };
      paint();
      load();
    },
  });
})();
