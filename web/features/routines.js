// MegaBots feature: routines. Register with the MB registry (see app.js, "MB: feature registry").
// A page for every routine of every Bot: schedule in plain words, next and last run, switch,
// a menu (Edit, Run now, History, Delete), a form, a templates gallery and a history drawer.
(() => {
  const esc = (s) => MB.esc(s ?? "");
  const ICON = '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="8.5"/><path d="M12 7.5V12l3 2"/></svg>';
  const DOTS = '<svg viewBox="0 0 24 24"><circle cx="5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="19" cy="12" r="1.2"/></svg>';
  const CLOSE = '<svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>';
  const DAYS = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

  const S = { el: null, routines: [], loaded: false, error: "", timer: null };

  // Spanish for the schedule words the server writes ("Weekdays at 8:00 AM", "Every 2 hours"). English leaves them as they are.
  // Anything not recognised stays as written. (The Spanish sits in tables named "es": the text checker leaves those alone.)
  const capFirst = (x) => x.charAt(0).toUpperCase() + x.slice(1);
  const ES = () => window.MBI18N && MBI18N.lang === "es";
  const LANG = { es: {
    weekday: ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"], mon: ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"],
    days: { Sundays: "domingos", Mondays: "lunes", Tuesdays: "martes", Wednesdays: "miércoles", Thursdays: "jueves", Fridays: "viernes", Saturdays: "sábados" },
    months: { January: "enero", February: "febrero", March: "marzo", April: "abril", May: "mayo", June: "junio", July: "julio", August: "agosto", September: "septiembre", October: "octubre", November: "noviembre", December: "diciembre" },
    fixed: { minute: "Cada minuto", hour: "Cada hora", everyDay: "Todos los días", weekdays: "De lunes a viernes", weekends: "Sábados y domingos" },
    minutes: (n) => `Cada ${n} minutos`, hourAt: (m) => `Cada hora, en el minuto ${m}`, hours: (n) => `Cada ${n} horas`, hoursAt: (n, m) => `Cada ${n} horas, en el minuto ${m}`,
    when: (diff, weekday, date, tm) => (diff === 0 ? `hoy ${tm}` : diff === 1 ? `mañana ${tm}` : diff > 1 && diff < 7 ? `${weekday} ${tm}` : `${date} ${tm}`), // "hoy 3:30 p.m.", "lunes 8:00 a.m.", "24 nov 8:00 a.m."
    custom: (x) => `Horario personalizado (${x})`, dom: (n) => `${n.length > 1 ? "Los días" : "El día"} ${list(n)} de cada mes`, on: (d) => `Los ${d}`,
    at: (d, mo, ts) => `${d}${mo ? ` en ${list(mo)}` : ""} ${list(ts.map((t) => `${/^1:/.test(t) ? "a la" : "a las"} ${t}`))}`,
  } };
  function list(items) { return items.length < 2 ? items.join("") : `${items.slice(0, -1).join(", ")} y ${items[items.length - 1]}`; }
  const splitList = (x) => x.split(/,\s*|\s+and\s+/).filter(Boolean);
  const esClock = (t) => t.replace(/\b(AM|PM)\b/g, (m) => (m === "AM" ? "a.m." : "p.m."));
  function scheduleText(s) {
    if (!ES() || typeof s !== "string") return s;
    const L = LANG.es;
    let m;
    if (/^Every minute$/.test(s)) return L.fixed.minute;
    if (/^Every hour$/.test(s)) return L.fixed.hour;
    if ((m = /^Every (\d+) minutes$/.exec(s))) return L.minutes(m[1]);
    if ((m = /^Every hour at (\d+) minutes past$/.exec(s))) return L.hourAt(m[1]);
    if ((m = /^Every (\d+) hours$/.exec(s))) return L.hours(m[1]);
    if ((m = /^Every (\d+) hours at (\d+) minutes past$/.exec(s))) return L.hoursAt(m[1], m[2]);
    if ((m = /^Custom schedule \((.*)\)$/.exec(s))) return L.custom(m[1]);
    // "<days>[ in <months>] at <times>"
    if ((m = /^(.+?)(?: in (.+?))? at (\d{1,2}:\d{2} [AP]M(?:(?:, | and ).+)?)$/.exec(s))) {
      const [, day, months, times] = m;
      let d, o;
      if (/^Every day$/.test(day)) d = L.fixed.everyDay;
      else if (/^Weekdays$/.test(day)) d = L.fixed.weekdays;
      else if (/^Weekends$/.test(day)) d = L.fixed.weekends;
      else if ((o = /^On the (.+) of the month$/.exec(day))) d = L.dom(splitList(o[1]).map((x) => String(parseInt(x, 10))));
      else { const names = splitList(day).map((x) => L.days[x]); if (names.some((x) => !x)) return s; d = L.on(list(names)); }
      const mo = months ? splitList(months).map((x) => L.months[x]) : null;
      if (mo && mo.some((x) => !x)) return s;
      return L.at(d, mo, splitList(times).map(esClock));
    }
    return s;
  }
  MB.scheduleText = scheduleText;

  // ---- small helpers ------------------------------------------------------
  const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  // A moment (ms) is written in the owner's clock. The next run is different: the server sends it as the wall time its schedule runs on
  // ("2026-11-17T08:00:00", no zone), so that "Weekdays at 8:00 AM" and "Next: Tomorrow 8:00 AM" agree. That text is written as it is.
  function dayLabel(ts) {
    let diff, time, weekday, date;
    const wall = typeof ts === "string" ? /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(ts) : null;
    if (wall) {
      const [y, mo, d, h, mi] = wall.slice(1).map(Number), noon = Date.UTC(y, mo - 1, d);
      diff = noon / 86400000 - MB.zone.dayNo(Date.now());
      time = `${h % 12 || 12}:${String(mi).padStart(2, "0")} ${h < 12 ? "AM" : "PM"}`;
      weekday = ES() ? LANG.es.weekday[new Date(noon).getUTCDay()] : DAYS[new Date(noon).getUTCDay()];
      date = ES() ? `${d} ${LANG.es.mon[mo - 1]}` : `${MONTHS[mo - 1]} ${d}`;
    } else {
      diff = -MB.zone.daysAgo(ts);
      time = MB.zone.clock(ts);
      weekday = MB.zone.fmt({ weekday: "long" }, ts);
      date = MB.zone.fmt({ month: "short", day: "numeric" }, ts);
    }
    if (ES()) return LANG.es.when(diff, weekday, date, esClock(time));
    if (diff === 0) return `Today ${time}`;
    if (diff === 1) return `Tomorrow ${time}`;
    if (diff > 1 && diff < 7) return `${weekday} ${time}`;
    return `${date} ${time}`;
  }
  const OUTCOME = {
    ok: ["Done", "ok"], nothing: ["Nothing new", ""], failed: ["Failed", "bad"], stopped: ["Stopped", ""], running: ["Running", "warn"], skipped: ["Skipped", ""],
  };
  const chip = (outcome) => {
    const [label, cls] = OUTCOME[outcome] || [outcome, ""];
    return `<span class="mb-chip ${cls}">${esc(label)}</span>`;
  };
  const botOf = (id) => MB.bot(id);
  const botName = (id) => botOf(id)?.name || "A deleted Bot";
  const visibleBots = () => MB.bots().filter((b) => !b.hidden);
  // One plain empty state: the main Bot's avatar, a title, one sentence and an optional button.
  function empty(title, sentence, button = "") {
    const b = MB.bots().find((x) => x.primary && !x.hidden) || visibleBots()[0];
    const bob = b ? `<span class="bob">${MB.avatar(b.color, b.shape, 72, b.id)}</span>` : "";
    return `<div class="mb-empty">${bob}<div class="t">${esc(title)}</div><div class="s">${esc(sentence)}</div>${button}</div>`;
  }
  const err = (e) => (e && e.message && !/^HTTP \d+$/.test(e.message) ? e.message : "Something went wrong. Try again.");

  // ---- loading ------------------------------------------------------------
  async function load() {
    try {
      S.routines = await MB.api("GET", "/api/routines");
      S.error = "";
    } catch (e) {
      S.error = err(e);
    }
    S.loaded = true;
    draw();
  }
  function soon() {
    clearTimeout(S.timer);
    S.timer = setTimeout(() => { if (S.el && document.body.contains(S.el)) load(); }, 250);
  }

  // ---- the page -----------------------------------------------------------
  function rowHtml(r) {
    const next = r.cron === "@never" ? "" : !r.enabled ? "Paused" : r.next_run_local ? `Next: ${dayLabel(r.next_run_local)}` : "";
    const last = r.last_run
      ? `<span class="rt-when-ran">Last: ${esc(dayLabel(r.last_run.started_at))}</span><span class="rt-outcome">${chip(r.last_run.outcome)}${r.last_run.held ? '<span class="mb-chip">Held for the morning</span>' : ""}</span>`
      : `<span class="rt-when-ran">Hasn't run yet</span>`;
    const verb = r.enabled ? "Pause" : "Turn on";
    return `<div class="mb-row rt-row ${r.enabled ? "" : "off"}" data-id="${r.id}">
      <div class="grow rt-main">
        <div class="rt-name"><span class="rt-title">${esc(r.name)}</span>${r.urgent ? '<span class="mb-chip">Urgent</span>' : ""}</div>
        <div class="mb-sub rt-schedule"><span>${esc(scheduleText(r.schedule))}</span>${next ? ` &middot; <span>${esc(next)}</span>` : ""}</div>
        <div class="rt-extras"></div>
      </div>
      <div class="rt-last" title="Last run">${last}</div>
      <div class="rt-side">
        <button type="button" class="switch ${r.enabled ? "on" : ""}" data-act="toggle" role="switch" aria-checked="${r.enabled}"
          aria-label="${verb} ${esc(r.name)}" title="${verb}"><span></span></button>
        <button type="button" class="icon-btn rt-more" data-act="menu" aria-label="More for ${esc(r.name)}" title="More">${DOTS}</button>
      </div>
    </div>`;
  }

  function draw() {
    const el = S.el;
    if (!el) return;
    if (!S.loaded) { el.innerHTML = `<div class="mb-empty"><div class="s">Loading routines...</div></div>`; return; }
    if (S.error && !S.routines.length) {
      el.innerHTML = empty("Couldn't load your routines", S.error, `<button class="mb-btn" data-act="reload">Try again</button>`);
      return;
    }
    if (!S.routines.length) {
      el.innerHTML = empty("No routines yet", "A routine is a job a Bot does on a schedule, like a morning briefing.", `<button class="mb-btn primary" data-act="templates">Start from a template</button>`);
      return;
    }
    const groups = new Map();
    for (const r of S.routines) (groups.get(r.bot_id) || groups.set(r.bot_id, []).get(r.bot_id)).push(r);
    const ordered = [...groups.keys()].sort((a, b) => MB.bots().findIndex((x) => x.id === a) - MB.bots().findIndex((x) => x.id === b));
    el.innerHTML = ordered.map((id) => {
      const b = botOf(id);
      return `<section class="rt-group">
        <div class="mb-section-title rt-group-head">${b ? MB.avatar(b.color, b.shape, 18, b.id) : ""}<h2>${esc(botName(id))}</h2></div>
        <div class="d-card">${groups.get(id).map(rowHtml).join("")}</div>
      </section>`;
    }).join("") + `<div class="rt-more-tpl"><button class="mb-btn ghost sm" data-act="templates">Start from a template</button></div>`;
    // Tell other modules (event triggers) each row is ready for their extras.
    for (const row of el.querySelectorAll(".rt-row")) {
      const routine = S.routines.find((r) => r.id === row.dataset.id);
      if (routine) MB._emit({ type: "routineRendered", routine, el: row });
    }
  }

  // The shared menu: a small list under the button on a laptop, a sheet on a phone.
  function openMenu(row, r) {
    MB.menu(row.querySelector(".rt-more"), [
      { label: "Edit", icon: "edit", onClick: () => form(r) },
      { label: "Run now", icon: "play", onClick: () => runNow(r) },
      { label: "History", icon: "clock", onClick: () => history(r) },
      "-",
      { label: "Delete", icon: "trash", danger: true, onClick: () => confirmDelete(r) },
    ], { label: `More for ${r.name}` });
  }

  async function runNow(r) {
    try {
      await MB.api("POST", `/api/routines/${r.id}/run`);
      MB.toast(`Started. Watch ${botName(r.bot_id)}'s chat for the result.`);
      soon();
    } catch (e) { MB.toast(err(e)); }
  }

  async function toggle(r) {
    try {
      await MB.api("PATCH", `/api/routines/${r.id}`, { enabled: !r.enabled });
      MB.toast(r.enabled ? "Paused." : "Turned on.");
      load();
    } catch (e) { MB.toast(err(e)); }
  }

  // ---- modals -------------------------------------------------------------
  function modal(title, bodyHtml, footHtml, cls = "") {
    document.querySelectorAll(".rt-modal-back").forEach((m) => m.remove());
    const back = document.createElement("div");
    back.className = "modal-backdrop rt-modal-back";
    back.innerHTML = `<div class="modal rt-modal ${cls}" role="dialog" aria-modal="true" aria-label="${esc(title)}">
      <div class="modal-head"><h3>${esc(title)}</h3><button type="button" class="icon-btn" data-close aria-label="Close" title="Close">${CLOSE}</button></div>
      <div class="modal-body">${bodyHtml}</div>
      ${footHtml ? `<div class="modal-foot">${footHtml}</div>` : ""}
    </div>`;
    const close = () => { back.remove(); document.removeEventListener("keydown", onKey); };
    const onKey = (e) => { if (e.key === "Escape") close(); };
    back.addEventListener("mousedown", (e) => { if (e.target === back) close(); });
    back.addEventListener("click", (e) => { if (e.target.closest("[data-close]")) close(); });
    document.addEventListener("keydown", onKey);
    document.body.appendChild(back);
    return { back, close, $: (s) => back.querySelector(s) };
  }

  function confirmDelete(r) {
    const m = modal("Delete this routine?",
      `<p class="rt-p">"${esc(r.name)}" will stop running and its history goes with it. This can't be undone.</p><div class="rt-error" hidden></div>`,
      `<button type="button" class="mb-btn" data-close>Keep it</button><button type="button" class="mb-btn danger" data-del>Delete</button>`);
    m.$("[data-del]").onclick = async () => {
      try {
        await MB.api("DELETE", `/api/routines/${r.id}`);
        m.close();
        MB.toast("Deleted.");
        load();
      } catch (e) { const x = m.$(".rt-error"); x.textContent = err(e); x.hidden = false; }
    };
  }

  // ---- the form: schedule picker -------------------------------------------
  function readSchedule(cron) {
    let x;
    if (cron === "@never") return { kind: "never" };
    if ((x = cron.match(/^(\d+) (\d+) \* \* \*$/))) return { kind: "daily", time: hm(x[2], x[1]) };
    if ((x = cron.match(/^(\d+) (\d+) \* \* 1-5$/))) return { kind: "weekdays", time: hm(x[2], x[1]) };
    if ((x = cron.match(/^(\d+) (\d+) \* \* ([0-6])$/))) return { kind: "weekly", time: hm(x[2], x[1]), day: +x[3] };
    if (cron === "0 * * * *") return { kind: "hours", n: 1 };
    if ((x = cron.match(/^0 \*\/(\d+) \* \* \*$/))) return { kind: "hours", n: +x[1] };
    return { kind: "custom", cron };
  }
  const hm = (h, m) => `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;

  function form(r) {
    const editing = !!r;
    const sch = readSchedule(r ? r.cron : "0 8 * * 1-5");
    const bots = visibleBots();
    const defBot = r?.bot_id || bots.find((b) => b.primary)?.id || bots[0]?.id;
    const kinds = [["daily", "Every day"], ["weekdays", "Weekdays"], ["weekly", "Once a week"], ["hours", "Every few hours"], ["custom", "Custom (cron)"], ["never", "Only when triggered"]];
    const m = modal(editing ? "Edit routine" : "New routine", `
      <form class="rt-form" autocomplete="off">
        <label class="mb-field">Which Bot does it
          <select name="bot" ${editing ? "disabled" : ""}>${bots.map((b) => `<option value="${b.id}" ${b.id === defBot ? "selected" : ""}>${esc(b.name)}</option>`).join("")}</select>
        </label>
        <label class="mb-field">Name
          <input name="name" maxlength="80" placeholder="Morning briefing" value="${esc(r?.name || "")}" required>
        </label>
        <label class="mb-field">What should it do
          <textarea data-mic name="what" maxlength="4000" placeholder="Check my open items and tell me what needs me first." required>${esc(r?.instruction || "")}</textarea>
        </label>
        <div class="mb-field">When
          <select name="kind" aria-label="How often">${kinds.map(([k, l]) => `<option value="${k}" ${k === sch.kind ? "selected" : ""}>${l}</option>`).join("")}</select>
          <div class="rt-when">
            <input type="time" name="time" value="${sch.time || "08:00"}" aria-label="Time of day" data-for="daily weekdays weekly">
            <select name="day" aria-label="Day of the week" data-for="weekly">${DAYS.map((d, i) => `<option value="${i}" ${i === (sch.day ?? 1) ? "selected" : ""}>${d}</option>`).join("")}</select>
            <label class="rt-inline" data-for="hours">Every <input type="number" name="n" min="1" max="23" value="${sch.n || 2}" aria-label="Hours between runs"> hours</label>
            <input name="cron" maxlength="100" placeholder="30 7 * * 1-5" value="${esc(sch.cron || "")}" aria-label="Cron schedule" data-for="custom">
          </div>
          <div class="rt-preview" aria-live="polite"></div>
        </div>
        <label class="rt-switchrow"><span><b>Urgent</b><span class="mb-sub">Tell me even during quiet hours</span></span>
          <button type="button" class="switch ${r?.urgent ? "on" : ""}" name="urgent" role="switch" aria-checked="${!!r?.urgent}" aria-label="Urgent"><span></span></button>
        </label>
        <div class="rt-error" hidden></div>
        <input type="submit" hidden>
      </form>`,
      `<button type="button" class="mb-btn" data-close>Cancel</button><button type="button" class="mb-btn primary" data-save>${editing ? "Save" : "Create routine"}</button>`);

    const f = m.$("form");
    const q = (n) => f.elements[n];
    const urgentBtn = m.$("button[name=urgent]");
    urgentBtn.onclick = () => { urgentBtn.classList.toggle("on"); urgentBtn.setAttribute("aria-checked", urgentBtn.classList.contains("on")); };

    const cronNow = () => {
      const [h, mi] = (q("time").value || "08:00").split(":").map(Number);
      switch (q("kind").value) {
        case "daily": return `${mi} ${h} * * *`;
        case "weekdays": return `${mi} ${h} * * 1-5`;
        case "weekly": return `${mi} ${h} * * ${q("day").value}`;
        case "hours": { const n = Math.max(1, Math.min(23, +q("n").value || 1)); return n === 1 ? "0 * * * *" : `0 */${n} * * *`; }
        case "never": return "@never";
        default: return q("cron").value.trim();
      }
    };
    let seq = 0;
    const refresh = async () => {
      const kind = q("kind").value;
      f.querySelectorAll("[data-for]").forEach((x) => { x.hidden = !x.dataset.for.split(" ").includes(kind); });
      const box = m.$(".rt-preview"), my = ++seq, expr = cronNow();
      if (kind === "never") { box.className = "rt-preview"; box.textContent = "Only runs when a trigger fires or you press Run now."; return; }
      if (!expr) { box.className = "rt-preview"; box.textContent = "Type a cron schedule, like 30 7 * * 1-5."; return; }
      try {
        const p = await MB.api("GET", `/api/routine-preview?cron=${encodeURIComponent(expr)}`);
        if (my !== seq) return;
        if (!p.ok) { box.className = "rt-preview bad"; box.textContent = p.error; return; }
        box.className = "rt-preview ok";
        box.textContent = (p.next_run_local ? MB.t("{0}. Next run: {1}.", scheduleText(p.schedule), dayLabel(p.next_run_local)) : MB.t("{0}. It never runs on its own.", scheduleText(p.schedule))).replace(/\.\.(?!\.)/g, ".");
      } catch (e) {
        if (my !== seq) return;
        box.className = "rt-preview bad";
        box.textContent = err(e);
      }
    };
    f.addEventListener("input", refresh);
    f.addEventListener("change", refresh);
    refresh();

    const save = async () => {
      const x = m.$(".rt-error");
      x.hidden = true;
      const body = { name: q("name").value.trim(), instruction: q("what").value.trim(), cron: cronNow() };
      if (!body.name) { x.textContent = "Give the routine a name."; x.hidden = false; q("name").focus(); return; }
      if (!body.instruction) { x.textContent = "Say what it should do."; x.hidden = false; q("what").focus(); return; }
      if (!body.cron) { x.textContent = "Pick when it runs."; x.hidden = false; return; }
      const urgent = urgentBtn.classList.contains("on");
      const btn = m.$("[data-save]");
      btn.disabled = true;
      try {
        if (editing) {
          await MB.api("PATCH", `/api/routines/${r.id}`, body);
          if (urgent !== !!r.urgent) await MB.api("PUT", `/api/routines/${r.id}/urgent`, { urgent });
        } else {
          await MB.api("POST", "/api/routines", { ...body, bot_id: q("bot").value, urgent });
        }
        m.close();
        MB.toast(editing ? "Saved." : "Routine created.");
        load();
      } catch (e) { x.textContent = err(e); x.hidden = false; btn.disabled = false; }
    };
    m.$("[data-save]").onclick = save;
    f.addEventListener("submit", (e) => { e.preventDefault(); save(); });
    q("name").focus();
  }

  // ---- templates gallery --------------------------------------------------
  async function templates() {
    let list;
    try { list = await MB.api("GET", "/api/routine-templates"); } catch (e) { MB.toast(err(e)); return; }
    const bots = visibleBots();
    const def = list[0]?.default_bot_id || bots[0]?.id;
    const starter = list.filter((t) => t.category === "starter-org");
    const core = list.filter((t) => t.category !== "starter-org");
    const row = (t) => `<div class="mb-row rt-tpl" data-tpl-cat="${esc(t.category || "core")}">
      <div class="grow"><div class="rt-name"><span>${esc(MB.t(t.name))}</span>${t.approval_gated ? `<span class="mb-chip rt-tpl-tag">${esc(MB.t("Drafts first · asks OK"))}</span>` : ""}</div>
      <div class="mb-sub">${esc(MB.t(t.about))}</div><div class="mb-sub">${esc(scheduleText(t.schedule))}</div></div>
      <button type="button" class="mb-btn sm" data-tpl="${esc(t.id)}">${esc(MB.t("Add"))}</button></div>`;
    const section = (title, items) => items.length
      ? `<div class="rt-tpl-h">${esc(MB.t(title))}</div><div class="rt-tpls mb-card">${items.map(row).join("")}</div>`
      : "";
    const m = modal("Start from a template", `
      <p class="rt-p">Templates are added paused. Look at one, then turn it on.</p>
      <label class="mb-field">Which Bot gets them
        <select name="bot">${bots.map((b) => `<option value="${b.id}" ${b.id === def ? "selected" : ""}>${esc(b.name)}</option>`).join("")}</select>
      </label>
      ${section("Starter workflows (small org)", starter)}
      ${section("Core routines", core)}
      <div class="rt-error" hidden></div>`, `<button type="button" class="mb-btn" data-close>Done</button>`, "wide");
    m.back.addEventListener("click", async (e) => {
      const b = e.target.closest("[data-tpl]");
      if (!b) return;
      b.disabled = true;
      try {
        await MB.api("POST", `/api/routine-templates/${b.dataset.tpl}/use`, { bot_id: m.$("select[name=bot]").value });
        b.textContent = MB.t("Added (paused)");
        load();
      } catch (er) { const x = m.$(".rt-error"); x.textContent = err(er); x.hidden = false; b.disabled = false; }
    });
  }

  // ---- history drawer -----------------------------------------------------
  async function history(r) {
    document.querySelectorAll(".rt-drawer-back").forEach((d) => d.remove());
    const back = document.createElement("div");
    back.className = "rt-drawer-back";
    back.innerHTML = `<aside class="rt-drawer" role="dialog" aria-label="History of ${esc(r.name)}">
      <div class="rt-drawer-head"><div class="grow"><b class="rt-drawer-title">${esc(r.name)}</b><div class="mb-sub">${esc(scheduleText(r.schedule))}</div></div>
      <button type="button" class="icon-btn" data-close aria-label="Close history" title="Close">${CLOSE}</button></div>
      <div class="rt-drawer-body">Loading...</div></aside>`;
    const close = () => { back.remove(); document.removeEventListener("keydown", onKey); };
    const onKey = (e) => { if (e.key === "Escape") close(); };
    back.addEventListener("click", (e) => { if (e.target === back || e.target.closest("[data-close]")) close(); });
    document.addEventListener("keydown", onKey);
    document.body.appendChild(back);
    const body = back.querySelector(".rt-drawer-body");
    const fill = async () => {
      if (!document.body.contains(back)) return;
      try {
        const { runs } = await MB.api("GET", `/api/routines/${r.id}/history?limit=50`);
        body.innerHTML = runs.length ? runs.map((x) => `<div class="rt-run">
          <div>${chip(x.outcome)}${x.manual ? ' <span class="mb-chip">Run now</span>' : ""}${x.held ? ' <span class="mb-chip">Held for the morning</span>' : ""}</div>
          <div class="mb-sub">${esc(capFirst(dayLabel(x.started_at)))}${x.note ? ` &middot; ${esc(x.note)}` : ""}</div></div>`).join("")
          : empty("No runs yet", "Each time this routine runs, the result shows up here.", `<button class="mb-btn primary" data-run>Run it now</button>`);
      } catch (e) { body.innerHTML = `<div class="mb-empty"><div class="s">${esc(err(e))}</div></div>`; }
    };
    const live = (e) => { if (!e.routineId || e.routineId === r.id) fill(); };
    S.historyLive = live;
    body.addEventListener("click", (e) => { if (e.target.closest("[data-run]")) { runNow(r); } });
    fill();
  }
  MB.on("routineRun", (e) => { S.historyLive?.(e); soon(); });
  MB.on("routines", soon);
  MB.on("bot", () => { if (S.el && S.loaded) draw(); });

  // ---- register -----------------------------------------------------------
  MB.view({
    id: "routines", title: "Routines", order: 30, nav: false, icon: ICON,
    actions(el) {
      el.innerHTML = `<button class="mb-btn sm rt-tpl-head" data-act="templates">Templates</button><button class="mb-btn sm primary" data-act="new"><svg class="i rt-plus" viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg>New routine</button>`;
      el.onclick = (e) => {
        const a = e.target.closest("[data-act]")?.dataset.act;
        if (a === "templates") templates();
        if (a === "new") form(null);
      };
    },
    render(el) {
      S.el = el;
      S.loaded = false;
      draw();
      load();
      el.onclick = (e) => {
        const b = e.target.closest("[data-act]");
        if (!b) return;
        const row = b.closest(".rt-row");
        const r = row && S.routines.find((x) => x.id === row.dataset.id);
        switch (b.dataset.act) {
          case "toggle": if (r) toggle(r); break;
          case "menu": if (r) openMenu(row, r); break;
          case "templates": templates(); break;
          case "reload": S.loaded = false; draw(); load(); break;
        }
      };
    },
  });
})();
