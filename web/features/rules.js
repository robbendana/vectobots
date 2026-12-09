// MegaBots feature: approval rules. Settings tab "Approval rules": what always asks you,
// your rules as sentences, a New rule form with a live sentence.
(() => {
  const TAUGHT = "Taught by answering"; // the note the Today card puts on a rule it teaches
  const st = { data: null, editing: null, error: "", confirmDel: null };
  let body = null;

  const DECISIONS = [
    ["allow", "Allow without asking"],
    ["ask", "Always ask first"],
    ["block", "Never allow"],
  ];
  const MODES = [
    ["guarded", "Guarded", "Asks before changing apps, sending messages, posting, deleting, pushing code, going live, or running risky commands."],
    ["balanced", "Balanced", "Runs everyday work and routine app edits on its own. Still asks before sending as you, posting publicly, going live, deleting files, or spending money."],
    ["full_auto", "Full Auto", "Zero approval cards. Bots act immediately across tools and connected apps. Never-allow rules and password protection always stay active."],
  ];
  const HINTS = {
    push_main: "superbot-*", push_branch: "superbot-*", deploy_prod: "my-project*", deploy_preview: "my-project*",
    send_message: "*@example.com", post_public: "*.example.com", pay: "*.example.com", browser_submit: "*.example.com",
    connector_write: "mcp__gmail__*", delete: "*/tmp/*", shell_risky: "*.example.com", routine_change: "", other: "",
  };

  const EMPTY_ICON = `<svg viewBox="0 0 24 24" width="40" height="40" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.500-7-10V6l7-3z"/></svg>`;
  const kindInfo = (k) => (st.data?.kinds || []).find((x) => x.kind === k);
  const botName = (id) => (id ? MB.bot(id)?.name || "a Bot" : "every Bot");
  const cap = (s) => s.charAt(0).toUpperCase() + s.slice(1);

  // Same wording as the server, so the form shows what the list will show.
  function sentence(who, kind, pattern, decision) {
    const k = kindInfo(kind);
    if (!k) return "";
    const p = (pattern || "").trim();
    const where = p ? ` ${k.where} ${p}` : "";
    if (decision === "allow") return `Let ${who} ${k.verb}${where} without asking.`;
    if (decision === "block") return `Never let ${who} ${k.verb}${where}.`;
    return `Let ${who} ${k.verb}${where}, but always ask first.`;
  }

  // The short name of a kind that can never be allowed. The full sentence is its hint.
  const NEVER = { send_message: "Sending", post_public: "Posting", pay: "Paying", deploy_prod: "Going live", push_main: "Publishing changes" };
  const neverName = (n) => NEVER[n.kind] || (/password|safety/i.test(n.text) ? "Passwords and safety" : "Anything you said no to");

  async function load() {
    try {
      st.data = await MB.api("GET", "/api/rules");
      st.loadError = "";
    } catch (e) {
      st.loadError = e.message || "Couldn't load the rules.";
    }
    draw();
  }

  function untilText(g) {
    if (g.scope === "task") return "until this task ends";
    const min = Math.max(0, Math.ceil((g.until - Date.now()) / 60000));
    return min <= 1 ? "for under a minute" : `for ${min} more min`;
  }

  function draw() {
    if (!body || !body.isConnected) return;
    const d = st.data;
    if (!d) {
      body.innerHTML = st.loadError
        ? `<div class="mb-empty"><div class="t">The rules didn't load</div><div class="s">${MB.esc(st.loadError)}</div><button class="mb-btn" data-r="reload">Try again</button></div>`
        : `<div class="mb-empty"><div class="s">Loading rules...</div></div>`;
      return;
    }
    const open = document.activeElement?.id;
    const taught = d.rules.filter((r) => r.note === TAUGHT), own = d.rules.filter((r) => r.note !== TAUGHT);
    const modeNow = d.permissionMode || "balanced";
    const modesHtml = `<div class="rl-modes d-card">
      <div class="mb-card-head">${MB.icon("lock")}${MB.t("Permission mode")}<span class="mb-sub s-hint">${MB.t("Default for every Bot")}</span></div>
      <div class="rl-mode-list" role="radiogroup" aria-label="${MB.esc(MB.t("Permission mode"))}">
        ${MODES.map(([id, title, desc]) => {
          const on = modeNow === id;
          return `<button type="button" class="rl-mode${on ? " on" : ""}" role="radio" aria-checked="${on}" data-r="mode" data-mode="${id}">
            <span class="rl-mode-dot" aria-hidden="true"></span>
            <span class="rl-mode-txt"><span class="rl-mode-t">${MB.esc(MB.t(title))}</span><span class="mb-sub">${MB.esc(MB.t(desc))}</span></span>
          </button>`;
        }).join("")}
      </div>
      <div class="rl-mode-foot mb-sub">${MB.t("You can override this for any single Bot inside its settings.")}</div>
    </div>`;
    body.innerHTML = `<div class="rl">
      ${modesHtml}
      <h3 class="mb-section-title">You taught them</h3>
      <div class="rl-list d-card">${taught.length ? taught.map(taughtRow).join("")
        : `<div class="mb-row srow"><div class="grow"><div class="s-t">Nothing yet.</div></div></div>`}</div>

      <div class="rl-never d-card">
        <div class="mb-card-head">${MB.icon("lock")}Always asks you first<span class="mb-sub s-hint">A rule can't switch these off</span></div>
        <ul class="rl-chips" aria-label="Always asks you first">${[...new Map(d.never.map((n) => [neverName(n) + n.mode, n])).values()].map((n) => `<li class="mb-chip ${n.mode === "block" ? "bad" : ""}">${MB.esc(neverName(n))}</li>`).join("")}</ul>
        <ul class="rl-never-hints s-hint">${d.never.map((n) => `<li>${MB.esc(n.text)}</li>`).join("")}</ul>
      </div>

      <div class="rl-head">
        <h3 class="mb-section-title">Your own rules</h3>
        ${st.editing == null ? `<button class="mb-btn ghost sm" data-r="new">${MB.icon("plus")}New rule</button>` : ""}
      </div>
      ${st.editing != null ? formHtml() : ""}
      ${own.length ? `<div class="rl-list d-card">${own.map(rowHtml).join("")}</div>` : st.editing == null ? `
        <div class="rl-list d-card"><div class="mb-row srow"><div class="grow"><div class="s-t">No rules of your own yet.</div></div></div></div>` : ""}

      ${d.grants.length ? `<h3 class="mb-section-title">Approved for a while</h3>
        <div class="rl-list d-card">${d.grants.map((g) => `<div class="mb-row srow"><div class="grow">
          <div class="s-t">${MB.esc(g.botName)}: ${MB.esc((kindInfo(g.kind)?.verb) || g.kind)}${g.target ? ` on ${MB.esc(g.target)}` : ""}</div>
          <div class="mb-sub s-data">${MB.esc(g.label)}, ${untilText(g)}</div></div></div>`).join("")}</div>` : ""}

      <button type="button" class="mb-btn ghost sm rl-built-btn" data-r="built" aria-expanded="${!!st.builtOpen}">${st.builtOpen ? "Hide the built-in rules" : "See the built-in rules"}</button>
      ${st.builtOpen ? `<div class="rl-list d-card rl-built"><div class="mb-sub">${MB.learn("built-in-rules")}</div>${st.builtText ? MB.md(st.builtText) : "Loading..."}</div>` : ""}
    </div>`;
    if (open) document.getElementById(open)?.focus?.();
  }

  const DEC = { allow: ["Allow", "ok"], ask: ["Ask", ""], block: ["Block", "bad"] };

  // A rule made by answering "Yes, stop asking" on a card. Undo removes it, and the Bot asks again.
  function taughtRow(r) {
    return `<div class="mb-row srow ${r.enabled ? "" : "rl-off"}" data-id="${r.id}"><div class="grow"><div class="s-t">${MB.esc(r.sentence)}</div>
      <div class="mb-sub s-data">${r.hits ? MB.t("Used {0} time{1}", r.hits, r.hits === 1 ? "" : "s") : MB.t("Not used yet")} · ${MB.t("Taught from a card")}${r.enabled ? "" : ` · ${MB.t("Off")}`}</div></div>
      <div class="s-acts">${r.enabled ? "" : `<button class="mb-btn sm" data-r="on">Turn on</button>`}<button class="mb-btn ghost sm" data-r="undo">Undo</button></div></div>`;
  }

  function rowHtml(r) {
    const del = st.confirmDel === r.id;
    const bot = r.botId ? MB.bot(r.botId) : null;
    const [word, cls] = DEC[r.decision] || [r.decision, ""];
    return `<div class="mb-row rl-row ${r.enabled ? "" : "off"}" data-id="${r.id}">
      <div class="grow rl-main">
        <div class="rl-sentence">${MB.esc(r.sentence)}</div>
        <div class="mb-sub rl-meta">${[bot ? `<span class="rl-bot">${MB.avatarP(bot, 16, { identity: true })}${MB.t("{0} only", MB.esc(bot.name))}</span>` : MB.t("Every Bot"), r.note && MB.esc(r.note), r.hits ? MB.t("Used {0} time{1}", r.hits, r.hits === 1 ? "" : "s") : MB.t("Not used yet"), r.enabled ? "" : MB.t("Off")].filter(Boolean).join(" · ")}</div>
        <div class="rl-actions mb-hover-acts ${del ? "show" : ""}">
          ${del ? `<span class="mb-sub">Delete this rule?</span> <button class="mb-btn danger sm" data-r="del-yes">Delete</button> <button class="mb-btn sm" data-r="del-no">Keep</button>`
            : `<button class="mb-btn ghost sm" data-r="edit">Edit</button> <button class="mb-btn ghost sm rl-del" data-r="del">Delete</button>`}
        </div>
      </div>
      <span class="mb-chip ${cls}">${MB.esc(word)}</span>
      <button class="rl-sw" data-r="toggle" aria-label="${r.enabled ? "Turn this rule off" : "Turn this rule on"}" title="${r.enabled ? "On" : "Off"}">
        <span class="switch ${r.enabled ? "on" : ""}"><span></span></span></button>
    </div>`;
  }

  function formHtml() {
    const f = st.form;
    const kinds = st.data.kinds;
    const never = !!kindInfo(f.kind)?.never;
    // Rules can't allow these (push to main can still be turned into a question).
    const decisions = DECISIONS.map(([v, t]) => [v, t, v === "allow" && never]);
    const who = botName(f.botId);
    return `<form class="rl-form d-card" id="rl-form" autocomplete="off">
      <div class="mb-card-head">${st.editing === "new" ? "New rule" : "Edit rule"}</div>
      <div class="rl-form-body">
      <div class="rl-grid">
        <label class="mb-field"><span>Who</span><select id="rl-who">
          <option value="" ${!f.botId ? "selected" : ""}>Every Bot</option>
          ${MB.bots().map((b) => `<option value="${MB.esc(b.id)}" ${f.botId === b.id ? "selected" : ""}>${MB.esc(b.name)}</option>`).join("")}</select></label>
        <label class="mb-field"><span>What</span><select id="rl-kind">
          ${kinds.map((k) => `<option value="${k.kind}" ${f.kind === k.kind ? "selected" : ""}>${MB.esc(cap(k.verb))}</option>`).join("")}</select></label>
        <label class="mb-field"><span>Where (optional)</span>
          <input id="rl-target" maxlength="120" placeholder="${MB.esc(HINTS[f.kind] ? "For example " + HINTS[f.kind] : "Anywhere")}" value="${MB.esc(f.target)}"></label>
        <label class="mb-field"><span>Decision</span><select id="rl-dec">
          ${decisions.map(([v, t, off]) => `<option value="${v}" ${f.decision === v ? "selected" : ""} ${off ? "disabled" : ""}>${MB.esc(MB.t(t))}${off ? ` ${MB.esc(MB.t("(not possible here)"))}` : ""}</option>`).join("")}</select></label>
      </div>
      <div class="rl-hint">Use * for any text. Leave Where empty to cover everything of this kind.${never ? " This kind always needs your OK, so a rule can only ask or block." : ""}</div>
      <label class="mb-field"><span>Note (optional)</span><input data-mic id="rl-note" maxlength="200" placeholder="Why you made this rule" value="${MB.esc(f.note)}"></label>
      <div class="rl-preview" aria-live="polite"><span class="mb-sub">This rule says</span><div id="rl-sentence">${MB.esc(sentence(who, f.kind, f.target, f.decision))}</div></div>
      <div class="rl-error" role="alert">${MB.esc(st.error)}</div>
      <div class="rl-buttons"><button type="button" class="mb-btn" data-r="cancel">Cancel</button><button type="submit" class="mb-btn primary">Save rule</button></div>
      </div>
    </form>`;
  }

  // Keeps the sentence and the Decision list in step while the form changes.
  function readForm() {
    const g = (id) => document.getElementById(id);
    const f = st.form;
    f.botId = g("rl-who").value || null;
    f.kind = g("rl-kind").value;
    f.target = g("rl-target").value;
    f.decision = g("rl-dec").value;
    f.note = g("rl-note").value;
    if (kindInfo(f.kind)?.never && f.decision === "allow") f.decision = "ask";
  }

  function startForm(rule) {
    st.editing = rule ? rule.id : "new";
    st.error = "";
    st.form = rule
      ? { botId: rule.botId, kind: rule.kind, target: rule.target || "", decision: rule.decision, note: rule.note || "" }
      : { botId: null, kind: "push_branch", target: "", decision: "allow", note: "" };
    draw();
    document.getElementById("rl-kind")?.focus();
  }

  async function save() {
    readForm();
    const f = st.form;
    const payload = { botId: f.botId || "", kind: f.kind, target: f.target.trim(), decision: f.decision, note: f.note.trim() };
    const btn = document.querySelector("#rl-form [type=submit]");
    if (btn) btn.disabled = true;
    try {
      if (st.editing === "new") await MB.api("POST", "/api/rules", payload);
      else await MB.api("PUT", `/api/rules/${st.editing}`, payload);
      st.editing = null;
      st.error = "";
      MB.toast("Rule saved.");
      await load();
    } catch (e) {
      st.error = e.message || "Couldn't save the rule.";
      draw();
    }
  }

  function onClick(e) {
    const b = e.target.closest("[data-r]");
    if (!b) return;
    const act = b.dataset.r;
    const id = +b.closest("[data-id]")?.dataset.id;
    const rule = st.data?.rules.find((r) => r.id === id);
    if (act === "new") startForm(null);
    else if (act === "reload") load();
    else if (act === "built") {
      st.builtOpen = !st.builtOpen; draw();
      if (st.builtOpen && !st.builtText) MB.api("GET", "/api/rules/built-in").then((r) => { st.builtText = r.text || ""; draw(); }).catch(() => { st.builtText = "The built-in rules didn't load."; draw(); });
    }
    else if (act === "cancel") { st.editing = null; st.error = ""; draw(); }
    else if (act === "mode") {
      const m = b.dataset.mode;
      if (!m || m === st.data.permissionMode) return;
      const prev = st.data.permissionMode;
      st.data.permissionMode = m;
      draw();
      MB.api("PUT", "/api/settings", { permission_mode: m })
        .then(() => MB.toast(MB.t("Permission mode set to {0}.", MB.t(MODES.find((x) => x[0] === m)?.[1] || m))))
        .catch((err) => { st.data.permissionMode = prev; draw(); MB.toast(err.message || MB.t("Couldn't save the permission mode."), { kind: "error" }); });
    }
    else if (act === "edit" && rule) startForm(rule);
    else if (act === "on" && rule) MB.api("PUT", `/api/rules/${id}`, { enabled: true }).then(() => MB.toast("Turned on.")).catch((err) => MB.toast(err.message, { kind: "error" })).then(load);
    else if (act === "undo" && rule) MB.api("DELETE", `/api/rules/${id}`).then(() => MB.toast("Undone. It will ask again.")).catch((err) => MB.toast(err.message, { kind: "error" })).then(load);
    else if (act === "del") { st.confirmDel = id; draw(); }
    else if (act === "del-no") { st.confirmDel = null; draw(); }
    else if (act === "del-yes") {
      st.confirmDel = null;
      MB.api("DELETE", `/api/rules/${id}`).then(() => MB.toast("Rule deleted.")).catch((err) => MB.toast(err.message)).then(load);
    } else if (act === "toggle" && rule) {
      MB.api("PUT", `/api/rules/${id}`, { enabled: !rule.enabled }).catch((err) => MB.toast(err.message)).then(load);
    }
  }

  function onChange(e) {
    if (!e.target.closest("#rl-form")) return;
    readForm();
    if (e.target.id === "rl-kind") { st.error = ""; draw(); document.getElementById("rl-kind")?.focus(); return; }
    const s = document.getElementById("rl-sentence");
    if (s) s.textContent = sentence(botName(st.form.botId), st.form.kind, st.form.target, st.form.decision);
  }

  MB.settingsTab({
    id: "rules",
    title: "Rules",
    page: "may",
    order: 20,
    words: "rules approval always ask allow block taught undo try a command what bots may do",
    async summary() {
      const d = await MB.api("GET", "/api/rules");
      const modeName = MB.t(MODES.find((x) => x[0] === (d.permissionMode || "balanced"))?.[1] || "Balanced");
      const n = d.rules.length, taught = d.rules.filter((r) => r.note === TAUGHT).length;
      const rulesPart = n ? `${n} ${n === 1 ? "rule" : "rules"}${taught ? `, ${taught} taught` : ""}` : "No rules yet";
      return `${modeName} · ${rulesPart}`;
    },
    render(el) {
      body = el;
      el.addEventListener("click", onClick);
      el.addEventListener("change", onChange);
      el.addEventListener("input", onChange);
      el.addEventListener("submit", (e) => { e.preventDefault(); save(); });
      draw();
      load();
    },
  });
  MB.on("rules", () => { if (body?.isConnected && st.editing == null) load(); });
  MB.on("settings", () => { if (body?.isConnected && st.editing == null) load(); });
})();
