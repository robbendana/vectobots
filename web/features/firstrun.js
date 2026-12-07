// First run: guided five-step onboarding (#firstrun or fresh install with no tasks/messages).
// Preserves user choices, probes AI + Voice v2 readiness via /api/setup/*, and translates cleanly via MB.t.
(() => {
  const esc = (x) => MB.esc(x);
  const tr = (s, ...a) => (MB.t ? MB.t(s, ...a) : s);
  const COLORS = ["#3b82f6", "#4cc06a", "#0ea5e9", "#e64a9c", "#4fb5a5", "#2bb3d9", "#f59e0b", "#e5484d", "#9a6b3f", "#c9d43b", "#f5f5f5", "#7a7a7a"];
  const CHIPS = ["Email and calendar", "Research", "Writing", "Social posts"];
  const BASE_AIS = [
    { id: "antigravity-sub", tint: "#3b82f6", title: "Use my Antigravity plan", money: "No extra charge", icon: "A" },
    { id: "claude-sub", tint: "#d97757", title: "Use my Claude plan", money: "No extra charge", icon: "C" },
    { id: "chatgpt-sub", tint: "#10a37f", title: "Use my ChatGPT plan", money: "No extra charge", icon: "G" },
    { id: "anthropic-api", tint: "#0ea5e9", title: "Use a key", money: "Pay per use", icon: "K" },
  ];

  let root = null, lead = null, step = 0, setupStatus = null;
  const draft = { name: "", color: "", provider: null, focus: "", limit: "20", busy: false, error: "", testing: false, testNote: "", testOk: null };

  const faceSize = () => (step === 1 ? 74 : 52);
  const lookOf = () => ({ ...lead, name: draft.name.trim() || lead.name, color: draft.color || lead.color });
  const faceHtmlNow = (mood) => MB.avatarP(lookOf(), faceSize(), { big: true, state: mood || "idle" });
  const reduced = () => document.documentElement.classList.contains("calm") || matchMedia("(prefers-reduced-motion: reduce)").matches;
  async function putSettings(body) { return MB.api("PUT", "/api/settings", body); }

  function pickAis() {
    const provs = MB.providers();
    const list = BASE_AIS.map((a) => ({ ...a }));
    for (const extraId of ["deepseek", "openrouter"]) {
      const ep = provs.find((p) => p.id === extraId);
      if (ep?.ready) list[3] = { id: ep.id, tint: "#14b8a6", title: ep.label, money: "Pay per use", icon: ep.label.slice(0, 1).toUpperCase() };
    }
    return list;
  }

  function mood(m) {
    const f = root?.querySelector(".fr-face");
    if (f) f.innerHTML = faceHtmlNow(m);
  }

  function close() {
    if (!root) return;
    root.remove();
    root = null;
    document.documentElement.classList.remove("fr-on");
    if (location.hash === "#firstrun") history.replaceState(null, "", location.pathname + location.search);
  }

  async function finish(openLead) {
    try { await putSettings({ first_run_done: "1" }); } catch { /* next start asks again */ }
    close();
    if (openLead && lead) MB.openBot(lead.id);
  }

  function stepMeta(idx) {
    const titles = [
      [tr("Connect your AI"), tr("How do you want to run your team?")],
      [tr("Meet your lead"), tr("Give your lead Bot a name and colour.")],
      [tr("Your work"), tr("What should your lead Bot focus on?")],
      [tr("Safety limits"), tr("Set a monthly spend limit.")],
      [tr("Your team"), tr("Ready to get started?")],
    ];
    return titles[idx] || titles[0];
  }

  function whyLine() {
    const p = MB.provider(draft.provider);
    if (!p) return tr("Pick the subscription plan or API key already signed in on this server.");
    return p.why || (p.ready ? tr("This AI is connected and ready to run your team.") : tr("Finish signing in on the server or pick another ready option."));
  }

  function voiceLine() {
    const v = setupStatus?.voice;
    if (!v) return tr("Voice v2: optional Google Speech setup");
    return v.ready ? tr("Voice v2: ready for live calls") : tr("Voice v2: setup optional in Settings");
  }

  function bodyHtml() {
    const ais = pickAis();
    if (step === 0) {
      const provs = MB.providers();
      const cards = ais.map((a) => {
        const p = provs.find((x) => x.id === a.id);
        const on = draft.provider === a.id;
        const st = !p ? tr("Not set up") : p.ready ? tr("Ready") : tr("Not set up");
        return `<button type="button" class="fr-card${on ? " on" : ""}" data-ai="${esc(a.id)}" style="--t:${esc(a.tint)}" aria-pressed="${on}">
          <span class="fr-ico" aria-hidden="true">${esc(a.icon)}</span>
          <span class="fr-ct"><b>${esc(tr(a.title))}</b><span>${esc(tr(a.money))}</span></span>
          <span class="fr-state${p?.ready ? " ok" : ""}">${esc(st)}</span></button>`;
      }).join("");
      const stCls = draft.testOk === true ? "ok" : draft.testOk === false ? "warn" : "";
      const note = draft.testNote || voiceLine();
      const verify = `<div class="fr-verify"><div class="fr-vmeta"><span class="fr-vstat ${stCls}">${esc(note)}</span></div>
        <button type="button" class="mb-btn ghost sm fr-testbtn" data-fr="test" ${draft.testing || !draft.provider ? "disabled" : ""}>${esc(draft.testing ? tr("Testing...") : tr("Test connection"))}</button></div>`;
      return `<div class="fr-cards">${cards}</div>${verify}<button type="button" class="fr-why" data-fr="whylink" aria-expanded="false">${esc(tr("Why we ask"))}</button>
        <p class="fr-note" data-fr="why" hidden>${esc(whyLine())}</p>`;
    }
    if (step === 1) {
      const sw = COLORS.map((c) => `<button type="button" class="fr-s${draft.color === c ? " on" : ""}" role="radio" aria-checked="${draft.color === c}" data-c="${esc(c)}" style="--c:${esc(c)}" aria-label="${esc(c)}"></button>`).join("");
      return `<label class="fr-lbl" for="fr-name">${esc(tr("Name"))}</label>
        <input id="fr-name" class="fr-in" maxlength="40" value="${esc(draft.name)}" autocomplete="off" />
        <div class="fr-lbl">${esc(tr("Colour"))}</div>
        <div class="fr-sw" role="radiogroup" aria-label="${esc(tr("Colour"))}">${sw}</div>`;
    }
    if (step === 2) {
      const ph = tr("For example: Organize my inbox, summarize daily priorities, and draft client replies.");
      const chips = CHIPS.map((ch) => `<button type="button" class="fr-chip" data-chip="${esc(ch)}">${esc(tr(ch))}</button>`).join("");
      return `<textarea id="fr-focus" class="fr-in fr-big" data-mic rows="5" maxlength="1500" placeholder="${esc(ph)}" aria-label="${esc(stepMeta(2)[1])}">${esc(draft.focus)}</textarea>
        <div class="fr-chips">${chips}</div>`;
    }
    if (step === 3) {
      return `<div class="fr-limit"><div class="fr-eyebrow">${esc(tr("Monthly limit"))}</div>
          <label class="fr-money" for="fr-limit"><span>$</span><input id="fr-limit" class="fr-in" inputmode="decimal" maxlength="8" value="${esc(draft.limit)}" aria-label="${esc(tr("Monthly limit (USD)"))}" /></label></div>
        <ul class="fr-promises"><li>${esc(tr("Every risky action pauses and asks for your OK first."))}</li><li>${esc(tr("App passwords and API keys stay sealed on the server."))}</li></ul>`;
    }
    return `<p class="fr-note">${esc(tr("Build a small team around your lead Bot, or start with your lead alone."))}</p>`;
  }

  function footHtml() {
    const next = step === 4
      ? `<button type="button" class="mb-btn signal fr-go" data-fr="team"${draft.busy ? " disabled" : ""}>${esc(tr("Draft my team"))}</button><button type="button" class="mb-btn fr-alt" data-fr="lead"${draft.busy ? " disabled" : ""}>${esc(tr("Just the lead for now"))}</button>`
      : `<button type="button" class="mb-btn signal fr-go" data-fr="next"${draft.busy ? " disabled" : ""}>${esc(tr("Next"))}</button>`;
    return `${step ? `<button type="button" class="mb-btn ghost fr-back" data-fr="back"${draft.busy ? " disabled" : ""}>${esc(tr("Back"))}</button>` : ""}${next}`;
  }

  function draw() {
    if (!root) return;
    const [eyebrow, q] = stepMeta(step);
    const bar = [0, 1, 2, 3, 4].map((i) => `<i class="${i < step ? "done" : i === step ? "now" : ""}"></i>`).join("");
    root.innerHTML = `<div class="fr-top">
      <div class="fr-prog" role="progressbar" aria-valuemin="1" aria-valuemax="5" aria-valuenow="${step + 1}" aria-label="${esc(tr("Step {0} of {1}", step + 1, 5))}">${bar}</div>
      <button type="button" class="fr-skip" data-fr="skip">${esc(tr("Skip"))}</button></div>
      <div class="fr-main"><div class="fr-head"><div class="fr-face">${faceHtmlNow(draft.testOk ? "success" : "idle")}</div>
        <div class="fr-ask"><div class="fr-eyebrow">${esc(eyebrow)}</div><h2 class="fr-q">${esc(q)}</h2></div></div>
        <div class="fr-body">${bodyHtml()}</div>
        ${draft.error ? `<p class="fr-err" role="alert">${esc(draft.error)}</p>` : ""}
        <div class="fr-foot">${footHtml()}</div></div>`;
  }

  async function save(fn) {
    draft.busy = true; draft.error = "";
    root?.querySelectorAll(".fr-foot button").forEach((b) => (b.disabled = true));
    try { await fn(); return true; }
    catch (err) { draft.error = err.message || tr("That didn't save. Try again."); draw(); return false; }
    finally { draft.busy = false; root?.querySelectorAll(".fr-foot button").forEach((b) => (b.disabled = false)); }
  }

  async function leave() {
    if (step === 0) {
      const p = MB.provider(draft.provider);
      if (p && p.ready && p.id !== lead.provider) lead = await MB.saveBot(lead.id, { provider: p.id });
    } else if (step === 1) {
      const name = draft.name.trim() || lead.name;
      if (name !== lead.name || draft.color !== lead.color) lead = await MB.saveBot(lead.id, { name, color: draft.color });
      draft.name = name;
    } else if (step === 2) {
      const t = draft.focus.trim();
      if (t) {
        await MB.api("PUT", `/api/bots/${lead.id}/profile`, { owns: t.slice(0, 1500) });
        try {
          const m = await MB.api("GET", `/api/bots/${lead.id}/messages?limit=1`);
          if (!(Array.isArray(m) ? m : m.items || []).length) await MB.api("POST", `/api/bots/${lead.id}/starting-memory`, { memory: `About my owner and what I should take off their plate:\n\n${t}` });
        } catch { /* focus saved */ }
      }
    } else if (step === 3) {
      const n = Number(String(draft.limit).replace(/[$,\s]/g, ""));
      if (!(n >= 0.01 && n <= 10000)) throw new Error(tr("A limit is a dollar amount from $0.01 up to $10,000."));
      await putSettings({ monthly_limit_usd: String(n) });
    }
  }

  async function testSelected() {
    if (!draft.provider || draft.testing) return;
    draft.testing = true; draft.testNote = ""; draft.testOk = null; draw();
    try {
      const res = await MB.api("POST", "/api/setup/test-provider", { id: draft.provider });
      draft.testing = false;
      draft.testOk = !!res.ok;
      draft.testNote = res.detail ? tr(res.detail) : (res.ok ? tr("Ready") : tr("Not set up"));
      draw();
    } catch (err) {
      draft.testing = false; draft.testOk = false; draft.testNote = err.message || tr("Could not test connection."); draw();
    }
  }

  async function go(dir) {
    if (dir > 0 && !(await save(leave))) return;
    step = Math.max(0, Math.min(4, step + dir));
    draft.error = "";
    draw();
  }

  async function onClick(e) {
    const t = e.target.closest("button");
    if (!t || !root) return;
    const act = t.dataset.fr;
    if (act === "skip") return void finish(false);
    if (act === "next") return void go(1);
    if (act === "back") return void go(-1);
    if (act === "test") return void testSelected();
    if (act === "lead") { if (await save(leave)) await finish(true); return; }
    if (act === "team") {
      const words = draft.focus.trim() || tr("a small team that takes my email, research and writing off my plate");
      if (!MB.team?.ask) { if (await save(leave)) await finish(true); return; }
      mood("working");
      if (!(await save(() => MB.team.ask(words, false)))) return mood("idle");
      await finish(true);
      return;
    }
    if (act === "whylink") {
      const p = root.querySelector('[data-fr="why"]'); p.hidden = !p.hidden; t.setAttribute("aria-expanded", String(!p.hidden));
      return;
    }
    if (t.dataset.ai) {
      draft.provider = t.dataset.ai; draft.testNote = ""; draft.testOk = null;
      root.querySelectorAll(".fr-card").forEach((c) => { const on = c.dataset.ai === draft.provider; c.classList.toggle("on", on); c.setAttribute("aria-pressed", on); });
      const why = root.querySelector('[data-fr="why"]'); if (why) why.textContent = whyLine();
      const vs = root.querySelector(".fr-vstat"); if (vs) { vs.className = "fr-vstat"; vs.textContent = voiceLine(); }
      const tb = root.querySelector('[data-fr="test"]'); if (tb) tb.disabled = !draft.provider;
      mood(MB.provider(draft.provider)?.ready ? "success" : "idle");
      return;
    }
    if (t.dataset.c) {
      draft.color = t.dataset.c;
      root.querySelectorAll(".fr-s").forEach((c) => { const on = c.dataset.c === draft.color; c.classList.toggle("on", on); c.setAttribute("aria-checked", on); });
      mood("eureka");
      return;
    }
    if (t.dataset.chip) {
      const box = root.querySelector("#fr-focus"); if (!box) return;
      box.value = (box.value.trim() ? box.value.trim().replace(/[.,;]$/, "") + ". " : "") + tr("Take {0} off my plate.", tr(t.dataset.chip).toLowerCase());
      draft.focus = box.value; box.focus();
    }
  }

  function onInput(e) {
    if (e.target.id === "fr-name") { draft.name = e.target.value; mood("idle"); }
    else if (e.target.id === "fr-focus") draft.focus = e.target.value;
    else if (e.target.id === "fr-limit") draft.limit = e.target.value;
  }

  async function open() {
    if (root) return;
    lead = MB.bots().find((b) => b.primary) || MB.bots()[0];
    if (!lead) return;
    step = 0; setupStatus = null;
    const ais = pickAis();
    const ready = MB.providers().filter((p) => p.ready);
    Object.assign(draft, {
      name: lead.name, color: lead.color, focus: "", limit: "20", busy: false, error: "", testing: false, testNote: "", testOk: null,
      provider: (MB.provider(lead.provider)?.ready ? lead.provider : null) || (ready.find((p) => ais.some((a) => a.id === p.id)) || ready[0] || {}).id || ais[0]?.id || null,
    });
    root = document.createElement("div");
    root.className = `fr ${reduced() ? "calm" : ""}`;
    root.setAttribute("role", "dialog"); root.setAttribute("aria-modal", "true");
    root.addEventListener("click", onClick); root.addEventListener("input", onInput);
    root.addEventListener("focusin", (e) => { if (e.target.id === "fr-focus") mood("listening"); });
    root.addEventListener("focusout", (e) => { if (e.target.id === "fr-focus") mood("idle"); });
    root.addEventListener("keydown", (e) => { if (e.key === "Enter" && e.target.id === "fr-name") go(1); });
    document.body.appendChild(root); document.documentElement.classList.add("fr-on");
    draw();
    root.querySelector(".fr-go")?.focus({ preventScroll: true });
    MB.api("GET", "/api/setup/status").then((s) => { setupStatus = s; if (root && step === 0) draw(); }).catch(() => {});
  }

  let forced = location.hash === "#firstrun";
  async function check() {
    if (forced || location.hash === "#firstrun") { forced = false; return open(); }
    try {
      const s = await MB.api("GET", "/api/settings");
      if (s.first_run_done) return;
      const l = MB.bots().find((b) => b.primary);
      if (!l) return;
      const [msgs, tasks] = await Promise.all([MB.api("GET", `/api/bots/${l.id}/messages?limit=1`), MB.api("GET", "/api/tasks?limit=1")]);
      if ((Array.isArray(msgs) ? msgs : msgs.items || []).length || (tasks.items || []).length) return;
      open();
    } catch { /* not sure it is new */ }
  }
  MB.firstRun = { open, check };
  addEventListener("hashchange", () => { if (location.hash === "#firstrun") { close(); open(); } });
  let tries = 0;
  const wait = setInterval(() => {
    if (MB.bots && MB.bots().length) { clearInterval(wait); check(); }
    else if (++tries > 60) clearInterval(wait);
  }, 250);
})();
