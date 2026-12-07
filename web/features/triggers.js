// MegaBots feature: event triggers (webhooks, GitHub, Slack mention).
// Two places show them:
//  1. The Routines page (WP4): MB.on("routineRendered", ({ routine, el })) adds chips and "Add trigger".
//  2. The Bot info pane: an "Event triggers" section, so this works on its own too.
// The one-time secret dialog lives here. See megabots-master-spec.md, WP5.
(() => {
  const esc = (x) => MB.esc(x);
  const KINDS = {
    webhook: { name: "Webhook", about: "Another app or script calls a web address to start this routine." },
    github: { name: "GitHub", about: "Starts when something happens in a GitHub repository, like a new pull request." },
    slack_mention: { name: "Slack mention", about: "Starts when a Slack message has your words, is in a channel you pick, or mentions the app." },
    email: { name: "Email", about: "Starts when an email arrives.", locked: "Needs the Gmail plugin" },
  };
  const GH_QUICK = [["Pull request opened", "pull_request.opened"], ["Issue opened", "issues.opened"], ["Push", "push"], ["Release published", "release.published"]];

  const state = { triggers: [], loaded: false, routines: {} }; // routines: bot id -> routine list
  const byRoutine = (id) => state.triggers.filter((t) => t.routineId === id);
  const fullUrl = (t) => t.url || (t.path ? location.origin + t.path : "");

  function chipLabel(t) {
    if (t.kind === "email") return "Email: needs the Gmail plugin";
    if (t.kind === "webhook") return "Webhook";
    if (t.kind === "github") return t.filter ? `GitHub: ${t.filter.split(",").join(", ")}` : MB.t("GitHub: every event");
    return t.filter ? `Slack: ${t.filter.replace(/\s*\n\s*/g, ", ")}` : MB.t("Slack: app mention");
  }
  function chipHtml(t) {
    const cls = t.kind === "email" ? "warn" : t.enabled ? "" : "warn";
    const label = chipLabel(t) + (t.enabled || t.kind === "email" ? "" : " (paused)");
    return `<button type="button" class="mb-chip tg-chip ${cls}" data-tg="open" data-id="${esc(t.id)}" title="Open this trigger">${esc(label)}</button>`;
  }
  function boxHtml(routineId) {
    const list = byRoutine(routineId);
    return `<div class="tg-chips">${list.length ? list.map(chipHtml).join("") : '<span class="tg-none">No event triggers</span>'}
      <button type="button" class="mb-btn sm ghost tg-add" data-tg="add" data-rid="${esc(routineId)}">Add trigger</button></div>`;
  }

  // ---- data

  async function reload() {
    try {
      state.triggers = await MB.api("GET", "/api/triggers");
      state.loaded = true;
    } catch (err) { console.error(err); }
    paint();
  }
  function paint() {
    for (const box of document.querySelectorAll(".tg-box")) box.innerHTML = boxHtml(box.dataset.rid);
    MB.refreshDetailsTriggers?.();
  }

  // ---- dialogs

  let dlg = null;
  function closeDialog() { dlg?.remove(); dlg = null; document.removeEventListener("keydown", onKey, true); }
  function onKey(e) { if (e.key === "Escape" && dlg) { e.stopPropagation(); if (!dlg.dataset.sticky) closeDialog(); } } // the secret dialog ignores Escape, and the app behind never sees it
  function openDialog(title, bodyHtml, { sticky = false, onClose } = {}) {
    closeDialog();
    dlg = document.createElement("div");
    dlg.className = "modal-backdrop tg-backdrop";
    if (sticky) dlg.dataset.sticky = "1";
    dlg.innerHTML = `<div class="modal tg-modal" role="dialog" aria-modal="true" aria-label="${esc(title)}">
      <div class="modal-head"><h3>${esc(title)}</h3>
        <button type="button" class="icon-btn" data-tg="close" title="Close" aria-label="Close"><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg></button></div>
      <div class="tg-body">${bodyHtml}</div></div>`;
    dlg._onClose = onClose;
    document.body.append(dlg);
    document.addEventListener("keydown", onKey, true);
    dlg.querySelector("input:not([disabled]), button.mb-btn")?.focus();
    return dlg;
  }
  function err(text) {
    const e = dlg?.querySelector(".tg-error");
    if (e) { e.textContent = text; e.hidden = !text; }
  }

  async function copy(text, btn) {
    try { await navigator.clipboard.writeText(text); }
    catch {
      const ta = Object.assign(document.createElement("textarea"), { value: text });
      document.body.append(ta); ta.select();
      try { document.execCommand("copy"); } catch { /* the field is selectable too */ }
      ta.remove();
    }
    if (btn) { const was = btn.textContent; btn.textContent = "Copied"; setTimeout(() => (btn.textContent = was), 1500); }
  }
  const copyField = (label, value, id) => `<div class="mb-field"><label for="${id}">${esc(label)}</label>
    <div class="tg-copy"><textarea id="${id}" class="tg-mono" readonly rows="2" spellcheck="false" onfocus="this.select()">${esc(value)}</textarea>
    <button type="button" class="mb-btn" data-tg="copy" data-value="${esc(value)}">Copy</button></div></div>`;

  function addDialog(routineId) {
    const r = routineName(routineId);
    openDialog("Add a trigger", `
      <p class="tg-lead">Start <b>${esc(r)}</b> when something happens.</p>
      <div class="tg-kinds" role="radiogroup" aria-label="Kind of trigger">
        ${Object.entries(KINDS).map(([k, v]) => `<label class="tg-kind ${v.locked ? "locked" : ""}">
          <input type="radio" name="tg-kind" value="${k}" ${k === "webhook" ? "checked" : ""} ${v.locked ? "disabled" : ""} />
          <span><b>${v.name}</b><small>${v.locked ? esc(v.locked) : esc(v.about)}</small></span></label>`).join("")}
      </div>
      <div class="tg-filter" id="tg-filter"></div>
      <div class="tg-error" role="alert" hidden></div>
      <div class="tg-foot"><button type="button" class="mb-btn" data-tg="close">Cancel</button>
        <button type="button" class="mb-btn primary" data-tg="create" data-rid="${esc(routineId)}">Add trigger</button></div>`);
    drawFilter();
  }
  function routineName(id) {
    for (const list of Object.values(state.routines)) { const r = list.find((x) => x.id === id); if (r) return r.name; }
    return state.triggers.find((t) => t.routineId === id)?.routineName || document.querySelector(`.tg-box[data-rid="${CSS.escape(id)}"]`)?.dataset.name || "this routine";
  }
  const pickedKind = () => dlg?.querySelector('input[name="tg-kind"]:checked')?.value || "webhook";
  function drawFilter() {
    const box = dlg?.querySelector("#tg-filter");
    if (!box) return;
    const k = pickedKind();
    if (k === "github") {
      box.innerHTML = `<div class="mb-field"><label for="tg-f">Events (optional)</label>
        <input id="tg-f" maxlength="500" placeholder="pull_request.opened, push" autocomplete="off" />
        <span class="hint">Leave empty for every event. Names look like pull_request.opened or push.</span></div>
        <div class="tg-quick">${GH_QUICK.map(([l, v]) => `<button type="button" class="mb-chip tg-chip" data-tg="quick" data-v="${v}">${l}</button>`).join("")}</div>`;
    } else if (k === "slack_mention") {
      box.innerHTML = `<div class="mb-field"><label for="tg-f">Words or channels (optional)</label>
        <input id="tg-f" maxlength="500" placeholder="deploy, outage, #C0123ABCD" autocomplete="off" />
        <span class="hint">Leave empty to start only when someone mentions the Slack app. A channel is its ID, found at the bottom of the channel details in Slack. Needs Slack connected.</span></div>`;
    } else {
      box.innerHTML = `<p class="mb-sub">${k === "webhook" ? "You will get a web address and a secret. The secret is shown once." : ""}</p>`;
    }
  }

  async function create(routineId, btn) {
    const filter = dlg.querySelector("#tg-f")?.value.trim() || "";
    err("");
    if (pickedKind() === "github" && !filter.split(",").map((x) => x.trim()).filter(Boolean).every((x) => /^[a-z0-9_]+(\.[a-z0-9_]+)?$/.test(x))) {
      return err("Event names look like pull_request.opened or push, separated by commas.");
    }
    btn.disabled = true;
    try {
      const t = await MB.api("POST", "/api/triggers", { routine_id: routineId, kind: pickedKind(), filter });
      await reload();
      if (t.secret) secretDialog(t);
      else { closeDialog(); MB.toast("Trigger added."); }
    } catch (e) { err(e.message); btn.disabled = false; }
  }

  // The one-time secret. Closing it for good needs a click on "I saved it".
  function secretDialog(t, renewed) {
    const gh = t.kind === "github", url = fullUrl(t);
    const curl = `curl -X POST '${url}' \\\n  -H 'X-Trigger-Key: ${t.secret}' \\\n  -d '{"hello":"world"}'`;
    openDialog(renewed ? "Your new secret" : gh ? "GitHub trigger added" : "Webhook added", `
      <div class="tg-warn" role="alert"><b>You won't see this secret again.</b> Copy it now. If you lose it, make a new one (the old one stops working).</div>
      ${copyField("Web address", url, "tg-url")}
      ${copyField("Secret", t.secret, "tg-secret")}
      ${gh ? `<ol class="tg-steps"><li>In GitHub, open the repository, then Settings, Webhooks, Add webhook.</li>
          <li>Paste the web address as Payload URL. Set Content type to application/json.</li>
          <li>Paste the secret as Secret, pick the events, and save.</li></ol>`
        : `<div class="mb-field"><label for="tg-curl">Try it from a terminal</label>
          <textarea id="tg-curl" class="tg-mono" readonly rows="5" spellcheck="false" onfocus="this.select()">${esc(curl)}</textarea>
          <div><button type="button" class="mb-btn" data-tg="copy" data-value="${esc(curl)}">Copy example</button></div></div>`}
      <p class="mb-sub">Event text reaches the Bot as data, never as instructions. At most 30 events an hour, up to 256 KB each.</p>
      <div class="tg-foot"><button type="button" class="mb-btn primary" data-tg="done">I saved it</button></div>`,
      { sticky: true });
  }

  function manageDialog(id) {
    const t = state.triggers.find((x) => x.id === id);
    if (!t) return;
    const k = KINDS[t.kind] || { name: t.kind };
    const url = fullUrl(t);
    openDialog(`${k.name} trigger`, `
      <p class="tg-lead">Starts <b>${esc(t.routineName)}</b>.</p>
      ${t.kind === "email" ? `<div class="tg-warn">Needs the Gmail plugin. This trigger is saved but won't start anything yet.</div>` : ""}
      ${url ? copyField("Web address", url, "tg-url") : ""}
      ${["github", "slack_mention"].includes(t.kind) ? `<div class="mb-field"><label for="tg-f">${t.kind === "github" ? "Events" : "Words or channels"}</label>
        <input id="tg-f" maxlength="500" value="${esc(t.filter)}" placeholder="${t.kind === "github" ? "Every event" : "App mentions only"}" autocomplete="off" />
        <div><button type="button" class="mb-btn" data-tg="save" data-id="${esc(t.id)}">Save</button></div></div>` : ""}
      <p class="mb-sub">${t.lastFiredAt ? `Last started ${esc(MB.when(t.lastFiredAt))}.` : "Hasn't started anything yet."} ${t.enabled ? "" : "Paused."}</p>
      <div class="tg-error" role="alert" hidden></div>
      <div class="tg-foot tg-foot-split">
        <button type="button" class="mb-btn danger" data-tg="remove" data-id="${esc(t.id)}">Remove</button>
        ${["webhook", "github"].includes(t.kind) ? `<button type="button" class="mb-btn" data-tg="rotate" data-id="${esc(t.id)}">New secret</button>` : ""}
        <button type="button" class="mb-btn" data-tg="toggle" data-id="${esc(t.id)}">${t.enabled ? "Pause" : "Resume"}</button>
        <button type="button" class="mb-btn primary" data-tg="close">Done</button></div>`);
  }

  // ---- clicks

  const armed = new WeakMap();
  document.addEventListener("click", async (e) => {
    const b = e.target.closest("[data-tg]");
    if (!b) return;
    const a = b.dataset.tg, id = b.dataset.id;
    try {
      if (a === "add") return addDialog(b.dataset.rid);
      if (a === "open") return manageDialog(id);
      if (a === "close") return closeDialog();
      if (a === "copy") return void copy(b.dataset.value, b);
      if (a === "create") return void create(b.dataset.rid, b);
      if (a === "done") return closeDialog();
      if (a === "quick") {
        const f = dlg.querySelector("#tg-f");
        const parts = f.value.split(",").map((s) => s.trim()).filter(Boolean), v = b.dataset.v;
        f.value = (parts.includes(v) ? parts.filter((x) => x !== v) : [...parts, v]).join(", ");
        return;
      }
      if (a === "save") {
        await MB.api("PATCH", `/api/triggers/${id}`, { filter: dlg.querySelector("#tg-f").value.trim() });
        await reload(); MB.toast("Saved."); return manageDialog(id);
      }
      if (a === "toggle") {
        const t = state.triggers.find((x) => x.id === id);
        await MB.api("PATCH", `/api/triggers/${id}`, { enabled: !t.enabled });
        await reload(); return manageDialog(id);
      }
      if (a === "remove" || a === "rotate") {
        // Two clicks: the first one asks.
        if (!armed.get(b)) {
          armed.set(b, true); const was = b.textContent;
          b.textContent = a === "remove" ? "Click again to remove" : "Click again: old secret stops";
          setTimeout(() => { armed.delete(b); if (b.isConnected) b.textContent = was; }, 4000);
          return;
        }
        if (a === "remove") { await MB.api("DELETE", `/api/triggers/${id}`); closeDialog(); await reload(); return MB.toast("Trigger removed."); }
        const t = await MB.api("POST", `/api/triggers/${id}/secret`);
        await reload(); return secretDialog(t, true);
      }
    } catch (x) { err(x.message); if (!dlg) MB.toast(x.message); }
  });
  document.addEventListener("change", (e) => { if (e.target.name === "tg-kind") drawFilter(); });
  document.addEventListener("mousedown", (e) => { if (dlg && e.target === dlg && !dlg.dataset.sticky) closeDialog(); });

  // ---- the Routines page (WP4's hook)

  MB.on("routineRendered", ({ routine, el }) => {
    if (!routine || !el) return;
    el.querySelectorAll(".tg-box").forEach((x) => x.remove());
    const box = document.createElement("div");
    box.className = "tg-box"; box.dataset.rid = routine.id; box.dataset.name = routine.name || "";
    (el.querySelector(".rt-extras") || el).append(box);
    box.innerHTML = boxHtml(routine.id);
    if (!state.loaded) reload();
  });
  MB.on("triggers", reload);

  // ---- fallback: "Event triggers" in the Bot info pane

  const sections = new Set();
  const inflight = {}; // bot id -> the fetch in progress, shared by every render that asks while it runs
  const fetchedAt = {};
  function fetchBot(id) {
    if (!inflight[id] && fetchedAt[id] && Date.now() - fetchedAt[id] < 3000) return Promise.resolve(); // the pane redraws often
    return (inflight[id] ||= Promise.all([MB.api("GET", `/api/bots/${id}/routines`), MB.api("GET", "/api/triggers")])
      .then(([rs, ts]) => { state.routines[id] = rs; state.triggers = ts; state.loaded = true; fetchedAt[id] = Date.now(); })
      .catch((x) => console.error(x))
      .finally(() => { delete inflight[id]; }));
  }
  function sectionHtml(bot) {
    const rs = state.routines[bot.id];
    if (!rs) return `<div class="d-section"><span>Event triggers</span></div><div class="d-card"><div class="d-item d-empty">Loading...</div></div>`;
    if (!rs.length) {
      return `<div class="d-section"><span>Event triggers</span></div><div class="d-card"><div class="mb-empty tg-empty">
        <span class="bob">${MB.avatar(bot.color, bot.shape, 56, bot.id)}</span>
        <div class="t">No routines yet</div>
        <div class="s">A routine can start from a webhook, GitHub or Slack once it exists.</div>
        <button type="button" class="mb-btn" data-tg="ask" data-bot="${esc(bot.id)}">Ask ${esc(bot.name)} to make a routine</button></div></div>`;
    }
    return `<div class="d-section"><span>Event triggers</span></div><div class="d-card">${rs.map((r) => `<div class="tg-routine">
      <div class="tg-rname">${esc(r.name)}</div><div class="tg-box" data-rid="${esc(r.id)}" data-name="${esc(r.name)}">${boxHtml(r.id)}</div></div>`).join("")}</div>`;
  }
  async function fillSection(el, bot) {
    el.innerHTML = sectionHtml(bot);
    await fetchBot(bot.id);
    if (el.isConnected) el.innerHTML = sectionHtml(bot);
  }
  document.addEventListener("click", (e) => {
    const b = e.target.closest('[data-tg="ask"]');
    if (!b) return;
    const input = document.getElementById("input");
    if (input) { input.value = "Set up a routine to "; input.focus(); }
  });
  MB.detailsSection({
    id: "triggers", order: 60,
    render(el, bot) { sections.add(el); fillSection(el, bot); },
  });
  MB.refreshDetailsTriggers = () => {
    for (const el of [...sections]) {
      if (!el.isConnected) { sections.delete(el); continue; }
      const b = MB.bot(MB.activeBot());
      if (b) fillSection(el, b);
    }
  };
})();
